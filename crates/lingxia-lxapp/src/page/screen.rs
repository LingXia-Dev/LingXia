//! What the box of a page's `<webview>` shows, and what its page is told of it: one account for
//! every engine.
//!
//! The engines differ in two ways. WebKit keeps the document before when a load fails; the others
//! put a page of their own there, and in the history. And Android and ArkWeb report a load only
//! with its document: until then it is known from the policy that let it go.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};

use lingxia_webview::NavigationId;

use super::embedded_document::EmbeddedSourceError;

/// What the box of a `<webview>` shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentStatus {
    /// Nothing yet: the document is on its way.
    Pending,
    /// A document, also while it goes on to another.
    Done,
    /// Nothing: the last load failed, or the document's process ended.
    Failed,
    /// Nothing: native code that owns the document ended it.
    Closed,
}

/// What a page may know of its document at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSnapshot {
    /// Of two snapshots, whichever documents they are of, the newer has the higher one.
    pub sequence: u64,
    /// The `src` that asked for the document.
    pub src: String,
    pub status: DocumentStatus,
    /// A top-level load is under way.
    pub loading: bool,
    /// ASCII, no port; empty for a packaged file, and while it is not known.
    pub host: String,
    pub can_go_back: bool,
    pub url: String,
    pub title: String,
    /// Set exactly while `status` is `Failed`.
    pub error: Option<EmbeddedSourceError>,
}

impl DocumentSnapshot {
    fn empty(src: &str, status: DocumentStatus) -> Self {
        static SEQUENCE: AtomicU64 = AtomicU64::new(1);
        Self {
            sequence: SEQUENCE.fetch_add(1, Ordering::Relaxed),
            src: src.to_string(),
            status,
            loading: false,
            host: String::new(),
            can_go_back: false,
            url: String::new(),
            title: String::new(),
            error: None,
        }
    }

    pub fn pending(src: &str) -> Self {
        Self {
            loading: true,
            ..Self::empty(src, DocumentStatus::Pending)
        }
    }

    /// A document that could not be opened at all.
    pub fn failed(src: &str, error: EmbeddedSourceError) -> Self {
        Self {
            error: Some(error),
            ..Self::empty(src, DocumentStatus::Failed)
        }
    }

    fn says_the_same_as(&self, other: &Self) -> bool {
        Self {
            sequence: other.sequence,
            ..self.clone()
        } == *other
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Engine {
    /// A failed load leaves the document before it in place.
    keeps_document: bool,
    /// A load is reported with its document, not as it sets out.
    reports_late: bool,
}

impl Engine {
    pub(super) const CURRENT: Self = Self {
        keeps_document: cfg!(target_vendor = "apple"),
        reports_late: cfg!(any(target_os = "android", target_env = "ohos")),
    };
}

/// What is to be done with the engine.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Command {
    /// Judge and resolve the `src` once more.
    Open(String),
    Load(String),
    Reload,
    GoBack,
    Stop,
    /// Open this address in a new view: the process of this one is gone.
    Reopen(String),
}

/// Why a load ended without a document.
#[derive(Debug)]
pub(super) struct FailedLoad {
    pub url: Option<String>,
    pub error: EmbeddedSourceError,
}

struct Page {
    id: NavigationId,
    url: String,
    title: String,
    /// It answers a form: the engine's own reload could send that again.
    form: bool,
}

struct Load {
    /// The engine's, once it has reported the load.
    id: Option<NavigationId>,
    /// Empty while it is not known where a step back leads.
    url: String,
    /// It carries a form.
    form: bool,
    drawn: bool,
}

impl Load {
    fn asked(url: impl Into<String>) -> Self {
        Self {
            id: None,
            url: url.into(),
            form: false,
            drawn: false,
        }
    }
}

enum Retry {
    /// The `src` itself was refused.
    Source,
    Load(String),
    /// What the engine has: its own page for this address, or as far as the document came.
    Reload(String),
    /// Back to the form, which the person sends again.
    Form,
    Reopen(String),
}

pub(super) struct Screen {
    engine: Engine,
    /// What the page asked for, and the address that is.
    src: String,
    source: String,
    status: DocumentStatus,
    error: Option<EmbeddedSourceError>,
    /// On screen while `Done`. Otherwise the one before, which the engine still holds.
    page: Option<Page>,
    load: Option<Load>,
    /// Whether the request let go last carries a form; an engine may report its load only then.
    sends_form: bool,
    /// An address let go whose load is not reported yet. WebKit names it as its own before that.
    announced: Option<String>,
    /// The engine was told to go back; the address it named since, if it did. WebKit names it
    /// before it says whether that is another page or a step inside this one.
    going_back: Option<String>,
    /// Addresses that answered a form. A step back to one asks nobody.
    answers: HashSet<String>,
    retry: Option<Retry>,
    /// What the engine reported last.
    address: String,
    title: String,
    engine_goes_back: bool,
    /// The engine's history begins with what an earlier source loaded.
    strange_history: bool,
    /// Android reports an address it was told not to load as loaded.
    refused: Option<String>,
    /// The load under way, or about to be, is one the page or its `src` asked for.
    ours: bool,
    told: Option<DocumentSnapshot>,
}

impl Screen {
    pub(super) fn new(engine: Engine, src: &str, source: &str) -> Self {
        Self {
            engine,
            src: src.to_string(),
            source: source.to_string(),
            status: DocumentStatus::Pending,
            error: None,
            page: None,
            load: Some(Load::asked(source)),
            sends_form: false,
            announced: None,
            going_back: None,
            answers: HashSet::new(),
            retry: None,
            address: String::new(),
            title: String::new(),
            engine_goes_back: false,
            strange_history: false,
            refused: None,
            ours: true,
            told: None,
        }
    }

