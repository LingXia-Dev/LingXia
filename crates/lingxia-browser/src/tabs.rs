//! Browser tab state: tab id resolution and scopes, open/close/update/activate,
//! and the create-token machinery shared with WebView creation.

use crate::BUILTIN_BROWSER_APPID;
use crate::policy::normalize_browser_target_url;
use crate::types::{BrowserAutomationError, BrowserTabInfo};
use crate::webview::{
    browser_create_webview, browser_destroy_webview_if_matches, browser_find_webview,
    browser_load_url,
};
use lingxia_platform::traits::prelude::*;
use lingxia_webview::{WebView, WebViewDataMode};
use lxapp::LxApp;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

pub(crate) const INTERNAL_TAB_PATH_PREFIX: &str = "/tabs/";

// Internal browser tab model:
// 1) All tabs are hosted by the built-in browser lxapp (BUILTIN_BROWSER_APPID).
// 2) Callers may provide a stable tab key; the core resolves that key against an
//    explicit scope and maps it to a canonical runtime UUID tab id.
// 3) One canonical runtime tab id maps to one page path: /tabs/{tab_id}.
// 4) One canonical runtime tab id owns one managed WebView instance lifecycle.

#[derive(Clone)]
pub(crate) struct BrowserTabState {
    pub(crate) session_id: u64,
    /// Stable creation sequence of the tab entry. Listing APIs order by this
    /// value so `tabs()` reflects creation order regardless of id naming;
    /// unlike `create_token` it never changes when a WebView is recreated.
    pub(crate) created_order: u64,
    /// Monotonic token to identify the current create lifecycle of this tab.
    /// Used to ignore stale async callbacks when tab gets recreated quickly.
    pub(crate) create_token: u64,
    /// True while a WebView create for `create_token` has not yet applied its
    /// first navigation. An open in that window only updates `pending_url`;
    /// the ready callback is the one load; a second load would race it.
    /// Cleared when that callback finishes, including when create
    /// itself fails, so a dead tab can be recreated instead of keeping a
    /// `pending_url` that is never replayed.
    pub(crate) create_in_flight: bool,
    /// URL queued for loading while WebView creation is in-flight.
    pub(crate) pending_url: Option<String>,
    /// Normalized first URL. Aside reuse is keyed to this value and navigation
    /// never rewrites it.
    pub(crate) initial_url: Option<String>,
    pub(crate) current_url: Option<String>,
    pub(crate) title: Option<String>,
    /// URL `title` was reported for. Main tabs keep titles across navigation,
    /// so nav-finish must not attribute page A's title to page B.
    pub(crate) title_url: Option<String>,
    /// PNG-encoded favicon of the current page, as reported by the platform
    /// webview (`WebViewDelegate::on_favicon_changed`). `Arc`'d so shell
    /// layers can mirror it into layout snapshots without copying.
    pub(crate) favicon_png: Option<Arc<Vec<u8>>>,
    /// Session-history availability reported by the platform webview
    /// (`WebViewDelegate::on_history_changed`); drives smart back/forward
    /// affordances in shell chrome.
    pub(crate) can_go_back: bool,
    pub(crate) can_go_forward: bool,
    /// When true the tab's WebView has been destroyed to free memory
    /// (Chrome-style discard); the entry/metadata is kept and the WebView is
    /// recreated from `current_url` on reactivation.
    pub(crate) discarded: bool,
    /// Website-data lifetime preserved when a discarded WebView is recreated.
    pub(crate) data_mode: WebViewDataMode,
    /// The surface that waits for a callback URL and shows its web content in this tab. It
    /// answers for every navigation, and the tab never becomes a product tab.
    pub(crate) callback_surface: Option<Arc<str>>,
    /// When true this tab is hosted outside product browser chrome (e.g. a
    /// docked aside or URL surface). New-window requests (`target=_blank`,
    /// `window.open`) load in the same WebView instead of spawning a new
    /// main-area tab, while automation can still discover the tab.
    pub(crate) standalone: bool,
    /// When true this tab belongs to the API-managed aside browser group.
    pub(crate) aside: bool,
    /// The lxapp that opened this tab (None for globally-scoped tabs). Used
    /// to attribute follow-up surfaces (e.g. a new-window request from a
    /// docked aside tab) to the right owner.
    pub(crate) owner_appid: Option<String>,
    /// Session that owned the tab. Keeping this separately from the browser
    /// lxapp's `session_id` lets shells retire tabs after their owner restarts.
    pub(crate) owner_session_id: Option<u64>,
    /// The browser's load-error document is showing. It sits at `about:blank`, so a load
    /// whose failing URL was empty would otherwise read as the tab's start.
    pub(crate) error_document: bool,
    /// The user's new-tab action asked the start page to take focus; taken once.
    pub(crate) start_focus: bool,
    /// `current_url` before a requested load set it ahead of its commit, restored when that
    /// load ends without one (a cancel, or a response handed to a download).
    pub(crate) uncommitted_from: Option<Option<String>>,
}

fn tab_generation_matches(tab: &BrowserTabState, session_id: u64, create_token: u64) -> bool {
    tab.session_id == session_id && tab.create_token == create_token
}

pub(crate) fn browser_tab_generation_matches(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state()
        .tabs
        .get(&normalized)
        .is_some_and(|tab| tab_generation_matches(tab, session_id, create_token))
}

fn browser_find_webview_for_generation(
    tab_id: &str,
    tab_path: &str,
    session_id: u64,
    create_token: u64,
) -> Option<Arc<WebView>> {
    let current_generation = lock_state()
        .tabs
        .get(tab_id)
        .is_some_and(|tab| tab_generation_matches(tab, session_id, create_token));
    current_generation
        .then(|| browser_find_webview(tab_path, session_id).ok())
        .flatten()
}

pub(crate) struct BrowserState {
    // tab_id -> tab lifecycle state (single WebView lifecycle per tab_id)
    pub(crate) tabs: HashMap<String, BrowserTabState>,
    recently_closed: Vec<ClosedBrowserTab>,
    /// Complete browser-session user-agent override. WebView creation reads it
    /// before the first load, including for tabs created or restored later.
    pub(crate) user_agent_override: Option<String>,
}

static BROWSER_STATE: OnceLock<Mutex<BrowserState>> = OnceLock::new();
static BROWSER_TAB_COUNTER: AtomicU64 = AtomicU64::new(1);
static BROWSER_CREATE_TOKEN: AtomicU64 = AtomicU64::new(1);
static BROWSER_CREATED_ORDER: AtomicU64 = AtomicU64::new(1);
static BROWSER_LOAD_MUTEX: OnceLock<Mutex<()>> = OnceLock::new();
static BROWSER_ACTIVE_TAB_ID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static BROWSER_AUTOMATION_TAB_ID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static BROWSER_TABS_CHANGED_HANDLER: OnceLock<Mutex<Option<TabsChangedHandler>>> = OnceLock::new();
static BROWSER_TAB_PRESENT_HANDLER: OnceLock<Mutex<Option<TabPresentHandler>>> = OnceLock::new();
/// Called with the id of every tab the core removed, whoever closed it.
type TabClosedHandler = Arc<dyn Fn(&str) + Send + Sync>;
static BROWSER_TAB_CLOSED_HANDLER: OnceLock<Mutex<Option<TabClosedHandler>>> = OnceLock::new();
static BROWSER_NAVIGATION_FINISHED_HANDLER: OnceLock<Mutex<Option<NavigationFinishedHandler>>> =
    OnceLock::new();
static BROWSER_TITLE_CHANGED_HANDLER: OnceLock<Mutex<Option<TitleChangedHandler>>> =
    OnceLock::new();

/// Process-wide observer invoked when the browser tab set/metadata changes.
type TabsChangedHandler = Arc<dyn Fn() + Send + Sync>;
/// Process-wide observer invoked when a caller wants a tab brought onscreen.
type TabPresentHandler = Arc<dyn Fn(&str) + Send + Sync>;
type NavigationFinishedHandler = Arc<dyn Fn(&str, &str) + Send + Sync>;
type TitleChangedHandler = Arc<dyn Fn(&str, &str) + Send + Sync>;

pub(crate) fn set_tabs_changed_handler(handler: TabsChangedHandler) {
    let slot = BROWSER_TABS_CHANGED_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

pub(crate) fn set_tab_present_handler(handler: TabPresentHandler) {
    let slot = BROWSER_TAB_PRESENT_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

pub(crate) fn set_tab_closed_handler(handler: TabClosedHandler) {
    let slot = BROWSER_TAB_CLOSED_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

/// Invokes the registered tab-closed handler (if any). Never called while a
/// browser state lock is held: a handler closes the surface that hosted the
/// tab, which may try to close the tab again.
fn notify_tab_closed(tab_id: &str) {
    let handler = BROWSER_TAB_CLOSED_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        handler(tab_id);
    }
}

pub(crate) fn set_navigation_finished_handler(handler: NavigationFinishedHandler) {
    let slot = BROWSER_NAVIGATION_FINISHED_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

pub(crate) fn set_title_changed_handler(handler: TitleChangedHandler) {
    let slot = BROWSER_TITLE_CHANGED_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

fn records_browser_history(tab: &BrowserTabState) -> bool {
    tab.data_mode != WebViewDataMode::Ephemeral && tab.callback_surface.is_none() && !tab.standalone
}

/// A sign-in's tab: a surface waits for its callback URL.
pub(crate) fn tab_waits_for_callback(tab_id: &str) -> bool {
    let state = lock_state();
    let tab = state.tabs.get(tab_id);
    tab.is_some_and(|tab| tab.callback_surface.is_some())
}

fn validate_reused_tab_policy(
    tab: &BrowserTabState,
    data_mode: WebViewDataMode,
    standalone: bool,
    callback_surface: Option<&str>,
) -> Result<(), lingxia_error::Error> {
    if tab.data_mode != data_mode || tab.standalone != standalone {
        return Err(lingxia_error::Error::invalid_arg(
            "an existing browser tab cannot change data mode or standalone status".to_string(),
        ));
    }
    if tab.callback_surface.as_deref() != callback_surface {
        return Err(lingxia_error::Error::invalid_arg(
            "a tab that waits for a callback URL belongs to one surface".to_string(),
        ));
    }
    Ok(())
}

pub(crate) fn notify_navigation_finished(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
    url: &str,
) {
    let handler = BROWSER_NAVIGATION_FINISHED_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        // Pass the stored title only when it belongs to the finishing URL;
        // otherwise it is a stale title from the previous page.
        let title = {
            let state = lock_state();
            normalize_runtime_tab_id(tab_id)
                .and_then(|normalized| state.tabs.get(&normalized))
                .filter(|tab| tab.session_id == session_id && tab.create_token == create_token)
                .filter(|tab| records_browser_history(tab))
                .map(|tab| {
                    (tab.title_url.as_deref() == Some(url))
                        .then(|| tab.title.clone())
                        .flatten()
                        .unwrap_or_default()
                })
        };
        if let Some(title) = title {
            handler(url, &title);
        }
    }
}

fn notify_title_changed(url: &str, title: &str) {
    let handler = BROWSER_TITLE_CHANGED_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        handler(url, title);
    }
}

/// Invokes the registered tabs-changed handler (if any). Must never be
/// called while a browser state lock is held: handlers typically read the
/// tab list back synchronously.
pub(crate) fn notify_tabs_changed() {
    let handler = BROWSER_TABS_CHANGED_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        handler();
    }
    let _ = tabs_changes_channel().send(());
}

fn notify_tab_present_requested(tab_id: &str) {
    let handler = BROWSER_TAB_PRESENT_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        handler(tab_id);
    }
}

pub(crate) fn lock_state() -> MutexGuard<'static, BrowserState> {
    BROWSER_STATE
        .get_or_init(|| {
            Mutex::new(BrowserState {
                tabs: HashMap::new(),
                recently_closed: Vec::new(),
                user_agent_override: None,
            })
        })
        .lock()
        .unwrap_or_else(|e| {
            lxapp::warn!("[InternalBrowser] recovered poisoned browser state mutex");
            e.into_inner()
        })
}

fn lock_active_tab() -> MutexGuard<'static, Option<String>> {
    BROWSER_ACTIVE_TAB_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn lock_automation_tab() -> MutexGuard<'static, Option<String>> {
    BROWSER_AUTOMATION_TAB_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Main tabs a declared browser main holds: internal to it, so no main of their own.
