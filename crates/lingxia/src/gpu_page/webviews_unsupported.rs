//! `<webview>` in a build without WebView support: each mount is answered with
//! `E_NOT_SUPPORTED` (`webviewUnsupported`), and the platform side never gets a view to place.
#[cfg(target_os = "android")]
use lingxia_view_android::lingxia_view;
#[cfg(any(target_os = "ios", target_os = "macos"))]
use lingxia_view_apple::lingxia_view;
#[cfg(target_env = "ohos")]
use lingxia_view_harmony::lingxia_view;
#[cfg(windows)]
use lingxia_view_windows::lingxia_view;

use super::Token;
use lingxia_view::scene::webview::{WebViewFailure, WebViewInbound, WebViewMount};

pub(crate) fn sync_webviews(
    token: Token,
    mounts: &[WebViewMount],
    deliver: fn(Token, String, WebViewInbound),
    _ui_sync: fn(Token, &[WebViewMount]),
) {
    for mount in mounts {
        deliver(
            token,
            mount.web_id.clone(),
            WebViewInbound::Error {
                failure: WebViewFailure::Unsupported,
                message: "this app is built without WebView support".into(),
            },
        );
    }
}

pub(crate) fn exit_webview_fullscreen(_token: Token, _web_id: &str) {}

pub(crate) fn clear_webviews(_token: Token, _ui_clear: Option<fn(Token)>) {}

#[cfg(target_os = "android")]
pub(crate) fn is_ready(_token: Token, _web_id: &str) -> bool {
    false
}

#[cfg(target_os = "android")]
pub(crate) fn java_webview<'a>(
    _env: &mut jni::Env<'a>,
    _token: Token,
    _web_id: &str,
) -> Result<jni::objects::JObject<'a>, jni::errors::Error> {
    Ok(jni::objects::JObject::null())
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn apple_webview_ptr(_token: Token, _web_id: &str) -> usize {
    0
}

#[cfg(target_env = "ohos")]
pub(crate) fn has_webviews(_token: Token) -> bool {
    false
}

#[cfg(windows)]
pub(crate) fn child_webtag(_token: Token, _web_id: &str) -> Option<lingxia_webview::WebTag> {
    None
}

#[cfg(target_env = "ohos")]
pub(crate) fn child_webtag(_token: Token, _web_id: &str) -> Option<String> {
    None
}
