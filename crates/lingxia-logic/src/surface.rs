use crate::authorization::{self, LogicRoute};
use crate::i18n::js_error;
use crate::open_gate::{OpenGate, canceled_open_error, canceled_result};
use crate::surface_handle;
use crate::url::{is_http_url, split_url_scheme_host};
use futures::{
    StreamExt,
    channel::{mpsc, oneshot},
};
use lingxia_platform::traits::app_runtime::SheetPresentation;
use lingxia_platform::traits::links::{Links, OpenUrlRequest, OpenUrlTarget, Opened};
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::ui::WindowChrome;
use lingxia_platform::traits::ui::{SurfaceKind, SurfacePosition};
use lxapp::{
    AppHandlerUnsub, BROWSER_TAB_CLOSED_EVENT, LxApp, PageQueryInput, PageSurfaceRequest,
    PageSurfaceTarget, PageTarget, app_handler_unsub, publish_app_event, register_app_handler,
    try_get,
};
use rong::{
    Class, Held, HostError, IntoJSObject, JSContext, JSContextService, JSFunc, JSObject, JSResult,
    JSValue, Promise,
    function::{Optional, Rest, This},
    js_class, js_method,
};
use rong_event::{Emitter, EmitterExt, EventEmitter, EventKey};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use uuid::Uuid;

struct ClosedRegistration {
    sender: oneshot::Sender<JSSurfaceClosed>,
}

static SURFACE_CLOSED: OnceLock<Mutex<HashMap<String, Vec<ClosedRegistration>>>> = OnceLock::new();
struct VisibilityRegistration {
    sender: mpsc::UnboundedSender<bool>,
    // Suppress delayed native echoes that would otherwise replay an older
    // visibility state after a newer opener-driven transition.
    last_visible: bool,
}

static SURFACE_VISIBILITY: OnceLock<Mutex<HashMap<String, Vec<VisibilityRegistration>>>> =
    OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ManagedHandleKey {
    app_id: String,
    session_id: u64,
    surface_id: String,
}

/// An `AppSurface` handle per caller and app session, so every open and
/// `lx.control.workspace.get({ app })` hand back one object.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct AppHandleKey {
    app_id: String,
    session_id: u64,
    target_app_id: String,
    target_session_id: u64,
}

thread_local! {
    static MANAGED_HANDLE_CACHE: RefCell<HashMap<ManagedHandleKey, JSObject>> =
        RefCell::new(HashMap::new());
    static APP_HANDLE_CACHE: RefCell<HashMap<AppHandleKey, JSObject>> =
        RefCell::new(HashMap::new());
}

#[derive(Clone)]
struct ManagedHandleCacheScope {
    app_id: String,
    session_id: u64,
}

impl JSContextService for ManagedHandleCacheScope {
    fn on_shutdown(&self) {
        MANAGED_HANDLE_CACHE.with(|cache| {
            remove_managed_handles_for_session(
                &mut cache.borrow_mut(),
                &self.app_id,
                self.session_id,
            );
        });
        APP_HANDLE_CACHE.with(|cache| {
            cache
                .borrow_mut()
                .retain(|key, _| key.app_id != self.app_id || key.session_id != self.session_id);
        });
    }
}

fn remove_managed_handles_for_session<T>(
    cache: &mut HashMap<ManagedHandleKey, T>,
    app_id: &str,
    session_id: u64,
) {
    cache.retain(|key, _| key.app_id != app_id || key.session_id != session_id);
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSSurfaceClosed {
    reason: String,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSSurfaceVisibility {
    /// Which side initiated the visibility change. "opener" when the caller
    /// holds the opener-side surface, "page" when the page-side surface drove
    /// it. Lets analytics / logging distinguish without having to wire extra
    /// state through the caller.
    source: String,
}

#[js_class(clone)]
struct JSSurface {
    /// Empty while a page handle's open is pending.
    id: RefCell<String>,
    /// Held by this surface's object, as is `peer`.
    message_port: Held<JSObject>,
    /// Bus for surface lifecycle events: "show", "hide", "close". Single
    /// emitter shared across event names — EventKey discriminates listeners.
    event_emitter: EventEmitter,
    /// Pointer to the sibling surface (opener ↔ page). When opener calls
    /// `show()/hide()` the event must also fire on the page-side Surface JS
    /// object so observers there see the visibility transition, and vice
    /// versa. Filled after both instances exist; before that it is None.
    peer: RefCell<Option<Held<JSObject>>>,
    /// Last-known visibility, mirrored from native. Reads through the JS
    /// `visible` property; we update both this cell and the JS-visible field
    /// in lockstep so consumers can branch on `surface.visible` declaratively.
    visible: Cell<bool>,
    /// True until close() fires. Becomes false in the close emit path so
    /// post-close `show()`/`hide()` are caught early instead of bouncing off
    /// the platform layer with an opaque error.
    alive: Cell<bool>,
    /// The call the developer got this handle from; a failing listener is reported under
    /// it, as `lx.nav.open({ page }).visible.watch`.
    api: Cell<&'static str>,
}

#[js_class]
impl JSSurface {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_NOT_SUPPORTED,
            "Surface cannot be directly constructed",
        )
        .with_name("TypeError")
        .into())
    }

    #[js_method(rename = "close", ts_return = "Promise<void>")]
    fn close(&self, ctx: JSContext) -> JSResult<Promise> {
        let lxapp = LxApp::from_ctx(&ctx)?;
        let id = self.id.borrow().clone();
        Promise::from_future(&ctx, None, async move {
            lxapp
                .close_surface(&id, "programmatic")
                .map_err(|err| surface_error(SurfaceErrorCode::Failed, err))?;
            Ok(())
        })
    }

    #[js_method(rename = "send")]
    fn post_message(&self, ctx: JSContext, payload: JSValue) -> JSResult<()> {
        crate::message_port::emit_message(&self.port(&ctx)?, payload)
    }

    #[js_method(rename = "onMessage")]
    fn on_message(
        &self,
        ctx: JSContext,
        handler: JSFunc,
        options: Optional<JSValue>,
    ) -> JSResult<JSFunc> {
        lxapp::lx::subscribe(&ctx, options.0, || {
            let api = format!("{}.onMessage", self.api.get());
            let handler = crate::callback::reported(&ctx, &api, handler)?;
            crate::message_port::add_message_listener(&self.port(&ctx)?, handler)
        })
    }

    #[js_method(rename = "onClose")]
    fn on_close(
        this: This<JSObject>,
        handler: JSFunc,
        options: Optional<JSValue>,
    ) -> JSResult<JSFunc> {
        let ctx = this.context();
        lxapp::lx::subscribe(&ctx, options.0, || {
            add_event_listener_for(&this, "close", handler)
        })
    }

    #[js_method(adopt)]
    fn adopt(&self, owner: &JSObject) -> JSResult<()> {
        self.message_port.adopt(owner)
    }
}

impl JSSurface {
    fn port(&self, ctx: &JSContext) -> JSResult<JSObject> {
        self.message_port.get(ctx)?.ok_or_else(closed_surface_error)
    }

    fn peer(&self, ctx: &JSContext) -> JSResult<Option<JSObject>> {
        let peer = self.peer.borrow().clone();
        Ok(peer.map(|peer| peer.get(ctx)).transpose()?.flatten())
    }
}

impl Emitter for JSSurface {
    fn get_event_emitter(&self) -> EventEmitter {
        self.event_emitter.clone()
    }
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    ctx.register_hidden_class::<JSSurface>()?;
    register_surface_api(ctx)?;
    init_workspace(ctx)?;
    Ok(())
}

rong::js_api! {
    fn register_surface_api(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        fn openExternal(ts_params = "url: string | URL", ts_return = "Promise<void>") = open_external;
    }
}

/// `lx.control.workspace`: the surfaces the product's shell shows, for the Control app.
fn init_workspace(ctx: &JSContext) -> JSResult<()> {
    let workspace = crate::namespace::workspace(ctx)?;
    workspace.set("open", JSFunc::new(ctx, workspace_open)?.name("open")?)?;
    workspace.set(
        "openDeclared",
        JSFunc::new(ctx, workspace_open_declared)?.name("openDeclared")?,
    )?;
    workspace.set("get", JSFunc::new(ctx, surface_get)?.name("get")?)?;
    workspace.set("list", JSFunc::new(ctx, workspace_list)?.name("list")?)?;
    workspace.set(
        "collapse",
        JSFunc::new(ctx, workspace_collapse)?.name("collapse")?,
    )?;
    workspace.set(
        "restore",
        JSFunc::new(ctx, workspace_restore)?.name("restore")?,
    )?;
    workspace.set("move", JSFunc::new(ctx, workspace_move)?.name("move")?)?;
    Ok(())
}

/// `lx.control.workspace.open(target, options)`: another lxapp into the main area or an
/// aside. The handle comes back at once; `opened` settles once the app shows.
fn workspace_open(
    ctx: JSContext,
    target: JSValue,
    options: Optional<JSValue>,
) -> JSResult<JSObject> {
    open_app(&ctx, target, options.0)
}

fn workspace_open_declared(
    ctx: JSContext,
    id: JSValue,
    options: Optional<JSValue>,
) -> JSResult<Promise> {
    let task_ctx = ctx.clone();
    Promise::from_future(&ctx, None, async move {
        // The bare form is gated too: a declaration may be the host terminal, which only
        // the Control app opens.
        authorization::require(&task_ctx, LogicRoute::SurfaceOpenDeclaredPlacement)?;
        open_declared(task_ctx, id, options).await
    })
}

/// `lx.control.terminal.open(options)`: the host's declared terminal. The handle comes back at
/// once; `opened` settles once the terminal shows.
pub(crate) fn open_terminal(ctx: JSContext, options: Optional<JSValue>) -> JSResult<JSObject> {
    let (invocation, options) =
        authorization::require_before_decode(&ctx, LogicRoute::TerminalOpen, || {
            options
                .0
                .filter(|value| !value.is_undefined() && !value.is_null())
                .map(|value| shell_object_argument(value, TERMINAL_API))
                .transpose()
        })?;
    let options = options.unwrap_or_else(|| JSObject::new(&ctx));
    reject_unknown_options(&options, &["key", "placement", "edge"], TERMINAL_API)?;
    let key = read_surface_key(&options)?;
    // Checked here so a bad argument throws; what the host decides rejects `opened`.
    read_optional_managed_role(&options)?;
    read_validated_edge(&options)?;
    let placement = read_optional_string(&options, "placement")?;
    let spec = JSObject::new(&ctx);
    spec.set("surface", TERMINAL)?;
    if let Some(key) = key.as_deref() {
        spec.set("key", key)?;
    }
    copy_options(&options, &spec, &["placement", "edge"])?;
    let task_ctx = ctx.clone();
    let task_key = key.clone();
    let opening = Promise::from_future(&ctx, None, async move {
        let (handle, kind) =
            open_declared_surface_spec(&task_ctx, &spec, Some(&invocation)).await?;
        finish_handle(&task_ctx, &handle, kind, None, task_key, None)
    })?;
    // The backing's placement wins once it binds.
    let mut handle = surface_handle::Spec::new(
        "declared",
        placement.as_deref().map_or("main", str::trim),
        TERMINAL_API,
    );
    handle.key = key.as_deref();
    handle.declared = Some(TERMINAL);
    surface_handle::opening(&ctx, handle, opening)
}

fn workspace_list(ctx: JSContext) -> JSResult<rong::JSArray> {
    let (invocation, ()) =
        authorization::require_before_decode(&ctx, LogicRoute::WorkspaceList, || Ok(()))?;
    let lxapp = invocation.lxapp();
    let arr = rong::JSArray::new(&ctx)?;
    let switcher = lxapp.surface_switcher_snapshot();
    for item in switcher.items {
        let entry = JSObject::new(&ctx);
        entry.set("id", item.surface_id.as_str())?;
        let kind = match &item.content {
            lingxia_surface::SwitcherContentKind::Lxapp { .. } => "app",
            lingxia_surface::SwitcherContentKind::Page { .. } => "page",
            lingxia_surface::SwitcherContentKind::Browser => "tab",
            lingxia_surface::SwitcherContentKind::Native { .. } => "declared",
        };
        entry.set("kind", kind)?;
        entry.set("placement", "main")?;
        entry.set("visible", item.active)?;
        arr.push(entry)?;
    }
    if let Some(plan) = lxapp.surface_derived_layout() {
        for slot in plan.aside_slots {
            for child_id in slot.children {
                let entry = JSObject::new(&ctx);
                entry.set("id", child_id.as_str())?;
                let kind = if lxapp.is_declared_shell_surface(&child_id) {
                    "declared"
                } else {
                    "app"
                };
                entry.set("kind", kind)?;
                entry.set("placement", "aside")?;
                entry.set(
                    "visible",
                    slot.visible && slot.active_child.as_deref() == Some(child_id.as_str()),
                )?;
                arr.push(entry)?;
            }
        }
    }
    Ok(arr)
}

fn workspace_collapse(ctx: JSContext, slot: Optional<String>) -> JSResult<Promise> {
    set_slot_collapsed(ctx, LogicRoute::WorkspaceCollapse, slot, true)
}

fn workspace_restore(ctx: JSContext, slot: Optional<String>) -> JSResult<Promise> {
    set_slot_collapsed(ctx, LogicRoute::WorkspaceRestore, slot, false)
}

/// `'panel'` is the side panel pages, apps and tabs share; `'native'` the slot of a host native
/// view (the terminal). Collapsing a slot that is not shown changes nothing.
fn set_slot_collapsed(
    ctx: JSContext,
    route: LogicRoute,
    slot: Optional<String>,
    collapsed: bool,
) -> JSResult<Promise> {
    let (invocation, kind) = authorization::require_before_decode(&ctx, route, || {
        match slot.0.as_deref().map(str::trim) {
            None | Some("panel") => Ok("panel"),
            Some("native") => Ok("native"),
            Some(other) => Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("slot must be 'panel' | 'native'; got {other}"),
            )),
        }
    })?;
    let lxapp = invocation.lxapp().clone();
    Promise::from_future(&ctx, None, async move {
        lxapp.set_shell_slot_collapsed(kind, collapsed);
        Ok(())
    })
}

fn workspace_move(ctx: JSContext, id: String, options: JSValue) -> JSResult<Promise> {
    let (invocation, (id, to)) =
        authorization::require_before_decode(&ctx, LogicRoute::WorkspaceMove, || {
            let id = id.trim().to_string();
            if id.is_empty() {
                return Err(surface_error(
                    SurfaceErrorCode::InvalidArg,
                    "lx.control.workspace.move requires a non-empty surface id",
                ));
            }
            let options = shell_object_argument(options, "lx.control.workspace.move options")?;
            reject_unknown_options(&options, &["to"], MOVE_API)?;
            let to = get_property(&options, "to")
                .and_then(|value| value.to_rust::<String>().ok())
                .map(|to| to.trim().to_string())
                .unwrap_or_default();
            if !matches!(to.as_str(), "main" | "aside") {
                return Err(surface_error(
                    SurfaceErrorCode::InvalidArg,
                    format!(
                        "lx.control.workspace.move options.to must be 'main' | 'aside'; got {to:?}"
                    ),
                ));
            }
            Ok((id, to))
        })?;
    let lxapp = invocation.lxapp().clone();
    Promise::from_future(&ctx, None, async move {
        let role = if to == "main" {
            lingxia_surface::Role::Main
        } else {
            lingxia_surface::Role::Aside
        };
        lxapp
            .set_shell_surface_visible(&id, true, Some(role), None)
            .await
            .map_err(|err| surface_lifecycle_error("move", err))?;
        Ok(())
    })
}

/// Event name on the per-app bus carrying `{ sizeClass, width, height, canDock }`.
const SURFACE_CONTEXT_EVENT: &str = "SurfaceContextChange";

/// Per lxapp, the `(sizeClass, canDock)` Logic last saw. Pixels stay with the
/// View, so a resize that keeps both does not wake Logic.
static SURFACE_CONTEXT_SEEN: OnceLock<Mutex<HashMap<String, (String, bool)>>> = OnceLock::new();

/// Record `context` as seen by Logic; true if it differs from the last one.
fn surface_context_flipped(appid: &str, context: &JSSurfaceContext) -> bool {
    let key = (context.size_class.clone(), context.can_dock);
    let Ok(mut seen) = SURFACE_CONTEXT_SEEN
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    else {
        return true;
    };
    seen.insert(appid.to_string(), key.clone()).as_ref() != Some(&key)
}

/// `page.env`: the lxapp's `{ sizeClass, canDock }`. Pixels stay in the View.
pub(crate) fn page_env(ctx: &JSContext) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let context = surface_context_for(&lxapp);
    surface_context_flipped(&lxapp.appid, &context);
    let env = JSObject::new(ctx);
    env.set("sizeClass", context.size_class)?;
    env.set("canDock", context.can_dock)?;
    Ok(env)
}

/// `page.env.watch(handler)`: called when `sizeClass` or `canDock` flips, not
/// on every resize. Returns an unsubscribe function.
pub(crate) fn page_env_watch(ctx: &JSContext, handler: JSFunc) -> JSResult<JSFunc> {
    let lxapp = LxApp::from_ctx(ctx)?;
    surface_context_flipped(&lxapp.appid, &surface_context_for(&lxapp));
    let token = register_app_handler(ctx, SURFACE_CONTEXT_EVENT, handler)?;
    let off = app_handler_unsub(ctx, SURFACE_CONTEXT_EVENT, token);
    let unsubscribed = Cell::new(false);
    JSFunc::new(ctx, move || {
        if unsubscribed.replace(true) {
            return;
        }
        off.unsubscribe();
    })
}

/// lxapp-side observer handler (registered at runtime init): a window's adaptive
/// context flipped, so push the new context to every active lxapp's
/// `onChange` subscribers via the per-app event bus (same dispatch as
/// onNetworkChange). The surface graph is window-global today, so all lxapps
/// share this window's derived context; each is recomputed from its own LxApp.
pub(crate) fn notify_surface_context_changed(appid: &str) {
    let Some(lxapp) = try_get(appid) else {
        return;
    };
    // The revision first, then the value it carries: see the revision's doc.
    let revision = ::lxapp::next_surface_context_revision();
    let context = surface_context_for(&lxapp);
    let flipped = surface_context_flipped(appid, &context);
    let context = context_value_json(&context);
    // Views read the very same JSON through `useEnv()`.
    lxapp.push_surface_context_to_views(&context, revision);
    if flipped {
        publish_app_event(appid, SURFACE_CONTEXT_EVENT, Some(context));
    }
}

/// This lxapp's adaptive context as the JSON both Logic and Views receive.
pub(crate) fn surface_context_json(appid: &str) -> Option<String> {
    try_get(appid).map(|lxapp| context_json(&lxapp))
}

fn context_json(lxapp: &LxApp) -> String {
    context_value_json(&surface_context_for(lxapp))
}

