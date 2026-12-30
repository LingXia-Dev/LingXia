//! Desktop program discovery and line-oriented process channels.
//!
//! Only name trusted apps for this extension. They can execute arbitrary code
//! with the user's privileges. Call `warm_up` at service startup on desktop.

lingxia::routes!();

#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    all(target_os = "linux", not(target_env = "ohos"))
))]
mod desktop;

#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    all(target_os = "linux", not(target_env = "ohos"))
))]
pub use desktop::{install_relay, warm_up};

const MAX_PROCESSES: usize = 8;
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
