//! Embedded `<webview>` document lifecycle for GPU pages across Android, Apple, HarmonyOS and
//! Windows.
#[cfg(target_os = "android")]
use lingxia_view_android::lingxia_view;
#[cfg(any(target_os = "ios", target_os = "macos"))]
use lingxia_view_apple::lingxia_view;
#[cfg(target_env = "ohos")]
use lingxia_view_harmony::lingxia_view;
#[cfg(windows)]
use lingxia_view_windows::lingxia_view;

use super::{Token, page_of};
use lingxia_view::scene::webview::{
    WebViewCommand, WebViewFailure, WebViewInbound, WebViewMount, WebViewReport, WebViewStatus,
};
use lxapp::web_document::is_granted_source;
use lxapp::{
    DocumentSnapshot, DocumentStatus, EmbeddedDocumentOptions, EmbeddedErrorCode,
    EmbeddedSourceError, OpenEmbeddedError, Reloaded,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

static NEXT_DOC_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Whoever opens it takes the latest `src`.
    Opening,
    /// The document says itself how it goes on, also that it is over.
    Open,
    /// It could not be opened.
    Failed,
}

struct Entry {
    doc_id: String,
    revision: u64,
    src: String,
    phase: Phase,
    /// The document is on screen.
    ready: bool,
    /// The number of the last report of it.
    reported: u64,
    mount: WebViewMount,
}

impl Entry {
    fn new(mount: &WebViewMount) -> Self {
        Self {
            doc_id: next_doc_id(&mount.web_id),
            revision: 1,
            src: mount.src.clone(),
            phase: Phase::Opening,
            ready: false,
            reported: 0,
            mount: mount.clone(),
        }
    }
}

fn strip_fragment(s: &str) -> &str {
    s.split('#').next().unwrap_or(s)
}

#[derive(Default)]
struct PageWebViews {
    entries: BTreeMap<String, Entry>,
    order: Vec<String>,
    /// The page documents were opened on. Kept to close them: by teardown the page may have
    /// left its app, and the documents keep it alive until they close.
    page: Option<lxapp::PageInstance>,
}

impl PageWebViews {
    fn current_mounts(&self) -> Vec<WebViewMount> {
        self.order
            .iter()
            .filter_map(|id| self.entries.get(id).map(|e| e.mount.clone()))
            .collect()
    }
}

static WEB_REGISTRY: LazyLock<Mutex<HashMap<Token, PageWebViews>>> =
    LazyLock::new(Default::default);

fn web_registry() -> MutexGuard<'static, HashMap<Token, PageWebViews>> {
    WEB_REGISTRY.lock().unwrap_or_else(|p| p.into_inner())
}

// Monotonic child document suffix: ArkWeb keys native controllers globally by `webTag`, and
// re-entering the same page path reuses the parent page `webtag` while the outgoing `Web` node
// is still tearing down asynchronously.
fn next_doc_id(web_id: &str) -> String {
    let seq = NEXT_DOC_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{web_id}-{seq}")
}

fn doc_id_of(token: Token, web_id: &str) -> Option<String> {
    web_registry()
        .get(&token)
        .and_then(|p| p.entries.get(web_id))
        .map(|e| e.doc_id.clone())
}

/// A document to open, or the `src` one that is open is to go to.
struct Action {
    web_id: String,
    doc_id: String,
    src: String,
    was_opened: bool,
}

#[derive(Default)]
struct Changes {
    /// Documents that leave the page.
    removed: Vec<String>,
    /// `<webview>`s that stay and get a new document in a view of its own.
    replaced: Vec<String>,
    actions: Vec<Action>,
}