fn context_value_json(context: &JSSurfaceContext) -> String {
    serde_json::json!({
        "sizeClass": context.size_class,
        "width": context.width,
        "height": context.height,
        "canDock": context.can_dock,
    })
    .to_string()
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct PageSurfaceOptions {
    path: String,
    kind: String,
    position: String,
    role: String,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct WebSurfaceOptions {
    url: String,
    kind: String,
    position: String,
    role: String,
}

/// Open one of this lxapp's pages as a float or a window. A page is never an
/// aside: asides carry external content only.
/// How errors name each surface open entry point.
const PAGE_API: &str = "lx.nav.open({ page })";
const URL_API: &str = "lx.nav.open({ url })";
const APP_API: &str = "lx.control.workspace.open";
const DECLARED_API: &str = "lx.control.workspace.openDeclared";
const TERMINAL_API: &str = "lx.control.terminal.open";
/// The declaration id of the host terminal.
const TERMINAL: &str = "terminal";
const MOVE_API: &str = "lx.control.workspace.move";
const SHEET_API: &str = "lx.nav.open({ app })";
const LOOKUP_API: &str = "lx.control.workspace.get";
/// How a floated page reaches its own surface.
const PAGE_SIDE_API: &str = "page.surface";

/// `lx.control.workspace.get(query)`: a live surface by lxapp id or declaration.
fn surface_get(ctx: JSContext, query: JSValue) -> JSResult<JSValue> {
    let query = query
        .into_object()
        .filter(|object| !object.is_array())
        .ok_or_else(|| surface_error(SurfaceErrorCode::InvalidArg, "query must be an object"))?;
    let shapes = "query must be { app } or { declared, key? }; a page or URL opened with a key is lx.nav.surface(key)";
    let keys = query.keys_as::<String>()?;
    let has = |key: &str| keys.iter().any(|present| present == key);
    if keys
        .iter()
        .any(|key| !matches!(key.as_str(), "key" | "app" | "declared"))
    {
        return Err(surface_error(SurfaceErrorCode::InvalidArg, shapes));
    }
    match (has("app"), has("declared"), has("key")) {
        (true, false, false) => surface_app(
            ctx.clone(),
            get_property(&query, "app").unwrap_or_else(|| JSValue::undefined(&ctx)),
        ),
        (false, true, _) => surface_declared(
            ctx.clone(),
            get_property(&query, "declared").unwrap_or_else(|| JSValue::undefined(&ctx)),
            get_property(&query, "key"),
        ),
        _ => Err(surface_error(SurfaceErrorCode::InvalidArg, shapes)),
    }
}

pub(crate) fn open_page(
    ctx: JSContext,
    page: String,
    params: Option<JSValue>,
    options: Option<JSObject>,
) -> JSResult<JSObject> {
    let options = options.unwrap_or_else(|| JSObject::new(&ctx));
    reject_unknown_options(
        &options,
        &[
            "placement",
            "chrome",
            "position",
            "size",
            "interaction",
            "key",
        ],
        PAGE_API,
    )?;
    let windows = app_window_placement_available(&ctx)?;
    let realized = resolve_placement(&ctx, &options, &["float", "window"], "float", |placement| {
        placement != "window" || windows
    })?;

    let asked_one_placement = get_property(&options, "placement")
        .and_then(|value| value.into_object().filter(|obj| obj.is_array()))
        .is_none();
    let chrome = read_optional_string(&options, "chrome")?;
    if let Some(chrome) = chrome.as_deref() {
        if !matches!(chrome, "system" | "full") {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("chrome must be 'system' or 'full'; got {chrome}"),
            ));
        }
        // A single `placement` is a strict request, so a window-only option with a
        // float is a mistake worth reporting. An ordered preference is the
        // opposite: the caller asked the host to choose, so an option that
        // does not apply to the chosen placement is simply dropped — otherwise
        // "prefer a full-chrome window, else a float" could never be written.
        if realized != "window" && asked_one_placement {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                "chrome applies to placement: 'window' only",
            ));
        }
    }

    let spec = JSObject::new(&ctx);
    spec.set("page", page.as_str())?;
    spec.set("placement", realized.as_str())?;
    if let Some(params) = params.filter(|value| !value.is_undefined()) {
        spec.set("query", params)?;
    }
    let mut carried = vec!["size", "interaction"];
    // `position` anchors a float and is meaningless on a window; carry it only
    // where it applies, for the same reason `chrome` is dropped above.
    if realized == "float" {
        carried.push("position");
    } else if asked_one_placement && get_property(&options, "position").is_some() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "position applies to placement: 'float' only",
        ));
    }
    copy_options(&options, &spec, &carried)?;
    if realized == "window"
        && let Some(chrome) = chrome
    {
        spec.set("chrome", chrome)?;
    }

    let key = read_surface_key(&options)?;
    if let Some(live) = live_keyed(&ctx, key.as_deref(), "page")? {
        return Ok(live);
    }
    let host_options = page_surface_options(&ctx, &spec)?;
    let backing = prepared_page_handle(&ctx, host_options, &page, &realized, key.clone())?;
    let opened = backing.get::<_, JSObject>("opened")?;
    let mut handle = surface_handle::Spec::new("page", &realized, PAGE_API);
    handle.key = key.as_deref();
    surface_handle::wrap(&ctx, handle, &backing, Some(opened))
}

/// The live surface this lxapp opened with `key`, brought forward: a keyed open of a live
/// surface hands back its handle rather than opening another.
fn live_keyed(ctx: &JSContext, key: Option<&str>, kind: &str) -> JSResult<Option<JSObject>> {
    let Some(key) = key else {
        return Ok(None);
    };
    let Some(live) = surface_handle::keyed(ctx, key)? else {
        return Ok(None);
    };
    let live_kind = live.get::<_, String>("kind").unwrap_or_default();
    if live_kind != kind {
        return Err(surface_error(
            SurfaceErrorCode::Busy,
            format!("key '{key}' names a live {live_kind} surface; close it or use another key"),
        ));
    }
    surface_handle::reopen(ctx, &live).map(Some)
}

/// The handle `openPage` returns at once. `send` and the subscriptions work
/// immediately; `show`, `hide` and `close` wait for the open, and a `close()`
/// before the page is on screen stops it.
fn prepared_page_handle(
    ctx: &JSContext,
    host_options: JSValue,
    page: &str,
    realized: &str,
    key: Option<String>,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let (opener_port, page_port) = crate::message_port::pair(ctx, PAGE_API)?;
    let surface = Class::lookup::<JSSurface>(ctx)?.instance(JSSurface {
        id: RefCell::default(),
        message_port: Held::unowned(ctx, opener_port),
        event_emitter: EventEmitter::default(),
        peer: RefCell::new(None),
        visible: Cell::new(false),
        alive: Cell::new(true),
        api: Cell::new(PAGE_API),
    });
    surface.set("alive", true)?;
    surface.set("visible", false)?;
    attach_surface_listeners(ctx, &surface)?;
    let gate = Rc::new(OpenGate::new());
    attach_pending_controls(ctx, &surface, gate.clone())?;

    let (result_tx, result_rx) = oneshot::channel::<JSResult<JSObject>>();
    let open_ctx = ctx.clone();
    let open_surface_obj = surface.clone();
    let opened = Promise::from_future(ctx, None, async move {
        if gate.canceled() {
            let _ = result_tx.send(canceled_result(&open_ctx));
            gate.settle(false);
            return Err(canceled_open_error());
        }
        let prepared = PreparedPage {
            surface: open_surface_obj.clone(),
            page_port,
        };
        match open_surface(open_ctx.clone(), host_options, Some(prepared)).await {
            Ok(opened) => {
                let result = match opened.result {
                    Some(result) => Ok(result),
                    None => canceled_result(&open_ctx),
                };
                let _ = result_tx.send(result);
                if gate.canceled() {
                    // close() arrived while the surface was opening.
                    let id = open_surface_obj.borrow::<JSSurface>()?.id.borrow().clone();
                    let _ = lxapp.close_surface(&id, "programmatic");
                    gate.settle(false);
                    return Err(canceled_open_error());
                }
                gate.settle(true);
                Ok(())
            }
            Err(error) => {
                let _ = result_tx.send(Err(error.clone()));
                {
                    let inner = open_surface_obj.borrow::<JSSurface>()?;
                    inner.alive.set(false);
                }
                let _ = open_surface_obj.set("alive", false);
                gate.settle(false);
                Err(error)
            }
        }
    })?;
    let result = Promise::from_future(ctx, None, async move {
        match result_rx.await {
            Ok(result) => result,
            Err(_) => Err(rong::HostError::new(
                rong::error::E_INTERNAL,
                "the page was never opened",
            )
            .into()),
        }
    })?;
    surface.set("opened", opened)?;
    surface.set("result", result)?;
    let appid = LxApp::from_ctx(ctx)?.appid.clone();
    let name = page.to_string();
    crate::ui::router::report_failed_open(ctx, &surface, move |reason| {
        lxapp::debug!("lx.nav.open({{ page: '{name}' }}) did not open: {reason}")
            .with_appid(appid.clone());
    })?;
    finish_handle(ctx, &surface, "page", Some(realized), key, None)
}

/// `close`, `show` and `hide` for a handle whose open is pending. Once the page
/// opens, the real controls replace these; a call made before then is applied
/// after it, and a `close()` stops the open instead.
fn attach_pending_controls(
    ctx: &JSContext,
    surface: &JSObject,
    gate: Rc<OpenGate>,
) -> JSResult<()> {
    let close = {
        let held = Held::unowned(ctx, surface.clone());
        let (target, gate) = (held.clone(), gate.clone());
        let close = JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<Promise> {
            gate.cancel();
            let ended = gate.wait();
            let surface = target.get(&ctx)?;
            Promise::from_future(&ctx, None, async move {
                // The open won before close() ran: close the open surface.
                if let Some(surface) = surface
                    && ended.await.unwrap_or(false)
                {
                    call_control(&surface, "close").await?;
                }
                Ok(())
            })
        })?;
        held.adopt(&close)?;
        close
    };
    surface.set("close", close)?;
    for name in ["show", "hide"] {
        let held = Held::unowned(ctx, surface.clone());
        let (target, gate) = (held.clone(), gate.clone());
        let control = JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<Promise> {
            let ended = gate.wait();
            let surface = target.get(&ctx)?;
            Promise::from_future(&ctx, None, async move {
                let Some(surface) = surface else {
                    return Err(closed_surface_error());
                };
                if !ended.await.unwrap_or(false) {
                    return Err(closed_surface_error());
                }
                call_control(&surface, name).await
            })
        })?;
        held.adopt(&control)?;
        surface.set(name, control)?;
    }
    Ok(())
}

/// Calls the handle's own `close` / `show` / `hide`, as replaced once it opened.
async fn call_control(surface: &JSObject, name: &str) -> JSResult<()> {
    let control: JSFunc = surface.get(name)?;
    control
        .call_async::<_, JSValue>(Some(surface.clone()), ())
        .await?;
    Ok(())
}

/// `lx.nav.open({ url }, options)`: the in-app browser, as a main tab or docked as an aside.
/// The handle comes back at once; a refusal from the host rejects its `opened`.
///
/// @throws {E_INVALID_ARG} A URL the in-app browser does not take, an unknown option, or an `edge` without `placement: 'aside'`.
pub(crate) fn open_url(
    ctx: &JSContext,
    url: String,
    options: Option<JSObject>,
) -> JSResult<JSObject> {
    let options = options.unwrap_or_else(|| JSObject::new(ctx));
    reject_unknown_options(&options, &["placement", "edge", "size", "key"], URL_API)?;
    let lxapp = LxApp::from_ctx(ctx)?;
    // Every placement the browser offers is realizable: a compact layout has no
    // dock, but it still projects an aside through the in-app browser's own
    // chrome.
    let realized = resolve_placement(ctx, &options, &["main", "aside"], "main", |_| true)?;
    if realized != "aside" && get_property(&options, "edge").is_some() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "edge is only valid when the url opens as an aside",
        ));
    }
    let key = read_surface_key(&options)?;
    if let Some(live) = live_keyed(ctx, key.as_deref(), "tab")? {
        return Ok(live);
    }
    let url = url
        .trim_matches(|character: char| character.is_ascii_whitespace())
        .to_string();
    let aside = realized == "aside";
    let mut spec = surface_handle::Spec::new("tab", &realized, URL_API);
    spec.key = key.as_deref();
    if aside && !compact_aside_opens_browser(&lxapp) {
        // The host takes `start` and `end` to a side when it docks the aside.
        read_validated_edge(&options)?;
        let edge = read_optional_string(&options, "edge")?
            .map_or_else(|| "end".to_string(), |edge| edge.trim().to_string());
        let _ = parse_size(&options, SurfaceKind::Overlay)?;
        let host_options = JSValue::from_rust(
            ctx,
            WebSurfaceOptions {
                url: validate_url_target(&lxapp, &url)?,
                kind: "overlay".to_string(),
                position: edge,
                role: "aside".to_string(),
            },
        );
        attach_size(&host_options, get_property(&options, "size").as_ref())?;
        let task_ctx = ctx.clone();
        let tab_key = key.clone();
        let opening = Promise::from_future(ctx, None, async move {
            let opened = open_surface(task_ctx.clone(), host_options, None).await?;
            browser_tab_handle(&task_ctx, opened.surface.into_js_value(), "aside", tab_key)
        })?;
        spec.scope = Some("tab");
        return surface_handle::opening(ctx, spec, opening);
    }
    let url = lxapp_url(&lxapp, &url)?;
    let task_ctx = ctx.clone();
    let (placement, tab_key) = (realized.clone(), key.clone());
    let opening = Promise::from_future(ctx, None, async move {
        let opened = open_url_in_browser(&task_ctx, &lxapp, url, aside).await?;
        browser_tab_handle(&task_ctx, opened, &placement, tab_key)
    })?;
    spec.scope = Some("tab");
    surface_handle::opening(ctx, spec, opening)
}

/// `lx.nav.go({ url })`: a main tab in the in-app browser; settles once the browser took it.
pub(crate) fn go_url(ctx: &JSContext, url: String) -> JSResult<Promise> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let url = lxapp_url(
        &lxapp,
        url.trim_matches(|character: char| character.is_ascii_whitespace()),
    )?;
    let task_ctx = ctx.clone();
    Promise::from_future(ctx, None, async move {
        open_url_in_browser(&task_ctx, &lxapp, url, false)
            .await
            .map(|_| ())
    })
}

/// Open a surface `lingxia.yaml` declares. Without options it opens with the declaration's own
/// placement; `key`, `placement` and `edge` change shared shell composition and are
/// the Control app's.
pub(crate) async fn open_declared(
    ctx: JSContext,
    id: JSValue,
    options: Optional<JSValue>,
) -> JSResult<JSObject> {
    let options = options
        .0
        .filter(|value| !value.is_undefined() && !value.is_null());
    let has_options = match options.as_ref() {
        Some(value) => match value.clone().into_object() {
            Some(object) => !object.keys_as::<String>()?.is_empty(),
            None => true,
        },
        None => false,
    };
    if has_options {
        return open_declared_with_placement(ctx, id, options).await;
    }
    let id = shell_string_argument(id, "lx.control.workspace.openDeclared id")?;
    let spec = JSObject::new(&ctx);
    spec.set("surface", id.as_str())?;
    let (handle, kind) = open_declared_surface_spec(&ctx, &spec, None).await?;
    let handle = finish_handle(&ctx, &handle, kind, None, None, None)?;
    opened_declared_handle(&ctx, &handle, kind, id.trim(), None)
}

/// The handle an open of a declaration resolves to: an lxapp's own when it shows one.
fn opened_declared_handle(
    ctx: &JSContext,
    backing: &JSObject,
    kind: &str,
    declared: &str,
    key: Option<&str>,
) -> JSResult<JSObject> {
    let app_id = match kind {
        "app" => Some(backing.borrow::<JSSurface>()?.id.borrow().clone()),
        _ => None,
    };
    declared_handle(ctx, backing, kind, declared, app_id.as_deref(), key)
}

/// A declaration `lingxia.yaml` marks `guests: true`.
fn guests_may_open(id: &str) -> bool {
    lingxia_host_config::app_config()
        .is_some_and(|config| config.guest_surfaces.iter().any(|guest| guest == id))
}

/// `lx.nav.go({ declared })`: show a surface `lingxia.yaml` declares; settles once it shows.
/// No handle comes back: a guest does not close or hide what the shell shares.
pub(crate) fn go_declared(ctx: &JSContext, id: String) -> JSResult<Promise> {
    let id = id.trim().to_string();
    if id.is_empty() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "declared must be a non-empty surface id",
        ));
    }
    let task_ctx = ctx.clone();
    Promise::from_future(ctx, None, async move {
        let spec = JSObject::new(&task_ctx);
        spec.set("surface", id.as_str())?;
        open_declared_surface_spec(&task_ctx, &spec, None)
            .await
            .map(|_| ())
    })
}

/// This lxapp's live page or tab opened with `key`. Runtime ids are not keys.
pub(crate) fn get_surface(ctx: JSContext, key: String) -> JSResult<JSValue> {
    Ok(match surface_handle::keyed(&ctx, &key)? {
        Some(handle) => handle.into_js_value(),
        None => JSValue::undefined(&ctx),
    })
}

/// Show another lxapp in a shell slot. Arguments and the caller's role are checked at once;
/// what the host decides rejects `opened`.
///
/// @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app, or the app is taken down; `reason` is `'appUnderMaintenance'` or `'appSuspended'`.
/// @throws {E_INVALID_ARG} An empty app id, an unknown option, or an unknown `placement`.
/// @throws {E_NOT_FOUND} The app is not installed and nothing can install it (`reason` `'appNotInstalled'`), or the update provider has no package for it on this channel.
/// @throws {E_NOT_SUPPORTED} The app's package is built for an older runtime line, or has a manifest this runtime refuses, and must be republished; `reason` is `'appIncompatible'`.
/// @throws {E_INVALID_STATE} The app is the root main surface and cannot change role (`reason` `'rootSurfaceLocked'`), is already open in the other role (`'appOpenInOtherRole'`), or this app's pending open failed (`'appClosed'`).
fn open_app(ctx: &JSContext, target: JSValue, options: Option<JSValue>) -> JSResult<JSObject> {
    let (invocation, (target, app_id, options)) =
        authorization::require_before_decode(ctx, LogicRoute::SurfaceOpenApp, || {
            let target = target
                .into_object()
                .filter(|object| !object.is_array())
                .ok_or_else(|| {
                    surface_error(SurfaceErrorCode::InvalidArg, "target must be { app }")
                })?;
            let app_id = get_property(&target, "app").unwrap_or_else(|| JSValue::undefined(ctx));
            let app_id = shell_string_argument(app_id, "lx.control.workspace.open app")?;
            let options = options
                .map(|value| shell_object_argument(value, "lx.control.workspace.open options"))
                .transpose()?
                .unwrap_or_else(|| JSObject::new(ctx));
            Ok((target, app_id, options))
        })?;
    reject_unknown_options(&options, &["placement", "edge"], APP_API)?;
    // A target key it does not know would otherwise be dropped and the app opened anyway.
    reject_unknown_options(
        &target,
        &["app", "page", "params", "channel", "version"],
        APP_API,
    )?;
    let app_id = app_id.trim().to_string();
    if app_id.is_empty() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "appId must be non-empty",
        ));
    }
    let placement = match read_optional_string(&options, "placement")?
        .as_deref()
        .map(str::trim)
    {
        None => None,
        Some(placement @ ("main" | "aside")) => Some(placement.to_string()),
        Some(other) => {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("an app surface supports placement: 'main' | 'aside'; got {other}"),
            ));
        }
    };
    let spec = JSObject::new(ctx);
    spec.set("appId", app_id.as_str())?;
    copy_options(&options, &spec, &["placement", "edge"])?;
    copy_options(&target, &spec, &["page", "channel", "version"])?;
    if let Some(params) = get_property(&target, "params") {
        spec.set("query", params)?;
    }
    let task_ctx = ctx.clone();
    let opening = Promise::from_future(ctx, None, async move {
        let handle = open_app_spec(task_ctx.clone(), &spec, &invocation).await?;
        finish_handle(&task_ctx, &handle, "app", None, None, None)
    })?;
    let mut handle =
        surface_handle::Spec::new("app", placement.as_deref().unwrap_or("main"), APP_API);
    handle.app = Some(&app_id);
    surface_handle::opening(ctx, handle, opening)
}

