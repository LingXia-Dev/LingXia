use crate::i18n::{js_error, js_error_from_business_code_with_detail, js_internal_error};
use crate::message_port;
use crate::navigator::{self, NavigateToAppOptions};
use crate::open_gate::{OpenGate, canceled_open_error, canceled_result};
use futures::channel::oneshot;
use lingxia_platform::traits::app_runtime::SheetPresentation;
use lxapp::nav_queue::{Admission, NavTicket};
use lxapp::{LxApp, NavigationType, PageSvc, startup};
use rong::{
    FromJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, JsonToJSValue, Promise,
    function::Optional,
};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(FromJSObject)]
#[ts_skip]
struct NavTargetInput {
    page: Option<String>,
    tab: Option<String>,
    app: Option<String>,
    url: Option<JSValue>,
    params: Option<JSObject>,
    channel: Option<String>,
    version: Option<String>,
}

const TARGET_KEYS: &[&str] = &["page", "tab", "app", "url", "params", "channel", "version"];

#[derive(FromJSObject)]
#[ts_skip]
struct GoOptions {
    replace: Option<bool>,
    reuse: Option<bool>,
}

/// Options a `placement: 'sheet'` open of another lxapp takes.
const APP_SHEET_KEYS: &[&str] = &["placement", "size", "expandable", "dismissible"];

/// `Some` when `placement` asks for a sheet.
fn app_sheet_request(
    options: &JSObject,
) -> Result<Option<SheetPresentation>, lingxia_error::Error> {
    let placement = options
        .get::<_, JSValue>("placement")
        .map_err(|e| invalid(e.to_string()))?;
    if placement.to_rust::<String>().ok().as_deref() != Some("sheet") {
        return Ok(None);
    }
    if let Some(key) = options
        .keys_as::<String>()
        .map_err(|e| invalid(e.to_string()))?
        .into_iter()
        .find(|key| !APP_SHEET_KEYS.contains(&key.as_str()))
    {
        return Err(invalid(format!(
            "a sheet takes size, expandable and dismissible; got '{key}'"
        )));
    }
    // An option left out reads as undefined, which no typed getter accepts.
    let given = |key: &str| {
        options
            .get::<_, JSValue>(key)
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    };
    let height = match given("size") {
        Some(size) => {
            let size = size
                .into_object()
                .filter(|obj| !obj.is_array())
                .ok_or_else(|| invalid("size must be an object such as { height: '70%' }"))?;
            if let Some(key) = size
                .keys_as::<String>()
                .map_err(|e| invalid(e.to_string()))?
                .into_iter()
                .find(|key| key != "height")
            {
                return Err(invalid(format!(
                    "a sheet's size takes only height; got '{key}'"
                )));
            }
            size.get::<_, JSValue>("height")
                .ok()
                .filter(|value| !value.is_undefined() && !value.is_null())
        }
        None => None,
    };
    let height_ratio = match height
        .map(|value| value.to_rust::<String>())
        .transpose()
        .map_err(|_| invalid("size.height must be a percentage such as '70%'"))?
    {
        Some(height) => {
            let percent = height
                .trim()
                .strip_suffix('%')
                .and_then(|value| value.trim().parse::<f32>().ok())
                .filter(|value| value.is_finite())
                .ok_or_else(|| invalid("size.height must be a percentage such as '70%'"))?;
            let ratio = percent / 100.0;
            if !(SheetPresentation::MIN_HEIGHT_RATIO..=SheetPresentation::MAX_HEIGHT_RATIO)
                .contains(&ratio)
            {
                return Err(invalid("size.height must be between '40%' and '90%'"));
            }
            ratio
        }
        None => SheetPresentation::DEFAULT_HEIGHT_RATIO,
    };
    let flag = |key: &str| -> Result<bool, lingxia_error::Error> {
        given(key)
            .map(|value| value.to_rust::<bool>())
            .transpose()
            .map(|value| value.unwrap_or(true))
            .map_err(|_| invalid(format!("{key} must be a boolean")))
    };
    Ok(Some(SheetPresentation {
        height_ratio,
        expandable: flag("expandable")?,
        dismissible: flag("dismissible")?,
    }))
}

enum NavTarget {
    Page {
        name: String,
        params: Option<JSObject>,
    },
    Tab {
        name: String,
        params: Option<JSObject>,
    },
    App(NavigateToAppOptions),
    Url(String),
}

fn invalid(message: impl Into<String>) -> lingxia_error::Error {
    lingxia_error::Error::invalid_arg(message)
}

fn js_invalid(message: impl Into<String>) -> rong::RongJSError {
    js_error(invalid(message))
}

fn nav_target(value: &JSValue) -> Result<NavTarget, lingxia_error::Error> {
    let Some(object) = value.clone().into_object() else {
        return Err(invalid("a target is { page }, { tab }, { app } or { url }"));
    };
    for key in object
        .keys_as::<String>()
        .map_err(|e| invalid(e.to_string()))?
    {
        if key == "path" {
            return Err(invalid(
                "path is not supported; pass the configured page name in page",
            ));
        }
        if !TARGET_KEYS.contains(&key.as_str()) {
            return Err(invalid(format!("unknown target key '{key}'")));
        }
    }
    let input = value
        .clone()
        .to_rust::<NavTargetInput>()
        .map_err(|e| invalid(e.to_string()))?;
    // With `app`, `page` names a page of that app.
    let page = if input.app.is_some() {
        &None
    } else {
        &input.page
    };
    let named = [
        page.is_some(),
        input.tab.is_some(),
        input.app.is_some(),
        input.url.is_some(),
    ]
    .into_iter()
    .filter(|named| *named)
    .count();
    if named != 1 {
        return Err(invalid(
            "a target names exactly one of page, tab, app or url",
        ));
    }
    let non_empty = |key: &str, value: String| {
        let value = value.trim().to_string();
        if value.is_empty() {
            Err(invalid(format!("{key} must not be empty")))
        } else {
            Ok(value)
        }
    };
    if input.app.is_none() && (input.channel.is_some() || input.version.is_some()) {
        return Err(invalid("channel and version apply to an { app } target"));
    }
    if let Some(app) = input.app {
        return Ok(NavTarget::App(NavigateToAppOptions {
            appid: non_empty("app", app)?,
            path: None,
            page: input.page.map(|page| non_empty("page", page)).transpose()?,
            query: input.params,
            channel: input.channel,
            target_version: input.version,
            sheet: None,
        }));
    }
    if let Some(name) = input.page {
        return Ok(NavTarget::Page {
            name: non_empty("page", name)?,
            params: input.params,
        });
    }
    if let Some(name) = input.tab {
        return Ok(NavTarget::Tab {
            name: non_empty("tab", name)?,
            params: input.params,
        });
    }
    if input.params.is_some() {
        return Err(invalid(
            "params apply to a { page }, { tab } or { app } target",
        ));
    }
    let url = input.url.expect("exactly one key is named");
    let url = crate::url::text_of(&url).ok_or_else(|| invalid("url must be a string or a URL"))?;
    Ok(NavTarget::Url(non_empty("url", url)?))
}