impl PageWebViews {
    fn apply(&mut self, mounts: &[WebViewMount]) -> Changes {
        let mut changes = Changes::default();
        let next_order: Vec<String> = mounts.iter().map(|m| m.web_id.clone()).collect();
        let stale: Vec<String> = self
            .entries
            .keys()
            .filter(|id| !next_order.contains(id))
            .cloned()
            .collect();
        for id in stale {
            if let Some(old) = self.entries.remove(&id) {
                changes.removed.push(old.doc_id);
            }
        }
        self.order = next_order;
        for mount in mounts {
            // What native code owns shares no view with what the page loads: neither may meet the
            // other's history, cookies or late events.
            if let Some(entry) = self.entries.get(&mount.web_id)
                && entry.src != mount.src
                && (is_granted_source(&entry.src) || is_granted_source(&mount.src))
                && let Some(old) = self.entries.remove(&mount.web_id)
            {
                changes.removed.push(old.doc_id);
                changes.replaced.push(mount.web_id.clone());
            }
            match self.entries.get_mut(&mount.web_id) {
                Some(entry) => {
                    entry.mount = mount.clone();
                    if entry.src != mount.src {
                        if strip_fragment(&entry.src) != strip_fragment(&mount.src) {
                            entry.ready = false;
                        }
                        entry.revision += 1;
                        entry.src = mount.src.clone();
                        let was_opened = entry.phase == Phase::Open;
                        if entry.phase != Phase::Opening {
                            if !was_opened {
                                entry.phase = Phase::Opening;
                            }
                            changes.actions.push(Action {
                                web_id: mount.web_id.clone(),
                                doc_id: entry.doc_id.clone(),
                                src: mount.src.clone(),
                                was_opened,
                            });
                        }
                    }
                }
                None => {
                    let entry = Entry::new(mount);
                    changes.actions.push(Action {
                        web_id: mount.web_id.clone(),
                        doc_id: entry.doc_id.clone(),
                        src: mount.src.clone(),
                        was_opened: false,
                    });
                    self.entries.insert(mount.web_id.clone(), entry);
                }
            }
        }
        changes
    }
}

type Deliver = fn(Token, String, WebViewInbound);
type UiSync = fn(Token, &[WebViewMount]);

pub(crate) fn sync_webviews(
    token: Token,
    mounts: &[WebViewMount],
    deliver: Deliver,
    ui_sync: UiSync,
) {
    let (changes, opened_on) = {
        let mut reg = web_registry();
        if mounts.is_empty() && !reg.contains_key(&token) {
            return;
        }
        let views = reg.entry(token).or_default();
        let changes = views.apply(mounts);
        let opened_on = views.page.clone();
        if views.entries.is_empty() {
            reg.remove(&token);
        }
        (changes, opened_on)
    };
    let Changes {
        removed,
        replaced,
        actions,
    } = changes;

    // Before anything queued: a document native code granted ends as it leaves, and goes to the
    // first `<webview>` that names it.
    if (!removed.is_empty() || !actions.is_empty())
        && let Some(page) = opened_on.or_else(|| page_of(token))
    {
        for doc_id in &removed {
            page.release_web_document(doc_id);
        }
        for action in &actions {
            page.claim_web_document(&action.src, &action.doc_id);
        }
    }

    if replaced.is_empty() {
        ui_sync(token, mounts);
    } else {
        for mount in mounts.iter().filter(|m| replaced.contains(&m.web_id)) {
            let report = report_of(DocumentSnapshot::pending(&mount.src));
            deliver(token, mount.web_id.clone(), WebViewInbound::State(report));
        }
        replace_views(token, mounts, &replaced, ui_sync);
    }

    if !removed.is_empty() {
        std::mem::drop(rong_rt::RongExecutor::global().spawn_blocking(move || {
            if let Some(page) = page_of(token) {
                for doc_id in removed {
                    page.close_embedded_document(&doc_id);
                }
            }
        }));
    }

    let shown = |action: &Action| Shown {
        token,
        web_id: action.web_id.clone(),
        doc_id: action.doc_id.clone(),
        deliver,
        ui_sync,
    };
    // New documents start in turn, what the person looks at first; one already open waits for none.
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    let actions = {
        let (open, mut new): (Vec<_>, Vec<_>) = actions.into_iter().partition(|a| a.was_opened);
        new.sort_by_key(|a| start_rank(mounts, &a.web_id));
        if !new.is_empty() {
            let new: Vec<_> = new.into_iter().map(|a| (shown(&a), a.src)).collect();
            std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
                for (shown, src) in new {
                    reconcile_one(shown, src, false).await;
                }
            }));
        }
        open
    };
    for action in actions {
        let shown = shown(&action);
        std::mem::drop(
            rong_rt::RongExecutor::global()
                .spawn(async move { reconcile_one(shown, action.src, action.was_opened).await }),
        );
    }
}

