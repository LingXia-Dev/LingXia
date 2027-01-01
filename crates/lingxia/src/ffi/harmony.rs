#[path = "harmony/gpu_page.rs"]
mod gpu_page;
use lingxia_messaging::invoke_callback;
use lingxia_platform::harmony::camera;
#[cfg(feature = "webview")]
use lingxia_webview::platform::harmony as webview_harmony;
use lxapp::{
    CloseReason, CreatePageInstanceRequest, LxAppDelegate, LxAppUiEventResult, LxAppUiEventType,
    OrientationConfig, PageInstanceEvent, PageNamedBy, PageOrientation, PageOwner, PageTarget,
    PresentationKind, SceneId,
};
use napi_derive_ohos::napi;
use napi_ohos::bindgen_prelude::Object;
use napi_ohos::bindgen_prelude::*;

/// NAPI-compatible LxApp information
#[napi(object)]
pub struct LxAppInfo {
    pub app_name: String,
    pub version: String,
    pub release_type: String,
    pub cache_dir: String,
}

/// NAPI-compatible TabBar state with items array
#[napi(object)]
pub struct TabBarState {
    pub color: u32,
    pub selected_color: u32,
    pub background_color: u32,
    pub border_style: u32,
    pub position: TabBarPosition,
    pub dimension: i32,
    pub is_visible: bool,
    pub items: Vec<TabItem>,
    pub selected_index: i32,
    /// First item the compact strip folds into its overflow menu, or -1 when
    /// every item has a slot of its own.
    pub overflow_start_index: i32,
}

/// NAPI-compatible TabBar position enum
#[napi]
pub enum TabBarPosition {
    Bottom = 0,
    Left = 1,
    Right = 2,
}

/// NAPI-compatible UI event type enum
#[napi]
pub enum UiEventType {
    TabBarClick = 0,
    CapsuleClick = 1,
    NavigationClick = 2,
    BackPress = 3,
    PullDownRefresh = 4,
}

/// NAPI-compatible TabItem
#[napi(object)]
pub struct TabItem {
    /// Index in `lxapp.json`, which selection, badges and `switchTab` key on.
    /// A host receives only the items it shows, so this is not its position.
    pub index: i32,
    pub page_path: String,
    pub text: Option<String>,
    pub icon_path: Option<String>,
    pub selected: bool,
    pub badge: Option<String>, // Optional - only populated by get_tab_bar_item
    pub has_red_dot: Option<bool>, // Optional - only populated by get_tab_bar_item
}

/// NAPI-compatible NavigationBar state
#[napi(object)]
pub struct NavigationBarState {
    pub navigation_bar_background_color: u32,
    pub navigation_bar_foreground_color: u32,
    pub navigation_bar_divider_color: u32,
    pub navigation_bar_text_style: String,
    pub navigation_bar_title_text: String,
    pub show_navbar: bool,
    pub show_back_button: bool,
    pub show_home_button: bool,
    pub capsule_background_color: u32,
    pub capsule_foreground_color: u32,
    pub capsule_divider_color: u32,
    pub capsule_interaction_color: u32,
    /// The page's appearance: its pin, else the lxapp's.
    pub appearance_dark: bool,
}

/// NAPI-compatible current LxApp information
#[napi(object)]
pub struct CurrentLxApp {
    pub appid: String,
    pub path: String,
    pub session_id: i64,
}

#[napi]
pub fn lingxia_init(
    env: Env,
    callback_function: Function<'static>,
    data_dir: String,
    cache_dir: String,
    #[napi(ts_arg_type = "resourceManager.ResourceManager | null")] resource_manager: Option<
        Object,
    >,
    languages: String,
    host_appearance_dark: bool,
) -> Option<String> {
    crate::logging::init();

    log::info!(
        "Initializing Lingxia SDK with data_dir: {}, cache_dir: {}, languages: {}",
        data_dir,
        cache_dir,
        languages
    );

    // Initialize TSFN
    if let Err(e) = lingxia_messaging::arkts::init(callback_function) {
        log::error!("Failed to initialize TSFN: {}", e);
        return None;
    }
    gpu_page::install(&env, &data_dir);

    // Only create App if we have ResourceManager
    if resource_manager.is_none() {
        log::error!("ResourceManager is required but not provided");
        return None;
    }

    lingxia_platform::harmony::set_harmony_host_appearance_dark(host_appearance_dark);
    lxapp::add_display_language_effective_listener(Box::new(|_| {
        lingxia_platform::harmony::display_language_changed();
    }));
    lingxia_platform::traits::screenshot::set_surface_frames(lingxia_view_harmony::frame);

    // Create Platform instance
    let platform = match lingxia_platform::os::Platform::new(
        data_dir.to_string(),
        cache_dir.to_string(),
        env,
        resource_manager,
        languages,
    ) {
        Ok(platform) => platform,
        Err(e) => {
            log::error!("Failed to create Platform: {}", e);
            return None;
        }
    };

    match crate::init_with_platform(platform) {
        Ok(info) => info.into_lxapp_id(),
        Err(error) => {
            log::error!("Failed to initialize LingXia runtime: {error}");
            None
        }
    }
}

/// The system runs low on memory: hidden GPU pages give up their surfaces, and pages what
/// their CPU frames reuse.
#[napi]
pub fn on_memory_pressure() {
    lxapp::release_retained_surfaces();
    gpu_page::release_overlays();
    lingxia_view_harmony::release_transient();
    lingxia_view_harmony::lingxia_view::ViewWorker::release_spares();
    lingxia_view_harmony::lingxia_view::memory_pressure();
}

#[napi]
pub fn on_host_appearance_changed(dark: bool) {
    lingxia_platform::harmony::set_harmony_host_appearance_dark(dark);
    lxapp::refresh_auto_appearances();
}

/// Process-level foreground state, from the application state callback.
/// A nonzero `grace_token` names a suspend delay ArkTS took for this
/// transition; it is handed back through `endBackgroundGrace` once every
/// `watch_foreground` callback for it has returned.
#[napi]
pub fn on_host_foreground_changed(foreground: bool, grace_token: u32) {
    gpu_page::overlays_foreground_changed(foreground);
    // The shared renderer outlives every window. Drop its peak scratch
    // allocations on background without evicting pages or their surfaces.
    if !foreground && crate::app::is_foreground() {
        lingxia_view_harmony::release_transient();
    }
    if grace_token == 0 {
        crate::app::set_foreground(foreground);
        return;
    }
    crate::app::set_foreground_with_grace(foreground, move || {
        let token = grace_token.to_string();
        if let Err(error) = lingxia_messaging::arkts::call_arkts("endBackgroundGrace", &[&token]) {
            log::warn!("failed to end background grace {token}: {error:?}");
        }
    });
}

#[napi]
pub fn on_host_locale_changed(languages: String) {
    let list = lingxia_platform::traits::app_runtime::split_languages(&languages);
    if let Err(error) = lxapp::refresh_display_language_system(&list) {
        log::warn!("Ignoring invalid HarmonyOS host languages '{languages}': {error}");
    }
}

