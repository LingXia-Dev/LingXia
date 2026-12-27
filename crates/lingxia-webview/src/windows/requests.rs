//! The requests WebView2 asks the host about: the view's own schemes, and the web documents of a view
//! with a data folder of its own.

use super::cancelled::{DocumentRequests, Verdict};
use super::*;
use crate::traits::{ContextualSchemeRequest, SchemeRequestFrame};
use std::cell::RefCell;

/// How long a document request waits for the navigation it belongs to. Some belong to none.
const NAVIGATION_WAIT: Duration = Duration::from_millis(100);

pub(crate) struct Requests {
    env: ICoreWebView2Environment,
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    memory_pages: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    schemes: Vec<String>,
    custom_schemes: Vec<String>,
    documents: RefCell<DocumentRequests<Held>>,
}

struct Held {
    args: ICoreWebView2WebResourceRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

fn windows_scheme_request_frame(_context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> SchemeRequestFrame {
    // WebResourceContext names a resource *type* only. In particular,
    // `Document` does not bind this request to the top-level frame, and the
    // callback exposes no frame identity or matching navigation proof. IFRAME
    // must therefore never be promoted, and neither may Document.
    SchemeRequestFrame::Unproven
}

impl Requests {
    pub(crate) fn register(
        env: &ICoreWebView2Environment,
        webview: &ICoreWebView2,
        webtag: WebTag,
        native_view_id: NativeWebViewId,
        registered_schemes: &[String],
        memory_pages: Arc<Mutex<HashMap<String, Vec<u8>>>>,
        own_data: bool,
    ) -> StdResult<Rc<Self>> {
        let requests = Rc::new(Self {
            env: env.clone(),
            webtag,
            native_view_id,
            memory_pages,
            schemes: registered_request_schemes(registered_schemes),
            custom_schemes: webview2_custom_schemes(registered_schemes),
            documents: RefCell::default(),
        });
        for scheme in &requests.schemes {
            let filter = format!("{scheme}://*");
            let filter = CoTaskMemPWSTR::from(filter.as_str());
            unsafe {
                webview
                    .AddWebResourceRequestedFilter(
                        *filter.as_ref().as_pcwstr(),
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    )
                    .map_err(|err| {
                        WebViewError::WebView(format!(
                            "AddWebResourceRequestedFilter failed for {scheme}: {err}"
                        ))
                    })?;
            }
        }
        // A tab with the shared data refuses no web address, and WebView2 copies every form it asks
        // about into this process.
        if own_data {
            // Before the first page: added while a navigation starts, it misses that one.
            watch_web_documents(webview)?;
        }
        let asked = Rc::clone(&requests);
        unsafe {
            let mut token = 0;
            webview
                .add_WebResourceRequested(
                    &WebResourceRequestedEventHandler::create(Box::new(move |_sender, args| {
                        args.map_or(Ok(()), |args| asked.requested(args))
                    })),
                    &mut token,
                )
                .map_err(|err| {
                    WebViewError::WebView(format!("add_WebResourceRequested failed: {err}"))
                })?;
        }
        Ok(requests)
    }

    /// Whether the navigation to `url` loads, by `loads`. Until it has answered, and for good when
    /// it says no, the request stays here.
    pub(crate) fn navigates(&self, url: &str, loads: impl FnOnce() -> bool) -> bool {
        self.documents.borrow_mut().begins(url);
        let loads = loads();
        let held = self.documents.borrow_mut().decided(url, loads);
        for held in held {
            self.release(held, loads);
        }
        loads
    }

    fn requested(
        self: &Rc<Self>,
        args: ICoreWebView2WebResourceRequestedEventArgs,
    ) -> WinResult<()> {
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        let uri = unsafe {
            args.ResourceContext(&mut context)?;
            let request = args.Request()?;
            take_request_string(|slot| request.Uri(slot))?
        };
        let web_document = context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
            && matches!(request_scheme(&uri), "http" | "https");
        if !web_document {
            return self.serve(&args);
        }
        let verdict = self.documents.borrow().verdict(&uri);
        match verdict {
            Verdict::Passes => self.serve(&args),
            Verdict::Stopped => {
                let deferral = unsafe { args.GetDeferral()? };
                self.release(Held { args, deferral }, false);
                Ok(())
            }
            Verdict::Waits => {
                let deferral = unsafe { args.GetDeferral()? };
                let held = Held { args, deferral };
                let id = self.documents.borrow_mut().waits(&uri, held);
                let requests = Rc::downgrade(self);
                ui_thread::post_after(NAVIGATION_WAIT, move || {
                    let Some(requests) = requests.upgrade() else {
                        return;
                    };
                    let overdue = requests.documents.borrow_mut().overdue(id);
                    if let Some(held) = overdue {
                        log::debug!("A document request goes out that no navigation came for");
                        requests.release(held, true);
                    }
                });
                Ok(())
            }
        }
    }

    fn release(&self, held: Held, loads: bool) {
        let answered = if loads {
            self.serve(&held.args)
        } else {
            self.stop(&held.args)
        };
        if let Err(err) = answered {
            log::warn!("A document request was not answered: {err}");
            if !loads {
                // Completed without an answer it would go out. Never completed, it stays here.
                return;
            }
        }
        if let Err(err) = unsafe { held.deferral.Complete() } {
            log::warn!("A document request was not let go: {err}");
        }
    }

    /// 204 leaves the document where it is.
    fn stop(&self, args: &ICoreWebView2WebResourceRequestedEventArgs) -> WinResult<()> {
        unsafe {
            let response =
                self.env
                    .CreateWebResourceResponse(None, 204, w!("No Content"), w!(""))?;
            args.SetResponse(&response)
        }
    }

    /// Answers for the view's own schemes, and leaves every other request to WebView2 as it is.
    fn serve(&self, args: &ICoreWebView2WebResourceRequestedEventArgs) -> WinResult<()> {
        let request = unsafe { args.Request()? };
        let uri = take_request_string(|slot| unsafe { request.Uri(slot) })?;
        let scheme = request_scheme(&uri);
        if !self.schemes.iter().any(|own| own == scheme) {
            return Ok(());
        }

        let mut resource_context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        unsafe { args.ResourceContext(&mut resource_context)? };
        let frame = windows_scheme_request_frame(resource_context);
        let method = take_request_string(|slot| unsafe { request.Method(slot) })?;
        if let Some(html) = find_memory_page(&self.memory_pages, &uri) {
            let native_response = build_memory_html_response(&self.env, html)?;
            unsafe { args.SetResponse(&native_response)? };
            return Ok(());
        }

        let body = unsafe { request.Content() }
            .ok()
            .and_then(|stream| read_stream_to_end(&stream).ok())
            .unwrap_or_default();

        let mut http_request = Request::builder()
            .method(method.as_str())
            .uri(uri.as_str())
            .body(body)
            .map_err(http_error_to_win)?;
        populate_request_headers(&request, http_request.headers_mut())?;

        let response = current_native_callback_webview(&self.webtag, self.native_view_id).and_then(
            |webview| {
                webview.handle_contextual_scheme_request(
                    scheme,
                    ContextualSchemeRequest::new(http_request, webview.native_view_id(), frame),
                )
            },
        );

        let response = match response {
            Some(response) => response,
            // PassThrough (or no webview found): leave the response
            // unset so WebView2 default handling proceeds for real
            // http/https requests. Only custom/app schemes, which
            // the network stack cannot resolve, get a synthetic 404.
            None if self.custom_schemes.iter().any(|custom| custom == scheme) => {
                not_found_response()
            }
            None => return Ok(()),
        };
        let native_response = build_webview2_response(&self.env, response)?;
        unsafe { args.SetResponse(&native_response) }
    }
}

fn watch_web_documents(webview: &ICoreWebView2) -> StdResult<()> {
    let with_frames = webview.cast::<ICoreWebView2_22>();
    if with_frames.is_err() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            log::warn!(
                "This WebView2 runtime does not show the requests of frames from other sites: \
                 a cancelled navigation of such a frame may still reach its server"
            );
        });
    }
    for filter in [w!("http://*"), w!("https://*")] {
        let added = match &with_frames {
            Ok(webview) => unsafe {
                webview.AddWebResourceRequestedFilterWithRequestSourceKinds(
                    filter,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT,
                )
            },
            Err(_) => unsafe {
                webview.AddWebResourceRequestedFilter(
                    filter,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                )
            },
        };
        added.map_err(|err| {
            WebViewError::WebView(format!("the filter for web documents failed: {err}"))
        })?;
    }
    Ok(())
}
