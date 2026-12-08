//! A task is its result plus an async iterable of progress whose return value is that result,
//! so `return yield* task` hands a page stream both. The platform iterators keep their own
//! event shapes; each task maps them to `TransferProgress` here.

use std::cell::Cell;
use std::rc::Rc;

use rong::{JSContext, JSFunc, JSObject, JSResult, JSSymbol, JSValue, Promise};

/// How far a task has got: `fraction` only when `total` is known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TransferProgress {
    pub loaded: f64,
    pub total: Option<f64>,
}

impl TransferProgress {
    pub(crate) fn bytes(loaded: u64, total: Option<u64>) -> Self {
        Self {
            loaded: loaded as f64,
            total: total.filter(|total| *total > 0).map(|total| total as f64),
        }
    }

    fn to_js(self, ctx: &JSContext) -> JSResult<JSObject> {
        let object = JSObject::new(ctx);
        object.set("loaded", self.loaded)?;
        if let Some(total) = self.total {
            object.set("total", total)?;
            object.set("fraction", (self.loaded / total).clamp(0.0, 1.0))?;
        }
        Ok(object)
    }
}

/// Maps one platform event to progress; `None` skips it (state changes, terminal events).
pub(crate) type ProgressMap = Rc<dyn Fn(&JSObject) -> JSResult<Option<TransferProgress>>>;

/// Reads the byte counters of a `{ kind, <loaded>, totalBytes }` platform event.
pub(crate) fn byte_events(loaded: &'static str) -> ProgressMap {
    Rc::new(move |event| {
        let kind = event.get::<_, String>("kind").unwrap_or_default();
        if kind != "progress" && kind != "completed" {
            return Ok(None);
        }
        let Some(done) = event.get::<_, Option<f64>>(loaded).ok().flatten() else {
            return Ok(None);
        };
        let total = event.get::<_, Option<f64>>("totalBytes").ok().flatten();
        Ok(Some(TransferProgress::bytes(
            done as u64,
            total.map(|total| total as u64),
        )))
    })
}

/// Builds the task over a platform iterator and the platform's result. `cancel()`, leaving
/// the progress loop early and aborting `signal` all cancel; the `E_ABORT` such a cancel
/// rejects `result` with is not reported as unhandled, any other rejection is. A cancel
/// `signal` started rejects as [`signal_abort_error`], so `AbortSignal.timeout` reads `E_TIMEOUT`.
pub(crate) fn create_task(
    ctx: &JSContext,
    iterator: JSObject,
    platform_result: Promise,
    controls: &[&str],
    map: ProgressMap,
    signal: Option<JSObject>,
) -> JSResult<JSObject> {
    let task = JSObject::new(ctx);
    let requested = Rc::new(Cell::new(false));
    let mut cancel = None;
    for name in controls {
        let control: JSFunc = iterator.get(*name)?;
        iterator.delete(*name)?;
        if *name == "cancel" {
            let requested = requested.clone();
            let control = JSFunc::new(ctx, move || -> JSResult<Promise> {
                requested.set(true);
                control.call(None, ())
            })?
            .name("cancel")?;
            cancel = Some(control.clone());
            task.set("cancel", control)?;
        } else {
            task.set(*name, control)?;
        }
    }
    let by_signal = Rc::new(Cell::new(false));
    let (signal, listener) = match (signal, &cancel) {
        (Some(signal), Some(cancel)) => {
            validate_abort_signal(Some(&signal))?;
            let listener = bind_abort_signal(
                ctx,
                signal.clone(),
                cancel.clone(),
                requested.clone(),
                by_signal.clone(),
            )?;
            (Some(signal), listener)
        }
        (Some(_), None) => {
            return Err(rong::HostError::new(
                rong::error::E_INTERNAL,
                "a task without cancel() cannot take a signal",
            )
            .into());
        }
        (None, _) => (None, None),
    };
    let signal = signal.map(|signal| (signal, by_signal));
    let result = relay_result(ctx, platform_result, requested, signal, listener)?;
    task.set("result", result.clone())?;
    let symbol = ctx
        .global()
        .get::<_, JSObject>("Symbol")?
        .get::<_, JSSymbol>("asyncIterator")?;
    let claimed = Rc::new(Cell::new(false));
    task.set(
        symbol,
        JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<JSObject> {
            if claimed.replace(true) {
                return Err(rong::HostError::new(
                    rong::error::E_INVALID_STATE,
                    "A task has one progress consumer; create a single observer and share its state",
                )
                .into());
            }
            progress_iterator(&ctx, &iterator, &result, cancel.clone(), map.clone())
        })?,
    )?;
    Ok(task)
}

