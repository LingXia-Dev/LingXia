//! Pages of a plugin that native code opens over every lxapp: a sign-in, a payment confirmation.
//!
//! The home lxapp declares the plugin; which lxapp is in front makes no difference. The page runs
//! in home's Logic, as any other page of that plugin, and answers with `lx.plugin.close(value)`.
//! A development host may register another owner for one plugin, see [`register_plugin`]; below,
//! "owner" is that lxapp, else home.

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
use tokio::sync::{oneshot, watch};

#[cfg(feature = "dev")]
pub(super) struct Owner {
    pub(super) appid: String,
    pub(super) plugin: super::config::LxPlugin,
    pub(super) trusted_public_keys: Vec<String>,
    home_declares: std::sync::OnceLock<bool>,
}

#[cfg(feature = "dev")]
pub(super) static OWNER: std::sync::OnceLock<Option<Owner>> = std::sync::OnceLock::new();

/// Whether `lxapp.json` could declare the plugin `plugin_id` with the range `version`.
#[cfg(feature = "dev")]
#[doc(hidden)]
pub fn is_declarable(plugin_id: &str, version: &str) -> bool {
    let plugin = super::config::LxPlugin {
        lx_plugin_id: plugin_id.into(),
        version: version.into(),
    };
    super::config::is_safe_plugin_component(plugin_id) && plugin.version_req().is_ok()
}

/// Has the runtime own the pages of the plugin `plugin_id` instead of home, through an lxapp that is
/// never shown and declares only this plugin. Once, before any lxapp is created; a home that declares
/// the plugin itself wins. On the prod service the plugin installs only when signed for one of
/// `trusted_public_keys` (two at most), also in a dev build; without a key it does not install
/// there. The dev service needs no signature. What other lxapps install follows the host's keys.
#[cfg(feature = "dev")]
#[doc(hidden)]
pub fn register_plugin(
    plugin_id: &str,
    version: &str,
    trusted_public_keys: &[String],
) -> Result<(), lingxia_error::Error> {
    if !super::config::is_safe_plugin_component(plugin_id.trim()) {
        return Err(lingxia_error::Error::invalid_arg("invalid plugin id"));
    }
    let plugin = super::config::LxPlugin {
        lx_plugin_id: plugin_id.trim().to_string(),
        version: version.trim().to_string(),
    };
    plugin
        .version_req()
        .map_err(|e| lingxia_error::Error::invalid_arg(e.to_string()))?;
    lingxia_update::verify_trusted_keys(trusted_public_keys)
        .map_err(|e| lingxia_error::Error::invalid_arg(e.to_string()))?;
    if lingxia_host_config::home_app_id() == Some(super::PLUGIN_OWNER_APP_ID) {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "lxapp id '{}' is reserved for the plugin's owner",
            super::PLUGIN_OWNER_APP_ID
        )));
    }
    OWNER
        .set(Some(Owner {
            appid: super::PLUGIN_OWNER_APP_ID.to_string(),
            plugin,
            trusted_public_keys: trusted_public_keys.to_vec(),
            home_declares: Default::default(),
        }))
        .map_err(|_| {
            lingxia_error::Error::invalid_state(
                "register the plugin once, before creating any lxapp",
            )
        })
}

#[cfg(feature = "dev")]
pub(super) fn resolve_owner(home: &LxApp) {
    if let Some(Some(owner)) = OWNER.get() {
        owner
            .home_declares
            .get_or_init(|| home.is_plugin_id_declared(&owner.plugin.lx_plugin_id));
    }
}

/// The registered plugin as [`prepare_registered_plugin`] found it.
#[cfg(feature = "dev")]
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredPlugin {
    /// What runs in this session.
    pub version: String,
    /// Home declares the plugin itself, so it is home's copy, under home's range.
    pub declared_by_home: bool,
}

