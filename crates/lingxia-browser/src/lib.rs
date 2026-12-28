pub mod page;

mod automation;
mod chooser;
mod downloads;
#[cfg(any(target_os = "android", target_env = "ohos", test))]
mod image;
mod policy;
mod tabs;
mod types;
mod webview;

pub use lingxia_webview::{
    NetworkBody, NetworkCaptureSnapshot, NetworkEntry, PointerButton, WebViewCookie,
    WebViewCookieSameSite, WebViewCookieSetRequest, WebViewError, WebViewInputError,
};
pub use policy::{extract_url_scheme, normalize_url_for_wait_compare};
use std::sync::Arc;
use std::time::Duration;
pub use types::{
    BrowserAddressAction, BrowserAddressInputContext, BrowserAddressInputError,
    BrowserAddressInputRequest, BrowserAddressInputResponse, BrowserAddressInputTrigger,
    BrowserAddressNavigation, BrowserAddressState, BrowserAddressSuggestion,
    BrowserAddressValueKind, BrowserAutomationError, BrowserElementInfo, BrowserNativeInputHost,
    BrowserNavigationPolicyDecision, BrowserNavigationPolicyRequest,
    BrowserNavigationPolicyResponse, BrowserNavigationTarget, BrowserRect, BrowserTabInfo,
    BrowserWaitCondition, BrowserWaitResult,
};

pub const BUILTIN_BROWSER_APPID: &str = lxapp::BROWSER_SYSTEM_APP_ID;
/// `(url, title)` observer; `title` is empty when no title has been reported
/// for that URL yet.
pub type BrowserPageMetadataHandler = Arc<dyn Fn(&str, &str) + Send + Sync>;

pub fn classify_navigation(
    request: BrowserNavigationPolicyRequest,
) -> BrowserNavigationPolicyResponse {
    policy::handle_browser_navigation_policy(request)
}

pub fn classify_navigation_json(request_json: &str) -> Option<String> {
    policy::handle_browser_navigation_policy_json(request_json)
}

#[doc(hidden)]
pub fn set_navigation_finished_handler(handler: BrowserPageMetadataHandler) {
    tabs::set_navigation_finished_handler(handler);
}

#[doc(hidden)]
pub fn set_title_changed_handler(handler: BrowserPageMetadataHandler) {
    tabs::set_title_changed_handler(handler);
}

#[doc(hidden)]
pub fn install_runtime() {
    lingxia_transfer::runtime::register_browser_tab_path_resolver(tabs::browser_tab_path_for_id);
    lingxia_transfer::runtime::register_browser_retry_handler(
        downloads::retry_browser_owned_download,
    );
}

static NATIVE_CONTROL_AUTHORITY: std::sync::OnceLock<lxapp::NativeControlPlaneAuthority> =
    std::sync::OnceLock::new();

/// Seal the native authority the browser uses to create its own lxapp as a
/// host-bundled control surface. Duplicate installation is rejected.
#[doc(hidden)]
pub fn __install_native_control_authority(authority: lxapp::NativeControlPlaneAuthority) -> bool {
    NATIVE_CONTROL_AUTHORITY.set(authority).is_ok()
}

pub(crate) fn native_control_authority() -> Option<&'static lxapp::NativeControlPlaneAuthority> {
    NATIVE_CONTROL_AUTHORITY.get()
}

pub fn open(url: &str, tab_id: Option<&str>) -> Result<String, lingxia_error::Error> {
    tabs::open_internal_browser_tab(url, tab_id)
}

/// The user's New Tab action (a "+" button, Cmd/Ctrl+T): a main tab at its start whose start
/// page takes focus. `owner` is the lxapp session the tab belongs to, if any. Other blank
/// opens (`window.open('')`, automation) reach the start page without focus.
pub fn open_user_new_tab(owner: Option<(&str, u64)>) -> Result<String, lingxia_error::Error> {
    let tab_id = match owner {
        Some((appid, session_id)) => open_for_app(appid, session_id, "", None)?,
        None => open("", None)?,
    };
    tabs::request_start_focus(&tab_id);
    Ok(tab_id)
}

/// Whether `tab_id` is on its start, where the shell shows the start page over it.
pub fn tab_at_start(tab_id: &str) -> bool {
    tabs::browser_tab_info(tab_id).is_some_and(|tab| tab.at_start)
}

/// The address that failed or crashed, while the error page stands for it in `tab_id`.
pub fn tab_failed_url(tab_id: &str) -> Option<String> {
    tabs::browser_tab_failed_url(tab_id)
}

