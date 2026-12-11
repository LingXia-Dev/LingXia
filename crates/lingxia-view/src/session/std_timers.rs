//! The standard timers (`setTimeout`, `setInterval`, `queueMicrotask`) on rong's timer queue,
//! driven by the View host: the host's clock, its wakes, the page as each timer's owner, and every
//! callback run as a page task. The runtime's own waits use host-class timers on the same queue.
use super::*;
use crate::engine::JSContext;
use rong::{RongJSError, TaskOrigin};
use rong_timer::{MonotonicTime, TimerClass, TimerHost, TimerOwner, TimerRegistry, TimerSpec};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

// The queue is typed on rong's primary engine; the View's must be the same one.
#[allow(dead_code)]
fn same_engine(context: &rong::JSContext) -> &JSContext {
    context
}

/// A shown page's timers run as set; a hidden one's at most once a second.
const HIDDEN_PERIOD: Duration = Duration::from_secs(1);

thread_local! {
    /// The host's clock as the work now running on this worker began, and when that was here.
    static HOST_NOW: Cell<Option<(Duration, Instant)>> = const { Cell::new(None) };
}

/// The host's clock for the work about to run on this thread.
pub(crate) fn set_host_now(now: Duration) {
    HOST_NOW.with(|clock| clock.set(Some((now, Instant::now()))));
}

/// The host side of one context's queue.
#[derive(Default)]
pub(crate) struct ViewTimerHost {
    /// The earliest time a timer may run, since the host last took it.
    due: Cell<Option<Option<MonotonicTime>>>,
    /// The owner of timers made now: the page while its tasks run, the context while its module
    /// evaluates.
    owner: Cell<u64>,
    /// The page that owns timers once its module evaluated; a parked page's successor is next.
    page: Cell<u64>,
    hidden: Cell<bool>,
    /// When a batch last ran, for the hidden page's throttle.
    last_batch: Cell<Option<MonotonicTime>>,
    /// What callbacks threw, reported after their batch.
    thrown: RefCell<Vec<String>>,
    /// A task that ended the page (interrupted, timed out): the batch's error.
    fatal: RefCell<Option<String>>,
}

impl TimerHost for ViewTimerHost {
    fn now(&self) -> MonotonicTime {
        // Without a host (a bare session), time is this process's.
        static ORIGIN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let now = HOST_NOW.with(Cell::get).map_or_else(
            || ORIGIN.get_or_init(Instant::now).elapsed(),
            |(at, since)| at + since.elapsed(),
        );
        MonotonicTime::from_nanos(now.as_nanos() as u64)
    }

    fn wake_at(&self, due: Option<MonotonicTime>) {
        self.due.set(Some(due));
    }

    fn current_owner(&self) -> TimerOwner {
        TimerOwner(self.owner.get())
    }

    fn nesting_clamp(&self) -> bool {
        true
    }

    fn earliest(&self, _owner: TimerOwner, due: MonotonicTime) -> MonotonicTime {
        match (self.hidden.get(), self.last_batch.get()) {
            (true, Some(last)) => due.max(last.saturating_add(HIDDEN_PERIOD)),
            _ => due,
        }
    }
}

/// Runs each callback as a page task of the session running the batch.
pub(crate) struct ViewTasks {
    host: Rc<ViewTimerHost>,
}

thread_local! {
    /// The session whose batch runs now on this thread.
    static RUNNING: Cell<*const ViewSession> = const { Cell::new(std::ptr::null()) };
}

impl rong::TaskHost<rong::JSEngineContext> for ViewTasks {
    fn run_task(
        &self,
        _context: &rong::JSContext,
        _origin: TaskOrigin,
        task: &mut dyn FnMut() -> Result<(), RongJSError>,
    ) -> Result<(), RongJSError> {
        let session = RUNNING.with(Cell::get);
        if session.is_null() {
            return Err(rong::HostError::new(
                rong::error::E_INTERNAL,
                "VIEW_TIMER: a timer ran outside its page",
            )
            .into());
        }
        // SAFETY: set only for the duration of `run_standard_timers`, which borrows the session.
        let session = unsafe { &*session };
        let mut thrown = None;
        if let Err(error) = session.execute(|| {
            thrown = task().err();
            Ok(())
        }) {
            self.host.fatal.borrow_mut().get_or_insert(error.clone());
            return Err(rong::HostError::new(rong::error::E_INTERNAL, error).into());
        }
        thrown.map_or(Ok(()), Err)
    }