static DECLARED_TABS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn declared_tabs() -> MutexGuard<'static, HashSet<String>> {
    DECLARED_TABS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Whether `tab_id` is a window main of its own: a main-area tab that no declared browser
/// main holds and no flow (URL callback, ephemeral data, side panel) owns.
fn is_window_main(tab_id: &str) -> bool {
    let own = lock_state().tabs.get(tab_id).is_some_and(|tab| {
        !tab.standalone
            && !tab.aside
            && tab.callback_surface.is_none()
            && tab.data_mode != WebViewDataMode::Ephemeral
    });
    own && !declared_tabs().contains(tab_id)
}

/// Lists `tab_id` among the window's mains. Never called with a browser lock held: the graph
/// commit presents the layout synchronously.
fn add_window_main(tab_id: &str) {
    if !is_window_main(tab_id) {
        return;
    }
    let url = lock_state()
        .tabs
        .get(tab_id)
        .and_then(|tab| tab.initial_url.clone().or_else(|| tab.current_url.clone()))
        .unwrap_or_default();
    if let Some(browser) = lxapp::try_get(BUILTIN_BROWSER_APPID)
        && let Err(error) = browser.add_browser_main(tab_id, &url)
    {
        lxapp::warn!("[InternalBrowser] browser tab {tab_id} has no window main: {error}");
    }
}

fn remove_window_main(tab_id: &str) {
    if let Some(browser) = lxapp::try_get(BUILTIN_BROWSER_APPID) {
        browser.remove_browser_main(tab_id);
    }
}

/// Showing a main tab selects its main; the shell never takes the main area on its own.
fn select_window_main(tab_id: &str) {
    if is_window_main(tab_id)
        && let Some(browser) = lxapp::try_get(BUILTIN_BROWSER_APPID)
    {
        browser.set_active_main_surface(&lxapp::browser_main_surface_id(tab_id));
    }
}

/// Opens (or, under a known `tab_key`, reuses) a main-area tab a declared browser main holds.
/// The tab is marked before it opens, so it never gets a main of its own.
pub(crate) fn open_declared_main_tab(
    owner_appid: &str,
    owner_session_id: u64,
    url: &str,
    tab_key: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    let scope = BrowserTabScope::OwnerSession {
        owner_appid,
        owner_session_id,
    };
    let tab_key = tab_key.map_or_else(generate_tab_id, str::to_string);
    let tab_id = resolve_browser_tab_id(Some(&tab_key), scope)?;
    let existed = lock_state().tabs.contains_key(&tab_id);
    declared_tabs().insert(tab_id.clone());
    let opened = open_internal_browser_tab_for_owner(
        owner_appid,
        owner_session_id,
        url,
        Some(&tab_key),
        false,
        false,
        WebViewDataMode::ProfileDefault,
        None,
    );
    match &opened {
        Ok(tab_id) => remove_window_main(tab_id),
        Err(_) if !existed => {
            declared_tabs().remove(&tab_id);
        }
        Err(_) => {}
    }
    opened
}

/// Sets the active tab; returns whether the active tab actually changed.
fn set_active_browser_tab(tab_id: &str) -> bool {
    if is_standalone_tab(tab_id) {
        return false;
    }
    // The graph may have selected another main since; selecting is idempotent there.
    select_window_main(tab_id);
    let previous = {
        let mut active = lock_active_tab();
        if active.as_deref() == Some(tab_id) {
            return false;
        }
        active.replace(tab_id.to_string())
    };
    // A switch away drops the focus the user's new tab asked for, and any claim outstanding.
    lock_start_focus_grant().take();
    if let Some(previous) = previous
        && let Some(tab) = lock_state().tabs.get_mut(&previous)
    {
        tab.start_focus = false;
    }
    true
}

#[derive(Clone, Copy)]
pub(crate) enum BrowserTabScope<'a> {
    Global,
    OwnerSession {
        owner_appid: &'a str,
        owner_session_id: u64,
    },
}

fn generate_tab_id() -> String {
    loop {
        let candidate = format!(
            "tab-{}",
            BROWSER_TAB_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        if !lock_state().tabs.contains_key(&candidate) {
            return candidate;
        }
    }
}

fn validate_requested_tab_key(input: &str) -> Result<String, lingxia_error::Error> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(lingxia_error::Error::invalid_arg(
            "tab_id is required".to_string(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(lingxia_error::Error::invalid_arg(
            "tab_id must contain only ASCII letters, digits, '-' or '_'".to_string(),
        ));
    }
    Ok(trimmed.to_ascii_lowercase())
}

pub(crate) fn normalize_runtime_tab_id(input: &str) -> Option<String> {
    validate_requested_tab_key(input).ok()
}

fn resolve_tab_scope_seed(scope: BrowserTabScope<'_>, stable_tab_key: &str) -> String {
    match scope {
        BrowserTabScope::Global => format!("global:{stable_tab_key}"),
        BrowserTabScope::OwnerSession {
            owner_appid,
            owner_session_id,
        } => format!("owner:{owner_appid}:{owner_session_id}:{stable_tab_key}"),
    }
}

fn deterministic_tab_suffix(seed: &str) -> String {
    const FNV_OFFSET_A: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    fn fnv1a64(bytes: &[u8], offset: u64, prime: u64) -> u64 {
        let mut hash = offset;
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(prime);
        }
        hash
    }

    format!(
        "{:08x}",
        fnv1a64(seed.as_bytes(), FNV_OFFSET_A, FNV_PRIME) as u32
    )
}

fn resolve_browser_tab_id(
    requested_tab_key: Option<&str>,
    scope: BrowserTabScope<'_>,
) -> Result<String, lingxia_error::Error> {
    match requested_tab_key {
        Some(tab_key) => {
            let stable_tab_key = validate_requested_tab_key(tab_key)?;
            match scope {
                BrowserTabScope::Global => Ok(stable_tab_key),
                BrowserTabScope::OwnerSession { .. } => {
                    let seed = resolve_tab_scope_seed(scope, &stable_tab_key);
                    Ok(format!(
                        "{}-{}",
                        stable_tab_key,
                        deterministic_tab_suffix(&seed)
                    ))
                }
            }
        }
        None => Ok(generate_tab_id()),
    }
}

fn next_browser_create_token() -> u64 {
    BROWSER_CREATE_TOKEN.fetch_add(1, Ordering::Relaxed)
}

fn next_browser_created_order() -> u64 {
    BROWSER_CREATED_ORDER.fetch_add(1, Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// Owner resolution (used by FFI bridge layer)
// ---------------------------------------------------------------------------

fn resolve_owner_lxapp(
    owner_appid: &str,
    owner_session_id: u64,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    let owner_appid = owner_appid.trim();
    if owner_appid.is_empty() || owner_session_id == 0 {
        return Err(lingxia_error::Error::invalid_arg(
            "owner_appid and owner_session_id are required".to_string(),
        ));
    }

    let owner = lxapp::try_get(owner_appid).ok_or_else(|| {
        lingxia_error::Error::not_found(format!(
            "owner lxapp not found for browser tab operation: {}",
            owner_appid
        ))
    })?;

    if owner.session_id() != owner_session_id {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "owner session mismatch for {}: expected {}, got {}",
            owner_appid,
            owner.session_id(),
            owner_session_id
        )));
    }

    Ok(owner)
}

pub(crate) fn register_builtin_browser_host() {
    // Synthetic host: owns the tab session. browser-shell upgrades it to the
    // host-bundled system-pages lxapp (see lingxia-browser-shell).
    lxapp::register_synthetic_lxapp(BUILTIN_BROWSER_APPID);
}

/// Ensure browser lxapp instance exists in manager.
pub(crate) fn ensure_browser_lxapp() -> Result<Arc<LxApp>, lingxia_error::Error> {
    let _load_guard = BROWSER_LOAD_MUTEX
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    if let Some(browser) = lxapp::try_get(BUILTIN_BROWSER_APPID) {
        return Ok(browser);
    }
    // With browser-shell the tab owner is also the system-pages lxapp. Creating
    // it as anything but a ControlSurface would make the first system-page open
    // replace the session every tab belongs to.
    if lxapp::is_host_bundled_lxapp(BUILTIN_BROWSER_APPID) {
        let authority = crate::native_control_authority().ok_or_else(|| {
            lingxia_error::Error::not_supported(
                "browser native control authority is not installed".to_string(),
            )
        })?;
        return lxapp::ensure_control_surface_lxapp(
            authority,
            BUILTIN_BROWSER_APPID,
            lxapp::Channel::Release,
        );
    }
    lxapp::ensure_builtin_lxapp(BUILTIN_BROWSER_APPID)
}

pub(crate) fn browser_create_token_for_path(path: &str, session_id: u64) -> Option<u64> {
    let tab_id = path.strip_prefix(INTERNAL_TAB_PATH_PREFIX)?;
    let state = lock_state();
    let tab = state.tabs.get(tab_id)?;
    (tab.session_id == session_id).then_some(tab.create_token)
}

pub(crate) fn browser_tab_path_for_runtime_id(tab_id: &str) -> String {
    format!("{INTERNAL_TAB_PATH_PREFIX}{tab_id}")
}

pub(crate) fn browser_tab_path_for_id(tab_id: &str) -> String {
    normalize_runtime_tab_id(tab_id)
        .map(|tab_id| browser_tab_path_for_runtime_id(&tab_id))
        .unwrap_or_else(|| INTERNAL_TAB_PATH_PREFIX.to_string())
}

pub(crate) fn normalize_optional_string(value: Option<&str>) -> Option<String> {
    let text = value.unwrap_or_default().trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn build_tab_info(tab_id: &str, state: &BrowserTabState) -> BrowserTabInfo {
    BrowserTabInfo {
        tab_id: tab_id.to_string(),
        path: browser_tab_path_for_runtime_id(tab_id),
        session_id: state.session_id,
        current_url: state.current_url.clone(),
        title: state.title.clone(),
        can_go_back: state.can_go_back,
        can_go_forward: state.can_go_forward,
        at_start: tab_at_start(state),
    }
}

/// Whether the tab shows the browser's start page: a main tab opened without a page that is
/// still, or again, on its first blank entry.
fn tab_at_start(tab: &BrowserTabState) -> bool {
    let blank = |url: &Option<String>| url.as_deref().is_none_or(is_blank_url);
    !tab.standalone
        && !tab.aside
        && tab.callback_surface.is_none()
        && !tab.error_document
        && blank(&tab.initial_url)
        && blank(&tab.pending_url)
        && blank(&tab.current_url)
}

pub(crate) fn is_blank_url(url: &str) -> bool {
    url.trim().eq_ignore_ascii_case("about:blank")
}

/// Whether the start page over `tab_id` should take focus now, which only the user's
/// new-tab action asks for; the request is consumed.
pub fn browser_take_start_focus(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    let active = lock_active_tab().clone();
    let granted = {
        let mut state = lock_state();
        let Some(tab) = state.tabs.get_mut(&normalized) else {
            return false;
        };
        let requested = std::mem::take(&mut tab.start_focus);
        requested && active.as_deref() == Some(normalized.as_str()) && tab_at_start(tab)
    };
    if granted {
        let token = format!("focus-{}", START_FOCUS_SEQ.fetch_add(1, Ordering::Relaxed));
        *lock_start_focus_grant() = Some((normalized, token));
        notify_tabs_changed();
    }
    granted
}

/// The one outstanding start-page focus claim: the tab and its token.
static START_FOCUS_GRANT: Mutex<Option<(String, String)>> = Mutex::new(None);
static START_FOCUS_SEQ: AtomicU64 = AtomicU64::new(1);

fn lock_start_focus_grant() -> MutexGuard<'static, Option<(String, String)>> {
    START_FOCUS_GRANT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The token the start page over `tab_id` claims focus with, while one is outstanding.
pub fn browser_start_focus_token(tab_id: &str) -> Option<String> {
    let normalized = normalize_runtime_tab_id(tab_id)?;
    lock_start_focus_grant()
        .as_ref()
        .filter(|(tab, _)| *tab == normalized)
        .map(|(_, token)| token.clone())
}

/// Whether the start page over `tab_id` may take focus with `token`. A claim is refused once
/// the active tab changed, the address bar took focus, or a newer token replaced it.
pub fn browser_claim_start_focus(tab_id: &str, token: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    let claimed = {
        let mut grant = lock_start_focus_grant();
        let matches = grant
            .as_ref()
            .is_some_and(|(tab, issued)| *tab == normalized && issued == token);
        matches && grant.take().is_some()
    };
    claimed
        && lock_active_tab().as_deref() == Some(normalized.as_str())
        && lock_state().tabs.get(&normalized).is_some_and(tab_at_start)
}

/// The address bar took focus (Cmd/Ctrl+L or a click): an outstanding start-page claim loses.
pub fn browser_address_bar_focused() {
    lock_start_focus_grant().take();
}

fn tabs_changes_channel() -> &'static tokio::sync::broadcast::Sender<()> {
    static CHANNEL: OnceLock<tokio::sync::broadcast::Sender<()>> = OnceLock::new();
    CHANNEL.get_or_init(|| tokio::sync::broadcast::channel(16).0)
}

