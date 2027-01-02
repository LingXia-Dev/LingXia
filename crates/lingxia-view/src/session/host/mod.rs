//! One page hosted on a [`PlatformAdapter`]. The host owns the View worker job
//! queue, the frame pump (environment, prepare, present, presented effects),
//! dispatch, images, the Logic bridge, recovery and caret timing. Adapters call
//! the public methods on their main thread unless a method says otherwise.
use super::ViewSession;
use super::image_requests::ImageRequests;
use super::lifecycle::{
    CommitTicket, ConnectionTicket, FailureKind, Lifecycle, PageTicket, Recovery, Retry,
};
use crate::interaction::frame::PresentedFrame;
use crate::interaction::view::{AccessibilityAction, HeldKey, Key, Pointer, ViewInteraction};
use crate::platform::{ClipboardContent, ClipboardDone, FrameEnvironment, PlatformAdapter};
use crate::semantics::projection::Projection;
use crate::{ImageSource, ViewPageId};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Builds [`Main::build_time`] looks back over: a quarter second at 60 Hz.
const RECENT_BUILDS: usize = 16;

mod bridge;
mod clipboard;
mod clock;
pub(crate) mod decode;
mod dispatch;
mod drag;
mod edits;
mod environment;
mod fetch;
mod fonts;
mod frame_stats;
pub(crate) mod glass;
mod glide;
mod held;
#[cfg(feature = "hot-swap")]
mod hot_swap;
mod reorder;
mod select_scroll;
#[cfg(feature = "hot-swap")]
pub use hot_swap::{SwapReporter, set_swap_reporter};
mod autoclose;
mod images;
mod interest;
mod panics;
mod problems;
mod pump;
pub use pump::FRAME_GAP;
#[cfg(feature = "audio")]
mod audio;
mod reveal;
mod snap;
mod telemetry;
mod text_menu;
mod timers;
mod video;
mod virtual_rows;
mod webview;
mod worker;

/// Largest input-method request [`ViewHost::input`] accepts, in bytes.
pub use super::input_protocol::MAX_REQUEST_BYTES as MAX_INPUT_REQUEST_BYTES;
pub use super::input_protocol::{MAX_PASTE_REQUEST_BYTES, paste_request};
pub use bridge::BridgeUpdate;
pub(crate) use frame_stats::SPARK as HUD_SPARK;
pub use reveal::{BLANK_TOLERANCE, BUSY_HOLD, FIRST_FRAME_WATCHDOG, REVEAL_DEADLINE};
pub use telemetry::TransitionEvent;
pub use text_menu::{MenuAction, MenuTarget, TextMenu};
#[cfg(test)]
pub(crate) use worker::NAVIGATION_HOLD;
pub use worker::ViewWorker;

const BOOTSTRAP: Duration = Duration::from_secs(5);
const CARET_BLINK: Duration = Duration::from_millis(500);
/// How long a real press may take to reach the page after the host sent it.
const PRESS_GRACE: Duration = Duration::from_millis(300);
/// The same failure this many times in a row stops rendering until a retry or a new size: a
/// deterministic error would otherwise re-render and fail at frame rate.
const STALL_AFTER: u32 = 3;

fn failure_answer(failure: &Failure) -> String {
    if failure.retained {
        format!(
            "E_PAGE_FAILED: the page stopped rendering: {}",
            failure.error
        )
    } else {
        format!(
            "E_PAGE_FAILED: the page failed before its first frame: {}",
            failure.error
        )
    }
}

/// The surface size and look a page stalled under: appearance dark, high contrast.
type Stall = (u16, u16, bool, bool);

fn stall_key(environment: &FrameEnvironment) -> Stall {
    (
        environment.width,
        environment.height,
        environment.value.appearance == crate::protocol::env::Appearance::Dark,
        environment.value.high_contrast == Some(true),
    )
}

/// A presented frame as the adapter sees it.
pub struct FrameSnapshot {
    pub generation: CommitTicket,
    /// Device pixels.
    pub width: u16,
    pub height: u16,
    pub scale: f32,
    pub loaded_images: usize,
    pub frame: Arc<PresentedFrame>,
    pub images: Vec<ImageSource>,
    /// Each source's decode size in this frame.
    pub image_buckets: std::collections::HashMap<String, crate::scene::image::Bucket>,
    pub metrics: crate::session::metrics::FrameMetrics,
    /// The Logic state revision the frame was built from.
    pub data_revision: u64,
    /// How many platform focus, blur and edit requests the frame was built after.
    pub input_serial: u64,
    pub feedback: crate::interaction::chrome::FeedbackStyle,
    /// Whether this frame would paint a caret in the blink's on phase.
    caret_paints: bool,
    /// The presenter's own counters, reported with the metrics.
    counters: serde_json::Map<String, serde_json::Value>,
    /// Where `page frame` finds the page's WebGPU stats, which change between frames.
    #[cfg(feature = "gpu")]
    gpu_scope: u64,
    /// The warning for a render in this frame that finished past its budget.
    overrun: Option<String>,
    /// `onFrame` runs of this frame that overran their budget.
    canvas_overruns: u32,
    adaptive_glass: bool,
    /// The host bar's material is glass the bar's budget may lower.
    adaptive_bar_glass: bool,
    /// The frame took a step of a still page's canvas frames.
    canvas_stepped: bool,
    /// A `toImage` waits: a frame after this delay looks again.
    picture_poll: Option<std::time::Duration>,
    /// A page without Logic changed in this frame (local state, or a drawing): `Some(dirty)`
    /// asks the next frame, as a Logic page's bridge update does.
    followup: Option<bool>,
    json: std::sync::OnceLock<String>,
}

impl FrameSnapshot {
    /// `{nodes, generation, images, metrics, feedback}`, serialized on first use: most frames
    /// are never read as text.
    /// The metrics as reported, with the presenter's own counters.
    pub fn reported(&self) -> serde_json::Value {
        let mut reported = serde_json::to_value(&self.metrics).unwrap_or_default();
        if let Some(reported) = reported.as_object_mut() {
            reported.extend(self.counters.clone());
        }
        reported
    }

    pub fn json(&self) -> &str {
        self.json.get_or_init(|| {
            let nodes = serde_json::to_string(&self.frame.nodes).unwrap_or_else(|_| "[]".into());
            let rest = serde_json::json!({
                "generation": self.generation,
                "images": self.images,
                "metrics": self.reported(),
                "feedback": self.feedback,
            })
            .to_string();
            format!("{{\"nodes\":{nodes},{}", &rest[1..])
        })
    }
}

pub use crate::renderer::DrawStats;

/// How one presented frame was produced, for diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameTiming {
    pub rebuild: bool,
    pub caret_visible: bool,
    /// Scheduling to the worker starting the frame.
    pub queue_us: u64,
    pub worker_us: u64,
    /// Prepared to vsync.
    pub wait_us: u64,
    /// Vsync to the end of the presented frame's main-thread work; a deferred frame's includes
    /// its wait for the adapter to show it.
    pub main_us: u64,
    /// The main thread's own work in that span: the vsync handler and the presented frame.
    pub main_work_us: u64,
    /// An adapter that draws off the worker: scene, encode, submit and present µs.
    pub gpu_us: [u64; 4],
    /// Completed while the window held presents: it never reached the screen.
    pub held: bool,
}

/// Which host message recovery chrome shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryMessage {
    /// The bundle needs a newer runtime.
    UpdateRequired,
    /// The page's isolate was interrupted.
    SessionFailed,
    /// An update failed over a still-presented frame.
    UpdateFailed,
    /// Nothing could be presented.
    DisplayFailed,
    /// Logic has not sent the first state yet; the page may still arrive.
    SlowLoad,
}

impl RecoveryMessage {
    /// The index of the platforms' recovery message strings.
    pub fn code(self) -> i32 {
        match self {
            RecoveryMessage::UpdateRequired => 0,
            RecoveryMessage::SessionFailed => 1,
            RecoveryMessage::UpdateFailed => 2,
            RecoveryMessage::DisplayFailed => 3,
            RecoveryMessage::SlowLoad => 4,
        }
    }
}

/// The recovery button; it calls [`ViewHost::retry`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryAction {
    Retry,
    Reload,
    /// Close the panel and wait for the page as long again.
    Wait,
}

impl RecoveryAction {
    /// The index of the platforms' recovery action strings; -1 for none.
    pub fn code(action: Option<RecoveryAction>) -> i32 {
        match action {
            None => -1,
            Some(RecoveryAction::Retry) => 0,
            Some(RecoveryAction::Reload) => 1,
            Some(RecoveryAction::Wait) => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub error: String,
    pub recovery: Recovery,
    pub message: RecoveryMessage,
    pub action: Option<RecoveryAction>,
    /// A presented frame stays under the chrome.
    pub retained: bool,
    /// The error itself, shown under the message where failures are loud (a dev build or a host
    /// under automation); `None` in a release build, whose panel never shows it.
    pub detail: Option<String>,
}

impl Failure {
    /// Recovery chrome covers the whole page: nothing was presented, or what was is an
    /// interrupted page that no longer takes input and must not pass for a live one.
    pub fn covers_page(&self) -> bool {
        !self.retained
            || matches!(
                self.message,
                RecoveryMessage::SessionFailed | RecoveryMessage::SlowLoad
            )
    }

    fn new(error: String, recovery: Recovery, retained: bool) -> Self {
        let message = match recovery.kind {
            _ if recovery.retry == Retry::Wait => RecoveryMessage::SlowLoad,
            FailureKind::Compatibility => RecoveryMessage::UpdateRequired,
            FailureKind::Session => RecoveryMessage::SessionFailed,
            FailureKind::Candidate if retained => RecoveryMessage::UpdateFailed,
            FailureKind::Candidate => RecoveryMessage::DisplayFailed,
        };
        let action = (recovery.kind != FailureKind::Compatibility && recovery.retry != Retry::None)
            .then_some(match recovery {
                Recovery {
                    retry: Retry::Wait, ..
                } => RecoveryAction::Wait,
                Recovery {
                    kind: FailureKind::Session,
                    ..
                } => RecoveryAction::Reload,
                _ => RecoveryAction::Retry,
            });
        Self {
            error,
            recovery,
            message,
            action,
            retained,
            detail: None,
        }
    }
}

/// The focused editor's text state, reported by the input method.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaretState {
    pub text: String,
    pub anchor: i32,
    pub focus: i32,
    pub composition: (i32, i32),
}

/// One blink phase; unchanged text across presentations does not restart it.
#[derive(Default)]
struct Caret {
    running: bool,
    hidden: bool,
    state: Option<CaretState>,
    timer: u64,
}

impl Caret {
    /// Returns whether to repaint now and the timer to start.
    fn update(&mut self, eligible: bool, state: CaretState) -> (bool, Option<u64>) {
        let changed = self.state.as_ref() != Some(&state);
        let running = eligible && state.anchor == state.focus;
        self.state = Some(state);
        if running == self.running && !changed {
            return (false, None);
        }
        self.timer += 1;
        self.running = running;
        let repaint = std::mem::take(&mut self.hidden);
        (repaint, running.then_some(self.timer))
    }

    fn stop(&mut self) {
        self.timer += 1;
        self.running = false;
        self.hidden = false;
        self.state = None;
    }
}

pub struct ViewHost<A: PlatformAdapter> {
    inner: Arc<Inner<A>>,
}

/// Hands Logic's state and messages to one host from any thread; see [`ViewHost::logic_port`].
#[derive(Clone)]
pub struct LogicPort(Arc<dyn Fn(ConnectionTicket, FromLogic) -> bool + Send + Sync>);

enum FromLogic {
    State(crate::session::state::StateWrite),
    Message(crate::session::logic::ToView),
}

impl LogicPort {
    /// False once the page is gone.
    pub fn write_state(
        &self,
        connection: ConnectionTicket,
        write: crate::session::state::StateWrite,
    ) -> bool {
        (self.0)(connection, FromLogic::State(write))
    }

