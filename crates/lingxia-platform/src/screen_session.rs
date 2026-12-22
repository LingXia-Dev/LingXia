//! The device screen an automation run shares with a person: whether it is locked, and
//! keeping it on for the run. `None` where the platform cannot tell or cannot hold it.

#[cfg(target_os = "macos")]
pub use crate::apple::screen_session::*;
#[cfg(target_env = "ohos")]
pub use crate::harmony::screen_session::*;

#[cfg(not(any(target_os = "macos", target_env = "ohos")))]
mod other {
    pub struct DisplayAwake(());

    pub fn keep_display_awake(_reason: &str) -> Option<DisplayAwake> {
        None
    }

    pub fn screen_locked() -> Option<bool> {
        #[cfg(target_os = "windows")]
        return crate::windows::screen_locked();
        #[cfg(not(target_os = "windows"))]
        None
    }
}
#[cfg(not(any(target_os = "macos", target_env = "ohos")))]
pub use other::*;
