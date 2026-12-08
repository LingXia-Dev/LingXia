#[path = "harmony/gpu_page.rs"]
mod gpu_page;
use lingxia_messaging::invoke_callback;
use lingxia_platform::harmony::camera;
use lingxia_platform::traits::video_player::VideoPlayerCommand;
#[cfg(feature = "webview")]
use lingxia_webview::platform::harmony as webview_harmony;
use lxapp::{
    CloseReason, CreatePageInstanceRequest, LxAppDelegate, LxAppUiEventType, OrientationConfig,
    PageInstanceEvent, PageOrientation, PageOwner, PageTarget, PresentationKind, SceneId,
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
    if !foreground {
        gpu_page::release_overlays();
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

/// A theme role as `#rrggbb`: `appid`'s theme, or the host's for an empty `appid`. Empty when
/// there is no host theme or the role is unknown.
#[napi]
pub fn theme_role(appid: String, role: String, dark: bool) -> String {
    lxapp::theme::theme_role_hex(&appid, &role, dark).unwrap_or_default()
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
#[cfg(feature = "webview")]
#[napi]
pub fn notify_web_view_state(
    web_tag: String,
    native_generation: String,
    url: String,
    title: String,
    can_go_back: bool,
    can_go_forward: bool,
) {
    webview_harmony::notify_webview_state(
        &web_tag,
        &native_generation,
        &url,
        &title,
        can_go_back,
        can_go_forward,
    );
}

/// Register custom schemes (must be called before WebEngine initialization)
#[cfg(feature = "webview")]
#[napi]
pub fn register_custom_schemes() -> bool {
    if let Err(e) = webview_harmony::register_custom_schemes() {
        log::error!("Failed to register custom schemes: {}", e);
        false
    } else {
        true
    }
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

/// Offer a navigation URL from a native (non-managed) Web component to the
/// URL-callback registry. `true` means a channel consumed it and the native
/// side must cancel the navigation.
#[cfg(feature = "webview")]
#[napi]
pub fn url_callback_dispatch(url: String) -> bool {
    lingxia_webview::url_callback::dispatch(&url)
}

#[cfg(feature = "webview")]
#[napi]
pub fn webview_load_error_document(url: String) -> String {
    crate::webview_error::load_error_document(&url)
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
pub fn open_standalone_browser_tab(
    appid: String,
    session_id: i64,
    url: String,
    ephemeral_web_data: bool,
    url_callback: bool,
) -> Option<String> {
    if session_id <= 0 {
        return None;
    }
    crate::browser::open_standalone_for_app(
        &appid,
        session_id as u64,
        &url,
        None,
        ephemeral_web_data,
        url_callback,
    )
    .ok()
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
        }
    })
}

/// Notify that LxApp was opened. Returns the webtag of the page instance the
/// open landed on, empty when the open is rejected.
#[napi]
pub fn on_lxapp_opened(appid: String, path: String, session_id: i64) -> String {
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
    let page_instance_id = lxapp_instance
        .page_instance_id_for_path(&resolved_path)
        .unwrap_or_default();
    page_instance_id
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
pub fn on_lxapp_closed(appid: String, session_id: i64) -> bool {
    if let Some(lxapp) = lxapp::try_get(&appid) {
        if session_id <= 0 {
            log::warn!(
                "on_lxapp_closed called without valid session_id for {}",
                appid
            );
            return false;
        }
        if session_id as u64 != lxapp.session_id() {
            return false;
        }
        lxapp.on_lxapp_closed(session_id as u64);
        return true;
    }
    false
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
        .map(|lxapp| lxapp.on_lxapp_event(ui_event_type, data))
        .unwrap_or(false)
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
    log::info!(
        "[Harmony] Push Link received: {} (trigger: {})",
        url,
        trigger_name
    );
    lingxia_service::applink::deliver(&url)
}

/// Touch-through dev mark text. Empty when the mark stays hidden.
/// `compact` is the phone tab: a session port replaces `DEV`.
#[napi]
pub fn dev_mark(compact: bool) -> String {
    lingxia_host_config::dev_mark(compact).unwrap_or_default()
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

#[cfg(feature = "webview")]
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

#[cfg(feature = "webview")]
#[napi]
pub fn on_webview_controller_created(webtag: String, native_view_token: String) -> bool {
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

#[cfg(feature = "webview")]
#[napi]
pub fn on_webview_controller_destroyed(webtag: String, native_view_token: String) -> bool {
    webview_harmony::webview_controller_destroyed(&webtag, &native_view_token);
    true
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_webview_page_begin(
    webtag: String,
    native_view_token: String,
    page_epoch: String,
    url: String,
) -> bool {
    let Ok(page_epoch) = page_epoch.parse::<u64>() else {
        return false;
    };
    webview_harmony::on_page_begin(&webtag, &native_view_token, page_epoch, &url)
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_webview_document_commit(
    webtag: String,
    native_view_token: String,
    page_epoch: String,
    url: String,
) -> bool {
    let Ok(page_epoch) = page_epoch.parse::<u64>() else {
        return false;
    };
    webview_harmony::on_document_commit(&webtag, &native_view_token, page_epoch, &url)
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_webview_page_end(
    webtag: String,
    native_view_token: String,
    page_epoch: String,
    url: String,
) -> bool {
    let Ok(page_epoch) = page_epoch.parse::<u64>() else {
        return false;
    };
    webview_harmony::on_page_end(&webtag, &native_view_token, page_epoch, &url)
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_webview_render_exited(webtag: String, native_view_token: String) -> bool {
    webview_harmony::on_render_exited(&webtag, &native_view_token)
}

/// ArkTS → Rust callback for `captureScreenshot`.
/// `request_id_str` is passed as a string (not number) so JS numeric precision
/// cannot truncate it.
#[cfg(feature = "webview")]
#[napi]
pub fn on_screenshot_result(request_id_str: String, png_base64: String, error: String) -> bool {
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

#[cfg(feature = "webview")]
#[napi]
pub fn on_navigation_policy(
    webtag: String,
    native_view_token: String,
    url: String,
    has_user_gesture: bool,
    is_main_frame: bool,
) -> bool {
    webview_harmony::check_navigation_policy(
        &webtag,
        &native_view_token,
        &url,
        has_user_gesture,
        is_main_frame,
    )
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_new_window_policy(webtag: String, native_view_token: String, url: String) -> i32 {
    webview_harmony::check_new_window_policy(&webtag, &native_view_token, &url)
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_web_fullscreen_changed(
    webtag: String,
    native_view_token: String,
    fullscreen: bool,
) -> bool {
    webview_harmony::on_web_fullscreen_changed(&webtag, &native_view_token, fullscreen)
}

#[cfg(feature = "webview")]
#[napi]
pub fn check_web_permission_policy(
    webtag: String,
    native_view_token: String,
    origin: String,
) -> bool {
    webview_harmony::check_web_permission_policy(&webtag, &native_view_token, &origin)
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_download_start(
    webtag: String,
    native_view_token: String,
    url: String,
    user_agent: String,
    content_disposition: String,
    mime_type: String,
    content_length: i64,
) -> bool {
    webview_harmony::on_download_start(
        &webtag,
        &native_view_token,
        &url,
        &user_agent,
        &content_disposition,
        &mime_type,
        content_length,
    )
}

#[cfg(feature = "webview")]
#[napi]
pub fn on_load_error(
    webtag: String,
    native_generation: String,
    page_epoch: String,
    url: String,
    error_code: i32,
    description: String,
) -> bool {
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
// Video Player NAPI exports
// ============================================================================

/// Create a native video player instance
/// Returns the player pointer as a BigInt for use with XComponent
#[napi]
pub fn video_player_create(component_id: String, callback_id: i64) -> i64 {
    match lingxia_platform::harmony::video_player::create_player(&component_id, callback_id as u64)
    {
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
    log::info!(
        "[Harmony.VideoPlayer] video_player_set_surface: component_id={}, surface_id={}",
        component_id,
        surface_id
    );
    match lingxia_platform::harmony::video_player::set_video_surface_from_id(
        &component_id,
        &surface_id,
    ) {
        Ok(_) => {
            log::info!("[Harmony.VideoPlayer] video_player_set_surface: success");
            true
        }
        Err(e) => {
            log::error!(
                "[Harmony.VideoPlayer] video_player_set_surface failed: {:?}",
                e
            );
            false
        }
    }
}

/// Store video surface ID without creating or updating AVPlayer (streaming mode)
#[napi]
pub fn video_player_store_surface(component_id: String, surface_id: String) -> bool {
    log::info!(
        "[Harmony.VideoPlayer] video_player_store_surface: component_id={}, surface_id={}",
        component_id,
        surface_id
    );
    lingxia_platform::harmony::video_player::store_surface_id_only(&component_id, &surface_id);
    true
}

/// Clear stored video surface ID (streaming or player teardown)
#[napi]
pub fn video_player_clear_surface(component_id: String) -> bool {
    log::info!(
        "[Harmony.VideoPlayer] video_player_clear_surface: component_id={}",
        component_id
    );
    lingxia_platform::harmony::video_player::clear_surface_id(&component_id);
    true
}

/// Rebind surface and resume playback (used for fullscreen swaps)
#[napi]
pub fn video_player_rebind_surface(
    component_id: String,
    surface_id: String,
    position_ms: i32,
    should_play: bool,
) -> bool {
    log::info!(
        "[Harmony.VideoPlayer] video_player_rebind_surface: component_id={}, surface_id={}, pos={}, play={}",
        component_id,
        surface_id,
        position_ms,
        should_play
    );
    match lingxia_platform::harmony::video_player::rebind_surface_from_id(
        &component_id,
        &surface_id,
        position_ms,
        should_play,
    ) {
        Ok(_) => true,
        Err(e) => {
            log::error!(
                "[Harmony.VideoPlayer] video_player_rebind_surface failed: {:?}",
                e
            );
            false
        }
    }
}

#[napi]
pub fn video_player_rebind_stream_surface(component_id: String, surface_id: String) -> bool {
    log::info!(
        "[Harmony.VideoPlayer] video_player_rebind_stream_surface: component_id={}, surface_id={}",
        component_id,
        surface_id
    );
    lingxia_platform::harmony::video_player::rebind_stream_surface(&component_id, &surface_id)
        .is_ok()
}

/// Prepare the video player
#[napi]
pub fn video_player_prepare(component_id: String) -> bool {
    log::info!(
        "[Harmony.VideoPlayer] video_player_prepare: component_id={}",
        component_id
    );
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
    lingxia_platform::harmony::video_player::dispatch_command(
        &component_id,
        VideoPlayerCommand::Play,
    )
    .is_ok()
}

/// Pause playback
#[napi]
pub fn video_player_pause(component_id: String) -> bool {
    lingxia_platform::harmony::video_player::dispatch_command(
        &component_id,
        VideoPlayerCommand::Pause,
    )
    .is_ok()
}

/// Stop playback
#[napi]
pub fn video_player_stop(component_id: String) -> bool {
    lingxia_platform::harmony::video_player::dispatch_command(
        &component_id,
        VideoPlayerCommand::Stop,
    )
    .is_ok()
}

/// Seek to position in milliseconds
#[napi]
pub fn video_player_seek(component_id: String, position_ms: f64) -> bool {
    // Sanity check: Prevent massive values (e.g. i64::MAX or timestamps) that cause logic layer overflow.
    // Limit seek to ~100 years (valid playback range). 3e12 ms.
    const MAX_SEEK_MS: f64 = 3_000_000_000_000.0;

    // Prevent NaN, Infinite, negative, or massive values
    if !position_ms.is_finite() || !(0.0..=MAX_SEEK_MS).contains(&position_ms) {
        log::error!(
            "[Harmony.VideoPlayer] video_player_seek: invalid/out-of-range position_ms={} for component_id={}",
            position_ms,
            component_id
        );
        return false;
    }

    log::info!(
        "[Harmony.VideoPlayer] video_player_seek: component_id={}, position_ms={}",
        component_id,
        position_ms
    );

    if lingxia_platform::harmony::video_player::has_stream_decoder(&component_id) {
        let position_s = position_ms / 1000.0;

        // Call lxapp layer to perform actual stream seek (via registered callback)
        let seek_result = lingxia_media::playback::seek_stream_session(&component_id, position_s);
        if !seek_result {
            log::warn!(
                "[Harmony.VideoPlayer] video_player_seek: stream seek failed, no callback registered for component_id={}",
                component_id
            );
        }

        // Also dispatch to platform layer for UI sync (emits seeked event)
        let _ = lingxia_platform::harmony::video_player::dispatch_command(
            &component_id,
            VideoPlayerCommand::Seek {
                position: position_s,
            },
        );

        return seek_result;
    }
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        // Use PreviousSync for better compatibility - seeks to nearest keyframe before target
        // Closest mode might have issues on some devices/video formats
        // Clamp to i32 range for AVPlayer
        let pos_i32 = position_ms.clamp(i32::MIN as f64, i32::MAX as f64) as i32;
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
    log::info!(
        "[Harmony.VideoPlayer] video_player_set_volume: component_id={}, volume={}",
        component_id,
        volume
    );
    if lingxia_platform::harmony::video_player::has_stream_decoder(&component_id) {
        return lingxia_platform::harmony::video_player::set_stream_volume(
            &component_id,
            volume as f32,
        )
        .is_ok();
    }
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
    log::info!(
        "[Harmony.VideoPlayer] video_player_set_loop: component_id={}, looping={}",
        component_id,
        looping
    );
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
    {
        return p.set_looping(looping).is_ok();
    }
    false
}

/// Set playback speed
#[napi]
pub fn video_player_set_speed(component_id: String, rate: f64) -> bool {
    lingxia_platform::harmony::video_player::set_speed_from_rate(&component_id, rate).is_ok()
}

/// Get current playback position in milliseconds
#[napi]
pub fn video_player_get_current_time(component_id: String) -> i32 {
    // Try native AVPlayer first (for URL/file playback)
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(mut p) = player.lock()
        && let Ok(position) = p.get_current_time()
    {
        // Return AVPlayer position if valid (>= 0), including 0 which is a valid time
        return position;
    }
    // Fallback to stream decoder position (for stream mode)
    lingxia_platform::harmony::video_player::get_stream_decoder_position_ms(&component_id)
        .unwrap_or(0)
}

/// Get duration in milliseconds
#[napi]
pub fn video_player_get_duration(component_id: String) -> i32 {
    if let Some(player) = lingxia_platform::harmony::video_player::get_player(&component_id)
        && let Ok(p) = player.lock()
    {
        let duration = p.get_duration().unwrap_or(0);
        if duration > 0 {
            return duration;
        }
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
    log::info!(
        "[Harmony.VideoPlayer] video_player_destroy: component_id={}",
        component_id
    );
    let _ = lingxia_platform::harmony::video_player::dispatch_command(
        &component_id,
        VideoPlayerCommand::Stop,
    );
    lingxia_platform::harmony::video_player::destroy_player(&component_id).is_ok()
}

/// Notify that app entered foreground
/// Called from LingxiaBaseAbility.onForeground
#[napi]
pub fn on_app_show(lxappid: String) {
    if let Some(lxapp) = lxapp::try_get(&lxappid) {
        let args = lxapp::AppServiceEventArgs {
            source: lxapp::AppServiceEventSource::Host,
            reason: lxapp::AppServiceEventReason::Foreground,
        }
        .to_json_string();
        let _ = lxapp.appservice_notify(lxapp::AppServiceEvent::OnShow, Some(args));
    }
}

/// Notify that app entered background
/// Called from LingxiaBaseAbility.onBackground
#[napi]
pub fn on_app_hide(lxappid: String) {
    if let Some(lxapp) = lxapp::try_get(&lxappid) {
        let args = lxapp::AppServiceEventArgs {
            source: lxapp::AppServiceEventSource::Host,
            reason: lxapp::AppServiceEventReason::Background,
        }
        .to_json_string();
        let _ = lxapp.appservice_notify(lxapp::AppServiceEvent::OnHide, Some(args));
    }
}

/// Notify that user captured a screenshot
#[napi]
pub fn on_user_capture_screen(lxappid: String) {
    if let Some(lxapp) = lxapp::try_get(&lxappid) {
        let args = lxapp::AppServiceEventArgs {
            source: lxapp::AppServiceEventSource::Host,
            reason: lxapp::AppServiceEventReason::Screenshot,
        }
        .to_json_string();
        let _ = lxapp.appservice_notify(lxapp::AppServiceEvent::OnUserCaptureScreen, Some(args));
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
