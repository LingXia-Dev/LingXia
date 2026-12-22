//! A JS function one lxapp's Logic handed to native code, and calls into it from anywhere.

use super::context_lifecycle;
use crate::lxapp::{LogicLease, LxApp};
use rong::{JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue, Source};
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// Work spawned in one Logic context of an lxapp; dropping it unrun means that context is gone.
pub(crate) type LogicTask = Box<dyn FnOnce(JSContext) -> Pin<Box<dyn Future<Output = ()>>> + Send>;

/// Calls `fn(...args, signal)` and settles to its JSON text, `null` for `undefined`, or
/// `undefined` when the value has no JSON form.
const CALL_HELPER: &str = r#"(async (fn, argsJson, signal) => {
  const value = await fn(...JSON.parse(argsJson), signal);
  if (value === undefined) return null;
  let json;
  try { json = JSON.stringify(value); } catch (_) { return undefined; }
  return json;
})"#;

struct Slot {
    generation: u32,
    function: Option<JSFunc>,
}

/// The functions one Logic context keeps for native callers; cleared with the context.
pub(crate) struct LogicFunctions {
    context: u64,
    slots: RefCell<Vec<Slot>>,
    helper: RefCell<Option<JSFunc>>,
}

impl JSContextService for LogicFunctions {
    fn on_shutdown(&self) {
        self.slots.borrow_mut().clear();
        self.helper.borrow_mut().take();
    }
}

impl LogicFunctions {
    fn keep(&self, function: JSFunc) -> (usize, u32) {
        let mut slots = self.slots.borrow_mut();
        if let Some(index) = slots.iter().position(|slot| slot.function.is_none()) {
            let slot = &mut slots[index];
            slot.generation = slot.generation.wrapping_add(1);
            slot.function = Some(function);
            return (index, slot.generation);
        }
        slots.push(Slot {
            generation: 0,
            function: Some(function),
        });
        (slots.len() - 1, 0)
    }

    fn get(&self, index: usize, generation: u32) -> Option<JSFunc> {
        let slots = self.slots.borrow();
        let slot = slots.get(index)?;
        (slot.generation == generation)
            .then(|| slot.function.clone())
            .flatten()
    }

    fn release(&self, index: usize, generation: u32) {
        if let Some(slot) = self.slots.borrow_mut().get_mut(index)
            && slot.generation == generation
        {
            slot.function = None;
        }
    }

    fn helper(&self, ctx: &JSContext) -> JSResult<JSFunc> {
        if let Some(helper) = self.helper.borrow().clone() {
            return Ok(helper);
        }
        let helper: JSFunc = ctx.eval(Source::from_bytes(CALL_HELPER))?;
        *self.helper.borrow_mut() = Some(helper.clone());
        Ok(helper)
    }
}

/// Installs the store of a fresh Logic context, the `context`-th the runtime started.
pub(crate) fn install(ctx: &JSContext, context: u64) {
    ctx.set_service(LogicFunctions {
        context,
        slots: RefCell::new(Vec::new()),
        helper: RefCell::new(None),
    });
}

/// The runtime-wide number of the Logic context `ctx` is.
pub(crate) fn context_of(ctx: &JSContext) -> Option<u64> {
    ctx.get_service::<LogicFunctions>()
        .map(|functions| functions.context)
}

/// Spawns `task` in `ctx` unless it is no longer Logic context `context`.
pub(crate) fn spawn_in(ctx: &JSContext, context: u64, task: LogicTask) {
    if context_of(ctx) == Some(context) {
        context_lifecycle::spawn(ctx, task);
    }
}

