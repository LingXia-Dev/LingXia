//! Host-side page instance orchestration for [`LxApp`].
//!
//! This module owns route resolution, page-instance lifecycle integration,
//! page stack operations, and view-call convenience APIs.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageServiceCreator {
    Runtime,
    #[cfg(feature = "js-appservice")]
    Logic,
}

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

    pub(crate) fn has_own_page(&self, target: &crate::route::RouteTarget) -> bool {
        matches!(target, crate::route::RouteTarget::Normal { path } if self.is_configured_page(path))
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
        self.create_page_instance_for_host(owner, target, query, surface, PageNamedBy::Runtime)
    }

    pub(crate) fn create_page_instance_for_host(
        &self,
        owner: PageOwner,
        target: PageTarget,
        query: Option<PageQueryInput>,
        surface: PresentationKind,
        named_by: PageNamedBy,
    ) -> Result<CreatedPageInstance, lingxia_error::Error> {
        if matches!(owner, PageOwner::Page(_)) {
            return self.create_isolated_page_instance(
                owner,
                target,
                query,
                surface,
                PageServiceCreator::Runtime,
            );
        }
        // A host reacting to this session's close (revealing the "next" app) can still hold
        // it; a page made here would run on no Logic and present nothing.
        if self.session.is_cancelled() {
            return Err(lingxia_error::Error::invalid_state(
                "lxapp session is closed; open the app again",
            ));
        }
        // No page named is not the start page asked for: an open lxapp stays where it is.
        let names_none =
            query.is_none() && matches!(&target, PageTarget::Path(path) if path.trim().is_empty());
        let target_url = match names_none {
            true => String::new(),
            false => self.build_page_target_url(&target, query.as_ref())?,
        };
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

        let opened_path = (self.clone_arc()).opened_by_host(target_url, self.session.id, named_by);
        if opened_path.is_empty() {
            return Err(lingxia_error::Error::not_supported(
                "failed to open page instance for current session",
            ));
        }
        // An lxapp that was open shows its current page, and opens this one after it.
        if opened_path != resolved.path {
            resolved = self.resolve_page_target(&PageTarget::Path(opened_path), None)?;
        }

        let page = if let Some(page) = self.get_page(&resolved.path) {
            page
        } else {
            let page = self.get_or_create_page(&resolved.path);
            if !resolved.query.is_empty() {
                page.set_query(resolved.query.clone());
            }
            page
        };
        self.upsert_page_instance_runtime_record(&page, owner, surface, resolved.clone());

        Ok(CreatedPageInstance {
            page_instance_id: page.instance_id(),
            appid: self.appid.clone(),
            resolved_path: resolved.path,
            query: resolved.query,
        })
    }

    pub(crate) fn create_isolated_page_instance(
        &self,
        owner: PageOwner,
        target: PageTarget,
        query: Option<PageQueryInput>,
        surface: PresentationKind,
        creator: PageServiceCreator,
    ) -> Result<CreatedPageInstance, lingxia_error::Error> {
        if self.session.is_cancelled() {
            return Err(lingxia_error::Error::invalid_state(
                "lxapp session is closed",
            ));
        }
        let resolved = self.resolve_page_target(&target, query.as_ref())?;
        if creator == PageServiceCreator::Runtime && self.logic_enabled() {
            self.ensure_app_service_running()?;
        }
        let page = PageInstance::new_with_isolation(
            self.appid.clone(),
            resolved.path.clone(),
            self,
            Some(creator),
        );
        if !resolved.query.is_empty() {
            page.set_query(resolved.query.clone());
        }
        // Setup can finish synchronously. Publish the query and lifecycle before it starts.
        {
            let state = self.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .insert(page.instance_id_string(), page.clone());
        }
        self.upsert_page_instance_runtime_record(&page, owner, surface, resolved.clone());
        self.start_page_instance(&page);
        if let Some(error) = page.setup_failure() {
            return Err(lingxia_error::Error::internal(error));
        }
        Ok(CreatedPageInstance {
            page_instance_id: page.instance_id(),
            appid: self.appid.clone(),
            resolved_path: resolved.path,
            query: resolved.query,
        })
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
                self.tray_page_visibility(&page, true);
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
                self.tray_page_visibility(&page, false);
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

    /// Check before changing query or opener bindings. Stack writes recheck
    /// capacity and instance identity under the lock.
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

    pub(crate) async fn create_page_service(&self, page: &PageInstance) -> Result<(), String> {
        let (ack_tx, ack_rx) = oneshot::channel();
        self.executor
            .create_page_svc_with_ack(
                self.clone_arc(),
                page.path(),
                Some(page.instance_id_string()),
                ack_tx,
            )
            .map_err(|e| e.to_string())?;
        ack_rx
            .await
            .map_err(|e| format!("PageInstance service creation channel closed: {e}"))?
            .map_err(|e| format!("PageInstance service creation failed: {e}"))
    }

    fn start_page_instance(&self, page: &PageInstance) {
        let app = self.clone_arc();
        page.start_webview(move |page| {
            let app = app.clone();
            let page = page.clone();
            async move {
                page.wait_page_svc_ready().await?;
                page.reload_view()
                    .map_err(|e| format!("Failed to load HTML for page: {e}"))?;
                if page.is_isolated() {
                    app.notify_page_instance(&page.instance_id(), PageInstanceEvent::Mounted)
                        .map_err(|e| format!("Failed to mount page instance: {e}"))?;
                    // Isolated pages never get chrome through current_page().
                    let revision = app.next_page_chrome_revision();
                    if let Err(err) = app.publish_realized_page_chrome(&page, revision).await {
                        warn!("Failed to publish isolated page chrome: {}", err)
                            .with_appid(app.appid.clone())
                            .with_path(page.path());
                    }
                }
                Ok(())
            }
        });
    }

    /// Lists a new page if `free` still holds, in one step: a page made meanwhile for the same
    /// route is seen here or sees this one. A tab's page is pinned as its path's singleton:
    /// switchTab returns to the warm instance, so it must stay resolvable while off the stack.
    fn insert_page_if(&self, page: &PageInstance, free: impl FnOnce(&LxAppState) -> bool) -> bool {
        {
            let state = self.state.lock().unwrap();
            if !free(&state) {
                return false;
            }
            let (id, path) = (page.instance_id_string(), page.path());
            if state
                .tabbar
                .as_ref()
                .is_some_and(|tabbar| tabbar.is_valid() && tabbar.is_tabbar_page(&path))
            {
                state.path_pins.lock().unwrap().insert(path, id.clone());
            }
            state.pages_by_id.lock().unwrap().insert(id, page.clone());
        }
        self.evict_inactive_pages_if_needed(page);
        true
    }

    /// Makes the page of a tab nobody opened yet; `None` when it exists or the warm-up is over.
    /// A page that exists is left as it is: a navigation may have given it its params.
    pub(crate) fn warm_page(&self, path: &str, warmup: &TabWarmup) -> Option<PageInstance> {
        if !self.is_current_warmup(warmup) || self.get_page(path).is_some() {
            return None;
        }
        let page = self.mint_page_instance(path);
        let made = self.insert_page_if(&page, |state| {
            self.is_current_warmup(warmup) && !state.has_page(path)
        });
        made.then(|| {
            self.start_page_instance(&page);
            page
        })
    }

    /// Starts a warm-up, which ends any before it.
    pub(crate) fn begin_tab_warmup(&self) -> TabWarmup {
        TabWarmup {
            round: self.end_tab_warmup(),
            epoch: self.relaunch_epoch.load(Ordering::SeqCst),
        }
    }

    pub(crate) fn end_tab_warmup(&self) -> u64 {
        self.tab_warmups.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// A close, a reLaunch, a restart in place or a later open ends a warm-up.
    pub(crate) fn is_current_warmup(&self, warmup: &TabWarmup) -> bool {
        self.tab_warmups.load(Ordering::SeqCst) == warmup.round
            && self.relaunch_epoch.load(Ordering::SeqCst) == warmup.epoch
    }

    /// Get existing page or create a new one. Resolution never mints a
    /// duplicate for a route that is already live — navigation entry points
    /// use `create_page_for_entry` for that.
    pub fn get_or_create_page(&self, url: &str) -> PageInstance {
        let resolved = self.resolve_entry_route(url);
        let path = resolved.internal_path();
        let query = resolved.query.unwrap_or_default();

        let mut candidate = None;
        loop {
            if let Some(page) = self.get_page(&path) {
                page.take_requested_query(query);
                return page;
            }
            let page = candidate.get_or_insert_with(|| self.mint_page_instance(&path));
            page.set_query(query.clone());
            if self.insert_page_if(page, |state| !state.has_page(&path)) {
                self.start_page_instance(page);
                return page.clone();
            }
        }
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

        let mut candidate = None;
        loop {
            // Path-pinned singletons (tab pages, headless services) always
            // re-enter their warm instance.
            if let Some(page) = self.pinned_page(&path) {
                page.take_requested_query(query);
                return page;
            }

            // A parked off-stack instance is the warm re-entry path: adopt the
            // most recently active one instead of cold-creating a WebView.
            if let Some(page) = self.adopt_off_stack_page(&path) {
                page.set_query(query);
                return page;
            }

            let page = candidate.get_or_insert_with(|| self.mint_page_instance(&path));
            page.set_query(query.clone());
            page.mark_entering();
            if self.insert_page_if(page, |state| !state.has_enterable_page(&path)) {
                self.start_page_instance(page);
                return page.clone();
            }
        }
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

        let mut pages_by_id = state.pages_by_id.lock().unwrap();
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
    pub(crate) fn leave_page_stack(&self) {
        let pages = self.clear_page_stack();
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
    }

    pub(crate) fn clear_page_stack(&self) -> Vec<PageInstance> {
        let removed = {
            let state = self.state.lock().unwrap();
            let mut stack = state.page_stack.lock().unwrap();
            let pages = state.pages_by_id.lock().unwrap();
            Self::replace_stack_entries(&mut stack, &pages, None)
        };
        self.check_plugin_flow_after_stack_shrink(0);
        removed
    }

    /// Whether a navigation that started at `epoch` may still write the stack. Asked under the
    /// state lock: a reLaunch raises the epoch before it lists what it retires, so it either
    /// lists this write or is seen here.
    fn require_current(&self, epoch: u64) -> Result<(), lingxia_error::Error> {
        if self.relaunch_epoch.load(Ordering::SeqCst) == epoch {
            Ok(())
        } else {
            Err(lingxia_error::Error::aborted(
                "the navigation was overtaken by a reLaunch",
            ))
        }
    }

    fn require_registered(
        pages: &HashMap<String, PageInstance>,
        page: &PageInstance,
    ) -> Result<(), lingxia_error::Error> {
        if pages.contains_key(&page.instance_id_string()) {
            Ok(())
        } else {
            Err(lingxia_error::Error::aborted(
                "the page is no longer registered",
            ))
        }
    }

    /// The caller unloads the displaced pages before settling the plugin flow.
    pub(crate) fn replace_page_stack(
        &self,
        root: &PageInstance,
        epoch: u64,
    ) -> Result<Vec<PageInstance>, lingxia_error::Error> {
        let state = self.state.lock().unwrap();
        self.require_current(epoch)?;
        let mut stack = state.page_stack.lock().unwrap();
        let pages = state.pages_by_id.lock().unwrap();
        Self::require_registered(&pages, root)?;
        Ok(Self::replace_stack_entries(
            &mut stack,
            &pages,
            Some((root, false)),
        ))
    }

    fn replace_stack_entries(
        stack: &mut VecDeque<String>,
        pages: &HashMap<String, PageInstance>,
        root: Option<(&PageInstance, bool)>,
    ) -> Vec<PageInstance> {
        let mut removed = Vec::with_capacity(stack.len());
        for id in stack.drain(..) {
            if let Some(page) = pages.get(&id) {
                page.set_reset_root(false);
                removed.push(page.clone());
            }
        }
        if let Some((page, reset_root)) = root {
            page.set_reset_root(reset_root);
            stack.push_back(page.instance_id_string());
        }
        removed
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
        // A headless service belongs to its owner, whatever became of the navigation to it.
        let is_service = !target.is_tabbar_page()
            && self
                .pinned_page(&target.path())
                .is_some_and(|page| page.instance_id() == target.instance_id());
        let current = self.current_page().ok();
        let is_current = current
            .as_ref()
            .is_some_and(|page| page.instance_id_string() == target_id);
        if !is_current {
            self.drop_from_page_stack(&target_id);
            if !is_service && self.get_page_by_instance_id_str(&target_id).is_some() {
                if target.owes_on_unload() {
                    target.dispatch_lifecycle_event(PageLifecycleEvent::OnUnload);
                }
                self.remove_pages(&[target_id]);
            }
        }
        // Without a page to land on, the caller would wait for the view of one that has ended.
        self.restore_current_page()
            .ok()
            .filter(|_| matches!(nav_type, NavigationType::Launch | NavigationType::SwitchTab))
            .ok_or_else(|| {
                lingxia_error::Error::aborted("the navigation was overtaken by a reLaunch")
            })
    }

    pub(crate) fn restore_current_page(&self) -> Result<PageInstance, lingxia_error::Error> {
        let page = self.current_page()?;
        let path = page.path();
        self.with_tabbar_mut(|t| {
            match t.find_index_by_path(&path) {
                Some(index) => t.set_selected_index(index),
                None => t.clear_selected_index(),
            };
        });
        self.sync_host_ui();
        self.publish_current_page();
        Ok(page)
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

    /// Install the candidate only while it is live and the stack is empty.
    pub(crate) fn fill_empty_page_stack(&self, page: &PageInstance, reset_root: bool) -> bool {
        let state = self.state.lock().unwrap();
        let mut stack = state.page_stack.lock().unwrap();
        if !stack.is_empty()
            || Self::require_registered(&state.pages_by_id.lock().unwrap(), page).is_err()
        {
            return false;
        }
        Self::push_page_stack_entry(&mut stack, page, reset_root).is_ok()
    }

    #[cfg(test)]
    pub(crate) fn push_to_page_stack(
        &self,
        page: &PageInstance,
    ) -> Result<(), lingxia_error::Error> {
        self.push_page(page, self.relaunch_epoch.load(Ordering::SeqCst))
    }

    pub(crate) fn push_page(
        &self,
        page: &PageInstance,
        epoch: u64,
    ) -> Result<(), lingxia_error::Error> {
        let state = self.state.lock().unwrap();
        self.require_current(epoch)?;
        let mut stack = state.page_stack.lock().unwrap();
        Self::require_registered(&state.pages_by_id.lock().unwrap(), page)?;
        Self::push_page_stack_entry(&mut stack, page, false)
    }

    fn push_page_stack_entry(
        stack: &mut VecDeque<String>,
        page: &PageInstance,
        from_reset: bool,
    ) -> Result<(), lingxia_error::Error> {
        if stack.contains(&page.instance_id_string()) {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "'{}' is already on the page stack",
                page.path()
            )));
        }

        // Navigation preflight normally catches this before any page state is
        // mutated. Keep the stack primitive strict as a final invariant guard.
        if stack.len() >= PAGE_STACK_MAX {
            return Err(lingxia_error::Error::new(
                lingxia_error::code::QUOTA,
                format!("Page stack is full (capacity: {PAGE_STACK_MAX})"),
            ));
        }

        // Reusing a pinned page elsewhere clears the root's Back behavior.
        page.set_reset_root(from_reset && stack.is_empty());
        // Add to the back of the stack (most recent)
        stack.push_back(page.instance_id_string());

        Ok(())
    }

    /// Returns the page that was on top: another than the caller's when one was pushed meanwhile.
    pub(crate) fn replace_page_stack_top(
        &self,
        page: &PageInstance,
        epoch: u64,
    ) -> Result<Option<PageInstance>, lingxia_error::Error> {
        let (replaced, remaining) = {
            let state = self.state.lock().unwrap();
            self.require_current(epoch)?;
            let mut stack = state.page_stack.lock().unwrap();
            let pages = state.pages_by_id.lock().unwrap();
            Self::require_registered(&pages, page)?;
            let id = page.instance_id_string();
            if stack.contains(&id) {
                return Err(lingxia_error::Error::invalid_arg(
                    "replacement page is already on the stack",
                ));
            }
            let old = stack.pop_back();
            let remaining = old.as_ref().map(|_| stack.len());
            let replaced = old.and_then(|id| pages.get(&id).cloned());
            if let Some(replaced) = &replaced {
                replaced.set_reset_root(false);
            }
            page.set_reset_root(false);
            stack.push_back(id);
            (replaced, remaining)
        };
        if let Some(remaining) = remaining {
            self.check_plugin_flow_after_stack_shrink(remaining);
        }
        Ok(replaced)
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

    /// Allocate outside the lock, but publish the instance, its pin and the new
    /// stack together with the removal of the retiring pages. A reLaunch that came later
    /// than `epoch` leaves all of it to that one.
    pub(crate) fn install_relaunch_root(
        &self,
        url: &str,
        retiring: &[String],
        reset_root: bool,
        epoch: u64,
    ) -> (PageInstance, Result<(), lingxia_error::Error>) {
        let route = self.resolve_entry_route(url);
        let path = route.internal_path();
        let query = route.query.unwrap_or_default();
        // A pinned headless service can survive a relaunch. A tab page that is not retired is of
        // a switch this one overtook, which ends it.
        let existing = self.pinned_page(&path).filter(|page| {
            !page.is_tabbar_page() && !retiring.contains(&page.instance_id_string())
        });
        let created = existing.is_none();
        let page = existing.unwrap_or_else(|| self.mint_page_instance(&path));
        if created {
            page.set_query(query.clone());
        }
        let root = Some((&page, reset_root, epoch));
        if let Err(overtaken) = self.remove_pages_with_root(retiring, root) {
            return (page, Err(overtaken));
        }
        if created {
            self.evict_inactive_pages_if_needed(&page);
            if !page.is_registered_for_view_setup() {
                let gone = lingxia_error::Error::aborted("the relaunch root ended before its view");
                return (page, Err(gone));
            }
            self.start_page_instance(&page);
        } else {
            page.take_requested_query(query);
        }
        (page, Ok(()))
    }

    /// Remove specific page instances and terminate their PageSvc.
    pub fn remove_pages(&self, instance_ids: &[String]) {
        let _ = self.remove_pages_with_root(instance_ids, None);
    }

    /// Fails, and changes nothing, only when a later reLaunch overtook the one of `root`.
    fn remove_pages_with_root(
        &self,
        instance_ids: &[String],
        root: Option<(&PageInstance, bool, u64)>,
    ) -> Result<(), lingxia_error::Error> {
        let mut removed = Vec::new();
        let remaining = {
            let state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            let mut stack = state.page_stack.lock().unwrap();
            let mut pages_by_id = state.pages_by_id.lock().unwrap();
            if let Some((page, reset_root, epoch)) = root {
                self.require_current(epoch)?;
                let id = page.instance_id_string();
                let path = page.path();
                pages_by_id.insert(id.clone(), page.clone());
                if state
                    .tabbar
                    .as_ref()
                    .is_some_and(|t| t.is_tabbar_page(&path))
                {
                    state.path_pins.lock().unwrap().insert(path, id);
                }
                Self::replace_stack_entries(&mut stack, &pages_by_id, Some((page, reset_root)));
            } else {
                stack.retain(|entry| !instance_ids.contains(entry));
            }
            for id in instance_ids {
                if let Some(page) = pages_by_id.remove(id) {
                    removed.push(page);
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
            // Only entries that survived the shrink count toward a plugin flow.
            if root.is_some() { 0 } else { stack.len() }
        };
        // After the map removal, so a call racing this cannot re-create the page's state.
        crate::host::page_state::clear_page_states(instance_ids);
        // A platform view holds its page, so dropping the map entry alone never frees it.
        for page in removed {
            if let Err(error) = self.executor.terminate_page_svc(
                self.clone_arc(),
                page.path(),
                Some(page.instance_id_string()),
            ) {
                warn!("Failed to request page termination: {}", error)
                    .with_appid(self.appid.clone())
                    .with_path(page.path());
            }
            page.detach_webview();
        }
        self.check_plugin_flow_after_stack_shrink(remaining);
        Ok(())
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
        let stack = state.page_stack.lock().unwrap();
        let pages_by_id = state.pages_by_id.lock().unwrap();
        stack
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
    ///
    /// Raises the epoch, which comes with them, under the same lock: a navigation still on its
    /// way sees it was overtaken, and no root of a later reLaunch is listed.
    pub(crate) fn relaunch_retirees(&self) -> (u64, Vec<PageInstance>) {
        let tabbar = self.get_tabbar();
        let state = self.state.lock().unwrap();
        let epoch = self.relaunch_epoch.fetch_add(1, Ordering::SeqCst) + 1;
        let stack: Vec<String> = state.page_stack.lock().unwrap().iter().cloned().collect();
        let pages_by_id = state.pages_by_id.lock().unwrap();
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
        (epoch, retire)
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

    /// reLaunch chooses which pages to retire before allocating the new root.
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

    /// The page a dialog belongs to and ends with: the plugin page native code opened over
    /// everything, else the current one.
    pub fn dialog_page(&self) -> Option<PageInstance> {
        self.front_native_plugin_page()
            .and_then(|page| self.get_page_by_instance_id_str(&page))
            .or_else(|| self.current_page().ok())
    }

    /// WebView key of the page whose window owns a system dialog.
    pub fn dialog_owner(&self) -> Option<String> {
        self.current_page()
            .ok()
            .or_else(|| self.dialog_page())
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

    /// Only the stack top can speak for the tray. Other windows have their own lifecycle.
    pub(crate) fn tray_page_visibility(&self, page: &PageInstance, visible: bool) {
        if page.is_isolated()
            || !self.in_tray()
            || !self
                .current_page()
                .is_ok_and(|top| top.instance_id() == page.instance_id())
        {
            return;
        }
        let (event, reason) = if visible {
            (
                AppServiceEvent::OnShow,
                crate::lifecycle::AppServiceEventReason::Open,
            )
        } else {
            (
                AppServiceEvent::OnHide,
                crate::lifecycle::AppServiceEventReason::SwitchAway,
            )
        };
        let _ = self.tell_app_service(event, Some(reason.to_args()), false);
    }

    /// `reveal`: the show a closing main sends the lxapp it leaves in front.
    ///
    /// A desktop main that comes in front where nobody can see it hears of it once it can be
    /// seen.
    pub(crate) fn notify_app_service(
        &self,
        event: AppServiceEvent,
        payload_json: Option<String>,
        reveal: bool,
    ) -> Result<(), lingxia_error::Error> {
        // Opening the session releases navigation. Only the panel's own visibility shows it.
        if matches!(event, AppServiceEvent::OnShow) && self.in_tray() {
            let _turn = self.show_turn.lock().unwrap_or_else(|e| e.into_inner());
            if !self.open_shown.load(Ordering::SeqCst) {
                self.mark_hidden();
            }
            self.open_settled();
            self.opening_moved.send_replace(());
            return Ok(());
        }
        if !matches!(event, AppServiceEvent::OnShow) || !self.is_desktop_main() {
            return self.tell_app_service(event, payload_json, reveal);
        }
        let by_host = is_by_host(payload_json.as_deref());
        if by_host && self.is_behind_another_main() {
            return Ok(());
        }
        let by_open = !by_host && !reveal;
        let show = {
            // Locked while looking, so that a window seen meanwhile finds what is held.
            let mut held = self.held_show();
            if self.enters_unseen() {
                if by_open {
                    if !self.told_shown() {
                        *held = payload_json;
                    }
                    self.open_settled();
                    self.opening_moved.send_replace(());
                }
                return Ok(());
            }
            held.take()
        };
        if show.is_none() {
            return self.tell_app_service(event, payload_json, reveal);
        }
        self.tell_app_service(AppServiceEvent::OnShow, show, false)?;
        if !by_open {
            crate::lxapp::notify_current_page_host_visibility(&self.appid, true);
        }
        Ok(())
    }

    /// The show of an open it has yet to hear of, because nobody could see it.
    pub(crate) fn held_show(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.held_show.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `onShow` was the last of the two this session's Logic heard.
    fn told_shown(&self) -> bool {
        self.open_shown.load(Ordering::SeqCst) && self.is_shown()
    }

    /// Whether it is on the screen the whole app leaves, or was as it left.
    pub(crate) fn moves_with_host(&self, seen: bool) -> bool {
        if seen {
            return self.returns_with_host.swap(false, Ordering::SeqCst);
        }
        let shown = self.is_opened() && self.told_shown();
        if shown {
            self.returns_with_host.store(true, Ordering::SeqCst);
        }
        shown
    }

    /// A host cover can be visible even when its lxapp has no main on screen.
    pub(crate) fn move_pages_with_host(&self, seen: bool, include_current: bool) {
        if !self.may_show() {
            return;
        }
        let (surfaces, current) = {
            let state = self.state.lock().unwrap();
            let surfaces: Vec<_> = state
                .surfaces
                .lock()
                .unwrap()
                .iter()
                .filter_map(|(id, surface)| {
                    let page = surface.content_page_instance_id.clone()?;
                    Some((id.clone(), surface.kind, page))
                })
                .collect();
            let current = state.page_stack.lock().unwrap().back().cloned();
            (surfaces, current)
        };
        let mut pages = HashMap::new();
        if let Some(id) = current {
            pages.insert(id, include_current);
        }
        for (id, kind, page) in surfaces {
            // Standalone windows have no node in the main window's graph.
            let visible = kind == SurfaceKind::Window || self.is_surface_on_screen(&id);
            *pages.entry(page).or_default() |= visible;
        }
        for (id, visible) in pages {
            if let Some(page) = self.get_page_by_instance_id_str(&id) {
                page.move_with_host(seen, visible);
            }
        }
    }

    pub(super) fn tell_app_service(
        &self,
        event: AppServiceEvent,
        mut payload_json: Option<String>,
        reveal: bool,
    ) -> Result<(), lingxia_error::Error> {
        let mut returns = false;
        // Hosts report from several threads: whoever flips `shown` also tells Logic before another
        // may flip it back.
        let mut turn = None;
        match event {
            AppServiceEvent::OnHide => {
                if reason_of(payload_json.as_deref()).as_deref() != Some("background") {
                    self.returns_with_host.store(false, Ordering::SeqCst);
                }
                let closes = reason_of(payload_json.as_deref()).as_deref() == Some("close");
                // Several tell of the same hide. A close waits for a show that is being told.
                if !closes && !self.is_shown() {
                    return Ok(());
                }
                // On a desktop the page hides before its lxapp and shows after it, whoever
                // switches: see `holds_page_show`.
                if !closes
                    && self.is_desktop_main()
                    && self.current_page().is_ok_and(|page| page.is_visible())
                {
                    crate::lxapp::notify_current_page_host_visibility(&self.appid, false);
                }
                turn = Some(self.show_turn.lock().unwrap_or_else(|e| e.into_inner()));
                let told = self.told_shown();
                self.mark_hidden();
                // One that never heard a show, because nobody saw it yet, hears no hide.
                if !told {
                    drop(turn);
                    self.pause_logic_sensors();
                    return Ok(());
                }
            }
            AppServiceEvent::OnShow => {
                // A host can report a page as shown behind a browser tab or in a minimized window.
                let by_host = is_by_host(payload_json.as_deref());
                if by_host && (self.is_behind_another_main() || self.is_in_window_out_of_sight()) {
                    return Ok(());
                }
                turn = Some(self.show_turn.lock().unwrap_or_else(|e| e.into_inner()));
                if self.is_ending() {
                    return Ok(());
                }
                let opened = self.open_shown.load(Ordering::SeqCst);
                if !self.begins_show(by_host, reveal) {
                    drop(turn);
                    self.tell_due_page_show();
                    return Ok(());
                }
                if !by_host {
                    // Whoever tells it, and in whichever order: the first show is the open, and
                    // every later one a return.
                    let reason = match opened {
                        true => crate::lifecycle::AppServiceEventReason::SwitchBack,
                        false => crate::lifecycle::AppServiceEventReason::Open,
                    };
                    payload_json = Some(reason.to_args());
                }
                returns = opened && !by_host && self.is_desktop_main();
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
        drop(turn);
        match event {
            AppServiceEvent::OnShow => self.recover_terminated_renderers(),
            AppServiceEvent::OnHide => self.pause_logic_sensors(),
            _ => {}
        }
        // Its page stayed mounted behind the other main, so the host has no show of it to report.
        if returns {
            crate::lxapp::notify_current_page_host_visibility(&self.appid, true);
        } else if matches!(event, AppServiceEvent::OnShow) {
            self.tell_due_page_show();
        }
        told
    }

    fn pause_logic_sensors(&self) {
        for page in self.live_page_instances() {
            page.pause_logic_sensors();
        }
    }

    fn tell_due_page_show(&self) {
        if self.page_show_due.swap(false, Ordering::SeqCst) {
            crate::lxapp::notify_current_page_host_visibility(&self.appid, true);
        }
    }

    /// Back to the topmost instance of `url`'s page on the stack, closing the pages above it as
    /// a back by that many does (their results settle canceled); `url`'s params become its
    /// params, which its `onParams` hears. `false` when no instance is on the stack:
    /// the caller opens one.
    pub fn reuse_page(&self, url: &str) -> Result<bool, lingxia_error::Error> {
        let resolved = self.resolve_entry_route(url);
        let path = resolved.internal_path().to_string();
        let pages = self.get_page_stack_pages();
        let paths: Vec<String> = pages.iter().map(|page| page.path()).collect();
        let params = crate::startup::parse_query_string(&resolved.query.unwrap_or_default())?;
        let Some(depth) = paths.iter().rev().position(|entry| *entry == path) else {
            return Ok(false);
        };
        let target = &pages[pages.len() - 1 - depth];
        self.return_to(target, depth, params)?;
        Ok(true)
    }

    /// Back to `page`, open `depth` pages below the top, giving it `params` if there are any.
    pub(crate) fn return_to(
        &self,
        page: &PageInstance,
        depth: usize,
        params: serde_json::Value,
    ) -> Result<(), lingxia_error::Error> {
        if params.as_object().is_some_and(|params| !params.is_empty()) {
            page.give(params);
        }
        if depth > 0 {
            return self.current_page()?.navigate_back(depth as u32);
        }
        self.publish_current_page();
        page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnParams);
        Ok(())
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
        let params = crate::startup::parse_query_string(&resolved.query.unwrap_or_default())?;
        let Some(depth) = paths.iter().rev().position(|entry| *entry == path) else {
            return Ok(false);
        };
        let target = &flow_pages[flow_pages.len() - 1 - depth];
        self.return_to(target, depth, params)?;
        Ok(true)
    }

    /// The feedback layer's open dialog looks at the page on top, once that has drawn: until then
    /// the page before it is still on screen.
    pub(crate) fn tell_page_shown(&self) {
        if let Some(layer) = crate::feedback::feedback_layer()
            && self.current_page().is_ok_and(|page| page.has_drawn())
        {
            layer.page_shown(&self.appid);
        }
    }

    /// Report the stack top to `lx.nav.current` when it changed. Called once at the end of each
    /// navigation, so a back over several pages reports only where it lands.
    pub(crate) fn publish_current_page(&self) {
        let Ok(top) = self.current_page() else {
            return;
        };
        self.tell_page_shown();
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

impl LxApp {
    /// Whether a show is one: `onShow` and `onHide` take turns, and several tell of the same
    /// show. A host's foreground before the session's open is that open's show.
    fn begins_show(&self, by_host: bool, reveal: bool) -> bool {
        let told = self.told_shown();
        if !by_host {
            self.open_shown.store(true, Ordering::SeqCst);
            self.opening_moved.send_replace(());
            if !reveal {
                self.open_settled();
            }
        } else if !self.open_shown.load(Ordering::SeqCst) {
            return false;
        }
        self.shown.store(true, Ordering::SeqCst);
        !told
    }

    /// Closing or closed: no show is told any more.
    fn is_ending(&self) -> bool {
        matches!(
            self.status(),
            LxAppSessionStatus::Closing | LxAppSessionStatus::Closed
        )
    }

    /// What a closing, uninstalled or evicted session was told of shows does not count for the
    /// next open. Its status changed before, so a show still being told is the last one.
    pub(crate) fn end_shows(&self) {
        let _turn = self.show_turn.lock().unwrap_or_else(|e| e.into_inner());
        self.mark_hidden();
        self.open_shown.store(false, Ordering::SeqCst);
    }

    // A main switch says nothing about the popover's visibility.
    pub(crate) fn switch_away(&self) -> bool {
        if self.in_tray() {
            return false;
        }
        let args = crate::lifecycle::AppServiceEventReason::SwitchAway.to_args();
        let _ = self.appservice_notify(AppServiceEvent::OnHide, Some(args));
        true
    }

    pub(crate) fn leave_front(&self) {
        if self.switch_away() {
            crate::lxapp::notify_current_page_host_visibility(&self.appid, false);
        }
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
            && (self.open_shown.load(Ordering::SeqCst) || self.held_show().is_some())
            && !self.is_shown()
            && self.is_desktop_main();
        self.page_show_due.store(held, Ordering::SeqCst);
        // Shown in the meantime: whoever takes the mark tells the page.
        held && !(self.is_shown() && self.page_show_due.swap(false, Ordering::SeqCst))
    }

    /// This lxapp's main came to the front of a desktop window that can be seen.
    pub(crate) fn enter_front(&self) {
        // The one entrance an open causes is told by that open. Locked, so that an open nobody
        // could see until now has left its show by then, or finds that it can be seen.
        let told_by_open = {
            let _held = self.held_show();
            self.open_settled()
        };
        if !told_by_open && self.is_opened() {
            self.show_revealed();
        }
    }

    /// An open begins that sends its `onShow` itself.
    pub(crate) fn expect_show(&self) {
        self.show_due.store(true, Ordering::SeqCst);
    }

    /// The open under way told its show, ended without one, or caused its entrance: from here on
    /// a switch is told as any other. Returns whether one was under way.
    pub(crate) fn open_settled(&self) -> bool {
        self.show_due.swap(false, Ordering::SeqCst)
    }
}

/// The whole app came to the foreground, rather than this lxapp alone.
fn is_by_host(payload: Option<&str>) -> bool {
    reason_of(payload).as_deref() == Some("foreground")
}

fn reason_of(payload: Option<&str>) -> Option<String> {
    let args = serde_json::from_str::<serde_json::Value>(payload?).ok()?;
    args.get("reason")?.as_str().map(str::to_owned)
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
        find_matching_page_path, leave_outcome, validate_navigation_stack,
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
