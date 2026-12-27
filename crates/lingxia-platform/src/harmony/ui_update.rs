use super::app::Platform;
use crate::error::chrome_callback_error;
use crate::traits::ui::{Appearance, LaunchHandoff, NativeChrome, NativeLaunchFace};
use lingxia_error::Error;
use std::sync::atomic::{AtomicBool, Ordering};

static HOST_APPEARANCE_DARK: AtomicBool = AtomicBool::new(false);

pub fn set_harmony_host_appearance_dark(dark: bool) {
    HOST_APPEARANCE_DARK.store(dark, Ordering::Release);
}

impl Appearance for Platform {
    fn host_appearance_dark(&self) -> bool {
        HOST_APPEARANCE_DARK.load(Ordering::Acquire)
    }

    fn apply_lxapp_appearance(&self, appid: &str, dark: bool) -> Result<(), Error> {
        let dark = if dark { "true" } else { "false" };
        lingxia_messaging::arkts::call_arkts("applyLxAppAppearance", &[appid, dark])
            .map_err(|error| Error::internal(error.to_string()))
    }

    // The scheme lives on the surfaces that show the app and goes with them.
    fn clear_lxapp_appearance(&self, _appid: &str) {}

    fn set_host_color_mode(&self, dark: Option<bool>) {
        let mode = match dark {
            Some(true) => "dark",
            Some(false) => "light",
            None => "auto",
        };
        let _ = lingxia_messaging::arkts::call_arkts("setHostColorMode", &[mode]);
    }

    fn host_roles_changed(&self) {
        let _ = lingxia_messaging::arkts::call_arkts("hostRolesChanged", &[]);
    }
}

/// Tells the SDK that the app's language changed, so that the names it gave its chrome follow.
pub fn display_language_changed() {
    let _ = lingxia_messaging::arkts::call_arkts("displayLanguageChanged", &[]);
}

impl NativeLaunchFace for Platform {
    fn lift_launch_face(&self, handoff: LaunchHandoff) {
        use lingxia_messaging::arkts::call_arkts;
        let _ = match handoff {
            LaunchHandoff::Reveal => call_arkts("onHomeFirstReady", &[]),
            LaunchHandoff::Campaign { image, duration } => call_arkts(
                "showSplashCampaign",
                &[&image.to_string_lossy(), &duration.as_millis().to_string()],
            ),
        };
    }
}

impl NativeChrome for Platform {
    async fn measure_page_chrome_capsule(&self, appid: String) -> Result<Option<String>, Error> {
        let payload = crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            lingxia_messaging::arkts::call_arkts("getCapsuleRect", &[&callback_id, &appid])
                .map_err(|error| Error::internal(error.to_string()))
        })
        .await?;
        Ok((payload != "null").then_some(payload))
    }

    async fn measure_page_chrome_tabbar_inset(&self, appid: String) -> Result<Option<f64>, Error> {
        let payload = crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            lingxia_messaging::arkts::call_arkts("getImmersiveTabBarInset", &[&callback_id, &appid])
                .map_err(|error| Error::internal(error.to_string()))
        })
        .await?;
        if payload == "null" {
            return Ok(None);
        }
        Ok(payload.trim().parse::<f64>().ok())
    }

    fn update_navbar_ui(&self, appid: String) -> Result<(), Error> {
        // Use existing refreshNavBar function via TSFN (it will get current path internally)
        lingxia_messaging::arkts::call_arkts("refreshNavBar", &[&appid]).map_err(|e| {
            Error::internal(format!(
                "Failed to update NavigationBar UI for appId: {}: {}",
                appid, e
            ))
        })
    }

    fn update_tabbar_ui(&self, appid: String) -> Result<(), Error> {
        // Call ArkTS updateTabBarUI function via TSFN
        lingxia_messaging::arkts::call_arkts("updateTabBarUI", &[&appid]).map_err(|e| {
            Error::internal(format!(
                "Failed to update TabBar UI for appId: {}: {}",
                appid, e
            ))
        })
    }

    async fn update_tabbar_ui_async(&self, appid: String) -> Result<(), Error> {
        crate::rt::native_call_ui_with(
            |callback_id| {
                let callback_id = callback_id.to_string();
                lingxia_messaging::arkts::call_arkts("updateTabBarUIAsync", &[&callback_id, &appid])
                    .map_err(|e| {
                        Error::internal(format!(
                            "Failed to update TabBar UI for appId: {}: {}",
                            appid, e
                        ))
                    })
            },
            chrome_callback_error,
        )
        .await
    }

    async fn apply_page_chrome_revision(&self, appid: String, _revision: u64) -> Result<(), Error> {
        self.update_navbar_ui(appid.clone())?;
        self.update_tabbar_ui_async(appid).await
    }

    fn update_orientation_ui(&self, appid: String) -> Result<(), Error> {
        lingxia_messaging::arkts::call_arkts("updateOrientationUI", &[&appid]).map_err(|e| {
            Error::internal(format!(
                "Failed to update orientation UI for appId: {}: {}",
                appid, e
            ))
        })
    }
}
