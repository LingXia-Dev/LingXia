//! Browser automation: element query, wait conditions, input (click/fill/type),
//! cookies, screenshots, and the native input host hook.

use crate::policy::normalize_url_for_wait_compare;
use crate::tabs::{
    browser_tab_path_for_runtime_id, browser_update_tab_info, lock_state, normalize_runtime_tab_id,
};
use crate::types::{
    BrowserAutomationError, BrowserElementInfo, BrowserNativeInputHost, BrowserWaitCondition,
    BrowserWaitResult,
};
use lingxia_webview::runtime::find_webview as find_managed_webview;
use lingxia_webview::{
    NetworkCaptureSnapshot, UserAgentOverride, WebView, WebViewController, WebViewCookie,
    WebViewCookieSameSite, WebViewCookieSetRequest,
};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const DEFAULT_QUERY_TEXT_LIMIT: usize = 4096;
const OPEN_WAIT_TIMEOUT: Duration = Duration::from_secs(5);
const OPEN_WAIT_INTERVAL: Duration = Duration::from_millis(50);

static BROWSER_NATIVE_INPUT_HOST: OnceLock<Arc<dyn BrowserNativeInputHost>> = OnceLock::new();

pub fn register_native_input_host(host: Arc<dyn BrowserNativeInputHost>) -> bool {
    BROWSER_NATIVE_INPUT_HOST.set(host).is_ok()
}

fn native_input_host() -> Option<&'static Arc<dyn BrowserNativeInputHost>> {
    BROWSER_NATIVE_INPUT_HOST.get()
}

pub(crate) async fn prepare_browser_tab_for_input(
    tab_id: &str,
) -> Result<(), BrowserAutomationError> {
    // Surface-hosted tabs are already visible in their owning overlay. Native
    // preparation is only for tabs that product browser chrome must present.
    if crate::tabs::is_standalone_tab(tab_id) {
        return Ok(());
    }
    if let Some(host) = native_input_host() {
        let mut last_error = None;
        for _ in 0..10 {
            match host.prepare_for_input(tab_id) {
                Ok(()) => return Ok(()),
                Err(error) => last_error = Some(error),
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        return Err(BrowserAutomationError::NativeInput(
            last_error.unwrap_or_else(|| format!("failed to prepare browser tab: {tab_id}")),
        ));
    }
    Ok(())
}

pub(crate) fn browser_tab_webview(tab_id: &str) -> Result<Arc<WebView>, BrowserAutomationError> {
    let normalized_tab_id = normalize_runtime_tab_id(tab_id)
        .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))?;
    let (session_id, create_token) = {
        let state = lock_state();
        state
            .tabs
            .get(&normalized_tab_id)
            .map(|tab| (tab.session_id, tab.create_token))
            .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))?
    };
    let path = browser_tab_path_for_runtime_id(&normalized_tab_id);
    let webtag = crate::webview::browser_webtag(&path, session_id, create_token);
    find_managed_webview(&webtag)
        .ok_or_else(|| BrowserAutomationError::WebViewNotFound(tab_id.to_string()))
}

