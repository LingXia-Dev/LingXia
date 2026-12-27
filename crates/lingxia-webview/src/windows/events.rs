//! WebView2 event handler registration (navigation, downloads,
//! messages, resource requests).

use super::*;
use std::cell::Cell;

use crate::events::normalizer::{self, NativeNavigationResult, NativeSignal};
use crate::traits::{LoadError, LoadErrorKind};

/// Map a WebView2 `COREWEBVIEW2_WEB_ERROR_STATUS` to the normalized error
/// kind. Numeric values per the WebView2 SDK enum.
fn windows_load_error_kind(status: i32) -> LoadErrorKind {
    match status {
        1..=5 => LoadErrorKind::Security,
        6 | 9..=12 => LoadErrorKind::Network,
        7 => LoadErrorKind::Timeout,
        13 => LoadErrorKind::Dns,
        _ => LoadErrorKind::Unknown,
    }
}

fn windows_message_source(source: String) -> WebMessageSource {
    WebMessageSource::diagnostic_url(Some(source))
}

fn process_failure_terminates_document(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> bool {
    matches!(
        kind,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
    )
}

/// Length gate on the native buffer, before any Rust `String` exists.
fn web_message_within_native_limit(message: &CoTaskMemPWSTR<'_>) -> bool {
    let wide = message.as_ref();
    let wide = wide.as_pcwstr();
    if wide.is_null() {
        return true;
    }
    // SAFETY: WebView2 hands back a NUL-terminated CoTaskMem string that stays
    // alive until the wrapper drops it.
    let units = unsafe { wide.len() };
    web_message_utf16_units_within_limit(units)
}

fn windows_web_message_frame(main_document_event: bool) -> WebMessageFrame {
    if main_document_event {
        WebMessageFrame::TopLevel
    } else {
        WebMessageFrame::Subframe
    }
}

fn native_callback_identity_matches(
    callback_native_view_id: NativeWebViewId,
    registered_native_view_id: NativeWebViewId,
) -> bool {
    callback_native_view_id == registered_native_view_id
}

/// Resolve a native callback only if its concrete WebView is still the one
/// registered for this logical tag. A tag can be reused while an old WebView2
/// controller is still draining callbacks.
pub(super) fn current_native_callback_webview(
    webtag: &WebTag,
    native_view_id: NativeWebViewId,
) -> Option<Arc<crate::WebView>> {
    find_webview_by_native_view_id(webtag, native_view_id).filter(|webview| {
        native_callback_identity_matches(native_view_id, webview.native_view_id())
    })
}

/// Answers true once the document has painted. A document of the host's or the engine's own never
/// does, it lies on the scheme's ground.
const HAS_PAINTED: &str = r#"new Promise(tell => {
    if (/^(about|lx|lingxia):$/.test(location.protocol)) return tell(false);
    new PerformanceObserver((_, observer) => {
        observer.disconnect();
        tell(true);
    }).observe({ type: 'paint', buffered: true });
})"#;

/// White comes under the first web document that has painted, not before: a stylesheet still
/// under way holds back the paint, and a dark document would flash.
pub(crate) fn lay_documents_on_white(
    webview: &ICoreWebView2,
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    on_white: &Rc<Cell<bool>>,
) -> StdResult<()> {
    let ask = {
        let on_white = Rc::clone(on_white);
        Rc::new(move |webview: Option<ICoreWebView2>| {
            if let Some(webview) = webview.filter(|_| !on_white.get()) {
                ask_about_paint(&webview, webtag.clone(), native_view_id, &on_white);
            }
            Ok(())
        })
    };
    let webview2: ICoreWebView2_2 = webview
        .cast()
        .map_err(|err| WebViewError::WebView(format!("ICoreWebView2_2 cast failed: {err}")))?;
    let mut token = 0;
    unsafe {
        // The question of a document that has only begun may still reach the one before it.
        let begun = Rc::clone(&ask);
        webview
            .add_ContentLoading(
                &ContentLoadingEventHandler::create(Box::new(move |webview, _args| begun(webview))),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_ContentLoading failed: {err}")))?;
        webview2
            .add_DOMContentLoaded(
                &DOMContentLoadedEventHandler::create(Box::new(move |webview, _args| ask(webview))),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_DOMContentLoaded failed: {err}")))?;
    }
    Ok(())
}

fn ask_about_paint(
    webview: &ICoreWebView2,
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    on_white: &Rc<Cell<bool>>,
) {
    let on_white = Rc::clone(on_white);
    let answered =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
            if result.is_ok()
                && says_painted(&answer)
                && !on_white.replace(true)
                && let Some(webview) = current_native_callback_webview(&webtag, native_view_id)
            {
                webview.inner.refresh_page_floor();
            }
            Ok(())
        }));
    let params = serde_json::json!({
        "expression": HAS_PAINTED,
        "awaitPromise": true,
        "returnByValue": true,
    })
    .to_string();
    unsafe {
        let method = CoTaskMemPWSTR::from("Runtime.evaluate");
        let params = CoTaskMemPWSTR::from(params.as_str());
        let _ = webview.CallDevToolsProtocolMethod(
            *method.as_ref().as_pcwstr(),
            *params.as_ref().as_pcwstr(),
            &answered,
        );
    }
}

