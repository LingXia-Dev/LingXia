//! `lx.app.moreActions` — app-declared actions for the host's secondary menu.

use lxapp::{
    LXAPP_MORE_ACTION_LIMIT, LxApp, LxAppMoreAction, register_app_handler, unregister_app_handler,
};
use rong::{JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue, Promise};
use std::cell::RefCell;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct MoreActionHandlerRegistry {
    state: RefCell<MoreActionHandlerState>,
}

#[derive(Default)]
struct MoreActionHandlerState {
    appid: String,
    generation: u64,
    count: usize,
}

impl JSContextService for MoreActionHandlerRegistry {
    fn on_shutdown(&self) {
        let state = self.state.borrow();
        if state.generation == 0 || state.appid.is_empty() {
            return;
        }
        if let Some(app) = lxapp::try_get(&state.appid) {
            app.clear_more_actions_if_generation(state.generation);
        }
    }
}

fn registry(ctx: &JSContext) -> &MoreActionHandlerRegistry {
    if ctx.get_service::<MoreActionHandlerRegistry>().is_none() {
        ctx.set_service(MoreActionHandlerRegistry::default());
    }
    ctx.get_service::<MoreActionHandlerRegistry>()
        .expect("More action handler registry was inserted above")
}

fn event_name(generation: u64, index: usize) -> String {
    format!("lx.moreActions:{generation}:{index}")
}

fn required_string(item: &JSObject, field: &'static str) -> JSResult<String> {
    let value = item.get::<_, String>(field).map_err(|_| {
        rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("More action {field} must be a string"),
        )
    })?;
    let value = value.trim();
    if value.is_empty() {
        return Err(rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("More action {field} must not be empty"),
        )
        .into());
    }
    if value.chars().any(char::is_control) {
        return Err(rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("More action {field} must not contain control characters"),
        )
        .into());
    }
    Ok(value.to_string())
}

fn reject_unknown_keys(item: &JSObject) -> JSResult<()> {
    for key in item.keys_as::<String>()? {
        if !["icon", "label", "onSelect"].contains(&key.as_str()) {
            return Err(rong::HostError::new(
                rong::error::E_INVALID_ARG,
                format!("unknown More action field '{key}'"),
            )
            .into());
        }
    }
    Ok(())
}

fn validate_icon(icon: &str) -> JSResult<()> {
    let path = Path::new(icon);
    let is_lx_uri = icon.starts_with("lx://");
    if icon.chars().any(char::is_control)
        || !is_lx_uri
            && (has_uri_scheme(icon)
                || path.is_absolute()
                || path.components().any(|component| {
                    matches!(
                        component,
                        Component::ParentDir | Component::RootDir | Component::Prefix(_)
                    )
                }))
    {
        return Err(rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("More action icon '{icon}' must be an lxapp-accessible local resource path"),
        )
        .into());
    }
    Ok(())
}

fn has_uri_scheme(value: &str) -> bool {
    let Some((scheme, _)) = value.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
}

struct ParsedMoreAction {
    item: LxAppMoreAction,
    handler: JSFunc,
}

fn parse_action(app: &LxApp, item: &JSObject) -> JSResult<ParsedMoreAction> {
    reject_unknown_keys(item)?;
    let icon = required_string(item, "icon")?;
    validate_icon(&icon)?;
    let label = required_string(item, "label")?;
    let handler = item.get::<_, JSFunc>("onSelect").map_err(|_| {
        rong::HostError::new(
            rong::error::E_INVALID_ARG,
            "More action onSelect must be a function",
        )
    })?;
    // A missing file must not drop the action — the host already draws
    // items without icons. Rejecting here hid More actions whenever an
    // lxapp pointed at a renamed or platform-specific asset (png vs svg).
    let icon_path = app
        .resolve_accessible_path(&icon)
        .ok()
        .filter(|path| path.exists())
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(ParsedMoreAction {
        item: LxAppMoreAction { label, icon_path },
        handler,
    })
}