    /// Native code that owns it ended it.
    fn is_over(&self) -> bool {
        self.status == DocumentStatus::Closed
    }

    /// Whether a document is on screen, and goes on to no other. Only then is a changed fragment a
    /// step inside it.
    pub(super) fn stays(&self) -> bool {
        self.status == DocumentStatus::Done && self.load.as_ref().is_none_or(|load| load.drawn)
    }

    pub(super) fn has_failed(&self) -> bool {
        self.status == DocumentStatus::Failed
    }

    /// Whether the person sees the document that asks to leave for another app, or waits for its
    /// first load. One the engine kept behind an empty box is seen by nobody.
    pub(super) fn may_leave(&self) -> bool {
        match self.status {
            DocumentStatus::Done => true,
            DocumentStatus::Pending => self.page.is_none(),
            DocumentStatus::Failed | DocumentStatus::Closed => false,
        }
    }

    /// Whether the document on screen, or the load we asked for, may go to a file of ours. A site
    /// may not.
    pub(super) fn may_show_files(&self) -> bool {
        self.ours
            || self
                .page
                .as_ref()
                .is_some_and(|page| super::embedded_document::is_internal_local_url(&page.url))
    }

    /// Where a top-level document asking for something now may be: on screen, or arriving.
    pub(super) fn top_level_urls(&self) -> impl Iterator<Item = &str> {
        let page = self.page.as_ref().map(|page| page.url.as_str());
        let load = self.load.as_ref().map(|load| load.url.as_str());
        page.into_iter().chain(load)
    }

    /// The same document under a `src` with another fragment.
    pub(super) fn renamed(&mut self, src: &str) {
        self.src = src.to_string();
    }

    /// The page asked for another document in the same view.
    pub(super) fn show(&mut self, src: &str, source: &str) {
        self.src = src.to_string();
        self.source = source.to_string();
        self.page = None;
        self.answers.clear();
        self.strange_history = true;
        self.wait_for(source);
    }

    fn wait_for(&mut self, url: impl Into<String>) {
        self.status = DocumentStatus::Pending;
        self.error = None;
        self.retry = None;
        self.refused = None;
        self.announced = None;
        self.going_back = None;
        self.ours = true;
        self.load = Some(Load::asked(url));
    }

    /// The policy lets a top-level load of `url` go. A redirect asks again, and may have dropped the
    /// form its load set out with.
    pub(super) fn allowed(&mut self, url: &str, sends_form: bool) {
        self.sends_form = sends_form;
        self.going_back = None;
        match &mut self.load {
            // A redirect, or the engine asking about a load of ours.
            Some(load) if !load.drawn => {
                load.url = url.to_string();
                load.form = sends_form;
                if load.id.is_some() {
                    return;
                }
            }
            _ => {
                let in_place = url.contains('#')
                    && self
                        .page
                        .as_ref()
                        .is_some_and(|page| same_document(&page.url, url));
                if in_place {
                    return;
                }
                if self.engine.reports_late {
                    self.refused = None;
                    self.load = Some(Load {
                        form: sends_form,
                        ..Load::asked(url)
                    });
                }
            }
        }
        self.announced = Some(url.to_string());
    }

