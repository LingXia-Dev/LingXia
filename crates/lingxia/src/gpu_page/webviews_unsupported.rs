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
use lingxia_view::scene::webview::{
    WebViewCommand, WebViewFailure, WebViewInbound, WebViewMount, WebViewReport,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// The id and `src` of each `<webview>` of a page, for the answer to a `reload()`.
type Shown = HashMap<Token, Vec<(String, String)>>;
static SHOWN: LazyLock<Mutex<Shown>> = LazyLock::new(Default::default);

fn shown() -> MutexGuard<'static, Shown> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

type Deliver = fn(Token, String, WebViewInbound);

pub(crate) fn sync_webviews(
    token: Token,
    mounts: &[WebViewMount],
    deliver: Deliver,
    _ui_sync: fn(Token, &[WebViewMount]),
) {
    let mounts: Vec<_> = mounts
        .iter()
        .map(|mount| (mount.web_id.clone(), mount.src.clone()))
        .collect();
    let before = if mounts.is_empty() {
        shown().remove(&token)
    } else {
        shown().insert(token, mounts.clone())
    }
    .unwrap_or_default();
    for mount in mounts.iter().filter(|mount| !before.contains(mount)) {
        refuse(token, mount, deliver);
    }
}

fn refuse(token: Token, (web_id, src): &(String, String), deliver: Deliver) {
    const MESSAGE: &str = "this app is built without WebView support";
    let failure = WebViewFailure::Unsupported;
    let report = WebViewReport::failed(src.as_str(), failure, MESSAGE);
    for event in [
        WebViewInbound::State(report),
        WebViewInbound::Error {
            failure,
            message: MESSAGE.into(),
        },
    ] {
        deliver(token, web_id.clone(), event);
    }
}

pub(crate) fn command_webview(
    token: Token,
    web_id: &str,
    command: WebViewCommand,
    deliver: Deliver,
    _ui_sync: fn(Token, &[WebViewMount]),
) {
    if command != WebViewCommand::Reload {
        return;
    }
    let mount = shown()
        .get(&token)
        .and_then(|mounts| mounts.iter().find(|(id, _)| id == web_id).cloned());
    if let Some(mount) = mount {
        refuse(token, &mount, deliver);
    }
}

pub(crate) fn exit_webview_fullscreen(_token: Token, _web_id: &str) {}

pub(crate) fn clear_webviews(token: Token, _ui_clear: Option<fn(Token)>) {
    shown().remove(&token);
}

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
