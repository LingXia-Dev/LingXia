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

async fn navigate_back(
    lxapp: &LxApp,
    caller: Option<&crate::page::PageInstance>,
    mut delta: u32,
    cancel: &mut HostCancel,
) -> Result<(), lingxia_error::Error> {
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
    let current_path = current_page_path(lxapp)?;
    let Some(page) = lxapp.get_page(&current_path) else {
        return Err(lingxia_error::Error::internal("Current page not found"));
    };
    page.navigate_back(delta)?;

    // Best-effort wait for the destination page's WebView to be ready, so view callers can
    // await navigation completion and reliably receive errors.
    if let Some(dest_path) = lxapp.peek_current_page_path()
        && let Some(dest_page) = lxapp.get_page(&dest_path)
    {
        await_or_cancel(cancel, async {
            dest_page
                .wait_webview_ready()
                .await
                .map_err(lingxia_error::Error::internal)
        })
        .await?;
    }
    Ok(())
}

/// Where a `<link to>` of a page without Logic goes.
#[derive(Debug, PartialEq)]
enum LinkTarget {
    Page {
        name: String,
        params: Option<Value>,
        replace: bool,
    },
    Tab {
        name: String,
        params: Option<Value>,
    },
    Back(u32),
}

/// The keys `lx.nav.go` takes in a target (`nav_target` in lingxia-logic's router), plus the
/// two a View link adds: `back`, and `replace`, which Logic's `__lxNavForView` turns into
/// `lx.nav.go`'s option.
const LINK_TARGET_KEYS: &[&str] = &[
    "page", "tab", "app", "url", "declared", "params", "channel", "version", "back", "replace",
];

/// A View's `nav.go` target read as Logic reads it: `__lxNavForView` (`back`, then `replace`
/// only when it is `true`) and then `lx.nav.go`'s target rules. `link_targets.json` here is
/// the one table both this and Logic's tests run. Other lxapps, URLs and declared surfaces are
/// Logic's to open: they need its caller identity, so they are refused `E_NOT_SUPPORTED`.
fn link_target(target: &Value) -> Result<LinkTarget, lingxia_error::Error> {
    let invalid = |message: &str| lingxia_error::Error::invalid_arg(message.to_owned());
    let Some(target) = target.as_object() else {
        return Err(invalid("nav.go requires a target object"));
    };
    // `__lxNavForView` goes back before it reads anything else, as `lx.nav.back(n)` does.
    if let Some(back) = target.get("back").filter(|back| !back.is_null()) {
        return back
            .as_f64()
            .filter(|back| back.is_finite() && *back >= 1.0 && back.fract() == 0.0)
            .map(|back| LinkTarget::Back(back.min(f64::from(u32::MAX)) as u32))
            .ok_or_else(|| invalid("back(n) takes a whole number of pages, at least 1"));
    }
    if target.contains_key("path") {
        return Err(invalid(
            "path is not supported; pass the configured page name in page",
        ));
    }
    if let Some(key) = target
        .keys()
        .find(|key| !LINK_TARGET_KEYS.contains(&key.as_str()))
    {
        return Err(invalid(&format!("unknown target key '{key}'")));
    }
    let given = |key: &str| target.get(key).is_some_and(|value| !value.is_null());
    // With `app`, `page` names a page of that app.
    let named = [
        given("page") && !given("app"),
        given("tab"),
        given("app"),
        given("url"),
        given("declared"),
    ]
    .into_iter()
    .filter(|named| *named)
    .count();
    if named != 1 {
        return Err(invalid(
            "a target names exactly one of page, tab, app, url or declared",
        ));
    }
    if !given("app") && (given("channel") || given("version")) {
        return Err(invalid("channel and version apply to an { app } target"));
    }
    if given("params") && !(given("page") || given("tab") || given("app")) {
        return Err(invalid(
            "params apply to a { page }, { tab } or { app } target",
        ));
    }
    let params = match target.get("params") {
        None | Some(Value::Null) => None,
        Some(params @ Value::Object(_)) => Some(params.clone()),
        Some(_) => return Err(invalid("params must be an object")),
    };
    let name = |key: &str| {
        target
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| invalid(&format!("{key} must not be empty")))
    };
    if let Some(key) = ["app", "url", "declared"]
        .into_iter()
        .find(|key| given(key))
    {
        // A URL may be a URL object; anything else is a non-empty name.
        if !(key == "url" && target[key].is_object()) {
            name(key)?;
        }
        return Err(lingxia_error::Error::not_supported(format!(
            "a link to {{ {key} }} needs Logic, and this lxapp has `logic: false`; \
             link to one of its pages, its tabs or back, or turn Logic on"
        )));
    }
    if given("tab") {
        return Ok(LinkTarget::Tab {
            name: name("tab")?,
            params,
        });
    }
    Ok(LinkTarget::Page {
        name: name("page")?,
        params,
        // Only `true` replaces; any other value is dropped, as Logic drops it.
        replace: target.get("replace") == Some(&Value::Bool(true)),
    })
}

/// A link to where its page already is does nothing, unless it replaces, which reloads it:
/// `__lxNavForView`'s rule, against what Logic's `page.name` and `page.params` would be.
fn link_stays(target: &LinkTarget, here_name: Option<&str>, here_params: &Value) -> bool {
    let empty = Value::Object(Default::default());
    let here_params = match here_params {
        Value::Null => &empty,
        params => params,
    };
    match target {
        LinkTarget::Back(_) | LinkTarget::Page { replace: true, .. } => false,
        LinkTarget::Tab { name, .. } => here_name == Some(name.as_str()),
        LinkTarget::Page { name, params, .. } => {
            here_name == Some(name.as_str()) && params.as_ref().unwrap_or(&empty) == here_params
        }
    }
}

