//! Pages of a plugin that native code opens over every lxapp: a sign-in, a payment confirmation.
//!
//! The home lxapp declares the plugin; which lxapp is in front makes no difference. The page runs
//! in home's Logic, as any other page of that plugin, and answers with `lx.plugin.close(value)`.

use super::{
    LogicLease, LxApp, LxAppSessionStatus, LxApps, NEXT_PLUGIN_FLOW_ID, PageQueryInput,
    PageSurfaceRequest, PageSurfaceTarget, PageTarget, PluginFlowResult, SurfaceKind,
    SurfacePosition,
};
use crate::page::PageVisit;
use lingxia_platform::traits::ui::WindowChrome;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// How long an open waits for an lxapp on screen and for home's Logic.
const HOME_READY_TIMEOUT: Duration = Duration::from_secs(15);
const HOME_READY_POLL: Duration = Duration::from_millis(25);
/// How long a failed open waits for the worker of the Logic that did not start.
const WORKER_BACK_TIMEOUT: Duration = Duration::from_secs(2);

/// Where [`open`] shows a plugin's page. All three lie over whatever lxapp is in front, which hears
/// no `onHide`: it is covered, not left.
///
/// On a phone, Back and the iPhone's edge swipe go to the page's `useBackHandler` first. What it does
/// not take closes a `Sheet` or a `Drawer`, after `useConfirmLeave`; over a `Cover`, Back sends the
/// app to the background, and the swipe does nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PluginPagePlacement {
    /// The whole window, on a desktop with its sidebar and title bar. The person cannot dismiss
    /// it; the page ends it (`lx.plugin.close`), or its opener. Opened before the launch screen
    /// lifts, it is the first thing the person sees.
    Cover,
    /// A bottom sheet, `height_ratio` of the window high. The person can dismiss it.
    Sheet { height_ratio: f64 },
    /// A full-height panel on the left edge, `width` points wide, at least 240. It is measured on
    /// the whole window and covers the sidebar too; an lxapp's own drawer stays in its area. A
    /// press beside it dismisses it, and so does Escape, unless the page uses it. For desktop
    /// windows; a phone or a tablet makes it narrower, so that 56 points beside it stay free.
    Drawer { width: f64 },
}

/// The page [`open`] shows.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginPageRequest {
    plugin_id: String,
    page: Option<String>,
    query: Option<String>,
}

impl PluginPageRequest {
    /// The first page of the plugin with this `lxPluginId`.
    pub fn new(plugin_id: impl Into<String>) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            page: None,
            query: None,
        }
    }

    /// Another page of the plugin, by its name in `lxplugin.json`.
    pub fn page(mut self, name: impl Into<String>) -> Self {
        self.page = Some(name.into());
        self
    }

    /// What the page's `onLoad` receives, with its JSON types, as `params` of `lx.plugin.open` are:
    /// a struct or a map. `E_INVALID_ARG` for anything else, or too much of it (8 KiB).
    pub fn params(mut self, params: &impl serde::Serialize) -> Result<Self, lingxia_error::Error> {
        let params = serde_json::to_value(params)
            .map_err(|error| lingxia_error::Error::invalid_arg(format!("page params: {error}")))?;
        let query = crate::append_page_query(String::new(), &params)
            .map_err(lingxia_error::Error::invalid_arg)?;
        self.query = query.strip_prefix('?').map(str::to_string);
        Ok(self)
    }
}

/// How an open page ended, in the words of `lx.plugin.open`.
#[derive(Debug, Clone, PartialEq)]
pub enum PluginPageResult {
    /// The page finished with `lx.plugin.close(value)`.
    Ok(serde_json::Value),
    /// It was open and ended without a value: the person dismissed it, the page called
    /// `lx.plugin.close()`, or its window or the home lxapp closed. A page that could not be opened
    /// is an error of [`open`] instead.
    Canceled,
}

impl From<PluginFlowResult> for PluginPageResult {
    fn from(result: PluginFlowResult) -> Self {
        match result {
            // `lx.plugin.close` took only what parses.
            PluginFlowResult::Ok(json) => {
                serde_json::from_str(&json).map_or(Self::Canceled, Self::Ok)
            }
            PluginFlowResult::Canceled => Self::Canceled,
        }
    }
}

