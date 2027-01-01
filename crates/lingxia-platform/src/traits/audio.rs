//! The native half of host audio. Commands and events are typed here and
//! travel as `{"op": ..}` / `{"event": ..}` JSON to and from the natives.
//!
//! Commands are fire-and-forget and must be applied in order. Every outcome a
//! command can have comes back as an event; `req` ties a load or seek result
//! to the request that asked for it, so a superseded request's late answer is
//! ignored.

use crate::subscription::Subscription;
use lingxia_error::Error;
use lingxia_messaging::CallbackResult;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Output hardware the device has, read once per Logic context for
/// `lx.supports`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioDeviceCapabilities {
    pub earpiece: bool,
    pub proximity: bool,
}

/// The audio session the host audio coordinator (`lingxia_media::audio`)
/// drives. `send` must not deliver an event synchronously: the coordinator
/// runs on one worker thread and treats events as input posted after the
/// command returns.
pub trait AudioBackend: Send + Sync + 'static {
    fn audio_capabilities(&self) -> AudioDeviceCapabilities;

    /// Start delivering native audio events. The first event is the current route.
    fn attach(&self) -> Result<Subscription<AudioEvent>, Error>;

    /// Deliver one command, in order, without waiting for its effect.
    fn send(&self, command: &AudioCommand) -> Result<(), Error>;
}

/// The callback-id form each platform implements; callers use [`AudioBackend`].
#[doc(hidden)]
pub trait NativeAudio: Send + Sync + 'static {
    fn audio_capabilities(&self) -> AudioDeviceCapabilities;

    /// Hand native the persistent callback that receives every audio event.
    /// Native answers with an initial `route` event.
    fn audio_attach(&self, event_callback_id: u64) -> Result<(), Error>;

    fn audio_send(&self, command_json: &str) -> Result<(), Error>;
}

impl<P: NativeAudio> AudioBackend for P {
    fn audio_capabilities(&self) -> AudioDeviceCapabilities {
        NativeAudio::audio_capabilities(self)
    }

    fn attach(&self) -> Result<Subscription<AudioEvent>, Error> {
        let (tx, subscription) = Subscription::channel(|| {
            let id = EVENT_CALLBACK.swap(0, std::sync::atomic::Ordering::AcqRel);
            if id != 0 {
                lingxia_messaging::remove_callback(id);
            }
        });
        let callback_id = lingxia_messaging::register_handler(move |result| {
            let CallbackResult::Success(json) = result else {
                return;
            };
            match serde_json::from_str::<AudioEvent>(&json) {
                Ok(event) => {
                    let _ = tx.send(event);
                }
                Err(error) => log::warn!("unrecognized audio event {json}: {error}"),
            }
        });
        set_audio_event_callback(callback_id);
        self.audio_attach(callback_id)?;
        Ok(subscription)
    }

    fn send(&self, command: &AudioCommand) -> Result<(), Error> {
        let json = serde_json::to_string(command).map_err(|error| {
            Error::internal(format!("audio command does not serialize: {error}"))
        })?;
        self.audio_send(&json)
    }
}

/// What native says about the recording `record.start` named, as the id's callback value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordStatus {
    /// Permission is granted; the input is opening.
    Opening,
    /// No permission, or a privacy switch turned off, also while it records.
    Denied,
    /// The device has no microphone.
    Missing,
    /// The input did not open, or went away.
    Failed,
    /// A call or another app took the audio.
    Interrupted,
}

impl RecordStatus {
    pub fn from_native(word: &str) -> Self {
        match word {
            "opening" => Self::Opening,
            "denied" => Self::Denied,
            "missing" => Self::Missing,
            "interrupted" => Self::Interrupted,
            _ => Self::Failed,
        }
    }
}

// A single foreground recorder owns the input. A late packet must never reach its successor.
type PcmSink = std::sync::Arc<dyn Fn(u32, usize, Vec<u8>) -> bool + Send + Sync>;
static PCM: std::sync::Mutex<Option<(u64, PcmSink)>> = std::sync::Mutex::new(None);

pub fn attach_pcm(id: u64, sink: PcmSink) {
    *PCM.lock().unwrap() = Some((id, sink));
}

pub fn detach_pcm(id: u64) {
    let mut current = PCM.lock().unwrap();
    if current.as_ref().is_some_and(|(owner, _)| *owner == id) {
        current.take();
    }
}

pub fn deliver_pcm(id: u64, rate: u32, channels: u32, bytes: Vec<u8>) -> bool {
    let Some((owner, sink)) = PCM.lock().unwrap().clone() else {
        return false;
    };
    id == owner && sink(rate, channels as usize, bytes)
}