#[napi]
pub fn on_host_region_changed(time_zone: String, hour_cycle: String, first_weekday: u32) {
    lxapp::update_device_region(
        Some(&time_zone),
        Some(&hour_cycle),
        lxapp::weekday_from_sunday_first(first_weekday as i32),
    );
    gpu_page::broadcast_time_changed();
}

/// Widen the compact tab strip to the declaration cap. Tablets stay mobile
/// for `showOn`; this only changes how many strip slots fit.
#[napi]
pub fn set_pad(pad: bool) {
    lxapp::host_class::set_pad(pad);
}

/// Return the effective display language selected by the runtime.
#[napi]
pub fn get_display_language() -> String {
    crate::app::display_language().to_string()
}

/// The launch face is on screen, in this appearance — the one the start
/// window resolved. Runs before runtime initialization; the launch face must
/// never wait on the runtime.
#[napi]
pub fn splash_mark_launch_face(dark: bool) {
    crate::splash::mark_launch_face(dark)
}

/// A theme role as `#rrggbb` or `#aarrggbb`: `appid`'s theme, or the host's for an empty `appid`.
/// Empty when there is no host theme or the role is unknown.
#[napi]
pub fn theme_role(appid: String, role: String, dark: bool) -> String {
    lxapp::theme::theme_role(&appid, &role, dark)
        .map(lingxia_theme::Rgba::argb_hex)
        .unwrap_or_default()
}

/// What lies under a page (`shown` is its instance id or webtag, empty for the page the lxapp
/// shows) or a float (its surface id), as `#rrggbb`; empty once it is gone.
#[napi]
pub fn floor_of(appid: String, shown: String) -> String {
    lxapp::theme::floor_of(&appid, &shown)
        .map(lingxia_theme::Rgba::argb_hex)
        .unwrap_or_default()
}

#[napi]
pub fn forward_host_log(
    level: i32,
    category: String,
    appid: String,
    path: String,
    message: String,
) -> bool {
    crate::logging::forward_host_log(level, &category, &appid, &path, &message)
}

/// Set the runtime log threshold (0=verbose … 4=error). See
/// [`crate::logging::set_log_level`].
#[napi]
pub fn set_log_level(level: i32) {
    crate::logging::set_log_level(level);
}

/// Whether a host log at `level` would be recorded. See
/// [`crate::logging::host_log_enabled`].
#[napi]
pub fn host_log_enabled(level: i32) -> bool {
    crate::logging::host_log_enabled(level)
}

/// Push ArkTS-sampled WebView state (URL/title/back-forward) into the Rust
/// webview delegate; the ArkWeb C surface cannot query these itself. Empty
/// strings mean "no sample".
#[napi]
pub fn notify_web_view_state(
    web_tag: String,
    native_generation: String,
    url: String,
    title: String,
    can_go_back: bool,
    can_go_forward: bool,
) {
    #[cfg(feature = "webview")]
    webview_harmony::notify_webview_state(
        &web_tag,
        &native_generation,
        &url,
        &title,
        can_go_back,
        can_go_forward,
    );
    #[cfg(not(feature = "webview"))]
    let _ = (
        web_tag,
        native_generation,
        url,
        title,
        can_go_back,
        can_go_forward,
    );
}

/// Register custom schemes (must be called before WebEngine initialization)
#[napi]
pub fn register_custom_schemes() -> bool {
    #[cfg(feature = "webview")]
    {
        if let Err(e) = webview_harmony::register_custom_schemes() {
            log::error!("Failed to register custom schemes: {}", e);
            false
        } else {
            true
        }
    }
    #[cfg(not(feature = "webview"))]
    {
        false
    }
}

#[napi]
fn open_initial_home() -> bool {
    crate::bootstrap::open_initial_home(false)
}

/// Get LxApp information
#[napi]
fn get_lx_app_info(appid: String) -> Option<LxAppInfo> {
    lxapp::try_get(&appid).map(|lxapp| {
        let rust_app_info = lxapp.get_lxapp_info();
        LxAppInfo {
            // Registry name when there is one, so a renamed app reads the same
            // here as it does on every other host.
            app_name: lxapp::lxapp_display_name(&appid).unwrap_or(rust_app_info.app_name),
            version: rust_app_info.version,
            release_type: rust_app_info.release_type,
            cache_dir: lxapp.user_cache_dir.to_string_lossy().into_owned(),
        }
    })
}

#[napi]
fn get_lx_app_more_actions(appid: String) -> String {
    lxapp::try_get(&appid)
        .map(|app| app.more_actions_json())
        .unwrap_or_else(|| r#"{"generation":0,"items":[]}"#.to_string())
}

/// Resolve a lx:// URI or sandbox path to a native-consumable URL/path.
///
/// - Accepts `lx://usercache/...`, `lx://userdata/...`, relative paths like `images/1.png`,
///   and absolute paths.
/// - Returns `file://...` for local filesystem paths on Harmony, or `null` if not accessible.
/// - Passes through `http(s)://...` unchanged.
#[napi]
pub fn resolve_lx_uri(appid: String, input: String) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }

    let lxapp = lxapp::try_get(&appid)?;

    let resolved = if let Some(path) = trimmed.strip_prefix("file://") {
        lxapp.resolve_accessible_path(path).ok()?
    } else {
        lxapp.resolve_accessible_path(trimmed).ok()?
    };

    Some(format!("file://{}", resolved.to_string_lossy()))
}

#[napi]
pub fn handle_browser_navigation_policy(request_json: String) -> Option<String> {
    crate::browser::classify_navigation_json(&request_json)
}

/// See [`lxapp::url_surface_loads`].
#[napi]
pub fn url_surface_loads(
    surface_id: String,
    url: String,
    main_frame: bool,
    new_window: bool,
) -> bool {
    #[cfg(feature = "webview")]
    {
        lxapp::url_surface_loads(&surface_id, &url, main_frame, new_window)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (surface_id, url, main_frame, new_window);
        false
    }
}

/// See [`lxapp::url_surface_person_acted`].
#[napi]
pub fn url_surface_person_acted(surface_id: String, by_engine: bool) {
    #[cfg(feature = "webview")]
    lxapp::url_surface_person_acted(&surface_id, by_engine);
    #[cfg(not(feature = "webview"))]
    let _ = (surface_id, by_engine);
}

#[napi(object)]
pub struct LoginServer {
    pub name: String,
    pub elsewhere: bool,
    pub unprotected: bool,
}

/// See [`lingxia_webview::login_server`].
#[napi]
pub fn login_server(host: String, page: String) -> LoginServer {
    #[cfg(feature = "webview")]
    {
        let server = lingxia_webview::login_server(&host, &page);
        LoginServer {
            name: server.name,
            elsewhere: server.elsewhere,
            unprotected: server.unprotected,
        }
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = page;
        LoginServer {
            name: host,
            elsewhere: false,
            unprotected: false,
        }
    }
}

