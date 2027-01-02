#[cfg(feature = "webview")]
mod account;
pub(crate) mod config;
pub(crate) mod definition;
#[cfg(feature = "webview")]
pub(crate) mod embedded_document;
pub(crate) mod runtime;
#[cfg(feature = "webview")]
pub(crate) mod screen;
mod visit;
#[rustfmt::skip]
pub(crate) mod view_limits;
mod view;
#[cfg(feature = "webview")]
pub mod web_flow;
pub use view::{
    GpuBridgeError, GpuHandlerFailure, GpuPageView, GpuPageViewFactory, GpuPatchOp, GpuStateSignal,
    GpuStateWrite, GpuViewCreation, GpuViewEvent, GpuViewGeneration, GpuViewMessage,
    PageViewEnvironment, register_gpu_page_view_factory,
};
pub(crate) use view::{PageView, gpu_app_closed};
pub use visit::PageVisit;
#[cfg(all(test, feature = "js-appservice"))]
pub(crate) mod startup_test_host;

pub use definition::{register_page_resolver, resolve_page_path};

use crate::bridge::PageBridge;
use crate::lifecycle::PageLifecycleEvent;
#[cfg(feature = "webview")]
use crate::lxapp::LxAppSessionStatus;
use crate::lxapp::{self, navbar::NavigationBarState};
use crate::page::config::{
    OrientationConfig, OrientationOverride, PageConfig, PageOrientation, PageRenderer,
};
use crate::plugin;
use crate::startup::parse_query_string;
use crate::{LxApp, debug, error, info, warn};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(feature = "webview")]
use lingxia_log::{LogBuilder, LogLevel as LxLogLevel, LogTag};
use lingxia_platform::traits::app_runtime::AnimationType;
#[cfg(feature = "webview")]
use lingxia_platform::traits::links::{OpenUrlRequest, OpenUrlTarget, open_url_detached};
use lingxia_platform::traits::prelude::*;
use lingxia_surface::WebTag;
#[cfg(feature = "webview")]
use lingxia_webview::runtime::destroy_webview_if_matches;
#[cfg(feature = "webview")]
use lingxia_webview::{
    IncomingWebMessage, LoadDataRequest, LogLevel, NativeWebViewId, NavigationOutcome,
    NavigationPolicy, NewWindowPolicy, WebView, WebViewBuilder, WebViewController, WebViewDelegate,
};
use ring::rand::{SecureRandom, SystemRandom};

use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// Reads one of an lxapp's shared View chunk files by its `_view/` path.
pub type GpuChunkReader = Arc<dyn Fn(&str) -> Result<String, lingxia_error::Error> + Send + Sync>;

const PAGE_SVC_SLOW: Duration = Duration::from_secs(2);
const PAGE_SVC_READY_TIMEOUT: Duration = Duration::from_secs(10);

/// The opening main or its launch cover reached `OnReady` (see [`set_launch_reveal_gate`]).
static HOME_FIRST_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static RELAUNCH_OBSERVER: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Runs as a reLaunch begins, while the pages it ends are still on screen.
pub fn set_relaunch_observer(observer: fn()) {
    let _ = RELAUNCH_OBSERVER.set(observer);
}

/// Asked once, at home's first render (on a desktop before the first window shows), whether the
/// launch should stay hidden for a cover page a provider is about to open (a sign-in page on a
/// host that requires one).
static LAUNCH_REVEAL_GATE: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();

/// Covers asked for and not opened yet, which a first window waits for as it does for the gate.
static COVERS_OPENING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The desktop's first window is out of sight until the launch is revealed.
static LAUNCH_WINDOW_HELD: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct LaunchReveal {
    gate_asked: bool,
    holding: bool,
    /// Page instance of the cover; its first render lifts the face instead of home's.
    cover: Option<String>,
    /// Page instance of a cover opened before the first window was about to show.
    early_cover: Option<String>,
    /// Home or cover instances that rendered while the face stayed up.
    rendered: std::collections::HashSet<String>,
}

impl LaunchReveal {
    /// The first window is about to show; true when it stays out of sight for a cover.
    fn hold_window(&mut self, cover_opening: bool, gate: impl FnOnce() -> bool) -> bool {
        if !self.gate_asked {
            self.gate_asked = true;
            let early = self.early_cover.take();
            self.holding = match early.as_deref() {
                Some(cover) => !self.rendered.contains(cover),
                None => cover_opening || gate(),
            };
            if self.holding {
                self.cover = early;
            }
        }
        self.holding
    }

    fn rendered_cover(&mut self, id: &str) -> bool {
        if self.early_cover.as_deref() == Some(id) {
            self.rendered.insert(id.to_string());
        }
        self.cover.as_deref() == Some(id)
    }

    /// A home page or the cover rendered; true when the face should lift now.
    fn rendered(&mut self, page_instance_id: &str, gate: impl FnOnce() -> bool) -> bool {
        self.rendered.insert(page_instance_id.to_string());
        if let Some(cover) = self.cover.as_deref() {
            return cover == page_instance_id;
        }
        if !self.gate_asked {
            self.gate_asked = true;
            self.holding = gate();
        }
        !self.holding
    }

    fn bind_cover(&mut self, page_instance_id: &str) -> bool {
        self.cover = Some(page_instance_id.to_string());
        self.rendered.contains(page_instance_id)
    }

    fn release_cover(&mut self, page_instance_id: &str) -> bool {
        if self.early_cover.as_deref() == Some(page_instance_id) {
            self.early_cover = None;
        }
        if self.cover.as_deref() != Some(page_instance_id) {
            return false;
        }
        self.cover = None;
        self.holding = false;
        self.rendered.iter().any(|id| id != page_instance_id)
    }

    fn release_hold(&mut self) -> bool {
        // Released before home rendered: the gate is not asked then.
        self.gate_asked = true;
        self.holding = false;
        self.cover = None;
        self.early_cover = None;
        !self.rendered.is_empty()
    }
}

static LAUNCH_REVEAL: std::sync::Mutex<Option<LaunchReveal>> = std::sync::Mutex::new(None);

fn with_launch_reveal(update: impl FnOnce(&mut LaunchReveal) -> bool) {
    let reveal = {
        let mut guard = LAUNCH_REVEAL.lock().unwrap_or_else(|e| e.into_inner());
        update(guard.get_or_insert_with(LaunchReveal::default))
    };
    if reveal {
        reveal_launch_once();
    }
}

/// Register the provider's hold decision. Returning true keeps the launch face up past home's
/// first render, and on a desktop the first window out of sight, until a cover page renders,
/// [`release_launch_hold`] runs, or the platform timeout ends it.
///
/// The gate answers at once from what it knows, on macOS on the main thread, and calls nothing of
/// the launch: [`release_launch_hold`] in it never returns.
pub fn set_launch_reveal_gate(gate: fn() -> bool) {
    let _ = LAUNCH_REVEAL_GATE.set(gate);
}

/// The provider will not open a cover after all: lift the face at home's first render, or now
/// if that already happened.
pub fn release_launch_hold() {
    if !HOME_FIRST_READY.load(std::sync::atomic::Ordering::Relaxed) {
        with_launch_reveal(LaunchReveal::release_hold);
    }
}

/// Asked by a desktop shell as its first window is about to show: true when a provider is about
/// to cover it. The shell then keeps the window out of sight until `lift_launch_face`, no longer
/// than a timeout of its own.
#[doc(hidden)]
pub fn hold_launch_window() -> bool {
    if HOME_FIRST_READY.load(Ordering::Relaxed) {
        return false;
    }
    let mut guard = LAUNCH_REVEAL.lock().unwrap_or_else(|e| e.into_inner());
    let held = guard
        .get_or_insert_with(LaunchReveal::default)
        .hold_window(COVERS_OPENING.load(Ordering::Relaxed) > 0, || {
            LAUNCH_REVEAL_GATE.get().is_some_and(|gate| gate())
        });
    LAUNCH_WINDOW_HELD.store(held, Ordering::Relaxed);
    held
}

/// A cover being opened. Dropped without [`Self::opened`], it no longer holds the first window.
pub(crate) struct OpeningCover {
    opened: bool,
}

impl OpeningCover {
    pub(crate) fn begin() -> Self {
        COVERS_OPENING.fetch_add(1, Ordering::Relaxed);
        Self { opened: false }
    }

    pub(crate) fn opened(mut self) {
        self.opened = true;
    }
}

impl Drop for OpeningCover {
    fn drop(&mut self) {
        let held = {
            // Not while the first window decides: it would wait for a cover that has failed.
            let _deciding = LAUNCH_REVEAL.lock().unwrap_or_else(|e| e.into_inner());
            COVERS_OPENING.fetch_sub(1, Ordering::Relaxed);
            LAUNCH_WINDOW_HELD.load(Ordering::Relaxed)
        };
        if !self.opened && held {
            release_launch_hold();
        }
    }
}

/// Whether something hides the launch that a cover's first render would end: a launch face, or
/// a first window out of sight.
fn launch_is_hidden() -> bool {
    lingxia_host_config::splash_visible_for().is_some()
        || LAUNCH_WINDOW_HELD.load(Ordering::Relaxed)
}

/// A native cover page is being presented; its first render lifts the launch face.
pub(crate) fn bind_launch_cover(page_instance_id: &str) {
    if HOME_FIRST_READY.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    with_launch_reveal(|state| {
        // Decided under the lock: the first window may be asking right now whether to wait.
        if launch_is_hidden() {
            return state.bind_cover(page_instance_id);
        }
        state.early_cover = Some(page_instance_id.to_string());
        false
    });
}

/// The cover ended before it rendered; fall back to home's own first render.
pub(crate) fn release_launch_cover(page_instance_id: &str) {
    if !HOME_FIRST_READY.load(std::sync::atomic::Ordering::Relaxed) {
        with_launch_reveal(|state| state.release_cover(page_instance_id));
    }
}

/// Show the opening page's recovery panel as soon as it replaces the missing frame.
#[doc(hidden)]
pub fn home_failed_to_render(page: &PageInstance) {
    #[cfg(not(windows))]
    if !page
        .owning_lxapp()
        .current_page()
        .is_ok_and(|current| current.instance_id() == page.instance_id())
    {
        return;
    }
    notify_home_first_ready_once(page);
}

fn notify_home_first_ready_once(page: &PageInstance) {
    if HOME_FIRST_READY.load(Ordering::Relaxed) {
        return;
    }
    let appid = page.appid();
    if lxapp::is_registered_owner(&appid) {
        with_launch_reveal(|state| state.rendered_cover(&page.instance_id_string()));
        return;
    }
    let Some(home) = lingxia_host_config::home_app_id() else {
        return;
    };
    // A launch link can put another main in front without ever opening home.
    if home != appid
        && (cfg!(target_os = "windows")
            || page.is_isolated()
            || lxapp::get_current_lxapp().0 != appid)
    {
        return;
    }
    with_launch_reveal(|state| {
        state.rendered(&page.instance_id_string(), || {
            // Without a launch face this signal shows the first window, which must not wait on
            // a page that renders inside it; a desktop asked before showing it.
            lingxia_host_config::splash_visible_for().is_some()
                && LAUNCH_REVEAL_GATE.get().is_some_and(|gate| gate())
        })
    });
}

fn reveal_launch_once() {
    if HOME_FIRST_READY.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if let Ok(mut guard) = LAUNCH_REVEAL.lock() {
        *guard = None;
    }

    // Hold the signal until the launch face has been up long enough. A page
    // that renders in 200ms would otherwise flash the splash, which reads
    // worse than not having one. The platform-side timeout still caps the
    // wait.
    //
    // Measured from process start: the OS launch frame already carries the
    // same art, so runtime boot is time the user has genuinely spent looking
    // at this face. Android cannot put full-bleed art in its system frame, so
    // its overlay separately enforces the visible hold from its own first
    // draw. A process that never marked a launch face — desktop, where this
    // signal reveals the first window — has nothing to hold for, and waiting
    // would only delay real content.
    let remaining = lingxia_host_config::splash_visible_for()
        .map(|visible| lingxia_host_config::splash_min_duration().saturating_sub(visible))
        .unwrap_or_default();
    if remaining.is_zero() {
        signal_home_first_ready();
        return;
    }
    std::mem::drop(crate::executor::spawn(async move {
        tokio::time::sleep(remaining).await;
        signal_home_first_ready();
    }));
}

fn signal_home_first_ready() {
    let Some(platform) = lxapp::runtime_registry::get_platform() else {
        return;
    };
    use lingxia_platform::traits::prelude::*;
    use lingxia_platform::traits::ui::LaunchHandoff;
    // If the host resolved a campaign in time, it takes over the same layer
    // with its own countdown; otherwise the face lifts straight into the app.
    // A campaign that is not ready by this moment is dropped, never shown late
    // over real content.
    let handoff = match lingxia_host_config::take_pending_campaign() {
        Some((image, duration_ms)) => LaunchHandoff::Campaign {
            image: image.into(),
            duration: std::time::Duration::from_millis(duration_ms.into()),
        },
        None => LaunchHandoff::Reveal,
    };
    platform.lift_launch_face(handoff);
    lingxia_host_config::mark_home_presented();
    // The first toast must not pay for opening the feedback layer.
    if let (Some(layer), Some(home)) = (
        crate::feedback::feedback_layer(),
        lingxia_host_config::home_app_id(),
    ) {
        layer.prewarm(home);
    }
}

/// How waiting for a page's WebView ended.
pub enum PageWebViewAwait {
    /// Attached and loaded.
    Ready(PageInstance),
    /// The WebView could not be created or its document not loaded.
    Failed(String),
    /// The page was removed while waiting.
    Gone,
}

#[derive(Clone)]
struct WebviewSetupResult {
    result: Result<(), String>,
    // Failure cleanup must preserve the error even after the instance is dropped.
    removed_after_failure: bool,
}

type WebviewReadyReceiver = Arc<Mutex<watch::Receiver<Option<WebviewSetupResult>>>>;

struct GpuSetupLease {
    page: PageInstance,
    endpoint: Arc<dyn GpuPageView>,
    committed: bool,
}

impl Drop for GpuSetupLease {
    fn drop(&mut self) {
        if !self.committed {
            self.page.detach_gpu_view_if_matches(&self.endpoint);
        }
    }
}

/// Inner state of a page that can be shared across threads
pub(crate) struct PageInstanceInner {
    id: PageInstanceId,
    appid: String,
    path: String,
    webtag: WebTag,
    /// Surface-owned instance with a per-instance webtag; never resolves by
    /// bare path.
    isolated: Option<lxapp::PageServiceCreator>,

    // Reference to the WebView (optional, set when WebView is ready)
    view: Arc<Mutex<Option<PageView>>>,

    // Time when this page was last active
    last_active_time: Arc<Mutex<Instant>>,
    /// When the container last showed this page; `None` until its first show.
    last_shown: Arc<Mutex<Option<Instant>>>,

    // state of PageInstance
    state: Arc<Mutex<PageState>>,

    // Per-page bridge nonce (used to validate the View<->Logic wiring)
    bridge_nonce: Arc<Mutex<Option<String>>>,
    bridge: PageBridge,

    // notify when WebView wiring is ready (delegate set & setup ran)
    webview_ready_tx: watch::Sender<Option<WebviewSetupResult>>,
    webview_ready_rx: WebviewReadyReceiver,

    isolated_setup: watch::Sender<Option<Result<(), String>>>,

    // Runtime-owned scripts installed at the earliest page-start callback.
    document_start_scripts: Vec<Arc<str>>,

    // Scripts injected on every page load (global + app-level, snapshotted at creation).
    page_scripts: Vec<Arc<str>>,

    // Async notification: bumped on every handle_loaded().
    loaded_tx: watch::Sender<u64>,

    // Bumped each time an entry of this page ends with `onUnload`.
    unloaded_tx: watch::Sender<u64>,

    // Canonical attempt-correlation fold over typed navigation events.
    #[cfg(feature = "webview")]
    navigation_progress: Arc<std::sync::Mutex<lingxia_webview::NavigationProgress>>,

    // Serializes teardown/rebuild transitions of the owed reset, so the timer
    // and an entry racing each other cannot interleave terminate/create sends.
    reset_transition: Arc<std::sync::Mutex<()>>,

    /// Native WebView was reclaimed to free memory. Logic, `data`, and the
    /// instance stay; [`PageInstance::ensure_live_webview`] recreates the view.
    discarded: AtomicBool,
    /// Third-party documents this page shows, by node id.
    #[cfg(feature = "webview")]
    embedded_documents:
        Mutex<std::collections::HashMap<String, embedded_document::EmbeddedDocument>>,
    /// Web flows embedded in this entry of the page.
    #[cfg(feature = "webview")]
    web_flows: Mutex<web_flow::PageFlows>,
    /// Counts the entries of this page that ended, so that a [`PageVisit`] names only its own.
    ended_entries: AtomicU64,
    /// The attached GPU View holds a module instance no connection has used yet.
    gpu_module_fresh: AtomicBool,
    /// A push may arrive between the factory reading its seed and attaching the View.
    pending_theme: Mutex<Option<(lingxia_theme::Worn, u64)>>,
    #[cfg(any(test, feature = "dev"))]
    drawn_theme: Mutex<Option<lingxia_theme::Worn>>,
    webview_create_in_flight: AtomicBool,
    initial_setup_succeeded: AtomicBool,
    /// Installed as the start page or by `lx.nav.reset`; Back leaves the app instead of going home.
    reset_root: AtomicBool,
    logic_sensors: crate::sensors::LogicSensors,
}

/// A page runs on three independent clocks, and conflating them is what let
/// `onReady` fire against a document that had not re-rendered: a logical entry
/// owes one `onLoad`, the container's visibility owes `onShow`/`onHide`, and
/// each rendered document owes one `onReady`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryPhase {
    /// No entry is pending — nothing has been navigated to since the last unload.
    Idle,
    /// An entry is pending; `onLoad` fires once render has started and, for
    /// Logic-enabled pages, the bridge is up.
    LoadOwed,
    /// `onLoad` was delivered for the current entry.
    Loaded,
}

/// Where a page is in the reset it owes after leaving the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageReset {
    /// Nothing owed — the ordinary state of a live page.
    None,
    /// The instance ended; its service and document are still the old ones.
    Pending,
    /// Torn down: the service is gone and the document is parked blank. The
    /// entry that lands on this page owes it a rebuild, and any handshake
    /// arriving before that entry must not boot a lifecycle of its own.
    AwaitingEntry,
}

/// What the container wants, and whether `onShow` has caught up with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Visibility {
    Hidden,
    /// Visible to the container, but `onShow` waits for `onLoad` first.
    ShowOwed,
    Shown,
}

#[derive(Clone, Debug)]
pub struct PageState {
    renderer: PageRenderer,
    // PageInstance(webview) render status
    render_status: PageRenderStatus,
    // page lifecycle event
    event: Option<PageLifecycleEvent>,
    /// How far the current logical entry has got.
    entry: EntryPhase,
    /// What the container wants, and whether `onShow` has caught up with it.
    visibility: Visibility,
    returns_with_host: bool,
    /// Tracks whether the current WebView document has completed its bridge handshake.
    bridge_ready: bool,
    /// Logic-enabled pages must wait for AppService bridge readiness before onLoad.
    requires_bridge_ready: bool,
    /// Whether the current document has had its `onReady`.
    ready_dispatched: bool,
    /// The reset this page owes after leaving the stack.
    reset: PageReset,
    /// A parked page holds an inert blank document while nobody is on it;
    /// its navigation events must not run the render pipeline.
    parked: bool,
    renderer_recovery_pending: bool,
    // Navigation bar state
    pub(crate) navbar_state: NavigationBarState,
    // A malformed page config owns this page's load outcome; it must not
    // silently fall back to chrome defaults.
    config_load_error: Option<String>,
    // Pull-to-refresh enabled flag
    pub(crate) enable_pull_down_refresh: bool,
    /// The View asked to confirm leaving. Belongs to the current document:
    /// a new document, or leaving the stack, clears it.
    leave_guard: LeaveGuard,
    /// Why the instance was disposed, for the result its opener receives.
    leave_reason: Option<crate::page::runtime::CloseReason>,
    // PageInstance orientation overrides
    pub(crate) orientation_override: OrientationOverride,
    /// The page's own `maxTextScale`, which may only lower the lxapp's.
    max_text_scale: Option<f64>,
    /// The page's `appearance` pin from page.json.
    appearance: Option<crate::lxapp::page_chrome::ResolvedAppearance>,
    /// Keep the picture's shape across folds, even when it has no lock.
    presentation_orientation: Option<PageOrientation>,
    /// `page.orientation.lock` from Logic; ends with the instance, at `onUnload`.
    orientation_lock: Option<OrientationConfig>,
    /// The page's current params.
    pub(crate) query: serde_json::Value,
    /// What the entry under way loads with, where `query` moved on before its `onLoad`.
    load_params: Option<serde_json::Value>,
    /// Params given to the open page that its `onParams` has yet to hear, oldest first.
    given: Vec<serde_json::Value>,
    /// A navigation is bringing this instance on screen; `page.visible` starts true.
    entering: bool,
}

impl PageState {
    fn document_is_departing(&self) -> bool {
        self.parked
            || self.reset != PageReset::None
            || self.event == Some(PageLifecycleEvent::OnUnload)
    }

    fn accepts_view_state_patches(&self) -> bool {
        self.bridge_ready && !self.document_is_departing()
    }
}

/// Automation-facing readiness snapshot for a page instance.
#[derive(Clone, Debug, Serialize)]
pub struct PageAutomationState {
    pub webview_attached: bool,
    pub webview_ready: bool,
    pub webview_error: Option<String>,
    pub bridge_ready: bool,
    pub render_state: &'static str,
    pub lifecycle: &'static str,
    pub ready: bool,
    pub query: Value,
}

#[derive(Copy, Clone, PartialEq, Debug)]
enum PageRenderStatus {
    Unstarted,
    Started,
    Finished,
}

/// Navigation type for page navigation within LxApp
/// This enum defines the different types of navigation actions that can be performed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationType {
    /// Launch navigation - open entry page (clear stack)
    Launch = 0,
    /// Forward navigation - push new page
    Forward = 1,
    /// Backward navigation - pop to previous page
    Backward = 2,
    /// Replace navigation - replace current page
    Replace = 3,
    /// Switch tab navigation - switch between tab pages
    SwitchTab = 4,
}

impl NavigationType {
    /// Convert navigation type to an appropriate animation type for platform runtimes
    pub fn to_animation(self) -> AnimationType {
        match self {
            NavigationType::Forward => AnimationType::Forward,
            NavigationType::Backward => AnimationType::Backward,
            _ => AnimationType::None,
        }
    }
}

/// What the View holds against the user leaving its page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeaveGuard {
    /// A leave guard or back handler is mounted: a user back or home asks the View.
    pub held: bool,
    /// A back handler is among them, which alone takes Back on the home app's first page.
    pub back: bool,
}

/// What the user did to leave a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LeaveReason {
    /// Navigation bar back, system back, or the edge swipe.
    Back,
    /// The navigation bar home button.
    Home,
}

impl LeaveReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Home => "home",
        }
    }
}

/// View push asking a guarded page whether the user may leave.
pub(crate) fn leave_request_script(reason: LeaveReason, back_only: bool) -> String {
    let wire = if back_only && matches!(reason, LeaveReason::Back) {
        "back:root"
    } else {
        reason.as_str()
    };
    format!(
        "var f = window.__lingxiaDispatchLeaveRequest; if (typeof f === 'function') f('{}');",
        wire
    )
}