fn step(
    ctx: &JSContext,
    done: bool,
    value: impl FnOnce(&JSObject) -> JSResult<()>,
) -> JSResult<JSObject> {
    let step = JSObject::new(ctx);
    step.set("done", done)?;
    value(&step)?;
    Ok(step)
}

/// Iterates mapped progress and returns the task's result; leaving early cancels the task.
fn progress_iterator(
    ctx: &JSContext,
    source: &JSObject,
    result: &Promise,
    cancel: Option<JSFunc>,
    map: ProgressMap,
) -> JSResult<JSObject> {
    let iterator = JSObject::new(ctx);
    let next: JSFunc = source.get("next")?;
    let (next_source, next_result) = (source.clone(), result.clone());
    iterator.set(
        "next",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let (source, next, result, map) = (
                next_source.clone(),
                next.clone(),
                next_result.clone(),
                map.clone(),
            );
            async move {
                loop {
                    let raw = match next
                        .call_async::<_, JSObject>(Some(source.clone()), ())
                        .await
                    {
                        Ok(raw) => raw,
                        // The result carries the task's own error; the iterator's is a symptom.
                        Err(error) => {
                            result.clone().into_future::<JSValue>().await?;
                            return Err(error);
                        }
                    };
                    if raw.get::<_, bool>("done").unwrap_or(false) {
                        let value = result.clone().into_future::<JSValue>().await?;
                        return step(&ctx, true, |step| step.set("value", value).map(|_| ()));
                    }
                    let Some(event) = raw.get::<_, Option<JSObject>>("value").ok().flatten() else {
                        continue;
                    };
                    if let Some(progress) = map(&event)? {
                        let progress = progress.to_js(&ctx)?;
                        return step(&ctx, false, |step| step.set("value", progress).map(|_| ()));
                    }
                }
            }
        })?,
    )?;
    let close: Option<JSFunc> = source.get("return").ok();
    let return_source = source.clone();
    iterator.set(
        "return",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let (source, close, cancel) = (return_source.clone(), close.clone(), cancel.clone());
            async move {
                if let Some(cancel) = cancel {
                    let pending: Promise = cancel.call(None, ())?;
                    pending.into_future::<JSValue>().await?;
                }
                if let Some(close) = close {
                    close.call_async::<_, JSValue>(Some(source), ()).await?;
                }
                step(&ctx, true, |_| Ok(()))
            }
        })?,
    )?;
    Ok(iterator)
}

pub(crate) fn validate_abort_signal(signal: Option<&JSObject>) -> JSResult<()> {
    if let Some(signal) = signal {
        let valid = signal.get::<_, bool>("aborted").is_ok()
            && signal.get::<_, JSFunc>("addEventListener").is_ok()
            && signal.get::<_, JSFunc>("removeEventListener").is_ok();
        if !valid {
            return Err(rong::HostError::new(
                rong::error::E_INVALID_ARG,
                "signal must be an AbortSignal",
            )
            .into());
        }
    }
    Ok(())
}

/// The `{ signal }` a waiting call takes.
#[derive(rong::FromJSObject)]
#[ts_skip]
pub(crate) struct SignalOptions {
    pub(crate) signal: Option<JSObject>,
}