    /// False once the page is gone.
    pub fn deliver(
        &self,
        connection: ConnectionTicket,
        message: crate::session::logic::ToView,
    ) -> bool {
        (self.0)(connection, FromLogic::Message(message))
    }
}

/// Marks from any thread that the page's presented frame is no longer its own; see
/// [`ViewHost::stale_mark`].
#[derive(Clone)]
pub struct StaleMark(Arc<std::sync::atomic::AtomicBool>);

impl StaleMark {
    pub fn set(&self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// A host handle that does not keep the page alive, e.g. for an adapter's
/// completion callbacks.
pub struct WeakViewHost<A: PlatformAdapter> {
    inner: std::sync::Weak<Inner<A>>,
}

impl<A: PlatformAdapter> Clone for WeakViewHost<A> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<A: PlatformAdapter> WeakViewHost<A> {
    pub fn upgrade(&self) -> Option<ViewHost<A>> {
        self.inner.upgrade().map(|inner| ViewHost { inner })
    }

    /// Raster thread: runs `draw`, which reports the deferred frame `generation` itself. One
    /// that panics is reported dropped, or the page would wait for it and never draw again.
    pub fn draw_deferred(&self, generation: CommitTicket, draw: impl FnOnce(&Self)) {
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(self)));
        if let Err(panic) = drawn {
            panics::describe(panic);
            if let Some(host) = self.upgrade() {
                host.deferred_presented(generation, false);
            }
        }
    }
}

impl<A: PlatformAdapter> Clone for ViewHost<A> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

struct Inner<A: PlatformAdapter> {
    adapter: A,
    sensors: Mutex<std::sync::Weak<Mutex<super::sensors::Link>>>,
    worker: Arc<ViewWorker>,
    lifecycle: Lifecycle,
    logic: bool,
    /// An automation request has reached this page: its handler failures are loud from then
    /// on. Only a build with automation, or a dev session, can send one.
    automation_attached: std::sync::atomic::AtomicBool,
    /// Worker only: this page's context in the worker's isolate.
    page: Mutex<Option<ViewPageId>>,
    /// Worker only: the connection whose state the session holds, which lags the lifecycle's
    /// until the worker runs the connect.
    session_connection: std::sync::atomic::AtomicU64,
    /// Input resolved on the presented frame, oldest first; every worker frame runs it before
    /// it renders.
    input: Mutex<std::collections::VecDeque<dispatch::Queued<A>>>,
    /// The newest input-method request that ran on the worker, by its number in `requests_sent`.
    requests_ran: std::sync::atomic::AtomicU64,
    /// Set off the main thread when a park or reload is requested; the request itself runs later.
    stale: StaleMark,
    /// The View timers' stopwatch and wake; the worker reads it around every job.
    timers: Mutex<timers::Timers>,
    main: Mutex<Main<A::Frame>>,
}

/// Test-only frozen/stepped animation clock; monotonic even across unfreeze.
#[derive(Default)]
struct MotionClock {
    frozen: Option<Duration>,
    high_water: Duration,
}

/// Main-thread state. Never held while calling the adapter.
struct Main<F> {
    source: String,
    interaction: ViewInteraction,
    images: ImageRequests,
    /// `@font-face` fetches in flight, by token.
    fonts: std::collections::HashMap<u64, super::fonts::FontFace>,
    next_font: u64,
    /// Page `fetch`es in flight: the page and its fetch id, by token.
    fetches: std::collections::HashMap<u64, (PageTicket, u32)>,
    next_fetch: u64,
    /// When the players' states were last turned into events.
    video_flushed: Option<Duration>,
    /// The page was told that it cannot show its videos.
    videos_unshown: bool,
    /// When playback time last reached the page, and the scroll revision seen then.
    video_time_flushed: Option<Duration>,
    video_scroll_revision: u64,
    webviews: webview::WebViewState,
    environment: Option<FrameEnvironment>,
    /// The environment of the last frame the target accepted; cleared when the target changes.
    presented_environment: Option<FrameEnvironment>,
    /// When a frame in a new appearance was asked for, until one presents.
    appearance_asked: Option<Duration>,
    /// Test-controlled monotonic clock for stepping animations deterministically.
    motion_clock: MotionClock,
    host_environment: environment::HostEnvironment,
    snapshot: Option<Arc<FrameSnapshot>>,
    /// State acknowledgements held until a frame built from their revision is queued to present.
    acks: Vec<(ConnectionTicket, u64)>,
    prepared: Option<pump::Prepared<F>>,
    /// A frame handed to the adapter that is not on screen yet.
    deferred: Option<pump::Deferred>,
    /// The frame the worker is preparing; a completion of any other is stale.
    in_flight: Option<pump::Flight>,
    /// A finished flight's result is being stored: a frame started meanwhile would queue
    /// behind it uncounted. `landing.1` records a start that was held back.
    landing: (bool, bool),
    #[cfg(test)]
    ahead_refusals: u32,
    next_flight: u64,
    /// The last flight started when the shown failure was recorded: a frame from it or
    /// earlier (a press's own) can present after the failure and is not recovery.
    failure_flight: u64,
    /// The first flight that can show what a failed handler left: showing it is no recovery.
    failure_left: Option<u64>,
    /// The shown failure came while the page was hidden: a platform makes the view its panel
    /// sits on only to show the page, so it is handed over again at the first show.
    recovery_owed: bool,
    /// The flight of the last presented frame, and of the last whose animation state the
    /// session acknowledged.
    presented_flight: u64,
    acked_flight: u64,
    /// The timeline's next wakeup was left to a frame then on its way.
    wake_missed: bool,
    /// Input-method requests on the worker; their View changes land when they return.
    inputs_in_flight: u32,
    /// How many input-method requests went to the worker.
    requests_sent: u64,
    /// Cuts whose text the clipboard does not have yet, by id.
    cuts: std::collections::HashMap<u32, dispatch::Asked>,
    /// The session's `text_changes` as of the newest reply, and of the last one the platform took.
    text_changes: u64,
    told_changes: u64,
    /// The newest input request serial the platform has a reply for.
    replied_input: u64,
    /// A request already sent when the platform changed editors still names the old one.
    reconciled: u64,
    /// Bumped per queued input: a frame started before the latest one misses it.
    input_seq: u64,
    /// A frame prepared ahead that finished before the frame under it presented.
    next_prepared: Option<pump::Prepared<F>>,
    /// Host time of the last vsync and the display interval estimate.
    last_vsync: Option<Duration>,
    vsync_interval: Duration,
    /// The refresh interval the platform last reported with a display frame; measured gaps
    /// between frames never set it.
    reported_refresh: Option<Duration>,
    /// A covered window's next frame tick is posted.
    covered_tick: bool,
    /// The platform's timing for the display frame being served: `(shows at, interval)`.
    display: Option<(Duration, Duration)>,
    /// When a frame was first asked for since the last request took the demand.
    demand_at: Option<Duration>,
    /// When the page last became visible; a frame asked for while hidden is not owed before.
    shown_at: Duration,
    /// When the window last stopped, started, or became covered or uncovered: a frame owed
    /// across it (a drawable acquire stalled by occlusion) is not a frame gap.
    window_changed_at: Option<Duration>,
    /// The frame-statistics HUD is drawn over the page.
    hud: bool,
    /// Dev sessions: the project's type errors, drawn as a banner over the page until fixed.
    problems: Option<String>,
    /// When a press last copied the banner's report, which the banner confirms for a moment.
    problems_copied_at: Option<Duration>,
    /// A press that began on the banner: the page sees none of it.
    banner_press: bool,
    /// Dev sessions: why the last save could not swap in, drawn with `problems` until a module
    /// swaps or loads.
    swap_failure: Option<String>,
    /// The last generation [`ViewHost::set_chrome_snapshot`] handed out.
    chrome_generation: u64,
    /// `measureFrames` windows a View step asked for: `(token, milliseconds)`.
    frame_measures: Vec<(u64, u64)>,
    /// Element ids the View asked to reveal, each with the frame that must show first.
    reveals: Vec<(u64, String, bool)>,
    /// A handler's `haptics()` pulse that the frame it caused carries.
    haptic_due: Option<crate::interaction::view::HapticKind>,
    /// The frame just prepared changed a box some `onLayout` reads.
    boxes_due: bool,
    /// The frame just prepared moved an `onVisibleChange` child short of a report.
    visible_unsettled: bool,
    /// An `onPointer` move or hover is with the View; the newest one after it waits here.
    pointer_busy: bool,
    /// Waiting `move`s of pointer, pinch and wheel streams, oldest first.
    pointer_held: Vec<dispatch::InputReport>,
    /// Queued activations whose result has not come back; automation waits for them.
    activating: u32,
    /// Input waiting behind a key the page took.
    key_hold: held::KeyHold,
    /// Automation `action`/`data` calls by id; `Some` once answered.
    automation_calls: std::collections::BTreeMap<u64, Option<Result<serde_json::Value, String>>>,
    /// An answered call settles once a frame started after its answer was seen presents.
    settle_after: std::collections::HashMap<u64, u64>,
    next_automation_call: u64,
    /// Pointer inputs the page accepted, counted for a real press to wait on.
    pointer_seq: u64,
    /// A queued press can leave the page idle between its down and its up.
    release_seq: u64,
    /// `settle` calls waiting for input past their seq: that seq and when they began.
    settle_inputs: std::collections::HashMap<u64, (u64, Duration)>,
    /// A test's `advanceFrames`: its call, the steps left and each step's length in ms.
    frame_steps: Option<(u64, u32, f64)>,
    /// The automation act being delivered; the first activation it starts reports to it.
    act_call: Option<(u64, String)>,
    /// The act in progress is a `fill`: its edit sets an unfocused editor's text in the core.
    act_fill: bool,
    /// The last reconciled frame held a field the system can fill.
    autofillable: bool,
    virtual_rows: virtual_rows::VirtualRows,
    snaps: snap::Snaps,
    clock: clock::Clock,
    drags: drag::Drags,
    /// The host steps an `onReorder` lift, drop or return.
    reorder_stepping: bool,
    /// The host steps the edge scroll of a held selection end.
    select_scroll_stepping: bool,
    /// User activations reported dropped, and clicks that ran a callback, for frame metrics.
    dropped_activations: u64,
    activations: u64,
    /// The host chrome last pushed to the adapter.
    chrome: Option<crate::platform::HostChrome>,
    /// The environment the frame loop last derived `chrome` from; the same one derives it again.
    chrome_from: Option<FrameEnvironment>,
    /// A frame was declined while others still held the presenter's targets; presenting
    /// one frees a target, so the next vsync retries.
    declined: bool,
    /// Consecutive refusals of a frame that had a newer one prepared behind it.
    stale_declines: u32,
    /// Consecutive declines retried on their own; a presented frame resets it.
    declined_retries: u32,
    /// Consecutive frames the target refused to show. Past [`pump::REFUSED_PRESENTS`] the host
    /// tries only now and then: a suspended surface refuses every frame until it returns.
    refused_presents: u32,
    /// The next try of a refused frame waits out its pause; there is never a second one.
    refused_waits: bool,
    /// The presenter keeps only its newest frame; nothing is prepared ahead any more.
    single_target: bool,
    /// A pointer is pressed on the page.
    pointer_down: bool,
    /// The worker times of the latest frames built, newest last.
    recent_builds: std::collections::VecDeque<Duration>,
    #[cfg(test)]
    no_frames_ahead: bool,
    /// How many of the next frames panic while they are prepared.
    #[cfg(test)]
    prepare_panics: u32,
    /// How many of the next queued inputs panic while they run.
    #[cfg(test)]
    input_panics: u32,
    /// A fake presenter's modelled build time, which the worker clock does not see.
    #[cfg(test)]
    modelled_build: Option<Duration>,
    failure: Option<Failure>,
    /// How many times in a row the current failure's error repeated.
    failure_repeats: u32,
    /// The panel's action ran: the next failure shows again, its button live.
    retried: bool,
    /// Frames in a row dropped because preparing them panicked.
    panics: u32,
    /// Where rendering stalled after repeated failures; another size or look renders again.
    stalled_at: Option<Stall>,
    styled_press: Option<String>,
    styled_hover: Option<String>,
    glass_lights: glass::Lights,
    /// Where a mouse lights the glass, in logical pixels.
    glass_pointer: Option<[f32; 2]>,
    /// The press that lights the glass it is on.
    glass_press: Option<glass::Press>,
    glass_cell: glass::Cell,
    solid_by_size: Vec<usize>,
    glass_watch: glass::Watch,
    /// Whether the last frame responds to pointer light.
    has_liquid_glass: bool,
    /// Where the fine pointer rests (device pixels), and the commit and scroll offsets its
    /// hover was last found on: a frame that moves content under it finds the hover again.
    hover_point: Option<[f32; 2]>,
    hover_frame: Option<(
        crate::session::lifecycle::CommitTicket,
        std::collections::HashMap<String, f32>,
    )>,
    /// Where a mouse or pen last was (device pixels), the cursor the host was last given, and
    /// the commit and offsets it was found on.
    cursor_point: Option<[f32; 2]>,
    cursor_shown: Option<crate::interaction::cursor::Cursor>,
    cursor_frame: Option<(
        crate::session::lifecycle::CommitTicket,
        std::collections::HashMap<String, f32>,
    )>,
    interest: interest::Interest,
    autoclose: autoclose::Autoclose,
    /// The focused control with `focus:` styles, and whether its focus shows (`focus-visible:`).
    styled_focus: (Option<String>, bool),
    caret: Caret,
    visible: bool,
    /// A hidden page whose target changed renders once, so returning to it needs no wait.
    catch_up: bool,
    dirty: bool,
    pending: bool,
    /// The page opened: once it presents and rests, the worker readies a context for the next one.
    spare_due: bool,
    /// The target changed under a frame in flight; if that frame comes back declined, the
    /// page still owes one for the new target.
    retarget: bool,
    number_busy: bool,
    disposed: bool,
    /// Bumped to revoke a pending animation or bootstrap deadline.
    animation_timer: u64,
    /// A `toImage` poll is posted; one at a time.
    picture_poll: bool,
    /// The last presented frame asked for the next display frame.
    animating: bool,
    /// Animating with motion that ends; endless keyframe animations leave it false.
    moving: bool,
    /// When the last frame was queued behind an acknowledgement; one per instant.
    animation_queued_at: Duration,
    /// At most one outstanding check for a quiet interval per page.
    collection_wake: Option<PageTicket>,
    bootstrap_timer: u64,
    reveal: reveal::Reveal,
    telemetry: telemetry::Telemetry,
    /// The presenter's counters for the last frame drawn off the worker; a frame drawn on
    /// the worker carries them in its snapshot.
    drawn: Option<serde_json::Value>,
    text_menu: text_menu::MenuState,
    edits: edits::Edits,
}

impl<F> Main<F> {
    fn caret_paints(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|frame| frame.caret_paints)
    }

    /// A frame is in flight, prepared or on its way to the screen.
    fn busy(&self) -> bool {
        self.in_flight.is_some()
            || self.prepared.is_some()
            || self.next_prepared.is_some()
            || self.deferred.is_some()
    }

    /// The flight whose frame, or a later one's, shows all this shown page was asked for until
    /// now; `None` when it owes none. A page yet to draw owes one only once it is shown blank.
    fn owed_flight(&self) -> Option<u64> {
        let shows = self.visible
            && (self.snapshot.is_some() || self.reveal.blank())
            && !self.disposed
            && self.failure.is_none()
            && !self.gave_up()
            && self.reveal.counts_frames()
            && !self.interaction.parked();
        if !shows {
            return None;
        }
        if (self.pending && self.demand_at.is_some()) || (self.reveal.blank() && !self.busy()) {
            return Some(self.next_flight + 1);
        }
        self.busy().then_some(self.next_flight)
    }

    /// The target refused more than [`pump::REFUSED_PRESENTS`] frames in a row: none follows at
    /// once now, an animation's neither.
    fn gave_up(&self) -> bool {
        self.refused_presents > pump::REFUSED_PRESENTS
    }

    /// Forget frames prepared ahead, with the frame they build on: the session builds ahead
    /// only on frames that present. What they rendered must render again.
    fn drop_ahead(&mut self) {
        let ahead = self.in_flight.is_some_and(|flight| flight.ahead);
        let next = self.next_prepared.take();
        if let Some(next) = &next {
            self.release_input(next.input());
        }
        if next.is_some() || ahead {
            self.drop_prepared();
            self.dirty = true;
        }
        if ahead {
            self.in_flight = None;
        }
    }

    /// A frame that will not present hands its input to the next one, which then reports
    /// the whole wait.
    fn release_input(&mut self, input: Option<Duration>) {
        if let Some(at) = input {
            self.telemetry.stats.input(at);
        }
    }

    fn drop_prepared(&mut self) {
        if let Some(prepared) = self.prepared.take() {
            self.release_input(prepared.input());
        }
    }

    /// Forget every frame: the page or its connection was replaced.
    fn forget_frames(&mut self) {
        self.prepared = None;
        self.next_prepared = None;
        self.deferred = None;
        self.in_flight = None;
    }

    /// A frame may start while another waits for its vsync.
    fn ahead_allowed(&self) -> bool {
        #[cfg(test)]
        if self.no_frames_ahead {
            return false;
        }
        self.visible && !self.single_target
    }

    /// Under a finger a frame queued behind one waiting for vsync shows input a refresh
    /// late; only a build too slow to start after vsync and make the next one needs it.
    /// The slowest recent build decides: a canvas whose builds vary misses a refresh with
    /// every slow one when a fast one before it gave up the frame ahead.
    fn finger_holds_ahead(&self) -> bool {
        self.prepared.is_some() && self.pointer_down && !self.builds_slow()
    }

    /// A build started after vsync may not make the next one.
    pub(super) fn builds_slow(&self) -> bool {
        self.build_time() * 2 > self.vsync_interval
    }

    fn build_time(&self) -> Duration {
        #[cfg(test)]
        if let Some(build) = self.modelled_build {
            return build;
        }
        self.recent_builds.iter().copied().max().unwrap_or_default()
    }

    fn built(&mut self, worker: Duration) {
        if self.recent_builds.len() == RECENT_BUILDS {
            self.recent_builds.pop_front();
        }
        self.recent_builds.push_back(worker);
    }

    /// When a frame queued behind `queued` others should show: sampling there keeps
    /// pipelined frames evenly spaced.
    fn expected_vsync(&self, now: Duration, queued: u32) -> Duration {
        let Some(last) = self.last_vsync else {
            return now;
        };
        let interval = self.vsync_interval.max(Duration::from_millis(1));
        let mut next = last + interval;
        if next <= now {
            let behind = (now - next).as_nanos() / interval.as_nanos() + 1;
            next += interval * u32::try_from(behind).unwrap_or(u32::MAX);
        }
        next + interval * queued
    }
}

impl<A: PlatformAdapter> Drop for Inner<A> {
    fn drop(&mut self) {
        let page = self.page.get_mut().unwrap_or_else(|p| p.into_inner());
        if let Some(id) = page.take() {
            self.worker.run(move |app| {
                app.discard(id);
            });
        }
    }
}

/// Which ticket must still be current for queued work to run.
#[derive(Clone, Copy)]
enum Guard {
    Page(PageTicket),
    Connection(ConnectionTicket),
}

