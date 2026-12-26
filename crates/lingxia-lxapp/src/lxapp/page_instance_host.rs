//! Host-side page instance orchestration for [`LxApp`].
//!
//! This module owns route resolution, page-instance lifecycle integration,
//! page stack operations, and view-call convenience APIs.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Host-window focus as last observed and as last reported to Logic, and the app's one native
/// modal picker. While it is open nothing is reported, so the picker's own focus bounce never
/// reaches `page.focused`.
pub(crate) struct HostFocus {
    picker_open: AtomicBool,
    observed: AtomicBool,
    reported: AtomicBool,
}

impl HostFocus {
    pub(crate) fn new() -> Self {
        Self {
            picker_open: AtomicBool::new(false),
            observed: AtomicBool::new(true),
            reported: AtomicBool::new(true),
        }
    }

    /// False while another picker is open.
    fn begin_picker(&self) -> bool {
        self.picker_open
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// The change to report as the picker closes, so focus moved meanwhile is not lost.
    fn end_picker(&self) -> Option<bool> {
        if !self.picker_open.swap(false, Ordering::AcqRel) {
            return None;
        }
        self.report(self.observed.load(Ordering::Acquire))
    }

    /// The change to report now, if any.
    fn observe(&self, focused: bool) -> Option<bool> {
        self.observed.store(focused, Ordering::Release);
        if self.picker_open.load(Ordering::Acquire) {
            return None;
        }
        self.report(focused)
    }

    fn report(&self, focused: bool) -> Option<bool> {
        (self.reported.swap(focused, Ordering::AcqRel) != focused).then_some(focused)
    }
}

/// RAII guard returned by [`LxApp::begin_modal_picker`]: the picker counts as open until it
/// drops, and focus changes meanwhile are reported then.
pub struct ModalPickerGuard {
    lxapp: Arc<LxApp>,
}

impl Drop for ModalPickerGuard {
    fn drop(&mut self) {
        if let Some(focused) = self.lxapp.host_focus.end_picker() {
            self.lxapp.notify_host_focus(focused);
        }
    }
}

fn navigation_operation(nav_type: crate::page::NavigationType) -> &'static str {
    match nav_type {
        crate::page::NavigationType::Launch => "reLaunch",
        crate::page::NavigationType::Forward => "navigateTo",
        crate::page::NavigationType::Backward => "navigateBack",
        crate::page::NavigationType::Replace => "redirectTo",
        crate::page::NavigationType::SwitchTab => "switchTab",
    }
}

fn navigation_entry_error(
    reason: &'static str,
    nav_type: crate::page::NavigationType,
    target: &str,
    detail: String,
) -> lingxia_error::Error {
    lingxia_error::Error::invalid_state(detail)
        .with_reason(reason)
        .with_data(serde_json::json!({
            "operation": navigation_operation(nav_type),
            "target": target,
        }))
}

fn validate_navigation_stack(
    stack: &[String],
    pinned_instance: Option<&str>,
    target_path: &str,
    nav_type: crate::page::NavigationType,
) -> Result<(), lingxia_error::Error> {
    match nav_type {
        // Every forward entry mints its own instance, so the same route may
        // stack repeatedly. Only a path-pinned singleton (tab page) can
        // resolve to an instance that is already on the stack.
        crate::page::NavigationType::Forward
            if pinned_instance.is_some_and(|id| stack.iter().any(|entry| entry == id)) =>
        {
            Err(navigation_entry_error(
                "tabAlreadyOpen",
                nav_type,
                target_path,
                format!(
                    "'{target_path}' is already on the page stack; \
                     use lx.nav.go({{ tab }}) or lx.nav.back() to return to it."
                ),
            ))
        }
        crate::page::NavigationType::Forward if stack.len() >= PAGE_STACK_MAX => {
            Err(navigation_entry_error(
                "stackFull",
                nav_type,
                target_path,
                format!(
                    "cannot push '{target_path}': the page stack is full \
                     (capacity: {PAGE_STACK_MAX})."
                ),
            ))
        }
        _ => Ok(()),
    }
}

impl LxApp {
    /// Find the actual configured page path that matches the given path.
    /// Returns the path with proper extension if found.
    pub fn find_page_path(&self, path: &str) -> Option<String> {
        let pages = self.config().page_paths();
        find_matching_page_path(&pages, path).map(|s| s.to_string())
    }

    pub fn find_page_path_by_name(&self, name: &str) -> Option<String> {
        self.config().page_path_by_name(name)
    }

    pub fn find_plugin_page_path(&self, plugin_id: &str, path: &str) -> Option<String> {
        let locked = self.locked_plugin(plugin_id)?;
        let pages: Vec<String> = locked
            .manifest
            .pages
            .iter()
            .map(|p| p.path.clone())
            .collect();
        find_matching_page_path(&pages, path).map(|s| s.to_string())
    }

    pub fn find_plugin_page_path_by_name(&self, plugin_id: &str, name: &str) -> Option<String> {
        let locked = self.locked_plugin(plugin_id)?;
        locked.manifest.page_path_by_name(name)
    }

    pub fn page_or_plugin_name_by_path(&self, path: &str) -> Option<String> {
        if let Some((plugin_id, rel_path)) = crate::plugin::parse_plugin_page_path(path) {
            return self
                .locked_plugin(&plugin_id)
                .and_then(|locked| locked.manifest.page_name_by_path(&rel_path));
        }
        self.config().page_name_by_path(path)
    }

    /// Validate that a page URL resolves to a configured page before navigation.
    pub fn ensure_page_exists(&self, url: &str) -> Result<(), lingxia_error::Error> {
        let resolved = crate::route::resolve_route(self, url)?;
        self.ensure_resolved_route_exists(&resolved)
    }

    fn ensure_resolved_route_exists(
        &self,
        resolved: &crate::route::ResolvedRoute,
    ) -> Result<(), lingxia_error::Error> {
        match &resolved.target {
            crate::route::RouteTarget::Normal { path } => {
                if self.is_configured_page(path) {
                    Ok(())
                } else {
                    Err(lingxia_error::Error::not_found(path.clone()))
                }
            }
            crate::route::RouteTarget::Plugin { plugin_id, path } => {
                if self.is_plugin_id_declared(plugin_id)
                    && !path.trim_start_matches('/').is_empty()
                    && self.find_plugin_page_path(plugin_id, path).is_some()
                {
                    Ok(())
                } else {
                    Err(lingxia_error::Error::not_found(format!(
                        "lxplugin/{}/{}",
                        plugin_id, path
                    )))
                }
            }
        }
    }

    fn is_configured_page(&self, path: &str) -> bool {
        let pages = self.config().page_paths();
        !path.trim_start_matches('/').is_empty() && find_matching_page_path(&pages, path).is_some()
    }