/// Every tabs-changed, for in-process observers; the platform's handler is separate.
pub fn browser_tabs_changes() -> tokio::sync::broadcast::Receiver<()> {
    tabs_changes_channel().subscribe()
}

/// Marks a freshly opened tab as opened by the user's new-tab action. The open already
/// announced the tab, so a shell that applied it before this flag hears again.
pub(crate) fn request_start_focus(tab_id: &str) {
    let marked = match lock_state().tabs.get_mut(tab_id) {
        Some(tab) => {
            tab.start_focus = true;
            true
        }
        None => false,
    };
    if marked {
        notify_tabs_changed();
    }
}

pub(crate) fn browser_tab_is_ephemeral(tab_id: &str) -> bool {
    normalize_runtime_tab_id(tab_id).is_some_and(|normalized| {
        lock_state()
            .tabs
            .get(&normalized)
            .is_some_and(|tab| tab.data_mode == WebViewDataMode::Ephemeral)
    })
}

/// Records whether the browser's load-error document shows in this generation of the tab.
pub(crate) fn browser_set_error_document_if_token_matches(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
    showing: bool,
) {
    let changed = {
        let mut state = lock_state();
        match state.tabs.get_mut(tab_id) {
            Some(tab)
                if tab_generation_matches(tab, session_id, create_token)
                    && tab.error_document != showing =>
            {
                tab.error_document = showing;
                true
            }
            _ => false,
        }
    };
    if changed {
        notify_tabs_changed();
    }
}

pub fn browser_tab_info(tab_id: &str) -> Option<BrowserTabInfo> {
    let normalized = normalize_runtime_tab_id(tab_id)?;
    let state = lock_state();
    state
        .tabs
        .get(&normalized)
        .map(|tab| build_tab_info(&normalized, tab))
}

/// The address the error document stands for, while it shows.
pub fn browser_tab_failed_url(tab_id: &str) -> Option<String> {
    let normalized = normalize_runtime_tab_id(tab_id)?;
    let state = lock_state();
    let tab = state.tabs.get(&normalized)?;
    tab.current_url
        .clone()
        .filter(|url| tab.error_document && !is_blank_url(url))
}

/// The browser tabs that can be behind a side-panel page opened at `url`,
/// newest first: standalone or aside tabs (whichever the platform's side
/// panel creates) whose initial URL is `url`. URL-callback tabs belong to
/// their opener and never match.
pub fn side_panel_tabs_for_url(url: &str) -> Vec<String> {
    let initial_url =
        lxapp::lingxia_surface::normalize_initial_url(&normalize_browser_target_url(url));
    let state = lock_state();
    let mut matches = state
        .tabs
        .iter()
        .filter(|(_, tab)| {
            (tab.standalone || tab.aside)
                && tab.callback_surface.is_none()
                && tab.initial_url.as_deref() == Some(initial_url.as_str())
        })
        .map(|(tab_id, tab)| (tab.created_order, tab_id.clone()))
        .collect::<Vec<_>>();
    matches.sort_by_key(|(created_order, _)| std::cmp::Reverse(*created_order));
    matches.into_iter().map(|(_, tab_id)| tab_id).collect()
}

/// Tabs in creation order — the listing contract for automation and shells;
/// id ordering is an accident of stable-key naming and must not leak out.
pub fn browser_tabs() -> Vec<BrowserTabInfo> {
    let state = lock_state();
    let mut tabs: Vec<(u64, BrowserTabInfo)> = state
        .tabs
        .iter()
        .map(|(tab_id, tab)| (tab.created_order, build_tab_info(tab_id, tab)))
        .collect();
    tabs.sort_by_key(|(created_order, _)| *created_order);
    tabs.into_iter().map(|(_, tab)| tab).collect()
}

pub fn browser_current_tab() -> Option<BrowserTabInfo> {
    let active_tab_id = lock_active_tab().clone();
    let state = lock_state();
    if let Some(tab_id) = active_tab_id
        && let Some(tab) = state.tabs.get(&tab_id)
        && !tab.standalone
    {
        return Some(build_tab_info(&tab_id, tab));
    }
    // Fall back to the earliest-created product tab (the stable "first" tab).
    state
        .tabs
        .iter()
        .filter(|(_, tab)| !tab.standalone)
        .min_by_key(|(_, tab)| tab.created_order)
        .map(|(tab_id, tab)| build_tab_info(tab_id, tab))
}

pub fn browser_automation_current_tab() -> Option<BrowserTabInfo> {
    if let Some(tab_id) = lock_automation_tab().clone()
        && let Some(info) = browser_tab_info(&tab_id)
    {
        return Some(info);
    }
    browser_current_tab().or_else(|| browser_tabs().into_iter().next())
}

pub fn browser_activate_tab(tab_id: &str) -> Result<BrowserTabInfo, BrowserAutomationError> {
    let normalized_tab_id = normalize_runtime_tab_id(tab_id)
        .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))?;
    let (info, standalone) = {
        let state = lock_state();
        let tab = state
            .tabs
            .get(&normalized_tab_id)
            .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))?;
        (build_tab_info(&normalized_tab_id, tab), tab.standalone)
    };
    // Only standalone tabs need a selection outside product chrome. Pinning a
    // product tab here would hide later tabs opened by native shell actions.
    *lock_automation_tab() = standalone.then(|| normalized_tab_id.clone());
    // Automation may select a standalone tab, but that must not change product
    // browser chrome, LRU, or lifecycle ownership.
    if !standalone && set_active_browser_tab(&normalized_tab_id) {
        notify_tabs_changed();
    }
    Ok(info)
}

pub fn browser_present_tab(tab_id: &str) -> Result<BrowserTabInfo, BrowserAutomationError> {
    let info = browser_activate_tab(tab_id)?;
    if !is_standalone_tab(&info.tab_id) {
        notify_tab_present_requested(&info.tab_id);
    }
    Ok(info)
}

fn browser_update_tab_info_inner(
    tab_id: &str,
    expected_generation: Option<(u64, u64)>,
    current_url: Option<&str>,
    title: Option<&str>,
) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    let (changed, changed_title, new_title) = {
        let mut state = lock_state();
        let Some(tab) = state.tabs.get_mut(&normalized) else {
            return false;
        };
        if expected_generation.is_some_and(|(session_id, create_token)| {
            tab.session_id != session_id || tab.create_token != create_token
        }) {
            return false;
        }
        let mut changed = false;
        let mut changed_title = None;
        let mut new_title = None;
        if current_url.is_some() {
            let value = normalize_optional_string(current_url);
            // The WebView's own report: the requested load has committed.
            tab.uncommitted_from = None;
            if tab.current_url != value {
                if value.as_deref().is_some_and(|url| !is_blank_url(url)) {
                    tab.start_focus = false;
                }
                tab.current_url = value;
                changed = true;
            }
        }
        if let Some(value) = normalize_optional_string(title) {
            // Even an unchanged title re-binds title_url: the report is for the
            // page currently loaded in the tab. An error document's names the tab alone: the
            // address keeps its own title in the history.
            let of_page = !tab.error_document;
            tab.title_url = tab.current_url.clone().filter(|_| of_page);
            if tab.title.as_deref() != Some(value.as_str()) {
                tab.title = Some(value.clone());
                new_title = Some(value.clone());
                if of_page
                    && records_browser_history(tab)
                    && let Some(url) = tab.current_url.clone()
                {
                    changed_title = Some((url, value));
                }
                changed = true;
            }
        } else if cfg!(windows)
            && expected_generation.is_some()
            && title.is_some()
            && (tab.standalone || tab.aside)
            && tab.title.take().is_some()
        {
            // A docked tab shows the host while the current document has no title.
            tab.title_url = None;
            changed = true;
        }
        (changed, changed_title, new_title)
    };
    if let Some(title) = &new_title
        && is_window_main(&normalized)
        && let Some(browser) = lxapp::try_get(BUILTIN_BROWSER_APPID)
    {
        browser.update_shell_surface_automatic_title(
            &lxapp::browser_main_surface_id(&normalized),
            Some(title),
        );
    }
    if changed {
        notify_tabs_changed();
    }
    if let Some((url, title)) = changed_title {
        notify_title_changed(&url, &title);
    }
    true
}

pub(crate) fn browser_update_tab_info(
    tab_id: &str,
    current_url: Option<&str>,
    title: Option<&str>,
) -> bool {
    browser_update_tab_info_inner(tab_id, None, current_url, title)
}

pub(crate) fn browser_update_tab_info_if_token_matches(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
    current_url: Option<&str>,
    title: Option<&str>,
) -> bool {
    browser_update_tab_info_inner(tab_id, Some((session_id, create_token)), current_url, title)
}

/// Stores the webview-reported session-history availability for `tab_id`
/// and fires the tabs-changed observer when it changed. Returns `false`
/// when the tab does not exist.
pub(crate) fn browser_update_tab_nav_state(
    tab_id: &str,
    can_go_back: bool,
    can_go_forward: bool,
) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    let changed = {
        let mut state = lock_state();
        let Some(tab) = state.tabs.get_mut(&normalized) else {
            return false;
        };
        let changed = tab.can_go_back != can_go_back || tab.can_go_forward != can_go_forward;
        tab.can_go_back = can_go_back;
        tab.can_go_forward = can_go_forward;
        changed
    };
    if changed {
        notify_tabs_changed();
    }
    true
}

/// Stores the PNG favicon reported by the platform webview for `tab_id`
/// (empty bytes clear it) and fires the tabs-changed observer when it
/// actually changed. Returns `false` when the tab does not exist.
pub(crate) fn browser_update_tab_favicon(tab_id: &str, png_bytes: Vec<u8>) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    let value = if png_bytes.is_empty() {
        None
    } else {
        Some(Arc::new(png_bytes))
    };
    let cache_bytes = value.clone();
    let (changed, url) = {
        let mut state = lock_state();
        let Some(tab) = state.tabs.get_mut(&normalized) else {
            return false;
        };
        let same = match (&tab.favicon_png, &value) {
            (None, None) => true,
            (Some(old), Some(new)) => old.as_ref() == new.as_ref(),
            _ => false,
        };
        if !same {
            tab.favicon_png = value;
        }
        (
            !same,
            (tab.data_mode != WebViewDataMode::Ephemeral)
                .then(|| tab.current_url.clone())
                .flatten(),
        )
    };
    if changed {
        if let (Some(url), Some(bytes), Some(runtime)) = (url, cache_bytes, lxapp::get_platform()) {
            lingxia_service::favicon::store_for_url(&runtime.app_cache_dir(), &url, &bytes);
        }
        notify_tabs_changed();
    }
    true
}

/// PNG favicon currently stored for `tab_id`, if any.
pub(crate) fn browser_tab_favicon(tab_id: &str) -> Option<Arc<Vec<u8>>> {
    let normalized = normalize_runtime_tab_id(tab_id)?;
    lock_state()
        .tabs
        .get(&normalized)
        .and_then(|tab| tab.favicon_png.clone())
}

// ---------------------------------------------------------------------------
// Create-token machinery (shared with the WebView creation flow)
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub(crate) enum TabCreateState {
    Active {
        pending_url: Option<String>,
        user_agent_override: Option<String>,
    },
    Missing,
    Stale,
}

