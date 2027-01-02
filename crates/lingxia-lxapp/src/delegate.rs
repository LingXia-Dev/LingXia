use crate::PageLifecycleEvent;
use crate::lifecycle::AppServiceEvent;
use crate::lxapp::LxAppSessionStatus;
use crate::page::runtime::PageNamedBy;
use crate::page::{LeaveReason, NavigationType, PageInstance};
use crate::update::UpdateManager;
use crate::{LxApp, debug, error, info, lxapp, warn};
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::ui::Appearance;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

const SCROLL_TO_TOP_SCRIPT: &str = "window.scrollTo({top:0,behavior:\
    matchMedia('(prefers-reduced-motion: reduce)').matches?'instant':'smooth'});";

/// lxapp-scoped UI event types (page/app runtime events).
#[derive(Debug, Clone, PartialEq)]
pub enum LxAppUiEventType {
    /// TabBar item clicked
    TabBarClick = 0,
    /// Capsule button clicked (close, minimize, more)
    CapsuleClick = 1,
    /// Navigation bar button clicked (back, home, title)
    NavigationClick = 2,
    /// System Back pressed. Its data names the float it was pressed in; empty for the main.
    BackPress = 3,
    /// Pull-to-refresh triggered by user
    PullDownRefresh = 4,
}

/// Native UI dispatch result. The integer values are shared with Android JNI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum LxAppUiEventResult {
    Unhandled = 0,
    Handled = 1,
    /// System Back reached the home app's entry page, or a cover that stays. The host may background
    /// its task; this is not a request to destroy the app or kill its process.
    BackgroundHost = 2,
}

impl LxAppUiEventResult {
    /// Boolean delegates consume root Back until their host supports the
    /// explicit background outcome. Errors must never imply leaving the app.
    pub fn is_handled(self) -> bool {
        self != Self::Unhandled
    }
}

impl From<bool> for LxAppUiEventResult {
    fn from(handled: bool) -> Self {
        if handled {
            Self::Handled
        } else {
            Self::Unhandled
        }
    }
}

pub trait LxAppDelegate {
    /// Called when lxapp is opened
    /// Returns the resolved path that should be used
    fn on_lxapp_opened(self: Arc<Self>, path: String, session_id: u64) -> String;

    /// Called when lxapp is closed
    fn on_lxapp_closed(self: &Arc<Self>, session_id: u64);

    /// Called when the page showed in the view
    fn on_page_show(self: &Arc<Self>, path: String);

    /// Handle UI events
    /// Returns true if the event was handled, false to allow default behavior
    fn on_lxapp_event(self: &Arc<Self>, event_type: LxAppUiEventType, data: String) -> bool;
}

/// Hides the page in front and discards the history: a recall reuses the cached pages but pushes
/// its landing page anew.
fn leave_pages(app: &LxApp) {
    if let Ok(page) = app.current_page() {
        page.hide_at_close();
    }
    app.leave_page_stack();
}

/// The window's share of a close: its pages, its region and a sheet above it.
fn release_lxapp_window(app: &Arc<LxApp>, reason: &str) {
    // Also where a start page keeps the session open.
    app.end_tab_warmup();
    leave_pages(app);
    let was_sheet = app.current_open_region() == Some(lxapp::LxAppOpenRegion::Sheet);
    app.clear_open_region();
    if was_sheet {
        lxapp::notify_sheet_closed(&app.appid, reason);
    }
    if let Some(sheet) = lxapp::release_active_sheet(&app.appid) {
        // A sheet never outlives the main it was opened above.
        lxapp::notify_sheet_closed(&sheet, "owner_closed");
        std::mem::drop(crate::executor::spawn(async move {
            let _ = lxapp::close_lxapp(&sheet);
        }));
    }
}

/// `reason` reaches the opener's handle when the app was a sheet.
fn finalize_lxapp_close(app: &Arc<LxApp>, session_id: u64, reason: &str) -> bool {
    if session_id != app.session_id() || app.status() == LxAppSessionStatus::Closed {
        return false;
    }

    app.set_status(LxAppSessionStatus::Closed);
    app.open_settled();
    app.held_show().take();
    {
        let mut state = app.state.lock().unwrap_or_else(|error| error.into_inner());
        state.asked.clear();
        state.presents = None;
        state.named_start = None;
    }
    app.launch_gate.drop_requests();
    release_lxapp_window(app, reason);
    app.clear_transient_files();
    app.platform.clear_lxapp_appearance(&app.appid);
    app.state
        .lock()
        .unwrap_or_else(|error| {
            warn!("Recovered poisoned lxapp state mutex during close")
                .with_appid(app.appid.clone());
            error.into_inner()
        })
        .last_active_time = Instant::now();

    if let Some(manager) = lxapp::get_lxapps_manager() {
        if app.is_restart_closing_session(session_id) {
            manager.leave_stack_to_restart(&app.appid);
        } else {
            manager.leave_stack(&app.appid);
        }
        // A retired instance is never recalled, so no timer may outlive it.
        if !app.session.is_retired() {
            manager.schedule_delayed_destroy(app.appid.clone());
        }
    }
    true
}

fn notify_lxapp_close(app: &Arc<LxApp>) {
    let args = crate::lifecycle::AppServiceEventReason::Close.to_args();
    if let Err(error) = app.appservice_notify(AppServiceEvent::OnHide, Some(args)) {
        error!("Failed to trigger onHide service: {}", error).with_appid(app.appid.clone());
    }
}

impl LxApp {
    /// Queue the close lifecycle before programmatic shutdown terminates Logic.
    pub(crate) fn begin_programmatic_close(self: &Arc<Self>, session_id: u64) -> bool {
        if session_id != self.session_id()
            || matches!(
                self.status(),
                LxAppSessionStatus::Closing | LxAppSessionStatus::Closed
            )
        {
            return false;
        }
        // First, so that nothing tells a show after the `onHide`.
        self.set_status(LxAppSessionStatus::Closing);
        notify_lxapp_close(self);
        true
    }

    /// A window close the start page held off ends once no start page is left.
    pub(crate) fn release_start_page_hold(self: &Arc<Self>) {
        if !self.held_by_start_page.load(Ordering::SeqCst)
            || self.has_live_browser_start_instance()
            || !self.held_by_start_page.swap(false, Ordering::SeqCst)
        {
            return;
        }
        self.on_lxapp_closed(self.session_id());
    }

    /// Finish close bookkeeping after AppService shutdown has already begun.
    pub(crate) fn complete_programmatic_close(self: &Arc<Self>, session_id: u64) {
        if finalize_lxapp_close(self, session_id, "programmatic") {
            self.sync_host_ui();
        }
    }
}