/// Represents a single page in a mini app
#[derive(Clone)]
pub struct PageInstance {
    // Use Arc to share the inner state across threads
    inner: Arc<PageInstanceInner>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PageInstanceId(String);

impl PageInstanceId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn parse(raw: impl Into<String>) -> Option<Self> {
        let value = raw.into();
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        uuid::Uuid::parse_str(trimmed)
            .ok()
            .map(|id| Self(id.hyphenated().to_string()))
    }
}

impl Default for PageInstanceId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for PageInstanceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a GPU page's paste or drop hands over: the clipboard's bytes, a file on disk, or an
/// open descriptor (an Android content URI's).
pub type GpuFileSource<'a> = lingxia_service::storage::TempFileSource<'a>;

fn default_theme() -> lingxia_theme::Worn {
    lingxia_theme::Worn::new(lingxia_theme::default_pack(), Default::default())
}

fn video_turns_display(screen: &lingxia_platform::ScreenInfo) -> bool {
    screen.width.min(screen.height) < lingxia_surface::COMPACT_MAX
}

impl PageInstance {
    /// Reconstruct a PageInstance from a shared inner (used by scheme handler closures).
    pub(crate) fn from_inner(inner: Arc<PageInstanceInner>) -> Self {
        Self { inner }
    }

    fn generate_bridge_nonce() -> String {
        let rng = SystemRandom::new();
        let mut bytes = [0u8; 16];
        // If entropy fails (unlikely), fall back to a time-based token.
        if rng.fill(&mut bytes).is_err() {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                .to_le_bytes();
            bytes.copy_from_slice(&nanos[..16]);
        }
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    }

    /// Build PageState from JSON config
    /// PageConfig is the single source of truth for configuration.
    fn build_page_state(lxapp: &lxapp::LxApp, path: &str) -> PageState {
        // Page JSON describes native page presentation, not just PageSvc
        // behavior. Shape C Views still need custom navigation chrome,
        // orientation, and pull-to-refresh even though they have no Logic
        // runtime. Only the service lifecycle is conditional on `logic`.
        let (page_config, config_load_error) = match PageConfig::from_json(lxapp, path) {
            Ok(config) => (config, None),
            Err(error) => {
                error!("Page config load failed for {}: {}", path, error)
                    .with_appid(lxapp.appid.clone())
                    .with_path(path.to_string());
                (PageConfig::default(), Some(error.to_string()))
            }
        };
        // Resolve renderer & logic requirement from the owning plugin manifest for plugin pages,
        // or from the host lxapp manifest for host pages.
        let (renderer, requires_bridge_ready) =
            if let Some((plugin_id, _)) = plugin::parse_plugin_page_path(path) {
                match lxapp.locked_plugin(&plugin_id) {
                    Some(locked) => (
                        locked.manifest.renderer,
                        lxapp.logic_enabled() && locked.manifest.logic_entry().is_some(),
                    ),
                    None => (PageRenderer::Webview, lxapp.logic_enabled()),
                }
            } else {
                let config = lxapp.config();
                (config.renderer, config.logic_entry().is_some())
            };
        PageState {
            renderer,
            event: None,
            render_status: PageRenderStatus::Unstarted,
            entry: EntryPhase::Idle,
            visibility: Visibility::Hidden,
            returns_with_host: false,
            bridge_ready: false,
            requires_bridge_ready,
            ready_dispatched: false,
            reset: PageReset::None,
            parked: false,
            renderer_recovery_pending: false,
            navbar_state: page_config.create_navbar_state(),
            config_load_error,
            enable_pull_down_refresh: page_config.pull_to_refresh,
            leave_guard: LeaveGuard::default(),
            leave_reason: None,
            presentation_orientation: None,
            orientation_lock: None,
            orientation_override: page_config.get_orientation_override(),
            max_text_scale: page_config.max_text_scale,
            appearance: page_config.appearance,
            query: serde_json::json!({}),
            load_params: None,
            given: Vec::new(),
            entering: false,
        }
    }

    /// Allocate a pending page. Register it before calling `start_webview`.
    pub(crate) fn new(appid: String, path: String, lxapp: &LxApp) -> Self {
        Self::new_with_isolation(appid, path, lxapp, None)
    }

    /// `isolated` marks surface-owned pages: they never resolve by bare path
    /// and their dispose lifecycle belongs to the owning surface.
    pub(crate) fn new_with_isolation(
        appid: String,
        path: String,
        lxapp: &LxApp,
        isolated: Option<lxapp::PageServiceCreator>,
    ) -> Self {
        // Build page state from LxApp configuration
        let page_state = Self::build_page_state(lxapp, &path);
        let id = PageInstanceId::new();
        // Every WebView-owning page gets a per-instance tag: two instances of
        // one route never share registry keys, and platform-side state bound
        // to the tag string dies with its instance.
        // The child marker is reserved for WebViews a page owns. The manifest
        // rejects it in page paths; an unresolved URL is not let through either.
        let webtag = WebTag::new(
            &appid,
            &format!(
                "{}#{}",
                path.replace(WebTag::CHILD_MARKER, "~"),
                id.as_str()
            ),
            Some(lxapp.session.id),
        );
        let bridge_nonce = Self::generate_bridge_nonce();
        let lxapp_arc = lxapp.clone_arc();
        let (ready_tx, ready_rx) = watch::channel(None);
        let (loaded_tx, _) = watch::channel(0u64);
        let (unloaded_tx, _) = watch::channel(0u64);
        let inner = Arc::new(PageInstanceInner {
            #[cfg(feature = "webview")]
            navigation_progress: Arc::new(std::sync::Mutex::new(Default::default())),
            reset_transition: Arc::new(std::sync::Mutex::new(())),
            id,
            appid: appid.clone(),
            path: path.clone(),
            webtag: webtag.clone(),
            isolated,
            last_active_time: Arc::new(Mutex::new(Instant::now())),
            last_shown: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(page_state)),
            view: Arc::new(Mutex::new(None)),
            bridge_nonce: Arc::new(Mutex::new(Some(bridge_nonce))),
            bridge: PageBridge::new(lxapp_arc.clone(), lxapp_arc.executor.clone()),
            webview_ready_tx: ready_tx,
            webview_ready_rx: Arc::new(Mutex::new(ready_rx)),
            isolated_setup: watch::channel(None).0,
            document_start_scripts: lxapp.document_start_scripts_snapshot(),
            page_scripts: lxapp.page_scripts_snapshot(),
            loaded_tx,
            unloaded_tx,
            logic_sensors: Default::default(),
            discarded: AtomicBool::new(false),
            #[cfg(feature = "webview")]
            embedded_documents: Mutex::new(std::collections::HashMap::new()),
            #[cfg(feature = "webview")]
            web_flows: Mutex::default(),
            ended_entries: AtomicU64::new(0),
            gpu_module_fresh: AtomicBool::new(false),
            pending_theme: Mutex::new(None),
            #[cfg(any(test, feature = "dev"))]
            drawn_theme: Mutex::new(None),
            webview_create_in_flight: AtomicBool::new(true),
            initial_setup_succeeded: AtomicBool::new(false),
            reset_root: AtomicBool::new(false),
        });

