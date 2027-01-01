//! `lx.network.sse`: a server-sent event stream over `Rong.SSE`, opened on the
//! first read. Looking `Rong.SSE` up per stream keeps the automation wrapper
//! (test routes, mocks, the dev network log) in the path.

use crate::i18n::{
    host_error_from_business_code_with_detail, js_error_from_business_code_with_detail,
    js_internal_error, js_invalid_parameter_error, js_timeout_error,
};
use rong::error::ErrorData;
use rong::function::Optional;
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, RongJSError, Source};
use std::collections::BTreeMap;

const API: &str = "network.sse";

/// The most response body an error carries, as `Rong.SSE` keeps it.
const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

const STREAM_JS: &str = r#"(function (url, init, signal, fail, aborted) {
  'use strict';
  const DONE = { done: true, value: undefined };
  let source = null;
  let ended = false;
  let chain = Promise.resolve();
  const end = function () {
    ended = true;
    if (source !== null) { try { source.close(); } catch (_) {} }
  };
  const step = async function () {
    if (ended) return DONE;
    if (signal && signal.aborted) { end(); aborted(); }
    try {
      if (source === null) source = new Rong.SSE(url, init);
      const result = await source.next();
      if (!result.done) {
        const event = result.value;
        const message = { event: event.type, data: event.data };
        if (event.id) message.id = event.id;
        return { done: false, value: message };
      }
    } catch (error) {
      const closed = ended;
      end();
      if (signal && signal.aborted) aborted();
      if (closed) return DONE;
      fail(error);
    }
    const closed = ended;
    end();
    if (!closed && signal && signal.aborted) aborted();
    return DONE;
  };
  const stream = {
    next: function () {
      const run = chain.then(step);
      chain = run.then(function () {}, function () {});
      return run;
    },
    return: function () { end(); return Promise.resolve(DONE); },
    close: function () { end(); },
    [Symbol.asyncIterator]: function () { return this; },
  };
  Object.defineProperty(stream, 'url', { value: url, enumerable: true });
  return stream;
})"#;

fn invalid(detail: impl AsRef<str>) -> RongJSError {
    js_invalid_parameter_error(format!("{API} {}", detail.as_ref()))
}

fn plain_object(value: JSValue) -> Option<JSObject> {
    if value.is_array() {
        return None;
    }
    value.into_object()
}

fn present(obj: &JSObject, field: &str) -> JSResult<Option<JSValue>> {
    if !obj.has_property(field)? {
        return Ok(None);
    }
    let value = obj.get::<_, JSValue>(field)?;
    Ok((!value.is_undefined() && !value.is_null()).then_some(value))
}

fn string_field(obj: &JSObject, field: &str) -> JSResult<Option<String>> {
    present(obj, field)?
        .map(|value| {
            value
                .to_rust::<String>()
                .map_err(|error| error.at_field(field).at_argument(2))
        })
        .transpose()
}

/// A finite number of milliseconds; `positive` refuses zero.
fn millis(value: &JSValue, field: &str, positive: bool) -> JSResult<f64> {
    let number = value
        .clone()
        .to_rust::<f64>()
        .ok()
        .filter(|ms| ms.is_finite() && (*ms > 0.0 || (!positive && *ms == 0.0)));
    number.ok_or_else(|| {
        let kind = if positive { "positive" } else { "non-negative" };
        invalid(format!("{field} must be a {kind} number of milliseconds"))
    })
}

fn ms_field(obj: &JSObject, field: &str, path: &str) -> JSResult<Option<f64>> {
    present(obj, field)?
        .map(|value| millis(&value, path, true))
        .transpose()
}

