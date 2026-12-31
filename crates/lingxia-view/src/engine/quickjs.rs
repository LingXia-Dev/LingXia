//! QuickJS adapter: script bytecode cache, the optional Cranelift baseline JIT, bounded microtask draining
//! and preemption.
use super::Engine;

/// QuickJS compares its whole runtime's allocated bytes against this threshold,
/// not growth since the last collection. All pages and the spare share it.
const GC_BACKSTOP: usize = 16 << 20;

pub(crate) struct QuickJs;

/// Refreshes QuickJS's stack top and sets its stack budget to half the OS thread stack remaining
/// below this frame (matching `rong_quickjs`), so `ViewWorker`'s 8 MiB stack yields ~4 MiB for
/// deep JSX trees in debug builds while smaller test threads stay safely bounded.
#[inline(never)]
fn refresh_stack(context: &super::JSContext) {
    use rong_core::engine::JSContextImpl;
    use rong_quickjs_sys as qjs;
    unsafe {
        let runtime = qjs::JS_GetRuntime(*context.as_ref().as_raw());
        refresh_runtime_stack(runtime);
    }
}

#[inline(never)]
unsafe fn refresh_runtime_stack(runtime: *mut rong_quickjs_sys::JSRuntime) {
    use rong_quickjs_sys as qjs;
    let here = 0u8;
    let sp = std::hint::black_box(&here) as *const u8 as usize;
    let limit = stack_low()
        .and_then(|low| sp.checked_sub(low))
        .map(|remaining| (remaining / 2).min(256 * 1024 * 1024))
        .filter(|limit| *limit > 0)
        .unwrap_or(qjs::JS_DEFAULT_STACK_SIZE as usize);
    unsafe {
        qjs::JS_UpdateStackTop(runtime);
        qjs::JS_SetMaxStackSize(runtime, limit);
    }
}

#[cfg(windows)]
fn stack_low() -> Option<usize> {
    unsafe extern "system" {
        fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
    }
    let (mut low, mut high) = (0usize, 0usize);
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    (low != 0).then_some(low)
}

#[cfg(target_vendor = "apple")]
fn stack_low() -> Option<usize> {
    unsafe {
        let this = libc::pthread_self();
        let top = libc::pthread_get_stackaddr_np(this) as usize;
        let size = libc::pthread_get_stacksize_np(this);
        top.checked_sub(size)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn stack_low() -> Option<usize> {
    unsafe {
        if cfg!(any(target_env = "musl", target_env = "ohos"))
            && libc::syscall(libc::SYS_gettid) == libc::getpid() as libc::c_long
        {
            return None;
        }
        let mut attr: libc::pthread_attr_t = std::mem::zeroed();
        if libc::pthread_getattr_np(libc::pthread_self(), &mut attr) != 0 {
            return None;
        }
        let mut addr: *mut libc::c_void = std::ptr::null_mut();
        let mut size: libc::size_t = 0;
        let ok = libc::pthread_attr_getstack(&attr, &mut addr, &mut size) == 0;
        libc::pthread_attr_destroy(&mut attr);
        (ok && !addr.is_null()).then_some(addr as usize)
    }
}

#[cfg(not(any(
    windows,
    target_vendor = "apple",
    target_os = "linux",
    target_os = "android"
)))]
fn stack_low() -> Option<usize> {
    None
}

impl Engine for QuickJs {
    const PREEMPTIBLE: bool = true;
    const HOST_COLLECTIONS: bool = true;
    #[cfg(test)]
    const CODE_CACHE: bool = true;
    #[cfg(test)]
    const PAGE_INTL: bool = true;

    fn refresh_stack(context: &super::JSContext) {
        refresh_stack(context)
    }

    #[cfg(not(feature = "quickjs-jit"))]
    fn init_context(_context: &super::JSContext) {}

    #[cfg(feature = "quickjs-jit")]
    fn init_context(context: &super::JSContext) {
        // rong builds the JIT out where a platform forbids writable code (iOS); elsewhere a
        // sandbox that refuses JIT memory leaves the interpreter.
        // Hot functions are queued and compiled between frames (`compile_between_frames`):
        // compiling inside a frame stalled it, 1.3 s for one heavy frame on a Pixel 3. A page's
        // first render runs most functions a few dozen times, and a compile costs as much as
        // thousands of interpreted runs, hence the threshold.
        let config = rong::quickjs::jit::JitConfig {
            hot_threshold: 3000,
            deferred: true,
            ..Default::default()
        };
        let mode = match rong::quickjs::jit::init(context, config) {
            Ok(true) => "JIT".to_owned(),
            Ok(false) => "interpreter (no JIT on this target)".to_owned(),
            Err(err) => format!("interpreter (JIT refused: {err})"),
        };
        static REPORTED: std::sync::Once = std::sync::Once::new();
        REPORTED
            .call_once(|| log::info!(target: "lingxia_view", "View QuickJS runs on the {mode}"));
    }

