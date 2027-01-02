//! Host-wide audio coordinator: focus, session, routes, interruptions, and
//! every player's state machine. Runs on one worker thread; every input is a
//! JS command or a native event, every output is a backend command or an
//! event to an owner's Logic context.

use super::protocol::{Command, NativeEvent};
use super::session::{self, Requirement, SessionSpec};
use super::types::{
    AudioError, AudioErrorCode, Focus, Interruption, InterruptionPhase, InterruptionReason,
    OutputRequest, PlayerStatus, Repeat, Route, RouteChange, RouteReason,
};
use lingxia_platform::traits::audio::AudioDeviceCapabilities;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use tokio::sync::{mpsc::UnboundedSender, oneshot};

pub type OwnerId = u64;

/// `previous()` restarts the current item past this point.
const RESTART_THRESHOLD_MS: u64 = 3_000;

#[derive(Debug, Clone)]
pub struct PlayerOptions {
    pub focus: Focus,
    pub obey_silent_switch: bool,
    pub output: OutputRequest,
    pub proximity: bool,
    pub resume_after_interruption: bool,
    pub volume: f64,
    pub rate: f64,
    pub repeat: Repeat,
    pub time_update_interval_ms: u32,
}

impl Default for PlayerOptions {
    fn default() -> Self {
        Self {
            focus: Focus::Exclusive,
            obey_silent_switch: false,
            output: OutputRequest::Auto,
            proximity: false,
            resume_after_interruption: false,
            volume: 1.0,
            rate: 1.0,
            repeat: Repeat::Off,
            time_update_interval_ms: 250,
        }
    }
}

/// A queue item after source resolution: an absolute path or http(s) URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    pub uri: String,
    pub headers: BTreeMap<String, String>,
    pub mime_type: Option<String>,
    pub start_ms: u64,
}

/// What an unbound media key commands: the player or GPU `<video>` playing with sound that
/// started last, else the one that last did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaOwner {
    Player(u64),
    /// A GPU `<video>` by its player key.
    Video(String),
}

/// The published [`MediaOwner`], with a player's live snapshot.
#[derive(Clone)]
pub(crate) struct MediaTarget {
    pub owner: MediaOwner,
    pub snapshot: Option<Arc<Mutex<PlayerSnapshot>>>,
}

