//! JavaScriptCore adapter, through Apple's public API only. Nothing preempts script: the budget
//! sets the page's flag and the page's checkpoints stop it. JavaScriptCore drains microtasks when
//! the outermost call returns, inside that call's budget, and collects on its own schedule.
use super::{Engine, Feature};

pub(crate) struct JavaScriptCore;

impl Engine for JavaScriptCore {
    const FEATURES: &'static [Feature] = &[
        Feature::CandidateTransactions,
        Feature::BoundedJobs,
        Feature::ViewChunks,
        Feature::ScriptModules,
    ];
    const PREEMPTIBLE: bool = false;
    #[cfg(test)]
    const HOST_DRAINS_JOBS: bool = false;

    /// No code cache: the public C API has none, so every open compiles the source.
    fn evaluate_script(
        context: &super::JSContext,
        name: &str,
        source: &str,
    ) -> Result<(super::JSValue, super::bytecode::Key), String> {
        let key = super::bytecode::key_for(name, source);
        let value = context
            .eval::<super::JSValue>(rong::Source::from_bytes(source).with_name(name))
            .map_err(|e| format!("UI_MODULE: {}", super::js_error(context, e)))?;
        Ok((value, key))
    }

    /// Jobs already ran when the call that queued them returned.
    fn drain_jobs(_context: &super::JSContext) -> Result<(), String> {
        Ok(())
    }

    /// A failed page's flag stays set, so a job of its that still runs exits at its first
    /// checkpoint.
    fn discard_jobs(_context: &super::JSContext) {}
}