fn build_browser_query_script(
    selector: &str,
    max_text_chars: Option<usize>,
) -> Result<String, BrowserAutomationError> {
    let selector_json = serde_json::to_string(selector)
        .map_err(|err| BrowserAutomationError::NativeInput(format!("invalid selector: {err}")))?;
    let max_text_json = serde_json::to_string(&max_text_chars).map_err(|err| {
        BrowserAutomationError::NativeInput(format!("invalid query limit: {err}"))
    })?;
    Ok(format!(
        r#"
(() => {{
  const selector = {selector_json};
  const maxText = {max_text_json};
  const truncate = (value) => {{
    const text = String(value ?? "");
    if (typeof maxText === "number" && maxText >= 0 && text.length > maxText) {{
      return {{ value: text.slice(0, maxText), truncated: true }};
    }}
    return {{ value: text, truncated: false }};
  }};
  if (typeof selector !== "string" || selector.trim() === "") {{
    throw new Error("selector must not be empty");
  }}
  let el;
  try {{
    el = document.querySelector(selector);
  }} catch (err) {{
    throw new Error("invalid selector: " + String(err && err.message ? err.message : err));
  }}
  if (!el) {{
    return {{
      exists: false,
      visible: false,
      enabled: false,
      editable: false
    }};
  }}

  const rect = el.getBoundingClientRect();
  const style = window.getComputedStyle(el);
  const disabled = !!el.disabled || el.getAttribute("aria-disabled") === "true";
  const tag = (el.tagName || "").toLowerCase();
  const inputType = tag === "input" ? String(el.type || "text").toLowerCase() : "";
  const blockedInputTypes = new Set([
    "button", "checkbox", "color", "file", "hidden", "image", "radio",
    "range", "reset", "submit"
  ]);
  const editable = !!el.isContentEditable ||
    (tag === "textarea" && !disabled && !el.readOnly) ||
    (tag === "input" && !disabled && !el.readOnly && !blockedInputTypes.has(inputType));
  const visible = rect.width > 0 &&
    rect.height > 0 &&
    rect.bottom > 0 &&
    rect.right > 0 &&
    rect.top < window.innerHeight &&
    rect.left < window.innerWidth &&
    style.visibility !== "hidden" &&
    style.display !== "none" &&
    Number(style.opacity || "1") !== 0;
  const hasValue = "value" in el;
  const text = truncate(String(el.innerText || el.textContent || "").replace(/\s+/g, " ").trim());
  const value = hasValue ? truncate(el.value ?? "") : null;
  return {{
    exists: true,
    visible,
    enabled: !disabled,
    editable,
    text: text.value,
    text_truncated: text.truncated,
    value: value ? value.value : null,
    value_truncated: value ? value.truncated : false,
    rect: {{
      left: rect.left,
      top: rect.top,
      width: rect.width,
      height: rect.height,
      right: rect.right,
      bottom: rect.bottom,
      center_x: rect.left + (rect.width / 2),
      center_y: rect.top + (rect.height / 2),
      viewport_width: window.innerWidth,
      viewport_height: window.innerHeight
    }}
  }};
}})()
"#
    ))
}

fn browser_tab_current_url(tab_id: &str) -> Result<Option<String>, BrowserAutomationError> {
    let normalized_tab_id = normalize_runtime_tab_id(tab_id)
        .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))?;
    let state = lock_state();
    state
        .tabs
        .get(&normalized_tab_id)
        .map(|tab| tab.current_url.clone().or_else(|| tab.pending_url.clone()))
        .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))
}

async fn browser_live_current_url(tab_id: &str) -> Result<Option<String>, BrowserAutomationError> {
    let state_url = browser_tab_current_url(tab_id)?;
    let webview = browser_tab_webview(tab_id)?;

    match webview.current_url().await {
        Ok(Some(url)) => {
            let _ = browser_update_tab_info(tab_id, Some(url.as_str()), None);
            Ok(Some(url))
        }
        Ok(None) => Ok(state_url),
        Err(_) => Ok(state_url),
    }
}

pub async fn browser_current_url(tab_id: &str) -> Result<Option<String>, BrowserAutomationError> {
    browser_live_current_url(tab_id).await
}

fn wait_condition_label(condition: &BrowserWaitCondition) -> String {
    match condition {
        BrowserWaitCondition::Loaded => "loaded".to_string(),
        BrowserWaitCondition::SelectorExists { selector } => format!("selector exists {selector}"),
        BrowserWaitCondition::SelectorVisible { selector } => {
            format!("selector visible {selector}")
        }
        BrowserWaitCondition::SelectorHidden { selector } => {
            format!("selector hidden {selector}")
        }
        BrowserWaitCondition::SelectorEditable { selector } => {
            format!("selector editable {selector}")
        }
        BrowserWaitCondition::JsTrue { .. } => "js returns true".to_string(),
        BrowserWaitCondition::UrlEquals { url } => format!("url equals {url}"),
        BrowserWaitCondition::UrlContains { text } => format!("url contains {text}"),
        BrowserWaitCondition::Navigation { .. } => "navigation".to_string(),
    }
}