/// The host keeps one native view per `<webview>`: it lets the old ones go first.
fn replace_views(token: Token, mounts: &[WebViewMount], replaced: &[String], ui_sync: UiSync) {
    let kept: Vec<WebViewMount> = mounts
        .iter()
        .filter(|mount| !replaced.contains(&mount.web_id))
        .cloned()
        .collect();
    ui_sync(token, &kept);
    ui_sync(token, mounts);
}

/// What the page asks of the document in `web_id`.
pub(crate) fn command_webview(
    token: Token,
    web_id: &str,
    command: WebViewCommand,
    deliver: Deliver,
    ui_sync: UiSync,
) {
    let Some((doc_id, phase)) = web_registry()
        .get(&token)
        .and_then(|views| views.entries.get(web_id))
        .map(|entry| (entry.doc_id.clone(), entry.phase))
    else {
        return;
    };
    let shown = Shown {
        token,
        web_id: web_id.to_string(),
        doc_id,
        deliver,
        ui_sync,
    };
    std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
        let Some(page) = page_of(token) else {
            return;
        };
        let start_at = match (phase, command) {
            (Phase::Open, _) => {
                let Some(doc) = page.embedded_document(&shown.doc_id) else {
                    return;
                };
                let outcome = rong_rt::RongExecutor::global()
                    .spawn_blocking(move || match command {
                        WebViewCommand::Reload => doc.reload(),
                        WebViewCommand::GoBack => {
                            doc.go_back();
                            Reloaded::Here
                        }
                    })
                    .await;
                match outcome {
                    Ok(Reloaded::InNewView { start_at }) => start_at,
                    _ => return,
                }
            }
            (Phase::Failed, WebViewCommand::Reload) => None,
            _ => return,
        };
        if let Some(shown) = shown.in_a_new_view(&page) {
            open(shown, page, start_at).await;
        }
    }));
}

/// One document of a `<webview>`. The `<webview>` may show another by the time a late event of
/// this one comes, and then hears nothing of it.
#[derive(Clone)]
struct Shown {
    token: Token,
    web_id: String,
    doc_id: String,
    deliver: Deliver,
    ui_sync: UiSync,
}

impl Shown {
    fn deliver(&self, event: WebViewInbound) {
        if doc_id_of(self.token, &self.web_id).as_ref() == Some(&self.doc_id) {
            (self.deliver)(self.token, self.web_id.clone(), event);
        }
    }

    fn fail(&self, code: EmbeddedErrorCode, message: String) {
        self.deliver(WebViewInbound::Error {
            failure: failure(code),
            message,
        });
    }

    /// Changes this document's entry; the page's mounts as they are then, or `None` once the
    /// `<webview>` shows another.
    fn update<R>(&self, change: impl FnOnce(&mut Entry) -> R) -> Option<(R, Vec<WebViewMount>)> {
        let mut reg = web_registry();
        let views = reg.get_mut(&self.token)?;
        let entry = views
            .entries
            .get_mut(&self.web_id)
            .filter(|entry| entry.doc_id == self.doc_id)?;
        let changed = change(entry);
        Some((changed, views.current_mounts()))
    }

