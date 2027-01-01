use crate::protocol::field;
pub mod app;
pub mod files;
pub mod host;
pub mod image_requests;
pub(crate) mod input_protocol;
pub(crate) mod js_tree;
pub mod lifecycle;
pub mod logic;
pub mod metrics;
pub(crate) mod probe;
pub mod sensors;
pub mod state;

use crate::engine::Hook as _;
use crate::engine::{RongJS, decode_call};
use crate::{DisplayList, Frame, Renderer};
use rong::{JSEngine, Source};
use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc, time::Duration};
#[cfg(feature = "audio")]
mod audio;
mod bitmaps;
mod bridge;
mod canvas;
mod chrome;
mod clipboard;
mod editing;
mod environment;
mod events;
mod fetch;
mod fonts;
mod frame_animation;
#[cfg(feature = "hot-swap")]
mod hot_swap;
mod offscreen2d;
#[cfg(feature = "gpu")]
mod webgpu;
#[cfg(feature = "hot-swap")]
pub use hot_swap::Swapped;
mod images;
mod prepare;
mod selection;
pub(crate) mod spare;
pub(crate) mod std_timers;
mod task;
#[cfg(test)]
pub(crate) mod tests;
mod timers;
mod typing;
mod uncontrolled;
mod video;
mod visibility;
mod webview;
pub use events::InputKind;
use frame_animation::FrameAnimations;

/// Where a keyboard reveal moved the focused field's scroll from and to.
#[derive(Clone, Debug, PartialEq)]
struct KeyboardReveal {
    identity: String,
    scroll: String,
    origin: f32,
    set: f32,
}

