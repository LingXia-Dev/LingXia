//! Internal adapter for the optional `lingxia-browser` runtime.
#![cfg_attr(target_os = "windows", allow(dead_code))]

#[cfg(feature = "browser-runtime")]
pub(crate) const APP_ID: &str = lingxia_browser::BUILTIN_BROWSER_APPID;
#[cfg(not(feature = "browser-runtime"))]
pub(crate) const APP_ID: &str = "";

#[cfg(not(feature = "browser-runtime"))]
fn unavailable<T>() -> Result<T, lingxia_error::Error> {
    Err(lingxia_error::Error::not_supported(
        "browser not available (browser feature disabled)".to_string(),
    ))
}

pub(crate) fn register_bundled_app() {
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::register_bundled_app();
    #[cfg(all(
        feature = "browser-runtime",
        any(target_os = "ios", target_os = "android", target_env = "ohos")
    ))]
    install_present_handler();
}

/// A tab the runtime asks to present (automation's `browser.open`, `present`) shows in the
/// phone's browser as the host's own activation does. macOS and Windows install their own.
#[cfg(all(
    feature = "browser-runtime",
    any(target_os = "ios", target_os = "android", target_env = "ohos")
))]
fn install_present_handler() {
    lingxia_browser::set_tab_present_handler(std::sync::Arc::new(|tab_id| {
        let tab_id = tab_id.to_string();
        crate::spawn(async move {
            use lingxia_platform::traits::links::Links;
            let presented: crate::Result<()> = async {
                crate::runtime::platform()?.activate_tab(&tab_id).await?;
                Ok(())
            }
            .await;
            if let Err(error) = presented {
                log::warn!("failed to present browser tab {tab_id}: {error}");
            }
        });
    }));
}

#[cfg(all(feature = "browser-runtime", not(feature = "browser-shell")))]
pub(crate) fn install_runtime_once() {
    use std::sync::OnceLock;
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(lingxia_browser::install_runtime);
}

#[cfg(all(feature = "browser-runtime", not(feature = "browser-shell")))]
pub(crate) fn register_bundled_app_once() {
    use std::sync::OnceLock;
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(lingxia_browser::register_bundled_app);
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn open(url: &str, tab_id: Option<&str>) -> Result<String, lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::open(url, tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (url, tab_id);
        unavailable()
    }
}

pub(crate) fn open_for_app(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_id: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::open_for_app(appid, session_id, url, tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (appid, session_id, url, tab_id);
        unavailable()
    }
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn open_declared_main(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_key: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::open_declared_main(appid, session_id, url, tab_key);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (appid, session_id, url, tab_key);
        unavailable()
    }
}

/// Opens a browser system page (`app.lingxia.browser`) as its control surface.
/// The native authority stays in Rust, so platform chrome names only the page.
pub(crate) fn open_system_page(
    page: &str,
    query: Option<&serde_json::Value>,
) -> Result<(), lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    {
        let options = lxapp::LxAppStartupOptions::for_page(Some(page), query)
            .map_err(lingxia_error::Error::invalid_arg)?;
        lxapp::open_control_surface_lxapp_page(
            super::native_control_authority()?,
            lingxia_browser::BUILTIN_BROWSER_APPID,
            options,
        )?;
        Ok(())
    }
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (page, query);
        unavailable()
    }
}

/// [`open_system_page`] for platform FFI: `query_json` is a JSON object or empty.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos"
))]
pub(crate) fn open_system_page_json(page: &str, query_json: &str) -> bool {
    let query = match query_json.trim() {
        "" => None,
        raw => match serde_json::from_str::<serde_json::Value>(raw) {
            Ok(value) => Some(value),
            Err(error) => {
                log::error!("browser system page query is not JSON: {error}");
                return false;
            }
        },
    };
    match open_system_page(page, query.as_ref()) {
        Ok(()) => true,
        Err(error) => {
            log::error!("failed to open browser system page '{page}': {error}");
            false
        }
    }
}

/// Open a tab in the shared browser's API-managed aside group.
pub(crate) fn open_aside_for_app(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_id: Option<&str>,
) -> Result<String, lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::open_aside_for_app(appid, session_id, url, tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (appid, session_id, url, tab_id);
        unavailable()
    }
}

/// The user's New Tab action; the start page over it takes focus.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) fn open_user_new_tab(
    owner: Option<(&str, u64)>,
) -> Result<String, lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::open_user_new_tab(owner);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = owner;
        unavailable()
    }
}

#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) fn tab_at_start(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tab_at_start(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) fn take_start_focus(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::take_start_focus(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