/// See [`lxapp::url_surface_dialog_title`]; empty for `None`.
#[napi]
pub fn url_surface_dialog_title(surface_id: String, frame_url: String) -> String {
    #[cfg(feature = "webview")]
    {
        lxapp::url_surface_dialog_title(&surface_id, &frame_url).unwrap_or_default()
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (surface_id, frame_url);
        String::new()
    }
}

/// See [`lxapp::url_surface_dialog_closed`].
#[napi]
pub fn url_surface_dialog_closed(surface_id: String) {
    #[cfg(feature = "webview")]
    lxapp::url_surface_dialog_closed(&surface_id);
    #[cfg(not(feature = "webview"))]
    let _ = surface_id;
}

/// See [`lxapp::url_surface_site_answer`].
#[napi]
pub fn url_surface_site_answer(
    surface_id: String,
    origin: String,
    question: String,
) -> Option<bool> {
    #[cfg(feature = "webview")]
    {
        lxapp::url_surface_site_answer(&surface_id, &origin, &question)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (surface_id, origin, question);
        None
    }
}

#[napi]
pub fn url_surface_keep_site_answer(
    surface_id: String,
    origin: String,
    question: String,
    yes: bool,
) {
    #[cfg(feature = "webview")]
    lxapp::url_surface_keep_site_answer(&surface_id, &origin, &question, yes);
    #[cfg(not(feature = "webview"))]
    let _ = (surface_id, origin, question, yes);
}

#[napi]
pub fn webview_load_error_document(url: String) -> String {
    #[cfg(feature = "webview")]
    {
        crate::webview_error::load_error_document(&url)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = url;
        String::new()
    }
}

#[napi]
pub fn open_browser_tab(appid: String, session_id: i64, url: String) -> Option<String> {
    if session_id <= 0 {
        return None;
    }
    crate::browser::open_for_app(&appid, session_id as u64, &url, None).ok()
}

/// Browser chrome shows its system-page entries only when the host bundles them.
#[napi]
pub fn browser_system_pages_enabled() -> bool {
    lingxia_host_config::browser_system_pages_enabled()
}

/// Native browser chrome only: the authority remains sealed in Rust.
#[napi]
pub fn open_browser_system_page(page: String, query_json: String) -> bool {
    crate::browser::open_system_page_json(&page, &query_json)
}

#[napi]
pub fn open_standalone_browser_tab(appid: String, session_id: i64, url: String) -> Option<String> {
    if session_id <= 0 {
        return None;
    }
    crate::browser::open_standalone_for_app(&appid, session_id as u64, &url, None).ok()
}

/// Open an aside tab in the shared in-app browser: self chrome minus the
/// address bar (compact `{ url } with placement: 'aside'`).
#[napi]
pub fn open_aside_browser_tab(appid: String, session_id: i64, url: String) -> Option<String> {
    if session_id <= 0 {
        return None;
    }
    crate::browser::open_aside_for_app(&appid, session_id as u64, &url, None).ok()
}

/// Whether the tab belongs to the API-managed aside browser group.
#[napi]
pub fn browser_tab_is_aside(tab_id: String) -> bool {
    crate::browser::tab_is_aside(&tab_id)
}

/// Runs a side panel command on `appid`'s window graph: `focus` a child, `collapse` /
/// `restore` / `maximize` / `unmaximize` a slot, or `unregister` a host aside.
#[napi]
pub fn aside_command(appid: String, command: String, arg: String) -> bool {
    let Some(app) = lxapp::try_get(&appid) else {
        return false;
    };
    match command.as_str() {
        "focus" => app.focus_shell_surface(&arg),
        "collapse" => app.set_shell_slot_collapsed(&arg, true),
        "restore" => app.set_shell_slot_collapsed(&arg, false),
        "maximize" => app.set_shell_slot_maximized(&arg, true),
        "unmaximize" => app.set_shell_slot_maximized(&arg, false),
        "unregister" => {
            app.unregister_host_aside(&arg);
            true
        }
        _ => false,
    }
}

/// Shows `lingxia.yaml` panel `surface_id` (lxapp content) in the window graph and opens
/// its lxapp as that panel. False when it is not such a panel.
#[napi]
pub fn open_declared_panel(surface_id: String, edge: String) -> bool {
    crate::app::declared_panel::open(&surface_id, &edge)
}

/// Ends the lxapp a declared panel showed.
#[napi]
pub fn close_declared_panel(appid: String) -> bool {
    crate::app::declared_panel::close(&appid)
}

#[napi]
pub fn browser_tab_close(tab_id: String) -> bool {
    crate::browser::close(&tab_id).is_ok()
}

/// Navigate an existing browser tab to a URL through the browser runtime,
/// which swaps the lxapp start page for a web view as needed.
#[napi]
pub fn browser_tab_navigate(tab_id: String, url: String) -> bool {
    crate::browser::navigate(&tab_id, &url).is_ok()
}

/// The person's Reload.
#[napi]
pub fn browser_tab_reload(tab_id: String) -> bool {
    crate::browser::reload(&tab_id)
}

/// Puts the image at `url` on the clipboard; a failure shows on screen.
#[napi]
pub fn browser_copy_image(tab_id: String, url: String, user_agent: String, cookie: String) {
    let given = |text: String| (!text.is_empty()).then_some(text);
    if let Err(e) = crate::browser::copy_image(&tab_id, &url, given(user_agent), given(cookie)) {
        log::error!("[Harmony] browserCopyImage failed: {e}");
    }
}

/// The user's New Tab: like `openBrowserTab` at `about:blank`, and the start page over it is
/// owed focus.
#[napi]
pub fn open_user_new_browser_tab(appid: String, session_id: i64) -> Option<String> {
    let owner =
        (!appid.is_empty() && session_id > 0).then_some((appid.as_str(), session_id as u64));
    crate::browser::open_user_new_tab(owner)
        .inspect_err(|e| log::error!("[Harmony] openUserNewBrowserTab failed: {e}"))
        .ok()
}

/// Whether the tab is at its start, where the start page shows over it.
#[napi]
pub fn browser_tab_at_start(tab_id: String) -> bool {
    crate::browser::tab_at_start(&tab_id)
}

/// The address that failed or crashed, while the error page stands for it.
#[napi]
pub fn browser_tab_failed_url(tab_id: String) -> Option<String> {
    crate::browser::tab_failed_url(&tab_id)
}

/// The addresses that failed in the tab's history.
#[napi]
pub fn browser_tab_failed_urls(tab_id: String) -> Vec<String> {
    crate::browser::tab_failed_urls(&tab_id)
}

/// The step of Back in a browser's `history`, which ends with the page shown; 0 without a page
/// before. See [`lingxia_webview::page_before`].
#[napi]
pub fn step_back_past_errors(history: Vec<String>, failed: Vec<String>) -> i32 {
    #[cfg(feature = "webview")]
    {
        lingxia_webview::page_before(&history, &failed)
            .map_or(0, |index| index as i32 + 1 - history.len() as i32)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (history, failed);
        0
    }
}

/// One-shot: true once after the user's New Tab, when the start page should take focus.
#[napi]
pub fn browser_take_start_focus(tab_id: String) -> bool {
    crate::browser::take_start_focus(&tab_id)
}

