//! QuickJS adapter: native ESM evaluation, Cranelift baseline JIT, bounded microtask draining
//! and preemption.
use super::{Engine, Feature};

/// Heap growth at which QuickJS collects inside an allocation, as a backstop: View isolates
/// collect between frames instead (`collect_between_frames`).
const GC_BACKSTOP: usize = 16 << 20;

pub(crate) struct QuickJs;

/// Refreshes QuickJS's stack top and sets its stack budget to half the OS thread stack remaining
/// below this frame (matching `rong_quickjs`), so `ViewWorker`'s 8 MiB stack yields ~4 MiB for
/// deep JSX trees in debug builds while smaller test threads stay safely bounded.
#[inline(never)]
pub(crate) fn refresh_stack(context: &super::JSContext) {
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
    const FEATURES: &'static [Feature] = &[
        Feature::CandidateTransactions,
        Feature::BoundedJobs,
        Feature::ViewChunks,
    ];
    const PREEMPTIBLE: bool = true;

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
            qjs::JS_SetGCThreshold(qjs::JS_GetRuntime(*context.as_ref().as_raw()), GC_BACKSTOP)
        };
    }

    fn compile_between_frames(context: &super::JSContext, budget: std::time::Duration) -> bool {
        rong::quickjs::jit::compile_pending(context, budget) > 0
    }

    fn collect_between_frames(context: &super::JSContext) {
        use rong_core::engine::JSContextImpl;
        use rong_quickjs_sys as qjs;
        unsafe {
            let runtime = qjs::JS_GetRuntime(*context.as_ref().as_raw());
            qjs::JS_RunGC(runtime);
            qjs::JS_SetGCThreshold(runtime, GC_BACKSTOP);
        }
    }

    fn evaluate_module(
        context: &super::JSContext,
        source: &str,
        chunks: Option<super::chunks::ChunkLoader>,
        expected_dev_build_id: Option<String>,
    ) -> Result<super::bytecode::Key, String> {
        evaluate(context, "page.js", source, chunks, expected_dev_build_id)
    }
    fn evaluate_auxiliary_module(
        context: &super::JSContext,
        specifier: &str,
        source: &str,
    ) -> Result<super::bytecode::Key, String> {
        evaluate(context, specifier, source, None, None)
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
    // Charged by this thread's CPU time, as the budget is: host load or a frozen process
    // must not fail a page that computed little.
    let started = std::time::Instant::now();
    let clock = super::thread_clock::ThreadClock::current()
        .and_then(|clock| Some((clock, clock.elapsed()?)));
    let spent = || {
        clock
            .and_then(|(clock, from)| Some(clock.elapsed()?.saturating_sub(from)))
            .unwrap_or_else(|| started.elapsed())
    };
    unsafe {
        let runtime = qjs::JS_GetRuntime(*context.as_ref().as_raw());
        while qjs::JS_IsJobPending(runtime) {
            if spent() >= crate::session::eval_budget() {
                return Err("UI_TIMEOUT: microtask budget exceeded".into());
            }
            let mut owner = std::ptr::null_mut();
            if qjs::JS_ExecutePendingJob(runtime, &mut owner) < 0 {
                if owner.is_null() {
                    return Err("UI_ACTION: microtask execution failed".into());
                }
                return Err(match describe(owner, qjs::JS_GetException(owner)) {
                    Some(text) => format!("UI_ACTION: a microtask threw {text}"),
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
    filename: &str,
    source: &str,
    chunks: Option<super::chunks::ChunkLoader>,
    expected_dev_build_id: Option<String>,
) -> Result<super::bytecode::Key, String> {
    use super::bytecode::{self, Outcome};
    use rong_core::engine::JSContextImpl;
    use rong_quickjs_sys as qjs;

    let ctx = *context.as_ref().as_raw();
    let runtime = unsafe { qjs::JS_GetRuntime(ctx) };
    // The caller confines this context to its View worker and scopes the interrupt budget.
    // This isolate is renderer-owned; cleanup restores this same stack limit.
    unsafe {
        refresh_runtime_stack(runtime);
        qjs::JS_SetModuleLoaderFunc(
            runtime,
            Some(normalize_module),
            Some(load_module),
            std::ptr::null_mut(),
        );
    };
    let (result, chunk_error) = super::chunks::with_loader(chunks, expected_dev_build_id, || {
        let started = std::time::Instant::now();
        let key = bytecode::key_for(filename, source);
        let cached = bytecode::load(&key).and_then(|(bytes, outcome)| {
            let module = unsafe { read(ctx, &bytes) };
            // Do not evict valid page bytecode when resolution failed inside the chunk loader.
            if module.is_none() && !super::chunks::has_error() {
                bytecode::forget(&key);
            }
            Some((module?, outcome, bytes.len()))
        });
        if super::chunks::has_error() {
            return Err("UI_MODULE: chunk resolution failed".into());
        }
        let (module, outcome, size) = match cached {
            Some(cached) => cached,
            None => {
                let module = unsafe { compile(ctx, filename, source)? };
                let bytes = unsafe { write(ctx, module) };
                let size = bytes.as_ref().map_or(0, Vec::len);
                if let Some(bytes) = bytes {
                    bytecode::store(key, bytes);
                }
                (module, Outcome::Miss, size)
            }
        };
        bytecode::report(outcome, size, started.elapsed());
        unsafe { run(ctx, module) }.map(|()| key)
    });
    match (result, chunk_error) {
        (Ok(key), _) => Ok(key),
        (Err(_), Some(err)) => Err(err),
        (Err(err), None) => Err(err),
    }
}

unsafe extern "C" {
    // Frees what `JS_WriteObject` allocated; the generated bindings leave it out.
    fn js_free(ctx: *mut rong_quickjs_sys::JSContext, ptr: *mut std::ffi::c_void);
    fn js_strdup(
        ctx: *mut rong_quickjs_sys::JSContext,
        str_: *const std::os::raw::c_char,
    ) -> *mut std::os::raw::c_char;
}

/// Preserves the raw specifier so `load_module` enforces the exact `lx:view/*` allowlist
/// without QuickJS rewriting relative paths against `page.js`.
unsafe extern "C" fn normalize_module(
    ctx: *mut rong_quickjs_sys::JSContext,
    _base_name: *const std::os::raw::c_char,
    module_name: *const std::os::raw::c_char,
    _opaque: *mut std::ffi::c_void,
) -> *mut std::os::raw::c_char {
    unsafe { js_strdup(ctx, module_name) }
}

/// Extracts `*mut JSModuleDef` only when `val` is a module value, releasing the caller refcount
/// (QuickJS's `ctx->loaded_modules` retains its own reference).
unsafe fn into_module_def(
    ctx: *mut rong_quickjs_sys::JSContext,
    val: rong_quickjs_sys::JSValue,
) -> Option<*mut rong_quickjs_sys::JSModuleDef> {
    use rong_quickjs_sys as qjs;
    #[cfg(target_pointer_width = "64")]
    let ptr = {
        if val.tag != qjs::JS_TAG_MODULE as i64 {
            unsafe { qjs::JS_FreeValue(ctx, val) };
            return None;
        }
        unsafe { val.u.ptr as *mut qjs::JSModuleDef }
    };
    #[cfg(target_pointer_width = "32")]
    let ptr = {
        let tag = (val >> 32) as i32;
        if tag != qjs::JS_TAG_MODULE {
            unsafe { qjs::JS_FreeValue(ctx, val) };
            return None;
        }
        (val as usize) as *mut qjs::JSModuleDef
    };
    unsafe { qjs::JS_FreeValue(ctx, val) };
    Some(ptr)
}

unsafe fn throw_loader_error(ctx: *mut rong_quickjs_sys::JSContext, message: &str) {
    use rong_quickjs_sys as qjs;
    let cmsg = std::ffi::CString::new(message)
        .unwrap_or_else(|_| std::ffi::CString::new("UI_MODULE: module load failed").unwrap());
    unsafe {
        let _ = qjs::JS_ThrowTypeError(ctx, c"%s".as_ptr(), cmsg.as_ptr());
    }
}

/// Resolves `lx:view/*` imports through the active chunk loader and per-module bytecode cache.
unsafe extern "C" fn load_module(
    ctx: *mut rong_quickjs_sys::JSContext,
    module_name: *const std::os::raw::c_char,
    _opaque: *mut std::ffi::c_void,
) -> *mut rong_quickjs_sys::JSModuleDef {
    // A panic must not unwind into QuickJS: the host's chunk loader runs in here.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        load_module_inner(ctx, module_name)
    }))
    .unwrap_or_else(|_| {
        let err = "UI_MODULE: the chunk loader panicked".to_string();
        unsafe { throw_loader_error(ctx, &err) };
        super::chunks::record_error(err);
        std::ptr::null_mut()
    })
}

unsafe fn load_module_inner(
    ctx: *mut rong_quickjs_sys::JSContext,
    module_name: *const std::os::raw::c_char,
) -> *mut rong_quickjs_sys::JSModuleDef {
    use super::bytecode::{self, Outcome};
    use rong_quickjs_sys as qjs;

    let specifier = unsafe { std::ffi::CStr::from_ptr(module_name) }
        .to_string_lossy()
        .into_owned();
    let source = match super::chunks::load_active(&specifier) {
        Ok(source) => source,
        Err(err) => {
            unsafe { throw_loader_error(ctx, &err) };
            super::chunks::record_error(err);
            return std::ptr::null_mut();
        }
    };
    let started = std::time::Instant::now();
    let key = bytecode::key_for(&specifier, &source);
    if let Some((bytes, outcome)) = bytecode::load(&key) {
        let val = unsafe {
            qjs::JS_ReadObject(
                ctx,
                bytes.as_ptr(),
                bytes.len(),
                qjs::JS_READ_OBJ_BYTECODE as i32,
            )
        };
        if !unsafe { qjs::QJS_IsException(ctx, val) } {
            if let Some(ptr) = unsafe { into_module_def(ctx, val) } {
                bytecode::report(outcome, bytes.len(), started.elapsed());
                return ptr;
            }
        } else {
            unsafe { qjs::JS_FreeValue(ctx, qjs::JS_GetException(ctx)) };
        }
        bytecode::forget(&key);
    }
    let val = match unsafe { compile(ctx, &specifier, &source) } {
        Ok(val) => val,
        Err(err) => {
            unsafe { throw_loader_error(ctx, &err) };
            super::chunks::record_error(err);
            return std::ptr::null_mut();
        }
    };
    let bytes = unsafe { write(ctx, val) };
    let size = bytes.as_ref().map_or(0, Vec::len);
    if let Some(bytes) = bytes {
        bytecode::store(key, bytes);
    }
    let Some(ptr) = (unsafe { into_module_def(ctx, val) }) else {
        let err = "UI_MODULE: compiled chunk is not a module".to_string();
        unsafe { throw_loader_error(ctx, &err) };
        super::chunks::record_error(err);
        return std::ptr::null_mut();
    };
    bytecode::report(Outcome::Miss, size, started.elapsed());
    ptr
}

/// Parse and resolve without running; `run` evaluates the returned module.
unsafe fn compile(
    ctx: *mut rong_quickjs_sys::JSContext,
    filename: &str,
    source: &str,
) -> Result<rong_quickjs_sys::JSValue, String> {
    use rong_quickjs_sys as qjs;
    let mut code = source.as_bytes().to_vec();
    // QuickJS requires a trailing NUL even when an explicit source length is supplied.
    code.push(0);
    let fname = std::ffi::CString::new(filename)
        .unwrap_or_else(|_| std::ffi::CString::new("page.js").unwrap());
    unsafe {
        let module = qjs::JS_Eval(
            ctx,
            code.as_ptr().cast(),
            source.len(),
            fname.as_ptr(),
            (qjs::JS_EVAL_TYPE_MODULE | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32,
        );
        if qjs::QJS_IsException(ctx, module) {
            return Err(message(ctx, qjs::JS_GetException(ctx)));
        }
        Ok(module)
    }
}

unsafe fn write(
    ctx: *mut rong_quickjs_sys::JSContext,
    module: rong_quickjs_sys::JSValue,
) -> Option<Vec<u8>> {
    use rong_quickjs_sys as qjs;
    unsafe {
        let mut size = 0usize;
        let buffer = qjs::JS_WriteObject(ctx, &mut size, module, qjs::JS_WRITE_OBJ_BYTECODE as i32);
        if buffer.is_null() {
            qjs::JS_FreeValue(ctx, qjs::JS_GetException(ctx));
            return None;
        }
        let bytes = std::slice::from_raw_parts(buffer, size).to_vec();
        js_free(ctx, buffer.cast());
        Some(bytes)
    }
}

/// A module from bytecode this build wrote; `None` when QuickJS refuses it.
unsafe fn read(
    ctx: *mut rong_quickjs_sys::JSContext,
    bytes: &[u8],
) -> Option<rong_quickjs_sys::JSValue> {
    use rong_quickjs_sys as qjs;
    unsafe {
        let module = qjs::JS_ReadObject(
            ctx,
            bytes.as_ptr(),
            bytes.len(),
            qjs::JS_READ_OBJ_BYTECODE as i32,
        );
        if qjs::QJS_IsException(ctx, module) {
            qjs::JS_FreeValue(ctx, qjs::JS_GetException(ctx));
            return None;
        }
        if qjs::JS_ResolveModule(ctx, module) < 0 {
            qjs::JS_FreeValue(ctx, qjs::JS_GetException(ctx));
            qjs::JS_FreeValue(ctx, module);
            return None;
        }
        Some(module)
    }
}

/// Link and evaluate a compiled module; it must settle synchronously.
unsafe fn run(
    ctx: *mut rong_quickjs_sys::JSContext,
    module: rong_quickjs_sys::JSValue,
) -> Result<(), String> {
    use rong_quickjs_sys as qjs;
    unsafe {
        let result = qjs::JS_EvalFunction(ctx, module);
        let error = if qjs::QJS_IsException(ctx, result) {
            Some(qjs::JS_GetException(ctx))
        } else if qjs::JS_PromiseState(ctx, result) == qjs::JSPromiseStateEnum_JS_PROMISE_REJECTED {
            Some(qjs::JS_PromiseResult(ctx, result))
        } else {
            None
        };
        if let Some(error) = error {
            qjs::JS_FreeValue(ctx, result);
            return Err(message(ctx, error));
        }
        let pending =
            qjs::JS_PromiseState(ctx, result) == qjs::JSPromiseStateEnum_JS_PROMISE_PENDING;
        qjs::JS_FreeValue(ctx, result);
        if pending {
            return Err("UI_MODULE: asynchronous module initialization is unsupported".into());
        }
    }
    Ok(())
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
        Some(text) => format!("UI_MODULE: {text}"),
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
    fn esm_exports_and_module_locals_work_in_isolated_pages() {
        let mut app = ViewApp::new(2).unwrap();
        let module =
            source("function render(){return h('text',{},'ESM hello')}") + "\nexport { render };";
        let first = app.create(&module, false).unwrap();
        let second = app.create(&module, false).unwrap();
        for id in [first, second] {
            assert_eq!(
                app.page(id).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
                "ESM hello"
            );
        }
    }

    #[test]
    fn unreadable_bytecode_falls_back_to_the_source() {
        use crate::engine::bytecode;
        let module =
            source("function render(){return h('text',{},'from source')}") + "\nexport { render };";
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
            "the compiled module replaced it"
        );
    }

    #[test]
    fn failed_or_async_modules_do_not_admit_a_page_or_poison_siblings() {
        let mut app = ViewApp::new(1).unwrap();
        for module in [
            "export const broken = ;",
            "throw Error('module rejected'); export {};",
            "await new Promise(()=>{}); export {};",
            "import 'unbundled-package';",
            "export const render = 42;",
        ] {
            let error = app.create(module, false).unwrap_err();
            assert!(error.contains("UI_MODULE"), "{error}");
        }
        let id = app
            .create(
                &(source("function render(){return h('text',{},'healthy')}")
                    + "\nexport {render};"),
                false,
            )
            .unwrap();
        assert_eq!(
            app.page(id).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
            "healthy"
        );
    }

    #[test]
    fn deep_component_tree_with_select_renders_within_stack_budget() {
        let worker = crate::session::host::ViewWorker::spawn("stack-budget-test").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        worker.run(move |app| {
            let module = source(
                "function Layer({depth,children}){return depth<=0?children:h('view',{style:{padding:1}},h(Layer,{depth:depth-1},children));}\
                 function Field({children}){return h('view',{style:{gap:4}},children({'aria-label':'Font'}));}\
                 function Select({items,value}){return h(Field,{},c=>h('select',{value,options:items,'aria-label':c['aria-label'],style:{minHeight:32,paddingLeft:12,paddingRight:12,borderWidth:1,borderColor:'line-strong',backgroundColor:'surface',color:'text'}}));}\
                 const ITEMS=Array.from({length:64},(_,i)=>({value:`Font-${i}`,label:`Font Family ${i}`}));\
                 function render(){return h('page',{},h('scroll',{},h(Layer,{depth:24},h(Select,{items:ITEMS,value:'Font-0'}))));}",
            ) + "\nexport { render };";
            let result = app
                .create(&module, false)
                .and_then(|page| app.page(page)?.layout(480, 640, 1.0));
            let _ = tx.send(result);
        });
        let display = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert!(
            display.nodes.iter().any(|n| n.text == "Font Family 0"),
            "deeply nested <select> on ViewWorker must render without exhausting QuickJS stack"
        );
    }
}
