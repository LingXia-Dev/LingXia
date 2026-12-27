//! WebView lifecycle for browser tabs: creation, the per-tab delegate, the
//! ready/replay flow, and find/load/destroy helpers.

use crate::BUILTIN_BROWSER_APPID;
use crate::chooser::browser_choose_files;
use crate::downloads::browser_download_resource;
use crate::policy::{BrowserNavigationPolicySession, normalize_browser_target_url};
use crate::tabs::{
    TabCreateState, browser_clear_pending_if_token_matches,
    browser_commit_navigation_if_token_matches, browser_create_token_for_path,
    browser_finish_webview_create, browser_pending_url_replaced,
    browser_remove_tab_if_token_matches, browser_tab_create_state, browser_tab_generation_matches,
    ensure_browser_lxapp,
};
use crate::types::{BrowserNavigationPolicyDecision, BrowserNavigationPolicyRequest};
use lingxia_log::{LogBuilder, LogLevel as LxLogLevel, LogTag};
use lingxia_platform::traits::links::{OpenUrlRequest, OpenUrlTarget};
use lingxia_webview::runtime::{
    destroy_webview_if_matches as destroy_managed_webview_if_matches,
    find_webview as find_managed_webview,
};
use lingxia_webview::{
    FileChooserResponse, IncomingWebMessage, LoadDataRequest, LoadError, LoadErrorPage, LogLevel,
    NativeWebViewId, NavigationEvent, NavigationPolicy, NavigationProgress, NewWindowPolicy,
    UserAgentOverride, WebTag, WebView, WebViewBuilder, WebViewController, WebViewDataMode,
    WebViewDelegate, WebViewError, WebViewSession, WebViewStateChange, render_load_error_page,
};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Browser tab WebView delegate
// ---------------------------------------------------------------------------

/// WebView delegate for browser tab WebViews. Tab documents are web content:
/// they update browser tab state and have no LingXia bridge.
struct BrowserTabDelegate {
    tab_id: String,
    page_path: String,
    session_id: u64,
    create_token: u64,
    data_mode: WebViewDataMode,
    /// The callback window whose document this tab is.
    callback_surface: Option<Arc<str>>,
    navigation: std::sync::Mutex<BrowserTabNavigationState>,
}

#[derive(Default)]
struct BrowserTabNavigationState {
    /// Canonical attempt-correlation fold over typed navigation events.
    progress: NavigationProgress,
    /// True from a document load failure until the next real navigation
    /// starts. While set, Location/Title changes are suppressed so the tab
    /// keeps showing the failing URL, and the error document never records a
    /// visit.
    showing_error_page: bool,
    /// The error document was handed to the WebView and its own load has
    /// not started yet.
    error_document_pending: bool,
    /// The error document is there. One that crashes before is not tried again.
    error_document_drawn: bool,
    /// The last address suppressed under the error document. WebKit names the
    /// next page's before that page starts, and does not repeat it.
    suppressed_url: Option<String>,
}

impl BrowserTabNavigationState {
    /// The first load will be the error document.
    fn at_error_document() -> Self {
        Self {
            showing_error_page: true,
            error_document_pending: true,
            ..Self::default()
        }
    }
}

/// The error document's URL. Engines report it differently, so the
/// document is told apart by delegate state, not by this URL.
const BROWSER_LOAD_ERROR_URL: &str = "about:blank";

impl BrowserTabDelegate {
    fn records_browser_history(&self) -> bool {
        // Read live: a docked tab promoted into the main browser records
        // history from then on.
        self.data_mode != WebViewDataMode::Ephemeral
            && self.callback_surface.is_none()
            && !crate::tabs::is_standalone_tab(&self.tab_id)
    }

    fn set_error_document(&self, showing: bool) {
        crate::tabs::browser_set_error_document_if_token_matches(
            &self.tab_id,
            self.session_id,
            self.create_token,
            showing,
        );
    }

    fn show_load_error(&self, error: &LoadError) {
        let failing_url = error.failing_url.as_deref().unwrap_or_default();
        let title =
            lingxia_platform::i18n::text("webview.load_error_title", "Couldn't load this page");
        let message = lingxia_platform::i18n::text(
            "webview.load_error_message",
            "Check your connection and try again.",
        );
        self.show_error_document(&title, &message, failing_url);
    }