/// An HTTP token: a method or a header name.
pub(crate) fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// `options.reconnect` as `Rong.SSE` takes it; the default follows the method.
fn reconnect_option(ctx: &JSContext, value: Option<JSValue>, method: &str) -> JSResult<JSObject> {
    let reconnect = JSObject::new(ctx);
    let Some(value) = value else {
        reconnect.set("enabled", method == "GET")?;
        return Ok(reconnect);
    };
    if value.is_boolean() {
        reconnect.set("enabled", value.to_rust::<bool>()?)?;
        return Ok(reconnect);
    }
    let Some(policy) = plain_object(value) else {
        return Err(invalid("reconnect must be a boolean or an object"));
    };
    reconnect.set("enabled", true)?;
    for field in ["baseDelayMs", "maxDelayMs"] {
        if let Some(ms) = present(&policy, field)? {
            let ms = millis(&ms, &format!("reconnect.{field}"), false)?;
            reconnect.set(field, ms)?;
        }
    }
    if let Some(retries) = present(&policy, "maxRetries")? {
        let count = retries
            .to_rust::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.0 && n.fract() == 0.0)
            .ok_or_else(|| invalid("reconnect.maxRetries must be a non-negative integer"))?;
        reconnect.set("maxRetries", count)?;
    }
    Ok(reconnect)
}

/// Visible ASCII, space and tab: what an HTTP request carries as a header value.
fn is_header_value(text: &str) -> bool {
    text.bytes()
        .all(|b| b == b'\t' || (b' '..=b'~').contains(&b))
}

/// The request headers, with what `body` and `lastEventId` add.
fn request_headers(
    options: Option<&JSObject>,
    json_body: bool,
    last_event_id: Option<String>,
) -> JSResult<Vec<(String, String)>> {
    let mut headers = Vec::new();
    if let Some(value) = options
        .map(|obj| present(obj, "headers"))
        .transpose()?
        .flatten()
    {
        let Some(map) = plain_object(value) else {
            return Err(invalid("headers must be an object of strings"));
        };
        for entry in map.entries()? {
            let (name, value) = entry.try_into::<String, JSValue>()?;
            if value.is_undefined() || value.is_null() {
                continue;
            }
            let value = value
                .to_rust::<String>()
                .map_err(|error| error.at_field(&name).at_field("headers").at_argument(2))?;
            if !is_token(&name) {
                return Err(invalid(format!(
                    "header name '{name}' is not an HTTP token"
                )));
            }
            if !is_header_value(&value) {
                return Err(invalid(format!("header '{name}' has a byte HTTP refuses")));
            }
            headers.push((name, value));
        }
    }
    let has = |headers: &[(String, String)], name: &str| {
        headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(name))
    };
    if json_body && !has(&headers, "content-type") {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    if let Some(id) = last_event_id.filter(|id| !id.is_empty()) {
        headers.retain(|(key, _)| !key.eq_ignore_ascii_case("last-event-id"));
        if !is_header_value(&id) {
            return Err(invalid("lastEventId has a byte HTTP refuses"));
        }
        headers.push(("Last-Event-ID".into(), id));
    }
    Ok(headers)
}

/// `options.body`: a string as is, any other JSON value as JSON.
fn request_body(ctx: &JSContext, value: JSValue) -> JSResult<(String, bool)> {
    if value.is_string() {
        return Ok((value.to_rust()?, false));
    }
    let stringify: JSFunc = ctx.global().get::<_, JSObject>("JSON")?.get("stringify")?;
    let json: Option<String> = stringify
        .call(None, (value,))
        .map_err(|error| invalid(format!("body is not JSON: {error}")))?;
    json.map(|json| (json, true))
        .ok_or_else(|| invalid("body must be a string or a JSON value"))
}

