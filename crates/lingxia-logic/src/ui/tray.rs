use crate::authorization::{self, LogicRoute};
use crate::i18n::{js_error, js_invalid_parameter_error};
use lingxia_platform::traits::app_runtime::TrayMenuItem;
use lingxia_platform::traits::prelude::*;
use lxapp::{app_handler_unsub, register_app_handler, unregister_app_handler};
use rong::{FromJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, function::Optional};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

/// Number of tray menu items each app currently has registered, so a later
/// `menu.replace` can unregister the previous items' click handlers.
static MENU_COUNTS: LazyLock<Mutex<HashMap<String, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Live `lx.control.tray.onClick` subscriptions (the tray is host-global). While any
/// exist, the native tray intercepts left-clicks for JS instead of running the
/// configured surface action.
static CLICK_HANDLERS: AtomicUsize = AtomicUsize::new(0);

/// The desktop tray item this product publishes.
fn tray_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &crate::namespace::control(ctx)?, "tray")
}

/// Off the desktop a well-formed call fails here, after its arguments were checked.
fn require_tray(ctx: &JSContext) -> JSResult<()> {
    if crate::capability::exposes(ctx, "control.tray") {
        return Ok(());
    }
    Err(rong::HostError::new(
        rong::error::E_NOT_SUPPORTED,
        "this host has no tray item; check lx.supports('control.tray') first",
    )
    .into())
}

/// `lx.control.tray.update` patch; an absent key leaves that part unchanged.
#[derive(FromJSObject)]
#[ts_skip]
struct JSTrayPatch {
    icon: Option<String>,
    title: Option<JSValue>,
    visible: Option<bool>,
}

/// Change the tray item: its icon (a file in your bundle, or an `lx://` file), the text
/// beside it (the tooltip on Windows; `null` or `''` clears it), and whether it shows.
/// Resolves once the host has applied it.
///
/// @supports control.tray
/// @throws {E_INVALID_ARG} A `title` that is not a string or `null`, or an `icon` that is
/// absolute, a URL or leaves the bundle.
/// @throws {E_NOT_FOUND} An `icon` file that does not exist.
/// @throws {E_NOT_SUPPORTED} Off the desktop.
async fn update(ctx: JSContext, patch: JSTrayPatch) -> JSResult<()> {
    let lxapp = authorization::require(&ctx, LogicRoute::TrayUpdate)?.lxapp();
    let title = match patch.title {
        None => None,
        Some(value) if value.is_null() || value.is_undefined() => Some(String::new()),
        Some(value) => Some(value.to_rust::<String>().map_err(|_| {
            crate::i18n::js_invalid_parameter_error("tray title must be a string or null")
        })?),
    };
    if let Some(icon) = &patch.icon
        && !lxapp::is_declared_icon_reference(icon)
    {
        return Err(js_invalid_parameter_error(format!(
            "tray icon '{icon}' must be a bundle path or an lx:// file"
        )));
    }
    require_tray(&ctx)?;
    // The host loads a file, so the caller's bundle path is resolved here.
    let icon = match patch.icon {
        None => None,
        Some(icon) => match lxapp.resolve_accessible_path(&icon) {
            Ok(path) if path.is_file() => Some(path.to_string_lossy().into_owned()),
            _ => {
                return Err(crate::i18n::js_resource_not_found_error(format!(
                    "tray icon not found: {icon}"
                )));
            }
        },
    };
    lxapp
        .platform
        .require_desktop("tray")
        .and_then(|desktop| {
            desktop.set_tray(&lingxia_platform::traits::host::TrayPatch {
                icon,
                title,
                visible: patch.visible,
            })
        })
        .map_err(js_error)?;
    Ok(())
}

/// Run `callback` on a left-click of the tray icon. While any handler is
/// registered, the tray's declared action does not run. Returns an unsubscribe function.
///
/// @supports control.tray
/// @throws {E_NOT_SUPPORTED} Off the desktop.
fn on_click(ctx: JSContext, handler: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let lxapp = authorization::require(&ctx, LogicRoute::TrayOnClick)?.lxapp();
    let scope = ctx.clone();
    lxapp::lx::subscribe_gated(
        &scope,
        options.0,
        || require_tray(&scope),
        move || {
            let handler = crate::callback::reported(&ctx, "lx.control.tray.onClick", handler)?;
            let token = register_app_handler(&ctx, "lx.host.tray.click", handler)?;
            if CLICK_HANDLERS.fetch_add(1, Ordering::SeqCst) == 0
                && let Some(desktop) = lxapp.platform.desktop()
            {
                let _ = desktop.set_tray_click_intercept(true);
            }
            let off = app_handler_unsub(&ctx, "lx.host.tray.click", token);
            let runtime = lxapp.platform.clone();
            // Guard against a double `off()`: a second call must not decrement the count
            // again (which would underflow and break future interception).
            let unsubscribed = std::sync::atomic::AtomicBool::new(false);
            JSFunc::new(&ctx, move || {
                if unsubscribed.swap(true, Ordering::SeqCst) {
                    return;
                }
                off.unsubscribe();
                if CLICK_HANDLERS.fetch_sub(1, Ordering::SeqCst) == 1
                    && let Some(desktop) = runtime.desktop()
                {
                    let _ = desktop.set_tray_click_intercept(false);
                }
            })
        },
    )
}