impl<A: PlatformAdapter> ViewHost<A> {
    pub fn new(adapter: A, worker: Arc<ViewWorker>, logic: bool) -> Self {
        // The app's pack is part of the first environment, so no frame shows the default palette.
        let host_environment = environment::HostEnvironment::for_worker(worker.key());
        Self {
            inner: Arc::new(Inner {
                adapter,
                sensors: Default::default(),
                worker,
                lifecycle: Lifecycle::new(logic),
                logic,
                automation_attached: Default::default(),
                page: Mutex::new(None),
                session_connection: Default::default(),
                input: Mutex::new(Default::default()),
                requests_ran: Default::default(),
                stale: StaleMark(Default::default()),
                timers: Mutex::new(Default::default()),
                main: Mutex::new(Main {
                    source: String::new(),
                    interaction: ViewInteraction::default(),
                    images: ImageRequests::default(),
                    fonts: Default::default(),
                    next_font: 0,
                    fetches: Default::default(),
                    next_fetch: 0,
                    video_flushed: None,
                    videos_unshown: false,
                    video_time_flushed: None,
                    video_scroll_revision: 0,
                    motion_clock: MotionClock::default(),
                    webviews: Default::default(),
                    environment: None,
                    presented_environment: None,
                    appearance_asked: None,
                    host_environment,
                    snapshot: None,
                    acks: Vec::new(),
                    prepared: None,
                    deferred: None,
                    in_flight: None,
                    landing: (false, false),
                    #[cfg(test)]
                    ahead_refusals: 0,
                    next_flight: 0,
                    failure_flight: 0,
                    failure_left: None,
                    recovery_owed: false,
                    presented_flight: 0,
                    acked_flight: 0,
                    wake_missed: false,
                    inputs_in_flight: 0,
                    requests_sent: 0,
                    cuts: Default::default(),
                    text_changes: 0,
                    told_changes: 0,
                    replied_input: 0,
                    reconciled: 0,
                    input_seq: 0,
                    next_prepared: None,
                    last_vsync: None,
                    vsync_interval: Duration::from_micros(16_667),
                    reported_refresh: None,
                    covered_tick: false,
                    display: None,
                    demand_at: None,
                    shown_at: Duration::ZERO,
                    window_changed_at: None,
                    hud: false,
                    problems: None,
                    problems_copied_at: None,
                    banner_press: false,
                    swap_failure: None,
                    chrome_generation: 0,
                    frame_measures: Vec::new(),
                    reveals: Vec::new(),
                    haptic_due: None,
                    boxes_due: false,
                    visible_unsettled: false,
                    pointer_busy: false,
                    pointer_held: Vec::new(),
                    activating: 0,
                    key_hold: Default::default(),
                    automation_calls: Default::default(),
                    settle_after: Default::default(),
                    next_automation_call: 0,
                    pointer_seq: 0,
                    release_seq: 0,
                    settle_inputs: Default::default(),
                    frame_steps: None,
                    act_call: None,
                    act_fill: false,
                    autofillable: false,
                    virtual_rows: Default::default(),
                    snaps: Default::default(),
                    clock: Default::default(),
                    drags: Default::default(),
                    reorder_stepping: false,
                    select_scroll_stepping: false,
                    dropped_activations: 0,
                    activations: 0,
                    chrome: None,
                    chrome_from: None,
                    declined: false,
                    stale_declines: 0,
                    declined_retries: 0,
                    refused_presents: 0,
                    refused_waits: false,
                    single_target: false,
                    pointer_down: false,
                    recent_builds: std::collections::VecDeque::with_capacity(RECENT_BUILDS),
                    #[cfg(test)]
                    no_frames_ahead: false,
                    #[cfg(test)]
                    prepare_panics: 0,
                    #[cfg(test)]
                    input_panics: 0,
                    #[cfg(test)]
                    modelled_build: None,
                    failure: None,
                    failure_repeats: 0,
                    retried: false,
                    panics: 0,
                    stalled_at: None,
                    styled_press: None,
                    styled_hover: None,
                    glass_lights: glass::Lights::default(),
                    glass_pointer: None,
                    glass_press: None,
                    glass_cell: glass::Cell::default(),
                    solid_by_size: Vec::new(),
                    glass_watch: Default::default(),
                    has_liquid_glass: false,
                    hover_point: None,
                    hover_frame: None,
                    cursor_point: None,
                    cursor_shown: None,
                    cursor_frame: None,
                    interest: Default::default(),
                    autoclose: Default::default(),
                    styled_focus: (None, false),
                    caret: Caret::default(),
                    visible: false,
                    catch_up: false,
                    dirty: true,
                    pending: false,
                    spare_due: false,
                    retarget: false,
                    number_busy: false,
                    disposed: false,
                    animation_timer: 0,
                    picture_poll: false,
                    animating: false,
                    moving: false,
                    animation_queued_at: Duration::ZERO,
                    collection_wake: None,
                    bootstrap_timer: 0,
                    reveal: Default::default(),
                    telemetry: Default::default(),
                    drawn: None,
                    text_menu: Default::default(),
                    edits: Default::default(),
                }),
            }),
        }
    }

    pub fn adapter(&self) -> &A {
        &self.inner.adapter
    }

    pub fn downgrade(&self) -> WeakViewHost<A> {
        WeakViewHost {
            inner: Arc::downgrade(&self.inner),
        }
    }

    pub fn lifecycle(&self) -> &Lifecycle {
        &self.inner.lifecycle
    }

    /// The worker this page runs on, for adapter work that must serialize with its frames.
    pub fn worker(&self) -> &Arc<ViewWorker> {
        &self.inner.worker
    }

    /// Evaluate a new module instance; earlier page work becomes stale.
    pub fn load(&self, source: String) {
        self.inner.load(Some(source));
    }

    /// Dev sessions: replace the page module in place, keeping its state; a module that cannot
    /// swap in leaves the running one and shows why. [`set_swap_reporter`] hears which.
    #[cfg(feature = "hot-swap")]
    pub fn swap_module(&self, source: String) {
        self.inner.swap_module(source);
    }

    /// Evaluate the current module again.
    pub fn reload(&self) {
        self.inner.load(None);
    }

    /// Release local state but keep the module for the next connection.
    pub fn park(&self) {
        self.inner.park();
    }

    pub fn dispose(&self) {
        self.inner.dispose();
    }

    pub fn set_visible(&self, visible: bool) {
        self.inner.main().refused_presents = 0;
        if !visible {
            self.held_key(HeldKey::End);
            if self.inner.main().interaction.middle_down() {
                self.cancel_mouse();
            }
            self.inner.drop_held_input();
            self.inner.main().hover_point = None;
            self.inner.main().cursor_point = None;
            self.inner.sync_cursor();
            self.inner.pointer_hovered(None, None);
            self.inner.lose_interest();
            self.inner.pointer_crossing(None, true);
        }
        if visible {
            // Read on each show, so a changed setting applies from the next toast.
            let floor = self.inner.adapter.reading_time();
            self.inner.main().autoclose.set_floor(floor);
        }
        self.inner.set_visible(visible);
        self.inner.sync_autoclose();
        self.inner.sync_timers();
        self.inner.sync_clock();
    }

    /// The wall clock or time zone changed (the platform's significant-time-change signal):
    /// a page reading `useNow` hears the new time at once.
    pub fn time_changed(&self) {
        self.inner.clock_changed();
    }

    /// A new presentation target bound after [`Self::surface_lost`]: platforms create one only
    /// for a showing window, so this also ends a window stop whose start never arrived.
    pub fn surface_attached(&self) {
        self.inner.surface_returned();
        self.surface_changed();
    }

    /// The presentation target was replaced or resized. A frame being built for the same size,
    /// scale and environment still presents; one built for other inputs is rebuilt.
    pub fn surface_changed(&self) {
        self.inner.main().refused_presents = 0;
        // Back on screen: a visible page's videos play again where they held.
        let visible = self.inner.main().visible && !self.inner.window_stopped();
        self.inner.hide_videos(!visible);
        let fits = {
            let measured = self.inner.adapter.environment();
            let main = self.inner.main();
            main.host_environment
                .still_fits(main.environment.as_ref(), measured)
        };
        if !fits {
            log::debug!(target: "lingxia_view", "surface changed: the frame no longer fits, rebuilding");
            self.inner.lifecycle.invalidate_surface();
        }
        let (hidden, kept) = {
            let mut main = self.inner.main();
            main.presented_environment = None;
            if !fits {
                // `invalidate_surface` already retired the ticket on any prepared or ahead
                // frame; dropping them now lets `schedule` build the new size immediately
                // instead of waiting until the next vsync just to discard them.
                main.drop_prepared();
                main.drop_ahead();
            }
            main.catch_up = !main.visible && !main.interaction.parked();
            let kept = fits && (main.prepared.is_some() || main.in_flight.is_some());
            main.retarget |= kept && main.in_flight.is_some();
            (main.catch_up, kept)
        };
        // A hidden page's catch-up frame runs as background work, behind the shown page's frame.
        let _ = hidden;
        // A kept frame on its way presents to the new target; a redraw would only repeat it.
        if !kept {
            self.redraw();
        }
    }

    /// The target holds an accepted frame for the current size and environment; a pending
    /// data update still follows as an ordinary frame.
    pub fn frame_is_current(&self) -> bool {
        self.inner.frame_is_current()
    }

    /// Show this page in place of the one on screen once it has a current frame:
    /// [`crate::platform::HostEvents::revealed`] says when. `surface_holds_frame`:
    /// the target still shows a frame this page presented before.
    pub fn reveal(&self, surface_holds_frame: bool) {
        self.inner.begin_reveal(surface_holds_frame);
    }

    /// The host shows its snapshot of the page's last frame over the surface, which may hold
    /// nothing (trimmed, recreated): the next frame shown at the current size reports
    /// [`crate::platform::HostEvents::uncover`]. Asks for that frame.
    pub fn cover(&self) {
        self.inner.cover();
    }

    /// The window was stopped or started (app backgrounded, screen locked); a pending
    /// reveal waits while it is stopped.
    pub fn window_visible(&self, visible: bool) {
        self.inner.window_visible(visible);
        self.inner.sync_autoclose();
        self.inner.sync_timers();
        self.inner.sync_clock();
    }

    /// The platform slides this page in on a push or pop; `frame_metrics` reports the slide.
    pub fn transition(&self, event: TransitionEvent) {
        let now = self.inner.adapter.now();
        self.inner.main().telemetry.transition(now, event);
    }

    /// Other windows cover this one completely, or no longer do; its surface stays live.
    pub fn window_covered(&self, covered: bool) {
        self.inner.window_covered(covered, false);
        self.inner.sync_autoclose();
        self.inner.sync_timers();
        self.inner.sync_clock();
    }

    /// [`Self::window_covered`] for a window something still reads while covered (a dev
    /// session's specs and screenshots): frames tick the same, and looping animations run on.
    pub fn window_covered_watched(&self, covered: bool) {
        self.inner.window_covered(covered, true);
        self.inner.sync_autoclose();
        self.inner.sync_timers();
        self.inner.sync_clock();
    }

    /// Whether frames complete without presenting: the window is hidden or covered.
    pub fn presents_held(&self) -> bool {
        self.inner.presents_held()
    }

    /// The presentation target is gone; nothing presents until it returns.
    pub fn surface_lost(&self) {
        // Off screen like a hidden page: its videos pause and keep their place.
        self.inner.hide_videos(true);
        self.inner.note_surface_lost();
        self.inner.lifecycle.invalidate_surface();
        self.inner.main().presented_environment = None;
        self.inner.park_animations();
        let effects = self.inner.main().interaction.cancel_all();
        self.inner.deliver(effects);
        // The bars are the host's again; a returning surface captures them anew.
        self.decline_chrome_snapshot();
    }

    /// A runtime environment push (`language`, `surface` or `theme` kind, JSON).
    pub fn update_environment(&self, update: &str) -> Result<(), String> {
        // Dev problems are drawn over the page, never part of the `env` its View reads.
        if let Some(report) = dev_problems(update)? {
            let changed = {
                let mut main = self.inner.main();
                std::mem::replace(&mut main.problems, report.clone()) != report
            };
            if changed {
                self.redraw();
            }
            return Ok(());
        }
        if self.inner.main().host_environment.update(update)? {
            self.environment_changed();
        }
        Ok(())
    }

    /// What the platform measures or the runtime pushed changed, at the same size. The next
    /// frame compares it with the one its View last ran for: the View runs again only for what
    /// it read, and an appearance it never read repaints the committed frame in the new colours.
    pub fn environment_changed(&self) {
        self.inner.schedule();
    }

    /// Show what `device` would, in place of this computer; `None` goes back to the computer's.
    #[cfg(feature = "dev")]
    pub fn simulate_device(&self, device: Option<&crate::renderer::glass_gate::SimulatedDevice>) {
        let look = device.map(crate::renderer::glass_gate::SimulatedDevice::look);
        if self.inner.main().host_environment.simulate_glass(look) {
            self.inner.revive();
            self.environment_changed();
        }
    }

    /// Rebuild the View for the next frame.
    pub fn request_frame(&self) {
        self.inner.main().dirty = true;
        self.inner.schedule();
    }

    /// Present again without rerunning the View.
    pub fn redraw(&self) {
        self.inner.main().refused_presents = 0;
        self.inner.schedule();
    }

    /// [`Self::redraw`] for a change every page hears in no set order (window insets, the
    /// keyboard): a hidden page's catch-up frame waits for the shown page's next frame.
    pub fn redraw_behind(&self) {
        if !self.inner.main().visible {
            self.inner.worker.hold();
        }
        self.inner.schedule();
    }

    /// Prepare at most one frame at a time, as before frames could be prepared ahead.
    #[cfg(test)]
    pub(crate) fn disable_frames_ahead(&self) {
        self.inner.main().no_frames_ahead = true;
    }

    /// Whether the glass drawn so far counts towards this computer's judgement.
    #[cfg(all(test, feature = "dev"))]
    pub(crate) fn glass_is_watched(&self) -> bool {
        self.inner.main().glass_watch.watching() || self.inner.worker.bar_glass().watching()
    }

    #[cfg(test)]
    pub(crate) fn exhaust_typing_checks(&self) {
        self.inner.work(
            Guard::Page(self.inner.lifecycle.page()),
            |_, session| {
                session.typing_checks.exhaust();
                Ok(())
            },
            |_, result| result.unwrap().unwrap(),
        );
    }

    /// The next `frames` frames panic while they are prepared.
    #[cfg(test)]
    pub(crate) fn panic_preparing(&self, frames: u32) {
        self.inner.main().prepare_panics = frames;
    }

    #[cfg(test)]
    pub(crate) fn panics_left(&self) -> u32 {
        self.inner.main().prepare_panics
    }

    /// The next `inputs` queued inputs panic while they run.
    #[cfg(test)]
    pub(crate) fn panic_input(&self, inputs: u32) {
        self.inner.main().input_panics = inputs;
    }

    /// Activations still waiting for their input, and whether pointer input is held.
    #[cfg(test)]
    pub(crate) fn input_held(&self) -> (u32, bool) {
        let main = self.inner.main();
        (main.activating, main.pointer_busy)
    }

    /// Ahead frames the session refused because two frames already waited.
    #[cfg(test)]
    pub(crate) fn ahead_refusals(&self) -> u32 {
        self.inner.main().ahead_refusals
    }

    /// Ask for a frame while a finished flight lands: whether a flight started then, and
    /// once the landing ended.
    #[cfg(test)]
    pub(crate) fn schedule_while_landing(&self) -> (bool, bool) {
        {
            let mut main = self.inner.main();
            main.landing = (true, false);
            main.dirty = true;
        }
        self.inner.schedule();
        let during = self.inner.main().in_flight.is_some();
        drop(pump::Landed(self.inner.clone()));
        let after = self.inner.main().in_flight.is_some();
        (during, after)
    }

    /// Every build takes `build`, as a device's worker would report it.
    #[cfg(test)]
    pub(crate) fn model_build_time(&self, build: Duration) {
        self.inner.main().modelled_build = Some(build);
    }

    /// The display frame requested through `FrameScheduler::request_vsync`.
    pub fn vsync(&self) {
        self.tick();
        self.inner.vsync();
    }

    /// Runs the adapter's per-frame renderer work, keeping display frames coming while it has
    /// some. A hidden window shows nothing, so it has none.
    pub fn tick(&self) {
        if !self.inner.window_hidden() && self.inner.adapter.tick() {
            self.inner.adapter.request_vsync();
            self.inner.video_tick();
        }
    }

    /// [`Self::vsync`] with the platform's frame timing: the refresh this frame shows on is
    /// `present_in_us` from now (negative once past), and refreshes come every `interval_us`.
    pub fn vsync_at(&self, present_in_us: i64, interval_us: u64) {
        let now = self.inner.adapter.now();
        let delta = Duration::from_micros(present_in_us.unsigned_abs());
        let target = if present_in_us >= 0 {
            now + delta
        } else {
            now.saturating_sub(delta)
        };
        let interval = Duration::from_micros(interval_us);
        self.inner.main().display = Some((target, interval));
        self.tick();
        self.inner.vsync();
    }

    /// The next pointer, wheel or key event happened `age_us` ago on the platform's input
    /// clock; without it the host takes the time it receives the event.
    pub fn input_age(&self, age_us: u64) {
        crate::session::probe::sample(crate::session::probe::Probe::InputDispatch, true, age_us);
        let at = self
            .inner
            .adapter
            .now()
            .saturating_sub(Duration::from_micros(age_us));
        self.inner.main().telemetry.stats.input(at);
    }

    /// Draw the frame-statistics HUD over the page, or stop.
    pub fn set_hud(&self, on: bool) {
        let changed = {
            let mut main = self.inner.main();
            std::mem::replace(&mut main.hud, on) != on
        };
        if changed {
            self.redraw();
        }
    }

    /// While the page's top layer is open (`top_layer_open` in frame metrics), draw a
    /// snapshot of the host's `edge` bar under it so the backdrop dims the bar too.
    /// `rgba` is premultiplied, `width` × `height`; `rect` places it in surface pixels.
    /// Returns its generation: once a frame reporting `chrome_snapshot` at or past it is on
    /// screen, the host may hide the real bar. The page drops the snapshots when the top layer
    /// closes or the surface changes, and frames then report 0: show the bar again.
    pub fn set_chrome_snapshot(
        &self,
        edge: crate::scene::display::ChromeEdge,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
        rect: [f32; 4],
    ) -> u64 {
        let generation = {
            let mut main = self.inner.main();
            main.chrome_generation += 1;
            main.chrome_generation
        };
        self.inner.work(
            Guard::Page(self.inner.lifecycle.page()),
            move |_, session| {
                session.set_chrome_snapshot(edge, generation, &rgba, width, height, rect)
            },
            |inner, result| match result {
                Some(Ok(())) => inner.schedule(),
                Some(Err(error)) => log::warn!(target: "lingxia_view", "{error}"),
                None => {}
            },
        );
        generation
    }

