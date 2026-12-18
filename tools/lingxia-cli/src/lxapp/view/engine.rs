use rong::JSEngine;

#[cfg(any(
    target_os = "macos",
    all(target_os = "windows", target_arch = "x86_64")
))]
pub(super) use rong::jscore::{JSContext, JSFunc, JSObject, JSRuntime, RongJS};

#[cfg(not(any(
    target_os = "macos",
    all(target_os = "windows", target_arch = "x86_64")
)))]
pub(super) use rong::quickjs::{JSContext, JSFunc, JSObject, JSRuntime, RongJS};

/// JavaScriptCore on Windows commits the entire thread stack and scans it conservatively
/// outside `handle_scope`, so keep Rust's 2 MiB default on JSC while preserving QuickJS's 8 MiB.
#[cfg(any(
    target_os = "macos",
    all(target_os = "windows", target_arch = "x86_64")
))]
pub(super) const WORKER_STACK_SIZE: usize = 2 * 1024 * 1024;

#[cfg(not(any(
    target_os = "macos",
    all(target_os = "windows", target_arch = "x86_64")
)))]
pub(super) const WORKER_STACK_SIZE: usize = 8 * 1024 * 1024;

pub(super) fn runtime() -> (JSRuntime, JSContext) {
    let runtime = RongJS::runtime();
    let context = runtime.context();
    #[cfg(not(any(
        target_os = "macos",
        all(target_os = "windows", target_arch = "x86_64")
    )))]
    {
        use rong::quickjs::jit::{self, JitConfig};
        // Unsupported targets retain the interpreter.
        if let Err(error) = jit::init(
            &context,
            JitConfig {
                hot_threshold: 100,
                max_bytecode_bytes: 64 * 1024,
                deferred: false,
            },
        ) {
            eprintln!("warning: QuickJS JIT initialization failed: {error:?}");
        }
    }
    (runtime, context)
}
