//! Test helpers that watch a held JS value go: an object whose Rust data counts its drop, and
//! collection until it does. Apple's system JavaScriptCore has no synchronous collection, so this
//! also runs its timers and waits, as rong's own tests do.
use rong::{Class, JSContext, JSObject, JSResult, JSRuntime, js_class, js_method};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[js_class]
struct Tracked {
    drops: Rc<Cell<usize>>,
}

#[js_class]
impl Tracked {
    #[js_method(constructor)]
    fn _new() -> JSResult<()> {
        Err(rong::HostError::new(rong::error::E_INTERNAL, "host-made").into())
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

/// An object that adds one to `drops` once the engine frees it.
pub(crate) fn tracked(ctx: &JSContext, drops: &Rc<Cell<usize>>) -> JSObject {
    if Class::lookup::<Tracked>(ctx).is_err() {
        ctx.register_hidden_class::<Tracked>()
            .expect("the tracked class registers");
    }
    Class::lookup::<Tracked>(ctx)
        .expect("the tracked class is registered")
        .instance(Tracked {
            drops: drops.clone(),
        })
}

pub(crate) fn collect_until(runtime: &JSRuntime, what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{what} never happened"
        );
        runtime.run_gc();
        let _ = runtime.run_engine_timers();
        std::thread::sleep(Duration::from_millis(10));
    }
}
