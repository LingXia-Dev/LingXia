use crate::authorization::{self, LogicRoute};
use crate::i18n::{js_error, js_invalid_parameter_error};
use lxapp::{host_theme, register_app_handler};
use rong::{
    FromJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, JsonToJSValue, function::Optional,
};
use serde_json::Value;
use std::cell::Cell;
use std::rc::Rc;

#[derive(FromJSObject)]
#[ts_skip]
struct PreferenceEvent {
    revision: u64,
    preference: JSValue,
}

pub(super) fn init_host(ctx: &JSContext, preferences: &JSObject) -> JSResult<()> {
    let namespace = JSObject::new(ctx);
    namespace.set("get", JSFunc::new(ctx, get)?.name("get")?)?;
    namespace.set("check", JSFunc::new(ctx, check)?.name("check")?)?;
    namespace.set("repair", JSFunc::new(ctx, repair)?.name("repair")?)?;
    namespace.set(
        "withColor",
        JSFunc::new(ctx, with_color)?.name("withColor")?,
    )?;
    // Apply in call order, before any promise jobs can overtake a write.
    let install: JSFunc = ctx.eval(rong::Source::from_bytes(
        r#"((api, apply) => {
        api.set = async function set(preference) {
            apply(preference);
            await undefined;
        };
    })"#,
    ))?;
    install.call::<_, ()>(None, (namespace.clone(), JSFunc::new(ctx, set)?))?;
    namespace.set("watch", JSFunc::new(ctx, watch)?.name("watch")?)?;
    preferences.set("theme", namespace)?;
    Ok(())
}

fn object(value: JSValue, message: &str) -> JSResult<Value> {
    let invalid = || js_invalid_parameter_error(message);
    let object = value
        .into_object()
        .filter(|object| !object.is_array())
        .ok_or_else(invalid)?;
    let text = object.to_json_string().map_err(|_| invalid())?;
    let value: Value = serde_json::from_str(&text).map_err(|_| invalid())?;
    if !value.is_object() {
        return Err(invalid());
    }
    Ok(value)
}

fn get(ctx: JSContext) -> JSResult<JSValue> {
    authorization::require(&ctx, LogicRoute::AppThemePreferenceGet)?;
    host_theme::current()
        .preference
        .to_string()
        .as_str()
        .json_to_js_value(&ctx)
}

fn file(value: JSValue) -> JSResult<Value> {
    if value.is_string() && value.clone().to_rust::<String>()? == "auto" {
        return Ok(serde_json::json!({}));
    }
    object(value, "argument 1 must be a theme object or 'auto'")
}

fn check(ctx: JSContext, preference: JSValue) -> JSResult<JSValue> {
    authorization::require(&ctx, LogicRoute::AppThemePreferenceCheck)?;
    let check = host_theme::check(file(preference)?);
    let text = serde_json::to_string(&check)
        .map_err(|error| crate::i18n::js_internal_error(error.to_string()))?;
    text.as_str().json_to_js_value(&ctx)
}

fn repair(ctx: JSContext, preference: JSValue, options: Optional<JSValue>) -> JSResult<JSValue> {
    authorization::require(&ctx, LogicRoute::AppThemePreferenceRepair)?;
    let value = file(preference)?;
    let options = options
        .0
        .filter(|item| !item.is_undefined())
        .map(|item| object(item, "argument 2 must be a repair options object"))
        .transpose()?;
    let keep = options
        .as_ref()
        .and_then(|map| map.get("keep"))
        .map(|key| {
            host_theme::Keep::read(key).ok_or_else(|| {
                js_invalid_parameter_error(
                    "argument 2: keep names a color and its light or dark look",
                )
            })
        })
        .transpose()?;
    match host_theme::repair(&value, keep.as_ref())
        .map_err(|why| js_invalid_parameter_error(format!("argument 2: keep: {why}")))?
    {
        Some(result) => serde_json::to_string(&result)
            .map_err(|error| crate::i18n::js_internal_error(error.to_string()))?
            .as_str()
            .json_to_js_value(&ctx),
        None => Ok(JSValue::undefined(&ctx)),
    }
}

fn with_color(
    ctx: JSContext,
    preference: JSValue,
    place: JSValue,
    paint: JSValue,
) -> JSResult<JSValue> {
    authorization::require(&ctx, LogicRoute::AppThemePreferenceWithColor)?;
    let value = file(preference)?;
    let place = object(place, "argument 2 must be a color place")?;
    let name = place["color"]
        .as_str()
        .ok_or_else(|| js_invalid_parameter_error("argument 2 must name a color"))?;
    let look = match place.get("look") {
        Some(look) if look == "light" => Some(0),
        Some(look) if look == "dark" => Some(1),
        Some(_) => {
            return Err(js_invalid_parameter_error(
                "argument 2: look must be 'light' or 'dark'",
            ));
        }
        None => None,
    };
    let paint = if paint.is_null() {
        None
    } else if paint.is_string() {
        Some(paint.to_rust::<String>()?)
    } else {
        return Err(js_invalid_parameter_error(
            "argument 3 must be a color, 'auto' or null",
        ));
    };
    let next = host_theme::with_color(value, name, look, paint.as_deref())
        .map_err(js_invalid_parameter_error)?;
    next.to_string().as_str().json_to_js_value(&ctx)
}

fn set(ctx: JSContext, preference: JSValue) -> JSResult<()> {
    authorization::require(&ctx, LogicRoute::AppThemePreferenceSet)?;
    host_theme::set(file(preference)?).map_err(js_error)
}

fn watch(ctx: JSContext, callback: JSValue, options: Optional<JSValue>) -> JSResult<JSFunc> {
    authorization::require(&ctx, LogicRoute::AppThemePreferenceWatch)?;
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let callback = callback
            .to_rust::<JSFunc>()
            .map_err(|error| error.at_argument(1))?;
        let callback =
            crate::callback::reported(&ctx, "lx.control.preferences.theme.watch", callback)?;
        let last = Rc::new(Cell::new(0));
        let revision = last.clone();
        let notify = callback.clone();
        let handler = JSFunc::new(&ctx, move |event: PreferenceEvent| {
            if event.revision > revision.get() {
                revision.set(event.revision);
                let _ = notify.call::<_, ()>(None, (event.preference,));
            }
        })?;
        let token = register_app_handler(&ctx, host_theme::CHANGE_EVENT, handler)?;
        let update = host_theme::current();
        if update.revision > last.get() {
            last.set(update.revision);
            let value = update
                .preference
                .to_string()
                .as_str()
                .json_to_js_value(&ctx)?;
            let _ = callback.call::<_, ()>(None, (value,));
        }
        crate::callback::unsubscriber(&ctx, host_theme::CHANGE_EVENT, token)
    })
}
