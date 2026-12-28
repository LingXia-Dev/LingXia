//! Dev builds: the point a GPU page's `fetch` of an http(s) URL passes after the app's grant
//! and before the host's HTTP store, where test routes, scenarios and mocks may answer it as
//! they answer Logic's `fetch`.

use crate::LxApp;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

/// What a page's `fetch` receives: a body read whole, its status and type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewFetchResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub request_headers: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Time from sending the HTTP request until the response headers arrived.
    pub ttfb: Option<std::time::Duration>,
}

pub type ViewFetchResult = Result<ViewFetchResponse, lingxia_error::Error>;

/// Attribution of a synthetic response, including one that failed.
#[derive(Debug, Clone)]
pub struct ViewFetchAnswer {
    pub kind: &'static str,
    pub by: String,
}

/// The hook's verdict on one request.
pub enum ViewFetchStep {
    /// This is the answer; the network is never asked.
    Answer(ViewFetchResult, Option<ViewFetchAnswer>),
    /// The network answers; `then` sees what it brought and returns what the page gets.
    Network(Box<dyn FnOnce(ViewFetchResult) -> ViewFetchResult + Send>),
}

pub type ViewFetchFuture = Pin<Box<dyn Future<Output = ViewFetchStep> + Send>>;

/// Steers GPU pages' `fetch`; the automation runtime registers it.
pub trait ViewFetchHook: Send + Sync + 'static {
    /// `None` while nothing steers requests: the request goes as it would without the hook.
    fn intercept(&self, lxapp: &Arc<LxApp>, method: &str, url: &str) -> Option<ViewFetchFuture>;
}

static HOOK: OnceLock<Box<dyn ViewFetchHook>> = OnceLock::new();

/// Installs the hook once per process; a second registration is ignored.
#[doc(hidden)]
pub fn register_view_fetch_hook(hook: Box<dyn ViewFetchHook>) {
    let _ = HOOK.set(hook);
}

pub(crate) fn view_fetch_hook() -> Option<&'static dyn ViewFetchHook> {
    HOOK.get().map(|hook| hook.as_ref())
}

/// How a GPU View `fetch` was answered, for the Runner Inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewFetchOrigin {
    /// Remote HTTP(S) answered through the host HTTP store.
    Network,
    /// Answered locally from the lxapp package or managed `lx` URI storage.
    Local,
    /// Answered synthetically by a test route, scenario, or mock handler.
    Mock,
}

/// GPU View `fetch` lifecycle observation (in-flight start or final settlement) for the Runner Inspector.
#[derive(Debug, Clone)]
pub struct ViewFetchObservation {
    pub id: u64,
    pub in_flight: bool,
    pub appid: String,
    pub page_path: String,
    pub method: String,
    pub url: String,
    pub origin: ViewFetchOrigin,
    pub answer: Option<ViewFetchAnswer>,
    pub started_ms: u64,
    pub ttfb_ms: Option<f64>,
    pub duration_ms: f64,
    pub status: Option<u16>,
    pub content_type: Option<String>,
    pub request_headers: Vec<(String, String)>,
    pub response_headers: Vec<(String, String)>,
    pub response_bytes: u64,
    /// Up to 256 KiB of the response body for Inspector preview.
    pub response_body: Vec<u8>,
    pub response_body_truncated: bool,
    pub error: Option<String>,
    /// The page dropped the `fetch` (closed or aborted) before it settled.
    pub cancelled: bool,
}

pub type ViewFetchObserver = Arc<dyn Fn(ViewFetchObservation) + Send + Sync>;

static OBSERVER: OnceLock<ViewFetchObserver> = OnceLock::new();
static NEXT_VIEW_FETCH_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_view_fetch_id() -> u64 {
    NEXT_VIEW_FETCH_ID.fetch_add(1, Ordering::Relaxed)
}

/// Installs a process-wide GPU View `fetch` observer (Runner Inspector).
#[doc(hidden)]
pub fn register_view_fetch_observer(observer: ViewFetchObserver) {
    let _ = OBSERVER.set(observer);
}

pub(crate) fn view_fetch_observer() -> Option<&'static ViewFetchObserver> {
    OBSERVER.get()
}

/// An in-flight `fetch` the observer was told of. Dropped unsettled, it reports the cancel.
pub(crate) struct PendingViewFetch {
    observer: &'static ViewFetchObserver,
    observation: Option<ViewFetchObservation>,
    at: std::time::Instant,
}

impl PendingViewFetch {
    pub(crate) fn start(
        observer: &'static ViewFetchObserver,
        observation: ViewFetchObservation,
        at: std::time::Instant,
    ) -> Self {
        observer(observation.clone());
        Self {
            observer,
            observation: Some(observation),
            at,
        }
    }

    pub(crate) fn settle(&mut self) {
        self.observation = None;
    }
}

impl Drop for PendingViewFetch {
    fn drop(&mut self) {
        if let Some(mut observation) = self.observation.take() {
            observation.in_flight = false;
            observation.cancelled = true;
            observation.duration_ms = (self.at.elapsed().as_secs_f64() * 10_000.0).round() / 10.0;
            (self.observer)(observation);
        }
    }
}

/// Observer invoked whenever an lxapp cold-restarts, restarts, or relaunches.
pub type AppResetObserver = Arc<dyn Fn(&str) + Send + Sync>;

static APP_RESET_OBSERVER: OnceLock<AppResetObserver> = OnceLock::new();

/// Installs a process-wide lxapp reset observer (used by Runner Inspector's `Preserve` toggle).
#[doc(hidden)]
pub fn register_app_reset_observer(observer: AppResetObserver) {
    let _ = APP_RESET_OBSERVER.set(observer);
}

pub(crate) fn notify_app_reset(appid: &str) {
    if let Some(observer) = APP_RESET_OBSERVER.get() {
        observer(appid);
    }
}