/// A document that went away before it painted answers with an error.
fn says_painted(answer: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(answer)
        .is_ok_and(|answer| answer["result"]["value"] == true)
}

pub(crate) fn register_event_handlers(
    env: &ICoreWebView2Environment,
    webview: &ICoreWebView2,
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    registered_schemes: &[String],
    scripted_windows: bool,
    acts: &Rc<Acts>,
    memory_pages: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    own_data: bool,
) -> StdResult<()> {
    let requests = Requests::register(
        env,
        webview,
        webtag.clone(),
        native_view_id,
        registered_schemes,
        memory_pages,
        own_data,
    )?;

    let started_requests = Rc::clone(&requests);
    let started_tag = webtag.clone();
    let started_native_view_id = native_view_id;
    let started_acts = Rc::clone(acts);
    // The end of a load names only its id. A redirect starts again under the same one.
    let started_url = Rc::new(std::cell::RefCell::new((0u64, String::new())));
    let finished_url = Rc::clone(&started_url);
    unsafe {
        let mut token = 0;
        webview
            .add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };

                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let uri = CoTaskMemPWSTR::from(uri).to_string();

                    let mut navigation_id = 0u64;
                    args.NavigationId(&mut navigation_id)?;
                    let mut has_body = BOOL::default();
                    args.RequestHeaders()?
                        .Contains(w!("Content-Type"), &mut has_body)?;

                    let mut user_initiated = BOOL::default();
                    args.IsUserInitiated(&mut user_initiated)?;
                    let by_person =
                        started_acts.navigates(navigation_id, user_initiated.as_bool(), &uri);
                    *started_url.borrow_mut() = (navigation_id, uri.clone());

                    let loads = started_requests.navigates(&uri, || {
                        // Gone to the runtime: what its document still asks for loads nowhere.
                        current_native_callback_webview(&started_tag, started_native_view_id)
                            .is_some_and(|webview| {
                                matches!(
                                    webview.handle_navigation(
                                        &crate::NavigationRequest::new(
                                            uri.clone(),
                                            by_person,
                                            true,
                                        )
                                        .sending_form(has_body.as_bool())
                                    ),
                                    NavigationPolicy::Allow
                                )
                            })
                    });
                    if !loads {
                        // Policy rejected before loading: the follow-up
                        // completion for this key is expected and consumed.
                        normalizer::submit(
                            &started_tag,
                            started_native_view_id,
                            NativeSignal::NavigationSuppressed {
                                key: Some(navigation_id),
                            },
                        );
                        args.SetCancel(true)?;
                        return Ok(());
                    }

                    // Redirect restarts reuse the native id; the tracker
                    // coalesces them into one attempt.
                    normalizer::submit(
                        &started_tag,
                        started_native_view_id,
                        NativeSignal::NavigationStarted {
                            key: Some(navigation_id),
                            url: uri,
                        },
                    );
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| {
                WebViewError::WebView(format!("add_NavigationStarting failed: {err}"))
            })?;
    }

    let frame_started_tag = webtag.clone();
    let frame_started_native_view_id = native_view_id;
    unsafe {
        let mut token = 0;
        webview
            .add_FrameNavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };

                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let uri = CoTaskMemPWSTR::from(uri).to_string();
                    let loads = requests.navigates(&uri, || {
                        current_native_callback_webview(
                            &frame_started_tag,
                            frame_started_native_view_id,
                        )
                        .is_none_or(|webview| {
                            matches!(
                                webview.handle_navigation(&crate::NavigationRequest::new(
                                    uri.clone(),
                                    false,
                                    false,
                                )),
                                NavigationPolicy::Allow
                            )
                        })
                    });
                    if !loads {
                        args.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| {
                WebViewError::WebView(format!("add_FrameNavigationStarting failed: {err}"))
            })?;
    }

    let committed_tag = webtag.clone();
    let committed_native_view_id = native_view_id;
    unsafe {
        let mut token = 0;
        webview
            .add_ContentLoading(
                &ContentLoadingEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut navigation_id = 0u64;
                    args.NavigationId(&mut navigation_id)?;
                    // Commit evidence: the displayed document was replaced.
                    normalizer::submit(
                        &committed_tag,
                        committed_native_view_id,
                        NativeSignal::DocumentCommitted {
                            key: Some(navigation_id),
                        },
                    );
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_ContentLoading failed: {err}")))?;
    }

    let finished_tag = webtag.clone();
    let finished_native_view_id = native_view_id;
    unsafe {
        let mut token = 0;
        webview
            .add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                    let (Some(sender), Some(args)) = (sender, args) else {
                        return Ok(());
                    };
                    let mut navigation_id = 0u64;
                    args.NavigationId(&mut navigation_id)?;
                    let mut succeeded = BOOL::default();
                    args.IsSuccess(&mut succeeded)?;
                    let result = if succeeded.as_bool() {
                        // Final URL and initial title captured inside the callback: WebView2 COM
                        // objects are thread-affine and fast custom-scheme loads can finish with
                        // their <title> already parsed before or without a separate title event.
                        let mut title = PWSTR::null();
                        if sender.DocumentTitle(&mut title).is_ok() {
                            let title = CoTaskMemPWSTR::from(title).to_string();
                            if !title.is_empty() {
                                normalizer::submit(
                                    &finished_tag,
                                    finished_native_view_id,
                                    NativeSignal::TitleChanged { title: Some(title) },
                                );
                            }
                        }
                        let mut source = PWSTR::null();
                        sender.Source(&mut source)?;
                        let final_url = CoTaskMemPWSTR::from(source).to_string();
                        NativeNavigationResult::Succeeded { final_url }
                    } else {
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                        args.WebErrorStatus(&mut status)?;
                        // 14 = OPERATION_CANCELED: control flow, not an error.
                        if status.0 == 14 {
                            NativeNavigationResult::Cancelled(None)
                        } else {
                            NativeNavigationResult::Failed(LoadError {
                                failing_url: {
                                    let (id, url) = &*finished_url.borrow();
                                    (*id == navigation_id).then(|| url.clone())
                                },
                                kind: windows_load_error_kind(status.0),
                                description: format!("WebView2 web error status {}", status.0),
                            })
                        }
                    };
                    normalizer::submit(
                        &finished_tag,
                        finished_native_view_id,
                        NativeSignal::NavigationFinished {
                            key: Some(navigation_id),
                            result,
                        },
                    );
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| {
                WebViewError::WebView(format!("add_NavigationCompleted failed: {err}"))
            })?;
    }

    let source_tag = webtag.clone();
    let source_native_view_id = native_view_id;
    unsafe {
        let mut token = 0;
        webview
            .add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |sender, args| {
                    let (Some(sender), Some(args)) = (sender, args) else {
                        return Ok(());
                    };
                    let Some(webview) =
                        current_native_callback_webview(&source_tag, source_native_view_id)
                    else {
                        return Ok(());
                    };
                    let mut source = PWSTR::null();
                    sender.Source(&mut source)?;
                    let source = CoTaskMemPWSTR::from(source).to_string();
                    let mut is_new_document = BOOL::default();
                    args.IsNewDocument(&mut is_new_document)?;

                    // WebView2 does not give SourceChanged a NavigationId. A
                    // normal top-level navigation has already invalidated the
                    // old binding in NavigationStarting. If IsNewDocument is
                    // true while that binding remains active, fail closed: a
                    // history/BFCache restore crossed a document boundary
                    // without the callbacks needed to prove fresh authority.
                    // IsNewDocument=false is intentionally location-only so
                    // pushState, replaceState, and fragment changes survive.
                    if document::source_change_restores_document(
                        is_new_document.as_bool(),
                        matches!(
                            webview.current_document_binding(),
                            crate::DocumentBinding::Bound(_)
                        ),
                    ) {
                        normalizer::invalidate_restored_document(
                            &source_tag,
                            source_native_view_id,
                        );
                    }
                    normalizer::submit(
                        &source_tag,
                        source_native_view_id,
                        NativeSignal::LocationChanged { url: source },
                    );
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_SourceChanged failed: {err}")))?;
    }

    let history_tag = webtag.clone();
    let history_native_view_id = native_view_id;
    unsafe {
        let mut token = 0;
        webview
            .add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |sender, _args| {
                    let Some(sender) = sender else {
                        return Ok(());
                    };
                    let mut can_back = BOOL::default();
                    let mut can_forward = BOOL::default();
                    sender.CanGoBack(&mut can_back)?;
                    sender.CanGoForward(&mut can_forward)?;
                    // HistoryChanged has no document or navigation identity
                    // and also follows pushState. It updates UI state only;
                    // SourceChanged.IsNewDocument owns defensive reproof.
                    normalizer::submit(
                        &history_tag,
                        history_native_view_id,
                        NativeSignal::BackForwardChanged {
                            can_go_back: can_back.as_bool(),
                            can_go_forward: can_forward.as_bool(),
                        },
                    );
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_HistoryChanged failed: {err}")))?;
    }

    let title_tag = webtag.clone();
    let title_native_view_id = native_view_id;
    unsafe {
        let mut token = 0;
        webview
            .add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |sender, _args| {
                    let Some(sender) = sender else {
                        return Ok(());
                    };
                    let mut title = PWSTR::null();
                    sender.DocumentTitle(&mut title)?;
                    let title = CoTaskMemPWSTR::from(title).to_string();
                    if !title.is_empty() {
                        normalizer::submit(
                            &title_tag,
                            title_native_view_id,
                            NativeSignal::TitleChanged { title: Some(title) },
                        );
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| {
                WebViewError::WebView(format!("add_DocumentTitleChanged failed: {err}"))
            })?;
    }

    // Favicon change notifications need ICoreWebView2_15 (newer WebView2
    // runtimes); older runtimes simply do without favicons.
    let favicon_tag = webtag.clone();
    let favicon_native_view_id = native_view_id;
    if let Ok(webview15) = webview.cast::<ICoreWebView2_15>() {
        let handler = FaviconChangedEventHandler::create(Box::new(move |sender, _args| {
            let Some(sender) = sender else {
                return Ok(());
            };
            let Ok(sender15) = sender.cast::<ICoreWebView2_15>() else {
                return Ok(());
            };
            let tag = favicon_tag.clone();
            unsafe {
                sender15.GetFavicon(
                    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                    &GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
                        if result.is_err() {
                            return Ok(());
                        }
                        // No stream / empty bytes = page has no favicon.
                        let png_bytes = stream
                            .as_ref()
                            .and_then(|stream| read_stream_to_end(stream).ok())
                            .filter(|bytes| !bytes.is_empty());
                        normalizer::submit(
                            &tag,
                            favicon_native_view_id,
                            NativeSignal::FaviconChanged { png_bytes },
                        );
                        Ok(())
                    })),
                )?;
            }
            Ok(())
        }));
        let mut token = 0;
        if let Err(err) = unsafe { webview15.add_FaviconChanged(&handler, &mut token) } {
            // Favicons are cosmetic; never fail webview creation over them.
            log::warn!("add_FaviconChanged failed: {err}");
        }
    }

    let new_window_tag = webtag.clone();
    let new_window_native_view_id = native_view_id;
    let new_window_acts = Rc::clone(acts);
    unsafe {
        let mut token = 0;
        webview
            .add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };

                    let uri = take_request_string(|slot| args.Uri(slot))?;
                    let mut person_asked = BOOL::default();
                    args.IsUserInitiated(&mut person_asked)?;
                    let by_person = new_window_acts.asks_for_window(person_asked.as_bool(), &uri);
                    let Some(webview) =
                        current_native_callback_webview(&new_window_tag, new_window_native_view_id)
                            .filter(|_| scripted_windows || person_asked.as_bool())
                    else {
                        args.SetHandled(true)?;
                        return Ok(());
                    };

                    if acts::leads_out(&uri) {
                        // A window for another app's link would stay empty.
                        webview.handle_navigation(&crate::NavigationRequest::new(
                            uri, by_person, true,
                        ));
                        args.SetHandled(true)?;
                        return Ok(());
                    }

                    match webview.handle_new_window(&uri) {
                        NewWindowPolicy::LoadInSelf => {
                            if let Some(sender) = sender {
                                let uri = CoTaskMemPWSTR::from(uri.as_str());
                                new_window_acts.host_loads();
                                sender.Navigate(*uri.as_ref().as_pcwstr())?;
                            }
                            args.SetHandled(true)?;
                        }
                        NewWindowPolicy::Cancel => {
                            args.SetHandled(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| {
                WebViewError::WebView(format!("add_NewWindowRequested failed: {err}"))
            })?;
    }

    let download_tag = webtag.clone();
    let download_native_view_id = native_view_id;
    unsafe {
        let webview4: ICoreWebView2_4 = webview.cast().map_err(|err| {
            WebViewError::WebView(format!("WebView2_4 cast failed for downloads: {err}"))
        })?;
        let mut token = 0;
        webview4
            .add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let Some(webview) =
                        current_native_callback_webview(&download_tag, download_native_view_id)
                    else {
                        return Ok(());
                    };
                    if !webview.has_download_handler() {
                        // A blocked download is cancelled even with nobody to tell.
                        if webview
                            .effective_options()
                            .rules()
                            .reports_blocked_downloads
                        {
                            args.SetCancel(true)?;
                        }
                        return Ok(());
                    }

                    let operation = args.DownloadOperation()?;
                    let request = download_request_from_operation(&operation)?;
                    webview.handle_download(request);
                    args.SetCancel(true)?;
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_DownloadStarting failed: {err}")))?;
    }

    // The CoreWebView2-level event is the main document. Iframes have their
    // own Frame2 event; register it explicitly so frame messages retain a
    // fail-closed `Subframe` proof instead of being conflated with top-level.
    let frame_message_tag = webtag.clone();
    unsafe {
        let webview4: ICoreWebView2_4 = webview.cast().map_err(|err| {
            WebViewError::WebView(format!("WebView2_4 cast failed for frame messages: {err}"))
        })?;
        let mut token = 0;
        webview4
            .add_FrameCreated(
                &FrameCreatedEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    if current_native_callback_webview(&frame_message_tag, native_view_id).is_none()
                    {
                        return Ok(());
                    }
                    let frame = args.Frame()?;
                    let Ok(frame2) = frame.cast::<ICoreWebView2Frame2>() else {
                        // Runtimes without Frame2 cannot deliver an iframe
                        // message with frame proof, so leave it unsubscribed.
                        return Ok(());
                    };
                    let message_tag = frame_message_tag.clone();
                    let handler = FrameWebMessageReceivedEventHandler::create(Box::new(
                        move |_frame, args| {
                            let Some(args) = args else {
                                return Ok(());
                            };
                            let mut message = PWSTR::null();
                            args.TryGetWebMessageAsString(&mut message)?;
                            let message = CoTaskMemPWSTR::from(message);
                            let Some(webview) =
                                current_native_callback_webview(&message_tag, native_view_id)
                            else {
                                return Ok(());
                            };
                            if !web_message_within_native_limit(&message) {
                                webview.reject_oversized_web_message();
                                return Ok(());
                            }
                            let payload = message.to_string();
                            let mut source = PWSTR::null();
                            args.Source(&mut source)?;
                            let source = CoTaskMemPWSTR::from(source).to_string();
                            webview.enqueue_web_message(
                                payload,
                                windows_web_message_frame(false),
                                WebMessageTransport::WindowsWebMessage,
                                windows_message_source(source),
                            );
                            Ok(())
                        },
                    ));
                    let mut frame_token = 0;
                    frame2.add_WebMessageReceived(&handler, &mut frame_token)?;
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_FrameCreated failed: {err}")))?;
    }

    let message_tag = webtag.clone();
    unsafe {
        let mut token = 0;
        webview
            .add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };

                    let mut message = PWSTR::null();
                    args.TryGetWebMessageAsString(&mut message)?;
                    let message = CoTaskMemPWSTR::from(message);
                    let Some(webview) =
                        current_native_callback_webview(&message_tag, native_view_id)
                    else {
                        log::debug!(
                            "Dropping script message from stale Windows WebView ({})",
                            message_tag
                        );
                        return Ok(());
                    };
                    if !web_message_within_native_limit(&message) {
                        webview.reject_oversized_web_message();
                        return Ok(());
                    }
                    let payload = message.to_string();
                    let mut source = PWSTR::null();
                    args.Source(&mut source)?;
                    let source = CoTaskMemPWSTR::from(source).to_string();
                    if webview.effective_options().rules().embed_mailbox {
                        webview.dispatch_embed_wire(&payload, &source);
                        return Ok(());
                    }

                    // The CoreWebView2 event is emitted only by the main
                    // document. Snapshot the normalizer's committed
                    // generation at this callback linearization point.
                    webview.enqueue_web_message(
                        payload,
                        windows_web_message_frame(true),
                        WebMessageTransport::WindowsWebMessage,
                        windows_message_source(source),
                    );
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| {
                WebViewError::WebView(format!("add_WebMessageReceived failed: {err}"))
            })?;
    }

    let failed_tag = webtag.clone();
    unsafe {
        let mut token = 0;
        webview
            .add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    args.ProcessFailedKind(&mut kind)?;
                    // GPU/utility exits recover independently; a renderer hang
                    // or subframe exit does not terminate the main document.
                    if !process_failure_terminates_document(kind) {
                        return Ok(());
                    }
                    normalizer::submit(
                        &failed_tag,
                        native_view_id,
                        NativeSignal::DocumentInvalidated,
                    );
                    if let Some(delegate) =
                        current_native_callback_webview(&failed_tag, native_view_id)
                            .and_then(|webview| webview.get_delegate())
                    {
                        delegate.on_web_content_process_terminated(native_view_id);
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_ProcessFailed failed: {err}")))?;
    }

    Ok(())
}