        let page = Self { inner };
        #[cfg(all(test, feature = "js-appservice"))]
        if let Some(host) = startup_test_host::for_page(&page) {
            host.allocated();
        }
        page
    }

    /// Only the caller that registered this instance starts its native setup.
    /// A candidate that lost a concurrent route lookup must never start.
    pub(crate) fn start_webview<F, Fut>(&self, setup_callback: F)
    where
        F: Fn(&PageInstance) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        self.spawn_view(setup_callback);
    }

    /// Create a headless page (nonce allocated, no WebView created).
    ///
    /// Used for a shared logical page that can be attached to externally
    /// managed WebViews one at a time.
    pub(crate) fn new_headless(appid: String, path: String, lxapp: &LxApp) -> Self {
        let page_state = Self::build_page_state(lxapp, &path);
        let id = PageInstanceId::new();
        let bridge_nonce = Self::generate_bridge_nonce();
        let webtag = WebTag::new(&appid, &path, Some(lxapp.session.id));
        let lxapp_arc = lxapp.clone_arc();
        let (ready_tx, ready_rx) = watch::channel(None);
        let (loaded_tx, _) = watch::channel(0u64);
        let (unloaded_tx, _) = watch::channel(0u64);
        let inner = Arc::new(PageInstanceInner {
            #[cfg(feature = "webview")]
            navigation_progress: Arc::new(std::sync::Mutex::new(Default::default())),
            reset_transition: Arc::new(std::sync::Mutex::new(())),
            id,
            appid,
            path,
            webtag,
            isolated: None,
            last_active_time: Arc::new(Mutex::new(Instant::now())),
            last_shown: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(page_state)),
            view: Arc::new(Mutex::new(None)),
            bridge_nonce: Arc::new(Mutex::new(Some(bridge_nonce))),
            bridge: PageBridge::new(lxapp_arc.clone(), lxapp_arc.executor.clone()),
            webview_ready_tx: ready_tx,
            webview_ready_rx: Arc::new(Mutex::new(ready_rx)),
            isolated_setup: watch::channel(None).0,
            document_start_scripts: lxapp.document_start_scripts_snapshot(),
            page_scripts: lxapp.page_scripts_snapshot(),
            loaded_tx,
            unloaded_tx,
            logic_sensors: Default::default(),
            discarded: AtomicBool::new(false),
            #[cfg(feature = "webview")]
            embedded_documents: Mutex::new(std::collections::HashMap::new()),
            #[cfg(feature = "webview")]
            web_flows: Mutex::default(),
            ended_entries: AtomicU64::new(0),
            gpu_module_fresh: AtomicBool::new(false),
            pending_theme: Mutex::new(None),
            #[cfg(any(test, feature = "dev"))]
            drawn_theme: Mutex::new(None),
            webview_create_in_flight: AtomicBool::new(false),
            initial_setup_succeeded: AtomicBool::new(false),
            reset_root: AtomicBool::new(false),
        });
        Self { inner }
    }

    pub fn bridge_nonce(&self) -> Option<String> {
        self.inner.bridge_nonce.lock().ok().and_then(|v| v.clone())
    }

    pub fn instance_id(&self) -> PageInstanceId {
        self.inner.id.clone()
    }

    pub fn instance_id_string(&self) -> String {
        self.inner.id.to_string()
    }

    /// Surface-owned instance with a per-instance webtag; never resolves by
    /// bare path.
    pub(crate) fn is_isolated(&self) -> bool {
        self.inner.isolated.is_some()
    }

    pub(crate) fn is_discarded(&self) -> bool {
        self.inner.discarded.load(Ordering::SeqCst)
    }

    pub(crate) fn is_reset_root(&self) -> bool {
        self.inner.reset_root.load(Ordering::SeqCst)
    }

    pub(crate) fn set_reset_root(&self, value: bool) {
        self.inner.reset_root.store(value, Ordering::SeqCst);
    }

    pub(crate) fn has_live_webview(&self) -> bool {
        self.has_webview() && !self.is_discarded()
    }

    /// Whether a WebView is attached; never without WebView support.
    pub(crate) fn has_webview(&self) -> bool {
        self.page_view()
            .is_some_and(|view| !matches!(view, PageView::Gpu(_)))
    }

    pub(crate) fn has_live_view(&self) -> bool {
        self.page_view().is_some() && !self.is_discarded()
    }

    pub(crate) fn view_create_in_flight(&self) -> bool {
        self.inner.webview_create_in_flight.load(Ordering::SeqCst)
    }

    /// Destroy the native WebView without unloading the page. Logic, `data`,
    /// query, and the instance stay; the next show recreates the document.
    pub(crate) fn discard_webview(&self) -> Result<(), lingxia_error::Error> {
        if self.is_isolated() {
            return Ok(());
        }
        if self.inner.webview_create_in_flight.load(Ordering::SeqCst) {
            return Ok(());
        }
        // The budget works from a snapshot; the app may have been shown, or
        // this tab entered, since it was taken.
        let lxapp = self.owning_lxapp();
        if lxapp.is_shown() || lxapp.get_page_stack().contains(&self.instance_id_string()) {
            return Ok(());
        }
        let Some(view) = self.page_view() else {
            self.inner.discarded.store(true, Ordering::SeqCst);
            return Ok(());
        };
        self.cancel_bridge_work();
        self.end_entry();
        if let Ok(mut webview_guard) = self.inner.view.lock() {
            let _ = webview_guard.take();
        }
        #[cfg(feature = "webview")]
        if let Some(webview) = view.webview() {
            destroy_webview_if_matches(&self.webtag(), &webview);
        }
        view.dispose();
        if let Ok(mut state) = self.inner.state.lock() {
            Self::invalidate_document_state(&mut state);
        }
        let _ = self.inner.webview_ready_tx.send(None);
        self.inner.discarded.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Recreate a discarded page WebView. No-op when the view is already live
    /// or a create is already in flight.
    pub(crate) fn ensure_live_webview(&self) {
        if self.has_live_view() {
            return;
        }
        if !self.is_discarded() {
            return;
        }
        if self
            .inner
            .webview_create_in_flight
            .swap(true, Ordering::SeqCst)
        {
            return;
        }
        self.inner.discarded.store(false, Ordering::SeqCst);
        let _ = self.inner.webview_ready_tx.send(None);
        self.spawn_view(|page| {
            let page = page.clone();
            async move {
                let result = page.reload_view().map_err(|err| err.to_string());
                if let Err(ref err) = result {
                    // Same-tag creates refuse a registered view, so a kept
                    // one would fail every later reload.
                    let attached = page.inner.view.lock().ok().and_then(|mut v| v.take());
                    if let Some(view) = attached {
                        #[cfg(feature = "webview")]
                        if let Some(webview) = view.webview() {
                            destroy_webview_if_matches(&page.webtag(), &webview);
                        }
                        view.dispose();
                    }
                    page.inner.discarded.store(true, Ordering::SeqCst);
                    crate::warn!("failed to reload discarded page WebView: {err}")
                        .with_appid(page.appid())
                        .with_path(page.path());
                }
                result
            }
        });
    }

    fn spawn_view<F, Fut>(&self, setup_callback: F)
    where
        F: Fn(&PageInstance) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        if self.renderer() == PageRenderer::Gpu {
            #[cfg(test)]
            if crate::GPU_VIEWS_HELD.get() {
                return;
            }
            let page = self.clone();
            let factory = view::gpu_factory();
            std::mem::drop(crate::executor::spawn(async move {
                let result = match factory {
                    Some(factory) => page.setup_gpu_view(factory.as_ref(), setup_callback).await,
                    None => Err("GPU renderer is unavailable in this host".into()),
                };
                page.finish_webview_setup(result);
            }));
        } else {
            #[cfg(feature = "webview")]
            self.spawn_strict_webview(setup_callback);
            #[cfg(not(feature = "webview"))]
            {
                drop(setup_callback);
                let error = crate::webview_unsupported(&format!("page {}", self.path()));
                crate::error!("{error}")
                    .with_appid(self.appid())
                    .with_path(self.path());
                self.finish_webview_setup(Err(error.to_string()));
            }
        }
    }

    pub(crate) fn logic_sensors(&self) -> &crate::sensors::LogicSensors {
        &self.inner.logic_sensors
    }

    pub(crate) fn is_registered_for_view_setup(&self) -> bool {
        let app = self.owning_lxapp();
        !app.session.is_cancelled()
            && !app.session.is_retired()
            && !self.document_is_departing()
            && app.get_page_by_instance_id(&self.instance_id()).is_some()
    }

    pub(crate) async fn setup_gpu_view<F, Fut>(
        &self,
        factory: &dyn GpuPageViewFactory,
        setup: F,
    ) -> Result<(), String>
    where
        F: Fn(&PageInstance) -> Fut,
        Fut: Future<Output = Result<(), String>>,
    {
        if !self.is_registered_for_view_setup() {
            return Err("GPU page departed before creation".into());
        }
        let endpoint = tokio::time::timeout(Duration::from_secs(30), factory.create(self.clone()))
            .await
            .map_err(|_| "GPU View creation timed out")?
            .map_err(|error| error.to_string())?;
        if !self.is_registered_for_view_setup() {
            endpoint.dispose();
            return Err("GPU page departed during creation".into());
        }
        if let Err(error) = self.attach_gpu_view(endpoint.clone()) {
            endpoint.dispose();
            return Err(error.to_string());
        }
        let mut lease = GpuSetupLease {
            page: self.clone(),
            endpoint,
            committed: false,
        };
        let result = setup(self).await.and_then(|()| {
            if self.is_registered_for_view_setup() {
                Ok(())
            } else {
                Err("GPU page departed during setup".into())
            }
        });
        lease.committed = result.is_ok();
        result
    }

    fn detach_gpu_view_if_matches(&self, endpoint: &Arc<dyn GpuPageView>) {
        let detached = {
            let mut view = self.inner.view.lock().unwrap();
            if matches!(view.as_ref(), Some(PageView::Gpu(current)) if Arc::ptr_eq(current, endpoint))
            {
                view.take()
            } else {
                None
            }
        };
        if let Some(view) = detached {
            self.inner.bridge.cancel_gpu_endpoint(self, endpoint);
            view.dispose();
        }
    }

    #[cfg(feature = "webview")]
    fn spawn_strict_webview<F, Fut>(&self, setup_callback: F)
    where
        F: Fn(&PageInstance) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        #[cfg(all(test, feature = "js-appservice"))]
        if let Some(host) = startup_test_host::for_page(self) {
            host.run_setup(self, setup_callback(self));
            return;
        }
        let page_weak_for_lx = Arc::downgrade(&self.inner);
        let lxapp = self.owning_lxapp();
        let runtime_for_nav = lxapp.platform.clone();
        let appid_for_nav = self.appid();
        let session_id_for_nav = lxapp.session_id();
        let runtime_for_new_window = lxapp.platform.clone();
        let appid_for_new_window = self.appid();
        let session_id_for_new_window = lxapp.session_id();
        let isolated = self.is_isolated();
        let webtag = self.webtag();

        let session = WebViewBuilder::app_page(webtag)
            .surface_owned(isolated)
            .delegate(Arc::new(self.clone()))
            .on_scheme("lx", move |req| {
                let page_weak_for_lx = page_weak_for_lx.clone();
                async move {
                    let Some(inner) = page_weak_for_lx.upgrade() else {
                        return None.into();
                    };
                    let page = PageInstance::from_inner(inner);
                    let lxapp = page.owning_lxapp();
                    if lxapp.status() == LxAppSessionStatus::Closed
                        && !lxapp.serves_native_plugin_page_unopened()
                    {
                        return None.into();
                    }
                    lxapp.handle_lingxia_request(&page, req).into()
                }
            })
            .on_navigation(move |request| {
                let url = request.url.as_str();
                let scheme = url.split(':').next().unwrap_or("");
                match scheme {
                    "lx" | "data" | "blob" => NavigationPolicy::Allow,
                    _ => {
                        if scheme != "about" {
                            open_url_detached(
                                runtime_for_nav.clone(),
                                OpenUrlRequest {
                                    owner_appid: appid_for_nav.clone(),
                                    owner_session_id: session_id_for_nav,
                                    url: url.to_string(),
                                    target: OpenUrlTarget::External,
                                },
                            );
                        }
                        NavigationPolicy::Cancel
                    }
                }
            })
            .on_new_window(move |url| {
                open_url_detached(
                    runtime_for_new_window.clone(),
                    OpenUrlRequest {
                        owner_appid: appid_for_new_window.clone(),
                        owner_session_id: session_id_for_new_window,
                        url: url.to_string(),
                        target: OpenUrlTarget::SelfTarget,
                    },
                );
                NewWindowPolicy::Cancel
            })
            .create();

        let page_for_task = self.clone();
        let appid_clone = self.appid();
        let path_clone = self.path();
        crate::executor::spawn(async move {
            let result = match session.wait_ready().await {
                Ok(webview_controller) => {
                    page_for_task.attach_webview(webview_controller.clone());
                    setup_callback(&page_for_task).await
                }
                Err(e) => {
                    let still_registered = page_for_task
                        .owning_lxapp()
                        .get_page_by_instance_id(&page_for_task.instance_id())
                        .is_some();
                    if page_for_task.document_is_departing() || !still_registered {
                        debug!("Cancelled WebView creation for departed page: {}", e)
                            .with_appid(appid_clone)
                            .with_path(path_clone);
                    } else {
                        error!("Failed to create WebView: {}", e)
                            .with_appid(appid_clone)
                            .with_path(path_clone);
                    }
                    Err(e.to_string())
                }
            };
            page_for_task.finish_webview_setup(result);
        });
    }

    pub(crate) fn finish_webview_setup(&self, result: Result<(), String>) {
        self.inner
            .webview_create_in_flight
            .store(false, Ordering::SeqCst);
        let removed_after_failure = match &result {
            Ok(()) => {
                self.inner
                    .initial_setup_succeeded
                    .store(true, Ordering::SeqCst);
                false
            }
            Err(_) if self.inner.initial_setup_succeeded.load(Ordering::SeqCst) => {
                self.inner.discarded.store(true, Ordering::SeqCst);
                false
            }
            // A failed first setup has no PageSvc to restore.
            Err(error) => self.owning_lxapp().remove_failed_page(self, error),
        };
        self.mark_webview_ready(WebviewSetupResult {
            result,
            removed_after_failure,
        });
    }

    /// The webview tag identifying this page instance's view (also the
    /// page key passed to [`crate::NativeComponentHost::on_page_destroyed`]).
    pub fn webtag(&self) -> WebTag {
        self.inner.webtag.clone()
    }

    pub(crate) fn bridge(&self) -> PageBridge {
        self.inner.bridge.clone()
    }

    pub(crate) fn owning_lxapp(&self) -> Arc<LxApp> {
        self.inner.bridge.lxapp()
    }

    pub(crate) fn cancel_bridge_work(&self) {
        self.inner.bridge.cancel_page_work(self);
    }

    /// Records that this instance ended and owes a reset.
    pub(crate) fn mark_reset_pending(&self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.reset = PageReset::Pending;
        }
    }

    /// Claims the owed teardown, if this page still owes one.
    pub(crate) fn take_reset_pending(&self) -> bool {
        let Ok(mut state) = self.inner.state.lock() else {
            return false;
        };
        if state.reset == PageReset::Pending {
            state.reset = PageReset::AwaitingEntry;
            return true;
        }
        false
    }

    /// Claims the owed rebuild, if this page was torn down and none ran yet.
    pub(crate) fn take_reset_awaiting_entry(&self) -> bool {
        let Ok(mut state) = self.inner.state.lock() else {
            return false;
        };
        if state.reset == PageReset::AwaitingEntry {
            state.reset = PageReset::None;
            return true;
        }
        false
    }

    /// Serializes teardown/rebuild transitions across the timer and an entry.
    pub(crate) fn reset_transition_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.inner
            .reset_transition
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Parks the retained WebView while nobody is on the page: the document
    /// is replaced with an inert blank one, so no stale DOM (or open popup)
    /// survives to the next entry and no page code runs off-screen.
    /// Whether Logic may still push `setData` into this document.
    ///
    /// Handshake `ready` is kept across a warm-webview restart, so it cannot
    /// answer this. Same-route relaunch parks and rebuilds the document
    /// while the old service is still flushing a 16ms batch — that is the
    /// setData / teardown race. Drop the patch: `this.data` already has it
    /// and the next snapshot reserializes live state.
    pub(crate) fn accepts_view_state_patches(&self) -> bool {
        self.inner
            .state
            .lock()
            .is_ok_and(|state| state.accepts_view_state_patches())
    }

    pub(crate) fn document_is_departing(&self) -> bool {
        self.inner
            .state
            .lock()
            .is_ok_and(|state| state.document_is_departing())
    }

    /// The page was covered or left inside the app; see [`view::GpuPageView::page_left`].
    pub(crate) fn leave_view(&self) {
        if let Some(PageView::Gpu(view)) = self.page_view()
            && let Err(error) = view.page_left()
        {
            warn!("Failed to tell the GPU View its page was left: {}", error)
                .with_appid(self.appid())
                .with_path(self.path());
        }
    }

    /// Its lxapp's window goes, which no host reports for the page: one that heard `onShow` hears
    /// `onHide`, and none counts as shown any more.
    pub(crate) fn hide_at_close(&self) {
        self.dispatch_lifecycle_event(PageLifecycleEvent::OnHide);
    }

    /// Remember the instance even if its first show is still waiting for load.
    pub(crate) fn move_with_host(&self, seen: bool, on_screen: bool) {
        let mut events = Vec::new();
        {
            let mut state = self.inner.state.lock().unwrap();
            let event = if seen {
                if !std::mem::take(&mut state.returns_with_host) || !on_screen {
                    return;
                }
                PageLifecycleEvent::OnShow
            } else {
                if !on_screen || state.visibility == Visibility::Hidden {
                    return;
                }
                PageLifecycleEvent::OnHide
            };
            Self::collect_lifecycle_events(&mut state, event, &mut events);
            state.returns_with_host = !seen;
        }
        if !seen {
            self.pause_logic_sensors();
        }
        self.fire_lifecycle_events(events);
        if seen {
            self.mark_active();
        }
    }

    /// Marks the document departing; `blank_document` also swaps a WebView's
    /// document for an inert one. A GPU View is always parked.
    pub(crate) fn park_view(&self, blank_document: bool) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.parked = true;
        }
        if let Some(PageView::Gpu(view)) = self.page_view() {
            self.inner.gpu_module_fresh.store(false, Ordering::SeqCst);
            if let Err(error) = view.park() {
                warn!("Failed to park GPU View: {}", error)
                    .with_appid(self.appid())
                    .with_path(self.path());
            }
            return;
        }
        if !blank_document {
            return;
        }
        // Transparent so the host-owned page background shows through.
        const PARKED_DOCUMENT: &str = "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
             <style>html,body{background:transparent}</style></head><body></body></html>";
        #[cfg(feature = "webview")]
        if let Some(controller) = self.webview_controller()
            && let Err(err) =
                controller.load_data(LoadDataRequest::new(PARKED_DOCUMENT, &self.base_url()))
        {
            warn!("Failed to park document for {}: {}", self.path(), err)
                .with_appid(self.appid())
                .with_path(self.path());
        }
    }

    /// Prepare a retained WebView for a freshly-created PageSvc.
    ///
    /// A cold app-service restart keeps the native page instance, so the
    /// normal attach path cannot clear the old worker's bridge/lifecycle state.
    pub(crate) fn prepare_for_service_restart(&self) {
        self.cancel_bridge_work();
        if let Ok(mut state) = self.inner.state.lock() {
            Self::reset_for_service_restart(&mut state);
        }
    }

    /// A cold restart replaces Logic under a page that stays where it is: the same visit of it, so
    /// a [`PageVisit`] stays good, while its web flows end.
    pub(crate) fn prepare_for_cold_restart(&self) {
        self.cancel_bridge_work();
        #[cfg(feature = "webview")]
        self.end_web_flows(|| {});
        if let Ok(mut state) = self.inner.state.lock() {
            Self::reset_for_cold_restart(&mut state);
        }
    }

    fn reset_for_service_restart(state: &mut PageState) {
        // reset_webview_lifecycle_state clears the flag, but a parked view
        // stays parked across the restart.
        let parked = state.parked;
        Self::reset_webview_lifecycle_state(state);
        state.parked = parked;
    }

    /// An entered page keeps its entry: the new Logic owes it `onLoad` even
    /// while it is hidden (a covering tab, an inactive window, a page below
    /// the top). Rewound to Idle, a hidden page reads as a preloaded tab that
    /// was never entered — the handshake will not boot it and a later show
    /// cannot either, so it never loads again.
    fn reset_for_cold_restart(state: &mut PageState) {
        let entered = Self::has_open_entry(state);
        Self::reset_for_service_restart(state);
        if entered {
            state.entry = EntryPhase::LoadOwed;
        }
    }

    pub(crate) fn needs_renderer_recovery(&self) -> bool {
        self.inner
            .state
            .lock()
            .is_ok_and(|state| state.renderer_recovery_pending)
    }

    /// WKWebView survives renderer loss; only its document must be rebuilt.
    #[cfg(target_vendor = "apple")]
    pub(crate) fn recover_renderer(&self) -> Result<(), lingxia_error::Error> {
        let _transition = self.reset_transition_guard();
        {
            let mut state = self.inner.state.lock().unwrap();
            if !std::mem::take(&mut state.renderer_recovery_pending) {
                return Ok(());
            }
            // A departed page already owes a fresh document on its next entry.
            if state.document_is_departing() {
                return Ok(());
            }
        }
        if !self.has_webview() {
            return Ok(());
        }
        if let Err(error) = self.reload_view() {
            self.inner.state.lock().unwrap().renderer_recovery_pending = true;
            return Err(error);
        }
        Ok(())
    }

    /// Dev sessions: load this WebView page's HTML again, from the bundle the session just
    /// synced, after a save to its View. Logic, its `data` and the instance stay, and the host
    /// pushes that state to the new document at bridge-ready; only `onReady` replays. A page
    /// that is leaving, or whose WebView was discarded, builds the new document on its next
    /// entry. Returns whether a document was loaded.
    pub fn reload_web_document_for_dev(&self) -> Result<bool, lingxia_error::Error> {
        let _transition = self.reset_transition_guard();
        if !self.has_live_webview() || self.document_is_departing() {
            return Ok(false);
        }
        self.cancel_bridge_work();
        if let Ok(mut state) = self.inner.state.lock() {
            Self::invalidate_document_state(&mut state);
        }
        self.reload_view()?;
        Ok(true)
    }

    fn invalidate_document_state(state: &mut PageState) {
        // Logic and the entry/query survive. Replaying onLoad would reset
        // forms and duplicate subscriptions; only onReady belongs to the new DOM.
        state.bridge_ready = false;
        state.ready_dispatched = false;
        state.render_status = PageRenderStatus::Unstarted;
        state.leave_guard = LeaveGuard::default();
        state.presentation_orientation = None;
    }

    fn invalidate_renderer_state(state: &mut PageState) {
        Self::invalidate_document_state(state);
        state.renderer_recovery_pending = true;
    }

    /// Apply a re-read page config to a retained instance. Dev reload and hot swap use this
    /// so the navigation bar and the rest of the native chrome follow the View's `config`.
    pub(crate) fn apply_reloaded_page_json(&self, lxapp: &LxApp) {
        let (page_config, config_load_error) = match PageConfig::from_json(lxapp, &self.path()) {
            Ok(config) => (config, None),
            Err(error) => {
                error!("Page config load failed for {}: {}", self.path(), error)
                    .with_appid(lxapp.appid.clone())
                    .with_path(self.path().to_string());
                (PageConfig::default(), Some(error.to_string()))
            }
        };
        if let Ok(mut state) = self.inner.state.lock() {
            // Declared parts follow the file; what Logic set stays until Logic sets it again.
            let mut navbar = page_config.create_navbar_state();
            navbar.restore_patchable_from(&state.navbar_state);
            state.navbar_state = navbar;
            state.config_load_error = config_load_error;
            state.enable_pull_down_refresh = page_config.pull_to_refresh;
            state.orientation_override = page_config.get_orientation_override();
            state.max_text_scale = page_config.max_text_scale;
            state.appearance = page_config.appearance;
        }
        self.push_text_scale_limit();
        self.push_appearance_pin();
    }

    /// Attach WebView to this page (called when WebView is ready)
    #[cfg(feature = "webview")]
    pub fn attach_webview(&self, webview: Arc<WebView>) {
        let mut should_reset_lifecycle = false;
        if let Ok(mut webview_guard) = self.inner.view.lock() {
            let current_webview_is_same = webview_guard
                .as_ref()
                .and_then(PageView::webview)
                .map(|current| Arc::ptr_eq(&current, &webview));
            should_reset_lifecycle =
                Self::should_reset_lifecycle_on_attach(current_webview_is_same);
            *webview_guard = Some(PageView::Web(webview));
        }
        if should_reset_lifecycle && let Ok(mut state) = self.inner.state.lock() {
            Self::reset_webview_lifecycle_state(&mut state);
        }
    }

    #[cfg(feature = "webview")]
    /// Admit a platform-attested WebView message into this page's bridge.
    ///
    /// The message context remains attached through protocol decode and host
    /// route dispatch so authorization can be installed at one admission seam.
    pub fn handle_incoming_web_message(
        &self,
        message: IncomingWebMessage,
    ) -> Result<(), lingxia_error::Error> {
        self.inner.bridge.handle_incoming(self, message)
    }

    /// A typed message from the current GPU View, straight from its worker thread.
    pub fn gpu_view_event(
        &self,
        endpoint: &Arc<dyn GpuPageView>,
        generation: GpuViewGeneration,
        event: GpuViewEvent,
    ) -> Result<(), lingxia_error::Error> {
        if !self.is_current_gpu_endpoint(endpoint) {
            return Err(lingxia_error::Error::internal(
                "GPU endpoint is no longer attached",
            ));
        }
        self.inner
            .bridge
            .handle_gpu_event(self, endpoint, generation, event)
    }

    /// A GPU View of a page without Logic, which never connects: its host answers what it would
    /// ask Logic, so a `<link to>` navigates, `<page title>` and leave guards work, and nothing
    /// it asks waits forever.
    pub fn gpu_view_event_without_logic(
        &self,
        endpoint: &Arc<dyn GpuPageView>,
        event: GpuViewEvent,
    ) -> Result<(), lingxia_error::Error> {
        self.inner
            .bridge
            .handle_gpu_event_without_logic(self, endpoint, event)
    }

    /// What the current GPU View made of its typed state writes.
    pub fn gpu_state_signal(
        &self,
        endpoint: &Arc<dyn GpuPageView>,
        generation: GpuViewGeneration,
        signal: GpuStateSignal,
    ) -> Result<(), lingxia_error::Error> {
        if !self.is_current_gpu_endpoint(endpoint) {
            return Err(lingxia_error::Error::internal(
                "GPU endpoint is no longer attached",
            ));
        }
        self.inner
            .bridge
            .handle_gpu_state_signal(self, endpoint, generation, signal)
    }

    pub(crate) fn is_current_gpu_endpoint(&self, endpoint: &Arc<dyn GpuPageView>) -> bool {
        self.is_registered_for_view_setup()
            && matches!(self.page_view(), Some(PageView::Gpu(current)) if Arc::ptr_eq(&current, endpoint))
    }

    /// Host-requested recovery of the currently attached GPU View and its bridge.
    pub fn reload_gpu_view(
        &self,
        endpoint: &Arc<dyn GpuPageView>,
    ) -> Result<(), lingxia_error::Error> {
        if !self.is_current_gpu_endpoint(endpoint) {
            return Err(lingxia_error::Error::internal(
                "GPU endpoint is no longer attached",
            ));
        }
        self.notify_render_started_inner();
        endpoint.reload()?;
        self.connect_gpu_bridge(endpoint, true)
    }

    /// `reloaded`: the View's runtime was just replaced.
    fn connect_gpu_bridge(
        &self,
        endpoint: &Arc<dyn GpuPageView>,
        reloaded: bool,
    ) -> Result<(), lingxia_error::Error> {
        if !self.logic_enabled() {
            // Nothing connects; the host keeps a connection of its own for the attached View's
            // work, ticketed afresh for a new runtime so the old one's answers die with it. A
            // View that is not attached is refused when it first asks, so there is nothing to bind.
            if self.is_current_gpu_endpoint(endpoint) {
                self.inner
                    .bridge
                    .bind_gpu_without_logic(self, endpoint, reloaded)?;
            }
            return Ok(());
        }
        let generation = self.inner.bridge.bind_gpu(self, endpoint)?;
        if let Err(error) = endpoint.connect(generation) {
            self.inner.bridge.cancel_gpu_generation(self, generation);
            return Err(error);
        }
        Ok(())
    }

    /// Get complete page state
    pub fn get_page_state(&self) -> Option<PageState> {
        self.inner.state.lock().ok().map(|state| state.clone())
    }

    // Only the entry clock rewinds here. `onReady` belongs to the rendered
    // document, so a cached instance that re-enters without a document reload
    // has nothing new to be ready about.
    fn request_on_load(state: &mut PageState) {
        state.entry = EntryPhase::LoadOwed;
        Self::forget_given(state);
        state.reset = PageReset::None;
        if state.visibility == Visibility::Shown {
            state.visibility = Visibility::ShowOwed;
        }
    }

    /// Handshake auto-boots `onLoad` only for a page that is already supposed
    /// to be on screen, or an isolated surface. A Hidden Idle page is a warm
    /// instance waiting for an entry — preloaded tabs — and must not run
    /// `onLoad` until switchTab / launch / navigate requests it.
    fn handshake_should_request_on_load(state: &PageState, isolated: bool) -> bool {
        state.entry == EntryPhase::Idle
            && state.reset == PageReset::None
            && (isolated || state.visibility != Visibility::Hidden)
    }

    /// `switchTab` onto a warm tab is a visibility flip, not a new entry.
    fn switch_tab_should_request_on_load(entry: EntryPhase) -> bool {
        entry == EntryPhase::Idle
    }

    /// Whether the page has an entry that has not ended yet — `onLoad` was
    /// delivered or is owed, and no `onUnload` has closed it since. A
    /// preloaded tab never entered, and a page that left the stack already
    /// unloaded; neither owes another `onUnload`.
    pub(crate) fn owes_on_unload(&self) -> bool {
        self.inner
            .state
            .lock()
            .map(|state| Self::has_open_entry(&state))
            .unwrap_or(true)
    }

    /// `onUnload` for a page that leaves the stack, unless its `onLoad` was never asked for.
    fn unload_entry(&self) {
        if self.owes_on_unload() {
            self.dispatch_lifecycle_event(PageLifecycleEvent::OnUnload);
        }
    }

    fn has_open_entry(state: &PageState) -> bool {
        state.entry != EntryPhase::Idle
            && state.reset == PageReset::None
            && state.event != Some(PageLifecycleEvent::OnUnload)
    }

    /// The document finished and `onLoad` was delivered, but the page is not
    /// on screen, so `onReady` is owed to its next show. A reload of such a
    /// page is complete; waiting for ready would wait for the user.
    pub fn loaded_while_hidden(&self) -> bool {
        self.inner
            .state
            .lock()
            .is_ok_and(|state| Self::is_loaded_while_hidden(&state))
    }

    /// A GPU page presents no frame while hidden: `onLoad` ends its load, and without Logic
    /// nothing is left to wait for.
    fn is_loaded_while_hidden(state: &PageState) -> bool {
        let loaded = state.entry == EntryPhase::Loaded;
        state.visibility == Visibility::Hidden
            && match state.renderer {
                PageRenderer::Gpu => loaded || !state.requires_bridge_ready,
                _ => loaded && state.render_status == PageRenderStatus::Finished,
            }
    }

    /// `onLoad` reached the current entry.
    pub fn entry_loaded(&self) -> bool {
        self.inner
            .state
            .lock()
            .is_ok_and(|state| state.entry == EntryPhase::Loaded)
    }

    pub(crate) fn switch_tab_owes_on_load(&self) -> bool {
        self.inner
            .state
            .lock()
            .map(|state| Self::switch_tab_should_request_on_load(state.entry))
            .unwrap_or(true)
    }

    fn should_reset_lifecycle_on_attach(current_webview_is_same: Option<bool>) -> bool {
        matches!(current_webview_is_same, Some(false))
    }

    fn reset_webview_lifecycle_state(state: &mut PageState) {
        // A page the container shows before its first `onShow` was delivered is visible too.
        let is_currently_visible = state.event == Some(PageLifecycleEvent::OnShow)
            || state.visibility == Visibility::ShowOwed;
        state.event = None;
        state.parked = false;
        state.render_status = PageRenderStatus::Unstarted;
        state.visibility = if is_currently_visible {
            Visibility::ShowOwed
        } else {
            Visibility::Hidden
        };
        state.entry = EntryPhase::Idle;
        Self::forget_given(state);
        state.bridge_ready = false;
        state.ready_dispatched = false;
        state.leave_guard = LeaveGuard::default();
        state.presentation_orientation = None;
    }

    fn collect_ready_lifecycle_events(
        state: &mut PageState,
        events_to_fire: &mut Vec<(PageLifecycleEvent, Option<String>)>,
    ) {
        if state.entry == EntryPhase::LoadOwed
            && (!state.requires_bridge_ready || state.bridge_ready)
            && !matches!(state.render_status, PageRenderStatus::Unstarted)
        {
            let params = state.load_params.take();
            let query = serde_json::to_string(params.as_ref().unwrap_or(&state.query)).ok();
            events_to_fire.push((PageLifecycleEvent::OnLoad, query));
            state.entry = EntryPhase::Loaded;
        }

        if state.entry == EntryPhase::Loaded {
            let given = std::mem::take(&mut state.given);
            let given = given.iter().map(|params| Some(params.to_string()));
            events_to_fire.extend(given.map(|params| (PageLifecycleEvent::OnParams, params)));
        }

        // Weixin ordering for the first visible load is Load -> Show -> Ready.
        if state.entry == EntryPhase::Loaded && state.visibility == Visibility::ShowOwed {
            events_to_fire.push((PageLifecycleEvent::OnShow, None));
            state.visibility = Visibility::Shown;
            state.event = Some(PageLifecycleEvent::OnShow);
        }

        // `onReady` is the first-paint hook of a visible entry. A document
        // that finished off-screen (preloaded tab) waits until Show.
        if state.entry == EntryPhase::Loaded
            && (!state.requires_bridge_ready || state.bridge_ready)
            && state.render_status == PageRenderStatus::Finished
            && !state.ready_dispatched
            && state.visibility == Visibility::Shown
        {
            events_to_fire.push((PageLifecycleEvent::OnReady, None));
            state.ready_dispatched = true;
        }
    }

    /// Gives the page its current params, if any. An entry yet to begin loads with them; an open
    /// one hears them in `onParams`, also when they are the ones it has.
    fn give_params(state: &mut PageState) {
        let empty = state
            .query
            .as_object()
            .is_none_or(|params| params.is_empty());
        if !empty && state.entry != EntryPhase::Idle {
            state.given.push(state.query.clone());
        }
    }

    /// Changes the params of a page that may still wait for its `onLoad`, which keeps its own.
    fn change_params(state: &mut PageState, params: serde_json::Value) {
        let before = std::mem::replace(&mut state.query, params);
        if state.entry == EntryPhase::LoadOwed {
            state.load_params.get_or_insert(before);
        }
    }

    fn forget_given(state: &mut PageState) {
        state.load_params = None;
        state.given.clear();
    }

    fn collect_hidden_or_unloaded_lifecycle_event(
        state: &mut PageState,
        event: PageLifecycleEvent,
        events_to_fire: &mut Vec<(PageLifecycleEvent, Option<String>)>,
    ) {
        debug_assert!(matches!(
            event,
            PageLifecycleEvent::OnHide | PageLifecycleEvent::OnUnload
        ));

        state.visibility = Visibility::Hidden;
        if event == PageLifecycleEvent::OnHide && state.event != Some(PageLifecycleEvent::OnShow) {
            return;
        }
        if event == PageLifecycleEvent::OnUnload {
            Self::forget_given(state);
        }
        if event == PageLifecycleEvent::OnUnload && state.entry == EntryPhase::LoadOwed {
            // Cancel an entry that never got its `onLoad`. One already
            // delivered stays delivered: the PageInstance can be reused after
            // `onUnload` without a fresh bridge handshake, and only real
            // document teardown rewinds the entry through reset.
            state.entry = EntryPhase::Idle;
        }
        if state.event != Some(event) {
            events_to_fire.push((event, None));
            state.event = Some(event);
        }
    }

    fn lifecycle_cancels_bridge_work(event: PageLifecycleEvent) -> bool {
        event == PageLifecycleEvent::OnUnload
    }

    fn fire_lifecycle_events(&self, events_to_fire: Vec<(PageLifecycleEvent, Option<String>)>) {
        // A tray launch has no window to reveal. Its document can finish with no
        // lifecycle event until the first click, but dev can already use the page.
        if !lingxia_host_config::home_presented()
            && !self.is_isolated()
            && self.inner.state.lock().is_ok_and(|state| {
                state.entry == EntryPhase::Loaded && Self::is_loaded_while_hidden(&state)
            })
        {
            let app = self.owning_lxapp();
            if app.in_tray()
                && app
                    .current_page()
                    .is_ok_and(|top| top.instance_id() == self.instance_id())
            {
                lingxia_host_config::mark_home_presented();
            }
        }
        if events_to_fire.is_empty() {
            return;
        }

        let lxapp = self.owning_lxapp();
        let appid = self.appid();
        let path = self.path();

        if events_to_fire
            .iter()
            .any(|(event, _)| *event == PageLifecycleEvent::OnReady)
        {
            if let Err(error) = crate::lxapp::metadata::mark_ready(&lxapp) {
                crate::warn!("Failed to confirm app launch: {}", error).with_appid(appid.clone());
            }
            notify_home_first_ready_once(self);
        }

        for (event, query) in events_to_fire {
            // Keep the in-process native-component host in sync with
            // the page lifecycle: hidden AND unloaded pages hide their
            // overlays and pause playback (an unloaded page's webview
            // may stay cached and be revived by a later navigation, so
            // its components only pause here — they are torn down with
            // the page instance through `on_page_destroyed` when it is
            // disposed). Mirrors the platform managers' inactive/
            // active/destroyed handling.
            match event {
                PageLifecycleEvent::OnShow => {
                    crate::native_component::notify_page_visibility(self.webtag().key(), true);
                }
                PageLifecycleEvent::OnHide | PageLifecycleEvent::OnUnload => {
                    crate::native_component::notify_page_visibility(self.webtag().key(), false);
                }
                _ => {}
            }
            if event == PageLifecycleEvent::OnUnload {
                self.inner
                    .unloaded_tx
                    .send_modify(|v| *v = v.wrapping_add(1));
            }

            if let Err(e) = lxapp.executor.call_page_service_event(
                lxapp.clone(),
                path.clone(),
                Some(self.instance_id_string()),
                event,
                query,
            ) {
                error!("Failed to call {}: {}", String::from(event), e)
                    .with_appid(appid.clone())
                    .with_path(path.clone());
            }
        }
    }

    #[cfg(any(all(test, feature = "js-appservice"), feature = "testing"))]
    pub(crate) fn complete_test_document_load(&self) {
        self.notify_render_started_inner();
        self.notify_render_finished_after_scripts();
        self.notify_bridge_ready();
    }

    #[cfg(feature = "testing")]
    pub(crate) fn test_view_waits(&self) -> bool {
        let ready = self.inner.webview_ready_rx.lock();
        ready.is_ok_and(|rx| rx.borrow().is_none())
    }

    /// Says its view is up, where a test has none to make.
    #[cfg(feature = "testing")]
    pub(crate) fn complete_test_view(&self) {
        self.mark_webview_ready(WebviewSetupResult {
            result: Ok(()),
            removed_after_failure: false,
        });
    }

    pub(crate) fn notify_bridge_ready(&self) {
        let mut events_to_fire: Vec<(PageLifecycleEvent, Option<String>)> = Vec::new();
        {
            let mut state = self.inner.state.lock().unwrap();
            if state.bridge_ready {
                return;
            }

            state.bridge_ready = true;
            // A page whose document was rebuilt for a future entry has no
            // entry to serve: booting here would deliver `onLoad` (with the
            // previous entry's query) and `onReady` to nobody, and leave the
            // real entry with a second `onLoad` and no `onReady`. Pages that
            // handshake while already supposed to be shown — surfaces, an
            // app-service restart — still boot from here. Hidden Idle pages
            // are warm instances, not entries.
            if Self::handshake_should_request_on_load(&state, self.is_isolated()) {
                Self::request_on_load(&mut state);
            }
            Self::collect_ready_lifecycle_events(&mut state, &mut events_to_fire);
        }
        // The theme may have changed between serving the HTML and installing its style tag.
        #[cfg(feature = "webview")]
        self.push_role_style();
        self.fire_lifecycle_events(events_to_fire);
    }

    /// Hand this page's View its adaptive context, for `useEnv()`.
    pub(crate) fn push_surface_context(&self) {
        if let Some((context, revision)) =
            crate::lxapp::view_surface_context_snapshot(&self.appid())
        {
            self.push_surface_context_value(&context, revision);
        }
    }

    pub(crate) fn push_surface_context_value(&self, context: &str, revision: u64) {
        match serde_json::from_str(context) {
            Ok(context) => self
                .push_view_environment(PageViewEnvironment::SurfaceContext { context, revision }),
            Err(error) => {
                warn!("Invalid View surface context: {}", error).with_appid(self.appid());
            }
        }
    }

    /// A host test run holds this page's first state back, to show the slow-load recovery panel.
    pub(crate) fn holds_first_state(&self) -> bool {
        #[cfg(feature = "automation")]
        {
            crate::automation::page_events::holding_first_states()
                && self
                    .owning_lxapp()
                    .page_or_plugin_name_by_path(&self.path())
                    .is_some_and(|name| crate::automation::page_events::holds_first_state(&name))
        }
        #[cfg(not(feature = "automation"))]
        false
    }

    /// Hand the View the largest text scale this page allows: the owner's, or the page's when lower.
    pub(crate) fn push_text_scale_limit(&self) {
        let owner_max = if let Some(plugin_id) = self.plugin_id() {
            self.owning_lxapp()
                .locked_plugin(&plugin_id)
                .map(|locked| locked.manifest.max_text_scale())
                .unwrap_or_else(|| self.owning_lxapp().config().max_text_scale())
        } else {
            self.owning_lxapp().config().max_text_scale()
        };
        let page = self
            .inner
            .state
            .lock()
            .ok()
            .and_then(|state| state.max_text_scale);
        let max = page.map_or(owner_max, |page| page.min(owner_max));
        self.push_view_environment(PageViewEnvironment::TextScaleLimit { max });
    }

    /// The page's `appearance` pin, if page.json sets one.
    pub fn appearance_pin(&self) -> Option<crate::lxapp::page_chrome::ResolvedAppearance> {
        self.inner
            .state
            .lock()
            .ok()
            .and_then(|state| state.appearance)
    }

    /// Hand the View the page's pin, which overrides the measured appearance.
    pub(crate) fn push_appearance_pin(&self) {
        self.push_view_environment(PageViewEnvironment::Appearance {
            pin: self.appearance_pin(),
        });
    }

    /// A role of the theme this page renders with, in the look it has now.
    pub fn theme_role(&self, role: lingxia_theme::Role) -> lingxia_theme::Rgba {
        let app = self.owning_lxapp();
        let dark = app.appearance_of(self).is_dark();
        let looks = app.theme_looks_for_path(&self.path());
        looks.role(role, dark, crate::lxapp::theme::high_contrast())
    }

    /// Whether this page lies over others, as a sheet, drawer or dialog.
    pub(crate) fn floats(&self) -> bool {
        self.owning_lxapp().page_floats(&self.instance_id_string())
    }

    /// Tell the View whether this page floats, which picks its floor and the native one under it.
    pub(crate) fn push_floats(&self) {
        self.push_view_environment(PageViewEnvironment::Floats {
            floats: self.floats(),
        });
    }

    /// Hand the View the product's contrast preference.
    pub(crate) fn push_contrast(&self) {
        let update = crate::lxapp::host_contrast_update();
        self.push_view_environment(PageViewEnvironment::Contrast {
            more: update.preference == crate::lxapp::ContrastPreference::More,
            revision: update.revision,
        });
        #[cfg(feature = "webview")]
        self.push_role_style();
    }

    #[cfg(feature = "webview")]
    fn push_role_style(&self) {
        if let Some(webview) = self.webview() {
            let app = self.owning_lxapp();
            let dark = app.appearance_of(self).is_dark();
            let _ = webview.exec_js(&app.role_style_script(&self.path(), dark));
        }
    }

    pub(crate) fn push_theme(&self, worn: lingxia_theme::Worn, revision: u64) {
        if self.renderer() == PageRenderer::Gpu {
            let mut pending = self.inner.pending_theme.lock().unwrap();
            if self.page_view().is_none() {
                *pending = Some((worn, revision));
                return;
            }
            // A save of the same file would draw the whole page again.
            #[cfg(any(test, feature = "dev"))]
            if (self.inner.drawn_theme.lock().unwrap()).replace(worn.clone()) == Some(worn.clone())
            {
                return;
            }
        }
        self.push_view_environment(PageViewEnvironment::Theme {
            worn: Box::new(worn),
            revision,
        });
        #[cfg(feature = "webview")]
        self.push_role_style();
    }

    /// Dev sessions: the lxapp's latest type-check report, for a View that started after it.
    pub(crate) fn push_dev_problems(&self) {
        let report = dev_problems().get(&self.appid()).cloned();
        if report.is_some() {
            self.push_view_environment(PageViewEnvironment::DevProblems { report });
        }
    }

    pub(crate) fn push_view_environment(&self, update: PageViewEnvironment) {
        if let Some(view) = self.page_view()
            && let Err(error) = view.update_environment(update)
        {
            warn!("View environment update failed: {}", error)
                .with_appid(self.appid())
                .with_path(self.path());
        }
    }

    /// Hand this page's View the current display language: its HTML was
    /// built with the language of that moment, and a change published while
    /// the document loaded found no bridge to deliver to.
    pub(crate) fn push_display_language(&self) {
        let (language, revision) = crate::lxapp::view_display_language_snapshot();
        let content = self
            .owning_lxapp()
            .page_content_language(&self.path(), &language);
        self.push_view_environment(PageViewEnvironment::DisplayLanguage {
            language,
            content,
            revision,
        });
    }

    pub(crate) fn push_device_region(&self) {
        let (region, revision) = crate::device_region_snapshot();
        if revision == 0 {
            return;
        }
        self.push_view_environment(PageViewEnvironment::DeviceRegion {
            time_zone: region.time_zone,
            hour_cycle: region.hour_cycle,
            first_weekday: region.first_weekday,
            revision,
        });
    }

    /// Run a host-to-View script in this page's document, if it has one.
    pub(crate) fn push_view_script(&self, script: &str) {
        #[cfg(not(feature = "webview"))]
        let _ = script;
        #[cfg(feature = "webview")]
        if let Some(webview) = self.webview() {
            let _ = webview.exec_js(script);
        }
    }

    fn notify_render_started_inner(&self) {
        let mut events_to_fire: Vec<(PageLifecycleEvent, Option<String>)> = Vec::new();
        {
            let mut state = self.inner.state.lock().unwrap();
            state.render_status = PageRenderStatus::Started;
            Self::collect_ready_lifecycle_events(&mut state, &mut events_to_fire);
        }
        self.fire_lifecycle_events(events_to_fire);
    }

    fn notify_render_finished_after_scripts(&self) {
        let mut events_to_fire: Vec<(PageLifecycleEvent, Option<String>)> = Vec::new();
        {
            let mut state = self.inner.state.lock().unwrap();
            state.render_status = PageRenderStatus::Finished;
            Self::collect_ready_lifecycle_events(&mut state, &mut events_to_fire);
        }
        self.fire_lifecycle_events(events_to_fire);
    }

    /// Native presentation receipt; only the endpoint currently attached may complete a load.
    /// The page's first frame: false when `endpoint` is not the view this page holds, so the
    /// platform reports again from the current view's next frame.
    pub fn gpu_frame_presented(&self, endpoint: &Arc<dyn GpuPageView>) -> bool {
        let mut events = Vec::new();
        {
            let view = self.inner.view.lock().unwrap();
            if !matches!(view.as_ref(), Some(PageView::Gpu(current)) if Arc::ptr_eq(current, endpoint))
            {
                debug!("GPU frame presented by a view this page no longer holds; waiting for the current view's")
                    .with_appid(self.appid())
                    .with_path(self.path());
                return false;
            }
            let mut state = self.inner.state.lock().unwrap();
            state.render_status = PageRenderStatus::Finished;
            Self::collect_ready_lifecycle_events(&mut state, &mut events);
        }
        self.fire_lifecycle_events(events);
        self.inner
            .loaded_tx
            .send_modify(|value| *value = value.wrapping_add(1));
        self.owning_lxapp().tell_page_shown();
        true
    }

    /// Whether a GPU page's view has a frame on screen; a WebView page tells nothing of its own.
    pub(crate) fn has_drawn(&self) -> bool {
        let state = self.inner.state.lock().unwrap();
        state.renderer != PageRenderer::Gpu || state.render_status == PageRenderStatus::Finished
    }

    /// Whether its document has loaded, or a GPU page's view has drawn; `subscribe_loaded` tells.
    pub(crate) fn has_finished_render(&self) -> bool {
        self.inner.state.lock().unwrap().render_status == PageRenderStatus::Finished
    }

    pub(crate) fn dispatch_lifecycle_event(&self, event: PageLifecycleEvent) {
        // Central lifecycle state machine for a single WebView-backed PageInstance.
        // Sources of events:
        // - First-time entry: open / navigate / first switchTab requests onLoad
        // - Handshake auto-boots onLoad only when the page is already supposed
        //   to be shown (surfaces, app-service restart), never a Hidden warm-up
        // - Re-navigation with new query (navigateTo / redirectTo): native
        //   requests onLoad again
        // - Render completion: WebView delegate triggers onReady after page
        //   scripts are injected, gated on the page having been shown
        // - Visibility changes: native triggers onShow/onHide
        // Goals (Weixin semantics adapted to a single WebView instance):
        // - onLoad carries query and may occur multiple times across logical
        //   navigations (first-time + each navigateTo with new params). switchTab
        //   onto a warm tab is not a new entry.
        // - onReady fires once per rendered document, after the first Show
        // - onShow fires each time the page becomes visible (after a hide), without query

        // Serialize the departure marker with Logic-to-View patch delivery.
        // Once this guard is acquired, an old service can no longer pass its
        // final acceptance check while this document is being retired.
        let _reset_transition =
            (event == PageLifecycleEvent::OnUnload).then(|| self.reset_transition_guard());

        if Self::lifecycle_cancels_bridge_work(event) {
            self.cancel_bridge_work();
        }
        if event == PageLifecycleEvent::OnUnload {
            self.end_entry();
        }

        // An entry never inherits the instance that left: if this page was
        // popped and its deferred reset has not run yet, complete it here,
        // before the entry's own onLoad is queued against the fresh state.
        if event == PageLifecycleEvent::OnLoad {
            self.owning_lxapp().flush_page_reset(self);
        }

        // A collection of events to fire after the lock is released.
        let mut events_to_fire: Vec<(PageLifecycleEvent, Option<String>)> = Vec::new();

        // acquire lock, update state, determine events to fire
        // The lock must be released before calling the executor to avoid deadlocks,
        // in case the JS code calls back into Rust and needs to access page state.
        {
            let mut state = self.inner.state.lock().unwrap();
            Self::collect_lifecycle_events(&mut state, event, &mut events_to_fire);
        }
        if matches!(
            event,
            PageLifecycleEvent::OnHide | PageLifecycleEvent::OnUnload
        ) {
            self.pause_logic_sensors();
        }

        //  Fire the collected events outside of the lock to prevent deadlocks.
        self.fire_lifecycle_events(events_to_fire);
    }

    fn collect_lifecycle_events(
        state: &mut PageState,
        event: PageLifecycleEvent,
        events_to_fire: &mut Vec<(PageLifecycleEvent, Option<String>)>,
    ) {
        if matches!(
            event,
            PageLifecycleEvent::OnShow | PageLifecycleEvent::OnHide | PageLifecycleEvent::OnUnload
        ) {
            state.returns_with_host = false;
        }
        // OnPullDownRefresh is a simple event that fires immediately without state tracking
        if event == PageLifecycleEvent::OnPullDownRefresh {
            events_to_fire.push((event, None));
        }
        // OnHide and OnUnload are handled exclusively and do not trigger the main event cascade.
        else if event == PageLifecycleEvent::OnHide || event == PageLifecycleEvent::OnUnload {
            if event == PageLifecycleEvent::OnUnload {
                state.orientation_lock = None;
            }
            Self::collect_hidden_or_unloaded_lifecycle_event(state, event, events_to_fire);
        } else {
            // This logic handles the Load -> Show -> Ready cascade.

            // Update raw status based on the incoming event.
            if event == PageLifecycleEvent::OnShow && state.visibility != Visibility::Shown {
                state.visibility = Visibility::ShowOwed;
            }

            if event == PageLifecycleEvent::OnLoad {
                Self::request_on_load(state);
            }

            Self::collect_ready_lifecycle_events(state, events_to_fire);
        }
    }

    /// Get navbar state (read-only)
    pub fn get_navbar_state(&self) -> Option<NavigationBarState> {
        self.inner
            .state
            .lock()
            .ok()
            .map(|state| state.navbar_state.clone())
    }

    /// Get navbar state with mutable access (internal use)
    pub fn get_navbar_state_mut<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&mut NavigationBarState) -> R,
    {
        self.inner
            .state
            .lock()
            .ok()
            .map(|mut state| f(&mut state.navbar_state))
    }

    /// The bar's leading control from where this page sits in `stack` (instance ids, oldest
    /// first): Back above another page; Home at the bottom unless it is a tab or the initial
    /// route; neither off the stack or without a bar.
    pub(crate) fn stack_chrome(
        &self,
        lxapp: &LxApp,
        stack: &[String],
        navbar: &mut NavigationBarState,
    ) {
        let index = stack.iter().position(|id| *id == self.instance_id_string());
        let path = self.path();
        let root_offers_home = !lxapp
            .get_tabbar()
            .is_some_and(|tabbar| tabbar.is_tabbar_page(&path))
            && path != lxapp.config().get_initial_route();
        navbar.show_back_button = navbar.show_navbar && index.is_some_and(|index| index > 0);
        navbar.navigation_home_button = navbar.show_navbar && index == Some(0) && root_offers_home;
    }

    /// Get page orientation overrides from state
    pub fn get_orientation_override(&self) -> Option<OrientationOverride> {
        self.inner
            .state
            .lock()
            .ok()
            .map(|state| state.orientation_override)
    }

    pub fn presentation_orientation(&self) -> Option<PageOrientation> {
        let picture = self.inner.state.lock().ok()?.presentation_orientation?;
        video_turns_display(&self.owning_lxapp().platform.screen_info()).then_some(picture)
    }

    /// The lock this page's Logic placed with `page.orientation.lock`.
    pub fn orientation_lock(&self) -> Option<OrientationConfig> {
        self.inner
            .state
            .lock()
            .ok()
            .and_then(|state| state.orientation_lock)
    }

    /// Place this page's orientation lock, or remove it (`None`).
    pub fn set_orientation_lock(&self, orientation: Option<OrientationConfig>) {
        let orientation =
            orientation.map(|value| OrientationConfig::normalize(value.mode, value.rotation));
        if let Ok(mut state) = self.inner.state.lock() {
            state.orientation_lock = orientation;
        }
    }

    /// Record the shape of the full-screen picture (`None` once it ends) and have the host read the
    /// page's orientation again. True when it changed.
    pub fn set_presentation_orientation(&self, orientation: Option<PageOrientation>) -> bool {
        let Ok(mut state) = self.inner.state.lock() else {
            return false;
        };
        let changed =
            std::mem::replace(&mut state.presentation_orientation, orientation) != orientation;
        drop(state);
        if changed {
            let app = self.owning_lxapp();
            if let Err(error) = app.platform.update_orientation_ui(app.appid.clone()) {
                warn!("Full-screen orientation: {error}").with_appid(app.appid.clone());
            }
        }
        changed
    }

    /// Get WebView if available
    #[cfg(feature = "webview")]
    pub fn webview(&self) -> Option<Arc<WebView>> {
        self.page_view().and_then(|view| view.webview())
    }

    pub(crate) fn page_view(&self) -> Option<PageView> {
        self.inner.view.lock().ok().and_then(|view| view.clone())
    }

    /// Attach a native GPU endpoint to its owning page, without creating a browser document.
    pub fn attach_gpu_view(&self, view: Arc<dyn GpuPageView>) -> Result<(), lingxia_error::Error> {
        if self.renderer() != PageRenderer::Gpu {
            return Err(lingxia_error::Error::internal(
                "GPU endpoint requires a GPU page",
            ));
        }
        let mut pending = self.inner.pending_theme.lock().unwrap();
        let mut current = self.inner.view.lock().unwrap();
        if current.is_some() {
            return Err(lingxia_error::Error::internal("page already has a View"));
        }
        *current = Some(PageView::Gpu(view));
        drop(current);
        self.inner.discarded.store(false, Ordering::SeqCst);
        self.inner.gpu_module_fresh.store(true, Ordering::SeqCst);
        let update = pending.take();
        // A later disk or host snapshot says nothing about the seed this View received.
        #[cfg(any(test, feature = "dev"))]
        if let Some((worn, _)) = &update {
            *self.inner.drawn_theme.lock().unwrap() = Some(worn.clone());
        }
        drop(pending);
        if let Some((worn, revision)) = update {
            self.push_view_environment(PageViewEnvironment::Theme {
                worn: Box::new(worn),
                revision,
            });
        }
        self.push_text_scale_limit();
        // The first run already words the page: text a View keeps from it is never translated again.
        self.push_display_language();
        // A new View starts unpinned and floats over nothing.
        if self.appearance_pin().is_some() {
            self.push_appearance_pin();
        }
        if self.floats() {
            self.push_floats();
        }
        self.push_contrast();
        self.push_device_region();
        // Navigation may have queued Load/Show while the asynchronous factory ran.
        // As with the first WebView attachment, those entry requests must survive.
        Ok(())
    }

    /// Return a non-blocking readiness snapshot suitable for devtools.
    pub fn automation_state(&self) -> PageAutomationState {
        let webview_attached = self.has_webview();
        let webview_result = self
            .inner
            .webview_ready_rx
            .lock()
            .ok()
            .and_then(|rx| rx.borrow().clone())
            .map(|setup| setup.result);
        let (webview_ready, webview_error) = match webview_result {
            Some(Ok(())) => (true, None),
            Some(Err(error)) => (false, Some(error)),
            None => (false, None),
        };
        let state = self.inner.state.lock().ok();
        let bridge_ready = state.as_ref().is_some_and(|state| state.bridge_ready);
        let render_state = match state.as_ref().map(|state| state.render_status) {
            Some(PageRenderStatus::Started) => "loading",
            Some(PageRenderStatus::Finished) => "finished",
            _ => "unstarted",
        };
        let lifecycle = state
            .as_ref()
            .and_then(|state| state.event.map(|event| event.as_str()))
            .unwrap_or("unknown");
        let ready = state.as_ref().is_some_and(|state| state.ready_dispatched);
        let query = state
            .as_ref()
            .map(|state| state.query.clone())
            .unwrap_or_else(|| serde_json::json!({}));
        PageAutomationState {
            webview_attached,
            webview_ready,
            webview_error,
            bridge_ready,
            render_state,
            lifecycle,
            ready,
            query,
        }
    }

    fn mark_webview_ready(&self, result: WebviewSetupResult) {
        let ok = result.result.is_ok();
        // Ignore errors; receiver will handle missing updates.
        let _ = self.inner.webview_ready_tx.send(Some(result));
        if ok {
            crate::lxapp::page_discard::enforce_page_webview_budget();
        }
    }

    /// A stack writer can see the removal before cleanup wakes the readiness waiters.
    pub(crate) fn record_setup_failure(&self, error: &str) {
        self.inner.webview_ready_tx.send_if_modified(|slot| {
            *slot = Some(WebviewSetupResult {
                result: Err(error.to_owned()),
                removed_after_failure: true,
            });
            false
        });
    }

    pub(crate) fn setup_failure(&self) -> Option<String> {
        let ready = self.inner.webview_ready_tx.borrow();
        let setup = ready.as_ref().filter(|setup| setup.removed_after_failure)?;
        setup.result.as_ref().err().cloned()
    }

    #[cfg(feature = "js-appservice")]
    pub(crate) fn failed_to_set_up(&self) -> bool {
        self.setup_failure().is_some()
    }

    /// Whether the WebView is attached and its document loaded.
    pub(crate) fn webview_ready_now(&self) -> bool {
        self.inner.webview_ready_rx.lock().is_ok_and(|rx| {
            rx.borrow()
                .as_ref()
                .is_some_and(|setup| setup.result.is_ok())
        }) && self.has_live_view()
    }

    /// Call `done` once the WebView is ready, failed, or the page is gone.
    ///
    /// Holds no strong reference to the page while waiting: a page that is
    /// disposed while waiting resolves as [`PageWebViewAwait::Gone`]. Removal
    /// caused by failed setup preserves [`PageWebViewAwait::Failed`].
    pub fn on_webview_ready(&self, done: impl FnOnce(PageWebViewAwait) + Send + 'static) {
        if self.is_discarded() {
            self.ensure_live_webview();
        }
        let Some(mut rx) = self.inner.webview_ready_rx.lock().ok().map(|rx| rx.clone()) else {
            done(PageWebViewAwait::Gone);
            return;
        };
        let page = Arc::downgrade(&self.inner);
        std::mem::drop(crate::executor::spawn(async move {
            let state = loop {
                let state = rx.borrow().clone();
                if state.is_some() {
                    break Some(state);
                }
                if rx.changed().await.is_err() {
                    break None;
                }
            };
            // Creation tasks and delegates may retain disposed pages. Registry
            // membership controls readiness unless setup itself removed the page.
            let outcome = match (
                page.upgrade().map(PageInstance::from_inner),
                state.flatten(),
            ) {
                (
                    _,
                    Some(WebviewSetupResult {
                        result: Err(error),
                        removed_after_failure: true,
                    }),
                ) => PageWebViewAwait::Failed(error),
                (Some(page), Some(result))
                    if page
                        .owning_lxapp()
                        .get_page_by_instance_id(&page.instance_id())
                        .is_some() =>
                {
                    match result.result {
                        Ok(()) => PageWebViewAwait::Ready(page),
                        Err(error) => PageWebViewAwait::Failed(error),
                    }
                }
                _ => PageWebViewAwait::Gone,
            };
            done(outcome);
        }));
    }

    pub(crate) fn finish_isolated_service(&self, result: Result<(), String>) {
        self.inner.isolated_setup.send_if_modified(|slot| {
            if matches!(slot, Some(Err(_))) {
                return false;
            }
            *slot = Some(result);
            true
        });
    }

    pub(crate) async fn wait_page_svc_ready(&self) -> Result<(), String> {
        let app = self.owning_lxapp();
        let Some(creator) = self.inner.isolated else {
            return app.create_page_service(self).await;
        };
        let mut signal = self.inner.isolated_setup.subscribe();
        let setup = async {
            if !app.logic_enabled() {
                return Ok(());
            }
            // Logic creates its service inline. Queueing behind its own open can deadlock.
            tokio::select! {
                biased;
                result = signal.wait_for(Option::is_some) => result
                    .ok().and_then(|value| value.clone())
                    .unwrap_or_else(|| Err("page service wait closed".into())),
                result = app.create_page_service(self), if creator == lxapp::PageServiceCreator::Runtime => result,
            }
        };
        let wait = app.session.while_alive(setup);
        tokio::pin!(wait);
        let result = match tokio::time::timeout(PAGE_SVC_SLOW, &mut wait).await {
            Ok(result) => result,
            Err(_) => {
                crate::warn!(
                    "Still waiting for isolated page service after {}s",
                    PAGE_SVC_SLOW.as_secs()
                )
                .with_appid(self.appid())
                .with_path(self.path());
                tokio::time::timeout(PAGE_SVC_READY_TIMEOUT - PAGE_SVC_SLOW, wait)
                    .await
                    .map_err(|_| {
                        format!(
                            "page service creation timed out after {}s",
                            PAGE_SVC_READY_TIMEOUT.as_secs()
                        )
                    })?
            }
        };
        result.ok_or("lxapp session closed during page service creation")??;
        if !self.is_registered_for_view_setup()
            || self
                .inner
                .isolated_setup
                .borrow()
                .as_ref()
                .is_some_and(Result::is_err)
        {
            return Err("isolated page closed during setup".into());
        }
        Ok(())
    }

    /// Notify that the page's WebView started loading (mirrors WebViewDelegate::on_page_started).
    /// Used by external delegates to forward events to a shared page.
    pub fn notify_page_started(&self) {
        // A document the WebView loaded itself (reload, in-place navigation)
        // has no back-request listener yet; a stale guard would trap the user.
        self.set_leave_guard(LeaveGuard::default());
        #[cfg(feature = "webview")]
        if !self.inner.document_start_scripts.is_empty()
            && let Some(webview) = self.webview()
        {
            for js in &self.inner.document_start_scripts {
                if let Err(error) = webview.exec_js(js) {
                    crate::error!("document-start script injection failed: {}", error)
                        .with_appid(self.inner.appid.clone())
                        .with_path(self.inner.path.clone());
                }
            }
            // The page-chrome bootstrap was captured when the app first loaded
            // and carries that moment's scheme; stamp the live one onto this
            // new document so a later Appearance change is not undone.
            self.owning_lxapp().republish_page_scheme(self);
        }
        self.notify_render_started_inner();
    }

    pub async fn wait_webview_ready(&self) -> Result<(), String> {
        if self.is_discarded() {
            self.ensure_live_webview();
        }
        let rx = {
            // Clone receiver so concurrent waiters don't block each other.
            self.inner
                .webview_ready_rx
                .lock()
                .map(|r| r.clone())
                .map_err(|_| "webview ready receiver poisoned".to_string())?
        };

        // Fast-path: already has a value.
        if let Some(res) = rx.borrow().clone() {
            return res.result;
        }

        let mut rx = rx;
        while rx.changed().await.is_ok() {
            if let Some(res) = rx.borrow().clone() {
                return res.result;
            }
        }

        Err("webview ready channel closed before result".to_string())
    }

    pub(crate) async fn handle_loaded_async(&self) {
        #[cfg(feature = "webview")]
        if !self.inner.page_scripts.is_empty()
            && let Some(webview) = self.webview()
        {
            for js in &self.inner.page_scripts {
                if let Err(e) = webview.exec_js(js) {
                    crate::error!("page script injection failed: {}", e)
                        .with_appid(self.inner.appid.clone())
                        .with_path(self.inner.path.clone());
                }
            }
        }

        // A document without Logic has no bridge handshake to refresh its style tag.
        #[cfg(feature = "webview")]
        self.push_role_style();

        if self.is_isolated() {
            let lxapp = self.owning_lxapp();
            let revision = lxapp.next_page_chrome_revision();
            if let Err(err) = lxapp.publish_realized_page_chrome(self, revision).await {
                crate::warn!("Failed to publish isolated page chrome: {}", err)
                    .with_appid(self.inner.appid.clone())
                    .with_path(self.inner.path.clone());
            }
        }

        self.notify_render_finished_after_scripts();
        self.inner.loaded_tx.send_modify(|v| *v = v.wrapping_add(1));
    }

    /// Unified page-loaded handler. Call from any delegate (lxapp or external)
    /// when the WebView finishes a navigation.
    ///
    /// Script injection is awaited before `OnReady` and loaded notifications.
    pub fn handle_loaded(&self) {
        let page = self.clone();
        std::mem::drop(crate::executor::spawn(async move {
            page.handle_loaded_async().await;
        }));
    }

    /// Resolves when the current entry of this page ends (`onUnload`), or the
    /// instance is dropped. What a page opened (a dialog, a sheet) ends with it.
    pub fn unloaded(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut unloaded = self.inner.unloaded_tx.subscribe();
        async move {
            let _ = unloaded.changed().await;
        }
    }

    /// Subscribe to page-loaded events.
    ///
    /// The receiver is notified each time `handle_loaded` completes
    /// (scripts are already injected at that point).
    pub fn subscribe_loaded(&self) -> watch::Receiver<u64> {
        self.inner.loaded_tx.subscribe()
    }

    /// Detach and drop the WebView held by this page.
    /// This breaks PageInstance -> WebView strong reference and triggers platform Drop when
    /// combined with registry removal.
    pub fn detach_webview(&self) {
        if self.is_isolated() && !self.inner.initial_setup_succeeded.load(Ordering::SeqCst) {
            self.finish_isolated_service(Err("isolated page closed during setup".into()));
        }
        self.cancel_bridge_work();
        self.end_entry();
        let detached = self.inner.view.lock().ok().and_then(|mut view| view.take());
        if let Some(view) = detached {
            view.dispose();
        }
        if let Ok(mut state) = self.inner.state.lock() {
            Self::reset_webview_lifecycle_state(&mut state);
        }
    }

    /// Get the WebView controller for this page (returns None if not ready)
    #[cfg(feature = "webview")]
    pub(crate) fn webview_controller(&self) -> Option<Arc<dyn WebViewController>> {
        if let Some(webview) = self.webview() {
            Some(webview as Arc<dyn WebViewController>)
        } else {
            None
        }
    }

    /// Reload the retained View for its current page service.
    ///
    /// Does not wait on the permission snapshot: an empty WebView is torn down
    /// before the grant arrives. Fetches stay denied until it is ready.
    pub(crate) fn reload_view(&self) -> Result<(), lingxia_error::Error> {
        #[cfg(all(test, feature = "js-appservice"))]
        if let Some(host) = startup_test_host::for_page(self) {
            return host.load_html();
        }
        // A real document is coming: its navigation events drive the render
        // pipeline again.
        if let Ok(mut state) = self.inner.state.lock() {
            state.parked = false;
            // A normal rebuild may have repaired the document before the
            // deferred foreground recovery gets to it.
            #[cfg(target_vendor = "apple")]
            {
                state.renderer_recovery_pending = false;
            }
        }
        if let Some(PageView::Gpu(view)) = self.page_view() {
            self.notify_render_started_inner();
            // Creation already evaluated the module; a cold open only has to connect it.
            let reloaded = !self.inner.gpu_module_fresh.swap(false, Ordering::SeqCst);
            if reloaded {
                view.reload()?;
            }
            return self.connect_gpu_bridge(&view, reloaded);
        }
        #[cfg(feature = "webview")]
        let result = self.reload_web_document();
        #[cfg(not(feature = "webview"))]
        let result = Err(crate::webview_unsupported(&format!("page {}", self.path())));
        result
    }

    #[cfg(feature = "webview")]
    fn reload_web_document(&self) -> Result<(), lingxia_error::Error> {
        let lxapp = self.owning_lxapp();
        let path = self.path();
        let config_load_error = self
            .inner
            .state
            .lock()
            .ok()
            .and_then(|state| state.config_load_error.clone());
        // The detail is a developer's; it was logged when the config failed to load.
        let html_string = if config_load_error.is_some() {
            use lingxia_platform::i18n::text;
            lingxia_webview::render_load_error_page(lingxia_webview::LoadErrorPage {
                title: &text("lxapp.page_config_error_title", "This page can't open"),
                message: &text(
                    "lxapp.page_config_error_message",
                    "Its settings in this app have a problem. Try again, or update the app.",
                ),
                retry_label: &text("webview.retry", "Retry"),
                retry_url: &self.base_url(),
            })
        } else {
            String::from_utf8_lossy(
                &lxapp.generate_page_html(&path, self.bridge_nonce().as_deref()),
            )
            .into_owned()
        };
        let base_url = self.base_url();

        if let Some(controller) = self.webview_controller() {
            controller
                .load_data(LoadDataRequest::new(&html_string, &base_url))
                .map_err(lingxia_error::Error::from)
        } else {
            Err(lingxia_error::Error::internal("WebView not ready"))
        }
    }

    /// Returns the appid of this page
    pub fn path(&self) -> String {
        self.inner.path.clone()
    }

    #[cfg(feature = "testing")]
    pub(crate) fn new_gpu_for_test(lxapp: &LxApp) -> Self {
        let page = Self::new_headless(lxapp.appid.clone(), "pages/test/index.js".into(), lxapp);
        page.inner.state.lock().unwrap().renderer = PageRenderer::Gpu;
        page
    }

    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn leave_for_test(&self) {
        self.end_entry();
    }

    /// The validated backend selected when this page instance was allocated.
    pub fn renderer(&self) -> PageRenderer {
        self.inner.state.lock().unwrap().renderer
    }

    /// Load the catalog's bundled ESM entry using the app's managed resource source.
    pub fn gpu_module_source(&self) -> Result<String, lingxia_error::Error> {
        if self.renderer() != PageRenderer::Gpu {
            return Err(lingxia_error::Error::internal(
                "page does not use the GPU renderer",
            ));
        }
        self.owning_lxapp().read_gpu_module(&self.inner.path)
    }

    /// The `lxPluginId` owning this page when it is an internal `lxplugin/<id>/...` page.
    pub fn plugin_id(&self) -> Option<String> {
        plugin::parse_plugin_page_path(&self.inner.path).map(|(id, _)| id)
    }

    /// Waits for the fonts of [`Self::gpu_theme`], so the first frame is drawn in them.
    pub async fn gpu_fonts_ready(&self) {
        let plugin = self.plugin_id();
        self.owning_lxapp().fonts_ready(plugin.as_deref()).await;
    }

    /// Read the worker seed once, before attaching its View.
    pub fn gpu_theme(&self) -> Option<lingxia_theme::Worn> {
        let worn = self.worn();
        #[cfg(any(test, feature = "dev"))]
        {
            *self.inner.drawn_theme.lock().unwrap() =
                Some(worn.clone().unwrap_or_else(default_theme));
        }
        worn
    }

    fn worn(&self) -> Option<lingxia_theme::Worn> {
        match self.plugin_id() {
            Some(plugin_id) => self.owning_lxapp().worn_by_plugin(&plugin_id),
            None => self.owning_lxapp().worn(),
        }
    }

    pub(crate) fn theme_or_default(&self) -> lingxia_theme::Worn {
        self.worn().unwrap_or_else(default_theme)
    }

    /// Returns a reader for this page's shared View chunks (`_view/<id>.js`, `_view/<id>/<lang>.js`).
    pub fn gpu_chunk_reader(&self) -> GpuChunkReader {
        let app = self.owning_lxapp();
        match self.plugin_id() {
            Some(plugin_id) => {
                std::sync::Arc::new(move |path| app.read_plugin_gpu_chunk(&plugin_id, path))
            }
            None => std::sync::Arc::new(move |path| app.read_gpu_chunk(path)),
        }
    }

    /// Resolve package or managed image bytes on the host's resource worker.
    pub fn gpu_image_bytes(&self, source: &str) -> Result<Vec<u8>, lingxia_error::Error> {
        if self.renderer() != PageRenderer::Gpu {
            return Err(lingxia_error::Error::internal(
                "page does not use the GPU renderer",
            ));
        }
        if source.len() >= 5 && source[..5].eq_ignore_ascii_case("data:") {
            return data_image_bytes(source);
        }
        match self.plugin_id() {
            Some(plugin_id) => self
                .owning_lxapp()
                .read_plugin_gpu_image(&plugin_id, source),
            None => self.owning_lxapp().read_gpu_image(source),
        }
    }

    /// What a GPU page's `fetch` reads: a package file, managed `lx://` URI, or granted http(s)
    /// URL, under the fetch cap; `head` asks a URL for its headers alone. In a dev build a test
    /// route, scenario or mock may answer an http(s) request after the grant, before the store.
    pub async fn load_gpu_fetch(&self, source: &str, head: bool) -> crate::host::ViewFetchResult {
        use crate::host::{
            ViewFetchObservation, ViewFetchOrigin, ViewFetchResponse, ViewFetchStep,
        };
        const MAX_INSPECTOR_BODY: usize = 256 * 1024;
        const MAX_INSPECTOR_IMAGE_BODY: usize = 2 * 1024 * 1024;
        let observer = crate::host::view_fetch_observer()
            .filter(|_| !lxapp::is_registered_owner(&self.appid()));
        let started = observer.map(|_| {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            (crate::host::next_view_fetch_id(), Instant::now(), now_ms)
        });
        let method = if head { "HEAD" } else { "GET" };
        let report_in_flight = |origin: ViewFetchOrigin| {
            let (obs, (id, at, started_ms)) = observer.zip(started)?;
            Some(crate::host::PendingViewFetch::start(
                obs,
                ViewFetchObservation {
                    id,
                    in_flight: true,
                    appid: self.appid(),
                    page_path: self.path(),
                    method: method.to_string(),
                    url: source.to_string(),
                    origin,
                    answer: None,
                    started_ms,
                    ttfb_ms: None,
                    duration_ms: 0.0,
                    status: None,
                    content_type: None,
                    request_headers: Vec::new(),
                    response_headers: Vec::new(),
                    response_bytes: 0,
                    response_body: Vec::new(),
                    response_body_truncated: false,
                    error: None,
                    cancelled: false,
                },
                at,
            ))
        };
        // `failed_status` is the HTTP status behind an `Err`, which itself carries none.
        let report = |origin: ViewFetchOrigin,
                      answer: Option<crate::host::ViewFetchAnswer>,
                      result: &crate::host::ViewFetchResult,
                      failed_status: Option<u16>| {
            if let (Some(obs), Some((id, at, started_ms))) = (observer, started) {
                let duration_ms = (at.elapsed().as_secs_f64() * 10_000.0).round() / 10.0;
                let (
                    ttfb_ms,
                    status,
                    content_type,
                    request_headers,
                    response_headers,
                    response_bytes,
                    response_body,
                    truncated,
                    error,
                ) = match result {
                    Ok(res) => {
                        let len = res.body.len();
                        let is_img = res.content_type.as_deref().is_some_and(|ct| {
                            ct.trim_start().to_ascii_lowercase().starts_with("image/")
                        }) || looks_like_image_bytes(&res.body);
                        let limit = if is_img {
                            MAX_INSPECTOR_IMAGE_BODY
                        } else {
                            MAX_INSPECTOR_BODY
                        };
                        let cap = len.min(limit);
                        let ttfb = res.ttfb.map(|d| {
                            ((d.as_secs_f64() * 10_000.0).round() / 10.0).min(duration_ms)
                        });
                        (
                            ttfb,
                            Some(res.status),
                            res.content_type.clone(),
                            res.request_headers.clone(),
                            res.headers.clone(),
                            len as u64,
                            res.body[..cap].to_vec(),
                            len > cap,
                            None,
                        )
                    }
                    Err(err) => (
                        None,
                        failed_status,
                        None,
                        Vec::new(),
                        Vec::new(),
                        0,
                        Vec::new(),
                        false,
                        Some(err.to_string()),
                    ),
                };
                obs(ViewFetchObservation {
                    id,
                    in_flight: false,
                    appid: self.appid(),
                    page_path: self.path(),
                    method: method.to_string(),
                    url: source.to_string(),
                    origin,
                    answer,
                    started_ms,
                    ttfb_ms,
                    duration_ms,
                    status,
                    content_type,
                    request_headers,
                    response_headers,
                    response_bytes,
                    response_body,
                    response_body_truncated: truncated,
                    error,
                    cancelled: false,
                });
            }
        };

        let kind = crate::lxapp::GpuFile::Fetch;
        if !(source.starts_with("https://") || source.starts_with("http://")) {
            let result = self
                .gpu_file_bytes(source, kind)
                .map(|body| ViewFetchResponse {
                    status: 200,
                    content_type: None,
                    request_headers: Vec::new(),
                    headers: Vec::new(),
                    body: if head { Vec::new() } else { body },
                    ttfb: None,
                });
            report(ViewFetchOrigin::Local, None, &result, None);
            return result;
        }
        let mut request = match self.gpu_remote_request(source, kind) {
            Ok(req) => req,
            Err(err) => {
                let result = Err(err);
                report(ViewFetchOrigin::Network, None, &result, None);
                return result;
            }
        };
        request.network_owner = Some(format!(
            "{}{}",
            lingxia_transfer::VIEW_FETCH_NETWORK_OWNER_PREFIX,
            self.appid()
        ));
        let mut pending = report_in_flight(ViewFetchOrigin::Network);
        let app = self.owning_lxapp();
        let then = match crate::host::view_fetch_hook()
            .and_then(|hook| hook.intercept(&app, method, source))
        {
            Some(step) => match step.await {
                ViewFetchStep::Answer(answer, attribution) => {
                    if let Some(pending) = &mut pending {
                        pending.settle();
                    }
                    report(ViewFetchOrigin::Mock, attribution, &answer, None);
                    return answer;
                }
                ViewFetchStep::Network(then) => Some(then),
            },
            None => None,
        };
        let mut failed_status = None;
        let real = if head {
            lingxia_transfer::store::head(&request)
                .await
                .map(|meta| ViewFetchResponse {
                    status: meta.status,
                    content_type: meta.content_type,
                    request_headers: meta.request_headers,
                    headers: meta.response_headers,
                    body: Vec::new(),
                    ttfb: meta.ttfb,
                })
                .map_err(|error| {
                    failed_status = http_status(&error);
                    store_error(error)
                })
        } else {
            self.gpu_remote_fetch(request, kind, &mut failed_status)
                .await
                .map(|(body, meta)| ViewFetchResponse {
                    status: meta.status,
                    content_type: meta.content_type,
                    request_headers: meta.request_headers,
                    headers: meta.response_headers,
                    body,
                    ttfb: meta.ttfb,
                })
        };
        let final_result = match then {
            Some(then) => then(real),
            None => real,
        };
        if let Some(pending) = &mut pending {
            pending.settle();
        }
        report(ViewFetchOrigin::Network, None, &final_result, failed_status);
        final_result
    }

    fn gpu_file_bytes(
        &self,
        source: &str,
        kind: crate::lxapp::GpuFile,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        if self.renderer() != PageRenderer::Gpu {
            return Err(lingxia_error::Error::internal(
                "page does not use the GPU renderer",
            ));
        }
        match self.plugin_id() {
            Some(plugin_id) => self
                .owning_lxapp()
                .read_plugin_gpu_file(&plugin_id, source, kind),
            None => self.owning_lxapp().read_gpu_file(source, kind),
        }
    }

    /// Resolve image resources off the UI thread; remote ones go through the host HTTP store.
    pub async fn load_gpu_image_bytes(
        &self,
        source: &str,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        if !source.starts_with("https://") && !source.starts_with("http://") {
            return self.gpu_image_bytes(source);
        }
        self.load_gpu_remote_bytes(source, crate::lxapp::GpuFile::Image)
            .await
    }

    /// A granted http(s) URL's body through the host HTTP store, under `kind`'s cap.
    async fn load_gpu_remote_bytes(
        &self,
        source: &str,
        kind: crate::lxapp::GpuFile,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        let request = self.gpu_remote_request(source, kind)?;
        self.gpu_remote_fetch(request, kind, &mut None)
            .await
            .map(|(body, _)| body)
    }

    /// The store request for a granted http(s) URL; refused here, before any cache hit, when
    /// the owning app's policy refuses it now.
    fn gpu_remote_request(
        &self,
        source: &str,
        kind: crate::lxapp::GpuFile,
    ) -> Result<lingxia_transfer::store::FetchRequest, lingxia_error::Error> {
        if self.renderer() != PageRenderer::Gpu
            || source.len() > view_limits::SOURCE_BYTES
            || source.contains('\0')
        {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "invalid GPU {} source",
                kind.name()
            )));
        }
        let app = self.owning_lxapp();
        // Scheme, grant and session, judged now: a cache hit answers to the policy as it is.
        crate::network_access::check_url_policy(&app, source).map_err(|error| {
            use lingxia_error::code;
            let code = match error {
                crate::network_access::UrlCheckError::Denied(_) => code::PERMISSION_DENIED,
                _ => code::INVALID_ARG,
            };
            lingxia_error::Error::new(
                code,
                format!("{} URL is not allowed: {}", kind.name(), error.message()),
            )
        })?;
        // A plugin's pages keep their bytes apart from the host lxapp's, as its files are.
        let partition = match self.plugin_id() {
            Some(plugin_id) => format!("{}/plugin:{plugin_id}", app.appid),
            None => app.appid.clone(),
        };
        let mut request = lingxia_transfer::store::FetchRequest::new(source, partition);
        request.max_bytes = kind.limit();
        request.timeout = std::time::Duration::from_secs(30);
        // The app's guard refuses plain http outside a dev session, as for every request.
        request.allow_http = true;
        // A picture scrolled back to offline still shows what it showed; a `fetch` answers
        // what the origin says now, or fails, as the Web's does.
        request.stale_on_error = !matches!(kind, crate::lxapp::GpuFile::Fetch);
        request.guard = Some(crate::network_access::guard(app.clone()));
        Ok(request)
    }

    /// The body and its HTTP metadata, through the store. `failed_status` gets the status of an
    /// answer the store refused.
    async fn gpu_remote_fetch(
        &self,
        request: lingxia_transfer::store::FetchRequest,
        kind: crate::lxapp::GpuFile,
        failed_status: &mut Option<u16>,
    ) -> Result<(Vec<u8>, lingxia_transfer::store::FetchMeta), lingxia_error::Error> {
        let store = lingxia_transfer::store::shared()
            .ok_or_else(|| lingxia_error::Error::internal("HTTP store unavailable"))?;
        let mut body = Vec::new();
        let meta = store
            .fetch_into(request, &mut body)
            .await
            .map_err(|error| {
                *failed_status = http_status(&error);
                store_error(error)
            })?;
        if self.owning_lxapp().session.is_cancelled() {
            return Err(lingxia_error::Error::internal(format!(
                "{} owner has closed",
                kind.name()
            )));
        }
        Ok((body, meta))
    }

    /// The URL the platform player opens for `<video src>`: a granted http(s) URL as is, a
    /// package path or managed lx:// URI as a file URL.
    /// Writes a picture a GPU page made (`canvas.toImage`) as a temporary file of the owning
    /// lxapp, under its temp quota; answers the file's `lx://` uri.
    pub fn write_gpu_picture(
        &self,
        bytes: &[u8],
        extension: &str,
    ) -> Result<String, lingxia_error::Error> {
        let app = self.owning_lxapp();
        if app.temp_dir.as_os_str().is_empty() {
            return Err(lingxia_error::Error::internal(
                "VIEW_CANVAS: no temp storage",
            ));
        }
        let dir = app.temp_dir.join("canvas");
        std::fs::create_dir_all(&dir).map_err(|e| lingxia_error::Error::internal(e.to_string()))?;
        let mut name = [0u8; 8];
        SystemRandom::new()
            .fill(&mut name)
            .map_err(|_| lingxia_error::Error::internal("VIEW_CANVAS: no randomness"))?;
        let path = dir.join(format!("lx_{:016x}.{extension}", u64::from_ne_bytes(name)));
        lingxia_service::storage::ensure_temp_quota(&app.temp_dir, &path, bytes.len() as u64)
            .map_err(|err| err.to_error())?;
        std::fs::write(&path, bytes).map_err(|e| {
            let _ = std::fs::remove_file(&path);
            if lingxia_service::storage::is_storage_full(&e) {
                lingxia_service::storage::StorageShort::unknown().into()
            } else {
                lingxia_error::Error::internal(e.to_string())
            }
        })?;
        app.to_uri(&path)
            .map(|uri| uri.to_string())
            .ok_or_else(|| lingxia_error::Error::internal("VIEW_CANVAS: the picture has no uri"))
    }

    /// Copies a file the user pasted or dropped on a GPU page into the owning lxapp's temp
    /// storage, under its temp quota; answers the copy's `lx://temp` uri and its size. `name`
    /// gives the copy its extension. A partial copy is never left behind.
    pub fn import_gpu_file(
        &self,
        source: GpuFileSource<'_>,
        name: &str,
    ) -> Result<(String, u64), lingxia_error::Error> {
        use lingxia_error::Error;
        use lingxia_service::storage::TempCopyError;
        let app = self.owning_lxapp();
        if self.renderer() != PageRenderer::Gpu || app.temp_dir.as_os_str().is_empty() {
            return Err(Error::internal("VIEW_INPUT: no temp storage"));
        }
        let dir = app.temp_dir.join("transfer");
        std::fs::create_dir_all(&dir).map_err(|e| Error::io(e.to_string()))?;
        let mut random = [0u8; 8];
        SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| Error::internal("VIEW_INPUT: no randomness"))?;
        let mut file = format!("lx_{:016x}", u64::from_ne_bytes(random));
        if let Some(extension) = std::path::Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| {
                extension.len() <= 16 && extension.bytes().all(|b| b.is_ascii_alphanumeric())
            })
        {
            file.push('.');
            file.push_str(&extension.to_ascii_lowercase());
        }
        let path = dir.join(&file);
        let size = lingxia_service::storage::copy_into_temp(&app.temp_dir, &path, source).map_err(
            |error| match error {
                TempCopyError::Quota(err) => err.to_error(),
                TempCopyError::NotAFile => Error::invalid_arg("VIEW_INPUT: not a file"),
                TempCopyError::Io(error) if lingxia_service::storage::is_storage_full(&error) => {
                    lingxia_service::storage::StorageShort::unknown().into()
                }
                TempCopyError::Io(error) => Error::io(error.to_string()),
            },
        )?;
        let uri = app
            .to_uri(&path)
            .ok_or_else(|| Error::internal("VIEW_INPUT: the copy has no uri"))?;
        Ok((uri.to_string(), size))
    }

    pub fn gpu_video_url(&self, source: &str) -> Result<String, lingxia_error::Error> {
        if self.renderer() != PageRenderer::Gpu
            || source.is_empty()
            || source.len() > view_limits::SOURCE_BYTES
            || source.contains('\0')
        {
            return Err(lingxia_error::Error::invalid_arg(
                "VIDEO_SOURCE: invalid src",
            ));
        }
        let app = self.owning_lxapp();
        if source.starts_with(lingxia_media::playback::STREAM_SCHEME) {
            lingxia_media::playback::resolve_page_stream(
                &self.appid(),
                &self.instance_id_string(),
                source,
            )
            .map_err(|err| lingxia_error::Error::invalid_arg(err.formatted()))?;
            return Ok(source.to_owned());
        }
        if source.starts_with("https://") || source.starts_with("http://") {
            let uri: rong_rt::http::Uri = source
                .parse()
                .map_err(|_| lingxia_error::Error::invalid_arg("VIDEO_SOURCE: invalid URL"))?;
            let host = uri.host().unwrap_or_default();
            if !app.is_domain_allowed(host) {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "VIDEO_NOT_GRANTED: {host} is not in the app's network grant"
                )));
            }
            return Ok(source.to_owned());
        }
        if !source.starts_with("lx://") && (source.starts_with('/') || source.contains(':')) {
            return Err(lingxia_error::Error::invalid_arg(
                "VIDEO_SOURCE: src is a package path, an lx:// URI or an http(s) URL",
            ));
        }
        // AVFoundation refuses file:// HLS, so packaged streams fail on every platform alike.
        let bare = source.split(['?', '#']).next().unwrap_or_default();
        if bare.ends_with(".m3u8") || bare.ends_with(".mpd") {
            return Err(lingxia_error::Error::invalid_arg(
                "VIDEO_UNSUPPORTED: adaptive streams play from http(s) URLs; for packaged files give <video sources> labelled mp4s",
            ));
        }
        let path = match self.plugin_id() {
            Some(plugin_id) => app.resolve_plugin_accessible_path(&plugin_id, source)?,
            None => app.resolve_accessible_path(source)?,
        };
        if !path.is_file() {
            return Err(lingxia_error::Error::not_found(format!(
                "VIDEO_NOT_FOUND: {source}"
            )));
        }
        Ok(file_url(&path))
    }

    pub fn app_session_id(&self) -> u64 {
        self.owning_lxapp().session_id()
    }

    pub fn logic_enabled(&self) -> bool {
        let app = self.owning_lxapp();
        if let Some(plugin_id) = self.plugin_id() {
            return app.logic_enabled()
                && app
                    .locked_plugin(&plugin_id)
                    .is_some_and(|locked| locked.manifest.logic_entry().is_some());
        }
        app.logic_enabled()
    }

    /// Returns the appid of this page
    pub fn appid(&self) -> String {
        self.inner.appid.clone()
    }

    /// Returns the base URL used when loading this page's HTML.
    pub fn base_url(&self) -> String {
        if let Some((plugin_id, page_path)) = plugin::parse_plugin_page_path(&self.path()) {
            if page_path.is_empty() {
                return format!("lx://lxplugin/{}", plugin_id);
            }
            return format!("lx://lxplugin/{}/{}", plugin_id, page_path);
        }
        format!("lx://lxapp/{}/{}", self.appid(), self.path())
    }

    pub(crate) fn mark_shown(&self) {
        if let Ok(mut shown) = self.inner.last_shown.lock() {
            *shown = Some(Instant::now());
        }
    }

    pub(crate) fn last_shown(&self) -> Option<Instant> {
        self.inner.last_shown.lock().ok().and_then(|shown| *shown)
    }

    /// Whether the container shows this page now.
    pub(crate) fn is_visible(&self) -> bool {
        self.inner
            .state
            .lock()
            .is_ok_and(|state| state.visibility != Visibility::Hidden)
    }

    /// Update the last active time to now
    pub(crate) fn mark_active(&self) {
        if let Ok(mut time) = self.inner.last_active_time.lock() {
            *time = Instant::now();
        }
    }

    /// Get the last active time for LRU eviction
    pub(crate) fn get_last_active_time(&self) -> Option<Instant> {
        self.inner.last_active_time.lock().ok().map(|time| *time)
    }

    /// Check if pull-to-refresh is enabled for this page
    pub fn is_pull_down_refresh_enabled(&self) -> bool {
        self.inner
            .state
            .lock()
            .ok()
            .map(|state| state.enable_pull_down_refresh)
            .unwrap_or(false)
    }

    /// Whether a user back asks the View (see [`Self::request_leave`])
    /// instead of popping. Programmatic `navigateBack` is not guarded.
    pub fn is_leave_guarded(&self) -> bool {
        self.inner
            .state
            .lock()
            .ok()
            .map(|state| state.leave_guard.held)
            .unwrap_or(false)
    }

    /// Whether a back handler of the View takes Back, which a leave guard
    /// alone does not on the home app's first page.
    pub(crate) fn holds_back(&self) -> bool {
        self.inner
            .state
            .lock()
            .ok()
            .map(|state| state.leave_guard.back)
            .unwrap_or(false)
    }

    pub(crate) fn set_leave_reason(&self, reason: crate::page::runtime::CloseReason) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.leave_reason = Some(reason);
        }
    }

    /// The disposal reason recorded for this instance, consumed once.
    pub(crate) fn take_leave_reason(&self) -> Option<crate::page::runtime::CloseReason> {
        self.inner
            .state
            .lock()
            .ok()
            .and_then(|mut state| state.leave_reason.take())
    }

    pub(crate) fn set_leave_guard(&self, guard: LeaveGuard) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.leave_guard = guard;
        }
    }

    /// Ask the View of a guarded page whether the user may leave. The page
    /// stays put; the View answers through `navigation.leave`.
    pub(crate) fn request_leave(&self, reason: LeaveReason, back_only: bool) {
        if let Some(PageView::Gpu(view)) = self.page_view() {
            if let Err(error) = view.request_leave(reason, back_only) {
                warn!("GPU leave request failed: {}", error).with_appid(self.appid());
            }
        } else {
            self.push_view_script(&leave_request_script(reason, back_only));
        }
    }

    /// Check if this page is a TabBar page
    pub fn is_tabbar_page(&self) -> bool {
        let lxapp = self.owning_lxapp();
        match lxapp.get_tabbar() {
            Some(tab_bar) => tab_bar.is_tabbar_page(&self.inner.path),
            None => false,
        }
    }

    /// Navigate from this page to a target URL. This is the entry point that
    /// decides which instance the navigation lands on.
    pub fn navigate_to_url(
        &self,
        target_url: &str,
        nav_type: NavigationType,
    ) -> Result<PageInstance, lingxia_error::Error> {
        self.navigate_to_internal(target_url, nav_type, false)
    }

    pub(crate) fn relaunch_to_url(
        &self,
        target_url: &str,
    ) -> Result<PageInstance, lingxia_error::Error> {
        self.navigate_to_internal(target_url, NavigationType::Launch, true)
    }

    fn navigate_to_internal(
        &self,
        requested_url: &str,
        nav_type: NavigationType,
        mark_reset_root: bool,
    ) -> Result<PageInstance, lingxia_error::Error> {
        let lxapp = self.owning_lxapp();
        // A reLaunch can retire the target during its own view setup.
        let mut relaunch_epoch = lxapp.relaunch_epoch.load(Ordering::SeqCst);
        lxapp.validate_navigation_entry(requested_url, nav_type)?;
        let target_page = (nav_type != NavigationType::Launch)
            .then(|| lxapp.create_page_for_entry(requested_url));
        let (path, query) = match &target_page {
            Some(page) => (page.path(), page.automation_state().query),
            None => {
                let resolved = lxapp.resolve_entry_route(requested_url);
                let path = resolved.internal_path().to_string();
                let query = parse_query_string(&resolved.query.unwrap_or_default())
                    .unwrap_or_else(|_| serde_json::Value::Object(Default::default()));
                (path, query)
            }
        };
        let target_url = crate::append_page_query(path.clone(), &query)
            .map_err(lingxia_error::Error::invalid_arg)?;
        if let Some(page) = &target_page
            && page.is_discarded()
        {
            page.ensure_live_webview();
        }
        let is_tabbar_page = lxapp
            .get_tabbar()
            .is_some_and(|tabbar| tabbar.is_tabbar_page(&path));
        let is_tab_switch = nav_type == NavigationType::SwitchTab
            || (nav_type == NavigationType::Launch && is_tabbar_page);
        // WebViews a reLaunch retires, destroyed once the new page is on the
        // stack: destroying first would leave the app without a current page
        // for as long as the platform takes to tear them down.
        #[cfg(feature = "webview")]
        let mut retired_webviews = Vec::new();

        let (target_page, relaunched) = if nav_type == NavigationType::Launch {
            // reLaunch ends every page, not only the stack: a tab
            // page switchTab parked off it would otherwise come back
            // — as the "relaunched" page or on a later switchTab —
            // with its old document, Logic page object, data and no
            // new onLoad. See `relaunch_retirees`.
            let retiring;
            (relaunch_epoch, retiring) = lxapp.relaunch_retirees();
            if !retiring.is_empty() {
                crate::host::notify_app_reset(&lxapp.appid);
                if let Some(observer) = RELAUNCH_OBSERVER.get() {
                    observer();
                }
            }
            for page in &retiring {
                if page.owes_on_unload() {
                    page.dispatch_lifecycle_event(PageLifecycleEvent::OnUnload);
                }
                #[cfg(feature = "webview")]
                let webview = page.webview();
                page.detach_webview();
                #[cfg(feature = "webview")]
                if let Some(webview) = webview {
                    retired_webviews.push((page.webtag(), webview));
                }
            }
            let retiring_ids: Vec<String> = retiring
                .iter()
                .map(|page| page.instance_id_string())
                .collect();
            lxapp.install_relaunch_root(&target_url, &retiring_ids, mark_reset_root, relaunch_epoch)
        } else {
            let page = target_page.ok_or_else(|| {
                lingxia_error::Error::invalid_arg(format!("no page resolved for '{target_url}'"))
            })?;
            (page, Ok(()))
        };
        let mut replaced = None;
        let entered = match nav_type {
            NavigationType::Launch => relaunched,
            NavigationType::SwitchTab => lxapp
                .replace_page_stack(&target_page, relaunch_epoch)
                .map(|removed| {
                    for page in removed {
                        if !page.is_tabbar_page() {
                            page.unload_entry();
                            lxapp.schedule_page_reset(&page);
                        }
                    }
                    lxapp.check_plugin_flow_after_stack_shrink(0);
                }),
            NavigationType::Replace => lxapp
                .replace_page_stack_top(&target_page, relaunch_epoch)
                .map(|page| replaced = page),
            NavigationType::Forward => lxapp.push_page(&target_page, relaunch_epoch),
            NavigationType::Backward => {
                return Err(lingxia_error::Error::not_supported(
                    "should use navigate_back",
                ));
            }
        };
        // Also when a later reLaunch took over: this one detached them already.
        #[cfg(feature = "webview")]
        for (webtag, webview) in retired_webviews {
            destroy_webview_if_matches(&webtag, &webview);
        }
        if let Err(error) = entered {
            if error.code() != lingxia_error::code::ABORT {
                return Err(error);
            }
            return target_page.interrupted_navigation(nav_type, relaunch_epoch, Some(error));
        }
        let already_shown =
            nav_type == NavigationType::SwitchTab && target_page.inner.id == self.inner.id;
        if nav_type == NavigationType::SwitchTab
            && requested_url.contains('?')
            && let Ok(mut state) = target_page.inner.state.lock()
        {
            Self::give_params(&mut state);
        }

        if nav_type == NavigationType::Launch {
            // Making its view can have let another navigation in.
            let root_id = target_page.instance_id_string();
            if lxapp.get_page_by_instance_id_str(&root_id).is_none() {
                return target_page.interrupted_navigation(
                    nav_type,
                    relaunch_epoch,
                    Some(lingxia_error::Error::aborted(
                        "the relaunch root was removed before presentation",
                    )),
                );
            }
            let stack = lxapp.get_page_stack();
            if !stack.contains(&root_id) {
                return lxapp.settle_overtaken_navigation(target_page, nav_type);
            }
            if stack.last() != Some(&root_id) {
                // It stays below the page pushed over it, which is on the screen already.
                target_page.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
                return lxapp.current_page();
            }
        }

        // 3. Handle UI state based on navigation type (TabBar, NavBar)
        if is_tab_switch
            && let Some(Some(index)) = lxapp.with_tabbar_mut(|t| t.find_index_by_path(&path))
        {
            lxapp.with_tabbar_mut(|t| {
                t.set_selected_index(index);
            });
        } else if !is_tabbar_page {
            // Navigating to a non-tab page: no tabbar item may stay
            // highlighted (the lxapp tab itself still is).
            lxapp.with_tabbar_mut(|t| {
                t.clear_selected_index();
            });
        }
        lxapp.sync_host_ui();

        // Back during the host update can remove the target and refocus the previous page.
        if nav_type != NavigationType::Launch
            && !lxapp
                .get_page_stack()
                .contains(&target_page.instance_id_string())
        {
            return target_page.interrupted_navigation(nav_type, relaunch_epoch, None);
        }

        // 5. Dispatch lifecycle events for current and target pages
        match nav_type {
            NavigationType::Replace => {
                // Never the target: that one was not on the stack.
                if let Some(page) = replaced {
                    page.unload_entry();
                    lxapp.schedule_page_reset(&page);
                }
            }
            NavigationType::Launch => {}
            _ => {
                // A non-tab page leaving on a switchTab was already unloaded
                // with the rest of the stack; hiding it now would be a second
                // goodbye to an instance that ended.
                let unloaded_by_tab_switch = nav_type == NavigationType::SwitchTab
                    && !lxapp
                        .get_tabbar()
                        .is_some_and(|tabbar| tabbar.is_tabbar_page(&self.path()));
                if !unloaded_by_tab_switch && !already_shown {
                    self.leave_view();
                    self.dispatch_lifecycle_event(PageLifecycleEvent::OnHide);
                }
            }
        }

        // Request onLoad for a new entry. switchTab onto a tab that already
        // ran onLoad is only a visibility flip — onShow comes from the
        // platform container, the same way navigateBack reveals a page.
        if nav_type != NavigationType::SwitchTab || target_page.switch_tab_owes_on_load() {
            target_page.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
        } else {
            // `onParams` finds itself in `lx.nav.current`.
            lxapp.publish_current_page();
            if already_shown {
                target_page.dispatch_lifecycle_event(PageLifecycleEvent::OnParams);
            }
        }

        // A later navigation presents its own page.
        if lxapp.relaunch_epoch.load(Ordering::SeqCst) != relaunch_epoch
            || !lxapp
                .current_page()
                .is_ok_and(|page| page.inner.id == target_page.inner.id)
        {
            return target_page.interrupted_navigation(nav_type, relaunch_epoch, None);
        }

        // 6. Perform the native navigation
        if let Err(error) = (*lxapp.platform).navigate(
            self.appid(),
            target_page.webtag().key().to_string(),
            nav_type.to_animation(),
        ) {
            return target_page.interrupted_navigation(nav_type, relaunch_epoch, Some(error));
        }

        lxapp.sync_host_ui();
        lxapp.publish_current_page();

        // Do not dispatch OnReady here. WebViewDelegate::on_page_finished() will do it.

        Ok(target_page)
    }

    fn interrupted_navigation(
        self,
        nav_type: NavigationType,
        epoch: u64,
        error: Option<lingxia_error::Error>,
    ) -> Result<Self, lingxia_error::Error> {
        let app = self.owning_lxapp();
        if app.relaunch_epoch.load(Ordering::SeqCst) != epoch {
            return app.settle_overtaken_navigation(self, nav_type);
        }
        if let Some(failure) = self.setup_failure() {
            return Err(lingxia_error::Error::internal(failure));
        }
        let Some(error) = error else {
            return app.restore_current_page();
        };
        // A page that went meanwhile is no fault; the caller hears of it.
        if !error.is(lingxia_error::code::ABORT) {
            crate::error!("{}", error)
                .with_appid(self.appid())
                .with_path(self.path());
        }
        Err(error)
    }

    pub fn navigate_back(&self, delta: u32) -> Result<(), lingxia_error::Error> {
        let lxapp = self.owning_lxapp();
        let stack_size = lxapp.get_page_stack_size();

        // Ensure at least one page remains
        if stack_size <= 1 {
            return Ok(());
        }

        let mut pages_to_pop = delta;
        // Prevent popping all pages
        if pages_to_pop as usize >= stack_size {
            pages_to_pop = (stack_size - 1) as u32;
        }

        if pages_to_pop == 0 {
            return Ok(());
        }

        for _ in 0..pages_to_pop {
            if let Some(page) = lxapp.pop_from_page_stack() {
                page.set_leave_guard(LeaveGuard::default());
                page.unload_entry();
                // `onUnload` means the instance ended. The WebView is retained
                // for a warm re-entry, so reset the service and the document
                // behind it — otherwise the next entry inherits this one's
                // `data` and its DOM, popups included.
                lxapp.schedule_page_reset(&page);
            }
        }

        if let Ok(dest) = lxapp.current_page() {
            if dest.is_discarded() {
                dest.ensure_live_webview();
            }
            let path = dest.path();
            // Forward navigation clears selected_index on detail pages, so
            // Back must restore selection as well as visibility.
            let _ = lxapp.with_tabbar_mut(|tabbar| restore_tabbar_after_back(tabbar, &path));
            // First: a reuse gives the page new params before it is shown.
            lxapp.publish_current_page();

            (*lxapp.platform).navigate(
                self.appid(),
                dest.webtag().key().to_string(),
                NavigationType::Backward.to_animation(),
            )?;
            // Reveal lifecycle for the destination. Platforms with native
            // page containers (iOS/Android/Harmony) call `on_page_show`
            // from the container when the page surfaces; the windowed
            // runtime has no such callback, and `dispatch_lifecycle_event`
            // de-dupes when both paths fire.
            if !lxapp.in_tray() {
                dest.dispatch_lifecycle_event(PageLifecycleEvent::OnShow);
                dest.mark_active();
            }
            lxapp.sync_host_ui();
            Ok(())
        } else {
            Err(lingxia_error::Error::not_supported(
                "PageInstance stack is empty after pop",
            ))
        }
    }

    /// A navigation's URL reaching a live instance: its query replaces the instance's, the empty
    /// one included, except that a tab keeps its params through a switch that carries none.
    pub(crate) fn take_requested_query(&self, query: String) {
        if keeps_query(query.is_empty(), self.is_tabbar_page()) {
            return;
        }
        if let Ok(params) = parse_query_string(&query) {
            Self::change_params(&mut self.inner.state.lock().unwrap(), params);
        }
    }

    pub(crate) fn set_query(&self, query_str: String) {
        if let Ok(query_value) = parse_query_string(&query_str) {
            self.inner.state.lock().unwrap().query = query_value;
        }
    }

    /// A navigation is bringing this instance on screen.
    pub fn mark_entering(&self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.entering = true;
        }
    }

    /// Whether Logic's first view of this page is on screen: an entry in progress, the stack
    /// top, or a surface's own page. A preloaded tab is not.
    pub(crate) fn opens_visible(&self) -> bool {
        let entering = self
            .inner
            .state
            .lock()
            .map(|mut state| std::mem::take(&mut state.entering))
            .unwrap_or(false);
        entering
            || self.is_isolated()
            || self
                .owning_lxapp()
                .current_page()
                .is_ok_and(|top| top.inner.id == self.inner.id)
    }

    /// `params` become the open page's, which hears them in `onParams` before it is next shown.
    pub(crate) fn give(&self, params: serde_json::Value) {
        if let Ok(mut state) = self.inner.state.lock() {
            Self::change_params(&mut state, params);
            Self::give_params(&mut state);
        }
    }

    /// Call a JavaScript function in the page's logic service
    ///
    /// # Arguments
    /// * `name` - Function name to call
    /// * `arg` - JSON string containing function arguments
    ///
    /// # Returns
    /// `Ok(())` if successful, `Err(lingxia_error::Error)` if execution fails
    pub fn call_js(&self, name: String, arg: String) -> Result<(), lingxia_error::Error> {
        let lxapp = self.owning_lxapp();
        lxapp.executor.call_page_service(
            lxapp.clone(),
            self.path(),
            Some(self.instance_id_string()),
            name,
            Some(arg),
        )
    }

    /// Tell a running test that this page failed.
    #[cfg(feature = "automation")]
    pub fn note_page_event(
        &self,
        kind: crate::automation::page_events::PageEventKind,
        error: &str,
    ) {
        use crate::automation::page_events;
        if page_events::armed() {
            page_events::record(page_events::PageEventInput::page(
                kind,
                self.appid(),
                self.path(),
                self.instance_id_string(),
                error,
            ));
        }
    }

    /// Tell a running test that this shown page owed a frame for `owed_ms`.
    #[cfg(feature = "automation")]
    pub fn note_frame_gap(&self, owed_ms: u64) {
        use crate::automation::page_events;
        if page_events::armed() {
            let mut input = page_events::PageEventInput::page(
                page_events::PageEventKind::FrameGap,
                self.appid(),
                self.path(),
                self.instance_id_string(),
                &format!("no frame presented for {owed_ms} ms after one was asked for"),
            );
            input.gap_ms = Some(owed_ms);
            page_events::record(input);
        }
    }

    /// Tell a running test that this page was shown blank for `blank_ms` before its first frame.
    #[cfg(feature = "automation")]
    pub fn note_blank_shown(&self, blank_ms: u64) {
        use crate::automation::page_events;
        if page_events::armed() {
            let mut input = page_events::PageEventInput::page(
                page_events::PageEventKind::BlankPage,
                self.appid(),
                self.path(),
                self.instance_id_string(),
                &format!("shown blank for {blank_ms} ms before its first frame"),
            );
            input.gap_ms = Some(blank_ms);
            page_events::record(input);
        }
    }
}