/// How long warming tab pages waits for a front page that never draws.
const FRONT_DRAW_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
/// How long the next tab page waits for one whose setup does not end.
const TAB_SETUP_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

impl LxApp {
    /// Makes the tab pages not open yet, one at a time and behind the front page's frame: the GPU
    /// pages of an app share one View worker, so each page opening there holds up the one shown.
    pub(crate) async fn warm_tab_pages(&self, paths: Vec<String>, warmup: lxapp::TabWarmup) {
        for path in paths {
            if !self.is_current_warmup(&warmup) {
                return;
            }
            if self.get_page(&path).is_some() {
                continue;
            }
            let _ = tokio::time::timeout(FRONT_DRAW_WAIT, self.front_page_drawn()).await;
            if let Some(page) = self.warm_page(&path, &warmup) {
                let _ = tokio::time::timeout(TAB_SETUP_WAIT, page.wait_webview_ready()).await;
            }
        }
    }

    async fn front_page_drawn(&self) {
        while let Ok(front) = self.current_page() {
            let mut drawn = front.subscribe_loaded();
            if front.has_finished_render() || drawn.changed().await.is_err() {
                return;
            }
        }
    }

    /// A failed setup can remove the candidate while its view is being made.
    fn install_first_page(
        &self,
        path: &str,
        query: &str,
        presented: Option<&lxapp::launch::FirstPage>,
        reset_root: bool,
    ) -> Option<PageInstance> {
        for _ in 0..2 {
            // Before a page is made that nobody would show.
            if self.get_page_stack_size() != 0 {
                break;
            }
            let existing = self.get_page(path);
            // A runtime presentation already gave its live instance the params. Any other page
            // can be left from before a close: an open without params drops those of then.
            let params = match presented {
                Some(first) => existing.is_none().then_some(first.query.as_str()),
                None => Some(query),
            };
            let page = existing.unwrap_or_else(|| self.get_or_create_page(path));
            if self.fill_empty_page_stack(&page, reset_root) {
                if let Some(params) = params {
                    page.set_query(params.to_owned());
                }
                return Some(page);
            }
        }
        None
    }

    /// See [`LxAppDelegate::on_lxapp_opened`].
    pub(crate) fn opened_by_host(
        self: Arc<Self>,
        path: String,
        session_id: u64,
        named_by: PageNamedBy,
    ) -> String {
        let current_session = self.session_id();
        if session_id != current_session
            || self.session.is_cancelled()
            || lxapp::is_registered_owner(&self.appid)
        {
            self.open_settled();
            return String::new();
        }

        let previous_appid = lxapp::get_current_lxapp().0;
        let was_already_opened = self.is_opened();
        if !was_already_opened {
            // Its main can come in front from here on, on another thread: that is this open.
            self.expect_show();
        }
        let mut front = self.current_page().ok().filter(|_| was_already_opened);

        if named_by == PageNamedBy::HostConfig && !path.is_empty() {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            state.named_start = Some(path.clone());
        }
        let host_named = named_by == PageNamedBy::HostCode && !path.is_empty();
        let raw_url = if !path.is_empty() {
            path
        } else {
            front
                .as_ref()
                .map(PageInstance::path)
                .unwrap_or_else(|| self.start_url())
        };

        let resolved = crate::route::resolve_route(&self, &raw_url).unwrap_or_else(|e| {
            error!("Failed to resolve page url '{}': {}", raw_url, e)
                .with_appid(self.appid.clone());
            crate::route::ResolvedRoute {
                original: raw_url.clone(),
                query: None,
                target: crate::route::RouteTarget::Normal {
                    path: raw_url.clone(),
                },
            }
        });

        let reported_path = resolved.internal_path();
        let mut resolved_path = reported_path.clone();
        // What the runtime told the host to show; `None` when the host opens by itself.
        let presented = (self.state.lock().unwrap())
            .presents
            .take_if(|first| first.path == resolved_path);
        self.mark_shown();

        let tray = self.in_tray();
        let on_stack = tray
            || !matches!(
                self.state.lock().unwrap().startup_options.open_mode,
                lingxia_platform::traits::app_runtime::LxAppOpenMode::Panel
                    | lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet
            );
        if on_stack {
            if !tray
                && previous_appid != self.appid
                && let Some(previous) = lxapp::try_get(&previous_appid)
            {
                previous.switch_away();
            }
            if let Some(manager) = lxapp::get_lxapps_manager() {
                manager.place_on_stack(self.appid.clone(), tray);
            }
        }

        let filling = front.is_none();
        let mut asked = None;
        if filling {
            let mut query = resolved.query.clone();
            let mut at_start = false;
            if was_already_opened {
                // A browser start page can keep the session after its window closes.
                query.get_or_insert_with(|| {
                    self.state.lock().unwrap().startup_options.query.clone()
                });
            } else {
                let start = self.start_page();
                if let Some(first) = &presented {
                    at_start = first.start;
                } else if !start.0.is_empty() {
                    at_start = true;
                    // Counted before a start page is taken: a late pick of `onLaunch` gives way.
                    if host_named
                        && (reported_path != start.0
                            || query.as_deref().unwrap_or_default() != start.1)
                    {
                        asked = self.ask_by_host(&raw_url);
                    }
                    let picked = self
                        .launch_gate
                        .start_page()
                        .and_then(|target| self.target_page(&target).ok());
                    let (path, params) = picked.unwrap_or(start);
                    resolved_path = path;
                    query = Some(params);
                }
            }
            let query = query.unwrap_or_default();
            let reset_root = self.is_home_lxapp && on_stack && at_start;
            match self.install_first_page(&resolved_path, &query, presented.as_ref(), reset_root) {
                None => {
                    front = self.current_page().ok();
                    resolved_path.clear();
                }
                Some(page) if was_already_opened => {
                    page.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
                    self.publish_current_page();
                }
                Some(page) => {
                    if tray || page.is_tabbar_page() {
                        self.with_tabbar_mut(|t| {
                            if let Some(index) = t.find_index_by_path(&resolved_path) {
                                t.set_selected_index(index);
                            } else if tray {
                                t.clear_selected_index();
                            }
                        });
                    }
                    page.mark_entering();
                    self.publish_current_page();
                    page.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
                    // A burst of simultaneous view creations can kill the host process.
                    if !tray
                        && !cfg!(target_env = "ohos")
                        && let Some(tab_pages) = self.get_tabbar().map(|t| t.preload_page_paths())
                    {
                        let (app, warmup) = (self.clone(), self.begin_tab_warmup());
                        std::mem::drop(crate::executor::spawn(async move {
                            let warm = app.warm_tab_pages(tab_pages, warmup);
                            app.session.while_alive(warm).await;
                        }));
                    }
                }
            }
        }
        if !was_already_opened {
            self.set_status(LxAppSessionStatus::Opening);
            if let Err(e) = self.ensure_app_launch_dispatched() {
                error!("Failed to trigger onLaunch service: {}", e).with_appid(self.appid.clone());
            }
            self.set_status(LxAppSessionStatus::Opened);

            // Update last_open_at in metadata for this installed app
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or_default();
            let _ = lxapp::metadata::touch_last_open(&self.appid, self.release_type, now);
        }

        if let Some(current) = front {
            resolved_path = current.path();
            let query = presented
                .as_ref()
                .map(|first| first.query.as_str())
                .or(resolved.query.as_deref())
                .unwrap_or_default();
            let already = if filling {
                // Logic opened a page before the host showed one, which shows the one it reports.
                resolved_path == reported_path
                    && crate::startup::parse_query_string(query)
                        .is_ok_and(|params| current.automation_state().query == params)
            } else {
                // A bare path on the stack can be a late report of an earlier presentation.
                query.is_empty() && self.get_page_stack_paths().contains(&reported_path)
            };
            match (presented, asked) {
                (_, Some(number)) if already => {
                    self.withdraw_asked(number);
                    // It is open as asked: a late pick of `onLaunch` gives way to it too.
                    self.launch_gate.opens_asked();
                }
                _ if already => {}
                (Some(first), _) if first.chosen || filling => {
                    self.open_asked(Some(first.url()), first.number)
                }
                (None, None) if host_named => {
                    self.ask_by_host(&raw_url);
                }
                _ => {}
            }
        }

        // Ensure status reflects opened (both first open and reopen)
        self.set_status(LxAppSessionStatus::Opened);

        self.held_by_start_page.store(false, Ordering::SeqCst);
        // Cancel any pending delayed-destroy now that the app is reopened.
        if let Some(manager) = lxapp::get_lxapps_manager() {
            manager.cancel_delayed_destroy(&self.appid);
        }

        self.tell_asked();
        let reason = if was_already_opened {
            crate::lifecycle::AppServiceEventReason::SwitchBack
        } else {
            crate::lifecycle::AppServiceEventReason::Open
        };
        let _ = self.appservice_notify(AppServiceEvent::OnShow, Some(reason.to_args()));
        self.trigger_home_update_check_once();

        if self.has_pending_restart_request()
            && let Err(e) = self.restart()
        {
            error!("Deferred restart after open failed: {}", e).with_appid(self.appid.clone());
        }

        self.sync_host_ui();

        // After the incoming app is shown: budgeting on the outgoing app's
        // onHide would see both hidden and reclaim the one being entered.
        lxapp::page_discard::enforce_page_webview_budget();

        resolved_path
    }
}