pub(crate) fn download_request_from_operation(
    operation: &ICoreWebView2DownloadOperation,
) -> WinResult<DownloadRequest> {
    let url = take_request_string(|slot| unsafe { operation.Uri(slot) })?;
    let content_disposition = non_empty(take_request_string(|slot| unsafe {
        operation.ContentDisposition(slot)
    })?);
    let mime_type = non_empty(take_request_string(|slot| unsafe {
        operation.MimeType(slot)
    })?);
    let result_file_path = non_empty(take_request_string(|slot| unsafe {
        operation.ResultFilePath(slot)
    })?);
    let content_length = unsafe {
        let mut total = 0i64;
        operation.TotalBytesToReceive(&mut total)?;
        u64::try_from(total).ok().filter(|value| *value > 0)
    };
    let suggested_filename = result_file_path
        .as_ref()
        .and_then(|path| std::path::Path::new(path).file_name())
        .map(|name| name.to_string_lossy().to_string());

    Ok(DownloadRequest {
        url,
        user_agent: None,
        content_disposition,
        mime_type,
        content_length,
        suggested_filename,
        source_page_url: None,
        cookie: None,
    })
}

pub(crate) fn non_empty(value: String) -> Option<String> {
    let value = value.trim().to_string();
    if value.is_empty() { None } else { Some(value) }
}