/// `lx.nav.open({ app }, { placement: 'sheet' })`: another lxapp as a bottom sheet over this
/// one, or as usual where the host has none. The handle comes back at once.
pub(crate) fn open_app_sheet(
    ctx: &JSContext,
    options: crate::navigator::NavigateToAppOptions,
    sheet: SheetPresentation,
) -> JSResult<JSObject> {
    let placement = if crate::capability::exposes(ctx, "nav.appSheet") {
        "sheet"
    } else {
        "main"
    };
    let app_id = options.appid.clone();
    let task_ctx = ctx.clone();
    let opening = Promise::from_future(ctx, None, async move {
        crate::navigator::open_app_sheet(task_ctx, options, sheet).await
    })?;
    let mut spec = surface_handle::Spec::new("app", placement, SHEET_API);
    spec.app = Some(&app_id);
    surface_handle::opening(ctx, spec, opening)
}

/// The `AppSurface` of an lxapp the caller has just opened.
pub(crate) fn opened_app_handle(ctx: &JSContext, app_id: String) -> JSResult<JSObject> {
    let handle = lxapp_surface_handle(ctx, LxApp::from_ctx(ctx)?, app_id.clone(), app_id)?;
    finish_handle(ctx, &handle, "app", None, None, None)
}

/// The handle of an lxapp live as a surface of its own, declared or not;
/// `undefined` when it is not. A live lxapp has one handle: `open({ app })`,
/// `get({ app })` and `get({ declared })` of the declaration that shows it return the same one.
fn surface_app(ctx: JSContext, app_id: JSValue) -> JSResult<JSValue> {
    let (invocation, app_id) =
        authorization::require_before_decode(&ctx, LogicRoute::SurfaceApp, || {
            shell_string_argument(app_id, "lx.control.workspace.get app")
        })?;
    let app_id = app_id.trim().to_string();
    if app_id.is_empty() || !app_owns_surface(&app_id) {
        return Ok(JSValue::undefined(&ctx));
    }
    let handle = lxapp_surface_handle(&ctx, invocation.lxapp(), app_id.clone(), app_id.clone())?;
    let handle = finish_handle(&ctx, &handle, "app", None, None, None)?;
    Ok(app_handle(&ctx, &handle, &app_id)?.into_js_value())
}

/// The handle lxapp code holds for an lxapp's runtime handle.
fn app_handle(ctx: &JSContext, backing: &JSObject, app_id: &str) -> JSResult<JSObject> {
    let mut spec = surface_handle::Spec::new("app", "main", LOOKUP_API);
    spec.app = Some(app_id);
    surface_handle::wrap(ctx, spec, backing, None)
}

/// The handle lxapp code holds for a declared surface's runtime handle.
fn declared_handle(
    ctx: &JSContext,
    backing: &JSObject,
    kind: &str,
    declared: &str,
    app_id: Option<&str>,
    key: Option<&str>,
) -> JSResult<JSObject> {
    let mut spec = surface_handle::Spec::new(kind, "main", DECLARED_API);
    spec.app = app_id;
    spec.key = key;
    spec.declared = Some(declared);
    surface_handle::wrap(ctx, spec, backing, None)
}

/// The handle of a live declared surface, or of its keyed instance, the same
/// object on every call; `undefined` when it is not live. A declaration
/// that shows an lxapp answers with that app's `AppSurface`.
fn surface_declared(ctx: JSContext, id: JSValue, key: Option<JSValue>) -> JSResult<JSValue> {
    let (invocation, (id, key)) =
        authorization::require_before_decode(&ctx, LogicRoute::SurfaceDeclared, || {
            let id = shell_string_argument(id, "lx.control.workspace.get declared")?;
            let key = key
                .filter(|value| !value.is_undefined() && !value.is_null())
                .map(|value| shell_string_argument(value, "lx.control.workspace.get key"))
                .transpose()?
                .map(|key| key.trim().to_string());
            if key
                .as_ref()
                .is_some_and(|key| key.is_empty() || key.len() > 128)
            {
                return Err(surface_error(
                    SurfaceErrorCode::InvalidArg,
                    "key must be 1 to 128 UTF-8 bytes",
                ));
            }
            Ok((id.trim().to_string(), key))
        })?;
    let lxapp = invocation.lxapp();
    if !lxapp.is_declared_shell_surface(&id) {
        return Ok(JSValue::undefined(&ctx));
    }
    // A declared lxapp's surface is that app's: answer with its AppSurface.
    if let Some(app_id) = declared_lxapp(&id) {
        if key.is_some() || !app_owns_surface(&app_id) {
            return Ok(JSValue::undefined(&ctx));
        }
        let handle = lxapp_surface_handle(&ctx, lxapp, app_id.clone(), app_id.clone())?;
        let handle = finish_handle(&ctx, &handle, "app", None, None, None)?;
        return Ok(app_handle(&ctx, &handle, &app_id)?.into_js_value());
    }
    let surface_id = match key.as_deref() {
        Some(key) => lxapp.declared_instance_surface_id(&id, key),
        None => Some(id.clone()),
    };
    let Some((surface_id, role)) = surface_id.and_then(|surface_id| {
        lxapp
            .shell_surface_role(&surface_id)
            .map(|role| (surface_id, role))
    }) else {
        return Ok(JSValue::undefined(&ctx));
    };
    let handle = managed_surface_handle(&ctx, lxapp, surface_id, Some(role))?;
    let handle = finish_handle(&ctx, &handle, "declared", None, key.clone(), None)?;
    Ok(declared_handle(&ctx, &handle, "declared", &id, None, key.as_deref())?.into_js_value())
}

/// The lxapp a `lingxia.yaml` declaration shows.
fn declared_lxapp(id: &str) -> Option<String> {
    lingxia_host_config::app_config()?
        .panels
        .as_ref()?
        .items
        .iter()
        .find(|item| item.id == id && item.content.kind.is_lxapp())
        .map(|item| item.content.app_id.clone())
}

/// Open a declared surface as a keyed instance or at another placement.
async fn open_declared_with_placement(
    ctx: JSContext,
    id: JSValue,
    options: Option<JSValue>,
) -> JSResult<JSObject> {
    let (invocation, (id, options)) = authorization::require_before_decode(
        &ctx,
        LogicRoute::SurfaceOpenDeclaredPlacement,
        || {
            let id = shell_string_argument(id, "lx.control.workspace.openDeclared id")?;
            let options = options
                .map(|value| {
                    shell_object_argument(value, "lx.control.workspace.openDeclared options")
                })
                .transpose()?
                .unwrap_or_else(|| JSObject::new(&ctx));
            Ok((id, options))
        },
    )?;
    reject_unknown_options(&options, &["key", "placement", "edge"], DECLARED_API)?;
    let key = read_surface_key(&options)?;
    let spec = JSObject::new(&ctx);
    spec.set("surface", id.as_str())?;
    if let Some(key) = key.as_deref() {
        spec.set("key", key)?;
    }
    // Overriding the declared placement is the privilege; opening first and
    // reconfiguring after would present the wrong role for a frame.
    copy_options(&options, &spec, &["placement", "edge"])?;
    let (handle, kind) = open_declared_surface_spec(&ctx, &spec, Some(&invocation)).await?;
    let handle = finish_handle(&ctx, &handle, kind, None, key.clone(), None)?;
    opened_declared_handle(&ctx, &handle, kind, id.trim(), key.as_deref())
}

/// Resolves a `placement` option against what the host can realize. A single
/// value is a requirement; an ordered array is a preference list, so a fallback
/// is always the caller's, never a silent one.
pub(crate) fn resolve_placement(
    ctx: &JSContext,
    options: &JSObject,
    allowed: &[&str],
    default: &str,
    available: impl Fn(&str) -> bool,
) -> JSResult<String> {
    let requested: Vec<String> = match get_property(options, "placement") {
        None => vec![default.to_string()],
        Some(value) => {
            if let Some(list) = value.clone().into_object().filter(|obj| obj.is_array()) {
                let length = list.get::<_, u32>("length").unwrap_or(0);
                (0..length)
                    .map(|index| {
                        list.get::<_, String>(index.to_string().as_str())
                            .map_err(|_| {
                                surface_error(
                                    SurfaceErrorCode::InvalidArg,
                                    "every entry of placement must be a placement name",
                                )
                            })
                    })
                    .collect::<JSResult<Vec<_>>>()?
            } else {
                vec![value.to_rust::<String>().map_err(|_| {
                    surface_error(
                        SurfaceErrorCode::InvalidArg,
                        "placement must be a placement or an ordered array of placements",
                    )
                })?]
            }
        }
    };
    let _ = ctx;
    if requested.is_empty() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "placement must name at least one placement",
        ));
    }
    for placement in &requested {
        let placement = placement.trim();
        if !allowed.contains(&placement) {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!(
                    "placement must be one of {}; got {placement}",
                    allowed
                        .iter()
                        .map(|value| format!("'{value}'"))
                        .collect::<Vec<_>>()
                        .join(" | ")
                ),
            ));
        }
        if available(placement) {
            return Ok(placement.to_string());
        }
    }
    Err(surface_error(
        SurfaceErrorCode::UnsupportedPlacement,
        format!(
            "this host build cannot realize {}; check lx.supports('nav.window') first",
            requested.join(" or ")
        ),
    ))
}

fn copy_options(from: &JSObject, to: &JSObject, fields: &[&str]) -> JSResult<()> {
    for field in fields {
        if let Some(value) = get_property(from, field) {
            to.set(*field, value)?;
        }
    }
    Ok(())
}

/// Rejects an option this signature does not accept, naming it. Silently
/// ignoring a key is how a misspelling — or an option that belongs to a
/// different content source — turns into a surface nobody asked for.
fn reject_unknown_options(options: &JSObject, allowed: &[&str], api: &str) -> JSResult<()> {
    for key in options.keys_as::<String>()? {
        if allowed.contains(&key.as_str()) {
            continue;
        }
        // A key that belongs to a different content source gets the same
        // guidance it would have got there, rather than a bare "unknown".
        let detail = match (api, key.as_str()) {
            (PAGE_API, "edge") => {
                "edge is not supported for page surfaces; use position with placement: 'float'"
                    .to_string()
            }
            (PAGE_API | URL_API, "appId") => {
                "another lxapp opens with lx.control.workspace.open({ app }, { placement })"
                    .to_string()
            }
            (PAGE_API | APP_API, "params" | "page" | "channel" | "version") => {
                format!("{key} belongs in the target, beside what it opens")
            }
            _ => format!(
                "{api} has no option '{key}'; it accepts {}",
                allowed
                    .iter()
                    .map(|value| format!("'{value}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        return Err(surface_error(SurfaceErrorCode::InvalidArg, detail));
    }
    Ok(())
}

fn read_surface_key(options: &JSObject) -> JSResult<Option<String>> {
    let Some(key) = read_optional_string(options, "key")? else {
        return Ok(None);
    };
    let key = key.trim().to_string();
    if key.is_empty() || key.len() > 128 {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "key must be 1 to 128 UTF-8 bytes",
        ));
    }
    Ok(Some(key))
}

/// Stamps the content-keyed fields onto a runtime handle and its page-side twin.
fn finish_handle(
    ctx: &JSContext,
    handle: &JSObject,
    kind: &str,
    placement: Option<&str>,
    key: Option<String>,
    scope: Option<&str>,
) -> JSResult<JSObject> {
    handle.set("kind", kind)?;
    if let Some(placement) = placement {
        handle.set("placement", placement)?;
    }
    if let Some(scope) = scope {
        handle.set("scope", scope)?;
    }
    if get_property(handle, "focus").is_none()
        && let Some(show_fn) = get_property(handle, "show")
    {
        handle.set("focus", show_fn)?;
    }
    // The page-side twin is the same surface seen from inside, and page code
    // narrows it on `kind`. Stamp it here or `this.surface.kind` reads
    // undefined for the one caller that cannot reach the opener's handle.
    // Clone the peer out first — never hold the class borrow across a set().
    let peer = match handle.borrow::<JSSurface>() {
        Ok(inner) => inner.peer(ctx)?,
        Err(_) => None,
    };
    if let Some(peer) = peer {
        peer.set("kind", kind)?;
        if let Some(placement) = placement {
            peer.set("placement", placement)?;
        }
        if let Some(key) = key.as_deref() {
            peer.set("key", key)?;
        }
    }
    if let Some(key) = key {
        handle.set("key", key.as_str())?;
    }
    Ok(handle.clone())
}

/// A `TabSurface` for content the in-app browser owns. Where the host hands
/// back a tab identity the handle owns exactly that tab; where compact browser
/// chrome owns the strip it reports `scope: 'group'` — a readable field rather
/// than the `null` the old shape returned on one platform and not another.
fn browser_tab_handle(
    ctx: &JSContext,
    opened: JSValue,
    realized: &str,
    key: Option<String>,
) -> JSResult<JSObject> {
    if let Some(handle) = opened.clone().into_object() {
        if let Ok(tab_id) = handle.get::<_, String>("tabId")
            && !tab_id.is_empty()
        {
            return owned_browser_tab_handle(ctx, tab_id, realized, key);
        }
        if let Ok(inner) = handle.borrow::<JSSurface>() {
            inner.api.set(URL_API);
        }
        // A docked aside owns its surface, so `activate` is "bring it
        // forward" — the owned `scope: 'tab'` branch promises the method.
        handle.set(
            "activate",
            JSFunc::new(ctx, move |ctx: JSContext, this: This<JSObject>| {
                let show: JSResult<JSFunc> = this.get("show");
                let target = (*this).clone();
                Promise::from_future(&ctx, None, async move {
                    // `show` is itself async: awaiting its promise is what
                    // makes `await activate()` mean "it is forward now", and
                    // what turns a failed show into this call's rejection
                    // instead of an unhandled one.
                    let pending: Promise = show?.call(Some(target), ())?;
                    let _: JSValue = pending.into_future().await?;
                    Ok(())
                })
            })?,
        )?;
        return finish_handle(ctx, &handle, "tab", Some(realized), key, Some("tab"));
    }

    // The browser owns the tab strip here, so the handle addresses the group.
    let handle = JSObject::new(ctx);
    handle.set("alive", true)?;
    handle.set("visible", true)?;
    finish_handle(ctx, &handle, "tab", Some(realized), key, Some("group"))
}

/// Marks an owned tab's handle closed and tells its close handlers once.
fn finish_owned_browser_tab_close(
    target: &JSObject,
    handlers: &Rc<RefCell<Vec<JSFunc>>>,
    reason: &str,
) -> JSResult<()> {
    if !target.get::<_, bool>("alive").unwrap_or(false) {
        return Ok(());
    }
    target.set("alive", false)?;
    target.set("visible", false)?;
    let event = JSObject::new(&target.context());
    event.set("reason", reason)?;
    for handler in handlers.borrow().clone() {
        let _ = handler.call::<_, ()>(None, (event.clone(),));
    }
    Ok(())
}

fn owned_browser_tab_handle(
    ctx: &JSContext,
    tab_id: String,
    realized: &str,
    key: Option<String>,
) -> JSResult<JSObject> {
    let handle = JSObject::new(ctx);
    handle.set("alive", true)?;
    handle.set("visible", true)?;
    let close_handlers = Rc::new(RefCell::new(Vec::<JSFunc>::new()));
    let native_unsub = Rc::new(RefCell::new(None::<AppHandlerUnsub>));
    let close_id = tab_id.clone();
    let close_handlers_for_close = close_handlers.clone();
    let native_unsub_for_close = native_unsub.clone();
    handle.set(
        "close",
        JSFunc::new(ctx, move |this: This<JSObject>| {
            let target = (*this).clone();
            let ctx = target.context();
            let lxapp = LxApp::from_ctx(&ctx)?;
            let tab_id = close_id.clone();
            let already_closed = !target.get::<_, bool>("alive").unwrap_or(false);
            let handlers = close_handlers_for_close.clone();
            let native_unsub = native_unsub_for_close.clone();
            Promise::from_future(&ctx, None, async move {
                if already_closed {
                    return Ok(());
                }
                lxapp
                    .platform
                    .close_tab(&tab_id)
                    .await
                    .map_err(|err| surface_error(SurfaceErrorCode::Failed, err))?;
                finish_owned_browser_tab_close(&target, &handlers, "api")?;
                if let Some(off) = native_unsub.borrow_mut().take() {
                    off.unsubscribe();
                }
                Ok(())
            })
        })?,
    )?;
    let activate_id = tab_id.clone();
    handle.set(
        "activate",
        JSFunc::new(ctx, move |ctx: JSContext, this: This<JSObject>| {
            let lxapp = LxApp::from_ctx(&ctx)?;
            let tab_id = activate_id.clone();
            // `close` is documented idempotent, but bringing a tab forward
            // after it is gone is a different answer: say `closed` rather than
            // letting the platform report a generic failure for a dead id.
            let alive = this.get::<_, bool>("alive").unwrap_or(false);
            Promise::from_future(&ctx, None, async move {
                if !alive {
                    return Err(surface_error(
                        SurfaceErrorCode::Closed,
                        "this tab is closed",
                    ));
                }
                lxapp
                    .platform
                    .activate_tab(&tab_id)
                    .await
                    .map_err(|err| surface_error(SurfaceErrorCode::Failed, err))?;
                Ok(())
            })
        })?,
    )?;
    let close_handlers_for_on_close = close_handlers.clone();
    handle.set(
        "onClose",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, handler: JSFunc, options: Optional<JSValue>| {
                lxapp::lx::subscribe(&ctx, options.0, || {
                    let api = format!("{URL_API}.onClose");
                    let handler = crate::callback::reported(&ctx, &api, handler)?;
                    close_handlers_for_on_close
                        .borrow_mut()
                        .push(handler.clone());
                    let handlers = close_handlers_for_on_close.clone();
                    let unsubscribed = Cell::new(false);
                    JSFunc::new(&ctx, move || {
                        if unsubscribed.replace(true) {
                            return;
                        }
                        handlers.borrow_mut().retain(|entry| *entry != handler);
                    })
                })
            },
        )?,
    )?;
    let watched_id = tab_id;
    let watched_handle = handle.clone();
    let watched_handlers = close_handlers;
    let watched_unsub = native_unsub.clone();
    let native_handler = JSFunc::new(ctx, move |payload: JSObject| {
        if payload.get::<_, String>("id").unwrap_or_default() != watched_id {
            return Ok(());
        }
        finish_owned_browser_tab_close(
            &watched_handle,
            &watched_handlers,
            &normalize_close_reason(
                &watched_id,
                Some(
                    payload
                        .get::<_, String>("reason")
                        .as_deref()
                        .unwrap_or("user"),
                ),
            ),
        )?;
        if let Some(off) = watched_unsub.borrow_mut().take() {
            off.unsubscribe();
        }
        Ok(())
    })?;
    let token = register_app_handler(ctx, BROWSER_TAB_CLOSED_EVENT, native_handler)?;
    *native_unsub.borrow_mut() = Some(app_handler_unsub(ctx, BROWSER_TAB_CLOSED_EVENT, token));
    finish_handle(ctx, &handle, "tab", Some(realized), key, Some("tab"))
}

fn shell_string_argument(value: JSValue, label: &str) -> JSResult<String> {
    value.to_rust::<String>().map_err(|_| {
        surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("{label} must be a string"),
        )
    })
}

