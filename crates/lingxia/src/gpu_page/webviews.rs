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
use lingxia_view::scene::webview::{WebViewFailure, WebViewInbound, WebViewMount};
use lxapp::web_document::is_granted_source;
use lxapp::{EmbeddedDocumentOptions, EmbeddedErrorCode, OpenEmbeddedError};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

static NEXT_DOC_SEQ: AtomicU64 = AtomicU64::new(1);

struct Entry {
    doc_id: String,
    revision: u64,
    src: String,
    opened: bool,
    ready: bool,
    mount: WebViewMount,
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

/// One load or `src` change the runtime owes a document.
struct Action {
    web_id: String,
    doc_id: String,
    revision: u64,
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
                        changes.actions.push(Action {
                            web_id: mount.web_id.clone(),
                            doc_id: entry.doc_id.clone(),
                            revision: entry.revision,
                            src: mount.src.clone(),
                            was_opened: entry.opened,
                        });
                    }
                }
                None => {
                    let doc_id = next_doc_id(&mount.web_id);
                    self.entries.insert(
                        mount.web_id.clone(),
                        Entry {
                            doc_id: doc_id.clone(),
                            revision: 1,
                            src: mount.src.clone(),
                            opened: false,
                            ready: false,
                            mount: mount.clone(),
                        },
                    );
                    changes.actions.push(Action {
                        web_id: mount.web_id.clone(),
                        doc_id,
                        revision: 1,
                        src: mount.src.clone(),
                        was_opened: false,
                    });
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

    if !replaced.is_empty() {
        for web_id in &replaced {
            deliver(token, web_id.clone(), WebViewInbound::Ready(false));
        }
        // The host keeps one native view per `<webview>`: it lets the old one go first.
        let kept: Vec<WebViewMount> = mounts
            .iter()
            .filter(|mount| !replaced.contains(&mount.web_id))
            .cloned()
            .collect();
        ui_sync(token, &kept);
    }
    ui_sync(token, mounts);

    if !removed.is_empty() {
        std::mem::drop(rong_rt::RongExecutor::global().spawn_blocking(move || {
            if let Some(page) = page_of(token) {
                for doc_id in removed {
                    page.close_embedded_document(&doc_id);
                }
            }
        }));
    }

    for action in actions {
        let Action {
            web_id,
            doc_id,
            revision,
            src,
            was_opened,
        } = action;
        let shown = Shown {
            token,
            web_id,
            doc_id,
            deliver,
            ui_sync,
        };
        std::mem::drop(
            rong_rt::RongExecutor::global()
                .spawn(async move { reconcile_one(shown, revision, src, was_opened).await }),
        );
    }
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

    /// Delivers readiness and `event`, then places the views for it.
    fn settle(&self, ready: bool, event: WebViewInbound) {
        let Some(((), mounts)) = self.update(|entry| entry.ready = ready) else {
            return;
        };
        self.deliver(WebViewInbound::Ready(ready));
        self.deliver(event);
        (self.ui_sync)(self.token, &mounts);
    }
}

async fn reconcile_one(shown: Shown, revision: u64, src: String, was_opened: bool) {
    let Some(page) = page_of(shown.token) else {
        return;
    };
    {
        let mut reg = web_registry();
        let Some(views) = reg.get_mut(&shown.token).filter(|p| {
            p.entries
                .get(&shown.web_id)
                .is_some_and(|e| e.doc_id == shown.doc_id && e.revision == revision)
        }) else {
            return;
        };
        views.page.get_or_insert_with(|| page.clone());
    }

    if was_opened && let Some(doc) = page.embedded_document(&shown.doc_id) {
        let outcome = rong_rt::RongExecutor::global()
            .spawn_blocking(move || doc.set_source(&src))
            .await;
        if let Ok(Err(err)) = outcome {
            shown.settle(
                false,
                WebViewInbound::Error {
                    failure: failure(err.code),
                    message: err.message,
                },
            );
        }
        return;
    }

    let on_load = shown.clone();
    let on_title = shown.clone();
    let on_message = shown.clone();
    let on_blocked = shown.clone();
    let on_error = shown.clone();
    let on_fullscreen = shown.clone();
    let options = EmbeddedDocumentOptions {
        hosts: None,
        on_load: Some(Arc::new(move |url, title| {
            on_load.settle(true, WebViewInbound::Load { url, title });
        })),
        on_title: Some(Arc::new(move |title| {
            on_title.deliver(WebViewInbound::Title(title));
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
        on_error: Some(Arc::new(move |code, message| {
            if code == EmbeddedErrorCode::Network {
                on_error.fail(code, message);
            } else {
                on_error.settle(
                    false,
                    WebViewInbound::Error {
                        failure: failure(code),
                        message,
                    },
                );
            }
        })),
        on_fullscreen: Some(Arc::new(move |fullscreen| {
            on_fullscreen.deliver(WebViewInbound::Fullscreen(fullscreen));
        })),
    };

    match page
        .open_embedded_document_typed(&shown.doc_id, &src, options)
        .await
    {
        Ok(doc) => {
            let opened = shown.update(|entry| {
                entry.opened = true;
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
                let outcome = rong_rt::RongExecutor::global()
                    .spawn_blocking(move || doc.set_source(&newer_src))
                    .await;
                if let Ok(Err(err)) = outcome {
                    shown.deliver(WebViewInbound::Ready(false));
                    shown.fail(err.code, err.message);
                }
            }
        }
        Err(error) => {
            if shown
                .update(|entry| entry.revision == revision)
                .is_none_or(|(current, _)| !current)
            {
                return;
            }
            let (code, message) = match error {
                OpenEmbeddedError::Source(err) => (err.code, err.message),
                OpenEmbeddedError::Runtime(err) => (EmbeddedErrorCode::Network, err.to_string()),
            };
            shown.deliver(WebViewInbound::Ready(false));
            shown.fail(code, message);
        }
    }
}

fn failure(code: EmbeddedErrorCode) -> WebViewFailure {
    match code {
        EmbeddedErrorCode::Source => WebViewFailure::Source,
        EmbeddedErrorCode::NotGranted => WebViewFailure::NotGranted,
        EmbeddedErrorCode::Network => WebViewFailure::Network,
        EmbeddedErrorCode::Crashed => WebViewFailure::Crashed,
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
    use super::{PageWebViews, WebViewMount};

    fn mount(web_id: &str, src: &str) -> WebViewMount {
        WebViewMount {
            scope: 1,
            web_id: web_id.to_string(),
            src: src.to_string(),
            in_top_layer: false,
            degraded: false,
            accessibility_hidden: false,
            handles_drags: false,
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
}
