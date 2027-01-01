use lingxia_messaging::invoke_callback;
use lxapp::{
    CloseReason, CreatePageInstanceRequest, LxAppDelegate, LxAppStartupOptions, LxAppUiEventType,
    OrientationConfig, PageInstanceEvent, PageInstanceId, PageNamedBy, PageOrientation, PageOwner,
    PageQueryInput, PageTarget, PresentationKind, SceneId,
};
#[cfg(all(target_os = "macos", feature = "browser-runtime"))]
use std::sync::Arc;

#[path = "apple/gpu_page.rs"]
mod gpu_page;

#[swift_bridge::bridge]
mod bridge {
    // LxApp basic information for Swift
    #[swift_bridge(swift_repr = "struct")]
    pub struct LxAppInfo {
        pub app_name: String,
        pub version: String,
        pub release_type: String,
        pub cache_dir: String,
    }

    // What a server's question for a user name and a password says.
    #[swift_bridge(swift_repr = "struct")]
    pub struct LoginQuestion {
        pub title: String,
        pub message: String,
    }

    // NavigationBar state for Swift
    #[swift_bridge(swift_repr = "struct")]
    pub struct NavigationBarState {
        pub background_color: u32,
        pub foreground_color: u32,
        pub divider_color: u32,
        pub text_style: String,
        pub title_text: String,
        pub show_navbar: bool,
        pub show_back_button: bool,
        pub show_home_button: bool,
        /// Desktop hosts put a refresh button in the bar of a page that
        /// sets `pullToRefresh` in its config; mobile pulls instead.
        pub show_refresh_button: bool,
        pub capsule_background_color: u32,
        pub capsule_foreground_color: u32,
        pub capsule_divider_color: u32,
        pub capsule_interaction_color: u32,
    }

    // TabBar state for Swift (without items array)
    #[swift_bridge(swift_repr = "struct")]
    pub struct TabBar {
        pub color: u32,
        pub selected_color: u32,
        pub background_color: u32,
        pub border_style: u32,
        pub position: i32,
        /// 0 = standard, 1 = immersive.
        pub presentation: i32,
        pub dimension: i32,
        pub items_count: i32,
        pub is_visible: bool,
        /// Hidden by an explicit `lx.app.tabBar.update()` visibility patch (not navigation-derived) —
        /// what desktop skins map to group collapse.
        pub is_api_hidden: bool,
        pub selected_index: i32,
        /// First item a compact strip folds into its overflow menu, or -1 when
        /// every item has a slot of its own. Desktop skins list all items and
        /// ignore this.
        pub overflow_start_index: i32,
    }

    // TabBar item for Swift
    #[swift_bridge(swift_repr = "struct")]
    pub struct TabBarItem {
        /// Index in `lxapp.json`, which is what selection, badges and
        /// `switchTab` key on. A host receives only the items it shows, so
        /// this is not its position in that list.
        pub index: i32,
        pub page_path: String,
        pub text: String,
        pub icon_path: String,
        pub selected: bool,
        pub badge: String,
        pub has_red_dot: bool,
    }

    // Push notification trigger types
    pub enum PushTrigger {
        Background,
        Tap,
        Launch,
    }

    // lxapp-scoped UI event types.
    pub enum LxAppUiEventType {
        TabBarClick,
        CapsuleClick,
        NavigationClick,
        BackPress,
        PullDownRefresh,
    }

    // host-app scoped UI events.
    pub enum AppUiEventType {
        /// Panel icon clicked in the host app UI
        PanelIconClick,
        /// "Click to restart" callout clicked: apply the staged host-app update
        UpdateRestartClick,
        /// "Click to install" callout clicked: re-open the host-app update flow
        UpdateInstallClick,
        /// Tray icon left-clicked (delivered to `lx.control.tray.onClick`)
        TrayClick,
        /// Tray menu item clicked; `data` is the item index (delivered to the
        /// item's `onSelect` registered by `lx.control.tray.menu.replace`)
        TrayMenuClick,
        /// Stop pressed on the "an AI assistant is in control" indicator
        ControlSessionStopClick,
    }

    // Artwork for an lxapp: the host product icon first when `product` is
    // set, then `path` (empty for none), then the default mark.
    #[swift_bridge(swift_repr = "struct")]
    pub struct LxAppDisplayIcon {
        pub path: String,
        pub product: bool,
    }

    // Current LxApp info from Rust stack
    #[swift_bridge(swift_repr = "struct")]
    pub struct CurrentLxApp {
        pub appid: String,
        pub path: String,
        pub page_instance_id: String,
        pub session_id: u64,
    }

    #[swift_bridge(swift_repr = "struct")]
    pub struct BrowserStartPageResult {
        pub ok: bool,
        pub appid: String,
        pub session_id: u64,
        pub page_instance_id: String,
        pub icon_path: String,
    }

    #[swift_bridge(swift_repr = "struct")]
    pub struct CreatePageInstanceResult {
        pub ok: bool,
        pub page_instance_id: String,
        pub appid: String,
        pub resolved_path: String,
        pub query: String,
        pub error: String,
    }

    #[swift_bridge(swift_repr = "struct")]
    pub struct PageBindingResult {
        pub page_instance_id: String,
        pub path: String,
        pub webview_ptr: usize,
        /// A GPU page's token for `GpuPages`, or 0.
        pub gpu_token: i64,
    }

    #[swift_bridge(swift_repr = "struct")]
    pub struct ResolvePageTargetResult {
        pub ok: bool,
        pub path: String,
        pub error: String,
    }

    // One terminal frame, addressed by pointer so the render path copies
    // no per-cell data and builds no JSON. The buffers belong to the
    // session and stay valid until the next `terminalSessionFrame` call
    // for it, or until it closes. `cells` is `cellsLen` records of
    // `FrameCell` layout (three `UInt32` colors, a `UInt32` text offset,
    // then four `UInt8`s: text length, attrs, underline style, columns);
    // `text` is the UTF-8 cluster blob those offsets index; `damage` is
    // `damageLen` `(row, startCol, endCol)` `UInt16` triples.
    #[swift_bridge(swift_repr = "struct")]
    pub struct TerminalFrameHandle {
        pub changed: bool,
        pub full_damage: bool,
        pub generation: u64,
        pub image_generation: u64,
        pub cols: u16,
        pub rows: u16,
        pub cells: usize,
        pub cells_len: usize,
        pub text: usize,
        pub text_len: usize,
        pub damage: usize,
        pub damage_len: usize,
        pub default_fg: u32,
        pub default_bg: u32,
        pub cursor_col: u16,
        pub cursor_row: u16,
        pub cursor_visible: bool,
        // 0 block, 1 bar, 2 underline, 3 hollow block.
        pub cursor_style: u8,
        pub cursor_blinking: bool,
        // RGBA, 0 for the theme's.
        pub cursor_color: u32,
        pub application_cursor: bool,
        pub bracketed_paste: bool,
        pub alternate_screen: bool,
        pub scrollbar_total: u64,
        pub scrollbar_offset: u64,
        pub scrollbar_len: u64,
        // Lines that left the top of the scrollback: with the offset, numbers a row for good.
        pub first_line: i64,
        pub exited: bool,
    }

    #[swift_bridge(swift_repr = "struct")]
    pub struct TerminalGpuSpriteInfo {
        /// 0 = miss, 1 = hit (UV & metrics valid), 2 = cached empty glyph.
        pub status: u8,
        pub colored: bool,
        pub u0: f32,
        pub v0: f32,
        pub u1: f32,
        pub v1: f32,
        pub left: f32,
        pub top: f32,
        pub width: f32,
        pub height: f32,
    }

    #[swift_bridge(swift_repr = "struct")]
    pub struct TerminalGpuCaptureView {
        pub ok: bool,
        pub ptr: usize,
        pub len: usize,
        pub width: u32,
        pub height: u32,
    }

    #[swift_bridge(swift_repr = "struct")]
    pub struct LingxiaInitResult {
        pub ok: bool,
        pub home_app_id: String,
        pub error: String,
    }