fn shell_object_argument(value: JSValue, label: &str) -> JSResult<JSObject> {
    value.into_object().ok_or_else(|| {
        surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("{label} must be an object"),
        )
    })
}

/// Backs `lx.control.workspace.open`. Opens another lxapp
/// by appId and optional configured page name. The target version is prepared
/// through the same update path as app navigation, then composed independently
/// from any YAML declaration. Dynamic composition supports main/aside only;
/// floats need a declaration-owned presentation contract.
async fn open_app_spec(
    ctx: JSContext,
    spec: &JSObject,
    invocation: &lxapp::host::HostInvocationContext,
) -> JSResult<JSObject> {
    let lxapp = invocation.lxapp();
    let app_id = read_required_string(spec, "appId")?;
    let app_id = app_id.trim().to_string();
    if app_id.is_empty() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "appId must be non-empty",
        ));
    }
    let edge = read_validated_edge(spec)?;
    crate::ui::wait_for_open(&lxapp, "app").await?;
    let live_region = lxapp::open_region(&app_id);
    let requested_role = match read_optional_string(spec, "placement")?
        .as_deref()
        .map(str::trim)
    {
        None => None,
        Some("main") => Some(lxapp::LxAppOpenRegion::Main),
        Some("aside") => Some(lxapp::LxAppOpenRegion::Aside),
        Some(other) => {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("an app surface supports placement: 'main' | 'aside'; got {other}"),
            ));
        }
    };
    let plan = AppOpenPlan::new(live_region, requested_role);
    let requested_region = plan.region;
    // The home app records no open region on hosts without a surface graph.
    if requested_region == lxapp::LxAppOpenRegion::Aside
        && lxapp::try_get(&app_id).is_some_and(|app| app.is_home_lxapp)
    {
        return Err(surface_error(
            SurfaceErrorCode::RoleLocked,
            "the stable root main surface cannot change role",
        ));
    }
    if edge.is_some() && requested_region != lxapp::LxAppOpenRegion::Aside {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "edge is only valid when the app opens as an aside",
        ));
    }

    let query = match get_property(spec, "query") {
        Some(value) => Some(value.into_object().ok_or_else(|| {
            surface_error(SurfaceErrorCode::InvalidArg, "query must be an object")
        })?),
        None => None,
    };
    let target = crate::navigator::NavigateToAppOptions {
        appid: app_id.clone(),
        page: read_optional_string(spec, "page")?,
        query,
        channel: read_optional_string(spec, "channel")?,
        target_version: read_optional_string(spec, "version")?,
        sheet: None,
    };
    let requested_channel = lxapp::resolve_open_channel(
        &app_id,
        lxapp::parse_requested_channel(target.channel.as_deref())
            .map_err(|error| surface_error(SurfaceErrorCode::InvalidArg, error))?,
    );
    if plan.reuses_live_app
        && let Some(app) = lxapp::try_get(&app_id)
    {
        let same_channel = app.release_type() == requested_channel;
        if plan.migrates && !same_channel {
            return Err(surface_error(
                SurfaceErrorCode::AlreadyOpenOtherRole,
                format!(
                    "lxapp '{app_id}' is live on another channel; close it before opening it as {}",
                    requested_region.as_str()
                ),
            ));
        }
        if same_channel {
            if let Some(version) = target.target_version.as_deref() {
                app.require_version(requested_channel, version)
                    .map_err(lxapp_open_error)?;
            }
            // Resolved before the move, so a bad page leaves the app where it was.
            let reopen = reused_app_reopen(&app, &target)?;
            if plan.migrates {
                app.move_to_region(requested_region, edge.as_deref())
                    .map_err(lxapp_open_error)?;
            }
            lxapp::show_lxapp_in_region(Some(&lxapp), &app_id, requested_region, edge.as_deref())
                .await
                .map_err(lxapp_open_error)?;
            if let Some(options) = reopen {
                app.deliver_reopen(options).map_err(lxapp_open_error)?;
            }
            return lxapp_surface_handle(&ctx, lxapp, app_id.clone(), app_id);
        }
    }
    let (startup_options, release_type) =
        crate::navigator::prepare_app_open(&lxapp, &target, Some(invocation)).await?;

    lxapp::open_lxapp_in_region(
        Some(&lxapp),
        &app_id,
        requested_region,
        edge.as_deref(),
        startup_options,
    )
    .map_err(lxapp_open_error)?;
    lxapp::schedule_lxapp_update_check(&app_id, release_type);
    lxapp_surface_handle(&ctx, lxapp, app_id.clone(), app_id)
}

/// How `lx.control.workspace.open` treats the app's live role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AppOpenPlan {
    region: lxapp::LxAppOpenRegion,
    /// The running app is focused rather than started, and asked for `page` / `query`.
    reuses_live_app: bool,
    /// The live app changes role in place: Logic, page stack and WebViews stay.
    migrates: bool,
}

impl AppOpenPlan {
    fn new(
        live: Option<lxapp::LxAppOpenRegion>,
        requested: Option<lxapp::LxAppOpenRegion>,
    ) -> Self {
        // Omitted, a live app keeps its role; a new one opens in main.
        let region = requested.or(live).unwrap_or(lxapp::LxAppOpenRegion::Main);
        Self {
            region,
            reuses_live_app: live.is_some(),
            migrates: live.is_some_and(|live| live != region),
        }
    }
}

/// A reused surface is still asked for what this open names. An open that names neither page
/// nor query is a plain reveal and says nothing.
fn reused_app_reopen(
    app: &LxApp,
    target: &crate::navigator::NavigateToAppOptions,
) -> JSResult<Option<lxapp::LxAppStartupOptions>> {
    if target.page.is_none() && target.query.is_none() {
        return Ok(None);
    }
    let (options, _) =
        crate::navigator::build_startup_options(app, target).map_err(lxapp_open_error)?;
    Ok(Some(options))
}

fn lxapp_open_error(err: impl Into<lingxia_error::Error>) -> rong::RongJSError {
    let err = err.into();
    // An operator takedown keeps its business error, whose `reason` says
    // `appUnderMaintenance` or `appSuspended`.
    if lxapp::registry_unavailable_status(&err).is_some() {
        return js_error(err);
    }
    surface_lifecycle_error("open", err)
}

/// Declaration-id form. Provider kinds stay behind the declaration boundary.
/// Returns the handle and its `kind`: a declared lxapp is its `AppSurface`.
async fn open_declared_surface_spec(
    ctx: &JSContext,
    spec: &JSObject,
    privileged_invocation: Option<&lxapp::host::HostInvocationContext>,
) -> JSResult<(JSObject, &'static str)> {
    let id = read_required_string(spec, "surface")?;
    let key = read_optional_string(spec, "key")?.map(|key| key.trim().to_string());
    if key.as_deref().is_some_and(str::is_empty) || key.as_ref().is_some_and(|key| key.len() > 128)
    {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "key must contain 1 to 128 UTF-8 bytes",
        ));
    }
    let edge = read_validated_edge(spec)?;
    let requested_role = read_optional_managed_role(spec)?;
    let lxapp = LxApp::from_ctx(ctx)?;
    crate::ui::wait_for_open(&lxapp, "declared surface").await?;
    let id = id.trim();
    if id.is_empty() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "surface must be non-empty",
        ));
    }
    // Before any provider runs, so an undeclared id answers the same on every host.
    if !lxapp.is_declared_shell_surface(id)
        && lxapp.shell_surface_role(id).is_none()
        && declared_lxapp_app_id(&lxapp, id).is_none()
    {
        return Err(surface_error(
            SurfaceErrorCode::NotDeclared,
            format!("lingxia.yaml declares no surface {id}"),
        ));
    }
    // The Control app opens any declaration; another lxapp only one marked `guests: true`.
    if privileged_invocation.is_none()
        && !guests_may_open(id)
        && authorization::require(ctx, LogicRoute::SurfaceOpenDeclaredPlacement).is_err()
    {
        return Err(crate::i18n::host_error_from_business_code_with_detail(
            3000,
            format!(
                "only the Control app opens surface '{id}'; lingxia.yaml marks a surface guests: true to let any lxapp go to it"
            ),
        )
        .with_reason("notControlApp")
        .into());
    }
    let has_orchestration_override = has_declared_surface_orchestration_override(
        key.as_deref(),
        requested_role,
        edge.as_deref(),
    );
    if has_orchestration_override && privileged_invocation.is_none() {
        return Err(surface_error(
            SurfaceErrorCode::Denied,
            "declared-surface key, as and edge are reserved for the Control app",
        ));
    }
    if key.is_none()
        && requested_role.is_some_and(|role| role != lingxia_surface::Role::Main)
        && lxapp.surface_switcher_snapshot().root_surface_id.as_deref() == Some(id)
    {
        return Err(surface_error(
            SurfaceErrorCode::RoleLocked,
            "the stable root main surface cannot change role",
        ));
    }
    let role = requested_role.or_else(|| lxapp.shell_surface_role(id));
    if role.is_some_and(|role| role != lingxia_surface::Role::Aside) && edge.is_some() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "edge is only valid for an aside surface",
        ));
    }
    let declared_app_id = declared_lxapp_app_id(&lxapp, id);
    // Every lxapp may consume a declaration exactly as the host authored it.
    // Instance creation and placement overrides mutate shared shell
    // composition, so they stay under the Control app's single-writer role.
    if key.is_some() && declared_app_id.is_some() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "key is supported only for declared native surfaces",
        ));
    }
    if let Some(app_id) = declared_app_id.as_deref() {
        lxapp::prepare_lxapp_open(app_id, lxapp::resolve_open_channel(app_id, None))
            .await
            .map_err(|err| {
                if lxapp::registry_unavailable_status(&err).is_some() {
                    js_error(err)
                } else {
                    surface_error(SurfaceErrorCode::NotDeclared, err.message())
                }
            })?;
    }
    if key.is_some() {
        let resolved = lxapp
            .open_shell_native_surface(id, key.as_deref(), requested_role, edge.as_deref())
            .await
            .map_err(|err| surface_lifecycle_error("open", err))?;
        let handle = managed_surface_handle(ctx, lxapp, resolved.surface_id, Some(resolved.role))?;
        return Ok((handle, "declared"));
    }
    lxapp
        .set_shell_surface_visible(id, true, role, edge.as_deref())
        .await
        .map_err(|err| surface_lifecycle_error("open", err))?;
    if let Some(app_id) = declared_app_id
        && wait_for_app_surface(&app_id).await
    {
        let visible = lxapp.shell_surface_visible(id).unwrap_or(true);
        let handle = lxapp_surface_handle(ctx, lxapp, app_id.clone(), app_id)?;
        // The app can still be presenting; the surface it opens in is shown.
        mark_visible(&handle, visible, "opener")?;
        return Ok((handle, "app"));
    }
    Ok((
        managed_surface_handle(ctx, lxapp, id.to_string(), role)?,
        "declared",
    ))
}

/// Whether `app_id` is live as a shell surface of its own.
fn app_owns_surface(app_id: &str) -> bool {
    lxapp::try_get(app_id).is_some_and(|app| app.owns_shell_surface())
}

/// A declared lxapp can start a few frames after its provider accepted the
/// open; wait so the open hands back the handle later lookups return.
async fn wait_for_app_surface(app_id: &str) -> bool {
    const STEP: std::time::Duration = std::time::Duration::from_millis(20);
    for _ in 0..250 {
        if app_owns_surface(app_id) {
            return true;
        }
        // Open, but inside another surface's app navigation: it will not move.
        if lxapp::open_region(app_id).is_some() {
            return false;
        }
        tokio::time::sleep(STEP).await;
    }
    app_owns_surface(app_id)
}

fn has_declared_surface_orchestration_override(
    key: Option<&str>,
    role: Option<lingxia_surface::Role>,
    edge: Option<&str>,
) -> bool {
    key.is_some() || role.is_some() || edge.is_some()
}

fn declared_lxapp_app_id(lxapp: &LxApp, surface_id: &str) -> Option<String> {
    if let Some(lingxia_surface::SurfaceContent::Lxapp { app_id, .. }) =
        lxapp.main_surface_content(surface_id)
    {
        return Some(app_id);
    }
    declared_lxapp(surface_id)
}

fn read_optional_managed_role(spec: &JSObject) -> JSResult<Option<lingxia_surface::Role>> {
    match read_optional_string(spec, "placement")?
        .as_deref()
        .map(str::trim)
    {
        None => Ok(None),
        Some("main") => Ok(Some(lingxia_surface::Role::Main)),
        Some("aside") => Ok(Some(lingxia_surface::Role::Aside)),
        Some("float") => Ok(Some(lingxia_surface::Role::Float)),
        Some(other) => Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("placement must be main, aside, or float; got {other}"),
        )),
    }
}

/// `edge` as the shell docks it: `start` and `end` take a side by the display language's
/// direction, so an aside mirrors under a right-to-left language.
fn read_validated_edge(spec: &JSObject) -> JSResult<Option<String>> {
    let Some(edge) = read_optional_string(spec, "edge")? else {
        return Ok(None);
    };
    let side = match edge.trim() {
        "start" => inline_side(false),
        "end" => inline_side(true),
        "top" => "top",
        "bottom" => "bottom",
        other => {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("edge must be start, end, top, or bottom; got {other}"),
            ));
        }
    };
    Ok(Some(side.to_string()))
}

/// The physical side of the inline start, or of the end, in the display language's direction.
fn inline_side(end: bool) -> &'static str {
    if end != lxapp::display_right_to_left() {
        "right"
    } else {
        "left"
    }
}

/// Backs `lx.nav.open({ page }, { placement })`: resolves the page name to a path and maps `placement`
/// to the host's open options (an overlay float, or a desktop window).
fn page_surface_options(ctx: &JSContext, spec: &JSObject) -> JSResult<JSValue> {
    let ctx = ctx.clone();
    let page = read_required_string(spec, "page")?;
    let lxapp = LxApp::from_ctx(&ctx)?;
    let path = lxapp.find_page_path_by_name(page.trim()).ok_or_else(|| {
        surface_error(
            SurfaceErrorCode::NotDeclared,
            format!("unknown page: {page}"),
        )
    })?;
    let path_value = JSValue::from_rust(&ctx, path);

    let as_role = read_required_string(spec, "placement")?;
    let size = get_property(spec, "size");
    let query = get_property(spec, "query");
    let interaction = get_property(spec, "interaction");
    let edge = read_optional_string(spec, "edge")?;
    let position = read_optional_string(spec, "position")?;
    if edge.is_some() {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "edge is not supported for page surfaces; use position with placement: 'float'",
        ));
    }

    let options = match as_role.trim() {
        "float" => {
            let position = position.unwrap_or_else(|| "center".to_string());
            build_open_options(
                &ctx,
                &path_value,
                "overlay",
                &position,
                "float",
                size.as_ref(),
            )?
        }
        "window" => {
            #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
            {
                return Err(surface_error(
                    SurfaceErrorCode::UnsupportedPlacement,
                    "placement: 'window' opens a separate desktop window, which this host build cannot do; check lx.supports('nav.window') first",
                ));
            }
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            {
                if !app_window_placement_available(&ctx)? {
                    return Err(surface_error(
                        SurfaceErrorCode::UnsupportedPlacement,
                        "placement: 'window' opens a separate desktop window, which this host build cannot do; check lx.supports('nav.window') first",
                    ));
                }
                build_window_options(&ctx, &path_value, size.as_ref())?
            }
        }
        other => {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!(
                    "as must be 'float' or 'window' (a page cannot be an aside — asides are external content only); got {other}"
                ),
            ));
        }
    };
    if let Some(chrome) = read_optional_string(spec, "chrome")?
        && let Some(opts) = options.clone().into_object()
    {
        opts.set("chrome", chrome)?;
    }
    if let Some(query) = query
        && let Some(opts) = options.clone().into_object()
    {
        opts.set("query", query)?;
    }
    if let Some(interaction) = interaction
        && let Some(opts) = options.clone().into_object()
    {
        opts.set("interaction", interaction)?;
    }
    Ok(options)
}

/// Hand a URL to the OS: `https` opens the system browser, `tel:` and
/// `mailto:` their apps. Settles once the system has taken it.
///
/// @example
/// ```ts
/// await lx.openExternal('mailto:help@example.com');
/// ```
///
/// @throws {E_INVALID_ARG} Not an absolute URL.
/// @throws {E_PERMISSION_DENIED} Any other scheme.
/// @throws {E_NOT_FOUND} No app on this device opens it, such as `tel:` on a tablet; `reason` is `'noAppForUrl'`.
async fn open_external(ctx: JSContext, url: JSValue) -> JSResult<()> {
    let url = crate::url::text_of(&url).ok_or_else(|| {
        crate::i18n::js_invalid_parameter_error("lx.openExternal url must be a string or a URL")
    })?;
    let lxapp = LxApp::from_ctx(&ctx)?;
    let url = validate_external_url(&lxapp, &url)?;
    lingxia_platform::dialog_scope::presented(
        &lxapp.appid,
        crate::dialog_scope_kinds::OPEN_EXTERNAL,
        serde_json::Value::default,
        crate::dialog_scope_kinds::settled,
        || {
            lxapp.platform.open_url(OpenUrlRequest {
                owner_appid: lxapp.appid.clone(),
                owner_session_id: lxapp.session_id(),
                url,
                target: OpenUrlTarget::External,
            })
        },
    )
    .await
    .map(drop)
    .map_err(crate::i18n::js_error)
}