/// The addresses that failed in the tab's history, for a shell that goes back by itself.
pub fn tab_failed_urls(tab_id: &str) -> Vec<String> {
    automation::browser_tab_webview(tab_id)
        .map(|webview| webview.failed_urls())
        .unwrap_or_default()
}

/// Whether the start page over `tab_id` takes focus now; see [`open_user_new_tab`]. The
/// request is consumed, and dropped by a tab switch or a navigation.
pub fn take_start_focus(tab_id: &str) -> bool {
    tabs::browser_take_start_focus(tab_id)
}

/// The token the start page over `tab_id` claims focus with, issued when
/// [`take_start_focus`] handed it focus.
pub fn start_focus_token(tab_id: &str) -> Option<String> {
    tabs::browser_start_focus_token(tab_id)
}

/// Whether the start page may focus its field with `token`; refused after the address bar
/// took focus, a tab switch, or a newer token.
pub fn claim_start_focus(tab_id: &str, token: &str) -> bool {
    tabs::browser_claim_start_focus(tab_id, token)
}

/// The address bar took focus; a start page's outstanding focus claim is refused.
pub fn address_bar_focused() {
    tabs::browser_address_bar_focused();
}

/// Every tab-set or tab-metadata change, for in-process observers such as start-page routes.
pub fn tabs_changes() -> tokio::sync::broadcast::Receiver<()> {
    tabs::browser_tabs_changes()
}

/// Whether `tab_id` keeps no website data past its session.
pub fn tab_is_ephemeral(tab_id: &str) -> bool {
    tabs::browser_tab_is_ephemeral(tab_id)
}

/// [`open`] for automation: also brings the tab onscreen and resolves once
/// the tab reports `url`, so the caller's next action has a live page.
pub async fn open_and_present(
    url: &str,
    tab_id: Option<&str>,
) -> Result<String, BrowserAutomationError> {
    let tab_id = open(url, tab_id)?;
    present(&tab_id)?;
    automation::browser_wait_for_tab_url(&tab_id, url).await?;
    Ok(tab_id)
}

/// Block downloads while a required browser proxy is disconnected.
pub fn require_proxy_for_downloads() {
    downloads::require_proxy();
}

/// The network decision downloads follow; other fetches for the browser's pages follow it too.
pub fn network() -> lingxia_transfer::network::BrowserNetwork {
    downloads::network()
}

/// Apply the host browser network policy to downloads; None is explicit direct.
pub fn configure_download_proxy(proxy: Option<String>) {
    downloads::configure_proxy(proxy);
}

pub fn open_for_app(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_id: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    tabs::open_internal_browser_tab_for_owner(
        appid,
        session_id,
        url,
        tab_id,
        false,
        false,
        lingxia_webview::WebViewDataMode::ProfileDefault,
        None,
    )
}

/// Open a tab in the API-managed aside browser group.
pub fn open_aside_for_app(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_id: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    tabs::open_internal_browser_tab_for_owner(
        appid,
        session_id,
        url,
        tab_id,
        false,
        true,
        lingxia_webview::WebViewDataMode::ProfileDefault,
        None,
    )
}

/// Open a standalone browser tab hosted outside the product browser chrome.
/// This supports docked asides and URL surfaces. New-window requests load
/// inline in the same WebView rather than spawning a main-area tab.
/// `callback_surface` is the surface that waits for a callback URL in the tab:
/// that surface then answers for every navigation.
pub fn open_standalone_for_app(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_id: Option<&str>,
    data_mode: lingxia_webview::WebViewDataMode,
    callback_surface: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    tabs::open_internal_browser_tab_for_owner(
        appid,
        session_id,
        url,
        tab_id,
        true,
        false,
        data_mode,
        callback_surface,
    )
}

/// Whether `tab_id` belongs to the API-managed aside browser group.
pub fn tab_is_aside(tab_id: &str) -> bool {
    tabs::is_aside_tab(tab_id)
}

/// Whether the core still has a tab `tab_id`, aside and standalone tabs
/// included (the id listing a shell syncs its own strip from leaves those
/// out).
pub fn tab_exists(tab_id: &str) -> bool {
    tabs::tab_exists(tab_id)
}

/// Whether `tab_id` is a product browser tab: not standalone, aside or a URL callback.
pub fn tab_is_main(tab_id: &str) -> bool {
    tabs::is_main_tab(tab_id)
}

