//! `<webview>` scene tracking: stable per-session `wv-<n>` ids, readiness tracking so a
//! placeholder `surface` fill shows until the live native WebView has painted (no black box),
//! and mounted geometry published to platform adapters on each presented frame.
use crate::scene::node::ClipSnapshot;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

static EPOCH: AtomicU64 = AtomicU64::new(0);
static READY: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// What the box of a `<webview>` shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebViewStatus {
    /// Nothing yet: the first document is on its way, or another try after `Failed`.
    Pending,
    /// A document, also while it goes on to another.
    Done,
    /// Nothing: the last load failed, or the page's process ended.
    Failed,
    /// The web flow has ended.
    Closed,
}

/// What a `<webview>` shows at one moment, as its page may know it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebViewReport {
    /// Reports may arrive out of order; of two, the higher one is the newer. 0 counts as newest.
    pub sequence: u64,
    /// The `src` the report is about.
    pub src: String,
    pub status: WebViewStatus,
    /// A top-level load is under way.
    pub loading: bool,
    /// Of the document on screen; empty for a packaged file and while it is not known.
    pub host: String,
    pub can_go_back: bool,
    pub url: String,
    pub title: String,
    /// Set exactly while `status` is `Failed`.
    pub error: Option<(WebViewFailure, String)>,
}

impl WebViewReport {
    /// A box nothing can be shown in.
    pub fn failed(
        src: impl Into<String>,
        failure: WebViewFailure,
        message: impl Into<String>,
    ) -> Self {
        Self {
            sequence: 0,
            src: src.into(),
            status: WebViewStatus::Failed,
            loading: false,
            host: String::new(),
            can_go_back: false,
            url: String::new(),
            title: String::new(),
            error: Some((failure, message.into())),
        }
    }

    /// The event the page's runtime turns into the fields of `useWebView()`.
    pub(crate) fn event(&self) -> serde_json::Value {
        let error = self
            .error
            .as_ref()
            .map(|(failure, message)| failure.event(message.as_str()));
        serde_json::json!({
            "type": "state",
            "src": self.src,
            "status": match self.status {
                WebViewStatus::Pending => "pending",
                WebViewStatus::Done => "done",
                WebViewStatus::Failed => "failed",
                WebViewStatus::Closed => "closed",
            },
            "loading": self.loading,
            "host": self.host,
            "canGoBack": self.can_go_back,
            "url": self.url,
            "title": self.title,
            "error": error,
        })
    }
}

/// What a page asks of the document in a `<webview>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebViewCommand {
    /// Load what failed again, or the document shown.
    Reload,
    GoBack,
}

/// Inbound event from a live embedded WebView to its [`crate::session::host::ViewHost`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebViewInbound {
    /// The box shows the native view exactly while this says `Done`.
    State(WebViewReport),
    /// A document finished loading, or went on in place.
    Load {
        url: String,
        title: String,
    },
    Message {
        json: String,
        origin: String,
        queued: bool,
    },
    Blocked {
        url: String,
    },
    Error {
        failure: WebViewFailure,
        message: String,
    },
    Fullscreen(bool),
}

/// Why a `<webview>` failed: what its `onError` hears as an `LxError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebViewFailure {
    /// A source the page may not load: a refused scheme or an unresolvable file.
    Source,
    /// A host outside the lxapp's granted domains.
    NotGranted,
    Network,
    Crashed,
    /// The address answered with a download.
    Download,
    /// The address leads to another app.
    OpensApp,
    /// No WebView in this build, or no GPU composition for one.
    Unsupported,
    /// Past the queued-message limit; the oldest was dropped.
    MessageDropped,
}

impl WebViewFailure {
    /// The message of an [`Unsupported`](Self::Unsupported) on a page the CPU draws.
    pub const NO_COMPOSITION: &'static str = if cfg!(feature = "gpu") {
        "GPU composition is unavailable on this device"
    } else {
        "this app was built without the GPU renderer, which shows a <webview>"
    };

    pub fn code(self) -> &'static str {
        match self {
            Self::Source => "E_INVALID_ARG",
            Self::NotGranted => "E_PERMISSION_DENIED",
            Self::Network => "E_NETWORK",
            Self::Crashed => "E_INVALID_STATE",
            Self::Download | Self::OpensApp | Self::Unsupported => "E_NOT_SUPPORTED",
            Self::MessageDropped => "E_QUOTA",
        }
    }

    /// The registered `reason`, where the code alone does not say what to do.
    pub fn reason(self) -> Option<&'static str> {
        match self {
            Self::Source => Some("sourceInvalid"),
            Self::NotGranted => Some("sourceNotGranted"),
            Self::Network => None,
            Self::Download => Some("sourceIsDownload"),
            Self::OpensApp => Some("sourceOpensApp"),
            Self::Crashed => Some("webviewCrashed"),
            Self::Unsupported => Some("webviewUnsupported"),
            Self::MessageDropped => Some("messageBacklogFull"),
        }
    }

    /// Whether a reload can help while nobody changes anything: the load may succeed now, or the
    /// person still wants the other app.
    fn recoverable(self) -> bool {
        match self {
            Self::Network | Self::Crashed | Self::OpensApp => true,
            Self::Source
            | Self::NotGranted
            | Self::Download
            | Self::Unsupported
            | Self::MessageDropped => false,
        }
    }

    /// The lifecycle event the page's runtime turns into `onError`.
    pub fn event(self, message: impl Into<String>) -> serde_json::Value {
        let mut event = serde_json::json!({
            "type": "error",
            "code": self.code(),
            "message": message.into(),
            "recoverable": self.recoverable(),
        });
        if let Some(reason) = self.reason() {
            event["reason"] = reason.into();
        }
        event
    }
}

