//! Logic runtime native route dispatch (`globalThis.__lingxiaNative`).
//!
//! Backs `.lingxia/native.logic.ts` (`import { native } from '@lingxia/native'` and `page.native`):
//! - `invoke(route, input?, pageId?, fn?)` -> `Promise<R>`; `fn` reaches a `LogicFunction` argument
//! - `invokeSync(route, input?, pageId?)` -> `R` (runs directly on the Logic JS thread)
//! - `stream(route, input?, options?, pageId?)` -> `NativeTask<E, R>` (async iterable + `result` + `cancel()`)
//! - `channel(route, input?, pageId?)` -> `Promise<NativeChannel<In, Out>>`
//! - `clearPageState(pageId)` -> cancels in-flight `page.native` calls & drops `PageState<T>`
//!
//! Authority is always derived from `LxApp::from_ctx(&ctx)` and checked against each route's
//! `RouteAudience` policy; callers cannot spoof session authority or another lxapp's page id.
//! Async handlers run on the host runtime, never on the Logic thread.

use std::sync::{Arc, Mutex};

use futures::StreamExt;
use lxapp::host::{self, ChannelContext, HostInvocationContext, HostOutput, HostStreamItem};
use rong::function::Optional;
use rong::{HostError, JSContext, JSFunc, JSObject, JSResult, JSValue, Source};
use tokio::sync::{mpsc, oneshot};

use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};

fn js_value_to_json(ctx: &JSContext, value: Option<JSValue>) -> JSResult<Option<String>> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_undefined() {
        return Ok(None);
    }
    let json_global: JSObject = ctx.global().get("JSON")?;
    let stringify: JSFunc = json_global.get("stringify")?;
    let out: Option<String> = stringify
        .call(None, (value,))
        .map_err(|e| js_invalid_parameter_error(format!("native input is not JSON: {e}")))?;
    Ok(out)
}

fn json_to_js_value(ctx: &JSContext, json: Option<&str>) -> JSResult<JSValue> {
    let Some(json) = json.filter(|json| !json.is_empty()) else {
        return Ok(JSValue::undefined(ctx));
    };
    let json_global: JSObject = ctx.global().get("JSON")?;
    let parse: JSFunc = json_global.get("parse")?;
    parse.call(None, (json,))
}

async fn invoke(
    ctx: JSContext,
    route: String,
    input: Optional<JSValue>,
    page_id: Optional<String>,
    function: Optional<JSFunc>,
) -> JSResult<JSValue> {
    let mut invocation = HostInvocationContext::for_logic_context_with_page(&ctx, page_id.0)?;
    // A route's `LogicFunction` argument: the function stays here, the route gets a handle.
    if let Some(function) = function.0 {
        invocation = invocation.with_logic_function(&ctx, function)?;
    }
    let handler = host::lookup_host_for_caller(&route, invocation.caller()).ok_or_else(|| {
        HostError::new(
            rong::error::E_NOT_FOUND,
            format!("native route '{route}' is not registered or not authorized"),
        )
    })?;
    let payload = js_value_to_json(&ctx, input.0)?;
    let (cancel, guard) = host::track_page_call(&invocation);
    let output = host::__native::spawn(async move {
        let _guard = guard;
        handler.call(invocation, payload, cancel).await
    })
    .await
    .map_err(|e| js_internal_error(format!("native route '{route}' did not finish: {e}")))?
    .map_err(js_error)?;
    match output {
        HostOutput::Json(json) => json_to_js_value(&ctx, Some(&json)),
        HostOutput::Stream(_) => Err(js_internal_error(format!(
            "native route '{route}' returned a stream; call it as a stream route"
        ))),
    }
}

fn invoke_sync(
    ctx: JSContext,
    route: String,
    input: Optional<JSValue>,
    page_id: Optional<String>,
) -> JSResult<JSValue> {
    let invocation = HostInvocationContext::for_logic_context_with_page(&ctx, page_id.0)?;
    let payload = js_value_to_json(&ctx, input.0)?;
    let output = host::dispatch_host_call_sync_from_logic(&ctx, &route, invocation, payload)
        .map_err(js_error)?;
    match output {
        HostOutput::Json(json) => json_to_js_value(&ctx, Some(&json)),
        HostOutput::Stream(_) => Err(js_internal_error(format!(
            "sync native route '{route}' cannot return a stream"
        ))),
    }
}

