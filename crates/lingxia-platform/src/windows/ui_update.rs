use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use super::Platform;
use crate::traits::ui::{Appearance, LaunchHandoff, NativeChrome, NativeLaunchFace};
use lingxia_error::Error;

static WINDOWS_HOST_APPEARANCE_DARK: AtomicBool = AtomicBool::new(false);
/// 0 = follow the OS cache, 1 = light, 2 = dark. The Runner pins this the
/// way macOS pins `NSApp.appearance`, so `lx.appearance` Auto tracks the
/// simulated screen rather than the host OS.
static WINDOWS_HOST_APPEARANCE_OVERRIDE: AtomicU8 = AtomicU8::new(0);

pub fn set_windows_host_appearance_dark(dark: bool) {
    WINDOWS_HOST_APPEARANCE_DARK.store(dark, Ordering::Release);
}

/// Pin (`Some`) or release (`None`) the value `lx.appearance` Auto resolves
/// against. `None` follows the OS cache written by
/// [`set_windows_host_appearance_dark`].
pub fn set_windows_host_appearance_override(dark: Option<bool>) {
    WINDOWS_HOST_APPEARANCE_OVERRIDE.store(
        match dark {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        Ordering::Release,
    );
}

pub(crate) fn windows_host_appearance_is_dark() -> bool {
    match WINDOWS_HOST_APPEARANCE_OVERRIDE.load(Ordering::Acquire) {
        1 => false,
        2 => true,
        _ => WINDOWS_HOST_APPEARANCE_DARK.load(Ordering::Acquire),
    }
}

// A host with no shell draws no chrome, so there is nothing to repaint.
fn invoke_windows_ui_update_handler(appid: String) {
    if let Some(shell) = super::shell::shell() {
        shell.request_chrome_sync(&appid);
    }
}

pub fn sync_windows_ui(appid: &str) {
    invoke_windows_ui_update_handler(appid.to_string());
}

impl Appearance for Platform {
    fn host_appearance_dark(&self) -> bool {
        // The system's answer. What the product renders in resolves the user's
        // preference against this, and the shell reads that, not this.
        //
        // Standard-tier hosts do not wire shell appearance notifications;
        // appearance:auto therefore remains light until shell chrome is enabled.
        windows_host_appearance_is_dark()
    }

    fn set_host_color_mode(&self, _dark: Option<bool>) {
        // The scheme itself is read back through `lxapp::host_appearance_dark`
        // at paint time; this only tells the chrome that it moved.
        if let Some(shell) = super::shell::shell() {
            shell.color_mode_changed();
        }
    }

    fn apply_lxapp_appearance(&self, appid: &str, dark: bool) -> Result<(), Error> {
        use lingxia_webview::platform::windows::{
            WindowsPreferredColorScheme, find_webview_handler,
            set_windows_lxapp_preferred_color_scheme,
        };
        let scheme = if dark {
            WindowsPreferredColorScheme::Dark
        } else {
            WindowsPreferredColorScheme::Light
        };
        set_windows_lxapp_preferred_color_scheme(appid, scheme);
        for webtag in lingxia_webview::platform::windows::list_content_webtags() {
            if webtag.extract_appid() != appid {
                continue;
            }
            if let Some(handler) = find_webview_handler(&webtag) {
                handler.post_preferred_color_scheme(scheme);
            }
        }
        Ok(())
    }

    fn clear_lxapp_appearance(&self, appid: &str) {
        lingxia_webview::platform::windows::clear_windows_lxapp_preferred_color_scheme(appid);
    }
}

impl NativeLaunchFace for Platform {
    // Windows draws no campaign layer: a campaign handoff reveals the window.
    fn lift_launch_face(&self, _handoff: LaunchHandoff) {
        if let Some(shell) = super::shell::shell() {
            shell.lift_launch_face();
        }
    }
}

impl NativeChrome for Platform {
    fn update_navbar_ui(&self, appid: String) -> Result<(), Error> {
        invoke_windows_ui_update_handler(appid);
        Ok(())
    }

    async fn measure_page_chrome_capsule(&self, appid: String) -> Result<Option<String>, Error> {
        Ok(super::shell::shell().and_then(|shell| shell.capsule_rect(&appid)))
    }

    fn update_tabbar_ui(&self, appid: String) -> Result<(), Error> {
        invoke_windows_ui_update_handler(appid);
        Ok(())
    }

    async fn update_tabbar_ui_async(&self, appid: String) -> Result<(), Error> {
        let Some(shell) = super::shell::shell() else {
            return self.update_tabbar_ui(appid);
        };
        crate::rt::native_call_ui(|callback_id| {
            shell.apply_page_chrome(
                &appid,
                Box::new(move |ok| {
                    let result = if ok { Ok("{}".to_string()) } else { Err(1000) };
                    lingxia_messaging::invoke_callback(callback_id, result);
                }),
            );
            Ok(())
        })
        .await
    }

    // The shell syncs navbar and tab bar in one pass, so one sync covers both.
    async fn apply_page_chrome_revision(&self, appid: String, _revision: u64) -> Result<(), Error> {
        self.update_tabbar_ui_async(appid).await
    }

    fn update_orientation_ui(&self, _appid: String) -> Result<(), Error> {
        Err(Error::not_supported(
            "page orientation on Windows".to_string(),
        ))
    }

    // The Windows shell draws no immersive tab bar; the caller's fallback applies.
    async fn measure_page_chrome_tabbar_inset(&self, _appid: String) -> Result<Option<f64>, Error> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn override_wins_over_the_os_cache() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let previous_override = WINDOWS_HOST_APPEARANCE_OVERRIDE.load(Ordering::Acquire);
        let previous_os = WINDOWS_HOST_APPEARANCE_DARK.load(Ordering::Acquire);
        set_windows_host_appearance_dark(false);
        set_windows_host_appearance_override(Some(true));
        assert!(windows_host_appearance_is_dark());
        set_windows_host_appearance_override(Some(false));
        assert!(!windows_host_appearance_is_dark());
        set_windows_host_appearance_override(None);
        set_windows_host_appearance_dark(true);
        assert!(windows_host_appearance_is_dark());
        set_windows_host_appearance_override(None);
        set_windows_host_appearance_dark(false);
        assert!(!windows_host_appearance_is_dark());
        WINDOWS_HOST_APPEARANCE_OVERRIDE.store(previous_override, Ordering::Release);
        WINDOWS_HOST_APPEARANCE_DARK.store(previous_os, Ordering::Release);
    }
}