/// A `<link to>` of a page without Logic, followed natively as Logic's `__lxNavForView`
/// follows it: through the stack's navigation queue, with Logic's stack rules.
pub(crate) async fn follow_link_without_logic(
    page: &crate::page::PageInstance,
    target: Option<Value>,
) -> Result<(), lingxia_error::Error> {
    let target = link_target(target.as_ref().unwrap_or(&Value::Null))?;
    let lxapp = page.owning_lxapp();
    let here_name = lxapp.page_or_plugin_name_by_path(&page.path());
    if link_stays(
        &target,
        here_name.as_deref(),
        &page.automation_state().query,
    ) {
        return Ok(());
    }
    let mut ticket = match lxapp.nav_queue.admit(&format!("link|{target:?}")) {
        crate::nav_queue::Admission::Run(ticket) => ticket,
        // The same link is already waiting its turn; that one moves the stack.
        crate::nav_queue::Admission::Join(_) => return Ok(()),
        crate::nav_queue::Admission::Full => {
            return Err(lingxia_error::Error::invalid_state(format!(
                "{} navigations are already waiting; this one was dropped",
                crate::nav_queue::MAX_WAITING
            )));
        }
    };
    ticket.turn().await;
    // Nothing cancels a link once pressed; the sender only has to outlive the move.
    let (_cancel_tx, mut cancel) = tokio::sync::oneshot::channel();
    match target {
        LinkTarget::Back(delta) => navigate_back(&lxapp, Some(page), delta, &mut cancel).await?,
        LinkTarget::Page {
            name,
            params,
            replace,
        } => {
            if page.plugin_id().is_none() {
                let _ = lxapp.cancel_active_plugin_flow_for_host_nav();
            }
            let options = PageTargetOptions {
                page: Some(name.clone()),
                path: None,
                query: params,
            };
            let url = resolve_page_target_for_caller(&lxapp, Some(page), &options)?;
            if is_tabbar_page_url(&lxapp, &url) {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "'{name}' is a tab; go to it with {{ tab: '{name}' }}"
                )));
            }
            let (nav_type, wait) = match replace {
                true => (NavigationType::Replace, false),
                false => (NavigationType::Forward, true),
            };
            navigate_with_url(lxapp, url, nav_type, wait, &mut cancel).await?;
        }
        LinkTarget::Tab { name, params } => {
            if page.plugin_id().is_some() {
                return Err(lingxia_error::Error::not_supported(
                    "a plugin page cannot go to a tab",
                ));
            }
            let _ = lxapp.cancel_active_plugin_flow_for_host_nav();
            let options = PageTargetOptions {
                page: Some(name.clone()),
                path: None,
                query: params,
            };
            let url = resolve_page_target_for_caller(&lxapp, None, &options)?;
            if !is_tabbar_page_url(&lxapp, &url) {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "'{name}' is not a tab of this lxapp"
                )));
            }
            navigate_with_url(lxapp, url, NavigationType::SwitchTab, false, &mut cancel).await?;
        }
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
            let delta = options.delta.unwrap_or(1);
            let result = navigate_back(&lxapp, caller.as_ref(), delta, &mut cancel).await;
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
    /// A back handler is mounted.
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
    use serde_json::json;

    /// What `link_target` and `link_stays` make of `to`, in the fixture's terms.
    fn read_link(to: &Value, here: Option<&Value>) -> Value {
        let here_name = here.and_then(|here| here["name"].as_str());
        let here_params = here.map_or(Value::Null, |here| here["params"].clone());
        match link_target(to) {
            Ok(target) if link_stays(&target, here_name, &here_params) => json!("stay"),
            Ok(LinkTarget::Back(n)) => json!({ "back": n }),
            Ok(LinkTarget::Page {
                name,
                params,
                replace,
            }) => {
                let mut go = json!({ "page": name });
                if let Some(params) = params {
                    go["params"] = params;
                }
                match replace {
                    true => json!({ "go": go, "replace": true }),
                    false => json!({ "go": go }),
                }
            }
            Ok(LinkTarget::Tab { name, params }) => {
                let mut go = json!({ "tab": name });
                if let Some(params) = params {
                    go["params"] = params;
                }
                json!({ "go": go })
            }
            Err(error) if error.code() == "E_NOT_SUPPORTED" => json!({ "needsLogic": true }),
            Err(error) if error.code() == "E_INVALID_ARG" => json!({ "refused": true }),
            Err(error) => json!({ "unexpected": error.to_string() }),
        }
    }

    /// `link_targets.json` is the table Logic's `__lxNavForView` tests run too.
    #[test]
    fn a_link_target_reads_as_the_shared_table_says_logic_reads_it() {
        let table: Value = serde_json::from_str(include_str!("link_targets.json")).unwrap();
        let cases = table["cases"].as_array().unwrap();
        assert!(cases.len() > 30);
        for case in cases {
            let read = read_link(&case["to"], case.get("here"));
            let expect = &case["expect"];
            let want = if case["needsLogic"] == true {
                json!({ "needsLogic": true })
            } else if expect.get("refused").is_some() {
                json!({ "refused": true })
            } else {
                expect.clone()
            };
            assert_eq!(read, want, "{case}");
        }
    }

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
