use super::bridge_transport::{
    APPLE_INTERNAL_SCHEME, AppleBridgeTransport, bridge_downstream_cors_origin,
    downstream_document, downstream_from_seq, is_bridge_downstream_request,
};
use super::js_dialog::{self, DialogKind, OpenDialogs};
#[cfg(all(feature = "webview-input", target_os = "macos"))]
use crate::WebViewInputError;
use crate::events::normalizer::{self, NativeKey, NativeNavigationResult, NativeSignal};
#[cfg(all(feature = "webview-input", target_os = "macos"))]
use crate::input_helper::INPUT_HELPER_BOOTSTRAP;
#[cfg(all(feature = "webview-input", target_os = "macos"))]
use crate::input_helper::build_helper_invocation;
use crate::input_helper::{build_async_eval_body, parse_wrapped_eval_result};
use crate::js_dialog::{dialog_title, url_host, url_without_address};
use crate::traits::{
    ContextualSchemeRequest, DocumentGeneration, DocumentOutboundGate, FileChooserRequest,
    FileChooserResponse, LoadError, LoadErrorKind, NativeWebViewId, NavigationPolicy,
    NewWindowPolicy, SchemeRequestFrame, WebMessageFrame, WebMessageSource, WebMessageTransport,
};
#[cfg(all(feature = "webview-input", target_os = "macos"))]
use crate::traits::{PressOptions, ScrollOptions, TypeOptions};
use crate::webview::{WebView, find_webview, find_webview_by_native_view_id};
use crate::{
    ClearSiteDataOptions, ClearSiteDataResult, DownloadRequest, LoadDataRequest, LogLevel,
    UserAgentOverride, WebResourceResponse, WebViewController, WebViewCookie,
    WebViewCookieSameSite, WebViewCookieSetRequest, WebViewError, WebViewScriptError,
};
use async_trait::async_trait;
use block2::{Block, RcBlock, StackBlock};
use dispatch2::DispatchQueue;
use http::{Method, Response, StatusCode};
use objc2::rc::Weak;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject, Sel};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, class, define_class, msg_send,
    rc::Retained, sel,
};
#[cfg(all(feature = "webview-input", target_os = "macos"))]
use objc2_core_foundation::{CFRetained, CGPoint, CGRect};
use objc2_foundation::{
    NSArray, NSDate, NSDictionary, NSError, NSHTTPCookie, NSHTTPCookieDomain, NSHTTPCookieExpires,
    NSHTTPCookieName, NSHTTPCookieOriginURL, NSHTTPCookiePath, NSHTTPCookiePropertyKey,
    NSHTTPCookieSameSitePolicy, NSHTTPCookieSecure, NSHTTPCookieValue, NSNumber, NSObjectProtocol,
    NSPoint, NSRect, NSSize, NSString, NSURL, NSURLAuthenticationMethodDefault,
    NSURLAuthenticationMethodHTTPBasic, NSURLAuthenticationMethodHTTPDigest,
    NSURLAuthenticationMethodNTLM, NSURLCredential, NSURLCredentialPersistence, NSURLRequest,
    NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{
    WKAudiovisualMediaTypes, WKContentWorld, WKNavigation, WKNavigationDelegate, WKNavigationType,
    WKScriptMessage, WKUIDelegate, WKURLSchemeHandler, WKWebViewConfiguration, WKWebsiteDataStore,
};
#[cfg(all(feature = "webview-input", target_os = "macos"))]
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{ffi::CString, ffi::c_char, ffi::c_void};
use tokio::sync::oneshot;
use tokio::time::timeout;

#[cfg(all(feature = "webview-input", target_os = "macos"))]
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSResponder, NSView};
#[cfg(all(feature = "webview-input", target_os = "macos"))]
use objc2_core_graphics::CGEvent;

use crate::profile_rules::ProfileRules;
use crate::webview::{
    EffectiveWebViewCreateOptions, ProxyActivation, ProxyApplyReport, ProxyConfig, WebTag,
    WebViewCreateSender, WebViewCreateStage, WebViewDataMode, configured_proxy_for_new_webviews,
};

const EVAL_TIMEOUT: Duration = Duration::from_secs(10);

fn navigation_type_has_user_gesture(navigation_type: WKNavigationType) -> bool {
    matches!(
        navigation_type,
        WKNavigationType::LinkActivated
            | WKNavigationType::FormSubmitted
            | WKNavigationType::FormResubmitted
    )
}

/// The page left when the host goes back or forward to another site: by its button, WebKit's swipe
/// or automation. The view shows the new address before WebKit asks then; for the page's own
/// `history.back()` it still shows the old one.
fn site_left_by_the_host<'a>(
    navigation_type: WKNavigationType,
    is_main_frame: bool,
    shown: Option<&str>,
    committed: Option<&'a str>,
    target: &str,
) -> Option<&'a str> {
    let steps = navigation_type == WKNavigationType::BackForward && is_main_frame;
    // Within one site a page can make the two addresses differ by itself.
    committed.filter(|left| steps && shown == Some(target) && url_host(left) != url_host(target))
}

/// Where to load the page whose form a reload would send once more. A step back that finds no
/// cached page asks alike, but the view still shows the page it leaves: loaded by its address,
/// that one would be a new entry, and Back would go round between the two. The person is asked.
fn address_instead_of_form<'a>(
    navigation_type: WKNavigationType,
    sends_form: bool,
    is_main_frame: bool,
    shown: Option<&str>,
    url: &'a str,
) -> Option<&'a str> {
    let resubmits = navigation_type == WKNavigationType::FormResubmitted && sends_form;
    (resubmits && is_main_frame && shown == Some(url))
        // With its fragment WebKit would only scroll there.
        .then(|| url.split_once('#').map_or(url, |(address, _)| address))
}

/// Whether VoiceOver or Switch Control runs: they open a link without a touch or click the view
/// could see.
#[cfg(target_os = "ios")]
fn person_acts_are_hidden() -> bool {
    #[link(name = "UIKit", kind = "framework")]
    unsafe extern "C" {
        fn UIAccessibilityIsVoiceOverRunning() -> objc2::runtime::Bool;
        fn UIAccessibilityIsSwitchControlRunning() -> objc2::runtime::Bool;
    }
    unsafe {
        UIAccessibilityIsVoiceOverRunning().as_bool()
            || UIAccessibilityIsSwitchControlRunning().as_bool()
    }
}

/// Whether VoiceOver runs: it opens a link without a click the view could see.
#[cfg(target_os = "macos")]
fn person_acts_are_hidden() -> bool {
    unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let on: objc2::runtime::Bool = msg_send![workspace, isVoiceOverEnabled];
        on.as_bool()
    }
}

fn invalidate_terminated_content_process(webtag: &WebTag, native_view_id: NativeWebViewId) {
    // WKWebView survives a renderer termination, but its committed document
    // does not. Clear the generation before notifying consumers so no stale
    // inbound context or queued outbound gate can cross into the replacement.
    normalizer::submit(webtag, native_view_id, NativeSignal::DocumentInvalidated);
}

fn invalidate_restored_document(webtag: &WebTag, native_view_id: NativeWebViewId) -> bool {
    if !matches!(
        normalizer::current_document_binding(native_view_id),
        crate::DocumentBinding::Bound(_)
    ) {
        return false;
    }
    normalizer::submit(webtag, native_view_id, NativeSignal::DocumentInvalidated);
    true
}

fn is_apple_bfcache_restore(message: &str, frame: WebMessageFrame) -> bool {
    message == "bfcache-restored" && frame == WebMessageFrame::TopLevel
}

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_endpoint_create_host(hostname: *const c_char, port: *const c_char) -> *mut AnyObject;
    fn nw_proxy_config_create_http_connect(
        proxy_endpoint: *mut AnyObject,
        proxy_tls_options: *mut c_void,
    ) -> *mut AnyObject;
    fn nw_proxy_config_add_excluded_domain(config: *mut AnyObject, domain: *const c_char);
    fn nw_proxy_config_set_failover_allowed(config: *mut AnyObject, allowed: bool);
    fn nw_release(object: *mut AnyObject);
}

fn nsstring_to_string(value: &NSString) -> String {
    unsafe {
        let cstr: *const std::ffi::c_char = msg_send![value, UTF8String];
        if cstr.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(cstr).to_string_lossy().to_string()
        }
    }
}

fn load_apple_url(webview: *mut AnyObject, url: &NSURL) {
    unsafe {
        if url.isFileURL() {
            // WKWebView refuses local-file requests without an explicit read
            // scope; limit access to the file's containing directory.
            let read_access_url = url.URLByDeletingLastPathComponent();
            let read_access_url = read_access_url.as_deref().unwrap_or(url);
            let _: *mut AnyObject = msg_send![
                webview,
                loadFileURL: url,
                allowingReadAccessToURL: read_access_url
            ];
        } else {
            let request = NSURLRequest::requestWithURL(url);
            let _: *mut AnyObject = msg_send![webview, loadRequest: &*request];
        }
    }
}

fn cookie_to_webview_cookie(cookie: &NSHTTPCookie) -> WebViewCookie {
    let expires_unix_ms = cookie
        .expiresDate()
        .map(|date| (date.timeIntervalSince1970() * 1000.0).round() as i64);
    let same_site = cookie.sameSitePolicy().and_then(|value| {
        WebViewCookieSameSite::from_platform_str(&nsstring_to_string(value.as_ref()))
    });
    let domain = nsstring_to_string(cookie.domain().as_ref());

    WebViewCookie {
        name: nsstring_to_string(cookie.name().as_ref()),
        value: nsstring_to_string(cookie.value().as_ref()),
        domain: domain.clone(),
        path: nsstring_to_string(cookie.path().as_ref()),
        host_only: !domain.starts_with('.'),
        secure: cookie.isSecure(),
        http_only: cookie.isHTTPOnly(),
        session: cookie.isSessionOnly(),
        expires_unix_ms,
        same_site,
    }
}

impl WebViewCookieSameSite {
    fn from_platform_str(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "lax" => Some(Self::Lax),
            "strict" => Some(Self::Strict),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    fn platform_value(self) -> Retained<NSString> {
        NSString::from_str(match self {
            Self::Lax => "Lax",
            Self::Strict => "Strict",
            Self::None => "None",
        })
    }
}

fn cookie_set_properties(
    request: &WebViewCookieSetRequest,
) -> Result<Retained<NSDictionary<NSHTTPCookiePropertyKey, AnyObject>>, WebViewError> {
    validate_cookie_set_request(request)?;

    let url_string = NSString::from_str(request.url.trim());
    let Some(url) = NSURL::URLWithString(&url_string) else {
        return Err(WebViewError::WebView("invalid cookie url".to_string()));
    };
    let name = NSString::from_str(request.name.as_str());
    let value = NSString::from_str(request.value.as_str());
    let path = NSString::from_str(if request.path.trim().is_empty() {
        "/"
    } else {
        request.path.as_str()
    });

    let mut keys: Vec<&NSHTTPCookiePropertyKey> = unsafe {
        vec![
            NSHTTPCookieName,
            NSHTTPCookieValue,
            NSHTTPCookieOriginURL,
            NSHTTPCookiePath,
        ]
    };
    let mut values: Vec<&AnyObject> =
        vec![name.as_ref(), value.as_ref(), url.as_ref(), path.as_ref()];

    let secure;
    if request.secure {
        secure = NSString::from_str("TRUE");
        keys.push(unsafe { NSHTTPCookieSecure });
        values.push(secure.as_ref());
    }

    let domain;
    if let Some(request_domain) = request
        .domain
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        domain = NSString::from_str(&cookie_domain_attribute(request_domain));
        keys.push(unsafe { NSHTTPCookieDomain });
        values.push(domain.as_ref());
    }

    let same_site;
    if let Some(request_same_site) = request.same_site {
        same_site = request_same_site.platform_value();
        keys.push(unsafe { NSHTTPCookieSameSitePolicy });
        values.push(same_site.as_ref());
    }

    let expires;
    if let Some(expires_unix_ms) = request.expires_unix_ms {
        expires = NSDate::dateWithTimeIntervalSince1970(expires_unix_ms as f64 / 1000.0);
        keys.push(unsafe { NSHTTPCookieExpires });
        values.push(expires.as_ref());
    }

    Ok(NSDictionary::from_slices::<NSHTTPCookiePropertyKey>(
        &keys, &values,
    ))
}

fn cookie_set_header(
    request: &WebViewCookieSetRequest,
) -> Result<(String, Retained<NSURL>), WebViewError> {
    validate_cookie_set_request(request)?;
    let url_string = NSString::from_str(request.url.trim());
    let Some(url) = NSURL::URLWithString(&url_string) else {
        return Err(WebViewError::WebView("invalid cookie url".to_string()));
    };

    let mut header = format!("{}={}", request.name, request.value);
    if let Some(domain) = request
        .domain
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        header.push_str("; Domain=");
        header.push_str(&cookie_domain_attribute(domain));
    }
    header.push_str("; Path=");
    header.push_str(if request.path.trim().is_empty() {
        "/"
    } else {
        request.path.as_str()
    });
    if request.secure {
        header.push_str("; Secure");
    }
    if request.http_only {
        header.push_str("; HttpOnly");
    }
    if let Some(same_site) = request.same_site {
        header.push_str("; SameSite=");
        header.push_str(same_site.as_str());
    }
    if let Some(expires_unix_ms) = request.expires_unix_ms {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or_default();
        let max_age = ((expires_unix_ms - now_ms) / 1000).max(0);
        header.push_str("; Max-Age=");
        header.push_str(&max_age.to_string());
    }
    Ok((header, url))
}

fn cookie_from_set_request(
    request: &WebViewCookieSetRequest,
) -> Result<Retained<NSHTTPCookie>, WebViewError> {
    if request.http_only {
        return unsafe { cookie_from_set_header(request) };
    }
    let properties = cookie_set_properties(request)?;
    unsafe {
        NSHTTPCookie::cookieWithProperties(&properties).ok_or_else(|| {
            WebViewError::WebView("cookie request did not produce a valid cookie".to_string())
        })
    }
}

unsafe fn cookie_from_set_header(
    request: &WebViewCookieSetRequest,
) -> Result<Retained<NSHTTPCookie>, WebViewError> {
    let (header, url) = cookie_set_header(request)?;
    let header_key = NSString::from_str("Set-Cookie");
    let header_value = NSString::from_str(&header);
    let headers: *mut NSDictionary<NSString, NSString> = msg_send![
        class!(NSDictionary),
        dictionaryWithObject: &*header_value,
        forKey: &*header_key
    ];
    if headers.is_null() {
        return Err(WebViewError::WebView(
            "failed to build cookie header".to_string(),
        ));
    }
    let cookies = NSHTTPCookie::cookiesWithResponseHeaderFields_forURL(unsafe { &*headers }, &url);
    let cookies_ref: &NSArray<NSHTTPCookie> = cookies.as_ref();
    let count: usize = msg_send![cookies_ref, count];
    if count == 0 {
        return Err(WebViewError::WebView(
            "cookie request did not produce a valid cookie".to_string(),
        ));
    }
    let cookie: *mut NSHTTPCookie = msg_send![cookies_ref, objectAtIndex: 0usize];
    if cookie.is_null() {
        return Err(WebViewError::WebView(
            "cookie request did not produce a valid cookie".to_string(),
        ));
    }
    Ok(unsafe { Retained::retain(cookie) }.expect("NSHTTPCookie from NSArray must be retainable"))
}

fn validate_cookie_set_request(request: &WebViewCookieSetRequest) -> Result<(), WebViewError> {
    if request.url.trim().is_empty() {
        return Err(WebViewError::WebView("cookie url is required".to_string()));
    }
    if request.name.trim().is_empty() {
        return Err(WebViewError::WebView("cookie name is required".to_string()));
    }
    if request
        .name
        .chars()
        .any(|c| c.is_ascii_control() || matches!(c, ';' | '=' | ',' | ' '))
    {
        return Err(WebViewError::WebView(
            "cookie name contains invalid characters".to_string(),
        ));
    }
    for (label, value) in [
        ("cookie value", request.value.as_str()),
        ("cookie path", request.path.as_str()),
    ] {
        if value.chars().any(|c| c.is_ascii_control() || c == ';') {
            return Err(WebViewError::WebView(format!(
                "{label} contains invalid characters"
            )));
        }
    }
    if let Some(domain) = request.domain.as_deref()
        && domain.chars().any(|c| c.is_ascii_control() || c == ';')
    {
        return Err(WebViewError::WebView(
            "cookie domain contains invalid characters".to_string(),
        ));
    }
    Ok(())
}

fn cookie_delete_domain_matches(candidate: &str, requested: &str) -> bool {
    let candidate = candidate
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let requested = requested
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    !candidate.is_empty() && candidate == requested
}

fn cookie_domain_attribute(domain: &str) -> String {
    let trimmed = domain.trim();
    if trimmed.starts_with('.') {
        trimmed.to_string()
    } else {
        format!(".{trimmed}")
    }
}

struct CookieDeleteCompletionState {
    pending: usize,
    enumerated: bool,
    sender: Option<oneshot::Sender<Result<(), WebViewError>>>,
}

fn finish_cookie_delete_if_done(state: &Arc<Mutex<CookieDeleteCompletionState>>) {
    let sender = {
        let Ok(mut guard) = state.lock() else {
            return;
        };
        if guard.enumerated && guard.pending == 0 {
            guard.sender.take()
        } else {
            None
        }
    };
    if let Some(sender) = sender {
        let _ = sender.send(Ok(()));
    }
}

#[cfg(all(feature = "webview-input", target_os = "macos"))]
unsafe extern "C" {
    fn CGEventCreateScrollWheelEvent(
        source: *mut c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        ...
    ) -> Option<std::ptr::NonNull<CGEvent>>;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
}

/// Hold an `NSProcessInfo` activity for the rest of the process: user
/// initiated (idle system sleep still allowed) and latency critical, so App
/// Nap does not coalesce the timers a development session relies on.
pub(super) fn begin_development_activity() {
    const NS_ACTIVITY_USER_INITIATED_ALLOWING_IDLE_SYSTEM_SLEEP: u64 = 0x00EF_FFFF;
    const NS_ACTIVITY_LATENCY_CRITICAL: u64 = 0xFF_0000_0000;
    let begin = || unsafe {
        let info: *mut AnyObject = msg_send![class!(NSProcessInfo), processInfo];
        if info.is_null() {
            return;
        }
        let reason = NSString::from_str("LingXia development session");
        let activity: *mut AnyObject = msg_send![
            info,
            beginActivityWithOptions: NS_ACTIVITY_USER_INITIATED_ALLOWING_IDLE_SYSTEM_SLEEP
                | NS_ACTIVITY_LATENCY_CRITICAL,
            reason: &*reason
        ];
        if !activity.is_null() {
            // The activity lasts while its token lives: keep it for good.
            let _: *mut AnyObject = msg_send![activity, retain];
        }
    };
    if MainThreadMarker::new().is_some() {
        begin();
    } else {
        DispatchQueue::main().exec_async(begin);
    }
}

/// The `accept` list of the file input that is about to open the macOS open
/// panel. WebKit's public `WKOpenPanelParameters` carries only "multiple" and
/// "directories", so a page script reports the input's `accept` when the
/// input is activated (a click, a label click, a key press, or
/// `showPicker()`), and the open panel request that follows picks it up. The
/// report and the request travel on the same connection from the web
/// process, so the report arrives first.
///
/// The hint only narrows the chooser for the page that sent it, so a page
/// that lies about it gains nothing.
#[cfg(target_os = "macos")]
mod file_input_hint {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    pub(super) const HANDLER: &str = "LingXiaFileInput";

    /// The open panel request follows the activation at once; anything older
    /// belongs to an input whose chooser never opened.
    const FRESH_FOR: Duration = Duration::from_secs(5);
    const MAX_ACCEPT_BYTES: usize = 4096;
    const MAX_ACCEPT_TOKENS: usize = 64;

    pub(super) const SCRIPT: &str = r#"
        (function() {
            if (window.__lingxiaFileInputHint) return;
            Object.defineProperty(window, '__lingxiaFileInputHint', { value: true });
            function report(el) {
                try {
                    if (!el || el.tagName !== 'INPUT' || String(el.type).toLowerCase() !== 'file') return;
                    window.webkit.messageHandlers.LingXiaFileInput.postMessage(
                        JSON.stringify({ accept: String(el.accept || '') }));
                } catch (_) {}
            }
            document.addEventListener('click', function(event) {
                var path = event.composedPath ? event.composedPath() : [event.target];
                for (var i = 0; i < path.length; i++) {
                    var node = path[i];
                    if (node && node.tagName === 'INPUT') { report(node); return; }
                }
            }, true);
            var showPicker = HTMLInputElement.prototype.showPicker;
            if (typeof showPicker === 'function') {
                HTMLInputElement.prototype.showPicker = function() {
                    report(this);
                    return showPicker.apply(this, arguments);
                };
            }
        })();
    "#;

    /// Per WebView (by native pointer): when its input reported, and what.
    type Hints = HashMap<usize, (Instant, Vec<String>)>;

    fn hints() -> &'static Mutex<Hints> {
        static HINTS: OnceLock<Mutex<Hints>> = OnceLock::new();
        HINTS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    /// The accept tokens in a page report, or `None` for a malformed one.
    pub(super) fn parse(message: &str) -> Option<Vec<String>> {
        if message.len() > MAX_ACCEPT_BYTES {
            return None;
        }
        let value: serde_json::Value = serde_json::from_str(message).ok()?;
        let accept = value.get("accept")?.as_str()?;
        Some(
            accept
                .split(',')
                .map(str::trim)
                .filter(|token| !token.is_empty())
                .take(MAX_ACCEPT_TOKENS)
                .map(str::to_string)
                .collect(),
        )
    }

    pub(super) fn record(webview: usize, message: &str) {
        let Some(accept) = parse(message) else {
            return;
        };
        let Ok(mut hints) = hints().lock() else {
            return;
        };
        let now = Instant::now();
        hints.retain(|_, (at, _)| now.duration_since(*at) < FRESH_FOR);
        hints.insert(webview, (now, accept));
    }