/// Clears one of the caller's own live pages; any other id is ignored.
fn clear_page_state(ctx: JSContext, page_id: String) -> JSResult<()> {
    let invocation = HostInvocationContext::for_logic_context_with_page(&ctx, Some(page_id))?;
    if let Some(page_id) = invocation.page_id() {
        host::clear_page_state(page_id);
    }
    Ok(())
}

/// Starts a `#[lingxia::native(..., stream)]` route and returns a standard `NativeTask<E, R>`
/// (async iterable yielding events and returning the final result, plus `.result` and `.cancel()`).
fn stream(
    ctx: JSContext,
    route: String,
    input: Optional<JSValue>,
    options: Optional<JSObject>,
    page_id: Optional<String>,
) -> JSResult<JSObject> {
    let invocation = HostInvocationContext::for_logic_context_with_page(&ctx, page_id.0)?;
    let handler = host::lookup_host_for_caller(&route, invocation.caller()).ok_or_else(|| {
        HostError::new(
            rong::error::E_NOT_FOUND,
            format!("native stream route '{route}' is not registered or not authorized"),
        )
    })?;
    let payload = js_value_to_json(&ctx, input.0)?;
    let (page_cancel, page_guard) = host::track_page_call(&invocation);
    let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
    let cancel_slot = Arc::new(Mutex::new(Some(cancel_tx)));
    let (handler_cancel_tx, handler_cancel) = oneshot::channel::<()>();
    // `task.cancel()` and page removal both cancel the handler.
    host::__native::spawn(async move {
        let _ = futures::future::select(cancel_rx, page_cancel).await;
        let _ = handler_cancel_tx.send(());
    });

    let (ev_tx, ev_rx) = mpsc::unbounded_channel::<Result<HostStreamItem, lingxia_error::Error>>();
    let ev_rx = Arc::new(tokio::sync::Mutex::new(ev_rx));

    host::__native::spawn(async move {
        let _guard = page_guard;
        match handler.call(invocation, payload, handler_cancel).await {
            Ok(HostOutput::Stream(mut stream)) => {
                let mut sent_return = false;
                while let Some(item) = stream.next().await {
                    if matches!(item, Ok(HostStreamItem::Return(_))) {
                        sent_return = true;
                    }
                    if ev_tx.send(item).is_err() {
                        break;
                    }
                }
                if !sent_return {
                    let _ = ev_tx.send(Ok(HostStreamItem::Return("null".to_string())));
                }
            }
            Ok(HostOutput::Json(json)) => {
                let _ = ev_tx.send(Ok(HostStreamItem::Return(json)));
            }
            Err(err) => {
                let _ = ev_tx.send(Err(err));
            }
        }
    });

    // Build a JS-side `NativeTask` backed by `__next()` and `__cancel()` primitives so
    // `for await`, `return yield*`, `.result`, `.cancel()`, and `{ signal }` share one state machine.
    let cancel_for_js = Arc::clone(&cancel_slot);
    let cancel_fn = JSFunc::new(&ctx, move || -> JSResult<()> {
        if let Some(tx) = cancel_for_js
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            let _ = tx.send(());
        }
        Ok(())
    })?;

    let rx_for_next = Arc::clone(&ev_rx);
    let next_fn = JSFunc::new(&ctx, move |ctx: JSContext| {
        let rx_arc = Arc::clone(&rx_for_next);
        async move {
            let mut rx = rx_arc.lock().await;
            let obj = JSObject::new(&ctx);
            match rx.recv().await {
                Some(Ok(HostStreamItem::Event(json))) => {
                    obj.set("kind", "event")?;
                    obj.set("value", json_to_js_value(&ctx, Some(&json))?)?;
                }
                Some(Ok(HostStreamItem::Return(json))) => {
                    obj.set("kind", "return")?;
                    obj.set("value", json_to_js_value(&ctx, Some(&json))?)?;
                }
                Some(Err(err)) => {
                    return Err(js_error(err));
                }
                None => {
                    obj.set("kind", "return")?;
                    obj.set("value", JSValue::undefined(&ctx))?;
                }
            }
            Ok::<JSObject, rong::RongJSError>(obj)
        }
    })?;

    let signal_rejection = JSFunc::new(
        &ctx,
        |ctx: JSContext, signal: JSObject| -> JSResult<JSValue> {
            Ok(crate::task_object::signal_abort_error(&ctx, &signal).into_catch_value(&ctx))
        },
    )?;
    let helper: JSFunc = ctx.eval(Source::from_bytes(TASK_WRAPPER_JS))?;
    let opts_val = match options.0 {
        Some(o) => o.into_js_value(),
        None => JSValue::undefined(&ctx),
    };
    let task: JSObject = helper.call(None, (next_fn, cancel_fn, opts_val, signal_rejection))?;
    Ok(task)
}