/// Who media keys command, kept current after every input.
#[derive(Clone, Default)]
pub(crate) struct MediaKeys {
    pub owner: Option<MediaTarget>,
    /// The `lx.audio` player that sounds or last did: it takes a key the owning video declines.
    pub player: Option<MediaTarget>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerCommand {
    SetQueue {
        items: Vec<QueueEntry>,
        start_index: usize,
        autoplay: bool,
    },
    Play,
    Pause,
    Stop,
    Seek(u64),
    Next,
    Previous,
    SkipTo(usize),
    /// Volume, mute, rate, and repeat are written to the shared snapshot by
    /// the caller first, so the synchronous setter is visible at once; this
    /// applies them natively and emits `state`.
    ApplySettings,
    SetOutput(OutputRequest),
    Dispose,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Done,
    Loaded {
        duration_ms: Option<u64>,
        index: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemReason {
    Load,
    Auto,
    Next,
    Previous,
    Skip,
}

impl ItemReason {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemReason::Load => "load",
            ItemReason::Auto => "auto",
            ItemReason::Next => "next",
            ItemReason::Previous => "previous",
            ItemReason::Skip => "skip",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerSnapshot {
    pub status: PlayerStatus,
    pub buffering: bool,
    pub seeking: bool,
    pub position_ms: u64,
    pub position_at: Instant,
    pub duration_ms: Option<u64>,
    pub buffered_ms: u64,
    pub index: Option<usize>,
    /// The `SetQueue` request whose items `index` points into; 0 before any.
    pub queue_req: u64,
    pub volume: f64,
    pub muted: bool,
    pub rate: f64,
    pub repeat: Repeat,
    pub output: OutputRequest,
    pub route: Route,
    pub error: Option<AudioError>,
}

impl PlayerSnapshot {
    pub fn new(options: &PlayerOptions, route: Route) -> Self {
        Self {
            status: PlayerStatus::Idle,
            buffering: false,
            seeking: false,
            position_ms: 0,
            position_at: Instant::now(),
            duration_ms: None,
            buffered_ms: 0,
            index: None,
            queue_req: 0,
            volume: options.volume,
            muted: false,
            rate: options.rate,
            repeat: options.repeat,
            output: options.output,
            route,
            error: None,
        }
    }

    /// Position extrapolated from the last native report while audio renders.
    pub fn position_now(&self) -> u64 {
        if self.status != PlayerStatus::Playing || self.buffering || self.seeking {
            return self.position_ms;
        }
        let elapsed = self.position_at.elapsed().as_millis() as f64 * self.rate;
        let position = self.position_ms + elapsed as u64;
        match self.duration_ms {
            Some(duration) => position.min(duration),
            None => position,
        }
    }

    fn effective_volume(&self) -> f64 {
        if self.muted { 0.0 } else { self.volume }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    /// Every transition, and a position tick at the player's update
    /// interval while it plays.
    State(PlayerSnapshot),
    Item {
        index: usize,
        reason: ItemReason,
    },
    Error {
        error: AudioError,
        index: Option<usize>,
    },
    Interruption(Interruption),
    /// Completes the JS command `req`, after the events it caused.
    Reply {
        req: u64,
        result: Result<Reply, AudioError>,
    },
}

#[derive(Debug, Clone)]
pub enum HostEvent {
    Route(RouteChange),
}

#[derive(Debug, Clone, Copy)]
pub struct SoundOptions {
    pub focus: Focus,
    pub obey_silent_switch: bool,
    pub max_voices: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceParams {
    pub volume: f64,
    pub rate: f64,
    pub pan: f64,
    pub looping: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEvent {
    VoiceEnded(u64),
}

pub type SoundLoadReply = oneshot::Sender<Result<u64, AudioError>>;

pub enum Input {
    RegisterOwner {
        owner: OwnerId,
        tx: UnboundedSender<HostEvent>,
        visible: bool,
    },
    OwnerVisible {
        owner: OwnerId,
        visible: bool,
    },
    OwnerShutdown {
        owner: OwnerId,
    },
    CreatePlayer {
        id: u64,
        owner: OwnerId,
        options: PlayerOptions,
        shared: Arc<Mutex<PlayerSnapshot>>,
        tx: UnboundedSender<PlayerEvent>,
    },
    Player {
        id: u64,
        req: u64,
        command: PlayerCommand,
    },
    LoadSound {
        id: u64,
        owner: OwnerId,
        options: SoundOptions,
        path: String,
        tx: UnboundedSender<SoundEvent>,
        reply: SoundLoadReply,
    },
    PlayVoice {
        id: u64,
        voice: u64,
        params: VoiceParams,
    },
    StopVoice {
        id: u64,
        voice: u64,
    },
    StopAllVoices {
        id: u64,
    },
    DisposeSound {
        id: u64,
    },
    Native(NativeEvent),
}

pub type CommandSink = Box<dyn FnMut(Command) + Send>;

struct Player {
    owner: OwnerId,
    options: PlayerOptions,
    shared: Arc<Mutex<PlayerSnapshot>>,
    tx: UnboundedSender<PlayerEvent>,
    queue: Vec<QueueEntry>,
    /// Native request of the load in flight.
    load_req: Option<u64>,
    /// JS command waiting for that load.
    load_reply: Option<u64>,
    autoplay: bool,
    play_replies: Vec<u64>,
    /// Native request of the seek in flight, and the JS command waiting for it.
    seek: Option<(u64, Option<u64>)>,
    /// Holds (or is about to hold) focus: playing, or play issued natively.
    live: bool,
    /// Pauses sent since native last reported playing or a load: a `paused`
    /// may be the late confirmation of one, not the system pausing a later play.
    unconfirmed_pauses: u32,
    started: u64,
    paused_by: Option<InterruptionReason>,
    /// Paused natively, not by a command. Some backends report the pause an
    /// interruption causes before the interruption itself; this lets that
    /// interruption still claim the player.
    system_paused: bool,
}

impl Player {
    fn snap(&self) -> MutexGuard<'_, PlayerSnapshot> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Live, or a load that will start playing on its own: both must yield
    /// to a new focus holder or an interruption.
    fn wants_focus(&self) -> bool {
        self.live || (self.autoplay && self.snap().status == PlayerStatus::Loading)
    }

    /// Playing, or loaded and waiting for native playback to start.
    fn started_or_starting(&self, snap: &PlayerSnapshot) -> bool {
        snap.status == PlayerStatus::Playing
            || (snap.status == PlayerStatus::Loading && self.load_req.is_none())
    }

    fn emit(&self, event: PlayerEvent) {
        let _ = self.tx.send(event);
    }

    fn emit_state(&self) {
        let snapshot = self.snap().clone();
        self.emit(PlayerEvent::State(snapshot));
    }

    fn reply(&self, req: u64, result: Result<Reply, AudioError>) {
        self.emit(PlayerEvent::Reply { req, result });
    }

    fn requirement(&self) -> Requirement {
        Requirement {
            focus: self.options.focus,
            obey_silent_switch: self.options.obey_silent_switch,
            output: self.options.output,
            proximity: self.options.proximity,
            owns_output: true,
            started: self.started,
        }
    }

    /// Fail every waiting command; used when a later command or failure
    /// supersedes them.
    fn reject_pending(&mut self, error: &AudioError) {
        if let Some(req) = self.load_reply.take() {
            self.reply(req, Err(error.clone()));
        }
        self.reject_plays(error);
        if let Some((_, Some(req))) = self.seek.take() {
            self.reply(req, Err(error.clone()));
        }
    }

    /// Fail a JS seek still waiting; the native one it named is ignored.
    fn supersede_seek(&mut self, message: &str) {
        if let Some((_, Some(req))) = self.seek.take() {
            self.reply(req, Err(AudioError::superseded(message)));
        }
    }

    /// Settle a play still waiting to start: the player will not start it.
    fn reject_plays(&mut self, error: &AudioError) {
        for req in std::mem::take(&mut self.play_replies) {
            self.reply(req, Err(error.clone()));
        }
    }

    /// Hidden owner: the outcome a hide would have caused a moment later, so
    /// onShow still ends the interruption.
    fn hold_for_hidden(&mut self) {
        let reason = InterruptionReason::AppHidden;
        self.reject_plays(&interrupted(reason));
        self.paused_by = Some(reason);
        self.emit(PlayerEvent::Interruption(Interruption {
            phase: InterruptionPhase::Began,
            reason,
            should_resume: false,
            resumed: false,
        }));
    }
}

fn interrupted(reason: InterruptionReason) -> AudioError {
    AudioError::new(
        match reason {
            InterruptionReason::AppHidden => AudioErrorCode::Hidden,
            _ => AudioErrorCode::Interrupted,
        },
        format!("interrupted: {}", reason.as_str()),
    )
}

struct Sound {
    owner: OwnerId,
    options: SoundOptions,
    tx: UnboundedSender<SoundEvent>,
    load: Option<(u64, SoundLoadReply)>,
    loaded: bool,
    voices: VecDeque<u64>,
    started: u64,
}

struct Video {
    live: bool,
    started: u64,
}

/// A View lxapp's Web Audio, one participant per lxapp.
struct WebAudio {
    focus: Focus,
    playing: bool,
    started: u64,
    /// Silenced by the coordinator, and why: an OS interruption gives it back when it ends.
    interrupted: Option<InterruptionReason>,
}

struct Owner {
    tx: UnboundedSender<HostEvent>,
    /// Players are foreground only: a hidden owner cannot start one.
    visible: bool,
}

pub struct Coordinator {
    sink: CommandSink,
    capabilities: AudioDeviceCapabilities,
    route: Route,
    route_shared: Arc<Mutex<Route>>,
    proximity_near: bool,
    /// A recording silences playback; true once the OS interrupted it too.
    recording: Option<bool>,
    session: SessionSpec,
    owners: HashMap<OwnerId, Owner>,
    shutdown_owners: HashSet<OwnerId>,
    players: HashMap<u64, Player>,
    sounds: HashMap<u64, Sound>,
    videos: HashMap<String, Video>,
    web_audio: HashMap<String, WebAudio>,
    next_req: u64,
    next_start: u64,
    media_keys: Arc<Mutex<MediaKeys>>,
}

impl Coordinator {
    pub fn new(
        sink: CommandSink,
        capabilities: AudioDeviceCapabilities,
        route_shared: Arc<Mutex<Route>>,
    ) -> Self {
        let route = route_shared.lock().map(|r| r.clone()).unwrap_or_default();
        Self {
            sink,
            capabilities,
            route,
            route_shared,
            proximity_near: false,
            recording: None,
            session: SessionSpec::INACTIVE,
            owners: HashMap::new(),
            shutdown_owners: HashSet::new(),
            players: HashMap::new(),
            sounds: HashMap::new(),
            videos: HashMap::new(),
            web_audio: HashMap::new(),
            next_req: 1,
            next_start: 1,
            media_keys: Arc::default(),
        }
    }

    pub(crate) fn media_keys(&self) -> Arc<Mutex<MediaKeys>> {
        self.media_keys.clone()
    }

    fn refresh_media_owner(&mut self) {
        let player = self
            .players
            .iter()
            .filter_map(|(id, p)| {
                let sounding = p.live && {
                    let snap = p.snap();
                    !snap.muted && snap.volume > 0.0
                };
                sounding.then(|| {
                    let target = MediaTarget {
                        owner: MediaOwner::Player(*id),
                        snapshot: Some(p.shared.clone()),
                    };
                    (p.started, target)
                })
            })
            .max_by_key(|(started, _)| *started);
        // A video is listed only while it sounds: a muted one never takes the keys.
        let video = self
            .videos
            .iter()
            .filter_map(|(id, v)| {
                let key = id.strip_prefix("gpu:")?;
                let target = MediaTarget {
                    owner: MediaOwner::Video(key.to_owned()),
                    snapshot: None,
                };
                v.live.then_some((v.started, target))
            })
            .max_by_key(|(started, _)| *started);
        let mut keys = self.media_keys.lock().unwrap_or_else(|e| e.into_inner());
        // The one that last sounded keeps the keys while it exists.
        let gone = |target: &Option<MediaTarget>| {
            matches!(
                target,
                Some(MediaTarget { owner: MediaOwner::Player(id), .. }) if !self.players.contains_key(id)
            )
        };
        if gone(&keys.player) {
            keys.player = None;
        }
        if gone(&keys.owner) {
            keys.owner = None;
        }
        if let Some((_, now)) = &player {
            keys.player = Some(now.clone());
        }
        if let Some((_, now)) = [player, video]
            .into_iter()
            .flatten()
            .max_by_key(|(started, _)| *started)
        {
            keys.owner = Some(now);
        }
    }

    fn send(&mut self, command: Command) {
        (self.sink)(command);
    }

    fn req(&mut self) -> u64 {
        let req = self.next_req;
        self.next_req += 1;
        req
    }

    fn start_seq(&mut self) -> u64 {
        let seq = self.next_start;
        self.next_start += 1;
        seq
    }

    fn send_pause(&mut self, id: u64) {
        if let Some(player) = self.players.get_mut(&id) {
            player.unconfirmed_pauses = player.unconfirmed_pauses.saturating_add(1);
        }
        self.send(Command::PlayerPause { id });
    }

    pub fn handle(&mut self, input: Input) {
        match input {
            Input::RegisterOwner { owner, tx, visible } => {
                self.owners.insert(owner, Owner { tx, visible });
            }
            Input::OwnerVisible { owner, visible } => self.owner_visible(owner, visible),
            Input::OwnerShutdown { owner } => self.owner_shutdown(owner),
            Input::CreatePlayer {
                id,
                owner,
                options,
                shared,
                tx,
            } => self.create_player(id, owner, options, shared, tx),
            Input::Player { id, req, command } => self.player_command(id, req, command),
            Input::LoadSound {
                id,
                owner,
                options,
                path,
                tx,
                reply,
            } => self.load_sound(id, owner, options, path, tx, reply),
            Input::PlayVoice { id, voice, params } => self.play_voice(id, voice, params),
            Input::StopVoice { id, voice } => self.stop_voice(id, voice, true),
            Input::StopAllVoices { id } => self.stop_all_voices(id),
            Input::DisposeSound { id } => self.dispose_sound(id),
            Input::Native(event) => self.native(event),
        }
        self.refresh_media_owner();
    }

    // ----- session -----

    fn apply_session(&mut self) {
        let mut live: Vec<Requirement> = self
            .players
            .values()
            .filter(|p| p.live)
            .map(Player::requirement)
            .collect();
        live.extend(
            self.sounds
                .values()
                .filter(|s| !s.voices.is_empty())
                .map(|s| Requirement {
                    focus: s.options.focus,
                    obey_silent_switch: s.options.obey_silent_switch,
                    output: OutputRequest::Auto,
                    proximity: false,
                    owns_output: false,
                    started: s.started,
                }),
        );
        live.extend(
            self.videos
                .values()
                .filter(|v| v.live)
                .map(|v| Requirement {
                    focus: Focus::Exclusive,
                    obey_silent_switch: false,
                    output: OutputRequest::Auto,
                    proximity: false,
                    owns_output: true,
                    started: v.started,
                }),
        );
        live.extend(
            self.web_audio
                .values()
                .filter(|w| w.playing && w.interrupted.is_none())
                .map(|w| Requirement {
                    focus: w.focus,
                    // Game sound mixes and obeys the silent switch; a `playback` session is media.
                    obey_silent_switch: w.focus == Focus::Mix,
                    output: OutputRequest::Auto,
                    proximity: false,
                    owns_output: w.focus == Focus::Exclusive,
                    started: w.started,
                }),
        );
        let spec = session::compute(&live, self.route.output, self.proximity_near);
        if spec != self.session {
            self.session = spec;
            self.send(spec.command());
        }
    }

    /// Rule 2: one `exclusive` participant plays at a time across the host.
    fn take_exclusive_focus(
        &mut self,
        except_player: Option<u64>,
        except_video: Option<&str>,
        except_web: Option<&str>,
    ) {
        let losers: Vec<u64> = self
            .players
            .iter()
            .filter(|(id, p)| {
                Some(**id) != except_player
                    && p.options.focus == Focus::Exclusive
                    && p.wants_focus()
            })
            .map(|(id, _)| *id)
            .collect();
        for id in losers {
            self.interrupt(id, InterruptionReason::FocusTaken);
        }
        let exclusive_sounds: Vec<u64> = self
            .sounds
            .iter()
            .filter(|(_, s)| s.options.focus == Focus::Exclusive && !s.voices.is_empty())
            .map(|(id, _)| *id)
            .collect();
        for id in exclusive_sounds {
            self.stop_all_voices(id);
        }
        let videos: Vec<String> = self
            .videos
            .iter()
            .filter(|(cid, v)| v.live && Some(cid.as_str()) != except_video)
            .map(|(cid, _)| cid.clone())
            .collect();
        for component_id in videos {
            self.videos.remove(&component_id);
            self.send(Command::VideoPause { component_id });
        }
        self.interrupt_web_audio(
            |key, w| w.focus == Focus::Exclusive && Some(key) != except_web,
            InterruptionReason::FocusTaken,
        );
    }

    /// Silences the Web Audio participants `which` picks, for `reason`.
    fn interrupt_web_audio(
        &mut self,
        which: impl Fn(&str, &WebAudio) -> bool,
        reason: InterruptionReason,
    ) {
        let keys: Vec<String> = self
            .web_audio
            .iter()
            .filter(|(key, w)| w.interrupted.is_none() && which(key, w))
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            if let Some(web) = self.web_audio.get_mut(&key) {
                web.interrupted = Some(reason);
            }
            self.send(Command::WebAudioInterrupt {
                key,
                interrupted: true,
            });
        }
    }

    // ----- owners -----

    fn owner_visible(&mut self, owner: OwnerId, visible: bool) {
        if let Some(state) = self.owners.get_mut(&owner) {
            state.visible = visible;
        }
        let ids: Vec<u64> = self
            .players
            .iter()
            .filter(|(_, p)| p.owner == owner)
            .map(|(id, _)| *id)
            .collect();
        if visible {
            for id in ids {
                let Some(player) = self.players.get_mut(&id) else {
                    continue;
                };
                if player.paused_by == Some(InterruptionReason::AppHidden) {
                    player.paused_by = None;
                    player.emit(PlayerEvent::Interruption(Interruption {
                        phase: InterruptionPhase::Ended,
                        reason: InterruptionReason::AppHidden,
                        should_resume: true,
                        resumed: false,
                    }));
                }
            }
            return;
        }
        for id in ids {
            self.interrupt(id, InterruptionReason::AppHidden);
        }
        let sounds: Vec<u64> = self
            .sounds
            .iter()
            .filter(|(_, s)| s.owner == owner)
            .map(|(id, _)| *id)
            .collect();
        for id in sounds {
            self.stop_all_voices(id);
        }
        self.apply_session();
    }

    fn owner_shutdown(&mut self, owner: OwnerId) {
        self.owners.remove(&owner);
        self.shutdown_owners.insert(owner);
        let players: Vec<u64> = self
            .players
            .iter()
            .filter(|(_, p)| p.owner == owner)
            .map(|(id, _)| *id)
            .collect();
        for id in players {
            self.dispose_player(id, None);
        }
        let sounds: Vec<u64> = self
            .sounds
            .iter()
            .filter(|(_, s)| s.owner == owner)
            .map(|(id, _)| *id)
            .collect();
        for id in sounds {
            self.dispose_sound(id);
        }
    }

    fn broadcast(&self, event: HostEvent) {
        for owner in self.owners.values() {
            let _ = owner.tx.send(event.clone());
        }
    }

    /// Unregistered owners (tests, or a context that never saw onShow) count
    /// as visible: the lxapp is launching in front of the user.
    fn owner_is_visible(&self, owner: OwnerId) -> bool {
        self.owners.get(&owner).is_none_or(|o| o.visible)
    }

    // ----- players -----

    fn create_player(
        &mut self,
        id: u64,
        owner: OwnerId,
        options: PlayerOptions,
        shared: Arc<Mutex<PlayerSnapshot>>,
        tx: UnboundedSender<PlayerEvent>,
    ) {
        if self.shutdown_owners.contains(&owner) {
            let snapshot = {
                let mut snap = shared.lock().unwrap_or_else(|e| e.into_inner());
                snap.status = PlayerStatus::Disposed;
                snap.clone()
            };
            let _ = tx.send(PlayerEvent::State(snapshot));
            return;
        }
        let tick_ms = match options.time_update_interval_ms {
            0 => 1_000,
            interval => interval.max(50),
        };
        {
            let mut snap = shared.lock().unwrap_or_else(|e| e.into_inner());
            snap.route = self.route.clone();
        }
        let player = Player {
            owner,
            options,
            shared,
            tx,
            queue: Vec::new(),
            load_req: None,
            load_reply: None,
            autoplay: false,
            play_replies: Vec::new(),
            seek: None,
            live: false,
            unconfirmed_pauses: 0,
            started: 0,
            paused_by: None,
            system_paused: false,
        };
        let (volume, rate) = {
            let snap = player.snap();
            (snap.effective_volume(), snap.rate)
        };
        self.players.insert(id, player);
        self.send(Command::PlayerCreate { id, tick_ms });
        self.send(Command::PlayerVolume { id, volume });
        self.send(Command::PlayerRate { id, rate });
    }

    fn player_command(&mut self, id: u64, req: u64, command: PlayerCommand) {
        let Some(player) = self.players.get(&id) else {
            return;
        };
        if player.snap().status == PlayerStatus::Disposed {
            player.reply(req, Err(AudioError::disposed()));
            return;
        }
        if !matches!(
            command,
            PlayerCommand::Seek(_) | PlayerCommand::ApplySettings | PlayerCommand::SetOutput(_)
        ) && let Some(player) = self.players.get_mut(&id)
        {
            player.system_paused = false;
        }
        match command {
            PlayerCommand::SetQueue {
                items,
                start_index,
                autoplay,
            } => self.set_queue(id, req, items, start_index, autoplay),
            PlayerCommand::Play => self.play(id, req),
            PlayerCommand::Pause => self.pause(id, req),
            PlayerCommand::Stop => self.stop(id, req),
            PlayerCommand::Seek(position) => self.seek(id, Some(req), position),
            PlayerCommand::Next => self.step(id, req, ItemReason::Next),
            PlayerCommand::Previous => self.step(id, req, ItemReason::Previous),
            PlayerCommand::SkipTo(index) => self.skip_to(id, req, index),
            PlayerCommand::ApplySettings => self.apply_settings(id, req),
            PlayerCommand::SetOutput(output) => self.set_output(id, req, output),
            PlayerCommand::Dispose => self.dispose_player(id, Some(req)),
        }
    }

    fn set_queue(
        &mut self,
        id: u64,
        req: u64,
        items: Vec<QueueEntry>,
        start_index: usize,
        autoplay: bool,
    ) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if items.is_empty() || start_index >= items.len() {
            player.reply(
                req,
                Err(AudioError::new(
                    AudioErrorCode::InvalidOptions,
                    "startIndex is outside the queue",
                )),
            );
            return;
        }
        player.reject_pending(&AudioError::superseded("superseded by a new load"));
        player.queue = items;
        player.snap().queue_req = req;
        let was_live = player.live;
        if was_live {
            player.live = false;
            self.send_pause(id);
        }
        self.begin_load(
            id,
            start_index,
            autoplay,
            Some(req),
            Some(ItemReason::Load),
            None,
        );
        if was_live {
            self.apply_session();
        }
    }

    /// Replace the native item. `start_override` restarts from 0 instead of
    /// the item's `startMs`.
    fn begin_load(
        &mut self,
        id: u64,
        index: usize,
        autoplay: bool,
        reply: Option<u64>,
        reason: Option<ItemReason>,
        start_override: Option<u64>,
    ) {
        let req = self.req();
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        let Some(entry) = player.queue.get(index).cloned() else {
            return;
        };
        let start_ms = start_override.unwrap_or(entry.start_ms);
        if let Some(previous) = player.load_reply.take() {
            player.reply(
                previous,
                Err(AudioError::superseded("superseded by a new load")),
            );
        }
        player.supersede_seek("superseded by a new load");
        player.load_req = Some(req);
        player.load_reply = reply;
        player.autoplay = autoplay;
        player.paused_by = None;
        {
            let mut snap = player.snap();
            snap.status = PlayerStatus::Loading;
            snap.index = Some(index);
            snap.error = None;
            snap.position_ms = start_ms;
            snap.position_at = Instant::now();
            snap.duration_ms = None;
            snap.buffered_ms = 0;
            snap.buffering = false;
            snap.seeking = false;
        }
        let command = Command::PlayerLoad {
            id,
            req,
            uri: entry.uri,
            headers: entry.headers,
            mime_type: entry.mime_type,
            start_ms,
        };
        player.emit_state();
        if let Some(reason) = reason {
            player.emit(PlayerEvent::Item { index, reason });
        }
        self.send(command);
    }

    fn play(&mut self, id: u64, req: u64) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        let status = player.snap().status;
        match status {
            PlayerStatus::Idle => player.reply(
                req,
                Err(AudioError::new(
                    AudioErrorCode::NotLoaded,
                    "nothing is loaded; call load() first",
                )),
            ),
            PlayerStatus::Disposed => player.reply(req, Err(AudioError::disposed())),
            PlayerStatus::Playing => player.reply(req, Ok(Reply::Done)),
            PlayerStatus::Loading => {
                player.autoplay = true;
                player.play_replies.push(req);
            }
            PlayerStatus::Paused => {
                player.play_replies.push(req);
                if !player.live {
                    self.start_play(id);
                }
            }
            PlayerStatus::Failed | PlayerStatus::Stopped => {
                if player.queue.is_empty() {
                    player.reply(
                        req,
                        Err(AudioError::new(
                            AudioErrorCode::NotLoaded,
                            "nothing is loaded; call load() first",
                        )),
                    );
                    return;
                }
                let index = player.snap().index.unwrap_or(0);
                player.play_replies.push(req);
                let restart = (status == PlayerStatus::Stopped).then_some(0);
                self.begin_load(id, index, true, None, None, restart);
            }
            PlayerStatus::Ended => {
                let previous = player.snap().index.unwrap_or(0);
                player.play_replies.push(req);
                let reason = (previous != 0).then_some(ItemReason::Load);
                self.begin_load(id, 0, true, None, reason, Some(0));
            }
        }
    }

    fn start_play(&mut self, id: u64) -> bool {
        let earpiece_unsupported = !self.capabilities.earpiece;
        let hidden = self
            .players
            .get(&id)
            .is_some_and(|p| !self.owner_is_visible(p.owner));
        let Some(player) = self.players.get_mut(&id) else {
            return false;
        };
        if hidden {
            player.hold_for_hidden();
            return false;
        }
        if player.options.output == OutputRequest::Earpiece && earpiece_unsupported {
            let error = AudioError::new(
                AudioErrorCode::OutputUnsupported,
                "this device has no earpiece",
            );
            let replies = std::mem::take(&mut player.play_replies);
            if replies.is_empty() {
                let index = player.snap().index;
                player.emit(PlayerEvent::Error { error, index });
            } else {
                for req in replies {
                    player.reply(req, Err(error.clone()));
                }
            }
            return false;
        }
        let exclusive = player.options.focus == Focus::Exclusive;
        if exclusive {
            self.take_exclusive_focus(Some(id), None, None);
        }
        let started = self.start_seq();
        let Some(player) = self.players.get_mut(&id) else {
            return false;
        };
        player.live = true;
        player.started = started;
        player.paused_by = None;
        self.apply_session();
        self.send(Command::PlayerPlay { id });
        true
    }

    fn pause(&mut self, id: u64, req: u64) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        let superseded = AudioError::superseded("paused before playback started");
        for pending in std::mem::take(&mut player.play_replies) {
            player.reply(pending, Err(superseded.clone()));
        }
        player.autoplay = false;
        let was_live = player.live;
        let changed = {
            let mut snap = player.snap();
            if player.started_or_starting(&snap) {
                snap.position_ms = snap.position_now();
                snap.position_at = Instant::now();
                snap.status = PlayerStatus::Paused;
                snap.buffering = false;
                true
            } else {
                false
            }
        };
        player.live = false;
        if was_live {
            self.send_pause(id);
        }
        let Some(player) = self.players.get(&id) else {
            return;
        };
        if changed {
            player.emit_state();
        }
        player.reply(req, Ok(Reply::Done));
        if was_live {
            self.apply_session();
        }
    }

    fn stop(&mut self, id: u64, req: u64) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if player.snap().status == PlayerStatus::Idle {
            player.reply(req, Ok(Reply::Done));
            return;
        }
        player.reject_pending(&AudioError::superseded("stopped"));
        player.load_req = None;
        player.autoplay = false;
        player.paused_by = None;
        let was_live = std::mem::replace(&mut player.live, false);
        {
            let mut snap = player.snap();
            snap.status = PlayerStatus::Stopped;
            snap.position_ms = 0;
            snap.position_at = Instant::now();
            snap.buffering = false;
            snap.seeking = false;
            snap.buffered_ms = 0;
        }
        player.emit_state();
        player.reply(req, Ok(Reply::Done));
        self.send(Command::PlayerUnload { id });
        if was_live {
            self.apply_session();
        }
    }

    fn seek(&mut self, id: u64, reply: Option<u64>, position_ms: u64) {
        let native_req = self.req();
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        let status = player.snap().status;
        if !matches!(
            status,
            PlayerStatus::Paused | PlayerStatus::Playing | PlayerStatus::Ended
        ) {
            if let Some(req) = reply {
                player.reply(
                    req,
                    Err(AudioError::new(
                        AudioErrorCode::NotLoaded,
                        format!("cannot seek while {}", status.as_str()),
                    )),
                );
            }
            return;
        }
        player.supersede_seek("superseded by a later seek");
        let position_ms = {
            let mut snap = player.snap();
            let position = snap.duration_ms.map_or(position_ms, |d| position_ms.min(d));
            snap.seeking = true;
            snap.position_ms = position;
            snap.position_at = Instant::now();
            if snap.status == PlayerStatus::Ended {
                snap.status = PlayerStatus::Paused;
            }
            position
        };
        player.seek = Some((native_req, reply));
        player.emit_state();
        self.send(Command::PlayerSeek {
            id,
            req: native_req,
            position_ms,
        });
    }

    fn step(&mut self, id: u64, req: u64, reason: ItemReason) {
        let Some(player) = self.players.get(&id) else {
            return;
        };
        let len = player.queue.len();
        let (index, position, repeat, status) = {
            let snap = player.snap();
            (snap.index, snap.position_now(), snap.repeat, snap.status)
        };
        let Some(index) = index.filter(|_| len > 0) else {
            player.reply(
                req,
                Err(AudioError::new(
                    AudioErrorCode::NotLoaded,
                    "the queue is empty",
                )),
            );
            return;
        };
        let target = match reason {
            ItemReason::Next if index + 1 < len => Some(index + 1),
            ItemReason::Next if repeat == Repeat::All => Some(0),
            ItemReason::Next => {
                player.reply(
                    req,
                    Err(AudioError::new(
                        AudioErrorCode::InvalidOptions,
                        "there is no next item",
                    )),
                );
                return;
            }
            _ if position > RESTART_THRESHOLD_MS => None,
            _ if index > 0 => Some(index - 1),
            _ if repeat == Repeat::All => Some(len - 1),
            _ => None,
        };
        match target {
            Some(target) => self.change_item(id, req, target, reason),
            None if matches!(
                status,
                PlayerStatus::Stopped | PlayerStatus::Failed | PlayerStatus::Loading
            ) =>
            {
                let playing = player.live || !player.play_replies.is_empty();
                self.begin_load(id, index, playing, Some(req), None, Some(0));
            }
            None => self.seek(id, Some(req), 0),
        }
    }

    fn skip_to(&mut self, id: u64, req: u64, index: usize) {
        let Some(player) = self.players.get(&id) else {
            return;
        };
        if index >= player.queue.len() {
            player.reply(
                req,
                Err(AudioError::new(
                    AudioErrorCode::InvalidOptions,
                    format!("index {index} is outside the queue"),
                )),
            );
            return;
        }
        self.change_item(id, req, index, ItemReason::Skip);
    }

    /// Switch items keeping focus: a playing player keeps playing.
    fn change_item(&mut self, id: u64, req: u64, index: usize, reason: ItemReason) {
        let Some(player) = self.players.get(&id) else {
            return;
        };
        let playing = player.live || !player.play_replies.is_empty();
        self.begin_load(id, index, playing, Some(req), Some(reason), Some(0));
    }

    fn apply_settings(&mut self, id: u64, req: u64) {
        let Some(player) = self.players.get(&id) else {
            return;
        };
        let (volume, rate) = {
            let snap = player.snap();
            (snap.effective_volume(), snap.rate)
        };
        player.emit_state();
        player.reply(req, Ok(Reply::Done));
        self.send(Command::PlayerVolume { id, volume });
        self.send(Command::PlayerRate { id, rate });
    }

    fn set_output(&mut self, id: u64, req: u64, output: OutputRequest) {
        let earpiece = self.capabilities.earpiece;
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if output == OutputRequest::Earpiece && !earpiece {
            player.reply(
                req,
                Err(AudioError::new(
                    AudioErrorCode::OutputUnsupported,
                    "this device has no earpiece",
                )),
            );
            return;
        }
        if output == OutputRequest::Earpiece && player.options.focus == Focus::Mix {
            player.reply(
                req,
                Err(AudioError::new(
                    AudioErrorCode::InvalidOptions,
                    "a mix player cannot use the earpiece",
                )),
            );
            return;
        }
        player.options.output = output;
        player.snap().output = output;
        let live = player.live;
        player.emit_state();
        player.reply(req, Ok(Reply::Done));
        if live {
            self.apply_session();
        }
    }

    fn dispose_player(&mut self, id: u64, reply: Option<u64>) {
        let Some(mut player) = self.players.remove(&id) else {
            return;
        };
        player.reject_pending(&AudioError::disposed());
        player.live = false;
        player.snap().status = PlayerStatus::Disposed;
        player.emit_state();
        if let Some(req) = reply {
            player.reply(req, Ok(Reply::Done));
        }
        self.send(Command::PlayerDispose { id });
        self.apply_session();
    }

    /// Pause a live player on behalf of the coordinator and tell it why.
    fn interrupt(&mut self, id: u64, reason: InterruptionReason) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if !player.wants_focus() && !std::mem::take(&mut player.system_paused) {
            return;
        }
        player.reject_plays(&interrupted(reason));
        player.autoplay = false;
        let was_live = std::mem::replace(&mut player.live, false);
        {
            let mut snap = player.snap();
            if player.started_or_starting(&snap) {
                snap.position_ms = snap.position_now();
                snap.position_at = Instant::now();
                snap.status = PlayerStatus::Paused;
                snap.buffering = false;
            }
        }
        player.paused_by = Some(reason);
        player.emit_state();
        player.emit(PlayerEvent::Interruption(Interruption {
            phase: InterruptionPhase::Began,
            reason,
            should_resume: false,
            resumed: false,
        }));
        if was_live {
            self.send_pause(id);
        }
    }

    // ----- sounds -----

    fn load_sound(
        &mut self,
        id: u64,
        owner: OwnerId,
        options: SoundOptions,
        path: String,
        tx: UnboundedSender<SoundEvent>,
        reply: SoundLoadReply,
    ) {
        if self.shutdown_owners.contains(&owner) {
            let _ = reply.send(Err(AudioError::disposed()));
            return;
        }
        let req = self.req();
        self.sounds.insert(
            id,
            Sound {
                owner,
                options,
                tx,
                load: Some((req, reply)),
                loaded: false,
                voices: VecDeque::new(),
                started: 0,
            },
        );
        self.send(Command::SoundLoad { id, req, path });
    }

    fn play_voice(&mut self, id: u64, voice: u64, params: VoiceParams) {
        let started = self.start_seq();
        let hidden = self
            .sounds
            .get(&id)
            .is_some_and(|s| !self.owner_is_visible(s.owner));
        let exclusive = self
            .sounds
            .get(&id)
            .is_some_and(|s| s.loaded && s.options.focus == Focus::Exclusive);
        if exclusive && !hidden {
            self.take_exclusive_focus(None, None, None);
        }
        let Some(sound) = self.sounds.get_mut(&id) else {
            return;
        };
        // Foreground only, like players: a hidden owner's voice ends unplayed,
        // as the hide would have stopped it.
        if !sound.loaded || hidden {
            let _ = sound.tx.send(SoundEvent::VoiceEnded(voice));
            return;
        }
        let mut stolen = None;
        let max_voices = sound.options.max_voices.max(1);
        if sound.voices.len() >= max_voices {
            stolen = sound.voices.pop_front();
        }
        let first = sound.voices.is_empty() && stolen.is_none();
        sound.voices.push_back(voice);
        if first {
            sound.started = started;
        }
        if let Some(old) = stolen {
            let _ = sound.tx.send(SoundEvent::VoiceEnded(old));
            self.send(Command::SoundStop { id, voice: old });
        }
        if first {
            self.apply_session();
        }
        self.send(Command::SoundPlay {
            id,
            voice,
            volume: params.volume,
            rate: params.rate,
            pan: params.pan,
            looping: params.looping,
        });
    }

    fn stop_voice(&mut self, id: u64, voice: u64, native: bool) {
        let Some(sound) = self.sounds.get_mut(&id) else {
            return;
        };
        let Some(position) = sound.voices.iter().position(|v| *v == voice) else {
            return;
        };
        sound.voices.remove(position);
        let _ = sound.tx.send(SoundEvent::VoiceEnded(voice));
        let idle = sound.voices.is_empty();
        if native {
            self.send(Command::SoundStop { id, voice });
        }
        if idle {
            self.apply_session();
        }
    }

    fn stop_all_voices(&mut self, id: u64) {
        let Some(sound) = self.sounds.get(&id) else {
            return;
        };
        let voices: Vec<u64> = sound.voices.iter().copied().collect();
        for voice in voices {
            self.stop_voice(id, voice, true);
        }
    }

    fn dispose_sound(&mut self, id: u64) {
        self.stop_all_voices(id);
        let Some(mut sound) = self.sounds.remove(&id) else {
            return;
        };
        if let Some((_, reply)) = sound.load.take() {
            let _ = reply.send(Err(AudioError::disposed()));
        }
        self.send(Command::SoundDispose { id });
    }

    // ----- native events -----

    fn native(&mut self, event: NativeEvent) {
        match event {
            NativeEvent::PlayerLoaded {
                id,
                req,
                duration_ms,
            } => self.on_loaded(id, req, duration_ms),
            NativeEvent::PlayerPlaying { id, position_ms } => self.on_playing(id, position_ms),
            NativeEvent::PlayerPaused { id, position_ms } => self.on_paused(id, position_ms),
            NativeEvent::PlayerSeeked {
                id,
                req,
                position_ms,
            } => self.on_seeked(id, req, position_ms),
            NativeEvent::PlayerProgress {
                id,
                position_ms,
                buffered_ms,
                duration_ms,
            } => self.on_progress(id, position_ms, buffered_ms, duration_ms),
            NativeEvent::PlayerBuffering { id, buffering } => {
                if let Some(player) = self.players.get(&id)
                    && player.load_req.is_none()
                {
                    let changed = {
                        let mut snap = player.snap();
                        let changed = snap.buffering != buffering;
                        if changed && buffering {
                            snap.position_ms = snap.position_now();
                            snap.position_at = Instant::now();
                        } else if changed {
                            snap.position_at = Instant::now();
                        }
                        snap.buffering = buffering;
                        changed
                    };
                    if changed {
                        player.emit_state();
                    }
                }
            }
            NativeEvent::PlayerEnded { id } => self.on_ended(id),
            NativeEvent::PlayerError {
                id,
                req,
                code,
                message,
            } => self.on_player_error(id, req, &code, message),
            NativeEvent::SoundLoaded {
                id,
                req,
                duration_ms,
            } => {
                if let Some(sound) = self.sounds.get_mut(&id)
                    && sound.load.as_ref().is_some_and(|(r, _)| *r == req)
                    && let Some((_, reply)) = sound.load.take()
                {
                    sound.loaded = true;
                    let _ = reply.send(Ok(duration_ms));
                }
            }
            NativeEvent::SoundError {
                id,
                req,
                code,
                message,
            } => {
                let failed = self
                    .sounds
                    .get(&id)
                    .is_some_and(|s| s.load.as_ref().is_some_and(|(r, _)| *r == req));
                if failed && let Some(mut sound) = self.sounds.remove(&id) {
                    if let Some((_, reply)) = sound.load.take() {
                        let _ = reply.send(Err(AudioError::new(
                            AudioErrorCode::from_native(&code),
                            message,
                        )));
                    }
                    self.send(Command::SoundDispose { id });
                }
            }
            NativeEvent::SoundEnded { id, voice } => {
                let looping_or_known = self
                    .sounds
                    .get(&id)
                    .is_some_and(|s| s.voices.contains(&voice));
                if looping_or_known {
                    self.stop_voice(id, voice, false);
                }
            }
            NativeEvent::Route {
                output,
                name,
                reason,
                lost,
            } => self.on_route(Route { output, name }, reason, lost),
            NativeEvent::Interruption {
                phase,
                reason,
                should_resume,
            } => {
                // An OS interruption that ends first leaves playback to the recording's end.
                if let Some(interrupted) = &mut self.recording {
                    *interrupted = phase == InterruptionPhase::Began;
                }
                if self.recording != Some(false) {
                    self.on_interruption(phase, reason, should_resume);
                }
            }
            NativeEvent::Recording {
                active,
                should_resume,
            } => self.on_recording(active, should_resume),
            NativeEvent::Proximity { near } => self.on_proximity(near),
            NativeEvent::Video {
                component_id,
                playing,
            } => self.on_video(component_id, playing),
            NativeEvent::WebAudio {
                key,
                focus,
                playing,
            } => self.on_web_audio(key, focus, playing),
        }
    }

    fn on_loaded(&mut self, id: u64, req: u64, duration_ms: Option<u64>) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if player.load_req != Some(req) {
            return;
        }
        player.load_req = None;
        // Native reports in order: every earlier pause is confirmed or never will be.
        player.unconfirmed_pauses = 0;
        let autoplay = std::mem::take(&mut player.autoplay);
        let resume_live = player.live;
        let index = {
            let mut snap = player.snap();
            // Playback follows: stay `loading` until it starts, so a track
            // change while playing never shows a `paused` in between.
            if !(autoplay || resume_live) {
                snap.status = PlayerStatus::Paused;
            }
            snap.duration_ms = duration_ms.filter(|d| *d > 0);
            snap.buffering = false;
            snap.position_at = Instant::now();
            snap.index.unwrap_or(0)
        };
        player.emit_state();
        if let Some(reply) = player.load_reply.take() {
            player.reply(reply, Ok(Reply::Loaded { duration_ms, index }));
        }
        if resume_live {
            // Item change while playing: focus is already held.
            self.send(Command::PlayerPlay { id });
        } else if autoplay {
            self.start_play(id);
            self.settle_unstarted(id);
        }
    }

