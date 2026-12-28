//! Native web flows end on a callback URL in a page's `<webview>`.
//!
//! A page is handed an opaque source and learns nothing else: no URL, no title, no message. The
//! first of callback, removal, crash and a dropped handle ends the flow, before its view is
//! taken down, and nothing the view still does is heard after that.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use lingxia_webview::url_callback::CallbackUrl;
use lingxia_webview::{
    DocumentGeneration, IncomingWebMessage, LogLevel, NativeWebViewId, NavigationEvent,
    NavigationId, NavigationPolicy, NavigationRequest, NewWindowPolicy, WebView, WebViewDelegate,
    WebViewStateChange,
};
use tokio::sync::oneshot;

use super::account::Account;
use super::config::PageRenderer;
use super::embedded_document::{EmbeddedErrorCode, EmbeddedSourceError, answered_with_download};
use super::visit::PageVisit;
use super::{PageInstance, PageInstanceInner};
use crate::web_navigation::{Address, LeaveGate, Step, is_secure};

const SOURCE_PREFIX: &str = "lx-web-flow:";
const LOAD_FAILED: &str = "the web page could not be loaded";

/// How long a dev session waits before it says that no `<webview>` shows the web flow.
const UNSHOWN: Duration = Duration::from_secs(10);

/// How a web flow ended without its callback.
///
/// As a [`lingxia_error::Error`], `Closed` is `E_ABORT`, which a page need not show, `Crashed` is
/// `E_INVALID_STATE` (`webviewCrashed`) and `Unavailable` is `E_NOT_SUPPORTED`
/// (`webviewUnsupported`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WebFlowEnd {
    /// The page removed the web view, the page ended, or native code canceled the flow.
    #[error("the web flow was closed before its callback")]
    Closed,
    /// The process that rendered it died.
    #[error("the web flow's process ended before its callback")]
    Crashed,
    /// The device could not create the web view.
    #[error("this device could not show the web flow")]
    Unavailable,
}

impl From<WebFlowEnd> for lingxia_error::Error {
    fn from(end: WebFlowEnd) -> Self {
        let message = end.to_string();
        match end {
            WebFlowEnd::Closed => Self::new(lingxia_error::code::ABORT, message),
            WebFlowEnd::Crashed => Self::invalid_state(message).with_reason("webviewCrashed"),
            WebFlowEnd::Unavailable => {
                Self::not_supported(message).with_reason("webviewUnsupported")
            }
        }
    }
}

/// What a web flow opens, and the navigation that finishes it.
pub struct WebFlowRequest {
    start_url: String,
    callback_url: String,
}

impl WebFlowRequest {
    /// `start_url` is `https`; `http` only to this machine or in a dev session.
    ///
    /// `callback_url` may have any scheme; one of the app's own is the safest, since no web server
    /// ever sees it. A navigation matches it whatever its query, fragment and trailing `/`, from
    /// the page itself or a frame inside it, so check the `state` it carries. The site must arrive
    /// there by a link, a redirect or a script. A form sent there ends the flow too, and hands
    /// over the address without the form's fields.
    ///
    /// On Android two ways inside a frame are not noticed, and the flow stays open: a redirect
    /// to an `http(s)` callback, which reaches its server, and a form sent to one of the app's own
    /// scheme.
    pub fn new(start_url: impl Into<String>, callback_url: impl Into<String>) -> Self {
        Self {
            start_url: start_url.into(),
            callback_url: callback_url.into(),
        }
    }

    fn checked(self) -> Result<(String, CallbackUrl), lingxia_error::Error> {
        if !is_secure(&self.start_url, crate::is_dev_session()) {
            return Err(lingxia_error::Error::invalid_arg(
                "`start_url` must be an absolute https URL",
            ));
        }
        let callback = CallbackUrl::parse(&self.callback_url).ok_or_else(|| {
            lingxia_error::Error::invalid_arg("`callback_url` must be absolute, with a scheme")
        })?;
        Ok((self.start_url, callback))
    }
}