/// Thread-confined View context. Candidates commit only after native validation and layout.
pub struct ViewSession {
    /// Ahead of `context`, so its function is released while the context lives.
    modules: crate::engine::script::Modules,
    context: crate::engine::JSContext,
    _runtime: crate::engine::JSRuntime,
    renderer: Renderer,
    generation: lifecycle::CommitTicket,
    state: crate::session::state::StateReplica,
    budget: Arc<crate::engine::budget::Budget>,
    /// This page's abort flag, which the budget sets when the page runs past its limit.
    abort: crate::engine::budget::Abort,
    /// What waits for a take and the render's environment reads, read without a call.
    words: crate::engine::words::HostWords,
    /// Kept so a hot-swapped module logs to the same place.
    #[cfg_attr(not(feature = "hot-swap"), allow(dead_code))]
    console: Option<crate::engine::console::ConsoleSink>,
    poisoned: Cell<bool>,
    /// See [`loud_failures`]; `loud_sent` is what the runtime was last told.
    pub(crate) loud: bool,
    loud_sent: Cell<Option<bool>>,
    /// The next frame is the module's first since it loaded or was swapped in: it also warms
    /// the engine, so it gets the warm-up budget.
    warm: Cell<bool>,
    /// Whether the last render was at the compact size class.
    compact: Option<bool>,
    /// Frames prepared since this isolate last collected garbage.
    uncollected: Cell<u32>,
    /// The page opted its dev clock into eval phases (`__lingxiaClock.phases = true`).
    eval_phases: bool,
    /// The module's cache key, under which its lowered styles persist for the next isolate.
    module: crate::engine::bytecode::Key,
    /// Per-lxapp chunk loader for `lx:view/*` imports and per-language catalogues.
    chunks: Option<crate::engine::chunks::ChunkLoader>,
    /// The language and clock this page's `Intl` defaults follow.
    intl: crate::engine::intl::Settings,
    /// The host's platform, which pages do not see.
    os: crate::protocol::env::Os,
    /// Per-language catalogue specifier prefix (e.g. `lx:view/<hash>`), when split out of the chunk.
    catalogue_chunk: Option<String>,
    /// Source fallback language tag (e.g. `en-US`), preloaded for missing-key fallback.
    catalogue_source: Option<String>,
    /// Declared catalogue language tags for BCP-47 resolution.
    catalogue_languages: Vec<String>,
    /// Language tags already evaluated into this isolate.
    loaded_languages: std::collections::HashSet<String>,
    /// The first commit ran and its lowered styles are not yet offered to the cache.
    lowered_due: Cell<bool>,
    /// Lowered styles were offered once; later frames only add what the seed never serves.
    lowered_taken: Cell<bool>,
    /// The warning for a render this frame that finished past its budget.
    overrun: std::cell::RefCell<Option<String>>,
    environment: serde_json::Value,
    /// Last typed environment applied via `set_typed_environment`, skipping JSON round-trips on unchanged frames.
    last_environment: Option<crate::protocol::env::Environment>,
    /// Connected to Logic: its page actions are configured.
    connected: bool,
    retained: Option<Arc<crate::scene::retained::RetainedLayout>>,
    /// Bumped whenever a frame commits a different retained layout.
    layout_revision: u64,
    /// The content size last reported to each `onLayout` element, by identity, and whether its
    /// text was cut.
    boxes: HashMap<String, ([f32; 5], bool)>,
    /// Sizes that changed in the committed layout and wait for delivery.
    boxes_due: Vec<(String, ([f32; 5], bool))>,
    /// What each `onVisibleChange` scroll last reported and last showed.
    visibility: visibility::Visibility,
    /// The first commit of the current layout revision.
    /// The last commit the host presented: the frame the user saw.
    seen_commit: lifecycle::CommitTicket,
    layout_commit: lifecycle::CommitTicket,
    /// Clicks since the host last collected them.
    clicks: Vec<ClickRecord>,
    /// The first commit of the current retained layout (editor geometry is valid from here).
    retained_commit: lifecycle::CommitTicket,
    input_hits: Option<crate::interaction::input_hits::InputHitMap>,
    viewport: Option<(u16, u16, f32)>,
    scroll_offsets: HashMap<String, f32>,
    /// Offsets a reveal moved, held while the host's scroll revision stays the one the reveal
    /// was made under: a frame requested before the host saw the reveal carries the old offset
    /// and must not put the field back, while any scroll input since wins.
    revealed_offsets: HashMap<String, f32>,
    revealed_revision: Option<u64>,
    /// The keyboard reveal of the focused field: a shrinking keyboard settles it back, down to
    /// where the page was, while the user has not scrolled since.
    keyboard_reveal: Option<KeyboardReveal>,
    /// The `aria-activedescendant` last scrolled into view, so a move reveals once.
    active_shown: Option<String>,
    /// The host's scroll input revision for the frame being prepared, when it has one.
    offsets_revision: Option<u64>,
    lists: crate::layout::list_layout::Lists,
    /// `<List>` rows the interaction keeps built outside their window, by list id.
    pinned_rows: crate::layout::list_layout::Pinned,
    scroll_moves: HashMap<String, bool>,
    gliding: std::collections::HashSet<String>,
    scroll_bases: HashMap<String, (u64, f64)>,
    /// What each plain scroll showed first in the last committed frame.
    anchors: crate::layout::scroll_anchor::Anchors,
    images: HashMap<String, crate::scene::image::Bitmap>,
    /// Pixels other pages of this app already decoded, by source and box.
    image_cache: Option<images::ImageCache>,
    image_sources: std::collections::HashSet<String>,
    image_status: HashMap<crate::ImageSource, Result<(), crate::scene::image::ImageError>>,
    image_notified: std::collections::HashSet<(String, crate::ImageSource)>,
    /// The last load whose metadata the views heard, and the last state they saw.
    video_reported: HashMap<String, (u64, crate::scene::video::Status)>,
    inputs: crate::interaction::input_state::Inputs,
    /// Unbound controls' own values.
    uncontrolled: uncontrolled::Uncontrolled,
    input_records: Option<std::sync::Arc<[crate::protocol::Record]>>,
    /// The records `retained` was laid out from: `input_records` as painted, with input values
    /// and state styles applied.
    paint_records: Option<Vec<crate::protocol::Record>>,
    /// The last buffer the View encoded and the host decoded; the next may reference it.
    wire: std::cell::RefCell<crate::protocol::Wire>,
    /// The theme scales the page's steps resolve against; the wire carries the same.
    scales: std::sync::Arc<crate::protocol::scales::Scales>,
    input_dirty: bool,
    /// A press or hover changed paint only: the next frame repaints, while editor geometry
    /// and hit tests stay those of the presented frame.
    pointer_dirty: bool,
    /// The View's last run read a host-context key (`env.sizeClass`, `env.canDock`).
    reads_host_context: bool,
    /// The View depends on the appearance: its code read `env.appearance` or `env.highContrast`, or a
    /// class has a theme condition. True until it has run.
    reads_appearance: bool,
    /// The View depends on the viewport: its code read `env.viewport`, a class or inline style uses
    /// `minWidth`/`maxWidth`/`vw`/`vh`, or a list or top-layer overlay is mounted. True until it has run.
    reads_viewport: bool,
    /// The View read `env.capsule`. True until it has run.
    reads_capsule: bool,
    /// The finest `useNow` step the View's last run read, in ms; 0 when none.
    clock_step: u64,
    /// The clock a test pinned or `still` froze, epoch ms.
    clock_pin: Option<u64>,
    input_rebuild: bool,
    reveal_input: bool,
    /// The editor keyboard focus is starting, and whether it selects all its text on arrival.
    keyboard_entry: Option<(String, bool)>,
    /// The page heard the last input request, as a key or a command.
    key_heard: bool,
    pending_inputs: Option<crate::interaction::input_state::Inputs>,
    input_serial: u64,
    typing: typing::Typing,
    typing_checks: typing::Checks,
    metrics: crate::FrameMetrics,
    animations: crate::animation::Timeline,
    animation_surface: Option<lifecycle::SurfaceTicket>,
    /// An unpresented frame that a newer, prepared-ahead frame builds on.
    presenting_animation: Option<(
        lifecycle::CommitTicket,
        lifecycle::SurfaceTicket,
        crate::animation::Prepared,
    )>,
    pending_animation: Option<(
        lifecycle::CommitTicket,
        lifecycle::SurfaceTicket,
        crate::animation::Prepared,
    )>,
    animation_inventory: crate::animation::records::Inventory,
    animation_visible: std::collections::BTreeSet<crate::scene::node::Identity>,
    /// Native pointer state selecting `active:`/`hover:` paint deltas.
    pressed: Option<String>,
    hovered: Option<String>,
    /// A non-editor control holding keyboard focus with a `focus:` paint delta (a `<select>`).
    focused_control: Option<String>,
    /// Limits this page has come near, each warned once; drained by the host.
    budget_warned: std::collections::BTreeSet<&'static str>,
    /// Texts a dev session warned about painting past their box, by identity.
    text_overflow_warned: std::collections::HashSet<String>,
    /// Field refusals not yet logged, and those already logged (bounded), so each is said once.
    refusals: Vec<String>,
    refusals_logged: std::collections::HashSet<String>,
    budget_warnings: Vec<String>,
    /// What this page's isolate raised through `__lingxiaWarn`.
    dev_warnings: crate::engine::DevWarnings,
    /// The View's timers: the shown time a turn reads and the earliest due it reported.
    timers: Arc<timers::TimerLink>,
    /// `setTimeout`, `setInterval` and the runtime's own waits, on rong's queue.
    standard_timers: std_timers::StandardTimers,
    /// Which isolate runs the page; a hot swap brings another.
    isolate: u64,
    /// The package root `location.href` names, set again on a swapped-in isolate.
    package_base: Option<String>,
    /// What waits to go to the system clipboard.
    clipboard: clipboard::Shared,
    /// The page's `fetch`es in flight and their arrived bodies.
    fetches: fetch::Shared,
    /// The page's `ImageBitmap`s, and the blobs waiting to decode.
    bitmaps: bitmaps::Bitmaps,
    bitmap_decodes: bitmaps::Shared,
    offscreen2d_encodes: offscreen2d::SharedEncodes,
    /// Set when the page's `scheduler.yield()` asks for its next task.
    yield_wanted: Rc<Cell<bool>>,
    /// Set while an `onContext` of the page is pending: its tasks get the longer limit.
    task_window: Rc<Cell<bool>>,
    /// What the page asked of its `<webview>`s, until the host takes it.
    web_commands: webview::Commands,
    /// Set by this page's isolate when it queues a `<canvas>` drawing.
    canvas_due: Arc<std::sync::atomic::AtomicBool>,
    /// Set by this page's isolate when the canvases its committed render animates change.
    canvas_animating: canvas::Animating,
    canvas_frames: canvas::Frames,
    /// `measureText`'s fonts, shared with the isolate's native call.
    canvas_measure: canvas::Measure,
    /// `toImage` calls not answered yet, and where the host writes their pictures.
    canvas_pictures: canvas::Pictures,
    /// The page's `AudioContext`s.
    #[cfg(feature = "audio")]
    audio: audio::AudioState,
    /// The page's WebGPU devices.
    #[cfg(feature = "gpu")]
    webgpu: webgpu::WebGpuState,
    /// Set when a WebGPU stream took its first command this task: it crosses at the task's end.
    #[cfg(feature = "gpu")]
    webgpu_pending: Rc<Cell<bool>>,
    canvas_writer: Option<crate::platform::PictureWriter>,
    /// Pictures answered in a frame, told to the page before the next render.
    canvas_answers: Vec<(f64, Result<String, String>)>,
    /// Drawings taken from the isolate that wait for this frame's layout or their images.
    canvas_deferred: Vec<canvas::Queued>,
    /// A drawing landed after this frame's display was built: the next frame shows it.
    canvas_late: bool,
    /// Canvas problems already said.
    canvas_reported: std::collections::HashSet<String>,
    /// The host's bars, drawn under the top layer while the page is raised over them.
    chrome: chrome::ChromeSnapshots,
}

