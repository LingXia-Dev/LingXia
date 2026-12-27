//! Standalone Windows desktop window for the Runner Inspector.
//!
//! Runs the shared GPU Inspector UI (`crate::inspector::MODULE`) in an
//! independent resizable `WS_OVERLAPPEDWINDOW` on a dedicated Win32 UI thread.
//! Isolates the window from simulated mobile device dimensions/DPI, persists
//! geometry across close/reopen, and suppresses self-referential console logs.

use crate::inspector::{InspectorSession, InspectorSurface};
use lingxia_view_windows::lingxia_view::WebViewCommand;
use lingxia_view_windows::lingxia_view::platform::HostChrome;
use lingxia_view_windows::lingxia_view::scene::webview::WebViewMount;
use lingxia_view_windows::lingxia_view::session::host::Failure;
use lingxia_view_windows::lingxia_view::session::lifecycle::ConnectionTicket;
use lingxia_view_windows::lingxia_view::session::logic::{ToLogic, ToView};
use lingxia_view_windows::lingxia_view::session::state::{StateSignal, StateWrite};
use lingxia_view_windows::{Dispatcher, Page, Pull, Scheme, Shell};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use windows::Win32::Foundation::{
    GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowRect,
    IDC_ARROW, IsIconic, IsWindow, IsZoomed, LoadCursorW, MINMAXINFO, RegisterClassW, SW_RESTORE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_GETMINMAXINFO, WM_MOVE, WM_SETFOCUS,
    WM_SIZE, WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use windows::core::w;

const WORKER: &str = crate::inspector::INSPECTOR_APPID;
// Logical sizes; the process is per-monitor DPI aware, so windows take them times the scale.
const INITIAL_WIDTH: i32 = 1040;
const INITIAL_HEIGHT: i32 = 680;
const MIN_WIDTH: i32 = 720;
const MIN_HEIGHT: i32 = 440;

static NEXT_TOKEN: AtomicI64 = AtomicI64::new(-1_000_000);
static OPENING: AtomicBool = AtomicBool::new(false);
static ACTIVE_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_WINDOW_RECT: Mutex<Option<RECT>> = Mutex::new(None);
static ACTIVE_DISPATCHER: LazyLock<Mutex<Option<Dispatcher>>> = LazyLock::new(Default::default);
/// The open window's page token and session.
type ActiveSession = Option<(i64, Arc<InspectorSession>)>;
static ACTIVE_SESSION: Mutex<ActiveSession> = Mutex::new(None);

thread_local! {
    static LIVE_PAGE: RefCell<Option<Rc<Page>>> = const { RefCell::new(None) };
    /// Set while this thread's window owns the `ACTIVE_*` statics.
    static LIVE: Cell<bool> = const { Cell::new(false) };
}

fn set_clipboard_text(text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| e.to_string())?;
            let global = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
            let target = GlobalLock(global).cast::<u16>();
            if target.is_null() {
                let _ = GlobalFree(Some(global));
                return Err("lock clipboard memory".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
            let _ = GlobalUnlock(global);
            if let Err(err) = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(global.0))) {
                let _ = GlobalFree(Some(HGLOBAL(global.0)));
                return Err(err.to_string());
            }
            Ok(())
        })();
        let _ = CloseClipboard();
    }
}

struct WinInspectorSurface {
    dispatcher: Dispatcher,
}

impl InspectorSurface for WinInspectorSurface {
    fn write_state(&self, write: StateWrite) {
        self.dispatcher.post(Box::new(move || {
            LIVE_PAGE.with(|slot| {
                if let Some(page) = slot.borrow().as_ref() {
                    page.host().write_state(ConnectionTicket::new(1), write);
                }
            });
        }));
    }

    fn send(&self, message: ToView) {
        self.dispatcher.post(Box::new(move || {
            LIVE_PAGE.with(|slot| {
                if let Some(page) = slot.borrow().as_ref() {
                    page.host().deliver(ConnectionTicket::new(1), message);
                }
            });
        }));
    }
}

struct InspectorShell;

