//! Windows (WebView2) platform implementation.
//!
//! This module is strictly generic WebView2 hosting: controller lifecycle,
//! the shared UI thread, command dispatch, scheme/event plumbing, and WebView2
//! controller binding to a parent HWND supplied by the Windows UI layer.
//!
//! When the `webview2` Cargo feature is disabled, only the pure-Win32 native
//! page-window hosting (`native_view`) and shared STA UI thread (`ui_thread`)
//! used by GPU/CPU View pages are compiled, so `webview2-com` is omitted.

use crate::traits::LoadDataRequest;
#[cfg(feature = "webview2")]
use crate::traits::{
    DownloadRequest, NativeWebViewId, NavigationPolicy, NetworkCaptureSnapshot, NewWindowPolicy,
    WebMessageFrame, WebMessageSource, WebMessageTransport, WebViewCookie, WebViewCookieSameSite,
    WebViewCookieSetRequest,
};
use crate::webview::{
    EffectiveWebViewCreateOptions, WebTag, WebViewCreateSender, WebViewCreateStage, find_webview,
};
#[cfg(feature = "webview2")]
use crate::webview::{
    WebViewDataMode, find_webview_by_native_view_id, person_acted, register_webview,
    web_message_utf16_units_within_limit,
};
#[cfg(feature = "webview2")]
use crate::{ClearSiteDataOptions, ClearSiteDataResult, WebResourceBody, WebResourceResponse};
use crate::{UserAgentOverride, WebViewController, WebViewError, WebViewScriptError};
#[cfg(feature = "webview2")]
use http::{Request, StatusCode};
use std::collections::HashMap;
use std::ffi::c_void;
#[cfg(feature = "webview2")]
use std::io::Read;
use std::path::PathBuf;
#[cfg(feature = "webview2")]
use std::rc::Rc;
#[cfg(feature = "webview2")]
use std::sync::mpsc::Sender;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
#[cfg(feature = "webview2")]
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
#[cfg(feature = "webview2")]
use windows::{
    Win32::{
        Foundation::E_POINTER,
        System::Com::{IStream, STREAM_SEEK_SET, StructuredStorage::CreateStreamOnHGlobal},
        UI::Shell::SHCreateMemStream,
    },
    core::{BOOL, Interface, PWSTR, Result as WinResult, w},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        System::Threading,
        UI::WindowsAndMessaging::{self, MSG, WM_APP},
    },
    core::PCWSTR,
};

#[cfg(feature = "webview2")]
mod acts;
mod browser_emulation;
#[cfg(feature = "webview2")]
mod cancelled;
mod color_scheme;
mod composition;
#[cfg(feature = "webview2")]
mod console;
#[cfg(feature = "webview2")]
mod controller;
pub(crate) mod data_store;
#[cfg(feature = "webview2")]
use crate::windows_document as document;
#[cfg(feature = "webview2")]
mod environment;
#[cfg(feature = "webview2")]
mod escape;
#[cfg(feature = "webview2")]
mod events;
#[cfg(all(feature = "webview2", feature = "webview-input"))]
mod input;
mod native_view;
#[cfg(feature = "webview2")]
mod network;
#[cfg(feature = "webview2")]
mod requests;
#[cfg(feature = "webview2")]
mod scheme;
mod ui_thread;

#[cfg(feature = "webview2")]
pub(crate) use controller::WebViewInner;
#[cfg(not(feature = "webview2"))]
pub(crate) use controller_unsupported::WebViewInner;

pub use browser_emulation::{
    WindowsBrowserEmulationProfile, set_windows_browser_emulation_profile_for_new_webviews,
};
pub use color_scheme::{
    WindowsPreferredColorScheme, clear_windows_lxapp_preferred_color_scheme,
    set_windows_lxapp_preferred_color_scheme, set_windows_page_floor_provider,
    set_windows_preferred_color_scheme_for_new_webviews,
};
pub use composition::{
    CompositionSurfacePixels, SYNTHETIC_MOUSE_WPARAM_MARKER, capture_composition_surface_bgra,
    find_composition_surface_hwnd, set_webview_composition_hosting,
    webview_composition_hosting_enabled,
};
#[cfg(feature = "webview2")]
pub use environment::set_windows_context_menu_refresh_provider;
#[cfg(not(feature = "webview2"))]
type RefreshMenuLabelFn = Arc<dyn Fn(&WebTag) -> Option<String> + Send + Sync>;
#[cfg(not(feature = "webview2"))]
pub fn set_windows_context_menu_refresh_provider(
    _: RefreshMenuLabelFn,
    _: Arc<dyn Fn(&WebTag) + Send + Sync>,
) {
}
pub use native_view::{
    CornerOutside, ParentRetirement, ParkOutcome, WindowsNativeContent, WindowsWebViewHandler,
    WindowsWebViewNativeView, WindowsWebViewNativeViewHost, create_native_content_parent,
    destroy_native_content_parent, find_webview_handler, list_content_webtags,
    preferred_color_scheme_for, register_native_content, retire_native_content_parent,
    set_webview_devtools_enabled, set_webview_native_view_host, set_webview_user_data_dir,
    unregister_native_content,
};
pub use ui_thread::{is_webview_ui_thread, run_on_webview_ui_thread};