/// Validates `options` and returns the `Rong.SSE` options and the signal.
fn rong_options(
    ctx: &JSContext,
    options: Option<JSValue>,
) -> JSResult<(JSObject, Option<JSObject>)> {
    let options = match options.filter(|value| !value.is_undefined() && !value.is_null()) {
        None => None,
        Some(value) => {
            Some(plain_object(value).ok_or_else(|| invalid("options must be an object"))?)
        }
    };
    let init = JSObject::new(ctx);
    let method = match options
        .as_ref()
        .map(|obj| string_field(obj, "method"))
        .transpose()?
    {
        Some(Some(method)) => {
            let method = method.trim().to_ascii_uppercase();
            if !is_token(&method) {
                return Err(invalid(format!("method '{method}' is not an HTTP method")));
            }
            method
        }
        _ => "GET".to_string(),
    };
    init.set("method", method.as_str())?;

    let mut json_body = false;
    if let Some(value) = options
        .as_ref()
        .map(|obj| present(obj, "body"))
        .transpose()?
        .flatten()
    {
        let (body, is_json) = request_body(ctx, value)?;
        json_body = is_json;
        init.set("body", body)?;
    }
    let last_event_id = options
        .as_ref()
        .map(|obj| string_field(obj, "lastEventId"))
        .transpose()?
        .flatten();
    let headers = request_headers(options.as_ref(), json_body, last_event_id)?;
    let header_object = JSObject::new(ctx);
    for (name, value) in headers {
        header_object.set(name.as_str(), value)?;
    }
    init.set("headers", header_object)?;

    let reconnect = options
        .as_ref()
        .map(|obj| present(obj, "reconnect"))
        .transpose()?
        .flatten();
    init.set("reconnect", reconnect_option(ctx, reconnect, &method)?)?;

    let mut signal = None;
    if let Some(obj) = options.as_ref() {
        if let Some(ms) = ms_field(obj, "startTimeoutMs", "startTimeoutMs")? {
            init.set("requestTimeoutMs", ms)?;
        }
        if let Some(ms) = ms_field(obj, "idleTimeoutMs", "idleTimeoutMs")? {
            init.set("idleTimeoutMs", ms)?;
        }
        if let Some(value) = present(obj, "signal")? {
            let Some(found) = value.into_object() else {
                return Err(invalid("signal must be an AbortSignal"));
            };
            crate::task_object::validate_abort_signal(Some(&found))?;
            init.set("signal", found.clone())?;
            signal = Some(found);
        }
    }
    Ok((init, signal))
}

/// Open a server-sent event stream; it connects on the first read. Leaving a
/// `for await` early closes it, and `close()` ends iteration quietly. `Accept:
/// text/event-stream` goes unless `headers` sets `Accept`; reconnects send `Last-Event-ID`.
/// An error status or a response that is not an event stream fails at once.
/// Only a failed connection or a dropped stream retries: the count restarts once
/// a stream opens, and a server `retry:` sets the next delay within `maxDelayMs`.
///
/// @example
/// ```ts
/// const stream = lx.network.sse('https://api.example.com/chat', {
///   method: 'POST',
///   body: { prompt: 'Hello' },
/// });
/// for await (const { event, data } of stream) {
///   if (event === 'done') break;
///   console.log(data);
/// }
/// ```
///
/// @throws {E_INVALID_ARG} A URL that is not absolute http(s), or bad options (at the call).
/// @throws {E_PERMISSION_DENIED} The host does not let the lxapp reach the URL (on read).
/// @throws {E_NETWORK} An error status or a response that is not an event stream (`reason` `'serverErrorStatus'`, `data: { status, headers, body }` with at most 64 KiB of body), or a failed connection or dropped stream once retries are off or spent (`'connectionFailed'`), on read.
/// @throws {E_TIMEOUT} No response within `startTimeoutMs`, or no bytes within `idleTimeoutMs`, once retries are off or spent, or an `AbortSignal.timeout` fired (on read).
/// @throws {E_ABORT} `signal` was aborted (on read).
fn network_sse(ctx: JSContext, url: JSValue, options: Optional<JSValue>) -> JSResult<JSObject> {
    let url = crate::fs::read_url_argument(&url, API)?.trim().to_string();
    // Everything `Rong.SSE` would refuse is refused here, so its failures are the stream's own.
    url::Url::parse(&url).map_err(|error| invalid(format!("url '{url}' is not valid: {error}")))?;
    let (init, signal) = rong_options(&ctx, options.0)?;
    let helper: JSFunc = ctx.eval(Source::from_bytes(STREAM_JS))?;
    let fail_signal = signal.clone();
    let fail = JSFunc::new(
        &ctx,
        move |ctx: JSContext, error: JSValue| -> JSResult<()> {
            Err(stream_failure(&ctx, &error, fail_signal.as_ref()))
        },
    )?;
    let abort_signal = signal.clone();
    let aborted = JSFunc::new(&ctx, move |ctx: JSContext| -> JSResult<()> {
        Err(match abort_signal.as_ref() {
            Some(signal) => crate::task_object::signal_abort_error(&ctx, signal),
            None => crate::task_object::abort_error(),
        })
    })?;
    let signal = match signal {
        Some(signal) => signal.into_js_value(),
        None => JSValue::undefined(&ctx),
    };
    helper.call(None, (url, init, signal, fail, aborted))
}