/// Handle for a live lxapp presentation. It names the app's session, not a
/// region: the user may move the app between main and aside, and the handle
/// follows it until that session closes.
fn lxapp_surface_handle(
    ctx: &JSContext,
    shell: Arc<LxApp>,
    app_id: String,
    shell_surface_id: String,
) -> JSResult<JSObject> {
    let session_id = lxapp::try_get(&app_id)
        .map(|app| app.session_id())
        .unwrap_or_default();
    ensure_handle_cache_scope(ctx, &shell);
    let visible =
        lxapp::shell_presence(&app_id).is_none_or(|presence| presence.presentation.shown());
    let cache_key = AppHandleKey {
        app_id: shell.appid.clone(),
        session_id: shell.session_id(),
        target_app_id: app_id.clone(),
        target_session_id: session_id,
    };
    let placed = live_lxapp_placement(&app_id, session_id).is_some();
    let cached = APP_HANDLE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|_, handle| {
            handle
                .borrow::<JSSurface>()
                .ok()
                .is_some_and(|surface| surface.alive.get())
        });
        // A session that holds no placement ended that handle's surface, even
        // when no close reached it; a later open of the session gets a new one.
        if placed {
            cache.get(&cache_key).cloned()
        } else {
            cache.remove(&cache_key)
        }
    });
    match cached {
        Some(cached) if placed => {
            mark_visible(&cached, visible, "shell")?;
            refresh_realized(&cached);
            return Ok(cached);
        }
        Some(stale) => emit_lxapp_handle_close(&stale, "appClosed")?,
        None => {}
    }
    let (message_port, _) = crate::message_port::pair(ctx, APP_API)?;
    let handle = Class::lookup::<JSSurface>(ctx)?.instance(JSSurface {
        id: RefCell::new(app_id.clone()),
        message_port: Held::unowned(ctx, message_port),
        event_emitter: EventEmitter::default(),
        peer: RefCell::new(None),
        visible: Cell::new(visible),
        alive: Cell::new(true),
        api: Cell::new(APP_API),
    });
    let realized_id = app_id.clone();
    let last_region = Rc::new(Cell::new(
        live_lxapp_placement(&app_id, session_id)
            .map(|(region, _)| region)
            .unwrap_or(lxapp::LxAppOpenRegion::Main),
    ));
    define_realized(ctx, &handle, move || {
        if let Some((region, _)) = live_lxapp_placement(&realized_id, session_id) {
            last_region.set(region);
        }
        last_region.get().as_str()
    })?;
    handle.set("visible", visible)?;
    handle.set("alive", true)?;

    let show_shell = shell.clone();
    let show_id = app_id.clone();
    let show_handle = handle.clone();
    handle.set(
        "show",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let shell = show_shell.clone();
            let id = show_id.clone();
            let handle = show_handle.clone();
            Promise::from_future(&ctx, None, async move {
                let (region, _) = ensure_lxapp_surface_open(&handle, &id, session_id)?;
                lxapp::show_lxapp_in_region(Some(&shell), &id, region, None)
                    .await
                    .map_err(lxapp_open_error)?;
                mark_visible(&handle, true, "opener")
            })
        })?,
    )?;

    let hide_shell = shell.clone();
    let hide_id = app_id.clone();
    let hide_handle = handle.clone();
    handle.set(
        "hide",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let shell = hide_shell.clone();
            let id = hide_id.clone();
            let handle = hide_handle.clone();
            Promise::from_future(&ctx, None, async move {
                match ensure_lxapp_surface_open(&handle, &id, session_id)? {
                    (lxapp::LxAppOpenRegion::Main | lxapp::LxAppOpenRegion::Sheet, _) => {
                        Err(surface_error(
                            SurfaceErrorCode::RoleLocked,
                            "this surface cannot be hidden; close it instead",
                        ))
                    }
                    (lxapp::LxAppOpenRegion::Aside, surface_id) => {
                        hide_lxapp_aside(&shell, &id, &surface_id).await?;
                        mark_visible(&handle, false, "opener")
                    }
                }
            })
        })?,
    )?;

    let close_shell = shell;
    let close_id = app_id;
    let close_handle = handle.clone();
    handle.set(
        "close",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let shell = close_shell.clone();
            let id = close_id.clone();
            let handle = close_handle.clone();
            Promise::from_future(&ctx, None, async move {
                if !handle.borrow::<JSSurface>()?.alive.get() {
                    return Ok(());
                }
                let Some((region, surface_id)) = live_lxapp_placement(&id, session_id) else {
                    return emit_lxapp_handle_close(&handle, "appClosed");
                };
                if region == lxapp::LxAppOpenRegion::Main
                    && shell.surface_switcher_snapshot().root_surface_id.as_deref()
                        == Some(surface_id.as_str())
                {
                    return Err(surface_error(
                        SurfaceErrorCode::RoleLocked,
                        "the stable root main surface cannot be closed",
                    ));
                }
                if region == lxapp::LxAppOpenRegion::Aside {
                    hide_lxapp_aside(&shell, &id, &surface_id).await?;
                }
                lxapp::close_lxapp(&id)
                    .map_err(|err| surface_error(SurfaceErrorCode::Failed, err.to_string()))?;
                // `close_lxapp` drops the window node; the shell still holds the
                // surface record, so forget it before the promise resolves.
                let _ = shell.forget_surface_with_reason(&surface_id, "programmatic");
                emit_lxapp_handle_close(&handle, "programmatic")?;
                let _ = notify_surface_closed(&surface_id, "programmatic");
                Ok(())
            })
        })?,
    )?;

    for (method, event) in [("onShow", "show"), ("onHide", "hide"), ("onClose", "close")] {
        let listen_handle = handle.clone();
        handle.set(
            method,
            JSFunc::new(
                ctx,
                move |ctx: JSContext, handler: JSFunc, options: Optional<JSValue>| {
                    lxapp::lx::subscribe(&ctx, options.0, || {
                        add_event_listener_for(&listen_handle, event, handler)
                    })
                },
            )?,
        )?;
    }

    attach_host_surface_lifecycle(ctx, &handle, shell_surface_id, visible, None)?;
    APP_HANDLE_CACHE.with(|cache| {
        cache.borrow_mut().insert(cache_key, handle.clone());
    });

    Ok(handle)
}

/// The region and shell surface the handle's session occupies now.
fn ensure_lxapp_surface_open(
    handle: &JSObject,
    app_id: &str,
    session_id: u64,
) -> JSResult<(lxapp::LxAppOpenRegion, String)> {
    if !handle.borrow::<JSSurface>()?.alive.get() {
        return Err(closed_surface_error());
    }
    match live_lxapp_placement(app_id, session_id) {
        Some(placement) => Ok(placement),
        None => {
            emit_lxapp_handle_close(handle, "appClosed")?;
            Err(closed_surface_error())
        }
    }
}

/// Where the app sits now, while the session the handle was made for is
/// still the live one.
fn live_lxapp_placement(app_id: &str, session_id: u64) -> Option<(lxapp::LxAppOpenRegion, String)> {
    let app = lxapp::try_get(app_id)?;
    let region = lxapp_handle_live_region(
        session_id,
        lxapp::open_region(app_id),
        Some(app.session_id()),
    )?;
    let surface_id = match region {
        lxapp::LxAppOpenRegion::Main | lxapp::LxAppOpenRegion::Sheet => app_id.to_string(),
        lxapp::LxAppOpenRegion::Aside => app.open_panel_id().unwrap_or_else(|| app_id.to_string()),
    };
    Some((region, surface_id))
}

fn lxapp_handle_live_region(
    expected_session_id: u64,
    current_region: Option<lxapp::LxAppOpenRegion>,
    current_session_id: Option<u64>,
) -> Option<lxapp::LxAppOpenRegion> {
    current_region.filter(|_| current_session_id == Some(expected_session_id))
}

fn emit_lxapp_handle_close(handle: &JSObject, reason: &str) -> JSResult<()> {
    let id = handle.borrow::<JSSurface>()?.id.borrow().clone();
    emit_close(
        handle,
        &JSSurfaceClosed {
            reason: normalize_close_reason(&id, Some(reason)),
        },
    )
}

async fn hide_lxapp_aside(shell: &LxApp, app_id: &str, shell_surface_id: &str) -> JSResult<()> {
    if shell
        .set_shell_surface_visible(shell_surface_id, false, None, None)
        .await
        .is_ok()
    {
        return Ok(());
    }
    let app = lxapp::try_get(app_id).ok_or_else(|| {
        surface_error(
            SurfaceErrorCode::NotDeclared,
            format!("lxapp is not active: {app_id}"),
        )
    })?;
    app.platform
        .hide_lxapp(app_id.to_string(), app.session_id())
        .map_err(|err| surface_error(SurfaceErrorCode::Failed, err.to_string()))?;
    shell.unregister_host_aside(shell_surface_id);
    Ok(())
}

fn ensure_handle_cache_scope(ctx: &JSContext, caller: &LxApp) {
    if ctx.get_service::<ManagedHandleCacheScope>().is_none() {
        ctx.set_service(ManagedHandleCacheScope {
            app_id: caller.appid.clone(),
            session_id: caller.session_id(),
        });
    }
}

/// Lifecycle-complete handle for a host-managed native surface. Native
/// capabilities without messaging omit only send/onMessage.
fn managed_surface_handle(
    ctx: &JSContext,
    lxapp: Arc<LxApp>,
    id: String,
    role: Option<lingxia_surface::Role>,
) -> JSResult<JSObject> {
    ensure_handle_cache_scope(ctx, &lxapp);
    let role = role
        .or_else(|| lxapp.shell_surface_role(&id))
        .unwrap_or(lingxia_surface::Role::Aside);
    let visible = lxapp.shell_surface_visible(&id).unwrap_or(true);
    let cache_key = ManagedHandleKey {
        app_id: lxapp.appid.clone(),
        session_id: lxapp.session_id(),
        surface_id: id.clone(),
    };
    if let Some(cached) = MANAGED_HANDLE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|key, _| {
            key.app_id != cache_key.app_id || key.session_id == cache_key.session_id
        });
        cache.get(&cache_key).cloned()
    }) && cached
        .borrow::<JSSurface>()
        .ok()
        .is_some_and(|surface| surface.alive.get())
    {
        mark_visible(&cached, visible, "shell")?;
        refresh_realized(&cached);
        return Ok(cached);
    }
    let (message_port, _) = crate::message_port::pair(ctx, DECLARED_API)?;
    let handle = Class::lookup::<JSSurface>(ctx)?.instance(JSSurface {
        id: RefCell::new(id.clone()),
        message_port: Held::unowned(ctx, message_port),
        event_emitter: EventEmitter::default(),
        peer: RefCell::new(None),
        visible: Cell::new(visible),
        alive: Cell::new(true),
        api: Cell::new(DECLARED_API),
    });
    let realized_lxapp = lxapp.clone();
    let realized_id = id.clone();
    let last_role = Rc::new(Cell::new(role));
    define_realized(ctx, &handle, move || {
        if let Some(role) = realized_lxapp.shell_surface_role(&realized_id) {
            last_role.set(role);
        }
        surface_role_label(last_role.get())
    })?;
    handle.set("visible", visible)?;
    handle.set("alive", true)?;

    let show_lxapp = lxapp.clone();
    let show_id = id.clone();
    let show_handle = handle.clone();
    handle.set(
        "show",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let lxapp = show_lxapp.clone();
            let id = show_id.clone();
            let handle = show_handle.clone();
            Promise::from_future(&ctx, None, async move {
                ensure_surface_object_open(&handle)?;
                let role = lxapp.shell_surface_role(&id);
                lxapp
                    .set_shell_surface_visible(&id, true, role, None)
                    .await
                    .map_err(|err| surface_lifecycle_error("show", err))?;
                mark_visible(&handle, true, "opener")
            })
        })?,
    )?;

    let hide_lxapp = lxapp.clone();
    let hide_id = id.clone();
    let hide_handle = handle.clone();
    handle.set(
        "hide",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let lxapp = hide_lxapp.clone();
            let id = hide_id.clone();
            let handle = hide_handle.clone();
            Promise::from_future(&ctx, None, async move {
                ensure_surface_object_open(&handle)?;
                let role = lxapp.shell_surface_role(&id);
                if role == Some(lingxia_surface::Role::Main) {
                    return Err(surface_error(
                        SurfaceErrorCode::RoleLocked,
                        "a main surface cannot be hidden; close it instead",
                    ));
                }
                lxapp
                    .set_shell_surface_visible(&id, false, role, None)
                    .await
                    .map_err(|err| surface_lifecycle_error("hide", err))?;
                mark_visible(&handle, false, "opener")
            })
        })?,
    )?;

    let close_lxapp = lxapp;
    let close_id = id.clone();
    let close_handle = handle.clone();
    let close_cache_key = cache_key.clone();
    handle.set(
        "close",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let lxapp = close_lxapp.clone();
            let id = close_id.clone();
            let handle = close_handle.clone();
            let cache_key = close_cache_key.clone();
            Promise::from_future(&ctx, None, async move {
                if !handle.borrow::<JSSurface>()?.alive.get() {
                    return Ok(());
                }
                let role = lxapp.shell_surface_role(&id);
                lxapp
                    .close_shell_managed_surface(&id, role)
                    .await
                    .map_err(|err| surface_lifecycle_error("close", err))?;
                if handle.borrow::<JSSurface>()?.alive.get() {
                    emit_close(
                        &handle,
                        &JSSurfaceClosed {
                            reason: normalize_close_reason(&id, Some("api")),
                        },
                    )?;
                }
                MANAGED_HANDLE_CACHE.with(|cache| {
                    cache.borrow_mut().remove(&cache_key);
                });
                let _ = notify_surface_closed(&id, "programmatic");
                Ok(())
            })
        })?,
    )?;

    for (method, event) in [("onShow", "show"), ("onHide", "hide"), ("onClose", "close")] {
        let listen_handle = handle.clone();
        handle.set(
            method,
            JSFunc::new(
                ctx,
                move |ctx: JSContext, handler: JSFunc, options: Optional<JSValue>| {
                    lxapp::lx::subscribe(&ctx, options.0, || {
                        add_event_listener_for(&listen_handle, event, handler)
                    })
                },
            )?,
        )?;
    }

    attach_host_surface_lifecycle(ctx, &handle, id, visible, Some(cache_key.clone()))?;

    MANAGED_HANDLE_CACHE.with(|cache| {
        cache.borrow_mut().insert(cache_key, handle.clone());
    });

    Ok(handle)
}

/// `placement` reads the live placement, so a handle held across a move reports
/// where the surface is now.
fn define_realized(
    ctx: &JSContext,
    handle: &JSObject,
    placement: impl Fn() -> &'static str + 'static,
) -> JSResult<()> {
    rong::PropertyDescriptor::from_getter(JSFunc::new(ctx, placement)?)
        .enumerable()
        .define_on(handle, "placement")
}

/// Reads `placement` while the surface is live, so a handle closed later keeps
/// the placement of its last open rather than of its last read.
fn refresh_realized(handle: &JSObject) {
    let _ = handle.get::<_, String>("placement");
}

/// Mirror authoritative host close/visibility publications into a retained JS
/// handle. App surfaces and declaration-backed surfaces share this lifecycle;
/// only managed declarations additionally evict their identity cache on close.
fn attach_host_surface_lifecycle(
    ctx: &JSContext,
    handle: &JSObject,
    surface_id: String,
    visible: bool,
    cache_key: Option<ManagedHandleKey>,
) -> JSResult<()> {
    let (closed_tx, closed_rx) = oneshot::channel::<JSSurfaceClosed>();
    register_closed_sender(surface_id.clone(), closed_tx);
    let handle_for_close = handle.clone();
    Promise::from_future(ctx, None, async move {
        if let Ok(event) = closed_rx.await
            && handle_for_close
                .borrow::<JSSurface>()
                .ok()
                .is_some_and(|surface| surface.alive.get())
        {
            let _ = emit_close(&handle_for_close, &event);
        }
        if let Some(cache_key) = cache_key {
            MANAGED_HANDLE_CACHE.with(|cache| {
                cache.borrow_mut().remove(&cache_key);
            });
        }
    })?;

    let (visibility_tx, mut visibility_rx) = mpsc::unbounded();
    register_visibility_sender(surface_id, visible, visibility_tx);
    let handle_for_visibility = handle.clone();
    Promise::from_future(ctx, None, async move {
        while let Some(visible) = visibility_rx.next().await {
            let _ = mark_visible(&handle_for_visibility, visible, "shell");
        }
    })?;

    Ok(())
}

/// Validate a `{ url }` target for the in-app browser surface policy.
fn lxapp_url(lxapp: &LxApp, raw: &str) -> JSResult<String> {
    validate_url_target(lxapp, raw)
}

fn read_required_string(obj: &JSObject, field: &str) -> JSResult<String> {
    read_optional_string(obj, field)?.ok_or_else(|| {
        surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("{field} must be a string"),
        )
    })
}

/// Attach an optional `{ width?, height? }` size hint to a built options object.
/// It is a preferred size, not a mandate: the Host may clamp or override it (an
/// aside stays user-resizable; on a compact window it is ignored). `parse_size`
/// validates the shape downstream.
fn attach_size(options: &JSValue, size: Option<&JSValue>) -> JSResult<()> {
    if let Some(size) = size
        && let Some(obj) = options.clone().into_object()
    {
        obj.set("size", size.clone())?;
    }
    Ok(())
}