// Private glob re-imports so submodules can reach their siblings (and this
// prelude) through a single `use super::*;`.
#[cfg(feature = "webview2")]
use acts::Acts;
#[cfg(feature = "webview2")]
use composition::*;
#[cfg(feature = "webview2")]
use environment::*;
#[cfg(feature = "webview2")]
use escape::*;
#[cfg(feature = "webview2")]
use events::*;
use native_view::*;
#[cfg(feature = "webview2")]
use requests::Requests;
#[cfg(feature = "webview2")]
use scheme::*;

type StdResult<T, E = WebViewError> = std::result::Result<T, E>;

#[cfg(not(feature = "webview2"))]
#[allow(dead_code)]
mod controller_unsupported {
    use super::*;

    pub(crate) struct WebViewInner {
        pub(crate) webtag: WebTag,
        pub(crate) native_view: isize,
        pub(crate) composition_hosted: bool,
    }

    fn unsupported() -> WebViewError {
        WebViewError::Unsupported("webview2".to_string())
    }

    impl WebViewInner {
        pub(crate) fn create(
            appid: &str,
            path: &str,
            session_id: Option<u64>,
            _effective_options: EffectiveWebViewCreateOptions,
            sender: WebViewCreateSender,
        ) {
            let _webtag = WebTag::new(appid, path, session_id);
            #[cfg(feature = "test-support")]
            if crate::webview::creation_is_headless() {
                return;
            }
            sender.fail(WebViewCreateStage::Requested, unsupported());
        }

        pub(crate) fn dismiss_js_dialogs(&self) {}

        pub(crate) fn has_parent_window(&self, _window: isize) -> bool {
            false
        }

        pub(crate) fn refresh_page_floor(&self) {}

        pub(crate) fn hold_back_picture(&self, _held_back: bool) {}

        pub(crate) fn open_devtools(&self) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn set_preferred_color_scheme(
            &self,
            _scheme: WindowsPreferredColorScheme,
        ) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn post_preferred_color_scheme(&self, _scheme: WindowsPreferredColorScheme) {}

        pub(crate) fn set_browser_emulation_profile(
            &self,
            _profile: WindowsBrowserEmulationProfile,
        ) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn set_content_bounds(&self, _bounds: RECT) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn set_content_geometry(
            &self,
            _bounds: RECT,
            _radii: [i32; 4],
            _outside: super::CornerOutside,
        ) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn set_rasterization_scale(&self, _scale: f64) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn set_content_visible(&self, _visible: bool) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn bring_content_to_front(&self) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn move_focus(&self) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn set_parent_window(&self, _window: isize) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn park_from_parent(
            &self,
            _expected: isize,
            _window: isize,
        ) -> StdResult<ParkOutcome> {
            Ok(ParkOutcome::NotInParent)
        }

        pub(crate) fn notify_parent_position_changed(&self) -> StdResult<()> {
            Err(unsupported())
        }

        pub(crate) fn dispatch_screenshot_command(&self) -> StdResult<Vec<u8>> {
            Err(unsupported())
        }

        pub(crate) fn request_shutdown(&self) {}
    }

    #[async_trait::async_trait]
    impl WebViewController for WebViewInner {
        fn load_url(&self, _url: &str) -> Result<(), WebViewError> {
            Err(unsupported())
        }

        fn load_data(&self, _request: LoadDataRequest<'_>) -> Result<(), WebViewError> {
            Err(unsupported())
        }

        fn exec_js(&self, _js: &str) -> Result<(), WebViewError> {
            Err(unsupported())
        }

        async fn eval_js(&self, _js: &str) -> Result<serde_json::Value, WebViewScriptError> {
            Err(WebViewScriptError::Unsupported("webview2"))
        }

        fn post_message(&self, _message: &str) -> Result<(), WebViewError> {
            Err(unsupported())
        }

        fn clear_browsing_data(&self) -> Result<(), WebViewError> {
            Err(unsupported())
        }

        fn set_user_agent_override(
            &self,
            _user_agent: UserAgentOverride,
        ) -> Result<(), WebViewError> {
            Err(unsupported())
        }
    }
}
