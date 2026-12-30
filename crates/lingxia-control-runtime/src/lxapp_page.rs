use crate::util::{png_response, run_async};
use lingxia_control_protocol::methods;
use lxapp::automation as auto;
use lxapp::automation::gpu::{GpuAction, GpuPageAutomation};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_EVAL_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_QUERY_TEXT_LIMIT: usize = 4096;

pub(crate) fn handle_lxapp_page_command(
    handler: &str,
    args: Option<Value>,
) -> Option<Result<Option<Value>, String>> {
    if !handler.starts_with("lxapp.page.") {
        return None;
    }

    let args = if targets_a_page(handler) {
        front_page_target(args)
    } else {
        args
    };
    Some(handle_lxapp_page_command_impl(handler, args))
}

fn targets_a_page(handler: &str) -> bool {
    use methods::lxapp_page as page;
    [
        page::CURRENT,
        page::INFO,
        page::WAIT,
        page::EVAL,
        page::SNAPSHOT,
        page::FRAME,
        page::HUD,
        page::QUERY,
        page::CLICK,
        page::HOVER,
        page::DRAG,
        page::CHECK,
        page::TYPE,
        page::FILL,
        page::SELECT_OPTION,
        page::PRESS,
        page::SCROLL,
        page::SCROLL_TO,
        page::SCREENSHOT,
    ]
    .contains(&handler)
}

/// Without a page, a command reaches what the user sees on top: a native-opened plugin page is
/// modal over the whole window, so it wins over the current page, unless the command names
/// another lxapp than the one hosting it.
fn front_page_target(args: Option<Value>) -> Option<Value> {
    let front = auto::front_plugin_page();
    retarget(
        args,
        front
            .as_ref()
            .map(|(app, page)| (app.appid.as_str(), page.as_str())),
    )
}

fn retarget(args: Option<Value>, front: Option<(&str, &str)>) -> Option<Value> {
    let Some((front_app, front_page)) = front else {
        return args;
    };
    let mut args = args.unwrap_or_else(|| json!({}));
    let Some(map) = args.as_object_mut() else {
        return Some(args);
    };
    let unset = |key: &str| {
        map.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .is_none_or(|value| value.is_empty() || value.eq_ignore_ascii_case("current"))
    };
    let feedback = map.get("feedback").and_then(Value::as_bool) == Some(true);
    let other_app = !unset("appid")
        && map.get("appid").and_then(Value::as_str).map(str::trim) != Some(front_app);
    if feedback || !unset("page") || other_app {
        return Some(args);
    }
    map.insert("appid".into(), json!(front_app));
    map.insert("page".into(), json!(front_page));
    Some(args)
}

