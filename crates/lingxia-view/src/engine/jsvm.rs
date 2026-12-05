//! JSVM adapter. Nothing preempts script: the budget sets the page's flag and the page's
//! checkpoints stop it. The host decides when microtasks run; JSVM collects on its own schedule.
//! Not yet run on a device.
use super::{Engine, Feature};

pub(crate) struct Jsvm;

impl Engine for Jsvm {
    const FEATURES: &'static [Feature] = &[
        Feature::CandidateTransactions,
        Feature::BoundedJobs,
        Feature::ViewChunks,
        Feature::ScriptModules,
    ];
    const PREEMPTIBLE: bool = false;
    #[cfg(test)]
    const PAGE_INTL: bool = true;

    /// No code cache yet: every open compiles the source.
    fn evaluate_script(
        context: &super::JSContext,
        name: &str,
        source: &str,
    ) -> Result<(super::JSValue, super::bytecode::Key), String> {
        let key = super::bytecode::key_for(name, source);
        let value = context
            .eval::<super::JSValue>(rong::Source::from_bytes(source).with_name(name))
            .map_err(|e| format!("VIEW_MODULE: {}", super::js_error(context, e)))?;
        Ok((value, key))
    }

    /// Bounded by the checkpoints: a runaway job ends once the budget sets the page's flag.
    fn drain_jobs(context: &super::JSContext) -> Result<(), String> {
        context.runtime().run_pending_jobs();
        Ok(())
    }

    /// A failed page's flag stays set, so a job of its that still runs exits at its first
    /// checkpoint.
    fn discard_jobs(_context: &super::JSContext) {}
}