impl LxAppDelegate for LxApp {
    fn on_lxapp_opened(self: Arc<Self>, path: String, session_id: u64) -> String {
        self.opened_by_host(path, session_id, PageNamedBy::HostCode)
    }

    fn on_lxapp_closed(self: &Arc<Self>, session_id: u64) {
        // A reopened instance keeps its session id (and its launched Logic), so the
        // host's report of the hide before a quick reopen can land while the reopen
        // is `Opening`: no user closed it. A first open the host could not present
        // still releases. `Closing` is our own close, which finalizes itself.
        let stale_echo = self.status() == LxAppSessionStatus::Opening && self.logic_launched();
        if stale_echo || self.status() == LxAppSessionStatus::Closing {
            return;
        }
        // A shown start page runs on this session's Logic and grants: only its window goes.
        if session_id == self.session_id()
            && self.is_opened()
            && self.has_live_browser_start_instance()
        {
            release_lxapp_window(self, "user");
            if let Some(manager) = lxapp::get_lxapps_manager() {
                manager.leave_stack(&self.appid);
            }
            self.held_by_start_page.store(true, Ordering::SeqCst);
            self.sync_host_ui();
            return;
        }
        if !finalize_lxapp_close(self, session_id, "user") {
            return;
        }

        // Native close callbacks arrive while Logic is still alive.
        notify_lxapp_close(self);
        self.end_shows();
        self.sync_host_ui();
    }

    fn on_page_show(self: &Arc<Self>, path: String) {
        // Platform containers report either a bare route path or the
        // webview's tag-derived identity (`path#instance[#session]`). When
        // the instance segment is present, resolve by it — a route can have
        // several live instances.
        let reported = path;
        let mut segments = reported
            .split('?')
            .next()
            .unwrap_or(reported.as_str())
            .split('#');
        let path = segments.next().unwrap_or(reported.as_str()).to_string();
        let instance_id = segments.next().filter(|segment| !segment.is_empty());
        let page = match instance_id
            .and_then(|id| self.get_page_by_instance_id_str(id))
            .or_else(|| self.get_page(&path))
        {
            Some(page) => page,
            None if instance_id.is_none() && self.has_isolated_page(&path) => {
                // A surface's page container reports the bare route it was
                // asked to present, which cannot name the isolated instance it
                // actually holds. Its visibility already arrives through
                // `notify_page_instance`, so there is nothing to do here.
                debug!("Path-keyed show for an isolated instance: {}", reported)
                    .with_appid(self.appid.clone())
                    .with_path(path.clone());
                return;
            }
            None => {
                debug!(
                    "Dropping show callback for departed PageInstance: {}",
                    reported
                )
                .with_appid(self.appid.clone())
                .with_path(path.clone());
                return;
            }
        };

        page.dispatch_lifecycle_event(PageLifecycleEvent::OnShow);
        self.tell_page_shown();

        // Mark the page as active for LRU tracking
        page.mark_active();
        page.mark_shown();
        lxapp::surface_retention::enforce_surface_retention();

        // Re-resolve Auto against the product, then re-stamp the document.
        // A backgrounded (paused) webview can drop the broadcast of a host
        // pin, and a reused session may still hold the previous scheme.
        self.adopt_host_appearance();
        self.republish_page_scheme(&page);

        self.sync_host_ui();
    }

    fn on_lxapp_event(self: &Arc<Self>, event_type: LxAppUiEventType, data: String) -> bool {
        self.on_lxapp_event_result(event_type, data).is_handled()
    }
}