fn handle_lxapp_page_command_impl(
    handler: &str,
    args: Option<Value>,
) -> Result<Option<Value>, String> {
    match handler {
        methods::lxapp_page::CURRENT => {
            let args: PageTargetArgs = parse_args(handler, args)?;
            let info =
                crate::devtool::lxapp_dev_page_info(args.appid.as_deref(), args.page.as_deref())?;
            serde_json::to_value(info)
                .map(Some)
                .map_err(|err| err.to_string())
        }
        methods::lxapp_page::LIST => {
            let args: AppArgs = parse_args(handler, args)?;
            let pages = crate::devtool::lxapp_dev_page_list(args.appid.as_deref())?;
            Ok(Some(page_list_response(pages)))
        }
        methods::lxapp_page::INFO => {
            let args: PageTargetArgs = parse_args(handler, args)?;
            let info =
                crate::devtool::lxapp_dev_page_info(args.appid.as_deref(), args.page.as_deref())?;
            serde_json::to_value(info)
                .map(Some)
                .map_err(|err| err.to_string())
        }
        methods::lxapp_page::WAIT => {
            let args: WaitArgs = parse_args(handler, args)?;
            let state = args.state.unwrap_or(if args.selector.is_some() {
                crate::devtool::LxAppDevPageWaitState::Attached
            } else {
                crate::devtool::LxAppDevPageWaitState::Ready
            });
            let timeout = Duration::from_millis(args.timeout_ms.unwrap_or(5000));
            let result = run_async(crate::devtool::lxapp_dev_page_wait(
                args.appid.as_deref(),
                args.page.as_deref(),
                args.selector.as_deref(),
                args.index,
                state,
                timeout,
            ))?;
            serde_json::to_value(result)
                .map(Some)
                .map_err(|err| err.to_string())
        }
        methods::lxapp_page::EVAL => {
            let args: EvalArgs = parse_args(handler, args)?;
            let timeout = Duration::from_millis(args.timeout_ms.unwrap_or_else(|| {
                u64::try_from(DEFAULT_EVAL_TIMEOUT.as_millis()).unwrap_or(5000)
            }));
            let value = run_async(async move {
                tokio::time::timeout(
                    timeout,
                    crate::devtool::lxapp_dev_page_eval(
                        args.appid.as_deref(),
                        args.page.as_deref(),
                        &args.js,
                    ),
                )
                .await
                .map_err(|_| format!("lxapp page eval timed out after {}ms", timeout.as_millis()))?
            })?;
            Ok(Some(json!({ "value": value })))
        }
        methods::lxapp_page::SNAPSHOT => {
            let args: SnapshotArgs = parse_args(handler, args)?;
            let root = args.root.optional()?;
            let root = root.as_ref().map(|(css, index)| (css.as_str(), *index));
            if args.feedback {
                let (appid, layer) = feedback_layer(args.appid.as_deref(), args.page.as_deref())?;
                let mut value = run_async(auto::snapshot::gpu_snapshot(
                    layer.as_ref(),
                    &format!("feedback:{appid}"),
                    root,
                    &args.options,
                ))?;
                value["feedback"] = json!({ "appid": appid });
                return Ok(Some(value));
            }
            let info =
                crate::devtool::lxapp_dev_page_info(args.appid.as_deref(), args.page.as_deref())?;
            let app = auto::resolve_lxapp(&info.appid)?;
            let mut value = run_async(auto::page_snapshot(
                &app,
                Some(&info.instance_id),
                root,
                &args.options,
            ))?;
            value["appid"] = json!(info.appid);
            value["page"] = json!(info.name);
            value["path"] = json!(info.path);
            value["instance_id"] = json!(info.instance_id);
            Ok(Some(value))
        }
        methods::lxapp_page::FRAME => {
            let args: FrameArgs = parse_args(handler, args)?;
            run_async(crate::devtool::lxapp_dev_page_frame(
                args.appid.as_deref(),
                args.page.as_deref(),
                args.window_ms,
            ))
            .map(Some)
        }
        methods::lxapp_page::HUD => {
            let args: HudArgs = parse_args(handler, args)?;
            run_async(crate::devtool::lxapp_dev_page_hud(
                args.appid.as_deref(),
                args.page.as_deref(),
                args.on,
            ))
            .map(Some)
        }
        methods::lxapp_page::LOSE_DEVICE => {
            let args: LoseDeviceArgs = parse_args(handler, args)?;
            run_async(crate::devtool::lxapp_dev_page_lose_device(
                args.appid.as_deref(),
                args.page.as_deref(),
            ))
            .map(Some)
        }
        methods::lxapp_page::QUERY => {
            let args: QueryArgs = parse_args(handler, args)?;
            let max_text = args
                .max_text
                .or_else(|| (!args.full).then_some(DEFAULT_QUERY_TEXT_LIMIT));
            if args.feedback {
                let app = feedback_app(args.appid.as_deref(), args.page.as_deref())?;
                return run_async(async move {
                    auto::feedback_query(&app, &args.selector, args.index, args.all, max_text).await
                })
                .map(Some);
            }
            run_async(crate::devtool::lxapp_dev_page_query(
                args.appid.as_deref(),
                args.page.as_deref(),
                &args.selector,
                args.index,
                args.all,
                max_text,
            ))
            .map(Some)
        }
        methods::lxapp_page::CLICK => {
            let args: SelectorActionArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            if args.feedback {
                let (appid, layer) = feedback_layer(args.appid.as_deref(), args.page.as_deref())?;
                let click = GpuAction::Click { force: false };
                run_async(layer.act(&selector, index, click))?;
                return Ok(Some(feedback_action_response("click", appid)));
            }
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, index) = on_page(&app, &info, selector, index)?;
            run_async(crate::devtool::lxapp_dev_page_click(
                Some(&info.appid),
                Some(&info.instance_id),
                &selector,
                index,
            ))?;
            Ok(Some(page_action_response("click", info)))
        }
        methods::lxapp_page::HOVER => {
            let args: SelectorActionArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, index) = on_page(&app, &info, selector, index)?;
            run_async(auto::page_hover(
                &app,
                Some(&info.instance_id),
                &selector,
                index,
            ))?;
            Ok(Some(page_action_response("hover", info)))
        }
        methods::lxapp_page::CHECK => {
            let args: CheckArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, index) = on_page(&app, &info, selector, index)?;
            let clicked = run_async(auto::page_set_checked(
                &app,
                Some(&info.instance_id),
                &selector,
                index,
                args.checked,
            ))?;
            let mut response = page_action_response("check", info);
            response["checked"] = json!(args.checked);
            response["changed"] = json!(clicked);
            Ok(Some(response))
        }
        methods::lxapp_page::DRAG => {
            let args: DragArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, index) = on_page(&app, &info, selector, index)?;
            let page = Some(info.instance_id.as_str());
            let from = run_async(drag_point(&app, page, &selector, index, true))?;
            let to = match (args.to, args.by) {
                (Some(_), Some(_)) => {
                    return Err("E_INVALID_ARG: pass `to` or `by`, not both".into());
                }
                (Some(to), None) => {
                    let (selector, index) = to.required()?;
                    let (selector, index) = on_page(&app, &info, selector, index)?;
                    run_async(drag_point(&app, page, &selector, index, false))?
                }
                (None, Some([dx, dy])) => [from[0] + dx, from[1] + dy],
                (None, None) => return Err("E_INVALID_ARG: drag needs `to` or `by`".into()),
            };
            // A drag is a pressed pointer: a finger, or the mouse on a desktop (whose default
            // input, the trackpad, scrolls instead).
            let input = {
                use lingxia_platform::traits::gesture::GestureInput;
                use lingxia_platform::traits::prelude::*;
                let platform =
                    lxapp::get_platform().ok_or("platform is not initialized".to_string())?;
                if platform.gesture_inputs().contains(&GestureInput::Touch) {
                    GestureInput::Touch
                } else {
                    GestureInput::Mouse
                }
            };
            let gesture: crate::devtool::AppGestureArgs = serde_json::from_value(json!({
                "appid": info.appid,
                "page": info.instance_id,
                "input": input,
                "shape": {
                    "kind": "line", "from": from, "to": to,
                    "duration_ms": args.duration_ms.unwrap_or(400.0), "hold_ms": 100.0,
                },
            }))
            .map_err(|err| err.to_string())?;
            run_async(crate::devtool::perform_app_gesture(gesture))?;
            let mut response = page_action_response("drag", info);
            response["from"] = json!(from);
            response["to"] = json!(to);
            Ok(Some(response))
        }
        methods::lxapp_page::TYPE => {
            let args: TextActionArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            if args.feedback {
                let (appid, layer) = feedback_layer(args.appid.as_deref(), args.page.as_deref())?;
                let typing = GpuAction::Type { text: args.text };
                run_async(layer.act(&selector, index, typing))?;
                return Ok(Some(feedback_action_response("type", appid)));
            }
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, index) = on_page(&app, &info, selector, index)?;
            run_async(crate::devtool::lxapp_dev_page_type(
                Some(&info.appid),
                Some(&info.instance_id),
                &selector,
                index,
                &args.text,
            ))?;
            Ok(Some(page_action_response("type", info)))
        }
        methods::lxapp_page::FILL => {
            let args: TextActionArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            if args.feedback {
                let (appid, layer) = feedback_layer(args.appid.as_deref(), args.page.as_deref())?;
                let fill = GpuAction::Fill {
                    text: args.text,
                    force: false,
                };
                run_async(layer.act(&selector, index, fill))?;
                return Ok(Some(feedback_action_response("fill", appid)));
            }
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, index) = on_page(&app, &info, selector, index)?;
            run_async(crate::devtool::lxapp_dev_page_fill(
                Some(&info.appid),
                Some(&info.instance_id),
                &selector,
                index,
                &args.text,
            ))?;
            Ok(Some(page_action_response("fill", info)))
        }
        methods::lxapp_page::SELECT_OPTION => {
            let args: SelectOptionArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, index) = on_page(&app, &info, selector, index)?;
            run_async(crate::devtool::lxapp_dev_page_select_option(
                Some(&info.appid),
                Some(&info.instance_id),
                &selector,
                index,
                &args.value,
            ))?;
            Ok(Some(page_action_response("select_option", info)))
        }
        methods::lxapp_page::PRESS => {
            let args: PressArgs = parse_args(handler, args)?;
            let target = args.target.optional()?;
            let (selector, index) = match &target {
                Some((selector, index)) => (Some(selector.as_str()), *index),
                None => (None, None),
            };
            if args.feedback {
                let (appid, layer) = feedback_layer(args.appid.as_deref(), args.page.as_deref())?;
                let press = GpuAction::Press { key: args.key };
                run_async(layer.act(selector.unwrap_or(""), index, press))?;
                return Ok(Some(feedback_action_response("press", appid)));
            }
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let target = target
                .map(|(selector, index)| on_page(&app, &info, selector, index))
                .transpose()?;
            let (selector, index) = match &target {
                Some((selector, index)) => (Some(selector.as_str()), *index),
                None => (None, None),
            };
            run_async(crate::devtool::lxapp_dev_page_press(
                Some(&info.appid),
                Some(&info.instance_id),
                &args.key,
                selector,
                index,
            ))?;
            Ok(Some(page_action_response("press", info)))
        }
        methods::lxapp_page::SCROLL => {
            let args: ScrollArgs = parse_args(handler, args)?;
            let info =
                crate::devtool::lxapp_dev_page_info(args.appid.as_deref(), args.page.as_deref())?;
            run_async(crate::devtool::lxapp_dev_page_scroll(
                Some(&info.appid),
                Some(&info.instance_id),
                args.dx,
                args.dy,
            ))?;
            Ok(Some(page_action_response("scroll", info)))
        }
        methods::lxapp_page::SCROLL_TO => {
            let args: SelectorActionArgs = parse_args(handler, args)?;
            let (selector, index) = args.target.required()?;
            let (app, info) = page_target(args.appid.as_deref(), args.page.as_deref())?;
            let (selector, _) = on_page(&app, &info, selector, index)?;
            run_async(crate::devtool::lxapp_dev_page_scroll_to(
                Some(&info.appid),
                Some(&info.instance_id),
                &selector,
            ))?;
            Ok(Some(page_action_response("scroll_to", info)))
        }
        methods::lxapp_page::BACK => {
            let args: BackArgs = parse_args(handler, args)?;
            let info = run_async(crate::devtool::lxapp_dev_nav_back(
                args.appid.as_deref(),
                args.delta.unwrap_or(1),
            ))?;
            Ok(Some(json!({ "ok": true, "action": "back", "page": info })))
        }
        methods::lxapp_page::SCREENSHOT => {
            let parsed: PageTargetArgs = parse_args(handler, args)?;
            if parsed.feedback {
                let (appid, layer) =
                    feedback_layer(parsed.appid.as_deref(), parsed.page.as_deref())?;
                let bytes = run_async(layer.screenshot(true))?;
                return Ok(Some(png_response(
                    "feedback",
                    "css_pixels",
                    &bytes,
                    [("appid", json!(appid))],
                )));
            }
            let (info, bytes) = run_async(crate::devtool::lxapp_dev_page_screenshot_with_info(
                parsed.appid.as_deref(),
                parsed.page.as_deref(),
            ))?;
            Ok(Some(png_response(
                "page",
                "css_pixels",
                &bytes,
                [
                    ("appid", json!(info.appid)),
                    ("page", json!(info.name)),
                    ("path", json!(info.path)),
                    ("instance_id", json!(info.instance_id)),
                ],
            )))
        }
        // Routed here by its `lxapp.page.` prefix.
        methods::lxapp::HOT_SWAP => {
            let args: HotSwapArgs = parse_args(handler, args)?;
            Ok(Some(hot_swap_response(&args)?))
        }
        methods::lxapp::RELOAD_VIEW => {
            let args: ReloadViewArgs = parse_args(handler, args)?;
            let results: Vec<Value> = args
                .paths
                .iter()
                .zip(lingxia::dev::reload_web_pages(&args.appid, &args.paths)?)
                .map(|(path, outcome)| match outcome {
                    Ok(pages) => json!({ "path": path, "pages": pages }),
                    Err(error) => json!({ "path": path, "error": error }),
                })
                .collect();
            Ok(Some(
                json!({ "ok": true, "action": "reload_view", "results": results }),
            ))
        }
        methods::lxapp::THEME => {
            let args: ThemeArgs = parse_args(handler, args)?;
            let pack = args.pack.map(|pack| pack.to_string());
            let pages = lingxia::dev::apply_dev_theme(
                args.appid.as_deref(),
                pack.as_deref(),
                args.written,
            )?;
            Ok(Some(
                json!({ "ok": true, "action": "theme", "pages": pages }),
            ))
        }
        methods::lxapp::PROBLEMS => {
            let args: ProblemsArgs = parse_args(handler, args)?;
            let pages = lingxia::dev::show_dev_problems(&args.appid, args.report.as_deref());
            Ok(Some(
                json!({ "ok": true, "action": "problems", "pages": pages }),
            ))
        }
        _ => Err(format!("unknown lxapp page handler: {}", handler)),
    }
}

