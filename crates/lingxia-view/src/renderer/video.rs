//! The renderer's video players. A `Paint::Video` key opens one platform player off the render
//! thread. On the GPU the render thread imports each new frame as an external texture, with no
//! CPU copy; a player on a platform layer (the CPU renderer's) shows its own picture under a hole
//! the frame clears. Players nothing drew for 2 s stop and close on the opener thread.
use crate::scene::image::Fit;
use crate::scene::paint::Paint;
use crate::scene::video::{Media, Seeks, Settings, Source, Status, VideoError, VideoOp};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

/// Whether `url` names a page-scoped pushed stream (`lx-stream://`).
pub fn is_stream_url(url: &str) -> bool {
    url.starts_with("lx-stream://")
}

/// A player not drawn for this long stops decoding and closes.
const IDLE: Duration = Duration::from_secs(2);

/// A playing player that frames of its page draw without for this long parks: paused and
/// silent on its last frame until a frame draws it again. Out must last, in counts at once, so
/// a box jittering across its clip's edge never parks and resumes frame after frame.
const PARK_AFTER: Duration = Duration::from_millis(100);

/// Frames failing in a row before the player is failed: one bad frame may recover, a frame
/// path that cannot work would otherwise fail and redraw at frame rate.
#[cfg(any(test, feature = "gpu"))]
const FRAME_FAILURES: u8 = 3;

#[cfg(all(feature = "gpu", any(target_os = "android", target_env = "ohos")))]
pub(crate) mod external;

/// Bumped when a frame size changes: cached scenes encode the video's source region.
#[cfg(feature = "gpu")]
static EPOCH: AtomicU64 = AtomicU64::new(0);

#[cfg(feature = "gpu")]
pub(crate) fn epoch() -> u64 {
    EPOCH
        .load(Ordering::Relaxed)
        .wrapping_add(crate::scene::webview::epoch())
}

/// High bit set: image texture ids are pixmap addresses, which never have it.
#[cfg(feature = "gpu")]
pub(crate) fn texture_id(player: &str) -> vello_gpu::TextureId {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    player.hash(&mut hasher);
    vello_gpu::TextureId(hasher.finish() | (1 << 63))
}

/// A platform player the renderer draws from: it decodes on its own and hands over its newest
/// frame as a texture of the renderer's device, or shows it on its own [`Player::layer`].
pub trait Player: Send {
    /// A frame newer than the last one taken is due at this refresh.
    fn has_new(&self) -> bool;
    /// Drops a first frame decoded ahead of the player, for a player that starts elsewhere.
    fn discard_first(&mut self) {}
    /// The frame due now, when it is new. A player whose frames reach the CPU writes them
    /// through `queue`.
    #[cfg(feature = "gpu")]
    fn next_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        let _ = (device, queue);
        Ok(None)
    }
    /// A player that shows its picture on its own platform layer under the page: the layer's id.
    fn layer(&self) -> Option<u64> {
        None
    }
    /// A layer player's picture size, once a frame is on its layer.
    fn layer_picture(&self) -> Option<[u16; 2]> {
        None
    }
    /// The page's props changed: only the fields that differ from `previous` apply, so a
    /// handle's change stands until its prop changes.
    fn apply(&mut self, settings: &Settings, previous: Option<&Settings>) {
        let _ = (settings, previous);
    }
    /// An imperative edge from a handle or Logic.
    fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
        let _ = op;
        Err(VideoError::new(
            "VIDEO_NO_PLAYER",
            "this platform's player takes no commands yet",
        ))
    }
    /// Time, duration and transport state; the registry fills readiness and size.
    fn status(&self) -> Status {
        Status::default()
    }
    /// An adaptive stream's renditions by label, once its manifest is read.
    fn qualities(&self) -> Vec<String> {
        Vec::new()
    }
    /// Whether choosing `label` applies to the playing player rather than through a second one
    /// of the stream: auto only lifts limits, a pin would wait out the buffered segments.
    fn quality_in_place(&self, label: Option<&str>) -> bool {
        label.is_none()
    }
    /// Pins the rendition `label`, or gives the choice back to the player with `None`.
    fn set_quality(&mut self, label: Option<&str>) -> Result<(), VideoError> {
        let _ = label;
        Err(VideoError::new(
            "VIDEO_SOURCE",
            "this video has one quality; give `sources` to choose between files",
        ))
    }
    /// The picture's size in device pixels and its fit, at every drawn frame: "auto" stays
    /// within it ([`crate::scene::video::auto_cap`]); a pin ignores it.
    fn set_view(&mut self, px: [f32; 2], fit: Fit) {
        let _ = (px, fit);
    }
    /// Synchronously releases fast quota/session handles before the player is dropped off-thread.
    fn release_resources(&mut self) {}
}

/// A smaller box than the largest drawn lately waits this long, so a player drawn in two places
/// (inline and full screen) keeps the larger, and leaving full screen lowers it once.
const VIEW_SETTLE: Duration = Duration::from_millis(500);

/// The largest box each player of `display` is drawn in, in device pixels.
fn views(display: &crate::DisplayList) -> HashMap<&str, ([f32; 2], Fit)> {
    let mut out: HashMap<&str, ([f32; 2], Fit)> = HashMap::new();
    // Video bounds are logical and before transform: a scaled box shows more or fewer pixels.
    let mut stretch = [1.0f32, 1.0];
    for paint in &display.commands {
        if let Paint::Transform(matrix) = paint {
            let [a, b, c, d, _, _] = matrix.as_coeffs();
            stretch = [a.hypot(b) as f32, c.hypot(d) as f32];
        } else if let Paint::Video {
            player,
            bounds,
            fit,
            ..
        } = paint
        {
            let px = [
                bounds[2] * stretch[0] * display.scale,
                bounds[3] * stretch[1] * display.scale,
            ];
            let entry = out.entry(player.as_str()).or_insert((px, *fit));
            if px[0] * px[1] > entry.0[0] * entry.0[1] {
                *entry = (px, *fit);
            }
        }
    }
    // A transparent player keeps the quality it was drawn at.
    for paint in &display.unseen_media {
        if let Paint::Video {
            player,
            bounds,
            fit,
            ..
        } = paint
        {
            out.entry(player.as_str())
                .or_insert(([bounds[2] * display.scale, bounds[3] * display.scale], *fit));
        }
    }
    out
}

/// The last frame can land a little before the file's duration.
const END_MARGIN: f64 = 0.05;

/// How far ahead of the playing position a new quality is parked, in ms of media time, for
/// local files and for network sources. It learns: shorter while the parked player is ready in
/// time, longer when it is not, so a switch takes no longer than the source needs.
static SWITCH_LEAD_MS: [std::sync::atomic::AtomicU32; 2] = [
    std::sync::atomic::AtomicU32::new(400),
    std::sync::atomic::AtomicU32::new(1000),
];

fn switch_lead(url: &str) -> &'static std::sync::atomic::AtomicU32 {
    &SWITCH_LEAD_MS[usize::from(!url.starts_with("file:"))]
}

/// Scales `url`'s lead by `factor`, within 0.4–3 s.
#[cfg(feature = "gpu")]
fn tune_lead(url: &str, factor: f64) {
    let lead = switch_lead(url);
    let next = (f64::from(lead.load(Ordering::Relaxed)) * factor).clamp(400.0, 3000.0);
    lead.store(next as u32, Ordering::Relaxed);
}
/// The new quality starts this far before the playing one reaches it, covering its start-up.
#[cfg(any(test, feature = "gpu"))]
const SWITCH_START: f64 = 0.12;
/// A page refreshing slower than [`SWITCH_START`] starts it one refresh ahead, up to this many
/// seconds: with a narrower window the playing one steps over it each time.
#[cfg(any(test, feature = "gpu"))]
const SWITCH_START_MAX: f64 = 1.0;

/// Opens the player for a source URL.
pub type Opener = fn(&str) -> Result<Box<dyn Player>, String>;

static INSTALLED: std::sync::OnceLock<Opener> = std::sync::OnceLock::new();
/// Transfers a non-live pushed stream's resume position across quality switches (`reopen_in_place`).
pub type StreamPositionTransfer = fn(&str, f64);

static STREAM_OPENER: std::sync::OnceLock<Opener> = std::sync::OnceLock::new();
static STREAM_POSITION_TRANSFER: std::sync::OnceLock<StreamPositionTransfer> =
    std::sync::OnceLock::new();

/// Installs the platform's players, for platforms whose decoders live outside this crate.
pub fn install(opener: Opener) {
    let _ = INSTALLED.set(opener);
}

/// Installs the pushed-stream (`lx-stream://`) player opener. Registered by the facade so
/// `lingxia-view` and its platform adapters remain independent of `lingxia-media`.
pub fn install_stream_opener(opener: Opener) {
    let _ = STREAM_OPENER.set(opener);
}

/// Installs the pushed-stream resume-position transfer hook used on quality hard-switches.
pub fn install_stream_position_transfer(transfer: StreamPositionTransfer) {
    let _ = STREAM_POSITION_TRANSFER.set(transfer);
}

/// Observes when a GPU `<video>` player starts or stops producing audible output.
pub type AudibilityObserver = fn(&str, bool);

static AUDIBILITY_OBSERVER: std::sync::OnceLock<AudibilityObserver> = std::sync::OnceLock::new();

/// Registers the host audio coordinator's audibility observer for GPU `<video>` players.
pub fn set_audibility_observer(observer: AudibilityObserver) {
    let _ = AUDIBILITY_OBSERVER.set(observer);
}

fn entry_audible(key: &str, entry: &Entry, sampled: Option<&Status>) -> bool {
    if entry.parked || entry.web || is_hidden(key) {
        return false;
    }
    match &entry.state {
        State::Ready(player) => {
            let audible = |s: &Status| !s.paused && !s.muted && s.volume > 0.0;
            sampled.map_or_else(|| audible(&player.status()), audible)
        }
        _ => false,
    }
}

/// Audibility changes in the order they were latched. The observer runs on its own thread:
/// changes are latched under render-path locks, where host code must never run.
static AUDIBLE: LazyLock<Option<mpsc::Sender<(String, bool)>>> = LazyLock::new(|| {
    let observer = *AUDIBILITY_OBSERVER.get()?;
    let (sender, receiver) = mpsc::channel::<(String, bool)>();
    let spawned = std::thread::Builder::new()
        .name("lingxia-video-audio".into())
        .spawn(move || {
            while let Ok((key, audible)) = receiver.recv() {
                observer(&key, audible);
            }
        });
    if let Err(error) = spawned {
        log::error!(target: "lingxia_view", "video audibility thread did not start: {error}");
        return None;
    }
    Some(sender)
});

/// Queues a change for the observer; callers hold the players lock, which keeps the queue in
/// latch order.
fn report_audible(key: &str, audible: bool) {
    if AUDIBILITY_OBSERVER.get().is_some()
        && let Some(sender) = AUDIBLE.as_ref()
    {
        let _ = sender.send((key.to_owned(), audible));
    }
}

fn sync_audible(key: &str, entry: &mut Entry) {
    sync_audible_from(key, entry, None);
}

fn sync_audible_from(key: &str, entry: &mut Entry, sampled: Option<&Status>) {
    let raw = entry_audible(key, entry, sampled);
    if entry.focus_paused {
        if !raw {
            entry.focus_paused = false;
        }
        return;
    }
    if entry.audible != raw {
        entry.audible = raw;
        report_audible(key, raw);
    }
}

/// The entry stops being audible without a status read: closed, reopened or removed.
fn silence(key: &str, entry: &mut Entry) {
    if std::mem::replace(&mut entry.audible, false) {
        report_audible(key, false);
    }
}

/// Routes a media key no page binds (`MediaPlayPause`…) to whichever player owns media keys;
/// `true` when one took it. `repeat` marks a held key's repeat.
pub type MediaKeyRouter = fn(&str, bool) -> bool;

static MEDIA_KEY_ROUTER: std::sync::OnceLock<MediaKeyRouter> = std::sync::OnceLock::new();

/// Registers the host's media key router, which knows the `lx.audio` players besides the videos.
pub fn set_media_key_router(router: MediaKeyRouter) {
    let _ = MEDIA_KEY_ROUTER.set(router);
}

pub(crate) fn route_media_key(name: &str, repeat: bool) -> bool {
    MEDIA_KEY_ROUTER
        .get()
        .is_some_and(|router| router(name, repeat))
}

/// What one press of fast-forward or rewind moves, in seconds, and how often a held one steps.
/// The host's `lx.audio` players step by the same rule through [`media_seek`].
const MEDIA_SEEK_STEP: f64 = 10.0;
const MEDIA_SEEK_INTERVAL: Duration = Duration::from_millis(200);

/// A held seek key's target: player, seconds, when last sent.
static MEDIA_SEEK: Mutex<Option<(String, f64, Instant)>> = Mutex::new(None);

/// What a player did with a media key. It mirrors lingxia-media's `VideoKey`: neither crate
/// depends on the other, so the host maps one onto the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKeyOutcome {
    Taken,
    /// The player has the key but no such command (next track, a seek on a live stream): the key
    /// is spent.
    NoSuchCommand,
    /// Its page is hidden or its box out of view: the key goes to what can be heard.
    Away,
}

/// Media key `name` on player `key`. A held key repeats only fast-forward and rewind.
pub fn media_key(key: &str, name: &str, repeat: bool) -> MediaKeyOutcome {
    let status = {
        let players = players();
        let Some(entry) = players.get(key) else {
            return MediaKeyOutcome::Away;
        };
        if entry.parked || is_hidden(key) {
            return MediaKeyOutcome::Away;
        }
        let mut status = match &entry.state {
            State::Ready(player) => player.status(),
            _ => Status::default(),
        };
        // A second press goes on from where the first one goes.
        status.current_time = entry.position(&status);
        status
    };
    let ops = match name {
        "MediaFastForward" | "MediaRewind" => {
            let Some(duration) = status
                .duration
                .filter(|d| can_seek(key, status.seekable) && d.is_finite())
            else {
                return MediaKeyOutcome::NoSuchCommand;
            };
            let forward = name == "MediaFastForward";
            match media_seek(key, status.current_time, duration, forward, repeat) {
                Some(target) => vec![VideoOp::Seek(target)],
                None => return MediaKeyOutcome::Taken,
            }
        }
        _ if repeat => return MediaKeyOutcome::Taken,
        "MediaPlayPause" if !status.paused => vec![VideoOp::Pause],
        "MediaPlayPause" | "MediaPlay" => vec![VideoOp::Play],
        "MediaPause" | "MediaStop" => vec![VideoOp::Pause],
        _ => return MediaKeyOutcome::NoSuchCommand,
    };
    for op in ops {
        if let Err(error) = command(key, op) {
            log::warn!(target: "lingxia_view", "video {key}: media key refused: {}", error.message);
        }
    }
    MediaKeyOutcome::Taken
}

/// Where a fast-forward or rewind on player `key` goes, in seconds; `None` while a held key waits
/// out the interval. A held key steps from where the last step went: the position moves only
/// once a seek lands.
pub fn media_seek(
    key: &str,
    position: f64,
    duration: f64,
    forward: bool,
    repeat: bool,
) -> Option<f64> {
    let step = if forward {
        MEDIA_SEEK_STEP
    } else {
        -MEDIA_SEEK_STEP
    };
    let mut held = MEDIA_SEEK.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let base = match held.as_ref() {
        Some((player, target, at)) if repeat && player == key => {
            if now.duration_since(*at) < MEDIA_SEEK_INTERVAL {
                return None;
            }
            *target
        }
        _ => position,
    };
    let target = (base + step).clamp(0.0, duration);
    *held = Some((key.to_owned(), target, now));
    Some(target)
}

/// Pauses player `key` on audio-focus loss without marking it for auto-resume on page show.
pub fn pause_for_focus(key: &str) -> bool {
    let mut players = players();
    let Some(entry) = players.get_mut(key) else {
        return false;
    };
    entry.resume = false;
    entry.parked = false;
    entry.focus_paused = true;
    entry.pending.retain(|op| !matches!(op, VideoOp::Play));
    match &mut entry.state {
        State::Ready(player) => {
            let _ = player.command(&VideoOp::Pause);
        }
        State::Opening => entry.pending.push(VideoOp::Pause),
        State::Failed(_) => {}
    }
    hold_switch(entry, None);
    silence(key, entry);
    true
}

/// The Apple player for `url` outside the registry, for the frame-pull memory test in
/// `tests/video_memory.rs`.
#[doc(hidden)]
#[cfg(all(feature = "gpu", target_vendor = "apple"))]
pub fn measure_player(url: &str) -> Result<Box<dyn Player>, String> {
    platform::open(url)
}

/// The opener tests' players, for their own URLs only, beside whichever opener another test
/// installed.
#[cfg(test)]
static TEST_OPENER: std::sync::OnceLock<Opener> = std::sync::OnceLock::new();

/// Every URL goes to [`TEST_OPENER`], for host tests driving built pages.
#[cfg(test)]
pub(crate) static TEST_OPENS_ALL: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Opens asked so far, and the keys with a player, for host tests.
#[cfg(all(test, feature = "gpu"))]
pub(crate) fn opens_asked() -> (u64, Vec<String>) {
    let mut keys: Vec<String> = players().keys().cloned().collect();
    keys.sort();
    (
        OPENS[0].load(Ordering::Relaxed) + OPENS[1].load(Ordering::Relaxed),
        keys,
    )
}

/// Page `scope`'s players count as drawn from here on: a test that only lays out draws nothing,
/// and a slow machine takes longer than [`IDLE`] over it.
#[cfg(test)]
pub(crate) fn stay_drawn(scope: u64) {
    for (key, entry) in players().iter_mut() {
        if scope_of(key) == Some(scope) {
            entry.drawn = Instant::now() + Duration::from_secs(600);
        }
    }
}

/// Routes every open to a player that never shows a frame.
#[cfg(all(test, feature = "gpu"))]
pub(crate) fn open_nothing_real() {
    struct Blank;
    impl Player for Blank {
        fn has_new(&self) -> bool {
            false
        }
    }
    TEST_OPENS_ALL.store(true, Ordering::SeqCst);
    let _ = TEST_OPENER.set(|_| Ok(Box::new(Blank)));
}

/// A WebGPU canvas's player: never closed idle, hidden or parked, so its last frame stays on
/// show; the canvas's ring holds no decoder to save.
fn is_canvas(entry: &Entry) -> bool {
    entry.canvas
}

/// The player of a WebGPU canvas's ring.
fn open_canvas(ring: &str) -> Result<Box<dyn Player>, String> {
    #[cfg(feature = "gpu")]
    return crate::webgpu::ring::open_player(ring);
    #[cfg(not(feature = "gpu"))]
    Err(format!(
        "VIDEO_UNSUPPORTED: no WebGPU canvas {ring} without the gpu feature"
    ))
}

/// Whether `key` plays a WebGPU canvas's frames.
fn plays_canvas(key: &str) -> bool {
    matches!(sources().get(key), Some(Ok(Media::Canvas(_))))
}

static WEBVIEW_OPENER: std::sync::OnceLock<Opener> = std::sync::OnceLock::new();

/// Installs the player of a `<webview>`'s captures, opened by its player key; a platform without
/// one shows a web view another way.
pub fn install_webview(opener: Opener) {
    let _ = WEBVIEW_OPENER.set(opener);
}

fn open_webview(key: &str) -> Result<Box<dyn Player>, String> {
    match WEBVIEW_OPENER.get() {
        Some(opener) => opener(key),
        None => Err("VIDEO_UNSUPPORTED: an embedded web view needs the GPU renderer".into()),
    }
}

/// The keys of page scope `scope`'s sources, each with whether it plays a canvas, for tests.
#[cfg(test)]
pub(crate) fn sources_of_scope(scope: u64) -> Vec<(String, bool)> {
    let mut keys: Vec<(String, bool)> = sources()
        .iter()
        .filter(|(key, _)| scope_of(key) == Some(scope))
        .map(|(key, media)| (key.clone(), matches!(media, Ok(Media::Canvas(_)))))
        .collect();
    keys.sort();
    keys
}

fn open(source: &str) -> Result<Box<dyn Player>, String> {
    #[cfg(test)]
    if (source.starts_with("https://example.invalid/") || TEST_OPENS_ALL.load(Ordering::SeqCst))
        && let Some(opener) = TEST_OPENER.get()
    {
        return opener(source);
    }
    if is_stream_url(source) {
        if let Some(opener) = STREAM_OPENER.get() {
            return opener(source);
        }
        return Err("VIDEO_UNSUPPORTED: no pushed-stream player installed on this platform".into());
    }
    if let Some(opener) = INSTALLED.get() {
        return opener(source);
    }
    platform::open(source)
}

enum State {
    Opening,
    Ready(Box<dyn Player>),
    Failed(VideoError),
}

/// What each page's last scene asked of its players, by key.
static SOURCES: LazyLock<Mutex<HashMap<String, Result<Media, VideoError>>>> =
    LazyLock::new(Default::default);

/// Closing a player can block on its decoder, so it ends off the caller's thread; when no
/// thread can be started it ends here instead of panicking.
fn drop_elsewhere<T: Send + 'static>(value: T) {
    let _ = std::thread::Builder::new()
        .name("lingxia-video-close".into())
        .spawn(move || drop(value));
}

/// Replaces `entry`'s state; a player it held closes off this thread, which holds `players()`
/// and may be the View worker mid-layout.
fn set_state(entry: &mut Entry, state: State) {
    // Only a ready player parks; one that reopens parks again if it plays out of view.
    if !matches!(state, State::Ready(_)) {
        entry.parked = false;
    }
    if let State::Ready(mut player) = std::mem::replace(&mut entry.state, state) {
        player.release_resources();
        drop_elsewhere(player);
    }
}

/// Cancels a quality switch; its next player closes like [`set_state`]'s.
fn cancel_switch(entry: &mut Entry) {
    if let Some(player) = entry.switch.take().and_then(|switch| switch.player) {
        drop_elsewhere(player);
    }
}

fn sources() -> MutexGuard<'static, HashMap<String, Result<Media, VideoError>>> {
    SOURCES.lock().unwrap_or_else(|p| p.into_inner())
}

/// The mute and volume a page's handle set on a player: they outlast it, until another source.
#[derive(Clone, Copy, Default)]
struct Sound {
    muted: Option<bool>,
    volume: Option<f32>,
}

static SOUNDS: LazyLock<Mutex<HashMap<String, Sound>>> = LazyLock::new(Default::default);

fn sounds() -> MutexGuard<'static, HashMap<String, Sound>> {
    SOUNDS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Closing an idle decoder leaves the source and its metadata with the handle.
struct Load {
    number: u64,
    live: bool,
    /// The player's last answer; `None` before its first.
    seekable: Option<bool>,
}

impl Load {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            live: false,
            seekable: None,
        }
    }
}

fn loads() -> MutexGuard<'static, HashMap<String, Load>> {
    static LOADS: LazyLock<Mutex<HashMap<String, Load>>> = LazyLock::new(Default::default);
    LOADS.lock().unwrap_or_else(|p| p.into_inner())
}

/// A scene asks `key` to play `source`: a new URL reopens the player, which keeps showing its
/// last frame until the new one's first.
pub(crate) fn configure(key: &str, source: Result<Media, VideoError>) {
    if sources().get(key) == Some(&source) {
        return;
    }
    // open_player snapshots the source and load number under this lock. Publishing
    // the URL first lets an old job open the new URL with the old load number.
    let mut open = players();
    let mut sources = sources();
    let previous = sources.get(key).cloned();
    if previous.as_ref() == Some(&source) {
        return;
    }
    // What the player opens; a change of props alone keeps it.
    #[derive(PartialEq)]
    enum Opens {
        Urls(Vec<(String, String)>),
        Canvas(String),
        WebView(String),
    }
    let url = |source: &Result<Media, VideoError>| match source {
        Ok(Media::Url(source)) => Some(Opens::Urls(source.variants.clone())),
        Ok(Media::Canvas(ring)) => Some(Opens::Canvas(ring.clone())),
        Ok(Media::WebView(key)) => Some(Opens::WebView(key.clone())),
        Err(_) => None,
    };
    let reopen = previous
        .as_ref()
        .is_some_and(|previous| url(previous) != url(&source));
    sources.insert(key.to_owned(), source);
    drop(sources);
    let mut configured = CONFIGURED.lock().unwrap_or_else(|p| p.into_inner());
    if configured.len() > 64 {
        configured.clear();
    }
    configured
        .entry(key.to_owned())
        .or_insert_with(Instant::now);
    drop(configured);
    // Open as the scene names the source, not at its first paint a frame later.
    {
        if previous.is_none() || reopen {
            loads().insert(key.to_owned(), Load::new());
        }
        // Another source starts at its own beginning, not where a closed player left the last
        // one, whose picture stays until the new one has its own. Under the players' lock, as a
        // player closing now leaves its place.
        if reopen && let Some((_, still)) = stills().iter_mut().find(|(k, _)| k == key) {
            still.place = None;
        }
        if !open.contains_key(key) {
            touch(&mut open, key);
        }
        if let (Some(height), Some(entry)) = (laid_out(key), open.get_mut(key)) {
            start_by_box(key, entry, height);
        }
        if reopen {
            sounds().remove(key);
        }
        if reopen && let Some(entry) = open.get_mut(key) {
            entry.duration = None;
            entry.from_start = true;
            entry.seeking = None;
            entry.returning = None;
            entry.pending.retain(|op| !matches!(op, VideoOp::Seek(_)));
            entry.held = false;
            entry.applied = None;
            cancel_switch(entry);
            entry.quality = None;
            // A laid-out box picks the new source's file before it opens.
            entry.auto = entry.view.and_then(|(px, _, _)| {
                source_of(key).and_then(|source| source.auto_label(px[1]).map(str::to_owned))
            });
            entry.auto_decided = entry.view.is_some();
            entry.box_wait = false;
            set_state(entry, State::Opening);
            request(key, &mut entry.state, Reason::Reopen);
            silence(key, entry);
        }
    }
}

/// When each key's source was first configured, for the first-frame phases.
static CONFIGURED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);

/// Each player's laid-out box height in points, so auto can pick its file before it draws.
static LAYOUT: LazyLock<Mutex<HashMap<String, f32>>> = LazyLock::new(Default::default);
/// The newest display's device pixels per point, as `f32` bits; 0 before the first display.
static SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Player `key`'s box is `height` points tall as laid out, drawn or not.
pub(crate) fn lay_out(key: &str, height: f32) {
    let mut layout = LAYOUT.lock().unwrap_or_else(|p| p.into_inner());
    if layout.len() > 256 {
        layout.clear();
    }
    layout.insert(key.to_owned(), height);
}

/// Player `key`'s laid-out box height in device pixels, once a display gave the scale.
fn laid_out(key: &str) -> Option<f32> {
    let scale = f32::from_bits(SCALE.load(Ordering::Relaxed));
    let height = *LAYOUT.lock().unwrap_or_else(|p| p.into_inner()).get(key)?;
    (scale > 0.0 && height >= 1.0).then_some(height * scale)
}

/// Opens the players still waiting for their box: by the box `display` draws them in, else by
/// their layout, so one below the fold opens as the page loads.
fn start_waiting(
    players: &mut HashMap<String, Entry>,
    display: &crate::DisplayList,
    views: &HashMap<&str, ([f32; 2], Fit)>,
) {
    SCALE.store(display.scale.to_bits(), Ordering::Relaxed);
    for (key, entry) in players.iter_mut().filter(|(_, entry)| entry.box_wait) {
        let height = views
            .get(key.as_str())
            .map(|&(px, _)| px[1])
            .or_else(|| laid_out(key));
        if let Some(height) = height {
            start_by_box(key, entry, height);
        }
    }
}

fn ms(duration: std::time::Duration) -> f64 {
    (duration.as_secs_f64() * 10_000.0).round() / 10.0
}

/// Player `key`'s URL source; `None` for a canvas, which has no URL, quality or props.
fn source_of(key: &str) -> Option<Source> {
    match sources().get(key)? {
        Ok(Media::Url(source)) => Some(source.clone()),
        _ => None,
    }
}

/// Why a player open was asked, as the open log line names it.
#[derive(Clone, Copy, Debug)]
enum Reason {
    /// A key drawn or configured for the first time.
    First,
    /// A key whose player closed idle, drawn again.
    Returned,
    /// The scene named another URL.
    Reopen,
    Retry,
    /// A file quality chosen before the player was ready.
    Quality,
    /// Asked again while the previous open was in flight.
    Again,
}

