//! Video-player command routing for Windows.
//!
//! The logic layer's video context (`page.video`) binds a player
//! by native-component id and dispatches [`VideoPlayerCommand`]s through it.
//! Native players are owned by the shell's native components, which the
//! platform layer cannot see; commands go through `WindowsNativeComponents`.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::traits::video_player::{
    NativeVideoPlayers, VideoPlayerCommand, VideoPlayerHandle, VideoPlayerHandleImpl,
};

use super::app::Platform;
use lingxia_error::Error;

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
    super::shell::native_components()
        .map_err(|err| err.message().to_string())?
        .dispatch_video(component_id, command)
}

impl NativeVideoPlayers for Platform {
    fn bind_player(&self, component_id: &str) -> Result<Box<dyn VideoPlayerHandle>, Error> {
        let components = super::shell::native_components()?;
        let component_id = component_id.to_string();
        Ok(Box::new(VideoPlayerHandleImpl::new(move |command| {
            components
                .dispatch_video(&component_id, &command)
                .map_err(Error::internal)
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