/// A start page made for a browser main to present over its tabs at their start.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) struct StartPage {
    pub appid: String,
    pub session_id: u64,
    pub page_instance_id: String,
    pub icon_path: String,
    /// Read where a host finds the GPU page by its view key.
    #[cfg_attr(not(target_env = "ohos"), allow(dead_code))]
    pub webtag: String,
}

/// Starts the browser's web UI if it is not running and makes a new instance of its entry
/// page; None when that is not a GPU page. The caller disposes it with its main.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) fn create_start_page() -> Result<Option<StartPage>, lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    {
        let app = lxapp::ensure_control_surface_lxapp(
            super::native_control_authority()?,
            lingxia_browser::BUILTIN_BROWSER_APPID,
            lxapp::LxAppStartupOptions::default().release_type,
        )?;
        Ok(app
            .create_browser_start_instance(None)?
            .map(|created| StartPage {
                appid: app.appid.clone(),
                session_id: app.session_id(),
                page_instance_id: created.page_instance_id,
                webtag: created.webtag,
                icon_path: created
                    .icon_path
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            }))
    }
    #[cfg(not(feature = "browser-runtime"))]
    unavailable()
}

/// An unpresented instance of the web UI's entry page with `query`, which takes words typed in
/// a native address bar; its page instance id.
#[cfg(feature = "browser-shell")]
pub(crate) fn create_search_page(
    query: std::collections::BTreeMap<String, String>,
) -> Result<Option<String>, lingxia_error::Error> {
    let app = lxapp::ensure_control_surface_lxapp(
        super::native_control_authority()?,
        lingxia_browser::BUILTIN_BROWSER_APPID,
        lxapp::LxAppStartupOptions::default().release_type,
    )?;
    Ok(app
        .create_browser_start_instance(Some(query))?
        .map(|created| created.page_instance_id))
}

/// The start page's title, read per call so a language change retitles start tabs.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) fn start_page_title(appid: &str, page_instance_id: &str) -> Option<String> {
    lxapp::try_get(appid)?.page_instance_title(page_instance_id)
}

/// Whether the start page instance still lives; a page with no title is still alive.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) fn start_page_alive(appid: &str, page_instance_id: &str) -> bool {
    lxapp::try_get(appid).is_some_and(|app| app.page_instance_is_live(page_instance_id))
}

/// The address field took focus: a start page that has not claimed it yet leaves it there.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
))]
pub(crate) fn address_bar_focused() {
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::address_bar_focused();
}

/// Whether `tab_id` belongs to the API-managed aside browser group.
pub(crate) fn tab_is_aside(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tab_is_aside(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

/// Whether the browser core still has the tab, whatever hosts it.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn tab_exists(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tab_exists(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

/// Open a browser tab hosted outside product browser chrome, such as a docked
/// aside or URL surface. New-window requests load inline in the same WebView.
/// `surface_id` is the surface that shows the tab.
pub(crate) fn open_standalone_for_app(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_id: Option<&str>,
    ephemeral_web_data: bool,
    surface_id: &str,
) -> Result<String, lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::open_standalone_for_app(
        appid,
        session_id,
        url,
        tab_id,
        if ephemeral_web_data {
            lingxia_webview::WebViewDataMode::Ephemeral
        } else {
            lingxia_webview::WebViewDataMode::ProfileDefault
        },
        lxapp::url_surface_waits(surface_id).then_some(surface_id),
    );
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (
            appid,
            session_id,
            url,
            tab_id,
            ephemeral_web_data,
            surface_id,
        );
        unavailable()
    }
}

/// Whether the optional browser runtime is compiled in.
#[cfg(target_os = "windows")]
pub(crate) fn runtime_enabled() -> bool {
    cfg!(feature = "browser-runtime")
}

/// Crate-internal projection of a browser tab for shell UI policy
/// (sidebar rows, presentation targets).
#[cfg(target_os = "windows")]
#[derive(Debug, Clone)]
pub(crate) struct BrowserTabSummary {
    pub(crate) tab_id: String,
    pub(crate) path: String,
    pub(crate) session_id: u64,
    pub(crate) title: Option<String>,
    pub(crate) current_url: Option<String>,
    /// PNG favicon of the tab's current page, when the webview reported one.
    pub(crate) favicon_png: Option<std::sync::Arc<Vec<u8>>>,
}