/// Owned form of a `NavigationOutcome`, so the progress lock is released
/// before the handlers run.
#[cfg(feature = "webview")]
enum ClassifiedNavigation {
    Started,
    Loaded,
    Failed { description: String, kind: String },
    Superseded,
}

#[cfg(feature = "webview")]
impl WebViewDelegate for PageInstance {
    fn on_web_content_process_terminated(&self, native_view: NativeWebViewId) {
        if self
            .webview()
            .is_none_or(|view| view.native_view_id() != native_view)
        {
            return;
        }
        {
            let _transition = self.reset_transition_guard();
            Self::invalidate_renderer_state(&mut self.inner.state.lock().unwrap());
            self.cancel_bridge_work();
        }
        warn!("Page renderer terminated; scheduling recovery")
            .with_appid(self.appid())
            .with_path(self.path());
        #[cfg(feature = "automation")]
        self.note_page_event(
            crate::automation::page_events::PageEventKind::WebviewCrashed,
            "the WebView content process terminated",
        );
        self.owning_lxapp().recover_terminated_renderers();
    }

    fn on_navigation_event(&self, event: lingxia_webview::NavigationEvent) {
        // A parked document's navigation is bookkeeping, not a page render:
        // it must not inject scripts or advance the render clock.
        if self.inner.state.lock().is_ok_and(|state| state.parked) {
            return;
        }
        let outcome = {
            let mut progress = self
                .inner
                .navigation_progress
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            // Borrowing the event out of the guard would hold the lock across
            // the handlers below, which re-enter page state.
            match progress.classify(&event) {
                NavigationOutcome::Started { .. } => ClassifiedNavigation::Started,
                NavigationOutcome::Loaded { .. } => ClassifiedNavigation::Loaded,
                NavigationOutcome::Failed { error } => ClassifiedNavigation::Failed {
                    description: error.description.clone(),
                    kind: format!("{:?}", error.kind),
                },
                NavigationOutcome::Superseded => ClassifiedNavigation::Superseded,
            }
        };
        match outcome {
            ClassifiedNavigation::Started => self.notify_page_started(),
            ClassifiedNavigation::Loaded => self.handle_loaded(),
            ClassifiedNavigation::Failed { description, kind } => {
                #[cfg(not(windows))]
                home_failed_to_render(self);
                // Windows reports only a numeric status that automation reads. Other engines
                // can include the failed address in their description.
                let diagnostic = if cfg!(target_os = "windows") {
                    format!("{description} ({kind})")
                } else {
                    kind.clone()
                };
                error!("page load failed: {diagnostic}")
                    .with_appid(self.inner.appid.clone())
                    .with_path(self.inner.path.clone());
                #[cfg(feature = "automation")]
                self.note_page_event(
                    crate::automation::page_events::PageEventKind::WebviewLoadFailed,
                    &format!("{description} ({kind})"),
                );
            }
            ClassifiedNavigation::Superseded => {}
        }
    }