/// Whether `tab_id` is hosted outside the product browser chrome, such as a
/// docked aside or URL surface. It remains visible to browser automation.
pub fn tab_is_standalone(tab_id: &str) -> bool {
    tabs::is_standalone_tab(tab_id)
}

/// Move a docked aside tab into the product browser as its active tab,
/// keeping the same tab id and WebView. The shell re-hosts the WebView.
pub fn promote_standalone_tab(tab_id: &str) -> Result<(), lingxia_error::Error> {
    tabs::promote_standalone_tab(tab_id)
}

/// Whether a docked tab may move into the main browser: URL-callback and
/// ephemeral tabs belong to their opener.
pub fn can_promote_standalone_tab(tab_id: &str) -> bool {
    tabs::can_promote_standalone_tab(tab_id)
}

/// Hand a main-area tab to a docked side panel opened by `owner_appid`,
/// keeping its id, WebView and history; it leaves the product listing.
pub fn demote_tab_to_standalone(
    tab_id: &str,
    owner_appid: &str,
    owner_session_id: u64,
) -> Result<(), lingxia_error::Error> {
    tabs::demote_tab_to_standalone(tab_id, owner_appid, owner_session_id)
}

/// Whether a main-area tab may move into the side panel: URL-callback and
/// ephemeral tabs belong to their opener.
pub fn can_demote_tab_to_standalone(tab_id: &str) -> bool {
    tabs::can_demote_tab_to_standalone(tab_id)
}

/// Open a tab a declared browser main holds, reusing the one under `tab_key`. Its tabs are
/// internal to that main, so the tab never joins the window's mains.
pub fn open_declared_main(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_key: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    tabs::open_declared_main_tab(appid, session_id, url, tab_key)
}

pub fn close(tab_id: &str) -> Result<(), lingxia_error::Error> {
    let owner_appid = tabs::tab_owner_appid(tab_id);
    tabs::close_browser_tab(tab_id)?;
    if let Some(owner_appid) = owner_appid {
        let payload = serde_json::json!({
            "id": tab_id,
            "reason": "user",
        })
        .to_string();
        let _ =
            lxapp::publish_app_event(&owner_appid, lxapp::BROWSER_TAB_CLOSED_EVENT, Some(payload));
    }
    Ok(())
}

/// Retire browser tabs owned by previous sessions of an lxapp.
pub fn prune_stale_owner_tabs(owner_appid: &str, current_session_id: u64) -> usize {
    tabs::prune_stale_owner_tabs(owner_appid, current_session_id)
}

/// Discard a tab's WebView to free memory while keeping its sidebar entry.
pub fn discard(tab_id: &str) -> Result<(), lingxia_error::Error> {
    tabs::discard_browser_tab(tab_id)
}

/// Recreate a discarded tab's WebView, reload its URL, and activate it.
pub fn reactivate(tab_id: &str) -> Result<(), lingxia_error::Error> {
    tabs::reactivate_browser_tab(tab_id)
}

/// Sync the Rust-side active tab when the SDK switches to an already-live tab.
pub fn mark_active(tab_id: &str) {
    tabs::mark_browser_tab_active(tab_id)
}

/// Clear active browser state when the host leaves browser UI entirely.
pub fn clear_active() {
    tabs::clear_active_browser_tab()
}

pub fn tabs() -> Vec<BrowserTabInfo> {
    tabs::browser_tabs()
}

/// The browser tabs that can be behind a side-panel page opened at `url`,
/// newest first. See `tabs::side_panel_tabs_for_url`.
pub fn side_panel_tabs_for_url(url: &str) -> Vec<String> {
    tabs::side_panel_tabs_for_url(url)
}

pub fn current_tab() -> Option<BrowserTabInfo> {
    tabs::browser_current_tab()
}

/// Current tab selected by browser automation. Standalone surface tabs can be
/// selected here without changing the product browser's active tab.
pub fn automation_current_tab() -> Option<BrowserTabInfo> {
    tabs::browser_automation_current_tab()
}

pub fn activate(tab_id: &str) -> Result<BrowserTabInfo, BrowserAutomationError> {
    tabs::browser_activate_tab(tab_id)
}