fn page_list_response(pages: Vec<crate::devtool::LxAppDevPageInfo>) -> Value {
    let appid = pages
        .first()
        .map(|page| page.appid.clone())
        .unwrap_or_default();
    json!({
        "appid": appid,
        "pages_count": pages.len(),
        "opened_pages_count": pages.iter().filter(|page| page.opened).count(),
        "pages": pages,
    })
}

/// The app and page an action addresses.
fn page_target(
    appid: Option<&str>,
    page: Option<&str>,
) -> Result<(Arc<lxapp::LxApp>, crate::devtool::LxAppDevPageInfo), String> {
    let info = crate::devtool::lxapp_dev_page_info(appid, page)?;
    let app = auto::resolve_lxapp(&info.appid)?;
    Ok((app, info))
}

/// A ref reaches a GPU page as `aria-ref=eN`; a WebView page's is its element's own selector.
fn on_page(
    app: &Arc<lxapp::LxApp>,
    info: &crate::devtool::LxAppDevPageInfo,
    selector: String,
    index: Option<usize>,
) -> Result<(String, Option<usize>), String> {
    match selector.strip_prefix("aria-ref=") {
        Some(reference) if !auto::page_is_gpu(app, Some(&info.instance_id)) => {
            let page = Some(info.instance_id.as_str());
            Ok((
                run_async(auto::web_ref_selector(app, page, reference))?,
                None,
            ))
        }
        _ => Ok((selector, index)),
    }
}