    /// Handles a postMessage from the WebView
    fn handle_post_message(&self, message: IncomingWebMessage) {
        // Native-component envelopes can mutate native state without entering
        // the JSON bridge. Admit every platform-attested message first; bridge
        // dispatch repeats this idempotent check immediately before decoding.
        if let Err(e) = self.inner.bridge.admit_incoming(self, message.context()) {
            error!("Rejected postMessage: {}", e)
                .with_appid(self.inner.appid.clone())
                .with_path(self.inner.path.clone());
            return;
        }
        let msg = message.body();
        if let Some((level, message)) = decode_console_envelope(msg) {
            self.log(level, &message);
            return;
        }
        if let Some(component_payload) = decode_native_component_envelope(msg) {
            self.handle_native_component_message(component_payload);
            return;
        }

        if let Err(e) = self.handle_incoming_web_message(message) {
            if self.document_is_departing() || !self.has_webview() {
                debug!("Dropping view message after page unload")
                    .with_appid(self.inner.appid.clone())
                    .with_path(self.inner.path.clone());
            } else {
                error!("Invalid postMessage: {}", e)
                    .with_appid(self.inner.appid.clone())
                    .with_path(self.inner.path.clone());
            }
        }
    }

    /// Routes embedded native-component messages from the view to the
    /// registered in-process host (Windows; other platforms deliver
    /// component traffic through their own channels and never hit this).
    fn handle_native_component_message(&self, message_json: String) {
        crate::native_component::dispatch_component_message(self, &message_json);
    }

