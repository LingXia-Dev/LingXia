//! `lx.shell.sidebarActions` — app-declared host-shell entries (Control app only).

use crate::authorization::{self, LogicRoute};
use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};
use lingxia_shell::{
    ShellError, ShellSidebarAction, ShellSidebarActionUpdate, SidebarActionCollection,
    SidebarActionPlacement,
};
use lxapp::app_display::{self, AppDisplayPatch, FieldPatch};
use lxapp::{register_app_handler, unregister_app_handler};
use rong::{
    IntoJSObject, JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue, Promise,
};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct SidebarActionHandlerRegistry {
    state: RefCell<SidebarActionHandlerGeneration>,
}

#[derive(Default)]
struct SidebarActionHandlerGeneration {
    generation: u64,
    handlers: HashMap<String, JSFunc>,
}

impl JSContextService for SidebarActionHandlerRegistry {
    fn on_shutdown(&self) {
        let state = self.state.borrow();
        if state.handlers.is_empty() && state.generation == 0 {
            return;
        }
        let Ok(manager) = lingxia_shell::manager() else {
            return;
        };
        let previous = manager.snapshot().sidebar_actions;
        if previous.generation() != state.generation {
            return;
        }
        let mut next = previous.clone();
        next.clear();
        if manager
            .commit_sidebar_actions(previous.generation(), next.clone())
            .is_ok()
            && lingxia_shell::apply_current_sidebar_actions().is_err()
        {
            let _ = manager.commit_sidebar_actions(next.generation(), previous);
            let _ = lingxia_shell::apply_current_sidebar_actions();
        }
    }
}

fn handler_registry(ctx: &JSContext) -> &SidebarActionHandlerRegistry {
    if ctx.get_service::<SidebarActionHandlerRegistry>().is_none() {
        ctx.set_service(SidebarActionHandlerRegistry::default());
    }
    ctx.get_service::<SidebarActionHandlerRegistry>()
        .expect("sidebar action handler registry was inserted above")
}

/// The host shell around the content — its sidebar shortcuts and chrome.
fn shell_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let lx = ctx.global().get::<_, JSObject>("lx")?;
    match lx.get::<_, JSObject>("shell") {
        Ok(obj) => Ok(obj),
        Err(_) => {
            let obj = JSObject::new(ctx);
            lx.set("shell", obj.clone())?;
            Ok(obj)
        }
    }
}

fn sidebar_actions_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let shell = shell_namespace(ctx)?;
    match shell.get::<_, JSObject>("sidebarActions") {
        Ok(obj) => Ok(obj),
        Err(_) => {
            let obj = JSObject::new(ctx);
            shell.set("sidebarActions", obj.clone())?;
            Ok(obj)
        }
    }
}

fn sidebar_action_event(generation: u64, id: &str) -> String {
    format!("lx.shell.sidebarActions:{generation}:{id}")
}

struct ParsedSidebarAction {
    item: ShellSidebarAction,
    handler: JSFunc,
}

fn has_property(item: &JSObject, field: &str) -> bool {
    item.get::<_, JSValue>(field)
        .ok()
        .is_some_and(|value| !value.is_undefined() && !value.is_null())
}

fn required_string(item: &JSObject, field: &'static str) -> JSResult<String> {
    let value = item.get::<_, String>(field).map_err(|_| {
        rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("shell sidebar action {field} must be a string"),
        )
    })?;
    let value = value.trim();
    if value.is_empty() {
        return Err(rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("shell sidebar action {field} must not be empty"),
        )
        .into());
    }
    Ok(value.to_string())
}

fn reject_unknown_keys(item: &JSObject, allowed: &[&str]) -> JSResult<()> {
    for key in item.keys_as::<String>()? {
        if !allowed.contains(&key.as_str()) {
            return Err(rong::HostError::new(
                rong::error::E_INVALID_ARG,
                format!("unknown shell sidebar action field '{key}'"),
            )
            .into());
        }
    }
    Ok(())
}

