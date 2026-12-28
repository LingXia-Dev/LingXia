//! In-process telemetry hub for the Runner Inspector.
//!
//! Captures all-level logs from [`lingxia_log::LogManager`] synchronously from
//! Runner startup (so opening the Inspector late still replays early `onLaunch`
//! `Info`/`Debug` console output) and unifies Logic network traffic (real HTTP,
//! `Rong.SSE`, `lx.transfer`, and mocked/scenario-routed calls) with GPU View
//! `fetch()` lifecycle observations.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use lxapp::host::{ViewFetchObservation, ViewFetchOrigin};
use regex::RegexBuilder;
use serde_json::{Value, json};
use std::cmp::Ordering as CmpOrdering;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once, OnceLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_LOGS: usize = 5_000;
pub const MAX_REQUESTS: usize = 1_000;
pub const INSPECTOR_APPID: &str = "lingxia:inspector";
const MAX_PREVIEW_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_TOTAL_IMAGE_BYTES: usize = 32 * 1024 * 1024;
/// Request and response bodies and stream events kept across all rows.
const MAX_TOTAL_BODY_BYTES: usize = 64 * 1024 * 1024;
const REDACTED: &str = "***";

const SECRET_NAMES: [&str; 15] = [
    "token",
    "accesstoken",
    "refreshtoken",
    "idtoken",
    "apikey",
    "secret",
    "clientsecret",
    "password",
    "authorization",
    "proxyauthorization",
    "session",
    "sessionid",
    "cookie",
    "setcookie",
    "xapikey",
];
const SECRET_PARAMS: [&str; 3] = ["signature", "sig", "auth"];

static JWT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]*").expect("JWT regex")
});
static BEARER_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\b(bearer)\s+[A-Za-z0-9._~+/=-]+").expect("Bearer regex")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogSource {
    View,
    Logic,
    Native,
}

impl LogSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Logic => "logic",
            Self::Native => "native",
        }
    }
}

#[derive(Debug, Clone)]
pub enum LogEnrichment {
    Plain,
    Stack {
        headline: String,
        stack: String,
        frame_count: usize,
        top_frame: Option<String>,
    },
    Json {
        prefix: Option<String>,
        value: Value,
        summary: String,
    },
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub id: u64,
    pub time_ms: u64,
    pub time_label: String,
    pub source: LogSource,
    pub level: String,
    pub tag: String,
    pub appid: Option<String>,
    pub path: Option<String>,
    pub target: Option<String>,
    pub message: String,
    pub enrichment: LogEnrichment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkSource {
    View,
    Logic,
}

impl NetworkSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Logic => "logic",
        }
    }
}

#[derive(Debug, Clone)]
pub struct NetworkEntry {
    pub id: String,
    pub seq: u64,
    pub source: NetworkSource,
    pub origin: String,
    pub kind: String,
    pub owner: Option<String>,
    pub page_path: Option<String>,
    pub method: String,
    pub url: String,
    pub host: String,
    pub path_display: String,
    pub started_ms: u64,
    pub time_label: String,
    pub status: Option<u16>,
    pub http_version: Option<String>,
    pub outcome: String,
    pub error: Option<String>,
    pub dns_ms: Option<f64>,
    pub connect_ms: Option<f64>,
    pub tls_ms: Option<f64>,
    pub connection_reused: bool,
    pub remote_addr: Option<String>,
    pub request_sent_ms: Option<f64>,
    pub ttfb_ms: Option<f64>,
    pub duration_ms: Option<f64>,
    pub request_bytes: u64,
    pub response_bytes: u64,
    pub request_headers: Vec<(String, String)>,
    pub response_headers: Vec<(String, String)>,
    pub query_params: Vec<(String, String)>,
    pub request_body: Option<Body>,
    pub request_body_truncated: bool,
    pub response_body: Option<Body>,
    pub response_body_truncated: bool,
    pub response_decoded: Option<String>,
    pub content_type: Option<String>,
    pub events: Vec<Value>,
    pub body_note: Option<String>,
    /// Decodable image response bytes (PNG/JPEG/WebP/GIF/SVG, <= 2 MiB) for inline `<image>` preview.
    pub response_image: Option<Arc<Vec<u8>>>,
    pub image_mime: Option<String>,
    /// Kept once the request ended, when it was seen whole.
    pub exact: Option<ExactRequest>,
}

/// A request as it went out, credentials included, to send it again. The page never gets it.
#[derive(Clone)]
pub struct ExactRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// What the Inspector shows of the body has secrets masked.
    pub body_masked: bool,
}

impl std::fmt::Debug for ExactRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExactRequest")
    }
}

impl ExactRequest {
    fn from_event(event: &Value) -> Option<Self> {
        let exact = event.get("exact")?;
        Some(Self {
            url: exact.get("url")?.as_str()?.to_string(),
            headers: parse_headers(exact.get("headers")),
            body: BASE64.decode(exact.get("body")?.as_str()?).ok()?,
            body_masked: exact.get("bodyMasked")?.as_bool()?,
        })
    }
}

/// A body as the Inspector shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// JSON as its value, other text as a string, secrets masked.
    Shown(Value),
    Binary {
        bytes: usize,
        content_type: Option<String>,
    },
    /// Why there is nothing to show.
    Omitted(String),
}

impl Body {
    /// An event's `field`, where `{ base64 }` and `{ omitted }` stand for what JSON cannot
    /// carry, unless `<field>Literal` marks them as the app's own JSON.
    fn from_event(event: &Value, field: &str) -> Option<Self> {
        let value = event.get(field)?;
        if let Some(base64) = event_base64(event, field) {
            return Some(Self::Binary {
                bytes: base64.trim_end_matches('=').len() * 3 / 4,
                content_type: None,
            });
        }
        Some(match stand_in(event, field, "omitted") {
            Some(reason) => Self::Omitted(reason.to_string()),
            None => Self::Shown(value.clone()),
        })
    }

    pub fn shown(&self) -> Option<&Value> {
        match self {
            Self::Shown(value) => Some(value),
            _ => None,
        }
    }

    /// Its value, when it is JSON with fields or items.
    fn json(&self) -> Option<&Value> {
        self.shown()
            .filter(|value| value.is_object() || value.is_array())
    }

    fn note(&self) -> Option<String> {
        match self {
            Self::Shown(_) => None,
            Self::Binary {
                bytes,
                content_type,
            } => {
                let size = format_bytes(*bytes as u64);
                Some(match content_type {
                    Some(kind) => format!("[Binary payload: {size} ({kind})]"),
                    None => format!("[Binary payload: {size}]"),
                })
            }
            Self::Omitted(reason) => Some(format!("[Body omitted: {reason}]")),
        }
    }

    pub fn pretty(&self) -> String {
        match self {
            Self::Shown(Value::String(text)) => text.clone(),
            Self::Shown(value) => {
                serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
            }
            _ => self.note().unwrap_or_default(),
        }
    }

    pub fn raw(&self) -> String {
        match self {
            Self::Shown(Value::String(text)) => text.clone(),
            Self::Shown(value) => value.to_string(),
            _ => self.note().unwrap_or_default(),
        }
    }

    fn cost(&self) -> usize {
        self.shown().map_or(0, value_cost)
    }
}

/// `event[field]` when it is the stand-in `{ <name>: "..." }`.
fn stand_in<'a>(event: &'a Value, field: &str, name: &str) -> Option<&'a str> {
    if event.get(format!("{field}Literal")).is_some() {
        return None;
    }
    let fields = event.get(field)?.as_object()?;
    (fields.len() == 1).then(|| fields.get(name)?.as_str())?
}

fn event_base64<'a>(event: &'a Value, field: &str) -> Option<&'a str> {
    stand_in(event, field, "base64")
}

#[derive(Debug, Clone)]
pub struct NetFilter {
    pub source: String,
    pub status: String,
    pub query: String,
    pub search_bodies: bool,
    pub sort_by: String,
    pub sort_dir: String,
}

impl Default for NetFilter {
    fn default() -> Self {
        Self {
            source: "all".into(),
            status: "all".into(),
            query: String::new(),
            search_bodies: false,
            sort_by: "seq".into(),
            sort_dir: "asc".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogFilter {
    pub source: String,
    pub app: String,
    pub levels: Vec<String>,
    pub query: String,
    pub regex: bool,
    pub collapse_dups: bool,
}

impl LogFilter {
    fn all_levels() -> Vec<String> {
        ["error", "warn", "info", "debug", "verbose"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    pub(super) fn toggle_level(&mut self, level: &str) {
        let all = Self::all_levels();
        if !all.iter().any(|item| item == level) {
            return;
        }
        if self.levels.len() == all.len() {
            self.levels.clear();
        }
        if let Some(index) = self.levels.iter().position(|item| item == level) {
            self.levels.remove(index);
            if self.levels.is_empty() {
                self.levels = all;
            }
        } else {
            self.levels.push(level.to_owned());
        }
    }
}

impl Default for LogFilter {
    fn default() -> Self {
        Self {
            source: "all".into(),
            app: "all".into(),
            levels: Self::all_levels(),
            query: String::new(),
            regex: false,
            collapse_dups: true,
        }
    }
}

/// Workspace UI preferences remembered across closing and reopening the Inspector window.
#[derive(Debug, Clone)]
pub struct UiPrefs {
    pub tab: String,
    pub net_filter: NetFilter,
    pub log_filter: LogFilter,
    pub detail_tab: String,
    pub payload_mode: String,
    pub response_mode: String,
    pub split_ratio: f64,
    pub auto_scroll: bool,
    /// Restart the lxapp after each change on the Mock tab.
    pub mock_restart: bool,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            tab: "network".into(),
            net_filter: NetFilter::default(),
            log_filter: LogFilter::default(),
            detail_tab: "headers".into(),
            payload_mode: "pretty".into(),
            response_mode: "pretty".into(),
            split_ratio: 0.48,
            auto_scroll: true,
            mock_restart: false,
        }
    }
}

/// What two consecutive log lines share to collapse into one row.
type LogKey = (
    LogSource,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
);

pub type ChangeListener = Arc<dyn Fn() + Send + Sync>;

struct Inner {
    logs: VecDeque<LogEntry>,
    requests: VecDeque<NetworkEntry>,
    reading: Option<String>,
    /// Index from `NetworkEntry::id` to current position in `requests`.
    request_index: HashMap<String, usize>,
    /// Approximate body bytes each request holds, and their sum.
    body_costs: HashMap<String, usize>,
    body_total: usize,
    /// Requests cleared while in flight: their end must not bring the row back.
    cleared_in_flight: HashSet<String>,
    next_log_id: u64,
    next_net_seq: u64,
    listeners: Vec<Weak<dyn Fn() + Send + Sync>>,
}

impl Inner {
    fn new() -> Self {
        Self {
            logs: VecDeque::with_capacity(512),
            requests: VecDeque::with_capacity(256),
            reading: None,
            request_index: HashMap::new(),
            body_costs: HashMap::new(),
            body_total: 0,
            cleared_in_flight: HashSet::new(),
            next_log_id: 1,
            next_net_seq: 1,
            listeners: Vec::new(),
        }
    }

    fn rebuild_request_index(&mut self) {
        self.request_index.clear();
        for (idx, req) in self.requests.iter().enumerate() {
            self.request_index.insert(req.id.clone(), idx);
        }
    }

    fn clear_requests(&mut self) {
        for req in self.requests.drain(..) {
            if req.outcome == "inFlight" {
                self.cleared_in_flight.insert(req.id);
            }
        }
        self.request_index.clear();
        self.reading = None;
        self.body_costs.clear();
        self.body_total = 0;
    }

    /// Recounts the bodies of the request at `idx`, then drops the oldest others' past the budget.
    fn charge_bodies(&mut self, idx: usize) {
        let Some(req) = self.requests.get(idx) else {
            return;
        };
        let (id, cost) = (req.id.clone(), body_cost(req));
        self.set_body_cost(id, cost);
        self.enforce_body_budget(idx);
    }

    fn set_body_cost(&mut self, id: String, cost: usize) {
        let old = self.body_costs.insert(id, cost).unwrap_or(0);
        self.body_total = self.body_total.saturating_sub(old) + cost;
    }

    fn enforce_body_budget(&mut self, keep_idx: usize) {
        if self.body_total <= MAX_TOTAL_BODY_BYTES {
            return;
        }
        for (idx, req) in self.requests.iter_mut().enumerate() {
            if self.body_total <= MAX_TOTAL_BODY_BYTES {
                break;
            }
            if idx == keep_idx || self.reading.as_ref() == Some(&req.id) {
                continue;
            }
            let Some(cost) = self.body_costs.get_mut(&req.id).filter(|cost| **cost > 0) else {
                continue;
            };
            self.body_total = self.body_total.saturating_sub(std::mem::take(cost));
            req.request_body = None;
            req.response_body = None;
            req.response_decoded = None;
            req.exact = None;
            req.events = Vec::new();
            req.body_note =
                Some("Bodies dropped to stay within the Inspector's memory budget".into());
        }
    }

    fn enforce_image_budget(&mut self, keep_idx: Option<usize>) {
        let mut total: usize = self
            .requests
            .iter()
            .filter_map(|r| r.response_image.as_ref().map(|b| b.len()))
            .sum();
        if total <= MAX_TOTAL_IMAGE_BYTES {
            return;
        }
        // Evict oldest image buffers first while keeping the just-updated request's preview intact
        // even when an older in-flight request settles out of order.
        let protected = keep_idx.unwrap_or_else(|| self.requests.len().saturating_sub(1));
        for (idx, req) in self.requests.iter_mut().enumerate() {
            if total <= MAX_TOTAL_IMAGE_BYTES {
                break;
            }
            if idx == protected || self.reading.as_ref() == Some(&req.id) {
                continue;
            }
            if let Some(img) = req.response_image.take() {
                total = total.saturating_sub(img.len());
                req.image_mime = None;
            }
        }
    }

    fn upsert_request(&mut self, mut entry: NetworkEntry) {
        let has_image = entry.response_image.is_some();
        if let Some(&idx) = self.request_index.get(&entry.id)
            && let Some(slot) = self.requests.get_mut(idx)
        {
            // Preserve original chronological ordering and start timestamp across inFlight -> settled updates.
            entry.seq = slot.seq;
            entry.started_ms = slot.started_ms;
            entry.time_label = slot.time_label.clone();
            *slot = entry;
            if has_image {
                self.enforce_image_budget(Some(idx));
            }
            self.charge_bodies(idx);
            return;
        }
        if self.requests.len() >= MAX_REQUESTS {
            let skip = self
                .requests
                .front()
                .is_some_and(|r| self.reading.as_ref() == Some(&r.id));
            if let Some(oldest) = self.requests.remove(usize::from(skip))
                && let Some(cost) = self.body_costs.remove(&oldest.id)
            {
                self.body_total = self.body_total.saturating_sub(cost);
            }
            self.rebuild_request_index();
        }
        let idx = self.requests.len();
        self.request_index.insert(entry.id.clone(), idx);
        self.requests.push_back(entry);
        if has_image {
            self.enforce_image_budget(Some(idx));
        }
        self.charge_bodies(idx);
    }

    fn push_log(&mut self, mut entry: LogEntry) {
        if self.logs.len() >= MAX_LOGS {
            self.logs.pop_front();
        }
        entry.id = self.next_log_id;
        self.next_log_id += 1;
        self.logs.push_back(entry);
    }

    fn take_live_listeners(&mut self) -> Vec<ChangeListener> {
        let mut live = Vec::with_capacity(self.listeners.len());
        self.listeners.retain(|weak| {
            if let Some(arc) = weak.upgrade() {
                live.push(arc);
                true
            } else {
                false
            }
        });
        live
    }
}

pub struct InspectorHub {
    inner: Mutex<Inner>,
    preserve_log: AtomicBool,
    ui_prefs: Mutex<UiPrefs>,
    version: AtomicU64,
}

static HUB: OnceLock<Arc<InspectorHub>> = OnceLock::new();

impl InspectorHub {
    pub fn global() -> Arc<Self> {
        HUB.get_or_init(|| {
            Arc::new(Self {
                inner: Mutex::new(Inner::new()),
                preserve_log: AtomicBool::new(true),
                ui_prefs: Mutex::new(UiPrefs::default()),
                version: AtomicU64::new(0),
            })
        })
        .clone()
    }

    #[cfg(test)]
    pub fn new_for_test() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner::new()),
            preserve_log: AtomicBool::new(true),
            ui_prefs: Mutex::new(UiPrefs::default()),
            version: AtomicU64::new(0),
        })
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    pub fn preserve_log(&self) -> bool {
        self.preserve_log.load(Ordering::Relaxed)
    }