    fn build_page_target_url(
        &self,
        target: &PageTarget,
        query: Option<&PageQueryInput>,
    ) -> Result<String, lingxia_error::Error> {
        let base = match target {
            PageTarget::Name(name) => self
                .find_page_path_by_name(name.trim())
                .ok_or_else(|| lingxia_error::Error::not_found(format!("page name: {}", name)))?,
            PageTarget::Path(path) => {
                let trimmed = path.trim();
                if trimmed.is_empty() {
                    self.config().get_initial_route()
                } else {
                    trimmed.to_string()
                }
            }
        };

        if base.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "page target path must not be empty",
            ));
        }

        let Some(query) = query else {
            return Ok(base);
        };
        let query = query.to_query_string();
        if query.is_empty() {
            return Ok(base);
        }
        let separator = if base.contains('?') { '&' } else { '?' };
        Ok(format!("{base}{separator}{query}"))
    }

    fn page_definition_for_resolved_path(&self, resolved_path: &str) -> PageDefinition {
        let page_entries = self.config().page_entries();
        let matched_entry = page_entries
            .into_iter()
            .find(|entry| normalize_page_path(&entry.path) == normalize_page_path(resolved_path));

        let (name, config_path) = if let Some(entry) = matched_entry {
            (Some(entry.name), entry.path)
        } else {
            (None, resolved_path.to_string())
        };

        // Page configuration belongs to the native presenter as well as to a
        // PageSvc. A logic-disabled host still needs its declared chrome and
        // orientation represented in automation/runtime records.
        let config = PageConfig::from_json(self, &config_path).unwrap_or_default();

        PageDefinition {
            name,
            path: resolved_path.to_string(),
            config,
        }
    }

    fn fallback_runtime_record_for_page(&self, page: &PageInstance) -> PageInstanceRuntimeRecord {
        let path = page.path();
        PageInstanceRuntimeRecord {
            owner: PageOwner::Host,
            surface: PresentationKind::Window,
            page: ResolvedPage {
                appid: self.appid.clone(),
                path: path.clone(),
                query: String::new(),
                definition: self.page_definition_for_resolved_path(&path),
            },
            lifecycle: PageInstanceLifecycleState::Created,
        }
    }

    fn upsert_page_instance_runtime_record(
        &self,
        page: &PageInstance,
        owner: PageOwner,
        surface: PresentationKind,
        resolved: ResolvedPage,
    ) {
        if let Ok(state) = self.state.lock() {
            state.page_instance_runtime.lock().unwrap().insert(
                page.instance_id_string(),
                PageInstanceRuntimeRecord {
                    owner,
                    surface,
                    page: resolved,
                    lifecycle: PageInstanceLifecycleState::Created,
                },
            );
        }
    }

    pub fn resolve_page_target(
        &self,
        target: &PageTarget,
        query: Option<&PageQueryInput>,
    ) -> Result<ResolvedPage, lingxia_error::Error> {
        let target_url = self.build_page_target_url(target, query)?;
        let resolved = crate::route::resolve_route(self, &target_url)?;
        self.ensure_resolved_route_exists(&resolved)?;
        let resolved_path = resolved.internal_path();
        let query = resolved.query.unwrap_or_default();

        Ok(ResolvedPage {
            appid: self.appid.clone(),
            path: resolved_path.clone(),
            query,
            definition: self.page_definition_for_resolved_path(&resolved_path),
        })
    }

    pub fn create_page_instance(
        &self,
        owner: PageOwner,
        target: PageTarget,
        query: Option<PageQueryInput>,
        surface: PresentationKind,
    ) -> Result<CreatedPageInstance, lingxia_error::Error> {
        let isolated = matches!(owner, PageOwner::Page(_));
        self.create_page_instance_with_isolation(owner, target, query, surface, isolated)
    }

    /// `isolated` gives the page its own instance even without an owning page: a
    /// native-opened surface must never take over the canonical instance at its path.
    pub(crate) fn create_page_instance_with_isolation(
        &self,
        owner: PageOwner,
        target: PageTarget,
        query: Option<PageQueryInput>,
        surface: PresentationKind,
        isolated: bool,
    ) -> Result<CreatedPageInstance, lingxia_error::Error> {
        // A host reacting to this session's close (revealing the "next" app) can still hold
        // it; a page made here would run on no Logic and present nothing.
        if self.session.is_cancelled() {
            return Err(lingxia_error::Error::invalid_state(
                "lxapp session is closed; open the app again",
            ));
        }
        let target_url = self.build_page_target_url(&target, query.as_ref())?;
        let mut resolved = self.resolve_page_target(&target, query.as_ref())?;

        // Keep AppService alive only for logic-enabled apps.
        if self.logic_enabled()
            && let Err(e) = self.executor.create_app_svc(self.clone_arc())
        {
            warn!(
                "Failed to ensure app service while creating page instance: {}",
                e
            )
            .with_appid(self.appid.clone());
        }

        let page = match isolated {
            true => {
                let page = self.create_isolated_page_instance(&resolved.path);
                if !resolved.query.is_empty() {
                    page.set_query(resolved.query.clone());
                }
                page
            }
            false => {
                let opened_path = crate::delegate::LxAppDelegate::on_lxapp_opened(
                    self.clone_arc(),
                    target_url,
                    self.session.id,
                );
                if opened_path.is_empty() {
                    return Err(lingxia_error::Error::not_supported(
                        "failed to open page instance for current session",
                    ));
                }
                // An lxapp that was open shows its current page, and opens this one after it.
                if opened_path != resolved.path {
                    resolved = self.resolve_page_target(&PageTarget::Path(opened_path), None)?;
                }

                if let Some(page) = self.get_page(&resolved.path) {
                    page
                } else {
                    let page = self.get_or_create_page(&resolved.path);
                    if !resolved.query.is_empty() {
                        page.set_query(resolved.query.clone());
                    }
                    page
                }
            }
        };
        self.upsert_page_instance_runtime_record(&page, owner, surface, resolved.clone());

        Ok(CreatedPageInstance {
            page_instance_id: page.instance_id(),
            appid: self.appid.clone(),
            resolved_path: resolved.path,
            query: resolved.query,
        })
    }

    fn create_isolated_page_instance(&self, path: &str) -> PageInstance {
        let appid = self.appid.clone();
        let lxapp_arc = self.clone_arc();
        let waits_for_page_service = isolated_page_waits_for_page_service(self.logic_enabled());
        let page = PageInstance::new_with_isolation(appid.clone(), path.to_string(), self, true);
        {
            let state = self.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .insert(page.instance_id_string(), page.clone());
        }
        page.start_webview(move |page| {
            let lxapp_arc = lxapp_arc.clone();
            let page_clone = page.clone();
            async move {
                if waits_for_page_service {
                    // The opener creates PageSvc on the JS worker (the same
                    // worker that is awaiting this page). Posting CreatePage
                    // from here would sit behind that wait forever.
                    page_clone.wait_page_svc_ready().await?;
                }

                page_clone
                    .reload_view()
                    .map_err(|e| format!("Failed to load HTML for page: {}", e))?;
                lxapp_arc
                    .notify_page_instance(&page_clone.instance_id(), PageInstanceEvent::Mounted)
                    .map_err(|e| format!("Failed to mount page instance: {}", e))?;
                // Isolated pages are never `current_page()`, so sync_host_ui
                // would leave chrome:full's drag-strip inset at 0.
                let revision = lxapp_arc.next_page_chrome_revision();
                if let Err(err) = lxapp_arc
                    .publish_realized_page_chrome(&page_clone, revision)
                    .await
                {
                    warn!("Failed to publish isolated page chrome: {}", err)
                        .with_appid(lxapp_arc.appid.clone())
                        .with_path(page_clone.path());
                }
                Ok(())
            }
        });
        page
    }

    pub fn notify_page_instance(
        &self,
        id: &PageInstanceId,
        event: PageInstanceEvent,
    ) -> Result<(), lingxia_error::Error> {
        let page = self.get_page_by_instance_id(id).ok_or_else(|| {
            lingxia_error::Error::not_found(format!("page instance id: {}", id.as_str()))
        })?;
        let (
            owner_for_log,
            presentation_for_log,
            resolved_path_for_log,
            query_for_log,
            definition_path_for_log,
        ) = {
            let state = self.state.lock().unwrap();
            let mut records = state.page_instance_runtime.lock().unwrap();
            let record = records
                .entry(id.as_str().to_string())
                .or_insert_with(|| self.fallback_runtime_record_for_page(&page));
            record.lifecycle = transition_page_instance_lifecycle(record.lifecycle, &event)?;
            (
                record.owner.clone(),
                record.surface,
                record.page.path.clone(),
                record.page.query.clone(),
                record.page.definition.path.clone(),
            )
        };

        info!(
            "notify_page_instance id={} owner={:?} surface={:?} path={} query={} definition={} event={:?}",
            id,
            owner_for_log,
            presentation_for_log,
            resolved_path_for_log,
            query_for_log,
            definition_path_for_log,
            event
        )
        .with_appid(self.appid.clone())
        .with_path(page.path());

        match event {
            PageInstanceEvent::Mounted => {}
            PageInstanceEvent::Visible => {
                page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnShow);
                page.mark_active();
            }
            PageInstanceEvent::Hidden { reason } => {
                if matches!(
                    reason,
                    CloseReason::User | CloseReason::Programmatic | CloseReason::OwnerClosed
                ) {
                    page.leave_view();
                }
                page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnHide);
                if matches!(reason, CloseReason::AppClosed) {
                    self.dispose_page_instance_internal(id, reason, false)?;
                }
            }
            PageInstanceEvent::Disposed { reason } => {
                self.dispose_page_instance(id, reason)?;
            }
            PageInstanceEvent::Resized { .. } => {}
        }

        Ok(())
    }

    /// Leave a stack page the way Back does: `this.close()` on a pushed page.
    /// Only the top entry above the root can leave.
    pub(crate) fn leave_page_instance(&self, id: &str) -> Result<(), lingxia_error::Error> {
        let (position, depth, pinned) = {
            let state = self.state.lock().unwrap();
            let (position, depth) = {
                let stack = state.page_stack.lock().unwrap();
                (stack.iter().position(|entry| entry == id), stack.len())
            };
            let pinned = state
                .path_pins
                .lock()
                .is_ok_and(|pins| pins.values().any(|pinned| pinned == id));
            (position, depth, pinned)
        };
        // Gone from the instance table, or unloaded and kept for a while.
        let closed = position.is_none()
            && self
                .get_page_by_instance_id_str(id)
                .is_none_or(|page| !page.owes_on_unload());
        if let Some(pos) = position
            && self
                .active_plugin_flow
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_some_and(|flow| {
                    matches!(
                        flow.carrier,
                        super::PluginFlowCarrier::Stack { base_stack_len } if pos == base_stack_len
                    )
                })
        {
            return Err(lingxia_error::Error::invalid_state(
                "the plugin flow entry page cannot close itself with page.close(); call lx.plugin.close(result) instead",
            ));
        }
        match leave_outcome(position, depth, pinned, closed) {
            Leave::Back => self.current_page()?.navigate_back(1),
            Leave::AlreadyClosed => Ok(()),
            Leave::Refused(detail) => Err(lingxia_error::Error::invalid_state(detail.to_string())),
        }
    }

    /// On this app's stack or path-pinned, so not owned by a surface alone.
    pub(crate) fn page_instance_is_retained(&self, id: &str) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        state
            .page_stack
            .lock()
            .unwrap()
            .iter()
            .any(|entry| entry == id)
            || state
                .path_pins
                .lock()
                .is_ok_and(|pins| pins.values().any(|pinned| pinned == id))
    }

    pub fn dispose_page_instance(
        &self,
        id: &PageInstanceId,
        reason: CloseReason,
    ) -> Result<(), lingxia_error::Error> {
        self.dispose_page_instance_internal(id, reason, true)
    }

    pub(super) fn dispose_page_instance_internal(
        &self,
        id: &PageInstanceId,
        reason: CloseReason,
        dispatch_on_hide: bool,
    ) -> Result<(), lingxia_error::Error> {
        // Closing a hosting surface disposes its content page, and disposing a
        // page closes the surfaces it hosts; the second entry must not unload twice.
        let (first_entry, lifecycle) = {
            let state = self.state.lock().unwrap();
            let first = state
                .disposing_page_instances
                .lock()
                .unwrap()
                .insert(id.to_string());
            let lifecycle = state
                .page_instance_runtime
                .lock()
                .unwrap()
                .get(id.as_str())
                .map(|record| record.lifecycle);
            (first, lifecycle)
        };
        if !first_entry {
            return Ok(());
        }
        let result = self.dispose_page_instance_once(id, reason, dispatch_on_hide, lifecycle);
        if let Ok(state) = self.state.lock() {
            state
                .disposing_page_instances
                .lock()
                .unwrap()
                .remove(id.as_str());
        }
        result
    }

    fn dispose_page_instance_once(
        &self,
        id: &PageInstanceId,
        reason: CloseReason,
        dispatch_on_hide: bool,
        lifecycle: Option<PageInstanceLifecycleState>,
    ) -> Result<(), lingxia_error::Error> {
        self.cancel_page_reset(id.as_str());
        let child_reason = if matches!(reason, CloseReason::AppClosed) {
            CloseReason::AppClosed
        } else {
            CloseReason::OwnerClosed
        };
        self.close_surfaces_for_owner(id, child_reason);

        // If this page IS the content of a surface (i.e. it lives inside an
        // overlay the owner opened), close that surface too so the owner's
        // `Surface` handle gets an onClose. Without this, an SDK-side reclaim
        // disposes the page silently and the owner keeps postMessaging into
        // a dead handle. Propagate the actual reason (e.g. Reclaimed) so JS
        // can distinguish SDK-initiated cleanup from a user close.
        self.close_surfaces_hosting(id, reason);

        let page = self.get_page_by_instance_id(id).ok_or_else(|| {
            lingxia_error::Error::not_found(format!("page instance id: {}", id.as_str()))
        })?;
        let path = page.path();

        // A page already reported hidden got its onHide then.
        let hidden = matches!(lifecycle, Some(PageInstanceLifecycleState::Hidden));
        if dispatch_on_hide && !hidden {
            page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnHide);
        }
        page.set_leave_reason(reason);
        page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnUnload);
        #[cfg(feature = "webview")]
        let webview = page.webview();
        page.detach_webview();

        if let Ok(mut state) = self.state.lock() {
            state.pages_by_id.lock().unwrap().remove(id.as_str());
            state
                .page_instance_runtime
                .lock()
                .unwrap()
                .remove(id.as_str());
            state
                .page_stack
                .lock()
                .unwrap()
                .retain(|entry| entry != id.as_str());
            if let Ok(mut pins) = state.path_pins.lock() {
                pins.retain(|_, pinned| pinned != id.as_str());
            }
            state.page_chrome_layouts.remove(id.as_str());
        }
        crate::host::clear_page_state(id.as_str());

        #[cfg(feature = "webview")]
        if let Some(webview) = webview {
            destroy_webview_if_matches(&page.webtag(), &webview);
        }

        if let Err(e) =
            self.executor
                .terminate_page_svc(self.clone_arc(), path.clone(), Some(id.to_string()))
        {
            warn!(
                "Failed to terminate page service while disposing instance {}: {}",
                id, e
            )
            .with_appid(self.appid.clone())
            .with_path(path.clone());
        }

        info!("Disposed page instance {} reason={}", id, reason.as_str())
            .with_appid(self.appid.clone())
            .with_path(path);

        Ok(())
    }

    /// Reject a navigation whose stack rules would fail it, BEFORE the entry
    /// mutates anything — cached query, opener bindings. Mirrors the checks
    /// in navigate_to_internal, which stay as the backstop.
    pub fn validate_navigation_entry(
        &self,
        url: &str,
        nav_type: crate::page::NavigationType,
    ) -> Result<(), lingxia_error::Error> {
        let resolved = match crate::route::resolve_route(self, url) {
            Ok(resolved) => resolved,
            Err(_) => return Ok(()),
        };
        let path = resolved.internal_path();
        let pinned = self
            .pinned_page(&path)
            .map(|page| page.instance_id_string());
        validate_navigation_stack(&self.get_page_stack(), pinned.as_deref(), &path, nav_type)
    }

    /// Canonical route path a URL resolves to (query stripped).
    pub fn resolve_entry_path(&self, url: &str) -> String {
        self.resolve_entry_route(url).internal_path().to_string()
    }

    pub(crate) fn resolve_entry_route(&self, url: &str) -> crate::route::ResolvedRoute {
        crate::route::resolve_route(self, url).unwrap_or_else(|e| {
            error!("Failed to resolve page url '{}': {}", url, e).with_appid(self.appid.clone());
            let (path, query) = crate::startup::split_path_query(url);
            crate::route::ResolvedRoute {
                original: url.to_string(),
                query,
                target: crate::route::RouteTarget::Normal { path },
            }
        })
    }

    /// Allocate a candidate without starting any native or Logic work.
    fn mint_page_instance(&self, path: &str) -> PageInstance {
        PageInstance::new(self.appid.clone(), path.to_string(), self)
    }

    fn start_page_instance(&self, page: &PageInstance) {
        let lxapp_arc = self.clone_arc();
        page.start_webview(move |page| {
            let lxapp_arc = lxapp_arc.clone();
            let page_clone = page.clone();
            async move {
                // Ensure PageSvc exists before loading HTML (for both regular and plugin pages)
                let (ack_tx, ack_rx) = oneshot::channel::<Result<(), String>>();
                lxapp_arc
                    .executor
                    .create_page_svc_with_ack(
                        lxapp_arc.clone(),
                        page_clone.path(),
                        Some(page_clone.instance_id_string()),
                        ack_tx,
                    )
                    .map_err(|e| e.to_string())?;

                ack_rx
                    .await
                    .map_err(|e| format!("PageInstance service creation channel closed: {}", e))?
                    .map_err(|e| format!("PageInstance service creation failed: {}", e))?;

                page_clone
                    .reload_view()
                    .map_err(|e| format!("Failed to load HTML for page: {}", e))
            }
        });
    }

    /// Pin tab pages as path singletons: switchTab returns to the warm
    /// instance, so it must stay resolvable while off the stack.
    fn pin_if_tabbar_page(&self, page: &PageInstance, path: &str) {
        if self
            .get_tabbar()
            .is_some_and(|tabbar| tabbar.is_tabbar_page(path))
        {
            self.pin_page_path(page);
        }
    }

    /// Get existing page or create a new one. Resolution never mints a
    /// duplicate for a route that is already live — navigation entry points
    /// use `create_page_for_entry` for that.
    pub fn get_or_create_page(&self, url: &str) -> PageInstance {
        let resolved = self.resolve_entry_route(url);
        let path = resolved.internal_path();
        let query = resolved.query.unwrap_or_default();

        if let Some(page) = self.get_page(&path) {
            page.take_requested_query(query);
            return page;
        }

        let candidate = self.mint_page_instance(&path);

        // Double-checked under the state lock: a concurrent navigation may
        // have created this route's instance while the candidate was built.
        let (page, created) = {
            let state = self.state.lock().unwrap();
            let mut pages_by_id = state.pages_by_id.lock().unwrap();
            let existing = pages_by_id
                .values()
                .find(|page| !page.is_isolated() && page.path() == path)
                .cloned();
            if let Some(page) = existing {
                (page, false)
            } else {
                pages_by_id.insert(candidate.instance_id_string(), candidate.clone());
                (candidate, true)
            }
        };

        self.pin_if_tabbar_page(&page, &path);
        self.evict_inactive_pages_if_needed(&page);
        page.set_query(query);
        if created {
            self.start_page_instance(&page);
        }
        page
    }

    /// Resolve the instance a navigation entry lands on. Unlike
    /// `get_or_create_page`, a route whose instances are all on the stack gets
    /// a fresh instance — two stack entries never share one — which is what
    /// lets the same route appear on the stack twice.
    pub fn create_page_for_entry(&self, url: &str) -> PageInstance {
        let page = self.resolve_page_for_entry(url);
        page.mark_entering();
        page
    }

    fn resolve_page_for_entry(&self, url: &str) -> PageInstance {
        let resolved = self.resolve_entry_route(url);
        let path = resolved.internal_path();
        let query = resolved.query.unwrap_or_default();

        // Path-pinned singletons (tab pages, headless services) always
        // re-enter their warm instance.
        if let Some(page) = self.pinned_page(&path) {
            page.take_requested_query(query);
            return page;
        }

        // A parked off-stack instance is the warm re-entry path: adopt the
        // most recently active one instead of cold-creating a WebView.
        if let Some(page) = self.most_recent_off_stack_page(&path) {
            page.set_query(query);
            return page;
        }

        let page = self.mint_page_instance(&path);
        {
            let state = self.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .insert(page.instance_id_string(), page.clone());
        }
        self.pin_if_tabbar_page(&page, &path);
        self.evict_inactive_pages_if_needed(&page);
        page.set_query(query);
        page.mark_entering();
        self.start_page_instance(&page);
        page
    }

    /// Check if we need to evict pages before creating new ones
    /// Evict when page count exceeds: tabbar_items + PAGE_STACK_MAX
    fn should_evict_pages(&self) -> bool {
        let state = self.state.lock().unwrap();
        // Isolated surface pages have their own lifecycle and budget.
        let page_count = state
            .pages_by_id
            .lock()
            .unwrap()
            .values()
            .filter(|page| !page.is_isolated())
            .count();

        let max_allowed = if let Some(ref tabbar) = state.tabbar {
            tabbar.items.len() + PAGE_STACK_MAX
        } else {
            PAGE_STACK_MAX
        };

        page_count > max_allowed
    }

    /// Evict least recently used pages when memory is full; never `entering`, which is about to
    /// go on the stack.
    fn evict_inactive_pages_if_needed(&self, entering: &PageInstance) {
        if !self.should_evict_pages() {
            return;
        }

        let state = self.state.lock().unwrap();
        let mut pages_by_id = state.pages_by_id.lock().unwrap();

        let protected_ids: std::collections::HashSet<String> = {
            let mut protected = state
                .page_stack
                .lock()
                .unwrap()
                .iter()
                .cloned()
                .collect::<std::collections::HashSet<_>>();
            if let Ok(pins) = state.path_pins.lock() {
                protected.extend(pins.values().cloned());
            }
            protected.insert(entering.instance_id_string());
            protected
        };

        let mut oldest_time: Option<Instant> = None;
        let mut oldest_id: Option<String> = None;

        for (id, page) in pages_by_id.iter() {
            // Isolated surface pages have their own dispose lifecycle.
            if page.is_isolated() || protected_ids.contains(id) {
                continue;
            }
            if let Some(last_active) = page.get_last_active_time()
                && oldest_time.is_none_or(|old| last_active < old)
            {
                oldest_time = Some(last_active);
                oldest_id = Some(id.clone());
            }
        }

        if let Some(id) = oldest_id
            && let Some(removed_page) = pages_by_id.remove(&id)
        {
            removed_page.cancel_bridge_work();
            let _ = self
                .executor
                .terminate_page_svc(self.clone_arc(), removed_page.path(), Some(id.clone()))
                .map_err(|e| {
                    warn!("Failed to request page termination: {}", e)
                        .with_appid(self.appid.clone())
                        .with_path(removed_page.path())
                });
            state
                .page_instance_runtime
                .lock()
                .unwrap()
                .remove(id.as_str());
            #[cfg(feature = "webview")]
            let webview = removed_page.webview();
            removed_page.detach_webview();
            #[cfg(feature = "webview")]
            if let Some(webview) = webview {
                destroy_webview_if_matches(&removed_page.webtag(), &webview);
            }
            info!("Evicted inactive page: {}", removed_page.path()).with_appid(self.appid.clone());
        }
    }

    /// The lxapp's window closes. Its pages stay warm, but a return starts at the first page: what
    /// native code gave the others ends here, as it does by Back. Tab pages wait for a switch back.
    pub(crate) fn leave_page_stack(&self) -> Result<(), lingxia_error::Error> {
        let pages = self.get_page_stack_pages();
        self.clear_page_stack()?;
        let first = self.config().get_initial_route();
        let first = self.get_page(&self.resolve_entry_route(&first).internal_path());
        let returns_to = |page: &PageInstance| {
            first
                .as_ref()
                .is_some_and(|first| first.instance_id() == page.instance_id())
        };
        for page in pages {
            if !returns_to(&page) && !page.is_tabbar_page() {
                page.end_entry();
            }
        }
        Ok(())
    }

    /// Clear the page navigation stack
    /// This removes all pages from the navigation history
    pub(crate) fn clear_page_stack(&self) -> Result<(), lingxia_error::Error> {
        {
            let state = self.state.lock().unwrap();
            let cleared: Vec<String> = state.page_stack.lock().unwrap().drain(..).collect();
            let pages_by_id = state.pages_by_id.lock().unwrap();
            for id in cleared {
                if let Some(page) = pages_by_id.get(&id) {
                    page.set_reset_root(false);
                }
            }
        }
        self.check_plugin_flow_after_stack_shrink(0);
        Ok(())
    }

    /// A navigation a later reLaunch overtook on its way to the platform: that one presents
    /// the app, so a reLaunch or tab switch is done where it went; a push, a replace or a
    /// plugin open is cancelled, its page never shown. `target` leaves the stack it may have
    /// reached last, and ends if it outlived the reLaunch without being its page.
    pub(crate) fn settle_overtaken_navigation(
        &self,
        target: PageInstance,
        nav_type: crate::page::NavigationType,
    ) -> Result<PageInstance, lingxia_error::Error> {
        use crate::lifecycle::PageLifecycleEvent;
        use crate::page::NavigationType;
        let target_id = target.instance_id_string();
        let current = self.current_page().ok();
        let is_current = current
            .as_ref()
            .is_some_and(|page| page.instance_id_string() == target_id);
        if !is_current {
            self.drop_from_page_stack(&target_id);
            if self.get_page_by_instance_id_str(&target_id).is_some() {
                if target.owes_on_unload() {
                    target.dispatch_lifecycle_event(PageLifecycleEvent::OnUnload);
                }
                self.remove_pages(&[target_id]);
            }
        }
        let landed = self.current_page().ok();
        if let Some(landed) = &landed {
            let path = landed.path();
            self.with_tabbar_mut(|t| {
                match t.find_index_by_path(&path) {
                    Some(index) => t.set_selected_index(index),
                    None => t.clear_selected_index(),
                };
            });
            self.sync_host_ui();
            self.publish_current_page();
        }
        match nav_type {
            NavigationType::Launch | NavigationType::SwitchTab => {
                // The reLaunch may not have put its page up yet; this one is done either way.
                Ok(landed.unwrap_or(target))
            }
            _ => Err(lingxia_error::Error::aborted(
                "the navigation was overtaken by a reLaunch",
            )),
        }
    }

    /// Drop one instance's entry from the navigation stack, wherever it is.
    pub(crate) fn drop_from_page_stack(&self, instance_id: &str) {
        let new_len = {
            let state = self.state.lock().unwrap();
            let new_len = {
                let mut stack = state.page_stack.lock().unwrap();
                stack.retain(|id| id != instance_id);
                stack.len()
            };
            if let Some(page) = state.pages_by_id.lock().unwrap().get(instance_id) {
                page.set_reset_root(false);
            }
            new_len
        };
        self.check_plugin_flow_after_stack_shrink(new_len);
    }

    /// Push a page instance onto the navigation stack.
    pub(crate) fn push_to_page_stack(
        &self,
        page: &PageInstance,
    ) -> Result<(), lingxia_error::Error> {
        self.push_page_stack_entry(page, false)
    }

    pub(crate) fn push_reset_root_to_page_stack(
        &self,
        page: &PageInstance,
    ) -> Result<(), lingxia_error::Error> {
        self.push_page_stack_entry(page, true)
    }

    fn push_page_stack_entry(
        &self,
        page: &PageInstance,
        from_reset: bool,
    ) -> Result<(), lingxia_error::Error> {
        let state = self.state.lock().unwrap();
        let mut stack = state.page_stack.lock().unwrap();

        // Navigation preflight normally catches this before any page state is
        // mutated. Keep the stack primitive strict as a final invariant guard.
        if stack.len() >= PAGE_STACK_MAX {
            return Err(lingxia_error::Error::new(
                lingxia_error::code::QUOTA,
                format!("Page stack is full (capacity: {PAGE_STACK_MAX})"),
            ));
        }

        // Only a reset installing an empty stack's root marks the page; other entries clear it.
        page.set_reset_root(from_reset && stack.is_empty());
        // Add to the back of the stack (most recent)
        stack.push_back(page.instance_id_string());

        Ok(())
    }

    /// Remove the most recent entry from the navigation stack and return its
    /// instance, when it is still alive.
    pub(crate) fn pop_from_page_stack(&self) -> Option<PageInstance> {
        let (page, new_len) = {
            let state = self.state.lock().unwrap();
            let mut stack = state.page_stack.lock().unwrap();
            let id = stack.pop_back()?;
            let new_len = stack.len();
            let page = state.pages_by_id.lock().unwrap().get(&id).cloned();
            if let Some(ref page) = page {
                page.set_reset_root(false);
            }
            (page, new_len)
        };
        self.check_plugin_flow_after_stack_shrink(new_len);
        page
    }

    /// Remove specific page instances and terminate their PageSvc.
    pub fn remove_pages(&self, instance_ids: &[String]) {
        let mut removed = Vec::new();
        if let Ok(state) = self.state.lock() {
            // Drop the ids from the stack in the same critical section. A
            // caller that reads the stack head while it still names a removed
            // instance cannot resolve it, and the callers here only clear the
            // stack afterwards, in a lock acquisition of their own.
            state
                .page_stack
                .lock()
                .unwrap()
                .retain(|entry| !instance_ids.iter().any(|id| id == entry));
            let mut pages_by_id = state.pages_by_id.lock().unwrap();
            for id in instance_ids {
                if let Some(page) = pages_by_id.remove(id) {
                    removed.push(page.clone());
                    let _ = self
                        .executor
                        .terminate_page_svc(self.clone_arc(), page.path(), Some(id.clone()))
                        .map_err(|e| {
                            warn!("Failed to request page termination: {}", e)
                                .with_appid(self.appid.clone())
                                .with_path(page.path())
                        });
                    state
                        .page_instance_runtime
                        .lock()
                        .unwrap()
                        .remove(id.as_str());
                    if let Ok(mut pins) = state.path_pins.lock() {
                        pins.retain(|_, pinned| pinned != id);
                    }
                }
            }
        }
        // After the map removal, so a call racing this cannot re-create the page's state.
        crate::host::page_state::clear_page_states(instance_ids);
        // A platform view holds its page, so dropping the map entry alone never frees it.
        for page in removed {
            page.detach_webview();
        }
        self.check_plugin_flow_after_stack_shrink(self.get_page_stack_size());
    }

    /// Get the current page stack size
    pub(crate) fn get_page_stack_size(&self) -> usize {
        self.state.lock().unwrap().page_stack.lock().unwrap().len()
    }

    /// Instance ids on the navigation stack, oldest → newest.
    pub fn get_page_stack(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .page_stack
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect()
    }

    /// Whether a browser start page instance lives; one holds its session open.
    pub(crate) fn has_live_browser_start_instance(&self) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        let starts: Vec<String> = state
            .page_instance_runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .filter(|(_, record)| {
                matches!(&record.owner, PageOwner::Scene(scene) if scene.0 == BROWSER_START_SCENE)
            })
            .map(|(id, _)| id.clone())
            .collect();
        let pages = state
            .pages_by_id
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        starts.iter().any(|id| pages.contains_key(id))
    }

    /// Every live page instance, including surface-owned pages that are not on
    /// the navigation stack. App-wide state has to reach all of them.
    pub fn live_page_instances(&self) -> Vec<PageInstance> {
        let Ok(state) = self.state.lock() else {
            return Vec::new();
        };
        let Ok(pages) = state.pages_by_id.lock() else {
            return Vec::new();
        };
        pages.values().cloned().collect()
    }

    /// Send every live page's View this lxapp's adaptive context — the JSON
    /// the Logic `page.env` event was just sent — after it changed. A page whose
    /// bridge is not up yet gets it once it is.
    pub fn push_surface_context_to_views(&self, context_json: &str, revision: u64) {
        for page in self.live_page_instances() {
            page.push_surface_context_value(context_json, revision);
        }
        // The capsule's place over the page moves with the window's size.
        if let Ok(page) = self.current_page() {
            let revision = self.next_page_chrome_revision();
            let app = self.clone_arc();
            std::mem::drop(crate::executor::spawn(async move {
                if let Err(err) = app.publish_realized_page_chrome(&page, revision).await {
                    warn!("Failed to publish Page Chrome after a resize: {}", err)
                        .with_appid(app.appid.clone());
                }
            }));
        }
    }

    /// Live instances on the navigation stack, oldest → newest.
    pub fn get_page_stack_pages(&self) -> Vec<PageInstance> {
        let state = self.state.lock().unwrap();
        let pages_by_id = state.pages_by_id.lock().unwrap();
        state
            .page_stack
            .lock()
            .unwrap()
            .iter()
            .filter_map(|id| pages_by_id.get(id).cloned())
            .collect()
    }

    /// The pages a reLaunch retires: every page's instance.
    ///
    /// The stack, oldest first, then every page parked off it — warm tab
    /// pages, pages left by navigateBack — are removed outright, so the
    /// target and any page entered later open as a new instance with a fresh
    /// Logic page object, document and `onLoad`. Surface-isolated pages
    /// belong to their surfaces and pinned headless services to their
    /// owners; both are left alone.
    pub(crate) fn relaunch_retirees(&self) -> Vec<PageInstance> {
        let tabbar = self.get_tabbar();
        let state = self.state.lock().unwrap();
        let pages_by_id = state.pages_by_id.lock().unwrap();
        let stack: Vec<String> = state.page_stack.lock().unwrap().iter().cloned().collect();
        let pinned: std::collections::HashSet<String> = state
            .path_pins
            .lock()
            .map(|pins| pins.values().cloned().collect())
            .unwrap_or_default();
        let mut retire: Vec<PageInstance> = stack
            .iter()
            .filter_map(|id| pages_by_id.get(id).cloned())
            .collect();
        let mut parked: Vec<(&String, &PageInstance)> = pages_by_id
            .iter()
            .filter(|(id, page)| {
                let headless_service = pinned.contains(*id)
                    && !tabbar
                        .as_ref()
                        .is_some_and(|tabbar| tabbar.is_tabbar_page(&page.path()));
                !page.is_isolated() && !stack.contains(*id) && !headless_service
            })
            .collect();
        parked.sort_by_key(|(id, _)| (*id).clone());
        retire.extend(parked.into_iter().map(|(_, page)| page.clone()));
        retire
    }

    /// Peek at the current page's instance id without removing it.
    /// Route path of the current page (stack top), when non-empty. The stack
    /// itself stores instance ids; every external caller wants the route.
    pub fn peek_current_page(&self) -> Option<String> {
        self.peek_current_page_path()
    }

    /// Route path of the current page, when the stack is non-empty.
    pub fn peek_current_page_path(&self) -> Option<String> {
        self.current_page().ok().map(|page| page.path())
    }

    /// reLaunch from any entry point. It resolves the target only after every
    /// instance is retired, so callers must not create the target page first.
    pub fn relaunch(&self, target_url: &str) -> Result<PageInstance, lingxia_error::Error> {
        let current = self
            .current_page()
            // An app whose initial page has not reached the stack yet.
            .unwrap_or_else(|_| self.get_or_create_page(target_url));
        current.relaunch_to_url(target_url)
    }

    /// Route paths on the navigation stack, oldest → newest.
    pub fn get_page_stack_paths(&self) -> Vec<String> {
        self.get_page_stack_pages()
            .iter()
            .map(|page| page.path())
            .collect()
    }

    /// Return the current visible page or an error when the page stack is empty.
    ///
    /// The stack head and the instance map are read under one lock: reading
    /// them separately let a concurrent teardown land in between, so a caller
    /// saw an id the map had already dropped.
    pub fn current_page(&self) -> Result<PageInstance, lingxia_error::Error> {
        let state = self.state.lock().unwrap();
        let id = state
            .page_stack
            .lock()
            .unwrap()
            .back()
            .cloned()
            .ok_or_else(|| lingxia_error::Error::internal("No current page"))?;
        state
            .pages_by_id
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or_else(|| {
                lingxia_error::Error::internal(format!("Current page instance not found: {id}"))
            })
    }

    /// WebView key of the current page, whose window owns a system dialog.
    pub fn dialog_owner(&self) -> Option<String> {
        self.current_page()
            .ok()
            .map(|page| page.webtag().key().to_string())
    }

    /// Return a page by path or an error when that page is not currently alive.
    pub fn require_page(&self, path: &str) -> Result<PageInstance, lingxia_error::Error> {
        self.get_page(path).ok_or_else(|| {
            lingxia_error::Error::internal(format!("PageInstance not found: {}", path))
        })
    }

    /// Snapshot every live page instance, including isolated surface pages.
    pub fn page_instance_runtime_info(&self) -> Vec<PageInstanceRuntimeInfo> {
        let (pages, records, stack) = match self.state.lock() {
            Ok(state) => {
                let pages = state
                    .pages_by_id
                    .lock()
                    .map(|pages| pages.values().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                let records = state
                    .page_instance_runtime
                    .lock()
                    .map(|records| records.clone())
                    .unwrap_or_default();
                let stack = state
                    .page_stack
                    .lock()
                    .map(|stack| stack.iter().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                (pages, records, stack)
            }
            Err(_) => return Vec::new(),
        };

        let stack_instances = stack
            .iter()
            .enumerate()
            .map(|(index, instance_id)| (instance_id.clone(), index))
            .collect::<HashMap<_, _>>();
        let current_id = stack_instances
            .iter()
            .max_by_key(|(_, index)| *index)
            .map(|(id, _)| id.clone());

        let mut infos = pages
            .into_iter()
            .map(|page| {
                let instance_id = page.instance_id_string();
                let record = records.get(&instance_id);
                let state = page.automation_state();
                let current = current_id.as_deref() == Some(instance_id.as_str());
                PageInstanceRuntimeInfo {
                    instance_id: instance_id.clone(),
                    name: record
                        .and_then(|record| record.page.definition.name.clone())
                        .or_else(|| self.page_definition_for_resolved_path(&page.path()).name),
                    path: page.path(),
                    query: state.query.clone(),
                    owner: record
                        .map(|record| record.owner.clone())
                        .unwrap_or(PageOwner::Host),
                    presentation: record
                        .map(|record| record.surface)
                        .unwrap_or(PresentationKind::Window),
                    lifecycle: effective_page_instance_lifecycle(
                        record.map(|record| record.lifecycle),
                        current,
                        state.lifecycle,
                        state.webview_attached,
                    )
                    .to_string(),
                    stack_index: stack_instances.get(&instance_id).copied(),
                    current,
                    state,
                }
            })
            .collect::<Vec<_>>();
        infos.sort_by(|left, right| {
            left.stack_index
                .is_none()
                .cmp(&right.stack_index.is_none())
                .then_with(|| left.stack_index.cmp(&right.stack_index))
                .then_with(|| left.path.cmp(&right.path))
                .then_with(|| left.instance_id.cmp(&right.instance_id))
        });
        infos
    }

    pub(crate) fn recover_terminated_renderers(&self) {
        if !self.shown.load(Ordering::SeqCst)
            || !matches!(
                self.status(),
                LxAppSessionStatus::Opened | LxAppSessionStatus::Opening
            )
        {
            return;
        }
        let pages: Vec<_> = self
            .live_page_instances()
            .into_iter()
            .filter(|page| page.needs_renderer_recovery())
            .collect();
        if pages.is_empty() {
            return;
        }
        #[cfg(target_vendor = "apple")]
        for page in pages {
            if let Err(error) = page.recover_renderer() {
                warn!("Failed to recover page renderer: {error}")
                    .with_appid(self.appid.clone())
                    .with_path(page.path());
            }
        }
        // Android explicitly forbids reusing a terminated WebView. Reopening
        // the session also replaces cached tabs and surface-owned WebViews that
        // shared its renderer; restart() coalesces their termination callbacks.
        #[cfg(not(target_vendor = "apple"))]
        if let Err(error) = self.restart() {
            warn!("Failed to restart after renderer termination: {error}")
                .with_appid(self.appid.clone());
        }
    }

    /// Notify the AppService (logic.js layer) with a built-in event and optional JSON payload.
    pub fn appservice_notify(
        &self,
        event: AppServiceEvent,
        payload_json: Option<String>,
    ) -> Result<(), lingxia_error::Error> {
        self.notify_app_service(event, payload_json, false)
    }

    /// Opens this app's one native modal picker, holding back host-window focus reports until the
    /// guard drops. A second while one is open fails with `E_INVALID_STATE` `pickerOpen`:
    /// platforms would stack it on the first or leave one of them unanswered.
    pub fn begin_modal_picker(&self) -> Result<ModalPickerGuard, lingxia_error::Error> {
        if !self.host_focus.begin_picker() {
            return Err(
                lingxia_error::Error::invalid_state("a system picker is already open")
                    .with_reason("pickerOpen"),
            );
        }
        Ok(ModalPickerGuard {
            lxapp: self.clone_arc(),
        })
    }

    /// Updates whether the host window presenting this app holds OS input focus.
    pub fn set_host_window_focused(&self, focused: bool) {
        if let Some(focused) = self.host_focus.observe(focused) {
            self.notify_host_focus(focused);
        }
    }

    fn notify_host_focus(&self, focused: bool) {
        let payload = if focused { "true" } else { "false" }.to_string();
        let _ = self.appservice_notify(AppServiceEvent::OnFocusChange, Some(payload));
    }

    /// `reveal`: the show a closing main sends the lxapp it leaves in front.
    ///
    /// A desktop main that comes in front where nobody can see it hears of it once it can be
    /// seen, with what it was opened with.
    pub(crate) fn notify_app_service(
        &self,
        event: AppServiceEvent,
        payload_json: Option<String>,
        reveal: bool,
    ) -> Result<(), lingxia_error::Error> {
        if !matches!(event, AppServiceEvent::OnShow) || !self.is_desktop_main() {
            return self.tell_app_service(event, payload_json, reveal);
        }
        let by_host = event_field(payload_json.as_deref(), "source").as_deref() == Some("host");
        if by_host && self.is_behind_another_main() {
            return Ok(());
        }
        let by_open = !by_host && !reveal;
        let shows = {
            // Locked while looking, so that a window seen meanwhile finds what is held.
            let mut held = self.held_shows();
            if self.enters_unseen() {
                if by_open {
                    *held = join_shows(std::mem::take(&mut *held), payload_json);
                    self.open_settled();
                    self.mark_hidden();
                }
                return Ok(());
            }
            std::mem::take(&mut *held)
        };
        if shows.is_empty() {
            return self.tell_app_service(event, payload_json, reveal);
        }
        let shows = match by_open {
            true => join_shows(shows, payload_json),
            false => shows,
        };
        for show in shows {
            self.tell_app_service(AppServiceEvent::OnShow, Some(show), false)?;
        }
        if !by_open {
            crate::lxapp::notify_current_page_host_visibility(&self.appid, true);
        }
        Ok(())
    }

    pub(crate) fn held_shows(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.held_shows.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// It was opened and has yet to hear of it, because nobody could see it.
    pub(crate) fn holds_show(&self) -> bool {
        !self.held_shows().is_empty()
    }

    fn tell_app_service(
        &self,
        event: AppServiceEvent,
        payload_json: Option<String>,
        reveal: bool,
    ) -> Result<(), lingxia_error::Error> {
        let mut payload_json = payload_json;
        let mut returns = false;
        match event {
            AppServiceEvent::OnHide => {
                let closes =
                    event_field(payload_json.as_deref(), "reason").as_deref() == Some("close");
                // Whoever switches a desktop's main says so, and the host reports the page it
                // took down as well.
                if !closes && !self.is_shown() && self.has_desktop_window() {
                    return Ok(());
                }
                // On a desktop the page hides before its lxapp and shows after it, whoever
                // switches: see `holds_page_show`.
                if !closes && self.is_desktop_main() {
                    crate::lxapp::notify_current_page_host_visibility(&self.appid, false);
                }
                self.mark_hidden();
            }
            AppServiceEvent::OnShow => {
                // A host can report a page as shown behind a browser tab or in a minimized window.
                let by_host =
                    event_field(payload_json.as_deref(), "source").as_deref() == Some("host");
                if by_host && (self.is_behind_another_main() || self.is_in_window_out_of_sight()) {
                    return Ok(());
                }
                let opened = self.open_shown.load(Ordering::SeqCst);
                match self.foreground_show(payload_json.as_deref(), reveal) {
                    ForegroundShow::Drop => {
                        self.tell_due_page_show();
                        return Ok(());
                    }
                    ForegroundShow::Repeat => payload_json = payload_json.map(mark_repeat),
                    ForegroundShow::New => returns = opened && !by_host && self.is_desktop_main(),
                }
                self.recover_terminated_renderers();
            }
            _ => {}
        }
        let quiet = !self.logic_enabled() || self.status() == LxAppSessionStatus::Restarting;
        let told = if quiet {
            Ok(())
        } else {
            self.executor
                .call_app_service_event(self.clone_arc(), event, payload_json)
        };
        // Its page stayed mounted behind the other main, so the host has no show of it to report.
        if returns {
            crate::lxapp::notify_current_page_host_visibility(&self.appid, true);
        } else if matches!(event, AppServiceEvent::OnShow) {
            self.tell_due_page_show();
        }
        told
    }

    fn tell_due_page_show(&self) {
        if self.page_show_due.swap(false, Ordering::SeqCst) {
            crate::lxapp::notify_current_page_host_visibility(&self.appid, true);
        }
    }

    /// Back to the topmost instance of `url`'s page on the stack, closing the pages above it as
    /// a back by that many does (their results settle canceled); `url`'s params become its
    /// params and reach the `onShow` that reveals it. `false` when no instance is on the stack:
    /// the caller opens one.
    pub fn reuse_page(&self, url: &str) -> Result<bool, lingxia_error::Error> {
        let resolved = self.resolve_entry_route(url);
        let path = resolved.internal_path().to_string();
        let pages = self.get_page_stack_pages();
        let paths: Vec<String> = pages.iter().map(|page| page.path()).collect();
        let params = crate::startup::parse_query_string(&resolved.query.unwrap_or_default())
            .ok()
            .filter(|params| params.as_object().is_some_and(|p| !p.is_empty()));
        let Some(plan) = reuse_plan(&paths, &path, params.is_some()) else {
            return Ok(false);
        };
        let target = &pages[pages.len() - 1 - plan.depth()];
        target.hand_off(params);
        match plan {
            ReusePlan::Stay => {}
            ReusePlan::ShowAgain => {
                target.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnShow);
                self.publish_current_page();
            }
            ReusePlan::Back(depth) => self.current_page()?.navigate_back(depth as u32)?,
        }
        Ok(true)
    }

    /// Reuse within the active plugin flow's contiguous stack segment `[base_stack_len..]`.
    pub fn reuse_plugin_page(
        &self,
        plugin_id: &str,
        url: &str,
    ) -> Result<bool, lingxia_error::Error> {
        let base = self.plugin_flow_base_index(plugin_id)?;
        let resolved = self.resolve_entry_route(url);
        let path = resolved.internal_path().to_string();
        let pages = self.get_page_stack_pages();
        if pages.len() <= base {
            return Ok(false);
        }
        let flow_pages = &pages[base..];
        let paths: Vec<String> = flow_pages.iter().map(|page| page.path()).collect();
        let params = crate::startup::parse_query_string(&resolved.query.unwrap_or_default())
            .ok()
            .filter(|params| params.as_object().is_some_and(|p| !p.is_empty()));
        let Some(plan) = reuse_plan(&paths, &path, params.is_some()) else {
            return Ok(false);
        };
        let target = &flow_pages[flow_pages.len() - 1 - plan.depth()];
        target.hand_off(params);
        match plan {
            ReusePlan::Stay => {}
            ReusePlan::ShowAgain => {
                target.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnShow);
                self.publish_current_page();
            }
            ReusePlan::Back(depth) => self.current_page()?.navigate_back(depth as u32)?,
        }
        Ok(true)
    }

    /// Report the stack top to `lx.nav.current` when it changed. Called once at the end of each
    /// navigation, so a back over several pages reports only where it lands.
    pub(crate) fn publish_current_page(&self) {
        let Ok(top) = self.current_page() else {
            return;
        };
        let top_path = top.path();
        if let Some((plugin_id, _)) = crate::plugin::parse_plugin_page_path(&top_path) {
            let instance = top.instance_id_string();
            let value = serde_json::json!({
                "page": self.page_or_plugin_name_by_path(&top_path),
                "params": top.automation_state().query,
            });
            let revision = {
                let mut map = self
                    .plugin_nav_currents
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let current = map.entry(plugin_id.clone()).or_default();
                if !current.update(instance, value.clone()) {
                    return;
                }
                current.revision
            };
            let event_name = format!("{}::{plugin_id}", crate::NAV_CURRENT_CHANGE_EVENT);
            crate::publish_app_event(
                &self.appid,
                &event_name,
                Some(serde_json::json!({ "revision": revision, "current": value }).to_string()),
            );
            return;
        }

        // Clear any plugin `lx.nav.current` values when back on a host page.
        let cleared_plugins: Vec<(String, u64)> = {
            let mut map = self
                .plugin_nav_currents
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mut out = Vec::new();
            for (plugin_id, state) in map.iter_mut() {
                if state.value.as_ref().is_some_and(|v| !v.is_null()) {
                    state.instance = None;
                    state.value = Some(serde_json::Value::Null);
                    state.revision += 1;
                    out.push((plugin_id.clone(), state.revision));
                }
            }
            out
        };
        for (plugin_id, revision) in cleared_plugins {
            let event_name = format!("{}::{plugin_id}", crate::NAV_CURRENT_CHANGE_EVENT);
            crate::publish_app_event(
                &self.appid,
                &event_name,
                Some(
                    serde_json::json!({ "revision": revision, "current": serde_json::Value::Null })
                        .to_string(),
                ),
            );
        }

        let instance = top.instance_id_string();
        let value = serde_json::json!({
            "page": self.config().page_name_by_path(&top_path),
            "params": top.automation_state().query,
        });
        let revision = {
            let mut current = self.nav_current.lock().unwrap_or_else(|e| e.into_inner());
            if !current.update(instance, value.clone()) {
                return;
            }
            current.revision
        };
        crate::publish_app_event(
            &self.appid,
            crate::NAV_CURRENT_CHANGE_EVENT,
            Some(serde_json::json!({ "revision": revision, "current": value }).to_string()),
        );
    }

    /// `lx.nav.current` as last reported, with its revision; `null` before the first page.
    pub fn nav_current(&self) -> (u64, serde_json::Value) {
        let current = self.nav_current.lock().unwrap_or_else(|e| e.into_inner());
        (
            current.revision,
            current.value.clone().unwrap_or(serde_json::Value::Null),
        )
    }

    pub fn plugin_nav_current(&self, plugin_id: &str) -> (u64, serde_json::Value) {
        let map = self
            .plugin_nav_currents
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match map.get(plugin_id) {
            Some(current) => (
                current.revision,
                current.value.clone().unwrap_or(serde_json::Value::Null),
            ),
            None => (0, serde_json::Value::Null),
        }
    }
}