    pub(super) fn started(&mut self, id: NavigationId, url: &str) {
        self.announced = None;
        self.going_back = None;
        if self.is_over() || self.refused.as_deref() == Some(url) {
            return;
        }
        self.title.clear();
        let form = match &self.load {
            Some(load) if !load.drawn => load.form,
            _ => self.sends_form,
        };
        self.load = Some(Load {
            id: Some(id),
            url: url.to_string(),
            form,
            drawn: false,
        });
    }

    /// The document of load `id` is on screen. Whether the history begins with it, and what came
    /// before is to be forgotten.
    pub(super) fn drawn(&mut self, id: NavigationId) -> bool {
        let Some(load) = self
            .load
            .as_mut()
            .filter(|load| load.id == Some(id) && !load.drawn)
        else {
            return false;
        };
        // Where a load is reported late, the address is still that of the page before.
        let url = if self.engine.reports_late || self.address.is_empty() {
            load.url.clone()
        } else {
            self.address.clone()
        };
        if is_blank(&url) {
            return false;
        }
        load.drawn = true;
        let form = load.form;
        self.put_on_screen(id, url, form)
    }

    fn put_on_screen(&mut self, id: NavigationId, url: String, form: bool) -> bool {
        let form = form || self.answers.contains(without_fragment(&url));
        self.page = Some(Page {
            id,
            url,
            title: self.title.clone(),
            form,
        });
        self.note_answer();
        self.status = DocumentStatus::Done;
        self.error = None;
        self.retry = None;
        if std::mem::take(&mut self.strange_history) {
            self.engine_goes_back = false;
            return true;
        }
        false
    }

    /// Load `id` is complete. The address and title to report, and what [`Self::drawn`] answers.
    pub(super) fn loaded(
        &mut self,
        id: NavigationId,
        url: &str,
    ) -> (Option<(String, String)>, bool) {
        let current = self.load.as_ref().is_some_and(|load| load.id == Some(id));
        let shown = self.page.as_ref().is_some_and(|page| page.id == id);
        if self.is_over() || !(current || shown) {
            return (None, false);
        }
        let mut first = false;
        let mut form = false;
        if current {
            form = self.load.take().is_some_and(|load| load.form);
            self.ours = false;
        }
        if is_blank(url) {
            return (None, false);
        }
        if !shown {
            first = self.put_on_screen(id, url.to_string(), form);
        }
        // One the engine only kept is not on screen.
        if self.status != DocumentStatus::Done {
            return (None, first);
        }
        let Some(page) = &mut self.page else {
            return (None, first);
        };
        page.url = url.to_string();
        let report = (page.url.clone(), page.title.clone());
        self.note_answer();
        (Some(report), first)
    }

    /// Load `id` failed. Without `someone_listens` nobody could offer to try again, and a document
    /// the engine kept stays on screen. Whether the box is empty now.
    pub(super) fn failed(
        &mut self,
        id: NavigationId,
        failed: FailedLoad,
        someone_listens: bool,
    ) -> bool {
        // An ended document has no load left.
        let Some(load) = self.load.take_if(|load| load.id == Some(id)) else {
            return false;
        };
        self.ours = false;
        let kept = self.engine.keeps_document && !load.drawn && self.page.is_some();
        if kept && !someone_listens && self.status == DocumentStatus::Done {
            return false;
        }
        if !kept {
            self.page = None;
        }
        let url = failed.url.filter(|url| !url.is_empty()).unwrap_or(load.url);
        let in_place = self
            .page
            .as_ref()
            .is_some_and(|page| same_document(&page.url, &url));
        self.retry = Some(if load.form {
            Retry::Form
        } else if self.answers.contains(without_fragment(&url)) {
            Retry::Load(without_fragment(&url).to_string())
        } else if !self.engine.keeps_document || load.drawn || in_place {
            Retry::Reload(url)
        } else {
            Retry::Load(url)
        });
        self.fail_with(failed.error);
        true
    }

    fn fail_with(&mut self, error: EmbeddedSourceError) {
        self.status = DocumentStatus::Failed;
        self.error = Some(error);
        self.load = None;
        self.announced = None;
        self.going_back = None;
        self.ours = false;
    }

    /// Load `id` ended without a document and without a failure. Whether the box waited for it and
    /// is empty now.
    pub(super) fn canceled(&mut self, id: NavigationId, error: EmbeddedSourceError) -> bool {
        self.load.as_ref().is_some_and(|load| load.id == Some(id)) && self.gave_up(error)
    }