/// A single-use web flow. Dropping it ends the flow and clears the page's `<webview>`.
#[must_use = "Dropping the web flow ends it and clears the page's `<webview>`."]
pub struct WebFlow {
    shown: Arc<EmbeddedFlow>,
    result: oneshot::Receiver<Outcome>,
}

impl WebFlow {
    /// The opaque `src` for one `<webview>` on this page.
    pub fn source(&self) -> &str {
        &self.shown.source
    }

    /// The whole callback URL, or how the flow ended without one. Dropping the future ends
    /// the flow.
    ///
    /// The address is the engine's: after a redirect it may keep the `#…` of the page before, so
    /// parse it (`Url::parse(&callback)?.query_pairs()`) instead of splitting it at `?`.
    pub async fn wait(mut self) -> Result<String, WebFlowEnd> {
        (&mut self.result).await.unwrap_or(Err(WebFlowEnd::Closed))
    }
}

impl Drop for WebFlow {
    fn drop(&mut self) {
        self.shown.end(Err(WebFlowEnd::Closed));
    }
}

/// Embed a native web flow in a GPU View page. For a WebView lxapp, open a plugin's
/// GPU View page with `plugin_page::open` and pass its `.page()`.
///
/// Send [`WebFlow::source`] to the page for its `<webview>`, then await [`WebFlow::wait`].
///
/// `page` is one that called through `page.native`, or one native code opened. The source is good
/// for one `<webview>` of that page, once; anywhere else that `<webview>` fails with
/// `E_PERMISSION_DENIED` (`sourceNotGranted`). To start over, embed again.
///
/// The flow starts signed in nowhere, keeps its cookies to itself and loses them when it
/// closes. Two platforms differ. On HarmonyOS all embedded documents of the app share one session,
/// an ordinary `<webview>` beside this one included: starting or ending a web flow signs
/// the others out, and what a site keeps in IndexedDB is not cleared. An Android WebView older than
/// 119 shares its cookies with every web view of the app and keeps them, so the provider may
/// remember the last account there.
///
/// New windows load in place. Sites that require `window.opener` cannot use this flow. The view
/// refuses camera, microphone, downloads, file selection and location when the engine asks.
/// Apple systems do not ask about location. Windows and iOS before 18.4 can still show a file
/// picker. A visible flow can open another app once at the start and once per tap or key press.
///
/// The flow ends when its page leaves the page stack or the lxapp ends. A close of the lxapp
/// takes every page off it but the first one and the tabs, which wait for the person to return:
/// put a time limit of your own on [`WebFlow::wait`].
///
/// `E_INVALID_ARG` for a URL it cannot use, `E_NOT_SUPPORTED` for a page that is no GPU View,
/// `E_INVALID_STATE` once the page has ended.
pub fn embed(page: &PageVisit, request: WebFlowRequest) -> Result<WebFlow, lingxia_error::Error> {
    let (start_url, callback) = request.checked()?;
    let ended = || lingxia_error::Error::invalid_state("the page has ended");
    let (page, entry) = page.target().ok_or_else(ended)?;
    if page.renderer() != PageRenderer::Gpu {
        return Err(lingxia_error::Error::not_supported(format!(
            "`web_flow::embed` needs a GPU View page. `{}` is a WebView page. \
             For a WebView lxapp, open a plugin's GPU View page with `plugin_page::open` and pass its `.page()`.",
            page.path()
        )));
    }
    let (flow, result) = EmbeddedFlow::new(&page.inner, start_url, callback);
    let mut flows = page.web_flows();
    if page.inner.ended_entries.load(Ordering::SeqCst) != entry {
        return Err(ended());
    }
    flows.0.push(Arc::clone(&flow));
    drop(flows);
    if crate::is_dev_session() {
        warn_if_unshown(&page, &flow);
    }
    Ok(WebFlow {
        shown: flow,
        result,
    })
}

