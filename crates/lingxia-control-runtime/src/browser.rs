#[cfg(feature = "browser")]
use crate::util::run_async;
#[cfg(feature = "browser")]
use lingxia_control_protocol::methods;
#[cfg(feature = "browser")]
use serde::Deserialize;
use serde_json::Value;
#[cfg(feature = "browser")]
use serde_json::json;
#[cfg(feature = "browser")]
use std::time::Duration;
#[cfg(feature = "browser")]
const DEFAULT_BROWSER_WAIT_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(feature = "browser")]
const DEFAULT_QUERY_TEXT_LIMIT: usize = 4096;

pub(crate) fn handle_browser_command(
    handler: &str,
    args: Option<Value>,
) -> Option<Result<Option<Value>, String>> {
    if !is_browser_handler(handler) {
        return None;
    }

    Some(handle_browser_command_impl(handler, args))
}

/// Page commands (snapshot, ref actions), whose failures carry a typed kind and details.
pub(crate) fn handle_typed_browser_command(
    handler: &str,
    args: Option<Value>,
) -> Option<Result<Option<Value>, lingxia_control_protocol::ControlError>> {
    #[cfg(feature = "browser")]
    {
        if crate::browser_page::is_page_handler(handler) {
            return Some(crate::browser_page::handle(handler, args));
        }
    }
    let _ = (handler, args);
    None
}

fn is_browser_handler(handler: &str) -> bool {
    handler.starts_with("browser.")
}