    extern "Rust" {
        #[swift_bridge(swift_name = "lingxiaInit")]
        fn lingxia_init(data_dir: &str, cache_dir: &str, languages: &str) -> LingxiaInitResult;

        // Dev sessions: pull the home lxapp's dev bundle before `lingxiaInit`, on a
        // background thread; init adopts the outcome. A no-op outside a dev session.
        #[swift_bridge(swift_name = "lingxiaPrepareDevBundles")]
        fn lingxia_prepare_dev_bundles(data_dir: &str, cache_dir: &str, languages: &str);

        #[swift_bridge(swift_name = "launchHomeControlLogic")]
        fn launch_home_control_logic() -> bool;

        #[swift_bridge(swift_name = "openInitialHome")]
        fn open_initial_home(wait_for_open: bool) -> bool;

        #[swift_bridge(swift_name = "productRunCliIfInvoked")]
        fn product_run_cli_if_invoked(data_dir: &str) -> i32;

        #[swift_bridge(swift_name = "ensureHostSurfaceOwner")]
        fn ensure_host_surface_owner() -> String;

        #[swift_bridge(swift_name = "resolveSettingsDestination")]
        fn resolve_settings_destination_for_host() -> bool;

        #[swift_bridge(swift_name = "staticSettingsDestinationJSON")]
        fn static_settings_destination_json() -> String;

        #[swift_bridge(swift_name = "getDisplayLanguage")]
        fn get_display_language() -> String;

        #[swift_bridge(swift_name = "onHostLocaleChanged")]
        fn on_host_locale_changed(languages: &str);

        #[swift_bridge(swift_name = "onHostRegionChanged")]
        fn on_host_region_changed(time_zone: &str, hour_cycle: &str, first_weekday: u8);

        #[swift_bridge(swift_name = "splashMarkLaunchFace")]
        fn splash_mark_launch_face(dark: bool);

        #[swift_bridge(swift_name = "holdLaunchWindow")]
        fn hold_launch_window() -> bool;

        #[swift_bridge(swift_name = "themeRole")]
        fn theme_role(appid: &str, role: &str, dark: bool) -> String;

        #[swift_bridge(swift_name = "floorOf")]
        fn floor_of(appid: &str, shown: &str) -> String;

        #[swift_bridge(swift_name = "roleOf")]
        fn role_of(appid: &str, shown: &str, role: &str) -> String;

        #[swift_bridge(swift_name = "hostGroundStep")]
        fn host_ground_step(ground: &str, step: &str, dark: bool) -> String;

        #[swift_bridge(swift_name = "hostPageEdge")]
        fn host_page_edge(dark: bool) -> String;

        #[swift_bridge(swift_name = "hostGlassSolid")]
        fn host_glass_solid() -> bool;

        #[swift_bridge(swift_name = "hostGroundShare")]
        fn host_ground_share(ground: &str, beneath: &str, dark: bool) -> f64;

        #[swift_bridge(swift_name = "forwardHostLog")]
        fn forward_host_log(
            level: i32,
            category: &str,
            appid: &str,
            path: &str,
            message: &str,
        ) -> bool;

        #[swift_bridge(swift_name = "setLogLevel")]
        fn set_log_level(level: i32);

        #[swift_bridge(swift_name = "hostLogEnabled")]
        fn host_log_enabled(level: i32) -> bool;

        #[swift_bridge(swift_name = "onPageShow")]
        fn on_page_show(appid: &str, path: &str);

        #[swift_bridge(swift_name = "onLxappClosed")]
        fn on_lxapp_closed(appid: &str, session_id: u64) -> bool;

        #[swift_bridge(swift_name = "onDeviceOrientationChanged")]
        fn on_device_orientation_changed(appid: &str, session_id: u64, value: &str) -> bool;

        #[swift_bridge(swift_name = "onHostAppearanceChanged")]
        fn on_host_appearance_changed();

        #[swift_bridge(swift_name = "getLxAppInfo")]
        fn get_lxapp_info(appid: &str) -> LxAppInfo;

        #[swift_bridge(swift_name = "getLxAppDisplayIcon")]
        fn get_lxapp_display_icon(appid: &str) -> LxAppDisplayIcon;

        #[swift_bridge(swift_name = "getLxAppMoreActions")]
        fn get_lxapp_more_actions(appid: &str) -> String;

        #[swift_bridge(swift_name = "getNavigationBarState")]
        fn get_navigation_bar_state(appid: &str, path: &str) -> NavigationBarState;

        #[swift_bridge(swift_name = "getPageOrientation")]
        fn get_page_orientation(appid: &str, path: &str) -> i32;

        #[swift_bridge(swift_name = "getTabBar")]
        fn get_tab_bar(appid: &str) -> Option<TabBar>;
        fn set_simulated_host_class(mobile: bool);
        fn set_pad(pad: bool);

        #[swift_bridge(swift_name = "getTabBarItem")]
        fn get_tab_bar_item(appid: &str, index: i32) -> Option<TabBarItem>;

        // lxapp-scoped event (appid must be a real lxapp id)
        #[swift_bridge(swift_name = "onLxappEvent")]
        fn on_lxapp_event(appid: &str, event_type: LxAppUiEventType, data: &str) -> bool;

        // Host-app scoped UI event (no lxapp context; e.g. panel icon click)
        #[swift_bridge(swift_name = "onAppEvent")]
        fn on_app_event(event_type: AppUiEventType, data: &str) -> bool;

        #[swift_bridge(swift_name = "findWebViewByPageInstanceId")]
        fn find_webview_by_page_instance_id(page_instance_id: &str) -> usize;

        // Wait for a page to have its WebView ready: the instance named, or
        // the app's current page when `page_instance_id` is empty. Returns
        // true when it is ready now; otherwise `LxApp.pageWebViewReady` is
        // called once with `callback_id`, later.
        #[swift_bridge(swift_name = "awaitPageWebView")]
        fn await_page_webview(
            appid: &str,
            session_id: u64,
            page_instance_id: &str,
            callback_id: u64,
        ) -> bool;

        // The full webview tag of a page instance; empty when it is gone.
        #[swift_bridge(swift_name = "pageWebTag")]
        fn page_webtag(page_instance_id: &str) -> String;

        // The page instance a webtag names; empty when it is gone.
        #[swift_bridge(swift_name = "pageBindingForWebTag")]
        fn page_binding_for_webtag(appid: &str, webtag: &str) -> PageBindingResult;

        // The page instance named, or the app's current page when
        // `page_instance_id` is empty.
        #[swift_bridge(swift_name = "pageBinding")]
        fn page_binding(appid: &str, session_id: u64, page_instance_id: &str) -> PageBindingResult;

        #[swift_bridge(swift_name = "browserTabBinding")]
        fn browser_tab_binding(tab_id: &str) -> PageBindingResult;

        #[swift_bridge(swift_name = "resolveLxAppPageTarget")]
        fn resolve_lxapp_page_target(
            appid: &str,
            page: &str,
            query_json: &str,
            main: bool,
        ) -> ResolvePageTargetResult;

        #[swift_bridge(swift_name = "createPageInstance")]
        fn create_page_instance_for_open(
            appid: &str,
            path: &str,
            session_id: u64,
            surface: i32,
            owner_page_instance_id: &str,
            start_only: bool,
            runtime_named: bool,
        ) -> CreatePageInstanceResult;

        #[swift_bridge(swift_name = "isLxappRestartClosing")]
        fn is_lxapp_restart_closing(appid: &str, session_id: u64) -> bool;

        #[swift_bridge(swift_name = "notifyPageInstanceMounted")]
        fn notify_page_instance_mounted(page_instance_id: &str) -> bool;

        #[swift_bridge(swift_name = "notifyPageInstanceVisible")]
        fn notify_page_instance_visible(page_instance_id: &str) -> bool;

        #[swift_bridge(swift_name = "notifyPageInstanceHidden")]
        fn notify_page_instance_hidden(page_instance_id: &str, reason: &str) -> bool;

        #[swift_bridge(swift_name = "disposePageInstance")]
        fn dispose_page_instance(page_instance_id: &str, reason: &str) -> bool;

        #[swift_bridge(swift_name = "onSurfaceClosed")]
        fn on_surface_closed(appid: &str, id: &str, reason: &str) -> bool;

        // Adaptive Surface Layout (new model): report the window's container
        // width so the shared core resolves the sizeClass (with hysteresis);
        // returns true when the sizeClass flipped. And read the resolved
        // LayoutPresentationPlan as a JSON string for the skin to bind.
        #[swift_bridge(swift_name = "setSurfaceWidth")]
        fn set_surface_width(appid: &str, width: f64) -> bool;

        #[swift_bridge(swift_name = "setSurfaceLayoutMetrics")]
        fn set_surface_layout_metrics(appid: &str, width: f64, sidebar_width: f64) -> bool;

        #[swift_bridge(swift_name = "setSurfaceViewport")]
        fn set_surface_viewport(appid: &str, width: f64, height: f64) -> bool;

        #[swift_bridge(swift_name = "surfaceDerivedLayout")]
        fn surface_derived_layout(appid: &str) -> String;

        // §11.2 Phase 1: mirror a host-declared aside into the primary lxapp's
        // surface graph so the core's DerivedLayout reflects host surfaces.
        // Drive the active-main switch through the surface graph: makes this
        // lxapp's main the active main, then commits a `present_layout` carrying
        // the new `activeMainId` for the skin reconciler to attach.
        #[swift_bridge(swift_name = "setActiveMain")]
        fn set_active_main(appid: &str) -> bool;

        #[swift_bridge(swift_name = "replaceHostMains")]
        fn replace_host_mains(appid: &str, registrations_json: &str) -> bool;

        #[swift_bridge(swift_name = "openHostMain")]
        fn open_host_main(appid: &str, registration_json: &str) -> bool;

        #[swift_bridge(swift_name = "surfaceSwitcher")]
        fn surface_switcher(appid: &str) -> String;

        // `rows_json`: the sidebar's main-area rows (`[{id, closable}]`, in
        // order, browser tabs included) the close family counts.
        #[swift_bridge(swift_name = "surfaceMenu")]
        fn surface_menu(appid: &str, surface_id: &str, rows_json: &str) -> String;

        #[swift_bridge(swift_name = "performSurfaceMenuIntent")]
        fn perform_surface_menu_intent(appid: &str, intent_json: &str) -> String;

        #[swift_bridge(swift_name = "setActiveMainSurface")]
        fn set_active_main_surface(appid: &str, surface_id: &str) -> bool;

        #[swift_bridge(swift_name = "setSurfaceAutomaticTitle")]
        fn set_surface_automatic_title(appid: &str, surface_id: &str, title: &str) -> bool;

        #[swift_bridge(swift_name = "renameSurface")]
        fn rename_surface(appid: &str, surface_id: &str, title: &str) -> bool;

        // Focus a surface in the window graph (aside-slot tab switch): the
        // committed plan's slot `activeChild` follows the focus and the skin
        // reconciler swaps the slot's visible child.
        #[swift_bridge(swift_name = "focusSurface")]
        fn focus_surface(appid: &str, surface_id: &str) -> bool;

        // Put a whole aside slot away without closing anything in it. The
        // slot comes back as soon as content is opened or focused in it.
        #[swift_bridge(swift_name = "collapseAsideSlot")]
        fn collapse_aside_slot(appid: &str, kind: &str) -> bool;

        // Keyboard toggle: collapse an occupied slot, restore a collapsed one.
        // Returns 0 when the slot holds nothing, 1 collapsed, 2 restored.
        #[swift_bridge(swift_name = "toggleAsideSlotCollapsed")]
        fn toggle_aside_slot_collapsed(appid: &str, kind: &str) -> i32;

        // Bring a collapsed aside slot back (its edge handle).
        #[swift_bridge(swift_name = "restoreAsideSlot")]
        fn restore_aside_slot(appid: &str, kind: &str) -> bool;

        // Maximize an aside slot over the main area, or restore it. The core
        // owns the state, so later plans keep it; the role never changes.
        #[swift_bridge(swift_name = "setAsideSlotMaximized")]
        fn set_aside_slot_maximized(appid: &str, kind: &str, maximized: bool) -> bool;

        #[swift_bridge(swift_name = "isAsideSlotMaximized")]
        fn is_aside_slot_maximized(appid: &str, kind: &str) -> bool;

        // Runtime sidebar action clicks hand off to the home Logic's registered
        // callback. The callback owns any resulting surface operation.
        #[swift_bridge(swift_name = "shellActivate")]
        fn shell_activate(generation: u64, item_id: &str) -> bool;

        // A shell that appears after the home lxapp declared its chrome asks
        // for the declaration again; declarations are process-local and are
        // otherwise pushed exactly once, when nothing was there to receive it.
        #[swift_bridge(swift_name = "shellReapplyChrome")]
        fn shell_reapply_chrome() -> bool;

        // Open (or focus) an lxapp as a MAIN — the pinned-lxapp tile's click.
        // A live aside of that lxapp is promoted in place.
        #[swift_bridge(swift_name = "shellOpenLxappMain")]
        fn shell_open_lxapp_main(app_id: &str) -> bool;

        // Move a live lxapp aside into the main switcher without restarting
        // it. The committed plan makes it the active main.
        #[swift_bridge(swift_name = "promoteAsideLxappToMain")]
        fn promote_aside_lxapp_to_main(app_id: &str) -> bool;

        // Move a live lxapp main into the aside region at `edge` without
        // restarting it. The committed plan docks it; the reconciler
        // re-hosts its page from the main controller.
        #[swift_bridge(swift_name = "demoteMainLxappToAside")]
        fn demote_main_lxapp_to_aside(app_id: &str, edge: &str) -> bool;

        // Re-home a docked aside browser tab as the active main-browser tab,
        // keeping its tab id and WebView.
        #[swift_bridge(swift_name = "promoteDockedBrowserTab")]
        fn promote_docked_browser_tab(tab_id: &str) -> bool;

        // The menu of a main-area browser tab, keyed by its tab id, in the
        // shared surface menu shape. `rows_json` as for `surfaceMenu`.
        #[swift_bridge(swift_name = "browserTabMenu")]
        fn browser_tab_menu(rows_json: &str, tab_id: &str) -> String;

        // Move a main-area browser tab into the side panel, keeping its
        // WebView. The caller lets go of the tab first. Returns the side
        // panel surface id, empty when refused.
        #[swift_bridge(swift_name = "moveBrowserTabToSidePanel")]
        fn move_browser_tab_to_side_panel(tab_id: &str) -> String;

        #[swift_bridge(swift_name = "shellPins")]
        fn shell_pins() -> String;

        #[swift_bridge(swift_name = "shellSidebarChrome")]
        fn shell_sidebar_chrome() -> String;

        #[swift_bridge(swift_name = "shellSetSidebarChrome")]
        fn shell_set_sidebar_chrome(expanded: bool, expanded_width: f64) -> bool;

        #[swift_bridge(swift_name = "shellWindowFrame")]
        fn shell_window_frame() -> String;

        #[swift_bridge(swift_name = "shellSetWindowFrame")]
        fn shell_set_window_frame(x: f64, y: f64, width: f64, height: f64, maximized: bool)
        -> bool;

        // JSON `{"width","height"}` for a first launch on a work area of
        // the given logical size.
        #[swift_bridge(swift_name = "shellInitialMainWindowSize")]
        fn shell_initial_main_window_size(work_width: f64, work_height: f64) -> String;

        #[swift_bridge(swift_name = "shellIsPinned")]
        fn shell_is_pinned(kind: &str, key: &str) -> bool;

        // 1 = success, -1 = shared eight-Pin limit, 0 = invalid/unavailable.
        #[swift_bridge(swift_name = "shellSetPinned")]
        fn shell_set_pinned(kind: &str, key: &str, pinned: bool) -> i32;

        #[swift_bridge(swift_name = "registerHostAside")]
        fn register_host_aside(appid: &str, surface_id: &str, edge: &str) -> bool;
        #[swift_bridge(swift_name = "registerHostAsideContent")]
        fn register_host_aside_content(
            appid: &str,
            surface_id: &str,
            content_id: &str,
            edge: &str,
        ) -> bool;

        #[swift_bridge(swift_name = "registerHostNativeAsideDeclaration")]
        fn register_host_native_aside_declaration(
            appid: &str,
            surface_id: &str,
            capability: &str,
            edge: &str,
        ) -> bool;

        #[swift_bridge(swift_name = "unregisterHostAside")]
        fn unregister_host_aside(appid: &str, surface_id: &str) -> bool;

        #[swift_bridge(swift_name = "markHostSurfaceHidden")]
        fn mark_host_surface_hidden(appid: &str, surface_id: &str) -> bool;

        #[swift_bridge(swift_name = "openBrowserTab")]
        fn open_browser_tab(appid: &str, session_id: u64, url: &str) -> Option<String>;

        // Opens an ownerless tab in the managed browser group.
        #[swift_bridge(swift_name = "openUnownedBrowserTab")]
        fn open_unowned_browser_tab(url: &str) -> Option<String>;

        // The user's New Tab action. An empty `appid` opens an ownerless tab.
        #[swift_bridge(swift_name = "openUserNewBrowserTab")]
        fn open_user_new_browser_tab(appid: &str, session_id: u64) -> Option<String>;

        // The tab is on its start: the start page shows over it.
        #[swift_bridge(swift_name = "browserTabAtStart")]
        fn browser_tab_at_start(tab_id: &str) -> bool;

        // The address that failed or crashed, while the error page stands for it.
        #[swift_bridge(swift_name = "browserTabFailedUrl")]
        fn browser_tab_failed_url(tab_id: &str) -> Option<String>;

        // Whether the start page over the tab takes focus now; the request is consumed.
        #[swift_bridge(swift_name = "browserTakeStartFocus")]
        fn browser_take_start_focus(tab_id: &str) -> bool;

        // The address field took focus; a start page's later claim is refused.
        #[swift_bridge(swift_name = "browserAddressBarFocused")]
        fn browser_address_bar_focused();

        // A new start page for a browser main; `ok` is false without a GPU entry page.
        #[swift_bridge(swift_name = "createBrowserStartPage")]
        fn create_browser_start_page() -> BrowserStartPageResult;

        // The start page's title in the current language; empty when it is gone.
        #[swift_bridge(swift_name = "browserStartPageTitle")]
        fn browser_start_page_title(appid: &str, page_instance_id: &str) -> String;

        // Whether the start page instance still lives; untitled is still alive.
        #[swift_bridge(swift_name = "browserStartPageAlive")]
        fn browser_start_page_alive(appid: &str, page_instance_id: &str) -> bool;

        #[swift_bridge(swift_name = "configureAppleUserAgentOverride")]
        fn configure_apple_user_agent_override(
            use_default: bool,
            user_agent: &str,
            reload_existing: bool,
        ) -> bool;

        #[swift_bridge(swift_name = "openStandaloneBrowserTab")]
        fn open_standalone_browser_tab(appid: &str, session_id: u64, url: &str) -> Option<String>;

        // Open an API-managed tab in the compact aside browser group.
        #[swift_bridge(swift_name = "openAsideBrowserTab")]
        fn open_aside_browser_tab(appid: &str, session_id: u64, url: &str) -> Option<String>;

        // Whether the tab belongs to the API-managed aside browser group.
        #[swift_bridge(swift_name = "browserTabIsAside")]
        fn browser_tab_is_aside(tab_id: &str) -> bool;

        #[swift_bridge(swift_name = "browserTabIdsJson")]
        fn browser_tab_ids_json() -> String;

        // Whether the core still has the tab, aside and standalone tabs
        // included: a surface hosting a tab closes once the tab is gone.
        #[swift_bridge(swift_name = "browserTabExists")]
        fn browser_tab_exists(tab_id: &str) -> bool;

        #[swift_bridge(swift_name = "browserCurrentTabId")]
        fn browser_current_tab_id() -> String;

        #[swift_bridge(swift_name = "urlSurfacePersonActed")]
        fn url_surface_person_acted(surface_id: &str, by_engine: bool);

        #[swift_bridge(swift_name = "urlSurfaceDialogTitle")]
        fn url_surface_dialog_title(surface_id: &str, frame_url: &str) -> String;

        #[swift_bridge(swift_name = "loginQuestion")]
        fn login_question(scheme: &str, host: &str, port: isize, page: &str) -> LoginQuestion;

        #[swift_bridge(swift_name = "urlSurfaceDialogClosed")]
        fn url_surface_dialog_closed(surface_id: &str);

        #[swift_bridge(swift_name = "urlSurfaceLoads")]
        fn url_surface_loads(
            surface_id: &str,
            url: &str,
            main_frame: bool,
            new_window: bool,
        ) -> bool;

        #[swift_bridge(swift_name = "webviewLoadErrorDocument")]
        fn webview_load_error_document(url: &str) -> String;

        #[swift_bridge(swift_name = "openBrowserTabWithId")]
        fn open_browser_tab_with_id(
            appid: &str,
            session_id: u64,
            url: &str,
            tab_id: &str,
        ) -> Option<String>;

        // A tab a declared browser main holds; it never becomes a main of its own. An empty
        // `tab_key` opens a fresh tab.
        #[swift_bridge(swift_name = "openDeclaredBrowserMainTab")]
        fn open_declared_browser_main_tab(
            appid: &str,
            session_id: u64,
            url: &str,
            tab_key: &str,
        ) -> Option<String>;

        // Native browser chrome only: the authority remains sealed in Rust.
        #[swift_bridge(swift_name = "openBrowserSystemPage")]
        fn open_browser_system_page(page: &str, query_json: &str) -> bool;

        #[swift_bridge(swift_name = "browserTabClose")]
        fn browser_tab_close(tab_id: &str) -> bool;

        // Navigate an existing browser tab to a URL through the browser runtime,
        // which swaps the lxapp start page for a web view as needed.
        #[swift_bridge(swift_name = "browserTabNavigate")]
        fn browser_tab_navigate(tab_id: &str, url: &str) -> bool;

        // The person's Reload.
        #[swift_bridge(swift_name = "browserTabReload")]
        fn browser_tab_reload(tab_id: &str) -> bool;

        // Discard a background tab's WebView to free memory; keeps the entry.
        #[swift_bridge(swift_name = "browserTabDiscard")]
        fn browser_tab_discard(tab_id: &str) -> bool;

        // Recreate a discarded tab's WebView, reload its URL, and activate it.
        #[swift_bridge(swift_name = "browserTabReactivate")]
        fn browser_tab_reactivate(tab_id: &str) -> bool;

        // Sync the Rust-side active tab when switching to an already-live tab.
        #[swift_bridge(swift_name = "browserTabActivate")]
        fn browser_tab_activate(tab_id: &str);

        // Clear Rust-side active state when no browser tab is visible.
        #[swift_bridge(swift_name = "browserTabDeactivate")]
        fn browser_tab_deactivate();

        #[swift_bridge(swift_name = "getBuiltinBrowserAppId")]
        fn get_builtin_browser_app_id() -> String;

        #[swift_bridge(swift_name = "browserTabPathForId")]
        fn browser_tab_path_for_id(tab_id: &str) -> String;

        #[swift_bridge(swift_name = "updateBrowserTabInfo")]
        fn update_browser_tab_info(tab_id: &str, current_url: &str, title: &str) -> bool;

        #[swift_bridge(swift_name = "browserSystemPagesEnabled")]
        fn browser_system_pages_enabled() -> bool;

        #[swift_bridge(swift_name = "browserReopenClosedTab")]
        fn browser_reopen_closed_tab() -> String;

        // Canonical site-match key (Rust owns the normalization rules).
        #[swift_bridge(swift_name = "browserSiteNormalizeUrl")]
        fn browser_site_normalize_url(raw: &str) -> String;

        // Whether `url` is pinned as a site in the sidebar.
        #[swift_bridge(swift_name = "browserSiteIsPinned")]
        fn browser_site_is_pinned(url: &str) -> bool;

        // Pin `url` to the sidebar grid; returns 1 on success, -1 when full, 0 on error.
        #[swift_bridge(swift_name = "browserSitePin")]
        fn browser_site_pin(url: &str, title: &str) -> i32;

        // Unpin `url` from the sidebar grid.
        #[swift_bridge(swift_name = "browserSiteUnpinUrl")]
        fn browser_site_unpin_url(url: &str) -> bool;

        // The address-bar actions of a tab showing `url`, as a JSON array of
        // `{id, icon, label, selected, key}`; `icon` is an absolute SVG path.
        #[swift_bridge(swift_name = "browserAddressBarActions")]
        fn browser_address_bar_actions(tab_id: &str, url: &str) -> String;

        // The user pressed an address-bar action; false when the tab no longer shows it.
        #[swift_bridge(swift_name = "browserPressAddressBarAction")]
        fn browser_press_address_bar_action(tab_id: &str, id: &str, url: &str) -> bool;

        // Absolute path to Rust's cross-platform favicon cache. Empty while a
        // missing entry is being fetched.
        #[swift_bridge(swift_name = "browserSiteFaviconPath")]
        fn browser_site_favicon_path(url: &str) -> String;

        // Store favicon bytes the webview resolved (declared icon link) into
        // the shared cache so pins/tabs/docked browser all show it.
        #[swift_bridge(swift_name = "browserFaviconStore")]
        fn browser_favicon_store(url: &str, bytes: &[u8]) -> bool;

        #[swift_bridge(swift_name = "startBrowserTabDownload")]
        fn start_browser_tab_download(
            tab_id: &str,
            url: &str,
            user_agent: &str,
            suggested_filename: &str,
            source_page_url: &str,
            cookie: &str,
        ) -> bool;

        #[swift_bridge(swift_name = "onApplinkReceived")]
        fn on_applink_received(applink_path: &str) -> i32;

        #[swift_bridge(swift_name = "appLinksConfigured")]
        fn app_links_configured() -> bool;

        #[swift_bridge(swift_name = "onNotificationActivated")]
        fn on_notification_activated(activation_token: &str) -> i32;

        #[swift_bridge(swift_name = "onDesktopBannerOutcome")]
        fn on_desktop_banner_outcome(id: &str, kind: i32, action: &str);

        #[swift_bridge(swift_name = "getCurrentLxApp")]
        fn get_current_lxapp() -> CurrentLxApp;

        #[swift_bridge(swift_name = "getLxAppSessionId")]
        fn get_lxapp_session_id(appid: &str) -> u64;

        #[swift_bridge(swift_name = "syncLxAppHostUI")]
        fn sync_lxapp_host_ui(appid: &str) -> bool;

        #[swift_bridge(swift_name = "onPushlinkReceived")]
        fn on_pushlink_received(url: &str, trigger: PushTrigger) -> i32;

        #[swift_bridge(swift_name = "onPushTokenReceived")]
        fn on_push_token_received(token: &str) -> i32;

        #[swift_bridge(swift_name = "onAudioPcm")]
        fn on_audio_pcm(id: u64, rate: u32, channels: u32, bytes: &[u8]) -> bool;

        #[swift_bridge(swift_name = "onCallback")]
        fn on_callback(id: u64, success: bool, data: &str) -> bool;

        // A native extension module's answer to `NativeExtensions.call`.
        #[swift_bridge(swift_name = "nativeExtensionResolve")]
        fn native_extension_resolve(call_id: u64, json: &str) -> bool;

        #[swift_bridge(swift_name = "nativeExtensionReject")]
        fn native_extension_reject(call_id: u64, code: &str, message: &str) -> bool;

        #[swift_bridge(swift_name = "isPullDownRefreshEnabled")]
        fn is_pull_down_refresh_enabled(appid: &str, path: &str) -> bool;

        #[swift_bridge(swift_name = "resolveLxUri")]
        fn resolve_lx_uri(appid: &str, input: &str) -> Option<String>;

        #[swift_bridge(swift_name = "handleBrowserAddressInput")]
        fn handle_browser_address_input(request_json: &str) -> Option<String>;

        #[swift_bridge(swift_name = "browserUrlIsHidden")]
        fn browser_url_is_hidden(raw: &str) -> bool;

        #[swift_bridge(swift_name = "onAppShow")]
        fn on_app_show(lxappid: &str);

        #[swift_bridge(swift_name = "onAppHide")]
        fn on_app_hide(lxappid: &str);

        #[swift_bridge(swift_name = "onAppFocusChange")]
        fn on_app_focus_change(lxappid: &str, focused: bool);

        #[swift_bridge(swift_name = "onHostForegroundChanged")]
        fn on_host_foreground_changed(foreground: bool, grace_token: u64);

        #[swift_bridge(swift_name = "onUserCaptureScreen")]
        fn on_user_capture_screen(lxappid: &str);

        // Returns a bitmask of enabled SDK capabilities (compile-time constant).
        // Bit 0 (0x1) = browser (tabs, downloads, settings, panels).
        #[swift_bridge(swift_name = "getAppCapabilities")]
        fn get_app_capabilities() -> u32;

        #[swift_bridge(swift_name = "isWebViewSupported")]
        fn is_webview_supported() -> bool;

        #[swift_bridge(swift_name = "shouldEnableWebViewDebugging")]
        fn should_enable_webview_debugging() -> bool;

        // Get panels config as JSON string (returns None if no panels configured)
        #[swift_bridge(swift_name = "getPanelsConfigJson")]
        fn get_panels_config_json() -> Option<String>;

        // Open a lxapp for a panel (triggers download + JS init if needed).
        // panel_id is forwarded so Swift can route the openLxApp callback to the right panel.
        #[swift_bridge(swift_name = "openPanelLxapp")]
        fn open_panel_lxapp(panel_id: &str, appid: &str, path: &str);

        #[swift_bridge(swift_name = "getTerminalBackendStatusJson")]
        fn get_terminal_backend_status_json() -> String;

        #[swift_bridge(swift_name = "terminalSessionCreate")]
        fn terminal_session_create(
            surface: &str,
            cols: u16,
            rows: u16,
            cwd: &str,
            shell: &str,
            restored: u64,
        ) -> u64;

        #[swift_bridge(swift_name = "terminalShells")]
        fn terminal_shells() -> String;

        #[swift_bridge(swift_name = "terminalSessionShell")]
        fn terminal_session_shell(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalRestoreLayout")]
        fn terminal_restore_layout(surface: &str) -> String;

        #[swift_bridge(swift_name = "terminalSetLayout")]
        fn terminal_set_layout(surface: &str, layout: &str);

        #[swift_bridge(swift_name = "terminalSaveLayouts")]
        fn terminal_save_layouts();

        #[swift_bridge(swift_name = "terminalSessionCurrentDirectory")]
        fn terminal_session_current_directory(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalSessionWrite")]
        fn terminal_session_write(id: u64, input: &str) -> bool;

        #[swift_bridge(swift_name = "terminalSessionRequests")]
        fn terminal_session_requests(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalSessionPaste")]
        fn terminal_session_paste(id: u64, text: &str, confirmed: bool) -> u8;

        #[swift_bridge(swift_name = "terminalSessionRead")]
        fn terminal_session_read(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalSessionSnapshot")]
        fn terminal_session_snapshot(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalSessionFrame")]
        fn terminal_session_frame(id: u64, since_generation: u64) -> TerminalFrameHandle;

        #[swift_bridge(swift_name = "terminalSessionTitleState")]
        fn terminal_session_title_state(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalLoadConfig")]
        fn terminal_load_config(system_is_dark: bool) -> String;

        #[swift_bridge(swift_name = "terminalRegisterFonts")]
        fn terminal_register_fonts(fonts_json: &str);

        #[swift_bridge(swift_name = "terminalConfigGeneration")]
        fn terminal_config_generation() -> u64;

        #[swift_bridge(swift_name = "terminalVisualGeneration")]
        fn terminal_visual_generation() -> u64;

        #[swift_bridge(swift_name = "terminalCurrentConfig")]
        fn terminal_current_config() -> String;

        #[swift_bridge(swift_name = "terminalRefreshAppearance")]
        fn terminal_refresh_appearance(system_is_dark: bool);

        #[swift_bridge(swift_name = "terminalAutomationPublishSnapshot")]
        fn terminal_automation_publish_snapshot(surface_id: &str, snapshot_json: &str) -> bool;

        #[swift_bridge(swift_name = "terminalAutomationRemoveWorkspace")]
        fn terminal_automation_remove_workspace(surface_id: &str);

        #[swift_bridge(swift_name = "terminalAutomationTakeCommand")]
        fn terminal_automation_take_command(surface_id: &str) -> String;

        #[swift_bridge(swift_name = "terminalAutomationCompleteCommand")]
        fn terminal_automation_complete_command(id: u64, ok: bool, payload: &str) -> bool;

        #[swift_bridge(swift_name = "terminalConfigDirectory")]
        fn terminal_config_directory() -> String;

        #[swift_bridge(swift_name = "terminalSurfaceChrome")]
        fn terminal_surface_chrome() -> String;

        #[swift_bridge(swift_name = "terminalSessionExited")]
        fn terminal_session_exited(id: u64) -> bool;

        #[swift_bridge(swift_name = "terminalSessionResize")]
        fn terminal_session_resize(id: u64, cols: u16, rows: u16) -> bool;

        #[swift_bridge(swift_name = "terminalSessionResizePixels")]
        fn terminal_session_resize_pixels(
            id: u64,
            cols: u16,
            rows: u16,
            cell_width: u16,
            cell_height: u16,
        ) -> bool;

        #[swift_bridge(swift_name = "terminalSessionImageSnapshot")]
        fn terminal_session_image_snapshot(id: u64, since_generation: u64) -> String;

        #[swift_bridge(swift_name = "terminalSessionSearchCancel")]
        fn terminal_session_search_cancel(id: u64);

        #[swift_bridge(swift_name = "terminalSessionSearch")]
        fn terminal_session_search(
            id: u64,
            query: &str,
            case_sensitive: bool,
            whole_word: bool,
            regex: bool,
        ) -> String;

        #[swift_bridge(swift_name = "terminalHasLinks")]
        fn terminal_has_links() -> bool;

        #[swift_bridge(swift_name = "terminalSessionLinkAt")]
        fn terminal_session_link_at(id: u64, line: i64, col: u16) -> String;

        #[swift_bridge(swift_name = "terminalOpenLink")]
        fn terminal_open_link(target: &str) -> bool;

        #[swift_bridge(swift_name = "terminalSessionScrollToLine")]
        fn terminal_session_scroll_to_line(id: u64, line: i64) -> bool;

        #[swift_bridge(swift_name = "terminalSessionToggleCopyMode")]
        fn terminal_session_toggle_copy_mode(id: u64) -> Vec<i64>;

        #[swift_bridge(swift_name = "terminalSessionCopyModeKey")]
        fn terminal_session_copy_mode_key(id: u64, vk: u32, typed: &str, ctrl: bool) -> Vec<i64>;

        #[swift_bridge(swift_name = "terminalSessionEndCopyMode")]
        fn terminal_session_end_copy_mode(id: u64);

        #[swift_bridge(swift_name = "terminalSessionReadsPassword")]
        fn terminal_session_reads_password(id: u64) -> bool;

        #[swift_bridge(swift_name = "terminalSessionMarks")]
        fn terminal_session_marks(id: u64) -> Vec<u64>;

        #[swift_bridge(swift_name = "terminalSessionTextInBlock")]
        fn terminal_session_text_in_block(
            id: u64,
            start_line: i64,
            start_col: u16,
            end_line: i64,
            end_col: u16,
        ) -> String;

        #[swift_bridge(swift_name = "terminalSessionTextInRange")]
        fn terminal_session_text_in_range(
            id: u64,
            start_line: i64,
            start_col: u16,
            end_line: i64,
            end_col: u16,
        ) -> String;

        #[swift_bridge(swift_name = "terminalSessionMouse")]
        fn terminal_session_mouse(
            id: u64,
            action: u8,
            button: u8,
            col: u16,
            row: u16,
            shift: bool,
            alt: bool,
            ctrl: bool,
        ) -> bool;

        #[swift_bridge(swift_name = "terminalSessionKey")]
        fn terminal_session_key(
            id: u64,
            vk: u32,
            character: u32,
            base: u32,
            us: u32,
            shift: bool,
            alt: bool,
            ctrl: bool,
            command: bool,
            kind: u8,
        ) -> bool;

        #[swift_bridge(swift_name = "terminalSessionKeyboardFlags")]
        fn terminal_session_keyboard_flags(id: u64) -> u8;

        #[swift_bridge(swift_name = "terminalSessionRunningProgram")]
        fn terminal_session_running_program(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalSessionUnitAt")]
        fn terminal_session_unit_at(id: u64, line: i64, col: u16, whole_line: bool) -> Vec<i64>;

        #[swift_bridge(swift_name = "terminalCursorBlink")]
        fn terminal_cursor_blink(since_ms: u64) -> i64;

        #[swift_bridge(swift_name = "terminalQuotedPath")]
        fn terminal_quoted_path(path: &str) -> String;

        #[swift_bridge(swift_name = "terminalSessionPerform")]
        fn terminal_session_perform(id: u64, action: &str) -> bool;

        #[swift_bridge(swift_name = "terminalActionRepeats")]
        fn terminal_action_repeats(action: &str) -> bool;

        #[swift_bridge(swift_name = "terminalShortcutKeys")]
        fn terminal_shortcut_keys(action: &str) -> String;

        #[swift_bridge(swift_name = "terminalSessionCommandOutput")]
        fn terminal_session_command_output(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalSessionTextView")]
        fn terminal_session_text_view(id: u64) -> String;

        #[swift_bridge(swift_name = "terminalShortcut")]
        fn terminal_shortcut(
            vk: u32,
            base: &str,
            shift: bool,
            alt: bool,
            ctrl: bool,
            command: bool,
        ) -> String;

        #[swift_bridge(swift_name = "terminalSessionWatchOutput")]
        fn terminal_session_watch_output(id: u64);

        #[swift_bridge(swift_name = "terminalSessionScroll")]
        fn terminal_session_scroll(
            id: u64,
            delta_rows: i32,
            delta_columns: i32,
            modifiers: u8,
            col: u16,
            row: u16,
            allow_application_input: bool,
        ) -> bool;

        #[swift_bridge(swift_name = "terminalSessionSetFocused")]
        fn terminal_session_set_focused(id: u64, focused: bool);

        #[swift_bridge(swift_name = "terminalSessionClose")]
        fn terminal_session_close(id: u64);

        #[swift_bridge(swift_name = "terminalGpuCreateHeadless")]
        fn terminal_gpu_create_headless() -> u64;

        #[swift_bridge(swift_name = "terminalGpuCreateMetal")]
        fn terminal_gpu_create_metal(layer_ptr: usize, width: u32, height: u32) -> u64;

        #[swift_bridge(swift_name = "terminalGpuDestroy")]
        fn terminal_gpu_destroy(handle: u64);

        #[swift_bridge(swift_name = "terminalGpuResize")]
        fn terminal_gpu_resize(handle: u64, width: u32, height: u32) -> bool;

        #[swift_bridge(swift_name = "terminalGpuPrepareFrame")]
        fn terminal_gpu_prepare_frame(handle: u64) -> bool;

        #[swift_bridge(swift_name = "terminalGpuResetAtlas")]
        fn terminal_gpu_reset_atlas(handle: u64);

        #[swift_bridge(swift_name = "terminalGpuSolidUV")]
        fn terminal_gpu_solid_uv(handle: u64) -> TerminalGpuSpriteInfo;

        #[swift_bridge(swift_name = "terminalGpuLookupGlyph")]
        fn terminal_gpu_lookup_glyph(
            handle: u64,
            font_hash: u64,
            glyph: u16,
        ) -> TerminalGpuSpriteInfo;

        #[swift_bridge(swift_name = "terminalGpuInsertGlyph")]
        fn terminal_gpu_insert_glyph(
            handle: u64,
            font_hash: u64,
            glyph: u16,
            width: u32,
            height: u32,
            left: i32,
            top: i32,
            colored: bool,
            pixels: &[u8],
        ) -> TerminalGpuSpriteInfo;

        #[swift_bridge(swift_name = "terminalGpuSpriteHandles")]
        fn terminal_gpu_sprite_handles(scalar: u32) -> bool;

        #[swift_bridge(swift_name = "terminalGpuSprite")]
        fn terminal_gpu_sprite(
            handle: u64,
            scalar: u32,
            columns: u8,
            cell_width: f32,
            line_height: f32,
            baseline: f32,
        ) -> TerminalGpuSpriteInfo;

        #[swift_bridge(swift_name = "terminalGpuUploadTexture")]
        fn terminal_gpu_upload_texture(
            handle: u64,
            width: u32,
            height: u32,
            pixels: &[u8],
            srgb: bool,
        ) -> u64;

        #[swift_bridge(swift_name = "terminalGpuRemoveTexture")]
        fn terminal_gpu_remove_texture(handle: u64, texture_id: u64);

        #[swift_bridge(swift_name = "terminalGpuPresent")]
        fn terminal_gpu_present(
            handle: u64,
            clear_rgb: u32,
            quads_ptr: usize,
            quads_len: usize,
            batches_ptr: usize,
            batches_len: usize,
        ) -> bool;

        #[swift_bridge(swift_name = "terminalGpuCaptureBGRA")]
        fn terminal_gpu_capture_bgra(
            handle: u64,
            width: u32,
            height: u32,
            clear_rgb: u32,
            quads_ptr: usize,
            quads_len: usize,
            batches_ptr: usize,
            batches_len: usize,
        ) -> TerminalGpuCaptureView;
    }

    extern "Swift" {
        #[swift_bridge(swift_name = "LxApp.presentInternalBrowserTab")]
        fn present_internal_browser_tab(tab_id: &str) -> bool;

        #[swift_bridge(swift_name = "LxApp.prepareInternalBrowserTabForInput")]
        fn prepare_internal_browser_tab_for_input(tab_id: &str) -> bool;

        // Site pins or cached site favicons changed — chrome refreshes its sidebar.
        #[swift_bridge(swift_name = "LxApp.browserSitePinsChanged")]
        fn browser_site_pins_changed();

        // The browser lxapp changed a tab's address-bar actions.
        #[swift_bridge(swift_name = "LxApp.browserAddressBarActionsChanged")]
        fn browser_address_bar_actions_changed();

        // Browser core changed outside the shell (for example lxdev closed a
        // tab). Reconcile native chrome with the authoritative tab registry.
        #[swift_bridge(swift_name = "LxApp.browserTabsChanged")]
        fn browser_tabs_changed();

        // A watched terminal session has output to read. Called on the thread that reads its PTY.
        #[swift_bridge(swift_name = "LxApp.terminalOutputReady")]
        fn terminal_output_ready(session: u64);

        // Display language changed — host-owned native chrome re-localizes.
        #[swift_bridge(swift_name = "LxApp.displayLanguageChanged")]
        fn display_language_changed();

        // A registry refresh landed — rows showing an lxapp's name or icon
        // repaint. Refreshes are asynchronous, so the paint that asked for one
        // is long finished by the time the answer arrives.
        #[swift_bridge(swift_name = "LxApp.lxappRegistryChanged")]
        fn lxapp_registry_changed();

        #[swift_bridge(swift_name = "LxApp.initialHomeFailed")]
        fn initial_home_failed();

        // The page an `awaitPageWebView` call waits for has its WebView
        // (`ready`), or never will (failed, or no longer there).
        #[swift_bridge(swift_name = "LxApp.pageWebViewReady")]
        fn page_webview_ready(callback_id: u64, ready: bool);

        // Every `watch_foreground` callback for the transition that took this
        // background task has returned; Swift ends it.
        #[swift_bridge(swift_name = "LxApp.endBackgroundGrace")]
        fn end_background_grace(token: u64);
    }
}

#[cfg(all(target_os = "macos", feature = "browser-shell"))]
struct AppleBrowserNativeInputHost;

#[cfg(all(target_os = "macos", feature = "browser-shell"))]
impl lingxia_browser::BrowserNativeInputHost for AppleBrowserNativeInputHost {
    fn prepare_for_input(&self, tab_id: &str) -> Result<(), String> {
        if self::bridge::prepare_internal_browser_tab_for_input(tab_id) {
            Ok(())
        } else {
            Err(format!("failed to prepare browser tab for input: {tab_id}"))
        }
    }
}

#[cfg(all(target_os = "macos", feature = "browser-shell"))]
fn install_browser_native_input_host() {
    let _ = lingxia_browser::register_native_input_host(Arc::new(AppleBrowserNativeInputHost));
    // Sidebar site pins & favicon live-refresh: any mutation notifies the Swift shell.
    lingxia_shell::add_pins_change_listener(Arc::new(|| {
        self::bridge::browser_site_pins_changed();
    }));
    lingxia_browser_shell::set_site_favicon_change_listener(Box::new(|| {
        self::bridge::browser_site_pins_changed();
    }));
    lingxia_browser::set_tabs_changed_handler(Arc::new(|| {
        self::bridge::browser_tabs_changed();
    }));
    lingxia_browser_shell::set_address_actions_change_listener(Box::new(|| {
        self::bridge::browser_address_bar_actions_changed();
    }));
}

#[cfg(not(all(target_os = "macos", feature = "browser-shell")))]
fn install_browser_native_input_host() {}

#[cfg(all(target_os = "macos", feature = "browser-runtime"))]
fn install_browser_present_handler() {
    lingxia_browser::set_tab_present_handler(Arc::new(|tab_id| {
        let _ = self::bridge::present_internal_browser_tab(tab_id);
    }));
}

#[cfg(not(all(target_os = "macos", feature = "browser-runtime")))]
fn install_browser_present_handler() {}

/// Run the product's command line and return its exit code, or `-1` to carry
/// on and become the app.
///
/// Called before AppKit and before [`lingxia_init`]: initialization opens the
/// app's databases, and a command must not collide with an instance already
/// running. Negative is "not a command" rather than an `Option` because the
/// bridge is plain integers.
fn product_run_cli_if_invoked(data_dir: &str) -> i32 {
    #[cfg(feature = "product-cli")]
    {
        if let Some(code) = crate::product_cli::run_if_invoked_in(std::path::Path::new(data_dir)) {
            return code;
        }
    }
    #[cfg(not(feature = "product-cli"))]
    let _ = data_dir;
    -1
}

/// Pull the home lxapp's dev bundle ahead of [`lingxia_init`], off the main thread.
pub fn lingxia_prepare_dev_bundles(data_dir: &str, cache_dir: &str, languages: &str) {
    #[cfg(feature = "devtool")]
    {
        crate::logging::init();
        match lingxia_platform::os::Platform::new(
            data_dir.to_string(),
            cache_dir.to_string(),
            languages.to_string(),
        ) {
            Ok(platform) => crate::devtool::prepare_dev_bundles(platform),
            Err(e) => log::warn!("Dev bundle pull skipped: {e}"),
        }
    }
    #[cfg(not(feature = "devtool"))]
    let _ = (data_dir, cache_dir, languages);
}

/// Initialize the Lingxia SDK for iOS/macOS
/// `languages` is `Locale.preferredLanguages`, `,`-joined.
pub fn lingxia_init(data_dir: &str, cache_dir: &str, languages: &str) -> bridge::LingxiaInitResult {
    crate::logging::init();
    install_browser_native_input_host();
    install_browser_present_handler();
    lingxia_view_apple::lingxia_view::renderer::sentinel::install_for_faults(std::path::Path::new(
        data_dir,
    ));
    gpu_page::install(data_dir);
    #[cfg(feature = "standard")]
    gpu_page::install_overlays();
    lxapp::add_display_language_effective_listener(Box::new(|_| {
        self::bridge::display_language_changed();
    }));
    lxapp::set_lxapp_registry_change_listener(Box::new(|_appids| {
        self::bridge::lxapp_registry_changed();
    }));

    log::info!(
        "Initializing Lingxia SDK with data_dir: {}, cache_dir: {}",
        data_dir,
        cache_dir
    );

    let platform = match lingxia_platform::os::Platform::new(
        data_dir.to_string(),
        cache_dir.to_string(),
        languages.to_string(),
    ) {
        Ok(platform) => platform,
        Err(e) => {
            log::error!("Failed to create Platform: {}", e);
            return bridge::LingxiaInitResult {
                ok: false,
                home_app_id: String::new(),
                error: e.to_string(),
            };
        }
    };

    match crate::init_with_platform(platform) {
        Ok(info) => bridge::LingxiaInitResult {
            ok: true,
            home_app_id: info.into_lxapp_id().unwrap_or_default(),
            error: String::new(),
        },
        Err(error) => bridge::LingxiaInitResult {
            ok: false,
            home_app_id: String::new(),
            error: error.to_string(),
        },
    }
}

/// Return the effective display language selected by the runtime.
pub fn get_display_language() -> String {
    crate::app::display_language().to_string()
}

/// Refresh the system input after Foundation reports a locale change; `languages` is
/// `Locale.preferredLanguages`, `,`-joined.
pub fn on_host_locale_changed(languages: &str) {
    let list = lingxia_platform::traits::app_runtime::split_languages(languages);
    if let Err(error) = lxapp::refresh_display_language_system(&list) {
        log::warn!("Ignoring invalid Apple host languages '{languages}': {error}");
    }
}

/// Refresh process-wide host region settings (`timeZone`, `hourCycle`, `firstWeekday`).
pub fn on_host_region_changed(time_zone: &str, hour_cycle: &str, first_weekday: u8) {
    lxapp::update_device_region(
        Some(time_zone),
        Some(hour_cycle),
        lxapp::weekday_from_sunday_first(i32::from(first_weekday)),
    );
    gpu_page::broadcast_time_changed();
}

/// Resolve the bootstrap-sealed Settings destination against current runtime
/// registries for a native host entry click.
pub(crate) fn resolve_settings_destination_for_host() -> bool {
    present_settings_destination_resolution(
        crate::settings_destination::resolve_settings_destination(),
    )
}

/// Read the merged startup descriptor for native chrome without resolving it.
pub(crate) fn static_settings_destination_json() -> String {
    serde_json::to_string(&crate::static_settings_destination())
        .expect("static Settings descriptor is JSON data")
}

/// Every resolved destination is already open; only a failure needs reporting.
fn present_settings_destination_resolution(
    result: Result<crate::SettingsDestinationResolution, crate::SettingsDestinationResolveError>,
) -> bool {
    match result {
        Ok(_) => true,
        Err(error) => {
            log::error!("failed to resolve static Settings destination: {error}");
            false
        }
    }
}

/// The launch face is on screen, in this appearance — the one the OS frame
/// resolved. Runs before runtime initialization on iOS.
pub fn splash_mark_launch_face(dark: bool) {
    crate::splash::mark_launch_face(dark)
}

/// Whether the first window stays out of sight for a cover a provider is about to open. Asked on
/// macOS with the runtime up, before the window shows.
pub fn hold_launch_window() -> bool {
    lxapp::hold_launch_window()
}

/// A theme role as `#rrggbb` or `#rrggbbaa`: `appid`'s theme, or the host's for an empty `appid`.
/// Empty when there is no host theme (the shell keeps native colours) or the role is unknown.
pub fn theme_role(appid: &str, role: &str, dark: bool) -> String {
    lxapp::theme::theme_role(appid, role, dark)
        .map(lingxia_theme::Rgba::hex)
        .unwrap_or_default()
}

/// What lies under a page (`shown` is its instance id or webtag, empty for the page the lxapp
/// shows) or a float (its surface id), as `#rrggbb`; empty once it is gone.
pub fn floor_of(appid: &str, shown: &str) -> String {
    lxapp::theme::floor_of(appid, shown)
        .map(lingxia_theme::Rgba::hex)
        .unwrap_or_default()
}

/// A role in the theme and look of what [`floor_of`] answers for, as `#rrggbb` or `#rrggbbaa`.
pub fn role_of(appid: &str, shown: &str, role: &str) -> String {
    lxapp::theme::role_of(appid, shown, role)
        .map(lingxia_theme::Rgba::hex)
        .unwrap_or_default()
}

/// `hovered`, `pressed`, `selected` or `line` as the host's theme draws it on `ground`, as
/// `#rrggbb`. Empty when there is no host theme.
pub fn host_ground_step(ground: &str, step: &str, dark: bool) -> String {
    let Some(steps) = lingxia_theme::Role::from_name(ground)
        .and_then(|ground| lxapp::theme::host_ground(ground, dark))
    else {
        return String::new();
    };
    match step {
        "hovered" => steps.hovered,
        "pressed" => steps.pressed,
        "selected" => steps.selected,
        "line" => steps.line,
        _ => return String::new(),
    }
    .hex()
}

/// The hairline round the page card as `#rrggbb` or `#rrggbbaa`, `none` where the shell needs
/// none. Empty when there is no host theme.
pub fn host_page_edge(dark: bool) -> String {
    match lxapp::theme::host_page_edge(dark) {
        Some(edge) if edge.0[3] == 0 => "none".into(),
        Some(edge) => edge.hex(),
        None => String::new(),
    }
}

/// See [`lxapp::theme::host_glass_solid`].
pub fn host_glass_solid() -> bool {
    lxapp::theme::host_glass_solid()
}

/// See [`lxapp::theme::host_ground_share`]; `beneath` is `#rrggbb`. The least share when there is
/// no host theme.
pub fn host_ground_share(ground: &str, beneath: &str, dark: bool) -> f64 {
    lingxia_theme::Role::from_name(ground)
        .zip(lingxia_theme::Rgba::parse(beneath))
        .and_then(|(ground, beneath)| lxapp::theme::host_ground_share(ground, beneath, dark))
        .unwrap_or(lingxia_theme::LEAST_SHARE)
}

pub fn forward_host_log(
    level: i32,
    category: &str,
    appid: &str,
    path: &str,
    message: &str,
) -> bool {
    crate::logging::forward_host_log(level, category, appid, path, message)
}

/// Set the runtime log threshold (0=verbose … 4=error). See
/// [`crate::logging::set_log_level`].
pub fn set_log_level(level: i32) {
    crate::logging::set_log_level(level);
}

/// Whether a host log at `level` would be recorded. See
/// [`crate::logging::host_log_enabled`].
pub fn host_log_enabled(level: i32) -> bool {
    crate::logging::host_log_enabled(level)
}

/// Notify that a page is being shown
pub fn on_page_show(appid: &str, path: &str) {
    if let Some(lxapp) = lxapp::try_get(appid) {
        lxapp.on_page_show(path.to_string());
    }
}

pub fn resolve_lx_uri(appid: &str, input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }

    let lxapp = lxapp::try_get(appid)?;

    if let Some(path) = trimmed.strip_prefix("file://") {
        let resolved = lxapp.resolve_accessible_path(path).ok()?;
        return Some(format!("file://{}", resolved.to_string_lossy()));
    }

    let resolved = lxapp.resolve_accessible_path(trimmed).ok()?;
    Some(format!("file://{}", resolved.to_string_lossy()))
}

pub fn handle_browser_address_input(request_json: &str) -> Option<String> {
    crate::browser::resolve_input_json(request_json)
}

pub fn browser_url_is_hidden(raw: &str) -> bool {
    crate::browser::should_hide_url(raw)
}

/// Catch panics at FFI boundary and return a default value on failure.
macro_rules! ffi_catch_unwind {
    ($name:expr, $default:expr, $body:expr) => {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe($body)) {
            Ok(v) => v,
            Err(_) => {
                log::error!("panic in {}", $name);
                $default
            }
        }
    };
}

pub(crate) fn open_initial_home(wait_for_open: bool) -> bool {
    ffi_catch_unwind!("open_initial_home", false, || {
        crate::bootstrap::open_initial_home(wait_for_open)
    })
}

// Rust test binaries have no Swift side to tell.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn initial_home_failed() {
    bridge::initial_home_failed();
}

pub fn launch_home_control_logic() -> bool {
    ffi_catch_unwind!("launch_home_control_logic", false, || {
        match crate::app::launch_home_control_logic() {
            Ok(()) => true,
            Err(error) => {
                log::error!("Failed to launch home control Logic: {error}");
                false
            }
        }
    })
}

pub fn ensure_host_surface_owner() -> String {
    ffi_catch_unwind!("ensure_host_surface_owner", String::new(), || {
        match lxapp::ensure_host_surface_owner() {
            Ok(owner) => owner.appid.clone(),
            Err(error) => {
                log::error!("Failed to initialize host surface owner: {error}");
                String::new()
            }
        }
    })
}

/// Notify that LxApp was closed
pub fn on_lxapp_closed(appid: &str, session_id: u64) -> bool {
    ffi_catch_unwind!("on_lxapp_closed", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            if session_id == 0 || session_id != lxapp.session_id() {
                return false;
            }
            lxapp.on_lxapp_closed(session_id);
            return true;
        }
        false
    })
}

/// Notify device orientation changes from host platform.
pub fn on_device_orientation_changed(appid: &str, session_id: u64, value: &str) -> bool {
    let Some(lxapp) = lxapp::try_get(appid) else {
        return false;
    };

    if session_id == 0 || session_id != lxapp.session_id() {
        return false;
    }

    let normalized = match value {
        "portrait" => "portrait",
        "landscape" => "landscape",
        _ => return false,
    };

    let payload = format!(r#"{{"value":"{}"}}"#, normalized);
    lxapp::publish_app_event(appid, "DeviceOrientationChange", Some(payload))
}

pub fn on_host_appearance_changed() {
    lxapp::refresh_auto_appearances();
    #[cfg(feature = "terminal-runtime")]
    crate::terminal::refresh_appearance_for_app(lxapp::host_appearance_dark());
}

/// Handle lxapp-scoped UI events from Swift. `appid` must be a real lxapp id.
pub fn on_lxapp_event(appid: &str, event_type: self::bridge::LxAppUiEventType, data: &str) -> bool {
    let ui_event_type = match event_type {
        self::bridge::LxAppUiEventType::TabBarClick => LxAppUiEventType::TabBarClick,
        self::bridge::LxAppUiEventType::CapsuleClick => LxAppUiEventType::CapsuleClick,
        self::bridge::LxAppUiEventType::NavigationClick => LxAppUiEventType::NavigationClick,
        self::bridge::LxAppUiEventType::BackPress => LxAppUiEventType::BackPress,
        self::bridge::LxAppUiEventType::PullDownRefresh => LxAppUiEventType::PullDownRefresh,
    };

    lxapp::try_get(appid)
        .map(|lxapp| lxapp.on_lxapp_event(ui_event_type, data.to_string()))
        .unwrap_or(false)
}

/// Handle host-app scoped UI events from Swift (no lxapp context).
pub fn on_app_event(event_type: self::bridge::AppUiEventType, data: &str) -> bool {
    match event_type {
        self::bridge::AppUiEventType::PanelIconClick => {
            // data = panelId; look up config and ask Rust to load the lxapp if needed
            if let Some((app_id, path)) = crate::browser::panel_item_for_id(data) {
                crate::browser::open_panel_lxapp(data, &app_id, &path);
                true
            } else {
                false
            }
        }
        self::bridge::AppUiEventType::UpdateRestartClick => {
            // The sidebar "ready to update" callout was clicked: swap the
            // staged bundle and quit so it relaunches into the new version.
            lingxia_platform::apply_staged_macos_update()
        }
        self::bridge::AppUiEventType::ControlSessionStopClick => {
            lingxia_platform::request_control_session_stop()
        }
        self::bridge::AppUiEventType::UpdateInstallClick => {
            // The "update available" reminder was clicked: re-run the update
            // flow, which re-presents the card and downloads on confirm.
            crate::task::spawn(async {
                let _ = crate::update::host_app::check().await;
            });
            true
        }
        self::bridge::AppUiEventType::TrayClick => {
            // `data` is the tray-owning lxapp id. Deliver `lx.control.tray.onClick` only to
            // that app, not every loaded lxapp.
            if !data.is_empty() {
                lxapp::publish_app_event(data, "lx.host.tray.click", None);
            }
            true
        }
        self::bridge::AppUiEventType::TrayMenuClick => {
            // `data` is "<appid>:<index>" — deliver to the owning app's handler that
            // `lx.control.tray.menu.replace` registered for that index (split on the last ':' so
            // an appid containing ':' is tolerated).
            if let Some((appid, index)) = data.rsplit_once(':')
                && !appid.is_empty()
            {
                let event = format!("lx.host.tray.menu:{index}");
                lxapp::publish_app_event(appid, &event, None);
            }
            true
        }
    }
}

pub fn open_browser_tab(appid: &str, session_id: u64, url: &str) -> Option<String> {
    ffi_catch_unwind!("open_browser_tab", None, || {
        match crate::browser::open_for_app(appid, session_id, url, None) {
            Ok(tab_id) => Some(tab_id),
            Err(e) => {
                log::error!("open_browser_tab failed: {}", e);
                None
            }
        }
    })
}

pub fn open_unowned_browser_tab(url: &str) -> Option<String> {
    ffi_catch_unwind!("open_unowned_browser_tab", None, || {
        match crate::browser::open(url, None) {
            Ok(tab_id) => Some(tab_id),
            Err(error) => {
                log::error!("open_unowned_browser_tab failed: {error}");
                None
            }
        }
    })
}

pub fn open_user_new_browser_tab(appid: &str, session_id: u64) -> Option<String> {
    ffi_catch_unwind!("open_user_new_browser_tab", None, || {
        let owner = (!appid.is_empty()).then_some((appid, session_id));
        match crate::browser::open_user_new_tab(owner) {
            Ok(tab_id) => Some(tab_id),
            Err(error) => {
                log::error!("open_user_new_browser_tab failed: {error}");
                None
            }
        }
    })
}

pub fn browser_tab_at_start(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_tab_at_start", false, || {
        crate::browser::tab_at_start(tab_id)
    })
}

pub fn browser_tab_failed_url(tab_id: &str) -> Option<String> {
    ffi_catch_unwind!("browser_tab_failed_url", None, || {
        crate::browser::tab_failed_url(tab_id)
    })
}

pub fn browser_take_start_focus(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_take_start_focus", false, || {
        crate::browser::take_start_focus(tab_id)
    })
}

