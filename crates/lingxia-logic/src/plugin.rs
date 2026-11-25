use crate::dismissal::canceled;
use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};
use crate::ui::router;
use lxapp::lx::LxPluginScope;
use lxapp::{NavigationType, PluginFlowResolution};
use rong::function::Optional;
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, JsonToJSValue, Promise};

fn resolve_plugin_open_url(
    scope: &LxPluginScope,
    page: &str,
    options: Option<&JSObject>,
) -> JSResult<String> {
    let page = page.trim();
    if page.is_empty() {
        return Err(js_invalid_parameter_error(
            "lx.plugin.open page must not be empty",
        ));
    }
    let lxapp = scope.lxapp();
    let plugin_id = scope.plugin_id();
    let rel_path = lxapp
        .find_plugin_page_path_by_name(plugin_id, page)
        .or_else(|| lxapp.find_plugin_page_path(plugin_id, page))
        .ok_or_else(|| {
            js_error(lingxia_error::Error::not_found(format!(
                "plugin '{plugin_id}' page '{page}'"
            )))
        })?;

    let mut params_obj: Option<JSObject> = None;
    if let Some(opts) = options {
        for key in opts
            .keys_as::<String>()
            .map_err(|e| js_invalid_parameter_error(e.to_string()))?
        {
            if key != "params" && key != "query" {
                return Err(js_invalid_parameter_error(format!(
                    "lx.plugin.open unknown option '{key}'"
                )));
            }
        }
        let has_params = opts
            .get::<_, JSValue>("params")
            .ok()
            .filter(|v| !v.is_undefined())
            .map(|v| {
                v.into_object().ok_or_else(|| {
                    js_invalid_parameter_error("lx.plugin.open params must be a plain object")
                })
            })
            .transpose()?;
        let has_query = opts
            .get::<_, JSValue>("query")
            .ok()
            .filter(|v| !v.is_undefined())
            .map(|v| {
                v.into_object().ok_or_else(|| {
                    js_invalid_parameter_error("lx.plugin.open query must be a plain object")
                })
            })
            .transpose()?;
        if has_params.is_some() && has_query.is_some() {
            return Err(js_invalid_parameter_error(
                "lx.plugin.open accepts params, not both params and query",
            ));
        }
        params_obj = has_params.or(has_query);
    }

    let base_path = lxapp::build_plugin_page_path(plugin_id, &rel_path);
    let url = router::append_query_js(base_path, params_obj.as_ref())?;
    lxapp
        .ensure_page_exists(&url)
        .map_err(js_error)?;
    Ok(url)
}

fn serialize_close_result(
    ctx: &JSContext,
    value: Option<JSValue>,
) -> JSResult<PluginFlowResolution> {
    let Some(value) = value.filter(|v| !v.is_undefined()) else {
        return Ok(PluginFlowResolution::Canceled);
    };
    let json_ns: JSObject = ctx.global().get("JSON")?;
    let stringify: JSFunc = json_ns.get("stringify")?;
    let serialized: JSValue = stringify.call(Some(json_ns), (value,))?;
    if serialized.is_undefined() {
        return Err(js_invalid_parameter_error(
            "lx.plugin.close result must be JSON-serializable",
        ));
    }
    let json = serialized.to_rust::<String>()?;
    Ok(PluginFlowResolution::Closed(json))
}

pub(crate) fn plugin_namespace(ctx: &JSContext, scope: &LxPluginScope) -> JSResult<JSObject> {
    let namespace = JSObject::new(ctx);

    let open_scope = scope.clone();
    let open = JSFunc::new(
        ctx,
        move |ctx: JSContext, page: String, options: Optional<JSObject>| -> JSResult<JSObject> {
            let target_url = resolve_plugin_open_url(&open_scope, &page, options.0.as_ref())?;
            let lxapp = open_scope.lxapp().clone();
            let plugin_id = open_scope.plugin_id().to_string();
            let (flow_id, rx) = lxapp
                .begin_plugin_flow(&plugin_id)
                .map_err(js_error)?;
            let ticket = match router::admit_unique(&lw_key("plugin-open", flow_id), &lxapp) {
                Ok(ticket) => ticket,
                Err(err) => {
                    lxapp.abort_opening_plugin_flow(flow_id);
                    return Err(err);
                }
            };

            let open_ctx = ctx.clone();
            Ok(Promise::from_future(&ctx, None, async move {
                let push_outcome = {
                    let mut ticket = ticket;
                    ticket.turn().await;
                    let res = async {
                        lxapp
                            .prepare_plugin_flow_turn(flow_id)
                            .map_err(js_error)?;
                        lxapp
                            .validate_navigation_entry(&target_url, NavigationType::Forward)
                            .map_err(js_error)?;
                        let _page_svc = lxapp
                            .create_page_for_entry_in_ctx(&open_ctx, &target_url)
                            .await
                            .map_err(|e| {
                                js_internal_error(format!("Failed to create plugin page: {e}"))
                            })?;
                        router::navigate_on_stack(
                            lxapp.clone(),
                            target_url,
                            NavigationType::Forward,
                            true,
                        )
                        .await?;
                        lxapp.mark_plugin_flow_opened(flow_id);
                        Ok::<(), rong::RongJSError>(())
                    }
                    .await;
                    if res.is_err() {
                        lxapp.abort_opening_plugin_flow(flow_id);
                    }
                    res
                };
                push_outcome?;

                match rx.await {
                    Ok(PluginFlowResolution::Closed(json)) => {
                        json.as_str().json_to_js_value(&open_ctx)
                    }
                    Ok(PluginFlowResolution::Canceled) | Err(_) => {
                        Ok(canceled(&open_ctx)?.into_js_value())
                    }
                }
            })?
            .into_object())
        },
    )?
    .name("open")?;

    let close_scope = scope.clone();
    let close = JSFunc::new(
        ctx,
        move |ctx: JSContext, result: Optional<JSValue>| -> JSResult<JSObject> {
            let resolution = serialize_close_result(&ctx, result.0)?;
            let lxapp = close_scope.lxapp().clone();
            let plugin_id = close_scope.plugin_id().to_string();
            router::queued_unique(&ctx, "plugin-close", move || async move {
                let popped = lxapp
                    .close_plugin_flow(&plugin_id, resolution)
                    .map_err(js_error)?;
                if popped {
                    router::wait_top_ready(&lxapp).await?;
                }
                Ok(())
            })
        },
    )?
    .name("close")?;

    namespace.set("open", open)?;
    namespace.set("close", close)?;
    Ok(namespace)
}

fn lw_key(prefix: &str, id: u64) -> String {
    format!("{prefix}:{id}")
}