impl LxApp {
    /// Dispatch UI input while preserving the host action requested by root Back.
    pub fn on_lxapp_event_result(
        self: &Arc<Self>,
        event_type: LxAppUiEventType,
        data: String,
    ) -> LxAppUiEventResult {
        info!("UI event received: {:?}, data: {}", event_type, data).with_appid(self.appid.clone());

        let handled = match event_type {
            LxAppUiEventType::TabBarClick => self.handle_tabbar_click(data).into(),
            LxAppUiEventType::CapsuleClick => self.handle_capsule_click(data).into(),
            LxAppUiEventType::NavigationClick => self.handle_navigation_click(data).into(),
            LxAppUiEventType::BackPress if data.is_empty() => self.handle_back_press(),
            LxAppUiEventType::BackPress => self.handle_back_in_surface(&data),
            LxAppUiEventType::PullDownRefresh => self.handle_pull_down_refresh(data).into(),
        };

        self.sync_host_ui();

        handled
    }
}

impl LxApp {
    /// Handle TabBar item click
    fn handle_tabbar_click(self: &Arc<Self>, data: String) -> bool {
        if let Ok(index) = data.parse::<usize>() {
            info!("TabBar item {} clicked", index).with_appid(self.appid.clone());

            if let Some(tabbar) = self.get_tabbar()
                && tabbar.get_selected_index() == index as i32
            {
                // The iOS convention; the other hosts leave the selected tab alone.
                if cfg!(target_os = "ios") {
                    self.scroll_tab_page_to_top(&tabbar, index);
                }
                return true;
            }

            // Let page.navigate own the committed selection; Windows may mirror it early
            // to keep native chrome responsive while the target WebView finishes loading.
            // `index` is the declaration index in `lxapp.json`, not the host's
            // visible-slot position (`showOn` can drop items from the strip).
            let tab_pages = self
                .get_tabbar()
                .map(|t| t.get_tabbar_pages())
                .unwrap_or_default();
            let Some(tab_path) = tab_pages.get(index).cloned() else {
                error!("Invalid tab index: {}", index).with_appid(self.appid.clone());
                return false;
            };
            // A just-opened guest can race the first page onto the stack. Fall
            // back to the initial route so the click still SwitchTabs instead
            // of no-oping while the user is looking at the app.
            let current_page_path = self
                .peek_current_page_path()
                .unwrap_or_else(|| self.initial_route());
            if current_page_path.is_empty() {
                error!("Could not get current page to perform navigation")
                    .with_appid(self.appid.clone());
                return false;
            }
            let current_page = self
                .get_page(&current_page_path)
                .unwrap_or_else(|| self.get_or_create_page(&current_page_path));
            if current_page
                .navigate_to_url(&tab_path, NavigationType::SwitchTab)
                .is_ok()
            {
                return true;
            }
            error!("Could not switch to tab index {}", index).with_appid(self.appid.clone());
        } else {
            error!("Invalid tab index format: {}", data).with_appid(self.appid.clone());
        }
        false
    }

    /// Scroll the document of the WebView tab page on screen to its top. The selection commits
    /// before a switch presents its page, so a tap meanwhile finds another page or a hidden one
    /// and does nothing. A GPU page has no page-level scroller to address.
    fn scroll_tab_page_to_top(&self, tabbar: &lxapp::tabbar::TabBar, index: usize) {
        let Ok(page) = self.current_page() else {
            return;
        };
        if page.is_visible() && tabbar.find_index_by_path(&page.path()) == Some(index as i32) {
            page.push_view_script(SCROLL_TO_TOP_SCRIPT);
        }
    }

    /// Handle capsule button click
    fn handle_capsule_click(self: &Arc<Self>, data: String) -> bool {
        info!("Capsule button '{}' clicked", data).with_appid(self.appid.clone());

        if let Some((generation, index)) = parse_more_action_token(&data) {
            return self.activate_more_action(generation, index);
        }

        match data.as_str() {
            "close" => {
                // Home has nothing beneath it to reveal: reset it to the entry
                // page in-session instead of closing — a session close/reopen
                // tears down live webviews and repaints on the way back.
                if self.is_home_lxapp {
                    return self.navigate_to_initial_route();
                }

                leave_pages(self);
                if let Some(manager) = lxapp::get_lxapps_manager() {
                    manager.vacate_stack(&self.appid);
                }

                // after SDK hides it, SDK should call get_current_lxapp to show another lxapp
                let _ = self
                    .platform
                    .hide_lxapp(self.appid.clone(), self.session_id());
                return true;
            }
            "minimize" => {
                // Minimize the app (platform-specific behavior)
                info!("LxApp minimize requested").with_appid(self.appid.clone());
                return true;
            }
            "clean_cache_restart" => {
                // Clear cache directory and restart the LxApp
                info!("Clean cache & restart requested").with_appid(self.appid.clone());

                if let Err(e) = self.clear_user_cache() {
                    error!("Failed to clear user cache: {}", e).with_appid(self.appid.clone());
                }

                if let Err(e) = self.restart() {
                    error!("Failed to restart app after cache cleanup: {}", e)
                        .with_appid(self.appid.clone());
                    return false;
                }
                return true;
            }
            "clean_cache_cold_restart" => {
                info!("Clean cache & cold restart requested").with_appid(self.appid.clone());
                if let Err(e) = self.clear_user_cache() {
                    error!("Failed to clear user cache: {}", e).with_appid(self.appid.clone());
                }
                if let Err(e) = self.cold_restart() {
                    error!("Failed to cold restart app after cache cleanup: {}", e)
                        .with_appid(self.appid.clone());
                    return false;
                }
                return true;
            }
            "restart" => {
                info!("Restart requested").with_appid(self.appid.clone());
                if let Err(e) = self.restart() {
                    error!("Failed to restart app: {}", e).with_appid(self.appid.clone());
                    return false;
                }
                return true;
            }
            "cold_restart" => {
                info!("Cold restart requested").with_appid(self.appid.clone());
                if let Err(e) = self.cold_restart() {
                    error!("Failed to cold restart app: {}", e).with_appid(self.appid.clone());
                    return false;
                }
                return true;
            }
            "uninstall" => {
                info!("Uninstall requested").with_appid(self.appid.clone());

                // The host shows what is current once this one is hidden.
                if let Some(manager) = lxapp::get_lxapps_manager() {
                    manager.leave_stack(&self.appid);
                }
                // Fully shutdown first so uninstall precondition (`!is_lxapp_open`) is satisfied.
                if let Err(e) = self.shutdown() {
                    error!("Failed to shutdown app before uninstall: {}", e)
                        .with_appid(self.appid.clone());
                    return false;
                }

                let appid = self.appid.clone();
                let lxapp = self.clone();
                std::mem::drop(crate::executor::spawn(async move {
                    let updater = UpdateManager::new(lxapp);
                    if let Err(e) = updater.uninstall_all(&appid) {
                        error!("Failed to uninstall app: {}", e).with_appid(appid);
                    }
                }));
                return true;
            }
            _ => {
                error!("Unknown capsule action: {}", data).with_appid(self.appid.clone());
            }
        }
        false
    }