/// A page that forgot its `<webview>` leaves native code waiting without a word.
fn warn_if_unshown(page: &PageInstance, flow: &Arc<EmbeddedFlow>) {
    let app = page.owning_lxapp();
    let path = page.path();
    let name = app.config().page_name_by_path(&path).unwrap_or(path);
    let appid = app.appid.clone();
    let flow = Arc::downgrade(flow);
    std::mem::drop(crate::executor::spawn(async move {
        tokio::time::sleep(UNSHOWN).await;
        if flow.upgrade().is_some_and(|flow| flow.is_unshown()) {
            crate::warn!(
                "page `{name}` received a web flow {} s ago and no `<webview>` shows it",
                UNSHOWN.as_secs()
            )
            .with_appid(appid);
        }
    }));
}

/// Whether native code owns what a `<webview>` with this `src` shows.
#[doc(hidden)]
pub fn is_web_flow_source(src: &str) -> bool {
    src.trim_start().starts_with(SOURCE_PREFIX)
}

/// A web flow needs its own view.
pub(super) fn not_granted() -> EmbeddedSourceError {
    EmbeddedSourceError {
        code: EmbeddedErrorCode::NotGranted,
        message: "this `src` needs a `<webview>` of its own".to_string(),
    }
}

pub(super) fn load_failed() -> EmbeddedSourceError {
    EmbeddedSourceError {
        code: EmbeddedErrorCode::Network,
        message: LOAD_FAILED.to_string(),
    }
}

fn opens_app() -> EmbeddedSourceError {
    EmbeddedSourceError {
        code: EmbeddedErrorCode::OpensApp,
        message: "the web flow leads to another app".to_string(),
    }
}

/// The web flows of this page visit.
#[derive(Default)]
pub(super) struct PageFlows(Vec<Arc<EmbeddedFlow>>);

impl PageFlows {
    /// Gives `source` to the `<webview>` node `node_id`, which alone may show it from then on.
    /// `page_id` is the page asking. An error says why it may not have it.
    fn claim(
        &self,
        source: &str,
        node_id: &str,
        page_id: &str,
    ) -> Result<Arc<EmbeddedFlow>, &'static str> {
        const ENDED: &str = "has ended; embed again";
        let source = source.trim();
        let Some(flow) = self.0.iter().find(|flow| flow.source == source) else {
            let owner = source
                .strip_prefix(SOURCE_PREFIX)
                .and_then(|name| name.rsplit_once('.'))
                .map(|(page_id, _)| page_id);
            return Err(match owner {
                Some(owner) if owner == page_id => ENDED,
                Some(_) => "belongs to another page",
                None => "is unknown",
            });
        };
        let mut state = flow.lock();
        match &state.place {
            Place::Nowhere if flow.wait.is_over() => return Err(ENDED),
            Place::Nowhere => state.place = Place::In(node_id.to_string()),
            Place::In(shown_by) if shown_by == node_id => {}
            Place::In(_) => {
                return Err(
                    "is shown by another `<webview>`; move it with one `useWebView()` handle",
                );
            }
            Place::Left => return Err("was already shown once; embed again"),
        }
        drop(state);
        Ok(Arc::clone(flow))
    }

    /// The flow shown by `node_id` cannot be reused.
    fn take_from(&self, node_id: &str) -> Option<Arc<EmbeddedFlow>> {
        let shown = |flow: &&Arc<EmbeddedFlow>| matches!(&flow.lock().place, Place::In(shown_by) if shown_by == node_id);
        let flow = self.0.iter().find(shown)?;
        flow.lock().place = Place::Left;
        Some(Arc::clone(flow))
    }
}

impl PageInstance {
    fn web_flows(&self) -> MutexGuard<'_, PageFlows> {
        self.inner
            .web_flows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The first mounted `<webview>` claims the source.
    pub fn claim_web_flow(&self, source: &str, node_id: &str) -> bool {
        self.claimed_web_flow(source, node_id).is_ok()
    }