fn optional_string(item: &JSObject, field: &'static str) -> JSResult<Option<String>> {
    has_property(item, field)
        .then(|| required_string(item, field))
        .transpose()
}

/// A missing or empty `value` means "no value", so absent, `undefined`,
/// `null`, and `''` are all `None`.
fn optional_value(item: &JSObject) -> JSResult<Option<String>> {
    if !has_property(item, "value") {
        return Ok(None);
    }
    item.get::<_, String>("value")
        .map(|value| Some(value.trim().to_string()).filter(|value| !value.is_empty()))
        .map_err(|_| {
            rong::HostError::new(
                rong::error::E_INVALID_ARG,
                "shell sidebar action value must be a string",
            )
            .into()
        })
}

/// An update sets every key it carries. `{ value: brand?.name }` must clear the
/// value when `brand` is missing, so presence is the own key, not whether its
/// value is defined.
fn value_patch(patch: &JSObject) -> JSResult<Option<Option<String>>> {
    let present = patch.keys_as::<String>()?.iter().any(|key| key == "value");
    present.then(|| optional_value(patch)).transpose()
}

fn optional_bool(item: &JSObject, field: &'static str) -> JSResult<Option<bool>> {
    if !has_property(item, field) {
        return Ok(None);
    }
    item.get::<_, bool>(field).map(Some).map_err(|_| {
        rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("shell sidebar action {field} must be a boolean"),
        )
        .into()
    })
}

fn parse_sidebar_action(item: &JSObject) -> JSResult<ParsedSidebarAction> {
    reject_unknown_keys(
        item,
        &[
            "id",
            "placement",
            "label",
            "icon",
            "value",
            "disabled",
            "onSelect",
        ],
    )?;
    let id = required_string(item, "id")?;
    let placement = match required_string(item, "placement")?.as_str() {
        "header" => SidebarActionPlacement::Header,
        "footer" => SidebarActionPlacement::Footer,
        value => {
            return Err(rong::HostError::new(
                rong::error::E_INVALID_ARG,
                format!("unknown shell sidebar action placement '{value}'"),
            )
            .into());
        }
    };
    let label = required_string(item, "label")?;
    let icon = required_string(item, "icon")?;
    let value = optional_value(item)?;
    let disabled = optional_bool(item, "disabled")?.unwrap_or(false);
    let handler = item.get::<_, JSFunc>("onSelect").map_err(|_| {
        rong::HostError::new(
            rong::error::E_INVALID_ARG,
            "shell sidebar action onSelect must be a function",
        )
    })?;

    let item = ShellSidebarAction {
        id,
        placement,
        label,
        icon,
        value,
        disabled,
    }
    .validate()
    .map_err(shell_error)?;
    Ok(ParsedSidebarAction { item, handler })
}

/// Replace every desktop sidebar action at once; `[]` clears them. A refused
/// list leaves the previous one showing. The shell runs each action's callback
/// and infers nothing else. Control app only; call it on every Logic launch,
/// since the list does not outlive the process.
///
/// @example
/// ```ts
/// await lx.shell.sidebarActions.replace([
///   { id: 'new', placement: 'header', icon: 'public/plus.svg', label: 'New', onSelect: () => createDraft() },
/// ]);
/// ```
///
/// @throws {E_INVALID_ARG} A duplicate or empty id, more than two header actions, or more than two footer values.
fn sidebar_actions_replace(ctx: JSContext, items: JSValue) -> JSResult<Promise> {
    let result = replace_now(&ctx, items);
    settled(&ctx, result)
}

fn replace_now(ctx: &JSContext, items: JSValue) -> JSResult<()> {
    let (_, items) =
        authorization::require_before_decode(ctx, LogicRoute::ShellSidebarReplace, || {
            items
                .to_rust::<Vec<JSObject>>()
                .map_err(|error| error.at_argument(1))
        })?;
    let parsed = items
        .iter()
        .map(parse_sidebar_action)
        .collect::<JSResult<Vec<_>>>()?;
    let next_items = parsed.iter().map(|item| item.item.clone()).collect();
    let next_handlers = parsed
        .into_iter()
        .map(|item| (item.item.id, item.handler))
        .collect();
    commit_generation(ctx, |next| next.replace(next_items), next_handlers)
}