    /// The host shows its bars again before the top layer closed: drop the snapshots.
    pub fn decline_chrome_snapshot(&self) {
        self.inner.work(
            Guard::Page(self.inner.lifecycle.page()),
            |_, session| {
                session.clear_chrome_snapshots();
                Ok(())
            },
            |inner, result| {
                if result.is_some() {
                    inner.schedule();
                }
            },
        );
    }

    /// A deferred frame of `generation` reached the screen, or `shown: false` when the
    /// target dropped it. Any thread.
    pub fn deferred_presented(&self, generation: CommitTicket, shown: bool) {
        self.deferred_drawn(generation, shown, DrawStats::default());
    }

    /// [`Self::deferred_presented`] from an adapter that drew the frame itself.
    pub fn deferred_drawn(&self, generation: CommitTicket, shown: bool, stats: DrawStats) {
        // Stamped here, not on main: the post back is not part of presenting.
        let done = self.inner.adapter.now();
        let inner = self.inner.clone();
        self.inner.adapter.post(Box::new(move || {
            inner.deferred_presented(generation, shown, stats, done)
        }));
    }

    /// [`Self::deferred_drawn`] for a frame drawn but not yet presented: `present` puts it on
    /// screen on the main thread, in the turn that applies its presentation (web view moves).
    pub fn deferred_drawn_then(
        &self,
        generation: CommitTicket,
        stats: DrawStats,
        present: Box<dyn FnOnce() -> Result<bool, String> + Send>,
    ) {
        let inner = self.inner.clone();
        self.inner.adapter.post(Box::new(move || {
            let done = inner.adapter.now();
            match present() {
                Ok(shown) => inner.deferred_presented(generation, shown, stats, done),
                Err(error) => {
                    inner.deferred_presented(generation, false, stats, done);
                    inner.fail(error);
                }
            }
        }));
    }

    /// Run the recovery action offered with the last failure.
    pub fn retry(&self) {
        self.inner.retry();
    }

    /// A failure the platform detected outside the host, classified like View failures.
    pub fn fail(&self, error: String) {
        self.inner.fail(error);
    }

    /// A fresh Logic connection; the View answers with `ToLogic::Connected` from its worker.
    pub fn connect(&self, connection: ConnectionTicket) {
        self.inner.connect(connection);
    }

    /// Any thread: a typed Logic state write, applied in write order with the others.
    pub fn write_state(
        &self,
        connection: ConnectionTicket,
        write: crate::session::state::StateWrite,
    ) {
        self.inner.write_state(connection, write);
    }

    /// Any thread: a typed Logic message, applied in order with state writes.
    pub fn deliver(&self, connection: ConnectionTicket, message: crate::session::logic::ToView) {
        self.inner.deliver_logic(connection, message);
    }

    /// Set it where a park or reload is requested and posted to the main thread, so a reveal
    /// that runs before the posted call does not take the old instance's frame as current.
    pub fn stale_mark(&self) -> StaleMark {
        self.inner.stale.clone()
    }

    /// A handle for [`Self::write_state`] and [`Self::deliver`] that does not keep the page alive.
    pub fn logic_port(&self) -> LogicPort {
        let host = self.downgrade();
        LogicPort(Arc::new(move |connection, from| {
            host.upgrade()
                .map(|host| match from {
                    FromLogic::State(write) => host.write_state(connection, write),
                    FromLogic::Message(message) => host.deliver(connection, message),
                })
                .is_some()
        }))
    }

    pub fn request_leave(&self, connection: ConnectionTicket, reason: String) {
        self.inner.request_leave(connection, reason);
    }

    /// Returns whether the gesture was consumed.
    pub fn pointer(&self, event: Pointer) -> bool {
        if !self.inner.lifecycle.accepts_input() {
            if event.phase == crate::interaction::view::PointerPhase::Down {
                log::info!(
                    target: "lingxia_view",
                    "VIEW_INPUT: touch at {:.0},{:.0} refused: the page is {}",
                    event.x,
                    event.y,
                    self.inner.lifecycle.input_refusal()
                );
            }
            return false;
        }
        let page = self.inner.lifecycle.page();
        // Route the middle stream before the host touches menus, hints, focus or press feedback.
        if event.kind == crate::interaction::view::PointerKind::Mouse
            && (event.button == crate::interaction::view::PointerButton::Middle
                || self.inner.main().interaction.middle_down())
        {
            let at = self.inner.adapter.now();
            let mut main = self.inner.main();
            let (clock, stamp) = input_time(main.clock.pin, at, event.time);
            main.interaction.set_clock(clock, stamp);
            let (handled, effects) = main.interaction.pointer(event, page);
            if handled {
                main.pointer_seq += 1;
                main.pointer_down = main.interaction.pointers_down();
                if !main.pointer_down {
                    main.release_seq = main.pointer_seq;
                }
            }
            drop(main);
            if !effects.is_empty() {
                self.inner.deliver(effects);
            }
            return handled;
        }
        let pen;
        {
            let mut main = self.inner.main();
            pen = event.kind == crate::interaction::view::PointerKind::Pen
                && event.phase == crate::interaction::view::PointerPhase::Down
                && !main.interaction.pen_down();
            if pen {
                main.banner_press = false;
                main.text_menu.dragging = false;
            } else if !main.banner_press && main.interaction.ignores_touch(&event) {
                // A palm can begin or end an exclusive claim without changing press feedback.
                let (handled, effects) = main.interaction.pointer(event, page);
                drop(main);
                if !effects.is_empty() {
                    self.inner.deliver(effects);
                }
                return handled;
            }
            main.pointer_seq += 1;
        }
        if self.inner.problems_pointer(&event) {
            return true;
        }
        if event.phase == crate::interaction::view::PointerPhase::Down {
            self.inner.press_text_menu();
            self.inner.dismiss_hints_at([event.x, event.y]);
        }
        self.inner.input_now();
        let pressed = matches!(
            event.phase,
            crate::interaction::view::PointerPhase::Down
                | crate::interaction::view::PointerPhase::Move
        );
        let at = self.inner.adapter.now();
        let mut glass_touch_repaint;
        {
            let mut main = self.inner.main();
            let main = &mut *main;
            let first = pen || !main.interaction.pointers_down();
            if pen && main.interaction.touch_down() {
                main.snaps.interrupt();
            }
            let (clock, stamp) = input_time(main.clock.pin, at, event.time);
            main.interaction.set_clock(clock, stamp);
            let press = main.interaction.frame().map(|frame| {
                let scale = if frame.scale > 0.0 { frame.scale } else { 1.0 };
                [event.x / scale, event.y / scale]
            });
            // A press holds a popover by where its first pointer went down, wherever it moves.
            if event.phase == crate::interaction::view::PointerPhase::Down && first {
                main.autoclose.set_press(press);
            }
            // A thumb may become glass only after this down event. Seed its
            // first frame without waking a page that has no reactive material.
            // Touch has no hover. Its caustic pulse supplies the rise and release.
            glass_touch_repaint = false;
            if event.phase == crate::interaction::view::PointerPhase::Down
                && let Some(pt) = press
            {
                main.glass_press = Some(glass::Press {
                    at: pt,
                    started: at,
                    released: None,
                });
                glass_touch_repaint = main.glass_lights.pressed(pt);
            } else if !pressed && !main.has_liquid_glass {
                main.glass_press = None;
            } else if let (Some(held), Some(pt)) = (&mut main.glass_press, press) {
                let released = if pressed {
                    held.drag(pt, at)
                } else {
                    held.release(at)
                };
                glass_touch_repaint = released && main.glass_lights.pressed(held.at);
            }
            if pressed {
                main.telemetry.stats.pointer(at, [event.x, event.y]);
            }
        }
        let (handled, effects, contact_ended, lifted) = {
            let mut main = self.inner.main();
            let was_down = main.pointer_down;
            let (handled, effects) = main.interaction.pointer(event, page);
            main.pointer_down = main.interaction.pointers_down();
            if !main.pointer_down {
                main.autoclose.set_press(None);
            }
            (
                handled,
                effects,
                was_down && !main.pointer_down,
                !main.pointer_down,
            )
        };
        self.inner.deliver(effects);
        if lifted {
            self.inner.update_text_menu();
        }
        if matches!(
            event.phase,
            crate::interaction::view::PointerPhase::Up
                | crate::interaction::view::PointerPhase::Cancel
        ) {
            let mut main = self.inner.main();
            main.release_seq = main.pointer_seq;
        }
        if glass_touch_repaint {
            self.inner.schedule();
        }
        if contact_ended {
            self.inner.collect_between_frames(page);
        }
        self.inner.snap_later();
        if event.kind != crate::interaction::view::PointerKind::Touch {
            self.inner.main().cursor_point = Some([event.x, event.y]);
            self.inner.sync_cursor();
        }
        handled
    }

    /// A trackpad pinch (macOS magnify, an Android touchpad pinch); returns whether an `onPinch`
    /// element took it.
    pub fn magnify(&self, event: crate::interaction::view::Magnify) -> bool {
        if !self.inner.lifecycle.accepts_input() {
            return false;
        }
        self.inner.input_now();
        let (handled, effects) = {
            let mut main = self.inner.main();
            let main = &mut *main;
            let (clock, stamp) = input_time(main.clock.pin, self.inner.adapter.now(), None);
            main.interaction.set_clock(clock, stamp);
            main.interaction.magnify(event)
        };
        self.inner.deliver(effects);
        handled
    }

    /// A fine pointer moved to `point` (device pixels), or left the page: `hover:` deltas
    /// repaint without running the View.
    pub fn hover(&self, point: Option<[f32; 2]>) {
        if !self.inner.lifecycle.accepts_input() {
            return;
        }
        if self.inner.main().interaction.middle_down() {
            return;
        }
        self.inner.main().hover_point = point;
        self.inner.hover_at(point, true);
        self.inner.main().cursor_point = point;
        self.inner.sync_cursor();
    }

    /// A file drag from the desktop moved to `point` (device pixels), or left the page
    /// (`None`): the `onDrop` element under it hears `onDropOver`. True when one takes a drop
    /// there, so the platform can show the drag as a copy.
    pub fn file_drag(&self, point: Option<[f32; 2]>) -> bool {
        let point = if self.inner.lifecycle.accepts_input() {
            point.and_then(|point| self.logical(point))
        } else {
            None
        };
        let (accepted, effects) = self.inner.main().interaction.file_drag(point);
        self.inner.deliver(effects);
        accepted
    }

    /// Files dropped at `point` (device pixels); `drop` is the frame contract's `FileDrop`,
    /// each file already copied into the app's temp storage. True when an `onDrop` element
    /// took them.
    pub fn file_drop(&self, point: [f32; 2], drop: &str) -> Result<bool, String> {
        use crate::session::files;
        // A refused drop still ends the drag: its target stops looking like one.
        let parsed = serde_json::from_str::<files::FileDrop>(drop)
            .map_err(|_| "VIEW_INPUT: invalid file drop".to_owned())
            .and_then(|drop| {
                files::check(&drop.files)?;
                let omitted = files::omits(
                    &drop.omitted.clone().unwrap_or_default(),
                    &["files"],
                    "files",
                )?;
                Ok((drop, omitted))
            });
        let (drop, omitted) = match parsed {
            Ok(parsed) => parsed,
            Err(error) => {
                self.file_drag(None);
                return Err(error);
            }
        };
        let point = self
            .inner
            .lifecycle
            .accepts_input()
            .then(|| self.logical(point))
            .flatten();
        let Some(point) = point else {
            self.file_drag(None);
            return Ok(false);
        };
        let payload = serde_json::json!({
            "files": drop.files,
            "omitted": if omitted { vec!["files"] } else { Vec::new() },
        })
        .to_string();
        let (taken, effects) = self.inner.main().interaction.file_drop(point, payload);
        self.inner.deliver(effects);
        Ok(taken)
    }

    /// A device-pixel point in the presented frame's logical pixels; `None` without a frame.
    fn logical(&self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let main = self.inner.main();
        let scale = main.interaction.frame()?.scale;
        let scale = if scale > 0.0 { scale } else { 1.0 };
        Some([x / scale, y / scale])
    }

    /// A wheel or trackpad scroll; returns whether a region moved.
    pub fn wheel(&self, event: crate::interaction::view::Wheel) -> bool {
        if !self.inner.lifecycle.accepts_input() {
            return false;
        }
        self.inner.input_now();
        let (moved, effects, open) = {
            let mut main = self.inner.main();
            let main = &mut *main;
            let (clock, stamp) = input_time(main.clock.pin, self.inner.adapter.now(), None);
            main.interaction.set_clock(clock, stamp);
            let (moved, effects) = main.interaction.wheel(event);
            (moved, effects, main.interaction.wheel_open())
        };
        self.inner.deliver(effects);
        if moved {
            self.inner.dismiss_editor_menu();
        }
        self.inner.snap_later();
        // A wheel without phases ends once quiet; one with phases has usually ended already.
        if let Some(serial) = open {
            self.inner
                .after(crate::interaction::view::WHEEL_IDLE, move |inner| {
                    let effects = inner.main().interaction.wheel_idle(serial);
                    inner.deliver(effects);
                });
        }
        moved
    }

    pub fn long_press(&self) {
        let at = self.inner.adapter.now();
        {
            let mut main = self.inner.main();
            let main = &mut *main;
            let (clock, stamp) = input_time(main.clock.pin, at, None);
            main.interaction.set_clock(clock, stamp);
        }
        let effects = self.inner.main().interaction.long_press();
        self.inner.deliver(effects);
    }

    /// `false` leaves the key to the platform, as after a session failure.
    pub fn key(&self, key: Key, shift: bool, repeat: bool) -> bool {
        if !self.inner.lifecycle.accepts_input() {
            return false;
        }
        self.inner.input_now();
        // Mod+A reaches the page only with no editor focused: with a static selection it
        // selects every text that selection could reach.
        if key == Key::Mod('A') && !shift && self.select_all_text() {
            return true;
        }
        let page = self.inner.lifecycle.page();
        let (handled, effects) = self.inner.main().interaction.key(key, shift, repeat, page);
        self.inner.deliver(effects);
        // Tab reveals its target first: what is typed behind it waits for that.
        if handled && key == Key::Tab && self.inner.main().interaction.focus_pending() {
            self.inner.hold_input();
        }
        handled
    }

    /// Offer physical Space down (including repeats, with the current modifiers) before the
    /// text path. If true, consume it and suppress its text. Otherwise continue normal input.
    /// A soft keyboard never calls this. Never report Space used by an input method, including
    /// composition and full-width spaces. Queue SpaceUp behind the same input as SpaceDown,
    /// even after focus moves. Send End before a native menu or dialog opens, on window focus
    /// loss and on page hide. Ignore the result of End and SpaceUp. End spends Space until SpaceUp.
    pub fn held_key(&self, event: HeldKey) -> bool {
        if matches!(event, HeldKey::SpaceDown { .. }) && !self.inner.lifecycle.accepts_input() {
            return false;
        }
        let (taken, report) = self.inner.main().interaction.held_key(event);
        if report {
            self.inner
                .deliver(vec![crate::interaction::view::Effect::Dispatch]);
        }
        taken
    }

    /// Whether the focused editor's `heldKeys` lists Space. For a host that must choose, while
    /// input waits, between queueing the key and leaving it to the input method.
    pub fn lists_held_space(&self) -> bool {
        self.inner.main().interaction.lists_space()
    }

    /// A hardware key while an editor has focus; call it before the editor or its input method
    /// handles the key. True when the page or an open overlay took it.
    pub fn editor_key(&self, key: Key) -> bool {
        self.editor_key_repeating(key, None)
    }

    /// [`Self::editor_key`] with the platform's auto-repeat flag, so a held page chord runs once.
    pub fn editor_key_repeating(&self, key: Key, repeat: Option<bool>) -> bool {
        if !self.inner.lifecycle.accepts_input() {
            return false;
        }
        self.inner.input_now();
        let (handled, effects) = self.inner.main().interaction.editor_key(key, repeat);
        self.inner.deliver(effects);
        handled
    }

    /// Whether the page's `useKeyCommand` binds `key` now.
    pub fn binds_key(&self, key: Key) -> bool {
        self.inner.main().interaction.binds_key(key)
    }

    /// A platform close request (Android back): the topmost dialog or light-dismiss popover
    /// closes and the request is consumed; false when none is open.
    pub fn close_request(&self) -> bool {
        if !self.inner.lifecycle.accepts_input() {
            return false;
        }
        let Some(effects) = self.inner.main().interaction.close_request("back") else {
            return false;
        };
        self.inner.deliver(effects);
        true
    }