    fn show_error_document(&self, title: &str, message: &str, retry_url: &str) {
        let _ = crate::tabs::browser_update_tab_info_if_token_matches(
            &self.tab_id,
            self.session_id,
            self.create_token,
            (!retry_url.is_empty()).then_some(retry_url),
            Some(title),
        );
        let Ok(webview) = browser_find_webview(&self.page_path, self.session_id) else {
            return;
        };
        if let Some(url) = crate::tabs::browser_tab_failed_url(&self.tab_id) {
            webview.note_failed_url(&url);
        }
        if let Err(err) = load_error_document(&webview, title, message, retry_url) {
            if let Ok(mut navigation) = self.navigation.lock() {
                navigation.showing_error_page = false;
                navigation.error_document_pending = false;
            }
            self.set_error_document(false);
            lxapp::warn!(
                "[InternalBrowser] Failed to render load error for tab {}: {}",
                self.tab_id,
                err
            );
        }
    }

    /// The person decides whether the page is loaded again: a load of ours could crash it in a loop.
    fn show_crash(&self) {
        let url = crate::tabs::browser_tab_info(&self.tab_id)
            .and_then(|tab| tab.current_url)
            .filter(|url| !crate::tabs::is_blank_url(url));
        // An error document that crashed unseen is not tried again: the tab goes blank.
        let mut shows = false;
        if url.is_some() {
            let mut navigation = self.navigation.lock().unwrap_or_else(|e| e.into_inner());
            shows = !navigation.showing_error_page || navigation.error_document_drawn;
            navigation.showing_error_page = shows;
            navigation.error_document_pending = shows;
            navigation.error_document_drawn = false;
            drop(navigation);
            self.set_error_document(shows);
        }
        let url = url.filter(|_| shows);
        if !VIEW_SURVIVES_CRASH {
            crate::tabs::replace_crashed_webview(
                &self.tab_id,
                self.session_id,
                self.create_token,
                url,
            );
        } else if let Some(url) = url {
            let (title, message) = crash_texts();
            self.show_error_document(&title, &message, &url);
        }
    }
}

/// Android's view is of no use once its process is gone; the others load again.
const VIEW_SURVIVES_CRASH: bool = !cfg!(target_os = "android");

fn crash_texts() -> (String, String) {
    (
        lingxia_platform::i18n::text("webview.crashed_title", "This page stopped working"),
        lingxia_platform::i18n::text("webview.crashed_message", "Try loading it again."),
    )
}

fn load_error_document(
    webview: &WebView,
    title: &str,
    message: &str,
    retry_url: &str,
) -> Result<(), WebViewError> {
    let retry = lingxia_platform::i18n::text("webview.retry", "Retry");
    let html = render_load_error_page(LoadErrorPage {
        title,
        message,
        retry_label: &retry,
        retry_url,
    });
    webview.load_data(
        LoadDataRequest::new(&html, BROWSER_LOAD_ERROR_URL)
            .with_history_url(BROWSER_LOAD_ERROR_URL),
    )
}

impl WebViewDelegate for BrowserTabDelegate {
    fn on_navigation_event(&self, event: NavigationEvent) {
        let mut navigation = self.navigation.lock().unwrap_or_else(|e| e.into_inner());
        navigation.progress.apply(&event);
        match &event {
            NavigationEvent::Started { requested_url, .. } => {
                // The first load after the error document was handed over is
                // that document; any later navigation ends the error state.
                let was_showing = navigation.showing_error_page;
                navigation.showing_error_page =
                    std::mem::take(&mut navigation.error_document_pending);
                if was_showing && !navigation.showing_error_page {
                    let url = navigation.suppressed_url.take();
                    drop(navigation);
                    self.set_error_document(false);
                    if let Some(url) = url.filter(|url| url == requested_url) {
                        self.on_webview_state_change(WebViewStateChange::Location { url });
                    }
                }
            }
            NavigationEvent::Succeeded { id, final_url } => {
                let is_error_document = navigation.showing_error_page;
                navigation.error_document_pending = false;
                navigation.error_document_drawn = is_error_document;
                let newest = navigation.progress.is_current(*id);
                drop(navigation);
                if newest {
                    crate::tabs::browser_settle_requested_url_if_token_matches(
                        &self.tab_id,
                        self.session_id,
                        self.create_token,
                        true,
                    );
                }
                if is_error_document {
                    return;
                }
                // Persisted history: exactly one visit per success, keyed by
                // the authoritative final URL.
                if self.records_browser_history() {
                    crate::tabs::notify_navigation_finished(
                        &self.tab_id,
                        self.session_id,
                        self.create_token,
                        final_url,
                    );
                }
            }
            NavigationEvent::Failed { id, error } => {
                if navigation.showing_error_page {
                    // The error document itself failed to load; give up rather
                    // than looping, and stop suppressing state updates.
                    navigation.showing_error_page = false;
                    navigation.error_document_pending = false;
                    drop(navigation);
                    self.set_error_document(false);
                    return;
                }
                if !navigation.progress.is_current(*id) {
                    return;
                }
                navigation.showing_error_page = true;
                navigation.error_document_pending = true;
                self.set_error_document(true);
                drop(navigation);
                self.show_load_error(error);
            }
            // Cancellation is control flow (superseded load, intercepted
            // handoff); it never surfaces error UI.
            NavigationEvent::Cancelled { id, .. } => {
                if navigation.progress.is_current(*id) {
                    drop(navigation);
                    crate::tabs::browser_settle_requested_url_if_token_matches(
                        &self.tab_id,
                        self.session_id,
                        self.create_token,
                        false,
                    );
                }
            }
        }
    }