    /// Tells the page what its box shows, and places the view for it. Nothing of a `src` the page
    /// has left behind.
    fn report(&self, now: DocumentSnapshot) {
        let ready = now.status == DocumentStatus::Done;
        let placed = self.update(|entry| {
            let news = now.sequence >= entry.reported
                && strip_fragment(&now.src) == strip_fragment(&entry.src);
            news.then(|| {
                entry.reported = now.sequence;
                std::mem::replace(&mut entry.ready, ready) != ready
            })
        });
        let Some((Some(moved), mounts)) = placed else {
            return;
        };
        self.deliver(WebViewInbound::State(report_of(now)));
        if moved {
            (self.ui_sync)(self.token, &mounts);
        }
    }

    /// Whether the page hears that a load failed.
    fn is_heard(&self) -> bool {
        self.update(|entry| entry.mount.heard)
            .is_some_and(|(heard, _)| heard)
    }

    /// The same `<webview>` with a document yet to be opened, in place of this one.
    fn in_a_new_view(self, page: &lxapp::PageInstance) -> Option<Self> {
        let ((doc_id, src), mounts) = self
            .update(|entry| {
                // Another command did it already.
                if entry.phase == Phase::Opening {
                    return None;
                }
                *entry = Entry {
                    revision: entry.revision + 1,
                    ..Entry::new(&entry.mount)
                };
                Some((entry.doc_id.clone(), entry.src.clone()))
            })
            .and_then(|(new, mounts)| Some((new?, mounts)))?;
        let new = Self {
            doc_id,
            ..self.clone()
        };
        new.report(DocumentSnapshot::pending(&src));
        replace_views(
            self.token,
            &mounts,
            std::slice::from_ref(&self.web_id),
            self.ui_sync,
        );
        let page = page.clone();
        std::mem::drop(rong_rt::RongExecutor::global().spawn_blocking(move || {
            page.close_embedded_document(&self.doc_id);
        }));
        Some(new)
    }
}

fn report_of(now: DocumentSnapshot) -> WebViewReport {
    WebViewReport {
        sequence: now.sequence,
        src: now.src,
        status: match now.status {
            DocumentStatus::Pending => WebViewStatus::Pending,
            DocumentStatus::Done => WebViewStatus::Done,
            DocumentStatus::Failed => WebViewStatus::Failed,
            DocumentStatus::Closed => WebViewStatus::Closed,
        },
        loading: now.loading,
        host: now.host,
        can_go_back: now.can_go_back,
        url: now.url,
        title: now.title,
        error: now.error.map(|error| (failure(error.code), error.message)),
    }
}

async fn reconcile_one(shown: Shown, src: String, was_opened: bool) {
    let Some(page) = page_of(shown.token) else {
        return;
    };
    {
        let mut reg = web_registry();
        let Some(views) = reg.get_mut(&shown.token).filter(|p| {
            p.entries
                .get(&shown.web_id)
                .is_some_and(|e| e.doc_id == shown.doc_id)
        }) else {
            return;
        };
        views.page.get_or_insert_with(|| page.clone());
    }
    if !was_opened {
        open(shown, page, None).await;
    } else if let Some(doc) = page.embedded_document(&shown.doc_id) {
        let _ = rong_rt::RongExecutor::global()
            .spawn_blocking(move || doc.set_source(&src))
            .await;
    }
}

/// Opens the document of `shown` with its `src`, whichever that is by then, at `start_at` when the
/// document was there before.
async fn open(shown: Shown, page: lxapp::PageInstance, start_at: Option<String>) {
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    one_at_a_time(&STARTING, open_now(shown, page, start_at), main_turn()).await;
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    open_now(shown, page, start_at).await;
}