/// The address field took focus: a later start-page focus claim is refused.
#[napi]
pub fn browser_address_bar_focused() {
    crate::browser::address_bar_focused();
}

/// A new start page as JSON `{appId, sessionId, pageInstanceId, iconPath, webTag}`; None when none is
/// declared or it could not be made.
#[napi]
pub fn create_browser_start_page() -> Option<String> {
    let page = crate::browser::create_start_page()
        .inspect_err(|e| log::error!("[Harmony] createBrowserStartPage failed: {e}"))
        .ok()??;
    Some(
        serde_json::json!({
            "appId": page.appid,
            "sessionId": page.session_id,
            "pageInstanceId": page.page_instance_id,
            "iconPath": page.icon_path,
            "webTag": page.webtag,
        })
        .to_string(),
    )
}

/// The address bar's submit as JSON `{action, url?}`; empty when the host resolves it itself.
#[napi]
pub fn browser_submit_address(raw: String, current_url: String, tab_id: String) -> String {
    crate::browser::submit_address(&raw, &current_url, &tab_id).unwrap_or_default()
}

/// Whether the start page instance still lives; untitled is still alive.
#[napi]
pub fn browser_start_page_alive(appid: String, page_instance_id: String) -> bool {
    crate::browser::start_page_alive(&appid, &page_instance_id)
}

/// The start page's title in the current language; empty once the instance is gone.
#[napi]
pub fn browser_start_page_title(appid: String, page_instance_id: String) -> String {
    crate::browser::start_page_title(&appid, &page_instance_id).unwrap_or_default()
}

/// Sync the Rust-side active tab when switching to an already-live tab.
#[napi]
pub fn browser_tab_activate(tab_id: String) {
    crate::browser::mark_active(&tab_id);
}

#[napi]
pub fn get_builtin_browser_app_id() -> String {
    crate::browser::APP_ID.to_string()
}

#[napi]
pub fn browser_tab_path_for_id(tab_id: String) -> String {
    crate::browser::tab_path(&tab_id)
}

#[napi]
pub fn browser_tab_webtag(tab_id: String) -> String {
    crate::browser::tab_webtag(&tab_id)
}

#[napi]
pub fn browser_url_is_hidden(raw: String) -> bool {
    crate::browser::should_hide_url(&raw)
}

#[napi]
pub fn set_surface_width(appid: String, width: f64) -> bool {
    lxapp::try_get(&appid)
        .map(|lxapp| lxapp.set_surface_width(width))
        .unwrap_or(false)
}

#[napi]
pub fn set_surface_viewport(appid: String, width: f64, height: f64) -> bool {
    lxapp::try_get(&appid)
        .map(|lxapp| lxapp.set_surface_viewport(width, height))
        .unwrap_or(false)
}

#[napi]
pub fn surface_derived_layout(appid: String) -> String {
    lxapp::try_get(&appid)
        .and_then(|lxapp| lxapp.surface_derived_layout())
        .and_then(|layout| serde_json::to_string(&layout).ok())
        .unwrap_or_else(|| "null".to_string())
}

/// Whether the tab bar shows over the page at `path`, whichever page is current.
#[napi]
fn tab_bar_visible_on(appid: String, path: String) -> bool {
    lxapp::try_get(&appid)
        .and_then(|lxapp| lxapp.get_tabbar())
        .is_some_and(|tabbar| tabbar.is_visible_on(&path))
}

/// Get complete TabBar state with items array
#[napi]
fn get_tab_bar(appid: String) -> Option<TabBarState> {
    lxapp::try_get(&appid).and_then(|lxapp| {
        let resolved = lxapp.resolved_tabbar_style()?;
        lxapp.get_tabbar().map(|tabbar| {
            let items: Vec<TabItem> = tabbar
                .visible_items()
                .map(|(index, item)| TabItem {
                    index: index as i32,
                    page_path: item.page_path.clone(),
                    text: item.text.clone(),
                    icon_path: item.icon_path.clone(),
                    selected: tabbar.selected_index == index as i32,
                    badge: item.badge.clone(),
                    has_red_dot: Some(item.has_red_dot),
                })
                .collect();

            TabBarState {
                color: resolved.foreground_color.argb(),
                selected_color: resolved.selected_foreground_color.argb(),
                background_color: resolved
                    .background_color
                    .map(|color| color.argb())
                    .unwrap_or(0),
                border_style: resolved
                    .divider_color
                    .map(|color| color.argb())
                    .unwrap_or(0),
                position: TabBarPosition::Bottom,
                dimension: 72,
                is_visible: lxapp.tabbar_visible_now(),
                items,
                selected_index: tabbar.selected_index,
                overflow_start_index: tabbar.compact_overflow_slot_index(),
            }
        })
    })
}

/// Get page navigation bar state with boolean controls
#[napi]
pub fn get_navigation_bar_state(appid: String, path: String) -> Option<NavigationBarState> {
    lxapp::try_get(&appid).map(|lxapp| {
        let rust_state = lxapp.get_navbar_state(&path);
        let style = lxapp.resolved_navigation_bar_style(&path);
        let capsule = lxapp.resolved_capsule_style(&path);
        let text_style = style.foreground_text_style();

        NavigationBarState {
            navigation_bar_background_color: style.background_color.argb(),
            navigation_bar_foreground_color: style.foreground_color.argb(),
            navigation_bar_divider_color: style.divider_color.argb(),
            navigation_bar_text_style: text_style.to_string(),
            navigation_bar_title_text: rust_state.title(),
            show_navbar: rust_state.show_navbar,
            show_back_button: rust_state.show_back_button,
            show_home_button: rust_state.home_button_visible(),
            capsule_background_color: capsule.background_color.argb(),
            capsule_foreground_color: capsule.foreground_color.argb(),
            capsule_divider_color: capsule.divider_color.argb(),
            capsule_interaction_color: capsule.interaction_color.argb(),
            appearance_dark: lxapp.page_appearance(&path).is_dark(),
        }
    })
}

/// Notify that LxApp was opened. Returns the webtag of the page instance the
/// open landed on, empty when the open is rejected. `runtime_named`: the
/// runtime named `path`, and the host only says that it shows it.
#[napi]
pub fn on_lxapp_opened(
    appid: String,
    path: String,
    session_id: i64,
    runtime_named: bool,
) -> String {
    if session_id <= 0 {
        log::warn!(
            "on_lxapp_opened called without valid session_id for {}",
            appid
        );
        return String::new();
    }
    let Some(lxapp_instance) = lxapp::try_get(&appid) else {
        return String::new();
    };
    if lxapp_instance.session_id() != session_id as u64 {
        return String::new();
    }

    lxapp::create_page_instance(CreatePageInstanceRequest {
        owner: PageOwner::Scene(SceneId("system".to_string())),
        appid,
        target: PageTarget::Path(path),
        query: None,
        surface: PresentationKind::Window,
        named_by: match runtime_named {
            true => PageNamedBy::Runtime,
            false => PageNamedBy::HostCode,
        },
    })
    .ok()
    .and_then(|created| lxapp_instance.get_page_by_instance_id(&created.page_instance_id))
    .map(|page| page.webtag().key().to_string())
    .unwrap_or_default()
}