/// Bumped whenever any `<webview>` flips its ready state, invalidating cached GPU scenes.
pub fn epoch() -> u64 {
    EPOCH.load(Ordering::Relaxed)
}

pub fn make_key(scope: u64, web_id: &str) -> String {
    format!("{scope}/{web_id}")
}

/// NUL first: no source a page gives may hold one, so a page cannot draw the picture into a
/// canvas and read the document back.
const PICTURE: &str = "\0webview-picture:";

/// The image source a `<webview>`'s last picture is bound under, drawn in its place while the
/// live view cannot show (motion, opacity, masks, blur) and in captures.
pub fn picture_src(key: &str) -> String {
    format!("{PICTURE}{key}")
}

pub(crate) fn is_picture_src(src: &str) -> bool {
    src.starts_with(PICTURE)
}

/// Marks `<webview>` `(scope, web_id)` ready (or not ready) for hole-punch composition.
/// Returns `true` when the state changed.
pub fn set_ready(scope: u64, web_id: &str, ready: bool) -> bool {
    let key = make_key(scope, web_id);
    let mut set = READY.lock().unwrap_or_else(|p| p.into_inner());
    let changed = if ready {
        set.insert(key)
    } else {
        set.remove(&key)
    };
    if changed {
        EPOCH.fetch_add(1, Ordering::Relaxed);
    }
    changed
}

pub fn is_ready_key(key: &str) -> bool {
    READY
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .contains(key)
}

pub fn forget_one(scope: u64, web_id: &str) {
    let _ = set_ready(scope, web_id, false);
    crate::renderer::video_forget_key(&make_key(scope, web_id));
}

pub fn forget_scope(scope: u64) {
    let prefix = format!("{scope}/");
    let mut set = READY.lock().unwrap_or_else(|p| p.into_inner());
    let before = set.len();
    set.retain(|entry| !entry.starts_with(&prefix));
    if set.len() != before {
        EPOCH.fetch_add(1, Ordering::Relaxed);
    }
}

/// Per-node `<webview>` metadata carried on `NodeSnapshot`.
#[derive(Clone, Debug, PartialEq)]
pub struct WebViewNode {
    pub scope: u64,
    pub web_id: String,
    pub src: String,
    /// `true` on the topmost visible `<webview>` node of this `webSession` (the one owning the live native view).
    pub active: bool,
    /// `true` when this `<webview>` sits inside an open `<dialog>` or popover top layer.
    pub in_top_layer: bool,
    pub degraded: bool,
    pub on_event: Option<u64>,
    /// The page handles its own drags: one starting on it never passes to the View page.
    pub handles_drags: bool,
    /// The page hears that a load failed: by `onError`, or by its handle.
    pub heard: bool,
    /// The View page's appearance, which the web page's `prefers-color-scheme` follows.
    pub dark: bool,
    /// The content box's own size, before any transform scales it.
    pub size: [f32; 2],
}

/// Mounted `<webview>` geometry and state delivered to [`crate::platform::HostEvents::sync_webviews`].
#[derive(Clone, Debug, PartialEq)]
pub struct WebViewMount {
    pub scope: u64,
    pub web_id: String,
    pub src: String,
    pub in_top_layer: bool,
    pub degraded: bool,
    pub accessibility_hidden: bool,
    pub handles_drags: bool,
    /// The page hears that a load failed: by `onError`, or by its handle.
    pub heard: bool,
    /// The View page's appearance, which the web page's `prefers-color-scheme` follows.
    pub dark: bool,
    /// Inner content box `[x, y, width, height]` in logical surface coordinates.
    pub bounds: [f32; 4],
    /// The content box's own size: a scale in motion changes `bounds`, not the page's layout.
    pub size: [f32; 2],
    /// Intersection of `bounds` with ancestor scroll/viewport clips.
    pub visible_bounds: [f32; 4],
    pub clips: Vec<ClipSnapshot>,
    pub radius: f32,
    pub radii: Option<[[f32; 2]; 4]>,
    /// Holes of `<webview>`s painted later that overlap this one: the native view is masked out
    /// there, since native views do not stack in paint order.
    pub occluders: Vec<ClipSnapshot>,
}

