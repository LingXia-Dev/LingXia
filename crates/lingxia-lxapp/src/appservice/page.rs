use crate::PageLifecycleEvent;
use crate::bridge::{
    BRIDGE_MALFORMED_MESSAGE, BRIDGE_METHOD_NOT_FOUND, BRIDGE_STREAM_CLOSED,
    BRIDGE_TOPIC_NOT_FOUND, OutboundContext, PageBridge, Payload, RpcError, SessionWorkId,
    ViewTransport,
};
use crate::error;
use crate::lxapp::LxApp;
use crate::page::PageInstance;
use crate::warn;
use lingxia_error::code;
#[cfg(feature = "webview")]
use lingxia_webview::{DocumentGeneration, DocumentOutboundGate};
use rong::{
    Class, JSContext, JSFunc, JSObject, JSResult, JSSymbol, JSValue, JsonToJSValue, RongJSError,
    Source, error::HostError, function::Optional, js_class, js_method,
};
use rong_event::EventEmitter;
use serde_json::value::RawValue;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::rc::Rc;
use tokio::sync::{Mutex, oneshot, watch};

const ASYNC_ITERATOR_RETURN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);

type LifecycleQueue = Rc<RefCell<std::collections::VecDeque<(PageLifecycleEvent, Option<String>)>>>;

/// What a retired service still owes its page: the `onUnload` queued just
/// before retirement. Navigation queues it and terminates in the same turn,
/// ahead of the pump, and pages rely on it to stop their polls and timers.
fn retain_owed_unload(
    queue: &mut std::collections::VecDeque<(PageLifecycleEvent, Option<String>)>,
) {
    queue.retain(|(event, _)| *event == PageLifecycleEvent::OnUnload);
    queue.truncate(1);
}

/// The event the lifecycle pump runs next, or `None` when it should stop.
fn next_lifecycle_event(
    queue: &mut std::collections::VecDeque<(PageLifecycleEvent, Option<String>)>,
    terminated: bool,
) -> Option<(PageLifecycleEvent, Option<String>)> {
    if terminated {
        retain_owed_unload(queue);
    }
    queue.pop_front()
}

/// A page service's own JS object, shared by every clone of the service.
///
/// On some engines a JS value held by native code is a GC root, and the
/// service's JS object holds itself here. Until [`PageSvc::release_js`]
/// empties it, the page — and, through its object, the whole Logic context —
/// can never be collected.
#[derive(Clone)]
struct PageObject(Rc<RefCell<Option<JSObject>>>);

impl PageObject {
    fn new(object: JSObject) -> Self {
        Self(Rc::new(RefCell::new(Some(object))))
    }

    fn get(&self) -> Option<JSObject> {
        self.0.borrow().clone()
    }

    fn require(&self) -> JSResult<JSObject> {
        self.get().ok_or_else(|| {
            HostError::new(rong::error::E_INTERNAL, "page service was released").into()
        })
    }

    fn set(&self, object: JSObject) {
        *self.0.borrow_mut() = Some(object);
    }

    fn take(&self) -> Option<JSObject> {
        self.0.borrow_mut().take()
    }
}

#[js_class(clone)]
pub struct PageSvc {
    /// Lifecycle hooks by name; runtime calls only, never reachable from the View.
    hooks: HashMap<String, JSFunc>,
    /// The page's `actions`: the whole View-callable surface, called with `this` undefined.
    actions: HashMap<String, JSFunc>,
    this: PageObject,

    pub(crate) page: PageInstance,
    event_emitter: EventEmitter,

    // state of PageSvc
    state: Rc<Mutex<PageSvcState>>,

    /// Lifecycle handlers run off the worker pump, but a page's events must
    /// still execute in dispatch order (onLoad → onShow → onReady). Each
    /// event enqueues here and a single drainer runs the queue FIFO.
    lifecycle_queue: LifecycleQueue,
    lifecycle_pump_running: Rc<Cell<bool>>,

    sensors: std::sync::Arc<std::sync::Mutex<lingxia_platform::sensors::PageSensors>>,

    /// Set when TerminatePage retires this service. Queued and in-flight
    /// lifecycle handlers may resume afterwards; they must not reach the
    /// (possibly rebuilt) document through the shared PageInstance.
    terminated: Rc<Cell<bool>>,
}

struct PageSvcState {
    callback: HashMap<String, JSFunc>,
    state_callback: HashMap<u64, StateCallback>,
    state_rev: u64,
    /// True until this document receives its bridge-ready snapshot of live data.
    initial_snapshot_pending: bool,
    channels: HashMap<ChannelKey, ChannelState>,
    next_channel_token: u64,
    active_session_work: Option<SessionWorkId>,
    work_cancellations: HashMap<SessionWorkId, watch::Sender<bool>>,
    /// Monotonic guard for backend queue races: an old Begin must never
    /// overwrite a successor after cancellation/recreation.
    max_seen_session_work: Option<SessionWorkId>,
}

/// What a `_setData` callback reports back to `Page.js`. The callback fires on
/// every terminal path, so the status is what separates "the View applied this"
/// from "this write will never arrive" — `flush()` resolves only on the first
/// two.
const STATE_ACKED: &str = "acked";
/// Pre-ready: the ops are dropped, but `this.data` already holds them and the
/// bridge-ready snapshot serializes live data, so the View still gets them.
const STATE_DEFERRED: &str = "deferred";
/// Terminated, departing, superseded, cancelled, or refused by the view.
const STATE_DROPPED: &str = "dropped";

/// A `setData` batch as its View takes it.
enum PatchOps {
    Typed(Vec<crate::GpuPatchOp>),
    Frame(Box<RawValue>),
}

struct StateCallback {
    callback: JSFunc,
    work_id: Option<SessionWorkId>,
    outbound: Option<OutboundContext>,
    sent_us: u64,
}

#[derive(Clone)]
struct CallbackWork {
    work_id: Option<SessionWorkId>,
    outbound: Option<OutboundContext>,
}

tokio::task_local! {
    /// Credentials attached to one document-originated JavaScript invocation.
    /// Rong keeps this task alive while `call_async` awaits a returned Promise.
    static DOCUMENT_CALLBACK_WORK: CallbackWork;
}

pub(crate) async fn with_document_callback_work<F>(
    work_id: Option<SessionWorkId>,
    outbound: Option<OutboundContext>,
    future: F,
) -> F::Output
where
    F: Future,
{
    DOCUMENT_CALLBACK_WORK
        .scope(CallbackWork { work_id, outbound }, future)
        .await
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct ChannelKey {
    work_id: SessionWorkId,
    id: String,
}

fn active_work_matches<Work: Eq>(active: Option<Work>, candidate: Option<Work>) -> bool {
    candidate.is_some_and(|candidate| active == Some(candidate))
}

fn cancel_active_work<Work: Eq>(active: Option<Work>, cancelled: Work) -> Option<Work> {
    if active.as_ref().is_some_and(|active| active == &cancelled) {
        None
    } else {
        active
    }
}

fn accepts_begin_work(max_seen: Option<SessionWorkId>, candidate: SessionWorkId) -> bool {
    max_seen.is_none_or(|seen| candidate.is_newer_than(seen))
}

struct ChannelState {
    token: u64,
    cancel_tx: watch::Sender<bool>,
    tail: Option<oneshot::Receiver<()>>,
    /// The channel object's own dispatchers, which it installs as it is made.
    listeners: Rc<RefCell<ChannelListeners>>,
    outbound_seq: u64,
    /// Captured at channel creation. A channel must never consult a later
    /// handshake when its JS callback eventually emits a frame.
    outbound: Option<OutboundContext>,
}

#[derive(Default)]
struct ChannelListeners {
    on_data: Option<JSFunc>,
    on_close: Option<JSFunc>,
}

struct ChannelTurn {
    token: u64,
    work_id: SessionWorkId,
    outbound: Option<OutboundContext>,
    previous: Option<oneshot::Receiver<()>>,
    cancel_rx: watch::Receiver<bool>,
    _cancel_tx: watch::Sender<bool>,
    done_tx: Option<oneshot::Sender<()>>,
}

impl ChannelTurn {
    async fn wait(&mut self) -> bool {
        if *self.cancel_rx.borrow() {
            return false;
        }
        let Some(mut previous) = self.previous.take() else {
            return true;
        };
        tokio::select! {
            biased;
            _ = &mut previous => !*self.cancel_rx.borrow(),
            changed = self.cancel_rx.changed() => changed.is_ok() && !*self.cancel_rx.borrow(),
        }
    }
}

impl Drop for ChannelTurn {
    fn drop(&mut self) {
        if let Some(done_tx) = self.done_tx.take() {
            let _ = done_tx.send(());
        }
    }
}

/// A page channel over the raw one `create_channel_context` builds: every `onData` handler hears
/// each payload, `closed` settles once, and `send` after the close throws synchronously.
const PAGE_CHANNEL_JS: &str = r#"((raw) => {
  const LxError = globalThis[Symbol.for('lingxia.LxError')];
  // Built as the host builds its errors: the fields are set after, so no code check runs.
  const lxError = (failure) => {
    const error = new LxError(String(failure.message ?? failure.code));
    error.code = failure.code;
    if (failure.code === 'E_ABORT') error.name = 'AbortError';
    else if (failure.code === 'E_TIMEOUT') error.name = 'TimeoutError';
    if (failure.reason !== undefined) error.reason = failure.reason;
    if (failure.data !== undefined) error.data = failure.data;
    return Object.freeze(error);
  };
  const handlers = new Set(), offs = new Set();
  let ended = false, settle;
  const closed = new Promise((resolve) => { settle = resolve; });
  const finish = (failure) => {
    if (ended) return;
    ended = true;
    for (const off of [...offs]) off();
    settle(Object.freeze(failure == null ? {} : { error: lxError(failure) }));
  };
  // Every handler hears each payload; the next payload waits for what they return.
  raw.listen((payload) => Promise.all([...handlers].map((handler) => {
    try { return handler(payload); } catch (error) { return Promise.reject(error); }
  })), (event) => finish(event?.error));
  return Object.freeze({
    id: raw.id,
    closed,
    send(payload) {
      if (ended) throw lxError({ code: 'BRIDGE_STREAM_CLOSED', message: `Channel '${raw.id}' is closed` });
      // A close the View sent that this side has not heard yet: `closed` reports it.
      raw.send(payload).catch((error) => { if (error?.code !== 'BRIDGE_STREAM_CLOSED') throw error; });
    },
    close(error) {
      if (ended) return;
      let wire;
      if (error != null) {
        // Under `lingxia dev` the class refuses a code outside the grammar, as `new LxError` does.
        try { new LxError('', { code: error.code }); } catch (refusal) {
          if (refusal?.data) refusal.data = { ...refusal.data, argument: 1 };
          throw refusal;
        }
        const code = typeof error.code === 'string' ? error.code : 'E_INTERNAL';
        // Read field by field: an `Error`'s own `message` is not enumerable.
        wire = { code, message: String(error.message ?? code) };
        if (error.reason !== undefined) wire.reason = error.reason;
        if (error.data !== undefined) wire.data = error.data;
      }
      finish(wire);
      void raw.close(wire);
    },
    onData(handler, options) {
      if (typeof handler !== 'function') {
        const refusal = new LxError('onData takes a function');
        refusal.code = 'E_INVALID_ARG';
        refusal.data = { argument: 1, expected: 'function', got: typeof handler };
        throw refusal;
      }
      if (ended) return () => {};
      let off;
      off = raw.subscribe(() => {
        handlers.add(handler);
        return () => { handlers.delete(handler); offs.delete(off); };
      }, options);
      offs.add(off);
      return off;
    },
  });
})"#;

/// The `{ error? }` a channel's close listener receives; `error` is set when it ended in failure.
fn close_info(ctx: &JSContext, error: Option<&RpcError>) -> JSObject {
    let info = JSObject::new(ctx);
    if let Some(error) = error.and_then(|error| error_object(ctx, error).ok()) {
        let _ = info.set("error", error);
    }
    info
}

fn error_object(ctx: &JSContext, error: &RpcError) -> JSResult<JSObject> {
    let object = JSObject::new(ctx);
    object.set("code", error.code.clone())?;
    let message = error.message.clone().unwrap_or_else(|| error.code.clone());
    object.set("message", message)?;
    if let Some(reason) = &error.reason {
        object.set("reason", reason.to_string())?;
    }
    if let Some(data) = &error.data {
        object.set("data", crate::appservice::js_tree::to_js(ctx, data)?)?;
    }
    Ok(object)
}

/// The error a Logic `ch.close(error?)` passes; `undefined` or `null` closes cleanly.
fn close_error(value: JSValue) -> Option<RpcError> {
    let value = crate::appservice::js_tree::from_js(value).ok()?;
    let object = value.as_object()?;
    let text = |key: &str| object.get(key).and_then(|v| v.as_str()).map(str::to_string);
    let code = text("code").unwrap_or_else(|| code::INTERNAL.to_string());
    Some(RpcError {
        message: Some(text("message").unwrap_or_else(|| code.clone())),
        code,
        reason: text("reason").map(Into::into),
        data: object.get("data").cloned().map(Box::new),
    })
}

fn rpc_error_from_rong(err: RongJSError) -> RpcError {
    RpcError::from(&crate::rong_error(err))
}

/// What a page handler threw or rejected with: a coded throw keeps its code, message, reason and data.
fn rpc_error_thrown(ctx: &JSContext, err: RongJSError) -> RpcError {
    RpcError::from(&super::thrown_error(ctx, err))
}

