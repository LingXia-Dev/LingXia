//! The main queue, through libdispatch: posted tasks need no Swift round trip.
use lingxia_view::platform::Task;
use std::ffi::c_void;
use std::time::Duration;

#[cfg(target_vendor = "apple")]
unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    fn dispatch_after_f(
        when: u64,
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    fn dispatch_time(when: u64, delta: i64) -> u64;
}

extern "C" fn run(context: *mut c_void) {
    // SAFETY: boxed by `post_after` and handed to libdispatch exactly once.
    let task = unsafe { Box::from_raw(context.cast::<Task>()) };
    task();
}

/// Runs `task` on the main thread after `delay`, exactly once.
pub(crate) fn post_after(delay: Duration, task: Task) {
    let context = Box::into_raw(Box::new(task)).cast::<c_void>();
    #[cfg(target_vendor = "apple")]
    unsafe {
        let queue = std::ptr::addr_of!(_dispatch_main_q);
        if delay.is_zero() {
            dispatch_async_f(queue, context, run);
        } else {
            let nanos = i64::try_from(delay.as_nanos()).unwrap_or(i64::MAX);
            dispatch_after_f(dispatch_time(0, nanos), queue, context, run);
        }
    }
    #[cfg(not(target_vendor = "apple"))]
    {
        let _ = delay;
        run(context);
    }
}

#[cfg(target_vendor = "apple")]
unsafe extern "C" {
    static _dispatch_source_type_memorypressure: c_void;
    fn dispatch_get_global_queue(identifier: isize, flags: usize) -> *const c_void;
    fn dispatch_source_create(
        kind: *const c_void,
        handle: usize,
        mask: usize,
        queue: *const c_void,
    ) -> *mut c_void;
    fn dispatch_source_set_event_handler_f(
        source: *mut c_void,
        handler: extern "C" fn(*mut c_void),
    );
    fn dispatch_resume(object: *mut c_void);
}

/// `DISPATCH_MEMORYPRESSURE_WARN | DISPATCH_MEMORYPRESSURE_CRITICAL`.
#[cfg(target_vendor = "apple")]
const MEMORY_PRESSURE: usize = 0x2 | 0x4;

#[cfg(target_vendor = "apple")]
extern "C" fn memory_pressure(_: *mut c_void) {
    lingxia_view::ViewWorker::release_spares();
}

/// Memory runs low (iOS and macOS alike): every View worker drops its spare context. Once per
/// process; the source lives as long as it.
pub(crate) fn watch_memory_pressure() {
    #[cfg(target_vendor = "apple")]
    {
        static WATCH: std::sync::Once = std::sync::Once::new();
        WATCH.call_once(|| {
            // SAFETY: the memory-pressure source type and a global queue are process-lived; the
            // source is resumed once and never released, as a process-wide watch is.
            unsafe {
                let source = dispatch_source_create(
                    &raw const _dispatch_source_type_memorypressure,
                    0,
                    MEMORY_PRESSURE,
                    dispatch_get_global_queue(0, 0),
                );
                if !source.is_null() {
                    dispatch_source_set_event_handler_f(source, memory_pressure);
                    dispatch_resume(source);
                }
            }
        });
    }
}
