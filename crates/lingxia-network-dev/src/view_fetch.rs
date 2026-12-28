//! GPU pages' `fetch` of http(s) URLs under the same routes, scenarios and mocks as Logic's,
//! and in the same capture. lxapp calls [`ViewFetches`] after the app's grant and before the
//! host's HTTP store, so nothing a route or mock answers is ever stored.
//!
//! A page's `fetch` reads a body whole, so the answers that stream or hold (`sse`, `hang` from a
//! mock handler) reject it with a message naming them; a route's `hang` holds it as Logic's does.

use crate::capture::{self, RecordedBody, Settled};
use crate::mocks::MockDecision;
use crate::registry::{self, Fulfill, ResponseBody, RouteAction, SentRequest};
use lxapp::LxApp;
use lxapp::host::{
    ViewFetchFuture, ViewFetchHook, ViewFetchResponse, ViewFetchResult, ViewFetchStep,
};
use rong::{JSArrayBuffer, JSContext, JSFunc, JSValue, Source};
use std::sync::Arc;
use std::time::Duration;

/// The hook lxapp consults for every GPU page `fetch` of a dev build.
pub struct ViewFetches;

/// What steering needs of the requesting lxapp; tests stand in for it.
pub(crate) trait Owner: Send + Sync + 'static {
    fn appid(&self) -> &str;
    fn allows(&self, host: &str) -> bool;
    fn run_in_logic(
        &self,
        job: Box<dyn FnOnce(JSContext) + Send>,
    ) -> Result<(), lingxia_error::Error>;
}

impl Owner for LxApp {
    fn appid(&self) -> &str {
        &self.appid
    }
    fn allows(&self, host: &str) -> bool {
        self.is_domain_allowed(host)
    }
    fn run_in_logic(
        &self,
        job: Box<dyn FnOnce(JSContext) + Send>,
    ) -> Result<(), lingxia_error::Error> {
        LxApp::run_in_logic(self, job)
    }
}

impl ViewFetchHook for ViewFetches {
    fn intercept(&self, lxapp: &Arc<LxApp>, method: &str, url: &str) -> Option<ViewFetchFuture> {
        if !registry::any_active() {
            return None;
        }
        let (app, method, url) = (lxapp.clone(), method.to_string(), url.to_string());
        Some(Box::pin(async move { steer(app, method, url).await }))
    }
}

/// How often a held request checks whether its route still holds it, as Logic's wrapper does.
const HOLD_POLL: Duration = Duration::from_millis(200);

pub(crate) async fn steer<O: Owner>(app: Arc<O>, method: String, url: String) -> ViewFetchStep {
    let appid = app.appid().to_string();
    let seen = registry::with_registry(|routes| routes.observe(&appid, "fetch", &method, &url));
    let (id, contract) = seen.unwrap_or((0, false));
    let (action, next) = crate::decide_request(
        &appid,
        |host| app.allows(host),
        &method,
        &url,
        || SentRequest::new(Vec::new(), None, false),
        id,
    );
    let settle = move |result: &ViewFetchResult| settle(id, contract, result);
    let step = match action {
        None | Some(RouteAction::Continue) => below(&app, next, &method, &url, id, None).await,
        Some(RouteAction::Patch(patch)) => {
            below(&app, next, &method, &url, id, Some(patch.to_string())).await
        }
        Some(RouteAction::Abort(kind)) => answer(Err(failed(format!(
            "aborted by test route: {}",
            kind.as_str()
        )))),
        Some(RouteAction::Fulfill(fulfill)) => answer(fulfilled(fulfill).await),
        Some(RouteAction::Sse(_)) => answer(Err(failed(
            "a test route answers with sse, which a View page's fetch reads whole: route it \
             without sse, or read the stream in Logic"
                .into(),
        ))),
        Some(RouteAction::Hang { token }) => {
            while registry::with_registry(|routes| routes.holds(token)) {
                tokio::time::sleep(HOLD_POLL).await;
            }
            answer(Err(failed("released by test route: hang ended".into())))
        }
    };
    match step {
        ViewFetchStep::Answer(result, _) => {
            let answer = registry::with_registry(|routes| {
                routes
                    .calls
                    .find(id)
                    .map(|call| lxapp::host::ViewFetchAnswer {
                        kind: call.answer_kind(),
                        by: call.answered_by(),
                    })
            });
            settle(&result);
            ViewFetchStep::Answer(result, answer)
        }
        ViewFetchStep::Network(then) => ViewFetchStep::Network(Box::new(move |real| {
            let result = then(real);
            settle(&result);
            result
        })),
    }
}

