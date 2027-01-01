//! The one STA thread that owns every WebView2 controller and every WebView
//! host window.
//!
//! Host layout code calls synchronously into controllers. With a thread per
//! controller those calls formed wait cycles: two UI threads each blocked on a
//! reply only the other could produce, because a waiting thread does not run
//! its own queued commands. On one thread a call either runs in place or is
//! queued behind work already on the stack, so no UI thread waits on another.

use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::Instant;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer,
    MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
    PostMessageW, QS_ALLINPUT, RegisterClassW, SetTimer, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_QUIT, WM_TIMER, WNDCLASSW,
};

const WM_LINGXIA_RUN: u32 = WM_APP + 0x155;
const DELAYED_TIMER_ID: usize = 1;
const PUMP_SLICE: Duration = Duration::from_millis(10);

type Task = Box<dyn FnOnce() + Send>;
type LocalTask = Box<dyn FnOnce()>;
type DelayedTask = (Instant, LocalTask);

struct UiThread {
    thread_id: u32,
    dispatcher: isize,
}

struct TaskQueue {
    tasks: VecDeque<Task>,
    wake_pending: bool,
}

impl TaskQueue {
    const fn new() -> Self {
        Self {
            tasks: VecDeque::new(),
            wake_pending: false,
        }
    }
}

static UI_THREAD: OnceLock<UiThread> = OnceLock::new();
static TASKS: Mutex<TaskQueue> = Mutex::new(TaskQueue::new());

thread_local! {
    static DELAYED: RefCell<Vec<DelayedTask>> = const { RefCell::new(Vec::new()) };
}

fn ui_thread() -> &'static UiThread {
    UI_THREAD.get_or_init(spawn_ui_thread)
}

pub(crate) fn is_ui_thread() -> bool {
    UI_THREAD
        .get()
        .is_some_and(|ui| ui.thread_id == unsafe { Threading::GetCurrentThreadId() })
}

