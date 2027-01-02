#![cfg_attr(not(feature = "js-appservice"), allow(dead_code, unused_imports))]
// Helpers shared with WebView pages (scripts, policies) stay compiled without them.
#![cfg_attr(not(feature = "webview"), allow(dead_code))]

mod appservice;
mod archive;
/// Shared automation lower half for devtool handlers and `lx.automation()`.
#[cfg(feature = "automation")]
pub mod automation;
pub(crate) mod bridge;
mod cache;
mod delegate;
/// Simulated-device control shared by the devtool and `lx.automation()`.
pub mod device;
/// A test run's view of Logic's toasts, modals and action sheets.
pub mod dialogs;
mod error;
mod executor;
pub mod feedback;
pub mod file_handle_store;
pub mod host;
pub mod lifecycle;
pub mod log {
    pub use lingxia_log::{LogLevel, LogMessage, LogProvider};
}
#[cfg(feature = "js-appservice")]
pub mod lx;
mod lxapp;
mod native_authority;
mod native_component;
pub mod nav_queue;
pub mod network_access;
mod page;
pub(crate) mod plugin;
#[doc(hidden)]
pub mod plugin_install_error;
pub mod provider;
mod route;
mod sensors;
pub use sensors::{SensorCaller, SensorOrigin, restrict_sensors};
pub mod startup;
/// Host-published terminal workspace state for trusted automation drivers.
pub mod terminal_automation;
#[cfg(feature = "test-utils")]
mod test_authority_harness;