    fn on_web_content_process_terminated(&self, _native_view: NativeWebViewId) {
        if let Some(surface) = &self.callback_surface {
            lxapp::url_surface_crashed(surface);
            return;
        }
        self.show_crash();
    }

    fn on_person_acted(&self) {
        if let Some(surface) = &self.callback_surface {
            lxapp::url_surface_person_acted(surface, false);
        }
    }

    fn on_webview_state_change(&self, change: WebViewStateChange) {
        let mut navigation = self.navigation.lock().unwrap_or_else(|e| e.into_inner());
        if navigation.showing_error_page {
            match change {
                WebViewStateChange::Location { url } => {
                    navigation.suppressed_url = Some(url);
                    return;
                }
                WebViewStateChange::Title { .. } => return,
                _ => {}
            }
        }
        drop(navigation);
        match change {
            WebViewStateChange::Location { url } => {
                // Live tab URL for address displays; never a persisted visit.
                let _ = crate::tabs::browser_update_tab_info_if_token_matches(
                    &self.tab_id,
                    self.session_id,
                    self.create_token,
                    Some(&url),
                    None,
                );
            }
            WebViewStateChange::Title { title } => {
                if let Some(title) = title.as_deref().or(cfg!(windows).then_some("")) {
                    let _ = crate::tabs::browser_update_tab_info_if_token_matches(
                        &self.tab_id,
                        self.session_id,
                        self.create_token,
                        None,
                        Some(title),
                    );
                }
            }
            WebViewStateChange::Favicon { png_bytes } => {
                if !crate::tabs::browser_tab_generation_matches(
                    &self.tab_id,
                    self.session_id,
                    self.create_token,
                ) {
                    return;
                }
                // Empty bytes are the tab-state clearing convention; the
                // persisted site favicon cache is deliberately untouched.
                let _ = crate::tabs::browser_update_tab_favicon(
                    &self.tab_id,
                    png_bytes.unwrap_or_default(),
                );
            }
            WebViewStateChange::BackForwardAvailability {
                can_go_back,
                can_go_forward,
            } => {
                let _ = crate::tabs::browser_update_tab_nav_state(
                    &self.tab_id,
                    can_go_back,
                    can_go_forward,
                );
            }
        }
    }

    // Tab documents are web content with no LingXia bridge to receive.
    fn handle_post_message(&self, _message: IncomingWebMessage) {}

    fn log(&self, level: LogLevel, message: &str) {
        // Its console may hold an address of the sign-in.
        if self.callback_surface.is_some() {
            return;
        }
        let log_level = match level {
            LogLevel::Error => LxLogLevel::Error,
            LogLevel::Warn => LxLogLevel::Warn,
            LogLevel::Info => LxLogLevel::Info,
            LogLevel::Debug | LogLevel::Verbose => LxLogLevel::Debug,
        };
        LogBuilder::new(LogTag::BrowserConsole, message)
            .with_level(log_level)
            .with_path(&self.page_path)
            .with_appid(BUILTIN_BROWSER_APPID.to_string());
    }
}

// ---------------------------------------------------------------------------
// WebView helpers — thin wrappers around lingxia-webview cross-platform API
// ---------------------------------------------------------------------------

pub(crate) fn browser_webtag(path: &str, session_id: u64, create_token: u64) -> WebTag {
    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    return browser_instance_webtag(path, session_id, create_token);
    #[cfg(not(all(target_os = "linux", target_env = "ohos")))]
    {
        let _ = create_token;
        WebTag::new(BUILTIN_BROWSER_APPID, path, Some(session_id))
    }
}

#[cfg(any(test, all(target_os = "linux", target_env = "ohos")))]
fn browser_instance_webtag(path: &str, session_id: u64, create_token: u64) -> WebTag {
    // ArkWeb's native controller registry is keyed by tag. A recreated tab
    // must not reuse the retiring controller's key, even in the same session.
    WebTag::new(
        BUILTIN_BROWSER_APPID,
        &format!("{path}#browser-{create_token}"),
        Some(session_id),
    )
}