    pub fn set_preserve_log(&self, preserve: bool) {
        self.preserve_log.store(preserve, Ordering::Relaxed);
    }

    pub fn load_ui_prefs(&self) -> UiPrefs {
        self.ui_prefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn save_ui_prefs(&self, prefs: UiPrefs) {
        *self
            .ui_prefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = prefs;
    }

    /// Invoked when an lxapp cold-restarts, restarts, or relaunches.
    /// Clears previous requests and logs when `Preserve` is turned off.
    pub fn on_app_reset(&self, appid: &str) {
        if appid == INSPECTOR_APPID || self.preserve_log() {
            return;
        }
        {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if inner.requests.is_empty() && inner.logs.is_empty() {
                return;
            }
            inner.clear_requests();
            inner.logs.clear();
        }
        self.notify();
    }

    pub fn subscribe(&self, listener: &ChangeListener) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.listeners.push(Arc::downgrade(listener));
    }

    fn notify(&self) {
        self.version.fetch_add(1, Ordering::Relaxed);
        let listeners = {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.take_live_listeners()
        };
        for listener in listeners {
            listener();
        }
    }

    /// Start background log, View-fetch, and app-reset ingestion once per process.
    pub fn start_ingestion(self: &Arc<Self>) {
        static STARTED: Once = Once::new();
        STARTED.call_once(|| {
            // 1. Subscribe to GPU View `fetch()` lifecycle observations.
            let hub_view = Arc::clone(self);
            lxapp::host::register_view_fetch_observer(Arc::new(move |obs| {
                hub_view.ingest_view_fetch(obs);
            }));

            // 2. Subscribe to lxapp restart / reLaunch resets so `Preserve = off` clears stale data.
            let hub_reset = Arc::clone(self);
            lxapp::host::register_app_reset_observer(Arc::new(move |appid| {
                hub_reset.on_app_reset(appid);
            }));

            // 3. Attach synchronously to LogManager on the calling thread whenever already
            // initialized so early startup / `App.onLaunch` Info & Debug logs cannot race past.
            let sync_rx = if let Some(mgr) = lingxia_log::LogManager::get() {
                let attached = mgr.attach(500);
                for msg in attached.recent {
                    self.ingest_log_message(msg);
                }
                Some(attached.receiver)
            } else {
                None
            };

            let hub_log = Arc::clone(self);
            let _ = std::thread::Builder::new()
                .name("lx-inspector-logs".into())
                .spawn(move || {
                    let mut rx = match sync_rx {
                        Some(rx) => rx,
                        None => {
                            let manager = loop {
                                if let Some(mgr) = lingxia_log::LogManager::get() {
                                    break mgr;
                                }
                                std::thread::sleep(std::time::Duration::from_millis(25));
                            };
                            let attached = manager.attach(500);
                            for msg in attached.recent {
                                hub_log.ingest_log_message(msg);
                            }
                            attached.receiver
                        }
                    };
                    loop {
                        match rx.blocking_recv() {
                            Ok(msg) => hub_log.ingest_log_message(msg),
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });
        });
    }

    pub fn ingest_log_message(&self, msg: lingxia_log::LogMessage) {
        if is_inspector_self_log(&msg) {
            return;
        }
        let source = match msg.tag {
            lingxia_log::LogTag::WebViewConsole | lingxia_log::LogTag::BrowserConsole => {
                LogSource::View
            }
            lingxia_log::LogTag::LxAppServiceConsole => LogSource::Logic,
            lingxia_log::LogTag::Native | lingxia_log::LogTag::Automation => LogSource::Native,
        };
        let level = match msg.level {
            lingxia_log::LogLevel::Error => "error",
            lingxia_log::LogLevel::Warn => "warn",
            lingxia_log::LogLevel::Info => "info",
            lingxia_log::LogLevel::Debug => "debug",
            lingxia_log::LogLevel::Verbose => "verbose",
        };
        let enrichment = compute_log_enrichment(&msg.message);
        let entry = LogEntry {
            id: 0,
            time_ms: msg.timestamp_ms,
            time_label: format_time_ms(msg.timestamp_ms),
            source,
            level: level.to_string(),
            tag: msg.tag.as_str().to_string(),
            appid: msg.appid,
            path: msg.path,
            target: msg.target,
            message: msg.message,
            enrichment,
        };
        {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.push_log(entry);
        }
        self.notify();
    }

    pub fn ingest_view_fetch(&self, obs: ViewFetchObservation) {
        if obs.appid == INSPECTOR_APPID || obs.page_path.contains(INSPECTOR_APPID) {
            return;
        }
        let started_ms = obs.started_ms;
        let redacted_url = redact_url_secrets(&obs.url);
        let (host, path_display, query_params) = parse_url_parts(&redacted_url);
        let origin = match obs.origin {
            ViewFetchOrigin::Network => "network",
            ViewFetchOrigin::Local => "local",
            ViewFetchOrigin::Mock => "mock",
        };
        // An error with a status is an answer the page was refused, not a transport failure.
        let refused = obs.error.is_some() && obs.status.is_some();
        let outcome = if obs.in_flight {
            "inFlight"
        } else if obs.cancelled {
            "aborted"
        } else if obs.error.is_some() && !refused {
            "failed"
        } else {
            "completed"
        };
        let error = obs
            .error
            .map(|error| match obs.url.as_str() {
                "" => error,
                url => error.replace(url, &redacted_url),
            })
            .map(|error| redact_text_secrets(&error));
        let (error, body_note) = if refused {
            (None, error.map(|error| format!("Body not kept: {error}")))
        } else {
            (error, None)
        };

        let request_headers = redact_headers(&obs.request_headers);
        let mut response_headers = redact_headers(&obs.response_headers);
        let header_ct = find_header(&response_headers, "content-type");
        let inferred_ct = obs.content_type.clone().or(header_ct).or_else(|| {
            (!obs.in_flight)
                .then(|| infer_content_type(&path_display))
                .flatten()
        });
        if let Some(ct) = &inferred_ct
            && find_header(&response_headers, "content-type").is_none()
        {
            response_headers.push(("content-type".to_string(), ct.clone()));
        }

        let (response_image, image_mime) = if !obs.in_flight
            && !obs.response_body_truncated
            && !obs.response_body.is_empty()
            && obs.response_body.len() <= MAX_PREVIEW_IMAGE_BYTES
        {
            match detect_previewable_image(&obs.response_body, inferred_ct.as_deref()) {
                Some(mime) => (Some(Arc::new(obs.response_body.clone())), Some(mime)),
                None => (None, None),
            }
        } else {
            (None, None)
        };

        let final_ct = image_mime.clone().or(inferred_ct);
        let response_body = if obs.in_flight || obs.response_body.is_empty() {
            None
        } else {
            Some(parse_preview_bytes(&obs.response_body, final_ct.as_deref()))
        };

        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let id = format!("v-{}", obs.id);
        if !obs.in_flight && inner.cleared_in_flight.remove(&id) {
            return;
        }
        let seq = if let Some(&idx) = inner.request_index.get(&id)
            && let Some(existing) = inner.requests.get(idx)
        {
            existing.seq
        } else {
            let s = inner.next_net_seq;
            inner.next_net_seq += 1;
            s
        };
        let duration_ms = (!obs.in_flight).then_some(obs.duration_ms);
        let ttfb_ms = (!obs.in_flight).then(|| {
            obs.ttfb_ms
                .unwrap_or(obs.duration_ms)
                .min(obs.duration_ms)
                .max(0.0)
        });
        // Without an answer it may be one the app's policy refused, which must not go out now.
        let answered = obs.origin == ViewFetchOrigin::Network && obs.status.is_some();
        let exact = answered.then_some(ExactRequest {
            url: obs.url,
            headers: obs.request_headers,
            body: Vec::new(),
            body_masked: false,
        });
        let entry = NetworkEntry {
            id,
            seq,
            source: NetworkSource::View,
            origin: origin.to_string(),
            kind: "view-fetch".to_string(),
            owner: (!obs.appid.is_empty()).then_some(obs.appid),
            page_path: (!obs.page_path.is_empty()).then_some(obs.page_path),
            method: obs.method,
            url: redacted_url,
            host,
            path_display,
            started_ms,
            time_label: format_time_ms(started_ms),
            status: obs.status,
            http_version: None,
            outcome: outcome.to_string(),
            error,
            dns_ms: None,
            connect_ms: None,
            tls_ms: None,
            connection_reused: false,
            remote_addr: None,
            request_sent_ms: None,
            ttfb_ms,
            duration_ms,
            request_bytes: 0,
            response_bytes: obs.response_bytes,
            request_headers,
            response_headers,
            query_params,
            request_body: None,
            request_body_truncated: false,
            response_body,
            response_body_truncated: obs.response_body_truncated,
            response_decoded: None,
            content_type: final_ct,
            events: Vec::new(),
            body_note,
            response_image,
            image_mime,
            exact,
        };
        inner.upsert_request(entry);
        drop(inner);
        self.notify();
    }

    /// Ingest a live event emitted by `lingxia_network_dev::observer` (including synthetic Logic mocks).
    pub fn ingest_network_event(&self, event: Value) {
        let Some(kind) = event.get("type").and_then(Value::as_str) else {
            return;
        };
        if event.get("owner").and_then(Value::as_str) == Some(INSPECTOR_APPID) {
            return;
        }
        let mut changed = false;
        {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match kind {
                "request" => {
                    if let Some(raw_id) = event.get("id").and_then(Value::as_u64) {
                        let id = format!("n-{raw_id}");
                        let url = event
                            .get("url")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string();
                        let (host, path_display, query_params) = parse_url_parts(&url);
                        let started_ms = event
                            .get("time")
                            .and_then(Value::as_u64)
                            .unwrap_or_else(now_ms);
                        let origin = event
                            .get("origin")
                            .and_then(Value::as_str)
                            .unwrap_or("network")
                            .to_string();
                        let seq = inner.next_net_seq;
                        inner.next_net_seq += 1;
                        let entry = NetworkEntry {
                            id,
                            seq,
                            source: NetworkSource::Logic,
                            origin,
                            kind: event
                                .get("kind")
                                .and_then(Value::as_str)
                                .unwrap_or("fetch")
                                .to_string(),
                            owner: event
                                .get("owner")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            page_path: None,
                            method: event
                                .get("method")
                                .and_then(Value::as_str)
                                .unwrap_or("GET")
                                .to_string(),
                            url,
                            host,
                            path_display,
                            started_ms,
                            time_label: format_time_ms(started_ms),
                            status: None,
                            http_version: None,
                            outcome: "inFlight".to_string(),
                            error: None,
                            dns_ms: None,
                            connect_ms: None,
                            tls_ms: None,
                            connection_reused: false,
                            remote_addr: None,
                            request_sent_ms: None,
                            ttfb_ms: None,
                            duration_ms: None,
                            request_bytes: event
                                .get("requestBytes")
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                            response_bytes: 0,
                            request_headers: parse_headers(event.get("requestHeaders")),
                            response_headers: Vec::new(),
                            query_params,
                            request_body: Body::from_event(&event, "requestBody"),
                            request_body_truncated: event
                                .get("requestBodyTruncated")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            response_body: None,
                            response_body_truncated: false,
                            response_decoded: None,
                            content_type: None,
                            events: Vec::new(),
                            body_note: None,
                            response_image: None,
                            image_mime: None,
                            exact: None,
                        };
                        inner.upsert_request(entry);
                        changed = true;
                    }
                }
                "response" => {
                    if let Some(raw_id) = event.get("id").and_then(Value::as_u64) {
                        let id = format!("n-{raw_id}");
                        if let Some(&idx) = inner.request_index.get(&id)
                            && let Some(entry) = inner.requests.get_mut(idx)
                        {
                            entry.status = event
                                .get("status")
                                .and_then(Value::as_u64)
                                .map(|s| s as u16);
                            entry.http_version = event
                                .get("httpVersion")
                                .and_then(Value::as_str)
                                .map(str::to_string);
                            entry.response_headers = parse_headers(event.get("responseHeaders"));
                            entry.content_type =
                                find_header(&entry.response_headers, "content-type");
                            if let Some(dns) = event.get("dnsMs").and_then(Value::as_f64) {
                                entry.dns_ms = Some(dns);
                            }
                            if let Some(connect) = event.get("connectMs").and_then(Value::as_f64) {
                                entry.connect_ms = Some(connect);
                            }
                            if let Some(tls) = event.get("tlsMs").and_then(Value::as_f64) {
                                entry.tls_ms = Some(tls);
                            }
                            if let Some(reused) =
                                event.get("connectionReused").and_then(Value::as_bool)
                            {
                                entry.connection_reused = reused;
                            }
                            if let Some(addr) = event.get("remoteAddr").and_then(Value::as_str) {
                                entry.remote_addr = Some(addr.to_string());
                            }
                            if let Some(sent) = event.get("requestSentMs").and_then(Value::as_f64) {
                                entry.request_sent_ms = Some(sent);
                            }
                            entry.ttfb_ms = event.get("ttfbMs").and_then(Value::as_f64);
                            changed = true;
                        }
                    }
                }
                "sse" => {
                    if let Some(raw_id) = event.get("requestId").and_then(Value::as_u64) {
                        let id = format!("n-{raw_id}");
                        if let Some(&idx) = inner.request_index.get(&id)
                            && let Some(entry) = inner.requests.get_mut(idx)
                            && entry.events.len() < 1_000
                        {
                            let cost = value_cost(&event);
                            entry.events.push(event);
                            let cost = cost + inner.body_costs.get(&id).copied().unwrap_or(0);
                            inner.set_body_cost(id, cost);
                            inner.enforce_body_budget(idx);
                            changed = true;
                        }
                    }
                }
                "end" => {
                    if let Some(raw_id) = event.get("id").and_then(Value::as_u64) {
                        let id = format!("n-{raw_id}");
                        if let Some(&idx) = inner.request_index.get(&id)
                            && let Some(entry) = inner.requests.get_mut(idx)
                        {
                            apply_end_event(entry, &event);
                            inner.enforce_image_budget(Some(idx));
                            inner.charge_bodies(idx);
                            changed = true;
                        } else if !inner.cleared_in_flight.remove(&id) {
                            let url = event
                                .get("url")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string();
                            let (host, path_display, query_params) = parse_url_parts(&url);
                            let started_ms = event
                                .get("time")
                                .and_then(Value::as_u64)
                                .unwrap_or_else(now_ms);
                            let origin = event
                                .get("origin")
                                .and_then(Value::as_str)
                                .unwrap_or("network")
                                .to_string();
                            let seq = inner.next_net_seq;
                            inner.next_net_seq += 1;
                            let mut entry = NetworkEntry {
                                id,
                                seq,
                                source: NetworkSource::Logic,
                                origin,
                                kind: event
                                    .get("kind")
                                    .and_then(Value::as_str)
                                    .unwrap_or("fetch")
                                    .to_string(),
                                owner: event
                                    .get("owner")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                                page_path: None,
                                method: event
                                    .get("method")
                                    .and_then(Value::as_str)
                                    .unwrap_or("GET")
                                    .to_string(),
                                url,
                                host,
                                path_display,
                                started_ms,
                                time_label: format_time_ms(started_ms),
                                status: None,
                                http_version: None,
                                outcome: "completed".to_string(),
                                error: None,
                                dns_ms: None,
                                connect_ms: None,
                                tls_ms: None,
                                connection_reused: false,
                                remote_addr: None,
                                request_sent_ms: None,
                                ttfb_ms: None,
                                duration_ms: None,
                                request_bytes: 0,
                                response_bytes: 0,
                                request_headers: Vec::new(),
                                response_headers: Vec::new(),
                                query_params,
                                request_body: None,
                                request_body_truncated: false,
                                response_body: None,
                                response_body_truncated: false,
                                response_decoded: None,
                                content_type: None,
                                events: Vec::new(),
                                body_note: None,
                                response_image: None,
                                image_mime: None,
                                exact: None,
                            };
                            apply_end_event(&mut entry, &event);
                            inner.upsert_request(entry);
                            changed = true;
                        }
                    }
                }
                _ => {}
            }
        }
        if changed {
            self.notify();
        }
    }

    pub fn clear_network(&self) {
        {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.clear_requests();
        }
        self.notify();
    }

    pub fn clear_logs(&self) {
        {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.logs.clear();
        }
        self.notify();
    }

    pub(super) fn keep_open_request(&self, id: Option<&str>) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.reading = id
            .filter(|id| inner.request_index.contains_key(*id))
            .map(str::to_owned);
    }

    pub fn get_request(&self, id: &str) -> Option<NetworkEntry> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let &idx = inner.request_index.get(id)?;
        inner.requests.get(idx).cloned()
    }

