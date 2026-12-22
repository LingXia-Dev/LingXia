//! The coordinator's worker thread and its handles.

use super::coordinator::{
    Coordinator, HostEvent, Input, MediaKeys, MediaOwner, MediaTarget, OwnerId, PlayerCommand,
    PlayerEvent, PlayerOptions, PlayerSnapshot, SoundEvent, SoundOptions, VoiceParams,
};
use super::types::{AudioError, AudioErrorCode, PlayerStatus, Route};
use lingxia_platform::traits::audio::{AudioBackend, AudioDeviceCapabilities};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::oneshot;

pub struct AudioRuntime {
    tx: Sender<Input>,
    route: Arc<Mutex<Route>>,
    media_keys: Arc<Mutex<MediaKeys>>,
    capabilities: AudioDeviceCapabilities,
    next_id: AtomicU64,
}

pub struct PlayerHandle {
    pub id: u64,
    pub shared: Arc<Mutex<PlayerSnapshot>>,
    pub events: UnboundedReceiver<PlayerEvent>,
}

pub struct SoundHandle {
    pub id: u64,
    pub events: UnboundedReceiver<SoundEvent>,
    pub loaded: oneshot::Receiver<Result<u64, AudioError>>,
}

static RUNTIME: OnceLock<Result<AudioRuntime, AudioError>> = OnceLock::new();

/// Start the coordinator once per process, attached to `backend`.
pub fn start(backend: Arc<dyn AudioBackend>) -> Result<&'static AudioRuntime, AudioError> {
    RUNTIME
        .get_or_init(|| AudioRuntime::spawn(backend))
        .as_ref()
        .map_err(Clone::clone)
}

/// The running coordinator, once the host has started it.
pub fn get() -> Option<&'static AudioRuntime> {
    RUNTIME.get().and_then(|runtime| runtime.as_ref().ok())
}

/// Where a fast-forward (`true`) or rewind on player `owner`, at `position` of `duration`
/// seconds, goes; `None` while a held key waits out its interval. `repeat` marks a held key.
pub type MediaSeek =
    fn(owner: &str, position: f64, duration: f64, forward: bool, repeat: bool) -> Option<f64>;