pub(crate) struct NativePluginFlow {
    pub flow_id: u64,
    pub surface_id: Option<String>,
    pub page_instance_id: Option<String>,
    pub cover: bool,
    pub settle_tx: Option<oneshot::Sender<PluginFlowResult>>,
}

/// Ends its flow when it goes: with the page native code holds, or with an open that was given up.
struct FlowHold {
    app: Arc<LxApp>,
    plugin_id: String,
    flow_id: u64,
    /// Keeps the Logic of a home that is not open; it goes after the flow ended.
    _logic: Option<LogicLease>,
}

/// Home's Logic, launched for a page while home is not open.
struct UnopenedHome {
    logic: LogicLease,
    launching: NativeOpen,
}

/// Has home served from before its `onLaunch` until the page's flow, which does so itself, began.
struct NativeOpen(Arc<LxApp>);

impl NativeOpen {
    fn begin(home: &Arc<LxApp>) -> Self {
        home.native_plugin_opens.fetch_add(1, Ordering::SeqCst);
        Self(home.clone())
    }
}

impl Drop for NativeOpen {
    fn drop(&mut self) {
        self.0.native_plugin_opens.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Drop for FlowHold {
    fn drop(&mut self) {
        self.app
            .end_native_plugin_flow(&self.plugin_id, self.flow_id, PluginFlowResult::Canceled);
    }
}

/// An open page of a plugin. Dropping it closes the page.
#[must_use = "dropping it closes the page"]
pub struct PluginPage {
    flow: FlowHold,
    page_instance_id: String,
    page: PageVisit,
    settled: oneshot::Receiver<PluginFlowResult>,
}

impl PluginPage {
    /// The page, to give it something of native code's, such as a web document. Good for as long
    /// as the page is open, over a restart of the home lxapp's Logic too.
    pub fn page(&self) -> PageVisit {
        self.page.clone()
    }

    /// How the page ended. Dropping the future loses nothing: ask again.
    ///
    /// A page whose View fails once it is open has not ended: it shows the failure with a way to
    /// try again, and this goes on waiting until the page finishes or the person dismisses it.
    pub async fn wait(&mut self) -> PluginPageResult {
        (&mut self.settled)
            .await
            .unwrap_or(PluginFlowResult::Canceled)
            .into()
    }

    /// Closes the page, as dropping it does. The plugin is not told why: a page closed after native
    /// code finished what it was for looks canceled to it.
    pub fn close(self) {}

    #[doc(hidden)]
    pub fn host(&self) -> &Arc<LxApp> {
        &self.flow.app
    }

    #[doc(hidden)]
    pub fn page_instance_id(&self) -> &str {
        &self.page_instance_id
    }
}

/// Opens a page of a plugin the home lxapp declares, over whatever is in front, and answers once
/// the page is there. One page per plugin at a time.
///
/// It waits for what it needs, so it may be called during launch: 15 s for the first lxapp on screen,
/// and for the plugin's download when the device does not have it yet. Where a link or a notification
/// started the app in another lxapp, home's `onLaunch` runs behind the page and home itself opens
/// only when the person goes there. That `onLaunch` finishes first, so it must not wait for the page.
/// Dropping the future, as a time limit does, closes a page that is on its way.
///
/// An error means that the page never opened. Worth another try:
///
/// - `E_INVALID_STATE`: the home lxapp or its Logic was not there in time, or a page of this plugin is open
/// - `E_QUOTA`: as many lxapps run as may, and home needs a place; free once one is closed
/// - `E_NETWORK`: the plugin could not be downloaded
/// - `E_INTERNAL`: the page or its View could not be made
///
/// `E_ABORT` is a [`Canceled`](PluginPageResult::Canceled) that came early: the page was closed
/// while it opened, as a person dismisses a sheet. Another try does not help with `E_NOT_FOUND`,
/// the home lxapp declares no such plugin or the plugin has no such page, and `E_NOT_SUPPORTED`,
/// this host has no home lxapp.
pub async fn open(
    request: PluginPageRequest,
    placement: PluginPagePlacement,
) -> Result<PluginPage, lingxia_error::Error> {
    let home_id = lingxia_host_config::home_app_id()
        .ok_or_else(|| lingxia_error::Error::not_supported("the host has no home lxapp"))?;
    let opening = (placement == PluginPagePlacement::Cover).then(crate::page::OpeningCover::begin);
    let (app, unopened) = home_for_page(home_id).await?;
    let page = app
        .open_native_plugin_page(request, placement, unopened)
        .await?;
    if let Some(opening) = opening {
        opening.opened();
    }
    Ok(page)
}

/// Ends the open page of `plugin_id`, as its opener dropping it would; `false` when none is open.
#[doc(hidden)]
pub fn close(plugin_id: &str) -> bool {
    lingxia_host_config::home_app_id()
        .and_then(super::try_get)
        .is_some_and(|app| app.close_native_plugin_flow(plugin_id, PluginFlowResult::Canceled))
}

/// Ends every open page as [`close`] does each; answers how many were open.
#[doc(hidden)]
pub fn close_all() -> usize {
    let Some(app) = lingxia_host_config::home_app_id().and_then(super::try_get) else {
        return 0;
    };
    let ids: Vec<String> = app
        .native_plugin_flows
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .keys()
        .cloned()
        .collect();
    ids.iter()
        .filter(|id| app.close_native_plugin_flow(id, PluginFlowResult::Canceled))
        .count()
}

/// The native plugin page in front: the most recently opened one whose page is mounted. It is
/// modal over the whole window, so it is what the user sees, whichever lxapp is current.
#[doc(hidden)]
pub fn front() -> Option<(Arc<LxApp>, String)> {
    let app = lingxia_host_config::home_app_id().and_then(super::try_get)?;
    let page = app.front_native_plugin_page()?;
    Some((app, page))
}

/// Home once an lxapp is on screen: open, when it is home that came up; else with its Logic alone.
async fn home_for_page(
    home_id: &str,
) -> Result<(Arc<LxApp>, Option<UnopenedHome>), lingxia_error::Error> {
    let deadline = Instant::now() + HOME_READY_TIMEOUT;
    let late = |what: &str| {
        lingxia_error::Error::invalid_state(format!("home lxapp '{home_id}' {what} in time"))
    };
    loop {
        let home = super::try_get(home_id);
        if let Some(app) = &home
            && app.is_opened()
            && app.get_page_stack_size() > 0
        {
            return Ok((app.clone(), None));
        }
        let closed = home.is_none_or(|app| app.status() == LxAppSessionStatus::Closed);
        if closed
            && let Some(manager) = super::get_lxapps_manager()
            && manager.shows_another_than(home_id)
        {
            let left = deadline.saturating_duration_since(Instant::now());
            return match tokio::time::timeout(left, manager.launch_home_unopened(home_id)).await {
                Ok(launched) => launched.map(|(app, unopened)| (app, Some(unopened))),
                Err(_) => Err(late("did not finish `onLaunch`")),
            };
        }
        if Instant::now() >= deadline {
            return Err(late("did not open"));
        }
        tokio::time::sleep(HOME_READY_POLL).await;
    }
}

impl LxApps {
    /// Another lxapp than home is the current one, with a page.
    fn shows_another_than(&self, home_id: &str) -> bool {
        self.peek_lxapp_stack()
            .filter(|front| front != home_id)
            .and_then(|front| self.lxapps.get(&front).map(|app| app.value().clone()))
            .is_some_and(|app| app.is_opened() && app.get_page_stack_size() > 0)
    }

    /// Runs home's Logic up to a settled `App.onLaunch` and opens no page of it. A Logic that has
    /// launched already is used as it is.
    async fn launch_home_unopened(
        &self,
        home_id: &str,
    ) -> Result<(Arc<LxApp>, UnopenedHome), lingxia_error::Error> {
        let app =
            self.ensure_lxapp_for_native_control(home_id.to_string(), crate::default_channel())?;
        app.make_room_for_logic(None);
        // Before `onLaunch` goes out: it runs once, and calls what it calls in a home that opens.
        let launching = NativeOpen::begin(&app);
        let logic = self.with_session_transition(home_id, || {
            app.start_logic_without_page()?;
            let context = app.logic_context.load(Ordering::SeqCst);
            Ok::<_, lingxia_error::Error>(LogicLease::bind(&Arc::downgrade(&app), context))
        })?;
        logic.launch_settled(&app).await;
        if !logic.is_live() {
            drop(logic);
            self.clear_failed_home_launch(&app).await;
            return Err(home_logic_ended());
        }
        Ok((app, UnopenedHome { logic, launching }))
    }

    /// Frees the worker a Logic that failed to start left behind, so that the next open starts it
    /// anew. Home itself stays: an open of it, or a Logic started since, is left alone.
    async fn clear_failed_home_launch(&self, app: &Arc<LxApp>) {
        let ended = self.with_session_transition(&app.appid, || {
            let _open = app.lock_presentation();
            if app.status() != LxAppSessionStatus::Closed
                || app.session.is_cancelled()
                || app.logic_context.load(Ordering::SeqCst) != 0
            {
                return Ok(None);
            }
            let ended = app.executor.terminate_app_svc(app.clone())?;
            app.forget_launch();
            Ok::<_, lingxia_error::Error>(Some(ended))
        });
        if let Ok(Some(ended)) = ended {
            // The worker is free again before the open reports its failure.
            let _ = tokio::time::timeout(WORKER_BACK_TIMEOUT, ended.wait()).await;
        }
    }
}

fn home_logic_ended() -> lingxia_error::Error {
    lingxia_error::Error::invalid_state("home Logic is not running")
}

impl LxApp {
    async fn open_native_plugin_page(
        self: Arc<Self>,
        request: PluginPageRequest,
        placement: PluginPagePlacement,
        unopened: Option<UnopenedHome>,
    ) -> Result<PluginPage, lingxia_error::Error> {
        let plugin_id = request.plugin_id.trim().to_string();
        let plugins = self.config().plugins.clone();
        let Some(decl) = plugins.values().find(|it| it.lx_plugin_id == plugin_id) else {
            let declared: Vec<String> = plugins.into_values().map(|it| it.lx_plugin_id).collect();
            return Err(lingxia_error::Error::not_found(format!(
                "home lxapp '{}' declares no plugin '{plugin_id}' (declared: {})",
                self.appid,
                list_or_none(&declared)
            )));
        };
        // Boxed: the install's state is large.
        Box::pin(crate::plugin::ensure_plugin_installed_for_lxapp(
            &self, &plugin_id, decl,
        ))
        .await?;
        let rel_path = self.native_plugin_page_path(&plugin_id, request.page.as_deref())?;
        let base_path = crate::plugin::build_plugin_page_path(&plugin_id, &rel_path);
        let query = request.query;
        let target_url = match &query {
            Some(query) => format!("{base_path}?{query}"),
            None => base_path.clone(),
        };
        self.ensure_page_exists(&target_url)?;

        let cover = placement == PluginPagePlacement::Cover;
        let (flow_id, settled) = self.begin_native_plugin_flow(&plugin_id, cover)?;
        let logic = unopened.map(|home| {
            drop(home.launching);
            home.logic
        });
        let flow = FlowHold {
            app: self.clone(),
            plugin_id: plugin_id.clone(),
            flow_id,
            _logic: logic,
        };
        let surface_id = format!("native-plugin:{plugin_id}:{flow_id}");
        let surface_request = self.native_surface_request(surface_id, base_path, query, placement);
        let chrome = native_chrome(placement);

        let (mounted_tx, mounted_rx) = oneshot::channel();
        let job_app = self.clone();
        let started = self.ensure_app_service_running().and_then(|()| {
            self.run_in_logic(Box::new(move |ctx: rong::JSContext| {
                std::mem::drop(rong::spawn_local(async move {
                    let mounted = job_app
                        .mount_native_plugin_surface(&ctx, flow_id, surface_request, chrome)
                        .await;
                    let _ = mounted_tx.send(mounted);
                }));
            }))
        });
        started?;
        let page_instance_id = mounted_rx
            .await
            .unwrap_or_else(|_| Err(home_logic_ended()))?;
        let page = self
            .get_page_by_instance_id_str(&page_instance_id)
            .map(|page| page.visit())
            .ok_or_else(closed_while_opening)?;
        Ok(PluginPage {
            flow,
            page_instance_id,
            page,
            settled,
        })
    }

    pub(super) fn native_plugin_page_path(
        &self,
        plugin_id: &str,
        page: Option<&str>,
    ) -> Result<String, lingxia_error::Error> {
        let not_found = || {
            let pages: Vec<String> = self
                .locked_plugin(plugin_id)
                .map(|locked| {
                    locked
                        .manifest
                        .pages
                        .iter()
                        .map(|entry| entry.name.clone())
                        .collect()
                })
                .unwrap_or_default();
            lingxia_error::Error::not_found(match page {
                Some(page) => format!(
                    "plugin '{plugin_id}' has no page '{page}' (pages: {})",
                    list_or_none(&pages)
                ),
                None => format!("plugin '{plugin_id}' has no pages"),
            })
        };
        match page.map(str::trim).filter(|page| !page.is_empty()) {
            Some(page) => self
                .find_plugin_page_path_by_name(plugin_id, page)
                .or_else(|| self.find_plugin_page_path(plugin_id, page))
                .ok_or_else(not_found),
            None => self
                .locked_plugin(plugin_id)
                .and_then(|locked| {
                    locked
                        .manifest
                        .pages
                        .first()
                        .map(|entry| entry.path.clone())
                })
                .ok_or_else(not_found),
        }
    }

    pub(super) fn native_surface_request(
        &self,
        surface_id: String,
        base_path: String,
        query: Option<String>,
        placement: PluginPagePlacement,
    ) -> PageSurfaceRequest {
        let request = PageSurfaceRequest::new(
            surface_id,
            PageSurfaceTarget::Page(PageTarget::Path(base_path)),
        )
        .query(query.map(PageQueryInput::Raw));
        match placement {
            PluginPagePlacement::Cover => request
                .kind(SurfaceKind::Overlay)
                .role(lingxia_surface::Role::Float)
                .width_ratio(1.0)
                .height_ratio(1.0)
                .position(SurfacePosition::Center)
                .interaction(lingxia_surface::SurfaceInteraction {
                    close_button: false,
                    dismiss: lingxia_surface::FloatDismiss::Manual,
                    modal: true,
                }),
            PluginPagePlacement::Sheet { height_ratio } => request.sheet(height_ratio),
            PluginPagePlacement::Drawer { width } => request.drawer(self.drawer_width(width)),
        }
    }

    /// Runs on home's Logic thread: present the surface, then create and mount the isolated
    /// page's service the way a `lx.plugin.open` float does. Answers the page's instance id.
    async fn mount_native_plugin_surface(
        self: &Arc<Self>,
        ctx: &rong::JSContext,
        flow_id: u64,
        request: PageSurfaceRequest,
        chrome: WindowChrome,
    ) -> Result<String, lingxia_error::Error> {
        let waits = |flow: &NativePluginFlow| flow.flow_id == flow_id;
        if !self.any_native_plugin_flow(waits) {
            return Err(closed_while_opening());
        }
        let opened = self.open_host_page_surface(request, chrome)?;
        let surface_id = opened.id.clone();
        let page = opened
            .page_instance_id
            .as_deref()
            .and_then(|id| self.get_page_by_instance_id_str(id));
        let failed = |message: String| {
            let broken = page.as_ref().is_some_and(|page| page.failed_to_set_up());
            let error = match self.has_surface(&surface_id) || broken {
                true => lingxia_error::Error::internal(message),
                false => closed_while_opening(),
            };
            let _ = self.close_surface(&surface_id, "failed");
            error
        };
        let Some(page_instance_id) = opened.page_instance_id.clone() else {
            return Err(failed(format!(
                "native plugin surface has no page instance: {surface_id}"
            )));
        };
        // Bound before the page can render, so its first frame is what lifts the launch face.
        match self.attach_native_plugin_surface(flow_id, &surface_id, &page_instance_id) {
            Some(true) => {
                crate::page::bind_launch_cover(&page_instance_id);
                // Its opener may have given up meanwhile, on another thread.
                if !self.is_native_plugin_cover(&surface_id) {
                    crate::page::release_launch_cover(&page_instance_id);
                }
            }
            Some(false) => {}
            None => {
                let _ = self.close_surface(&surface_id, "programmatic");
                return Err(closed_while_opening());
            }
        }
        let page_path = opened
            .page_path
            .clone()
            .or_else(|| {
                self.get_page_by_instance_id_str(&page_instance_id)
                    .map(|page| page.path())
            })
            .ok_or_else(|| {
                failed(format!(
                    "native plugin page instance has no path: {page_instance_id}"
                ))
            })?;
        if let Err(error) = self
            .prepare_isolated_page_svc(ctx, &page_path, &page_instance_id)
            .await
        {
            return Err(failed(format!(
                "Failed to prepare native plugin page: {error}"
            )));
        }
        #[cfg(target_os = "windows")]
        let _ =
            super::notify_page_instance_by_id(&page_instance_id, super::PageInstanceEvent::Visible);
        if let Err(error) = self
            .get_page_in_ctx_by_instance_id(ctx, &page_instance_id)
            .await
        {
            return Err(failed(format!(
                "Failed to mount native plugin page: {error}"
            )));
        }
        #[cfg(target_os = "windows")]
        let _ =
            super::notify_page_instance_by_id(&page_instance_id, super::PageInstanceEvent::Visible);
        if !self.has_surface(&surface_id) {
            // Dismissed while its page was mounting.
            self.settle_native_plugin_flow_by_surface(&surface_id);
        }
        Ok(page_instance_id)
    }

    pub(crate) fn begin_native_plugin_flow(
        &self,
        plugin_id: &str,
        cover: bool,
    ) -> Result<(u64, oneshot::Receiver<PluginFlowResult>), lingxia_error::Error> {
        let mut flows = self
            .native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if flows.contains_key(plugin_id) {
            return Err(lingxia_error::Error::invalid_state(format!(
                "a native page of plugin '{plugin_id}' is already open"
            )));
        }
        let flow_id = NEXT_PLUGIN_FLOW_ID.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        flows.insert(
            plugin_id.to_string(),
            NativePluginFlow {
                flow_id,
                surface_id: None,
                page_instance_id: None,
                cover,
                settle_tx: Some(tx),
            },
        );
        Ok((flow_id, rx))
    }

    /// Records the presented surface and answers whether the flow is a cover; `None` when it
    /// ended before its surface was there.
    pub(super) fn attach_native_plugin_surface(
        &self,
        flow_id: u64,
        surface_id: &str,
        page_instance_id: &str,
    ) -> Option<bool> {
        let mut flows = self
            .native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let flow = flows.values_mut().find(|flow| flow.flow_id == flow_id)?;
        flow.surface_id = Some(surface_id.to_string());
        flow.page_instance_id = Some(page_instance_id.to_string());
        Some(flow.cover)
    }

    /// Whether `surface_id` is a cover, which only its page or its opener ends.
    pub(crate) fn is_native_plugin_cover(&self, surface_id: &str) -> bool {
        self.any_native_plugin_flow(|flow| {
            flow.cover && flow.surface_id.as_deref() == Some(surface_id)
        })
    }

    /// This is home, not open itself, and its live Logic runs for a plugin page of native code's:
    /// one that is being opened, or that has not ended. Only then does a closed home serve a page
    /// or a call: see the trusted control plane.
    pub(crate) fn serves_native_plugin_page_unopened(&self) -> bool {
        self.is_home_lxapp
            && matches!(
                self.status(),
                LxAppSessionStatus::Closed | LxAppSessionStatus::Opening
            )
            && self.logic_is(self.logic_context.load(Ordering::SeqCst))
            // In this order: an open lets go of its count after its flow began.
            && (self.native_plugin_opens.load(Ordering::SeqCst) > 0
                || self.has_native_plugin_flow())
    }

    /// The same, once that page may show. Home's `onLaunch` runs before, and puts nothing of its
    /// own over an lxapp the person did not leave.
    pub(crate) fn shows_native_plugin_page_unopened(&self) -> bool {
        self.has_native_plugin_flow() && self.serves_native_plugin_page_unopened()
    }

    fn has_native_plugin_flow(&self) -> bool {
        self.any_native_plugin_flow(|_| true)
    }

    /// The most recently opened page of native code's that is mounted.
    pub(crate) fn front_native_plugin_page(&self) -> Option<String> {
        self.native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|flow| flow.surface_id.is_some())
            .max_by_key(|flow| flow.flow_id)
            .and_then(|flow| flow.page_instance_id.clone())
    }

    fn any_native_plugin_flow(&self, is: impl Fn(&NativePluginFlow) -> bool) -> bool {
        self.native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .any(is)
    }

    /// Ends the flow (if it is still `flow_id`), settles its waiter and closes its page.
    pub(crate) fn end_native_plugin_flow(
        &self,
        plugin_id: &str,
        flow_id: u64,
        result: PluginFlowResult,
    ) {
        let taken = {
            let mut flows = self
                .native_plugin_flows
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if flows.get(plugin_id).is_some_and(|f| f.flow_id == flow_id) {
                flows.remove(plugin_id)
            } else {
                None
            }
        };
        if let Some(flow) = taken {
            self.finish_native_plugin_flow(flow, result, true);
        }
    }

    /// The native flow of `plugin_id` and whether its page is up.
    pub(super) fn native_plugin_flow(&self, plugin_id: &str) -> Option<(u64, bool)> {
        self.native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(plugin_id)
            .map(|flow| (flow.flow_id, flow.surface_id.is_some()))
    }

    fn close_native_plugin_flow(&self, plugin_id: &str, result: PluginFlowResult) -> bool {
        let taken = self
            .native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(plugin_id);
        match taken {
            Some(flow) => {
                self.finish_native_plugin_flow(flow, result, true);
                true
            }
            None => false,
        }
    }

    /// The flow's surface closed by any path: the user, eviction, the host.
    pub(crate) fn settle_native_plugin_flow_by_surface(&self, surface_id: &str) {
        let taken = {
            let mut flows = self
                .native_plugin_flows
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let plugin_id = flows
                .iter()
                .find(|(_, flow)| flow.surface_id.as_deref() == Some(surface_id))
                .map(|(plugin_id, _)| plugin_id.clone());
            plugin_id.and_then(|plugin_id| flows.remove(&plugin_id))
        };
        if let Some(flow) = taken {
            self.finish_native_plugin_flow(flow, PluginFlowResult::Canceled, false);
        }
    }

    fn finish_native_plugin_flow(
        &self,
        mut flow: NativePluginFlow,
        result: PluginFlowResult,
        close_surface: bool,
    ) {
        if let Some(tx) = flow.settle_tx.take() {
            let _ = tx.send(result);
        }
        if flow.cover
            && let Some(page_instance_id) = flow.page_instance_id.as_deref()
        {
            crate::page::release_launch_cover(page_instance_id);
        }
        if close_surface && let Some(surface_id) = flow.surface_id.as_deref() {
            let _ = self.close_surface(surface_id, "programmatic");
        }
    }
}

fn closed_while_opening() -> lingxia_error::Error {
    lingxia_error::Error::new(
        lingxia_error::code::ABORT,
        "the page was closed while it opened",
    )
}

fn list_or_none(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

/// `Full` lies over a desktop host's sidebar and title bar too, which stay usable under a sheet.
pub(super) fn native_chrome(placement: PluginPagePlacement) -> WindowChrome {
    match placement {
        PluginPagePlacement::Cover | PluginPagePlacement::Drawer { .. } => WindowChrome::Full,
        PluginPagePlacement::Sheet { .. } => WindowChrome::System,
    }
}
