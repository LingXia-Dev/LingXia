//! Raster threads that live for the process: a frame wakes them instead of spawning its own,
//! which costs a few hundred microseconds per thread per frame on a phone or TV core.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// How long a thread polls for the next job, or for the others to finish, before it sleeps:
/// waking a sleeping core can take hundreds of microseconds, more than most gaps between a
/// frame's jobs.
const SPIN: Duration = Duration::from_micros(50);

/// Polls `ready` for up to [`SPIN`]; whether it became true.
fn spin(ready: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if ready() {
            return true;
        }
        if start.elapsed() >= SPIN {
            return false;
        }
        for _ in 0..32 {
            std::hint::spin_loop();
        }
    }
}

/// A job's address with its lifetime erased; [`Pool::run`] does not return while a worker
/// may still call it.
#[derive(Clone, Copy)]
struct Job(*const (dyn Fn() + Sync + 'static));

// SAFETY: the pointee is `Sync`, and `run` keeps it alive until every worker is done with it.
unsafe impl Send for Job {}

struct State {
    job: Option<Job>,
    epoch: u64,
    /// Workers yet to finish the current job.
    running: usize,
    panicked: bool,
}

pub(super) struct Pool {
    size: usize,
    state: Mutex<State>,
    wake: Condvar,
    done: Condvar,
    /// One frame at a time; another caller spawns its own threads instead of waiting.
    busy: Mutex<()>,
    /// `State::epoch` and `State::running`, readable without the lock while spinning.
    epoch: AtomicU64,
    running: AtomicUsize,
}

impl Pool {
    /// The process's pool of `size` workers, started on first use.
    pub(super) fn get(size: usize) -> &'static Pool {
        static POOL: OnceLock<&'static Pool> = OnceLock::new();
        POOL.get_or_init(|| {
            let pool: &'static Pool = Box::leak(Box::new(Pool {
                size,
                state: Mutex::new(State {
                    job: None,
                    epoch: 0,
                    running: 0,
                    panicked: false,
                }),
                wake: Condvar::new(),
                done: Condvar::new(),
                busy: Mutex::new(()),
                epoch: AtomicU64::new(0),
                running: AtomicUsize::new(0),
            }));
            for index in 0..size {
                let spawned = std::thread::Builder::new()
                    .name(format!("lx-raster-{index}"))
                    .spawn(move || pool.serve());
                if spawned.is_err() {
                    // Fewer workers than counted would leave `run` waiting forever.
                    return Box::leak(Box::new(Pool {
                        size: 0,
                        state: Mutex::new(State {
                            job: None,
                            epoch: 0,
                            running: 0,
                            panicked: false,
                        }),
                        wake: Condvar::new(),
                        done: Condvar::new(),
                        busy: Mutex::new(()),
                        epoch: AtomicU64::new(0),
                        running: AtomicUsize::new(0),
                    }));
                }
            }
            pool
        })
    }

    pub(super) fn size(&self) -> usize {
        self.size
    }

    /// Runs `job` once on every worker and once on the caller, and returns when all are done:
    /// `Ok(false)` if a worker panicked. `None` when another frame holds the pool.
    pub(super) fn run(&self, job: &(dyn Fn() + Sync)) -> Option<bool> {
        // A panic rethrown below poisons the lock; the pool itself is still sound.
        let _busy = match self.busy.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        // SAFETY: only the lifetime changes; the wait below outlives every worker's call.
        let erased: &'static (dyn Fn() + Sync) = unsafe { std::mem::transmute(job) };
        {
            let mut state = lock(&self.state);
            state.job = Some(Job(erased));
            state.epoch += 1;
            state.running = self.size;
            state.panicked = false;
            self.running.store(self.size, Ordering::Release);
            self.epoch.store(state.epoch, Ordering::Release);
        }
        self.wake.notify_all();
        let own = catch_unwind(AssertUnwindSafe(job));
        spin(|| self.running.load(Ordering::Acquire) == 0);
        let mut state = lock(&self.state);
        while state.running > 0 {
            state = self.done.wait(state).unwrap_or_else(|p| p.into_inner());
        }
        state.job = None;
        let ok = !state.panicked;
        drop(state);
        if let Err(panic) = own {
            std::panic::resume_unwind(panic);
        }
        Some(ok)
    }

    fn serve(&self) {
        let mut seen = 0;
        loop {
            let job = {
                spin(|| self.epoch.load(Ordering::Acquire) != seen);
                let mut state = lock(&self.state);
                while state.epoch == seen {
                    state = self.wake.wait(state).unwrap_or_else(|p| p.into_inner());
                }
                seen = state.epoch;
                state.job
            };
            // SAFETY: `run` is waiting on `running`, so the job is alive.
            let panicked = job.is_some_and(|job| {
                catch_unwind(AssertUnwindSafe(|| unsafe { (*job.0)() })).is_err()
            });
            let mut state = lock(&self.state);
            state.panicked |= panicked;
            state.running -= 1;
            self.running.store(state.running, Ordering::Release);
            if state.running == 0 {
                self.done.notify_one();
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn every_worker_and_the_caller_run_the_job_each_time() {
        let pool = Pool::get(3);
        for _ in 0..50 {
            let calls = AtomicUsize::new(0);
            let job = || {
                calls.fetch_add(1, Ordering::Relaxed);
            };
            // Other tests draw on the same pool: `None` is one of them holding it.
            let ran = loop {
                if let Some(ran) = pool.run(&job) {
                    break ran;
                }
                calls.store(0, Ordering::Relaxed);
                std::thread::yield_now();
            };
            assert!(ran);
            assert_eq!(calls.load(Ordering::Relaxed), pool.size() + 1);
        }
    }

    #[test]
    fn a_panic_on_the_caller_leaves_the_pool_running_jobs() {
        let pool = Pool::get(3);
        let caller = std::thread::current().id();
        let panics = || {
            if std::thread::current().id() == caller {
                panic!("a band on the caller");
            }
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let run = |job: &(dyn Fn() + Sync)| {
            loop {
                assert!(std::time::Instant::now() < deadline, "the pool stays held");
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.run(job))) {
                    Ok(None) => std::thread::yield_now(),
                    outcome => return outcome,
                }
            }
        };
        assert!(run(&panics).is_err(), "the caller's panic is rethrown");
        assert!(matches!(run(&|| {}), Ok(Some(true))));
    }
}
