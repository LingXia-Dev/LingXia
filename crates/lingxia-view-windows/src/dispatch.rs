//! A page thread's task queue: a message-only window runs each posted task once, on the
//! thread that made it. Thread messages would be dropped by any modal loop on that thread.
use lingxia_view::platform::Task;
use std::cell::Cell;
use std::collections::{BinaryHeap, HashSet};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW,
    PostMessageW, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSW,
};
use windows::core::w;

const WM_TASK: u32 = WM_APP + 0x31;

/// Posts tasks to the thread that created it. Copy and send freely.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dispatcher {
    hwnd: isize,
    id: isize,
}

/// Dispatchers whose window stands. Windows soon gives a destroyed window's handle to another
/// window, whose procedure would ignore a task and leak it with all it holds; a post goes
/// out only under this lock, and a dispatcher leaves it before its window is destroyed.
static LIVE: LazyLock<RwLock<HashSet<isize>>> = LazyLock::new(Default::default);

thread_local! {
    static CURRENT: Cell<Option<Dispatcher>> = const { Cell::new(None) };
}

impl Dispatcher {
    /// The calling thread's dispatcher, made on first use. The thread must pump messages.
    pub fn current() -> Result<Self, String> {
        if let Some(dispatcher) = CURRENT.get() {
            return Ok(dispatcher);
        }
        let class = w!("LingXiaViewDispatch");
        // SAFETY: plain Win32 calls with static strings; a repeat registration fails harmlessly.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance.into()),
                None,
            )
            .map_err(|e| format!("dispatch window: {e}"))?
        };
        static NEXT: AtomicIsize = AtomicIsize::new(1);
        let dispatcher = Self {
            hwnd: hwnd.0 as isize,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        };
        live().insert(dispatcher.id);
        CURRENT.set(Some(dispatcher));
        Ok(dispatcher)
    }

    /// The calling thread is this dispatcher's.
    pub fn is_current(self) -> bool {
        CURRENT.get() == Some(self)
    }

    /// Runs `task` on the dispatcher's thread, exactly once; dropped if that thread's loop has
    /// ended.
    pub fn post(self, task: Task) {
        let live = LIVE.read().unwrap_or_else(|p| p.into_inner());
        if !live.contains(&self.id) {
            drop(live);
            return drop(task);
        }
        let raw = Box::into_raw(Box::new(task));
        // SAFETY: the window stands while the lock is held; on success its procedure takes
        // the box back exactly once.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut _)),
                WM_TASK,
                WPARAM(0),
                LPARAM(raw as isize),
            )
        };
        drop(live);
        if posted.is_err() {
            // SAFETY: never delivered, so still ours.
            drop(unsafe { Box::from_raw(raw) });
        }
    }

    /// The calling thread's loop has ended: tasks posted from now on are dropped, and those
    /// queued or waiting on a delay are dropped here. Windows discards a dead thread's queue
    /// without freeing the boxes, and a task may hold its page, its View host and their worker.
    pub(crate) fn retire_current() {
        let Some(dispatcher) = CURRENT.take() else {
            return;
        };
        live().remove(&dispatcher.id);
        let hwnd = HWND(dispatcher.hwnd as *mut _);
        let mut msg = MSG::default();
        // SAFETY: this thread's own window, destroyed once; each queued task box is taken back
        // exactly once, as `proc` would have. Drained first: destroying the window flushes its
        // messages, boxes and all.
        unsafe {
            while PeekMessageW(&mut msg, Some(hwnd), WM_TASK, WM_TASK, PM_REMOVE).as_bool() {
                if msg.lParam.0 != 0 {
                    drop(Box::from_raw(msg.lParam.0 as *mut Task));
                }
            }
            let _ = DestroyWindow(hwnd);
        }
        // `post_after` checks the dispatcher is live under this lock, so nothing lands later.
        let timed = {
            let mut queue = timers().queue.lock().unwrap_or_else(|p| p.into_inner());
            let (mine, others) = std::mem::take(&mut queue.0)
                .into_iter()
                .partition::<Vec<_>, _>(|due| due.target == dispatcher);
            queue.0 = others.into();
            mine
        };
        drop(timed);
    }

    fn alive(self) -> bool {
        LIVE.read()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&self.id)
    }

    pub fn post_after(self, delay: Duration, task: Task) {
        if delay.is_zero() {
            return self.post(task);
        }
        timers().schedule(Instant::now() + delay, self, task);
    }
}

fn live() -> std::sync::RwLockWriteGuard<'static, HashSet<isize>> {
    LIVE.write().unwrap_or_else(|p| p.into_inner())
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_TASK && lparam.0 != 0 {
        // SAFETY: boxed by `post`, delivered once.
        let task = unsafe { Box::from_raw(lparam.0 as *mut Task) };
        task();
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

struct Due {
    at: Instant,
    seq: u64,
    target: Dispatcher,
    task: Task,
}

impl PartialEq for Due {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.seq) == (other.at, other.seq)
    }
}
impl Eq for Due {}
impl PartialOrd for Due {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Due {
    // Earliest first out of the max-heap.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (other.at, other.seq).cmp(&(self.at, self.seq))
    }
}