impl AudioRuntime {
    fn spawn(backend: Arc<dyn AudioBackend>) -> Result<Self, AudioError> {
        let capabilities = backend.audio_capabilities();
        let route = Arc::new(Mutex::new(Route::default()));
        let (tx, rx) = mpsc::channel::<Input>();
        let sink_backend = backend.clone();
        let sink = Box::new(move |command| {
            if let super::protocol::Command::VideoPause { ref component_id } = command
                && let Some(gpu_key) = component_id.strip_prefix("gpu:")
            {
                let _ = lingxia_platform::traits::audio::pause_gpu_video(gpu_key);
                return;
            }
            if let super::protocol::Command::WebAudioInterrupt {
                ref key,
                interrupted,
            } = command
            {
                let _ = lingxia_platform::traits::audio::interrupt_web_audio(key, interrupted);
                return;
            }
            if let Err(error) = sink_backend.send(&command) {
                log::warn!("audio command rejected by the platform: {error}");
            }
        });
        let mut coordinator = Coordinator::new(sink, capabilities, route.clone());
        let media_keys = coordinator.media_keys();
        std::thread::Builder::new()
            .name("lx-audio".into())
            .spawn(move || {
                while let Ok(input) = rx.recv() {
                    coordinator.handle(input);
                }
            })
            .map_err(|error| {
                AudioError::new(
                    AudioErrorCode::DecodeFailed,
                    format!("audio worker failed to start: {error}"),
                )
            })?;

        let mut native = backend.attach().map_err(|error| {
            log::warn!("audio backend did not attach: {error}");
            AudioError::new(
                AudioErrorCode::DecodeFailed,
                format!("audio backend did not attach: {error}"),
            )
        })?;
        let events = tx.clone();
        // The runtime lives for the process, so the subscription never drops.
        std::thread::Builder::new()
            .name("lx-audio-events".into())
            .spawn(move || {
                while let Some(event) = native.blocking_next() {
                    if events.send(Input::Native(event)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| {
                AudioError::new(
                    AudioErrorCode::DecodeFailed,
                    format!("audio event thread failed to start: {error}"),
                )
            })?;
        Ok(Self {
            tx,
            route,
            media_keys,
            capabilities,
            next_id: AtomicU64::new(1),
        })
    }

    fn post(&self, input: Input) {
        let _ = self.tx.send(input);
    }

    pub fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    pub fn capabilities(&self) -> AudioDeviceCapabilities {
        self.capabilities
    }

    pub fn route(&self) -> Route {
        self.route.lock().map(|r| r.clone()).unwrap_or_default()
    }

    /// `visible`: whether the lxapp is in front now; later changes go through
    /// [`Self::set_owner_visible`].
    pub fn register_owner(&self, visible: bool) -> (OwnerId, UnboundedReceiver<HostEvent>) {
        let owner = self.next_id();
        let (tx, rx) = unbounded_channel();
        self.post(Input::RegisterOwner { owner, tx, visible });
        (owner, rx)
    }

    pub fn set_owner_visible(&self, owner: OwnerId, visible: bool) {
        self.post(Input::OwnerVisible { owner, visible });
    }

    pub fn shutdown_owner(&self, owner: OwnerId) {
        self.post(Input::OwnerShutdown { owner });
    }

    pub fn create_player(&self, owner: OwnerId, options: PlayerOptions) -> PlayerHandle {
        let id = self.next_id();
        let shared = Arc::new(Mutex::new(PlayerSnapshot::new(&options, self.route())));
        let (tx, events) = unbounded_channel();
        self.post(Input::CreatePlayer {
            id,
            owner,
            options,
            shared: shared.clone(),
            tx,
        });
        PlayerHandle { id, shared, events }
    }

    pub fn player_command(&self, id: u64, req: u64, command: PlayerCommand) {
        self.post(Input::Player { id, req, command });
    }

    /// Sends unbound media key `name` (`MediaPlayPause`…) to the player or GPU `<video>` that
    /// sounds, else to the one that last did; a video away (its page hidden, its box out of view)
    /// leaves it to the `lx.audio` player that last sounded. False when nothing takes it.
    pub fn media_key(
        &self,
        name: &str,
        repeat: bool,
        video: VideoMediaKey,
        seek: MediaSeek,
    ) -> bool {
        let keys = self
            .media_keys
            .lock()
            .map(|keys| keys.clone())
            .unwrap_or_default();
        match route_media_key(&keys, name, repeat, video, seek) {
            MediaKeyRoute::Declined => false,
            MediaKeyRoute::Taken => true,
            MediaKeyRoute::Player(id, command) => {
                self.player_command(id, self.next_id(), command);
                true
            }
        }
    }

    pub fn load_sound(&self, owner: OwnerId, options: SoundOptions, path: String) -> SoundHandle {
        let id = self.next_id();
        let (tx, events) = unbounded_channel();
        let (reply, loaded) = oneshot::channel();
        self.post(Input::LoadSound {
            id,
            owner,
            options,
            path,
            tx,
            reply,
        });
        SoundHandle { id, events, loaded }
    }

    pub fn play_voice(&self, sound: u64, params: VoiceParams) -> u64 {
        let voice = self.next_id();
        self.post(Input::PlayVoice {
            id: sound,
            voice,
            params,
        });
        voice
    }

    pub fn stop_voice(&self, sound: u64, voice: u64) {
        self.post(Input::StopVoice { id: sound, voice });
    }

    pub fn stop_all_voices(&self, sound: u64) {
        self.post(Input::StopAllVoices { id: sound });
    }

    pub fn dispose_sound(&self, sound: u64) {
        self.post(Input::DisposeSound { id: sound });
    }
}

/// What a GPU `<video>` did with a media key. It mirrors lingxia-view's `MediaKeyOutcome`:
/// neither crate depends on the other, so the host maps one onto the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoKey {
    Taken,
    /// The video has no such command (next track, a seek on a live stream): the key is spent.
    NoSuchCommand,
    /// Its page is hidden or its box out of view: the key goes to the player that last sounded.
    Away,
}

/// Media key `name` on video `key`. `repeat` marks a held key.
pub type VideoMediaKey = fn(key: &str, name: &str, repeat: bool) -> VideoKey;

#[derive(Debug, PartialEq)]
enum MediaKeyRoute {
    Declined,
    /// Taken with nothing to send: a video took it, or a held key waits.
    Taken,
    Player(u64, PlayerCommand),
}

fn route_media_key(
    keys: &MediaKeys,
    name: &str,
    repeat: bool,
    video: VideoMediaKey,
    seek: MediaSeek,
) -> MediaKeyRoute {
    if let Some(MediaTarget {
        owner: MediaOwner::Video(key),
        ..
    }) = &keys.owner
    {
        match video(key, name, repeat) {
            VideoKey::Taken => return MediaKeyRoute::Taken,
            VideoKey::NoSuchCommand => return MediaKeyRoute::Declined,
            VideoKey::Away => {}
        }
    }
    let Some(MediaTarget {
        owner: MediaOwner::Player(id),
        snapshot: Some(shared),
    }) = &keys.player
    else {
        return MediaKeyRoute::Declined;
    };
    let id = *id;
    let snapshot = shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let playing = snapshot.status == PlayerStatus::Playing;
    let command = match name {
        "MediaPlayPause" if playing => PlayerCommand::Pause,
        "MediaPlayPause" | "MediaPlay" => PlayerCommand::Play,
        "MediaPause" => PlayerCommand::Pause,
        "MediaStop" => PlayerCommand::Stop,
        "MediaTrackNext" if !repeat => PlayerCommand::Next,
        "MediaTrackPrevious" if !repeat => PlayerCommand::Previous,
        "MediaTrackNext" | "MediaTrackPrevious" => return MediaKeyRoute::Taken,
        "MediaFastForward" | "MediaRewind" => {
            let Some(duration) = snapshot.duration_ms else {
                return MediaKeyRoute::Declined;
            };
            let Some(target) = seek(
                &format!("audio:{id}"),
                snapshot.position_ms as f64 / 1000.0,
                duration as f64 / 1000.0,
                name == "MediaFastForward",
                repeat,
            ) else {
                return MediaKeyRoute::Taken;
            };
            PlayerCommand::Seek((target * 1000.0).round() as u64)
        }
        _ => return MediaKeyRoute::Declined,
    };
    if repeat
        && matches!(
            command,
            PlayerCommand::Play | PlayerCommand::Pause | PlayerCommand::Stop
        )
    {
        return MediaKeyRoute::Taken;
    }
    MediaKeyRoute::Player(id, command)
}

#[cfg(test)]
mod media_key_tests {
    use super::*;

    fn keys(owner: MediaOwner, status: PlayerStatus) -> MediaKeys {
        let mut snapshot = PlayerSnapshot::new(&PlayerOptions::default(), Route::default());
        snapshot.status = status;
        snapshot.position_ms = 30_000;
        snapshot.duration_ms = Some(90_000);
        let player = MediaTarget {
            owner: MediaOwner::Player(1),
            snapshot: Some(Arc::new(Mutex::new(snapshot))),
        };
        let owner = match owner {
            MediaOwner::Player(_) => player.clone(),
            video => MediaTarget {
                owner: video,
                snapshot: None,
            },
        };
        MediaKeys {
            owner: Some(owner),
            player: Some(player),
        }
    }

    fn takes(_: &str, _: &str, _: bool) -> VideoKey {
        VideoKey::Taken
    }

    fn away(_: &str, _: &str, _: bool) -> VideoKey {
        VideoKey::Away
    }

    /// A visible video playing a live stream: no next track, no seek.
    fn live(_: &str, name: &str, _: bool) -> VideoKey {
        match name {
            "MediaPlayPause" | "MediaPlay" | "MediaPause" | "MediaStop" => VideoKey::Taken,
            _ => VideoKey::NoSuchCommand,
        }
    }

    fn step(_: &str, position: f64, _: f64, forward: bool, _: bool) -> Option<f64> {
        Some(position + if forward { 10.0 } else { -10.0 })
    }

    #[test]
    fn a_key_the_owning_video_is_away_for_reaches_the_player_that_last_sounded() {
        let video = MediaOwner::Video("1/hero".into());
        let paused = keys(video.clone(), PlayerStatus::Paused);
        assert_eq!(
            route_media_key(&paused, "MediaPlayPause", false, takes, step),
            MediaKeyRoute::Taken
        );
        assert_eq!(
            route_media_key(&paused, "MediaPlayPause", false, away, step),
            MediaKeyRoute::Player(1, PlayerCommand::Play),
            "a hidden page's video leaves play/pause to the paused player"
        );
        assert_eq!(
            route_media_key(&paused, "MediaFastForward", false, away, step),
            MediaKeyRoute::Player(1, PlayerCommand::Seek(40_000))
        );
        let alone = MediaKeys {
            owner: paused.owner.clone(),
            player: None,
        };
        assert_eq!(
            route_media_key(&alone, "MediaPlayPause", false, away, step),
            MediaKeyRoute::Declined,
            "with no player the key stays the system's"
        );
    }

    #[test]
    fn a_visible_video_without_the_command_keeps_the_key_from_the_player() {
        let video = MediaOwner::Video("1/hero".into());
        let paused = keys(video, PlayerStatus::Paused);
        assert_eq!(
            route_media_key(&paused, "MediaTrackNext", false, live, step),
            MediaKeyRoute::Declined,
            "a video has no next track, and the paused player must not skip one"
        );
        assert_eq!(
            route_media_key(&paused, "MediaFastForward", false, live, step),
            MediaKeyRoute::Declined,
            "a live stream does not seek, and the paused player must not either"
        );
        assert_eq!(
            route_media_key(&paused, "MediaPlayPause", false, live, step),
            MediaKeyRoute::Taken
        );
    }

    #[test]
    fn a_player_owner_takes_keys_without_asking_a_video() {
        let playing = keys(MediaOwner::Player(1), PlayerStatus::Playing);
        assert_eq!(
            route_media_key(&playing, "MediaPlayPause", false, takes, step),
            MediaKeyRoute::Player(1, PlayerCommand::Pause)
        );
        assert_eq!(
            route_media_key(&playing, "MediaPlayPause", true, takes, step),
            MediaKeyRoute::Taken,
            "a held play/pause toggles once"
        );
        assert_eq!(
            route_media_key(&playing, "MediaRecord", false, takes, step),
            MediaKeyRoute::Declined
        );
    }
}