/// What `lx.nav.current` last reported.
#[derive(Debug, Default)]
pub(crate) struct NavCurrent {
    revision: u64,
    instance: Option<String>,
    value: Option<serde_json::Value>,
}

impl NavCurrent {
    /// Record the stack top; true when it differs from the last one reported.
    fn update(&mut self, instance: String, value: serde_json::Value) -> bool {
        if self.instance.as_deref() == Some(instance.as_str())
            && self.value.as_ref() == Some(&value)
        {
            return false;
        }
        self.instance = Some(instance);
        self.value = Some(value);
        self.revision += 1;
        true
    }
}

#[derive(Debug, PartialEq)]
enum ReusePlan {
    /// Already on top and no params: nothing moves and nothing is shown.
    Stay,
    /// Already on top with params: shown again with them, without a navigation.
    ShowAgain,
    /// Close this many pages above it.
    Back(usize),
}

impl ReusePlan {
    fn depth(&self) -> usize {
        match self {
            Self::Stay | Self::ShowAgain => 0,
            Self::Back(depth) => *depth,
        }
    }
}

/// How a reuse reaches the topmost stack entry on `path`; `None` when none is on the stack.
fn reuse_plan(stack_paths: &[String], path: &str, carries_params: bool) -> Option<ReusePlan> {
    match stack_paths.iter().rev().position(|entry| entry == path)? {
        0 if carries_params => Some(ReusePlan::ShowAgain),
        0 => Some(ReusePlan::Stay),
        depth => Some(ReusePlan::Back(depth)),
    }
}