pub(crate) fn browser_tab_create_state(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
) -> TabCreateState {
    let mut state = lock_state();
    let user_agent_override = state.user_agent_override.clone();
    match state.tabs.get_mut(tab_id) {
        Some(tab) if tab.session_id == session_id && tab.create_token == create_token => {
            // Leave `create_in_flight` set until the ready callback finishes
            // the first navigation. Clearing it here lets an open find the
            // live WebView and start a second load.
            TabCreateState::Active {
                pending_url: tab.pending_url.clone(),
                user_agent_override,
            }
        }
        Some(_) => TabCreateState::Stale,
        None => TabCreateState::Missing,
    }
}

pub(crate) fn browser_remove_tab_if_token_matches(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
) {
    let removed = {
        let mut state = lock_state();
        let should_remove = state
            .tabs
            .get(tab_id)
            .map(|tab| tab.session_id == session_id && tab.create_token == create_token)
            .unwrap_or(false);
        if should_remove {
            state.tabs.remove(tab_id);
        }
        should_remove
    };
    if removed {
        notify_tabs_changed();
    }
}

pub(crate) fn browser_clear_pending_if_token_matches(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
) {
    let mut state = lock_state();
    if let Some(tab) = state.tabs.get_mut(tab_id)
        && tab.session_id == session_id
        && tab.create_token == create_token
    {
        tab.pending_url = None;
    }
}

pub(crate) fn browser_commit_navigation_if_token_matches(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
    current_url: Option<&str>,
) {
    let committed = {
        let mut state = lock_state();
        if let Some(tab) = state.tabs.get_mut(tab_id)
            && tab.session_id == session_id
            && tab.create_token == create_token
        {
            let committed_url = normalize_optional_string(current_url);
            // A navigation requested while this load was running replaced
            // `pending_url`. Keep that target; the ready callback replays it.
            if tab.pending_url.as_deref().map(str::trim) == committed_url.as_deref() {
                tab.pending_url = None;
            }
            tab.current_url = committed_url;
            tab.uncommitted_from = None;
            true
        } else {
            false
        }
    };
    if committed {
        notify_tabs_changed();
    }
}

/// Shows `url` as the tab's address while its load is requested, ahead of the commit.
fn mark_requested_url(tab: &mut BrowserTabState, url: &str) {
    if tab.uncommitted_from.is_none() {
        tab.uncommitted_from = Some(tab.current_url.clone());
    }
    tab.current_url = Some(url.to_string());
}

/// The newest load ended: committed, it keeps its address; otherwise the tab returns to the
/// address it had, so a tab whose first load was cancelled is at its start again.
pub(crate) fn browser_settle_requested_url_if_token_matches(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
    committed: bool,
) {
    let restored = {
        let mut state = lock_state();
        match state.tabs.get_mut(tab_id) {
            Some(tab) if tab.session_id == session_id && tab.create_token == create_token => {
                match tab.uncommitted_from.take() {
                    Some(previous) if !committed => {
                        tab.current_url = previous;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    };
    if restored {
        notify_tabs_changed();
    }
}

/// `pending_url` when it names a different target than the load that just
/// finished. `None` when there is nothing further to replay.
pub(crate) fn browser_pending_url_replaced(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
    loaded_url: &str,
) -> Option<String> {
    let state = lock_state();
    let tab = state.tabs.get(tab_id)?;
    if tab.session_id != session_id || tab.create_token != create_token {
        return None;
    }
    tab.pending_url
        .as_ref()
        .and_then(|pending| (pending.trim() != loaded_url.trim()).then(|| pending.clone()))
}

/// The ready callback has applied this create's first navigation.
pub(crate) fn browser_finish_webview_create(tab_id: &str, session_id: u64, create_token: u64) {
    let mut state = lock_state();
    if let Some(tab) = state.tabs.get_mut(tab_id)
        && tab.session_id == session_id
        && tab.create_token == create_token
    {
        tab.create_in_flight = false;
    }
}

fn browser_clear_pending_url(tab_id: &str) {
    let mut state = lock_state();
    if let Some(tab) = state.tabs.get_mut(tab_id) {
        tab.pending_url = None;
    }
}

// ---------------------------------------------------------------------------
// Open / close
// ---------------------------------------------------------------------------

fn open_internal_browser_tab_with_scope(
    url: &str,
    requested_tab_key: Option<&str>,
    scope: BrowserTabScope<'_>,
    standalone: bool,
    aside: bool,
    data_mode: WebViewDataMode,
    callback_surface: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    let browser = ensure_browser_lxapp()?;
    let callback_surface = callback_surface.map(Arc::<str>::from);
    let browser_session_id = browser.session_id();

    // Empty input means focus-only reuse.
    let normalized_target_url = normalize_browser_target_url(url);
    let has_target_url = !normalized_target_url.is_empty();
    let (owner_appid, owner_session_id) = match scope {
        BrowserTabScope::Global => (None, None),
        BrowserTabScope::OwnerSession {
            owner_appid,
            owner_session_id,
        } => (Some(owner_appid.to_string()), Some(owner_session_id)),
    };
    let tab_id = resolve_browser_tab_id(requested_tab_key, scope)?;
    let path = browser_tab_path_for_runtime_id(&tab_id);
    let session_id = browser_session_id;
    let mut create_token: Option<u64> = None;
    let mut is_new_tab = false;

    {
        let mut state = lock_state();
        if let Some(existing) = state.tabs.get_mut(&tab_id) {
            validate_reused_tab_policy(
                existing,
                data_mode,
                standalone,
                callback_surface.as_deref(),
            )?;
            if existing.session_id != session_id {
                // The browser lxapp restarted. Its old WebView generation
                // cannot satisfy a navigation for the new native session.
                existing.create_in_flight = false;
            }
            existing.session_id = session_id;
            if has_target_url {
                existing.pending_url = Some(normalized_target_url.clone());
            }
        } else {
            is_new_tab = true;
            let token = next_browser_create_token();
            create_token = Some(token);
            state.tabs.insert(
                tab_id.clone(),
                BrowserTabState {
                    session_id,
                    created_order: next_browser_created_order(),
                    create_token: token,
                    create_in_flight: true,
                    pending_url: if has_target_url {
                        Some(normalized_target_url.clone())
                    } else {
                        None
                    },
                    initial_url: has_target_url.then(|| {
                        lxapp::lingxia_surface::normalize_initial_url(&normalized_target_url)
                    }),
                    current_url: None,
                    title: None,
                    title_url: None,
                    favicon_png: None,
                    can_go_back: false,
                    can_go_forward: false,
                    discarded: false,
                    data_mode,
                    callback_surface: callback_surface.clone(),
                    standalone,
                    aside,
                    owner_appid,
                    owner_session_id,
                    error_document: false,
                    start_focus: false,
                    uncommitted_from: None,
                },
            );
        }
    }

    if is_new_tab {
        let token = create_token.expect("create_token must exist for new tab");
        if let Err(e) = browser_create_webview(
            &path,
            session_id,
            &tab_id,
            token,
            data_mode,
            callback_surface.clone(),
            None,
        ) {
            lock_state().tabs.remove(&tab_id);
            return Err(e);
        }
        // A standalone browser is hosted outside product browser chrome, so it
        // must not drive the main coordinator's active-tab and memory policy.
        if !standalone {
            add_window_main(&tab_id);
            let _ = set_active_browser_tab(&tab_id);
        }
        notify_tabs_changed();
        return Ok(tab_id);
    }

    // Existing tab — load target URL if provided. While the ready callback
    // still owns the first navigation, `pending_url` (set above) is the
    // request; loading here as well races that callback.
    if has_target_url {
        let create_in_flight = lock_state()
            .tabs
            .get(&tab_id)
            .map(|tab| tab.create_in_flight)
            .ok_or_else(|| {
                lingxia_error::Error::not_found(format!("browser tab not found: {tab_id}"))
            })?;
        if create_in_flight {
            if !standalone {
                let _ = set_active_browser_tab(&tab_id);
            }
            notify_tabs_changed();
            return Ok(tab_id);
        }
        match browser_load_url(&path, session_id, &normalized_target_url) {
            Ok(()) => {
                if let Some(s) = lock_state().tabs.get_mut(&tab_id) {
                    s.pending_url = None;
                    mark_requested_url(s, &normalized_target_url);
                }
            }
            Err(error) if error.is(lingxia_error::code::NOT_FOUND) => {
                // WebView is missing. If a create is still in-flight, keep
                // pending_url for replay once the WebView becomes ready.
                // Otherwise the earlier create failed (or the WebView is gone),
                // so start a fresh create cycle instead of leaving the tab dead.
                let retry_token = {
                    let mut state = lock_state();
                    match state.tabs.get_mut(&tab_id) {
                        Some(tab) if !tab.create_in_flight => {
                            let token = next_browser_create_token();
                            tab.create_token = token;
                            tab.create_in_flight = true;
                            tab.discarded = false;
                            Some(token)
                        }
                        _ => None,
                    }
                };
                if let Some(token) = retry_token
                    && let Err(e) = browser_create_webview(
                        &path,
                        session_id,
                        &tab_id,
                        token,
                        data_mode,
                        callback_surface.clone(),
                        None,
                    )
                {
                    lock_state().tabs.remove(&tab_id);
                    return Err(e);
                }
            }
            Err(e) => {
                browser_clear_pending_url(&tab_id);
                return Err(e);
            }
        }
    }

    if !standalone {
        let _ = set_active_browser_tab(&tab_id);
    }
    notify_tabs_changed();
    Ok(tab_id)
}

pub(crate) fn open_internal_browser_tab(
    url: &str,
    tab_id: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    open_internal_browser_tab_with_scope(
        url,
        tab_id,
        BrowserTabScope::Global,
        false,
        false,
        WebViewDataMode::ProfileDefault,
        None,
    )
}

pub(crate) fn open_internal_browser_tab_for_owner(
    owner_appid: &str,
    owner_session_id: u64,
    url: &str,
    tab_id: Option<&str>,
    standalone: bool,
    aside: bool,
    data_mode: WebViewDataMode,
    callback_surface: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    let _owner = resolve_owner_lxapp(owner_appid, owner_session_id)?;
    if aside && tab_id.is_none() {
        let normalized_target = normalize_browser_target_url(url);
        let initial_url = lxapp::lingxia_surface::normalize_initial_url(&normalized_target);
        let reusable = {
            let state = lock_state();
            state.tabs.iter().find_map(|(tab_id, tab)| {
                (tab.aside
                    && tab.owner_appid.as_deref() == Some(owner_appid)
                    && tab.owner_session_id == Some(owner_session_id)
                    && tab.initial_url.as_deref() == Some(initial_url.as_str()))
                .then(|| tab_id.clone())
            })
        };
        if let Some(tab_id) = reusable {
            let _ = set_active_browser_tab(&tab_id);
            notify_tabs_changed();
            return Ok(tab_id);
        }
    }
    open_internal_browser_tab_with_scope(
        url,
        tab_id,
        BrowserTabScope::OwnerSession {
            owner_appid,
            owner_session_id,
        },
        standalone,
        aside,
        data_mode,
        callback_surface,
    )
}

/// The lxapp that opened `tab_id`, when it was owner-scoped.
pub(crate) fn tab_owner_appid(tab_id: &str) -> Option<String> {
    let normalized = normalize_runtime_tab_id(tab_id)?;
    lock_state()
        .tabs
        .get(&normalized)
        .and_then(|tab| tab.owner_appid.clone())
}

/// Whether `tab_id` belongs to the API-managed aside browser group.
/// Whether the core still has a tab `tab_id`, whatever hosts it.
pub(crate) fn tab_exists(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state().tabs.contains_key(&normalized)
}

pub(crate) fn is_aside_tab(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state()
        .tabs
        .get(&normalized)
        .map(|tab| tab.aside)
        .unwrap_or(false)
}

/// Whether `tab_id` is a product tab: not standalone, aside or a URL callback.
pub(crate) fn is_main_tab(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state()
        .tabs
        .get(&normalized)
        .is_some_and(|tab| !tab.standalone && !tab.aside && tab.callback_surface.is_none())
}

/// Whether `tab_id` is hosted outside product browser chrome. New-window
/// requests from a URL-callback (login) tab go to the OS browser; other
/// standalone tabs spawn a sibling aside rather than a main-area tab.
pub(crate) fn is_standalone_tab(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state()
        .tabs
        .get(&normalized)
        .map(|tab| tab.standalone)
        .unwrap_or(false)
}

/// Re-home a docked (standalone) tab as an ordinary main-browser tab and make
/// it active. The tab keeps its id, WebView and history. URL-callback and
/// ephemeral tabs stay docked: they belong to the flow that opened them.
/// Whether [`promote_standalone_tab`] would accept `tab_id`.
pub(crate) fn can_promote_standalone_tab(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state().tabs.get(&normalized).is_some_and(|tab| {
        tab.standalone
            && tab.callback_surface.is_none()
            && tab.data_mode != WebViewDataMode::Ephemeral
    })
}

pub(crate) fn promote_standalone_tab(tab_id: &str) -> Result<(), lingxia_error::Error> {
    let normalized = normalize_runtime_tab_id(tab_id)
        .ok_or_else(|| lingxia_error::Error::invalid_arg(format!("invalid tab id: {tab_id}")))?;
    {
        let mut state = lock_state();
        let tab = state
            .tabs
            .get_mut(&normalized)
            .ok_or_else(|| lingxia_error::Error::not_found(format!("browser tab {normalized}")))?;
        if !tab.standalone {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "browser tab {normalized} is not docked"
            )));
        }
        if tab.callback_surface.is_some() {
            return Err(lingxia_error::Error::not_supported(
                "a URL-callback tab cannot move into the main browser".to_string(),
            ));
        }
        if tab.data_mode == WebViewDataMode::Ephemeral {
            return Err(lingxia_error::Error::not_supported(
                "an ephemeral tab cannot move into the main browser".to_string(),
            ));
        }
        tab.standalone = false;
    }
    add_window_main(&normalized);
    set_active_browser_tab(&normalized);
    // It now appears in the product listing, which excludes standalone tabs.
    notify_tabs_changed();
    Ok(())
}

/// Whether [`demote_tab_to_standalone`] would accept `tab_id`: a main-area
/// tab that is not a URL-callback or ephemeral tab.
pub(crate) fn can_demote_tab_to_standalone(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state().tabs.get(&normalized).is_some_and(|tab| {
        !tab.standalone
            && tab.callback_surface.is_none()
            && tab.data_mode != WebViewDataMode::Ephemeral
    })
}

/// The inverse of [`promote_standalone_tab`]: hand a main-area tab to a
/// docked side panel opened by `owner_appid`. The tab keeps its id, WebView
/// and history; it leaves the product listing, so the main browser drops it.
pub(crate) fn demote_tab_to_standalone(
    tab_id: &str,
    owner_appid: &str,
    owner_session_id: u64,
) -> Result<(), lingxia_error::Error> {
    let normalized = normalize_runtime_tab_id(tab_id)
        .ok_or_else(|| lingxia_error::Error::invalid_arg(format!("invalid tab id: {tab_id}")))?;
    {
        let mut state = lock_state();
        let tab = state
            .tabs
            .get_mut(&normalized)
            .ok_or_else(|| lingxia_error::Error::not_found(format!("browser tab {normalized}")))?;
        if tab.standalone {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "browser tab {normalized} is already docked"
            )));
        }
        if tab.callback_surface.is_some() || tab.data_mode == WebViewDataMode::Ephemeral {
            return Err(lingxia_error::Error::not_supported(
                "a URL-callback or ephemeral tab cannot move into the side panel".to_string(),
            ));
        }
        tab.standalone = true;
        tab.owner_appid = Some(owner_appid.to_string());
        tab.owner_session_id = Some(owner_session_id);
    }
    // The side panel shows it now; one surface at a time, never a main and an aside.
    remove_window_main(&normalized);
    {
        let mut active = lock_active_tab();
        if active.as_deref() == Some(normalized.as_str()) {
            *active = None;
        }
    }
    notify_tabs_changed();
    Ok(())
}