fn duration_ms_u64(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

struct BrowserWaitCheck {
    matched: bool,
    current_url: Option<String>,
    element: Option<BrowserElementInfo>,
    value: Option<serde_json::Value>,
}

async fn check_wait_condition(
    tab_id: &str,
    condition: &BrowserWaitCondition,
) -> Result<BrowserWaitCheck, BrowserAutomationError> {
    match condition {
        BrowserWaitCondition::Loaded => {
            let document = browser_document(tab_id).await?;
            // The old document stays `complete` until the new one commits.
            let committed = match browser_live_current_url(tab_id).await? {
                Some(live) => document.is_at(|url| url == normalize_url_for_wait_compare(&live)),
                None => true,
            };
            Ok(BrowserWaitCheck {
                matched: committed && document.ready_state == "complete",
                value: Some(document.ready_state.clone().into()),
                current_url: document.url,
                element: None,
            })
        }
        BrowserWaitCondition::SelectorExists { selector } => {
            let element = browser_query(tab_id, selector).await?;
            Ok(BrowserWaitCheck {
                matched: element.exists,
                current_url: browser_live_current_url(tab_id).await?,
                element: Some(element),
                value: None,
            })
        }
        BrowserWaitCondition::SelectorVisible { selector } => {
            let element = browser_query(tab_id, selector).await?;
            Ok(BrowserWaitCheck {
                matched: element.exists && element.visible,
                current_url: browser_live_current_url(tab_id).await?,
                element: Some(element),
                value: None,
            })
        }
        BrowserWaitCondition::SelectorHidden { selector } => {
            let element = browser_query(tab_id, selector).await?;
            Ok(BrowserWaitCheck {
                matched: !element.exists || !element.visible,
                current_url: browser_live_current_url(tab_id).await?,
                element: Some(element),
                value: None,
            })
        }
        BrowserWaitCondition::SelectorEditable { selector } => {
            let element = browser_query(tab_id, selector).await?;
            Ok(BrowserWaitCheck {
                matched: element.exists && element.visible && element.enabled && element.editable,
                current_url: browser_live_current_url(tab_id).await?,
                element: Some(element),
                value: None,
            })
        }
        BrowserWaitCondition::JsTrue { js } => {
            let value = browser_evaluate_javascript(tab_id, js).await?;
            Ok(BrowserWaitCheck {
                matched: value.as_bool().unwrap_or(false),
                current_url: browser_live_current_url(tab_id).await?,
                element: None,
                value: Some(value),
            })
        }
        BrowserWaitCondition::UrlEquals { url } => {
            let document = browser_document(tab_id).await?;
            let expected = normalize_url_for_wait_compare(url);
            Ok(BrowserWaitCheck {
                matched: document.parsed() && document.is_at(|url| url == expected),
                current_url: document.url,
                element: None,
                value: None,
            })
        }
        BrowserWaitCondition::UrlContains { text } => {
            let document = browser_document(tab_id).await?;
            Ok(BrowserWaitCheck {
                matched: document.parsed()
                    && document
                        .url
                        .as_deref()
                        .is_some_and(|url| url.contains(text.as_str())),
                current_url: document.url,
                element: None,
                value: None,
            })
        }
        BrowserWaitCondition::Navigation {
            initial_url,
            wait_until_complete,
        } => {
            let document = browser_document(tab_id).await?;
            let initial = initial_url.as_deref().map(normalize_url_for_wait_compare);
            let changed = !document.is_at(|url| Some(url) == initial.as_deref());
            let ready = if *wait_until_complete {
                document.ready_state == "complete"
            } else {
                document.parsed()
            };
            Ok(BrowserWaitCheck {
                matched: changed && ready,
                current_url: document.url,
                element: None,
                value: None,
            })
        }
    }
}

/// The document page commands run against. The WebView's URL moves to a
/// navigation's target before that document commits, so waits match this.
struct BrowserDocument {
    url: Option<String>,
    ready_state: String,
}

impl BrowserDocument {
    fn is_at(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.url
            .as_deref()
            .is_some_and(|url| matches(&normalize_url_for_wait_compare(url)))
    }

    /// Past `loading`: the body a snapshot reads is all there.
    fn parsed(&self) -> bool {
        matches!(self.ready_state.as_str(), "interactive" | "complete")
    }
}

async fn browser_document(tab_id: &str) -> Result<BrowserDocument, BrowserAutomationError> {
    let value =
        browser_evaluate_javascript(tab_id, "[String(location.href), document.readyState]").await?;
    let field = |index: usize| {
        value
            .get(index)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    Ok(BrowserDocument {
        url: field(0),
        ready_state: field(1).unwrap_or_default(),
    })
}

pub async fn browser_evaluate_javascript(
    tab_id: &str,
    js: &str,
) -> Result<serde_json::Value, BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .evaluate_javascript(js)
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_take_screenshot(tab_id: &str) -> Result<Vec<u8>, BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .take_screenshot()
        .await
        .map_err(BrowserAutomationError::from)
}

pub fn browser_reload(tab_id: &str) -> Result<(), BrowserAutomationError> {
    let normalized_tab_id = normalize_runtime_tab_id(tab_id)
        .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))?;
    let (session_id, create_token) = {
        let state = lock_state();
        let tab = state
            .tabs
            .get(&normalized_tab_id)
            .ok_or_else(|| BrowserAutomationError::TabNotFound(tab_id.to_string()))?;
        (tab.session_id, tab.create_token)
    };
    let path = browser_tab_path_for_runtime_id(&normalized_tab_id);
    crate::webview::browser_reload_document(&normalized_tab_id, &path, session_id, create_token)
        .map_err(|error| BrowserAutomationError::NativeInput(error.to_string()))?;
    Ok(())
}