    /// Receive log from WebView
    fn log(&self, level: LogLevel, message: &str) {
        // Convert lingxia_webview::LogLevel to lingxia_log::LogLevel
        let log_level = match level {
            LogLevel::Error => LxLogLevel::Error,
            LogLevel::Warn => LxLogLevel::Warn,
            LogLevel::Info => LxLogLevel::Info,
            LogLevel::Debug => LxLogLevel::Debug,
            LogLevel::Verbose => LxLogLevel::Debug, // Map Verbose to Debug
        };

        LogBuilder::new(LogTag::WebViewConsole, message)
            .with_level(log_level)
            .with_path(&self.inner.path)
            .with_appid(self.inner.appid.clone());
    }
}

#[cfg(feature = "webview")]
fn decode_console_envelope(msg: &str) -> Option<(LogLevel, String)> {
    let json = serde_json::from_str::<Value>(msg).ok()?;
    json.get("__lingxia_console__")
        .and_then(Value::as_bool)
        .filter(|enabled| *enabled)?;
    let level = match json.get("level").and_then(Value::as_str) {
        Some("error") => LogLevel::Error,
        Some("warn") => LogLevel::Warn,
        Some("debug") => LogLevel::Debug,
        Some("info") => LogLevel::Info,
        Some("verbose") => LogLevel::Verbose,
        _ => LogLevel::Info,
    };
    let message = json.get("message").and_then(Value::as_str)?.to_string();
    Some((level, message))
}