/// Change one action's icon, label, value or disabled state at once; its
/// callback and placement stay. A present `value` of `undefined`, `null` or `''`
/// clears it. Control app only.
///
/// @throws {E_INVALID_ARG} An empty patch or an unknown field.
/// @throws {E_NOT_FOUND} No action with this `id`.
fn sidebar_actions_update(ctx: JSContext, id: JSValue, patch: JSValue) -> JSResult<Promise> {
    let result = update_now(&ctx, id, patch);
    settled(&ctx, result)
}

fn update_now(ctx: &JSContext, id: JSValue, patch: JSValue) -> JSResult<()> {
    let (_, (id, patch)) =
        authorization::require_before_decode(ctx, LogicRoute::ShellSidebarUpdate, || {
            let id = id
                .to_rust::<String>()
                .map_err(|error| error.at_argument(1))?;
            let patch = patch.into_object().ok_or_else(|| {
                rong::HostError::new(
                    rong::error::E_INVALID_ARG,
                    "lx.shell.sidebarActions.update patch must be an object",
                )
            })?;
            Ok((id, patch))
        })?;
    reject_unknown_keys(&patch, &["label", "icon", "value", "disabled"])?;
    let patch = ShellSidebarActionUpdate {
        label: optional_string(&patch, "label")?,
        icon: optional_string(&patch, "icon")?,
        value: value_patch(&patch)?,
        disabled: optional_bool(&patch, "disabled")?,
    };
    let handlers = retained_handlers(ctx);
    commit_generation(ctx, |next| next.update(&id, patch), handlers)
}

/// Remove one action and its callback. Control app only.
///
/// @throws {E_NOT_FOUND} No action with this `id`.
fn sidebar_actions_remove(ctx: JSContext, id: JSValue) -> JSResult<Promise> {
    let result = remove_now(&ctx, id);
    settled(&ctx, result)
}

fn remove_now(ctx: &JSContext, id: JSValue) -> JSResult<()> {
    let (_, id) =
        authorization::require_before_decode(ctx, LogicRoute::ShellSidebarRemove, || {
            id.to_rust::<String>().map_err(|error| error.at_argument(1))
        })?;
    let mut handlers = retained_handlers(ctx);
    handlers.remove(id.trim());
    commit_generation(ctx, |next| next.remove(&id), handlers)
}

/// The mutation commits at call time, so calls apply in order; the promise
/// carries its outcome, and a refusal rejects instead of throwing.
fn settled(ctx: &JSContext, result: JSResult<()>) -> JSResult<Promise> {
    Promise::from_future(ctx, None, async move { result })
}

const SET_APP_DISPLAY: &str = "lx.shell.appDisplay.update";

/// Change the name and icon the host shows for the calling app. Only the
/// Control app may call this API. Resolves once stored; the host repaints only
/// when a value changed, so calling it on every launch is cheap.
///
/// @throws {E_INVALID_ARG} A patch that is not an object, or an unknown field.
/// @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
async fn set_app_display(ctx: JSContext, patch: JSValue) -> JSResult<()> {
    let (invocation, patch) =
        authorization::require_before_decode(&ctx, LogicRoute::ShellSetAppDisplay, || {
            patch.into_object().ok_or_else(|| {
                js_invalid_parameter_error(format!("{SET_APP_DISPLAY} patch must be an object"))
            })
        })?;
    let app = invocation.lxapp();
    let request = decode_app_display(&patch, &app)?;
    drop(patch);
    let appid = app.appid.clone();
    tokio::task::spawn_blocking(move || app_display::set(&appid, request))
        .await
        .map_err(|err| js_internal_error(format!("{SET_APP_DISPLAY} failed: {err}")))?
        .map_err(js_error)?;
    Ok(())
}