static EVENT_CALLBACK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Remember the coordinator's event callback for natives that live in Rust
/// (the Windows backend, Rust-hosted video players).
fn set_audio_event_callback(callback_id: u64) {
    EVENT_CALLBACK.store(callback_id, std::sync::atomic::Ordering::Release);
}

/// Post one native audio event. False until the coordinator has attached.
pub fn emit_audio_event(event_json: String) -> bool {
    let id = EVENT_CALLBACK.load(std::sync::atomic::Ordering::Acquire);
    id != 0 && lingxia_messaging::invoke_callback(id, Ok(event_json))
}

/// A native video started or stopped producing audible output. Muted video
/// reports `false`: it does not take audio focus.
pub fn notify_video_audible(component_id: &str, audible: bool) -> bool {
    emit_audio_event(
        serde_json::json!({
            "event": "video",
            "componentId": component_id,
            "playing": audible,
        })
        .to_string(),
    )
}

pub type GpuVideoPauser = fn(&str) -> bool;

static GPU_VIDEO_PAUSER: std::sync::OnceLock<GpuVideoPauser> = std::sync::OnceLock::new();

/// Register the in-process GPU `<video>` pauser so focus loss pauses GPU
/// players directly.
pub fn set_gpu_video_pauser(pauser: GpuVideoPauser) {
    let _ = GPU_VIDEO_PAUSER.set(pauser);
}

/// Pause a GPU `<video>` player (`component_id` stripped of `"gpu:"`).
pub fn pause_gpu_video(key: &str) -> bool {
    GPU_VIDEO_PAUSER.get().is_some_and(|pauser| pauser(key))
}

/// A View lxapp's Web Audio (`key` is `view:<app>`) started or stopped sounding. Its
/// `playback` session holds `exclusive` focus; otherwise it mixes.
pub fn notify_web_audio(key: &str, exclusive: bool, playing: bool) -> bool {
    emit_audio_event(
        serde_json::json!({
            "event": "webAudio",
            "key": key,
            "focus": if exclusive { "exclusive" } else { "mix" },
            "playing": playing,
        })
        .to_string(),
    )
}

pub type WebAudioInterrupter = fn(&str, bool) -> bool;

static WEB_AUDIO_INTERRUPTER: std::sync::OnceLock<WebAudioInterrupter> = std::sync::OnceLock::new();

/// Register the in-process Web Audio mixer, which the coordinator interrupts and releases.
pub fn set_web_audio_interrupter(interrupter: WebAudioInterrupter) {
    let _ = WEB_AUDIO_INTERRUPTER.set(interrupter);
}

