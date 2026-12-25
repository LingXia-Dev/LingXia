use super::app::Platform;
use super::ffi;
use crate::traits::ui::{Appearance, LaunchHandoff, NativeChrome, NativeLaunchFace};
use lingxia_error::Error;

impl Appearance for Platform {
    fn host_appearance_dark(&self) -> bool {
        ffi::host_appearance_dark()
    }

    fn set_host_color_mode(&self, dark: Option<bool>) {
        ffi::set_host_color_mode(match dark {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        });
    }

    fn host_roles_changed(&self) {
        ffi::host_roles_changed();
    }

    fn apply_lxapp_appearance(&self, appid: &str, dark: bool) -> Result<(), Error> {
        if ffi::apply_appearance(appid, dark) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to apply appearance for appId: {appid}"
            )))
        }
    }

    fn clear_lxapp_appearance(&self, appid: &str) {
        ffi::clear_appearance(appid);
    }
}

impl NativeLaunchFace for Platform {
    fn lift_launch_face(&self, handoff: LaunchHandoff) {
        match handoff {
            LaunchHandoff::Reveal => ffi::on_home_first_ready(),
            LaunchHandoff::Campaign { image, duration } => ffi::show_splash_campaign(
                &image.to_string_lossy(),
                u32::try_from(duration.as_millis()).unwrap_or(u32::MAX),
            ),
        }
    }
}

impl NativeChrome for Platform {
    async fn measure_page_chrome_capsule(&self, appid: String) -> Result<Option<String>, Error> {
        // One path for iOS and macOS: on macOS the SDK answers "null" unless a
        // host (the Runner's simulated phone chrome) registered a capsule
        // provider, so plain macOS hosts still report no capsule.
        let payload = crate::rt::native_call(|callback_id| {
            ffi::get_capsule_rect(&appid, callback_id);
            Ok(())
        })
        .await?;
        Ok((payload != "null").then_some(payload))
    }

    async fn measure_page_chrome_tabbar_inset(&self, appid: String) -> Result<Option<f64>, Error> {
        let payload = crate::rt::native_call(|callback_id| {
            ffi::get_immersive_tabbar_inset(&appid, callback_id);
            Ok(())
        })
        .await?;
        if payload == "null" {
            return Ok(None);
        }
        Ok(payload.trim().parse::<f64>().ok())
    }

    fn update_navbar_ui(&self, appid: String) -> Result<(), Error> {
        // Use existing updateNavBarUI API (it will get current path internally)
        let success = ffi::update_navbar_ui(&appid);
        if success {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to update NavigationBar UI for appId: {}",
                appid
            )))
        }
    }

    fn update_tabbar_ui(&self, appid: String) -> Result<(), Error> {
        // Use existing updateTabBarUI API
        let success = ffi::update_tabbar_ui(&appid);
        if success {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to update TabBar UI for appId: {}",
                appid
            )))
        }
    }

    async fn update_tabbar_ui_async(&self, appid: String) -> Result<(), Error> {
        crate::rt::native_call_ui(|callback_id| {
            ffi::update_tabbar_ui_async(&appid, callback_id);
            Ok(())
        })
        .await
    }

    async fn apply_page_chrome_revision(&self, appid: String, _revision: u64) -> Result<(), Error> {
        self.update_navbar_ui(appid.clone())?;
        self.update_tabbar_ui_async(appid).await
    }

    fn update_orientation_ui(&self, appid: String) -> Result<(), Error> {
        let success = ffi::update_orientation_ui(&appid);
        if success {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to update orientation UI for appId: {}",
                appid
            )))
        }
    }
}