    /// The accept list reported for this WebView's input, if it is fresh.
    pub(super) fn take(webview: usize) -> Vec<String> {
        let Ok(mut hints) = hints().lock() else {
            return Vec::new();
        };
        match hints.remove(&webview) {
            Some((at, accept)) if at.elapsed() < FRESH_FOR => accept,
            _ => Vec::new(),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_the_accept_list_a_page_reports() {
            assert_eq!(
                parse(r#"{"accept":" image/*, .PDF ,,text/csv "}"#),
                Some(vec![
                    "image/*".to_string(),
                    ".PDF".to_string(),
                    "text/csv".to_string()
                ])
            );
            assert_eq!(parse(r#"{"accept":""}"#), Some(Vec::new()));
            assert_eq!(parse(r#"{"accept":5}"#), None);
            assert_eq!(parse("not json"), None);
            let long = format!(r#"{{"accept":"{}"}}"#, "a".repeat(MAX_ACCEPT_BYTES));
            assert_eq!(parse(&long), None);
        }

        #[test]
        fn an_open_panel_takes_the_hint_once() {
            record(0x5eed, r#"{"accept":".txt"}"#);
            assert_eq!(take(0x5eed), vec![".txt".to_string()]);
            assert!(take(0x5eed).is_empty());
            assert!(take(0xdead).is_empty());
        }
    }
}

fn source_page_url_from_webview(webview: *mut AnyObject) -> Option<String> {
    unsafe {
        if webview.is_null() {
            return None;
        }
        let current_url: *mut AnyObject = msg_send![webview, URL];
        if current_url.is_null() {
            return None;
        }
        let absolute: *mut AnyObject = msg_send![current_url, absoluteString];
        if absolute.is_null() {
            return None;
        }
        let url_cstring: *const std::ffi::c_char = msg_send![absolute, UTF8String];
        if url_cstring.is_null() {
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr(url_cstring)
                .to_string_lossy()
                .to_string(),
        )
    }
}

fn complete_open_panel_request(completion_ptr: usize, value: *mut AnyObject) {
    let completion_ptr = completion_ptr as *mut Block<dyn Fn(*mut AnyObject)>;
    let Some(handler) = (unsafe { RcBlock::from_raw(completion_ptr) }) else {
        return;
    };
    handler.call((value,));
}

/// Sends a message without arguments that WebKit's objects only pass on: no method stands for it,
/// so `msg_send!` panics in a debug build.
///
/// # Safety
/// `object` answers `selector` with an object of type `T` or nil.
unsafe fn forwarded<T: Message>(object: &AnyObject, selector: Sel) -> Option<Retained<T>> {
    unsafe { Retained::retain(forwarded_value::<*mut T>(object, selector)) }
}

/// As [`forwarded`], for an answer of type `T`: a pointer or a number.
unsafe fn forwarded_value<T: Copy>(object: &AnyObject, selector: Sel) -> T {
    let send: unsafe extern "C-unwind" fn(*const AnyObject, Sel) -> T =
        unsafe { std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()) };
    unsafe { send(object, selector) }
}

/// What to ask for the server that wants a user name and a password in a view at `page`. `None`
/// for a proxy, and for certificates, which are WebKit's to judge.
///
/// # Safety
/// `challenge` is an `NSURLAuthenticationChallenge`, or WebKit's stand-in for one.
unsafe fn login_asked(challenge: &AnyObject, page: &str) -> Option<js_dialog::LoginQuestion> {
    unsafe {
        let space = forwarded::<AnyObject>(challenge, sel!(protectionSpace))?;
        let method = forwarded::<NSString>(&space, sel!(authenticationMethod))?;
        let asks = [
            NSURLAuthenticationMethodDefault,
            NSURLAuthenticationMethodHTTPBasic,
            NSURLAuthenticationMethodHTTPDigest,
            NSURLAuthenticationMethodNTLM,
        ]
        .contains(&&*method);
        // Nil unless a proxy asks.
        let proxy = forwarded::<NSString>(&space, sel!(proxyType));
        if !asks || proxy.is_some() {
            return None;
        }
        Some(js_dialog::login_question(
            &forwarded::<NSString>(&space, sel!(protocol))?.to_string(),
            &forwarded::<NSString>(&space, sel!(host))?.to_string(),
            forwarded_value(&space, sel!(port)),
            page,
        ))
    }
}

/// Whose name a dialog carries: the host of the asking frame's origin, else what its URL says.
fn frame_title(frame: *mut AnyObject) -> String {
    let Some(frame) = (unsafe { (frame as *const objc2_web_kit::WKFrameInfo).as_ref() }) else {
        return dialog_title("");
    };
    unsafe {
        let host = frame.securityOrigin().host().to_string();
        if !host.is_empty() {
            return host;
        }
        let url = frame.request().URL().and_then(|url| url.absoluteString());
        dialog_title(&url.map(|url| url.to_string()).unwrap_or_default())
    }
}

struct NwOwned(*mut AnyObject);

impl NwOwned {
    fn new(ptr: *mut AnyObject, what: &str) -> Result<Self, WebViewError> {
        if ptr.is_null() {
            Err(WebViewError::WebView(format!(
                "Failed to create Apple {}",
                what
            )))
        } else {
            Ok(Self(ptr))
        }
    }

    fn as_mut_ptr(&self) -> *mut AnyObject {
        self.0
    }
}

impl Drop for NwOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                nw_release(self.0);
            }
        }
    }
}

fn supports_proxy_configurations(store: &WKWebsiteDataStore) -> bool {
    unsafe {
        let supported: objc2::runtime::Bool =
            msg_send![store, respondsToSelector: objc2::sel!(setProxyConfigurations:)];
        supported.as_bool()
    }
}

fn apply_proxy_to_data_store(
    store: &WKWebsiteDataStore,
    config: Option<&ProxyConfig>,
) -> Result<(), WebViewError> {
    if !supports_proxy_configurations(store) {
        return Err(WebViewError::WebView(
            "proxyConfigurations API is unavailable on this Apple runtime".to_string(),
        ));
    }

    unsafe {
        match config {
            Some(proxy) => {
                let host = CString::new(proxy.host.as_str()).map_err(|_| {
                    WebViewError::WebView("Apple proxy host contains interior NUL byte".to_string())
                })?;
                let port = CString::new(proxy.port.to_string()).map_err(|_| {
                    WebViewError::WebView("Apple proxy port contains interior NUL byte".to_string())
                })?;
                // `nw_*_create*` returns +1 objects; release explicitly via Drop guard.
                let endpoint = NwOwned::new(
                    nw_endpoint_create_host(host.as_ptr(), port.as_ptr()),
                    "proxy endpoint",
                )?;

                // HTTP CONNECT proxies relay TCP streams (HTTP and HTTPS over TCP).
                let proxy_config = NwOwned::new(
                    nw_proxy_config_create_http_connect(
                        endpoint.as_mut_ptr(),
                        std::ptr::null_mut(),
                    ),
                    "HTTP CONNECT proxy configuration",
                )?;
                nw_proxy_config_set_failover_allowed(proxy_config.as_mut_ptr(), false);

                for rule in &proxy.bypass {
                    let trimmed = rule.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let domain = CString::new(trimmed).map_err(|_| {
                        WebViewError::WebView(
                            "Apple proxy bypass rule contains interior NUL byte".to_string(),
                        )
                    })?;
                    nw_proxy_config_add_excluded_domain(proxy_config.as_mut_ptr(), domain.as_ptr());
                }

                let configs: *mut NSArray<AnyObject> =
                    msg_send![class!(NSArray), arrayWithObject: proxy_config.as_mut_ptr()];
                let _: () = msg_send![store, setProxyConfigurations: configs];
            }
            None => {
                let empty_configs: *mut NSArray<AnyObject> = msg_send![class!(NSArray), array];
                let _: () = msg_send![store, setProxyConfigurations: empty_configs];
            }
        }
    }

    Ok(())
}

#[cfg(target_os = "ios")]
fn is_iphone_idiom() -> bool {
    const UI_USER_INTERFACE_IDIOM_PHONE: isize = 0;
    let Some(device_class) = objc2::runtime::AnyClass::get(c"UIDevice") else {
        return false;
    };
    unsafe {
        let device: *mut AnyObject = msg_send![device_class, currentDevice];
        if device.is_null() {
            return false;
        }
        let idiom: isize = msg_send![device, userInterfaceIdiom];
        idiom == UI_USER_INTERFACE_IDIOM_PHONE
    }
}

thread_local! {
    // Weak references preserve private-store lifetimes while allowing a host
    // to update their proxy alongside the persistent browser store.
    static PRIVATE_BROWSER_STORES: RefCell<Vec<(Weak<WKWebsiteDataStore>, Option<ProxyConfig>)>> = const { RefCell::new(Vec::new()) };
}

/// Whether a store's proxy must be written. WebKit interrupts networking when
/// `proxyConfigurations` is written, so opening another tab or reusing an
/// endpoint must not reset existing tabs; `force` is the explicit reset.
/// `applied` is `None` until the store has been written once.
fn proxy_write_needed(
    applied: Option<&Option<ProxyConfig>>,
    requested: Option<&ProxyConfig>,
    force: bool,
) -> bool {
    force || applied.map(Option::as_ref) != Some(requested)
}

fn apply_proxy_to_default_store(
    store: &WKWebsiteDataStore,
    config: Option<&ProxyConfig>,
    force: bool,
) -> Result<(), WebViewError> {
    static APPLIED: Mutex<Option<Option<ProxyConfig>>> = Mutex::new(None);
    let mut applied = APPLIED.lock().unwrap_or_else(|error| error.into_inner());
    if !proxy_write_needed(applied.as_ref(), config, force) {
        return Ok(());
    }
    apply_proxy_to_data_store(store, config)?;
    *applied = Some(config.cloned());
    Ok(())
}

fn apply_http_proxy_on_main(
    config: Option<&ProxyConfig>,
    force: bool,
    mtm: MainThreadMarker,
) -> Result<ProxyApplyReport, WebViewError> {
    let store = unsafe { WKWebsiteDataStore::defaultDataStore(mtm) };
    if !supports_proxy_configurations(&store) {
        return Ok(ProxyApplyReport::unsupported(
            "Apple proxy requires iOS 17+ / macOS 14+",
        ));
    }

    apply_proxy_to_default_store(&store, config, force)?;
    PRIVATE_BROWSER_STORES.with(|stores| {
        let mut stores = stores.borrow_mut();
        stores.retain(|(store, _)| store.load().is_some());
        for (store, applied) in stores.iter_mut() {
            if proxy_write_needed(Some(&*applied), config, force)
                && let Some(store) = store.load()
            {
                apply_proxy_to_data_store(&store, config)?;
                *applied = config.cloned();
            }
        }
        Ok::<(), WebViewError>(())
    })?;
    let report = if config.is_some() {
        ProxyApplyReport::applied(ProxyActivation::EffectiveNow)
    } else {
        ProxyApplyReport::cleared(ProxyActivation::EffectiveNow)
    };
    Ok(report)
}

/// Run `f` on the main thread and wait for its result. Proxy applies run their
/// whole locked section here, so no thread holds the proxy lock while it waits
/// for the main thread.
pub(crate) fn run_on_main_blocking<R: Send + 'static>(
    f: impl FnOnce() -> R + Send + 'static,
) -> Result<R, WebViewError> {
    if MainThreadMarker::new().is_some() {
        return Ok(f());
    }
    let (tx, rx) = sync_channel(1);
    DispatchQueue::main().exec_async(move || {
        let _ = tx.send(f());
    });
    rx.recv()
        .map_err(|_| WebViewError::WebView("Main thread dropped the Apple proxy apply".to_string()))
}

pub(crate) fn apply_http_proxy(
    config: Option<&ProxyConfig>,
    force: bool,
) -> Result<ProxyApplyReport, WebViewError> {
    if let Some(mtm) = MainThreadMarker::new() {
        return apply_http_proxy_on_main(config, force, mtm);
    }

    let config_owned = config.cloned();
    let (tx, rx) = sync_channel(1);
    DispatchQueue::main().exec_async(move || {
        let result = match MainThreadMarker::new() {
            Some(mtm) => apply_http_proxy_on_main(config_owned.as_ref(), force, mtm),
            None => Err(WebViewError::WebView(
                "No MainThreadMarker available on main thread".to_string(),
            )),
        };
        let _ = tx.send(result);
    });

    rx.recv().map_err(|_| {
        WebViewError::WebView("Failed to receive Apple proxy apply result".to_string())
    })?
}

/// Outcome of normalizing a native navigation failure: cancellation is
/// control flow and never becomes an application-visible `LoadError`.
enum AppleNavigationFailure {
    Cancelled,
    Error(LoadError),
}

/// Normalize a raw `*mut NSError` from a failed navigation.
///
/// # Safety
/// `error` must be either null or a valid `NSError` pointer.
unsafe fn ns_error_to_navigation_failure(error: *mut NSError) -> AppleNavigationFailure {
    if error.is_null() {
        return AppleNavigationFailure::Error(LoadError {
            failing_url: None,
            kind: LoadErrorKind::Unknown,
            description: "unknown error".to_string(),
        });
    }
    let description = {
        let s: *mut NSString = unsafe { msg_send![error, localizedDescription] };
        unsafe { s.as_ref() }
            .map(|v| v.to_string())
            .unwrap_or_else(|| "unknown error".to_string())
    };
    let error_code: i64 = unsafe { msg_send![error, code] };
    let url = {
        let user_info: *mut AnyObject = unsafe { msg_send![error, userInfo] };
        if user_info.is_null() {
            None
        } else {
            // WebKit no longer sends the address as a string beside it.
            let key = NSString::from_str("NSErrorFailingURLKey");
            let val: *mut NSURL = unsafe { msg_send![user_info, objectForKey: &*key] };
            unsafe { val.as_ref() }
                .and_then(|url| url.absoluteString())
                .map(|url| url.to_string())
        }
    };
    let domain: Option<Retained<NSString>> = unsafe { msg_send![error, domain] };
    // WebKit names a load the response policy ended, such as a download, "interrupted".
    let by_policy =
        error_code == 102 && domain.is_some_and(|domain| domain.to_string() == "WebKitErrorDomain");
    // NSURLErrorCancelled — supersession, explicit stop, or policy rejection.
    if error_code == -999 || by_policy {
        return AppleNavigationFailure::Cancelled;
    }
    let kind = match error_code {
        -1001 => LoadErrorKind::Timeout,
        -1002 => LoadErrorKind::InvalidUrl,
        -1003 | -1006 => LoadErrorKind::Dns,
        -1004 | -1005 | -1009 => LoadErrorKind::Network,
        -1022 | -1206..=-1200 => LoadErrorKind::Security,
        -1100 => LoadErrorKind::NotFound,
        _ => {
            let desc = description.trim().to_ascii_lowercase();
            if desc.is_empty() {
                LoadErrorKind::Unknown
            } else if desc.contains("dns")
                || desc.contains("host")
                || desc.contains("name not resolved")
            {
                LoadErrorKind::Dns
            } else if desc.contains("timeout") || desc.contains("timed out") {
                LoadErrorKind::Timeout
            } else if desc.contains("ssl")
                || desc.contains("tls")
                || desc.contains("certificate")
                || desc.contains("secure connection")
            {
                LoadErrorKind::Security
            } else if desc.contains("cancel") || desc.contains("aborted") {
                return AppleNavigationFailure::Cancelled;
            } else if desc.contains("bad url")
                || desc.contains("invalid url")
                || desc.contains("malformed")
                || desc.contains("unsupported scheme")
            {
                LoadErrorKind::InvalidUrl
            } else if desc.contains("not found") || desc.contains("no such file") {
                LoadErrorKind::NotFound
            } else if desc.contains("network")
                || desc.contains("offline")
                || desc.contains("internet")
                || desc.contains("connect")
                || desc.contains("connection")
            {
                LoadErrorKind::Network
            } else {
                LoadErrorKind::Unknown
            }
        }
    };
    AppleNavigationFailure::Error(LoadError {
        failing_url: url,
        kind,
        description,
    })
}

/// Last adapter-initiated load URL per webtag: the `Started` fallback when
/// the provisional URL is not yet set on the WKWebView.
static LAST_REQUESTED_URLS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
> = std::sync::OnceLock::new();

pub(crate) fn record_requested_url(webtag: &WebTag, url: &str) {
    let map = LAST_REQUESTED_URLS.get_or_init(|| std::sync::Mutex::new(Default::default()));
    map.lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(webtag.key().to_string(), url.to_string());
}

fn last_requested_url(webtag: &WebTag) -> Option<String> {
    LAST_REQUESTED_URLS
        .get()?
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(webtag.key())
        .cloned()
}

/// Normalize and submit a failed-navigation callback: cancellations terminate
/// as `Cancelled`, everything else as `Failed`, keyed by WKNavigation identity.
fn submit_navigation_failure(
    webtag: &WebTag,
    native_view_id: NativeWebViewId,
    navigation: *mut AnyObject,
    error: *mut NSError,
) {
    let key = unsafe { navigation.as_ref() }.map(apple_navigation_object_key);
    let result = match unsafe { ns_error_to_navigation_failure(error) } {
        AppleNavigationFailure::Cancelled => {
            log::debug!("Cancelled navigation webtag={webtag}");
            NativeNavigationResult::Cancelled(None)
        }
        AppleNavigationFailure::Error(load_error) => {
            log::warn!(
                "WebView navigation failed webtag={webtag} error={:?}",
                load_error.kind
            );
            NativeNavigationResult::Failed(load_error)
        }
    };
    normalizer::submit(
        webtag,
        native_view_id,
        NativeSignal::NavigationFinished { key, result },
    );
}

/// Resolve a native callback only while its concrete WKWebView still owns the
/// logical tag. A retired delegate can otherwise invoke a replacement's
/// navigation, scheme, download, or chooser handlers.
fn native_callback_identity_matches(
    callback_native_view_id: NativeWebViewId,
    registered_native_view_id: NativeWebViewId,
) -> bool {
    callback_native_view_id == registered_native_view_id
}

fn current_native_callback_webview(
    webtag: &WebTag,
    native_view_id: NativeWebViewId,
) -> Option<Arc<crate::WebView>> {
    find_webview_by_native_view_id(webtag, native_view_id).filter(|webview| {
        native_callback_identity_matches(native_view_id, webview.native_view_id())
    })
}

// KVO observer that turns WKWebView observable state (URL, title,
// back/forward availability) into WebViewDelegate state callbacks, so Rust
// consumers have one platform-adapter source of truth and host UI layers
// never mirror these values into Rust themselves.
pub struct LingXiaWebViewStateObserverIvars {
    webtag: WebTag,
    native_view_id: NativeWebViewId,
}

thread_local! {
    /// Per WKWebView, by address: the entry its history begins with once an owner had it forget
    /// what came before. WebKit cannot drop the entries themselves.
    static HISTORY_FLOORS: RefCell<HashMap<usize, Retained<AnyObject>>> =
        RefCell::new(HashMap::new());
}

unsafe fn current_history_item(webview: *mut AnyObject) -> Option<Retained<AnyObject>> {
    unsafe {
        let list: *mut AnyObject = msg_send![webview, backForwardList];
        let item: *mut AnyObject = msg_send![list, currentItem];
        Retained::retain(item)
    }
}

unsafe fn current_history_url(webview: *mut AnyObject) -> Option<String> {
    unsafe {
        let item = current_history_item(webview)?;
        let url: Option<Retained<NSURL>> = msg_send![&*item, URL];
        Some(url?.absoluteString()?.to_string())
    }
}

fn submit_back_forward(webtag: &WebTag, native_view_id: NativeWebViewId, webview: *mut AnyObject) {
    let can_go_back: objc2::runtime::Bool = unsafe { msg_send![webview, canGoBack] };
    let can_go_forward: objc2::runtime::Bool = unsafe { msg_send![webview, canGoForward] };
    let at_floor = HISTORY_FLOORS.with_borrow(|floors| {
        floors.get(&(webview as usize)).is_some_and(|floor| {
            unsafe { current_history_item(webview) }
                .is_some_and(|item| std::ptr::eq(&*item, &**floor))
        })
    });
    normalizer::submit(
        webtag,
        native_view_id,
        NativeSignal::BackForwardChanged {
            can_go_back: can_go_back.as_bool() && !at_floor,
            can_go_forward: can_go_forward.as_bool(),
        },
    );
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "LingXiaWebViewStateObserver"]
    #[thread_kind = MainThreadOnly]
    #[ivars = LingXiaWebViewStateObserverIvars]
    pub struct LingXiaWebViewStateObserver;

    unsafe impl NSObjectProtocol for LingXiaWebViewStateObserver {}

    impl LingXiaWebViewStateObserver {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value_for_key_path(
            &self,
            key_path: *mut NSString,
            object: *mut AnyObject,
            _change: *mut AnyObject,
            _context: *mut std::ffi::c_void,
        ) {
            let webtag = &self.ivars().webtag;
            let native_view_id = self.ivars().native_view_id;
            let key = unsafe { key_path.as_ref() }
                .map(|s| s.to_string())
                .unwrap_or_default();
            match key.as_str() {
                "URL" => {
                    if let Some(url) = source_page_url_from_webview(object) {
                        normalizer::submit(
                            webtag,
                            native_view_id,
                            NativeSignal::LocationChanged { url },
                        );
                    }
                }
                "title" => {
                    let title: *mut AnyObject = unsafe { msg_send![object, title] };
                    let title = LingXiaNavigationDelegate::nsstring_ptr_to_string(title)
                        .filter(|title| !title.is_empty());
                    normalizer::submit(
                        webtag,
                        native_view_id,
                        NativeSignal::TitleChanged { title },
                    );
                }
                "canGoBack" | "canGoForward" => {
                    submit_back_forward(webtag, native_view_id, object);
                }
                "loading" => {
                    let loading: objc2::runtime::Bool = unsafe { msg_send![object, isLoading] };
                    if !loading.as_bool() {
                        normalizer::submit(webtag, native_view_id, NativeSignal::LoadingEnded);
                    }
                }
                _ => {}
            }
        }
    }
);

const WEBVIEW_STATE_KEY_PATHS: [&str; 5] = ["URL", "title", "canGoBack", "canGoForward", "loading"];

impl LingXiaWebViewStateObserver {
    fn new(
        webtag: WebTag,
        native_view_id: NativeWebViewId,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let observer = mtm.alloc::<LingXiaWebViewStateObserver>().set_ivars(
            LingXiaWebViewStateObserverIvars {
                webtag,
                native_view_id,
            },
        );
        unsafe { msg_send![super(observer), init] }
    }

    /// Register KVO for the observed key paths (`NSKeyValueObservingOptionNew`;
    /// values are re-read from the webview when a change fires).
    unsafe fn observe(&self, webview: *mut AnyObject) {
        for key in WEBVIEW_STATE_KEY_PATHS {
            let key = NSString::from_str(key);
            let _: () = unsafe {
                msg_send![
                    webview,
                    addObserver: self,
                    forKeyPath: &*key,
                    options: 0x01usize,
                    context: std::ptr::null_mut::<std::ffi::c_void>()
                ]
            };
        }
    }

    unsafe fn unobserve(&self, webview: *mut AnyObject) {
        HISTORY_FLOORS.with_borrow_mut(|floors| floors.remove(&(webview as usize)));
        for key in WEBVIEW_STATE_KEY_PATHS {
            let key = NSString::from_str(key);
            let _: () = unsafe { msg_send![webview, removeObserver: self, forKeyPath: &*key] };
        }
    }
}

// Custom Navigation Delegate for handling page lifecycle events
pub struct LingXiaNavigationDelegateIvars {
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    intercept_https_navigation: bool,
    pending_browser_download_url: RefCell<Option<String>>,
    /// The document's address when it came.
    committed_url: RefCell<Option<String>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "LingXiaNavigationDelegate"]
    #[thread_kind = MainThreadOnly]
    #[ivars = LingXiaNavigationDelegateIvars]
    pub struct LingXiaNavigationDelegate;

    unsafe impl NSObjectProtocol for LingXiaNavigationDelegate {}

    impl LingXiaNavigationDelegate {
        /// Sent by the SDK's web view classes, which see the input.
        #[unsafe(method(lingxiaPersonActed))]
        fn person_acted(&self) {
            let ivars = self.ivars();
            crate::webview::person_acted(&ivars.webtag, ivars.native_view_id, false);
        }
    }