/// The centre of a drag's element in page CSS pixels. The pressed element must be one a
/// finger can reach; the drop target need only be on screen.
async fn drag_point(
    app: &Arc<lxapp::LxApp>,
    page: Option<&str>,
    selector: &str,
    index: Option<usize>,
    pressed: bool,
) -> Result<[f64; 2], String> {
    let found = auto::page_query(app, page, selector, index, false, Some(0)).await?;
    if found["exists"] == false {
        return Err(format!("E_NOT_FOUND: no element matches {selector}"));
    }
    if found["visible"] == false || found["inViewport"] == false {
        return Err(format!(
            "E_NOT_VISIBLE: {selector} is not on screen; scroll it into view first"
        ));
    }
    if pressed && found["enabled"] == false {
        return Err(format!("E_DISABLED: {selector} is disabled"));
    }
    let rect = &found["rect"];
    match (rect["centerX"].as_f64(), rect["centerY"].as_f64()) {
        (Some(x), Some(y)) => Ok([x, y]),
        _ => Err(format!("E_NOT_VISIBLE: {selector} has no box")),
    }
}

/// `--feedback`: the app whose window feedback layer is meant; no page name reaches it.
fn feedback_app(appid: Option<&str>, page: Option<&str>) -> Result<Arc<lxapp::LxApp>, String> {
    if page.is_some() {
        return Err("--feedback targets the feedback layer, not a page: drop --page".into());
    }
    auto::resolve_lxapp(appid.unwrap_or("current"))
}