fn page_url(
    lxapp: &LxApp,
    name: &str,
    params: Option<&JSObject>,
) -> Result<String, lingxia_error::Error> {
    let path = lxapp
        .find_page_path_by_name(name)
        .ok_or_else(|| lingxia_error::Error::not_found(format!("page name: {name}")))?;
    append_query(path, params)
}

pub(crate) fn append_query_js(path: String, query: Option<&JSObject>) -> JSResult<String> {
    append_query(path, query).map_err(js_error)
}

fn append_query(path: String, query: Option<&JSObject>) -> Result<String, lingxia_error::Error> {
    let Some(query) = query else {
        return Ok(path);
    };
    let query_json = query.to_json_string().map_err(lxapp::rong_error)?;
    let query: Value = serde_json::from_str(&query_json)?;
    lxapp::append_page_query(path, &query).map_err(lingxia_error::Error::invalid_arg)
}

fn ensure_page_exists_js(lxapp: &LxApp, url: &str) -> JSResult<()> {
    lxapp.ensure_page_exists(url).map_err(js_error)
}

fn normalize_tabbar_path(url: &str) -> String {
    let (path, _) = startup::split_path_query(url);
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

fn current_page_path(lxapp: &LxApp) -> Result<String, lingxia_error::Error> {
    lxapp
        .peek_current_page_path()
        .ok_or_else(|| lingxia_error::Error::internal("No current page found".to_string()))
}

pub(crate) async fn navigate_on_stack(
    lxapp: Arc<LxApp>,
    target_url: String,
    nav_type: NavigationType,
    wait_ready: bool,
) -> JSResult<()> {
    navigate_with_url(lxapp, target_url, nav_type, wait_ready)
        .await
        .map_err(js_error)
}

async fn navigate_with_url(
    lxapp: Arc<LxApp>,
    target_url: String,
    nav_type: NavigationType,
    wait_ready: bool,
) -> Result<(), lingxia_error::Error> {
    let current_path = current_page_path(&lxapp)?;

    if let Some(page) = lxapp.get_page(&current_path) {
        // Resolution belongs to navigate_to_url: pre-resolving here would
        // overwrite the query of a same-route instance already on the stack
        // and wait on the wrong instance's readiness.
        let target_page = page.navigate_to_url(&target_url, nav_type)?;
        if wait_ready {
            target_page
                .wait_webview_ready()
                .await
                .map_err(lingxia_error::Error::internal)?;
        }
        Ok(())
    } else {
        Err(lingxia_error::Error::internal(
            "Current page not found".to_string(),
        ))
    }
}

/// What each waiting `lx.nav` operation of this context returned, so an identical one issued
/// right after it gets the same object.
#[derive(Clone)]
struct NavJoins {
    /// Keeps joins inside one context: a Logic restart's operations never join the old ones.
    context: u64,
    waiting: Rc<RefCell<HashMap<u64, JSObject>>>,
}

impl rong::JSContextService for NavJoins {
    fn on_shutdown(&self) {
        self.waiting.borrow_mut().clear();
    }
}

fn nav_joins(ctx: &JSContext) -> NavJoins {
    static CONTEXTS: AtomicU64 = AtomicU64::new(0);
    if let Some(joins) = ctx.get_service::<NavJoins>() {
        return joins.clone();
    }
    let joins = NavJoins {
        context: CONTEXTS.fetch_add(1, Ordering::Relaxed),
        waiting: Rc::default(),
    };
    ctx.set_service(joins.clone());
    joins
}

/// A queued operation's place: its ticket and how to publish what it returns for joins.
struct Turn {
    ticket: NavTicket,
    joins: NavJoins,
    started: Rc<Cell<bool>>,
}

impl Turn {
    /// Waits for this operation's turn; from then on nothing joins it.
    async fn wait(&mut self) {
        // Yield once so a synchronous JS burst queues against `MAX_WAITING` before the first
        // operation's eager initial poll pops itself from the waiting list.
        let mut yielded = false;
        std::future::poll_fn(|cx| {
            if std::mem::replace(&mut yielded, true) {
                std::task::Poll::Ready(())
            } else {
                cx.waker().wake_by_ref();
                std::task::Poll::Pending
            }
        })
        .await;
        self.ticket.turn().await;
        self.started.set(true);
        self.joins.waiting.borrow_mut().remove(&self.ticket.id());
    }

    fn publish(joins: NavJoins, id: u64, started: &Cell<bool>, object: &JSObject) {
        if !started.get() {
            joins.waiting.borrow_mut().insert(id, object.clone());
        }
    }
}

enum Queued {
    Run(Turn),
    Joined(JSObject),
}

/// Admit an operation to the stack's queue under `key` (its kind and resolved target).
fn enqueue(ctx: &JSContext, lxapp: &LxApp, key: &str) -> JSResult<Queued> {
    let joins = nav_joins(ctx);
    match lxapp.nav_queue.admit(&format!("{}|{key}", joins.context)) {
        Admission::Run(ticket) => Ok(Queued::Run(Turn {
            ticket,
            joins,
            started: Rc::default(),
        })),
        Admission::Join(id) => joins
            .waiting
            .borrow()
            .get(&id)
            .cloned()
            .map(Queued::Joined)
            .ok_or_else(|| js_internal_error("the navigation it repeats is gone")),
        Admission::Full => Err(rong::HostError::new(
            rong::error::E_INVALID_STATE,
            format!(
                "{} navigations are already waiting; this one was dropped",
                lxapp::nav_queue::MAX_WAITING
            ),
        )
        .into()),
    }
}

static UNIQUE_NAV_OPS: AtomicU64 = AtomicU64::new(1);

pub(crate) fn admit_unique(key_prefix: &str, lxapp: &LxApp) -> JSResult<NavTicket> {
    let seq = UNIQUE_NAV_OPS.fetch_add(1, Ordering::Relaxed);
    match lxapp.nav_queue.admit(&format!("unique:{key_prefix}:{seq}")) {
        Admission::Run(ticket) => Ok(ticket),
        Admission::Join(_) => Err(js_internal_error("unique nav ticket unexpectedly joined")),
        Admission::Full => Err(rong::HostError::new(
            rong::error::E_INVALID_STATE,
            format!(
                "{} navigations are already waiting; this one was dropped",
                lxapp::nav_queue::MAX_WAITING
            ),
        )
        .into()),
    }
}

pub(crate) fn queued_unique<Fut>(
    ctx: &JSContext,
    key_prefix: &str,
    operation: impl FnOnce() -> Fut + 'static,
) -> JSResult<JSObject>
where
    Fut: Future<Output = JSResult<()>> + 'static,
{
    let lxapp = LxApp::from_ctx(ctx)?;
    let mut ticket = admit_unique(key_prefix, &lxapp)?;
    Ok(Promise::from_future(ctx, None, async move {
        ticket.turn().await;
        operation().await
    })?
    .into_object())
}

/// Run `operation` at its turn in the stack's queue and return its promise.
fn queued<Fut>(
    ctx: &JSContext,
    key: &str,
    operation: impl FnOnce() -> Fut + 'static,
) -> JSResult<JSObject>
where
    Fut: Future<Output = JSResult<()>> + 'static,
{
    let lxapp = LxApp::from_ctx(ctx)?;
    let mut turn = match enqueue(ctx, &lxapp, key)? {
        Queued::Joined(object) => return Ok(object),
        Queued::Run(turn) => turn,
    };
    let (joins, id, started) = (turn.joins.clone(), turn.ticket.id(), turn.started.clone());
    let promise = Promise::from_future(ctx, None, async move {
        turn.wait().await;
        operation().await
    })?
    .into_object();
    Turn::publish(joins, id, &started, &promise);
    Ok(promise)
}

fn configured_page_url(lxapp: &LxApp, name: &str, params: Option<&JSObject>) -> JSResult<String> {
    let url = page_url(lxapp, name, params).map_err(js_error)?;
    ensure_page_exists_js(lxapp, &url)?;
    Ok(url)
}

/// Whether `name` is one of this lxapp's tab roots.
pub(crate) fn is_tab_name(lxapp: &LxApp, name: &str) -> bool {
    page_url(lxapp, name, None).is_ok_and(|url| is_tabbar_page_url(lxapp, &url))
}

fn tab_url(lxapp: &LxApp, name: &str, params: Option<&JSObject>) -> JSResult<String> {
    let url = page_url(lxapp, name, params).map_err(js_error)?;
    ensure_page_exists_js(lxapp, &url)?;
    if !is_tabbar_page_url(lxapp, &url) {
        return Err(js_invalid(format!(
            "'{name}' is not a tab; go to it with {{ page: '{name}' }}"
        )));
    }
    Ok(url)
}

/// Push a page and return its handle at once. `opened` settles when the page
/// is on screen and `result` when it leaves; a failed open rejects both. A
/// `close()` before the page is on screen stops the open. A tab root pushes its
/// one instance, refused while that instance is on the stack. With `queue`, it opens at its
/// turn; without, it runs inside an operation that already holds the turn.
fn push(
    ctx: &JSContext,
    name: String,
    params: Option<JSObject>,
    queue: bool,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let appid = lxapp.appid.clone();
    let target_url = configured_page_url(&lxapp, &name, params.as_ref())?;
    let mut turn = if queue {
        match enqueue(ctx, &lxapp, &format!("push:{target_url}"))? {
            Queued::Joined(handle) => return Ok(handle),
            Queued::Run(turn) => Some(turn),
        }
    } else {
        None
    };
    let published = turn
        .as_ref()
        .map(|turn| (turn.joins.clone(), turn.ticket.id(), turn.started.clone()));

    let (handle, page_port) = message_port::pair(ctx, "lx.nav.open({ page })")?;
    let pushed: Rc<RefCell<Option<PageSvc>>> = Rc::default();
    let gate = Rc::new(OpenGate::new());
    let (result_tx, result_rx) = oneshot::channel::<JSResult<JSObject>>();

    let open_ctx = ctx.clone();
    let open_slot = pushed.clone();
    let open_gate = gate.clone();
    let opened = Promise::from_future(ctx, None, async move {
        if let Some(turn) = turn.as_mut() {
            turn.wait().await;
        }
        if open_gate.canceled() {
            open_gate.settle(false);
            let _ = result_tx.send(canceled_result(&open_ctx));
            return Err(canceled_open_error());
        }
        let opened = async {
            if queue {
                let _ = lxapp
                    .cancel_active_plugin_flow_for_host_nav()
                    .map_err(js_error)?;
            }
            // Refused before resolving the target: a refused push must not touch the
            // query or opener of a page already on the stack.
            lxapp
                .validate_navigation_entry(&target_url, NavigationType::Forward)
                .map_err(js_error)?;
            let page_svc = lxapp
                .create_page_for_entry_in_ctx(&open_ctx, &target_url)
                .await
                .map_err(|e| js_internal_error(format!("Failed to create the page: {e}")))?;
            page_svc.bind_opener(page_port)?;
            let result = page_svc.bind_result()?;
            *open_slot.borrow_mut() = Some(page_svc.clone());
            navigate_with_url(lxapp.clone(), target_url, NavigationType::Forward, true)
                .await
                .map_err(js_error)?;
            Ok::<_, rong::RongJSError>((page_svc, result))
        }
        .await;
        match opened {
            // A close() that arrived while the page was being shown leaves it at once.
            Ok((page_svc, result)) if open_gate.canceled() => {
                let _ = result_tx.send(Ok(result));
                let _ = page_svc.leave_page();
                open_gate.settle(false);
                Err(canceled_open_error())
            }
            Ok((_, result)) => {
                let _ = result_tx.send(Ok(result));
                open_gate.settle(true);
                Ok(())
            }
            Err(error) => {
                let _ = result_tx.send(Err(error.clone()));
                open_gate.settle(false);
                Err(error)
            }
        }
    })?;
    let result = Promise::from_future(ctx, None, async move {
        match result_rx.await {
            Ok(result) => result,
            Err(_) => Err(js_internal_error("the page was never opened")),
        }
    })?;

    let close = JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<JSObject> {
        let open = pushed.borrow().clone();
        if let Some(page_svc) = open {
            // At its turn the page may be gone already: closing it again does nothing.
            let key = format!("close:{}", page_svc.get_page().instance_id_string());
            return queued(&ctx, &key, move || async move {
                page_svc.leave_page().map_err(js_error)
            });
        }
        gate.cancel();
        let ended = gate.wait();
        Ok(Promise::from_future(&ctx, None, async move {
            let _ = ended.await;
            Ok(())
        })?
        .into_object())
    })?
    .name("close")?;

    handle.set("opened", opened)?;
    handle.set("result", result)?;
    handle.set("close", close)?;
    report_failed_open(ctx, &handle, move |reason| {
        lxapp::debug!("lx.nav.open({{ page: '{name}' }}) did not open: {reason}")
            .with_appid(appid.clone());
    })?;
    if let Some((joins, id, started)) = published {
        Turn::publish(joins, id, &started, &handle);
    }
    Ok(handle)
}