    unsafe impl WKNavigationDelegate for LingXiaNavigationDelegate {
        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start_provisional_navigation(
            &self,
            webview: *mut AnyObject,
            navigation: &WKNavigation,
        ) {
            let webtag = &self.ivars().webtag;
            // Requested URL: the provisional URL, falling back to the last
            // adapter-initiated load. Captured here, on the callback thread.
            let url = source_page_url_from_webview(webview)
                .or_else(|| last_requested_url(webtag))
                .unwrap_or_else(|| "about:blank".to_string());
            normalizer::submit(
                webtag,
                self.ivars().native_view_id,
                NativeSignal::NavigationStarted {
                    key: Some(apple_navigation_object_key(navigation)),
                    url,
                },
            );
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit_navigation(&self, webview: *mut AnyObject, navigation: &WKNavigation) {
            let webtag = &self.ivars().webtag;
            let native_view_id = self.ivars().native_view_id;
            if let Some(url) = source_page_url_from_webview(webview) {
                self.ivars().committed_url.replace(Some(url.clone()));
                normalizer::submit(
                    webtag,
                    native_view_id,
                    NativeSignal::LocationChanged { url },
                );
            }
            // What the document before asked goes with it.
            if let Some(managed) = current_native_callback_webview(webtag, native_view_id) {
                managed.inner.dismiss_js_dialogs();
            }
            // Commit evidence: the displayed document was replaced.
            normalizer::submit(
                webtag,
                native_view_id,
                NativeSignal::DocumentCommitted {
                    key: Some(apple_navigation_object_key(navigation)),
                },
            );
            // `canGoBack` stays true past a floor, so WebKit does not report the step off it.
            submit_back_forward(webtag, native_view_id, webview);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, webview: *mut AnyObject, navigation: *mut AnyObject) {
            let webtag = &self.ivars().webtag;
            let native_view_id = self.ivars().native_view_id;
            let title: *mut AnyObject = unsafe { msg_send![webview, title] };
            if let Some(title) = LingXiaNavigationDelegate::nsstring_ptr_to_string(title)
                .filter(|title| !title.is_empty())
            {
                normalizer::submit(
                    webtag,
                    native_view_id,
                    NativeSignal::TitleChanged { title: Some(title) },
                );
            }
            // Final URL captured inside the callback; nil navigation maps to
            // the active attempt via a keyless finish.
            let final_url =
                source_page_url_from_webview(webview).unwrap_or_else(|| "about:blank".to_string());
            normalizer::submit(
                webtag,
                native_view_id,
                NativeSignal::NavigationFinished {
                    key: unsafe { navigation.as_ref() }.map(apple_navigation_object_key),
                    result: NativeNavigationResult::Succeeded { final_url },
                },
            );
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional_navigation(
            &self,
            _webview: *mut AnyObject,
            _navigation: *mut AnyObject,
            error: *mut NSError,
        ) {
            submit_navigation_failure(
                &self.ivars().webtag,
                self.ivars().native_view_id,
                _navigation,
                error,
            );
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail_navigation(
            &self,
            _webview: *mut AnyObject,
            _navigation: *mut AnyObject,
            error: *mut NSError,
        ) {
            submit_navigation_failure(
                &self.ivars().webtag,
                self.ivars().native_view_id,
                _navigation,
                error,
            );
        }

        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn did_receive_authentication_challenge(
            &self,
            webview: *mut AnyObject,
            challenge: &AnyObject,
            completion_handler: *mut AnyObject,
        ) {
            let handler = unsafe {
                &*(completion_handler
                    as *const Block<
                        dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
                    >)
            }
            .copy();
            // WebKit's own way: the page the server has for who does not sign in.
            let refuse = |handler: &Block<
                dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
            >| {
                handler.call((
                    NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                    std::ptr::null_mut(),
                ));
            };
            let ivars = self.ivars();
            let managed = current_native_callback_webview(&ivars.webtag, ivars.native_view_id);
            // The address on its way, while one is.
            let page = source_page_url_from_webview(webview).unwrap_or_default();
            let Some((managed, question)) =
                managed.zip(unsafe { login_asked(challenge, &page) })
            else {
                refuse(&handler);
                return;
            };
            managed.inner.ui_delegate.show_js_dialog(
                webview,
                DialogKind::Login,
                &NSString::from_str(&question.message),
                std::ptr::null_mut(),
                &question.title,
                Box::new(move |accepted, user, password| {
                    let (Some(user), Some(password), true) = (user, password, accepted) else {
                        refuse(&handler);
                        return;
                    };
                    let credential = NSURLCredential::credentialWithUser_password_persistence(
                        user,
                        password,
                        NSURLCredentialPersistence::ForSession,
                    );
                    handler.call((
                        NSURLSessionAuthChallengeDisposition::UseCredential,
                        Retained::as_ptr(&credential).cast_mut(),
                    ));
                }),
            );
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, webview: *mut AnyObject) {
            let webtag = &self.ivars().webtag;
            let native_view_id = self.ivars().native_view_id;
            invalidate_terminated_content_process(webtag, native_view_id);
            let managed = current_native_callback_webview(webtag, native_view_id);
            if let Some(managed) = &managed {
                managed.inner.dismiss_js_dialogs();
            }
            if let Some(delegate) = managed.and_then(|managed| managed.get_delegate()) {
                // SDK document-owned views must be released synchronously,
                // before the delegate can reload the surviving WKWebView.
                unsafe {
                    let center: *mut AnyObject =
                        msg_send![class!(NSNotificationCenter), defaultCenter];
                    let name = NSString::from_str("LingXiaWebContentProcessDidTerminate");
                    let _: () = msg_send![center, postNotificationName: &*name, object: webview];
                }
                delegate.on_web_content_process_terminated(native_view_id);
            }
        }

        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy_for_navigation_action(
            &self,
            webview: *mut AnyObject,
            navigation_action: *mut AnyObject,
            decision_handler: *mut AnyObject,
        ) {
            // Helper function to call decision handler with policy
            let call_decision_handler = |policy: i32| {
                let handler: &Block<dyn Fn(i32)> =
                    unsafe { &*(decision_handler as *const Block<dyn Fn(i32)>) };
                handler.call((policy,));
            };

            // Helper function to allow navigation
            let allow_navigation = || call_decision_handler(1); // WKNavigationActionPolicyAllow = 1
            let cancel_navigation = || call_decision_handler(0); // WKNavigationActionPolicyCancel = 0
            // Extract URL from navigation action
            let url = match self.extract_url_from_navigation_action(navigation_action) {
                Some(url) => url,
                None => {
                    allow_navigation();
                    return;
                }
            };

            let webtag = &self.ivars().webtag;
            let target_frame: *mut AnyObject = unsafe { msg_send![navigation_action, targetFrame] };
            let source_frame: *mut AnyObject = unsafe { msg_send![navigation_action, sourceFrame] };
            let navigation_type: WKNavigationType =
                unsafe { msg_send![navigation_action, navigationType] };
            let has_user_gesture = navigation_type_has_user_gesture(navigation_type);
            let navigation_frame = if target_frame.is_null() {
                source_frame
            } else {
                target_frame
            };
            let is_main_frame =
                !navigation_frame.is_null() && unsafe { msg_send![navigation_frame, isMainFrame] };
            let managed_webview =
                current_native_callback_webview(webtag, self.ivars().native_view_id);
            let logged_url = url_without_address(&url);
            log::info!(
                "Apple decidePolicy webtag={} url={} gesture={} main_frame={} intercept_https={}",
                webtag,
                logged_url,
                has_user_gesture,
                is_main_frame,
                self.ivars().intercept_https_navigation
            );

            // Always allow internal inspector/devtools navigations on Apple.
            // These URLs are not page content navigations and must bypass strict handlers.
            let lower_url = url.to_ascii_lowercase();
            let is_internal_inspector_nav = lower_url.starts_with("about:blank")
                || lower_url.starts_with("about:srcdoc")
                || lower_url.starts_with("webkit:")
                || lower_url.starts_with("x-webkit-")
                || lower_url.starts_with("inspector:")
                || lower_url.starts_with("devtools:");
            if is_internal_inspector_nav {
                log::info!(
                    "Apple decidePolicy allow internal-inspector webtag={} url={}",
                    webtag,
                    logged_url
                );
                allow_navigation();
                return;
            }

            // The view is gone to the runtime; what its document still asks for loads nowhere.
            let Some(managed_webview) = managed_webview else {
                cancel_navigation();
                return;
            };

            let should_perform_download = unsafe {
                let value: objc2::runtime::Bool =
                    msg_send![navigation_action, shouldPerformDownload];
                value.as_bool()
            };
            if should_perform_download {
                let rules = managed_webview.effective_options().rules();
                if rules.downloads {
                    self.ivars()
                        .pending_browser_download_url
                        .replace(Some(url.clone()));
                    log::info!(
                        "Apple decidePolicy mark browser download webtag={} url={}",
                        webtag,
                        logged_url
                    );
                    allow_navigation();
                    return;
                }
                if rules.reports_blocked_downloads {
                    // Cancelled before the request is made.
                    log::info!(
                        "Apple decidePolicy blocked download webtag={} url={}",
                        webtag,
                        logged_url
                    );
                    managed_webview.report_blocked_download(&url);
                    cancel_navigation();
                    return;
                }
            }

            if navigation_type == WKNavigationType::LinkActivated && person_acts_are_hidden() {
                crate::webview::person_acted(webtag, self.ivars().native_view_id, true);
            }
            let committed = self.ivars().committed_url.borrow().clone();
            if let Some(left) = site_left_by_the_host(
                navigation_type,
                is_main_frame,
                source_page_url_from_webview(webview).as_deref(),
                committed.as_deref(),
                &url,
            ) {
                // The new address was told before it was known who goes there: once more, in order.
                managed_webview.goes_to(left);
                managed_webview.person_goes();
                managed_webview.goes_to(&url);
            }

            let sends_form = Self::navigation_action_sends_form(navigation_action);
            let shown = source_page_url_from_webview(webview);
            if let Some(address) = address_instead_of_form(
                navigation_type,
                sends_form,
                is_main_frame,
                shown.as_deref(),
                &url,
            ) {
                cancel_navigation();
                if let Err(error) = managed_webview.inner.load_url(address) {
                    log::warn!("Apple reload by address failed webtag={webtag}: {error}");
                }
                return;
            }

            // Check closure-based navigation handler first
            let request =
                crate::NavigationRequest::new(url.clone(), has_user_gesture, is_main_frame)
                    .sending_form(sends_form);
            match managed_webview.handle_navigation(&request) {
                NavigationPolicy::Cancel => {
                    log::info!(
                        "Apple decidePolicy canceled by navigation handler webtag={} url={}",
                        webtag,
                        logged_url
                    );
                    cancel_navigation();
                    return;
                }
                NavigationPolicy::Allow => {} // fall through to existing logic
            }

            // A step back to a form's answer that is no longer kept. WebKit waits for this answer,
            // and a refusal leaves the page and its history as they were.
            if navigation_type == WKNavigationType::FormResubmitted && sends_form {
                let handler =
                    unsafe { &*(decision_handler as *const Block<dyn Fn(i32)>) }.copy();
                managed_webview.inner.ui_delegate.show_js_dialog(
                    webview,
                    DialogKind::SendAgain,
                    &NSString::from_str("lx_browser_ask_send_again"),
                    std::ptr::null_mut(),
                    &dialog_title(&url),
                    Box::new(move |accepted, _, _| handler.call((accepted.into(),))),
                );
                return;
            }

            if !self.ivars().intercept_https_navigation {
                allow_navigation();
                return;
            }

            // Only intercept HTTPS navigation requests
            if !url.starts_with("https://") {
                allow_navigation();
                return;
            }

            // Build HTTP request for lxapp to check
            let http_request = match http::Request::builder()
                .method("GET")
                .uri(&url)
                .body(Vec::new())
            {
                Ok(req) => req,
                Err(_) => {
                    log::warn!("Failed to build HTTP request for URL: {}", logged_url);
                    allow_navigation();
                    return;
                }
            };

            // Dispatch to closure-based scheme handler. This navigation-policy callback does not
            // prove a document relationship for the intercepted request.
            let response = managed_webview.handle_contextual_scheme_request(
                "https",
                ContextualSchemeRequest::new(
                    http_request,
                    managed_webview.native_view_id(),
                    SchemeRequestFrame::Unproven,
                ),
            );
            match response {
                Some(_) => {
                    cancel_navigation();
                }
                None => {
                    allow_navigation();
                }
            }
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_policy_for_navigation_response(
            &self,
            webview: *mut AnyObject,
            navigation_response: *mut AnyObject,
            decision_handler: *mut AnyObject,
        ) {
            let call_decision_handler = |policy: i32| {
                let handler: &Block<dyn Fn(i32)> =
                    unsafe { &*(decision_handler as *const Block<dyn Fn(i32)>) };
                handler.call((policy,));
            };
            let allow_navigation = || call_decision_handler(1); // WKNavigationResponsePolicyAllow
            let cancel_navigation = || call_decision_handler(0); // WKNavigationResponsePolicyCancel

            let webtag = &self.ivars().webtag;
            let Some(managed_webview) =
                current_native_callback_webview(webtag, self.ivars().native_view_id)
            else {
                cancel_navigation();
                return;
            };

            let rules = managed_webview.effective_options().rules();
            if !rules.intercepts_downloads() {
                allow_navigation();
                return;
            }

            let can_show_mime: objc2::runtime::Bool =
                unsafe { msg_send![navigation_response, canShowMIMEType] };
            let maybe_req = self
                .extract_download_request_from_navigation_response(webview, navigation_response);
            let Some(request) = maybe_req else {
                allow_navigation();
                return;
            };

            let disposition_is_attachment = request
                .content_disposition
                .as_ref()
                .map(|value| value.to_ascii_lowercase().contains("attachment"))
                .unwrap_or(false);
            let forced_download = self
                .ivars()
                .pending_browser_download_url
                .borrow_mut()
                .take()
                .as_ref()
                .is_some_and(|pending_url| pending_url == &request.url);
            let should_download =
                forced_download || disposition_is_attachment || !can_show_mime.as_bool();
            if !should_download {
                allow_navigation();
                return;
            }

            let logged_url = url_without_address(&request.url);
            if !rules.downloads {
                log::info!(
                    "Apple blocked download webtag={} url={}",
                    webtag,
                    logged_url
                );
                managed_webview.report_blocked_download(&request.url);
            } else if managed_webview.effective_options().has_download_handler {
                managed_webview.handle_download(request.clone());
                log::info!(
                    "Apple download request dispatched webtag={} url={}",
                    webtag,
                    logged_url
                );
            } else {
                log::info!(
                    "Apple browser download suppressed without handler webtag={} url={}",
                    webtag,
                    logged_url
                );
            }

            // A download never proceeds as an in-webview navigation.
            cancel_navigation();
        }
    }
);

impl LingXiaNavigationDelegate {
    fn nsstring_ptr_to_string(ns: *mut AnyObject) -> Option<String> {
        unsafe {
            if ns.is_null() {
                return None;
            }
            let cstr: *const std::ffi::c_char = msg_send![ns, UTF8String];
            if cstr.is_null() {
                None
            } else {
                Some(std::ffi::CStr::from_ptr(cstr).to_string_lossy().to_string())
            }
        }
    }

    fn navigation_action_sends_form(navigation_action: *mut AnyObject) -> bool {
        let method = unsafe {
            let request: *mut AnyObject = msg_send![navigation_action, request];
            if request.is_null() {
                return false;
            }
            Self::nsstring_ptr_to_string(msg_send![request, HTTPMethod])
        };
        method.is_some_and(|method| method.eq_ignore_ascii_case("POST"))
    }

    /// Extract URL string from navigation action, returns None if extraction fails
    fn extract_url_from_navigation_action(
        &self,
        navigation_action: *mut AnyObject,
    ) -> Option<String> {
        unsafe {
            let request: *mut AnyObject = msg_send![navigation_action, request];
            if request.is_null() {
                return None;
            }

            let url_obj: *mut AnyObject = msg_send![request, URL];
            if url_obj.is_null() {
                return None;
            }

            let url_string: *mut AnyObject = msg_send![url_obj, absoluteString];
            if url_string.is_null() {
                return None;
            }

            let url_cstring: *const std::ffi::c_char = msg_send![url_string, UTF8String];
            if url_cstring.is_null() {
                return None;
            }

            Some(
                std::ffi::CStr::from_ptr(url_cstring)
                    .to_string_lossy()
                    .to_string(),
            )
        }
    }

    fn extract_download_request_from_navigation_response(
        &self,
        webview: *mut AnyObject,
        navigation_response: *mut AnyObject,
    ) -> Option<DownloadRequest> {
        unsafe {
            if navigation_response.is_null() {
                return None;
            }
            let response: *mut AnyObject = msg_send![navigation_response, response];
            if response.is_null() {
                return None;
            }

            let url_obj: *mut AnyObject = msg_send![response, URL];
            if url_obj.is_null() {
                return None;
            }
            let absolute: *mut AnyObject = msg_send![url_obj, absoluteString];
            let url = Self::nsstring_ptr_to_string(absolute)?;

            let mime_type = {
                let mime_obj: *mut AnyObject = msg_send![response, MIMEType];
                Self::nsstring_ptr_to_string(mime_obj)
            };

            let suggested_filename = {
                let name_obj: *mut AnyObject = msg_send![response, suggestedFilename];
                Self::nsstring_ptr_to_string(name_obj)
            };

            let expected_len: i64 = msg_send![response, expectedContentLength];
            let content_length = if expected_len >= 0 {
                Some(expected_len as u64)
            } else {
                None
            };

            let content_disposition = {
                let headers: *mut AnyObject = msg_send![response, allHeaderFields];
                if headers.is_null() {
                    None
                } else {
                    let key = NSString::from_str("Content-Disposition");
                    let value: *mut AnyObject = msg_send![headers, objectForKey: &*key];
                    Self::nsstring_ptr_to_string(value)
                }
            };

            let user_agent = {
                let ua_obj: *mut AnyObject = msg_send![webview, customUserAgent];
                Self::nsstring_ptr_to_string(ua_obj)
            };

            Some(DownloadRequest {
                url,
                user_agent,
                content_disposition,
                mime_type,
                content_length,
                suggested_filename,
                // The view's own address is that of the file already.
                source_page_url: current_history_url(webview),
                cookie: None,
            })
        }
    }
    pub fn new(
        appid: String,
        path: String,
        session_id: Option<u64>,
        native_view_id: NativeWebViewId,
        intercept_https_navigation: bool,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let webtag = WebTag::new(&appid, &path, session_id);
        let delegate =
            mtm.alloc::<LingXiaNavigationDelegate>()
                .set_ivars(LingXiaNavigationDelegateIvars {
                    webtag,
                    native_view_id,
                    intercept_https_navigation,
                    pending_browser_download_url: RefCell::new(None),
                    committed_url: RefCell::new(None),
                });

        unsafe { msg_send![super(delegate), init] }
    }
}

// UI Delegate for what a page asks of its host:
// - Handles target="_blank" / window.open() via closure handler
// - Shows or answers JavaScript alert/confirm/prompt dialogs
// - Decides file choosers and media capture
pub struct LingXiaUIDelegateIvars {
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    dialogs: OpenDialogs,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "LingXiaUIDelegate"]
    #[thread_kind = MainThreadOnly]
    #[ivars = LingXiaUIDelegateIvars]
    pub struct LingXiaUIDelegate;

    unsafe impl NSObjectProtocol for LingXiaUIDelegate {}

    unsafe impl WKUIDelegate for LingXiaUIDelegate {
        #[unsafe(method(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            webview: *mut AnyObject,
            _configuration: &WKWebViewConfiguration,
            navigation_action: *mut AnyObject,
            _window_features: *mut AnyObject,
        ) -> *mut AnyObject {
            unsafe {
                let target_frame: *mut AnyObject = msg_send![navigation_action, targetFrame];
                if target_frame.is_null() {
                    let request: *mut AnyObject = msg_send![navigation_action, request];
                    if !request.is_null() {
                        let url_obj: *mut AnyObject = msg_send![request, URL];
                        if !url_obj.is_null() {
                            let abs: *mut AnyObject = msg_send![url_obj, absoluteString];
                            if !abs.is_null() {
                                let cstr: *const std::ffi::c_char = msg_send![abs, UTF8String];
                                if !cstr.is_null() {
                                    let url = std::ffi::CStr::from_ptr(cstr)
                                        .to_string_lossy()
                                        .to_string();
                                    let webtag = &self.ivars().webtag;
                                    let Some(wv) = current_native_callback_webview(
                                        webtag,
                                        self.ivars().native_view_id,
                                    ) else {
                                        log::debug!(
                                            "Dropping new-window callback from stale Apple WebView ({webtag})"
                                        );
                                        return std::ptr::null_mut();
                                    };
                                    let logged_url = url_without_address(&url);
                                    log::info!(
                                        "Apple createWebView(new-window) webtag={} url={}",
                                        webtag,
                                        logged_url
                                    );
                                    if wv.has_new_window_handler() {
                                        let policy = wv.handle_new_window(&url);
                                        log::info!(
                                            "Apple new-window policy webtag={} url={} policy={:?}",
                                            webtag,
                                            logged_url,
                                            policy
                                        );
                                        match policy {
                                            NewWindowPolicy::LoadInSelf => {
                                                if wv
                                                    .effective_options()
                                                    .rules()
                                                    .new_window_https_upgrade
                                                    && url.len() >= "http://".len()
                                                    && url[..7].eq_ignore_ascii_case("http://")
                                                {
                                                    let upgraded = format!("https://{}", &url[7..]);
                                                    let ns_upgraded = NSString::from_str(&upgraded);
                                                    let upgraded_url_obj: *mut AnyObject = msg_send![
                                                        class!(NSURL),
                                                        URLWithString: &*ns_upgraded
                                                    ];
                                                    if !upgraded_url_obj.is_null() {
                                                        let upgraded_request: *mut AnyObject = msg_send![
                                                            class!(NSURLRequest),
                                                            requestWithURL: upgraded_url_obj
                                                        ];
                                                        if !upgraded_request.is_null() {
                                                            let _: *mut AnyObject = msg_send![webview, loadRequest: upgraded_request];
                                                            log::info!(
                                                                "Apple new-window upgraded http->https webtag={} url={}",
                                                                webtag,
                                                                logged_url
                                                            );
                                                        } else {
                                                            let _: *mut AnyObject = msg_send![webview, loadRequest: request];
                                                            log::warn!(
                                                                "Apple new-window failed to build upgraded request, fallback original webtag={} url={}",
                                                                webtag,
                                                                logged_url
                                                            );
                                                        }
                                                    } else {
                                                        let _: *mut AnyObject = msg_send![webview, loadRequest: request];
                                                        log::warn!(
                                                            "Apple new-window failed to build upgraded URL, fallback original webtag={} url={}",
                                                            webtag,
                                                            logged_url
                                                        );
                                                    }
                                                } else {
                                                    let _: *mut AnyObject =
                                                        msg_send![webview, loadRequest: request];
                                                    log::info!(
                                                        "Apple new-window loaded in self webtag={} url={}",
                                                        webtag,
                                                        logged_url
                                                    );
                                                }
                                            }
                                            NewWindowPolicy::Cancel => {}
                                        }
                                    } else {
                                        // No handler (e.g. runner without the
                                        // browser-shell feature): a target=_blank
                                        // link would otherwise vanish. For browser
                                        // tabs (webtag `app.lingxia.browser:…`;
                                        // literal hardcoded to avoid a dep cycle
                                        // with lingxia-browser) load http/https
                                        // URLs in place instead of dropping them.
                                        let is_browser_tab =
                                            webtag.as_str().starts_with("app.lingxia.browser:");
                                        let scheme = url
                                            .split(':')
                                            .next()
                                            .unwrap_or("")
                                            .to_ascii_lowercase();
                                        let is_web = scheme == "http" || scheme == "https";
                                        if is_browser_tab && is_web {
                                            let _: *mut AnyObject =
                                                msg_send![webview, loadRequest: request];
                                            log::info!(
                                                "Apple new-window loaded in self (no handler) webtag={} url={}",
                                                webtag,
                                                logged_url
                                            );
                                        } else {
                                            log::warn!(
                                                "Apple new-window handler missing webtag={} url={}",
                                                webtag,
                                                logged_url
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Return nil so WebKit does not create a separate window.
            std::ptr::null_mut()
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn run_javascript_alert(
            &self,
            webview: *mut AnyObject,
            message: &NSString,
            frame: *mut AnyObject,
            completion_handler: *mut AnyObject,
        ) {
            let handler = unsafe { &*(completion_handler as *const Block<dyn Fn()>) }.copy();
            self.show_js_dialog(
                webview,
                DialogKind::Alert,
                message,
                std::ptr::null_mut(),
                &frame_title(frame),
                Box::new(move |_, _, _| handler.call(())),
            );
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn run_javascript_confirm(
            &self,
            webview: *mut AnyObject,
            message: &NSString,
            frame: *mut AnyObject,
            completion_handler: *mut AnyObject,
        ) {
            let handler =
                unsafe { &*(completion_handler as *const Block<dyn Fn(objc2::runtime::Bool)>) }
                    .copy();
            self.show_js_dialog(
                webview,
                DialogKind::Confirm,
                message,
                std::ptr::null_mut(),
                &frame_title(frame),
                Box::new(move |accepted, _, _| {
                    handler.call((objc2::runtime::Bool::new(accepted),))
                }),
            );
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn run_javascript_prompt(
            &self,
            webview: *mut AnyObject,
            prompt: &NSString,
            default_text: *mut AnyObject,
            frame: *mut AnyObject,
            completion_handler: *mut AnyObject,
        ) {
            let handler =
                unsafe { &*(completion_handler as *const Block<dyn Fn(*mut AnyObject)>) }.copy();
            self.show_js_dialog(
                webview,
                DialogKind::Prompt,
                prompt,
                default_text,
                &frame_title(frame),
                Box::new(move |accepted, text, _| {
                    let empty = NSString::new();
                    let text = accepted.then(|| text.unwrap_or(&empty));
                    handler.call((text.map_or(std::ptr::null_mut(), |text| {
                        text as *const NSString as *mut AnyObject
                    }),));
                }),
            );
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn run_open_panel(
            &self,
            _webview: *mut AnyObject,
            parameters: *mut AnyObject,
            _frame: *mut AnyObject,
            completion_handler: *mut AnyObject,
        ) {
            let handler: &Block<dyn Fn(*mut AnyObject)> =
                unsafe { &*(completion_handler as *const Block<dyn Fn(*mut AnyObject)>) };

            let request = unsafe {
                let allows_multiple: objc2::runtime::Bool =
                    msg_send![parameters, allowsMultipleSelection];
                #[cfg(target_os = "macos")]
                let allows_directories: objc2::runtime::Bool =
                    msg_send![parameters, allowsDirectories];
                #[cfg(not(target_os = "macos"))]
                let allows_directories = objc2::runtime::Bool::new(false);
                #[cfg(target_os = "macos")]
                let accept_types = file_input_hint::take(_webview as usize);
                #[cfg(not(target_os = "macos"))]
                let accept_types = Vec::new();
                FileChooserRequest {
                    // WebKit's public API does not expose the input's
                    // `accept` list; the page reported it when the input
                    // was activated (see `file_input_hint`).
                    accept_types,
                    allow_multiple: allows_multiple.as_bool(),
                    allow_directories: allows_directories.as_bool(),
                    capture: false,
                    source_page_url: source_page_url_from_webview(_webview),
                }
            };

            let Some(webview) = self.current_webview() else {
                handler.call((std::ptr::null_mut(),));
                return;
            };

            // Copy the completion block before returning from the WebKit callback;
            // otherwise an async chooser response could invoke a dead stack block.
            let completion_ptr = RcBlock::into_raw(handler.copy()) as usize;
            if !webview.handle_file_chooser(request, move |response| {
                let exec = move || match response {
                    FileChooserResponse::Cancel => {
                        complete_open_panel_request(completion_ptr, std::ptr::null_mut());
                    }
                    FileChooserResponse::Error(message) => {
                        log::warn!("Apple file chooser failed: {}", message);
                        complete_open_panel_request(completion_ptr, std::ptr::null_mut());
                    }
                    FileChooserResponse::Files(files) => {
                        let urls: Vec<Retained<NSURL>> = files
                            .into_iter()
                            .filter_map(|file| {
                                if let Some(uri) = file
                                    .uri
                                    .as_ref()
                                    .map(|value| value.trim())
                                    .filter(|value| !value.is_empty())
                                {
                                    let ns = NSString::from_str(uri);
                                    return NSURL::URLWithString(&ns);
                                }
                                let value =
                                    file.path.as_ref().map(|value| value.trim()).unwrap_or("");
                                if value.is_empty() {
                                    return None;
                                }
                                let ns = NSString::from_str(value);
                                Some(NSURL::fileURLWithPath(&ns))
                            })
                            .collect();
                        let array = NSArray::from_retained_slice(&urls);
                        let ptr = (&*array) as *const NSArray<NSURL> as *mut AnyObject;
                        complete_open_panel_request(completion_ptr, ptr);
                    }
                };

                if MainThreadMarker::new().is_some() {
                    exec();
                } else {
                    DispatchQueue::main().exec_async(exec);
                }
            }) {
                log::warn!(
                    "Apple file chooser requested without handler webtag={}",
                    self.ivars().webtag
                );
                complete_open_panel_request(completion_ptr, std::ptr::null_mut());
                return;
            }
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn request_media_capture_permission(
            &self,
            _webview: *mut AnyObject,
            origin: *mut AnyObject,
            frame: *mut AnyObject,
            capture_type: objc2::ffi::NSInteger,
            decision_handler: *mut AnyObject,
        ) {
            // WKPermissionDecision: 0 = Prompt, 1 = Grant, 2 = Deny
            let decide = |decision: objc2::ffi::NSInteger| {
                let handler: &Block<dyn Fn(objc2::ffi::NSInteger)> =
                    unsafe { &*(decision_handler as *const Block<dyn Fn(objc2::ffi::NSInteger)>) };
                handler.call((decision,));
            };
            let Some(webview) = self.current_webview() else {
                decide(2);
                return;
            };
            let rules = webview.effective_options().rules();
            if rules.denies_permissions || rules.denies_capture {
                decide(2);
                return;
            }
            if !rules.embed_mailbox {
                // Keep default WebKit prompt behavior for browser/strict profiles.
                decide(0);
                return;
            }
            if origin.is_null() || frame.is_null() {
                decide(2);
                return;
            }
            let (is_main_frame, origin_str) = unsafe {
                let frame_ref = &*(frame as *const objc2_web_kit::WKFrameInfo);
                let origin_ref = &*(origin as *const objc2_web_kit::WKSecurityOrigin);
                let sec = format!(
                    "{}://{}:{}",
                    origin_ref.protocol(),
                    origin_ref.host(),
                    origin_ref.port()
                );
                let url = frame_ref
                    .request()
                    .URL()
                    .and_then(|url| url.absoluteString())
                    .map(|url| url.to_string());
                let resolved = crate::embed_mailbox::canonical_origin(&sec)
                    .or_else(|| {
                        url.as_deref()
                            .and_then(crate::embed_mailbox::canonical_origin)
                    })
                    .unwrap_or_default();
                (frame_ref.isMainFrame(), resolved)
            };
            // WKMediaCaptureType: 0 = camera, 1 = microphone, 2 = both.
            let microphone = capture_type != 0;
            if webview.check_permission_origin(&origin_str, Some(is_main_frame), microphone) {
                decide(1);
            } else {
                decide(2);
            }
        }
    }
);

impl LingXiaUIDelegate {
    fn current_webview(&self) -> Option<Arc<crate::WebView>> {
        current_native_callback_webview(&self.ivars().webtag, self.ivars().native_view_id)
    }

    fn show_js_dialog(
        &self,
        webview: *mut AnyObject,
        kind: DialogKind,
        message: &NSString,
        default_text: *mut AnyObject,
        title: &str,
        answer: js_dialog::Answer,
    ) {
        let Some(managed) = self
            .current_webview()
            .filter(|managed| managed.admit_js_dialog())
        else {
            log::info!(
                "Apple answered a dialog unseen kind={kind:?} webtag={}",
                self.ivars().webtag
            );
            answer(false, None, None);
            return;
        };
        let dialogs = &self.ivars().dialogs;
        let owner = Arc::downgrade(&managed);
        let id = dialogs.open(Box::new(move |accepted, text, password| {
            // Who typed a password is not being held in a row of dialogs, wrong as it may be.
            let signed_in = kind == DialogKind::Login && accepted;
            if let Some(owner) = owner.upgrade().filter(|_| !signed_in) {
                owner.js_dialog_closed();
            }
            answer(accepted, text, password);
        }));
        let delegate = Weak::new(self);
        let shown = unsafe {
            js_dialog::show(
                webview,
                kind,
                title,
                message,
                default_text,
                move |accepted, text, password| {
                    if let Some(delegate) = delegate.load() {
                        delegate
                            .ivars()
                            .dialogs
                            .answer(id, accepted, text, password);
                    }
                },
            )
        };
        match shown {
            Some(dismiss) => dialogs.shown(id, dismiss),
            None => dialogs.answer(id, false, None, None),
        }
    }

    pub fn new(
        webtag: WebTag,
        native_view_id: NativeWebViewId,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let delegate = mtm
            .alloc::<LingXiaUIDelegate>()
            .set_ivars(LingXiaUIDelegateIvars {
                webtag,
                native_view_id,
                dialogs: OpenDialogs::default(),
            });
        unsafe { msg_send![super(delegate), init] }
    }
}

pub struct WebViewInner {
    webview: *mut AnyObject,
    /// Issued before native creation and never reused. Keep this on the
    /// platform object rather than recovering it from a raw WKWebView pointer:
    /// Objective-C addresses may be recycled after a same-tag recreation.
    native_view_id: NativeWebViewId,
    _navigation_delegate: Retained<LingXiaNavigationDelegate>,
    ui_delegate: Retained<LingXiaUIDelegate>,
    _message_handler: Retained<LingXiaMessageHandler>,
    /// KVO observer for URL/title/back-forward state. `Option` so Drop can
    /// move it onto the main thread for deregistration when dropped off-main.
    state_observer: Option<Retained<LingXiaWebViewStateObserver>>,
    pub(crate) webtag: WebTag,
    apple_bridge_transport: Arc<AppleBridgeTransport>,
}

/// Resolve a registry entry only when the callback came from that exact
/// WKWebView. Logical webtags are reusable, so a retired view may finish
/// delivering callbacks after its replacement has been registered.
pub(super) fn find_webview_for_native(
    webtag: &WebTag,
    native_webview: *mut AnyObject,
) -> Option<Arc<crate::WebView>> {
    find_webview(webtag).filter(|webview| webview.inner.webview == native_webview)
}

fn document_message_script(message: &str) -> String {
    // `message` is protocol JSON, but quote it as a JavaScript string rather
    // than interpolating it as code. This is the same document receiver used
    // by the existing Android, Harmony, and Windows transports.
    let quoted = serde_json::to_string(message).expect("serializing a Rust string cannot fail");
    format!(
        "(function(){{var fn=window.__LingXiaRecvMessage;if(typeof fn==='function'){{fn({quoted});}}}})();"
    )
}

fn post_message_to_current_document(
    webtag: &WebTag,
    native_view_id: NativeWebViewId,
    expected_generation: DocumentGeneration,
    gate: &dyn DocumentOutboundGate,
    script: &str,
) {
    let mut with_document = || unsafe {
        let Some(webview) = find_webview_by_native_view_id(webtag, native_view_id) else {
            return;
        };
        let mut with_session = || {
            let js = NSString::from_str(script);
            let completion =
                StackBlock::new(|_result: *mut AnyObject, _error: *mut NSError| {}).copy();
            let _: () = msg_send![
                webview.inner.webview,
                evaluateJavaScript: &*js,
                completionHandler: Some(&*completion)
            ];
        };
        let _ = gate.with_active(&mut with_session);
    };
    // Ingress holds the document generation before it enters a session gate.
    // Keep the same order here so a callback and an outbound post cannot each
    // wait on the other's lock.
    let _ = crate::events::normalizer::with_current_document_binding(
        native_view_id,
        expected_generation,
        &mut with_document,
    );
}

/// Page script (an async function body) that resolves after `frames`
/// animation frames, or after a short timer when the page gets none: WebKit
/// stops animation frames for a page that is hidden or in an occluded window.
#[cfg(all(feature = "webview-input", target_os = "macos"))]
fn animation_frames_script(frames: u32) -> String {
    format!(
        "await new Promise((resolve) => {{ \
           let done = false; \
           const finish = () => {{ if (!done) {{ done = true; resolve(); }} }}; \
           let left = {frames}; \
           const step = () => {{ left -= 1; if (left <= 0) finish(); else requestAnimationFrame(step); }}; \
           requestAnimationFrame(step); \
           setTimeout(finish, document.visibilityState === 'visible' ? 250 : 16); \
         }}); return '';"
    )
}

impl std::fmt::Debug for WebViewInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebViewInner")
            .field("webview", &self.webview)
            .field("webtag", &self.webtag)
            .field("navigation_delegate", &"<LingXiaNavigationDelegate>")
            .field("message_handler", &"<LingXiaMessageHandler>")
            .finish()
    }
}

unsafe impl Send for WebViewInner {}
unsafe impl Sync for WebViewInner {}

impl WebViewInner {
    pub(crate) fn handle_internal_bridge_request(
        &self,
        request: &http::Request<Vec<u8>>,
    ) -> Option<WebResourceResponse> {
        if !is_bridge_downstream_request(request) {
            return None;
        }

        if request.method() != Method::GET {
            let response = Response::builder()
                .status(StatusCode::METHOD_NOT_ALLOWED)
                .header("Content-Type", "text/plain; charset=utf-8")
                .body(())
                .unwrap_or_else(|_| {
                    Response::builder()
                        .status(StatusCode::METHOD_NOT_ALLOWED)
                        .body(())
                        .expect("Failed to build method not allowed response")
                });
            let (parts, _) = response.into_parts();
            return Some((parts, b"Bridge downstream only accepts GET.".to_vec()).into());
        }

        let from = downstream_from_seq(request);
        let document = downstream_document(request);
        let reader = match self
            .apple_bridge_transport
            .connect_downstream_for_document(from, document.as_deref())
        {
            Ok(reader) => reader,
            Err(err) => {
                let response = Response::builder()
                    .status(StatusCode::INTERNAL_SERVER_ERROR)
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .body(())
                    .unwrap_or_else(|_| {
                        Response::builder()
                            .status(StatusCode::INTERNAL_SERVER_ERROR)
                            .body(())
                            .expect("Failed to build bridge error response")
                    });
                let (parts, _) = response.into_parts();
                return Some((parts, err.to_string().into_bytes()).into());
            }
        };

        let response = Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", "application/x-ndjson; charset=utf-8")
            .header("Cache-Control", "no-store")
            .header(
                "Access-Control-Allow-Origin",
                bridge_downstream_cors_origin(request),
            )
            .body(())
            .unwrap_or_else(|_| {
                Response::builder()
                    .status(StatusCode::INTERNAL_SERVER_ERROR)
                    .body(())
                    .expect("Failed to build bridge downstream response")
            });
        let (parts, _) = response.into_parts();
        Some((parts, reader).into())
    }

    /// Create a new WebView asynchronously with channel sender
    pub(crate) fn create(
        appid: &str,
        path: &str,
        session_id: Option<u64>,
        effective_options: EffectiveWebViewCreateOptions,
        sender: WebViewCreateSender,
    ) {
        let appid_owned = appid.to_string();
        let path_owned = path.to_string();

        // Check if we're already on the main thread
        if let Some(mtm) = MainThreadMarker::new() {
            // Already on main thread, create directly
            Self::create_and_register_sync(
                &appid_owned,
                &path_owned,
                session_id,
                effective_options,
                mtm,
                sender,
            );
        } else {
            // Not on main thread, dispatch to main thread
            let session_id_copy = session_id;
            let options_copy = effective_options.clone();
            DispatchQueue::main().exec_async(move || match MainThreadMarker::new() {
                Some(mtm) => {
                    Self::create_and_register_sync(
                        &appid_owned,
                        &path_owned,
                        session_id_copy,
                        options_copy,
                        mtm,
                        sender,
                    );
                }
                None => {
                    let error = WebViewError::WebView(
                        "No MainThreadMarker available on main thread".to_string(),
                    );
                    log::error!(
                        "Failed to get MainThreadMarker for {}-{}: {:?}",
                        appid_owned,
                        path_owned,
                        error
                    );
                    sender.fail(WebViewCreateStage::Requested, error);
                }
            });
        }
    }

    /// Helper method to create and register WebView synchronously on main thread
    fn create_and_register_sync(
        appid: &str,
        path: &str,
        session_id: Option<u64>,
        effective_options: EffectiveWebViewCreateOptions,
        mtm: MainThreadMarker,
        sender: WebViewCreateSender,
    ) {
        let native_view_id = sender.native_view_id();
        let result = Self::create_with_marker(
            appid,
            path,
            session_id,
            &effective_options,
            native_view_id,
            mtm,
        );

        match result {
            Ok(webview_inner) => {
                // Wrap WebViewInner in WebView
                let webview = Arc::new(crate::WebView::new(
                    webview_inner,
                    effective_options,
                    native_view_id,
                ));

                // Register the WebView instance for future lookups
                crate::webview::register_webview(webview.clone());

                // The session may have been destroyed (tab closed/discarded)
                // while we were building on the main thread. Re-check after
                // registering and tear the instance back down so it never
                // lingers as a zombie in the global registry.
                if sender.is_destroyed() {
                    log::info!(
                        "WebView for {}-{} was destroyed during creation; discarding",
                        appid,
                        path
                    );
                    crate::webview::destroy_webview_if_matches(&webview.webtag(), &webview);
                    return;
                }

                sender.succeed(webview);
                log::info!("WebView created successfully for {}-{}", appid, path);
            }
            Err(e) => {
                log::error!("Failed to create WebView for {}-{}: {:?}", appid, path, e);
                sender.fail(WebViewCreateStage::Requested, e);
            }
        }
    }

    /// Create WebView with MainThreadMarker (must be called on main thread)
    fn create_with_marker(
        appid: &str,
        path: &str,
        session_id: Option<u64>,
        effective_options: &EffectiveWebViewCreateOptions,
        native_view_id: NativeWebViewId,
        mtm: MainThreadMarker,
    ) -> Result<Self, WebViewError> {
        unsafe {
            // Create WKWebViewConfiguration
            let config = WKWebViewConfiguration::new(mtm);

            // Access preferences to set security settings
            let prefs = config.preferences();
            let rules = effective_options.rules();
            let allow_new_windows = rules.new_windows_without_handler;
            let uses_ephemeral_data =
                !rules.persistent_data || effective_options.data_mode == WebViewDataMode::Ephemeral;
            let allow_js_windows = rules.scripted_windows
                && (allow_new_windows || effective_options.has_new_window_handler);
            prefs.setJavaScriptCanOpenWindowsAutomatically(allow_js_windows);

            // Development hosts keep covered and background pages running
            // (`WKInactiveSchedulingPolicyNone`, macOS 14 / iOS 17).
            if super::keeps_responsive_for_development() {
                let prefs_obj: *mut AnyObject = Retained::as_ptr(&prefs).cast_mut().cast();
                let supported: objc2::runtime::Bool = msg_send![
                    prefs_obj,
                    respondsToSelector: objc2::sel!(setInactiveSchedulingPolicy:)
                ];
                if supported.as_bool() {
                    const WK_INACTIVE_SCHEDULING_POLICY_NONE: objc2::ffi::NSInteger = 2;
                    let _: () = msg_send![
                        prefs_obj,
                        setInactiveSchedulingPolicy: WK_INACTIVE_SCHEDULING_POLICY_NONE
                    ];
                }
            }

            // Only where the containers can tell that the view is away on a screen of its own
            // (macOS 13).
            if rules.element_fullscreen
                && class!(WKWebView)
                    .instance_method(objc2::sel!(fullscreenState))
                    .is_some()
            {
                let prefs_obj: *mut AnyObject = Retained::as_ptr(&prefs).cast_mut().cast();
                let _: () =
                    msg_send![prefs_obj, setElementFullscreenEnabled: objc2::runtime::Bool::YES];
            }

            // Web Inspector: `isInspectable` is set once the view exists.
            // File URL access stays at WebKit's default (off).

            // Configure media playback
            config.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::None);

            // Disable navigation restrictions for better compatibility
            config.setLimitsNavigationsToAppBoundDomains(false);

            // Disable HTTPS upgrade for local development
            config.setUpgradeKnownHostsToHTTPS(false);

            #[cfg(target_os = "ios")]
            if rules.browser_user_agent && is_iphone_idiom() {
                // The bare WKWebView UA identifies an embedded app. Websites
                // may redirect it to an external browser instead of serving
                // their web UI. Use the native engine's browser tokens, while
                // preserving explicit user-agent overrides below. iPhone only:
                // iPad's desktop content mode must not carry a Mobile token.
                let version =
                    objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
                let name = NSString::from_str(&format!(
                    "Version/{}.{} Mobile/15E148 Safari/604.1",
                    version.majorVersion, version.minorVersion
                ));
                config.setApplicationNameForUserAgent(Some(&name));
            }

            if uses_ephemeral_data {
                let non_persistent_store = WKWebsiteDataStore::nonPersistentDataStore(mtm);
                if rules.proxy {
                    let proxy = configured_proxy_for_new_webviews();
                    if let Some(proxy) = &proxy {
                        apply_proxy_to_data_store(&non_persistent_store, Some(proxy))?;
                    }
                    PRIVATE_BROWSER_STORES.with(|stores| {
                        stores
                            .borrow_mut()
                            .push((Weak::new(&non_persistent_store), proxy))
                    });
                }
                config.setWebsiteDataStore(&non_persistent_store);
            } else if let Some(proxy) = configured_proxy_for_new_webviews() {
                let default_store = WKWebsiteDataStore::defaultDataStore(mtm);
                // A requested proxy is a network policy, not a best-effort hint.
                // Refuse creation rather than loading this browser directly.
                apply_proxy_to_default_store(&default_store, Some(&proxy), false)?;
            }

            // The framework-owned Apple bridge scheme, where the profile has a
            // bridge, plus the creator's schemes.
            let webtag = WebTag::new(appid, path, session_id);
            let mut schemes_to_register = Vec::new();
            if rules.bridge_transport {
                schemes_to_register.push(APPLE_INTERNAL_SCHEME.to_string());
            }
            if effective_options.registered_schemes.is_empty() {
                if rules.default_lx_scheme {
                    schemes_to_register.push("lx".to_string());
                }
            } else {
                // Only register non-standard schemes with WKURLSchemeHandler
                // (http/https are handled via navigation delegate, not scheme handler).
                schemes_to_register.extend(
                    effective_options
                        .registered_schemes
                        .iter()
                        .filter(|s| *s != "http" && *s != "https" && *s != APPLE_INTERNAL_SCHEME)
                        .cloned(),
                );
            }
            schemes_to_register.sort_unstable();
            schemes_to_register.dedup();

            for scheme_name in &schemes_to_register {
                if let Some(scheme_handler) =
                    super::schemehandler::LingXiaSchemeHandler::new(webtag.clone())
                {
                    let ns_scheme = NSString::from_str(scheme_name);
                    let proto_scheme_handler: &ProtocolObject<dyn WKURLSchemeHandler> =
                        ProtocolObject::from_ref(&*scheme_handler);
                    config.setURLSchemeHandler_forURLScheme(Some(proto_scheme_handler), &ns_scheme);

                    log::info!(
                        "Successfully registered scheme `{}` handler for webtag={}",
                        scheme_name,
                        webtag.as_str()
                    );
                } else {
                    log::error!(
                        "CRITICAL: Failed to create scheme `{}` handler!",
                        scheme_name
                    );
                    return Err(WebViewError::WebView(format!(
                        "Failed to create scheme `{}` handler",
                        scheme_name
                    )));
                }
            }

            // Create frame with zero size and hide the webview initially to prevent flicker due to size change on macOS.
            // It will be resized and unhidden by the Swift layout code.
            let frame = NSRect {
                origin: NSPoint { x: 0.0, y: 0.0 },
                size: NSSize {
                    width: 0.0,
                    height: 0.0,
                },
            };

            // Get WKWebView class.
            // All macOS webviews use the LingXia context-menu subclass: browser tabs get the
            // download menu, lxapp pages get reload stripped and an optional pull-down refresh
            // entry. The subclass branches on its currentPath ("/tabs/" => browser).
            #[cfg(target_os = "macos")]
            let webview_class = {
                let class_name = "LingXiaBrowserContextMenuWebView";
                match CString::new(class_name)
                    .ok()
                    .and_then(|name| objc2::runtime::AnyClass::get(name.as_c_str()))
                {
                    Some(class) => {
                        log::info!(
                            "Using LingXia context menu webview subclass webtag={} class={} profile={:?}",
                            webtag.as_str(),
                            class_name,
                            effective_options.profile
                        );
                        class
                    }
                    None => {
                        log::warn!(
                            "LingXia context menu webview subclass unavailable; falling back to WKWebView webtag={} class={}",
                            webtag.as_str(),
                            class_name
                        );
                        objc2::class!(WKWebView)
                    }
                }
            };
            // iOS: the SDK's subclass routes touches to native components
            // laid over the page before WebKit's content view claims them.
            #[cfg(not(target_os = "macos"))]
            let webview_class = CString::new("LingXiaTouchRoutingWebView")
                .ok()
                .and_then(|name| objc2::runtime::AnyClass::get(name.as_c_str()))
                .unwrap_or_else(|| objc2::class!(WKWebView));

            // Allocate WebView
            let webview: *mut AnyObject = msg_send![webview_class, alloc];
            if webview.is_null() {
                log::error!("Failed to allocate WKWebView");
                return Err(WebViewError::WebView(
                    "Failed to allocate WKWebView".to_string(),
                ));
            }

            // Initialize WebView
            let webview: *mut AnyObject =
                msg_send![webview, initWithFrame: frame, configuration: &*config];
            if webview.is_null() {
                log::error!("Failed to initialize WKWebView");
                return Err(WebViewError::WebView(
                    "Failed to initialize WKWebView".to_string(),
                ));
            }

            if let Some(user_agent) = super::configured_user_agent_override_for_new_webviews() {
                let user_agent = NSString::from_str(&user_agent);
                let _: () = msg_send![webview, setCustomUserAgent: &*user_agent];
            }

            // Make all webviews inspectable (lxapp pages + browser tabs):
            // Safari's Develop menu and the context menu's Inspect Element.
            {
                let can_set_inspectable: objc2::runtime::Bool =
                    msg_send![webview, respondsToSelector: objc2::sel!(setInspectable:)];
                if can_set_inspectable.as_bool() {
                    let _: () = msg_send![webview, setInspectable: objc2::runtime::Bool::YES];
                }
            }

            // Immediately hide the webview. It will be made visible by Swift once it's sized and positioned.
            let _: () = msg_send![webview, setHidden: true];

            // Create navigation delegate
            let navigation_delegate = LingXiaNavigationDelegate::new(
                appid.to_string(),
                path.to_string(),
                session_id,
                native_view_id,
                rules.https_scheme_interception,
                mtm,
            );

            // Set the navigation delegate on the WebView
            let proto_navigation_delegate: &ProtocolObject<dyn WKNavigationDelegate> =
                ProtocolObject::from_ref(&*navigation_delegate);
            let _: () = msg_send![webview, setNavigationDelegate: Some(proto_navigation_delegate)];

            let ui_delegate = LingXiaUIDelegate::new(webtag.clone(), native_view_id, mtm);
            let proto_ui_delegate: &ProtocolObject<dyn WKUIDelegate> =
                ProtocolObject::from_ref(&*ui_delegate);
            let _: () = msg_send![webview, setUIDelegate: Some(proto_ui_delegate)];

            // Set up message handler for bridge communication
            let message_handler =
                Self::setup_message_handler(webview, appid, path, session_id, rules)?;

            // Observe URL/title/back-forward state so the Rust delegate is the
            // single source of truth for observable WebView state.
            let state_observer =
                LingXiaWebViewStateObserver::new(webtag.clone(), native_view_id, mtm);
            state_observer.observe(webview);

            // Create WebViewInner instance with navigation delegate and message handler
            let webview_inner = WebViewInner {
                webview,
                native_view_id,
                _navigation_delegate: navigation_delegate,
                ui_delegate,
                _message_handler: message_handler,
                state_observer: Some(state_observer),
                apple_bridge_transport: AppleBridgeTransport::new(webtag.clone()),
                webtag,
            };

            Ok(webview_inner)
        }
    }

    /// Set up message handlers for bridge communication (like Swift version)
    fn setup_message_handler(
        webview: *mut AnyObject,
        appid: &str,
        path: &str,
        session_id: Option<u64>,
        rules: ProfileRules,
    ) -> Result<Retained<LingXiaMessageHandler>, WebViewError> {
        unsafe {
            // Get the configuration from the WebView
            let config: *mut AnyObject = msg_send![webview, configuration];
            let user_content_controller: *mut AnyObject = msg_send![config, userContentController];
            let user_script_class = objc2::class!(WKUserScript);
            let injection_time: objc2::ffi::NSInteger = 0; // WKUserScriptInjectionTimeAtDocumentStart

            if rules.native_console {
                // The outer scope keeps the shared formatter off `window`.
                let console_script = concat!(
                    "(function () {\n",
                    include_str!("../console_format.js"),
                    r#"
                (function() {
                    const originalLog = console.log;
                    const originalError = console.error;
                    const originalWarn = console.warn;
                    const originalInfo = console.info;

                    function sendConsoleMessage(level, args) {
                        const message = formatConsoleArgs(args);
                        try {
                            // Use dedicated console handler (like Swift version)
                            window.webkit.messageHandlers.LingXiaConsole.postMessage(JSON.stringify({
                                level: level,
                                message: message
                            }));
                        } catch (e) {
                            // Fallback if message handler not ready
                        }
                    }

                    console.log = function(...args) {
                        sendConsoleMessage('log', args);
                        originalLog.apply(console, args);
                    };

                    console.error = function(...args) {
                        sendConsoleMessage('error', args);
                        originalError.apply(console, args);
                    };

                    console.warn = function(...args) {
                        sendConsoleMessage('warn', args);
                        originalWarn.apply(console, args);
                    };

                    console.info = function(...args) {
                        sendConsoleMessage('info', args);
                        originalInfo.apply(console, args);
                    };
                })();
            "#,
                    "})();\n"
                );
                // Inject console interceptor script
                let console_js_string = NSString::from_str(console_script);
                let console_user_script: *mut AnyObject = msg_send![user_script_class, alloc];
                let console_user_script: *mut AnyObject = msg_send![console_user_script,
                initWithSource: &*console_js_string,
                injectionTime: injection_time,
                forMainFrameOnly: false];

                let _: () = msg_send![user_content_controller, addUserScript: console_user_script];
                // The controller retains the script; release the `alloc` reference.
                let _ = Retained::from_raw(console_user_script);
            }

            // WebKit may restore a page from BFCache without producing a new
            // native start/commit pair. `pageshow.persisted` is document-local
            // evidence; the native callback still verifies main-frame and
            // concrete WebView identity before revoking the old generation.
            let restoration_script = r#"
                window.addEventListener('pageshow', function(event) {
                    if (event.persisted === true) {
                        try {
                            window.webkit.messageHandlers.LingXiaLifecycle.postMessage('bfcache-restored');
                        } catch (_) {}
                    }
                }, true);
            "#;
            let restoration_js_string = NSString::from_str(restoration_script);
            let restoration_user_script: *mut AnyObject = msg_send![user_script_class, alloc];
            let restoration_user_script: *mut AnyObject = msg_send![restoration_user_script,
                initWithSource: &*restoration_js_string,
                injectionTime: injection_time,
                forMainFrameOnly: true];
            let _: () = msg_send![user_content_controller, addUserScript: restoration_user_script];
            // The controller retains the script; release the `alloc` reference.
            let _ = Retained::from_raw(restoration_user_script);

            // macOS open panel: WebKit's public API does not pass on the
            // file input's `accept`, so the page reports it on activation.
            #[cfg(target_os = "macos")]
            {
                let hint_string = NSString::from_str(file_input_hint::SCRIPT);
                let hint_script: *mut AnyObject = msg_send![user_script_class, alloc];
                let hint_script: *mut AnyObject = msg_send![hint_script,
                    initWithSource: &*hint_string,
                    injectionTime: injection_time,
                    forMainFrameOnly: false];
                let _: () = msg_send![user_content_controller, addUserScript: hint_script];
                // The controller retains the script; release the `alloc` reference.
                let _ = Retained::from_raw(hint_script);
            }

            #[cfg(all(feature = "webview-input", target_os = "macos"))]
            if rules.page_console_recorder {
                let recorder = NSString::from_str(crate::page_console::PAGE_CONSOLE_RECORDER);
                let recorder_script: *mut AnyObject = msg_send![user_script_class, alloc];
                let recorder_script: *mut AnyObject = msg_send![recorder_script,
                    initWithSource: &*recorder,
                    injectionTime: injection_time,
                    forMainFrameOnly: true];
                let _: () = msg_send![user_content_controller, addUserScript: recorder_script];
                // The controller retains the script; release the `alloc` reference.
                let _ = Retained::from_raw(recorder_script);
            }

            #[cfg(all(feature = "webview-input", target_os = "macos"))]
            {
                let input_helper_string = NSString::from_str(INPUT_HELPER_BOOTSTRAP);
                let input_helper_script: *mut AnyObject = msg_send![user_script_class, alloc];
                let input_helper_script: *mut AnyObject = msg_send![input_helper_script,
                    initWithSource: &*input_helper_string,
                    injectionTime: injection_time,
                    forMainFrameOnly: false];

                let _: () = msg_send![user_content_controller, addUserScript: input_helper_script];
                // The controller retains the script; release the `alloc` reference.
                let _ = Retained::from_raw(input_helper_script);
            }

            // LingXia platform/selection baseline. lxapp pages only: browser tabs render
            // arbitrary external pages and must not be restyled. The runtime owns the
            // selection/copy policy per platform (desktop = selectable, touch = native-app
            // no-select) so apps don't bake a build-time assumption into their CSS.
            if rules.platform_baseline {
                #[cfg(target_os = "macos")]
                let (lx_class, lx_platform, baseline_css) = (
                    "lx-desktop",
                    "macos",
                    concat!(
                        "html.lx-desktop,html.lx-desktop body{-webkit-user-select:text;user-select:text;}",
                        "html.lx-desktop .no-select,html.lx-desktop [data-lx-no-select]{-webkit-user-select:none;user-select:none;}"
                    ),
                );
                #[cfg(not(target_os = "macos"))]
                let (lx_class, lx_platform, baseline_css) = (
                    "lx-touch",
                    "ios",
                    concat!(
                        "html.lx-touch,html.lx-touch body{-webkit-user-select:none;user-select:none;-webkit-touch-callout:none;}",
                        "html.lx-touch [selectable],html.lx-touch .selectable,html.lx-touch input,html.lx-touch textarea,html.lx-touch [contenteditable=\"true\"]{-webkit-user-select:text;user-select:text;-webkit-touch-callout:default;}"
                    ),
                );

                // CSS contains no single quotes or newlines, so single-quoting is safe.
                let platform_script = String::from(
                    "(function(){try{var el=document.documentElement;el.classList.add('",
                ) + lx_class
                    + "');el.setAttribute('data-lx-platform','"
                    + lx_platform
                    + "');var s=document.createElement('style');s.setAttribute('data-lingxia-base','');s.textContent='"
                    + baseline_css
                    + "';(document.head||el).appendChild(s);}catch(e){}})();";

                let platform_js_string = NSString::from_str(&platform_script);
                let platform_user_script: *mut AnyObject = msg_send![user_script_class, alloc];
                let platform_user_script: *mut AnyObject = msg_send![platform_user_script,
                    initWithSource: &*platform_js_string,
                    injectionTime: injection_time,
                    forMainFrameOnly: true];
                let _: () = msg_send![user_content_controller, addUserScript: platform_user_script];
                // The controller retains the script; release the `alloc` reference.
                let _ = Retained::from_raw(platform_user_script);
            }

            let message_handler = LingXiaMessageHandler::new(
                appid.to_string(),
                path.to_string(),
                session_id,
                webview as usize,
                MainThreadMarker::new().unwrap(),
            )
            .ok_or_else(|| WebViewError::WebView("Failed to create message handler".to_string()))?;

            // Register message handlers with userContentController (like Swift version)
            let lingxia_name = NSString::from_str("LingXia");
            let lifecycle_name = NSString::from_str("LingXiaLifecycle");
            // The bridge's only way in: without it no page script reaches it.
            if rules.bridge_transport {
                let _: () = msg_send![user_content_controller, addScriptMessageHandler: &*message_handler, name: &*lingxia_name];
            }
            if rules.embed_mailbox {
                let embed_name = NSString::from_str(crate::embed_mailbox::APPLE_EMBED_HANDLER);
                let _: () = msg_send![user_content_controller, addScriptMessageHandler: &*message_handler, name: &*embed_name];
                let embed_js = NSString::from_str(crate::embed_mailbox::APPLE_BOOTSTRAP_SCRIPT);
                let embed_script: *mut AnyObject = msg_send![user_script_class, alloc];
                let embed_script: *mut AnyObject = msg_send![embed_script,
                    initWithSource: &*embed_js,
                    injectionTime: injection_time,
                    forMainFrameOnly: true];
                let _: () = msg_send![user_content_controller, addUserScript: embed_script];
                let _ = Retained::from_raw(embed_script);
            }
            if rules.native_console {
                let console_name = NSString::from_str("LingXiaConsole");
                let _: () = msg_send![user_content_controller, addScriptMessageHandler: &*message_handler, name: &*console_name];
            }
            let _: () = msg_send![user_content_controller, addScriptMessageHandler: &*message_handler, name: &*lifecycle_name];
            #[cfg(target_os = "macos")]
            {
                let file_input_name = NSString::from_str(file_input_hint::HANDLER);
                let _: () = msg_send![user_content_controller, addScriptMessageHandler: &*message_handler, name: &*file_input_name];
            }
            Ok(message_handler)
        }
    }

    /// Get the raw pointer to the WebView for Swift interop
    pub fn get_swift_webview_ptr(&self) -> usize {
        self.webview as usize
    }

    /// Helper method to load URL on main thread
    fn load_url_on_main_thread(&self, url: &str) -> Result<(), WebViewError> {
        let ns_url_string = NSString::from_str(url);
        if let Some(ns_url) = NSURL::URLWithString(&ns_url_string) {
            load_apple_url(self.webview, &ns_url);
            Ok(())
        } else {
            Err(WebViewError::WebView(format!("Invalid URL: {}", url)))
        }
    }

    /// Helper method to load HTML data on main thread
    fn load_data_on_main_thread(&self, request: LoadDataRequest<'_>) -> Result<(), WebViewError> {
        unsafe {
            let data_nsstring = NSString::from_str(request.data);
            let base_url_nsstring = NSString::from_str(request.base_url);
            if let Some(base_url_obj) = NSURL::URLWithString(&base_url_nsstring) {
                let _: *mut AnyObject = msg_send![self.webview, loadHTMLString: &*data_nsstring, baseURL: &*base_url_obj];
                log::info!(
                    "Loaded HTML data into WebView with base URL: {}",
                    url_without_address(request.base_url)
                );
                Ok(())
            } else {
                Err(WebViewError::WebView(format!(
                    "Invalid base URL: {}",
                    request.base_url
                )))
            }
        }
    }

    /// Dispatch `body` through WKWebView's `callAsyncJavaScript:` selector —
    /// WebKit wraps `body` in an async function and natively awaits Promises
    /// before invoking the completion handler. Used by `eval_js` to give
    /// `await` semantics for free without the CSP-blocked `(0,eval)` trick.
    /// `body` is expected to `return` a JSON envelope string (typically built
    /// via [`build_async_eval_body`]).
    async fn call_async_javascript_envelope(
        &self,
        body: &str,
    ) -> Result<String, WebViewScriptError> {
        let (tx, rx) = oneshot::channel::<Result<String, String>>();
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let body_clone = body.to_string();

        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
            let body_nsstring = NSString::from_str(&body_clone);
            let tx_state = Arc::new(Mutex::new(Some(tx)));
            let tx_state_for_block = Arc::clone(&tx_state);
            let completion = StackBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
                let sender = tx_state_for_block
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take());
                let Some(sender) = sender else {
                    return;
                };

                if !error.is_null() {
                    let description: *mut NSString = msg_send![error, localizedDescription];
                    let description = if description.is_null() {
                        "callAsyncJavaScript returned NSError".to_string()
                    } else {
                        (&*description).to_string()
                    };
                    let _ = sender.send(Err(description));
                    return;
                }

                if result.is_null() {
                    let _ =
                        sender.send(Err("callAsyncJavaScript returned null result".to_string()));
                    return;
                }

                let ns_string_class = class!(NSString);
                let is_string: bool = msg_send![result, isKindOfClass: ns_string_class];
                let text = if is_string {
                    (&*(result as *mut NSString)).to_string()
                } else {
                    let description: *mut NSString = msg_send![result, description];
                    if description.is_null() {
                        String::new()
                    } else {
                        (&*description).to_string()
                    }
                };
                let _ = sender.send(Ok(text));
            })
            .copy();

            let null_args: *mut AnyObject = std::ptr::null_mut();
            let null_frame: *mut AnyObject = std::ptr::null_mut();
            let Some(mtm) = MainThreadMarker::new() else {
                let sender = tx_state.lock().ok().and_then(|mut guard| guard.take());
                if let Some(sender) = sender {
                    let _ = sender.send(Err(
                        "No MainThreadMarker available for callAsyncJavaScript".to_string(),
                    ));
                }
                return;
            };
            let page_world = WKContentWorld::pageWorld(mtm);

            let _: () = msg_send![
                webview_ptr,
                callAsyncJavaScript: &*body_nsstring,
                arguments: null_args,
                inFrame: null_frame,
                inContentWorld: &*page_world,
                completionHandler: Some(&*completion)
            ];
        });

        match timeout(EVAL_TIMEOUT, rx).await {
            Ok(Ok(Ok(raw))) => Ok(raw),
            Ok(Ok(Err(err))) => Err(WebViewScriptError::Platform(err)),
            Ok(Err(_)) => Err(WebViewScriptError::Destroyed),
            Err(_) => Err(WebViewScriptError::Timeout),
        }
    }

    #[cfg(all(feature = "webview-input", target_os = "macos"))]
    async fn eval_js_raw_string(&self, js: &str) -> Result<String, WebViewScriptError> {
        let (tx, rx) = oneshot::channel::<Result<String, String>>();
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let js_clone = js.to_string();

        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
            let js_nsstring = NSString::from_str(&js_clone);
            let tx_state = Arc::new(Mutex::new(Some(tx)));
            let tx_state_for_block = Arc::clone(&tx_state);
            let completion = StackBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
                let sender = tx_state_for_block
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take());
                let Some(sender) = sender else {
                    return;
                };

                if !error.is_null() {
                    let description: *mut NSString = msg_send![error, localizedDescription];
                    let description = if description.is_null() {
                        "Apple evaluateJavaScript returned NSError".to_string()
                    } else {
                        (&*description).to_string()
                    };
                    let _ = sender.send(Err(description));
                    return;
                }

                if result.is_null() {
                    let _ = sender.send(Err(
                        "Apple evaluateJavaScript returned null result".to_string()
                    ));
                    return;
                }

                let description: *mut NSString = msg_send![result, description];
                let text = if description.is_null() {
                    String::new()
                } else {
                    (&*description).to_string()
                };
                let _ = sender.send(Ok(text));
            })
            .copy();

            let _: () = msg_send![
                webview_ptr,
                evaluateJavaScript: &*js_nsstring,
                completionHandler: Some(&*completion)
            ];
        });

        match timeout(EVAL_TIMEOUT, rx).await {
            Ok(Ok(Ok(raw))) => Ok(raw),
            Ok(Ok(Err(err))) => Err(WebViewScriptError::Platform(err)),
            Ok(Err(_)) => Err(WebViewScriptError::Destroyed),
            Err(_) => Err(WebViewScriptError::Timeout),
        }
    }

    /// macOS implementation of `take_screenshot`. WKWebView returns an `NSImage`,
    /// which we round-trip through `TIFFRepresentation` → `NSBitmapImageRep` to get PNG bytes.
    #[cfg(target_os = "macos")]
    async fn take_screenshot_macos(&self) -> Result<Vec<u8>, WebViewError> {
        self.take_snapshot_macos(None).await
    }

    /// The whole document: WebKit renders it as a single-page PDF, which is
    /// rasterized here at the window's backing scale (capped so a very long
    /// page stays within bitmap limits).
    #[cfg(target_os = "macos")]
    async fn take_full_page_macos(&self) -> Result<Vec<u8>, WebViewError> {
        const PDF_TIMEOUT: Duration = Duration::from_secs(15);
        const NS_BITMAP_PNG: u64 = 4;
        const MAX_PIXELS: f64 = 16384.0;

        let (tx, rx) = oneshot::channel::<Result<Vec<u8>, String>>();
        let webview_retained_addr = self.retain_webview_for_dispatch();

        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
            let window: *mut AnyObject = msg_send![webview_ptr, window];
            let backing: f64 = if window.is_null() {
                1.0
            } else {
                msg_send![window, backingScaleFactor]
            };
            let tx_state = Arc::new(Mutex::new(Some(tx)));
            let completion = StackBlock::new(move |data: *mut AnyObject, error: *mut NSError| {
                let Some(sender) = tx_state.lock().ok().and_then(|mut guard| guard.take()) else {
                    return;
                };
                if !error.is_null() || data.is_null() {
                    let description = if error.is_null() {
                        "createPDF returned no data".to_string()
                    } else {
                        let d: *mut NSString = msg_send![error, localizedDescription];
                        if d.is_null() {
                            "createPDF failed".to_string()
                        } else {
                            (&*d).to_string()
                        }
                    };
                    let _ = sender.send(Err(description));
                    return;
                }
                let image: *mut AnyObject = msg_send![class!(NSImage), alloc];
                let image: *mut AnyObject = msg_send![image, initWithData: data];
                if image.is_null() {
                    let _ = sender.send(Err("could not read the page PDF".to_string()));
                    return;
                }
                let image = Retained::from_raw(image).unwrap();
                let size: NSSize = msg_send![&*image, size];
                if size.width <= 0.0 || size.height <= 0.0 {
                    let _ = sender.send(Err("page PDF is empty".to_string()));
                    return;
                }
                let scale = backing
                    .min(MAX_PIXELS / size.width)
                    .min(MAX_PIXELS / size.height)
                    .max(0.1);
                let pixels_wide = (size.width * scale).round() as isize;
                let pixels_high = (size.height * scale).round() as isize;
                let color_space = NSString::from_str("NSDeviceRGBColorSpace");
                let rep: *mut AnyObject = msg_send![class!(NSBitmapImageRep), alloc];
                let rep: *mut AnyObject = msg_send![rep,
                    initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
                    pixelsWide: pixels_wide,
                    pixelsHigh: pixels_high,
                    bitsPerSample: 8isize,
                    samplesPerPixel: 4isize,
                    hasAlpha: true,
                    isPlanar: false,
                    colorSpaceName: &*color_space,
                    bytesPerRow: 0isize,
                    bitsPerPixel: 0isize];
                if rep.is_null() {
                    let _ = sender.send(Err("could not allocate the page bitmap".to_string()));
                    return;
                }
                let rep = Retained::from_raw(rep).unwrap();
                let _: () = msg_send![&*rep, setSize: size];
                let context: *mut AnyObject =
                    msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: &*rep];
                let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
                let _: () = msg_send![class!(NSGraphicsContext), setCurrentContext: context];
                let white: *mut AnyObject = msg_send![class!(NSColor), whiteColor];
                let _: () = msg_send![white, setFill];
                let bounds = NSRect {
                    origin: NSPoint { x: 0.0, y: 0.0 },
                    size,
                };
                let _: () = msg_send![class!(NSBezierPath), fillRect: bounds];
                let _: () = msg_send![&*image, drawInRect: bounds];
                let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];

                let props: Retained<NSDictionary<NSObject, NSObject>> = NSDictionary::dictionary();
                let png: *mut AnyObject =
                    msg_send![&*rep, representationUsingType: NS_BITMAP_PNG, properties: &*props];
                if png.is_null() {
                    let _ = sender.send(Err("could not encode the page PNG".to_string()));
                    return;
                }
                let length: usize = msg_send![png, length];
                let bytes: *const c_void = msg_send![png, bytes];
                if bytes.is_null() || length == 0 {
                    let _ = sender.send(Err("page PNG is empty".to_string()));
                    return;
                }
                let bytes = std::slice::from_raw_parts(bytes.cast::<u8>(), length).to_vec();
                let _ = sender.send(Ok(bytes));
            })
            .copy();
            let _: () = msg_send![
                webview_ptr,
                createPDFWithConfiguration: std::ptr::null::<AnyObject>(),
                completionHandler: &*completion
            ];
        });