/// Interrupt (or release) one lxapp's Web Audio.
pub fn interrupt_web_audio(key: &str, interrupted: bool) -> bool {
    WEB_AUDIO_INTERRUPTER
        .get()
        .is_some_and(|interrupter| interrupter(key, interrupted))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Focus {
    #[default]
    Exclusive,
    Duck,
    Mix,
}

impl Focus {
    fn rank(self) -> u8 {
        match self {
            Focus::Mix => 0,
            Focus::Duck => 1,
            Focus::Exclusive => 2,
        }
    }

    pub fn stronger(self, other: Focus) -> Focus {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Focus::Exclusive => "exclusive",
            Focus::Duck => "duck",
            Focus::Mix => "mix",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteOutput {
    #[default]
    Speaker,
    Earpiece,
    Headphones,
    Bluetooth,
    Usb,
    Hdmi,
    Airplay,
    Other,
}

impl RouteOutput {
    pub fn as_str(self) -> &'static str {
        match self {
            RouteOutput::Speaker => "speaker",
            RouteOutput::Earpiece => "earpiece",
            RouteOutput::Headphones => "headphones",
            RouteOutput::Bluetooth => "bluetooth",
            RouteOutput::Usb => "usb",
            RouteOutput::Hdmi => "hdmi",
            RouteOutput::Airplay => "airplay",
            RouteOutput::Other => "other",
        }
    }

    /// Speaker and earpiece are the built-in route; requested output only
    /// applies there.
    pub fn is_built_in(self) -> bool {
        matches!(self, RouteOutput::Speaker | RouteOutput::Earpiece)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteReason {
    #[serde(alias = "deviceAdded")]
    DeviceAdded,
    #[serde(alias = "deviceRemoved")]
    DeviceRemoved,
    Override,
    Proximity,
    #[default]
    Other,
}

impl RouteReason {
    pub fn as_str(self) -> &'static str {
        match self {
            RouteReason::DeviceAdded => "device_added",
            RouteReason::DeviceRemoved => "device_removed",
            RouteReason::Override => "override",
            RouteReason::Proximity => "proximity",
            RouteReason::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InterruptionPhase {
    Began,
    Ended,
}

impl InterruptionPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            InterruptionPhase::Began => "began",
            InterruptionPhase::Ended => "ended",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InterruptionReason {
    #[default]
    System,
    Call,
    OtherApp,
    FocusTaken,
    AppHidden,
    /// This app is recording.
    Recording,
}

impl InterruptionReason {
    pub fn as_str(self) -> &'static str {
        match self {
            InterruptionReason::System => "system",
            InterruptionReason::Call => "call",
            InterruptionReason::OtherApp => "otherApp",
            InterruptionReason::FocusTaken => "focusTaken",
            InterruptionReason::AppHidden => "appHidden",
            InterruptionReason::Recording => "recording",
        }
    }
}

/// Session output on the built-in route. External devices always win.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionOutput {
    #[default]
    Speaker,
    Earpiece,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "op", rename_all_fields = "camelCase")]
pub enum AudioCommand {
    /// Ask for the microphone and send its samples through `deliver_pcm`, a [`RecordStatus`]
    /// word through the callback `id` names.
    #[serde(rename = "record.start")]
    RecordStart { id: u64 },
    /// Nothing is recorded after it, a prompt still up included. The microphone is free before a
    /// later `record.start` opens it.
    #[serde(rename = "record.stop")]
    RecordStop { id: u64 },
    /// `tickMs`: cadence of `player.progress` while playing.
    #[serde(rename = "player.create")]
    PlayerCreate { id: u64, tick_ms: u32 },
    /// Replace the current item. `uri` is an absolute local path or an
    /// http(s) URL. Answered by `player.loaded` or `player.error` with `req`.
    #[serde(rename = "player.load")]
    PlayerLoad {
        id: u64,
        req: u64,
        uri: String,
        headers: BTreeMap<String, String>,
        mime_type: Option<String>,
        start_ms: u64,
    },
    /// Answered by `player.playing` once audio renders.
    #[serde(rename = "player.play")]
    PlayerPlay { id: u64 },
    #[serde(rename = "player.pause")]
    PlayerPause { id: u64 },
    /// Answered by `player.seeked` with `req`.
    #[serde(rename = "player.seek")]
    PlayerSeek { id: u64, req: u64, position_ms: u64 },
    /// Release the item and its decoder; the player stays usable.
    #[serde(rename = "player.unload")]
    PlayerUnload { id: u64 },
    /// Effective volume (mute already applied), 0..1.
    #[serde(rename = "player.volume")]
    PlayerVolume { id: u64, volume: f64 },
    /// Pitch-preserving rate, 0.5..2. Volume and rate stick to the player
    /// across loads; a backend whose engine resets them reapplies them.
    #[serde(rename = "player.rate")]
    PlayerRate { id: u64, rate: f64 },
    #[serde(rename = "player.dispose")]
    PlayerDispose { id: u64 },
    /// `path` is an absolute local file. Answered by `sound.loaded` or
    /// `sound.error` with `req`.
    #[serde(rename = "sound.load")]
    SoundLoad { id: u64, req: u64, path: String },
    /// `pan` is -1 (left) ..1 (right). A non-looping voice that finishes
    /// reports `sound.ended`.
    #[serde(rename = "sound.play")]
    SoundPlay {
        id: u64,
        voice: u64,
        volume: f64,
        rate: f64,
        pan: f64,
        #[serde(rename = "loop")]
        looping: bool,
    },
    #[serde(rename = "sound.stop")]
    SoundStop { id: u64, voice: u64 },
    #[serde(rename = "sound.dispose")]
    SoundDispose { id: u64 },
    /// The whole platform session. `focus` is the strongest live requirement
    /// (`None` when inactive); `obeySilentSwitch` holds only when every live
    /// participant obeys; `proximity` asks for near/far monitoring.
    #[serde(rename = "session")]
    Session {
        active: bool,
        focus: Option<Focus>,
        obey_silent_switch: bool,
        output: SessionOutput,
        proximity: bool,
    },
    /// Pause a native video that lost focus, as if its user paused it.
    #[serde(rename = "video.pause")]
    VideoPause { component_id: String },
    /// Silence (or release) a View lxapp's Web Audio; handled in process, never sent to a backend.
    #[serde(rename = "webAudio.interrupt")]
    WebAudioInterrupt { key: String, interrupted: bool },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "event", rename_all_fields = "camelCase")]
pub enum AudioEvent {
    #[serde(rename = "player.loaded")]
    PlayerLoaded {
        id: u64,
        req: u64,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
    #[serde(rename = "player.playing")]
    PlayerPlaying {
        id: u64,
        #[serde(default)]
        position_ms: Option<u64>,
    },
    /// Native paused on its own (or confirms a pause) at `positionMs`.
    #[serde(rename = "player.paused")]
    PlayerPaused {
        id: u64,
        #[serde(default)]
        position_ms: Option<u64>,
    },
    #[serde(rename = "player.seeked")]
    PlayerSeeked { id: u64, req: u64, position_ms: u64 },
    #[serde(rename = "player.progress")]
    PlayerProgress {
        id: u64,
        position_ms: u64,
        #[serde(default)]
        buffered_ms: Option<u64>,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
    #[serde(rename = "player.buffering")]
    PlayerBuffering { id: u64, buffering: bool },
    #[serde(rename = "player.ended")]
    PlayerEnded { id: u64 },
    /// `req` names the load that failed; absent for a playback failure.
    #[serde(rename = "player.error")]
    PlayerError {
        id: u64,
        #[serde(default)]
        req: Option<u64>,
        code: String,
        #[serde(default)]
        message: String,
    },
    #[serde(rename = "sound.loaded")]
    SoundLoaded { id: u64, req: u64, duration_ms: u64 },
    #[serde(rename = "sound.error")]
    SoundError {
        id: u64,
        req: u64,
        code: String,
        #[serde(default)]
        message: String,
    },
    #[serde(rename = "sound.ended")]
    SoundEnded { id: u64, voice: u64 },
    /// Current output. `lost` marks the previous device going away
    /// (unplugged, Bluetooth gone, becoming noisy).
    #[serde(rename = "route")]
    Route {
        output: RouteOutput,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        reason: RouteReason,
        #[serde(default)]
        lost: bool,
    },
    /// An external interruption. `shouldResume` is the OS hint on `ended`.
    #[serde(rename = "interruption")]
    Interruption {
        phase: InterruptionPhase,
        #[serde(default)]
        reason: InterruptionReason,
        #[serde(default)]
        should_resume: bool,
    },
    /// The recorder silences playback while `active`. `shouldResume` is false when something
    /// outside the app ended the recording and may still hold the audio.
    #[serde(rename = "recording")]
    Recording {
        active: bool,
        #[serde(default)]
        should_resume: bool,
    },
    #[serde(rename = "proximity")]
    Proximity { near: bool },
    /// A native video became audible (`playing`) or stopped being audible.
    #[serde(rename = "video")]
    Video { component_id: String, playing: bool },
    /// A View lxapp's Web Audio started or stopped sounding.
    #[serde(rename = "webAudio")]
    WebAudio {
        key: String,
        focus: Focus,
        playing: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_serialize_with_op_and_camel_case_fields() {
        let json = serde_json::to_value(AudioCommand::PlayerSeek {
            id: 3,
            req: 9,
            position_ms: 1500,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({"op": "player.seek", "id": 3, "req": 9, "positionMs": 1500})
        );
        let json = serde_json::to_value(AudioCommand::Session {
            active: true,
            focus: Some(Focus::Duck),
            obey_silent_switch: false,
            output: SessionOutput::Earpiece,
            proximity: true,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({"op": "session", "active": true, "focus": "duck",
                "obeySilentSwitch": false, "output": "earpiece", "proximity": true})
        );
        let json = serde_json::to_value(AudioCommand::SoundPlay {
            id: 1,
            voice: 2,
            volume: 1.0,
            rate: 1.0,
            pan: -0.5,
            looping: true,
        })
        .unwrap();
        assert_eq!(json["loop"], true);
        assert_eq!(json["op"], "sound.play");
    }

    #[test]
    fn events_parse_with_defaults() {
        let event: AudioEvent =
            serde_json::from_str(r#"{"event":"route","output":"bluetooth","name":"AirPods"}"#)
                .unwrap();
        assert_eq!(
            event,
            AudioEvent::Route {
                output: RouteOutput::Bluetooth,
                name: Some("AirPods".into()),
                reason: RouteReason::Other,
                lost: false,
            }
        );
        let event: AudioEvent = serde_json::from_str(
            r#"{"event":"player.error","id":4,"code":"network","message":"offline"}"#,
        )
        .unwrap();
        assert!(matches!(event, AudioEvent::PlayerError { req: None, .. }));
        let event: AudioEvent =
            serde_json::from_str(r#"{"event":"interruption","phase":"ended","shouldResume":true}"#)
                .unwrap();
        assert_eq!(
            event,
            AudioEvent::Interruption {
                phase: InterruptionPhase::Ended,
                reason: InterruptionReason::System,
                should_resume: true,
            }
        );
        let event: AudioEvent =
            serde_json::from_str(r#"{"event":"recording","active":false,"shouldResume":true}"#)
                .unwrap();
        assert_eq!(
            event,
            AudioEvent::Recording {
                active: false,
                should_resume: true,
            }
        );
    }
}