pub fn create_browser_start_page() -> self::bridge::BrowserStartPageResult {
    let none = || self::bridge::BrowserStartPageResult {
        ok: false,
        appid: String::new(),
        session_id: 0,
        page_instance_id: String::new(),
        icon_path: String::new(),
    };
    ffi_catch_unwind!("create_browser_start_page", none(), || {
        match crate::browser::create_start_page() {
            Ok(Some(page)) => self::bridge::BrowserStartPageResult {
                ok: true,
                appid: page.appid,
                session_id: page.session_id,
                page_instance_id: page.page_instance_id,
                icon_path: page.icon_path,
            },
            Ok(None) => none(),
            Err(error) => {
                log::error!("create_browser_start_page failed: {error}");
                none()
            }
        }
    })
}

pub fn browser_start_page_title(appid: &str, page_instance_id: &str) -> String {
    ffi_catch_unwind!("browser_start_page_title", String::new(), || {
        crate::browser::start_page_title(appid, page_instance_id).unwrap_or_default()
    })
}

pub fn browser_start_page_alive(appid: &str, page_instance_id: &str) -> bool {
    ffi_catch_unwind!("browser_start_page_alive", false, || {
        crate::browser::start_page_alive(appid, page_instance_id)
    })
}

pub fn browser_address_bar_focused() {
    ffi_catch_unwind!("browser_address_bar_focused", (), || {
        crate::browser::address_bar_focused()
    })
}