/// WebKit starts a document's web process on the main thread, reading every installed font for
/// it: tens of ms each, over a hundred on a slow Mac. Started together, a page's documents would
/// hold the main thread in one turn and no frame of the page could show between them.
#[cfg(any(target_os = "ios", target_os = "macos"))]
static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The top layer's `<webview>` starts before the page's, and those off screen last.
#[cfg(any(target_os = "ios", target_os = "macos"))]
fn start_rank(mounts: &[WebViewMount], web_id: &str) -> u8 {
    let Some(mount) = mounts.iter().find(|mount| mount.web_id == web_id) else {
        return 2;
    };
    let [_, _, width, height] = mount.visible_bounds;
    match (width > 0.0 && height > 0.0, mount.in_top_layer) {
        (false, _) => 2,
        (true, false) => 1,
        (true, true) => 0,
    }
}

/// Runs `start` once those before it are done and the main thread took a turn after each.
#[cfg(any(target_os = "ios", target_os = "macos"))]
async fn one_at_a_time(
    line: &tokio::sync::Mutex<()>,
    start: impl Future<Output = ()>,
    turn: impl Future<Output = ()>,
) {
    let _place = line.lock().await;
    start.await;
    turn.await;
}

/// Returns once the main thread is past what is queued for it now.
#[cfg(any(target_os = "ios", target_os = "macos"))]
async fn main_turn() {
    let (passed, wait) = tokio::sync::oneshot::channel();
    lingxia_view_apple::post_main(Box::new(move || {
        let _ = passed.send(());
    }));
    let _ = wait.await;
}

async fn open_now(shown: Shown, page: lxapp::PageInstance, mut start_at: Option<String>) {
    loop {
        // Its page or `<webview>` may be gone by the time its turn comes.
        let Some(((src, revision), _)) = shown.update(|entry| (entry.src.clone(), entry.revision))
        else {
            return;
        };
        let options = options(&shown, start_at.take());
        let error = match page
            .open_embedded_document_typed(&shown.doc_id, &src, options)
            .await
        {
            Ok(doc) => {
                let opened = shown.update(|entry| {
                    entry.phase = Phase::Open;
                    (entry.revision != revision).then(|| entry.src.clone())
                });
                let Some((newer_src, mounts)) = opened else {
                    std::mem::drop(rong_rt::RongExecutor::global().spawn_blocking(move || {
                        page.close_embedded_document(&shown.doc_id);
                    }));
                    return;
                };
                (shown.ui_sync)(shown.token, &mounts);
                if let Some(newer_src) = newer_src {
                    let _ = rong_rt::RongExecutor::global()
                        .spawn_blocking(move || doc.set_source(&newer_src))
                        .await;
                }
                return;
            }
            Err(OpenEmbeddedError::Closed) => {
                shown.update(|entry| entry.phase = Phase::Open);
                return;
            }
            Err(OpenEmbeddedError::Source(error)) => error,
            Err(OpenEmbeddedError::Runtime(error)) => EmbeddedSourceError {
                code: EmbeddedErrorCode::Network,
                message: error.to_string(),
            },
        };
        let failed = shown.update(|entry| {
            let current = entry.revision == revision;
            if current {
                entry.phase = Phase::Failed;
            }
            current
        });
        match failed {
            None => return,
            // The page gave it another `src` meanwhile.
            Some((false, _)) => continue,
            Some((true, _)) => {}
        }
        if !shown.is_heard()
            && let Some(warn) = page.empty_box_warning(&src)
        {
            warn();
        }
        shown.report(DocumentSnapshot::failed(&src, error.clone()));
        shown.fail(error.code, error.message);
        return;
    }
}