    pub fn get_response_image(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let &idx = inner.request_index.get(id)?;
        inner.requests.get(idx)?.response_image.clone()
    }

    /// Build the filtered Network & Console snapshot payload for the Inspector GPU page.
    pub fn build_view_data(
        &self,
        net_filter: &NetFilter,
        log_filter: &LogFilter,
        selected_request_id: Option<&str>,
    ) -> Value {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        // ---- Network ----
        let now = now_ms();
        let total_requests = inner.requests.len();
        let parsed_net_query = parse_net_query(&net_filter.query);
        let mut filtered_reqs: Vec<&NetworkEntry> = inner
            .requests
            .iter()
            .filter(|r| matches_net_filter(r, net_filter, &parsed_net_query, now))
            .collect();

        let effective_duration = |r: &NetworkEntry| -> f64 {
            match r.duration_ms {
                Some(d) => d.max(0.0),
                None if r.outcome == "inFlight" => {
                    (now.saturating_sub(r.started_ms) as f64).max(12.0)
                }
                None => 0.0,
            }
        };

        let min_start = filtered_reqs
            .iter()
            .map(|r| r.started_ms)
            .min()
            .unwrap_or(0);
        let max_end = filtered_reqs
            .iter()
            .map(|r| r.started_ms + effective_duration(r).ceil() as u64)
            .max()
            .unwrap_or(min_start);
        let span_ms = (max_end.saturating_sub(min_start)).max(10) as f64;

        sort_network_entries(
            &mut filtered_reqs,
            &net_filter.sort_by,
            &net_filter.sort_dir,
            &effective_duration,
        );

        let mut net_error_count = 0usize;
        for r in &inner.requests {
            if is_request_error(r) {
                net_error_count += 1;
            }
        }

        let network_rows: Vec<Value> = filtered_reqs
            .drain(..)
            .map(|r| {
                let is_err = is_request_error(r);
                let start_offset = r.started_ms.saturating_sub(min_start) as f64;
                let total_d = effective_duration(r);
                let ttfb_d = r.ttfb_ms.unwrap_or(total_d).min(total_d).max(0.0);
                let setup_d = (r.dns_ms.unwrap_or(0.0)
                    + r.connect_ms.unwrap_or(0.0)
                    + r.tls_ms.unwrap_or(0.0))
                .min(ttfb_d)
                .max(0.0);
                let sent_end = r
                    .request_sent_ms
                    .unwrap_or(setup_d)
                    .min(ttfb_d)
                    .max(setup_d);
                let send_d = (sent_end - setup_d).max(0.0);
                let wait_d = (ttfb_d - sent_end).max(0.0);
                let dl_d = (total_d - ttfb_d).max(0.0);
                let start_pct = ((start_offset / span_ms) * 100.0).clamp(0.0, 98.0);
                let setup_pct =
                    ((setup_d / span_ms) * 100.0).clamp(0.0, (100.0 - start_pct).max(0.0));
                let send_pct = ((send_d / span_ms) * 100.0)
                    .clamp(0.0, (100.0 - start_pct - setup_pct).max(0.0));
                // A late, short request leaves less room than the minimum visible width.
                let ttfb_room = (100.0 - start_pct - setup_pct - send_pct).max(0.0);
                let ttfb_min =
                    if (total_d > 0.0 || r.outcome == "inFlight") && (setup_pct + send_pct) < 1.2 {
                        1.8_f64.min(ttfb_room)
                    } else {
                        0.0
                    };
                let ttfb_pct = ((wait_d / span_ms) * 100.0).clamp(ttfb_min, ttfb_room);
                let dl_pct = ((dl_d / span_ms) * 100.0).clamp(
                    0.0,
                    (100.0 - start_pct - setup_pct - send_pct - ttfb_pct).max(0.0),
                );

                json!({
                    "id": r.id,
                    "source": r.source.as_str(),
                    "origin": r.origin,
                    "kind": r.kind,
                    "owner": r.owner,
                    "method": r.method,
                    "host": r.host,
                    "path": r.path_display,
                    "url": r.url,
                    "status": r.status,
                    "statusLabel": format_status(r),
                    "statusClass": status_class(r),
                    "outcome": r.outcome,
                    "durationMs": r.duration_ms,
                    "durationLabel": format_duration(r.duration_ms, &r.outcome),
                    "sizeBytes": r.response_bytes,
                    "sizeLabel": format_bytes(r.response_bytes),
                    "timeLabel": r.time_label,
                    "isError": is_err,
                    "isCached": is_cached_entry(r),
                    "isImage": r.response_image.is_some(),
                    "startPct": (start_pct * 10.0).round() / 10.0,
                    "setupPct": (setup_pct * 10.0).round() / 10.0,
                    "sendPct": (send_pct * 10.0).round() / 10.0,
                    "ttfbPct": (ttfb_pct * 10.0).round() / 10.0,
                    "downloadPct": (dl_pct * 10.0).round() / 10.0,
                })
            })
            .collect();

        let selected_visible = selected_request_id.is_some_and(|sel_id| {
            network_rows
                .iter()
                .any(|row| row.get("id").and_then(Value::as_str) == Some(sel_id))
        });
        let selected_detail = selected_request_id
            .filter(|_| selected_visible)
            .and_then(|id| inner.request_index.get(id).copied())
            .and_then(|idx| inner.requests.get(idx))
            .map(request_detail_json);

        // ---- Console Logs ----
        let total_logs = inner.logs.len();
        let mut error_count = 0usize;
        let mut warn_count = 0usize;
        let mut app_set = BTreeSet::new();
        if log_filter.app != "all" && !log_filter.app.is_empty() {
            app_set.insert(log_filter.app.clone());
        }
        for entry in &inner.logs {
            match entry.level.as_str() {
                "error" => error_count += 1,
                "warn" => warn_count += 1,
                _ => {}
            }
            if let Some(appid) = &entry.appid
                && !appid.is_empty()
            {
                app_set.insert(appid.clone());
            }
        }
        let apps: Vec<String> = app_set.into_iter().collect();

        let mut regex_error: Option<String> = None;
        let compiled_regex = if log_filter.regex && !log_filter.query.trim().is_empty() {
            match RegexBuilder::new(log_filter.query.trim())
                .case_insensitive(true)
                .size_limit(256 * 1024)
                .build()
            {
                Ok(re) => Some(re),
                Err(err) => {
                    regex_error = Some(err.to_string());
                    None
                }
            }
        } else {
            None
        };
        let parsed_log_query = if log_filter.regex {
            Vec::new()
        } else {
            parse_query_tokens(&log_filter.query)
        };

        let mut level_counts = HashMap::<&str, usize>::new();
        let mut matched = 0;
        let mut log_rows: Vec<Value> = Vec::new();
        let mut prev_key: Option<LogKey> = None;

        for entry in &inner.logs {
            if regex_error.is_some() {
                continue;
            }
            if !matches_log_scope(
                entry,
                log_filter,
                &parsed_log_query,
                compiled_regex.as_ref(),
            ) {
                continue;
            }
            // Other levels remain discoverable within the same source, app and search.
            *level_counts.entry(&entry.level).or_default() += 1;
            if !log_filter.levels.contains(&entry.level) {
                continue;
            }
            matched += 1;
            if log_filter.collapse_dups {
                let key = (
                    entry.source,
                    entry.level.clone(),
                    entry.tag.clone(),
                    entry.appid.clone(),
                    entry.path.clone(),
                    entry.message.clone(),
                );
                if prev_key.as_ref() == Some(&key)
                    && let Some(last) = log_rows.last_mut()
                {
                    let count = last.get("repeat").and_then(Value::as_u64).unwrap_or(1) + 1;
                    last["repeat"] = json!(count);
                    last["timeLabel"] = json!(entry.time_label);
                    continue;
                }
                prev_key = Some(key);
            }
            log_rows.push(build_log_row_json(entry));
        }

        // `json!` would clone the rows; they are moved in below.
        let mut data = json!({
            "network": {
                "total": total_requests,
                "filtered": network_rows.len(),
                "errorCount": net_error_count,
            },
            "console": {
                "total": total_logs,
                "filtered": log_rows.len(),
                "matched": matched,
                "levelCounts": level_counts,
                "errorCount": error_count,
                "warnCount": warn_count,
                "apps": apps,
                "regexError": regex_error,
            }
        });
        data["network"]["rows"] = Value::Array(network_rows);
        data["network"]["selected"] = selected_detail.unwrap_or(Value::Null);
        data["console"]["rows"] = Value::Array(log_rows);
        data
    }
}

fn is_inspector_self_log(msg: &lingxia_log::LogMessage) -> bool {
    if msg.appid.as_deref() == Some(INSPECTOR_APPID) {
        return true;
    }
    if msg
        .path
        .as_deref()
        .is_some_and(|p| p.contains(INSPECTOR_APPID))
    {
        return true;
    }
    if msg
        .target
        .as_deref()
        .is_some_and(|t| t.contains("lingxia::inspector"))
    {
        return true;
    }
    // Defense-in-depth against negative Inspector page token logs (`token=-1000000`..).
    if msg
        .target
        .as_deref()
        .is_some_and(|t| t.starts_with("lingxia_view"))
        && msg.message.contains("token=-1000")
    {
        return true;
    }
    false
}

fn infer_content_type(path_display: &str) -> Option<String> {
    let bare = path_display.split('?').next().unwrap_or(path_display);
    let (_, ext) = bare.rsplit_once('.')?;
    match ext.to_ascii_lowercase().as_str() {
        "json" => Some("application/json".into()),
        "txt" | "log" | "md" => Some("text/plain".into()),
        "html" | "htm" => Some("text/html".into()),
        "css" => Some("text/css".into()),
        "js" | "mjs" => Some("application/javascript".into()),
        "svg" => Some("image/svg+xml".into()),
        "png" => Some("image/png".into()),
        "jpg" | "jpeg" => Some("image/jpeg".into()),
        "webp" => Some("image/webp".into()),
        "gif" => Some("image/gif".into()),
        "xml" => Some("application/xml".into()),
        "csv" => Some("text/csv".into()),
        "wasm" => Some("application/wasm".into()),
        _ => None,
    }
}

/// Detect image formats supported natively by `lingxia_view::scene::image::Bitmap::decode_to`:
/// PNG, JPEG, WebP, GIF, and SVG.
fn detect_previewable_image(bytes: &[u8], content_type: Option<&str>) -> Option<String> {
    if bytes.is_empty() || bytes.len() > MAX_PREVIEW_IMAGE_BYTES {
        return None;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png".into());
    }
    if bytes.starts_with(b"\xFF\xD8\xFF") {
        return Some("image/jpeg".into());
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif".into());
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp".into());
    }
    if is_svg_bytes(bytes)
        && content_type.is_none_or(|ct| {
            let lower = ct.to_ascii_lowercase();
            lower.contains("svg") || lower.contains("xml") || lower.starts_with("text/")
        })
    {
        return Some("image/svg+xml".into());
    }
    None
}

fn is_svg_bytes(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let start = head
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(head.len());
    let head = &head[start..];
    head.starts_with(b"<svg")
        || ((head.starts_with(b"<?xml")
            || head.starts_with(b"<!--")
            || head.starts_with(b"<!DOCTYPE"))
            && head.windows(4).any(|w| w == b"<svg"))
}