/// Numbers each isolate, so work armed for one never reaches another.
static ISOLATES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The error a frame build returns when the presenter declines the frame; the candidate is
/// dropped but the View's pending state survives for the next frame.
pub const FRAME_DECLINED: &str = "frame declined by the target";

/// One click the session handled, for the host to log and count.
#[derive(Clone, Debug, PartialEq)]
pub struct ClickRecord {
    /// The frame the click was made on and the session's commit when it ran.
    pub commit: lifecycle::CommitTicket,
    pub current: lifecycle::CommitTicket,
    /// It ran the same control's current callback because its frame was superseded.
    pub reresolved: bool,
    /// Whether a callback ran, or why the click was refused.
    pub outcome: Result<bool, &'static str>,
}

/// Prefix of the warning for a frame that finished past its budget; the frame is kept.
pub const OVERRUN: &str = "VIEW_OVERRUN:";
/// Prefix of a frame asked for before Logic sent the connection's first snapshot.
pub(crate) const NOT_READY: &str = "VIEW_STATE: waiting for first snapshot";
/// Prefix of a failure that was a caught panic in native code.
pub(crate) const PANIC: &str = "VIEW_RENDER: native panic";
/// A frame asked to build ahead while two frames already wait under it.
pub(crate) const AHEAD_REFUSED: &str = "VIEW_ANIMATION: two frames already wait for presentation";

