//! Plugin pages that native code opens on the home lxapp, independent of `lx.plugin.open`.
//!
//! A provider (an identity provider's sign-in page, a payment confirmation) opens a page of a
//! plugin the home lxapp declares, over whatever lxapp is in front, and gets the page's result
//! back in Rust. The page runs in home's Logic context like any other page of that plugin; the
//! flow neither needs home on screen nor occupies home's own `lx.plugin.open` slot.

use super::{
    LxApp, NEXT_PLUGIN_FLOW_ID, PageQueryInput, PageSurfaceRequest, PageSurfaceTarget, PageTarget,
    PluginFlowResolution, SurfaceKind, SurfacePosition,
};
use crate::page::PageHandle;
use lingxia_platform::traits::ui::WindowChrome;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// How long an open waits for the home lxapp to come up with a page on screen.
const HOME_READY_TIMEOUT: Duration = Duration::from_secs(15);
const HOME_READY_POLL: Duration = Duration::from_millis(25);

/// How a native-opened plugin page is presented.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NativePagePresentation {
    /// Covers the whole window above every lxapp. The user cannot dismiss it; only the page
    /// (`lx.plugin.close`) or its opener ends it. Opened before the launch face lifts, it is
    /// the first content the user sees.
    Cover,
    /// A bottom sheet the user can dismiss, which cancels the flow.
    Sheet { height_ratio: f64 },
    /// A full-height panel on the left edge of the whole window, `width` points wide, at least
    /// 240. A press beside it, or Escape the page does not use, dismisses it, which cancels the
    /// flow. For desktop windows.
    Drawer { width: f64 },
}

/// A page of a home-declared plugin to open natively.
#[derive(Debug, Clone)]
pub struct NativePluginPageRequest {
    pub plugin_id: String,
    /// Page name or path inside the plugin; `None` opens the plugin's first page.
    pub page: Option<String>,
    /// Raw query string handed to the page (`a=1&b=2`).
    pub query: Option<String>,
    pub presentation: NativePagePresentation,
}

pub(crate) struct NativePluginFlow {
    pub flow_id: u64,
    pub surface_id: Option<String>,
    pub page_instance_id: Option<String>,
    pub cover: bool,
    pub settle_tx: Option<oneshot::Sender<PluginFlowResolution>>,
}

/// An open native plugin page. Dropping it closes the page and cancels the flow.
pub struct NativePluginPage {
    app: Arc<LxApp>,
    plugin_id: String,
    flow_id: u64,
    surface_id: String,
    page_instance_id: String,
    page: PageHandle,
    settled: oneshot::Receiver<PluginFlowResolution>,
}

impl NativePluginPage {
    /// The lxapp hosting the page (home).
    pub fn host(&self) -> &Arc<LxApp> {
        &self.app
    }

    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    pub fn surface_id(&self) -> &str {
        &self.surface_id
    }

    /// The page's instance id in the host lxapp, which automation addresses it by.
    pub fn page_instance_id(&self) -> &str {
        &self.page_instance_id
    }

    /// The page, to give it something of native code's: good for as long as the flow is open, over
    /// a restart of the host lxapp's Logic too.
    pub fn page(&self) -> PageHandle {
        self.page.clone()
    }

    /// Resolves when the page ends: `Closed(json)` from `lx.plugin.close(result)`, `Canceled`
    /// when the user dismissed it or it was closed without a result.
    pub async fn wait(&mut self) -> PluginFlowResolution {
        (&mut self.settled)
            .await
            .unwrap_or(PluginFlowResolution::Canceled)
    }

    /// Close the page now (same as dropping the handle).
    pub fn close(self) {}
}

impl Drop for NativePluginPage {
    fn drop(&mut self) {
        self.app.end_native_plugin_flow(
            &self.plugin_id,
            self.flow_id,
            PluginFlowResolution::Canceled,
        );
    }
}

/// Open a page of a plugin the home lxapp declares, over whatever is in front.
///
/// Waits for home to be open with a page (at most [`HOME_READY_TIMEOUT`]), so a provider may
/// call it during launch. One native flow per plugin id at a time.
pub async fn open_home_plugin_page(
    request: NativePluginPageRequest,
) -> Result<NativePluginPage, lingxia_error::Error> {
    let home_id = lingxia_host_config::home_app_id()
        .ok_or_else(|| lingxia_error::Error::not_supported("the host has no home lxapp"))?;
    let opening = (request.presentation == NativePagePresentation::Cover)
        .then(crate::page::OpeningCover::begin);
    let app = wait_for_home(home_id).await?;
    let page = app.open_native_plugin_page(request).await?;
    if let Some(opening) = opening {
        opening.opened();
    }
    Ok(page)
}