    fn defer_collections(context: &super::JSContext) {
        use rong_core::engine::JSContextImpl;
        use rong_quickjs_sys as qjs;
        unsafe {
            let runtime = qjs::JS_GetRuntime(*context.as_ref().as_raw());
            // Automatic GC raises this to 1.5 times the live heap. Lowering it
            // below live bytes would force another full scan on the next allocation.
            if qjs::JS_GetGCThreshold(runtime) < GC_BACKSTOP {
                qjs::JS_SetGCThreshold(runtime, GC_BACKSTOP);
            }
        };
    }

    #[cfg(feature = "quickjs-jit")]
    fn compile_between_frames(context: &super::JSContext, budget: std::time::Duration) -> bool {
        rong::quickjs::jit::compile_pending(context, budget) > 0
    }

    #[cfg(not(feature = "quickjs-jit"))]
    fn compile_between_frames(_context: &super::JSContext, _budget: std::time::Duration) -> bool {
        false
    }

    fn collect_between_frames(context: &super::JSContext) {
        use rong_core::engine::JSContextImpl;
        use rong_quickjs_sys as qjs;
        let runtime = unsafe { qjs::JS_GetRuntime(*context.as_ref().as_raw()) };
        unsafe { qjs::JS_RunGC(runtime) };
        // Only automatic GC recalculates the threshold. A discarded page can
        // leave it very high. Avoid the heap walk on the ordinary 16 MiB path.
        let previous = unsafe { qjs::JS_GetGCThreshold(runtime) };
        let threshold = if previous > GC_BACKSTOP {
            context
                .runtime()
                .memory_usage()
                .and_then(|usage| usage.allocated_bytes)
                .and_then(|bytes| usize::try_from(bytes).ok())
                .map_or(previous, |live| live.saturating_add(live / 2))
        } else {
            GC_BACKSTOP
        };
        unsafe { qjs::JS_SetGCThreshold(runtime, threshold.max(GC_BACKSTOP)) };
    }

    fn evaluate_script(
        context: &super::JSContext,
        name: &str,
        source: &str,
    ) -> Result<(super::JSValue, super::bytecode::Key), String> {
        evaluate(context, name, source)
    }
    fn drain_jobs(context: &super::JSContext) -> Result<(), String> {
        drain_jobs(context)
    }
    fn discard_jobs(context: &super::JSContext) {
        discard_jobs(context)
    }
}

fn drain_jobs(context: &super::JSContext) -> Result<(), String> {
    use rong_core::engine::JSContextImpl;
    use rong_quickjs_sys as qjs;
    // The caller's budget stops a long drain; a chain of branch-free jobs may never poll the
    // interrupt, so the flag is read between jobs too.
    let interrupt = context.runtime().interrupt_handle();
    unsafe {
        let runtime = qjs::JS_GetRuntime(*context.as_ref().as_raw());
        while qjs::JS_IsJobPending(runtime) {
            if interrupt.is_interrupted() {
                return Err(interrupted());
            }
            let mut owner = std::ptr::null_mut();
            if qjs::JS_ExecutePendingJob(runtime, &mut owner) < 0 {
                if owner.is_null() {
                    return Err("VIEW_ACTION: microtask execution failed".into());
                }
                return Err(match describe(owner, qjs::JS_GetException(owner)) {
                    Some(text) => format!("VIEW_ACTION: a microtask threw {text}"),
                    None => interrupted(),
                });
            }
        }
    }
    Ok(())
}

/// Drain under an interrupt before dropping a failed context or running a sibling page.
fn discard_jobs(context: &super::JSContext) {
    use rong_core::engine::JSContextImpl;
    use rong_quickjs_sys as qjs;
    let _interrupt = context.runtime().interrupt_handle().interrupt_scoped();
    unsafe {
        let runtime = qjs::JS_GetRuntime(*context.as_ref().as_raw());
        // Branch-free Promise chains may never poll the interrupt handler. Reject
        // every JS call while draining, so jobs cannot enqueue another callback.
        qjs::JS_UpdateStackTop(runtime);
        qjs::JS_SetMaxStackSize(runtime, 1);
        while qjs::JS_IsJobPending(runtime) {
            let mut owner = std::ptr::null_mut();
            if qjs::JS_ExecutePendingJob(runtime, &mut owner) < 0 && !owner.is_null() {
                qjs::JS_FreeValue(owner, qjs::JS_GetException(owner));
            }
        }
        refresh_runtime_stack(runtime);
    }
}