/// Whether a handler's throw or rejection fails the page (a dev build, or a host under
/// automation) instead of being logged while the page stays.
pub fn loud_failures(automation_attached: bool) -> bool {
    cfg!(feature = "dev") || automation_attached
}

/// The CPU-time budget for one View evaluation; unoptimized builds get a multiple.
pub(crate) fn eval_budget() -> Duration {
    use crate::protocol::limits::{EVAL_BUDGET_DEBUG_MULTIPLIER, EVAL_BUDGET_MS};
    let scale = if cfg!(debug_assertions) {
        EVAL_BUDGET_DEBUG_MULTIPLIER
    } else {
        1
    };
    Duration::from_millis((EVAL_BUDGET_MS * scale) as u64)
}

/// One frame's View render budget; `eval_budget` unless a test narrows it.
fn frame_budget() -> Duration {
    #[cfg(test)]
    if let Some(budget) = tests::FRAME_BUDGET.get() {
        return budget;
    }
    eval_budget()
}

/// The CPU time at which a module run, render or callback is interrupted and the page discarded.
pub(crate) fn eval_limit() -> Duration {
    use crate::protocol::limits::{EVAL_BUDGET_DEBUG_MULTIPLIER, EVAL_LIMIT_MS};
    #[cfg(test)]
    if let Some(limit) = tests::LIMIT.get() {
        return limit;
    }
    let scale = if cfg!(debug_assertions) {
        EVAL_BUDGET_DEBUG_MULTIPLIER
    } else {
        1
    };
    Duration::from_millis((EVAL_LIMIT_MS * scale) as u64)
}

/// Every function the host calls on a page, published by the View runtime the page bundles; a
/// page without one is refused at load.
const RUNTIME_HOOKS: &[&str] = &[
    "Render",
    "Describe",
    "Prepare",
    "PrepareWindows",
    "TakeMovedAnchors",
    "Commit",
    "Discard",
    "Reset",
    "GpuCanvasVisible",
    "GpuCanvasLose",
    "Dispatch",
    "CreateView",
    "SyncData",
    "ConfigureActions",
    "TakeViewEvents",
    "ReceiveActionResponse",
    "TakeActionErrors",
    "TakeHandlerFailure",
    "SetLoudFailures",
    "ReleasePress",
    "RepeatPress",
    "EndRepeat",
    "RequestLeave",
    "EnvReads",
    "SetNow",
    "PageTasks",
    "RunYields",
    "LongTask",
    "TakeKeyCommands",
    "KeyCommand",
    "RunTimers",
    "TimerDue",
    "TimersChanged",
    "TimerThrew",
    "AutomationAction",
    "TakeAutomationResults",
    "OverlayTimer",
    "TakeOverlayTimers",
    "Escape",
    "PageLeft",
    "Interest",
    "DismissHints",
    "CloseAfter",
    "Fonts",
    "ProbeListRow",
    "OpenPicker",
    "PickerKey",
    "ClosePicker",
    "TakePickerResults",
    "PickerIdentity",
    "OwnedOverlays",
    "CloseOrphans",
    "TakeFrameMeasures",
    "FrameMeasured",
    "WireAck",
    "TakeReveals",
    "TakeHaptic",
    "EvalSpans",
    "TakeCanvas",
    "CanvasFrame",
    "CanvasRepaint",
    "CanvasPicture",
    "TakeLowered",
    "SeedLowered",
    "FieldText",
    "Thrown",
];

/// Seed the runtime with lowerings an earlier isolate of this module persisted. Only a cache:
/// a seed the runtime refuses or fails on is dropped, never failing the page.
fn seed_lowered(context: &crate::engine::JSContext, module: &crate::engine::bytecode::Key) {
    let Some(text) = crate::engine::bytecode::load_lowered(module) else {
        return;
    };
    let accepted = serde_json::to_string(&text)
        .map_err(|e| e.to_string())
        .and_then(|literal| {
            context
                .eval::<bool>(Source::from_bytes(format!(
                    "__lingxiaSeedLowered({literal})"
                )))
                .map_err(|e| crate::engine::js_error(context, e))
        });
    if !matches!(accepted, Ok(true)) {
        crate::engine::bytecode::forget_lowered(module);
    }
}

/// Frames of garbage a page builds before the host collects it between frames.
const FRAMES_PER_COLLECTION: u32 = 8;
/// Even a continuous burst must service its debt at the next eligible worker turn.
const MAX_UNCOLLECTED_FRAMES: u32 = 4 * FRAMES_PER_COLLECTION;

/// JIT compiling per idle point between frames: at least one queued function, then until this
/// has passed, so a burst of hot functions compiles over the next few idle points.
const JIT_BETWEEN_FRAMES: std::time::Duration = std::time::Duration::from_millis(4);