fn decode_app_display(patch: &JSObject, app: &lxapp::LxApp) -> JSResult<AppDisplayPatch> {
    let keys = patch.keys_as::<String>()?;
    if keys.is_empty() {
        return Err(js_invalid_parameter_error(format!(
            "{SET_APP_DISPLAY} patch must not be empty"
        )));
    }
    if let Some(key) = keys
        .iter()
        .find(|key| !matches!(key.as_str(), "name" | "icon"))
    {
        return Err(js_invalid_parameter_error(format!(
            "unknown {SET_APP_DISPLAY} field '{key}'"
        )));
    }
    let has = |field: &str| keys.iter().any(|key| key == field);
    let name = if has("name") {
        match display_field(patch, "name")? {
            None => FieldPatch::Clear,
            Some(name) => match app_display::normalize_name(&name).map_err(js_error)? {
                Some(name) => FieldPatch::Set(name),
                None => FieldPatch::Clear,
            },
        }
    } else {
        FieldPatch::Keep
    };
    let icon = if has("icon") {
        match display_field(patch, "icon")? {
            None => FieldPatch::Clear,
            Some(icon) => {
                let invalid = || {
                    js_invalid_parameter_error(format!(
                        "{SET_APP_DISPLAY} icon '{icon}' is not an accessible local file"
                    ))
                };
                if !lxapp::is_declared_icon_reference(&icon) {
                    return Err(invalid());
                }
                FieldPatch::Set(app.resolve_accessible_path(&icon).map_err(|_| invalid())?)
            }
        }
    } else {
        FieldPatch::Keep
    };
    Ok(AppDisplayPatch { name, icon })
}

/// A present key set to `undefined`, `null` or `''` clears; `{ name: brand?.name }`
/// must restore the default when `brand` is missing.
fn display_field(patch: &JSObject, field: &str) -> JSResult<Option<String>> {
    let value = patch.get::<_, JSValue>(field)?;
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let value = value.to_rust::<String>().map_err(|_| {
        js_invalid_parameter_error(format!("{SET_APP_DISPLAY} {field} must be a string"))
    })?;
    Ok(Some(value).filter(|value| !value.is_empty()))
}

fn retained_handlers(ctx: &JSContext) -> HashMap<String, JSFunc> {
    handler_registry(ctx).state.borrow().handlers.clone()
}

fn commit_generation(
    ctx: &JSContext,
    mutate: impl FnOnce(&mut SidebarActionCollection) -> Result<(), ShellError>,
    mut next_handlers: HashMap<String, JSFunc>,
) -> JSResult<()> {
    let manager = lingxia_shell::manager().map_err(shell_error)?;
    let previous = manager.snapshot().sidebar_actions;
    let mut next = previous.clone();
    mutate(&mut next).map_err(shell_error)?;
    next_handlers.retain(|id, _| next.items().iter().any(|item| item.id == *id));

    let next_generation = next.generation();
    let mut registered: Vec<String> = Vec::new();
    for (id, handler) in &next_handlers {
        let event = sidebar_action_event(next_generation, id);
        let registration =
            crate::callback::reported(ctx, "ShellSidebarAction.onSelect", handler.clone())
                .and_then(|handler| register_app_handler(ctx, &event, handler));
        if let Err(error) = registration {
            for event in registered {
                unregister_app_handler(ctx, &event, None);
            }
            return Err(error);
        }
        registered.push(event);
    }

    if let Err(error) = manager.commit_sidebar_actions(previous.generation(), next.clone()) {
        for event in registered {
            unregister_app_handler(ctx, &event, None);
        }
        return Err(shell_error(error).into());
    }
    if let Err(error) = lingxia_shell::apply_current_sidebar_actions() {
        let _ = manager.commit_sidebar_actions(next.generation(), previous.clone());
        let _ = lingxia_shell::apply_current_sidebar_actions();
        for event in registered {
            unregister_app_handler(ctx, &event, None);
        }
        return Err(shell_error(error).into());
    }

    let registry = handler_registry(ctx);
    let mut state = registry.state.borrow_mut();
    for id in state.handlers.keys() {
        unregister_app_handler(ctx, &sidebar_action_event(state.generation, id), None);
    }
    state.generation = next_generation;
    state.handlers = next_handlers;
    Ok(())
}

