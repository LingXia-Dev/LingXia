use crate::ViewSession;
use crate::engine::RongJS;
use rong::JSEngine;
use std::collections::HashMap;

/// Native-owned identity; never reuse an id after its context is discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewPageId(u64);

/// One isolate per app. Construct, access and drop on the app's View executor.
/// Contexts contain no host capabilities; these ids confer no route authority.
pub struct ViewApp {
    // Drop contexts before the runtime that owns them.
    pages: HashMap<ViewPageId, ViewSession>,
    runtime: crate::engine::JSRuntime,
    budget: std::sync::Arc<crate::engine::budget::Budget>,
    next: u64,
    limit: usize,
    worker_key: Option<String>,
    chunks: Option<crate::engine::chunks::ChunkLoader>,
}

impl ViewApp {
    pub fn new(page_limit: usize) -> Result<Self, String> {
        if page_limit == 0 || page_limit > 64 {
            return Err("VIEW_LIMIT: page limit must be between 1 and 64".into());
        }
        let runtime = RongJS::runtime();
        let budget = crate::engine::budget::Budget::new(&runtime);
        Ok(Self {
            pages: HashMap::new(),
            runtime,
            budget,
            next: 1,
            limit: page_limit,
            worker_key: None,
            chunks: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn set_chunks(&mut self, chunks: Option<crate::engine::chunks::ChunkLoader>) {
        self.chunks = chunks;
    }

    pub(crate) fn set_worker_key(&mut self, key: Option<String>) {
        self.worker_key = key;
    }

    pub fn create(&mut self, source: &str, logic: bool) -> Result<ViewPageId, String> {
        self.create_with_console(source, logic, None)
    }

    /// As [`Self::create`], with the page's `console` lines going to `console`.
    pub(crate) fn create_with_console(
        &mut self,
        source: &str,
        logic: bool,
        console: Option<crate::engine::console::ConsoleSink>,
    ) -> Result<ViewPageId, String> {
        if self.pages.len() >= self.limit {
            return Err("VIEW_LIMIT: discard a page before creating another context".into());
        }
        let next = self
            .next
            .checked_add(1)
            .ok_or("VIEW_LIMIT: page identities exhausted")?;
        let chunks = self.chunks.clone().or_else(|| {
            self.worker_key
                .as_deref()
                .and_then(crate::engine::chunks::app_chunks)
        });
        let session = ViewSession::with_runtime(
            self.runtime.clone(),
            self.budget.clone(),
            source,
            logic,
            console,
            chunks,
        )?;
        let id = ViewPageId(self.next);
        self.next = next;
        self.pages.insert(id, session);
        Ok(id)
    }

    pub fn page(&mut self, id: ViewPageId) -> Result<&mut ViewSession, String> {
        self.pages
            .get_mut(&id)
            .ok_or_else(|| "VIEW_PAGE: discarded context".into())
    }

    pub fn discard(&mut self, id: ViewPageId) -> bool {
        let discarded = self.pages.remove(&id).is_some();
        if discarded {
            // The page's JS graph is garbage now: the engine's own timers would collect it
            // later, a page close is the moment to hand it back.
            self.runtime.run_gc();
        }
        discarded
    }

    /// Runs the engine's own deferred work due on this thread (JavaScriptCore's timed
    /// collections and heap sweeping) and returns when to run it again; `None` when the
    /// engine has none. Only between jobs: never while a page's JavaScript runs.
    pub fn run_engine_timers(&self) -> Option<std::time::Duration> {
        self.runtime.run_engine_timers()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::{CHECK, page, source};

    #[test]
    fn runaway_action_microtasks_are_drained_before_a_sibling_runs() {
        crate::session::tests::hard_deadline(|| {
            crate::session::tests::short_limit();
            if !crate::session::tests::bounded_jobs() {
                return;
            }
            let mut app = ViewApp::new(2).unwrap();
            let bad = app.create(&source("function render(){return h('button',{onClick:()=>{const loop=()=>{if(__lx_load(__lx_abort,0))throw __lx_abort;Promise.resolve().then(loop)};loop()}},'run')}"), false).unwrap();
            let good = app
                .create(
                    &source("function render(){return h('text',{},'healthy')}"),
                    false,
                )
                .unwrap();
            let page = app.page(bad).unwrap();
            let frame = page.layout(300, 500, 1.0).unwrap();
            assert!(
                page.click(page.generation(), frame.nodes[0].on_click.unwrap())
                    .unwrap_err()
                    .starts_with("VIEW_TIMEOUT:")
            );
            app.discard(bad);
            assert_eq!(
                app.page(good).unwrap().layout(300, 500, 1.0).unwrap().nodes[0].text,
                "healthy"
            );
        });
    }

    #[test]
    fn page_contexts_are_isolated_and_discarded_ids_cannot_target_replacements() {
        let mut app = ViewApp::new(2).unwrap();
        let source = source(
            "let moduleCount=0;function render(){const n=useLocal(0);return h('button',{onClick:()=>{n.set(n.value+1);moduleCount++}},`${n.value}/${moduleCount}`)}",
        );
        let a = app.create(&source, false).unwrap();
        let b = app.create(&source, false).unwrap();
        assert!(app.create(&source, false).is_err());
        let first = app.page(a).unwrap().layout(300, 500, 1.0).unwrap();
        app.page(a)
            .unwrap()
            .click(
                crate::session::lifecycle::CommitTicket::new(1),
                first.nodes[0].on_click.unwrap(),
            )
            .unwrap();
        assert_eq!(
            app.page(a).unwrap().layout(300, 500, 1.0).unwrap().nodes[0].text,
            "1/1"
        );
        assert_eq!(
            app.page(b).unwrap().layout(300, 500, 1.0).unwrap().nodes[0].text,
            "0/0"
        );
        app.page(a).unwrap().reset().unwrap();
        assert!(
            !app.page(a)
                .unwrap()
                .click(
                    crate::session::lifecycle::CommitTicket::new(1),
                    first.nodes[0].on_click.unwrap()
                )
                .unwrap()
        );
        assert_eq!(
            app.page(a).unwrap().layout(300, 500, 1.0).unwrap().nodes[0].text,
            "0/1"
        );
        assert!(app.discard(a));
        assert!(!app.discard(a));
        let c = app.create(&source, false).unwrap();
        assert_ne!(a, c);
        assert!(
            app.page(a)
                .err()
                .is_some_and(|e| e.starts_with("VIEW_PAGE:"))
        );
        assert_eq!(
            app.page(c).unwrap().layout(300, 500, 1.0).unwrap().nodes[0].text,
            "0/0"
        );
    }

    #[test]
    fn failed_module_does_not_consume_a_page_slot() {
        let mut app = ViewApp::new(1).unwrap();
        assert!(app.create("throw Error('bad module')", false).is_err());
        assert!(
            app.create(
                &source("function render(){return h('text',{},'ok')}"),
                false
            )
            .is_ok()
        );
    }

    #[test]
    fn infinite_guest_code_is_interrupted_without_poisoning_other_pages() {
        crate::session::tests::hard_deadline(|| {
            crate::session::tests::one_budget_limit();
            let mut app = ViewApp::new(3).unwrap();
            // The limit charges this thread's CPU time, so measure that: wall time grows with host load.
            let clock = crate::engine::thread_clock::ThreadClock::current();
            let cpu_started = clock.and_then(|clock| clock.elapsed());
            let started = std::time::Instant::now();
            assert!(
                app.create(&page(&format!("while(true){{{CHECK}}}")), false)
                    .unwrap_err()
                    .contains("VIEW_TIMEOUT")
            );
            let bad = app
                .create(
                    &source(&format!(
                        "function render(){{{CHECK}while(true){{{CHECK}}}}}"
                    )),
                    false,
                )
                .unwrap();
            assert!(
                app.page(bad)
                    .unwrap()
                    .layout(300, 500, 1.0)
                    .err()
                    .unwrap()
                    .contains("VIEW_TIMEOUT")
            );
            assert_eq!(app.page(bad).unwrap().generation().get(), 0);
            assert!(
                app.page(bad)
                    .unwrap()
                    .reset()
                    .unwrap_err()
                    .contains("VIEW_TIMEOUT")
            );
            let click = app
            .create(
                &source(&format!(
                    "function render(){{{CHECK}return h('button',{{onClick:()=>{{{CHECK}while(true){{{CHECK}}}}}}},'hang')}}"
                )),
                false,
            )
            .unwrap();
            let frame = app.page(click).unwrap().layout(300, 500, 1.0).unwrap();
            assert!(
                app.page(click)
                    .unwrap()
                    .click(
                        crate::session::lifecycle::CommitTicket::new(1),
                        frame.nodes[0].on_click.unwrap()
                    )
                    .unwrap_err()
                    .contains("VIEW_TIMEOUT")
            );
            let good = app
                .create(
                    &source("function render(){return h('text',{},'still alive')}"),
                    false,
                )
                .unwrap();
            for _ in 0..20 {
                assert_eq!(
                    app.page(good).unwrap().layout(300, 500, 1.0).unwrap().nodes[0].text,
                    "still alive"
                );
            }
            assert!(app.discard(bad));
            assert!(app.discard(click));
            // A module run ends at the module limit and two renders at the interrupt limit; nothing
            // waits on a hung one.
            let limit = crate::session::eval_limit();
            let bound = crate::session::module_limit() + limit * 3;
            let spent = match (clock, cpu_started) {
                (Some(clock), Some(from)) => clock.elapsed().unwrap().saturating_sub(from),
                _ => started.elapsed(),
            };
            assert!(spent < bound, "{spent:?} of {bound:?}");
        });
    }

    /// An app whose budget only sets the page's flag, as on an engine without native
    /// preemption: the checkpoints alone stop the page.
    fn flag_only_app() -> ViewApp {
        crate::session::tests::one_budget_limit();
        let app = ViewApp::new(4).unwrap();
        app.budget.set_flag_only(true);
        app
    }

    fn healthy(app: &mut ViewApp) -> ViewPageId {
        app.create(
            &source("function render(){return h('text',{},'still alive')}"),
            false,
        )
        .unwrap()
    }

    fn assert_alive(app: &mut ViewApp, id: ViewPageId) {
        assert_eq!(
            app.page(id).unwrap().layout(300, 500, 1.0).unwrap().nodes[0].text,
            "still alive"
        );
    }

    #[test]
    fn a_page_that_swallows_its_abort_still_times_out() {
        crate::session::tests::hard_deadline(|| {
            if !crate::session::tests::bounded_jobs() {
                return;
            }
            let mut app = flag_only_app();
            let good = healthy(&mut app);
            for render in [
                // The abort is caught and the render returns as if nothing happened.
                format!("try{{while(true){{{CHECK}}}}}catch{{}}return h('text',{{}},'swallowed')"),
                format!(
                    "try{{while(true){{{CHECK}}}}}finally{{return h('text',{{}},'overridden')}}"
                ),
                format!(
                    "Promise.resolve().then(()=>{{{CHECK}while(true){{{CHECK}}}}}).catch(()=>{{}});return h('text',{{}},'later')"
                ),
                format!(
                    "(async()=>{{{CHECK}try{{await null;while(true){{{CHECK}}}}}catch{{{CHECK}}}}})();return h('text',{{}},'async')"
                ),
                // A microtask storm: each job queues the next.
                format!(
                    "const storm=()=>{{{CHECK}Promise.resolve().then(storm)}};storm();return h('text',{{}},'storm')"
                ),
            ] {
                let bad = app
                    .create(
                        &source(&format!("function render(){{{CHECK}{render}}}")),
                        false,
                    )
                    .unwrap();
                let error = app.page(bad).unwrap().layout(300, 500, 1.0).err().unwrap();
                assert!(error.starts_with("VIEW_TIMEOUT:"), "{render}: {error}");
                assert_eq!(app.page(bad).unwrap().generation().get(), 0, "{render}");
                assert!(
                    app.page(bad)
                        .unwrap()
                        .layout(300, 500, 1.0)
                        .err()
                        .unwrap()
                        .starts_with("VIEW_TIMEOUT:"),
                    "a failed page stays failed"
                );
                assert!(app.discard(bad));
                assert_alive(&mut app, good);
            }
        });
    }

    #[test]
    fn a_failed_pages_queued_work_exits_at_its_first_checkpoint() {
        crate::session::tests::hard_deadline(|| {
            let mut app = flag_only_app();
            let good = healthy(&mut app);
            let bad = app
            .create(
                &source(&format!(
                    "function render(){{{CHECK}globalThis.queued=()=>{{{CHECK}globalThis.late=1}};while(true){{{CHECK}}}}}"
                )),
                false,
            )
            .unwrap();
            let page = app.page(bad).unwrap();
            assert!(
                page.layout(300, 500, 1.0)
                    .err()
                    .unwrap()
                    .starts_with("VIEW_TIMEOUT:")
            );
            // Run what the failed page left behind directly, as an engine that cannot discard its
            // queue would.
            let ran = page
                .context
                .eval::<()>(rong::Source::from_bytes("globalThis.queued()"));
            assert!(ran.is_err(), "the queued work throws the abort");
            let late: bool = page
                .context
                .eval(rong::Source::from_bytes("globalThis.late === undefined"))
                .unwrap();
            assert!(late, "the queued work ran past its checkpoint");
            assert_alive(&mut app, good);
        });
    }

    #[test]
    fn an_expired_pages_flag_never_reaches_the_next_evaluation() {
        crate::session::tests::hard_deadline(|| {
            let mut app = flag_only_app();
            let good = healthy(&mut app);
            // Renders that end around the limit: some expire, some finish first. Either way the
            // sibling rendered next is never failed.
            let limit = crate::session::eval_limit().as_millis();
            for step in 0..6u128 {
                let spin = limit * (6 + step) / 10;
                let edge = app
                .create(
                    &source(&format!(
                        "function render(){{{CHECK}const end=Date.now()+{spin};while(Date.now()<end){{{CHECK}}}return h('text',{{}},'edge')}}"
                    )),
                    false,
                )
                .unwrap();
                let _ = app.page(edge).unwrap().layout(300, 500, 1.0);
                app.discard(edge);
                assert_alive(&mut app, good);
                assert!(!app.page(good).unwrap().abort.is_set());
            }
        });
    }
}