fn apply_end_event(entry: &mut NetworkEntry, event: &Value) {
    if let Some(origin) = event.get("origin").and_then(Value::as_str) {
        entry.origin = origin.to_string();
    }
    if let Some(status) = event.get("status").and_then(Value::as_u64) {
        entry.status = Some(status as u16);
    }
    if let Some(ver) = event.get("httpVersion").and_then(Value::as_str) {
        entry.http_version = Some(ver.to_string());
    }
    if let Some(outcome) = event.get("outcome").and_then(Value::as_str) {
        entry.outcome = outcome.to_string();
    }
    if let Some(err) = event.get("error").and_then(Value::as_str) {
        entry.error = Some(err.to_string());
    }
    if let Some(dns) = event.get("dnsMs").and_then(Value::as_f64) {
        entry.dns_ms = Some(dns);
    }
    if let Some(connect) = event.get("connectMs").and_then(Value::as_f64) {
        entry.connect_ms = Some(connect);
    }
    if let Some(tls) = event.get("tlsMs").and_then(Value::as_f64) {
        entry.tls_ms = Some(tls);
    }
    if let Some(reused) = event.get("connectionReused").and_then(Value::as_bool) {
        entry.connection_reused = reused;
    }
    if let Some(addr) = event.get("remoteAddr").and_then(Value::as_str) {
        entry.remote_addr = Some(addr.to_string());
    }
    if let Some(sent) = event.get("requestSentMs").and_then(Value::as_f64) {
        entry.request_sent_ms = Some(sent);
    }
    if let Some(ttfb) = event.get("ttfbMs").and_then(Value::as_f64) {
        entry.ttfb_ms = Some(ttfb);
    }
    if let Some(dur) = event.get("durationMs").and_then(Value::as_f64) {
        entry.duration_ms = Some(dur);
    }
    if let Some(rb) = event.get("requestBytes").and_then(Value::as_u64) {
        entry.request_bytes = rb;
    }
    if let Some(resb) = event.get("responseBytes").and_then(Value::as_u64) {
        entry.response_bytes = resb;
    }
    if event.get("requestHeaders").is_some() {
        entry.request_headers = parse_headers(event.get("requestHeaders"));
    }
    if event.get("responseHeaders").is_some() {
        entry.response_headers = parse_headers(event.get("responseHeaders"));
        entry.content_type = find_header(&entry.response_headers, "content-type");
    }
    if let Some(body) = Body::from_event(event, "requestBody") {
        entry.request_body = Some(body);
    }
    entry.exact = ExactRequest::from_event(event);
    if let Some(trunc) = event.get("requestBodyTruncated").and_then(Value::as_bool) {
        entry.request_body_truncated = trunc;
    }
    if let Some(trunc) = event.get("responseBodyTruncated").and_then(Value::as_bool) {
        entry.response_body_truncated = trunc;
    }
    // Binary bytes are only ever shown as a picture or a size: never keep the base64.
    if let Some(mut body) = Body::from_event(event, "responseBody") {
        if let Body::Binary { content_type, .. } = &mut body {
            content_type.clone_from(&entry.content_type);
        }
        if !entry.response_body_truncated {
            if let Some(b64) = event_base64(event, "responseBody") {
                if b64.len() <= (MAX_PREVIEW_IMAGE_BYTES * 4 / 3) + 16
                    && let Ok(decoded) = BASE64.decode(b64)
                    && let Some(mime) =
                        detect_previewable_image(&decoded, entry.content_type.as_deref())
                {
                    if entry.content_type.is_none() {
                        entry.content_type = Some(mime.clone());
                    }
                    body = Body::Binary {
                        bytes: decoded.len(),
                        content_type: Some(mime.clone()),
                    };
                    entry.image_mime = Some(mime);
                    entry.response_image = Some(Arc::new(decoded));
                }
            } else if let Some(svg_text) = body.shown().and_then(Value::as_str)
                && let Some(mime) =
                    detect_previewable_image(svg_text.as_bytes(), entry.content_type.as_deref())
            {
                entry.image_mime = Some(mime);
                entry.response_image = Some(Arc::new(svg_text.as_bytes().to_vec()));
            }
        }
        entry.response_body = Some(body);
    }
    if let Some(dec) = event.get("responseDecoded").and_then(Value::as_str) {
        entry.response_decoded = Some(dec.to_string());
    }
    if let Some(note) = event.get("bodyNote").and_then(Value::as_str) {
        entry.body_note = Some(note.to_string());
    }
    if let Some(events) = event.get("events").and_then(Value::as_array)
        && !events.is_empty()
    {
        entry.events = events.clone();
    } else if let Some(lines) = event.get("lines").and_then(Value::as_array)
        && !lines.is_empty()
    {
        entry.events = lines.clone();
    }
}

/// Roughly the heap a JSON value holds.
fn value_cost(value: &Value) -> usize {
    const NODE: usize = 32;
    NODE + match value {
        Value::String(text) => text.len(),
        Value::Array(items) => items.iter().map(value_cost).sum(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, field)| name.len() + value_cost(field))
            .sum(),
        _ => 0,
    }
}

fn body_cost(entry: &NetworkEntry) -> usize {
    entry.request_body.as_ref().map_or(0, Body::cost)
        + entry.response_body.as_ref().map_or(0, Body::cost)
        + entry.exact.as_ref().map_or(0, |exact| exact.body.len())
        + entry.response_decoded.as_ref().map_or(0, String::len)
        + entry.events.iter().map(value_cost).sum::<usize>()
}

/// The request had a body that was not captured whole.
pub(super) fn request_body_missing(entry: &NetworkEntry) -> bool {
    entry.request_body_truncated
        || match &entry.request_body {
            Some(body) => matches!(body, Body::Omitted(_)),
            None => entry.request_bytes > 0,
        }
}

/// The body [`build_curl`] cannot put on the command line.
pub(super) fn curl_lacks_body(entry: &NetworkEntry) -> bool {
    request_body_missing(entry) || matches!(entry.request_body, Some(Body::Binary { .. }))
}

/// Why sending the captured request again would not repeat it.
pub(super) fn replay_blocked(entry: &NetworkEntry) -> Option<&'static str> {
    if !(entry.url.starts_with("https://") || entry.url.starts_with("http://")) {
        return Some("Only HTTP(S) requests can be replayed");
    }
    if entry.outcome == "inFlight" {
        return Some("Cannot replay: the request is still in flight");
    }
    // A replay goes straight to the network, past the mocks and the app's domain guard.
    if entry.origin != "network" || entry.outcome == "blocked" {
        return Some("Cannot replay: the request never reached the network");
    }
    // The guard also refuses an address once its name resolves, which ends as a plain failure.
    if entry.status.is_none() {
        return Some("Cannot replay: the request got no answer");
    }
    if entry.exact.is_none() {
        return Some("Cannot replay: the request was not captured whole");
    }
    None
}

fn normalized_secret_name(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_secret_field(name: &str) -> bool {
    SECRET_NAMES.contains(&normalized_secret_name(name).as_str())
}

fn is_secret_param(name: &str) -> bool {
    let decoded = percent_decode(name);
    let norm = normalized_secret_name(&decoded);
    SECRET_NAMES.contains(&norm.as_str()) || SECRET_PARAMS.contains(&norm.as_str())
}

fn redact_text_secrets(text: &str) -> String {
    let masked = JWT_RE.replace_all(text, REDACTED);
    if !BEARER_RE.is_match(&masked) {
        return masked.into_owned();
    }
    BEARER_RE
        .replace_all(&masked, format!("${{1}} {REDACTED}").as_str())
        .into_owned()
}

fn redact_url_secrets(url: &str) -> String {
    let (base, fragment) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let (path, query) = match base.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (base, None),
    };
    let mut out = strip_url_userinfo(path);
    if let Some(query) = query {
        out.push('?');
        let masked_pairs: Vec<String> = query
            .split('&')
            .map(|pair| match pair.split_once('=') {
                Some((name, _)) if is_secret_param(name) => format!("{name}={REDACTED}"),
                _ => pair.to_string(),
            })
            .collect();
        out.push_str(&masked_pairs.join("&"));
    }
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    out
}

fn strip_url_userinfo(path: &str) -> String {
    let Some(scheme_end) = path.find("://") else {
        return path.to_string();
    };
    let auth_start = scheme_end + 3;
    let auth_end = path[auth_start..]
        .find('/')
        .map_or(path.len(), |end| auth_start + end);
    match path[auth_start..auth_end].rfind('@') {
        Some(at) => format!("{}{}", &path[..auth_start], &path[auth_start + at + 1..]),
        None => path.to_string(),
    }
}

fn redact_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| {
            let masked = if is_secret_field(name) {
                REDACTED.to_string()
            } else if name.eq_ignore_ascii_case("location") {
                redact_url_secrets(value)
            } else {
                redact_text_secrets(value)
            };
            (name.clone(), masked)
        })
        .collect()
}

fn parse_headers(val: Option<&Value>) -> Vec<(String, String)> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|pair| {
            let items = pair.as_array()?;
            let k = items.first()?.as_str()?.to_string();
            let v = items.get(1)?.as_str()?.to_string();
            Some((k, v))
        })
        .collect()
}

fn find_header(headers: &[(String, String)], name: &str) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

fn is_cached_entry(entry: &NetworkEntry) -> bool {
    entry
        .response_headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("x-lingxia-cache") && v.starts_with("HIT"))
}

fn redact_json_value(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                if is_secret_field(name) && !field.is_null() {
                    *field = Value::String(REDACTED.into());
                } else {
                    redact_json_value(field);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(redact_json_value),
        Value::String(text) => {
            *text = redact_text_secrets(text);
        }
        _ => {}
    }
}

fn parse_preview_bytes(bytes: &[u8], content_type: Option<&str>) -> Body {
    let binary = |content_type: Option<&str>| Body::Binary {
        bytes: bytes.len(),
        content_type: content_type.map(str::to_string),
    };
    let is_non_text_image = content_type.is_some_and(|ct| {
        let lower = ct.to_ascii_lowercase();
        lower.starts_with("image/") && !lower.contains("svg")
    });
    if is_non_text_image {
        return binary(content_type);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => {
            let looks_json = content_type
                .is_some_and(|ct| ct.to_ascii_lowercase().contains("json"))
                || text.trim_start().starts_with(['{', '[']);
            if looks_json && let Ok(mut parsed) = serde_json::from_str::<Value>(text) {
                redact_json_value(&mut parsed);
                return Body::Shown(parsed);
            }
            Body::Shown(Value::String(redact_text_secrets(text)))
        }
        Err(_) => binary(None),
    }
}

// ------------------------ Structured Filter Token Parser ------------------------

#[derive(Debug, Clone)]
struct QueryToken {
    negated: bool,
    key: Option<String>,
    value_lower: String,
}

fn parse_query_tokens(raw: &str) -> Vec<QueryToken> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let mut negated = false;
        if chars[i] == '-' && i + 1 < chars.len() && !chars[i + 1].is_whitespace() {
            negated = true;
            i += 1;
        }
        let mut buf = String::new();
        let mut in_quote: Option<char> = None;
        while i < chars.len() {
            let c = chars[i];
            if let Some(q) = in_quote {
                if c == q {
                    in_quote = None;
                } else {
                    buf.push(c);
                }
                i += 1;
            } else if c == '"' || c == '\'' {
                in_quote = Some(c);
                i += 1;
            } else if c.is_whitespace() {
                break;
            } else {
                buf.push(c);
                i += 1;
            }
        }
        if buf.is_empty() {
            continue;
        }
        // Only treat `key:val` as a keyed token if `key` is a known ASCII filter key
        // (so `http://...` or `12:00:01` stays a bare text token!).
        let parsed_key = buf.split_once(':').and_then(|(k, v)| {
            let kl = k.to_ascii_lowercase();
            let known = matches!(
                kl.as_str(),
                "method"
                    | "status"
                    | "status-code"
                    | "domain"
                    | "host"
                    | "source"
                    | "origin"
                    | "kind"
                    | "app"
                    | "owner"
                    | "mime"
                    | "type"
                    | "larger-than"
                    | "smaller-than"
                    | "slower-than"
                    | "faster-than"
                    | "is"
                    | "has"
                    | "header"
                    | "body"
                    | "path"
                    | "tag"
                    | "target"
                    | "level"
            );
            (known && !v.is_empty()).then(|| (kl, v.to_string()))
        });
        match parsed_key {
            Some((key, value)) => tokens.push(QueryToken {
                negated,
                key: Some(key),
                value_lower: value.to_lowercase(),
            }),
            None => tokens.push(QueryToken {
                negated,
                key: None,
                value_lower: buf.to_lowercase(),
            }),
        }
    }
    tokens
}

fn parse_net_query(raw: &str) -> Vec<QueryToken> {
    parse_query_tokens(raw)
}

fn parse_byte_threshold(val: &str) -> Option<u64> {
    let s = val.trim().to_ascii_lowercase();
    let (num_part, mult) = if let Some(n) = s.strip_suffix("mb").or_else(|| s.strip_suffix('m')) {
        (n, 1024.0 * 1024.0)
    } else if let Some(n) = s.strip_suffix("kb").or_else(|| s.strip_suffix('k')) {
        (n, 1024.0)
    } else if let Some(n) = s.strip_suffix("gb").or_else(|| s.strip_suffix('g')) {
        (n, 1024.0 * 1024.0 * 1024.0)
    } else if let Some(n) = s.strip_suffix('b') {
        (n, 1.0)
    } else {
        (s.as_str(), 1.0)
    };
    let parsed: f64 = num_part.trim().parse().ok()?;
    (parsed.is_finite() && parsed >= 0.0).then_some((parsed * mult).round() as u64)
}

fn parse_ms_threshold(val: &str) -> Option<f64> {
    let s = val.trim().to_ascii_lowercase();
    let (num_part, mult) = if let Some(n) = s.strip_suffix("ms") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix('s') {
        (n, 1000.0)
    } else {
        (s.as_str(), 1.0)
    };
    let parsed: f64 = num_part.trim().parse().ok()?;
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed * mult)
}

fn value_contains_lower(val: &Value, needle_lower: &str) -> bool {
    match val {
        Value::String(s) => s.to_lowercase().contains(needle_lower),
        Value::Number(n) => n.to_string().contains(needle_lower),
        Value::Bool(b) => b.to_string().contains(needle_lower),
        Value::Array(arr) => arr
            .iter()
            .any(|item| value_contains_lower(item, needle_lower)),
        Value::Object(map) => map.iter().any(|(k, v)| {
            k.to_lowercase().contains(needle_lower) || value_contains_lower(v, needle_lower)
        }),
        Value::Null => false,
    }
}