/// The caller stopped the call itself (`cancel()`, a newer call superseding it).
pub(crate) fn abort_error() -> rong::RongJSError {
    rong::HostError::new(rong::error::E_ABORT, "the call was aborted")
        .with_name("AbortError")
        .into()
}

/// The rejection for an aborted `signal`: `E_TIMEOUT` when `AbortSignal.timeout` fired it, else
/// `E_ABORT`; `cause` is the signal's reason. A timeout must not read as a silent cancel.
pub(crate) fn signal_abort_error(ctx: &JSContext, signal: &JSObject) -> rong::RongJSError {
    let reason = signal
        .get::<_, JSValue>("reason")
        .ok()
        .and_then(JSValue::into_object);
    let timed_out = reason
        .as_ref()
        .and_then(|reason| reason.get::<_, String>("name").ok())
        .is_some_and(|name| name == "TimeoutError");
    let error: rong::RongJSError = if timed_out {
        rong::HostError::new(rong::error::E_TIMEOUT, "the call timed out")
            .with_name("TimeoutError")
            .into()
    } else {
        abort_error()
    };
    let Some(reason) = reason else {
        return error;
    };
    let value: JSValue = error.into_catch_value(ctx);
    if let Some(object) = value.clone().into_object() {
        let _ = object.set("cause", reason);
    }
    rong::RongJSError::from_thrown_value(value)
}

