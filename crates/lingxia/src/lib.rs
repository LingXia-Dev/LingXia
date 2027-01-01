//! LingXia host framework entry crate.
//!
//! Use this crate from native host apps and native Rust libraries. It provides:
//!
//! - platform bootstrap and FFI entry points for Android, Apple platforms
//!   (iOS and macOS), HarmonyOS, and Windows;
//! - the [`native`] macro for page-facing Rust APIs;
//! - host addon and route registration through [`host!`] and [`HostAddon`];
//! - native service APIs such as [`app`], [`device`], [`wifi`], [`media`], [`task`],
//!   and [`update`];
//! - optional JS AppService extension APIs under [`js`] when the `standard`
//!   feature is enabled;
//! - optional devtool helpers under `dev` when the `devtool` feature is
//!   enabled.
//!
//! Most applications should depend on `lingxia` rather than lower-level crates
//! such as `lingxia-lxapp`. Lower-level crates remain available for runtime
//! internals and advanced integrations.

extern crate self as lingxia;

pub use host_addon::Host;
pub use host_addon::{
    __HostAddonIs, __local_control_at_launch, __register_host, HostAddon, register_host_addon,
};
pub use lingxia_native_macros::FromLxApp;
pub use lingxia_native_macros::NativeError;
#[doc(hidden)]
pub use lingxia_native_macros::framework_native;
pub use lingxia_native_macros::native;
pub use lingxia_native_macros::route_defaults;
pub use lingxia_native_macros::routes;
pub use lingxia_platform::sensors::Kind as SensorKind;
pub use lxapp::host::NativeDevtoolsAuthority;
pub use lxapp::host::NativeHostRuntimeAuthority;
pub use lxapp::{SensorCaller, SensorOrigin, restrict_sensors};

// The framework routes the facade serves every host (`serviceEnv.*`).
lingxia::routes!();

pub use host_addon::LogicLauncher;
pub use lxapp::PageVisit;
pub use lxapp::host;
/// Cancels a [`LogicFunction::call`]; clone it to share one cancel among calls.
#[cfg(feature = "standard")]
pub use lxapp::host::CancellationToken;
pub use lxapp::host::{
    ChannelContext, ChannelMessage, Ext, Extension, ExtensionContext, FromLxApp, LxAppState,
    PageState, PlatformChannel, Progress,
};
#[cfg(feature = "standard")]
pub use lxapp::host::{LogicCallError, LogicFunction, LogicLease};
/// This native extension's id, as its `[package.metadata.lingxia.extension]` declares it; only
/// inside an extension crate, whose build script sets it. For [`Ext::acquire`] from the
/// extension's own Rust API:
///
/// ```ignore
/// pub async fn open() -> lingxia::Result<lingxia::Ext<Indexer>> {
///     lingxia::Ext::acquire(lingxia::extension_id!()).await
/// }
/// ```
#[macro_export]
macro_rules! extension_id {
    () => {
        env!(
            "LINGXIA_EXTENSION_ID",
            "lingxia::extension_id!() is only for a native extension crate: one with [package.metadata.lingxia.extension] whose build.rs calls lingxia_native_codegen::build()"
        )
    };
}

/// Mark a development Runner host before SDK initialization.
pub use lxapp::register_runner_host;
// Required by expansions of `#[lingxia::native]`; host applications should
// receive it through macro-generated parameters rather than orchestrate it.
pub use lingxia_host_config::SettingsDestination;
#[doc(hidden)]
pub use lxapp::AppSessionClass;
pub use lxapp::{
    FloatDismiss, LxApp, LxAppSecurityPrivilege, PageQueryInput, PageSurface, PageSurfaceRequest,
    PageSurfaceTarget, SurfaceInteraction, SurfaceKind, SurfacePosition, SurfaceRole, WindowChrome,
};

/// Result of successfully initializing a LingXia host runtime.
///
/// A browser-only host is valid without a configured lxapp; callers can inspect
/// [`RuntimeInfo::lxapp_id`] when their launch policy requires one.
#[derive(Clone)]
pub struct RuntimeInfo {
    lxapp_id: Option<String>,
    terminal_authority: std::sync::Arc<lxapp::terminal_automation::TerminalAutomationAuthority>,
}