fn options(shown: &Shown, start_at: Option<String>) -> EmbeddedDocumentOptions {
    let on_state = shown.clone();
    let listens = shown.clone();
    let on_load = shown.clone();
    let on_message = shown.clone();
    let on_blocked = shown.clone();
    let on_error = shown.clone();
    let on_fullscreen = shown.clone();
    EmbeddedDocumentOptions {
        hosts: None,
        start_at,
        on_state: Some(Arc::new(move |now| on_state.report(now))),
        listens: Some(Arc::new(move || listens.is_heard())),
        on_load: Some(Arc::new(move |url, title| {
            on_load.deliver(WebViewInbound::Load { url, title });
        })),
        on_message: Some(Arc::new(move |msg| {
            on_message.deliver(WebViewInbound::Message {
                json: msg.json,
                origin: msg.origin,
                queued: msg.queued,
            });
        })),
        on_blocked: Some(Arc::new(move |blocked| {
            on_blocked.deliver(WebViewInbound::Blocked { url: blocked.url });
        })),
        on_error: Some(Arc::new(move |code, message| on_error.fail(code, message))),
        on_fullscreen: Some(Arc::new(move |fullscreen| {
            on_fullscreen.deliver(WebViewInbound::Fullscreen(fullscreen));
        })),
    }
}

fn failure(code: EmbeddedErrorCode) -> WebViewFailure {
    match code {
        EmbeddedErrorCode::Source => WebViewFailure::Source,
        EmbeddedErrorCode::NotGranted => WebViewFailure::NotGranted,
        EmbeddedErrorCode::Network => WebViewFailure::Network,
        EmbeddedErrorCode::Crashed => WebViewFailure::Crashed,
        EmbeddedErrorCode::Download => WebViewFailure::Download,
        EmbeddedErrorCode::OpensApp => WebViewFailure::OpensApp,
        EmbeddedErrorCode::Unsupported => WebViewFailure::Unsupported,
    }
}

pub(crate) fn exit_webview_fullscreen(token: Token, web_id: &str) {
    let Some(doc_id) = doc_id_of(token, web_id) else {
        return;
    };
    std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
        if let Some(page) = page_of(token)
            && let Some(doc) = page.embedded_document(&doc_id)
        {
            let _ = doc.exit_fullscreen();
        }
    }));
}

pub(crate) fn clear_webviews(token: Token, ui_clear: Option<fn(Token)>) {
    let removed = web_registry().remove(&token);
    let mut page = None;
    if let Some(views) = removed {
        page = views.page.or_else(|| page_of(token));
        if let Some(page) = &page {
            for entry in views.entries.values() {
                page.release_web_document(&entry.doc_id);
            }
        }
    }
    if let Some(clear) = ui_clear {
        clear(token);
    }
    if let Some(page) = page {
        std::mem::drop(rong_rt::RongExecutor::global().spawn_blocking(move || {
            page.close_all_embedded_documents();
        }));
    }
}

#[cfg(target_os = "android")]
pub(crate) fn is_ready(token: Token, web_id: &str) -> bool {
    web_registry()
        .get(&token)
        .and_then(|p| p.entries.get(web_id))
        .is_some_and(|e| e.ready)
}

#[cfg(target_os = "android")]
pub(crate) fn java_webview<'a>(
    env: &mut jni::Env<'a>,
    token: Token,
    web_id: &str,
) -> Result<jni::objects::JObject<'a>, jni::errors::Error> {
    let Some(doc_id) = doc_id_of(token, web_id) else {
        return Ok(jni::objects::JObject::null());
    };
    let Some(doc) = page_of(token).and_then(|page| page.embedded_document(&doc_id)) else {
        return Ok(jni::objects::JObject::null());
    };
    env.new_local_ref(doc.webview().get_java_webview())
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn apple_webview_ptr(token: Token, web_id: &str) -> usize {
    let Some(doc_id) = doc_id_of(token, web_id) else {
        return 0;
    };
    page_of(token)
        .and_then(|page| page.embedded_document(&doc_id))
        .map(|doc| doc.webview().get_swift_webview_ptr())
        .unwrap_or(0)
}

#[cfg(target_env = "ohos")]
pub(crate) fn has_webviews(token: Token) -> bool {
    web_registry()
        .get(&token)
        .is_some_and(|p| !p.entries.is_empty())
}