pub(crate) fn browser_create_webview(
    path: &str,
    session_id: u64,
    tab_id: &str,
    create_token: u64,
    data_mode: WebViewDataMode,
    callback_surface: Option<Arc<str>>,
    crashed_url: Option<String>,
) -> Result<(), lingxia_error::Error> {
    let webtag = browser_webtag(path, session_id, create_token);
    let browser_owner = ensure_browser_lxapp()?;
    let tab_path_owned = path.to_string();
    let tab_id_owned = tab_id.to_string();

    let runtime_for_nav = browser_owner.platform.clone();
    let owner_appid_for_nav = browser_owner.appid.clone();
    let owner_session_for_nav = browser_owner.session_id();
    let runtime_for_new_window = browser_owner.platform.clone();
    let owner_appid_for_new_window = browser_owner.appid.clone();
    let owner_session_for_new_window = browser_owner.session_id();
    let tab_id_for_new_window = tab_id_owned.clone();
    let tab_id_for_download = tab_id_owned.clone();
    let owner_for_download = browser_owner.clone();
    let owner_for_file_chooser = browser_owner.clone();
    let callback_surface_for_navigation = callback_surface.clone();
    // A sign-in takes and leaves no files, and its addresses stay out of the download list.
    let refuses_files = callback_surface.is_some();
    let policy_session_for_navigation = Arc::new(std::sync::Mutex::new(
        BrowserNavigationPolicySession::default(),
    ));
    let delegate = Arc::new(BrowserTabDelegate {
        tab_id: tab_id_owned.clone(),
        page_path: tab_path_owned,
        session_id,
        create_token,
        data_mode,
        callback_surface: callback_surface.clone(),
        navigation: std::sync::Mutex::new(if crashed_url.is_some() {
            BrowserTabNavigationState::at_error_document()
        } else {
            BrowserTabNavigationState::default()
        }),
    });
    let session = WebViewBuilder::browser_tab(webtag)
        .data_mode(data_mode)
        .delegate(delegate)
        .on_navigation(move |request| {
            let url = request.url.as_str();
            if let Some(surface) = &callback_surface_for_navigation {
                return if lxapp::url_surface_loads(surface, url, request.is_main_frame, false) {
                    NavigationPolicy::Allow
                } else {
                    NavigationPolicy::Cancel
                };
            }
            let policy_request = BrowserNavigationPolicyRequest {
                raw_url: url.to_string(),
                has_user_gesture: request.has_user_gesture,
                is_main_frame: request.is_main_frame,
            };
            let evaluation = match policy_session_for_navigation.lock() {
                Ok(mut session) => session.evaluate(policy_request),
                Err(_) => {
                    lxapp::warn!("[InternalBrowser] Navigation policy session poisoned");
                    return NavigationPolicy::Cancel;
                }
            };
            if evaluation.inherited_user_activation {
                lxapp::debug!(
                    "[InternalBrowser] Inherited transient user activation url={}",
                    lingxia_webview::url_without_address(url)
                );
            }
            let decision = evaluation.response;
            match decision.decision {
                BrowserNavigationPolicyDecision::InWebview => NavigationPolicy::Allow,
                BrowserNavigationPolicyDecision::OpenExternal => {
                    lingxia_platform::traits::links::open_url_detached(
                        runtime_for_nav.clone(),
                        OpenUrlRequest {
                            owner_appid: owner_appid_for_nav.clone(),
                            owner_session_id: owner_session_for_nav,
                            url: url.to_string(),
                            target: OpenUrlTarget::External,
                        },
                    );
                    NavigationPolicy::Cancel
                }
                BrowserNavigationPolicyDecision::Deny => {
                    lxapp::debug!(
                        "[InternalBrowser] Denied navigation url={} reason={}",
                        lingxia_webview::url_without_address(url),
                        decision.reason.as_deref().unwrap_or("unspecified")
                    );
                    NavigationPolicy::Cancel
                }
            }
        })
        .on_new_window(move |url| {
            if let Some(surface) = &callback_surface {
                // Never a second tab: what opens, opens outside the app.
                lxapp::url_surface_loads(surface, url, false, true);
                return NewWindowPolicy::Cancel;
            }
            let normalized = normalize_browser_target_url(url);
            // A docked aside browser tab: surface the target as ANOTHER aside
            // tab in the same panel — the same open-in-new-tab behavior as the
            // self browser. Deferred onto the executor so we never re-enter
            // the createWebView delegate, which aborts the process.
            if crate::tabs::is_standalone_tab(&tab_id_for_new_window) {
                let owner_appid = crate::tabs::tab_owner_appid(&tab_id_for_new_window);
                rong::RongExecutor::global().spawn(async move {
                    let Some(owner) = owner_appid.as_deref().and_then(lxapp::try_get) else {
                        return;
                    };
                    static NEW_WINDOW_SEQ: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(1);
                    let request = lxapp::PageSurfaceRequest::new(
                        format!(
                            "surface-aside-newwin-{}",
                            NEW_WINDOW_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                        ),
                        lxapp::PageSurfaceTarget::Url(normalized),
                    )
                    .position(lxapp::SurfacePosition::Right)
                    .role(lxapp::lingxia_surface::Role::Aside);
                    let _ = owner.open_surface(request);
                });
                return NewWindowPolicy::Cancel;
            }
            // An aside tab in the shared browser (compact) spawns another
            // aside tab; a self tab spawns a self tab.
            let target = if crate::tabs::is_aside_tab(&tab_id_for_new_window) {
                OpenUrlTarget::AsideBrowser
            } else {
                OpenUrlTarget::NewBrowserTab
            };
            lingxia_platform::traits::links::open_url_detached(
                runtime_for_new_window.clone(),
                OpenUrlRequest {
                    owner_appid: owner_appid_for_new_window.clone(),
                    owner_session_id: owner_session_for_new_window,
                    url: normalized,
                    target,
                },
            );
            NewWindowPolicy::Cancel
        })
        .on_download(move |request| {
            if refuses_files {
                return;
            }
            let tab_id = tab_id_for_download.clone();
            let owner = owner_for_download.clone();
            rong::RongExecutor::global().spawn(async move {
                browser_download_resource(owner, tab_id, request).await;
            });
        })
        .on_file_chooser(move |request| {
            let owner = owner_for_file_chooser.clone();
            async move {
                if refuses_files {
                    return FileChooserResponse::Cancel;
                }
                browser_choose_files(owner, request).await
            }
        })
        .create();

    rong::RongExecutor::global().spawn(async move {
        browser_on_webview_ready(session_id, tab_id_owned, create_token, session, crashed_url)
            .await;
    });
    Ok(())
}