/// Push a page on the main stack without creating a handle or opener port; settles once on screen.
async fn push_plain(ctx: &JSContext, name: String, params: Option<JSObject>) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let _ = lxapp
        .cancel_active_plugin_flow_for_host_nav()
        .map_err(js_error)?;
    let target_url = configured_page_url(&lxapp, &name, params.as_ref())?;
    lxapp
        .validate_navigation_entry(&target_url, NavigationType::Forward)
        .map_err(js_error)?;
    let _page_svc = lxapp
        .create_page_for_entry_in_ctx(ctx, &target_url)
        .await
        .map_err(|e| js_internal_error(format!("Failed to create the page: {e}")))?;
    navigate_with_url(lxapp.clone(), target_url, NavigationType::Forward, true)
        .await
        .map_err(js_error)
}

/// A failed open reaches the caller through the handle, so it is logged at debug only; both
/// promises are marked handled so the twin of the one the caller awaits does not go unhandled.
pub(crate) fn report_failed_open(
    ctx: &JSContext,
    handle: &JSObject,
    report: impl Fn(String) + 'static,
) -> JSResult<()> {
    let opened = handle.get::<_, JSObject>("opened")?;
    // A close() before the page opened is the caller's choice, not a failure.
    let on_failure = JSFunc::new(ctx, move |error: JSValue| {
        let code = error
            .clone()
            .to_rust::<JSObject>()
            .ok()
            .and_then(|object| object.get::<_, String>("code").ok());
        if code.as_deref() != Some(rong::error::E_ABORT) {
            report(describe_error(&error));
        }
    })?;
    opened
        .get::<_, JSFunc>("catch")?
        .call::<_, JSValue>(Some(opened.clone()), (on_failure,))?;
    let result = handle.get::<_, JSObject>("result")?;
    let ignore = JSFunc::new(ctx, |_: JSValue| {})?;
    result
        .get::<_, JSFunc>("catch")?
        .call::<_, JSValue>(Some(result.clone()), (ignore,))?;
    Ok(())
}