struct Timers {
    queue: Mutex<(BinaryHeap<Due>, u64)>,
    wake: Condvar,
}

fn timers() -> &'static Timers {
    static TIMERS: OnceLock<&'static Timers> = OnceLock::new();
    TIMERS.get_or_init(|| {
        let timers: &'static Timers = Box::leak(Box::new(Timers {
            queue: Mutex::new((BinaryHeap::new(), 0)),
            wake: Condvar::new(),
        }));
        let _ = std::thread::Builder::new()
            .name("lingxia-view-timers".into())
            .spawn(move || timers.run());
        timers
    })
}

impl Timers {
    fn schedule(&self, at: Instant, target: Dispatcher, task: Task) {
        let mut queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        if !target.alive() {
            drop(queue);
            return drop(task);
        }
        queue.1 += 1;
        let seq = queue.1;
        queue.0.push(Due {
            at,
            seq,
            target,
            task,
        });
        self.wake.notify_one();
    }

    fn run(&self) {
        let mut queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            let now = Instant::now();
            match queue.0.peek().map(|due| due.at) {
                Some(at) if at <= now => {
                    let due = queue.0.pop().expect("peeked");
                    drop(queue);
                    due.target.post(due.task);
                    queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
                }
                Some(at) => {
                    queue = self
                        .wake
                        .wait_timeout(queue, at - now)
                        .unwrap_or_else(|p| p.into_inner())
                        .0;
                }
                None => queue = self.wake.wait(queue).unwrap_or_else(|p| p.into_inner()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc::channel;

    /// A task that reaches a page thread between its loop ending and the thread exiting is
    /// dropped, releasing what it holds; Windows would discard it with its box.
    #[test]
    fn a_task_posted_after_the_loop_ends_is_dropped() {
        let held = Arc::new(());
        let (made, dispatcher) = channel();
        let (ended, loop_ended) = channel();
        let (posted, after_post) = channel::<()>();
        let thread = std::thread::spawn(move || {
            made.send(Dispatcher::current().unwrap()).unwrap();
            crate::quit_message_loop();
            crate::run_message_loop();
            ended.send(()).unwrap();
            after_post.recv().unwrap();
        });
        let dispatcher = dispatcher.recv().unwrap();
        loop_ended.recv().unwrap();
        let task_holds = held.clone();
        dispatcher.post(Box::new(move || drop(task_holds)));
        posted.send(()).unwrap();
        thread.join().unwrap();
        assert_eq!(Arc::strong_count(&held), 1);
    }

    /// A task queued but not yet run when the loop ends is dropped with its thread.
    #[test]
    fn a_task_queued_when_the_thread_finishes_is_dropped() {
        let held = Arc::new(());
        let task_holds = held.clone();
        std::thread::spawn(move || {
            Dispatcher::current()
                .unwrap()
                .post(Box::new(move || drop(task_holds)));
            Dispatcher::retire_current();
        })
        .join()
        .unwrap();
        assert_eq!(Arc::strong_count(&held), 1);
    }

    /// A delayed task for a page thread that has finished is dropped then, not when due.
    #[test]
    fn a_delayed_task_is_dropped_when_its_thread_finishes() {
        let held = Arc::new(());
        let task_holds = held.clone();
        std::thread::spawn(move || {
            let dispatcher = Dispatcher::current().unwrap();
            dispatcher.post_after(
                Duration::from_secs(3600),
                Box::new(move || drop(task_holds)),
            );
            crate::quit_message_loop();
            crate::run_message_loop();
        })
        .join()
        .unwrap();
        assert_eq!(Arc::strong_count(&held), 1);
    }

    /// A task for a finished dispatcher is freed at once, whichever window took its handle;
    /// a window of another kind would ignore it and leak what it holds.
    #[test]
    fn a_task_for_a_finished_dispatcher_is_freed_and_never_runs() {
        let (made, dispatcher) = channel();
        std::thread::spawn(move || {
            made.send(Dispatcher::current().unwrap()).unwrap();
            crate::quit_message_loop();
            crate::run_message_loop();
        })
        .join()
        .unwrap();
        let finished = dispatcher.recv().unwrap();
        let (held, (ran, did_run)) = (Arc::new(()), channel());
        let thread = std::thread::spawn({
            let held = held.clone();
            move || {
                let live = Dispatcher::current().unwrap();
                // As if a window of another kind took the finished one's handle.
                // SAFETY: a plain message-only window of a system class, on this thread.
                let other = unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        w!("STATIC"),
                        None,
                        WINDOW_STYLE(0),
                        0,
                        0,
                        0,
                        0,
                        Some(HWND_MESSAGE),
                        None,
                        None,
                        None,
                    )
                    .unwrap()
                };
                let reused = Dispatcher {
                    hwnd: other.0 as isize,
                    id: finished.id,
                };
                reused.post(Box::new(move || {
                    let _held = held;
                    ran.send(()).unwrap();
                }));
                live.post(Box::new(crate::quit_message_loop));
                crate::run_message_loop();
            }
        });
        thread.join().unwrap();
        assert!(did_run.try_recv().is_err());
        assert_eq!(Arc::strong_count(&held), 1);
    }
}
