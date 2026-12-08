use lingxia_error::Error;
use std::future::Future;
use std::pin::Pin;

/// A platform operation that finishes asynchronously and reports only success
/// or failure. Named for its shape rather than for the first caller that
/// needed one, so a second caller does not have to borrow an unrelated alias.
pub type PlatformFuture = Pin<Box<dyn Future<Output = Result<(), Error>> + Send + 'static>>;

pub mod app_runtime;
pub mod audio;
pub mod capabilities;
pub mod choice;
pub mod clipboard;
pub mod connectivity;
pub mod device;
pub mod file;
pub mod gesture;
pub mod host;
pub mod keyboard;
pub mod links;
pub mod location;
pub mod media_interaction;
pub mod media_runtime;
pub mod mouse;
pub mod network;
pub mod permissions;
pub mod pull_to_refresh;
pub mod screenshot;
pub mod secure_store;
pub mod share;
pub mod stream_decoder;
pub mod ui;
pub mod update;
pub mod video_player;
pub mod wifi;

pub use choice::UserChoice;

pub mod prelude {
    pub use super::audio::AudioBackend;
    pub use super::capabilities::HostCapabilities;
    pub use super::clipboard::Clipboard;
    pub use super::connectivity::Connectivity;
    pub use super::file::Files;
    pub use super::host::{
        Absent, Automation, DesktopAutomation, DesktopChrome, HandheldDevice, Host, HostEnv,
        Notifications, PageChrome, Presenter, SelfInstall, VideoPlayers,
    };
    pub use super::keyboard::{AppKeyboardAction, AppKeyboardModifier, AppKeyboardRequest};
    pub use super::links::Links;
    pub use super::location::Location;
    pub use super::media_interaction::MediaPicker;
    pub use super::media_runtime::MediaTools;
    pub use super::mouse::{AppMouseAction, AppMouseButton, AppMouseRequest};
    pub use super::permissions::Permissions;
    pub use super::secure_store::SecureStore;
    pub use super::share::Share;
    pub use super::ui::Appearance;
    pub use super::update::StoreUpdate;
    pub use super::video_player::{VideoPlayerEvents, VideoPlayerHandle};
}