    /// The page was covered or left inside the app (a push over it, a tab switched away, its
    /// surface closed): its passing layers close as a tap outside would. Not for the app going
    /// to the background, which keeps them for the return.
    pub fn page_left(&self) {
        if !self.inner.lifecycle.accepts_input() {
            return;
        }
        let page = self.inner.lifecycle.page();
        // The editor blurs first: a typeahead list held open by its own state closes on it.
        self.inner.activate(
            page,
            false,
            Box::new(|session| {
                let blurred = session.blur_focused_editor()?;
                Ok(session.page_left()? || blurred)
            }),
        );
    }

    /// After a session failure the page takes no input at all, platform gestures
    /// (refresh, selection handles) included, until it reloads.
    pub fn input_blocked(&self) -> bool {
        self.inner.lifecycle.session_failed()
    }

    /// The window gained or lost input focus; losing it ends every gesture in flight.
    pub fn window_focus(&self, focused: bool) {
        if !focused {
            self.held_key(HeldKey::End);
            self.cancel();
            // Not every platform reports the pointer leaving a window that lost focus.
            self.inner.main().hover_point = None;
            self.inner.main().cursor_point = None;
            self.inner.sync_cursor();
            self.inner.pointer_hovered(None, None);
            self.inner.lose_interest();
            self.inner.pointer_crossing(None, true);
        }
    }

    /// The window lost the keyboard while fingers on it go on (split screen, a floating window):
    /// ends a held key and a mouse button's press, whose release may never come here.
    pub fn keyboard_lost(&self) {
        self.held_key(HeldKey::End);
        self.cancel_mouse();
    }

    /// A selection handle drag started or ended; the menu hides while dragging and
    /// an editor's menu returns on release.
    pub fn text_handle_drag(&self, active: bool) {
        if self.inner.main().interaction.pen_down() {
            return;
        }
        if !active {
            self.inner.main().interaction.text_handle_released();
        }
        self.inner.set_handle_drag(active);
    }

    /// A double click at a device-pixel point selects the word of selectable text there.
    pub fn select_word_at(&self, point: [f32; 2]) {
        let effects = self
            .inner
            .main()
            .interaction
            .select_word_at(point[0], point[1]);
        self.inner.deliver(effects);
    }

    /// A secondary click at a device-pixel point opens the text menu of the static
    /// selection or focused editor there; false when there is none.
    pub fn context_menu(&self, point: [f32; 2]) -> bool {
        if self.inner.main().interaction.middle_down() {
            return false;
        }
        let scale = self
            .snapshot()
            .map_or(1.0, |s| s.scale)
            .max(f32::MIN_POSITIVE);
        self.inner
            .context_menu([point[0] / scale, point[1] / scale])
    }

    /// The user closed the text menu; a static selection is cleared with it.
    pub fn text_menu_dismissed(&self) {
        if self.inner.text_menu_dismissed() {
            self.clear_text_selection();
        }
    }

    /// A text menu item was chosen. Static-text actions run here and return true;
    /// an editor's run in the platform input connection.
    pub fn text_menu_action(&self, action: MenuAction) -> bool {
        let shown = self.inner.main().text_menu_shown();
        match shown {
            Some(TextMenu {
                target: MenuTarget::Text { identity },
                ..
            }) => match action {
                MenuAction::Copy => {
                    let host = self.downgrade();
                    self.copy_text_selection(move |text| {
                        if let (Some(host), Some(text)) = (host.upgrade(), text)
                            && !text.is_empty()
                        {
                            host.inner.copy_out(text, |_, _| {});
                        }
                    });
                    true
                }
                MenuAction::SelectAll => {
                    let identity = identity.to_string();
                    self.inner
                        .change_text_selection(move |session| session.select_all_texts(&identity));
                    true
                }
                _ => false,
            },
            _ => {
                if action != MenuAction::SelectAll {
                    self.inner.dismiss_editor_menu();
                }
                false
            }
        }
    }

    /// End pointer, press and long-press state, e.g. when focus or the window goes away.
    pub fn cancel(&self) {
        let effects = self.inner.main().interaction.cancel_all();
        self.inner.deliver(effects);
        self.inner.update_text_menu();
        let mut main = self.inner.main();
        main.pointer_down = false;
        main.release_seq = main.pointer_seq;
    }

    fn cancel_mouse(&self) {
        let page = self.inner.lifecycle.page();
        let effects = self.inner.main().interaction.cancel_mouse(page);
        self.inner.deliver(effects);
        self.inner.update_text_menu();
        let mut main = self.inner.main();
        main.pointer_down = main.interaction.pointers_down();
        if !main.pointer_down {
            main.release_seq = main.pointer_seq;
        }
    }

    /// A key moved system focus to the view: keyboard focus walks in and shows its ring. Never
    /// call it for focus a touch, a page switch or a returning window gave the view.
    pub fn focus_entered(&self, backward: bool) {
        let page = self.inner.lifecycle.page();
        let effects = self.inner.main().interaction.focus_entered(backward, page);
        self.inner.deliver(effects);
    }

    pub fn focus_left(&self) {
        self.held_key(HeldKey::End);
        let effects = self.inner.main().interaction.focus_left();
        self.inner.deliver(effects);
    }

    /// Touch exploration at a device-pixel point, or its end with `None`.
    pub fn explore(&self, point: Option<[f32; 2]>) -> bool {
        let (handled, effects) = self.inner.main().interaction.explore(point);
        self.inner.deliver(effects);
        handled
    }

    pub fn accessibility(&self, id: u32, action: AccessibilityAction) -> bool {
        if id == crate::semantics::projection::PROBLEMS_ID {
            return self.inner.problems_action(&action);
        }
        if let Some(handled) = self
            .static_text_action(id, &action)
            .or_else(|| self.editor_clipboard_action(id, &action))
        {
            return handled;
        }
        let page = self.inner.lifecycle.page();
        let label = format!("{action:?}");
        let (handled, effects, refusal) = {
            let mut main = self.inner.main();
            let (handled, effects) = main.interaction.accessibility(id, action, page);
            let refusal = (!handled).then(|| main.interaction.accessibility_refusal(id));
            (handled, effects, refusal)
        };
        if let Some(reason) = refusal {
            self.adapter().debug(&format!(
                "VIEW_A11Y: refused page={} id={id} action={label} reason={reason}",
                page.get()
            ));
        }
        self.inner.deliver(effects);
        handled && !self.inner.take_edit_failure()
    }

    /// Selection and Copy on selectable static text act on the session's text
    /// selection, not on an editor.
    fn static_text_action(&self, id: u32, action: &AccessibilityAction) -> Option<bool> {
        use crate::semantics::projection::Action;
        if !matches!(
            action,
            AccessibilityAction::SetSelection(..) | AccessibilityAction::Copy
        ) {
            return None;
        }
        let node = self
            .semantics(|projection, _| projection.and_then(|projection| projection.node(id)))
            .filter(|node| node.text_field.is_none())?;
        match *action {
            AccessibilityAction::SetSelection(start, end)
                if node.actions.contains(&Action::SetSelection) =>
            {
                let identity = self
                    .snapshot()?
                    .frame
                    .nodes
                    .get(node.index)?
                    .identity
                    .clone();
                let offset = |n: i32| u32::try_from(n).unwrap_or(0);
                self.set_text_selection(identity.to_string(), offset(start), offset(end));
                Some(true)
            }
            AccessibilityAction::Copy if node.text_selection.is_some() => {
                let host = self.downgrade();
                self.copy_text_selection(move |text| {
                    if let (Some(host), Some(text)) = (host.upgrade(), text)
                        && !text.is_empty()
                    {
                        host.inner.copy_out(text, |_, _| {});
                    }
                });
                Some(true)
            }
            AccessibilityAction::Copy => Some(false),
            _ => None,
        }
    }