pub fn browser_tab_exists(tab_id: &str) -> bool {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return false;
    };
    lock_state().tabs.contains_key(&normalized)
}

pub(crate) fn close_browser_tab(tab_id: &str) -> Result<(), lingxia_error::Error> {
    close_browser_tab_inner(tab_id, true)
}

fn close_browser_tab_inner(tab_id: &str, remember: bool) -> Result<(), lingxia_error::Error> {
    let normalized = normalize_runtime_tab_id(tab_id).ok_or_else(|| {
        lingxia_error::Error::invalid_arg(
            "tab_id must be a valid runtime browser tab id".to_string(),
        )
    })?;

    let tab_path = browser_tab_path_for_runtime_id(&normalized);
    let generation = {
        let state = lock_state();
        state
            .tabs
            .get(&normalized)
            .map(|tab| (tab.session_id, tab.create_token))
    };
    // Resolve the concrete instance while this close still names the current
    // tab generation. A delayed close must never tear down a successor that
    // reused the same logical tab path.
    let closing_webview = generation.and_then(|(session_id, create_token)| {
        browser_find_webview_for_generation(&normalized, &tab_path, session_id, create_token)
    });
    let removed = {
        let mut state = lock_state();
        let removed = state.tabs.remove(&normalized);
        if remember
            && let Some(tab) = removed.as_ref()
            && let Some(entry) = ClosedBrowserTab::from_tab(tab)
        {
            state.recently_closed.push(entry);
            if state.recently_closed.len() > 25 {
                state.recently_closed.remove(0);
            }
        }
        removed
    };
    let removed_any = removed.is_some();
    if removed_any {
        crate::page::forget_tab(&normalized);
        declared_tabs().remove(&normalized);
        remove_window_main(&normalized);
    }
    if removed_any && let Some(webview) = closing_webview {
        browser_destroy_webview_if_matches(&webview);
    }
    let active_matches_closed = lock_active_tab().as_deref() == Some(normalized.as_str());
    if active_matches_closed {
        let next = browser_current_tab().map(|tab| tab.tab_id);
        *lock_active_tab() = next;
    }
    if lock_automation_tab().as_deref() == Some(normalized.as_str()) {
        lock_automation_tab().take();
    }
    if removed_any || active_matches_closed {
        notify_tabs_changed();
    }
    if removed_any {
        notify_tab_closed(&normalized);
    }
    Ok(())
}

/// Remove tabs owned by earlier incarnations of an lxapp. Pinned shortcuts
/// remain in the bookmark store and can reopen a fresh tab in the new session.
pub(crate) fn prune_stale_owner_tabs(owner_appid: &str, current_session_id: u64) -> usize {
    let stale_ids = {
        let state = lock_state();
        state
            .tabs
            .iter()
            .filter(|(_, tab)| {
                tab.owner_appid.as_deref() == Some(owner_appid)
                    && tab.owner_session_id != Some(current_session_id)
            })
            .map(|(tab_id, _)| tab_id.clone())
            .collect::<Vec<_>>()
    };
    for tab_id in &stale_ids {
        let _ = close_browser_tab_inner(tab_id, false);
    }
    lock_state().recently_closed.retain(|entry| {
        entry.owner_appid.as_deref() != Some(owner_appid)
            || entry.owner_session_id == Some(current_session_id)
    });
    stale_ids.len()
}

/// Chrome-style tab discard: destroy the tab's WebView to free its native
/// memory while keeping the tab entry (`current_url` / `title`) so the sidebar
/// still shows it. Reactivation recreates the WebView and reloads the URL.
/// Refuses to discard the active tab.
pub(crate) fn discard_browser_tab(tab_id: &str) -> Result<(), lingxia_error::Error> {
    let normalized = normalize_runtime_tab_id(tab_id).ok_or_else(|| {
        lingxia_error::Error::invalid_arg(
            "tab_id must be a valid runtime browser tab id".to_string(),
        )
    })?;
    if lock_active_tab().as_deref() == Some(normalized.as_str()) {
        return Err(lingxia_error::Error::invalid_arg(
            "cannot discard the active browser tab".to_string(),
        ));
    }
    let tab = match lock_state().tabs.get(&normalized).cloned() {
        // Unknown or already discarded — nothing to free.
        Some(tab) if !tab.discarded => tab,
        _ => return Ok(()),
    };
    let tab_path = browser_tab_path_for_runtime_id(&normalized);

    let webview = browser_find_webview_for_generation(
        &normalized,
        &tab_path,
        tab.session_id,
        tab.create_token,
    );

    // Bump the create token BEFORE destroying the WebView. If the WebView is
    // still being created, its in-flight `browser_on_webview_ready` holds the
    // old token; once `wait_ready()` errors after the destroy below, its
    // `browser_remove_tab_if_token_matches(old)` no longer matches and the
    // kept entry survives (otherwise reactivate would hit ResourceNotFound).
    if let Some(state) = lock_state().tabs.get_mut(&normalized) {
        state.create_token = next_browser_create_token();
    }

    if let Some(webview) = webview {
        browser_destroy_webview_if_matches(&webview);
    }

    // Keep the entry; remember where to reload from on reactivation. Preserve
    // an in-flight `pending_url` (WebView not yet loaded / mid-navigation);
    // only fall back to `current_url` when there is no pending target.
    if let Some(state) = lock_state().tabs.get_mut(&normalized) {
        state.discarded = true;
        state.create_in_flight = false;
        // The recreated WebView loads the page, not the error document it last showed.
        state.error_document = false;
        if state.pending_url.is_none() {
            state.pending_url = state.current_url.clone();
        }
    }
    Ok(())
}

/// Gives the tab a new view in place of one that crashed. It says so and offers to load `url`
/// again, or stays blank.
pub(crate) fn replace_crashed_webview(
    tab_id: &str,
    session_id: u64,
    create_token: u64,
    url: Option<String>,
) {
    let path = browser_tab_path_for_runtime_id(tab_id);
    let crashed = browser_find_webview_for_generation(tab_id, &path, session_id, create_token);
    let (token, data_mode, callback_surface) = {
        let mut state = lock_state();
        let Some(tab) = state
            .tabs
            .get_mut(tab_id)
            .filter(|tab| tab_generation_matches(tab, session_id, create_token))
        else {
            return;
        };
        tab.create_token = next_browser_create_token();
        tab.create_in_flight = true;
        (
            tab.create_token,
            tab.data_mode,
            tab.callback_surface.clone(),
        )
    };
    if let Some(webview) = crashed {
        browser_destroy_webview_if_matches(&webview);
    }
    if let Err(error) = browser_create_webview(
        &path,
        session_id,
        tab_id,
        token,
        data_mode,
        callback_surface,
        url,
    ) {
        lxapp::warn!("[InternalBrowser] No new view for crashed tab {tab_id}: {error}");
        if let Some(tab) = lock_state().tabs.get_mut(tab_id)
            && tab.create_token == token
        {
            tab.discarded = true;
            tab.create_in_flight = false;
        }
    }
}

/// Mark a tab as the active one without touching its WebView. Lets the SDK keep
/// the Rust-side active tab in sync when switching to an already-live tab, so
/// the discard policy doesn't mistake a backgrounded tab for the active one.
pub(crate) fn mark_browser_tab_active(tab_id: &str) {
    let Some(normalized) = normalize_runtime_tab_id(tab_id) else {
        return;
    };
    let exists = lock_state().tabs.contains_key(&normalized);
    if exists && set_active_browser_tab(&normalized) {
        notify_tabs_changed();
    }
}

/// Clear browser active state when the platform leaves browser UI entirely.
/// With no active browser tab, every tab is eligible for background memory
/// reclamation according to the host policy.
pub(crate) fn clear_active_browser_tab() {
    let changed = lock_active_tab().take().is_some();
    if changed {
        notify_tabs_changed();
    }
}

/// Recreate a discarded tab's WebView and reload its saved URL, then make it
/// the active tab. No-op if the tab is already live.
pub(crate) fn reactivate_browser_tab(tab_id: &str) -> Result<(), lingxia_error::Error> {
    let normalized = normalize_runtime_tab_id(tab_id).ok_or_else(|| {
        lingxia_error::Error::invalid_arg(
            "tab_id must be a valid runtime browser tab id".to_string(),
        )
    })?;
    // Returns the create params when the tab needs its WebView rebuilt, or
    // `None` when it is already live (just needs (re)activating below).
    let recreate = {
        let mut state = lock_state();
        let Some(tab) = state.tabs.get_mut(&normalized) else {
            return Err(lingxia_error::Error::not_found(
                "browser tab not found".to_string(),
            ));
        };
        if tab.discarded {
            let token = next_browser_create_token();
            tab.create_token = token;
            tab.discarded = false;
            tab.create_in_flight = true;
            // `pending_url` already holds the saved `current_url` from discard.
            Some((
                tab.session_id,
                token,
                tab.data_mode,
                tab.callback_surface.clone(),
            ))
        } else {
            None
        }
    };

    if let Some((session_id, token, data_mode, callback_surface)) = recreate {
        let path = browser_tab_path_for_runtime_id(&normalized);
        if let Err(error) = browser_create_webview(
            &path,
            session_id,
            &normalized,
            token,
            data_mode,
            callback_surface,
            None,
        ) {
            if let Some(tab) = lock_state().tabs.get_mut(&normalized) {
                tab.discarded = true;
                tab.create_in_flight = false;
            }
            return Err(error);
        }
    }

    if set_active_browser_tab(&normalized) {
        notify_tabs_changed();
    }
    Ok(())
}