        match timeout(PDF_TIMEOUT, rx).await {
            Ok(Ok(Ok(bytes))) => Ok(bytes),
            Ok(Ok(Err(err))) => Err(WebViewError::WebView(err)),
            Ok(Err(_)) => Err(WebViewError::WebView(
                "full-page screenshot was canceled".to_string(),
            )),
            Err(_) => Err(WebViewError::WebView(
                "full-page screenshot timed out".to_string(),
            )),
        }
    }

    /// `rect` is in the web view's (flipped, top-left origin) coordinates.
    #[cfg(target_os = "macos")]
    async fn take_snapshot_macos(&self, rect: Option<NSRect>) -> Result<Vec<u8>, WebViewError> {
        const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(5);
        // NSBitmapImageFileType raw value for NSBitmapImageFileTypePNG.
        const NS_BITMAP_PNG: u64 = 4;

        let (tx, rx) = oneshot::channel::<Result<Vec<u8>, String>>();
        let webview_retained_addr = self.retain_webview_for_dispatch();

        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
            let tx_state = Arc::new(Mutex::new(Some(tx)));
            let tx_state_for_block = Arc::clone(&tx_state);

            let completion = StackBlock::new(move |image: *mut AnyObject, error: *mut NSError| {
                let sender = tx_state_for_block
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take());
                let Some(sender) = sender else { return };

                if !error.is_null() {
                    let description: *mut NSString = msg_send![error, localizedDescription];
                    let description = if description.is_null() {
                        "WKWebView takeSnapshot returned NSError".to_string()
                    } else {
                        (&*description).to_string()
                    };
                    let _ = sender.send(Err(description));
                    return;
                }
                if image.is_null() {
                    let _ = sender.send(Err(
                        "WKWebView takeSnapshot returned a null NSImage".to_string()
                    ));
                    return;
                }

                let tiff: *mut AnyObject = msg_send![image, TIFFRepresentation];
                if tiff.is_null() {
                    let _ =
                        sender.send(Err("NSImage TIFFRepresentation returned null".to_string()));
                    return;
                }
                let bitmap_class = class!(NSBitmapImageRep);
                let bitmap_rep: *mut AnyObject = msg_send![bitmap_class, imageRepWithData: tiff];
                if bitmap_rep.is_null() {
                    let _ = sender.send(Err(
                        "NSBitmapImageRep imageRepWithData returned null".to_string()
                    ));
                    return;
                }
                let empty_props: Retained<NSDictionary<NSObject, NSObject>> =
                    NSDictionary::dictionary();
                let png_data: *mut AnyObject = msg_send![
                    bitmap_rep,
                    representationUsingType: NS_BITMAP_PNG,
                    properties: &*empty_props
                ];
                if png_data.is_null() {
                    let _ = sender.send(Err(
                        "NSBitmapImageRep failed to produce PNG data".to_string()
                    ));
                    return;
                }
                let length: usize = msg_send![png_data, length];
                let bytes_ptr: *const u8 = {
                    let sel = objc2::sel!(bytes);
                    let func: unsafe extern "C" fn(
                        *mut AnyObject,
                        objc2::runtime::Sel,
                    )
                        -> *const core::ffi::c_void =
                        core::mem::transmute(objc2::ffi::objc_msgSend as *const ());
                    func(png_data, sel).cast()
                };
                if bytes_ptr.is_null() || length == 0 {
                    let _ = sender.send(Err("PNG data was empty".to_string()));
                    return;
                }
                let bytes = std::slice::from_raw_parts(bytes_ptr, length).to_vec();
                let _ = sender.send(Ok(bytes));
            })
            .copy();

            let configuration: *mut AnyObject = match rect {
                Some(rect) => {
                    let config: *mut AnyObject = msg_send![class!(WKSnapshotConfiguration), alloc];
                    let config: *mut AnyObject = msg_send![config, init];
                    let _: () = msg_send![config, setRect: rect];
                    config
                }
                None => std::ptr::null_mut(),
            };
            let _: () = msg_send![
                webview_ptr,
                takeSnapshotWithConfiguration: configuration,
                completionHandler: Some(&*completion)
            ];
            if !configuration.is_null() {
                let _ = Retained::from_raw(configuration);
            }
        });

        match timeout(SNAPSHOT_TIMEOUT, rx).await {
            Ok(Ok(Ok(bytes))) => Ok(bytes),
            Ok(Ok(Err(err))) => Err(WebViewError::WebView(err)),
            Ok(Err(_)) => Err(WebViewError::WebView(
                "screenshot request was canceled".to_string(),
            )),
            Err(_) => Err(WebViewError::WebView("screenshot timed out".to_string())),
        }
    }

    /// iOS implementation of `take_screenshot`. WKWebView returns a `UIImage`,
    /// which we encode through the `UIImagePNGRepresentation` C function —
    /// the Swift `UIImage.pngData()` method is sugar over that C call and
    /// does NOT exist as an Objective-C selector, so sending `pngData` via
    /// `msg_send!` raises an unrecognized-selector exception.
    #[cfg(target_os = "ios")]
    async fn take_screenshot_ios(&self) -> Result<Vec<u8>, WebViewError> {
        const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(5);

        // UIImage does NOT expose `-pngData` as a real Objective-C selector;
        // Swift's `UIImage.pngData()` is sugar over this C function. Sending
        // `pngData` via `msg_send!` crashes the app with an unrecognized-selector
        // exception.
        #[link(name = "UIKit", kind = "framework")]
        unsafe extern "C" {
            fn UIImagePNGRepresentation(image: *mut AnyObject) -> *mut AnyObject;
        }

        let (tx, rx) = oneshot::channel::<Result<Vec<u8>, String>>();
        let webview_retained_addr = self.retain_webview_for_dispatch();

        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
            let tx_state = Arc::new(Mutex::new(Some(tx)));
            let tx_state_for_block = Arc::clone(&tx_state);

            let completion = StackBlock::new(move |image: *mut AnyObject, error: *mut NSError| {
                let sender = tx_state_for_block
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take());
                let Some(sender) = sender else { return };

                if !error.is_null() {
                    let description: *mut NSString = msg_send![error, localizedDescription];
                    let description = if description.is_null() {
                        "WKWebView takeSnapshot returned NSError".to_string()
                    } else {
                        (&*description).to_string()
                    };
                    let _ = sender.send(Err(description));
                    return;
                }
                if image.is_null() {
                    let _ = sender.send(Err(
                        "WKWebView takeSnapshot returned a null UIImage".to_string()
                    ));
                    return;
                }

                let png_data: *mut AnyObject = UIImagePNGRepresentation(image);
                if png_data.is_null() {
                    let _ = sender.send(Err(
                        "UIImagePNGRepresentation returned null (image had no compatible CGImage?)"
                            .to_string(),
                    ));
                    return;
                }
                let length: usize = msg_send![png_data, length];
                let bytes_ptr: *const u8 = {
                    let sel = objc2::sel!(bytes);
                    let func: unsafe extern "C" fn(
                        *mut AnyObject,
                        objc2::runtime::Sel,
                    )
                        -> *const core::ffi::c_void =
                        core::mem::transmute(objc2::ffi::objc_msgSend as *const ());
                    func(png_data, sel).cast()
                };
                if bytes_ptr.is_null() || length == 0 {
                    let _ = sender.send(Err("PNG data was empty".to_string()));
                    return;
                }
                let bytes = std::slice::from_raw_parts(bytes_ptr, length).to_vec();
                let _ = sender.send(Ok(bytes));
            })
            .copy();

            let _: () = msg_send![
                webview_ptr,
                takeSnapshotWithConfiguration: std::ptr::null::<AnyObject>(),
                completionHandler: Some(&*completion)
            ];
        });

        match timeout(SNAPSHOT_TIMEOUT, rx).await {
            Ok(Ok(Ok(bytes))) => Ok(bytes),
            Ok(Ok(Err(err))) => Err(WebViewError::WebView(err)),
            Ok(Err(_)) => Err(WebViewError::WebView(
                "screenshot request was canceled".to_string(),
            )),
            Err(_) => Err(WebViewError::WebView("screenshot timed out".to_string())),
        }
    }

    /// Helper method to clear browsing data on main thread
    fn clear_browsing_data_on_main_thread(&self) -> Result<(), WebViewError> {
        unsafe {
            let Some(mtm) = MainThreadMarker::new() else {
                return Err(WebViewError::WebView("Not on main thread".to_string()));
            };

            // Get the website data store from the configuration
            let config: *mut AnyObject = msg_send![self.webview, configuration];
            let config_ref = &*(config as *const WKWebViewConfiguration);
            let data_store = config_ref.websiteDataStore();

            let all_types = WKWebsiteDataStore::allWebsiteDataTypes(mtm);
            let distant_past = NSDate::distantPast();
            let completion = StackBlock::new(|| {}).copy();
            data_store.removeDataOfTypes_modifiedSince_completionHandler(
                &all_types,
                &distant_past,
                &completion,
            );

            log::info!("Clearing browsing data");
            Ok(())
        }
    }

    /// Helper method to update the user-agent override on the main thread.
    fn set_user_agent_override_on_main_thread(
        &self,
        user_agent: &UserAgentOverride,
    ) -> Result<(), WebViewError> {
        unsafe {
            match user_agent {
                UserAgentOverride::Default => {
                    let _: () =
                        msg_send![self.webview, setCustomUserAgent: std::ptr::null::<NSString>()];
                }
                UserAgentOverride::Custom(user_agent) => {
                    let user_agent = NSString::from_str(user_agent);
                    let _: () = msg_send![self.webview, setCustomUserAgent: &*user_agent];
                }
            }
            Ok(())
        }
    }
}

