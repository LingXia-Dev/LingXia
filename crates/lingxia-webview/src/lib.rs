//! Cross-platform WebView hosting layer for LingXia.
//!
//! This crate is strictly *generic* webview hosting: webview creation and
//! lifecycle, navigation/scheme/event plumbing, and minimal native surface
//! ownership required by each platform WebView runtime. It contains no
//! product UI.
//!
//! On Windows, host-window grouping, chrome, panels, and app layout live in
//! `lingxia-windows-sdk`; this crate only provides the WebView2 surface.

use thiserror::Error;

/// WebView-specific error types
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum WebViewError {
    #[error("WebView error: {0}")]
    WebView(String),

    #[error("Invalid WebView create options: {0}")]
    InvalidCreateOptions(String),

    /// The named operation is not available on this platform's WebView runtime.
    #[error("{0} is not supported on this platform")]
    Unsupported(String),
}

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum WebViewScriptError {
    #[error("JavaScript error: {0}")]
    Js(String),

    #[error("JavaScript evaluation timed out")]
    Timeout,

    #[error("JavaScript evaluation unsupported: {0}")]
    Unsupported(&'static str),

    #[error("WebView destroyed during JavaScript evaluation")]
    Destroyed,

    #[error("Navigation changed during JavaScript evaluation")]
    NavigationChanged,

    #[error("Platform JavaScript evaluation error: {0}")]
    Platform(String),
}

impl From<WebViewError> for lingxia_error::Error {
    fn from(error: WebViewError) -> Self {
        use lingxia_error::Error;
        match error {
            WebViewError::WebView(detail) => Error::internal(detail),
            WebViewError::InvalidCreateOptions(detail) => Error::invalid_arg(detail),
            WebViewError::Unsupported(operation) => {
                Error::not_supported(format!("{operation} is not supported on this platform"))
            }
        }
    }
}

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum WebViewInputError {
    #[error(transparent)]
    Script(#[from] WebViewScriptError),

    #[error("Element not found: {0}")]
    ElementNotFound(String),

    #[error("Element not interactable: {0}")]
    ElementNotInteractable(String),

    #[error("Input unsupported: {0}")]
    Unsupported(&'static str),

    #[error("WebView destroyed during input handling")]
    Destroyed,

    #[error("Navigation changed during input handling")]
    NavigationChanged,

    #[error("Platform input error: {0}")]
    Platform(String),
}

/// Log levels for WebView logging
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Verbose,
    Debug,
    Info,
    Warn,
    Error,
}

#[cfg_attr(all(windows, not(feature = "webview2")), allow(dead_code))]
mod activation;
pub use activation::EngineActivation;
mod embed_mailbox;
mod error_page;
/// Typed delegate events: correlated navigation lifecycle, observable state
/// snapshots, and the canonical derived-state folds.
pub mod events;
mod input_helper;
mod js_dialog;
#[cfg(all(
    feature = "webview-input",
    any(target_os = "macos", target_os = "windows")
))]
mod page_console;
pub mod page_script;
mod profile_rules;
mod traits;
/// The navigation that finishes a web flow.
pub mod url_callback;
mod webview;

#[cfg(target_os = "android")]
mod android;

#[cfg(any(target_os = "android", test))]
mod android_create;

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod apple;

#[cfg(all(target_os = "linux", target_env = "ohos"))]
mod harmony;

#[cfg(any(all(target_os = "linux", target_env = "ohos"), test))]
mod harmony_document;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(any(all(target_os = "windows", feature = "webview2"), test))]
#[path = "windows/document.rs"]
mod windows_document;

// Public exports
// WebViewError and LogLevel are defined above
pub use embed_mailbox::{EmbedWebMessage, canonical_origin};
pub use error_page::{LoadErrorPage, page_before, render_load_error_page};
pub use events::{
    NavigationCancellationReason, NavigationEvent, NavigationId, NavigationOutcome,
    NavigationProgress, ObservedWebViewState, WebViewEventObserver, WebViewObservedEvent,
    WebViewStateChange,
};
pub use js_dialog::{
    DialogGate, LoginServer, SiteAnswers, dialog_title, login_server, url_host, url_without_address,
};
pub use traits::{
    ClearSiteDataOptions, ClearSiteDataResult, ClickOptions, ContextualSchemeRequest,
    DocumentBinding, DocumentGeneration, DocumentOutboundGate, DownloadRequest, FileChooserFile,
    FileChooserRequest, FileChooserResponse, FillOptions, IncomingWebMessage, LoadDataRequest,
    LoadError, LoadErrorKind, NativeWebViewId, NavigationPolicy, NavigationRequest, NetworkBody,
    NetworkCaptureSnapshot, NetworkEntry, NewWindowPolicy, PointerButton, PointerInput,
    PressOptions, SchemeOutcome, SchemeRequestFrame, ScreenshotRegion, ScrollOptions,
    SystemPipeReader, TypeOptions, UserAgentOverride, WebMessageContext, WebMessageFrame,
    WebMessageSource, WebMessageTransport, WebResourceBody, WebResourceResponse, WebViewController,
    WebViewCookie, WebViewCookieSameSite, WebViewCookieSetRequest, WebViewDelegate,
    WebViewInputController,
};
#[cfg(all(
    feature = "test-support",
    not(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        all(target_os = "linux", target_env = "ohos")
    ))
))]
pub use webview::headless_creation;
#[cfg(feature = "test-support")]
pub use webview::headless_process;
pub use webview::{
    AppPageWebViewBuilder, BrowserTabWebViewBuilder, EmbeddedWebViewBuilder, ProxyActivation,
    ProxyApplyReport, ProxyApplyStatus, ProxyConfig, WebFlowWebViewBuilder, WebTag, WebView,
    WebViewBuilder, WebViewCreateStage, WebViewDataMode, WebViewEvent, WebViewEventSubscription,
    WebViewSession,
};