    /// The navigation bar home button: ask a guarded page first.
    fn navigate_to_initial_route(self: &Arc<Self>) -> bool {
        self.user_leave(LeaveReason::Home).is_ok()
    }

    /// Clear the stack and return to the start page, switching tabs when it is a tab.
    fn go_home(self: &Arc<Self>) -> Result<(), lingxia_error::Error> {
        let (home_route, query) = self.start_page();
        let Some(path) = self.peek_current_page_path() else {
            return Ok(());
        };
        if path == home_route {
            return Ok(());
        }
        let navigate_type = match self.get_tabbar() {
            Some(tabbar) if tabbar.is_tabbar_page(&home_route) => NavigationType::SwitchTab,
            _ => NavigationType::Launch,
        };
        let page = self
            .get_page(&path)
            .unwrap_or_else(|| self.get_or_create_page(&path));
        let url = if query.is_empty() {
            home_route
        } else {
            format!("{home_route}?{query}")
        };
        page.navigate_to_url(&url, navigate_type).map(drop)
    }

    /// Handle navigation bar button click
    fn handle_navigation_click(self: &Arc<Self>, data: String) -> bool {
        info!("Navigation button '{}' clicked", data).with_appid(self.appid.clone());

        match data.as_str() {
            "back" => self.user_leave(LeaveReason::Back).is_ok(),
            "home" => self.navigate_to_initial_route(),
            "refresh" => self.start_current_page_refresh(),
            _ => {
                error!("Unknown navigation action: {}", data).with_appid(self.appid.clone());
                false
            }
        }
    }

    /// The desktop navbar's refresh button: runs the same refresh as the pull
    /// gesture and `page.refresh()`, so the host indicator shows
    /// and `onRefresh` fires. Only pages that opted in get the button.
    fn start_current_page_refresh(self: &Arc<Self>) -> bool {
        let Ok(page) = self.current_page() else {
            return false;
        };
        if !page.is_pull_down_refresh_enabled() {
            return false;
        }
        match self
            .platform
            .start_pull_down_refresh(&self.appid, page.webtag().key())
        {
            Ok(()) => true,
            Err(err) => {
                error!("start_pull_down_refresh failed: {}", err).with_appid(self.appid.clone());
                false
            }
        }
    }

    /// System Back: page history, a root page's back handler or leave guard, guest dismissal,
    /// home tab, then host background.
    pub(crate) fn handle_back_press(self: &Arc<Self>) -> LxAppUiEventResult {
        let stack_size = self.get_page_stack_size();
        info!("BackPress triggered, page stack size: {}", stack_size)
            .with_appid(self.appid.clone());

        if stack_size > 1 {
            return self.user_leave(LeaveReason::Back).is_ok().into();
        }

        // Back on the home root backgrounds the app and loses nothing, so only a back
        // handler takes it; a leave guard is asked when a guest lxapp would close.
        if self.current_page().is_ok_and(|page| {
            if self.is_home_lxapp {
                page.holds_back()
            } else {
                page.is_leave_guarded()
            }
        }) {
            return self.user_leave(LeaveReason::Back).is_ok().into();
        }

        if !self.is_home_lxapp {
            if let Some(manager) = lxapp::get_lxapps_manager() {
                manager.vacate_stack(&self.appid);
            }
            let _ = self
                .platform
                .hide_lxapp(self.appid.clone(), self.session_id());
            return LxAppUiEventResult::Handled;
        }

        // Startup/teardown may have no page yet. Only a resolved root can leave the host.
        let Ok(page) = self.current_page() else {
            return LxAppUiEventResult::Unhandled;
        };
        if page.path() != self.start_page().0 && !page.is_reset_root() {
            return self.go_home().is_ok().into();
        }
        LxAppUiEventResult::BackgroundHost
    }

    /// System Back, or an edge swipe, in the float `surface_id`: its page is asked first, then the
    /// float closes. A cover stays, and Back does what it does on the home app's first page.
    fn handle_back_in_surface(self: &Arc<Self>, surface_id: &str) -> LxAppUiEventResult {
        if !self.has_surface(surface_id) {
            // It is on its way out, which is all Back asks for.
            return LxAppUiEventResult::Handled;
        }
        let stays = self.is_cover(surface_id);
        let asked = |page: &crate::page::PageInstance| match stays {
            true => page.holds_back(),
            false => page.is_leave_guarded(),
        };
        if let Some(page) = self.surface_page(surface_id).filter(asked) {
            page.request_leave(LeaveReason::Back, stays);
            return LxAppUiEventResult::Handled;
        }
        if stays {
            return LxAppUiEventResult::BackgroundHost;
        }
        if let Err(error) = self.close_surface(surface_id, "user") {
            crate::warn!("Back left surface {surface_id} open: {error}")
                .with_appid(self.appid.clone());
        }
        LxAppUiEventResult::Handled
    }

    /// Whether only the page in `surface_id` or its opener ends it.
    fn is_cover(&self, surface_id: &str) -> bool {
        #[cfg(feature = "js-appservice")]
        let cover = self.is_native_plugin_cover(surface_id);
        #[cfg(not(feature = "js-appservice"))]
        let cover = {
            let _ = surface_id;
            false
        };
        cover
    }

    /// Leave the top page the way the user does: a page whose View guards
    /// leaving is asked and stays (including `useBackHandler` on a root page
    /// for `Back`); otherwise the action happens.
    pub fn user_leave(self: &Arc<Self>, reason: LeaveReason) -> Result<(), lingxia_error::Error> {
        let page = self.current_page()?;
        let stack_size = self.get_page_stack_size();
        let back_only =
            matches!(reason, LeaveReason::Back) && self.is_home_lxapp && stack_size <= 1;
        let guarded = if back_only {
            page.holds_back()
        } else {
            (stack_size > 1 || matches!(reason, LeaveReason::Back)) && page.is_leave_guarded()
        };
        if guarded {
            page.request_leave(reason, back_only);
            return Ok(());
        }
        self.leave(&page, reason)
    }

    /// Whether the user's back path leaves the current page: a page under it,
    /// or a non-home lxapp to close.
    pub fn can_go_back(&self) -> bool {
        self.get_page_stack_size() > 1 || !self.is_home_lxapp
    }