fn entry_body_contains(entry: &NetworkEntry, needle_lower: &str) -> bool {
    entry
        .request_body
        .as_ref()
        .and_then(Body::shown)
        .is_some_and(|b| value_contains_lower(b, needle_lower))
        || entry
            .response_body
            .as_ref()
            .and_then(Body::shown)
            .is_some_and(|b| value_contains_lower(b, needle_lower))
        || entry
            .events
            .iter()
            .any(|ev| value_contains_lower(ev, needle_lower))
}

fn entry_headers_contain(entry: &NetworkEntry, needle_lower: &str) -> bool {
    let check = |(k, v): &(String, String)| {
        k.to_ascii_lowercase().contains(needle_lower) || v.to_lowercase().contains(needle_lower)
    };
    entry.request_headers.iter().any(check) || entry.response_headers.iter().any(check)
}

fn matches_status_token(entry: &NetworkEntry, token_lower: &str) -> bool {
    match token_lower {
        "2xx" => matches!(entry.status, Some(200..=299)),
        "3xx" => matches!(entry.status, Some(300..=399)),
        "4xx" => matches!(entry.status, Some(400..=499)),
        "5xx" => matches!(entry.status, Some(500..=599)),
        "err" | "error" | "failed" => is_request_error(entry),
        "pending" | "inflight" => entry.outcome == "inFlight",
        exact => {
            if let Ok(code) = exact.parse::<u16>() {
                entry.status == Some(code)
            } else {
                entry
                    .status
                    .is_some_and(|s| s.to_string().starts_with(exact))
            }
        }
    }
}

fn matches_single_net_token(
    entry: &NetworkEntry,
    tok: &QueryToken,
    search_bodies: bool,
    now: u64,
) -> bool {
    let v = tok.value_lower.as_str();
    let duration_ms = entry.duration_ms.unwrap_or_else(|| {
        if entry.outcome == "inFlight" {
            now.saturating_sub(entry.started_ms) as f64
        } else {
            0.0
        }
    });
    match tok.key.as_deref() {
        Some("method") => entry.method.to_ascii_lowercase() == v,
        Some("status" | "status-code") => matches_status_token(entry, v),
        Some("domain" | "host") => entry.host.to_lowercase().contains(v),
        Some("source") => entry.source.as_str() == v,
        Some("origin") => entry.origin.to_ascii_lowercase() == v,
        Some("kind") => entry.kind.to_ascii_lowercase().contains(v),
        Some("app" | "owner") => entry
            .owner
            .as_deref()
            .is_some_and(|o| o.to_lowercase().contains(v)),
        Some("mime" | "type") => match v {
            "sse" => entry.kind == "sse" || !entry.events.is_empty(),
            "image" | "img" => {
                entry.response_image.is_some()
                    || entry
                        .content_type
                        .as_deref()
                        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("image/"))
            }
            other => entry
                .content_type
                .as_deref()
                .is_some_and(|ct| ct.to_ascii_lowercase().contains(other)),
        },
        Some("larger-than") => parse_byte_threshold(v)
            .is_some_and(|min| entry.response_bytes.max(entry.request_bytes) >= min),
        Some("smaller-than") => parse_byte_threshold(v)
            .is_some_and(|max| entry.response_bytes.max(entry.request_bytes) <= max),
        Some("slower-than") => parse_ms_threshold(v).is_some_and(|min| duration_ms >= min),
        Some("faster-than") => parse_ms_threshold(v).is_some_and(|max| duration_ms <= max),
        Some("is") => match v {
            "err" | "error" | "failed" => is_request_error(entry),
            "pending" | "inflight" | "running" => entry.outcome == "inFlight",
            "mock" => entry.origin == "mock",
            "local" => entry.origin == "local",
            "sse" => entry.kind == "sse" || !entry.events.is_empty(),
            "cached" | "cache" => is_cached_entry(entry),
            "image" | "img" => entry.response_image.is_some(),
            _ => false,
        },
        Some("has") => match v {
            "request-body" | "payload" => entry.request_body.is_some(),
            "response-body" => entry.response_body.is_some() || !entry.events.is_empty(),
            "body" => entry.request_body.is_some() || entry.response_body.is_some(),
            "error" => entry.error.is_some(),
            "query" => !entry.query_params.is_empty(),
            _ => false,
        },
        Some("header") => {
            if let Some((hk, hv)) = v.split_once(':') {
                let check = |(k, val): &(String, String)| {
                    k.to_ascii_lowercase().contains(hk) && val.to_lowercase().contains(hv)
                };
                entry.request_headers.iter().any(check) || entry.response_headers.iter().any(check)
            } else {
                entry_headers_contain(entry, v)
            }
        }
        Some("body") => entry_body_contains(entry, v),
        _ => {
            let meta_hit = entry.url.to_lowercase().contains(v)
                || entry.method.to_ascii_lowercase().contains(v)
                || entry.status.is_some_and(|s| s.to_string().contains(v))
                || entry
                    .owner
                    .as_deref()
                    .is_some_and(|o| o.to_lowercase().contains(v))
                || entry.origin.to_ascii_lowercase().contains(v)
                || entry.kind.to_ascii_lowercase().contains(v)
                || entry
                    .content_type
                    .as_deref()
                    .is_some_and(|ct| ct.to_ascii_lowercase().contains(v));
            if meta_hit {
                return true;
            }
            search_bodies && (entry_body_contains(entry, v) || entry_headers_contain(entry, v))
        }
    }
}

fn matches_net_filter(
    entry: &NetworkEntry,
    filter: &NetFilter,
    tokens: &[QueryToken],
    now: u64,
) -> bool {
    if filter.source != "all" && entry.source.as_str() != filter.source {
        return false;
    }
    let status_ok = match filter.status.as_str() {
        "all" => true,
        "2xx" => matches!(entry.status, Some(200..=299)),
        "3xx" => matches!(entry.status, Some(300..=399)),
        "4xx" => matches!(entry.status, Some(400..=499)),
        "5xx" => matches!(entry.status, Some(500..=599)),
        "err" => is_request_error(entry),
        "pending" => entry.outcome == "inFlight",
        _ => true,
    };
    if !status_ok {
        return false;
    }
    for tok in tokens {
        let matched = matches_single_net_token(entry, tok, filter.search_bodies, now);
        if tok.negated {
            if matched {
                return false;
            }
        } else if !matched {
            return false;
        }
    }
    true
}

fn sort_network_entries(
    entries: &mut [&NetworkEntry],
    sort_by: &str,
    sort_dir: &str,
    effective_duration: &dyn Fn(&NetworkEntry) -> f64,
) {
    if sort_by == "seq" || sort_by.is_empty() {
        if sort_dir == "desc" {
            entries.sort_by_key(|entry| std::cmp::Reverse(entry.seq));
        }
        return;
    }
    let desc = sort_dir == "desc";
    entries.sort_by(|a, b| {
        let primary = match sort_by {
            "status" => {
                let sa = a
                    .status
                    .unwrap_or(if a.outcome == "inFlight" { 0 } else { 999 });
                let sb = b
                    .status
                    .unwrap_or(if b.outcome == "inFlight" { 0 } else { 999 });
                sa.cmp(&sb)
            }
            "method" => a
                .method
                .to_ascii_lowercase()
                .cmp(&b.method.to_ascii_lowercase()),
            "source" => a.source.as_str().cmp(b.source.as_str()),
            "name" => {
                let na = if a.path_display.is_empty() {
                    &a.url
                } else {
                    &a.path_display
                };
                let nb = if b.path_display.is_empty() {
                    &b.url
                } else {
                    &b.path_display
                };
                na.to_lowercase().cmp(&nb.to_lowercase())
            }
            "size" => a.response_bytes.cmp(&b.response_bytes),
            "duration" | "time" => {
                let da = effective_duration(a);
                let db = effective_duration(b);
                da.partial_cmp(&db).unwrap_or(CmpOrdering::Equal)
            }
            _ => a.seq.cmp(&b.seq),
        };
        let ordered = if desc { primary.reverse() } else { primary };
        ordered.then_with(|| a.seq.cmp(&b.seq))
    });
}

fn matches_log_scope(
    entry: &LogEntry,
    filter: &LogFilter,
    tokens: &[QueryToken],
    compiled_regex: Option<&regex::Regex>,
) -> bool {
    if filter.source != "all" && entry.source.as_str() != filter.source {
        return false;
    }
    if filter.app != "all"
        && !filter.app.is_empty()
        && entry.appid.as_deref() != Some(filter.app.as_str())
    {
        return false;
    }
    if filter.query.trim().is_empty() {
        return true;
    }
    if let Some(re) = compiled_regex {
        return re.is_match(&entry.message)
            || re.is_match(&entry.tag)
            || entry.appid.as_deref().is_some_and(|a| re.is_match(a))
            || entry.path.as_deref().is_some_and(|p| re.is_match(p))
            || entry.target.as_deref().is_some_and(|t| re.is_match(t));
    }
    for tok in tokens {
        let v = tok.value_lower.as_str();
        let matched = match tok.key.as_deref() {
            Some("app" | "owner") => entry
                .appid
                .as_deref()
                .is_some_and(|a| a.to_lowercase().contains(v)),
            Some("path") => entry
                .path
                .as_deref()
                .is_some_and(|p| p.to_lowercase().contains(v)),
            Some("tag") => entry.tag.to_ascii_lowercase().contains(v),
            Some("target") => entry
                .target
                .as_deref()
                .is_some_and(|t| t.to_lowercase().contains(v)),
            Some("source") => entry.source.as_str() == v,
            Some("level") => entry.level.starts_with(v),
            _ => {
                entry.message.to_lowercase().contains(v)
                    || entry.tag.to_ascii_lowercase().contains(v)
                    || entry
                        .appid
                        .as_deref()
                        .is_some_and(|a| a.to_lowercase().contains(v))
                    || entry
                        .path
                        .as_deref()
                        .is_some_and(|p| p.to_lowercase().contains(v))
                    || entry
                        .target
                        .as_deref()
                        .is_some_and(|t| t.to_lowercase().contains(v))
            }
        };
        if tok.negated {
            if matched {
                return false;
            }
        } else if !matched {
            return false;
        }
    }
    true
}

// ------------------------ Console JSON & Stack Trace Enrichment ------------------------

fn compute_log_enrichment(message: &str) -> LogEnrichment {
    if let Some(stack_info) = extract_stack_trace(message) {
        LogEnrichment::Stack {
            headline: stack_info.headline,
            stack: stack_info.stack,
            frame_count: stack_info.frame_count,
            top_frame: stack_info.top_frame,
        }
    } else if let Some((prefix, value, summary)) = extract_structured_json(message) {
        LogEnrichment::Json {
            prefix,
            value,
            summary,
        }
    } else {
        LogEnrichment::Plain
    }
}

fn build_log_row_json(entry: &LogEntry) -> Value {
    let mut row = json!({
        "id": entry.id,
        "timeLabel": entry.time_label,
        "source": entry.source.as_str(),
        "level": entry.level,
        "tag": entry.tag,
        "appid": entry.appid,
        "path": entry.path,
        "target": entry.target,
        "message": entry.message,
        "repeat": 1,
    });

    match &entry.enrichment {
        LogEnrichment::Stack {
            headline,
            stack,
            frame_count,
            top_frame,
        } => {
            row["headline"] = json!(headline);
            row["stack"] = json!(stack);
            row["stackLines"] = json!(frame_count);
            if let Some(loc) = top_frame {
                row["topFrame"] = json!(loc);
            }
        }
        LogEnrichment::Json {
            prefix,
            value,
            summary,
        } => {
            row["json"] = value.clone();
            row["jsonPrefix"] = match prefix {
                Some(p) => json!(p),
                None => Value::Null,
            };
            row["jsonSummary"] = json!(summary);
        }
        LogEnrichment::Plain => {}
    }

    row
}

struct StackTraceInfo {
    headline: String,
    stack: String,
    frame_count: usize,
    top_frame: Option<String>,
}

fn is_jsc_frame_prefix(before_at: &str) -> bool {
    !before_at.contains(' ') || matches!(before_at, "global code" | "module code" | "eval code")
}

fn is_jsc_frame_location(after_at: &str) -> bool {
    if after_at.is_empty() || after_at.contains(' ') {
        return false;
    }
    if after_at.starts_with("[native") || after_at.starts_with("[wasm") {
        return true;
    }
    // Require either a path separator with `:line` or a trailing `:line:col` pair so
    // `admin@127.0.0.1:8080` on a second line is never misclassified as a stack trace.
    let mut rparts = after_at.rsplit(':');
    let last_is_digits = rparts
        .next()
        .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
    if !last_is_digits {
        return false;
    }
    let second_is_digits = rparts
        .next()
        .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
    second_is_digits || after_at.contains('/') || after_at.contains('\\')
}

fn is_stack_frame_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    // V8 / QuickJS / Node: `at fn (file:line:col)` or `at file:line:col` or `at async ...`
    if let Some(rest) = trimmed.strip_prefix("at ") {
        return rest.contains(':')
            || rest.contains('(')
            || rest.contains("[native")
            || rest.starts_with('<');
    }
    // JavaScriptCore: `fn@file:line:col`, `module code@pages/home/index.js:12:4`, `fn@[native code]`
    if let Some((before_at, after_at)) = trimmed.split_once('@')
        && is_jsc_frame_prefix(before_at)
        && is_jsc_frame_location(after_at)
    {
        return true;
    }
    // Rust / native numbered backtrace frame: `0: std::panicking::...`
    if let Some((num, rest)) = trimmed.split_once(':')
        && !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
        && rest.starts_with(' ')
    {
        return true;
    }
    false
}

fn extract_frame_location(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.contains("[native code]")
        || (trimmed.contains("<anonymous>") && !trimmed.contains(':'))
    {
        return None;
    }
    let raw = if let Some(rest) = trimmed.strip_prefix("at ") {
        if let Some((_, inside)) = rest.rsplit_once('(') {
            inside.trim_end_matches(')')
        } else {
            rest
        }
    } else if let Some((_, after_at)) = trimmed.split_once('@') {
        after_at
    } else {
        return None;
    };
    let clean = raw
        .trim()
        .trim_start_matches("file:///")
        .trim_start_matches("file://")
        .trim_start_matches("./");
    if !clean.contains(':') {
        return None;
    }
    // Shorten deep absolute paths (POSIX `/` and Windows `\`) to the last 3 segments.
    let segments: Vec<&str> = clean.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    if segments.len() > 3 {
        Some(segments[segments.len() - 3..].join("/"))
    } else {
        Some(segments.join("/"))
    }
}