    /// The engine loads nothing any more. As [`Self::canceled`], for a load it never reported.
    pub(super) fn idle(&mut self, error: EmbeddedSourceError) -> bool {
        self.engine.reports_late
            && self.load.as_ref().is_some_and(|load| load.id.is_none())
            && self.gave_up(error)
    }

    fn gave_up(&mut self, error: EmbeddedSourceError) -> bool {
        self.announced = None;
        let url = self.load.take().map(|load| load.url);
        self.ours = false;
        if self.status != DocumentStatus::Pending {
            return false;
        }
        let url = url.filter(|url| !url.is_empty());
        self.retry = Some(Retry::Load(url.unwrap_or_else(|| self.source.clone())));
        self.fail_with(error);
        true
    }

    /// The policy refused `url` at the top level, or as a download. Whether the box waited for it
    /// and is empty now.
    pub(super) fn refused(&mut self, url: &str, error: EmbeddedSourceError) -> bool {
        if self.is_over() {
            return false;
        }
        self.refused = Some(url.to_string());
        if self.status == DocumentStatus::Pending && self.page.is_none() {
            // The address before the redirect.
            self.retry = Some(Retry::Load(self.source.clone()));
            self.fail_with(error);
            return true;
        }
        // The load that was sent there; the other engines say themselves that it is over.
        if self.engine.reports_late && self.load.as_ref().is_some_and(|load| load.id.is_none()) {
            return self.gave_up(error);
        }
        false
    }

    /// `src` cannot be shown at all.
    pub(super) fn unusable(&mut self, src: &str, error: EmbeddedSourceError) {
        self.src = src.to_string();
        self.page = None;
        self.strange_history = true;
        self.retry = Some(Retry::Source);
        self.fail_with(error);
    }

    /// The engine took a command of ours not at all.
    pub(super) fn not_sent(&mut self, error: EmbeddedSourceError) {
        if !self.is_over() {
            self.retry = Some(Retry::Load(self.source.clone()));
            self.fail_with(error);
        }
    }

    /// The process of an ordinary document ended; one native code owns ends with it.
    pub(super) fn crashed(&mut self, error: EmbeddedSourceError) {
        let page = self.page.take().map(|page| page.url);
        let load = self.load.take().map(|load| load.url);
        let url = page.or(load).filter(|url| !url.is_empty());
        self.retry = Some(Retry::Reopen(url.unwrap_or_else(|| self.source.clone())));
        self.engine_goes_back = false;
        self.fail_with(error);
    }

    /// Native code that owns it ended it.
    pub(super) fn end(&mut self) {
        self.status = DocumentStatus::Closed;
        self.error = None;
        self.page = None;
        self.load = None;
    }

    /// The engine's address changed. The address to report, when the document on screen went on in
    /// place.
    pub(super) fn moved(&mut self, url: &str) -> Option<(String, String)> {
        self.address = url.to_string();
        if let Some(back) = &mut self.going_back {
            *back = url.to_string();
            return None;
        }
        if self.announced.as_deref() == Some(url) {
            return None;
        }
        self.steps_to(url)
    }

    /// The engine loads nothing any more. If it went back and began no load for that, the step was
    /// inside the document on screen: the address to report.
    pub(super) fn settled(&mut self) -> Option<(String, String)> {
        let back = self.going_back.take_if(|back| !back.is_empty())?;
        self.steps_to(&back)
    }

    fn steps_to(&mut self, url: &str) -> Option<(String, String)> {
        if self.waits_for_document() || self.status != DocumentStatus::Done || is_blank(url) {
            return None;
        }
        let page = self.page.as_mut().filter(|page| page.url != url)?;
        page.url = url.to_string();
        let report = (page.url.clone(), page.title.clone());
        self.note_answer();
        // A document that is still loading reports at its end.
        self.load.is_none().then_some(report)
    }

    fn note_answer(&mut self) {
        if let Some(page) = self.page.as_ref().filter(|page| page.form) {
            self.answers.insert(without_fragment(&page.url).to_string());
        }
    }

    pub(super) fn retitled(&mut self, title: &str) {
        self.title = title.to_string();
        if !self.waits_for_document()
            && let Some(page) = &mut self.page
        {
            page.title = title.to_string();
        }
    }

    /// What the engine says now belongs to a document that is not on screen yet.
    fn waits_for_document(&self) -> bool {
        self.load
            .as_ref()
            .is_some_and(|load| !load.drawn && (load.id.is_some() || !self.engine.reports_late))
    }