/// Players opening at once, across pages: a platform media service flooded with creates hangs
/// them, and a hung create can take the app down with it.
const OPENS_AT_ONCE: usize = if cfg!(any(target_os = "android", target_env = "ohos")) {
    2
} else {
    4
};

/// Repeated opens of one key without a frame between wait this long, doubling up to
/// [`BACKOFF_MAX`].
const BACKOFF: Duration = Duration::from_millis(250);
const BACKOFF_MAX: Duration = Duration::from_secs(4);
/// An open asked this long after the key's last one starts the backoff over.
const BACKOFF_RESET: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Flights {
    /// Keys whose open is queued or running; true once asked again meanwhile.
    open: HashMap<String, bool>,
    /// Per key: opens asked since its last frame, and when the last was asked.
    tries: HashMap<String, (u32, Instant)>,
}

static FLIGHTS: LazyLock<Mutex<Flights>> = LazyLock::new(Default::default);

fn flights() -> MutexGuard<'static, Flights> {
    FLIGHTS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Opens started, asks folded into one in flight, and opens held back by the backoff.
static OPENS: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// How long the next open of a key asked `tries` times since its last frame waits.
fn backoff(tries: u32) -> Duration {
    match tries {
        0 => Duration::ZERO,
        n => BACKOFF.saturating_mul(1 << (n - 1).min(8)).min(BACKOFF_MAX),
    }
}

/// Asks the opener for `key`'s player: one open per key at a time, a repeat folding into the
/// one in flight, and a key reopening without ever showing a frame backing off.
fn request(key: &str, state: &mut State, reason: Reason) {
    if unshown(key) {
        *state = State::Failed(no_picture());
        return;
    }
    let delay = {
        let mut flights = flights();
        if let Some(again) = flights.open.get_mut(key) {
            *again = true;
            OPENS[1].fetch_add(1, Ordering::Relaxed);
            return;
        }
        flights.open.insert(key.to_owned(), false);
        if flights.tries.len() > 256 {
            flights
                .tries
                .retain(|_, (_, at)| at.elapsed() < BACKOFF_RESET);
        }
        let now = Instant::now();
        let tries = flights.tries.entry(key.to_owned()).or_insert((0, now));
        if now.duration_since(tries.1) > BACKOFF_RESET {
            tries.0 = 0;
        }
        let delay = backoff(tries.0);
        *tries = (tries.0 + 1, now);
        delay
    };
    let count = OPENS[0].fetch_add(1, Ordering::Relaxed) + 1;
    if !delay.is_zero() {
        OPENS[2].fetch_add(1, Ordering::Relaxed);
    }
    log_open(key, reason, delay, count);
    let due = Instant::now() + delay;
    let sent = OPENER
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .send((due, Job::Open(key.to_owned())));
    if sent.is_err() {
        flights().open.remove(key);
        *state = State::Failed(VideoError::new(
            "VIDEO_DECODERS",
            "the opener is not running",
        ));
    }
}

/// An open of `key` finished: one asked meanwhile runs now, unless what landed already
/// plays the current source.
fn landed(key: &str) {
    let again = flights().open.remove(key).unwrap_or(false);
    if !again {
        return;
    }
    let current = source_of(key).map(|source| {
        let quality = players().get(key).and_then(wanted);
        source.url(quality.as_deref()).to_owned()
    });
    let mut players = players();
    let Some(entry) = players.get_mut(key) else {
        return;
    };
    let satisfied =
        matches!(entry.state, State::Ready(_)) && current.as_deref() == Some(&entry.url);
    if !satisfied {
        if matches!(entry.state, State::Ready(_)) {
            set_state(entry, State::Opening);
        }
        request(key, &mut entry.state, Reason::Again);
    }
}

/// A frame of `key` showed: its next open starts without waiting.
fn reset_backoff(key: &str) {
    flights().tries.remove(key);
}

/// The open log, at info so release logs name what asked: at most 10 lines a second.
fn log_open(key: &str, reason: Reason, delay: Duration, count: u64) {
    static WINDOW: Mutex<Option<(Instant, u32, u32)>> = Mutex::new(None);
    let mut window = WINDOW.lock().unwrap_or_else(|p| p.into_inner());
    let now = Instant::now();
    let (start, logged, dropped) = window.get_or_insert((now, 0, 0));
    if now.duration_since(*start) >= Duration::from_secs(1) {
        if *dropped > 0 {
            log::info!(target: "lingxia_view", "video open: {dropped} more not logged");
        }
        (*start, *logged, *dropped) = (now, 0, 0);
    }
    if *logged >= 10 {
        *dropped += 1;
        return;
    }
    *logged += 1;
    log::info!(
        target: "lingxia_view",
        "video open key={key} reason={reason:?} delayMs={} #{count}",
        delay.as_millis()
    );
}

fn settings_of(key: &str) -> Option<Settings> {
    source_of(key).map(|source| source.settings)
}

/// A play that shows no picture in this long fails as a network error, so the page can retry or
/// fall back instead of spinning.
const START_DEADLINE: Duration = Duration::from_secs(15);

/// The load and state of player `key`, while a page draws it.
pub(crate) fn status(key: &str) -> Option<(u64, Status)> {
    let mut players = players();
    let entry = players.get_mut(key)?;
    note_layer_frame(key, entry);
    let mut status = match &entry.state {
        State::Ready(player) => player.status(),
        State::Opening => Status::default(),
        State::Failed(error) => Status {
            error: Some(error.clone()),
            ..Status::default()
        },
    };
    if start_overdue(entry, &status) {
        let error = VideoError::new(
            "VIDEO_NETWORK",
            format!("no picture {} s after play", START_DEADLINE.as_secs()),
        );
        log::warn!(target: "lingxia_view", "video {key}: {}", error.message);
        cancel_switch(entry);
        set_state(entry, State::Failed(error.clone()));
        status = Status {
            error: Some(error),
            ..Status::default()
        };
    }
    settle_seek(entry, &status);
    status.seekable = Some(can_seek(key, status.seekable));
    let place = place_ahead(key, entry, &status);
    // Where it is going, not where its clock still is.
    if let Some(place) = entry.seeking.or(place) {
        let end = status.duration.or(entry.duration).filter(|d| d.is_finite());
        status.current_time = end.map_or(place, |end| place.min(end));
        status.ended = false;
    }
    let waits = entry.parked || entry.resume || !status.paused || entry.seeking.is_some();
    status.ended |= !waits && entry.ends_at(status.current_time, &status);
    let settings = settings_of(key).or_else(|| entry.applied.clone());
    status.ended &= !settings.is_some_and(|settings| settings.looped);
    status.seeking = entry.seeking.is_some();
    status.seeks = entry.seeks.clone();
    sync_audible_from(key, entry, Some(&status));
    // A hidden page's hold is not the page's pause: the player still reads as playing.
    if entry.resume {
        status.paused = false;
    }
    status.parked = entry.parked;
    let number = {
        let mut loads = loads();
        let load = loads.get_mut(key)?;
        if let Some(duration) = status.duration {
            load.live = duration.is_infinite();
            entry.duration = duration.is_finite().then_some(duration);
        }
        status.live = load.live;
        load.number
    };
    if let Some(frame) = &entry.frame {
        status.load_state = "ready";
        [status.video_width, status.video_height] = frame.size.map(u32::from);
    } else if status.duration.is_some() {
        status.load_state = "metadata";
    }
    let source = source_of(key);
    let labels = source.as_ref().map(Source::labels).unwrap_or_default();
    status.qualities = match (&entry.state, labels.is_empty()) {
        (State::Ready(player), true) => player.qualities(),
        _ => labels,
    };
    let stream = is_stream_url(&entry.url) || source.as_ref().is_some_and(Source::is_stream);
    status.quality = entry.quality.clone().unwrap_or_else(|| {
        if stream {
            status.qualities.first().cloned().unwrap_or_default()
        } else {
            "auto".into()
        }
    });
    status.shown = source
        .and_then(|source| {
            source
                .variants
                .into_iter()
                .find(|(label, url)| !label.is_empty() && *url == entry.url)
                .map(|(label, _)| label)
        })
        .or_else(|| (status.video_height > 0).then(|| format!("{}p", status.video_height)))
        .unwrap_or_default();
    Some((number, status))
}

/// Ends the seek the page asked for last once its player's has: at its place, or without
/// finishing where the player failed or turns out unable to seek.
fn settle_seek(entry: &mut Entry, status: &Status) {
    if status.error.is_some() || status.seekable == Some(false) {
        entry.seeking = None;
    } else if matches!(entry.state, State::Ready(_))
        && !status.seeking
        && entry.seeking.take().is_some()
    {
        entry.seeks.finish(status.current_time);
    }
}

/// Whether player `key` takes a seek, by its `answer` or, where it has none now, its last one.
fn can_seek(key: &str, answer: Option<bool>) -> bool {
    let mut loads = loads();
    let Some(load) = loads.get_mut(key) else {
        return answer != Some(false);
    };
    load.seekable = answer.or(load.seekable);
    load.seekable != Some(false)
}

fn ready_command(entry: &mut Entry, op: &VideoOp) -> Result<(), VideoError> {
    if *op == VideoOp::Play
        && let State::Ready(player) = &entry.state
    {
        let now = player.status();
        if entry.at_end(&now) {
            return restart(entry, &now, true);
        }
    }
    let State::Ready(player) = &mut entry.state else {
        unreachable!()
    };
    player.command(op)
}

/// Count a page seek that landed before the rewind, never the rewind itself.
fn restart(entry: &mut Entry, now: &Status, plays: bool) -> Result<(), VideoError> {
    settle_seek(entry, now);
    let State::Ready(player) = &mut entry.state else {
        unreachable!()
    };
    player.command(&VideoOp::Seek(0.0))?;
    entry.seeking = None;
    entry.returning = Some(0.0);
    entry.finished = false;
    let result = if plays {
        player.command(&VideoOp::Play)
    } else {
        Ok(())
    };
    hold_switch(entry, Some(0.0));
    if plays && result.is_ok() {
        entry.seeks.replays += 1;
    }
    result
}

/// The decoder's clock can still show the old place during a replay or reopen.
fn place_ahead(key: &str, entry: &mut Entry, status: &Status) -> Option<f64> {
    match &entry.state {
        State::Opening => entry
            .pending
            .iter()
            .rev()
            .find_map(|op| match op {
                VideoOp::Seek(time) => Some(*time),
                _ => None,
            })
            .or_else(|| still_place(key).map(|(time, _)| time)),
        State::Ready(_) if status.seeking => entry.returning,
        _ => {
            entry.returning = None;
            None
        }
    }
}

/// Times a play waiting for its first picture; only while pages poll, so a hidden page's wait does
/// not count.
fn start_overdue(entry: &mut Entry, status: &Status) -> bool {
    let waiting = matches!(entry.state, State::Ready(_))
        && entry.frame.is_none()
        && !entry.resume
        && !status.paused;
    let overdue;
    (entry.waiting, overdue) = start_wait(entry.waiting, waiting, Instant::now());
    overdue
}

fn start_wait(
    wait: Option<(Instant, Instant)>,
    waiting: bool,
    now: Instant,
) -> (Option<(Instant, Instant)>, bool) {
    if !waiting {
        return (None, false);
    }
    let since = match wait {
        // Not polled for a while (its page was away): the wait starts again.
        Some((since, seen)) if now.duration_since(seen) < Duration::from_secs(1) => since,
        _ => now,
    };
    (
        Some((since, now)),
        now.duration_since(since) >= START_DEADLINE,
    )
}

/// Applies `op` to player `key`, or queues it while the player opens.
pub(crate) fn command(key: &str, op: VideoOp) -> Result<(), VideoError> {
    // Noted for a player closed while out of view too, though the call itself fails.
    if sources().contains_key(key) {
        match op {
            VideoOp::SetMuted(muted) => {
                sounds().entry(key.to_owned()).or_default().muted = Some(muted);
            }
            VideoOp::SetVolume(volume) => {
                sounds().entry(key.to_owned()).or_default().volume = Some(volume);
            }
            _ => {}
        }
    }
    let mut players = players();
    let Some(entry) = players.get_mut(key) else {
        return Err(VideoError::new(
            "VIDEO_NO_PLAYER",
            "no <video> on this page shows this player",
        ));
    };
    if let VideoOp::SetQuality(label) = op {
        return set_quality(key, entry, label);
    }
    match op {
        VideoOp::Play | VideoOp::Retry => entry.held = false,
        VideoOp::Pause => entry.held = true,
        _ => {}
    }
    // Out of view, a play waits for the box to show again; a pause or retry ends the park.
    if entry.parked {
        match &op {
            VideoOp::Play => {
                entry.focus_paused = false;
                return Ok(());
            }
            VideoOp::Pause | VideoOp::Retry => entry.parked = false,
            _ => {}
        }
    }
    // A held player takes play and pause as what it does once its page shows again.
    if matches!(entry.state, State::Ready(_))
        && is_hidden(key)
        && matches!(op, VideoOp::Play | VideoOp::Pause)
    {
        entry.resume = op == VideoOp::Play;
        return Ok(());
    }
    if matches!(op, VideoOp::Play | VideoOp::Retry) {
        entry.focus_paused = false;
    }
    // One seek that landed since the last report still counts; one in flight is overtaken.
    if let VideoOp::Seek(_) = op {
        let mut answer = None;
        match &entry.state {
            State::Ready(player) => {
                let status = player.status();
                settle_seek(entry, &status);
                if let Some(error) = status.error {
                    return Err(error);
                }
                answer = status.seekable;
            }
            State::Failed(error) => return Err(error.clone()),
            State::Opening => {}
        }
        if !can_seek(key, answer) {
            return Err(VideoError::no_seek());
        }
        entry.returning = None;
    }
    let hold = match op {
        VideoOp::Pause => Some(None),
        VideoOp::Seek(time) => Some(Some(time)),
        _ => None,
    };
    let ready = matches!(entry.state, State::Ready(_));
    let outcome = match (&mut entry.state, op) {
        (_, VideoOp::Retry) => {
            loads().insert(key.to_owned(), Load::new());
            entry.duration = None;
            entry.applied = None;
            cancel_switch(entry);
            entry.frame_errors = 0;
            entry.waiting = None;
            entry.seeking = None;
            entry.returning = None;
            set_state(entry, State::Opening);
            request(key, &mut entry.state, Reason::Retry);
            Ok(())
        }
        (State::Ready(_), op) => ready_command(entry, &op),
        (State::Opening, op) => {
            entry.pending.push(op);
            Ok(())
        }
        (State::Failed(error), _) => Err(error.clone()),
    };
    if let Some(Some(time)) = hold
        && outcome.is_ok()
    {
        entry.seeking = Some(time);
        entry.seeks.asked += 1;
    }
    if ready && let Some(seek) = hold {
        hold_switch(entry, seek);
    }
    sync_audible(key, entry);
    outcome
}

/// The label a player's file resolves from: its pin, else what auto chose.
fn wanted(entry: &Entry) -> Option<String> {
    entry.quality.clone().or_else(|| entry.auto.clone())
}

/// A player waiting for its box opens on auto's file for a box `height` device px tall, unless
/// a pin already opened it.
fn start_by_box(key: &str, entry: &mut Entry, height: f32) {
    if !entry.box_wait || height.is_nan() || height < 1.0 {
        return;
    }
    entry.box_wait = false;
    entry.auto_decided = true;
    if entry.quality.is_some()
        || !matches!(entry.state, State::Opening)
        || flights().open.contains_key(key)
    {
        return;
    }
    entry.auto = source_of(key).and_then(|source| source.auto_label(height).map(str::to_owned));
    request(key, &mut entry.state, Reason::First);
}

/// Auto's file for a box `height` device px tall, chosen when the box is first laid out: a
/// player with no picture yet reopens on it; one already showing play keeps its file rather than
/// rebuffer.
fn choose_auto(key: &str, entry: &mut Entry, height: f32) {
    if entry.auto_decided || entry.quality.is_some() || height.is_nan() || height < 1.0 {
        return;
    }
    entry.auto_decided = true;
    let Some(source) = source_of(key) else {
        return;
    };
    let auto = source.auto_label(height).map(str::to_owned);
    if auto == entry.auto {
        return;
    }
    if let State::Ready(player) = &entry.state
        && entry.frame.is_some()
    {
        let now = player.status();
        if !(now.paused && now.current_time == 0.0) {
            return;
        }
    }
    let url = source.url(auto.as_deref()).to_owned();
    entry.auto = auto;
    if url == entry.url {
        return;
    }
    if matches!(entry.state, State::Ready(_)) {
        entry.url = url;
        entry.applied = None;
        set_state(entry, State::Opening);
    }
    // An open in flight lands on the first file and reopens on this one.
    request(key, &mut entry.state, Reason::Quality);
}

/// Picks quality `label` of player `key`: a file of `sources` opens beside the playing one and
/// takes over at the same position; an adaptive stream switches renditions itself.
fn set_quality(key: &str, entry: &mut Entry, label: Option<String>) -> Result<(), VideoError> {
    let Some(source) = source_of(key) else {
        return Err(VideoError::new(
            "VIDEO_NO_PLAYER",
            "this player has no source yet",
        ));
    };
    let labels = source.labels();
    if labels.is_empty() {
        let State::Ready(player) = &mut entry.state else {
            return Err(VideoError::new(
                "VIDEO_SOURCE",
                "the video is still opening",
            ));
        };
        let choices = player.qualities();
        if let Some(label) = &label
            && !choices.contains(label)
        {
            return Err(unknown_quality(label, &choices));
        }
        if label == entry.quality && entry.switch.is_none() {
            return Ok(());
        }
        let now = player.status();
        if player.quality_in_place(label.as_deref()) || (now.paused && now.current_time == 0.0) {
            player.set_quality(label.as_deref())?;
            // The latest choice wins: a switch still opening for an earlier one is dropped.
            cancel_switch(entry);
            entry.quality = label;
            return Ok(());
        }
        // A pin would otherwise wait out the buffered segments: a second player of the same
        // stream, pinned before it loads, takes over seamlessly like a file switch.
        let url = entry.url.clone();
        return start_switch(key, entry, label, url);
    }
    if let Some(label) = &label
        && !labels.contains(label)
    {
        return Err(unknown_quality(label, &labels));
    }
    let stream = source.variants.iter().any(|(_, url)| is_stream_url(url));
    if label.is_none() {
        if stream {
            return Err(VideoError::new(
                "VIDEO_UNSUPPORTED",
                "pushed streams have no auto quality; pick one of the source labels",
            ));
        }
        // An explicit auto chooses again for the box as it is now.
        entry.auto = entry
            .view
            .and_then(|(px, _, _)| source.auto_label(px[1]))
            .map(str::to_owned);
        entry.auto_decided |= entry.view.is_some();
    }
    let url = source
        .url(label.as_deref().or(entry.auto.as_deref()))
        .to_owned();
    if entry
        .switch
        .as_ref()
        .is_some_and(|switch| switch.url == url)
    {
        entry.switch.as_mut().unwrap().label = label;
        return Ok(());
    }
    if url == entry.url || !matches!(entry.state, State::Ready(_)) {
        // Same file, or nothing playing yet: the choice applies as the player opens.
        cancel_switch(entry);
        if url != entry.url {
            entry.url = url;
            entry.applied = None;
            set_state(entry, State::Opening);
            request(key, &mut entry.state, Reason::Quality);
        }
        entry.quality = label;
        return Ok(());
    }
    start_switch(key, entry, label, url)
}

fn start_switch(
    key: &str,
    entry: &mut Entry,
    label: Option<String>,
    url: String,
) -> Result<(), VideoError> {
    // A layer shows one player, and pushed streams hard-switch so they never hold two concurrent
    // camera sessions; keep the last frame while the next stream opens.
    if cfg!(not(feature = "gpu"))
        || is_layer(entry)
        || is_stream_url(&url)
        || is_stream_url(&entry.url)
    {
        reopen_in_place(key, entry, label, url);
        return Ok(());
    }
    cancel_switch(entry);
    entry.switch = Some(Switch {
        label,
        url: url.clone(),
        asked: Instant::now(),
        player: None,
        target: 0.0,
        started: false,
        seen: None,
        settings: Settings::default(),
    });
    let sent = OPENER
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .send((Instant::now(), Job::Switch(key.to_owned(), url)));
    if sent.is_err() {
        entry.switch = None;
        return Err(VideoError::new(
            "VIDEO_DECODERS",
            "the opener is not running",
        ));
    }
    Ok(())
}

/// Replaces the playing player with one of `url` that resumes where it is.
fn reopen_in_place(key: &str, entry: &mut Entry, label: Option<String>, url: String) {
    let (time, playing) = match &entry.state {
        State::Ready(player) => {
            let now = player.status();
            settle_seek(entry, &now);
            entry.duration = now.duration.or(entry.duration).filter(|d| d.is_finite());
            let time = entry.position(&now);
            (time, entry.resume || (!now.paused && !entry.at_end(&now)))
        }
        _ => (0.0, false),
    };
    let stream = is_stream_url(&url) || is_stream_url(&entry.url);
    if is_stream_url(&url)
        && time > 0.0
        && let Some(transfer) = STREAM_POSITION_TRANSFER.get()
    {
        transfer(&url, time);
    }
    cancel_switch(entry);
    entry.quality = label;
    entry.url = url;
    entry.applied = None;
    if !stream {
        entry.frame = None;
    }
    entry.waiting = None;
    set_state(entry, State::Opening);
    entry
        .pending
        .retain(|op| !matches!(op, VideoOp::Seek(_) | VideoOp::Play | VideoOp::Pause));
    if !stream {
        entry.pending.push(VideoOp::Seek(time));
    }
    entry.pending.push(if playing {
        VideoOp::Play
    } else {
        VideoOp::Pause
    });
    request(key, &mut entry.state, Reason::Quality);
    silence(key, entry);
}

fn is_layer(entry: &Entry) -> bool {
    matches!(&entry.state, State::Ready(player) if player.layer().is_some())
}