impl Shell for InspectorShell {
    // One connection for the window's life, and nothing waits for its first frame.
    fn presented(&self, _: i64, _: u64) -> bool {
        true
    }
    fn logic(&self, token: i64, _: u64, messages: Vec<ToLogic>) {
        let session = ACTIVE_SESSION
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .filter(|(t, _)| *t == token)
            .map(|(_, s)| Arc::clone(s));
        if let Some(session) = session {
            session.handle_messages(messages);
        }
    }
    fn state(&self, _: i64, _: u64, _: StateSignal) {}
    fn console(&self, _: i64, _: log::Level, _: &str) {
        // Suppress Inspector's own View console output so it never pollutes the user's Console tab.
    }
    fn restart(&self, _: i64, _: u64) -> bool {
        false
    }
    fn recovery(&self, token: i64, failure: Option<&Failure>) {
        if let Some(failure) = failure {
            log::warn!(
                target: "lingxia::inspector",
                "runner inspector {token} failed: {}",
                failure.error
            );
        }
    }
    fn text(&self, key: &str, fallback: &str) -> String {
        lingxia_platform::i18n::text(key, fallback)
    }
    fn host_chrome(&self, _: i64, _: &HostChrome) {}
    fn top_layer(&self, _: i64, _: bool) {}
    fn load_image(
        &self,
        _: i64,
        source: String,
        done: Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>,
    ) -> Box<dyn Send> {
        done(crate::inspector::load_inspector_image(&source));
        Box::new(())
    }
    fn video_url(&self, _: i64, _: &str) -> Result<String, String> {
        Err("inspector has no video".into())
    }
    fn sync_webviews(&self, _: i64, _: &[WebViewMount]) {}
    fn picture_webviews(&self, _: i64, _: &[String], _: f32) {}
    fn exit_webview_fullscreen(&self, _: i64, _: &str) {}
    // The Inspector's one page mounts no `<webview>`, so none of its commands arrive.
    fn command_webview(&self, _: i64, _: &str, _: WebViewCommand) {}
    fn clear_webviews(&self, _: i64) {}
    fn can_pull_refresh(&self, _: i64) -> bool {
        false
    }
    fn pull_refresh(&self, _: i64, _: Pull) {}
}

/// Open the standalone LingXia Inspector window, or focus it if already open.
pub(crate) fn open() -> Result<(), String> {
    crate::inspector::start();
    crate::inspector::set_clipboard_writer(Arc::new(set_clipboard_text));

    let existing = ACTIVE_HWND.load(Ordering::Acquire);
    if existing != 0 {
        let hwnd = HWND(existing as *mut core::ffi::c_void);
        if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            let dispatcher = *ACTIVE_DISPATCHER.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(dispatcher) = dispatcher {
                dispatcher.post(Box::new(move || {
                    let hwnd = HWND(existing as *mut core::ffi::c_void);
                    unsafe {
                        let cmd = if IsIconic(hwnd).as_bool() {
                            SW_RESTORE
                        } else {
                            SW_SHOW
                        };
                        let _ = ShowWindow(hwnd, cmd);
                        let _ = SetForegroundWindow(hwnd);
                    }
                    LIVE_PAGE.with(|slot| {
                        if let Some(page) = slot.borrow().as_ref() {
                            page.focus();
                        }
                    });
                }));
            } else {
                unsafe {
                    let _ = SetForegroundWindow(hwnd);
                }
            }
            return Ok(());
        }
        ACTIVE_HWND
            .compare_exchange(existing, 0, Ordering::AcqRel, Ordering::Acquire)
            .ok();
    }

    if OPENING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(());
    }

    std::thread::Builder::new()
        .name("lx-inspector-win".into())
        .spawn(run_window_thread)
        .map(|_| ())
        .map_err(|err| {
            OPENING.store(false, Ordering::Release);
            format!("spawn inspector thread: {err}")
        })
}

/// A logical length in `hwnd`'s physical pixels.
fn px(hwnd: HWND, value: i32) -> i32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    (i64::from(value) * i64::from(dpi) / 96) as i32
}

fn place(hwnd: HWND, rect: RECT) {
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

/// Where the window was last (`saved`), or the initial size on the monitor it opened on, inside
/// its work area.
fn place_initially(hwnd: HWND, saved: Option<RECT>) {
    if let Some(rect) = saved {
        place(hwnd, rect);
        return;
    }
    let mut rect = RECT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetWindowRect(hwnd, &mut rect);
        if !GetMonitorInfoW(
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        )
        .as_bool()
        {
            return;
        }
    }
    let work = monitor.rcWork;
    let width = px(hwnd, INITIAL_WIDTH).min(work.right - work.left);
    let height = px(hwnd, INITIAL_HEIGHT).min(work.bottom - work.top);
    let left = rect.left.clamp(work.left, work.right - width);
    let top = rect.top.clamp(work.top, work.bottom - height);
    place(
        hwnd,
        RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        },
    );
}

fn save_normal_window_rect(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() {
            return;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok()
            && (rect.right - rect.left) >= px(hwnd, MIN_WIDTH)
            && (rect.bottom - rect.top) >= px(hwnd, MIN_HEIGHT)
        {
            *LAST_WINDOW_RECT.lock().unwrap_or_else(|p| p.into_inner()) = Some(rect);
        }
    }
}