/// Run `work` until it settles or `signal` aborts. Abort rejects as [`signal_abort_error`] and
/// drops the wait; an already-aborted signal rejects before `work` starts.
pub(crate) async fn abortable<T>(
    ctx: &JSContext,
    signal: Option<JSObject>,
    work: impl std::future::Future<Output = JSResult<T>>,
) -> JSResult<T> {
    let Some(signal) = signal else {
        return work.await;
    };
    validate_abort_signal(Some(&signal))?;
    if signal.get::<_, bool>("aborted")? {
        return Err(signal_abort_error(ctx, &signal));
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let tx = Rc::new(std::cell::RefCell::new(Some(tx)));
    let on_abort = JSFunc::new(ctx, move || {
        if let Some(tx) = tx.borrow_mut().take() {
            let _ = tx.send(());
        }
    })?;
    let options = JSObject::new(ctx);
    options.set("once", true)?;
    let add: JSFunc = signal.get("addEventListener")?;
    add.call::<_, ()>(Some(signal.clone()), ("abort", on_abort.clone(), options))?;
    let outcome = {
        futures::pin_mut!(work);
        match futures::future::select(work, rx).await {
            futures::future::Either::Left((done, _)) => done,
            futures::future::Either::Right(_) => Err(signal_abort_error(ctx, &signal)),
        }
    };
    let remove: JSFunc = signal.get("removeEventListener")?;
    let _ = remove.call::<_, ()>(Some(signal), ("abort", on_abort));
    outcome
}

/// Call `dismiss` when `signal` aborts, or at once if it already has.
pub(crate) fn on_abort(ctx: &JSContext, signal: Option<JSObject>, dismiss: JSFunc) -> JSResult<()> {
    let Some(signal) = signal else {
        return Ok(());
    };
    validate_abort_signal(Some(&signal))?;
    if signal.get::<_, bool>("aborted")? {
        return dismiss.call::<_, ()>(None, ());
    }
    let options = JSObject::new(ctx);
    options.set("once", true)?;
    let add: JSFunc = signal.get("addEventListener")?;
    add.call::<_, ()>(Some(signal.clone()), ("abort", dismiss, options))
}

fn ignore_rejection(promise: &Promise) -> JSResult<()> {
    let ignore = JSFunc::new(&promise.context(), || {})?;
    promise
        .catch()?
        .call::<_, JSObject>(Some(promise.clone().into_object()), (ignore,))?;
    Ok(())
}

/// Cancels through `cancel` when `signal` aborts, at once if it already has, and marks
/// `by_signal` unless `cancel()` came first; returns the listener to remove once the task settles.
fn bind_abort_signal(
    ctx: &JSContext,
    signal: JSObject,
    cancel: JSFunc,
    requested: Rc<Cell<bool>>,
    by_signal: Rc<Cell<bool>>,
) -> JSResult<Option<(JSObject, JSFunc)>> {
    let on_abort = JSFunc::new(ctx, move || -> JSResult<()> {
        if !requested.get() {
            by_signal.set(true);
        }
        // Abort events cannot await controls; callers observe task.result.
        ignore_rejection(&cancel.call::<_, Promise>(None, ())?)
    })?;
    if signal.get::<_, bool>("aborted")? {
        on_abort.call::<_, ()>(None, ())?;
        return Ok(None);
    }
    let add: JSFunc = signal.get("addEventListener")?;
    let options = JSObject::new(ctx);
    options.set("once", true)?;
    add.call::<_, ()>(Some(signal.clone()), ("abort", on_abort.clone(), options))?;
    Ok(Some((signal, on_abort)))
}

/// The `result` the task exposes: it settles as the platform's does. Settling through a
/// relay lets the task see the outcome without itself counting as the one who handled it.
/// The platform's `E_ABORT` for a signal-started cancel becomes the signal's own rejection.
fn relay_result(
    ctx: &JSContext,
    platform: Promise,
    requested: Rc<Cell<bool>>,
    signal: Option<(JSObject, Rc<Cell<bool>>)>,
    listener: Option<(JSObject, JSFunc)>,
) -> JSResult<Promise> {
    let (result, resolve, reject) = ctx.promise()?;
    let release = Rc::new(move || -> JSResult<()> {
        if let Some((signal, on_abort)) = &listener {
            let remove: JSFunc = signal.get("removeEventListener")?;
            remove.call::<_, ()>(Some(signal.clone()), ("abort", on_abort.clone()))?;
        }
        Ok(())
    });
    let fulfilled = {
        let release = release.clone();
        JSFunc::new(ctx, move |value: JSValue| -> JSResult<()> {
            resolve.call::<_, ()>(None, (value,))?;
            release()
        })?
    };
    let relayed = result.clone();
    let rejected = JSFunc::new(
        ctx,
        move |ctx: JSContext, reason: JSValue| -> JSResult<()> {
            let caller_abort = requested.get()
                && reason
                    .clone()
                    .into_object()
                    .and_then(|error| error.get::<_, String>("code").ok())
                    .is_some_and(|code| code == rong::error::E_ABORT);
            let reason = match &signal {
                Some((signal, by_signal)) if caller_abort && by_signal.get() => {
                    signal_abort_error(&ctx, signal).into_catch_value(&ctx)
                }
                _ => reason,
            };
            reject.call::<_, ()>(None, (reason,))?;
            // Marked in the same turn, so the rejection is never seen as unhandled.
            if caller_abort {
                ignore_rejection(&relayed)?;
            }
            release()
        },
    )?;
    platform
        .then()?
        .call::<_, JSObject>(Some(platform.into_object()), (fulfilled, rejected))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rong::{JSEngine, Source};

    fn task_from(ctx: &JSContext, source: &str, result: &str, controls: &[&str]) -> JSObject {
        task_with_signal(ctx, source, result, controls, None)
    }

    fn task_with_signal(
        ctx: &JSContext,
        source: &str,
        result: &str,
        controls: &[&str],
        signal: Option<&str>,
    ) -> JSObject {
        let iterator: JSObject = ctx.eval(Source::from_bytes(source)).unwrap();
        let result: Promise = ctx.eval(Source::from_bytes(result)).unwrap();
        let signal = signal.map(|signal| ctx.eval::<JSObject>(Source::from_bytes(signal)).unwrap());
        let task = create_task(
            ctx,
            iterator,
            result,
            controls,
            byte_events("downloadedBytes"),
            signal,
        )
        .unwrap();
        ctx.global().set("task", task.clone()).unwrap();
        task
    }

    #[test]
    fn the_task_is_its_result_controls_and_one_progress_iterable() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_from(
            &ctx,
            "({ next() { return Promise.resolve({done:true}); }, cancel() { return Promise.resolve(); } })",
            "Promise.resolve(42)",
            &["cancel"],
        );
        let valid: bool = ctx.eval(Source::from_bytes(
            "task.result instanceof Promise && !('then' in task) && !('progress' in task) && typeof task.cancel === 'function' && typeof task[Symbol.asyncIterator] === 'function'",
        )).unwrap();
        assert!(valid);
        let valid: bool = ctx.eval(Source::from_bytes(
            "(() => { const iterator = task[Symbol.asyncIterator](); if ('cancel' in iterator || typeof iterator.next !== 'function') return false; try { task[Symbol.asyncIterator](); return false; } catch (e) { return e.code === 'E_INVALID_STATE'; } })()",
        )).unwrap();
        assert!(valid);
    }

    #[test]
    fn progress_maps_platform_events_and_the_iteration_returns_the_result() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_from(
            &ctx,
            "(() => { const events = [{ kind: 'progress', downloadedBytes: 5 }, { kind: 'paused' }, { kind: 'progress', downloadedBytes: 5, totalBytes: 10 }, { kind: 'completed', downloadedBytes: 10, totalBytes: 10 }]; return { next() { const value = events.shift(); return Promise.resolve(value ? { done: false, value } : { done: true }); } }; })()",
            "Promise.resolve({ path: 'lx://temp/a' })",
            &[],
        );
        let script = "(async () => { const seen = []; const iterator = task[Symbol.asyncIterator](); for (;;) { const step = await iterator.next(); if (step.done) return seen.join('|') + '=>' + step.value.path; seen.push(JSON.stringify(step.value)); } })()";
        let local = tokio::task::LocalSet::new();
        let answer = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(local.run_until(ctx.eval_async::<String>(Source::from_bytes(script))))
            .unwrap();
        assert_eq!(
            answer,
            r#"{"loaded":5}|{"loaded":5,"total":10,"fraction":0.5}|{"loaded":10,"total":10,"fraction":1}=>lx://temp/a"#
        );
    }

    /// A task whose `cancel()` rejects `result` with `E_ABORT`; `fail(code, message)` rejects it
    /// on its own. Progress yields one event and then waits.
    const ABORTABLE: &str = "(() => { \
        let reject; globalThis.result = new Promise((_, r) => { reject = r; }); \
        globalThis.fail = (code, message) => { const e = new Error(message); e.code = code; reject(e); }; \
        globalThis.cancels = 0; let sent = false; \
        return { \
          next() { if (sent) return new Promise(() => {}); sent = true; return Promise.resolve({ done: false, value: { kind: 'progress', downloadedBytes: 1 } }); }, \
          cancel() { cancels += 1; fail('E_ABORT', 'task canceled'); return Promise.resolve(); }, \
        }; })()";

    /// Runs `script` to completion and returns its answer with the messages of the rejections
    /// nothing handled; `None` where the engine cannot track rejections.
    fn unhandled_after(
        runtime: &rong::JSRuntime,
        ctx: &JSContext,
        script: &str,
    ) -> Option<(String, String)> {
        if !ctx.supports_rejection_tracking().unhandled {
            return None;
        }
        ctx.eval::<()>(Source::from_bytes(
            "globalThis.reported = []; globalThis.report = (e) => reported.push(e && e.message);",
        ))
        .unwrap();
        ctx.set_rejection_tracker(rong::RejectionEvents::UNHANDLED, |ctx, event| {
            let rong::RejectionEvent::Unhandled { reason, .. } = event else {
                return Ok(());
            };
            let report: JSFunc = ctx.global().get("report")?;
            report.call::<_, ()>(None, (reason,))
        })
        .unwrap();
        let local = tokio::task::LocalSet::new();
        let answer = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(local.run_until(ctx.eval_async::<String>(Source::from_bytes(script))))
            .unwrap();
        for _ in 0..8 {
            runtime.run_pending_jobs();
        }
        let reported: String = ctx
            .eval(Source::from_bytes("JSON.stringify(reported)"))
            .unwrap();
        Some((answer, reported))
    }

    #[test]
    fn cancel_without_reading_the_result_reports_nothing() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_from(&ctx, ABORTABLE, "result", &["cancel"]);
        let Some((answer, reported)) = unhandled_after(
            &runtime,
            &ctx,
            "(async () => { await task.cancel(); return String(cancels); })()",
        ) else {
            return;
        };
        assert_eq!((answer.as_str(), reported.as_str()), ("1", "[]"));
    }

    #[test]
    fn leaving_the_progress_loop_early_cancels_and_reports_nothing() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_from(&ctx, ABORTABLE, "result", &["cancel"]);
        let Some((answer, reported)) = unhandled_after(
            &runtime,
            &ctx,
            "(async () => { for await (const p of task) { break; } \
             return cancels + ':' + await task.result.then(() => 'resolved', (e) => e.code); })()",
        ) else {
            return;
        };
        assert_eq!((answer.as_str(), reported.as_str()), ("1:E_ABORT", "[]"));
    }

    #[test]
    fn a_canceled_result_still_rejects_with_abort() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_from(&ctx, ABORTABLE, "result", &["cancel"]);
        let Some((answer, reported)) = unhandled_after(
            &runtime,
            &ctx,
            "(async () => { task.cancel(); try { await task.result; return 'resolved'; } \
             catch (e) { return e.code + ' ' + e.message; } })()",
        ) else {
            return;
        };
        assert_eq!(
            (answer.as_str(), reported.as_str()),
            ("E_ABORT task canceled", "[]")
        );
    }

    #[test]
    fn a_failure_the_caller_did_not_cancel_is_still_reported() {
        for (script, expected) in [
            ("fail('E_IO', 'disk full'); 'done'", r#"["disk full"]"#),
            ("fail('E_ABORT', 'lost'); 'done'", r#"["lost"]"#),
            // A real failure that wins the race against a cancel is not the cancel's abort.
            (
                "fail('E_IO', 'disk full'); task.cancel(); 'done'",
                r#"["disk full"]"#,
            ),
        ] {
            let runtime = <rong::RongJS as JSEngine>::runtime();
            let ctx = runtime.context();
            task_from(&ctx, ABORTABLE, "result", &["cancel"]);
            let Some((_, reported)) = unhandled_after(&runtime, &ctx, script) else {
                return;
            };
            assert_eq!(reported, expected, "{script}");
        }
    }

    /// A signal that records its listeners; `abortSignal()` fires them.
    const SIGNAL: &str = "(() => { const listeners = new Set(); globalThis.abortSignal = () => { signal.aborted = true; for (const l of [...listeners]) l(); }; \
        globalThis.listeners = listeners; const signal = { aborted: false, \
        addEventListener(type, l) { listeners.add(l); }, removeEventListener(type, l) { listeners.delete(l); } }; return signal; })()";

    #[test]
    fn aborting_the_signal_cancels_reports_nothing_and_releases_the_listener() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_with_signal(&ctx, ABORTABLE, "result", &["cancel"], Some(SIGNAL));
        let Some((answer, reported)) = unhandled_after(
            &runtime,
            &ctx,
            "(async () => { abortSignal(); const code = await task.result.then(() => 'resolved', (e) => e.code); \
             return cancels + ':' + code + ':' + listeners.size; })()",
        ) else {
            return;
        };
        assert_eq!((answer.as_str(), reported.as_str()), ("1:E_ABORT:0", "[]"));
    }

    #[test]
    fn a_failure_with_a_signal_bound_is_still_reported() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_with_signal(&ctx, ABORTABLE, "result", &["cancel"], Some(SIGNAL));
        let Some((_, reported)) =
            unhandled_after(&runtime, &ctx, "fail('E_IO', 'disk full'); 'done'")
        else {
            return;
        };
        assert_eq!(reported, r#"["disk full"]"#);
        let listeners: i32 = ctx.eval(Source::from_bytes("listeners.size")).unwrap();
        assert_eq!(listeners, 0);
    }

    /// A signal whose abort carries `AbortSignal.timeout`'s reason.
    const TIMEOUT_SIGNAL: &str = "(() => { const listeners = new Set(); \
        globalThis.timeoutReason = Object.assign(new Error('timed out'), { name: 'TimeoutError' }); \
        globalThis.abortSignal = () => { signal.aborted = true; signal.reason = timeoutReason; for (const l of [...listeners]) l(); }; \
        globalThis.listeners = listeners; const signal = { aborted: false, \
        addEventListener(type, l) { listeners.add(l); }, removeEventListener(type, l) { listeners.delete(l); } }; return signal; })()";

    #[test]
    fn a_timed_out_signal_rejects_timeout_and_cancel_stays_abort() {
        for (script, expected) in [
            (
                "(async () => { abortSignal(); return task.result.then(() => 'resolved', \
                 (e) => [e.code, e.name, e.cause === timeoutReason].join(' ')); })()",
                "E_TIMEOUT TimeoutError true",
            ),
            (
                "(async () => { task.cancel(); abortSignal(); return task.result.then(() => 'resolved', \
                 (e) => e.code); })()",
                "E_ABORT",
            ),
        ] {
            let runtime = <rong::RongJS as JSEngine>::runtime();
            let ctx = runtime.context();
            crate::errors::init(&ctx).unwrap();
            task_with_signal(&ctx, ABORTABLE, "result", &["cancel"], Some(TIMEOUT_SIGNAL));
            let Some((answer, reported)) = unhandled_after(&runtime, &ctx, script) else {
                return;
            };
            assert_eq!(
                (answer.as_str(), reported.as_str()),
                (expected, "[]"),
                "{script}"
            );
        }
    }

    #[test]
    fn already_aborted_signal_cancels_without_retaining_listener() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        task_with_signal(
            &ctx,
            ABORTABLE,
            "result",
            &["cancel"],
            Some(
                "({ aborted: true, addEventListener() { throw new Error('must not attach'); }, \
                 removeEventListener() {} })",
            ),
        );
        let Some((answer, reported)) = unhandled_after(
            &runtime,
            &ctx,
            "(async () => cancels + ':' + await task.result.then(() => 'resolved', (e) => e.code))()",
        ) else {
            return;
        };
        assert_eq!((answer.as_str(), reported.as_str()), ("1:E_ABORT", "[]"));
    }

    /// `AbortSignal.timeout` surfaces as `E_TIMEOUT`, any other abort as `E_ABORT`; both keep
    /// the signal's reason as `cause`.
    #[test]
    fn a_signal_abort_rejects_by_its_reason() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        crate::errors::init(&ctx).unwrap();
        let mut seen = Vec::new();
        for name in ["TimeoutError", "AbortError"] {
            let signal: JSObject = ctx
                .eval(Source::from_bytes(format!(
                    "globalThis.reason = Object.assign(new Error('stop'), {{ name: '{name}' }}); \
                     ({{ aborted: true, reason, addEventListener() {{}}, removeEventListener() {{}} }})"
                )))
                .unwrap();
            let local = tokio::task::LocalSet::new();
            let error = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(local.run_until(abortable(&ctx, Some(signal), async {
                    Ok::<(), rong::RongJSError>(())
                })))
                .unwrap_err();
            let error: JSValue = error.into_catch_value(&ctx);
            ctx.global().set("error", error).unwrap();
            let shape: String = ctx
                .eval(Source::from_bytes(
                    "[error.code, error.name, error.cause === reason].join(' ')",
                ))
                .unwrap();
            seen.push(shape);
        }
        assert_eq!(
            seen,
            ["E_TIMEOUT TimeoutError true", "E_ABORT AbortError true"]
        );
    }
}
