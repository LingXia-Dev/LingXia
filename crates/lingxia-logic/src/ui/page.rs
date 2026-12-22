//! The native half of the page-scoped members `definePage` hands to `setup`:
//! `page.navigationBar`, `page.refresh()`, `page.videoStream()`, `page.orientation` and `page.env`. Each call names
//! its page by instance id, so it reaches that page whether or not it is on top.

use crate::i18n::js_state_error;
use lxapp::{LxApp, PageInstance};
use rong::{JSContext, JSFunc, JSObject, JSResult};
use std::sync::Arc;

const NATIVE_SLOT: &str = "__LX_PAGE_NATIVE__";

fn page_of(ctx: &JSContext, instance_id: &str) -> JSResult<(Arc<LxApp>, PageInstance)> {
    let app = LxApp::from_ctx(ctx)?;
    let page = app
        .get_page_by_instance_id_str(instance_id)
        .ok_or_else(|| js_state_error("pageUnloaded", "the page has unloaded"))?;
    Ok((app, page))
}

async fn navigation_bar_update(
    ctx: JSContext,
    instance_id: String,
    patch: JSObject,
) -> JSResult<()> {
    let (app, page) = page_of(&ctx, &instance_id)?;
    super::navbar::update(app, page, patch).await
}

fn start_refresh(ctx: JSContext, instance_id: String) -> JSResult<()> {
    let (app, page) = page_of(&ctx, &instance_id)?;
    super::pull_to_refresh::start(&app, &page)
}

fn stop_refresh(ctx: JSContext, instance_id: String) -> JSResult<()> {
    let (app, page) = page_of(&ctx, &instance_id)?;
    super::pull_to_refresh::stop(&app, &page)
}

fn video_stream(
    ctx: JSContext,
    instance_id: String,
    provider: String,
    params_json: String,
    credentials_json: rong::function::Optional<String>,
) -> JSResult<String> {
    let (_, page) = page_of(&ctx, &instance_id)?;
    let params: serde_json::Value = serde_json::from_str(&params_json).map_err(|e| {
        rong::HostError::new(rong::error::E_INVALID_ARG, format!("invalid params: {e}"))
    })?;
    let credentials = match credentials_json.0 {
        Some(raw) => Some(serde_json::from_str(&raw).map_err(|e| {
            rong::HostError::new(
                rong::error::E_INVALID_ARG,
                format!("invalid credentials: {e}"),
            )
        })?),
        None => None,
    };
    lingxia_media::playback::register_page_stream(
        &page.appid(),
        &page.instance_id_string(),
        &provider,
        params,
        credentials,
    )
    .map_err(|err| {
        let code = match err.code {
            "VIDEO_NOT_FOUND" => rong::error::E_NOT_FOUND,
            "VIDEO_NOT_GRANTED" => rong::error::E_PERMISSION_DENIED,
            _ => rong::error::E_INVALID_ARG,
        };
        rong::HostError::new(code, err.message).into()
    })
}

fn orientation_lock(
    ctx: JSContext,
    instance_id: String,
    orientation: rong::function::Optional<String>,
) -> JSResult<()> {
    let (app, page) = page_of(&ctx, &instance_id)?;
    crate::display::apply_page_orientation_lock(&app, &page, orientation.0)
}

fn env(ctx: JSContext) -> JSResult<JSObject> {
    crate::surface::page_env(&ctx)
}

fn env_watch(ctx: JSContext, handler: JSFunc) -> JSResult<JSFunc> {
    crate::surface::page_env_watch(&ctx, handler)
}

pub(super) fn init(ctx: &JSContext) -> JSResult<()> {
    let native = JSObject::new(ctx);
    native.set(
        "navigationBarUpdate",
        JSFunc::new(ctx, navigation_bar_update)?,
    )?;
    native.set("startRefresh", JSFunc::new(ctx, start_refresh)?)?;
    native.set("stopRefresh", JSFunc::new(ctx, stop_refresh)?)?;
    native.set("videoStream", JSFunc::new(ctx, video_stream)?)?;
    native.set("orientationLock", JSFunc::new(ctx, orientation_lock)?)?;
    native.set("env", JSFunc::new(ctx, env)?)?;
    native.set("envWatch", JSFunc::new(ctx, env_watch)?)?;
    ctx.global().set(NATIVE_SLOT, native)?;
    Ok(())
}