fn unknown_quality(label: &str, labels: &[String]) -> VideoError {
    VideoError::new(
        "VIDEO_SOURCE",
        format!(
            "no quality \"{label}\"; pick \"auto\" or one of {}",
            labels
                .iter()
                .map(|l| format!("\"{l}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )
}

/// A quality switch in flight: the next file's player, parked at `target` until the playing one
/// reaches it.
struct Switch {
    label: Option<String>,
    url: String,
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    asked: Instant,
    player: Option<Box<dyn Player>>,
    /// Media seconds the next player is parked at.
    target: f64,
    /// The next player was told to play.
    started: bool,
    /// The refresh that last looked at it.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    seen: Option<Instant>,
    /// The sound and rate the next player has; it follows the playing one's.
    settings: Settings,
}

/// Stops a switch's started player so it parks again: it plays only alongside the playing one,
/// and a seek moves its park to the new position.
fn hold_switch(entry: &mut Entry, seek: Option<f64>) {
    let Some(switch) = &mut entry.switch else {
        return;
    };
    let Some(next) = &mut switch.player else {
        return;
    };
    if std::mem::take(&mut switch.started) {
        let _ = next.command(&VideoOp::Pause);
    }
    if let Some(time) = seek {
        switch.target = time;
        let _ = next.command(&VideoOp::Seek(time));
    }
}

/// The last switches: label, ms from the ask to the swap, the frame gap across it and the
/// position step at it.
static SWITCHES: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

enum Job {
    Open(String),
    Switch(String, String),
    /// A player went out of view: the opener's wait shortens to its park deadline.
    Park,
}

struct Frame {
    /// The frame as a texture; `None` for a player showing it on its own layer.
    #[cfg(feature = "gpu")]
    picture: Option<(wgpu::Device, wgpu::TextureView)>,
    size: [u16; 2],
}

impl Frame {
    /// A frame on a player's own layer: the size of its picture.
    fn on_layer(size: [u16; 2]) -> Self {
        Self {
            #[cfg(feature = "gpu")]
            picture: None,
            size,
        }
    }

    #[cfg(feature = "gpu")]
    fn imported(device: &wgpu::Device, texture: &wgpu::Texture, size: [u16; 2]) -> Self {
        Self {
            picture: Some((device.clone(), texture.create_view(&Default::default()))),
            size,
        }
    }

    #[cfg(feature = "gpu")]
    fn view_for(&self, device: &wgpu::Device) -> Option<wgpu::TextureView> {
        let (owner, view) = self.picture.as_ref()?;
        (owner == device).then(|| view.clone())
    }

    /// A paused player or a pending import can have no replacement picture yet.
    #[cfg(feature = "gpu")]
    fn take_if(
        frame: &mut Option<Self>,
        stale: impl FnOnce(&wgpu::Device) -> bool,
    ) -> Option<Self> {
        let (device, _) = frame.as_ref()?.picture.as_ref()?;
        if !stale(device) {
            return None;
        }
        EPOCH.fetch_add(1, Ordering::Relaxed);
        frame.take()
    }

    /// The renderer holds the frame's pixels, not a layer.
    fn pictured(&self) -> bool {
        #[cfg(feature = "gpu")]
        return self.picture.is_some();
        #[cfg(not(feature = "gpu"))]
        false
    }
}

struct Entry {
    /// The last file length, so play can recognize the end while another quality opens.
    duration: Option<f64>,
    state: State,
    frame: Option<Frame>,
    drawn: Instant,
    requested: Instant,
    /// The first frame's import, until a present shows it.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    unshown: Option<Instant>,
    first_frame_ms: Option<u64>,
    first_present_us: Option<u64>,
    /// First-frame phases, ms: scene configure to the open request, queued for the opener,
    /// platform open, open to metadata, metadata to the first new frame, and that to its import.
    phases: [Option<f64>; 6],
    ready_at: Option<Instant>,
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    loaded_at: Option<Instant>,
    /// The first page draw showing this player, and its first frame's import after it.
    /// When a frame drawing the player's box first reached the screen.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    shown_at: Option<Instant>,
    after_shown_ms: Option<f64>,
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    new_at: Option<Instant>,
    frames: u64,
    import_us: [u64; 2],
    /// The props last applied; the player keeps a handle's change until they differ.
    applied: Option<Settings>,
    /// Commands sent while the player opened.
    pending: Vec<VideoOp>,
    /// Where the page's seek is going until it lands.
    seeking: Option<f64>,
    seeks: Seeks,
    /// Where the View itself takes a player on reopen or replay, until it is there.
    returning: Option<f64>,
    /// The URL playing; the chosen quality (`None`: auto) and a switch to another.
    url: String,
    quality: Option<String>,
    /// The file auto chose for the box (`None`: the first), and whether the box has chosen.
    auto: Option<String>,
    auto_decided: bool,
    /// Not opened yet: auto picks its file by the box, which no draw has laid out.
    box_wait: bool,
    /// Plays a WebGPU canvas's ring, not a URL.
    canvas: bool,
    /// Plays a `<webview>`'s captures: never parked or closed idle, and never audible.
    web: bool,
    switch: Option<Switch>,
    /// When the last frame was imported.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    imported: Option<Instant>,
    /// Paused because its page hid while it played; plays again when the page shows.
    resume: bool,
    /// A frame has drawn it: only such a player can go out of view, not a handle never shown.
    seen: bool,
    /// Since when frames of its page draw without it; a frame that draws it clears this.
    unseen: Option<Instant>,
    /// Paused for being out of view while it played; plays again once a frame draws it.
    parked: bool,
    /// Its clip had finished when its page hid; starts over once a frame draws it.
    finished: bool,
    /// Opening another source than before, which starts at its beginning.
    from_start: bool,
    /// The page's last word on playing was a pause: its finished clip waits at its start.
    held: bool,
    /// Last audibility reported to the host audio coordinator.
    audible: bool,
    /// Suppresses stale `audible = true` reads while an async focus-loss pause is landing.
    focus_paused: bool,
    /// Frames that failed in a row.
    frame_errors: u8,
    /// A play waiting for its first picture: since when, and when a page last polled it.
    waiting: Option<(Instant, Instant)>,
    /// The box "auto" stays within, and when it was last drawn that large.
    view: Option<([f32; 2], Fit, Instant)>,
}

impl Entry {
    fn position(&self, now: &Status) -> f64 {
        if now.seeking {
            self.seeking.or(self.returning).unwrap_or(now.current_time)
        } else if now.ended {
            // A replacement player gets the position but loses the native end flag.
            now.duration
                .or(self.duration)
                .filter(|d| d.is_finite())
                .unwrap_or(now.current_time)
        } else {
            now.current_time
        }
    }

    /// Whether `time` is the end of a clip that can go back from there.
    fn ends_at(&self, time: f64, now: &Status) -> bool {
        now.seekable != Some(false)
            && now.duration.or(self.duration).is_some_and(|end| {
                end.is_finite() && end > 0.0 && time >= (end - END_MARGIN).max(f64::MIN_POSITIVE)
            })
    }

    fn at_end(&self, now: &Status) -> bool {
        // During a seek the clock may still show the frame we are leaving.
        if now.seeking {
            self.seeking
                .or(self.returning)
                .is_some_and(|time| self.ends_at(time, now))
        } else {
            self.ends_at(self.position(now), now)
        }
    }

    /// Whether it has finished: by itself, or paused and sought to its end.
    fn stands_at_end(&self, now: &Status) -> bool {
        (now.ended && !now.seeking) || (now.paused && self.at_end(now))
    }

    fn new(state: State, url: String, now: Instant) -> Self {
        Self {
            duration: None,
            state,
            applied: None,
            pending: Vec::new(),
            seeking: None,
            seeks: Seeks::default(),
            returning: None,
            url,
            quality: None,
            auto: None,
            auto_decided: false,
            box_wait: false,
            canvas: false,
            web: false,
            switch: None,
            imported: None,
            resume: false,
            seen: false,
            unseen: None,
            parked: false,
            finished: false,
            from_start: false,
            held: false,
            audible: false,
            focus_paused: false,
            frame: None,
            drawn: now,
            requested: now,
            unshown: None,
            first_frame_ms: None,
            first_present_us: None,
            phases: [None; 6],
            ready_at: None,
            loaded_at: None,
            shown_at: None,
            after_shown_ms: None,
            new_at: None,
            frames: 0,
            import_us: [0; 2],
            frame_errors: 0,
            waiting: None,
            view: None,
        }
    }
}

static PLAYERS: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Default::default);

fn players() -> MutexGuard<'static, HashMap<String, Entry>> {
    PLAYERS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Redraws without the worker: count, skipped for want of a new frame, then total and max µs of
/// render, present, scene, images, encode and submit.
#[cfg(feature = "gpu")]
static REBINDS: Mutex<[u64; 14]> = Mutex::new([0; 14]);

/// Opens players and closes idle ones, so neither stalls a render.
static OPENER: LazyLock<Mutex<mpsc::Sender<(Instant, Job)>>> = LazyLock::new(|| {
    let (sender, receiver) = mpsc::channel::<(Instant, Job)>();
    // A few open threads: a stream's manifest fetch does not hold up a file behind it, and the
    // platform's media service never sees more than a few creates at once.
    let (pool, jobs) = mpsc::channel::<Job>();
    let jobs = std::sync::Arc::new(Mutex::new(jobs));
    for _ in 0..OPENS_AT_ONCE {
        let jobs = jobs.clone();
        let spawned = std::thread::Builder::new()
            .name("lingxia-video-open".into())
            .spawn(move || {
                loop {
                    let job = jobs.lock().unwrap_or_else(|p| p.into_inner()).recv();
                    match job {
                        Ok(Job::Open(key)) => {
                            open_player(&key);
                            landed(&key);
                        }
                        Ok(Job::Switch(key, url)) => open_switch(&key, &url),
                        Ok(Job::Park) => {}
                        Err(_) => return,
                    }
                }
            });
        if let Err(error) = spawned {
            log::error!(target: "lingxia_view", "video open thread did not start: {error}");
        }
    }
    let spawned = std::thread::Builder::new()
        .name("lingxia-video".into())
        .spawn(move || {
            // Opens held back by the backoff, by when each is due.
            let mut waiting: Vec<(Instant, Job)> = Vec::new();
            loop {
                let now = Instant::now();
                // A page that stops drawing once a player left its view parks the player here.
                let park_due = players()
                    .values()
                    .filter(|entry| !entry.parked)
                    .filter_map(|entry| entry.unseen)
                    .map(|since| (since + PARK_AFTER).saturating_duration_since(now))
                    .filter(|left| !left.is_zero())
                    .min();
                let wait = waiting
                    .iter()
                    .map(|(due, _)| due.saturating_duration_since(now))
                    .chain(park_due)
                    .min()
                    .unwrap_or(Duration::from_millis(500))
                    .min(Duration::from_millis(500));
                match receiver.recv_timeout(wait) {
                    Ok((_, Job::Park)) => {}
                    Ok(job) => waiting.push(job),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
                let now = Instant::now();
                let (due, later): (Vec<_>, Vec<_>) =
                    waiting.drain(..).partition(|(due, _)| *due <= now);
                waiting = later;
                for (_, job) in due {
                    if pool.send(job).is_err() {
                        log::error!(target: "lingxia_view", "video open threads are gone");
                    }
                }
                {
                    let now = Instant::now();
                    let mut players = players();
                    for (key, entry) in players.iter_mut() {
                        if entry
                            .unseen
                            .is_some_and(|since| now.saturating_duration_since(since) >= PARK_AFTER)
                            && !is_hidden(key)
                        {
                            out_of_view_for_long(key, entry);
                        }
                    }
                }
                // A shown page's player out of view closes after IDLE; a hidden page's, paused,
                // after HIDDEN_IDLE. Each leaves its last frame as a still.
                let idle: Vec<Entry> = {
                    let mut players = players();
                    let keys: Vec<String> = players
                        .iter()
                        .filter(|(key, entry)| {
                            // A frame still drawn keeps its player, hidden or not: closing it
                            // would only reopen it at the next draw.
                            !entry.web
                                && !is_canvas(entry)
                                && entry.drawn.elapsed() > IDLE
                                && (!is_hidden(key) || hidden_long(key))
                        })
                        .map(|(key, _)| key.clone())
                        .collect();
                    keys.iter()
                        .filter_map(|key| {
                            let mut entry = players.remove(key)?;
                            silence(key, &mut entry);
                            keep_still(key, &mut entry);
                            Some(entry)
                        })
                        .collect()
                };
                if !idle.is_empty() {
                    drop_elsewhere(idle);
                }
            }
        });
    if let Err(error) = spawned {
        log::error!(target: "lingxia_view", "video opener did not start: {error}");
    }
    Mutex::new(sender)
});

/// Scopes of pages that are hidden: their players hold still and keep their place.
static HIDDEN: LazyLock<Mutex<HashMap<u64, Instant>>> = LazyLock::new(Default::default);

/// Scopes of pages that cannot show a video: theirs fail rather than play unseen.
static UNSHOWN: LazyLock<Mutex<std::collections::HashSet<u64>>> = LazyLock::new(Default::default);

fn unshown(key: &str) -> bool {
    scope_of(key).is_some_and(|scope| {
        UNSHOWN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&scope)
    })
}

fn no_picture() -> VideoError {
    VideoError::new(
        "VIDEO_UNSUPPORTED",
        if cfg!(feature = "gpu") {
            "this device shows no video while the page draws without the graphics card"
        } else {
            "this app was built without the GPU renderer, which shows a <video>"
        },
    )
}

/// Whether the page of `scope` can show a video. Its players fail when it cannot, and open again
/// when it can.
pub(crate) fn set_shown(scope: u64, shown: bool) {
    {
        let mut scopes = UNSHOWN.lock().unwrap_or_else(|p| p.into_inner());
        let changed = if shown {
            scopes.remove(&scope)
        } else {
            scopes.insert(scope)
        };
        if !changed {
            return;
        }
    }
    for (key, entry) in players()
        .iter_mut()
        .filter(|(key, entry)| !entry.web && scope_of(key) == Some(scope))
    {
        if !shown {
            cancel_switch(entry);
            entry.pending.clear();
            silence(key, entry);
            set_state(entry, State::Failed(no_picture()));
        } else if matches!(entry.state, State::Failed(_)) {
            set_state(entry, State::Opening);
            request(key, &mut entry.state, Reason::Retry);
        }
    }
}

/// How long a hidden page keeps its paused decoders; after it they close, leaving stills.
const HIDDEN_IDLE: Duration = Duration::from_secs(30);

/// A closed player's last frame and place: its box shows the frame until the next player's
/// first one, which starts from the same place, so the box never shows the page behind it. A
/// layer's frame is not kept: only its place.
struct Still {
    frame: Option<Frame>,
    /// Where it was and whether it played; `None` for a finished clip, which starts over.
    place: Option<(f64, bool)>,
}

/// Bounded: each holds one frame's texture.
const STILLS_MAX: usize = 16;
static STILLS: LazyLock<Mutex<Vec<(String, Still)>>> = LazyLock::new(Default::default);

fn stills() -> MutexGuard<'static, Vec<(String, Still)>> {
    STILLS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Device replacement invalidates imported pictures, including closed players'
/// stills. Keep their playback positions and native-layer sizes.
#[cfg(feature = "gpu")]
pub(super) fn discard_device(device: &wgpu::Device) {
    // The last reference can destroy a device. Drop it outside both registries.
    let mut discarded = Vec::new();
    for entry in players().values_mut() {
        discarded.extend(Frame::take_if(&mut entry.frame, |owner| owner == device));
    }
    for (_, still) in stills().iter_mut() {
        discarded.extend(Frame::take_if(&mut still.frame, |owner| owner == device));
    }
    drop(discarded);
}

#[cfg(all(test, feature = "gpu"))]
pub(super) fn test_picture(key: &str, device: &wgpu::Device, view: &wgpu::TextureView) {
    struct Paused;
    impl Player for Paused {
        fn has_new(&self) -> bool {
            false
        }
    }
    let mut entry = Entry::new(
        State::Ready(Box::new(Paused)),
        String::new(),
        Instant::now(),
    );
    let texture = view.texture();
    let size = [texture.width() as u16, texture.height() as u16];
    entry.frame = Some(Frame::imported(device, texture, size));
    players().insert(key.to_owned(), entry);
}

#[cfg(all(test, feature = "gpu"))]
#[test]
fn device_loss_preserves_still_position_and_native_layer_frames() {
    let context = crate::renderer::gpu::Context::default();
    let mut devices = context.lock().unwrap();
    let id = pollster::block_on(devices.device(None)).unwrap();
    let device = &devices.devices[id].device;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 16,
            height: 9,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let other = crate::renderer::gpu::Context::default();
    let mut other = other.lock().unwrap();
    let next = pollster::block_on(other.device(None)).unwrap();
    let key = "7700991/lost-picture";
    let mut entry = Entry::new(State::Opening, String::new(), Instant::now());
    entry.frame = Some(Frame::on_layer([16, 9]));
    players().insert(key.to_owned(), entry);
    stills().push((
        key.to_owned(),
        Still {
            frame: Some(Frame::imported(device, &texture, [16, 9])),
            place: Some((5.0, false)),
        },
    ));
    assert!(frame_view(key, device).is_some());
    assert!(frame_view(key, &other.devices[next].device).is_none());
    discard_device(device);
    assert!(frame_view(key, device).is_none());
    assert_eq!(still_place(key), Some((5.0, false)));
    assert_eq!(frame_size(key), Some([16, 9]));
    forget_key(key);
}

/// Where a closed player was, and whether it played.
fn still_place(key: &str) -> Option<(f64, bool)> {
    stills()
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, still)| still.place)
}

fn still_size(key: &str) -> Option<[u16; 2]> {
    stills()
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, still)| still.frame.as_ref().map(|frame| frame.size))
}

/// Keeps a closing player's last frame and place under its key.
fn keep_still(key: &str, entry: &mut Entry) {
    let Some(frame) = entry.frame.take() else {
        return;
    };
    let place = match &entry.state {
        State::Ready(player) => {
            let status = player.status();
            let plays = !status.paused || entry.resume || entry.parked;
            if entry.stands_at_end(&status) || (plays && entry.at_end(&status)) {
                // A play asked of it while its page was hidden still holds, as does a pause.
                (plays || entry.held).then_some((0.0, plays))
            } else {
                Some((entry.position(&status), plays))
            }
        }
        _ => return,
    };
    let mut stills = stills();
    stills.retain(|(k, _)| k != key);
    if stills.len() >= STILLS_MAX {
        stills.remove(0);
    }
    stills.push((
        key.to_owned(),
        Still {
            frame: frame.pictured().then_some(frame),
            place,
        },
    ));
}

/// Memory runs low: hidden pages' decoders close now rather than after [`HIDDEN_IDLE`],
/// leaving stills; shown again, each reopens at its place.
pub(crate) fn release_hidden() {
    let closed: Vec<Entry> = {
        let mut players = players();
        let keys: Vec<String> = players
            .iter()
            .filter(|(key, entry)| !entry.web && !is_canvas(entry) && is_hidden(key))
            .map(|(key, _)| key.clone())
            .collect();
        keys.iter()
            .filter_map(|key| {
                let mut entry = players.remove(key)?;
                silence(key, &mut entry);
                keep_still(key, &mut entry);
                Some(entry)
            })
            .collect()
    };
    if !closed.is_empty() {
        drop_elsewhere(closed);
    }
}

/// Whether `key`'s page has been hidden longer than its decoders are kept.
fn hidden_long(key: &str) -> bool {
    scope_of(key).is_some_and(|scope| {
        HIDDEN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&scope)
            .is_some_and(|since| since.elapsed() > HIDDEN_IDLE)
    })
}

fn scope_of(key: &str) -> Option<u64> {
    key.split_once('/')
        .and_then(|(scope, _)| scope.parse().ok())
}

fn is_hidden(key: &str) -> bool {
    scope_of(key).is_some_and(|scope| {
        HIDDEN
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(&scope)
    })
}

/// A page hid or showed: its playing players pause and keep their position while it is hidden,
/// and those play again when it shows; ones paused before stay paused.
pub(crate) fn set_hidden(scope: u64, hidden: bool) {
    {
        let mut scopes = HIDDEN.lock().unwrap_or_else(|p| p.into_inner());
        let changed = if hidden {
            scopes.insert(scope, Instant::now()).is_none()
        } else {
            scopes.remove(&scope).is_some()
        };
        if !changed {
            return;
        }
    }
    let mut players = players();
    let now = Instant::now();
    for (key, entry) in players
        .iter_mut()
        .filter(|(key, _)| scope_of(key) == Some(scope))
    {
        // Shown again: not idle, whatever time passed while hidden.
        entry.drawn = now;
        if let State::Ready(player) = &mut entry.state {
            let now = player.status();
            entry.finished |= hidden && entry.stands_at_end(&now);
            let op = if hidden && !now.paused {
                entry.resume = true;
                Some(VideoOp::Pause)
            } else if !hidden && std::mem::take(&mut entry.resume) {
                if entry.unseen.is_some() {
                    // Its page last drew without it: it shows parked.
                    entry.parked = true;
                    None
                } else {
                    Some(VideoOp::Play)
                }
            } else {
                None
            };
            if let Some(op) = &op
                && let Err(error) = ready_command(entry, op)
            {
                log::warn!(target: "lingxia_view", "video {key}: {}", error.message);
            }
            if op == Some(VideoOp::Pause) {
                hold_switch(entry, None);
            }
        }
        sync_audible(key, entry);
    }
}

/// Scopes of closed pages, newest last. Scopes are never reused, so a late draw of a closed
/// page's key must not open a player nobody will close.
const GONE_MAX: usize = 256;
static GONE: Mutex<std::collections::VecDeque<u64>> = Mutex::new(std::collections::VecDeque::new());

fn is_gone(key: &str) -> bool {
    scope_of(key).is_some_and(|scope| {
        GONE.lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&scope)
    })
}

/// The page closed: its players close now, and its sources and stills go.
pub(crate) fn forget(scope: u64) {
    {
        let mut gone = GONE.lock().unwrap_or_else(|p| p.into_inner());
        if gone.len() >= GONE_MAX {
            gone.pop_front();
        }
        gone.push_back(scope);
    }
    HIDDEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&scope);
    UNSHOWN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&scope);
    let ours = |key: &String| scope_of(key) == Some(scope);
    stills().retain(|(key, _)| !ours(key));
    sources().retain(|key, _| !ours(key));
    sounds().retain(|key, _| !ours(key));
    loads().retain(|key, _| !ours(key));
    CONFIGURED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .retain(|key, _| !ours(key));
    flights().tries.retain(|key, _| !ours(key));
    let closed: Vec<Entry> = {
        let mut players = players();
        let keys: Vec<String> = players.keys().filter(|key| ours(key)).cloned().collect();
        keys.iter()
            .filter_map(|key| {
                let mut entry = players.remove(key)?;
                silence(key, &mut entry);
                Some(entry)
            })
            .collect()
    };
    if !closed.is_empty() {
        // A platform release can block; the page's teardown must not wait on it.
        drop_elsewhere(closed);
    }
}

/// Drops a single player `key` (such as an unmounted `<webview>`).
pub(crate) fn forget_key(key: &str) {
    stills().retain(|(k, _)| k != key);
    sources().remove(key);
    sounds().remove(key);
    loads().remove(key);
    CONFIGURED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(key);
    flights().tries.remove(key);
    let closed = {
        let mut players = players();
        players.remove(key).map(|mut closed| {
            silence(key, &mut closed);
            closed
        })
    };
    if let Some(closed) = closed {
        drop_elsewhere(closed);
    }
}

fn open_player(key: &str) {
    let picked = Instant::now();
    let (source, quality, number) = {
        let players = players();
        let Some(entry) = players.get(key) else {
            return;
        };
        let Some(number) = loads().get(key).map(|load| load.number) else {
            return;
        };
        let source = sources().get(key).cloned();
        (source, wanted(entry), number)
    };
    let mut url = String::new();
    let state = match source {
        Some(Ok(Media::Canvas(ring))) => match open_canvas(&ring) {
            Ok(player) => State::Ready(player),
            Err(error) => State::Failed(VideoError::from_message(&error)),
        },
        Some(Ok(Media::WebView(key))) => match open_webview(&key) {
            Ok(player) => State::Ready(player),
            Err(error) => State::Failed(VideoError::from_message(&error)),
        },
        Some(Ok(Media::Url(source))) => {
            url = source.url(quality.as_deref()).to_owned();
            let starts_paused = is_hidden(key)
                || stills()
                    .iter()
                    .find(|(k, _)| k == key)
                    .is_some_and(|(_, still)| matches!(still.place, Some((_, false))))
                || players()
                    .get(key)
                    .is_some_and(|e| e.pending.last() == Some(&VideoOp::Pause));
            // A recording's provider keeps its place itself, past its player: at its end once
            // finished, and where it was left when another source took over.
            if is_stream_url(&url)
                && let Some(transfer) = STREAM_POSITION_TRANSFER.get()
                && (players().get(key).is_some_and(|entry| entry.from_start)
                    || stills().iter().any(|(k, still)| {
                        k == key && still.place.is_none_or(|(time, _)| time == 0.0)
                    }))
            {
                transfer(&url, 0.0);
            }
            match open(&url) {
                Ok(mut player) => {
                    let mut initial = source.settings.clone();
                    let sound = sounds().get(key).copied().unwrap_or_default();
                    initial.muted = sound.muted.unwrap_or(initial.muted);
                    initial.volume = sound.volume.unwrap_or(initial.volume);
                    if starts_paused {
                        initial.paused = true;
                    }
                    player.apply(&initial, None);
                    State::Ready(player)
                }
                Err(error) => {
                    log::warn!(target: "lingxia_view", "video {key}: {error}");
                    State::Failed(VideoError::from_message(&error))
                }
            }
        }
        Some(Err(error)) => State::Failed(error),
        None => State::Failed(VideoError::new("VIDEO_SOURCE", "no source")),
    };
    // The first transport query can wait for the decoder after play. Keep it on the
    // opener before taking the registry lock shared by every page and the render thread.
    let mut initial = match &state {
        State::Ready(player) if !url.starts_with("lx-webview://") => Some(player.status()),
        _ => None,
    };
    let mut wake = false;
    // Evicted while opening: the player closes here, unused.
    let _unused = match players().get_mut(key) {
        Some(entry) => {
            // A retry or a switch back to the same URL can overtake an open too.
            if unshown(key)
                || loads().get(key).is_none_or(|load| load.number != number)
                || (!url.is_empty()
                    && source_of(key)
                        .is_none_or(|source| source.url(wanted(entry).as_deref()) != url))
            {
                return;
            }
            let now = Instant::now();
            entry.phases[1] = Some(ms(picked.saturating_duration_since(entry.requested)));
            entry.phases[2] = Some(ms(now.saturating_duration_since(picked)));
            entry.ready_at = Some(now);
            entry.from_start = false;
            let old = std::mem::replace(&mut entry.state, state);
            if let State::Ready(player) = &mut entry.state {
                entry.applied = settings_of(key);
                // A reopened stream keeps its pin; auto never replaces it.
                if entry.quality.is_some()
                    && source_of(key).is_some_and(|source| source.labels().is_empty())
                {
                    initial = None;
                    if let Err(error) = player.set_quality(entry.quality.as_deref()) {
                        log::warn!(target: "lingxia_view", "video {key} quality: {}", error.message);
                        entry.quality = None;
                    }
                }
                // A reopened player picks up where its still left off.
                if let Some((time, playing)) = still_place(key) {
                    if is_stream_url(&url) {
                        entry.pending.insert(
                            0,
                            if playing {
                                VideoOp::Play
                            } else {
                                VideoOp::Pause
                            },
                        );
                    } else {
                        entry.pending.insert(0, VideoOp::Seek(time));
                        entry.pending.insert(
                            1,
                            if playing {
                                VideoOp::Play
                            } else {
                                VideoOp::Pause
                            },
                        );
                    }
                }
                if is_hidden(key)
                    && !initial
                        .as_ref()
                        .map_or_else(|| player.status().paused, |s| s.paused)
                {
                    entry.resume = true;
                    entry.pending.push(VideoOp::Pause);
                }
                let last_seek = entry
                    .pending
                    .iter()
                    .rposition(|op| matches!(op, VideoOp::Seek(_)));
                if last_seek.is_some() {
                    player.discard_first();
                }
                // The View's own seek, back to where the player was, is not the page's.
                let asked = entry.seeking.take().and(last_seek);
                for (index, op) in std::mem::take(&mut entry.pending).into_iter().enumerate() {
                    initial = None;
                    let done = ready_command(entry, &op);
                    if let VideoOp::Seek(time) = op {
                        entry.seeking = (asked == Some(index) && done.is_ok()).then_some(time);
                        entry.returning = (asked != Some(index) && done.is_ok()).then_some(time);
                    }
                    if let Err(error) = done {
                        log::warn!(target: "lingxia_view", "video {key}: {}", error.message);
                    }
                }
            }
            entry.url = url;
            wake = entry.frame.is_none() && matches!(entry.state, State::Ready(_));
            sync_audible_from(key, entry, initial.as_ref());
            old
        }
        None => state,
    };
    drop(_unused);
    #[cfg(feature = "gpu")]
    if wake {
        crate::renderer::surfaces::wake_video();
    }
    #[cfg(not(feature = "gpu"))]
    let _ = wake;
}

/// Opens the next quality's file paused, matched to the playing one's sound and rate, and parks
/// it a lead ahead of the playing position.
fn open_switch(key: &str, url: &str) {
    let Some(source) = source_of(key) else {
        return;
    };
    let label = players()
        .get(key)
        .and_then(|entry| entry.switch.as_ref().map(|switch| switch.label.clone()))
        .flatten();
    let mut next = match open(url) {
        Ok(mut player) if source.labels().is_empty() => {
            match player.set_quality(label.as_deref()) {
                Ok(()) => player,
                Err(error) => {
                    log::warn!(target: "lingxia_view", "video {key} quality: {}", error.message);
                    if let Some(entry) = players().get_mut(key) {
                        entry.switch = None;
                    }
                    return;
                }
            }
        }
        Ok(player) => player,
        Err(error) => {
            log::warn!(target: "lingxia_view", "video {key} quality: {error}");
            if let Some(entry) = players().get_mut(key) {
                entry.switch = None;
            }
            return;
        }
    };
    // The switch shows the next player from its parked position, never its opening frame.
    next.discard_first();
    let mut players = players();
    let Some(entry) = players.get_mut(key) else {
        return;
    };
    let State::Ready(playing) = &entry.state else {
        return;
    };
    let now = playing.status();
    let settings = Settings {
        paused: true,
        muted: now.muted,
        looped: source.settings.looped,
        rate: now.playback_rate,
        volume: now.volume,
    };
    next.apply(&settings, None);
    let target = if now.paused || now.seeking {
        entry.position(&now)
    } else {
        lead(
            url,
            now.current_time,
            now.playback_rate,
            now.duration,
            source.settings.looped,
        )
    };
    let _ = next.command(&VideoOp::Seek(target));
    match &mut entry.switch {
        Some(switch) if switch.url == url => {
            // A choice made while this opened wins: a stream pins it now, a file's label follows.
            if switch.label != label
                && source.labels().is_empty()
                && let Err(error) = next.set_quality(switch.label.as_deref())
            {
                log::warn!(target: "lingxia_view", "video {key} quality: {}", error.message);
                entry.switch = None;
                return;
            }
            switch.player = Some(next);
            switch.target = target;
            switch.settings = settings;
        }
        // Superseded or cancelled while opening.
        _ => {}
    }
}

/// The position a lead ahead of `time`: past the end of a looping source it lies in the next
/// loop, otherwise it stops short of the end.
fn lead(url: &str, time: f64, rate: f32, duration: Option<f64>, looped: bool) -> f64 {
    let seconds = f64::from(switch_lead(url).load(Ordering::Relaxed)) / 1000.0;
    park(time + seconds * f64::from(rate.max(0.25)), duration, looped)
}

fn park(ahead: f64, duration: Option<f64>, looped: bool) -> f64 {
    match duration.filter(|d| d.is_finite()) {
        Some(duration) if looped && duration > 0.1 => ahead.rem_euclid(duration),
        Some(duration) => ahead.min((duration - END_MARGIN).max(0.0)),
        None => ahead,
    }
}

/// Media seconds from `now` until the playing one reaches `target`; negative once past it. A
/// looping source reaches a target behind it on its next loop.
#[cfg(any(test, feature = "gpu"))]
fn until(now: f64, target: f64, duration: Option<f64>, looped: bool) -> f64 {
    let gap = target - now;
    match duration.filter(|d| d.is_finite()) {
        Some(duration) if looped && duration > 0.1 => {
            let gap = gap.rem_euclid(duration);
            if gap > duration / 2.0 {
                gap - duration
            } else {
                gap
            }
        }
        _ => gap,
    }
}

/// What a switch does at a refresh while the playing one plays.
#[cfg(any(test, feature = "gpu"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Wait,
    /// It passed the parked position before the next player was ready.
    Repark,
    /// Start the parked player so its frames are ready as the position arrives.
    Start,
    /// The started player takes over.
    Bind,
}

#[cfg(any(test, feature = "gpu"))]
fn step(now: &Status, target: f64, started: bool, looped: bool, refresh: f64) -> Step {
    let start = refresh.clamp(SWITCH_START, SWITCH_START_MAX);
    let ahead = until(now.current_time, target, now.duration, looped);
    if started {
        if ahead > 0.0 { Step::Wait } else { Step::Bind }
    } else if ahead < -0.05 {
        Step::Repark
    } else if ahead > start * f64::from(now.playback_rate) {
        Step::Wait
    } else {
        Step::Start
    }
}

/// A player that failed or cannot seek may never report a landing.
#[cfg(any(test, feature = "gpu"))]
fn switch_waits_for_seek(status: &Status) -> bool {
    status.seeking && status.seekable != Some(false) && status.error.is_none()
}