/// Registers a process-wide observer invoked whenever the browser tab set
/// or tab metadata changes: tab opened/closed, active tab switched, or a
/// tab's URL/title updated. Intended for shell UIs that mirror the tab
/// list (e.g. sidebar tab rows); the previous handler (if any) is replaced.
///
/// The callback may fire from arbitrary runtime threads (webview UI
/// threads included) and must not block; query [`tabs`]/[`current_tab`]
/// from it to read the new state.
pub fn set_tabs_changed_handler(handler: Arc<dyn Fn() + Send + Sync>) {
    tabs::set_tabs_changed_handler(handler);
}

/// Registers a process-wide observer used to bring a browser tab onscreen.
///
/// Browser core owns tab lifecycle and active-tab state, but only a host shell
/// knows how to present that tab's WebView in its UI. Devtools and other
/// automation surfaces call [`present`] to request this handoff.
pub fn set_tab_present_handler(handler: Arc<dyn Fn(&str) + Send + Sync>) {
    tabs::set_tab_present_handler(handler);
}

/// Registers a process-wide observer called with the id of every tab the
/// core removed, whoever closed it (the chrome, automation, the owner's
/// handle, a session prune). A host that shows a tab inside a surface of its
/// own (a URL aside) closes that surface from here, so the layout does not
/// keep a surface whose tab is gone.
pub fn set_tab_closed_handler(handler: Arc<dyn Fn(&str) + Send + Sync>) {
    tabs::set_tab_closed_handler(handler);
}

/// Mark `tab_id` active and ask the host shell to bring it onscreen.
/// Standalone tabs are only activated: their owner already shows them.
pub fn present(tab_id: &str) -> Result<BrowserTabInfo, BrowserAutomationError> {
    tabs::browser_present_tab(tab_id)
}

/// PNG-encoded favicon of `tab_id`'s current page, if the platform webview
/// reported one (see `WebViewDelegate::on_favicon_changed`). Kept out of
/// [`BrowserTabInfo`] so the serialized tab projection stays byte-free;
/// shell sidebars query it per tab when mirroring the tab list.
pub fn tab_favicon(tab_id: &str) -> Option<Arc<Vec<u8>>> {
    tabs::browser_tab_favicon(tab_id)
}

pub fn register_native_input_host(host: Arc<dyn BrowserNativeInputHost>) -> bool {
    automation::register_native_input_host(host)
}

pub async fn evaluate_javascript(
    tab_id: &str,
    js: &str,
) -> Result<serde_json::Value, BrowserAutomationError> {
    automation::browser_evaluate_javascript(tab_id, js).await
}

pub async fn take_screenshot(tab_id: &str) -> Result<Vec<u8>, BrowserAutomationError> {
    automation::browser_take_screenshot(tab_id).await
}

pub async fn current_url(tab_id: &str) -> Result<Option<String>, BrowserAutomationError> {
    automation::browser_current_url(tab_id).await
}

pub fn reload(tab_id: &str) -> Result<(), BrowserAutomationError> {
    automation::browser_reload(tab_id)
}

/// Return the complete browser-session user-agent override. `None` means the
/// platform WebView default is in use.
pub fn configured_user_agent() -> Option<String> {
    automation::browser_configured_user_agent()
}

/// Configure a complete user-agent string for all browser tabs, or pass `None`
/// to restore the platform WebView default. The setting also applies to future
/// and recreated browser WebViews for the lifetime of the process.
pub fn set_user_agent_override(user_agent: Option<String>) -> Result<(), BrowserAutomationError> {
    automation::browser_set_user_agent_override(user_agent)
}

pub fn go_back(tab_id: &str) -> Result<(), BrowserAutomationError> {
    automation::browser_go_back(tab_id)
}

pub fn go_forward(tab_id: &str) -> Result<(), BrowserAutomationError> {
    automation::browser_go_forward(tab_id)
}

pub async fn list_cookies(tab_id: &str) -> Result<Vec<WebViewCookie>, BrowserAutomationError> {
    automation::browser_list_cookies(tab_id).await
}

pub async fn list_all_cookies(tab_id: &str) -> Result<Vec<WebViewCookie>, BrowserAutomationError> {
    automation::browser_list_all_cookies(tab_id).await
}

pub async fn set_cookie(
    tab_id: &str,
    request: WebViewCookieSetRequest,
) -> Result<(), BrowserAutomationError> {
    automation::browser_set_cookie(tab_id, request).await
}

pub async fn delete_cookie(
    tab_id: &str,
    name: &str,
    domain: &str,
    path: &str,
) -> Result<(), BrowserAutomationError> {
    automation::browser_delete_cookie(tab_id, name, domain, path).await
}

