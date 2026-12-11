//! Page tasks: the mark around a module's evaluation, which runs as no page's task, and the
//! next task `scheduler.yield()` asks for, which runs hidden or not.
use super::*;
use crate::engine::JSContext;
use std::rc::Rc;

pub(super) fn install(context: &JSContext, wanted: &Rc<Cell<bool>>) -> Result<(), String> {
    let wanted = Rc::clone(wanted);
    let asked =
        crate::engine::JSFunc::new(context, move || wanted.set(true)).map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaYield", asked)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `__lingxiaTaskWindow(on)`: the page has an `onContext` pending, whose tasks may load longer.
pub(super) fn install_window(context: &JSContext, window: &Rc<Cell<bool>>) -> Result<(), String> {
    let window = Rc::clone(window);
    let set = crate::engine::JSFunc::new(context, move |on: bool| window.set(on))
        .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaTaskWindow", set)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A task's limit while an `onContext` of its page is pending: 20 s where the plain limit is 3 s,
/// scaled with it in debug builds and tests.
pub(super) fn context_limit() -> Duration {
    use crate::protocol::limits::EVAL_LIMIT_MS;
    eval_limit() * 20_000 / EVAL_LIMIT_MS as u32
}

/// A page task that ran past 1 s (a third of the plain limit, scaled with it) is reported
/// (`VIEW_PERF`).
pub(super) fn report_long(context: &JSContext, spent: Duration) {
    if spent <= eval_limit() / 3 {
        return;
    }
    let _ = context.eval::<()>(Source::from_bytes(format!(
        "__lingxiaLongTask({})",
        spent.as_millis()
    )));
}

/// Marks the end (or, `false`, the start) of a module's evaluation in `context`.
pub(super) fn mark_module(context: &JSContext, evaluated: bool) -> Result<(), String> {
    context
        .eval::<()>(Source::from_bytes(format!(
            "__lingxiaPageTasks({evaluated})"
        )))
        .map_err(|e| e.to_string())
}

impl ViewSession {
    /// Whether the page asked for a next task since the last call.
    pub fn take_yield(&self) -> bool {
        self.yield_wanted.replace(false)
    }

    /// The page's next task: every `scheduler.yield()` asked before it resolves. True when it
    /// left state to render or messages for Logic.
    pub fn run_yields(&mut self) -> Result<bool, String> {
        let ran: u32 = self.execute(|| {
            self.context
                .eval(Source::from_bytes("__lingxiaRunYields()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        self.take_handler_failure()?;
        // Read once the continuations it resumed have run.
        Ok(ran > 0
            && self.execute(|| {
                self.context
                    .eval::<bool>(Source::from_bytes("__lingxiaTimersChanged()"))
                    .map_err(|e| crate::engine::js_error(&self.context, e))
            })?)
    }
}

impl ViewSession {
    /// The page is about to show, or left the screen: a WebGPU canvas opens its context only on
    /// a page about to show, and its resizes wait for one.
    pub fn gpu_canvas_visible(&self, visible: bool) -> Result<(), String> {
        self.eval(if visible {
            "__lingxiaGpuCanvasVisible(true)"
        } else {
            "__lingxiaGpuCanvasVisible(false)"
        })
    }

    /// `lxdev page lose-device`: every live WebGPU device of the page is lost, every canvas
    /// context ends, and each canvas opens one replacement when the page is next about to show.
    /// With `canvas`, only the device that canvas draws with is lost, ending every canvas on it.
    /// Answers `{ devices, canvases }`: the devices lost and the ended canvases' labels.
    pub fn lose_gpu_canvases(&self, canvas: Option<u64>) -> Result<serde_json::Value, String> {
        let call = match canvas {
            Some(id) => format!("__lingxiaGpuCanvasLose(undefined, {id})"),
            None => "__lingxiaGpuCanvasLose()".to_owned(),
        };
        let answer: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(call))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        let answer: serde_json::Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
        match answer["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(answer),
        }
    }
}