// A cancel the signal started rejects as the signal's own rejection (`E_TIMEOUT` for
// `AbortSignal.timeout`); `cancel()` keeps the route's `E_ABORT`.
const TASK_WRAPPER_JS: &str = r#"(function(pullNext, doCancel, options, signalRejection) {
  let canceled = null;
  const cancelBy = (by) => { if (canceled === null) canceled = by; doCancel(); };
  if (options && options.signal) {
    const signal = options.signal;
    if (signal.aborted) cancelBy(signal);
    else signal.addEventListener("abort", () => cancelBy(signal), { once: true });
  }
  const queue = [];
  let settled = false;
  let failed = false;
  let claimed = false;
  let left = false;
  let outcome;
  let failure;
  let wake = null;
  let resolveResult, rejectResult;
  const result = new Promise((res, rej) => { resolveResult = res; rejectResult = rej; });
  const notify = () => { const fn = wake; wake = null; if (fn) fn(); };

  (async () => {
    try {
      while (true) {
        const item = await pullNext();
        if (item.kind === "event") {
          queue.push(item.value);
          notify();
        } else {
          outcome = item.value;
          settled = true;
          resolveResult(outcome);
          notify();
          break;
        }
      }
    } catch (err) {
      failure = canceled && canceled !== true && err && err.code === "E_ABORT" ? signalRejection(canceled) : err;
      failed = true;
      settled = true;
      rejectResult(failure);
      // The iterator hands the failure to whoever reads it. A cancel is the caller's own doing, a
      // signal that ran out is not.
      const byCaller = canceled && failure && failure.code === "E_ABORT";
      if (byCaller || (claimed && !left)) result.catch(() => {});
      notify();
    }
  })();

  return {
    result,
    cancel() { cancelBy(true); },
    [Symbol.asyncIterator]() {
      if (claimed) throw new Error("A task has one progress consumer");
      claimed = true;
      return {
        async next() {
          while (true) {
            if (queue.length > 0) return { done: false, value: queue.shift() };
            if (settled) {
              left = true;
              if (failed) throw failure;
              return { done: true, value: outcome };
            }
            await new Promise((r) => { wake = r; });
          }
        },
        async return() {
          if (!left && !settled) cancelBy(true);
          left = true;
          return { done: true, value: undefined };
        },
      };
    },
  };
})"#;