pub fn configure_apple_user_agent_override(
    use_default: bool,
    user_agent: &str,
    reload_existing: bool,
) -> bool {
    #[cfg(feature = "webview")]
    let configured = ffi_catch_unwind!("configure_apple_user_agent_override", false, || {
        let user_agent = if use_default {
            lingxia_webview::UserAgentOverride::Default
        } else {
            lingxia_webview::UserAgentOverride::Custom(user_agent.to_string())
        };
        lingxia_webview::platform::apple::configure_user_agent_override_for_webviews(
            user_agent,
            true,
            reload_existing,
        )
        .map_err(|err| log::error!("configure Apple user agent failed: {err}"))
        .is_ok()
    });
    #[cfg(not(feature = "webview"))]
    let configured = {
        let _ = (use_default, user_agent, reload_existing);
        false
    };
    configured
}
/// See [`lxapp::url_surface_person_acted`].
pub fn url_surface_person_acted(surface_id: &str, by_engine: bool) {
    #[cfg(feature = "webview")]
    lxapp::url_surface_person_acted(surface_id, by_engine);
    #[cfg(not(feature = "webview"))]
    let _ = (surface_id, by_engine);
}

/// See [`lxapp::url_surface_dialog_title`]; empty for `None`.
pub fn url_surface_dialog_title(surface_id: &str, frame_url: &str) -> String {
    #[cfg(feature = "webview")]
    let title = lxapp::url_surface_dialog_title(surface_id, frame_url).unwrap_or_default();
    #[cfg(not(feature = "webview"))]
    let title = {
        let _ = (surface_id, frame_url);
        String::new()
    };
    title
}

/// See [`lingxia_webview::platform::apple::login_question`].
pub fn login_question(
    scheme: &str,
    host: &str,
    port: isize,
    page: &str,
) -> self::bridge::LoginQuestion {
    #[cfg(feature = "webview")]
    let (title, message) = {
        let question = lingxia_webview::platform::apple::login_question(scheme, host, port, page);
        (question.title, question.message)
    };
    #[cfg(not(feature = "webview"))]
    let (title, message) = {
        let _ = (scheme, host, port, page);
        Default::default()
    };
    self::bridge::LoginQuestion { title, message }
}

/// See [`lxapp::url_surface_dialog_closed`].
pub fn url_surface_dialog_closed(surface_id: &str) {
    #[cfg(feature = "webview")]
    lxapp::url_surface_dialog_closed(surface_id);
    #[cfg(not(feature = "webview"))]
    let _ = surface_id;
}

/// See [`lxapp::url_surface_loads`].
pub fn url_surface_loads(surface_id: &str, url: &str, main_frame: bool, new_window: bool) -> bool {
    #[cfg(feature = "webview")]
    let loads = ffi_catch_unwind!("url_surface_loads", false, || {
        lxapp::url_surface_loads(surface_id, url, main_frame, new_window)
    });
    #[cfg(not(feature = "webview"))]
    let loads = {
        let _ = (surface_id, url, main_frame, new_window);
        false
    };
    loads
}

pub fn webview_load_error_document(url: &str) -> String {
    #[cfg(feature = "webview")]
    let document = crate::webview_error::load_error_document(url);
    #[cfg(not(feature = "webview"))]
    let document = {
        let _ = url;
        String::new()
    };
    document
}

pub fn open_standalone_browser_tab(appid: &str, session_id: u64, url: &str) -> Option<String> {
    ffi_catch_unwind!("open_standalone_browser_tab", None, || {
        match crate::browser::open_standalone_for_app(appid, session_id, url, None) {
            Ok(tab_id) => Some(tab_id),
            Err(e) => {
                log::error!("open_standalone_browser_tab failed: {}", e);
                None
            }
        }
    })
}

pub fn open_aside_browser_tab(appid: &str, session_id: u64, url: &str) -> Option<String> {
    ffi_catch_unwind!("open_aside_browser_tab", None, || {
        match crate::browser::open_aside_for_app(appid, session_id, url, None) {
            Ok(tab_id) => Some(tab_id),
            Err(e) => {
                log::error!("open_aside_browser_tab failed: {}", e);
                None
            }
        }
    })
}