/// Global website-data operations for privacy surfaces: usage counts,
/// clear cache, clear cookies & site data.
///
/// Every operation here is profile-wide: all browser tabs share one browser
/// profile (the platform's default data store), so clears affect every site,
/// not just the current tab. [`clearing_limits`] says how far the engine can do it.
/// Unsupported platforms return [`WebViewError::Unsupported`].
pub mod data_store {
    /// Profile-wide cookies/site-data footprint.
    #[derive(Debug, Clone, Copy)]
    pub struct SiteDataUsage {
        /// Sites storing cookies or other site data.
        pub sites: usize,
        /// Total cookie count across all sites.
        pub cookies: usize,
    }

    /// Where the engine clears less exactly than it is asked to.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct ClearingLimits {
        /// Cache and site data go only as a whole, not for a stretch of time.
        pub all_time_only: bool,
        /// Clearing site data may leave IndexedDB, service workers and their caches.
        pub keeps_offline_data: bool,
        /// Clearing site data leaves what was entered in a server's sign-in dialog, until the app
        /// ends.
        pub keeps_server_passwords: bool,
        /// An lxapp's own pages are cleared too. A web address an app opens is a browser page
        /// everywhere.
        pub includes_app_pages: bool,
    }

    /// What this platform's engine cannot do when it clears. It is the same for every call.
    pub fn clearing_limits() -> ClearingLimits {
        let whole = cfg!(any(target_os = "android", target_env = "ohos"));
        ClearingLimits {
            all_time_only: whole,
            keeps_offline_data: whole,
            keeps_server_passwords: whole || cfg!(any(target_os = "ios", target_os = "macos")),
            includes_app_pages: whole,
        }
    }

    #[cfg(any(target_os = "ios", target_os = "macos"))]
    pub use crate::apple::data_store::{
        cache_site_count, clear_all_site_data, clear_cache, site_data_usage,
    };

    #[cfg(target_os = "windows")]
    pub use crate::windows::data_store::{
        cache_site_count, clear_all_site_data, clear_cache, site_data_usage,
    };

    #[cfg(any(target_os = "android", target_env = "ohos"))]
    pub use whole_store::*;

    /// The engine clears its whole store and counts nothing in it.
    #[cfg(any(target_os = "android", target_env = "ohos"))]
    mod whole_store {
        use super::SiteDataUsage;
        use crate::WebViewError;
        #[cfg(target_os = "android")]
        use crate::android::clear_shared_data;
        #[cfg(target_env = "ohos")]
        use crate::harmony::clear_shared_data;

        pub async fn cache_site_count() -> Result<Option<usize>, WebViewError> {
            Ok(None)
        }

        pub async fn site_data_usage() -> Result<Option<SiteDataUsage>, WebViewError> {
            Ok(None)
        }

        pub async fn clear_cache(since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
            clear(false, since_unix_ms).await
        }

        pub async fn clear_all_site_data(since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
            clear(true, since_unix_ms).await
        }

        async fn clear(site_data: bool, since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
            if since_unix_ms.is_some() {
                return Err(WebViewError::Unsupported(
                    "clear website data of a time range".to_string(),
                ));
            }
            clear_shared_data(site_data).await
        }
    }

    #[cfg(not(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "windows",
        target_os = "android",
        target_env = "ohos"
    )))]
    mod unsupported {
        use super::SiteDataUsage;
        use crate::WebViewError;

        fn err(action: &str) -> WebViewError {
            WebViewError::Unsupported(action.to_string())
        }

        pub async fn cache_site_count() -> Result<Option<usize>, WebViewError> {
            Err(err("cache usage query"))
        }

        pub async fn site_data_usage() -> Result<Option<SiteDataUsage>, WebViewError> {
            Err(err("site data usage query"))
        }

        pub async fn clear_cache(_since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
            Err(err("clear cache"))
        }

        pub async fn clear_all_site_data(_since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
            Err(err("clear cookies & site data"))
        }
    }
    #[cfg(not(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "windows",
        target_os = "android",
        target_env = "ohos"
    )))]
    pub use unsupported::*;
}

/// Runtime-scoped APIs (instance lookup/destruction, proxy state).
pub mod runtime {
    use std::sync::Arc;

    use crate::webview;
    use crate::{ProxyApplyReport, ProxyConfig, WebTag, WebView, WebViewError};

