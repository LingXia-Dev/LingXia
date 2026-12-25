//! View timers on the host side. The View keeps the timers; the host keeps one stopwatch of the
//! page's shown time and at most one armed wake, for the earliest timer the View reported. A due
//! wake runs a timer turn as an activation, so it keeps its order against input.
use super::dispatch::Shows;
use super::{Guard, Inner, ViewHost};
use crate::platform::PlatformAdapter;
use crate::protocol::limits::{TIMER_MS, TIMER_RUNS};
use std::sync::{Arc, MutexGuard};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Timers {
    /// Shown time counted before `since`.
    spent: Duration,
    /// Counting since this host time; `None` while the page does not show, or is still.
    since: Option<Duration>,
    /// The earliest timer due, in shown time.
    due: Option<Duration>,
    /// The shown time the armed wake waits for; bumping `serial` voids it.
    armed: Option<Duration>,
    serial: u64,
    /// The due time the last turn ran for: a wake never runs the same one twice.
    fired: Option<Duration>,
    /// A test's `advanceTime` in progress.
    steps: Option<Steps>,
    /// `setTimeout` and the runtime's waits, on the host's own clock; they outlive a park.
    standard: Standard,
}

/// The standard timers' wake: the earliest host time one may run, the wake armed for it, and
/// whether the page was last told it hides.
#[derive(Default, Clone, Copy)]
struct Standard {
    due: Option<Duration>,
    armed: Option<Duration>,
    serial: u64,
    hidden: Option<bool>,
}

/// One `advanceTime`: its call, the shown time it started at and goes to, and the clock pin then.
struct Steps {
    call: u64,
    from: Duration,
    to: Duration,
    pin: Option<u64>,
    runs: usize,
    /// A due time ran and changed the View: the next waits for a frame from this flight on.
    waiting: Option<u64>,
}

impl Timers {
    fn shown(&self, now: Duration) -> Duration {
        self.spent
            + self
                .since
                .map_or(Duration::ZERO, |since| now.saturating_sub(since))
    }

    /// The page loaded or parked: its timers went with its View, and its shown time restarts.
    pub(super) fn reset(&mut self) {
        let serial = self.serial + 1;
        let standard = self.standard;
        *self = Self {
            serial,
            standard,
            ..Self::default()
        };
    }
}

/// A due time the View reported, rounded up past its own millisecond fraction: a wake never
/// hands the View a time short of the timer it fires.
fn due_of(ms: f64) -> Duration {
    Duration::from_micros((ms * 1000.0).ceil() as u64 + 1)
}

/// The most `due_of` lands past the View's own time, with float noise: a timer due exactly at
/// the end of an `advanceTime` step still runs in it.
const DUE_ROUNDING: Duration = Duration::from_micros(3);

/// What a task of the page that is no event (`setTimeout`, `scheduler.yield()`, GPU work done)
/// left for a frame, and its failure.
pub(super) struct Asked {
    /// To render: a cell, or a request the host takes with a rendered frame.
    render: bool,
    /// To repaint: a canvas's drawing.
    canvas: bool,
    /// What the page asked of Logic or its host is sent already; this is the rest of it.
    update: super::bridge::Drained,
    error: Option<String>,
}

impl Asked {
    /// Worker, once the task's continuations ran.
    pub(super) fn by<A: PlatformAdapter>(
        inner: &Inner<A>,
        session: &mut crate::session::ViewSession,
        ran: Result<bool, String>,
    ) -> Self {
        // Sent here, for a hidden page draws no frame that would. What asks before the first
        // state goes with the first frame.
        let drained = if session.ready_to_render() && !session.bridge_idle() {
            inner.drained(session)
        } else {
            Ok(None)
        };
        let (update, unsent) = match drained {
            Ok(update) => (update, None),
            Err(error) => (None, Some(error)),
        };
        Self {
            render: session.wants_render(),
            canvas: session.canvas_due(),
            update,
            error: ran.err().or(unsent),
        }
    }
}

