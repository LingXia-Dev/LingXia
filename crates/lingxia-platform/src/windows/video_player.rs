//! Video-player command routing for Windows.
//!
//! The logic layer's video context (`page.video`) binds a player
//! by native-component id and dispatches [`VideoPlayerCommand`]s through it.
//! Native players are owned by the UI layer's component host (the shell's
//! `video.native` manager), which the platform layer deliberately cannot
//! see — the host registers a process-wide dispatcher here instead, the
//! same inversion the app-exit and open-url handlers use.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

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

/// The event callback each video component's context subscribed with.
static EVENT_CALLBACKS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

/// Forward one native video event to the context subscribed to `component_id`.
/// The host SDK calls this for every component event; unsubscribed ids are ignored.
pub fn emit_windows_video_event(component_id: &str, event: &str, detail: &serde_json::Value) {
    let Some(callback_id) = EVENT_CALLBACKS
        .lock()
        .ok()
        .and_then(|callbacks| callbacks.as_ref()?.get(component_id).copied())
    else {
        return;
    };
    let payload = serde_json::json!({ "event": event, "detail": detail }).to_string();
    if !lingxia_messaging::invoke_callback(callback_id, Ok(payload))
        && let Ok(mut callbacks) = EVENT_CALLBACKS.lock()
        && let Some(callbacks) = callbacks.as_mut()
        && callbacks.get(component_id) == Some(&callback_id)
    {
        callbacks.remove(component_id);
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

    fn set_player_callback(&self, component_id: &str, callback_id: u64) -> Result<(), Error> {
        let mut callbacks = EVENT_CALLBACKS
            .lock()
            .map_err(|_| Error::internal("video event callbacks are poisoned".to_string()))?;
        callbacks
            .get_or_insert_with(HashMap::new)
            .insert(component_id.to_string(), callback_id);
        Ok(())
    }
}