    /// Back from the recovery panel of `page`, whose View failed: it cannot
    /// answer a leave guard, so it is left without asking. False when it is
    /// not on top or there is nothing to go back to.
    pub fn leave_failed_page(self: &Arc<Self>, page: &crate::page::PageInstance) -> bool {
        if !self
            .current_page()
            .is_ok_and(|top| top.instance_id() == page.instance_id())
        {
            return false;
        }
        if self.get_page_stack_size() > 1 {
            return self.leave(page, LeaveReason::Back).is_ok();
        }
        self.handle_back_press() == LxAppUiEventResult::Handled
    }

    /// The guarded View's "yes" to [`Self::user_leave`]: do what the user
    /// asked, without asking again. A late answer from a page no longer on
    /// top, nor in a float, is dropped.
    pub(crate) fn confirm_leave(
        self: &Arc<Self>,
        page: &crate::page::PageInstance,
        reason: LeaveReason,
    ) -> Result<(), lingxia_error::Error> {
        if !self
            .current_page()
            .is_ok_and(|top| top.instance_id() == page.instance_id())
        {
            // A cover asked only its back handlers, which keep the page: nothing to leave.
            if matches!(reason, LeaveReason::Back)
                && let Some(surface_id) = self.surface_of_page(&page.instance_id_string())
                && !self.is_cover(&surface_id)
            {
                self.close_surface(&surface_id, "user")?;
            }
            return Ok(());
        }
        if matches!(reason, LeaveReason::Back) && self.get_page_stack_size() <= 1 {
            if !self.is_home_lxapp {
                if let Some(manager) = lxapp::get_lxapps_manager() {
                    manager.vacate_stack(&self.appid);
                }
                let _ = self
                    .platform
                    .hide_lxapp(self.appid.clone(), self.session_id());
            }
            // The home root asked only its back handlers, which keep the page: nothing to leave.
            return Ok(());
        }
        self.leave(page, reason)
    }

    fn leave(
        self: &Arc<Self>,
        page: &crate::page::PageInstance,
        reason: LeaveReason,
    ) -> Result<(), lingxia_error::Error> {
        match reason {
            LeaveReason::Back => page.navigate_back(1),
            LeaveReason::Home => self.go_home(),
        }
    }

    /// The user pulled the page instance `webtag` names.
    fn handle_pull_down_refresh(self: &Arc<Self>, webtag: String) -> bool {
        let page = self
            .get_page_by_webtag(&webtag)
            .filter(|page| page.is_pull_down_refresh_enabled());
        let Some(page) = page else {
            // No page will answer this pull, so its indicator is put away here.
            warn!("No page to refresh for pull on {}", webtag).with_appid(self.appid.clone());
            if let Err(e) = self.platform.stop_pull_down_refresh(&self.appid, &webtag) {
                error!("Failed to stop pull-to-refresh: {}", e).with_appid(self.appid.clone());
            }
            return false;
        };

        page.dispatch_lifecycle_event(PageLifecycleEvent::OnPullDownRefresh);
        true
    }
}

fn parse_more_action_token(value: &str) -> Option<(u64, usize)> {
    let mut parts = value.split(':');
    if parts.next()? != "more" {
        return None;
    }
    let generation = parts.next()?.parse().ok()?;
    let index = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((generation, index))
}

#[cfg(test)]
mod more_action_tests {
    use super::parse_more_action_token;

    #[test]
    fn parses_only_complete_more_action_tokens() {
        assert_eq!(parse_more_action_token("more:42:1"), Some((42, 1)));
        assert_eq!(parse_more_action_token("more:42"), None);
        assert_eq!(parse_more_action_token("more:42:1:extra"), None);
        assert_eq!(parse_more_action_token("restart"), None);
    }
}

#[cfg(test)]
mod back_press_tests {
    use crate::appservice::LxAppWorkers;
    use crate::lxapp::{AppSessionClass, LxApp, TestApp, register_synthetic_lxapp};
    use crate::page::LeaveGuard;
    use crate::{LxAppUiEventResult, PageNamedBy};
    use std::sync::Arc;

    #[test]
    fn back_on_the_home_root_is_left_to_the_host() {
        let root = tempfile::tempdir().unwrap();
        let platform = Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let appid = format!("app.lingxia.back-press.{}", uuid::Uuid::new_v4());
        register_synthetic_lxapp(&appid);
        let mut app = LxApp::new_with_session_class_for_test(
            appid,
            platform,
            LxAppWorkers::init(1).unwrap(),
            AppSessionClass::StandardApp,
        )
        .unwrap();
        app.is_home_lxapp = true;
        let app = TestApp(Arc::new(app));
        app.bind_arc();
        assert!(app.get_page_stack_size() <= 1);
        assert_eq!(app.handle_back_press(), LxAppUiEventResult::Unhandled);
        assert!(!app.can_go_back());
    }

    #[test]
    fn on_the_home_root_only_a_back_handler_takes_back() {
        let _host = crate::headless_views();
        let root = tempfile::tempdir().unwrap();
        let platform = Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let appid = format!("app.lingxia.home-guard.{}", uuid::Uuid::new_v4());
        register_synthetic_lxapp(&appid);
        let mut app = LxApp::new_with_session_class_for_test(
            appid,
            platform,
            LxAppWorkers::init(1).unwrap(),
            AppSessionClass::StandardApp,
        )
        .unwrap();
        app.is_home_lxapp = true;
        // The root is the initial route: Back elsewhere goes home first.
        *app.config.lock().unwrap() =
            crate::lxapp::config::LxAppConfig::from_value(serde_json::json!({
                "version": "1.0.0",
                "logic": false,
                "pages": [{ "name": "home", "path": "pages/home" }]
            }))
            .unwrap();
        let app = TestApp(Arc::new(app));
        app.bind_arc();
        let home = app.get_or_create_page("pages/home");
        app.push_to_page_stack(&home).unwrap();

        // Unsaved changes: backgrounding loses nothing, so the host takes Back.
        home.set_leave_guard(LeaveGuard {
            held: true,
            back: false,
        });
        assert_ne!(app.handle_back_press(), LxAppUiEventResult::Handled);

        home.set_leave_guard(LeaveGuard {
            held: true,
            back: true,
        });
        assert_eq!(
            app.handle_back_press(),
            LxAppUiEventResult::Handled,
            "the back handler is asked"
        );
    }

