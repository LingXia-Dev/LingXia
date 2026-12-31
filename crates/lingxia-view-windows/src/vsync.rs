//! Display refreshes for pages that asked for one: a single thread waits on DWM's next
//! composition while any request is pending, then posts each page its vsync.
use crate::dispatch::Dispatcher;
use lingxia_view::platform::Task;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer,
    TIMER_ALL_ACCESS, WaitForSingleObject,
};

static COMPOSING: AtomicBool = AtomicBool::new(true);

/// False when DWM composition is unavailable (e.g. a locked or GUI-less remote session).
pub(crate) fn display_composing() -> bool {
    COMPOSING.load(Ordering::Relaxed)
}

/// Sleeps ~16.67 ms at 60 Hz using a high-resolution waitable timer when DWM composition is
/// unavailable (`std::thread::sleep(16ms)` rounds up to two 15.625 ms ticks = 31.25 ms on Windows).
fn sleep_fallback_vblank() {
    // SAFETY: anonymous high-resolution timer owned and closed within this call.
    unsafe {
        if let Ok(timer) = CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        ) {
            let due: i64 = -166_667;
            if SetWaitableTimer(timer, &due, 0, None, None, false).is_ok() {
                let _ = WaitForSingleObject(timer, INFINITE);
                let _ = CloseHandle(timer);
                return;
            }
            let _ = CloseHandle(timer);
        }
    }
    std::thread::sleep(Duration::from_millis(16));
}

/// Called on the page's thread with the frame's time to screen and the refresh interval (µs).
pub(crate) type Tick = Box<dyn FnOnce(i64, u64) + Send>;

#[derive(Default)]
struct Pending {
    pages: HashMap<i64, (Dispatcher, Tick)>,
    steps: Vec<(Dispatcher, Task)>,
}

struct Source {
    pending: Mutex<Pending>,
    wake: Condvar,
}

fn source() -> &'static Source {
    static SOURCE: OnceLock<&'static Source> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let source: &'static Source = Box::leak(Box::new(Source {
            pending: Mutex::default(),
            wake: Condvar::new(),
        }));
        let _ = std::thread::Builder::new()
            .name("lingxia-view-vsync".into())
            .spawn(move || source.run());
        source
    })
}

/// The next refresh calls `tick` on `dispatcher`'s thread; a newer request from the same page
/// replaces an unanswered one.
pub(crate) fn request(token: i64, dispatcher: Dispatcher, tick: Tick) {
    let source = source();
    source
        .pending
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .pages
        .insert(token, (dispatcher, tick));
    source.wake.notify_one();
}

/// The next refresh runs `task` on `dispatcher`'s thread, after the pages presented.
pub(crate) fn step(dispatcher: Dispatcher, task: Task) {
    let source = source();
    source
        .pending
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .steps
        .push((dispatcher, task));
    source.wake.notify_one();
}

pub(crate) fn cancel(token: i64) {
    source()
        .pending
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .pages
        .remove(&token);
}

impl Source {
    fn run(&self) {
        loop {
            {
                let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
                while pending.pages.is_empty() && pending.steps.is_empty() {
                    pending = self.wake.wait(pending).unwrap_or_else(|p| p.into_inner());
                }
            }
            // SAFETY: no arguments; fails without desktop composition (a locked or headless session).
            if unsafe { DwmFlush() }.is_err() {
                COMPOSING.store(false, Ordering::Relaxed);
                sleep_fallback_vblank();
            } else {
                COMPOSING.store(true, Ordering::Relaxed);
            }
            let (present_in, interval) = timing();
            let due = std::mem::take(&mut *self.pending.lock().unwrap_or_else(|p| p.into_inner()));
            for (_, (dispatcher, tick)) in due.pages {
                dispatcher.post(Box::new(move || tick(present_in, interval)));
            }
            for (dispatcher, task) in due.steps {
                dispatcher.post(task);
            }
        }
    }
}

/// Microseconds to the next vblank, and the refresh period.
fn timing() -> (i64, u64) {
    let (present_in, interval, _) = timing_with_vblank();
    (present_in, interval)
}

/// Microseconds to the next vblank, the refresh period, and a monotonic refresh-period id so
/// live resize can present at most one immediate frame per display refresh.
pub(crate) fn timing_with_vblank() -> (i64, u64, u64) {
    static ORIGIN: OnceLock<std::time::Instant> = OnceLock::new();
    let fallback_vblank = (ORIGIN
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros()
        / 16_667) as u64
        + 1;
    let fallback = (16_667, 16_667, fallback_vblank);
    let mut info = DWM_TIMING_INFO {
        cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    let (mut now, mut frequency) = (0i64, 0i64);
    // SAFETY: out-parameters on the stack.
    let ok = unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut info).is_ok()
            && QueryPerformanceCounter(&mut now).is_ok()
            && QueryPerformanceFrequency(&mut frequency).is_ok()
    };
    if !ok || frequency <= 0 || info.qpcRefreshPeriod == 0 {
        COMPOSING.store(false, Ordering::Relaxed);
        return fallback;
    }
    COMPOSING.store(true, Ordering::Relaxed);
    let micros = |ticks: i64| ticks.saturating_mul(1_000_000) / frequency;
    let period = info.qpcRefreshPeriod as i64;
    let mut next = info.qpcVBlank as i64;
    while next <= now {
        next += period;
    }
    let vblank = (next / period.max(1)).max(1) as u64;
    (micros(next - now), micros(period).max(1) as u64, vblank)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_refresh_runs_every_step_asked_for_once() {
        let (ran, steps) = channel();
        std::thread::spawn(move || {
            let page = Dispatcher::current().unwrap();
            for motion in ["list", "drag"] {
                let ran = ran.clone();
                step(page, Box::new(move || ran.send(motion).unwrap()));
            }
            page.post_after(
                Duration::from_millis(300),
                Box::new(crate::quit_message_loop),
            );
            drop(ran);
            crate::run_message_loop();
        })
        .join()
        .unwrap();
        assert_eq!(steps.iter().collect::<Vec<_>>(), ["list", "drag"]);
    }
}