    /// The WebView-shaped automation query over the presented frame.
    pub fn automation_query(
        &self,
        css: &str,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> Result<serde_json::Value, String> {
        self.automation_query_within(css, None, index, all, max_text)
    }

    /// [`Self::automation_query`], optionally restricted to descendants of `(scope_css, scope_index)`.
    pub fn automation_query_within(
        &self,
        css: &str,
        within: Option<(&str, usize)>,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> Result<serde_json::Value, String> {
        let found = {
            let main = self.inner.main();
            // A page that left the stack reads as the blank document a parked WebView loads.
            if main.interaction.parked() {
                return Ok(if all {
                    serde_json::json!({ "count": 0, "renderer": "gpu", "items": [] })
                } else {
                    serde_json::json!({
                        "exists": false, "renderer": "gpu", "index": index.unwrap_or(0), "count": 0,
                        "visible": false, "inViewport": false, "enabled": false, "editable": false,
                    })
                });
            }
            main.interaction
                .automation_query_within(css, within, index, all, max_text)?
        };
        // An off-screen List row is attached and visible outside the viewport, as in a WebView
        // DOM, so locators reveal it; its content waits until it draws.
        let missed = within.is_none() && found["count"] == 0 && (all || index.unwrap_or(0) == 0);
        if missed && self.inner.virtual_row(css).is_some() {
            let row = serde_json::json!({
                "exists": true, "virtual": true, "renderer": "gpu", "index": 0, "count": 1,
                "visible": true, "inViewport": false, "enabled": false, "editable": false,
            });
            return Ok(if all {
                serde_json::json!({ "count": 1, "renderer": "gpu", "items": [row] })
            } else {
                row
            });
        }
        Ok(found)
    }

    /// One automation request from the page driver:
    /// `{op: "query", css, index, all, maxText}` or
    /// `{op: "act", css, index, action: {kind: click|dblclick|fill|type|scroll|press|select|blur, text, key, value, force}}`,
    /// `{op: "hit", x, y, css?, index?}` (what a press at logical `x`, `y` reaches: `{node, inside}`),
    /// `{op: "tree"}`, `{op: "frame", windowMs?}` (presentation counters and frame pacing over
    /// the last `windowMs`) or `{op: "hud", on}` (draw frame statistics over the page).
    /// Screenshots belong to the adapter's presenter; `{op: "webCaptureReady", allowNotReady}`
    /// is their [`Self::web_capture_ready`] check for a platform that captures web views live.
    pub fn automation_request(
        &self,
        request: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use crate::interaction::view::AutomationAct;
        self.inner
            .automation_attached
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let css = request["css"].as_str().unwrap_or_default();
        let index = request["index"].as_u64().map(|i| i as usize);
        // No frame is coming from a page that stalled or sits under recovery chrome: a caller
        // waiting for one hears why at once.
        if matches!(
            request["op"].as_str(),
            Some("query" | "act" | "hit" | "tree" | "action" | "data" | "result")
        ) && let Some(error) = self.page_failure()
        {
            return Err(error);
        }
        match request["op"].as_str() {
            Some("webCaptureReady") => self
                .web_capture_ready(request["allowNotReady"] == true)
                .map(|()| serde_json::Value::Null),
            Some("query") => {
                let within = request["within"].as_object().and_then(|scope| {
                    let scope_css = scope.get("css")?.as_str()?;
                    let scope_index = scope.get("index")?.as_u64()? as usize;
                    Some((scope_css, scope_index))
                });
                self.automation_query_within(
                    css,
                    within,
                    index,
                    request["all"].as_bool().unwrap_or(false),
                    request["maxText"].as_u64().map(|n| n as usize),
                )
            }
            // What a press at logical (x, y) reaches, checked against `css`/`index` when given.
            Some("hit") => {
                let point = [
                    request["x"].as_f64().ok_or("hit needs x")? as f32,
                    request["y"].as_f64().ok_or("hit needs y")? as f32,
                ];
                self.inner.main().interaction.hit_check(css, index, point)
            }
            Some("act") => {
                let action = &request["action"];
                let string = |key: &str| action[key].as_str().unwrap_or_default().to_owned();
                let act = match action["kind"].as_str() {
                    Some("click") => AutomationAct::Click,
                    Some("fill") => AutomationAct::Fill(string("text")),
                    Some("type") => AutomationAct::Type(string("text")),
                    Some("scroll") => AutomationAct::ScrollIntoView,
                    Some("press") => AutomationAct::Press(string("key")),
                    Some("heldSpace") => AutomationAct::HeldSpace(
                        action["held"].as_bool().ok_or("heldSpace needs held")?,
                    ),
                    Some("select") => AutomationAct::SelectOption(string("value")),
                    Some("dblclick") => AutomationAct::DoubleClick,
                    Some("blur") => AutomationAct::Blur,
                    Some("action") => AutomationAct::Action(string("name")),
                    other => return Err(format!("E_NOT_SUPPORTED: automation action {other:?}")),
                };
                let force = action["force"].as_bool().unwrap_or(false);
                // The reply names a call; `result` reports once the worker applied the act.
                let call = self.automation_call()?;
                {
                    let mut main = self.inner.main();
                    main.act_call = Some((call, css.to_owned()));
                    main.act_fill = matches!(act, AutomationAct::Fill(_));
                }
                let acted = self.automate(css, index, act, force);
                let mut main = self.inner.main();
                let unclaimed = main.act_call.take().is_some();
                main.act_fill = false;
                match acted {
                    Err(error) => {
                        main.automation_calls.remove(&call);
                        Err(error)
                    }
                    Ok(()) => {
                        // Nothing reached the worker (fill, scroll, a local key): applied already.
                        if unclaimed && let Some(slot) = main.automation_calls.get_mut(&call) {
                            *slot = Some(Ok(serde_json::Value::Null));
                        }
                        Ok(serde_json::json!({ "call": call }))
                    }
                }
            }
            Some("tree") => self.inner.main().interaction.automation_tree(),
            Some("action") => self.automation_action(
                request["name"].as_str().unwrap_or_default(),
                request.get("args").filter(|args| !args.is_null()).cloned(),
            ),
            Some("data") => self.automation_data(),
            Some("result") => self.automation_result(request["call"].as_u64().unwrap_or(u64::MAX)),
            Some("inputSeq") => Ok(serde_json::json!({ "seq": self.inner.main().pointer_seq })),
            // Asked again with the `flight` it answered, until that is null.
            Some("owedFrame") => {
                // Without a size, or before its Logic has loaded, no frame can start.
                let can_draw =
                    self.inner.lifecycle.frame().is_some()
                        && self.inner.adapter.environment().is_some_and(|environment| {
                            environment.width > 0 && environment.height > 0
                        });
                if !can_draw {
                    return Ok(serde_json::json!({ "flight": null }));
                }
                let main = self.inner.main();
                let flight = match request["flight"].as_u64() {
                    Some(asked) => main
                        .owed_flight()
                        .and((main.presented_flight < asked).then_some(asked)),
                    None => main.owed_flight(),
                };
                Ok(serde_json::json!({ "flight": flight }))
            }
            Some("settle") => {
                let after = request["after"]
                    .as_u64()
                    .ok_or("E_INVALID_ARG: settle needs the input seq read before the press")?;
                let call = self.automation_call()?;
                let now = self.inner.adapter.now();
                let mut main = self.inner.main();
                if let Some(slot) = main.automation_calls.get_mut(&call) {
                    *slot = Some(Ok(serde_json::Value::Null));
                }
                main.settle_inputs.insert(call, (after, now));
                Ok(serde_json::json!({ "call": call }))
            }
            Some("frame") => Ok(self
                .inner
                .frame_metrics(request["windowMs"].as_u64().map(Duration::from_millis))),
            Some("hud") => {
                let on = request["on"]
                    .as_bool()
                    .ok_or("E_INVALID_ARG: hud takes `on: boolean`")?;
                self.set_hud(on);
                Ok(serde_json::json!({ "hud": on }))
            }
            Some("environment") => self.set_test_environment(request),
            Some("advanceMotion") => self.advance_motion(request),
            Some("advanceFrames") => self.advance_frames(request),
            Some("loseDevice") => self.lose_device((!css.is_empty()).then_some((css, index))),
            Some("advanceTime") => self.advance_time(request),
            Some("pinState") => {
                let hover = request["hover"]
                    .as_bool()
                    .ok_or("E_INVALID_ARG: pinState takes `hover: boolean`")?;
                self.pin_state(css, index, hover)
                    .map(|()| serde_json::Value::Null)
            }
            other => Err(format!("E_NOT_SUPPORTED: automation op {other:?}")),
        }
    }

    /// `{op: "advanceMotion", ms}` freezes the motion clock and advances it by `ms` milliseconds;
    /// `{op: "advanceMotion", clear: true}` restores real adapter time.
    fn advance_motion(&self, request: &serde_json::Value) -> Result<serde_json::Value, String> {
        let now = self.inner.adapter.now();
        let frozen_ms = {
            let mut main = self.inner.main();
            if request["clear"] == true {
                main.motion_clock.frozen = None;
                main.animation_timer += 1;
                None
            } else {
                let ms = request["ms"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .ok_or("E_INVALID_ARG: advanceMotion takes non-negative finite `ms` or `clear: true`")?;
                let base = main
                    .motion_clock
                    .frozen
                    .unwrap_or_else(|| now.max(main.motion_clock.high_water));
                let next = base.saturating_add(Duration::from_secs_f64(ms / 1000.0));
                main.motion_clock.frozen = Some(next);
                main.motion_clock.high_water = main.motion_clock.high_water.max(next);
                main.animation_timer += 1;
                main.dirty = true;
                Some(next.as_secs_f64() * 1000.0)
            }
        };
        self.inner.schedule();
        Ok(serde_json::json!({ "frozenMs": frozen_ms }))
    }

    /// `{op: "advanceFrames", count, deltaMs}`: on a still page, run `count` canvas frames
    /// `deltaMs` apart, one presented frame each; poll `result` until the last has presented.
    /// `{op: "loseDevice", css?, index?}`: lose the page's WebGPU devices, or only the one the
    /// matched canvas draws with, and end the canvas contexts on them; each canvas opens one
    /// replacement when the page is next about to show. Poll `result` for `{ devices, canvases }`.
    fn lose_device(
        &self,
        target: Option<(&str, Option<usize>)>,
    ) -> Result<serde_json::Value, String> {
        let canvas = target
            .map(|(css, index)| self.inner.main().interaction.canvas_target(css, index))
            .transpose()?;
        let call = self.automation_call()?;
        self.inner.work(
            Guard::Page(self.inner.lifecycle.page()),
            move |_, session| session.lose_gpu_canvases(canvas),
            move |inner, result| {
                let result =
                    result.unwrap_or_else(|| Err("E_PAGE_NOT_READY: the page went away".into()));
                if let Some(slot) = inner.main().automation_calls.get_mut(&call) {
                    *slot = Some(result);
                }
            },
        );
        Ok(serde_json::json!({ "call": call }))
    }

    fn advance_frames(&self, request: &serde_json::Value) -> Result<serde_json::Value, String> {
        let count = request["count"]
            .as_u64()
            .filter(|count| (1..=600).contains(count))
            .ok_or("E_INVALID_ARG: advanceFrames takes a count of 1 to 600")?;
        let delta = request["deltaMs"]
            .as_f64()
            .filter(|ms| ms.is_finite() && *ms >= 0.0 && *ms <= 1000.0)
            .ok_or("E_INVALID_ARG: advanceFrames takes deltaMs of 0 to 1000")?;
        if !self.inner.main().host_environment.still() {
            return Err("E_INVALID_STATE: advanceFrames steps a still page; pin view.environment({ still: true }) first".into());
        }
        let call = self.automation_call()?;
        let replaced = self
            .inner
            .main()
            .frame_steps
            .replace((call, count as u32, delta));
        if let Some((old, ..)) = replaced
            && let Some(slot) = self.inner.main().automation_calls.get_mut(&old)
        {
            *slot = Some(Err(
                "E_ACT_DROPPED: a later advanceFrames replaced it".into()
            ));
        }
        self.inner.step_frames();
        Ok(serde_json::json!({ "call": call }))
    }

    /// `{op: "pinState", css, index, hover}`: hold the match hovered as a resting pointer
    /// would (its `hover:` styles, an `interestFor` hint after the usual delay) until
    /// `hover: false`, a reload or a park; real pointer moves meanwhile do not replace it.
    pub fn pin_state(&self, css: &str, index: Option<usize>, hover: bool) -> Result<(), String> {
        let pin = if hover {
            Some(self.inner.main().interaction.hover_target(css, index)?)
        } else {
            None
        };
        self.inner.pin_hover(pin);
        Ok(())
    }

    /// `{op: "environment", appearance?: "light"|"dark", still?: bool, textScale?: number,
    /// contrast?: "standard"|"high"}` pins the page for a test run;
    /// `{op: "environment", clear: true}` restores it. Answers the override in force.
    fn set_test_environment(
        &self,
        request: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        if request["read"] == true {
            return Ok(self.test_environment_answer());
        }
        let test = if request["clear"] == true {
            None
        } else {
            let dark = match &request["appearance"] {
                serde_json::Value::Null => None,
                look if look == "dark" => Some(true),
                look if look == "light" => Some(false),
                _ => {
                    return Err(
                        "E_INVALID_ARG: environment appearance is \"light\" or \"dark\"".into(),
                    );
                }
            };
            let still = match &request["still"] {
                serde_json::Value::Null => false,
                still => still
                    .as_bool()
                    .ok_or("E_INVALID_ARG: environment still is a boolean")?,
            };
            let text_scale = match &request["textScale"] {
                serde_json::Value::Null => None,
                scale => Some(
                    scale
                        .as_f64()
                        .filter(|scale| environment::TEXT_SCALES.contains(scale))
                        .ok_or_else(|| {
                            format!(
                                "E_INVALID_ARG: environment textScale is a number from {} to {}",
                                environment::TEXT_SCALES.start(),
                                environment::TEXT_SCALES.end()
                            )
                        })? as f32,
                ),
            };
            let now = match &request["now"] {
                serde_json::Value::Null => None,
                now => Some(
                    now.as_f64()
                        .filter(|ms| ms.is_finite() && *ms >= 0.0)
                        .ok_or("E_INVALID_ARG: environment now is epoch milliseconds, 0 or more")?
                        as u64,
                ),
            };
            let high_contrast = match &request["contrast"] {
                serde_json::Value::Null => None,
                contrast if contrast == "high" => Some(true),
                contrast if contrast == "standard" => Some(false),
                _ => {
                    return Err(
                        "E_INVALID_ARG: environment contrast is \"standard\" or \"high\"".into(),
                    );
                }
            };
            let glass = match &request["glass"] {
                serde_json::Value::Null => None,
                tier => Some(
                    tier.as_str()
                        .and_then(crate::scene::glass::GlassTier::parse)
                        .ok_or("E_INVALID_ARG: environment glass is \"solid\" or \"glass\"")?,
                ),
            };
            #[cfg(not(feature = "dev"))]
            if glass.is_some() {
                return Err("E_NOT_SUPPORTED: a glass lock needs a dev build".into());
            }
            Some(environment::TestOverride {
                dark,
                still,
                text_scale,
                high_contrast,
                now,
                #[cfg(feature = "dev")]
                glass,
            })
        };
        let (changed, restart, repin) = {
            let mut main = self.inner.main();
            // A pin the cap would clamp would test a text size the page never shows.
            let max = main.host_environment.max_text_scale();
            if let Some(scale) = test
                .and_then(|test| test.text_scale)
                .filter(|scale| *scale > max)
            {
                return Err(format!(
                    "E_INVALID_ARG: environment textScale {scale} is above this page's maxTextScale {max} (lxapp.json, default 2); raise maxTextScale to test it"
                ));
            }
            let was_still = main.host_environment.still();
            // A pinned clock stands; `still` alone stops the clock where it is.
            let pin = match test {
                Some(environment::TestOverride { now: Some(now), .. }) => Some(now),
                Some(test) if test.still => main.clock.pin.or_else(|| Some(clock::wall_ms())),
                _ => None,
            };
            let repin = (pin != main.clock.pin).then_some(pin);
            let changed = main.host_environment.set_test(test);
            let still = main.host_environment.still();
            if still {
                main.caret.hidden = false;
            }
            // A caret held steady blinks again once the page is no longer still.
            let restart = (was_still && !still && main.caret.running).then(|| {
                main.caret.timer += 1;
                main.caret.timer
            });
            (changed, restart, repin)
        };
        if let Some(pin) = repin {
            self.inner.pin_clock(pin);
        }
        // `still` holds timers and `closeAfterMs` countdowns; letting go resumes them.
        self.inner.sync_timers();
        self.inner.sync_autoclose();
        if let Some(timer) = restart {
            self.inner.blink(timer);
        }
        if changed {
            self.inner.revive();
            self.environment_changed();
        }
        Ok(self.test_environment_answer())
    }

    /// The pin in force, with the presented frame's text scale table, language and theme fonts,
    /// which a visual baseline records.
    fn test_environment_answer(&self) -> serde_json::Value {
        let main = self.inner.main();
        let test = main.host_environment.test();
        let presented = main.presented_environment.as_ref().map(|env| &env.value);
        let appearance = |dark: bool| if dark { "dark" } else { "light" };
        serde_json::json!({
            "appearance": test.and_then(|test| test.dark).map(appearance),
            "still": test.is_some_and(|test| test.still),
            "now": test.and_then(|test| test.now),
            "contrast": test
                .and_then(|test| test.high_contrast)
                .map(|high| if high { "high" } else { "standard" }),
            "textScale": presented.and_then(|env| env.text_scale.clone()),
            "language": presented.map(|env| env.language.clone()),
            "fonts": presented
                .and_then(|env| env.scales.as_ref())
                .and_then(crate::protocol::scales::font_names),
            "glass": main.host_environment.glass_lock().map(crate::scene::glass::GlassTier::name),
        })
    }

    fn automation_call(&self) -> Result<u64, String> {
        let mut main = self.inner.main();
        if main.disposed {
            return Err("E_PAGE_NOT_READY: the page is disposed".into());
        }
        if main.interaction.parked() {
            return Err("E_PAGE_NOT_READY: the page is parked (it left the stack)".into());
        }
        // A caller that gave up never polls again: past the cap the oldest call expires.
        while main.automation_calls.len() >= 64 {
            if let Some((old, _)) = main.automation_calls.pop_first() {
                main.settle_after.remove(&old);
                main.settle_inputs.remove(&old);
            }
        }
        main.next_automation_call += 1;
        let call = main.next_automation_call;
        main.automation_calls.insert(call, None);
        Ok(call)
    }

    /// Call page action `name` as `view.actions[name](args)` would; poll `result` for its outcome.
    fn automation_action(
        &self,
        name: &str,
        args: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, String> {
        if !self.inner.logic {
            return Err("VIEW_ACTION: this page has no Logic".into());
        }
        let call = self.automation_call()?;
        let name = name.to_owned();
        self.inner.activate(
            self.inner.lifecycle.page(),
            false,
            Box::new(move |session| session.automation_action(call, &name, args.as_ref())),
        );
        Ok(serde_json::json!({ "call": call }))
    }

    /// Read the page's current `view.data`; poll `result` for it.
    fn automation_data(&self) -> Result<serde_json::Value, String> {
        let call = self.automation_call()?;
        self.inner.work(
            Guard::Page(self.inner.lifecycle.page()),
            |_, session| Ok(session.automation_data()),
            move |inner, result| {
                if let Some(slot) = inner.main().automation_calls.get_mut(&call) {
                    *slot = Some(
                        result
                            .unwrap_or_else(|| Err("E_PAGE_NOT_READY: the page went away".into())),
                    );
                }
            },
        );
        Ok(serde_json::json!({ "call": call }))
    }

    /// `done` once the call answered and the frame its changes produced is committed.
    fn automation_result(&self, call: u64) -> Result<serde_json::Value, String> {
        let now = self.inner.adapter.now();
        let mut main = self.inner.main();
        let left = !main.visible || main.interaction.parked() || main.disposed;
        if let Some(&(after, began)) = main.settle_inputs.get(&call) {
            // A menu can take the up without sending a cancel. Only a missing press times out.
            let arrived = main.pointer_seq > after;
            let ended = main.release_seq > after || (arrived && left);
            if !ended && now.saturating_sub(began) < PRESS_GRACE {
                return Ok(serde_json::json!({ "done": false }));
            }
            main.settle_inputs.remove(&call);
            if !arrived {
                main.automation_calls.remove(&call);
                return Err("E_TIMEOUT: the press never reached the page".into());
            }
        }
        // Work the answer started that has not reached the main thread yet.
        let quiet = main.activating == 0 && main.inputs_in_flight == 0;
        let after = if quiet && matches!(main.automation_calls.get(&call), Some(Some(_))) {
            let next = main.next_flight + 1;
            *main.settle_after.entry(call).or_insert(next)
        } else {
            u64::MAX
        };
        // A page that left (parked) or is not on screen commits no further frame: what its
        // worker already ran is the answer, as when a click navigates away or a dialog covers it.
        // Otherwise nothing is coming, or a frame started after the answer presented and the
        // session saw no animation still running; newer Logic state meanwhile does not count.
        let shown = (!main.dirty && !main.busy()) || (main.acked_flight >= after && !main.moving);
        // An update that failed is the act's outcome: the frame it waited for never comes.
        let failed = main.failure.is_some();
        let settled = quiet && (shown || failed || left);
        if settled || matches!(main.automation_calls.get(&call), Some(Some(Err(_))) | None) {
            main.settle_after.remove(&call);
        }
        match main.automation_calls.get(&call) {
            None => Err(format!(
                "E_NOT_SUPPORTED: automation call {call} expired or was never made"
            )),
            Some(Some(Err(_))) => Err(main
                .automation_calls
                .remove(&call)
                .flatten()
                .unwrap()
                .unwrap_err()),
            Some(Some(_)) if settled => match main.automation_calls.remove(&call).flatten() {
                Some(Ok(value)) => Ok(serde_json::json!({ "done": true, "value": value })),
                Some(Err(error)) => Err(error),
                None => unreachable!(),
            },
            Some(_) => Ok(serde_json::json!({ "done": false })),
        }
    }

    /// Run a locator action through the assistive input paths.
    pub fn automate(
        &self,
        css: &str,
        index: Option<usize>,
        act: crate::interaction::view::AutomationAct,
        force: bool,
    ) -> Result<(), String> {
        let page = self.inner.lifecycle.page();
        let scroll = act == crate::interaction::view::AutomationAct::ScrollIntoView;
        // Bound first: the guard must drop before the miss path locks again.
        let result = self
            .inner
            .main()
            .interaction
            .automate(css, index, act, force, page);
        let effects = match result {
            Ok(effects) => effects,
            Err(error) if error.starts_with("Element not found") && index.unwrap_or(0) == 0 => {
                // An off-screen List row: scroll its list there; the action retries once it draws.
                let Some((list, offset)) = self.inner.virtual_row(css) else {
                    return Err(error);
                };
                self.inner.main().interaction.scroll_list_to(&list, offset);
                self.inner.deliver(vec![
                    crate::interaction::view::Effect::StopFling,
                    crate::interaction::view::Effect::Redraw,
                ]);
                return if scroll {
                    Ok(())
                } else {
                    Err(format!(
                        "Element not interactable: {css} is outside the viewport"
                    ))
                };
            }
            Err(error) => return Err(error),
        };
        self.inner.deliver(effects);
        if self.inner.take_edit_failure() {
            return Err(format!("Element not editable: {css} refused the edit"));
        }
        Ok(())
    }

    /// Drag the static-text selection's anchor (0) or focus (1) end to a logical point.
    /// Held near the edge of a scroll around its text, the end scrolls it until the handle is
    /// let go (`text_handle_drag(false)`) or moves away.
    pub fn move_text_selection(&self, identity: String, which: u8, point: [f32; 2]) {
        let point = {
            let mut main = self.inner.main();
            if !main.text_menu.dragging {
                return;
            }
            main.interaction.text_handle_moved(which, point)
        };
        self.inner.change_text_selection(move |session| {
            session.move_text_selection(&identity, which as usize, point)
        });
        self.inner.select_scroll_later();
    }

    /// Select All from the static-text selection: every selectable text in its root (the
    /// dialog or popover it is in, else the page). False when there is no such selection.
    pub fn select_all_text(&self) -> bool {
        let Some(identity) = self.snapshot().and_then(|s| {
            s.frame
                .nodes
                .iter()
                .find(|n| n.input.is_none() && n.text_selection.is_some())
                .map(|n| n.identity.to_string())
        }) else {
            return false;
        };
        self.inner
            .change_text_selection(move |session| session.select_all_texts(&identity));
        true
    }

    /// Select UTF-16 `start..end` of a selectable text node (accessibility).
    pub fn set_text_selection(&self, identity: String, start: u32, end: u32) {
        self.inner.change_text_selection(move |session| {
            session.set_text_selection(&identity, start, end)
        });
    }

    /// The selected text for Copy, then the selection is dropped.
    pub fn copy_text_selection(&self, reply: impl FnOnce(Option<String>) + Send + 'static) {
        let page = self.inner.lifecycle.page();
        self.inner.work(
            Guard::Page(page),
            |_, session| {
                let text = session.selected_text();
                Ok((text, session.clear_text_selection()))
            },
            move |inner, result| {
                let (text, cleared) = match result {
                    Some(Ok(done)) => done,
                    _ => (None, false),
                };
                if cleared && inner.lifecycle.is_current_page(page) {
                    inner.main().dirty = true;
                    inner.schedule();
                }
                reply(text);
            },
        );
    }

    /// Drop the static-text selection, e.g. when its action mode is dismissed.
    pub fn clear_text_selection(&self) {
        self.inner
            .change_text_selection(|session| Ok(session.clear_text_selection()));
    }

    /// Advance a fling; returns false once the region stops moving.
    pub fn scroll_by(&self, region: &str, delta_px: f32) -> bool {
        let changed = self.inner.main().interaction.scroll_by(region, delta_px);
        if changed {
            self.inner.schedule();
            self.inner.snap_later();
        }
        changed
    }

    pub fn can_scroll_vertically(&self, direction: i32) -> bool {
        self.inner
            .main()
            .interaction
            .can_scroll_vertically(direction)
    }

    /// [`Self::can_scroll_vertically`] for the regions under a device-pixel point, when
    /// no touch is down (wheel and trackpad input).
    pub fn can_scroll_vertically_at(&self, point: [f32; 2], direction: i32) -> bool {
        self.inner
            .main()
            .interaction
            .can_scroll_vertically_at(point[0], point[1], direction)
    }

    pub fn can_scroll_horizontally_at(&self, point: [f32; 2], direction: i32) -> bool {
        self.inner
            .main()
            .interaction
            .can_scroll_horizontally_at(point[0], point[1], direction)
    }

    pub fn holds_touches(&self) -> bool {
        self.inner.main().interaction.holds_touches()
    }

    pub fn keyboard_focus(&self) -> Option<usize> {
        self.inner.main().interaction.keyboard_focus()
    }

    /// Read the presented semantic projection and the accessibility focus.
    /// `read` must not call back into the host.
    pub fn semantics<T>(&self, read: impl FnOnce(Option<&Projection<'_>>, Option<u32>) -> T) -> T {
        let main = self.inner.main();
        let projection = main.interaction.semantics();
        read(projection.as_ref(), main.interaction.accessibility_focus())
    }

    pub fn snapshot(&self) -> Option<Arc<FrameSnapshot>> {
        self.inner.main().snapshot.clone()
    }

    /// The last failure still shown, if any.
    pub fn failure(&self) -> Option<Failure> {
        self.inner.main().failure.clone()
    }

    /// What automation hears from a page that failed before presenting a frame.
    pub fn first_frame_failure(&self) -> Option<String> {
        let main = self.inner.main();
        main.failure
            .as_ref()
            .filter(|failure| !failure.retained)
            .map(failure_answer)
    }

    /// What automation hears from a page no frame is coming from: rendering stalled, or
    /// recovery chrome covers it. A failure that still retries under its kept frame is `None`.
    pub fn page_failure(&self) -> Option<String> {
        let main = self.inner.main();
        main.failure
            .as_ref()
            // A handler that failed loudly fails the spec that drove it, though its frame stays.
            .filter(|failure| {
                main.stalled_at.is_some()
                    || failure.covers_page()
                    || failure.error.starts_with("VIEW_HANDLER")
            })
            .map(failure_answer)
    }

    /// An input-method protocol request; `reply` runs on the main thread with
    /// the session's JSON reply, or `None` after a failure. Stale requests never reply.
    pub fn input(&self, request: String, reply: impl FnOnce(Option<String>) + Send + 'static) {
        self.inner.input(request, Box::new(reply));
    }

    /// The focused editor's text state; `None` when no editor is connected.
    /// `eligible` is whether the caret may blink (window focused, page active).
    pub fn caret(&self, eligible: bool, state: Option<CaretState>) {
        self.inner.caret(eligible, state);
    }

    /// Whether the caret paints in the next frame.
    pub fn caret_visible(&self) -> bool {
        !self.inner.main().caret.hidden
    }

    /// Image bytes for a request from `ImageProvider::fetch`. Any thread.
    pub fn image_loaded(&self, id: u64, bytes: Result<Vec<u8>, String>) {
        let inner = self.inner.clone();
        self.inner
            .adapter
            .post(Box::new(move || inner.image_loaded(id, bytes)));
    }
}

impl<A: PlatformAdapter> Inner<A> {
    /// Main thread: run `wake` after `delay` while the page keeps its host. It holds the host
    /// weakly: a closed page's timer must not keep its host, and so its View worker, alive.
    pub(super) fn after(
        self: &Arc<Self>,
        delay: Duration,
        wake: impl FnOnce(&Arc<Self>) + Send + 'static,
    ) {
        self.adapter.post_after(delay, self.weakly(wake));
    }

    /// Runs the next step of a motion the host drives.
    pub(super) fn after_step(self: &Arc<Self>, wake: impl FnOnce(&Arc<Self>) + Send + 'static) {
        self.adapter
            .post_step(self.motion_step(), self.weakly(wake));
    }

    fn weakly(
        self: &Arc<Self>,
        wake: impl FnOnce(&Arc<Self>) + Send + 'static,
    ) -> crate::platform::Task {
        let host = Arc::downgrade(self);
        Box::new(move || {
            if let Some(host) = host.upgrade() {
                wake(&host);
            }
        })
    }

    /// An input reached the page now; a platform timestamp given just before wins.
    fn input_now(&self) {
        let at = self.adapter.now();
        self.main().telemetry.stats.input(at);
    }

    fn main(&self) -> MutexGuard<'_, Main<A::Frame>> {
        self.main
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// Puts `text`, not a page's own, on the clipboard; `then` hears whether it is there.
    fn copy_out(
        self: &Arc<Self>,
        text: String,
        then: impl FnOnce(&Arc<Self>, bool) + Send + 'static,
    ) {
        let inner = self.clone();
        let done = ClipboardDone::new(move |done| {
            let host = inner.clone();
            inner.adapter.post(Box::new(move || then(&host, done)));
        });
        self.adapter
            .write_clipboard(&ClipboardContent { text, html: None }, done);
    }

    pub(super) fn motion_now(&self) -> Duration {
        let now = self.adapter.now();
        let main = self.main();
        main.motion_clock
            .frozen
            .unwrap_or_else(|| now.max(main.motion_clock.high_water))
    }

    pub(super) fn motion_frozen(&self) -> bool {
        self.main().motion_clock.frozen.is_some()
    }

    fn frame_is_current(&self) -> bool {
        if self.stale.0.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        let Some(mut environment) = self.adapter.environment() else {
            return false;
        };
        let main = self.main();
        main.host_environment.complete(&mut environment);
        main.presented_environment
            .as_ref()
            .is_some_and(|presented| main.host_environment.same_at_rest(presented, &environment))
    }

    fn current(&self, guard: Guard) -> bool {
        match guard {
            Guard::Page(page) => self.lifecycle.is_current_page(page),
            Guard::Connection(connection) => self.lifecycle.is_current_connection(connection),
        }
    }

    fn pause_sensors(&self) {
        if let Some(link) = self.sensors.lock().unwrap().upgrade() {
            link.lock().unwrap().bind(None);
        }
    }
    fn bind_sensors(&self, session: &ViewSession) {
        let link = &session.timers.sensors;
        let mut previous = self.sensors.lock().unwrap();
        // Serialize the visibility read with unbinding, so a racing job
        // cannot put the old owner back after a hide.
        let visible = {
            let main = self.main();
            main.visible && !main.disposed && main.reveal.counts_frames()
        };
        if !previous.ptr_eq(&Arc::downgrade(link)) {
            if let Some(old) = previous.upgrade() {
                old.lock().unwrap().bind(None);
            }
            *previous = Arc::downgrade(link);
        }
        let generation = self
            .session_connection
            .load(std::sync::atomic::Ordering::SeqCst);
        let owner = self
            .adapter
            .sensor_owner()
            .filter(|_| visible)
            .map(|token| (token, generation));
        link.lock().unwrap().bind(owner);
    }

    /// Worker only: whether `session`'s handler failures fail the page, from before its next job.
    fn set_loudness(&self, session: &mut ViewSession) {
        let attached = self
            .automation_attached
            .load(std::sync::atomic::Ordering::Relaxed);
        session.loud = crate::session::loud_failures(attached);
    }

    /// Run `job` on the worker against this page's session, then `done` on the
    /// main thread with its result, or `None` when `guard` went stale first.
    fn work<R: Send + 'static>(
        self: &Arc<Self>,
        guard: Guard,
        job: impl FnOnce(&Arc<Self>, &mut ViewSession) -> Result<R, String> + Send + 'static,
        done: impl FnOnce(&Arc<Self>, Option<Result<R, String>>) + Send + 'static,
    ) {
        self.work_at(false, guard, job, done);
    }

    /// `background` work waits until no shown page has work queued on the shared worker.
    fn work_at<R: Send + 'static>(
        self: &Arc<Self>,
        background: bool,
        guard: Guard,
        job: impl FnOnce(&Arc<Self>, &mut ViewSession) -> Result<R, String> + Send + 'static,
        done: impl FnOnce(&Arc<Self>, Option<Result<R, String>>) + Send + 'static,
    ) {
        let inner = self.clone();
        let run = move |app: &mut crate::ViewApp| {
            panics::watch();
            // No session means the load failed and showed why; a later job has nothing to run on.
            let id = *inner.page.lock().unwrap_or_else(|p| p.into_inner());
            let (mut asked_frame, mut yielded) = (false, false);
            let mut writes = Vec::new();
            let page = inner.lifecycle.page();
            let result = id.filter(|_| inner.current(guard)).map(|id| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let session = app.page(id)?;
                    inner.set_loudness(session);
                    session.set_shown_time(inner.shown_ms());
                    inner.bind_sensors(session);
                    crate::session::std_timers::set_host_now(inner.adapter.now());
                    let framed = session.words.marked(crate::engine::words::FRAME);
                    let result = job(&inner, session);
                    asked_frame = !framed && session.words.marked(crate::engine::words::FRAME);
                    if let Some(due) = session.take_timer_due() {
                        inner.timers_reported(due);
                    }
                    if let Some(due) = session.take_standard_due() {
                        inner.standard_reported(due);
                    }
                    writes = session.take_clipboard_writes();
                    let wanted = session.take_fetches();
                    if !wanted.is_empty() {
                        inner.fetches_wanted(wanted);
                    }
                    for decode in session.take_bitmap_decodes() {
                        inner.decode_bitmap(decode);
                    }
                    for encode in session.take_offscreen2d_encodes() {
                        inner.encode_offscreen2d(encode);
                    }
                    #[cfg(feature = "gpu")]
                    for poller in session.take_gpu_pollers() {
                        inner.poll_gpu(poller);
                    }
                    yielded = session.take_yield();
                    inner.webview_commands(session.take_webview_commands());
                    #[cfg(feature = "audio")]
                    inner.audio_after_job(session);
                    result
                }))
                .unwrap_or_else(|panic| Err(panics::describe(panic)))
            });
            let host = inner.clone();
            inner.adapter.post(Box::new(move || {
                // A frame callback queued by a job that changed nothing: no frame would come
                // for it unless one is already on its way.
                if asked_frame && !host.main().animating {
                    host.schedule();
                }
                done(&host, result);
                // After `done`, which keeps what waits for them.
                host.write_clipboard(page, writes);
                // After `done`, whose frame for what the job changed then reaches the worker
                // first: as in a browser, a yield's continuation waits behind a due frame.
                if yielded {
                    host.yield_asked();
                }
            }));
        };
        if background {
            self.worker.run_background(run);
        } else {
            self.worker.run(run);
        }
    }

    fn load(self: &Arc<Self>, source: Option<String>) {
        // Read before `main` is locked: the adapter is never called under it.
        let opened_at = self.adapter.now();
        let (page, source, effects, cancelled) = {
            let mut main = self.main();
            if main.disposed {
                return;
            }
            if let Some(source) = source {
                main.source = source;
            }
            main.animation_timer += 1;
            main.bootstrap_timer += 1;
            main.failure = None;
            main.failure_left = None;
            main.swap_failure = None;
            main.failure_repeats = 0;
            main.panics = 0;
            main.stalled_at = None;
            let page = self.lifecycle.load();
            main.telemetry.opened(opened_at);
            main.glass_watch = Default::default();
            main.has_liquid_glass = false;
            main.glass_lights = glass::Lights::default();
            main.glass_pointer = None;
            main.glass_press = None;
            main.glass_cell = glass::Cell::default();
            main.solid_by_size.clear();
            main.snapshot = None;
            // The surface still holds the previous instance's frame; it is not this page's.
            main.presented_environment = None;
            self.stale
                .0
                .store(false, std::sync::atomic::Ordering::SeqCst);
            main.forget_frames();
            main.dirty = true;
            main.caret.stop();
            main.styled_press = None;
            main.styled_hover = None;
            main.styled_focus = (None, false);
            main.replied_input = 0;
            main.reconciled = 0;
            (main.text_changes, main.told_changes) = (0, 0);
            main.interest.reset();
            main.autoclose.reset();
            main.webviews.reset();
            let effects = main.interaction.reset();
            main.interaction.set_inert(false);
            let mut cancelled = main.images.inflight_tokens();
            cancelled.extend(main.fonts.drain().map(|(token, _)| token));
            main.images.clear();
            (page, main.source.clone(), effects, cancelled)
        };
        self.timers().reset();
        log::info!(target: "lingxia_view", "recovery cleared: the page reloads");
        self.adapter.recovery(None);
        self.drop_held_input();
        self.adapter.reset();
        // A reload abandons what was entered: nothing to save.
        self.main().autofillable = false;
        self.adapter.clear_webviews();
        self.deliver(effects);
        for token in cancelled {
            self.adapter.cancel(token);
        }
        let inner = self.clone();
        let logic = self.logic;
        self.worker.run(move |app| {
            panics::watch();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut slot = inner.page.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(old) = slot.take() {
                    app.discard(old);
                }
                if !inner.lifecycle.is_current_page(page) {
                    return Ok(None);
                }
                let host = std::sync::Arc::downgrade(&inner);
                let console: crate::engine::console::ConsoleSink =
                    std::sync::Arc::new(move |level, message: &str| {
                        if let Some(host) = host.upgrade() {
                            host.adapter.console(level, message);
                        }
                    });
                crate::session::std_timers::set_host_now(inner.adapter.now());
                let created = app.create_with_console(&source, logic, Some(console))?;
                let scope = app.page(created)?.webview_scope();
                if let Some(due) = app.page(created)?.take_standard_due() {
                    inner.standard_reported(due);
                }
                *slot = Some(created);
                Ok(Some(scope))
            }))
            .unwrap_or_else(|panic| Err(panics::describe(panic)));
            let host = inner.clone();
            inner.adapter.post(Box::new(move || match result {
                Ok(Some(scope)) if !host.main().disposed && host.lifecycle.loaded(page) => {
                    host.main().webviews.set_scope(scope);
                    // The loaded page learns whether it shows: a WebGPU canvas opens only then.
                    let visible = host.main().visible && !host.window_stopped();
                    host.hide_videos(!visible);
                    host.adapter.loaded();
                    host.main().dirty = true;
                    host.main().spare_due = true;
                    host.schedule();
                    host.load_fonts(page);
                }
                Ok(_) => {}
                Err(error) if host.lifecycle.is_current_page(page) => host.fail(error),
                Err(_) => {}
            }));
        });
    }

    fn park(self: &Arc<Self>) {
        let (page, effects, cancelled) = {
            let mut main = self.main();
            if main.disposed {
                return;
            }
            main.animation_timer += 1;
            main.bootstrap_timer += 1;
            main.failure = None;
            main.failure_left = None;
            main.failure_repeats = 0;
            main.panics = 0;
            main.stalled_at = None;
            main.telemetry.stats.abandon_reveal();
            let page = self.lifecycle.park();
            main.snapshot = None;
            main.presented_environment = None;
            self.stale
                .0
                .store(false, std::sync::atomic::Ordering::SeqCst);
            main.forget_frames();
            main.dirty = true;
            main.caret.stop();
            main.styled_press = None;
            main.styled_hover = None;
            main.styled_focus = (None, false);
            main.interest.reset();
            main.autoclose.reset();
            main.webviews.reset();
            // Input stops; automation reads a parked page as blank.
            let effects = main.interaction.park();
            for slot in main.automation_calls.values_mut() {
                slot.get_or_insert_with(|| Err("E_PAGE_NOT_READY: the page was parked".into()));
            }
            let cancelled = main.images.inflight_tokens();
            main.images.clear();
            (page, effects, cancelled)
        };
        self.timers().reset();
        log::info!(target: "lingxia_view", "recovery cleared: the page is parked");
        self.drop_held_input();
        self.adapter.recovery(None);
        self.adapter.clear_webviews();
        self.deliver(effects);
        for token in cancelled {
            self.adapter.cancel(token);
        }
        self.work(
            Guard::Page(page),
            |_, session| session.reset(),
            move |inner, result| {
                if let Some(Err(error)) = result
                    && inner.lifecycle.is_current_page(page)
                {
                    inner.fail(error);
                }
            },
        );
    }

    fn dispose(self: &Arc<Self>) {
        let (effects, cancelled) = {
            let mut main = self.main();
            if main.disposed {
                return;
            }
            main.disposed = true;
            main.animation_timer += 1;
            main.bootstrap_timer += 1;
            // A pending tick or reveal wait would keep posting itself, and this page, alive.
            main.clock.stop();
            main.reveal.cancel();
            main.forget_frames();
            main.caret.stop();
            main.webviews.reset();
            // Its connection ends with it; no frame will release these.
            main.acks.clear();
            for slot in main.automation_calls.values_mut() {
                slot.get_or_insert_with(|| Err("E_PAGE_NOT_READY: the page was closed".into()));
            }
            let effects = main.interaction.cancel_all();
            let cancelled = main.images.inflight_tokens();
            main.images.clear();
            (effects, cancelled)
        };
        self.drop_held_input();
        self.pause_sensors();
        self.timers().reset();
        // Queued input never runs now, and its closures may hold this host: drop them here, as
        // its follow-up might never reach a main thread that is gone.
        let input = std::mem::take(&mut *self.input.lock().unwrap_or_else(|p| p.into_inner()));
        drop(input);
        self.adapter.clear_webviews();
        self.deliver(effects);
        self.lifecycle.dispose();
        let cancelled = cancelled.into_iter().chain(self.take_fetch_tokens());
        for token in cancelled.chain(self.take_font_fetches()) {
            self.adapter.cancel(token);
        }
        let inner = self.clone();
        self.worker.run(move |app| {
            if let Some(id) = inner.page.lock().unwrap_or_else(|p| p.into_inner()).take() {
                app.discard(id);
            }
        });
    }

    /// A hidden page's videos hold still: no decoding, no frames, the same place when it shows.
    fn hide_videos(self: &Arc<Self>, hidden: bool) {
        let inner = self.clone();
        self.worker.run(move |app| {
            let Some(id) = *inner.page.lock().unwrap_or_else(|p| p.into_inner()) else {
                return;
            };
            if let Ok(session) = app.page(id) {
                crate::renderer::video_hidden(session.video_scope(), hidden);
                // A hidden page's own contexts fall silent; shown, they play on.
                #[cfg(feature = "audio")]
                if let Err(error) = session.audio_visible(!hidden) {
                    log::warn!(target: "lingxia_view", "VIEW_AUDIO: {error}");
                }
                // About to show: WebGPU canvases open contexts and take resizes as next tasks.
                if let Err(error) = session.gpu_canvas_visible(!hidden) {
                    log::warn!(target: "lingxia_view", "VIEW_CANVAS: {error}");
                }
                if session.take_yield() {
                    inner.yield_asked();
                }
            }
        });
    }

    fn set_visible(self: &Arc<Self>, visible: bool) {
        let (disposed, shown) = {
            let mut main = self.main();
            let shown = visible && !main.visible;
            if !visible && main.visible {
                // The page coming in builds first; this page's catch-up waits for its frame.
                self.worker.hold();
                main.catch_up |= main.glass_cell.is_lens();
                main.glass_cell = glass::Cell::default();
            }
            // Its catch-up frame waits behind a hold kept for the page coming in, which is
            // now this one.
            if shown && main.in_flight.is_some_and(|flight| flight.background) {
                self.worker.release();
            }
            main.visible = visible;
            (main.disposed, shown)
        };
        if !visible {
            self.pause_sensors();
        }
        // Hosts without the reveal protocol show a page by making it visible.
        if shown && !disposed {
            let at = self.adapter.now();
            let current = self.frame_is_current();
            let mut main = self.main();
            main.shown_at = at;
            main.telemetry.stats.reveal_started(at);
            if current {
                main.telemetry.stats.reveal_current(at);
            }
        }
        self.lifecycle.set_visible(visible && !disposed);
        self.hide_videos(!visible || self.window_stopped());
        // A page discarded while away (a script interrupted at the limit) reloads on return
        // rather than showing its failure until someone retries.
        let reload = shown
            && !disposed
            && self
                .main()
                .failure
                .as_ref()
                .is_some_and(|failure| failure.recovery.retry == Retry::Reload);
        let owed = shown && !disposed && !reload && {
            let mut main = self.main();
            std::mem::take(&mut main.recovery_owed) && main.failure.is_some()
        };
        if owed && let Some(failure) = self.main().failure.clone() {
            log::info!(target: "lingxia_view", "recovery shown again on first show: {}", failure.error);
            self.adapter.recovery(Some(&failure));
        }
        if reload {
            log::info!(target: "lingxia_view", "shown again after a discarded session: reloading");
            self.retry();
        } else if visible {
            self.pump_images();
            self.schedule();
        } else {
            // A page pushed over this one, or a tab switched away, takes the keyboard with it;
            // a stopped window keeps the field focused for its return.
            if !self.window_stopped() {
                self.adapter.activation();
            }
            self.end_blank(self.adapter.now());
            // Nothing presents while hidden: held writes are acknowledged now.
            self.release_acks(u64::MAX);
            self.park_animations();
            self.hide_pictures();
            self.clear_text_selection();
            self.adapter.release_transient();
        }
    }

    /// Run a selection change on the worker; a change repaints.
    fn change_text_selection(
        self: &Arc<Self>,
        change: impl FnOnce(&mut ViewSession) -> Result<bool, String> + Send + 'static,
    ) {
        let page = self.lifecycle.page();
        self.work(
            Guard::Page(page),
            move |_, session| change(session),
            move |inner, result| {
                if matches!(result, Some(Ok(true))) && inner.lifecycle.is_current_page(page) {
                    inner.main().dirty = true;
                    inner.schedule();
                }
            },
        );
    }

    /// A hidden page keeps no selection: its kept frame catches up without the handles.
    fn clear_text_selection(self: &Arc<Self>) {
        let page = self.lifecycle.page();
        self.work(
            Guard::Page(page),
            |_, session| {
                session.typing = Default::default();
                Ok(session.clear_text_selection())
            },
            move |inner, result| {
                if !matches!(result, Some(Ok(true))) || !inner.lifecycle.is_current_page(page) {
                    return;
                }
                {
                    let mut main = inner.main();
                    main.dirty = true;
                    main.catch_up |= !main.visible;
                }
                inner.schedule();
            },
        );
    }

    fn retry(self: &Arc<Self>) {
        let Some(failure) = self.main().failure.clone() else {
            return;
        };
        {
            let mut main = self.main();
            main.stalled_at = None;
            main.failure_repeats = 0;
            main.failure_left = None;
            main.panics = 0;
            main.retried = true;
        }
        match failure.recovery.retry {
            Retry::None => {}
            Retry::Redraw => {
                self.main().dirty = true;
                self.schedule();
            }
            Retry::Reload => self.load(None),
            Retry::Wait => {
                self.main().failure = None;
                log::info!(target: "lingxia_view", "recovery cleared: keep waiting");
                self.adapter.recovery(None);
                self.watch_bootstrap(self.lifecycle.connection());
            }
            Retry::Restart => {
                if !self.adapter.restart(self.lifecycle.connection()) {
                    let failure = Failure {
                        action: None,
                        ..failure
                    };
                    self.main().failure = Some(failure.clone());
                    self.adapter.recovery(Some(&failure));
                }
            }
        }
    }

    /// One more attempt for a stalled page, after a change that could cure it; a failure of
    /// that attempt stalls again at once.
    fn revive(self: &Arc<Self>) {
        let mut main = self.main();
        if main.stalled_at.take().is_some() {
            main.failure_repeats = STALL_AFTER - 1;
            main.panics = STALL_AFTER - 1;
            main.dirty = true;
        }
    }

    /// Record a failure, stop scheduling and show recovery chrome.
    fn fail(self: &Arc<Self>, error: String) {
        self.fail_with(error, false);
    }

    /// `stall` stops rendering now instead of after the failure repeats.
    fn fail_with(self: &Arc<Self>, error: String, stall: bool) {
        // Not drawable yet, from whichever path asked: the first snapshot schedules the page,
        // and the bootstrap watchdog reports one that never comes.
        if error.starts_with(crate::session::NOT_READY) {
            log::warn!(target: "lingxia_view", "{error}; waiting for the snapshot");
            self.main().dirty = true;
            return;
        }
        // Read before `main` is locked: the adapter is never called under it.
        let environment = self.adapter.environment();
        let (failure, effects, repeats, shown) = {
            let mut main = self.main();
            if main.disposed {
                return;
            }
            main.animation_timer += 1;
            main.bootstrap_timer += 1;
            main.pending = false;
            main.telemetry.stats.abandon_reveal();
            let repeated = main
                .failure
                .as_ref()
                .is_some_and(|last| last.error == error)
                && !std::mem::take(&mut main.retried);
            main.failure_repeats = if stall {
                STALL_AFTER
            } else if repeated {
                main.failure_repeats + 1
            } else {
                1
            };
            if main.failure_repeats >= STALL_AFTER {
                // The next render is a new attempt.
                main.failure_left = None;
                main.stalled_at = environment.as_ref().map(stall_key);
            }
            let recovery = self.lifecycle.fail(&error);
            let effects = if recovery.kind == FailureKind::Session {
                main.interaction.set_inert(true);
                main.caret.stop();
                main.interaction.cancel_all()
            } else {
                Vec::new()
            };
            let mut failure = Failure::new(error, recovery, main.snapshot.is_some());
            let loud = self
                .automation_attached
                .load(std::sync::atomic::Ordering::Relaxed);
            if crate::session::loud_failures(loud) {
                failure.detail = Some(failure.error.clone());
            }
            main.failure = Some(failure.clone());
            main.failure_flight = main.next_flight;
            if !repeated {
                main.recovery_owed = !main.visible;
            }
            (failure, effects, main.failure_repeats, repeated)
        };
        if failure.recovery.kind == FailureKind::Session {
            self.drop_held_input();
            self.adapter.reset();
        }
        self.deliver(effects);
        // A panel shown before any frame still wears the page's theme.
        if let Some(mut environment) = self.adapter.environment() {
            self.main().host_environment.complete(&mut environment);
            let chrome = crate::platform::HostChrome::from_environment(
                &environment.value,
                environment.floats,
            );
            self.main().chrome_from = None;
            if self.main().chrome.replace(chrome) != Some(chrome) {
                self.adapter.host_chrome(&chrome);
            }
        }
        // A repeat is already shown and logged; the stall is said once.
        if !shown {
            log::info!(target: "lingxia_view", "recovery shown after flight {}: {}", self.main().failure_flight, failure.error);
            self.adapter.recovery(Some(&failure));
        }
        if repeats == STALL_AFTER {
            self.adapter.warn(&format!(
                "{} (failed {STALL_AFTER} times in a row; rendering stops until a retry)",
                failure.error
            ));
        } else if !shown {
            self.adapter.warn(&failure.error);
        }
        self.revealed_by_failure();
    }

    fn caret(self: &Arc<Self>, eligible: bool, state: Option<CaretState>) {
        let (repaint, timer) = {
            let mut main = self.main();
            match state {
                Some(state) if eligible => main.caret.update(eligible, state),
                Some(state) => {
                    drop(main);
                    self.dismiss_editor_menu();
                    self.main().caret.update(eligible, state)
                }
                None => {
                    main.caret.stop();
                    return;
                }
            }
        };
        if let Some(timer) = timer {
            self.blink(timer);
        }
        if repaint && self.main().caret_paints() {
            self.schedule();
        }
    }

    fn blink(self: &Arc<Self>, timer: u64) {
        self.after(CARET_BLINK, move |inner| {
            let repaint = {
                let mut main = inner.main();
                if main.caret.timer != timer || !main.caret.running {
                    return;
                }
                // A still page keeps its caret shown and stops ticking until it moves again.
                if main.host_environment.still() {
                    main.caret.hidden = false;
                    return;
                }
                main.caret.hidden = !main.caret.hidden;
                main.caret_paints()
            };
            if repaint {
                inner.schedule();
            }
            inner.blink(timer);
        });
    }
}