async fn browser_on_webview_ready(
    session_id: u64,
    tab_id: String,
    create_token: u64,
    session: WebViewSession,
    crashed_url: Option<String>,
) {
    let webview = match session.wait_ready().await {
        Ok(webview) => webview,
        Err(e) => {
            lxapp::warn!(
                "[InternalBrowser] Failed to create webview for tab {}: {}",
                tab_id,
                e
            );
            browser_remove_tab_if_token_matches(&tab_id, session_id, create_token);
            return;
        }
    };
    let tab_state = browser_tab_create_state(&tab_id, session_id, create_token);
    match tab_state {
        TabCreateState::Missing => {
            // Tab was closed while creation was in-flight.
            browser_destroy_webview_if_matches(&webview);
        }
        TabCreateState::Stale => {
            // A newer create lifecycle already took ownership of this tab id.
            // Destroy the orphaned webview from this old create cycle.
            browser_destroy_webview_if_matches(&webview);
        }
        TabCreateState::Active {
            pending_url,
            user_agent_override,
        } => {
            if let Some(user_agent) = user_agent_override
                && let Err(e) =
                    webview.set_user_agent_override(UserAgentOverride::Custom(user_agent))
            {
                lxapp::warn!(
                    "[InternalBrowser] Failed to restore user agent for tab {}: {}",
                    tab_id,
                    e
                );
            }
            // Replay a target that arrived while this load was still running.
            // Same-URL opens are not a second load: commit already dropped them.
            // A tab opened without a target starts blank.
            let mut pending_url = match crashed_url {
                Some(url) => {
                    let (title, message) = crash_texts();
                    if let Err(e) = load_error_document(&webview, &title, &message, &url) {
                        lxapp::warn!(
                            "[InternalBrowser] Failed to show the crash in tab {}: {}",
                            tab_id,
                            e
                        );
                    }
                    pending_url
                }
                None => pending_url.or_else(|| Some("about:blank".to_string())),
            };
            while let Some(url) = pending_url {
                if webview.load_url(&url).is_err() {
                    lxapp::warn!(
                        "[InternalBrowser] Failed to load URL for tab {}: {}",
                        tab_id,
                        lingxia_webview::url_without_address(&url)
                    );
                    browser_clear_pending_if_token_matches(&tab_id, session_id, create_token);
                    break;
                }
                browser_commit_navigation_if_token_matches(
                    &tab_id,
                    session_id,
                    create_token,
                    Some(&url),
                );
                pending_url = browser_pending_url_replaced(&tab_id, session_id, create_token, &url);
            }
        }
    }
    // Includes a stale callback: its token no longer matches, so this does
    // not clear the replacement create that now owns the tab.
    browser_finish_webview_create(&tab_id, session_id, create_token);
}

