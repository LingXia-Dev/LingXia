//! Where a web document may go: load the address, stay, or have the system open it in another app.
//!
//! The one answer for the web content the runtime shows outside its browser, whichever platform
//! view renders it, so that no platform keeps a list of schemes or a rule about callbacks.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use lingxia_platform::traits::links::{OpenUrlRequest, OpenUrlTarget, open_url_detached};
use lingxia_webview::EngineActivation;
use lingxia_webview::url_callback::CallbackUrl;
use tokio::sync::oneshot;

use crate::lxapp::UrlCallbackWaitError;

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

pub(crate) type Outcome = Result<String, UrlCallbackWaitError>;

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
    fn admits(&self, on_screen: bool, in_front: bool) -> Result<(), &'static str> {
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
    pub(crate) fn leave(&self, app: &crate::LxApp, on_screen: bool, address: String) {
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
    appid: String,
    /// Set when native code waits for a callback URL in this surface.
    callback: Option<CallbackWait>,
    gate: LeaveGate,
    acts: Mutex<EngineActivation>,
}

impl UrlSurface {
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
            Step::Load => true,
            Step::Cancel => false,
            Step::Leave(address) => {
                if let Some(app) = crate::lxapp::try_get(&self.appid) {
                    let on_screen = app.shell_surface_visible(&self.id) == Some(true);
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
    pub(crate) fn new(id: &str, appid: &str, callback: Option<CallbackWait>) -> Self {
        let surface = Arc::new(UrlSurface {
            id: id.to_string(),
            appid: appid.to_string(),
            callback,
            gate: LeaveGate::default(),
            acts: Mutex::default(),
        });
        let mut open = lock(&OPEN);
        let open = open.get_or_insert_default();
        open.retain(|_, surface| surface.strong_count() > 0);
        open.insert(id.to_string(), Arc::downgrade(&surface));
        Self(surface)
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
                callback.end(Err(UrlCallbackWaitError::Cancelled));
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
    // An open channel hears a surface as it hears a browser tab.
    if lingxia_webview::url_callback::dispatch(url) {
        return false;
    }
    open_url_surface(id).is_some_and(|surface| surface.loads(url, main_frame, new_window))
}

/// The person acted in the URL surface `id`: the view it shows in saw it, or has only the engine's
/// word (`by_engine`), which is all there is of a link that a screen reader opens.
pub fn url_surface_person_acted(id: &str, by_engine: bool) {
    if let Some(surface) = open_url_surface(id)
        && lock(&surface.acts).is_new_act(by_engine, Instant::now())
    {
        surface.gate.acted();
    }
}

/// Whether native code waits for a callback URL in the URL surface `id`.
pub fn url_surface_waits(id: &str) -> bool {
    open_url_surface(id).is_some_and(|surface| surface.callback.is_some())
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