fn wake_dispatcher() {
    let ui = ui_thread();
    unsafe {
        let _ = PostMessageW(
            Some(hwnd_from_handle(ui.dispatcher)),
            WM_LINGXIA_RUN,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

/// Queues `task` behind everything already posted to the UI thread.
pub(crate) fn post(task: Task) {
    let need_wake = {
        let mut queue = TASKS.lock().unwrap_or_else(|err| err.into_inner());
        queue.tasks.push_back(task);
        let wake = !queue.wake_pending;
        queue.wake_pending = true;
        wake
    };
    if need_wake {
        wake_dispatcher();
    }
}

/// Runs `task` on the UI thread after `delay`. Must be called on the UI thread.
#[cfg_attr(not(feature = "webview2"), allow(dead_code))]
pub(crate) fn post_after(delay: Duration, task: impl FnOnce() + 'static) {
    debug_assert!(is_ui_thread());
    DELAYED.with(|delayed| {
        delayed
            .borrow_mut()
            .push((Instant::now() + delay, Box::new(task)))
    });
    arm_delayed_timer();
}

/// Runs `f` on the UI thread and returns its result; `None` if the UI thread
/// dropped the task.
pub fn run_on_webview_ui_thread<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    if is_ui_thread() {
        return Some(f());
    }
    let (tx, rx) = mpsc::channel();
    post(Box::new(move || {
        let _ = tx.send(f());
    }));
    recv_reply_pumping(&rx, None).ok()
}

/// Whether the caller is the thread that owns WebView controllers and host
/// windows.
pub fn is_webview_ui_thread() -> bool {
    is_ui_thread()
}

/// Waits on the UI thread for `rx`, running every message meanwhile: the
/// reply usually arrives through a WebView2 callback on this same thread.
#[cfg_attr(not(feature = "webview2"), allow(dead_code))]
pub(crate) fn pump_until<T>(
    rx: &Receiver<T>,
    timeout: Option<Duration>,
) -> std::result::Result<T, mpsc::RecvTimeoutError> {
    let deadline = timeout.map(|timeout| Instant::now() + timeout);
    loop {
        match rx.try_recv() {
            Ok(reply) => return Ok(reply),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(mpsc::RecvTimeoutError::Disconnected);
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let slice = match deadline {
            Some(deadline) => {
                let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                    return Err(mpsc::RecvTimeoutError::Timeout);
                };
                PUMP_SLICE.min(left)
            }
            None => PUMP_SLICE,
        };
        let mut msg = MSG::default();
        unsafe {
            if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message != WM_QUIT {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            } else {
                MsgWaitForMultipleObjectsEx(
                    None,
                    slice.as_millis() as u32,
                    QS_ALLINPUT,
                    MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS(0x0004), // MWMO_INPUTAVAILABLE
                );
            }
        }
    }
}

fn spawn_ui_thread() -> UiThread {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("lingxia-webview-ui".to_string())
        .spawn(move || {
            unsafe {
                // OleInitialize = CoInitializeEx(STA) + OLE (clipboard/drag-drop);
                // composition hosting registers surface windows as drop targets.
                if let Err(err) = windows::Win32::System::Ole::OleInitialize(None) {
                    log::error!("WebView UI thread OleInitialize failed: {err}");
                }
            }
            let dispatcher = create_dispatcher_window();
            let _ = tx.send((unsafe { Threading::GetCurrentThreadId() }, dispatcher));
            run_loop();
        })
        .expect("spawn WebView UI thread");
    let (thread_id, dispatcher) = rx.recv().expect("WebView UI thread failed to start");
    if dispatcher == 0 {
        log::error!("WebView UI dispatcher window could not be created");
    }
    UiThread {
        thread_id,
        dispatcher,
    }
}

fn run_loop() -> ! {
    let mut msg = MSG::default();
    loop {
        // WM_QUIT is ignored: this thread outlives individual host windows,
        // and the app exits through the host's own message loop.
        match unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 {
            status if status > 0 => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
            0 => {}
            _ => {
                log::error!("GetMessageW failed in WebView UI loop");
                thread::yield_now();
            }
        }
    }
}

fn create_dispatcher_window() -> isize {
    let class_name = windows::core::w!("LingXiaWebViewUiDispatcher");
    let class = WNDCLASSW {
        lpfnWndProc: Some(dispatcher_proc),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR::null(),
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
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or(0)
    }
}

// A message-only window rather than thread messages: modal loops (menus,
// window sizing, WebView2's own creation pump) dispatch window messages but
// drop thread messages.
unsafe extern "system" fn dispatcher_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    match msg {
        WM_LINGXIA_RUN => {
            run_posted_tasks();
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_TIMER if wparam.0 == DELAYED_TIMER_ID => {
            run_due_delayed_tasks();
            windows::Win32::Foundation::LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_posted_tasks() {
    // Pop one task per wake and re-post before running it so a task that
    // enters `pump_until` or a modal loop never strands tasks queued behind it.
    let (task, has_more) = {
        let mut queue = TASKS.lock().unwrap_or_else(|err| err.into_inner());
        let task = queue.tasks.pop_front();
        let more = !queue.tasks.is_empty();
        queue.wake_pending = more;
        (task, more)
    };
    if has_more {
        wake_dispatcher();
    }
    if let Some(task) = task {
        run_guarded(task);
    }
}

fn run_due_delayed_tasks() {
    let now = Instant::now();
    let next_due = DELAYED.with(|delayed| {
        let mut delayed = delayed.borrow_mut();
        let index = delayed
            .iter()
            .enumerate()
            .filter(|(_, (at, _))| *at <= now)
            .min_by_key(|(_, (at, _))| *at)
            .map(|(index, _)| index)?;
        Some(delayed.swap_remove(index).1)
    });
    arm_delayed_timer();
    if let Some(task) = next_due {
        run_guarded(task);
    }
}

fn arm_delayed_timer() {
    let dispatcher = hwnd_from_handle(ui_thread().dispatcher);
    let next = DELAYED.with(|delayed| delayed.borrow().iter().map(|(at, _)| *at).min());
    unsafe {
        match next {
            Some(at) => {
                let wait = at.saturating_duration_since(Instant::now()).as_millis();
                let wait_ms = u32::try_from(wait).unwrap_or(u32::MAX).max(1);
                SetTimer(Some(dispatcher), DELAYED_TIMER_ID, wait_ms, None);
            }
            None => {
                let _ = KillTimer(Some(dispatcher), DELAYED_TIMER_ID);
            }
        }
    }
}

// A panic must not unwind out of the window procedure, and one failing task
// must not take every WebView down with the thread.
fn run_guarded(task: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(task)).is_err() {
        log::error!("WebView UI task panicked");
    }
}

/// Waits off the UI thread for a dispatched command's reply while delivering
/// incoming cross-thread sent messages (via `PeekMessageW(PM_NOREMOVE)`). A
/// caller that owns windows would otherwise deadlock: the UI thread serving
/// the command can itself block in a synchronous send to one of them.
pub(crate) fn recv_reply_pumping<T>(
    resp_rx: &Receiver<T>,
    timeout: Option<Duration>,
) -> std::result::Result<T, mpsc::RecvTimeoutError> {
    let deadline = timeout.map(|timeout| Instant::now() + timeout);
    loop {
        let slice = match deadline {
            Some(deadline) => {
                let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                    return Err(mpsc::RecvTimeoutError::Timeout);
                };
                PUMP_SLICE.min(left)
            }
            None => PUMP_SLICE,
        };
        match resp_rx.recv_timeout(slice) {
            Err(mpsc::RecvTimeoutError::Timeout) => unsafe {
                let mut msg = MSG::default();
                let _ = WindowsAndMessaging::PeekMessageW(
                    &mut msg,
                    None,
                    0,
                    0,
                    WindowsAndMessaging::PM_NOREMOVE,
                );
                dispatch_com_calls();
            },
            reply => return reply,
        }
    }
}

thread_local! {
    static COM_WINDOW: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) };
}

/// Run COM calls marshalled into this thread's STA. COM posts them to the
/// thread's hidden `OleMainThreadWndClass` window, so the sent-message pump
/// above never sees them: a WebView2 callback into a waiting host thread then
/// stalls both threads until the command times out. Only that window's
/// messages are dispatched; other posted UI work stays queued.
fn dispatch_com_calls() {
    let window = COM_WINDOW.with(|cached| {
        // Not cached while absent: COM may initialize this thread later.
        cached.get().or_else(|| {
            let found = com_window_for_current_thread();
            if found.is_some() {
                cached.set(found);
            }
            found
        })
    });
    let Some(window) = window else {
        return;
    };
    let window = HWND(window as *mut _);
    let mut msg = MSG::default();
    unsafe {
        while WindowsAndMessaging::PeekMessageW(
            &mut msg,
            Some(window),
            0,
            0,
            WindowsAndMessaging::PM_REMOVE,
        )
        .as_bool()
        {
            WindowsAndMessaging::DispatchMessageW(&msg);
        }
    }
}

fn com_window_for_current_thread() -> Option<isize> {
    let thread = unsafe { Threading::GetCurrentThreadId() };
    let mut after = None;
    loop {
        let window = unsafe {
            WindowsAndMessaging::FindWindowExW(
                Some(WindowsAndMessaging::HWND_MESSAGE),
                after,
                windows::core::w!("OleMainThreadWndClass"),
                None,
            )
        }
        .ok()?;
        if unsafe { WindowsAndMessaging::GetWindowThreadProcessId(window, None) } == thread {
            return Some(window.0 as isize);
        }
        after = Some(window);
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
    use windows::core::{Interface, Ref, implement};

    #[implement(IClassFactory, Agile = false)]
    struct ApartmentProbe {
        owner: u32,
    }

    impl IClassFactory_Impl for ApartmentProbe_Impl {
        fn CreateInstance(
            &self,
            _: Ref<windows::core::IUnknown>,
            _: *const windows::core::GUID,
            _: *mut *mut std::ffi::c_void,
        ) -> windows::core::Result<()> {
            assert_eq!(
                unsafe { super::Threading::GetCurrentThreadId() },
                self.owner
            );
            Err(windows::Win32::Foundation::E_NOTIMPL.into())
        }

        fn LockServer(&self, _: windows::core::BOOL) -> windows::core::Result<()> {
            assert_eq!(
                unsafe { super::Threading::GetCurrentThreadId() },
                self.owner
            );
            Ok(())
        }
    }

    #[test]
    fn reply_wait_services_com_calls_back_into_the_waiting_apartment() {
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize, IStream,
            Marshal::CoMarshalInterThreadInterfaceInStream,
            StructuredStorage::CoGetInterfaceAndReleaseStream,
        };

        std::thread::spawn(|| unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let probe: IClassFactory = ApartmentProbe {
                owner: super::Threading::GetCurrentThreadId(),
            }
            .into();
            let stream = CoMarshalInterThreadInterfaceInStream(&IClassFactory::IID, &probe)
                .unwrap()
                .into_raw() as usize;
            let (sender, receiver) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
                let stream = std::mem::ManuallyDrop::new(IStream::from_raw(stream as *mut _));
                let proxy: IClassFactory = CoGetInterfaceAndReleaseStream(&*stream).unwrap();
                let result = proxy
                    .CreateInstance::<_, windows::core::IUnknown>(None)
                    .map(|_| ())
                    .map_err(|err| err.code());
                drop(proxy);
                CoUninitialize();
                sender.send(result).unwrap();
            });
            let reply =
                super::recv_reply_pumping(&receiver, Some(std::time::Duration::from_secs(2)));
            // Keep the apartment available for cleanup even if the regression
            // returns a timeout; joining the marshaling worker must not hang.
            if reply.is_err() {
                let mut msg = super::MSG::default();
                while super::WindowsAndMessaging::PeekMessageW(
                    &mut msg,
                    None,
                    0,
                    0,
                    super::WindowsAndMessaging::PM_REMOVE,
                )
                .as_bool()
                {
                    super::WindowsAndMessaging::DispatchMessageW(&msg);
                }
            }
            assert_eq!(reply.unwrap(), Err(windows::Win32::Foundation::E_NOTIMPL));
            worker.join().unwrap();
            drop(probe);
            CoUninitialize();
        })
        .join()
        .unwrap();
    }
}