fn shell_error(error: ShellError) -> rong::HostError {
    let code = match &error {
        ShellError::SidebarActionNotFound { .. } => rong::error::E_NOT_FOUND,
        ShellError::Io(_)
        | ShellError::Host(_)
        | ShellError::NotInitialized
        | ShellError::ConcurrentMutation { .. }
        | ShellError::ConcurrentPinMutation => rong::error::E_INTERNAL,
        _ => rong::error::E_INVALID_ARG,
    };
    rong::HostError::new(code, error.to_string())
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    let _ = handler_registry(ctx);
    register_shell_property(ctx)?;
    register_shell_api(ctx)?;
    register_app_display_property(ctx)?;
    register_app_display_api(ctx)?;
    register_sidebar_actions_property(ctx)?;
    register_sidebar_actions_api(ctx)
}

rong::js_api! {
    fn register_shell_property(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        const shell: "ShellApi" = shell_namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_shell_api(ctx) {
        namespace ShellApi = shell_namespace(ctx)?;
        fn activate(ts_return = "void") = activate;
    }
}

rong::js_api! {
    fn register_app_display_property(ctx) {
        namespace ShellApi = shell_namespace(ctx)?;
        const appDisplay: "AppDisplayApi" = app_display_namespace(ctx)?;
    }
}

/// The name and icon the host shows for the calling app. Control app only.
fn app_display_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &shell_namespace(ctx)?, "appDisplay")
}

rong::js_api! {
    fn register_app_display_api(ctx) {
        namespace AppDisplayApi = app_display_namespace(ctx)?;
        fn get(ts_return = "Promise<AppDisplay>") = get_app_display;
        fn update(
            ts_params = "patch: AppDisplayPatch",
            ts_return = "Promise<void>"
        ) = set_app_display;
    }
}

/// What the calling app set for itself; `null` and `false` mean the host's default.
#[derive(Debug, Clone, IntoJSObject)]
struct AppDisplay {
    /// The name it set, or `null` for the default.
    #[ts_type = "string | null"]
    name: JSValue,
    /// Whether it set its own icon.
    icon: bool,
}

/// What this app set with `update`: its name, and whether it set an icon. Control app only.
///
/// @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
async fn get_app_display(ctx: JSContext) -> JSResult<AppDisplay> {
    let invocation = authorization::require(&ctx, LogicRoute::ShellAppDisplayGet)?;
    let appid = invocation.lxapp().appid.clone();
    let (name, icon) = tokio::task::spawn_blocking(move || app_display::own(&appid))
        .await
        .map_err(|err| js_internal_error(format!("lx.shell.appDisplay.get failed: {err}")))?;
    // Always present: an `Option` field would be left off instead of `null`.
    let name = match name {
        Some(name) => JSValue::from_rust(&ctx, name),
        None => JSValue::null(&ctx),
    };
    Ok(AppDisplay { name, icon })
}

/// Bring the product window forward without navigating. Control app only.
fn activate(ctx: JSContext) -> JSResult<()> {
    authorization::require(&ctx, LogicRoute::ShellActivate)?;
    lingxia_service::navigation::activate();
    Ok(())
}

rong::js_api! {
    fn register_sidebar_actions_property(ctx) {
        namespace ShellApi = shell_namespace(ctx)?;
        const sidebarActions: "ShellSidebarActionsApi" = sidebar_actions_namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_sidebar_actions_api(ctx) {
        namespace ShellSidebarActionsApi = sidebar_actions_namespace(ctx)?;
        fn replace(
            ts_params = "items: readonly ShellSidebarAction[]",
            ts_return = "Promise<void>"
        ) = sidebar_actions_replace;
        fn update(
            ts_params = "id: string, patch: ShellSidebarActionUpdate",
            ts_return = "Promise<void>"
        ) = sidebar_actions_update;
        fn remove(ts_params = "id: string", ts_return = "Promise<void>") = sidebar_actions_remove;
    }
}