/// Installs the registered plugin unless it is there, once the home lxapp's files are. A newer
/// version than the one that is there comes down behind this and runs from the next start on.
#[cfg(feature = "dev")]
#[doc(hidden)]
pub async fn prepare_registered_plugin() -> Result<RegisteredPlugin, lingxia_error::Error> {
    let (Some(Some(registered)), Some(manager)) = (OWNER.get(), super::get_lxapps_manager()) else {
        return Err(lingxia_error::Error::invalid_state(
            "no plugin is registered, or the runtime has not started",
        ));
    };
    // The host opens home by itself; asking before would open its files too early.
    let deadline = Instant::now() + OWNER_READY_TIMEOUT;
    while registered.home_declares.get().is_none()
        && lingxia_host_config::home_app_id().is_some()
        && Instant::now() < deadline
    {
        tokio::time::sleep(OWNER_READY_POLL).await;
    }
    let declared_by_home = registered.home_declares(&manager)?;
    let app = match lingxia_host_config::home_app_id() {
        Some(home) if declared_by_home => {
            manager.ensure_lxapp_for_native_control(home.into(), crate::default_channel())?
        }
        _ => manager.with_builtin_lxapp(&registered.appid, |app| app)?,
    };
    let plugin_id = registered.plugin.lx_plugin_id.as_str();
    let plugins = app.config().plugins.clone();
    let decl = plugins
        .values()
        .find(|decl| decl.lx_plugin_id == plugin_id)
        .ok_or_else(|| {
            lingxia_error::Error::not_found(format!("no lxapp declares the plugin {plugin_id}"))
        })?;
    let present = app.locked_plugin(plugin_id).is_some();
    let plugin = Box::pin(crate::plugin::ensure_plugin_installed_for_lxapp(
        &app, plugin_id, decl,
    ))
    .await?;
    // Home's own update check covers home's plugins.
    if present && !declared_by_home {
        std::mem::drop(crate::executor::spawn(async move {
            crate::plugin::stage_registered_plugin_update(&app).await;
        }));
    }
    Ok(RegisteredPlugin {
        version: plugin.manifest.version.clone(),
        declared_by_home,
    })
}

#[cfg(feature = "dev")]
impl Owner {
    /// Loads home's manifest when nothing has yet.
    fn home_declares(&self, manager: &LxApps) -> Result<bool, lingxia_error::Error> {
        if self.home_declares.get().is_none()
            && let Some(home) = lingxia_host_config::home_app_id()
        {
            manager.ensure_lxapp_for_native_control(home.into(), crate::default_channel())?;
        }
        Ok(*self.home_declares.get_or_init(|| false))
    }
}

/// The lxapp whose Logic hosts the native pages of `plugin_id`: home, or for the one plugin that a
/// development host registered and home does not declare, that host's own lxapp.
#[doc(hidden)]
pub fn owner_app_id(plugin_id: &str) -> Option<String> {
    #[cfg(feature = "dev")]
    if let Some(Some(owner)) = OWNER.get()
        && owner.plugin.lx_plugin_id == plugin_id.trim()
        && owner.home_declares.get() != Some(&true)
    {
        return Some(owner.appid.clone());
    }
    let _ = plugin_id;
    lingxia_host_config::home_app_id().map(str::to_string)
}

/// Every live lxapp that can host a native plugin page.
fn live_owners() -> impl Iterator<Item = Arc<LxApp>> {
    [
        lingxia_host_config::home_app_id(),
        super::registered_plugin_owner_id(),
    ]
    .into_iter()
    .flatten()
    .filter_map(super::try_get)
}

/// Whether `appid` is the owner a development host registered. Development tools leave it alone: it
/// is no part of the project, and what its plugin sends is not theirs to answer or show.
#[doc(hidden)]
pub fn is_registered_owner(appid: &str) -> bool {
    super::is_registered_owner(appid)
}