impl ViewSession {
    /// Compiles what the JIT queued, and collects garbage when enough frames have built up
    /// since the last collection; returns whether it did either. The host calls it on the
    /// worker between frames.
    pub fn collect_between_frames(&self) -> bool {
        self.maintain_between_frames(true, FRAMES_PER_COLLECTION)
    }

    /// An empty queue after preparing a frame can just be the gap before the
    /// next Logic update. A delayed check sees whether another frame committed.
    fn maintain_for_host(
        &self,
        idle: bool,
        after: Option<lifecycle::CommitTicket>,
    ) -> Option<lifecycle::CommitTicket> {
        if !<crate::engine::Active as crate::engine::Engine>::HOST_COLLECTIONS {
            self.maintain_between_frames(idle, FRAMES_PER_COLLECTION);
            return None;
        }
        self.maintain_shared_heap(idle, after)
    }

    fn maintain_shared_heap(
        &self,
        idle: bool,
        after: Option<lifecycle::CommitTicket>,
    ) -> Option<lifecycle::CommitTicket> {
        let defer = after != Some(self.generation);
        let threshold = if defer {
            MAX_UNCOLLECTED_FRAMES
        } else {
            FRAMES_PER_COLLECTION
        };
        self.maintain_between_frames(idle, threshold);
        (defer && idle && self.uncollected.get() >= FRAMES_PER_COLLECTION)
            .then_some(self.generation)
    }

    fn maintain_between_frames(&self, allow_maintenance: bool, threshold: u32) -> bool {
        if !allow_maintenance {
            return false;
        }
        if self.lowered_due.replace(false) && !self.lowered_taken.replace(true) {
            self.persist_lowered();
        }
        let compiled = !self.poisoned.get()
            && crate::engine::compile_between_frames(&self.context, JIT_BETWEEN_FRAMES);
        if self.uncollected.get() < threshold {
            return compiled;
        }
        self.uncollected.set(0);
        crate::engine::collect_between_frames(&self.context);
        true
    }