/// Page views stay requested with no native UI on this thread until the guard drops, a GPU
/// page's as a WebView's; the fake platform answers the rest of a lifecycle test.
#[cfg(test)]
pub(crate) fn headless_views() -> impl Sized {
    struct Held<W> {
        _webviews: W,
    }
    impl<W> Drop for Held<W> {
        fn drop(&mut self) {
            GPU_VIEWS_HELD.set(false);
        }
    }
    GPU_VIEWS_HELD.set(true);
    Held {
        #[cfg(not(any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_env = "ohos"
        )))]
        _webviews: lingxia_webview::headless_creation(),
        #[cfg(any(
            target_os = "android",
            target_os = "ios",
            target_os = "macos",
            target_env = "ohos"
        ))]
        _webviews: (),
    }
}
#[cfg(test)]
thread_local! {
    /// Whether [`headless_views`] holds this thread's GPU views, which fail at once without a factory.
    pub(crate) static GPU_VIEWS_HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
mod preflight;
#[cfg(all(feature = "test-utils", feature = "js-appservice"))]
pub mod test_context;
mod update;
#[cfg(feature = "webview")]
mod web_navigation;

/// SDK/runtime version of lingxia-lxapp.
/// This is used for update compatibility checks and can be reported to update services.
pub const SDK_RUNTIME_VERSION: &str = env!("CARGO_PKG_VERSION");

pub use appservice::event_bus::{
    APPEARANCE_CHANGE_EVENT, BROWSER_TAB_CLOSED_EVENT, DEVICE_REGION_CHANGE_EVENT,
    DISPLAY_LANGUAGE_CHANGE_EVENT, DISPLAY_LANGUAGE_STATE_CHANGE_EVENT,
    HOST_APPEARANCE_CHANGE_EVENT, HOST_CONTRAST_CHANGE_EVENT, NAV_CURRENT_CHANGE_EVENT,
    publish_app_event, publish_page_event,
};
#[cfg(feature = "js-appservice")]
pub use appservice::event_bus::{
    AppHandlerUnsub, HandlerToken, app_handler_unsub, register_app_handler, register_page_handler,
    unregister_app_handler, unregister_app_handler_token, unregister_page_handler,
};
#[cfg(feature = "js-appservice")]
pub use appservice::{
    PageSvc, install_system_intl, lx_error_classes, register_logic_visibility_observer,
};
pub use cache::product::{
    ClearReport as ProductCacheClearReport, VIEW_PIPELINES_DIR, clear as clear_product_cache,
    usage_bytes as product_cache_usage_bytes,
};
pub use cache::touch_access_time;
pub use delegate::{LxAppDelegate, LxAppUiEventResult, LxAppUiEventType};
pub use error::EvalError;
#[cfg(feature = "js-appservice")]
pub use error::{error_data_from_json, rong_error};
pub use lifecycle::{AppServiceEvent, AppServiceEventReason, PageLifecycleEvent};
pub use lingxia_platform::traits::ui::WindowChrome;
pub use lingxia_surface;
pub use lingxia_surface::{FloatDismiss, SurfaceInteraction};
pub use lingxia_update::default_channel;
pub use lingxia_update::{
    Channel, PluginVersionReq, RuntimeCompatibilityError, SemanticVersion, Version, VersionError,
};
pub use lxapp::app_display;
/// Host-owned data-root override for isolated test runs. Not an lxapp API.
#[doc(hidden)]
pub use lxapp::data_profile;
pub use lxapp::device_region::{
    DeviceRegion, device_region, device_region_snapshot, update_device_region,
    weekday_from_sunday_first,
};
#[cfg(feature = "js-appservice")]
pub use lxapp::plugin_page;
#[cfg(feature = "dev")]
pub use lxapp::set_dev_bundle_preparer;
pub use lxapp::set_num_workers;
pub use lxapp::{
    AppSessionClass, BROWSER_SYSTEM_APP_ID, BrowserStartInstance, CloseReason,
    CreatePageInstanceRequest, CreatedPageInstance, DisplayLanguageEffectiveSource,
    DisplayLanguageEffectiveUpdate, DisplayLanguagePreference, DisplayLanguageSessionOwner,
    DisplayLanguageState, DisplayLanguageStateUpdate, HOST_SURFACE_OWNER_APP_ID,
    HostAppearanceState, HostAppearanceUpdate, HostMainSurfaceRegistration,
    HostSurfaceMenuExecution, LXAPP_MORE_ACTION_LIMIT, LanguageTag, LxApp, LxAppMoreAction,
    LxAppMoreActions, LxAppOpenRegion, LxAppRuntimeInfo, LxAppRuntimePageInfo,
    LxAppRuntimeSurfaceInfo, LxAppSecurityPrivilege, ManagedNativeSurface, ModalPickerGuard,
    PageDefinition, PageInstanceEvent, PageInstanceRuntimeInfo, PageNamedBy, PageOwner,
    PageQueryInput, PageSurface, PageSurfaceRequest, PageSurfaceTarget, PageTarget, PageWebView,
    PluginFlowResult, PresentationKind, ResolvedPage, SceneId, ShellPresence, ShellPresentation,
    ShellSurfaceIdentity, SurfaceKind, SurfacePosition, SurfaceRole,
    add_display_language_effective_listener, await_page_webview, await_page_webview_then,
    begin_display_language_test_run, block_lxapp_admission, browser_main_surface_id,
    browser_main_tab_id, bundled_lxapp_asset_available,
    clear_active_display_language_session_override, clear_display_language_session_override,
    close_lxapp,
    config::LxAppInfo,
    create_page_instance, display_language, display_language_preferences, display_language_state,
    display_language_state_update, display_right_to_left, dispose_page_instance,
    dispose_page_instance_by_id, drain_lxapps, end_display_language_test_run, ensure_builtin_lxapp,
    ensure_control_lxapp, ensure_control_surface_lxapp, ensure_host_surface_owner, ensure_lxapp,
    ensure_lxapp_ready, ensure_ordinary_app_target, ensure_version_ready, find_page_by_instance_id,
    find_page_by_webtag, get_current_lxapp, get_platform, host_appearance_dark,
    host_appearance_state, host_appearance_update, host_class, init, initialize_display_language,
    initialize_host_appearance, install_display_language_session_override, installed_lxapp_path,
    is_declared_icon_reference, is_dev_bundle_appid, is_dev_session, is_host_bundled_lxapp,
    is_public_network_address, is_pull_down_refresh_enabled, keep_responsive_for_development,
    list_lxapps, mark_lxapp_active, navbar, next_surface_context_revision, notify_host_seen,
    notify_lxapp_host_visibility, notify_lxapp_host_visibility_by_session,
    notify_page_host_visibility, notify_page_host_visibility_by_webtag, notify_page_instance,
    notify_page_instance_by_id, observe_display_language_state, observe_host_appearance,
    on_low_memory, open_control_lxapp_page, open_control_surface_lxapp_page, open_lxapp,
    open_lxapp_in_region, open_region, page_chrome, refresh_auto_appearances,
    refresh_display_language_system, refresh_host_appearance_system, register_builtin_asset_bundle,
    register_dev_bundle_source, register_runner_host, register_surface_active_main_observer,
    register_surface_close_observer, register_surface_context_observer,
    register_surface_context_snapshot, register_surface_visibility_observer,
    register_synthetic_lxapp,
    registry::{
        LxAppIcon, display_icon as lxapp_display_icon, display_name as lxapp_display_name,
        display_status as lxapp_registry_status, ensure_open_allowed,
        notify_open_blocked as notify_lxapp_open_blocked,
        refresh_registry as refresh_lxapp_registry, registry_unavailable_status,
        set_open_blocked_listener as set_lxapp_open_blocked_listener,
        set_registry_change_listener as set_lxapp_registry_change_listener,
    },
    release_retained_surfaces, reopen_in_place, resolve_open_channel, restart_lxapp,
    resume_lxapp_admission, set_app_in_front, set_display_language_preference,
    set_display_language_preference_in, set_host_appearance_preference, shell_presence,
    shell_surface_key, show_lxapp_in_region, shutdown_lxapps_except, someone_looks_on,
    subscribe_display_language_effective, subscribe_display_language_state, tabbar,
    terminate_lxapp, theme_for, try_get, uninstall_lxapp,
};
pub use lxapp::{
    ContrastPreference, HostContrastUpdate, host_contrast_update, initialize_host_contrast,
    set_host_contrast_preference, set_system_high_contrast, system_high_contrast,
};
pub use lxapp::{host_theme, theme};
#[doc(hidden)]
pub use native_authority::NativeControlPlaneAuthority;
pub use native_component::{NativeComponentHost, register_native_component_host};
pub use page::config::{OrientationConfig, PageOrientation, PageRenderer};
#[cfg(feature = "webview")]
pub use page::embedded_document::{
    BlockedLoad, BlockedLoadHandler, BlockedReason, EmbedDocumentMessage, EmbeddedDocument,
    EmbeddedDocumentOptions, EmbeddedErrorCode, EmbeddedSourceError, OpenEmbeddedError, Reloaded,
};
#[cfg(feature = "webview")]
pub use page::screen::{DocumentSnapshot, DocumentStatus};
#[cfg(feature = "webview")]
pub use page::web_flow;
pub use page::{
    GpuBridgeError, GpuChunkReader, GpuFileSource, GpuHandlerFailure, GpuPageView,
    GpuPageViewFactory, GpuPatchOp, GpuStateSignal, GpuStateWrite, GpuViewCreation, GpuViewEvent,
    GpuViewGeneration, GpuViewMessage, PageViewEnvironment, register_gpu_page_view_factory,
};
pub use page::{
    LeaveReason, NavigationType, PageAutomationState, PageInstance, PageInstanceId, PageVisit,
    PageWebViewAwait, register_page_resolver, resolve_page_path, set_relaunch_observer,
};
pub use page::{
    hold_launch_window, home_failed_to_render, release_launch_hold, set_launch_reveal_gate,
};
pub use page::{reapply_dev_page_config, reload_dev_web_pages, show_dev_problems};
pub use plugin::{
    build_plugin_page_path, clear_dev_plugin_sources_for_app, parse_plugin_page_path,
    parse_plugin_url, register_dev_plugin_source,
};
pub use provider::{
    BoxFuture, FingerprintProvider, LxAppChannel, LxAppNetworkPermission, LxAppPermissions,
    LxAppRegistryInfo, LxAppRegistryProvider, LxAppRegistryRequest, LxAppStatus, LxAppUpdateQuery,
    NoOpProvider, Provider, ProviderError, ProviderErrorCode, PushNotificationProvider,
    UpdateAuthentication, UpdatePackageInfo, UpdateProvider, UpdateTarget,
    register_lxapp_registry_provider, register_provider,
};
pub use startup::{
    LxAppStartupOptions, append_page_query, parse_channel, parse_optional_channel,
    parse_requested_channel,
};
pub use update::{
    DownloadedUpdateInfo, OtaUpdateTarget, UpdateManager, ensure_first_install,
    ensure_target_version_ready, prepare_lxapp_open, schedule_lxapp_update_check,
};
#[cfg(feature = "webview")]
pub use web_navigation::{
    url_surface_dialog_closed, url_surface_dialog_title, url_surface_keep_site_answer,
    url_surface_loads, url_surface_person_acted, url_surface_site_answer, web_content_may_not_open,
};

// Re-export for internal crate usage
pub(crate) use provider::get_provider;

/// What a WebView-only operation answers in a build without the `webview` feature.
#[cfg(not(feature = "webview"))]
pub(crate) fn webview_unsupported(what: &str) -> lingxia_error::Error {
    lingxia_error::Error::not_supported(format!(
        "{what} needs WebView support, which this build leaves out"
    ))
}

pub fn js_appservice_supported() -> bool {
    cfg!(feature = "js-appservice")
}

pub fn js_lxapp_supported() -> bool {
    js_appservice_supported()
}

#[doc(hidden)]
pub mod __private {
    pub use crate::preflight::register_view_reader;
    pub use lingxia_log::{LogBuilder, LogLevel, LogTag};

    tokio::task_local! {
        pub static ON_NETWORK_NEEDED: Box<dyn Fn() + Send>;
    }

    // Logic can need a page to finish the very decision the opener is waiting for.
    pub fn wait_for_presentation(app: &crate::LxApp) -> Option<impl Future<Output = bool> + use<>> {
        let opening = wait_for_first_page(app)?;
        app.launch_gate.needs_page();
        Some(opening)
    }

    pub fn deciding_first_page(app: &crate::LxApp) -> bool {
        app.launch_gate.deciding()
    }

    pub fn wait_for_first_page(app: &crate::LxApp) -> Option<impl Future<Output = bool> + use<>> {
        if app.status() != crate::lxapp::LxAppSessionStatus::Opening {
            return None;
        }
        let app = app.clone_arc();
        Some(async move { app.takes_pages().await })
    }

    pub fn declare_home_start(home: &crate::LxApp, options: &crate::LxAppStartupOptions) {
        declare_start(&home.platform, &home.appid, options);
    }

    /// The lxapp may be installed later.
    pub fn declare_start(
        platform: &std::sync::Arc<lingxia_platform::Platform>,
        appid: &str,
        options: &crate::LxAppStartupOptions,
    ) {
        crate::lxapp::declare_start(platform, appid, options.clone());
    }
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        $crate::__private::LogBuilder::new(
            $crate::__private::LogTag::Native,
            format!($($arg)*),
        )
    };
}

#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => {
        $crate::__private::LogBuilder::new(
            $crate::__private::LogTag::Native,
            format!($($arg)*),
        )
        .with_level($crate::__private::LogLevel::Warn)
    };
}

#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => {
        $crate::__private::LogBuilder::new(
            $crate::__private::LogTag::Native,
            format!($($arg)*),
        )
        .with_level($crate::__private::LogLevel::Error)
    };
}

#[macro_export]
macro_rules! debug {
    ($($arg:tt)*) => {
        $crate::__private::LogBuilder::new(
            $crate::__private::LogTag::Native,
            format!($($arg)*),
        )
        .with_level($crate::__private::LogLevel::Debug)
    };
}

#[macro_export]
macro_rules! verbose {
    ($($arg:tt)*) => {
        $crate::__private::LogBuilder::new(
            $crate::__private::LogTag::Native,
            format!($($arg)*),
        )
        .with_level($crate::__private::LogLevel::Verbose)
    };
}