#[napi]
pub fn get_page_instance_id(appid: String, path: String, session_id: i64) -> String {
    if session_id <= 0 {
        return String::new();
    }

    fn normalize_lookup_path(path: &str) -> &str {
        let path = path.split('?').next().unwrap_or(path);
        path.split('#').next().unwrap_or(path)
    }

    let Some(lxapp_instance) = lxapp::try_get(&appid) else {
        return String::new();
    };
    if lxapp_instance.session_id() != session_id as u64 {
        return String::new();
    }

    let normalized_path = normalize_lookup_path(&path);
    let resolved_path = lxapp_instance
        .find_page_path(normalized_path)
        .unwrap_or_else(|| normalized_path.to_string());
    lxapp_instance
        .page_instance_id_for_path(&resolved_path)
        .unwrap_or_default()
}

/// Full webtag of the live page instance a path currently resolves to.
/// Page webtags are per-instance, so shells must ask the runtime instead of
/// reconstructing tags from paths.
#[napi]
pub fn get_page_webtag(appid: String, path: String, session_id: i64) -> String {
    if session_id <= 0 {
        return String::new();
    }
    let Some(lxapp_instance) = lxapp::try_get(&appid) else {
        return String::new();
    };
    if lxapp_instance.session_id() != session_id as u64 {
        return String::new();
    }
    let normalized_path = {
        let path = path.split('?').next().unwrap_or(&path);
        path.split('#').next().unwrap_or(path)
    };
    let resolved_path = lxapp_instance
        .find_page_path(normalized_path)
        .unwrap_or_else(|| normalized_path.to_string());
    lxapp_instance
        .get_page(&resolved_path)
        .map(|page| page.webtag().key().to_string())
        .unwrap_or_default()
}

#[napi]
pub fn notify_page_instance_mounted(page_instance_id: String) -> bool {
    lxapp::notify_page_instance_by_id(&page_instance_id, PageInstanceEvent::Mounted).is_ok()
}

#[napi]
pub fn notify_page_instance_visible(page_instance_id: String) -> bool {
    lxapp::notify_page_instance_by_id(&page_instance_id, PageInstanceEvent::Visible).is_ok()
}

#[napi]
pub fn notify_page_instance_hidden(page_instance_id: String, reason: String) -> bool {
    lxapp::notify_page_instance_by_id(
        &page_instance_id,
        PageInstanceEvent::Hidden {
            reason: parse_close_reason(&reason),
        },
    )
    .is_ok()
}

#[napi]
pub fn dispose_page_instance(page_instance_id: String, reason: String) -> bool {
    lxapp::dispose_page_instance_by_id(&page_instance_id, parse_close_reason(&reason)).is_ok()
}

#[napi]
pub fn on_surface_closed(appid: String, id: String, reason: String) -> bool {
    if let Some(lxapp) = lxapp::try_get(&appid) {
        let _ = lxapp.forget_surface_with_reason(&id, &reason);
    }
    #[cfg(feature = "standard")]
    {
        lingxia_logic::notify_surface_closed(&id, &reason)
    }
    #[cfg(not(feature = "standard"))]
    {
        let _ = reason;
        false
    }
}

fn parse_close_reason(reason: &str) -> CloseReason {
    match reason.trim().to_ascii_lowercase().as_str() {
        "user" => CloseReason::User,
        "owner_closed" => CloseReason::OwnerClosed,
        "app_closed" | "appclose" | "close" => CloseReason::AppClosed,
        "programmatic" => CloseReason::Programmatic,
        "failed" | "presentation_failed" => CloseReason::Unknown,
        _ => CloseReason::Unknown,
    }
}

/// Notify that LxApp was closed
#[napi]
pub fn on_lxapp_closed(appid: String, session_id: i64) -> i32 {
    crate::close::report(&appid, session_id) as i32
}

/// The app sheet of `session_id` is laid out and done rising: its `opened` settles.
#[napi]
pub fn on_lxapp_sheet_presented(appid: String, session_id: i64) {
    if session_id > 0
        && let Some(lxapp) = lxapp::try_get(&appid)
    {
        lxapp.on_sheet_presented(session_id as u64);
    }
}