fn describe_error(error: &JSValue) -> String {
    error
        .clone()
        .to_rust::<JSObject>()
        .ok()
        .and_then(|object| object.get::<_, String>("message").ok())
        .or_else(|| error.clone().to_rust::<String>().ok())
        .unwrap_or_else(|| "unknown error".to_string())
}

/// Replace the current page. The new page takes over the opener and the
/// result it is owed; replacing a page with its own route reloads it.
async fn replace(ctx: &JSContext, name: String, params: Option<JSObject>) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let _ = lxapp
        .cancel_active_plugin_flow_for_host_nav()
        .map_err(js_error)?;
    let target_url = configured_page_url(&lxapp, &name, params.as_ref())?;
    if is_tabbar_page_url(&lxapp, &target_url) {
        return Err(js_error_from_business_code_with_detail(
            1002,
            format!("a tab cannot replace a page; go to it with {{ tab: '{name}' }}"),
        ));
    }
    let current = lxapp.current_page_svc_in_ctx(ctx).await?;
    let to_self = current_page_path(&lxapp)
        .ok()
        .is_some_and(|path| lxapp.resolve_entry_path(&target_url) == path);
    if !to_self {
        let page_svc = lxapp
            .create_page_for_entry_in_ctx(ctx, &target_url)
            .await
            .map_err(|e| js_internal_error(format!("Failed to create the page: {e}")))?;
        current.hand_over_opener(&page_svc)?;
    }
    navigate_with_url(lxapp.clone(), target_url, NavigationType::Replace, false)
        .await
        .map_err(js_error)
}

async fn switch_tab(ctx: &JSContext, name: String, params: Option<JSObject>) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let _ = lxapp
        .cancel_active_plugin_flow_for_host_nav()
        .map_err(js_error)?;
    let target_url = tab_url(&lxapp, &name, params.as_ref())?;
    lxapp.get_or_create_page(&target_url).mark_entering();
    let page_svc = lxapp.get_or_create_page_in_ctx(ctx, &target_url).await?;
    let _ = page_svc.clear_opener();
    navigate_with_url(lxapp.clone(), target_url, NavigationType::SwitchTab, false)
        .await
        .map_err(js_error)
}