fn run_window_thread() {
    let Ok(dispatcher) = Dispatcher::current() else {
        OPENING.store(false, Ordering::Release);
        log::warn!(
            target: "lingxia::inspector",
            "runner inspector: failed to create Win32 dispatcher"
        );
        return;
    };

    let class_name = w!("LingXiaRunnerInspectorWindow");
    let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    // Read first: the window's own move and size messages overwrite it.
    let saved = *LAST_WINDOW_RECT.lock().unwrap_or_else(|p| p.into_inner());
    let hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("LingXia Inspector"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            INITIAL_WIDTH,
            INITIAL_HEIGHT,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    } {
        Ok(hwnd) => hwnd,
        Err(err) => {
            OPENING.store(false, Ordering::Release);
            log::warn!(
                target: "lingxia::inspector",
                "runner inspector: CreateWindowExW failed: {err}"
            );
            return;
        }
    };

    place_initially(hwnd, saved);

    LIVE.set(true);
    *ACTIVE_DISPATCHER.lock().unwrap_or_else(|p| p.into_inner()) = Some(dispatcher);
    ACTIVE_HWND.store(hwnd.0 as isize, Ordering::Release);
    OPENING.store(false, Ordering::Release);

    let token = NEXT_TOKEN.fetch_sub(1, Ordering::Relaxed);
    let surface: Arc<dyn InspectorSurface> = Arc::new(WinInspectorSurface { dispatcher });
    let session = crate::inspector::attach_session(surface);
    *ACTIVE_SESSION.lock().unwrap_or_else(|p| p.into_inner()) = Some((token, session));

    match Page::new(
        token,
        Arc::new(InspectorShell),
        WORKER,
        true,
        hwnd.0 as isize,
        Scheme::Auto,
    ) {
        Ok(page) => {
            page.set_ignores_simulation(true);
            let mut rect = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rect);
            }
            page.set_bounds(
                0,
                0,
                (rect.right - rect.left).max(1),
                (rect.bottom - rect.top).max(1),
                [0; 4],
            );
            page.set_visible(true);
            page.host().load(crate::inspector::MODULE.to_owned());
            page.host().connect(ConnectionTicket::new(1));
            LIVE_PAGE.with(|slot| *slot.borrow_mut() = Some(Rc::clone(&page)));

            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            page.parent_position_changed();
            page.focus();
            save_normal_window_rect(hwnd);
            // `LIVE_PAGE` holds the only reference, so closing drops the page.
            drop(page);
            lingxia_view_windows::run_message_loop();
        }
        Err(err) => {
            log::warn!(
                target: "lingxia::inspector",
                "runner inspector: Page::new failed: {err}"
            );
            cleanup_inspector();
        }
    }
}

fn cleanup_inspector() {
    // Runs on close and again on destroy: by then another thread may have opened the next window.
    if !LIVE.replace(false) {
        return;
    }
    // Dropped outside the borrow: tearing the page down can send this window messages.
    let page = LIVE_PAGE.with(|slot| slot.borrow_mut().take());
    drop(page);
    if let Some((_, session)) = ACTIVE_SESSION
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
    {
        session.close();
    }
    *ACTIVE_DISPATCHER.lock().unwrap_or_else(|p| p.into_inner()) = None;
    ACTIVE_HWND.store(0, Ordering::Release);
    OPENING.store(false, Ordering::Release);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            let info = lparam.0 as *mut MINMAXINFO;
            if !info.is_null() {
                unsafe {
                    (*info).ptMinTrackSize.x = px(hwnd, MIN_WIDTH);
                    (*info).ptMinTrackSize.y = px(hwnd, MIN_HEIGHT);
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // The suggested rect keeps the logical size on the new monitor.
            let suggested = lparam.0 as *const RECT;
            if !suggested.is_null() {
                place(hwnd, unsafe { *suggested });
            }
            LRESULT(0)
        }
        WM_MOVE => {
            save_normal_window_rect(hwnd);
            LIVE_PAGE.with(|slot| {
                if let Some(page) = slot.borrow().as_ref() {
                    page.parent_position_changed();
                }
            });
            LRESULT(0)
        }
        WM_SIZE => {
            let width = (lparam.0 & 0xFFFF) as u16 as i32;
            let height = ((lparam.0 >> 16) & 0xFFFF) as u16 as i32;
            save_normal_window_rect(hwnd);
            if width > 0 && height > 0 {
                LIVE_PAGE.with(|slot| {
                    if let Some(page) = slot.borrow().as_ref() {
                        lingxia_view_windows::sync_composition_size(
                            page.hwnd(),
                            width as u32,
                            height as u32,
                        );
                        page.set_bounds(0, 0, width, height, [0; 4]);
                    }
                });
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            LIVE_PAGE.with(|slot| {
                if let Some(page) = slot.borrow().as_ref() {
                    page.focus();
                }
            });
            LRESULT(0)
        }
        WM_CLOSE => {
            // Drop `LIVE_PAGE` before destroying the parent HWND so `Page::drop` tears down
            // its child window cleanly without triggering `Page::window_destroyed` warnings.
            save_normal_window_rect(hwnd);
            cleanup_inspector();
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            cleanup_inspector();
            lingxia_view_windows::quit_message_loop();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
