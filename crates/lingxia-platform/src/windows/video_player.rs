//! Video-player command routing for Windows.
//!
//! The logic layer's video context (`page.video`) binds a player
//! by native-component id and dispatches [`VideoPlayerCommand`]s through it.
//! Native players are owned by the UI layer's component host (the shell's
//! `video.native` manager), which the platform layer deliberately cannot
//! see — the host registers a process-wide dispatcher here instead, the
//! same inversion the app-exit and open-url handlers use.

use std::sync::{Arc, OnceLock};

use crate::traits::video_player::{
    NativeVideoPlayers, VideoPlayerCommand, VideoPlayerHandle, VideoPlayerHandleImpl,
};

use super::app::Platform;
use lingxia_error::Error;

/// Routes one command to the native video component with the given id.
/// Returns a human-readable error when the component does not exist.
pub type WindowsVideoCommandDispatcher =
    Arc<dyn Fn(&str, &VideoPlayerCommand) -> Result<(), String> + Send + Sync>;

static DISPATCHER: OnceLock<WindowsVideoCommandDispatcher> = OnceLock::new();

/// Registers the dispatcher that delivers video-player commands to native
/// `video.native` components. Called once by the UI layer when its
/// native-component host installs.
pub fn register_windows_video_command_dispatcher(dispatcher: WindowsVideoCommandDispatcher) {
    if DISPATCHER.set(dispatcher).is_err() {
        log::warn!("a Windows video command dispatcher is already registered; ignoring");
    }
}

/// Deliver `command` to a mounted video component, as its context would.
pub(crate) fn dispatch(component_id: &str, command: &VideoPlayerCommand) -> Result<(), String> {
    let dispatcher = DISPATCHER
        .get()
        .ok_or_else(|| "no native video host is registered".to_string())?;
    dispatcher(component_id, command)
}

impl NativeVideoPlayers for Platform {
    fn bind_player(&self, component_id: &str) -> Result<Box<dyn VideoPlayerHandle>, Error> {
        let dispatcher = DISPATCHER
            .get()
            .ok_or_else(|| {
                Error::not_supported("no native video host is registered on Windows".to_string())
            })?
            .clone();
        let component_id = component_id.to_string();
        Ok(Box::new(VideoPlayerHandleImpl::new(move |command| {
            dispatcher(&component_id, &command).map_err(Error::internal)
        })))
    }

    fn set_player_callback(&self, _component_id: &str, _callback_id: u64) -> Result<(), Error> {
        Err(Error::not_supported(
            "video player events on Windows".to_string(),
        ))
    }
}