#[cfg(feature = "browser")]
fn handle_browser_command_impl(
    handler: &str,
    args: Option<Value>,
) -> Result<Option<Value>, String> {
    match handler {
        methods::browser::OPEN => {
            let args: OpenArgs = parse_args(handler, args)?;
            let region = match args.placement.as_ref().map(|p| p.region.trim()) {
                None | Some("main") => "main",
                Some("aside") => "aside",
                Some(other) => {
                    return Err(format!(
                        "placement.region must be `main` or `aside`; got `{other}`"
                    ));
                }
            };
            // Navigating a given tab keeps it where it is; a placement or an
            // owner only applies to a new page, and an owner only to one in
            // the side panel.
            if args.tab_id.is_some() && args.placement.is_some() {
                return Err("placement applies only to a new page, not with tab_id".to_string());
            }
            if args.owner.is_some() && region != "aside" {
                return Err("owner applies only to a page placed in the aside".to_string());
            }
            if region == "aside" {
                return open_side_panel_page(&args.url, args.owner.as_deref()).map(Some);
            }
            let navigates = args.tab_id.is_some();
            let tab_id = run_async(lingxia_browser::open_and_present(
                &args.url,
                args.tab_id.as_deref(),
            ))?;
            // A new tab is presented at the front of the main browser by
            // `open_and_present`; a navigated tab stays wherever it is,
            // which this call does not know.
            Ok(Some(if navigates {
                json!({ "tab_id": tab_id })
            } else {
                json!({
                    "tab_id": tab_id,
                    "surface": { "id": null, "region": "main", "presentation": "main" },
                })
            }))
        }
        methods::browser::TABS => {
            let _args: EmptyArgs = parse_args(handler, args)?;
            serde_json::to_value(lingxia_browser::tabs())
                .map(Some)
                .map_err(|err| err.to_string())
        }
        methods::browser::CURRENT => {
            let _args: EmptyArgs = parse_args(handler, args)?;
            serde_json::to_value(lingxia_browser::automation_current_tab())
                .map(Some)
                .map_err(|err| err.to_string())
        }
        methods::browser::ACTIVATE => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            let info = lingxia_browser::present(&tab_id).map_err(|err| err.to_string())?;
            serde_json::to_value(info)
                .map(Some)
                .map_err(|err| err.to_string())
        }
        methods::browser::CLOSE => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            lingxia_browser::close(&tab_id).map_err(|err| err.to_string())?;
            Ok(Some(browser_action_response("close", &tab_id, None)))
        }
        methods::browser::RELOAD => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            lingxia_browser::reload(&tab_id).map_err(|err| err.to_string())?;
            Ok(Some(browser_action_response("reload", &tab_id, None)))
        }
        methods::browser::BACK => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            lingxia_browser::go_back(&tab_id).map_err(|err| err.to_string())?;
            Ok(Some(browser_action_response("back", &tab_id, None)))
        }
        methods::browser::FORWARD => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            lingxia_browser::go_forward(&tab_id).map_err(|err| err.to_string())?;
            Ok(Some(browser_action_response("forward", &tab_id, None)))
        }
        methods::browser::UA_SHOW => {
            let _args: EmptyArgs = parse_args(handler, args)?;
            run_async(browser_user_agent_state()).map(Some)
        }
        methods::browser::UA_SET => {
            let args: UserAgentSetArgs = parse_args(handler, args)?;
            lingxia_browser::set_user_agent_override(Some(args.user_agent))
                .map_err(|err| err.to_string())?;
            let state = run_async(browser_user_agent_state())?;
            if args.reload {
                reload_live_browser_tabs()?;
            }
            Ok(Some(state))
        }
        methods::browser::UA_RESET => {
            let args: UserAgentResetArgs = parse_args(handler, args)?;
            lingxia_browser::set_user_agent_override(None).map_err(|err| err.to_string())?;
            let state = run_async(browser_user_agent_state())?;
            if args.reload {
                reload_live_browser_tabs()?;
            }
            Ok(Some(state))
        }
        methods::browser::EVAL => {
            let args: EvalArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            let timeout = wait_timeout(args.timeout_ms);
            run_async(async move {
                let initial_url = if args.wait_navigation {
                    Some(
                        lingxia_browser::current_url(&tab_id)
                            .await
                            .map_err(|err| err.to_string())?,
                    )
                } else {
                    None
                };
                let value = lingxia_browser::evaluate_javascript(&tab_id, &args.js)
                    .await
                    .map_err(|err| err.to_string())?;
                if let Some(initial_url) = initial_url {
                    let navigation = lingxia_browser::wait(
                        &tab_id,
                        lingxia_browser::BrowserWaitCondition::Navigation {
                            initial_url,
                            wait_until_complete: args.complete,
                        },
                        timeout,
                    )
                    .await
                    .map_err(|err| err.to_string())?;
                    Ok::<Option<Value>, String>(Some(json!({
                        "value": value,
                        "navigation": navigation,
                    })))
                } else {
                    Ok::<Option<Value>, String>(Some(value))
                }
            })
        }
        methods::browser::QUERY => {
            let args: SelectorArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            let max_text = if args.full {
                None
            } else {
                Some(args.max_text.unwrap_or(DEFAULT_QUERY_TEXT_LIMIT))
            };
            run_async(lingxia_browser::query_with_max_text(
                &tab_id,
                &args.selector,
                max_text,
            ))
            .and_then(|result| serde_json::to_value(result).map_err(|err| err.to_string()))
            .map(Some)
        }
        methods::browser::WAIT => {
            let args: WaitArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            let timeout = wait_timeout(args.timeout_ms);
            run_async(lingxia_browser::wait(&tab_id, args.condition, timeout))
                .and_then(|result| serde_json::to_value(result).map_err(|err| err.to_string()))
                .map(Some)
        }
        methods::browser::WAIT_URL => {
            let args: WaitUrlArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            let timeout = wait_timeout(args.timeout_ms);
            if args.url.is_some() == args.contains.is_some() {
                return Err("pass exactly one of url or contains".to_string());
            }
            let result = if let Some(text) = args.contains {
                run_async(lingxia_browser::wait_for_url_contains(
                    &tab_id, &text, timeout,
                ))
            } else {
                run_async(lingxia_browser::wait_for_url(
                    &tab_id,
                    &args.url.ok_or_else(|| "url is required".to_string())?,
                    timeout,
                ))
            }?;
            serde_json::to_value(result)
                .map(Some)
                .map_err(|err| err.to_string())
        }
        methods::browser::WAIT_NAVIGATION => {
            let args: WaitNavigationArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            let timeout = wait_timeout(args.timeout_ms);
            let result = if let Some(from_url) = args.from_url {
                run_async(lingxia_browser::wait(
                    &tab_id,
                    lingxia_browser::BrowserWaitCondition::Navigation {
                        initial_url: Some(from_url),
                        wait_until_complete: args.complete,
                    },
                    timeout,
                ))
            } else {
                run_async(lingxia_browser::wait_for_navigation(
                    &tab_id,
                    timeout,
                    args.complete,
                ))
            };
            result
                .and_then(|result| serde_json::to_value(result).map_err(|err| err.to_string()))
                .map(Some)
        }
        methods::browser::SCROLL => {
            let args: ScrollArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::scroll(&tab_id, args.dx, args.dy))?;
            Ok(Some(browser_action_response("scroll", &tab_id, None)))
        }
        methods::browser::COOKIES_LIST => {
            let args: CookieListArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            let cookies = if args.visible {
                run_async(lingxia_browser::list_cookies(&tab_id))
            } else {
                run_async(lingxia_browser::list_all_cookies(&tab_id))
            };
            cookies
                .and_then(|result| serde_json::to_value(result).map_err(|err| err.to_string()))
                .map(Some)
        }
        methods::browser::COOKIES_SET => {
            let args: CookieSetArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::set_cookie(&tab_id, args.cookie))?;
            Ok(Some(browser_action_response("cookies_set", &tab_id, None)))
        }
        methods::browser::COOKIES_DELETE => {
            let args: CookieDeleteArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::delete_cookie(
                &tab_id,
                &args.name,
                &args.domain,
                &args.path,
            ))?;
            Ok(Some(browser_action_response(
                "cookies_delete",
                &tab_id,
                None,
            )))
        }
        methods::browser::COOKIES_CLEAR => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::clear_cookies(&tab_id))?;
            Ok(Some(browser_action_response(
                "cookies_clear",
                &tab_id,
                None,
            )))
        }
        // Network capture is WebView2/CDP-only; on other runners these fall
        // through to "unknown handler" (and lxdev gates the subcommand on a
        // Windows session before ever sending them).
        #[cfg(target_os = "windows")]
        methods::browser::NETWORK_ENABLE => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::start_network_capture(&tab_id))?;
            Ok(Some(browser_action_response(
                "network_enable",
                &tab_id,
                None,
            )))
        }
        #[cfg(target_os = "windows")]
        methods::browser::NETWORK_DISABLE => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::stop_network_capture(&tab_id))?;
            Ok(Some(browser_action_response(
                "network_disable",
                &tab_id,
                None,
            )))
        }
        #[cfg(target_os = "windows")]
        methods::browser::NETWORK_LIST => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::network_entries(&tab_id))
                .and_then(|snapshot| serde_json::to_value(snapshot).map_err(|err| err.to_string()))
                .map(Some)
        }
        #[cfg(target_os = "windows")]
        methods::browser::NETWORK_CLEAR => {
            let args: TabArgs = parse_args(handler, args)?;
            let tab_id = resolve_tab_id(&args.tab_id)?;
            run_async(lingxia_browser::clear_network_capture(&tab_id))?;
            Ok(Some(browser_action_response(
                "network_clear",
                &tab_id,
                None,
            )))
        }
        // Network capture depends on the webview backend's devtools protocol and
        // is compiled in only where available (arms above). Elsewhere answer with
        // a clear capability error instead of the generic "unknown handler", so
        // callers can tell "not supported here" apart from a genuine typo.
        #[cfg(not(target_os = "windows"))]
        methods::browser::NETWORK_ENABLE
        | methods::browser::NETWORK_DISABLE
        | methods::browser::NETWORK_LIST
        | methods::browser::NETWORK_CLEAR => {
            Err("not supported: browser network capture is unavailable in this session".to_string())
        }
        _ => Err(format!("unknown browser handler: {}", handler)),
    }
}