/// Moves a switch on at a refresh: starts the next player just before the playing one reaches
/// its position, then binds its frame once the playing one has, so the picture never stalls.
#[cfg(feature = "gpu")]
fn advance_switch(key: &str, entry: &mut Entry, device: &wgpu::Device, queue: &wgpu::Queue) {
    if entry
        .switch
        .as_ref()
        .is_none_or(|switch| switch.player.is_none())
    {
        return;
    }
    let now = match &entry.state {
        State::Ready(playing) => playing.status(),
        _ => Status::default(),
    };
    if switch_waits_for_seek(&now) {
        return;
    }
    if now.paused {
        // Paused mid-switch by the page's props, a handle or the host: the next player parks.
        hold_switch(entry, None);
    }
    let looped = entry
        .applied
        .as_ref()
        .is_some_and(|settings| settings.looped);
    let Some(switch) = &mut entry.switch else {
        return;
    };
    let Some(next) = &mut switch.player else {
        return;
    };
    let refresh = switch
        .seen
        .replace(Instant::now())
        .map_or(0.0, |seen| seen.elapsed().as_secs_f64());
    let follow = Settings {
        muted: now.muted,
        rate: now.playback_rate,
        volume: now.volume,
        ..switch.settings.clone()
    };
    if follow != switch.settings {
        next.apply(&follow, Some(&switch.settings));
        switch.settings = follow;
    }
    if now.paused {
        if (now.current_time - switch.target).abs() > 0.02 {
            switch.target = now.current_time;
            let _ = next.command(&VideoOp::Seek(switch.target));
            return;
        }
    } else {
        match step(&now, switch.target, switch.started, looped, refresh) {
            Step::Wait => return,
            Step::Repark => {
                // The playing one passed the parked position before it was ready: park further on.
                tune_lead(&switch.url, 2.0);
                switch.target = lead(
                    &switch.url,
                    now.current_time,
                    now.playback_rate,
                    now.duration,
                    looped,
                );
                let _ = next.command(&VideoOp::Seek(switch.target));
                return;
            }
            Step::Start => {
                // Ready in time (its parked frame is decoded): the next switch parks closer.
                let parked =
                    (next.status().current_time - switch.target).abs() < 0.05 && next.has_new();
                tune_lead(&switch.url, if parked { 0.8 } else { 1.5 });
                let _ = next.command(&VideoOp::Play);
                switch.started = true;
                return;
            }
            Step::Bind => {}
        }
    }
    if switch_waits_for_seek(&next.status()) {
        return;
    }
    let Ok(Some((texture, size))) = next.next_frame(device, queue) else {
        return;
    };
    let after = next.status().current_time;
    let switch = entry.switch.take().unwrap();
    let gap = entry.imported.map(|at| at.elapsed().as_secs_f64() * 1000.0);
    let record = serde_json::json!({
        "player": key,
        "quality": switch.label.clone().unwrap_or_else(|| "auto".into()),
        "switchMs": switch.asked.elapsed().as_millis() as u64,
        "frameGapMs": gap.map(|g| (g * 10.0).round() / 10.0),
        "positionStep": ((after - now.current_time) * 1000.0).round() / 1000.0,
    });
    log::info!(target: "lingxia_view", "video quality switch {record}");
    {
        let mut switches = SWITCHES.lock().unwrap_or_else(|p| p.into_inner());
        if switches.len() >= 8 {
            switches.remove(0);
        }
        switches.push(record);
    }
    if entry.frame.as_ref().is_none_or(|frame| frame.size != size) {
        EPOCH.fetch_add(1, Ordering::Relaxed);
    }
    entry.frame = Some(Frame::imported(device, &texture, size));
    entry.imported = Some(Instant::now());
    entry.frames += 1;
    entry.url = switch.url;
    entry.quality = switch.label;
    set_state(entry, State::Ready(switch.player.unwrap()));
}

/// The page scope `display` draws. A window overlay shows only part of its page, so it says
/// nothing about what is out of view.
fn display_scope(display: &crate::DisplayList) -> Option<u64> {
    (!display.see_through).then_some(display.retained.video_scope)
}

/// A frame of page `scope` drew `drawn` (sorted) and no other of its players: each of those is
/// out of view from now, and parks once out for [`PARK_AFTER`].
fn out_of_view(
    players: &mut HashMap<String, Entry>,
    scope: Option<u64>,
    drawn: &[&str],
    now: Instant,
) {
    let Some(scope) = scope else {
        return;
    };
    if HIDDEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .contains_key(&scope)
    {
        return;
    }
    let mut newly = false;
    for (key, entry) in players.iter_mut() {
        if !entry.seen
            || scope_of(key) != Some(scope)
            || drawn.binary_search(&key.as_str()).is_ok()
            || entry.web
            || is_canvas(entry)
        {
            continue;
        }
        let since = *entry.unseen.get_or_insert_with(|| {
            newly = true;
            now
        });
        if now.saturating_duration_since(since) >= PARK_AFTER {
            out_of_view_for_long(key, entry);
        }
    }
    if newly {
        let _ = OPENER
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send((now, Job::Park));
    }
}

/// Parks a playing player out of view: it pauses where it is, falls silent and keeps its frame.
fn out_of_view_for_long(key: &str, entry: &mut Entry) {
    if entry.parked {
        return;
    }
    let State::Ready(player) = &mut entry.state else {
        return;
    };
    if player.status().paused {
        return;
    }
    if let Err(error) = player.command(&VideoOp::Pause) {
        log::warn!(target: "lingxia_view", "video {key}: park: {}", error.message);
        return;
    }
    entry.parked = true;
    hold_switch(entry, None);
    silence(key, entry);
}

/// Sends a clip that has ended back to its beginning, to play if it is one that plays by itself
/// and the page did not pause it.
fn start_over(key: &str, entry: &mut Entry) {
    let State::Ready(player) = &mut entry.state else {
        return;
    };
    let now = player.status();
    if now.seeking || !entry.stands_at_end(&now) || !can_seek(key, now.seekable) {
        return;
    }
    let live = now.duration.map_or_else(
        || loads().get(key).is_some_and(|load| load.live),
        f64::is_infinite,
    );
    if live {
        return;
    }
    let plays = !entry.held && settings_of(key).is_some_and(|settings| !settings.paused);
    if let Err(error) = restart(entry, &now, plays) {
        log::warn!(target: "lingxia_view", "video {key}: start over: {}", error.message);
    }
}

/// A frame draws `key` again: a parked player plays on from where it stopped, and a finished
/// clip starts over.
fn into_view(key: &str, entry: &mut Entry) {
    entry.seen = true;
    let away = entry
        .unseen
        .take()
        .is_some_and(|since| since.elapsed() >= PARK_AFTER);
    if !std::mem::take(&mut entry.parked) {
        entry.finished |= away;
        if entry.finished && !is_hidden(key) {
            entry.finished = false;
            start_over(key, entry);
        }
        return;
    }
    if is_hidden(key) {
        entry.resume = true;
        return;
    }
    if matches!(entry.state, State::Ready(_))
        && let Err(error) = ready_command(entry, &VideoOp::Play)
    {
        log::warn!(target: "lingxia_view", "video {key}: unpark: {}", error.message);
    }
}

/// Waits for the frames the canvases `display` draws have still on the GPU, a moment at most.
#[cfg(feature = "gpu")]
pub(crate) fn finish_canvases(display: &crate::DisplayList) {
    for key in keys(display) {
        let ring = match sources().get(key) {
            Some(Ok(Media::Canvas(ring))) => crate::webgpu::ring::existing(ring),
            _ => None,
        };
        if let Some(ring) = ring {
            ring.finish(Duration::from_millis(16));
        }
    }
}

fn keys(display: &crate::DisplayList) -> Vec<&str> {
    let mut keys: Vec<&str> = display
        .commands
        .iter()
        .chain(&display.unseen_media)
        .filter_map(|paint| match paint {
            Paint::Video { player, .. } => Some(player.as_str()),
            _ => None,
        })
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// A player of `display` is open but has no frame bound yet.
#[cfg(feature = "gpu")]
pub(crate) fn awaits_first(display: &crate::DisplayList) -> bool {
    let players = players();
    keys(display).iter().any(|key| {
        players
            .get(*key)
            .is_some_and(|entry| entry.frame.is_none() && matches!(entry.state, State::Ready(_)))
            && still_size(key).is_none()
    })
}

#[cfg(feature = "gpu")]
pub(crate) fn draws_video(display: &crate::DisplayList) -> bool {
    display
        .commands
        .iter()
        .chain(&display.unseen_media)
        .any(|paint| matches!(paint, Paint::Video { .. }))
}

/// The size of the newest frame of `player`, once one is bound.
pub(crate) fn frame_size(player: &str) -> Option<[u16; 2]> {
    let shown = players()
        .get(player)
        .and_then(|entry| entry.frame.as_ref().map(|frame| frame.size));
    shown.or_else(|| still_size(player))
}

/// A view of the newest frame of `player`, once one is bound.
#[cfg(feature = "gpu")]
pub(crate) fn frame_view(player: &str, device: &wgpu::Device) -> Option<wgpu::TextureView> {
    if let Some(frame) = players().get(player).and_then(|entry| entry.frame.as_ref())
        && frame.pictured()
    {
        return frame.view_for(device);
    }
    stills()
        .iter()
        .find(|(key, _)| key == player)
        .and_then(|(_, still)| still.frame.as_ref())
        .and_then(|frame| frame.view_for(device))
}

/// Marks the players of `display` drawn, asking for those not open yet; true when one of them
/// has a frame newer than the one bound.
#[cfg(feature = "gpu")]
pub(crate) fn has_new(display: &crate::DisplayList) -> bool {
    let keys = keys(display);
    if keys.is_empty() {
        SCALE.store(display.scale.to_bits(), Ordering::Relaxed);
        let mut players = players();
        out_of_view(&mut players, display_scope(display), &keys, Instant::now());
        if players.values().any(|entry| entry.box_wait) {
            start_waiting(&mut players, display, &HashMap::new());
        }
        return false;
    }
    let mut players = players();
    let mut new = false;
    let views = views(display);
    start_waiting(&mut players, display, &views);
    out_of_view(&mut players, display_scope(display), &keys, Instant::now());
    for key in keys {
        let touched = touch(&mut players, key).is_some();
        if !touched {
            continue;
        }
        if let Some(entry) = players.get_mut(key) {
            if let Some(&(px, fit)) = views.get(key) {
                let now = Instant::now();
                let larger = entry.view.is_none_or(|(held, _, at)| {
                    px[0] * px[1] >= held[0] * held[1] || now.duration_since(at) > VIEW_SETTLE
                });
                if larger {
                    entry.view = Some((px, fit, now));
                }
                choose_auto(key, entry, px[1]);
            }
            if let (State::Ready(player), Some((px, fit, _))) = (&mut entry.state, entry.view) {
                player.set_view(px, fit);
            }
            if let State::Ready(player) = &entry.state {
                if entry.frame.is_none()
                    && entry.loaded_at.is_none()
                    && player.status().duration.is_some()
                {
                    entry.loaded_at = Some(Instant::now());
                }
                let fresh = player.has_new();
                if fresh && entry.new_at.is_none() {
                    entry.new_at = Some(Instant::now());
                }
                new |= fresh;
            }
            new |= entry
                .switch
                .as_ref()
                .is_some_and(|switch| switch.player.as_ref().is_some_and(|next| next.has_new()));
        }
    }
    for (key, entry) in players.iter_mut() {
        sync_audible(key, entry);
    }
    drop(players);
    new
}

fn touch<'a>(players: &'a mut HashMap<String, Entry>, key: &str) -> Option<&'a mut Entry> {
    keep(players, key, true)
}

/// Keeps `key`'s player open and to its props. `fresh`: a new frame draws it, which brings it
/// back into view.
fn keep<'a>(
    players: &'a mut HashMap<String, Entry>,
    key: &str,
    fresh: bool,
) -> Option<&'a mut Entry> {
    if !players.contains_key(key) {
        let web = plays_webview(key);
        // Its decoder closed for a long hide, or its page closed: no new player for it.
        if (hidden_long(key) && !web) || is_gone(key) {
            return None;
        }
        let now = Instant::now();
        let mut box_wait = false;
        let (state, url, synchronous) = if web {
            let state = match open_webview(key) {
                Ok(player) => State::Ready(player),
                Err(error) => State::Failed(VideoError::from_message(&error)),
            };
            (state, String::new(), true)
        } else {
            let mut state = State::Opening;
            let reason = if still_size(key).is_some() {
                Reason::Returned
            } else {
                Reason::First
            };
            // Files auto picks by box open once the box is known, on the file it picks.
            box_wait = source_of(key).is_some_and(|source| source.picks_by_box());
            if !box_wait {
                request(key, &mut state, reason);
            }
            (state, String::new(), false)
        };
        let mut entry = Entry::new(state, url, now);
        entry.box_wait = box_wait;
        entry.canvas = plays_canvas(key);
        entry.web = web;
        entry.phases[0] = CONFIGURED
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(key)
            .map(|at| ms(now.saturating_duration_since(*at)));
        entry.ready_at = synchronous.then_some(now);
        entry.loaded_at = synchronous.then_some(now);
        players.insert(key.to_owned(), entry);
        if !synchronous {
            return None;
        }
    }
    let entry = players.get_mut(key)?;
    entry.drawn = Instant::now();
    if fresh || entry.unseen.is_none() {
        into_view(key, entry);
    }
    if let State::Ready(player) = &mut entry.state
        && let Some(mut settings) = settings_of(key)
    {
        // An open player keeps its transport and mute: the handle drives them from here.
        if let Some(applied) = &entry.applied {
            settings.paused = applied.paused;
            settings.muted = applied.muted;
        }
        if entry.applied.as_ref() != Some(&settings) {
            player.apply(&settings, entry.applied.as_ref());
            entry.applied = Some(settings);
        }
    }
    Some(entry)
}

/// Imports the frame due now of every player `display` draws: whether it draws a video, and
/// whether a picture changed, including losing a device's last picture.
#[cfg(feature = "gpu")]
pub(crate) fn import_frames(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    display: &crate::DisplayList,
) -> (bool, bool) {
    let mut imported = false;
    let keys = keys(display);
    if keys.is_empty() {
        SCALE.store(display.scale.to_bits(), Ordering::Relaxed);
        let mut players = players();
        out_of_view(&mut players, display_scope(display), &keys, Instant::now());
        if players.values().any(|entry| entry.box_wait) {
            start_waiting(&mut players, display, &HashMap::new());
        }
        return (false, false);
    }
    // Hosts with independent devices can change domains without a registry reset.
    // Keep stale pictures until the video locks are released.
    let mut discarded = Vec::new();
    for (key, still) in stills().iter_mut() {
        if keys.contains(&key.as_str()) {
            discarded.extend(Frame::take_if(&mut still.frame, |owner| owner != device));
        }
    }
    let mut players = players();
    // Desktop draws come here without passing `has_new`.
    start_waiting(&mut players, display, &views(display));
    out_of_view(&mut players, display_scope(display), &keys, Instant::now());
    for key in &keys {
        let Some(entry) = touch(&mut players, key) else {
            continue;
        };
        discarded.extend(Frame::take_if(&mut entry.frame, |owner| owner != device));
        let frames = entry.frames;
        advance_switch(key, entry, device, queue);
        if entry.frames != frames {
            imported = true;
            continue;
        }
        let State::Ready(player) = &mut entry.state else {
            continue;
        };
        let started = Instant::now();
        match player.next_frame(device, queue) {
            Ok(Some((texture, size))) => {
                if entry.frame.as_ref().is_none_or(|frame| frame.size != size) {
                    EPOCH.fetch_add(1, Ordering::Relaxed);
                }
                if entry.frame.is_none() {
                    entry.first_frame_ms = Some(entry.requested.elapsed().as_millis() as u64);
                    let now = Instant::now();
                    let new_at = entry.new_at.unwrap_or(now);
                    let loaded = entry.loaded_at.unwrap_or(new_at);
                    entry.phases[3] = entry
                        .ready_at
                        .map(|at| ms(loaded.saturating_duration_since(at)));
                    entry.phases[4] = Some(ms(new_at.saturating_duration_since(loaded)));
                    entry.phases[5] = Some(ms(now.saturating_duration_since(new_at)));
                    entry.unshown = Some(Instant::now());
                }
                if entry.frame.is_none() {
                    stills().retain(|(k, _)| k != *key);
                    reset_backoff(key);
                }
                entry.frame = Some(Frame::imported(device, &texture, size));
                let us = crate::renderer::micros(started);
                entry.imported = Some(Instant::now());
                entry.frames += 1;
                entry.frame_errors = 0;
                imported = true;
                entry.import_us = [entry.import_us[0] + us, entry.import_us[1].max(us)];
            }
            Ok(None) => {}
            Err(error) => {
                if let Some(failed) = frame_failed(&mut entry.frame_errors, key, &error) {
                    set_state(entry, State::Failed(failed));
                }
            }
        }
    }
    for (key, entry) in players.iter_mut() {
        sync_audible(key, entry);
    }
    drop(players);
    (true, imported || !discarded.is_empty())
}

/// Counts a failed frame of player `key`, logging the first of a run: the player's error once
/// `FRAME_FAILURES` fail in a row.
#[cfg(any(test, feature = "gpu"))]
fn frame_failed(errors: &mut u8, key: &str, error: &str) -> Option<VideoError> {
    *errors = errors.saturating_add(1);
    if *errors == 1 {
        log::warn!(target: "lingxia_view", "video {key}: {error}");
    }
    if *errors < FRAME_FAILURES {
        return None;
    }
    *errors = 0;
    let message = if error.contains("VIDEO_") {
        error.to_owned()
    } else {
        format!("VIDEO_DECODE: {error}")
    };
    log::warn!(target: "lingxia_view", "video {key}: {FRAME_FAILURES} frames failed in a row; the player stops: {message}");
    Some(VideoError::from_message(&message))
}

/// Binds each player's newest frame under its texture id.
#[cfg(feature = "gpu")]
pub(crate) fn bind(
    display: &crate::DisplayList,
    device: &wgpu::Device,
    bindings: &mut vello_gpu::TextureBindings,
) {
    for key in keys(display) {
        if let Some(view) = frame_view(key, device) {
            bindings.insert(texture_id(key), view);
        }
    }
}

/// `display` reached the screen: first frames imported before it are now shown.
#[cfg(feature = "gpu")]
pub(crate) fn presented(display: &crate::DisplayList) {
    let now = Instant::now();
    let mut players = players();
    for key in keys(display) {
        let Some(entry) = players.get_mut(key) else {
            continue;
        };
        let shown = *entry.shown_at.get_or_insert(now);
        if let Some(imported) = entry.unshown.take() {
            entry.first_present_us = Some(crate::renderer::micros(imported));
            entry.after_shown_ms = Some(ms(now.saturating_duration_since(shown)));
        }
    }
}

#[cfg(feature = "gpu")]
pub(crate) fn note_rebind(drawn: Option<[u64; 6]>) {
    let mut rebinds = REBINDS.lock().unwrap_or_else(|p| p.into_inner());
    match drawn {
        Some(times) => {
            rebinds[0] += 1;
            for (index, us) in times.into_iter().enumerate() {
                rebinds[2 + index * 2] += us;
                rebinds[3 + index * 2] = rebinds[3 + index * 2].max(us);
            }
        }
        None => rebinds[1] += 1,
    }
}

#[cfg(feature = "gpu")]
static PLANS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "gpu")]
static PLAN_US: Mutex<[u64; 2]> = Mutex::new([0; 2]);
#[cfg(feature = "gpu")]
static QUADS: AtomicU64 = AtomicU64::new(0);

/// A kept frame's quad plan was built: its under and over layers rendered.
#[cfg(feature = "gpu")]
pub(crate) fn note_plan(us: u64) {
    PLANS.fetch_add(1, Ordering::Relaxed);
    let mut plan = PLAN_US.lock().unwrap_or_else(|p| p.into_inner());
    *plan = [plan[0] + us, plan[1].max(us)];
}

/// A redraw drew its videos as quads.
#[cfg(feature = "gpu")]
pub(crate) fn note_quads() {
    QUADS.fetch_add(1, Ordering::Relaxed);
}

/// Every eighth redraw is timed on the GPU.
#[cfg(feature = "gpu")]
pub(crate) fn sample_due() -> bool {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    COUNT.fetch_add(1, Ordering::Relaxed).is_multiple_of(8)
}

/// Takes a layer player's picture size, once a frame is on its layer, as the frame it shows.
fn note_layer_frame(key: &str, entry: &mut Entry) {
    let State::Ready(player) = &entry.state else {
        return;
    };
    if player.layer().is_none() {
        return;
    }
    let Some(size) = player.layer_picture() else {
        return;
    };
    if entry.frame.is_none() {
        entry.first_frame_ms = Some(entry.requested.elapsed().as_millis() as u64);
        entry.frames += 1;
        stills().retain(|(k, _)| k != key);
        reset_backoff(key);
    }
    entry.frame = Some(Frame::on_layer(size));
}

/// Whether `key` plays a `<webview>`'s captures rather than a video.
pub(crate) fn is_web_player(key: &str) -> bool {
    plays_webview(key)
}

/// Whether `key` is a `<webview>` whose box is empty: its last capture is of a document that left,
/// or of the engine's own error page.
#[cfg(feature = "gpu")]
pub(crate) fn is_empty_web_box(key: &str) -> bool {
    plays_webview(key) && !crate::scene::webview::is_ready_key(key)
}

fn plays_webview(key: &str) -> bool {
    matches!(sources().get(key), Some(Ok(Media::WebView(_))))
}

/// Player `key` shows on a platform layer under the page.
pub(crate) fn on_layer(key: &str) -> bool {
    players().get(key).is_some_and(is_layer)
}

/// The frames player `key` has bound: a texture's pixels change with no image of their own.
pub(crate) fn frames(key: &str) -> u64 {
    players().get(key).map_or(0, |entry| entry.frames)
}

/// The picture size of layer player `key` once its layer shows a frame: the frame clears its box
/// down to the layer.
pub(crate) fn layer_size(key: &str) -> Option<[u16; 2]> {
    let players = players();
    let entry = players.get(key).filter(|entry| is_layer(entry))?;
    entry.frame.as_ref().map(|frame| frame.size)
}

/// A `<video>` box a CPU frame draws, for placing a layer player under it.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerBox {
    key: String,
    bounds: [f32; 4],
    fit: Fit,
    position: [f32; 2],
    /// Logical to device pixels at the box.
    transform: kurbo::Affine,
    /// Drawn transparent: the player keeps going but shows nowhere.
    unseen: bool,
}

/// Where a layer player shows: its layer, and its picture's rect `[x, y, width, height]` in
/// device pixels, the bounding box of the picture under its transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerPlacement {
    pub layer: u64,
    pub rect: [f32; 4],
}

/// The video boxes `display` draws, marking their players drawn as a GPU frame does: those not
/// open yet open, and each keeps its props and box.
pub fn layer_boxes(display: &crate::DisplayList) -> Vec<LayerBox> {
    let device = kurbo::Affine::scale(f64::from(display.scale));
    let mut logical = kurbo::Affine::IDENTITY;
    let mut boxes = Vec::new();
    for paint in &display.commands {
        match paint {
            Paint::Transform(matrix) => logical = *matrix,
            Paint::PopMask(mask) => logical = mask.transform,
            Paint::Video {
                player,
                bounds,
                fit,
                position,
                ..
            } => boxes.push(LayerBox {
                key: player.clone(),
                bounds: *bounds,
                fit: *fit,
                position: *position,
                transform: device * logical,
                unseen: false,
            }),
            _ => {}
        }
    }
    for paint in &display.unseen_media {
        if let Paint::Video { player, .. } = paint {
            boxes.push(LayerBox {
                key: player.clone(),
                bounds: [0.0; 4],
                fit: Fit::Contain,
                position: [0.5; 2],
                transform: kurbo::Affine::IDENTITY,
                unseen: true,
            });
        }
    }
    mark_drawn(display);
    boxes
}

/// Marks the players of `display` drawn, opening those not open yet and keeping their boxes.
fn mark_drawn(display: &crate::DisplayList) {
    let keys = keys(display);
    let mut players = players();
    out_of_view(&mut players, display_scope(display), &keys, Instant::now());
    if keys.is_empty() {
        SCALE.store(display.scale.to_bits(), Ordering::Relaxed);
        if players.values().any(|entry| entry.box_wait) {
            start_waiting(&mut players, display, &HashMap::new());
        }
        return;
    }
    let views = views(display);
    start_waiting(&mut players, display, &views);
    for key in keys {
        if touch(&mut players, key).is_none() {
            continue;
        }
        let Some(entry) = players.get_mut(key) else {
            continue;
        };
        if let Some(&(px, fit)) = views.get(key) {
            let now = Instant::now();
            let larger = entry.view.is_none_or(|(held, _, at)| {
                px[0] * px[1] >= held[0] * held[1] || now.duration_since(at) > VIEW_SETTLE
            });
            if larger {
                entry.view = Some((px, fit, now));
            }
            choose_auto(key, entry, px[1]);
        }
        if let (State::Ready(player), Some((px, fit, _))) = (&mut entry.state, entry.view) {
            player.set_view(px, fit);
        }
    }
    for (key, entry) in players.iter_mut() {
        sync_audible(key, entry);
    }
}

/// Keeps the players of `boxes` drawn and places those on layers: a player drawn in two boxes
/// shows in the larger. `boxes` are of the frame on screen, so one that a newer frame, still
/// being drawn, left out stays out of view.
pub fn place_layers(boxes: &[LayerBox]) -> Vec<LayerPlacement> {
    let mut players = players();
    let mut placed: Vec<LayerPlacement> = Vec::new();
    for shown in boxes {
        let Some(entry) = keep(&mut players, &shown.key, false) else {
            continue;
        };
        note_layer_frame(&shown.key, entry);
        let State::Ready(player) = &entry.state else {
            continue;
        };
        if shown.unseen {
            continue;
        }
        let Some(layer) = player.layer() else {
            continue;
        };
        let picture = entry
            .frame
            .as_ref()
            .and_then(|frame| {
                crate::scene::image::placement(frame.size, shown.bounds, shown.fit, shown.position)
                    .ok()
            })
            .unwrap_or(shown.bounds);
        let [x, y, w, h] = picture.map(f64::from);
        let rect = shown
            .transform
            .transform_rect_bbox(kurbo::Rect::new(x, y, x + w, y + h));
        let rect = [rect.x0, rect.y0, rect.width(), rect.height()].map(|v| v as f32);
        if !rect.iter().all(|v| v.is_finite()) {
            continue;
        }
        match placed.iter_mut().find(|p| p.layer == layer) {
            Some(held) if held.rect[2] * held.rect[3] >= rect[2] * rect[3] => {}
            Some(held) => held.rect = rect,
            None => placed.push(LayerPlacement { layer, rect }),
        }
    }
    for (key, entry) in players.iter_mut() {
        sync_audible(key, entry);
    }
    placed
}

/// Per-player first-frame and import costs, and the cost of redraws for new frames.
pub fn stats() -> serde_json::Value {
    let players: Vec<_> = players()
        .iter()
        .map(|(key, entry)| {
            serde_json::json!({
                "player": key,
                "state": match entry.state {
                    State::Opening => "opening",
                    State::Ready(_) => "ready",
                    State::Failed(_) => "failed",
                },
                "firstFrameMs": entry.first_frame_ms,
                "firstPresentUs": entry.first_present_us,
                "firstFramePhasesMs": entry.phases,
                "firstFrameAfterShownMs": entry.after_shown_ms,
                "frames": entry.frames,
                "importUsAvg": entry.import_us[0].checked_div(entry.frames),
                "importUsMax": entry.import_us[1],
                "size": entry.frame.as_ref().map(|frame| frame.size),
                "layer": match &entry.state {
                    State::Ready(player) => player.layer(),
                    _ => None,
                },
            })
        })
        .collect();
    #[cfg(not(feature = "gpu"))]
    return serde_json::json!({
        "players": players,
        "qualitySwitches": SWITCHES.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        "opens": {
            "started": OPENS[0].load(Ordering::Relaxed),
            "folded": OPENS[1].load(Ordering::Relaxed),
            "backedOff": OPENS[2].load(Ordering::Relaxed),
            "inFlight": flights().open.len(),
        },
    });
    #[cfg(feature = "gpu")]
    let r = *REBINDS.lock().unwrap_or_else(|p| p.into_inner());
    #[cfg(feature = "gpu")]
    let avg = |index: usize| r[2 + index * 2].checked_div(r[0]);
    #[cfg(feature = "gpu")]
    let max = |index: usize| r[3 + index * 2];
    #[cfg(feature = "gpu")]
    serde_json::json!({
        "players": players,
        "rebinds": r[0],
        "rebindsSkipped": r[1],
        "quadRedraws": QUADS.load(Ordering::Relaxed),
        "quadPlans": PLANS.load(Ordering::Relaxed),
        "quadPlanUs": {
            "avg": PLAN_US.lock().unwrap_or_else(|p| p.into_inner())[0]
                .checked_div(PLANS.load(Ordering::Relaxed)),
            "max": PLAN_US.lock().unwrap_or_else(|p| p.into_inner())[1],
        },
        "rebindUs": {
            "renderAvg": avg(0), "renderMax": max(0),
            "presentAvg": avg(1), "presentMax": max(1),
            "sceneAvg": avg(2), "imagesAvg": avg(3), "encodeAvg": avg(4), "submitAvg": avg(5),
        },
        "gpuUs": crate::renderer::gpu::timing::stats(),
        "qualitySwitches": SWITCHES.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        "opens": {
            "started": OPENS[0].load(Ordering::Relaxed),
            "folded": OPENS[1].load(Ordering::Relaxed),
            "backedOff": OPENS[2].load(Ordering::Relaxed),
            "inFlight": flights().open.len(),
        },
    })
}