    pub(super) fn claimed_web_flow(
        &self,
        source: &str,
        node_id: &str,
    ) -> Result<Arc<EmbeddedFlow>, EmbeddedSourceError> {
        self.web_flows()
            .claim(source, node_id, self.inner.id.as_str())
            .map_err(|why| EmbeddedSourceError {
                code: EmbeddedErrorCode::NotGranted,
                message: format!("this `src` {why}"),
            })
    }

    /// End the flow on unmount, even if the view is destroyed later.
    pub fn release_web_flow(&self, node_id: &str) {
        let released = self.web_flows().take_from(node_id);
        if let Some(flow) = released {
            flow.end(Err(WebFlowEnd::Closed));
        }
    }

    /// Ends every flow of this entry. `count` runs under the lock `embed` takes, so `embed`
    /// meets either the entry or its end.
    pub(super) fn end_web_flows(&self, count: impl FnOnce()) {
        let ended = {
            let mut flows = self.web_flows();
            count();
            std::mem::take(&mut *flows)
        };
        for flow in ended.0 {
            flow.end(Err(WebFlowEnd::Closed));
        }
    }
}

/// A web flow as a route test sees it, in place of the web view that would show it.
#[cfg(feature = "testing")]
#[doc(hidden)]
pub struct TestWebFlow(Arc<EmbeddedFlow>);

#[cfg(feature = "testing")]
impl TestWebFlow {
    /// Shows `source` on `page`; an error says why the page may not.
    pub fn show(page: &PageInstance, source: &str) -> Result<Self, String> {
        page.claimed_web_flow(source, source)
            .map(Self)
            .map_err(|refused| refused.message)
    }

    /// The flow goes to `url`. Whether that ended it.
    pub fn goes_to(&self, url: &str) -> bool {
        self.0
            .on_navigation(&NavigationRequest::new(url, false, true));
        self.0.wait.is_over()
    }

    pub fn close(self) {
        self.0.end(Err(WebFlowEnd::Closed));
    }

    pub fn crash(self) {
        self.0.end(Err(WebFlowEnd::Crashed));
    }
}

#[cfg(test)]
impl PageInstance {
    /// Whether the flow of `source`, opened in the `<webview>` node `node_id`, loads `url`.
    pub(crate) fn web_flow_loads_for_test(&self, source: &str, node_id: &str, url: &str) -> bool {
        let flow = self.claimed_web_flow(source, node_id).unwrap();
        let account = Account::new(
            source,
            url,
            None,
            &mut Default::default(),
            Default::default(),
        );
        flow.tell(&account);
        flow.loads(url, Asked::Document, false)
    }
}

type Outcome = Result<String, WebFlowEnd>;

/// A wait for the navigation to a callback URL. Whatever comes first ends it, once.
#[derive(Debug)]
struct CallbackWait {
    callback: CallbackUrl,
    /// Taken by whatever ends the wait.
    waiting: Mutex<Option<oneshot::Sender<Outcome>>>,
}

impl CallbackWait {
    fn new(callback: CallbackUrl) -> (Self, oneshot::Receiver<Outcome>) {
        let (sender, receiver) = oneshot::channel();
        let waiting = Mutex::new(Some(sender));
        (Self { callback, waiting }, receiver)
    }

    fn waiting(&self) -> MutexGuard<'_, Option<oneshot::Sender<Outcome>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_over(&self) -> bool {
        self.waiting().is_none()
    }

    /// Ends the wait with `outcome`. Only the first call does anything, and answers `true`.
    fn end(&self, outcome: Outcome) -> bool {
        let Some(sender) = self.waiting().take() else {
            return false;
        };
        let _ = sender.send(outcome);
        true
    }

    /// Whether the document goes on to `url`. Its callback ends the wait here, whichever frame
    /// asked, and after that it goes nowhere.
    fn goes_on_to(&self, url: &str) -> bool {
        if self.callback.matches(url) {
            self.end(Ok(url.trim().to_string()));
        }
        !self.is_over()
    }
}