/// How long an open waits for an lxapp on screen and for the owner's Logic.
const OWNER_READY_TIMEOUT: Duration = Duration::from_secs(15);
const OWNER_READY_POLL: Duration = Duration::from_millis(25);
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
    lifetime: watch::Sender<()>,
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
    /// Keeps the Logic of an owner that is not open; it goes after the flow ended.
    _logic: Option<LogicLease>,
}

/// The same lifetime covers the owner's launch, installation and the mounted page.
struct NativeOpen {
    app: Arc<LxApp>,
    pending: Option<String>,
    logic: Option<LogicLease>,
}

impl NativeOpen {
    fn begin(app: Arc<LxApp>, plugin_id: &str) -> Result<Self, lingxia_error::Error> {
        let plugin_id = plugin_id.trim().to_string();
        let mut opens = app
            .native_plugin_opens
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if opens.contains_key(&plugin_id) || app.native_plugin_flow(&plugin_id).is_some() {
            return Err(already_open(&plugin_id));
        }
        opens.insert(plugin_id.clone(), watch::Sender::new(()));
        drop(opens);
        Ok(Self {
            app,
            pending: Some(plugin_id),
            logic: None,
        })
    }

    fn start_flow(mut self, cover: bool) -> (u64, oneshot::Receiver<PluginFlowResult>) {
        // Hold the opens lock through the handoff so a call sees one continuous lifetime.
        let mut opens = self
            .app
            .native_plugin_opens
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let plugin_id = self.pending.take().unwrap();
        let lifetime = opens.remove(&plugin_id).unwrap();
        let flow_id = NEXT_PLUGIN_FLOW_ID.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.app
            .native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                plugin_id,
                NativePluginFlow {
                    lifetime,
                    flow_id,
                    surface_id: None,
                    page_instance_id: None,
                    cover,
                    settle_tx: Some(tx),
                },
            );
        (flow_id, rx)
    }
}

impl Drop for NativeOpen {
    fn drop(&mut self) {
        if let Some(id) = &self.pending {
            self.app
                .native_plugin_opens
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(id);
        }
    }
}