fn answer(result: ViewFetchResult) -> ViewFetchStep {
    ViewFetchStep::Answer(result, None)
}

/// The layer below a route that passed the request on: the mock selection, or the network;
/// `patch` then rewrites whichever answered.
async fn below<O: Owner>(
    app: &Arc<O>,
    next: MockDecision,
    method: &str,
    url: &str,
    call: u64,
    patch: Option<String>,
) -> ViewFetchStep {
    let patched = |result: ViewFetchResult| match &patch {
        Some(patch) => result.and_then(|response| patch_body(patch, response, url)),
        None => result,
    };
    match next {
        MockDecision::Real => {
            let url = url.to_string();
            ViewFetchStep::Network(Box::new(move |real| match &patch {
                Some(patch) => real.and_then(|response| patch_body(patch, response, &url)),
                None => real,
            }))
        }
        MockDecision::Unhandled { detail, .. } => answer(Err(failed(detail))),
        MockDecision::Mock { key } => match run_mock(app, &key, method, url, call).await {
            Mocked::Real => {
                let url = url.to_string();
                ViewFetchStep::Network(Box::new(move |real| match &patch {
                    Some(patch) => real.and_then(|response| patch_body(patch, response, &url)),
                    None => real,
                }))
            }
            Mocked::Answer(result) => answer(patched(result)),
        },
    }
}

fn patch_body(patch: &str, response: ViewFetchResponse, url: &str) -> ViewFetchResult {
    if response.body.is_empty() {
        return Ok(response);
    }
    let text = String::from_utf8(response.body).map_err(|_| {
        failed(format!(
            "test route patchJson: the body is not text ({url})"
        ))
    })?;
    let body = crate::apply_patch_json(patch, &text)
        .map_err(|message| failed(format!("test route patchJson: {message} ({url})")))?;
    Ok(ViewFetchResponse {
        body: body.into_bytes(),
        ..response
    })
}

/// A route's or handler's answer, after its delay.
async fn fulfilled(fulfill: Fulfill) -> ViewFetchResult {
    if fulfill.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(u64::from(fulfill.delay_ms))).await;
    }
    let content_type = fulfill
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.clone());
    let (body, implied) = match fulfill.body {
        Some(ResponseBody::Text(text)) => (text.into_bytes(), Some("text/plain;charset=UTF-8")),
        Some(ResponseBody::Binary(bytes)) => (bytes, None),
        None => (Vec::new(), None),
    };
    let final_ct = content_type.clone().or_else(|| implied.map(str::to_string));
    let mut headers = fulfill.headers;
    if content_type.is_none()
        && let Some(ct) = &final_ct
    {
        headers.push(("content-type".to_string(), ct.clone()));
    }
    Ok(ViewFetchResponse {
        status: fulfill.status,
        content_type: final_ct,
        request_headers: Vec::new(),
        headers,
        body,
        ttfb: None,
    })
}

/// A failure the page's `fetch` rejects as a network error, `detail` its message.
fn failed(detail: String) -> lingxia_error::Error {
    lingxia_error::Error::network(detail)
}

fn settle(id: u64, contract: bool, result: &ViewFetchResult) {
    if id == 0 {
        return;
    }
    let settled = match result {
        Ok(response) => {
            let json = response
                .content_type
                .as_deref()
                .is_some_and(capture::is_json_type);
            let body = (contract && json).then(|| {
                if response.body.len() > capture::MAX_CAPTURE_BODY_BYTES {
                    RecordedBody::Omitted("body exceeds capture limit".into())
                } else {
                    RecordedBody::Text(String::from_utf8_lossy(&response.body).into_owned())
                }
            });
            Settled {
                status: Some(response.status),
                error: None,
                content_type: response.content_type.clone(),
                body,
            }
        }
        Err(error) => Settled {
            status: None,
            error: Some(format!("TypeError: fetch failed: {}", error.message())),
            content_type: None,
            body: None,
        },
    };
    registry::with_registry(|routes| routes.settle(id, settled));
}

enum Mocked {
    Real,
    Answer(ViewFetchResult),
}