pub fn browser_configured_user_agent() -> Option<String> {
    lock_state().user_agent_override.clone()
}

pub fn browser_set_user_agent_override(
    user_agent: Option<String>,
) -> Result<(), BrowserAutomationError> {
    let override_value = match &user_agent {
        Some(value) => UserAgentOverride::Custom(value.clone()),
        None => UserAgentOverride::Default,
    };
    override_value.validate()?;

    // Keep creation serialized with the update. A WebView that is currently
    // being created blocks in `browser_tab_create_state` and therefore sees
    // either the previous setting or the fully applied new setting.
    let mut state = lock_state();
    let previous_value = state.user_agent_override.clone();
    let previous_override = match &previous_value {
        Some(value) => UserAgentOverride::Custom(value.clone()),
        None => UserAgentOverride::Default,
    };
    let webviews = state
        .tabs
        .iter()
        .filter_map(|(tab_id, tab)| {
            let path = browser_tab_path_for_runtime_id(tab_id);
            let webtag = crate::webview::browser_webtag(&path, tab.session_id, tab.create_token);
            find_managed_webview(&webtag).map(|webview| (tab_id.clone(), webview))
        })
        .collect::<Vec<_>>();

    let mut applied: Vec<(String, Arc<WebView>)> = Vec::with_capacity(webviews.len());
    for (tab_id, webview) in &webviews {
        if let Err(error) = webview.set_user_agent_override(override_value.clone()) {
            let mut rollback_failures = Vec::new();
            if let Err(rollback_error) = webview.set_user_agent_override(previous_override.clone())
            {
                rollback_failures.push(format!("{tab_id}: {rollback_error}"));
            }
            rollback_failures.extend(applied.iter().filter_map(
                |(applied_tab_id, applied_webview)| {
                    applied_webview
                        .set_user_agent_override(previous_override.clone())
                        .err()
                        .map(|rollback_error| format!("{applied_tab_id}: {rollback_error}"))
                },
            ));
            if rollback_failures.is_empty() {
                return Err(error.into());
            }
            return Err(BrowserAutomationError::NativeInput(format!(
                "failed to set browser user agent for {tab_id}: {error}; rollback failed for {}",
                rollback_failures.join(", ")
            )));
        }
        applied.push((tab_id.clone(), Arc::clone(webview)));
    }

    state.user_agent_override = user_agent;
    Ok(())
}

pub fn browser_go_back(tab_id: &str) -> Result<(), BrowserAutomationError> {
    let shown = crate::tabs::browser_tab_failed_url(tab_id);
    let webview = browser_tab_webview(tab_id)?;
    webview.person_goes();
    webview.go_back_in_browser(shown.as_deref())?;
    Ok(())
}

pub fn browser_go_forward(tab_id: &str) -> Result<(), BrowserAutomationError> {
    let webview = browser_tab_webview(tab_id)?;
    webview.person_goes();
    webview.go_forward()?;
    Ok(())
}

pub async fn browser_list_cookies(
    tab_id: &str,
) -> Result<Vec<WebViewCookie>, BrowserAutomationError> {
    let current_url = browser_live_current_url(tab_id).await?;
    let cookies = browser_tab_webview(tab_id)?
        .list_cookies()
        .await
        .map_err(BrowserAutomationError::from)?;
    Ok(
        match current_url
            .as_deref()
            .and_then(cookie_filter_context_for_url)
        {
            Some((host, path)) => cookies
                .into_iter()
                .filter(|cookie| cookie_matches_url(cookie, &host, &path))
                .collect(),
            None => cookies,
        },
    )
}

