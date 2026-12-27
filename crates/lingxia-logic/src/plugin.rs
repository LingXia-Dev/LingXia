use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};
use crate::surface;
use crate::ui::router;
use lxapp::lx::LxPluginScope;
use lxapp::{
    NavigationType, PageQueryInput, PageSurfaceRequest, PageSurfaceTarget, PageTarget,
    PluginFlowResult, SurfaceKind, SurfacePosition, WindowChrome,
};
use rong::function::Optional;
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, Promise};

enum PluginOpenPlacement {
    Push,
    Surface {
        kind: SurfaceKind,
        role: lxapp::lingxia_surface::Role,
        position: SurfacePosition,
        width: Option<f64>,
        height: Option<f64>,
        width_ratio: Option<f64>,
        height_ratio: Option<f64>,
        interaction: Option<lxapp::lingxia_surface::SurfaceInteraction>,
        chrome: WindowChrome,
    },
}

struct ResolvedPluginOpen {
    base_path: String,
    target_url: String,
    query: Option<PageQueryInput>,
    placement: PluginOpenPlacement,
}

fn has_defined_prop(obj: &JSObject, key: &str) -> bool {
    obj.get::<_, JSValue>(key)
        .ok()
        .is_some_and(|v| !v.is_undefined() && !v.is_null())
}

/// `{ page, params? }`: the entry page of this plugin's flow.
fn plugin_open_target(target: JSValue) -> JSResult<(String, Option<JSObject>)> {
    let target = target
        .into_object()
        .filter(|object| !object.is_array())
        .ok_or_else(|| {
            js_invalid_parameter_error("lx.plugin.open target must be { page, params? }")
        })?;
    for key in target
        .keys_as::<String>()
        .map_err(|e| js_invalid_parameter_error(e.to_string()))?
    {
        if !matches!(key.as_str(), "page" | "params") {
            return Err(js_invalid_parameter_error(format!(
                "lx.plugin.open unknown target key '{key}'"
            )));
        }
    }
    let page = target
        .get::<_, JSValue>("page")
        .ok()
        .and_then(|value| value.to_rust::<String>().ok())
        .ok_or_else(|| js_invalid_parameter_error("lx.plugin.open page must be a string"))?;
    let params = target
        .get::<_, JSValue>("params")
        .ok()
        .filter(|v| !v.is_undefined())
        .map(|v| {
            v.into_object()
                .filter(|object| !object.is_array())
                .ok_or_else(|| {
                    js_invalid_parameter_error("lx.plugin.open params must be a plain object")
                })
        })
        .transpose()?;
    Ok((page, params))
}

