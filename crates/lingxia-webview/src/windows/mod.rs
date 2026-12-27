//! Windows (WebView2) platform implementation.
//!
//! This module is strictly generic WebView2 hosting: controller lifecycle,
//! the shared UI thread, command dispatch, scheme/event plumbing, and WebView2
//! controller binding to a parent HWND supplied by the Windows UI layer.
//!
//! The implementation is split into focused submodules; this module
//! declares them, keeps the shared import prelude for WebView2 plumbing,
//! and re-exports the public Windows WebView API.

use crate::traits::{
    DownloadRequest, LoadDataRequest, NativeWebViewId, NavigationPolicy, NetworkCaptureSnapshot,
    NewWindowPolicy, WebMessageFrame, WebMessageSource, WebMessageTransport, WebViewCookie,
    WebViewCookieSameSite, WebViewCookieSetRequest,
};
use crate::webview::{
    EffectiveWebViewCreateOptions, WebTag, WebViewCreateSender, WebViewCreateStage,
    WebViewDataMode, find_webview, find_webview_by_native_view_id, person_acted, register_webview,
    web_message_utf16_units_within_limit,
};
use crate::{
    ClearSiteDataOptions, ClearSiteDataResult, UserAgentOverride, WebResourceBody,
    WebResourceResponse, WebViewController, WebViewError, WebViewScriptError,
};
use http::{Request, StatusCode};
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{E_POINTER, HWND, LPARAM, RECT, WPARAM},
        System::{
            Com::{IStream, STREAM_SEEK_SET, StructuredStorage::CreateStreamOnHGlobal},
            Threading,
        },
        UI::{
            Shell::SHCreateMemStream,
            WindowsAndMessaging::{self, MSG, WM_APP},
        },
    },
    core::{BOOL, Interface, PCWSTR, PWSTR, Result as WinResult, w},
};

mod acts;
mod browser_emulation;
mod cancelled;
mod color_scheme;
mod composition;
mod console;
mod controller;
pub(crate) mod data_store;
use crate::windows_document as document;
mod environment;
mod escape;
mod events;
#[cfg(feature = "webview-input")]
mod input;
mod native_view;
mod network;
mod requests;
mod scheme;
mod ui_thread;

pub(crate) use controller::WebViewInner;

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
pub use environment::set_windows_context_menu_refresh_provider;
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
use acts::Acts;
use composition::*;
use environment::*;
use escape::*;
use events::*;
use native_view::*;
use requests::Requests;
use scheme::*;

type StdResult<T, E = WebViewError> = std::result::Result<T, E>;