pub(crate) fn take_request_string(
    getter: impl FnOnce(*mut PWSTR) -> WinResult<()>,
) -> WinResult<String> {
    let mut value = PWSTR::null();
    getter(&mut value)?;
    Ok(CoTaskMemPWSTR::from(value).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_main_process_exits_terminate_the_document() {
        for kind in [
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        ] {
            assert!(process_failure_terminates_document(kind));
        }
        for kind in [
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND(999),
        ] {
            assert!(!process_failure_terminates_document(kind));
        }
    }

    #[test]
    fn native_callback_identity_rejects_a_reused_tag() {
        let retired = NativeWebViewId::new(1);
        let replacement = NativeWebViewId::new(2);

        assert!(!native_callback_identity_matches(retired, replacement));
        assert!(native_callback_identity_matches(replacement, replacement));
    }

    #[test]
    fn windows_message_source_is_retained_for_diagnostics_only() {
        let source = windows_message_source("https://example.test/frame".to_string());
        assert_eq!(source.reported_url(), Some("https://example.test/frame"));
        assert_eq!(source.reported_origin(), None);
    }

    #[test]
    fn webview2_main_and_frame_message_events_remain_distinct() {
        assert_eq!(windows_web_message_frame(true), WebMessageFrame::TopLevel);
        assert_eq!(windows_web_message_frame(false), WebMessageFrame::Subframe);
    }
}