/// Translate a `target` page path of this lxapp + role-derived kind/position
/// into the underlying open options. `target` is a path to one of this lxapp's
/// own pages; an aside/float only ever hosts the app's own content. External web
/// is rejected here and belongs in the in-app chromed browser via a `{ url }`
/// spec.
fn build_open_options(
    ctx: &JSContext,
    target: &JSValue,
    kind: &str,
    position: &str,
    role: &str,
    size: Option<&JSValue>,
) -> JSResult<JSValue> {
    if target.is_string() {
        let path = target
            .clone()
            .to_rust::<String>()
            .map_err(|_| invalid_surface_target("target string must be a page path"))?;
        let options = JSValue::from_rust(
            ctx,
            PageSurfaceOptions {
                path,
                kind: kind.to_string(),
                position: position.to_string(),
                role: role.to_string(),
            },
        );
        attach_size(&options, size)?;
        return Ok(options);
    }
    if let Some(obj) = target.clone().into_object()
        && (read_optional_string(&obj, "url")?.is_some()
            || read_optional_string(&obj, "browser")?.is_some())
    {
        return Err(invalid_surface_target(
            "a page surface hosts this lxapp's own pages; open external web with a { url } spec",
        ));
    }
    Err(invalid_surface_target(
        "target must be a page path of this lxapp",
    ))
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct PageWindowOptions {
    path: String,
    kind: String,
}

/// Build the open options for a standalone window surface. `target` is a path to
/// one of this lxapp's own pages — a window only ever hosts the app's own
/// content. A window carries no `position`/`role` (parse rejects a position on a
/// window kind; the role is always `Main`). External web is rejected here: a
/// chromeless window showing attacker-controllable web content is a spoofing
/// vector, and the in-app chromed browser (`{ url }`) covers external sites with
/// a proper address-bar chrome.
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn build_window_options(
    ctx: &JSContext,
    target: &JSValue,
    size: Option<&JSValue>,
) -> JSResult<JSValue> {
    if target.is_string() {
        let path = target
            .clone()
            .to_rust::<String>()
            .map_err(|_| invalid_surface_target("target string must be a page path"))?;
        let options = JSValue::from_rust(
            ctx,
            PageWindowOptions {
                path,
                kind: "window".to_string(),
            },
        );
        attach_size(&options, size)?;
        return Ok(options);
    }
    if let Some(obj) = target.clone().into_object()
        && (read_optional_string(&obj, "browser")?.is_some()
            || read_optional_string(&obj, "url")?.is_some())
    {
        return Err(invalid_surface_target(
            "a window surface hosts this lxapp's own pages; open external web with a { url } spec",
        ));
    }
    Err(invalid_surface_target(
        "a window surface target must be a page path of this lxapp",
    ))
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSSurfaceContext {
    #[js_name = "canDock"]
    can_dock: bool,
    #[js_name = "sizeClass"]
    size_class: String,
    width: f64,
    height: f64,
}

/// Adaptive context derived from this lxapp presentation's actual viewport.
fn surface_context_for(lxapp: &LxApp) -> JSSurfaceContext {
    use lingxia_surface::SizeClass;
    let (width, height, viewport_class) = lxapp.surface_viewport().unwrap_or_else(|| {
        // No measured viewport yet: report the shell band, with zero dimensions.
        let size_class = lxapp
            .surface_derived_layout()
            .map(|layout| layout.size_class)
            .unwrap_or(SizeClass::Compact);
        (0.0, 0.0, size_class)
    });
    JSSurfaceContext {
        can_dock: can_dock(lxapp),
        size_class: viewport_class.as_str().to_string(),
        width,
        height,
    }
}

/// Whether `placement: 'window'` can open a separate top-level window in this host
/// build. A property of the build and of which device the runner simulates —
/// never of how wide the user has dragged the current window.
pub(crate) fn window_placement_available(
    caps: &lingxia_platform::traits::capabilities::Capabilities,
) -> bool {
    caps.desktop.is_some_and(|d| d.windows) && !simulating_handheld_device()
}

pub(crate) fn app_window_placement_available(ctx: &JSContext) -> JSResult<bool> {
    use lingxia_platform::traits::capabilities::HostCapabilities;
    Ok(window_placement_available(
        &LxApp::from_ctx(ctx)?.platform.capabilities(),
    ))
}

/// A runner framed as a phone or tablet has no room for a second top-level
/// window, and refusing one is what the simulation is for. A desktop preset,
/// or a host with no device controller at all, is a real desktop.
fn simulating_handheld_device() -> bool {
    matches!(
        lxapp::device::device_get(),
        Ok(state) if matches!(state.group.as_str(), "phone" | "fold" | "tablet")
    )
}

/// Whether a URL aside opens in the compact aside browser rather than the side panel. Mobile
/// side panels, and the macOS Runner's phone, cover the main where they cannot dock.
fn compact_aside_opens_browser(lxapp: &LxApp) -> bool {
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    {
        let _ = lxapp;
        false
    }
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    {
        let simulated_phone = cfg!(target_os = "macos")
            && matches!(lxapp::device::device_get(), Ok(state) if matches!(state.group.as_str(), "phone" | "fold"));
        !simulated_phone && lxapp.aside_browser_is_compact()
    }
}

/// Whether a docked aside region exists right now. Live: a desktop window
/// dragged below the compact breakpoint loses its dock.
pub(crate) fn can_dock(lxapp: &LxApp) -> bool {
    !lxapp.aside_browser_is_compact()
}

/// Open a URL the in-app browser accepts as a tab; `aside` selects compact aside chrome.
/// Returns `{ tabId }` when the host named the tab, otherwise null so the
/// handle reports `scope: 'group'`.
async fn open_url_in_browser(
    ctx: &JSContext,
    lxapp: &LxApp,
    url: String,
    aside: bool,
) -> JSResult<JSValue> {
    crate::ui::wait_for_open(lxapp, "url").await?;
    let opened = lxapp
        .platform
        .open_url(OpenUrlRequest {
            owner_appid: lxapp.appid.clone(),
            owner_session_id: lxapp.session_id(),
            url,
            target: if aside {
                OpenUrlTarget::AsideBrowser
            } else {
                OpenUrlTarget::SelfTarget
            },
        })
        .await
        .map_err(|err| surface_error(SurfaceErrorCode::Failed, err))?;
    if let Opened::InApp { tab: Some(tab_id) } = opened {
        let named = JSObject::new(ctx);
        named.set("tabId", tab_id)?;
        return Ok(named.into_js_value());
    }
    Ok(JSValue::null(ctx))
}

/// A page handle created before its surface opens: the opener side, and the
/// page's end of their message channel.
struct PreparedPage {
    surface: JSObject,
    page_port: JSObject,
}

struct OpenedSurface {
    surface: JSObject,
    /// The page's result, for a surface that hosts one of this lxapp's pages.
    result: Option<JSObject>,
}

async fn open_surface(
    ctx: JSContext,
    options: JSValue,
    prepared: Option<PreparedPage>,
) -> JSResult<OpenedSurface> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    crate::ui::ensure_may_show(&lxapp, "surface")?.await?;
    let (mut request, chrome) = parse_surface_options(&lxapp, &options)?;
    request.id = format!("surface-{}", Uuid::new_v4().simple());
    let requested_surface_id = request.id.clone();

    let (closed_tx, closed_rx) = oneshot::channel::<JSSurfaceClosed>();
    register_closed_sender(requested_surface_id.clone(), closed_tx);
    let opened_surface = lxapp
        .open_surface_with_chrome(request, chrome)
        .map_err(|err| {
            unregister_closed_sender(&requested_surface_id);
            let code = match surface_code_for(&err) {
                code @ (SurfaceErrorCode::UnsupportedPlacement | SurfaceErrorCode::AppClosed) => {
                    code
                }
                _ => SurfaceErrorCode::Failed,
            };
            surface_error(code, err.message())
        })?;
    let surface_id = opened_surface.id.clone();
    if surface_id != requested_surface_id {
        move_closed_senders(&requested_surface_id, &surface_id);
    }
    if let Some(page_instance_id) = opened_surface.page_instance_id.as_deref() {
        let page_path = opened_surface.page_path.clone().or_else(|| {
            lxapp
                .get_page_by_instance_id_str(page_instance_id)
                .map(|page| page.path())
        });
        // An isolated page's setup waits for the service created below, so a
        // path we cannot resolve has to fail the open here. Skipping would
        // hand back a surface whose page never mounts.
        let Some(page_path) = page_path else {
            unregister_closed_sender(&surface_id);
            let _ = lxapp.close_surface(&surface_id, "failed");
            return Err(surface_error(
                SurfaceErrorCode::Failed,
                format!("surface page instance has no page path: {page_instance_id}"),
            ));
        };
        lxapp
            .prepare_isolated_page_svc(&ctx, &page_path, page_instance_id)
            .await
            .map_err(|err| {
                unregister_closed_sender(&surface_id);
                let _ = lxapp.close_surface(&surface_id, "failed");
                surface_error(SurfaceErrorCode::Failed, err)
            })?;
    }
    // A host that presents the surface's page before it mounts never sends a
    // visibility transition of its own. Try here for overlays that carry a
    // dispose timer — a page still "hidden" while its webview is being created
    // can be reclaimed mid-wait. This is a no-op until Mounted (`visible
    // before mounted is not allowed`); the notify after the page is ready below
    // is the deterministic one. Other hosts drive this from their presenter.
    let reports_visible = lxapp
        .platform
        .capabilities()
        .presentation
        .runtime_reports_page_visible;
    if reports_visible && let Some(page_instance_id) = opened_surface.page_instance_id.as_deref() {
        let _ =
            lxapp::notify_page_instance_by_id(page_instance_id, lxapp::PageInstanceEvent::Visible);
    }
    let page_svc = match opened_surface.page_instance_id.as_deref() {
        Some(page_instance_id) => Some(
            lxapp
                .get_page_in_ctx_by_instance_id(&ctx, page_instance_id)
                .await
                .map_err(|err| {
                    unregister_closed_sender(&surface_id);
                    let _ = lxapp.close_surface(&surface_id, "failed");
                    surface_error(SurfaceErrorCode::Failed, err)
                })?,
        ),
        None => None,
    };
    // The page is mounted now. A Visible that raced ahead of Mounted is
    // ignored; this one is what fires onShow and cancels the dispose timer.
    if reports_visible && let Some(page_instance_id) = opened_surface.page_instance_id.as_deref() {
        let _ =
            lxapp::notify_page_instance_by_id(page_instance_id, lxapp::PageInstanceEvent::Visible);
    }
    let (surface, page_port) = match prepared {
        Some(PreparedPage { surface, page_port }) => {
            let shown = {
                let inner = surface.borrow::<JSSurface>()?;
                *inner.id.borrow_mut() = surface_id.clone();
                !inner.visible.replace(true)
            };
            // The handle `openPage` returned bound this backing while it was hidden.
            if shown {
                emit_visibility(&surface, true, "opener")?;
            }
            (surface, page_port)
        }
        None => {
            let (opener_port, page_port) = crate::message_port::pair(&ctx, PAGE_API)?;
            let surface = Class::lookup::<JSSurface>(&ctx)?.instance(JSSurface {
                id: RefCell::new(surface_id.clone()),
                message_port: Held::unowned(&ctx, opener_port),
                event_emitter: EventEmitter::default(),
                peer: RefCell::new(None),
                visible: Cell::new(true),
                alive: Cell::new(true),
                api: Cell::new(PAGE_API),
            });
            surface.set("alive", true)?;
            attach_surface_listeners(&ctx, &surface)?;
            (surface, page_port)
        }
    };
    surface.set("visible", true)?;
    attach_surface_controls(&ctx, &surface, lxapp.clone(), surface_id.clone(), "opener")?;
    let mut page_surface_for_close = None;
    let mut result = None;
    if let Some(page_svc) = page_svc.as_ref() {
        let page_surface = Class::lookup::<JSSurface>(&ctx)?.instance(JSSurface {
            id: RefCell::new(surface_id.clone()),
            message_port: Held::unowned(&ctx, page_port),
            event_emitter: EventEmitter::default(),
            peer: RefCell::new(None),
            visible: Cell::new(true),
            alive: Cell::new(true),
            api: Cell::new(PAGE_SIDE_API),
        });
        page_surface.set("visible", true)?;
        page_surface.set("alive", true)?;
        attach_surface_listeners(&ctx, &page_surface)?;
        attach_surface_controls(
            &ctx,
            &page_surface,
            lxapp.clone(),
            surface_id.clone(),
            "page",
        )?;
        // `openPage` stamped its handle before this page existed.
        for field in ["kind", "placement", "key"] {
            if let Some(value) = read_optional_string(&surface, field)? {
                page_surface.set(field, value)?;
            }
        }
        let placement = read_optional_string(&surface, "placement")?;
        let key = read_optional_string(&surface, "key")?;
        let mut page_side = surface_handle::Spec::new(
            "page",
            placement.as_deref().unwrap_or("float"),
            PAGE_SIDE_API,
        );
        page_side.key = key.as_deref();
        page_side.page_side = true;
        let page_handle = surface_handle::wrap(&ctx, page_side, &page_surface, None)?;
        // A floated page reaches its opener as a pushed page does.
        page_svc
            .bind_surface(page_handle)
            .and_then(|()| page_svc.bind_opener(page_surface.clone()))
            .and_then(|()| {
                result = Some(page_svc.bind_result()?);
                Ok(())
            })
            .map_err(|err| {
                unregister_closed_sender(&surface_id);
                let _ = lxapp.close_surface(&surface_id, "failed");
                surface_error(SurfaceErrorCode::Failed, err)
            })?;
        // Link the two surface objects so visibility events fired on one also
        // fire on the other. Borrow scope is tight so we never hold a borrow
        // across the JSObject.clone() call.
        {
            let opener_inner = surface.borrow::<JSSurface>()?;
            *opener_inner.peer.borrow_mut() = Some(Held::new(&surface, page_surface.clone())?);
        }
        {
            let page_inner = page_surface.borrow::<JSSurface>()?;
            *page_inner.peer.borrow_mut() = Some(Held::new(&page_surface, surface.clone())?);
        }
        page_surface_for_close = Some(page_surface);
    }
    let surface_for_close = surface.clone();
    let page_svc_for_closed = page_svc.clone();
    Promise::from_future(&ctx, None, async move {
        let event = match closed_rx.await {
            Ok(event) => event,
            Err(_) => JSSurfaceClosed {
                reason: "unknown".to_string(),
            },
        };
        if let Some(page_svc) = page_svc_for_closed {
            let _ = page_svc.clear_surface();
        }
        let _ = emit_close(&surface_for_close, &event);
        if let Some(page_surface) = page_surface_for_close {
            let _ = emit_close(&page_surface, &event);
        }
    })?;
    Ok(OpenedSurface { surface, result })
}

fn attach_surface_controls(
    ctx: &JSContext,
    surface: &JSObject,
    lxapp: Arc<LxApp>,
    surface_id: String,
    side: &'static str,
) -> JSResult<()> {
    let close_lxapp = lxapp.clone();
    let close_id = surface_id.clone();
    surface.set(
        "close",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let lxapp = close_lxapp.clone();
            let id = close_id.clone();
            Promise::from_future(&ctx, None, async move {
                lxapp
                    .close_surface(&id, "programmatic")
                    .map_err(|err| surface_error(SurfaceErrorCode::Failed, err))?;
                Ok(())
            })
        })?,
    )?;

    for (name, visible) in [("show", true), ("hide", false)] {
        let held = Held::unowned(ctx, surface.clone());
        let target = held.clone();
        let (lxapp, id) = (lxapp.clone(), surface_id.clone());
        let control = JSFunc::new(ctx, move |ctx: JSContext| {
            let (lxapp, id) = (lxapp.clone(), id.clone());
            let surface = target.get(&ctx)?;
            Promise::from_future(&ctx, None, async move {
                let surface = surface.ok_or_else(closed_surface_error)?;
                ensure_surface_object_open(&surface)?;
                let shown = if visible {
                    lxapp.show_surface(&id)
                } else {
                    lxapp.hide_surface(&id)
                };
                shown.map_err(|err| surface_lifecycle_error(name, err))?;
                // Emit after the platform call resolves so `await surface.show()`
                // returning implies listeners have been notified; only on a change.
                let _ = mark_visible(&surface, visible, side);
                Ok(())
            })
        })?;
        held.adopt(&control)?;
        surface.set(name, control)?;
    }

    Ok(())
}

/// `send`, `onMessage` and the lifecycle subscriptions; they work while a
/// page handle's open is still pending. Each reaches its surface through a
/// `Held` the function owns, so a surface nothing else reaches is collected.
fn attach_surface_listeners(ctx: &JSContext, surface: &JSObject) -> JSResult<()> {
    let send = {
        let held = Held::unowned(ctx, surface.clone());
        let target = held.clone();
        let send = JSFunc::new(ctx, move |ctx: JSContext, payload: JSValue| {
            let surface = target.get(&ctx)?.ok_or_else(closed_surface_error)?;
            let inner = surface.borrow::<JSSurface>()?;
            if !inner.alive.get() {
                return Err(closed_surface_error());
            }
            crate::message_port::emit_message(&inner.port(&ctx)?, payload)
        })?;
        held.adopt(&send)?;
        send
    };
    surface.set("send", send)?;

    let on_message = {
        let held = Held::unowned(ctx, surface.clone());
        let target = held.clone();
        let on_message = JSFunc::new(
            ctx,
            move |ctx: JSContext, handler: JSFunc, options: Optional<JSValue>| {
                lxapp::lx::subscribe(&ctx, options.0, || {
                    let surface = target.get(&ctx)?.ok_or_else(closed_surface_error)?;
                    let (port, api) = {
                        let inner = surface.borrow::<JSSurface>()?;
                        (inner.port(&ctx)?, format!("{}.onMessage", inner.api.get()))
                    };
                    let handler = crate::callback::reported(&ctx, &api, handler)?;
                    crate::message_port::add_message_listener(&port, handler)
                })
            },
        )?;
        held.adopt(&on_message)?;
        on_message
    };
    surface.set("onMessage", on_message)?;

    for (prop, event_name) in [("onClose", "close"), ("onShow", "show"), ("onHide", "hide")] {
        let held = Held::unowned(ctx, surface.clone());
        let target = held.clone();
        let subscribe = JSFunc::new(
            ctx,
            move |ctx: JSContext, handler: JSFunc, options: Optional<JSValue>| {
                lxapp::lx::subscribe(&ctx, options.0, || {
                    let surface = target.get(&ctx)?.ok_or_else(closed_surface_error)?;
                    add_event_listener_for(&surface, event_name, handler)
                })
            },
        )?;
        held.adopt(&subscribe)?;
        surface.set(prop, subscribe)?;
    }

    Ok(())
}

/// Subscribes `handler`; the returned unsubscribe holds the surface and the
/// handler through itself, so a handler that keeps its `off` is no cycle.
fn add_event_listener_for(
    surface: &JSObject,
    event_name: &str,
    handler: JSFunc,
) -> JSResult<JSFunc> {
    let ctx = surface.context();
    let method = match event_name {
        "show" => "onShow",
        "hide" => "onHide",
        _ => "onClose",
    };
    let api = format!("{}.{method}", surface.borrow::<JSSurface>()?.api.get());
    let handler = crate::callback::reported(&ctx, &api, handler)?;
    let off_target = Held::unowned(&ctx, surface.clone());
    let off_handler = Held::unowned(&ctx, handler.clone());
    <JSSurface as EmitterExt>::add_event_listener(
        This(surface.clone()),
        EventKey::String(event_name.to_string()),
        handler,
        false,
        false,
    )?;
    let name = event_name.to_string();
    let off = {
        let (target, handler) = (off_target.clone(), off_handler.clone());
        JSFunc::new(&ctx, move |ctx: JSContext| {
            let (Some(target), Some(handler)) = (target.get(&ctx)?, handler.get(&ctx)?) else {
                return Ok(());
            };
            <JSSurface as EmitterExt>::remove_event_listener(
                This(target),
                EventKey::String(name.clone()),
                handler,
            )
        })?
    };
    off_target.adopt(&off)?;
    off_handler.adopt(&off)?;
    Ok(off)
}

fn ensure_surface_object_open(surface: &JSObject) -> JSResult<()> {
    let inner = surface.borrow::<JSSurface>()?;
    if !inner.alive.get() {
        return Err(closed_surface_error());
    }
    Ok(())
}

pub(crate) fn closed_surface_error() -> rong::RongJSError {
    surface_error(SurfaceErrorCode::Closed, "surface handle is closed")
}

pub(crate) fn unsupported_surface_error(detail: impl std::fmt::Display) -> rong::RongJSError {
    surface_error(SurfaceErrorCode::UnsupportedPlacement, detail)
}

fn surface_lifecycle_error(
    operation: &str,
    error: impl Into<lingxia_error::Error>,
) -> rong::RongJSError {
    let error = error.into();
    match surface_code_for(&error) {
        SurfaceErrorCode::Failed => surface_error(
            SurfaceErrorCode::Failed,
            format!("surface {operation} failed: {}", error.message()),
        ),
        code => surface_error(code, error.message()),
    }
}