fn isolated_page_waits_for_page_service(logic_enabled: bool) -> bool {
    // Shape C has no AppService or PageSvc. Its surface-owned View must load as
    // soon as the WebView exists instead of waiting on a service that cannot be
    // created.
    logic_enabled
}

fn effective_page_instance_lifecycle(
    recorded: Option<PageInstanceLifecycleState>,
    current: bool,
    page_lifecycle: &str,
    webview_attached: bool,
) -> &'static str {
    if current {
        return PageInstanceLifecycleState::Visible.as_str();
    }
    if recorded == Some(PageInstanceLifecycleState::Hidden) || page_lifecycle == "onHide" {
        return PageInstanceLifecycleState::Hidden.as_str();
    }
    match recorded {
        Some(PageInstanceLifecycleState::Mounted) => PageInstanceLifecycleState::Mounted.as_str(),
        Some(PageInstanceLifecycleState::Visible) => PageInstanceLifecycleState::Visible.as_str(),
        Some(PageInstanceLifecycleState::Disposed) => PageInstanceLifecycleState::Disposed.as_str(),
        Some(PageInstanceLifecycleState::Created) | None if webview_attached => {
            PageInstanceLifecycleState::Mounted.as_str()
        }
        Some(PageInstanceLifecycleState::Created) | None => {
            PageInstanceLifecycleState::Created.as_str()
        }
        Some(PageInstanceLifecycleState::Hidden) => unreachable!("handled above"),
    }
}