fn decode_native_component_envelope(msg: &str) -> Option<String> {
    let json = serde_json::from_str::<Value>(msg).ok()?;
    json.get("__lingxia_native_component__")
        .and_then(Value::as_bool)
        .filter(|enabled| *enabled)?;
    json.get("payload")
        .and_then(Value::as_str)
        .map(str::to_string)
}

impl Drop for PageInstanceInner {
    fn drop(&mut self) {
        lingxia_media::playback::release_page_streams(&self.appid, &self.id.to_string());
        // Native components mounted by this page (if any) go down with it.
        crate::native_component::notify_page_destroyed(self.webtag.key());
        #[cfg(feature = "webview")]
        embedded_document::destroy_all(&self.embedded_documents);

        // Destroy WebView if it exists
        let detached = self.view.lock().ok().and_then(|mut view| view.take());
        if let Some(view) = detached {
            view.dispose();
            // WebView will be automatically destroyed when controller is dropped
            info!("View destroyed for page")
                .with_appid(self.appid.clone())
                .with_path(self.path.clone());
        }
    }
}

fn restore_tabbar_after_back(tabbar: &mut crate::lxapp::tabbar::TabBar, path: &str) -> bool {
    if let Some(index) = tabbar.find_index_by_path(path) {
        tabbar.set_selected_index(index);
        true
    } else {
        false
    }
}

/// `path` as a `file:` URL, each segment percent-encoded; a Windows drive stays as it is.
pub(crate) fn file_url(path: &std::path::Path) -> String {
    let path = path.to_string_lossy();
    #[cfg(windows)]
    let path = path.replace('\\', "/");
    let encoded: Vec<String> = path
        .split('/')
        .map(|segment| {
            let drive = segment.len() == 2
                && segment.ends_with(':')
                && segment.as_bytes()[0].is_ascii_alphabetic();
            if drive {
                segment.to_owned()
            } else {
                urlencoding::encode(segment).into_owned()
            }
        })
        .collect();
    let joined = encoded.join("/");
    if joined.starts_with('/') {
        format!("file://{joined}")
    } else {
        format!("file:///{joined}")
    }
}

/// Whether a live instance keeps its params when a navigation reaches it without any.
fn keeps_query(requested_empty: bool, tab: bool) -> bool {
    requested_empty && tab
}

/// Dev sessions: each lxapp's latest type-check report, kept so a page opened or reloaded
/// later shows it too.
fn dev_problems() -> std::sync::MutexGuard<'static, std::collections::HashMap<String, String>> {
    static REPORTS: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<String, String>>,
    > = std::sync::LazyLock::new(Default::default);
    REPORTS.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Dev sessions: show `appid`'s type-check report over its open pages and every page that
/// opens until the next report; `None` (clean) clears it. Returns how many pages got it.
pub fn show_dev_problems(appid: &str, report: Option<&str>) -> usize {
    match report {
        Some(report) => dev_problems().insert(appid.to_owned(), report.to_owned()),
        None => dev_problems().remove(appid),
    };
    let pages = crate::lxapp::try_get(appid)
        .map(|app| app.live_page_instances())
        .unwrap_or_default();
    for page in &pages {
        page.push_view_environment(PageViewEnvironment::DevProblems {
            report: report.map(str::to_owned),
        });
    }
    pages.len()
}

/// Dev sessions: the live pages of `appid` at `path` re-read their config from the synced bundle,
/// so a View edit to its `config` reaches the chrome without a restart.
pub fn reapply_dev_page_config(appid: &str, path: &str) {
    let key = |path: &str| {
        let path = path.split('?').next().unwrap_or("").trim_start_matches('/');
        match path.rsplit_once('.') {
            Some((base, extension)) if !extension.contains('/') => base.to_owned(),
            _ => path.to_owned(),
        }
    };
    let Some(app) = crate::lxapp::try_get(appid) else {
        return;
    };
    let mut applied = false;
    for page in app.live_page_instances() {
        if key(&page.path()) == key(path) {
            page.apply_reloaded_page_json(&app);
            applied = true;
        }
    }
    if applied {
        app.sync_host_ui();
    }
}

/// Dev sessions: the live WebView pages of `appid` at `path` (`pages/x/index`, with or without
/// its extension) load their HTML again; see [`PageInstance::reload_web_document_for_dev`].
/// Returns how many did.
pub fn reload_dev_web_pages(appid: &str, path: &str) -> Result<usize, lingxia_error::Error> {
    let key = |path: &str| {
        let path = path.split('?').next().unwrap_or("").trim_start_matches('/');
        match path.rsplit_once('.') {
            Some((base, extension)) if !extension.contains('/') => base.to_owned(),
            _ => path.to_owned(),
        }
    };
    let Some(app) = crate::lxapp::try_get(appid) else {
        return Ok(0);
    };
    let mut reloaded = 0;
    for page in app.live_page_instances() {
        if key(&page.path()) == key(path) && page.reload_web_document_for_dev()? {
            reloaded += 1;
        }
    }
    Ok(reloaded)
}

/// An inline `data:image/…` source; it names no resource, so no authority applies.
fn data_image_bytes(source: &str) -> Result<Vec<u8>, lingxia_error::Error> {
    let invalid = || lingxia_error::Error::invalid_arg("invalid data: image source");
    if source.len() > view_limits::SOURCE_BYTES || source.contains('\0') {
        return Err(invalid());
    }
    let (header, payload) = source[5..].split_once(',').ok_or_else(invalid)?;
    let mut params = header.split(';');
    let media = params.next().unwrap_or_default().trim();
    if !(media.len() > 6 && media[..6].eq_ignore_ascii_case("image/")) {
        return Err(invalid());
    }
    let base64 = params.any(|param| param.trim().eq_ignore_ascii_case("base64"));
    let bytes = urlencoding::decode_binary(payload.as_bytes()).into_owned();
    if !base64 {
        return Ok(bytes);
    }
    let compact: Vec<u8> = bytes
        .into_iter()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let trimmed = compact
        .strip_suffix(b"==")
        .or_else(|| compact.strip_suffix(b"="));
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(trimmed.unwrap_or(&compact))
        .map_err(|_| invalid())
}

fn looks_like_image_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xFF\xD8\xFF")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// The HTTP status a store failure stands for.
fn http_status(error: &lingxia_transfer::store::FetchError) -> Option<u16> {
    match error.kind {
        lingxia_transfer::store::FetchErrorKind::Status(status) => Some(status),
        _ => None,
    }
}