fn resolve_plugin_open(
    ctx: &JSContext,
    scope: &LxPluginScope,
    page: &str,
    params_obj: Option<JSObject>,
    options: Option<&JSObject>,
) -> JSResult<ResolvedPluginOpen> {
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

    let placement = if let Some(opts) = options {
        for key in opts
            .keys_as::<String>()
            .map_err(|e| js_invalid_parameter_error(e.to_string()))?
        {
            if key == "params" {
                return Err(js_invalid_parameter_error(
                    "lx.plugin.open params belong in the target: lx.plugin.open({ page, params }, options)",
                ));
            }
            if !matches!(
                key.as_str(),
                "placement" | "position" | "size" | "interaction" | "chrome"
            ) {
                return Err(js_invalid_parameter_error(format!(
                    "lx.plugin.open unknown option '{key}'"
                )));
            }
        }

        let asked_one_placement = opts
            .get::<_, JSValue>("placement")
            .ok()
            .filter(|v| !v.is_undefined() && !v.is_null())
            .and_then(|v| v.into_object().filter(|obj| obj.is_array()))
            .is_none();

        let windows = surface::app_window_placement_available(ctx)?;
        let realized = surface::resolve_placement(
            ctx,
            opts,
            &["main", "float", "window"],
            "main",
            |placement| placement != "window" || windows,
        )?;

        match realized.as_str() {
            "main" => {
                if asked_one_placement {
                    for surface_only in ["position", "size", "interaction", "chrome"] {
                        if has_defined_prop(opts, surface_only) {
                            return Err(js_invalid_parameter_error(format!(
                                "lx.plugin.open '{surface_only}' applies to placement: 'float' or 'window' only"
                            )));
                        }
                    }
                }
                PluginOpenPlacement::Push
            }
            "float" => {
                if has_defined_prop(opts, "chrome") {
                    let _ = surface::parse_window_chrome(opts)?;
                    if asked_one_placement {
                        return Err(js_invalid_parameter_error(
                            "lx.plugin.open 'chrome' applies to placement: 'window' only",
                        ));
                    }
                }
                let position = surface::parse_position(opts, SurfaceKind::Overlay)?;
                let (width, height, width_ratio, height_ratio) =
                    surface::parse_size(opts, SurfaceKind::Overlay)?;
                let interaction = surface::parse_surface_interaction(opts, SurfaceKind::Overlay)?;
                PluginOpenPlacement::Surface {
                    kind: SurfaceKind::Overlay,
                    role: lxapp::lingxia_surface::Role::Float,
                    position,
                    width,
                    height,
                    width_ratio,
                    height_ratio,
                    interaction,
                    chrome: WindowChrome::default(),
                }
            }
            "window" => {
                if has_defined_prop(opts, "position") && asked_one_placement {
                    return Err(js_invalid_parameter_error(
                        "lx.plugin.open 'position' applies to placement: 'float' only",
                    ));
                }
                let chrome = surface::parse_window_chrome(opts)?;
                // When `placement` is an ordered preference (e.g. `['window', 'float']`),
                // percentage sizes meant for a float are ignored on a window.
                let (width, height, width_ratio, height_ratio) = if asked_one_placement {
                    surface::parse_size(opts, SurfaceKind::Window)?
                } else {
                    let (w, h, _, _) = surface::parse_size(opts, SurfaceKind::Overlay)?;
                    (w, h, None, None)
                };
                let interaction = surface::parse_surface_interaction(opts, SurfaceKind::Window)?;
                PluginOpenPlacement::Surface {
                    kind: SurfaceKind::Window,
                    role: lxapp::lingxia_surface::Role::Main,
                    position: SurfacePosition::Center,
                    width,
                    height,
                    width_ratio,
                    height_ratio,
                    interaction,
                    chrome,
                }
            }
            _ => unreachable!("resolve_placement constrains values to allowed"),
        }
    } else {
        PluginOpenPlacement::Push
    };

    let base_path = lxapp::build_plugin_page_path(plugin_id, &rel_path);
    let target_url = router::append_query_js(base_path.clone(), params_obj.as_ref())?;
    lxapp.ensure_page_exists(&target_url).map_err(js_error)?;
    let query = target_url
        .split_once('?')
        .map(|(_, qs)| PageQueryInput::Raw(qs.to_string()));
    Ok(ResolvedPluginOpen {
        base_path,
        target_url,
        query,
        placement,
    })
}

