//! Dev builds: the point a GPU page's `fetch` of an http(s) URL passes after the app's grant
//! and before the host's HTTP store, where test routes, scenarios and mocks may answer it as
//! they answer Logic's `fetch`.

use crate::LxApp;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

/// What a page's `fetch` receives: a body read whole, its status and type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewFetchResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

pub type ViewFetchResult = Result<ViewFetchResponse, lingxia_error::Error>;

/// The hook's verdict on one request.
pub enum ViewFetchStep {
    /// This is the answer; the network is never asked.
    Answer(ViewFetchResult),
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
