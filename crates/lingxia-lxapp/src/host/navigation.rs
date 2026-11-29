use super::{HostCancel, await_or_cancel};
use crate::LxApp;
use crate::NavigationType;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

#[derive(Deserialize)]
struct PageTargetOptions {
    page: Option<String>,
    // Kept only so untyped component callers receive an explicit rejection
    // for the removed route input instead of having serde ignore it.
    path: Option<String>,
    query: Option<Value>,
}

#[derive(Deserialize)]
struct NavigateBackOptions {
    delta: Option<u32>,
}

fn current_page_path(lxapp: &LxApp) -> Result<String, lingxia_error::Error> {
    lxapp
        .peek_current_page_path()
        .ok_or_else(|| lingxia_error::Error::internal("No current page found"))
}

fn resolve_page_target_for_caller(
    lxapp: &LxApp,
    caller_page: Option<&crate::page::PageInstance>,
    options: &PageTargetOptions,
) -> Result<String, lingxia_error::Error> {
    let page = configured_page_name(options)?;
    if let Some(plugin_id) = caller_page.and_then(|p| p.plugin_id()) {
        lxapp.plugin_flow_base_index(&plugin_id)?;
        let rel = lxapp
            .find_plugin_page_path_by_name(&plugin_id, page)
            .ok_or_else(|| lingxia_error::Error::not_found(format!("plugin page name: {page}")))?;
        let internal = crate::plugin::build_plugin_page_path(&plugin_id, &rel);
        return append_query(internal, options.query.as_ref());
    }
    let path = lxapp
        .find_page_path_by_name(page)
        .ok_or_else(|| lingxia_error::Error::not_found(format!("page name: {page}")))?;
    append_query(path, options.query.as_ref())
}

fn configured_page_name(options: &PageTargetOptions) -> Result<&str, lingxia_error::Error> {
    if options.path.is_some() {
        return Err(lingxia_error::Error::invalid_arg(
            "path is not supported; pass the configured page name in page",
        ));
    }
    options
        .page
        .as_deref()
        .map(str::trim)
        .filter(|page| !page.is_empty())
        .ok_or_else(|| {
            lingxia_error::Error::invalid_arg("page must be a non-empty configured page name")
        })
}

fn append_query(path: String, query: Option<&Value>) -> Result<String, lingxia_error::Error> {
    let Some(query) = query else {
        return Ok(path);
    };
    crate::append_page_query(path, query).map_err(lingxia_error::Error::invalid_arg)
}

fn normalize_tabbar_path(url: &str) -> String {
    let (path, _) = crate::startup::split_path_query(url);
    let mut trimmed = path.trim_start_matches('/').to_string();
    if let Some(dot_pos) = trimmed.rfind('.')
        && trimmed.rfind('/').is_none_or(|slash| dot_pos > slash)
    {
        trimmed.truncate(dot_pos);
    }
    trimmed
}

fn is_tabbar_page_url(lxapp: &LxApp, url: &str) -> bool {
    let Some(tabbar) = lxapp.get_tabbar() else {
        return false;
    };
    let target = normalize_tabbar_path(url);
    tabbar
        .items
        .iter()
        .any(|item| normalize_tabbar_path(&item.page_path) == target)
}

async fn navigate_with_url(
    lxapp: Arc<LxApp>,
    target_url: String,
    nav_type: NavigationType,
    wait_ready: bool,
    cancel: &mut HostCancel,
) -> Result<(), lingxia_error::Error> {
    lxapp.ensure_page_exists(&target_url)?;

    let target_page = if nav_type == NavigationType::Launch {
        lxapp.relaunch(&target_url)?
    } else {
        let current_path = current_page_path(&lxapp)?;
        let Some(page) = lxapp.get_page(&current_path) else {
            return Err(lingxia_error::Error::internal("Current page not found"));
        };
        page.navigate_to_url(&target_url, nav_type)?
    };

    if wait_ready {
        await_or_cancel(cancel, async {
            target_page
                .wait_webview_ready()
                .await
                .map_err(lingxia_error::Error::internal)
        })
        .await?;
    }

    Ok(())
}