/// Opens a `#[lingxia::native(..., channel)]` route from Logic and returns a `NativeChannel`.
async fn open_channel(
    ctx: JSContext,
    route: String,
    input: Optional<JSValue>,
    page_id: Optional<String>,
) -> JSResult<JSObject> {
    let invocation = HostInvocationContext::for_logic_context_with_page(&ctx, page_id.0)?;
    let handler =
        host::lookup_channel_for_caller(&route, invocation.caller()).ok_or_else(|| {
            HostError::new(
                rong::error::E_NOT_FOUND,
                format!("native channel route '{route}' is not registered or not authorized"),
            )
        })?;
    let payload = js_value_to_json(&ctx, input.0)?;
    let (channel_ctx, inbound_tx, outbound_rx) =
        ChannelContext::<host::JsonValue, host::JsonValue>::for_logic(format!(
            "logic-ch-{}",
            uuid::Uuid::new_v4()
        ));
    if invocation.page_id().is_some() {
        // A `page.native` channel closes when its page is removed.
        let (page_cancel, page_guard) = host::track_page_call(&invocation);
        let close_on_unload = inbound_tx.clone();
        host::__native::spawn(async move {
            let _guard = page_guard;
            if page_cancel.await.is_ok() {
                close_on_unload.send_close(Some(lingxia_error::Error::aborted("page unloaded")));
            }
        });
    }
    handler.on_open(invocation, channel_ctx, payload);

    let outbound_rx = Arc::new(tokio::sync::Mutex::new(outbound_rx));
    let send_tx = inbound_tx.clone();
    let send_fn = JSFunc::new(
        &ctx,
        move |ctx: JSContext, payload: JSValue| -> JSResult<()> {
            let json = js_value_to_json(&ctx, Some(payload))?.unwrap_or_else(|| "null".to_string());
            send_tx.send_data(json);
            Ok(())
        },
    )?;

    let close_tx = inbound_tx;
    let close_fn = JSFunc::new(&ctx, move |error: Optional<String>| -> JSResult<()> {
        let error = error
            .0
            .map(|json| serde_json::from_str::<lingxia_error::Error>(&json))
            .transpose()
            .map_err(|e| js_invalid_parameter_error(format!("close error: {e}")))?;
        close_tx.send_close(error);
        Ok(())
    })?;

    let pull_rx = Arc::clone(&outbound_rx);
    let pull_fn = JSFunc::new(&ctx, move |ctx: JSContext| {
        let rx_arc = Arc::clone(&pull_rx);
        async move {
            let mut rx = rx_arc.lock().await;
            let obj = JSObject::new(&ctx);
            match rx.recv().await {
                Some(host::LogicChannelOutbound::Data(json)) => {
                    obj.set("kind", "data")?;
                    obj.set("value", json_to_js_value(&ctx, Some(&json))?)?;
                }
                Some(host::LogicChannelOutbound::Close { error }) => {
                    obj.set("kind", "close")?;
                    if let Some(error) = error {
                        let json = serde_json::to_string(&error)
                            .map_err(|e| js_internal_error(e.to_string()))?;
                        obj.set("error", json_to_js_value(&ctx, Some(&json))?)?;
                    }
                }
                None => {
                    obj.set("kind", "close")?;
                }
            }
            Ok::<JSObject, rong::RongJSError>(obj)
        }
    })?;

    let helper: JSFunc = ctx.eval(Source::from_bytes(CHANNEL_WRAPPER_JS))?;
    let ch: JSObject = helper.call(None, (send_fn, close_fn, pull_fn))?;
    Ok(ch)
}