/// Why a call into another lxapp's Logic did not return a value.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LogicCallError {
    /// The Logic context that kept the function ended: restart, cold restart, channel switch,
    /// eviction, quarantine, or it never started.
    #[error("the Logic context that provided this function has ended")]
    Gone,
    /// The caller's timeout passed first; the function's signal was aborted.
    #[error("the Logic call timed out")]
    Timeout,
    /// The caller cancelled; the function's signal was aborted.
    #[error("the Logic call was cancelled")]
    Canceled,
    /// The function threw or rejected.
    #[error("{code}: {message}")]
    Threw { code: String, message: String },
    /// The function settled with a value that has no JSON form.
    #[error("the Logic function returned a value that is not JSON")]
    NotJson,
}

impl LogicCallError {
    /// The `E_*` code a caller reports this as; a throw keeps its own.
    pub fn code(&self) -> &str {
        use lingxia_error::code;
        match self {
            Self::Gone => code::INVALID_STATE,
            Self::Timeout => code::TIMEOUT,
            Self::Canceled => code::ABORT,
            Self::Threw { code, .. } => code,
            Self::NotJson => code::INVALID_DATA,
        }
    }
}

impl From<LogicCallError> for lingxia_error::Error {
    fn from(error: LogicCallError) -> Self {
        match error {
            LogicCallError::Threw { code, message } => lingxia_error::Error::new(code, message),
            other => lingxia_error::Error::new(other.code().to_string(), other.to_string()),
        }
    }
}

struct Handle {
    app: Weak<LxApp>,
    appid: String,
    context: u64,
    index: usize,
    generation: u32,
}

impl Drop for Handle {
    fn drop(&mut self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let (index, generation) = (self.index, self.generation);
        let _ = app.call_in_logic(
            self.context,
            Box::new(move |ctx| {
                if let Some(functions) = ctx.get_service::<LogicFunctions>() {
                    functions.release(index, generation);
                }
                Box::pin(async {})
            }),
        );
    }
}

/// A JS function one lxapp's Logic passed to a native route, kept in that Logic context.
///
/// Holds ids, not the function: the value stays in its context, which drops it when it
/// shuts down. Send + Sync; a clone names the same function, released when the last drops.
/// A route takes it as an argument, in the provider's own call:
/// `async fn provide(tools: Vec<Tool>, run: LogicFunction)`.
#[derive(Clone)]
pub struct LogicFunction(Arc<Handle>);

impl std::fmt::Debug for LogicFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LogicFunction")
            .field("provider", &self.0.appid)
            .field("context", &self.0.context)
            .field("slot", &(self.0.index, self.0.generation))
            .finish()
    }
}

impl LogicFunction {
    /// For first-party Logic extensions: holds `function` of `ctx`, the calling context.
    #[doc(hidden)]
    pub fn hold(ctx: &JSContext, function: JSFunc) -> JSResult<Self> {
        let app = LxApp::from_ctx(ctx)?;
        let functions = ctx.get_service::<LogicFunctions>().ok_or_else(|| {
            rong::HostError::new(
                rong::error::E_INVALID_STATE,
                "this context keeps no functions for native code",
            )
        })?;
        let (index, generation) = functions.keep(function);
        Ok(Self(Arc::new(Handle {
            app: Arc::downgrade(&app),
            appid: app.appid.clone(),
            context: functions.context,
            index,
            generation,
        })))
    }

    /// The sealed app id of the lxapp whose Logic provided the function.
    pub fn provider(&self) -> &str {
        &self.0.appid
    }

    /// Keeps the provider's current Logic context alive while the lease lives; a lease
    /// on a context that already ended is born dead.
    pub fn lease(&self) -> LogicLease {
        LogicLease::bind(&self.0.app, self.0.context)
    }