    pub fn find_webview(webtag: &WebTag) -> Option<Arc<WebView>> {
        webview::find_webview(webtag)
    }

    pub fn list_webviews() -> Vec<WebTag> {
        webview::list_webviews()
    }

    /// Destroy whichever WebView is currently registered for this logical tag.
    ///
    /// Callers which own a concrete [`WebView`] should prefer
    /// [`destroy_webview_if_matches`] so delayed teardown cannot destroy a
    /// replacement which reused the tag.
    pub fn destroy_current_webview(webtag: &WebTag) {
        webview::destroy_current_webview(webtag);
    }

    pub fn destroy_webview_if_matches(webtag: &WebTag, expected: &Arc<WebView>) -> bool {
        webview::destroy_webview_if_matches(webtag, expected)
    }

    pub fn configure_proxy_for_new_webviews(
        config: Option<ProxyConfig>,
    ) -> Result<(), WebViewError> {
        webview::configure_proxy_for_new_webviews(config)
    }

    pub fn apply_proxy_to_current_runtime(
        config: Option<ProxyConfig>,
    ) -> Result<ProxyApplyReport, WebViewError> {
        webview::apply_proxy_to_current_runtime(config)
    }

    pub fn apply_proxy_to_current_runtime_sequenced(
        config: Option<ProxyConfig>,
    ) -> Result<(ProxyApplyReport, u64), WebViewError> {
        webview::apply_proxy_to_current_runtime_sequenced(config)
    }

    pub fn proxy_apply_sequence() -> u64 {
        webview::proxy_apply_sequence()
    }

    pub fn reapply_proxy_to_current_runtime() -> Result<ProxyApplyReport, WebViewError> {
        webview::reapply_proxy_to_current_runtime()
    }

    pub fn configured_proxy_for_new_webviews() -> Option<ProxyConfig> {
        webview::configured_proxy_for_new_webviews()
    }
}

/// Platform-specific APIs used by SDK/FFI integration layers.
pub mod platform {
    #[cfg(target_os = "android")]
    pub mod android {
        pub use crate::android::{initialize_jni, with_env};
    }

    #[cfg(any(target_os = "ios", target_os = "macos"))]
    pub mod apple {
        pub use crate::apple::{
            BRIDGE_DOWNSTREAM_CSP_SOURCE, BRIDGE_DOWNSTREAM_URL, LoginQuestion,
            configure_user_agent_override_for_webviews, keep_responsive_for_development,
            login_question,
        };
    }

    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    pub mod harmony {
        pub use crate::harmony::{
            admit_js_dialog, check_navigation_policy, check_new_window_policy,
            check_web_permission_policy, complete_pending_screenshot_request, keep_site_answer,
            notify_webview_state, on_document_commit, on_file_chooser_requested,
            on_js_dialog_closed, on_loading_ended, on_page_begin, on_page_end, on_person_acted,
            on_render_exited, on_web_fullscreen_changed, schemehandler::register_custom_schemes,
            site_answer, webview_controller_created, webview_controller_destroyed,
        };

        #[doc(hidden)]
        pub fn on_load_error(
            webtag: &str,
            native_generation: &str,
            page_epoch: u64,
            url: &str,
            error_code: i32,
            description: &str,
        ) {
            crate::harmony::on_load_error(
                webtag,
                native_generation,
                page_epoch,
                url,
                error_code,
                description,
            );
        }

        #[doc(hidden)]
        pub fn on_download_start(
            webtag_str: &str,
            native_view_token: &str,
            url: &str,
            user_agent: &str,
            content_disposition: &str,
            mime_type: &str,
            content_length: i64,
            cookie: &str,
        ) -> bool {
            crate::harmony::on_download_start(
                webtag_str,
                native_view_token,
                url,
                user_agent,
                content_disposition,
                mime_type,
                content_length,
                cookie,
            )
        }
    }

    #[cfg(target_os = "windows")]
    pub mod windows {
        pub use crate::windows::{
            CompositionSurfacePixels, CornerOutside, ParentRetirement, ParkOutcome,
            SYNTHETIC_MOUSE_WPARAM_MARKER, WindowsBrowserEmulationProfile, WindowsNativeContent,
            WindowsPreferredColorScheme, WindowsWebViewHandler, WindowsWebViewNativeView,
            WindowsWebViewNativeViewHost, capture_composition_surface_bgra,
            clear_windows_lxapp_preferred_color_scheme, create_native_content_parent,
            destroy_native_content_parent, find_composition_surface_hwnd, find_webview_handler,
            is_webview_ui_thread, list_content_webtags, preferred_color_scheme_for,
            register_native_content, retire_native_content_parent, run_on_webview_ui_thread,
            set_webview_composition_hosting, set_webview_devtools_enabled,
            set_webview_native_view_host, set_webview_user_data_dir,
            set_windows_browser_emulation_profile_for_new_webviews,
            set_windows_context_menu_refresh_provider, set_windows_lxapp_preferred_color_scheme,
            set_windows_page_floor_provider, set_windows_preferred_color_scheme_for_new_webviews,
            unregister_native_content, webview_composition_hosting_enabled,
        };
    }
}