    /// A loaded item whose playback was refused or cancelled before it
    /// started is `paused`.
    fn settle_unstarted(&mut self, id: u64) {
        let Some(player) = self.players.get(&id) else {
            return;
        };
        if player.live || player.load_req.is_some() {
            return;
        }
        let changed = {
            let mut snap = player.snap();
            let loaded = snap.status == PlayerStatus::Loading;
            if loaded {
                snap.status = PlayerStatus::Paused;
                snap.position_at = Instant::now();
            }
            loaded
        };
        if changed {
            player.emit_state();
        }
    }

    fn on_playing(&mut self, id: u64, position_ms: Option<u64>) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if !player.live || player.load_req.is_some() {
            return;
        }
        player.unconfirmed_pauses = 0;
        let changed = {
            let mut snap = player.snap();
            let changed = snap.status != PlayerStatus::Playing || snap.buffering;
            snap.status = PlayerStatus::Playing;
            snap.buffering = false;
            if let Some(position) = position_ms {
                snap.position_ms = position;
            }
            snap.position_at = Instant::now();
            changed
        };
        if changed {
            player.emit_state();
        }
        for req in std::mem::take(&mut player.play_replies) {
            player.reply(req, Ok(Reply::Done));
        }
    }

    fn on_paused(&mut self, id: u64, position_ms: Option<u64>) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        let confirmation = player.unconfirmed_pauses > 0;
        player.unconfirmed_pauses = player.unconfirmed_pauses.saturating_sub(1);
        let system_pause = player.live && !confirmation && {
            let snap = player.snap();
            // `paused` with a play issued but not yet started counts too.
            player.started_or_starting(&snap) || snap.status == PlayerStatus::Paused
        };
        {
            let mut snap = player.snap();
            if let Some(position) = position_ms {
                snap.position_ms = position;
                snap.position_at = Instant::now();
            }
            if system_pause {
                snap.status = PlayerStatus::Paused;
                snap.buffering = false;
            }
        }
        if system_pause {
            player.live = false;
            player.system_paused = true;
            player.reject_plays(&interrupted(InterruptionReason::System));
            player.emit_state();
            self.apply_session();
        }
    }

    fn on_seeked(&mut self, id: u64, req: u64, position_ms: u64) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        // A seek superseded or abandoned (a load, an end) answers late: ignore it.
        if player.seek.is_none_or(|(native, _)| native != req) {
            return;
        }
        let reply = player.seek.take().and_then(|(_, reply)| reply);
        {
            let mut snap = player.snap();
            snap.seeking = false;
            snap.position_ms = position_ms;
            snap.position_at = Instant::now();
        }
        player.emit_state();
        if let Some(reply) = reply {
            player.reply(reply, Ok(Reply::Done));
        }
    }

    fn on_progress(
        &mut self,
        id: u64,
        position_ms: u64,
        buffered_ms: Option<u64>,
        duration_ms: Option<u64>,
    ) {
        let Some(player) = self.players.get(&id) else {
            return;
        };
        let emit = {
            let mut snap = player.snap();
            if snap.seeking || snap.status == PlayerStatus::Loading {
                return;
            }
            snap.position_ms = position_ms;
            snap.position_at = Instant::now();
            if let Some(buffered) = buffered_ms {
                snap.buffered_ms = buffered;
            }
            if let Some(duration) = duration_ms.filter(|d| *d > 0) {
                snap.duration_ms = Some(duration);
            }
            snap.status == PlayerStatus::Playing && player.options.time_update_interval_ms > 0
        };
        if emit {
            player.emit_state();
        }
    }

    fn on_ended(&mut self, id: u64) {
        let req = self.req();
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if !player.live || player.load_req.is_some() {
            return;
        }
        let (index, repeat, duration) = {
            let snap = player.snap();
            (snap.index.unwrap_or(0), snap.repeat, snap.duration_ms)
        };
        let len = player.queue.len();
        match repeat {
            Repeat::One => {
                // Native has one seek slot: the restart takes it from any JS seek.
                player.supersede_seek("superseded by a repeat");
                player.seek = Some((req, None));
                {
                    let mut snap = player.snap();
                    snap.seeking = false;
                    snap.position_ms = 0;
                    snap.position_at = Instant::now();
                }
                self.send(Command::PlayerSeek {
                    id,
                    req,
                    position_ms: 0,
                });
                self.send(Command::PlayerPlay { id });
            }
            _ if index + 1 < len => {
                self.begin_load(id, index + 1, true, None, Some(ItemReason::Auto), Some(0));
            }
            Repeat::All => self.begin_load(id, 0, true, None, Some(ItemReason::Auto), Some(0)),
            Repeat::Off => {
                player.live = false;
                player.supersede_seek("the item ended");
                {
                    let mut snap = player.snap();
                    snap.status = PlayerStatus::Ended;
                    snap.buffering = false;
                    snap.seeking = false;
                    if let Some(duration) = duration {
                        snap.position_ms = duration;
                    }
                    snap.position_at = Instant::now();
                }
                player.emit_state();
                self.apply_session();
            }
        }
    }

    fn on_player_error(&mut self, id: u64, req: Option<u64>, code: &str, message: String) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        match req {
            Some(req) if player.load_req != Some(req) => return,
            None if player.load_req.is_some() || player.queue.is_empty() => return,
            _ => {}
        }
        let error = AudioError::new(AudioErrorCode::from_native(code), message);
        player.reject_pending(&error);
        player.load_req = None;
        player.autoplay = false;
        let was_live = std::mem::replace(&mut player.live, false);
        let index = {
            let mut snap = player.snap();
            snap.status = PlayerStatus::Failed;
            snap.buffering = false;
            snap.seeking = false;
            snap.error = Some(error.clone());
            snap.index
        };
        player.emit_state();
        player.emit(PlayerEvent::Error { error, index });
        if was_live {
            self.apply_session();
        }
    }

    fn on_route(&mut self, route: Route, reason: RouteReason, lost: bool) {
        if lost {
            // Rule 4: a vanished device pauses focus holders, never `mix`.
            let ids: Vec<u64> = self
                .players
                .iter()
                .filter(|(_, p)| p.wants_focus() && p.options.focus != Focus::Mix)
                .map(|(id, _)| *id)
                .collect();
            for id in ids {
                self.pause_silently(id);
            }
            let videos: Vec<String> = self
                .videos
                .iter()
                .filter(|(_, v)| v.live)
                .map(|(cid, _)| cid.clone())
                .collect();
            for component_id in videos {
                self.videos.remove(&component_id);
                self.send(Command::VideoPause { component_id });
            }
            self.interrupt_web_audio(
                |_, w| w.focus == Focus::Exclusive,
                InterruptionReason::FocusTaken,
            );
        }
        let changed = route != self.route;
        if changed || lost {
            let reason = if lost && reason == RouteReason::Other {
                RouteReason::DeviceRemoved
            } else {
                reason
            };
            self.set_route(route, reason);
        }
        self.apply_session();
    }

    /// Route loss: pause without an interruption; the route event says why.
    fn pause_silently(&mut self, id: u64) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        player.reject_plays(&AudioError::new(
            AudioErrorCode::Interrupted,
            "interrupted: the audio output went away",
        ));
        player.autoplay = false;
        let was_live = std::mem::replace(&mut player.live, false);
        {
            let mut snap = player.snap();
            if player.started_or_starting(&snap) {
                snap.position_ms = snap.position_now();
                snap.position_at = Instant::now();
                snap.status = PlayerStatus::Paused;
                snap.buffering = false;
            }
        }
        player.emit_state();
        if was_live {
            self.send_pause(id);
        }
    }

    fn set_route(&mut self, route: Route, reason: RouteReason) {
        self.route = route.clone();
        if let Ok(mut shared) = self.route_shared.lock() {
            *shared = route.clone();
        }
        let change = RouteChange { route, reason };
        for player in self.players.values() {
            player.snap().route = change.route.clone();
        }
        self.broadcast(HostEvent::Route(change));
    }

    /// Playback waits for the recording, or for the OS when it interrupted the recording too.
    fn on_recording(&mut self, active: bool, should_resume: bool) {
        let phase = if active {
            self.recording = Some(false);
            InterruptionPhase::Began
        } else if self.recording.take() == Some(false) {
            InterruptionPhase::Ended
        } else {
            return;
        };
        self.on_interruption(phase, InterruptionReason::Recording, should_resume);
    }

    fn on_interruption(
        &mut self,
        phase: InterruptionPhase,
        reason: InterruptionReason,
        should_resume: bool,
    ) {
        match phase {
            InterruptionPhase::Began => {
                let ids: Vec<u64> = self
                    .players
                    .iter()
                    .filter(|(_, p)| p.wants_focus() || p.system_paused)
                    .map(|(id, _)| *id)
                    .collect();
                for id in ids {
                    self.interrupt(id, reason);
                }
                let sounds: Vec<u64> = self.sounds.keys().copied().collect();
                for id in sounds {
                    self.stop_all_voices(id);
                }
                let videos: Vec<String> = self
                    .videos
                    .iter()
                    .filter(|(_, v)| v.live)
                    .map(|(cid, _)| cid.clone())
                    .collect();
                for component_id in videos {
                    self.videos.remove(&component_id);
                    self.send(Command::VideoPause { component_id });
                }
                self.interrupt_web_audio(|_, _| true, reason);
                self.apply_session();
            }
            InterruptionPhase::Ended => {
                // Web Audio silenced by the OS comes back with it; a lost focus waits for the page.
                let keys: Vec<String> = self
                    .web_audio
                    .iter()
                    .filter(|(_, w)| {
                        w.interrupted.is_some_and(|r| {
                            !matches!(
                                r,
                                InterruptionReason::FocusTaken | InterruptionReason::AppHidden
                            )
                        })
                    })
                    .map(|(key, _)| key.clone())
                    .collect();
                for key in keys {
                    if let Some(web) = self.web_audio.get_mut(&key) {
                        web.interrupted = None;
                    }
                    self.send(Command::WebAudioInterrupt {
                        key,
                        interrupted: false,
                    });
                }
                let ids: Vec<u64> = self
                    .players
                    .iter()
                    .filter(|(_, p)| {
                        p.paused_by.is_some_and(|r| {
                            !matches!(
                                r,
                                InterruptionReason::FocusTaken | InterruptionReason::AppHidden
                            )
                        })
                    })
                    .map(|(id, _)| *id)
                    .collect();
                for id in ids {
                    let visible = self
                        .players
                        .get(&id)
                        .is_some_and(|p| self.owner_is_visible(p.owner));
                    let Some(player) = self.players.get_mut(&id) else {
                        continue;
                    };
                    let paused_reason = player.paused_by.take().unwrap_or(reason);
                    let status = player.snap().status;
                    let resumable =
                        status == PlayerStatus::Paused || status == PlayerStatus::Loading;
                    let wanted =
                        should_resume && player.options.resume_after_interruption && resumable;
                    let resume = wanted && visible;
                    let resumed = if resume && status == PlayerStatus::Loading {
                        player.autoplay = true;
                        true
                    } else if resume {
                        self.start_play(id)
                    } else {
                        false
                    };
                    if let Some(player) = self.players.get_mut(&id) {
                        player.emit(PlayerEvent::Interruption(Interruption {
                            phase,
                            reason: paused_reason,
                            should_resume,
                            resumed,
                        }));
                        if wanted && !visible {
                            // Foreground only: the resume waits for onShow.
                            player.hold_for_hidden();
                        }
                    }
                }
            }
        }
    }

    fn on_proximity(&mut self, near: bool) {
        if self.proximity_near == near {
            return;
        }
        self.proximity_near = near;
        let before = self.session.output;
        self.apply_session();
        if self.session.output != before && self.route.output.is_built_in() {
            let output = match self.session.output {
                super::protocol::SessionOutput::Earpiece => super::types::RouteOutput::Earpiece,
                super::protocol::SessionOutput::Speaker => super::types::RouteOutput::Speaker,
            };
            let route = Route {
                output,
                name: self.route.name.clone(),
            };
            self.set_route(route, RouteReason::Proximity);
        }
    }

    fn on_video(&mut self, component_id: String, playing: bool) {
        if playing {
            let already = self.videos.get(&component_id).is_some_and(|v| v.live);
            if !already {
                self.take_exclusive_focus(None, Some(&component_id), None);
            }
            let started = if already {
                self.videos.get(&component_id).map_or(0, |v| v.started)
            } else {
                self.start_seq()
            };
            self.videos.insert(
                component_id,
                Video {
                    live: true,
                    started,
                },
            );
        } else {
            self.videos.remove(&component_id);
        }
        self.apply_session();
    }

    /// The mixer reports an lxapp's Web Audio. Sounding again after a loss means the page took
    /// it back (it showed, or resumed): the interruption is over.
    fn on_web_audio(&mut self, key: String, focus: Focus, playing: bool) {
        let was = self
            .web_audio
            .get(&key)
            .map(|w| (w.playing && w.interrupted.is_none(), w.focus));
        if playing && focus == Focus::Exclusive && was != Some((true, Focus::Exclusive)) {
            self.take_exclusive_focus(None, None, Some(&key));
        }
        let started = match was {
            Some((true, _)) => self.web_audio[&key].started,
            _ => self.start_seq(),
        };
        let interrupted = if playing {
            None
        } else {
            self.web_audio.get(&key).and_then(|w| w.interrupted)
        };
        self.web_audio.insert(
            key,
            WebAudio {
                focus,
                playing,
                started,
                interrupted,
            },
        );
        self.apply_session();
    }
}

#[cfg(test)]
mod tests;
