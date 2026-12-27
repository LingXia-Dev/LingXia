//! Keeps the [`Screen`] of one embedded document by what its web view reports, and tells its page.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use lingxia_webview::{NavigationEvent, NavigationId, WebView, WebViewStateChange};

use super::embedded_document::{EmbeddedDocumentOptions, EmbeddedErrorCode, EmbeddedSourceError};
use super::screen::{Command, DocumentSnapshot, Engine, FailedLoad, Screen};
use super::web_document;

pub type DocumentStateHandler = Arc<dyn Fn(DocumentSnapshot) + Send + Sync>;
pub type DocumentLoadHandler = Arc<dyn Fn(String, String) + Send + Sync>;
pub type DocumentErrorHandler = Arc<dyn Fn(EmbeddedErrorCode, String) + Send + Sync>;
pub type ListensHandler = Arc<dyn Fn() -> bool + Send + Sync>;

pub(super) type RefusalLog = Box<dyn Fn(&EmbeddedSourceError) + Send + Sync>;

/// What the author of the page reads in the log of a dev session.
#[derive(Default)]
pub(super) struct AuthorNotes {
    /// Once, that a box went empty and nothing says so.
    pub unheard: Option<Box<dyn FnOnce() + Send>>,
    pub refused: Option<RefusalLog>,
}

/// How a page may know an address of its document.
pub(super) type PublicUrl = Box<dyn Fn(&str) -> String + Send + Sync>;

pub(super) struct Account {
    screen: Mutex<Screen>,
    /// `None` for a document native code owns: its page hears no address, no title and no detail.
    public_url: Option<PublicUrl>,
    on_state: Option<DocumentStateHandler>,
    on_load: Option<DocumentLoadHandler>,
    on_error: Option<DocumentErrorHandler>,
    listens: Option<ListensHandler>,
    unheard: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    refused: Option<RefusalLog>,
    view: OnceLock<Weak<WebView>>,
}

/// What a change of the screen leaves to say and do, besides the state.
#[derive(Default)]
struct Outcome {
    /// Address and title of a document that finished loading, or went on in place.
    loaded: Option<(String, String)>,
    failed: Option<EmbeddedSourceError>,
    first_of_its_source: bool,
}

impl Account {
    /// An account of `src`, which is `url`. Takes the handlers it needs out of `options`.
    pub(super) fn new(
        src: &str,
        url: &str,
        public_url: Option<PublicUrl>,
        options: &mut EmbeddedDocumentOptions,
        notes: AuthorNotes,
    ) -> Arc<Self> {
        Arc::new(Self {
            screen: Mutex::new(Screen::new(Engine::CURRENT, src, url)),
            public_url,
            on_state: options.on_state.take(),
            on_load: options.on_load.take(),
            on_error: options.on_error.take(),
            listens: options.listens.take(),
            unheard: Mutex::new(notes.unheard),
            refused: notes.refused,
            view: OnceLock::new(),
        })
    }

    pub(super) fn attach(&self, view: &Arc<WebView>) {
        let _ = self.view.set(Arc::downgrade(view));
    }

    pub(super) fn screen(&self) -> MutexGuard<'_, Screen> {
        self.screen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_secret(&self) -> bool {
        self.public_url.is_none()
    }

    fn public(&self, url: &str) -> String {
        match &self.public_url {
            Some(public) => public(url),
            None => String::new(),
        }
    }

    fn listens(&self) -> bool {
        self.listens.as_ref().is_some_and(|listens| listens())
    }

    /// Changes the screen, then tells what came of it: the state first, so a handler of the page
    /// reads what it is told about.
    fn change<R>(&self, change: impl FnOnce(&mut Screen, &mut Outcome) -> R) -> R {
        let mut outcome = Outcome::default();
        let (answer, news) = {
            let mut screen = self.screen();
            let answer = change(&mut screen, &mut outcome);
            (answer, screen.news(|url| self.public(url)))
        };
        if outcome.first_of_its_source
            && let Some(view) = self.view.get().and_then(Weak::upgrade)
            && let Err(error) = view.forget_history()
        {
            crate::warn!("a `<webview>` kept the history of its last source: {error}");
        }
        if let Some(news) = news
            && let Some(on_state) = &self.on_state
        {
            on_state(news);
        }
        if let Some((url, title)) = outcome.loaded
            && let Some(on_load) = &self.on_load
        {
            on_load(self.public(&url), title);
        }
        if let Some(error) = outcome.failed {
            if let Some(log) = &self.refused {
                log(&error);
            }
            if !self.listens() {
                let unheard = self
                    .unheard
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                if let Some(unheard) = unheard {
                    unheard();
                }
            }
            if let Some(on_error) = &self.on_error {
                on_error(error.code, error.message);
            }
        }
        answer
    }