pub fn browser_tab_is_aside(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_tab_is_aside", false, || {
        crate::browser::tab_is_aside(tab_id)
    })
}

pub fn browser_tab_exists(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_tab_exists", false, || {
        crate::browser::tab_exists(tab_id)
    })
}

pub fn browser_tab_ids_json() -> String {
    ffi_catch_unwind!("browser_tab_ids_json", "[]".to_string(), || {
        #[cfg(feature = "browser-runtime")]
        {
            let ids = lingxia_browser::tabs()
                .into_iter()
                .filter(|tab| {
                    !lingxia_browser::tab_is_aside(&tab.tab_id)
                        && !lingxia_browser::tab_is_standalone(&tab.tab_id)
                })
                .map(|tab| tab.tab_id)
                .collect::<Vec<_>>();
            serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_string())
        }
        #[cfg(not(feature = "browser-runtime"))]
        "[]".to_string()
    })
}

pub fn browser_current_tab_id() -> String {
    ffi_catch_unwind!("browser_current_tab_id", String::new(), || {
        #[cfg(feature = "browser-runtime")]
        {
            lingxia_browser::current_tab()
                .filter(|tab| {
                    !lingxia_browser::tab_is_aside(&tab.tab_id)
                        && !lingxia_browser::tab_is_standalone(&tab.tab_id)
                })
                .map(|tab| tab.tab_id)
                .unwrap_or_default()
        }
        #[cfg(not(feature = "browser-runtime"))]
        String::new()
    })
}

pub fn open_browser_tab_with_id(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_id: &str,
) -> Option<String> {
    ffi_catch_unwind!("open_browser_tab_with_id", None, || {
        match crate::browser::open_for_app(appid, session_id, url, Some(tab_id)) {
            Ok(tab_id) => Some(tab_id),
            Err(e) => {
                log::error!("open_browser_tab_with_id failed: {}", e);
                None
            }
        }
    })
}

pub fn open_declared_browser_main_tab(
    appid: &str,
    session_id: u64,
    url: &str,
    tab_key: &str,
) -> Option<String> {
    ffi_catch_unwind!("open_declared_browser_main_tab", None, || {
        let tab_key = Some(tab_key.trim()).filter(|key| !key.is_empty());
        match crate::browser::open_declared_main(appid, session_id, url, tab_key) {
            Ok(tab_id) => Some(tab_id),
            Err(e) => {
                log::error!("open_declared_browser_main_tab failed: {}", e);
                None
            }
        }
    })
}

pub fn open_browser_system_page(page: &str, query_json: &str) -> bool {
    ffi_catch_unwind!("open_browser_system_page", false, || {
        crate::browser::open_system_page_json(page, query_json)
    })
}

pub fn browser_tab_close(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_tab_close", false, || {
        crate::browser::close(tab_id).is_ok()
    })
}

pub fn browser_tab_navigate(tab_id: &str, url: &str) -> bool {
    ffi_catch_unwind!("browser_tab_navigate", false, || {
        crate::browser::navigate(tab_id, url).is_ok()
    })
}

pub fn browser_tab_reload(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_tab_reload", false, || {
        crate::browser::reload(tab_id)
    })
}

pub fn browser_tab_discard(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_tab_discard", false, || {
        crate::browser::discard(tab_id).is_ok()
    })
}

pub fn browser_tab_reactivate(tab_id: &str) -> bool {
    ffi_catch_unwind!("browser_tab_reactivate", false, || {
        crate::browser::reactivate(tab_id).is_ok()
    })
}

pub fn browser_tab_activate(tab_id: &str) {
    ffi_catch_unwind!("browser_tab_activate", (), || {
        crate::browser::mark_active(tab_id)
    })
}

pub fn browser_tab_deactivate() {
    ffi_catch_unwind!("browser_tab_deactivate", (), || {
        crate::browser::clear_active()
    })
}

pub fn get_builtin_browser_app_id() -> String {
    crate::browser::APP_ID.to_string()
}

pub fn browser_site_normalize_url(raw: &str) -> String {
    ffi_catch_unwind!("browser_site_normalize_url", String::new(), || {
        lingxia_shell::normalize_site_url(raw)
    })
}

pub fn browser_site_is_pinned(url: &str) -> bool {
    ffi_catch_unwind!("browser_site_is_pinned", false, || {
        lingxia_shell::is_site_url_pinned(url).unwrap_or(false)
    })
}

pub fn browser_site_pin(url: &str, title: &str) -> i32 {
    ffi_catch_unwind!("browser_site_pin", 0, || {
        let title = title.trim();
        let title = if title.is_empty() { None } else { Some(title) };
        match lingxia_shell::pin_site(url, title) {
            Ok(_) => 1,
            Err(lingxia_shell::ShellError::LimitReached { .. }) => -1,
            Err(error) => {
                log::warn!("failed to pin site: {error}");
                0
            }
        }
    })
}

pub fn browser_site_unpin_url(url: &str) -> bool {
    ffi_catch_unwind!("browser_site_unpin_url", false, || {
        lingxia_shell::unpin_site_url(url).is_ok()
    })
}

pub fn browser_address_bar_actions(tab_id: &str, url: &str) -> String {
    ffi_catch_unwind!("browser_address_bar_actions", "[]".to_string(), || {
        crate::browser::address_bar_actions_json(tab_id, url)
    })
}

pub fn browser_press_address_bar_action(tab_id: &str, id: &str, url: &str) -> bool {
    ffi_catch_unwind!("browser_press_address_bar_action", false, || {
        crate::browser::press_address_bar_action(tab_id, id, url)
    })
}

pub fn browser_site_favicon_path(url: &str) -> String {
    ffi_catch_unwind!("browser_site_favicon_path", String::new(), || {
        crate::browser::site_favicon_path(url)
    })
}

pub fn browser_favicon_store(url: &str, bytes: &[u8]) -> bool {
    ffi_catch_unwind!("browser_favicon_store", false, || {
        crate::browser::store_favicon(url, bytes)
    })
}

pub fn browser_tab_path_for_id(tab_id: &str) -> String {
    crate::browser::tab_path(tab_id)
}

pub fn set_surface_width(appid: &str, width: f64) -> bool {
    ffi_catch_unwind!("set_surface_width", false, || {
        lxapp::try_get(appid)
            .map(|lxapp| lxapp.set_surface_width(width))
            .unwrap_or(false)
    })
}

pub fn set_surface_layout_metrics(appid: &str, width: f64, sidebar_width: f64) -> bool {
    ffi_catch_unwind!("set_surface_layout_metrics", false, || {
        lxapp::try_get(appid)
            .map(|lxapp| lxapp.set_surface_layout_metrics(width, sidebar_width))
            .unwrap_or(false)
    })
}

pub fn set_surface_viewport(appid: &str, width: f64, height: f64) -> bool {
    ffi_catch_unwind!("set_surface_viewport", false, || {
        lxapp::try_get(appid)
            .map(|lxapp| lxapp.set_surface_viewport(width, height))
            .unwrap_or(false)
    })
}

pub fn surface_derived_layout(appid: &str) -> String {
    ffi_catch_unwind!("surface_derived_layout", "null".to_string(), || {
        lxapp::try_get(appid)
            .and_then(|lxapp| lxapp.surface_derived_layout())
            .and_then(|layout| serde_json::to_string(&layout).ok())
            .unwrap_or_else(|| "null".to_string())
    })
}

pub fn set_active_main(appid: &str) -> bool {
    ffi_catch_unwind!("set_active_main", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            lxapp.set_active_main();
            true
        } else {
            false
        }
    })
}

pub fn replace_host_mains(appid: &str, registrations_json: &str) -> bool {
    ffi_catch_unwind!("replace_host_mains", false, || {
        let Ok(registrations) =
            serde_json::from_str::<Vec<lxapp::HostMainSurfaceRegistration>>(registrations_json)
        else {
            return false;
        };
        lxapp::try_get(appid).is_some_and(|app| app.replace_host_mains(registrations).is_ok())
    })
}

pub fn open_host_main(appid: &str, registration_json: &str) -> bool {
    ffi_catch_unwind!("open_host_main", false, || {
        let Ok(registration) =
            serde_json::from_str::<lxapp::HostMainSurfaceRegistration>(registration_json)
        else {
            return false;
        };
        lxapp::try_get(appid).is_some_and(|app| app.open_host_main(registration).is_ok())
    })
}

pub fn surface_switcher(appid: &str) -> String {
    ffi_catch_unwind!("surface_switcher", String::new(), || {
        lxapp::try_get(appid)
            .and_then(|app| serde_json::to_string(&app.surface_switcher_snapshot()).ok())
            .unwrap_or_default()
    })
}

pub fn surface_menu(appid: &str, surface_id: &str, rows_json: &str) -> String {
    ffi_catch_unwind!("surface_menu", String::new(), || {
        let rows =
            serde_json::from_str::<Vec<lingxia_shell::MainRow>>(rows_json).unwrap_or_default();
        lxapp::try_get(appid)
            .and_then(|app| app.shell_surface_menu_in_rows(surface_id, &rows))
            .and_then(|menu| serde_json::to_string(&menu).ok())
            .unwrap_or_default()
    })
}

pub fn perform_surface_menu_intent(appid: &str, intent_json: &str) -> String {
    ffi_catch_unwind!("perform_surface_menu_intent", String::new(), || {
        let Some(app) = lxapp::try_get(appid) else {
            return String::new();
        };
        let Ok(intent) = serde_json::from_str::<lingxia_shell::SurfaceMenuIntent>(intent_json)
        else {
            return String::new();
        };
        let execution = app.perform_shell_surface_menu_intent_deferred(intent);
        if execution.accepted && execution.removed_surface_ids.is_empty() {
            app.commit_shell_surface_layout();
        }
        serde_json::to_string(&execution).unwrap_or_default()
    })
}

pub fn set_active_main_surface(appid: &str, surface_id: &str) -> bool {
    ffi_catch_unwind!("set_active_main_surface", false, || {
        lxapp::try_get(appid).is_some_and(|app| app.set_active_main_surface(surface_id))
    })
}

pub fn set_surface_automatic_title(appid: &str, surface_id: &str, title: &str) -> bool {
    ffi_catch_unwind!("set_surface_automatic_title", false, || {
        let title = (!title.trim().is_empty()).then_some(title);
        lxapp::try_get(appid)
            .is_some_and(|app| app.update_shell_surface_automatic_title(surface_id, title))
    })
}

pub fn rename_surface(appid: &str, surface_id: &str, title: &str) -> bool {
    ffi_catch_unwind!("rename_surface", false, || {
        let title = (!title.trim().is_empty()).then_some(title);
        lxapp::try_get(appid).is_some_and(|app| app.rename_shell_surface(surface_id, title))
    })
}

/// Re-push the home lxapp's sidebar actions to a host that just built a sidebar.
///
/// A declaration is pushed once, when it is made, so a shell created afterwards
/// — the Runner switching to a desktop shape, a window opened later — would
/// otherwise show an empty sidebar until the lxapp declared again, which it
/// only does on its next launch. The Windows shell runtime replays the same way
/// when it installs.
///
/// Pins need no equivalent here: the Apple sidebar reads them itself when it is
/// built (`shell_pins`), so only the push path for later changes matters.
pub fn shell_reapply_chrome() -> bool {
    ffi_catch_unwind!("shell_reapply_chrome", false, || {
        let declared = lingxia_shell::manager()
            .is_ok_and(|manager| manager.snapshot().sidebar_actions.declared());
        !declared || lingxia_shell::apply_current_sidebar_actions().is_ok()
    })
}

pub fn shell_activate(generation: u64, item_id: &str) -> bool {
    ffi_catch_unwind!("shell_activate", false, || {
        lingxia_shell::activate_sidebar_action(lingxia_shell::SidebarActionIntent {
            generation,
            id: item_id.to_string(),
        })
        .is_ok()
    })
}

pub fn shell_open_lxapp_main(app_id: &str) -> bool {
    ffi_catch_unwind!("shell_open_lxapp_main", false, || {
        let app_id = app_id.trim().to_string();
        if app_id.is_empty() {
            return false;
        }
        if lxapp::open_region(&app_id) == Some(lxapp::LxAppOpenRegion::Aside) {
            return promote_aside_lxapp_to_main(&app_id);
        }
        std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
            let channel = lxapp::resolve_open_channel(&app_id, None);
            if let Err(err) = lxapp::prepare_lxapp_open(&app_id, channel).await {
                lxapp::notify_lxapp_open_blocked(&err);
                return;
            }
            if let Err(err) = lxapp::open_lxapp(
                &app_id,
                lxapp::LxAppStartupOptions::default().set_release_type(channel),
            ) {
                log::error!("pin open failed for {app_id}: {err}");
                return;
            }
            lxapp::schedule_lxapp_update_check(&app_id, channel);
        }));
        true
    })
}

pub fn promote_aside_lxapp_to_main(app_id: &str) -> bool {
    ffi_catch_unwind!("promote_aside_lxapp_to_main", false, || {
        let Some(app) = lxapp::try_get(app_id.trim()) else {
            return false;
        };
        match app.promote_aside_to_main() {
            Ok(()) => true,
            Err(err) => {
                log::warn!("aside promotion refused for {app_id}: {err}");
                false
            }
        }
    })
}

pub fn demote_main_lxapp_to_aside(app_id: &str, edge: &str) -> bool {
    ffi_catch_unwind!("demote_main_lxapp_to_aside", false, || {
        let Some(app) = lxapp::try_get(app_id.trim()) else {
            return false;
        };
        match app.demote_main_to_aside(edge.trim()) {
            Ok(()) => true,
            Err(err) => {
                log::warn!("main demotion refused for {app_id}: {err}");
                false
            }
        }
    })
}

pub fn browser_tab_menu(rows_json: &str, tab_id: &str) -> String {
    ffi_catch_unwind!("browser_tab_menu", String::new(), || {
        #[cfg(feature = "browser-runtime")]
        {
            serde_json::from_str::<Vec<lingxia_shell::MainRow>>(rows_json)
                .ok()
                .and_then(|rows| crate::browser_tab_menu(&rows, tab_id))
                .and_then(|menu| serde_json::to_string(&menu).ok())
                .unwrap_or_default()
        }
        #[cfg(not(feature = "browser-runtime"))]
        {
            let _ = (rows_json, tab_id);
            String::new()
        }
    })
}

pub fn move_browser_tab_to_side_panel(tab_id: &str) -> String {
    ffi_catch_unwind!("move_browser_tab_to_side_panel", String::new(), || {
        #[cfg(feature = "browser-runtime")]
        {
            crate::move_browser_tab_to_side_panel(tab_id)
                .inspect_err(|err| log::warn!("moving browser tab {tab_id} refused: {err}"))
                .unwrap_or_default()
        }
        #[cfg(not(feature = "browser-runtime"))]
        {
            let _ = tab_id;
            String::new()
        }
    })
}

pub fn promote_docked_browser_tab(tab_id: &str) -> bool {
    ffi_catch_unwind!("promote_docked_browser_tab", false, || {
        #[cfg(feature = "browser-runtime")]
        {
            match lingxia_browser::promote_standalone_tab(tab_id) {
                Ok(()) => true,
                Err(err) => {
                    log::warn!("browser tab promotion refused for {tab_id}: {err}");
                    false
                }
            }
        }
        #[cfg(not(feature = "browser-runtime"))]
        {
            let _ = tab_id;
            false
        }
    })
}

pub fn shell_pins() -> String {
    ffi_catch_unwind!("shell_pins", String::new(), || {
        lingxia_shell::pins()
            .ok()
            .map(|pins| crate::shell::visible_shell_pins(&pins, lingxia_host_config::home_app_id()))
            .and_then(|pins| serde_json::to_string(&pins).ok())
            .unwrap_or_default()
    })
}

pub fn shell_sidebar_chrome() -> String {
    ffi_catch_unwind!("shell_sidebar_chrome", String::new(), || {
        serde_json::to_string(&lingxia_shell::sidebar_chrome()).unwrap_or_default()
    })
}

pub fn shell_set_sidebar_chrome(expanded: bool, expanded_width: f64) -> bool {
    ffi_catch_unwind!("shell_set_sidebar_chrome", false, || {
        lingxia_shell::set_sidebar_chrome(lingxia_shell::SidebarChrome::with_expanded(
            expanded,
            expanded_width,
        ))
        .is_ok()
    })
}

pub fn shell_window_frame() -> String {
    ffi_catch_unwind!("shell_window_frame", String::new(), || {
        lingxia_shell::window_frame()
            .and_then(|frame| serde_json::to_string(&frame).ok())
            .unwrap_or_default()
    })
}

pub fn shell_set_window_frame(x: f64, y: f64, width: f64, height: f64, maximized: bool) -> bool {
    ffi_catch_unwind!("shell_set_window_frame", false, || {
        lingxia_shell::WindowFrame::new(x, y, width, height, maximized)
            .is_some_and(|frame| lingxia_shell::set_window_frame(frame).is_ok())
    })
}

pub fn shell_initial_main_window_size(work_width: f64, work_height: f64) -> String {
    ffi_catch_unwind!("shell_initial_main_window_size", String::new(), || {
        let (width, height) = lingxia_shell::initial_main_window_size(work_width, work_height);
        format!("{{\"width\":{width},\"height\":{height}}}")
    })
}

pub fn shell_is_pinned(kind: &str, key: &str) -> bool {
    ffi_catch_unwind!("shell_is_pinned", false, || {
        if shell_pin_is_home_lxapp(kind, key) {
            return false;
        }
        match kind {
            "lxapp" => shell_pin_target(kind, key)
                .and_then(|target| lingxia_shell::is_pinned(&target).ok())
                .unwrap_or(false),
            "site" => lingxia_shell::site_pin_for_id(key)
                .map(|found| found.is_some())
                .unwrap_or(false),
            _ => false,
        }
    })
}

pub fn shell_set_pinned(kind: &str, key: &str, pinned: bool) -> i32 {
    ffi_catch_unwind!("shell_set_pinned", 0, || {
        if pinned && shell_pin_is_home_lxapp(kind, key) {
            return 0;
        }
        if kind == "site" {
            if pinned {
                return 0;
            }
            return match lingxia_shell::unpin_site_id(key) {
                Ok(_) => 1,
                Err(error) => {
                    log::warn!("failed to unpin site Pin: {error}");
                    0
                }
            };
        }
        let Some(target) = shell_pin_target(kind, key) else {
            return 0;
        };
        match lingxia_shell::set_pinned(target, pinned) {
            Ok(_) => 1,
            Err(lingxia_shell::ShellError::LimitReached { .. }) => -1,
            Err(error) => {
                log::warn!("failed to update shell Pin: {error}");
                0
            }
        }
    })
}

fn shell_pin_is_home_lxapp(kind: &str, key: &str) -> bool {
    kind == "lxapp" && lingxia_host_config::home_app_id().is_some_and(|home| home == key.trim())
}