const CHANNEL_WRAPPER_JS: &str = r#"(function(doSend, doClose, pullNext) {
  const LxError = globalThis[Symbol.for('lingxia.LxError')];
  // Built as the host builds its errors: the fields are set after, so no code check runs.
  const lxError = (failure) => {
    const error = new LxError(String(failure.message || failure.code));
    error.code = failure.code;
    if (failure.code === 'E_ABORT') error.name = 'AbortError';
    else if (failure.code === 'E_TIMEOUT') error.name = 'TimeoutError';
    if (failure.reason != null) error.reason = failure.reason;
    if (failure.data !== undefined) error.data = failure.data;
    return Object.freeze(error);
  };
  const listeners = new Set(), offs = new Set();
  let ended = false, settle;
  const closed = new Promise((resolve) => { settle = resolve; });
  const finish = (failure) => {
    if (ended) return;
    ended = true;
    for (const off of [...offs]) off();
    settle(Object.freeze(failure == null ? {} : { error: lxError(failure) }));
  };
  (async () => {
    while (!ended) {
      const item = await pullNext();
      if (item.kind === "data") {
        for (const listener of [...listeners]) listener(item.value);
      } else {
        finish(item.error);
        break;
      }
    }
  })();
  return Object.freeze({
    closed,
    send(payload) {
      if (ended) throw lxError({ code: 'BRIDGE_STREAM_CLOSED', message: 'Channel is closed' });
      doSend(payload);
    },
    onData(listener, options) {
      const signal = options && options.signal;
      if (ended || (signal && signal.aborted)) return () => {};
      const off = () => {
        listeners.delete(listener);
        offs.delete(off);
        signal?.removeEventListener?.('abort', off);
      };
      listeners.add(listener);
      offs.add(off);
      if (signal) signal.addEventListener('abort', off, { once: true });
      return off;
    },
    close(error) {
      if (ended) return;
      const wire = error == null ? undefined : {
        code: String(error.code ?? "E_INTERNAL"), message: String(error.message ?? ""),
        reason: error.reason, data: error.data,
      };
      finish(wire);
      doClose(wire === undefined ? undefined : JSON.stringify(wire));
    },
  });
})"#;

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    let bridge = JSObject::new(ctx);
    bridge.set("invoke", JSFunc::new(ctx, invoke)?)?;
    bridge.set("invokeSync", JSFunc::new(ctx, invoke_sync)?)?;
    bridge.set("stream", JSFunc::new(ctx, stream)?)?;
    bridge.set("channel", JSFunc::new(ctx, open_channel)?)?;
    bridge.set("clearPageState", JSFunc::new(ctx, clear_page_state)?)?;
    ctx.global().set("__lingxiaNative", bridge)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_object::tests::unhandled_after;
    use rong::JSEngine;

    /// `open(steps)` is the task of a route that sends each step, fails with an `E_*` one, and at
    /// its end waits for a cancel, which it answers with `ends`.
    const ROUTE: &str = r#"
      const failure = (code) => Object.assign(new Error(code), { code });
      globalThis.open = (steps, options, ends = 'E_ABORT') => {
        let cancel;
        const canceled = new Promise((_, reject) => { cancel = () => reject(failure(ends)); });
        canceled.catch(() => {});
        const pull = () => {
          const step = steps.shift();
          if (step === undefined) return canceled;
          return String(step).startsWith('E_')
            ? Promise.reject(failure(step))
            : Promise.resolve({ kind: 'event', value: step });
        };
        return wrapper(pull, cancel, options, (signal) => failure(signal.code));
      };
      // A signal that says `code` once it is over.
      globalThis.until = (code) => {
        const heard = [];
        return { code, addEventListener: (_, listener) => heard.push(listener), end: () => heard.forEach((f) => f()) };
      };
      globalThis.read = async (task) => {
        const seen = [];
        try { for await (const step of task) seen.push(step); } catch (error) { seen.push(error.code); }
        return seen.join();
      };"#;

    #[test]
    fn a_failed_stream_is_reported_only_when_nobody_was_told() {
        for (what, script, answer, reported) in [
            (
                "result alone",
                "open([1, 'E_IO']).result.catch((error) => error.code)",
                "E_IO",
                "[]",
            ),
            (
                "the iterator alone",
                "read(open([1, 'E_IO']))",
                "1,E_IO",
                "[]",
            ),
            (
                "an action that hands it on",
                "read((async function* () { return yield* open([1, 'E_IO']); })())",
                "1,E_IO",
                "[]",
            ),
            (
                "both",
                "(async () => { const task = open([1, 'E_IO']); const seen = await read(task); \
                 return seen + ' ' + await task.result.catch((error) => error.code); })()",
                "1,E_IO E_IO",
                "[]",
            ),
            (
                "left early",
                "(async () => { for await (const step of open([1])) break; return 'left'; })()",
                "left",
                "[]",
            ),
            (
                "left early, and it failed for another reason",
                "(async () => { for await (const step of open([1], undefined, 'E_IO')) break; return 'left'; })()",
                "left",
                r#"["E_IO"]"#,
            ),
            (
                "nobody",
                "(async () => { open([1, 'E_IO']); return 'gone'; })()",
                "gone",
                r#"["E_IO"]"#,
            ),
            (
                "canceled, and nobody",
                "(async () => { open([1]).cancel(); return 'gone'; })()",
                "gone",
                "[]",
            ),
            (
                "canceled still tells",
                "(async () => { const task = open([1]); task.cancel(); return read(task); })()",
                "1,E_ABORT",
                "[]",
            ),
            (
                "a signal that ran out",
                "(async () => { const signal = until('E_TIMEOUT'); const task = open([1], { signal }); \
                 signal.end(); return read(task); })()",
                "1,E_TIMEOUT",
                "[]",
            ),
            (
                "a signal that ran out, and nobody",
                "(async () => { const signal = until('E_TIMEOUT'); open([1], { signal }); \
                 signal.end(); return 'gone'; })()",
                "gone",
                r#"["E_TIMEOUT"]"#,
            ),
            (
                "a signal aborted by hand, and nobody",
                "(async () => { const signal = until('E_ABORT'); open([1], { signal }); \
                 signal.end(); return 'gone'; })()",
                "gone",
                "[]",
            ),
        ] {
            let runtime = <rong::RongJS as JSEngine>::runtime();
            let ctx = runtime.context();
            let wrapper: JSFunc = ctx.eval(Source::from_bytes(TASK_WRAPPER_JS)).unwrap();
            ctx.global().set("wrapper", wrapper).unwrap();
            ctx.eval::<()>(Source::from_bytes(ROUTE)).unwrap();
            let Some(got) = unhandled_after(&runtime, &ctx, script) else {
                return;
            };
            assert_eq!(got, (answer.to_string(), reported.to_string()), "{what}");
        }
    }
}
