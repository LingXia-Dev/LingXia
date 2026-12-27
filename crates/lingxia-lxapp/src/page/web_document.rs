//! Web documents native code owns, each finished by the navigation to a callback URL: in a page's
//! `<webview>` ([`grant`]), or in a window of the framework's own ([`open`]).
//!
//! A page is handed an opaque source and learns nothing else: no URL, no title, no message. The
//! first of callback, removal, crash and a dropped handle ends the document, before its view is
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
use crate::lxapp::LxApp;
use crate::web_navigation::{CallbackWait, LeaveGate, Outcome, Step, granted_step, is_secure};

const SOURCE_PREFIX: &str = "lx-web-document:";
const LOAD_FAILED: &str = "the web page could not be loaded";

/// How long a dev session waits before it says that no `<webview>` shows a granted source.
const UNSHOWN: Duration = Duration::from_secs(10);

/// How a web document ended without its callback.
///
/// As a [`lingxia_error::Error`], `Closed` is `E_ABORT`, which a page need not show, `Crashed` is
/// `E_INVALID_STATE` (`webviewCrashed`) and `Unavailable` is `E_NOT_SUPPORTED`
/// (`webviewUnsupported`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WebDocumentEnd {
    /// It went away: the page removed it or ended, or the person dismissed the window.
    #[error("the web document was closed before its callback")]
    Closed,
    /// The process that rendered it died.
    #[error("the web document's process ended before its callback")]
    Crashed,
    /// This device could not show it: it has no working web view or, on Android at a cold start, no
    /// screen of `app` came within ten seconds.
    #[error("this device could not show the web document")]
    Unavailable,
}

impl From<WebDocumentEnd> for lingxia_error::Error {
    fn from(end: WebDocumentEnd) -> Self {
        let message = end.to_string();
        match end {
            WebDocumentEnd::Closed => Self::new(lingxia_error::code::ABORT, message),
            WebDocumentEnd::Crashed => Self::invalid_state(message).with_reason("webviewCrashed"),
            WebDocumentEnd::Unavailable => {
                Self::not_supported(message).with_reason("webviewUnsupported")
            }
        }
    }
}

/// What a web document opens, and the navigation that finishes it.
pub struct WebDocumentRequest {
    start_url: String,
    callback_url: String,
}