/// Replace the tray's dropdown menu. A picked item runs its `onSelect`.
/// Resolves once the host has applied it; a refused item leaves the menu as it was.
///
/// @supports control.tray
/// @throws {E_INVALID_ARG} An item without a non-empty `label`, or a field of the wrong type.
/// @throws {E_NOT_SUPPORTED} Off the desktop.
async fn replace_menu(ctx: JSContext, items: Vec<JSObject>) -> JSResult<()> {
    let lxapp = authorization::require(&ctx, LogicRoute::TrayMenuReplace)?.lxapp();
    let appid = lxapp.appid.clone();

    // Validate the whole menu first: a refused item leaves the current menu in place.
    let mut specs: Vec<TrayMenuItem> = Vec::with_capacity(items.len());
    let mut handlers: Vec<(usize, JSFunc)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let field =
            |name: &str, error: rong::RongJSError| error.at_field(name).at_index(i).at_argument(1);
        if item
            .get_opt::<_, bool>("separator")
            .map_err(|error| field("separator", error))?
            .unwrap_or(false)
        {
            specs.push(TrayMenuItem::Separator);
            continue;
        }
        let label = item
            .get_opt::<_, String>("label")
            .map_err(|error| field("label", error))?
            .filter(|label| !label.trim().is_empty())
            .ok_or_else(|| {
                js_invalid_parameter_error(format!(
                    "lx.control.tray.menu.replace item {i} needs a non-empty label"
                ))
            })?;
        let disabled = item
            .get_opt::<_, bool>("disabled")
            .map_err(|error| field("disabled", error))?;
        let checked = item
            .get_opt::<_, bool>("checked")
            .map_err(|error| field("checked", error))?;
        if let Some(on_select) = item
            .get_opt::<_, JSFunc>("onSelect")
            .map_err(|error| field("onSelect", error))?
        {
            handlers.push((i, on_select));
        }
        specs.push(TrayMenuItem::Item {
            label,
            enabled: !disabled.unwrap_or(false),
            checked: checked.unwrap_or(false),
        });
    }

    require_tray(&ctx)?;

    // Drop the previous menu's per-index click handlers.
    let previous = MENU_COUNTS.lock().ok().and_then(|m| m.get(&appid).copied());
    if let Some(prev) = previous {
        for i in 0..prev {
            unregister_app_handler(&ctx, &format!("lx.host.tray.menu:{i}"), None);
        }
    }
    for (i, on_select) in handlers {
        let on_select = crate::callback::reported(&ctx, "TrayMenuItem.onSelect", on_select)?;
        register_app_handler(&ctx, &format!("lx.host.tray.menu:{i}"), on_select)?;
    }

    if let Ok(mut counts) = MENU_COUNTS.lock() {
        counts.insert(appid, items.len());
    }

    lxapp
        .platform
        .require_desktop("tray")
        .and_then(|desktop| desktop.set_tray_menu(&specs))
        .map_err(js_error)
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_tray_property(ctx)?;
    register_tray_api(ctx)?;
    register_menu_api(ctx)
}

rong::js_api! {
    fn register_tray_property(ctx) {
        namespace ControlApi = crate::namespace::control(ctx)?;
        const tray: "TrayApi" = tray_namespace(ctx)?;
    }
}

fn menu_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &tray_namespace(ctx)?, "menu")
}

rong::js_api! {
    fn register_tray_api(ctx) {
        namespace TrayApi = tray_namespace(ctx)?;
        const menu: "TrayMenuApi" = menu_namespace(ctx)?;
        fn update(ts_params = "patch: TrayPatch", ts_return = "Promise<void>") = update;
        fn onClick(
            ts_params = "callback: () => unknown, options?: SignalOptions",
            ts_return = "() => void"
        ) = on_click;
    }
}

rong::js_api! {
    fn register_menu_api(ctx) {
        namespace TrayMenuApi = menu_namespace(ctx)?;
        fn replace(
            ts_params = "items: readonly (TrayMenuItem | TrayMenuSeparator)[]",
            ts_return = "Promise<void>"
        ) = replace_menu;
    }
}
