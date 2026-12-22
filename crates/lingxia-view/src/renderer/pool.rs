//! CPU frames rasterize off the View worker on a small process pool: on a device
//! without a GPU target a full-screen debug raster takes seconds and would hold
//! up every page sharing the worker. Each page keeps one pending frame; a newer one replaces it.
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};

/// At most this many pages rasterize at once, process-wide.
const THREADS: usize = 2;

/// A page with a frame waiting.
trait Slot: Send + Sync {
    fn shown(&self) -> bool;
    /// Renders the pending frame; true while another is pending.
    fn render_next(&self) -> bool;
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Arc<dyn Slot>>,
    shown_running: usize,
    hidden_running: usize,
}

impl Queue {
    /// A shown page's frame first. A hidden page's catch-up frame waits until none is
    /// queued or rasterizing, and one at a time, so a thread is free when one comes.
    fn next(&mut self) -> Option<(Arc<dyn Slot>, bool)> {
        if let Some(index) = self.waiting.iter().position(|slot| slot.shown()) {
            return self.waiting.remove(index).map(|slot| (slot, true));
        }
        if self.shown_running > 0 || self.hidden_running > 0 {
            return None;
        }
        self.waiting.pop_front().map(|slot| (slot, false))
    }
}

static POOL: LazyLock<Arc<(Mutex<Queue>, Condvar)>> = LazyLock::new(|| {
    let pool = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
    for index in 0..THREADS {
        let pool = pool.clone();
        let _ = std::thread::Builder::new()
            .name(format!("lingxia-view-raster-{index}"))
            .spawn(move || serve(&pool));
    }
    pool
});

fn lock(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(|p| p.into_inner())
}

fn serve((queue, ready): &(Mutex<Queue>, Condvar)) {
    let mut guard = lock(queue);
    loop {
        let Some((slot, shown)) = guard.next() else {
            guard = ready.wait(guard).unwrap_or_else(|p| p.into_inner());
            continue;
        };
        *if shown {
            &mut guard.shown_running
        } else {
            &mut guard.hidden_running
        } += 1;
        drop(guard);
        let more = slot.render_next();
        guard = lock(queue);
        *if shown {
            &mut guard.shown_running
        } else {
            &mut guard.hidden_running
        } -= 1;
        if more {
            guard.waiting.push_back(slot);
        }
        ready.notify_all();
    }
}

/// A page was shown or hidden: its waiting frame may now go first, or wait.
pub fn reranked() {
    let pool = &*POOL;
    let _guard = lock(&pool.0);
    pool.1.notify_all();
}

struct State<T> {
    next: Option<T>,
    running: bool,
}

/// One page's frames, rendered in submission order with superseded ones skipped.
pub struct Mailbox<T> {
    state: Mutex<State<T>>,
    render: Box<dyn Fn(T) + Send + Sync>,
    shown: Box<dyn Fn() -> bool + Send + Sync>,
}

impl<T: Send + 'static> Mailbox<T> {
    pub fn new(render: impl Fn(T) + Send + Sync + 'static) -> Arc<Self> {
        Self::ranked(render, || true)
    }

    /// Frames of a page that `shown` says is hidden wait behind shown pages' frames: a
    /// window returning redraws every retained page at once.
    pub fn ranked(
        render: impl Fn(T) + Send + Sync + 'static,
        shown: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                next: None,
                running: false,
            }),
            render: Box::new(render),
            shown: Box::new(shown),
        })
    }

    /// Queue `frame` on the pool, replacing a frame not yet started.
    pub fn submit(self: &Arc<Self>, frame: T) {
        {
            let mut state = self.lock();
            state.next = Some(frame);
            if state.running {
                return;
            }
            state.running = true;
        }
        let pool = &*POOL;
        lock(&pool.0).waiting.push_back(self.clone());
        pool.1.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl<T: Send + 'static> Slot for Mailbox<T> {
    fn shown(&self) -> bool {
        (self.shown)()
    }

    fn render_next(&self) -> bool {
        let frame = {
            let mut state = self.lock();
            let Some(frame) = state.next.take() else {
                state.running = false;
                return false;
            };
            frame
        };
        // A frame that panics is dropped; the page's later frames still render.
        let rendered =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (self.render)(frame)));
        if rendered.is_err() {
            log::error!(target: "lingxia_view", "a CPU frame panicked while rasterizing; dropped");
        }
        let mut state = self.lock();
        state.running = state.next.is_some();
        state.running
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    #[test]
    fn a_frame_that_panics_leaves_the_page_and_the_pool_rendering() {
        let (rendered, frames) = channel();
        let rendered = Mutex::new(rendered);
        let mailbox = Mailbox::new(move |frame: u32| {
            if frame == 0 {
                panic!("test fault while rasterizing");
            }
            rendered.lock().unwrap().send(frame).unwrap();
        });
        // More panics than the pool has threads.
        for _ in 0..=THREADS {
            mailbox.submit(0);
            std::thread::sleep(Duration::from_millis(20));
        }
        mailbox.submit(1);
        assert_eq!(frames.recv_timeout(Duration::from_secs(5)), Ok(1));
    }
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_slow_frame_never_holds_up_the_submitter_and_newer_frames_replace_pending_ones() {
        let (rendered, frames) = channel();
        let (release, gate) = channel::<()>();
        let (started, running) = channel();
        let gate = Mutex::new(gate);
        let rendered = Mutex::new(rendered);
        let mailbox = Mailbox::new(move |frame: u32| {
            if frame == 1 {
                started.send(()).unwrap();
                let _ = gate.lock().unwrap().recv();
            }
            rendered.lock().unwrap().send(frame).unwrap();
        });
        mailbox.submit(1);
        running.recv_timeout(Duration::from_secs(5)).unwrap();
        // Each returns at once although frame 1 is still rendering.
        for frame in 2..=4 {
            mailbox.submit(frame);
        }
        release.send(()).unwrap();
        let order: Vec<u32> = frames.iter().take(2).collect();
        assert_eq!(
            order,
            [1, 4],
            "frames 2 and 3 were superseded before they started"
        );
        assert!(frames.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn a_hidden_page_frame_waits_for_a_shown_page_frame_or_for_being_shown() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (release, gate) = channel::<()>();
        let (started, running) = channel();
        let gate = Mutex::new(gate);
        let shown = Mailbox::new(move |_: u32| {
            started.send(()).unwrap();
            let _ = gate.lock().unwrap().recv();
        });
        let (rendered, frames) = channel();
        let rendered = Mutex::new(rendered);
        let visible = Arc::new(AtomicBool::new(false));
        let hidden = Mailbox::ranked(
            move |frame: u32| rendered.lock().unwrap().send(frame).unwrap(),
            {
                let visible = visible.clone();
                move || visible.load(Ordering::Acquire)
            },
        );
        shown.submit(0);
        running.recv_timeout(Duration::from_secs(5)).unwrap();
        hidden.submit(1);
        assert!(
            frames.recv_timeout(Duration::from_millis(100)).is_err(),
            "a thread was free, but the shown page's frame was rasterizing"
        );
        visible.store(true, Ordering::Release);
        reranked();
        assert_eq!(frames.recv_timeout(Duration::from_secs(5)), Ok(1));
        visible.store(false, Ordering::Release);
        release.send(()).unwrap();
        shown.submit(0);
        running.recv_timeout(Duration::from_secs(5)).unwrap();
        hidden.submit(2);
        assert!(frames.recv_timeout(Duration::from_millis(100)).is_err());
        release.send(()).unwrap();
        assert_eq!(frames.recv_timeout(Duration::from_secs(5)), Ok(2));
    }
}