impl RuntimeInfo {
    pub(crate) fn new(
        lxapp_id: Option<String>,
        terminal_authority: lxapp::terminal_automation::TerminalAutomationAuthority,
    ) -> Self {
        Self {
            lxapp_id,
            terminal_authority: std::sync::Arc::new(terminal_authority),
        }
    }

    /// The configured launch lxapp id, when this host has one.
    pub fn lxapp_id(&self) -> Option<&str> {
        self.lxapp_id.as_deref()
    }

    /// Consumes the snapshot and returns its configured launch lxapp id.
    pub fn into_lxapp_id(self) -> Option<String> {
        self.lxapp_id
    }

    /// Native terminal authority for this exact successfully bootstrapped host.
    /// The capability is available only through this runtime handle; there is
    /// no process-global getter.
    #[doc(hidden)]
    pub fn terminal_automation_authority(
        &self,
    ) -> lxapp::terminal_automation::TerminalAutomationAuthority {
        self.terminal_authority.as_ref().clone()
    }

    /// Resolve the sealed host Settings destination through this initialized
    /// platform runtime handle. There is no process-global safe entrypoint.
    pub fn resolve_settings_destination(
        &self,
    ) -> std::result::Result<SettingsDestinationResolution, SettingsDestinationResolveError> {
        settings_destination::resolve_settings_destination()
    }

    /// Opens a browser system page (`settings`, `downloads`, …) as its control surface.
    #[doc(hidden)]
    pub fn open_browser_system_page(
        &self,
        page: &str,
        query: Option<&serde_json::Value>,
    ) -> crate::Result<()> {
        crate::browser::open_system_page(page, query)
    }
}

impl std::fmt::Debug for RuntimeInfo {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RuntimeInfo")
            .field("lxapp_id", &self.lxapp_id)
            .finish_non_exhaustive()
    }
}

impl PartialEq for RuntimeInfo {
    fn eq(&self, other: &Self) -> bool {
        self.lxapp_id == other.lxapp_id
            && std::sync::Arc::ptr_eq(&self.terminal_authority, &other.terminal_authority)
    }
}

impl Eq for RuntimeInfo {}

/// Explicitly installed realtime capture providers. Only compiled when the
/// host declared capture; the contract is never a `Host` supertrait.
#[cfg(feature = "realtime-capture")]
pub mod capture;

/// Isolated host-owned automation programs for trusted Agent-style products.
#[cfg(feature = "automation-runtime")]
pub mod automation_runtime {
    pub use lingxia_automation::runtime::*;
}

/// The product acting as its own command line.
///
/// One binary is the app when the OS launches it and the command line when
/// someone types it, which is what keeps the two from ever being different
/// versions of each other.
pub mod product_cli;

/// Host app metadata, state-path helpers, and lifecycle helpers.
pub mod app;
mod terminal_automation;
/// Route tests on plain `cargo test`: [`test_host!`] gives a [`testing::TestHost`].
#[cfg(feature = "testing")]
pub mod testing;