    /// Calls the function with `args` and an `AbortSignal` after them, and awaits what it
    /// settles to. It runs as a task of the provider's Logic, which may be the caller's own.
    /// Past `timeout`, or on `cancel`, the signal aborts and this returns at once.
    pub async fn call(
        &self,
        args: Vec<serde_json::Value>,
        cancel: CancellationToken,
        timeout: Duration,
    ) -> Result<serde_json::Value, LogicCallError> {
        let app = self.0.app.upgrade().ok_or(LogicCallError::Gone)?;
        let args = serde_json::Value::Array(args).to_string();
        let (index, generation) = (self.0.index, self.0.generation);
        let (reply, answer) = oneshot::channel();
        // Dropped with the caller, or sent on cancel and timeout: either aborts the signal.
        let (abort, aborted) = oneshot::channel::<()>();
        app.call_in_logic(
            self.0.context,
            Box::new(move |ctx| {
                Box::pin(async move {
                    run(ctx, index, generation, args, reply, aborted).await;
                })
            }),
        )
        .map_err(|_| LogicCallError::Gone)?;
        drop(app);
        tokio::select! {
            answer = answer => answer.unwrap_or(Err(LogicCallError::Gone)),
            _ = cancel.cancelled() => {
                let _ = abort.send(());
                Err(LogicCallError::Canceled)
            }
            _ = tokio::time::sleep(timeout) => {
                let _ = abort.send(());
                Err(LogicCallError::Timeout)
            }
        }
    }

    /// What a route's `LogicFunction` argument binds to: the function its caller passed.
    #[doc(hidden)]
    pub fn __acquire(
        invocation: &crate::host::HostInvocationContext,
    ) -> lingxia_error::Result<Self> {
        if invocation.extension().is_some() {
            return Err(lingxia_error::Error::invalid_state(
                "LogicFunction is for the host's own routes, not a native extension's",
            ));
        }
        invocation.logic_function().ok_or_else(|| {
            lingxia_error::Error::invalid_arg(
                "this route takes a function; pass one after its input",
            )
        })
    }
}

async fn run(
    ctx: JSContext,
    index: usize,
    generation: u32,
    args: String,
    reply: oneshot::Sender<Result<serde_json::Value, LogicCallError>>,
    aborted: oneshot::Receiver<()>,
) {
    let Some(functions) = ctx.get_service::<LogicFunctions>() else {
        return;
    };
    let Some(function) = functions.get(index, generation) else {
        return;
    };
    let prepared = (|| -> JSResult<(JSFunc, JSObject, JSFunc)> {
        let helper = functions.helper(&ctx)?;
        let controller: JSObject = ctx.eval(Source::from_bytes("new AbortController()"))?;
        let abort: JSFunc = controller.get("abort")?;
        Ok((helper, controller, abort))
    })();
    let (helper, controller, abort) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            let error = super::thrown_error(&ctx, error);
            let _ = reply.send(Err(threw(&error)));
            return;
        }
    };
    let signal: JSValue = match controller.get("signal") {
        Ok(signal) => signal,
        Err(error) => {
            let _ = reply.send(Err(threw(&super::thrown_error(&ctx, error))));
            return;
        }
    };
    let call = helper.call_async::<_, JSValue>(None, (function, args, signal));
    tokio::pin!(call);
    tokio::select! {
        settled = &mut call => {
            let _ = reply.send(settle(&ctx, settled));
        }
        _ = aborted => {
            let _ = abort.call::<_, ()>(Some(controller), ());
            // Consume the aborted call's rejection here so it is never reported unhandled; a
            // function that ignores the signal ends with its context.
            let _ = call.await;
        }
    }
}

fn settle(
    ctx: &JSContext,
    settled: JSResult<JSValue>,
) -> Result<serde_json::Value, LogicCallError> {
    let value = settled.map_err(|error| threw(&super::thrown_error(ctx, error)))?;
    if value.is_undefined() {
        return Err(LogicCallError::NotJson);
    }
    if value.is_null() {
        return Ok(serde_json::Value::Null);
    }
    let json: String = value
        .into_value()
        .try_into()
        .map_err(|_| LogicCallError::NotJson)?;
    serde_json::from_str(&json).map_err(|_| LogicCallError::NotJson)
}

fn threw(error: &lingxia_error::Error) -> LogicCallError {
    LogicCallError::Threw {
        code: error.code().to_string(),
        message: error.message().to_string(),
    }
}