fn normalize_page_path(path: &str) -> &str {
    path.trim_start_matches('/')
}

/// A compiled page's route without its `.js`: dev tools name a page by its route.
fn strip_extension(path: &str) -> &str {
    path.strip_suffix(".js").unwrap_or(path)
}

/// Find matching page in config, return with extension
fn find_matching_page_path<'a>(pages: &'a [String], path: &str) -> Option<&'a str> {
    let path = normalize_page_path(path);
    let path_no_ext = strip_extension(path);
    if let Some(exact) = pages.iter().find(|p| normalize_page_path(p) == path) {
        return Some(exact);
    }
    let mut candidates = pages
        .iter()
        .filter(|p| {
            let p = normalize_page_path(p);
            p == path || strip_extension(p) == path_no_ext
        })
        .map(|s| s.as_str());
    let candidate = candidates.next()?;
    candidates.next().is_none().then_some(candidate)
}

/// Why a page at `position` on a stack `depth` deep cannot close itself. A tab
/// page pushed over the root pops like any other page.
#[derive(Debug, PartialEq)]
enum Leave {
    Back,
    /// An earlier navigation closed it, so its result is settled; closing again does nothing.
    AlreadyClosed,
    Refused(&'static str),
}

/// A reopen this soon after the show that began a foreground belongs to that foreground.
const SAME_FOREGROUND: Duration = Duration::from_secs(2);
/// The `scene` of a show an App Link brought.
const APP_LINK_SCENE: u64 = 8003;

enum ForegroundShow {
    /// Starts a foreground, or a reopen while the app is in front.
    New,
    /// Repeats this foreground's show: not dispatched.
    Drop,
    /// A link reopen joining this foreground's show: `onOpen` runs, `onShow` does not run again.
    Repeat,
}

impl LxApp {
    /// `onShow` runs once per foreground. The host's foreground is dropped while the app is shown
    /// and before the session's open show, which carries the launch; a second open show is
    /// dropped; a reopen just after the foreground began joins it. A reveal is dropped while the
    /// app is shown, and a reopen that is not a link joining a reveal is dropped: both say the
    /// same page is in front again.
    fn foreground_show(&self, payload: Option<&str>, reveal: bool) -> ForegroundShow {
        let args = payload.and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok());
        let field = |name: &str| {
            args.as_ref()
                .and_then(|args| args.get(name))
                .and_then(|value| value.as_str())
                .map(str::to_owned)
        };
        let link = payload.is_some_and(is_link);
        let opened = self.open_shown.load(Ordering::SeqCst);
        let shown = opened && self.shown.load(Ordering::SeqCst);
        let verdict = match (field("source").as_deref(), field("reason").as_deref()) {
            (Some("host"), _) if shown || !opened => ForegroundShow::Drop,
            (_, Some("open")) if opened => ForegroundShow::Drop,
            _ if reveal && shown => ForegroundShow::Drop,
            (_, Some("switchBack")) if shown && self.foreground_age() < SAME_FOREGROUND => {
                if !link && self.foreground_revealed.load(Ordering::SeqCst) {
                    ForegroundShow::Drop
                } else {
                    ForegroundShow::Repeat
                }
            }
            _ => ForegroundShow::New,
        };
        if matches!(verdict, ForegroundShow::New) && !shown {
            *self
                .foreground_since
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
            self.foreground_revealed.store(reveal, Ordering::SeqCst);
        }
        if field("source").as_deref() != Some("host") {
            self.open_shown.store(true, Ordering::SeqCst);
            if !reveal {
                self.open_settled();
            }
        }
        self.shown.store(true, Ordering::SeqCst);
        verdict
    }