fn shell_pin_target(kind: &str, key: &str) -> Option<lingxia_shell::ShellPinTarget> {
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    match kind {
        "lxapp" => Some(lingxia_shell::ShellPinTarget::Lxapp {
            key: key.to_string(),
        }),
        _ => None,
    }
}

pub fn focus_surface(appid: &str, surface_id: &str) -> bool {
    ffi_catch_unwind!("focus_surface", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            lxapp.focus_shell_surface(surface_id)
        } else {
            false
        }
    })
}

pub fn collapse_aside_slot(appid: &str, kind: &str) -> bool {
    ffi_catch_unwind!("collapse_aside_slot", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            lxapp.set_shell_slot_collapsed(kind, true)
        } else {
            false
        }
    })
}

pub fn toggle_aside_slot_collapsed(appid: &str, kind: &str) -> i32 {
    ffi_catch_unwind!("toggle_aside_slot_collapsed", 0, || {
        match lxapp::try_get(appid).and_then(|lxapp| lxapp.toggle_shell_slot_collapsed(kind)) {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        }
    })
}

pub fn restore_aside_slot(appid: &str, kind: &str) -> bool {
    ffi_catch_unwind!("restore_aside_slot", false, || {
        lxapp::try_get(appid).is_some_and(|lxapp| lxapp.set_shell_slot_collapsed(kind, false))
    })
}

pub fn set_aside_slot_maximized(appid: &str, kind: &str, maximized: bool) -> bool {
    ffi_catch_unwind!("set_aside_slot_maximized", false, || {
        lxapp::try_get(appid).is_some_and(|lxapp| lxapp.set_shell_slot_maximized(kind, maximized))
    })
}

pub fn is_aside_slot_maximized(appid: &str, kind: &str) -> bool {
    ffi_catch_unwind!("is_aside_slot_maximized", false, || {
        lxapp::try_get(appid).is_some_and(|lxapp| lxapp.shell_slot_maximized(kind))
    })
}

pub fn register_host_aside(appid: &str, surface_id: &str, edge: &str) -> bool {
    ffi_catch_unwind!("register_host_aside", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            lxapp.register_host_aside(surface_id, edge);
            true
        } else {
            false
        }
    })
}

pub fn register_host_aside_content(
    appid: &str,
    surface_id: &str,
    content_id: &str,
    edge: &str,
) -> bool {
    ffi_catch_unwind!("register_host_aside_content", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            lxapp.register_host_aside_content(surface_id, content_id, edge);
            true
        } else {
            false
        }
    })
}

pub fn register_host_native_aside_declaration(
    appid: &str,
    surface_id: &str,
    capability: &str,
    edge: &str,
) -> bool {
    ffi_catch_unwind!("register_host_native_aside_declaration", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            lxapp.register_host_native_aside_declaration(surface_id, capability, edge);
            true
        } else {
            false
        }
    })
}

pub fn unregister_host_aside(appid: &str, surface_id: &str) -> bool {
    ffi_catch_unwind!("unregister_host_aside", false, || {
        if let Some(lxapp) = lxapp::try_get(appid) {
            lxapp.unregister_host_aside(surface_id);
            true
        } else {
            false
        }
    })
}

pub fn mark_host_surface_hidden(appid: &str, surface_id: &str) -> bool {
    ffi_catch_unwind!("mark_host_surface_hidden", false, || {
        lxapp::try_get(appid).is_some_and(|lxapp| lxapp.mark_shell_surface_hidden(surface_id))
    })
}

pub fn update_browser_tab_info(tab_id: &str, current_url: &str, title: &str) -> bool {
    ffi_catch_unwind!("update_browser_tab_info", false, || {
        let current_url = if current_url.trim().is_empty() {
            None
        } else {
            Some(current_url)
        };
        let title = if title.trim().is_empty() {
            None
        } else {
            Some(title)
        };
        crate::browser::update_tab(tab_id, current_url, title)
    })
}

pub fn start_browser_tab_download(
    tab_id: &str,
    url: &str,
    user_agent: &str,
    suggested_filename: &str,
    source_page_url: &str,
    cookie: &str,
) -> bool {
    ffi_catch_unwind!("start_browser_tab_download", false, || {
        match crate::browser::download(
            tab_id,
            url,
            Some(user_agent),
            Some(suggested_filename),
            Some(source_page_url),
            Some(cookie),
        ) {
            Ok(()) => {
                log::info!("start_browser_tab_download accepted tab_id={tab_id}");
                true
            }
            Err(err) => {
                log::warn!(
                    "start_browser_tab_download failed tab_id={tab_id} error={}",
                    err.code()
                );
                false
            }
        }
    })
}

/// Get current active LxApp ID and path from Rust stack
pub fn get_current_lxapp() -> self::bridge::CurrentLxApp {
    let (current_appid, current_path, current_session_id) = lxapp::get_current_lxapp();
    let page_instance_id = lxapp::try_get(&current_appid)
        .filter(|app| app.session_id() == current_session_id)
        .and_then(|app| app.current_page().ok())
        .map(|page| page.instance_id_string())
        .unwrap_or_default();
    self::bridge::CurrentLxApp {
        appid: current_appid,
        path: current_path,
        page_instance_id,
        session_id: current_session_id,
    }
}

/// Get runtime session id for a specific lxapp.
pub fn get_lxapp_session_id(appid: &str) -> u64 {
    lxapp::try_get(appid)
        .map(|lxapp| lxapp.session_id())
        .unwrap_or(0)
}

/// Republish host UI state for a specific lxapp, if it is still alive.
pub fn sync_lxapp_host_ui(appid: &str) -> bool {
    let Some(lxapp) = lxapp::try_get(appid) else {
        return false;
    };
    lxapp.sync_host_ui();
    true
}

pub fn find_webview_by_page_instance_id(page_instance_id: &str) -> usize {
    let page_instance_id = page_instance_id.trim();
    if page_instance_id.is_empty() {
        return 0;
    }

    lxapp::find_page_by_instance_id(page_instance_id)
        .map(|page| swift_webview_ptr(&page))
        .unwrap_or(0)
}

/// The page's `WKWebView`, or 0 for a GPU page or one without a WebView yet.
#[cfg(feature = "webview")]
fn swift_webview_ptr(page: &lxapp::PageInstance) -> usize {
    page.webview()
        .map(|webview| webview.get_swift_webview_ptr())
        .unwrap_or(0)
}

#[cfg(not(feature = "webview"))]
fn swift_webview_ptr(_page: &lxapp::PageInstance) -> usize {
    0
}

pub fn await_page_webview(
    appid: &str,
    session_id: u64,
    page_instance_id: &str,
    callback_id: u64,
) -> bool {
    let webtag = match page_instance_id.trim() {
        "" => None,
        id => match lxapp::try_get(appid).and_then(|app| app.get_page_by_instance_id_str(id)) {
            Some(page) => Some(page.webtag().key().to_string()),
            None => {
                self::bridge::page_webview_ready(callback_id, false);
                return false;
            }
        },
    };
    let done = move |outcome: lxapp::PageWebViewAwait| {
        self::bridge::page_webview_ready(
            callback_id,
            matches!(outcome, lxapp::PageWebViewAwait::Ready(_)),
        );
    };
    matches!(
        lxapp::await_page_webview(appid, session_id, webtag.as_deref(), done),
        lxapp::PageWebView::Ready(_)
    )
}

fn page_binding_of(page: Option<lxapp::PageInstance>) -> self::bridge::PageBindingResult {
    let Some(page) = page else {
        return self::bridge::PageBindingResult {
            page_instance_id: String::new(),
            path: String::new(),
            webview_ptr: 0,
            gpu_token: 0,
        };
    };
    let page_instance_id = page.instance_id_string();
    self::bridge::PageBindingResult {
        page_instance_id,
        path: page.path(),
        webview_ptr: swift_webview_ptr(&page),
        gpu_token: gpu_page::token_of(&page),
    }
}

pub fn page_webtag(page_instance_id: &str) -> String {
    lxapp::find_page_by_instance_id(page_instance_id.trim())
        .map(|page| page.webtag().key().to_string())
        .unwrap_or_default()
}

pub fn page_binding_for_webtag(appid: &str, webtag: &str) -> self::bridge::PageBindingResult {
    page_binding_of(lxapp::find_page_by_webtag(appid, webtag))
}

pub fn page_binding(
    appid: &str,
    session_id: u64,
    page_instance_id: &str,
) -> self::bridge::PageBindingResult {
    let app = lxapp::try_get(appid).filter(|app| session_id != 0 && app.session_id() == session_id);
    let page = app.and_then(|app| match page_instance_id.trim() {
        "" => app.current_page().ok(),
        id => app.get_page_by_instance_id_str(id),
    });
    page_binding_of(page)
}

/// A tab showing an internal page has a headless page keyed by the tab's own
/// path; one showing an external document has only the tab's WebView.
pub fn browser_tab_binding(tab_id: &str) -> self::bridge::PageBindingResult {
    let appid = crate::browser::APP_ID;
    let path = crate::browser::tab_path(tab_id);
    let Some(app) = lxapp::try_get(appid).filter(|_| !path.is_empty()) else {
        return page_binding_of(None);
    };
    let mut binding = page_binding_of(app.get_page(&path));
    #[cfg(feature = "webview")]
    if binding.webview_ptr == 0 {
        let webtag = lingxia_webview::WebTag::new(appid, &path, Some(app.session_id()));
        if let Some(webview) = lingxia_webview::runtime::find_webview(&webtag) {
            binding.webview_ptr = webview.get_swift_webview_ptr();
        }
    }
    binding.path = path;
    binding
}

pub fn resolve_lxapp_page_target(
    appid: &str,
    page: &str,
    query_json: &str,
    main: bool,
) -> self::bridge::ResolvePageTargetResult {
    let Some(app) = lxapp::try_get(appid) else {
        return self::bridge::ResolvePageTargetResult {
            ok: false,
            path: String::new(),
            error: format!("lxapp not found: {appid}"),
        };
    };
    let query = if query_json.trim().is_empty() {
        None
    } else {
        match serde_json::from_str::<serde_json::Value>(query_json) {
            Ok(query) => Some(query),
            Err(error) => {
                return self::bridge::ResolvePageTargetResult {
                    ok: false,
                    path: String::new(),
                    error: format!("invalid page query: {error}"),
                };
            }
        }
    };
    let page = (!page.trim().is_empty()).then_some(page);
    match LxAppStartupOptions::for_page(page, query.as_ref())
        .map_err(lingxia_error::Error::invalid_arg)
        .and_then(|options| {
            let options = if main { options.start_only() } else { options };
            options.resolved_url(&app)
        }) {
        Ok(path) => self::bridge::ResolvePageTargetResult {
            ok: true,
            path,
            error: String::new(),
        },
        Err(error) => self::bridge::ResolvePageTargetResult {
            ok: false,
            path: String::new(),
            error: error.message().to_string(),
        },
    }
}