impl WebDocumentRequest {
    /// `start_url` is `https`; `http` only to this machine or in a dev session.
    ///
    /// `callback_url` may have any scheme; one of the app's own is the safest, since no web server
    /// ever sees it. A navigation matches it whatever its query, fragment and trailing `/`, from
    /// the page itself or a frame inside it, so check the `state` it carries. The site must arrive
    /// there by a link, a redirect or a script. A form sent there ends the document too, and hands
    /// over the address without the form's fields.
    ///
    /// On Android two ways inside a frame are not noticed, and the document stays open: a redirect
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

/// A web document of native code's, for one use. Dropping it ends the document and closes its
/// window; a page's `<webview>` that showed it is empty then.
#[must_use = "dropping it ends the document"]
pub struct WebDocument {
    shown: Shown,
    result: oneshot::Receiver<Outcome>,
}

enum Shown {
    InPage(Arc<GrantedDocument>),
    InWindow {
        app: Weak<LxApp>,
        surface_id: String,
    },
}

impl WebDocument {
    /// The whole callback URL, or how the document ended without one. Dropping the future ends
    /// the document.
    ///
    /// The address is the engine's: after a redirect it may keep the `#…` of the page before, so
    /// parse it (`Url::parse(&callback)?.query_pairs()`) instead of splitting it at `?`.
    pub async fn wait(mut self) -> Result<String, WebDocumentEnd> {
        (&mut self.result)
            .await
            .unwrap_or(Err(WebDocumentEnd::Closed))
    }
}

impl Drop for WebDocument {
    fn drop(&mut self) {
        match &self.shown {
            Shown::InPage(document) => {
                document.end(Err(WebDocumentEnd::Closed));
            }
            Shown::InWindow { app, surface_id } => {
                // An lxapp that is gone took its windows with it.
                if let Some(app) = app.upgrade() {
                    let _ = app.close_surface(surface_id, "programmatic");
                }
            }
        }
    }
}

/// Let `page` show a web document native code owns: `request.start_url` until it navigates to
/// `request.callback_url`. Answers the `src` for the page's `<webview>` and the document: hand the
/// source to the page first, then wait.
///
/// `page` is one that called through `page.native`, or one native code opened. The source is good
/// for one `<webview>` of that page, once; anywhere else that `<webview>` fails with
/// `E_PERMISSION_DENIED` (`sourceNotGranted`). To start over, grant again.
///
/// The document starts signed in nowhere, keeps its cookies to itself and loses them when it
/// closes. Two platforms differ. On HarmonyOS all embedded documents of the app share one session,
/// an ordinary `<webview>` beside this one included: opening or ending one of native code's signs
/// the others out, and what a site keeps in IndexedDB is not cleared. An Android WebView older than
/// 119 shares its cookies with every web view of the app and keeps them, so the provider may
/// remember the last account there.
///
/// It opens new windows in place, so a provider that needs `window.opener` does not work in it,
/// and it gets no camera, microphone, file picker or download, and no location except on Apple's
/// systems, which do not ask the host. A link to another app opens that app while the document is
/// on screen: one for opening the document, and one more for each tap or key of the person in it.
///
/// The document ends when its page leaves the page stack or the lxapp ends. A close of the lxapp
/// takes every page off it but the first one and the tabs, which wait for the person to return:
/// put a time limit of your own on [`WebDocument::wait`]. The window of [`open`] always ends with
/// that close.
///
/// `E_INVALID_ARG` for a URL it cannot use, `E_NOT_SUPPORTED` for a page that is no GPU View,
/// `E_INVALID_STATE` once the page has ended.
pub fn grant(
    page: &PageVisit,
    request: WebDocumentRequest,
) -> Result<(String, WebDocument), lingxia_error::Error> {
    let (start_url, callback) = request.checked()?;
    let ended = || lingxia_error::Error::invalid_state("the page has ended");
    let (page, entry) = page.target().ok_or_else(ended)?;
    if page.renderer() != PageRenderer::Gpu {
        return Err(lingxia_error::Error::not_supported(
            "a `<webview>` needs a GPU View page",
        ));
    }
    let (document, result) = GrantedDocument::new(&page.inner, start_url, callback);
    let mut documents = page.web_documents();
    if page.inner.ended_entries.load(Ordering::SeqCst) != entry {
        return Err(ended());
    }
    documents.0.push(Arc::clone(&document));
    drop(documents);
    if crate::is_dev_session() {
        warn_if_unshown(&page, &document);
    }
    let source = document.source.clone();
    let shown = Shown::InPage(document);
    Ok((source, WebDocument { shown, result }))
}

/// Show `request.start_url` in a window over `app` until it navigates to `request.callback_url`,
/// for native code that has no page of its own to [`grant`] it to, or only a WebView page: a sheet
/// on a phone or a tablet, a dialog on a desktop. A strip above the document has a close button.
///
/// On a desktop the window shows and hides with `app`, and runs on while hidden. Opened while
/// something else is in front, a browser tab say, it starts unseen and shows once `app` is there.
/// Over a page of [`plugin_page::open`](crate::plugin_page::open) it shows above that page and
/// closes with it.
///
/// Its cookies are those of a granted document. A link that wants a new window opens in the system
/// browser, and one to another app opens that app. The person closing the window, or `app`, ends
/// the document. An Escape the document had no use for closes the window too.
///
/// Every address it shows itself is `https`, as the first. It gets no camera and no microphone, so
/// a sign-in that checks a face cannot finish in it. It downloads nothing and takes no files,
/// though Windows, and iOS before 18.4, let nobody refuse their file picker.
///
/// `E_INVALID_ARG` for a URL it cannot use, `E_INVALID_STATE` while `app` is closed (`appClosed`) or
/// the system cannot show the window over it (`appNotShown`): on Android, while an `app` other than
/// home is not on screen. iOS and HarmonyOS show it over the lxapp that is. At a cold start of an
/// Android host it waits for the first screen, and ends as [`WebDocumentEnd::Unavailable`] when none
/// that it may show over came within ten seconds.
pub fn open(app: &LxApp, request: WebDocumentRequest) -> Result<WebDocument, lingxia_error::Error> {
    let (start_url, callback) = request.checked()?;
    let (callback, result) = CallbackWait::new(callback);
    let surface_id = app.open_callback_window(start_url, callback)?;
    let app = Arc::downgrade(&app.clone_arc());
    let shown = Shown::InWindow { app, surface_id };
    Ok(WebDocument { shown, result })
}

/// A page that forgot its `<webview>` leaves native code waiting without a word.
fn warn_if_unshown(page: &PageInstance, document: &Arc<GrantedDocument>) {
    let app = page.owning_lxapp();
    let path = page.path();
    let name = app.config().page_name_by_path(&path).unwrap_or(path);
    let appid = app.appid.clone();
    let document = Arc::downgrade(document);
    std::mem::drop(crate::executor::spawn(async move {
        tokio::time::sleep(UNSHOWN).await;
        if document
            .upgrade()
            .is_some_and(|document| document.is_unshown())
        {
            crate::warn!(
                "page `{name}` was granted a web document {} s ago and no `<webview>` shows it",
                UNSHOWN.as_secs()
            )
            .with_appid(appid);
        }
    }));
}

/// Whether native code owns what a `<webview>` with this `src` shows.
#[doc(hidden)]
pub fn is_granted_source(src: &str) -> bool {
    src.trim_start().starts_with(SOURCE_PREFIX)
}

/// A view shows one granted document from first to last, and no other.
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
        message: "the document leads to another app".to_string(),
    }
}