    /// Another main took this lxapp's place in front of a desktop window.
    pub(crate) fn leave_front(&self) {
        let args = crate::lifecycle::AppServiceEventArgs {
            source: crate::lifecycle::AppServiceEventSource::Lxapp,
            reason: crate::lifecycle::AppServiceEventReason::SwitchAway,
        }
        .to_json_string();
        let _ = self.appservice_notify(AppServiceEvent::OnHide, Some(args));
        crate::lxapp::notify_current_page_host_visibility(&self.appid, false);
    }

    /// Keeps the show of a desktop main's page for after the lxapp's own: an author sets state in
    /// the App's `onShow` and reads it in the page's, and a host reports the page as soon as it
    /// is up. [`Self::notify_app_service`] tells it.
    pub(crate) fn holds_page_show(&self, page: &PageInstance, visible: bool) -> bool {
        let in_front = self
            .current_page()
            .is_ok_and(|current| current.instance_id() == page.instance_id());
        if !in_front {
            return false;
        }
        let held = visible
            && (self.open_shown.load(Ordering::SeqCst) || self.holds_show())
            && !self.is_shown()
            && self.is_desktop_main();
        self.page_show_due.store(held, Ordering::SeqCst);
        // Shown in the meantime: whoever takes the mark tells the page.
        held && !(self.is_shown() && self.page_show_due.swap(false, Ordering::SeqCst))
    }