/// An HLS master playlist cut to the renditions `height` pixels tall, every URI made absolute
/// against `base`: a player handed it can only play that rendition. `None` when none is that tall.
#[cfg(any(test, all(feature = "gpu", target_vendor = "apple")))]
fn pin_master(master: &str, base: &str, height: u32) -> Option<String> {
    let tall = |line: &str| {
        attribute(line, "RESOLUTION")
            .and_then(|size| size.split_once('x'))
            .and_then(|(_, h)| h.parse::<u32>().ok())
            == Some(height)
    };
    let mut out = String::new();
    let mut kept = 0;
    let mut lines = master.lines();
    while let Some(line) = lines.next() {
        let line = line.trim_end();
        if line.starts_with("#EXT-X-STREAM-INF:") {
            let uri = lines
                .by_ref()
                .map(str::trim)
                .find(|l| !l.is_empty() && !l.starts_with('#'));
            if let Some(uri) = uri
                && tall(line)
            {
                out.push_str(line);
                out.push('\n');
                out.push_str(&absolute(base, uri));
                out.push('\n');
                kept += 1;
            }
        } else if line.starts_with("#EXT-X-I-FRAME-STREAM-INF:") {
            if tall(line) {
                out.push_str(&absolute_uri_attribute(line, base));
                out.push('\n');
            }
        } else if line.starts_with('#') {
            out.push_str(&absolute_uri_attribute(line, base));
            out.push('\n');
        } else if !line.is_empty() {
            out.push_str(&absolute(base, line));
            out.push('\n');
        }
    }
    (kept > 0).then_some(out)
}

/// The value of attribute `name` in a playlist tag line, unquoted.
#[cfg(any(test, all(feature = "gpu", target_vendor = "apple")))]
fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let (_, list) = line.split_once(':')?;
    let mut rest = list;
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let end = quoted.find('"')?;
                (&quoted[..end], quoted[end + 1..].trim_start_matches(','))
            }
            None => match after.split_once(',') {
                Some((value, next)) => (value, next),
                None => (after, ""),
            },
        };
        if key.trim() == name {
            return Some(value);
        }
        rest = next;
    }
    None
}

#[cfg(any(test, all(feature = "gpu", target_vendor = "apple")))]
fn absolute_uri_attribute(line: &str, base: &str) -> String {
    match line.find("URI=\"") {
        Some(at) => {
            let start = at + 5;
            let end = line[start..].find('"').map_or(line.len(), |e| start + e);
            format!(
                "{}{}{}",
                &line[..start],
                absolute(base, &line[start..end]),
                &line[end..]
            )
        }
        None => line.to_owned(),
    }
}

#[cfg(any(test, all(feature = "gpu", target_vendor = "apple")))]
fn absolute(base: &str, uri: &str) -> String {
    if uri.contains("://") {
        return uri.to_owned();
    }
    let base = base.split(['?', '#']).next().unwrap_or(base);
    if uri.starts_with('/') {
        let origin = base
            .find("://")
            .and_then(|at| {
                base[at + 3..]
                    .find('/')
                    .map(|slash| &base[..at + 3 + slash])
            })
            .unwrap_or(base);
        return format!("{origin}{uri}");
    }
    let dir = base.rfind('/').map_or(base, |slash| &base[..=slash]);
    format!("{dir}{uri}")
}

#[cfg(test)]
mod pin_master_tests {
    use super::pin_master;

    const MASTER: &str = "#EXTM3U\n\
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Alt\",URI=\"alt/prog.m3u8\"\n\
#EXT-X-STREAM-INF:BANDWIDTH=263851,CODECS=\"mp4a.40.2, avc1.4d400d\",RESOLUTION=416x234,AUDIO=\"a\"\n\
gear1/prog_index.m3u8\n\
#EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=28451,RESOLUTION=416x234,URI=\"gear1/iframe.m3u8\"\n\
#EXT-X-STREAM-INF:BANDWIDTH=1924009,CODECS=\"mp4a.40.2, avc1.4d401f\",RESOLUTION=1920x1080,AUDIO=\"a\"\n\
gear5/prog_index.m3u8\n\
#EXT-X-STREAM-INF:BANDWIDTH=41457,CODECS=\"mp4a.40.2\",AUDIO=\"a\"\n\
gear0/prog_index.m3u8\n";

    #[test]
    fn keeps_only_the_pinned_height_with_absolute_uris() {
        let cut = pin_master(MASTER, "https://h.test/x/master.m3u8?t=1", 1080).unwrap();
        assert!(cut.contains("RESOLUTION=1920x1080"));
        assert!(cut.contains("\nhttps://h.test/x/gear5/prog_index.m3u8\n"));
        assert!(!cut.contains("gear1") && !cut.contains("gear0"));
        assert!(cut.contains("URI=\"https://h.test/x/alt/prog.m3u8\""));
        assert!(cut.starts_with("#EXTM3U\n"));
    }

    #[test]
    fn a_height_no_rendition_has_gives_none() {
        assert!(pin_master(MASTER, "https://h.test/master.m3u8", 720).is_none());
    }

    #[test]
    fn root_relative_uris_keep_the_origin() {
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,RESOLUTION=640x360\n/v/360.m3u8\n";
        let cut = pin_master(master, "https://h.test/a/b/master.m3u8", 360).unwrap();
        assert!(cut.contains("\nhttps://h.test/v/360.m3u8\n"));
    }
}

#[cfg(all(feature = "gpu", target_vendor = "apple"))]
mod platform {
    //! AVPlayer → AVPlayerItemVideoOutput (BGRA, Metal-compatible) → CVMetalTextureCache.
    use crate::scene::video::{Settings, Status, VideoError, VideoOp};
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, ProtocolObject};
    use objc2_metal::{MTLTexture, MTLTextureType};
    use std::ffi::{c_char, c_void};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CMTime {
        value: i64,
        timescale: i32,
        flags: u32,
        epoch: i64,
    }

    type Id = *mut c_void;

    /// After a seek off its end the clock reads the end until the seek lands; one that has not
    /// in this long failed.
    const LEAVES_END: Duration = Duration::from_secs(10);

    /// Seconds before its last at which a clip counts as at its end.
    const AT_END: f64 = 0.01;

    // AVPlayerItemStatus.
    const ITEM_READY: isize = 1;
    const ITEM_FAILED: isize = 2;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_msgSend();
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_stret();
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_getClass(name: *const c_char) -> Id;
        fn objc_retain(object: Id) -> Id;
        fn objc_release(object: Id);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: *const c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFNumberCreate(alloc: *const c_void, kind: isize, value: *const c_void)
        -> *const c_void;
        fn CFDictionaryCreate(
            alloc: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            count: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFRelease(object: *const c_void);
        fn CFRetain(object: *const c_void) -> *const c_void;
    }

    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        static kCVPixelBufferPixelFormatTypeKey: *const c_void;
        static kCVPixelBufferMetalCompatibilityKey: *const c_void;
        fn CVMetalTextureCacheCreate(
            alloc: *const c_void,
            attributes: *const c_void,
            device: Id,
            texture_attributes: *const c_void,
            cache: *mut *mut c_void,
        ) -> i32;
        fn CVMetalTextureCacheCreateTextureFromImage(
            alloc: *const c_void,
            cache: *mut c_void,
            image: *mut c_void,
            attributes: *const c_void,
            format: usize,
            width: usize,
            height: usize,
            plane: usize,
            texture: *mut *mut c_void,
        ) -> i32;
        fn CVMetalTextureGetTexture(texture: *mut c_void) -> Id;
        fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
        fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
        fn CVBufferRelease(buffer: *mut c_void);
        fn CVBufferRetain(buffer: *mut c_void) -> *mut c_void;
    }

    #[link(name = "CoreMedia", kind = "framework")]
    unsafe extern "C" {
        static kCMTimeZero: CMTime;
        fn CMTimeGetSeconds(time: CMTime) -> f64;
        fn CMTimeMakeWithSeconds(seconds: f64, timescale: i32) -> CMTime;
        fn CMSampleBufferGetImageBuffer(sample: *mut c_void) -> *mut c_void;
    }

    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {
        static AVMediaTypeVideo: Id;
    }

    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" {
        fn CACurrentMediaTime() -> f64;
    }

    unsafe extern "C" {
        fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *mut c_void;
    }

    /// The scheme a forced rendition's cut playlist is served under.
    const PINNED_URL: &std::ffi::CStr = c"lingxia-pinned://stream/master.m3u8";

    objc2::define_class!(
        #[unsafe(super(objc2::runtime::NSObject))]
        #[name = "LingXiaViewPinnedPlaylist"]
        #[ivars = Vec<u8>]
        struct PinnedPlaylist;

        impl PinnedPlaylist {
            #[unsafe(method(resourceLoader:shouldWaitForLoadingOfRequestedResource:))]
            fn should_wait(
                &self,
                _loader: *mut objc2::runtime::AnyObject,
                request: *mut objc2::runtime::AnyObject,
            ) -> objc2::runtime::Bool {
                use objc2::DefinedClass;
                unsafe { serve(request.cast(), self.ivars()) };
                objc2::runtime::Bool::YES
            }
        }
    );

    impl PinnedPlaylist {
        fn new(body: Vec<u8>) -> Retained<Self> {
            use objc2::AllocAnyThread;
            let this = Self::alloc().set_ivars(body);
            unsafe { objc2::msg_send![super(this), init] }
        }
    }

    /// Answers a loading request with the whole playlist.
    unsafe fn serve(request: Id, body: &[u8]) {
        unsafe {
            let info = send0(request, c"contentInformationRequest");
            if !info.is_null() {
                send1(info, c"setContentType:", ns_string(c"public.m3u-playlist"));
                let set_long: unsafe extern "C" fn(Id, *const c_void, i64) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                set_long(info, sel(c"setContentLength:"), body.len() as i64);
                set_bool(info, c"setByteRangeAccessSupported:", false);
            }
            let data_request = send0(request, c"dataRequest");
            if !data_request.is_null() {
                let bytes: unsafe extern "C" fn(Id, *const c_void, *const c_void, usize) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let data = bytes(
                    objc_getClass(c"NSData".as_ptr()),
                    sel(c"dataWithBytes:length:"),
                    body.as_ptr().cast(),
                    body.len(),
                );
                send1(data_request, c"respondWithData:", data);
            }
            send0(request, c"finishLoading");
        }
    }

    unsafe fn ns_string(text: &std::ffi::CStr) -> Id {
        unsafe {
            let f: unsafe extern "C" fn(Id, *const c_void, *const c_char) -> Id =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            f(
                objc_getClass(c"NSString".as_ptr()),
                sel(c"stringWithUTF8String:"),
                text.as_ptr(),
            )
        }
    }

    unsafe fn utf8(object: Id) -> Option<String> {
        if object.is_null() {
            return None;
        }
        unsafe {
            let f: unsafe extern "C" fn(Id, *const c_void) -> *const c_char =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let raw = f(object, sel(c"UTF8String"));
            (!raw.is_null()).then(|| std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned())
        }
    }

    /// The BGRA, Metal-compatible pixel buffer attributes frames are read in; the caller releases.
    unsafe fn pixel_attributes() -> *const c_void {
        unsafe {
            let format = CFNumberCreate(std::ptr::null(), 3, (&BGRA as *const i32).cast());
            let keys = [
                kCVPixelBufferPixelFormatTypeKey,
                kCVPixelBufferMetalCompatibilityKey,
            ];
            let values = [format, kCFBooleanTrue];
            let attributes = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                2,
                (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
                (&raw const kCFTypeDictionaryValueCallBacks).cast(),
            );
            CFRelease(format);
            attributes
        }
    }

    const BGRA: i32 = 0x4247_5241;
    const MTL_PIXEL_FORMAT_BGRA8_UNORM: usize = 80;

    fn sel(name: &std::ffi::CStr) -> *const c_void {
        unsafe { sel_registerName(name.as_ptr()) }
    }

    unsafe fn send0(object: Id, name: &std::ffi::CStr) -> Id {
        let f: unsafe extern "C" fn(Id, *const c_void) -> Id =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(object, sel(name)) }
    }

    // Objective-C `BOOL` is a signed char on x86_64: read and written as `Bool`, never `bool`.
    unsafe fn set_bool(object: Id, name: &std::ffi::CStr, value: bool) {
        let f: unsafe extern "C" fn(Id, *const c_void, Bool) =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(object, sel(name), Bool::new(value)) }
    }

    unsafe fn set_float(object: Id, name: &std::ffi::CStr, value: f32) {
        let f: unsafe extern "C" fn(Id, *const c_void, f32) =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(object, sel(name), value) }
    }

    unsafe fn get_int(object: Id, name: &std::ffi::CStr) -> isize {
        let f: unsafe extern "C" fn(Id, *const c_void) -> isize =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(object, sel(name)) }
    }

    unsafe fn get_bool(object: Id, name: &std::ffi::CStr) -> bool {
        let f: unsafe extern "C" fn(Id, *const c_void) -> Bool =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(object, sel(name)).as_bool() }
    }

    unsafe fn get_float(object: Id, name: &std::ffi::CStr) -> f32 {
        let f: unsafe extern "C" fn(Id, *const c_void) -> f32 =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(object, sel(name)) }
    }

    unsafe fn send1(object: Id, name: &std::ffi::CStr, arg: Id) -> Id {
        let f: unsafe extern "C" fn(Id, *const c_void, Id) -> Id =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe { f(object, sel(name), arg) }
    }

    /// A message returning a CMTime: x86-64 returns 24-byte structs through `_stret`.
    unsafe fn send_time(object: Id, name: &std::ffi::CStr, host: Option<f64>) -> CMTime {
        #[cfg(target_arch = "x86_64")]
        let send = objc_msgSend_stret as unsafe extern "C" fn();
        #[cfg(not(target_arch = "x86_64"))]
        let send = objc_msgSend as unsafe extern "C" fn();
        unsafe {
            match host {
                Some(host) => {
                    let f: unsafe extern "C" fn(Id, *const c_void, f64) -> CMTime =
                        std::mem::transmute(send);
                    f(object, sel(name), host)
                }
                None => {
                    let f: unsafe extern "C" fn(Id, *const c_void) -> CMTime =
                        std::mem::transmute(send);
                    f(object, sel(name))
                }
            }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    /// An HLS variant, named by its height.
    struct Rendition {
        label: String,
        size: [f64; 2],
        peak: f64,
    }

    pub(super) struct Player {
        player: Id,
        item: Id,
        output: Id,
        cache: *mut c_void,
        /// The Metal device `cache` makes textures for.
        cache_device: *const c_void,
        renditions: Vec<Rendition>,
        /// An HLS stream's URL and master playlist, read at open.
        master: Option<(String, String)>,
        /// Serves the cut playlist of a forced rendition; the resource loader holds it weakly.
        loader: Option<Retained<PinnedPlaylist>>,
        /// The page pinned a rendition; otherwise auto stays within `view`.
        pinned: bool,
        view: Option<([f32; 2], super::Fit)>,
        looped: std::cell::Cell<bool>,
        ended: std::cell::Cell<bool>,
        seek: Seek,
        /// When a seek took a finished clip off its end, until the clock reads elsewhere.
        left_end: std::cell::Cell<Option<Instant>>,
        rate: f32,
        /// The file's first frame, decoded while the player readies; shown until the player's own.
        first: std::cell::Cell<*mut c_void>,
    }

    /// The seek asked last. AVPlayer answers each with its own handler, an overtaken one too.
    #[derive(Default)]
    struct Seek {
        asked: std::cell::Cell<u64>,
        landed: std::sync::Arc<AtomicU64>,
        target: std::cell::Cell<f64>,
        /// Asked before the item was ready, when AVPlayer takes no handler.
        early: std::cell::Cell<bool>,
    }

    impl Seek {
        fn pending(&self) -> bool {
            self.landed.load(Ordering::Acquire) < self.asked.get()
        }

        fn end(&self) {
            self.landed.store(self.asked.get(), Ordering::Release);
        }
    }

    // AVPlayer and the video output are thread-safe for these calls; the registry serializes them.
    unsafe impl Send for Player {}

    struct Held(*mut c_void);
    unsafe impl Send for Held {}
    unsafe impl Sync for Held {}

    pub(super) fn open(url: &str) -> Result<Box<dyn super::Player>, String> {
        Ok(Box::new(pooled(|| Player::open(url))?))
    }

    /// The opener and closer threads have no run loop to drain autoreleased objects: without a
    /// pool every asset, item and player opened there lives, decoder and all, until the process ends.
    fn pooled<T>(job: impl FnOnce() -> T) -> T {
        objc2::rc::autoreleasepool(|_| job())
    }

    impl super::Player for Player {
        fn has_new(&self) -> bool {
            !self.first.get().is_null() || unsafe { self.due().is_some() }
        }

        fn discard_first(&mut self) {
            let first = self.first.replace(std::ptr::null_mut());
            if !first.is_null() {
                unsafe { CVBufferRelease(first) };
            }
        }

        fn next_frame(
            &mut self,
            device: &wgpu::Device,
            _queue: &wgpu::Queue,
        ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
            self.frame(device)
        }

        fn apply(&mut self, settings: &Settings, previous: Option<&Settings>) {
            pooled(|| self.apply_now(settings, previous))
        }

        fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
            pooled(|| self.command_now(op))
        }

        fn qualities(&self) -> Vec<String> {
            self.renditions.iter().map(|r| r.label.clone()).collect()
        }

        fn set_quality(&mut self, label: Option<&str>) -> Result<(), VideoError> {
            pooled(|| self.set_quality_now(label))
        }

        fn set_view(&mut self, px: [f32; 2], fit: super::Fit) {
            if self.view == Some((px, fit)) {
                return;
            }
            self.view = Some((px, fit));
            if !self.pinned {
                pooled(|| self.cap());
            }
        }

        fn status(&self) -> Status {
            pooled(|| self.status_now())
        }

        fn quality_in_place(&self, label: Option<&str>) -> bool {
            // Leaving a forced rendition replaces the item, which a second player hides.
            label.is_none() && self.loader.is_none()
        }
    }

    impl Player {
        fn apply_now(&mut self, settings: &Settings, previous: Option<&Settings>) {
            let changed = |field: fn(&Settings) -> f32| {
                previous.is_none_or(|previous| field(previous) != field(settings))
            };
            self.looped.set(settings.looped);
            unsafe {
                if changed(|s| f32::from(u8::from(s.muted))) {
                    set_bool(self.player, c"setMuted:", settings.muted);
                }
                if changed(|s| s.volume) {
                    set_float(self.player, c"setVolume:", settings.volume);
                }
                if changed(|s| s.rate) {
                    self.rate = settings.rate;
                    if !self.paused() {
                        set_float(self.player, c"setRate:", settings.rate);
                    }
                }
                if changed(|s| f32::from(u8::from(s.paused))) {
                    if settings.paused {
                        send0(self.player, c"pause");
                    } else {
                        self.play();
                    }
                }
            }
        }

        fn command_now(&mut self, op: &VideoOp) -> Result<(), VideoError> {
            unsafe {
                match *op {
                    VideoOp::Play => self.play(),
                    VideoOp::Pause => {
                        send0(self.player, c"pause");
                    }
                    VideoOp::Seek(seconds) => {
                        // By the clock: a seek back to the end can follow before the first lands.
                        let leaves = self.at_end() && seconds < self.length() - AT_END;
                        self.left_end.set(leaves.then(Instant::now));
                        self.ended.set(false);
                        self.seek_to(seconds);
                    }
                    VideoOp::SetMuted(muted) => set_bool(self.player, c"setMuted:", muted),
                    VideoOp::SetVolume(volume) => set_float(self.player, c"setVolume:", volume),
                    VideoOp::SetRate(rate) => {
                        self.rate = rate;
                        if !self.paused() {
                            set_float(self.player, c"setRate:", rate);
                        }
                    }
                    VideoOp::Retry | VideoOp::SetQuality(_) => {}
                }
            }
            Ok(())
        }

        fn set_quality_now(&mut self, label: Option<&str>) -> Result<(), VideoError> {
            let Some(label) = label else {
                if self.loader.is_some() {
                    self.replace_item(None);
                }
                self.pinned = false;
                self.cap();
                return Ok(());
            };
            let cut = self.master.as_ref().and_then(|(url, master)| {
                let height = label.strip_suffix('p')?.parse().ok()?;
                super::pin_master(master, url, height)
            });
            if let Some(cut) = cut {
                self.replace_item(Some(cut));
                self.pinned = true;
                return Ok(());
            }
            let rendition = self
                .renditions
                .iter()
                .find(|r| r.label == label)
                .ok_or_else(|| VideoError::new("VIDEO_SOURCE", format!("no rendition {label}")))?;
            let (size, peak) = (rendition.size, rendition.peak);
            self.pinned = true;
            self.prefer(size, peak);
            Ok(())
        }

        /// Seeks to the exact frame at `seconds`.
        fn seek_to(&self, seconds: f64) {
            let id = self.seek.asked.get() + 1;
            self.seek.asked.set(id);
            self.seek.target.set(seconds);
            unsafe {
                let time = CMTimeMakeWithSeconds(seconds, 600);
                let ready = get_int(self.item, c"status") == ITEM_READY;
                self.seek.early.set(!ready);
                if !ready {
                    let seek: unsafe extern "C" fn(Id, *const c_void, CMTime, CMTime, CMTime) =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    seek(
                        self.player,
                        sel(c"seekToTime:toleranceBefore:toleranceAfter:"),
                        time,
                        kCMTimeZero,
                        kCMTimeZero,
                    );
                    return;
                }
                let landed = self.seek.landed.clone();
                let done = RcBlock::new(move |_finished: Bool| {
                    landed.fetch_max(id, Ordering::AcqRel);
                });
                let seek: unsafe extern "C" fn(
                    Id,
                    *const c_void,
                    CMTime,
                    CMTime,
                    CMTime,
                    *mut c_void,
                ) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                seek(
                    self.player,
                    sel(c"seekToTime:toleranceBefore:toleranceAfter:completionHandler:"),
                    time,
                    kCMTimeZero,
                    kCMTimeZero,
                    RcBlock::as_ptr(&done).cast(),
                );
            }
        }

        fn seeking(&self) -> bool {
            if self.seek.pending() && self.seek.early.get() {
                match unsafe { get_int(self.item, c"status") } {
                    ITEM_READY => {
                        let at =
                            unsafe { CMTimeGetSeconds(send_time(self.item, c"currentTime", None)) };
                        if at >= self.seek.target.get() - 0.1 {
                            self.seek.end();
                        } else {
                            self.seek_to(self.seek.target.get());
                        }
                    }
                    ITEM_FAILED => self.seek.end(),
                    _ => {}
                }
            }
            self.seek.pending()
        }

        fn status_now(&self) -> Status {
            unsafe {
                // It may have reached its end since the last frame, or with none drawn.
                if !self.looped.get() {
                    self.end_there();
                }
                // Before the clock: a seek that lands in between is told with the next report.
                let seeking = self.seeking();
                let seconds = |time: CMTime| CMTimeGetSeconds(time);
                // An item starts indefinite even for a file. Read readiness before the time.
                let ready = get_int(self.item, c"status") == ITEM_READY;
                let time = send_time(self.item, c"duration", None);
                let duration = item_duration(ready, time);
                let control = get_int(self.player, c"timeControlStatus");
                Status {
                    current_time: seconds(send_time(self.item, c"currentTime", None)).max(0.0),
                    duration,
                    paused: control == 0,
                    buffering: control == 1,
                    ended: self.ended.get(),
                    seeking,
                    seekable: ready.then(|| {
                        duration != Some(f64::INFINITY)
                            || get_int(send0(self.item, c"seekableTimeRanges"), c"count") > 0
                    }),
                    playback_rate: self.rate,
                    volume: get_float(self.player, c"volume"),
                    muted: get_bool(self.player, c"isMuted"),
                    error: self.error(),
                    ..Status::default()
                }
            }
        }
    }

    fn item_duration(ready: bool, time: CMTime) -> Option<f64> {
        const VALID: u32 = 1;
        const INDEFINITE: u32 = 1 << 4;
        if time.flags & VALID == 0 {
            return None;
        }
        let seconds = unsafe { CMTimeGetSeconds(time) };
        if time.flags & INDEFINITE != 0 || seconds == f64::INFINITY {
            return ready.then_some(f64::INFINITY);
        }
        (seconds > 0.0).then_some(seconds)
    }

    #[test]
    fn only_a_ready_indefinite_item_is_live() {
        unsafe extern "C" {
            static kCMTimeIndefinite: CMTime;
            static kCMTimeInvalid: CMTime;
        }
        unsafe {
            assert_eq!(item_duration(false, kCMTimeIndefinite), None);
            assert_eq!(item_duration(true, kCMTimeInvalid), None);
            assert_eq!(item_duration(true, kCMTimeIndefinite), Some(f64::INFINITY));
            assert_eq!(
                item_duration(true, CMTimeMakeWithSeconds(2.5, 600)),
                Some(2.5)
            );
        }
    }

    /// The video variants of an HLS item's manifest, highest first, one per height. Reading
    /// them loads the manifest, so this runs on the opener thread.
    unsafe fn renditions(item: Id) -> Vec<Rendition> {
        unsafe {
            let asset = send0(item, c"asset");
            let selector = sel(c"variants");
            let responds: unsafe extern "C" fn(Id, *const c_void, *const c_void) -> Bool =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            if asset.is_null() || !responds(asset, sel(c"respondsToSelector:"), selector).as_bool()
            {
                return Vec::new();
            }
            let variants = send0(asset, c"variants");
            let count = get_int(variants, c"count").max(0) as usize;
            let at: unsafe extern "C" fn(Id, *const c_void, usize) -> Id =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let size_of: unsafe extern "C" fn(Id, *const c_void) -> CGSize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let double: unsafe extern "C" fn(Id, *const c_void) -> f64 =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let mut out: Vec<Rendition> = Vec::new();
            for index in 0..count {
                let variant = at(variants, sel(c"objectAtIndex:"), index);
                let video = send0(variant, c"videoAttributes");
                if video.is_null() {
                    continue;
                }
                let size = size_of(video, sel(c"presentationSize"));
                let peak = double(variant, sel(c"peakBitRate"));
                if size.height <= 0.0 {
                    continue;
                }
                let label = format!("{}p", size.height.round() as u32);
                match out.iter_mut().find(|r| r.label == label) {
                    Some(existing) => existing.peak = existing.peak.max(peak),
                    None => out.push(Rendition {
                        label,
                        size: [size.width, size.height],
                        peak,
                    }),
                }
            }
            out.sort_by(|a, b| b.size[1].total_cmp(&a.size[1]));
            out
        }
    }

    /// Decodes a file's first video frame with an asset reader, which takes a few ms where an
    /// AVPlayerItem takes hundreds to become ready. Null when the file gives none.
    unsafe fn first_frame(asset: Id, attributes: *const c_void) -> *mut c_void {
        unsafe {
            let tracks = send1(asset, c"tracksWithMediaType:", AVMediaTypeVideo);
            if tracks.is_null() || get_int(tracks, c"count") < 1 {
                log::debug!(target: "lingxia_view", "video first frame: no video track");
                return std::ptr::null_mut();
            }
            let at: unsafe extern "C" fn(Id, *const c_void, usize) -> Id =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let track = at(tracks, sel(c"objectAtIndex:"), 0);
            let two: unsafe extern "C" fn(Id, *const c_void, Id, Id) -> Id =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let reader = two(
                objc_getClass(c"AVAssetReader".as_ptr()),
                sel(c"assetReaderWithAsset:error:"),
                asset,
                std::ptr::null_mut(),
            );
            if reader.is_null() {
                return std::ptr::null_mut();
            }
            let output = two(
                objc_getClass(c"AVAssetReaderTrackOutput".as_ptr()),
                sel(c"assetReaderTrackOutputWithTrack:outputSettings:"),
                track,
                attributes as Id,
            );
            // `addOutput:` raises on nil or a refused output, and an exception must not
            // unwind into Rust.
            let can_add: unsafe extern "C" fn(Id, *const c_void, Id) -> Bool =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            if output.is_null() || !can_add(reader, sel(c"canAddOutput:"), output).as_bool() {
                return std::ptr::null_mut();
            }
            send1(reader, c"addOutput:", output);
            let mut image = std::ptr::null_mut();
            if get_bool(reader, c"startReading") {
                let sample = send0(output, c"copyNextSampleBuffer");
                if !sample.is_null() {
                    let buffer = CMSampleBufferGetImageBuffer(sample);
                    if !buffer.is_null() {
                        image = CVBufferRetain(buffer);
                    }
                    CFRelease(sample);
                }
            }
            send0(reader, c"cancelReading");
            image
        }
    }

    impl Player {
        fn open(url: &str) -> Result<Self, String> {
            let url = std::ffi::CString::new(url).map_err(|e| e.to_string())?;
            unsafe {
                let string = {
                    let f: unsafe extern "C" fn(Id, *const c_void, *const c_char) -> Id =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    f(
                        objc_getClass(c"NSString".as_ptr()),
                        sel(c"stringWithUTF8String:"),
                        url.as_ptr(),
                    )
                };
                let nsurl = send1(objc_getClass(c"NSURL".as_ptr()), c"URLWithString:", string);
                if nsurl.is_null() {
                    return Err("invalid URL".into());
                }
                let two: unsafe extern "C" fn(Id, *const c_void, Id, Id) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let asset = two(
                    objc_getClass(c"AVURLAsset".as_ptr()),
                    sel(c"URLAssetWithURL:options:"),
                    nsurl,
                    std::ptr::null_mut(),
                );
                if asset.is_null() {
                    return Err("invalid URL".into());
                }
                let item = objc_retain(send1(
                    objc_getClass(c"AVPlayerItem".as_ptr()),
                    c"playerItemWithAsset:",
                    asset,
                ));
                let attributes = pixel_attributes();
                let output = send1(
                    send0(objc_getClass(c"AVPlayerItemVideoOutput".as_ptr()), c"alloc"),
                    c"initWithPixelBufferAttributes:",
                    attributes as Id,
                );
                send1(item, c"addOutput:", output);
                let player = objc_retain(send1(
                    objc_getClass(c"AVPlayer".as_ptr()),
                    c"playerWithPlayerItem:",
                    item,
                ));
                // Decoded while the item readies, so the first frame does not wait for it.
                let first = if url.to_bytes().starts_with(b"file:") {
                    first_frame(asset, attributes)
                } else {
                    std::ptr::null_mut()
                };
                CFRelease(attributes);
                let set_int: unsafe extern "C" fn(Id, *const c_void, isize) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                set_int(player, sel(c"setActionAtItemEnd:"), 2);
                // A local file never stalls, so playback need not wait to buffer.
                if url.to_bytes().starts_with(b"file:") {
                    let set_bool: unsafe extern "C" fn(Id, *const c_void, bool) =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    set_bool(
                        player,
                        sel(c"setAutomaticallyWaitsToMinimizeStalling:"),
                        false,
                    );
                }
                // Paused on the first frame until the page's props say play.
                send0(player, c"pause");
                let stream = url
                    .to_bytes()
                    .split(|b| *b == b'?')
                    .next()
                    .is_some_and(|path| path.ends_with(b".m3u8"));
                let renditions = if stream { renditions(item) } else { Vec::new() };
                // A pin cuts this to one rendition: AVPlayer only takes a limit, never a choice.
                let master = if stream {
                    let read: unsafe extern "C" fn(Id, *const c_void, Id, usize, *mut Id) -> Id =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    let text = read(
                        objc_getClass(c"NSString".as_ptr()),
                        sel(c"stringWithContentsOfURL:encoding:error:"),
                        nsurl,
                        4,
                        std::ptr::null_mut(),
                    );
                    utf8(text).map(|text| (url.to_string_lossy().into_owned(), text))
                } else {
                    None
                };
                Ok(Self {
                    player,
                    item,
                    output,
                    cache: std::ptr::null_mut(),
                    cache_device: std::ptr::null(),
                    renditions,
                    master,
                    loader: None,
                    pinned: false,
                    view: None,
                    looped: std::cell::Cell::new(false),
                    ended: std::cell::Cell::new(false),
                    seek: Seek::default(),
                    left_end: std::cell::Cell::new(None),
                    rate: 1.0,
                    first: std::cell::Cell::new(first),
                })
            }
        }

        /// Plays the stream's cut playlist `cut`, or with `None` the whole stream again, from
        /// the same position: a new item with its own output replaces the playing one.
        fn replace_item(&mut self, cut: Option<String>) {
            let Some((url, _)) = &self.master else {
                return;
            };
            unsafe {
                let at = if self.seek.pending() {
                    self.seek.target.get()
                } else {
                    CMTimeGetSeconds(send_time(self.item, c"currentTime", None))
                };
                let address = match &cut {
                    Some(_) => ns_string(PINNED_URL),
                    None => match std::ffi::CString::new(url.as_str()) {
                        Ok(url) => ns_string(&url),
                        Err(_) => return,
                    },
                };
                let nsurl = send1(objc_getClass(c"NSURL".as_ptr()), c"URLWithString:", address);
                let two: unsafe extern "C" fn(Id, *const c_void, Id, Id) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let asset = two(
                    objc_getClass(c"AVURLAsset".as_ptr()),
                    sel(c"URLAssetWithURL:options:"),
                    nsurl,
                    std::ptr::null_mut(),
                );
                if asset.is_null() {
                    return;
                }
                let loader = cut.map(|cut| PinnedPlaylist::new(cut.into_bytes()));
                if let Some(loader) = &loader {
                    let set: unsafe extern "C" fn(Id, *const c_void, Id, *mut c_void) =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    set(
                        send0(asset, c"resourceLoader"),
                        sel(c"setDelegate:queue:"),
                        Retained::as_ptr(loader) as Id,
                        dispatch_get_global_queue(0, 0),
                    );
                }
                let item = objc_retain(send1(
                    objc_getClass(c"AVPlayerItem".as_ptr()),
                    c"playerItemWithAsset:",
                    asset,
                ));
                let attributes = pixel_attributes();
                let output = send1(
                    send0(objc_getClass(c"AVPlayerItemVideoOutput".as_ptr()), c"alloc"),
                    c"initWithPixelBufferAttributes:",
                    attributes as Id,
                );
                CFRelease(attributes);
                send1(item, c"addOutput:", output);
                send1(self.player, c"replaceCurrentItemWithPlayerItem:", item);
                objc_release(self.output);
                objc_release(self.item);
                self.item = item;
                self.output = output;
                self.loader = loader;
                self.seek_to(at.max(0.0));
            }
        }

        /// Auto within the picture's box: the item's largest resolution is the cap rendition's,
        /// zero (none) before layout or past every rendition. The bit rate stays the player's.
        fn cap(&mut self) {
            let sizes: Vec<[f32; 2]> = self
                .renditions
                .iter()
                .map(|r| [r.size[0] as f32, r.size[1] as f32])
                .collect();
            let cap = self
                .view
                .and_then(|(px, fit)| crate::scene::video::auto_cap(px, fit, &sizes));
            self.prefer(cap.map_or([0.0, 0.0], |i| self.renditions[i].size), 0.0);
        }

        /// The item's largest resolution and peak bit rate; zero lifts either limit.
        fn prefer(&mut self, size: [f64; 2], peak: f64) {
            unsafe {
                let set_size: unsafe extern "C" fn(Id, *const c_void, CGSize) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                set_size(
                    self.item,
                    sel(c"setPreferredMaximumResolution:"),
                    CGSize {
                        width: size[0],
                        height: size[1],
                    },
                );
                let set_double: unsafe extern "C" fn(Id, *const c_void, f64) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                set_double(self.item, sel(c"setPreferredPeakBitRate:"), peak);
            }
        }

        /// The frame due at this refresh as a wgpu texture, when a new one is ready.
        fn frame(
            &mut self,
            device: &wgpu::Device,
        ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
            unsafe {
                let copy: unsafe extern "C" fn(Id, *const c_void, CMTime, *mut CMTime) -> Id =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let buffer = match self.due() {
                    Some(time) => copy(
                        self.output,
                        sel(c"copyPixelBufferForItemTime:itemTimeForDisplay:"),
                        time,
                        std::ptr::null_mut(),
                    ),
                    None => std::ptr::null_mut(),
                };
                // The decoded first frame stands in until the player gives a frame of its own.
                let first = self.first.replace(std::ptr::null_mut());
                let buffer = match (buffer.is_null(), first.is_null()) {
                    (true, true) => return Ok(None),
                    (true, false) => first,
                    (false, stale) => {
                        if !stale {
                            CVBufferRelease(first);
                        }
                        buffer
                    }
                };
                let result = self.import(device, buffer);
                CVBufferRelease(buffer);
                result.map(Some)
            }
        }

        /// The item time of the refresh now, when it has a new frame.
        unsafe fn due(&self) -> Option<CMTime> {
            unsafe {
                self.restart_at_end();
                let time = send_time(
                    self.output,
                    c"itemTimeForHostTime:",
                    Some(CACurrentMediaTime()),
                );
                let has_new: unsafe extern "C" fn(Id, *const c_void, CMTime) -> Bool =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                has_new(self.output, sel(c"hasNewPixelBufferForItemTime:"), time)
                    .as_bool()
                    .then_some(time)
            }
        }

        /// At the end a looping player starts over; any other pauses there, ended.
        unsafe fn restart_at_end(&self) {
            unsafe {
                if !self.looped.get() {
                    self.end_there();
                } else if self.at_end() && !self.seek.pending() {
                    let seek: unsafe extern "C" fn(Id, *const c_void, CMTime) =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    seek(self.player, sel(c"seekToTime:"), kCMTimeZero);
                }
            }
        }

        /// The clip's seconds; NaN or infinite before metadata and for a live stream.
        unsafe fn length(&self) -> f64 {
            unsafe { CMTimeGetSeconds(send_time(self.item, c"duration", None)) }
        }

        unsafe fn at_end(&self) -> bool {
            unsafe {
                let length = self.length();
                let now = CMTimeGetSeconds(send_time(self.item, c"currentTime", None));
                length.is_finite() && length > 0.0 && now >= length - AT_END
            }
        }

        /// Marks a clip standing at its end ended, and pauses it there.
        unsafe fn end_there(&self) {
            unsafe {
                if !self.at_end() {
                    self.left_end.set(None);
                } else if !self.ended.get()
                    && self
                        .left_end
                        .get()
                        .is_none_or(|at| at.elapsed() > LEAVES_END)
                {
                    self.ended.set(true);
                    send0(self.player, c"pause");
                }
            }
        }

        unsafe fn paused(&self) -> bool {
            unsafe { get_int(self.player, c"timeControlStatus") == 0 }
        }

        /// Plays at the page's rate, from the start once ended.
        unsafe fn play(&self) {
            unsafe {
                if self.ended.replace(false) {
                    self.left_end.set(Some(Instant::now()));
                    let seek: unsafe extern "C" fn(Id, *const c_void, CMTime) =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    seek(self.player, sel(c"seekToTime:"), kCMTimeZero);
                }
                set_float(self.player, c"setRate:", self.rate);
            }
        }

        /// The item's failure, coded by where it came from.
        unsafe fn error(&self) -> Option<VideoError> {
            unsafe {
                if get_int(self.item, c"status") != ITEM_FAILED {
                    return None;
                }
                let error = send0(self.item, c"error");
                let text = |object: Id| {
                    if object.is_null() {
                        return String::new();
                    }
                    let utf8: unsafe extern "C" fn(Id, *const c_void) -> *const c_char =
                        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    let raw = utf8(object, sel(c"UTF8String"));
                    if raw.is_null() {
                        String::new()
                    } else {
                        std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned()
                    }
                };
                let message = text(send0(error, c"localizedDescription"));
                let domain = text(send0(error, c"domain"));
                let code = get_int(error, c"code");
                let kind = if domain == "NSURLErrorDomain" {
                    "VIDEO_NETWORK"
                } else if code == -1100 || code == 4 || message.contains("not found") {
                    "VIDEO_NOT_FOUND"
                } else {
                    "VIDEO_FORMAT"
                };
                Some(VideoError::new(kind, message))
            }
        }

        unsafe fn import(
            &mut self,
            device: &wgpu::Device,
            buffer: Id,
        ) -> Result<(wgpu::Texture, [u16; 2]), String> {
            unsafe {
                let hal = device
                    .as_hal::<wgpu::hal::api::Metal>()
                    .ok_or("not a Metal device")?;
                let raw: *const ProtocolObject<dyn objc2_metal::MTLDevice> = &**hal.raw_device();
                // A rebuilt device may sit on another MTLDevice; textures from the old cache
                // would not belong to it. Frames already handed out keep their own retain.
                if !self.cache.is_null() && self.cache_device != raw.cast() {
                    CFRelease(self.cache);
                    self.cache = std::ptr::null_mut();
                }
                if self.cache.is_null() {
                    let status = CVMetalTextureCacheCreate(
                        std::ptr::null(),
                        std::ptr::null(),
                        raw as Id,
                        std::ptr::null(),
                        &mut self.cache,
                    );
                    if status != 0 {
                        self.cache = std::ptr::null_mut();
                        return Err(format!("CVMetalTextureCacheCreate {status}"));
                    }
                    self.cache_device = raw.cast();
                }
                let (width, height) = (
                    CVPixelBufferGetWidth(buffer),
                    CVPixelBufferGetHeight(buffer),
                );
                if width == 0 || height == 0 {
                    return Err("empty video frame".into());
                }
                let mut metal = std::ptr::null_mut();
                let status = CVMetalTextureCacheCreateTextureFromImage(
                    std::ptr::null(),
                    self.cache,
                    buffer,
                    std::ptr::null(),
                    MTL_PIXEL_FORMAT_BGRA8_UNORM,
                    width,
                    height,
                    0,
                    &mut metal,
                );
                if status != 0 || metal.is_null() {
                    return Err(format!(
                        "CVMetalTextureCacheCreateTextureFromImage {status}"
                    ));
                }
                let raw = CVMetalTextureGetTexture(metal);
                let Some(texture): Option<Retained<ProtocolObject<dyn MTLTexture>>> =
                    Retained::retain(raw.cast())
                else {
                    CFRelease(metal);
                    return Err("no Metal texture".into());
                };
                // The CVMetalTexture keeps the IOSurface checked out until wgpu is done with it,
                // and its cache must outlive it, even when the player closes first.
                let held = Held(metal);
                let cache = Held(CFRetain(self.cache).cast_mut());
                let hal_texture = wgpu::hal::metal::Device::texture_from_raw(
                    texture,
                    wgpu::TextureFormat::Bgra8Unorm,
                    MTLTextureType::Type2D,
                    1,
                    1,
                    wgpu::hal::CopyExtent {
                        width: width as u32,
                        height: height as u32,
                        depth: 1,
                    },
                    Some(Box::new(move || {
                        let (held, cache) = (held, cache);
                        CFRelease(held.0);
                        CFRelease(cache.0);
                    })),
                );
                drop(hal);
                let texture = device.create_texture_from_hal::<wgpu::hal::api::Metal>(
                    hal_texture,
                    &wgpu::TextureDescriptor {
                        label: Some("LingXia video frame"),
                        size: wgpu::Extent3d {
                            width: width as u32,
                            height: height as u32,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Bgra8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                    wgpu::TextureUses::RESOURCE,
                    true,
                );
                Ok((
                    texture,
                    [
                        width.min(u16::MAX as usize) as u16,
                        height.min(u16::MAX as usize) as u16,
                    ],
                ))
            }
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            pooled(|| unsafe {
                send0(self.player, c"pause");
                let first = self.first.get();
                if !first.is_null() {
                    CVBufferRelease(first);
                }
                objc_release(self.output);
                objc_release(self.player);
                objc_release(self.item);
                if !self.cache.is_null() {
                    CFRelease(self.cache);
                }
            })
        }
    }
}

/// Imports BGRA8 Metal-compatible `CVPixelBuffer`s as `wgpu::Texture`s with zero CPU copy.
#[cfg(all(feature = "gpu", target_vendor = "apple"))]
pub struct MetalPixelBufferImporter {
    cache: *mut std::ffi::c_void,
    cache_device: *const std::ffi::c_void,
}

#[cfg(all(feature = "gpu", target_vendor = "apple"))]
unsafe impl Send for MetalPixelBufferImporter {}

#[cfg(all(feature = "gpu", target_vendor = "apple"))]
impl Default for MetalPixelBufferImporter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(feature = "gpu", target_vendor = "apple"))]
impl MetalPixelBufferImporter {
    pub fn new() -> Self {
        Self {
            cache: std::ptr::null_mut(),
            cache_device: std::ptr::null(),
        }
    }

