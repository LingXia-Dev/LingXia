//! Where a web document may go: load the address, stay, or have the system open it in another app.
//!
//! The one answer for the web content the runtime shows outside its browser, whichever platform
//! view renders it, so that no platform keeps a list of schemes or a rule about callbacks.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use lingxia_platform::traits::links::{OpenUrlRequest, OpenUrlTarget, open_url_detached};
use lingxia_webview::url_callback::CallbackUrl;
use lingxia_webview::{DialogGate, EngineActivation, SiteAnswers, dialog_title};
use tokio::sync::oneshot;

use crate::lxapp::LxApp;
use crate::web_document::WebDocumentEnd;

/// What a document does with an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    Load,
    Cancel,
    /// It stays, and the system is asked to view this address.
    Leave(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Address {
    /// `http` or `https`.
    Web,
    /// An empty document: `about:blank`, `about:srcdoc`.
    Blank,
    /// Made by the document itself: `data`, `blob`, `javascript`.
    Inline,
    File,
    /// Another app's: the plain address the system is asked to view.
    App(String),
    /// Neither the document's to load nor the system's to open.
    Refused,
}

impl Address {
    pub(crate) fn of(url: &str) -> Self {
        let url = url.trim();
        let Some((scheme, rest)) = split_scheme(url) else {
            return Self::Refused;
        };
        match scheme.as_str() {
            "http" | "https" => Self::Web,
            "about" => match rest.split(['?', '#']).next() {
                Some("blank" | "srcdoc") => Self::Blank,
                _ => Self::Refused,
            },
            "data" | "blob" | "javascript" => Self::Inline,
            "file" => Self::File,
            // The runtime's own, and another Android app's files.
            "lx" | "content" => Self::Refused,
            scheme if browsers_refuse(scheme) => Self::Refused,
            "intent" => intent_address(rest).map_or(Self::Refused, Self::App),
            _ => Self::App(url.to_string()),
        }
    }
}

/// Schemes no web content may hand to the system: Chromium's `kDeniedSchemes`
/// (`external_protocol_handler.cc`), then what Firefox's `all.js` adds to them with
/// `network.protocol-handler.external.*`. Its misspellings of `http` are left out.
const BROWSERS_REFUSE: [&str; 26] = [
    "afp",
    "applescript",
    "data",
    "disk",
    "disks",
    "file",
    "hcp",
    "ie.http",
    "javascript",
    "mk",
    "ms-help",
    "nntp",
    "res",
    "shell",
    "vbscript",
    "view-source",
    "vnd.ms.radio",
    "help",
    "iehistory",
    "ierss",
    "moz-icon",
    "ms-cxh",
    "ms-cxh-full",
    "ms-msdt",
    "search",
    "search-ms",
];

/// `local+` is Chromium's prefix for schemes an app keeps to itself.
fn browsers_refuse(scheme: &str) -> bool {
    BROWSERS_REFUSE.contains(&scheme) || scheme.starts_with("local+")
}

/// Whether no web content may hand `url` to the system, whoever asked for it.
pub fn web_content_may_not_open(url: &str) -> bool {
    matches!(
        Address::of(url),
        Address::Refused | Address::Inline | Address::File
    )
}

/// The lowercased scheme and what follows its colon. One letter is a Windows drive, no scheme.
fn split_scheme(url: &str) -> Option<(String, &str)> {
    let (scheme, rest) = url.split_once(':')?;
    let valid = scheme.len() > 1
        && scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| (scheme.to_ascii_lowercase(), rest))
}

/// The address an Android `intent:` URL carries. The component, action, flags and extras it also
/// asks for are dropped: a document only ever has an address viewed.
fn intent_address(rest: &str) -> Option<String> {
    let (address, intent) = rest.split_once("#Intent;")?;
    let scheme = intent
        .split(';')
        .find_map(|part| part.strip_prefix("scheme="))?;
    let address = format!("{scheme}:{address}");
    matches!(Address::of(&address), Address::Web | Address::App(_)).then_some(address)
}

/// What a log may hold of an address: its scheme.
pub(crate) fn scheme_only(url: &str) -> String {
    split_scheme(url.trim()).map_or_else(|| "?:".to_string(), |(scheme, _)| format!("{scheme}:"))
}