    /// This lxapp's main came to the front of a desktop window that can be seen.
    pub(crate) fn enter_front(&self) {
        // The one entrance an open causes is told by that open.
        if !self.open_settled() && self.is_opened() {
            self.show_revealed();
        }
    }

    /// The open under way told its show, ended without one, or caused its entrance: from here on
    /// a switch is told as any other. Returns whether one was under way.
    pub(crate) fn open_settled(&self) -> bool {
        self.show_due.swap(false, Ordering::SeqCst)
    }

    fn foreground_age(&self) -> Duration {
        self.foreground_since
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map_or(Duration::MAX, |since| since.elapsed())
    }
}

fn event_field(payload: Option<&str>, name: &str) -> Option<String> {
    let args = serde_json::from_str::<serde_json::Value>(payload?).ok()?;
    args.get(name)?.as_str().map(str::to_owned)
}

/// The shows to tell once an lxapp can be seen: every link, and of the other opens the last. The
/// first one told is the session's first where that was still held.
fn join_shows(held: Vec<String>, next: Option<String>) -> Vec<String> {
    let is_open =
        |show: &String| event_field(Some(show.as_str()), "reason").as_deref() == Some("open");
    let first_open = held.iter().any(is_open);
    let mut shows: Vec<String> = held.into_iter().filter(|show| is_link(show)).collect();
    shows.extend(next);
    if first_open
        && !shows.iter().any(is_open)
        && let Some(first) = shows.first_mut()
        && let Ok(serde_json::Value::Object(mut args)) = serde_json::from_str(first)
    {
        args.insert("reason".into(), "open".into());
        *first = serde_json::Value::Object(args).to_string();
    }
    shows
}

