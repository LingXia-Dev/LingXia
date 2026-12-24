//! The device screen an automation run shares with a person: whether it is locked, and
//! keeping it on for the run. `None` where the platform cannot tell or cannot hold it.

#[cfg(target_os = "macos")]
pub use crate::apple::screen_session::*;
#[cfg(target_env = "ohos")]
pub use crate::harmony::screen_session::*;

/// Whether a GPU page keeps drawing and taking an automation run's input behind a locked
/// screen, so a run there can go on. A phone's app is in the background then.
pub const RUNS_WHILE_LOCKED: bool = cfg!(any(target_os = "macos", target_os = "windows"));

#[cfg(target_os = "windows")]
pub use crate::windows::{DisplayAwake, keep_display_awake, screen_locked};

#[cfg(not(any(target_os = "macos", target_os = "windows", target_env = "ohos")))]
mod other {
    pub struct DisplayAwake(());

    pub fn keep_display_awake(_reason: &str) -> Option<DisplayAwake> {
        None
    }

    pub fn screen_locked() -> Option<bool> {
        None
    }
}
#[cfg(not(any(target_os = "macos", target_os = "windows", target_env = "ohos")))]
pub use other::*;
