use crate::subscription::Subscription;
use lingxia_error::Error;
use lingxia_messaging::CallbackResult;

#[derive(Debug, Clone, PartialEq)]
pub enum VideoPlayerCommand {
    Play,
    Pause,
    /// Stop playback and release decoder resources immediately if possible.
    Stop,
    /// Notify the native player that the current media/segment has ended.
    ///
    /// This is used by stream providers (Rust-side) to surface an authoritative end-of-stream
    /// signal to the native player/controls, even when the decoder pipeline has no reliable
    /// duration-based ended detection.
    NotifyEnded,

    /// Seek to a specific time in seconds.
    Seek {
        position: f64,
    },

    /// Provide an external duration for stream/piped playback (seconds).
    /// Use `0` to clear.
    SetDuration {
        duration: f64,
    },

    EnterFullscreen,

    ExitFullscreen,
}

/// Handle to a native component video player instance.
/// Commands go through this handle without needing to re-specify the component ID.
/// Note: Native component lifecycle is owned by the UI layer, not Rust.
pub trait VideoPlayerHandle: Send + Sync {
    /// Dispatch a control command to this player.
    fn dispatch(&self, command: VideoPlayerCommand) -> Result<(), Error>;
}

/// Generic video player handle implementation.
/// Platform implementations provide a dispatch callback.
pub struct VideoPlayerHandleImpl<D>
where
    D: Fn(VideoPlayerCommand) -> Result<(), Error> + Send + Sync,
{
    dispatch_fn: D,
}

impl<D> VideoPlayerHandleImpl<D>
where
    D: Fn(VideoPlayerCommand) -> Result<(), Error> + Send + Sync,
{
    pub fn new(dispatch_fn: D) -> Self {
        Self { dispatch_fn }
    }
}

impl<D> VideoPlayerHandle for VideoPlayerHandleImpl<D>
where
    D: Fn(VideoPlayerCommand) -> Result<(), Error> + Send + Sync,
{
    fn dispatch(&self, command: VideoPlayerCommand) -> Result<(), Error> {
        (self.dispatch_fn)(command)
    }
}

/// Platform-facing API for binding to native component video instances.
/// Note: Native player creation is handled by the UI layer, not Rust.
#[doc(hidden)]
pub trait NativeVideoPlayers: Send + Sync + 'static {
    /// Bind to an existing native player.
    ///
    /// Returns a handle for dispatching commands to the player.
    /// The native player must already be created by the UI layer (native component).
    fn bind_player(&self, component_id: &str) -> Result<Box<dyn VideoPlayerHandle>, Error>;

    /// Point the component's native events at `callback_id`, replacing any
    /// earlier one; callers use [`VideoPlayerEvents::player_events`].
    #[doc(hidden)]
    fn set_player_callback(&self, component_id: &str, callback_id: u64) -> Result<(), Error>;
}

/// One event a native player reports: `event` is the DOM-style name
/// (`play`, `waiting`, `unmount`, ..); `reason` and `time` come from its detail.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoPlayerEvent {
    pub event: String,
    pub reason: Option<String>,
    /// Seconds, from `time`, else `currentTime`; finite and not negative.
    pub time: Option<f64>,
    /// Seconds, from `currentTime`, else `time`, else `position`; finite and
    /// not negative.
    pub position: Option<f64>,
}

impl VideoPlayerEvent {
    fn from_native(json: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        let event = value.get("event")?.as_str()?.to_string();
        let detail = value.get("detail");
        let seconds = |keys: &[&str]| {
            let detail = detail?;
            keys.iter()
                .find_map(|key| detail.get(*key))
                .and_then(|time| time.as_f64())
                .filter(|time| time.is_finite() && *time >= 0.0)
        };
        Some(Self {
            event,
            reason: detail
                .and_then(|detail| detail.get("reason"))
                .and_then(|reason| reason.as_str())
                .map(str::to_string),
            time: seconds(&["time", "currentTime"]),
            position: seconds(&["currentTime", "time", "position"]),
        })
    }
}

/// A component's player events. The latest subscription replaces earlier ones.
pub trait VideoPlayerEvents {
    fn player_events(&self, component_id: &str) -> Result<Subscription<VideoPlayerEvent>, Error>;
}

impl<P: NativeVideoPlayers + ?Sized> VideoPlayerEvents for P {
    fn player_events(&self, component_id: &str) -> Result<Subscription<VideoPlayerEvent>, Error> {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU64, Ordering};

        let registered = Arc::new(AtomicU64::new(0));
        let on_drop = registered.clone();
        let (tx, subscription) = Subscription::channel(move || {
            lingxia_messaging::remove_callback(on_drop.load(Ordering::Acquire));
        });
        let callback_id = lingxia_messaging::register_handler(move |result| {
            if let CallbackResult::Success(json) = result
                && let Some(event) = VideoPlayerEvent::from_native(&json)
            {
                let _ = tx.send(event);
            }
        });
        registered.store(callback_id, Ordering::Release);
        self.set_player_callback(component_id, callback_id)?;
        Ok(subscription)
    }
}

#[cfg(test)]
mod tests {
    use super::VideoPlayerEvent;

    #[test]
    fn native_events_keep_what_the_video_context_reads() {
        let event = VideoPlayerEvent::from_native(
            r#"{"event":"seeking","detail":{"currentTime":2.5,"reason":"user"}}"#,
        )
        .unwrap();
        assert_eq!(event.event, "seeking");
        assert_eq!(event.reason.as_deref(), Some("user"));
        assert_eq!(event.time, Some(2.5));
        assert_eq!(event.position, Some(2.5));
        let event =
            VideoPlayerEvent::from_native(r#"{"event":"pause","detail":{"position":4}}"#).unwrap();
        assert_eq!((event.time, event.position), (None, Some(4.0)));
        let event = VideoPlayerEvent::from_native(r#"{"event":"x","detail":{"time":-1}}"#).unwrap();
        assert_eq!(event.time, None);
        assert!(VideoPlayerEvent::from_native(r#"{"detail":{}}"#).is_none());
    }
}