/// Notify device orientation changes from host platform.
#[napi]
pub fn on_device_orientation_changed(appid: String, session_id: i64, value: String) -> bool {
    let Some(lxapp) = lxapp::try_get(&appid) else {
        return false;
    };

    if session_id <= 0 || lxapp.session_id() != session_id as u64 {
        return false;
    }

    let normalized = match value.as_str() {
        "portrait" => "portrait",
        "landscape" => "landscape",
        _ => return false,
    };

    let payload = format!(r#"{{"value":"{}"}}"#, normalized);
    lxapp::publish_app_event(&appid, "DeviceOrientationChange", Some(payload))
}

/// Get page orientation for a specific page path.
/// Returns: 0=auto, 1=portrait, 2=landscape, 3=reverse-portrait, 4=reverse-landscape
#[napi]
pub fn get_page_orientation(appid: String, path: String) -> i32 {
    let Some(lxapp_instance) = lxapp::try_get(&appid) else {
        return 0;
    };

    let orientation = lxapp_instance.get_page_orientation(&path);
    orientation_to_value(orientation)
}

fn orientation_to_value(orientation: OrientationConfig) -> i32 {
    match (orientation.mode, orientation.rotation) {
        (PageOrientation::Auto, _) => 0,
        (PageOrientation::Portrait, 180) => 3,
        (PageOrientation::Portrait, _) => 1,
        (PageOrientation::Landscape, 180) => 4,
        (PageOrientation::Landscape, _) => 2,
    }
}

/// Notify that a page is being shown
#[napi]
pub fn on_page_show(appid: String, path: String) -> i32 {
    if let Some(lxapp) = lxapp::try_get(&appid) {
        lxapp.on_page_show(path);
    }
    0
}

/// Handle UI events from ArkTS
#[napi]
pub fn on_lxapp_event(appid: String, event_type: UiEventType, data: String) -> bool {
    let ui_event_type = match event_type {
        UiEventType::TabBarClick => LxAppUiEventType::TabBarClick,
        UiEventType::CapsuleClick => LxAppUiEventType::CapsuleClick,
        UiEventType::NavigationClick => LxAppUiEventType::NavigationClick,
        UiEventType::BackPress => LxAppUiEventType::BackPress,
        UiEventType::PullDownRefresh => LxAppUiEventType::PullDownRefresh,
    };

    lxapp::try_get(&appid)
        // False for `BackgroundHost` too: Back left unhandled is what sends the app there.
        .is_some_and(|lxapp| {
            lxapp.on_lxapp_event_result(ui_event_type, data) == LxAppUiEventResult::Handled
        })
}

/// Handle AppLink URL by processing the path without host
#[napi]
pub fn on_applink_received(applink_url: String) -> i32 {
    lingxia_service::applink::deliver(&applink_url)
}

/// A local notification was tapped. The token is opaque to the SDK; the host
/// resolves it to the target it staged when the notification was published.
#[napi]
pub fn on_notification_activated(activation_token: String) -> i32 {
    crate::navigation::activate_notification(&activation_token)
}

/// Push: device token from ArkTS
#[napi]
pub fn on_push_token_received(token: String) -> i32 {
    crate::push::bind_push_token_for_ffi(token)
}

/// Push: link/message from ArkTS (trigger: 0=Background,1=Tap,2=Launch)
#[napi]
pub fn on_pushlink_received(url: String, trigger: i32) -> i32 {
    let trigger_name = match trigger {
        0 => "Background",
        1 => "Tap",
        2 => "Launch",
        _ => "Unknown",
    };
    log::info!("[Harmony] Push Link received (trigger: {trigger_name})");
    lingxia_service::applink::deliver(&url)
}

/// Dev mark state: 0=hidden, 1=DEV, 2=PAIR, 3=disconnected, 4=connected.
#[napi]
pub fn dev_mark() -> i32 {
    lingxia_host_config::dev_mark() as i32
}

/// Get current active LxApp ID and path from Rust stack
#[napi]
fn get_current_lxapp() -> CurrentLxApp {
    let (current_appid, current_path, current_session_id) = lxapp::get_current_lxapp();
    CurrentLxApp {
        appid: current_appid,
        path: current_path,
        session_id: current_session_id as i64,
    }
}

/// Get runtime session id for a specific lxapp.
#[napi]
fn get_lxapp_session_id(appid: String) -> i64 {
    lxapp::try_get(&appid)
        .map(|lxapp| lxapp.session_id() as i64)
        .unwrap_or(0)
}

/// Re-measure host chrome and publish the Page Chrome View snapshot.
/// `js_name` keeps the acronym as `UI`; napi-ohos would otherwise export
/// `syncLxappHostUi`, which ArkTS then fails to import as `syncLxappHostUI`
/// and kills the ability with a SyntaxError.
#[napi(js_name = "syncLxappHostUI")]
fn sync_lxapp_host_ui(appid: String) -> bool {
    let Some(lxapp) = lxapp::try_get(&appid) else {
        return false;
    };
    lxapp.sync_host_ui();
    true
}

/// A native extension module's answer to `nativeExtensionCall`; false when nothing waits.
#[napi]
fn native_extension_resolve(call_id: String, json: String) -> bool {
    call_id
        .parse()
        .is_ok_and(|call_id| lingxia_platform::extension_channel::resolve(call_id, json))
}

/// A native extension module's refusal of `nativeExtensionCall`, with a code its Rust side
/// matches on.
#[napi]
fn native_extension_reject(call_id: String, code: String, message: String) -> bool {
    let failure = lingxia_platform::extension_channel::PlatformFailure::new(code, message);
    call_id
        .parse()
        .is_ok_and(|call_id| lingxia_platform::extension_channel::reject(call_id, failure))
}

#[napi]
fn on_audio_pcm(id: String, bytes: Uint8Array) -> bool {
    id.parse()
        .is_ok_and(|id| lingxia_platform::traits::audio::deliver_pcm(id, 48000, 1, bytes.to_vec()))
}

/// Callback from platform (called from ArkTS)
///
/// # Parameters
/// - `id`: Callback ID as string for correlating with pending operation
/// - `success`: Whether the operation completed successfully
/// - `data`: When `success=true`, contains JSON payload; when `success=false`, contains error code string (see i18n/err_code)
#[napi]
fn on_callback(id: String, success: bool, data: String) -> bool {
    let id = match id.parse::<u64>() {
        Ok(parsed_id) => parsed_id,
        Err(_) => {
            log::error!("[HarmonyOS] Failed to parse callback ID: {}", id);
            return false;
        }
    };

    let result = if success {
        Ok(data)
    } else {
        // Parse data as u32 error code, default to 1000 (unknown error) if failed
        Err(data.parse::<u32>().unwrap_or(1000))
    };

    if invoke_callback(id, result) {
        true
    } else {
        log::warn!("[Harmony] Callback not found for id={}", id);
        false
    }
}

#[napi]
fn on_web_file_chooser_requested(
    request_id: String,
    webtag: String,
    native_view_token: String,
    source_url: String,
    accept_types_json: String,
    allow_multiple: bool,
    allow_directories: bool,
    capture: bool,
) -> bool {
    #[cfg(feature = "webview")]
    {
        lingxia_webview::platform::harmony::on_file_chooser_requested(
            &webtag,
            &native_view_token,
            &request_id,
            &source_url,
            &accept_types_json,
            allow_multiple,
            allow_directories,
            capture,
        )
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (
            request_id,
            webtag,
            native_view_token,
            source_url,
            accept_types_json,
            allow_multiple,
            allow_directories,
            capture,
        );
        false
    }
}

#[napi]
pub fn camera_init(surface_id: String, facing: String) -> bool {
    log::info!(
        "[Harmony.Camera] camera_init called: surfaceId={}, facing={}",
        surface_id,
        facing
    );
    match camera::camera_init(&surface_id, &facing) {
        Ok(v) => {
            log::info!("[Harmony.Camera] camera_init Ok: {}", v);
            v
        }
        Err(e) => {
            log::error!("[Harmony.Camera] camera_init Err: {}", e);
            false
        }
    }
}

#[napi]
pub fn camera_release() {
    camera::camera_release();
}

#[napi]
pub fn camera_switch_facing(is_back: bool) -> bool {
    camera::camera_switch_facing(is_back).unwrap_or(false)
}

#[napi]
pub fn camera_set_flash_mode(flash_on: bool) -> bool {
    camera::camera_set_flash_mode(flash_on).unwrap_or(false)
}

#[napi]
pub fn camera_start_video_with_surface(surface_id: String) -> bool {
    camera::camera_start_video_with_surface(&surface_id).unwrap_or(false)
}

#[napi]
pub fn camera_video_output_start() -> bool {
    camera::camera_video_output_start().unwrap_or(false)
}

#[napi]
pub fn camera_video_output_stop_and_release() -> bool {
    camera::camera_video_output_stop_and_release().unwrap_or(false)
}

#[napi]
pub fn camera_start_photo_with_surface(
    surface_id: String,
    callback_id: String,
    cache_dir: String,
) -> bool {
    log::info!(
        "[Harmony.Camera] camera_start_photo_with_surface: surface_id={}, callback_id={}, cache_dir={}",
        surface_id,
        callback_id,
        cache_dir
    );
    camera::camera_start_photo_with_surface(&surface_id, &callback_id, &cache_dir).unwrap_or(false)
}

#[napi]
pub fn camera_take_photo() -> bool {
    camera::camera_take_photo().is_ok()
}

#[napi]
pub fn on_webview_controller_created(webtag: String, native_view_token: String) -> bool {
    #[cfg(feature = "webview")]
    {
        match webview_harmony::webview_controller_created(&webtag, &native_view_token) {
            Ok(_) => true,
            Err(e) => {
                log::error!(
                    "[Harmony] Failed to process webview created callback for {}: {}",
                    webtag,
                    e
                );
                false
            }
        }
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token);
        false
    }
}