/// The open feedback layer over the app's window, or `E_PAGE_NOT_READY`.
fn feedback_layer(
    appid: Option<&str>,
    page: Option<&str>,
) -> Result<(String, Arc<dyn GpuPageAutomation>), String> {
    let app = feedback_app(appid, page)?;
    let layer = auto::feedback(&app)?;
    Ok((app.appid.clone(), layer))
}

fn feedback_action_response(action: &'static str, appid: String) -> Value {
    json!({ "ok": true, "action": action, "feedback": { "appid": appid } })
}

fn page_action_response(action: &'static str, page: crate::devtool::LxAppDevPageInfo) -> Value {
    json!({ "ok": true, "action": action, "page": page })
}

fn parse_args<T>(handler: &str, args: Option<Value>) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    serde_json::from_value(args.unwrap_or_else(|| json!({})))
        .map_err(|err| format!("invalid args for {}: {}", handler, err))
}

#[derive(Deserialize, Default)]
struct AppArgs {
    #[serde(default)]
    appid: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct FrameArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    window_ms: Option<u64>,
}

#[derive(Deserialize)]
struct LoseDeviceArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
}

#[derive(Deserialize)]
struct HudArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    on: bool,
}

#[derive(Deserialize, Default)]
struct PageTargetArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    feedback: bool,
}