impl<A: PlatformAdapter> Inner<A> {
    /// Main thread: the frame a task asked for.
    pub(super) fn task_ran(self: &Arc<Self>, result: Option<Result<Asked, String>>) {
        let (asked, error) = match result {
            Some(Ok(mut asked)) => {
                let error = asked.error.take();
                (Some(asked), error)
            }
            Some(Err(error)) => (None, Some(error)),
            None => return,
        };
        if let Some(error) = error {
            self.adapter.warn(&error);
        }
        let Some(asked) = asked else { return };
        if let Some((connection, mut update)) = asked.update {
            // One frame shows it all, asked for below.
            (update.changed, update.local_changed, update.canvas) = (false, false, false);
            self.publish(connection, update);
        }
        if asked.render || asked.canvas {
            self.main().dirty |= asked.render;
            self.schedule();
        }
    }

    pub(super) fn timers(&self) -> MutexGuard<'_, Timers> {
        self.timers.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Worker, before View code runs: the page's shown time, in ms.
    pub(super) fn shown_ms(&self) -> f64 {
        let now = self.adapter.now();
        self.timers().shown(now).as_secs_f64() * 1000.0
    }

    /// Worker, after View code ran: the earliest timer changed; the main thread arms for it.
    pub(super) fn timers_reported(self: &Arc<Self>, due: Option<f64>) {
        self.timers().due = due.map(due_of);
        let inner = self.clone();
        self.adapter.post(Box::new(move || inner.arm_timers()));
    }

    /// Worker, as a module swaps in: the new isolate starts with no timers, and a wake armed
    /// for the old one goes.
    #[cfg(feature = "hot-swap")]
    pub(super) fn drop_timers(&self) {
        let mut timers = self.timers();
        timers.due = None;
        timers.armed = None;
        timers.fired = None;
        timers.serial += 1;
    }

    /// Main thread: count shown time while the page shows and is not still; arm for the earliest
    /// timer. A pause keeps what was counted.
    pub(super) fn sync_timers(self: &Arc<Self>) {
        let now = self.adapter.now();
        let stopped = self.window_unwatched();
        let (shown, still) = {
            let main = self.main();
            (
                main.visible && !main.disposed && !stopped && !main.interaction.parked(),
                main.host_environment.still(),
            )
        };
        self.standard_shown(shown);
        let running = shown && !still;
        {
            let mut timers = self.timers();
            match (running, timers.since) {
                (true, None) => timers.since = Some(now),
                (false, Some(since)) => {
                    timers.spent += now.saturating_sub(since);
                    timers.since = None;
                    timers.armed = None;
                    timers.serial += 1;
                    return;
                }
                _ => return,
            }
        }
        self.arm_timers();
    }

    /// Main thread: arm the wake for the earliest timer, unless one is armed for then or sooner.
    pub(super) fn arm_timers(self: &Arc<Self>) {
        let now = self.adapter.now();
        let (serial, delay) = {
            let mut timers = self.timers();
            let (Some(due), Some(_)) = (timers.due, timers.since) else {
                return;
            };
            if timers.armed.is_some_and(|armed| armed <= due) {
                return;
            }
            timers.serial += 1;
            timers.armed = Some(due);
            (timers.serial, due.saturating_sub(timers.shown(now)))
        };
        self.after(delay, move |inner| inner.timer_wake(serial));
    }

    /// Worker, after View code ran: the earliest standard or runtime timer changed.
    pub(super) fn standard_reported(self: &Arc<Self>, due: Option<Duration>) {
        self.timers().standard.due = due;
        let inner = self.clone();
        self.adapter.post(Box::new(move || inner.arm_standard()));
    }

    /// Main thread: the page hid or showed; hidden, its standard timers run at most once a second.
    fn standard_shown(self: &Arc<Self>, shown: bool) {
        {
            let mut timers = self.timers();
            if timers.standard.hidden == Some(!shown) {
                return;
            }
            timers.standard.hidden = Some(!shown);
        }
        self.work(
            Guard::Page(self.lifecycle.page()),
            move |_, session| {
                session.set_timers_hidden(!shown);
                Ok(())
            },
            |_, _| {},
        );
    }