/// Session-only restore metadata. Private/aside tabs never enter this stack.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedBrowserTab {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(skip)]
    owner_appid: Option<String>,
    #[serde(skip)]
    owner_session_id: Option<u64>,
}

impl ClosedBrowserTab {
    fn from_tab(tab: &BrowserTabState) -> Option<Self> {
        if tab.standalone || tab.aside || tab.data_mode == WebViewDataMode::Ephemeral {
            return None;
        }
        let url = tab
            .current_url
            .clone()
            .or_else(|| tab.pending_url.clone())?;
        // Restore website tabs only.
        if !matches!(
            crate::policy::extract_url_scheme(&url).as_deref(),
            Some("http" | "https")
        ) {
            return None;
        }
        Some(Self {
            id: uuid::Uuid::new_v4().to_string(),
            url,
            title: tab.title.clone().unwrap_or_default(),
            owner_appid: tab.owner_appid.clone(),
            owner_session_id: tab.owner_session_id,
        })
    }
}

pub fn recently_closed() -> Vec<ClosedBrowserTab> {
    lock_state().recently_closed.iter().rev().cloned().collect()
}

pub fn reopen_closed(id: Option<&str>) -> Result<String, lingxia_error::Error> {
    let entry = {
        let mut state = lock_state();
        let index = state
            .recently_closed
            .iter()
            .rposition(|entry| id.is_none_or(|id| entry.id == id))
            .ok_or_else(|| lingxia_error::Error::not_found("no recently closed tab".to_string()))?;
        state.recently_closed.remove(index)
    };
    let result = match (&entry.owner_appid, entry.owner_session_id) {
        (Some(appid), Some(session_id)) => crate::open_for_app(appid, session_id, &entry.url, None),
        _ => crate::open(&entry.url, None),
    };
    match result {
        Ok(tab_id) => {
            browser_update_tab_info(&tab_id, None, Some(&entry.title));
            let _ = crate::present(&tab_id);
            Ok(tab_id)
        }
        Err(error) => {
            let mut state = lock_state();
            state.recently_closed.push(entry);
            if state.recently_closed.len() > 25 {
                state.recently_closed.remove(0);
            }
            Err(error)
        }
    }
}

/// A main tab opened without a page, as the user's new tab leaves it before its WebView reports.
#[cfg(test)]
pub(crate) fn insert_blank_main_tab_for_test(tab_id: &str, session_id: u64) {
    lock_state().tabs.insert(
        tab_id.to_string(),
        BrowserTabState {
            session_id,
            created_order: next_browser_created_order(),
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
            standalone: false,
            aside: false,
            owner_appid: None,
            owner_session_id: None,
            error_document: false,
            start_focus: false,
            uncommitted_from: None,
        },
    );
}