    /// Hand styles lowered since the last take to the cache, so the next isolate starts with them.
    fn persist_lowered(&self) {
        // Not `execute`, nor a function call, which drains as the outermost call returns:
        // running the page's microtasks outside a frame would run its updates where no frame
        // follows them. `eval` drains nothing.
        if self.poisoned.get() {
            return;
        }
        let budget = eval_budget();
        let (taken, _) = self.budget.run(&self.abort, budget, budget, || {
            self.context
                .eval::<String>(rong::Source::from_bytes("__lingxiaTakeLowered()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        });
        match taken {
            Ok(text) if !text.is_empty() => {
                crate::engine::bytecode::store_lowered(self.module, text)
            }
            Ok(_) => {}
            Err(error) => {
                log::warn!(target: "lingxia_view", "BYTECODE_CACHE: cannot take lowered styles: {error}")
            }
        }
    }

    /// Hold a host bar's snapshot to draw under the top layer while it stays open; see
    /// [`crate::session::host::ViewHost::set_chrome_snapshot`].
    pub fn set_chrome_snapshot(
        &mut self,
        edge: crate::scene::display::ChromeEdge,
        generation: u64,
        rgba: &[u8],
        width: u32,
        height: u32,
        rect: [f32; 4],
    ) -> Result<(), String> {
        self.chrome.set(edge, generation, rgba, width, height, rect)
    }

    pub fn clear_chrome_snapshots(&mut self) {
        self.chrome.clear();
    }

    pub fn new(source: &str) -> Result<Self, String> {
        Self::new_with_logic(source, false)
    }

    pub fn new_with_logic(source: &str, logic: bool) -> Result<Self, String> {
        let runtime = RongJS::runtime();
        let budget = crate::engine::budget::Budget::new(&runtime);
        Self::with_runtime(runtime, budget, source, logic, None, None)
    }

    /// A page whose module imports `lx:view/*` chunks, served by `chunks`.
    pub fn new_with_chunks(
        source: &str,
        logic: bool,
        chunks: crate::engine::chunks::ChunkLoader,
    ) -> Result<Self, String> {
        let runtime = RongJS::runtime();
        let budget = crate::engine::budget::Budget::new(&runtime);
        Self::with_runtime(runtime, budget, source, logic, None, Some(chunks))
    }

    pub(crate) fn with_runtime(
        runtime: crate::engine::JSRuntime,
        budget: Arc<crate::engine::budget::Budget>,
        source: &str,
        logic: bool,
        console: Option<crate::engine::console::ConsoleSink>,
        chunks: Option<crate::engine::chunks::ChunkLoader>,
    ) -> Result<Self, String> {
        Self::open(runtime, budget, None, source, logic, console, chunks)
    }

    /// Runs page `source` in `spare` when it fits the page, else in a fresh context.
    pub(crate) fn open(
        runtime: crate::engine::JSRuntime,
        budget: Arc<crate::engine::budget::Budget>,
        spare: Option<spare::Prepared>,
        source: &str,
        logic: bool,
        console: Option<crate::engine::console::ConsoleSink>,
        chunks: Option<crate::engine::chunks::ChunkLoader>,
    ) -> Result<Self, String> {
        let manifest = crate::engine::compatibility::validate(source)?;
        let catalogue_chunk = manifest.catalogue_chunk;
        let catalogue_source = manifest.catalogue_source;
        let catalogue_languages = manifest.catalogue_languages;
        let prepared = match spare.filter(|spare| {
            spare.modules.contract == manifest.contract
                && spare.fits(source, manifest.chunk_build_id.as_deref())
        }) {
            Some(spare) => spare,
            None => spare::Prepared::new(
                &runtime,
                &budget,
                chunks.clone(),
                manifest.chunk_build_id,
                &[],
                &manifest.contract,
            )?,
        };
        prepared.console.replace(console.clone());
        let spare::Prepared {
            context,
            dev_warnings,
            canvas_due,
            timer_link,
            standard_timers,
            canvas_animating,
            renderer,
            canvas_measure,
            canvas_pictures,
            abort,
            words,
            modules,
            clipboard,
            fetches,
            bitmaps,
            bitmap_decodes,
            offscreen2d_encodes,
            #[cfg(feature = "gpu")]
            webgpu,
            #[cfg(feature = "gpu")]
            webgpu_pending,
            task_window,
            web_commands,
            yield_wanted,
            #[cfg(feature = "audio")]
            audio,
            ..
        } = prepared;
        let (initialized, _) = budget.run(&abort, eval_limit(), eval_limit(), || {
            let module = modules.run_page(&context, source)?;
            let missing: String = context
                .eval(Source::from_bytes(format!(
                    "{RUNTIME_HOOKS:?}.find(name=>typeof globalThis['__lingxia'+name]!=='function')??''"
                )))
                .map_err(|e| e.to_string())?;
            if !missing.is_empty() {
                return Err(format!(
                    "VIEW_MODULE: the page publishes no __lingxia{missing}; rebuild the lxapp"
                ));
            }
            <crate::engine::Active as crate::engine::Engine>::drain_jobs(&context)?;
            task::mark_module(&context, true)?;
            standard_timers.module(true);
            seed_lowered(&context, &module);
            let phases = context
                .eval::<bool>(Source::from_bytes(
                    "globalThis.__lingxiaClock?.phases === true",
                ))
                .map_err(|e| e.to_string())?;
            Ok((module, phases))
        });
        let (module, eval_phases) = match initialized {
            Ok(initialized) => initialized,
            Err(error) => {
                <crate::engine::Active as crate::engine::Engine>::discard_jobs(&context);
                return Err(error);
            }
        };
        Ok(Self {
            loud: loud_failures(false),
            loud_sent: Cell::new(None),
            context,
            _runtime: runtime,
            renderer,
            generation: lifecycle::CommitTicket::new(0),
            budget,
            abort,
            words,
            modules,
            console,
            poisoned: Cell::new(false),
            warm: Cell::new(true),
            compact: None,
            uncollected: Cell::new(0),
            eval_phases,
            module,
            chunks,
            intl: Default::default(),
            os: crate::protocol::env::Os::Unknown,
            catalogue_chunk,
            catalogue_source,
            catalogue_languages,
            loaded_languages: std::collections::HashSet::new(),
            lowered_due: Cell::new(false),
            lowered_taken: Cell::new(false),
            overrun: Default::default(),
            connected: false,
            retained: None,
            layout_revision: 0,
            boxes: HashMap::new(),
            boxes_due: Vec::new(),
            visibility: Default::default(),
            seen_commit: lifecycle::CommitTicket::new(0),
            layout_commit: lifecycle::CommitTicket::new(0),
            clicks: Vec::new(),
            retained_commit: lifecycle::CommitTicket::new(0),
            input_hits: None,
            viewport: None,
            scroll_offsets: HashMap::new(),
            revealed_offsets: HashMap::new(),
            revealed_revision: None,
            keyboard_reveal: None,
            active_shown: None,
            offsets_revision: None,
            lists: HashMap::new(),
            pinned_rows: HashMap::new(),
            scroll_moves: Default::default(),
            gliding: Default::default(),
            scroll_bases: Default::default(),
            anchors: HashMap::new(),
            images: HashMap::new(),
            image_cache: None,
            image_sources: Default::default(),
            image_status: Default::default(),
            image_notified: Default::default(),
            video_reported: Default::default(),
            inputs: Default::default(),
            uncontrolled: Default::default(),
            input_records: None,
            paint_records: None,
            wire: Default::default(),
            scales: crate::protocol::scales::Scales::builtin(),
            animation_inventory: Default::default(),
            animation_visible: Default::default(),
            input_dirty: false,
            pointer_dirty: false,
            reads_host_context: true,
            reads_appearance: true,
            reads_viewport: true,
            reads_capsule: true,
            clock_step: 0,
            clock_pin: None,
            input_rebuild: false,
            reveal_input: false,
            keyboard_entry: None,
            key_heard: false,
            pending_inputs: None,
            input_serial: 0,
            typing: Default::default(),
            typing_checks: typing::Checks::new(),
            metrics: Default::default(),
            animations: Default::default(),
            animation_surface: None,
            pending_animation: None,
            presenting_animation: None,
            pressed: None,
            hovered: None,
            focused_control: None,
            budget_warned: Default::default(),
            text_overflow_warned: Default::default(),
            refusals: Vec::new(),
            refusals_logged: Default::default(),
            budget_warnings: Vec::new(),
            dev_warnings,
            timers: timer_link,
            standard_timers,
            isolate: ISOLATES.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            package_base: None,
            clipboard,
            fetches,
            bitmaps,
            bitmap_decodes,
            offscreen2d_encodes,
            yield_wanted,
            task_window,
            web_commands,
            canvas_due,
            canvas_animating,
            canvas_measure,
            canvas_pictures,
            #[cfg(feature = "audio")]
            audio,
            #[cfg(feature = "gpu")]
            webgpu,
            #[cfg(feature = "gpu")]
            webgpu_pending,
            canvas_writer: None,
            canvas_answers: Vec::new(),
            canvas_deferred: Vec::new(),
            canvas_late: false,
            canvas_reported: Default::default(),
            canvas_frames: Default::default(),
            chrome: Default::default(),
            environment: serde_json::json!({"appearance":"light","insets":{"top":0,"right":0,"bottom":0,"left":0},"safeArea":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"unknown","canDock":false,"language":"en","pointer":"coarse"}),
            last_environment: None,
            state: if logic {
                crate::session::state::StateReplica::default()
            } else {
                crate::session::state::StateReplica::static_page()
            },
        })
    }

    /// The `lx:view/<id>` chunks this page's context has run.
    pub(crate) fn chunks_run(&self) -> Vec<String> {
        self.modules.chunks_run()
    }

    /// The committed View description that input must target.
    pub fn generation(&self) -> lifecycle::CommitTicket {
        self.generation
    }

    /// Counts the platform's focus, blur and edit requests; frames record the count they were
    /// built after.
    pub fn input_serial(&self) -> u64 {
        self.input_serial
    }

    fn advance(&mut self) {
        self.generation = lifecycle::CommitTicket::new(self.generation.get() + 1);
    }

    /// Keep module globals and replicated Logic data, but release local state and input handles.
    pub fn reset(&mut self) -> Result<(), String> {
        self.eval("__lingxiaReset()")?;
        self.clear_page_timers();
        *self.wire.borrow_mut() = Default::default();
        self.wire.borrow_mut().set_scales(self.scales.clone())?;
        self.animations.clear()?;
        self.pending_animation = None;
        self.presenting_animation = None;
        self.renderer.clear_text_cache();
        self.renderer.webviews.clear();
        self.renderer.canvases = Default::default();
        self.retained = None;
        self.input_hits = None;
        self.viewport = None;
        self.scroll_offsets.clear();
        self.revealed_offsets.clear();
        self.anchors.clear();
        self.images.clear();
        self.image_sources.clear();
        self.image_status.clear();
        self.image_notified.clear();
        self.lists.clear();
        self.inputs.clear();
        self.typing = Default::default();
        self.input_records = None;
        self.paint_records = None;
        self.animation_inventory = Default::default();
        self.animation_visible.clear();
        self.input_dirty = false;
        self.pointer_dirty = false;
        self.input_rebuild = false;
        self.reads_host_context = true;
        self.reads_appearance = true;
        self.reads_viewport = true;
        self.reads_capsule = true;
        self.reveal_input = false;
        self.pending_inputs = None;
        // A reopened page starts unpressed, unfocused and unmeasured: the host's state for
        // these starts over too, and only sends changes.
        self.pressed = None;
        self.hovered = None;
        self.focused_control = None;
        self.uncontrolled = Default::default();
        self.boxes.clear();
        self.boxes_due.clear();
        self.visibility = Default::default();
        self.video_reported.clear();
        self.keyboard_reveal = None;
        self.active_shown = None;
        self.clicks.clear();
        self.metrics = Default::default();
        self.advance();
        self.layout_commit = self.generation;
        self.retained_commit = self.generation;
        Ok(())
    }

    /// Opts this page's dev clock into eval phases, as a page can itself; needs dev globals.
    pub fn enable_eval_phases(&mut self) -> Result<(), String> {
        self.eval_phases = self.execute(|| {
            self.context
                .eval::<bool>(Source::from_bytes(
                    "!!globalThis.__lingxiaClock && (globalThis.__lingxiaClock.phases = true)",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        Ok(())
    }

    /// Eval phase totals since the last take; `None` without the runtime's phase export.
    pub(crate) fn take_eval_phases(
        &self,
    ) -> Result<Option<crate::session::metrics::ViewPhases>, String> {
        let spans: String = self.execute(|| {
            self.context
                .hook("__lingxiaEvalSpans")
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        if spans.is_empty() {
            return Ok(None);
        }
        serde_json::from_str(&spans)
            .map(Some)
            .map_err(|e| e.to_string())
    }

    /// The package root a page's `fetch` resolves against, as `location.href`.
    pub(crate) fn set_package_base(&mut self, base: Option<String>) -> Result<(), String> {
        if let Some(base) = &base {
            self.context
                .global()
                .set("__lingxiaPackageBase", base.as_str())
                .map_err(|e| e.to_string())?;
        }
        #[cfg(feature = "gpu")]
        self.webgpu.borrow_mut().set_app(base.clone());
        self.package_base = base;
        Ok(())
    }

    fn eval(&self, source: &str) -> Result<(), String> {
        self.execute(|| {
            self.context
                .eval::<()>(Source::from_bytes(source.as_bytes()))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// A callback or other evaluation: one that finishes past its budget keeps its effects.
    fn execute<T>(&self, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        self.evaluate(false, work)
    }

    /// One frame's View render: one that finishes past its budget is kept and warned about
    /// (`VIEW_OVERRUN`); one that reaches the limit is interrupted and the page discarded.
    pub(super) fn execute_frame<T>(
        &self,
        work: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.evaluate(true, work)
    }

    /// The warning for this frame's render that finished past its budget, if one did.
    pub(crate) fn take_overrun(&self) -> Option<String> {
        self.overrun.take()
    }

    /// The error the frame's render threw itself, read under its own budget so a hung
    /// isolate yields nothing.
    fn recorded_throw(&self) -> Option<String> {
        let budget = eval_budget();
        let (thrown, _) = self.budget.run(&self.abort, budget, budget, || {
            crate::engine::refresh_stack(&self.context);
            self.context
                .hook::<String>("__lingxiaThrown")
                .map_err(|e| e.to_string())
        });
        thrown.ok().filter(|thrown| !thrown.is_empty())
    }

    fn evaluate<T>(
        &self,
        frame: bool,
        work: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        use crate::protocol::limits::EVAL_WARMUP_MULTIPLIER;
        if self.poisoned.get() || self.abort.is_set() {
            return Err("VIEW_TIMEOUT: discard the interrupted page before reusing it".into());
        }
        let budget = match (frame, self.warm.get()) {
            (true, true) => frame_budget() * EVAL_WARMUP_MULTIPLIER as u32,
            (true, false) => frame_budget(),
            (false, _) => eval_budget(),
        };
        let limit = if !frame && self.task_window.get() {
            task::context_limit()
        } else {
            eval_limit()
        };
        let started = std::time::Instant::now();
        let (result, overrun) = self.budget.run(&self.abort, budget, limit, || {
            crate::engine::refresh_stack(&self.context);
            // One scope for the evaluation and the reads after it: on JavaScriptCore it is one
            // VM entry, not one per engine call, which on Windows each walk the whole stack.
            self.context.handle_scope(|| {
                let value = work()?;
                <crate::engine::Active as crate::engine::Engine>::drain_jobs(&self.context)?;
                // Any 2D OffscreenCanvas and WebGPU commands cross before the task ends.
                self.offscreen2d_task_end()?;
                #[cfg(feature = "gpu")]
                self.webgpu_task_end()?;
                Ok(value)
            })
        });
        let result = match (frame, overrun, result) {
            // A render that finishes is kept however slow: a page fast enough at rest still
            // overruns on a slow machine or through a live resize. Only the limit stops a page.
            (true, overrun, Ok(value)) => {
                if let Some(overrun) = overrun {
                    *self.overrun.borrow_mut() = Some(format!(
                        "{OVERRUN} View JavaScript overran its budget ({})",
                        overrun.detail
                    ));
                }
                self.warm.set(false);
                Ok(value)
            }
            (_, _, result) => result,
        };
        if !frame && result.is_ok() {
            task::report_long(&self.context, started.elapsed());
        }
        if result.is_err() {
            <crate::engine::Active as crate::engine::Engine>::discard_jobs(&self.context);
        }
        if result
            .as_ref()
            .is_err_and(|error| error.starts_with("VIEW_TIMEOUT:"))
        {
            // A render that threw on its own and only then passed the limit is that throw.
            if frame && let Some(thrown) = self.recorded_throw() {
                return Err(thrown);
            }
            self.poisoned.set(true);
            // A native interrupt leaves the checkpoint budget unspent: what the page left queued
            // reads the flag at its first checkpoint all the same.
            let _ = self.context.eval::<()>(Source::from_bytes("__lx_b = 0"));
            // A render that ran out of time names the element it was building.
            let site = self
                .context
                .eval::<String>(Source::from_bytes("__lingxiaRendering.site || ''"))
                .unwrap_or_default();
            let result = if site.is_empty() {
                result
            } else {
                result.map_err(|error| format!("{error}\n  while rendering {site}"))
            };
            // Whoever ran this may drop the error; the page's later runs only say it was interrupted.
            if let Err(error) = &result {
                log::warn!(target: "lingxia_view", "{error}");
            }
            return result;
        }
        result
    }
}