fn serialize_close_result(ctx: &JSContext, value: Option<JSValue>) -> JSResult<PluginFlowResult> {
    let Some(value) = value.filter(|v| !v.is_undefined()) else {
        return Ok(PluginFlowResult::Canceled);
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
    // Native code reads it as JSON too, which has no half of a surrogate pair.
    if let Err(error) = serde_json::from_str::<serde_json::Value>(&json) {
        return Err(js_invalid_parameter_error(format!(
            "lx.plugin.close result is not valid JSON: {error}"
        )));
    }
    Ok(PluginFlowResult::Ok(json))
}

pub(crate) fn plugin_namespace(ctx: &JSContext, scope: &LxPluginScope) -> JSResult<JSObject> {
    let namespace = JSObject::new(ctx);

    let open_scope = scope.clone();
    let open = JSFunc::new(
        ctx,
        move |ctx: JSContext, target: JSValue, options: Optional<JSObject>| -> JSResult<JSObject> {
            let (page, params) = plugin_open_target(target)?;
            let resolved =
                resolve_plugin_open(&ctx, &open_scope, &page, params, options.0.as_ref())?;
            let lxapp = open_scope.lxapp().clone();
            let plugin_id = open_scope.plugin_id().to_string();
            let (flow_id, rx) = lxapp.begin_plugin_flow(&plugin_id).map_err(js_error)?;
            let ticket = match router::admit_unique(&lw_key("plugin-open", flow_id), &lxapp) {
                Ok(ticket) => ticket,
                Err(err) => {
                    lxapp.abort_opening_plugin_flow(flow_id);
                    return Err(err);
                }
            };

            let open_ctx = ctx.clone();
            Ok(Promise::from_future(&ctx, None, async move {
                let open_outcome = {
                    let mut ticket = ticket;
                    ticket.turn().await;
                    let res = async {
                        lxapp.prepare_plugin_flow_turn(flow_id).map_err(js_error)?;
                        match resolved.placement {
                            PluginOpenPlacement::Push => {
                                lxapp
                                    .validate_navigation_entry(
                                        &resolved.target_url,
                                        NavigationType::Forward,
                                    )
                                    .map_err(js_error)?;
                                let _page_svc = lxapp
                                    .create_page_for_entry_in_ctx(&open_ctx, &resolved.target_url)
                                    .await
                                    .map_err(|e| {
                                        js_internal_error(format!(
                                            "Failed to create plugin page: {e}"
                                        ))
                                    })?;
                                router::navigate_on_stack(
                                    lxapp.clone(),
                                    resolved.target_url,
                                    NavigationType::Forward,
                                    true,
                                )
                                .await?;
                                lxapp.mark_plugin_flow_opened(flow_id);
                            }
                            PluginOpenPlacement::Surface {
                                kind,
                                role,
                                position,
                                width,
                                height,
                                width_ratio,
                                height_ratio,
                                interaction,
                                chrome,
                            } => {
                                let surface_id = format!("plugin-flow:{plugin_id}:{flow_id}");
                                let request = PageSurfaceRequest::new(
                                    surface_id,
                                    PageSurfaceTarget::Page(PageTarget::Path(resolved.base_path)),
                                )
                                .query(resolved.query)
                                .kind(kind)
                                .role(role)
                                .position(position)
                                .width(width)
                                .height(height)
                                .width_ratio(width_ratio)
                                .height_ratio(height_ratio)
                                .interaction(interaction);
                                let opened = lxapp
                                    .open_surface_with_chrome(request, chrome)
                                    .map_err(js_error)?;
                                let surface_id = opened.id.clone();
                                if let Some(page_instance_id) = opened.page_instance_id.as_deref() {
                                    let page_path = opened.page_path.clone().or_else(|| {
                                        lxapp
                                            .get_page_by_instance_id_str(page_instance_id)
                                            .map(|page| page.path())
                                    });
                                    let Some(page_path) = page_path else {
                                        let _ = lxapp.close_surface(&surface_id, "failed");
                                        return Err(js_internal_error(format!(
                                            "plugin surface page instance has no page path: {page_instance_id}"
                                        )));
                                    };
                                    if let Err(err) = lxapp
                                        .prepare_isolated_page_svc(
                                            &open_ctx,
                                            &page_path,
                                            page_instance_id,
                                        )
                                        .await
                                    {
                                        let _ = lxapp.close_surface(&surface_id, "failed");
                                        return Err(js_internal_error(format!(
                                            "Failed to prepare plugin surface page: {err}"
                                        )));
                                    }
                                    #[cfg(target_os = "windows")]
                                    {
                                        let _ = lxapp::notify_page_instance_by_id(
                                            page_instance_id,
                                            lxapp::PageInstanceEvent::Visible,
                                        );
                                    }
                                    if let Err(err) = lxapp
                                        .get_page_in_ctx_by_instance_id(&open_ctx, page_instance_id)
                                        .await
                                    {
                                        let _ = lxapp.close_surface(&surface_id, "failed");
                                        return Err(js_internal_error(format!(
                                            "Failed to mount plugin surface page: {err}"
                                        )));
                                    }
                                    #[cfg(target_os = "windows")]
                                    {
                                        let _ = lxapp::notify_page_instance_by_id(
                                            page_instance_id,
                                            lxapp::PageInstanceEvent::Visible,
                                        );
                                    }
                                }
                                lxapp.attach_plugin_flow_surface(flow_id, surface_id.clone());
                                if !lxapp.has_surface(&surface_id) {
                                    // Surface was dismissed while its isolated page was mounting.
                                    let _ = lxapp.close_plugin_flow(
                                        &plugin_id,
                                        flow_id,
                                        PluginFlowResult::Canceled,
                                    );
                                }
                            }
                        }
                        Ok::<(), rong::RongJSError>(())
                    }
                    .await;
                    if res.is_err() {
                        lxapp.abort_opening_plugin_flow(flow_id);
                    }
                    res
                };
                open_outcome?;

                rx.await
                    .unwrap_or(PluginFlowResult::Canceled)
                    .to_js(&open_ctx)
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
            // Settled now: by its turn another flow may be in front.
            let flow_id = lxapp.front_plugin_flow(&plugin_id);
            router::queued_unique(&ctx, "plugin-close", move || async move {
                let Some(flow_id) = flow_id else {
                    return Ok(());
                };
                let popped = lxapp
                    .close_plugin_flow(&plugin_id, flow_id, resolution)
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