#[cfg(all(target_os = "windows", feature = "browser-runtime"))]
fn tab_summary_from_info(info: lingxia_browser::BrowserTabInfo) -> BrowserTabSummary {
    let favicon_png = lingxia_browser::tab_favicon(&info.tab_id);
    BrowserTabSummary {
        tab_id: info.tab_id,
        path: info.path,
        session_id: info.session_id,
        title: info.title,
        current_url: info.current_url,
        favicon_png,
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn tabs() -> Vec<BrowserTabSummary> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tabs()
        .into_iter()
        .map(tab_summary_from_info)
        .collect();
    #[cfg(not(feature = "browser-runtime"))]
    Vec::new()
}

#[cfg(target_os = "windows")]
pub(crate) fn tab_summary(tab_id: &str) -> Option<BrowserTabSummary> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tabs()
        .into_iter()
        .find(|tab| tab.tab_id == tab_id)
        .map(tab_summary_from_info);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        None
    }
}

/// Marks `tab_id` as the active browser tab. Returns `false` when the tab
/// does not exist (or the browser runtime is disabled).
#[cfg(target_os = "windows")]
pub(crate) fn activate(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::activate(tab_id).is_ok();
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn set_tabs_changed_handler(handler: std::sync::Arc<dyn Fn() + Send + Sync>) {
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::set_tabs_changed_handler(handler);
    #[cfg(not(feature = "browser-runtime"))]
    let _ = handler;
}

/// Navigates an existing browser tab to `url`. Uses the global tab scope so
/// the runtime tab id is kept as-is (owner scoping would derive a new id).
#[cfg(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "android",
    target_env = "ohos"
))]
pub(crate) fn navigate(tab_id: &str, url: &str) -> Result<(), lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::open(url, Some(tab_id)).map(|_| ());
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (tab_id, url);
        unavailable()
    }
}

/// Navigates the tab's webview back in history. Returns `false` when the
/// tab is gone or the browser runtime is disabled.
#[cfg(target_os = "windows")]
pub(crate) fn go_back(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::go_back(tab_id).is_ok();
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

/// Navigates the tab's webview forward in history.
#[cfg(target_os = "windows")]
pub(crate) fn go_forward(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::go_forward(tab_id).is_ok();
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

/// The person's Reload.
#[cfg(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "android",
    target_env = "ohos"
))]
pub(crate) fn reload(tab_id: &str) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::reload(tab_id).is_ok();
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        false
    }
}

#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_env = "ohos"
))]
pub(crate) fn tab_failed_url(tab_id: &str) -> Option<String> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tab_failed_url(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        None
    }
}

#[cfg(target_env = "ohos")]
pub(crate) fn tab_failed_urls(tab_id: &str) -> Vec<String> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tab_failed_urls(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        Vec::new()
    }
}

pub(crate) fn close(tab_id: &str) -> Result<(), lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::close(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        unavailable()
    }
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn discard(tab_id: &str) -> Result<(), lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::discard(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        unavailable()
    }
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn reactivate(tab_id: &str) -> Result<(), lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::reactivate(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        unavailable()
    }
}

pub(crate) fn mark_active(tab_id: &str) {
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::mark_active(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    let _ = tab_id;
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn clear_active() {
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::clear_active();
}

#[cfg(target_env = "ohos")]
pub(crate) fn tab_webtag(tab_id: &str) -> String {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tab_webtag(tab_id).unwrap_or_default();
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        String::new()
    }
}

#[cfg(any(not(target_os = "android"), feature = "webview"))]
pub(crate) fn tab_path(tab_id: &str) -> String {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::tab_path(tab_id);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = tab_id;
        String::new()
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn update_tab(tab_id: &str, current_url: Option<&str>, title: Option<&str>) -> bool {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::update_tab(tab_id, current_url, title);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (tab_id, current_url, title);
        false
    }
}

#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(crate) fn copy_image(
    tab_id: &str,
    url: &str,
    user_agent: Option<String>,
    cookie: Option<String>,
) -> Result<(), lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::copy_image(tab_id, url, user_agent, cookie);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (tab_id, url, user_agent, cookie);
        unavailable()
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn download(
    tab_id: &str,
    url: &str,
    user_agent: Option<&str>,
    suggested_filename: Option<&str>,
    source_page_url: Option<&str>,
    cookie: Option<&str>,
) -> Result<(), lingxia_error::Error> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::start_download(
        tab_id,
        url,
        user_agent,
        suggested_filename,
        source_page_url,
        cookie,
    );
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = (
            tab_id,
            url,
            user_agent,
            suggested_filename,
            source_page_url,
            cookie,
        );
        unavailable()
    }
}

#[cfg_attr(not(any(target_os = "android", target_env = "ohos")), allow(dead_code))]
pub(crate) fn classify_navigation_json(request_json: &str) -> Option<String> {
    #[cfg(feature = "browser-runtime")]
    return lingxia_browser::classify_navigation_json(request_json);
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = request_json;
        None
    }
}