pub(crate) type Outcome = Result<String, WebDocumentEnd>;

/// A wait for the navigation to a callback URL. Whatever comes first ends it, once.
#[derive(Debug)]
pub(crate) struct CallbackWait {
    callback: CallbackUrl,
    /// Taken by whatever ends the wait.
    waiting: Mutex<Option<oneshot::Sender<Outcome>>>,
}

impl CallbackWait {
    pub(crate) fn new(callback: CallbackUrl) -> (Self, oneshot::Receiver<Outcome>) {
        let (sender, receiver) = oneshot::channel();
        let waiting = Mutex::new(Some(sender));
        (Self { callback, waiting }, receiver)
    }

    pub(crate) fn is_over(&self) -> bool {
        lock(&self.waiting).is_none()
    }

    /// Ends the wait with `outcome`. Only the first call does anything, and answers `true`.
    pub(crate) fn end(&self, outcome: Outcome) -> bool {
        let Some(sender) = lock(&self.waiting).take() else {
            return false;
        };
        let _ = sender.send(outcome);
        true
    }

    /// Whether the document goes on to `url`. Its callback ends the wait here, whichever frame
    /// asked, and after that it goes nowhere.
    pub(crate) fn goes_on_to(&self, url: &str) -> bool {
        if self.callback.matches(url) {
            self.end(Ok(url.trim().to_string()));
        }
        !self.is_over()
    }
}

/// Whether a web document native code owns may show `url`: `https`, or `http` to this machine or in
/// a dev session.
pub(crate) fn is_secure(url: &str, dev_mode: bool) -> bool {
    let Some((scheme, _)) = split_scheme(url) else {
        return false;
    };
    let uri = url.parse::<http::Uri>().ok();
    let host = uri.as_ref().and_then(|uri| uri.host()).unwrap_or_default();
    match scheme.as_str() {
        "https" => !host.is_empty(),
        "http" => !host.is_empty() && (is_loopback(host) || loads_plain_http(host, dev_mode)),
        _ => false,
    }
}

/// Whether a dev session loads plain `http` from `host`. Apple's systems refuse it from a public
/// name, and WebKit says nothing of a redirect they refused, so the policy does.
pub(crate) fn loads_plain_http(host: &str, dev_session: bool) -> bool {
    let host = host.trim_matches(|ch| ch == '[' || ch == ']');
    let public = host.contains('.')
        && !host.to_ascii_lowercase().ends_with(".local")
        && host.parse::<std::net::IpAddr>().is_err();
    dev_session && !(public && cfg!(target_vendor = "apple"))
}