    pub(super) fn history(&mut self, goes_back: bool) {
        self.engine_goes_back = goes_back;
        // Nothing lay before when the step was asked for: the engine says no more about it.
        self.going_back
            .take_if(|back| !goes_back && back.is_empty());
    }

    fn can_go_back(&self) -> bool {
        if self.is_over() {
            return false;
        }
        self.keeps_one() || (self.engine_goes_back && !self.strange_history)
    }

    /// The box is empty, and the engine still has the document before.
    fn keeps_one(&self) -> bool {
        self.status != DocumentStatus::Done && self.page.is_some()
    }

    pub(super) fn go_back(&mut self) -> Option<Command> {
        // Asked twice at once, WebKit goes one step, and loads that page anew.
        if !self.can_go_back() || self.going_back.is_some() {
            return None;
        }
        if self.keeps_one() {
            self.status = DocumentStatus::Done;
            self.error = None;
            self.retry = None;
            return self.load.take().map(|_| Command::Stop);
        }
        if self.status != DocumentStatus::Done {
            self.wait_for("");
        } else if self.engine.keeps_document {
            self.going_back = Some(String::new());
        }
        self.ours = true;
        Some(Command::GoBack)
    }

    /// Never sends a form: its answer is asked for by address, and a form that failed is gone back
    /// to.
    pub(super) fn reload(&mut self) -> Option<Command> {
        match self.status {
            DocumentStatus::Closed => None,
            DocumentStatus::Done => {
                self.ours = true;
                let page = self.page.as_ref()?;
                let answer = page.form.then(|| without_fragment(&page.url).to_string());
                if self.engine.reports_late {
                    let url = answer.as_ref().unwrap_or(&page.url);
                    self.load = Some(Load::asked(url.clone()));
                }
                Some(answer.map_or(Command::Reload, Command::Load))
            }
            DocumentStatus::Pending => {
                let url = self.load.as_ref().map(|load| load.url.clone())?;
                // On its way back already, whichever address that is.
                if url.is_empty() {
                    return None;
                }
                self.wait_for(url.clone());
                Some(Command::Load(url))
            }
            DocumentStatus::Failed => match self.retry.take() {
                Some(Retry::Source) => {
                    self.retry = Some(Retry::Source);
                    Some(Command::Open(self.src.clone()))
                }
                Some(Retry::Form) if self.can_go_back() => self.go_back(),
                Some(Retry::Reload(url)) => {
                    self.wait_for(url);
                    Some(Command::Reload)
                }
                Some(Retry::Reopen(url)) => {
                    self.wait_for(url.clone());
                    Some(Command::Reopen(url))
                }
                Some(Retry::Load(url)) => {
                    self.wait_for(url.clone());
                    Some(Command::Load(url))
                }
                Some(Retry::Form) | None => {
                    self.wait_for(self.source.clone());
                    Some(Command::Load(self.source.clone()))
                }
            },
        }
    }

    /// What there is to tell the page, unless it knows. `public` names an address as the page may
    /// know it.
    pub(super) fn news(&mut self, public: impl Fn(&str) -> String) -> Option<DocumentSnapshot> {
        let mut now = DocumentSnapshot {
            loading: self.load.is_some(),
            can_go_back: self.can_go_back(),
            error: self.error.clone(),
            ..DocumentSnapshot::empty(&self.src, self.status)
        };
        if self.status == DocumentStatus::Done
            && let Some(page) = &self.page
        {
            now.url = public(&page.url);
            now.title = page.title.clone();
            let host = host_of(&page.url);
            let leaves = self.load.as_ref().is_some_and(|load| {
                !load.drawn && !load.url.is_empty() && host_of(&load.url) != host
            });
            if !leaves {
                now.host = host;
            }
        }
        if self
            .told
            .as_ref()
            .is_some_and(|told| told.says_the_same_as(&now))
        {
            return None;
        }
        self.told = Some(now.clone());
        Some(now)
    }
}

fn is_blank(url: &str) -> bool {
    url.is_empty() || url.eq_ignore_ascii_case("about:blank")
}

fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(address, _)| address)
}

fn same_document(one: &str, other: &str) -> bool {
    without_fragment(one) == without_fragment(other)
}

/// The host of a web address, empty for a file of ours.
fn host_of(url: &str) -> String {
    if super::embedded_document::is_internal_local_url(url) {
        return String::new();
    }
    lingxia_webview::url_host(url).unwrap_or_default()
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