async fn await_js_call_or_cancel<T>(
    ctx: &JSContext,
    cancel_rx: &mut oneshot::Receiver<()>,
    call: impl std::future::Future<Output = JSResult<T>>,
) -> Result<T, RpcError> {
    tokio::select! {
        biased;
        _ = cancel_rx => Err(RpcError::new(code::ABORT, None)),
        result = call => result.map_err(|err| rpc_error_thrown(ctx, err)),
    }
}

async fn await_channel_call_or_cancel<T>(
    ctx: &JSContext,
    cancel_rx: &mut watch::Receiver<bool>,
    call: impl std::future::Future<Output = JSResult<T>>,
) -> Result<T, RpcError> {
    if *cancel_rx.borrow() {
        return Err(RpcError::new(code::ABORT, None));
    }
    tokio::select! {
        biased;
        changed = cancel_rx.changed() => {
            let _ = changed;
            Err(RpcError::new(code::ABORT, None))
        }
        result = call => result.map_err(|err| rpc_error_thrown(ctx, err)),
    }
}

/// An action's second argument, `{ signal }`, and the controller that aborts it when the View
/// cancels the call, so Logic stops the work instead of finishing into a call nobody awaits.
struct ActionCall {
    controller: JSObject,
    abort: JSFunc,
    context: JSObject,
}

impl ActionCall {
    fn abort(&self) {
        let _ = self.abort.call::<_, ()>(Some(self.controller.clone()), ());
    }
}

fn action_call(ctx: &JSContext) -> JSResult<ActionCall> {
    let controller: JSObject = ctx.eval(Source::from_bytes("new AbortController()"))?;
    let abort: JSFunc = controller.get("abort")?;
    let signal: JSValue = controller.get("signal")?;
    let context = JSObject::new(ctx);
    context.set("signal", signal)?;
    Ok(ActionCall {
        controller,
        abort,
        context,
    })
}

/// The JS argument for a View's params; absent or `null` passes none.
fn payload_arg(ctx: &JSContext, payload: Option<Payload>) -> Option<JSValue> {
    payload
        .filter(|payload| !payload.is_null())
        .and_then(|payload| payload_value(ctx, payload).ok())
}

fn payload_value(ctx: &JSContext, payload: Payload) -> JSResult<JSValue> {
    match payload {
        Payload::Json(json) => json.json_to_js_value(ctx),
        Payload::Tree(value) => crate::appservice::js_tree::to_js(ctx, &value),
    }
}

/// A Logic value bound for the View: a tree for a GPU View, JSON text for a document.
fn js_payload(v: JSValue, gpu: bool) -> Result<Payload, RpcError> {
    if gpu {
        crate::appservice::js_tree::from_js(v)
            .map(Payload::Tree)
            .map_err(rpc_error_from_rong)
    } else {
        js_value_to_json_str(v).map(Payload::Json)
    }
}

fn page_data(data: JSObject, gpu: bool) -> JSResult<Payload> {
    if gpu {
        crate::appservice::js_tree::from_js(data.into_js_value()).map(Payload::Tree)
    } else {
        data.to_json_string().map(Payload::Json)
    }
}

fn is_gpu(outbound: Option<&OutboundContext>) -> bool {
    outbound.is_some_and(OutboundContext::is_gpu)
}

fn js_value_to_json_str(v: JSValue) -> Result<String, RpcError> {
    if v.is_undefined() || v.is_null() {
        return Ok("null".to_owned());
    }
    if v.is_boolean() {
        let b: bool = v
            .into_value()
            .try_into()
            .map_err(|e: RongJSError| rpc_error_from_rong(e))?;
        return Ok(if b { "true" } else { "false" }.to_owned());
    }
    if v.is_number() {
        let n: f64 = v
            .into_value()
            .try_into()
            .map_err(|e: RongJSError| rpc_error_from_rong(e))?;
        let num = serde_json::Number::from_f64(n)
            .ok_or_else(|| RpcError::new(code::INTERNAL, Some("Invalid number".to_string())))?;
        return Ok(num.to_string());
    }
    if v.is_string() {
        let s: String = v
            .into_value()
            .try_into()
            .map_err(|e: RongJSError| rpc_error_from_rong(e))?;
        return serde_json::to_string(&s)
            .map_err(|e| RpcError::new(code::INTERNAL, Some(e.to_string())));
    }
    if let Some(obj) = v.into_object() {
        return obj
            .to_json_string()
            .map_err(|e| RpcError::new(code::INTERNAL, Some(e.to_string())));
    }

    Err(RpcError::new(
        code::INTERNAL,
        Some("Unsupported JS return type".to_string()),
    ))
}

fn get_async_iterator_symbol(ctx: &JSContext) -> Result<JSSymbol, RpcError> {
    ctx.global()
        .get::<_, JSObject>("Symbol")
        .and_then(|symbol| symbol.get::<_, JSSymbol>("asyncIterator"))
        .map_err(rpc_error_from_rong)
}

fn maybe_get_async_iterator(
    ctx: &JSContext,
    value: &JSValue,
) -> Result<Option<JSObject>, RpcError> {
    let Some(obj) = value.clone().into_object() else {
        return Ok(None);
    };

    let async_iter_symbol = get_async_iterator_symbol(ctx)?;
    if let Ok(async_iter_fn) = obj.get::<_, JSFunc>(async_iter_symbol) {
        let iterator = async_iter_fn
            .call::<_, JSObject>(Some(obj.clone()), ())
            .map_err(rpc_error_from_rong)?;
        return Ok(Some(iterator));
    }

    if obj.get::<_, JSFunc>("next").is_ok() {
        return Ok(Some(obj));
    }

    Ok(None)
}

fn get_optional_property(obj: &JSObject, field: &str, ctx: &JSContext) -> JSValue {
    obj.get::<_, JSValue>(field)
        .unwrap_or_else(|_| JSValue::undefined(ctx))
}

fn read_async_iterator_step(
    step_obj: &JSObject,
    ctx: &JSContext,
    gpu: bool,
) -> Result<(bool, Payload), RpcError> {
    let done = step_obj
        .get::<_, bool>("done")
        .map_err(rpc_error_from_rong)?;
    let value = js_payload(get_optional_property(step_obj, "value", ctx), gpu)?;
    Ok((done, value))
}

impl ViewTransport for PageSvc {
    #[cfg(not(feature = "webview"))]
    fn post_message_to_view(&self, _message_json: String) -> Result<(), lingxia_error::Error> {
        Err(crate::webview_unsupported("a WebView page message"))
    }

    #[cfg(feature = "webview")]
    fn post_message_to_view(&self, message_json: String) -> Result<(), lingxia_error::Error> {
        if let Some(controller) = self.page.webview_controller() {
            controller
                .post_message(&message_json)
                .map_err(lingxia_error::Error::from)
        } else {
            Err(lingxia_error::Error::internal("WebView not ready"))
        }
    }

    #[cfg(feature = "webview")]
    fn post_message_to_document(
        &self,
        expected_generation: DocumentGeneration,
        gate: std::sync::Arc<dyn DocumentOutboundGate>,
        message_json: String,
    ) -> Result<(), lingxia_error::Error> {
        self.page
            .post_message_to_document(expected_generation, gate, message_json)
    }
}