fn extract_stack_trace(message: &str) -> Option<StackTraceInfo> {
    if !message.contains('\n') {
        return None;
    }
    let lines: Vec<&str> = message.lines().collect();
    if lines.len() < 2 {
        return None;
    }
    let first_frame_idx = (1..lines.len()).find(|&idx| is_stack_frame_line(lines[idx]))?;
    let stack_lines: Vec<&str> = lines[first_frame_idx..]
        .iter()
        .copied()
        .filter(|l| !l.trim().is_empty())
        .collect();
    let frame_count = stack_lines
        .iter()
        .filter(|l| is_stack_frame_line(l))
        .count();
    if frame_count == 0 {
        return None;
    }

    let mut head_lines: Vec<&str> = lines[..first_frame_idx]
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    // JSC `String(err) + '\n' + err.stack` can repeat the headline once if `stack` includes it.
    if head_lines.len() >= 2 && head_lines[0] == head_lines[1] {
        head_lines.remove(1);
    }
    let headline = if head_lines.is_empty() {
        "Error".to_string()
    } else {
        head_lines.join(" — ")
    };
    let top_frame = stack_lines.iter().find_map(|l| extract_frame_location(l));

    Some(StackTraceInfo {
        headline,
        stack: stack_lines.join("\n"),
        frame_count,
        top_frame,
    })
}

fn is_nontrivial_json(val: &Value) -> bool {
    match val {
        Value::Object(map) => !map.is_empty(),
        Value::Array(arr) => !arr.is_empty(),
        _ => false,
    }
}

fn summarize_json(val: &Value) -> String {
    match val {
        Value::Object(map) => {
            let mut parts = Vec::new();
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx >= 4 {
                    parts.push(format!("…+{}", map.len() - idx));
                    break;
                }
                let short_v = match v {
                    Value::String(s) => {
                        if s.chars().count() > 18 {
                            let head: String = s.chars().take(18).collect();
                            format!("\"{head}…\"")
                        } else {
                            format!("\"{s}\"")
                        }
                    }
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    Value::Null => "null".to_string(),
                    Value::Array(a) => format!("[{}]", a.len()),
                    Value::Object(o) => format!("{{{}}}", o.len()),
                };
                parts.push(format!("{k}: {short_v}"));
            }
            format!("{{ {} }}", parts.join(", "))
        }
        Value::Array(arr) => format!("Array({})", arr.len()),
        _ => String::new(),
    }
}

fn extract_structured_json(message: &str) -> Option<(Option<String>, Value, String)> {
    let trimmed = message.trim();
    if trimmed.len() < 2 || trimmed.len() > 128 * 1024 {
        return None;
    }
    let ends_obj = trimmed.ends_with('}');
    let ends_arr = trimmed.ends_with(']');
    if !ends_obj && !ends_arr {
        return None;
    }
    if ((trimmed.starts_with('{') && ends_obj) || (trimmed.starts_with('[') && ends_arr))
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
        && is_nontrivial_json(&val)
    {
        let summary = summarize_json(&val);
        return Some((None, val, summary));
    }
    let target_open = if ends_obj { '{' } else { '[' };
    let mut candidates = Vec::new();
    for (byte_idx, ch) in trimmed.char_indices() {
        if ch == target_open && byte_idx > 0 {
            let prev = trimmed[..byte_idx].chars().next_back().unwrap_or(' ');
            if prev.is_whitespace() || matches!(prev, ':' | '=') {
                candidates.push(byte_idx);
                if candidates.len() >= 8 {
                    break;
                }
            }
        }
    }
    for idx in candidates {
        if let Ok(val) = serde_json::from_str::<Value>(&trimmed[idx..])
            && is_nontrivial_json(&val)
        {
            let prefix = trimmed[..idx].trim_end().to_string();
            let summary = summarize_json(&val);
            return Some(((!prefix.is_empty()).then_some(prefix), val, summary));
        }
    }
    None
}

// ------------------------ Formatting & HAR 1.2 Serialization ------------------------

fn is_request_error(entry: &NetworkEntry) -> bool {
    entry.error.is_some()
        || matches!(entry.outcome.as_str(), "failed" | "blocked" | "aborted")
        || entry.status.is_some_and(|s| s >= 400)
}

fn status_class(entry: &NetworkEntry) -> &'static str {
    if entry.outcome == "inFlight" {
        return "pending";
    }
    if entry.error.is_some() || matches!(entry.outcome.as_str(), "failed" | "blocked" | "aborted") {
        return "err";
    }
    match entry.status {
        Some(200..=299) => "ok",
        Some(300..=399) => "redirect",
        Some(400..=499) => "warn",
        Some(500..=599) => "err",
        _ => "neutral",
    }
}

fn format_status(entry: &NetworkEntry) -> String {
    if entry.outcome == "inFlight" {
        return "...".to_string();
    }
    if let Some(status) = entry.status {
        return status.to_string();
    }
    match entry.outcome.as_str() {
        "failed" => "ERR".to_string(),
        "aborted" => "ABRT".to_string(),
        "blocked" => "BLK".to_string(),
        "dropped" => "DROP".to_string(),
        _ => "-".to_string(),
    }
}

fn format_duration(duration_ms: Option<f64>, outcome: &str) -> String {
    if outcome == "inFlight" {
        return "pending".to_string();
    }
    let Some(ms) = duration_ms else {
        return "-".to_string();
    };
    if ms < 1.0 {
        format!("{:.1} ms", ms)
    } else if ms < 1000.0 {
        format!("{} ms", ms.round() as u64)
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{:.1} KB", bytes as f64 / 1024.0);
    }
    format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
}

fn request_detail_json(r: &NetworkEntry) -> Value {
    let ttfb = r.ttfb_ms.unwrap_or(0.0).max(0.0);
    let total = r.duration_ms.unwrap_or(ttfb).max(ttfb);
    let dns = r.dns_ms.map(|v| v.max(0.0));
    let connect = r.connect_ms.map(|v| v.max(0.0));
    let tls = r.tls_ms.map(|v| v.max(0.0));
    let setup_sum = (dns.unwrap_or(0.0) + connect.unwrap_or(0.0) + tls.unwrap_or(0.0))
        .min(ttfb)
        .max(0.0);
    let sent_end = r.request_sent_ms.map(|s| s.min(ttfb).max(setup_sum));
    let req_sent = sent_end.map(|end| (end - setup_sum).max(0.0));
    let waiting = (ttfb - sent_end.unwrap_or(setup_sum)).max(0.0);
    let download = (total - ttfb).max(0.0);
    let pretty_response = r.response_body.as_ref().map(Body::pretty);
    let raw_response = r.response_body.as_ref().map(Body::raw);
    let pretty_request = r.request_body.as_ref().map(Body::pretty);
    let raw_request = r.request_body.as_ref().map(Body::raw);
    let json_response = r.response_body.as_ref().and_then(Body::json);
    let json_request = r.request_body.as_ref().and_then(Body::json);
    let req_copyable = r.request_body.as_ref().and_then(Body::shown).is_some();
    let res_copyable =
        r.response_body.as_ref().and_then(Body::shown).is_some() || !r.events.is_empty();
    let can_replay = replay_blocked(r).is_none();
    let image_preview_url = r
        .response_image
        .as_ref()
        .map(|_| format!("inspector://image/{}?s={}", r.id, r.response_bytes));

    let mut obj = serde_json::Map::with_capacity(48);
    obj.insert("id".into(), json!(r.id));
    obj.insert("source".into(), json!(r.source.as_str()));
    obj.insert("origin".into(), json!(r.origin));
    obj.insert("kind".into(), json!(r.kind));
    obj.insert("owner".into(), json!(r.owner));
    obj.insert("pagePath".into(), json!(r.page_path));
    obj.insert("method".into(), json!(r.method));
    obj.insert("url".into(), json!(r.url));
    obj.insert("host".into(), json!(r.host));
    obj.insert("path".into(), json!(r.path_display));
    obj.insert("status".into(), json!(r.status));
    obj.insert("statusLabel".into(), json!(format_status(r)));
    obj.insert("statusClass".into(), json!(status_class(r)));
    obj.insert("httpVersion".into(), json!(r.http_version));
    obj.insert("outcome".into(), json!(r.outcome));
    obj.insert("error".into(), json!(r.error));
    obj.insert("timeLabel".into(), json!(r.time_label));
    obj.insert("remoteAddr".into(), json!(r.remote_addr));
    obj.insert("connectionReused".into(), json!(r.connection_reused));
    obj.insert(
        "dnsMs".into(),
        json!(dns.map(|v| (v * 10.0).round() / 10.0)),
    );
    obj.insert(
        "connectMs".into(),
        json!(connect.map(|v| (v * 10.0).round() / 10.0)),
    );
    obj.insert(
        "tlsMs".into(),
        json!(tls.map(|v| (v * 10.0).round() / 10.0)),
    );
    obj.insert(
        "requestSentMs".into(),
        json!(req_sent.map(|v| (v * 10.0).round() / 10.0)),
    );
    obj.insert(
        "waitingMs".into(),
        json!(if r.ttfb_ms.is_some() {
            Some((waiting * 10.0).round() / 10.0)
        } else {
            None
        }),
    );
    obj.insert("ttfbMs".into(), json!(r.ttfb_ms));
    obj.insert(
        "downloadMs".into(),
        json!(if r.duration_ms.is_some() {
            Some((download * 10.0).round() / 10.0)
        } else {
            None
        }),
    );
    obj.insert("durationMs".into(), json!(r.duration_ms));
    obj.insert(
        "durationLabel".into(),
        json!(format_duration(r.duration_ms, &r.outcome)),
    );
    obj.insert("requestBytes".into(), json!(r.request_bytes));
    obj.insert(
        "requestSizeLabel".into(),
        json!(format_bytes(r.request_bytes)),
    );
    obj.insert("responseBytes".into(), json!(r.response_bytes));
    obj.insert(
        "responseSizeLabel".into(),
        json!(format_bytes(r.response_bytes)),
    );
    obj.insert("contentType".into(), json!(r.content_type));
    obj.insert("responseDecoded".into(), json!(r.response_decoded));
    obj.insert("canReplay".into(), json!(can_replay));
    obj.insert("imagePreviewUrl".into(), json!(image_preview_url));
    obj.insert("imageMime".into(), json!(r.image_mime));
    obj.insert(
        "requestHeaders".into(),
        json!(
            r.request_headers
                .iter()
                .map(|(k, v)| json!({"name": k, "value": v}))
                .collect::<Vec<_>>()
        ),
    );
    obj.insert(
        "responseHeaders".into(),
        json!(
            r.response_headers
                .iter()
                .map(|(k, v)| json!({"name": k, "value": v}))
                .collect::<Vec<_>>()
        ),
    );
    obj.insert(
        "queryParams".into(),
        json!(
            r.query_params
                .iter()
                .map(|(k, v)| json!({"name": k, "value": v}))
                .collect::<Vec<_>>()
        ),
    );
    obj.insert(
        "requestBody".into(),
        json_request.cloned().unwrap_or(Value::Null),
    );
    obj.insert("requestBodyPretty".into(), json!(pretty_request));
    obj.insert("requestBodyRaw".into(), json!(raw_request));
    obj.insert("requestBodyIsJson".into(), json!(json_request.is_some()));
    obj.insert("requestBodyCopyable".into(), json!(req_copyable));
    obj.insert(
        "requestBodyTruncated".into(),
        json!(r.request_body_truncated),
    );
    obj.insert(
        "responseBody".into(),
        json_response.cloned().unwrap_or(Value::Null),
    );
    obj.insert("responseBodyPretty".into(), json!(pretty_response));
    obj.insert("responseBodyRaw".into(), json!(raw_response));
    obj.insert("responseBodyIsJson".into(), json!(json_response.is_some()));
    obj.insert("responseBodyCopyable".into(), json!(res_copyable));
    obj.insert(
        "responseBodyTruncated".into(),
        json!(r.response_body_truncated),
    );
    obj.insert("bodyNote".into(), json!(r.body_note));
    obj.insert("events".into(), json!(r.events));
    obj.insert("eventCount".into(), json!(r.events.len()));
    Value::Object(obj)
}

fn truncate_for_agent(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i >= max_chars {
            out.push_str("\n... (truncated)");
            break;
        }
        out.push(ch);
    }
    out
}

/// Build a concise, structured, auto-redacted Markdown snippet for pasting a
/// single network request directly into a coding agent prompt.
pub fn build_agent_request_context(r: &NetworkEntry) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "### LingXia Network Request\n- **{}** `{}` -> **{}** ({})\n",
        r.method,
        r.url,
        format_status(r),
        format_duration(r.duration_ms, &r.outcome),
    ));

    let mut meta = vec![format!(
        "**Source**: {} ({}/{})",
        r.source.as_str(),
        r.origin,
        r.kind
    )];
    if let Some(owner) = r.owner.as_deref().filter(|s| !s.is_empty()) {
        meta.push(format!("**App**: `{owner}`"));
    }
    if let Some(page) = r.page_path.as_deref().filter(|s| !s.is_empty()) {
        meta.push(format!("**Page**: `{page}`"));
    }
    meta.push(format!("**Time**: {}", r.time_label));
    out.push_str(&format!("- {}\n", meta.join(" | ")));

    if r.ttfb_ms.is_some() || r.duration_ms.is_some() {
        let ttfb = r.ttfb_ms.unwrap_or(0.0).max(0.0);
        let total = r.duration_ms.unwrap_or(ttfb).max(ttfb);
        let setup =
            (r.dns_ms.unwrap_or(0.0) + r.connect_ms.unwrap_or(0.0) + r.tls_ms.unwrap_or(0.0))
                .min(ttfb)
                .max(0.0);
        let sent_end = r.request_sent_ms.map(|s| s.min(ttfb).max(setup));
        let send = sent_end.map(|end| (end - setup).max(0.0));
        let wait = (ttfb - sent_end.unwrap_or(setup)).max(0.0);
        let dl = (total - ttfb).max(0.0);
        let mut parts = Vec::new();
        if let Some(d) = r.dns_ms {
            parts.push(format!("DNS {d:.1}ms"));
        }
        if let Some(c) = r.connect_ms {
            parts.push(format!("TCP {c:.1}ms"));
        }
        if let Some(t) = r.tls_ms {
            parts.push(format!("TLS {t:.1}ms"));
        }
        if r.connection_reused {
            parts.push("Reused Conn".to_string());
        }
        if let Some(s) = send {
            parts.push(format!("Request Sent {s:.1}ms"));
        }
        if r.ttfb_ms.is_some() {
            parts.push(format!("Waiting (TTFB) {wait:.1}ms"));
        }
        if r.duration_ms.is_some() {
            parts.push(format!("Download {dl:.1}ms"));
            parts.push(format!("Total {total:.1}ms"));
        }
        out.push_str(&format!("- **Timing**: {}\n", parts.join(" · ")));
    }

    if let Some(err) = r.error.as_deref().filter(|s| !s.is_empty()) {
        out.push_str(&format!("- **Error**: {}\n", redact_text_secrets(err)));
    }

    if !r.request_headers.is_empty() {
        out.push_str("\n#### Request Headers\n```\n");
        for (k, v) in r.request_headers.iter().take(24) {
            out.push_str(&format!("{k}: {v}\n"));
        }
        out.push_str("```\n");
    }

    if let Some(body) = &r.request_body {
        let text = truncate_for_agent(&body.pretty(), 2000);
        let lang = if body.json().is_some() { "json" } else { "" };
        out.push_str(&format!("\n#### Request Body\n```{lang}\n{text}\n```\n"));
    }
    if request_body_missing(r) {
        out.push_str(&format!(
            "\n_Request body ({}) was not captured whole._\n",
            format_bytes(r.request_bytes)
        ));
    }

    if !r.response_headers.is_empty() {
        out.push_str("\n#### Response Headers\n```\n");
        for (k, v) in r.response_headers.iter().take(24) {
            out.push_str(&format!("{k}: {v}\n"));
        }
        out.push_str("```\n");
    }

    if let Some(body) = &r.response_body {
        let text = truncate_for_agent(&body.pretty(), 3000);
        let lang = if body.json().is_some() { "json" } else { "" };
        out.push_str(&format!("\n#### Response Body\n```{lang}\n{text}\n```\n"));
    } else if !r.events.is_empty() {
        let sample: Vec<&Value> = r.events.iter().take(10).collect();
        let text = truncate_for_agent(
            &serde_json::to_string_pretty(&sample).unwrap_or_default(),
            3000,
        );
        out.push_str(&format!(
            "\n#### Stream Events ({} total)\n```json\n{text}\n```\n",
            r.events.len()
        ));
    }

    out
}