/// A `devProblems` update's report (`None`: the project is clean), or `None` for any other kind.
fn dev_problems(update: &str) -> Result<Option<Option<String>>, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct DevProblems {
        #[allow(dead_code)]
        kind: String,
        report: Option<String>,
    }
    let value: serde_json::Value =
        serde_json::from_str(update).map_err(|error| format!("VIEW_ENVIRONMENT: {error}"))?;
    if value["kind"] != "devProblems" {
        return Ok(None);
    }
    let problems: DevProblems =
        serde_json::from_value(value).map_err(|error| format!("VIEW_ENVIRONMENT: {error}"))?;
    Ok(Some(
        problems.report.filter(|report| !report.trim().is_empty()),
    ))
}

/// An input's place on the input clock and its `timeStamp`: the platform's time when it gave
/// one, else now; a pinned clock stamps every input with the pin.
fn input_time(pin: Option<u64>, now: Duration, time: Option<Duration>) -> (Duration, u64) {
    let time = time.filter(|time| *time <= now).unwrap_or(now);
    let age = (now - time).as_millis() as u64;
    let stamp = pin.unwrap_or_else(|| clock::wall_ms().saturating_sub(age));
    (time, stamp)
}

impl<A: PlatformAdapter> Inner<A> {
    /// Tell the host the cursor a mouse or pen shows, when it changed.
    fn sync_cursor(&self) {
        let next = {
            let mut main = self.main();
            let point = main.cursor_point.map(|[x, y]| {
                let scale = main.interaction.frame().map_or(1.0, |frame| frame.scale);
                let scale = if scale > 0.0 { scale } else { 1.0 };
                [x / scale, y / scale]
            });
            let next = point.and_then(|point| main.interaction.cursor(Some(point)));
            if next == main.cursor_shown {
                return;
            }
            main.cursor_shown = next;
            next
        };
        self.adapter.cursor(next);
    }