/// The platform side of native extension calls, for a host that answers them in Rust.
pub mod extension_platform {
    pub use lingxia_platform::extension_channel::{PlatformFailure, handle};
}
pub use app::{home_app_id, lingxia_id, product_version};
pub use lxapp::lingxia_surface::SizeClass;
/// Where an lxapp is presented (main or aside) and whether the user can see
/// it there, read from the window's surface graph at call time.
pub use lxapp::{LxAppOpenRegion, ShellPresence, ShellPresentation, shell_presence};
mod applink;
/// Host assets packaged by the CLI (`assets:` in `lingxia.yaml`).
pub mod assets;
mod bootstrap;
mod capabilities;
pub mod splash;
/// What a development host calls: the dev session's bundles, and the
/// simulated device. The devtool commands themselves are implemented in
/// `lingxia-control-runtime`.
#[cfg(feature = "devtool")]
pub mod dev {
    pub use crate::applink::inject as inject_applink;
    pub use crate::devtool::prepare_dev_bundles;
    pub use crate::devtool::{
        Appearance, Contrast, DevBundleAuth, DevBundleEndpoint, DeviceChange, DeviceController,
        DeviceEntry, DevicePostureEntry, DeviceState, LxAppDevConfig, LxAppDevIdentity,
        active_bundle_endpoint, adaptive_device_target, apply_dev_theme, connect_dev_server,
        dev_session_connected, device_get, device_list, device_set, hot_swap_gpu_pages,
        install_lxapp_dev_config, install_lxapp_dev_config_from_env,
        lxapp_dev_page_input_supported, register_device_controller, reload_web_pages,
        set_active_bundle_endpoint, show_dev_problems, sync_dev_bundle, view_wire,
    };
    pub use lxapp::device::{request_device_change, request_device_set};
}
/// Device identity, screen geometry, vibration, and system-setting APIs.
pub mod device;
#[cfg(feature = "devtool")]
mod devtool;
mod error;
#[cfg(all(
    feature = "standard",
    any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows"
    )
))]
mod feedback;
/// File dialogs and host file-manager integrations.
pub mod file;
#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_env = "ohos",
    target_os = "windows",
    test
))]
mod gpu_page;
mod host_addon;
/// Built-in Runner Inspector telemetry hub and GPU page controller (`devtool` only).
#[cfg(all(
    feature = "devtool",
    any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows"
    )
))]
pub mod inspector;
/// Geolocation APIs.
pub mod location;
mod logging;
/// Media, camera, scanner, and media-preview helpers.
pub mod media;
/// Internal navigation routes and the target every entry point resolves to.
pub mod navigation;
/// Network status and change subscriptions.
pub mod network;
/// The desktop media preview, drawn on the window overlay surface.
#[cfg(all(
    feature = "standard",
    any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows"
    )
))]
mod preview;
/// Provider traits and registration helpers.
pub mod provider;
mod runtime;
mod settings_destination;
mod settings_target;
pub(crate) mod shell;
pub use settings_destination::{
    NativeSettingsActionRegistrar, SettingsDestinationResolution, SettingsDestinationResolveError,
};
pub use settings_target::{
    SealedNativeActionRegistry, StaticSettingsTargetCatalog, StaticSettingsTargetError,
    ValidatedStaticSettingsTargets, static_settings_destination,
};
/// Shared async task helpers backed by LingXia's global executor.
pub mod task;
#[cfg(feature = "terminal-runtime")]
#[path = "terminal_config.rs"]
mod terminal_config_impl;

/// Runs a future on LingXia's runtime, from any phase of the process.
///
/// This is the host addon's one way to hand work to LingXia: safe even
/// before the runtime is initialized (e.g. inside `HostAddon::before_init`)
/// — early work is queued and starts right after initialization. For handles, joins, and blocking work inside
/// already-running runtime code, use [`task`].
pub fn spawn<F>(future: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    task::spawn_or_defer(future);
}

mod terminal_hooks;
mod terminal_links;
#[cfg(feature = "terminal-runtime")]
mod terminal_sessions;

