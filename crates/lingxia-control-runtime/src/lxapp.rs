use crate::util::run_async;
use lingxia_control_protocol::methods;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_EVAL_TIMEOUT: Duration = Duration::from_secs(5);

async fn wait_for_open_page(
    mut current_page: impl FnMut() -> Option<String>,
    timeout: Duration,
) -> Result<String, String> {
    tokio::time::timeout(timeout, async {
        loop {
            if let Some(instance_id) = current_page() {
                return instance_id;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .map_err(|_| "lxapp open timed out waiting for its first page".to_string())
}

pub(crate) fn handle_lxapp_command(
    handler: &str,
    args: Option<Value>,
) -> Option<Result<Option<Value>, String>> {
    if !handler.starts_with("lxapp.") {
        return None;
    }

    Some(handle_lxapp_command_impl(handler, args))
}

/// Report the selected session's automation capabilities. Runtime-known facts
/// (platform, page-input support) are resolved here; the CLI adds session id.
fn build_doctor() -> Value {
    let page_input = lingxia::dev::lxapp_dev_page_input_supported();
    let is_desktop = cfg!(any(target_os = "windows", target_os = "macos"));
    let platform = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(all(target_os = "linux", target_env = "ohos")) {
        "harmony"
    } else {
        "unknown"
    };
    let backend = if is_desktop {
        "runner"
    } else {
        "lingxia_mobile"
    };
    let page_input = if page_input {
        let tier = if is_desktop {
            "native"
        } else if cfg!(target_os = "android") {
            "hybrid"
        } else {
            "js"
        };
        json!({ "supported": true, "tier": tier, "coordinate_space": "css_pixels" })
    } else {
        json!({ "supported": false, "reason": "no first-class page input bridge" })
    };
    json!({
        "target": "lxapp",
        "platform": platform,
        "backend": backend,
        "capabilities": {
            "page_screenshot": { "supported": true },
            "page_input": page_input,
            "runner": { "supported": is_desktop },
        },
        "coordinate_spaces": {
            "page": "css_pixels"
        }
    })
}

fn handle_lxapp_command_impl(handler: &str, args: Option<Value>) -> Result<Option<Value>, String> {
    match handler {
        methods::lxapp::LIST => {
            let args: ListArgs = parse_args(handler, args)?;
            let (current_appid, _, current_session_id) = lxapp::get_current_lxapp();
            let mut apps: Vec<Value> = lxapp::list_lxapps()
                .into_iter()
                .filter(|app| args.all || app.status == "opened" || app.status == "opening")
                .map(|app| {
                    let current =
                        app.appid == current_appid && app.session_id == current_session_id;
                    json!({
                        "appid": app.appid,
                        "name": app.app_name,
                        "status": app.status,
                        "current": current,
                        "page": app.current_page,
                        "pages_count": app.pages_count,
                    })
                })
                .collect();
            apps.sort_by(|a, b| {
                let a_current = a.get("current").and_then(Value::as_bool).unwrap_or(false);
                let b_current = b.get("current").and_then(Value::as_bool).unwrap_or(false);
                b_current.cmp(&a_current).then_with(|| {
                    a.get("appid")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .cmp(b.get("appid").and_then(Value::as_str).unwrap_or(""))
                })
            });
            Ok(Some(Value::Array(apps)))
        }
        methods::lxapp::DOCTOR => Ok(Some(build_doctor())),
        methods::lxapp::CURRENT => {
            let (appid, path, _) = lxapp::get_current_lxapp();
            Ok(Some(json!({
                "appid": appid,
                "path": path,
            })))
        }
        methods::lxapp::INFO => {
            let args: AppArgs = parse_args(handler, args)?;
            let app = resolve_app(&args.appid)?;
            lxapp_runtime_info_value(&app).map(Some)
        }
        methods::lxapp::PAGES => {
            let args: AppArgs = parse_args(handler, args)?;
            let app = resolve_app(&args.appid)?;
            let info = app.runtime_info();
            let pages = info
                .page_entries
                .iter()
                .map(|page| {
                    json!({
                        "name": page.name,
                        "path": page.path,
                        "current": info.current_page.as_deref().is_some_and(|current| page_paths_match(current, &page.path)),
                        "in_stack": info.page_stack.iter().any(|stack_page| page_paths_match(stack_page, &page.path)),
                    })
                })
                .collect::<Vec<_>>();
            Ok(Some(json!({
                "appid": info.appid,
                "pages_count": info.pages_count,
                "pages": pages,
            })))
        }
        methods::lxapp::EVAL => {
            let args: EvalArgs = parse_args(handler, args)?;
            let app = resolve_app(&args.appid)?;
            let timeout = Duration::from_millis(args.timeout_ms.unwrap_or_else(|| {
                u64::try_from(DEFAULT_EVAL_TIMEOUT.as_millis()).unwrap_or(5000)
            }));
            let value = run_async(async move {
                tokio::time::timeout(timeout, app.eval_logic(args.script))
                    .await
                    .map_err(|_| format!("lxapp eval timed out after {}ms", timeout.as_millis()))?
                    .map_err(|err| err.to_string())
            })?;
            Ok(Some(json!({ "value": value })))
        }
        methods::lxapp::OPEN => {
            let args: OpenArgs = parse_args(handler, args)?;
            let channel = parse_open_channel(args.channel.as_deref())?;
            let requested = args
                .placement
                .as_ref()
                .map(|placement| parse_open_region(&placement.region))
                .transpose()?;
            let options = lxapp::LxAppStartupOptions::new(args.path.as_deref().unwrap_or(""))
                .set_release_type(channel);
            let same_channel = args.channel.is_none()
                || lxapp::try_get(&args.appid).is_some_and(|app| app.release_type() == channel);
            // Asides are registered and shown through the app that owns the
            // window's shell, as they are for the Logic API.
            let shell = lingxia_host_config::home_app_id().and_then(lxapp::try_get);
            // Whoever asked reads its state next, often from a terminal that covers the window.
            let _looks_on = lxapp::someone_looks_on(Some(&args.appid));
            let app = match open_plan(lxapp::open_region(&args.appid), requested, same_channel) {
                // Already open: show it where it is. Where the user put an
                // app is their layout; an open only brings it into view. It
                // skips the update/admission check a cold open runs, as the
                // Logic API's reuse does.
                OpenPlan::Show(region) => {
                    let app = run_async(lxapp::show_lxapp_in_region(
                        shell.as_deref(),
                        &args.appid,
                        region,
                        None,
                    ))?;
                    if !options.path.trim().is_empty() {
                        app.deliver_reopen(options).map_err(|err| err.to_string())?;
                    }
                    app
                }
                OpenPlan::Open(region) => {
                    let appid = args.appid.clone();
                    run_async(async move { lxapp::prepare_lxapp_open(&appid, channel).await })?;
                    lxapp::open_lxapp_in_region(
                        shell.as_deref(),
                        &args.appid,
                        region,
                        None,
                        options,
                    )
                    .map_err(|err| err.to_string())?
                }
            };
            let page = run_async(async {
                let timeout = Duration::from_secs(15);
                let deadline = tokio::time::Instant::now() + timeout;
                // Native containers create the initial page asynchronously.
                // Bind readiness to that instance only after it exists.
                let instance_id = wait_for_open_page(
                    || {
                        app.current_page()
                            .ok()
                            .map(|page| page.instance_id_string())
                    },
                    timeout,
                )
                .await?;
                crate::devtool::lxapp_dev_page_wait(
                    Some(&app.appid),
                    Some(&instance_id),
                    None,
                    None,
                    crate::devtool::LxAppDevPageWaitState::Ready,
                    deadline.saturating_duration_since(tokio::time::Instant::now()),
                )
                .await
            })?
            .page;
            Ok(Some(json!({
                "appid": app.appid,
                "path": page.path,
                "page": page,
                "surface": settled_presence(&app.appid).map(|presence| presence_json(&presence)),
            })))
        }
        methods::lxapp::CLOSE => {
            let args: AppArgs = parse_args(handler, args)?;
            let appid = resolve_appid(&args.appid)?;
            lxapp::close_lxapp(&appid).map_err(|err| err.to_string())?;
            Ok(Some(
                json!({ "ok": true, "action": "close", "appid": appid }),
            ))
        }
        methods::lxapp::RESTART => {
            let args: AppArgs = parse_args(handler, args)?;
            let appid = resolve_appid(&args.appid)?;
            let _looks_on = lxapp::someone_looks_on(Some(&appid));
            let page = run_async(crate::devtool::lxapp_dev_restart(
                &appid,
                Duration::from_secs(15),
            ))?;
            Ok(Some(json!({
                "ok": true,
                "action": "restart",
                "appid": appid,
                "page": page,
            })))
        }
        methods::lxapp::ASIDE => {
            #[derive(Deserialize)]
            struct AsideArgs {
                #[serde(default)]
                appid: Option<String>,
                #[serde(default)]
                slot: Option<String>,
                collapsed: bool,
            }
            let args: AsideArgs = parse_args(handler, args)?;
            let appid = resolve_appid(args.appid.as_deref().unwrap_or("current"))?;
            let slot = args.slot.as_deref().unwrap_or("panel");
            let app =
                lxapp::try_get(&appid).ok_or_else(|| format!("lxapp is not active: {appid}"))?;
            let changed = app.set_shell_slot_collapsed(slot, args.collapsed);
            Ok(Some(json!({
                "ok": true,
                "appid": appid,
                "slot": slot,
                "collapsed": args.collapsed,
                "changed": changed,
            })))
        }
        methods::lxapp::UNINSTALL => {
            let args: AppArgs = parse_args(handler, args)?;
            let appid = resolve_appid(&args.appid)?;
            lxapp::uninstall_lxapp(&appid).map_err(|err| err.to_string())?;
            Ok(Some(
                json!({ "ok": true, "action": "uninstall", "appid": appid }),
            ))
        }
        _ => Err(format!("unknown lxapp handler: {}", handler)),
    }
}

/// `main` or `aside`.
fn parse_open_region(value: &str) -> Result<lxapp::LxAppOpenRegion, String> {
    match value.trim() {
        "main" => Ok(lxapp::LxAppOpenRegion::Main),
        "aside" => Ok(lxapp::LxAppOpenRegion::Aside),
        other => Err(format!(
            "placement.region must be `main` or `aside`; got `{other}`"
        )),
    }
}

/// Where the app actually is, as the core presents it (never the request).
fn presence_json(presence: &lxapp::ShellPresence) -> Value {
    json!({
        "id": presence.surface_id,
        "region": presence.region.as_str(),
        "presentation": presence.presentation.as_str(),
    })
}

/// What `lxapp.open` does with an app: a running app on the requested
/// channel is shown in the region it holds; otherwise it opens, in the
/// region it holds (another channel replaces it there) or the one requested,
/// the main by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenPlan {
    Show(lxapp::LxAppOpenRegion),
    Open(lxapp::LxAppOpenRegion),
}

fn open_plan(
    current: Option<lxapp::LxAppOpenRegion>,
    requested: Option<lxapp::LxAppOpenRegion>,
    same_channel: bool,
) -> OpenPlan {
    match current {
        Some(region) if same_channel => OpenPlan::Show(region),
        current => OpenPlan::Open(
            current
                .or(requested)
                .unwrap_or(lxapp::LxAppOpenRegion::Main),
        ),
    }
}

/// Where the app is once the shell has presented the open: the shell
/// commits it on its own thread, so read until the app is on screen (or
/// give up after a short while and report what the graph says then).
fn settled_presence(appid: &str) -> Option<lxapp::ShellPresence> {
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        let presence = lxapp::shell_presence(appid);
        if presence
            .as_ref()
            .is_none_or(|presence| presence.presentation.shown())
            || std::time::Instant::now() >= deadline
        {
            return presence;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn page_paths_match(left: &str, right: &str) -> bool {
    fn key(path: &str) -> &str {
        path.split(['?', '#'])
            .next()
            .unwrap_or(path)
            .trim_start_matches('/')
    }
    key(left) == key(right)
}

fn lxapp_runtime_info_value(app: &Arc<lxapp::LxApp>) -> Result<Value, String> {
    let mut value = serde_json::to_value(app.runtime_info()).map_err(|err| err.to_string())?;
    if let Value::Object(map) = &mut value {
        map.remove("session_id");
        map.remove("current_page");
        map.remove("initial_route");
        map.remove("pages_count");
        map.remove("page_entries");
        map.remove("page_stack");
    }
    Ok(value)
}

fn resolve_app(raw: &str) -> Result<Arc<lxapp::LxApp>, String> {
    let appid = resolve_appid(raw)?;
    if let Some(app) = lxapp::try_get(&appid) {
        return Ok(app);
    }
    ensure_lxapp_available(&appid, lxapp::default_channel())
}

fn ensure_lxapp_available(
    appid: &str,
    release_type: lxapp::Channel,
) -> Result<Arc<lxapp::LxApp>, String> {
    if let Some(app) = lxapp::try_get(appid) {
        return Ok(app);
    }
    if lxapp::installed_lxapp_path(appid, release_type).is_some() {
        return lxapp::ensure_lxapp(appid, release_type).map_err(|err| err.to_string());
    }
    // Only host-shipped assets are builtin. A catalog app that is not installed
    // yet must not be pinned to bundled assets — that lookup poisons later
    // opens of the same appid after the package is downloaded.
    if lxapp::bundled_lxapp_asset_available(appid) {
        lxapp::register_builtin_asset_bundle(appid.to_string());
        return lxapp::ensure_builtin_lxapp(appid).map_err(|err| err.to_string());
    }
    Err(format!("lxapp '{appid}' is not installed"))
}

fn resolve_appid(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("current") {
        let (appid, _, _) = lxapp::get_current_lxapp();
        if appid.is_empty() {
            Err("no current lxapp".to_string())
        } else {
            Ok(appid)
        }
    } else if trimmed.is_empty() {
        Err("appid is required".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

fn parse_open_channel(value: Option<&str>) -> Result<lxapp::Channel, String> {
    lxapp::parse_optional_channel(value)
}

fn parse_args<T>(handler: &str, args: Option<Value>) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    serde_json::from_value(args.unwrap_or_else(|| json!({})))
        .map_err(|err| format!("invalid args for {}: {}", handler, err))
}

#[derive(Deserialize)]
struct ListArgs {
    #[serde(default)]
    all: bool,
}

#[derive(Deserialize)]
struct AppArgs {
    appid: String,
}

#[derive(Deserialize)]
struct EvalArgs {
    appid: String,
    script: String,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Deserialize)]
struct OpenArgs {
    appid: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    channel: Option<String>,
    /// Where an app that is not open yet goes; an open app is shown where
    /// it is.
    #[serde(default)]
    placement: Option<OpenPlacement>,
}

#[derive(Deserialize)]
struct OpenPlacement {
    /// `main` or `aside`.
    region: String,
}

#[cfg(test)]
mod tests {
    use super::{
        OpenArgs, OpenPlan, open_plan, page_paths_match, parse_open_channel, wait_for_open_page,
    };
    use lxapp::LxAppOpenRegion::{Aside, Main};
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn an_open_app_is_shown_where_it_is_and_a_new_one_opens_where_asked() {
        // Running on the requested channel: shown in its region, whatever
        // was asked; the user's layout wins over the request.
        assert_eq!(
            open_plan(Some(Aside), Some(Main), true),
            OpenPlan::Show(Aside)
        );
        assert_eq!(
            open_plan(Some(Main), Some(Aside), true),
            OpenPlan::Show(Main)
        );
        assert_eq!(open_plan(Some(Aside), None, true), OpenPlan::Show(Aside));
        // Another channel replaces it in the region it holds.
        assert_eq!(
            open_plan(Some(Aside), Some(Main), false),
            OpenPlan::Open(Aside)
        );
        // Not open: the requested region, the main by default.
        assert_eq!(open_plan(None, Some(Aside), true), OpenPlan::Open(Aside));
        assert_eq!(open_plan(None, None, true), OpenPlan::Open(Main));
        assert_eq!(open_plan(None, None, false), OpenPlan::Open(Main));
    }

    #[test]
    fn omitted_open_channel_follows_host_env_default() {
        // AppConfig is unset in this crate's tests, so env defaults to prod
        // and the derived channel is release.
        assert_eq!(parse_open_channel(None).unwrap(), lxapp::Channel::Release);
        assert_eq!(
            parse_open_channel(Some("draft")).unwrap(),
            lxapp::Channel::Draft
        );
        assert!(parse_open_channel(Some("develop")).is_err());
        assert!(parse_open_channel(Some("preview")).is_err());
    }

    #[test]
    fn open_args_read_channel_not_release_type() {
        let args: OpenArgs = serde_json::from_value(json!({ "appid": "shop" })).unwrap();
        assert!(args.channel.is_none());
        let args: OpenArgs =
            serde_json::from_value(json!({ "appid": "shop", "channel": "draft" })).unwrap();
        assert_eq!(args.channel.as_deref(), Some("draft"));
        let args: OpenArgs =
            serde_json::from_value(json!({ "appid": "shop", "release_type": "draft" })).unwrap();
        assert!(args.channel.is_none());
    }

    #[test]
    fn open_args_read_a_placement_region() {
        let args: OpenArgs = serde_json::from_value(json!({ "appid": "shop" })).unwrap();
        assert!(args.placement.is_none());
        let args: OpenArgs =
            serde_json::from_value(json!({ "appid": "shop", "placement": { "region": "aside" } }))
                .unwrap();
        assert_eq!(
            super::parse_open_region(&args.placement.unwrap().region).unwrap(),
            lxapp::LxAppOpenRegion::Aside
        );
        assert!(super::parse_open_region("side").is_err());
    }

    #[tokio::test]
    async fn open_waits_for_asynchronously_created_page() {
        let mut probes = 0;
        let page = wait_for_open_page(
            || {
                probes += 1;
                (probes == 2).then(|| "page-instance".to_string())
            },
            Duration::from_secs(1),
        )
        .await
        .unwrap();
        assert_eq!(page, "page-instance");
        assert_eq!(probes, 2);
    }

    #[tokio::test]
    async fn open_page_wait_is_bounded() {
        let error = wait_for_open_page(|| None, Duration::from_millis(1))
            .await
            .unwrap_err();
        assert!(error.contains("timed out waiting for its first page"));
    }

    #[test]
    fn configured_page_status_ignores_query_and_leading_slash() {
        assert!(page_paths_match("/pages/home?tab=1", "pages/home"));
        assert!(page_paths_match("pages/home#section", "/pages/home"));
        assert!(!page_paths_match("pages/home", "pages/profile"));
    }
}