    #[test]
    fn back_is_offered_over_a_page_below_and_taken_only_from_the_top() {
        let _host = crate::headless_views();
        let root = tempfile::tempdir().unwrap();
        let platform = Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let appid = format!("app.lingxia.failed-back.{}", uuid::Uuid::new_v4());
        register_synthetic_lxapp(&appid);
        let mut app = LxApp::new_with_session_class_for_test(
            appid,
            platform,
            LxAppWorkers::init(1).unwrap(),
            AppSessionClass::StandardApp,
        )
        .unwrap();
        app.is_home_lxapp = true;
        let app = TestApp(Arc::new(app));
        app.bind_arc();
        let under = app.get_or_create_page("pages/under");
        let failed = app.get_or_create_page("pages/failed");
        app.push_to_page_stack(&under).unwrap();
        app.push_to_page_stack(&failed).unwrap();
        assert!(app.can_go_back());

        // Only the page on top leaves (leaving navigates, which needs a host).
        assert!(!app.leave_failed_page(&under));
    }

    const HOME: &str = "pages/home/index";
    const OTHER: &str = "pages/me/index";
    const ONBOARDING: &str = "pages/onboarding/index";
    const DETAIL: &str = "pages/detail/index";

    struct BackFixture {
        app: TestApp,
        _webviews: Box<dyn std::any::Any>,
        _root: tempfile::TempDir,
    }

    impl BackFixture {
        fn new(home: bool) -> Self {
            let root = tempfile::tempdir().unwrap();
            let platform = Arc::new(
                lingxia_platform::Platform::new(
                    root.path().join("data").display().to_string(),
                    root.path().join("cache").display().to_string(),
                    "en-US".to_string(),
                )
                .unwrap(),
            );
            let appid = format!("app.lingxia.back-reset.{}", uuid::Uuid::new_v4());
            register_synthetic_lxapp(&appid);
            let mut app = LxApp::new_with_session_class_for_test(
                appid,
                platform,
                LxAppWorkers::init(1).unwrap(),
                AppSessionClass::StandardApp,
            )
            .unwrap();
            app.is_home_lxapp = home;
            let config = crate::lxapp::config::LxAppConfig::from_value(serde_json::json!({
                "version": "1.0.0",
                "logic": false,
                "pages": [
                    { "name": "home", "path": HOME },
                    { "name": "me", "path": OTHER },
                    { "name": "onboarding", "path": ONBOARDING },
                    { "name": "detail", "path": DETAIL }
                ],
                "tabBar": { "items": [{ "page": "home" }, { "page": "me" }] }
            }))
            .unwrap();
            app.state.lock().unwrap().tabbar = config.tabBar.clone();
            *app.config.lock().unwrap() = config;
            let app = TestApp(Arc::new(app));
            app.bind_arc();
            Self {
                app,
                _webviews: Box::new(crate::headless_views()),
                _root: root,
            }
        }

        fn push(&self, path: &str) -> crate::page::PageInstance {
            let page = self.app.get_or_create_page(path);
            self.app.push_to_page_stack(&page).unwrap();
            page
        }
    }