/// `lx.nav.go`: always returns a Promise that settles once navigation completes.
/// For a synchronous handle (`PageHandle` or float/window `PageSurface`), use `lx.nav.open`.
fn go(ctx: JSContext, target_val: JSValue, options: Optional<JSValue>) -> JSResult<JSObject> {
    let target = nav_target(&target_val).map_err(js_error)?;
    let options_obj = match options
        .0
        .filter(|value| !value.is_undefined() && !value.is_null())
    {
        Some(value) => Some(
            value
                .into_object()
                .filter(|obj| !obj.is_array())
                .ok_or_else(|| js_invalid("lx.nav.go options must be a plain object"))?,
        ),
        None => None,
    };
    let given: Vec<String> = match options_obj.as_ref() {
        Some(obj) => obj
            .keys_as::<String>()?
            .into_iter()
            .filter(|key| {
                obj.get::<_, JSValue>(key.as_str())
                    .is_ok_and(|value| !value.is_undefined())
            })
            .collect(),
        None => Vec::new(),
    };
    let has = |key: &str| given.iter().any(|given| given == key);
    let flag = |key: &str| {
        options_obj
            .as_ref()
            .and_then(|o| o.get::<_, Option<bool>>(key).ok().flatten())
            == Some(true)
    };
    let (replace_current, reuse) = (flag("replace"), flag("reuse"));
    match &target {
        NavTarget::Page { .. } if has("placement") => {
            return Err(js_invalid(
                "lx.nav.go({ page }) does not take placement; use lx.nav.open({ page }, { placement })",
            ));
        }
        NavTarget::Page { .. } => {
            if let Some(key) = given
                .iter()
                .find(|key| !matches!(key.as_str(), "replace" | "reuse"))
            {
                return Err(js_invalid(format!(
                    "'{key}' is a surface option; use lx.nav.open({{ page }}, {{ placement, {key} }})"
                )));
            }
        }
        NavTarget::Tab { .. } => {
            if let Some(key) = given.first() {
                return Err(js_invalid(format!(
                    "a {{ tab }} target takes no options; got '{key}'"
                )));
            }
        }
        NavTarget::App(_) => {
            if !given.is_empty() && !has("placement") {
                return Err(js_invalid(
                    "lx.nav.go({ app }) options need a placement: 'sheet', or 'main' | 'aside' from the control app",
                ));
            }
        }
        NavTarget::Url(_) => {}
    }
    let sheet_request = match (&target, options_obj.as_ref()) {
        (NavTarget::App(_), Some(obj)) => app_sheet_request(obj).map_err(js_error)?,
        _ => None,
    };
    let task_ctx = ctx.clone();
    let lxapp = LxApp::from_ctx(&ctx)?;
    let promise = match target {
        NavTarget::Page { name, params } if reuse => {
            let url = configured_page_url(&lxapp, &name, params.as_ref())?;
            let key = format!("reuse:{replace_current}:{url}");
            return queued(&ctx, &key, move || async move {
                go_reuse(&task_ctx, name, params, replace_current).await
            });
        }
        NavTarget::Page { name, params } if !replace_current => {
            // Share `push:{url}` with `lx.nav.open` so a concurrent `go` and `open` to the same
            // page merge into one stack move rather than racing or refusing the second.
            let handle = push(&ctx, name, params, true)?;
            // A derived promise: `opened` itself is marked handled, but this one is the caller's.
            let opened = handle.get::<_, JSObject>("opened")?;
            return opened
                .get::<_, JSFunc>("then")?
                .call::<_, JSObject>(Some(opened.clone()), ());
        }
        NavTarget::Page { name, params } => {
            let key = format!(
                "replace:{}",
                configured_page_url(&lxapp, &name, params.as_ref())?
            );
            return queued(&ctx, &key, move || async move {
                replace(&task_ctx, name, params).await
            });
        }
        NavTarget::Tab { name, params } => {
            let key = format!("tab:{}", tab_url(&lxapp, &name, params.as_ref())?);
            return queued(&ctx, &key, move || async move {
                switch_tab(&task_ctx, name, params).await
            });
        }
        // Any lxapp may open another as a sheet over itself, and gets its handle.
        NavTarget::App(options) if let Some(sheet) = sheet_request => {
            Promise::from_future(&ctx, None, async move {
                navigator::open_app_sheet(task_ctx, options, sheet).await
            })?
        }
        // With a placement another app opens as a shell surface, and resolves to its handle.
        NavTarget::App(_) if has("placement") => {
            let target_obj = target_val
                .into_object()
                .ok_or_else(|| js_invalid("target must be an object"))?;
            Promise::from_future(&ctx, None, async move {
                crate::surface::open_app(
                    task_ctx,
                    target_obj,
                    options_obj.map(JSObject::into_js_value),
                )
                .await
            })?
        }
        // Without options another app opens as a plain navigation.
        NavTarget::App(options) => Promise::from_future(&ctx, None, async move {
            navigator::navigate_to_app(task_ctx, options).await
        })?,
        NavTarget::Url(url) => Promise::from_future(&ctx, None, async move {
            crate::surface::open_url_text(task_ctx, url, Optional(options_obj)).await
        })?,
    };
    Ok(promise.into_object())
}

/// `lx.nav.open`: always returns a handle synchronously for a `{ page }` target — pushed on the
/// main stack (`PageHandle`) or, with `placement`, opened as a float or window (`PageSurface`).
fn open(ctx: JSContext, target_val: JSValue, options: Optional<JSValue>) -> JSResult<JSObject> {
    let target = nav_target(&target_val).map_err(js_error)?;
    let (name, params) = match target {
        NavTarget::Page { name, params } => (name, params),
        NavTarget::Tab { .. } | NavTarget::App(_) | NavTarget::Url(_) => {
            return Err(js_invalid(
                "lx.nav.open only takes a { page } target; use lx.nav.go(...) for { tab }, { app }, or { url }",
            ));
        }
    };
    let options_obj = match options
        .0
        .filter(|value| !value.is_undefined() && !value.is_null())
    {
        Some(value) => Some(
            value
                .into_object()
                .filter(|obj| !obj.is_array())
                .ok_or_else(|| js_invalid("lx.nav.open options must be a plain object"))?,
        ),
        None => None,
    };
    let given: Vec<String> = match options_obj.as_ref() {
        Some(obj) => obj
            .keys_as::<String>()?
            .into_iter()
            .filter(|key| {
                obj.get::<_, JSValue>(key.as_str())
                    .is_ok_and(|value| !value.is_undefined())
            })
            .collect(),
        None => Vec::new(),
    };
    let has = |key: &str| given.iter().any(|given| given == key);
    if let Some(stack) = ["replace", "reuse"].into_iter().find(|key| has(key)) {
        return Err(js_invalid(format!(
            "{stack} moves the main stack; use lx.nav.go({{ page }}, {{ {stack}: true }})"
        )));
    }
    if has("placement") {
        let params_val = params.map(|obj| obj.into_js_value());
        return crate::surface::open_page(ctx, name, params_val, options_obj);
    }
    if let Some(key) = given.first() {
        return Err(js_invalid(format!(
            "'{key}' applies to a page opened with placement: 'float' | 'window'"
        )));
    }
    push(&ctx, name, params, true)
}

fn nav_surface(ctx: JSContext, key: String) -> JSResult<JSValue> {
    let trimmed = key.trim().to_string();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(js_invalid("key must be 1 to 128 UTF-8 bytes"));
    }
    crate::surface::get_surface(ctx, trimmed)
}

/// Whether `name` names one of this lxapp's pages; anything but a string is not one.
fn is_page(ctx: JSContext, name: JSValue) -> JSResult<bool> {
    if !name.is_string() {
        return Ok(false);
    }
    let name = name.to_rust::<String>()?;
    Ok(LxApp::from_ctx(&ctx)?
        .find_page_path_by_name(&name)
        .is_some())
}

/// `go(target, { reuse: true })`: back to the topmost open instance of the page, or open it as
/// a plain `go` would (pushed, or replacing the current page with `replace`).
async fn go_reuse(
    ctx: &JSContext,
    name: String,
    params: Option<JSObject>,
    replace_current: bool,
) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let _ = lxapp
        .cancel_active_plugin_flow_for_host_nav()
        .map_err(js_error)?;
    let target_url = configured_page_url(&lxapp, &name, params.as_ref())?;
    if lxapp.reuse_page(&target_url).map_err(js_error)? {
        return wait_current_ready(&lxapp).await;
    }
    if replace_current {
        return replace(ctx, name, params).await;
    }
    push_plain(ctx, name, params).await
}

pub(crate) async fn wait_top_ready(lxapp: &LxApp) -> JSResult<()> {
    wait_current_ready(lxapp).await
}

async fn wait_current_ready(lxapp: &LxApp) -> JSResult<()> {
    if let Some(path) = lxapp.peek_current_page()
        && let Some(page) = lxapp.get_page(&path)
    {
        page.wait_webview_ready()
            .await
            .map_err(|error| js_error(lingxia_error::Error::internal(error)))?;
    }
    Ok(())
}