#[async_trait]
impl WebViewController for WebViewInner {
    fn load_url(&self, url: &str) -> Result<(), WebViewError> {
        record_requested_url(&self.webtag, url);
        if MainThreadMarker::new().is_some() {
            // Already on main thread, execute directly
            self.load_url_on_main_thread(url)
        } else {
            // Not on main thread, dispatch to main thread using GCD
            let webview_retained_addr = self.retain_webview_for_dispatch();
            let url_clone = url.to_string();

            DispatchQueue::main().exec_async(move || {
                let (_webview_retained, webview_ptr) =
                    unsafe { dispatched_webview(webview_retained_addr) };
                let url_nsstring = NSString::from_str(&url_clone);
                let url = NSURL::URLWithString(&url_nsstring);
                if let Some(url) = url {
                    load_apple_url(webview_ptr, &url);
                }
            });

            Ok(())
        }
    }

    fn load_data(&self, request: LoadDataRequest<'_>) -> Result<(), WebViewError> {
        if MainThreadMarker::new().is_some() {
            // Already on main thread, execute directly
            self.load_data_on_main_thread(request)
        } else {
            // Not on main thread, dispatch to main thread using GCD
            let webview_retained_addr = self.retain_webview_for_dispatch();
            let data_clone = request.data.to_string();
            let base_url_clone = request.base_url.to_string();

            DispatchQueue::main().exec_async(move || unsafe {
                let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
                let data_nsstring = NSString::from_str(&data_clone);
                let base_url_nsstring = NSString::from_str(&base_url_clone);
                let base_url = NSURL::URLWithString(&base_url_nsstring);

                if let Some(base_url) = base_url {
                    let _: *mut AnyObject =
                        msg_send![webview_ptr, loadHTMLString: &*data_nsstring, baseURL: &*base_url];
                }
            });

            Ok(())
        }
    }