fn is_link(show: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(show)
        .is_ok_and(|args| args["scene"].as_u64() == Some(APP_LINK_SCENE))
}

/// Marks a reopen's show as part of a show already sent.
fn mark_repeat(json: String) -> String {
    match serde_json::from_str::<serde_json::Value>(&json) {
        Ok(serde_json::Value::Object(mut args)) => {
            args.insert("repeat".into(), serde_json::Value::Bool(true));
            serde_json::Value::Object(args).to_string()
        }
        _ => json,
    }
}

fn leave_outcome(position: Option<usize>, depth: usize, pinned: bool, closed: bool) -> Leave {
    match position {
        None | Some(0) if pinned => {
            Leave::Refused("a tab page cannot be closed; switch tabs instead")
        }
        None if closed => Leave::AlreadyClosed,
        None => Leave::Refused("this page is not on the page stack"),
        Some(0) => Leave::Refused("the root page cannot be closed"),
        Some(index) if index + 1 != depth => {
            Leave::Refused("only the top page can close itself; a page under it cannot yet")
        }
        Some(_) => Leave::Back,
    }
}

#[cfg(test)]
mod host_focus_tests {
    use super::HostFocus;
    use std::sync::atomic::Ordering;

    #[test]
    fn focus_lost_during_a_picker_is_reported_when_it_closes() {
        let focus = HostFocus::new();
        focus.begin_picker();
        assert_eq!(focus.observe(false), None);
        assert_eq!(focus.end_picker(), Some(false));
        assert!(!focus.reported.load(Ordering::Acquire));
    }

    #[test]
    fn focus_regained_during_a_picker_is_reported_when_it_closes() {
        let focus = HostFocus::new();
        assert_eq!(focus.observe(false), Some(false));
        focus.begin_picker();
        assert_eq!(focus.observe(true), None);
        assert_eq!(focus.end_picker(), Some(true));
        assert!(focus.reported.load(Ordering::Acquire));
    }

    #[test]
    fn a_pickers_own_focus_bounce_reports_nothing() {
        let focus = HostFocus::new();
        focus.begin_picker();
        assert_eq!(focus.observe(false), None);
        assert_eq!(focus.observe(true), None);
        assert_eq!(focus.end_picker(), None);
    }

    #[test]
    fn one_picker_at_a_time_until_it_closes() {
        let focus = HostFocus::new();
        assert!(focus.begin_picker());
        assert!(!focus.begin_picker(), "a second is refused");
        assert_eq!(focus.observe(false), None, "the first is still open");
        assert_eq!(focus.end_picker(), Some(false));
        assert_eq!(focus.end_picker(), None, "closing twice reports once");
        assert!(focus.begin_picker(), "the next opens once it closed");
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Leave, PAGE_STACK_MAX, PageInstanceLifecycleState, effective_page_instance_lifecycle,
        find_matching_page_path, isolated_page_waits_for_page_service, leave_outcome,
        validate_navigation_stack,
    };
    use crate::NavigationType;

    #[test]
    fn compiled_routes_resolve_from_extensionless_paths() {
        let pages = vec!["pages/home/index.js".to_string()];
        for path in ["pages/home/index", "/pages/home/index.js"] {
            assert_eq!(
                find_matching_page_path(&pages, path),
                Some("pages/home/index.js")
            );
        }
        let pages = vec![
            "pages/home/index.tsx".to_string(),
            "pages/home/index.js".to_string(),
        ];
        assert_eq!(
            find_matching_page_path(&pages, "pages/home/index.js"),
            Some("pages/home/index.js")
        );
        // A source extension is never stripped, so only the `.js` route answers.
        assert_eq!(
            find_matching_page_path(&pages, "pages/home/index"),
            Some("pages/home/index.js")
        );
        assert_eq!(
            find_matching_page_path(&pages, "pages/home/index.tsx"),
            Some("pages/home/index.tsx"),
            "a configured path matches itself"
        );
        let pages = vec!["pages/home/index".to_string()];
        assert_eq!(
            find_matching_page_path(&pages, "pages/home/index.tsx"),
            None
        );
    }

    #[test]
    fn automation_lifecycle_does_not_report_ready_pages_as_created() {
        assert_eq!(
            effective_page_instance_lifecycle(
                Some(PageInstanceLifecycleState::Created),
                true,
                "onReady",
                true,
            ),
            "visible"
        );
        assert_eq!(
            effective_page_instance_lifecycle(None, false, "onHide", true),
            "hidden"
        );
        assert_eq!(
            effective_page_instance_lifecycle(None, false, "onReady", true),
            "mounted"
        );
    }

    #[test]
    fn logic_disabled_isolated_page_does_not_wait_for_page_service() {
        assert!(!isolated_page_waits_for_page_service(false));
        assert!(isolated_page_waits_for_page_service(true));
    }

    fn navigation_reason(error: lingxia_error::Error) -> String {
        error.reason().unwrap().to_string()
    }

    #[test]
    fn navigation_preflight_rejects_a_pinned_singleton_already_on_the_stack() {
        let stack = vec!["home-instance".to_string(), "detail-instance".to_string()];

        let error = validate_navigation_stack(
            &stack,
            Some("home-instance"),
            "pages/home",
            NavigationType::Forward,
        )
        .unwrap_err();
        assert_eq!(navigation_reason(error), "tabAlreadyOpen");
    }

    #[test]
    fn navigation_preflight_allows_duplicate_routes_for_fresh_instances() {
        let stack = vec!["detail-1".to_string(), "detail-2".to_string()];

        validate_navigation_stack(&stack, None, "pages/detail", NavigationType::Forward).unwrap();
        validate_navigation_stack(&stack, None, "pages/detail", NavigationType::Replace).unwrap();
    }

    #[test]
    fn navigation_preflight_rejects_a_full_stack() {
        let stack = (0..PAGE_STACK_MAX)
            .map(|index| format!("instance-{index}"))
            .collect::<Vec<_>>();

        let error = validate_navigation_stack(&stack, None, "pages/new", NavigationType::Forward)
            .unwrap_err();
        assert_eq!(navigation_reason(error), "stackFull");
    }

    #[test]
    fn reuse_returns_to_the_topmost_instance_of_the_page() {
        use super::{ReusePlan, reuse_plan};
        let stack: Vec<String> = [
            "pages/home",
            "pages/cart",
            "pages/item",
            "pages/cart",
            "pages/pay",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        assert_eq!(
            reuse_plan(&stack, "pages/cart", false),
            Some(ReusePlan::Back(1)),
            "the upper of two, one page above it"
        );
        assert_eq!(
            reuse_plan(&stack, "pages/home", true),
            Some(ReusePlan::Back(4))
        );
        assert_eq!(
            reuse_plan(&stack, "pages/other", true),
            None,
            "none open: a plain go"
        );
    }

    #[test]
    fn reusing_the_top_page_shows_it_again_only_with_params() {
        use super::{ReusePlan, reuse_plan};
        let stack = vec!["pages/home".to_string(), "pages/pay".to_string()];
        assert_eq!(
            reuse_plan(&stack, "pages/pay", true),
            Some(ReusePlan::ShowAgain)
        );
        assert_eq!(
            reuse_plan(&stack, "pages/pay", false),
            Some(ReusePlan::Stay)
        );
    }

    #[test]
    fn nav_current_changes_once_per_landing() {
        let mut current = super::NavCurrent::default();
        let at = |page: &str, id: &str| serde_json::json!({ "page": page, "params": { "id": id } });
        assert!(current.update("a".into(), at("home", "1")));
        assert_eq!(current.revision, 1);
        // The same instance and params again (a second report of one navigation): no change.
        assert!(!current.update("a".into(), at("home", "1")));
        // Replacing a page with itself and new params is a change.
        assert!(current.update("a".into(), at("home", "2")));
        // Another instance of the same page with the same params is a change too.
        assert!(current.update("b".into(), at("home", "2")));
        assert_eq!(current.revision, 3);
    }

    #[test]
    fn a_tab_page_pushed_over_the_root_closes_but_not_as_the_root() {
        let refused = |outcome| matches!(outcome, Leave::Refused(_));
        assert!(
            matches!(leave_outcome(Some(0), 1, true, false), Leave::Refused(why) if why.contains("tab page"))
        );
        assert!(
            matches!(leave_outcome(None, 1, true, false), Leave::Refused(why) if why.contains("tab page"))
        );
        assert_eq!(leave_outcome(Some(1), 2, true, false), Leave::Back);
        assert_eq!(leave_outcome(Some(1), 2, false, false), Leave::Back);
        assert!(refused(leave_outcome(Some(1), 3, true, false)));
        assert!(refused(leave_outcome(Some(0), 2, false, false)));
    }

    #[test]
    fn closing_a_page_an_earlier_navigation_closed_does_nothing() {
        assert_eq!(leave_outcome(None, 1, false, true), Leave::AlreadyClosed);
        // Never on this stack (a surface's page) is still refused.
        assert!(matches!(
            leave_outcome(None, 1, false, false),
            Leave::Refused(_)
        ));
    }
}