pub async fn browser_list_all_cookies(
    tab_id: &str,
) -> Result<Vec<WebViewCookie>, BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .list_cookies()
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_set_cookie(
    tab_id: &str,
    mut request: WebViewCookieSetRequest,
) -> Result<(), BrowserAutomationError> {
    if request.url.trim().is_empty() {
        request.url = browser_live_current_url(tab_id).await?.ok_or_else(|| {
            BrowserAutomationError::NativeInput(
                "cookie url is required when tab has no current URL".to_string(),
            )
        })?;
    }
    browser_tab_webview(tab_id)?
        .set_cookie(request)
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_delete_cookie(
    tab_id: &str,
    name: &str,
    domain: &str,
    path: &str,
) -> Result<(), BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .delete_cookie(name, domain, path)
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_clear_cookies(tab_id: &str) -> Result<(), BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .clear_cookies()
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_clear_site_data(
    tab_id: &str,
    options: lingxia_webview::ClearSiteDataOptions,
) -> Result<lingxia_webview::ClearSiteDataResult, BrowserAutomationError> {
    let url = browser_live_current_url(tab_id).await?.ok_or_else(|| {
        BrowserAutomationError::NativeInput("current tab has no website URL".to_string())
    })?;
    let uri = url.parse::<http::Uri>().map_err(|_| {
        BrowserAutomationError::NativeInput("current tab URL is not a website".to_string())
    })?;
    if !matches!(uri.scheme_str(), Some("http" | "https")) || uri.host().is_none() {
        return Err(BrowserAutomationError::NativeInput(
            "current tab URL is not a website".to_string(),
        ));
    }
    browser_tab_webview(tab_id)?
        .clear_site_data(&url, options)
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_start_network_capture(tab_id: &str) -> Result<(), BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .start_network_capture()
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_stop_network_capture(tab_id: &str) -> Result<(), BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .stop_network_capture()
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_network_entries(
    tab_id: &str,
) -> Result<NetworkCaptureSnapshot, BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .network_entries()
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_clear_network_capture(tab_id: &str) -> Result<(), BrowserAutomationError> {
    browser_tab_webview(tab_id)?
        .clear_network_capture()
        .await
        .map_err(BrowserAutomationError::from)
}

/// The `Cookie` header the tab's own store has for `url`, asked for from the page at `from`.
pub(crate) async fn browser_cookie_header(
    tab_id: &str,
    url: &str,
    from: Option<&str>,
) -> Option<String> {
    let cookies = browser_tab_webview(tab_id).ok()?.list_cookies().await;
    cookie_header(cookies.ok()?, url, from)
}

fn cookie_header(mut cookies: Vec<WebViewCookie>, url: &str, from: Option<&str>) -> Option<String> {
    let (host, path) = cookie_filter_context_for_url(url)?;
    let secure = crate::policy::extract_url_scheme(url).as_deref() == Some("https");
    let from = from.and_then(cookie_filter_context_for_url);
    cookies.retain(|cookie| {
        (secure || !cookie.secure)
            && cookie_matches_url(cookie, &host, &path)
            && (cookie.same_site != Some(WebViewCookieSameSite::Strict)
                || from
                    .as_ref()
                    .is_none_or(|(from, _)| surely_one_site(from, &host, cookie)))
    });
    // The more specific path first, as servers expect of two with one name.
    cookies.sort_by_key(|cookie| std::cmp::Reverse(cookie.path.len()));
    let pairs: Vec<String> = cookies
        .iter()
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

/// Without the list of public suffixes two names beside each other stay strangers, unless the
/// cookie is set for both.
fn surely_one_site(from: &str, host: &str, cookie: &WebViewCookie) -> bool {
    let within = |name: &str, of: &str| name == of || name.ends_with(&format!(".{of}"));
    within(from, host)
        || within(host, from)
        || (!cookie.host_only && within(from, cookie.domain.trim_start_matches('.')))
}

fn cookie_filter_context_for_url(url: &str) -> Option<(String, String)> {
    let uri = url.parse::<http::Uri>().ok()?;
    let host = normalize_cookie_host(uri.host()?);
    if host.is_empty() {
        None
    } else {
        let path = uri
            .path_and_query()
            .map(|value| value.path())
            .filter(|value| !value.is_empty())
            .unwrap_or("/")
            .to_string();
        Some((host, path))
    }
}

fn cookie_matches_url(cookie: &WebViewCookie, host: &str, path: &str) -> bool {
    let domain = normalize_cookie_host(cookie.domain.trim_start_matches('.'));
    if domain.is_empty() {
        return false;
    }
    let domain_matches = if cookie.host_only {
        host == domain
    } else {
        host == domain || host.ends_with(&format!(".{domain}"))
    };
    if !domain_matches {
        return false;
    }
    let cookie_path = if cookie.path.trim().is_empty() {
        "/"
    } else {
        cookie.path.as_str()
    };
    if cookie_path == "/" || path == cookie_path {
        return true;
    }
    if cookie_path.ends_with('/') {
        return path.starts_with(cookie_path);
    }
    path.strip_prefix(cookie_path)
        .is_some_and(|suffix| suffix.starts_with('/'))
}

fn normalize_cookie_host(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase()
}

pub async fn browser_query(
    tab_id: &str,
    selector: &str,
) -> Result<BrowserElementInfo, BrowserAutomationError> {
    browser_query_with_max_text(tab_id, selector, Some(DEFAULT_QUERY_TEXT_LIMIT)).await
}

pub async fn browser_query_with_max_text(
    tab_id: &str,
    selector: &str,
    max_text_chars: Option<usize>,
) -> Result<BrowserElementInfo, BrowserAutomationError> {
    let script = build_browser_query_script(selector, max_text_chars)?;
    let value = browser_evaluate_javascript(tab_id, &script).await?;
    serde_json::from_value(value).map_err(|err| {
        BrowserAutomationError::NativeInput(format!("failed to decode element info: {err}"))
    })
}

pub async fn browser_wait(
    tab_id: &str,
    condition: BrowserWaitCondition,
    timeout: Duration,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    let started = Instant::now();
    let timeout_ms = duration_ms_u64(timeout);

    loop {
        let check = check_wait_condition(tab_id, &condition).await?;
        if check.matched {
            return Ok(BrowserWaitResult {
                elapsed_ms: duration_ms_u64(started.elapsed()),
                current_url: check.current_url,
                element: check.element,
                value: check.value,
            });
        }

        if started.elapsed() >= timeout {
            return Err(BrowserAutomationError::WaitTimeout {
                condition: wait_condition_label(&condition),
                timeout_ms,
            });
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub(crate) async fn browser_wait_for_tab_url(
    tab_id: &str,
    requested_url: &str,
) -> Result<(), BrowserAutomationError> {
    // The runtime's own canonicalizer, so the target matches what the tab
    // actually loads (e.g. loopback http is not force-upgraded).
    let expected_url = normalize_url_for_wait_compare(requested_url);
    if expected_url.is_empty() {
        return Ok(());
    }
    let started = Instant::now();
    loop {
        let current_url = crate::tabs::browser_tabs()
            .into_iter()
            .find(|tab| tab.tab_id == tab_id)
            .and_then(|tab| tab.current_url)
            .map(|url| normalize_url_for_wait_compare(&url));
        if current_url.as_deref() == Some(expected_url.as_str()) {
            return Ok(());
        }
        if started.elapsed() >= OPEN_WAIT_TIMEOUT {
            return Err(BrowserAutomationError::WaitTimeout {
                condition: format!("browser tab {tab_id} to load {expected_url}"),
                timeout_ms: duration_ms_u64(OPEN_WAIT_TIMEOUT),
            });
        }
        tokio::time::sleep(OPEN_WAIT_INTERVAL).await;
    }
}

pub async fn browser_wait_for_url(
    tab_id: &str,
    url: &str,
    timeout: Duration,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    browser_wait(
        tab_id,
        BrowserWaitCondition::UrlEquals {
            url: url.to_string(),
        },
        timeout,
    )
    .await
}

pub async fn browser_wait_for_url_contains(
    tab_id: &str,
    text: &str,
    timeout: Duration,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    browser_wait(
        tab_id,
        BrowserWaitCondition::UrlContains {
            text: text.to_string(),
        },
        timeout,
    )
    .await
}

pub async fn browser_wait_for_navigation(
    tab_id: &str,
    timeout: Duration,
    wait_until_complete: bool,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    let initial_url = browser_document(tab_id).await?.url;
    browser_wait(
        tab_id,
        BrowserWaitCondition::Navigation {
            initial_url,
            wait_until_complete,
        },
        timeout,
    )
    .await
}

pub(crate) async fn browser_press(tab_id: &str, key: &str) -> Result<(), BrowserAutomationError> {
    prepare_browser_tab_for_input(tab_id).await?;
    browser_tab_webview(tab_id)?
        .press(key, lingxia_webview::PressOptions::default())
        .await
        .map_err(BrowserAutomationError::from)
}

pub async fn browser_scroll(tab_id: &str, dx: f64, dy: f64) -> Result<(), BrowserAutomationError> {
    prepare_browser_tab_for_input(tab_id).await?;
    browser_tab_webview(tab_id)?
        .scroll(dx, dy, lingxia_webview::ScrollOptions)
        .await
        .map_err(BrowserAutomationError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_text_is_whitespace_normalised() {
        let script = build_browser_query_script("[data-testid=x]", None).unwrap();
        assert!(
            script.contains(r#".replace(/\s+/g, " ").trim())"#),
            "text must collapse whitespace and trim"
        );
    }

    #[test]
    fn cookie_filter_context_handles_ipv6_urls() {
        assert_eq!(
            cookie_filter_context_for_url("https://[::1]:8443/path?q=1"),
            Some(("::1".to_string(), "/path".to_string()))
        );
    }

    #[test]
    fn cookie_matches_url_respects_host_only_and_path_rules() {
        let host_only = WebViewCookie {
            name: "a".to_string(),
            value: "1".to_string(),
            domain: "example.com".to_string(),
            path: "/foo".to_string(),
            host_only: true,
            secure: false,
            http_only: false,
            session: true,
            expires_unix_ms: None,
            same_site: None,
        };
        assert!(cookie_matches_url(&host_only, "example.com", "/foo/bar"));
        assert!(!cookie_matches_url(
            &host_only,
            "sub.example.com",
            "/foo/bar"
        ));
        assert!(!cookie_matches_url(&host_only, "example.com", "/foobar"));

        let domain_cookie = WebViewCookie {
            host_only: false,
            domain: ".example.com".to_string(),
            ..host_only
        };
        assert!(cookie_matches_url(
            &domain_cookie,
            "sub.example.com",
            "/foo/bar"
        ));
    }

    #[test]
    fn a_download_goes_out_with_the_cookies_of_its_address_alone() {
        let cookie = |name: &str, domain: &str, path: &str, secure: bool| WebViewCookie {
            name: name.to_string(),
            value: "1".to_string(),
            domain: domain.to_string(),
            path: path.to_string(),
            host_only: !domain.starts_with('.'),
            secure,
            http_only: true,
            session: true,
            expires_unix_ms: None,
            same_site: None,
        };
        let store = vec![
            cookie("wide", ".example.com", "/", false),
            cookie("login", "files.example.com", "/", true),
            cookie("near", "files.example.com", "/private", false),
            cookie("parent", "example.com", "/", false),
            cookie("sibling", "www.example.com", "/", false),
            cookie("elsewhere", "files.example.com", "/admin", false),
            cookie("stranger", "notexample.com", "/", false),
        ];
        let header = |url: &str| cookie_header(store.clone(), url, None);

        assert_eq!(
            header("https://files.example.com/private/bill.pdf?id=1").as_deref(),
            Some("near=1; wide=1; login=1")
        );
        assert_eq!(
            header("http://files.example.com/bill.pdf").as_deref(),
            Some("wide=1")
        );
        assert_eq!(header("https://cdn.example.net/bill.pdf"), None);
        assert_eq!(header("blob:https://files.example.com/0f3e"), None);

        let strict = [
            cookie("own", "files.example.com", "/", false),
            cookie("shared", ".example.com", "/", false),
        ]
        .map(|cookie| WebViewCookie {
            same_site: Some(WebViewCookieSameSite::Strict),
            ..cookie
        });
        let from = |page| {
            let url = "https://files.example.com/bill.pdf";
            cookie_header(strict.to_vec(), url, page)
        };
        assert_eq!(from(None).as_deref(), Some("own=1; shared=1"));
        assert_eq!(
            from(Some("https://example.com/")).as_deref(),
            Some("own=1; shared=1")
        );
        assert_eq!(
            from(Some("https://www.example.com/")).as_deref(),
            Some("shared=1")
        );
        assert_eq!(from(Some("https://stranger.example.net/")), None);
    }
}