#[napi]
pub fn on_webview_controller_destroyed(webtag: String, native_view_token: String) -> bool {
    #[cfg(feature = "webview")]
    {
        webview_harmony::webview_controller_destroyed(&webtag, &native_view_token);
        true
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token);
        false
    }
}

#[napi]
pub fn on_webview_page_begin(
    webtag: String,
    native_view_token: String,
    page_epoch: String,
    url: String,
) -> bool {
    #[cfg(feature = "webview")]
    {
        let Ok(page_epoch) = page_epoch.parse::<u64>() else {
            return false;
        };
        webview_harmony::on_page_begin(&webtag, &native_view_token, page_epoch, &url)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, page_epoch, url);
        false
    }
}

#[napi]
pub fn on_webview_document_commit(
    webtag: String,
    native_view_token: String,
    page_epoch: String,
    url: String,
) -> bool {
    #[cfg(feature = "webview")]
    {
        let Ok(page_epoch) = page_epoch.parse::<u64>() else {
            return false;
        };
        webview_harmony::on_document_commit(&webtag, &native_view_token, page_epoch, &url)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, page_epoch, url);
        false
    }
}

#[napi]
pub fn on_webview_page_end(
    webtag: String,
    native_view_token: String,
    page_epoch: String,
    url: String,
) -> bool {
    #[cfg(feature = "webview")]
    {
        let Ok(page_epoch) = page_epoch.parse::<u64>() else {
            return false;
        };
        webview_harmony::on_page_end(&webtag, &native_view_token, page_epoch, &url)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, page_epoch, url);
        false
    }
}

#[napi]
pub fn on_webview_loading_ended(webtag: String, native_view_token: String) {
    #[cfg(feature = "webview")]
    webview_harmony::on_loading_ended(&webtag, &native_view_token);
    #[cfg(not(feature = "webview"))]
    let _ = (webtag, native_view_token);
}

#[napi]
pub fn on_webview_person_acted(webtag: String, native_view_token: String, by_engine: bool) {
    #[cfg(feature = "webview")]
    webview_harmony::on_person_acted(&webtag, &native_view_token, by_engine);
    #[cfg(not(feature = "webview"))]
    let _ = (webtag, native_view_token, by_engine);
}

#[napi]
pub fn on_webview_render_exited(webtag: String, native_view_token: String) -> bool {
    #[cfg(feature = "webview")]
    {
        webview_harmony::on_render_exited(&webtag, &native_view_token)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token);
        false
    }
}

/// ArkTS → Rust callback for `captureScreenshot`.
/// `request_id_str` is passed as a string (not number) so JS numeric precision
/// cannot truncate it.
#[napi]
pub fn on_screenshot_result(request_id_str: String, png_base64: String, error: String) -> bool {
    #[cfg(feature = "webview")]
    {
        let Ok(request_id) = request_id_str.parse::<u64>() else {
            log::error!(
                "[Harmony] on_screenshot_result received unparseable request id: {}",
                request_id_str
            );
            return false;
        };
        if !error.trim().is_empty() {
            webview_harmony::complete_pending_screenshot_request(request_id, Err(error));
            return true;
        }
        use base64::Engine as _;
        match base64::engine::general_purpose::STANDARD.decode(png_base64.as_bytes()) {
            Ok(bytes) => {
                webview_harmony::complete_pending_screenshot_request(request_id, Ok(bytes));
                true
            }
            Err(err) => {
                webview_harmony::complete_pending_screenshot_request(
                    request_id,
                    Err(format!("failed to base64-decode screenshot payload: {err}")),
                );
                false
            }
        }
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (request_id_str, png_base64, error);
        false
    }
}

#[napi]
pub fn on_navigation_policy(
    webtag: String,
    native_view_token: String,
    url: String,
    has_user_gesture: bool,
    is_main_frame: bool,
    sends_form: bool,
) -> bool {
    #[cfg(feature = "webview")]
    {
        webview_harmony::check_navigation_policy(
            &webtag,
            &native_view_token,
            &url,
            has_user_gesture,
            is_main_frame,
            sends_form,
        )
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (
            webtag,
            native_view_token,
            url,
            has_user_gesture,
            is_main_frame,
            sends_form,
        );
        false
    }
}

#[napi]
pub fn on_new_window_policy(webtag: String, native_view_token: String, url: String) -> i32 {
    #[cfg(feature = "webview")]
    {
        webview_harmony::check_new_window_policy(&webtag, &native_view_token, &url)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, url);
        0
    }
}

#[napi]
pub fn on_web_fullscreen_changed(
    webtag: String,
    native_view_token: String,
    fullscreen: bool,
) -> bool {
    #[cfg(feature = "webview")]
    {
        webview_harmony::on_web_fullscreen_changed(&webtag, &native_view_token, fullscreen)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, fullscreen);
        false
    }
}

#[napi]
pub fn admit_js_dialog(webtag: String, native_view_token: String, frame_url: String) -> String {
    #[cfg(feature = "webview")]
    {
        webview_harmony::admit_js_dialog(&webtag, &native_view_token, &frame_url)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, frame_url);
        String::new()
    }
}

#[napi]
pub fn on_js_dialog_closed(webtag: String, native_view_token: String) -> bool {
    #[cfg(feature = "webview")]
    {
        webview_harmony::on_js_dialog_closed(&webtag, &native_view_token)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token);
        false
    }
}

/// What the person answered to `question` about `origin` in this view.
#[napi]
pub fn site_answer(
    webtag: String,
    native_view_token: String,
    origin: String,
    question: String,
) -> Option<bool> {
    #[cfg(feature = "webview")]
    {
        webview_harmony::site_answer(&webtag, &native_view_token, &origin, &question)
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, origin, question);
        None
    }
}

#[napi]
pub fn keep_site_answer(
    webtag: String,
    native_view_token: String,
    origin: String,
    question: String,
    yes: bool,
) {
    #[cfg(feature = "webview")]
    webview_harmony::keep_site_answer(&webtag, &native_view_token, &origin, &question, yes);
    #[cfg(not(feature = "webview"))]
    let _ = (webtag, native_view_token, origin, question, yes);
}

#[napi]
pub fn check_web_permission_policy(
    webtag: String,
    native_view_token: String,
    origin: String,
    microphone: bool,
) -> bool {
    #[cfg(feature = "webview")]
    {
        webview_harmony::check_web_permission_policy(
            &webtag,
            &native_view_token,
            &origin,
            microphone,
        )
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (webtag, native_view_token, origin, microphone);
        false
    }
}

#[napi]
pub fn on_download_start(
    webtag: String,
    native_view_token: String,
    url: String,
    user_agent: String,
    content_disposition: String,
    mime_type: String,
    content_length: i64,
    cookie: String,
) -> bool {
    #[cfg(feature = "webview")]
    {
        webview_harmony::on_download_start(
            &webtag,
            &native_view_token,
            &url,
            &user_agent,
            &content_disposition,
            &mime_type,
            content_length,
            &cookie,
        )
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (
            webtag,
            native_view_token,
            url,
            user_agent,
            content_disposition,
            mime_type,
            content_length,
            cookie,
        );
        false
    }
}