#[derive(Deserialize)]
struct WaitArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(default, rename = "selector")]
    selector: Option<String>,
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    state: Option<crate::devtool::LxAppDevPageWaitState>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Deserialize)]
struct EvalArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    js: String,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Deserialize)]
struct QueryArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    selector: String,
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    all: bool,
    #[serde(default)]
    full: bool,
    #[serde(default)]
    max_text: Option<usize>,
    #[serde(default)]
    feedback: bool,
}

/// An element: a `selector` (with `index` among its matches) or a snapshot `ref`.
#[derive(Deserialize, Default)]
struct TargetArgs {
    #[serde(default)]
    selector: Option<String>,
    #[serde(default, rename = "ref")]
    reference: Option<String>,
    #[serde(default)]
    index: Option<usize>,
}

impl TargetArgs {
    /// The element as the page's query takes it; a ref travels as `aria-ref=eN`.
    fn optional(self) -> Result<Option<(String, Option<usize>)>, String> {
        match (self.selector, self.reference) {
            (Some(_), Some(_)) => Err("E_INVALID_ARG: pass a selector or a ref, not both".into()),
            (None, None) if self.index.is_some() => {
                Err("E_INVALID_ARG: index needs a selector".into())
            }
            (None, None) => Ok(None),
            (None, Some(_)) if self.index.is_some() => {
                Err("E_INVALID_ARG: index applies to a selector, not a ref".into())
            }
            (None, Some(reference)) => {
                if reference
                    .strip_prefix('e')
                    .is_none_or(|n| n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()))
                {
                    return Err(format!(
                        "E_INVALID_ARG: `{reference}` is not a snapshot ref (e.g. e12)"
                    ));
                }
                Ok(Some((format!("aria-ref={reference}"), None)))
            }
            (Some(selector), None) => Ok(Some((selector, self.index))),
        }
    }

    fn required(self) -> Result<(String, Option<usize>), String> {
        self.optional()?.ok_or_else(|| {
            "E_INVALID_ARG: pass a selector or a ref (from `page snapshot`)".to_owned()
        })
    }
}

#[derive(Deserialize)]
struct SnapshotArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    feedback: bool,
    #[serde(flatten)]
    root: TargetArgs,
    #[serde(flatten)]
    options: auto::snapshot::SnapshotOptions,
}

#[derive(Deserialize)]
struct SelectorActionArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(flatten)]
    target: TargetArgs,
    #[serde(default)]
    feedback: bool,
}

#[derive(Deserialize)]
struct CheckArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(flatten)]
    target: TargetArgs,
    checked: bool,
}

#[derive(Deserialize)]
struct DragArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(flatten)]
    target: TargetArgs,
    /// The element to drop on.
    #[serde(default)]
    to: Option<TargetArgs>,
    /// Or an offset `[dx, dy]` from where it is pressed.
    #[serde(default)]
    by: Option<[f64; 2]>,
    #[serde(default)]
    duration_ms: Option<f64>,
}

#[derive(Deserialize)]
struct TextActionArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(flatten)]
    target: TargetArgs,
    text: String,
    #[serde(default)]
    feedback: bool,
}

#[derive(Deserialize)]
struct ReloadViewArgs {
    appid: String,
    paths: Vec<String>,
}

#[derive(Deserialize)]
struct SelectOptionArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(flatten)]
    target: TargetArgs,
    value: String,
}

#[derive(Deserialize)]
struct ScrollArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    dx: f64,
    #[serde(default)]
    dy: f64,
}

#[derive(Deserialize)]
struct PressArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    page: Option<String>,
    key: String,
    #[serde(flatten)]
    target: TargetArgs,
    #[serde(default)]
    feedback: bool,
}

#[derive(Deserialize)]
struct BackArgs {
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    delta: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::page_list_response;

