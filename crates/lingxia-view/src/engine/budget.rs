use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::thread_clock::ThreadClock;

/// A hang that burns no CPU (a blocked host call) is caught by wall time at this multiple.
const WALL_MULTIPLE: u32 = 10;

/// A watchdog that wakes this late was not running: the OS froze the process (Harmony does
/// once an app is backgrounded), and the frozen span is no hang.
const FROZEN: Duration = Duration::from_secs(1);

/// One evaluation: its budget is CPU time on the worker; wall time only catches hangs.
#[derive(Clone, Copy)]
struct Evaluating {
    started: Instant,
    budget: Duration,
    clock: Option<(ThreadClock, Duration)>,
}

impl Evaluating {
    /// CPU time used so far, or wall time where the platform has no thread clock.
    fn used(&self) -> (Option<Duration>, Duration) {
        let cpu = self
            .clock
            .and_then(|(clock, start)| Some(clock.elapsed()?.saturating_sub(start)));
        (cpu, self.started.elapsed())
    }

    fn expired(&self) -> bool {
        match self.used() {
            (Some(cpu), wall) => cpu >= self.budget || wall >= self.budget * WALL_MULTIPLE,
            (None, wall) => wall >= self.budget,
        }
    }

    /// Stop charging wall time the process spent frozen, from a wait due at `deadline`.
    fn thaw(&mut self, waited_from: Instant, deadline: Instant, now: Instant) {
        let late = now.saturating_duration_since(deadline);
        if late >= FROZEN && self.started <= waited_from {
            self.started += late;
        }
    }

    /// How long the watchdog may sleep: CPU time never runs ahead of wall time.
    fn remaining(&self) -> Duration {
        match self.used() {
            (Some(cpu), wall) => (self.budget.saturating_sub(cpu))
                .min((self.budget * WALL_MULTIPLE).saturating_sub(wall)),
            (None, wall) => self.budget.saturating_sub(wall),
        }
    }
}

/// One page's abort flag: script reads it at its checkpoints with `Atomics.load`. Only the
/// watchdog sets it, and never clears it: the page is failed.
#[derive(Clone)]
pub(crate) struct Abort(Arc<AbortState>);

struct AbortState {
    shared: Option<rong::SharedBytes>,
    /// The host's own record; script can write the shared word, not this.
    fired: AtomicBool,
}

impl Abort {
    /// A flag for `context`, and the `Uint32Array(1)` script sees it through.
    pub(crate) fn install(context: &super::JSContext) -> Result<(Self, super::JSValue), String> {
        let (buffer, shared) =
            super::JSArrayBuffer::new_shared(context, 4).map_err(|e| e.to_string())?;
        let view = super::JSTypedArray::<u32>::from_array_buffer(context, buffer, 0, Some(1))
            .map_err(|e| e.to_string())?;
        let abort = Self(Arc::new(AbortState {
            shared: Some(shared),
            fired: AtomicBool::new(false),
        }));
        Ok((abort, rong::IntoJSValue::into_js_value(view, context)))
    }

    /// A flag no script reads, for budget users without a page.
    #[cfg(test)]
    pub(crate) fn detached() -> Self {
        Self(Arc::new(AbortState {
            shared: None,
            fired: AtomicBool::new(false),
        }))
    }

    fn fire(&self) {
        self.0.fired.store(true, Ordering::SeqCst);
        if let Some(shared) = &self.0.shared {
            shared.u32_at(0).store(1, Ordering::SeqCst);
        }
    }