pub(crate) fn browser_find_webview(
    path: &str,
    session_id: u64,
) -> Result<Arc<WebView>, lingxia_error::Error> {
    let create_token = browser_create_token_for_path(path, session_id)
        .ok_or_else(|| lingxia_error::Error::not_found(format!("browser tab not found: {path}")))?;
    let webtag = browser_webtag(path, session_id, create_token);
    find_managed_webview(&webtag).ok_or_else(|| {
        lingxia_error::Error::not_found(format!("browser webview not found: {}", webtag.as_str()))
    })
}

/// For an address that comes from outside the page, which counts as the person's.
pub(crate) fn browser_load_url(
    path: &str,
    session_id: u64,
    url: &str,
) -> Result<(), lingxia_error::Error> {
    let webview = browser_find_webview(path, session_id)?;
    webview.person_loads();
    webview.load_url(url).map_err(lingxia_error::Error::from)
}

pub(crate) fn browser_reload_document(
    tab_id: &str,
    path: &str,
    session_id: u64,
    create_token: u64,
) -> Result<(), lingxia_error::Error> {
    if !browser_tab_generation_matches(tab_id, session_id, create_token) {
        return Err(lingxia_error::Error::not_found(format!(
            "browser tab generation is stale: {tab_id}"
        )));
    }
    let webview = browser_find_webview(path, session_id)?;
    webview.person_loads();
    match crate::tabs::browser_tab_failed_url(tab_id) {
        // Not the error document: the page it stands for.
        Some(url) => webview.load_url(&url),
        None => webview.reload(),
    }
    .map_err(lingxia_error::Error::from)
}

pub(crate) fn browser_destroy_webview_if_matches(expected: &Arc<WebView>) -> bool {
    destroy_managed_webview_if_matches(&expected.webtag(), expected)
}

#[cfg(test)]
mod tests {
    use super::{BrowserTabDelegate, BrowserTabNavigationState, crash_texts};
    use crate::tabs;
    use lingxia_webview::{
        LoadError, LoadErrorKind, NativeWebViewId, NavigationEvent, NavigationId, WebViewDataMode,
        WebViewDelegate, WebViewStateChange,
    };
    use std::sync::{Arc, Mutex};

    #[test]
    fn promoted_docked_tab_records_history() {
        // Promoting makes the tab active.
        let _active = tabs::active_tab_test_lock_for_webview();
        let tab_id = "promoted-history-tab".to_string();
        tabs::lock_state().tabs.insert(
            tab_id.clone(),
            tabs::BrowserTabState {
                session_id: 7,
                created_order: 1,
                create_token: 1,
                create_in_flight: false,
                pending_url: None,
                initial_url: None,
                current_url: None,
                title: None,
                title_url: None,
                favicon_png: None,
                can_go_back: false,
                can_go_forward: false,
                discarded: false,
                data_mode: WebViewDataMode::ProfileDefault,
                callback_surface: None,
                standalone: true,
                aside: false,
                owner_appid: None,
                owner_session_id: None,
                error_document: false,
                start_focus: false,
                uncommitted_from: None,
            },
        );
        let delegate = BrowserTabDelegate {
            tab_id: tab_id.clone(),
            page_path: "/tabs/promoted".to_string(),
            session_id: 7,
            create_token: 1,
            data_mode: WebViewDataMode::ProfileDefault,
            callback_surface: None,
            navigation: Mutex::new(BrowserTabNavigationState::default()),
        };
        assert!(!delegate.records_browser_history());
        tabs::promote_standalone_tab(&tab_id).unwrap();
        assert!(delegate.records_browser_history());
        tabs::lock_state().tabs.remove(&tab_id);
        tabs::clear_active_browser_tab();
    }

    #[cfg(windows)]
    #[test]
    fn a_docked_tab_loses_the_previous_documents_title() {
        let _active = tabs::active_tab_test_lock_for_webview();
        let id = "docked-title";
        tabs::insert_blank_main_tab_for_test(id, 9);
        tabs::lock_state().tabs.get_mut(id).unwrap().standalone = true;
        let delegate = error_test_delegate(id);
        let title = |title: Option<&str>| {
            delegate.on_webview_state_change(WebViewStateChange::Title {
                title: title.map(str::to_owned),
            });
            tabs::browser_tab_info(id).unwrap().title
        };
        assert_eq!(title(Some("First")).as_deref(), Some("First"));
        assert_eq!(title(None), None);
        assert_eq!(title(Some("Second")).as_deref(), Some("Second"));
        assert_eq!(title(Some(" ")), None);
        tabs::lock_state().tabs.remove(id);
    }

    fn error_test_delegate(tab_id: &str) -> BrowserTabDelegate {
        BrowserTabDelegate {
            tab_id: tab_id.to_string(),
            page_path: format!("/tabs/{tab_id}"),
            session_id: 9,
            create_token: 1,
            data_mode: WebViewDataMode::ProfileDefault,
            callback_surface: None,
            navigation: Mutex::new(BrowserTabNavigationState::default()),
        }
    }