/// The surface category of a runtime failure.
fn surface_code_for(error: &lingxia_error::Error) -> SurfaceErrorCode {
    use lingxia_error::code;
    match error.code() {
        code::INVALID_ARG => SurfaceErrorCode::InvalidArg,
        code::NOT_FOUND => SurfaceErrorCode::NotDeclared,
        code::NOT_SUPPORTED => SurfaceErrorCode::UnsupportedPlacement,
        code::INVALID_STATE => match error.reason() {
            Some("appOpenInOtherRole") => SurfaceErrorCode::AlreadyOpenOtherRole,
            Some("rootSurfaceLocked") => SurfaceErrorCode::RoleLocked,
            Some("surfaceClosed") => SurfaceErrorCode::Closed,
            Some("appClosed") => SurfaceErrorCode::AppClosed,
            _ => SurfaceErrorCode::Busy,
        },
        _ => SurfaceErrorCode::Failed,
    }
}

/// Push a visibility change through one surface object: if it represents a real
/// state transition, update the cached flag + JS-visible property on this side
/// AND the peer, then emit `show` / `hide` on both. Idempotent: a no-op state
/// transition is silent (no event, no extra property writes).
fn mark_visible(surface: &JSObject, visible: bool, source: &str) -> JSResult<()> {
    let (id, peer, changed) = {
        let inner = surface.borrow::<JSSurface>()?;
        if !inner.alive.get() {
            return Ok(());
        }
        let changed = inner.visible.get() != visible;
        if changed {
            inner.visible.set(visible);
        }
        let peer = inner.peer(&surface.context())?;
        (inner.id.borrow().clone(), peer, changed)
    };
    if !changed {
        return Ok(());
    }
    surface.set("visible", visible)?;
    record_surface_visibility(&id, visible);
    emit_visibility(surface, visible, source)?;
    if let Some(peer_obj) = peer {
        let peer_changed = {
            let inner = peer_obj.borrow::<JSSurface>()?;
            // Peer should already be in sync with us via this same call from
            // the originating side; guard anyway so a future native-triggered
            // path that only updates one side still leaves both consistent.
            let was = inner.visible.get();
            if was != visible {
                inner.visible.set(visible);
            }
            was != visible
        };
        if peer_changed {
            peer_obj.set("visible", visible)?;
        }
        // Always emit on the peer when self transitioned, even if peer's flag
        // was already in sync — observers on the peer should see the event in
        // lockstep with observers on self.
        emit_visibility(&peer_obj, visible, source)?;
    }
    Ok(())
}

fn emit_visibility(surface: &JSObject, visible: bool, source: &str) -> JSResult<()> {
    let ctx = surface.context();
    let detail = JSSurfaceVisibility {
        source: source.to_string(),
    };
    let value = JSValue::from_rust(&ctx, detail);
    let event_name = if visible { "show" } else { "hide" };
    <JSSurface as EmitterExt>::do_emit(
        This(surface.clone()),
        EventKey::String(event_name.to_string()),
        Rest(vec![value]),
    )?;
    Ok(())
}

fn emit_close(surface: &JSObject, event: &JSSurfaceClosed) -> JSResult<()> {
    // Mark closed: alive→false, visible→false. This pair of writes is what
    // lets `surface.alive` / `surface.visible` remain a reliable source of
    // truth for declarative consumers across the close transition.
    {
        let inner = surface.borrow::<JSSurface>()?;
        inner.alive.set(false);
        inner.visible.set(false);
    }
    let _ = surface.set("alive", false);
    let _ = surface.set("visible", false);
    // A wrapper that binds after the close (its open still settling) ends with this reason.
    let _ = surface.set("closedReason", event.reason.as_str());
    let ctx = surface.context();
    let value = JSValue::from_rust(&ctx, event.clone());
    <JSSurface as EmitterExt>::do_emit(
        This(surface.clone()),
        EventKey::String("close".to_string()),
        Rest(vec![value]),
    )?;
    Ok(())
}

pub(crate) fn notify_surface_closed(id: &str, reason: &str) -> bool {
    let id = id.trim();
    if id.is_empty() {
        return false;
    }
    if let Ok(mut visibility) = SURFACE_VISIBILITY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        visibility.remove(id);
    }
    let Some(registrations) = SURFACE_CLOSED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|mut guard| guard.remove(id))
    else {
        return false;
    };

    let reason = normalize_close_reason(id, Some(reason));
    for registration in registrations {
        let _ = registration.sender.send(JSSurfaceClosed {
            reason: reason.clone(),
        });
    }
    true
}

pub(crate) fn notify_active_main_changed(previous: Option<&str>, current: Option<&str>) -> bool {
    let mut notified = false;
    if let Some(previous) = previous
        && Some(previous) != current
    {
        notified |= notify_surface_visibility(previous, false);
    }
    if let Some(current) = current {
        notified |= notify_surface_visibility(current, true);
    }
    notified
}

pub(crate) fn notify_surface_visibility(id: &str, visible: bool) -> bool {
    let Ok(mut registrations) = SURFACE_VISIBILITY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    else {
        return false;
    };
    let Some(senders) = registrations.get_mut(id) else {
        return false;
    };
    let mut notified = false;
    senders.retain_mut(|registration| {
        if registration.sender.is_closed() {
            return false;
        }
        if registration.last_visible == visible {
            return true;
        }
        if registration.sender.unbounded_send(visible).is_err() {
            return false;
        }
        registration.last_visible = visible;
        notified = true;
        true
    });
    if senders.is_empty() {
        registrations.remove(id);
        return false;
    }
    notified
}

fn register_closed_sender(id: String, sender: oneshot::Sender<JSSurfaceClosed>) {
    if let Ok(mut guard) = SURFACE_CLOSED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        let registrations = guard.entry(id).or_default();
        registrations.retain(|registration| !registration.sender.is_canceled());
        registrations.push(ClosedRegistration { sender });
    }
}

fn register_visibility_sender(id: String, visible: bool, sender: mpsc::UnboundedSender<bool>) {
    if let Ok(mut guard) = SURFACE_VISIBILITY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        let registrations = guard.entry(id).or_default();
        registrations.retain(|registration| !registration.sender.is_closed());
        registrations.push(VisibilityRegistration {
            sender,
            last_visible: visible,
        });
    }
}

fn record_surface_visibility(id: &str, visible: bool) {
    if let Ok(mut guard) = SURFACE_VISIBILITY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        && let Some(registrations) = guard.get_mut(id)
    {
        for registration in registrations {
            registration.last_visible = visible;
        }
    }
}

fn move_closed_senders(from: &str, to: &str) {
    if from == to {
        return;
    }
    if let Ok(mut guard) = SURFACE_CLOSED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        && let Some(mut registrations) = guard.remove(from)
    {
        guard
            .entry(to.to_string())
            .or_default()
            .append(&mut registrations);
    }
}

fn unregister_closed_sender(id: &str) {
    if let Ok(mut guard) = SURFACE_CLOSED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        guard.remove(id);
    }
}

fn parse_surface_options(
    lxapp: &LxApp,
    options: &JSValue,
) -> JSResult<(PageSurfaceRequest, WindowChrome)> {
    let Some(obj) = options.clone().into_object() else {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "surface options must be an object",
        ));
    };

    let target = parse_surface_target(lxapp, &obj)?;
    let query = parse_query(&obj)?;
    let kind = parse_surface_kind(&obj)?;
    let position = parse_position(&obj, kind)?;
    let (width, height, width_ratio, height_ratio) = parse_size(&obj, kind)?;
    let interaction = parse_surface_interaction(&obj, kind)?;
    // Resolve the authoritative core role. A window is always the top-level
    // main; for an overlay, `role: "aside"` docks (splits the main); any other
    // overlay is a float popup.
    let role = match kind {
        SurfaceKind::Window => lingxia_surface::Role::Main,
        SurfaceKind::Overlay => match read_optional_string(&obj, "role")?.as_deref() {
            Some("aside") => lingxia_surface::Role::Aside,
            _ => lingxia_surface::Role::Float,
        },
    };

    let chrome = parse_window_chrome(&obj)?;
    Ok((
        PageSurfaceRequest::new(String::new(), target)
            .query(query)
            .kind(kind)
            .width(width)
            .height(height)
            .width_ratio(width_ratio)
            .height_ratio(height_ratio)
            .position(position)
            .role(role)
            .interaction(interaction),
        chrome,
    ))
}

/// `chrome` is a window property; a float has no decoration to configure.
pub(crate) fn parse_window_chrome(obj: &JSObject) -> JSResult<WindowChrome> {
    match read_optional_string(obj, "chrome")?
        .as_deref()
        .map(str::trim)
    {
        None | Some("system") => Ok(WindowChrome::System),
        Some("full") => Ok(WindowChrome::Full),
        Some(other) => Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("chrome must be 'system' or 'full'; got {other}"),
        )),
    }
}

pub(crate) fn parse_surface_interaction(
    obj: &JSObject,
    kind: SurfaceKind,
) -> JSResult<Option<lxapp::lingxia_surface::SurfaceInteraction>> {
    let Some(value) = get_property(obj, "interaction") else {
        return Ok(None);
    };
    let Some(interaction) = value.into_object() else {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "interaction must be an object",
        ));
    };
    let close_button = read_optional_bool(&interaction, "closeButton")?.unwrap_or(false);
    let modal = read_optional_bool(&interaction, "modal")?.unwrap_or(false);
    let dismiss = match read_optional_string(&interaction, "dismiss")?
        .as_deref()
        .unwrap_or(if kind == SurfaceKind::Window {
            "none"
        } else {
            "tapOutside"
        }) {
        "tapOutside" => lxapp::lingxia_surface::FloatDismiss::TapOutside,
        "none" => lxapp::lingxia_surface::FloatDismiss::Manual,
        other => {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("unsupported interaction.dismiss: {other}"),
            ));
        }
    };
    Ok(Some(lxapp::lingxia_surface::SurfaceInteraction {
        close_button,
        dismiss,
        modal,
    }))
}

fn parse_surface_target(lxapp: &LxApp, obj: &JSObject) -> JSResult<PageSurfaceTarget> {
    let page = read_optional_string(obj, "page")?;
    let path = read_optional_string(obj, "path")?;
    let url = read_optional_string(obj, "url")?;

    match (page, path, url) {
        (Some(page), None, None) => {
            let page = page.trim();
            if page.is_empty() || is_http_url(page) {
                return Err(invalid_surface_target(
                    "page must be a non-empty local page name",
                ));
            }
            Ok(PageSurfaceTarget::Page(PageTarget::Name(page.to_string())))
        }
        (None, Some(path), None) => {
            let path = path.trim();
            if path.is_empty() || is_http_url(path) {
                return Err(invalid_surface_target(
                    "path must be a non-empty local page path",
                ));
            }
            Ok(PageSurfaceTarget::Page(PageTarget::Path(path.to_string())))
        }
        (None, None, Some(url)) => {
            if get_property(obj, "query").is_some() {
                return Err(invalid_surface_target(
                    "query is not supported when opening a url surface",
                ));
            }
            let url = validate_url_target(lxapp, &url)?;
            Ok(PageSurfaceTarget::Url(url))
        }
        _ => Err(invalid_surface_target(
            "pass exactly one of page, path, or url",
        )),
    }
}

fn parse_query(obj: &JSObject) -> JSResult<Option<PageQueryInput>> {
    let Some(query) = get_property(obj, "query") else {
        return Ok(None);
    };
    let Some(query_obj) = query.into_object() else {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "query must be an object",
        ));
    };

    let json: Value = serde_json::from_str(&query_obj.to_json_string()?).map_err(|err| {
        surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("query must be JSON serializable: {err}"),
        )
    })?;
    let query = lxapp::append_page_query(String::new(), &json)
        .map_err(|err| surface_error(SurfaceErrorCode::InvalidArg, err))?;
    Ok(Some(PageQueryInput::Raw(query)))
}

fn parse_surface_kind(obj: &JSObject) -> JSResult<SurfaceKind> {
    let raw = get_property(obj, "kind")
        .ok_or_else(|| surface_error(SurfaceErrorCode::InvalidArg, "surface options require kind"))?
        .to_rust::<String>()
        .map_err(|_| surface_error(SurfaceErrorCode::InvalidArg, "kind must be a string"))?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "overlay" => Ok(SurfaceKind::Overlay),
        "window" => Ok(SurfaceKind::Window),
        _ => Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("unsupported surface kind: {raw}; supported kinds are overlay and window"),
        )),
    }
}

/// A float's `position`; `start` and `end` take a side by the display language's direction.
pub(crate) fn parse_position(obj: &JSObject, kind: SurfaceKind) -> JSResult<SurfacePosition> {
    let Some(value) = get_property(obj, "position") else {
        return Ok(SurfacePosition::Center);
    };
    if kind == SurfaceKind::Window {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "position is only supported for overlay surfaces",
        ));
    }
    let raw = value
        .to_rust::<String>()
        .map_err(|_| surface_error(SurfaceErrorCode::InvalidArg, "position must be a string"))?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "center" => Ok(SurfacePosition::Center),
        "bottom" => Ok(SurfacePosition::Bottom),
        "top" => Ok(SurfacePosition::Top),
        side @ ("start" | "end") => Ok(if inline_side(side == "end") == "right" {
            SurfacePosition::Right
        } else {
            SurfacePosition::Left
        }),
        _ => Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("unsupported position: {raw}"),
        )),
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn parse_size(
    obj: &JSObject,
    kind: SurfaceKind,
) -> JSResult<(Option<f64>, Option<f64>, Option<f64>, Option<f64>)> {
    let Some(size) = get_property(obj, "size") else {
        return Ok((None, None, None, None));
    };
    let Some(size_obj) = size.into_object() else {
        return Err(surface_error(
            SurfaceErrorCode::InvalidArg,
            "size must be an object",
        ));
    };
    let allow_percentage = kind == SurfaceKind::Overlay;
    let (width, width_ratio) = parse_size_value(&size_obj, "width", allow_percentage)?;
    let (height, height_ratio) = parse_size_value(&size_obj, "height", allow_percentage)?;
    Ok((width, height, width_ratio, height_ratio))
}

fn parse_size_value(
    obj: &JSObject,
    field: &str,
    allow_percentage: bool,
) -> JSResult<(Option<f64>, Option<f64>)> {
    let Some(value) = get_property(obj, field) else {
        return Ok((None, None));
    };
    if value.is_number() {
        let number = value.to_rust::<f64>().map_err(|_| {
            surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("size.{field} must be a positive number or percentage"),
            )
        })?;
        if !number.is_finite() || number <= 0.0 {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("size.{field} must be positive"),
            ));
        }
        return Ok((Some(number), None));
    }
    if value.is_string() {
        let raw = value.to_rust::<String>().map_err(|_| {
            surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("size.{field} must be a positive number or percentage"),
            )
        })?;
        if !allow_percentage {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("size.{field} percentage is only supported for overlay surfaces"),
            ));
        }
        let Some(percent) = raw.trim().strip_suffix('%') else {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("size.{field} string must be a percentage"),
            ));
        };
        let ratio = percent.trim().parse::<f64>().map_err(|_| {
            surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("size.{field} percentage is invalid"),
            )
        })? / 100.0;
        if !ratio.is_finite() || ratio <= 0.0 || ratio > 1.0 {
            return Err(surface_error(
                SurfaceErrorCode::InvalidArg,
                format!("size.{field} percentage must be > 0% and <= 100%"),
            ));
        }
        return Ok((None, Some(ratio)));
    }

    Err(surface_error(
        SurfaceErrorCode::InvalidArg,
        format!("size.{field} must be a positive number or percentage"),
    ))
}

fn read_optional_string(obj: &JSObject, field: &str) -> JSResult<Option<String>> {
    let Some(value) = get_property(obj, field) else {
        return Ok(None);
    };
    if !value.is_string() {
        return Err(invalid_surface_target(format!("{field} must be a string")));
    }
    value
        .to_rust::<String>()
        .map(Some)
        .map_err(|_| invalid_surface_target(format!("{field} must be a string")))
}

fn read_optional_bool(obj: &JSObject, field: &str) -> JSResult<Option<bool>> {
    let Some(value) = get_property(obj, field) else {
        return Ok(None);
    };
    value.to_rust::<bool>().map(Some).map_err(|_| {
        surface_error(
            SurfaceErrorCode::InvalidArg,
            format!("interaction.{field} must be a boolean"),
        )
    })
}

fn invalid_surface_target(detail: impl AsRef<str>) -> rong::RongJSError {
    surface_error(SurfaceErrorCode::InvalidArg, detail.as_ref())
}

fn validate_url_target(lxapp: &LxApp, raw: &str) -> JSResult<String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err(invalid_surface_target("url must be non-empty"));
    }
    if url
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"))
    {
        let path = file_url_path(url)?;
        lxapp.resolve_accessible_path(&path).map_err(|_| {
            surface_error(
                SurfaceErrorCode::Denied,
                "file URL is outside this lxapp's host-authorized paths",
            )
        })?;
        return Ok(url.to_string());
    }
    let Some((scheme, host)) = split_url_scheme_host(url) else {
        return Err(invalid_surface_target(
            "url must be an absolute https or file URL",
        ));
    };
    if !surface_network_scheme_allowed(&scheme) {
        return Err(invalid_surface_target(
            "url must use https or an authorized file URL",
        ));
    }
    if !lxapp.is_domain_allowed(host) {
        return Err(surface_error(
            SurfaceErrorCode::Denied,
            format!("domain '{host}' is not allowed by lxapp security policy"),
        ));
    }
    Ok(url.to_string())
}

fn surface_network_scheme_allowed(scheme: &str) -> bool {
    scheme == "https"
}

/// External hand-off is intentionally narrower than “any syntactically valid
/// scheme”. This host allowlist prevents an lxapp from invoking arbitrary OS
/// protocol handlers. HTTPS keeps the lxapp domain policy; mail and telephone
/// links are explicit, non-browser system intents.
fn validate_external_url(lxapp: &LxApp, raw: &str) -> JSResult<String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err(invalid_surface_target("openExternal requires a url"));
    }
    let scheme = url
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .filter(|scheme| valid_url_scheme(scheme))
        .ok_or_else(|| invalid_surface_target("openExternal requires an absolute URL"))?;
    if !external_scheme_allowed(&scheme) {
        return Err(surface_error(
            SurfaceErrorCode::Denied,
            format!("URL scheme '{scheme}' is not allowed for external hand-off"),
        ));
    }
    match scheme.as_str() {
        "https" => validate_url_target(lxapp, url),
        "mailto" | "tel" => Ok(url.to_string()),
        _ => unreachable!("allowlist checked above"),
    }
}

fn external_scheme_allowed(scheme: &str) -> bool {
    matches!(scheme, "https" | "mailto" | "tel")
}