    /// Imports a BGRA8 `CVPixelBufferRef` as a `wgpu::Texture` backed by the same IOSurface.
    ///
    /// # Safety
    /// `pixel_buffer` must be a valid non-null `CVPixelBufferRef` with `kCVPixelFormatType_32BGRA`
    /// and Metal compatibility enabled.
    pub unsafe fn import(
        &mut self,
        device: &wgpu::Device,
        pixel_buffer: *mut std::ffi::c_void,
    ) -> Result<(wgpu::Texture, [u16; 2]), String> {
        use objc2::rc::Retained;
        use objc2::runtime::ProtocolObject;
        use objc2_metal::{MTLTexture, MTLTextureType};
        use std::ffi::c_void;

        const MTL_PIXEL_FORMAT_BGRA8_UNORM: usize = 80;

        struct Held(*mut c_void);
        unsafe impl Send for Held {}
        unsafe impl Sync for Held {}

        #[link(name = "CoreVideo", kind = "framework")]
        unsafe extern "C" {
            fn CVMetalTextureCacheCreate(
                allocator: *const c_void,
                cache_attributes: *const c_void,
                metal_device: *mut c_void,
                texture_attributes: *const c_void,
                cache_out: *mut *mut c_void,
            ) -> i32;
            fn CVMetalTextureCacheCreateTextureFromImage(
                allocator: *const c_void,
                texture_cache: *mut c_void,
                source_image: *mut c_void,
                texture_attributes: *const c_void,
                pixel_format: usize,
                width: usize,
                height: usize,
                plane_index: usize,
                texture_out: *mut *mut c_void,
            ) -> i32;
            fn CVMetalTextureGetTexture(image: *mut c_void) -> *mut c_void;
            fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
            fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
        }
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFRetain(cf: *const c_void) -> *const c_void;
            fn CFRelease(cf: *const c_void);
        }

        if pixel_buffer.is_null() {
            return Err("null CVPixelBuffer".into());
        }
        unsafe {
            let hal = device
                .as_hal::<wgpu::hal::api::Metal>()
                .ok_or("not a Metal device")?;
            let raw: *const ProtocolObject<dyn objc2_metal::MTLDevice> = &**hal.raw_device();
            if !self.cache.is_null() && self.cache_device != raw.cast() {
                CFRelease(self.cache);
                self.cache = std::ptr::null_mut();
            }
            if self.cache.is_null() {
                let status = CVMetalTextureCacheCreate(
                    std::ptr::null(),
                    std::ptr::null(),
                    raw as *mut c_void,
                    std::ptr::null(),
                    &mut self.cache,
                );
                if status != 0 {
                    self.cache = std::ptr::null_mut();
                    return Err(format!("CVMetalTextureCacheCreate {status}"));
                }
                self.cache_device = raw.cast();
            }
            let (width, height) = (
                CVPixelBufferGetWidth(pixel_buffer),
                CVPixelBufferGetHeight(pixel_buffer),
            );
            if width == 0 || height == 0 {
                return Err("empty video frame".into());
            }
            let mut metal = std::ptr::null_mut();
            let status = CVMetalTextureCacheCreateTextureFromImage(
                std::ptr::null(),
                self.cache,
                pixel_buffer,
                std::ptr::null(),
                MTL_PIXEL_FORMAT_BGRA8_UNORM,
                width,
                height,
                0,
                &mut metal,
            );
            if status != 0 || metal.is_null() {
                return Err(format!(
                    "CVMetalTextureCacheCreateTextureFromImage {status}"
                ));
            }
            let raw = CVMetalTextureGetTexture(metal);
            let Some(texture): Option<Retained<ProtocolObject<dyn MTLTexture>>> =
                Retained::retain(raw.cast())
            else {
                CFRelease(metal);
                return Err("no Metal texture".into());
            };
            let held = Held(metal);
            let cache = Held(CFRetain(self.cache).cast_mut());
            let hal_texture = wgpu::hal::metal::Device::texture_from_raw(
                texture,
                wgpu::TextureFormat::Bgra8Unorm,
                MTLTextureType::Type2D,
                1,
                1,
                wgpu::hal::CopyExtent {
                    width: width as u32,
                    height: height as u32,
                    depth: 1,
                },
                Some(Box::new(move || {
                    let (held, cache) = (held, cache);
                    CFRelease(held.0);
                    CFRelease(cache.0);
                })),
            );
            drop(hal);
            let texture = device.create_texture_from_hal::<wgpu::hal::api::Metal>(
                hal_texture,
                &wgpu::TextureDescriptor {
                    label: Some("LingXia stream video frame"),
                    size: wgpu::Extent3d {
                        width: width as u32,
                        height: height as u32,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                wgpu::TextureUses::RESOURCE,
                true,
            );
            Ok((
                texture,
                [
                    width.min(u16::MAX as usize) as u16,
                    height.min(u16::MAX as usize) as u16,
                ],
            ))
        }
    }
}

#[cfg(all(feature = "gpu", target_vendor = "apple"))]
impl Drop for MetalPixelBufferImporter {
    fn drop(&mut self) {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFRelease(cf: *const std::ffi::c_void);
        }
        if !self.cache.is_null() {
            unsafe { CFRelease(self.cache) };
            self.cache = std::ptr::null_mut();
        }
    }
}

/// Imports an RGBA8 AHardwareBuffer as a texture of `device`, sharing its memory.
///
/// # Safety
/// `buffer` must be a live `AHardwareBuffer*` allocated with GPU sampling usage; the texture
/// holds its own reference.
#[cfg(all(feature = "gpu", target_os = "android"))]
pub unsafe fn import_hardware_buffer(
    device: &wgpu::Device,
    buffer: *mut std::ffi::c_void,
    size: [u32; 2],
) -> Result<wgpu::Texture, String> {
    unsafe { external::import(device, buffer, &external::External::video(size)) }
}

/// The Vulkan extension that imports OH_NativeBuffers; ash has no binding for it.
#[cfg(all(feature = "gpu", target_env = "ohos"))]
pub(crate) const OHOS_EXTERNAL_MEMORY: &std::ffi::CStr = c"VK_OHOS_external_memory";

/// Imports an RGBA8 OH_NativeBuffer as a texture of `device`, sharing its memory.
///
/// # Safety
/// `buffer` must be a live `OH_NativeBuffer*` allocated with GPU texture usage; the texture
/// holds its own reference.
#[cfg(all(feature = "gpu", target_env = "ohos"))]
pub unsafe fn import_native_buffer(
    device: &wgpu::Device,
    buffer: *mut std::ffi::c_void,
    size: [u32; 2],
) -> Result<wgpu::Texture, String> {
    unsafe { external::import(device, buffer, &external::External::video(size)) }
}

#[cfg(not(all(feature = "gpu", target_vendor = "apple")))]
mod platform {
    pub(super) fn open(_url: &str) -> Result<Box<dyn super::Player>, String> {
        Err("VIDEO_UNSUPPORTED: no video player on this platform yet".into())
    }
}

#[cfg(test)]
mod start_deadline_tests {
    use super::{START_DEADLINE, start_wait};
    use std::time::{Duration, Instant};

    #[test]
    fn a_play_without_a_picture_fails_after_the_deadline_of_polled_time() {
        let t0 = Instant::now();
        let step = Duration::from_millis(500);
        let mut wait = None;
        let mut at = t0;
        let mut overdue = false;
        while at.duration_since(t0) <= START_DEADLINE {
            assert!(!overdue, "overdue before the deadline");
            (wait, overdue) = start_wait(wait, true, at);
            at += step;
        }
        assert!(overdue, "overdue at the deadline");
        // A picture, or a pause, ends the wait.
        assert_eq!(start_wait(wait, false, at), (None, false));
        // A gap in polling (the page was away) starts it again.
        let (wait, overdue) = start_wait(Some((t0, t0)), true, t0 + START_DEADLINE * 2);
        assert!(!overdue);
        assert_eq!(wait.unwrap().0, t0 + START_DEADLINE * 2);
    }
}

#[cfg(test)]
mod frame_failure_tests {
    use super::{FRAME_FAILURES, frame_failed};

    #[test]
    fn a_frame_path_failing_in_a_row_fails_its_player_once_with_a_code() {
        let mut errors = 0;
        for _ in 1..FRAME_FAILURES {
            assert!(frame_failed(&mut errors, "k", "not a Vulkan device").is_none());
        }
        let failed = frame_failed(&mut errors, "k", "not a Vulkan device").unwrap();
        assert_eq!(failed.code, "VIDEO_DECODE");
        assert!(failed.message.contains("not a Vulkan device"));
        assert_eq!(errors, 0, "a retried player counts afresh");
        // A message that names its code keeps it.
        let mut errors = FRAME_FAILURES - 1;
        let failed = frame_failed(&mut errors, "k", "GpuVideo: VIDEO_NO_PLAYER: gone").unwrap();
        assert_eq!(failed.code, "VIDEO_NO_PLAYER");
    }
}

#[cfg(test)]
mod switch_tests {
    use super::{Status, Step, park, step, until};

    fn playing(at: f64) -> Status {
        Status {
            current_time: at,
            duration: Some(8.0),
            playback_rate: 1.0,
            ..Status::default()
        }
    }

    #[test]
    fn a_live_switch_past_its_target_does_not_wrap() {
        let mut now = playing(8.0);
        now.duration = Some(f64::INFINITY);
        assert_eq!(park(9.5, now.duration, true), 9.5);
        assert_eq!(step(&now, 7.5, false, true, 0.016), Step::Repark);
        assert_eq!(step(&now, 7.5, true, true, 0.016), Step::Bind);
    }

    #[test]
    fn a_looping_player_past_the_seam_reaches_its_parked_switch() {
        // Parked at 7.95 s of an 8 s loop, the playing one looped to 0.3 s: it passed the park.
        assert_eq!(step(&playing(0.3), 7.95, false, true, 0.016), Step::Repark);
        assert_eq!(step(&playing(0.3), 7.95, true, true, 0.016), Step::Bind);
        // Not looping, 0.3 s is still before 7.95 s.
        assert_eq!(step(&playing(0.3), 7.95, true, false, 0.016), Step::Wait);
        assert_eq!(step(&playing(7.9), 7.95, false, true, 0.016), Step::Start);
    }

    #[test]
    fn a_slow_page_reaches_its_parked_switch_wherever_its_refreshes_fall() {
        for (refresh, phase) in (1..=9).flat_map(|r| (0..20).map(move |p| (r, p))) {
            let refresh = f64::from(refresh) / 10.0;
            let mut at = f64::from(phase) / 20.0 * refresh;
            let reached = loop {
                match step(&playing(at), 3.0, false, false, refresh) {
                    Step::Wait => at += refresh,
                    other => break other,
                }
            };
            assert_eq!(reached, Step::Start, "a refresh each {refresh} s, at {at}");
        }
        // A quick page still starts it just before the position arrives.
        assert_eq!(step(&playing(2.8), 3.0, false, false, 0.016), Step::Wait);
    }

    #[test]
    fn a_looping_park_past_the_end_lies_in_the_next_loop() {
        assert!((park(9.5, Some(8.0), true) - 1.5).abs() < 1e-9);
        assert!((park(9.5, Some(8.0), false) - 7.95).abs() < 1e-9);
        assert!((park(9.5, None, true) - 9.5).abs() < 1e-9);
    }

    #[test]
    fn a_looping_target_ahead_across_the_seam_is_still_ahead() {
        // Playing at 7.5 s of an 8 s loop, parked at 1.5 s: 2 s to go, not 6 s past.
        assert!((until(7.5, 1.5, Some(8.0), true) - 2.0).abs() < 1e-9);
        // Just past the target, across the seam.
        assert!((until(0.2, 7.9, Some(8.0), true) + 0.3).abs() < 1e-9);
        // The bug: parked at 7.95 s, the playing one looped to 0.3 s; a non-looping reading
        // waits 7.65 s, a whole loop.
        assert!((until(0.3, 7.95, Some(8.0), false) - 7.65).abs() < 1e-9);
        assert!((until(0.3, 7.95, Some(8.0), true) + 0.35).abs() < 1e-9);
    }
}