/// End the open native page of `plugin_id` on home, as its opener dropping it would: the flow
/// resolves canceled. `false` when none is open.
pub fn close_home_plugin_page(plugin_id: &str) -> bool {
    lingxia_host_config::home_app_id()
        .and_then(super::try_get)
        .is_some_and(|app| app.close_native_plugin_flow(plugin_id, PluginFlowResolution::Canceled))
}

/// End every open native plugin page on home, as [`close_home_plugin_page`] does each; answers
/// how many were open.
pub fn close_home_plugin_pages() -> usize {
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
        .filter(|id| app.close_native_plugin_flow(id, PluginFlowResolution::Canceled))
        .count()
}

/// The native plugin page in front: the most recently opened one whose page is mounted. It is
/// modal over the whole window, so it is what the user sees, whichever lxapp is current.
pub fn front_home_plugin_page() -> Option<(Arc<LxApp>, String)> {
    let app = lingxia_host_config::home_app_id().and_then(super::try_get)?;
    let page = app
        .native_plugin_flows
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .filter(|flow| flow.surface_id.is_some())
        .max_by_key(|flow| flow.flow_id)
        .and_then(|flow| flow.page_instance_id.clone())?;
    Some((app, page))
}

async fn wait_for_home(home_id: &str) -> Result<Arc<LxApp>, lingxia_error::Error> {
    let deadline = Instant::now() + HOME_READY_TIMEOUT;
    loop {
        if let Some(app) = super::try_get(home_id)
            && app.is_opened()
            && app.get_page_stack_size() > 0
        {
            return Ok(app);
        }
        if Instant::now() >= deadline {
            return Err(lingxia_error::Error::invalid_state(format!(
                "home lxapp '{home_id}' did not open in time"
            )));
        }
        tokio::time::sleep(HOME_READY_POLL).await;
    }
}