/// Pop `n` pages (default one), stopping at the root. Resolves once the
/// revealed page is ready.
fn back(ctx: JSContext, n: Optional<f64>) -> JSResult<JSObject> {
    let n = n.0.unwrap_or(1.0);
    if !(n.is_finite() && n >= 1.0 && n.fract() == 0.0) {
        return Err(js_invalid(
            "back(n) takes a whole number of pages, at least 1",
        ));
    }
    let task_ctx = ctx.clone();
    queued(&ctx, &format!("back:{n}"), move || async move {
        back_now(&task_ctx, n).await
    })
}

/// `back(n)` at its turn: the stack it pops is the one left by the operations before it.
async fn back_now(ctx: &JSContext, n: f64) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let _ = lxapp
        .cancel_active_plugin_flow_for_host_nav()
        .map_err(js_error)?;
    let depth = lxapp.get_page_stack().len().saturating_sub(1);
    let delta = (n as usize).min(depth);
    if delta == 0 {
        return Ok(());
    }
    let current_path = current_page_path(&lxapp).map_err(js_error)?;
    let page = lxapp
        .get_page(&current_path)
        .ok_or_else(|| js_error(lingxia_error::Error::internal("Current page not found")))?;
    page.navigate_back(delta as u32).map_err(js_error)?;
    wait_current_ready(&lxapp).await
}

/// Clear the stack and start again at a page or tab. Every discarded page's
/// result settles canceled.
fn reset(ctx: JSContext, target: JSValue) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let target_url = match nav_target(&target).map_err(js_error)? {
        NavTarget::Page { name, params } => configured_page_url(&lxapp, &name, params.as_ref())?,
        NavTarget::Tab { name, params } => tab_url(&lxapp, &name, params.as_ref())?,
        NavTarget::App(_) | NavTarget::Url(_) => {
            return Err(js_invalid("reset takes a { page } or { tab } target"));
        }
    };
    queued(&ctx, &format!("reset:{target_url}"), move || async move {
        lxapp.relaunch(&target_url).map(|_| ()).map_err(js_error)
    })
}

#[derive(FromJSObject)]
#[ts_skip]
struct CurrentEvent {
    revision: u64,
    current: JSValue,
}

/// `lx.nav.current.get()`: the main stack's top page as `{ page, params }`; `null` before the first.
fn current_get(ctx: JSContext) -> JSResult<JSValue> {
    let (_, current) = LxApp::from_ctx(&ctx)?.nav_current();
    current.to_string().as_str().json_to_js_value(&ctx)
}

/// Follow `lx.nav.current`, starting with the current value: once per navigation.
fn current_watch(ctx: JSContext, callback: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.nav.current.watch", callback)?;
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let last_revision = Rc::new(std::cell::Cell::new(0u64));
        let event_revision = last_revision.clone();
        let event_callback = callback.clone();
        let handler = JSFunc::new(&ctx, move |event: CurrentEvent| {
            if event.revision <= event_revision.get() {
                return;
            }
            event_revision.set(event.revision);
            let _ = event_callback.call::<_, ()>(None, (event.current,));
        })?;
        // Register first, then snapshot: an event queued across this boundary carries a
        // revision the snapshot already covers and is dropped.
        let token = lxapp::register_app_handler(&ctx, lxapp::NAV_CURRENT_CHANGE_EVENT, handler)?;
        let (revision, current) = LxApp::from_ctx(&ctx)?.nav_current();
        if revision >= last_revision.get() {
            last_revision.set(revision);
            let value = current.to_string().as_str().json_to_js_value(&ctx)?;
            let _ = callback.call::<_, ()>(None, (value,));
        }
        let off_ctx = ctx.clone();
        let unsubscribed = std::cell::Cell::new(false);
        JSFunc::new(&ctx, move || {
            if !unsubscribed.replace(true) {
                lxapp::unregister_app_handler_token(
                    &off_ctx,
                    lxapp::NAV_CURRENT_CHANGE_EVENT,
                    token,
                );
            }
        })
    })
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_nav_property(ctx)
}

// Typed by hand in the prelude: `go`'s return depends on its target, which
// js_api cannot express.
fn nav_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let namespace = JSObject::new(ctx);
    namespace.set("go", JSFunc::new(ctx, go)?.name("go")?)?;
    namespace.set("open", JSFunc::new(ctx, open)?.name("open")?)?;
    namespace.set("surface", JSFunc::new(ctx, nav_surface)?.name("surface")?)?;
    namespace.set("isPage", JSFunc::new(ctx, is_page)?.name("isPage")?)?;
    namespace.set("back", JSFunc::new(ctx, back)?.name("back")?)?;
    namespace.set("reset", JSFunc::new(ctx, reset)?.name("reset")?)?;
    let current = JSObject::new(ctx);
    current.set("get", JSFunc::new(ctx, current_get)?.name("get")?)?;
    current.set("watch", JSFunc::new(ctx, current_watch)?.name("watch")?)?;
    namespace.set("current", current)?;
    namespace.set(
        "leaveApp",
        JSFunc::new(ctx, navigator::navigate_back_app)?.name("leaveApp")?,
    )?;
    Ok(namespace)
}

fn plugin_page_url(
    lxapp: &LxApp,
    plugin_id: &str,
    name: &str,
    params: Option<&JSObject>,
) -> JSResult<String> {
    let rel = lxapp
        .find_plugin_page_path_by_name(plugin_id, name)
        .or_else(|| lxapp.find_plugin_page_path(plugin_id, name))
        .ok_or_else(|| {
            js_error(lingxia_error::Error::not_found(format!(
                "plugin '{plugin_id}' page '{name}'"
            )))
        })?;
    let base = lxapp::build_plugin_page_path(plugin_id, &rel);
    let url = append_query(base, params).map_err(js_error)?;
    ensure_page_exists_js(lxapp, &url)?;
    Ok(url)
}

fn plugin_nav_target(value: &JSValue) -> Result<(String, Option<JSObject>), lingxia_error::Error> {
    let Some(object) = value.clone().into_object() else {
        return Err(invalid("a plugin nav target is { page, params? }"));
    };
    for key in object
        .keys_as::<String>()
        .map_err(|e| invalid(e.to_string()))?
    {
        if key != "page" && key != "params" {
            return Err(invalid(format!(
                "plugin lx.nav.go only supports {{ page, params? }}, got '{key}'"
            )));
        }
    }
    let input = value
        .clone()
        .to_rust::<NavTargetInput>()
        .map_err(|e| invalid(e.to_string()))?;
    let Some(page) = input
        .page
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
    else {
        return Err(invalid(
            "plugin lx.nav.go target requires a non-empty 'page'",
        ));
    };
    Ok((page, input.params))
}