    pub(super) fn show(&self, src: &str, url: &str) {
        self.change(|screen, _| screen.show(src, url));
    }

    pub(super) fn unusable(&self, src: &str, error: EmbeddedSourceError) {
        self.change(|screen, outcome| {
            screen.unusable(src, error.clone());
            outcome.failed = Some(error);
        });
    }

    pub(super) fn not_sent(&self, error: impl std::fmt::Display) {
        let error = self.network(error.to_string());
        self.change(|screen, outcome| {
            screen.not_sent(error.clone());
            outcome.failed = Some(error);
        });
    }

    fn network(&self, message: String) -> EmbeddedSourceError {
        if self.is_secret() {
            return web_document::load_failed();
        }
        EmbeddedSourceError {
            code: EmbeddedErrorCode::Network,
            message,
        }
    }

    pub(super) fn reload(&self) -> Option<Command> {
        self.change(|screen, _| screen.reload())
    }

    pub(super) fn go_back(&self) -> Option<Command> {
        self.change(|screen, _| screen.go_back())
    }

    /// The policy lets a top-level load of `url` go.
    pub(super) fn allowed(&self, url: &str, sends_form: bool) {
        self.change(|screen, _| screen.allowed(url, sends_form));
    }

    /// The policy refused `url` at the top level, or as a download.
    pub(super) fn refused(&self, url: &str, error: EmbeddedSourceError) {
        self.change(|screen, outcome| {
            outcome.failed = screen.refused(url, error.clone()).then_some(error);
        });
    }

    pub(super) fn on_navigation_event(&self, event: NavigationEvent) {
        match event {
            NavigationEvent::Started { id, requested_url } => {
                self.change(|screen, _| screen.started(id, &requested_url));
            }
            NavigationEvent::Succeeded { id, final_url } => self.change(|screen, outcome| {
                (outcome.loaded, outcome.first_of_its_source) = screen.loaded(id, &final_url);
            }),
            NavigationEvent::Failed { id, error } => {
                let message = match error.description.trim() {
                    "" => "failed to load web page",
                    message => message,
                };
                let load = FailedLoad {
                    url: error.failing_url.clone(),
                    error: self.network(message.to_string()),
                };
                let listens = self.listens();
                self.change(|screen, outcome| {
                    let told = load.error.clone();
                    outcome.failed = screen.failed(id, load, listens).then_some(told);
                });
            }
            NavigationEvent::Cancelled { id, .. } => {
                let error = self.no_document();
                self.change(|screen, outcome| {
                    outcome.failed = screen.canceled(id, error.clone()).then_some(error);
                });
            }
        }
    }

    pub(super) fn on_document_committed(&self, id: NavigationId) {
        self.change(|screen, outcome| outcome.first_of_its_source = screen.drawn(id));
    }

    pub(super) fn on_loading_ended(&self) {
        let error = self.no_document();
        self.change(|screen, outcome| {
            outcome.loaded = screen.settled().filter(|_| !self.is_secret());
            outcome.failed = screen.idle(error.clone()).then_some(error);
        });
    }

    fn no_document(&self) -> EmbeddedSourceError {
        self.network("the address answered without a web page".to_string())
    }

    pub(super) fn on_state_change(&self, change: WebViewStateChange) {
        self.change(|screen, outcome| match change {
            // WebKit reports a page's title after it finished loading: a title is not a second load.
            WebViewStateChange::Title { title } if !self.is_secret() => {
                screen.retitled(&title.unwrap_or_default());
            }
            WebViewStateChange::Location { url } => {
                outcome.loaded = screen.moved(&url).filter(|_| !self.is_secret());
            }
            WebViewStateChange::BackForwardAvailability { can_go_back, .. } => {
                screen.history(can_go_back);
            }
            _ => {}
        });
    }

    pub(super) fn crashed(&self, message: &str) {
        let error = EmbeddedSourceError {
            code: EmbeddedErrorCode::Crashed,
            message: message.to_string(),
        };
        self.change(|screen, outcome| {
            screen.crashed(error.clone());
            outcome.failed = Some(error);
        });
    }

    /// Native code that owns the document ended it.
    pub(super) fn end(&self) {
        self.change(|screen, _| screen.end());
    }
}