    pub(crate) fn is_set(&self) -> bool {
        self.0.fired.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct State {
    evaluating: Option<Evaluating>,
    /// The page of the armed evaluation, which an expiry fails.
    abort: Option<Abort>,
    fired: bool,
    interrupt: Option<rong::InterruptGuard>,
    /// Expiry sets the page's flag only, as on an engine without native preemption.
    #[cfg(test)]
    flag_only: bool,
    stopped: bool,
}

/// A sleeping watchdog per preemptible isolate, never a timer or thread per frame.
pub(crate) struct Budget {
    shared: Arc<(Mutex<State>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl Budget {
    pub(crate) fn new(runtime: &super::JSRuntime) -> Arc<Self> {
        let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        // Without native preemption the watchdog still sets the page's flag for its checkpoints.
        let preemptible = <super::Active as super::Engine>::PREEMPTIBLE;
        let thread = Some({
            let shared = shared.clone();
            let handle = runtime.interrupt_handle();
            std::thread::Builder::new()
                .name("ui-js-budget".into())
                .spawn(move || {
                    let (lock, wake) = &*shared;
                    let mut state = lock.lock().unwrap_or_else(|p| p.into_inner());
                    loop {
                        if state.stopped {
                            break;
                        }
                        match state.evaluating {
                            Some(evaluating) if !state.fired => {
                                if evaluating.expired() {
                                    // Arm and disarm share this lock, so an expired frame cannot
                                    // interrupt its successor or fail another page.
                                    state.fired = true;
                                    if let Some(abort) = &state.abort {
                                        abort.fire();
                                    }
                                    #[cfg(test)]
                                    let native = preemptible && !state.flag_only;
                                    #[cfg(not(test))]
                                    let native = preemptible;
                                    if native {
                                        state.interrupt = Some(handle.interrupt_scoped());
                                    }
                                } else {
                                    let remaining =
                                        evaluating.remaining().max(Duration::from_millis(1));
                                    let waited_from = Instant::now();
                                    state = wake.wait_timeout(state, remaining).unwrap().0;
                                    if let Some(evaluating) = state.evaluating.as_mut() {
                                        evaluating.thaw(
                                            waited_from,
                                            waited_from + remaining,
                                            Instant::now(),
                                        );
                                    }
                                }
                            }
                            _ => state = wake.wait(state).unwrap(),
                        }
                    }
                })
                .expect("create View JS watchdog")
        });
        Arc::new(Self { shared, thread })
    }

    #[cfg(test)]
    pub(crate) fn set_flag_only(&self, flag_only: bool) {
        self.shared
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .flag_only = flag_only;
    }

    /// Run `work` for the page `abort` belongs to, interrupting it and setting the page's flag
    /// once it passes `limit`; an evaluation that finished past `budget` but within `limit` is
    /// reported as an [`Overrun`] beside its result. An error `work` returns is its own unless
    /// the engine reports it interrupted, however late. Once the flag is set, every run is a
    /// timeout whatever `work` returned: script may have swallowed the abort.
    pub(crate) fn run<T>(
        &self,
        abort: &Abort,
        budget: Duration,
        limit: Duration,
        work: impl FnOnce() -> Result<T, String>,
    ) -> (Result<T, String>, Option<Overrun>) {
        if abort.is_set() {
            return (
                Err("VIEW_TIMEOUT: this page was interrupted; discard it".into()),
                None,
            );
        }
        // Read on the worker: the watchdog thread charges this thread's clock.
        let evaluating = Evaluating {
            started: Instant::now(),
            budget: limit,
            clock: ThreadClock::current().and_then(|clock| Some((clock, clock.elapsed()?))),
        };
        let nested = {
            let mut state = self.shared.0.lock().unwrap_or_else(|p| p.into_inner());
            let nested = state.evaluating.is_some();
            if !nested {
                state.evaluating = Some(evaluating);
                state.abort = Some(abort.clone());
                self.shared.1.notify_one();
            }
            nested
        };
        // Outside the lock, so the panic cannot poison it for the Drops that follow.
        assert!(!nested, "View evaluations must be serial");
        let mut guard = Evaluation { budget: Some(self) };
        let result = work();
        // Wall time alone fails only through the watchdog, which leaves out a frozen process.
        // Combine reading interrupt status and disarming into one lock on normal exit.
        let (interrupted, evaluating) = {
            let mut state = self.shared.0.lock().unwrap_or_else(|p| p.into_inner());
            let interrupted = std::mem::take(&mut state.fired);
            state.interrupt = None;
            state.abort = None;
            let evaluating = state.evaluating.take().unwrap_or(evaluating);
            guard.budget = None;
            self.shared.1.notify_one();
            (interrupted, evaluating)
        };
        let (cpu, wall) = evaluating.used();
        let own_error = result
            .as_ref()
            .is_err_and(|error| !error.contains(rong::error::E_INTERRUPTED));
        let expired = abort.is_set()
            || !own_error
                && (interrupted
                    || match cpu {
                        Some(cpu) => cpu >= limit,
                        None => wall >= limit,
                    });
        if expired {
            let used = cpu.map_or("n/a".to_owned(), |cpu| format!("{}ms", cpu.as_millis()));
            return (
                Err(format!(
                    "VIEW_TIMEOUT: View JavaScript exceeded its execution limit (cpu {used}, wall {}ms, limit {}ms); discard this page",
                    wall.as_millis(),
                    limit.as_millis()
                )),
                None,
            );
        }
        let over = match cpu {
            Some(cpu) => cpu > budget,
            None => wall > budget,
        };
        let overrun = over.then(|| {
            let used = cpu.map_or("n/a".to_owned(), |cpu| format!("{}ms", cpu.as_millis()));
            Overrun {
                detail: format!(
                    "cpu {used}, wall {}ms, budget {}ms",
                    wall.as_millis(),
                    budget.as_millis()
                ),
            }
        });
        (result, overrun)
    }
}

/// An evaluation that finished past its budget but within its limit.
pub(crate) struct Overrun {
    pub detail: String,
}

struct Evaluation<'a> {
    budget: Option<&'a Budget>,
}
impl Drop for Evaluation<'_> {
    fn drop(&mut self) {
        let Some(budget) = self.budget else {
            return;
        };
        let mut state = budget.shared.0.lock().unwrap_or_else(|p| p.into_inner());
        state.evaluating = None;
        state.abort = None;
        state.fired = false;
        state.interrupt = None;
        budget.shared.1.notify_one();
    }
}
impl Drop for Budget {
    fn drop(&mut self) {
        {
            let mut state = self.shared.0.lock().unwrap_or_else(|p| p.into_inner());
            state.stopped = true;
            self.shared.1.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rong::JSEngine;

    /// A nested evaluation is refused by a panic that leaves the budget usable, not an abort.
    #[test]
    fn a_nested_evaluation_panics_without_poisoning_the_budget() {
        let runtime = crate::engine::RongJS::runtime();
        let budget = Budget::new(&runtime);
        let abort = Abort::detached();
        let limit = Duration::from_secs(5);
        let nested = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            budget.run(&abort, limit, limit, || {
                let _ = budget.run(&abort, limit, limit, || Ok(()));
                Ok(())
            })
        }));
        assert!(nested.is_err());
        let (after, _) = budget.run(&abort, limit, limit, || Ok(7));
        assert_eq!(after, Ok(7));
    }

    /// Time the worker spends descheduled (host load, other threads) is not charged; time it
    /// computes is, and a hang that computes nothing still ends at ten times the budget.
    #[test]
    fn the_budget_charges_the_workers_cpu_time_not_the_hosts_load() {
        if ThreadClock::current().is_none() {
            return;
        }
        let runtime = crate::engine::RongJS::runtime();
        let budget = Budget::new(&runtime);
        let abort = Abort::detached();
        let limit = Duration::from_millis(40);
        // Load: spinning threads on every core while the worker waits off-CPU for 3× the budget.
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let spinners: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get()) * 2)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        std::hint::spin_loop();
                    }
                })
            })
            .collect();
        let (waited, overrun) = budget.run(&abort, limit, limit, || {
            std::thread::sleep(limit * 3);
            Ok(())
        });
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for spinner in spinners {
            let _ = spinner.join();
        }
        assert!(waited.is_ok() && overrun.is_none(), "{waited:?}");
        // Burn by this thread's CPU clock, which the budget charges: wall time under load may not be.
        let burn = |cpu: Duration| {
            let clock = ThreadClock::current().unwrap();
            let started = clock.elapsed().unwrap();
            while clock.elapsed().unwrap() - started < cpu {
                std::hint::black_box(0u64);
            }
        };
        // Computing past the limit fails, naming both clocks.
        let (burned, _) = budget.run(&Abort::detached(), limit, limit, || {
            burn(limit * 3);
            Ok(())
        });
        let error = burned.unwrap_err();
        assert!(
            error.starts_with("VIEW_TIMEOUT:") && error.contains("cpu ") && error.contains("wall "),
            "{error}"
        );
        // Past the budget but within the limit, the work finishes and is reported as an overrun.
        let (over, overrun) = budget.run(&Abort::detached(), limit, limit * 4, || {
            burn(limit * 2);
            Ok(())
        });
        assert!(over.is_ok() && overrun.is_some(), "{over:?}");
        // A hang that computes nothing ends at ten times the limit.
        let hung_page = Abort::detached();
        let (hung, _) = budget.run(
            &hung_page,
            Duration::from_millis(10),
            Duration::from_millis(10),
            || {
                std::thread::sleep(Duration::from_millis(1_000));
                Ok(())
            },
        );
        assert!(hung.is_err());
    }

    /// An expiry fails the page whatever the work returned (script may have swallowed the
    /// abort), and every later run of that page; an error the watchdog left alone stands.
    #[test]
    fn an_expired_page_is_a_timeout_whatever_the_work_returned() {
        if ThreadClock::current().is_none() {
            return;
        }
        let runtime = crate::engine::RongJS::runtime();
        let budget = Budget::new(&runtime);
        let page = Abort::detached();
        let limit = Duration::from_millis(20);
        // Burn by this thread's CPU clock, which the budget charges: wall time under load may not be.
        // Keep burning until the watchdog fires (capped at 2 s) so heavy CI scheduling jitter
        // cannot let the loop finish before the watchdog wakes.
        let burn = || {
            let clock = ThreadClock::current().unwrap();
            let started = clock.elapsed().unwrap();
            let cap = Duration::from_secs(2);
            while !page.is_set() && clock.elapsed().unwrap() - started < cap {
                std::hint::black_box(0u64);
            }
        };
        let (own, _) = budget.run(&page, limit, limit, || -> Result<(), String> {
            Err("VIEW_KEY: duplicate sibling".into())
        });
        assert_eq!(own.unwrap_err(), "VIEW_KEY: duplicate sibling");
        let (swallowed, _) = budget.run(&page, limit, limit, || -> Result<(), String> {
            burn();
            Err("VIEW_KEY: duplicate sibling".into())
        });
        let error = swallowed.unwrap_err();
        assert!(error.starts_with("VIEW_TIMEOUT:"), "{error}");
        assert!(page.is_set());
        let (refused, _) = budget.run(&page, limit, limit, || -> Result<(), String> {
            panic!("a failed page runs no more work")
        });
        assert!(refused.unwrap_err().starts_with("VIEW_TIMEOUT:"));
        let sibling = Abort::detached();
        let (fine, _) = budget.run(&sibling, limit, limit, || Ok(1));
        assert_eq!(fine, Ok(1));
        assert!(!sibling.is_set());
    }

    #[test]
    fn a_frozen_process_is_not_charged_as_a_hang() {
        let now = Instant::now();
        let limit = Duration::from_millis(400);
        let mut evaluating = Evaluating {
            started: now,
            budget: limit,
            clock: None,
        };
        // The watchdog slept 4 s due and woke after a 120 s freeze.
        let deadline = now + limit * WALL_MULTIPLE;
        let woke = deadline + Duration::from_secs(120);
        evaluating.thaw(now, deadline, woke);
        assert_eq!(evaluating.started, now + Duration::from_secs(120));
        // A wake within the slack is an ordinary late timer and charges everything.
        let mut ordinary = Evaluating {
            started: now,
            budget: limit,
            clock: None,
        };
        ordinary.thaw(now, deadline, deadline + Duration::from_millis(200));
        assert_eq!(ordinary.started, now);
        // An evaluation that began after the wait started is not credited.
        let mut later = Evaluating {
            started: now + Duration::from_secs(1),
            budget: limit,
            clock: None,
        };
        later.thaw(now, deadline, woke);
        assert_eq!(later.started, now + Duration::from_secs(1));
    }

    /// A context booted as a page's is, with its flag, running `body` as its page module.
    fn booted(body: &str) -> (crate::engine::JSRuntime, crate::engine::JSContext, Abort) {
        let runtime = crate::engine::RongJS::runtime();
        let context = runtime.context();
        crate::engine::script::harden(&context).unwrap();
        let (abort, view) = Abort::install(&context).unwrap();
        let modules = crate::engine::script::Modules::boot(
            &context,
            view,
            None,
            None,
            crate::protocol::VIEW_CONTRACT,
        )
        .unwrap();
        modules
            .run_page(&context, &crate::session::tests::page(body))
            .unwrap();
        (runtime, context, abort)
    }

    /// How long `call` runs on after the flag is set 20 ms into it, as the watchdog would.
    fn stop_after_flag(context: &crate::engine::JSContext, abort: &Abort, call: &str) -> Duration {
        let flag = abort.clone();
        let fired = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            flag.fire();
            Instant::now()
        });
        let thrown = context.eval::<()>(rong::Source::from_bytes(call));
        let stopped = Instant::now();
        assert!(thrown.is_err(), "{call} ran through a set flag");
        stopped.saturating_duration_since(fired.join().unwrap())
    }

    #[test]
    fn a_set_flag_stops_a_spinning_page_within_its_budget_and_every_later_checkpoint_throws() {
        use crate::session::tests::CHECK;
        let (_runtime, context, abort) = booted(&format!(
            "globalThis.spin=()=>{{{CHECK}for(;;){{{CHECK}}}}};globalThis.once=()=>{{{CHECK}return 1}};\
             globalThis.idle=()=>{{let n=0;for(let i=0;i<5000;i++){{{CHECK}n+=once()}}return n}}"
        ));
        assert_eq!(
            context
                .eval::<f64>(rong::Source::from_bytes("idle()"))
                .unwrap(),
            5000.0,
            "a clear flag costs nothing a page sees"
        );
        let late = stop_after_flag(&context, &abort, "spin()");
        assert!(
            late < Duration::from_millis(500),
            "stopped {late:?} after the flag"
        );
        // The emptied budget reads the flag at the very next checkpoint.
        assert!(
            context
                .eval::<f64>(rong::Source::from_bytes("once()"))
                .is_err()
        );
    }

    /// Checkpoint cost and abort latency on this machine's engine: `cargo test --release --lib
    /// -- --ignored checkpoint_bench --nocapture` (`JSC_useJIT=false` for JavaScriptCore's
    /// interpreter).
    #[test]
    #[ignore]
    fn checkpoint_bench() {
        use crate::session::tests::CHECK;
        const WORK: &str = "class V{constructor(x,y,z){CP this.x=x;this.y=y;this.z=z}\
            add(v){CP this.x+=v.x;this.y+=v.y;this.z+=v.z;return this}\
            scale(s){CP this.x*=s;this.y*=s;this.z*=s;return this}\
            dot(v){CP return this.x*v.x+this.y*v.y+this.z*v.z}\
            apply(m){CP const e=m.e,x=this.x,y=this.y,z=this.z;const w=1/(e[3]*x+e[7]*y+e[11]*z+e[15]);\
            this.x=(e[0]*x+e[4]*y+e[8]*z+e[12])*w;this.y=(e[1]*x+e[5]*y+e[9]*z+e[13])*w;this.z=(e[2]*x+e[6]*y+e[10]*z+e[14])*w;return this}}\
            class M{constructor(){CP this.e=new Float32Array(16);this.e[0]=this.e[5]=this.e[10]=this.e[15]=1}\
            mul(a,b){CP const ae=a.e,be=b.e,te=this.e;for(let i=0;i<4;i++){CP for(let j=0;j<4;j++){CP\
            te[i+j*4]=ae[i]*be[j*4]+ae[i+4]*be[j*4+1]+ae[i+8]*be[j*4+2]+ae[i+12]*be[j*4+3]}}return this}}\
            const get=o=>{CP return o.v};\
            const objs=[];for(let i=0;i<20000;i++){CP objs.push({world:new M(),local:new M(),v:new V(i,1,2)})}const m=new M();\
            globalThis.work=()=>{CP let acc=0;for(const o of objs){CP o.world.mul(m,o.local);const p=new V(1,2,3).apply(o.world);\
            acc+=p.dot(o.v.add(p).scale(0.5))+get(o).x}return acc};\
            globalThis.spin=()=>{CP for(;;){CP}};const f=()=>{CP};globalThis.calls=()=>{CP for(;;){CP f()}};";
        let median = |context: &crate::engine::JSContext| {
            for _ in 0..30 {
                context
                    .eval::<f64>(rong::Source::from_bytes("work()"))
                    .unwrap();
                crate::engine::compile_between_frames(context, Duration::from_millis(50));
            }
            let mut times: Vec<f64> = (0..31)
                .map(|_| {
                    let at = Instant::now();
                    context
                        .eval::<f64>(rong::Source::from_bytes("work()"))
                        .unwrap();
                    at.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            times.sort_by(f64::total_cmp);
            times[15]
        };
        let (_bare_runtime, bare, _) = booted(&WORK.replace("CP", ""));
        let (_runtime, checked, abort) = booted(&WORK.replace("CP", CHECK));
        let (none, with) = (median(&bare), median(&checked));
        let mut late: Vec<f64> = (0..2)
            .map(|_| {
                let (_runtime, context, abort) = booted(&WORK.replace("CP", CHECK));
                stop_after_flag(&context, &abort, "spin()").as_secs_f64() * 1e3
            })
            .collect();
        late.push(stop_after_flag(&checked, &abort, "calls()").as_secs_f64() * 1e3);
        // What the host takes to hear any throw, which every latency above includes.
        let thrown = (0..5)
            .map(|_| {
                let at = Instant::now();
                let _ = bare.eval::<()>(rong::Source::from_bytes("(()=>{throw 0})()"));
                at.elapsed().as_secs_f64() * 1e3
            })
            .fold(f64::MAX, f64::min);
        println!(
            "VIEW_CHECKPOINT_BENCH {}",
            serde_json::json!({
                "workMs": { "none": none, "checked": with, "overhead": with / none - 1.0 },
                "abortLatencyMs": { "emptyLoop": late[..2], "callLoop": late[2], "hostThrow": thrown },
            })
        );
    }
}