/// Terminal links, and backend status and integration helpers.
///
/// The link types are there in every build, so a host for several platforms registers its links
/// without a `cfg`.
pub mod terminal {
    #[cfg(feature = "terminal-runtime")]
    pub use crate::terminal_config_impl::{
        app_data_dir, apply_theme, current_json as config_json, generation as config_generation,
        installed_fonts, load as load_config, load_for_app, refresh_appearance_for_app,
        set_installed_fonts, shortcut, visual_generation,
    };
    #[cfg(feature = "terminal-runtime")]
    #[doc(hidden)]
    pub use crate::terminal_config_impl::{perform, shortcut_keys};
    pub use crate::terminal_hooks::{
        ClipboardWrite, CommandFinished, Hooks, Launch, Notification, Program, ProgramState,
        ProgramStatus, Session,
    };
    #[cfg(feature = "terminal-runtime")]
    #[doc(hidden)]
    pub use crate::terminal_hooks::{
        Opening, Requests, close_session, open_session, session_shell, take_requests,
    };
    pub use crate::terminal_links::{DirectoryLink, FileLink, Links, UrlLink};
    #[cfg(feature = "terminal-runtime")]
    #[doc(hidden)]
    pub use crate::terminal_links::{has_links, is_link, open_link};
    #[cfg(feature = "terminal-runtime")]
    #[doc(hidden)]
    pub use crate::terminal_sessions::{Layout, Node, Tab, forget, quit, restore, set_layout};
    #[cfg(feature = "terminal-runtime")]
    pub use lingxia_terminal::{
        BackendStatus, FrameCell, RowDamage, TerminalBackend, TerminalCell, TerminalFrame,
        TerminalFrameView, TerminalSessionSpec, TerminalSnapshot, TerminalTheme, backend_available,
        backend_status, backend_status_json, terminal_close, terminal_create, terminal_create_at,
        terminal_create_with_spec, terminal_current_directory, terminal_exited,
        terminal_frame_view, terminal_image_snapshot, terminal_read, terminal_resize,
        terminal_resize_pixels, terminal_scroll, terminal_scroll_to_line, terminal_search,
        terminal_search_cancel, terminal_set_theme, terminal_set_theme_all, terminal_snapshot,
        terminal_snapshot_data, terminal_title_state_json, terminal_write,
    };
    #[cfg(feature = "terminal-runtime")]
    pub use lingxia_terminal_config::{
        FontConfig, InstalledFont, ResolvedFont, TerminalAction, TerminalConfig, ThemeConfig,
        ThemeDetails, ThemeStore, resolve_font,
    };
}
/// A page of a plugin over every lxapp, opened by native code.
#[cfg(feature = "standard")]
pub mod plugin_page;
/// Host app update helpers and update event types.
pub mod update;
/// Sign-in, payment or consent at an outside site, ended by a callback URL.
#[cfg(feature = "webview")]
pub mod web_flow;
#[cfg(all(
    feature = "webview",
    any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos"
    )
))]
mod webview_error;
/// Wi-Fi control, scanning, and state subscriptions.
pub mod wifi;

pub use error::{Error, Result};

/// Logging types and logger registration helpers.
pub mod log {
    pub use crate::logging::{DownstreamLoggerError, register_downstream_logger};
    pub use ::log::{debug, error, info, trace, warn};
    pub use lingxia_log::{
        AttachedLogStream, LogLevel, LogMessage, LogStreamError, LogTag, attach_log_stream,
        attach_log_stream_default,
    };
}

#[cfg(any(target_os = "android", target_env = "ohos", test))]
#[path = "ffi/close.rs"]
mod close;

/// Android platform bridge exports for the native host runtime.
#[cfg(target_os = "android")]
#[path = "ffi/android.rs"]
pub mod android;

/// Apple platform bridge exports for iOS and macOS hosts.
// The swift_bridge `AppUiEventType` host-UI events intentionally share the
// `*Click` postfix (PanelIconClick / UpdateRestartClick / UpdateInstallClick).
#[cfg(any(target_os = "ios", target_os = "macos"))]
#[path = "ffi/apple.rs"]
#[allow(clippy::enum_variant_names)]
pub mod apple;

/// HarmonyOS platform bridge exports for the native host runtime.
#[cfg(target_env = "ohos")]
#[path = "ffi/harmony.rs"]
pub mod harmony;

/// Windows platform bootstrap for pure Rust host apps.
#[cfg(target_os = "windows")]
pub mod windows;

pub(crate) mod browser;
#[cfg(feature = "browser-runtime")]
mod browser_menu;
#[cfg(feature = "browser-runtime")]
pub use browser_menu::{browser_tab_menu, move_browser_tab_to_side_panel};
#[cfg(feature = "browser-runtime")]
pub mod embedded_browser;
pub(crate) mod push;
pub(crate) use bootstrap::init_with_platform;

/// WebView debugging (inspectable) policy: on only for an active `lingxia dev`
/// session, so release/production builds are never inspectable. `is_dev_session`
/// covers both the `LINGXIA_DEV_WS_URL` env var and `app.json`'s `dev_ws_url`.
#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_env = "ohos"
))]
pub(crate) fn should_enable_webview_debugging() -> bool {
    lxapp::is_dev_session()
}