/// Replace the current lxapp's complete app-declared More action list (seven
/// entries maximum). Pass an empty array to clear it. Native hosts append these
/// entries after their own lifecycle actions. A refused list leaves the previous
/// one showing.
///
/// @example
/// ```ts
/// await lx.app.moreActions.replace([
///   { icon: 'public/feedback.svg', label: 'Feedback', onSelect: () => openFeedback() },
/// ]);
/// ```
///
/// @throws {E_INVALID_ARG} More than seven items, or an item without an icon, a label or `onSelect`.
fn replace_more_actions(ctx: JSContext, items: JSValue) -> JSResult<Promise> {
    // Commits at call time, so calls apply in order; a refusal rejects instead of throwing.
    let result = replace_now(&ctx, items);
    Promise::from_future(&ctx, None, async move { result })
}

fn replace_now(ctx: &JSContext, items: JSValue) -> JSResult<()> {
    let items = items
        .to_rust::<Vec<JSObject>>()
        .map_err(|error| error.at_argument(1))?;
    if items.len() > LXAPP_MORE_ACTION_LIMIT {
        return Err(rong::HostError::new(
            rong::error::E_INVALID_ARG,
            format!("moreActions.replace accepts at most {LXAPP_MORE_ACTION_LIMIT} items"),
        )
        .into());
    }

    let app = LxApp::from_ctx(ctx)?;
    let parsed = items
        .iter()
        .map(|item| parse_action(&app, item))
        .collect::<JSResult<Vec<_>>>()?;
    let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed).max(1);

    let mut registered = 0usize;
    for (index, action) in parsed.iter().enumerate() {
        let registration =
            crate::callback::reported(ctx, "MoreAction.onSelect", action.handler.clone()).and_then(
                |handler| register_app_handler(ctx, &event_name(generation, index), handler),
            );
        if let Err(error) = registration {
            for rollback in 0..registered {
                unregister_app_handler(ctx, &event_name(generation, rollback), None);
            }
            return Err(error);
        }
        registered += 1;
    }

    let next_items = parsed.into_iter().map(|action| action.item).collect();
    app.replace_more_actions(generation, next_items);

    let registry = registry(ctx);
    let mut state = registry.state.borrow_mut();
    for index in 0..state.count {
        unregister_app_handler(ctx, &event_name(state.generation, index), None);
    }
    state.appid = app.appid.clone();
    state.generation = generation;
    state.count = registered;
    Ok(())
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    let _ = registry(ctx);
    register_property(ctx)?;
    register_api(ctx)
}

fn more_actions_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &crate::namespace::app(ctx)?, "moreActions")
}

rong::js_api! {
    fn register_property(ctx) {
        namespace LxAppApi = crate::namespace::app(ctx)?;
        const moreActions: "MoreActionsApi" = more_actions_namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_api(ctx) {
        namespace MoreActionsApi = more_actions_namespace(ctx)?;
        fn replace(
            ts_params = "items: readonly MoreAction[]",
            ts_return = "Promise<void>"
        ) = replace_more_actions;
    }
}

#[cfg(test)]
mod tests {
    use super::{has_uri_scheme, validate_icon};
    use lxapp::LXAPP_MORE_ACTION_LIMIT;

    #[test]
    fn custom_limit_completes_two_five_item_mobile_rows() {
        assert_eq!(3 + LXAPP_MORE_ACTION_LIMIT, 10);
    }

    #[test]
    fn icon_validation_rejects_external_and_traversing_paths() {
        assert!(validate_icon("public/action.svg").is_ok());
        assert!(validate_icon("lx://userdata/action.png").is_ok());
        assert!(validate_icon("https://example.com/action.svg").is_err());
        assert!(validate_icon("../action.svg").is_err());
        assert!(validate_icon("public/action\n.svg").is_err());
    }

    #[test]
    fn uri_scheme_detection_does_not_treat_windows_fragments_as_relative() {
        assert!(has_uri_scheme("C:/action.png"));
        assert!(!has_uri_scheme("public/action.svg"));
    }
}