/// What this entry of a page was granted.
#[derive(Default)]
pub(super) struct GrantedDocuments(Vec<Arc<GrantedDocument>>);

impl GrantedDocuments {
    /// Gives `source` to the `<webview>` document `node_id`, which alone may show it from then on.
    /// `page_id` is the page asking. An error says why it may not have it.
    fn claim(
        &self,
        source: &str,
        node_id: &str,
        page_id: &str,
    ) -> Result<Arc<GrantedDocument>, &'static str> {
        const ENDED: &str = "has ended; grant again";
        let source = source.trim();
        let Some(document) = self.0.iter().find(|document| document.source == source) else {
            let granted_to = source
                .strip_prefix(SOURCE_PREFIX)
                .and_then(|name| name.rsplit_once('.'))
                .map(|(page_id, _)| page_id);
            return Err(match granted_to {
                Some(granted_to) if granted_to == page_id => ENDED,
                Some(_) => "belongs to another page",
                None => "is unknown",
            });
        };
        let mut state = document.lock();
        match &state.place {
            Place::Nowhere if document.wait.is_over() => return Err(ENDED),
            Place::Nowhere => state.place = Place::In(node_id.to_string()),
            Place::In(shown_by) if shown_by == node_id => {}
            Place::In(_) => {
                return Err(
                    "is shown by another `<webview>`; move it with one `useWebView()` handle",
                );
            }
            Place::Left => return Err("was already shown once; grant again"),
        }
        drop(state);
        Ok(Arc::clone(document))
    }

    /// The document `node_id` showed, which no `<webview>` may show again.
    fn take_from(&self, node_id: &str) -> Option<Arc<GrantedDocument>> {
        let shown = |document: &&Arc<GrantedDocument>| matches!(&document.lock().place, Place::In(shown_by) if shown_by == node_id);
        let document = self.0.iter().find(shown)?;
        document.lock().place = Place::Left;
        Some(Arc::clone(document))
    }
}