#[cfg(feature = "browser")]
fn browser_action_response(action: &str, tab_id: &str, result: Option<Value>) -> Value {
    let mut response = match result {
        Some(Value::Object(object)) => object,
        Some(value) => {
            let mut object = serde_json::Map::new();
            object.insert("result".to_string(), value);
            object
        }
        None => serde_json::Map::new(),
    };
    response.insert("ok".to_string(), json!(true));
    response.insert("action".to_string(), json!(action));
    response.insert("tab_id".to_string(), json!(tab_id));
    Value::Object(response)
}

#[cfg(not(feature = "browser"))]
fn handle_browser_command_impl(
    handler: &str,
    _args: Option<Value>,
) -> Result<Option<Value>, String> {
    Err(format!(
        "{handler} needs WebView, which this app was built without: set `capabilities.webview: true` \
         in lingxia.yaml and rebuild"
    ))
}

#[cfg(feature = "browser")]
fn wait_timeout(timeout_ms: Option<u64>) -> Duration {
    timeout_ms
        .map(Duration::from_millis)
        .unwrap_or(DEFAULT_BROWSER_WAIT_TIMEOUT)
}

#[cfg(feature = "browser")]
async fn browser_user_agent_state() -> Result<Value, String> {
    let configured = lingxia_browser::configured_user_agent();
    let mut effective = None;
    for tab in lingxia_browser::tabs() {
        let Ok(value) =
            lingxia_browser::evaluate_javascript(&tab.tab_id, "navigator.userAgent").await
        else {
            continue;
        };
        if let Some(value) = value.as_str() {
            effective = Some(value.to_string());
            break;
        }
    }
    Ok(json!({
        "configured": configured,
        "effective": effective,
    }))
}