/// `Rong.SSE`'s failure as an `LxError`; see `network_sse`'s `@throws`.
fn stream_failure(ctx: &JSContext, error: &JSValue, signal: Option<&JSObject>) -> RongJSError {
    let Some(error) = error.clone().into_object() else {
        return js_internal_error(format!("{API} failed"));
    };
    let field = |name: &str| error.get::<_, String>(name).ok();
    let code = field("code").unwrap_or_default();
    let message = field("message").unwrap_or_default();
    match code.as_str() {
        rong::error::E_TIMEOUT => js_timeout_error(message),
        rong::error::E_PERMISSION_DENIED => js_error_from_business_code_with_detail(3000, message),
        rong::error::E_ABORT => match signal {
            Some(signal) => crate::task_object::signal_abort_error(ctx, signal),
            None => crate::task_object::abort_error(),
        },
        rong::error::E_NETWORK | rong::error::E_IO => match field("reason").as_deref() {
            Some("http_status" | "content_type") => server_response_error(&error, message),
            _ => js_error_from_business_code_with_detail(5004, message),
        },
        _ => js_internal_error(message),
    }
}

/// `serverErrorStatus` with the refused response as `data`.
fn server_response_error(error: &JSObject, message: String) -> RongJSError {
    let host = host_error_from_business_code_with_detail(5003, message);
    let Ok(response) = error.get::<_, JSObject>("data") else {
        return host.into();
    };
    let mut data = BTreeMap::<String, ErrorData>::new();
    if let Ok(status) = response.get::<_, f64>("status") {
        data.insert("status".into(), (status as u16).into());
    }
    let mut headers = BTreeMap::<String, String>::new();
    if let Ok(object) = response.get::<_, JSObject>("headers")
        && let Ok(entries) = object.entries_as::<String, String>()
    {
        headers.extend(entries);
    }
    data.insert("headers".into(), headers.into());
    let mut body = response.get::<_, String>("body").unwrap_or_default();
    if body.len() > MAX_ERROR_BODY_BYTES {
        let mut end = MAX_ERROR_BODY_BYTES;
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        body.truncate(end);
    }
    data.insert("body".into(), body.into());
    host.with_data(data).into()
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace NetworkApi = crate::namespace::network(ctx)?;
        fn sse(
            ts_params = "url: string | URL, options?: SseOptions",
            ts_return = "SseStream"
        ) = network_sse;
    }
}

#[cfg(test)]
mod tests {
    use rong::{JSEngine, JSFunc, Source};
    use serde_json::{Value, json};

    /// A `Rong.SSE` stand-in: `script` sets `globalThis.plan` to the events
    /// or failure the next stream plays; every construction is recorded.
    const FAKE_RONG: &str = r#"
      globalThis.made = [];
      globalThis.plan = { events: [] };
      const fail = (shape) => Object.assign(new Error(shape.message || 'failed'), shape);
      globalThis.Rong = { SSE: class {
        constructor(url, init) {
          const { signal, ...options } = init;
          made.push({ url, options, signal: signal !== undefined });
          if (plan.construct) throw fail(plan.construct);
          this.events = plan.events.slice();
          this.error = plan.error;
          this.closed = false;
        }
        close() { this.closed = true; made[made.length - 1].closed = true; }
        async next() {
          if (this.closed) return { done: true, value: undefined };
          if (this.events.length > 0) return { done: false, value: this.events.shift() };
          if (this.error) throw fail(this.error);
          return { done: true, value: undefined };
        }
      } };
      globalThis.signal = (aborted) => ({ aborted, addEventListener() {}, removeEventListener() {} });
      globalThis.shape = (error) => ({ code: error.code, reason: error.reason, data: error.data, lx: error instanceof globalThis[Symbol.for('lingxia.LxError')] });
    "#;