    /// Find what the fine pointer at `point` hovers on the presented frame.
    fn hover_at(self: &Arc<Self>, point: Option<[f32; 2]>, moved: bool) {
        let (identity, trigger) = {
            let main = self.main();
            let shown = main.interest.shown().map(str::to_owned);
            point
                .and_then(|[x, y]| {
                    let frame = main.interaction.frame()?;
                    let scale = if frame.scale > 0.0 { frame.scale } else { 1.0 };
                    let point = [x / scale, y / scale];
                    let identity = frame
                        .hover_hit(point)
                        .and_then(|index| frame.nodes.get(index))
                        .map(|node| node.identity.to_string());
                    // Resting on the shown hint keeps its trigger's interest.
                    let target = shown.as_deref().and_then(|trigger| {
                        frame
                            .nodes
                            .iter()
                            .find(|node| &*node.identity == trigger)?
                            .interest_for
                            .clone()
                    });
                    let trigger = frame
                        .interest_hit(point, target.as_deref())
                        .and_then(|index| frame.nodes.get(index))
                        .and_then(|node| match node.interest_for {
                            Some(_) => Some(node.identity.to_string()),
                            None => shown.clone(),
                        });
                    Some((identity, trigger))
                })
                .unwrap_or_default()
        };
        self.pointer_hovered(identity, trigger);
        let logical = point.and_then(|[x, y]| {
            let main = self.main();
            let scale = main.interaction.frame()?.scale;
            let scale = if scale > 0.0 { scale } else { 1.0 };
            Some([x / scale, y / scale])
        });
        self.main().autoclose.set_pointer(logical);
        self.sync_autoclose();
        self.pointer_crossing(logical, moved);
    }
}

#[cfg(test)]
mod dev_problems_tests {
    #[test]
    fn a_dev_problems_update_is_told_apart_and_an_empty_report_clears() {
        let parse = super::dev_problems;
        assert_eq!(
            parse(r#"{"kind":"devProblems","report":"1 type error\na.tsx:1:1: x"}"#).unwrap(),
            Some(Some("1 type error\na.tsx:1:1: x".into()))
        );
        assert_eq!(
            parse(r#"{"kind":"devProblems","report":null}"#).unwrap(),
            Some(None)
        );
        assert_eq!(
            parse(r#"{"kind":"devProblems","report":" "}"#).unwrap(),
            Some(None)
        );
        assert_eq!(
            parse(r#"{"kind":"contrast","revision":1,"more":true}"#).unwrap(),
            None
        );
        assert!(parse(r#"{"kind":"devProblems","report":1}"#).is_err());
    }
}