impl LxApp {
    async fn open_native_plugin_page(
        self: Arc<Self>,
        request: NativePluginPageRequest,
    ) -> Result<NativePluginPage, lingxia_error::Error> {
        let plugin_id = request.plugin_id.trim().to_string();
        if !self.is_plugin_id_declared(&plugin_id) {
            let declared: Vec<String> = self
                .config()
                .plugins
                .values()
                .map(|decl| decl.lx_plugin_id.clone())
                .collect();
            return Err(lingxia_error::Error::not_found(format!(
                "home lxapp '{}' declares no plugin '{plugin_id}' (declared: {})",
                self.appid,
                list_or_none(&declared)
            )));
        }
        let rel_path = self.native_plugin_page_path(&plugin_id, request.page.as_deref())?;
        let base_path = crate::plugin::build_plugin_page_path(&plugin_id, &rel_path);
        let query = request
            .query
            .as_deref()
            .map(str::trim)
            .filter(|query| !query.is_empty())
            .map(str::to_string);
        let target_url = match &query {
            Some(query) => format!("{base_path}?{query}"),
            None => base_path.clone(),
        };
        self.ensure_page_exists(&target_url)?;

        let cover = request.presentation == NativePagePresentation::Cover;
        let (flow_id, settled) = self.begin_native_plugin_flow(&plugin_id, cover)?;
        let surface_id = format!("native-plugin:{plugin_id}:{flow_id}");
        let surface_request =
            native_surface_request(surface_id.clone(), base_path, query, request.presentation);
        let chrome = native_chrome(request.presentation);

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
        let mounted = match started {
            Ok(()) => mounted_rx.await.unwrap_or_else(|_| {
                Err(lingxia_error::Error::invalid_state(
                    "home Logic is not running",
                ))
            }),
            Err(error) => Err(error),
        };
        let page_instance_id = match mounted {
            Ok(page_instance_id) => page_instance_id,
            Err(error) => {
                self.end_native_plugin_flow(&plugin_id, flow_id, PluginFlowResolution::Canceled);
                return Err(error);
            }
        };

        let Some(page) = self
            .get_page_by_instance_id_str(&page_instance_id)
            .map(|page| page.handle())
        else {
            self.end_native_plugin_flow(&plugin_id, flow_id, PluginFlowResolution::Canceled);
            return Err(lingxia_error::Error::new(
                lingxia_error::code::ABORT,
                "the page was closed while it opened",
            ));
        };
        Ok(NativePluginPage {
            app: self,
            plugin_id,
            flow_id,
            surface_id,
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

    /// Runs on home's Logic thread: present the surface, then create and mount the isolated
    /// page's service the way a `lx.plugin.open` float does. Answers the page's instance id.
    async fn mount_native_plugin_surface(
        self: &Arc<Self>,
        ctx: &rong::JSContext,
        flow_id: u64,
        request: PageSurfaceRequest,
        chrome: WindowChrome,
    ) -> Result<String, lingxia_error::Error> {
        let opened = self.open_host_page_surface(request, chrome)?;
        let surface_id = opened.id.clone();
        let failed = |message: String| {
            let _ = self.close_surface(&surface_id, "failed");
            lingxia_error::Error::internal(message)
        };
        let Some(page_instance_id) = opened.page_instance_id.clone() else {
            return Err(failed(format!(
                "native plugin surface has no page instance: {surface_id}"
            )));
        };
        // Bound before the page can render, so its first frame is what lifts the launch face.
        if self.attach_native_plugin_surface(flow_id, &surface_id, &page_instance_id) {
            crate::page::bind_launch_cover(&page_instance_id);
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

    pub(super) fn begin_native_plugin_flow(
        &self,
        plugin_id: &str,
        cover: bool,
    ) -> Result<(u64, oneshot::Receiver<PluginFlowResolution>), lingxia_error::Error> {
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

    /// Records the presented surface; true when the flow is a cover.
    pub(super) fn attach_native_plugin_surface(
        &self,
        flow_id: u64,
        surface_id: &str,
        page_instance_id: &str,
    ) -> bool {
        let mut flows = self
            .native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(flow) = flows.values_mut().find(|flow| flow.flow_id == flow_id) else {
            return false;
        };
        flow.surface_id = Some(surface_id.to_string());
        flow.page_instance_id = Some(page_instance_id.to_string());
        flow.cover
    }

    /// Ends the flow (if it is still `flow_id`), settles its waiter and closes its page.
    pub(crate) fn end_native_plugin_flow(
        &self,
        plugin_id: &str,
        flow_id: u64,
        resolution: PluginFlowResolution,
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
            self.finish_native_plugin_flow(flow, resolution, true);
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

    fn close_native_plugin_flow(&self, plugin_id: &str, resolution: PluginFlowResolution) -> bool {
        let taken = self
            .native_plugin_flows
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(plugin_id);
        match taken {
            Some(flow) => {
                self.finish_native_plugin_flow(flow, resolution, true);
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
            self.finish_native_plugin_flow(flow, PluginFlowResolution::Canceled, false);
        }
    }

    fn finish_native_plugin_flow(
        &self,
        mut flow: NativePluginFlow,
        resolution: PluginFlowResolution,
        close_surface: bool,
    ) {
        if let Some(tx) = flow.settle_tx.take() {
            let _ = tx.send(resolution);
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

fn list_or_none(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

/// `Full` lies over a desktop host's sidebar and title bar too, which stay usable under a sheet.
pub(super) fn native_chrome(presentation: NativePagePresentation) -> WindowChrome {
    match presentation {
        NativePagePresentation::Cover | NativePagePresentation::Drawer { .. } => WindowChrome::Full,
        NativePagePresentation::Sheet { .. } => WindowChrome::System,
    }
}

pub(super) fn native_surface_request(
    surface_id: String,
    base_path: String,
    query: Option<String>,
    presentation: NativePagePresentation,
) -> PageSurfaceRequest {
    let request = PageSurfaceRequest::new(
        surface_id,
        PageSurfaceTarget::Page(PageTarget::Path(base_path)),
    )
    .query(query.map(PageQueryInput::Raw));
    match presentation {
        NativePagePresentation::Cover => request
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
        NativePagePresentation::Sheet { height_ratio } => request.sheet(height_ratio),
        NativePagePresentation::Drawer { width } => request.drawer(width),
    }
}