impl PageSvc {
    pub(crate) async fn get_state_snapshot(
        &self,
        _scope: Option<&str>,
        gpu: bool,
    ) -> Result<Payload, lingxia_error::Error> {
        let (rev, data) = self.state_snapshot_parts(gpu).await?;
        Ok(match data {
            Payload::Json(data) => Payload::Json(format!(r#"{{"rev":{rev},"state":{data}}}"#)),
            Payload::Tree(state) => Payload::Tree(serde_json::json!({"rev": rev, "state": state})),
        })
    }

    /// The current revision and the live page data: walked for a GPU View, JSON for a WebView.
    pub(crate) async fn state_snapshot_parts(
        &self,
        gpu: bool,
    ) -> Result<(u64, Payload), lingxia_error::Error> {
        let data_obj = self
            .this
            .require()
            .and_then(|this| this.get::<_, JSObject>("data"))
            .map_err(|e| lingxia_error::Error::internal(e.to_string()))?;
        let data =
            page_data(data_obj, gpu).map_err(|e| lingxia_error::Error::internal(e.to_string()))?;
        let rev = self.state.lock().await.state_rev;
        Ok((rev, data))
    }

    pub(crate) async fn handle_req(
        &self,
        work_id: Option<SessionWorkId>,
        outbound: Option<OutboundContext>,
        req_id: &str,
        method: &str,
        params: Option<Payload>,
        mut cancel_rx: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<Payload, RpcError> {
        let gpu = is_gpu(outbound.as_ref());
        let ctx = self
            .get_ctx()
            .ok_or_else(|| RpcError::new(code::ABORT, None))?;

        if let Some(name) = method.strip_prefix("surface.") {
            return self
                .open_surface_for_view(name, payload_arg(&ctx, params), &mut cancel_rx)
                .await;
        }
        if method == "nav.go" {
            return self
                .navigate_for_view(payload_arg(&ctx, params), &mut cancel_rx)
                .await;
        }

        let Some(js_func) = self.get_js_func(method) else {
            return Err(RpcError::new(
                BRIDGE_METHOD_NOT_FOUND,
                Some(format!(
                    "`{method}` is not an action of {}: the build did not see it",
                    // Named as `lxapp.json` and `lx.nav.go` name it, not by its built file.
                    std::path::Path::new(&self.page.path())
                        .with_extension("")
                        .to_string_lossy()
                )),
            ));
        };

        let call_arg = payload_arg(&ctx, params).unwrap_or_else(|| JSValue::undefined(&ctx));
        let call = action_call(&ctx).map_err(|e| rpc_error_thrown(&ctx, e))?;

        let fut = js_func.call_async::<_, JSValue>(None, (call_arg, call.context.clone()));

        let value = tokio::select! {
            biased;
            _ = &mut cancel_rx => {
                call.abort();
                return Err(RpcError::new(code::ABORT, None));
            }
            res = fut => {
                match res {
                    Ok(v) => v,
                    Err(e) => return Err(rpc_error_thrown(&ctx, e)),
                }
            }
        };

        if let Some(iterator) = maybe_get_async_iterator(&ctx, &value)? {
            let streamed = self
                .consume_async_iterator(
                    req_id,
                    iterator,
                    &mut cancel_rx,
                    work_id,
                    outbound.as_ref(),
                )
                .await;
            if streamed.as_ref().is_err_and(|e| e.code == code::ABORT) {
                call.abort();
            }
            return streamed;
        }

        js_payload(value, gpu)
    }

    /// `surface.openPage` / `surface.openUrl` let a View reach the same
    /// placements as Logic's `lx.nav.go`. The handle stays in Logic unused.
    async fn open_surface_for_view(
        &self,
        name: &str,
        params: Option<JSValue>,
        cancel_rx: &mut oneshot::Receiver<()>,
    ) -> Result<Payload, RpcError> {
        if self.page.plugin_id().is_some() && name == "openPage" {
            return Err(RpcError::new(
                BRIDGE_METHOD_NOT_FOUND,
                Some("surface.openPage is not available inside a plugin".to_string()),
            ));
        }
        let target_key = match name {
            "openPage" => "page",
            "openUrl" => "url",
            _ => {
                return Err(RpcError::new(
                    BRIDGE_METHOD_NOT_FOUND,
                    Some(format!("Method not found: surface.{name}")),
                ));
            }
        };
        let ctx = self
            .get_ctx()
            .ok_or_else(|| RpcError::new(code::ABORT, None))?;
        let params = params.and_then(JSValue::into_object).ok_or_else(|| {
            RpcError::new(
                BRIDGE_MALFORMED_MESSAGE,
                Some(format!("surface.{name} requires a params object")),
            )
        })?;
        let call = async {
            let target = JSObject::new(&ctx);
            target.set(target_key, params.get::<_, String>(target_key)?)?;
            let options = params
                .get::<_, JSValue>("options")
                .unwrap_or_else(|_| JSValue::undefined(&ctx));
            // The wire carries a page's params among its options; `open` takes them in the target.
            if let Some(options) = options.clone().into_object()
                && let Ok(page_params) = options.get::<_, JSValue>("params")
                && !page_params.is_undefined()
            {
                target.set("params", page_params)?;
                options.delete("params")?;
            }
            let go = ctx
                .global()
                .get::<_, JSObject>("lx")?
                .get::<_, JSObject>("nav")?
                .get::<_, JSFunc>("go")?;
            let opened = go.call_async::<_, JSValue>(None, (target, options)).await?;
            // `openPage` returns its handle at once; the View waits for the page.
            match opened.into_object() {
                Some(handle) if name == "openPage" => {
                    let wait: rong::Promise = handle.get("opened")?;
                    wait.into_future::<JSValue>().await
                }
                Some(handle) => Ok(handle.into_js_value()),
                None => Ok(JSValue::undefined(&ctx)),
            }
        };
        await_js_call_or_cancel(&ctx, cancel_rx, call).await?;
        Ok(Payload::Tree(serde_json::Value::Null))
    }

    /// A View `<link to>`: Logic navigates, so the GPU host allowlist stays
    /// at the leave controls. Settles once the target is on screen.
    async fn navigate_for_view(
        &self,
        target: Option<JSValue>,
        cancel_rx: &mut oneshot::Receiver<()>,
    ) -> Result<Payload, RpcError> {
        let ctx = self
            .get_ctx()
            .ok_or_else(|| RpcError::new(code::ABORT, None))?;
        let target = target.filter(|value| value.is_object()).ok_or_else(|| {
            RpcError::new(
                BRIDGE_MALFORMED_MESSAGE,
                Some("nav.go requires a target object".to_string()),
            )
        })?;
        let here = self.this.get();
        let call = async {
            let navigate = ctx.global().get::<_, JSFunc>("__lxNavForView")?;
            navigate
                .call_async::<_, JSValue>(None, (target, here))
                .await
        };
        await_js_call_or_cancel(&ctx, cancel_rx, call).await?;
        Ok(Payload::Tree(serde_json::Value::Null))
    }

    pub(crate) async fn handle_notify(
        &self,
        work_id: Option<SessionWorkId>,
        outbound: Option<OutboundContext>,
        method: &str,
        params_json: Option<&str>,
    ) {
        let Some(work_id) = work_id else {
            return;
        };
        let Some(mut work_cancel) = self.work_cancellation_receiver(work_id).await else {
            return;
        };
        let Some(js_func) = self.get_js_func(method) else {
            return;
        };
        let Some(this_obj) = self.this.get() else {
            return;
        };

        let ctx = this_obj.context();
        let call_arg = params_json.and_then(|json| {
            if json == "null" {
                return None;
            }
            json.json_to_js_value(&ctx).ok()
        });

        let method_name = method.to_string();
        let page_path = self.page.path().to_string();
        let task = async move {
            if *work_cancel.borrow() {
                return;
            }
            let result = tokio::select! {
                biased;
                changed = work_cancel.changed() => {
                    let _ = changed;
                    return;
                }
                result = async {
                    match call_arg {
                        Some(val) => js_func.call_async::<_, ()>(None, (val,)).await,
                        None => js_func.call_async::<_, ()>(None, ()).await,
                    }
                } => result,
            };
            if let Err(e) = result {
                error!("[{}] notify '{}' failed: {}", page_path, method_name, e);
            }
        };
        super::context_lifecycle::spawn(&ctx, move |_ctx| {
            with_document_callback_work(Some(work_id), outbound, task)
        });
    }

    pub(crate) async fn handle_ch_open(
        &self,
        work_id: Option<SessionWorkId>,
        outbound: Option<OutboundContext>,
        id: &str,
        topic: &str,
        params: Option<Payload>,
    ) -> Result<oneshot::Receiver<Result<(), RpcError>>, RpcError> {
        let work_id = work_id.ok_or_else(|| RpcError::new(code::ABORT, None))?;
        let Some(js_func) = self.get_js_func(topic) else {
            return Err(RpcError::new(
                BRIDGE_TOPIC_NOT_FOUND,
                Some(format!("Topic not found: {}", topic)),
            ));
        };

        let ctx = self
            .get_ctx()
            .ok_or_else(|| RpcError::new(code::ABORT, None))?;
        let call_arg = payload_arg(&ctx, params);

        let listeners = Rc::new(RefCell::new(ChannelListeners::default()));
        let key = ChannelKey {
            work_id,
            id: id.to_string(),
        };
        let token = {
            let mut state = self.state.lock().await;
            let token = state.next_channel_token;
            state.next_channel_token = token.checked_add(1).ok_or_else(|| {
                RpcError::new(
                    code::INTERNAL,
                    Some("channel token space exhausted".to_string()),
                )
            })?;
            token
        };
        let channel_ctx =
            self.create_channel_context(key.clone(), token, listeners.clone(), outbound.clone())?;
        let mut turn = {
            let mut state = self.state.lock().await;
            // Linearize registration with CancelSessionWork. If cancellation
            // already swept this work, do not publish a channel that it can no
            // longer observe; if it follows, the same lock makes it remove and
            // signal this exact channel.
            if state.active_session_work != Some(work_id) {
                return Err(RpcError::new(code::ABORT, None));
            }
            let (cancel_tx, cancel_rx) = watch::channel(false);
            let (done_tx, done_rx) = oneshot::channel();
            if let Some(replaced) = state.channels.insert(
                key.clone(),
                ChannelState {
                    token,
                    cancel_tx: cancel_tx.clone(),
                    tail: Some(done_rx),
                    listeners,
                    outbound_seq: 0,
                    outbound: outbound.clone(),
                },
            ) {
                let _ = replaced.cancel_tx.send(true);
            }
            ChannelTurn {
                token,
                work_id,
                outbound: outbound.clone(),
                previous: None,
                cancel_rx,
                _cancel_tx: cancel_tx,
                done_tx: Some(done_tx),
            }
        };
        let (result_tx, result_rx) = oneshot::channel();
        let page_svc = self.clone();
        let key_for_task = key.clone();
        let outbound_for_task = outbound.clone();
        if self.this.get().is_none() {
            return Err(RpcError::new(code::ABORT, None));
        }
        super::context_lifecycle::spawn(&ctx, move |ctx| async move {
            let result =
                with_document_callback_work(Some(key_for_task.work_id), outbound_for_task, async {
                    if !turn.wait().await {
                        Err(RpcError::new(code::ABORT, None))
                    } else {
                        let call = async {
                            match call_arg {
                                Some(val) => {
                                    js_func
                                        .call_async::<_, JSValue>(None, (val, channel_ctx))
                                        .await
                                }
                                None => {
                                    js_func
                                        .call_async::<_, JSValue>(
                                            None,
                                            (JSObject::new(&ctx), channel_ctx),
                                        )
                                        .await
                                }
                            }
                        };
                        await_channel_call_or_cancel(&ctx, &mut turn.cancel_rx, call).await
                    }
                })
                .await;
            if result.is_err() {
                page_svc
                    .remove_channel_if_token(&key_for_task, turn.token)
                    .await;
            }
            let _ = result_tx.send(result.map(|_| ()));
        });
        Ok(result_rx)
    }

    pub(crate) async fn handle_ch_data(
        &self,
        work_id: Option<SessionWorkId>,
        id: &str,
        payload: Payload,
    ) -> Result<(), RpcError> {
        let Some(work_id) = work_id else {
            return Ok(());
        };
        let key = ChannelKey {
            work_id,
            id: id.to_string(),
        };
        let Some(mut turn) = self.queue_channel_turn(&key).await else {
            return Ok(());
        };
        let ctx = self
            .get_ctx()
            .ok_or_else(|| RpcError::new(code::ABORT, None))?;
        let payload = payload_value(&ctx, payload).map_err(rpc_error_from_rong)?;
        let page_svc = self.clone();
        let key_for_task = key.clone();
        let appid = self.page.appid();
        let path = self.page.path().to_string();
        let callback_work_id = turn.work_id;
        let callback_outbound = turn.outbound.clone();
        super::context_lifecycle::spawn(&ctx, move |ctx| async move {
            with_document_callback_work(Some(callback_work_id), callback_outbound, async move {
                if !turn.wait().await {
                    return;
                }
                let on_data = page_svc
                    .channel_on_data_if_token(&key_for_task, turn.token)
                    .await;
                let Some(on_data) = on_data else {
                    return;
                };
                if let Err(err) = await_channel_call_or_cancel(
                    &ctx,
                    &mut turn.cancel_rx,
                    on_data.call_async::<_, ()>(None, (payload,)),
                )
                .await
                    && err.code != code::ABORT
                {
                    error!(
                        "channel '{}' data handler failed: {}",
                        key_for_task.id, err.code
                    )
                    .with_appid(appid)
                    .with_path(path);
                }
            })
            .await;
        });
        Ok(())
    }

    pub(crate) async fn handle_ch_close(
        &self,
        work_id: Option<SessionWorkId>,
        id: &str,
        error: Option<RpcError>,
    ) {
        let Some(work_id) = work_id else {
            return;
        };
        let key = ChannelKey {
            work_id,
            id: id.to_string(),
        };
        let Some(mut turn) = self.queue_channel_turn(&key).await else {
            return;
        };
        let page_svc = self.clone();
        let key_for_task = key.clone();
        let Some(ctx) = self.get_ctx() else {
            return;
        };
        let callback_work_id = turn.work_id;
        let callback_outbound = turn.outbound.clone();
        super::context_lifecycle::spawn(&ctx, move |ctx| async move {
            with_document_callback_work(Some(callback_work_id), callback_outbound, async move {
                if turn.wait().await
                    && let Some(on_close) = page_svc
                        .take_channel_on_close_if_token(&key_for_task, turn.token)
                        .await
                {
                    let info = close_info(&ctx, error.as_ref());
                    let _ = await_channel_call_or_cancel(
                        &ctx,
                        &mut turn.cancel_rx,
                        on_close.call_async::<_, ()>(None, (info,)),
                    )
                    .await;
                }
                page_svc
                    .remove_channel_if_token(&key_for_task, turn.token)
                    .await;
            })
            .await;
        });
    }

    async fn queue_channel_turn(&self, key: &ChannelKey) -> Option<ChannelTurn> {
        let mut state = self.state.lock().await;
        let channel = state.channels.get_mut(key)?;
        let previous = channel.tail.take();
        let (done_tx, done_rx) = oneshot::channel();
        channel.tail = Some(done_rx);
        let cancel_tx = channel.cancel_tx.clone();
        Some(ChannelTurn {
            token: channel.token,
            work_id: key.work_id,
            outbound: channel.outbound.clone(),
            previous,
            cancel_rx: cancel_tx.subscribe(),
            _cancel_tx: cancel_tx,
            done_tx: Some(done_tx),
        })
    }

    async fn channel_on_data_if_token(&self, key: &ChannelKey, token: u64) -> Option<JSFunc> {
        let state = self.state.lock().await;
        let channel = state.channels.get(key)?;
        (channel.token == token)
            .then(|| channel.listeners.borrow().on_data.clone())
            .flatten()
    }

    async fn take_channel_on_close_if_token(&self, key: &ChannelKey, token: u64) -> Option<JSFunc> {
        let mut state = self.state.lock().await;
        let channel = state.channels.get_mut(key)?;
        (channel.token == token)
            .then(|| channel.listeners.borrow_mut().on_close.take())
            .flatten()
    }

    async fn remove_channel_if_token(&self, key: &ChannelKey, token: u64) {
        let mut state = self.state.lock().await;
        if state
            .channels
            .get(key)
            .is_some_and(|channel| channel.token == token)
        {
            state.channels.remove(key);
        }
    }

    /// Retire local channel callbacks during PageSvc teardown. Connection
    /// teardown owns protocol close frames; this must never consult or post to
    /// a successor document.
    pub(crate) async fn close_channels(&self, error: RpcError) {
        let channels = std::mem::take(&mut self.state.lock().await.channels);
        self.settle_removed_channels(channels, error);
    }

    /// Ends channels no longer in `state.channels`; nothing else can reach their close listener.
    fn settle_removed_channels(
        &self,
        channels: impl IntoIterator<Item = (ChannelKey, ChannelState)>,
        error: RpcError,
    ) {
        let ctx = self.get_ctx();
        for (key, channel) in channels {
            let _ = channel.cancel_tx.send(true);
            let on_close = channel.listeners.borrow_mut().on_close.take();
            let (Some(ctx), Some(on_close)) = (&ctx, on_close) else {
                continue;
            };
            let error = error.clone();
            super::context_lifecycle::spawn(ctx, move |ctx| {
                with_document_callback_work(Some(key.work_id), channel.outbound, async move {
                    let info = close_info(&ctx, Some(&error));
                    let _ = on_close.call_async::<_, ()>(None, (info,)).await;
                })
            });
        }
    }

    pub(crate) async fn begin_session_work(&self, work_id: SessionWorkId) {
        let mut state = self.state.lock().await;
        if !accepts_begin_work(state.max_seen_session_work, work_id) {
            return;
        }
        state.max_seen_session_work = Some(work_id);
        state.active_session_work = Some(work_id);
        // A replacement document has no state, even though PageSvc survives.
        state.initial_snapshot_pending = true;
        state
            .work_cancellations
            .insert(work_id, watch::channel(false).0);
    }

    pub(crate) async fn cancel_session_work(&self, work_id: SessionWorkId) {
        let (channels, callbacks, work_cancel) = {
            let mut state = self.state.lock().await;
            state.active_session_work = cancel_active_work(state.active_session_work, work_id);
            let work_cancel = state.work_cancellations.remove(&work_id);

            let channels: Vec<_> = state
                .channels
                .extract_if(|key, _| key.work_id == work_id)
                .collect();
            let mut callbacks = Vec::new();
            state.state_callback.retain(|_, callback| {
                if callback.work_id == Some(work_id) {
                    callbacks.push(StateCallback {
                        callback: callback.callback.clone(),
                        work_id: callback.work_id,
                        outbound: callback.outbound.clone(),
                        sent_us: 0,
                    });
                    false
                } else {
                    true
                }
            });
            (channels, callbacks, work_cancel)
        };
        if let Some(work_cancel) = work_cancel {
            let _ = work_cancel.send(true);
        }
        self.settle_removed_channels(
            channels,
            RpcError::new(code::ABORT, Some("Page closed".to_string())),
        );
        let Some(ctx) = self.get_ctx() else {
            return;
        };
        for callback in callbacks {
            super::context_lifecycle::spawn(&ctx, move |_ctx| {
                with_document_callback_work(callback.work_id, callback.outbound, async move {
                    let _ = callback
                        .callback
                        .call_async::<_, ()>(None, (STATE_DROPPED,))
                        .await;
                })
            });
        }
    }

    pub(crate) async fn session_work_is_active(&self, work_id: Option<SessionWorkId>) -> bool {
        match work_id {
            // A missing work identity is initialization-only; it is never
            // authority to emit an asynchronous document frame.
            None => false,
            Some(work_id) => {
                active_work_matches(self.state.lock().await.active_session_work, Some(work_id))
            }
        }
    }

    async fn work_cancellation_receiver(
        &self,
        work_id: SessionWorkId,
    ) -> Option<watch::Receiver<bool>> {
        let state = self.state.lock().await;
        (state.active_session_work == Some(work_id))
            .then(|| {
                state
                    .work_cancellations
                    .get(&work_id)
                    .map(watch::Sender::subscribe)
            })
            .flatten()
    }

    pub(crate) async fn handle_bridge_ready(
        &self,
        work_id: Option<SessionWorkId>,
        outbound: Option<OutboundContext>,
    ) {
        if !self.session_work_is_active(work_id).await {
            return;
        }
        let mut page_svc_clone = self.clone();
        let _ = page_svc_clone
            .handle_bridge_ready_internal(work_id, outbound)
            .await;
    }

    pub(crate) async fn handle_state_ack(
        &self,
        work_id: Option<SessionWorkId>,
        _scope: Option<String>,
        rev: u64,
    ) {
        let mut state = self.state.lock().await;
        let callback = work_id
            .filter(|work_id| state.active_session_work == Some(*work_id))
            .and_then(|_| {
                state
                    .state_callback
                    .get(&rev)
                    .is_some_and(|callback| callback.work_id == work_id)
                    .then(|| state.state_callback.remove(&rev))
                    .flatten()
            });
        drop(state);
        if let Some(cb) = callback {
            crate::bridge::probe::record(
                crate::bridge::probe::Probe::WriteAck,
                cb.outbound.as_ref().is_some_and(OutboundContext::is_gpu),
                cb.sent_us,
            );
            let _ = with_document_callback_work(cb.work_id, cb.outbound, async move {
                cb.callback.call_async::<_, ()>(None, (STATE_ACKED,)).await
            })
            .await;
            // The ack resolves `flush()`. An engine may run promise reactions only when asked, and
            // the worker otherwise asks every 50 ms, so a Logic loop awaiting each write would
            // resume that late. Run them from a task of their own, as the worker's periodic
            // drain does: inside this message's handler, a reaction that waits on the worker's
            // message pump would never be answered.
            if let Some(ctx) = self.get_ctx() {
                super::context_lifecycle::spawn(&ctx, move |ctx| async move {
                    let _ = ctx.runtime().run_pending_jobs();
                });
            }
        }
    }

    fn get_js_func(&self, service_name: &str) -> Option<JSFunc> {
        self.actions.get(service_name).cloned()
    }
}

#[cfg(test)]
impl PageSvc {
    pub(crate) fn js_object(&self) -> Option<JSObject> {
        self.this.get()
    }
}

#[js_class]
impl PageSvc {
    #[js_method(constructor)]
    fn _new(
        ctx: JSContext,
        config: JSObject,
        path: String,
        page_instance_id: Optional<String>,
    ) -> JSResult<JSObject> {
        let lxapp = LxApp::from_ctx(&ctx)?;

        // A path can have several live instances, so the service is always
        // bound to an explicit instance id.
        let page = page_instance_id
            .0
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(|| {
                RongJSError::from(HostError::new(
                    rong::error::E_INTERNAL,
                    format!("PageSvc for '{}' created without an instance id", path),
                ))
            })
            .and_then(|id| {
                lxapp.get_page_by_instance_id_str(id).ok_or_else(|| {
                    RongJSError::from(HostError::new(
                        rong::error::E_NOT_FOUND,
                        format!("PageInstance not found: {}", id),
                    ))
                })
            })?;

        let sensors = page.logic_sensor_leases();
        let mut page_svc = PageSvc {
            sensors,
            hooks: HashMap::new(),
            actions: HashMap::new(),
            this: PageObject::new(config.clone()),
            page,
            event_emitter: EventEmitter::default(),
            state: Rc::new(Mutex::new(PageSvcState {
                callback: HashMap::new(),
                state_callback: HashMap::new(),
                state_rev: 0,
                initial_snapshot_pending: true,
                channels: HashMap::new(),
                next_channel_token: 0,
                active_session_work: None,
                work_cancellations: HashMap::new(),
                max_seen_session_work: None,
            })),
            lifecycle_queue: Rc::new(RefCell::new(std::collections::VecDeque::new())),
            lifecycle_pump_running: Rc::new(Cell::new(false)),
            terminated: Rc::new(Cell::new(false)),
        };

        page_svc.register_functions(&config)?;

        let class = Class::lookup::<PageSvc>(&ctx).unwrap();
        let instance = class.instance(page_svc);
        #[cfg(feature = "dev")]
        expose_actions(&ctx, &instance, &config)?;

        let binding = instance.clone();
        let page_svc = binding.borrow_mut::<PageSvc>().unwrap();
        page_svc.this.set(instance.clone());
        let page_instance_id = page_svc.page.instance_id_string();
        let previous = super::with_page_svc_map(&ctx, |page_svc_map| {
            let previous = page_svc_map
                .borrow_mut()
                .insert(page_instance_id, page_svc.clone());
            Ok(previous)
        })?;
        drop(page_svc);
        // The registry owns the JS root. Replacing a service must retire that
        // root outside either borrow: cancellation can re-enter JavaScript.
        if let Some(previous) = previous {
            previous.mark_terminated();
            if previous.lifecycle_pending() {
                super::runtime_ctx::retire_page_svc(&ctx, previous);
            } else {
                previous.release_js();
            }
        }

        Ok(instance)
    }

    /// `this.close()` for a page on the stack (a surface page closes its
    /// surface instead). Synchronous: a misuse throws at the call.
    #[js_method(rename = "_leave")]
    fn leave(&self) -> JSResult<()> {
        let id = self.page.instance_id_string();
        self.page
            .owning_lxapp()
            .leave_page_instance(&id)
            .map_err(|err| HostError::new(rong::error::E_INVALID_STATE, err.to_string()).into())
    }

    #[js_method(rename = "_sensor")]
    fn sensor(&self, op: String, key: f64, options: String) -> JSResult<String> {
        if self.page.plugin_id().is_some() {
            return Ok(r#"{"error":"E_PERMISSION_DENIED"}"#.into());
        }
        // This takes app locks, which a hiding thread may hold while it pauses the leases.
        let live = !self.terminated.get() && self.page.is_registered_for_view_setup();
        let mut leases = self.lock_sensors();
        if !live {
            leases.pause();
            return Ok(r#"{"error":"E_INVALID_STATE"}"#.into());
        }
        if op == "close" || op == "suspend" {
            return Ok(leases.dispatch(&op, key as u64, &options).to_string());
        }
        // Read under the lease lock: a hide marks the page first, then waits here to pause.
        if !self.page.is_visible() || !self.page.owning_lxapp().is_shown() {
            leases.pause();
            return Ok(r#"{"error":"E_ABORT"}"#.into());
        }
        Ok(leases.dispatch(&op, key as u64, &options).to_string())
    }

    #[js_method(rename = "_setData")]
    async fn set_data(&self, ops: JSValue, callback: Optional<JSFunc>) -> JSResult<()> {
        let sent_us = crate::bridge::probe::now_us();
        let callback = callback.0;
        // This is the creation boundary for a JS-originated state write. It
        // must happen before awaiting the state mutex, since a replacement
        // document can bind while that wait is suspended.
        let bridge = self.bridge();
        let (work_id, outbound) = DOCUMENT_CALLBACK_WORK
            .try_with(|work| (work.work_id, work.outbound.clone()))
            .unwrap_or_else(|_| {
                bridge
                    .capture_session_work()
                    .map(|(work_id, outbound)| (Some(work_id), outbound))
                    .unwrap_or((None, None))
            });
        if self.terminated.get() || self.page.document_is_departing() {
            // A handler that outlived its service, or a same-route relaunch
            // that has already parked/reset this document, must not write
            // into the view a successor service now owns.
            if let Some(callback) = callback {
                let _ = callback.call::<_, ()>(None, (STATE_DROPPED,));
            }
            return Ok(());
        }
        let mut state = self.state.lock().await;

        if work_id.is_none() || state.active_session_work != work_id {
            drop(state);
            if let Some(callback) = callback {
                let _ = callback.call::<_, ()>(None, (STATE_DROPPED,));
            }
            return Ok(());
        }

        if !bridge.is_ready() {
            // Pre-ready writes already landed in `this.data` JS-side and the
            // bridge-ready snapshot serializes live data, so dropping the ops
            // loses nothing; erroring here would discard them permanently.
            drop(state);
            if let Some(callback) = callback {
                let _ = callback.call::<_, ()>(None, (STATE_DEFERRED,));
            }
            return Ok(());
        }

        let base_rev = state.state_rev;
        let new_rev = base_rev + 1;
        state.state_rev = new_rev;

        let internal = |e: serde_json::Error| {
            RongJSError::from(HostError::new(rong::error::E_INTERNAL, e.to_string()))
        };
        // A GPU View takes the ops as values walked from the engine; a WebView takes the frame.
        let ops = if ops.is_string() {
            let ops: String = ops.into_value().try_into()?;
            let ops = RawValue::from_string(ops).map_err(internal)?;
            serde_json::from_str::<Vec<crate::bridge::JsonPatchOp>>(ops.get()).map_err(internal)?;
            PatchOps::Frame(ops)
        } else {
            let tree = crate::appservice::js_tree::from_js(ops)?;
            PatchOps::Typed(serde_json::from_value(tree).map_err(internal)?)
        };
        if matches!(ops, PatchOps::Frame(_))
            == outbound.as_ref().is_some_and(OutboundContext::is_gpu)
        {
            return Err(HostError::new(
                rong::error::E_INTERNAL,
                "setData ops do not match the page's View",
            )
            .into());
        }

        let ack = if let Some(cb) = callback {
            state.state_callback.insert(
                new_rev,
                StateCallback {
                    callback: cb,
                    work_id,
                    outbound: outbound.clone(),
                    sent_us,
                },
            );
            Some(true)
        } else {
            None
        };

        drop(state);

        let send_result = {
            let _transition = self.page.reset_transition_guard();
            if self.terminated.get() || !self.page.accepts_view_state_patches() {
                None
            } else {
                Some(match ops {
                    PatchOps::Typed(ops) => bridge.send_gpu_state_patch(
                        work_id,
                        outbound.as_ref(),
                        new_rev,
                        ops,
                        ack.is_some(),
                    ),
                    PatchOps::Frame(ops) => bridge.send_state_patch_for_context(
                        self,
                        work_id,
                        outbound.as_ref(),
                        None,
                        base_rev,
                        new_rev,
                        ops,
                        ack,
                    ),
                })
            }
        };

        match send_result {
            None => {
                let callback = self.state.lock().await.state_callback.remove(&new_rev);
                if let Some(callback) = callback {
                    let _ = callback.callback.call::<_, ()>(None, (STATE_DROPPED,));
                }
                Ok(())
            }
            Some(Ok(())) => Ok(()),
            Some(Err(error)) => {
                self.state.lock().await.state_callback.remove(&new_rev);
                Err(RongJSError::from(HostError::new(
                    rong::error::E_INTERNAL,
                    error.to_string(),
                )))
            }
        }
    }

    pub fn get_event_emitter(&self) -> EventEmitter {
        self.event_emitter.clone()
    }
}

impl PageSvc {
    /// Hooks come from the config's lifecycle names; actions only from its
    /// `actions` object, so no action name collides with the runtime's.
    fn register_functions(&mut self, obj: &JSObject) -> JSResult<()> {
        for event in PageLifecycleEvent::ALL {
            if let Ok(func) = obj.get::<_, JSFunc>(event.as_str()) {
                self.hooks.insert(event.as_str().to_string(), func);
            }
        }

        let Ok(actions) = obj.get::<_, JSObject>("actions") else {
            return Ok(());
        };
        for key_value in actions.keys()? {
            let Ok(function_name) = key_value.to_rust::<String>() else {
                continue;
            };
            if let Ok(func) = actions.get::<_, JSFunc>(function_name.as_str()) {
                self.actions.entry(function_name).or_insert(func);
            }
        }
        Ok(())
    }

    async fn consume_async_iterator(
        &self,
        stream_id: &str,
        iterator: JSObject,
        cancel_rx: &mut tokio::sync::oneshot::Receiver<()>,
        work_id: Option<SessionWorkId>,
        outbound: Option<&OutboundContext>,
    ) -> Result<Payload, RpcError> {
        let gpu = is_gpu(outbound);
        let ctx = self
            .get_ctx()
            .ok_or_else(|| RpcError::new(code::ABORT, None))?;
        let next_fn = iterator
            .get::<_, JSFunc>("next")
            .map_err(rpc_error_from_rong)?;
        let return_fn = iterator.get::<_, JSFunc>("return").ok();
        let mut seq = 0u64;

        loop {
            let step_obj = tokio::select! {
                biased;
                _ = &mut *cancel_rx => {
                    if let Some(return_fn) = return_fn.clone() {
                        let iterator = iterator.clone();
                        super::context_lifecycle::spawn(&ctx, move |_ctx| async move {
                            let _ = tokio::time::timeout(
                                ASYNC_ITERATOR_RETURN_TIMEOUT,
                                return_fn.call_async::<_, JSObject>(Some(iterator), ()),
                            )
                            .await;
                        });
                    }
                    return Err(RpcError::new(code::ABORT, None));
                }
                step = next_fn.call_async::<_, JSObject>(Some(iterator.clone()), ()) => {
                    step.map_err(|e| rpc_error_thrown(&ctx, e))?
                }
            };

            let (done, value) = read_async_iterator_step(&step_obj, &ctx, gpu)?;

            if done {
                return Ok(value);
            }

            if !self.session_work_is_active(work_id).await {
                return Err(RpcError::new(code::ABORT, None));
            }

            self.bridge()
                .send_event_for_context(self, work_id, outbound, stream_id.to_string(), seq, value)
                .map_err(|e| RpcError::new(code::INTERNAL, Some(e.to_string())))?;
            seq += 1;
        }
    }

    fn create_channel_context(
        &self,
        key: ChannelKey,
        token: u64,
        listeners: Rc<RefCell<ChannelListeners>>,
        outbound: Option<OutboundContext>,
    ) -> Result<JSObject, RpcError> {
        let ctx = self
            .get_ctx()
            .ok_or_else(|| RpcError::new(code::ABORT, None))?;
        let channel_ctx = JSObject::new(&ctx);
        channel_ctx
            .set("id", key.id.clone())
            .map_err(rpc_error_from_rong)?;

        // ch.send(payload)
        let channel_key = key.clone();
        let page_svc_send = self.clone();
        let outbound_send = outbound.clone();
        let send_fn = JSFunc::new(&ctx, move |payload: JSValue| {
            let page_svc = page_svc_send.clone();
            let channel_key = channel_key.clone();
            let outbound = outbound_send.clone();
            async move {
                if !page_svc
                    .session_work_is_active(Some(channel_key.work_id))
                    .await
                {
                    return Ok(());
                }
                let payload = js_payload(payload, is_gpu(outbound.as_ref())).map_err(|e| {
                    RongJSError::from(HostError::new(
                        rong::error::E_INTERNAL,
                        e.message.unwrap_or(e.code),
                    ))
                })?;
                let seq = {
                    let mut state = page_svc.state.lock().await;
                    let channel = state.channels.get_mut(&channel_key).ok_or_else(|| {
                        RongJSError::from(HostError::new(
                            BRIDGE_STREAM_CLOSED,
                            format!("Channel closed: {}", channel_key.id),
                        ))
                    })?;
                    if channel.token != token {
                        return Err(RongJSError::from(HostError::new(
                            BRIDGE_STREAM_CLOSED,
                            format!("Channel closed: {}", channel_key.id),
                        )));
                    }
                    let seq = channel.outbound_seq;
                    channel.outbound_seq += 1;
                    seq
                };
                page_svc
                    .bridge()
                    .send_ch_data_for_context(
                        &page_svc,
                        Some(channel_key.work_id),
                        outbound.as_ref(),
                        channel_key.id.clone(),
                        seq,
                        payload,
                    )
                    .map_err(|e| {
                        RongJSError::from(HostError::new(rong::error::E_INTERNAL, e.to_string()))
                    })?;
                Ok(())
            }
        })
        .map_err(rpc_error_from_rong)?;
        channel_ctx
            .set("send", send_fn)
            .map_err(rpc_error_from_rong)?;

        // ch.close(error?)
        let channel_key = key;
        let page_svc_close = self.clone();
        let outbound_close = outbound;
        let close_fn = JSFunc::new(&ctx, move |error: Optional<JSValue>| {
            let error = error.0.and_then(close_error);
            let page_svc = page_svc_close.clone();
            let channel_key = channel_key.clone();
            let outbound = outbound_close.clone();
            async move {
                if !page_svc
                    .session_work_is_active(Some(channel_key.work_id))
                    .await
                {
                    return Ok(());
                }
                let on_close = {
                    let mut state = page_svc.state.lock().await;
                    state
                        .channels
                        .get(&channel_key)
                        .is_some_and(|channel| channel.token == token)
                        .then(|| state.channels.remove(&channel_key))
                        .flatten()
                        .and_then(|channel| channel.listeners.borrow_mut().on_close.take())
                };
                if let Some(on_close) = on_close
                    && let Some(ctx) = page_svc.get_ctx()
                {
                    let callback_error = error.clone();
                    let _ = with_document_callback_work(
                        Some(channel_key.work_id),
                        outbound.clone(),
                        async move {
                            let info = close_info(&ctx, callback_error.as_ref());
                            on_close.call_async::<_, ()>(None, (info,)).await
                        },
                    )
                    .await;
                }
                page_svc
                    .bridge()
                    .send_ch_close_for_context(
                        &page_svc,
                        Some(channel_key.work_id),
                        outbound.as_ref(),
                        channel_key.id,
                        error,
                    )
                    .map_err(|e| {
                        RongJSError::from(HostError::new(rong::error::E_INTERNAL, e.to_string()))
                    })?;
                Ok(())
            }
        })
        .map_err(rpc_error_from_rong)?;
        channel_ctx
            .set("close", close_fn)
            .map_err(rpc_error_from_rong)?;

        // The channel object installs its data and close dispatchers once, as it is made.
        let listen = JSFunc::new(&ctx, move |on_data: JSFunc, on_close: JSFunc| {
            let mut ls = listeners.borrow_mut();
            ls.on_data = Some(on_data);
            ls.on_close = Some(on_close);
        })
        .map_err(rpc_error_from_rong)?;
        channel_ctx
            .set("listen", listen)
            .map_err(rpc_error_from_rong)?;
        // `subscribe(add, options?)`: `add()` subscribes and returns its unsubscribe, which
        // `options.signal` aborting also runs.
        let subscribe = JSFunc::new(
            &ctx,
            move |ctx: JSContext, add: JSFunc, options: Optional<JSValue>| -> JSResult<JSFunc> {
                crate::lx::subscribe(&ctx, options.0, || add.call::<_, JSFunc>(None, ()))
            },
        )
        .map_err(rpc_error_from_rong)?;
        channel_ctx
            .set("subscribe", subscribe)
            .map_err(rpc_error_from_rong)?;

        let wrap: JSFunc = ctx
            .eval(Source::from_bytes(PAGE_CHANNEL_JS))
            .map_err(rpc_error_from_rong)?;
        wrap.call::<_, JSObject>(None, (channel_ctx,))
            .map_err(rpc_error_from_rong)
    }

    pub(crate) async fn call_or_event_from_native(
        &self,
        ctx: &JSContext,
        func_name: &str,
        args: Option<&str>,
    ) -> JSResult<()> {
        let (func, this) = match self.hooks.get(func_name) {
            Some(hook) => (Some(hook), Some(self.this.require()?)),
            None => (self.actions.get(func_name), None),
        };
        if let Some(func) = func {
            let args_obj = args.and_then(|json| rong::JSObject::from_json_string(ctx, json).ok());
            return match args_obj {
                Some(obj) => func.call_async::<_, ()>(this, (obj,)).await,
                None => func.call_async::<_, ()>(this, ()).await,
            };
        }
        Err(RongJSError::from(HostError::new(
            rong::error::E_INTERNAL,
            format!("No service: {}", func_name),
        )))
    }

    /// Hand a failed View handler to the page, which reports it to `App.onError`.
    pub(crate) fn report_view_failure(&self, failure: &crate::GpuHandlerFailure) {
        let Some(this) = self.this.get() else {
            return;
        };
        let Ok(report) = this.get::<_, JSFunc>("_reportViewFailure") else {
            return;
        };
        let record = serde_json::json!({
            "prop": failure.prop,
            "testId": failure.test_id,
            "action": failure.action,
            "name": failure.name,
            "message": failure.message,
        });
        let ctx = this.context();
        if let Ok(record) = record.to_string().json_to_js_value(&ctx) {
            let _ = report.call::<_, ()>(Some(this), (record,));
        }
    }

    /// Retire the service: queued lifecycle events other than `onUnload` are
    /// dropped and in-flight handlers lose their write path back to the page.
    fn abort_lifetime(&self) {
        let Some(this) = self.this.get() else {
            return;
        };
        if let Ok(abort) = this.get::<_, JSFunc>("_abortLifetime") {
            let _ = abort.call::<_, ()>(Some(this), ());
        }
    }

    fn lock_sensors(&self) -> std::sync::MutexGuard<'_, lingxia_platform::sensors::PageSensors> {
        self.sensors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn mark_terminated(&self) {
        self.terminated.set(true);
        self.lock_sensors().pause();
        retain_owed_unload(&mut self.lifecycle_queue.borrow_mut());
        let Some(this) = self.this.get() else {
            return;
        };
        if let Ok(cancel) = this.get::<_, JSFunc>("_cancelPendingSetData") {
            let _ = cancel.call::<_, ()>(Some(this), ());
        }
    }

    /// Whether the service still holds its JS object (it was not released).
    pub(crate) fn holds_js(&self) -> bool {
        self.this.get().is_some()
    }

    /// Whether the lifecycle pump is still draining events (an owed
    /// `onUnload` included).
    pub(crate) fn lifecycle_pending(&self) -> bool {
        self.lifecycle_pump_running.get() || !self.lifecycle_queue.borrow().is_empty()
    }

    /// Drop every JS value this service holds — its own object, the page's
    /// functions, listeners and pending callbacks — so a retired page, and
    /// once all its pages are gone the Logic context, can be collected.
    /// Idempotent; the service does nothing afterwards.
    pub(crate) fn release_js(&self) {
        self.terminated.set(true);
        self.lock_sensors().pause();
        self.lifecycle_queue.borrow_mut().clear();
        if let Ok(mut state) = self.state.try_lock() {
            state.callback.clear();
            state.state_callback.clear();
            state.channels.clear();
        }
        let Some(object) = self.this.take() else {
            return;
        };
        // The JS object carries its own copy of the service.
        if let Ok(mut own) = object.borrow_mut::<PageSvc>() {
            own.hooks.clear();
            own.actions.clear();
            own.event_emitter = EventEmitter::default();
        };
    }

    /// Queue a lifecycle event and run the queue FIFO off the worker pump.
    ///
    /// One spawned task per event would let the executor reorder them — an
    /// `onReady` handler observably ran before the same entry's `onLoad`. The
    /// queue keeps the pump unblocked while a single drainer preserves the
    /// dispatch order per page service.
    pub(crate) fn enqueue_lifecycle_event(
        &self,
        ctx: &JSContext,
        event: PageLifecycleEvent,
        args: Option<String>,
    ) {
        if self.terminated.get() {
            return;
        }
        if matches!(
            event,
            PageLifecycleEvent::OnHide | PageLifecycleEvent::OnUnload
        ) {
            self.lock_sensors().pause();
        }
        // The result belongs to the navigation that closed the page: it settles here, before the
        // page revealed under it is shown, never after this page's teardown.
        if settles_at_close(event) {
            self.settle_result(ctx);
        }
        self.lifecycle_queue.borrow_mut().push_back((event, args));
        if self.lifecycle_pump_running.get() {
            return;
        }
        self.lifecycle_pump_running.set(true);
        let page_svc = self.clone();
        super::context_lifecycle::spawn(ctx, move |ctx| async move {
            loop {
                let next = next_lifecycle_event(
                    &mut page_svc.lifecycle_queue.borrow_mut(),
                    page_svc.terminated.get(),
                );
                let Some((event, args)) = next else {
                    page_svc.lifecycle_pump_running.set(false);
                    if page_svc.terminated.get() {
                        // The owed `onUnload` has run: nothing uses the
                        // retired service's JS values any more. Settling is
                        // a no-op once its close settled the result.
                        page_svc.settle_result(&ctx);
                        page_svc.release_js();
                    }
                    break;
                };
                if event == PageLifecycleEvent::OnLoad && !page_svc.wait_launch_settled(&ctx).await
                {
                    continue;
                }
                let outcome = page_svc.call_page_event(&ctx, event, args.as_deref()).await;
                if let Err(e) = outcome {
                    let error = super::thrown_error(&ctx, e);
                    let page = page_svc.get_page();
                    if page.document_is_departing() || super::runtime_ctx::session_ended(&ctx) {
                        crate::debug!(
                            "PageInstance event '{}' cancelled: its page or app closed",
                            event
                        )
                        .with_appid(page.appid())
                        .with_path(page.path());
                    } else if error.is(lingxia_error::code::PERMISSION_DENIED) {
                        crate::warn!("PageInstance event '{}' was refused: {}", event, error)
                            .with_appid(page.appid())
                            .with_path(page.path());
                    } else {
                        crate::error!("PageInstance event '{}' failed: {}", event, error)
                            .with_appid(page.appid())
                            .with_path(page.path());
                    }
                }
            }
        });
    }

    /// Settle the opener's `result` once the page has unloaded. Without a
    /// result set it is canceled, for the reason the instance was disposed;
    /// a page that left the stack by Back left by the user.
    pub(crate) fn settle_result(&self, ctx: &JSContext) {
        use crate::page::runtime::CloseReason;
        let reason = match self.page.take_leave_reason() {
            Some(CloseReason::Programmatic) => "api",
            Some(CloseReason::OwnerClosed) => "opener",
            Some(CloseReason::Reclaimed) => "reclaimed",
            Some(CloseReason::AppClosed) => "appClosed",
            Some(_) => "user",
            None if LxApp::from_ctx(ctx).is_ok_and(|app| !app.is_opened()) => "appClosed",
            None => "user",
        };
        self.settle_result_with(reason);
    }

    fn settle_result_with(&self, reason: &str) {
        let Some(this) = self.this.get() else {
            return;
        };
        if let Ok(settle) = this.get::<_, JSFunc>("_settleResult") {
            let _ = settle.call::<_, ()>(Some(this), (reason.to_string(),));
        }
    }

    /// `onLoad` runs after `App.onLaunch` has settled, so pages can rely on
    /// what it set up. The first frame is not held. False if the page was torn
    /// down meanwhile.
    async fn wait_launch_settled(&self, ctx: &JSContext) -> bool {
        let Ok(app) = LxApp::from_ctx(ctx) else {
            return true;
        };
        let mut settled = app.launch_settled.subscribe();
        while !*settled.borrow_and_update() {
            if self.terminated.get() {
                return false;
            }
            // `terminated` has no wake-up of its own.
            let _ = tokio::time::timeout(std::time::Duration::from_millis(100), settled.changed())
                .await;
        }
        !self.terminated.get()
    }

    pub(crate) async fn call_page_event(
        &self,
        ctx: &JSContext,
        event: PageLifecycleEvent,
        args: Option<&str>,
    ) -> JSResult<()> {
        // `this.signal` is aborted by the time `onUnload` runs, however the
        // page leaves: navigating back retires the service only after a
        // grace period, and work must not resolve into the page meanwhile.
        if event == PageLifecycleEvent::OnUnload {
            self.abort_lifetime();
        }
        if let Some(js_func) = self.hooks.get(event.as_str()) {
            let args_obj = args.and_then(|json| rong::JSObject::from_json_string(ctx, json).ok());
            // The caller owns a task-local JSContext for the full async call;
            // avoid Rong's runtime-wide invoke queue across LxApp restarts.
            match args_obj {
                Some(obj) => {
                    js_func
                        .call_async::<_, ()>(Some(self.this.require()?), (obj,))
                        .await
                }
                None => {
                    js_func
                        .call_async::<_, ()>(Some(self.this.require()?), ())
                        .await
                }
            }
        } else {
            // PageInstance lifecycle handlers are optional by design.
            Ok(())
        }
    }

    async fn handle_bridge_ready_internal(
        &mut self,
        work_id: Option<SessionWorkId>,
        outbound: Option<OutboundContext>,
    ) -> JSResult<()> {
        // Before the first data: the View picks its layout in the same frame
        // it first renders data, not a skeleton frame later.
        self.page.push_surface_context();
        // A language change made while this document loaded was pushed
        // before its bridge existed; hand it the current one.
        self.page.push_display_language();
        self.page.push_dev_problems();
        self.page.push_device_region();
        if self.page.holds_first_state() {
            warn!("holdFirstState: the test run holds this page's first state")
                .with_appid(self.page.appid());
            return Ok(());
        }
        let mut state = self.state.lock().await;

        if std::mem::take(&mut state.initial_snapshot_pending) {
            // Serialize the LIVE page data: onLoad may have called setData
            // before the bridge was ready, and the construction-time snapshot
            // would silently miss those writes.
            let this = self.this.require()?;
            let page_data_obj = this
                .get::<_, JSObject>("data")
                .unwrap_or_else(|_| JSObject::new(&this.context()));
            let data = page_data(page_data_obj, is_gpu(outbound.as_ref()))?;

            let new_rev = state.state_rev + 1;
            state.state_rev = new_rev;
            drop(state);

            self.bridge()
                .send_state_snapshot_for_context(
                    self,
                    work_id,
                    outbound.as_ref(),
                    None,
                    new_rev,
                    data,
                )
                .map_err(|e| {
                    RongJSError::from(HostError::new(rong::error::E_INTERNAL, e.to_string()))
                })?;
        } else {
            drop(state);
        }

        self.page.notify_bridge_ready();
        Ok(())
    }

    pub(crate) fn bridge(&self) -> PageBridge {
        self.page.bridge()
    }

    /// The service's Logic context; `None` once the service was released.
    pub(crate) fn get_ctx(&self) -> Option<JSContext> {
        self.this.get().map(|this| this.context())
    }

    pub fn bind_surface(&self, surface: JSObject) -> JSResult<()> {
        self.this.require()?.set("surface", surface)?;
        Ok(())
    }

    pub fn clear_surface(&self) -> JSResult<()> {
        self.this.require()?.delete("surface")?;
        Ok(())
    }

    pub fn bind_opener(&self, opener: JSObject) -> JSResult<()> {
        self.this.require()?.set("opener", opener)?;
        Ok(())
    }

    /// A fresh promise for this page's result, settled once after it unloads.
    /// A result promise handed out earlier settles as canceled by the opener.
    pub fn bind_result(&self) -> JSResult<JSObject> {
        let this = self.this.require()?;
        let bind: JSFunc = this.get("_bindResult")?;
        bind.call::<_, JSObject>(Some(this), ())
    }

    pub fn clear_opener(&self) -> JSResult<()> {
        self.this.require()?.delete("opener")?;
        Ok(())
    }

    /// Move this page's opener and the result it is owed to `to`.
    pub fn hand_over_opener(&self, to: &PageSvc) -> JSResult<()> {
        let this = self.this.require()?;
        let hand_over: JSFunc = this.get("_handOver")?;
        hand_over.call::<_, ()>(Some(this), (to.this.require()?,))
    }

    /// Leave this page as if it closed itself.
    pub fn leave_page(&self) -> Result<(), lingxia_error::Error> {
        self.page
            .owning_lxapp()
            .leave_page_instance(&self.page.instance_id_string())
    }
}

impl PageSvc {
    pub async fn create_in_ctx(
        ctx: &JSContext,
        path: &str,
        page_instance_id: Option<&str>,
    ) -> JSResult<()> {
        super::plugin::ensure_plugin_logic_loaded_for_page_path(ctx, path).await?;
        let lxapp = LxApp::from_ctx(ctx)?;
        let definition_path =
            crate::resolve_page_path(&lxapp, path).unwrap_or_else(|| path.to_string());
        let instance = page_instance_id.and_then(|id| lxapp.get_page_by_instance_id_str(id));
        let gpu = instance.as_ref().map_or_else(
            || lxapp.config().renderer == crate::PageRenderer::Gpu,
            |page| page.renderer() == crate::PageRenderer::Gpu,
        );
        // What `setup` reads before onLoad (`page.name`, `page.params`, `page.visible`), whether
        // the host is a dev build, and the View config's `pullToRefresh` its hooks must match.
        let plugin_id = crate::plugin::parse_plugin_page_path(path).map(|(id, _)| id);
        let logic_failure = ctx
            .get_state::<super::LogicFailure>()
            .filter(|_| plugin_id.is_none())
            .map(|failure| failure.0.clone());
        let identity = serde_json::json!({
            "name": lxapp.page_or_plugin_name_by_path(path),
            "pluginId": plugin_id,
            "params": instance.as_ref().map(|page| page.automation_state().query),
            "visible": instance.as_ref().is_none_or(|page| page.opens_visible()),
            "dev": cfg!(feature = "dev"),
            "pullToRefresh": instance.as_ref().map(|page| page.is_pull_down_refresh_enabled()),
        })
        .to_string();

        let create_page = ctx
            .global()
            .get::<_, JSFunc>("__LX_CREATE_PAGE__")
            .map_err(|e| {
                RongJSError::from(HostError::new(rong::error::E_INTERNAL, e.to_string()))
            })?;

        create_page
            .call::<_, ()>(
                None,
                (
                    path.to_string(),
                    definition_path,
                    page_instance_id.unwrap_or_default().to_string(),
                    gpu,
                    identity,
                    logic_failure,
                ),
            )
            .map_err(|e: RongJSError| e.into_host_in(ctx))
    }

    pub fn get_page(&self) -> PageInstance {
        self.page.clone()
    }
}

impl LxApp {
    pub async fn get_or_create_page_in_ctx(&self, ctx: &JSContext, url: &str) -> JSResult<PageSvc> {
        let page = self.get_or_create_page(url);
        self.ensure_page_svc_in_ctx(ctx, page).await
    }

    /// Resolve the instance a navigation entry will land on (see
    /// `create_page_for_entry`) and return its service.
    pub async fn create_page_for_entry_in_ctx(
        &self,
        ctx: &JSContext,
        url: &str,
    ) -> JSResult<PageSvc> {
        let page = self.create_page_for_entry(url);
        self.ensure_page_svc_in_ctx(ctx, page).await
    }

    /// The service of the page on top of the stack.
    pub async fn current_page_svc_in_ctx(&self, ctx: &JSContext) -> JSResult<PageSvc> {
        let page = self.current_page().map_err(|e| {
            RongJSError::from(HostError::new(rong::error::E_INVALID_STATE, e.to_string()))
        })?;
        self.ensure_page_svc_in_ctx(ctx, page).await
    }

    async fn ensure_page_svc_in_ctx(
        &self,
        ctx: &JSContext,
        page: PageInstance,
    ) -> JSResult<PageSvc> {
        page.wait_webview_ready()
            .await
            .map_err(|e| RongJSError::from(HostError::new(rong::error::E_INTERNAL, e)))?;

        let instance_id = page.instance_id_string();

        // Settle any owed reset BEFORE consulting the registry: inside the
        // deferred-teardown window the map still holds the outgoing service,
        // and handing it out would bind opener ports to a service the flush
        // is about to terminate. Waiting is safe here: in-Logic callers run
        // off the worker's message pump, so the queued creation still
        // executes.
        if let Some(done) = self.flush_page_reset_awaited(&page) {
            match done.await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    return Err(RongJSError::from(HostError::new(
                        rong::error::E_INTERNAL,
                        format!("Failed to rebuild page service: {err}"),
                    )));
                }
                Err(_) => {
                    return Err(RongJSError::from(HostError::new(
                        rong::error::E_INTERNAL,
                        "Page service rebuild was dropped",
                    )));
                }
            }
        }

        super::with_page_svc_map(ctx, |page_svc_map| {
            page_svc_map
                .borrow()
                .get(&instance_id)
                .cloned()
                .ok_or_else(|| {
                    RongJSError::from(HostError::new(
                        rong::error::E_INTERNAL,
                        "PageInstance service not found",
                    ))
                })
        })
    }

    /// Create the isolated page's Logic service on the current JS worker
    /// *before* awaiting WebView setup. Setup itself waits for this so it
    /// never posts CreatePage onto the same worker (that wait deadlocks
    /// `lx.nav.go({ page }, { placement })` on Windows).
    pub async fn prepare_isolated_page_svc(
        &self,
        ctx: &JSContext,
        path: &str,
        page_instance_id: &str,
    ) -> JSResult<()> {
        let page = self
            .get_page_by_instance_id_str(page_instance_id)
            .ok_or_else(|| {
                RongJSError::from(HostError::new(
                    rong::error::E_NOT_FOUND,
                    format!("PageInstance not found: {page_instance_id}"),
                ))
            })?;
        // A scene-owned surface reuses the canonical instance at that path,
        // whose setup creates the service through the worker ack and waits for
        // nothing. Creating it here too would register a second service for
        // the same instance and orphan the bindings of the first.
        if !page.is_isolated() {
            return Ok(());
        }
        PageSvc::create_in_ctx(ctx, path, Some(page_instance_id)).await?;
        page.mark_page_svc_ready();
        Ok(())
    }

    pub async fn get_page_in_ctx_by_instance_id(
        &self,
        ctx: &JSContext,
        page_instance_id: &str,
    ) -> JSResult<PageSvc> {
        let page = self
            .get_page_by_instance_id_str(page_instance_id)
            .ok_or_else(|| {
                RongJSError::from(HostError::new(
                    rong::error::E_NOT_FOUND,
                    format!("PageInstance not found: {page_instance_id}"),
                ))
            })?;

        page.wait_webview_ready()
            .await
            .map_err(|e| RongJSError::from(HostError::new(rong::error::E_INTERNAL, e)))?;

        super::with_page_svc_map(ctx, |page_svc_map| {
            page_svc_map
                .borrow()
                .get(page_instance_id)
                .cloned()
                .ok_or_else(|| {
                    RongJSError::from(HostError::new(
                        rong::error::E_INTERNAL,
                        "PageInstance service not found",
                    ))
                })
        })
    }
}

#[cfg(feature = "dev")]
fn get_current_pages(ctx: JSContext) -> JSResult<Vec<JSObject>> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    // Stack entries are instance ids, and every PageSvc registers under its
    // instance id — each stack slot maps to exactly its own service.
    let instance_ids = lxapp.get_page_stack();
    let mut pages = Vec::new();
    for id in instance_ids {
        if let Some(page_obj) = super::with_page_svc_map(&ctx, |page_svc_map| {
            Ok(page_svc_map
                .borrow()
                .get(&id)
                .and_then(|page_svc| page_svc.this.get()))
        })? {
            pages.push(page_obj);
        }
    }
    Ok(pages)
}

/// For `lxdev test`: a spec calls an action the way the View does, by name.
#[cfg(feature = "dev")]
fn expose_actions(ctx: &JSContext, svc: &JSObject, config: &JSObject) -> JSResult<()> {
    const EXPOSE: &str = "(svc, actions) => { Object.defineProperty(svc, 'actions', \
        { value: Object.freeze({ ...actions }), enumerable: false }); }";
    let expose = ctx.eval::<JSFunc>(Source::from_bytes(EXPOSE))?;
    let actions: rong::JSValue = config.get("actions")?;
    expose.call::<_, ()>(None, (svc.clone(), actions))
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    ctx.register_class::<PageSvc>()?;

    let page_js = Source::from_bytes(include_str!("scripts/Page.js"));
    ctx.eval::<()>(page_js)?;

    #[cfg(feature = "dev")]
    expose_pages(ctx)?;
    Ok(())
}

// For `lxdev test` only; app code reaches a page through its closure.
#[cfg(feature = "dev")]
fn expose_pages(ctx: &JSContext) -> JSResult<()> {
    let get_current_pages = rong::JSFunc::new(ctx, get_current_pages)?;
    ctx.global().set("__lxPageStack", get_current_pages)?;
    ctx.global().set(
        "__lxGetPage",
        rong::JSFunc::new(ctx, |ctx: JSContext, id: String| -> JSResult<JSObject> {
            let app = LxApp::from_ctx(&ctx)?;
            if app.get_page_by_instance_id_str(&id).is_none() {
                return Err(HostError::new(
                    rong::error::E_NOT_FOUND,
                    format!("Page instance disposed: {id}"),
                )
                .into());
            }
            super::with_page_svc_map(&ctx, |pages| {
                pages
                    .borrow()
                    .get(&id)
                    .and_then(|page| page.this.get())
                    .ok_or_else(|| {
                        HostError::new(
                            rong::error::E_NOT_FOUND,
                            format!("Page service not ready: {id}"),
                        )
                        .into()
                    })
            })
        })?,
    )?;

    Ok(())
}

/// Hands `Page.js` the real `setTimeout`/`clearTimeout` for setData batching.
/// Call it right after the timer module is initialised and before any app
/// code runs, so a test clock installed later never holds View updates. The
/// hook is removed afterwards, so app code cannot recapture.
pub(crate) fn capture_real_timers(ctx: &JSContext) -> JSResult<()> {
    ctx.eval::<()>(Source::from_bytes(
        "globalThis.__lxCaptureTimers(); delete globalThis.__lxCaptureTimers;",
    ))
}

/// A page's result settles when its `onUnload` is dispatched, not after it runs.
fn settles_at_close(event: PageLifecycleEvent) -> bool {
    event == PageLifecycleEvent::OnUnload
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Page.js` as the Logic worker runs it: after the runtime's `LxError`, with `page_svc`
    /// standing in for the Rust `PageSvc` class.
    fn load_page_js(ctx: &JSContext, page_svc: &str) -> JSResult<()> {
        crate::appservice::lx_error_classes(ctx, true)?;
        ctx.eval::<()>(Source::from_bytes(page_svc))?;
        ctx.eval::<()>(Source::from_bytes(include_str!("scripts/Page.js")))
    }

    /// `this.signal` is the page's lifetime: live until the runtime retires
    /// the page, aborted then, and not something a page config can replace.
    #[tokio::test(flavor = "current_thread")]
    async fn page_signal_aborts_when_the_page_is_retired() -> JSResult<()> {
        tokio::task::LocalSet::new()
            .run_until(page_signal_contract())
            .await
    }

    async fn page_signal_contract() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        // The Logic worker modules `Page.js` relies on: timers, abort with
        // DOMException, and console for a listener error it reports.
        rong_modules::init(&ctx, ["timer", "event", "exception", "abort", "console"])
            .expect("Logic modules");
        // A stand-in for the Rust `PageSvc` class: `Page.js` only constructs it.
        load_page_js(
            &ctx,
            "globalThis.PageSvc = class { constructor() {} _setData() {} };",
        )?;
        capture_real_timers(&ctx)?;
        let result: String = ctx.eval_async(Source::from_bytes(
            r#"
            (async () => { try {
              __registerPage("pages/home", { data: {} });
              const page = __LX_CREATE_PAGE__("pages/home", null, "p1");
              const before = page.signal instanceof AbortSignal && !page.signal.aborted;
              let heard = false;
              // A throwing listener must not cut teardown short.
              page.signal.addEventListener("abort", () => { throw new Error("page bug"); });
              page.signal.addEventListener("abort", () => { heard = true; });
              page.setData({ late: true });
              let flushSettled = "pending";
              page.flush().then(() => { flushSettled = "resolved"; }, () => { flushSettled = "rejected"; });
              page._cancelPendingSetData();
              page._abortLifetime();
              let refused = false;
              try {
                __registerPage("pages/bad", { signal: null });
                __LX_CREATE_PAGE__("pages/bad", null, "p2");
              } catch (error) {
                refused = /not a lifecycle hook/.test(String(error));
              }
              await Promise.resolve();
              await Promise.resolve();
              return [before, page.signal.aborted, heard, refused, flushSettled].join(",");
            } catch (error) { return `threw: ${error}`; } })()
            "#,
        ))
        .await?;
        // rong stops at the first throwing listener, so `heard` shows only
        // that the throw was contained; the flush still settles.
        assert!(
            result.starts_with("true,true,") && result.ends_with(",true,rejected"),
            "{result}"
        );
        Ok(())
    }

    /// Every `onData` handler hears each payload, `closed` settles once with what either side
    /// closed with, `close(error)` keeps an `Error`'s message, and `send` after the close throws.
    #[tokio::test(flavor = "current_thread")]
    async fn a_page_channel_fans_out_settles_closed_once_and_refuses_a_late_send() -> JSResult<()> {
        tokio::task::LocalSet::new()
            .run_until(page_channel_contract())
            .await
    }

    async fn page_channel_contract() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        crate::appservice::lx_error_classes(&ctx, true)?;
        let wrap: JSFunc = ctx.eval(Source::from_bytes(PAGE_CHANNEL_JS))?;
        ctx.global().set("wrap", wrap)?;
        let result: String = ctx
            .eval_async(Source::from_bytes(
                r#"
            (async () => { try {
              const sent = [], wires = [];
              let deliver, hangUp;
              const raw = (id) => ({
                id,
                listen(onData, onClose) { deliver = onData; hangUp = onClose; },
                subscribe(add) { return add(); },
                send(payload) { sent.push(payload); return Promise.resolve(); },
                close(wire) { wires.push(wire); return Promise.resolve(); },
              });
              const ch = wrap(raw('a'));
              const heard = [];
              ch.onData((v) => heard.push(`one:${v}`));
              const off = ch.onData((v) => heard.push(`two:${v}`));
              await deliver('x');
              off();
              await deliver('y');
              ch.send('out');
              const LxError = globalThis[Symbol.for('lingxia.LxError')];
              const failure = new LxError('sold out');
              failure.code = 'OUT_OF_STOCK';
              ch.close(failure);
              ch.close();
              let late = '';
              try { ch.send('late'); } catch (e) { late = e.code; }
              const own = await ch.closed;

              const peer = wrap(raw('b'));
              hangUp({ error: { code: 'E_ABORT', message: 'gone' } });
              const { error } = await peer.closed;
              return JSON.stringify({
                heard, sent, wires, late,
                own: [own.error.code, own.error.message, Object.isFrozen(own)],
                peer: [error.code, error.name, error instanceof LxError],
              });
            } catch (error) { return `threw: ${error}`; } })()
            "#,
            ))
            .await?;
        assert_eq!(
            result,
            r#"{"heard":["one:x","two:x","one:y"],"sent":["out"],"wires":[{"code":"OUT_OF_STOCK","message":"sold out"}],"late":"BRIDGE_STREAM_CLOSED","own":["OUT_OF_STOCK","sold out",true],"peer":["E_ABORT","AbortError",true]}"#
        );
        Ok(())
    }

    /// A close settles the opener's result at once; `setResult` from `onUnload` (after the close)
    /// no longer changes it and, in a dev build, warns naming the page.
    #[tokio::test(flavor = "current_thread")]
    async fn a_result_settles_at_close_and_ignores_a_later_set_result() -> JSResult<()> {
        assert!(settles_at_close(PageLifecycleEvent::OnUnload));
        assert!(!settles_at_close(PageLifecycleEvent::OnHide));
        tokio::task::LocalSet::new()
            .run_until(result_settles_at_close())
            .await
    }

    async fn result_settles_at_close() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        rong_modules::init(&ctx, ["timer", "event", "exception", "abort", "console"])
            .expect("Logic modules");
        load_page_js(
            &ctx,
            "globalThis.PageSvc = class { constructor() {} _setData() {} };",
        )?;
        capture_real_timers(&ctx)?;
        let result: String = ctx
            .eval_async(Source::from_bytes(
                r#"
            (async () => { try {
              const warnings = [];
              console.warn = (message) => warnings.push(String(message));
              __registerDefinedPage("pages/pick", {
                [Symbol.for("lingxia.page")]: true,
                setup(page) { globalThis.thePage = page; return {}; },
              });
              const identity = JSON.stringify({ name: "pick", dev: true });
              const svc = __LX_CREATE_PAGE__("pages/pick", null, "p1", false, identity);
              const owed = svc._bindResult();
              thePage.setResult({ id: 1 });
              // The navigation closing the page settles it; onUnload runs after.
              svc._settleResult("user");
              thePage.setResult({ id: 2 });
              const first = await owed;
              // Pushed again, the instance owes a new result.
              const again = svc._bindResult();
              svc._settleResult("user");
              const second = await again;
              return JSON.stringify({ first, second, warnings });
            } catch (error) { return `threw: ${error}`; } })()
            "#,
            ))
            .await?;
        let seen: serde_json::Value = serde_json::from_str(&result)
            .map_err(|_| rong::HostError::new(rong::error::E_INTERNAL, result.clone()))?;
        assert_eq!(
            seen["first"],
            serde_json::json!({ "status": "ok", "value": { "id": 1 } })
        );
        assert_eq!(
            seen["second"],
            serde_json::json!({ "status": "canceled", "reason": "user" })
        );
        let warnings = seen["warnings"].as_array().unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0]
                .as_str()
                .unwrap()
                .starts_with("pick: setResult after the page closed")
        );
        Ok(())
    }

    /// `page.native` is the bundled client's factory bound to the page: a call made from the
    /// page reaches the native bridge with that page's id and resolves with the route's answer.
    #[tokio::test(flavor = "current_thread")]
    async fn page_native_calls_reach_the_bridge_for_the_page() -> JSResult<()> {
        tokio::task::LocalSet::new()
            .run_until(page_native_contract())
            .await
    }

    async fn page_native_contract() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        rong_modules::init(&ctx, ["timer", "event", "exception", "abort", "console"])
            .expect("Logic modules");
        load_page_js(
            &ctx,
            "globalThis.PageSvc = class { constructor() {} _setData() {} };",
        )?;
        capture_real_timers(&ctx)?;
        let result: String = ctx
            .eval_async(Source::from_bytes(
                r#"
            (async () => { try {
              __registerDefinedPage("pages/greet", {
                [Symbol.for("lingxia.page")]: true,
                setup(page) { globalThis.thePage = page; return {}; },
              });
              __LX_CREATE_PAGE__("pages/greet", null, "p1", false, "{}");
              let missing = "";
              try { thePage.native; } catch (error) { missing = String(error.message); }
              // What the generated client installs: a client per page that dispatches to the bridge.
              globalThis.__lingxiaNative = {
                invoke: async (route, input, pageId) => `${route}:${input.name}:${pageId}`,
              };
              globalThis.__lingxiaCreatePageNative = (pageId) => ({
                greet: { hello: (input) => __lingxiaNative.invoke("greet.hello", input, pageId) },
              });
              __LX_CREATE_PAGE__("pages/greet", null, "p2", false, "{}");
              const answer = await thePage.native.greet.hello({ name: "ada" });
              return JSON.stringify({ missing, answer, same: thePage.native === thePage.native });
            } catch (error) { return `threw: ${error}`; } })()
            "#,
            ))
            .await?;
        let seen: serde_json::Value = serde_json::from_str(&result)
            .map_err(|_| rong::HostError::new(rong::error::E_INTERNAL, result.clone()))?;
        assert_eq!(seen["answer"], "greet.hello:ada:p2");
        assert_eq!(seen["same"], true);
        assert_eq!(
            seen["missing"],
            "page.native: this lxapp has no native client; no Rust crate serves it"
        );
        Ok(())
    }

    /// A test clock installed after the worker started, but before the first
    /// setData, must not hold the View update: batching uses the timers
    /// captured at worker start. Deterministic: the "real" timers captured at
    /// start are recording stubs, so no executor or wall-clock wait is
    /// involved.
    #[test]
    fn first_set_data_after_a_fake_clock_still_reaches_the_view() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        load_page_js(
            &ctx,
            "globalThis.PageSvc = class { constructor() {} _setData(ops, done) { globalThis.__delivered = ops; done(); } };",
        )?;
        // Everything a page needs but the timer module: its timers are stubs.
        rong_modules::init(&ctx, ["event", "exception", "abort", "console"])
            .expect("Logic modules");
        // The timers present at worker start: stubs that record what they get.
        ctx.eval::<()>(Source::from_bytes(
            r#"
            globalThis.__startTimers = [];
            globalThis.setTimeout = (fn, delay) => { __startTimers.push({ fn, delay }); return __startTimers.length; };
            globalThis.clearTimeout = () => {};
            "#,
        ))?;
        capture_real_timers(&ctx)?;
        let hook_left: bool = ctx.eval(Source::from_bytes(
            "typeof globalThis.__lxCaptureTimers !== 'undefined'",
        ))?;
        assert!(!hook_left, "the capture hook must not outlive worker start");
        let result: String = ctx.eval(Source::from_bytes(
            r#"
            (() => { try {
              // A clock installed later that never fires unless ticked.
              const faked = [];
              globalThis.setTimeout = (fn) => { faked.push(fn); return 1; };
              globalThis.clearTimeout = () => {};
              __registerPage("pages/home", { data: {} });
              const page = __LX_CREATE_PAGE__("pages/home", null, "p1");
              page.setData({ answer: 42 });
              if (faked.length > 0) return "batched on the fake clock";
              if (__startTimers.length !== 1) return `start timers used ${__startTimers.length} times`;
              __startTimers[0].fn();
              return String(JSON.stringify(globalThis.__delivered) || "undelivered");
            } catch (error) { return `threw: ${error}`; } })()
            "#,
        ))?;
        assert!(result.contains("answer"), "{result}");
        Ok(())
    }

    /// A GPU page's writes of one Logic task leave together when it ends; a WebView page's
    /// wait up to 16 ms after the first unsent write and leave as one batch.
    #[test]
    fn set_data_batches_per_task_on_gpu_pages_and_per_window_on_webview_pages() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let sent = |gpu: bool| -> JSResult<i32> {
            let runtime = RongJS::runtime();
            let ctx = runtime.context();
            load_page_js(
                &ctx,
                "globalThis.__sent = 0; globalThis.PageSvc = class { constructor() {} _setData(ops, done) { __sent++; done(); } };",
            )?;
            rong_modules::init(&ctx, ["event", "exception", "abort", "console"])
                .expect("Logic modules");
            // A clock the test advances: timers fire once their due time passes.
            ctx.eval::<()>(Source::from_bytes(
                r#"
                globalThis.__now = 0; globalThis.__timers = new Map(); globalThis.__next = 0;
                globalThis.setTimeout = (fn, delay) => { __timers.set(++__next, { fn, due: __now + delay }); return __next; };
                globalThis.clearTimeout = (id) => { __timers.delete(id); };
                globalThis.__advance = (ms) => {
                  __now += ms;
                  for (const [id, timer] of [...__timers]) if (timer.due <= __now) { __timers.delete(id); timer.fn(); }
                };
                "#,
            ))?;
            capture_real_timers(&ctx)?;
            ctx.eval(Source::from_bytes(format!(
                r#"
                (() => {{
                  __registerPage("pages/home", {{ data: {{}} }});
                  const page = __LX_CREATE_PAGE__("pages/home", null, "p1", {gpu});
                  // Three writes per task, a task every 10 ms for 160 ms.
                  for (let tick = 0; tick < 16; tick++) {{
                    page.setData({{ tick }}); page.setData({{ other: tick }}); page.setData({{ tick: tick + 1 }});
                    __advance(10);
                  }}
                  return __sent;
                }})()
                "#
            )))
        };
        assert_eq!(sent(true)?, 16, "GPU: one batch per task in 160 ms");
        // The window fires at the first 10 ms step past 16 ms: every 20 ms, eight times.
        assert_eq!(sent(false)?, 8, "WebView: one batch per window in 160 ms");
        Ok(())
    }

    /// `route` is the configured path whatever file the renderer built.
    #[test]
    fn route_drops_the_view_file_extension() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        rong_modules::init(&ctx, ["event", "exception", "abort", "console"])
            .expect("Logic modules");
        load_page_js(
            &ctx,
            "globalThis.PageSvc = class { constructor() {} _setData() {} };",
        )?;
        let routes: String = ctx.eval(Source::from_bytes(
            r#"
            ["pages/ui/index.tsx", "pages/ui/index.js", "pages/ui/index"].map((path, i) => {
              __registerPage(path, { data: {} });
              return __LX_CREATE_PAGE__(path, null, `p${i}`).route;
            }).join(",")
            "#,
        ))?;
        assert_eq!(routes, "pages/ui/index,pages/ui/index,pages/ui/index");
        Ok(())
    }

    #[test]
    fn pump_still_delivers_the_unload_queued_before_retirement() {
        use PageLifecycleEvent::*;
        // reLaunch: onUnload queued, then TerminatePage before the pump runs.
        let mut queue = std::collections::VecDeque::from([
            (OnHide, None),
            (OnUnload, None),
            (OnShow, None),
            (OnUnload, None),
        ]);
        retain_owed_unload(&mut queue);
        assert_eq!(
            next_lifecycle_event(&mut queue, true),
            Some((OnUnload, None))
        );
        assert_eq!(next_lifecycle_event(&mut queue, true), None);

        // Retired while a handler was mid-await: the next turn prunes too.
        let mut queue = std::collections::VecDeque::from([(OnReady, None), (OnUnload, None)]);
        assert_eq!(
            next_lifecycle_event(&mut queue, true),
            Some((OnUnload, None))
        );
        assert_eq!(next_lifecycle_event(&mut queue, true), None);

        // Nothing owed: a retired page runs nothing.
        let mut queue = std::collections::VecDeque::from([(OnShow, None)]);
        assert_eq!(next_lifecycle_event(&mut queue, true), None);

        // A live service keeps FIFO order.
        let mut queue = std::collections::VecDeque::from([(OnLoad, None), (OnShow, None)]);
        assert_eq!(
            next_lifecycle_event(&mut queue, false),
            Some((OnLoad, None))
        );
        assert_eq!(
            next_lifecycle_event(&mut queue, false),
            Some((OnShow, None))
        );
    }

    #[tokio::test]
    async fn pending_js_call_is_interrupted_by_request_cancellation() {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        let (cancel_tx, mut cancel_rx) = oneshot::channel();
        cancel_tx.send(()).unwrap();

        let result =
            await_js_call_or_cancel(&ctx, &mut cancel_rx, std::future::pending::<JSResult<()>>())
                .await;

        assert_eq!(result.unwrap_err().code, code::ABORT);
    }

    /// An action's `LxError` reaches the View with its code, message, reason and data, whether
    /// the handler throws, rejects, or fails inside a stream; any other throw is `E_INTERNAL`,
    /// a plain error with a `code` field included.
    #[tokio::test(flavor = "current_thread")]
    async fn a_coded_throw_keeps_its_fields_on_the_way_to_the_view() -> JSResult<()> {
        tokio::task::LocalSet::new()
            .run_until(coded_throw_contract())
            .await
    }

    async fn coded_throw_contract() -> JSResult<()> {
        use rong::{JSEngine, RongJS};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        ctx.eval::<()>(Source::from_bytes(
            r#"
            const LxError = class LxError extends Error {};
            globalThis[Symbol.for("lingxia.LxError")] = LxError;
            const missing = () => Object.assign(new LxError("no order 404"),
              { code: "E_NOT_FOUND", reason: "orderGone", data: { id: 404 } });
            globalThis.spoofs = async () => { throw Object.assign(new Error("gone"), { code: "ENOENT" }); };
            globalThis.throws = () => { throw missing(); };
            globalThis.rejects = async () => { throw missing(); };
            globalThis.streams = async function* () { yield 1; throw missing(); };
            globalThis.crashes = async () => { throw new TypeError("boom"); };
            "#,
        ))?;
        let call = |name: &str| ctx.global().get::<_, JSFunc>(name).unwrap();
        let expect_missing = |error: RpcError| {
            assert_eq!(error.code, "E_NOT_FOUND");
            assert_eq!(error.message.as_deref(), Some("no order 404"));
            assert_eq!(error.reason.as_deref(), Some("orderGone"));
            assert_eq!(
                error.data.as_deref(),
                Some(&serde_json::json!({ "id": 404 }))
            );
        };
        for name in ["throws", "rejects"] {
            let (_tx, mut cancel_rx) = oneshot::channel();
            let result = await_js_call_or_cancel(
                &ctx,
                &mut cancel_rx,
                call(name).call_async::<_, JSValue>(None, ()),
            )
            .await;
            expect_missing(result.unwrap_err());
        }
        let iterator: JSObject = call("streams").call(None, ())?;
        let next = iterator.get::<_, JSFunc>("next")?;
        let first: JSObject = next.call_async(Some(iterator.clone()), ()).await?;
        assert!(!first.get::<_, bool>("done")?);
        let failed = next
            .call_async::<_, JSObject>(Some(iterator.clone()), ())
            .await
            .unwrap_err();
        expect_missing(rpc_error_thrown(&ctx, failed));
        for name in ["crashes", "spoofs"] {
            let (_tx, mut cancel_rx) = oneshot::channel();
            let crashed = await_js_call_or_cancel(
                &ctx,
                &mut cancel_rx,
                call(name).call_async::<_, JSValue>(None, ()),
            )
            .await
            .unwrap_err();
            assert_eq!(crashed.code, code::INTERNAL, "{name}");
        }
        Ok(())
    }

    #[tokio::test]
    async fn queued_channel_turn_is_interrupted_by_page_teardown() {
        let (_previous_tx, previous_rx) = oneshot::channel();
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let (done_tx, done_rx) = oneshot::channel();
        let mut turn = ChannelTurn {
            token: 1,
            work_id: SessionWorkId::for_test(1),
            outbound: None,
            previous: Some(previous_rx),
            cancel_rx,
            _cancel_tx: cancel_tx.clone(),
            done_tx: Some(done_tx),
        };

        cancel_tx.send(true).unwrap();
        assert!(!turn.wait().await);

        drop(turn);
        assert_eq!(done_rx.await, Ok(()));
    }

    #[tokio::test]
    async fn queued_channel_turn_preserves_message_order() {
        let (previous_tx, previous_rx) = oneshot::channel();
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let (done_tx, done_rx) = oneshot::channel();
        let mut turn = ChannelTurn {
            token: 1,
            work_id: SessionWorkId::for_test(1),
            outbound: None,
            previous: Some(previous_rx),
            cancel_rx,
            _cancel_tx: cancel_tx,
            done_tx: Some(done_tx),
        };

        previous_tx.send(()).unwrap();
        assert!(turn.wait().await);

        drop(turn);
        assert_eq!(done_rx.await, Ok(()));
    }

    #[tokio::test]
    async fn notify_cancel_before_task_poll_wins_over_js_callback() {
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        cancel_tx.send(true).unwrap();
        let callback_ran = std::sync::Arc::clone(&ran);
        tokio::select! {
            biased;
            changed = cancel_rx.changed() => {
                assert!(changed.is_ok());
            }
            _ = async move {
                callback_ran.store(true, std::sync::atomic::Ordering::Release);
            } => {}
        }
        assert!(!ran.load(std::sync::atomic::Ordering::Acquire));
    }

    #[test]
    fn queued_work_never_crosses_a_revoked_or_recreated_session() {
        assert!(!active_work_matches(Some(7_u64), None));
        assert!(active_work_matches(Some(7_u64), Some(7)));
        assert!(!active_work_matches(None::<u64>, Some(7)));
        // A late cancel for the old work must not clear the replacement.
        assert!(!active_work_matches(Some(8_u64), Some(7)));
        assert_eq!(cancel_active_work(Some(7_u64), 7), None);
        assert_eq!(cancel_active_work(Some(8_u64), 7), Some(8));
    }

    #[test]
    fn cancelled_work_rejects_late_document_command_families() {
        // Req/Notify/ChOpen/StateSnapshot each enter PageSvc through the same
        // active-work admission guard before they can allocate handlers,
        // streams, channels, or state callbacks. A successor must reject the
        // old id just as a cancelled page does.
        let old = SessionWorkId::for_test(7);
        let successor = SessionWorkId::for_test(8);
        for command in ["Req", "Notify", "ChOpen", "StateSnapshot"] {
            assert!(
                !active_work_matches(None::<SessionWorkId>, Some(old)),
                "cancelled work admitted late {command}"
            );
            assert!(
                !active_work_matches(Some(successor), Some(old)),
                "successor admitted late {command}"
            );
        }
    }

    #[test]
    fn late_begin_cannot_revive_a_cancelled_or_successor_work() {
        let old = SessionWorkId::for_test(7);
        let successor = SessionWorkId::for_test(8);

        assert!(accepts_begin_work(None, old));
        assert!(accepts_begin_work(Some(old), successor));
        assert!(!accepts_begin_work(Some(successor), old));
        assert!(!accepts_begin_work(Some(successor), successor));
    }

    #[test]
    fn channel_key_separates_reused_document_channel_ids() {
        let old = ChannelKey {
            work_id: SessionWorkId::for_test(7),
            id: "updates".to_string(),
        };
        let successor = ChannelKey {
            work_id: SessionWorkId::for_test(8),
            id: "updates".to_string(),
        };
        assert_ne!(old, successor);

        let mut channels = HashMap::new();
        channels.insert(old, 1_u64);
        channels.insert(successor.clone(), 2_u64);
        assert_eq!(channels.len(), 2);
        assert_eq!(channels.get(&successor), Some(&2));
    }

    #[tokio::test]
    async fn callback_task_locals_keep_overlapping_promises_on_their_origin_work() {
        let old = SessionWorkId::for_test(7);
        let successor = SessionWorkId::for_test(8);
        let old_task = with_document_callback_work(Some(old), None, async move {
            tokio::task::yield_now().await;
            DOCUMENT_CALLBACK_WORK.with(|work| work.work_id)
        });
        let successor_task = with_document_callback_work(Some(successor), None, async move {
            tokio::task::yield_now().await;
            DOCUMENT_CALLBACK_WORK.with(|work| work.work_id)
        });

        let (old_seen, successor_seen) = tokio::join!(old_task, successor_task);
        assert_eq!(old_seen, Some(old));
        assert_eq!(successor_seen, Some(successor));
    }
}