pub async fn clear_cookies(tab_id: &str) -> Result<(), BrowserAutomationError> {
    automation::browser_clear_cookies(tab_id).await
}

pub async fn clear_site_data(
    tab_id: &str,
    options: lingxia_webview::ClearSiteDataOptions,
) -> Result<lingxia_webview::ClearSiteDataResult, BrowserAutomationError> {
    automation::browser_clear_site_data(tab_id, options).await
}

pub async fn start_network_capture(tab_id: &str) -> Result<(), BrowserAutomationError> {
    automation::browser_start_network_capture(tab_id).await
}

pub async fn stop_network_capture(tab_id: &str) -> Result<(), BrowserAutomationError> {
    automation::browser_stop_network_capture(tab_id).await
}

pub async fn network_entries(
    tab_id: &str,
) -> Result<NetworkCaptureSnapshot, BrowserAutomationError> {
    automation::browser_network_entries(tab_id).await
}

pub async fn clear_network_capture(tab_id: &str) -> Result<(), BrowserAutomationError> {
    automation::browser_clear_network_capture(tab_id).await
}

pub async fn query(
    tab_id: &str,
    selector: &str,
) -> Result<BrowserElementInfo, BrowserAutomationError> {
    automation::browser_query(tab_id, selector).await
}

pub async fn query_with_max_text(
    tab_id: &str,
    selector: &str,
    max_text_chars: Option<usize>,
) -> Result<BrowserElementInfo, BrowserAutomationError> {
    automation::browser_query_with_max_text(tab_id, selector, max_text_chars).await
}

pub async fn wait(
    tab_id: &str,
    condition: BrowserWaitCondition,
    timeout: Duration,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    automation::browser_wait(tab_id, condition, timeout).await
}

pub async fn wait_for_url(
    tab_id: &str,
    url: &str,
    timeout: Duration,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    automation::browser_wait_for_url(tab_id, url, timeout).await
}

pub async fn wait_for_url_contains(
    tab_id: &str,
    text: &str,
    timeout: Duration,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    automation::browser_wait_for_url_contains(tab_id, text, timeout).await
}

pub async fn wait_for_navigation(
    tab_id: &str,
    timeout: Duration,
    wait_until_complete: bool,
) -> Result<BrowserWaitResult, BrowserAutomationError> {
    automation::browser_wait_for_navigation(tab_id, timeout, wait_until_complete).await
}

pub async fn scroll(tab_id: &str, dx: f64, dy: f64) -> Result<(), BrowserAutomationError> {
    automation::browser_scroll(tab_id, dx, dy).await
}

pub fn tab_path(tab_id: &str) -> String {
    tabs::browser_tab_path_for_id(tab_id)
}

/// Exact native identity of the current tab, including its creation generation.
/// This is available before its controller is registered; shells must wait for
/// that identity instead of falling back to a retiring controller at the path.
pub fn tab_webtag(tab_id: &str) -> Option<String> {
    let tab_id = tabs::normalize_runtime_tab_id(tab_id)?;
    let state = tabs::lock_state();
    let tab = state.tabs.get(&tab_id)?;
    Some(
        webview::browser_webtag(
            &tabs::browser_tab_path_for_runtime_id(&tab_id),
            tab.session_id,
            tab.create_token,
        )
        .to_string(),
    )
}

pub fn update_tab(tab_id: &str, current_url: Option<&str>, title: Option<&str>) -> bool {
    tabs::browser_update_tab_info(tab_id, current_url, title)
}

pub fn start_download(
    tab_id: &str,
    url: &str,
    user_agent: Option<&str>,
    suggested_filename: Option<&str>,
    source_page_url: Option<&str>,
    cookie: Option<&str>,
) -> Result<(), lingxia_error::Error> {
    downloads::start_native_browser_download(
        tab_id,
        url,
        user_agent,
        suggested_filename,
        source_page_url,
        cookie,
    )
}

/// Puts the image at `url`, an http(s) or `data:` address, on the clipboard.
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub fn copy_image(
    tab_id: &str,
    url: &str,
    user_agent: Option<String>,
    cookie: Option<String>,
) -> Result<(), lingxia_error::Error> {
    let page = tabs::browser_tab_info(tab_id).and_then(|tab| tab.current_url);
    image::copy_image(url, user_agent, page, cookie)
}

#[doc(hidden)]
pub fn register_bundled_app() {
    tabs::register_builtin_browser_host();
}

pub use tabs::{ClosedBrowserTab, recently_closed, reopen_closed};