#[cfg(feature = "browser")]
fn reload_live_browser_tabs() -> Result<(), String> {
    let mut failures = Vec::new();
    for tab in lingxia_browser::tabs() {
        match lingxia_browser::reload(&tab.tab_id) {
            Ok(())
            | Err(lingxia_browser::BrowserAutomationError::TabNotFound(_))
            | Err(lingxia_browser::BrowserAutomationError::WebViewNotFound(_)) => {}
            Err(error) => failures.push(format!("{}: {error}", tab.tab_id)),
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "failed to reload browser tabs: {}",
            failures.join("; ")
        ))
    }
}

#[cfg(feature = "browser")]
pub(crate) fn resolve_tab_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("current") {
        return lingxia_browser::automation_current_tab()
            .map(|tab| tab.tab_id)
            .ok_or_else(|| "no current browser tab".to_string());
    }
    Ok(trimmed.to_string())
}

#[cfg(feature = "browser")]
fn parse_args<T>(handler: &str, args: Option<Value>) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    serde_json::from_value(args.unwrap_or_else(|| json!({})))
        .map_err(|err| format!("invalid args for {}: {}", handler, err))
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct EmptyArgs {}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct OpenArgs {
    url: String,
    #[serde(default)]
    tab_id: Option<String>,
    /// Where a new page goes: `main` (the main browser, default) or `aside`
    /// (a page of the side panel).
    #[serde(default)]
    placement: Option<OpenPlacement>,
    /// The lxapp a side-panel page belongs to (its opener); the shell's home
    /// lxapp when absent.
    #[serde(default)]
    owner: Option<String>,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct OpenPlacement {
    region: String,
}

/// Open `url` as a page of the side panel, owned by `owner`, the way
/// `lx.nav.open({ url }, { placement: 'aside' })` does, and report the browser
/// tab behind it (for the page tools) and where the core put it.
#[cfg(feature = "browser")]
fn open_side_panel_page(url: &str, owner: Option<&str>) -> Result<Value, String> {
    use lingxia_platform::traits::links::{Links, OpenUrlRequest, OpenUrlTarget, Opened};
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!(
            "a side-panel page needs an http(s) URL; got `{url}`"
        ));
    }
    let owner = owner
        .map(str::trim)
        .filter(|owner| !owner.is_empty())
        .or_else(|| lingxia_host_config::home_app_id())
        .and_then(lxapp::try_get)
        .ok_or_else(|| "no running lxapp to own the side-panel page".to_string())?;
    if owner.aside_browser_is_compact() {
        // A compact window has no side panel: the page opens in the compact
        // aside browser over the main, as the Logic API does.
        let opened = run_async(async {
            owner
                .platform
                .open_url(OpenUrlRequest {
                    owner_appid: owner.appid.clone(),
                    owner_session_id: owner.session_id(),
                    url: url.to_string(),
                    target: OpenUrlTarget::AsideBrowser,
                })
                .await
                .map_err(|err| err.to_string())
        })?;
        let Opened::InApp { tab: Some(tab_id) } = opened else {
            return Err("the compact browser did not name its tab".to_string());
        };
        return Ok(json!({
            "tab_id": tab_id,
            "surface": { "id": null, "region": "aside", "presentation": "overlay" },
        }));
    }
    let id = format!(
        "surface-control-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default()
    );
    // Tabs already open at this URL: a new page's tab is the one that is not.
    let existing = lingxia_browser::side_panel_tabs_for_url(url);
    let mut request =
        lxapp::PageSurfaceRequest::new(id.clone(), lxapp::PageSurfaceTarget::Url(url.to_string()));
    request.role = lxapp::SurfaceRole::Aside;
    request.kind = lxapp::SurfaceKind::Overlay;
    request.position = lxapp::SurfacePosition::Right;
    let surface = owner.open_surface(request).map_err(|err| err.to_string())?;
    // The platform creates the tab while presenting the surface. A reopen
    // of the same URL resolves to the page already there (another surface
    // id) and keeps its tab, the newest at that URL; a new page's tab is one
    // that was not there before.
    let reused = surface.id != id;
    let lookup = url.to_string();
    let tab_id = run_async(async move {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let tabs = lingxia_browser::side_panel_tabs_for_url(&lookup);
            let found = if reused {
                tabs.into_iter().next()
            } else {
                tabs.into_iter().find(|tab_id| !existing.contains(tab_id))
            };
            if let Some(tab_id) = found {
                return Ok(tab_id);
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(
                    "the side-panel page opened but its browser tab did not appear within 10s"
                        .to_string(),
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })?;
    let region = match surface.role {
        lxapp::SurfaceRole::Main => "main",
        _ => "aside",
    };
    Ok(json!({
        "tab_id": tab_id,
        "surface": {
            "id": surface.id,
            "region": region,
            "presentation": surface.presentation,
        },
    }))
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct TabArgs {
    tab_id: String,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct UserAgentSetArgs {
    user_agent: String,
    #[serde(default)]
    reload: bool,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct UserAgentResetArgs {
    #[serde(default)]
    reload: bool,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct CookieListArgs {
    tab_id: String,
    #[serde(default)]
    visible: bool,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct EvalArgs {
    tab_id: String,
    js: String,
    #[serde(default)]
    wait_navigation: bool,
    #[serde(default)]
    complete: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct WaitArgs {
    tab_id: String,
    condition: lingxia_browser::BrowserWaitCondition,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct WaitUrlArgs {
    tab_id: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    contains: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct WaitNavigationArgs {
    tab_id: String,
    #[serde(default)]
    from_url: Option<String>,
    #[serde(default)]
    complete: bool,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct SelectorArgs {
    tab_id: String,
    selector: String,
    #[serde(default)]
    max_text: Option<usize>,
    #[serde(default)]
    full: bool,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct ScrollArgs {
    tab_id: String,
    dx: f64,
    dy: f64,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct CookieSetArgs {
    tab_id: String,
    cookie: lingxia_browser::WebViewCookieSetRequest,
}

#[cfg(feature = "browser")]
#[derive(Deserialize)]
struct CookieDeleteArgs {
    tab_id: String,
    name: String,
    domain: String,
    #[serde(default = "default_cookie_path")]
    path: String,
}

#[cfg(feature = "browser")]
fn default_cookie_path() -> String {
    "/".to_string()
}

// No unit tests: any test rooting handle_browser_command_impl links the apple
// Swift-bridge symbols, which `cargo test --workspace` cannot resolve. UA
// validation and override plumbing are tested in lingxia-webview/src/traits.rs
// and lingxia-browser/src/tabs.rs.