#[napi]
pub fn on_load_error(
    webtag: String,
    native_generation: String,
    page_epoch: String,
    url: String,
    error_code: i32,
    description: String,
) -> bool {
    #[cfg(feature = "webview")]
    {
        let Ok(page_epoch) = page_epoch.parse::<u64>() else {
            return false;
        };
        webview_harmony::on_load_error(
            &webtag,
            &native_generation,
            page_epoch,
            &url,
            error_code,
            &description,
        );
        true
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (
            webtag,
            native_generation,
            page_epoch,
            url,
            error_code,
            description,
        );
        false
    }
}

#[napi]
pub fn is_pull_down_refresh_enabled(appid: String, path: String) -> bool {
    lxapp::is_pull_down_refresh_enabled(&appid, &path)
}

/// The shell's pull-to-refresh indicator for automation; an empty `phase` means the page has none.
#[napi]
pub fn report_pull_refresh_indicator(appid: String, webtag: String, phase: String, offset: f64) {
    let indicator = (!phase.is_empty())
        .then_some(lingxia_platform::traits::gesture::PullRefreshIndicator { phase, offset });
    lingxia_platform::harmony::set_refresh_indicator(&appid, &webtag, indicator);
}

/// The host's own overlay elements for automation (`[{key,label,role,bounds}]`, window vp).
#[napi]
pub fn report_host_overlays(elements: String) {
    lingxia_platform::harmony::set_host_overlays(&elements);
}

// ============================================================================
// Media preview video player (OH_AVPlayer) NAPI exports
// ============================================================================

/// Creates the preview player for `component_id`; returns its pointer, 0 on failure.
#[napi]
pub fn video_player_create(component_id: String) -> i64 {
    match lingxia_platform::harmony::video_player::create_player(&component_id) {
        Ok(ptr) => ptr,
        Err(e) => {
            log::error!("[Harmony.VideoPlayer] Failed to create player: {}", e);
            0
        }
    }
}

/// Set media source for the video player (URL or file path)
#[napi]
pub fn video_player_set_url(component_id: String, url: String) -> bool {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        match p.set_source(&url) {
            Ok(_) => return true,
            Err(e) => {
                log::error!("[Harmony.VideoPlayer] set_source failed: {:?}", e);
                return false;
            }
        }
    }
    false
}

/// Set video surface from surface ID
#[napi]
pub fn video_player_set_surface(component_id: String, surface_id: String) -> bool {
    match lingxia_platform::harmony::video_player::set_video_surface_from_id(
        &component_id,
        &surface_id,
    ) {
        Ok(_) => true,
        Err(e) => {
            log::error!(
                "[Harmony.VideoPlayer] video_player_set_surface failed: {:?}",
                e
            );
            false
        }
    }
}

/// Prepare the video player
#[napi]
pub fn video_player_prepare(component_id: String) -> bool {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        return p.prepare().is_ok();
    }
    false
}

/// Start playback
#[napi]
pub fn video_player_play(component_id: String) -> bool {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        return p.play().is_ok();
    }
    false
}

/// Pause playback
#[napi]
pub fn video_player_pause(component_id: String) -> bool {
    lingxia_platform::harmony::video_player::pause_player(&component_id).is_ok()
}

/// Seek to position in milliseconds
#[napi]
pub fn video_player_seek(component_id: String, position_ms: f64) -> bool {
    if !position_ms.is_finite() || position_ms < 0.0 {
        log::error!(
            "[Harmony.VideoPlayer] video_player_seek: invalid position_ms={} for component_id={}",
            position_ms,
            component_id
        );
        return false;
    }
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        // PreviousSync lands on the keyframe before the target; Closest misbehaves on some devices.
        let pos_i32 = position_ms.min(i32::MAX as f64) as i32;
        return p
            .seek(
                pos_i32,
                lingxia_platform::harmony::video_player::AVPlayerSeekMode::PreviousSync,
            )
            .is_ok();
    }
    false
}

/// Set volume (0.0 to 1.0)
#[napi]
pub fn video_player_set_volume(component_id: String, volume: f64) -> bool {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        return p.set_volume(volume as f32).is_ok();
    }
    false
}

/// Set looping
#[napi]
pub fn video_player_set_loop(component_id: String, looping: bool) -> bool {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        return p.set_looping(looping).is_ok();
    }
    false
}

/// Get current playback position in milliseconds
#[napi]
pub fn video_player_get_current_time(component_id: String) -> i32 {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
        && let Ok(position) = p.get_current_time()
    {
        return position;
    }
    0
}

/// Get duration in milliseconds
#[napi]
pub fn video_player_get_duration(component_id: String) -> i32 {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(p) = player.lock()
    {
        return p.get_duration().unwrap_or(0).max(0);
    }
    0
}

/// Get video width in pixels
#[napi]
pub fn video_player_get_video_width(component_id: String) -> i32 {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(p) = player.lock()
    {
        return p.get_video_size().map(|(w, _)| w).unwrap_or(0);
    }
    0
}

/// Get video height in pixels
#[napi]
pub fn video_player_get_video_height(component_id: String) -> i32 {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(p) = player.lock()
    {
        return p.get_video_size().map(|(_, h)| h).unwrap_or(0);
    }
    0
}

/// Destroy the video player
#[napi]
pub fn video_player_destroy(component_id: String) -> bool {
    lingxia_platform::harmony::video_player::destroy_player(&component_id).is_ok()
}

/// Notify that app entered foreground
/// Called from LingxiaBaseAbility.onForeground
#[napi]
pub fn on_app_show(lxappid: String) {
    lxapp::notify_host_seen(&lxappid, true);
}

/// Notify that app entered background
/// Called from LingxiaBaseAbility.onBackground
#[napi]
pub fn on_app_hide(lxappid: String) {
    lxapp::notify_host_seen(&lxappid, false);
}

/// Notify that user captured a screenshot
#[napi]
pub fn on_user_capture_screen(lxappid: String) {
    if let Some(lxapp) = lxapp::try_get(&lxappid) {
        let _ = lxapp.appservice_notify(lxapp::AppServiceEvent::OnUserCaptureScreen, None);
    }
}

#[napi]
pub fn get_app_capabilities() -> u32 {
    crate::capabilities::app_capabilities()
}

// `js_name` pins the export to `shouldEnableWebViewDebugging` (capital V) to
// match the harmony SDK glue and the android/apple bindings — napi's default
// camelCasing of `webview` would otherwise emit `shouldEnableWebviewDebugging`,
// which the ArkTS import can't resolve (app crashes at `Lingxia.quickStart`).
#[napi(js_name = "shouldEnableWebViewDebugging")]
pub fn should_enable_webview_debugging() -> bool {
    crate::should_enable_webview_debugging()
}

#[napi(js_name = "isWebViewSupported")]
pub fn is_webview_supported() -> bool {
    cfg!(feature = "webview")
}