    fn report(&self, context: &rong::JSContext, _origin: TaskOrigin, error: RongJSError) {
        if self.host.fatal.borrow().is_some() {
            return;
        }
        let error = crate::engine::js_error(context, error);
        self.host.thrown.borrow_mut().push(error);
    }
}

/// A context's standard timers and its host.
pub(crate) struct StandardTimers {
    pub(super) host: Rc<ViewTimerHost>,
}

/// Installs the timers and the runtime's own wait, `__lingxiaHostTimer(ms, fn)`, which the
/// runtime takes off the global object as it starts.
pub(super) fn install(context: &JSContext) -> Result<StandardTimers, String> {
    let host = Rc::new(ViewTimerHost::default());
    rong_timer::init_with(
        context,
        rong_timer::TimerOptions {
            host: Some(host.clone()),
            tasks: Some(Rc::new(ViewTasks { host: host.clone() })),
        },
    )
    .map_err(|e| e.to_string())?;
    let registry = TimerRegistry::get(context).ok_or("VIEW_TIMER: no timer queue")?;
    let owner = host.clone();
    let wait =
        crate::engine::JSFunc::new(context, move |ms: f64, callback: crate::engine::JSFunc| {
            let ms = if ms.is_finite() { ms.max(0.0) } else { 0.0 };
            registry
                .schedule(TimerSpec {
                    class: TimerClass::Host,
                    owner: TimerOwner(owner.owner.get()),
                    delay: Duration::from_secs_f64(ms / 1000.0),
                    repeat: false,
                    callback,
                    args: Vec::new(),
                })
                .id()
        })
        .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaHostTimer", wait)
        .map_err(|e| e.to_string())?;
    Ok(StandardTimers { host })
}

impl StandardTimers {
    /// Its module evaluating (false) or evaluated: timers made at top level are the context's.
    pub(super) fn module(&self, evaluated: bool) {
        let page = self.host.page.get().max(1);
        self.host.page.set(page);
        self.host.owner.set(if evaluated { page } else { 0 });
    }
}

impl ViewSession {
    fn timer_queue(&self) -> Option<TimerRegistry> {
        TimerRegistry::get(&self.context)
    }

    /// The earliest host time a standard or runtime timer may run, when it changed since the
    /// last call: `Some(None)` when none waits.
    pub fn take_standard_due(&self) -> Option<Option<Duration>> {
        self.standard_timers
            .host
            .due
            .take()
            .map(|due| due.map(|due| Duration::from_nanos(due.as_nanos())))
    }

    /// The page hid or showed: hidden, its timers run at most once a second.
    pub fn set_timers_hidden(&self, hidden: bool) {
        if self.standard_timers.host.hidden.replace(hidden) != hidden
            && let Some(queue) = self.timer_queue()
        {
            queue.policy_changed();
        }
    }

    /// Runs every standard and runtime timer that may run now, each as a page task. True when
    /// they left state to render or messages for Logic.
    pub fn run_standard_timers(&self) -> Result<bool, String> {
        let Some(queue) = self.timer_queue() else {
            return Ok(false);
        };
        let host = &self.standard_timers.host;
        let started = host.now();
        let ran = {
            let previous = RUNNING.with(|running| running.replace(self as *const Self));
            struct Restore(*const ViewSession);
            impl Drop for Restore {
                fn drop(&mut self) {
                    RUNNING.with(|running| running.set(self.0));
                }
            }
            let _restore = Restore(previous);
            queue.run_due(&self.context)
        };
        // Only a batch that ran starts the hidden second; an empty wake would push it on forever.
        if ran > 0 {
            host.last_batch.set(Some(started));
            if host.hidden.get() {
                queue.policy_changed();
            }
        }
        if let Some(fatal) = host.fatal.take() {
            host.thrown.borrow_mut().clear();
            return Err(fatal);
        }
        let thrown = std::mem::take(&mut *self.standard_timers.host.thrown.borrow_mut());
        for error in thrown {
            let error = serde_json::to_string(&error).unwrap_or_default();
            self.eval(&format!("__lingxiaTimerThrew({error})"))?;
        }
        self.take_handler_failure()?;
        if ran == 0 {
            return Ok(false);
        }
        self.execute(|| {
            self.context
                .eval::<bool>(Source::from_bytes("__lingxiaTimersChanged()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// The page parked: its timers and runtime waits go; the context's stay.
    pub(super) fn clear_page_timers(&self) {
        let host = &self.standard_timers.host;
        let page = host.page.get().max(1);
        if let Some(queue) = self.timer_queue() {
            queue.clear_owner(TimerOwner(page));
        }
        host.page.set(page + 1);
        host.owner.set(page + 1);
    }
}
