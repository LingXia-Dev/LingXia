//! View timers on the session side: the View keeps the list, the host keeps the time. Two
//! native calls link them: the shown time a turn reads, and the earliest due time on change.
use super::*;
use crate::engine::JSContext;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// One isolate's link; a hot swap gives the new isolate its own.
#[derive(Default)]
pub(crate) struct TimerLink {
    pub(super) sensors: Arc<Mutex<super::sensors::Link>>,
    /// The page's shown time for the turn now running, in ms (`f64` bits).
    time: AtomicU64,
    /// The earliest due shown time the View reported since the host took it; `Some(None)`: none.
    due: Mutex<Option<Option<f64>>>,
}

pub(super) fn install(context: &JSContext, link: &Arc<TimerLink>) -> Result<(), String> {
    super::sensors::install(context, link.sensors.clone())?;
    let time = Arc::clone(link);
    let shown = crate::engine::JSFunc::new(context, move || {
        f64::from_bits(time.time.load(Ordering::Acquire))
    })
    .map_err(|e| e.to_string())?;
    let due = Arc::clone(link);
    let reported = crate::engine::JSFunc::new(context, move |at: f64| {
        let at = (at.is_finite() && at >= 0.0).then_some(at);
        *due.due.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
    })
    .map_err(|e| e.to_string())?;
    // A monotonic clock at sub-millisecond resolution for `performance.now()`; Date.now() is
    // whole milliseconds, so frame deltas would alternate 16/17.
    let start = std::time::Instant::now();
    let now = crate::engine::JSFunc::new(context, move || start.elapsed().as_secs_f64() * 1000.0)
        .map_err(|e| e.to_string())?;
    let global = context.global();
    global.set("__lingxiaNow", now).map_err(|e| e.to_string())?;
    global
        .set("__lingxiaShownTime", shown)
        .map_err(|e| e.to_string())?;
    global
        .set("__lingxiaTimersDue", reported)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl ViewSession {
    /// The shown time, in ms, that View code running from now on reads.
    pub fn set_shown_time(&self, ms: f64) {
        self.timers.time.store(ms.to_bits(), Ordering::Release);
    }

    /// The earliest due shown time in ms the View reported since the last call: `None` when
    /// unchanged, `Some(None)` when nothing is pending.
    pub fn take_timer_due(&self) -> Option<Option<f64>> {
        self.timers
            .due
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    /// One timer turn at the shown time last set: every timer due by then runs, in order.
    /// True when it left state to render or messages for Logic.
    pub fn run_timers(&mut self) -> Result<bool, String> {
        let ms = f64::from_bits(self.timers.time.load(Ordering::Acquire));
        let call = format!("__lingxiaRunTimers({ms}) > 0 && __lingxiaTimersChanged()");
        self.send_loudness()?;
        let changed: bool = self.execute(|| {
            self.context
                .eval(Source::from_bytes(call.as_bytes()))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        self.take_handler_failure()?;
        Ok(changed)
    }

    /// The isolate running now; a hot swap brings another.
    pub(crate) fn isolate(&self) -> u64 {
        self.isolate
    }
}