    #[test]
    fn a_target_is_a_selector_or_a_ref_never_both() {
        let target = |value: serde_json::Value| {
            serde_json::from_value::<super::TargetArgs>(value)
                .unwrap()
                .optional()
        };
        assert_eq!(
            target(serde_json::json!({"ref": "e12"})).unwrap(),
            Some(("aria-ref=e12".to_owned(), None))
        );
        assert_eq!(
            target(serde_json::json!({"selector": "button", "index": 2})).unwrap(),
            Some(("button".to_owned(), Some(2)))
        );
        assert_eq!(target(serde_json::json!({})).unwrap(), None);
        for bad in [
            serde_json::json!({"ref": "e1", "selector": "a"}),
            serde_json::json!({"ref": "e1", "index": 0}),
            serde_json::json!({"ref": "12"}),
            serde_json::json!({"ref": "e"}),
            serde_json::json!({"index": 1}),
        ] {
            assert!(target(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_page_command_without_a_page_reaches_the_native_plugin_page_on_top() {
        use super::retarget;
        use serde_json::json;
        let front = Some(("home", "p9"));
        let target = |args| retarget(Some(args), front).unwrap();
        assert_eq!(
            target(json!({ "appid": "current", "selector": "#a" })),
            json!({ "appid": "home", "page": "p9", "selector": "#a" })
        );
        assert_eq!(
            target(json!({ "appid": "home" })),
            json!({ "appid": "home", "page": "p9" })
        );
        assert_eq!(
            retarget(None, front),
            Some(json!({ "appid": "home", "page": "p9" }))
        );
        for kept in [
            json!({ "appid": "other" }),
            json!({ "appid": "current", "page": "list" }),
            json!({ "appid": "current", "feedback": true }),
        ] {
            assert_eq!(target(kept.clone()), kept);
        }
        assert_eq!(retarget(None, None), None);
    }

    #[test]
    fn page_list_contract_contains_only_lxapp_pages() {
        let response = page_list_response(Vec::new());

        assert!(response.get("pages").is_some());
        assert!(response.get("surfaces").is_none());
    }

    #[test]
    fn a_theme_push_names_its_lxapp_or_the_host() {
        let app: super::ThemeArgs =
            serde_json::from_value(serde_json::json!({"appid": "a", "pack": {"name": "x"}}))
                .unwrap();
        assert_eq!(app.appid.as_deref(), Some("a"));
        let host: super::ThemeArgs =
            serde_json::from_value(serde_json::json!({"pack": {"name": "x"}})).unwrap();
        assert!(host.appid.is_none() && host.pack.is_some_and(|pack| pack["name"] == "x"));
        let gone: super::ThemeArgs =
            serde_json::from_value(serde_json::json!({"appid": "a", "pack": null})).unwrap();
        assert!(gone.pack.is_none());
        assert!(serde_json::from_value::<super::ThemeArgs>(serde_json::json!({})).is_err());
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProblemsArgs {
    appid: String,
    /// The type-check's report; `null` once the project is clean.
    report: Option<String>,
}

#[derive(serde::Deserialize)]
struct ThemeArgs {
    /// The lxapp whose `theme.json` was saved; without it, the host's `themes/` file.
    #[serde(default)]
    appid: Option<String>,
    /// The completed, checked pack; `null` once the file is gone.
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    pack: Option<Value>,
    written: Option<Value>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HotSwapArgs {
    appid: String,
    /// Every page of one edit: one bundle sync swaps them all.
    paths: Vec<String>,
}

/// `results` for each of `paths`, and the pages swapped in all.
fn hot_swap_response(args: &HotSwapArgs) -> Result<Value, String> {
    if args.paths.is_empty() {
        return Err("hot_swap needs at least one path".into());
    }
    let outcomes = lingxia::dev::hot_swap_gpu_pages(&args.appid, &args.paths)?;
    let results: Vec<Value> = args
        .paths
        .iter()
        .zip(outcomes)
        .map(|(path, outcome)| match outcome {
            Ok(pages) => json!({ "path": path, "pages": pages }),
            Err(error) => json!({ "path": path, "error": error }),
        })
        .collect();
    let pages: u64 = results.iter().filter_map(|r| r["pages"].as_u64()).sum();
    Ok(json!({ "ok": true, "action": "hot_swap", "pages": pages, "results": results }))
}
