use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::{
    WindowsShellAddressBarLayout, WindowsShellAuxiliaryItemLayout, WindowsShellAuxiliaryTabs,
    WindowsShellFooterActionLayout, WindowsShellHeaderActionLayout,
    WindowsShellNavigationBarLayout, WindowsShellSidebarActionSource, WindowsShellTabBarItemLayout,
    WindowsShellTabBarLayout, WindowsShellTabBarPosition, WindowsShellWindowLayout,
};
#[cfg(feature = "browser-runtime")]
use lingxia_browser::BrowserTabInfo;
#[cfg(feature = "browser-runtime")]
use lingxia_browser_shell::{
    BrowserAddressAction, BrowserAddressInputContext, BrowserAddressInputRequest,
    BrowserAddressInputTrigger, resolve_input,
};
use lingxia_error::Error;
use lingxia_platform::traits::app_runtime::{LxAppOpenMode, OpenUrlRequest, OpenUrlTarget};
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::ui::{ManagedSurfaceCompletion, ManagedSurfaceFuture};
use lingxia_shell::{
    MAX_HEADER_SIDEBAR_ACTIONS, ResolvedShellSidebarAction, ShellPin, ShellPinTarget,
    SidebarActionIntent, SidebarActionPlacement,
};
use lingxia_surface::{
    Edge, LayoutPresentationPlan, SizeClass, SlotKind, SurfaceIcon, SurfaceSwitcherItem,
    SurfaceSwitcherSnapshot, SwitcherContentKind, SwitcherForm,
};
use lingxia_webview::WebTag;
#[cfg(feature = "browser-runtime")]
use lingxia_webview::platform::windows::find_webview_handler;
#[cfg(feature = "browser-runtime")]
use lingxia_windows_contract::current_window_layout;
use lingxia_windows_contract::{
    WindowsAsidePanelEvent, WindowsChromeCommand, WindowsHostWindow, WindowsPanelPosition,
    WindowsWindowLayout, active_host_window_webtag_key, dispatch_windows_aside_panel_event,
    hide_host_panel, is_panel_visible, present_webview_in_active_group,
    restore_presented_group_main, set_webview_chrome_event_handler, set_webview_window_layout,
};
use lxapp::{LxApp, LxAppDelegate, LxAppStartupOptions, LxAppUiEventType};
#[cfg(feature = "browser-runtime")]
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

const DEFAULT_NAV_BAR_HEIGHT: i32 = 38;
/// Expanded sidebar width bounds, in 96-DPI units (the same as macOS).
const MIN_SIDEBAR_WIDTH: i32 = 148;
const MAX_SIDEBAR_WIDTH: i32 = 400;
/// Dragging the sidebar edge below this width collapses it to the icon rail
/// (and dragging a rail past it expands the sidebar), as on macOS.
const SIDEBAR_RAIL_THRESHOLD: i32 = 128;
/// The width of an in-progress edge drag, in 96-DPI units; the persisted
/// width takes over once the drag ends.
static SIDEBAR_DRAG_WIDTH: Mutex<Option<i32>> = Mutex::new(None);
/// Bottom tab bar height (icons + labels) outside a simulated phone, whose
/// host's bar comes from its device frame.
const BOTTOM_TABBAR_CONTENT_HEIGHT: i32 = 49;

/// How many times to retry presenting a freshly opened browser tab whose
/// WebView creation is still in flight, and the delay between attempts.
#[cfg(feature = "browser-runtime")]
const PRESENT_BROWSER_TAB_MAX_RETRY: u32 = 30;
#[cfg(feature = "browser-runtime")]
const PRESENT_BROWSER_TAB_RETRY_DELAY_MS: u64 = 100;
#[cfg(feature = "browser-runtime")]
const BROWSER_TAB_SYNC_DEBOUNCE_MS: u64 = 180;
#[cfg(feature = "browser-runtime")]
const BROWSER_FIRST_FRAME_GUARD_MS: u64 = 75;
#[cfg(feature = "browser-runtime")]
const BROWSER_TAB_MEMORY_SHARE: u64 = 4;
#[cfg(feature = "browser-runtime")]
const ESTIMATED_BROWSER_TAB_BYTES: u64 = 256 * 1024 * 1024;
#[cfg(feature = "browser-runtime")]
const MIN_LIVE_BROWSER_TABS: usize = 4;
#[cfg(feature = "browser-runtime")]
const MAX_LIVE_BROWSER_TABS: usize = 16;
#[cfg(feature = "browser-runtime")]
const DEFAULT_LIVE_BROWSER_TABS: usize = 8;

struct PresentationCompletion(Option<ManagedSurfaceCompletion>);

impl PresentationCompletion {
    fn finish(&mut self, result: Result<(), Error>) {
        if let Some(completion) = self.0.take() {
            completion(result);
        }
    }
}

impl Drop for PresentationCompletion {
    fn drop(&mut self) {
        self.finish(Err(Error::internal("platform callback dropped")));
    }
}

fn accept_managed_request(
    completion: ManagedSurfaceCompletion,
    start: impl FnOnce(ManagedSurfaceCompletion) -> bool,
    rejected: Error,
) -> bool {
    let completion = Arc::new(Mutex::new(PresentationCompletion(Some(completion))));
    let completion_for_result = completion.clone();
    let accepted = start(Box::new(move |result| {
        if let Ok(mut completion) = completion_for_result.lock() {
            completion.finish(result);
        }
    }));
    if !accepted && let Ok(mut completion) = completion.lock() {
        completion.finish(Err(rejected));
    }
    true
}

/// Panel ids whose lxapp open is still in flight, used to ignore repeated
/// footer action clicks until the open completes.
static PENDING_PANEL_OPENS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static PENDING_PANEL_COMPLETIONS: OnceLock<Mutex<HashMap<String, Vec<ManagedSurfaceCompletion>>>> =
    OnceLock::new();

/// The lxapp that owns the main shell window (set when the home app opens
/// and refreshed on every chrome event); browser tab-change notifications
/// re-sync this app's layout.
static SHELL_OWNER_APPID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
/// `None` means the runtime writer has not declared a list yet. `Some([])`
/// intentionally clears both sidebar action regions.
static RUNTIME_SIDEBAR_ACTIONS: OnceLock<Mutex<Option<Vec<ResolvedShellSidebarAction>>>> =
    OnceLock::new();
static RUNTIME_SHELL_PINS: OnceLock<Mutex<Vec<ShellPin>>> = OnceLock::new();

/// Browser tab currently presented over the main content card, if any.
static PRESENTED_BROWSER_TAB: OnceLock<Mutex<Option<String>>> = OnceLock::new();
/// One-shot intent published before an explicit lxapp main activation. The
/// layout plan itself intentionally does not encode browser-cover state, so
/// this distinguishes a user/API switch from unrelated adaptive commits.
static REQUESTED_LXAPP_MAIN_ACTIVATION: Mutex<RequestedMain> = Mutex::new(RequestedMain(None));

/// The lxapp main asked for until it is shown, and whether that brings the window in front.
struct RequestedMain(Option<(String, bool)>);

impl RequestedMain {
    fn ask(&mut self, appid: &str, raises: bool) {
        // Opened again before its page shows, it still owes the raise of the first open.
        let raises = raises || self.take_raise(appid);
        self.0 = Some((appid.to_string(), raises));
    }

    /// Whether `appid`, on screen already, brings the window in front. No show may follow, so
    /// nothing is left to raise it later.
    fn take_raise(&mut self, appid: &str) -> bool {
        self.0
            .as_mut()
            .filter(|(asked, _)| asked == appid)
            .is_some_and(|(_, raises)| std::mem::take(raises))
    }

    /// The ask for `appid`, now that it is shown.
    fn take(&mut self, appid: &str) -> Option<bool> {
        self.0
            .take_if(|(asked, _)| asked == appid)
            .map(|(_, raises)| raises)
    }

    fn keep_only(&mut self, appid: Option<&str>) {
        self.0.take_if(|(asked, _)| Some(asked.as_str()) != appid);
    }
}

/// LxApp group that was expanded under the presented browser tab. Browser
/// selection must not silently replace/collapse that navigation group.
static PRESENTED_BROWSER_GROUP_APPID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
#[cfg(feature = "terminal-runtime")]
static PRESENTED_NATIVE_MAIN: OnceLock<Mutex<Option<WebTag>>> = OnceLock::new();
#[cfg(feature = "terminal-runtime")]
static NEXT_SHELL_TERMINAL_WORKSPACE_KEY: AtomicU64 = AtomicU64::new(1);
#[cfg(feature = "browser-runtime")]
static SUPPRESSED_BROWSER_TAB_SYNCS: OnceLock<Mutex<u32>> = OnceLock::new();
#[cfg(feature = "browser-runtime")]
static BROWSER_TAB_SYNC_EPOCH: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "browser-runtime")]
static BROWSER_PRESENT_EPOCH: AtomicU64 = AtomicU64::new(0);
/// The browser presentation in flight and the requests for its tab that joined it.
#[cfg(feature = "browser-runtime")]
struct BrowserPresentation {
    epoch: u64,
    tab_id: String,
    surface_id: Option<String>,
    joined: Vec<PresentationCompletion>,
}
#[cfg(feature = "browser-runtime")]
static BROWSER_PRESENTATION: Mutex<Option<BrowserPresentation>> = Mutex::new(None);
#[cfg(feature = "browser-runtime")]
static SELF_BROWSER_HOST: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "browser-runtime")]
static SELF_BROWSER_ROOT_TAB: OnceLock<Mutex<Option<String>>> = OnceLock::new();
#[cfg(feature = "browser-runtime")]
static DECLARED_BROWSER_TABS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
#[cfg(feature = "browser-runtime")]
static BROWSER_TAB_MEMORY_STATE: OnceLock<Mutex<BrowserTabMemoryState>> = OnceLock::new();
#[cfg(feature = "browser-runtime")]
static LIVE_BROWSER_TAB_LIMIT: OnceLock<usize> = OnceLock::new();
static DEFAULT_TABBAR_POSITION: OnceLock<Mutex<WindowsShellTabBarPosition>> = OnceLock::new();
static TABBAR_POSITION_OVERRIDES: OnceLock<Mutex<HashMap<String, WindowsShellTabBarPosition>>> =
    OnceLock::new();
/// The main-area rows the sidebar last laid out, in order: the close family
/// of any row counts them all.
static MAIN_AREA_ROWS: OnceLock<Mutex<Vec<MainAreaRow>>> = OnceLock::new();

#[derive(Debug, Clone)]
struct MainAreaRow {
    /// Sidebar row id (`AUX_SURFACE_PREFIX`, `AUX_LXAPP_PREFIX`, or a
    /// browser tab id).
    row_id: String,
    closable: bool,
}

impl MainAreaRow {
    /// The id the core menus know the row by: a surface id for a graph main,
    /// the tab id for a browser tab.
    fn menu_id(&self) -> &str {
        auxiliary_surface_id(&self.row_id).unwrap_or(&self.row_id)
    }
}

#[cfg(feature = "browser-runtime")]
#[derive(Default)]
struct BrowserTabMemoryState {
    /// Activation order, least-recently-used first.
    recency: Vec<String>,
    /// Tabs whose WebView has been destroyed while their sidebar row remains.
    discarded: HashSet<String>,
}

const AUX_LXAPP_PREFIX: &str = "lxapp:";
const AUX_PINNED_LXAPP_PREFIX: &str = "pin:lxapp:";
const AUX_SITE_PIN_PREFIX: &str = "site:";
const AUX_SURFACE_PREFIX: &str = "surface:";
const SHELL_TERMINAL_SURFACE_ID: &str = "shell:terminal";

#[derive(Debug, Clone)]
// The type is referenced by the no-browser stubs (empty collections), but its
// fields are only read by the browser-runtime tab plumbing.
#[cfg_attr(not(feature = "browser-runtime"), allow(dead_code))]
struct BrowserTabSummary {
    tab_id: String,
    path: String,
    session_id: u64,
    title: Option<String>,
    current_url: Option<String>,
    favicon_png: Option<Arc<Vec<u8>>>,
    can_go_back: bool,
    can_go_forward: bool,
}

fn browser_runtime_enabled() -> bool {
    cfg!(feature = "browser-runtime")
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MainWorkspaceAddTarget {
    Browser,
    Terminal { declaration_id: String },
}

fn main_workspace_add_target(switcher: &SurfaceSwitcherSnapshot) -> Option<MainWorkspaceAddTarget> {
    main_workspace_add_target_for_capabilities(
        switcher,
        browser_runtime_enabled(),
        cfg!(feature = "terminal-runtime") && lingxia_host_config::terminal_enabled(),
    )
}

fn main_workspace_add_target_for_capabilities(
    switcher: &SurfaceSwitcherSnapshot,
    browser_enabled: bool,
    terminal_enabled: bool,
) -> Option<MainWorkspaceAddTarget> {
    let active = switcher.active_surface_id.as_deref().and_then(|active_id| {
        switcher
            .items
            .iter()
            .find(|item| item.surface_id == active_id)
    });
    if terminal_enabled
        && active.is_some_and(|item| {
            matches!(
                &item.content,
                SwitcherContentKind::Native { capability } if capability == "terminal"
            )
        })
        && let Some(declaration_id) = switcher.root_surface_id.as_deref().filter(|root_id| {
            switcher.items.iter().any(|item| {
                item.surface_id == *root_id
                    && matches!(
                        &item.content,
                        SwitcherContentKind::Native { capability } if capability == "terminal"
                    )
            })
        })
    {
        return Some(MainWorkspaceAddTarget::Terminal {
            declaration_id: declaration_id.to_string(),
        });
    }
    browser_enabled.then_some(MainWorkspaceAddTarget::Browser)
}

#[cfg(feature = "browser-runtime")]
fn browser_tab_summary_from_info(info: BrowserTabInfo) -> BrowserTabSummary {
    let favicon_png = lingxia_browser::tab_favicon(&info.tab_id);
    BrowserTabSummary {
        tab_id: info.tab_id,
        path: info.path,
        session_id: info.session_id,
        title: info.title,
        current_url: info.current_url,
        favicon_png,
        can_go_back: info.can_go_back,
        can_go_forward: info.can_go_forward,
    }
}

/// The web UI's start page, shown over the presented tab while that tab is at its start.
#[cfg(feature = "browser-runtime")]
#[derive(Clone)]
struct StartPage {
    appid: String,
    page_instance_id: String,
    webtag: String,
    icon_path: String,
}

#[cfg(feature = "browser-runtime")]
struct StartPageState {
    page: Option<StartPage>,
    /// Since when a tab at its start has waited for the page's view.
    waiting: Option<std::time::Instant>,
    /// The tab that fell back to its blank page; it keeps it until it is presented anew.
    gave_up: Option<String>,
    /// The fallback was logged; a new instance logs again.
    logged: bool,
    retry_pending: bool,
}

#[cfg(feature = "browser-runtime")]
static START_PAGE: Mutex<StartPageState> = Mutex::new(StartPageState {
    page: None,
    waiting: None,
    gave_up: None,
    logged: false,
    retry_pending: false,
});

/// How long a start page's view may take to appear before the tab falls back.
#[cfg(feature = "browser-runtime")]
const START_VIEW_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

#[cfg(feature = "browser-runtime")]
fn start_page_state() -> std::sync::MutexGuard<'static, StartPageState> {
    START_PAGE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `tab_id` shows its blank page for this presentation.
#[cfg(feature = "browser-runtime")]
fn give_up_start_page(state: &mut StartPageState, tab_id: &str, why: &str) {
    state.gave_up = Some(tab_id.to_string());
    state.waiting = None;
    if !std::mem::replace(&mut state.logged, true) {
        log::warn!("a tab at its start shows a blank page: {why}");
    }
}

/// The live start page: made on first use, and again once the web UI's session restarted,
/// which leaves the old instance dead. None when its entry page is not a GPU page.
#[cfg(feature = "browser-runtime")]
fn live_start_page() -> Result<Option<StartPage>, String> {
    let held = start_page_state().page.clone();
    if let Some(page) = held {
        if lingxia::windows::browser_start_page_alive(&page.appid, &page.page_instance_id) {
            return Ok(Some(page));
        }
        {
            let mut state = start_page_state();
            if state
                .page
                .as_ref()
                .is_some_and(|held| held.page_instance_id == page.page_instance_id)
            {
                state.page = None;
                state.waiting = None;
            }
        }
        let _ = lxapp::dispose_page_instance_by_id(
            &page.page_instance_id,
            lxapp::CloseReason::Programmatic,
        );
    }
    match lingxia::windows::create_browser_start_page() {
        Ok(Some(page)) => {
            let page = StartPage {
                appid: page.appid,
                page_instance_id: page.page_instance_id,
                webtag: page.webtag,
                icon_path: page.icon_path,
            };
            let mut state = start_page_state();
            state.logged = false;
            state.page = Some(page.clone());
            Ok(Some(page))
        }
        Ok(None) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

/// The start page's title and icon for a tab at its start.
#[cfg(feature = "browser-runtime")]
fn start_page_label(tab: &BrowserTabSummary) -> Option<(String, String)> {
    if !lingxia::windows::browser_tab_at_start(&tab.tab_id) {
        return None;
    }
    let page = start_page_state().page.clone()?;
    let title = lingxia::windows::browser_start_page_title(&page.appid, &page.page_instance_id)
        .filter(|title| !title.trim().is_empty())?;
    Some((title, page.icon_path))
}

/// Level-triggered from every layout pass: the start page stands in for the presented tab
/// while that tab is at its start, and parks otherwise.
#[cfg(feature = "browser-runtime")]
fn start_page_stand_in(main_key: &str) -> Option<(String, bool)> {
    let tab_id = presented_browser_tab()?;
    let tab = browser_tab_summary(&tab_id)?;
    let main = WebTag::new(
        lingxia_browser::BUILTIN_BROWSER_APPID,
        &tab.path,
        Some(tab.session_id),
    );
    if main.key() != main_key {
        return None;
    }
    if !lingxia::windows::browser_tab_at_start(&tab_id) {
        start_page_state().gave_up = None;
        return None;
    }
    {
        let mut state = start_page_state();
        match &state.gave_up {
            Some(gave_up) if *gave_up == tab_id => return None,
            Some(_) => state.gave_up = None,
            None => {}
        }
    }
    let page = match live_start_page() {
        Ok(page) => page?,
        Err(err) => {
            give_up_start_page(&mut start_page_state(), &tab_id, &err);
            return None;
        }
    };
    if find_webview_handler(&WebTag::from(page.webtag.as_str())).is_none() {
        await_start_view(&tab_id);
        return None;
    }
    start_page_state().waiting = None;
    Some((
        page.webtag,
        lingxia::windows::take_browser_start_focus(&tab_id),
    ))
}

/// The view comes with the page's thread; the blank WebView shows until then, and for this
/// presentation past the wait.
#[cfg(feature = "browser-runtime")]
fn await_start_view(tab_id: &str) {
    let mut state = start_page_state();
    let waiting = *state.waiting.get_or_insert_with(std::time::Instant::now);
    if waiting.elapsed() > START_VIEW_WAIT {
        give_up_start_page(
            &mut state,
            tab_id,
            &format!("the start page has no view after {START_VIEW_WAIT:?}"),
        );
        return;
    }
    if std::mem::replace(&mut state.retry_pending, true) {
        return;
    }
    drop(state);
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        start_page_state().retry_pending = false;
        crate::window_host::sync_active_host_layout();
    });
}

#[cfg(feature = "browser-runtime")]
pub(crate) fn install_start_page() {
    crate::window_host::set_main_stand_in(start_page_stand_in);
}

#[cfg(feature = "browser-runtime")]
fn browser_tabs() -> Vec<BrowserTabSummary> {
    lingxia_browser::tabs()
        .into_iter()
        // Standalone tabs (docked aside panels) are independent of the main
        // tab model; the sidebar lists only main-area browser tabs.
        .filter(|tab| !lingxia_browser::tab_is_standalone(&tab.tab_id))
        .map(browser_tab_summary_from_info)
        .collect()
}

/// No browser engine → no browser tabs in the shell.
#[cfg(not(feature = "browser-runtime"))]
fn browser_tabs() -> Vec<BrowserTabSummary> {
    Vec::new()
}

#[cfg(feature = "browser-runtime")]
fn browser_tab_summary(tab_id: &str) -> Option<BrowserTabSummary> {
    lingxia_browser::tabs()
        .into_iter()
        .find(|tab| tab.tab_id == tab_id)
        .map(browser_tab_summary_from_info)
}

#[cfg(not(feature = "browser-runtime"))]
fn browser_tab_summary(_tab_id: &str) -> Option<BrowserTabSummary> {
    None
}

#[cfg(feature = "browser-runtime")]
fn live_browser_tab_limit_for_memory(total_physical_bytes: u64) -> usize {
    ((total_physical_bytes / BROWSER_TAB_MEMORY_SHARE) / ESTIMATED_BROWSER_TAB_BYTES)
        .try_into()
        .unwrap_or(usize::MAX)
        .clamp(MIN_LIVE_BROWSER_TABS, MAX_LIVE_BROWSER_TABS)
}

#[cfg(feature = "browser-runtime")]
fn live_browser_tab_limit() -> usize {
    *LIVE_BROWSER_TAB_LIMIT.get_or_init(|| {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: `status` has the required size in `dwLength` and remains
        // valid for the duration of the synchronous Win32 call.
        unsafe { GlobalMemoryStatusEx(&mut status) }
            .map(|()| live_browser_tab_limit_for_memory(status.ullTotalPhys))
            .unwrap_or(DEFAULT_LIVE_BROWSER_TABS)
    })
}

#[cfg(feature = "browser-runtime")]
fn touch_browser_tab_recency(recency: &mut Vec<String>, tab_id: &str) {
    recency.retain(|candidate| candidate != tab_id);
    recency.push(tab_id.to_string());
}

#[cfg(feature = "browser-runtime")]
fn record_browser_tab_recency(tab_id: &str) {
    if let Ok(mut state) = BROWSER_TAB_MEMORY_STATE
        .get_or_init(|| Mutex::new(BrowserTabMemoryState::default()))
        .lock()
    {
        touch_browser_tab_recency(&mut state.recency, tab_id);
    }
}

#[cfg(feature = "browser-runtime")]
fn browser_tab_discard_candidates(
    live_tab_ids: &HashSet<String>,
    recency: &[String],
    discarded: &HashSet<String>,
    protected: &HashSet<String>,
    limit: usize,
) -> Vec<String> {
    let live_count = live_tab_ids
        .iter()
        .filter(|tab_id| !discarded.contains(*tab_id))
        .count();
    let excess = live_count.saturating_sub(limit);
    recency
        .iter()
        .filter(|tab_id| {
            live_tab_ids.contains(*tab_id)
                && !discarded.contains(*tab_id)
                && !protected.contains(*tab_id)
        })
        .take(excess)
        .cloned()
        .collect()
}

/// Keeps only a memory-scaled number of browser WebViews alive. Older
/// background tabs retain their metadata/sidebar entry and are recreated when
/// presented again.
#[cfg(feature = "browser-runtime")]
fn enforce_browser_tab_memory_limit(recent_tab_id: Option<&str>) {
    let tabs = browser_tabs();
    let ordered_tab_ids: Vec<String> = tabs.into_iter().map(|tab| tab.tab_id).collect();
    let live_tab_ids: HashSet<String> = ordered_tab_ids.iter().cloned().collect();
    let mut protected = HashSet::new();
    if let Some(tab_id) = lingxia_browser::current_tab().map(|tab| tab.tab_id) {
        protected.insert(tab_id);
    }
    if let Some(tab_id) = presented_browser_tab() {
        protected.insert(tab_id);
    }
    if let Some(tab_id) = recent_tab_id {
        protected.insert(tab_id.to_string());
    }

    let candidates = {
        let state =
            BROWSER_TAB_MEMORY_STATE.get_or_init(|| Mutex::new(BrowserTabMemoryState::default()));
        let Ok(mut state) = state.lock() else {
            return;
        };
        state.recency.retain(|tab_id| live_tab_ids.contains(tab_id));
        state
            .discarded
            .retain(|tab_id| live_tab_ids.contains(tab_id));
        // Normally every tab was already observed by the raw tabs-changed
        // callback. The ordered snapshot is only a deterministic bootstrap
        // fallback for tabs that predated handler installation.
        for tab_id in &ordered_tab_ids {
            if !state.recency.contains(tab_id) {
                state.recency.push(tab_id.clone());
            }
        }
        if let Some(tab_id) = recent_tab_id.filter(|tab_id| live_tab_ids.contains(*tab_id)) {
            touch_browser_tab_recency(&mut state.recency, tab_id);
        }
        browser_tab_discard_candidates(
            &live_tab_ids,
            &state.recency,
            &state.discarded,
            &protected,
            live_browser_tab_limit(),
        )
    };

    for tab_id in candidates {
        match lingxia_browser::discard(&tab_id) {
            Ok(()) => {
                if let Ok(mut state) = BROWSER_TAB_MEMORY_STATE
                    .get_or_init(|| Mutex::new(BrowserTabMemoryState::default()))
                    .lock()
                {
                    state.discarded.insert(tab_id);
                }
            }
            Err(err) => log::warn!("failed to discard background browser tab {tab_id}: {err}"),
        }
    }
}

#[cfg(feature = "browser-runtime")]
fn reactivate_browser_tab_if_needed(tab_id: &str) -> lingxia::Result<()> {
    lingxia_browser::reactivate(tab_id)?;
    if let Ok(mut state) = BROWSER_TAB_MEMORY_STATE
        .get_or_init(|| Mutex::new(BrowserTabMemoryState::default()))
        .lock()
    {
        state.discarded.remove(tab_id);
    }
    enforce_browser_tab_memory_limit(Some(tab_id));
    Ok(())
}

// Browser-tab navigation, stubbed to no-ops without the browser engine so the
// shell chrome's nav commands compile (they can never fire without a tab).
#[cfg(feature = "browser-runtime")]
fn browser_go_back(tab_id: &str) {
    if let Err(err) = lingxia_browser::go_back(tab_id) {
        log::warn!("browser back failed for tab {tab_id}: {err}");
    }
}

#[cfg(feature = "browser-runtime")]
fn browser_go_forward(tab_id: &str) {
    if let Err(err) = lingxia_browser::go_forward(tab_id) {
        log::warn!("browser forward failed for tab {tab_id}: {err}");
    }
}

#[cfg(feature = "browser-runtime")]
fn browser_reload(tab_id: &str) {
    if let Err(err) = lingxia_browser::reload(tab_id) {
        log::warn!("browser reload failed for tab {tab_id}: {err}");
    }
}

#[cfg(not(feature = "browser-runtime"))]
fn browser_go_back(_tab_id: &str) {}
#[cfg(not(feature = "browser-runtime"))]
fn browser_go_forward(_tab_id: &str) {}
#[cfg(not(feature = "browser-runtime"))]
fn browser_reload(_tab_id: &str) {}

/// The built-in browser lxapp id is excluded from the sidebar's open-lxapp
/// list. Without the browser engine there is no such id.
#[cfg(feature = "browser-runtime")]
fn is_builtin_browser_appid(appid: &str) -> bool {
    appid == lingxia_browser::BUILTIN_BROWSER_APPID
}

#[cfg(not(feature = "browser-runtime"))]
fn is_builtin_browser_appid(_appid: &str) -> bool {
    false
}

#[cfg(feature = "browser-runtime")]
fn navigate_browser_tab(tab_id: &str, url: &str) -> lingxia::Result<()> {
    lingxia_browser::open(url, Some(tab_id)).map(|_| ())
}

mod chrome_command {
    pub(super) const TAB_BAR_CLICK: &str = "tabbar.click";
    pub(super) const TAB_BAR_MORE_CLICK: &str = "tabbar.more.click";
    pub(super) const FOOTER_ACTION_CLICK: &str = "sidebar-footer-action.click";
    pub(super) const STATIC_SETTINGS_CLICK: &str = "static-settings.click";
    pub(super) const NAVIGATION_BACK: &str = "navigation.back";
    pub(super) const NAVIGATION_HOME: &str = "navigation.home";
    pub(super) const NAVIGATION_REFRESH: &str = "navigation.refresh";
    pub(super) const BROWSER_NEW_TAB: &str = "browser.new-tab";
    pub(super) const MAIN_WORKSPACE_ADD: &str = "main-workspace.add";
    pub(super) const BROWSER_TAB_CLICK: &str = "browser.tab.click";
    pub(super) const BROWSER_TAB_CLOSE: &str = "browser.tab.close";
    pub(super) const SIDEBAR_AUXILIARY_CONTEXT_MENU: &str = "sidebar.auxiliary.context-menu";
    pub(super) const BROWSER_PANEL_CLOSE: &str = "browser-panel.close";
    pub(super) const BROWSER_PANEL_NAV_BACK: &str = "browser-panel.nav.back";
    pub(super) const BROWSER_PANEL_NAV_FORWARD: &str = "browser-panel.nav.forward";
    pub(super) const BROWSER_PANEL_NAV_RELOAD: &str = "browser-panel.nav.reload";
    pub(super) const ASIDE_PANEL_TAB_CLICK: &str = "aside-panel.tab.click";
    pub(super) const ASIDE_PANEL_TAB_CLOSE: &str = "aside-panel.tab.close";
    pub(super) const ASIDE_PANEL_TAB_MENU: &str = "aside-panel.tab.menu";
    pub(super) const ASIDE_PANEL_TAB_OVERFLOW: &str = "aside-panel.tab.overflow";
    pub(super) const ASIDE_PANEL_COLLAPSE: &str = "aside-panel.collapse";
    pub(super) const ASIDE_PANEL_MAXIMIZE: &str = "aside-panel.maximize";
    pub(super) const ASIDE_PANEL_NAV_BACK: &str = "aside-panel.nav.back";
    pub(super) const ASIDE_PANEL_NAV_HOME: &str = "aside-panel.nav.home";
    pub(super) const ASIDE_PANEL_NAV_REFRESH: &str = "aside-panel.nav.refresh";
    pub(super) const ASIDE_PANEL_RESTORE: &str = "aside-panel.restore";
    pub(super) const ASIDE_PANEL_TABBAR_CLICK: &str = "aside-panel.tabbar.click";
    pub(super) const ASIDE_PANEL_TABBAR_MENU: &str = "aside-panel.tabbar.menu";
    pub(super) const ASIDE_PANEL_NAV_FORWARD: &str = "aside-panel.nav.forward";
    pub(super) const ASIDE_PANEL_NAV_RELOAD: &str = "aside-panel.nav.reload";
    pub(super) const NATIVE_PANEL_TAB_CLICK: &str = "native-panel.tab.click";
    pub(super) const NATIVE_PANEL_TAB_CLOSE: &str = "native-panel.tab.close";
    pub(super) const NATIVE_PANEL_NEW_TAB: &str = "native-panel.new-tab";
    pub(super) const NATIVE_PANEL_MAXIMIZE: &str = "native-panel.maximize";
    pub(super) const NATIVE_PANEL_TAB_RENAME: &str = "native-panel.tab.rename";
    pub(super) const NATIVE_PANEL_RIGHT_CLICK: &str = "native-panel.right-click";
    pub(super) const NATIVE_PANEL_PANE_FOCUS: &str = "native-panel.pane-focus";
    pub(super) const BROWSER_TABS_CYCLE: &str = "browser.tabs.cycle";
    pub(super) const BROWSER_NAV_BACK: &str = "browser.nav.back";
    pub(super) const BROWSER_NAV_FORWARD: &str = "browser.nav.forward";
    pub(super) const BROWSER_NAV_RELOAD: &str = "browser.nav.reload";
    pub(super) const BROWSER_ADDRESS_BAR: &str = "browser.address-bar";
    pub(super) const BROWSER_ADDRESS_ACTION: &str = "browser.address-action";
    pub(super) const BROWSER_PIN_TOGGLE: &str = "browser.pin.toggle";
    pub(super) const BROWSER_PAGE_MENU: &str = "browser.page-menu";
    pub(super) const BROWSER_CLOSE: &str = "browser.close";
    pub(super) const SIDEBAR_TOGGLE: &str = "sidebar.toggle";
    pub(super) const SIDEBAR_GROUP_TOGGLE: &str = "sidebar.group.toggle";
    pub(super) const SIDEBAR_ACTION: &str = "sidebar.action";
    pub(super) const SIDEBAR_SCROLL: &str = "sidebar.scroll";
    pub(super) const FOOTER_ACTION_SCROLL: &str = "sidebar-footer-action.scroll";
    pub(super) const APP_MENU_CLICK: &str = "app-menu.click";
}

/// Per-group (per shell-owner lxapp) sidebar UI state, kept for the
/// session: whole-sidebar collapse and the lxapp items-group collapse.
#[derive(Debug, Clone, Copy, Default)]
struct SidebarUiState {
    /// Sidebar fully hidden.
    collapsed: bool,
    /// Sidebar shown as an icon-only rail (the macOS first-collapse state).
    icon_rail: bool,
    /// Explicit reveal while the 820 DIP budget would otherwise cap the
    /// sidebar at an icon rail. Reset on the next size-class crossing.
    rail_overridden: bool,
    items_collapsed: bool,
    main_scroll_offset: i32,
    footer_action_scroll_row: usize,
    /// Whether `icon_rail` has been filled in from the persisted choice yet.
    /// Startup touches this state before the shell store exists, so the entry
    /// can outlive its own seeding and must say so rather than look settled.
    seeded: bool,
}

static SIDEBAR_UI_STATE: OnceLock<Mutex<HashMap<String, SidebarUiState>>> = OnceLock::new();

/// The group's live state, seeded from what the user last settled on.
///
/// Only their own rail choice is restored; `rail_overridden` and the scroll
/// offsets are per-session, and the adaptive rail is re-derived from the window
/// every launch. Startup writes to this state before the shell store is open —
/// the size-class reset among others — so an entry can exist before it can be
/// seeded, and seeding is retried until the store answers rather than keyed on
/// the entry merely existing.
fn seeded_sidebar_ui_state<'a>(
    state: &'a mut HashMap<String, SidebarUiState>,
    group: &str,
) -> &'a mut SidebarUiState {
    let entry = state.entry(group.to_string()).or_default();
    if !entry.seeded
        && let Ok(manager) = lingxia_shell::manager()
    {
        entry.icon_rail = manager.sidebar_chrome().rail();
        entry.seeded = true;
    }
    entry
}

fn sidebar_ui_state(group: &str) -> SidebarUiState {
    let state = SIDEBAR_UI_STATE.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut state) = state.lock() else {
        return SidebarUiState::default();
    };
    *seeded_sidebar_ui_state(&mut state, group)
}

/// Write down the user's own sidebar choice, never the adaptive projection.
fn persist_sidebar_chrome(rail: bool) {
    let expanded_width = lingxia_shell::sidebar_chrome().expanded_width;
    if let Err(error) = lingxia_shell::set_sidebar_chrome(
        lingxia_shell::SidebarChrome::with_expanded(!rail, expanded_width),
    ) {
        log::warn!("could not persist the sidebar mode: {error}");
    }
}

/// The persisted width is a 96-DPI value; the layout it feeds is physical.
/// An edge drag in progress overrides it until it ends.
fn persisted_expanded_sidebar_width() -> i32 {
    let dragging = SIDEBAR_DRAG_WIDTH.lock().ok().and_then(|width| *width);
    let logical =
        dragging.unwrap_or_else(|| lingxia_shell::sidebar_chrome().expanded_width.round() as i32);
    crate::dpi::px(logical.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH))
}

/// The user drags the sidebar's inner edge: `width` is the proposed column
/// width in physical pixels. While the drag runs the layout follows it live,
/// showing the icon rail below the threshold so the expanded layout never
/// renders squished; on release the width (or the rail) is the user's own
/// choice and is persisted, like a macOS sidebar drag.
pub(crate) fn set_sidebar_drag_width(width: i32, done: bool) {
    let Some(group) = preferred_sidebar_group_appid(
        shell_owner_appid(),
        presented_browser_group_appid(),
        active_main_lxapp_id(),
    ) else {
        return;
    };
    let logical = (f64::from(width) / crate::dpi::chrome_scale()).round() as i32;
    let rail = logical < SIDEBAR_RAIL_THRESHOLD;
    let clamped = logical.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
    update_sidebar_ui_state(&group, |state| {
        state.collapsed = false;
        state.rail_overridden = true;
        state.icon_rail = rail;
        state.seeded = true;
    });
    if let Ok(mut dragging) = SIDEBAR_DRAG_WIDTH.lock() {
        *dragging = (!done).then_some(clamped);
    }
    if done {
        // A rail keeps the last expanded width for the next expand.
        let expanded_width = if rail {
            lingxia_shell::sidebar_chrome().expanded_width
        } else {
            f64::from(clamped)
        };
        if let Err(error) = lingxia_shell::set_sidebar_chrome(
            lingxia_shell::SidebarChrome::with_expanded(!rail, expanded_width),
        ) {
            log::warn!("could not persist the sidebar width: {error}");
        }
    }
    sync_shell_layout(&group);
}

/// A drag that lost capture: the layout returns to `origin_width` (physical
/// pixels) without persisting it.
pub(crate) fn cancel_sidebar_drag(origin_width: i32) {
    set_sidebar_drag_width(origin_width, false);
    if let Ok(mut dragging) = SIDEBAR_DRAG_WIDTH.lock() {
        *dragging = None;
    }
}

/// Whole-sidebar state (rail, scroll) is read from the shell owner, not the
/// guest whose `group_id` the chrome command carries.
fn sidebar_owner_group(group: &str) -> String {
    shell_owner_appid()
        .filter(|owner| lxapp::try_get(owner).is_some())
        .unwrap_or_else(|| group.to_string())
}

fn update_sidebar_ui_state(group: &str, update: impl FnOnce(&mut SidebarUiState)) {
    let state = SIDEBAR_UI_STATE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut state) = state.lock() {
        update(seeded_sidebar_ui_state(&mut state, group));
    }
}

fn pending_panel_opens() -> std::sync::MutexGuard<'static, HashSet<String>> {
    PENDING_PANEL_OPENS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        // The pending set has no invariants that poisoning can break.
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn set_shell_owner_appid(appid: &str) {
    let slot = SHELL_OWNER_APPID.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(appid.to_string());
    }
}

pub(crate) fn set_shell_owner_app_id(appid: &str) {
    set_shell_owner_appid(appid);
}

fn is_shell_owner_appid(appid: &str) -> bool {
    shell_owner_appid()
        .as_deref()
        .map(|owner| owner == appid)
        .unwrap_or(false)
}

pub(crate) fn open_home_app_with_target(
    appid: &str,
    page: Option<&str>,
    query: Option<&serde_json::Value>,
) -> Result<(), String> {
    let options = LxAppStartupOptions::for_page(page, query)?.start_only();
    let previous = shell_owner_appid();
    set_shell_owner_appid(appid);
    #[cfg(feature = "terminal-runtime")]
    if lingxia_host_config::terminal_enabled() {
        super::terminal_panel::ensure_configuration_loaded();
    }
    let app = lxapp::open_lxapp(appid, options).map_err(|err| {
        // The shell stays with the lxapp that runs.
        if let Some(previous) = previous {
            set_shell_owner_appid(&previous);
        }
        err.to_string()
    })?;
    // A restarted lxapp cannot reuse browser WebViews attached to its previous
    // session. Persistent pins remain in the bookmark store and reopen cleanly.
    // If the presented tab is among the pruned, the tabs-changed handler drops
    // the stale presentation and restores the main webview.
    #[cfg(feature = "browser-runtime")]
    let _ = lingxia_browser::prune_stale_owner_tabs(&app.appid, app.session_id());
    #[cfg(not(feature = "browser-runtime"))]
    let _ = app;
    Ok(())
}

/// Opens the browser as the host's primary self-managed content. Unlike a URL
/// surface, this uses the existing browser tab model and its editable chrome.
#[cfg(feature = "browser-runtime")]
pub(crate) fn open_self_browser(url: &str) -> Result<(), String> {
    SELF_BROWSER_HOST.store(true, Ordering::Release);
    let tab_id = match lingxia_browser::open(url, None) {
        Ok(tab_id) => tab_id,
        Err(error) => {
            SELF_BROWSER_HOST.store(false, Ordering::Release);
            return Err(error.to_string());
        }
    };
    let Some(browser) = lxapp::try_get(lingxia_browser::BUILTIN_BROWSER_APPID) else {
        SELF_BROWSER_HOST.store(false, Ordering::Release);
        return Err("built-in browser runtime is not ready".to_string());
    };
    if let Ok(mut root) = SELF_BROWSER_ROOT_TAB
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *root = Some(tab_id.clone());
    }
    set_shell_owner_appid(&browser.appid);
    present_browser_tab_when_ready(&browser.appid, tab_id);
    Ok(())
}

#[cfg(not(feature = "browser-runtime"))]
pub(crate) fn open_self_browser(_url: &str) -> Result<(), String> {
    Err("managed self browser is not enabled in this host".to_string())
}

#[cfg(feature = "browser-runtime")]
fn declared_browser_tab(surface_id: &str) -> Option<String> {
    DECLARED_BROWSER_TABS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|tabs| tabs.get(surface_id).cloned())
}

/// Opens a declared browser main while the home lxapp remains the shell owner.
#[cfg(feature = "browser-runtime")]
pub(crate) fn open_declared_browser(
    owner_appid: &str,
    surface_id: &str,
    url: &str,
    completion: Option<ManagedSurfaceCompletion>,
) -> Result<(), String> {
    let mut completion = completion;
    SELF_BROWSER_HOST.store(false, Ordering::Release);
    set_shell_owner_appid(owner_appid);
    let owner = lxapp::try_get(owner_appid)
        .ok_or_else(|| format!("home control lxapp is not active: {owner_appid}"))?;
    let existing =
        declared_browser_tab(surface_id).filter(|tab_id| browser_tab_summary(tab_id).is_some());
    if let Some(tab_id) = existing {
        let _ = lingxia_browser::activate(&tab_id);
        present_declared_browser_tab_when_ready(
            owner_appid,
            surface_id,
            tab_id,
            false,
            completion.take(),
        );
        return Ok(());
    }
    let tab_id = lingxia_browser::open_declared_main(owner_appid, owner.session_id(), url, None)
        .map_err(|error| error.to_string())?;
    if let Ok(mut tabs) = DECLARED_BROWSER_TABS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        tabs.insert(surface_id.to_string(), tab_id.clone());
    }
    present_declared_browser_tab_when_ready(
        owner_appid,
        surface_id,
        tab_id,
        url == "about:blank",
        completion.take(),
    );
    Ok(())
}

#[cfg(feature = "terminal-runtime")]
pub(crate) fn open_declared_terminal(owner_appid: &str, surface_id: &str) -> Result<(), String> {
    set_shell_owner_appid(owner_appid);
    let owner = lxapp::try_get(owner_appid)
        .ok_or_else(|| format!("home control lxapp is not active: {owner_appid}"))?;
    let layout = content_agnostic_window_layout(&owner);
    let webtag = WebTag::new(owner_appid, &format!("__native_main/{surface_id}"), None);
    // Seed the complete terminal layout before revealing the native-only host.
    // Showing the HWND first exposes an empty workspace until the panel is
    // registered and maximized on the following statements.
    super::terminal_panel::open_windows_terminal_panel(
        surface_id,
        &lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalTitle),
        WindowsPanelPosition::Bottom,
    )?;
    crate::window_host::set_host_panel_zoom_control_visible(surface_id, false);
    super::terminal_panel::set_terminal_panel_presentation(surface_id, true);
    if !lingxia_windows_contract::set_host_panel_maximized(surface_id, true) {
        super::terminal_panel::destroy_windows_terminal_panel(surface_id);
        return Err(format!(
            "failed to maximize native terminal surface '{surface_id}'"
        ));
    }
    install_shell_chrome_event_handler(&webtag, &owner.appid);
    if let Err(error) = crate::window_host::show_native_main_window(&webtag, layout) {
        super::terminal_panel::destroy_windows_terminal_panel(surface_id);
        return Err(error);
    }
    if let Ok(mut presented) = PRESENTED_NATIVE_MAIN
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *presented = Some(webtag);
    }
    Ok(())
}

fn shell_owner_appid() -> Option<String> {
    SHELL_OWNER_APPID
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone())
}

fn resolved_shell_size_class(fallback: Option<&LxApp>) -> SizeClass {
    shell_owner_appid()
        .and_then(|appid| lxapp::try_get(&appid))
        .and_then(|owner| owner.surface_derived_layout())
        .or_else(|| fallback.and_then(LxApp::surface_derived_layout))
        .map(|plan| plan.size_class)
        .unwrap_or(SizeClass::Regular)
}

/// The window's last logical (DIP) content width, as f64 bits; 0 until the first `WM_SIZE`.
static SHELL_LOGICAL_WIDTH: AtomicU64 = AtomicU64::new(0);

/// Last `chrome_scale` (in thousandths) used to build shell chrome layouts; 0 before first `WM_SIZE`.
static SHELL_CHROME_SCALE_MILLI: AtomicU32 = AtomicU32::new(0);

/// The window is clearly taller than wide (at least 6:5): only then does a touch
/// host float its tabs at the bottom. A near-square open foldable is held like a
/// book, by its sides, so it takes the edge column as a landscape screen does.
static SHELL_PORTRAIT: AtomicBool = AtomicBool::new(false);

/// Records the window's shape, re-laying the shell out when it flips.
pub(crate) fn update_surface_portrait(portrait: bool) {
    if SHELL_PORTRAIT.swap(portrait, Ordering::AcqRel) != portrait
        && let Some(appid) = shell_owner_appid()
    {
        sync_shell_layout(&appid);
    }
}

fn resolved_shell_budget_requires_rail(fallback: Option<&LxApp>) -> bool {
    shell_owner_appid()
        .and_then(|appid| lxapp::try_get(&appid))
        .and_then(|owner| owner.surface_derived_layout())
        .or_else(|| fallback.and_then(LxApp::surface_derived_layout))
        .is_some_and(|plan| sidebar_budget_requires_rail(&plan))
}

/// The core reports a switcher form only with several mains, but this sidebar also carries
/// tabBar items and shell entries, so the 820 DIP budget is checked here too: the window
/// minus its docked side asides.
fn sidebar_budget_requires_rail(plan: &LayoutPresentationPlan) -> bool {
    if plan.switcher_form == SwitcherForm::Rail {
        return true;
    }
    let width = f64::from_bits(SHELL_LOGICAL_WIDTH.load(Ordering::Acquire));
    if width <= 0.0 {
        return false;
    }
    let docked: f64 = plan
        .aside_slots
        .iter()
        .filter(|slot| slot.visible && !slot.overlay && !slot.collapsed)
        .filter(|slot| !matches!(slot.edge, Some(Edge::Top | Edge::Bottom)))
        .map(|_| f64::from(super::chrome::ATTACHED_PANEL_WIDTH_DIP))
        .sum();
    width - docked < lingxia_surface::SIDEBAR_EXPAND_MIN_FREE_WIDTH
}

/// Push the host window's logical (DIP) content width into the shell-owner
/// app's adaptive surface graph so the size class - and therefore the aside
/// projection (compact overlay / regular docked) - tracks the real window. Without
/// this the graph stays at its seed width, so a second aside evicts the first
/// even on a wide window. Called from the host's
/// `WM_SIZE`.
fn record_shell_chrome_scale(slot: &AtomicU32, scale: f64) -> bool {
    let milli = (scale * 1000.0).round().max(1.0) as u32;
    let previous = slot.swap(milli, Ordering::AcqRel);
    previous != 0 && previous != milli
}

pub(crate) fn update_surface_width(logical_width: f64) {
    if logical_width <= 0.0 {
        return;
    }
    let previous_budget = resolved_shell_budget_requires_rail(None);
    let scale_changed =
        record_shell_chrome_scale(&SHELL_CHROME_SCALE_MILLI, crate::dpi::chrome_scale());
    SHELL_LOGICAL_WIDTH.store(logical_width.to_bits(), Ordering::Release);
    if let Some(appid) = shell_owner_appid() {
        let group_appid = preferred_sidebar_group_appid(
            shell_owner_appid(),
            presented_browser_group_appid(),
            active_main_lxapp_id(),
        )
        .unwrap_or_else(|| appid.clone());
        let previous_size_class = lxapp::try_get(&appid)
            .and_then(|app| app.surface_derived_layout())
            .map(|plan| plan.size_class);
        let sidebar_width = current_sidebar_width(&group_appid);
        let size_class_changed =
            lingxia::windows::set_surface_layout_metrics(&appid, logical_width, sidebar_width);
        let resolved_size_class = lxapp::try_get(&appid)
            .and_then(|app| app.surface_derived_layout())
            .map(|plan| plan.size_class);
        let budget_changed = resolved_shell_budget_requires_rail(None) != previous_budget;
        // An expand the user made on the other side of a breakpoint or the rail budget does
        // not carry over: the window's width decides again.
        if previous_size_class != resolved_size_class || budget_changed {
            update_sidebar_ui_state(&group_appid, |state| {
                state.rail_overridden = false;
            });
        }

        // The width update can cross a size-class boundary, changing the
        // sidebar projection itself (full -> rail -> hidden). Feed that newly
        // resolved width back into admission so the same resize converges
        // without waiting for another WM_SIZE.
        let resolved_sidebar_width = current_sidebar_width(&group_appid);
        if (resolved_sidebar_width - sidebar_width).abs() > f64::EPSILON {
            lingxia::windows::set_surface_sidebar_width(&appid, resolved_sidebar_width);
        }

        // WM_SIZE immediately lays out the native host after this returns. If
        // the width crossed a breakpoint, rebuild its cached chrome first;
        // otherwise that pass combines the new surface projection with the
        // previous size class's sidebar/phone bar until another shell event.
        if size_class_changed
            || scale_changed
            || resolved_shell_budget_requires_rail(None) != previous_budget
        {
            sync_shell_layout(&appid);
        }
    }
}

pub(crate) fn set_default_tabbar_position(position: WindowsShellTabBarPosition) {
    let state =
        DEFAULT_TABBAR_POSITION.get_or_init(|| Mutex::new(WindowsShellTabBarPosition::Left));
    if let Ok(mut state) = state.lock() {
        *state = position;
    }
}

pub(crate) fn set_tabbar_position(appid: &str, position: WindowsShellTabBarPosition) {
    let overrides = TABBAR_POSITION_OVERRIDES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut overrides) = overrides.lock() {
        overrides.insert(appid.to_string(), position);
    }
    // Other apps' layouts embed this app's tab bar (a presented lxapp's
    // window layout carries the shell owner's sidebar), so re-sync the owner
    // and the current app too — not just `appid` — or a device switch that
    // updates positions app-by-app leaves the visible layout built against
    // a stale position.
    sync_related_shell_layouts(appid);
}

#[cfg(feature = "device-frame")]
pub(crate) fn set_tabbar_position_on_window_thread(
    appid: &str,
    position: WindowsShellTabBarPosition,
) {
    let overrides = TABBAR_POSITION_OVERRIDES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut overrides) = overrides.lock() {
        overrides.insert(appid.to_string(), position);
    }
    sync_related_shell_layouts(appid);
}

fn tabbar_position(appid: &str) -> WindowsShellTabBarPosition {
    TABBAR_POSITION_OVERRIDES
        .get()
        .and_then(|overrides| overrides.lock().ok())
        .and_then(|overrides| overrides.get(appid).copied())
        .or_else(default_tabbar_position)
        .unwrap_or(WindowsShellTabBarPosition::Left)
}

fn default_tabbar_position() -> Option<WindowsShellTabBarPosition> {
    DEFAULT_TABBAR_POSITION
        .get()
        .and_then(|position| position.lock().ok())
        .map(|position| *position)
}

#[cfg(feature = "terminal-runtime")]
pub(super) fn terminal_surface_is_protected_root(panel_id: &str) -> bool {
    shell_owner_appid()
        .and_then(|appid| lxapp::try_get(&appid))
        .and_then(|owner| owner.surface_switcher_snapshot().root_surface_id)
        .as_deref()
        == Some(panel_id)
}

#[cfg(feature = "terminal-runtime")]
pub(super) fn terminal_surface_presentation(panel_id: &str) -> &'static str {
    let is_main = shell_owner_appid()
        .and_then(|appid| lxapp::try_get(&appid))
        .is_some_and(|owner| owner.main_surface_content(panel_id).is_some())
        || super::terminal_panel::terminal_panel_is_main(panel_id);
    if is_main { "main" } else { "aside" }
}

/// Completes the graph/provider transaction after the final PTY in a
/// non-root terminal surface closes. Main workspaces select and present their
/// successor; asides are removed from the graph so a later layout commit
/// cannot resurrect the dead provider.
#[cfg(feature = "terminal-runtime")]
pub(super) fn close_exhausted_terminal_surface(panel_id: &str) -> bool {
    let Some(appid) = shell_owner_appid() else {
        return false;
    };
    let Some(owner) = lxapp::try_get(&appid) else {
        return false;
    };
    if owner.main_surface_content(panel_id).is_some() {
        return close_main_surface_and_present(&owner, panel_id, "user");
    }
    super::terminal_panel::destroy_windows_terminal_panel(panel_id);
    unregister_managed_aside(&appid, panel_id);
    sync_shell_layout(&appid);
    true
}

fn presented_browser_tab() -> Option<String> {
    PRESENTED_BROWSER_TAB
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone())
}

fn set_presented_browser_tab(tab_id: Option<String>) {
    if tab_id.is_none()
        && let Ok(mut group) = PRESENTED_BROWSER_GROUP_APPID
            .get_or_init(|| Mutex::new(None))
            .lock()
    {
        *group = None;
    }
    let slot = PRESENTED_BROWSER_TAB.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = tab_id;
    }
}

fn requested_lxapp_main() -> std::sync::MutexGuard<'static, RequestedMain> {
    REQUESTED_LXAPP_MAIN_ACTIVATION
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn request_lxapp_main_activation(appid: &str, newly_shown: bool) {
    // Before the look at the screen: the page may get there meanwhile, and then finds the ask.
    requested_lxapp_main().ask(appid, newly_shown);
    if !newly_shown {
        crate::window_host::come_forward_for_shown(false);
        return;
    }
    #[cfg(feature = "browser-runtime")]
    let covered = presented_browser_tab().is_some();
    #[cfg(not(feature = "browser-runtime"))]
    let covered = false;
    if !covered
        && crate::window_host::has_main_on_screen(appid)
        && requested_lxapp_main().take_raise(appid)
    {
        crate::window_host::come_forward_for_shown(true);
    }
}

/// Whether `appid` was asked for, and if so whether showing it raises the window.
pub(crate) fn take_lxapp_main_activation(appid: &str) -> Option<bool> {
    requested_lxapp_main().take(appid)
}

/// The page of `appid` is on screen, without the layout that would answer the ask for it: a first
/// open changes the graph before it has a page.
pub(crate) fn lxapp_main_shown(appid: &str) {
    if let Some(raises) = take_lxapp_main_activation(appid) {
        answer_lxapp_main_activation(appid, raises);
    }
}

/// `lx.control.workspace.open` has no sidebar click to bring the host in front or repaint the
/// switcher.
fn answer_lxapp_main_activation(appid: &str, raises: bool) {
    if let Some(owner_appid) = shell_owner_appid() {
        reveal_and_sync_sidebar(&owner_appid, appid);
    }
    if raises {
        crate::window_host::come_forward_for_shown(true);
    }
}

/// Drop a pending activation that can no longer be honored: the lxapp hid
/// before its page WebView existed, or another main became active. Left set,
/// it would fire on a later restart of that app and raise the host unasked.
fn drop_lxapp_main_activation_unless(active_appid: Option<&str>) {
    requested_lxapp_main().keep_only(active_appid);
}

fn presented_browser_group_appid() -> Option<String> {
    PRESENTED_BROWSER_GROUP_APPID
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone())
}

fn set_presented_browser_group_appid(appid: Option<String>) {
    if let Ok(mut slot) = PRESENTED_BROWSER_GROUP_APPID
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *slot = appid;
    }
}

fn preferred_sidebar_group_appid(
    owner: Option<String>,
    presented_group: Option<String>,
    active_main: Option<String>,
) -> Option<String> {
    owner.or(presented_group).or(active_main)
}

#[cfg(feature = "browser-runtime")]
fn suppress_next_browser_tab_sync() {
    let slot = SUPPRESSED_BROWSER_TAB_SYNCS.get_or_init(|| Mutex::new(0));
    if let Ok(mut count) = slot.lock() {
        *count = count.saturating_add(1);
    }
}

#[cfg(feature = "browser-runtime")]
fn consume_suppressed_browser_tab_sync() -> bool {
    let Some(slot) = SUPPRESSED_BROWSER_TAB_SYNCS.get() else {
        return false;
    };
    let Ok(mut count) = slot.lock() else {
        return false;
    };
    if *count == 0 {
        return false;
    }
    *count -= 1;
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TerminalPanelRequest {
    panel_id: String,
    label: String,
    position: lingxia_host_config::PanelPosition,
}

enum PanelTarget {
    LxApp {
        appid: String,
        path: String,
        page: Option<String>,
        query: Option<serde_json::Value>,
        position: lingxia_host_config::PanelPosition,
    },
    Terminal(TerminalPanelRequest),
}

pub(crate) fn apply_windows_host_color_mode() {
    let scheme = match lxapp::host_appearance_state().preference {
        lxapp::page_chrome::AppearancePreference::Auto => {
            lingxia_webview::platform::windows::WindowsPreferredColorScheme::Auto
        }
        lxapp::page_chrome::AppearancePreference::Light => {
            lingxia_webview::platform::windows::WindowsPreferredColorScheme::Light
        }
        lxapp::page_chrome::AppearancePreference::Dark => {
            lingxia_webview::platform::windows::WindowsPreferredColorScheme::Dark
        }
    };
    lingxia_webview::platform::windows::set_windows_preferred_color_scheme_for_new_webviews(scheme);
    // Posted, not awaited. This runs inside `lx.control.preferences.appearance.set`,
    // and a hidden WebView can hold the reply for the whole command timeout
    // after the preference is already on disk. The settings page then reports
    // a failed save for a choice that did take effect.
    for webtag in lingxia_webview::platform::windows::list_content_webtags() {
        if let Some(handler) = lingxia_webview::platform::windows::find_webview_handler(&webtag) {
            handler.post_preferred_color_scheme(scheme);
        }
    }
    crate::window_host::repaint_all_host_chrome();
    #[cfg(feature = "terminal-runtime")]
    lingxia::terminal::refresh_appearance_for_app(lxapp::host_appearance_dark());
}

pub(super) fn install() {
    // The shell's parts answer from here on: chrome, switcher, managed surfaces.
    crate::host_shell::enable_shell_chrome();
    // A trimmed lxapp page that opted into pull-down refresh gets an app-level
    // "Refresh" right-click entry (mirrors the macOS lxapp menu). The webview
    // layer that builds the menu sits below lxapp / i18n / pull-refresh, so it
    // calls back here for the label and the action.
    lingxia_webview::platform::windows::set_windows_context_menu_refresh_provider(
        Arc::new(|webtag: &WebTag| {
            lxapp::find_page_by_webtag(&webtag.extract_appid(), webtag.key())
                .is_some_and(|page| page.is_pull_down_refresh_enabled())
                .then(|| lingxia_logic::i18n::t(lingxia_logic::I18nKey::CommonRefresh))
        }),
        Arc::new(|webtag: &WebTag| {
            crate::pull_to_refresh::request_refresh(webtag.key());
        }),
    );
    // Mirror browser tab list/title changes into the sidebar. The handler
    // may fire from webview UI threads, so hop onto the executor before
    // touching window state (layout syncs block on those UI threads).
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::set_tabs_changed_handler(Arc::new(|| {
        // Record every raw event before the layout debounce collapses bursts;
        // otherwise multiple background opens would be initialized from an
        // unordered snapshot and the first eviction would not be true LRU.
        if let Some(tab) = lingxia_browser::current_tab() {
            record_browser_tab_recency(&tab.tab_id);
        }
        schedule_browser_tabs_changed_sync();
    }));
    #[cfg(feature = "browser-shell")]
    {
        lingxia_shell::add_pins_change_listener(Arc::new(|| {
            if let Some(appid) = shell_owner_appid() {
                sync_shell_layout(&appid);
            }
        }));
        lingxia_browser_shell::set_site_favicon_change_listener(Box::new(|| {
            if let Some(appid) = shell_owner_appid() {
                sync_shell_layout(&appid);
            }
        }));
        lingxia_browser_shell::set_address_actions_change_listener(Box::new(|| {
            if let Some(appid) = shell_owner_appid() {
                sync_shell_layout(&appid);
            }
        }));
    }
    // Re-render chrome labels when the user changes the display language:
    // `lingxia_logic::i18n::t` resolves through `lxapp::display_language`,
    // so a layout re-sync is all a language switch needs.
    lxapp::add_display_language_effective_listener(Box::new(|_| {
        crate::window_host::rename_window_buttons();
        super::terminal_panel::rename_untitled_tabs();
        if let Some(appid) = shell_owner_appid() {
            sync_shell_layout(&appid);
        }
    }));
    // A registry refresh landed after the paint that asked for it. Rows draw an
    // lxapp's server-owned name and icon, so without this a rename or a new
    // icon waits for whatever unrelated event next triggers a relayout.
    lxapp::set_lxapp_registry_change_listener(Box::new(|_appids| {
        if let Some(appid) = shell_owner_appid() {
            sync_shell_layout(&appid);
        }
    }));
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::set_tab_present_handler(Arc::new(|tab_id| {
        let Some(owner_appid) = shell_owner_appid() else {
            return;
        };
        present_browser_tab_when_ready(&owner_appid, tab_id.to_string());
    }));
    lxapp::set_lxapp_open_blocked_listener(Box::new(|status| {
        show_lxapp_unavailable_notice(status);
    }));
    if lingxia_shell::manager().is_ok_and(|manager| manager.snapshot().sidebar_actions.declared()) {
        let _ = lingxia_shell::apply_current_sidebar_actions();
    }
    let _ = lingxia_shell::apply_current_pins();
}

pub(crate) fn sync_related_shell_layouts(appid: &str) {
    for appid in related_shell_appids(&[appid.to_string()]) {
        sync_app_shell_layout(&appid);
    }
}

/// The app, the shell owner, the visible main, and the stack-top app.
///
/// Chrome lives on the *visible* webtag. `get_current_lxapp` is the navigation
/// stack top, which can lag the on-screen main (a later `lx.nav.go({ app })`,
/// a presented browser tab), so the visible main is added separately; without
/// it, toggling that guest rebuilds home's hidden webtag and the last-opened
/// guest, never the one the user is looking at.
fn related_shell_appids(requested: &[String]) -> Vec<String> {
    let stack_top = lxapp::get_current_lxapp().0;
    merge_related_shell_appids(
        requested,
        shell_owner_appid(),
        active_main_lxapp_id(),
        (!stack_top.is_empty()).then_some(stack_top),
    )
}

fn merge_related_shell_appids(
    requested: &[String],
    owner: Option<String>,
    visible_main: Option<String>,
    stack_top: Option<String>,
) -> Vec<String> {
    let mut appids: Vec<String> = Vec::new();
    for appid in requested
        .iter()
        .cloned()
        .chain(owner)
        .chain(visible_main)
        .chain(stack_top)
    {
        if !appids.contains(&appid) {
            appids.push(appid);
        }
    }
    appids
}

static PENDING_SHELL_SYNC: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static SHELL_SYNC_SCHEDULED: AtomicBool = AtomicBool::new(false);

/// Runtime host-UI updates (`update_navbar_ui` + `update_tabbar_ui`) arrive
/// several times per navigation — a tab click alone sends four pairs, most of
/// them before the page is presented. Each used to run a full related-layout
/// pass on the caller's thread, so the click paid ~10 layout passes ahead of
/// the swap. Collect them and run one pass off the caller, after the
/// presentation that triggered them. Present paths still push their own
/// layout synchronously, so nothing on screen waits for this.
pub(crate) fn request_related_shell_sync(appid: &str) {
    {
        let mut pending = PENDING_SHELL_SYNC
            .get_or_init(|| Mutex::new(Vec::new()))
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if !pending.iter().any(|pending| pending == appid) {
            pending.push(appid.to_string());
        }
    }
    if SHELL_SYNC_SCHEDULED.swap(true, Ordering::AcqRel) {
        return;
    }
    std::mem::drop(lingxia::task::spawn(async move {
        flush_related_shell_sync();
    }));
}

/// Passes run one after another: the flag stays set while a pass builds, so a
/// request during it queues for the next pass instead of racing it.
fn flush_related_shell_sync() {
    let take_pending = || {
        std::mem::take(
            &mut *PENDING_SHELL_SYNC
                .get_or_init(|| Mutex::new(Vec::new()))
                .lock()
                .unwrap_or_else(|err| err.into_inner()),
        )
    };
    loop {
        let pending = take_pending();
        if pending.is_empty() {
            SHELL_SYNC_SCHEDULED.store(false, Ordering::Release);
            // A request that queued after the take saw the flag still set.
            let requeued = PENDING_SHELL_SYNC.get().is_some_and(|pending| {
                !pending
                    .lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .is_empty()
            });
            if requeued && !SHELL_SYNC_SCHEDULED.swap(true, Ordering::AcqRel) {
                continue;
            }
            return;
        }
        for appid in related_shell_appids(&pending) {
            sync_app_shell_layout(&appid);
        }
    }
}

/// Shell chrome state (sidebar rows and collapse, footer actions, the
/// presented browser tab) is shared by every webtag that renders the shell,
/// and the visible layout may belong to a presented non-owner lxapp. Any
/// state change therefore re-syncs the whole related set — the app, the
/// shell owner, and the current app — never just one layout, or the change
/// only shows up after the next unrelated sync.
fn sync_shell_layout(appid: &str) {
    if let Some(owner_appid) = shell_owner_appid() {
        let group_appid = preferred_sidebar_group_appid(
            shell_owner_appid(),
            presented_browser_group_appid(),
            active_main_lxapp_id(),
        )
        .unwrap_or_else(|| appid.to_string());
        let sidebar_width = current_sidebar_width(&group_appid);
        if let Some(logical_width) = crate::window_host::primary_shell_logical_client_width() {
            lingxia::windows::set_surface_layout_metrics(
                &owner_appid,
                logical_width,
                sidebar_width,
            );
        } else {
            lingxia::windows::set_surface_sidebar_width(&owner_appid, sidebar_width);
        }
    }
    sync_related_shell_layouts(appid);
}

fn current_sidebar_width(group_appid: &str) -> f64 {
    let app = lxapp::try_get(group_appid)
        .or_else(|| shell_owner_appid().and_then(|appid| lxapp::try_get(&appid)));
    let Some(app) = app else {
        return 0.0;
    };
    let owner = shell_owner_app_for(&app);
    let shell_app = owner.as_deref().unwrap_or(&app);
    let footer_actions = build_footer_actions(shell_app);
    let scale = crate::dpi::chrome_scale();
    let scale = if scale > 0.0 { scale } else { 1.0 };
    build_tab_bar_layout(&app, &footer_actions)
        .filter(|tabbar| {
            matches!(
                tabbar.position,
                WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
            )
        })
        .map(|tabbar| f64::from(super::chrome::sidebar_column_width(&tabbar)) / scale)
        .unwrap_or(0.0)
}

/// Routes `open_url` requests with in-app targets into the internal
/// browser. Returns `None` (let the platform open the system handler)
/// for explicit external targets or when no shell/browser is available.
/// Runs on the executor, so the tab is created here and named.
pub(crate) fn handle_open_url_request(
    req: &OpenUrlRequest,
) -> Result<Option<lingxia_platform::traits::app_runtime::Opened>, Error> {
    match req.target {
        OpenUrlTarget::External => Ok(None),
        // In-app targets are routed into the internal browser; without the
        // browser engine there is nowhere in-app to open them, so defer to the
        // OS handler.
        #[cfg(not(feature = "browser-runtime"))]
        OpenUrlTarget::SelfTarget | OpenUrlTarget::NewBrowserTab | OpenUrlTarget::AsideBrowser => {
            Ok(None)
        }
        #[cfg(feature = "browser-runtime")]
        OpenUrlTarget::SelfTarget | OpenUrlTarget::NewBrowserTab | OpenUrlTarget::AsideBrowser => {
            let Some(owner_appid) = shell_owner_appid() else {
                return Ok(None);
            };
            // Presentation policy: requests from the presented browser tab
            // (or from a non-browser surface such as an lxapp page) present
            // the new tab; background browser tabs only add a sidebar row.
            let from_browser_tab = req.owner_appid == lingxia_browser::BUILTIN_BROWSER_APPID;
            let present = !from_browser_tab || presented_browser_tab().is_some();
            // A compact-degraded URL aside keeps aside chrome in the shared
            // in-app browser (no address bar while the tab is active).
            let aside = req.target == OpenUrlTarget::AsideBrowser;
            let url = req.url.clone();
            let owner_session_id = lxapp::try_get(&owner_appid)
                .map(|owner| owner.session_id())
                .ok_or_else(|| {
                    Error::internal(format!("shell owner app is not active: {owner_appid}"))
                })?;
            let opened = if aside {
                lingxia_browser::open_aside_for_app(&owner_appid, owner_session_id, &url, None)
            } else {
                lingxia_browser::open_for_app(&owner_appid, owner_session_id, &url, None)
            };
            match opened {
                Ok(tab_id) => {
                    if present {
                        present_browser_tab_when_ready(&owner_appid, tab_id.clone());
                    } else {
                        sync_shell_layout(&owner_appid);
                    }
                    Ok(Some(lingxia_platform::traits::app_runtime::Opened::InApp {
                        tab: Some(tab_id),
                    }))
                }
                Err(err) => Err(Error::internal(format!(
                    "failed to open browser tab for {url}: {err}"
                ))),
            }
        }
    }
}

pub(crate) fn handle_close_browser_tab(tab_id: &str) -> bool {
    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    #[cfg(feature = "browser-runtime")]
    {
        if lingxia_browser::tab_is_aside(tab_id) {
            handle_compact_browser_tab_close(&owner_appid, tab_id);
        } else {
            handle_browser_tab_close(&owner_appid, tab_id);
        }
        true
    }
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (owner_appid, tab_id);
        false
    }
}

pub(crate) fn handle_activate_browser_tab(tab_id: String) -> ManagedSurfaceFuture {
    Box::pin(async move {
        let owner_appid =
            shell_owner_appid().ok_or_else(|| Error::not_supported("browser tab".to_string()))?;
        #[cfg(feature = "browser-runtime")]
        {
            let (sender, receiver) = tokio::sync::oneshot::channel();
            let completion = Box::new(move |result| {
                let _ = sender.send(result);
            });
            present_browser_tab_when_ready_inner(
                &owner_appid,
                tab_id,
                false,
                None,
                Some(completion),
            );
            receiver
                .await
                .map_err(|_| Error::internal("browser presentation was cancelled".to_string()))?
        }
        #[cfg(not(feature = "browser-runtime"))]
        {
            let _ = (owner_appid, tab_id);
            Err(Error::not_supported("browser tab".to_string()))
        }
    })
}

/// Opens `url` as a new in-app browser tab owned by the shell app and, when
/// `present` is set, shows it over the main content card (same flow as the
/// sidebar rows). The tabs-changed observer keeps the sidebar in sync.
#[cfg(feature = "browser-runtime")]
fn schedule_browser_tabs_changed_sync() {
    if let Some(owner) = presented_browser_window_handle()
        .or_else(crate::window_host::primary_host_window_handle)
        .or_else(|| shell_owner_appid().and_then(|appid| owner_window_handle(&appid)))
    {
        // Snapshot-dismiss an already open switcher at mutation time. Doing
        // this in the debounced observer can close a newer switcher that the
        // user opened after the mutation but before the observer ran.
        crate::window_host::dismiss_phone_tab_switcher(owner);
    }
    let epoch = BROWSER_TAB_SYNC_EPOCH.fetch_add(1, Ordering::Relaxed) + 1;
    if !has_browser_main_tabs() {
        // The generic automation close route bypasses the shell command
        // handler. Do not let unrelated metadata notifications keep pushing
        // the last-main restoration behind the normal debounce window.
        std::mem::drop(lingxia::task::spawn(async move {
            if BROWSER_TAB_SYNC_EPOCH.load(Ordering::Relaxed) == epoch {
                on_browser_tabs_changed();
            }
        }));
        return;
    }
    std::mem::drop(lingxia::task::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(
            BROWSER_TAB_SYNC_DEBOUNCE_MS,
        ))
        .await;
        if BROWSER_TAB_SYNC_EPOCH.load(Ordering::Relaxed) == epoch {
            on_browser_tabs_changed();
        }
    }));
}

/// Re-syncs the shell after any browser tab change: drops a stale
/// presentation when the presented tab disappeared and refreshes the
/// sidebar of the shell owner app.
#[cfg(feature = "browser-runtime")]
fn on_browser_tabs_changed() {
    let recent_tab = lingxia_browser::current_tab().map(|tab| tab.tab_id);
    enforce_browser_tab_memory_limit(recent_tab.as_deref());
    reconcile_declared_browser_surfaces();
    drop_closed_browser_presentation();
    refresh_aside_panel_nav_state();
    if consume_suppressed_browser_tab_sync() {
        return;
    }
    if let Some(appid) = shell_owner_appid() {
        sync_shell_layout(&appid);
    }
}

/// Replaces a presented tab that is gone with what should show in its place.
#[cfg(feature = "browser-runtime")]
fn drop_closed_browser_presentation() {
    if !SELF_BROWSER_HOST.load(Ordering::Acquire) && !has_browser_main_tabs() {
        if clear_browser_presentation() {
            present_graph_lxapp_main();
        }
    } else if let Some(presented) = presented_browser_tab()
        && browser_tab_summary(&presented).is_none()
    {
        // Devtools can close a tab while an activate/present task is still
        // waiting for its WebView's first frame. Invalidate that task before
        // restoring the lxapp; otherwise it can recommit the already-closed
        // controller over the restored root after this observer returns.
        clear_browser_presentation();
        if SELF_BROWSER_HOST.load(Ordering::Acquire) {
            if let Some(successor) = lingxia_browser::current_tab()
                .map(|tab| tab.tab_id)
                .or_else(|| {
                    self_browser_root_tab().filter(|root| browser_tab_summary(root).is_some())
                })
            {
                // Devtools can close the visible tab without going through the
                // shell command handler. Rebind the surviving root immediately
                // so its row and WebView replace the destroyed controller.
                set_presented_browser_tab(Some(successor.clone()));
                present_browser_tab_when_ready(lingxia_browser::BUILTIN_BROWSER_APPID, successor);
            }
        } else {
            present_graph_lxapp_main();
        }
    }
}

/// `tab_id` closed while its presentation was landing. Its close already restored the main, which
/// this commit then covered, so restore again; a newer presentation shows itself instead.
#[cfg(feature = "browser-runtime")]
fn undo_closed_tab_presentation(owner_appid: &str, tab_id: &str, epoch: u64) {
    let newer_running = BROWSER_PRESENTATION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|running| running.epoch != epoch);
    if newer_running {
        return;
    }
    if let Some(live) = presented_browser_tab()
        .filter(|presented| presented != tab_id && browser_tab_summary(presented).is_some())
    {
        present_browser_tab_when_ready(owner_appid, live);
        return;
    }
    set_presented_browser_tab(Some(tab_id.to_string()));
    drop_closed_browser_presentation();
    sync_shell_layout(owner_appid);
}

/// Whether the window's graph lists a main other than the active one.
fn graph_has_inactive_main() -> bool {
    shell_owner_appid()
        .and_then(|appid| lxapp::try_get(&appid))
        .is_some_and(|owner| {
            owner
                .surface_switcher_snapshot()
                .items
                .iter()
                .any(|item| !item.active)
        })
}

/// Whether the window's graph lists `tab_id` as a main of its own.
#[cfg(feature = "browser-runtime")]
fn has_window_main(tab_id: &str) -> bool {
    let surface_id = lxapp::browser_main_surface_id(tab_id);
    shell_owner_appid()
        .and_then(|appid| lxapp::try_get(&appid))
        .is_some_and(|owner| {
            owner
                .surface_switcher_snapshot()
                .items
                .iter()
                .any(|item| item.surface_id == surface_id)
        })
}

#[cfg(feature = "browser-runtime")]
fn has_browser_main_tabs() -> bool {
    browser_tabs().iter().any(|tab| {
        !lingxia_browser::tab_is_aside(&tab.tab_id)
            && !lingxia_browser::tab_is_standalone(&tab.tab_id)
    })
}

#[cfg(feature = "browser-runtime")]
fn reconcile_declared_browser_surfaces() {
    let entries = DECLARED_BROWSER_TABS
        .get()
        .and_then(|tabs| tabs.lock().ok())
        .map(|tabs| {
            tabs.iter()
                .map(|(surface_id, tab_id)| (surface_id.clone(), tab_id.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if entries.is_empty() {
        return;
    }
    let Some(owner) = shell_owner_appid().and_then(|appid| lxapp::try_get(&appid)) else {
        return;
    };
    for (surface_id, tab_id) in entries {
        if let Some(tab) = browser_tab_summary(&tab_id) {
            let _ = owner.update_shell_surface_automatic_title(
                &surface_id,
                Some(&browser_tab_display_title(&tab)),
            );
            continue;
        }
        if let Some(tabs) = DECLARED_BROWSER_TABS.get()
            && let Ok(mut tabs) = tabs.lock()
        {
            tabs.remove(&surface_id);
        }
        let outcome = owner.close_main_surface_deferred(&surface_id, "user");
        match outcome {
            lingxia_surface::CloseOutcome::RejectedRoot { .. } => {
                if let Err(error) = present_main_surface(&owner, &surface_id) {
                    log::warn!(
                        "failed to restore closed Windows browser root {surface_id}: {error}"
                    );
                }
            }
            lingxia_surface::CloseOutcome::Closed { .. } => {
                if let Some(active) = owner.surface_switcher_snapshot().active_surface_id
                    && let Err(error) = present_successor_main(&owner, &active)
                {
                    log::warn!("failed to present successor after browser close {active}: {error}");
                }
            }
            lingxia_surface::CloseOutcome::NotFound => {}
        }
    }
}

pub(crate) fn restyle_frame_bars(window: isize, tag: &WebTag, layout: &WindowsShellWindowLayout) {
    let Some(app) = lxapp::try_get(&tag.extract_appid()) else {
        return;
    };
    if let Some(page) = tag
        .page_instance_id()
        .and_then(|id| app.get_page_by_instance_id_str(id))
        .or_else(|| app.current_page().ok())
        && page.webtag().key() == tag.key()
    {
        paint_frame_bars(window, &app, &page.path(), layout);
    }
}

fn paint_frame_bars(window: isize, app: &LxApp, path: &str, layout: &WindowsShellWindowLayout) {
    let navbar = app.get_navbar_state(path);
    let band = layout.top_inset > 0 && status_band_in(layout);
    let immersive = !band && navbar.native_bar_hidden();
    let (foreground, background) = if band {
        let sidebar = super::style::shell_palette().sidebar_background;
        (contrasting_text_color(sidebar), sidebar)
    } else if immersive {
        let foreground = app
            .resolved_navigation_bar_style(path)
            .foreground_color
            .rgba()
            >> 8;
        (foreground, 0)
    } else {
        match layout.navigation_bar.as_ref().filter(|nav| nav.visible) {
            Some(_) => {
                let style = app.resolved_navigation_bar_style(path);
                (
                    style.foreground_color.rgba() >> 8,
                    style.background_color.rgba() >> 8,
                )
            }
            None => {
                let chrome = super::style::page_background(&app.appid)
                    .unwrap_or(super::style::shell_palette().window_background);
                (contrasting_text_color(chrome), chrome)
            }
        }
    };
    set_device_frame_status_bar_style(window, foreground, background, immersive);
    let capsule = app.resolved_capsule_style(path);
    set_device_frame_capsule_colors(
        window,
        capsule.background_color.argb(),
        capsule.foreground_color.rgba() >> 8,
        capsule.divider_color.rgba() >> 8,
    );
}

fn sync_app_shell_layout(appid: &str) {
    sync_lxapp_aside_navigation();
    #[cfg(feature = "browser-runtime")]
    if SELF_BROWSER_HOST.load(Ordering::Acquire) && appid == lingxia_browser::BUILTIN_BROWSER_APPID
    {
        sync_self_browser_layout();
        return;
    }
    let Some(app) = lxapp::try_get(appid) else {
        return;
    };
    if let Ok(page) = app.current_page() {
        let (path, webtag) = (page.path(), page.webtag());
        let is_active_content = active_host_window_webtag_key().as_deref() == Some(webtag.key());
        let layout = build_window_layout(&app, &path);
        #[cfg(feature = "browser-runtime")]
        let dismiss_compact_switcher = is_active_content && !layout.compact_browser_chrome;
        install_shell_chrome_event_handler(&webtag, &app.appid);

        if is_active_content && let Some(window) = owner_window_handle(appid) {
            paint_frame_bars(window, &app, &path, &layout);
        }

        if let Err(err) = set_webview_window_layout(&webtag, WindowsWindowLayout::new(layout)) {
            log::warn!(
                "failed to sync Windows shell layout for {}:{}: {}",
                appid,
                path,
                err
            );
        }
        #[cfg(feature = "browser-runtime")]
        if dismiss_compact_switcher && let Some(owner) = owner_window_handle(appid) {
            crate::window_host::dismiss_phone_tab_switcher_if_not_compact(owner);
        }
    }

    #[cfg(feature = "terminal-runtime")]
    if let Some(native_webtag) = PRESENTED_NATIVE_MAIN
        .get()
        .and_then(|presented| presented.lock().ok())
        .and_then(|presented| presented.clone())
    {
        install_shell_chrome_event_handler(&native_webtag, &app.appid);
        if let Err(err) = set_webview_window_layout(
            &native_webtag,
            WindowsWindowLayout::new(content_agnostic_window_layout(&app)),
        ) {
            log::warn!("failed to sync Windows native main shell layout: {err}");
        }
    }
    // A presented browser tab re-installs chrome handling on its own webtag.
    #[cfg(feature = "browser-runtime")]
    if let Some(tab_id) = presented_browser_tab()
        && let Some(tab) = browser_tab_summary(&tab_id)
    {
        let browser_webtag = WebTag::new(
            lingxia_browser::BUILTIN_BROWSER_APPID,
            &tab.path,
            Some(tab.session_id),
        );
        install_shell_chrome_event_handler(&browser_webtag, &app.appid);
        let layout = match app.peek_current_page() {
            Some(path) if !path.is_empty() => build_window_layout(&app, &path),
            _ => content_agnostic_window_layout(&app),
        };
        let dismiss_compact_switcher = !layout.compact_browser_chrome;
        if let Err(err) =
            set_webview_window_layout(&browser_webtag, WindowsWindowLayout::new(layout))
        {
            log::warn!(
                "failed to sync Windows browser shell layout for {}:{}: {}",
                browser_webtag.extract_appid(),
                tab.path,
                err
            );
        }
        if dismiss_compact_switcher
            && let Ok(snapshot) = lingxia_windows_contract::webview_window_snapshot(&browser_webtag)
        {
            crate::window_host::dismiss_phone_tab_switcher_if_not_compact(
                snapshot.window_id as isize,
            );
        }
    }
}

/// Installs an lxapp page's final shell geometry before its WebView is first
/// revealed. Startup presentation otherwise falls back to full-client bounds
/// until the later surface/UI sync catches up.
pub(crate) fn prime_lxapp_shell_layout(webtag: &WebTag, logical_width: f64) -> bool {
    let (appid, path) = webtag.extract_parts();
    if appid.is_empty() || path.is_empty() {
        return false;
    }
    let Some(app) = lxapp::try_get(&appid) else {
        return false;
    };
    // The initial host stays hidden until the home page is ready, so its
    // WM_SIZE path deliberately does not publish a potentially provisional
    // width. Presentation has selected and sized the real host by this point;
    // seed that width now so the first layout does not inherit the graph's
    // Medium fallback and paint an icon rail before expanding one frame later.
    update_surface_width(logical_width);
    install_shell_chrome_event_handler(webtag, &app.appid);
    match set_webview_window_layout(
        webtag,
        WindowsWindowLayout::new(build_window_layout(&app, &path)),
    ) {
        Ok(()) => {
            log::debug!(
                "primed Windows lxapp shell layout before presentation appid={} path={} webtag={}",
                appid,
                path,
                webtag.key()
            );
            true
        }
        Err(error) => {
            log::warn!(
                "failed to prime Windows lxapp shell layout for {}:{}: {}",
                appid,
                path,
                error
            );
            false
        }
    }
}

#[cfg(feature = "terminal-runtime")]
pub(super) fn on_terminal_panel_active_title_changed(surface_id: &str, title: &str) {
    let Some(owner) = shell_owner_appid().and_then(|appid| lxapp::try_get(&appid)) else {
        return;
    };
    if owner.update_shell_surface_automatic_title(surface_id, Some(title)) {
        sync_shell_layout(&owner.appid);
    }
}

#[cfg(feature = "browser-runtime")]
fn sync_self_browser_layout() {
    let Some(tab_id) = presented_browser_tab() else {
        return;
    };
    let Some(tab) = browser_tab_summary(&tab_id) else {
        return;
    };
    let webtag = WebTag::new(
        lingxia_browser::BUILTIN_BROWSER_APPID,
        &tab.path,
        Some(tab.session_id),
    );
    install_shell_chrome_event_handler(&webtag, lingxia_browser::BUILTIN_BROWSER_APPID);
    let layout = build_self_browser_window_layout(&webtag);
    let dismiss_compact_switcher = layout.tab_bar.is_some();
    if let Err(error) = set_webview_window_layout(&webtag, WindowsWindowLayout::new(layout)) {
        log::warn!("failed to sync Windows self-browser layout: {error}");
    }
    if dismiss_compact_switcher
        && let Ok(snapshot) = lingxia_windows_contract::webview_window_snapshot(&webtag)
    {
        crate::window_host::dismiss_phone_tab_switcher_if_not_compact(snapshot.window_id as isize);
    }
}

fn install_shell_chrome_event_handler(webtag: &WebTag, appid: &str) {
    let event_appid = appid.to_string();
    set_webview_chrome_event_handler(
        webtag,
        Arc::new(move |event| {
            handle_chrome_event(&event_appid, event);
        }),
    );
}

fn build_window_layout(app: &LxApp, path: &str) -> WindowsShellWindowLayout {
    let visible_main = active_main_lxapp_id().and_then(|appid| lxapp::try_get(&appid));
    build_window_layout_with_visible_main(app, path, visible_main.as_deref())
}

fn build_window_layout_with_visible_main(
    app: &LxApp,
    path: &str,
    visible_main: Option<&LxApp>,
) -> WindowsShellWindowLayout {
    // The Arc-style address bar owns the top bar while a browser tab is
    // presented; the lxapp navigation bar yields for that time.
    let address_bar = build_address_bar_layout();
    let navigation_bar = if address_bar.is_some() {
        None
    } else {
        Some(build_navigation_bar_layout(app, path))
    };
    let owner_app = shell_owner_app_for(app);
    let shell_app = owner_app.as_deref().unwrap_or(app);
    let mut footer_actions = build_footer_actions(shell_app);
    // A simulator frame whose toolbar carries the close/minimize dots owns the
    // window controls, so the shell drops its own caption there. A framed
    // simulated desktop keeps the standard Windows caption buttons.
    let owner_window = owner_window_handle(&shell_app.appid);
    let suppress_window_controls = owner_window
        .map(device_frame_owns_window_controls)
        .unwrap_or(false);
    // Reserve the device frame's status-bar strip so the nav bar + content stack
    // below it (the status bar overlay owns the top strip), matching the macOS
    // runner's status-bar + nav-bar layout. An immersive (custom navigation-
    // style) page draws its own header and bleeds content up under the status
    // bar, so it reserves no top inset — the transparent status-bar overlay just
    // floats the clock/indicators over the page.
    // A presented browser tab is never immersive: its address row must sit
    // below the status-bar strip, not under the floating clock/cutout.
    let status_bar_height = owner_window
        .map(device_frame_status_bar_height)
        .unwrap_or(0);
    // A presented browser tab covers the phone tab bar, matching the macOS
    // runner's full-screen browser surface; side tab bars (sidebar) stay.
    // Tab pages follow the visible main, not the shell owner. Owner-first
    // lookup kept drawing home's (possibly collapsed) group after a switch.
    let tab_bar_app = tab_bar_owner_for_layout(app, owner_app.as_deref(), visible_main);
    let (tab_bar, touch_tab_bar) = build_tab_bars(tab_bar_app, &footer_actions);
    let tab_bar = tab_bar.filter(|tabbar| {
        address_bar.is_none() || !matches!(tabbar.position, WindowsShellTabBarPosition::Bottom)
    });
    let touch_tab_bar = touch_tab_bar.filter(|_| address_bar.is_none());
    // The rail has no header row, so header actions (Settings, Downloads)
    // lead its action stack instead of vanishing (macOS parity).
    if let Some(tabbar) = tab_bar.as_ref().filter(|tabbar| {
        tabbar.narrow_column()
            && matches!(
                tabbar.position,
                WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
            )
    }) {
        let mut rail_actions = tabbar
            .header_actions
            .iter()
            .map(|action| WindowsShellFooterActionLayout {
                generation: action.generation,
                id: action.id.clone(),
                label: action.label.clone(),
                value: None,
                icon_path: action.icon_path.clone(),
                disabled: action.disabled,
                source: action.source.clone(),
            })
            .collect::<Vec<_>>();
        rail_actions.append(&mut footer_actions);
        footer_actions = rail_actions;
    }
    let compact_browser_chrome = address_bar.is_some()
        && suppress_window_controls
        && resolved_shell_size_class(Some(shell_app)) == SizeClass::Compact;
    let immersive = address_bar.is_none()
        && app.get_navbar_state(path).native_bar_hidden()
        && !tab_bar.as_ref().is_some_and(status_band_beside)
        && !touch_tab_bar.as_ref().is_some_and(status_band_beside);
    let top_inset = if immersive { 0 } else { status_bar_height };
    WindowsShellWindowLayout {
        navigation_bar,
        address_bar,
        tab_bar,
        touch_tab_bar,
        footer_actions,
        compact_browser_chrome,
        top_inset,
        sidebar_top_inset: status_bar_height,
        suppress_window_controls,
    }
}

/// A visible side column under a simulated status bar: the status bar becomes
/// one neutral band over the column and the content, instead of taking the
/// content's navigation-bar color across the whole width.
pub(super) fn status_band_in(layout: &WindowsShellWindowLayout) -> bool {
    layout.tab_bar.as_ref().is_some_and(status_band_beside)
        || layout
            .touch_tab_bar
            .as_ref()
            .is_some_and(status_band_beside)
}

fn status_band_beside(tabbar: &WindowsShellTabBarLayout) -> bool {
    tabbar.visible
        && !tabbar.collapsed
        && matches!(
            tabbar.position,
            WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
        )
}

/// Shell chrome for a browser/native main owned by a control lxapp without a
/// mounted page. Keep host actions and the desktop switcher, but omit lxapp
/// navigation and page tabs.
fn content_agnostic_window_layout(app: &LxApp) -> WindowsShellWindowLayout {
    let mut layout = build_window_layout(app, &app.initial_route());
    layout.navigation_bar = None;
    if let Some(tab_bar) = layout.tab_bar.as_mut() {
        tab_bar.items.clear();
        tab_bar.selected_index = -1;
    }
    layout
}

#[cfg(feature = "browser-runtime")]
fn build_self_browser_window_layout(webtag: &WebTag) -> WindowsShellWindowLayout {
    let window = lingxia_windows_contract::webview_window_snapshot(webtag)
        .ok()
        .map(|snapshot| snapshot.window_id as isize);
    let mut address_bar = build_address_bar_layout();
    if let Some(address_bar) = address_bar.as_mut() {
        address_bar.dismissible = false;
        address_bar.actions.clear();
        address_bar.show_pin = false;
        address_bar.show_page_menu = false;
    }
    let suppress_window_controls = window
        .map(device_frame_owns_window_controls)
        .unwrap_or(false);
    WindowsShellWindowLayout {
        address_bar,
        tab_bar: build_self_browser_tab_bar_layout(),
        compact_browser_chrome: suppress_window_controls
            && resolved_shell_size_class(None) == SizeClass::Compact,
        suppress_window_controls,
        top_inset: window.map(device_frame_status_bar_height).unwrap_or(0),
        sidebar_top_inset: window.map(device_frame_status_bar_height).unwrap_or(0),
        ..Default::default()
    }
}

#[cfg(feature = "browser-runtime")]
fn build_self_browser_tab_bar_layout() -> Option<WindowsShellTabBarLayout> {
    if presented_browser_tab()
        .as_deref()
        .is_some_and(lingxia_browser::tab_is_aside)
    {
        return None;
    }
    let position = tabbar_position(lingxia_browser::BUILTIN_BROWSER_APPID);
    if position == WindowsShellTabBarPosition::Bottom {
        return None;
    }
    let ui_state = sidebar_ui_state(lingxia_browser::BUILTIN_BROWSER_APPID);
    let tabs = browser_tabs()
        .into_iter()
        .filter(|tab| !lingxia_browser::tab_is_aside(&tab.tab_id))
        .collect::<Vec<_>>();
    let root_id = self_browser_root_tab();
    let root = root_id
        .as_deref()
        .and_then(|root_id| tabs.iter().find(|tab| tab.tab_id == root_id));
    Some(WindowsShellTabBarLayout {
        visible: true,
        position,
        dimension: MIN_SIDEBAR_WIDTH,
        item_offset: 0,
        app_name: root
            .map(browser_tab_display_title)
            .unwrap_or_else(|| "New Tab".to_string()),
        app_icon_path: String::new(),
        group_id: lingxia_browser::BUILTIN_BROWSER_APPID.to_string(),
        group_target_id: format!(
            "{AUX_LXAPP_PREFIX}{}",
            lingxia_browser::BUILTIN_BROWSER_APPID
        ),
        group_active: true,
        group_closable: false,
        group_order_index: 0,
        color: 0x666666,
        selected_color: 0x1677ff,
        background_color: 0xffffff,
        paint_items_background: false,
        background_transparent: true,
        border_color: 0xf0f0f0,
        selected_index: -1,
        items: Vec::new(),
        overflow_start_index: -1,
        collapsed: ui_state.collapsed,
        icon_rail: ui_state.icon_rail,
        rail_expand_disabled: resolved_shell_size_class(None) == SizeClass::Compact,
        tab_rail: false,
        floating: false,
        capsule: None,
        items_api_hidden: false,
        items_collapsed: false,
        footer_action_height: 0,
        main_scroll_offset: ui_state.main_scroll_offset,
        footer_action_scroll_row: 0,
        auxiliary_items: build_browser_tab_items(
            tabs.into_iter()
                .filter(|tab| root_id.as_deref() != Some(tab.tab_id.as_str()))
                .collect(),
        ),
        show_auxiliary_add: true,
        header_actions: Vec::new(),
    })
}

#[cfg(feature = "browser-runtime")]
fn self_browser_root_tab() -> Option<String> {
    SELF_BROWSER_ROOT_TAB
        .get()
        .and_then(|root| root.lock().ok())
        .and_then(|root| root.clone())
}

fn shell_owner_app_for(active: &LxApp) -> Option<Arc<LxApp>> {
    let owner_appid = shell_owner_appid()?;
    if owner_appid == active.appid {
        return None;
    }
    lxapp::try_get(&owner_appid)
}

fn tab_bar_owner_for_layout<'a>(
    active: &'a LxApp,
    owner: Option<&'a LxApp>,
    visible_main: Option<&'a LxApp>,
) -> &'a LxApp {
    // The visible lxapp owns the tab pages the user is looking at. Desktop
    // used to keep drawing the shell owner's items after `lx.nav.go({ app })`, so
    // sidebar clicks SwitchTab'd a background home app (macOS had the same
    // hole). Present-time callers pass the incoming app here so the first
    // chrome pass does not wait for a later switcher snapshot. Sidebar
    // width/rail still key off the owner separately.
    if let Some(main) = visible_main {
        return main;
    }
    if matches!(
        tabbar_position(&active.appid),
        WindowsShellTabBarPosition::Bottom
            | WindowsShellTabBarPosition::Left
            | WindowsShellTabBarPosition::Right
    ) {
        return active;
    }
    owner.unwrap_or(active)
}

fn prime_tabbar_selection(app: &LxApp, selected_index: usize) {
    let Some(tabbar) = app.get_tabbar() else {
        return;
    };
    let current_path = app
        .peek_current_page()
        .unwrap_or_else(|| app.initial_route());
    if current_path.is_empty() {
        return;
    }

    let selected_index = selected_index as i32;
    let selected_path = tabbar
        .items
        .get(selected_index as usize)
        .map(|item| item.page_path.clone());
    let event_appid = app.appid.clone();
    let handler = Arc::new(move |event| {
        handle_chrome_event(&event_appid, event);
    });
    let mut paths = vec![current_path];
    if let Some(selected_path) = selected_path {
        paths.push(selected_path);
    }
    paths.sort();
    paths.dedup();

    // Mirror the new selection onto each page's *own* chrome layout: the
    // outgoing page so its highlight moves the instant the item is clicked, and
    // the incoming page so its navigation bar and content rect are already
    // correct when its WebView is swapped into the host. Priming the incoming
    // webtag with the outgoing page's layout instead would show the outgoing
    // page's bar for a frame and then snap to the incoming one, which reads as
    // a jitter on tab click.
    for path in paths {
        if path.is_empty() {
            continue;
        }
        let mut layout = build_window_layout(app, &path);
        if let Some(tabbar_layout) = layout.tab_bar.as_mut() {
            tabbar_layout.selected_index = selected_index;
        }
        // Page webtags are per-instance; resolve the live instance instead of
        // reconstructing a tag from the path.
        let Some(webtag) = app.get_page(&path).map(|page| page.webtag()) else {
            continue;
        };
        set_webview_chrome_event_handler(&webtag, handler.clone());
        let _ = set_webview_window_layout(&webtag, WindowsWindowLayout::new(layout));
    }
}

/// Address-bar layout for the presented browser tab, or `None` while the
/// main surface shows an lxapp webview.
fn build_address_bar_layout() -> Option<WindowsShellAddressBarLayout> {
    let presented = presented_browser_tab()?;
    let tab = browser_tab_summary(&presented)?;
    #[cfg(feature = "browser-runtime")]
    let aside = lingxia_browser::tab_is_aside(&presented);
    #[cfg(not(feature = "browser-runtime"))]
    let aside = false;
    #[cfg(feature = "browser-shell")]
    let pinned = tab
        .current_url
        .as_deref()
        .is_some_and(|url| lingxia_shell::is_site_url_pinned(url).unwrap_or(false));
    #[cfg(not(feature = "browser-shell"))]
    let pinned = false;
    let web = tab
        .current_url
        .as_deref()
        .is_some_and(|url| url.starts_with("http://") || url.starts_with("https://"));
    #[cfg(feature = "browser-shell")]
    let actions = match tab.current_url.as_deref() {
        Some(url) if web && !aside => lingxia_browser_shell::address_bar_actions(&presented, url)
            .into_iter()
            .map(|action| super::chrome::WindowsShellAddressAction {
                id: action.id,
                icon_path: action.icon,
                label: action.label,
                selected: action.selected,
            })
            .collect(),
        _ => Vec::new(),
    };
    #[cfg(not(feature = "browser-shell"))]
    let actions = Vec::new();
    #[cfg(feature = "browser-runtime")]
    let tab_count = browser_tabs()
        .into_iter()
        .filter(|tab| lingxia_browser::tab_is_aside(&tab.tab_id) == aside)
        .count();
    #[cfg(not(feature = "browser-runtime"))]
    let tab_count = browser_tabs().len();
    Some(WindowsShellAddressBarLayout {
        visible: true,
        // A main tab's close is offered only while the graph has another main to show.
        dismissible: aside || graph_has_inactive_main(),
        url_text: browser_tab_display_url(&tab),
        aside,
        can_go_back: tab.can_go_back,
        can_go_forward: tab.can_go_forward,
        pinned,
        actions,
        show_pin: cfg!(feature = "browser-shell"),
        show_page_menu: cfg!(feature = "browser-shell"),
        web,
        tab_count,
    })
}

#[derive(Default, PartialEq)]
struct AsideBrowserState {
    navigation: (bool, bool),
    titles: HashMap<String, String>,
}

static ASIDE_BROWSER: OnceLock<Mutex<AsideBrowserState>> = OnceLock::new();

pub(super) fn aside_panel_nav_state() -> (bool, bool) {
    // Plain WebView2 asides never report, so their buttons stay active.
    ASIDE_BROWSER
        .get()
        .and_then(|slot| slot.lock().ok())
        .map(|state| state.navigation)
        .unwrap_or((true, true))
}

pub(super) fn aside_tabs(panel_id: &str) -> Vec<lingxia_windows_contract::WindowsAsidePanelTab> {
    let mut tabs = lingxia_windows_contract::aside_panel_tabs(panel_id);
    for tab in tabs.iter_mut().filter(|tab| tab.browser) {
        if let Some(id) = lingxia_platform::windows::windows_aside_browser_tab_id(&tab.surface_id)
            && let Some(state) = ASIDE_BROWSER.get().and_then(|slot| slot.lock().ok())
            && let Some(title) = state.titles.get(&id)
        {
            tab.title.clone_from(title);
        }
    }
    tabs
}

#[cfg(feature = "browser-runtime")]
fn aside_browser_title(tab: &BrowserTabInfo, failed: Option<&str>) -> Option<String> {
    // The error document has no title. Its heading belongs to the page.
    if let Some(url) = failed {
        return lingxia_webview::url_host(url);
    }
    tab.title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            tab.current_url
                .as_deref()
                .and_then(lingxia_webview::url_host)
        })
}

#[cfg(feature = "browser-runtime")]
fn refresh_aside_panel_nav_state() {
    let mut state = AsideBrowserState::default();
    for tab in lingxia_browser::tabs() {
        let aside = lingxia_browser::tab_is_aside(&tab.tab_id);
        if !aside && !lingxia_browser::tab_is_standalone(&tab.tab_id) {
            continue;
        }
        let webtag = WebTag::new(
            lingxia_browser::BUILTIN_BROWSER_APPID,
            &tab.path,
            Some(tab.session_id),
        );
        if aside && crate::window_host::webtag_is_visible(webtag.key()) {
            state.navigation = (tab.can_go_back, tab.can_go_forward);
        }
        let failed = lingxia_browser::tab_failed_url(&tab.tab_id);
        if let Some(title) = aside_browser_title(&tab, failed.as_deref()) {
            state.titles.insert(tab.tab_id, title);
        }
    }
    let slot = ASIDE_BROWSER.get_or_init(|| Mutex::new(AsideBrowserState::default()));
    let changed = slot.lock().map(|mut current| {
        let changed = *current != state;
        *current = state;
        changed
    });
    if changed.unwrap_or(false) {
        lingxia_windows_contract::refresh_aside_panel(lingxia_windows_contract::ASIDE_PANEL_ID);
    }
}

/// Capsule text of the presented tab: its current URL, else its title
/// (matching the sidebar row fallback). A blank new tab reads as empty,
/// like a fresh address input.
fn browser_tab_display_url(tab: &BrowserTabSummary) -> String {
    let url = tab
        .current_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| browser_tab_display_title(tab));
    if browser_url_is_hidden(&url) {
        return String::new();
    }
    url
}

/// Blank start pages show an empty address field (macOS parity). A start page
/// may carry a query or a trailing slash, so compare the bare page identity.
fn browser_url_is_hidden(url: &str) -> bool {
    let url = url.trim().to_ascii_lowercase();
    let page = url.split(['?', '#']).next().unwrap_or_default();
    matches!(page.trim_end_matches('/'), "about:blank")
}

fn build_navigation_bar_layout(app: &LxApp, path: &str) -> WindowsShellNavigationBarLayout {
    let navbar = app.get_navbar_state(path);
    let style = app.resolved_navigation_bar_style(path);
    let background_color = style.background_color.rgba() >> 8;
    let text_color = style.foreground_color.rgba() >> 8;
    WindowsShellNavigationBarLayout {
        visible: navbar.show_navbar,
        title: navbar.title(),
        background_color,
        text_color,
        show_back_button: navbar.show_back_button,
        show_home_button: navbar.home_button_visible(),
        // A touch device refreshes by pulling the page down; only a desktop gets the button.
        show_refresh_button: navbar.show_navbar
            && app.is_pull_down_refresh_enabled(path)
            && !owner_window_handle(&app.appid).is_some_and(window_device_frame_is_touch),
        height: crate::dpi::px(DEFAULT_NAV_BAR_HEIGHT),
    }
}

/// Dark or light text for legibility over `background` (0xRRGGBB).
fn contrasting_text_color(background: u32) -> u32 {
    let luminance = (((background >> 16) & 0xff) * 299
        + ((background >> 8) & 0xff) * 587
        + (background & 0xff) * 114)
        / 1000;
    if luminance > 140 { 0x111111 } else { 0xf2f2f7 }
}

/// Strips a leading `/` and a framework file extension so a page route
/// (`pages/home/index.tsx`) compares equal to a tab item's resolved path
/// (`pages/home/index`). The manifest names the page; this is the catalog path.
fn normalize_tab_path(path: &str) -> &str {
    let path = path.strip_prefix('/').unwrap_or(path);
    for ext in [".tsx", ".ts", ".jsx", ".js", ".html"] {
        if let Some(stripped) = path.strip_suffix(ext) {
            return stripped;
        }
    }
    path
}

fn build_tab_bar_layout(
    app: &LxApp,
    footer_actions: &[WindowsShellFooterActionLayout],
) -> Option<WindowsShellTabBarLayout> {
    build_tab_bars(app, footer_actions).0
}

/// Most tabs a floating bar holds: five 60 dp cells clear a fold's crease
/// beside the app rail. Longer lists stand in the tab column.
const FLOATING_TAB_BAR_MAX_ITEMS: usize = 5;

/// Height of the strip a floating tab bar keeps clear: its pill and margins.
const FLOATING_TAB_STRIP_MIN_HEIGHT: i32 = 84;

/// Width of a touch host's tab column (Material's navigation rail).
const TAB_COLUMN_WIDTH: i32 = 80;

/// An aside docks beside the main, so the main's own edge is its far side.
fn docked_aside_present(app: &LxApp) -> bool {
    app.surface_derived_layout().is_some_and(|plan| {
        plan.aside_slots.iter().any(|slot| {
            slot.visible
                && !slot.overlay
                && !slot.collapsed
                && !matches!(slot.edge, Some(Edge::Top | Edge::Bottom))
        })
    })
}

/// The shell's side or bottom bar, and the visible main's touch tab bar.
fn build_tab_bars(
    app: &LxApp,
    footer_actions: &[WindowsShellFooterActionLayout],
) -> (
    Option<WindowsShellTabBarLayout>,
    Option<WindowsShellTabBarLayout>,
) {
    if lxapp::open_region(&app.appid) == Some(lxapp::LxAppOpenRegion::Aside) {
        return (None, None);
    }
    let tabbar = app.get_tabbar();
    // The tab matching the page currently shown, if any. Standard mini-app
    // behavior derives the highlighted tab from the current page (not a stored
    // index) and shows the bottom bar only on tab pages — a navigated-to
    // sub-page is not a tab page.
    let current_path = app
        .peek_current_page()
        .unwrap_or_else(|| app.initial_route());
    let current_tab_index = tabbar.as_ref().and_then(|tabbar| {
        let target = normalize_tab_path(&current_path);
        tabbar
            .items
            .iter()
            .position(|item| normalize_tab_path(&item.page_path) == target)
    });
    let runtime_info = app.runtime_info();
    let switcher_owner = shell_owner_appid().and_then(|appid| lxapp::try_get(&appid));
    let switcher_app = switcher_owner.as_deref().unwrap_or(app);
    // Width / rail belong to the shell owner, not the visible guest —
    // otherwise opening a second lxapp would reset the sidebar. The
    // expanded-group chevron is per lxapp (`group_id`), or toggling B
    // writes B and the next paint still reads home.
    let ui_state = sidebar_ui_state(&switcher_app.appid);
    let items_ui_state = sidebar_ui_state(&app.appid);
    let size_class = resolved_shell_size_class(Some(switcher_app));
    let switcher = switcher_app.surface_switcher_snapshot();
    let root = switcher.root_surface_id.as_deref().and_then(|root_id| {
        switcher
            .items
            .iter()
            .find(|item| item.surface_id == root_id)
    });
    let this_item = switcher.items.iter().find(|item| {
        matches!(
            &item.content,
            SwitcherContentKind::Lxapp { app_id } | SwitcherContentKind::Page { app_id }
                if app_id == &app.appid
        )
    });
    // A presented browser tab is the main: no lxapp group reads as active.
    let group_active = presented_browser_tab().is_none()
        && this_item
            .map(|item| item.active)
            .unwrap_or_else(|| active_main_lxapp_id().as_deref() == Some(&app.appid));
    // Show this lxapp's own tab pages. The root-only filter hid a guest
    // main's items after navigateToApp, so the sidebar kept drawing home.
    // A terminal/browser root with no matching lxapp item still hides them.
    let show_lxapp_tabs = this_item.is_some() || root.is_none();
    let items = tabbar
        .as_ref()
        .filter(|_| show_lxapp_tabs)
        .map(|tabbar| {
            tabbar
                .visible_items()
                .map(|(index, item)| WindowsShellTabBarItemLayout {
                    index,
                    page_path: item.page_path.clone(),
                    text: item.text.clone().unwrap_or_default(),
                    icon_path: item.icon_path.clone().unwrap_or_default(),
                    badge: item.badge.clone(),
                    has_red_dot: item.has_red_dot,
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut browser_tabs = browser_tabs();
    let declared_browser_tabs = declared_browser_tab_ids();
    browser_tabs.retain(|tab| !declared_browser_tabs.contains(&tab.tab_id));
    let mut auxiliary_items = build_pinned_items(&browser_tabs);
    let declared_lxapps = switcher
        .items
        .iter()
        .filter_map(|item| match &item.content {
            SwitcherContentKind::Lxapp { app_id } | SwitcherContentKind::Page { app_id } => {
                Some(app_id.as_str())
            }
            SwitcherContentKind::Browser | SwitcherContentKind::Native { .. } => None,
        })
        .collect::<HashSet<_>>();
    let group_target_id = this_item
        .map(|item| format!("{AUX_SURFACE_PREFIX}{}", item.surface_id))
        .unwrap_or_else(|| format!("{AUX_LXAPP_PREFIX}{}", app.appid));
    let (mut main_rows, group_order_index) =
        build_surface_switcher_items(switcher_app, &switcher, &group_target_id, &browser_tabs);
    main_rows.extend(
        build_open_lxapp_items(&app.appid)
            .into_iter()
            .filter(|row| {
                auxiliary_lxapp_id(&row.id).is_none_or(|appid| !declared_lxapps.contains(appid))
            }),
    );
    // Tabs without a main of their own (a window with no mains yet) trail the graph's rows.
    browser_tabs.retain(|tab| {
        !switcher
            .items
            .iter()
            .any(|item| lxapp::browser_main_tab_id(&item.surface_id) == Some(tab.tab_id.as_str()))
    });
    main_rows.extend(build_browser_tab_items(browser_tabs));
    record_main_area_rows(
        &main_rows,
        group_order_index,
        &group_target_id,
        this_item
            .map(|item| item.closable)
            .unwrap_or_else(|| main_lxapp_closable(&app.appid)),
    );
    auxiliary_items.extend(main_rows);
    // The global "+" follows the active main provider: browser opens a tab,
    // while a terminal root opens another main workspace. A device-framed
    // runner hosts a single app and never exposes desktop workspace creation.
    let owner_window = owner_window_handle(&switcher_app.appid);
    let device_framed = owner_window.map(window_has_device_frame).unwrap_or(false);
    let frame_status_bar_height = owner_window
        .map(device_frame_status_bar_height)
        .unwrap_or(0);
    let mut show_auxiliary_add = main_workspace_add_target(&switcher).is_some() && !device_framed;
    let mut header_actions = build_sidebar_header_actions(switcher_app);
    let sidebar_has_content = sidebar_content_available(
        !items.is_empty(),
        !auxiliary_items.is_empty(),
        !footer_actions.is_empty(),
        !header_actions.is_empty(),
        show_auxiliary_add,
    );
    if !sidebar_has_content {
        return (None, None);
    }
    // Last-resort chrome mark when the host has no launcher icon yet. Draw
    // time prefers `current_app_icon_path` so Downloads/Settings and About/Exit
    // show the running product, not the framework glyph.
    super::chrome::set_default_icon_path(
        switcher_app
            .platform
            .asset_dir()
            .join("icons")
            .join("lingxia.png")
            .to_string_lossy()
            .into_owned(),
    );
    // Shell chrome shape (sidebar vs bottom) follows the host, not the
    // guest's own tabBar position — a mobile lxapp must not collapse the
    // desktop sidebar into a phone strip.
    let requested_position = tabbar_position(&switcher_app.appid);
    let budget_requires_rail = resolved_shell_budget_requires_rail(Some(switcher_app));
    let (position, force_icon_rail, show_shell_entries) = adaptive_tabbar_projection(
        requested_position,
        size_class,
        device_framed && frame_status_bar_height > 0,
        budget_requires_rail,
        ui_state.rail_overridden,
    );
    if !show_shell_entries {
        // Compact projects only the active lxapp's own tabbar at the bottom.
        // Pins, main-switcher rows and app-owned shell actions have no compact
        // projection and must not leak into that bar.
        auxiliary_items.clear();
        show_auxiliary_add = false;
        header_actions.clear();
    }
    // The bottom bar persists across pages, driven by `is_visible` like the
    // sidebar. Only an item-less bar is dropped on a sub-page, so a stray
    // auxiliary row (open lxapps / browser tabs) can't pop a bottom bar onto
    // one.
    if position == WindowsShellTabBarPosition::Bottom
        && current_tab_index.is_none()
        && items.is_empty()
    {
        return (None, None);
    }
    // `dimension` is the bar's cross-axis size: a sidebar's width, but a bottom
    // bar's *height*. A bottom bar is a compact icon+label strip, so it must not
    // borrow the (much taller) sidebar minimum width.
    // A simulated phone's bar is its host's: the page is told it reaches that far.
    let frame_tab_bar = owner_window.and_then(device_frame_tab_bar);
    let dimension = match position {
        WindowsShellTabBarPosition::Bottom => frame_tab_bar
            .map(|(band, growth, _)| band + growth)
            .unwrap_or_else(|| crate::dpi::px(BOTTOM_TABBAR_CONTENT_HEIGHT)),
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right => {
            persisted_expanded_sidebar_width()
        }
    };
    let desktop_sidebar = matches!(
        position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    );
    let overflow_start_index = tabbar
        .as_ref()
        .map(|tabbar| tabbar.compact_overflow_slot_index())
        .unwrap_or(-1);
    let tabbar_background_transparent = tabbar.as_ref().is_some_and(|tabbar| {
        tabbar.presentation == lxapp::page_chrome::TabBarPresentation::Immersive
    });
    let capsule = owner_window
        .filter(|_| tabbar_background_transparent && !desktop_sidebar)
        .and_then(device_frame_tab_capsule)
        .map(|screen| {
            let dark = app
                .current_page()
                .map_or_else(
                    |_| app.appearance_state().resolved,
                    |page| app.appearance_of(&page),
                )
                .is_dark();
            let mut capsule = super::chrome::WindowsShellTabCapsule::new(
                screen,
                items.len(),
                overflow_start_index,
                lxapp::display_right_to_left(),
                dark,
            );
            capsule.more_open = owner_window
                .is_some_and(|window| crate::window_host::tabbar_overflow_open(window, &app.appid));
            capsule
        });
    let dimension = capsule.map_or(dimension, |capsule| capsule.strip_pixels());
    let capsule_role = |role: lingxia_theme::Role| {
        capsule
            .map(|capsule| lxapp::theme::app_role(&app.appid, role, capsule.is_dark()).0)
            .map(|[r, g, b, _]| u32::from_be_bytes([0, r, g, b]))
    };
    // A touch host's tabs leave the sidebar: they float at the bottom, where
    // the phone had them, and an app rail switches between several mains.
    let touch_host = owner_window
        .map(device_frame_owns_window_controls)
        .unwrap_or(false);
    let single_main = auxiliary_items.is_empty() && !show_auxiliary_add;
    let floating =
        desktop_sidebar && touch_host && size_class == SizeClass::Regular && !items.is_empty();
    // Unless the screen is clearly portrait, or past what the bar holds, the tabs
    // stand in a column at the screen's edge (Apple's iPhone Duo bar
    // placement). It keeps that edge whatever the language, and yields it to
    // a docked aside by moving to the main's other side.
    let tab_column =
        !SHELL_PORTRAIT.load(Ordering::Acquire) || items.len() > FLOATING_TAB_BAR_MAX_ITEMS;
    let column_position = if docked_aside_present(switcher_app) {
        WindowsShellTabBarPosition::Left
    } else {
        WindowsShellTabBarPosition::Right
    };
    // The desktop sidebar is product chrome on the shell palette; the mobile bar takes the
    // roles of the lxapp's theme.
    let resolved_style = app.resolved_tabbar_style();
    let items_api_hidden = desktop_sidebar
        && tabbar.as_ref().is_some_and(|tabbar| {
            tabbar.visibility == lxapp::page_chrome::TabBarVisibilityPreference::Hidden
        });
    let layout = WindowsShellTabBarLayout {
        // Mobile navigation may flip `is_visible` on detail pages. Desktop
        // sidebar chrome is stable; only an explicit API hide affects its
        // child rows, never the sidebar or the parent lxapp tab itself.
        visible: if desktop_sidebar {
            true
        } else {
            tabbar.is_none() || app.tabbar_visible_now()
        },
        position,
        dimension,
        item_offset: match (position, frame_tab_bar) {
            (WindowsShellTabBarPosition::Bottom, Some((_, _, offset))) => offset,
            _ => 0,
        },
        app_name: this_item.map(surface_switcher_title).unwrap_or_else(|| {
            lxapp::lxapp_display_name(&app.appid).unwrap_or(runtime_info.app_name)
        }),
        app_icon_path: {
            let item_icon = || this_item.map(|item| surface_switcher_icon_path(switcher_app, item));
            match lxapp::lxapp_display_icon(&app.appid) {
                // Home is the product: the icon it chose ranks above its row item.
                lxapp::LxAppIcon::File(path) if is_home_lxapp(&app.appid) => path,
                lxapp::LxAppIcon::Product { fallback } => host_app_icon_path()
                    .or_else(item_icon)
                    .or(fallback)
                    .unwrap_or_default(),
                icon => item_icon()
                    .or_else(|| icon.file().map(str::to_string))
                    .unwrap_or_default(),
            }
        },
        group_id: app.appid.clone(),
        group_target_id,
        group_active,
        group_closable: this_item
            .map(|item| item.closable)
            .unwrap_or_else(|| main_lxapp_closable(&app.appid)),
        group_order_index,
        collapsed: ui_state.collapsed && !floating,
        icon_rail: ui_state.icon_rail || force_icon_rail || floating,
        rail_expand_disabled: size_class == SizeClass::Compact,
        tab_rail: false,
        floating: false,
        capsule,
        items_api_hidden,
        items_collapsed: items_api_hidden || items_ui_state.items_collapsed,
        footer_action_height: if desktop_sidebar {
            super::chrome::panel_footer_action_height(dimension, footer_actions)
        } else {
            0
        },
        main_scroll_offset: ui_state.main_scroll_offset,
        footer_action_scroll_row: ui_state.footer_action_scroll_row,
        color: if desktop_sidebar {
            super::style::shell_palette().text_muted
        } else {
            capsule_role(lingxia_theme::Role::Text)
                .or_else(|| resolved_style.map(|style| style.foreground_color.rgba() >> 8))
                .unwrap_or(0x666666)
        },
        selected_color: if desktop_sidebar {
            super::style::shell_palette().accent
        } else {
            resolved_style
                .map(|style| style.selected_foreground_color.rgba() >> 8)
                .unwrap_or(0x1677ff)
        },
        // Transparent bottom bars keep the WebView laid out underneath; a
        // small overlay window draws only the tab items above that content.
        background_color: resolved_style
            .and_then(|style| style.background_color)
            .map(|color| color.rgba() >> 8)
            .or_else(|| capsule_role(lingxia_theme::Role::Surface))
            .unwrap_or(0),
        paint_items_background: false,
        background_transparent: tabbar_background_transparent,
        border_color: resolved_style
            .and_then(|style| style.divider_color)
            .map(|color| color.rgba() >> 8)
            .or_else(|| capsule_role(lingxia_theme::Role::Line))
            .unwrap_or(0),
        // A detail page keeps the lxapp group selected but clears every child
        // selection; group and tabbar-item selection are independent levels.
        selected_index: current_tab_index.map(|index| index as i32).unwrap_or(-1),
        overflow_start_index,
        items,
        auxiliary_items,
        show_auxiliary_add,
        header_actions,
    };
    if !floating {
        return (Some(layout), None);
    }
    let palette = super::style::shell_palette();
    let floating_bar = WindowsShellTabBarLayout {
        // Shown where the phone shows its bar: on a tab page of the presented main.
        visible: group_active && current_tab_index.is_some() && app.tabbar_visible_now(),
        position: if tab_column {
            column_position
        } else {
            WindowsShellTabBarPosition::Bottom
        },
        dimension: if tab_column {
            crate::dpi::px(TAB_COLUMN_WIDTH)
        } else {
            frame_tab_bar
                .map(|(band, growth, _)| band + growth)
                .unwrap_or(0)
                .max(crate::dpi::px(FLOATING_TAB_STRIP_MIN_HEIGHT))
        },
        item_offset: 0,
        color: resolved_style
            .map(|style| style.foreground_color.rgba() >> 8)
            .unwrap_or(palette.text_muted),
        selected_color: resolved_style
            .map(|style| style.selected_foreground_color.rgba() >> 8)
            .unwrap_or(palette.accent),
        paint_items_background: false,
        overflow_start_index: -1,
        collapsed: false,
        icon_rail: false,
        tab_rail: tab_column,
        floating: !tab_column,
        items_api_hidden: false,
        items_collapsed: false,
        footer_action_height: 0,
        auxiliary_items: Vec::new(),
        show_auxiliary_add: false,
        header_actions: Vec::new(),
        ..layout.clone()
    };
    // The rail lists apps only: its own group's pages are already in the bar.
    let rail = (!single_main).then(|| WindowsShellTabBarLayout {
        items: Vec::new(),
        ..layout
    });
    (rail, Some(floating_bar))
}

fn sidebar_content_available(
    has_page_items: bool,
    has_workspace_items: bool,
    has_footer_actions: bool,
    has_header_actions: bool,
    can_add_workspace: bool,
) -> bool {
    has_page_items
        || has_workspace_items
        || has_footer_actions
        || has_header_actions
        || can_add_workspace
}

fn adaptive_tabbar_projection(
    requested: WindowsShellTabBarPosition,
    size_class: SizeClass,
    device_framed: bool,
    budget_requires_rail: bool,
    budget_expanded_by_user: bool,
) -> (WindowsShellTabBarPosition, bool, bool) {
    match size_class {
        SizeClass::Compact
            if !device_framed
                && matches!(
                    requested,
                    WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
                ) =>
        {
            (requested, true, true)
        }
        SizeClass::Compact => (WindowsShellTabBarPosition::Bottom, false, false),
        // A simulated fold or tablet is held to the same width budget as a desktop window.
        SizeClass::Regular
            if budget_requires_rail
                && !budget_expanded_by_user
                && matches!(
                    requested,
                    WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
                ) =>
        {
            (requested, true, true)
        }
        SizeClass::Regular => (requested, false, true),
    }
}

/// User toggle is two-state: expanded <-> icon rail. Fully hidden sidebars are
/// controlled by content-driven auto-hide only.
fn toggle_sidebar(appid: &str) {
    let (size_class, budget_requires_rail) = shell_owner_appid()
        .and_then(|owner| lxapp::try_get(&owner))
        .and_then(|app| app.surface_derived_layout())
        .map(|plan| (plan.size_class, sidebar_budget_requires_rail(&plan)))
        .unwrap_or((SizeClass::Regular, false));
    update_sidebar_ui_state(appid, |state| {
        toggle_sidebar_projection(state, size_class, budget_requires_rail);
    });
    sync_shell_layout(appid);
}

fn toggle_sidebar_projection(
    state: &mut SidebarUiState,
    size_class: SizeClass,
    budget_requires_rail: bool,
) {
    if size_class == SizeClass::Compact {
        return;
    }
    state.collapsed = false;
    if budget_requires_rail {
        let currently_expanded = state.rail_overridden && !state.icon_rail;
        state.rail_overridden = !currently_expanded;
        state.icon_rail = false;
    } else {
        state.rail_overridden = false;
        state.icon_rail = !state.icon_rail;
        // The user has now chosen, so nothing may seed over it later.
        state.seeded = true;
        persist_sidebar_chrome(state.icon_rail);
    }
}

fn active_main_lxapp_id() -> Option<String> {
    let graph_snapshot = shell_owner_appid()
        .and_then(|owner_appid| lxapp::try_get(&owner_appid))
        .map(|owner| owner.surface_switcher_snapshot());
    if let Some(snapshot) = graph_snapshot
        && let Some(active_id) = snapshot.active_surface_id
    {
        return snapshot
            .items
            .into_iter()
            .find(|item| item.surface_id == active_id)
            .and_then(|item| match item.content {
                SwitcherContentKind::Lxapp { app_id } | SwitcherContentKind::Page { app_id } => {
                    Some(app_id)
                }
                SwitcherContentKind::Browser | SwitcherContentKind::Native { .. } => None,
            })
            .filter(|appid| lxapp::open_region(appid) == Some(lxapp::LxAppOpenRegion::Main));
    }
    let appid = lxapp::get_current_lxapp().0;
    (!appid.is_empty() && lxapp::open_region(&appid) == Some(lxapp::LxAppOpenRegion::Main))
        .then_some(appid)
}

fn main_lxapp_closable(appid: &str) -> bool {
    shell_owner_appid()
        .and_then(|owner_appid| lxapp::try_get(&owner_appid))
        .map(|owner| owner.surface_switcher_snapshot())
        .and_then(|snapshot| {
            snapshot.items.into_iter().find(|item| {
                matches!(
                    &item.content,
                    SwitcherContentKind::Lxapp { app_id } if app_id == appid
                )
            })
        })
        .is_some_and(|item| item.closable)
}

fn build_pinned_items(tabs: &[BrowserTabSummary]) -> Vec<WindowsShellAuxiliaryItemLayout> {
    let active_main = active_main_lxapp_id();
    let active_asides: HashSet<String> = shell_owner_appid()
        .and_then(|owner_appid| lxapp::try_get(&owner_appid))
        .and_then(|owner| owner.surface_derived_layout())
        .map(|plan| {
            plan.aside_slots
                .into_iter()
                .filter(|slot| slot.visible)
                .filter_map(|slot| slot.active_child)
                .collect()
        })
        .unwrap_or_default();
    runtime_shell_pins()
        .into_iter()
        .filter_map(|pin| match pin.0 {
            ShellPinTarget::Lxapp { key: appid } => {
                // Registry name when the record has one; `lxapp.json` `appName`
                // is only the fallback inside `lxapp_display_name`.
                let title = lxapp::lxapp_display_name(&appid).unwrap_or_else(|| appid.clone());
                let surface_id = panel_item_for_lxapp(&appid)
                    .map(|(panel_id, _, _)| panel_id)
                    .unwrap_or_else(|| appid.clone());
                Some(WindowsShellAuxiliaryItemLayout {
                    // A Pin is a launch shortcut, not the workspace row that
                    // appears after launch. Keep their identities distinct so
                    // both remain independently paintable and actionable.
                    id: format!("{AUX_PINNED_LXAPP_PREFIX}{appid}"),
                    title,
                    active: active_asides.contains(&surface_id)
                        || (presented_browser_tab().is_none()
                            && active_main.as_deref() == Some(appid.as_str())),
                    pinned: true,
                    closable: false,
                    icon_png: None,
                    icon_path: lxapp_auxiliary_icon_path(&appid),
                    tabs: None,
                })
            }
            ShellPinTarget::Site { id, url, title } => {
                build_pinned_site_item(&id, &url, &title, tabs)
            }
        })
        .collect()
}

/// The switcher's rows in graph order, and where the expanded group sits among them (the
/// end when the graph does not list it). A main browser tab is its browser row, so tabs and
/// lxapp groups interleave as the graph lists them.
fn build_surface_switcher_items(
    owner: &LxApp,
    snapshot: &lingxia_surface::SurfaceSwitcherSnapshot,
    expanded_group_id: &str,
    browser_tabs: &[BrowserTabSummary],
) -> (Vec<WindowsShellAuxiliaryItemLayout>, usize) {
    let mut rows = Vec::with_capacity(snapshot.items.len());
    let mut group_index = None;
    for item in &snapshot.items {
        // The expanded group occupies one switcher slot. Include the
        // root when a guest main is expanded, otherwise home vanishes.
        if format!("{AUX_SURFACE_PREFIX}{}", item.surface_id) == expanded_group_id {
            group_index = Some(rows.len());
            continue;
        }
        match lxapp::browser_main_tab_id(&item.surface_id) {
            None => rows.push(switcher_row(owner, item)),
            Some(tab_id) => {
                if let Some(tab) = browser_tabs.iter().find(|tab| tab.tab_id == tab_id) {
                    rows.push(browser_tab_row(tab.clone(), item.active));
                }
            }
        }
    }
    let group_index = group_index.unwrap_or(rows.len());
    (rows, group_index)
}

fn switcher_row(owner: &LxApp, item: &SurfaceSwitcherItem) -> WindowsShellAuxiliaryItemLayout {
    WindowsShellAuxiliaryItemLayout {
        id: format!("{AUX_SURFACE_PREFIX}{}", item.surface_id),
        title: surface_switcher_title(item),
        active: item.active,
        pinned: false,
        closable: item.closable,
        icon_png: None,
        icon_path: surface_switcher_icon_path(owner, item),
        tabs: match &item.content {
            SwitcherContentKind::Lxapp { app_id } => lxapp_rail_tabs(app_id),
            _ => None,
        },
    }
}

fn surface_switcher_title(item: &SurfaceSwitcherItem) -> String {
    if let SwitcherContentKind::Lxapp { app_id } | SwitcherContentKind::Page { app_id } =
        &item.content
        && !item.title_overridden
        && let Some(title) = lxapp::lxapp_display_name(app_id)
    {
        return title;
    }
    item.title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or(&item.surface_id)
        .to_string()
}

fn surface_switcher_icon_path(owner: &LxApp, item: &SurfaceSwitcherItem) -> String {
    match item.icon.as_ref() {
        Some(SurfaceIcon::Resource { uri }) => {
            let path = Path::new(uri);
            if path.is_absolute() {
                uri.clone()
            } else {
                resolve_asset_path(owner.platform.asset_dir(), uri)
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }
        }
        Some(SurfaceIcon::ProviderAsset { provider, key }) if provider == "lxapp" => {
            lxapp_auxiliary_icon_path(key)
        }
        Some(SurfaceIcon::BuiltIn { name }) if name == "terminal" => owner
            .platform
            .asset_dir()
            .join("icons")
            .join("design")
            .join("icon_terminal.png")
            .to_string_lossy()
            .into_owned(),
        Some(SurfaceIcon::BuiltIn { name }) if name == "browser" => owner
            .platform
            .asset_dir()
            .join("icons")
            .join("design")
            .join("icon_globe.png")
            .to_string_lossy()
            .into_owned(),
        Some(SurfaceIcon::BuiltIn { .. }) | Some(SurfaceIcon::ProviderAsset { .. }) | None => {
            String::new()
        }
    }
}

#[cfg(feature = "browser-runtime")]
fn declared_browser_tab_ids() -> HashSet<String> {
    DECLARED_BROWSER_TABS
        .get()
        .and_then(|tabs| tabs.lock().ok())
        .map(|tabs| tabs.values().cloned().collect())
        .unwrap_or_default()
}

#[cfg(not(feature = "browser-runtime"))]
fn declared_browser_tab_ids() -> HashSet<String> {
    HashSet::new()
}

fn record_main_area_rows(
    rows: &[WindowsShellAuxiliaryItemLayout],
    group_index: usize,
    group_id: &str,
    group_closable: bool,
) {
    let mut recorded = rows
        .iter()
        .map(|row| MainAreaRow {
            row_id: row.id.clone(),
            closable: row.closable,
        })
        .collect::<Vec<_>>();
    recorded.insert(
        group_index.min(recorded.len()),
        MainAreaRow {
            row_id: group_id.to_string(),
            closable: group_closable,
        },
    );
    if let Ok(mut state) = MAIN_AREA_ROWS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        *state = recorded;
    }
}

fn main_area_rows() -> Vec<MainAreaRow> {
    MAIN_AREA_ROWS
        .get()
        .and_then(|state| state.lock().ok())
        .map(|state| state.clone())
        .unwrap_or_default()
}

/// The rows in the core menus' terms.
fn main_area_menu_rows() -> Vec<lingxia_shell::MainRow> {
    main_area_rows()
        .iter()
        .map(|row| lingxia_shell::MainRow {
            id: row.menu_id().to_string(),
            closable: row.closable,
        })
        .collect()
}

/// Close one main-area row through its own provider.
fn close_main_area_row(appid: &str, row_id: &str) {
    if let Some(surface_id) = auxiliary_surface_id(row_id) {
        handle_main_surface_close(appid, surface_id);
    } else if let Some(target_appid) = auxiliary_lxapp_id(row_id) {
        handle_lxapp_auxiliary_close(appid, target_appid);
    } else {
        handle_browser_tab_close(appid, row_id);
    }
}

/// Show one main-area row, as a click on it does.
fn show_main_area_row(appid: &str, row_id: &str) {
    if let Some(surface_id) = auxiliary_surface_id(row_id) {
        handle_main_surface_click(appid, surface_id);
    } else if auxiliary_lxapp_id(row_id).is_none() {
        handle_browser_tab_click(appid, row_id);
    }
}

/// "Close Others" (`below == false`) or "Close Tabs Below" on the row the
/// core menus know as `menu_id`: graph mains and browser tabs alike close
/// through their own providers. A closed main presents its successor even
/// under a browser tab that stays, so the row that was showing comes back if
/// it stays, else the menu's own row.
fn close_main_area_rows(appid: &str, menu_id: &str, below: bool) {
    let rows = main_area_rows();
    let menu_rows = main_area_menu_rows();
    let Some((others, after)) = lingxia_shell::main_rows_close_targets(&menu_rows, menu_id) else {
        return;
    };
    let targets = if below { after } else { others };
    if targets.is_empty() {
        return;
    }
    let surfaces: Vec<String> = rows
        .iter()
        .filter(|row| targets.iter().any(|target| target == row.menu_id()))
        .filter_map(|row| auxiliary_surface_id(&row.row_id).map(str::to_string))
        .collect();
    let (appid, menu_id) = (appid.to_string(), menu_id.to_string());
    super::terminal_panel::ask_to_close_surfaces(&surfaces, move || {
        close_rows(&appid, &menu_id, &rows, &targets);
    });
}

fn close_rows(appid: &str, menu_id: &str, rows: &[MainAreaRow], targets: &[String]) {
    let row_id = |menu_id: &str| {
        rows.iter()
            .find(|row| row.menu_id() == menu_id)
            .map(|row| row.row_id.clone())
    };
    let shown = presented_browser_tab().or_else(|| {
        lxapp::try_get(appid).and_then(|owner| owner.surface_switcher_snapshot().active_surface_id)
    });
    for target in targets {
        if let Some(target_row) = row_id(target) {
            close_main_area_row(appid, &target_row);
        }
    }
    let keep = shown
        .filter(|shown| !targets.contains(shown))
        .unwrap_or_else(|| menu_id.to_string());
    if let Some(keep_row) = row_id(&keep) {
        show_main_area_row(appid, &keep_row);
    }
}

fn build_sidebar_header_actions(app: &LxApp) -> Vec<WindowsShellHeaderActionLayout> {
    if owner_window_handle(&app.appid).is_some_and(window_has_device_frame)
        || tabbar_position(&app.appid) == WindowsShellTabBarPosition::Bottom
    {
        return Vec::new();
    }
    let mut actions = resolved_sidebar_actions_for_placement(app, SidebarActionPlacement::Header)
        .into_iter()
        .map(|item| WindowsShellHeaderActionLayout {
            generation: item.generation,
            id: item.id,
            label: item.label,
            icon_path: resolved_sidebar_action_icon_path(app, item.icon_path.as_deref()),
            disabled: item.disabled,
            source: WindowsShellSidebarActionSource::Runtime,
        })
        .collect::<Vec<_>>();
    if let Some(source) = static_settings_source() {
        // Settings takes one of the two header slots (spec §4.5).
        if actions.len() >= MAX_HEADER_SIDEBAR_ACTIONS {
            let dropped = actions[MAX_HEADER_SIDEBAR_ACTIONS - 1..]
                .iter()
                .map(|action| action.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            // Layouts rebuild per sync pass; warn once per distinct drop.
            static LAST_DROPPED: Mutex<Option<String>> = Mutex::new(None);
            let key = format!("{}:{dropped}", app.appid);
            let mut last = LAST_DROPPED.lock().unwrap_or_else(|err| err.into_inner());
            if last.as_deref() != Some(key.as_str()) {
                log::warn!(
                    "header sidebar actions exceed the slots left beside Settings; dropping {dropped}"
                );
                *last = Some(key);
            }
        }
        actions.insert(
            0,
            WindowsShellHeaderActionLayout {
                generation: 0,
                id: crate::static_settings::STATIC_SETTINGS_ACTION_ID.to_string(),
                label: lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserSettings),
                icon_path: app
                    .platform
                    .asset_dir()
                    .join("icons")
                    .join("design")
                    .join("icon_browser_settings.png")
                    .to_string_lossy()
                    .into_owned(),
                disabled: false,
                source: WindowsShellSidebarActionSource::StaticSettings(source.destination_kind),
            },
        );
        actions.truncate(MAX_HEADER_SIDEBAR_ACTIONS);
    }
    actions
}

// Browser tab rows stay visible independently of pinned shortcuts (a pinned
// site keeps both its grid tile and its row), matching the macOS sidebar.
fn build_browser_tab_items(tabs: Vec<BrowserTabSummary>) -> Vec<WindowsShellAuxiliaryItemLayout> {
    let presented = presented_browser_tab();
    tabs.into_iter()
        .map(|tab| {
            let active = presented.as_deref() == Some(tab.tab_id.as_str());
            browser_tab_row(tab, active)
        })
        .collect()
}

fn browser_tab_row(tab: BrowserTabSummary, active: bool) -> WindowsShellAuxiliaryItemLayout {
    let title = browser_tab_display_title(&tab);
    #[cfg(feature = "browser-runtime")]
    let start_icon = start_page_label(&tab).map(|(_, icon)| icon);
    #[cfg(not(feature = "browser-runtime"))]
    let start_icon: Option<String> = None;
    let icon_png = if start_icon.is_some() {
        None
    } else {
        tab.favicon_png.clone()
    };
    WindowsShellAuxiliaryItemLayout {
        id: tab.tab_id,
        title,
        active,
        pinned: false,
        closable: true,
        icon_png,
        icon_path: start_icon.unwrap_or_default(),
        tabs: None,
    }
}

#[cfg(feature = "browser-shell")]
fn build_pinned_site_item(
    site_id: &str,
    site_url: &str,
    site_title: &str,
    tabs: &[BrowserTabSummary],
) -> Option<WindowsShellAuxiliaryItemLayout> {
    let active_url = presented_browser_tab()
        .and_then(|tab_id| browser_tab_summary(&tab_id))
        .and_then(|tab| tab.current_url)
        .map(|url| lingxia_shell::normalize_site_url(&url));
    let normalized = lingxia_shell::normalize_site_url(site_url);
    let icon_png = tabs.iter().find_map(|tab| {
        tab.current_url
            .as_deref()
            .is_some_and(|url| lingxia_shell::normalize_site_url(url) == normalized)
            .then(|| tab.favicon_png.clone())
            .flatten()
    });
    let title = if site_title.trim().is_empty() {
        site_url.to_string()
    } else {
        site_title.to_string()
    };
    Some(WindowsShellAuxiliaryItemLayout {
        icon_path: lingxia_browser_shell::site_favicon_path(site_url).unwrap_or_default(),
        id: format!("{AUX_SITE_PIN_PREFIX}{site_id}"),
        title,
        active: active_url.as_deref() == Some(normalized.as_str()),
        pinned: true,
        closable: false,
        icon_png,
        tabs: None,
    })
}

#[cfg(not(feature = "browser-shell"))]
fn build_pinned_site_item(
    _site_id: &str,
    _site_url: &str,
    _site_title: &str,
    _tabs: &[BrowserTabSummary],
) -> Option<WindowsShellAuxiliaryItemLayout> {
    None
}

fn build_open_lxapp_items(owner_appid: &str) -> Vec<WindowsShellAuxiliaryItemLayout> {
    let current_appid = active_main_lxapp_id();
    let listed: Vec<lxapp::LxAppRuntimeInfo> = lxapp::list_lxapps()
        .into_iter()
        .filter(|info| info.appid != owner_appid)
        .filter(|info| !is_builtin_browser_appid(&info.appid))
        .filter(|info| matches!(info.status.as_str(), "opening" | "opened"))
        .filter(|info| lxapp::open_region(&info.appid) == Some(lxapp::LxAppOpenRegion::Main))
        // A capsule-closed lxapp keeps its "opened" session (stateful hide)
        // but leaves the navigation stack; the sidebar lists only apps the
        // user still has open.
        .filter(|info| info.in_stack)
        .collect();

    // Populating the list is the trigger for a registry refresh: names and
    // icons change without any package changing, so nothing else would notice.
    // It returns immediately; this paint uses whatever is already cached.
    let appids: Vec<String> = listed.iter().map(|info| info.appid.clone()).collect();
    lxapp::refresh_lxapp_registry(&appids);

    listed
        .into_iter()
        .map(|info| {
            let title = lxapp::lxapp_display_name(&info.appid)
                .or_else(|| Some(info.app_name.clone()).filter(|name| !name.trim().is_empty()))
                .unwrap_or_else(|| info.appid.clone());
            let icon_path = lxapp_auxiliary_icon_path(&info.appid);
            WindowsShellAuxiliaryItemLayout {
                id: format!("{AUX_LXAPP_PREFIX}{}", info.appid),
                title,
                active: presented_browser_tab().is_none()
                    && current_appid.as_deref() == Some(info.appid.as_str()),
                pinned: false,
                closable: main_lxapp_closable(&info.appid),
                icon_png: None,
                icon_path,
                tabs: lxapp_rail_tabs(&info.appid),
            }
        })
        .collect()
}

/// An lxapp's sidebar pages for the collapsed rail's hover panel — what the
/// expanded group would list. `None` when it declares no tab bar or the API
/// hid it; desktop ignores mobile's per-route auto-hide.
fn lxapp_rail_tabs(appid: &str) -> Option<WindowsShellAuxiliaryTabs> {
    let app = lxapp::try_get(appid)?;
    let tabbar = app.get_tabbar()?;
    if tabbar.visibility == lxapp::page_chrome::TabBarVisibilityPreference::Hidden {
        return None;
    }
    let items = tabbar
        .visible_items()
        .map(|(index, item)| WindowsShellTabBarItemLayout {
            index,
            page_path: item.page_path.clone(),
            text: item.text.clone().unwrap_or_default(),
            icon_path: item.icon_path.clone().unwrap_or_default(),
            badge: item.badge.clone(),
            has_red_dot: item.has_red_dot,
        })
        .collect::<Vec<_>>();
    if items.is_empty() {
        return None;
    }
    let current_page = app
        .peek_current_page()
        .unwrap_or_else(|| app.initial_route());
    let current_path = normalize_tab_path(&current_page);
    let selected_index = tabbar
        .items
        .iter()
        .position(|item| normalize_tab_path(&item.page_path) == current_path)
        .map_or(-1, |index| index as i32);
    Some(WindowsShellAuxiliaryTabs {
        app_id: appid.to_string(),
        items,
        selected_index,
    })
}

/// An lxapp's icon file as `lxapp_display_icon` ranks it, with the host
/// product icon drawn for home; `None` leaves the host / LingXia mark.
pub(crate) fn lxapp_icon_path(appid: &str) -> Option<String> {
    match lxapp::lxapp_display_icon(appid) {
        lxapp::LxAppIcon::File(path) => Some(path),
        lxapp::LxAppIcon::Product { fallback } => host_app_icon_path().or(fallback),
        lxapp::LxAppIcon::Default => None,
    }
}

fn host_app_icon_path() -> Option<String> {
    if let Some(path) = crate::app_icon::current_chrome_icon_path() {
        return Some(path.to_string_lossy().into_owned());
    }
    crate::app_icon::current_app_icon_path()
        .map(|path| path.to_string_lossy().into_owned())
        .filter(|path| !path.is_empty())
}

/// Sidebar row icon for an open lxapp: [`lxapp_icon_path`], else the icon of
/// its configured surface/panel slot (matching the panel footer action), else
/// empty so the row falls back to the host / LingXia mark.
fn lxapp_auxiliary_icon_path(appid: &str) -> String {
    if let Some(icon) = lxapp_icon_path(appid) {
        return icon;
    }
    let panel_icon = lingxia_host_config::app_config()
        .and_then(|config| config.panels.as_ref().cloned())
        .and_then(|panels| {
            panels.items.into_iter().find_map(|item| {
                (item.content.kind.is_lxapp()
                    && item.content.app_id == appid
                    && !item.icon.trim().is_empty())
                .then_some(item.icon)
            })
        });
    let Some(panel_icon) = panel_icon else {
        return String::new();
    };
    shell_owner_appid()
        .and_then(|owner_appid| lxapp::try_get(&owner_appid))
        .and_then(|owner| resolve_asset_path(owner.platform.asset_dir(), &panel_icon))
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or(panel_icon)
}

fn auxiliary_lxapp_id(raw: &str) -> Option<&str> {
    raw.strip_prefix(AUX_PINNED_LXAPP_PREFIX)
        .or_else(|| raw.strip_prefix(AUX_LXAPP_PREFIX))
        .map(str::trim)
        .filter(|appid| !appid.is_empty())
}

fn auxiliary_surface_id(raw: &str) -> Option<&str> {
    raw.strip_prefix(AUX_SURFACE_PREFIX)
        .map(str::trim)
        .filter(|surface_id| !surface_id.is_empty())
}

fn set_lxapp_pin_with_limit(owner_appid: &str, appid: &str, pinned: bool) -> bool {
    if pinned && is_home_lxapp(appid) {
        log::warn!("ignoring Pin request for home lxapp '{appid}'");
        return false;
    }
    match lingxia_shell::set_pinned(
        ShellPinTarget::Lxapp {
            key: appid.to_string(),
        },
        pinned,
    ) {
        Ok(_) => true,
        Err(lingxia_shell::ShellError::LimitReached { .. }) => {
            show_pin_limit_message(owner_appid);
            false
        }
        Err(error) => {
            log::warn!("failed to update lxapp Pin '{appid}': {error}");
            false
        }
    }
}

fn is_home_lxapp(appid: &str) -> bool {
    lingxia_host_config::home_app_id().is_some_and(|home| home == appid)
        || lxapp::try_get(appid).is_some_and(|app| app.runtime_info().is_home)
}

fn is_lxapp_pinned(appid: &str) -> bool {
    if is_home_lxapp(appid) {
        return false;
    }
    lingxia_shell::is_pinned(&ShellPinTarget::Lxapp {
        key: appid.to_string(),
    })
    .unwrap_or(false)
}

fn show_pin_limit_message(appid: &str) {
    let title = lingxia_logic::i18n::t(lingxia_logic::I18nKey::ShellPinLimitTitle);
    let message = lingxia_logic::i18n::t(lingxia_logic::I18nKey::ShellPinLimitMessage);
    if let Some(window) = owner_window_handle(appid) {
        crate::window_host::show_shell_notice(window, title, message);
    }
}

fn show_lxapp_unavailable_notice(status: lxapp::LxAppStatus) {
    let title = lingxia_logic::i18n::t(lingxia_logic::I18nKey::LxappUnavailableTitle);
    let message = match status {
        lxapp::LxAppStatus::Maintain => {
            lingxia_logic::i18n::t(lingxia_logic::I18nKey::LxappUnavailableMaintain)
        }
        lxapp::LxAppStatus::Suspended => {
            lingxia_logic::i18n::t(lingxia_logic::I18nKey::LxappUnavailableSuspended)
        }
        _ => return,
    };
    let window = lingxia_host_config::home_app_id().and_then(owner_window_handle);
    if let Some(window) = window {
        crate::window_host::show_shell_notice(window, title, message);
    }
}

#[cfg(feature = "browser-shell")]
fn auxiliary_site_pin(raw: &str) -> Option<(String, String, String)> {
    let id = raw
        .strip_prefix(AUX_SITE_PIN_PREFIX)
        .map(str::trim)
        .filter(|id| !id.is_empty())?;
    let pin = lingxia_shell::site_pin_for_id(id).ok()??;
    match pin.0 {
        ShellPinTarget::Site { id, url, title } => Some((id, url, title)),
        ShellPinTarget::Lxapp { .. } => None,
    }
}

/// Sidebar row title for a browser tab: page title, else the URL host,
/// else localized "New Tab".
fn browser_tab_display_title(tab: &BrowserTabSummary) -> String {
    #[cfg(feature = "browser-runtime")]
    if let Some((title, _)) = start_page_label(tab) {
        return title;
    }
    if let Some(title) = tab
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
    {
        return title.to_string();
    }
    if let Some(host) = tab.current_url.as_deref().and_then(url_host) {
        return host;
    }
    lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserNewTab)
}

fn url_host(url: &str) -> Option<String> {
    let (_, rest) = url.trim().split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or(authority).trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

pub(crate) fn set_runtime_sidebar_actions(items: &[ResolvedShellSidebarAction]) -> bool {
    let state = RUNTIME_SIDEBAR_ACTIONS.get_or_init(|| Mutex::new(None));
    if let Ok(mut state) = state.lock() {
        *state = Some(items.to_vec());
    } else {
        return false;
    }
    if let Some(owner_appid) = shell_owner_appid() {
        sync_shell_layout(&owner_appid);
    }
    true
}

fn runtime_sidebar_actions() -> Option<Vec<ResolvedShellSidebarAction>> {
    let cached = RUNTIME_SIDEBAR_ACTIONS
        .get()
        .and_then(|state| state.lock().ok())
        .and_then(|state| state.clone());
    if cached.is_some() {
        lingxia_shell::resolved_sidebar_actions().ok().or(cached)
    } else {
        None
    }
}

fn build_footer_actions(app: &LxApp) -> Vec<WindowsShellFooterActionLayout> {
    // Footer actions are desktop sidebar affordances. A mobile presentation —
    // the device-framed runner or a phone-style bottom tab bar — never
    // shows them (matching the mobile platforms).
    if owner_window_handle(&app.appid).is_some_and(window_has_device_frame)
        || tabbar_position(&app.appid) == WindowsShellTabBarPosition::Bottom
    {
        return Vec::new();
    }
    resolved_sidebar_actions_for_placement(app, SidebarActionPlacement::Footer)
        .into_iter()
        .map(|item| WindowsShellFooterActionLayout {
            generation: item.generation,
            id: item.id,
            label: item.label,
            value: item.value,
            icon_path: resolved_sidebar_action_icon_path(app, item.icon_path.as_deref()),
            disabled: item.disabled,
            source: WindowsShellSidebarActionSource::Runtime,
        })
        .collect()
}

static STATIC_SETTINGS_SOURCE: OnceLock<
    Mutex<Option<crate::static_settings::WindowsStaticSettingsSource>>,
> = OnceLock::new();
static HOST_RUNTIME: OnceLock<lingxia::RuntimeInfo> = OnceLock::new();

pub(crate) fn configure_static_settings_source(
    destination: Option<&lingxia_host_config::SettingsDestination>,
    runtime: &lingxia::RuntimeInfo,
) {
    let _ = HOST_RUNTIME.set(runtime.clone());
    let source = crate::static_settings::WindowsStaticSettingsSource::from_destination(destination);
    let state = STATIC_SETTINGS_SOURCE.get_or_init(|| Mutex::new(None));
    if let Ok(mut state) = state.lock() {
        *state = source;
    }
    if let Some(owner_appid) = shell_owner_appid() {
        sync_shell_layout(&owner_appid);
    }
}

fn static_settings_source() -> Option<crate::static_settings::WindowsStaticSettingsSource> {
    STATIC_SETTINGS_SOURCE
        .get()
        .and_then(|state| state.lock().ok())
        .and_then(|state| *state)
}

fn activate_static_settings(item_id: &str) -> bool {
    static_settings_source().is_some_and(|source| {
        HOST_RUNTIME.get().is_some_and(|runtime| {
            source.activate(
                item_id,
                || runtime.resolve_settings_destination(),
                present_static_settings_resolution,
            )
        })
    })
}

/// Every resolved destination is already open, the browser one as its control surface.
fn present_static_settings_resolution(_resolution: lingxia::SettingsDestinationResolution) {}

fn resolved_sidebar_actions_for_placement(
    _app: &LxApp,
    placement: SidebarActionPlacement,
) -> Vec<ResolvedShellSidebarAction> {
    runtime_sidebar_actions()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| {
            item.placement == placement
                && crate::static_settings::WindowsStaticSettingsSource::accepts_runtime_action(
                    &item.id,
                )
        })
        .collect()
}

fn resolved_sidebar_action_icon_path(app: &LxApp, icon: Option<&str>) -> String {
    let Some(icon) = icon else {
        return String::new();
    };
    resolve_asset_path(app.platform.asset_dir(), icon)
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|| icon.to_string())
}

pub(crate) fn set_runtime_shell_pins(items: &[ShellPin]) -> bool {
    let state = RUNTIME_SHELL_PINS.get_or_init(|| Mutex::new(Vec::new()));
    let Ok(mut state) = state.lock() else {
        return false;
    };
    *state = items.to_vec();
    drop(state);
    if let Some(owner_appid) = shell_owner_appid() {
        sync_shell_layout(&owner_appid);
    }
    true
}

fn runtime_shell_pins() -> Vec<ShellPin> {
    RUNTIME_SHELL_PINS
        .get()
        .and_then(|state| state.lock().ok())
        .map(|state| state.clone())
        .unwrap_or_default()
}

fn shell_surface_is_active(surface_id: &str) -> bool {
    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    lxapp::try_get(&owner_appid)
        .and_then(|owner| owner.surface_derived_layout())
        .is_some_and(|plan| {
            plan.aside_slots.iter().any(|slot| {
                slot.visible
                    && slot.active_child.as_deref() == Some(surface_id)
                    && slot.children.iter().any(|child| child == surface_id)
            })
        })
}

fn shell_surface_in_graph(surface_id: &str) -> bool {
    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    lxapp::try_get(&owner_appid)
        .and_then(|owner| owner.surface_derived_layout())
        .is_some_and(|plan| plan.asides.iter().any(|aside| aside.id == surface_id))
}

/// Native host panels are not owned by the platform WebView presenter, so the
/// SDK reconciles the native aside slot here. Main providers use an explicit
/// two-phase handoff: the incoming provider becomes paintable before the old
/// native main is hidden. Hiding mains from this plan callback would expose an
/// empty content card while a WebView is still becoming ready.
pub(crate) fn apply_windows_layout_plan(plan: &LayoutPresentationPlan) {
    reconcile_lxapp_main_from_layout(plan);
    sync_lxapp_aside_navigation();

    let native_slot = plan
        .aside_slots
        .iter()
        .find(|slot| slot.kind == SlotKind::Native);
    let active = native_slot.filter(|slot| slot.visible).and_then(|slot| {
        slot.active_child
            .as_deref()
            .or_else(|| slot.children.last().map(String::as_str))
    });
    let edge = native_slot.and_then(|slot| slot.edge);
    let overlay = native_slot.is_some_and(|slot| slot.visible && slot.overlay);

    let mut native_panels = lingxia_host_config::app_config()
        .and_then(|config| config.panels.as_ref().cloned())
        .map(|panels| {
            panels
                .items
                .into_iter()
                .filter_map(|item| {
                    (!item.content.kind.is_lxapp()).then_some(TerminalPanelRequest {
                        panel_id: item.id,
                        label: item.label,
                        position: item.edge.position(lxapp::display_right_to_left()),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if lingxia_host_config::terminal_enabled()
        && !native_panels
            .iter()
            .any(|request| request.panel_id == SHELL_TERMINAL_SURFACE_ID)
    {
        native_panels.push(TerminalPanelRequest {
            panel_id: SHELL_TERMINAL_SURFACE_ID.to_string(),
            label: lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalTitle),
            position: lingxia_host_config::PanelPosition::Bottom,
        });
    }
    if let Some(slot) = native_slot {
        // Keyed terminal ids are runtime-owned and therefore absent from the
        // YAML panel list; keep them in the renderer's reconciliation set.
        let position = slot
            .edge
            .map(panel_position_from_edge)
            .unwrap_or(lingxia_host_config::PanelPosition::Bottom);
        let label = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalTitle);
        for panel_id in &slot.children {
            if !native_panels
                .iter()
                .any(|request| request.panel_id == *panel_id)
            {
                native_panels.push(TerminalPanelRequest {
                    panel_id: panel_id.clone(),
                    label: label.clone(),
                    position,
                });
            }
        }
    }

    for mut request in native_panels {
        // Declared as a side panel, opened in the main area.
        if plan.active_main_id.as_deref() == Some(request.panel_id.as_str()) {
            continue;
        }
        if Some(request.panel_id.as_str()) == active {
            if let Some(edge) = edge {
                request.position = panel_position_from_edge(edge);
            }
            present_terminal_from_layout(request, overlay);
        } else if is_panel_visible(&request.panel_id)
            && let Err(err) = hide_host_panel(&request.panel_id)
        {
            log::warn!(
                "failed to hide non-admitted native aside {}: {err}",
                request.panel_id
            );
        }
    }
    if let Some(owner_appid) = shell_owner_appid() {
        // `sync_shell_layout` re-enters the surface commit (its width sync
        // calls `set_layout_metrics` -> `commit`). Re-applying a plan from
        // inside its own application re-derives the graph before this pass
        // has finished reconciling it, and after an aside-to-main promotion
        // that nested commit re-seeds the shell owner as the active main and
        // tears the promoted lxapp down. Sync only the layouts here; the
        // width is already published by the resize/presentation path.
        sync_related_shell_layouts(&owner_appid);
    }
}

fn active_main_lxapp(plan: &LayoutPresentationPlan) -> Option<&str> {
    let active_id = plan.active_main_id.as_deref()?;
    let item = plan
        .main_switcher
        .items
        .iter()
        .find(|item| item.surface_id == active_id)?;
    match &item.content {
        SwitcherContentKind::Lxapp { app_id } => Some(app_id),
        SwitcherContentKind::Page { .. }
        | SwitcherContentKind::Browser
        | SwitcherContentKind::Native { .. } => None,
    }
}

/// Hides a native main still covering a page that was just presented. A first open commits its
/// layout before the page exists, and none follows once it does.
pub(crate) fn uncover_lxapp_main(webtag: &WebTag) {
    let Some(plan) = shell_owner_appid()
        .and_then(|appid| lxapp::try_get(&appid))
        .and_then(|owner| owner.surface_derived_layout())
    else {
        return;
    };
    // A page of an app behind the terminal may navigate; that covers nothing.
    if let Some(active_id) = plan.active_main_id.as_deref()
        && active_main_lxapp(&plan) == Some(webtag.extract_appid().as_str())
    {
        hide_native_main_panels_except(&plan.main_switcher, active_id);
    }
}

/// Lxapp mains are runtime-owned, so the generic Windows surface presenter
/// cannot look them up in its page/native provider registry. Reconcile them
/// from the same authoritative plan here, just as native asides are reconciled
/// below; otherwise `Surface.show()` changes the switcher graph while leaving
/// the old controller in the physical workspace.
fn reconcile_lxapp_main_from_layout(plan: &LayoutPresentationPlan) {
    let Some(active_id) = plan.active_main_id.as_deref() else {
        return;
    };
    // A main browser tab is shown because the graph made it active, never on the shell's own.
    #[cfg(feature = "browser-runtime")]
    if let Some(tab_id) = lxapp::browser_main_tab_id(active_id) {
        drop_lxapp_main_activation_unless(None);
        if presented_browser_tab().as_deref() != Some(tab_id) {
            let owner = shell_owner_appid()
                .unwrap_or_else(|| lingxia_browser::BUILTIN_BROWSER_APPID.to_string());
            present_browser_tab_when_ready(&owner, tab_id.to_string());
        }
        return;
    }
    let Some(app_id) = active_main_lxapp(plan) else {
        return;
    };
    drop_lxapp_main_activation_unless(Some(app_id));
    let Some(app) = lxapp::try_get(app_id) else {
        return;
    };
    // A first open activates before its page WebView exists: the ask waits for
    // `lxapp_main_shown`.
    let page_ready = app
        .current_page()
        .ok()
        .or_else(|| app.get_page(&app.initial_route()))
        .is_some_and(|page| {
            lingxia_webview::platform::windows::find_webview_handler(&page.webtag()).is_some()
        });
    if !page_ready {
        log::debug!("lxapp main not ready to reconcile yet: {app_id}");
        return;
    }
    let requested = take_lxapp_main_activation(app_id);
    let explicitly_requested = requested.is_some();
    let physical_matches = crate::window_host::has_main_on_screen(app_id);
    // A web host's browser is its own main area, outside the graph's mains.
    #[cfg(feature = "browser-runtime")]
    let browser_covering = presented_browser_tab().is_some();
    #[cfg(feature = "browser-runtime")]
    if browser_covering && SELF_BROWSER_HOST.load(Ordering::Acquire) {
        return;
    }
    #[cfg(not(feature = "browser-runtime"))]
    let browser_covering = false;
    let LxappMainFocus::Focus { present } =
        lxapp_main_focus_action(physical_matches, explicitly_requested, browser_covering)
    else {
        hide_native_main_panels_except(&plan.main_switcher, active_id);
        return;
    };
    // Every main browser tab has a main of its own: with an lxapp main active,
    // a browser still on screen is stale.
    #[cfg(feature = "browser-runtime")]
    if browser_covering {
        clear_browser_presentation();
    }
    if present && !present_current_lxapp_main(&app) {
        log::warn!("failed to reconcile Windows lxapp main from layout: {app_id}");
        return;
    }
    // A native main draws over the page, which may have been the right one all along.
    hide_native_main_panels_except(&plan.main_switcher, active_id);
    if let Some(raises) = requested {
        answer_lxapp_main_activation(app_id, raises);
    }
}

/// What an lxapp-main layout commit should do once the page WebView exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LxappMainFocus {
    Skip,
    Focus { present: bool },
}

fn lxapp_main_focus_action(
    physical_matches: bool,
    explicitly_requested: bool,
    browser_covering: bool,
) -> LxappMainFocus {
    if physical_matches && !browser_covering && !explicitly_requested {
        return LxappMainFocus::Skip;
    }
    LxappMainFocus::Focus {
        present: !physical_matches || browser_covering,
    }
}

fn present_terminal_from_layout(request: TerminalPanelRequest, overlay: bool) {
    let position = panel_position(request.position);
    let word = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalTitle);
    let title = Some(request.label.trim())
        .filter(|label| !label.is_empty())
        .unwrap_or(&word);
    match super::terminal_panel::show_existing_windows_terminal_panel(
        &request.panel_id,
        title,
        position,
    ) {
        Ok(true) => {
            #[cfg(feature = "terminal-runtime")]
            super::terminal_panel::set_terminal_panel_presentation(&request.panel_id, false);
            super::terminal_panel::set_terminal_panel_maximized(&request.panel_id, overlay);
            return;
        }
        Ok(false) => {}
        Err(err) => {
            log::warn!(
                "failed to restore Windows native aside {}: {err}",
                request.panel_id
            );
            return;
        }
    }
    if let Err(err) =
        super::terminal_panel::open_windows_terminal_panel(&request.panel_id, title, position)
    {
        log::warn!(
            "failed to show Windows native aside {}: {err}",
            request.panel_id
        );
    } else {
        #[cfg(feature = "terminal-runtime")]
        super::terminal_panel::set_terminal_panel_presentation(&request.panel_id, false);
        super::terminal_panel::set_terminal_panel_maximized(&request.panel_id, overlay);
    }
}

fn panel_position_from_edge(edge: Edge) -> lingxia_host_config::PanelPosition {
    match edge {
        Edge::Left => lingxia_host_config::PanelPosition::Left,
        Edge::Right => lingxia_host_config::PanelPosition::Right,
        Edge::Top => lingxia_host_config::PanelPosition::Top,
        Edge::Bottom => lingxia_host_config::PanelPosition::Bottom,
    }
}

pub(crate) fn handle_managed_aside_event(event: WindowsAsidePanelEvent) {
    match event {
        WindowsAsidePanelEvent::TabClick { surface_id, .. } => {
            if let Some(owner_appid) = shell_owner_appid()
                && let Some(owner) = lxapp::try_get(&owner_appid)
            {
                owner.focus_shell_surface(&surface_id);
            }
        }
        WindowsAsidePanelEvent::TabClose { surface_id, .. } => {
            close_managed_aside_child(&surface_id);
        }
        WindowsAsidePanelEvent::Collapse { panel_id } => {
            if let Some(owner_appid) = shell_owner_appid()
                && let Some(owner) = lxapp::try_get(&owner_appid)
            {
                owner.set_shell_slot_collapsed(aside_slot_kind(&panel_id), true);
            }
        }
        WindowsAsidePanelEvent::Restore { panel_id } => {
            if let Some(owner_appid) = shell_owner_appid()
                && let Some(owner) = lxapp::try_get(&owner_appid)
            {
                owner.set_shell_slot_collapsed(aside_slot_kind(&panel_id), false);
            }
        }
        WindowsAsidePanelEvent::ToggleMaximize { panel_id } => {
            if let Some(owner_appid) = shell_owner_appid()
                && let Some(owner) = lxapp::try_get(&owner_appid)
            {
                let kind = aside_slot_kind(&panel_id);
                owner.set_shell_slot_maximized(kind, !owner.shell_slot_maximized(kind));
            }
        }
        WindowsAsidePanelEvent::NavBack { panel_id }
            if panel_id == lingxia_windows_contract::ASIDE_PANEL_ID =>
        {
            lxapp_aside_navigation_click("back");
        }
        WindowsAsidePanelEvent::NavHome { panel_id }
            if panel_id == lingxia_windows_contract::ASIDE_PANEL_ID =>
        {
            lxapp_aside_navigation_click("home");
        }
        WindowsAsidePanelEvent::NavRefresh { panel_id }
            if panel_id == lingxia_windows_contract::ASIDE_PANEL_ID =>
        {
            lxapp_aside_navigation_click("refresh");
        }
        WindowsAsidePanelEvent::TabBarClick { panel_id, index }
            if panel_id == lingxia_windows_contract::ASIDE_PANEL_ID =>
        {
            if let Some(app) = lxapp_aside_active_app() {
                let _ = app.on_lxapp_event(LxAppUiEventType::TabBarClick, index.to_string());
            }
        }
        WindowsAsidePanelEvent::NavBack { .. }
        | WindowsAsidePanelEvent::NavHome { .. }
        | WindowsAsidePanelEvent::NavRefresh { .. }
        | WindowsAsidePanelEvent::TabBarClick { .. }
        | WindowsAsidePanelEvent::NavForward { .. }
        | WindowsAsidePanelEvent::NavReload { .. } => {}
    }
}

/// Ctrl+Alt+\: collapse the lxapp aside slot, or bring it back. Returns
/// whether there was a slot to toggle.
pub(crate) fn toggle_lxapp_aside_from_keyboard() -> bool {
    shell_owner_appid()
        .and_then(|owner_appid| lxapp::try_get(&owner_appid))
        .and_then(|owner| owner.toggle_shell_slot_collapsed("lxapp"))
        .is_some()
}

/// Escape inside a maximized aside: take it back to its dock. Returns
/// whether a slot was maximized.
pub(crate) fn restore_maximized_aside_from_keyboard() -> bool {
    shell_owner_appid()
        .and_then(|owner_appid| lxapp::try_get(&owner_appid))
        .is_some_and(|owner| owner.restore_shell_maximized_slot())
}

/// Alt+Left: pops the page stack of the side panel or of the main area, where the page there
/// offers Back. Returns whether it did.
pub(crate) fn go_back_from_keyboard(in_side_panel: bool) -> bool {
    #[cfg(feature = "browser-runtime")]
    if !in_side_panel && let Some(tab_id) = presented_browser_tab() {
        browser_go_back(&tab_id);
        return true;
    }
    let app = if in_side_panel {
        lxapp_aside_active_app()
    } else {
        active_main_lxapp_id().and_then(|appid| lxapp::try_get(&appid))
    };
    app.is_some_and(|app| {
        let offers = (app.current_page())
            .is_ok_and(|page| app.get_navbar_state(&page.path()).show_back_button);
        if offers {
            let _ = app.on_lxapp_event(LxAppUiEventType::NavigationClick, "back".to_string());
        }
        offers
    })
}

/// The lxapp the lxapp aside slot is showing, if any.
fn lxapp_aside_active_app() -> Option<Arc<LxApp>> {
    let owner = lxapp::try_get(&shell_owner_appid()?)?;
    let plan = owner.surface_derived_layout()?;
    let slot = plan
        .aside_slots
        .iter()
        .find(|slot| slot.kind == SlotKind::Panel && slot.visible)?;
    let surface_id = slot
        .active_child
        .as_deref()
        .or_else(|| slot.children.last().map(String::as_str))?;
    let appid = match panel_target_for_id(surface_id) {
        Some(PanelTarget::LxApp { appid, .. }) => appid,
        // Runtime (undeclared) lxapp asides use appId as their surface id.
        _ => surface_id.to_string(),
    };
    lxapp::try_get(&appid)
}

fn lxapp_aside_navigation_click(action: &str) {
    if let Some(app) = lxapp_aside_active_app() {
        let _ = app.on_lxapp_event(LxAppUiEventType::NavigationClick, action.to_string());
    }
}

/// Publish the lxapp aside's navigation bar for the page its active child
/// shows. Like the macOS aside bar it shows only while Back or Home has
/// somewhere to go, or the page offers Refresh: at the stack root the slot
/// tab already names the app.
fn sync_lxapp_aside_navigation() {
    let app = lxapp_aside_active_app();
    let navigation = app.as_deref().and_then(|app| {
        let path = app.current_page().ok()?.path();
        let navbar = build_navigation_bar_layout(app, &path);
        lxapp_aside_shows_navigation(&navbar).then_some(
            lingxia_windows_contract::WindowsAsidePanelNavigation {
                show_home_button: navbar.show_home_button && !navbar.show_back_button,
                title: navbar.title,
                background_color: navbar.background_color,
                text_color: navbar.text_color,
                show_back_button: navbar.show_back_button,
                show_refresh_button: navbar.show_refresh_button,
            },
        )
    });
    let tabbar = app.as_deref().and_then(lxapp_aside_tabbar);
    let tabbar_changed = lingxia_windows_contract::set_aside_panel_tabbar(
        lingxia_windows_contract::ASIDE_PANEL_ID,
        tabbar,
    );
    if lingxia_windows_contract::set_aside_panel_navigation(
        lingxia_windows_contract::ASIDE_PANEL_ID,
        navigation,
    ) | tabbar_changed
    {
        // The bar's height moves the aside's webview, not just its chrome.
        crate::window_host::sync_active_host_layout();
        lingxia_windows_contract::refresh_aside_panel(lingxia_windows_contract::ASIDE_PANEL_ID);
    }
}

/// The narrow form of the lxapp aside's tabBar row: every item in a menu,
/// the current one checked.
/// The side panel tabs that did not fit its strip; picking one shows it.
fn show_aside_tab_overflow_menu(
    panel_id: &str,
    surface_ids: Vec<String>,
    titles: Vec<String>,
    screen_x: i32,
    screen_y: i32,
) {
    if surface_ids.is_empty() || surface_ids.len() != titles.len() {
        return;
    }
    let Some(window) = shell_owner_appid().and_then(|appid| owner_window_handle(&appid)) else {
        return;
    };
    let checked = vec![false; titles.len()];
    let panel_id = panel_id.to_string();
    super::context_menu::show_context_menu_checked(
        window,
        (screen_x, screen_y),
        titles,
        checked,
        Arc::new(move |slot| {
            if let Some(surface_id) = surface_ids.get(slot).cloned() {
                dispatch_aside_panel_event(WindowsAsidePanelEvent::TabClick {
                    panel_id: panel_id.clone(),
                    surface_id,
                });
            }
        }),
    );
}

fn show_lxapp_aside_tabbar_menu(panel_id: &str, screen_x: i32, screen_y: i32) {
    let Some(tabbar) = lingxia_windows_contract::aside_panel_tabbar(panel_id) else {
        return;
    };
    let Some(window) = shell_owner_appid().and_then(|appid| owner_window_handle(&appid)) else {
        return;
    };
    let labels = tabbar
        .items
        .iter()
        .map(|(_, label)| label.clone())
        .collect();
    let checked = tabbar
        .items
        .iter()
        .map(|(index, _)| *index == tabbar.selected_index)
        .collect();
    let indices: Vec<i32> = tabbar.items.iter().map(|(index, _)| *index).collect();
    let panel_id = panel_id.to_string();
    super::context_menu::show_context_menu_checked(
        window,
        (screen_x, screen_y),
        labels,
        checked,
        Arc::new(move |slot| {
            if let Some(index) = indices.get(slot).copied() {
                dispatch_aside_panel_event(WindowsAsidePanelEvent::TabBarClick {
                    panel_id: panel_id.clone(),
                    index,
                });
            }
        }),
    );
}

/// The lxapp aside's tabBar while its page is a tab page with somewhere else
/// to go; the same items and selection the sidebar group shows for a main.
/// Read from the app's own tabBar: `build_tab_bar_layout` is the sidebar,
/// which an aside never enters.
fn lxapp_aside_tabbar(app: &LxApp) -> Option<lingxia_windows_contract::WindowsAsidePanelTabBar> {
    let tabbar = app.get_tabbar()?;
    if !app.tabbar_visible_now() {
        return None;
    }
    // An item without `text` (icon only) still needs a label in a text-only
    // row and in the menu, where an empty label would read as a separator:
    // the page's configured title, else its page name.
    let items: Vec<(i32, String)> = tabbar
        .visible_items()
        .map(|(index, item)| (index as i32, aside_tabbar_item_label(app, item)))
        .collect();
    if items.len() < 2 {
        return None;
    }
    // Selection follows the page shown, like the sidebar's.
    let current_path = app
        .peek_current_page()
        .unwrap_or_else(|| app.initial_route());
    let target = normalize_tab_path(&current_path);
    let selected_index = tabbar
        .items
        .iter()
        .position(|item| normalize_tab_path(&item.page_path) == target)
        .map_or(-1, |index| index as i32);
    // As the sidebar: product chrome on the shell palette.
    Some(lingxia_windows_contract::WindowsAsidePanelTabBar {
        items,
        selected_index,
        color: None,
        selected_color: None,
    })
}

/// The label of a tabBar item in the aside's text-only row: its text, else
/// the page title from the manifest, else the page name.
fn aside_tabbar_item_label(app: &LxApp, item: &lxapp::tabbar::TabBarItem) -> String {
    if let Some(text) = item
        .text
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return text.to_string();
    }
    if !item.page_path.is_empty() {
        let title = app.get_navbar_state(&item.page_path).title();
        let title = title.trim();
        if !title.is_empty() {
            return title.to_string();
        }
    }
    item.page
        .rsplit('/')
        .find(|segment| !segment.is_empty())
        .unwrap_or(&item.page)
        .to_string()
}

fn lxapp_aside_shows_navigation(navbar: &WindowsShellNavigationBarLayout) -> bool {
    navbar.visible
        && (navbar.show_back_button || navbar.show_home_button || navbar.show_refresh_button)
}

/// Slot kind behind a well-known aside panel id. The lxapp and browser
/// panels are two hosts of the ONE side panel slot.
fn aside_slot_kind(panel_id: &str) -> &'static str {
    match panel_id {
        lingxia_windows_contract::ASIDE_PANEL_ID => "panel",
        _ => "native",
    }
}

/// Whether `surface_id` is a URL tab of the side panel (not an lxapp child).
fn is_browser_aside_surface(surface_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    {
        lingxia_platform::windows::windows_aside_browser_tab_id(surface_id).is_some()
    }
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = surface_id;
        false
    }
}

fn close_managed_aside_child(surface_id: &str) {
    let Some(owner_appid) = shell_owner_appid() else {
        return;
    };
    if let Some(owner) = lxapp::try_get(&owner_appid) {
        owner.unregister_host_aside(surface_id);
    }
    if surface_id == SHELL_TERMINAL_SURFACE_ID {
        if let Err(error) = hide_host_panel(surface_id) {
            log::warn!("failed to close shell terminal: {error}");
        }
        return;
    }
    match panel_target_for_id(surface_id) {
        Some(PanelTarget::LxApp { appid, .. }) => {
            if let Err(err) = lxapp::close_lxapp(&appid) {
                log::warn!("failed to close Windows lxapp aside {appid}: {err}");
            }
        }
        Some(PanelTarget::Terminal(_)) => {
            if let Err(err) = hide_host_panel(surface_id) {
                log::warn!("failed to close Windows native aside {surface_id}: {err}");
            }
        }
        None => {
            // Runtime (undeclared) lxapp asides use appId as their surface id.
            if let Err(err) = lxapp::close_lxapp(surface_id) {
                log::warn!("failed to close Windows runtime aside {surface_id}: {err}");
            }
        }
    }
}

#[derive(Clone)]
enum AsideTabMenuAction {
    OpenInMain,
    #[cfg(feature = "browser-shell")]
    TogglePin,
    #[cfg(feature = "browser-runtime")]
    CopyLink,
    More {
        token: String,
    },
    Close,
}

/// The menu behind an aside tab's "···" and right-click (spec §4.6): the
/// content's identity, Open in Main Area (what dropping the tab on the
/// sidebar does), the content's own section (a browser tab's pin and copy
/// link; an lxapp's MoreActions), then Close. Collapse and Maximize stay
/// out: they are slot controls, already on the header. The same shape for
/// both slots so the two kinds of tab read alike.
fn show_aside_tab_context_menu(panel_id: &str, surface_id: &str, screen_x: i32, screen_y: i32) {
    use super::context_menu::ContextMenuEntry;
    use crate::WindowsDesignIcon;
    use lingxia_logic::{I18nKey, i18n::t};

    let Some(window) = shell_owner_appid().and_then(|appid| owner_window_handle(&appid)) else {
        return;
    };
    let mut entries: Vec<(ContextMenuEntry, Option<AsideTabMenuAction>)> = Vec::new();
    let header = |label: String| {
        (
            ContextMenuEntry {
                label,
                enabled: false,
                checked: false,
                separator: false,
                icon: None,
                icon_svg: None,
            },
            None,
        )
    };
    let plain = |label: String, action: AsideTabMenuAction| {
        (
            ContextMenuEntry {
                label,
                enabled: true,
                checked: false,
                separator: false,
                icon: None,
                icon_svg: None,
            },
            Some(action),
        )
    };
    let separator = || (ContextMenuEntry::separator(), None);

    if panel_id != lingxia_windows_contract::ASIDE_PANEL_ID {
        return;
    }
    match is_browser_aside_surface(surface_id) {
        false => {
            let appid = match panel_target_for_id(surface_id) {
                Some(PanelTarget::LxApp { appid, .. }) => appid,
                Some(PanelTarget::Terminal(_)) => return,
                None => surface_id.to_string(),
            };
            let target = lxapp::try_get(&appid);
            let info = target.as_ref().map(|target| target.get_lxapp_info());
            let display_name = lxapp::lxapp_display_name(&appid)
                .or_else(|| info.as_ref().map(|info| info.app_name.clone()));
            entries.push(header(lxapp_context_menu_header(
                &appid,
                display_name.as_deref(),
                info.as_ref().map(|info| info.version.as_str()),
                info.as_ref().map(|info| info.release_type.as_str()),
            )));
            entries.push(separator());
            entries.push(plain(
                t(I18nKey::AsideOpenInMain),
                AsideTabMenuAction::OpenInMain,
            ));
            if let Some(snapshot) = target.as_ref().map(|target| target.more_actions())
                && !snapshot.items.is_empty()
            {
                entries.push(separator());
                for (index, item) in snapshot.items.into_iter().enumerate() {
                    entries.push(plain(
                        item.label,
                        AsideTabMenuAction::More {
                            token: format!("more:{}:{index}", snapshot.generation),
                        },
                    ));
                }
            }
        }
        #[cfg(feature = "browser-runtime")]
        true => {
            let tab = lingxia_platform::windows::windows_aside_browser_tab_id(surface_id)
                .and_then(|tab_id| browser_tab_summary(&tab_id));
            let url = tab
                .as_ref()
                .and_then(|tab| tab.current_url.as_deref())
                .map(str::trim)
                .unwrap_or_default()
                .to_string();
            let title = tab
                .as_ref()
                .and_then(|tab| tab.title.as_deref())
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| url.clone());
            if !title.is_empty() {
                entries.push(header(title));
                entries.push(separator());
            }
            if aside_tab_promotable(surface_id) {
                entries.push(plain(
                    t(I18nKey::AsideOpenInMain),
                    AsideTabMenuAction::OpenInMain,
                ));
            }
            if url.starts_with("http://") || url.starts_with("https://") {
                entries.push(separator());
                #[cfg(feature = "browser-shell")]
                {
                    let pinned = lingxia_shell::is_site_url_pinned(&url).unwrap_or(false);
                    entries.push((
                        ContextMenuEntry::item(
                            t(if pinned {
                                I18nKey::BrowserUnpin
                            } else {
                                I18nKey::BrowserPinToSidebar
                            }),
                            true,
                            if pinned {
                                WindowsDesignIcon::Unpin
                            } else {
                                WindowsDesignIcon::Pin
                            },
                        ),
                        Some(AsideTabMenuAction::TogglePin),
                    ));
                }
                entries.push((
                    ContextMenuEntry::item(
                        t(I18nKey::BrowserCopyLink),
                        true,
                        WindowsDesignIcon::Link,
                    ),
                    Some(AsideTabMenuAction::CopyLink),
                ));
            }
        }
        #[cfg(not(feature = "browser-runtime"))]
        true => return,
    }

    entries.push(separator());
    entries.push((
        ContextMenuEntry::item(t(I18nKey::CommonClose), true, WindowsDesignIcon::CloseX),
        Some(AsideTabMenuAction::Close),
    ));

    let (items, actions): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
    let panel_id = panel_id.to_string();
    let surface_id = surface_id.to_string();
    super::context_menu::show_context_menu_entries(
        window,
        (screen_x, screen_y),
        items,
        Arc::new(move |index| {
            handle_aside_tab_menu_action(
                &panel_id,
                &surface_id,
                actions.get(index).cloned().flatten(),
            );
        }),
    );
}

fn handle_aside_tab_menu_action(
    panel_id: &str,
    surface_id: &str,
    action: Option<AsideTabMenuAction>,
) {
    match action {
        Some(AsideTabMenuAction::OpenInMain) => {
            promote_aside_tab(panel_id, surface_id);
        }
        #[cfg(feature = "browser-shell")]
        Some(AsideTabMenuAction::TogglePin) => {
            if let Some(owner_appid) = shell_owner_appid()
                && let Some(tab) =
                    lingxia_platform::windows::windows_aside_browser_tab_id(surface_id)
                        .and_then(|tab_id| browser_tab_summary(&tab_id))
            {
                toggle_browser_tab_pin(&owner_appid, &tab);
            }
        }
        #[cfg(feature = "browser-runtime")]
        Some(AsideTabMenuAction::CopyLink) => {
            if let Some(url) = lingxia_platform::windows::windows_aside_browser_tab_id(surface_id)
                .and_then(|tab_id| browser_tab_summary(&tab_id))
                .and_then(|tab| tab.current_url)
            {
                super::clipboard::set_clipboard_text(url.trim());
            }
        }
        Some(AsideTabMenuAction::More { token }) => {
            let appid = match panel_target_for_id(surface_id) {
                Some(PanelTarget::LxApp { appid, .. }) => appid,
                Some(PanelTarget::Terminal(_)) => return,
                None => surface_id.to_string(),
            };
            if let Some(target) = lxapp::try_get(&appid) {
                let _ = target.on_lxapp_event(LxAppUiEventType::CapsuleClick, token);
            }
        }
        Some(AsideTabMenuAction::Close) if is_browser_aside_surface(surface_id) => {
            // A URL tab closes through the panel bridge, which owns the
            // browser group; an lxapp child closes through the graph.
            dispatch_aside_panel_event(WindowsAsidePanelEvent::TabClose {
                panel_id: panel_id.to_string(),
                surface_id: surface_id.to_string(),
            });
        }
        Some(AsideTabMenuAction::Close) => close_managed_aside_child(surface_id),
        None => {}
    }
}

/// The lxapp a press on a sidebar group header belongs to, when dragging the
/// header toward the main's edge may move the live app into the side panel
/// (the reverse of the aside tab's drop on the sidebar). Home, the root
/// main, never moves.
pub(crate) fn sidebar_main_drag_source(command: &WindowsChromeCommand) -> Option<String> {
    let appid = match command.id.as_str() {
        chrome_command::SIDEBAR_GROUP_TOGGLE => command.payload.get("group")?.as_str()?.to_string(),
        chrome_command::BROWSER_TAB_CLICK => {
            auxiliary_lxapp_id(command.payload.get("tab_id")?.as_str()?)?.to_string()
        }
        _ => return None,
    };
    (!is_home_lxapp(&appid)).then_some(appid)
}

/// The name a dragged aside tab shows under the pointer: its strip title.
pub(crate) fn aside_tab_drag_label(panel_id: &str, surface_id: &str) -> String {
    aside_tabs(panel_id)
        .into_iter()
        .find(|tab| tab.surface_id == surface_id)
        .map(|tab| tab.title)
        .unwrap_or_default()
}

/// The name a dragged sidebar group shows under the pointer: its app's.
pub(crate) fn sidebar_main_drag_label(appid: &str) -> String {
    lxapp::lxapp_display_name(appid).unwrap_or_else(|| appid.to_string())
}

/// Whether an aside tab may become a main (spec §4.2): ephemeral browser tabs stay with their opener, so they neither drag nor
/// offer Open in Main Area.
pub(crate) fn aside_tab_promotable(surface_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    if let Some(tab_id) = lingxia_platform::windows::windows_aside_browser_tab_id(surface_id) {
        return lingxia_browser::can_promote_standalone_tab(&tab_id);
    }
    let _ = surface_id;
    true
}

/// An aside tab dropped on the sidebar (spec §4.2): its live content becomes
/// a main. Returns whether it moved.
pub(crate) fn promote_aside_tab(panel_id: &str, surface_id: &str) -> bool {
    if panel_id != lingxia_windows_contract::ASIDE_PANEL_ID {
        return false;
    }
    #[cfg(feature = "browser-runtime")]
    if is_browser_aside_surface(surface_id) {
        return promote_browser_aside(surface_id);
    }
    promote_lxapp_aside(surface_id)
}

/// Re-host a live lxapp aside as the active main: Logic, the page stack and
/// the current page's WebView are kept.
fn promote_lxapp_aside(surface_id: &str) -> bool {
    let appid = match panel_target_for_id(surface_id) {
        Some(PanelTarget::LxApp { appid, .. }) => appid,
        Some(PanelTarget::Terminal(_)) => return false,
        // Runtime (undeclared) lxapp asides use appId as their surface id.
        None => surface_id.to_string(),
    };
    let Some(app) = lxapp::try_get(&appid) else {
        return false;
    };
    if lxapp::open_region(&appid) != Some(lxapp::LxAppOpenRegion::Aside) {
        return false;
    }
    // Before the commit: its plan sync would otherwise hide the page as a
    // dropped aside child, and later navigations would go to the aside.
    let released = lingxia_platform::windows::release_windows_lxapp_aside(surface_id);
    if let Err(err) = app.promote_aside_to_main() {
        log::warn!("aside promotion refused for {appid}: {err}");
        if let Some((webtag, title)) = released {
            lingxia_platform::windows::restore_windows_lxapp_aside(surface_id, webtag, title);
        }
        return false;
    }
    crate::window_host::set_panel_position_override(surface_id, None);
    clear_browser_presentation();
    if !present_current_lxapp_main(&app) {
        log::warn!("failed to present promoted lxapp main {appid}");
    }
    if let Some(owner_appid) = shell_owner_appid() {
        reveal_and_sync_sidebar(&owner_appid, &appid);
    }
    true
}

/// Re-host a live lxapp main in the aside slot (the sidebar menu's "Open in
/// Side Panel"): the mirror of `promote_lxapp_aside`. Logic, the page stack
/// and the current page's WebView are kept; the plan sync docks the page.
pub(crate) fn demote_lxapp_main(appid: &str) -> bool {
    demote_lxapp_main_at(appid, "")
}

/// `lx.control.workspace.open({ app }, { placement })` asking a live app to change role: the same moves as a
/// sidebar drag.
pub(crate) fn move_lxapp_region_for_api(appid: &str, to_main: bool, edge: &str) -> bool {
    if to_main {
        let surface_id = lxapp::try_get(appid)
            .and_then(|app| app.open_panel_id())
            .unwrap_or_else(|| appid.to_string());
        promote_lxapp_aside(&surface_id)
    } else {
        demote_lxapp_main_at(appid, edge)
    }
}

/// [`demote_lxapp_main`] onto the panel at `edge`; empty keeps its edge.
fn demote_lxapp_main_at(appid: &str, edge: &str) -> bool {
    let Some(app) = lxapp::try_get(appid) else {
        return false;
    };
    if lxapp::open_region(appid) != Some(lxapp::LxAppOpenRegion::Main) {
        return false;
    }
    let Some(page) = app
        .current_page()
        .ok()
        .or_else(|| app.get_page(&app.initial_route()))
    else {
        return false;
    };
    let title = lxapp::lxapp_display_name(appid).unwrap_or_else(|| appid.to_string());
    // Before the commit: the plan sync that follows must already know which
    // page the slot shows.
    lingxia_platform::windows::adopt_windows_lxapp_main_as_aside(appid, page.webtag(), title);
    if let Err(err) = app.demote_main_to_aside(edge) {
        log::warn!("main demotion refused for {appid}: {err}");
        let _ = lingxia_platform::windows::release_windows_lxapp_aside(appid);
        return false;
    }
    if let Some(owner_appid) = shell_owner_appid()
        && let Some(owner) = lxapp::try_get(&owner_appid)
    {
        if let Some(active) = owner.surface_switcher_snapshot().active_surface_id {
            crate::window_host::with_host_layout_batch(|| {
                let covered = matches!(
                    owner.main_surface_content(&active),
                    Some(lingxia_surface::SurfaceContent::Native { .. })
                );
                if covered && let Ok(under) = owner.current_page() {
                    crate::window_host::replace_covered_main(&page.webtag(), &under.webtag());
                }
                if let Err(error) = present_successor_main(&owner, &active) {
                    log::warn!("failed to present successor main surface {active}: {error}");
                }
            });
        }
        sync_shell_layout(&owner_appid);
    }
    true
}

/// Move a URL aside's browser tab into the main browser, keeping its tab id
/// and document.
#[cfg(feature = "browser-runtime")]
fn promote_browser_aside(surface_id: &str) -> bool {
    let Some(tab_id) = lingxia_platform::windows::windows_aside_browser_tab_id(surface_id) else {
        return false;
    };
    if let Err(err) = lingxia_browser::promote_standalone_tab(&tab_id) {
        log::warn!("browser aside promotion refused for {surface_id}: {err}");
        return false;
    }
    lingxia_platform::windows::release_windows_aside_browser_surface(surface_id);
    if let Some(owner_appid) = shell_owner_appid() {
        present_browser_tab_when_ready(&owner_appid, tab_id);
        sync_shell_layout(&owner_appid);
    }
    true
}

/// The browser tab in front in the side panel. The browser knows its error page, the panel does not.
fn aside_browser_tab(panel_id: &str) -> Option<String> {
    (panel_id == lingxia_windows_contract::ASIDE_PANEL_ID)
        .then(lingxia_platform::windows::windows_active_aside_browser_tab_id)
        .flatten()
}

fn dispatch_aside_panel_event(event: WindowsAsidePanelEvent) {
    if !dispatch_windows_aside_panel_event(event) {
        log::warn!("aside panel event dropped: no handler installed");
    }
}

fn handle_chrome_event(appid: &str, event: WindowsChromeCommand) {
    // Chrome events arrive on the active content webview's handler, which may
    // belong to a presented non-owner lxapp (a second lxapp opened over the
    // shell owner's card). The navigation bar is that visible page's, but
    // every other command (sidebar rows, browser tabs, panels, app menu)
    // targets the shell owner's chrome state — route there instead of
    // dropping the event.
    let page_scoped = chrome_command_is_page_scoped(event.id.as_str());
    let tabbar_target = matches!(
        event.id.as_str(),
        chrome_command::TAB_BAR_CLICK | chrome_command::TAB_BAR_MORE_CLICK
    )
    .then(|| payload_string(&event, "group"))
    .flatten();
    let appid = if let Some(target) = tabbar_target {
        target
    } else if page_scoped || is_shell_owner_appid(appid) {
        appid.to_string()
    } else {
        match shell_owner_appid() {
            Some(owner) => owner,
            None => {
                log::debug!("ignoring Windows shell chrome event without a shell owner: {appid}");
                return;
            }
        }
    };
    let appid = appid.as_str();
    let Some(app) = lxapp::try_get(appid) else {
        return;
    };

    let handled = match event.id.as_str() {
        chrome_command::TAB_BAR_CLICK => {
            let Some(index) = payload_usize(&event, "index") else {
                return;
            };
            // iOS `setSelectedIndex` always dismisses the overflow card, including
            // a strip tap that does not change the selected index.
            #[cfg(feature = "shell-chrome")]
            dismiss_owner_tabbar_overflow(appid);
            let (returning_from_browser, switching_main) = if crate::tray_icon::owns_popover(appid)
            {
                (false, false)
            } else {
                // Restoring the saved browser page first would flash the previous tab.
                let returning = clear_browser_presentation();
                let switching = active_main_lxapp_id().as_deref() != Some(appid);
                if switching {
                    app.set_active_main();
                } else {
                    app.restore_shell_maximized_slot();
                }
                (returning, switching)
            };
            prime_tabbar_selection(&app, index);
            let _ = app.on_lxapp_event(LxAppUiEventType::TabBarClick, index.to_string());
            if (returning_from_browser || switching_main) && !present_current_lxapp_main(&app) {
                if returning_from_browser {
                    if let Err(err) = restore_presented_group_main() {
                        log::warn!("failed to restore lxapp webview for {appid}: {err}");
                    }
                } else {
                    log::warn!("failed to present tabbar owner lxapp {appid}");
                }
            }
            return;
        }
        chrome_command::TAB_BAR_MORE_CLICK => {
            show_tabbar_overflow(appid);
            return;
        }
        chrome_command::NAVIGATION_BACK => {
            app.on_lxapp_event(LxAppUiEventType::NavigationClick, "back".to_string())
        }
        chrome_command::NAVIGATION_REFRESH => {
            app.on_lxapp_event(LxAppUiEventType::NavigationClick, "refresh".to_string())
        }
        chrome_command::NAVIGATION_HOME => {
            let returning_from_browser = clear_browser_presentation();
            let handled = app.on_lxapp_event(LxAppUiEventType::NavigationClick, "home".to_string());
            if returning_from_browser
                && !present_current_lxapp_main(&app)
                && let Err(err) = restore_presented_group_main()
            {
                log::warn!("failed to restore lxapp webview for {appid}: {err}");
            }
            handled
        }
        // The device-framed browser's close button: dismiss the presented tab
        // back to the lxapp (tabs stay alive, like the macOS phone browser).
        chrome_command::BROWSER_CLOSE => {
            match presented_browser_tab() {
                Some(tab_id) => handle_browser_tab_close(appid, &tab_id),
                None => sync_shell_layout(appid),
            }
            return;
        }
        chrome_command::FOOTER_ACTION_CLICK => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(generation) = payload_u64(&event, "generation") else {
                return;
            };
            if let Err(error) = lingxia_shell::activate_sidebar_action(SidebarActionIntent {
                id: panel_id.clone(),
                generation,
            }) {
                log::warn!("shell sidebar action '{panel_id}' failed: {error}");
            }
            sync_shell_layout(appid);
            return;
        }
        chrome_command::STATIC_SETTINGS_CLICK => {
            let Some(item_id) = payload_string(&event, "panel_id") else {
                return;
            };
            if !activate_static_settings(&item_id) {
                log::warn!("static Settings action '{item_id}' failed");
            }
            sync_shell_layout(appid);
            return;
        }
        chrome_command::BROWSER_TABS_CYCLE => {
            handle_browser_tabs_toggle(appid, payload_isize(&event, "source_window"));
            return;
        }
        chrome_command::BROWSER_NEW_TAB => {
            #[cfg(feature = "browser-runtime")]
            if presented_browser_tab()
                .as_deref()
                .is_some_and(lingxia_browser::tab_is_aside)
            {
                return;
            }
            handle_browser_new_tab(appid, app.session_id());
            return;
        }
        chrome_command::MAIN_WORKSPACE_ADD => {
            handle_main_workspace_add(app.clone());
            return;
        }
        chrome_command::BROWSER_TAB_CLICK => {
            let Some(tab_id) = payload_string(&event, "tab_id") else {
                return;
            };
            if let Some(surface_id) = auxiliary_surface_id(&tab_id) {
                handle_main_surface_click(appid, surface_id);
                return;
            }
            #[cfg(feature = "browser-runtime")]
            if SELF_BROWSER_HOST.load(Ordering::Acquire) && is_browser_root_group_entry(&tab_id) {
                if let Some(active) = self_browser_root_tab()
                    .filter(|root| browser_tab_summary(root).is_some())
                    .or_else(presented_browser_tab)
                    .or_else(|| lingxia_browser::current_tab().map(|tab| tab.tab_id))
                {
                    handle_browser_tab_click(appid, &active);
                }
                return;
            }
            if let Some(target_appid) = auxiliary_lxapp_id(&tab_id) {
                handle_lxapp_auxiliary_click(appid, target_appid);
                return;
            }
            #[cfg(feature = "browser-shell")]
            if let Some((_, url, _)) = auxiliary_site_pin(&tab_id) {
                open_or_present_browser_page(appid, app.session_id(), &url);
                return;
            }
            if payload_bool(&event, "compact_group") {
                handle_compact_browser_tab_click(appid, &tab_id);
            } else {
                handle_browser_tab_click(appid, &tab_id);
            }
            return;
        }
        chrome_command::BROWSER_TAB_CLOSE => {
            let Some(tab_id) = payload_string(&event, "tab_id") else {
                return;
            };
            if let Some(surface_id) = auxiliary_surface_id(&tab_id) {
                ask_to_close_main_surface(appid, surface_id);
                return;
            }
            if let Some(target_appid) = auxiliary_lxapp_id(&tab_id) {
                handle_lxapp_auxiliary_close(appid, target_appid);
                return;
            }
            #[cfg(feature = "browser-shell")]
            if auxiliary_site_pin(&tab_id).is_some() {
                return;
            }
            if payload_bool(&event, "compact_group") {
                handle_compact_browser_tab_close(appid, &tab_id);
            } else {
                handle_browser_tab_close(appid, &tab_id);
            }
            return;
        }
        chrome_command::SIDEBAR_AUXILIARY_CONTEXT_MENU => {
            let Some(tab_id) = payload_string(&event, "tab_id") else {
                return;
            };
            let screen_x = payload_i32(&event, "screen_x").unwrap_or(0);
            let screen_y = payload_i32(&event, "screen_y").unwrap_or(0);
            if let Some(surface_id) = auxiliary_surface_id(&tab_id) {
                show_main_surface_context_menu(
                    appid,
                    surface_id,
                    payload_isize(&event, "source_window"),
                    screen_x,
                    screen_y,
                );
            } else if let Some(target_appid) = auxiliary_lxapp_id(&tab_id) {
                // A live lxapp main reads the same core menu as every other
                // main-area row; the local builder covers an lxapp without one.
                if let Some(surface_id) = lxapp_main_surface_id(appid, target_appid) {
                    show_main_surface_context_menu(
                        appid,
                        &surface_id,
                        payload_isize(&event, "source_window"),
                        screen_x,
                        screen_y,
                    );
                } else {
                    show_lxapp_auxiliary_context_menu(
                        appid,
                        target_appid,
                        payload_isize(&event, "source_window"),
                        screen_x,
                        screen_y,
                    );
                }
            } else if tab_id.starts_with(AUX_SITE_PIN_PREFIX) {
                show_pinned_site_context_menu(appid, &tab_id, screen_x, screen_y);
            } else {
                show_browser_tab_context_menu(appid, &tab_id, screen_x, screen_y);
            }
            return;
        }
        chrome_command::BROWSER_PANEL_CLOSE => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            crate::window_host::close_webview_panel(&panel_id);
            sync_shell_layout(appid);
            return;
        }
        chrome_command::BROWSER_PANEL_NAV_BACK => {
            let Some(tab_id) = payload_browser_panel_tab_id(&event) else {
                return;
            };
            browser_go_back(&tab_id);
            return;
        }
        chrome_command::BROWSER_PANEL_NAV_FORWARD => {
            let Some(tab_id) = payload_browser_panel_tab_id(&event) else {
                return;
            };
            browser_go_forward(&tab_id);
            return;
        }
        chrome_command::BROWSER_PANEL_NAV_RELOAD => {
            let Some(tab_id) = payload_browser_panel_tab_id(&event) else {
                return;
            };
            browser_reload(&tab_id);
            return;
        }
        // Aside browser panel (grouped web asides): routed to the surface
        // layer, which owns the tab group.
        chrome_command::ASIDE_PANEL_TAB_CLICK => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(surface_id) = payload_string(&event, "surface_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::TabClick {
                panel_id,
                surface_id,
            });
            return;
        }
        chrome_command::ASIDE_PANEL_TAB_CLOSE => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(surface_id) = payload_string(&event, "surface_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::TabClose {
                panel_id,
                surface_id,
            });
            return;
        }
        chrome_command::ASIDE_PANEL_TAB_MENU => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(surface_id) = payload_string(&event, "surface_id") else {
                return;
            };
            let screen_x = payload_i32(&event, "screen_x").unwrap_or(0);
            let screen_y = payload_i32(&event, "screen_y").unwrap_or(0);
            show_aside_tab_context_menu(&panel_id, &surface_id, screen_x, screen_y);
            return;
        }
        chrome_command::ASIDE_PANEL_TAB_OVERFLOW => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let strings = |field: &str| -> Vec<String> {
                event
                    .payload
                    .get(field)
                    .and_then(serde_json::Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(serde_json::Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let screen_x = payload_i32(&event, "screen_x").unwrap_or(0);
            let screen_y = payload_i32(&event, "screen_y").unwrap_or(0);
            show_aside_tab_overflow_menu(
                &panel_id,
                strings("surface_ids"),
                strings("titles"),
                screen_x,
                screen_y,
            );
            return;
        }
        chrome_command::ASIDE_PANEL_COLLAPSE => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::Collapse { panel_id });
            return;
        }
        chrome_command::ASIDE_PANEL_MAXIMIZE => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::ToggleMaximize { panel_id });
            return;
        }
        chrome_command::ASIDE_PANEL_NAV_BACK => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            match aside_browser_tab(&panel_id) {
                Some(tab_id) => browser_go_back(&tab_id),
                None => dispatch_aside_panel_event(WindowsAsidePanelEvent::NavBack { panel_id }),
            }
            return;
        }
        chrome_command::ASIDE_PANEL_NAV_HOME => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::NavHome { panel_id });
            return;
        }
        chrome_command::ASIDE_PANEL_NAV_REFRESH => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::NavRefresh { panel_id });
            return;
        }
        chrome_command::ASIDE_PANEL_RESTORE => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::Restore { panel_id });
            return;
        }
        chrome_command::ASIDE_PANEL_TABBAR_CLICK => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(index) = payload_i32(&event, "index") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::TabBarClick { panel_id, index });
            return;
        }
        chrome_command::ASIDE_PANEL_TABBAR_MENU => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let screen_x = payload_i32(&event, "screen_x").unwrap_or(0);
            let screen_y = payload_i32(&event, "screen_y").unwrap_or(0);
            show_lxapp_aside_tabbar_menu(&panel_id, screen_x, screen_y);
            return;
        }
        chrome_command::ASIDE_PANEL_NAV_FORWARD => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            dispatch_aside_panel_event(WindowsAsidePanelEvent::NavForward { panel_id });
            return;
        }
        chrome_command::ASIDE_PANEL_NAV_RELOAD => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            match aside_browser_tab(&panel_id) {
                Some(tab_id) => browser_reload(&tab_id),
                None => dispatch_aside_panel_event(WindowsAsidePanelEvent::NavReload { panel_id }),
            }
            return;
        }
        // Native-panel header events (terminal dock): pure terminal policy,
        // interpreted by the terminal panel facade. Tab/panel closes may
        // change panel visibility; those paths re-sync the layout
        // themselves via `sync_owner_shell_layout`.
        chrome_command::NATIVE_PANEL_TAB_CLICK => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(tab_id) = payload_u64(&event, "tab_id") else {
                return;
            };
            super::terminal_panel::activate_terminal_tab(&panel_id, tab_id);
            return;
        }
        chrome_command::NATIVE_PANEL_TAB_CLOSE => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(tab_id) = payload_u64(&event, "tab_id") else {
                return;
            };
            super::terminal_panel::close_terminal_tab(&panel_id, tab_id);
            return;
        }
        chrome_command::NATIVE_PANEL_NEW_TAB => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            super::terminal_panel::open_terminal_tab(&panel_id);
            return;
        }
        chrome_command::NATIVE_PANEL_MAXIMIZE => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            // A docked terminal aside maximizes through the core like every
            // slot, so later plans keep the state instead of resetting it.
            // The core refuses a slot already shown as an overlay (a compact
            // window): that panel keeps its own toggle.
            if shell_surface_is_active(&panel_id)
                && let Some(owner_appid) = shell_owner_appid()
                && let Some(owner) = lxapp::try_get(&owner_appid)
            {
                let maximized = owner.shell_slot_maximized("native");
                if owner.set_shell_slot_maximized("native", !maximized) || maximized {
                    return;
                }
            }
            super::terminal_panel::toggle_terminal_panel_maximized(&panel_id);
            return;
        }
        chrome_command::NATIVE_PANEL_TAB_RENAME => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(tab_id) = payload_u64(&event, "tab_id") else {
                return;
            };
            super::terminal_panel::begin_terminal_tab_rename(&panel_id, tab_id);
            return;
        }
        chrome_command::NATIVE_PANEL_RIGHT_CLICK => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(screen_x) = payload_i32(&event, "screen_x") else {
                return;
            };
            let Some(screen_y) = payload_i32(&event, "screen_y") else {
                return;
            };
            super::terminal_panel::show_terminal_context_menu(appid, &panel_id, screen_x, screen_y);
            return;
        }
        chrome_command::NATIVE_PANEL_PANE_FOCUS => {
            let Some(panel_id) = payload_string(&event, "panel_id") else {
                return;
            };
            let Some(screen_x) = payload_i32(&event, "screen_x") else {
                return;
            };
            let Some(screen_y) = payload_i32(&event, "screen_y") else {
                return;
            };
            if let Some((cx, cy)) = screen_to_panel_client(appid, screen_x, screen_y) {
                super::terminal_panel::focus_pane_at(&panel_id, cx, cy);
            }
            return;
        }
        // Address-bar navigation targets the presented browser tab; URL and
        // title updates flow back through the tabs-changed observer.
        chrome_command::BROWSER_NAV_BACK => {
            if let Some(tab_id) = presented_browser_tab() {
                browser_go_back(&tab_id);
            }
            return;
        }
        chrome_command::BROWSER_NAV_FORWARD => {
            if let Some(tab_id) = presented_browser_tab() {
                browser_go_forward(&tab_id);
            }
            return;
        }
        chrome_command::BROWSER_NAV_RELOAD => {
            if let Some(tab_id) = presented_browser_tab() {
                browser_reload(&tab_id);
            }
            return;
        }
        chrome_command::BROWSER_ADDRESS_BAR => {
            begin_presented_tab_address_edit(&app);
            return;
        }
        chrome_command::BROWSER_ADDRESS_ACTION => {
            if let Some(id) = payload_string(&event, "id") {
                press_presented_address_action(&id);
            }
            return;
        }
        chrome_command::BROWSER_PIN_TOGGLE => {
            toggle_presented_tab_pin(appid);
            return;
        }
        chrome_command::BROWSER_PAGE_MENU => {
            let screen_x = payload_i32(&event, "screen_x").unwrap_or(0);
            let screen_y = payload_i32(&event, "screen_y").unwrap_or(0);
            show_browser_page_menu(appid, screen_x, screen_y);
            return;
        }
        chrome_command::SIDEBAR_TOGGLE => {
            toggle_sidebar(appid);
            return;
        }
        chrome_command::SIDEBAR_GROUP_TOGGLE => {
            let Some(group) = payload_string(&event, "group") else {
                return;
            };
            // The active group's header (and chevron) share this command. Over
            // a maximized aside the click means "show me main": restore the
            // aside to its dock and leave the group as it is.
            if app.restore_shell_maximized_slot() {
                return;
            }
            update_sidebar_ui_state(&group, |state| {
                state.items_collapsed = !state.items_collapsed;
            });
            // Remapped to the shell owner above; the chevron belongs to `group`.
            sync_shell_layout(&group);
            return;
        }
        chrome_command::SIDEBAR_SCROLL => {
            let Some(group) = payload_string(&event, "group") else {
                return;
            };
            let Some(offset) = payload_i32(&event, "offset") else {
                return;
            };
            update_sidebar_ui_state(&sidebar_owner_group(&group), |state| {
                state.main_scroll_offset = offset.max(0);
            });
            sync_shell_layout(appid);
            return;
        }
        chrome_command::FOOTER_ACTION_SCROLL => {
            let Some(group) = payload_string(&event, "group") else {
                return;
            };
            let Some(row) = payload_usize(&event, "row") else {
                return;
            };
            update_sidebar_ui_state(&sidebar_owner_group(&group), |state| {
                state.footer_action_scroll_row = row;
            });
            sync_shell_layout(appid);
            return;
        }
        chrome_command::SIDEBAR_ACTION => {
            let Some(action_id) = payload_string(&event, "action_id") else {
                return;
            };
            let Some(generation) = payload_u64(&event, "generation") else {
                return;
            };
            if let Err(error) = lingxia_shell::activate_sidebar_action(SidebarActionIntent {
                id: action_id.clone(),
                generation,
            }) {
                log::warn!("shell sidebar action '{action_id}' failed: {error}");
            }
            sync_shell_layout(appid);
            return;
        }
        chrome_command::APP_MENU_CLICK => {
            let screen_x = payload_i32(&event, "screen_x").unwrap_or(0);
            let screen_y = payload_i32(&event, "screen_y").unwrap_or(0);
            show_app_menu(appid, &app, screen_x, screen_y);
            return;
        }
        other => {
            log::warn!("unknown Windows shell chrome command for {appid}: {other}");
            false
        }
    };

    if handled {
        sync_shell_layout(appid);
    } else {
        log::error!("Windows shell chrome event was not handled for {appid}");
    }
}

#[cfg(feature = "browser-runtime")]
fn is_browser_root_group_entry(tab_id: &str) -> bool {
    tab_id
        .strip_prefix(AUX_LXAPP_PREFIX)
        .is_some_and(|appid| appid == lingxia_browser::BUILTIN_BROWSER_APPID)
}

fn payload_string(command: &WindowsChromeCommand, field: &str) -> Option<String> {
    command
        .payload
        .get(field)
        .and_then(serde_json::Value::as_str)
        .map(ToString::to_string)
        .or_else(|| {
            log::warn!(
                "Windows shell chrome command {} missing string field {field}",
                command.id
            );
            None
        })
}

fn payload_u64(command: &WindowsChromeCommand, field: &str) -> Option<u64> {
    command
        .payload
        .get(field)
        .and_then(serde_json::Value::as_u64)
        .or_else(|| {
            log::warn!(
                "Windows shell chrome command {} missing u64 field {field}",
                command.id
            );
            None
        })
}

fn chrome_command_is_page_scoped(command: &str) -> bool {
    matches!(
        command,
        chrome_command::NAVIGATION_BACK
            | chrome_command::NAVIGATION_HOME
            | chrome_command::NAVIGATION_REFRESH
            | chrome_command::TAB_BAR_CLICK
            | chrome_command::TAB_BAR_MORE_CLICK
    )
}

#[cfg(feature = "shell-chrome")]
fn dismiss_owner_tabbar_overflow(appid: &str) {
    if let Some(window) = owner_window_handle(appid) {
        crate::window_host::dismiss_tabbar_overflow_on_owner(window);
    }
}

/// How much of a WebView page of `appid` a simulated phone's floating tab bar covers from below,
/// in points. A GPU page learns the host's margin above it too.
#[cfg(feature = "device-frame")]
pub(crate) fn tab_capsule_cover(appid: &str) -> Option<f64> {
    let screen = device_frame_tab_capsule(owner_window_handle(appid)?)?;
    Some(f64::from(screen.strip_height()))
}

/// Presents the compact strip's folded items: a simulated phone's capsule lists them over "more",
/// any other strip in an in-frame grid sheet.
fn show_tabbar_overflow(appid: &str) {
    let Some(app) = lxapp::try_get(appid) else {
        return;
    };
    let Some(tabbar) = build_tab_bar_layout(&app, &[]) else {
        return;
    };
    if !matches!(tabbar.position, WindowsShellTabBarPosition::Bottom)
        || tabbar.bottom_overflow_start().is_none()
    {
        return;
    }
    let Some(window) = owner_window_handle(appid) else {
        return;
    };
    crate::window_host::toggle_tabbar_overflow(window, tabbar);
}

fn payload_usize(command: &WindowsChromeCommand, field: &str) -> Option<usize> {
    payload_u64(command, field).and_then(|value| usize::try_from(value).ok())
}

fn payload_i32(command: &WindowsChromeCommand, field: &str) -> Option<i32> {
    command
        .payload
        .get(field)
        .and_then(serde_json::Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
        .or_else(|| {
            log::warn!(
                "Windows shell chrome command {} missing i32 field {field}",
                command.id
            );
            None
        })
}

fn payload_isize(command: &WindowsChromeCommand, field: &str) -> Option<isize> {
    command
        .payload
        .get(field)
        .and_then(serde_json::Value::as_i64)
        .and_then(|value| isize::try_from(value).ok())
}

fn payload_bool(command: &WindowsChromeCommand, field: &str) -> bool {
    command
        .payload
        .get(field)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn payload_browser_panel_tab_id(command: &WindowsChromeCommand) -> Option<String> {
    let webtag_key = payload_string(command, "webtag_key")?;
    browser_tab_id_for_webtag_key(&webtag_key).or_else(|| {
        log::warn!("browser aside webtag has no tab: {webtag_key}");
        None
    })
}

#[cfg(feature = "browser-runtime")]
fn browser_tab_id_for_webtag_key(webtag_key: &str) -> Option<String> {
    browser_tabs().into_iter().find_map(|tab| {
        let webtag = WebTag::new(
            lingxia_browser::BUILTIN_BROWSER_APPID,
            &tab.path,
            Some(tab.session_id),
        );
        (webtag.key() == webtag_key).then_some(tab.tab_id)
    })
}

#[cfg(not(feature = "browser-runtime"))]
fn browser_tab_id_for_webtag_key(_webtag_key: &str) -> Option<String> {
    None
}

/// Ends a browser-tab presentation (if any) and shows the graph's active lxapp main.
fn return_to_lxapp_from_browser() {
    if clear_browser_presentation() {
        present_graph_lxapp_main();
    }
}

/// Shows the graph's active main when it is an lxapp; a browser or native main is the
/// layout pass's to show.
fn present_graph_lxapp_main() {
    let active_appid = active_main_lxapp_id();
    if !active_appid
        .as_deref()
        .and_then(lxapp::try_get)
        .as_deref()
        .is_some_and(present_current_lxapp_main)
    {
        log::debug!("browser exit left no lxapp main to show (active={active_appid:?})");
    }
}

/// Clears only the browser chrome-selection state. Callers that immediately
/// navigate/focus another lxapp main can then replace the browser directly,
/// without flashing the stale saved restore target in between.
fn clear_browser_presentation() -> bool {
    cancel_pending_browser_presentation();
    let state_presented = presented_browser_tab().is_some();
    if !state_presented && !active_host_is_browser() {
        return false;
    }
    set_presented_browser_tab(None);
    true
}

#[cfg(feature = "browser-runtime")]
fn cancel_pending_browser_presentation() {
    BROWSER_PRESENT_EPOCH.fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(feature = "browser-runtime"))]
fn cancel_pending_browser_presentation() {}

#[cfg(feature = "browser-runtime")]
fn active_host_is_browser() -> bool {
    active_host_window_webtag_key().is_some_and(|key| {
        key.strip_prefix(lingxia_browser::BUILTIN_BROWSER_APPID)
            .is_some_and(|suffix| suffix.starts_with(':'))
    })
}

#[cfg(not(feature = "browser-runtime"))]
fn active_host_is_browser() -> bool {
    false
}

fn present_current_lxapp_main(app: &LxApp) -> bool {
    #[cfg(feature = "shell-chrome")]
    dismiss_owner_tabbar_overflow(&app.appid);
    // The current instance; a first open has not pushed one yet.
    let Some(page) = app
        .current_page()
        .ok()
        .or_else(|| app.get_page(&app.initial_route()))
    else {
        return false;
    };
    let (path, webtag) = (page.path(), page.webtag());
    log::debug!(
        "presenting current Windows lxapp main appid={} path={} webtag={}",
        app.appid,
        path,
        webtag.key()
    );
    install_shell_chrome_event_handler(&webtag, &app.appid);
    // This webview is going on screen. Do not inherit a stale switcher
    // snapshot that still names the previous main — that left the outgoing
    // tabbar expanded after the page had already switched.
    let _ = set_webview_window_layout(
        &webtag,
        WindowsWindowLayout::new(build_window_layout_with_visible_main(app, &path, Some(app))),
    );
    match present_webview_in_active_group(&webtag) {
        Ok(()) => true,
        Err(err) => {
            log::warn!(
                "failed to present current lxapp main {}:{}: {err}",
                app.appid,
                path
            );
            false
        }
    }
}

/// Opens a new blank browser tab owned by the shell app
/// and presents it once its webview is ready.
#[cfg(feature = "browser-runtime")]
fn handle_browser_new_tab(appid: &str, session_id: u64) {
    // Made before the tab shows, so the start page opens drawn.
    let _ = live_start_page();
    if SELF_BROWSER_HOST.load(Ordering::Acquire) {
        match lingxia::windows::open_user_browser_tab(None) {
            Ok(tab_id) => present_browser_tab_when_ready_with_policy(
                lingxia_browser::BUILTIN_BROWSER_APPID,
                tab_id,
                true,
            ),
            Err(err) => log::error!("failed to open browser-only tab: {err}"),
        }
        return;
    }
    match lingxia::windows::open_user_browser_tab(Some((appid, session_id))) {
        Ok(tab_id) => present_browser_tab_when_ready_with_policy(appid, tab_id, true),
        Err(err) => log::error!("failed to open new browser tab for {appid}: {err}"),
    }
}

#[cfg(not(feature = "browser-runtime"))]
fn handle_browser_new_tab(_appid: &str, _session_id: u64) {}

fn handle_main_workspace_add(app: Arc<LxApp>) {
    match main_workspace_add_target(&app.surface_switcher_snapshot()) {
        Some(MainWorkspaceAddTarget::Browser) => {
            handle_browser_new_tab(&app.appid, app.session_id());
        }
        Some(MainWorkspaceAddTarget::Terminal { declaration_id }) => {
            handle_terminal_workspace_add(app, declaration_id);
        }
        None => {}
    }
}

#[cfg(feature = "terminal-runtime")]
fn handle_terminal_workspace_add(app: Arc<LxApp>, declaration_id: String) {
    let key = format!(
        "windows-shell-{}",
        NEXT_SHELL_TERMINAL_WORKSPACE_KEY.fetch_add(1, Ordering::Relaxed)
    );
    std::mem::drop(lingxia::task::spawn(async move {
        if let Err(error) = app
            .open_shell_native_surface(
                &declaration_id,
                Some(&key),
                Some(lxapp::SurfaceRole::Main),
                None,
            )
            .await
        {
            log::error!("failed to open terminal workspace from Windows sidebar: {error}");
        }
    }));
}

#[cfg(not(feature = "terminal-runtime"))]
fn handle_terminal_workspace_add(_app: Arc<LxApp>, _declaration_id: String) {}

/// Toggles the phone tab-switcher sheet (the macOS runner's in-frame
/// bottom sheet) listing every open tab.
#[cfg(feature = "browser-runtime")]
fn handle_browser_tabs_toggle(appid: &str, source_window: Option<isize>) {
    let presented = presented_browser_tab();
    let aside = presented
        .as_deref()
        .is_some_and(lingxia_browser::tab_is_aside);
    let tabs: Vec<(String, String, bool)> = browser_tabs()
        .into_iter()
        .filter(|tab| lingxia_browser::tab_is_aside(&tab.tab_id) == aside)
        .map(|tab| {
            let active = presented.as_deref() == Some(tab.tab_id.as_str());
            let title = browser_tab_display_title(&tab);
            (tab.tab_id, title, active)
        })
        .collect();
    if tabs.is_empty() {
        return;
    }
    // Chrome input already carries the HWND that painted and received the
    // click. Registry lookups can lag a rapid page replacement and otherwise
    // mount the popup on a stale, hidden host with obsolete dimensions.
    let visible = |window: &isize| crate::window_host::host_window_is_visible(*window);
    let owner = source_window
        .filter(visible)
        .or_else(|| crate::window_host::primary_host_window_handle().filter(visible))
        .or_else(|| owner_window_handle(appid).filter(visible))
        .or_else(|| {
            presented
                .as_deref()
                .and_then(browser_tab_window_handle)
                .filter(visible)
        });
    let Some(owner) = owner else {
        log::warn!("compact browser tab switcher has no owner window for {appid}");
        return;
    };
    log::debug!(
        "toggling compact browser tab switcher owner={owner} appid={appid} presented={presented:?} tabs={}",
        tabs.len()
    );
    crate::window_host::toggle_phone_tab_switcher(owner, tabs);
}

#[cfg(feature = "browser-runtime")]
fn browser_tab_window_handle(tab_id: &str) -> Option<isize> {
    let tab = browser_tab_summary(tab_id)?;
    let webtag = WebTag::new(
        lingxia_browser::BUILTIN_BROWSER_APPID,
        &tab.path,
        Some(tab.session_id),
    );
    lingxia_windows_contract::webview_window_snapshot(&webtag)
        .ok()
        .map(|snapshot| snapshot.window_id as isize)
}

#[cfg(feature = "browser-runtime")]
fn presented_browser_window_handle() -> Option<isize> {
    presented_browser_tab()
        .as_deref()
        .and_then(browser_tab_window_handle)
}

#[cfg(not(feature = "browser-runtime"))]
fn handle_browser_tabs_toggle(_appid: &str, _source_window: Option<isize>) {}

#[cfg(feature = "browser-runtime")]
fn handle_browser_tab_click(appid: &str, tab_id: &str) {
    let active_changed = lingxia_browser::current_tab()
        .map(|tab| tab.tab_id != tab_id)
        .unwrap_or(true);
    if active_changed {
        suppress_next_browser_tab_sync();
    }
    if lingxia_browser::activate(tab_id).is_err() {
        if active_changed {
            let _ = consume_suppressed_browser_tab_sync();
        }
        log::warn!("browser tab no longer exists: {tab_id}");
        sync_shell_layout(appid);
        return;
    }
    present_browser_tab_when_ready(appid, tab_id.to_string());
}

#[cfg(not(feature = "browser-runtime"))]
fn handle_browser_tab_click(_appid: &str, _tab_id: &str) {}

#[cfg(feature = "browser-runtime")]
fn handle_compact_browser_tab_click(appid: &str, tab_id: &str) {
    let Some(presented) = presented_browser_tab() else {
        return;
    };
    if browser_tab_summary(tab_id).is_none()
        || lingxia_browser::tab_is_aside(&presented) != lingxia_browser::tab_is_aside(tab_id)
    {
        return;
    }
    handle_browser_tab_click(appid, tab_id);
}

#[cfg(not(feature = "browser-runtime"))]
fn handle_compact_browser_tab_click(_appid: &str, _tab_id: &str) {}

#[cfg(feature = "browser-runtime")]
fn handle_browser_tab_close(appid: &str, tab_id: &str) {
    if reset_browser_only_last_tab(tab_id, false) {
        sync_shell_layout(appid);
        return;
    }
    // A tab with a main of its own leaves the graph with its close; the layout pass shows
    // the main the graph picks next.
    if has_window_main(tab_id) {
        if let Err(err) = lingxia_browser::close(tab_id) {
            log::error!("failed to close browser tab {tab_id}: {err}");
        }
        sync_shell_layout(appid);
        return;
    }
    let was_presented = presented_browser_tab().as_deref() == Some(tab_id);
    let successor = was_presented
        .then(|| adjacent_main_tab(tab_id, &HashSet::from([tab_id])))
        .flatten();
    if let Err(err) = lingxia_browser::close(tab_id) {
        log::error!("failed to close browser tab {tab_id}: {err}");
    }
    if was_presented {
        activate_main_tab(appid, successor.as_deref());
    } else if !has_browser_main_tabs() {
        // Closing tabs in quick succession can remove the successor before
        // its asynchronous presentation updates PRESENTED_BROWSER_TAB.
        return_to_lxapp_from_browser();
    }
    // The tabs-changed observer re-syncs as well; sync directly so the row
    // disappears even if no observer is installed.
    sync_shell_layout(appid);
}

#[cfg(not(feature = "browser-runtime"))]
fn handle_browser_tab_close(_appid: &str, _tab_id: &str) {}

#[cfg(feature = "browser-runtime")]
fn handle_compact_browser_tab_close(appid: &str, tab_id: &str) {
    let Some(presented) = presented_browser_tab() else {
        return;
    };
    let aside = lingxia_browser::tab_is_aside(&presented);
    if browser_tab_summary(tab_id).is_none() || lingxia_browser::tab_is_aside(tab_id) != aside {
        return;
    }
    if reset_browser_only_last_tab(tab_id, aside) {
        sync_shell_layout(appid);
        return;
    }
    let was_presented = presented == tab_id;
    let successor = was_presented
        .then(|| adjacent_browser_tab_in_mode(tab_id, aside, &HashSet::from([tab_id])))
        .flatten();
    if let Err(err) = lingxia_browser::close(tab_id) {
        log::error!("failed to close browser tab {tab_id}: {err}");
    }
    if was_presented {
        activate_main_tab(appid, successor.as_deref());
    }
    sync_shell_layout(appid);
}

#[cfg(not(feature = "browser-runtime"))]
fn handle_compact_browser_tab_close(_appid: &str, _tab_id: &str) {}

#[cfg(feature = "browser-runtime")]
fn reset_browser_only_last_tab(tab_id: &str, aside: bool) -> bool {
    if !SELF_BROWSER_HOST.load(Ordering::Acquire) || aside {
        return false;
    }
    let tabs: Vec<_> = browser_tabs()
        .into_iter()
        .filter(|tab| !lingxia_browser::tab_is_aside(&tab.tab_id))
        .collect();
    if tabs.len() != 1 || tabs[0].tab_id != tab_id {
        return false;
    }
    if let Err(error) = lingxia_browser::open("about:blank", Some(tab_id)) {
        log::error!("failed to reset the browser-only root tab: {error}");
    }
    true
}

/// A main-area browser tab's right-click menu: the core's row menu (page
/// actions, Open in Side Panel, the close family) run over Windows' tabs.
#[cfg(feature = "browser-runtime")]
fn show_browser_tab_context_menu(appid: &str, tab_id: &str, screen_x: i32, screen_y: i32) {
    let Some(snapshot) = lingxia::browser_tab_menu(&main_area_menu_rows(), tab_id) else {
        return;
    };
    let Some(window) = owner_window_handle(appid) else {
        return;
    };
    let mut entries = Vec::new();
    let mut actions = Vec::new();
    for section in &snapshot.sections {
        if !entries.is_empty() && !section.items.is_empty() {
            entries.push(super::context_menu::ContextMenuEntry::separator());
            actions.push(None);
        }
        for item in &section.items {
            entries.push(surface_menu_entry(item));
            actions.push(Some(item.action.clone()));
        }
    }
    let appid = appid.to_string();
    let tab_id = tab_id.to_string();
    super::context_menu::show_context_menu_entries(
        window,
        (screen_x, screen_y),
        entries,
        Arc::new(move |index| {
            if let Some(action) = actions.get(index).cloned().flatten() {
                handle_browser_tab_menu_action(&appid, &tab_id, action);
            }
        }),
    );
}

#[cfg(not(feature = "browser-runtime"))]
fn show_browser_tab_context_menu(_appid: &str, _tab_id: &str, _screen_x: i32, _screen_y: i32) {}

#[cfg(feature = "browser-runtime")]
fn handle_browser_tab_menu_action(
    appid: &str,
    tab_id: &str,
    action: lingxia_shell::SurfaceMenuAction,
) {
    use lingxia_shell::{BrowserSurfaceMenuAction, SurfaceMenuAction, SurfaceMenuBuiltinAction};
    match action {
        SurfaceMenuAction::Browser {
            action: BrowserSurfaceMenuAction::Pin | BrowserSurfaceMenuAction::Unpin,
        } =>
        {
            #[cfg(feature = "browser-shell")]
            if let Some(tab) = browser_tab_summary(tab_id) {
                toggle_browser_tab_pin(appid, &tab);
            }
        }
        SurfaceMenuAction::Browser {
            action: BrowserSurfaceMenuAction::CopyLink,
        } => {
            if let Some(url) = browser_tab_summary(tab_id).and_then(|tab| tab.current_url) {
                let _ = super::clipboard::set_clipboard_text(&url);
            }
        }
        SurfaceMenuAction::Browser {
            action: BrowserSurfaceMenuAction::OpenInSide,
        } => move_browser_tab_to_side_panel(appid, tab_id),
        SurfaceMenuAction::Switcher {
            action: SurfaceMenuBuiltinAction::Close | SurfaceMenuBuiltinAction::CloseApp,
        } => handle_browser_tab_close(appid, tab_id),
        SurfaceMenuAction::Switcher {
            action: SurfaceMenuBuiltinAction::CloseOthers,
        } => close_main_area_rows(appid, tab_id, false),
        SurfaceMenuAction::Switcher {
            action: SurfaceMenuBuiltinAction::CloseAfter,
        } => close_main_area_rows(appid, tab_id, true),
        _ => {}
    }
}

/// Move a main-area tab into the side panel, keeping its WebView: the main
/// area presents a neighbour first, then the side panel takes the tab over.
#[cfg(feature = "browser-runtime")]
fn move_browser_tab_to_side_panel(appid: &str, tab_id: &str) {
    if presented_browser_tab().as_deref() == Some(tab_id) {
        let successor = adjacent_main_tab(tab_id, &HashSet::from([tab_id]));
        activate_main_tab(appid, successor.as_deref());
    }
    if let Err(err) = lingxia::move_browser_tab_to_side_panel(tab_id) {
        log::warn!("moving browser tab {tab_id} into the side panel refused: {err}");
        present_browser_tab_when_ready(appid, tab_id.to_string());
    }
    sync_shell_layout(appid);
}

#[cfg(feature = "browser-shell")]
fn show_pinned_site_context_menu(appid: &str, row_id: &str, screen_x: i32, screen_y: i32) {
    let Some((site_id, _, _)) = auxiliary_site_pin(row_id) else {
        return;
    };
    let Some(window) = owner_window_handle(appid) else {
        return;
    };
    let mut items = vec![lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserUnpin)];
    if lingxia_host_config::browser_system_pages_enabled() {
        items.push(lingxia_logic::i18n::t(
            lingxia_logic::I18nKey::BrowserBookmarks,
        ));
    }
    super::context_menu::show_context_menu_checked(
        window,
        (screen_x, screen_y),
        items,
        Vec::new(),
        Arc::new(move |index| match index {
            0 => {
                let _ = lingxia_shell::unpin_site_id(&site_id);
            }
            1 => {
                open_browser_system_page("bookmarks", None);
            }
            _ => {}
        }),
    );
}

#[cfg(not(feature = "browser-shell"))]
fn show_pinned_site_context_menu(_appid: &str, _row_id: &str, _screen_x: i32, _screen_y: i32) {}

/// The main surface showing `target_appid`, if it has one.
fn lxapp_main_surface_id(owner_appid: &str, target_appid: &str) -> Option<String> {
    let owner = lxapp::try_get(owner_appid)?;
    owner
        .surface_switcher_snapshot()
        .items
        .into_iter()
        .map(|item| item.surface_id)
        .find(|surface_id| {
            matches!(
                owner.main_surface_content(surface_id),
                Some(lingxia_surface::SurfaceContent::Lxapp { app_id, .. }) if app_id == target_appid
            )
        })
}

fn handle_main_surface_click(owner_appid: &str, surface_id: &str) {
    let Some(owner) = lxapp::try_get(owner_appid) else {
        return;
    };
    let Some(content) = owner.main_surface_content(surface_id) else {
        return;
    };
    let deferred = match &content {
        lingxia_surface::SurfaceContent::Browser { .. } => true,
        lingxia_surface::SurfaceContent::Native { capability, .. } => capability == "browser",
        _ => false,
    };
    // Activate the graph first so the incoming webview's first chrome pass
    // belongs to it. Present-then-activate left the previous tabbar on
    // screen: the page switched, but the visible webtag still carried the
    // outgoing group, and the follow-up sync only refreshed the hidden
    // owner webtag.
    if !deferred && !owner.set_active_main_surface(surface_id) {
        log::warn!("failed to activate Windows main surface {surface_id}");
        return;
    }
    if let Err(error) = present_main_surface(&owner, surface_id) {
        log::warn!("failed to present Windows main surface {surface_id}: {error}");
        return;
    }
    if deferred {
        return;
    }
    match &content {
        lingxia_surface::SurfaceContent::Lxapp { app_id, .. }
        | lingxia_surface::SurfaceContent::Page { app_id, .. } => {
            reveal_and_sync_sidebar(owner_appid, app_id);
        }
        _ => {
            sync_shell_layout(owner_appid);
        }
    }
}

fn ask_to_close_main_surface(owner_appid: &str, surface_id: &str) {
    let (appid, surface) = (owner_appid.to_string(), surface_id.to_string());
    super::terminal_panel::ask_to_close_surfaces(&[surface_id.to_string()], move || {
        handle_main_surface_close(&appid, &surface);
    });
}

fn handle_main_surface_close(owner_appid: &str, surface_id: &str) {
    let Some(owner) = lxapp::try_get(owner_appid) else {
        return;
    };
    let _ = close_main_surface_and_present(&owner, surface_id, "user");
}

fn close_main_surface_and_present(owner: &LxApp, surface_id: &str, reason: &str) -> bool {
    let content = owner.main_surface_content(surface_id);
    let outcome = owner.close_main_surface_deferred(surface_id, reason);
    if outcome.removed().is_empty() {
        return false;
    }
    for removed in outcome.removed() {
        discard_main_surface_provider(owner, removed, content.as_ref());
    }
    if let Some(active) = owner.surface_switcher_snapshot().active_surface_id
        && let Err(error) = present_successor_main(owner, &active)
    {
        log::warn!("failed to present successor main surface {active}: {error}");
    }
    sync_shell_layout(&owner.appid);
    true
}

fn show_main_surface_context_menu(
    owner_appid: &str,
    surface_id: &str,
    source_window: Option<isize>,
    screen_x: i32,
    screen_y: i32,
) {
    let Some(owner) = lxapp::try_get(owner_appid) else {
        return;
    };
    let Some(snapshot) = owner.shell_surface_menu_in_rows(surface_id, &main_area_menu_rows())
    else {
        return;
    };
    let Some(window) = source_window.or_else(|| owner_window_handle(owner_appid)) else {
        log::warn!("no source window for surface context menu {surface_id}");
        return;
    };
    let mut entries = Vec::new();
    let mut actions = Vec::new();
    for section in &snapshot.sections {
        if !entries.is_empty() && !section.items.is_empty() {
            entries.push(super::context_menu::ContextMenuEntry::separator());
            actions.push(None);
        }
        for item in &section.items {
            entries.push(surface_menu_entry(item));
            actions.push(Some(item.action.clone()));
        }
    }
    let title = owner
        .surface_switcher_snapshot()
        .items
        .iter()
        .find(|item| item.surface_id == surface_id)
        .map(surface_switcher_title)
        .unwrap_or_else(|| surface_id.to_string());
    let owner_appid = owner_appid.to_string();
    let surface_id = snapshot.surface_id;
    let revision = snapshot.revision;
    super::context_menu::show_context_menu_entries(
        window,
        (screen_x, screen_y),
        entries,
        Arc::new(move |index| {
            let Some(action) = actions.get(index).cloned().flatten() else {
                return;
            };
            handle_main_surface_menu_action(
                &owner_appid,
                &surface_id,
                revision,
                &title,
                window,
                action,
            );
        }),
    );
}

/// Retries the inline rename on the window thread after the pinned layout has
/// painted its title rects.
fn begin_rename_after_layout(
    window: isize,
    target_id: String,
    title: String,
    commit: super::text_input::InlineEditCommit,
    attempts: u8,
) {
    let posted = lingxia_windows_contract::post_to_window_thread(
        window,
        Box::new(move || {
            // Title rects are recorded by the chrome paint.
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::UpdateWindow(
                    windows::Win32::Foundation::HWND(window as *mut core::ffi::c_void),
                );
            }
            if super::chrome::begin_sidebar_surface_rename(
                window,
                &target_id,
                &title,
                commit.clone(),
            ) {
                return;
            }
            if attempts > 1 {
                begin_rename_after_layout(window, target_id, title, commit, attempts - 1);
            } else {
                log::warn!("sidebar row is unavailable for inline surface rename");
            }
        }),
    );
    if !posted {
        log::warn!("failed to schedule inline surface rename");
    }
}

fn surface_menu_entry(
    item: &lingxia_shell::SurfaceMenuItem,
) -> super::context_menu::ContextMenuEntry {
    use lingxia_logic::I18nKey;
    use lingxia_shell::{
        BrowserSurfaceMenuAction, LxappSurfaceMenuAction, SurfaceMenuAction,
        SurfaceMenuBuiltinAction,
    };
    let (label, icon) = match &item.action {
        SurfaceMenuAction::Information {} => (item.label.clone().unwrap_or_default(), None),
        SurfaceMenuAction::External { .. } => (item.label.clone().unwrap_or_default(), None),
        SurfaceMenuAction::Lxapp { action } => match action {
            LxappSurfaceMenuAction::Restart => (
                lingxia_logic::i18n::t(I18nKey::CapsuleRestart),
                Some(crate::WindowsDesignIcon::Restart),
            ),
            LxappSurfaceMenuAction::OpenInSide => (
                lingxia_logic::i18n::t(I18nKey::AsideOpenInSide),
                Some(crate::WindowsDesignIcon::AsideCollapse),
            ),
            LxappSurfaceMenuAction::Pin => (
                lingxia_logic::i18n::t(I18nKey::BrowserPinToSidebar),
                Some(crate::WindowsDesignIcon::Pin),
            ),
            LxappSurfaceMenuAction::Unpin => (
                lingxia_logic::i18n::t(I18nKey::BrowserUnpin),
                Some(crate::WindowsDesignIcon::Unpin),
            ),
            LxappSurfaceMenuAction::CleanCacheRestart => (
                lingxia_logic::i18n::t(I18nKey::CapsuleCleanCache),
                Some(crate::WindowsDesignIcon::CleanCache),
            ),
            LxappSurfaceMenuAction::Uninstall => (
                lingxia_logic::i18n::t(I18nKey::CapsuleUninstall),
                Some(crate::WindowsDesignIcon::Uninstall),
            ),
        },
        SurfaceMenuAction::Browser { action } => match action {
            BrowserSurfaceMenuAction::Pin => (
                lingxia_logic::i18n::t(I18nKey::BrowserPinToSidebar),
                Some(crate::WindowsDesignIcon::Pin),
            ),
            BrowserSurfaceMenuAction::Unpin => (
                lingxia_logic::i18n::t(I18nKey::BrowserUnpin),
                Some(crate::WindowsDesignIcon::Unpin),
            ),
            BrowserSurfaceMenuAction::CopyLink => (
                lingxia_logic::i18n::t(I18nKey::BrowserCopyLink),
                Some(crate::WindowsDesignIcon::Link),
            ),
            BrowserSurfaceMenuAction::OpenInSide => (
                lingxia_logic::i18n::t(I18nKey::AsideOpenInSide),
                Some(crate::WindowsDesignIcon::AsideCollapse),
            ),
        },
        SurfaceMenuAction::Switcher { action } => match action {
            SurfaceMenuBuiltinAction::MoveToAside => {
                (lingxia_logic::i18n::t(I18nKey::SurfaceMoveToAside), None)
            }
            SurfaceMenuBuiltinAction::Rename => {
                (lingxia_logic::i18n::t(I18nKey::SurfaceRename), None)
            }
            SurfaceMenuBuiltinAction::ResetTitle => {
                (lingxia_logic::i18n::t(I18nKey::SurfaceResetTitle), None)
            }
            SurfaceMenuBuiltinAction::Close => (
                lingxia_logic::i18n::t(I18nKey::SurfaceClose),
                Some(crate::WindowsDesignIcon::CloseX),
            ),
            SurfaceMenuBuiltinAction::CloseApp => (
                lingxia_logic::i18n::t(I18nKey::CommonClose),
                Some(crate::WindowsDesignIcon::CloseX),
            ),
            SurfaceMenuBuiltinAction::CloseOthers => (
                lingxia_logic::i18n::t(I18nKey::SurfaceCloseOthers),
                Some(crate::WindowsDesignIcon::CloseOtherTabs),
            ),
            SurfaceMenuBuiltinAction::CloseAfter => (
                lingxia_logic::i18n::t(I18nKey::SurfaceCloseAfter),
                Some(crate::WindowsDesignIcon::CloseTabsBelow),
            ),
        },
    };
    super::context_menu::ContextMenuEntry {
        label,
        enabled: item.enabled,
        checked: false,
        separator: false,
        icon,
        icon_svg: None,
    }
}

fn handle_main_surface_menu_action(
    owner_appid: &str,
    surface_id: &str,
    revision: u64,
    title: &str,
    window: isize,
    action: lingxia_shell::SurfaceMenuAction,
) {
    use lingxia_shell::{SurfaceMenuAction, SurfaceMenuBuiltinAction, SurfaceMenuIntent};
    match action {
        SurfaceMenuAction::Switcher {
            action: SurfaceMenuBuiltinAction::Rename,
        } => {
            let target_id = format!("{AUX_SURFACE_PREFIX}{surface_id}");
            let commit: super::text_input::InlineEditCommit = {
                let owner_appid = owner_appid.to_string();
                let surface_id = surface_id.to_string();
                Arc::new(move |value| {
                    let value = value.trim().to_string();
                    if value.is_empty() {
                        return;
                    }
                    perform_main_surface_menu_intent(
                        &owner_appid,
                        SurfaceMenuIntent {
                            revision,
                            surface_id: surface_id.clone(),
                            action: SurfaceMenuAction::Switcher {
                                action: SurfaceMenuBuiltinAction::Rename,
                            },
                            value: Some(value),
                        },
                    );
                })
            };
            if super::chrome::begin_sidebar_surface_rename(
                window,
                &target_id,
                title,
                commit.clone(),
            ) {
                return;
            }
            // A peek only draws the expanded rows; the editable row exists once
            // the sidebar is pinned, as the expand control would.
            if crate::window_host::close_sidebar_peek(window) {
                toggle_sidebar(owner_appid);
                begin_rename_after_layout(window, target_id, title.to_string(), commit, 3);
                return;
            }
            log::warn!("sidebar row is unavailable for inline surface rename");
        }
        // The close family spans every main-area row, browser tabs included.
        SurfaceMenuAction::Switcher {
            action:
                action @ (SurfaceMenuBuiltinAction::CloseOthers | SurfaceMenuBuiltinAction::CloseAfter),
        } => close_main_area_rows(
            owner_appid,
            surface_id,
            action == SurfaceMenuBuiltinAction::CloseAfter,
        ),
        // The menu's revision may be past by the time the user has answered.
        SurfaceMenuAction::Switcher {
            action: SurfaceMenuBuiltinAction::Close | SurfaceMenuBuiltinAction::CloseApp,
        } if is_terminal_main(owner_appid, surface_id) => {
            ask_to_close_main_surface(owner_appid, surface_id);
        }
        // Pin runs here so a full Pin grid can say so.
        SurfaceMenuAction::Lxapp {
            action:
                action @ (lingxia_shell::LxappSurfaceMenuAction::Pin
                | lingxia_shell::LxappSurfaceMenuAction::Unpin),
        } => {
            let appid = lxapp::try_get(owner_appid)
                .and_then(|owner| owner.main_surface_content(surface_id))
                .and_then(|content| match content {
                    lingxia_surface::SurfaceContent::Lxapp { app_id, .. } => Some(app_id),
                    _ => None,
                });
            if let Some(appid) = appid
                && set_lxapp_pin_with_limit(
                    owner_appid,
                    &appid,
                    action == lingxia_shell::LxappSurfaceMenuAction::Pin,
                )
            {
                sync_shell_layout(owner_appid);
            }
        }
        // Windows re-hosts the page itself (adopt the WebView as a runtime
        // aside, present the successor main), which the core's own handler
        // cannot do; route the intent to that path.
        SurfaceMenuAction::Lxapp {
            action: lingxia_shell::LxappSurfaceMenuAction::OpenInSide,
        } => {
            let appid = lxapp::try_get(owner_appid)
                .and_then(|owner| owner.main_surface_content(surface_id))
                .and_then(|content| match content {
                    lingxia_surface::SurfaceContent::Lxapp { app_id, .. } => Some(app_id),
                    _ => None,
                });
            if let Some(appid) = appid {
                demote_lxapp_main(&appid);
            }
        }
        action => perform_main_surface_menu_intent(
            owner_appid,
            SurfaceMenuIntent {
                revision,
                surface_id: surface_id.to_string(),
                action,
                value: None,
            },
        ),
    }
}

fn is_terminal_main(owner_appid: &str, surface_id: &str) -> bool {
    lxapp::try_get(owner_appid)
        .and_then(|owner| owner.main_surface_content(surface_id))
        .is_some_and(|content| {
            matches!(
                content,
                lingxia_surface::SurfaceContent::Native { capability, .. }
                    if capability == "terminal"
            )
        })
}

fn perform_main_surface_menu_intent(owner_appid: &str, intent: lingxia_shell::SurfaceMenuIntent) {
    let Some(owner) = lxapp::try_get(owner_appid) else {
        return;
    };
    let contents = owner
        .surface_switcher_snapshot()
        .items
        .into_iter()
        .filter_map(|item| {
            owner
                .main_surface_content(&item.surface_id)
                .map(|content| (item.surface_id, content))
        })
        .collect::<HashMap<_, _>>();
    let execution = owner.perform_shell_surface_menu_intent_deferred(intent);
    if !execution.accepted {
        return;
    }
    for removed in &execution.removed_surface_ids {
        discard_main_surface_provider(&owner, removed, contents.get(removed));
    }
    if execution.removed_surface_ids.is_empty() {
        owner.commit_shell_surface_layout();
    } else if let Some(active) = execution.snapshot.active_surface_id
        && let Err(error) = present_successor_main(&owner, &active)
    {
        log::warn!("failed to present successor main surface {active}: {error}");
    }
    sync_shell_layout(owner_appid);
}

fn present_main_surface(owner: &LxApp, surface_id: &str) -> Result<(), String> {
    present_main_surface_inner(owner, surface_id, None)
}

fn present_successor_main(owner: &LxApp, surface_id: &str) -> Result<(), String> {
    let content = owner
        .main_surface_content(surface_id)
        .ok_or_else(|| format!("unknown main surface: {surface_id}"))?;
    let deferred = matches!(content, lingxia_surface::SurfaceContent::Browser { .. })
        || matches!(
            content,
            lingxia_surface::SurfaceContent::Native { capability, .. }
                if capability == "browser"
        );
    if !deferred && !owner.set_active_main_surface(surface_id) {
        return Err(format!("failed to activate main surface: {surface_id}"));
    }
    present_main_surface(owner, surface_id)?;
    Ok(())
}

fn present_main_surface_inner(
    owner: &LxApp,
    surface_id: &str,
    completion: Option<ManagedSurfaceCompletion>,
) -> Result<(), String> {
    #[cfg(feature = "browser-runtime")]
    let mut completion = completion;
    let content = match owner.main_surface_content(surface_id) {
        Some(content) => content,
        // A declared side panel. As on macOS, only a terminal can take the main area instead.
        None => match panel_target_for_id(surface_id) {
            Some(PanelTarget::Terminal(request)) => {
                return present_aside_terminal_as_main(owner, request, completion);
            }
            _ => return Err(format!("unknown main surface: {surface_id}")),
        },
    };
    let result = crate::window_host::with_host_layout_batch(|| match content {
        lingxia_surface::SurfaceContent::Lxapp { app_id, path } => {
            clear_browser_presentation();
            // A main switch is a focus operation for a live lxapp. Reopening it
            // with its declaration path creates an initial-route WebView beside
            // the retained navigation stack and can leave that stale generation
            // intercepting the shell after the outgoing workspace closes.
            if let Some(app) = lxapp::try_get(&app_id) {
                if !present_current_lxapp_main(&app) {
                    return Err(format!("lxapp main is not ready: {app_id}"));
                }
                hide_inactive_native_main_panels(owner, surface_id);
                return Ok(());
            }
            let app_id = app_id.clone();
            let path = path.as_deref().unwrap_or_default().to_string();
            let owner_id = owner.appid.clone();
            let surface_id = surface_id.to_string();
            std::mem::drop(lingxia::task::spawn(async move {
                let channel = lxapp::resolve_open_channel(&app_id, None);
                if let Err(err) = lxapp::prepare_lxapp_open(&app_id, channel).await {
                    lxapp::notify_lxapp_open_blocked(&err);
                    return;
                }
                let _ = crate::window_host::with_host_layout_batch(|| {
                    let app = lxapp::open_lxapp(
                        &app_id,
                        LxAppStartupOptions::new(&path)
                            .start_only()
                            .set_release_type(channel),
                    )
                    .map_err(|error| error.to_string())?;
                    if !present_current_lxapp_main(&app) {
                        return Err(format!("lxapp main is not ready: {app_id}"));
                    }
                    if let Some(owner) = lxapp::try_get(&owner_id) {
                        hide_inactive_native_main_panels(&owner, &surface_id);
                    }
                    Ok(())
                });
            }));
            Ok(())
        }
        #[cfg(feature = "browser-runtime")]
        lingxia_surface::SurfaceContent::Browser { initial_url, .. } => {
            open_declared_browser(&owner.appid, surface_id, &initial_url, completion.take())
        }
        #[cfg(not(feature = "browser-runtime"))]
        lingxia_surface::SurfaceContent::Browser { .. } => {
            Err("browser runtime is unavailable".to_string())
        }
        lingxia_surface::SurfaceContent::Native { capability, .. } if capability == "terminal" => {
            clear_browser_presentation();
            if open_managed_native_surface(surface_id, &capability, None, "main", "") {
                hide_inactive_native_main_panels(owner, surface_id);
                Ok(())
            } else {
                Err(format!("native main is unavailable: {capability}"))
            }
        }
        #[cfg(feature = "browser-runtime")]
        lingxia_surface::SurfaceContent::Native { capability, .. } if capability == "browser" => {
            open_declared_browser(&owner.appid, surface_id, "about:blank", completion.take())
        }
        #[cfg(not(feature = "browser-runtime"))]
        lingxia_surface::SurfaceContent::Native { capability, .. } if capability == "browser" => {
            Err("browser runtime is unavailable".to_string())
        }
        other => Err(format!("unsupported Windows main surface: {other:?}")),
    });
    if let Some(completion) = completion {
        let mut completion = PresentationCompletion(Some(completion));
        completion.finish(
            result
                .as_ref()
                .map(|_| ())
                .map_err(|error| Error::internal(error.clone())),
        );
    }
    result
}

/// Opens the terminal declared as a side panel in the main area instead. It has no node in the
/// graph before its first open, so the graph gets it as a main here.
fn present_aside_terminal_as_main(
    owner: &LxApp,
    request: TerminalPanelRequest,
    completion: Option<ManagedSurfaceCompletion>,
) -> Result<(), String> {
    let id = request.panel_id;
    let content = lingxia_surface::SurfaceContent::Native {
        capability: "terminal".to_string(),
        instance_key: None,
    };
    let result = crate::window_host::with_host_layout_batch(|| {
        if !open_managed_native_surface(&id, "terminal", None, "main", "") {
            return Err(format!("terminal is unavailable: {id}"));
        }
        let mut presentation = lingxia_surface::SurfacePresentation::for_content(&content);
        presentation.automatic_title = Some(lingxia_logic::i18n::t(
            lingxia_logic::I18nKey::TerminalTitle,
        ));
        presentation.capabilities.rename = true;
        let opened = owner
            .open_host_main(lxapp::HostMainSurfaceRegistration {
                id: id.clone(),
                content,
                presentation,
            })
            .map(|_| ())
            .map_err(|error| error.to_string());
        // It is still declared as a side panel, and returns to its edge.
        owner.register_host_native_aside_declaration(&id, "terminal", panel_edge(request.position));
        if opened.is_err()
            && let Err(error) = hide_host_panel(&id)
        {
            log::warn!("the terminal {id} stays in the main area: {error}");
        }
        opened
    });
    PresentationCompletion(completion).finish(
        result
            .as_ref()
            .map(|_| ())
            .map_err(|error| Error::internal(error.clone())),
    );
    result
}

fn hide_inactive_native_main_panels(owner: &LxApp, active_surface_id: &str) {
    hide_native_main_panels_except(&owner.surface_switcher_snapshot(), active_surface_id);
}

fn hide_native_main_panels_except(
    switcher: &lingxia_surface::SurfaceSwitcherSnapshot,
    active_surface_id: &str,
) {
    for item in &switcher.items {
        if item.surface_id == active_surface_id
            || !matches!(item.content, SwitcherContentKind::Native { .. })
        {
            continue;
        }
        if is_panel_visible(&item.surface_id)
            && let Err(error) = hide_host_panel(&item.surface_id)
        {
            log::warn!(
                "failed to hide inactive Windows native main {}: {error}",
                item.surface_id
            );
        }
    }
}

fn discard_main_surface_provider(
    owner: &LxApp,
    surface_id: &str,
    content: Option<&lingxia_surface::SurfaceContent>,
) {
    let browser_tab = {
        #[cfg(feature = "browser-runtime")]
        {
            DECLARED_BROWSER_TABS
                .get()
                .and_then(|tabs| tabs.lock().ok())
                .and_then(|mut tabs| tabs.remove(surface_id))
        }
        #[cfg(not(feature = "browser-runtime"))]
        {
            None::<String>
        }
    };
    #[cfg(feature = "browser-runtime")]
    if let Some(tab_id) = browser_tab
        && let Err(error) = lingxia_browser::close(&tab_id)
    {
        log::warn!("failed to close browser provider for {surface_id}: {error}");
    }
    #[cfg(not(feature = "browser-runtime"))]
    let _ = browser_tab;

    #[cfg(feature = "terminal-runtime")]
    let destroyed_terminal = matches!(
        content,
        Some(lingxia_surface::SurfaceContent::Native { capability, .. })
            if capability == "terminal"
    );
    #[cfg(not(feature = "terminal-runtime"))]
    let destroyed_terminal = false;
    #[cfg(feature = "terminal-runtime")]
    if destroyed_terminal {
        super::terminal_panel::destroy_windows_terminal_panel(surface_id);
    }
    if !destroyed_terminal
        && is_panel_visible(surface_id)
        && let Err(error) = hide_host_panel(surface_id)
    {
        log::warn!("failed to close native provider for {surface_id}: {error}");
    }
    if let Some(lingxia_surface::SurfaceContent::Lxapp { app_id, .. }) = content
        && app_id.as_str() != owner.appid.as_str()
        && let Err(error) = lxapp::close_lxapp(app_id)
    {
        log::warn!("failed to close lxapp provider {app_id}: {error}");
    }
}

fn handle_lxapp_auxiliary_click(owner_appid: &str, target_appid: &str) {
    focus_or_open_lxapp(owner_appid, target_appid);
    reveal_and_sync_sidebar(owner_appid, target_appid);
}

fn handle_lxapp_auxiliary_close(owner_appid: &str, target_appid: &str) {
    if !main_lxapp_closable(target_appid) {
        return;
    }
    let was_active = presented_browser_tab().is_none()
        && active_main_lxapp_id().as_deref() == Some(target_appid);
    let row_id = format!("{AUX_LXAPP_PREFIX}{target_appid}");
    let successor = was_active
        .then(|| adjacent_main_tab(&row_id, &HashSet::from([row_id.as_str()])))
        .flatten();
    if let Err(err) = lxapp::close_lxapp(target_appid) {
        log::error!("failed to close sidebar lxapp {target_appid}: {err}");
    }
    if let Some(owner) = lxapp::try_get(owner_appid) {
        owner.forget_surface(target_appid);
    }
    if was_active {
        activate_main_tab(owner_appid, successor.as_deref());
    }
    sync_shell_layout(owner_appid);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LxappShortcutAction {
    Open,
    Focus,
    PromoteAside,
}

fn lxapp_shortcut_action(current: Option<lxapp::LxAppOpenRegion>) -> LxappShortcutAction {
    match current {
        None => LxappShortcutAction::Open,
        Some(lxapp::LxAppOpenRegion::Main | lxapp::LxAppOpenRegion::Sheet) => {
            LxappShortcutAction::Focus
        }
        Some(lxapp::LxAppOpenRegion::Aside) => LxappShortcutAction::PromoteAside,
    }
}

fn reveal_sidebar_group_items(appid: &str) {
    update_sidebar_ui_state(appid, |state| {
        state.items_collapsed = false;
    });
}

fn reveal_and_sync_sidebar(owner_appid: &str, target_appid: &str) {
    reveal_sidebar_group_items(target_appid);
    sync_shell_layout(owner_appid);
    if target_appid != owner_appid {
        sync_shell_layout(target_appid);
    }
}

fn focus_or_open_lxapp(_owner_appid: &str, target_appid: &str) {
    let current_region = lxapp::open_region(target_appid);
    clear_browser_presentation();
    match lxapp_shortcut_action(current_region) {
        LxappShortcutAction::Focus => focus_existing_main_lxapp(target_appid),
        LxappShortcutAction::Open => {
            open_pinned_lxapp_main(target_appid);
        }
        LxappShortcutAction::PromoteAside => {
            let surface_id = lxapp::try_get(target_appid)
                .and_then(|app| app.open_panel_id())
                .or_else(|| panel_item_for_lxapp(target_appid).map(|(panel_id, _, _)| panel_id))
                .unwrap_or_else(|| target_appid.to_string());
            if promote_lxapp_aside(&surface_id) {
                return;
            }
            // A refused in-place move still opens the Pin's main, at the cost
            // of a restart.
            close_managed_aside_child(&surface_id);
            if lxapp::open_region(target_appid).is_some() {
                log::warn!("failed to close pinned lxapp aside before promotion: {target_appid}");
                return;
            }
            open_pinned_lxapp_main(target_appid);
        }
    }
}

fn open_pinned_lxapp_main(target_appid: &str) {
    let appid = target_appid.to_string();
    std::mem::drop(lingxia::task::spawn(async move {
        let channel = lxapp::resolve_open_channel(&appid, None);
        if let Err(err) = lxapp::prepare_lxapp_open(&appid, channel).await {
            lxapp::notify_lxapp_open_blocked(&err);
            return;
        }
        match lxapp::open_lxapp(
            &appid,
            LxAppStartupOptions::default().set_release_type(channel),
        ) {
            Ok(_) => focus_existing_main_lxapp(&appid),
            Err(err) => log::warn!("failed to open pinned lxapp {appid}: {err}"),
        }
    }));
}

/// Focus an already-open main without running its startup path again. Reopening
/// with default options presents the initial route while retaining the live
/// navigation/tab state, producing mismatched content and sidebar selection.
fn focus_existing_main_lxapp(appid: &str) {
    match lxapp::try_get(appid) {
        Some(app) => {
            app.set_active_main();
            if !present_current_lxapp_main(&app) {
                log::warn!("failed to present focused main lxapp {appid}");
            }
        }
        None => log::warn!("failed to focus missing main lxapp {appid}"),
    }
}

/// Main-area row ids in the order the sidebar last laid them out: the graph's.
fn ordered_main_tabs() -> Vec<String> {
    main_area_rows().into_iter().map(|row| row.row_id).collect()
}

fn adjacent_main_tab(current: &str, excluded: &HashSet<&str>) -> Option<String> {
    let order = ordered_main_tabs();
    let index = order.iter().position(|id| id == current)?;
    order
        .iter()
        .skip(index + 1)
        .chain(order[..index].iter().rev())
        .find(|id| !excluded.contains(id.as_str()))
        .cloned()
}

#[cfg(feature = "browser-runtime")]
fn adjacent_browser_tab_in_mode(
    current: &str,
    aside: bool,
    excluded: &HashSet<&str>,
) -> Option<String> {
    let tabs: Vec<String> = browser_tabs()
        .into_iter()
        .filter(|tab| lingxia_browser::tab_is_aside(&tab.tab_id) == aside)
        .map(|tab| tab.tab_id)
        .collect();
    let index = tabs.iter().position(|id| id == current)?;
    tabs.iter()
        .skip(index + 1)
        .chain(tabs[..index].iter().rev())
        .find(|id| !excluded.contains(id.as_str()))
        .cloned()
}

fn activate_main_tab(owner_appid: &str, tab_id: Option<&str>) {
    match tab_id {
        Some(tab_id) if auxiliary_lxapp_id(tab_id).is_some() => {
            focus_or_open_lxapp(owner_appid, auxiliary_lxapp_id(tab_id).unwrap());
        }
        Some(tab_id) => handle_browser_tab_click(owner_appid, tab_id),
        None => return_to_lxapp_from_browser(),
    }
}

fn panel_startup_options(
    path: &str,
    page: Option<&str>,
    query: Option<&serde_json::Value>,
) -> lingxia::Result<LxAppStartupOptions> {
    if page.is_some() || query.is_some() {
        return LxAppStartupOptions::for_page(page, query).map_err(lingxia::Error::invalid_arg);
    }
    Ok(LxAppStartupOptions::new(path))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LxappContextMenuAction {
    TogglePin,
    OpenInSide,
    Restart,
    CleanCacheRestart,
    Uninstall,
    More { token: String },
}

fn push_lxapp_context_menu_item(
    items: &mut Vec<String>,
    actions: &mut Vec<Option<LxappContextMenuAction>>,
    label: String,
    action: Option<LxappContextMenuAction>,
) {
    items.push(label);
    actions.push(action);
}

fn build_lxapp_context_menu(
    is_home: bool,
    pinned: bool,
    header_item: String,
) -> (Vec<String>, Vec<Option<LxappContextMenuAction>>) {
    let mut items = Vec::new();
    let mut actions = Vec::new();
    push_lxapp_context_menu_item(&mut items, &mut actions, header_item, None);
    push_lxapp_context_menu_item(&mut items, &mut actions, String::new(), None);
    if !is_home {
        push_lxapp_context_menu_item(
            &mut items,
            &mut actions,
            lingxia_logic::i18n::t(if pinned {
                lingxia_logic::I18nKey::BrowserUnpin
            } else {
                lingxia_logic::I18nKey::BrowserPinToSidebar
            }),
            Some(LxappContextMenuAction::TogglePin),
        );
        push_lxapp_context_menu_item(&mut items, &mut actions, String::new(), None);
    }
    push_lxapp_context_menu_item(
        &mut items,
        &mut actions,
        lingxia_logic::i18n::t(lingxia_logic::I18nKey::CapsuleRestart),
        Some(LxappContextMenuAction::Restart),
    );
    push_lxapp_context_menu_item(
        &mut items,
        &mut actions,
        lingxia_logic::i18n::t(lingxia_logic::I18nKey::CapsuleCleanCache),
        Some(LxappContextMenuAction::CleanCacheRestart),
    );
    if !is_home {
        // The mirror of the aside tab's "Open in Main Area": the live app
        // moves beside the main without restarting. Home is the root main.
        push_lxapp_context_menu_item(&mut items, &mut actions, String::new(), None);
        push_lxapp_context_menu_item(
            &mut items,
            &mut actions,
            lingxia_logic::i18n::t(lingxia_logic::I18nKey::AsideOpenInSide),
            Some(LxappContextMenuAction::OpenInSide),
        );
        push_lxapp_context_menu_item(&mut items, &mut actions, String::new(), None);
        push_lxapp_context_menu_item(
            &mut items,
            &mut actions,
            lingxia_logic::i18n::t(lingxia_logic::I18nKey::CapsuleUninstall),
            Some(LxappContextMenuAction::Uninstall),
        );
    }
    (items, actions)
}

fn lxapp_context_menu_header(
    target_appid: &str,
    app_name: Option<&str>,
    version: Option<&str>,
    release_type: Option<&str>,
) -> String {
    let mut header = app_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(target_appid)
        .to_string();
    if let Some(version) = version.map(str::trim).filter(|version| !version.is_empty()) {
        header.push_str(" · ");
        header.push_str(version);
    }
    if release_type
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("draft")
    {
        header.push_str(" [DRAFT]");
    }
    header
}

fn show_lxapp_auxiliary_context_menu(
    owner_appid: &str,
    target_appid: &str,
    source_window: Option<isize>,
    screen_x: i32,
    screen_y: i32,
) {
    let Some(window) = source_window.or_else(|| owner_window_handle(owner_appid)) else {
        log::warn!("no source window for lxapp context menu {target_appid}");
        return;
    };
    let target = lxapp::try_get(target_appid);
    let info = target.as_ref().map(|target| target.get_lxapp_info());
    let is_home = is_home_lxapp(target_appid);
    let pinned = is_lxapp_pinned(target_appid);
    let display_name = lxapp::lxapp_display_name(target_appid)
        .or_else(|| info.as_ref().map(|info| info.app_name.clone()));
    let header_item = lxapp_context_menu_header(
        target_appid,
        display_name.as_deref(),
        info.as_ref().map(|info| info.version.as_str()),
        info.as_ref().map(|info| info.release_type.as_str()),
    );
    let (mut items, mut actions) = build_lxapp_context_menu(is_home, pinned, header_item);
    if let Some(snapshot) = target.as_ref().map(|target| target.more_actions())
        && !snapshot.items.is_empty()
    {
        let mut custom_items = Vec::with_capacity(snapshot.items.len() + 1);
        let mut custom_actions = Vec::with_capacity(snapshot.items.len() + 1);
        custom_items.push(String::new());
        custom_actions.push(None);
        for (index, item) in snapshot.items.into_iter().enumerate() {
            custom_items.push(item.label);
            custom_actions.push(Some(LxappContextMenuAction::More {
                token: format!("more:{}:{index}", snapshot.generation),
            }));
        }
        items.extend(custom_items);
        actions.extend(custom_actions);
    }
    let entries = items
        .iter()
        .zip(actions.iter())
        .map(|(label, action)| {
            if label.is_empty() {
                super::context_menu::ContextMenuEntry::separator()
            } else {
                super::context_menu::ContextMenuEntry {
                    label: label.clone(),
                    enabled: action.is_some(),
                    checked: false,
                    separator: false,
                    icon: None,
                    icon_svg: None,
                }
            }
        })
        .collect();
    let owner_appid = owner_appid.to_string();
    let target_appid = target_appid.to_string();
    super::context_menu::show_context_menu_entries(
        window,
        (screen_x, screen_y),
        entries,
        Arc::new(move |index| match actions.get(index).cloned().flatten() {
            Some(LxappContextMenuAction::TogglePin)
                if set_lxapp_pin_with_limit(&owner_appid, &target_appid, !pinned) =>
            {
                sync_shell_layout(&owner_appid);
            }
            Some(LxappContextMenuAction::TogglePin) => {}
            Some(LxappContextMenuAction::OpenInSide) => {
                demote_lxapp_main(&target_appid);
            }
            Some(LxappContextMenuAction::Restart) => {
                schedule_lxapp_cold_restart(target_appid.clone(), false);
            }
            Some(LxappContextMenuAction::CleanCacheRestart) => {
                schedule_lxapp_cold_restart(target_appid.clone(), true);
            }
            Some(LxappContextMenuAction::Uninstall) => {
                schedule_lxapp_capsule_action(target_appid.clone(), "uninstall");
            }
            Some(LxappContextMenuAction::More { token }) => {
                if let Some(target) = lxapp::try_get(&target_appid) {
                    let _ = target.on_lxapp_event(LxAppUiEventType::CapsuleClick, token);
                }
            }
            None => {}
        }),
    );
}

/// Whether `window` is wrapped in a simulator device frame. Always `false` when
/// the `device-frame` feature is off — production shell hosts never are, so they
/// don't compile (or depend on) the device-frame module.
#[cfg(feature = "device-frame")]
fn window_has_device_frame(window: isize) -> bool {
    crate::device_frame::window_has_device_frame(window)
}

#[cfg(not(feature = "device-frame"))]
fn window_has_device_frame(_window: isize) -> bool {
    false
}

#[cfg(feature = "device-frame")]
fn window_device_frame_is_touch(window: isize) -> bool {
    crate::device_frame::window_device_frame_is_touch(window)
}

#[cfg(not(feature = "device-frame"))]
fn window_device_frame_is_touch(_window: isize) -> bool {
    false
}

/// Whether `window`'s device frame owns the window controls (toolbar dots),
/// which is what suppresses the shell's own caption buttons.
#[cfg(feature = "device-frame")]
fn device_frame_owns_window_controls(window: isize) -> bool {
    crate::device_frame::device_frame_owns_window_controls(window)
}

#[cfg(not(feature = "device-frame"))]
fn device_frame_owns_window_controls(_window: isize) -> bool {
    false
}

/// Height of the device frame's simulated status bar for `window` (0 when the
/// window is not framed or the device has no status bar). The shell reserves
/// this strip at the top so the navigation bar + content sit below the status
/// bar instead of under it.
#[cfg(feature = "device-frame")]
fn device_frame_status_bar_height(window: isize) -> i32 {
    crate::device_frame::device_frame_status_bar_height(window)
}

#[cfg(feature = "device-frame")]
/// The simulated host's tab bar: its items' band, the strip below them, and how far its items
/// stand from the band's top. All at the frame's scale: this thread's may be another.
fn device_frame_tab_bar(window: isize) -> Option<(i32, i32, i32)> {
    let (bar, scale) = crate::device_frame::device_frame_tab_bar(window)?;
    let items = (f64::from(BOTTOM_TABBAR_CONTENT_HEIGHT) * scale).round() as i32;
    Some((bar.height, bar.growth, ((bar.height - items) / 2).max(0)))
}

#[cfg(not(feature = "device-frame"))]
fn device_frame_tab_bar(_window: isize) -> Option<(i32, i32, i32)> {
    None
}

/// The simulated phone an immersive bar floats on.
#[cfg(feature = "device-frame")]
fn device_frame_tab_capsule(window: isize) -> Option<super::chrome::TabCapsuleScreen> {
    let (width, scale, capsule) = crate::device_frame::device_frame_tab_capsule(window)?;
    Some(super::chrome::TabCapsuleScreen {
        width,
        bottom_gap: capsule.bottom_gap,
        top_margin: capsule.top_margin,
        text_percent: capsule.text_percent,
        scale,
    })
}

#[cfg(not(feature = "device-frame"))]
fn device_frame_tab_capsule(_window: isize) -> Option<super::chrome::TabCapsuleScreen> {
    None
}

#[cfg(not(feature = "device-frame"))]
fn device_frame_status_bar_height(_window: isize) -> i32 {
    0
}

#[cfg(feature = "device-frame")]
fn set_device_frame_status_bar_style(
    window: isize,
    foreground: u32,
    background: u32,
    transparent: bool,
) {
    crate::device_frame::set_device_frame_status_bar_style(
        window,
        foreground,
        background,
        transparent,
    );
}

#[cfg(not(feature = "device-frame"))]
fn set_device_frame_status_bar_style(
    _window: isize,
    _foreground: u32,
    _background: u32,
    _transparent: bool,
) {
}

#[cfg(feature = "device-frame")]
fn set_device_frame_capsule_colors(window: isize, background: u32, foreground: u32, divider: u32) {
    crate::device_frame::set_device_frame_capsule_colors(
        window,
        crate::device_frame::CapsuleColors {
            background,
            foreground,
            divider,
        },
    );
}

#[cfg(not(feature = "device-frame"))]
fn set_device_frame_capsule_colors(
    _window: isize,
    _background: u32,
    _foreground: u32,
    _divider: u32,
) {
}

fn schedule_lxapp_capsule_action(appid: String, action: &'static str) {
    std::mem::drop(lingxia::task::spawn_blocking_handle(move || {
        let Some(app) = lxapp::try_get(&appid) else {
            log::warn!("failed to {action} sidebar lxapp {appid}: lxapp is not active");
            return;
        };
        if action == "uninstall" && is_home_lxapp(&appid) {
            log::warn!("ignoring Uninstall request for home lxapp '{appid}'");
            return;
        }
        if !app.on_lxapp_event(LxAppUiEventType::CapsuleClick, action.to_string()) {
            log::warn!("failed to {action} sidebar lxapp {appid}");
        }
    }));
}

fn schedule_lxapp_cold_restart(appid: String, clear_cache: bool) {
    // Native context-menu callbacks run on the WebView UI thread. WebView2's
    // synchronous Reload command rejects that thread, after the app service
    // has already restarted, leaving fresh logic behind stale DOM. Run the
    // complete cache/restart/reload transaction on a blocking worker instead.
    std::mem::drop(lingxia::task::spawn_blocking_handle(move || {
        let result = (|| {
            let app =
                lxapp::try_get(&appid).ok_or_else(|| format!("lxapp is not active: {appid}"))?;
            if clear_cache {
                app.clear_user_cache().map_err(|err| err.to_string())?;
            }
            app.cold_restart().map_err(|err| err.to_string())
        })();
        if let Err(err) = result {
            let action = if clear_cache {
                "clean cache + restart"
            } else {
                "restart"
            };
            log::warn!("failed to {action} sidebar lxapp {appid}: {err}");
        }
    }));
}

/// Presents `tab_id`'s webview over the main content card, retrying while
/// the tab's WebView creation is still in flight (new tabs create their
/// webview asynchronously).
#[cfg(feature = "browser-runtime")]
fn present_browser_tab_when_ready(appid: &str, tab_id: String) {
    present_browser_tab_when_ready_with_policy(appid, tab_id, false);
}

#[cfg(feature = "browser-runtime")]
fn present_browser_tab_when_ready_with_policy(
    appid: &str,
    tab_id: String,
    allow_intentional_blank: bool,
) {
    present_browser_tab_when_ready_inner(appid, tab_id, allow_intentional_blank, None, None);
}

#[cfg(feature = "browser-runtime")]
fn present_declared_browser_tab_when_ready(
    appid: &str,
    surface_id: &str,
    tab_id: String,
    allow_intentional_blank: bool,
    completion: Option<ManagedSurfaceCompletion>,
) {
    present_browser_tab_when_ready_inner(
        appid,
        tab_id,
        allow_intentional_blank,
        Some(surface_id.to_string()),
        completion,
    );
}

#[cfg(feature = "browser-runtime")]
fn present_browser_tab_when_ready_inner(
    appid: &str,
    tab_id: String,
    allow_intentional_blank: bool,
    activate_surface_id: Option<String>,
    completion: Option<ManagedSurfaceCompletion>,
) {
    // Made when the browser first shows, so the start page opens drawn.
    let _ = live_start_page();
    let mut completion = PresentationCompletion(completion);
    if let Err(err) = reactivate_browser_tab_if_needed(&tab_id) {
        log::warn!("failed to reactivate browser tab {tab_id}: {err}");
        completion.finish(Err(Error::internal(err.to_string())));
        return;
    }
    let owner_appid = appid.to_string();
    // A second request for the tab already being presented, with no surface of its own to
    // activate, joins that presentation: superseding it would fail the caller waiting on it.
    {
        let mut running = BROWSER_PRESENTATION
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(running) = running.as_mut().filter(|running| {
            running.tab_id == tab_id
                && BROWSER_PRESENT_EPOCH.load(Ordering::Relaxed) == running.epoch
                && (activate_surface_id.is_none() || activate_surface_id == running.surface_id)
        }) {
            running.joined.push(completion);
            return;
        }
    }
    let epoch = BROWSER_PRESENT_EPOCH.fetch_add(1, Ordering::Relaxed) + 1;
    let superseded = BROWSER_PRESENTATION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(BrowserPresentation {
            epoch,
            tab_id: tab_id.clone(),
            surface_id: activate_surface_id.clone(),
            joined: Vec::new(),
        });
    for mut joined in superseded.into_iter().flat_map(|running| running.joined) {
        joined.finish(Err(Error::internal(
            "browser presentation was superseded".to_string(),
        )));
    }
    std::mem::drop(lingxia::task::spawn(async move {
        let mut completion = completion;
        let previous_tab = presented_browser_tab();
        let previous_group = presented_browser_group_appid();
        for attempt in 0..PRESENT_BROWSER_TAB_MAX_RETRY {
            if BROWSER_PRESENT_EPOCH.load(Ordering::Relaxed) != epoch {
                finish_browser_presentation(
                    epoch,
                    &mut completion,
                    Err(Error::internal(
                        "browser presentation was superseded".to_string(),
                    )),
                );
                return;
            }
            let Some(tab) = browser_tab_summary(&tab_id) else {
                // Tab was closed while waiting.
                finish_browser_presentation(
                    epoch,
                    &mut completion,
                    Err(Error::not_found(format!(
                        "browser tab closed before presentation: {tab_id}"
                    ))),
                );
                return;
            };
            let webtag = WebTag::new(
                lingxia_browser::BUILTIN_BROWSER_APPID,
                &tab.path,
                Some(tab.session_id),
            );
            let first_presentation = current_window_layout(webtag.key()).is_empty();

            // Do not use `present_webview_in_active_group` as the readiness
            // probe: once a handler exists that call changes the active host
            // immediately. Prime the incoming WebView's FINAL shell layout
            // first, so neither main nor attached panels ever paint an empty
            // or inherited intermediate frame.
            if find_webview_handler(&webtag).is_none() {
                if attempt + 1 == PRESENT_BROWSER_TAB_MAX_RETRY {
                    log::error!("failed to present browser tab {tab_id}: WebView not ready");
                    finish_browser_presentation(
                        epoch,
                        &mut completion,
                        Err(Error::internal(format!(
                            "browser WebView was not ready: {tab_id}"
                        ))),
                    );
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(
                    PRESENT_BROWSER_TAB_RETRY_DELAY_MS,
                ))
                .await;
                continue;
            }

            // A WebView2 controller exists before its first document frame is
            // ready. Keep the old main until the target document is
            // interactive and has real body content. The Runner's explicit
            // blank new tab is the exception: about:blank is its final content,
            // so waiting for a child element would add the full retry delay.
            let wait_for_first_content =
                first_presentation && !SELF_BROWSER_HOST.load(Ordering::Acquire);
            let content_ready = if wait_for_first_content {
                browser_tab_first_content_ready(&tab_id, allow_intentional_blank).await
            } else {
                true
            };
            if BROWSER_PRESENT_EPOCH.load(Ordering::Relaxed) != epoch {
                finish_browser_presentation(
                    epoch,
                    &mut completion,
                    Err(Error::internal(
                        "browser presentation was superseded".to_string(),
                    )),
                );
                return;
            }
            if !content_ready && attempt + 1 < PRESENT_BROWSER_TAB_MAX_RETRY {
                tokio::time::sleep(std::time::Duration::from_millis(
                    PRESENT_BROWSER_TAB_RETRY_DELAY_MS,
                ))
                .await;
                continue;
            }
            if !content_ready {
                // Never strand a slow/unusual page in the background forever;
                // after the normal readiness window, present its loading view.
                log::warn!("browser tab {tab_id} had no first-content signal before presentation");
            }

            let group_appid = previous_group
                .clone()
                .or_else(active_main_lxapp_id)
                .unwrap_or_else(|| owner_appid.clone());
            set_presented_browser_group_appid(Some(group_appid));
            set_presented_browser_tab(Some(tab_id.clone()));
            if !browser_tab_shell_layout_is_current(&owner_appid, &webtag)
                && !prime_browser_tab_shell_layout(&owner_appid, &webtag)
            {
                set_presented_browser_tab(previous_tab.clone());
                set_presented_browser_group_appid(previous_group.clone());
                log::error!("failed to prime shell layout for browser tab {tab_id}");
                finish_browser_presentation(
                    epoch,
                    &mut completion,
                    Err(Error::internal(format!(
                        "failed to prime browser shell layout: {tab_id}"
                    ))),
                );
                return;
            }

            let result = if first_presentation {
                crate::window_host::present_webview_over_active_group_with_snapshot_guard(
                    &webtag,
                    BROWSER_FIRST_FRAME_GUARD_MS,
                )
            } else {
                crate::window_host::present_webview_over_active_group(&webtag)
            };
            match result {
                Ok(()) => {
                    if browser_tab_summary(&tab_id).is_none() {
                        undo_closed_tab_presentation(&owner_appid, &tab_id, epoch);
                        finish_browser_presentation(
                            epoch,
                            &mut completion,
                            Err(Error::not_found(format!(
                                "browser tab closed during presentation: {tab_id}"
                            ))),
                        );
                        return;
                    }
                    settle_browser_presentation(
                        &owner_appid,
                        activate_surface_id.as_deref(),
                        epoch,
                        previous_tab,
                        previous_group,
                        &mut completion,
                    );
                    return;
                }
                Err(err) => {
                    set_presented_browser_tab(previous_tab.clone());
                    set_presented_browser_group_appid(previous_group.clone());
                    sync_shell_layout(&owner_appid);
                    if attempt + 1 == PRESENT_BROWSER_TAB_MAX_RETRY {
                        log::error!("failed to present browser tab {tab_id}: {err}");
                        finish_browser_presentation(
                            epoch,
                            &mut completion,
                            Err(Error::internal(format!(
                                "failed to present browser tab {tab_id}: {err}"
                            ))),
                        );
                        return;
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(
                PRESENT_BROWSER_TAB_RETRY_DELAY_MS,
            ))
            .await;
        }
    }));
}

/// Makes the surface of presentation `epoch` the active main, now that its tab was shown. A main
/// asked for since has the window, and stays the active one.
#[cfg(feature = "browser-runtime")]
fn settle_browser_presentation(
    owner_appid: &str,
    activate_surface_id: Option<&str>,
    epoch: u64,
    previous_tab: Option<String>,
    previous_group: Option<String>,
    completion: &mut PresentationCompletion,
) {
    if BROWSER_PRESENT_EPOCH.load(Ordering::Relaxed) != epoch {
        finish_browser_presentation(
            epoch,
            completion,
            Err(Error::internal(
                "browser presentation was superseded".to_string(),
            )),
        );
        return;
    }
    if let Some(surface_id) = activate_surface_id {
        let Some(owner) = lxapp::try_get(owner_appid) else {
            finish_browser_presentation(
                epoch,
                completion,
                Err(Error::not_found(format!(
                    "surface owner closed before presentation: {owner_appid}"
                ))),
            );
            return;
        };
        if !owner.set_active_main_surface(surface_id) {
            set_presented_browser_tab(previous_tab.clone());
            set_presented_browser_group_appid(previous_group);
            // A tab moved into the side panel meanwhile stays there.
            if let Some(previous_tab) =
                previous_tab.filter(|tab| !lingxia_browser::tab_is_standalone(tab))
            {
                present_browser_tab_when_ready(owner_appid, previous_tab);
            } else if let Err(error) = restore_presented_group_main() {
                log::warn!(
                    "failed to restore previous main after browser activation race: {error}"
                );
            }
            finish_browser_presentation(
                epoch,
                completion,
                Err(Error::invalid_arg(format!(
                    "unknown declared browser surface: {surface_id}"
                ))),
            );
            return;
        }
        hide_inactive_native_main_panels(&owner, surface_id);
    }
    // The target is visible with the final layout now; this pass only mirrors that state to
    // hidden lxapp webtags and refreshes chrome data that changed while it was loading.
    sync_shell_layout(owner_appid);
    finish_browser_presentation(epoch, completion, Ok(()));
}

/// Ends presentation `epoch` for its caller and every request that joined it.
#[cfg(feature = "browser-runtime")]
fn finish_browser_presentation(
    epoch: u64,
    completion: &mut PresentationCompletion,
    result: Result<(), Error>,
) {
    let joined = {
        let mut running = BROWSER_PRESENTATION
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match running.take() {
            Some(current) if current.epoch == epoch => current.joined,
            other => {
                *running = other;
                Vec::new()
            }
        }
    };
    for mut joined in joined {
        joined.finish(result.clone());
    }
    completion.finish(result);
}

#[cfg(feature = "browser-runtime")]
fn browser_tab_shell_layout_is_current(owner_appid: &str, webtag: &WebTag) -> bool {
    let current = current_window_layout(webtag.key());
    let desired = if SELF_BROWSER_HOST.load(Ordering::Acquire) {
        build_self_browser_window_layout(webtag)
    } else {
        let Some(app) = lxapp::try_get(owner_appid) else {
            return false;
        };
        match app.peek_current_page() {
            Some(path) if !path.is_empty() => build_window_layout(&app, &path),
            _ => content_agnostic_window_layout(&app),
        }
    };
    current.downcast_ref::<WindowsShellWindowLayout>() == Some(&desired)
}

/// Installs the incoming browser WebView's final chrome/layout without
/// touching the still-visible outgoing main WebView. The target is still on
/// its temporary helper window here, whose layout backend intentionally skips
/// host synchronization while the primary shell host is active.
#[cfg(feature = "browser-runtime")]
fn prime_browser_tab_shell_layout(owner_appid: &str, webtag: &WebTag) -> bool {
    if SELF_BROWSER_HOST.load(Ordering::Acquire) {
        install_shell_chrome_event_handler(webtag, lingxia_browser::BUILTIN_BROWSER_APPID);
        return set_webview_window_layout(
            webtag,
            WindowsWindowLayout::new(build_self_browser_window_layout(webtag)),
        )
        .is_ok();
    }
    let Some(app) = lxapp::try_get(owner_appid) else {
        return false;
    };
    install_shell_chrome_event_handler(webtag, &app.appid);
    let layout = match app.peek_current_page() {
        Some(path) if !path.is_empty() => build_window_layout(&app, &path),
        _ => content_agnostic_window_layout(&app),
    };
    set_webview_window_layout(webtag, WindowsWindowLayout::new(layout)).is_ok()
}

#[cfg(feature = "browser-runtime")]
async fn browser_tab_first_content_ready(tab_id: &str, allow_intentional_blank: bool) -> bool {
    const FIRST_CONTENT_SCRIPT: &str = r#"
        (() => document.readyState !== "loading"
            && !!document.body
            && location.href !== "about:blank"
            && document.body.childElementCount > 0)()
    "#;
    const FIRST_CONTENT_OR_BLANK_SCRIPT: &str = r#"
        (() => document.readyState !== "loading"
            && !!document.body
            && (location.href === "about:blank"
                || document.body.childElementCount > 0))()
    "#;
    let script = if allow_intentional_blank {
        FIRST_CONTENT_OR_BLANK_SCRIPT
    } else {
        FIRST_CONTENT_SCRIPT
    };
    lingxia_browser::evaluate_javascript(tab_id, script)
        .await
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

#[cfg(feature = "browser-shell")]
fn browser_page_urls_match(current: &str, target: &str) -> bool {
    if target.starts_with("http://") || target.starts_with("https://") {
        lingxia_shell::normalize_site_url(current) == lingxia_shell::normalize_site_url(target)
    } else {
        current == target
    }
}

/// Presents `url` as a browser page: when a tab already shows it, that tab
/// is activated and presented; otherwise a new tab opens at `url` (same
/// flow as the sidebar "New Tab" row, just with a target URL).
#[cfg(feature = "browser-shell")]
fn open_or_present_browser_page(appid: &str, session_id: u64, url: &str) -> bool {
    let existing = browser_tabs().into_iter().find(|tab| {
        tab.current_url
            .as_deref()
            .is_some_and(|current| browser_page_urls_match(current, url))
    });
    if let Some(existing) = existing {
        handle_browser_tab_click(appid, &existing.tab_id);
        return true;
    }
    match lingxia_browser::open_for_app(appid, session_id, url, None) {
        Ok(tab_id) => {
            present_browser_tab_when_ready(appid, tab_id);
            true
        }
        Err(err) => {
            log::error!(
                "failed to open browser page {} for {appid}: {}",
                lingxia_webview::url_without_address(url),
                err.code()
            );
            false
        }
    }
}

/// Opens a browser system page (`app.lingxia.browser`) as its control surface.
#[cfg(feature = "browser-shell")]
fn open_browser_system_page(page: &str, query: Option<&serde_json::Value>) -> bool {
    let Some(runtime) = HOST_RUNTIME.get() else {
        log::error!("native browser runtime authority is not initialized");
        return false;
    };
    match runtime.open_browser_system_page(page, query) {
        Ok(()) => true,
        Err(err) => {
            log::error!("failed to open browser system page '{page}': {err}");
            false
        }
    }
}

/// Opens the app-menu popup under the top-bar app icon. The product shell adds
/// an About entry (app name + version) above Exit; the dev runner ships the
/// shell chrome without a product identity, so it only offers Exit. Keeping
/// About behind `browser-shell` also keeps `TaskDialogIndirect` (comctl32 v6)
/// out of `browser-runtime`-only hosts, which do not embed that manifest.
#[cfg(feature = "shell-chrome")]
fn show_app_menu(appid: &str, app: &LxApp, screen_x: i32, screen_y: i32) {
    let Some(window) = owner_window_handle(appid) else {
        return;
    };

    let exit = || {
        if let Err(err) = lingxia::app::exit() {
            log::warn!("failed to exit from Windows app menu: {err}");
        }
    };

    #[cfg(feature = "browser-shell")]
    {
        // About shows the *product* (app) identity from the app config -
        // productName / productVersion and the launcher icon - NOT the home
        // lxapp's name/version/icon. Falls back to the lxapp's values only when
        // the app config is unavailable.
        let lxapp_info = app.get_lxapp_info();
        let app_name = non_empty(lingxia_host_config::product_name())
            .or_else(|| lxapp::lxapp_display_name(&app.appid))
            .unwrap_or(lxapp_info.app_name);
        let version =
            non_empty(lingxia_host_config::product_version()).unwrap_or(lxapp_info.version);
        let icon_path = crate::app_icon::current_app_icon_path()
            .map(|path| path.to_string_lossy().into_owned())
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| lxapp_icon_path(&app.appid).unwrap_or_default());
        let about_label = lingxia_logic::i18n::t(lingxia_logic::I18nKey::CommonAbout);
        let exit_label = lingxia_logic::i18n::t(lingxia_logic::I18nKey::CommonExit);
        let version_label = lingxia_logic::i18n::t(lingxia_logic::I18nKey::CommonVersion);
        let about = AboutInfo {
            title: about_label.clone(),
            app_name,
            version_line: format!("{version_label} {version}"),
            icon_path,
        };
        let items = vec![about_label, exit_label];
        super::context_menu::show_context_menu_checked(
            window,
            (screen_x, screen_y),
            items,
            Vec::new(),
            Arc::new(move |index| match index {
                0 => show_about_dialog(window, &about),
                1 => exit(),
                _ => {}
            }),
        );
    }

    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = app;
        let items = vec![lingxia_logic::i18n::t(lingxia_logic::I18nKey::CommonExit)];
        super::context_menu::show_context_menu_checked(
            window,
            (screen_x, screen_y),
            items,
            Vec::new(),
            Arc::new(move |index| {
                if index == 0 {
                    exit();
                }
            }),
        );
    }
}

#[cfg(feature = "browser-shell")]
struct AboutInfo {
    title: String,
    app_name: String,
    version_line: String,
    /// Resolved absolute path to the app's declared icon; empty if none.
    icon_path: String,
}

/// Shows the About dialog owned by the shell window, on the window's UI
/// thread (the popup's selection callback runs there). Uses a task dialog
/// carrying the app's own icon; if the task dialog is unavailable it falls
/// back to a plain message box (with no generic system icon).
#[cfg(feature = "browser-shell")]
fn show_about_dialog(window: isize, about: &AboutInfo) {
    use std::path::Path;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Controls::{
        TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TDCBF_OK_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
        TDF_POSITION_RELATIVE_TO_WINDOW, TDF_USE_HICON_MAIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
    use windows::core::PCWSTR;

    let hwnd = HWND(window as *mut core::ffi::c_void);

    // Prefer the app's declared (clean) icon, loaded fresh; fall back to the
    // shared process icon handle. `owns_icon` tracks which to destroy.
    let from_path = (!about.icon_path.trim().is_empty())
        .then(|| crate::app_icon::create_icon_handle_from_path(Path::new(&about.icon_path), 64))
        .flatten();
    let (icon_handle, owns_icon) = match from_path {
        Some(handle) => (handle, true),
        None => (
            crate::app_icon::current_large_icon_handle().unwrap_or(0),
            false,
        ),
    };

    let title = to_wide(&about.title);
    let instruction = to_wide(&about.app_name);
    let content = to_wide(&about.version_line);

    // TASKDIALOGCONFIG is packed, so the whole struct is built as one literal
    // (mutating a field in place would take an unaligned reference).
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW;
    let main_icon = if icon_handle != 0 {
        flags |= TDF_USE_HICON_MAIN;
        TASKDIALOGCONFIG_0 {
            hMainIcon: HICON(icon_handle as *mut core::ffi::c_void),
        }
    } else {
        TASKDIALOGCONFIG_0::default()
    };
    let config = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: hwnd,
        dwFlags: flags,
        dwCommonButtons: TDCBF_OK_BUTTON,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(instruction.as_ptr()),
        pszContent: PCWSTR(content.as_ptr()),
        Anonymous1: main_icon,
        ..Default::default()
    };

    let shown = crate::window_host::show_task_dialog(&config);

    if owns_icon && icon_handle != 0 {
        unsafe {
            let _ = DestroyIcon(HICON(icon_handle as *mut core::ffi::c_void));
        }
    }

    if !shown {
        show_about_message_box(hwnd, &about.title, &about.app_name, &about.version_line);
    }
}

/// Plain message box fallback. Deliberately uses no `MB_ICON*` flag so it
/// carries no generic system icon.
#[cfg(feature = "browser-shell")]
fn show_about_message_box(
    hwnd: windows::Win32::Foundation::HWND,
    title: &str,
    app_name: &str,
    version_line: &str,
) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_OK, MessageBoxW};
    use windows::core::PCWSTR;

    let body = to_wide(&format!("{app_name}\n{version_line}"));
    let title = to_wide(title);
    unsafe {
        let _ = MessageBoxW(
            Some(hwnd),
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK,
        );
    }
}

#[cfg(feature = "browser-shell")]
fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Trims `value` and returns it owned only when non-empty.
#[cfg(feature = "browser-shell")]
fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[cfg(feature = "shell-chrome")]
pub(super) fn owner_window_handle(appid: &str) -> Option<isize> {
    let app = lxapp::try_get(appid)?;
    // Page webtags are per-instance; resolve the live instance instead of
    // reconstructing a tag from the route.
    let webtag = app
        .current_page()
        .ok()
        .map(|page| page.webtag())
        .or_else(|| app.get_page(&app.initial_route()).map(|page| page.webtag()))?;
    match lingxia_windows_contract::webview_window_snapshot(&webtag) {
        Ok(snapshot) => Some(snapshot.window_id as isize),
        Err(err) => {
            let fallback = crate::window_host::primary_host_window_handle();
            if fallback.is_none() {
                if appid == lxapp::HOST_SURFACE_OWNER_APP_ID {
                    log::debug!("native host shell window is not ready: {err}");
                } else {
                    log::warn!("no shell window handle for {appid}: {err}");
                }
            }
            fallback
        }
    }
}

/// Converts a screen point to `appid`'s shell-window client coordinates,
/// matching the coordinate space the chrome paints panels in (used to
/// focus the terminal pane under the cursor on right-click). `None` when
/// the window handle is unavailable or the point is off-window.
#[cfg(feature = "shell-chrome")]
pub(super) fn screen_to_panel_client(
    appid: &str,
    screen_x: i32,
    screen_y: i32,
) -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    let hwnd = owner_window_handle(appid)?;
    let mut point = POINT {
        x: screen_x,
        y: screen_y,
    };
    let ok = unsafe {
        ScreenToClient(
            windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void),
            &mut point,
        )
    };
    ok.as_bool().then_some((point.x, point.y))
}

#[cfg(feature = "browser-runtime")]
fn begin_presented_tab_address_edit(app: &LxApp) {
    let Some(tab_id) = presented_browser_tab() else {
        return;
    };
    if lingxia_browser::tab_is_aside(&tab_id) {
        return;
    }
    let Some(tab) = browser_tab_summary(&tab_id) else {
        return;
    };
    // The capsule was painted by the shell-owner window's chrome; its host
    // window handle comes from the owner webtag's window snapshot.
    let Some(window) = owner_window_handle(&app.appid) else {
        return;
    };

    // A start page that has not claimed the focus yet leaves it here.
    lingxia::windows::browser_address_bar_focused();
    let owner_appid = app.appid.clone();
    // Keep internal blank-page URLs out of the native edit control too. The
    // painted capsule already presents them as an empty, fresh address field.
    let initial = tab
        .current_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !browser_url_is_hidden(url))
        .unwrap_or_default();
    super::begin_address_edit(
        window,
        initial,
        Arc::new(move |text: String| {
            commit_address_input(&owner_appid, &tab_id, &text);
        }),
    );
}

/// Reports a press of the presented tab's action `id`; the web UI answers by sending the
/// actions again.
#[cfg(feature = "browser-shell")]
fn press_presented_address_action(id: &str) -> bool {
    let Some(tab_id) = presented_browser_tab() else {
        return false;
    };
    let Some(url) = browser_tab_summary(&tab_id).and_then(|tab| tab.current_url) else {
        return false;
    };
    lingxia_browser_shell::press_address_bar_action(&tab_id, id, &url)
}

/// Ctrl plus an address-bar action's key presses it on the presented main tab.
#[cfg(feature = "browser-shell")]
pub(crate) fn press_presented_address_action_key(key: char) -> bool {
    let Some(tab_id) = presented_browser_tab() else {
        return false;
    };
    let Some(url) = browser_tab_summary(&tab_id).and_then(|tab| tab.current_url) else {
        return false;
    };
    lingxia_browser_shell::address_bar_actions(&tab_id, &url)
        .into_iter()
        .find(|action| action.key == Some(key))
        .is_some_and(|action| {
            lingxia_browser_shell::press_address_bar_action(&tab_id, &action.id, &url)
        })
}

#[cfg(feature = "browser-shell")]
fn toggle_presented_tab_pin(appid: &str) {
    let Some(tab_id) = presented_browser_tab() else {
        return;
    };
    let Some(tab) = browser_tab_summary(&tab_id) else {
        return;
    };
    toggle_browser_tab_pin(appid, &tab);
}

#[cfg(feature = "browser-shell")]
fn toggle_browser_tab_pin(appid: &str, tab: &BrowserTabSummary) {
    let Some(url) = tab
        .current_url
        .as_deref()
        .map(str::trim)
        .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
    else {
        return;
    };
    if lingxia_shell::is_site_url_pinned(url).unwrap_or(false) {
        let _ = lingxia_shell::unpin_site_url(url);
    } else {
        let title = browser_tab_display_title(tab);
        if let Some(bytes) = tab.favicon_png.as_deref() {
            let _ = lingxia_browser_shell::store_site_favicon(url, bytes);
        }
        if matches!(
            lingxia_shell::pin_site(url, Some(&title)),
            Err(lingxia_shell::ShellError::LimitReached { .. })
        ) {
            show_pin_limit_message(appid);
        }
    }
    sync_shell_layout(appid);
}

#[cfg(not(feature = "browser-shell"))]
fn toggle_presented_tab_pin(_appid: &str) {}

#[cfg(not(feature = "browser-shell"))]
fn press_presented_address_action(_id: &str) -> bool {
    false
}

#[cfg(feature = "browser-shell")]
#[derive(Clone, Debug, PartialEq, Eq)]
enum BrowserPageMenuAction {
    /// The browser web UI's address-bar action of this id.
    AddressAction(String),
    TogglePin,
    CopyLink,
    OpenExternal,
    Separator,
    Bookmarks,
    History,
    Settings,
    ClearSiteData,
}

#[cfg(feature = "browser-shell")]
impl BrowserPageMenuAction {
    /// Bookmarks, History, Settings and site data open the browser's system pages, which only a
    /// host with `browser.webui` has; their separators go with them.
    fn is_visible(&self, system_pages: bool) -> bool {
        system_pages
            || !matches!(
                self,
                Self::Separator
                    | Self::Bookmarks
                    | Self::History
                    | Self::Settings
                    | Self::ClearSiteData
            )
    }
}

#[cfg(feature = "browser-shell")]
fn show_browser_page_menu(appid: &str, screen_x: i32, screen_y: i32) {
    let Some(tab_id) = presented_browser_tab() else {
        return;
    };
    let Some(tab) = browser_tab_summary(&tab_id) else {
        return;
    };
    let Some(window) = owner_window_handle(appid) else {
        return;
    };
    let url = tab.current_url.clone().unwrap_or_default();
    let is_web_url = url.starts_with("http://") || url.starts_with("https://");
    let pinned = is_web_url && lingxia_shell::is_site_url_pinned(&url).unwrap_or(false);
    use super::context_menu::ContextMenuEntry;
    use crate::WindowsDesignIcon;
    let page_actionable = !url.trim().is_empty() && !lingxia_browser_shell::should_hide_url(&url);
    let address_actions = if is_web_url && !lingxia_browser::tab_is_aside(&tab_id) {
        lingxia_browser_shell::address_bar_actions(&tab_id, &url)
    } else {
        Vec::new()
    };
    let mut items: Vec<_> = address_actions
        .into_iter()
        .map(|action| {
            let label = match action.key {
                Some(key) => format!("{}\tCtrl+{}", action.label, key.to_ascii_uppercase()),
                None => action.label,
            };
            (
                BrowserPageMenuAction::AddressAction(action.id),
                ContextMenuEntry::svg_item(label, true, action.icon),
            )
        })
        .collect();
    items.extend([
        (
            BrowserPageMenuAction::TogglePin,
            ContextMenuEntry::item(
                lingxia_logic::i18n::t(if pinned {
                    lingxia_logic::I18nKey::BrowserUnpin
                } else {
                    lingxia_logic::I18nKey::BrowserPinToSidebar
                }),
                is_web_url,
                if pinned {
                    WindowsDesignIcon::Unpin
                } else {
                    WindowsDesignIcon::Pin
                },
            ),
        ),
        (
            BrowserPageMenuAction::CopyLink,
            ContextMenuEntry::item(
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserCopyLink),
                page_actionable,
                WindowsDesignIcon::Link,
            ),
        ),
        (
            BrowserPageMenuAction::OpenExternal,
            ContextMenuEntry::item(
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserOpenInSystemBrowser),
                is_web_url,
                WindowsDesignIcon::External,
            ),
        ),
        (
            BrowserPageMenuAction::Separator,
            ContextMenuEntry::separator(),
        ),
        (
            BrowserPageMenuAction::Bookmarks,
            ContextMenuEntry::item(
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserBookmarks),
                true,
                WindowsDesignIcon::Bookmarks,
            ),
        ),
        (
            BrowserPageMenuAction::History,
            ContextMenuEntry::item(
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserHistory),
                true,
                WindowsDesignIcon::History,
            ),
        ),
        (
            BrowserPageMenuAction::Settings,
            ContextMenuEntry::item(
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserSettings),
                true,
                WindowsDesignIcon::BrowserSettings,
            ),
        ),
        (
            BrowserPageMenuAction::Separator,
            ContextMenuEntry::separator(),
        ),
        (
            BrowserPageMenuAction::ClearSiteData,
            ContextMenuEntry::item(
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::BrowserClearSiteData),
                is_web_url,
                WindowsDesignIcon::ClearData,
            ),
        ),
    ]);
    let system_pages = lingxia_host_config::browser_system_pages_enabled();
    let (actions, items): (Vec<_>, Vec<_>) = items
        .into_iter()
        .filter(|(action, _)| action.is_visible(system_pages))
        .unzip();
    let appid = appid.to_string();
    super::context_menu::show_context_menu_entries(
        window,
        (screen_x, screen_y),
        items,
        Arc::new(move |index| match &actions[index] {
            BrowserPageMenuAction::AddressAction(id) => {
                lingxia_browser_shell::press_address_bar_action(&tab_id, id, &url);
            }
            BrowserPageMenuAction::TogglePin if is_web_url => {
                toggle_browser_tab_pin(&appid, &tab);
            }
            BrowserPageMenuAction::CopyLink if page_actionable => {
                let _ = super::clipboard::set_clipboard_text(&url);
            }
            BrowserPageMenuAction::OpenExternal if is_web_url => {
                if let Some(app) = lxapp::try_get(&appid) {
                    lingxia_platform::traits::links::open_url_detached(
                        app.platform.clone(),
                        OpenUrlRequest {
                            owner_appid: appid.clone(),
                            owner_session_id: app.session_id(),
                            url: url.clone(),
                            target: OpenUrlTarget::External,
                        },
                    );
                }
            }
            BrowserPageMenuAction::Bookmarks => {
                open_browser_system_page("bookmarks", None);
            }
            BrowserPageMenuAction::History => {
                open_browser_system_page("history", None);
            }
            BrowserPageMenuAction::Settings => {
                let navigation = crate::browser_local_navigation::BrowserLocalNavigation::Settings;
                open_browser_system_page(navigation.page(), navigation.query().as_ref());
            }
            BrowserPageMenuAction::ClearSiteData if is_web_url => {
                let navigation =
                    crate::browser_local_navigation::BrowserLocalNavigation::ClearSiteData {
                        tab_id: &tab_id,
                    };
                open_browser_system_page(navigation.page(), navigation.query().as_ref());
            }
            BrowserPageMenuAction::TogglePin
            | BrowserPageMenuAction::CopyLink
            | BrowserPageMenuAction::OpenExternal
            | BrowserPageMenuAction::ClearSiteData
            | BrowserPageMenuAction::Separator => {}
        }),
    );
}

#[cfg(not(feature = "browser-shell"))]
fn show_browser_page_menu(_appid: &str, _screen_x: i32, _screen_y: i32) {}

#[cfg(not(feature = "browser-runtime"))]
fn begin_presented_tab_address_edit(_app: &LxApp) {
    // Without the shell chrome no address bar is drawn (plain OS frame),
    // so there is nothing to edit.
}

/// Resolves a committed address input and navigates the presented tab.
/// Runs on the host window's UI thread (inline-edit commit); the actual
/// navigation hops onto the executor so webview work never blocks that
/// thread.
#[cfg(feature = "browser-runtime")]
fn commit_address_input(appid: &str, tab_id: &str, raw_input: &str) {
    if raw_input.trim().is_empty() {
        return;
    }
    let response = resolve_input(BrowserAddressInputRequest {
        raw_input: raw_input.to_string(),
        trigger: BrowserAddressInputTrigger::Submit,
        context: BrowserAddressInputContext {
            tab_id: Some(tab_id.to_string()),
            ..Default::default()
        },
    });
    // The web UI took the words and loads their results in the tab.
    if response.action == BrowserAddressAction::Search {
        return;
    }
    let Some(navigation) = response.navigation else {
        log::info!(
            "address input did not resolve to a navigation: {}",
            response
                .error
                .map(|error| error.code)
                .unwrap_or_else(|| "no navigation".to_string())
        );
        return;
    };

    let appid = appid.to_string();
    let tab_id = tab_id.to_string();
    std::mem::drop(lingxia::task::spawn(async move {
        if let Err(err) = navigate_browser_tab(&tab_id, &navigation.url) {
            log::error!("failed to navigate browser tab {tab_id}: {}", err.code());
        }
        // The tabs-changed observer re-syncs as well; sync directly so the
        // capsule reflects the committed URL even without an observer.
        sync_shell_layout(&appid);
    }));
}

pub(crate) fn set_managed_surface_visible_for_api(
    panel_id: &str,
    visible: bool,
    role: &str,
    edge: &str,
    completion: ManagedSurfaceCompletion,
) -> bool {
    accept_managed_request(
        completion,
        |completion| {
            set_managed_surface_visible_inner(panel_id, visible, role, edge, Some(completion))
        },
        Error::not_found(format!("managed surface request rejected: {panel_id}")),
    )
}

#[cfg(feature = "browser-shell")]
fn set_managed_surface_visible(panel_id: &str, visible: bool, role: &str, edge: &str) -> bool {
    set_managed_surface_visible_inner(panel_id, visible, role, edge, None)
}

pub(crate) fn close_managed_surface_for_api(panel_id: &str, capability: &str, role: &str) -> bool {
    if !role.is_empty() && !matches!(role, "main" | "aside" | "float") {
        return false;
    }
    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    let target = if capability == "terminal" {
        PanelTarget::Terminal(TerminalPanelRequest {
            panel_id: panel_id.to_string(),
            label: String::new(),
            position: lingxia_host_config::PanelPosition::Bottom,
        })
    } else if capability.is_empty() {
        let Some(target) = panel_target_for_id(panel_id) else {
            return false;
        };
        target
    } else {
        return false;
    };
    let target_was_lxapp_main = matches!(
        &target,
        PanelTarget::LxApp { appid, .. }
            if lxapp::open_region(appid) == Some(lxapp::LxAppOpenRegion::Main)
    );
    let closing_main = role == "main" || (role.is_empty() && target_was_lxapp_main);
    let result = match target {
        PanelTarget::LxApp { appid, .. } => {
            lxapp::close_lxapp(&appid).map_err(|error| error.to_string())
        }
        PanelTarget::Terminal(_) => {
            #[cfg(feature = "terminal-runtime")]
            {
                super::terminal_panel::destroy_windows_terminal_panel(panel_id);
                Ok(())
            }
            #[cfg(not(feature = "terminal-runtime"))]
            {
                hide_host_panel(panel_id).map_err(|error| error.to_string())
            }
        }
    };
    if let Err(error) = &result {
        log::warn!("failed to destroy Windows managed surface {panel_id}: {error}");
    }
    crate::window_host::set_panel_position_override(panel_id, None);
    if result.is_ok()
        && closing_main
        && let Some(owner) = lxapp::try_get(&owner_appid)
        && let Some(active) = owner.surface_switcher_snapshot().active_surface_id
        && let Err(error) = present_successor_main(&owner, &active)
    {
        log::warn!("failed to present successor after managed main close {active}: {error}");
    }
    sync_shell_layout(&owner_appid);
    result.is_ok()
}

/// `open` puts the declared `surface_id` into the main area. The window comes in front unless it
/// showed that before.
fn open_in_main_area(owner: &LxApp, surface_id: &str, open: impl FnOnce() -> bool) -> bool {
    let shown = main_area_shows(owner, surface_id);
    let opened = open();
    if opened {
        crate::window_host::come_forward_for_shown(!shown);
    }
    opened
}

fn main_area_shows(owner: &LxApp, surface_id: &str) -> bool {
    if owner
        .surface_switcher_snapshot()
        .active_surface_id
        .as_deref()
        != Some(surface_id)
    {
        return false;
    }
    let on_screen = |content: &lingxia_surface::SurfaceContent| match content {
        lingxia_surface::SurfaceContent::Lxapp { app_id, .. } => {
            crate::window_host::has_main_on_screen(app_id)
        }
        _ => true,
    };
    // The graph does not know of a tab the browser shows over another main.
    #[cfg(feature = "browser-runtime")]
    let covered = presented_browser_tab().is_some_and(|tab| {
        lxapp::browser_main_tab_id(surface_id) != Some(tab.as_str())
            && declared_browser_tab(surface_id).as_deref() != Some(tab.as_str())
    });
    #[cfg(not(feature = "browser-runtime"))]
    let covered = false;
    !covered
        && owner
            .main_surface_content(surface_id)
            .as_ref()
            .is_none_or(on_screen)
}

fn set_managed_surface_visible_inner(
    panel_id: &str,
    visible: bool,
    role: &str,
    edge: &str,
    completion: Option<ManagedSurfaceCompletion>,
) -> bool {
    if role == "main" {
        let Some(owner_appid) = shell_owner_appid() else {
            return false;
        };
        let Some(owner) = lxapp::try_get(&owner_appid) else {
            return false;
        };
        return if visible {
            open_in_main_area(&owner, panel_id, || {
                present_main_surface_inner(&owner, panel_id, completion).is_ok()
            })
        } else {
            let closed = close_main_surface_and_present(&owner, panel_id, "programmatic");
            let mut completion = PresentationCompletion(completion);
            completion.finish(if closed {
                Ok(())
            } else {
                Err(Error::internal(format!(
                    "failed to close managed main surface '{panel_id}'"
                )))
            });
            closed
        };
    }
    if !role.is_empty() && role != "aside" {
        log::warn!("Windows managed surfaces do not support role override: {role}");
        return false;
    }
    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    let position_override = match parse_panel_position_override(edge) {
        Ok(position) => position,
        Err(()) => {
            log::warn!("invalid Windows managed surface edge override: {edge}");
            return false;
        }
    };
    let Some(target) = panel_target_for_id(panel_id) else {
        return false;
    };
    if !visible {
        let result = if shell_surface_in_graph(panel_id) {
            hide_panel_target(&owner_appid, panel_id, target)
        } else {
            sync_shell_layout(&owner_appid);
            Ok(())
        };
        let mut completion = PresentationCompletion(completion);
        completion.finish(
            result
                .as_ref()
                .map(|_| ())
                .map_err(|error| Error::internal(error.clone())),
        );
        return result.is_ok();
    }
    if shell_surface_is_active(panel_id) && position_override.is_none() {
        sync_shell_layout(&owner_appid);
        crate::window_host::come_forward_for_shown(false);
        let mut completion = PresentationCompletion(completion);
        completion.finish(Ok(()));
        return true;
    }
    if shell_surface_in_graph(panel_id) && position_override.is_none() {
        if let Some(owner) = lxapp::try_get(&owner_appid) {
            owner.focus_shell_surface(panel_id);
        }
        sync_shell_layout(&owner_appid);
        crate::window_host::come_forward_for_shown(true);
        let mut completion = PresentationCompletion(completion);
        completion.finish(Ok(()));
        return true;
    }
    show_panel_target_inner(
        &owner_appid,
        panel_id,
        target,
        position_override,
        completion,
    )
}

pub(crate) fn open_managed_native_surface_for_api(
    surface_id: &str,
    capability: &str,
    instance_key: Option<&str>,
    role: &str,
    edge: &str,
    completion: ManagedSurfaceCompletion,
) -> bool {
    accept_managed_request(
        completion,
        |completion| {
            let open =
                || open_managed_native_surface(surface_id, capability, instance_key, role, edge);
            let owner = (role == "main")
                .then(shell_owner_appid)
                .flatten()
                .and_then(|appid| lxapp::try_get(&appid));
            let opened = match owner {
                Some(owner) => open_in_main_area(&owner, surface_id, open),
                None => open(),
            };
            if opened {
                completion(Ok(()));
            }
            opened
        },
        Error::not_found(format!("unsupported managed native surface: {capability}")),
    )
}

#[cfg(feature = "terminal-runtime")]
fn open_managed_native_surface(
    surface_id: &str,
    capability: &str,
    _instance_key: Option<&str>,
    role: &str,
    edge: &str,
) -> bool {
    if capability != "terminal" || !matches!(role, "main" | "aside") {
        return false;
    }
    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    let position = match parse_panel_position_override(edge) {
        Ok(position) => position.unwrap_or(lingxia_host_config::PanelPosition::Bottom),
        Err(()) => return false,
    };
    if role == "main" && crate::window_host::primary_host_window_handle().is_none() {
        return open_declared_terminal(&owner_appid, surface_id).is_ok();
    }
    let title = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalTitle);
    let position = panel_position(position);
    let Some(host_window) = crate::window_host::primary_host_window_handle() else {
        return false;
    };
    let surface_id = surface_id.to_string();
    let role = role.to_string();
    match crate::window_host::run_on_window_thread_sync(host_window, move || {
        commit_terminal_surface_handoff(&owner_appid, &surface_id, &title, position, &role)
    }) {
        Ok(opened) => opened,
        Err(error) => {
            log::warn!("failed to commit Windows terminal surface handoff: {error}");
            false
        }
    }
}

#[cfg(feature = "terminal-runtime")]
fn commit_terminal_surface_handoff(
    owner_appid: &str,
    surface_id: &str,
    title: &str,
    position: WindowsPanelPosition,
    role: &str,
) -> bool {
    crate::window_host::with_host_layout_batch(|| {
        if role == "main" {
            cancel_pending_browser_presentation();
        }
        let opened = match super::terminal_panel::show_existing_windows_terminal_panel(
            surface_id, title, position,
        ) {
            Ok(true) => {
                crate::window_host::give_keyboard_to_host_panel(surface_id);
                true
            }
            Ok(false) => {
                super::terminal_panel::open_windows_terminal_panel(surface_id, title, position)
                    .is_ok()
            }
            Err(error) => {
                log::warn!("failed to restore Windows terminal surface {surface_id}: {error}");
                false
            }
        };
        if opened {
            if role == "main" {
                clear_browser_presentation();
            }
            crate::window_host::set_host_panel_zoom_control_visible(surface_id, role != "main");
            super::terminal_panel::set_terminal_panel_presentation(surface_id, role == "main");
            super::terminal_panel::set_terminal_panel_maximized(surface_id, role == "main");
            if role == "main"
                && let Some(owner) = lxapp::try_get(owner_appid)
            {
                hide_inactive_native_main_panels(&owner, surface_id);
            }
        }
        opened
    })
}

#[cfg(not(feature = "terminal-runtime"))]
fn open_managed_native_surface(
    _surface_id: &str,
    _capability: &str,
    _instance_key: Option<&str>,
    _role: &str,
    _edge: &str,
) -> bool {
    false
}

#[cfg(feature = "browser-shell")]
fn toggle_managed_surface(panel_id: &str) -> bool {
    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    if panel_target_for_id(panel_id).is_none() {
        return false;
    }
    handle_footer_action(&owner_appid, panel_id.to_string());
    true
}

#[cfg(feature = "browser-shell")]
pub(crate) fn handle_menu_bar_surface_action(
    surface_id: &str,
    action_kind: &str,
    page: Option<&str>,
    query: Option<&serde_json::Value>,
) -> bool {
    if panel_target_for_id(surface_id).is_some() {
        return match action_kind {
            "openSurface" | "focusSurface" => set_managed_surface_visible(surface_id, true, "", ""),
            "closeSurface" => set_managed_surface_visible(surface_id, false, "", ""),
            _ => toggle_managed_surface(surface_id),
        };
    }

    let Some(owner_appid) = shell_owner_appid() else {
        return false;
    };
    if surface_id != owner_appid {
        return false;
    }

    if action_kind == "closeSurface" {
        if let Some(window) = owner_window_handle(&owner_appid) {
            return crate::window_host::hide_host_window(window);
        }
        return false;
    }
    if action_kind == "focusSurface" {
        return crate::window_host::primary_host_window_handle()
            .or_else(|| owner_window_handle(&owner_appid))
            .is_some_and(crate::window_host::restore_and_focus_host_window);
    }
    if action_kind == "toggleSurface"
        && let Some(window) = owner_window_handle(&owner_appid)
        && crate::window_host::host_window_is_visible(window)
    {
        return crate::window_host::hide_host_window(window);
    }

    if let Some(window) = crate::window_host::primary_host_window_handle()
        && crate::window_host::restore_and_focus_host_window(window)
    {
        return true;
    }
    let opened = open_home_app_with_target(&owner_appid, page, query).is_ok();
    if let Some(window) = crate::window_host::primary_host_window_handle()
        .or_else(|| owner_window_handle(&owner_appid))
    {
        return crate::window_host::restore_and_focus_host_window(window) || opened;
    }
    opened
}

#[cfg(feature = "browser-shell")]
fn handle_footer_action(appid: &str, panel_id: String) {
    let Some(target) = panel_target_for_id(&panel_id) else {
        log::error!("Windows sidebar footer action was not found: {panel_id}");
        return;
    };

    if shell_surface_is_active(&panel_id) {
        if hide_panel_target(appid, &panel_id, target).is_ok()
            && let Some(owner) = lxapp::try_get(appid)
        {
            owner.mark_shell_surface_hidden(&panel_id);
        }
        return;
    }
    if shell_surface_in_graph(&panel_id) {
        if let Some(owner) = lxapp::try_get(appid) {
            owner.focus_shell_surface(&panel_id);
        }
        sync_shell_layout(appid);
        return;
    }

    show_panel_target(appid, &panel_id, target, None);
}

#[cfg(feature = "browser-shell")]
fn show_panel_target(
    appid: &str,
    panel_id: &str,
    target: PanelTarget,
    position_override: Option<lingxia_host_config::PanelPosition>,
) {
    let _ = show_panel_target_inner(appid, panel_id, target, position_override, None);
}

fn show_panel_target_inner(
    appid: &str,
    panel_id: &str,
    target: PanelTarget,
    position_override: Option<lingxia_host_config::PanelPosition>,
    completion: Option<ManagedSurfaceCompletion>,
) -> bool {
    match target {
        PanelTarget::LxApp {
            appid: panel_appid,
            path,
            page,
            query,
            position,
        } => show_lxapp_panel(
            appid,
            panel_id,
            &panel_appid,
            &path,
            page.as_deref(),
            query.as_ref(),
            position_override.unwrap_or(position),
            position_override.is_some(),
            completion,
        ),
        PanelTarget::Terminal(mut request) => {
            if let Some(position) = position_override {
                request.position = position;
            }
            let result = show_terminal_panel(appid, request);
            if let Some(completion) = completion {
                completion(
                    result
                        .as_ref()
                        .map(|_| ())
                        .map_err(|error| Error::internal(error.clone())),
                );
            }
            result.is_ok()
        }
    }
}

fn hide_panel_target(appid: &str, panel_id: &str, target: PanelTarget) -> Result<(), String> {
    let restore_lxapp_active = matches!(&target, PanelTarget::LxApp { .. });
    let mut failure = None;
    match target {
        PanelTarget::LxApp {
            appid: panel_appid, ..
        } => {
            if let Some(panel) = lxapp::try_get(&panel_appid)
                && let Err(err) = panel
                    .platform
                    .hide_lxapp(panel_appid.clone(), panel.session_id())
            {
                log::error!("failed to close Windows panel lxapp {panel_appid}: {err}");
                failure = Some(err.to_string());
            }
        }
        PanelTarget::Terminal(_) => {}
    }
    if let Err(err) = hide_host_panel(panel_id) {
        log::warn!("failed to hide Windows panel {panel_id}: {err}");
        if failure.is_none() {
            failure = Some(err.to_string());
        }
    }
    crate::window_host::set_panel_position_override(panel_id, None);
    if restore_lxapp_active {
        lxapp::mark_lxapp_active(appid);
    }
    sync_shell_layout(appid);
    failure.map_or(Ok(()), Err)
}

fn show_lxapp_panel(
    owner_appid: &str,
    panel_id: &str,
    panel_appid: &str,
    path: &str,
    page: Option<&str>,
    query: Option<&serde_json::Value>,
    position: lingxia_host_config::PanelPosition,
    has_position_override: bool,
    completion: Option<ManagedSurfaceCompletion>,
) -> bool {
    crate::window_host::set_panel_position_override(
        panel_id,
        has_position_override.then_some(panel_position(position)),
    );
    register_managed_aside(owner_appid, panel_id, position);

    if is_panel_visible(panel_id) {
        sync_shell_layout(owner_appid);
        sync_shell_layout(panel_appid);
        if let Some(completion) = completion {
            completion(Ok(()));
        }
        return true;
    }

    let panel_id = panel_id.to_string();
    let panel_appid = panel_appid.to_string();
    let path = path.to_string();
    let page = page.map(str::to_string);
    let query = query.cloned();
    if !pending_panel_opens().insert(panel_id.clone()) {
        if let Some(completion) = completion
            && let Ok(mut pending) = PENDING_PANEL_COMPLETIONS
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
        {
            pending.entry(panel_id).or_default().push(completion);
        }
        return true;
    }

    if let Some(completion) = completion
        && let Ok(mut pending) = PENDING_PANEL_COMPLETIONS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
    {
        pending
            .entry(panel_id.clone())
            .or_default()
            .push(completion);
    }

    let owner_appid = owner_appid.to_string();
    std::mem::drop(lingxia::task::spawn(async move {
        let result = open_panel_lxapp(
            &panel_id,
            &panel_appid,
            &path,
            page.as_deref(),
            query.as_ref(),
        )
        .await;
        pending_panel_opens().remove(&panel_id);
        let completions = PENDING_PANEL_COMPLETIONS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .ok()
            .and_then(|mut pending| pending.remove(&panel_id))
            .unwrap_or_default();
        for completion in completions {
            completion(
                result
                    .as_ref()
                    .map(|_| ())
                    .map_err(|error| Error::internal(error.to_string())),
            );
        }
        if let Err(err) = result {
            lxapp::notify_lxapp_open_blocked(&err);
            crate::window_host::set_panel_position_override(&panel_id, None);
            unregister_managed_aside(&owner_appid, &panel_id);
            return;
        }
        sync_shell_layout(&owner_appid);
    }));
    true
}

fn panel_target_for_id(panel_id: &str) -> Option<PanelTarget> {
    let configured = lingxia_host_config::app_config()
        .and_then(|config| config.panels.as_ref().cloned())
        .and_then(|panels| panels.items.into_iter().find(|item| item.id == panel_id));

    if let Some(item) = configured {
        let position = item.edge.position(lxapp::display_right_to_left());
        return if item.content.kind.is_lxapp() {
            Some(PanelTarget::LxApp {
                appid: item.content.app_id,
                path: item.content.path.unwrap_or_default(),
                page: item.content.page,
                query: item.content.query,
                position,
            })
        } else {
            Some(PanelTarget::Terminal(TerminalPanelRequest {
                panel_id: item.id,
                label: item.label,
                position,
            }))
        };
    }

    lxapp::list_lxapps().into_iter().find_map(|info| {
        let app = lxapp::try_get(&info.appid)?;
        (lxapp::open_region(&app.appid) == Some(lxapp::LxAppOpenRegion::Aside)
            && app.open_panel_id().as_deref().unwrap_or(app.appid.as_str()) == panel_id)
            .then(|| PanelTarget::LxApp {
                appid: app.appid.clone(),
                path: String::new(),
                page: None,
                query: None,
                position: lingxia_host_config::PanelEdge::End
                    .position(lxapp::display_right_to_left()),
            })
    })
}

fn panel_item_for_lxapp(
    appid: &str,
) -> Option<(String, String, lingxia_host_config::PanelPosition)> {
    lingxia_host_config::app_config()
        .and_then(|config| config.panels.as_ref().cloned())
        .and_then(|panels| {
            panels.items.into_iter().find_map(|item| {
                (item.content.kind.is_lxapp() && item.content.app_id == appid).then_some((
                    item.id,
                    item.content.path.unwrap_or_default(),
                    item.edge.position(lxapp::display_right_to_left()),
                ))
            })
        })
}

fn show_terminal_panel(appid: &str, request: TerminalPanelRequest) -> Result<(), String> {
    let shown = shell_surface_is_active(&request.panel_id);
    let position = panel_position(request.position);
    let word = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalTitle);
    let title = Some(request.label.trim())
        .filter(|label| !label.is_empty())
        .unwrap_or(&word);
    if let Ok(true) = super::terminal_panel::show_existing_windows_terminal_panel(
        &request.panel_id,
        title,
        position,
    ) {
        crate::window_host::give_keyboard_to_host_panel(&request.panel_id);
        register_managed_native_aside(appid, &request.panel_id, request.position);
        sync_shell_layout(appid);
        sync_shell_owner_host_layout(appid, !shown);
        return Ok(());
    }
    if let Err(err) =
        super::terminal_panel::open_windows_terminal_panel(&request.panel_id, title, position)
    {
        log::warn!(
            "failed to show Windows terminal panel {}: {}",
            request.panel_id,
            err
        );
        return Err(err);
    }
    register_managed_native_aside(appid, &request.panel_id, request.position);
    sync_shell_layout(appid);
    sync_shell_owner_host_layout(appid, !shown);
    Ok(())
}

fn sync_shell_owner_host_layout(appid: &str, newly_shown: bool) {
    let Some(window) = owner_window_handle(appid) else {
        return;
    };
    // A recently hidden aside can remain the process-wide active webtag while
    // its standalone HWND is hidden. Native panels belong to the shell owner,
    // so explicitly refresh that HWND instead of relying on global focus.
    crate::window_host::request_host_window_layout(WindowsHostWindow { window });
    crate::window_host::come_forward_for_shown(newly_shown);
}

fn register_managed_aside(
    appid: &str,
    panel_id: &str,
    position: lingxia_host_config::PanelPosition,
) {
    if let Some(app) = lxapp::try_get(appid) {
        app.register_host_aside(panel_id, panel_edge(position));
    }
}

fn register_managed_native_aside(
    appid: &str,
    panel_id: &str,
    position: lingxia_host_config::PanelPosition,
) {
    if let Some(app) = lxapp::try_get(appid) {
        app.register_host_aside_content(panel_id, "terminal", panel_edge(position));
    }
}

fn unregister_managed_aside(appid: &str, panel_id: &str) {
    if let Some(app) = lxapp::try_get(appid) {
        app.unregister_host_aside(panel_id);
    }
}

fn parse_panel_position_override(
    edge: &str,
) -> Result<Option<lingxia_host_config::PanelPosition>, ()> {
    let edge = edge.trim();
    if edge.is_empty() {
        return Ok(None);
    }
    match edge {
        "left" => Ok(Some(lingxia_host_config::PanelPosition::Left)),
        "right" => Ok(Some(lingxia_host_config::PanelPosition::Right)),
        "top" => Ok(Some(lingxia_host_config::PanelPosition::Top)),
        "bottom" => Ok(Some(lingxia_host_config::PanelPosition::Bottom)),
        _ => Err(()),
    }
}

fn panel_edge(position: lingxia_host_config::PanelPosition) -> &'static str {
    match position {
        lingxia_host_config::PanelPosition::Left => "left",
        lingxia_host_config::PanelPosition::Right => "right",
        lingxia_host_config::PanelPosition::Top => "top",
        lingxia_host_config::PanelPosition::Bottom => "bottom",
    }
}

async fn open_panel_lxapp(
    panel_id: &str,
    appid: &str,
    path: &str,
    page: Option<&str>,
    query: Option<&serde_json::Value>,
) -> lingxia::Result<()> {
    let channel = lxapp::resolve_open_channel(appid, None);
    lxapp::prepare_lxapp_open(appid, channel).await?;
    let options = panel_startup_options(path, page, query)?.start_only();
    let _ = lxapp::open_lxapp(
        appid,
        options
            .set_release_type(channel)
            .set_open_mode(LxAppOpenMode::Panel)
            .set_panel_id(panel_id.to_string()),
    )?;
    lxapp::schedule_lxapp_update_check(appid, channel);
    Ok(())
}

fn panel_position(position: lingxia_host_config::PanelPosition) -> WindowsPanelPosition {
    match position {
        lingxia_host_config::PanelPosition::Left => WindowsPanelPosition::Left,
        lingxia_host_config::PanelPosition::Right => WindowsPanelPosition::Right,
        lingxia_host_config::PanelPosition::Top => WindowsPanelPosition::Top,
        lingxia_host_config::PanelPosition::Bottom => WindowsPanelPosition::Bottom,
    }
}

fn resolve_asset_path(asset_dir: &Path, raw: &str) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }

    Some(asset_dir.join(path))
}

#[cfg(test)]
mod tests {
    use super::{
        LxappContextMenuAction, LxappMainFocus, LxappShortcutAction, MainWorkspaceAddTarget,
        PresentationCompletion, RequestedMain, SidebarUiState, adaptive_tabbar_projection,
        auxiliary_lxapp_id, browser_url_is_hidden, build_lxapp_context_menu, chrome_command,
        chrome_command_is_page_scoped, lxapp_main_focus_action, lxapp_shortcut_action,
        main_workspace_add_target_for_capabilities, merge_related_shell_appids,
        preferred_sidebar_group_appid, sidebar_content_available, toggle_sidebar_projection,
    };
    #[cfg(feature = "browser-runtime")]
    use super::{
        browser_tab_discard_candidates, is_browser_root_group_entry,
        live_browser_tab_limit_for_memory, touch_browser_tab_recency,
    };
    use crate::shell::WindowsShellTabBarPosition;
    use lingxia_error::Error;
    use lingxia_surface::{Role, SizeClass, Surface, SurfaceManager};
    #[cfg(feature = "browser-runtime")]
    use std::collections::HashSet;

    #[cfg(feature = "browser-runtime")]
    #[test]
    fn an_aside_follows_the_page_title_and_shows_the_host_on_failure() {
        let mut tab = super::BrowserTabInfo {
            tab_id: "side".into(),
            path: String::new(),
            session_id: 1,
            current_url: Some("https://one.example:8443/path".into()),
            title: None,
            can_go_back: false,
            can_go_forward: false,
            at_start: false,
        };
        let label = super::aside_browser_title;
        assert_eq!(label(&tab, None).as_deref(), Some("one.example"));
        tab.title = Some("  Inbox ".into());
        assert_eq!(label(&tab, None).as_deref(), Some("Inbox"));
        tab.title = Some("Inbox (2)".into());
        assert_eq!(label(&tab, None).as_deref(), Some("Inbox (2)"));
        assert_eq!(
            label(&tab, Some("https://two.example/fail")).as_deref(),
            Some("two.example")
        );
    }

    #[test]
    fn presentation_completion_finishes_exactly_once() {
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let calls_for_callback = calls.clone();
        let mut completion = PresentationCompletion(Some(Box::new(move |result| {
            assert!(result.is_ok());
            calls_for_callback.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        })));
        completion.finish(Ok(()));
        completion.finish(Err(Error::internal("platform callback dropped")));
        drop(completion);
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    #[cfg(feature = "browser-runtime")]
    #[test]
    fn a_browser_surface_shown_after_another_main_was_asked_for_does_not_become_active() {
        use std::sync::atomic::Ordering::Relaxed;
        let settled = |epoch| {
            let (tx, rx) = std::sync::mpsc::channel();
            let mut completion = PresentationCompletion(Some(Box::new(move |result| {
                tx.send(result).unwrap();
            })));
            let surface = Some("surface");
            super::settle_browser_presentation(
                "test.unknown-owner",
                surface,
                epoch,
                None,
                None,
                &mut completion,
            );
            rx.try_recv().unwrap().unwrap_err().to_string()
        };
        let epoch = super::BROWSER_PRESENT_EPOCH.load(Relaxed);
        // It gets as far as the activation, which this owner has nothing for.
        assert!(settled(epoch).contains("test.unknown-owner"));
        super::cancel_pending_browser_presentation();
        assert!(settled(epoch).contains("superseded"));
    }

    #[cfg(feature = "browser-shell")]
    #[test]
    fn page_menu_hides_system_pages_a_host_does_not_bundle() {
        use super::BrowserPageMenuAction as Action;
        let visible = |system_pages| {
            [
                Action::AddressAction("bookmark".to_string()),
                Action::TogglePin,
                Action::CopyLink,
                Action::OpenExternal,
                Action::Separator,
                Action::Bookmarks,
                Action::History,
                Action::Settings,
                Action::ClearSiteData,
            ]
            .into_iter()
            .filter(|action| action.is_visible(system_pages))
            .collect::<Vec<_>>()
        };
        assert_eq!(visible(true).len(), 9);
        assert_eq!(
            visible(false),
            [
                Action::AddressAction("bookmark".to_string()),
                Action::TogglePin,
                Action::CopyLink,
                Action::OpenExternal
            ]
        );
    }

    #[test]
    fn dropping_a_pending_presentation_reports_cancellation() {
        let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancelled_for_callback = cancelled.clone();
        drop(PresentationCompletion(Some(Box::new(move |result| {
            cancelled_for_callback.store(
                matches!(&result, Err(error) if error.message() == "platform callback dropped"),
                std::sync::atomic::Ordering::Relaxed,
            );
        }))));
        assert!(cancelled.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn tabbar_clicks_stay_scoped_to_the_visible_lxapp() {
        assert!(chrome_command_is_page_scoped(chrome_command::TAB_BAR_CLICK));
        assert!(chrome_command_is_page_scoped(
            chrome_command::NAVIGATION_BACK
        ));
        assert!(!chrome_command_is_page_scoped(
            chrome_command::BROWSER_TAB_CLICK
        ));
    }

    #[test]
    fn an_open_raises_the_window_once_and_leaves_nothing_for_a_later_layout() {
        let mut requested = RequestedMain(None);
        // Not on screen yet: its page raises the window, a float an hour later does not.
        requested.ask("b", true);
        assert_eq!(requested.take("another"), None);
        assert_eq!(requested.take("b"), Some(true));
        assert_eq!(requested.take("b"), None);
        // Opened again before its page shows: nothing new by then, and the raise still waits.
        requested.ask("b", true);
        requested.ask("b", false);
        assert_eq!(requested.take("b"), Some(true));
        // Another lxapp opened meanwhile does not inherit it.
        requested.ask("b", true);
        requested.ask("c", false);
        assert_eq!(requested.take("c"), Some(false));
        // On screen already: at once, and the next layout only moves the sidebar.
        requested.ask("b", true);
        assert!(requested.take_raise("b"));
        assert_eq!(requested.take("b"), Some(false));
        // Nothing new: no layout raises it either.
        requested.ask("b", false);
        assert!(!requested.take_raise("b"));
        assert_eq!(requested.take("b"), Some(false));
    }

    #[test]
    fn explicit_lxapp_open_focuses_even_when_the_page_is_already_showing() {
        assert_eq!(
            lxapp_main_focus_action(true, false, false),
            LxappMainFocus::Skip
        );
        assert_eq!(
            lxapp_main_focus_action(true, true, false),
            LxappMainFocus::Focus { present: false }
        );
        assert_eq!(
            lxapp_main_focus_action(false, false, false),
            LxappMainFocus::Focus { present: true }
        );
        assert_eq!(
            lxapp_main_focus_action(false, false, true),
            LxappMainFocus::Focus { present: true }
        );
        assert_eq!(
            lxapp_main_focus_action(true, false, true),
            LxappMainFocus::Focus { present: true }
        );
    }

    #[test]
    fn desktop_tabbar_projection_tracks_the_core_size_class() {
        use WindowsShellTabBarPosition::{Bottom, Left, Right};

        assert_eq!(
            adaptive_tabbar_projection(Left, SizeClass::Regular, false, false, false),
            (Left, false, true)
        );
        assert_eq!(
            adaptive_tabbar_projection(Right, SizeClass::Regular, false, true, false),
            (Right, true, true)
        );
        assert_eq!(
            adaptive_tabbar_projection(Left, SizeClass::Regular, false, true, true),
            (Left, false, true)
        );
        assert_eq!(
            adaptive_tabbar_projection(Left, SizeClass::Compact, false, false, false),
            (Left, true, true)
        );
        assert_eq!(
            adaptive_tabbar_projection(Left, SizeClass::Compact, true, false, false),
            (Bottom, false, false)
        );
        assert_eq!(
            adaptive_tabbar_projection(Bottom, SizeClass::Regular, true, true, false),
            (Bottom, false, true)
        );
        assert_eq!(
            adaptive_tabbar_projection(Left, SizeClass::Regular, true, true, false),
            (Left, true, true)
        );

        let mut state = SidebarUiState::default();
        toggle_sidebar_projection(&mut state, SizeClass::Regular, false);
        assert!(state.icon_rail);
        toggle_sidebar_projection(&mut state, SizeClass::Regular, false);
        assert!(!state.icon_rail);

        let mut budgeted = SidebarUiState::default();
        toggle_sidebar_projection(&mut budgeted, SizeClass::Regular, true);
        assert!(budgeted.rail_overridden);
        assert!(!budgeted.icon_rail);
        toggle_sidebar_projection(&mut budgeted, SizeClass::Regular, true);
        assert!(!budgeted.rail_overridden);

        let mut compact = SidebarUiState {
            icon_rail: true,
            seeded: true,
            ..SidebarUiState::default()
        };
        toggle_sidebar_projection(&mut compact, SizeClass::Compact, false);
        assert!(compact.icon_rail);
        assert!(!compact.rail_overridden);
    }

    #[test]
    fn terminal_root_exposes_a_terminal_workspace_add_target() {
        let mut manager = SurfaceManager::new(1024.0);
        manager.open(Surface::native("terminal", Role::Main, "terminal"));
        let snapshot = manager.switcher_snapshot();

        let target = main_workspace_add_target_for_capabilities(&snapshot, false, true);
        assert_eq!(
            target,
            Some(MainWorkspaceAddTarget::Terminal {
                declaration_id: "terminal".to_string()
            })
        );
        assert!(sidebar_content_available(
            false,
            false,
            false,
            false,
            target.is_some()
        ));
        assert!(!sidebar_content_available(
            false, false, false, false, false
        ));
        assert_eq!(
            main_workspace_add_target_for_capabilities(&snapshot, true, true),
            Some(MainWorkspaceAddTarget::Terminal {
                declaration_id: "terminal".to_string()
            })
        );
    }

    #[test]
    fn non_terminal_main_falls_back_to_browser_workspace_add() {
        let mut manager = SurfaceManager::new(1024.0);
        manager.open(Surface::lxapp("home", Role::Main, "home"));
        let snapshot = manager.switcher_snapshot();

        assert_eq!(
            main_workspace_add_target_for_capabilities(&snapshot, true, true),
            Some(MainWorkspaceAddTarget::Browser)
        );
        assert_eq!(
            main_workspace_add_target_for_capabilities(&snapshot, false, true),
            None
        );
    }

    #[cfg(feature = "browser-runtime")]
    #[test]
    fn builtin_browser_group_is_not_treated_as_an_lxapp_switch() {
        assert!(is_browser_root_group_entry("lxapp:app.lingxia.browser"));
        assert!(!is_browser_root_group_entry("lxapp:app.example.notes"));
        assert!(!is_browser_root_group_entry("browser-tab-id"));
    }

    #[test]
    fn blank_new_tab_urls_stay_out_of_the_address_editor() {
        assert!(browser_url_is_hidden("about:blank"));
        assert!(browser_url_is_hidden(" ABOUT:BLANK/ "));
        assert!(!browser_url_is_hidden("https://example.com"));
    }

    #[test]
    fn home_group_remains_the_sidebar_owner_across_main_switches() {
        assert_eq!(
            preferred_sidebar_group_appid(
                Some("home".to_string()),
                Some("browser-owner".to_string()),
                Some("app-b".to_string()),
            )
            .as_deref(),
            Some("home")
        );
        assert_eq!(
            preferred_sidebar_group_appid(
                None,
                Some("browser-owner".to_string()),
                Some("app-b".to_string()),
            )
            .as_deref(),
            Some("browser-owner")
        );
        assert_eq!(
            preferred_sidebar_group_appid(None, None, Some("app-b".to_string())).as_deref(),
            Some("app-b")
        );
    }

    #[test]
    fn related_shell_sync_includes_the_visible_main() {
        assert_eq!(
            merge_related_shell_appids(
                &["home".into()],
                Some("home".into()),
                Some("mukeadmin".into()),
                Some("storedata".into()),
            ),
            vec![
                "home".to_string(),
                "mukeadmin".to_string(),
                "storedata".to_string()
            ]
        );
    }

    #[test]
    fn lxapp_shortcuts_are_workspace_intents() {
        use LxappShortcutAction::{Focus, Open, PromoteAside};
        use lxapp::LxAppOpenRegion::{Aside, Main};

        assert_eq!(lxapp_shortcut_action(None), Open);
        assert_eq!(lxapp_shortcut_action(Some(Main)), Focus);
        assert_eq!(lxapp_shortcut_action(Some(Aside)), PromoteAside);
    }

    #[test]
    fn pin_shortcuts_and_workspace_rows_have_distinct_routable_ids() {
        assert_eq!(auxiliary_lxapp_id("pin:lxapp:chat"), Some("chat"));
        assert_eq!(auxiliary_lxapp_id("lxapp:chat"), Some("chat"));
        assert_ne!("pin:lxapp:chat", "lxapp:chat");
        assert_eq!(auxiliary_lxapp_id("pin:lxapp:"), None);
    }

    #[test]
    fn home_lxapp_context_menu_never_offers_pin() {
        let (_, home_actions) =
            build_lxapp_context_menu(true, false, "Showcase · 1.0.0 [DEV]".to_string());
        assert!(!home_actions.contains(&Some(LxappContextMenuAction::TogglePin)));
        assert!(!home_actions.contains(&Some(LxappContextMenuAction::OpenInSide)));
        assert!(!home_actions.contains(&Some(LxappContextMenuAction::Uninstall)));

        let (_, app_actions) =
            build_lxapp_context_menu(false, false, "Showcase · 1.0.0 [DEV]".to_string());
        assert!(app_actions.contains(&Some(LxappContextMenuAction::TogglePin)));
        assert!(app_actions.contains(&Some(LxappContextMenuAction::OpenInSide)));
        assert!(app_actions.contains(&Some(LxappContextMenuAction::Uninstall)));
    }

    #[test]
    fn lxapp_context_menu_header_is_informational() {
        let (items, actions) =
            build_lxapp_context_menu(true, false, "Showcase · 1.0.0 [DEV]".to_string());
        assert_eq!(
            items.first().map(String::as_str),
            Some("Showcase · 1.0.0 [DEV]")
        );
        assert_eq!(actions.first(), Some(&None));
        assert!(items.get(1).is_some_and(String::is_empty));
    }

    #[cfg(feature = "browser-runtime")]
    #[test]
    fn live_browser_tab_limit_scales_with_physical_memory() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert_eq!(live_browser_tab_limit_for_memory(2 * GIB), 4);
        assert_eq!(live_browser_tab_limit_for_memory(8 * GIB), 8);
        assert_eq!(live_browser_tab_limit_for_memory(16 * GIB), 16);
        assert_eq!(live_browser_tab_limit_for_memory(64 * GIB), 16);
    }

    #[cfg(feature = "browser-runtime")]
    #[test]
    fn browser_tab_discard_candidates_are_lru_and_protect_visible_tabs() {
        let live = ["old", "discarded", "visible", "active", "new"]
            .into_iter()
            .map(str::to_string)
            .collect::<HashSet<_>>();
        let mut recency = Vec::new();
        for tab_id in ["old", "discarded", "visible", "active", "new"] {
            touch_browser_tab_recency(&mut recency, tab_id);
        }
        let discarded = HashSet::from(["discarded".to_string()]);
        let protected = HashSet::from(["visible".to_string(), "active".to_string()]);

        assert_eq!(
            browser_tab_discard_candidates(&live, &recency, &discarded, &protected, 3),
            vec!["old".to_string()]
        );
    }

    #[test]
    fn shell_chrome_scale_change_triggers_only_after_initial_seed() {
        let slot = std::sync::atomic::AtomicU32::new(0);
        assert!(!super::record_shell_chrome_scale(&slot, 1.0));
        assert!(!super::record_shell_chrome_scale(&slot, 1.0));
        assert!(super::record_shell_chrome_scale(&slot, 1.5));
        assert!(!super::record_shell_chrome_scale(&slot, 1.5));
        assert!(super::record_shell_chrome_scale(&slot, 1.0));
    }

    #[cfg(feature = "browser-runtime")]
    #[test]
    fn browser_tab_recency_preserves_raw_event_order() {
        let mut recency = Vec::new();
        for tab_id in ["first", "second", "third", "first"] {
            touch_browser_tab_recency(&mut recency, tab_id);
        }
        assert_eq!(recency, ["second", "third", "first"]);
    }
}
