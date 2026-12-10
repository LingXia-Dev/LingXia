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