/// True while `session_id` is being torn down for a restart — lets the shell skip
/// its post-close "reveal next app" for a restart (the runtime reopens it itself).
pub fn is_lxapp_restart_closing(appid: &str, session_id: u64) -> bool {
    lxapp::try_get(appid)
        .map(|app| app.is_restart_closing_session(session_id))
        .unwrap_or(false)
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

fn map_presentation_kind(surface: i32) -> PresentationKind {
    match surface {
        1 => PresentationKind::Panel,
        3 => PresentationKind::Overlay,
        _ => PresentationKind::Window,
    }
}

/// `start_only`: the configuration declares that the lxapp starts at `path`. `runtime_named`:
/// the runtime named it, and the host only says that it shows it.
pub fn create_page_instance_for_open(
    appid: &str,
    path: &str,
    session_id: u64,
    surface: i32,
    owner_page_instance_id: &str,
    start_only: bool,
    runtime_named: bool,
) -> self::bridge::CreatePageInstanceResult {
    if session_id == 0 {
        return self::bridge::CreatePageInstanceResult {
            ok: false,
            page_instance_id: String::new(),
            appid: appid.to_string(),
            resolved_path: String::new(),
            query: String::new(),
            error: "invalid session_id".to_string(),
        };
    }

    let Some(lxapp_instance) = lxapp::try_get(appid) else {
        return self::bridge::CreatePageInstanceResult {
            ok: false,
            page_instance_id: String::new(),
            appid: appid.to_string(),
            resolved_path: String::new(),
            query: String::new(),
            error: "lxapp not found".to_string(),
        };
    };

    if lxapp_instance.session_id() != session_id {
        return self::bridge::CreatePageInstanceResult {
            ok: false,
            page_instance_id: String::new(),
            appid: appid.to_string(),
            resolved_path: String::new(),
            query: String::new(),
            error: "stale session".to_string(),
        };
    }

    // Reject page creation on the old session being restart-closed, so a premature
    // reopen can't pre-create its pages on the dying worker (recreate's instance is unmarked).
    if lxapp_instance.is_restart_closing_session(session_id) {
        return self::bridge::CreatePageInstanceResult {
            ok: false,
            page_instance_id: String::new(),
            appid: appid.to_string(),
            resolved_path: String::new(),
            query: String::new(),
            error: "restart closing session".to_string(),
        };
    }

    let owner = if let Some(owner_id) = PageInstanceId::parse(owner_page_instance_id.to_string()) {
        PageOwner::Page(owner_id)
    } else {
        PageOwner::Scene(SceneId("system".to_string()))
    };

    match lxapp::create_page_instance(CreatePageInstanceRequest {
        owner,
        appid: appid.to_string(),
        target: PageTarget::Path(path.to_string()),
        query: None::<PageQueryInput>,
        surface: map_presentation_kind(surface),
        named_by: match (start_only, runtime_named) {
            (true, _) => PageNamedBy::HostConfig,
            (false, true) => PageNamedBy::Runtime,
            (false, false) => PageNamedBy::HostCode,
        },
    }) {
        Ok(created) => self::bridge::CreatePageInstanceResult {
            ok: true,
            page_instance_id: created.page_instance_id.to_string(),
            appid: created.appid,
            resolved_path: created.resolved_path,
            query: created.query,
            error: String::new(),
        },
        Err(err) => self::bridge::CreatePageInstanceResult {
            ok: false,
            page_instance_id: String::new(),
            appid: appid.to_string(),
            resolved_path: String::new(),
            query: String::new(),
            error: err.to_string(),
        },
    }
}

pub fn notify_page_instance_mounted(page_instance_id: &str) -> bool {
    lxapp::notify_page_instance_by_id(page_instance_id, PageInstanceEvent::Mounted).is_ok()
}

pub fn notify_page_instance_visible(page_instance_id: &str) -> bool {
    lxapp::notify_page_instance_by_id(page_instance_id, PageInstanceEvent::Visible).is_ok()
}

pub fn notify_page_instance_hidden(page_instance_id: &str, reason: &str) -> bool {
    lxapp::notify_page_instance_by_id(
        page_instance_id,
        PageInstanceEvent::Hidden {
            reason: parse_close_reason(reason),
        },
    )
    .is_ok()
}

pub fn dispose_page_instance(page_instance_id: &str, reason: &str) -> bool {
    lxapp::dispose_page_instance_by_id(page_instance_id, parse_close_reason(reason)).is_ok()
}

pub fn on_surface_closed(appid: &str, id: &str, reason: &str) -> bool {
    if let Some(lxapp) = lxapp::try_get(appid) {
        let _ = lxapp.forget_surface_with_reason(id, reason);
    }
    #[cfg(feature = "standard")]
    {
        lingxia_logic::notify_surface_closed(id, reason)
    }
    #[cfg(not(feature = "standard"))]
    {
        let _ = reason;
        false
    }
}

/// Get LxApp information
/// Returns default empty values if app not found.
///
/// This works around a swift-bridge `Option<struct with String>` limitation.
pub fn get_lxapp_info(appid: &str) -> self::bridge::LxAppInfo {
    // The display name first even when the package is not running — pins and
    // a closed switcher row still have the app's chosen or server-owned name.
    // `lxapp.json` is only the fallback once a running app can supply it.
    let registry_name = lxapp::lxapp_display_name(appid);
    if let Some(lxapp) = lxapp::try_get(appid) {
        let lxapp_info = lxapp.get_lxapp_info();
        self::bridge::LxAppInfo {
            app_name: registry_name.unwrap_or(lxapp_info.app_name),
            version: lxapp_info.version,
            release_type: lxapp_info.release_type,
            cache_dir: lxapp.user_cache_dir.to_string_lossy().into_owned(),
        }
    } else {
        self::bridge::LxAppInfo {
            app_name: registry_name.unwrap_or_default(),
            version: String::new(),
            release_type: String::new(),
            cache_dir: String::new(),
        }
    }
}

/// The icon to show for an lxapp, ranked by `lxapp_display_icon`.
///
/// Separate from `getLxAppInfo` because the icon is not part of the package:
/// it comes from the app's own choice or the registry, and a running app is
/// not a precondition for having one. Asking is also what schedules the
/// rate-limited registry refresh that keeps it current.
pub fn get_lxapp_display_icon(appid: &str) -> self::bridge::LxAppDisplayIcon {
    let icon = lxapp::lxapp_display_icon(appid);
    self::bridge::LxAppDisplayIcon {
        path: icon.file().unwrap_or_default().to_string(),
        product: matches!(icon, lxapp::LxAppIcon::Product { .. }),
    }
}

pub fn get_lxapp_more_actions(appid: &str) -> String {
    lxapp::try_get(appid)
        .map(|app| app.more_actions_json())
        .unwrap_or_else(|| r#"{"generation":0,"items":[]}"#.to_string())
}

/// Get NavigationBar state
/// Returns default values if app not found.
///
/// This works around a swift-bridge `Option<struct with String>` limitation.
pub fn get_navigation_bar_state(appid: &str, path: &str) -> self::bridge::NavigationBarState {
    if let Some(lxapp) = lxapp::try_get(appid) {
        let nav_state = lxapp.get_navbar_state(path);
        let style = lxapp.resolved_navigation_bar_style(path);
        let capsule = lxapp.resolved_capsule_style(path);
        let text_style = style.foreground_text_style();

        self::bridge::NavigationBarState {
            background_color: style.background_color.argb(),
            foreground_color: style.foreground_color.argb(),
            divider_color: style.divider_color.argb(),
            text_style: text_style.to_string(),
            title_text: nav_state.title(),
            show_navbar: nav_state.show_navbar,
            show_back_button: nav_state.show_back_button,
            show_home_button: nav_state.home_button_visible(),
            show_refresh_button: lxapp.is_pull_down_refresh_enabled(path),
            capsule_background_color: capsule.background_color.argb(),
            capsule_foreground_color: capsule.foreground_color.argb(),
            capsule_divider_color: capsule.divider_color.argb(),
            capsule_interaction_color: capsule.interaction_color.argb(),
        }
    } else {
        self::bridge::NavigationBarState {
            background_color: 0,
            foreground_color: 0xFF000000,
            divider_color: 0xFFD1D1D6,
            text_style: String::new(),
            title_text: String::new(),
            show_navbar: false,
            show_back_button: false,
            show_home_button: false,
            show_refresh_button: false,
            capsule_background_color: 0xFFFFFFFF,
            capsule_foreground_color: 0xFF000000,
            capsule_divider_color: 0xFFD1D1D6,
            capsule_interaction_color: 0xFFE5E5EA,
        }
    }
}

/// Get page orientation for a specific page path.
/// Returns: 0=auto, 1=portrait, 2=landscape, 3=reverse-portrait, 4=reverse-landscape
pub fn get_page_orientation(appid: &str, path: &str) -> i32 {
    let Some(lxapp_instance) = lxapp::try_get(appid) else {
        return 0;
    };

    let orientation = lxapp_instance.get_page_orientation(path);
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

/// Get TabBar state
/// Tell the runtime it is standing in for a phone (or stopped doing so). Only
/// the runner calls this: every shipped host is the machine it was built for.
pub fn set_simulated_host_class(mobile: bool) {
    lxapp::host_class::set_host_class(if mobile {
        lxapp::host_class::HostClass::Mobile
    } else {
        lxapp::host_class::HostClass::Desktop
    });
}

/// Widen the compact tab strip to the declaration cap. Tablets stay
/// [`lxapp::host_class::HostClass::Mobile`] for `showOn`; this only changes
/// how many strip slots fit. Shipped iOS hosts set it from the pad idiom;
/// the runner sets it from the simulated tablet frame.
pub fn set_pad(pad: bool) {
    lxapp::host_class::set_pad(pad);
}

pub fn get_tab_bar(appid: &str) -> Option<self::bridge::TabBar> {
    lxapp::try_get(appid).and_then(|lxapp| {
        let resolved = lxapp.resolved_tabbar_style()?;
        lxapp.get_tabbar().map(|tabbar| self::bridge::TabBar {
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
            position: 0,
            presentation: i32::from(
                tabbar.presentation == lxapp::page_chrome::TabBarPresentation::Immersive,
            ),
            // iOS adds the home-indicator inset below this band.
            dimension: if cfg!(target_os = "ios") { 50 } else { 64 },
            items_count: tabbar.visible_items().count() as i32,
            is_visible: lxapp.tabbar_visible_now(),
            is_api_hidden: tabbar.visibility
                == lxapp::page_chrome::TabBarVisibilityPreference::Hidden,
            selected_index: tabbar.selected_index,
            overflow_start_index: tabbar.compact_overflow_slot_index(),
        })
    })
}

/// Get TabBar item by index
/// The `slot`-th item this host shows, not the `slot`-th declared one.
pub fn get_tab_bar_item(appid: &str, slot: i32) -> Option<self::bridge::TabBarItem> {
    lxapp::try_get(appid)
        .and_then(|lxapp| lxapp.get_tabbar())
        .and_then(|tabbar| {
            let slot = usize::try_from(slot).ok()?;
            let (index, item) = tabbar.visible_items().nth(slot)?;
            Some(self::bridge::TabBarItem {
                index: index as i32,
                page_path: item.page_path.clone(),
                text: item.text.clone().unwrap_or_default(),
                icon_path: item.icon_path.clone().unwrap_or_default(),
                selected: tabbar.selected_index == index as i32,
                badge: item.badge.clone().unwrap_or_default(),
                has_red_dot: item.has_red_dot,
            })
        })
}

/// Handle AppLink URL by processing the path (Universal Link)
pub fn on_applink_received(url: &str) -> i32 {
    lingxia_service::applink::deliver(url)
}

/// Whether the product accepts App Links at all.
pub fn app_links_configured() -> bool {
    lingxia_service::applink::configured()
}

/// A local notification was tapped. The token is opaque to the SDK; the host
/// resolves it to the target it staged when the notification was published.
pub fn on_notification_activated(activation_token: &str) -> i32 {
    crate::navigation::activate_notification(activation_token)
}

/// Desktop banner button or dismiss. `kind`: 0 action, 1 dismissed.
pub fn on_desktop_banner_outcome(id: &str, kind: i32, action: &str) {
    #[cfg(target_os = "macos")]
    {
        use lingxia_platform::traits::app_runtime::DesktopBannerOutcome;
        let outcome = if kind == 0 {
            DesktopBannerOutcome::Action {
                id: id.to_string(),
                action: action.to_string(),
            }
        } else {
            DesktopBannerOutcome::Dismissed { id: id.to_string() }
        };
        lingxia_platform::desktop::banner::on_desktop_banner_outcome(id, outcome);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (id, kind, action);
    }
}

/// Handle Push Notification Link with trigger context
pub fn on_pushlink_received(url: &str, trigger: self::bridge::PushTrigger) -> i32 {
    let trigger_name = match trigger {
        self::bridge::PushTrigger::Background => "Background",
        self::bridge::PushTrigger::Tap => "Tap",
        self::bridge::PushTrigger::Launch => "Launch",
    };

    log::info!("[Apple] Push Link received (trigger: {trigger_name})");

    lingxia_service::applink::deliver(url)
}

/// Handle push notification device token
pub fn on_push_token_received(token: &str) -> i32 {
    crate::push::bind_push_token_for_ffi(token.to_string())
}

fn native_extension_resolve(call_id: u64, json: &str) -> bool {
    lingxia_platform::extension_channel::resolve(call_id, json.to_string())
}

fn native_extension_reject(call_id: u64, code: &str, message: &str) -> bool {
    let failure = lingxia_platform::extension_channel::PlatformFailure::new(code, message);
    lingxia_platform::extension_channel::reject(call_id, failure)
}

pub fn on_audio_pcm(id: u64, rate: u32, channels: u32, bytes: &[u8]) -> bool {
    lingxia_platform::traits::audio::deliver_pcm(id, rate, channels, bytes.to_vec())
}

/// Callback from platform (called from Swift/Objective-C)
///
/// # Parameters
/// - `id`: Callback ID for correlating with pending operation
/// - `success`: Whether the operation completed successfully
/// - `data`: When `success=true`, contains JSON payload; when `success=false`, contains error code string (see i18n/err_code)
pub fn on_callback(id: u64, success: bool, data: &str) -> bool {
    let result = if success {
        Ok(data.to_string())
    } else {
        // Parse data as u32 error code, default to 1000 (unknown error) if failed
        Err(data.parse::<u32>().unwrap_or(1000))
    };

    if invoke_callback(id, result) {
        true
    } else {
        log::warn!("[Apple] Callback not found for id={}", id);
        false
    }
}

/// Check if pull-down refresh is enabled for a specific page
pub fn is_pull_down_refresh_enabled(appid: &str, path: &str) -> bool {
    lxapp::is_pull_down_refresh_enabled(appid, path)
}

/// Notify that app entered foreground
/// Called from Swift when UIApplication receives willEnterForeground notification
pub fn on_app_show(lxappid: &str) {
    host_seen(lxappid, true);
}

/// Notify that app entered background
/// Called from Swift when UIApplication receives didEnterBackground notification
pub fn on_app_hide(lxappid: &str) {
    host_seen(lxappid, false);
}

fn host_seen(lxappid: &str, seen: bool) {
    match lxapp::try_get(lxappid) {
        Some(lxapp) if cfg!(target_os = "macos") => lxapp.host_window_seen(seen),
        _ => lxapp::notify_host_seen(lxappid, seen),
    }
}

/// Notify that the macOS host window presenting this app gained or lost input focus.
pub fn on_app_focus_change(lxappid: &str, focused: bool) {
    if let Some(lxapp) = lxapp::try_get(lxappid) {
        lxapp.set_host_window_focused(focused);
    }
}

/// Process-level foreground state, independent of which lxapp is current.
/// iOS reports it from its scene states; macOS never calls it. A nonzero
/// `grace_token` names a background task Swift began for this transition; it
/// is handed back once every `watch_foreground` callback for it has returned.
pub fn on_host_foreground_changed(foreground: bool, grace_token: u64) {
    if grace_token == 0 {
        crate::app::set_foreground(foreground);
        return;
    }
    crate::app::set_foreground_with_grace(foreground, move || {
        bridge::end_background_grace(grace_token);
    });
}

/// Notify that user captured a screenshot
/// Called from Swift when UIApplication receives userDidTakeScreenshot notification
pub fn on_user_capture_screen(lxappid: &str) {
    if let Some(lxapp) = lxapp::try_get(lxappid) {
        let _ = lxapp.appservice_notify(lxapp::AppServiceEvent::OnUserCaptureScreen, None);
    }
}

pub fn get_app_capabilities() -> u32 {
    crate::capabilities::app_capabilities()
}

pub fn is_webview_supported() -> bool {
    cfg!(feature = "webview")
}

pub fn should_enable_webview_debugging() -> bool {
    crate::should_enable_webview_debugging()
}

/// Get panels config as a JSON string.
/// Returns None if no panels are configured in app.json.
pub fn get_panels_config_json() -> Option<String> {
    crate::browser::panels_config_json()
}

/// Open a lxapp for a panel without pushing it to the navigation stack.
/// panel_id is used by Rust as the panel slot context for surface routing.
pub fn open_panel_lxapp(panel_id: &str, appid: &str, path: &str) {
    crate::browser::open_panel_lxapp(panel_id, appid, path);
}

pub fn get_terminal_backend_status_json() -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::backend_status_json()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        r#"{"backend":"alacritty","available":false,"status":"terminal runtime disabled"}"#
            .to_string()
    }
}

pub fn terminal_session_create(
    surface: &str,
    cols: u16,
    rows: u16,
    cwd: &str,
    shell: &str,
    restored: u64,
) -> u64 {
    #[cfg(feature = "terminal-runtime")]
    {
        let opening = crate::terminal::Opening {
            cwd: (!cwd.is_empty()).then(|| std::path::PathBuf::from(cwd)),
            shell: (!shell.is_empty()).then(|| shell.to_string()),
            restored: (restored != 0).then_some(restored),
        };
        crate::terminal::open_session(surface, cols, rows, opening)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (surface, cols, rows, cwd, shell, restored);
        0
    }
}

/// The names of the shells a tab can open with, as a JSON array.
pub fn terminal_shells() -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        let names: Vec<String> = lingxia_terminal::shells()
            .into_iter()
            .map(|shell| shell.name)
            .collect();
        serde_json::to_string(&names).unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    String::new()
}

/// The shell the user picked for a session, or nothing.
pub fn terminal_session_shell(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::session_shell(id).unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        String::new()
    }
}

/// The layout to open a surface with, as JSON, or nothing.
pub fn terminal_restore_layout(surface: &str) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::restore(surface)
            .and_then(|layout| serde_json::to_string(&layout).ok())
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = surface;
        String::new()
    }
}

/// Says which tabs and panes a surface has; nothing once the user closed it.
pub fn terminal_set_layout(surface: &str, layout: &str) {
    #[cfg(feature = "terminal-runtime")]
    match serde_json::from_str(layout) {
        Ok(layout) => crate::terminal::set_layout(surface, layout),
        Err(_) => crate::terminal::forget(surface),
    }

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = (surface, layout);
}

/// Saves the layouts: the app is about to quit.
pub fn terminal_save_layouts() {
    #[cfg(feature = "terminal-runtime")]
    crate::terminal::quit();
}

pub fn terminal_session_current_directory(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_current_directory(id)
            .and_then(|path| path.into_os_string().into_string().ok())
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        String::new()
    }
}

pub fn terminal_session_write(id: u64, input: &str) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_write(id, input)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, input);
        false
    }
}

/// What is left for the desktop to do after the session's new events, or empty.
pub fn terminal_session_requests(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        let requests = crate::terminal::take_requests(id);
        if requests == Default::default() {
            return String::new();
        }
        serde_json::to_string(&requests).unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        String::new()
    }
}

/// 0 if it was pasted, 1 if the user must confirm it first, 2 if the program takes no more input.
pub fn terminal_session_paste(id: u64, text: &str, confirmed: bool) -> u8 {
    #[cfg(feature = "terminal-runtime")]
    {
        let bracketed = lingxia_terminal::terminal_bracketed_paste(id);
        if !confirmed && !bracketed && lingxia_terminal::classify_paste(text).is_dangerous() {
            return 1;
        }
        let payload = lingxia_terminal::paste_payload(text, bracketed);
        if crate::terminal::terminal_write(id, &payload) {
            0
        } else {
            2
        }
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, text, confirmed);
        0
    }
}

pub fn terminal_session_read(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_read(id)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        String::new()
    }
}

pub fn terminal_session_frame(id: u64, since_generation: u64) -> bridge::TerminalFrameHandle {
    #[cfg(feature = "terminal-runtime")]
    {
        if let Some(view) = crate::terminal::terminal_frame_view(id, since_generation) {
            return bridge::TerminalFrameHandle {
                changed: view.changed,
                full_damage: view.full_damage,
                generation: view.generation,
                image_generation: view.image_generation,
                cols: view.cols,
                rows: view.rows,
                cells: view.cells as usize,
                cells_len: view.cells_len,
                text: view.text as usize,
                text_len: view.text_len,
                damage: view.damage as usize,
                damage_len: view.damage_len,
                default_fg: view.default_fg,
                default_bg: view.default_bg,
                cursor_col: view.cursor_col,
                cursor_row: view.cursor_row,
                cursor_visible: view.cursor_visible,
                cursor_style: view.cursor_style,
                cursor_blinking: view.cursor_blinking,
                cursor_color: view.cursor_color,
                application_cursor: view.application_cursor,
                bracketed_paste: view.bracketed_paste,
                alternate_screen: view.alternate_screen,
                scrollbar_total: view.scrollbar_total,
                scrollbar_offset: view.scrollbar_offset,
                scrollbar_len: view.scrollbar_len,
                first_line: view.first_line,
                exited: view.exited,
            };
        }
    }

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = since_generation;
    // A closed or unknown session: nothing to draw, and `exited` tells
    // the pane to tear down.
    let _ = id;
    bridge::TerminalFrameHandle {
        changed: false,
        full_damage: false,
        generation: 0,
        image_generation: 0,
        cols: 0,
        rows: 0,
        cells: 0,
        cells_len: 0,
        text: 0,
        text_len: 0,
        damage: 0,
        damage_len: 0,
        default_fg: 0,
        default_bg: 0,
        cursor_col: 0,
        cursor_row: 0,
        cursor_visible: false,
        cursor_style: 0,
        cursor_blinking: false,
        cursor_color: 0,
        application_cursor: false,
        bracketed_paste: false,
        alternate_screen: false,
        scrollbar_total: 0,
        scrollbar_offset: 0,
        scrollbar_len: 0,
        first_line: 0,
        exited: true,
    }
}

/// The directory that contains terminal configuration.
pub fn terminal_config_directory() -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::app_data_dir()
            .and_then(|dir| {
                crate::terminal::TerminalConfig::path(&dir)
                    .parent()
                    .map(std::path::Path::to_path_buf)
            })
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    String::new()
}

/// Colors for the chrome around a terminal, from the scheme in effect.
///
/// Derived in the shared configuration layer so the Windows host draws its
/// card from the same rule; the tab strip belongs to the terminal, not to the
/// app, so a theme change has to move it too.
pub fn terminal_surface_chrome() -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal_config::runtime::current_chrome_json()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    String::new()
}

pub fn terminal_config_generation() -> u64 {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::config_generation()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    0
}

pub fn terminal_visual_generation() -> u64 {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::visual_generation()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    0
}

pub fn terminal_current_config() -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::config_json()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    "{}".to_string()
}

pub fn terminal_refresh_appearance(system_is_dark: bool) {
    #[cfg(feature = "terminal-runtime")]
    crate::terminal::refresh_appearance_for_app(system_is_dark);

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = system_is_dark;
}

pub fn terminal_automation_publish_snapshot(surface_id: &str, snapshot_json: &str) -> bool {
    crate::terminal_automation::publish_snapshot(surface_id, snapshot_json)
}

pub fn terminal_automation_remove_workspace(surface_id: &str) {
    crate::terminal_automation::remove_workspace(surface_id);
}

pub fn terminal_automation_take_command(surface_id: &str) -> String {
    crate::terminal_automation::take_command(surface_id)
}

pub fn terminal_automation_complete_command(id: u64, ok: bool, payload: &str) -> bool {
    crate::terminal_automation::complete_command(id, ok, payload)
}

pub fn terminal_register_fonts(fonts_json: &str) {
    #[cfg(feature = "terminal-runtime")]
    {
        if let Ok(fonts) = serde_json::from_str::<Vec<crate::terminal::InstalledFont>>(fonts_json) {
            crate::terminal::set_installed_fonts(fonts);
        }
    }

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = fonts_json;
}

pub fn terminal_load_config(system_is_dark: bool) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        let config = crate::terminal::load_for_app(system_is_dark).unwrap_or_default();
        serde_json::to_string(&config).unwrap_or_else(|_| "{}".to_string())
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = system_is_dark;
        "{}".to_string()
    }
}

pub fn terminal_session_title_state(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_title_state_json(id)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        "{}".to_string()
    }
}

pub fn terminal_session_snapshot(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_snapshot(id)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        r#"{"cols":0,"rows":0,"lines":[],"cells":[],"cursor_row":0,"cursor_col":0,"cursor_visible":false,"application_cursor":false,"bracketed_paste":false,"alternate_screen":false,"scrollbar":null,"title":null,"generation":0,"exited":true}"#.to_string()
    }
}

pub fn terminal_session_exited(id: u64) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_exited(id)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        true
    }
}

pub fn terminal_session_resize(id: u64, cols: u16, rows: u16) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_resize(id, cols, rows)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, cols, rows);
        false
    }
}

pub fn terminal_session_resize_pixels(
    id: u64,
    cols: u16,
    rows: u16,
    cell_width: u16,
    cell_height: u16,
) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_resize_pixels(id, cols, rows, cell_width, cell_height)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, cols, rows, cell_width, cell_height);
        false
    }
}

pub fn terminal_session_image_snapshot(id: u64, since_generation: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_image_snapshot(id, since_generation)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, since_generation);
        "{}".to_string()
    }
}

pub fn terminal_session_search(
    id: u64,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        let options = lingxia_terminal::TerminalSearchOptions {
            case_sensitive,
            whole_word,
            regex,
        };
        lingxia_terminal::terminal_search_with(id, query, options, 10_000)
            .and_then(|results| serde_json::to_string(&results).ok())
            .unwrap_or_else(|| "{}".to_string())
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, query, case_sensitive, whole_word, regex);
        "{}".to_string()
    }
}

pub fn terminal_session_search_cancel(id: u64) {
    #[cfg(feature = "terminal-runtime")]
    crate::terminal::terminal_search_cancel(id);

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = id;
}

pub fn terminal_has_links() -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::has_links()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        false
    }
}

