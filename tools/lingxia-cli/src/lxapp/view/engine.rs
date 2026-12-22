use rong::JSEngine;

#[cfg(target_os = "macos")]
pub(in crate::lxapp) use rong::jscore::{JSContext, JSFunc, JSObject, JSRuntime, RongJS};

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod jscore {
    type Value = <RongJS as rong::JSEngine>::Value;
    pub type RongJS = rong_jscore::JavaScriptCore;
    pub type JSContext = rong::CoreJSContext<<RongJS as rong::JSEngine>::Context>;
    pub type JSRuntime = rong::CoreJSRuntime<<RongJS as rong::JSEngine>::Runtime>;
    pub type JSFunc = rong::CoreJSFunc<Value>;
    pub type JSObject = rong::CoreJSObject<Value>;
}
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub(in crate::lxapp) use jscore::{JSContext, JSFunc, JSObject, JSRuntime, RongJS};

#[cfg(not(any(
    target_os = "macos",
    all(target_os = "windows", target_arch = "x86_64")
)))]
pub(in crate::lxapp) use rong::quickjs::{JSContext, JSFunc, JSObject, JSRuntime, RongJS};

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
    #[cfg(all(
        feature = "quickjs-jit",
        not(any(
            target_os = "macos",
            all(target_os = "windows", target_arch = "x86_64")
        ))
    ))]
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