#[cfg(windows)]
pub(crate) fn child_webtag(token: Token, web_id: &str) -> Option<lingxia_webview::WebTag> {
    let doc_id = doc_id_of(token, web_id)?;
    page_of(token)?.webtag().child(&doc_id)
}

#[cfg(target_env = "ohos")]
pub(crate) fn child_webtag(token: Token, web_id: &str) -> Option<String> {
    let doc_id = doc_id_of(token, web_id)?;
    page_of(token)?
        .webtag()
        .child(&doc_id)
        .map(|tag| tag.as_str().to_owned())
}

#[cfg(test)]
mod tests {
    use super::{
        DocumentSnapshot, DocumentStatus, PageWebViews, Shown, Token, WebViewInbound, WebViewMount,
        WebViewStatus, web_registry,
    };
    use std::sync::Mutex;

    fn mount(web_id: &str, src: &str) -> WebViewMount {
        WebViewMount {
            scope: 1,
            web_id: web_id.to_string(),
            src: src.to_string(),
            in_top_layer: false,
            degraded: false,
            accessibility_hidden: false,
            handles_drags: false,
            heard: false,
            dark: false,
            bounds: [0.0, 0.0, 300.0, 200.0],
            size: [300.0, 200.0],
            visible_bounds: [0.0, 0.0, 300.0, 200.0],
            clips: Vec::new(),
            radius: 0.0,
            radii: None,
            occluders: Vec::new(),
        }
    }

    // Six documents started in one turn held a page's frames for a second on a slow Mac.
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    #[tokio::test]
    async fn the_main_thread_gets_a_turn_between_two_documents_that_start() {
        let line = tokio::sync::Mutex::new(());
        let (main, mut queue) = tokio::sync::mpsc::unbounded_channel();
        let document = |id: u32| {
            let (start, turn) = (main.clone(), main.clone());
            super::one_at_a_time(
                &line,
                async move {
                    // As a load does: queued for the main thread, not waited for.
                    start.send((id, None)).unwrap();
                },
                async move {
                    let (passed, wait) = tokio::sync::oneshot::channel();
                    turn.send((id, Some(passed))).unwrap();
                    wait.await.unwrap();
                },
            )
        };
        let main_thread = async {
            let mut turns: Vec<Vec<u32>> = Vec::new();
            while turns.iter().flatten().count() < 3 {
                tokio::task::yield_now().await;
                let mut turn = Vec::new();
                while let Ok((id, passed)) = queue.try_recv() {
                    match passed {
                        Some(passed) => passed.send(()).unwrap(),
                        None => turn.push(id),
                    }
                }
                turns.push(turn);
            }
            turns.retain(|turn| !turn.is_empty());
            turns
        };
        let (.., turns) = tokio::join!(document(1), document(2), document(3), main_thread);
        assert_eq!(turns, [[1], [2], [3]]);
    }

    #[cfg(any(target_os = "ios", target_os = "macos"))]
    #[test]
    fn what_the_person_looks_at_starts_first() {
        let below = WebViewMount {
            visible_bounds: [0.0, 900.0, 300.0, 0.0],
            ..mount("below", "https://a.example/")
        };
        let sheet = WebViewMount {
            in_top_layer: true,
            ..mount("sheet", "https://a.example/")
        };
        let mounts = [
            below,
            mount("first", "https://a.example/"),
            mount("second", "https://a.example/"),
            sheet,
        ];
        let mut actions = PageWebViews::default().apply(&mounts).actions;
        actions.sort_by_key(|action| super::start_rank(&mounts, &action.web_id));
        let order: Vec<_> = actions.iter().map(|a| a.web_id.as_str()).collect();
        assert_eq!(order, ["sheet", "first", "second", "below"]);
    }