struct NavigateTo;
impl super::HostHandler for NavigateTo {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        mut cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: PageTargetOptions = super::parse_input(input.as_deref())?;
            let lxapp = invocation.lxapp();
            let caller = invocation.page();
            let result = async {
                if caller.as_ref().and_then(|p| p.plugin_id()).is_none() {
                    let _ = lxapp.cancel_active_plugin_flow_for_host_nav();
                }
                let url = resolve_page_target_for_caller(&lxapp, caller.as_ref(), &options)?;
                navigate_with_url(lxapp, url, NavigationType::Forward, true, &mut cancel).await
            }
            .await;
            super::serialize_result(result)
        })
    }
}

struct NavigateBack;
impl super::HostHandler for NavigateBack {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        mut cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: NavigateBackOptions = super::parse_input(input.as_deref())?;
            let lxapp = invocation.lxapp();
            let caller = invocation.page();
            let result = async {
                let mut delta = options.delta.unwrap_or(1);
                if let Some(plugin_id) = caller.and_then(|p| p.plugin_id()) {
                    let base = lxapp.plugin_flow_base_index(&plugin_id)?;
                    let max_back = lxapp
                        .get_page_stack_size()
                        .saturating_sub(base)
                        .saturating_sub(1) as u32;
                    delta = delta.min(max_back);
                    if delta == 0 {
                        return Ok(());
                    }
                } else {
                    let _ = lxapp.cancel_active_plugin_flow_for_host_nav();
                }
                let current_path = current_page_path(&lxapp)?;
                let Some(page) = lxapp.get_page(&current_path) else {
                    return Err(lingxia_error::Error::internal("Current page not found"));
                };
                page.navigate_back(delta)?;

                // Best-effort wait for the destination page's WebView to be ready, so view callers can
                // await navigation completion and reliably receive errors.
                if let Some(dest_path) = lxapp.peek_current_page_path()
                    && let Some(dest_page) = lxapp.get_page(&dest_path)
                {
                    await_or_cancel(&mut cancel, async {
                        dest_page
                            .wait_webview_ready()
                            .await
                            .map_err(lingxia_error::Error::internal)
                    })
                    .await?;
                }
                Ok(())
            }
            .await;
            super::serialize_result(result)
        })
    }
}

struct RedirectTo;
impl super::HostHandler for RedirectTo {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        mut cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: PageTargetOptions = super::parse_input(input.as_deref())?;
            let lxapp = invocation.lxapp();
            let caller = invocation.page();
            let result = async {
                if caller.as_ref().and_then(|p| p.plugin_id()).is_none() {
                    let _ = lxapp.cancel_active_plugin_flow_for_host_nav();
                }
                let url = resolve_page_target_for_caller(&lxapp, caller.as_ref(), &options)?;
                if is_tabbar_page_url(&lxapp, &url) {
                    return Err(lingxia_error::Error::not_supported(
                        "a tab page cannot replace a page",
                    ));
                }
                navigate_with_url(lxapp, url, NavigationType::Replace, true, &mut cancel).await
            }
            .await;
            super::serialize_result(result)
        })
    }
}

struct SwitchTab;
impl super::HostHandler for SwitchTab {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        mut cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: PageTargetOptions = super::parse_input(input.as_deref())?;
            let lxapp = invocation.lxapp();
            let caller = invocation.page();
            let result = async {
                if caller.and_then(|p| p.plugin_id()).is_some() {
                    return Err(lingxia_error::Error::not_supported(
                        "switchTab is not available inside a plugin",
                    ));
                }
                let url = resolve_page_target_for_caller(&lxapp, None, &options)?;
                navigate_with_url(lxapp, url, NavigationType::SwitchTab, true, &mut cancel).await
            }
            .await;
            super::serialize_result(result)
        })
    }
}