fn is_loopback(host: &str) -> bool {
    let host = host
        .trim_matches(|ch| ch == '[' || ch == ']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Where a document granted to a page goes with `url`, which is not its callback. New windows open
/// in its place, and its subframes are its own business.
pub(crate) fn granted_step(url: &str, top_level: bool) -> Step {
    match Address::of(url) {
        Address::Web if !top_level || is_secure(url, crate::is_dev_session()) => Step::Load,
        Address::Blank | Address::Inline if !top_level => Step::Load,
        Address::App(address) if top_level => Step::Leave(address),
        _ => Step::Cancel,
    }
}

/// Lets a document send the person to another app: once for each act of theirs in it.
#[derive(Debug)]
pub(crate) struct LeaveGate {
    /// They acted, and no link has left on it yet. Acts do not add up.
    acted: AtomicBool,
}

impl Default for LeaveGate {
    /// Opening the document counts as the first act.
    fn default() -> Self {
        Self {
            acted: AtomicBool::new(true),
        }
    }
}

impl LeaveGate {
    /// The person tapped, pressed or hit a key in the document, as its view saw it.
    pub(crate) fn acted(&self) {
        self.acted.store(true, Ordering::Relaxed);
    }

    /// Lets one address leave the app now, or says why not. A dropped one uses nothing up.
    pub(crate) fn admits(&self, on_screen: bool, in_front: bool) -> Result<(), &'static str> {
        if !on_screen {
            return Err("the document is not on screen");
        }
        if !in_front {
            return Err("the app is not in front");
        }
        if !self.acted.swap(false, Ordering::Relaxed) {
            return Err("nobody has acted in the document since the last one left");
        }
        Ok(())
    }

    /// Has the system view `address` for `app`, if it may leave now.
    pub(crate) fn leave(&self, app: &LxApp, on_screen: bool, address: String) {
        if let Err(reason) = self.admits(on_screen, IN_FRONT.load(Ordering::Relaxed)) {
            crate::info!(
                "dropped a link to another app ({}): {reason}",
                scheme_only(&address)
            )
            .with_appid(app.appid.clone());
            return;
        }
        open_url_detached(
            app.platform.clone(),
            OpenUrlRequest {
                owner_appid: app.appid.clone(),
                owner_session_id: app.session_id(),
                url: address,
                target: OpenUrlTarget::External,
            },
        );
    }
}

static IN_FRONT: AtomicBool = AtomicBool::new(true);

/// The host app came to the front or left it. Desktop hosts report neither and count as in front.
pub fn set_app_in_front(in_front: bool) {
    IN_FRONT.store(in_front, Ordering::Relaxed);
}

/// How long a closed window's callback may still arrive: the engine reports it from another
/// process, and a page that redirects as the window closes reached it all the same.
const CLOSING: Duration = Duration::from_millis(300);

/// The web document of a URL surface.
#[derive(Debug)]
struct UrlSurface {
    id: String,
    app: Weak<LxApp>,
    /// Set when native code waits for a callback URL in this surface.
    callback: Option<CallbackWait>,
    gate: LeaveGate,
    acts: Mutex<EngineActivation>,
    dialogs: Mutex<DialogGate>,
    answers: Mutex<SiteAnswers>,
}

impl UrlSurface {
    fn is_over(&self) -> bool {
        self.callback.as_ref().is_some_and(CallbackWait::is_over)
    }

    fn step(&self, url: &str, main_frame: bool, new_window: bool) -> Step {
        if self
            .callback
            .as_ref()
            .is_some_and(|callback| !callback.goes_on_to(url))
        {
            return Step::Cancel;
        }
        let top_level = main_frame || new_window;
        // The form being filled in stays, and a link that wants a window of its own gets the
        // system's browser.
        let keeps_its_place = new_window && self.callback.is_some();
        match Address::of(url) {
            Address::Web if keeps_its_place => Step::Leave(url.trim().to_string()),
            Address::Web
                if top_level
                    && self.callback.is_some()
                    && !is_secure(url.trim(), crate::is_dev_session()) =>
            {
                Step::Cancel
            }
            Address::Web => Step::Load,
            Address::Blank if !keeps_its_place => Step::Load,
            Address::Inline if !top_level => Step::Load,
            Address::File if self.callback.is_none() => Step::Load,
            Address::App(address) if top_level => Step::Leave(address),
            _ => Step::Cancel,
        }
    }

    fn loads(&self, url: &str, main_frame: bool, new_window: bool) -> bool {
        match self.step(url, main_frame, new_window) {
            Step::Load => {
                if main_frame {
                    lock(&self.dialogs).goes_to(url, Instant::now());
                }
                true
            }
            Step::Cancel => false,
            Step::Leave(address) => {
                if let Some(app) = self.app.upgrade() {
                    let on_screen = app.is_surface_on_screen(&self.id);
                    self.gate.leave(&app, on_screen, address);
                }
                false
            }
        }
    }
}

/// An open URL surface's document. The surface's record holds it, so it ends with the surface.
#[derive(Debug)]
pub(crate) struct OpenUrlSurface(Arc<UrlSurface>);

impl OpenUrlSurface {
    /// Answers for the surface `id`, unique in the window, from now on.
    pub(crate) fn new(id: &str, app: Weak<LxApp>, callback: Option<CallbackWait>) -> Self {
        let surface = Arc::new(UrlSurface {
            id: id.to_string(),
            app,
            callback,
            gate: LeaveGate::default(),
            acts: Mutex::default(),
            dialogs: Mutex::default(),
            answers: Mutex::default(),
        });
        let mut open = lock(&OPEN);
        let open = open.get_or_insert_default();
        open.retain(|_, surface| surface.strong_count() > 0);
        open.insert(id.to_string(), Arc::downgrade(&surface));
        Self(surface)
    }

    pub(crate) fn never_shown(&self) {
        if let Some(callback) = &self.0.callback {
            callback.end(Err(WebDocumentEnd::Unavailable));
        }
    }
}

impl Drop for OpenUrlSurface {
    fn drop(&mut self) {
        let surface = Arc::clone(&self.0);
        if surface.callback.as_ref().is_none_or(CallbackWait::is_over) {
            return;
        }
        std::mem::drop(crate::executor::spawn(async move {
            tokio::time::sleep(CLOSING).await;
            if let Some(callback) = &surface.callback {
                callback.end(Err(WebDocumentEnd::Closed));
            }
        }));
    }
}

/// Weak: a surface answers as long as its record, or a callback still on its way, holds it.
static OPEN: Mutex<Option<HashMap<String, Weak<UrlSurface>>>> = Mutex::new(None);

/// Whether the URL surface `id` loads `url`. When it does not, the callback was taken, another app
/// was asked to open the address, or nothing happens. Each platform asks for every navigation of
/// the view it shows the surface in, and for every window that view wants to open (`new_window`).
pub fn url_surface_loads(id: &str, url: &str, main_frame: bool, new_window: bool) -> bool {
    open_url_surface(id).is_some_and(|surface| surface.loads(url, main_frame, new_window))
}

/// The person acted in the URL surface `id`: the view it shows in saw it, or has only the engine's
/// word (`by_engine`), which is all there is of a link that a screen reader opens.
pub fn url_surface_person_acted(id: &str, by_engine: bool) {
    if let Some(surface) = open_url_surface(id)
        && lock(&surface.acts).is_new_act(by_engine, Instant::now())
    {
        surface.gate.acted();
        lock(&surface.dialogs).person_acted(Instant::now());
    }
}

/// Whether native code waits for a callback URL in the URL surface `id`.
pub fn url_surface_waits(id: &str) -> bool {
    open_url_surface(id).is_some_and(|surface| surface.callback.is_some())
}

/// Whether the URL surface `id` waits for a callback that has not come, nor anything else that ends it.
#[cfg(feature = "testing")]
pub(crate) fn url_surface_still_waits(id: &str) -> bool {
    open_url_surface(id).is_some_and(|surface| surface.callback.is_some() && !surface.is_over())
}

/// The title of an `alert`, `confirm` or `prompt` that the frame at `frame_url` opens in the URL
/// surface `id`, for a platform that draws them itself. `None` answers it as Cancel, unseen;
/// otherwise the platform owes one [`url_surface_dialog_closed`].
pub fn url_surface_dialog_title(id: &str, frame_url: &str) -> Option<String> {
    let surface = open_url_surface(id)?;
    let shows = !surface.is_over() && lock(&surface.dialogs).admit(Instant::now());
    shows.then(|| dialog_title(frame_url))
}

pub fn url_surface_dialog_closed(id: &str) {
    if let Some(surface) = open_url_surface(id) {
        lock(&surface.dialogs).closed(Instant::now());
    }
}

/// What the person answered to `question` about `origin` in the URL surface `id`. It holds until
/// the surface closes: nothing in one loads on the person's own word.
pub fn url_surface_site_answer(id: &str, origin: &str, question: &str) -> Option<bool> {
    lock(&open_url_surface(id)?.answers).get(origin, question)
}

pub fn url_surface_keep_site_answer(id: &str, origin: &str, question: &str, yes: bool) {
    if let Some(surface) = open_url_surface(id) {
        lock(&surface.answers).keep(origin, question, yes);
    }
}

/// The process that rendered the URL surface `id` died.
pub fn url_surface_crashed(id: &str) {
    if let Some(surface) = open_url_surface(id)
        && let Some(callback) = &surface.callback
    {
        callback.end(Err(WebDocumentEnd::Crashed));
    }
}

fn open_url_surface(id: &str) -> Option<Arc<UrlSurface>> {
    lock(&OPEN).as_ref()?.get(id)?.upgrade()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
#[path = "web_navigation_tests.rs"]
mod tests;