#[cfg(test)]
pub(crate) fn active_tab_test_lock_for_webview() -> MutexGuard<'static, ()> {
    tests::active_tab_test_lock()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The active product tab is process-global: tests that set or read it take turns.
    pub(super) fn active_tab_test_lock() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn at_start(tab_id: &str) -> bool {
        browser_tab_info(tab_id).unwrap().at_start
    }

    #[test]
    fn a_main_tab_opened_without_a_page_is_at_its_start_until_it_leaves_and_again_when_back() {
        let _active = active_tab_test_lock();
        let tab_id = generate_tab_id();
        insert_blank_main_tab_for_test(&tab_id, 5);
        assert!(at_start(&tab_id), "before its WebView reports");
        browser_update_tab_info(&tab_id, Some("about:blank"), None);
        assert!(at_start(&tab_id), "on its first blank entry");
        browser_update_tab_info(&tab_id, Some("https://example.test/"), None);
        assert!(!at_start(&tab_id), "a site was committed");
        // Back lands on the first entry the WebView loaded for the blank tab.
        browser_update_tab_info(&tab_id, Some("about:blank"), None);
        assert!(at_start(&tab_id), "back at its start");
        // A navigation queued while the blank page shows is not the start any more.
        lock_state().tabs.get_mut(&tab_id).unwrap().pending_url = Some("https://next.test/".into());
        assert!(!at_start(&tab_id));
        lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn a_requested_load_that_ends_without_a_commit_leaves_the_tab_where_it_was() {
        let _active = active_tab_test_lock();
        let tab_id = generate_tab_id();
        insert_blank_main_tab_for_test(&tab_id, 5);
        browser_update_tab_info(&tab_id, Some("about:blank"), None);
        let (session, token) = {
            let state = lock_state();
            let tab = &state.tabs[&tab_id];
            (tab.session_id, tab.create_token)
        };
        let request = |url: &str| {
            mark_requested_url(lock_state().tabs.get_mut(&tab_id).unwrap(), url);
        };
        request("https://file.test/report.zip");
        assert!(!at_start(&tab_id), "the address shows the request");
        browser_settle_requested_url_if_token_matches(&tab_id, session, token, false);
        assert!(
            at_start(&tab_id),
            "the download left the blank tab at its start"
        );
        assert_eq!(
            browser_tab_info(&tab_id).unwrap().current_url.as_deref(),
            Some("about:blank")
        );

        request("https://site.test/");
        browser_update_tab_info(&tab_id, Some("https://site.test/"), None);
        browser_settle_requested_url_if_token_matches(&tab_id, session, token, false);
        assert_eq!(
            browser_tab_info(&tab_id).unwrap().current_url.as_deref(),
            Some("https://site.test/"),
            "a load the WebView reported stays"
        );

        request("https://a.test/");
        request("https://b.test/");
        browser_settle_requested_url_if_token_matches(&tab_id, session, token, false);
        assert_eq!(
            browser_tab_info(&tab_id).unwrap().current_url.as_deref(),
            Some("https://site.test/"),
            "back to the page before both requests"
        );
        lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn only_a_main_tab_opened_blank_has_a_start() {
        let _active = active_tab_test_lock();
        let tab_id = generate_tab_id();
        insert_blank_main_tab_for_test(&tab_id, 5);
        let set = |edit: &dyn Fn(&mut BrowserTabState)| {
            let mut state = lock_state();
            let tab = state.tabs.get_mut(&tab_id).unwrap();
            edit(tab);
        };
        // `window.open('')` and an automation `open("about:blank")` open a blank main tab.
        set(&|tab| tab.initial_url = Some("about:blank".into()));
        assert!(at_start(&tab_id));
        set(&|tab| tab.initial_url = Some("https://first.test/".into()));
        browser_update_tab_info(&tab_id, Some("about:blank"), None);
        assert!(
            !at_start(&tab_id),
            "a tab opened on a site has that site as its start"
        );
        set(&|tab| tab.initial_url = None);
        set(&|tab| tab.aside = true);
        assert!(!at_start(&tab_id), "an aside");
        set(&|tab| tab.aside = false);
        set(&|tab| tab.standalone = true);
        assert!(!at_start(&tab_id), "standalone");
        set(&|tab| tab.standalone = false);
        set(&|tab| tab.callback_surface = Some("sign-in".into()));
        assert!(!at_start(&tab_id), "a URL callback");
        set(&|tab| tab.callback_surface = None);
        assert!(at_start(&tab_id));
        lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn a_discarded_start_tab_comes_back_at_its_start() {
        let _active = active_tab_test_lock();
        let tab_id = generate_tab_id();
        insert_blank_main_tab_for_test(&tab_id, 5);
        browser_update_tab_info(&tab_id, Some("about:blank"), None);
        // What discard leaves: the WebView gone, its last URL queued for the recreate.
        {
            let mut state = lock_state();
            let tab = state.tabs.get_mut(&tab_id).unwrap();
            tab.discarded = true;
            tab.pending_url = tab.current_url.clone();
        }
        assert!(at_start(&tab_id));
        lock_state().tabs.remove(&tab_id);
    }

    /// A start tab, active, whose start page was handed focus: the token it claims with.
    fn issued_token(tab_id: &str) -> String {
        insert_blank_main_tab_for_test(tab_id, 5);
        let _ = set_active_browser_tab(tab_id);
        request_start_focus(tab_id);
        assert!(browser_take_start_focus(tab_id));
        browser_start_focus_token(tab_id).expect("a token after focus was handed over")
    }

    #[test]
    fn a_fresh_focus_token_is_granted_once() {
        let _active = active_tab_test_lock();
        let tab_id = generate_tab_id();
        let token = issued_token(&tab_id);
        assert!(!browser_claim_start_focus(&tab_id, "forged"));
        assert!(browser_claim_start_focus(&tab_id, &token));
        assert!(!browser_claim_start_focus(&tab_id, &token), "granted once");
        assert_eq!(browser_start_focus_token(&tab_id), None);
        lock_state().tabs.remove(&tab_id);
        clear_active_browser_tab();
    }

    #[test]
    fn a_late_claim_loses_to_the_address_bar_a_tab_switch_or_a_newer_token() {
        let _active = active_tab_test_lock();
        let (tab_id, other) = (generate_tab_id(), generate_tab_id());
        insert_blank_main_tab_for_test(&other, 5);

        let token = issued_token(&tab_id);
        browser_address_bar_focused();
        assert!(
            !browser_claim_start_focus(&tab_id, &token),
            "the address bar took focus"
        );

        let token = issued_token(&tab_id);
        let _ = set_active_browser_tab(&other);
        let _ = set_active_browser_tab(&tab_id);
        assert!(!browser_claim_start_focus(&tab_id, &token), "a tab switch");

        let first = issued_token(&tab_id);
        let second = issued_token(&tab_id);
        assert_ne!(first, second);
        assert!(!browser_claim_start_focus(&tab_id, &first), "replaced");
        assert!(browser_claim_start_focus(&tab_id, &second));
        lock_state().tabs.remove(&tab_id);
        lock_state().tabs.remove(&other);
        clear_active_browser_tab();
    }

    #[test]
    fn a_crashed_tab_leaves_its_old_view_behind_and_can_come_back_without_a_new_one() {
        let _active = active_tab_test_lock();
        let tab_id = generate_tab_id();
        insert_blank_main_tab_for_test(&tab_id, 5);
        let crashed = next_browser_create_token();
        lock_state().tabs.get_mut(&tab_id).unwrap().create_token = crashed;
        let url = "https://example.test/";
        browser_update_tab_info(&tab_id, Some(url), None);

        replace_crashed_webview(&tab_id, 5, 0, Some(url.to_string()));
        let token = lock_state().tabs[&tab_id].create_token;
        assert_eq!(token, crashed, "not its view");

        // No runtime stands behind the test, so the new view cannot be made.
        replace_crashed_webview(&tab_id, 5, crashed, Some(url.to_string()));
        {
            let state = lock_state();
            let tab = &state.tabs[&tab_id];
            assert_ne!(tab.create_token, crashed);
            assert!(tab.discarded && !tab.create_in_flight);
        }
        browser_update_tab_info_if_token_matches(
            &tab_id,
            5,
            crashed,
            Some("https://late.test/"),
            None,
        );
        let current = browser_tab_info(&tab_id).unwrap().current_url;
        assert_eq!(
            current.as_deref(),
            Some(url),
            "the crashed view says no more"
        );
        lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn every_start_change_is_announced_outside_the_state_lock() {
        let _active = active_tab_test_lock();
        let tab_id = generate_tab_id();
        insert_blank_main_tab_for_test(&tab_id, 5);
        let mut changes = browser_tabs_changes();
        let seen: Arc<Mutex<Vec<Option<bool>>>> = Arc::default();
        let recorded = seen.clone();
        let watched = tab_id.clone();
        let this_test = std::thread::current().id();
        set_tabs_changed_handler(Arc::new(move || {
            // Other tests announce too, and may hold the state lock on their own threads.
            if std::thread::current().id() != this_test {
                return;
            }
            // Under the state lock this never succeeds; another thread holds it only briefly.
            let readable = (0..500).any(|_| {
                let free = BROWSER_STATE
                    .get()
                    .is_some_and(|state| state.try_lock().is_ok());
                if !free {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                free
            });
            let at_start = readable.then(|| browser_tab_info(&watched).is_some_and(|t| t.at_start));
            let mut seen = recorded.lock().unwrap();
            if seen.last().copied().unwrap_or(Some(true)) != at_start {
                seen.push(at_start);
            }
        }));
        browser_set_error_document_if_token_matches(&tab_id, 5, 1, true);
        browser_set_error_document_if_token_matches(&tab_id, 5, 1, false);
        browser_update_tab_info(&tab_id, Some("https://example.test/"), None);
        browser_update_tab_info(&tab_id, Some("about:blank"), None);
        let _ = BROWSER_TABS_CHANGED_HANDLER
            .get()
            .map(|slot| slot.lock().unwrap().take());
        assert_eq!(
            *seen.lock().unwrap(),
            [Some(false), Some(true), Some(false), Some(true)]
        );
        assert!(
            changes.try_recv().is_ok(),
            "in-process observers hear it too"
        );
        lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn only_the_users_new_tab_asks_the_start_page_for_focus_and_only_once() {
        let _active = active_tab_test_lock();
        let (first, second) = (generate_tab_id(), generate_tab_id());
        insert_blank_main_tab_for_test(&first, 5);
        insert_blank_main_tab_for_test(&second, 5);
        let _ = set_active_browser_tab(&first);
        assert!(
            !browser_take_start_focus(&first),
            "a blank tab not opened by the user's action"
        );
        request_start_focus(&first);
        assert!(browser_take_start_focus(&first));
        assert!(!browser_take_start_focus(&first), "taken once");

        request_start_focus(&first);
        let _ = set_active_browser_tab(&second);
        let _ = set_active_browser_tab(&first);
        assert!(
            !browser_take_start_focus(&first),
            "a tab switch drops the request"
        );

        request_start_focus(&first);
        browser_update_tab_info(&first, Some("https://example.test/"), None);
        browser_update_tab_info(&first, Some("about:blank"), None);
        assert!(!browser_take_start_focus(&first), "a navigation drops it");

        request_start_focus(&second);
        assert!(
            !browser_take_start_focus(&second),
            "only the active tab's page takes focus"
        );
        lock_state().tabs.remove(&first);
        lock_state().tabs.remove(&second);
        clear_active_browser_tab();
    }

    #[test]
    fn recently_closed_only_records_normal_website_tabs_with_owner() {
        let mut tab = BrowserTabState {
            session_id: 1,
            created_order: 1,
            create_token: 1,
            create_in_flight: false,
            pending_url: None,
            initial_url: None,
            current_url: Some("https://example.test/".into()),
            title: Some("Example".into()),
            title_url: None,
            favicon_png: None,
            can_go_back: false,
            can_go_forward: false,
            discarded: false,
            data_mode: WebViewDataMode::ProfileDefault,
            callback_surface: None,
            standalone: false,
            aside: false,
            owner_appid: Some("owner".into()),
            owner_session_id: Some(42),
            error_document: false,
            start_focus: false,
            uncommitted_from: None,
        };
        let entry = ClosedBrowserTab::from_tab(&tab).unwrap();
        assert_eq!(entry.url, "https://example.test/");
        assert_eq!(entry.owner_session_id, Some(42));
        assert_eq!(entry.title, "Example");
        tab.data_mode = WebViewDataMode::Ephemeral;
        assert!(ClosedBrowserTab::from_tab(&tab).is_none());
        tab.data_mode = WebViewDataMode::ProfileDefault;
        tab.aside = true;
        assert!(ClosedBrowserTab::from_tab(&tab).is_none());
        tab.aside = false;
        tab.standalone = true;
        assert!(ClosedBrowserTab::from_tab(&tab).is_none());
        tab.standalone = false;
        tab.current_url = Some("about:blank".into());
        assert!(ClosedBrowserTab::from_tab(&tab).is_none());
    }

    #[test]
    fn side_panel_tabs_are_found_by_their_first_url_newest_first() {
        let insert = |standalone: bool, aside: bool, url_callback: bool, url: &str| {
            let tab_id = generate_tab_id();
            lock_state().tabs.insert(
                tab_id.clone(),
                BrowserTabState {
                    session_id: 42,
                    created_order: next_browser_created_order(),
                    create_token: 1,
                    create_in_flight: false,
                    pending_url: None,
                    initial_url: Some(lxapp::lingxia_surface::normalize_initial_url(url)),
                    current_url: None,
                    title: None,
                    title_url: None,
                    favicon_png: None,
                    can_go_back: false,
                    can_go_forward: false,
                    discarded: false,
                    data_mode: WebViewDataMode::ProfileDefault,
                    callback_surface: url_callback.then(|| "sign-in".into()),
                    standalone,
                    aside,
                    owner_appid: None,
                    owner_session_id: None,
                    error_document: false,
                    start_focus: false,
                    uncommitted_from: None,
                },
            );
            tab_id
        };
        let url = "https://side-panel.example/page";
        // A product tab, a URL-callback tab and another URL never match.
        let product = insert(false, false, false, url);
        let callback = insert(true, false, true, url);
        let other = insert(true, false, false, "https://elsewhere.example/");
        assert!(side_panel_tabs_for_url(url).is_empty());
        // A standalone (macOS docked browser) or aside (Windows) tab does,
        // the newest when there are two.
        let older = insert(true, false, false, url);
        assert_eq!(side_panel_tabs_for_url(url), vec![older.clone()]);
        let newer = insert(false, true, false, url);
        assert_eq!(
            side_panel_tabs_for_url(url),
            vec![newer.clone(), older.clone()]
        );
        let mut state = lock_state();
        for tab_id in [product, callback, other, older, newer] {
            state.tabs.remove(&tab_id);
        }
    }

    #[test]
    fn only_product_tabs_are_main_tabs() {
        let insert = |standalone: bool, aside: bool, url_callback: bool| {
            let tab_id = generate_tab_id();
            lock_state().tabs.insert(
                tab_id.clone(),
                BrowserTabState {
                    session_id: 42,
                    created_order: next_browser_created_order(),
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
                    callback_surface: url_callback.then(|| "sign-in".into()),
                    standalone,
                    aside,
                    owner_appid: None,
                    owner_session_id: None,
                    error_document: false,
                    start_focus: false,
                    uncommitted_from: None,
                },
            );
            tab_id
        };
        let product = insert(false, false, false);
        let standalone = insert(true, false, false);
        let aside = insert(false, true, false);
        let callback = insert(false, false, true);
        assert!(is_main_tab(&product));
        assert!(!is_main_tab(&standalone));
        assert!(!is_main_tab(&aside));
        assert!(!is_main_tab(&callback));
        assert!(!is_main_tab("no-such-tab"));
        let mut state = lock_state();
        for tab_id in [product, standalone, aside, callback] {
            state.tabs.remove(&tab_id);
        }
    }

    #[test]
    fn webview_creation_receives_the_browser_user_agent_override() {
        let tab_id = generate_tab_id();
        let previous_user_agent = {
            let mut state = lock_state();
            let previous = state
                .user_agent_override
                .replace("TestAgent/1.0".to_string());
            state.tabs.insert(
                tab_id.clone(),
                BrowserTabState {
                    session_id: 42,
                    created_order: next_browser_created_order(),
                    create_token: 7,
                    create_in_flight: true,
                    pending_url: Some("https://example.test/".to_string()),
                    initial_url: Some("https://example.test/".to_string()),
                    current_url: None,
                    title: None,
                    title_url: None,
                    favicon_png: None,
                    can_go_back: false,
                    can_go_forward: false,
                    discarded: false,
                    data_mode: WebViewDataMode::ProfileDefault,
                    callback_surface: None,
                    standalone: false,
                    aside: false,
                    owner_appid: None,
                    owner_session_id: None,
                    error_document: false,
                    start_focus: false,
                    uncommitted_from: None,
                },
            );
            previous
        };

        let state = browser_tab_create_state(&tab_id, 42, 7);
        assert!(matches!(
            state,
            TabCreateState::Active {
                pending_url: Some(url),
                user_agent_override: Some(user_agent),
            } if url == "https://example.test/" && user_agent == "TestAgent/1.0"
        ));
        // The ready callback still owns the first navigation.
        assert!(lock_state().tabs[&tab_id].create_in_flight);
        browser_finish_webview_create(&tab_id, 42, 7);
        assert!(!lock_state().tabs[&tab_id].create_in_flight);
        let mut state = lock_state();
        state.tabs.remove(&tab_id);
        state.user_agent_override = previous_user_agent;
    }

    #[test]
    fn commit_keeps_a_pending_url_replaced_during_the_load() {
        let tab_id = generate_tab_id();
        {
            let mut state = lock_state();
            state.tabs.insert(
                tab_id.clone(),
                BrowserTabState {
                    session_id: 42,
                    created_order: next_browser_created_order(),
                    create_token: 7,
                    create_in_flight: true,
                    pending_url: Some("https://example.test/a".into()),
                    initial_url: Some("https://example.test/a".into()),
                    current_url: None,
                    title: None,
                    title_url: None,
                    favicon_png: None,
                    can_go_back: false,
                    can_go_forward: false,
                    discarded: false,
                    data_mode: WebViewDataMode::ProfileDefault,
                    callback_surface: None,
                    standalone: false,
                    aside: false,
                    owner_appid: None,
                    owner_session_id: None,
                    error_document: false,
                    start_focus: false,
                    uncommitted_from: None,
                },
            );
        }
        browser_commit_navigation_if_token_matches(&tab_id, 42, 7, Some("https://example.test/a"));
        assert!(lock_state().tabs[&tab_id].pending_url.is_none());

        lock_state().tabs.get_mut(&tab_id).unwrap().pending_url =
            Some("https://example.test/b".into());
        browser_commit_navigation_if_token_matches(&tab_id, 42, 7, Some("https://example.test/a"));
        assert_eq!(
            lock_state().tabs[&tab_id].pending_url.as_deref(),
            Some("https://example.test/b")
        );
        assert_eq!(
            browser_pending_url_replaced(&tab_id, 42, 7, "https://example.test/a").as_deref(),
            Some("https://example.test/b")
        );
        lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn tab_generation_match_rejects_a_recreated_tab() {
        let tab = BrowserTabState {
            session_id: 42,
            created_order: 1,
            create_token: 8,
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
            standalone: false,
            aside: false,
            owner_appid: None,
            owner_session_id: None,
            error_document: false,
            start_focus: false,
            uncommitted_from: None,
        };

        assert!(tab_generation_matches(&tab, 42, 8));
        assert!(!tab_generation_matches(&tab, 42, 7));
        assert!(!tab_generation_matches(&tab, 41, 8));
    }

    #[test]
    fn stable_browser_tab_ids_are_deterministic_per_scope() {
        let global_a = resolve_browser_tab_id(Some("settings"), BrowserTabScope::Global).unwrap();
        let global_b = resolve_browser_tab_id(Some("settings"), BrowserTabScope::Global).unwrap();
        let owner_a = resolve_browser_tab_id(
            Some("settings"),
            BrowserTabScope::OwnerSession {
                owner_appid: "app.demo",
                owner_session_id: 1,
            },
        )
        .unwrap();
        let owner_b = resolve_browser_tab_id(
            Some("settings"),
            BrowserTabScope::OwnerSession {
                owner_appid: "app.demo",
                owner_session_id: 2,
            },
        )
        .unwrap();

        assert_eq!(global_a, global_b);
        assert_ne!(global_a, owner_a);
        assert_ne!(owner_a, owner_b);
    }

    #[test]
    fn stable_browser_tab_ids_reject_invalid_keys() {
        let result = resolve_browser_tab_id(Some("settings/main"), BrowserTabScope::Global);
        assert!(result.is_err_and(|error| error.is(lingxia_error::code::INVALID_ARG)));
    }

    #[test]
    fn navigation_history_respects_title_privacy_and_generation() {
        // Metadata bookkeeping needs no WebView; seed the tab entry directly.
        let tab_id = "navfinishtitletest";
        lock_state().tabs.insert(
            tab_id.to_string(),
            BrowserTabState {
                session_id: 1,
                created_order: next_browser_created_order(),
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
                standalone: false,
                aside: false,
                owner_appid: None,
                owner_session_id: None,
                error_document: false,
                start_focus: false,
                uncommitted_from: None,
            },
        );
        assert!(browser_update_tab_info(
            tab_id,
            Some("https://a.test/"),
            Some("Page A")
        ));

        let visits: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let visit_sink = visits.clone();
        set_navigation_finished_handler(Arc::new(move |url, title| {
            visit_sink
                .lock()
                .unwrap()
                .push((url.to_string(), title.to_string()));
        }));
        let titles: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let title_sink = titles.clone();
        set_title_changed_handler(Arc::new(move |url, title| {
            title_sink
                .lock()
                .unwrap()
                .push((url.to_string(), title.to_string()));
        }));

        // Page B finishes before its title is reported: A's title must not leak.
        notify_navigation_finished(tab_id, 1, 1, "https://b.test/");
        notify_navigation_finished(tab_id, 1, 1, "https://a.test/");
        assert_eq!(
            *visits.lock().unwrap(),
            vec![
                ("https://b.test/".to_string(), String::new()),
                ("https://a.test/".to_string(), "Page A".to_string()),
            ]
        );

        assert!(browser_update_tab_info_if_token_matches(
            tab_id,
            1,
            1,
            Some("https://normal.test/"),
            Some("Normal")
        ));
        assert_eq!(
            *titles.lock().unwrap(),
            vec![("https://normal.test/".to_string(), "Normal".to_string())]
        );

        let assert_private_policy =
            |data_mode: WebViewDataMode, url_callback: bool, standalone: bool, suffix: &str| {
                {
                    let mut state = lock_state();
                    let tab = state.tabs.get_mut(tab_id).unwrap();
                    tab.data_mode = data_mode;
                    tab.callback_surface = url_callback.then(|| "sign-in".into());
                    tab.standalone = standalone;
                }
                let url = format!("https://auth.test/callback?code={suffix}");
                notify_navigation_finished(tab_id, 1, 1, &url);
                assert!(browser_update_tab_info_if_token_matches(
                    tab_id,
                    1,
                    1,
                    Some(&url),
                    Some(&format!("Secret {suffix}"))
                ));
                assert_eq!(visits.lock().unwrap().len(), 2);
                assert_eq!(titles.lock().unwrap().len(), 1);
            };

        assert_private_policy(WebViewDataMode::Ephemeral, false, false, "ephemeral");
        assert_private_policy(WebViewDataMode::ProfileDefault, true, false, "callback");
        assert_private_policy(WebViewDataMode::ProfileDefault, false, true, "standalone");

        {
            let mut state = lock_state();
            let tab = state.tabs.get_mut(tab_id).unwrap();
            tab.data_mode = WebViewDataMode::ProfileDefault;
            tab.standalone = false;
            tab.create_token = 2;
        }
        assert!(!browser_update_tab_info_if_token_matches(
            tab_id,
            1,
            1,
            Some("https://auth.test/callback?code=stale"),
            Some("Stale secret")
        ));
        notify_navigation_finished(tab_id, 1, 1, "https://auth.test/callback?code=stale");
        assert_eq!(visits.lock().unwrap().len(), 2);
        assert_eq!(titles.lock().unwrap().len(), 1);
        lock_state().tabs.remove(tab_id);
    }

    #[test]
    fn stable_tab_reuse_rejects_privacy_policy_changes() {
        let tab = BrowserTabState {
            session_id: 1,
            created_order: next_browser_created_order(),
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
            standalone: false,
            aside: false,
            owner_appid: None,
            owner_session_id: None,
            error_document: false,
            start_focus: false,
            uncommitted_from: None,
        };

        let kept = WebViewDataMode::ProfileDefault;
        assert!(validate_reused_tab_policy(&tab, kept, false, None).is_ok());
        assert!(validate_reused_tab_policy(&tab, WebViewDataMode::Ephemeral, false, None).is_err());
        assert!(validate_reused_tab_policy(&tab, kept, true, None).is_err());
        assert!(validate_reused_tab_policy(&tab, kept, false, Some("sign-in")).is_err());
    }

    #[test]
    fn runtime_tab_id_lookup_normalizes_stable_keys() {
        assert_eq!(
            normalize_runtime_tab_id("settings"),
            Some("settings".to_string())
        );
        assert_eq!(
            normalize_runtime_tab_id("SeTtings"),
            Some("settings".to_string())
        );
        assert!(normalize_runtime_tab_id("settings/main").is_none());
    }

    #[test]
    fn standalone_surface_tabs_remain_in_automation_inventory() {
        let tab_id = generate_tab_id();
        lock_state().tabs.insert(
            tab_id.clone(),
            BrowserTabState {
                session_id: 7,
                created_order: next_browser_created_order(),
                create_token: 1,
                create_in_flight: false,
                pending_url: None,
                initial_url: Some("https://auth.example.test/".to_string()),
                current_url: Some("https://auth.example.test/".to_string()),
                title: None,
                title_url: None,
                favicon_png: None,
                can_go_back: false,
                can_go_forward: false,
                discarded: false,
                data_mode: WebViewDataMode::Ephemeral,
                callback_surface: Some("sign-in".into()),
                standalone: true,
                aside: false,
                owner_appid: Some("app.demo".to_string()),
                owner_session_id: Some(3),
                error_document: false,
                start_focus: false,
                uncommitted_from: None,
            },
        );

        let info = browser_tabs()
            .into_iter()
            .find(|tab| tab.tab_id == tab_id)
            .expect("standalone URL surface should be visible to devtools");
        assert_eq!(
            info.current_url.as_deref(),
            Some("https://auth.example.test/")
        );
        lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn activating_standalone_tab_does_not_replace_product_active_tab() {
        let _turn = active_tab_test_lock();
        let product_tab_id = generate_tab_id();
        let standalone_tab_id = generate_tab_id();
        let make_tab = |standalone| BrowserTabState {
            session_id: 7,
            created_order: next_browser_created_order(),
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
            standalone,
            aside: false,
            owner_appid: None,
            owner_session_id: None,
            error_document: false,
            start_focus: false,
            uncommitted_from: None,
        };
        lock_state()
            .tabs
            .insert(product_tab_id.clone(), make_tab(false));
        lock_state()
            .tabs
            .insert(standalone_tab_id.clone(), make_tab(true));
        assert!(set_active_browser_tab(&product_tab_id));

        let activated = browser_activate_tab(&standalone_tab_id).unwrap();

        assert_eq!(activated.tab_id, standalone_tab_id);
        assert_eq!(
            browser_current_tab().map(|tab| tab.tab_id),
            Some(product_tab_id.clone())
        );
        assert_eq!(
            browser_automation_current_tab().map(|tab| tab.tab_id),
            Some(standalone_tab_id.clone())
        );

        browser_activate_tab(&product_tab_id).unwrap();
        assert!(lock_automation_tab().is_none());
        let next_product_tab_id = generate_tab_id();
        lock_state()
            .tabs
            .insert(next_product_tab_id.clone(), make_tab(false));
        // Native shell opens select product tabs without an automation call.
        assert!(set_active_browser_tab(&next_product_tab_id));
        assert_eq!(
            browser_automation_current_tab().map(|tab| tab.tab_id),
            Some(next_product_tab_id.clone())
        );
        lock_state().tabs.remove(&next_product_tab_id);
        lock_state().tabs.remove(&standalone_tab_id);
        lock_state().tabs.remove(&product_tab_id);
        lock_active_tab().take();
        lock_automation_tab().take();
    }

    #[test]
    fn promoting_a_docked_tab_makes_it_the_active_product_tab() {
        let _turn = active_tab_test_lock();
        let docked_tab_id = generate_tab_id();
        let callback_tab_id = generate_tab_id();
        let ephemeral_tab_id = generate_tab_id();
        let make_tab = |url_callback: bool, data_mode| BrowserTabState {
            session_id: 7,
            created_order: next_browser_created_order(),
            create_token: 1,
            create_in_flight: false,
            pending_url: None,
            initial_url: Some("https://example.test/".to_string()),
            current_url: Some("https://example.test/next".to_string()),
            title: None,
            title_url: None,
            favicon_png: None,
            can_go_back: true,
            can_go_forward: false,
            discarded: false,
            data_mode,
            callback_surface: url_callback.then(|| "sign-in".into()),
            standalone: true,
            aside: false,
            owner_appid: Some("app.demo".to_string()),
            owner_session_id: Some(3),
            error_document: false,
            start_focus: false,
            uncommitted_from: None,
        };
        lock_state().tabs.insert(
            docked_tab_id.clone(),
            make_tab(false, WebViewDataMode::ProfileDefault),
        );
        lock_state().tabs.insert(
            callback_tab_id.clone(),
            make_tab(true, WebViewDataMode::ProfileDefault),
        );
        lock_state().tabs.insert(
            ephemeral_tab_id.clone(),
            make_tab(false, WebViewDataMode::Ephemeral),
        );

        promote_standalone_tab(&docked_tab_id).unwrap();

        assert!(!is_standalone_tab(&docked_tab_id));
        assert_eq!(
            browser_current_tab().map(|tab| tab.tab_id),
            Some(docked_tab_id.clone())
        );
        assert_eq!(
            browser_tabs()
                .into_iter()
                .find(|tab| tab.tab_id == docked_tab_id)
                .and_then(|tab| tab.current_url),
            Some("https://example.test/next".to_string())
        );
        assert!(promote_standalone_tab(&docked_tab_id).is_err());
        assert!(promote_standalone_tab(&callback_tab_id).is_err());
        assert!(is_standalone_tab(&callback_tab_id));
        assert!(promote_standalone_tab(&ephemeral_tab_id).is_err());
        assert!(is_standalone_tab(&ephemeral_tab_id));

        lock_state().tabs.remove(&docked_tab_id);
        lock_state().tabs.remove(&callback_tab_id);
        lock_state().tabs.remove(&ephemeral_tab_id);
        lock_active_tab().take();
    }

    #[test]
    fn demoting_a_main_tab_docks_it_and_promoting_brings_it_back() {
        let _turn = active_tab_test_lock();
        let tab_id = generate_tab_id();
        let callback_tab_id = generate_tab_id();
        let make_tab = |url_callback: bool| BrowserTabState {
            session_id: 7,
            created_order: next_browser_created_order(),
            create_token: 1,
            create_in_flight: false,
            pending_url: None,
            initial_url: Some("https://example.test/".to_string()),
            current_url: Some("https://example.test/next".to_string()),
            title: None,
            title_url: None,
            favicon_png: None,
            can_go_back: true,
            can_go_forward: false,
            discarded: false,
            data_mode: WebViewDataMode::ProfileDefault,
            callback_surface: url_callback.then(|| "sign-in".into()),
            standalone: false,
            aside: false,
            owner_appid: None,
            owner_session_id: None,
            error_document: false,
            start_focus: false,
            uncommitted_from: None,
        };
        lock_state().tabs.insert(tab_id.clone(), make_tab(false));
        lock_state()
            .tabs
            .insert(callback_tab_id.clone(), make_tab(true));
        *lock_active_tab() = Some(tab_id.clone());

        assert!(can_demote_tab_to_standalone(&tab_id));
        assert!(!can_demote_tab_to_standalone(&callback_tab_id));
        demote_tab_to_standalone(&tab_id, "app.shell", 4).unwrap();

        assert!(is_standalone_tab(&tab_id));
        assert_eq!(tab_owner_appid(&tab_id).as_deref(), Some("app.shell"));
        assert!(lock_active_tab().is_none());
        assert!(demote_tab_to_standalone(&tab_id, "app.shell", 4).is_err());
        assert!(demote_tab_to_standalone(&callback_tab_id, "app.shell", 4).is_err());
        assert!(!is_standalone_tab(&callback_tab_id));

        promote_standalone_tab(&tab_id).unwrap();
        assert!(!is_standalone_tab(&tab_id));

        lock_state().tabs.remove(&tab_id);
        lock_state().tabs.remove(&callback_tab_id);
        lock_active_tab().take();
    }
}