#[cfg(test)]
mod opener_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    static COUNTED: AtomicUsize = AtomicUsize::new(0);
    /// Opens per URL; URLs with `slow` wait for [`GATE`] to open.
    static BY_URL: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Default::default);
    static GATE: AtomicBool = AtomicBool::new(false);
    static RUNNING: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);
    /// The tests that hold the gate run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// Players closed, per URL.
    static CLOSED: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Default::default);
    /// The thread each URL's player last closed on.
    static CLOSED_ON: LazyLock<Mutex<HashMap<String, std::thread::ThreadId>>> =
        LazyLock::new(Default::default);

    struct Idle(String);

    impl Drop for Idle {
        fn drop(&mut self) {
            *CLOSED.lock().unwrap().entry(self.0.clone()).or_default() += 1;
            CLOSED_ON
                .lock()
                .unwrap()
                .insert(self.0.clone(), std::thread::current().id());
        }
    }

    /// Where each URL's player was sent, and how often it was told to play.
    static SEEKS: LazyLock<Mutex<HashMap<String, Vec<f64>>>> = LazyLock::new(Default::default);
    static PLAYS: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Default::default);

    /// Whether each URL's player opened paused, open by open.
    static OPENED_PAUSED: LazyLock<Mutex<HashMap<String, Vec<bool>>>> =
        LazyLock::new(Default::default);
    /// The mute and volume each URL's player last opened with.
    static OPENED_SOUND: LazyLock<Mutex<HashMap<String, (bool, f32)>>> =
        LazyLock::new(Default::default);

    impl Player for Idle {
        fn has_new(&self) -> bool {
            false
        }

        fn apply(&mut self, settings: &Settings, previous: Option<&Settings>) {
            if previous.is_none() {
                let mut opened = OPENED_PAUSED.lock().unwrap();
                opened
                    .entry(self.0.clone())
                    .or_default()
                    .push(settings.paused);
                let sound = (settings.muted, settings.volume);
                OPENED_SOUND.lock().unwrap().insert(self.0.clone(), sound);
            }
        }

        fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
            if let VideoOp::Seek(time) = op {
                let mut seeks = SEEKS.lock().unwrap();
                seeks.entry(self.0.clone()).or_default().push(*time);
            }
            if *op == VideoOp::Play {
                *PLAYS.lock().unwrap().entry(self.0.clone()).or_default() += 1;
            }
            Ok(())
        }

        fn status(&self) -> Status {
            if self.0.ends_with("/initial-status.mp4")
                && STATUS_READS.fetch_add(1, Ordering::SeqCst) == 0
            {
                // Allow another test to briefly own the registry. A caller holding
                // it across status() cannot release it until we return.
                let until = Instant::now() + Duration::from_secs(1);
                while Instant::now() < until {
                    if PLAYERS.try_lock().is_ok() {
                        STATUS_UNLOCKED.store(true, Ordering::SeqCst);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            Status {
                ended: self.0.contains("finished"),
                duration: if self.0.ends_with("/promo-1.mp4") && opened(&self.0) == 1 {
                    Some(f64::INFINITY)
                } else {
                    self.0.ends_with("/at-end.mp4").then_some(5.0)
                },
                current_time: 5.0,
                ..Status::default()
            }
        }
    }

    fn counted(url: &str) -> Result<Box<dyn Player>, String> {
        let running = RUNNING.fetch_add(1, Ordering::SeqCst) + 1;
        PEAK.fetch_max(running, Ordering::SeqCst);
        *BY_URL.lock().unwrap().entry(url.to_owned()).or_default() += 1;
        if url.contains("slow") {
            let until = Instant::now() + Duration::from_secs(10);
            while !GATE.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        COUNTED.fetch_add(1, Ordering::SeqCst);
        RUNNING.fetch_sub(1, Ordering::SeqCst);
        if url.ends_with(".m3u8") {
            return Ok(Box::new(Stream {
                url: url.to_owned(),
                pin: None,
            }));
        }
        Ok(Box::new(Idle(url.to_owned())))
    }

    /// Pins each stream player was given last, per URL.
    static PINS: LazyLock<Mutex<HashMap<String, Vec<Option<String>>>>> =
        LazyLock::new(Default::default);

    /// An adaptive stream mid-play, with two renditions.
    struct Stream {
        url: String,
        pin: Option<String>,
    }

    impl Player for Stream {
        fn has_new(&self) -> bool {
            false
        }

        fn status(&self) -> Status {
            Status {
                current_time: 3.0,
                ..Status::default()
            }
        }

        fn qualities(&self) -> Vec<String> {
            vec!["1080p".into(), "360p".into()]
        }

        fn set_quality(&mut self, label: Option<&str>) -> Result<(), VideoError> {
            self.pin = label.map(str::to_owned);
            PINS.lock()
                .unwrap()
                .entry(self.url.clone())
                .or_default()
                .push(self.pin.clone());
            Ok(())
        }
    }

    // A layer has no seamless switch: a new quality reopens in place.
    #[cfg(feature = "gpu")]
    #[test]
    fn auto_chosen_while_a_pin_opens_wins_over_it() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(true, Ordering::SeqCst);
        let key = crate::scene::video::key(7_700_006, "name:stream-auto");
        let url = "https://example.invalid/slow-auto.m3u8";
        configure(&key, file(url));
        settle();
        GATE.store(false, Ordering::SeqCst);
        command(&key, VideoOp::SetQuality(Some("1080p".into()))).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        command(&key, VideoOp::SetQuality(None)).unwrap();
        GATE.store(true, Ordering::SeqCst);
        settle();
        opens();
        let players = players();
        assert!(
            players[&key].switch.is_none(),
            "the pin's switch was dropped"
        );
        assert_eq!(players[&key].quality, None, "auto is the choice that stays");
    }

    #[test]
    fn a_reopened_stream_keeps_its_pin() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(true, Ordering::SeqCst);
        let key = crate::scene::video::key(7_700_007, "name:stream-reopen");
        let url = "https://example.invalid/reopen.m3u8";
        configure(&key, file(url));
        settle();
        players().get_mut(&key).unwrap().quality = Some("360p".into());
        command(&key, VideoOp::Retry).unwrap();
        settle();
        opens();
        settle();
        assert!(matches!(players()[&key].state, State::Ready(_)));
        assert_eq!(players()[&key].quality.as_deref(), Some("360p"));
        let pins = PINS.lock().unwrap();
        assert_eq!(
            pins[url].last(),
            Some(&Some("360p".to_owned())),
            "the new player is pinned"
        );
    }

    // A layer has no seamless switch: a new quality reopens in place.
    #[cfg(feature = "gpu")]
    #[test]
    fn auto_opens_the_file_that_fills_the_box_once_and_again_only_when_asked() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(true, Ordering::SeqCst);
        let key = crate::scene::video::key(7_700_009, "name:auto-files");
        let (low, high) = (
            "https://example.invalid/auto-360.mp4",
            "https://example.invalid/auto-720.mp4",
        );
        configure(&key, files(&[("360p", low), ("720p", high)]));
        opens();
        assert_eq!((opened(low), opened(high)), (0, 0), "they wait for the box");
        {
            let mut players = players();
            let entry = players.get_mut(&key).unwrap();
            entry.view = Some(([993.0, 558.0], Fit::Contain, Instant::now()));
            start_by_box(&key, entry, 558.0);
            choose_auto(&key, entry, 558.0);
        }
        settle();
        opens();
        settle();
        assert_eq!(
            (opened(low), opened(high)),
            (0, 1),
            "one open, of the 720p file"
        );
        assert_eq!(players()[&key].quality, None, "still auto");
        // A smaller box later changes nothing until auto is asked for again.
        let mut players = players();
        let entry = players.get_mut(&key).unwrap();
        entry.view = Some(([400.0, 225.0], Fit::Contain, Instant::now()));
        start_by_box(&key, entry, 225.0);
        choose_auto(&key, entry, 225.0);
        assert!(
            entry.switch.is_none() && entry.url == high,
            "auto chose once"
        );
        set_quality(&key, entry, None).unwrap();
        assert_eq!(
            entry.switch.as_ref().map(|s| s.url.as_str()),
            Some(low),
            "an explicit auto chooses for the box now"
        );
        // The latest choice wins: a pin replaces the switch auto started.
        set_quality(&key, entry, Some("720p".into())).unwrap();
        assert!(entry.switch.is_none(), "the pin is the file playing");
        assert_eq!(entry.quality.as_deref(), Some("720p"));
        entry.state = State::Opening;
        drop(players);
        settle();
    }

    #[test]
    fn a_pin_before_the_first_draw_opens_the_pinned_file_alone() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(true, Ordering::SeqCst);
        let key = crate::scene::video::key(7_700_010, "name:auto-first");
        let (low, high) = (
            "https://example.invalid/first-360.mp4",
            "https://example.invalid/first-720.mp4",
        );
        configure(&key, files(&[("360p", low), ("720p", high)]));
        command(&key, VideoOp::SetQuality(Some("360p".into()))).unwrap();
        {
            let mut players = players();
            let entry = players.get_mut(&key).unwrap();
            start_by_box(&key, entry, 558.0);
        }
        settle();
        opens();
        settle();
        assert_eq!((opened(low), opened(high)), (1, 0));
        assert_eq!(players()[&key].url, low);
    }

    fn opened(url: &str) -> usize {
        BY_URL.lock().unwrap().get(url).copied().unwrap_or(0)
    }

    fn file(url: &str) -> Result<Media, VideoError> {
        files(&[("", url)])
    }

    fn files(variants: &[(&str, &str)]) -> Result<Media, VideoError> {
        Ok(Media::Url(Source {
            variants: variants
                .iter()
                .map(|(label, url)| (label.to_string(), url.to_string()))
                .collect(),
            settings: Settings {
                paused: true,
                muted: false,
                looped: false,
                rate: 1.0,
                volume: 1.0,
            },
        }))
    }

    /// Opens so far, once the opener has run what was asked (past one backoff step).
    fn opens() -> usize {
        std::thread::sleep(Duration::from_millis(600));
        COUNTED.load(Ordering::SeqCst)
    }

    /// Waits until nothing opens.
    fn settle() {
        let until = Instant::now() + Duration::from_secs(10);
        while (!flights().open.is_empty() || RUNNING.load(Ordering::SeqCst) > 0)
            && Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// One redraw of a kept frame: `has_new` and `import_frames` each touch its players.
    fn redraw(key: &str) {
        for _ in 0..2 {
            touch(&mut players(), key);
        }
    }

    #[test]
    fn a_page_hidden_past_its_keep_reopens_nothing_while_its_frame_is_redrawn() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_001;
        let key = crate::scene::video::key(scope, "name:held");
        let url = "https://example.invalid/held.mp4";
        configure(&key, file(url));
        settle();
        assert_eq!(opened(url), 1, "the page's player opens once");
        // Hidden past HIDDEN_IDLE and not drawn since: the opener closes its player.
        HIDDEN
            .lock()
            .unwrap()
            .insert(scope, Instant::now() - HIDDEN_IDLE - Duration::from_secs(1));
        players().get_mut(&key).unwrap().drawn = Instant::now() - IDLE - Duration::from_secs(1);
        std::thread::sleep(Duration::from_millis(1200));
        assert!(!players().contains_key(&key), "the hidden player closed");
        // Its kept frame is still redrawn at every refresh, as a stuck window leaves it.
        for _ in 0..60 {
            redraw(&key);
            std::thread::sleep(Duration::from_millis(8));
        }
        opens();
        let hidden = opened(url) - 1;
        set_hidden(scope, false);
        redraw(&key);
        opens();
        settle();
        let shown = opened(url) - 1 - hidden;
        assert_eq!(hidden, 0, "a hidden page's redraws reopen nothing");
        assert_eq!(shown, 1, "showing the page opens its player once");
    }

    static STATUS_READS: AtomicUsize = AtomicUsize::new(0);
    static STATUS_UNLOCKED: AtomicBool = AtomicBool::new(false);

    #[test]
    fn initial_status_does_not_block_other_players() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let key = crate::scene::video::key(7_700_099, "name:initial-status");
        configure(&key, file("https://example.invalid/initial-status.mp4"));
        settle();
        assert!(STATUS_UNLOCKED.load(Ordering::SeqCst));
        assert_eq!(STATUS_READS.load(Ordering::SeqCst), 1);
        status(&key).unwrap();
        assert_eq!(
            STATUS_READS.load(Ordering::SeqCst),
            2,
            "one sample per poll"
        );
        forget(7_700_099);
    }

    #[test]
    fn a_memory_warning_closes_only_hidden_pages_players_and_showing_reopens_them() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let (hidden_scope, shown_scope) = (7_700_011, 7_700_012);
        let hidden = crate::scene::video::key(hidden_scope, "name:warned");
        let shown = crate::scene::video::key(shown_scope, "name:front");
        let (hidden_url, shown_url) = (
            "https://example.invalid/warned.mp4",
            "https://example.invalid/front.mp4",
        );
        configure(&hidden, file(hidden_url));
        configure(&shown, file(shown_url));
        settle();
        set_hidden(hidden_scope, true);
        release_hidden();
        assert!(
            !players().contains_key(&hidden),
            "the hidden page's player closed at once"
        );
        assert!(
            players().contains_key(&shown),
            "the shown page's player stays"
        );
        set_hidden(hidden_scope, false);
        redraw(&hidden);
        opens();
        settle();
        assert_eq!(opened(hidden_url), 2, "showing the page reopens its player");
        assert_eq!(opened(shown_url), 1);
    }

    #[test]
    fn asks_for_one_key_while_it_opens_fold_into_at_most_one_more_open() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(false, Ordering::SeqCst);
        let key = crate::scene::video::key(7_700_002, "name:flight");
        let url = "https://example.invalid/slow-flight.mp4";
        configure(&key, file(url));
        std::thread::sleep(Duration::from_millis(100));
        for _ in 0..50 {
            command(&key, VideoOp::Retry).unwrap();
            redraw(&key);
        }
        assert_eq!(opened(url), 1, "one open runs while it is in flight");
        GATE.store(true, Ordering::SeqCst);
        settle();
        opens();
        settle();
        assert_eq!(opened(url), 2, "a retry supersedes the first open");
        assert!(matches!(players()[&key].state, State::Ready(_)));
    }

    #[test]
    fn no_more_players_open_at_once_than_the_cap() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(false, Ordering::SeqCst);
        PEAK.store(0, Ordering::SeqCst);
        let keys: Vec<String> = (0..12)
            .map(|n| crate::scene::video::key(7_700_100 + n, "name:many"))
            .collect();
        for (n, key) in keys.iter().enumerate() {
            configure(
                key,
                file(&format!("https://example.invalid/slow-many-{n}.mp4")),
            );
        }
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(RUNNING.load(Ordering::SeqCst), OPENS_AT_ONCE);
        GATE.store(true, Ordering::SeqCst);
        settle();
        assert!(PEAK.load(Ordering::SeqCst) <= OPENS_AT_ONCE);
        for (n, key) in keys.iter().enumerate() {
            assert_eq!(
                opened(&format!("https://example.invalid/slow-many-{n}.mp4")),
                1
            );
            assert!(
                matches!(players()[key].state, State::Ready(_)),
                "{key} opened"
            );
        }
    }

    #[test]
    fn a_quality_chosen_while_the_first_open_runs_is_the_one_that_plays() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(false, Ordering::SeqCst);
        let key = crate::scene::video::key(7_700_003, "name:choice");
        let (high, low) = (
            "https://example.invalid/slow-choice-720.mp4",
            "https://example.invalid/choice-360.mp4",
        );
        configure(&key, files(&[("high", high), ("low", low)]));
        std::thread::sleep(Duration::from_millis(100));
        command(&key, VideoOp::SetQuality(Some("low".into()))).unwrap();
        GATE.store(true, Ordering::SeqCst);
        settle();
        opens();
        settle();
        assert_eq!(
            opened(low),
            1,
            "the chosen quality opens after the one in flight"
        );
        let players = players();
        assert!(matches!(players[&key].state, State::Ready(_)));
        assert_eq!(players[&key].url, low);
    }

    #[test]
    fn play_while_another_quality_opens_at_the_end_restarts_before_its_metadata() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_023;
        let key = crate::scene::video::key(scope, "name:replay");
        let first = "https://example.invalid/at-end.mp4";
        let next = "https://example.invalid/slow-replay.mp4";
        configure(&key, files(&[("first", first), ("next", next)]));
        settle();
        GATE.store(false, Ordering::SeqCst);
        reopen_in_place(
            &key,
            players().get_mut(&key).unwrap(),
            Some("next".into()),
            next.into(),
        );
        let play = command(&key, VideoOp::Play);
        GATE.store(true, Ordering::SeqCst);
        play.unwrap();
        settle();
        assert_eq!(SEEKS.lock().unwrap()[next], [5.0, 0.0]);
        assert_eq!(PLAYS.lock().unwrap()[next], 1);
        assert_eq!(status(&key).unwrap().1.seeks.finished, 0);
        forget(scope);
    }

    #[test]
    fn a_seek_waiting_for_one_source_does_not_land_in_the_next() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_024;
        let key = crate::scene::video::key(scope, "name:next");
        let (first, second) = (
            "https://example.invalid/slow-first.mp4",
            "https://example.invalid/second.mp4",
        );
        GATE.store(false, Ordering::SeqCst);
        configure(&key, file(first));
        let asked = command(&key, VideoOp::Seek(3.0));
        configure(&key, file(second));
        GATE.store(true, Ordering::SeqCst);
        asked.unwrap();
        settle();
        assert_eq!(opened(second), 1);
        assert!(!SEEKS.lock().unwrap().contains_key(second));
        assert_eq!(status(&key).unwrap().1.seeks.finished, 0);
        forget(scope);
    }

    #[test]
    fn a_returning_player_resumes_its_source_but_starts_another_from_its_beginning() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_014;
        let key = crate::scene::video::key(scope, "name:promo");
        let (first, second) = (
            "https://example.invalid/promo-1.mp4",
            "https://example.invalid/promo-2.mp4",
        );
        let close_out_of_view = || {
            players().remove(&key);
            stills().push((
                key.clone(),
                Still {
                    frame: None,
                    place: Some((5.0, false)),
                },
            ));
        };
        let seeks = |url: &str| SEEKS.lock().unwrap().get(url).cloned().unwrap_or_default();
        configure(&key, file(first));
        settle();
        let (number, before) = status(&key).unwrap();
        assert!(before.live);
        close_out_of_view();
        redraw(&key);
        settle();
        assert_eq!(seeks(first), [5.0], "the same clip goes on where it was");
        let (returned, back) = status(&key).unwrap();
        assert_eq!(returned, number);
        assert!(back.live && back.duration.is_none());
        assert_eq!(
            (back.seeking, back.seeks.finished),
            (false, 0),
            "the page asked for no seek"
        );
        players().remove(&key);
        stills().retain(|(k, _)| k != &key);
        close_out_of_view();
        configure(&key, file(second));
        settle();
        assert_eq!(opened(second), 1);
        let (changed, next) = status(&key).unwrap();
        assert_ne!(changed, number);
        assert!(!next.live);
        assert_eq!(
            seeks(second),
            [0.0; 0],
            "another clip starts at its beginning"
        );
        forget(scope);
    }

    fn autoplaying(url: &str) -> Result<Media, VideoError> {
        let Ok(Media::Url(mut source)) = file(url) else {
            unreachable!()
        };
        source.settings.paused = false;
        Ok(Media::Url(source))
    }

    #[test]
    fn a_clip_closed_after_it_finished_opens_at_its_beginning() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_015;
        // Midway it had been paused, and comes back so.
        for (name, url, seeks, paused) in [
            (
                "over",
                "https://example.invalid/closed-finished.mp4",
                &[][..],
                false,
            ),
            (
                "midway",
                "https://example.invalid/closed-midway.mp4",
                &[5.0],
                true,
            ),
        ] {
            let key = crate::scene::video::key(scope, &format!("name:{name}"));
            configure(&key, autoplaying(url));
            settle();
            let mut closed = players().remove(&key).unwrap();
            closed.frame = Some(Frame::on_layer([16, 9]));
            keep_still(&key, &mut closed);
            assert_eq!(stills().iter().filter(|(k, _)| *k == key).count(), 1);
            redraw(&key);
            settle();
            assert_eq!(opened(url), 2, "{name} opens again");
            let told = SEEKS.lock().unwrap().get(url).cloned().unwrap_or_default();
            assert_eq!(told, seeks, "{name}");
            let opened_paused = OPENED_PAUSED.lock().unwrap()[url].clone();
            assert_eq!(opened_paused, [false, paused], "{name}");
        }
        forget(scope);
    }

    #[test]
    fn a_play_asked_of_a_finished_clip_on_a_hidden_page_outlasts_its_player() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_017;
        let key = crate::scene::video::key(scope, "name:asked-hidden");
        configure(
            &key,
            file("https://example.invalid/finished-asked-hidden.mp4"),
        );
        settle();
        redraw(&key);
        set_hidden(scope, true);
        command(&key, VideoOp::Play).unwrap();
        let mut closed = players().remove(&key).unwrap();
        closed.frame = Some(Frame::on_layer([16, 9]));
        keep_still(&key, &mut closed);
        let place = stills()
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, s)| s.place);
        assert_eq!(place, Some((0.0, true)));
        forget(scope);
    }

    #[test]
    fn another_source_keeps_the_closed_players_picture_but_not_its_place() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_018;
        let key = crate::scene::video::key(scope, "name:kept-picture");
        configure(&key, file("https://example.invalid/picture-1.mp4"));
        settle();
        players().remove(&key);
        stills().push((
            key.clone(),
            Still {
                frame: Some(Frame::on_layer([16, 9])),
                place: Some((5.0, false)),
            },
        ));
        configure(&key, file("https://example.invalid/picture-2.mp4"));
        assert_eq!(still_size(&key), Some([16, 9]));
        settle();
        assert!(
            stills()
                .iter()
                .any(|(k, still)| *k == key && still.place.is_none())
        );
        forget(scope);
    }

    #[test]
    fn a_recording_restarts_at_its_provider_once_finished_or_named_anew() {
        static SENT: Mutex<Vec<(String, f64)>> = Mutex::new(Vec::new());
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        install_stream_opener(counted);
        install_stream_position_transfer(|url, time| {
            SENT.lock().unwrap().push((url.to_owned(), time));
        });
        let sent = || std::mem::take(&mut *SENT.lock().unwrap());
        let scope = 7_700_019;
        let key = crate::scene::video::key(scope, "name:recording");
        let close = || {
            let mut closed = players().remove(&key).unwrap();
            closed.frame = Some(Frame::on_layer([16, 9]));
            keep_still(&key, &mut closed);
        };
        let (finished, midway) = ("lx-stream://finished-1", "lx-stream://midway-2");
        configure(&key, file(finished));
        settle();
        assert_eq!(sent(), [], "a first open leaves the provider's place");
        close();
        redraw(&key);
        settle();
        assert_eq!(sent(), [(finished.to_owned(), 0.0)], "finished");
        // Open and shown, it has no still that would tell.
        stills().retain(|(k, _)| k != &key);
        configure(&key, file(midway));
        settle();
        assert_eq!(sent(), [(midway.to_owned(), 0.0)], "another recording");
        close();
        redraw(&key);
        settle();
        assert_eq!(sent(), [], "one left midway goes on from its place");
        forget(scope);
    }

    #[test]
    fn a_finished_clip_swapped_for_a_photo_starts_over_when_it_is_back() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let url = "https://example.invalid/finished-swapped.mp4";
        let module = crate::session::tests::source(
            "function render(){const clip=useVideo(),shown=useLocal(true);return h('view',{},shown.value?h('video',{player:clip,autoPlay:true,src:'https://example.invalid/finished-swapped.mp4',style:{width:160,height:90}}):h('view',{style:{width:160,height:90}}),h('button',{onClick(){shown.set(!shown.value)}},'Swap'))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let swap = |page: &mut crate::ViewSession| {
            let display = page.layout(200, 200, 1.0).unwrap();
            let click = display.nodes.iter().find_map(|node| node.on_click).unwrap();
            assert!(page.click(page.generation(), click).unwrap());
        };
        let draw = |page: &mut crate::ViewSession| {
            let display = page.layout(200, 200, 1.0).unwrap();
            mark_drawn(&display);
        };
        let seeks = || SEEKS.lock().unwrap().get(url).cloned().unwrap_or_default();
        draw(&mut page);
        settle();
        draw(&mut page);
        draw(&mut page);
        assert_eq!(seeks(), [0.0; 0], "on screen, it stays on its last frame");
        // No `<video>` is left on the page, and its player has not closed yet.
        swap(&mut page);
        draw(&mut page);
        std::thread::sleep(PARK_AFTER);
        draw(&mut page);
        swap(&mut page);
        draw(&mut page);
        assert_eq!(opened(url), 1);
        assert_eq!(seeks(), [0.0]);
    }

    #[test]
    fn a_layer_placed_while_the_next_frame_draws_does_not_bring_its_clip_back_into_view() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let url = "https://example.invalid/finished-layer.mp4";
        let module = crate::session::tests::source(
            "function render(){const clip=useVideo(),shown=useLocal(true);return h('view',{},shown.value?h('video',{player:clip,autoPlay:true,src:'https://example.invalid/finished-layer.mp4',style:{width:160,height:90}}):h('view',{style:{width:160,height:90}}),h('button',{onClick(){shown.set(!shown.value)}},'Swap'))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let mut draw = |swap: bool| {
            let display = page.layout(200, 200, 1.0).unwrap();
            if !swap {
                return layer_boxes(&display);
            }
            let click = display.nodes.iter().find_map(|node| node.on_click).unwrap();
            assert!(page.click(page.generation(), click).unwrap());
            layer_boxes(&page.layout(200, 200, 1.0).unwrap())
        };
        let seeks = || SEEKS.lock().unwrap().get(url).cloned().unwrap_or_default();
        draw(false);
        settle();
        // Only the display's refreshes place it once its page stands still.
        let on_screen = draw(false);
        place_layers(&on_screen);
        assert_eq!(seeks(), [0.0; 0], "on screen, it stays on its last frame");
        assert!(draw(true).is_empty());
        // The photo's frame is still being drawn; it is the only one until the clip is back.
        place_layers(&on_screen);
        std::thread::sleep(PARK_AFTER);
        place_layers(&on_screen);
        assert_eq!(seeks(), [0.0; 0], "nothing draws it yet");
        draw(true);
        assert_eq!(opened(url), 1);
        assert_eq!(seeks(), [0.0]);
    }

    #[test]
    fn a_finished_clip_the_page_paused_waits_at_its_start() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_021;
        let url = "https://example.invalid/finished-held.mp4";
        let key = crate::scene::video::key(scope, "name:held");
        let seeks = || SEEKS.lock().unwrap().get(url).cloned().unwrap_or_default();
        let played = || PLAYS.lock().unwrap().get(url).copied().unwrap_or(0);
        let place = || {
            let mut closed = players().remove(&key).unwrap();
            closed.frame = Some(Frame::on_layer([16, 9]));
            keep_still(&key, &mut closed);
            let stills = stills();
            stills.iter().find(|(k, _)| *k == key).unwrap().1.place
        };
        configure(&key, autoplaying(url));
        settle();
        redraw(&key);
        command(&key, VideoOp::Pause).unwrap();
        let before = played();
        players().get_mut(&key).unwrap().unseen = Some(Instant::now() - PARK_AFTER);
        redraw(&key);
        assert_eq!((seeks(), played()), (vec![0.0], before));
        assert_eq!(place(), Some((0.0, false)), "and once its player closed");
        redraw(&key);
        settle();
        command(&key, VideoOp::Play).unwrap();
        assert_eq!(place(), None, "a play lets it start over again");
        forget(scope);
    }

    #[test]
    fn the_mute_and_volume_a_handle_set_outlast_the_player_but_not_the_source() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_022;
        let (first, second) = (
            "https://example.invalid/finished-sound-1.mp4",
            "https://example.invalid/finished-sound-2.mp4",
        );
        let key = crate::scene::video::key(scope, "name:sound");
        let sound = |url: &str| OPENED_SOUND.lock().unwrap()[url];
        configure(&key, autoplaying(first));
        settle();
        redraw(&key);
        assert_eq!(sound(first), (false, 1.0));
        command(&key, VideoOp::SetMuted(true)).unwrap();
        command(&key, VideoOp::SetVolume(0.5)).unwrap();
        // However often it closes, with a picture or before its first.
        for pictured in [true, false] {
            let mut closed = players().remove(&key).unwrap();
            closed.frame = pictured.then(|| Frame::on_layer([16, 9]));
            keep_still(&key, &mut closed);
            redraw(&key);
            settle();
            assert_eq!(sound(first), (true, 0.5));
        }
        players().remove(&key);
        assert!(command(&key, VideoOp::SetMuted(false)).is_err());
        redraw(&key);
        settle();
        assert_eq!(sound(first), (false, 0.5), "asked while it was closed");
        // Undrawn while the backoff grew, the player would close as idle before this open.
        reset_backoff(&key);
        configure(&key, autoplaying(second));
        settle();
        assert_eq!(sound(second), (false, 1.0));
        forget(scope);
    }

    #[test]
    fn a_finished_clip_still_open_starts_over_only_when_it_was_out_of_sight() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_016;
        let away = |key: &str| {
            players().get_mut(key).unwrap().unseen = Some(Instant::now() - PARK_AFTER);
        };
        for (name, url, media, plays) in [
            (
                "auto",
                "https://example.invalid/open-finished-auto.mp4",
                autoplaying as fn(&str) -> Result<Media, VideoError>,
                1,
            ),
            (
                "asked",
                "https://example.invalid/open-finished.mp4",
                file,
                0,
            ),
        ] {
            let key = crate::scene::video::key(scope, &format!("name:{name}"));
            let seeks = || SEEKS.lock().unwrap().get(url).cloned().unwrap_or_default();
            let played = || PLAYS.lock().unwrap().get(url).copied().unwrap_or(0);
            configure(&key, media(url));
            settle();
            redraw(&key);
            let before = played();
            redraw(&key);
            assert_eq!(
                seeks(),
                [0.0; 0],
                "{name}: on screen, it stays on its last frame"
            );
            away(&key);
            redraw(&key);
            assert_eq!(seeks(), [0.0], "{name}: back in view, once");
            assert_eq!(played() - before, plays, "{name}");
            set_hidden(scope, true);
            redraw(&key);
            assert_eq!(seeks(), [0.0], "{name}: not while its page is hidden");
            set_hidden(scope, false);
            assert_eq!(seeks(), [0.0], "{name}: nor before a frame draws it");
            redraw(&key);
            assert_eq!(seeks(), [0.0, 0.0], "{name}: its page shows again");
        }
        forget(scope);
    }

    #[test]
    fn a_new_source_closes_the_old_player_off_the_thread_that_named_it() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        GATE.store(true, Ordering::SeqCst);
        let key = crate::scene::video::key(7_700_013, "name:reopen-close");
        let (old, new) = (
            "https://example.invalid/reopen-old.mp4",
            "https://example.invalid/reopen-new.mp4",
        );
        configure(&key, file(old));
        settle();
        assert!(matches!(players()[&key].state, State::Ready(_)));
        // The View worker names sources mid-layout; a close blocking there freezes the page.
        configure(&key, file(new));
        let until = Instant::now() + Duration::from_secs(5);
        while CLOSED_ON.lock().unwrap().get(old).is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let closed_on = CLOSED_ON.lock().unwrap().get(old).copied();
        assert!(closed_on.is_some(), "the old player closed");
        assert_ne!(closed_on, Some(std::thread::current().id()));
        settle();
        forget(7_700_013);
    }

    #[test]
    fn a_closed_pages_players_close_at_once_and_a_late_draw_reopens_none() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let _ = TEST_OPENER.set(counted);
        let scope = 7_700_005;
        let key = crate::scene::video::key(scope, "name:closing");
        let url = "https://example.invalid/closing.mp4";
        configure(&key, file(url));
        settle();
        assert!(matches!(players()[&key].state, State::Ready(_)));
        // The page closes while its frame is still drawn every refresh.
        forget(scope);
        assert!(!players().contains_key(&key), "forget removes the player");
        let until = Instant::now() + Duration::from_millis(500);
        while CLOSED.lock().unwrap().get(url).is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            CLOSED.lock().unwrap().get(url),
            Some(&1),
            "closed within one opener tick"
        );
        for _ in 0..10 {
            redraw(&key);
        }
        opens();
        settle();
        assert_eq!(
            opened(url),
            1,
            "a late draw of a closed page's key opens nothing"
        );
        assert!(!players().contains_key(&key));
    }

    #[test]
    fn reopens_without_a_frame_back_off_and_a_frame_resets_them() {
        assert_eq!(backoff(0), Duration::ZERO);
        assert_eq!(backoff(1), BACKOFF);
        assert_eq!(backoff(2), BACKOFF * 2);
        assert_eq!(backoff(9), BACKOFF_MAX);
        let key = "7700004/name:backoff";
        flights().tries.insert(key.into(), (5, Instant::now()));
        reset_backoff(key);
        assert!(!flights().tries.contains_key(key));
    }
}