    fn exec_js(&self, js: &str) -> Result<(), WebViewError> {
        if MainThreadMarker::new().is_some() {
            unsafe {
                let js_string = NSString::from_str(js);
                let completion =
                    StackBlock::new(|_result: *mut AnyObject, _error: *mut NSError| {}).copy();
                let _: () = msg_send![
                    self.webview,
                    evaluateJavaScript: &*js_string,
                    completionHandler: Some(&*completion)
                ];
                Ok(())
            }
        } else {
            let webview_retained_addr = self.retain_webview_for_dispatch();
            let js_clone = js.to_string();

            DispatchQueue::main().exec_async(move || unsafe {
                let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
                let js_nsstring = NSString::from_str(&js_clone);
                let completion =
                    StackBlock::new(|_result: *mut AnyObject, _error: *mut NSError| {}).copy();
                let _: () = msg_send![
                    webview_ptr,
                    evaluateJavaScript: &*js_nsstring,
                    completionHandler: Some(&*completion)
                ];
            });

            Ok(())
        }
    }

    async fn eval_js(&self, js: &str) -> Result<serde_json::Value, WebViewScriptError> {
        let body = build_async_eval_body(js, None);
        let envelope = self.call_async_javascript_envelope(&body).await?;
        parse_wrapped_eval_result(&envelope)
    }

    fn post_message(&self, message: &str) -> Result<(), WebViewError> {
        self.apple_bridge_transport.enqueue_message(message)
    }

    fn post_message_to_document(
        &self,
        expected_generation: DocumentGeneration,
        gate: Arc<dyn DocumentOutboundGate>,
        message: &str,
    ) -> Result<(), WebViewError> {
        // The ID was allocated before this WKWebView was created. It must not
        // be rediscovered from `self.webview`: Objective-C can recycle that
        // pointer for a successor with the same logical WebTag.
        let webtag = self.webtag.clone();
        let native_view_id = self.native_view_id;
        let script = document_message_script(message);

        if MainThreadMarker::new().is_some() {
            post_message_to_current_document(
                &webtag,
                native_view_id,
                expected_generation,
                gate.as_ref(),
                &script,
            );
        } else {
            DispatchQueue::main().exec_async(move || {
                post_message_to_current_document(
                    &webtag,
                    native_view_id,
                    expected_generation,
                    gate.as_ref(),
                    &script,
                );
            });
        }
        Ok(())
    }

    fn clear_browsing_data(&self) -> Result<(), WebViewError> {
        if MainThreadMarker::new().is_some() {
            // Already on main thread, execute directly
            self.clear_browsing_data_on_main_thread()
        } else {
            // Not on main thread, dispatch to main thread using GCD
            let webview_retained_addr = self.retain_webview_for_dispatch();

            DispatchQueue::main().exec_async(move || unsafe {
                let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
                let Some(mtm) = MainThreadMarker::new() else {
                    return;
                };

                let configuration: *mut AnyObject = msg_send![webview_ptr, configuration];
                let config_ref = &*(configuration as *const WKWebViewConfiguration);
                let data_store = config_ref.websiteDataStore();

                let data_types = WKWebsiteDataStore::allWebsiteDataTypes(mtm);
                let distant_past = NSDate::distantPast();
                let completion = StackBlock::new(|| {}).copy();
                data_store.removeDataOfTypes_modifiedSince_completionHandler(
                    &data_types,
                    &distant_past,
                    &completion,
                );
            });

            Ok(())
        }
    }

    fn set_user_agent_override(&self, user_agent: UserAgentOverride) -> Result<(), WebViewError> {
        if MainThreadMarker::new().is_some() {
            // Already on main thread, execute directly
            self.set_user_agent_override_on_main_thread(&user_agent)
        } else {
            // Not on main thread, dispatch to main thread using GCD
            let webview_retained_addr = self.retain_webview_for_dispatch();

            DispatchQueue::main().exec_async(move || unsafe {
                let (_webview_retained, webview_ptr) = dispatched_webview(webview_retained_addr);
                match user_agent {
                    UserAgentOverride::Default => {
                        let _: () = msg_send![webview_ptr, setCustomUserAgent: std::ptr::null::<NSString>()];
                    }
                    UserAgentOverride::Custom(user_agent) => {
                        let user_agent = NSString::from_str(&user_agent);
                        let _: () = msg_send![webview_ptr, setCustomUserAgent: &*user_agent];
                    }
                }
            });

            Ok(())
        }
    }

    async fn current_url(&self) -> Result<Option<String>, WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let (tx, rx) = oneshot::channel::<Option<String>>();

        DispatchQueue::main().exec_async(move || {
            let (_webview_retained, webview_ptr) =
                unsafe { dispatched_webview(webview_retained_addr) };
            let _ = tx.send(source_page_url_from_webview(webview_ptr));
        });

        rx.await
            .map_err(|_| WebViewError::WebView("WKWebView current URL callback dropped".into()))
    }

    fn reload(&self) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let _: *mut AnyObject = msg_send![webview, reload];
        });
        Ok(())
    }

    fn go_back(&self) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let _: *mut AnyObject = msg_send![webview, goBack];
        });
        Ok(())
    }

    /// The SDK's Back button takes the same way.
    fn go_back_past_errors(
        &self,
        shown: Option<&str>,
        _failed: &[String],
    ) -> Result<(), WebViewError> {
        // A failed load has no entry here, so nothing else is passed.
        let Some(failed_url) = shown.map(str::to_string) else {
            return self.go_back();
        };
        let webview_retained_addr = self.retain_webview_for_dispatch();
        DispatchQueue::main().exec_async(move || unsafe {
            let (webview, _) = dispatched_webview(webview_retained_addr);
            if webview
                .class()
                .responds_to(objc2::sel!(lingxiaGoBackFromErrorPageOf:))
            {
                let failed_url = NSString::from_str(&failed_url);
                let _: () = msg_send![&*webview, lingxiaGoBackFromErrorPageOf: &*failed_url];
            } else {
                let _: *mut AnyObject = msg_send![&*webview, goBack];
            }
        });
        Ok(())
    }

    fn stop_loading(&self) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let _: () = msg_send![webview, stopLoading];
        });
        Ok(())
    }

    fn forget_history(&self) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let webtag = self.webtag.clone();
        let native_view_id = self.native_view_id;
        let forget = move || {
            let (_webview_retained, webview) = unsafe { dispatched_webview(webview_retained_addr) };
            HISTORY_FLOORS.with_borrow_mut(|floors| {
                match unsafe { current_history_item(webview) } {
                    Some(item) => floors.insert(webview as usize, item),
                    None => floors.remove(&(webview as usize)),
                }
            });
            submit_back_forward(&webtag, native_view_id, webview);
        };
        if MainThreadMarker::new().is_some() {
            forget();
        } else {
            DispatchQueue::main().exec_async(forget);
        }
        Ok(())
    }

    fn go_forward(&self) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let _: *mut AnyObject = msg_send![webview, goForward];
        });
        Ok(())
    }

    async fn list_cookies(&self) -> Result<Vec<WebViewCookie>, WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let (tx, rx) = oneshot::channel::<Result<Vec<WebViewCookie>, WebViewError>>();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let configuration: *mut AnyObject = msg_send![webview, configuration];
            if configuration.is_null() {
                let _ = tx.send(Err(WebViewError::WebView(
                    "WKWebView configuration is unavailable".to_string(),
                )));
                return;
            }
            let config_ref = &*(configuration as *const WKWebViewConfiguration);
            let cookie_store = config_ref.websiteDataStore().httpCookieStore();
            let tx_state = Arc::new(Mutex::new(Some(tx)));
            let tx_state_for_block = Arc::clone(&tx_state);
            let completion =
                StackBlock::new(move |cookies: std::ptr::NonNull<NSArray<NSHTTPCookie>>| {
                    let cookies_ref = cookies.as_ref();
                    let count: usize = msg_send![cookies_ref, count];
                    let mut result = Vec::with_capacity(count);
                    for index in 0..count {
                        let cookie: *mut NSHTTPCookie =
                            msg_send![cookies_ref, objectAtIndex: index];
                        if !cookie.is_null() {
                            result.push(cookie_to_webview_cookie(&*cookie));
                        }
                    }
                    if let Some(sender) = tx_state_for_block
                        .lock()
                        .ok()
                        .and_then(|mut guard| guard.take())
                    {
                        let _ = sender.send(Ok(result));
                    }
                })
                .copy();
            cookie_store.getAllCookies(&completion);
        });
        rx.await
            .map_err(|_| WebViewError::WebView("cookie list request was canceled".to_string()))?
    }

    async fn set_cookie(&self, request: WebViewCookieSetRequest) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let (tx, rx) = oneshot::channel::<Result<(), WebViewError>>();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let configuration: *mut AnyObject = msg_send![webview, configuration];
            if configuration.is_null() {
                let _ = tx.send(Err(WebViewError::WebView(
                    "WKWebView configuration is unavailable".to_string(),
                )));
                return;
            }

            let cookie = match cookie_from_set_request(&request) {
                Ok(cookie) => cookie,
                Err(err) => {
                    let _ = tx.send(Err(err));
                    return;
                }
            };

            let config_ref = &*(configuration as *const WKWebViewConfiguration);
            let cookie_store = config_ref.websiteDataStore().httpCookieStore();
            let tx_state = Arc::new(Mutex::new(Some(tx)));
            let tx_state_for_block = Arc::clone(&tx_state);
            let completion = StackBlock::new(move || {
                if let Some(sender) = tx_state_for_block
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take())
                {
                    let _ = sender.send(Ok(()));
                }
            })
            .copy();
            cookie_store.setCookie_completionHandler(&cookie, Some(&*completion));
        });
        rx.await
            .map_err(|_| WebViewError::WebView("cookie set request was canceled".to_string()))?
    }

    async fn delete_cookie(
        &self,
        name: &str,
        domain: &str,
        path: &str,
    ) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let name = name.to_string();
        let domain = domain.to_string();
        let path = if path.trim().is_empty() {
            "/".to_string()
        } else {
            path.to_string()
        };
        let (tx, rx) = oneshot::channel::<Result<(), WebViewError>>();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let configuration: *mut AnyObject = msg_send![webview, configuration];
            if configuration.is_null() {
                let _ = tx.send(Err(WebViewError::WebView(
                    "WKWebView configuration is unavailable".to_string(),
                )));
                return;
            }
            let config_ref = &*(configuration as *const WKWebViewConfiguration);
            let cookie_store = config_ref.websiteDataStore().httpCookieStore();
            let cookie_store_for_block = cookie_store.clone();
            let delete_state = Arc::new(Mutex::new(CookieDeleteCompletionState {
                pending: 0,
                enumerated: false,
                sender: Some(tx),
            }));
            let delete_state_for_block = Arc::clone(&delete_state);
            let completion =
                StackBlock::new(move |cookies: std::ptr::NonNull<NSArray<NSHTTPCookie>>| {
                    let cookies_ref = cookies.as_ref();
                    let count: usize = msg_send![cookies_ref, count];
                    for index in 0..count {
                        let cookie: *mut NSHTTPCookie =
                            msg_send![cookies_ref, objectAtIndex: index];
                        if cookie.is_null() {
                            continue;
                        }
                        let candidate = cookie_to_webview_cookie(&*cookie);
                        if candidate.name == name
                            && cookie_delete_domain_matches(&candidate.domain, &domain)
                            && candidate.path == path
                        {
                            if let Ok(mut guard) = delete_state_for_block.lock() {
                                guard.pending += 1;
                            }
                            let delete_state_for_completion = Arc::clone(&delete_state_for_block);
                            let delete_completion = StackBlock::new(move || {
                                if let Ok(mut guard) = delete_state_for_completion.lock() {
                                    guard.pending = guard.pending.saturating_sub(1);
                                }
                                finish_cookie_delete_if_done(&delete_state_for_completion);
                            })
                            .copy();
                            cookie_store_for_block.deleteCookie_completionHandler(
                                &*cookie,
                                Some(&*delete_completion),
                            );
                        }
                    }
                    if let Ok(mut guard) = delete_state_for_block.lock() {
                        guard.enumerated = true;
                    }
                    finish_cookie_delete_if_done(&delete_state_for_block);
                })
                .copy();
            cookie_store.getAllCookies(&completion);
        });
        rx.await
            .map_err(|_| WebViewError::WebView("cookie delete request was canceled".to_string()))?
    }

    #[cfg(target_os = "macos")]
    async fn take_screenshot_region(
        &self,
        region: crate::ScreenshotRegion,
    ) -> Result<Vec<u8>, WebViewError> {
        match region {
            crate::ScreenshotRegion::FullPage { .. } => self.take_full_page_macos().await,
            crate::ScreenshotRegion::Clip {
                x,
                y,
                width,
                height,
                scroll_x,
                scroll_y,
            } => {
                let rect = NSRect {
                    origin: NSPoint {
                        x: x - scroll_x,
                        y: y - scroll_y,
                    },
                    size: NSSize { width, height },
                };
                self.take_snapshot_macos(Some(rect)).await
            }
        }
    }

    async fn take_screenshot(&self) -> Result<Vec<u8>, WebViewError> {
        #[cfg(target_os = "macos")]
        {
            self.take_screenshot_macos().await
        }
        #[cfg(target_os = "ios")]
        {
            self.take_screenshot_ios().await
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            Err(WebViewError::WebView(
                "screenshot is not implemented for this Apple-targeted build".to_string(),
            ))
        }
    }

    async fn clear_cookies(&self) -> Result<(), WebViewError> {
        let webview_retained_addr = self.retain_webview_for_dispatch();
        let (tx, rx) = oneshot::channel::<Result<(), WebViewError>>();
        DispatchQueue::main().exec_async(move || unsafe {
            let (_webview_retained, webview) = dispatched_webview(webview_retained_addr);
            let configuration: *mut AnyObject = msg_send![webview, configuration];
            if configuration.is_null() {
                let _ = tx.send(Err(WebViewError::WebView(
                    "WKWebView configuration is unavailable".to_string(),
                )));
                return;
            }
            let config_ref = &*(configuration as *const WKWebViewConfiguration);
            let cookie_store = config_ref.websiteDataStore().httpCookieStore();
            let cookie_store_for_block = cookie_store.clone();
            let delete_state = Arc::new(Mutex::new(CookieDeleteCompletionState {
                pending: 0,
                enumerated: false,
                sender: Some(tx),
            }));
            let delete_state_for_block = Arc::clone(&delete_state);
            let completion =
                StackBlock::new(move |cookies: std::ptr::NonNull<NSArray<NSHTTPCookie>>| {
                    let cookies_ref = cookies.as_ref();
                    let count: usize = msg_send![cookies_ref, count];
                    for index in 0..count {
                        let cookie: *mut NSHTTPCookie =
                            msg_send![cookies_ref, objectAtIndex: index];
                        if !cookie.is_null() {
                            if let Ok(mut guard) = delete_state_for_block.lock() {
                                guard.pending += 1;
                            }
                            let delete_state_for_completion = Arc::clone(&delete_state_for_block);
                            let delete_completion = StackBlock::new(move || {
                                if let Ok(mut guard) = delete_state_for_completion.lock() {
                                    guard.pending = guard.pending.saturating_sub(1);
                                }
                                finish_cookie_delete_if_done(&delete_state_for_completion);
                            })
                            .copy();
                            cookie_store_for_block.deleteCookie_completionHandler(
                                &*cookie,
                                Some(&*delete_completion),
                            );
                        }
                    }
                    if let Ok(mut guard) = delete_state_for_block.lock() {
                        guard.enumerated = true;
                    }
                    finish_cookie_delete_if_done(&delete_state_for_block);
                })
                .copy();
            cookie_store.getAllCookies(&completion);
        });
        rx.await
            .map_err(|_| WebViewError::WebView("cookie clear request was canceled".to_string()))?
    }

    async fn clear_site_data(
        &self,
        url: &str,
        options: ClearSiteDataOptions,
    ) -> Result<ClearSiteDataResult, WebViewError> {
        crate::apple::data_store::clear_site_data_for_url(url, options).await
    }
}