    fn started(delegate: &BrowserTabDelegate, raw: u64, url: &str) {
        delegate.on_navigation_event(NavigationEvent::Started {
            id: NavigationId::from_raw(raw),
            requested_url: url.to_string(),
        });
    }

    fn failed(delegate: &BrowserTabDelegate, raw: u64, url: &str) {
        delegate.on_navigation_event(NavigationEvent::Failed {
            id: NavigationId::from_raw(raw),
            error: LoadError {
                failing_url: Some(url.to_string()),
                kind: LoadErrorKind::Network,
                description: "offline".to_string(),
            },
        });
    }

    fn showing_error(delegate: &BrowserTabDelegate) -> bool {
        delegate.navigation.lock().unwrap().showing_error_page
    }

    #[test]
    fn the_error_document_is_the_load_after_a_failure_and_the_next_navigation_ends_it() {
        let delegate = error_test_delegate("error-document-state");
        started(&delegate, 1, "https://down.example");
        failed(&delegate, 1, "https://down.example");
        assert!(showing_error(&delegate));
        started(&delegate, 2, "about:blank");
        delegate.on_navigation_event(NavigationEvent::Succeeded {
            id: NavigationId::from_raw(2),
            final_url: "about:blank".to_string(),
        });
        assert!(showing_error(&delegate));
        started(&delegate, 3, "about:blank");
        assert!(
            !showing_error(&delegate),
            "a later blank load is the user's"
        );
    }