/// Runs the mocks handler under `key` in the lxapp's Logic, in the module instance its own
/// `fetch` uses, and carries back what it answered.
async fn run_mock<O: Owner>(app: &Arc<O>, key: &str, method: &str, url: &str, call: u64) -> Mocked {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<Mocked, String>>();
    let (key, method, url) = (key.to_string(), method.to_string(), url.to_string());
    let missing_key = key.clone();
    let started = app.run_in_logic(Box::new(move |ctx: JSContext| {
        let tx = std::sync::Mutex::new(Some(tx));
        let send = move |outcome: Result<Mocked, String>| {
            if let Some(tx) = tx.lock().ok().and_then(|mut slot| slot.take()) {
                let _ = tx.send(outcome);
            }
        };
        let send = Arc::new(send);
        let sink_send = send.clone();
        let run = (|| -> rong::JSResult<()> {
            let bridge: JSFunc = ctx.eval(Source::from_bytes(VIEW_MOCK_BRIDGE))?;
            let sink = JSFunc::new(
                &ctx,
                move |kind: String,
                      detail: String,
                      status: f64,
                      content_type: JSValue,
                      body: JSValue,
                      headers_json: JSValue| {
                    let outcome = match kind.as_str() {
                        "real" => Ok(Mocked::Real),
                        "answer" => {
                            let body = body
                                .into_object()
                                .and_then(JSArrayBuffer::from_object)
                                .map(|buffer| buffer.to_vec())
                                .unwrap_or_default();
                            let content_type = content_type
                                .to_rust::<String>()
                                .ok()
                                .filter(|kind| !kind.is_empty());
                            let headers: Vec<(String, String)> = headers_json
                                .to_rust::<String>()
                                .ok()
                                .and_then(|raw| serde_json::from_str(&raw).ok())
                                .unwrap_or_default();
                            Ok(Mocked::Answer(Ok(ViewFetchResponse {
                                status: status as u16,
                                content_type,
                                request_headers: Vec::new(),
                                headers,
                                body,
                                ttfb: None,
                            })))
                        }
                        _ => Err(detail),
                    };
                    sink_send(outcome);
                },
            )?;
            bridge.call::<_, ()>(None, (key, method, url, call as f64, sink))
        })();
        if let Err(err) = run {
            send(Err(format!(
                "mocks unavailable in this Logic context: {err}"
            )));
        }
    }));
    if let Err(err) = started {
        return Mocked::Answer(Err(failed(format!("mocks unavailable: {err}"))));
    }
    match rx.await {
        Ok(Ok(mocked)) => mocked,
        Ok(Err(detail)) => Mocked::Answer(Err(failed(detail))),
        Err(_) => Mocked::Answer(Err(failed(format!(
            "mock handler '{missing_key}' never answered"
        )))),
    }
}

/// Runs a handler through Logic's mocks runner and reports through `sink(kind, detail, status,
/// contentType, body)`: `real`, `answer` (after the answer's delay) or `failed`. The runner
/// records the call and its failures as it does for Logic's `fetch`.
pub(crate) const VIEW_MOCK_BRIDGE: &str = r#"(function (key, method, url, call, sink) {
  'use strict';
  const runner = globalThis[Symbol.for('lingxia.automation.network.mocks')];
  const message = function (error) {
    try {
      const data = error && (error.data || (error.cause && error.cause.data));
      if (data && typeof data.detail === 'string') return data.detail;
      if (error && typeof error === 'object' && 'message' in error) return String(error.message);
      return String(error);
    } catch (_) { return 'error'; }
  };
  if (!runner) { sink('failed', 'mocks are not loaded in this Logic context', 0, null, null, null); return; }
  runner.run(key, method, url, url, { method: method }, call).then(function (hit) {
    if (hit === undefined || hit === null || hit.real === true) return sink('real', '', 0, null, null, null);
    if (hit.hang > 0 || Array.isArray(hit.sse)) {
      return sink('failed', "mock handler '" + key + "' answers with " + (hit.hang > 0 ? 'hang' : 'sse')
        + ", which a View page's fetch reads whole", 0, null, null, null);
    }
    if (typeof hit.patch === 'string') {
      return sink('failed', "mock handler '" + key + "' answers with patchJson, which needs the real response: a View page's fetch takes it from a test route", 0, null, null, null);
    }
    const headers = new Headers(hit.headers || undefined);
    const body = hit.body;
    let bytes;
    if (body === undefined || body === null) bytes = new Uint8Array(0);
    else if (typeof body === 'string') {
      bytes = new TextEncoder().encode(body);
      if (!headers.has('content-type')) headers.set('content-type', 'text/plain;charset=UTF-8');
    } else bytes = new Uint8Array(body);
    const buffer = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);
    const headerPairs = JSON.stringify(Array.from(headers.entries()));
    const send = function () { sink('answer', '', hit.status || 200, headers.get('content-type') || '', buffer, headerPairs); };
    if (hit.delay > 0) setTimeout(send, hit.delay); else send();
  }, function (error) {
    sink('failed', message(error), 0, null, null, null);
  });
})"#;