pub fn parse_url_parts(url: &str) -> (String, String, Vec<(String, String)>) {
    let (without_frag, _) = url.split_once('#').unwrap_or((url, ""));
    let (base, query_str) = without_frag.split_once('?').unwrap_or((without_frag, ""));

    let mut query_params = Vec::new();
    if !query_str.is_empty() {
        for pair in query_str.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            query_params.push((percent_decode(k), percent_decode(v)));
        }
    }

    if let Some((_, rest)) = base.split_once("://") {
        let (host, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let path_display = if query_str.is_empty() {
            path.to_string()
        } else {
            format!("{path}?{query_str}")
        };
        return (host.to_string(), path_display, query_params);
    }

    (String::new(), without_frag.to_string(), query_params)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Build a POSIX shell-safe `curl` command from a captured request.
pub fn build_curl(entry: &NetworkEntry) -> String {
    let mut parts = vec!["curl".to_string()];
    let has_header = |name: &str| find_header(&entry.request_headers, name).is_some();
    // The bytes as sent, unless they hold what the Inspector masks.
    let body = entry
        .request_body
        .as_ref()
        .and_then(Body::shown)
        .map(|_| {
            entry
                .exact
                .as_ref()
                .filter(|exact| !exact.body_masked)
                .and_then(|exact| String::from_utf8(exact.body.clone()).ok())
                .or_else(|| entry.request_body.as_ref().map(Body::raw))
                .unwrap_or_default()
        })
        .filter(|body| !body.is_empty());
    if entry.url.contains(['[', ']', '{', '}']) {
        // Else curl reads them as a pattern of several URLs.
        parts.push("--globoff".to_string());
    }
    if has_header("accept-encoding") {
        parts.push("--compressed".to_string());
    }
    if entry.method.eq_ignore_ascii_case("HEAD") {
        // `-X HEAD` waits for a body that never comes.
        parts.push("-I".to_string());
    } else if body.is_some() || !entry.method.eq_ignore_ascii_case("GET") {
        parts.push("-X".to_string());
        parts.push(shell_quote(&entry.method));
    }
    parts.push(shell_quote(&entry.url));
    for (name, value) in &entry.request_headers {
        if name.starts_with(':') || name.eq_ignore_ascii_case("content-length") {
            continue;
        }
        parts.push("-H".to_string());
        // `name:` would drop the header; `name;` sends it empty.
        parts.push(shell_quote(&if value.is_empty() {
            format!("{name};")
        } else {
            format!("{name}: {value}")
        }));
    }
    if let Some(body) = body {
        if !has_header("content-type") {
            // Else curl calls it a form.
            parts.push("-H".to_string());
            parts.push(shell_quote("content-type:"));
        }
        parts.push("--data-raw".to_string());
        parts.push(shell_quote(&body));
    }
    parts.join(" ")
}

fn shell_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn format_time_ms(epoch_ms: u64) -> String {
    let total_secs = epoch_ms / 1000;
    let ms = epoch_ms % 1000;
    let secs_of_day = total_secs % 86_400;
    let hours = secs_of_day / 3600;
    let minutes = (secs_of_day % 3600) / 60;
    let seconds = secs_of_day % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{ms:03}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingxia_log::{LogLevel, LogMessage, LogTag};

    fn test_url(scheme: &str, host: &str, path: &str) -> String {
        format!("{scheme}://{host}{path}")
    }

    #[test]
    fn parses_url_and_query_params() {
        let url = test_url("https", "api.local", "/v1/items?page=2&q=hello+world#top");
        let (host, path, params) = parse_url_parts(&url);
        assert_eq!(host, "api.local");
        assert_eq!(path, "/v1/items?page=2&q=hello+world");
        assert_eq!(
            params,
            vec![
                ("page".to_string(), "2".to_string()),
                ("q".to_string(), "hello world".to_string()),
            ]
        );
    }

    #[test]
    fn builds_shell_safe_curl() {
        let url = test_url("https", "api.local", "/v1/echo?a=1");
        let entry = NetworkEntry {
            id: "n-1".into(),
            seq: 1,
            source: NetworkSource::Logic,
            origin: "network".into(),
            kind: "fetch".into(),
            owner: Some("app.demo".into()),
            page_path: None,
            method: "POST".into(),
            url: url.clone(),
            host: "api.local".into(),
            path_display: "/v1/echo?a=1".into(),
            started_ms: 1000,
            time_label: "00:00:01.000".into(),
            status: Some(200),
            http_version: Some("HTTP/2.0".into()),
            outcome: "completed".into(),
            error: None,
            dns_ms: None,
            connect_ms: None,
            tls_ms: None,
            connection_reused: false,
            remote_addr: None,
            request_sent_ms: None,
            ttfb_ms: Some(12.0),
            duration_ms: Some(25.0),
            request_bytes: 16,
            response_bytes: 20,
            request_headers: vec![
                ("content-type".into(), "application/json".into()),
                ("x-note".into(), "it's ok".into()),
            ],
            response_headers: vec![],
            query_params: vec![],
            request_body: Some(Body::Shown(json!({"msg": "hi"}))),
            request_body_truncated: false,
            response_body: None,
            response_body_truncated: false,
            response_decoded: None,
            content_type: None,
            events: vec![],
            body_note: None,
            response_image: None,
            image_mime: None,
            exact: None,
        };
        let curl = build_curl(&entry);
        assert!(curl.starts_with(&format!("curl -X 'POST' '{url}'")));
        assert!(curl.contains("-H 'x-note: it'\\''s ok'"));
        assert!(curl.contains("--data-raw '{\"msg\":\"hi\"}'"));
    }

    #[test]
    fn console_selects_from_all_combines_levels_and_returns_to_all() {
        let mut filter = LogFilter::default();
        filter.toggle_level("error");
        assert_eq!(filter.levels, ["error"]);
        filter.toggle_level("warn");
        assert_eq!(filter.levels, ["error", "warn"]);
        filter.toggle_level("error");
        assert_eq!(filter.levels, ["warn"]);
        filter.toggle_level("warn");
        assert_eq!(filter.levels, LogFilter::all_levels());
    }

    #[test]
    fn collapses_consecutive_duplicate_logs_and_enriches_json_and_stacks() {
        let hub = InspectorHub::new_for_test();
        let make_msg = |appid: Option<&str>, level: LogLevel, text: &str| LogMessage {
            timestamp_ms: 1_700_000_000_000,
            tag: LogTag::WebViewConsole,
            level,
            appid: appid.map(str::to_string),
            plugin: None,
            path: Some("pages/home/index".into()),
            target: None,
            message: text.into(),
        };

        hub.ingest_log_message(make_msg(Some(INSPECTOR_APPID), LogLevel::Info, "ignored"));
        hub.ingest_log_message(make_msg(Some("demo"), LogLevel::Info, "render tick"));
        hub.ingest_log_message(make_msg(Some("demo"), LogLevel::Info, "render tick"));
        hub.ingest_log_message(make_msg(
            Some("demo"),
            LogLevel::Info,
            "[Auth] user loaded: {\"id\":42,\"role\":\"admin\"}",
        ));
        hub.ingest_log_message(make_msg(
            Some("subapp"),
            LogLevel::Error,
            "TypeError: cannot read id\n    at loadUser (pages/home/index.tsx:42:9)\n    at onShow (app.ts:10:3)",
        ));

        let data = hub.build_view_data(&NetFilter::default(), &LogFilter::default(), None);
        assert_eq!(data["console"]["total"], 4);
        assert_eq!(data["console"]["matched"], 4);
        assert_eq!(data["console"]["filtered"], 3);
        assert_eq!(
            data["console"]["levelCounts"],
            json!({"info": 3, "error": 1})
        );
        let errors = hub.build_view_data(
            &NetFilter::default(),
            &LogFilter {
                levels: vec!["error".into()],
                ..Default::default()
            },
            None,
        );
        assert_eq!(errors["console"]["matched"], 1);
        assert_eq!(errors["console"]["levelCounts"]["info"], 3);
        assert_eq!(errors["console"]["rows"][0]["level"], "error");
        assert_eq!(data["console"]["errorCount"], 1);
        assert_eq!(data["console"]["apps"], json!(["demo", "subapp"]));
        let rows = data["console"]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["repeat"], 2);
        assert_eq!(rows[1]["jsonPrefix"], "[Auth] user loaded:");
        assert_eq!(rows[1]["json"]["id"], 42);
        assert_eq!(rows[2]["headline"], "TypeError: cannot read id");
        assert_eq!(rows[2]["stackLines"], 2);
        assert_eq!(rows[2]["topFrame"], "pages/home/index.tsx:42:9");

        // Negative filter `-tick` and app scope filter `demo`
        let filtered = hub.build_view_data(
            &NetFilter::default(),
            &LogFilter {
                app: "demo".into(),
                query: "-tick role".into(),
                ..Default::default()
            },
            None,
        );
        assert_eq!(filtered["console"]["levelCounts"], json!({"info": 1}));
        let frows = filtered["console"]["rows"].as_array().unwrap();
        assert_eq!(frows.len(), 1);
        assert_eq!(frows[0]["json"]["role"], "admin");
    }

    #[test]
    fn network_sorting_tokens_body_search_image_preview_and_har_export() {
        let hub = InspectorHub::new_for_test();
        let fast_url = test_url("https", "api.local", "/v1/fast");
        let slow_url = test_url("https", "cdn.local", "/assets/logo.png");
        // 1x1 transparent PNG
        let png_bytes: Vec<u8> = vec![
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H',
            b'D', b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78,
            0x9c, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00,
            0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
        ];

        hub.ingest_network_event(json!({
            "type": "end",
            "id": 1,
            "owner": "demo",
            "kind": "fetch",
            "method": "POST",
            "url": fast_url,
            "time": 1_700_000_000_000u64,
            "status": 201,
            "outcome": "completed",
            "requestSentMs": 2.5,
            "ttfbMs": 8.0,
            "durationMs": 12.0,
            "requestBytes": 24,
            "responseBytes": 64,
            "requestHeaders": [["content-type", "application/json"]],
            "responseHeaders": [["content-type", "application/json"]],
            "requestBody": {"query": "needle_in_request"},
            "responseBody": {"secretCode": "ALPHA_99"},
        }));

        hub.ingest_view_fetch(ViewFetchObservation {
            id: 2,
            in_flight: false,
            appid: "demo".into(),
            page_path: "pages/home/index".into(),
            method: "GET".into(),
            url: slow_url,
            origin: ViewFetchOrigin::Network,
            started_ms: 1_700_000_000_100,
            ttfb_ms: Some(45.0),
            duration_ms: 185.0,
            status: Some(200),
            content_type: Some("image/png".into()),
            request_headers: vec![("user-agent".into(), "LingXia/1.0".into())],
            response_headers: vec![
                ("content-type".into(), "image/png".into()),
                ("x-lingxia-cache".into(), "HIT (fresh)".into()),
            ],
            response_bytes: png_bytes.len() as u64,
            response_body: png_bytes.clone(),
            response_body_truncated: false,
            error: None,
            cancelled: false,
        });

        // Sort by duration DESC puts `v-2` (185 ms) ahead of `n-1` (12 ms).
        let sorted = hub.build_view_data(
            &NetFilter {
                sort_by: "duration".into(),
                sort_dir: "desc".into(),
                ..Default::default()
            },
            &LogFilter::default(),
            Some("v-2"),
        );
        let rows = sorted["network"]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["id"], "v-2");
        assert_eq!(rows[0]["isCached"], true);
        assert_eq!(rows[0]["isImage"], true);
        assert_eq!(rows[1]["id"], "n-1");
        assert_eq!(
            sorted["network"]["selected"]["imagePreviewUrl"],
            format!("inspector://image/v-2?s={}", png_bytes.len())
        );
        assert_eq!(
            hub.get_response_image("v-2").unwrap().as_slice(),
            png_bytes.as_slice()
        );

        // Structured token + body search
        let body_hit = hub.build_view_data(
            &NetFilter {
                query: "method:POST -domain:cdn alpha_99".into(),
                search_bodies: true,
                ..Default::default()
            },
            &LogFilter::default(),
            None,
        );
        assert_eq!(body_hit["network"]["rows"].as_array().unwrap().len(), 1);

        // Filtering out `v-2` hides `network.selected` instead of showing a stale mismatched drawer.
        assert!(body_hit["network"]["selected"].is_null());
        let filtered_with_sel = hub.build_view_data(
            &NetFilter {
                query: "method:POST".into(),
                ..Default::default()
            },
            &LogFilter::default(),
            Some("v-2"),
        );
        assert!(filtered_with_sel["network"]["selected"].is_null());

        // Request vs. Response timing breakdown & Copy-for-Agent context
        let post_detail =
            hub.build_view_data(&NetFilter::default(), &LogFilter::default(), Some("n-1"));
        assert_eq!(post_detail["network"]["selected"]["requestSentMs"], 2.5);
        assert_eq!(post_detail["network"]["selected"]["waitingMs"], 5.5);
        assert_eq!(post_detail["network"]["selected"]["downloadMs"], 4.0);
        assert_eq!(sorted["network"]["selected"]["waitingMs"], 45.0);
        assert_eq!(sorted["network"]["selected"]["downloadMs"], 140.0);

        let entry = hub.get_request("n-1").unwrap();
        let agent_md = build_agent_request_context(&entry);
        assert!(agent_md.contains("### LingXia Network Request"));
        assert!(agent_md.contains("Request Sent 2.5ms"));
        assert!(agent_md.contains("Waiting (TTFB) 5.5ms"));
        assert!(agent_md.contains("ALPHA_99"));
    }

    #[test]
    fn jsc_module_stacks_non_frame_at_lines_and_logic_base64_image_dedup() {
        let hub = InspectorHub::new_for_test();
        let make_msg = |text: &str| LogMessage {
            timestamp_ms: 1_700_000_000_000,
            tag: LogTag::WebViewConsole,
            level: LogLevel::Error,
            appid: Some("demo".into()),
            plugin: None,
            path: Some("pages/home/index".into()),
            target: None,
            message: text.into(),
        };

        // Apple JSC top-level `module code@...` with Windows backslashes.
        hub.ingest_log_message(make_msg(
            "ReferenceError: foo is not defined\nmodule code@C:\\app\\pages\\home\\index.js:18:5",
        ));
        // Non-stack multi-line log with `admin@127.0.0.1:8080` must NOT be misclassified as a stack.
        hub.ingest_log_message(make_msg("Connected upstream\nadmin@127.0.0.1:8080"));

        let data = hub.build_view_data(&NetFilter::default(), &LogFilter::default(), None);
        let rows = data["console"]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["headline"], "ReferenceError: foo is not defined");
        assert_eq!(rows[0]["stackLines"], 1);
        assert_eq!(rows[0]["topFrame"], "pages/home/index.js:18:5");
        assert!(rows[1].get("stack").is_none());

        // Logic base64 PNG response deduplicates raw base64 out of `responseBody` and keeps `responseBodyIsJson == false`.
        let png_bytes: Vec<u8> = vec![
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H',
            b'D', b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78,
            0x9c, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00,
            0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
        ];
        let b64 = BASE64.encode(&png_bytes);
        hub.ingest_network_event(json!({
            "type": "end",
            "id": 77,
            "owner": "demo",
            "kind": "fetch",
            "method": "GET",
            "url": test_url("https", "cdn.local", "/badge.png"),
            "status": 200,
            "outcome": "completed",
            "responseBytes": png_bytes.len(),
            "responseBody": { "base64": b64 },
        }));
        let view = hub.build_view_data(&NetFilter::default(), &LogFilter::default(), Some("n-77"));
        let sel = &view["network"]["selected"];
        assert_eq!(sel["responseBodyIsJson"], false);
        assert_eq!(sel["responseBodyCopyable"], false);
        assert!(sel["responseBody"].is_null());
        assert!(
            sel["imagePreviewUrl"]
                .as_str()
                .unwrap()
                .starts_with("inspector://image/n-77")
        );
    }

    #[test]
    fn connection_setup_timings_and_reused_connection_flow_end_to_end() {
        let hub = InspectorHub::new_for_test();
        let url = test_url("https", "api.example", "/v2/data");
        // Fresh HTTPS connection: dns=10, tcp=20, tls=30 (setup=60), requestSent=65 (pure send=5), ttfb=100 (wait=35), total=140 (download=40)
        hub.ingest_network_event(json!({
            "type": "end",
            "id": 91,
            "owner": "demo",
            "kind": "fetch",
            "method": "POST",
            "url": url,
            "time": 1_700_000_000_000u64,
            "status": 200,
            "outcome": "completed",
            "dnsMs": 10.0,
            "connectMs": 20.0,
            "tlsMs": 30.0,
            "remoteAddr": "93.184.216.34:443",
            "requestSentMs": 65.0,
            "ttfbMs": 100.0,
            "durationMs": 140.0,
        }));
        // Reused keep-alive connection: no dns/tcp/tls, connectionReused=true
        hub.ingest_network_event(json!({
            "type": "end",
            "id": 92,
            "owner": "demo",
            "kind": "fetch",
            "method": "GET",
            "url": url,
            "time": 1_700_000_000_200u64,
            "status": 200,
            "outcome": "completed",
            "connectionReused": true,
            "remoteAddr": "93.184.216.34:443",
            "requestSentMs": 1.0,
            "ttfbMs": 21.0,
            "durationMs": 31.0,
        }));

        let view1 = hub.build_view_data(&NetFilter::default(), &LogFilter::default(), Some("n-91"));
        let sel1 = &view1["network"]["selected"];
        assert_eq!(sel1["dnsMs"], 10.0);
        assert_eq!(sel1["connectMs"], 20.0);
        assert_eq!(sel1["tlsMs"], 30.0);
        assert_eq!(sel1["connectionReused"], false);
        assert_eq!(sel1["remoteAddr"], "93.184.216.34:443");
        assert_eq!(sel1["requestSentMs"], 5.0);
        assert_eq!(sel1["waitingMs"], 35.0);
        assert_eq!(sel1["downloadMs"], 40.0);
        let row1 = &view1["network"]["rows"][0];
        assert!(row1["setupPct"].as_f64().unwrap() > 0.0);

        let md1 = build_agent_request_context(&hub.get_request("n-91").unwrap());
        assert!(md1.contains("DNS 10.0ms"));
        assert!(md1.contains("TCP 20.0ms"));
        assert!(md1.contains("TLS 30.0ms"));
        assert!(md1.contains("Request Sent 5.0ms"));
        assert!(md1.contains("Waiting (TTFB) 35.0ms"));

        let view2 = hub.build_view_data(&NetFilter::default(), &LogFilter::default(), Some("n-92"));
        let sel2 = &view2["network"]["selected"];
        assert_eq!(sel2["connectionReused"], true);
        assert!(sel2["dnsMs"].is_null());
        assert_eq!(sel2["requestSentMs"], 1.0);
        assert_eq!(sel2["waitingMs"], 20.0);
        assert_eq!(sel2["downloadMs"], 10.0);
        let md2 = build_agent_request_context(&hub.get_request("n-92").unwrap());
        assert!(md2.contains("Reused Conn"));
    }

    fn end_event(id: u64, extra: Value) -> Value {
        let mut event = json!({
            "type": "end",
            "id": id,
            "owner": "demo",
            "kind": "fetch",
            "method": "POST",
            "url": test_url("https", "api.local", "/v1"),
            "time": 1_700_000_000_000u64,
            "status": 200,
            "outcome": "completed",
            "durationMs": 50.0,
        });
        for (name, value) in extra.as_object().unwrap() {
            event[name] = value.clone();
        }
        event
    }

    fn view_fetch(id: u64) -> ViewFetchObservation {
        ViewFetchObservation {
            id,
            in_flight: true,
            appid: "demo".into(),
            page_path: "pages/home/index".into(),
            method: "GET".into(),
            url: test_url("https", "api.local", "/v1/page?token=hush"),
            origin: ViewFetchOrigin::Network,
            started_ms: 1_700_000_000_000,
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
        }
    }

    #[test]
    fn a_late_short_request_fits_the_waterfall() {
        let hub = InspectorHub::new_for_test();
        hub.ingest_network_event(end_event(1, json!({ "durationMs": 10_000.0 })));
        hub.ingest_network_event(end_event(
            2,
            json!({
                "time": 1_700_000_009_850u64,
                "connectMs": 45.0,
                "requestSentMs": 50.0,
                "ttfbMs": 100.0,
                "durationMs": 120.0,
            }),
        ));
        let data = hub.build_view_data(&NetFilter::default(), &LogFilter::default(), None);
        let row = &data["network"]["rows"][1];
        let total: f64 = ["startPct", "setupPct", "sendPct", "ttfbPct", "downloadPct"]
            .iter()
            .map(|name| row[*name].as_f64().unwrap())
            .sum();
        assert!(total <= 100.3, "{total}");
    }

    fn exact(body: &[u8], masked: bool) -> Value {
        json!({
            "url": test_url("https", "api.local", "/v1?token=hush"),
            "headers": [["authorization", "Bearer hush"]],
            "body": BASE64.encode(body),
            "bodyMasked": masked,
        })
    }

    #[test]
    fn replay_is_refused_when_it_would_not_repeat_the_request() {
        let hub = InspectorHub::new_for_test();
        let whole = exact(b"", false);
        let cases = [
            (json!({ "exact": whole }), true),
            (json!({}), false),
            (json!({ "exact": whole, "outcome": "inFlight" }), false),
            (json!({ "exact": whole, "origin": "mock" }), false),
            (json!({ "exact": whole, "outcome": "blocked" }), false),
            (
                json!({ "exact": whole, "outcome": "failed", "status": null }),
                false,
            ),
        ];
        for (at, (extra, replayable)) in cases.into_iter().enumerate() {
            let id = at as u64 + 1;
            hub.ingest_network_event(end_event(id, extra.clone()));
            let entry = hub.get_request(&format!("n-{id}")).unwrap();
            assert_eq!(replay_blocked(&entry).is_none(), replayable, "{extra}");
        }
        for (id, status) in [(1, Some(200)), (2, None)] {
            hub.ingest_view_fetch(ViewFetchObservation {
                in_flight: false,
                status,
                error: status.is_none().then(|| "URL is not allowed".into()),
                ..view_fetch(id)
            });
            let entry = hub.get_request(&format!("v-{id}")).unwrap();
            assert_eq!(replay_blocked(&entry).is_none(), status.is_some());
        }
    }

    #[test]
    fn the_exact_request_is_kept_out_of_what_is_shown_and_copied() {
        let hub = InspectorHub::new_for_test();
        hub.ingest_network_event(end_event(
            1,
            json!({
                "url": test_url("https", "api.local", "/v1?token=***"),
                "requestHeaders": [["authorization", "***"]],
                "requestBody": { "password": "***" },
                "exact": exact(br#"{"password":"hush"}"#, true),
            }),
        ));
        let entry = hub.get_request("n-1").unwrap();
        assert_eq!(
            entry.exact.as_ref().unwrap().body,
            br#"{"password":"hush"}"#
        );
        let shown = hub.build_view_data(&NetFilter::default(), &LogFilter::default(), Some("n-1"));
        for text in [
            shown.to_string(),
            build_curl(&entry),
            build_agent_request_context(&entry),
            format!("{entry:?}"),
        ] {
            assert!(!text.contains("hush"), "{text}");
        }
    }

    #[test]
    fn json_shaped_like_a_stand_in_is_shown_as_the_apps_own() {
        let hub = InspectorHub::new_for_test();
        let looks = json!({ "base64": "aGk=" });
        hub.ingest_network_event(end_event(
            1,
            json!({ "requestBody": looks, "responseBody": looks, "responseBodyLiteral": true }),
        ));
        let entry = hub.get_request("n-1").unwrap();
        assert_eq!(
            entry.request_body,
            Some(Body::Binary {
                bytes: 2,
                content_type: None
            })
        );
        assert_eq!(entry.response_body, Some(Body::Shown(looks)));
    }

    #[test]
    fn a_copied_curl_sends_what_the_app_sent() {
        let hub = InspectorHub::new_for_test();
        let url = test_url("https", "api.local", r#"/v1?q=[a]&f={"b":1}"#);
        // Neither the order nor the spacing survives parsing.
        let sent = r#"{ "b": 1.0, "a": "it's" }"#;
        hub.ingest_network_event(end_event(
            1,
            json!({
                "url": url,
                "requestHeaders": [["accept-encoding", "gzip"], ["x-empty", ""]],
                "requestBody": { "a": "it's", "b": 1.0 },
                "exact": exact(sent.as_bytes(), false),
            }),
        ));
        assert_eq!(
            build_curl(&hub.get_request("n-1").unwrap()),
            format!(
                "curl --globoff --compressed -X 'POST' '{url}' -H 'accept-encoding: gzip' \
                 -H 'x-empty;' -H 'content-type:' --data-raw '{}'",
                sent.replace('\'', r"'\''")
            )
        );
    }

    #[test]
    fn page_fetches_settle_as_aborted_or_with_their_status() {
        let hub = InspectorHub::new_for_test();
        hub.ingest_view_fetch(view_fetch(1));
        hub.ingest_view_fetch(ViewFetchObservation {
            in_flight: false,
            cancelled: true,
            duration_ms: 5.0,
            ..view_fetch(1)
        });
        let aborted = hub.get_request("v-1").unwrap();
        assert_eq!(aborted.outcome, "aborted");
        assert_eq!(aborted.duration_ms, Some(5.0));

        hub.ingest_view_fetch(ViewFetchObservation {
            in_flight: false,
            status: Some(404),
            error: Some("HTTP 404 Not Found".into()),
            ..view_fetch(2)
        });
        let missing = hub.get_request("v-2").unwrap();
        assert_eq!(
            (missing.status, missing.outcome.as_str()),
            (Some(404), "completed")
        );
        assert!(is_request_error(&missing));

        hub.ingest_view_fetch(ViewFetchObservation {
            in_flight: false,
            error: Some(format!("failed: {}", view_fetch(3).url)),
            ..view_fetch(3)
        });
        assert!(
            !hub.get_request("v-3")
                .unwrap()
                .error
                .unwrap()
                .contains("hush")
        );
    }

    #[test]
    fn a_request_cleared_in_flight_does_not_come_back() {
        let hub = InspectorHub::new_for_test();
        hub.ingest_network_event(end_event(1, json!({ "type": "request" })));
        hub.ingest_view_fetch(view_fetch(1));
        hub.clear_network();
        hub.ingest_network_event(end_event(1, json!({})));
        hub.ingest_view_fetch(ViewFetchObservation {
            in_flight: false,
            ..view_fetch(1)
        });
        assert!(hub.get_request("n-1").is_none());
        assert!(hub.get_request("v-1").is_none());
    }

    #[test]
    fn capture_rollover_keeps_the_open_request_until_deselected() {
        let hub = InspectorHub::new_for_test();
        hub.ingest_network_event(end_event(1, json!({"responseBody":"reading"})));
        hub.keep_open_request(Some("n-1"));
        for id in 2..=MAX_REQUESTS as u64 + 2 {
            hub.ingest_network_event(end_event(id, json!({})));
        }
        assert!(hub.get_request("n-1").unwrap().response_body.is_some());
        assert!(hub.get_request("n-3").is_none());
        hub.keep_open_request(None);
        hub.ingest_network_event(end_event(2000, json!({})));
        assert!(hub.get_request("n-1").is_none());
    }

    #[test]
    fn old_bodies_give_way_to_new_ones_past_the_budget() {
        let hub = InspectorHub::new_for_test();
        let body = "x".repeat(MAX_TOTAL_BODY_BYTES / 2);
        for id in 1..=3 {
            hub.ingest_network_event(end_event(id, json!({ "responseBody": body })));
        }
        let first = hub.get_request("n-1").unwrap();
        assert!(first.response_body.is_none() && first.body_note.is_some());
        assert!(hub.get_request("n-3").unwrap().response_body.is_some());
    }

    #[test]
    fn a_head_request_copies_as_curl_dash_i() {
        let hub = InspectorHub::new_for_test();
        hub.ingest_network_event(end_event(1, json!({ "method": "HEAD" })));
        assert!(build_curl(&hub.get_request("n-1").unwrap()).starts_with("curl -I '"));
    }
}