struct ReLaunch;
impl super::HostHandler for ReLaunch {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        mut cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: PageTargetOptions = super::parse_input(input.as_deref())?;
            let lxapp = invocation.lxapp();
            let caller = invocation.page();
            let result = async {
                if caller.and_then(|p| p.plugin_id()).is_some() {
                    return Err(lingxia_error::Error::not_supported(
                        "reLaunch is not available inside a plugin",
                    ));
                }
                let url = resolve_page_target_for_caller(&lxapp, None, &options)?;
                navigate_with_url(lxapp, url, NavigationType::Launch, true, &mut cancel).await
            }
            .await;
            super::serialize_result(result)
        })
    }
}

#[derive(Deserialize)]
struct SetLeaveGuardOptions {
    enabled: bool,
    /// A back handler is mounted; absent from an older runtime.
    #[serde(default)]
    back: bool,
}

/// `navigation.setLeaveGuard({ enabled })`, scoped to the calling View's
/// page. Written out because `host_api!` only exposes the app.
struct SetLeaveGuard;

impl super::HostHandler for SetLeaveGuard {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        _cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: SetLeaveGuardOptions = super::parse_input(input.as_deref())?;
            let result = calling_page(&invocation, "setLeaveGuard").map(|page| {
                page.set_leave_guard(crate::page::LeaveGuard {
                    held: options.enabled,
                    back: options.enabled && options.back,
                });
            });
            super::serialize_result(result)
        })
    }
}

#[derive(Deserialize)]
struct LeaveOptions {
    reason: crate::page::LeaveReason,
}

/// `navigation.leave({ reason })`: a guarded page's View lets the user go.
struct Leave;

impl super::HostHandler for Leave {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        _cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: LeaveOptions = super::parse_input(input.as_deref())?;
            let result = calling_page(&invocation, "leave")
                .and_then(|page| invocation.lxapp().confirm_leave(&page, options.reason));
            super::serialize_result(result)
        })
    }
}

#[derive(Deserialize)]
struct SetTitleOptions {
    title: Option<String>,
}

/// `navigation.setTitle({ title })`: a GPU View's declarative `<page title>`
/// sets its own page's navigation bar title; `null` returns to the configured one.
struct SetTitle;

impl super::HostHandler for SetTitle {
    fn call<'a>(
        &'a self,
        invocation: super::HostInvocationContext,
        input: Option<String>,
        _cancel: HostCancel,
    ) -> super::HostFuture<'a> {
        Box::pin(async move {
            let options: SetTitleOptions = super::parse_input(input.as_deref())?;
            let result = match calling_page(&invocation, "setTitle") {
                Ok(page) => {
                    let patch = crate::lxapp::navbar::NavigationBarPatch {
                        title: match options.title {
                            Some(title) => crate::lxapp::page_chrome::PatchField::Value(title),
                            None => crate::lxapp::page_chrome::PatchField::Null,
                        },
                        ..Default::default()
                    };
                    invocation.lxapp().commit_navigation_bar(page, patch).await
                }
                Err(error) => Err(error),
            };
            super::serialize_result(result)
        })
    }
}

fn calling_page(
    invocation: &super::HostInvocationContext,
    route: &str,
) -> Result<crate::page::PageInstance, lingxia_error::Error> {
    invocation.page().ok_or_else(|| {
        lingxia_error::Error::invalid_arg(format!(
            "navigation.{route} must be called from a page View"
        ))
    })
}

pub(crate) fn register_all() {
    register_host_module!("navigation", crate::host::RouteAudience::AppSessionOnly, {
        "navigateTo" => Arc::new(NavigateTo),
        "navigateBack" => Arc::new(NavigateBack),
        "setLeaveGuard" => Arc::new(SetLeaveGuard),
        "leave" => Arc::new(Leave),
        "setTitle" => Arc::new(SetTitle),
        "redirectTo" => Arc::new(RedirectTo),
        "switchTab" => Arc::new(SwitchTab),
        "reLaunch" => Arc::new(ReLaunch)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_navigation_rejects_route_paths() {
        let options = PageTargetOptions {
            page: None,
            path: Some("/pages/home/index".to_string()),
            query: None,
        };

        let error = configured_page_name(&options).unwrap_err().to_string();
        assert!(error.contains("path is not supported"));
    }
}