    #[test]
    fn back_from_the_page_chosen_at_launch_does_not_open_home() {
        let f = BackFixture::new(true);
        f.app
            .launch_gate
            .launched(Some(r#"{"page":"onboarding"}"#.into()));
        let first = f
            .app
            .await_first_page(f.app.start_page(), false, false, None);
        let path = first.path.clone();
        f.app.state.lock().unwrap().presents = Some(first);
        f.app
            .clone()
            .opened_by_host(path, f.app.session_id(), PageNamedBy::Runtime);
        assert_eq!(
            f.app.handle_back_press(),
            LxAppUiEventResult::BackgroundHost
        );
        assert_eq!(f.app.peek_current_page_path().as_deref(), Some(ONBOARDING));
        assert_eq!(f.app.get_page_stack_size(), 1);
    }

    #[test]
    fn back_on_reset_root_to_non_initial_page_backgrounds_host() {
        let f = BackFixture::new(true);
        f.push(HOME);
        let root = f.app.relaunch(ONBOARDING).unwrap();
        assert_eq!(
            f.app.handle_back_press(),
            LxAppUiEventResult::BackgroundHost
        );
        assert_eq!(f.app.get_page_stack_size(), 1);
        assert_eq!(
            f.app.current_page().unwrap().instance_id(),
            root.instance_id()
        );
    }

    #[test]
    fn back_on_initial_route_root_backgrounds_host() {
        let f = BackFixture::new(true);
        let root = f.push(HOME);
        assert_eq!(
            f.app.handle_back_press(),
            LxAppUiEventResult::BackgroundHost
        );
        assert_eq!(f.app.get_page_stack_size(), 1);
        assert_eq!(
            f.app.current_page().unwrap().instance_id(),
            root.instance_id()
        );
    }

    #[test]
    fn back_on_runtime_opened_non_initial_root_goes_home() {
        let f = BackFixture::new(true);
        let first = f
            .app
            .await_first_page((ONBOARDING.into(), "id=42".into()), true, true, None);
        assert_back_goes_home(&f, first);
    }

    #[test]
    fn back_and_home_from_a_link_return_to_the_declared_tab() {
        for back in [true, false] {
            let f = BackFixture::new(true);
            crate::__private::declare_home_start(
                &f.app,
                &crate::LxAppStartupOptions::new(&format!("{OTHER}?from=start")).start_only(),
            );
            f.push(HOME);
            if back {
                assert_eq!(f.app.handle_back_press(), LxAppUiEventResult::Handled);
            } else {
                f.app.go_home().unwrap();
            }
            assert_eq!(f.app.get_page_stack_paths(), [OTHER]);
            let page = f.app.current_page().unwrap();
            assert_eq!(page.get_page_state().unwrap().query["from"], "start");
            assert_eq!(
                f.app.handle_back_press(),
                LxAppUiEventResult::BackgroundHost
            );
        }
    }

    #[test]
    fn back_from_the_answer_to_a_link_goes_home() {
        use crate::lxapp::launch::Answer;
        let f = BackFixture::new(true);
        let gate = &f.app.launch_gate;
        let number = gate.begin();
        let answer = Answer::Target(r#"{"page":"onboarding"}"#.into());
        gate.record(number, &answer, true);
        let first = f
            .app
            .await_first_page(f.app.start_page(), true, false, Some(number));
        assert_back_goes_home(&f, first);
    }

    fn assert_back_goes_home(f: &BackFixture, first: crate::lxapp::launch::FirstPage) {
        let path = first.path.clone();
        f.app.state.lock().unwrap().presents = Some(first);
        f.app
            .clone()
            .opened_by_host(path, f.app.session_id(), PageNamedBy::Runtime);
        assert_eq!(f.app.peek_current_page_path().as_deref(), Some(ONBOARDING));
        assert_eq!(f.app.handle_back_press(), LxAppUiEventResult::Handled);
        assert_eq!(f.app.peek_current_page_path().as_deref(), Some(HOME));
        assert_eq!(f.app.get_page_stack_size(), 1);
    }

    #[test]
    fn back_on_reset_root_with_back_handler_is_taken_by_handler() {
        let f = BackFixture::new(true);
        f.push(HOME);
        let root = f.app.relaunch(ONBOARDING).unwrap();

        root.set_leave_guard(LeaveGuard {
            held: true,
            back: false,
        });
        assert_eq!(
            f.app.handle_back_press(),
            LxAppUiEventResult::BackgroundHost
        );

        root.set_leave_guard(LeaveGuard {
            held: true,
            back: true,
        });
        assert_eq!(f.app.handle_back_press(), LxAppUiEventResult::Handled);
        assert_eq!(
            f.app.current_page().unwrap().instance_id(),
            root.instance_id()
        );
    }

    #[test]
    fn back_pops_pushed_page_above_reset_root_then_backgrounds_host() {
        let f = BackFixture::new(true);
        f.push(HOME);
        let root = f.app.relaunch(ONBOARDING).unwrap();
        let pushed = root
            .navigate_to_url(DETAIL, crate::page::NavigationType::Forward)
            .unwrap();
        assert_eq!(f.app.get_page_stack_size(), 2);
        assert_eq!(
            f.app.current_page().unwrap().instance_id(),
            pushed.instance_id()
        );

        assert_eq!(f.app.handle_back_press(), LxAppUiEventResult::Handled);
        assert_eq!(f.app.get_page_stack_size(), 1);
        assert_eq!(
            f.app.current_page().unwrap().instance_id(),
            root.instance_id()
        );

        assert_eq!(
            f.app.handle_back_press(),
            LxAppUiEventResult::BackgroundHost
        );
        assert_eq!(
            f.app.current_page().unwrap().instance_id(),
            root.instance_id()
        );
    }

    #[test]
    fn back_on_guest_reset_root_closes_without_backgrounding() {
        let f = BackFixture::new(false);
        f.push(HOME);
        f.app.relaunch(ONBOARDING).unwrap();
        assert_eq!(f.app.handle_back_press(), LxAppUiEventResult::Handled);
    }

    #[test]
    fn a_host_report_at_stack_shrink_sees_the_new_root_once() {
        use super::LxAppDelegate;
        use crate::lxapp::{
            ActivePluginFlow, LxAppSessionStatus, PluginFlowCarrier, PluginFlowResult,
        };
        use std::sync::OnceLock;
        use std::task::{Context, Wake, Waker};

        struct Host {
            app: Arc<LxApp>,
            seen: OnceLock<Vec<String>>,
        }

        impl Wake for Host {
            fn wake(self: Arc<Self>) {
                self.seen.set(self.app.get_page_stack()).unwrap();
                self.app
                    .clone()
                    .on_lxapp_opened(HOME.into(), self.app.session_id());
            }
        }

        for relaunch in [false, true] {
            let f = BackFixture::new(false);
            let app = &f.app;
            app.set_status(LxAppSessionStatus::Opened);
            let other = f.push(OTHER);
            other.set_reset_root(true);
            let home = app.get_or_create_page(HOME);

            // Settling a stack flow wakes its waiter synchronously. Report home
            // from that wake so the host runs at the exact point of the shrink.
            let (tx, mut rx) = tokio::sync::oneshot::channel();
            *app.active_plugin_flow.lock().unwrap() = Some(ActivePluginFlow {
                flow_id: 1,
                plugin_id: "com.example.checkout".into(),
                carrier: PluginFlowCarrier::Stack { base_stack_len: 1 },
                opening: false,
                settle_tx: Some(tx),
            });
            let host = Arc::new(Host {
                app: Arc::clone(app),
                seen: OnceLock::new(),
            });
            let waker = Waker::from(host.clone());
            assert!(
                std::pin::Pin::new(&mut rx)
                    .poll(&mut Context::from_waker(&waker))
                    .is_pending()
            );

            let root = if relaunch {
                app.relaunch(HOME).unwrap()
            } else {
                other
                    .navigate_to_url(HOME, crate::page::NavigationType::SwitchTab)
                    .unwrap()
            };
            assert_eq!(rx.try_recv().unwrap(), PluginFlowResult::Canceled);
            assert_eq!(app.get_page_stack(), [root.instance_id_string()]);
            assert_eq!(host.seen.get().unwrap(), &app.get_page_stack());
            assert_eq!(root.instance_id() != home.instance_id(), relaunch);
            assert_eq!(root.is_reset_root(), relaunch);
            assert!(!other.is_reset_root());
        }
    }

    #[test]
    fn a_late_first_page_and_a_duplicate_push_leave_the_stack_alone() {
        let f = BackFixture::new(false);
        let home = f.app.get_or_create_page(HOME);
        assert!(f.app.current_page().is_err());
        let other = f.app.get_or_create_page(OTHER);
        assert!(f.app.fill_empty_page_stack(&other, true));
        assert!(!f.app.fill_empty_page_stack(&home, false));
        f.push(DETAIL);
        assert!(f.app.push_to_page_stack(&other).is_err());
        let epoch = f
            .app
            .relaunch_epoch
            .load(std::sync::atomic::Ordering::SeqCst);
        assert!(f.app.replace_page_stack_top(&other, epoch).is_err());
        assert_eq!(f.app.get_page_stack_paths(), [OTHER, DETAIL]);
        let next = f.app.create_page_for_entry(DETAIL);
        f.app.push_to_page_stack(&next).unwrap();
        assert_eq!(f.app.get_page_stack_paths(), [OTHER, DETAIL, DETAIL]);
        assert!(other.is_reset_root());
    }

    #[test]
    fn back_goes_home_after_non_reset_navigation_replaces_reset_root() {
        let f = BackFixture::new(true);
        f.push(HOME);
        let root = f.app.relaunch(OTHER).unwrap();
        assert_eq!(
            f.app.handle_back_press(),
            LxAppUiEventResult::BackgroundHost
        );

        // Switching away and back reuses the tab instance, but as a tab switch rather than a reset.
        let home = root
            .navigate_to_url(HOME, crate::page::NavigationType::SwitchTab)
            .unwrap();
        home.navigate_to_url(OTHER, crate::page::NavigationType::SwitchTab)
            .unwrap();
        assert_eq!(f.app.handle_back_press(), LxAppUiEventResult::Handled);
        assert_eq!(f.app.peek_current_page_path().as_deref(), Some(HOME));
    }
}