#[derive(Debug, Deserialize)]
#[cfg(all(feature = "webview-input", target_os = "macos"))]
struct InputHelperElementResult {
    ok: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    count: usize,
    #[serde(default)]
    index: usize,
    #[serde(default, rename = "centerX")]
    center_x: f64,
    #[serde(default, rename = "centerY")]
    center_y: f64,
    #[serde(default, rename = "viewportWidth")]
    viewport_width: f64,
    #[serde(default, rename = "viewportHeight")]
    viewport_height: f64,
    #[serde(default)]
    visible: bool,
    // Part of the query payload; the editable check is done in JS at input time.
    #[serde(default)]
    editable: bool,
}

#[cfg(all(feature = "webview-input", target_os = "macos"))]
impl WebViewInner {
    async fn run_input_on_main<T, F>(&self, f: F) -> Result<T, WebViewInputError>
    where
        T: Send + 'static,
        F: FnOnce(usize) -> Result<T, WebViewInputError> + Send + 'static,
    {
        if MainThreadMarker::new().is_some() {
            return f(self.webview as usize);
        }

        let webview_retained_addr = self.retain_webview_for_dispatch();
        let (tx, rx) = oneshot::channel();
        DispatchQueue::main().exec_async(move || {
            let (_webview_retained, webview_ptr) =
                unsafe { dispatched_webview(webview_retained_addr) };
            let _ = tx.send(f(webview_ptr as usize));
        });
        rx.await.map_err(|_| WebViewInputError::Destroyed)?
    }

    async fn query_helper_element(
        &self,
        selector: &str,
        index: Option<usize>,
    ) -> Result<InputHelperElementResult, WebViewInputError> {
        let selector_json = serde_json::to_string(selector)
            .map_err(|err| WebViewInputError::Platform(format!("Invalid selector: {err}")))?;
        let index_json = serde_json::to_string(&index)
            .map_err(|err| WebViewInputError::Platform(format!("Invalid selector index: {err}")))?;
        let expr = format!("window.__LingXiaInput.query_box({selector_json}, {index_json})");
        let script = format!("JSON.stringify({})", build_helper_invocation(&expr));
        let raw = self
            .eval_js_raw_string(&script)
            .await
            .map_err(WebViewInputError::Script)?;
        let result: InputHelperElementResult = serde_json::from_str(&raw).map_err(|err| {
            WebViewInputError::Platform(format!(
                "Failed to decode input helper element result: {err}"
            ))
        })?;
        if !result.ok {
            return Err(WebViewInputError::ElementNotFound(
                result.error.unwrap_or_else(|| {
                    format!(
                        "selector matched {} element(s), index {} is unavailable: {}",
                        result.count, result.index, selector
                    )
                }),
            ));
        }
        Ok(result)
    }

    async fn focus_helper_element(
        &self,
        selector: &str,
        index: Option<usize>,
    ) -> Result<(), WebViewInputError> {
        let selector_json = serde_json::to_string(selector)
            .map_err(|err| WebViewInputError::Platform(format!("Invalid selector: {err}")))?;
        let index_json = serde_json::to_string(&index)
            .map_err(|err| WebViewInputError::Platform(format!("Invalid selector index: {err}")))?;
        let expr = format!("window.__LingXiaInput.focus({selector_json}, {index_json})");
        let script = format!("JSON.stringify({})", build_helper_invocation(&expr));
        let raw = self
            .eval_js_raw_string(&script)
            .await
            .map_err(WebViewInputError::Script)?;
        let result: InputHelperElementResult = serde_json::from_str(&raw).map_err(|err| {
            WebViewInputError::Platform(format!("Failed to decode input focus result: {err}"))
        })?;
        if result.ok {
            Ok(())
        } else {
            Err(WebViewInputError::ElementNotInteractable(
                result
                    .error
                    .unwrap_or_else(|| format!("Element cannot be focused: {selector}")),
            ))
        }
    }

    fn webview_screen_point_on_main(
        webview_ptr: usize,
        x: f64,
        y: f64,
    ) -> Result<CGPoint, WebViewInputError> {
        unsafe {
            let view = &*(webview_ptr as *mut NSView);
            let bounds = view.bounds();
            let local_y = if view.isFlipped() {
                y
            } else {
                bounds.size.height - y
            };
            let window_point = view.convertPoint_toView(NSPoint::new(x, local_y), None);
            let window = view.window().ok_or_else(|| {
                WebViewInputError::Platform("WebView is not attached to a window".to_string())
            })?;
            Ok(window.convertPointToScreen(window_point))
        }
    }

    async fn webview_center_screen_point(&self) -> Result<CGPoint, WebViewInputError> {
        self.run_input_on_main(|webview_ptr| unsafe {
            let view = &*(webview_ptr as *mut NSView);
            let bounds = view.bounds();
            Self::webview_screen_point_on_main(
                webview_ptr,
                bounds.size.width / 2.0,
                bounds.size.height / 2.0,
            )
        })
        .await
    }

    fn focus_webview_for_input_on_main(webview_ptr: usize) -> Result<(), WebViewInputError> {
        unsafe {
            let view = &*(webview_ptr as *mut NSView);
            let window = view.window().ok_or_else(|| {
                WebViewInputError::Platform("WebView is not attached to a window".to_string())
            })?;
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if !app.is_null() {
                let _: () = msg_send![app, activateIgnoringOtherApps: true];
            }
            window.makeKeyAndOrderFront(None);
            let responder = &*(webview_ptr as *mut NSResponder);
            let _ = window.makeFirstResponder(Some(responder));
        }
        Ok(())
    }

    async fn focus_webview_for_input(&self) -> Result<(), WebViewInputError> {
        self.run_input_on_main(Self::focus_webview_for_input_on_main)
            .await
    }

    /// Run `body` in the page (as an async function body) for its effect.
    async fn run_input_script(&self, body: &str) -> Result<(), WebViewInputError> {
        self.call_async_javascript_envelope(body)
            .await
            .map(|_| ())
            .map_err(|err| match err {
                WebViewScriptError::Destroyed => WebViewInputError::Destroyed,
                other => WebViewInputError::Platform(other.to_string()),
            })
    }

    /// Wait until the page has painted: two animation frames, the second one
    /// after the frame that picked up earlier changes. WebKit pauses
    /// animation frames for a page it considers hidden (an occluded or
    /// minimized window), so a short timer stands in for them there.
    async fn wait_presentation_update(&self) -> Result<(), WebViewInputError> {
        self.run_input_script(&animation_frames_script(2)).await
    }

    /// Wait until the web process has handled the mouse events sent so far.
    /// Script evaluation is ordered after input already delivered to the
    /// page, so a round trip that also yields one frame is enough.
    async fn wait_pending_mouse_events(&self) -> Result<(), WebViewInputError> {
        self.run_input_script(&animation_frames_script(1)).await
    }

    /// An editing command on the focused element, through the page's
    /// `document.execCommand`.
    async fn execute_edit_command(
        &self,
        command: &'static str,
        argument: String,
    ) -> Result<(), WebViewInputError> {
        let command = match command {
            "SelectAll" => "selectAll",
            "DeleteBackward" => "delete",
            "InsertText" => "insertText",
            other => other,
        };
        let body = format!(
            "if (!document.execCommand({}, false, {})) {{ throw new Error('edit command failed'); }} return '';",
            serde_json::to_string(command).unwrap_or_default(),
            serde_json::to_string(&argument).unwrap_or_default(),
        );
        self.run_input_script(&body).await
    }