    // What `open_now` asks before it opens anything.
    #[test]
    fn a_closed_page_has_no_document_left_to_open() {
        let token = Token::MAX - 1;
        let mut views = PageWebViews::default();
        let action = views
            .apply(&[mount("wv-1", "https://a.example/")])
            .actions
            .remove(0);
        let shown = Shown {
            token,
            web_id: action.web_id,
            doc_id: action.doc_id,
            deliver: |_, _, _| {},
            ui_sync: |_, _| {},
        };
        web_registry().insert(token, views);
        assert!(shown.update(|_| ()).is_some());
        super::clear_webviews(token, None);
        assert!(shown.update(|_| ()).is_none());
    }

    // One view would keep the history and cookies of what it showed before.
    #[test]
    fn a_granted_document_shares_no_view_with_another_source() {
        let mut views = PageWebViews::default();
        let sources = [
            ("https://a.example/", true),
            ("https://b.example/", false),
            ("lx-web-document:one", true),
            ("lx-web-document:one", false),
            ("lx-web-document:two", true),
            ("https://a.example/", true),
        ];
        let mut shown = None;
        for (src, new_view) in sources {
            let changes = views.apply(&[mount("wv-1", src)]);
            let doc_id = views.entries["wv-1"].doc_id.clone();
            assert_eq!(shown.as_ref() != Some(&doc_id), new_view, "{src}");
            if let Some(old) = shown.replace(doc_id.clone())
                && new_view
            {
                assert_eq!(changes.removed, [old], "{src}");
                assert_eq!(changes.replaced, ["wv-1"], "{src}");
                assert_eq!(changes.actions[0].doc_id, doc_id);
                assert!(!changes.actions[0].was_opened);
            } else {
                assert!(changes.removed.is_empty() && changes.replaced.is_empty());
            }
        }
        let changes = views.apply(&[]);
        assert_eq!(changes.removed, [shown.unwrap()]);
    }

    #[test]
    fn a_page_hears_nothing_of_a_document_it_has_left() {
        static TOLD: Mutex<Vec<(String, WebViewStatus)>> = Mutex::new(Vec::new());
        static PLACED: Mutex<usize> = Mutex::new(0);
        fn tell(_: Token, _: String, event: WebViewInbound) {
            if let WebViewInbound::State(report) = event {
                TOLD.lock().unwrap().push((report.src, report.status));
            }
        }
        fn place(_: Token, _: &[WebViewMount]) {
            *PLACED.lock().unwrap() += 1;
        }
        const TOKEN: Token = Token::MAX;
        let mut views = PageWebViews::default();
        views.apply(&[mount("wv-1", "https://a.example/form")]);
        let shown = Shown {
            token: TOKEN,
            web_id: "wv-1".into(),
            doc_id: views.entries["wv-1"].doc_id.clone(),
            deliver: tell,
            ui_sync: place,
        };
        web_registry().insert(TOKEN, views);
        let done = |src: &str| DocumentSnapshot {
            loading: false,
            status: DocumentStatus::Done,
            ..DocumentSnapshot::pending(src)
        };

        let late = DocumentSnapshot::pending("https://a.example/form");
        shown.report(done("https://a.example/form#name"));
        shown.report(late);
        let of_the_old_source = done("https://a.example/form");
        web_registry()
            .get_mut(&TOKEN)
            .unwrap()
            .apply(&[mount("wv-1", "https://b.example/")]);
        shown.report(of_the_old_source);
        assert_eq!(
            *TOLD.lock().unwrap(),
            [(
                "https://a.example/form#name".to_string(),
                WebViewStatus::Done
            )]
        );
        assert_eq!(*PLACED.lock().unwrap(), 1, "the view came on screen once");

        // Another document took its place: it is not even asked whether anybody listens.
        web_registry()
            .get_mut(&TOKEN)
            .unwrap()
            .apply(&[mount("wv-1", "lx-web-document:one")]);
        shown.report(done("lx-web-document:one"));
        assert_eq!(TOLD.lock().unwrap().len(), 1);
        web_registry().remove(&TOKEN);
    }
}