fn evaluate(
    context: &super::JSContext,
    name: &str,
    source: &str,
) -> Result<(super::JSValue, super::bytecode::Key), String> {
    use super::bytecode::{self, Outcome};
    use rong_core::JSValueImpl;
    use rong_core::engine::JSContextImpl;
    use rong_quickjs_sys as qjs;

    let ctx = *context.as_ref().as_raw();
    // The caller confines this context to its View worker and scopes the interrupt budget.
    unsafe { refresh_runtime_stack(qjs::JS_GetRuntime(ctx)) };
    let started = std::time::Instant::now();
    let key = bytecode::key_for(name, source);
    let cached = bytecode::load(&key).and_then(|(bytes, outcome)| {
        let function = unsafe { read(ctx, &bytes) };
        if function.is_none() {
            bytecode::forget(&key);
        }
        Some((function?, outcome, bytes.len()))
    });
    let (function, outcome, size) = match cached {
        Some(cached) => cached,
        None => {
            let function = unsafe { compile(ctx, name, source)? };
            let bytes = unsafe { write(ctx, function) };
            let size = bytes.as_ref().map_or(0, Vec::len);
            if let Some(bytes) = bytes {
                bytecode::store(key, bytes);
            }
            (function, Outcome::Miss, size)
        }
    };
    bytecode::report(outcome, size, started.elapsed());
    let value = unsafe { run(ctx, function)? };
    let value = super::JSEngineValue::from_owned_raw(ctx, value);
    Ok((super::JSValue::from_raw(context, value), key))
}

unsafe extern "C" {
    // Frees what `JS_WriteObject` allocated; the generated bindings leave it out.
    fn js_free(ctx: *mut rong_quickjs_sys::JSContext, ptr: *mut std::ffi::c_void);
}