fn already_open(plugin_id: &str) -> lingxia_error::Error {
    lingxia_error::Error::invalid_state(format!(
        "a native page of plugin '{plugin_id}' is already open or opening"
    ))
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
    /// The page, to give it something of native code's, such as a web flow. Good for as long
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
/// the page is there. One page per plugin at a time. Until the page ends, the plugin may change the
/// product's language.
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
/// the home lxapp declares no such plugin, the plugin has no such page, or the server has no version
/// of it in the declared range; `E_NOT_SUPPORTED`, this host has no home lxapp, or with the reason
/// `hostUpgradeRequired` the plugin needs a newer LingXia; and `E_INVALID_DATA`, the plugin's
/// signature did not hold.
pub async fn open(
    request: PluginPageRequest,
    placement: PluginPagePlacement,
) -> Result<PluginPage, lingxia_error::Error> {
    let opening = (placement == PluginPagePlacement::Cover).then(crate::page::OpeningCover::begin);
    let owner = owner_for_page(&request.plugin_id).await?;
    let page = owner
        .app
        .clone()
        .open_native_plugin_page(request, placement, owner)
        .await?;
    if let Some(opening) = opening {
        opening.opened();
    }
    Ok(page)
}

/// Ends the open page of `plugin_id`, as its opener dropping it would; `false` when none is open.
#[doc(hidden)]
pub fn close(plugin_id: &str) -> bool {
    owner_app_id(plugin_id)
        .as_deref()
        .and_then(super::try_get)
        .is_some_and(|app| app.close_native_plugin_flow(plugin_id, PluginFlowResult::Canceled))
}

/// Ends every open page as [`close`] does each; answers how many were open.
#[doc(hidden)]
pub fn close_all() -> usize {
    live_owners()
        .map(|app| {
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
        })
        .sum()
}

/// The lxapps with a native plugin page open.
#[doc(hidden)]
pub fn open_owners() -> Vec<String> {
    live_owners()
        .filter(|app| app.has_native_plugin_flow())
        .map(|app| app.appid.clone())
        .collect()
}

/// The native plugin page in front: the most recently opened one whose page is mounted. It is
/// modal over the whole window, so it is what the user sees, whichever lxapp is current.
#[doc(hidden)]
pub fn front() -> Option<(Arc<LxApp>, String)> {
    live_owners()
        .filter_map(|app| {
            let (flow_id, page) = app.front_native_plugin_flow()?;
            Some((flow_id, app, page))
        })
        .max_by_key(|(flow_id, ..)| *flow_id)
        .map(|(_, app, page)| (app, page))
}

/// An early open can precede the first load of the home manifest.
async fn owner_for_page(plugin_id: &str) -> Result<NativeOpen, lingxia_error::Error> {
    let deadline = Instant::now() + OWNER_READY_TIMEOUT;
    loop {
        let owner_id = owner_app_id(plugin_id)
            .ok_or_else(|| lingxia_error::Error::not_supported("the host has no home lxapp"))?;
        let late = |what: &str| {
            lingxia_error::Error::invalid_state(format!("lxapp '{owner_id}' {what} in time"))
        };
        let owner = super::try_get(&owner_id);
        if let Some(app) = &owner
            && app.is_opened()
            && app.get_page_stack_size() > 0
        {
            return NativeOpen::begin(app.clone(), plugin_id);
        }
        let closed = owner.is_none_or(|app| app.status() == LxAppSessionStatus::Closed);
        if closed
            && let Some(manager) = super::get_lxapps_manager()
            && manager.shows_another_than(&owner_id)
        {
            #[cfg(feature = "dev")]
            if let Some(Some(owner)) = OWNER.get()
                && owner_id == owner.appid
                && owner.home_declares(&manager)?
            {
                continue;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            return match tokio::time::timeout(
                left,
                manager.launch_owner_unopened(&owner_id, plugin_id),
            )
            .await
            {
                Ok(launched) => launched,
                Err(_) => Err(late("did not finish `onLaunch`")),
            };
        }
        if Instant::now() >= deadline {
            return Err(late("did not open"));
        }
        tokio::time::sleep(OWNER_READY_POLL).await;
    }
}

impl LxApps {
    /// Another lxapp than the owner is the current one, with a page.
    fn shows_another_than(&self, owner_id: &str) -> bool {
        self.peek_lxapp_stack()
            .filter(|front| front != owner_id)
            .and_then(|front| self.lxapps.get(&front).map(|app| app.value().clone()))
            .is_some_and(|app| app.is_opened() && app.get_page_stack_size() > 0)
    }

    /// Runs the owner's Logic up to a settled `App.onLaunch` and opens no page of it. A Logic that has
    /// launched already is used as it is.
    async fn launch_owner_unopened(
        &self,
        owner_id: &str,
        plugin_id: &str,
    ) -> Result<NativeOpen, lingxia_error::Error> {
        let mut launching = if super::is_registered_owner(owner_id) {
            // Claim an idle worker under the same transition lock as preemption.
            self.with_builtin_lxapp(owner_id, |app| NativeOpen::begin(app, plugin_id))??
        } else {
            let home = self
                .ensure_lxapp_for_native_control(owner_id.to_string(), crate::default_channel())?;
            NativeOpen::begin(home, plugin_id)?
        };
        let app = launching.app.clone();
        app.make_room_for_logic(None);
        let logic = self.with_session_transition(owner_id, || {
            app.start_logic_without_page()?;
            let context = app.logic_context.load(Ordering::SeqCst);
            Ok::<_, lingxia_error::Error>(LogicLease::bind(&Arc::downgrade(&app), context))
        })?;
        logic.launch_settled(&app).await;
        if !logic.is_live() {
            drop(logic);
            self.clear_failed_owner_launch(&app).await;
            return Err(owner_logic_ended());
        }
        launching.logic = Some(logic);
        Ok(launching)
    }

    /// Frees the worker a Logic that failed to start left behind, so that the next open starts it
    /// anew. The owner stays: an open of it, or a Logic started since, is left alone.
    async fn clear_failed_owner_launch(&self, app: &Arc<LxApp>) {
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

fn owner_logic_ended() -> lingxia_error::Error {
    lingxia_error::Error::invalid_state("plugin page owner Logic is not running")
}

impl LxApp {
    async fn open_native_plugin_page(
        self: Arc<Self>,
        request: PluginPageRequest,
        placement: PluginPagePlacement,
        mut opening: NativeOpen,
    ) -> Result<PluginPage, lingxia_error::Error> {
        let plugin_id = request.plugin_id.trim().to_string();
        let plugins = self.config().plugins.clone();
        let Some(decl) = plugins.values().find(|it| it.lx_plugin_id == plugin_id) else {
            let declared: Vec<String> = plugins.into_values().map(|it| it.lx_plugin_id).collect();
            return Err(lingxia_error::Error::not_found(format!(
                "lxapp '{}' declares no plugin '{plugin_id}' (declared: {})",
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
        let logic = opening.logic.take();
        let (flow_id, settled) = opening.start_flow(cover);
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
            .unwrap_or_else(|_| Err(owner_logic_ended()))?;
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

    /// Runs on the owner's Logic thread: present the surface, then create and mount the isolated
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
        let opened =
            self.open_host_page_surface(request, chrome, crate::lxapp::PageServiceCreator::Logic)?;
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

    #[cfg(test)]
    pub(crate) fn begin_native_plugin_flow(
        self: &Arc<Self>,
        plugin_id: &str,
        cover: bool,
    ) -> Result<(u64, oneshot::Receiver<PluginFlowResult>), lingxia_error::Error> {
        Ok(NativeOpen::begin(self.clone(), plugin_id)?.start_flow(cover))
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

    pub(crate) fn native_plugin_page_lifetime(
        &self,
        plugin_id: &str,
    ) -> Option<watch::Receiver<()>> {
        if let Some(open) = self
            .native_plugin_opens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(plugin_id)
        {
            return Some(open.subscribe());
        }
        self.native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(plugin_id)
            .map(|flow| flow.lifetime.subscribe())
    }

    pub(super) fn has_native_plugin_page(&self) -> bool {
        !self
            .native_plugin_opens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
            || self.has_native_plugin_flow()
    }

    /// A closed owner serves calls only for a native open or a live native page.
    pub(crate) fn serves_native_plugin_page_unopened(&self) -> bool {
        (self.is_home_lxapp || super::is_registered_owner(&self.appid))
            && matches!(
                self.status(),
                LxAppSessionStatus::Closed | LxAppSessionStatus::Opening
            )
            && self.logic_is(self.logic_context.load(Ordering::SeqCst))
            && self.has_native_plugin_page()
    }

    /// The same, once that page may show. The owner's `onLaunch` runs before, and puts nothing of its
    /// own over an lxapp the person did not leave.
    pub(crate) fn shows_native_plugin_page_unopened(&self) -> bool {
        self.has_native_plugin_flow() && self.serves_native_plugin_page_unopened()
    }

    fn has_native_plugin_flow(&self) -> bool {
        self.any_native_plugin_flow(|_| true)
    }

    /// The most recently opened page of native code's that is mounted.
    pub(crate) fn front_native_plugin_page(&self) -> Option<String> {
        self.front_native_plugin_flow().map(|(_, page)| page)
    }

    fn front_native_plugin_flow(&self) -> Option<(u64, String)> {
        self.native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|flow| flow.surface_id.is_some())
            .max_by_key(|flow| flow.flow_id)
            .and_then(|flow| Some((flow.flow_id, flow.page_instance_id.clone()?)))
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
        drop(flow.lifetime);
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