/// The link in a cell that the host opens: its `label` and `spans`, and the `target` to hand to
/// [`terminal_open_link`]. Empty without one. Reads the filesystem: never call it on the main
/// thread.
pub fn terminal_session_link_at(id: u64, line: i64, col: u16) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::terminal_link_at(id, line, col)
            .filter(|link| crate::terminal::is_link(&link.target))
            .and_then(|link| {
                let target = serde_json::to_string(&link.target).ok()?;
                Some(
                    serde_json::json!({
                        "target": target,
                        "label": link.target.label(),
                        "spans": link.spans,
                    })
                    .to_string(),
                )
            })
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, line, col);
        String::new()
    }
}

pub fn terminal_open_link(target: &str) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        serde_json::from_str(target).is_ok_and(|target| crate::terminal::open_link(&target))
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = target;
        false
    }
}

pub fn terminal_session_scroll_to_line(id: u64, line: i64) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::terminal_scroll_to_line(id, line)
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, line);
        false
    }
}

/// Text between two cells, by absolute line; the end column is exclusive.
pub fn terminal_session_text_in_range(
    id: u64,
    start_line: i64,
    start_col: u16,
    end_line: i64,
    end_col: u16,
) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::terminal_text_in_range(id, (start_line, start_col), (end_line, end_col))
            .map(|text| text.replace("\r\n", "\n"))
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, start_line, start_col, end_line, end_col);
        String::new()
    }
}

/// The start line and column, the end line and column, 1 for a block, and 1 if the text is to be
/// copied or 2 if not once the mode has ended.
#[cfg(feature = "terminal-runtime")]
fn copy_mode_view(view: Option<lingxia_terminal::CopyModeView>) -> Vec<i64> {
    let Some(view) = view else {
        return Vec::new();
    };
    let selected = view.selected;
    vec![
        selected.start.0,
        i64::from(selected.start.1),
        selected.end.0,
        i64::from(selected.end.1),
        i64::from(selected.block),
        match view.leave {
            None => 0,
            Some(lingxia_terminal::CopyModeLeave::Copy) => 1,
            Some(lingxia_terminal::CopyModeLeave::Cancel) => 2,
        },
    ]
}

/// Starts or ends the mode in which keys select text. Empty without the session.
pub fn terminal_session_toggle_copy_mode(id: u64) -> Vec<i64> {
    #[cfg(feature = "terminal-runtime")]
    return copy_mode_view(lingxia_terminal::terminal_toggle_copy_mode(id));

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        Vec::new()
    }
}

/// Empty outside of the copy mode.
pub fn terminal_session_copy_mode_key(id: u64, vk: u32, typed: &str, ctrl: bool) -> Vec<i64> {
    #[cfg(feature = "terminal-runtime")]
    return copy_mode_view(lingxia_terminal::terminal_copy_mode_key(
        id,
        vk,
        typed.chars().next(),
        ctrl,
    ));

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, vk, typed, ctrl);
        Vec::new()
    }
}

pub fn terminal_session_end_copy_mode(id: u64) {
    #[cfg(feature = "terminal-runtime")]
    lingxia_terminal::terminal_end_copy_mode(id);

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = id;
}

/// Whether the program asks for something it does not show, such as a password.
pub fn terminal_session_reads_password(id: u64) -> bool {
    #[cfg(feature = "terminal-runtime")]
    return lingxia_terminal::terminal_reads_password(id);

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        false
    }
}

/// The rows of the last frame to mark as commands that have ended, each with its color as RGBA in
/// the lower half.
pub fn terminal_session_marks(id: u64) -> Vec<u64> {
    #[cfg(feature = "terminal-runtime")]
    return lingxia_terminal::terminal_frame_marks(id)
        .into_iter()
        .map(|mark| u64::from(mark.row) << 32 | u64::from(mark.color))
        .collect();

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        Vec::new()
    }
}

/// Text in the columns from `start_col` up to `end_col` of the lines, a line each.
pub fn terminal_session_text_in_block(
    id: u64,
    start_line: i64,
    start_col: u16,
    end_line: i64,
    end_col: u16,
) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::terminal_text_in_block(id, (start_line, end_line), (start_col, end_col))
            .filter(|text| !text.trim().is_empty())
            .map(|text| text.replace("\r\n", "\n"))
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, start_line, start_col, end_line, end_col);
        String::new()
    }
}

/// Reports a mouse event at a viewport cell to a program that tracks the mouse, and returns
/// whether one does. `action`: 0 press, 1 release, 2 move; `button`: 0 none, 1 left, 2 middle,
/// 3 right.
#[allow(clippy::too_many_arguments)]
pub fn terminal_session_mouse(
    id: u64,
    action: u8,
    button: u8,
    col: u16,
    row: u16,
    shift: bool,
    alt: bool,
    ctrl: bool,
) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        use lingxia_terminal::{TerminalMouseAction, TerminalMouseButton, TerminalMouseEvent};
        let button = match button {
            1 => Some(TerminalMouseButton::Left),
            2 => Some(TerminalMouseButton::Middle),
            3 => Some(TerminalMouseButton::Right),
            _ => None,
        };
        let action = match (action, button) {
            (0, Some(button)) => TerminalMouseAction::Press(button),
            (1, Some(button)) => TerminalMouseAction::Release(button),
            (2, button) => TerminalMouseAction::Move(button),
            _ => return false,
        };
        lingxia_terminal::terminal_mouse_event(
            id,
            TerminalMouseEvent {
                action,
                col,
                row,
                shift,
                alt,
                ctrl,
            },
        )
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, action, button, col, row, shift, alt, ctrl);
        false
    }
}

/// Sends a key: `vk`, a Windows virtual-key code, or else the `character` it types, with `base`,
/// the one it types without modifiers. `kind`: 0 press, 1 repeat, 2 release.
#[allow(clippy::too_many_arguments)]
pub fn terminal_session_key(
    id: u64,
    vk: u32,
    character: u32,
    base: u32,
    us: u32,
    shift: bool,
    alt: bool,
    ctrl: bool,
    command: bool,
    kind: u8,
) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        use lingxia_terminal::TerminalKeyKind;

        let typed = |character| char::from_u32(character).filter(|character| *character != '\0');
        let event = lingxia_terminal::TerminalKeyEvent {
            vk,
            ctrl,
            shift,
            alt,
            // Control-Space types a NUL, which `base` tells from no character at all.
            character: typed(character).or((vk == 0 && base != 0).then_some('\0')),
            base: typed(base).filter(|_| vk == 0),
            us: typed(us),
            super_key: command,
            kind: match kind {
                1 => TerminalKeyKind::Repeat,
                2 => TerminalKeyKind::Release,
                _ => TerminalKeyKind::Press,
            },
        };
        lingxia_terminal::terminal_encode_key(id, event)
            .is_some_and(|input| crate::terminal::terminal_write(id, &input))
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, vk, character, base, us, shift, alt, ctrl, command, kind);
        false
    }
}

/// The exact-key modes the program turned on, 0 for none.
pub fn terminal_session_keyboard_flags(id: u64) -> u8 {
    #[cfg(feature = "terminal-runtime")]
    return lingxia_terminal::terminal_keyboard_flags(id);

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        0
    }
}

/// The program running in front of the shell, or empty.
/// How many milliseconds a blinking cursor stays as it is, negative while it does not show, and 0
/// once it stays lit.
pub fn terminal_cursor_blink(since_ms: u64) -> i64 {
    #[cfg(feature = "terminal-runtime")]
    {
        let (lit, left) =
            lingxia_terminal::cursor_blink(std::time::Duration::from_millis(since_ms));
        let left = left.map_or(0, |left| left.as_millis() as i64);
        if lit { left } else { -left }
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = since_ms;
        0
    }
}

/// The path of a dropped file as a shell reads it, and a space.
pub fn terminal_quoted_path(path: &str) -> String {
    #[cfg(feature = "terminal-runtime")]
    return lingxia_terminal::quoted_paths(&[path.to_string()], None);

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = path;
        String::new()
    }
}

/// First line, first column, last line and end column of the word or line at a cell, or empty.
pub fn terminal_session_unit_at(id: u64, line: i64, col: u16, whole_line: bool) -> Vec<i64> {
    #[cfg(feature = "terminal-runtime")]
    {
        use lingxia_terminal::TerminalSelectionUnit::{Line, Word};

        let unit = if whole_line { Line } else { Word };
        lingxia_terminal::terminal_unit_at(id, line, col, unit)
            .map(|(start, end)| vec![start.0, start.1.into(), end.0, end.1.into()])
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, line, col, whole_line);
        Vec::new()
    }
}

/// Does what needs no window. Returns false if the window has to act.
pub fn terminal_session_perform(id: u64, action: &str) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::TerminalAction::named(action)
            .is_some_and(|action| crate::terminal::perform(id, action))
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (id, action);
        false
    }
}

/// Whether a held key does it again.
pub fn terminal_action_repeats(action: &str) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::TerminalAction::named(action).is_some_and(|action| action.repeats())
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = action;
        false
    }
}

/// The keys to show for an action, such as `Cmd+Shift+C`, or empty.
pub fn terminal_shortcut_keys(action: &str) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::TerminalAction::named(action)
            .and_then(crate::terminal::shortcut_keys)
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = action;
        String::new()
    }
}

/// What the last command to finish printed.
pub fn terminal_session_command_output(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::terminal_command_output(id, None).unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        String::new()
    }
}

/// The rows on screen as text, for VoiceOver.
pub fn terminal_session_text_view(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::terminal_screen_text(id)
            .and_then(|screen| serde_json::to_string(&screen).ok())
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        String::new()
    }
}

/// The name of what this key does to the terminal itself, or empty.
pub fn terminal_shortcut(
    vk: u32,
    base: &str,
    shift: bool,
    alt: bool,
    ctrl: bool,
    command: bool,
) -> String {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::shortcut(vk, base.chars().next(), command, ctrl, alt, shift)
            .map(|action| action.name().to_string())
            .unwrap_or_default()
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (vk, base, shift, alt, ctrl, command);
        String::new()
    }
}

pub fn terminal_session_running_program(id: u64) -> String {
    #[cfg(feature = "terminal-runtime")]
    return lingxia_terminal::terminal_running_program(id).unwrap_or_default();

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
        String::new()
    }
}

/// Has `LxApp.terminalOutputReady` called whenever the session has output to read.
pub fn terminal_session_watch_output(id: u64) {
    #[cfg(feature = "terminal-runtime")]
    lingxia_terminal::terminal_set_output_waker(
        id,
        std::sync::Arc::new(move || self::bridge::terminal_output_ready(id)),
    );

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = id;
}

/// `modifiers`: 1 Shift, 2 Alt, 4 Control, added up.
pub fn terminal_session_scroll(
    id: u64,
    delta_rows: i32,
    delta_columns: i32,
    modifiers: u8,
    col: u16,
    row: u16,
    allow_application_input: bool,
) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::terminal_wheel(
            id,
            lingxia_terminal::TerminalWheel {
                rows: delta_rows,
                columns: delta_columns,
                col,
                row,
                shift: modifiers & 1 != 0,
                alt: modifiers & 2 != 0,
                ctrl: modifiers & 4 != 0,
                to_program: allow_application_input,
            },
        )
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (
            id,
            delta_rows,
            delta_columns,
            modifiers,
            col,
            row,
            allow_application_input,
        );
        false
    }
}

/// Says whether the user is in this terminal; a program that asked is told of changes.
pub fn terminal_session_set_focused(id: u64, focused: bool) {
    #[cfg(feature = "terminal-runtime")]
    lingxia_terminal::terminal_set_focused(id, focused);

    #[cfg(not(feature = "terminal-runtime"))]
    let _ = (id, focused);
}

pub fn terminal_session_close(id: u64) {
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal::close_session(id);
    }

    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = id;
    }
}

#[cfg(feature = "terminal-runtime")]
fn to_swift_sprite(
    info: lingxia_terminal::gpu::host::FfiSpriteInfo,
) -> bridge::TerminalGpuSpriteInfo {
    bridge::TerminalGpuSpriteInfo {
        status: info.status,
        colored: info.colored,
        u0: info.u0,
        v0: info.v0,
        u1: info.u1,
        v1: info.v1,
        left: info.left,
        top: info.top,
        width: info.width,
        height: info.height,
    }
}

#[cfg(not(feature = "terminal-runtime"))]
fn empty_swift_sprite() -> bridge::TerminalGpuSpriteInfo {
    bridge::TerminalGpuSpriteInfo {
        status: 0,
        colored: false,
        u0: 0.0,
        v0: 0.0,
        u1: 0.0,
        v1: 0.0,
        left: 0.0,
        top: 0.0,
        width: 0.0,
        height: 0.0,
    }
}

pub fn terminal_gpu_create_headless() -> u64 {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::create_headless()
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        0
    }
}

pub fn terminal_gpu_create_metal(layer_ptr: usize, width: u32, height: u32) -> u64 {
    #[cfg(all(feature = "terminal-runtime", target_vendor = "apple"))]
    {
        unsafe { lingxia_terminal::gpu::host::create_metal(layer_ptr, width, height) }
    }
    #[cfg(not(all(feature = "terminal-runtime", target_vendor = "apple")))]
    {
        let _ = (layer_ptr, width, height);
        0
    }
}

pub fn terminal_gpu_destroy(handle: u64) {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::destroy(handle);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = handle;
    }
}

pub fn terminal_gpu_resize(handle: u64, width: u32, height: u32) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::resize(handle, width, height)
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (handle, width, height);
        false
    }
}

pub fn terminal_gpu_prepare_frame(handle: u64) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::prepare_frame(handle)
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = handle;
        false
    }
}

pub fn terminal_gpu_reset_atlas(handle: u64) {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::reset_atlas(handle);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = handle;
    }
}

pub fn terminal_gpu_solid_uv(handle: u64) -> bridge::TerminalGpuSpriteInfo {
    #[cfg(feature = "terminal-runtime")]
    {
        to_swift_sprite(lingxia_terminal::gpu::host::solid_uv(handle))
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = handle;
        empty_swift_sprite()
    }
}

pub fn terminal_gpu_lookup_glyph(
    handle: u64,
    font_hash: u64,
    glyph: u16,
) -> bridge::TerminalGpuSpriteInfo {
    #[cfg(feature = "terminal-runtime")]
    {
        to_swift_sprite(lingxia_terminal::gpu::host::lookup_glyph(
            handle, font_hash, glyph,
        ))
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (handle, font_hash, glyph);
        empty_swift_sprite()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn terminal_gpu_insert_glyph(
    handle: u64,
    font_hash: u64,
    glyph: u16,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    colored: bool,
    pixels: &[u8],
) -> bridge::TerminalGpuSpriteInfo {
    #[cfg(feature = "terminal-runtime")]
    {
        to_swift_sprite(lingxia_terminal::gpu::host::insert_glyph(
            handle, font_hash, glyph, width, height, left, top, colored, pixels,
        ))
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (
            handle, font_hash, glyph, width, height, left, top, colored, pixels,
        );
        empty_swift_sprite()
    }
}

pub fn terminal_gpu_sprite_handles(scalar: u32) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::sprite_handles(scalar)
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = scalar;
        false
    }
}

pub fn terminal_gpu_sprite(
    handle: u64,
    scalar: u32,
    columns: u8,
    cell_width: f32,
    line_height: f32,
    baseline: f32,
) -> bridge::TerminalGpuSpriteInfo {
    #[cfg(feature = "terminal-runtime")]
    {
        to_swift_sprite(lingxia_terminal::gpu::host::get_or_draw_sprite(
            handle,
            scalar,
            columns,
            cell_width,
            line_height,
            baseline,
        ))
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (handle, scalar, columns, cell_width, line_height, baseline);
        empty_swift_sprite()
    }
}

pub fn terminal_gpu_upload_texture(
    handle: u64,
    width: u32,
    height: u32,
    pixels: &[u8],
    srgb: bool,
) -> u64 {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::upload_texture(handle, width, height, pixels, srgb)
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (handle, width, height, pixels, srgb);
        0
    }
}

pub fn terminal_gpu_remove_texture(handle: u64, texture_id: u64) {
    #[cfg(feature = "terminal-runtime")]
    {
        lingxia_terminal::gpu::host::remove_texture(handle, texture_id);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (handle, texture_id);
    }
}

pub fn terminal_gpu_present(
    handle: u64,
    clear_rgb: u32,
    quads_ptr: usize,
    quads_len: usize,
    batches_ptr: usize,
    batches_len: usize,
) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        unsafe {
            lingxia_terminal::gpu::host::present(
                handle,
                clear_rgb,
                quads_ptr,
                quads_len,
                batches_ptr,
                batches_len,
            )
        }
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (
            handle,
            clear_rgb,
            quads_ptr,
            quads_len,
            batches_ptr,
            batches_len,
        );
        false
    }
}

#[allow(clippy::too_many_arguments)]
pub fn terminal_gpu_capture_bgra(
    handle: u64,
    width: u32,
    height: u32,
    clear_rgb: u32,
    quads_ptr: usize,
    quads_len: usize,
    batches_ptr: usize,
    batches_len: usize,
) -> bridge::TerminalGpuCaptureView {
    #[cfg(feature = "terminal-runtime")]
    {
        let view = unsafe {
            lingxia_terminal::gpu::host::capture_bgra(
                handle,
                width,
                height,
                clear_rgb,
                quads_ptr,
                quads_len,
                batches_ptr,
                batches_len,
            )
        };
        bridge::TerminalGpuCaptureView {
            ok: view.ok,
            ptr: view.ptr,
            len: view.len,
            width: view.width,
            height: view.height,
        }
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (
            handle,
            width,
            height,
            clear_rgb,
            quads_ptr,
            quads_len,
            batches_ptr,
            batches_len,
        );
        bridge::TerminalGpuCaptureView {
            ok: false,
            ptr: 0,
            len: 0,
            width: 0,
            height: 0,
        }
    }
}

pub fn browser_system_pages_enabled() -> bool {
    lingxia_host_config::browser_system_pages_enabled()
}

pub fn browser_reopen_closed_tab() -> String {
    #[cfg(feature = "browser-runtime")]
    return ffi_catch_unwind!("browser_reopen_closed_tab", String::new(), || {
        lingxia_browser::reopen_closed(None).unwrap_or_default()
    });
    #[cfg(not(feature = "browser-runtime"))]
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_settings_click_accepts_every_resolved_destination_variant() {
        let resolutions = [
            crate::SettingsDestinationResolution::ControlAppPage {
                app_id: "control".to_string(),
                session_id: 1,
            },
            crate::SettingsDestinationResolution::BrowserControlPage {
                app_id: "app.lingxia.browser".to_string(),
                session_id: 2,
            },
            crate::SettingsDestinationResolution::NativeAction {
                action_id: "preferences".to_string(),
            },
        ];
        for resolution in resolutions {
            assert!(present_settings_destination_resolution(Ok(resolution)));
        }
    }

    #[test]
    fn static_settings_click_reports_missing_destination_as_failure() {
        assert!(!present_settings_destination_resolution(Err(
            crate::SettingsDestinationResolveError::NotConfigured
        )));
    }
}