/// Parse without running; `run` evaluates the returned script.
unsafe fn compile(
    ctx: *mut rong_quickjs_sys::JSContext,
    name: &str,
    source: &str,
) -> Result<rong_quickjs_sys::JSValue, String> {
    use rong_quickjs_sys as qjs;
    let mut code = source.as_bytes().to_vec();
    // QuickJS requires a trailing NUL even when an explicit source length is supplied.
    code.push(0);
    let fname =
        std::ffi::CString::new(name).unwrap_or_else(|_| std::ffi::CString::new("page.js").unwrap());
    unsafe {
        let function = qjs::JS_Eval(
            ctx,
            code.as_ptr().cast(),
            source.len(),
            fname.as_ptr(),
            (qjs::JS_EVAL_TYPE_GLOBAL | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32,
        );
        if qjs::QJS_IsException(ctx, function) {
            return Err(message(ctx, qjs::JS_GetException(ctx)));
        }
        Ok(function)
    }
}

unsafe fn write(
    ctx: *mut rong_quickjs_sys::JSContext,
    function: rong_quickjs_sys::JSValue,
) -> Option<Vec<u8>> {
    use rong_quickjs_sys as qjs;
    unsafe {
        let mut size = 0usize;
        let buffer =
            qjs::JS_WriteObject(ctx, &mut size, function, qjs::JS_WRITE_OBJ_BYTECODE as i32);
        if buffer.is_null() {
            qjs::JS_FreeValue(ctx, qjs::JS_GetException(ctx));
            return None;
        }
        let bytes = std::slice::from_raw_parts(buffer, size).to_vec();
        js_free(ctx, buffer.cast());
        Some(bytes)
    }
}

/// A script from bytecode this build wrote; `None` when QuickJS refuses it.
unsafe fn read(
    ctx: *mut rong_quickjs_sys::JSContext,
    bytes: &[u8],
) -> Option<rong_quickjs_sys::JSValue> {
    use rong_quickjs_sys as qjs;
    unsafe {
        let function = qjs::JS_ReadObject(
            ctx,
            bytes.as_ptr(),
            bytes.len(),
            qjs::JS_READ_OBJ_BYTECODE as i32,
        );
        if qjs::QJS_IsException(ctx, function) {
            qjs::JS_FreeValue(ctx, qjs::JS_GetException(ctx));
            return None;
        }
        Some(function)
    }
}

/// Run a compiled script (consumed); its completion value.
unsafe fn run(
    ctx: *mut rong_quickjs_sys::JSContext,
    function: rong_quickjs_sys::JSValue,
) -> Result<rong_quickjs_sys::JSValue, String> {
    use rong_quickjs_sys as qjs;
    unsafe {
        let result = qjs::JS_EvalFunction(ctx, function);
        if qjs::QJS_IsException(ctx, result) {
            return Err(message(ctx, qjs::JS_GetException(ctx)));
        }
        Ok(result)
    }
}

/// QuickJS aborts on an interrupt with an uncatchable error; report it as rong does.
fn interrupted() -> String {
    format!(
        "{}: JavaScript execution was interrupted",
        rong::error::E_INTERRUPTED
    )
}

/// Consumes `error`.
unsafe fn message(
    ctx: *mut rong_quickjs_sys::JSContext,
    error: rong_quickjs_sys::JSValue,
) -> String {
    match unsafe { describe(ctx, error) } {
        Some(text) => format!("VIEW_MODULE: {text}"),
        None => interrupted(),
    }
}

/// What a thrown value says, with its stack when it has one; `None` when the engine
/// interrupted the script. Consumes `error`.
unsafe fn describe(
    ctx: *mut rong_quickjs_sys::JSContext,
    error: rong_quickjs_sys::JSValue,
) -> Option<String> {
    use rong_quickjs_sys as qjs;
    unsafe {
        if qjs::JS_IsUncatchableError(error) {
            qjs::JS_FreeValue(ctx, error);
            return None;
        }
        let string = |value: qjs::JSValue| {
            let text = qjs::JS_ToCStringLen2(ctx, std::ptr::null_mut(), value, false);
            if text.is_null() {
                qjs::JS_FreeValue(ctx, qjs::JS_GetException(ctx));
                return None;
            }
            let owned = std::ffi::CStr::from_ptr(text)
                .to_string_lossy()
                .into_owned();
            qjs::JS_FreeCString(ctx, text);
            Some(owned)
        };
        let mut text = string(error).unwrap_or_else(|| "a value that cannot be printed".into());
        if qjs::JS_IsError(error) {
            let stack = qjs::JS_GetPropertyStr(ctx, error, c"stack".as_ptr());
            if qjs::QJS_IsString(ctx, stack)
                && let Some(stack) = string(stack).filter(|stack| !stack.trim().is_empty())
            {
                text.push('\n');
                text.push_str(stack.trim_end());
            }
            qjs::JS_FreeValue(ctx, stack);
        }
        qjs::JS_FreeValue(ctx, error);
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use crate::{ViewApp, session::tests::source};

    #[test]
    fn collection_tracks_the_shared_live_heap_and_releases_its_high_water_mark() {
        use crate::engine::{Engine, RongJS};
        use rong::{JSEngine, Source};
        use rong_core::engine::JSContextImpl;
        use rong_quickjs_sys as qjs;

        let runtime = RongJS::runtime();
        let page = runtime.context();
        let spare = runtime.context();
        let raw = unsafe { qjs::JS_GetRuntime(*page.as_ref().as_raw()) };
        let threshold = || unsafe { qjs::JS_GetGCThreshold(raw) };
        super::QuickJs::defer_collections(&page);
        assert_eq!(threshold(), super::GC_BACKSTOP);

        page.eval::<()>(Source::from_bytes(
            "globalThis.keep = new ArrayBuffer(20 << 20); globalThis.trigger = {}; void 0",
        ))
        .unwrap();
        let raised = threshold();
        assert!(raised > super::GC_BACKSTOP);
        super::QuickJs::defer_collections(&spare);
        assert_eq!(threshold(), raised);
        super::QuickJs::collect_between_frames(&spare);
        let live = runtime.memory_usage().unwrap().allocated_bytes.unwrap() as usize;
        assert!(live >= 20 << 20);
        assert_eq!(threshold(), live + live / 2);

        page.eval::<()>(Source::from_bytes("globalThis.keep = null; void 0"))
            .unwrap();
        super::QuickJs::collect_between_frames(&spare);
        assert_eq!(threshold(), super::GC_BACKSTOP);
    }

    #[test]
    fn unreadable_bytecode_falls_back_to_the_source() {
        use crate::engine::bytecode;
        let module = source("function render(){return h('text',{},'from source')}");
        let key = bytecode::key(&module);
        bytecode::remember(key, vec![1, 2, 3].into());
        let mut app = ViewApp::new(1).unwrap();
        let page = app.create(&module, false).unwrap();
        assert_eq!(
            app.page(page).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
            "from source"
        );
        let (cached, _) = bytecode::load(&key).unwrap();
        assert_ne!(
            &cached[..],
            &[1, 2, 3][..],
            "the compiled script replaced it"
        );
    }
}