    fn post_mouse_click_at_on_main(
        webview_ptr: usize,
        x: f64,
        y: f64,
    ) -> Result<(), WebViewInputError> {
        unsafe {
            let view = &*(webview_ptr as *mut NSView);
            let window = view.window().ok_or_else(|| {
                WebViewInputError::Platform("WebView is not attached to a window".to_string())
            })?;
            let bounds = view.bounds();
            // The page counts in its own pixels, which the person may have zoomed.
            let zoom: f64 = msg_send![webview_ptr as *mut AnyObject, pageZoom];
            let (x, y) = (x * zoom, y * zoom);
            let local_y = if view.isFlipped() {
                y
            } else {
                bounds.size.height - y
            };
            let location = view.convertPoint_toView(NSPoint::new(x, local_y), None);
            let window_number = window.windowNumber();
            let down = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                NSEventType::LeftMouseDown,
                location,
                NSEventModifierFlags::empty(),
                0.0,
                window_number,
                None,
                0,
                1,
                1.0,
            )
            .ok_or_else(|| WebViewInputError::Platform("Failed to create mouse down event".to_string()))?;
            let up = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                NSEventType::LeftMouseUp,
                location,
                NSEventModifierFlags::empty(),
                0.0,
                window_number,
                None,
                0,
                1,
                1.0,
            )
            .ok_or_else(|| WebViewInputError::Platform("Failed to create mouse up event".to_string()))?;

            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return Err(WebViewInputError::Platform(
                    "NSApplication.sharedApplication is null".to_string(),
                ));
            }
            let down_ptr = down.as_ref() as *const NSEvent as *mut AnyObject;
            let up_ptr = up.as_ref() as *const NSEvent as *mut AnyObject;
            let _: () = msg_send![app, postEvent: down_ptr, atStart: false];
            let _: () = msg_send![app, postEvent: up_ptr, atStart: false];
        }
        Ok(())
    }

    async fn post_mouse_click_at(&self, x: f64, y: f64) -> Result<(), WebViewInputError> {
        self.run_input_on_main(move |webview_ptr| {
            Self::post_mouse_click_at_on_main(webview_ptr, x, y)
        })
        .await?;
        self.wait_pending_mouse_events().await
    }

    fn post_scroll_at_on_main(
        webview_ptr: usize,
        _point: CGPoint,
        dx: f64,
        dy: f64,
    ) -> Result<(), WebViewInputError> {
        unsafe {
            let view = &*(webview_ptr as *mut NSView);
            let window = view.window().ok_or_else(|| {
                WebViewInputError::Platform("WebView is not attached to a window".to_string())
            })?;
            let bounds = view.bounds();
            let center = NSPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0);
            let window_point = view.convertPoint_toView(center, None);
            let _ = &window;
            let main_display_height = CGDisplayBounds(CGMainDisplayID()).size.height;
            // An NSEvent made from a CGEvent has no window, so AppKit reports
            // its screen location as `locationInWindow`, and WebKit reads that
            // as window coordinates. Place the event at the window point
            // (flipped to CoreGraphics' top-left origin) so the view sees it
            // where the page is.
            let cg_point = CGPoint {
                x: window_point.x,
                y: main_display_height - window_point.y,
            };

            // CGEventCreateScrollWheelEvent's wheel order is vertical, then horizontal.
            // Positive API dy means scroll viewport down, so the native wheel delta is negated.
            let event_ref = CGEventCreateScrollWheelEvent(
                std::ptr::null_mut(),
                0,
                2,
                (-dy).round() as i32,
                (-dx).round() as i32,
            )
            .ok_or_else(|| {
                WebViewInputError::Platform("Failed to create scroll event".to_string())
            })?;
            let event = CFRetained::<CGEvent>::from_raw(event_ref);
            CGEvent::set_location(Some(event.as_ref()), cg_point);

            let ns_event = NSEvent::eventWithCGEvent(event.as_ref()).ok_or_else(|| {
                WebViewInputError::Platform("Failed to convert scroll event".to_string())
            })?;
            let relative_event = ns_event.as_ref() as *const NSEvent as *mut AnyObject;
            let webview = webview_ptr as *mut AnyObject;
            let _: () = msg_send![webview, scrollWheel: relative_event];
        }
        Ok(())
    }

    async fn post_scroll_at(
        &self,
        point: CGPoint,
        dx: f64,
        dy: f64,
    ) -> Result<(), WebViewInputError> {
        self.wait_presentation_update().await?;
        self.run_input_on_main(move |webview_ptr| {
            Self::post_scroll_at_on_main(webview_ptr, point, dx, dy)
        })
        .await?;
        self.wait_presentation_update().await
    }

    async fn post_unicode_text(&self, text: &str) -> Result<(), WebViewInputError> {
        let text = text.to_string();
        self.run_input_on_main(move |webview_ptr| {
            for ch in text.chars() {
                Self::post_appkit_key_on_main(
                    webview_ptr,
                    &ch.to_string(),
                    0,
                    NSEventModifierFlags::empty(),
                )?;
            }
            Ok(())
        })
        .await
    }

    fn post_appkit_key_on_main(
        webview_ptr: usize,
        characters: &str,
        key_code: u16,
        flags: NSEventModifierFlags,
    ) -> Result<(), WebViewInputError> {
        let (window, location) = unsafe {
            let view = &*(webview_ptr as *mut NSView);
            let window = view.window().ok_or_else(|| {
                WebViewInputError::Platform("WebView is not attached to a window".to_string())
            })?;
            (window, NSPoint::new(0.0, 0.0))
        };
        let chars = NSString::from_str(characters);
        let window_number = window.windowNumber();
        let down = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            location,
            flags,
            0.0,
            window_number,
            None,
            &chars,
            &chars,
            false,
            key_code,
        )
        .ok_or_else(|| WebViewInputError::Platform("Failed to create key down event".to_string()))?;
        let up = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyUp,
            location,
            flags,
            0.0,
            window_number,
            None,
            &chars,
            &chars,
            false,
            key_code,
        )
        .ok_or_else(|| WebViewInputError::Platform("Failed to create key up event".to_string()))?;
        unsafe {
            let webview = webview_ptr as *mut AnyObject;
            let down_ptr = down.as_ref() as *const NSEvent as *mut AnyObject;
            let up_ptr = up.as_ref() as *const NSEvent as *mut AnyObject;
            let _: () = msg_send![webview, keyDown: down_ptr];
            let _: () = msg_send![webview, keyUp: up_ptr];
        }
        Ok(())
    }

    async fn post_appkit_key(
        &self,
        characters: String,
        key_code: u16,
        flags: NSEventModifierFlags,
    ) -> Result<(), WebViewInputError> {
        self.run_input_on_main(move |webview_ptr| {
            Self::post_appkit_key_on_main(webview_ptr, &characters, key_code, flags)
        })
        .await
    }

    async fn post_special_key(&self, key_code: u16) -> Result<(), WebViewInputError> {
        self.post_appkit_key(
            Self::key_char_for_code(key_code).to_string(),
            key_code,
            NSEventModifierFlags::empty(),
        )
        .await
    }

    async fn clear_focused_text(&self) -> Result<(), WebViewInputError> {
        self.execute_edit_command("SelectAll", String::new())
            .await?;
        self.execute_edit_command("DeleteBackward", String::new())
            .await
    }

    fn key_char_for_code(key_code: u16) -> &'static str {
        match key_code {
            36 => "\r",
            48 => "\t",
            49 => " ",
            51 => "\u{7f}",
            53 => "\u{1b}",
            115 => "\u{f729}",
            116 => "\u{f72c}",
            117 => "\u{f728}",
            119 => "\u{f72b}",
            121 => "\u{f72d}",
            123 => "\u{f702}",
            124 => "\u{f703}",
            125 => "\u{f701}",
            126 => "\u{f700}",
            _ => "",
        }
    }

    fn scroll_delta(center: f64, viewport: f64) -> f64 {
        if !center.is_finite() || !viewport.is_finite() || viewport <= 0.0 {
            return 0.0;
        }
        (center - (viewport / 2.0)).clamp(-900.0, 900.0)
    }

    async fn ensure_element_visible(
        &self,
        selector: &str,
        index: Option<usize>,
    ) -> Result<InputHelperElementResult, WebViewInputError> {
        let point = self.webview_center_screen_point().await?;
        for _ in 0..12 {
            let result = self.query_helper_element(selector, index).await?;
            if result.visible {
                return Ok(result);
            }
            let dx = Self::scroll_delta(result.center_x, result.viewport_width);
            let dy = Self::scroll_delta(result.center_y, result.viewport_height);
            if dx.abs() < 1.0 && dy.abs() < 1.0 {
                break;
            }
            self.focus_webview_for_input().await?;
            self.post_scroll_at(point, dx, dy).await?;
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        let result = self.query_helper_element(selector, index).await?;
        if result.visible {
            Ok(result)
        } else {
            Err(WebViewInputError::ElementNotInteractable(format!(
                "Element not visible: {selector}"
            )))
        }
    }

    /// True when the WebView is in a window's view hierarchy. Native NSEvent
    /// input requires this; AppUI renders pages off-surface (no window), and the
    /// caller routes those to DOM-level JS synthesis instead.
    pub(crate) async fn is_window_attached(&self) -> bool {
        self.run_input_on_main(|webview_ptr| unsafe {
            let view = &*(webview_ptr as *mut NSView);
            Ok(view.window().is_some())
        })
        .await
        .unwrap_or(false)
    }

    pub(crate) async fn type_text_inner(
        &self,
        selector: &str,
        text: &str,
        options: TypeOptions,
    ) -> Result<(), WebViewInputError> {
        let result = self.ensure_element_visible(selector, options.index).await?;
        if !result.editable {
            return Err(WebViewInputError::ElementNotInteractable(format!(
                "Element is not editable: {selector}"
            )));
        }
        self.focus_webview_for_input().await?;
        self.post_mouse_click_at(result.center_x, result.center_y)
            .await?;
        tokio::time::sleep(Duration::from_millis(32)).await;
        if options.replace {
            self.clear_focused_text().await?;
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
        if !text.is_empty() {
            self.execute_edit_command("InsertText", text.to_string())
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn press_inner(
        &self,
        key: &str,
        options: PressOptions,
    ) -> Result<(), WebViewInputError> {
        if let Some(selector) = options.selector.as_deref() {
            self.ensure_element_visible(selector, options.index).await?;
            self.focus_webview_for_input().await?;
            self.focus_helper_element(selector, options.index).await?;
        }
        self.focus_webview_for_input().await?;
        let normalized = key.trim().to_ascii_lowercase();
        let mapped = match normalized.as_str() {
            "enter" | "return" => Some(36),
            "tab" => Some(48),
            "space" => Some(49),
            "backspace" | "delete" => Some(51),
            "escape" | "esc" => Some(53),
            "home" => Some(115),
            "pageup" => Some(116),
            "forwarddelete" => Some(117),
            "end" => Some(119),
            "pagedown" => Some(121),
            "arrowleft" | "left" => Some(123),
            "arrowright" | "right" => Some(124),
            "arrowdown" | "down" => Some(125),
            "arrowup" | "up" => Some(126),
            _ => None,
        };
        if let Some(key_code) = mapped {
            self.post_special_key(key_code).await
        } else if key.chars().count() == 1 {
            self.post_unicode_text(key).await
        } else {
            Err(WebViewInputError::Unsupported("unsupported macOS key name"))
        }
    }

    pub(crate) async fn scroll_inner(
        &self,
        dx: f64,
        dy: f64,
        _options: ScrollOptions,
    ) -> Result<(), WebViewInputError> {
        self.focus_webview_for_input().await?;
        let point = self.webview_center_screen_point().await?;
        self.post_scroll_at(point, dx, dy).await?;
        Ok(())
    }

    pub(crate) async fn scroll_to_inner(
        &self,
        selector: &str,
        _options: ScrollOptions,
    ) -> Result<(), WebViewInputError> {
        let _ = self.ensure_element_visible(selector, None).await?;
        Ok(())
    }
}

// Associated storage dies with WKNavigation, so allocator address reuse cannot
// alias the normalizer's active or recently completed navigation evidence.
static APPLE_NAVIGATION_KEY_ASSOCIATION: u8 = 0;
static NEXT_APPLE_NAVIGATION_KEY: Mutex<NativeKey> = Mutex::new(1);

fn apple_navigation_object_key(navigation: &AnyObject) -> NativeKey {
    // Serialize lookup + assignment too: two observations of one object must
    // never mint different keys. No delegate/normalizer calls run under this lock.
    let mut next = NEXT_APPLE_NAVIGATION_KEY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let association = std::ptr::addr_of!(APPLE_NAVIGATION_KEY_ASSOCIATION).cast();
    unsafe {
        let existing = objc2::ffi::objc_getAssociatedObject(navigation, association);
        if !existing.is_null() {
            return msg_send![existing, unsignedLongLongValue];
        }
        let key = *next;
        *next = next
            .checked_add(1)
            .expect("Apple navigation key space exhausted");
        let value = NSNumber::numberWithUnsignedLongLong(key);
        objc2::ffi::objc_setAssociatedObject(
            (navigation as *const AnyObject).cast_mut(),
            association,
            Retained::as_ptr(&value).cast_mut().cast(),
            objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
        key
    }
}

impl Drop for WebViewInner {
    fn drop(&mut self) {
        self.apple_bridge_transport.shutdown();
        // WebView cleanup - only cleanup the actual WebView resources
        // Runtime storage is managed separately
        if MainThreadMarker::new().is_some() {
            self.cleanup_webview();
        } else {
            let webview_ptr_addr = self.webview as usize;
            let webtag = self.webtag.as_str().to_string();
            // The KVO observer must be deregistered on the main thread before
            // the WKWebView deallocates; move the retained observer across as
            // a raw pointer and release it there.
            let observer_ptr_addr = self
                .state_observer
                .take()
                .map(|observer| Retained::into_raw(observer) as usize)
                .unwrap_or(0);
            DispatchQueue::main().exec_async(move || unsafe {
                let webview_ptr = webview_ptr_addr as *mut AnyObject;
                let observer = if observer_ptr_addr != 0 {
                    let observer_ptr = observer_ptr_addr as *mut LingXiaWebViewStateObserver;
                    Retained::from_raw(observer_ptr)
                } else {
                    None
                };
                Self::cleanup_webview_on_main(webview_ptr, observer.as_deref(), webtag.as_str());
            });
            log::info!(
                "[WebViewInner] Apple WebViewInner dropped and cleanup requested ({})",
                self.webtag.as_str()
            );
        }
    }
}

/// Reconstruct the retained WKWebView handed to a main-queue closure by
/// [`WebViewInner::retain_webview_for_dispatch`]. The returned guard keeps the
/// object alive until the closure ends; the pointer is valid for messaging
/// while the guard is in scope.
unsafe fn dispatched_webview(addr: usize) -> (Retained<AnyObject>, *mut AnyObject) {
    let retained = unsafe { Retained::from_raw(addr as *mut AnyObject) }
        .expect("dispatched WKWebView must be non-null");
    let ptr = &*retained as *const AnyObject as *mut AnyObject;
    (retained, ptr)
}

impl WebViewInner {
    /// Retain the WKWebView for a queued main-queue closure, handed over as a
    /// raw address. `drop` releases its own reference through another queued
    /// closure; without this retain a queued msg_send can race that release
    /// and fire on a dangling pointer (SIGTRAP under rapid WebView churn).
    fn retain_webview_for_dispatch(&self) -> usize {
        unsafe {
            let retained =
                Retained::retain(self.webview).expect("WKWebView pointer must be non-null");
            Retained::into_raw(retained) as usize
        }
    }

    /// Takes the page's open dialogs off the screen, each answered as Cancel. Off the main
    /// thread this is queued, ahead of any teardown requested later.
    pub(crate) fn dismiss_js_dialogs(&self) {
        if MainThreadMarker::new().is_some() {
            self.ui_delegate.ivars().dialogs.dismiss_all();
            return;
        }
        // Main-thread-only, so it crosses as an address and is released over there.
        let delegate = Retained::into_raw(self.ui_delegate.clone()) as usize;
        DispatchQueue::main().exec_async(move || {
            let delegate = unsafe { Retained::from_raw(delegate as *mut LingXiaUIDelegate) };
            if let Some(delegate) = delegate {
                delegate.ivars().dialogs.dismiss_all();
            }
        });
    }

    /// Cleanup WebView resources on main thread and properly release the WebView
    fn cleanup_webview(&self) {
        unsafe {
            Self::cleanup_webview_on_main(
                self.webview,
                self.state_observer.as_deref(),
                self.webtag.as_str(),
            );
        }
    }

    unsafe fn cleanup_webview_on_main(
        webview: *mut AnyObject,
        observer: Option<&LingXiaWebViewStateObserver>,
        webtag: &str,
    ) {
        // WKWebView deallocation can throw Objective-C exceptions that Rust's
        // catch_unwind cannot handle. Keep the guard here so both the direct
        // main-thread drop and the dispatched cleanup path are protected.
        let result = objc2::exception::catch(std::panic::AssertUnwindSafe(|| unsafe {
            if let Some(observer) = observer {
                observer.unobserve(webview);
            }

            // WebKit keeps a page's user content controller alive past the
            // view, and with it every script message handler it retains (the
            // native component bridge and what that holds). Empty it with the
            // view so none of them outlive it.
            let configuration: *mut AnyObject = msg_send![webview, configuration];
            if !configuration.is_null() {
                let controller: *mut AnyObject = msg_send![configuration, userContentController];
                if !controller.is_null() {
                    let _: () = msg_send![controller, removeAllScriptMessageHandlers];
                    let _: () = msg_send![controller, removeAllUserScripts];
                }
            }

            // A page still on a screen of its own would leave that screen empty behind it.
            let _: () = msg_send![
                webview,
                closeAllMediaPresentationsWithCompletionHandler: std::ptr::null::<Block<dyn Fn()>>()
            ];

            // Remove from superview if attached to prevent memory leaks
            let _: () = msg_send![webview, removeFromSuperview];

            // Stop loading any ongoing requests
            let _: () = msg_send![webview, stopLoading];

            // Clear navigation delegate to prevent callbacks after deallocation
            let nil_navigation_delegate: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![webview, setNavigationDelegate: nil_navigation_delegate];

            // Clear UI delegate to prevent callbacks after deallocation
            let nil_ui_delegate: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![webview, setUIDelegate: nil_ui_delegate];

            // Clear scroll view delegate if any (iOS only — macOS WKWebView has no scrollView property)
            #[cfg(target_os = "ios")]
            {
                let scroll_view: *mut AnyObject = msg_send![webview, scrollView];
                if !scroll_view.is_null() {
                    let nil_scroll_delegate: *mut AnyObject = std::ptr::null_mut();
                    let _: () = msg_send![scroll_view, setDelegate: nil_scroll_delegate];
                }
            }

            // Release the WebView object
            let _: () = msg_send![webview, release];

            log::info!(
                "[WebViewInner] Apple WebView instance completely released: removed from superview, cleared all delegates, and released object ({})",
                webtag
            );
        }));
        if let Err(exception) = result {
            log::error!(
                "[WebViewInner] ObjC exception during WebView cleanup ({}): {:?}",
                webtag,
                exception
            );
        }
    }
}

// Message Handler Implementation (like Swift WebViewMessageHandler)
use objc2_web_kit::WKScriptMessageHandler;

const fn apple_message_frame(is_main_frame: bool) -> WebMessageFrame {
    if is_main_frame {
        WebMessageFrame::TopLevel
    } else {
        WebMessageFrame::Subframe
    }
}

/// Snapshot frame metadata while WebKit's callback owns the script message.
///
/// The URL is diagnostic only. A frame classification alone does not bind this
/// message to a committed document generation, so ingress remains Unbound.
unsafe fn apple_message_frame_and_source(
    message: *mut AnyObject,
) -> (WebMessageFrame, WebMessageSource) {
    let message = unsafe { &*(message as *const WKScriptMessage) };
    let frame = unsafe { message.frameInfo() };
    let message_frame = apple_message_frame(unsafe { frame.isMainFrame() });
    let url = unsafe { frame.request() }
        .URL()
        .and_then(|url| url.absoluteString())
        .map(|url| url.to_string());
    let origin = unsafe {
        let origin = frame.securityOrigin();
        format!(
            "{}://{}:{}",
            origin.protocol(),
            origin.host(),
            origin.port()
        )
    };
    (
        message_frame,
        WebMessageSource::diagnostic(url, Some(origin)),
    )
}

#[derive(Debug)]
pub struct LingXiaMessageHandlerIvars {
    appid: String,
    path: String,
    session_id: Option<u64>,
    native_webview: usize,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "LingXiaMessageHandler"]
    #[thread_kind = MainThreadOnly]
    #[ivars = LingXiaMessageHandlerIvars]
    pub struct LingXiaMessageHandler;

    unsafe impl NSObjectProtocol for LingXiaMessageHandler {}

    unsafe impl WKScriptMessageHandler for LingXiaMessageHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn user_content_controller_did_receive_script_message(
            &self,
            _controller: *mut AnyObject,
            message: *mut AnyObject,
        ) {
            unsafe {
                // Get message name to determine handler type before applying byte caps.
                let name: *mut AnyObject = msg_send![message, name];
                let handler_name = if !name.is_null() {
                    let ns_string = &*(name as *const NSString);
                    ns_string.to_string()
                } else {
                    "unknown".to_string()
                };

                // Get message body
                let body: *mut AnyObject = msg_send![message, body];

                let message_string = if !body.is_null() {
                    let is_string: objc2::runtime::Bool =
                        msg_send![body, isKindOfClass: objc2::class!(NSString)];
                    if is_string.as_bool() {
                        let ns_string = &*(body as *const NSString);
                        let within_limit =
                            if handler_name == crate::embed_mailbox::APPLE_EMBED_HANDLER {
                                ns_string.len() <= crate::embed_mailbox::MAX_EMBED_WIRE_BYTES
                            } else {
                                crate::webview::web_message_bytes_within_limit(ns_string.len())
                            };
                        if !within_limit {
                            self.reject_oversized_message();
                            return;
                        }
                        ns_string.to_string()
                    } else {
                        // All owned producers send JSON text. Rejecting objects
                        // prevents an attacker from forcing an unbounded
                        // NSJSONSerialization allocation before the byte cap.
                        log::warn!("Dropping Apple WebView message with non-string body");
                        return;
                    }
                } else {
                    log::error!("Message body is null");
                    return;
                };

                // Route to appropriate handler based on name (like Swift version)
                match handler_name.as_str() {
                    "LingXia" => {
                        let (frame, source) = apple_message_frame_and_source(message);
                        self.handle_bridge_message(message_string, frame, source);
                    }
                    crate::embed_mailbox::APPLE_EMBED_HANDLER => {
                        let (frame, source) = apple_message_frame_and_source(message);
                        if frame == WebMessageFrame::TopLevel
                            && let Some(webview) = self.current_webview()
                        {
                            let raw_origin = source
                                .reported_origin()
                                .and_then(crate::embed_mailbox::canonical_origin)
                                .or_else(|| {
                                    source
                                        .reported_url()
                                        .and_then(crate::embed_mailbox::canonical_origin)
                                })
                                .unwrap_or_default();
                            webview.dispatch_embed_wire(&message_string, &raw_origin);
                        }
                    }
                    "LingXiaConsole" => {
                        self.handle_console_message(message_string);
                    }
                    "LingXiaLifecycle" => {
                        let (frame, _) = apple_message_frame_and_source(message);
                        self.handle_document_restored(message_string, frame);
                    }
                    #[cfg(target_os = "macos")]
                    file_input_hint::HANDLER => {
                        file_input_hint::record(self.ivars().native_webview, &message_string);
                    }
                    _ => {
                        log::warn!("Unknown message handler: {}", handler_name);
                    }
                }
            }
        }
    }
);

impl LingXiaMessageHandler {
    fn current_webview(&self) -> Option<Arc<WebView>> {
        let ivars = self.ivars();
        let webtag = WebTag::new(&ivars.appid, &ivars.path, ivars.session_id);
        find_webview_for_native(&webtag, ivars.native_webview as *mut AnyObject)
    }

    fn reject_oversized_message(&self) {
        if let Some(webview) = self.current_webview() {
            webview.reject_oversized_web_message();
        }
    }

    /// Create a new message handler
    pub fn new(
        appid: String,
        path: String,
        session_id: Option<u64>,
        native_webview: usize,
        mtm: MainThreadMarker,
    ) -> Option<Retained<Self>> {
        unsafe {
            let instance = Self::alloc(mtm);
            let instance = instance.set_ivars(LingXiaMessageHandlerIvars {
                appid,
                path,
                session_id,
                native_webview,
            });
            let instance: Retained<Self> = msg_send![super(instance), init];
            Some(instance)
        }
    }

    /// Handle bridge messages
    fn handle_bridge_message(
        &self,
        message: String,
        frame: WebMessageFrame,
        source: WebMessageSource,
    ) {
        let ivars = self.ivars();

        let webtag = WebTag::new(&ivars.appid, &ivars.path, ivars.session_id);
        let native_webview = ivars.native_webview as *mut AnyObject;
        if let Some(webview) = find_webview_for_native(&webtag, native_webview) {
            webview.enqueue_web_message(
                message,
                frame,
                WebMessageTransport::AppleScriptMessage,
                source,
            );
        } else {
            log::debug!("Dropping script message from stale Apple WebView ({webtag})");
        }
    }

    /// Handle console messages
    fn handle_console_message(&self, message: String) {
        let ivars = self.ivars();
        let webtag = WebTag::new(&ivars.appid, &ivars.path, ivars.session_id);
        let native_webview = ivars.native_webview as *mut AnyObject;
        let Some(webview) = find_webview_for_native(&webtag, native_webview) else {
            return;
        };
        if crate::webview::platform_console_delivery(
            webview.effective_options().profile,
            crate::webview::PlatformConsoleBackend::Apple,
        ) != crate::webview::PlatformConsoleDelivery::DirectDelegate
        {
            return;
        }

        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&message) {
            if let (Some(level), Some(console_message)) = (
                json.get("level").and_then(|v| v.as_str()),
                json.get("message").and_then(|v| v.as_str()),
            ) {
                let log_level = match level {
                    "error" => LogLevel::Error,
                    "warn" => LogLevel::Warn,
                    "info" => LogLevel::Info,
                    "debug" => LogLevel::Debug,
                    _ => LogLevel::Info,
                };

                if let Some(delegate) = webview.get_delegate() {
                    delegate.log(log_level, console_message);
                }
            } else {
                log::error!("Failed to parse direct console message fields");
            }
        } else {
            log::error!("Failed to parse direct console message JSON");
        }
    }

    fn handle_document_restored(&self, message: String, frame: WebMessageFrame) {
        if !is_apple_bfcache_restore(&message, frame) {
            return;
        }
        let ivars = self.ivars();
        let webtag = WebTag::new(&ivars.appid, &ivars.path, ivars.session_id);
        let native_webview = ivars.native_webview as *mut AnyObject;
        let Some(webview) = find_webview_for_native(&webtag, native_webview) else {
            return;
        };
        invalidate_restored_document(&webtag, webview.native_view_id());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_write_needed_skips_unchanged_config_unless_forced() {
        let a = ProxyConfig::new("127.0.0.1", 7890).unwrap();
        let b = ProxyConfig::new("127.0.0.1", 7891).unwrap();

        // Never written: always write, including an explicit clear.
        assert!(proxy_write_needed(None, Some(&a), false));
        assert!(proxy_write_needed(None, None, false));
        // Unchanged: skip, so new tabs do not interrupt existing ones.
        assert!(!proxy_write_needed(Some(&Some(a.clone())), Some(&a), false));
        assert!(!proxy_write_needed(Some(&None), None, false));
        // Changed endpoint or proxy <-> direct: write.
        assert!(proxy_write_needed(Some(&Some(a.clone())), Some(&b), false));
        assert!(proxy_write_needed(Some(&Some(a.clone())), None, false));
        assert!(proxy_write_needed(Some(&None), Some(&a), false));
        // Forced re-apply rewrites the same endpoint.
        assert!(proxy_write_needed(Some(&Some(a.clone())), Some(&a), true));
    }

    #[test]
    fn apple_raw_string_cap_counts_utf8_bytes_before_copying() {
        let exact = NSString::from_str(&"é".repeat(crate::webview::MAX_WEB_MESSAGE_BYTES / 2));
        assert_eq!(exact.len(), crate::webview::MAX_WEB_MESSAGE_BYTES);
        assert!(crate::webview::web_message_bytes_within_limit(exact.len()));

        let oversized = NSString::from_str(&format!("{}x", exact));
        assert_eq!(oversized.len(), crate::webview::MAX_WEB_MESSAGE_BYTES + 1);
        assert!(!crate::webview::web_message_bytes_within_limit(
            oversized.len()
        ));
    }

    #[test]
    fn a_load_that_became_a_download_did_not_fail() {
        let ended = |domain: &str, code: isize| {
            let error: Retained<NSError> = unsafe {
                msg_send![
                    objc2::class!(NSError),
                    errorWithDomain: &*NSString::from_str(domain),
                    code: code,
                    userInfo: std::ptr::null_mut::<AnyObject>()
                ]
            };
            let error = &*error as *const NSError as *mut NSError;
            matches!(
                unsafe { ns_error_to_navigation_failure(error) },
                AppleNavigationFailure::Cancelled
            )
        };
        assert!(ended("WebKitErrorDomain", 102));
        assert!(ended("NSURLErrorDomain", -999));
        assert!(!ended("NSPOSIXErrorDomain", 102));
        assert!(!ended("NSURLErrorDomain", -1004));
    }

    #[test]
    fn apple_native_callback_identity_rejects_a_reused_tag() {
        let retired = NativeWebViewId::new(1);
        let replacement = NativeWebViewId::new(2);

        assert!(!native_callback_identity_matches(retired, replacement));
        assert!(native_callback_identity_matches(replacement, replacement));
    }

    #[test]
    fn apple_navigation_type_preserves_user_initiated_actions() {
        assert!(navigation_type_has_user_gesture(
            WKNavigationType::LinkActivated
        ));
        assert!(navigation_type_has_user_gesture(
            WKNavigationType::FormSubmitted
        ));
        assert!(navigation_type_has_user_gesture(
            WKNavigationType::FormResubmitted
        ));
        assert!(!navigation_type_has_user_gesture(WKNavigationType::Other));
        assert!(!navigation_type_has_user_gesture(WKNavigationType::Reload));
    }

    define_class!(
        /// Passes every message on, as WebKit's challenge and its protection space do.
        #[unsafe(super(NSObject))]
        #[name = "LingXiaTestStandIn"]
        #[ivars = Retained<AnyObject>]
        struct StandIn;

        impl StandIn {
            #[unsafe(method(forwardingTargetForSelector:))]
            fn target(&self, _selector: Sel) -> *mut AnyObject {
                Retained::as_ptr(self.ivars()).cast_mut()
            }
        }
    );

    impl StandIn {
        fn of(object: Retained<AnyObject>) -> Retained<AnyObject> {
            use objc2::AnyThread;
            let this = Self::alloc().set_ivars(object);
            let this: Retained<Self> = unsafe { msg_send![super(this), init] };
            unsafe { Retained::cast_unchecked(this) }
        }
    }

    #[test]
    fn a_certificate_or_a_proxy_is_no_question_for_a_login() {
        use objc2::{AnyThread, rc::Allocated};
        use objc2_foundation::{
            NSURLAuthenticationMethodServerTrust, NSURLCredential, NSURLProtectionSpace,
        };
        let asking = |method: &NSString, proxy: bool| unsafe {
            let host = NSString::from_str("intranet.example");
            let kind = NSString::from_str("https");
            let space: Retained<NSURLProtectionSpace> = if proxy {
                msg_send![NSURLProtectionSpace::alloc(), initWithProxyHost: &*host, port: 443isize,
                    type: &*kind, realm: None::<&NSString>, authenticationMethod: method]
            } else {
                msg_send![NSURLProtectionSpace::alloc(), initWithHost: &*host, port: 8443isize,
                    protocol: &*kind, realm: None::<&NSString>, authenticationMethod: method]
            };
            let challenge: Allocated<AnyObject> =
                msg_send![class!(NSURLAuthenticationChallenge), alloc];
            let challenge: Retained<AnyObject> = msg_send![
                challenge,
                initWithProtectionSpace: &*space,
                proposedCredential: None::<&NSURLCredential>,
                previousFailureCount: 0isize,
                failureResponse: None::<&AnyObject>,
                error: None::<&NSError>,
                sender: &*NSObject::new()
            ];
            login_asked(&StandIn::of(challenge), "https://intranet.example/")
                .map(|question| (question.title, question.message))
        };
        unsafe {
            assert_eq!(
                asking(NSURLAuthenticationMethodHTTPBasic, false),
                Some((
                    "https://intranet.example:8443".to_string(),
                    "lx_browser_ask_login".to_string()
                ))
            );
            assert_eq!(asking(NSURLAuthenticationMethodHTTPBasic, true), None);
            assert_eq!(asking(NSURLAuthenticationMethodServerTrust, false), None);
        }
    }

    #[test]
    fn only_the_person_going_back_ends_the_mute() {
        use crate::js_dialog::DialogGate;
        use std::time::Instant;
        let (muted, other) = ("https://muted.test/", "https://other.test/");
        let now = Instant::now();
        let shows_after = |shown: &str, committed: &str, target: &str| {
            let mut gate = DialogGate::default();
            gate.goes_to(committed, now);
            while gate.admit(now) {
                gate.closed(now);
            }
            gate.goes_to(shown, now);
            let step = WKNavigationType::BackForward;
            if let Some(left) =
                site_left_by_the_host(step, true, Some(shown), Some(committed), target)
            {
                gate.goes_to(left, now);
                gate.person_acted(now);
            }
            gate.goes_to(target, now);
            // A later move by the page itself.
            let there = gate.admit(now);
            gate.goes_to("https://third.test/", now);
            (there, gate.admit(now))
        };
        assert_eq!(shows_after(other, muted, other), (true, true), "Back");
        assert_eq!(
            shows_after(muted, muted, other),
            (false, false),
            "history.back()"
        );
        let trick = "https://muted.test/pushed";
        assert_eq!(
            shows_after(trick, muted, trick),
            (false, false),
            "pushState, then history.go()"
        );
        let (step, shown) = (WKNavigationType::BackForward, Some(other));
        assert_eq!(
            site_left_by_the_host(step, false, shown, Some(muted), other),
            None
        );
        let load = WKNavigationType::Other;
        assert_eq!(
            site_left_by_the_host(load, true, shown, Some(muted), other),
            None
        );
    }

    #[test]
    fn a_failed_load_keeps_the_address_that_failed() {
        let url = NSURL::URLWithString(&NSString::from_str("https://dead.example/a?b")).unwrap();
        let error: Retained<NSError> = unsafe {
            let info: Retained<AnyObject> = msg_send![
                class!(NSDictionary),
                dictionaryWithObject: &*url,
                forKey: &*NSString::from_str("NSErrorFailingURLKey")
            ];
            msg_send![
                class!(NSError),
                errorWithDomain: &*NSString::from_str("NSURLErrorDomain"),
                code: -1004isize,
                userInfo: &*info
            ]
        };
        let failure =
            unsafe { ns_error_to_navigation_failure(Retained::as_ptr(&error).cast_mut()) };
        let AppleNavigationFailure::Error(error) = failure else {
            panic!("a dead address is no cancellation");
        };
        assert_eq!(
            error.failing_url.as_deref(),
            Some("https://dead.example/a?b")
        );
    }

    #[test]
    fn a_reload_sends_no_form() {
        let paid = "https://shop.example.com/pay#done";
        let resubmits = WKNavigationType::FormResubmitted;
        assert_eq!(
            address_instead_of_form(resubmits, true, true, Some(paid), paid),
            Some("https://shop.example.com/pay")
        );
        let next = "https://shop.example.com/next";
        for (navigation_type, sends_form, is_main_frame, shown) in [
            (WKNavigationType::FormSubmitted, true, true, paid),
            (WKNavigationType::BackForward, true, true, paid),
            (WKNavigationType::Reload, false, true, paid),
            (resubmits, true, false, paid),
            (resubmits, true, true, next),
        ] {
            assert_eq!(
                address_instead_of_form(
                    navigation_type,
                    sends_form,
                    is_main_frame,
                    Some(shown),
                    paid
                ),
                None
            );
        }
    }

    #[test]
    fn apple_script_message_frame_is_preserved_without_binding_a_document() {
        assert_eq!(apple_message_frame(true), WebMessageFrame::TopLevel);
        assert_eq!(apple_message_frame(false), WebMessageFrame::Subframe);
    }

    #[test]
    fn navigation_keys_follow_object_lifetimes_not_addresses() {
        let mut keys = std::collections::HashSet::new();
        for _ in 0..1024 {
            // NSObject exercises the same associated-object lifetime as
            // WKNavigation, without constructing a WebView on the UI thread.
            let navigation = NSObject::new();
            let key = apple_navigation_object_key(&navigation);
            assert_ne!(key, 0);
            assert_eq!(apple_navigation_object_key(&navigation), key);
            assert!(
                keys.insert(key),
                "a new object reused retired navigation evidence"
            );
        }
    }

    #[test]
    fn document_bound_post_quotes_message_as_data() {
        let message = r#"{"kind":"event","text":"'\\n"}"#;
        let script = document_message_script(message);
        assert!(script.contains("window.__LingXiaRecvMessage"));
        assert!(script.contains(&format!("fn({})", serde_json::to_string(message).unwrap())));
        assert!(!script.contains("fn({\"kind\""));
    }

    #[test]
    fn apple_renderer_termination_clears_the_committed_generation() {
        let webtag = WebTag::new("com.example.browser", "/tabs/crash", Some(7));
        let native_view_id = NativeWebViewId::new(9_301);
        normalizer::begin(&webtag, native_view_id);
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::NavigationStarted {
                key: Some(71),
                url: "lx://app/pages/home/index.html".into(),
            },
        );
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::DocumentCommitted { key: Some(71) },
        );
        assert!(matches!(
            normalizer::current_document_binding(native_view_id),
            crate::DocumentBinding::Bound(_)
        ));

        invalidate_terminated_content_process(&webtag, native_view_id);

        assert_eq!(
            normalizer::current_document_binding(native_view_id),
            crate::DocumentBinding::Unbound
        );
        normalizer::destroy(&webtag);
    }

    #[test]
    fn apple_bfcache_restore_without_navigation_callbacks_revokes_once() {
        assert!(is_apple_bfcache_restore(
            "bfcache-restored",
            WebMessageFrame::TopLevel
        ));
        assert!(!is_apple_bfcache_restore(
            "bfcache-restored",
            WebMessageFrame::Subframe
        ));

        let webtag = WebTag::new("com.example.browser", "/tabs/history", Some(8));
        let native_view_id = NativeWebViewId::new(9_302);
        normalizer::begin(&webtag, native_view_id);
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::NavigationStarted {
                key: Some(72),
                url: "lx://app/pages/home/index.html".into(),
            },
        );
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::DocumentCommitted { key: Some(72) },
        );
        let crate::DocumentBinding::Bound(generation) =
            normalizer::current_document_binding(native_view_id)
        else {
            panic!("test document must commit")
        };

        // No new start/commit is submitted: this models same-URL BFCache.
        assert!(invalidate_restored_document(&webtag, native_view_id));
        assert!(!invalidate_restored_document(&webtag, native_view_id));
        let mut stale_outbound_ran = false;
        assert!(!normalizer::with_current_document_binding(
            native_view_id,
            generation,
            &mut || stale_outbound_ran = true,
        ));
        assert!(!stale_outbound_ran);
        normalizer::destroy(&webtag);
    }
}
