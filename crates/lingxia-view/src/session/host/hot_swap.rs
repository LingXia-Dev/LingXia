//! Dev sessions: a page module swapped in place on the worker, then redrawn.
use super::{Guard, Inner};
use crate::platform::PlatformAdapter;
use std::sync::{Arc, OnceLock};

/// How a swap ended: `Err` when the module could not be swapped in.
pub type SwapReporter = fn(source: &str, outcome: Result<(), String>);

static REPORTER: OnceLock<SwapReporter> = OnceLock::new();

/// Dev sessions: tell `report` how each [`super::ViewHost::swap_module`] ended, so the dev
/// server can say so. The first reporter set stays.
pub fn set_swap_reporter(report: SwapReporter) {
    let _ = REPORTER.set(report);
}

fn report(source: &str, outcome: Result<(), String>) {
    if let Some(report) = REPORTER.get() {
        report(source, outcome);
    }
}

/// How a swap job ended on the worker.
enum Outcome {
    Swapped(super::bridge::Drained),
    /// The module could not swap in; the running one is untouched.
    Kept(String),
}

impl<A: PlatformAdapter> Inner<A> {
    pub(super) fn swap_module(self: &Arc<Self>, source: String) {
        let page = self.lifecycle.page();
        let next = source.clone();
        let started = std::time::Instant::now();
        self.work(
            Guard::Page(page),
            move |inner, session| match session.swap_module(&next) {
                Ok(swapped) => {
                    // A new isolate starts with no timers; a wake armed for the old one goes.
                    if swapped == crate::Swapped::Fresh {
                        inner.drop_timers();
                    }
                    inner.drained(session).map(Outcome::Swapped)
                }
                Err(error) if !session.interrupted() => Ok(Outcome::Kept(error)),
                Err(error) => Err(error),
            },
            move |inner, result| match result {
                Some(Ok(Outcome::Swapped(update))) => {
                    log::info!(
                        target: "lingxia_view",
                        "VIEW_SWAP applied ms={}",
                        started.elapsed().as_millis()
                    );
                    if let Some((connection, update)) = update {
                        inner.publish(connection, update);
                    }
                    let mut main = inner.main();
                    // A later reload evaluates what is now running.
                    main.source = source.clone();
                    main.swap_failure = None;
                    main.failure_left = None;
                    main.dirty = true;
                    drop(main);
                    inner.schedule();
                    report(&source, Ok(()));
                }
                // The page keeps running the module it had and shows why the save did not land.
                Some(Ok(Outcome::Kept(error))) => {
                    inner
                        .adapter
                        .warn(&format!("hot swap kept the running page: {error}"));
                    let mut main = inner.main();
                    main.swap_failure = Some(format!("This save did not apply: {error}"));
                    main.dirty = true;
                    drop(main);
                    inner.schedule();
                    report(&source, Err(error));
                }
                // The new module ran out of time and took the isolate with it: load it afresh,
                // which shows its error page.
                Some(Err(error)) => {
                    inner.adapter.warn(&format!(
                        "hot swap interrupted: {error}; reloading the page"
                    ));
                    // A Logic page's reload needs a new connection, which only its host binds.
                    if !(inner.logic && inner.adapter.restart(inner.lifecycle.connection())) {
                        inner.load(Some(source.clone()));
                    }
                    report(&source, Err(error));
                }
                // The page closed meanwhile; its next open loads the new module.
                None => report(&source, Ok(())),
            },
        );
    }
}