fn plugin_push(
    ctx: &JSContext,
    plugin_id: String,
    name: String,
    params: Option<JSObject>,
    queue: bool,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let appid = lxapp.appid.clone();
    let target_url = plugin_page_url(&lxapp, &plugin_id, &name, params.as_ref())?;
    let mut turn = if queue {
        match enqueue(
            ctx,
            &lxapp,
            &format!("plugin-push:{plugin_id}:{target_url}"),
        )? {
            Queued::Joined(handle) => return Ok(handle),
            Queued::Run(turn) => Some(turn),
        }
    } else {
        None
    };
    let published = turn
        .as_ref()
        .map(|turn| (turn.joins.clone(), turn.ticket.id(), turn.started.clone()));

    let (handle, page_port) = message_port::pair(ctx, "lx.plugin.nav.open({ page })")?;
    let pushed: Rc<RefCell<Option<PageSvc>>> = Rc::default();
    let gate = Rc::new(OpenGate::new());
    let (result_tx, result_rx) = oneshot::channel::<JSResult<JSObject>>();

    let open_ctx = ctx.clone();
    let open_slot = pushed.clone();
    let open_gate = gate.clone();
    let flow_plugin_id = plugin_id.clone();
    let opened = Promise::from_future(ctx, None, async move {
        if let Some(turn) = turn.as_mut() {
            turn.wait().await;
        }
        if open_gate.canceled() {
            open_gate.settle(false);
            let _ = result_tx.send(canceled_result(&open_ctx));
            return Err(canceled_open_error());
        }
        let opened = async {
            lxapp
                .plugin_flow_base_index(&flow_plugin_id)
                .map_err(js_error)?;
            lxapp
                .validate_navigation_entry(&target_url, NavigationType::Forward)
                .map_err(js_error)?;
            let page_svc = lxapp
                .create_page_for_entry_in_ctx(&open_ctx, &target_url)
                .await
                .map_err(|e| js_internal_error(format!("Failed to create the page: {e}")))?;
            page_svc.bind_opener(page_port)?;
            let result = page_svc.bind_result()?;
            *open_slot.borrow_mut() = Some(page_svc.clone());
            navigate_with_url(lxapp.clone(), target_url, NavigationType::Forward, true)
                .await
                .map_err(js_error)?;
            Ok::<_, rong::RongJSError>((page_svc, result))
        }
        .await;
        match opened {
            Ok((page_svc, result)) if open_gate.canceled() => {
                let _ = result_tx.send(Ok(result));
                let _ = page_svc.leave_page();
                open_gate.settle(false);
                Err(canceled_open_error())
            }
            Ok((_, result)) => {
                let _ = result_tx.send(Ok(result));
                open_gate.settle(true);
                Ok(())
            }
            Err(error) => {
                let _ = result_tx.send(Err(error.clone()));
                open_gate.settle(false);
                Err(error)
            }
        }
    })?;
    let result = Promise::from_future(ctx, None, async move {
        match result_rx.await {
            Ok(result) => result,
            Err(_) => Err(js_internal_error("the page was never opened")),
        }
    })?;

    let close = JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<JSObject> {
        let open = pushed.borrow().clone();
        if let Some(page_svc) = open {
            let key = format!("close:{}", page_svc.get_page().instance_id_string());
            return queued(&ctx, &key, move || async move {
                page_svc.leave_page().map_err(js_error)
            });
        }
        gate.cancel();
        let ended = gate.wait();
        Ok(Promise::from_future(&ctx, None, async move {
            let _ = ended.await;
            Ok(())
        })?
        .into_object())
    })?
    .name("close")?;

    handle.set("opened", opened)?;
    handle.set("result", result)?;
    handle.set("close", close)?;
    let log_plugin = plugin_id;
    report_failed_open(ctx, &handle, move |reason| {
        lxapp::debug!("plugin lx.nav.open({{ page: '{name}' }}) did not open: {reason}")
            .with_appid(appid.clone())
            .with_plugin(log_plugin.clone());
    })?;
    if let Some((joins, id, started)) = published {
        Turn::publish(joins, id, &started, &handle);
    }
    Ok(handle)
}

async fn plugin_push_plain(
    ctx: &JSContext,
    plugin_id: String,
    name: String,
    params: Option<JSObject>,
) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    lxapp.plugin_flow_base_index(&plugin_id).map_err(js_error)?;
    let target_url = plugin_page_url(&lxapp, &plugin_id, &name, params.as_ref())?;
    lxapp
        .validate_navigation_entry(&target_url, NavigationType::Forward)
        .map_err(js_error)?;
    let _page_svc = lxapp
        .create_page_for_entry_in_ctx(ctx, &target_url)
        .await
        .map_err(|e| js_internal_error(format!("Failed to create the page: {e}")))?;
    navigate_with_url(lxapp.clone(), target_url, NavigationType::Forward, true)
        .await
        .map_err(js_error)
}

async fn plugin_replace(
    ctx: &JSContext,
    plugin_id: String,
    name: String,
    params: Option<JSObject>,
) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    lxapp.plugin_flow_base_index(&plugin_id).map_err(js_error)?;
    let target_url = plugin_page_url(&lxapp, &plugin_id, &name, params.as_ref())?;
    let current = lxapp.current_page_svc_in_ctx(ctx).await?;
    let to_self = current_page_path(&lxapp)
        .ok()
        .is_some_and(|path| lxapp.resolve_entry_path(&target_url) == path);
    if !to_self {
        let page_svc = lxapp
            .create_page_for_entry_in_ctx(ctx, &target_url)
            .await
            .map_err(|e| js_internal_error(format!("Failed to create the page: {e}")))?;
        current.hand_over_opener(&page_svc)?;
    }
    navigate_with_url(lxapp.clone(), target_url, NavigationType::Replace, false)
        .await
        .map_err(js_error)
}

async fn plugin_go_reuse(
    ctx: &JSContext,
    plugin_id: String,
    name: String,
    params: Option<JSObject>,
    replace_current: bool,
) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    lxapp.plugin_flow_base_index(&plugin_id).map_err(js_error)?;
    let target_url = plugin_page_url(&lxapp, &plugin_id, &name, params.as_ref())?;
    if lxapp
        .reuse_plugin_page(&plugin_id, &target_url)
        .map_err(js_error)?
    {
        return wait_current_ready(&lxapp).await;
    }
    if replace_current {
        return plugin_replace(ctx, plugin_id, name, params).await;
    }
    plugin_push_plain(ctx, plugin_id, name, params).await
}

