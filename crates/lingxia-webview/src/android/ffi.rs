use crate::events::normalizer::{self, NativeNavigationResult, NativeSignal};
use crate::js_dialog::{dialog_title, login_server_among};
use crate::traits::{
    FileChooserRequest, FileChooserResponse, LoadError, LoadErrorKind, NavigationPolicy,
    NewWindowPolicy, WebMessageFrame, WebMessageSource, WebMessageTransport,
};
use crate::webview::{
    WebTag, WebViewCreateStage, find_webview_by_native_view_id, person_acted,
    register_android_webview_if_current,
};
use crate::{
    ContextualSchemeRequest, DownloadRequest, LogLevel, NativeWebViewId, SchemeRequestFrame,
    WebResourceBody, WebResourceResponse, WebViewError,
};
use http::header::{HeaderMap, HeaderName, HeaderValue};
use http::{Method, Request};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, EnvUnowned, errors::ThrowRuntimeExAndDefault, jni_sig, jni_str};
use std::fs;
use std::sync::Arc;

// Import from webview.rs
use crate::android::webview::{WebViewInner, complete_pending_eval_request};

fn native_view_id_from_jni(native_view_id: jlong, callback: &str) -> Option<NativeWebViewId> {
    (native_view_id > 0)
        .then(|| NativeWebViewId::new(native_view_id as u64))
        .or_else(|| {
            log::warn!("Dropping Android {callback} callback without a native-view identity");
            None
        })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_handlePostMessage(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    transport: jint,
    load_token: jlong,
    document_generation: jlong,
    source_url: JString,
    message: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let message: String = message.try_to_string(env)?;
        let source_url: String = source_url.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };

        let Some(native_view_id) =
            (native_view_id > 0).then(|| NativeWebViewId::new(native_view_id as u64))
        else {
            log::warn!("Dropping Android WebView message without a native-view identity");
            return Ok(0);
        };
        let transport = match transport {
            1 => WebMessageTransport::AndroidMessagePort,
            2 => WebMessageTransport::AndroidJavascriptInterface,
            unexpected => {
                log::warn!(
                    "Dropping Android WebView message with unknown transport {}",
                    unexpected
                );
                return Ok(0);
            }
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            let source =
                WebMessageSource::diagnostic_url((!source_url.is_empty()).then_some(source_url));
            match transport {
                WebMessageTransport::AndroidMessagePort
                    if load_token > 0 && document_generation > 0 =>
                {
                    webview.enqueue_document_web_message(
                        message,
                        crate::DocumentGeneration::new(document_generation as u64),
                        transport,
                        source,
                    );
                }
                WebMessageTransport::AndroidJavascriptInterface => {
                    webview.enqueue_web_message(
                        message,
                        WebMessageFrame::Unproven,
                        transport,
                        source,
                    );
                }
                _ => {
                    log::debug!("Dropping Android MessagePort frame without a document binding");
                }
            }
        } else {
            log::debug!(
                "Dropping stale Android WebView message for {} (native view {:?})",
                webtag.as_str(),
                native_view_id
            );
        }
        Ok(0)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_reportWebMessageRejected(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "ingress rejection")
        else {
            return Ok(0);
        };
        let session_id = (session_id > 0).then_some(session_id as u64);
        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            webview.reject_oversized_web_message();
        }
        Ok(0)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_dispatchDocumentMessage(
    mut env: EnvUnowned,
    this: JObject,
    request_id: jlong,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let Some(pending) = super::webview::take_pending_document_message(request_id as u64) else {
            return Ok(false);
        };
        let mut posted = false;
        let mut with_document = || {
            let mut with_session = || {
                let Ok(message) = env.new_string(&pending.message) else {
                    return;
                };
                let Ok(result) = env.call_method(
                    &this,
                    jni_str!("postDocumentMessageNow"),
                    jni_sig!("(JLjava/lang/String;)Z"),
                    &[(pending.generation.get() as i64).into(), (&message).into()],
                ) else {
                    return;
                };
                posted = result.z().unwrap_or(false);
            };
            let _ = pending.gate.with_active(&mut with_session);
        };
        let _ = normalizer::with_current_document_binding(
            pending.native_view_id,
            pending.generation,
            &mut with_document,
        );
        Ok(posted)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Java-sampled observable WebView state (URL/title/back-forward), pushed on
/// visited-history, title, and page-finished callbacks. Empty strings mean
/// "no sample" and are skipped.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onWebViewStateChanged(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    url: JString,
    title: JString,
    can_go_back: jboolean,
    can_go_forward: jboolean,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let url: String = url.try_to_string(env)?;
        let title: String = title.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "state") else {
            return Ok(0);
        };

        let webtag = WebTag::new(&appid, &path, session_id);
        if !url.is_empty() {
            normalizer::submit(
                &webtag,
                native_view_id,
                NativeSignal::LocationChanged { url },
            );
        }
        if !title.is_empty() {
            normalizer::submit(
                &webtag,
                native_view_id,
                NativeSignal::TitleChanged { title: Some(title) },
            );
        }
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::BackForwardChanged {
                can_go_back,
                can_go_forward,
            },
        );
        Ok(0)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// PNG favicon reported by `WebChromeClient.onReceivedIcon`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onFaviconChanged(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    png_bytes: JByteArray,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let png_bytes = env.convert_byte_array(&png_bytes)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "favicon") else {
            return Ok(0);
        };

        let webtag = WebTag::new(&appid, &path, session_id);
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::FaviconChanged {
                png_bytes: Some(png_bytes),
            },
        );
        Ok(0)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onPageStarted(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    load_token: jlong,
    url: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let url: String = url.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "page-started") else {
            return Ok(0);
        };
        if load_token <= 0 {
            log::warn!("Dropping Android page-started callback without a load token");
            return Ok(0);
        }

        let webtag = WebTag::new(&appid, &path, session_id);
        let url = if url.is_empty() {
            "about:blank".to_string()
        } else {
            url
        };
        if find_webview_by_native_view_id(&webtag, native_view_id).is_none() {
            return Ok(0);
        }
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::NavigationStarted {
                key: Some(load_token as u64),
                url,
            },
        );
        Ok(0)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `onPageCommitVisible`: commit evidence — the displayed document was replaced.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onPageCommitVisible(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    load_token: jlong,
) -> jlong {
    env.with_env(|env| -> Result<jlong, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "page-commit-visible")
        else {
            return Ok(0);
        };
        if load_token <= 0 {
            log::warn!("Dropping Android page-commit callback without a load token");
            return Ok(0);
        }
        let webtag = WebTag::new(&appid, &path, session_id);
        Ok(
            normalizer::submit_document_commit(&webtag, native_view_id, load_token as u64)
                .map(|generation| generation.get() as jlong)
                .unwrap_or_default(),
        )
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onRendererProcessGone(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "renderer-process-gone")
        else {
            return Ok(());
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        let delegate = find_webview_by_native_view_id(&webtag, native_view_id)
            .and_then(|webview| webview.get_delegate());
        normalizer::submit(&webtag, native_view_id, NativeSignal::Destroyed);
        if let Some(delegate) = delegate {
            delegate.on_web_content_process_terminated(native_view_id);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onPersonActed(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    by_engine: jboolean,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        if let Some(native_view_id) = native_view_id_from_jni(native_view_id, "person-acted") {
            let webtag = WebTag::new(&appid, &path, session_id);
            person_acted(&webtag, native_view_id, by_engine);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onPersonGoes(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        if let Some(native_view_id) = native_view_id_from_jni(native_view_id, "person-goes") {
            let webtag = WebTag::new(&appid, &path, session_id);
            if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
                webview.person_goes();
            }
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onPageFinished(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    load_token: jlong,
    url: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let url: String = url.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "page-finished") else {
            return Ok(0);
        };

        let webtag = WebTag::new(&appid, &path, session_id);
        let final_url = if url.is_empty() {
            "about:blank".to_string()
        } else {
            url
        };
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::NavigationFinished {
                key: (load_token > 0).then_some(load_token as u64),
                result: NativeNavigationResult::Succeeded { final_url },
            },
        );
        Ok(0)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onEvaluateJavascriptResult(
    mut env: EnvUnowned,
    _this: JObject,
    request_id: jlong,
    token: JString,
    value: JString,
    error: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let request_id = request_id as u64;
        let token: String = token.try_to_string(env)?;
        let value: String = value.try_to_string(env)?;
        let error: String = error.try_to_string(env)?;
        if error.trim().is_empty() {
            complete_pending_eval_request(request_id, &token, Ok(value));
        } else {
            complete_pending_eval_request(request_id, &token, Err(error));
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onScreenshotResult(
    mut env: EnvUnowned,
    _this: JObject,
    request_id: jlong,
    png_bytes: JByteArray,
    error: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let request_id = request_id as u64;
        let error: String = error.try_to_string(env)?;
        if !error.trim().is_empty() {
            super::webview::complete_pending_screenshot_request(request_id, Err(error));
            return Ok(());
        }
        let bytes = env.convert_byte_array(&png_bytes)?;
        super::webview::complete_pending_screenshot_request(request_id, Ok(bytes));
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Whether the native failure is a cancellation — control flow that must
/// terminate as a cancelled navigation, never as an application-visible
/// load error.
fn android_error_is_cancellation(description: &str) -> bool {
    let desc = description.trim().to_ascii_lowercase();
    desc.contains("cancel") || desc.contains("aborted")
}

fn android_load_error_kind(error_code: i32, description: &str) -> LoadErrorKind {
    match error_code {
        -2 => LoadErrorKind::Dns,
        -6 | -7 | -3 | -4 | -5 | -9 | -15 => LoadErrorKind::Network,
        -8 => LoadErrorKind::Timeout,
        -11 | -16 => LoadErrorKind::Security,
        -10 | -12 => LoadErrorKind::InvalidUrl,
        -14 => LoadErrorKind::NotFound,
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
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onLoadingEnded(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        if let Some(native_view_id) = native_view_id_from_jni(native_view_id, "loading-ended") {
            normalizer::submit(
                &WebTag::new(&appid, &path, session_id),
                native_view_id,
                NativeSignal::LoadingEnded,
            );
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onLoadError(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    load_token: jlong,
    url: JString,
    error_code: jint,
    description: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "load-error") else {
            return Ok(());
        };
        let url: String = url.try_to_string(env)?;
        let description: String = description.try_to_string(env)?;

        let webtag = WebTag::new(&appid, &path, session_id);
        let result = if android_error_is_cancellation(&description) {
            log::debug!(
                "Cancelled navigation webtag={} error={}",
                webtag,
                description
            );
            NativeNavigationResult::Cancelled(None)
        } else {
            NativeNavigationResult::Failed(LoadError {
                failing_url: if url.is_empty() { None } else { Some(url) },
                kind: android_load_error_kind(error_code, &description),
                description,
            })
        };
        normalizer::submit(
            &webtag,
            native_view_id,
            NativeSignal::NavigationFinished {
                key: (load_token > 0).then_some(load_token as u64),
                result,
            },
        );
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onDownloadRequested(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    url: JString,
    user_agent: JString,
    content_disposition: JString,
    mime_type: JString,
    content_length: jlong,
    cookie: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let url: String = url.try_to_string(env)?;
        let user_agent: String = user_agent.try_to_string(env)?;
        let content_disposition: String = content_disposition.try_to_string(env)?;
        let mime_type: String = mime_type.try_to_string(env)?;
        let cookie: String = cookie.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "download") else {
            return Ok(());
        };
        let webtag = WebTag::new(&appid, &path, session_id);

        let request = DownloadRequest {
            url,
            user_agent: if user_agent.trim().is_empty() {
                None
            } else {
                Some(user_agent)
            },
            content_disposition: if content_disposition.trim().is_empty() {
                None
            } else {
                Some(content_disposition)
            },
            mime_type: if mime_type.trim().is_empty() {
                None
            } else {
                Some(mime_type)
            },
            content_length: if content_length >= 0 {
                Some(content_length as u64)
            } else {
                None
            },
            suggested_filename: None,
            source_page_url: None,
            cookie: if cookie.trim().is_empty() {
                None
            } else {
                Some(cookie)
            },
        };

        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            webview.handle_download(request);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

fn complete_android_file_chooser(
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    request_id: u64,
    response: FileChooserResponse,
) {
    let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) else {
        return;
    };

    let java_webview = webview.get_java_webview();
    let _ = crate::android::with_env(move |env| {
        let selected_paths = match response {
            FileChooserResponse::Cancel => JObject::null(),
            FileChooserResponse::Error(message) => {
                log::warn!("Android file chooser failed: {}", message);
                JObject::null()
            }
            FileChooserResponse::Files(files) => {
                let string_class = env.find_class(jni_str!("java/lang/String"))?;
                let array =
                    env.new_object_array(files.len() as i32, string_class, JObject::null())?;
                for (index, file) in files.into_iter().enumerate() {
                    let raw = match (file.uri, file.path) {
                        (Some(uri), _) => uri,
                        (None, Some(path)) => {
                            if path.contains("://") {
                                path
                            } else {
                                format!("file://{path}")
                            }
                        }
                        (None, None) => String::new(),
                    };
                    let java_path = env.new_string(raw)?;
                    array.set_element(env, index, java_path)?;
                }
                JObject::from(array)
            }
        };

        let request_id = request_id as i64;
        let _ = env.call_method(
            java_webview.as_obj(),
            jni_str!("completeFileChooserRequest"),
            jni_sig!("(J[Ljava/lang/String;)V"),
            &[JValue::Long(request_id), JValue::Object(&selected_paths)],
        )?;
        Ok::<(), jni::errors::Error>(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onFileChooserRequested(
    mut env: EnvUnowned,
    this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    request_id: jlong,
    source_url: JString,
    accept_types: JObjectArray,
    allow_multiple: jboolean,
    allow_directories: jboolean,
    capture: jboolean,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let source_url: String = source_url.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        let native_view_id = native_view_id_from_jni(native_view_id, "file chooser");

        let mut accepted = Vec::new();
        let len = accept_types.len(env)?;
        for index in 0..len {
            let value = accept_types.get_element(env, index)?;
            if value.is_null() {
                continue;
            }
            let value = unsafe { JString::from_raw(env, value.into_raw()) };
            let parsed: String = value.try_to_string(env)?;
            if !parsed.trim().is_empty() {
                accepted.push(parsed);
            }
        }

        let request = FileChooserRequest {
            accept_types: accepted,
            allow_multiple,
            allow_directories,
            capture,
            source_page_url: (!source_url.trim().is_empty()).then_some(source_url),
        };

        if let Some(native_view_id) = native_view_id
            && let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id)
        {
            let webtag_for_callback = webtag.clone();
            let handled = webview.handle_file_chooser(request, move |response| {
                complete_android_file_chooser(
                    webtag_for_callback.clone(),
                    native_view_id,
                    request_id as u64,
                    response,
                );
            });
            if !handled {
                complete_android_file_chooser(
                    webtag,
                    native_view_id,
                    request_id as u64,
                    FileChooserResponse::Cancel,
                );
            }
        } else {
            let selected_paths = JObject::null();
            let _ = env.call_method(
                &this,
                jni_str!("completeFileChooserRequest"),
                jni_sig!("(J[Ljava/lang/String;)V"),
                &[JValue::Long(request_id), JValue::Object(&selected_paths)],
            )?;
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_handleRequest<'a>(
    mut env: EnvUnowned<'a>,
    _this: JObject<'a>,
    appid: JString<'a>,
    path: JString<'a>,
    session_id: jlong,
    native_view_id: jlong,
    url: JString<'a>,
    method: JString<'a>,
    headers_array: jni::sys::jobjectArray,
    is_main_frame: jboolean,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject<'a>, jni::errors::Error> {
        // Convert Java strings to Rust strings
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let url_str: String = url.try_to_string(env)?;
        let method_str: String = method.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "scheme request") else {
            return Ok(JObject::null());
        };

        // Parse headers from array: [key1, value1, key2, value2, ...]
        let mut http_headers = HeaderMap::new();

        if !headers_array.is_null() {
            // Convert raw pointer to JObjectArray
            let headers_array = unsafe { JObjectArray::<JString>::from_raw(env, headers_array) };

            match headers_array.len(env) {
                Ok(array_len) => {
                    // Process pairs of key-value
                    for i in (0..array_len).step_by(2) {
                        if i + 1 < array_len {
                            // Get key and value from array
                            if let (Ok(key_obj), Ok(value_obj)) = (
                                headers_array.get_element(env, i),
                                headers_array.get_element(env, i + 1),
                            ) {
                                let key_jstring = key_obj;
                                let value_jstring = value_obj;

                                if let (Ok(key_str), Ok(value_str)) = (
                                    key_jstring.try_to_string(env),
                                    value_jstring.try_to_string(env),
                                ) && let (Ok(name), Ok(val)) = (
                                    HeaderName::from_bytes(key_str.as_bytes()),
                                    HeaderValue::from_str(&value_str),
                                ) {
                                    http_headers.insert(name, val);
                                }
                            }
                        }
                    }
                }
                Err(_) => {
                    // If we can't get array length, continue with empty headers
                }
            }
        }

        // Parse HTTP method with fallback to GET
        let http_method = method_str.parse::<Method>().unwrap_or(Method::GET);

        // Build request with proper error handling
        let request = match Request::builder()
            .method(http_method)
            .uri(url_str)
            .body(Vec::new())
        {
            Ok(mut req) => {
                *req.headers_mut() = http_headers;
                req
            }
            Err(_) => return Ok(JObject::null()),
        };

        // Dispatch to closure-based scheme handler
        let webtag = WebTag::new(&appid, &path, session_id);
        let scheme = request.uri().scheme_str().unwrap_or("").to_string();
        let response =
            if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
                let frame = if is_main_frame {
                    SchemeRequestFrame::TopLevelDocument
                } else {
                    SchemeRequestFrame::Subresource
                };
                webview.handle_contextual_scheme_request(
                    &scheme,
                    ContextualSchemeRequest::new(request, webview.native_view_id(), frame),
                )
            } else {
                None
            };
        if let Some(response) = response {
            Ok(create_java_response(env, response)?)
        } else {
            Ok(JObject::null())
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

fn create_java_response<'a>(
    env: &mut Env<'a>,
    response: WebResourceResponse,
) -> jni::errors::Result<JObject<'a>> {
    // Try to find the WebResourceResponseData inner class with package
    let response_class = env.find_class(jni_str!(
        "com/lingxia/webview/LingXiaWebView$WebResourceResponseData"
    ))?;

    let (parts, body) = response.into_parts();

    // Extract response components
    let status = parts.status.as_u16() as i32;
    let reason = parts.status.canonical_reason().unwrap_or("Unknown");
    let headers = &parts.headers;

    // Get content type and parse it
    let (mime_type, encoding) = headers
        .get(http::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .map(|content_type| {
            let parts: Vec<&str> = content_type.split(';').map(str::trim).collect();
            let mime = parts[0];
            let enc = parts
                .iter()
                .find(|p| p.starts_with("charset="))
                .map(|p| p.trim_start_matches("charset="))
                .unwrap_or("UTF-8");
            (mime, enc)
        })
        .unwrap_or(("application/octet-stream", "UTF-8"));

    // Create HashMap for headers
    let map = env.new_object(jni_str!("java/util/HashMap"), jni_sig!("()V"), &[])?;

    // Convert headers to Java HashMap
    for (key, value) in headers.iter() {
        if let Ok(v) = value.to_str() {
            let key_str = env.new_string(key.as_str())?;
            let value_str = env.new_string(v)?;

            let _ = env.call_method(
                &map,
                jni_str!("put"),
                jni_sig!("(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"),
                &[(&key_str).into(), (&value_str).into()],
            );
        }
    }

    // Create Java strings and byte array
    let mime_type_str = env.new_string(mime_type)?;
    let encoding_str = env.new_string(encoding)?;
    let reason_str = env.new_string(reason)?;

    // Prepare file path, pipe fd, or bytes
    let (file_path_str, pipe_fd_jint, data_array, content_length): (JString, jint, JObject, i64) =
        match body {
            WebResourceBody::Path(path) => {
                let file_path_str = env.new_string(path.to_string_lossy())?;
                let content_length = headers
                    .get(http::header::CONTENT_LENGTH)
                    .and_then(|h| h.to_str().ok())
                    .and_then(|v| v.parse::<i64>().ok())
                    .or_else(|| fs::metadata(&path).ok().map(|meta| meta.len() as i64))
                    .unwrap_or(-1);
                (file_path_str, 0, JObject::null(), content_length)
            }
            WebResourceBody::FileRange { path, offset, len } => {
                use std::io::{Read as _, Seek as _, SeekFrom};
                use std::os::fd::IntoRawFd as _;
                let empty_path = env.new_string("")?;
                let opened = fs::File::open(&path).and_then(|mut file| {
                    file.seek(SeekFrom::Start(offset))?;
                    Ok(file)
                });
                match opened {
                    // Java reads an fd from its current position to EOF, which is
                    // exactly an open-ended range; a bounded one goes as bytes.
                    Ok(file) if file.metadata().map(|m| m.len()).ok() == Some(offset + len) => (
                        empty_path,
                        file.into_raw_fd() as jint,
                        JObject::null(),
                        len as i64,
                    ),
                    Ok(file) => {
                        let mut data = Vec::with_capacity(len as usize);
                        let _ = file.take(len).read_to_end(&mut data);
                        let data_array: JByteArray = env.byte_array_from_slice(&data)?;
                        (empty_path, 0, JObject::from(data_array), data.len() as i64)
                    }
                    Err(e) => {
                        log::error!(
                            "Failed to open ranged response file {}: {e}",
                            path.display()
                        );
                        let data_array: JByteArray = env.byte_array_from_slice(&[])?;
                        (empty_path, 0, JObject::from(data_array), 0)
                    }
                }
            }
            WebResourceBody::Pipe(reader) => {
                let empty_path = env.new_string("")?;
                let fd = reader.into_raw_fd();
                (empty_path, fd as jint, JObject::null(), -1i64)
            }
            WebResourceBody::Bytes(data) => {
                let empty_path = env.new_string("")?;
                let data_array: JByteArray = env.byte_array_from_slice(&data)?;
                (empty_path, 0, JObject::from(data_array), data.len() as i64)
            }
        };

    // Create the WebResourceResponseData object
    env.new_object(
        response_class,
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;ILjava/lang/String;Ljava/util/Map;Ljava/lang/String;I[BJ)V"),
        &[
            (&mime_type_str).into(),
            (&encoding_str).into(),
            status.into(),
            (&reason_str).into(),
            (&map).into(),
            (&file_path_str).into(),
            pipe_fd_jint.into(),
            (&data_array).into(),
            content_length.into(),
        ],
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_handleNavigationPolicy(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    url: JString,
    has_user_gesture: jboolean,
    is_main_frame: jboolean,
    sends_form: jboolean,
) -> bool {
    env.with_env(|env| -> Result<bool, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let url: String = url.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "navigation policy")
        else {
            return Ok(true);
        };

        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            let web_frame =
                !is_main_frame && (url.starts_with("http://") || url.starts_with("https://"));
            if web_frame && !webview.effective_options().rules().judges_frames {
                return Ok(false);
            }
            let request = crate::NavigationRequest::new(url, has_user_gesture, is_main_frame)
                .sending_form(sends_form);
            return Ok(matches!(
                webview.handle_navigation(&request),
                NavigationPolicy::Cancel
            ));
        }

        // The view is gone to the runtime; what its document still asks for loads nowhere.
        Ok(true)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_handleNewWindowPolicy(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    url: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let url: String = url.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "new-window policy")
        else {
            return Ok(0);
        };

        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            return Ok(match webview.handle_new_window(&url) {
                NewWindowPolicy::LoadInSelf => 1,
                NewWindowPolicy::Cancel => 0,
            });
        }

        Ok(0)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The title of a JavaScript dialog that may show, or null to answer it as Cancel, unseen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_admitJsDialog<'a>(
    mut env: EnvUnowned<'a>,
    _this: JObject<'a>,
    appid: JString<'a>,
    path: JString<'a>,
    session_id: jlong,
    native_view_id: jlong,
    frame_url: JString<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject<'a>, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let frame_url: String = frame_url.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "dialog") else {
            return Ok(JObject::null());
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        let admitted = find_webview_by_native_view_id(&webtag, native_view_id)
            .is_some_and(|webview| webview.admit_js_dialog());
        if !admitted {
            return Ok(JObject::null());
        }
        Ok(env.new_string(dialog_title(&frame_url))?.into())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// What the person answered to `question` about `origin`: -1 nothing that holds, 0 no, 1 yes.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_siteAnswer(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    origin: JString,
    question: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let origin: String = origin.try_to_string(env)?;
        let question: String = question.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let webtag = WebTag::new(&appid, &path, session_id);
        let answer = native_view_id_from_jni(native_view_id, "site answer")
            .and_then(|id| find_webview_by_native_view_id(&webtag, id))
            .and_then(|webview| webview.site_answer(&origin, &question));
        Ok(answer.map_or(-1, jint::from))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_keepSiteAnswer(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    origin: JString,
    question: JString,
    yes: jboolean,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let origin: String = origin.try_to_string(env)?;
        let question: String = question.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = native_view_id_from_jni(native_view_id, "site answer")
            .and_then(|id| find_webview_by_native_view_id(&webtag, id))
        {
            webview.keep_site_answer(&origin, &question, yes);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The server that asks for a user name and a password, as JSON.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_loginServer<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    host: JString<'a>,
    page: JString<'a>,
    loading: jboolean,
    servers: JObjectArray<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString<'a>, jni::errors::Error> {
        let host: String = host.try_to_string(env)?;
        let page: String = page.try_to_string(env)?;
        let mut requested = Vec::new();
        for index in 0..servers.len(env)? {
            let server = servers.get_element(env, index)?;
            let server = unsafe { JString::from_raw(env, server.into_raw()) };
            requested.push(server.try_to_string(env)?);
        }
        let server = login_server_among(&host, &page, loading, &requested);
        env.new_string(
            serde_json::json!({
                "name": server.name,
                "elsewhere": server.elsewhere,
                "unprotected": server.unprotected,
            })
            .to_string(),
        )
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onJsDialogClosed(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "dialog") else {
            return Ok(());
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            webview.js_dialog_closed();
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onEmbedMessage(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    origin: JString,
    wire: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let origin: String = origin.try_to_string(env)?;
        let wire: String = wire.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "embed message") else {
            return Ok(());
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            webview.dispatch_embed_wire(&wire, &origin);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onWebFullscreenChanged(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    fullscreen: jboolean,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "web fullscreen") else {
            return Ok(());
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            webview.handle_fullscreen_change(fullscreen);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_checkWebPermissionPolicy(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    origin: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let origin: String = origin.try_to_string(env)?;
        let session_id = (session_id > 0).then_some(session_id as u64);
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "web permission") else {
            return Ok(false);
        };
        let webtag = WebTag::new(&appid, &path, session_id);
        if let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) {
            return Ok(webview.check_permission_origin(&origin, None));
        }
        Ok(false)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_onConsoleMessage(
    mut env: EnvUnowned,
    _this: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    native_view_id: jlong,
    level: jint,
    message: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let message: String = message.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };
        let Some(native_view_id) = native_view_id_from_jni(native_view_id, "console") else {
            return Ok(0);
        };

        let webtag = WebTag::new(&appid, &path, session_id);
        let Some(webview) = find_webview_by_native_view_id(&webtag, native_view_id) else {
            return Ok(0);
        };
        if crate::webview::platform_console_delivery(
            webview.effective_options().profile,
            crate::webview::PlatformConsoleBackend::Android,
        ) != crate::webview::PlatformConsoleDelivery::DirectDelegate
        {
            return Ok(0);
        }
        let log_level = match level {
            2 => LogLevel::Verbose, // VERBOSE
            3 => LogLevel::Debug,   // DEBUG
            4 => LogLevel::Info,    // INFO
            5 => LogLevel::Warn,    // WARN
            6 => LogLevel::Error,   // ERROR
            _ => LogLevel::Info,    // Default to INFO
        };

        if let Some(delegate) = webview.get_delegate() {
            delegate.log(log_level, &message);
        }
        Ok(1)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_notifyWebViewReady(
    mut env: EnvUnowned,
    _class: JObject,
    appid: JString,
    path: JString,
    session_id: jlong,
    request_id: jlong,
    webview_obj: JObject,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let session_id = if session_id > 0 {
            Some(session_id as u64)
        } else {
            None
        };

        let webtag = WebTag::new(&appid, &path, session_id);
        let Some(pending) = crate::android_create::take(request_id as u64) else {
            log::warn!(
                "notifyWebViewReady without pending sender for {} request={}",
                webtag.as_str(),
                request_id
            );
            return Ok(());
        };
        // Create global reference to the passed WebView object
        match env.new_global_ref(webview_obj) {
            Ok(global_ref) => {
                // Create WebViewInner from the Java object
                let webview_inner = WebViewInner::from_java_object(
                    global_ref,
                    webtag.clone(),
                    pending.sender.native_view_id(),
                );

                // Create WebView wrapper
                let webview = Arc::new(crate::WebView::new(
                    webview_inner,
                    pending.effective_options.clone(),
                    pending.sender.native_view_id(),
                ));

                // A same-route relaunch can destroy generation N while
                // Android is still preparing it, then request N+1. The
                // request id keeps the callbacks distinct; discard N
                // instead of registering a zombie under N+1's tag.
                if pending.sender.is_destroyed() {
                    log::info!(
                        "Android WebView request {} for {} was destroyed during creation; discarding",
                        request_id,
                        webtag.as_str()
                    );
                    drop(webview);
                    return Ok(());
                }

                // Bind Java callbacks to the native instance before it
                // enters the reusable WebTag registry. A late callback
                // from a replaced Java WebView must not resolve only by
                // appid/path/session into its successor.
                if let Err(error) = env.call_method(
                    webview.get_java_webview().as_obj(),
                    jni_str!("setNativeViewId"),
                    jni_sig!("(J)V"),
                    &[JValue::Long(webview.native_view_id().raw() as i64)],
                ) {
                    pending.sender.fail(
                        WebViewCreateStage::Requested,
                        WebViewError::WebView(format!(
                            "Failed to bind Android WebView native identity: {error:?}"
                        )),
                    );
                    return Ok(());
                }

                if !register_android_webview_if_current(webview.clone(), &pending.sender) {
                    log::info!(
                        "Android WebView request {} for {} is no longer current; discarding",
                        request_id,
                        webtag.as_str()
                    );
                    pending.sender.cancel_superseded();
                    drop(webview);
                    return Ok(());
                }

                // Destruction can race registry insertion. Re-check so
                // this generation cannot block the next same-tag create.
                if pending.sender.is_destroyed() {
                    crate::webview::destroy_webview_if_matches(&webtag, &webview);
                    return Ok(());
                }

                // Send the WebView instance through the channel
                pending.sender.succeed(webview);
            }
            Err(e) => {
                pending.sender.fail(
                    WebViewCreateStage::Requested,
                    WebViewError::WebView(format!("Failed to create global ref: {:?}", e)),
                );
            }
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Java could not create the WebView for `request_id`; fail the waiting session.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_notifyWebViewFailed(
    mut env: EnvUnowned,
    _class: JObject,
    request_id: jlong,
    message: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let message: String = if message.is_null() {
            "unknown error".to_string()
        } else {
            message.try_to_string(env)?
        };
        if crate::android_create::fail(
            request_id as u64,
            format!("Android WebView creation failed: {message}"),
        ) {
            log::error!("Android WebView request {request_id} failed: {message}");
        } else {
            log::warn!("notifyWebViewFailed without pending sender for request={request_id}");
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