/// Fills each mount's `occluders` from the live, ready mounts painted after it; `mounts` is in
/// paint order.
pub fn occlude(mounts: &mut [WebViewMount]) {
    let shapes: Vec<Option<ClipSnapshot>> = mounts
        .iter()
        .map(|mount| {
            let [_, _, w, h] = mount.visible_bounds;
            let live = !mount.degraded
                && w > 0.0
                && h > 0.0
                && is_ready_key(&make_key(mount.scope, &mount.web_id));
            // Clipped by an ancestor, the hole's corners are the clip's: the visible box is the
            // nearest shape a mask can take.
            let whole = mount.visible_bounds == mount.bounds;
            live.then_some(ClipSnapshot {
                bounds: mount.visible_bounds,
                radius: if whole { mount.radius } else { 0.0 },
                radii: if whole { mount.radii } else { None },
                transform: None,
            })
        })
        .collect();
    for (index, mount) in mounts.iter_mut().enumerate() {
        mount.occluders = shapes[index + 1..]
            .iter()
            .flatten()
            .filter(|shape| overlaps(shape.bounds, mount.visible_bounds))
            .cloned()
            .collect();
    }
}

fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Extracts [`WebViewMount`] geometry from an active `<webview>` node.
pub fn mount_of(node: &crate::scene::node::NodeSnapshot) -> Option<WebViewMount> {
    let wv = node.webview.as_ref().filter(|wv| wv.active)?;
    let (bounds, radius, radii) = match node.content_clip {
        Some(clip) => (clip.bounds, clip.radius, clip.radii),
        None => (node.bounds, node.radius, node.radii),
    };
    let visible_bounds = if node.visible_bounds[2] <= 0.0 || node.visible_bounds[3] <= 0.0 {
        [bounds[0], bounds[1], 0.0, 0.0]
    } else {
        let left = bounds[0].max(node.visible_bounds[0]);
        let top = bounds[1].max(node.visible_bounds[1]);
        let right = (bounds[0] + bounds[2]).min(node.visible_bounds[0] + node.visible_bounds[2]);
        let bottom = (bounds[1] + bounds[3]).min(node.visible_bounds[1] + node.visible_bounds[3]);
        [left, top, (right - left).max(0.0), (bottom - top).max(0.0)]
    };
    Some(WebViewMount {
        scope: wv.scope,
        web_id: wv.web_id.clone(),
        src: wv.src.clone(),
        in_top_layer: wv.in_top_layer,
        degraded: wv.degraded,
        accessibility_hidden: node.accessibility_hidden.unwrap_or(false)
            || wv.degraded
            || !is_ready_key(&make_key(wv.scope, &wv.web_id)),
        handles_drags: wv.handles_drags,
        heard: wv.heard,
        dark: wv.dark,
        bounds,
        size: wv.size,
        visible_bounds,
        clips: node.clips.clone(),
        radius,
        radii,
        occluders: Vec::new(),
    })
}

/// Per-renderer `<webview>` id table keyed by `webSession` (`"name:<n>"` or `"el:<id>"`):
/// keeps `wv-<n>` stable across inline boxes and `<dialog>` / sheet handoffs while issuing a
/// fresh id if a session leaves the page and later remounts.
pub(crate) struct WebViews {
    scope: u64,
    next: u64,
    ids: HashMap<String, String>,
}

impl WebViews {
    pub(crate) fn new(scope: u64) -> Self {
        Self {
            scope,
            next: 1,
            ids: HashMap::new(),
        }
    }

    pub(crate) fn scope(&self) -> u64 {
        self.scope
    }

    pub(crate) fn shown(&self, session: &str) -> Option<&str> {
        self.ids.get(session).map(String::as_str)
    }

    pub(crate) fn id_for(&mut self, session: &str) -> String {
        if let Some(existing) = self.ids.get(session) {
            return existing.clone();
        }
        let id = format!("wv-{}", self.next);
        self.next += 1;
        self.ids.insert(session.to_owned(), id.clone());
        id
    }

    pub(crate) fn retain_live(&mut self, live: &HashSet<String>) {
        let scope = self.scope;
        self.ids.retain(|session, web_id| {
            let keep = live.contains(session);
            if !keep {
                forget_one(scope, web_id);
            }
            keep
        });
    }

    pub(crate) fn clear(&mut self) {
        self.ids.clear();
        forget_scope(self.scope);
    }
}

impl Drop for WebViews {
    fn drop(&mut self) {
        forget_scope(self.scope);
    }
}