/// New windows load in place. Only the top level can open another app.
fn flow_step(url: &str, top_level: bool) -> Step {
    match Address::of(url) {
        Address::Web if !top_level || is_secure(url, crate::is_dev_session()) => Step::Load,
        Address::Blank | Address::Inline if !top_level => Step::Load,
        Address::App(address) if top_level => Step::Leave(address),
        _ => Step::Cancel,
    }
}

pub(super) struct EmbeddedFlow {
    source: String,
    page: Weak<PageInstanceInner>,
    wait: CallbackWait,
    gate: LeaveGate,
    state: Mutex<State>,
}

struct State {
    /// Gone once the flow has ended.
    start_url: Option<String>,
    place: Place,
    view: Weak<WebView>,
    /// What its page knows of it, once a `<webview>` shows it.
    account: Option<Arc<Account>>,
}

/// What a load is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Document,
    Frame,
    /// A new window, which opens in place of the flow.
    Window,
}

/// Which `<webview>` owns the flow.
enum Place {
    Nowhere,
    In(String),
    /// Its `<webview>` is gone, or shows something else.
    Left,
}

impl EmbeddedFlow {
    fn new(
        page: &Arc<PageInstanceInner>,
        start_url: String,
        callback: CallbackUrl,
    ) -> (Arc<Self>, oneshot::Receiver<Outcome>) {
        let page_id = page.id.as_str();
        Self::for_page(Arc::downgrade(page), page_id, start_url, callback)
    }