impl PageInstance {
    fn web_documents(&self) -> MutexGuard<'_, GrantedDocuments> {
        self.inner
            .web_documents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives a granted `source` to the `<webview>` document `node_id`, before that opens: of two
    /// elements the first mounted has it. Whether it has it.
    pub fn claim_web_document(&self, source: &str, node_id: &str) -> bool {
        self.claimed_web_document(source, node_id).is_ok()
    }

    pub(super) fn claimed_web_document(
        &self,
        source: &str,
        node_id: &str,
    ) -> Result<Arc<GrantedDocument>, EmbeddedSourceError> {
        self.web_documents()
            .claim(source, node_id, self.inner.id.as_str())
            .map_err(|why| EmbeddedSourceError {
                code: EmbeddedErrorCode::NotGranted,
                message: format!("this `src` {why}"),
            })
    }

    /// The `<webview>` document `node_id` leaves: ends what native code granted it, now, though
    /// its view may go later.
    pub fn release_web_document(&self, node_id: &str) {
        let released = self.web_documents().take_from(node_id);
        if let Some(document) = released {
            document.end(Err(WebDocumentEnd::Closed));
        }
    }

    /// Ends every document of this entry. `count` runs under the lock a grant takes, so a grant
    /// meets either the entry or its end.
    pub(super) fn end_web_documents(&self, count: impl FnOnce()) {
        let ended = {
            let mut documents = self.web_documents();
            count();
            std::mem::take(&mut *documents)
        };
        for document in ended.0 {
            document.end(Err(WebDocumentEnd::Closed));
        }
    }
}

/// A web document as a route test sees it, in place of the web view that would show it.
#[cfg(feature = "testing")]
#[doc(hidden)]
pub struct TestDocument(Tested);

#[cfg(feature = "testing")]
enum Tested {
    InPage(Arc<GrantedDocument>),
    InWindow { app: Arc<LxApp>, surface_id: String },
}

#[cfg(feature = "testing")]
impl TestDocument {
    /// Shows `source` on `page`; an error says why the page may not.
    pub fn show(page: &PageInstance, source: &str) -> Result<Self, String> {
        page.claimed_web_document(source, source)
            .map(|document| Self(Tested::InPage(document)))
            .map_err(|refused| refused.message)
    }

    /// The document [`open`] shows over `app` and still waits for.
    pub fn in_window(app: &Arc<LxApp>) -> Option<Self> {
        let mut windows = app.runtime_surface_info().into_iter();
        let window = windows.find(|it| crate::web_navigation::url_surface_still_waits(&it.id))?;
        Some(Self(Tested::InWindow {
            app: Arc::clone(app),
            surface_id: window.id,
        }))
    }

    /// The document goes to `url`. Whether that ended it.
    pub fn goes_to(&self, url: &str) -> bool {
        match &self.0 {
            Tested::InPage(document) => {
                document.on_navigation(&NavigationRequest::new(url, false, true));
                document.wait.is_over()
            }
            Tested::InWindow { surface_id, .. } => {
                crate::web_navigation::url_surface_loads(surface_id, url, true, false);
                !crate::web_navigation::url_surface_still_waits(surface_id)
            }
        }
    }

    pub fn close(self) {
        match self.0 {
            Tested::InPage(document) => {
                document.end(Err(WebDocumentEnd::Closed));
            }
            Tested::InWindow { app, surface_id } => {
                let _ = app.close_surface(&surface_id, "user");
            }
        }
    }

    pub fn crash(self) {
        match self.0 {
            Tested::InPage(document) => {
                document.end(Err(WebDocumentEnd::Crashed));
            }
            Tested::InWindow { surface_id, .. } => {
                crate::web_navigation::url_surface_crashed(&surface_id);
            }
        }
    }
}