    /// Main thread: arm the wake for the earliest standard timer, unless one is armed for then or
    /// sooner. It runs hidden too: the page throttles itself.
    fn arm_standard(self: &Arc<Self>) {
        let now = self.adapter.now();
        let (serial, delay) = {
            let mut timers = self.timers();
            let Some(due) = timers.standard.due else {
                return;
            };
            if timers.standard.armed.is_some_and(|armed| armed <= due) {
                return;
            }
            timers.standard.serial += 1;
            timers.standard.armed = Some(due);
            (timers.standard.serial, due.saturating_sub(now))
        };
        self.after(delay, move |inner| inner.standard_wake(serial));
    }

    fn standard_wake(self: &Arc<Self>, serial: u64) {
        {
            let mut timers = self.timers();
            if timers.standard.serial != serial {
                return;
            }
            timers.standard.armed = None;
        }
        if self.main().disposed {
            return;
        }
        self.work(
            Guard::Page(self.lifecycle.page()),
            |inner, session| {
                let ran = session.run_standard_timers();
                Ok(Asked::by(inner, session, ran))
            },
            |inner, result| {
                inner.task_ran(result);
                // An early wake, or one that ran nothing, arms again for what still waits.
                inner.arm_standard();
            },
        );
    }

    /// Worker, after View code ran: the page's `scheduler.yield()` asked for its next task,
    /// which runs on the next turn, hidden or not.
    pub(super) fn yield_asked(self: &Arc<Self>) {
        let page = self.lifecycle.page();
        let inner = self.clone();
        self.adapter.post(Box::new(move || {
            inner.work(
                Guard::Page(page),
                |inner, session| {
                    let ran = session.run_yields();
                    Ok(Asked::by(inner, session, ran))
                },
                |inner, result| inner.task_ran(result),
            );
        }));
    }

    /// The armed wake came: a due timer runs a turn; one not yet due (the page paused, the
    /// platform woke early, a later timer replaced it) arms again for the rest.
    fn timer_wake(self: &Arc<Self>, serial: u64) {
        let now = self.adapter.now();
        let due = {
            let mut timers = self.timers();
            if timers.serial != serial {
                return;
            }
            timers.armed = None;
            let (Some(due), Some(_)) = (timers.due, timers.since) else {
                return;
            };
            if due > timers.shown(now) {
                false
            } else if timers.fired == Some(due) {
                return;
            } else {
                timers.fired = Some(due);
                true
            }
        };
        if !due {
            self.arm_timers();
            return;
        }
        if self.main().disposed {
            return;
        }
        // Weak: the host keeps its queued input, so a strong handle here would keep the host.
        let host = Arc::downgrade(self);
        self.activate_then(
            self.lifecycle.page(),
            true,
            Box::new(move |session| {
                // A wake queued before the page hid fires nothing.
                if host
                    .upgrade()
                    .is_none_or(|inner| inner.timers().since.is_none())
                {
                    return Ok(false);
                }
                session.run_timers()
            }),
            |inner, _, _| inner.arm_timers(),
        );
    }

    /// Main thread: run the next due time of a test's `advanceTime`, or finish it.
    fn step_time(self: &Arc<Self>) {
        enum Next {
            Run(Option<u64>),
            Done(u64, Option<u64>),
            Failed(u64),
        }
        let pinned = |pin: Option<u64>, by: Duration| pin.map(|pin| pin + by.as_millis() as u64);
        let next = {
            let mut guard = self.timers();
            let timers = &mut *guard;
            let Some(steps) = &mut timers.steps else {
                return;
            };
            if steps.waiting.is_some() {
                return;
            }
            match timers.due.filter(|due| *due <= steps.to + DUE_ROUNDING) {
                Some(_) if steps.runs >= TIMER_RUNS => {
                    let call = steps.call;
                    timers.steps = None;
                    Next::Failed(call)
                }
                Some(due) => {
                    steps.runs += 1;
                    let pin = pinned(steps.pin, due.saturating_sub(steps.from));
                    timers.spent = timers.spent.max(due);
                    Next::Run(pin)
                }
                None => {
                    let (call, pin) = (steps.call, pinned(steps.pin, steps.to - steps.from));
                    timers.spent = timers.spent.max(steps.to);
                    timers.steps = None;
                    Next::Done(call, pin)
                }
            }
        };
        match next {
            Next::Run(pin) => {
                if pin.is_some() {
                    self.pin_clock(pin);
                }
                self.activate_then(
                    self.lifecycle.page(),
                    true,
                    Box::new(|session| session.run_timers()),
                    |inner, result, shows| inner.time_stepped(result, shows),
                );
            }
            Next::Done(call, pin) => {
                if pin.is_some() {
                    self.pin_clock(pin);
                }
                self.answer_time(call, Ok(serde_json::Value::Null));
            }
            Next::Failed(call) => self.answer_time(
                call,
                Err(format!(
                    "VIEW_TIMER: more than {TIMER_RUNS} timer runs in one advanceTime: a timer that keeps restarting itself is a busy loop"
                )),
            ),
        }
    }