async fn plugin_back_now(ctx: &JSContext, plugin_id: String, n: f64) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let base = lxapp.plugin_flow_base_index(&plugin_id).map_err(js_error)?;
    let stack_len = lxapp.get_page_stack().len();
    // Clamp so plugin `back(n)` stops at the plugin flow's entry page and never pops host pages.
    let max_plugin_back = stack_len.saturating_sub(base).saturating_sub(1);
    let delta = (n as usize).min(max_plugin_back);
    if delta == 0 {
        return Ok(());
    }
    let current_path = current_page_path(&lxapp).map_err(js_error)?;
    let page = lxapp
        .get_page(&current_path)
        .ok_or_else(|| js_error(lingxia_error::Error::internal("Current page not found")))?;
    page.navigate_back(delta as u32).map_err(js_error)?;
    wait_current_ready(&lxapp).await
}

pub(crate) fn plugin_nav_namespace(
    ctx: &JSContext,
    scope: &lxapp::lx::LxPluginScope,
) -> JSResult<JSObject> {
    let namespace = JSObject::new(ctx);
    let plugin_id = scope.plugin_id().to_string();

    let go_plugin_id = plugin_id.clone();
    let go = JSFunc::new(
        ctx,
        move |ctx: JSContext,
              target: JSValue,
              options: Optional<GoOptions>|
              -> JSResult<JSObject> {
            let (name, params) = plugin_nav_target(&target).map_err(js_error)?;
            let (replace_current, reuse) = options.0.map_or((false, false), |opts| {
                (opts.replace == Some(true), opts.reuse == Some(true))
            });
            let lxapp = LxApp::from_ctx(&ctx)?;
            let pid = go_plugin_id.clone();
            if reuse {
                let url = plugin_page_url(&lxapp, &pid, &name, params.as_ref())?;
                let key = format!("plugin-reuse:{pid}:{replace_current}:{url}");
                let task_ctx = ctx.clone();
                return queued(&ctx, &key, move || async move {
                    plugin_go_reuse(&task_ctx, pid, name, params, replace_current).await
                });
            }
            if !replace_current {
                let url = plugin_page_url(&lxapp, &pid, &name, params.as_ref())?;
                let key = format!("plugin-go:{pid}:{url}");
                let task_ctx = ctx.clone();
                return queued(&ctx, &key, move || async move {
                    plugin_push_plain(&task_ctx, pid, name, params).await
                });
            }
            let url = plugin_page_url(&lxapp, &pid, &name, params.as_ref())?;
            let key = format!("plugin-replace:{pid}:{url}");
            let task_ctx = ctx.clone();
            queued(&ctx, &key, move || async move {
                plugin_replace(&task_ctx, pid, name, params).await
            })
        },
    )?
    .name("go")?;

    let open_plugin_id = plugin_id.clone();
    let open = JSFunc::new(
        ctx,
        move |ctx: JSContext, target: JSValue| -> JSResult<JSObject> {
            let (name, params) = plugin_nav_target(&target).map_err(js_error)?;
            plugin_push(&ctx, open_plugin_id.clone(), name, params, true)
        },
    )?
    .name("open")?;

    let back_plugin_id = plugin_id.clone();
    let back = JSFunc::new(
        ctx,
        move |ctx: JSContext, n: Optional<f64>| -> JSResult<JSObject> {
            let n = n.0.unwrap_or(1.0);
            if !(n.is_finite() && n >= 1.0 && n.fract() == 0.0) {
                return Err(js_invalid(
                    "back(n) takes a whole number of pages, at least 1",
                ));
            }
            let pid = back_plugin_id.clone();
            let task_ctx = ctx.clone();
            queued(
                &ctx,
                &format!("plugin-back:{pid}:{n}"),
                move || async move { plugin_back_now(&task_ctx, pid, n).await },
            )
        },
    )?
    .name("back")?;

    let get_plugin_id = plugin_id.clone();
    let current_get = JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<JSValue> {
        let (_, current) = LxApp::from_ctx(&ctx)?.plugin_nav_current(&get_plugin_id);
        current.to_string().as_str().json_to_js_value(&ctx)
    })?
    .name("get")?;

    let watch_plugin_id = plugin_id;
    let current_watch = JSFunc::new(
        ctx,
        move |ctx: JSContext, callback: JSFunc, options: Optional<JSValue>| -> JSResult<JSFunc> {
            let callback =
                crate::callback::reported(&ctx, "lx.plugin.nav.current.watch", callback)?;
            let pid = watch_plugin_id.clone();
            let event_name = format!("{}::{pid}", lxapp::NAV_CURRENT_CHANGE_EVENT);
            let sub_ctx = ctx.clone();
            lxapp::lx::subscribe(&sub_ctx, options.0, move || {
                let last_revision = Rc::new(Cell::new(0u64));
                let event_revision = last_revision.clone();
                let event_callback = callback.clone();
                let handler = JSFunc::new(&ctx, move |event: CurrentEvent| {
                    if event.revision <= event_revision.get() {
                        return;
                    }
                    event_revision.set(event.revision);
                    let _ = event_callback.call::<_, ()>(None, (event.current,));
                })?;
                let token = lxapp::register_app_handler(&ctx, &event_name, handler)?;
                let (revision, current) = LxApp::from_ctx(&ctx)?.plugin_nav_current(&pid);
                if revision >= last_revision.get() {
                    last_revision.set(revision);
                    let value = current.to_string().as_str().json_to_js_value(&ctx)?;
                    let _ = callback.call::<_, ()>(None, (value,));
                }
                let off_ctx = ctx.clone();
                let unsubscribed = Cell::new(false);
                JSFunc::new(&ctx, move || {
                    if !unsubscribed.replace(true) {
                        lxapp::unregister_app_handler_token(&off_ctx, &event_name, token);
                    }
                })
            })
        },
    )?
    .name("watch")?;

    let current = JSObject::new(ctx);
    current.set("get", current_get)?;
    current.set("watch", current_watch)?;

    namespace.set("go", go)?;
    namespace.set("open", open)?;
    namespace.set("back", back)?;
    namespace.set("current", current)?;
    Ok(namespace)
}

rong::js_api! {
    fn register_nav_property(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        const nav: "NavApi" = nav_namespace(ctx)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rong::{JSEngine, RongJS, Source};

    /// A push that fails reports once, and awaiting only `opened` leaves no
    /// unhandled `result` behind.
    #[tokio::test(flavor = "current_thread")]
    async fn a_failed_open_is_reported_once() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                let handle: JSObject = ctx
                    .eval(Source::from_bytes(
                        "const failure = Promise.reject(new Error('no such page'));\
                         ({ opened: failure, result: failure.then(() => {}) })",
                    ))
                    .unwrap();
                let reports = Rc::new(RefCell::new(Vec::<String>::new()));
                let sink = reports.clone();
                report_failed_open(&ctx, &handle, move |reason| sink.borrow_mut().push(reason))
                    .unwrap();
                for _ in 0..3 {
                    tokio::task::yield_now().await;
                }
                assert_eq!(*reports.borrow(), vec!["no such page".to_string()]);
            })
            .await;
    }
}