#[cfg(test)]
impl PageInstance {
    /// Whether the document of `source`, opened in the `<webview>` document `node_id`, loads `url`.
    pub(crate) fn web_document_loads_for_test(
        &self,
        source: &str,
        node_id: &str,
        url: &str,
    ) -> bool {
        let document = self.claimed_web_document(source, node_id).unwrap();
        let account = Account::new(
            source,
            url,
            None,
            &mut Default::default(),
            Default::default(),
        );
        document.tell(&account);
        document.loads(url, Asked::Document, false)
    }
}

pub(super) struct GrantedDocument {
    source: String,
    page: Weak<PageInstanceInner>,
    wait: CallbackWait,
    gate: LeaveGate,
    state: Mutex<State>,
}

struct State {
    /// Gone once the document has ended.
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
    /// A new window, which opens in place of the document.
    Window,
}

/// The `<webview>` document a granted one is shown by.
enum Place {
    Nowhere,
    In(String),
    /// Its `<webview>` is gone, or shows something else.
    Left,
}

impl GrantedDocument {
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
        let document = Self {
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
        (Arc::new(document), result)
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

    /// Its view exists. `false` when the document ended first, and then nothing loads in it.
    pub(super) fn attach(&self, view: &Arc<WebView>) -> bool {
        self.lock().view = Arc::downgrade(view);
        !self.wait.is_over()
    }

    /// The page hears through `account` what becomes of the document, its end too when that came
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

    /// Ends the document with `outcome`. Only the first call does anything, and answers `true`.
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

    /// The page loads again what failed, which opens the document a second time.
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

    /// Whether the document loads `url`. Its callback ends it here, whichever frame asked.
    fn loads(&self, url: &str, asked: Asked, sends_form: bool) -> bool {
        if self.wait.is_over() {
            return false;
        }
        if !self.wait.goes_on_to(url) {
            self.tell_end();
            return false;
        }
        let account = self.account();
        // The document goes on when it only got no window.
        let refused = |why| {
            if asked == Asked::Document
                && let Some(account) = &account
            {
                account.refused(url, why);
            }
        };
        match granted_step(url, asked != Asked::Frame) {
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
            "a web document native code owns had a {what} blocked: {}",
            lingxia_webview::url_without_address(url)
        );
    }
}

/// Tells the page how its document fares, and nothing of what it is.
pub(super) struct GrantedDocumentDelegate {
    pub document: Arc<GrantedDocument>,
    pub account: Arc<Account>,
}

impl WebViewDelegate for GrantedDocumentDelegate {
    fn on_navigation_event(&self, event: NavigationEvent) {
        // The load an intercepted callback leaves behind fails a moment later.
        if !self.document.wait.is_over() {
            self.account.on_navigation_event(event);
        }
    }

    fn on_document_committed(
        &self,
        _native_view: NativeWebViewId,
        _generation: DocumentGeneration,
        navigation_id: NavigationId,
    ) {
        if !self.document.wait.is_over() {
            self.account.on_document_committed(navigation_id);
        }
    }

    fn on_loading_ended(&self, _native_view: NativeWebViewId) {
        if !self.document.wait.is_over() {
            self.account.on_loading_ended();
        }
    }

    fn on_webview_state_change(&self, change: WebViewStateChange) {
        if !self.document.wait.is_over() {
            self.account.on_state_change(change);
        }
    }

    fn on_web_content_process_terminated(&self, _native_view: NativeWebViewId) {
        self.document.end(Err(WebDocumentEnd::Crashed));
    }

    fn on_person_acted(&self) {
        self.document.gate.acted();
    }

    fn handle_post_message(&self, _message: IncomingWebMessage) {}

    fn log(&self, _level: LogLevel, _message: &str) {
        // Its console may hold anything the document knows.
    }
}

#[cfg(test)]
#[path = "web_document_tests.rs"]
mod tests;