    #[test]
    fn a_blank_tab_whose_load_failed_with_no_url_is_not_at_its_start_while_the_error_shows() {
        let _active = tabs::active_tab_test_lock_for_webview();
        let tab_id = "error-without-url".to_string();
        tabs::insert_blank_main_tab_for_test(&tab_id, 9);
        let delegate = error_test_delegate(&tab_id);
        let at_start = || tabs::browser_tab_info(&tab_id).unwrap().at_start;
        assert!(at_start());
        started(&delegate, 1, "");
        delegate.on_navigation_event(NavigationEvent::Failed {
            id: NavigationId::from_raw(1),
            error: LoadError {
                failing_url: None,
                kind: LoadErrorKind::Network,
                description: "offline".to_string(),
            },
        });
        assert!(!at_start(), "the error document is not the start");
        started(&delegate, 2, "about:blank");
        assert!(!at_start(), "the error document's own load");
        started(&delegate, 3, "about:blank");
        assert!(at_start(), "a later blank load ends the error");
        tabs::lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn an_address_named_before_its_page_starts_replaces_the_one_that_failed() {
        let _active = tabs::active_tab_test_lock_for_webview();
        let tab_id = "left-error-page".to_string();
        tabs::insert_blank_main_tab_for_test(&tab_id, 9);
        let delegate = error_test_delegate(&tab_id);
        let named = |url: &str| {
            let url = url.to_string();
            delegate.on_webview_state_change(WebViewStateChange::Location { url });
        };
        let address = || tabs::browser_tab_info(&tab_id).unwrap().current_url;
        let fails = |raw| {
            started(&delegate, raw, "https://down.example");
            failed(&delegate, raw, "https://down.example");
            started(&delegate, raw + 1, "about:blank");
            named("about:blank");
            drawn(&delegate, raw + 1);
            assert_eq!(address().as_deref(), Some("https://down.example"));
        };
        fails(1);
        named("https://up.example");
        assert_eq!(address().as_deref(), Some("https://down.example"));
        started(&delegate, 3, "https://up.example");
        assert_eq!(address().as_deref(), Some("https://up.example"));

        fails(4);
        started(&delegate, 6, "https://up.example");
        assert_eq!(
            address().as_deref(),
            Some("https://down.example"),
            "the error document's own address is not the next page's"
        );
        named("https://up.example");
        assert_eq!(address().as_deref(), Some("https://up.example"));
        tabs::lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn a_failing_error_document_gives_up_instead_of_looping() {
        let delegate = error_test_delegate("error-document-fails");
        started(&delegate, 1, "https://down.example");
        failed(&delegate, 1, "https://down.example");
        started(&delegate, 2, "about:blank");
        failed(&delegate, 2, "about:blank");
        assert!(!showing_error(&delegate));
        started(&delegate, 3, "https://up.example");
        assert!(!showing_error(&delegate));
    }

    fn drawn(delegate: &BrowserTabDelegate, raw: u64) {
        delegate.on_navigation_event(NavigationEvent::Succeeded {
            id: NavigationId::from_raw(raw),
            final_url: "about:blank".to_string(),
        });
    }

    fn crashed(delegate: &BrowserTabDelegate) {
        delegate.on_web_content_process_terminated(NativeWebViewId::for_test(1));
    }

    #[test]
    fn a_crashed_page_gives_way_to_the_error_document_unless_that_one_crashed_unseen() {
        let _active = tabs::active_tab_test_lock_for_webview();
        let tab_id = "crashed-page".to_string();
        tabs::insert_blank_main_tab_for_test(&tab_id, 9);
        let delegate = error_test_delegate(&tab_id);
        let shows_error = || tabs::lock_state().tabs[&tab_id].error_document;
        crashed(&delegate);
        assert!(!shows_error(), "a blank tab has nothing to load again");

        tabs::lock_state()
            .tabs
            .get_mut(&tab_id)
            .unwrap()
            .current_url = Some("https://up.example".to_string());
        // No view stands behind the test: the state alone says what would show.
        crashed(&delegate);
        assert!(showing_error(&delegate) && shows_error(), "a page");
        let failed_url = || tabs::browser_tab_failed_url(&tab_id);
        assert_eq!(failed_url().as_deref(), Some("https://up.example"));
        let title = tabs::browser_tab_info(&tab_id).and_then(|tab| tab.title);
        assert_eq!(title, Some(crash_texts().0), "names the tab");

        delegate.navigation.lock().unwrap().showing_error_page = true;
        delegate.navigation.lock().unwrap().error_document_pending = true;
        crashed(&delegate);
        assert!(!showing_error(&delegate) && !shows_error(), "never drawn");
        assert_eq!(failed_url(), None);

        *delegate.navigation.lock().unwrap() = BrowserTabNavigationState::at_error_document();
        started(&delegate, 1, "about:blank");
        drawn(&delegate, 1);
        crashed(&delegate);
        assert!(shows_error(), "drawn before");
        tabs::lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn an_error_names_the_tab_but_never_the_address_in_the_history() {
        let _active = tabs::active_tab_test_lock_for_webview();
        let tab_id = "error-title".to_string();
        tabs::insert_blank_main_tab_for_test(&tab_id, 9);
        let delegate = error_test_delegate(&tab_id);
        let (shop, down) = ("https://shop.example/", "https://down.example/");
        let told = Arc::new(Mutex::new(Vec::new()));
        let sink = told.clone();
        tabs::set_title_changed_handler(Arc::new(move |url, title| {
            sink.lock().unwrap().push(format!("{url} {title}"));
        }));
        let visits = Arc::new(Mutex::new(Vec::new()));
        let sink = visits.clone();
        tabs::set_navigation_finished_handler(Arc::new(move |url, title| {
            sink.lock().unwrap().push(format!("{url} {title}"));
        }));
        let titled = |title: &str| {
            let title = Some(title.to_string());
            delegate.on_webview_state_change(WebViewStateChange::Title { title });
        };
        let title = || tabs::browser_tab_info(&tab_id).and_then(|tab| tab.title);

        started(&delegate, 1, shop);
        let url = shop.to_string();
        delegate.on_webview_state_change(WebViewStateChange::Location { url });
        titled("Shop");
        assert_eq!(*told.lock().unwrap(), [format!("{shop} Shop")]);

        crashed(&delegate);
        // The error document names itself, too.
        let crash_title = crash_texts().0;
        titled(&crash_title);
        assert_eq!(title(), Some(crash_title));
        // A visit after a good Retry waits for the page's own title.
        tabs::notify_navigation_finished(&tab_id, 9, 1, shop);
        assert_eq!(*visits.lock().unwrap(), [format!("{shop} ")]);

        started(&delegate, 2, "about:blank");
        started(&delegate, 3, down);
        failed(&delegate, 3, down);
        assert_ne!(title().as_deref(), Some("Shop"));
        assert_eq!(told.lock().unwrap().len(), 1, "neither renamed an address");

        started(&delegate, 4, "about:blank");
        started(&delegate, 5, shop);
        let url = shop.to_string();
        delegate.on_webview_state_change(WebViewStateChange::Location { url });
        titled("Shop");
        assert_eq!(told.lock().unwrap().len(), 2, "the page again");
        tabs::lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn recreated_tab_has_a_distinct_native_tag_with_the_same_route_and_session() {
        let first = super::browser_instance_webtag("/tabs/newtab", 2, 10);
        let next = super::browser_instance_webtag("/tabs/newtab", 2, 11);
        assert_ne!(first.as_str(), next.as_str());
        assert_eq!(first.extract_parts(), next.extract_parts());
        assert_eq!(next.extract_parts().1, "/tabs/newtab");
        assert_eq!(next.session_id(), Some(2));
    }
}