#[cfg(test)]
mod view_tests {
    use crate::ViewSession;

    #[test]
    fn auto_reads_the_box_in_device_pixels_under_its_transform() {
        let module = crate::session::tests::source(
            "function render(){const a=useVideo(),b=useVideo();return h('view',{},h('video',{player:a,src:'a.mp4',style:{width:160,height:90}}),h('view',{style:{scale:1.5}},h('video',{player:b,src:'b.mp4',style:{width:160,height:90}})))}",
        );
        let mut page = ViewSession::new(&module).unwrap();
        let display = page.layout(400, 600, 2.0).unwrap();
        let views = super::views(&display);
        // Players are named by their hook's site, so compare the two boxes as a set.
        let mut px: Vec<[f32; 2]> = views.values().map(|(px, _)| px.map(f32::round)).collect();
        px.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(
            px,
            [[320.0, 180.0], [480.0, 270.0]],
            "a scaled box shows more pixels"
        );
    }

    #[test]
    fn a_layer_box_lies_in_device_pixels_under_its_transform() {
        let module = crate::session::tests::source(
            "function render(){const a=useVideo(),b=useVideo();return h('view',{},h('video',{player:a,src:'a.mp4',style:{width:160,height:90}}),h('view',{style:{scale:1.5}},h('video',{player:b,src:'b.mp4',style:{width:160,height:90}})))}",
        );
        let mut page = ViewSession::new(&module).unwrap();
        let display = page.layout(400, 600, 2.0).unwrap();
        // In paint order: the plain box, then the scaled one.
        let sizes: Vec<_> = super::layer_boxes(&display)
            .iter()
            .map(|shown| {
                let [x, y, w, h] = shown.bounds.map(f64::from);
                let rect =
                    shown
                        .transform
                        .transform_rect_bbox(kurbo::Rect::new(x, y, x + w, y + h));
                [rect.width().round(), rect.height().round()]
            })
            .collect();
        assert_eq!(sizes, [[320.0, 180.0], [480.0, 270.0]]);
    }
}

#[cfg(test)]
mod park_tests {
    use super::*;
    use std::sync::Arc;

    /// A player that logs the commands it takes.
    struct Logged {
        now: Arc<Mutex<Status>>,
        ops: Arc<Mutex<Vec<VideoOp>>>,
    }

    impl Player for Logged {
        fn has_new(&self) -> bool {
            false
        }

        fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
            let mut now = self.now.lock().unwrap();
            match op {
                VideoOp::Play => now.paused = false,
                VideoOp::Pause => now.paused = true,
                VideoOp::Seek(_) => now.seeking = true,
                _ => {}
            }
            self.ops.lock().unwrap().push(op.clone());
            Ok(())
        }

        fn status(&self) -> Status {
            self.now.lock().unwrap().clone()
        }
    }

    /// An open player mid-play on page `scope`; the page closes when it drops.
    struct Clip {
        key: String,
        scope: u64,
        now: Arc<Mutex<Status>>,
        ops: Arc<Mutex<Vec<VideoOp>>>,
    }

    impl Clip {
        /// Drawn once, then playing.
        fn playing(scope: u64) -> Self {
            let clip = Self::attached(scope);
            clip.drawn();
            clip
        }

        /// Playing, on a handle no frame has drawn yet.
        fn attached(scope: u64) -> Self {
            let key = crate::scene::video::key(scope, "name:clip");
            loads().insert(key.clone(), Load::new());
            let now = Arc::new(Mutex::new(Status {
                paused: false,
                current_time: 4.0,
                duration: Some(10.0),
                ..Status::default()
            }));
            let ops = Arc::new(Mutex::new(Vec::new()));
            let player = Logged {
                now: now.clone(),
                ops: ops.clone(),
            };
            players().insert(
                key.clone(),
                Entry::new(
                    State::Ready(Box::new(player)),
                    "https://example.invalid/park.mp4".into(),
                    Instant::now(),
                ),
            );
            Self {
                key,
                scope,
                now,
                ops,
            }
        }

        fn seek(&self, to: f64) {
            command(&self.key, VideoOp::Seek(to)).unwrap();
        }

        /// The player's last seek lands.
        fn lands(&self) {
            let mut now = self.now.lock().unwrap();
            if let Some(time) = self.ops().iter().rev().find_map(|op| match op {
                VideoOp::Seek(time) => Some(*time),
                _ => None,
            }) {
                now.current_time = time;
            }
            now.seeking = false;
            now.ended = false;
        }

        fn live(&self, seekable: bool) {
            let mut now = self.now.lock().unwrap();
            now.duration = Some(f64::INFINITY);
            now.seekable = Some(seekable);
        }

        /// Whether it reads as seeking, and the seeks finished so far.
        fn seeks(&self) -> (bool, u64) {
            let (_, status) = status(&self.key).unwrap();
            (status.seeking, status.seeks.finished)
        }

        /// A frame of its page, at `at`, that does not draw it.
        fn out(&self, at: Instant) {
            out_of_view(&mut players(), Some(self.scope), &[], at);
        }

        /// A frame that draws it.
        fn drawn(&self) {
            touch(&mut players(), &self.key);
        }

        fn paused(&self) -> bool {
            self.now.lock().unwrap().paused
        }

        fn parked(&self) -> bool {
            status(&self.key).unwrap().1.parked
        }

        fn ops(&self) -> Vec<VideoOp> {
            self.ops.lock().unwrap().clone()
        }
    }

    impl Drop for Clip {
        fn drop(&mut self) {
            forget(self.scope);
        }
    }

    #[test]
    fn play_after_the_clip_finished_leaves_the_end_without_a_page_seek() {
        let clip = Clip::playing(7_800_015);
        {
            let mut now = clip.now.lock().unwrap();
            now.paused = true;
            now.ended = true;
            now.current_time = 9.999;
        }
        command(&clip.key, VideoOp::Play).unwrap();
        assert_eq!(clip.ops(), [VideoOp::Seek(0.0), VideoOp::Play]);
        for landed in [false, true] {
            if landed {
                clip.lands();
            }
            let (_, now) = status(&clip.key).unwrap();
            assert!(!now.paused && !now.ended && !now.seeking);
            assert_eq!(
                (now.current_time, now.seeks.finished, now.seeks.replays),
                (0.0, 0, 1)
            );
        }
    }

    #[test]
    fn play_after_seeking_to_the_end_counts_only_the_seek_that_landed() {
        for (scope, paused, looped) in [
            (7_800_016, true, false),
            (7_800_017, false, false),
            (7_800_018, true, true),
            (7_800_023, false, true),
        ] {
            let clip = Clip::playing(scope);
            clip.now.lock().unwrap().paused = paused;
            players().get_mut(&clip.key).unwrap().applied = Some(Settings {
                looped,
                ..Settings::default()
            });
            clip.seek(10.0);
            clip.lands();
            command(&clip.key, VideoOp::Play).unwrap();
            clip.lands();
            let (_, now) = status(&clip.key).unwrap();
            assert_eq!(
                clip.ops(),
                [VideoOp::Seek(10.0), VideoOp::Seek(0.0), VideoOp::Play]
            );
            assert_eq!(now.seeks.since(&Seeks::default()), &[10.0]);
            assert_eq!((now.current_time, now.seeks.replays), (0.0, 1));
            assert!(!now.paused && !now.ended && !now.seeking);
        }
    }

    #[test]
    fn play_restarts_on_the_last_frame_but_plays_on_from_earlier() {
        for (scope, time, landed, expected) in [
            (7_800_025, 9.97, true, 0.0),
            (7_800_026, 9.8, true, 9.8),
            (7_800_027, 9.97, false, 0.0),
            (7_800_028, 9.8, false, 9.8),
        ] {
            let clip = Clip::playing(scope);
            clip.now.lock().unwrap().paused = true;
            if landed {
                clip.seek(10.0);
                clip.lands();
                clip.now.lock().unwrap().current_time = time;
            } else {
                clip.seek(time);
            }
            command(&clip.key, VideoOp::Play).unwrap();
            if clip.now.lock().unwrap().seeking {
                clip.lands();
            }
            let (_, now) = status(&clip.key).unwrap();
            assert!(!now.paused);
            assert_eq!(now.current_time, expected, "at {time}, landed {landed}");
        }
    }

    #[test]
    fn a_play_that_overtakes_a_seek_to_the_end_reports_neither_seek() {
        let clip = Clip::playing(7_800_024);
        clip.seek(10.0);
        command(&clip.key, VideoOp::Play).unwrap();
        clip.lands();
        let (_, now) = status(&clip.key).unwrap();
        assert_eq!(now.current_time, 0.0);
        assert!(!now.paused && !now.ended && !now.seeking);
        assert_eq!(now.seeks.finished, 0);
    }

    #[test]
    fn play_follows_a_seek_away_from_the_end_even_while_the_clock_still_reads_the_end() {
        let clip = Clip::playing(7_800_019);
        clip.now.lock().unwrap().current_time = 10.0;
        clip.seek(3.0);
        command(&clip.key, VideoOp::Play).unwrap();
        assert_eq!(clip.seeks(), (true, 0));
        clip.lands();
        assert_eq!(clip.seeks(), (false, 1));
        assert_eq!(status(&clip.key).unwrap().1.current_time, 3.0);
        assert_eq!(clip.ops(), [VideoOp::Seek(3.0), VideoOp::Play]);
    }

    #[test]
    fn play_never_rewinds_a_live_stream_even_with_a_window() {
        for (scope, seekable) in [(7_800_020, true), (7_800_021, false)] {
            let clip = Clip::playing(scope);
            clip.live(seekable);
            clip.now.lock().unwrap().current_time = 10.0;
            command(&clip.key, VideoOp::Play).unwrap();
            assert!(status(&clip.key).unwrap().1.live);
            {
                let mut now = clip.now.lock().unwrap();
                now.duration = None;
                now.ended = true;
                now.paused = true;
            }
            players().get_mut(&clip.key).unwrap().unseen = Some(Instant::now() - PARK_AFTER);
            clip.drawn();
            assert_eq!(clip.ops(), [VideoOp::Play]);
        }
    }

    #[test]
    fn a_parked_play_restarts_both_qualities_when_drawn_again() {
        let clip = Clip::playing(7_800_022);
        let start = Instant::now();
        clip.out(start);
        clip.out(start + PARK_AFTER);
        clip.seek(10.0);
        clip.lands();
        let ops = Arc::new(Mutex::new(Vec::new()));
        players().get_mut(&clip.key).unwrap().switch = Some(Switch {
            label: None,
            url: "other.mp4".into(),
            asked: start,
            player: Some(Box::new(Logged {
                now: Arc::new(Mutex::new(Status::default())),
                ops: ops.clone(),
            })),
            target: 10.0,
            started: false,
            seen: None,
            settings: Settings::default(),
        });
        command(&clip.key, VideoOp::Play).unwrap();
        assert!(clip.paused() && clip.parked());
        assert!(ops.lock().unwrap().is_empty());
        clip.drawn();
        assert_eq!(
            clip.ops(),
            [
                VideoOp::Pause,
                VideoOp::Seek(10.0),
                VideoOp::Seek(0.0),
                VideoOp::Play
            ]
        );
        assert_eq!(*ops.lock().unwrap(), [VideoOp::Seek(0.0)]);
    }

    #[test]
    fn every_finished_seek_counts_and_an_overtaken_one_does_not() {
        let clip = Clip::playing(7_800_009);
        assert_eq!(clip.seeks(), (false, 0));
        clip.seek(1.0);
        assert_eq!(clip.seeks(), (true, 0));
        clip.seek(2.0);
        clip.lands();
        assert_eq!(clip.seeks(), (false, 1), "the last of two in flight");
        assert_eq!(clip.seeks(), (false, 1), "told once");
        // Both begin and end between two reports.
        clip.seek(3.0);
        clip.lands();
        clip.seek(4.0);
        clip.lands();
        assert_eq!(clip.seeks(), (false, 3));
    }

    #[test]
    fn the_clock_reads_where_a_seek_goes_until_it_lands_or_ends() {
        let clip = Clip::playing(7_800_029);
        let time = || status(&clip.key).unwrap().1.current_time;
        clip.seek(8.0);
        assert_eq!((time(), clip.now.lock().unwrap().current_time), (8.0, 4.0));
        clip.seek(99.0);
        assert_eq!(time(), 10.0, "no further than its end");
        clip.now.lock().unwrap().error = Some(VideoError::new("VIDEO_NETWORK", "gone"));
        assert_eq!((time(), clip.seeks()), (4.0, (false, 0)));
    }

    #[test]
    fn a_paused_clip_sought_to_its_end_has_ended_until_it_leaves() {
        let clip = Clip::playing(7_800_030);
        let ended = || status(&clip.key).unwrap().1.ended;
        clip.seek(10.0);
        clip.lands();
        assert!(!ended(), "playing, its player says when");
        clip.now.lock().unwrap().paused = true;
        assert!(ended());
        clip.now.lock().unwrap().ended = true;
        assert!(ended(), "its player says so later: nothing new");
        clip.seek(10.0);
        assert!(!ended(), "on its way");
        clip.lands();
        assert!(ended());
        players().get_mut(&clip.key).unwrap().applied = Some(Settings {
            looped: true,
            ..Settings::default()
        });
        clip.now.lock().unwrap().ended = true;
        assert!(!ended(), "a loop has no end");
        players().get_mut(&clip.key).unwrap().applied = None;
        clip.seek(3.0);
        clip.lands();
        assert!(!ended());
    }

    #[test]
    fn a_failed_player_answers_a_seek_with_its_error() {
        let clip = Clip::playing(7_800_031);
        clip.now.lock().unwrap().error = Some(VideoError::new("VIDEO_DECODE", "broken"));
        let refused = command(&clip.key, VideoOp::Seek(1.0)).unwrap_err();
        assert_eq!(refused.code, "VIDEO_DECODE");
        assert!(clip.ops().is_empty());
        assert_eq!(clip.seeks(), (false, 0));
    }

    #[test]
    fn a_video_that_cannot_seek_stays_so_until_it_is_loaded_anew() {
        let clip = Clip::playing(7_800_032);
        let can = || status(&clip.key).unwrap().1.seekable;
        assert_eq!(can(), Some(true), "until the player knows");
        clip.now.lock().unwrap().seekable = Some(false);
        assert_eq!(can(), Some(false));
        clip.now.lock().unwrap().seekable = None;
        assert_eq!(can(), Some(false), "a stall or a reopened player");
        for state in [
            State::Opening,
            State::Failed(VideoError::new("VIDEO_NETWORK", "gone")),
        ] {
            let opening = matches!(state, State::Opening);
            players().get_mut(&clip.key).unwrap().state = state;
            assert_eq!(can(), Some(false));
            let refused = command(&clip.key, VideoOp::Seek(1.0)).unwrap_err();
            let code = if opening {
                "VIDEO_NO_SEEK"
            } else {
                "VIDEO_NETWORK"
            };
            assert_eq!(refused.code, code);
        }
        loads().insert(clip.key.clone(), Load::new());
        assert_eq!(can(), Some(true));
    }

    #[test]
    fn a_seek_the_page_did_not_ask_for_stays_unseen() {
        let clip = Clip::playing(7_800_010);
        let mut open = players();
        let State::Ready(player) = &mut open.get_mut(&clip.key).unwrap().state else {
            unreachable!()
        };
        player.command(&VideoOp::Seek(0.0)).unwrap();
        drop(open);
        assert_eq!(clip.seeks(), (false, 0));
        clip.lands();
        assert_eq!(clip.seeks(), (false, 0));
    }

    #[test]
    fn a_video_that_cannot_seek_refuses_it_and_goes_on() {
        let clip = Clip::playing(7_800_012);
        clip.now.lock().unwrap().seekable = Some(false);
        assert_eq!(
            media_key(&clip.key, "MediaRewind", false),
            MediaKeyOutcome::NoSuchCommand
        );
        clip.live(false);
        let ops = clip.ops();
        let refused = command(&clip.key, VideoOp::Seek(1.0)).unwrap_err();
        assert_eq!(refused.code, "VIDEO_NO_SEEK");
        assert_eq!(
            media_key(&clip.key, "MediaFastForward", false),
            MediaKeyOutcome::NoSuchCommand
        );
        assert_eq!((clip.seeks(), clip.ops()), ((false, 0), ops));
        assert!(!clip.paused());
    }

    #[test]
    fn a_player_on_its_way_back_reads_as_where_it_was() {
        let clip = Clip::playing(7_800_013);
        let with = |change: &dyn Fn(&mut Entry)| {
            change(players().get_mut(&clip.key).unwrap());
            status(&clip.key).unwrap().1.current_time
        };
        let ready = with(&|_| {});
        clip.now.lock().unwrap().seeking = true;
        assert_eq!(with(&|entry| entry.returning = Some(7.0)), 7.0);
        clip.lands();
        assert_eq!(with(&|_| {}), ready, "there: its own clock");
        assert_eq!(clip.seeks(), (false, 0));
        let opening = with(&|entry| {
            entry.state = State::Opening;
            entry.pending = vec![VideoOp::Seek(7.0), VideoOp::Play];
        });
        assert_eq!(opening, 7.0);
    }

    #[test]
    fn a_seek_a_live_stream_took_while_it_opened_ends_unfinished() {
        let clip = Clip::playing(7_800_014);
        clip.seek(1.0);
        assert_eq!(clip.seeks(), (true, 0));
        assert!(switch_waits_for_seek(&clip.now.lock().unwrap()));
        clip.live(false);
        assert!(!switch_waits_for_seek(&clip.now.lock().unwrap()));
        assert_eq!(clip.seeks(), (false, 0));
        assert!(command(&clip.key, VideoOp::Seek(2.0)).is_err());
        assert_eq!(clip.seeks(), (false, 0));
    }

    #[test]
    fn a_seek_waits_for_its_player_and_ends_unfinished_when_it_fails() {
        let clip = Clip::playing(7_800_011);
        let set = |state| players().get_mut(&clip.key).unwrap().state = state;
        set(State::Opening);
        clip.seek(1.0);
        assert_eq!(clip.seeks(), (true, 0));
        set(State::Failed(VideoError::new("VIDEO_NETWORK", "gone")));
        assert_eq!(clip.seeks(), (false, 0));
        assert!(command(&clip.key, VideoOp::Seek(2.0)).is_err());
        assert_eq!(clip.seeks(), (false, 0), "a refused seek never began");
    }

    #[test]
    fn a_playing_video_out_of_view_parks_silent_on_its_frame() {
        let clip = Clip::playing(7_800_001);
        let start = Instant::now();
        clip.out(start);
        assert!(!clip.paused(), "a frame out is not yet a park");
        clip.out(start + PARK_AFTER);
        assert!(clip.paused());
        let (_, status) = status(&clip.key).unwrap();
        assert!(status.paused && status.parked);
        let players = players();
        let entry = &players[&clip.key];
        assert!(!entry.audible && !entry_audible(&clip.key, entry, None));
    }

    #[test]
    fn a_parked_video_drawn_again_plays_on_from_where_it_stopped() {
        let clip = Clip::playing(7_800_002);
        let start = Instant::now();
        clip.out(start);
        clip.out(start + PARK_AFTER);
        // A play asked while out of view waits for the box.
        command(&clip.key, VideoOp::Play).unwrap();
        assert!(clip.paused() && clip.parked());
        clip.drawn();
        let (_, status) = status(&clip.key).unwrap();
        assert!(!status.paused && !status.parked);
        // No seek: it plays on from where the park paused it.
        assert_eq!(clip.ops(), [VideoOp::Pause, VideoOp::Play]);
    }

    #[test]
    fn a_video_the_page_paused_stays_paused_when_drawn_again() {
        let start = Instant::now();
        let paused_first = Clip::playing(7_800_003);
        command(&paused_first.key, VideoOp::Pause).unwrap();
        paused_first.out(start);
        paused_first.out(start + PARK_AFTER);
        assert!(!paused_first.parked());
        paused_first.drawn();
        assert!(paused_first.paused());
        assert_eq!(paused_first.ops(), [VideoOp::Pause]);

        // Paused while parked: the page's pause outlasts the park.
        let paused_out = Clip::playing(7_800_004);
        paused_out.out(start);
        paused_out.out(start + PARK_AFTER);
        command(&paused_out.key, VideoOp::Pause).unwrap();
        paused_out.drawn();
        assert!(paused_out.paused() && !paused_out.parked());
        assert_eq!(paused_out.ops(), [VideoOp::Pause, VideoOp::Pause]);
    }

    #[test]
    fn a_box_flickering_across_its_clip_edge_never_parks() {
        let clip = Clip::playing(7_800_005);
        let start = Instant::now();
        // Out three frames of four, at 60 Hz: never out for PARK_AFTER.
        for frame in 0..40u32 {
            if frame % 4 == 3 {
                clip.drawn();
            } else {
                clip.out(start + Duration::from_millis(16) * frame);
            }
        }
        assert!(clip.ops().is_empty() && !clip.paused());
    }

    #[test]
    fn a_player_never_drawn_does_not_park() {
        let clip = Clip::attached(7_800_007);
        let start = Instant::now();
        clip.out(start);
        clip.out(start + PARK_AFTER);
        assert!(!clip.paused() && !clip.parked());
        assert!(clip.ops().is_empty());
        // Once drawn, leaving the view parks it.
        clip.drawn();
        clip.out(start + PARK_AFTER * 2);
        clip.out(start + PARK_AFTER * 3);
        assert!(clip.paused() && clip.parked());
    }

    #[test]
    fn a_page_shown_again_with_its_video_scrolled_away_shows_it_parked() {
        let clip = Clip::playing(7_800_006);
        clip.out(Instant::now());
        set_hidden(clip.scope, true);
        set_hidden(clip.scope, false);
        assert!(clip.paused() && clip.parked());
        clip.drawn();
        assert!(!clip.paused());
    }

    #[test]
    fn a_hidden_pages_or_parked_video_declines_media_keys() {
        let clip = Clip::playing(7_800_008);
        assert_eq!(
            media_key(&clip.key, "MediaPlayPause", false),
            MediaKeyOutcome::Taken
        );
        assert!(clip.paused());
        command(&clip.key, VideoOp::Play).unwrap();
        let ops = clip.ops();
        assert_eq!(
            media_key(&clip.key, "MediaTrackNext", false),
            MediaKeyOutcome::NoSuchCommand,
            "a shown video has no next track: the key is spent, not passed on"
        );
        assert_eq!(clip.ops(), ops);

        set_hidden(clip.scope, true);
        let ops = clip.ops();
        assert_eq!(
            media_key(&clip.key, "MediaPlayPause", false),
            MediaKeyOutcome::Away,
            "a hidden page's video leaves the key to what can be heard"
        );
        assert_eq!(clip.ops(), ops);
        set_hidden(clip.scope, false);
        assert!(!clip.paused());

        let start = Instant::now();
        clip.out(start);
        clip.out(start + PARK_AFTER);
        assert!(clip.parked());
        assert_eq!(
            media_key(&clip.key, "MediaPlayPause", false),
            MediaKeyOutcome::Away
        );
        assert!(clip.parked(), "the declined key leaves the park as it was");
    }
}

#[cfg(test)]
mod media_key_tests {
    use super::media_seek;

    #[test]
    fn a_held_seek_key_steps_from_its_last_target_once_per_interval() {
        let key = "media-key-test/hero";
        assert_eq!(media_seek(key, 30.0, 90.0, true, false), Some(40.0));
        assert_eq!(
            media_seek(key, 30.0, 90.0, true, true),
            None,
            "a repeat within the interval waits"
        );
        std::thread::sleep(super::MEDIA_SEEK_INTERVAL);
        assert_eq!(
            media_seek(key, 30.0, 90.0, true, true),
            Some(50.0),
            "from the last target, not the stale position"
        );
        assert_eq!(
            media_seek(key, 85.0, 90.0, true, false),
            Some(90.0),
            "a press starts again from the position and stops at the end"
        );
        assert_eq!(media_seek(key, 4.0, 90.0, false, false), Some(0.0));
    }
}