fn valid_url_scheme(scheme: &str) -> bool {
    let mut chars = scheme.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

fn file_url_path(url: &str) -> JSResult<String> {
    let Some((scheme, rest)) = url.split_once(':') else {
        return Err(invalid_surface_target("invalid file URL"));
    };
    if !scheme.eq_ignore_ascii_case("file") || !rest.starts_with("//") {
        return Err(invalid_surface_target("file URL must use file://"));
    }
    let rest = &rest[2..];
    let (authority, encoded_path) = if rest.starts_with('/') {
        ("", rest)
    } else {
        rest.split_once('/')
            .map(|(authority, _)| (authority, &rest[authority.len()..]))
            .ok_or_else(|| invalid_surface_target("file URL must contain an absolute path"))?
    };
    if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
        return Err(surface_error(
            SurfaceErrorCode::Denied,
            "remote file URL authorities are not allowed",
        ));
    }
    if encoded_path.contains(['?', '#']) {
        return Err(invalid_surface_target(
            "file URL query and fragment components are not supported",
        ));
    }
    let decoded = urlencoding::decode(encoded_path)
        .map_err(|_| invalid_surface_target("file URL contains invalid percent encoding"))?
        .into_owned();
    #[cfg(target_os = "windows")]
    let decoded = decoded
        .strip_prefix('/')
        .filter(|path| path.as_bytes().get(1) == Some(&b':'))
        .unwrap_or(&decoded)
        .to_string();
    if decoded.is_empty() || !std::path::Path::new(&decoded).is_absolute() {
        return Err(invalid_surface_target("file URL path must be absolute"));
    }
    Ok(decoded)
}

fn get_property(obj: &JSObject, field: &str) -> Option<JSValue> {
    obj.get::<_, JSValue>(field)
        .ok()
        .filter(|value| !value.is_undefined() && !value.is_null())
}

/// A close reason in the words lxapp code reads: the host and shell say `programmatic` for a
/// close by code, `owner_closed` for one by the opener and `app_closed` for the app's.
fn normalize_close_reason(surface_id: &str, reason: Option<&str>) -> String {
    match reason.map(str::trim).filter(|value| !value.is_empty()) {
        Some("user") => "user".to_string(),
        Some("api") | Some("programmatic") => "api".to_string(),
        Some("opener") | Some("owner_closed") => "opener".to_string(),
        Some("appClosed") | Some("app_closed") => "appClosed".to_string(),
        Some("reclaimed") => "reclaimed".to_string(),
        Some("replaced") => "replaced".to_string(),
        Some("failed") | Some("surface_failed") => "failed".to_string(),
        Some("unknown") => "unknown".to_string(),
        Some(raw) => {
            log::warn!(
                "unknown surface close reason: surface_id={}, reason={}",
                surface_id,
                raw
            );
            "unknown".to_string()
        }
        None => "unknown".to_string(),
    }
}

fn surface_role_label(role: lingxia_surface::Role) -> &'static str {
    use lingxia_surface::Role;
    match role {
        Role::Main => "main",
        Role::Aside => "aside",
        Role::Float => "float",
    }
}

/// Why a surface operation was refused: each has its own `error.code` and `reason` pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SurfaceErrorCode {
    UnsupportedPlacement,
    Denied,
    NotDeclared,
    InvalidArg,
    AlreadyOpenOtherRole,
    RoleLocked,
    Closed,
    /// The lxapp that asks is not open.
    AppClosed,
    /// Another open or move of the same app is in flight.
    Busy,
    Failed,
}

impl SurfaceErrorCode {
    /// The `reason` beside a code that does not say it alone.
    const fn reason(self) -> Option<&'static str> {
        match self {
            Self::UnsupportedPlacement => Some("placementUnsupported"),
            Self::AlreadyOpenOtherRole => Some("appOpenInOtherRole"),
            Self::RoleLocked => Some("rootSurfaceLocked"),
            Self::Closed => Some("surfaceClosed"),
            Self::AppClosed => Some("appClosed"),
            _ => None,
        }
    }

    const fn host_code(self) -> &'static str {
        match self {
            Self::UnsupportedPlacement => rong::error::E_NOT_SUPPORTED,
            Self::Denied => rong::error::E_PERMISSION_DENIED,
            Self::NotDeclared => rong::error::E_NOT_FOUND,
            Self::InvalidArg => rong::error::E_INVALID_ARG,
            Self::AlreadyOpenOtherRole
            | Self::RoleLocked
            | Self::Closed
            | Self::AppClosed
            | Self::Busy => rong::error::E_INVALID_STATE,
            Self::Failed => rong::error::E_INTERNAL,
        }
    }
}

fn surface_error(code: SurfaceErrorCode, detail: impl std::fmt::Display) -> rong::RongJSError {
    let error = HostError::new(code.host_code(), detail.to_string());
    match code.reason() {
        Some(reason) => error.with_reason(reason),
        None => error,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rong::{JSEngine, RongJS};

    /// Handlers that keep their own unsubscribe, through the listener props and the class method.
    const SUBSCRIBE: &str = "(surface, method) => {
        const offClose = surface.onClose(() => offClose());
        const offShow = surface.onShow(() => offShow());
        const offMethod = method.call(surface, () => offMethod());
    }";

    /// A surface over a fresh port pair, its own port holding one tracked message, with its
    /// listeners, pending controls and self-unsubscribing handlers attached.
    fn surface_with_a_message(
        ctx: &JSContext,
        drops: &std::rc::Rc<std::cell::Cell<usize>>,
    ) -> JSObject {
        let (port, other) = crate::message_port::pair(ctx, "test").unwrap();
        let message = crate::gc_probe::tracked(ctx, drops);
        crate::message_port::emit_message(&other, message.into_js_value()).unwrap();
        let surface = Class::lookup::<JSSurface>(ctx)
            .unwrap()
            .instance(JSSurface {
                id: RefCell::default(),
                message_port: Held::unowned(ctx, port),
                event_emitter: EventEmitter::default(),
                peer: RefCell::new(None),
                visible: Cell::new(true),
                alive: Cell::new(true),
                api: Cell::new(super::PAGE_API),
            });
        attach_surface_listeners(ctx, &surface).unwrap();
        attach_pending_controls(ctx, &surface, Rc::new(OpenGate::new())).unwrap();
        let subscribe: JSFunc = ctx.global().get("__subscribe").unwrap();
        let method = JSFunc::new(ctx, |this: This<JSObject>, handler: JSFunc| {
            JSSurface::on_close(this, handler, Optional(None))
        })
        .unwrap();
        subscribe
            .call::<_, ()>(None, (surface.clone(), method))
            .unwrap();
        surface
    }

    /// Two surfaces linked as opener and page, each port holding a tracked message.
    fn linked(ctx: &JSContext, drops: &std::rc::Rc<std::cell::Cell<usize>>) -> JSObject {
        let opener = surface_with_a_message(ctx, drops);
        let page = surface_with_a_message(ctx, drops);
        *opener.borrow::<JSSurface>().unwrap().peer.borrow_mut() =
            Some(Held::new(&opener, page.clone()).unwrap());
        *page.borrow::<JSSurface>().unwrap().peer.borrow_mut() =
            Some(Held::new(&page, opener.clone()).unwrap());
        opener
    }

    /// Out of line, so no stack slot of the test keeps a surface: JavaScriptCore scans the stack.
    #[inline(never)]
    fn churn_and_keep(
        ctx: &JSContext,
        released: &std::rc::Rc<std::cell::Cell<usize>>,
        kept: &std::rc::Rc<std::cell::Cell<usize>>,
    ) {
        for _ in 0..50 {
            linked(ctx, released);
        }
        ctx.global().set("__kept", linked(ctx, kept)).unwrap();
    }

    #[inline(never)]
    fn the_kept_peer_and_its_port_live(ctx: &JSContext) -> bool {
        let opener: JSObject = ctx.global().get("__kept").unwrap();
        let peer = opener.borrow::<JSSurface>().unwrap().peer(ctx).unwrap();
        peer.is_some_and(|peer| peer.borrow::<JSSurface>().unwrap().port(ctx).is_ok())
    }

    /// A surface's port and peer live exactly as long as the surface: linked surfaces nothing
    /// reaches go with their ports' messages, their own methods and handlers notwithstanding, while a reachable opener keeps its peer, reachable
    /// only through it, with the peer's port and message, through the same collections.
    #[test]
    fn a_surface_holds_its_port_and_peer_while_it_lives() {
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        crate::message_port::init(&ctx).unwrap();
        ctx.register_hidden_class::<JSSurface>().unwrap();
        let subscribe: JSFunc = ctx.eval(rong::Source::from_bytes(SUBSCRIBE)).unwrap();
        ctx.global().set("__subscribe", subscribe).unwrap();
        let released = std::rc::Rc::new(std::cell::Cell::new(0));
        let kept = std::rc::Rc::new(std::cell::Cell::new(0));
        churn_and_keep(&ctx, &released, &kept);
        crate::gc_probe::collect_until(&runtime, "releasing linked surfaces' messages", || {
            released.get() >= 80
        });
        assert_eq!(kept.get(), 0, "a reachable surface lost a held value");
        assert!(the_kept_peer_and_its_port_live(&ctx));
    }

    #[test]
    fn code_and_reason_tell_every_surface_refusal_apart() {
        let codes = [
            SurfaceErrorCode::UnsupportedPlacement,
            SurfaceErrorCode::Denied,
            SurfaceErrorCode::NotDeclared,
            SurfaceErrorCode::InvalidArg,
            SurfaceErrorCode::AlreadyOpenOtherRole,
            SurfaceErrorCode::RoleLocked,
            SurfaceErrorCode::Closed,
            SurfaceErrorCode::AppClosed,
            SurfaceErrorCode::Busy,
            SurfaceErrorCode::Failed,
        ];
        let pairs: std::collections::HashSet<_> = codes
            .iter()
            .map(|code| (code.host_code(), code.reason()))
            .collect();
        assert_eq!(pairs.len(), codes.len());
        for code in codes {
            assert!(lingxia_error::code::ALL.contains(&code.host_code()));
        }
    }

    #[test]
    fn an_open_failure_keeps_its_category() {
        assert_eq!(
            surface_code_for(&lingxia_error::Error::not_supported("no aside here")),
            SurfaceErrorCode::UnsupportedPlacement
        );
        assert_eq!(
            surface_code_for(&lingxia_error::Error::invalid_arg("bad page")),
            SurfaceErrorCode::InvalidArg
        );
        assert_eq!(
            surface_code_for(
                &lingxia_error::Error::invalid_state("root").with_reason("rootSurfaceLocked")
            ),
            SurfaceErrorCode::RoleLocked
        );
        assert_eq!(
            surface_code_for(
                &lingxia_error::Error::invalid_state("closed").with_reason("appClosed")
            ),
            SurfaceErrorCode::AppClosed
        );
        assert_eq!(
            surface_code_for(&lingxia_error::Error::internal("boom")),
            SurfaceErrorCode::Failed
        );
        assert_eq!(
            surface_code_for(&lingxia_error::Error::not_found("app")),
            SurfaceErrorCode::NotDeclared
        );
    }

    #[test]
    fn surface_urls_reject_plain_http() {
        assert!(surface_network_scheme_allowed("https"));
        assert!(!surface_network_scheme_allowed("http"));
    }

    #[test]
    fn external_scheme_allowlist_is_explicit() {
        for allowed in ["https", "mailto", "tel"] {
            assert!(external_scheme_allowed(allowed));
        }
        assert!(!external_scheme_allowed("http"));
        assert!(!external_scheme_allowed("custom+handler"));
    }

    #[test]
    fn file_url_requires_local_absolute_path() {
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            file_url_path("file:///tmp/report.pdf").unwrap(),
            "/tmp/report.pdf"
        );
        #[cfg(target_os = "windows")]
        assert_eq!(
            file_url_path("file:///C:/Temp/report.pdf").unwrap(),
            "C:/Temp/report.pdf"
        );
        assert!(file_url_path("file://server/share/report.pdf").is_err());
        assert!(file_url_path("file://relative").is_err());
        assert!(file_url_path("file:///tmp/report.pdf#fragment").is_err());
    }

    #[test]
    fn an_app_handle_follows_its_session_across_a_role_change() {
        use lxapp::LxAppOpenRegion::{Aside, Main};

        assert_eq!(lxapp_handle_live_region(7, Some(Main), Some(7)), Some(Main));
        // The user dragged the app from main into the side panel: same session.
        assert_eq!(
            lxapp_handle_live_region(7, Some(Aside), Some(7)),
            Some(Aside)
        );
        // Closed, or reopened as a new session: the old handle is done.
        assert_eq!(lxapp_handle_live_region(7, None, Some(7)), None);
        assert_eq!(lxapp_handle_live_region(7, Some(Main), Some(8)), None);
        assert_eq!(lxapp_handle_live_region(7, Some(Main), None), None);
    }

    #[test]
    fn open_app_keeps_or_migrates_the_live_role_and_still_delivers_the_reopen() {
        use lxapp::LxAppOpenRegion::{Aside, Main};

        let fresh = AppOpenPlan::new(None, None);
        assert_eq!(
            (fresh.region, fresh.reuses_live_app, fresh.migrates),
            (Main, false, false)
        );
        let fresh_aside = AppOpenPlan::new(None, Some(Aside));
        assert_eq!(fresh_aside.region, Aside);
        assert!(!fresh_aside.reuses_live_app);

        let kept = AppOpenPlan::new(Some(Aside), None);
        assert_eq!(
            (kept.region, kept.reuses_live_app, kept.migrates),
            (Aside, true, false)
        );

        // A different `placement` moves the same app and is still a reuse, so the
        // call's page and query reach its Logic as App onShow.
        let moved = AppOpenPlan::new(Some(Aside), Some(Main));
        assert_eq!(
            (moved.region, moved.reuses_live_app, moved.migrates),
            (Main, true, true)
        );
        let demoted = AppOpenPlan::new(Some(Main), Some(Aside));
        assert_eq!(
            (demoted.region, demoted.reuses_live_app, demoted.migrates),
            (Aside, true, true)
        );
    }

    #[test]
    fn declared_surface_orchestration_overrides_are_explicit() {
        assert!(!has_declared_surface_orchestration_override(
            None, None, None
        ));
        assert!(has_declared_surface_orchestration_override(
            Some("project-a"),
            None,
            None
        ));
        assert!(has_declared_surface_orchestration_override(
            None,
            Some(lingxia_surface::Role::Main),
            None
        ));
        assert!(has_declared_surface_orchestration_override(
            None,
            None,
            Some("right")
        ));
    }

    /// A surface that closes while its open settles, as a sheet whose opener leaves during its
    /// rise, ends the handle with the reason it closed for.
    #[test]
    fn a_handle_bound_after_its_surface_closed_keeps_the_close_reason() {
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        crate::message_port::init(&ctx).unwrap();
        ctx.register_hidden_class::<JSSurface>().unwrap();
        let subscribe: JSFunc = ctx.eval(rong::Source::from_bytes(SUBSCRIBE)).unwrap();
        ctx.global().set("__subscribe", subscribe).unwrap();
        let drops = std::rc::Rc::new(std::cell::Cell::new(0));
        let backing = surface_with_a_message(&ctx, &drops);
        emit_close(
            &backing,
            &JSSurfaceClosed {
                reason: "opener".to_string(),
            },
        )
        .unwrap();
        ctx.global().set("__backing", backing).unwrap();
        let opened: Promise = ctx
            .eval(rong::Source::from_bytes("Promise.resolve(__backing)"))
            .unwrap();
        let handle = surface_handle::opening(
            &ctx,
            surface_handle::Spec::new("app", "sheet", SHEET_API),
            opened,
        )
        .unwrap();
        ctx.global().set("__handle", handle).unwrap();
        ctx.eval::<()>(rong::Source::from_bytes(
            "__handle.closed.then((event) => { globalThis.__reason = event.reason; })",
        ))
        .unwrap();
        for _ in 0..8 {
            runtime.run_pending_jobs();
        }
        let reason: String = ctx
            .eval(rong::Source::from_bytes("String(globalThis.__reason)"))
            .unwrap();
        assert_eq!(reason, "opener");
    }

    #[test]
    fn external_close_notifies_every_retained_managed_handle_once() {
        let surface_id = "test:managed-handle-external-close";
        let (first_tx, mut first_rx) = oneshot::channel();
        let (second_tx, mut second_rx) = oneshot::channel();
        register_closed_sender(surface_id.to_string(), first_tx);
        register_closed_sender(surface_id.to_string(), second_tx);

        assert!(notify_surface_closed(surface_id, "user"));
        for receiver in [&mut first_rx, &mut second_rx] {
            let event = receiver
                .try_recv()
                .expect("close sender must stay connected")
                .expect("close event must be delivered");
            assert_eq!(event.reason, "user");
        }
        assert!(!notify_surface_closed(surface_id, "user"));
    }

    #[test]
    fn managed_handle_cache_shutdown_removes_only_its_context() {
        let key = |app_id: &str, session_id: u64, surface_id: &str| ManagedHandleKey {
            app_id: app_id.to_string(),
            session_id,
            surface_id: surface_id.to_string(),
        };
        let current = key("home", 7, "terminal:a");
        let sibling = key("home", 7, "terminal:b");
        let restarted = key("home", 8, "terminal:a");
        let other_app = key("chat", 2, "chat");
        let mut cache = HashMap::from([
            (current.clone(), ()),
            (sibling.clone(), ()),
            (restarted.clone(), ()),
            (other_app.clone(), ()),
        ]);

        remove_managed_handles_for_session(&mut cache, "home", 7);

        assert!(!cache.contains_key(&current));
        assert!(!cache.contains_key(&sibling));
        assert!(cache.contains_key(&restarted));
        assert!(cache.contains_key(&other_app));
    }

    #[test]
    fn active_main_transition_notifies_previous_and_current_handles() {
        use futures::FutureExt;

        let previous = "test:managed-main-previous";
        let current = "test:managed-main-current";
        let (previous_tx, mut previous_rx) = mpsc::unbounded();
        let (current_tx, mut current_rx) = mpsc::unbounded();
        register_visibility_sender(previous.to_string(), true, previous_tx);
        register_visibility_sender(current.to_string(), false, current_tx);

        assert!(notify_active_main_changed(Some(previous), Some(current)));
        assert_eq!(previous_rx.next().now_or_never().flatten(), Some(false));
        assert_eq!(current_rx.next().now_or_never().flatten(), Some(true));

        let _ = notify_surface_closed(previous, "user");
        let _ = notify_surface_closed(current, "user");
    }

    #[test]
    fn visibility_publication_skips_an_already_observed_state() {
        use futures::FutureExt;

        let surface_id = "test:managed-visibility-dedup";
        let (tx, mut rx) = mpsc::unbounded();
        register_visibility_sender(surface_id.to_string(), true, tx);

        assert!(!notify_surface_visibility(surface_id, true));
        assert_eq!(rx.next().now_or_never(), None);

        assert!(notify_surface_visibility(surface_id, false));
        assert_eq!(rx.next().now_or_never().flatten(), Some(false));

        record_surface_visibility(surface_id, true);
        assert!(!notify_surface_visibility(surface_id, true));
        assert_eq!(rx.next().now_or_never(), None);

        let _ = notify_surface_closed(surface_id, "user");
    }
}