    fn run(script: &str) -> Value {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        crate::errors::init(&ctx).unwrap();
        let sse = JSFunc::new(&ctx, super::network_sse).unwrap();
        ctx.global().set("sse", sse).unwrap();
        ctx.eval::<()>(Source::from_bytes(FAKE_RONG)).unwrap();
        let local = tokio::task::LocalSet::new();
        let out = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(
                local.run_until(ctx.eval_async::<String>(Source::from_bytes(format!(
                    "(async () => JSON.stringify(await (async () => {{ {script} }})()))()"
                )))),
            )
            .unwrap();
        serde_json::from_str(&out).unwrap()
    }

    #[test]
    fn options_become_the_rong_request() {
        let out = run(r#"
          const post = sse('https://a.test/chat', {
            method: 'post', body: { q: 1 }, startTimeoutMs: 5000, idleTimeoutMs: 200,
            lastEventId: 'e9', headers: { 'last-event-id': 'old', 'X-A': 'b' },
          });
          await post.next();
          // A `URL` is read on `href`.
          await sse({ href: 'https://a.test/feed' }, { reconnect: { baseDelayMs: 5, maxDelayMs: 50, maxRetries: 3 } }).next();
          await sse('https://a.test/raw', { method: 'PUT', body: 'x=1', headers: { 'content-type': 'text/plain' }, reconnect: true }).next();
          await sse('https://a.test/plain').next();
          return made.map((m) => [m.url, m.options]);
        "#);
        assert_eq!(
            out,
            json!([
                ["https://a.test/chat", {
                    "method": "POST", "body": "{\"q\":1}",
                    "headers": { "X-A": "b", "Content-Type": "application/json", "Last-Event-ID": "e9" },
                    "reconnect": { "enabled": false }, "requestTimeoutMs": 5000, "idleTimeoutMs": 200,
                }],
                ["https://a.test/feed", {
                    "method": "GET", "headers": {},
                    "reconnect": { "enabled": true, "baseDelayMs": 5, "maxDelayMs": 50, "maxRetries": 3 },
                }],
                ["https://a.test/raw", {
                    "method": "PUT", "body": "x=1", "headers": { "content-type": "text/plain" },
                    "reconnect": { "enabled": true },
                }],
                ["https://a.test/plain", { "method": "GET", "headers": {}, "reconnect": { "enabled": true } }],
            ])
        );
    }

    #[test]
    fn bad_arguments_throw_at_the_call() {
        let out = run(r#"
          const codes = [];
          for (const args of [
            [{ url: 'https://a.test' }], ['/relative'], ['ftp://a.test/x'],
            ['https://a.test', { method: 'NOT A METHOD' }], ['https://a.test', { startTimeoutMs: -1 }],
            ['https://a.test', { idleTimeoutMs: 'soon' }], ['https://a.test', { reconnect: 'yes' }],
            ['https://a.test', { reconnect: { maxRetries: 1.5 } }], ['https://a.test', { body: () => 1 }],
            ['https://a.test', { headers: { a: 1 } }], ['https://a.test', { signal: {} }], ['https://a.test', 'x'],
            ['https://a.test', { headers: { 'a b': 'x' } }], ['https://a.test', { headers: { a: 'x\ny' } }],
            ['https://a.test', { lastEventId: 'caf\u00e9' }], ['https://a b.test/s'],
          ]) {
            try { sse(...args); codes.push('none'); } catch (e) { codes.push(e.code); }
          }
          return { codes, made: made.length };
        "#);
        assert_eq!(out["made"], 0);
        assert!(
            out["codes"]
                .as_array()
                .unwrap()
                .iter()
                .all(|code| code == "E_INVALID_ARG"),
            "{out}"
        );
    }

    #[test]
    fn the_stream_connects_on_first_read_and_ends_quietly() {
        let out = run(r#"
          plan = { events: [{ type: 'message', data: 'a', id: '' }, { type: 'tick', data: 'b', id: '7' }, { type: 'message', data: 'c', id: '8' }] };
          const stream = sse('https://a.test/s');
          const before = made.length;
          const seen = [];
          for await (const message of stream) { seen.push(message); if (seen.length === 2) break; }
          const brokeClosed = made[0].closed === true;
          const after = await stream.next();
          const unopened = sse('https://a.test/never');
          unopened.close();
          const closedFirst = await unopened.next();
          return { before, seen, brokeClosed, after: after.done, closedFirst: closedFirst.done, made: made.length, url: stream.url };
        "#);
        assert_eq!(
            out,
            json!({
                "before": 0,
                "seen": [{ "event": "message", "data": "a" }, { "event": "tick", "data": "b", "id": "7" }],
                "brokeClosed": true, "after": true, "closedFirst": true, "made": 1, "url": "https://a.test/s",
            })
        );
    }

    #[test]
    fn failures_become_lx_errors() {
        let out = run(r#"
          const failure = async (next, options) => {
            plan = next;
            try { for await (const _ of sse('https://a.test/f', options)) {} return 'ended'; }
            catch (e) { return shape(e); }
          };
          return {
            status: await failure({ events: [], error: { code: 'E_NETWORK', reason: 'http_status', data: { status: 503, statusText: 'Unavailable', headers: { 'retry-after': '5' }, body: 'busy', bodyTruncated: false } } }),
            type: await failure({ events: [], error: { code: 'E_NETWORK', reason: 'content_type', data: { status: 200, statusText: 'OK', headers: { 'content-type': 'text/html' }, body: '<p>', bodyTruncated: false } } }),
            dropped: await failure({ events: [{ type: 'message', data: 'x', id: '' }], error: { code: 'E_NETWORK', reason: 'stream_failed' } }),
            timeout: await failure({ events: [], error: { code: 'E_TIMEOUT', reason: 'idle_timeout' } }),
            denied: await failure({ construct: { code: 'E_PERMISSION_DENIED', reason: 'access_denied' } }),
            aborted: await failure({ events: [] }, { signal: signal(true) }),
          };
        "#);
        assert_eq!(
            out["status"],
            json!({ "code": "E_NETWORK", "reason": "serverErrorStatus", "lx": true,
                    "data": { "status": 503, "headers": { "retry-after": "5" }, "body": "busy" } })
        );
        assert_eq!(out["type"]["reason"], "serverErrorStatus");
        assert_eq!(out["type"]["data"]["headers"]["content-type"], "text/html");
        assert_eq!(
            out["dropped"],
            json!({ "code": "E_NETWORK", "reason": "connectionFailed", "lx": true })
        );
        assert_eq!(out["timeout"]["code"], "E_TIMEOUT");
        assert_eq!(out["denied"]["code"], "E_PERMISSION_DENIED");
        assert_eq!(out["aborted"]["code"], "E_ABORT");
    }

    #[test]
    fn an_abort_during_a_read_rejects_it() {
        let out = run(r#"
          let release;
          const gate = new Promise((resolve) => { release = resolve; });
          const controller = { aborted: false, addEventListener() {}, removeEventListener() {} };
          Rong.SSE.prototype.next = async function () { await gate; return { done: true, value: undefined }; };
          const stream = sse('https://a.test/a', { signal: controller });
          const pending = stream.next().then(() => 'resolved', (e) => e.code);
          await Promise.resolve();
          controller.aborted = true;
          release();
          return { read: await pending, signalPassed: made[0].signal };
        "#);
        assert_eq!(out, json!({ "read": "E_ABORT", "signalPassed": true }));
    }
}