/// A store failure as the error a page's load reports.
pub(crate) fn store_error(error: lingxia_transfer::store::FetchError) -> lingxia_error::Error {
    use lingxia_transfer::store::FetchErrorKind;
    match error.kind {
        FetchErrorKind::Denied => lingxia_error::Error::permission_denied(error.message),
        FetchErrorKind::Status(404 | 410) => lingxia_error::Error::not_found(error.message),
        FetchErrorKind::TooLarge => lingxia_error::Error::invalid_data(error.message),
        FetchErrorKind::Timeout => lingxia_error::Error::timeout(error.message),
        FetchErrorKind::StorageFull => lingxia_service::storage::StorageShort::unknown().into(),
        FetchErrorKind::InvalidUrl | FetchErrorKind::InsecureScheme => {
            lingxia_error::Error::invalid_arg(error.message)
        }
        _ => lingxia_error::Error::network(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_fetch_reports_permission_denied() {
        use lingxia_transfer::store::{FetchError, FetchErrorKind};
        let error = store_error(FetchError {
            kind: FetchErrorKind::Denied,
            message: "refused".into(),
        });
        assert_eq!(error.code(), "E_PERMISSION_DENIED");
    }

    #[test]
    fn full_screen_video_follows_the_short_display_edge_across_folds() {
        let turns = |width, height| {
            video_turns_display(&lingxia_platform::ScreenInfo {
                width,
                height,
                scale: 2.5,
            })
        };
        assert!(turns(599.0, 960.0));
        assert!(!turns(600.0, 960.0));
        assert!(!turns(1077.0, 674.0));
        assert!(turns(960.0, 390.0));
    }

    #[test]
    fn launch_reveal_lifts_on_home_when_the_gate_declines() {
        let mut reveal = LaunchReveal::default();
        assert!(reveal.rendered("home-1", || false));
    }

    #[test]
    fn launch_reveal_waits_for_the_cover_and_asks_the_gate_once() {
        let mut reveal = LaunchReveal::default();
        assert!(!reveal.rendered("home-1", || true));
        assert!(!reveal.rendered("home-2", || panic!("asked twice")));
        assert!(!reveal.bind_cover("cover"));
        assert!(!reveal.rendered("home-3", || unreachable!()));
        assert!(reveal.rendered("cover", || unreachable!()));
    }

    #[test]
    fn launch_reveal_lifts_at_once_for_a_cover_that_rendered_before_binding() {
        let mut reveal = LaunchReveal::default();
        assert!(!reveal.rendered("cover", || true));
        assert!(reveal.bind_cover("cover"));
    }

    #[test]
    fn launch_reveal_falls_back_to_home_when_the_cover_ends_unrendered() {
        let mut reveal = LaunchReveal::default();
        assert!(!reveal.rendered("home-1", || true));
        assert!(!reveal.bind_cover("cover"));
        assert!(!reveal.release_cover("other"));
        assert!(reveal.release_cover("cover"));

        let mut nothing_rendered = LaunchReveal::default();
        nothing_rendered.bind_cover("cover");
        assert!(!nothing_rendered.release_cover("cover"));
        assert!(nothing_rendered.rendered("home-1", || false));
    }

    #[test]
    fn launch_reveal_release_hold_lifts_only_after_a_render() {
        let mut idle = LaunchReveal::default();
        assert!(!idle.release_hold());
        assert!(idle.rendered("home-1", || unreachable!("released before the render")));

        let mut held = LaunchReveal::default();
        assert!(!held.rendered("home-1", || true));
        assert!(held.release_hold());
    }

    #[test]
    fn a_first_window_kept_out_of_sight_shows_with_the_cover_or_with_home() {
        let mut gated = LaunchReveal::default();
        assert!(gated.hold_window(false, || true));
        assert!(!gated.rendered("home-1", || panic!("asked twice")));
        assert!(!gated.bind_cover("cover"));
        assert!(gated.rendered("cover", || unreachable!()));

        let mut asked_for = LaunchReveal::default();
        assert!(asked_for.hold_window(true, || false));
        assert!(!asked_for.rendered("home-1", || unreachable!()));
        assert!(asked_for.release_hold());

        let mut free = LaunchReveal::default();
        assert!(!free.hold_window(false, || false));
        assert!(free.rendered("home-1", || panic!("asked twice")));
    }

    #[test]
    fn only_the_windowless_owners_cover_can_reveal_the_first_window() {
        let mut held = LaunchReveal::default();
        assert!(held.hold_window(true, || false));
        assert!(!held.rendered_cover("sheet"));
        assert!(!held.bind_cover("cover"));
        assert!(!held.release_cover("cover"));
        assert!(held.rendered("home", || unreachable!()));

        let mut early = LaunchReveal {
            early_cover: Some("cover".into()),
            ..LaunchReveal::default()
        };
        assert!(!early.rendered_cover("cover"));
        assert!(!early.hold_window(true, || unreachable!()));
    }

    #[test]
    fn a_first_window_waits_for_a_cover_that_opened_before_it() {
        let early = || LaunchReveal {
            early_cover: Some("cover".to_string()),
            ..LaunchReveal::default()
        };
        let mut reveal = early();
        assert!(reveal.hold_window(false, || false));
        assert!(!reveal.rendered("home-1", || unreachable!()));
        assert!(reveal.rendered("cover", || unreachable!()));

        let mut ended = early();
        assert!(!ended.release_cover("cover"));
        assert!(!ended.hold_window(false, || false));

        let mut released = early();
        assert!(!released.release_hold());
        assert!(!released.hold_window(false, || true));
    }

    fn test_page_state() -> PageState {
        PageState {
            renderer: PageRenderer::Webview,
            event: None,
            render_status: PageRenderStatus::Unstarted,
            entry: EntryPhase::Idle,
            visibility: Visibility::Hidden,
            returns_with_host: false,
            bridge_ready: false,
            requires_bridge_ready: true,
            ready_dispatched: false,
            reset: PageReset::None,
            parked: false,
            renderer_recovery_pending: false,
            navbar_state: NavigationBarState::default(),
            config_load_error: None,
            enable_pull_down_refresh: false,
            leave_guard: LeaveGuard::default(),
            leave_reason: None,
            presentation_orientation: None,
            orientation_lock: None,
            orientation_override: OrientationOverride::default(),
            max_text_scale: None,
            appearance: None,
            query: serde_json::json!({}),
            load_params: None,
            given: Vec::new(),
            entering: false,
        }
    }

    #[test]
    fn a_new_document_starts_without_a_leave_guard() {
        // The guard is the old document's unsaved state; a reloaded or reset
        // document has none, and must not trap the user on the page.
        let mut state = test_page_state();
        let held = LeaveGuard {
            held: true,
            back: true,
        };
        state.leave_guard = held;
        PageInstance::invalidate_document_state(&mut state);
        assert_eq!(state.leave_guard, LeaveGuard::default());

        let mut state = test_page_state();
        state.leave_guard = held;
        PageInstance::reset_webview_lifecycle_state(&mut state);
        assert_eq!(state.leave_guard, LeaveGuard::default());
    }

    #[test]
    fn document_discard_preserves_logic_entry_query_and_visibility() {
        let mut state = test_page_state();
        state.entry = EntryPhase::Loaded;
        state.visibility = Visibility::Hidden;
        state.event = Some(PageLifecycleEvent::OnHide);
        state.query = serde_json::json!({"step": "login"});
        state.bridge_ready = true;
        state.ready_dispatched = true;
        state.render_status = PageRenderStatus::Finished;

        PageInstance::invalidate_document_state(&mut state);
        assert!(!state.renderer_recovery_pending);
        assert!(!state.accepts_view_state_patches());
        assert_eq!(state.entry, EntryPhase::Loaded);
        assert_eq!(state.visibility, Visibility::Hidden);
        assert_eq!(state.query, serde_json::json!({"step": "login"}));
        assert!(!PageInstance::handshake_should_request_on_load(
            &state, false
        ));
    }

    #[test]
    fn renderer_recovery_preserves_logic_entry_query_and_visibility() {
        let mut state = test_page_state();
        state.entry = EntryPhase::Loaded;
        state.visibility = Visibility::Shown;
        state.event = Some(PageLifecycleEvent::OnShow);
        state.query = serde_json::json!({"step": "login"});
        state.bridge_ready = true;
        state.ready_dispatched = true;
        state.render_status = PageRenderStatus::Finished;

        PageInstance::invalidate_renderer_state(&mut state);
        assert!(state.renderer_recovery_pending);
        assert!(!state.accepts_view_state_patches());
        assert_eq!(state.entry, EntryPhase::Loaded);
        assert_eq!(state.visibility, Visibility::Shown);
        assert_eq!(state.query, serde_json::json!({"step": "login"}));
        assert!(!PageInstance::handshake_should_request_on_load(
            &state, false
        ));

        let mut events = Vec::new();
        state.requires_bridge_ready = true;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
        assert!(events.is_empty());
        state.bridge_ready = true;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
        assert_eq!(events, vec![(PageLifecycleEvent::OnReady, None)]);
    }

    #[test]
    fn renderer_recovery_does_not_reenter_hidden_or_parked_pages() {
        for parked in [false, true] {
            let mut state = test_page_state();
            state.parked = parked;
            if parked {
                state.reset = PageReset::AwaitingEntry;
            }
            PageInstance::invalidate_renderer_state(&mut state);
            assert_eq!(state.parked, parked);
            assert!(!PageInstance::handshake_should_request_on_load(
                &state, false
            ));
            let mut events = Vec::new();
            state.bridge_ready = true;
            state.render_status = PageRenderStatus::Finished;
            PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
            assert!(events.is_empty());
        }
    }

    #[test]
    fn view_state_patches_drop_once_the_document_is_departing() {
        let mut state = test_page_state();
        assert!(!state.accepts_view_state_patches());

        state.bridge_ready = true;
        assert!(state.accepts_view_state_patches());

        state.parked = true;
        assert!(!state.accepts_view_state_patches());
        state.parked = false;

        state.reset = PageReset::Pending;
        assert!(!state.accepts_view_state_patches());
        state.reset = PageReset::AwaitingEntry;
        assert!(!state.accepts_view_state_patches());
        state.reset = PageReset::None;

        state.event = Some(PageLifecycleEvent::OnUnload);
        assert!(!state.accepts_view_state_patches());
    }

    #[test]
    fn rebuilding_clears_the_departed_document_event() {
        let mut state = test_page_state();
        state.event = Some(PageLifecycleEvent::OnUnload);
        state.reset = PageReset::AwaitingEntry;
        state.parked = true;

        PageInstance::reset_webview_lifecycle_state(&mut state);
        state.reset = PageReset::None;

        assert_eq!(state.event, None);
        assert!(!state.document_is_departing());
    }

    #[test]
    fn back_to_tab_page_restores_the_selected_item() {
        let mut tabbar: crate::lxapp::tabbar::TabBar = serde_json::from_value(serde_json::json!({
            "items": [
                { "page": "home" },
                { "page": "api" }
            ]
        }))
        .unwrap();
        tabbar
            .validate(&[("home", "pages/home/index"), ("api", "pages/api/index")])
            .unwrap();
        tabbar.clear_selected_index();

        assert!(restore_tabbar_after_back(&mut tabbar, "pages/api/index"));
        assert!(tabbar.is_visible_on("pages/api/index"));
        assert_eq!(tabbar.get_selected_index(), 1);
    }

    fn step(
        state: &mut PageState,
        event: PageLifecycleEvent,
    ) -> Vec<(PageLifecycleEvent, Option<String>)> {
        let mut events = Vec::new();
        PageInstance::collect_lifecycle_events(state, event, &mut events);
        events
    }

    /// The events as `hook params`.
    fn told(events: &[(PageLifecycleEvent, Option<String>)]) -> Vec<String> {
        let told = events.iter().map(|(event, args)| match args {
            Some(args) => format!("{event} {args}"),
            None => event.to_string(),
        });
        told.collect()
    }

    /// A tab switch, as navigation resolves it.
    fn switch_tab(state: &mut PageState, item: Option<u8>) {
        if let Some(item) = item {
            PageInstance::change_params(state, serde_json::json!({ "item": item }));
            PageInstance::give_params(state);
        }
    }

    /// A page of either kind, entered with `{ item: 1 }` and shown.
    fn entered() -> PageState {
        let mut state = test_page_state();
        state.bridge_ready = true;
        state.render_status = PageRenderStatus::Finished;
        switch_tab(&mut state, Some(1));
        let mut events = step(&mut state, PageLifecycleEvent::OnLoad);
        events.extend(step(&mut state, PageLifecycleEvent::OnShow));
        let expected = [r#"onLoad {"item":1}"#, "onShow", "onReady"];
        assert_eq!(
            told(&events),
            expected,
            "the first params are onLoad's alone"
        );
        state
    }

    #[test]
    fn a_hidden_page_hears_its_new_params_and_then_that_it_shows() {
        let mut state = entered();
        step(&mut state, PageLifecycleEvent::OnHide);
        switch_tab(&mut state, Some(2));
        let events = step(&mut state, PageLifecycleEvent::OnShow);
        assert_eq!(told(&events), [r#"onParams {"item":2}"#, "onShow"]);

        // No later show gives them again, nor does a switch without params, which keeps them.
        step(&mut state, PageLifecycleEvent::OnHide);
        switch_tab(&mut state, None);
        let mut events = step(&mut state, PageLifecycleEvent::OnShow);
        events.extend(step(&mut state, PageLifecycleEvent::OnShow));
        assert_eq!(told(&events), ["onShow"]);
        assert_eq!(state.query, serde_json::json!({ "item": 2 }));
    }

    #[test]
    fn a_page_on_screen_hears_params_each_time_they_are_given() {
        let mut state = entered();
        for item in [2, 2] {
            switch_tab(&mut state, Some(item));
            let events = step(&mut state, PageLifecycleEvent::OnParams);
            assert_eq!(told(&events), [r#"onParams {"item":2}"#]);
        }
        state.query = serde_json::json!({});
        PageInstance::give_params(&mut state);
        assert!(step(&mut state, PageLifecycleEvent::OnParams).is_empty());
    }

    #[test]
    fn params_given_to_a_page_that_has_yet_to_load_follow_its_on_load_in_order() {
        let mut state = test_page_state();
        switch_tab(&mut state, Some(1));
        step(&mut state, PageLifecycleEvent::OnLoad);
        for item in [2, 3] {
            switch_tab(&mut state, Some(item));
            assert!(step(&mut state, PageLifecycleEvent::OnParams).is_empty());
        }
        state.bridge_ready = true;
        state.render_status = PageRenderStatus::Finished;
        let events = step(&mut state, PageLifecycleEvent::OnShow);
        let expected = [
            r#"onLoad {"item":1}"#,
            r#"onParams {"item":2}"#,
            r#"onParams {"item":3}"#,
            "onShow",
            "onReady",
        ];
        assert_eq!(told(&events), expected);
    }

    #[test]
    fn a_tab_keeps_its_params_and_any_other_page_takes_the_requested_query() {
        assert!(keeps_query(true, true), "a tab switch without params");
        assert!(
            !keeps_query(false, true),
            "a tab switch with params replaces them"
        );
        assert!(
            !keeps_query(true, false),
            "an empty query replaces a cached page's"
        );
    }

    #[test]
    fn new_logic_loads_a_page_with_the_params_it_has_by_then() {
        let mut state = entered();
        step(&mut state, PageLifecycleEvent::OnHide);
        switch_tab(&mut state, Some(2));
        PageInstance::reset_for_cold_restart(&mut state);
        state.bridge_ready = true;
        state.render_status = PageRenderStatus::Finished;
        let events = step(&mut state, PageLifecycleEvent::OnShow);
        let expected = [r#"onLoad {"item":2}"#, "onShow", "onReady"];
        assert_eq!(told(&events), expected);
    }

    #[test]
    fn lifecycle_cascade_waits_for_bridge_ready_before_on_load() {
        let mut state = test_page_state();
        let mut events = Vec::new();

        PageInstance::request_on_load(&mut state);
        state.render_status = PageRenderStatus::Started;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert!(events.is_empty());
        assert_eq!(state.entry, EntryPhase::LoadOwed);
        assert_ne!(state.entry, EntryPhase::Loaded);

        state.bridge_ready = true;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert_eq!(
            events,
            vec![(PageLifecycleEvent::OnLoad, Some("{}".to_string()))]
        );
        assert_ne!(state.entry, EntryPhase::LoadOwed);
        assert_eq!(state.entry, EntryPhase::Loaded);
    }

    #[test]
    fn lifecycle_cascade_allows_on_load_without_bridge_for_native_only_pages() {
        let mut state = test_page_state();
        let mut events = Vec::new();

        state.requires_bridge_ready = false;
        PageInstance::request_on_load(&mut state);
        state.render_status = PageRenderStatus::Started;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert_eq!(
            events,
            vec![(PageLifecycleEvent::OnLoad, Some("{}".to_string()))]
        );
        assert_ne!(state.entry, EntryPhase::LoadOwed);
        assert_eq!(state.entry, EntryPhase::Loaded);
    }

    #[test]
    fn lifecycle_cascade_orders_load_show_ready() {
        let mut state = test_page_state();
        let mut events = Vec::new();

        state.entry = EntryPhase::LoadOwed;
        state.bridge_ready = true;
        state.visibility = Visibility::ShowOwed;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert_eq!(
            events,
            vec![
                (PageLifecycleEvent::OnLoad, Some("{}".to_string())),
                (PageLifecycleEvent::OnShow, None),
                (PageLifecycleEvent::OnReady, None),
            ]
        );
        assert_ne!(state.entry, EntryPhase::LoadOwed);
        assert_eq!(state.entry, EntryPhase::Loaded);
        assert_eq!(state.visibility, Visibility::Shown);
        assert!(state.ready_dispatched);
    }

    #[test]
    fn reentering_a_cached_page_does_not_refire_ready_without_a_reload() {
        let mut state = test_page_state();
        state.bridge_ready = true;
        state.visibility = Visibility::ShowOwed;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::request_on_load(&mut state);
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut Vec::new());
        assert!(state.ready_dispatched);

        // Re-entry without a document reload: load and show repeat, ready does not.
        let mut events = Vec::new();
        state.visibility = Visibility::ShowOwed;
        PageInstance::request_on_load(&mut state);
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert_eq!(
            events,
            vec![
                (PageLifecycleEvent::OnLoad, Some("{}".to_string())),
                (PageLifecycleEvent::OnShow, None),
            ]
        );
    }

    #[test]
    fn a_reset_page_fires_ready_again_for_the_new_document() {
        let mut state = test_page_state();
        state.bridge_ready = true;
        state.visibility = Visibility::ShowOwed;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::request_on_load(&mut state);
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut Vec::new());

        // A reset reloads the document, so the next render is ready-worthy.
        PageInstance::reset_webview_lifecycle_state(&mut state);
        state.bridge_ready = true;
        state.visibility = Visibility::ShowOwed;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::request_on_load(&mut state);
        let mut events = Vec::new();
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert!(events.contains(&(PageLifecycleEvent::OnReady, None)));
    }

    #[test]
    fn a_torn_down_page_does_not_boot_from_a_stray_handshake() {
        let mut state = test_page_state();
        state.reset = PageReset::AwaitingEntry;
        state.entry = EntryPhase::Idle;

        // The bridge-ready auto-request is what boots surfaces and app-service
        // restarts; a torn-down page whose rebuild is racing the entry must
        // stay put instead of firing onLoad at nobody.
        assert!(!PageInstance::handshake_should_request_on_load(
            &state, false
        ));
        assert!(!PageInstance::handshake_should_request_on_load(
            &state, true
        ));

        // The real entry clears it and takes over.
        PageInstance::request_on_load(&mut state);
        assert_eq!(state.reset, PageReset::None);
        assert_eq!(state.entry, EntryPhase::LoadOwed);
    }

    #[test]
    fn handshake_does_not_boot_a_hidden_idle_page() {
        let state = test_page_state();
        assert_eq!(state.entry, EntryPhase::Idle);
        assert_eq!(state.visibility, Visibility::Hidden);
        assert!(!PageInstance::handshake_should_request_on_load(
            &state, false
        ));
    }

    #[test]
    fn handshake_boots_a_visible_or_isolated_idle_page() {
        let mut shown = test_page_state();
        shown.visibility = Visibility::ShowOwed;
        assert!(PageInstance::handshake_should_request_on_load(
            &shown, false
        ));

        let hidden_surface = test_page_state();
        assert!(PageInstance::handshake_should_request_on_load(
            &hidden_surface,
            true
        ));
    }

    #[test]
    fn hidden_warmup_defers_ready_until_shown() {
        let mut state = test_page_state();
        let mut events = Vec::new();

        state.bridge_ready = true;
        PageInstance::request_on_load(&mut state);
        state.render_status = PageRenderStatus::Finished;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert_eq!(
            events,
            vec![(PageLifecycleEvent::OnLoad, Some("{}".to_string()))]
        );
        assert!(!state.ready_dispatched);

        events.clear();
        state.visibility = Visibility::ShowOwed;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
        assert_eq!(
            events,
            vec![
                (PageLifecycleEvent::OnShow, None),
                (PageLifecycleEvent::OnReady, None),
            ]
        );
        assert!(state.ready_dispatched);
    }

    #[test]
    fn switch_tab_requests_on_load_only_for_a_fresh_entry() {
        assert!(PageInstance::switch_tab_should_request_on_load(
            EntryPhase::Idle
        ));
        assert!(!PageInstance::switch_tab_should_request_on_load(
            EntryPhase::LoadOwed
        ));
        assert!(!PageInstance::switch_tab_should_request_on_load(
            EntryPhase::Loaded
        ));
    }

    #[test]
    fn a_lifecycle_reset_unparks_the_document() {
        let mut state = test_page_state();
        state.parked = true;

        // Attaching a different WebView (or preparing for a service restart)
        // starts a fresh document story; stale parking must not swallow it.
        PageInstance::reset_webview_lifecycle_state(&mut state);
        assert!(!state.parked);
    }

    #[test]
    fn unload_cancels_a_pending_entry_but_not_a_delivered_one() {
        let mut owed = test_page_state();
        owed.entry = EntryPhase::LoadOwed;
        PageInstance::collect_hidden_or_unloaded_lifecycle_event(
            &mut owed,
            PageLifecycleEvent::OnUnload,
            &mut Vec::new(),
        );
        assert_eq!(owed.entry, EntryPhase::Idle);

        // A delivered entry stays delivered, so a reused instance does not
        // re-request `onLoad` off the back of its existing bridge.
        let mut delivered = test_page_state();
        delivered.entry = EntryPhase::Loaded;
        PageInstance::collect_hidden_or_unloaded_lifecycle_event(
            &mut delivered,
            PageLifecycleEvent::OnUnload,
            &mut Vec::new(),
        );
        assert_eq!(delivered.entry, EntryPhase::Loaded);
    }

    #[test]
    fn a_hide_before_load_cancels_the_pending_show_without_a_hook() {
        use PageLifecycleEvent::*;
        let mut state = test_page_state();
        state.render_status = PageRenderStatus::Started;
        assert!(step(&mut state, OnHide).is_empty());
        assert!(step(&mut state, OnLoad).is_empty());
        assert!(step(&mut state, OnShow).is_empty());
        assert!(step(&mut state, OnHide).is_empty());
        state.bridge_ready = true;
        assert_eq!(told(&step(&mut state, OnReady)), [r#"onLoad {}"#]);
        assert_eq!(told(&step(&mut state, OnShow)), ["onShow"]);
        assert_eq!(told(&step(&mut state, OnHide)), ["onHide"]);
        assert!(step(&mut state, OnHide).is_empty());
        assert_eq!(told(&step(&mut state, OnUnload)), ["onUnload"]);
        assert!(step(&mut state, OnHide).is_empty());
    }

    #[test]
    fn hiding_a_shown_page_owes_on_show_again_on_re_entry() {
        let mut state = test_page_state();
        state.bridge_ready = true;
        state.visibility = Visibility::ShowOwed;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::request_on_load(&mut state);
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut Vec::new());
        assert_eq!(state.visibility, Visibility::Shown);

        let mut events = Vec::new();
        PageInstance::collect_hidden_or_unloaded_lifecycle_event(
            &mut state,
            PageLifecycleEvent::OnHide,
            &mut events,
        );
        assert_eq!(state.visibility, Visibility::Hidden);

        // Becoming visible again owes another onShow, with no second onLoad:
        // the entry never ended.
        state.visibility = Visibility::ShowOwed;
        let mut events = Vec::new();
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
        assert_eq!(events, vec![(PageLifecycleEvent::OnShow, None)]);
    }

    #[test]
    fn reset_webview_lifecycle_state_does_not_keep_stale_hidden_show_request() {
        let mut state = test_page_state();
        state.event = Some(PageLifecycleEvent::OnHide);
        state.visibility = Visibility::ShowOwed;
        state.entry = EntryPhase::LoadOwed;
        state.bridge_ready = true;
        state.entry = EntryPhase::Loaded;
        state.visibility = Visibility::Shown;
        state.ready_dispatched = true;
        state.render_status = PageRenderStatus::Finished;

        PageInstance::reset_webview_lifecycle_state(&mut state);

        assert_eq!(state.visibility, Visibility::Hidden);
        assert_ne!(state.entry, EntryPhase::LoadOwed);
        assert!(!state.bridge_ready);
        assert_ne!(state.entry, EntryPhase::Loaded);
        assert_ne!(state.visibility, Visibility::Shown);
        assert!(!state.ready_dispatched);
        assert_eq!(state.render_status, PageRenderStatus::Unstarted);
    }

    /// Cold restart while the entered page is hidden — a covering tab, an
    /// inactive window. The new Logic loads it at once and shows it, with
    /// `onReady`, when the page is next shown.
    #[test]
    fn cold_restart_reloads_a_hidden_entered_page_and_readies_it_on_show() {
        let mut state = test_page_state();
        state.entry = EntryPhase::Loaded;
        state.event = Some(PageLifecycleEvent::OnHide);
        state.bridge_ready = true;
        state.ready_dispatched = true;
        state.render_status = PageRenderStatus::Finished;

        PageInstance::reset_for_cold_restart(&mut state);
        assert_eq!(state.entry, EntryPhase::LoadOwed);
        assert_eq!(state.visibility, Visibility::Hidden);

        // The reloaded document comes up while still hidden.
        let mut events = Vec::new();
        state.bridge_ready = true;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
        assert_eq!(
            events,
            vec![(PageLifecycleEvent::OnLoad, Some("{}".to_string()))]
        );

        // Shown again: the cascade a dispatched OnShow runs.
        let mut events = Vec::new();
        state.visibility = Visibility::ShowOwed;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
        assert_eq!(
            events,
            vec![
                (PageLifecycleEvent::OnShow, None),
                (PageLifecycleEvent::OnReady, None)
            ]
        );
        assert!(state.ready_dispatched);
    }

    /// Behind another tab a GPU page presents nothing, so a reload may not wait for its frame.
    #[test]
    fn a_hidden_gpu_page_has_reloaded_once_its_new_logic_loaded_it() {
        let reloaded = |renderer, logic| {
            let mut state = test_page_state();
            state.renderer = renderer;
            state.requires_bridge_ready = logic;
            state.entry = EntryPhase::Loaded;
            state.event = Some(PageLifecycleEvent::OnHide);
            state.render_status = PageRenderStatus::Finished;
            PageInstance::reset_for_cold_restart(&mut state);
            let at_once = PageInstance::is_loaded_while_hidden(&state);
            state.render_status = PageRenderStatus::Started;
            state.bridge_ready = logic;
            PageInstance::collect_ready_lifecycle_events(&mut state, &mut Vec::new());
            (at_once, PageInstance::is_loaded_while_hidden(&state))
        };
        assert_eq!(reloaded(PageRenderer::Gpu, true), (false, true));
        assert_eq!(reloaded(PageRenderer::Gpu, false), (true, true));
        // A document finishes hidden too, and is waited for.
        assert_eq!(reloaded(PageRenderer::Webview, true), (false, false));
    }

    /// Cold restart while a page is on screen but its first entry is still in flight: shown
    /// to the container, `onLoad` and `onShow` not yet delivered. The new Logic still owes it
    /// both, and `onReady` once it renders.
    #[test]
    fn cold_restart_during_a_first_entry_still_shows_and_readies_the_page() {
        let mut state = test_page_state();
        state.entry = EntryPhase::LoadOwed;
        state.visibility = Visibility::ShowOwed;

        PageInstance::reset_for_cold_restart(&mut state);
        assert_eq!(state.entry, EntryPhase::LoadOwed);
        assert_eq!(state.visibility, Visibility::ShowOwed);

        let mut events = Vec::new();
        state.bridge_ready = true;
        state.render_status = PageRenderStatus::Finished;
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);
        assert_eq!(
            events,
            vec![
                (PageLifecycleEvent::OnLoad, Some("{}".to_string())),
                (PageLifecycleEvent::OnShow, None),
                (PageLifecycleEvent::OnReady, None)
            ]
        );
    }

    #[test]
    fn cold_restart_leaves_unentered_and_unloaded_pages_idle() {
        // A preloaded tab never entered.
        let mut preloaded = test_page_state();
        PageInstance::reset_for_cold_restart(&mut preloaded);
        assert_eq!(preloaded.entry, EntryPhase::Idle);

        // A page that left keeps its delivered entry but owes nothing.
        let mut unloaded = test_page_state();
        unloaded.entry = EntryPhase::Loaded;
        unloaded.event = Some(PageLifecycleEvent::OnUnload);
        PageInstance::reset_for_cold_restart(&mut unloaded);
        assert_eq!(unloaded.entry, EntryPhase::Idle);

        // A page awaiting its reset is rebuilt by its next entry.
        let mut resetting = test_page_state();
        resetting.entry = EntryPhase::Loaded;
        resetting.reset = PageReset::Pending;
        PageInstance::reset_for_cold_restart(&mut resetting);
        assert_eq!(resetting.entry, EntryPhase::Idle);
    }

    #[test]
    fn reset_webview_lifecycle_state_preserves_current_visible_intent() {
        let mut state = test_page_state();
        state.event = Some(PageLifecycleEvent::OnShow);

        PageInstance::reset_webview_lifecycle_state(&mut state);

        assert_ne!(state.visibility, Visibility::Hidden);
    }

    #[test]
    fn on_unload_preserves_bridge_ready_for_reusable_page_instance() {
        let mut state = test_page_state();
        let mut events = Vec::new();

        state.visibility = Visibility::ShowOwed;
        state.entry = EntryPhase::LoadOwed;
        state.bridge_ready = true;

        PageInstance::collect_hidden_or_unloaded_lifecycle_event(
            &mut state,
            PageLifecycleEvent::OnUnload,
            &mut events,
        );

        assert_eq!(events, vec![(PageLifecycleEvent::OnUnload, None)]);
        assert_eq!(state.visibility, Visibility::Hidden);
        assert_ne!(state.entry, EntryPhase::LoadOwed);
        assert!(state.bridge_ready);
    }

    #[test]
    fn only_on_unload_cancels_page_bridge_work() {
        assert!(!PageInstance::lifecycle_cancels_bridge_work(
            PageLifecycleEvent::OnHide
        ));
        assert!(PageInstance::lifecycle_cancels_bridge_work(
            PageLifecycleEvent::OnUnload
        ));
    }

    #[test]
    fn attach_reset_boundary_only_resets_real_replacement() {
        assert!(!PageInstance::should_reset_lifecycle_on_attach(None));
        assert!(!PageInstance::should_reset_lifecycle_on_attach(Some(true)));
        assert!(PageInstance::should_reset_lifecycle_on_attach(Some(false)));
    }

    #[test]
    fn first_attach_must_not_drop_bridge_ready_load_request() {
        let mut state = test_page_state();
        let mut events = Vec::new();

        state.bridge_ready = true;
        PageInstance::request_on_load(&mut state);
        state.render_status = PageRenderStatus::Started;

        // First None -> Some attach must not reset; otherwise this state would
        // lose bridge_ready/load_requested before render-start can complete onLoad.
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert_eq!(
            events,
            vec![(PageLifecycleEvent::OnLoad, Some("{}".to_string()))]
        );
        assert_eq!(state.entry, EntryPhase::Loaded);
    }

    #[test]
    fn first_attach_must_not_drop_pending_show_request() {
        let mut state = test_page_state();
        let mut events = Vec::new();

        state.visibility = Visibility::ShowOwed;
        state.bridge_ready = true;
        PageInstance::request_on_load(&mut state);
        state.render_status = PageRenderStatus::Started;

        // OnShow can arrive before onLoad; first attach must preserve that
        // intent so onShow is emitted immediately after onLoad.
        PageInstance::collect_ready_lifecycle_events(&mut state, &mut events);

        assert_eq!(
            events,
            vec![
                (PageLifecycleEvent::OnLoad, Some("{}".to_string())),
                (PageLifecycleEvent::OnShow, None),
            ]
        );
        assert_eq!(state.entry, EntryPhase::Loaded);
        assert_eq!(state.visibility, Visibility::Shown);
    }
}
