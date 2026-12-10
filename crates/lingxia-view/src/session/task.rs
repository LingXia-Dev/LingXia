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

    /// A lost device: every WebGPU canvas context of the page ends, and each canvas opens one
    /// replacement when the page is next about to show. Answers how many ended.
    pub fn lose_gpu_canvases(&self) -> Result<u32, String> {
        self.execute(|| {
            self.context
                .eval(Source::from_bytes("__lingxiaGpuCanvasLose()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }
}