    fn for_page(
        page: Weak<PageInstanceInner>,
        page_id: &str,
        start_url: String,
        callback: CallbackUrl,
    ) -> (Arc<Self>, oneshot::Receiver<Outcome>) {
        let (wait, result) = CallbackWait::new(callback);
        let id = uuid::Uuid::new_v4().simple();
        let flow = Self {
            source: format!("{SOURCE_PREFIX}{page_id}.{id}"),
            page,
            wait,
            gate: LeaveGate::default(),
            state: Mutex::new(State {
                start_url: Some(start_url),
                place: Place::Nowhere,
                view: Weak::new(),
                account: None,
            }),
        };
        (Arc::new(flow), result)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn start_url(&self) -> Option<String> {
        self.lock().start_url.clone()
    }

    fn is_unshown(&self) -> bool {
        !self.wait.is_over() && matches!(self.lock().place, Place::Nowhere)
    }

    /// Its view exists. `false` when the flow ended first, and then nothing loads in it.
    pub(super) fn attach(&self, view: &Arc<WebView>) -> bool {
        self.lock().view = Arc::downgrade(view);
        !self.wait.is_over()
    }

    /// The page hears through `account` what becomes of the flow, its end too when that came
    /// first.
    pub(super) fn tell(&self, account: &Arc<Account>) {
        self.lock().account = Some(Arc::clone(account));
        if self.wait.is_over() {
            account.end();
        }
    }

    pub(super) fn account(&self) -> Option<Arc<Account>> {
        self.lock().account.clone()
    }

    /// Ends the flow with `outcome`. Only the first call does anything, and answers `true`.
    pub(super) fn end(&self, outcome: Outcome) -> bool {
        let ended = self.wait.end(outcome);
        if ended {
            self.tell_end();
        }
        ended
    }

    /// Native code has its outcome: the page hears that there is nothing to see any more.
    fn tell_end(&self) {
        self.lock().start_url = None;
        self.end_js_dialogs();
        if let Some(account) = self.account() {
            account.end();
        }
    }

    /// The page loads again what failed, which opens the flow a second time.
    pub(super) fn reopens(&self) {
        if let Some(account) = self.account()
            && account.screen().has_failed()
        {
            self.gate.acted();
        }
    }

    fn end_js_dialogs(&self) {
        let view = self.lock().view.upgrade();
        if let Some(view) = view {
            view.end_js_dialogs();
        }
    }

    /// Whether the flow loads `url`. Its callback ends it here, whichever frame asked.
    fn loads(&self, url: &str, asked: Asked, sends_form: bool) -> bool {
        if self.wait.is_over() {
            return false;
        }
        if !self.wait.goes_on_to(url) {
            self.tell_end();
            return false;
        }
        let account = self.account();
        // The flow goes on when it only got no window.
        let refused = |why| {
            if asked == Asked::Document
                && let Some(account) = &account
            {
                account.refused(url, why);
            }
        };
        match flow_step(url, asked != Asked::Frame) {
            Step::Load => {
                if asked != Asked::Frame
                    && let Some(account) = &account
                {
                    account.allowed(url, sends_form);
                }
                true
            }
            Step::Cancel => {
                self.log_blocked("navigation", url);
                refused(load_failed());
                false
            }
            Step::Leave(address) => {
                let may_leave = account
                    .as_ref()
                    .is_some_and(|account| account.screen().may_leave());
                refused(opens_app());
                if let Some(page) = self.page.upgrade().map(PageInstance::from_inner) {
                    let on_screen = may_leave && page.is_visible();
                    self.gate.leave(&page.owning_lxapp(), on_screen, address);
                }
                false
            }
        }
    }

    pub(super) fn on_navigation(&self, request: &NavigationRequest) -> NavigationPolicy {
        let asked = if request.is_main_frame {
            Asked::Document
        } else {
            Asked::Frame
        };
        if self.loads(&request.url, asked, request.sends_form) {
            NavigationPolicy::Allow
        } else {
            NavigationPolicy::Cancel
        }
    }

    /// Judged here, not left to [`Self::on_navigation`]: a load the host starts itself does not
    /// reach it on Android.
    pub(super) fn on_new_window(&self, url: &str) -> NewWindowPolicy {
        if self.loads(url, Asked::Window, false) {
            NewWindowPolicy::LoadInSelf
        } else {
            NewWindowPolicy::Cancel
        }
    }

    pub(super) fn on_download_blocked(&self, url: &str) {
        if !self.wait.is_over() {
            self.log_blocked("download", url);
            if let Some(account) = self.account() {
                account.refused(url, answered_with_download());
            }
        }
    }

    fn log_blocked(&self, what: &str, url: &str) {
        crate::info!(
            "a web flow native code owns had a {what} blocked: {}",
            lingxia_webview::url_without_address(url)
        );
    }
}

/// Tells the page how its flow fares, and nothing of what it is.
pub(super) struct EmbeddedFlowDelegate {
    pub flow: Arc<EmbeddedFlow>,
    pub account: Arc<Account>,
}

impl WebViewDelegate for EmbeddedFlowDelegate {
    fn on_navigation_event(&self, event: NavigationEvent) {
        // The load an intercepted callback leaves behind fails a moment later.
        if !self.flow.wait.is_over() {
            self.account.on_navigation_event(event);
        }
    }

    fn on_document_committed(
        &self,
        _native_view: NativeWebViewId,
        _generation: DocumentGeneration,
        navigation_id: NavigationId,
    ) {
        if !self.flow.wait.is_over() {
            self.account.on_document_committed(navigation_id);
        }
    }

    fn on_loading_ended(&self, _native_view: NativeWebViewId) {
        if !self.flow.wait.is_over() {
            self.account.on_loading_ended();
        }
    }

    fn on_webview_state_change(&self, change: WebViewStateChange) {
        if !self.flow.wait.is_over() {
            self.account.on_state_change(change);
        }
    }

    fn on_web_content_process_terminated(&self, _native_view: NativeWebViewId) {
        self.flow.end(Err(WebFlowEnd::Crashed));
    }

    fn on_person_acted(&self) {
        self.flow.gate.acted();
    }

    fn handle_post_message(&self, _message: IncomingWebMessage) {}

    fn log(&self, _level: LogLevel, _message: &str) {
        // Its console may hold anything the document knows.
    }
}

#[cfg(test)]
#[path = "web_flow_tests.rs"]
mod tests;