    /// A step of `advanceTime` ran: one that changed the View waits for the frame showing it.
    fn time_stepped(self: &Arc<Self>, result: Option<Result<bool, String>>, shows: Shows) {
        let failed = match result {
            Some(Ok(_)) => {
                if shows != Shows::Nowhere {
                    // A frame that ran the step itself is in flight; otherwise the next one.
                    let after = self.main().next_flight + u64::from(shows == Shows::Next);
                    if let Some(steps) = &mut self.timers().steps {
                        steps.waiting = Some(after);
                    }
                    return;
                }
                None
            }
            Some(Err(error)) => Some(error),
            None => Some("E_PAGE_NOT_READY: the page went away".to_owned()),
        };
        match failed {
            Some(error) => {
                let call = self.timers().steps.take().map(|steps| steps.call);
                if let Some(call) = call {
                    self.answer_time(call, Err(error));
                }
            }
            None => {
                let inner = self.clone();
                self.adapter.post(Box::new(move || inner.step_time()));
            }
        }
    }

    /// Main thread, as a frame presents: an `advanceTime` step waiting for it goes on.
    pub(super) fn time_frame(self: &Arc<Self>) {
        let Some(after) = self.timers().steps.as_ref().and_then(|steps| steps.waiting) else {
            return;
        };
        let shown = {
            let main = self.main();
            main.acked_flight >= after || (!main.dirty && !main.busy())
        };
        if !shown {
            return;
        }
        if let Some(steps) = &mut self.timers().steps {
            steps.waiting = None;
        }
        self.step_time();
    }

    fn answer_time(&self, call: u64, outcome: Result<serde_json::Value, String>) {
        if let Some(slot) = self.main().automation_calls.get_mut(&call) {
            *slot = Some(outcome);
        }
    }
}

impl<A: PlatformAdapter> ViewHost<A> {
    /// `{op: "advanceTime", ms}`: on a still page, move its shown time by `ms`, running each timer
    /// that comes due at its own time with a frame between, and the page's clock and `closeAfterMs`
    /// countdowns with it; poll `result` until the frame showing the last step presented.
    pub(super) fn advance_time(
        &self,
        request: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let ms = request["ms"]
            .as_f64()
            .filter(|ms| ms.is_finite() && (0.0..=TIMER_MS as f64).contains(ms))
            .ok_or_else(|| format!("E_INVALID_ARG: advanceTime takes ms from 0 to {TIMER_MS}"))?
            .round() as u64;
        let pin = {
            let main = self.inner.main();
            if !main.host_environment.still() {
                return Err("E_INVALID_STATE: advanceTime steps a still page; pin view.environment({ still: true }) first".into());
            }
            main.clock.pin
        };
        let call = self.automation_call()?;
        let step = Duration::from_millis(ms);
        let replaced = {
            let mut timers = self.inner.timers();
            let from = timers.spent;
            timers.steps.replace(Steps {
                call,
                from,
                to: from + step,
                pin,
                runs: 0,
                waiting: None,
            })
        };
        if let Some(old) = replaced {
            self.inner.answer_time(
                old.call,
                Err("E_ACT_DROPPED: a later advanceTime replaced it".into()),
            );
        }
        self.inner.advance_autoclose(step);
        self.inner.step_time();
        Ok(serde_json::json!({ "call": call }))
    }
}
