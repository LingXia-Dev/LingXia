use rong::JSEngine;
#[cfg(target_os = "macos")]
pub(super) use rong::jscore::{JSContext, JSFunc, JSObject, JSRuntime, RongJS};
#[cfg(not(target_os = "macos"))]
pub(super) use rong::quickjs::{JSContext, JSFunc, JSObject, JSRuntime, RongJS};

pub(super) fn runtime() -> (JSRuntime, JSContext) {
    let runtime = RongJS::runtime();
    let context = runtime.context();
    #[cfg(not(target_os = "macos"))]
    {
        use rong::quickjs::jit::{self, JitConfig};
        // Unsupported targets retain the interpreter.
        if let Err(error) = jit::init(
            &context,
            JitConfig {
                hot_threshold: 2000,
                ..Default::default()
            },
        ) {
            eprintln!("warning: QuickJS JIT initialization failed: {error:?}");
        }
    }
    (runtime, context)
}
