use crate::ViewSession;
use crate::engine::RongJS;
use rong::JSEngine;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

static PACKAGE_BASES: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

/// Registers or clears the package root URL (`lx://lxapp/<appid>/`, a plugin's own) that pages of
/// a View worker key `fetch` against and name as `location.href`.
pub fn set_app_package_base(worker_key: &str, base: Option<String>) {
    let mut bases = PACKAGE_BASES.lock().unwrap_or_else(|p| p.into_inner());
    match base {
        Some(base) => bases.insert(worker_key.to_owned(), base),
        None => bases.remove(worker_key),
    };
}

fn app_package_base(worker_key: &str) -> Option<String> {
    PACKAGE_BASES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(worker_key)
        .cloned()
}

/// Native-owned identity; never reuse an id after its context is discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewPageId(u64);

/// One isolate per app. Construct, access and drop on the app's View executor.
/// Contexts contain no host capabilities; these ids confer no route authority.
pub struct ViewApp {
    // Drop contexts before the runtime that owns them.
    pages: HashMap<ViewPageId, ViewSession>,
    /// A context ready for the next page.
    spare: Option<crate::session::spare::Prepared>,
    runtime: crate::engine::JSRuntime,
    budget: std::sync::Arc<crate::engine::budget::Budget>,
    next: u64,
    limit: usize,
    worker_key: Option<String>,
    chunks: Option<crate::engine::chunks::ChunkLoader>,
    /// The chunk build the pages opened so far share, and the chunks every one of them ran.
    warm: Option<(String, Option<String>, Vec<String>)>,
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
            spare: None,
            warm: None,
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
        let mut session = ViewSession::open(
            self.runtime.clone(),
            self.budget.clone(),
            self.spare.take(),
            source,
            logic,
            console,
            self.chunk_loader(),
        )?;
        let manifest = crate::engine::compatibility::validate(source)?;
        let build = manifest.chunk_build_id;
        let contract = manifest.contract;
        let ran = session.chunks_run();
        self.warm = Some(match self.warm.take() {
            Some((reader, shared, mut chunks)) if shared == build && reader == contract => {
                chunks.retain(|chunk| ran.contains(chunk));
                (reader, shared, chunks)
            }
            _ => (contract, build, ran),
        });
        session.set_package_base(self.worker_key.as_deref().and_then(app_package_base))?;
        #[cfg(feature = "audio")]
        session.set_audio_app(self.worker_key.as_deref());
        let id = ViewPageId(self.next);
        self.next = next;
        self.pages.insert(id, session);
        Ok(id)
    }

    fn chunk_loader(&self) -> Option<crate::engine::chunks::ChunkLoader> {
        self.chunks.clone().or_else(|| {
            self.worker_key
                .as_deref()
                .and_then(crate::engine::chunks::app_chunks)
        })
    }

    /// Readies a context for the next page: every install run and the chunks each page so far
    /// required already run. Only once a page has run a chunk, and only one at a time.
    pub fn prewarm(&mut self) {
        if self.spare.is_some() {
            return;
        }
        let Some((contract, build, chunks)) = self
            .warm
            .clone()
            .filter(|(_, _, chunks)| !chunks.is_empty())
        else {
            return;
        };
        match crate::session::spare::Prepared::new(
            &self.runtime,
            &self.budget,
            self.chunk_loader(),
            build,
            &chunks,
            &contract,
        ) {
            Ok(spare) => self.spare = Some(spare),
            Err(error) => {
                // The chunks the last pages required no longer load: the next page tells.
                log::warn!(target: "lingxia_view", "no spare View context: {error}");
                self.warm = None;
            }
        }
    }

    /// Memory runs low: drops the spare context and collects what discarded pages left.
    pub fn release_spare(&mut self) {
        self.spare = None;
        self.runtime.run_gc();
    }

    pub fn page(&mut self, id: ViewPageId) -> Result<&mut ViewSession, String> {
        self.pages
            .get_mut(&id)
            .ok_or_else(|| "VIEW_PAGE: discarded context".into())
    }

    pub fn discard(&mut self, id: ViewPageId) -> bool {
        // The page's JS graph is garbage now; the engine's own policy collects it. A full
        // collection here ran in front of the next page's open (40-90 ms on a Pixel 3).
        self.pages.remove(&id).is_some()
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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A page on the runtime chunk `lx:view/rt`, as the compiler links a shared chunk.
    fn chunked(render: &str) -> String {
        crate::session::tests::script_module(
            &format!("require(\"lx:view/rt\");\n{render}\n__lingxiaPublish(render);"),
            crate::session::tests::manifest(),
        )
    }

    /// Serves `lx:view/rt`, counting its loads.
    fn runtime_chunk(loads: &Arc<AtomicUsize>) -> crate::engine::chunks::ChunkLoader {
        let chunk = crate::session::tests::script_module(
            include_str!("tests/runtime.js"),
            crate::session::tests::manifest(),
        );
        let loads = loads.clone();
        Arc::new(move |path: &str| {
            loads.fetch_add(1, Ordering::SeqCst);
            (path == "_view/rt.js")
                .then(|| chunk.clone())
                .ok_or(crate::ChunkLoadError::NotFound)
        })
    }

    fn text(app: &mut ViewApp, id: ViewPageId) -> String {
        app.page(id).unwrap().layout(320, 640, 1.0).unwrap().nodes[0]
            .text
            .clone()
    }

    #[test]
    fn published_page_cannot_import_a_current_chunk() {
        let mut app = ViewApp::new(2).unwrap();
        app.set_chunks(Some(runtime_chunk(&Arc::new(AtomicUsize::new(0)))));
        let mut header = crate::session::tests::manifest();
        header["viewAbi"] = 7.into();
        header["contract"] = "3a5ef554981e0803".into();
        let module = crate::session::tests::script_module(r#"require("lx:view/rt");"#, header);
        let error = app.create(&module, false).err().unwrap();
        assert!(error.contains("different View contracts"), "{error}");
    }

    #[test]
    #[ignore = "CI supplies the published runtime from the immutable release tag"]
    fn render_published_040_runtime() {
        let runtime = std::fs::read_to_string(std::env::var_os("LX_VIEW_040").unwrap()).unwrap();
        assert!(runtime.contains("3a5ef554981e0803"));
        let mut header = crate::session::tests::manifest();
        header["viewAbi"] = 7.into();
        header["contract"] = "3a5ef554981e0803".into();
        let module = crate::session::tests::script_module(
            &format!(
                "{runtime}\nfunction render(){{return h('text',{{}},'released')}}\n__lingxiaPublish(render);"
            ),
            header,
        );
        let mut app = ViewApp::new(2).unwrap();
        let id = app.create(&module, false).unwrap();
        assert_eq!(text(&mut app, id), "released");

        let mut header = crate::session::tests::manifest();
        header["viewAbi"] = 7.into();
        header["contract"] = "3a5ef554981e0803".into();
        let list = crate::session::tests::script_module(
            &format!(
                "{runtime}\nfunction render(){{return h(listTag,{{count:100,height:()=>40,style:{{height:120}},row:i=>h('text',{{style:{{height:40}}}},String(i))}})}}\n__lingxiaPublish(render);"
            ),
            header,
        );
        let id = app.create(&list, false).unwrap();
        let page = app.page(id).unwrap();
        page.layout(320, 640, 1.0).unwrap();
        let key = page.lists.keys().next().unwrap().clone();
        page.set_pinned_rows([(key, vec![95])].into());
        let display = page.layout(320, 640, 1.0).unwrap();
        assert!(display.nodes.iter().any(|n| n.text == "95"));
    }

    #[test]
    fn the_next_page_opens_on_a_spare_that_already_ran_its_runtime() {
        let loads = Arc::new(AtomicUsize::new(0));
        let mut app = ViewApp::new(4).unwrap();
        app.set_chunks(Some(runtime_chunk(&loads)));
        let module = chunked(
            "let opened=0;function render(){opened++;return h('text',{},'opened '+opened)}",
        );
        let first = app.create(&module, false).unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        app.prewarm();
        assert_eq!(loads.load(Ordering::SeqCst), 2, "the spare runs the chunk");
        let second = app.create(&module, false).unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2, "the page finds it run");
        assert_eq!(text(&mut app, first), "opened 1");
        assert_eq!(text(&mut app, first), "opened 2");
        assert_eq!(text(&mut app, second), "opened 1");
        // The spare served one page; the next opens on a fresh context.
        app.create(&module, false).unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_page_that_does_not_require_the_spares_chunks_opens_on_a_fresh_context() {
        let loads = Arc::new(AtomicUsize::new(0));
        let mut app = ViewApp::new(4).unwrap();
        app.set_chunks(Some(runtime_chunk(&loads)));
        app.create(
            &chunked("function render(){return h('text',{},'a')}"),
            false,
        )
        .unwrap();
        app.prewarm();
        let own = app
            .create(
                &source("function render(){return h('text',{},'own')}"),
                false,
            )
            .unwrap();
        assert_eq!(text(&mut app, own), "own");
        app.release_spare();
        app.create(
            &chunked("function render(){return h('text',{},'b')}"),
            false,
        )
        .unwrap();
        assert_eq!(
            loads.load(Ordering::SeqCst),
            3,
            "no spare served either page"
        );
    }

    #[test]
    fn runaway_action_microtasks_are_drained_before_a_sibling_runs() {
        crate::session::tests::hard_deadline(|| {
            crate::session::tests::short_limit();
            let mut app = ViewApp::new(2).unwrap();
            let bad = app.create(&source("function render(){return h('button',{onClick:()=>{const loop=()=>{if(--__lx_b<0&&__lx_cp())throw __lx_abort;Promise.resolve().then(loop)};loop()}},'run')}"), false).unwrap();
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
            // A module run, a render, a reset and a click each end at the interrupt limit; two
            // more cover the pages' own work, which costs more CPU on a loaded host. One missed
            // interrupt would spin to the wall fallback, ten limits.
            let bound = crate::session::eval_limit() * 6;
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

    /// A discarded page's FinalizationRegistry cleanups that the engine had already deferred run
    /// later from the worker's engine timers, against a closed context: they call nothing.
    #[test]
    fn cleanups_a_discarded_page_left_due_do_not_abort_the_worker() {
        const CHURN: &str =
            "(()=>{let a=[];for(let i=0;i<50000;i++)a.push({i,s:'x'+i});return a.length})()";
        let mut app = ViewApp::new(4).unwrap();
        let render = "function render(){return h('text',{},'open')}";
        let closed = app.create(&source(render), false).unwrap();
        app.page(closed)
            .unwrap()
            .eval(&format!(
                "globalThis.bitmaps=new FinalizationRegistry(id=>__lingxiaBitmapClose(id));\
                 for(let i=0;i<20000;i++)bitmaps.register({{i}},i);\
                 for(let n=0;n<4;n++){CHURN};"
            ))
            .unwrap();
        app.discard(closed);
        let open = app.create(&source(render), false).unwrap();
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(3) {
            app.page(open).unwrap().eval(CHURN).unwrap();
            app.release_spare();
            app.run_engine_timers();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(text(&mut app, open), "open");
    }
}
