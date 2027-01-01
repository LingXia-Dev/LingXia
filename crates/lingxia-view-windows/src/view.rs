//! The page's content window: Win32 input becomes host calls, CPU frames paint through GDI.
//! The window procedure finds its page through this thread's registry.
use crate::Page;
use crate::adapter::CpuFrame;
use lingxia_view::interaction::view::{
    HeldKey, Key, Modifiers, NOTCH, Pointer, PointerButton, PointerKind, PointerPhase, WHEEL_IDLE,
    Wheel, WheelPhase,
};
use lingxia_view::platform::Clock;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, HDC,
    InvalidateRect, PAINTSTRUCT, SRCCOPY, ScreenToClient, SetDIBitsToDevice, StretchDIBits,
    UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::Ime::{
    GCS_COMPSTR, GCS_RESULTSTR, IME_COMPOSITION_STRING, ISC_SHOWUICOMPOSITIONWINDOW,
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, MAPVK_VK_TO_CHAR, MapVirtualKeyW, ReleaseCapture, SetCapture, SetFocus,
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU,
    VK_PROCESSKEY, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::Input::Pointer::{
    GetPointerInfoHistory, GetPointerPenInfo, GetPointerPenInfoHistory, GetPointerType,
    POINTER_INFO, POINTER_PEN_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DLGC_WANTALLKEYS, DefWindowProcW, GetClassNameW, GetClientRect,
    GetMessageTime, GetSystemMetrics, HTCLIENT, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM,
    IDC_SIZEALL, IDC_SIZENS, IDC_SIZEWE, IsWindowVisible, LoadCursorW, PT_PEN, PT_TOUCH,
    RegisterClassW, RegisterWindowMessageW, SM_CXDRAG, SetCursor, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CAPTURECHANGED, WM_CHAR, WM_DESTROY, WM_DPICHANGED_AFTERPARENT, WM_ENTERMENULOOP,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_GETOBJECT, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION,
    WM_IME_SETCONTEXT, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_POINTERCAPTURECHANGED,
    WM_POINTERDOWN, WM_POINTERUP, WM_POINTERUPDATE, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR,
    WM_SETFOCUS, WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSW, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_POPUP, WS_VISIBLE,
};
use windows::core::w;

const WM_MOUSELEAVE: u32 = 0x02A3;

/// A page cursor as a small code for the window procedure; 0 for none.
pub(crate) fn cursor_code(cursor: Option<lingxia_view::interaction::cursor::Cursor>) -> u8 {
    use lingxia_view::interaction::cursor::Cursor;
    match cursor {
        None => 0,
        Some(Cursor::Default) => 1,
        Some(Cursor::Pointer) => 2,
        Some(Cursor::Text) => 3,
        Some(Cursor::Grab) => 4,
        Some(Cursor::Grabbing) => 5,
        Some(Cursor::Crosshair) => 6,
        Some(Cursor::ColResize) => 7,
        Some(Cursor::RowResize) => 8,
    }
}

/// Show a [`cursor_code`]'s cursor: the system's, or a drawn hand for the grab cursors.
pub(crate) fn show_cursor(code: u8) {
    if matches!(code, 4 | 5) && crate::cursors::show_hand(code == 5) {
        return;
    }
    let id = match code {
        2 => IDC_HAND,
        3 => IDC_IBEAM,
        // Without a drawn hand, the move arrows; never the link hand.
        4 | 5 => IDC_SIZEALL,
        6 => IDC_CROSS,
        7 => IDC_SIZEWE,
        8 => IDC_SIZENS,
        _ => IDC_ARROW,
    };
    // SAFETY: a shared system cursor, set on the UI thread.
    unsafe {
        SetCursor(LoadCursorW(None, id).ok());
    }
}
/// A character travels to the core's key path as this plus its code point.
const CHAR_BASE: i64 = 0x1_0000;
const WM_APPCOMMAND_MESSAGE: u32 = 0x0319;
/// A `WM_APPCOMMAND` this soon after the same one is a held button's repeat.
const APP_COMMAND_REPEAT: std::time::Duration = std::time::Duration::from_millis(200);

thread_local! {
    static LAST_APP_COMMAND: std::cell::Cell<Option<(u32, std::time::Instant)>> =
        const { std::cell::Cell::new(None) };
}

/// Per-window input state, on the window's thread.
#[derive(Default)]
pub(crate) struct InputState {
    pub(crate) pressed: Option<PointerButton>,
    /// Automation posted the held press; physical capture changes must not cancel it.
    synthetic_press: bool,
    /// The press was the second of a double click.
    double: bool,
    /// `WM_MOUSELEAVE` is armed.
    tracking: bool,
    /// A `WM_KEYDOWN` the page took: its `WM_CHAR` is not a second key.
    swallow_char: bool,
    // A translated Space may arrive after key-up, even after a modifier changed.
    swallow_space: bool,
    /// The page took an Alt chord while Alt was down: its release opens no window menu.
    alt_chord: bool,
    /// Every finger and pen down on the page, by pointer id; the core arbitrates between them.
    fingers: HashMap<u64, Finger>,
    pub(crate) web: crate::web_input::WebInput,
    pub(crate) pull: crate::pull::PullState,
    /// When the open precision-touchpad swipe last scrolled.
    swipe: Option<std::time::Instant>,
}

impl InputState {
    fn take_character(&mut self, unit: u16) -> bool {
        if unit == VK_SPACE.0 && std::mem::take(&mut self.swallow_space) {
            return true;
        }
        std::mem::take(&mut self.swallow_char)
    }

    /// The held press of automation, which may never release it and no capture loss ends: any new
    /// press ends it.
    fn yielded(&mut self) -> Option<PointerButton> {
        let held = self.pressed.filter(|_| self.synthetic_press)?;
        self.release(held);
        Some(held)
    }

    /// Whether the other button is held. One that goes down again was let go unheard, and the
    /// core ends its old press.
    fn excludes(&self, button: PointerButton) -> bool {
        self.pressed.is_some_and(|held| held != button)
    }

    fn release(&mut self, button: PointerButton) -> Option<(bool, bool)> {
        if self.pressed != Some(button) {
            return None;
        }
        self.pressed = None;
        Some((
            std::mem::take(&mut self.synthetic_press),
            std::mem::take(&mut self.double),
        ))
    }

    fn lost_capture(&mut self) -> Option<PointerButton> {
        if self.synthetic_press {
            return None;
        }
        self.double = false;
        self.pressed.take()
    }
}

struct Finger {
    velocity: crate::touch::Velocity,
    kind: PointerKind,
    at: (f32, f32),
}

/// Real pointer ids are 16-bit; automation's fingers and the mouse sit above them.
const SYNTHETIC_FINGERS: u64 = 1 << 32;
const MOUSE_POINTER: u64 = 1 << 33;

/// `wParam` key-state bits of the wheel messages.
const MK_SHIFT: usize = 0x0004;
const MK_CONTROL: usize = 0x0008;
/// `POINTER_PEN_INFO.penMask`: the pressure field is valid.
const PEN_MASK_PRESSURE: u32 = 0x0001;

/// The registered message automation posts to inject touch (the platform crate registers
/// the same name): `wparam` packs the phase (0 down, 1 move, 2 up, 3 cancel) in its low byte
/// and the finger id above it, `lparam` the client point packed as for mouse messages.
fn touch_message() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    // SAFETY: a constant name.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("LingXiaViewTouch")) })
}

/// The high word of `wparam` on automation's posted mouse messages (`lingxia-webview`'s
/// `SYNTHETIC_MOUSE_WPARAM_MARKER`).
pub(crate) const SYNTHETIC_MOUSE: usize = 0x4c58_0000;

/// Automation's precision-touchpad scroll: `wparam` packs the fingers' travel as two `i16`
/// window pixels (bits 0 and 16), which the content follows, the phase at bit 32 and the
/// core's modifier bits at bit 40.
fn scroll_message() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    // SAFETY: a constant name.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("LingXiaViewScroll")) })
}

thread_local! {
    static PAGES: RefCell<HashMap<isize, Weak<Page>>> = RefCell::new(HashMap::new());
}

pub(crate) fn register(hwnd: isize, page: &Rc<Page>) {
    PAGES.with(|pages| pages.borrow_mut().insert(hwnd, Rc::downgrade(page)));
}

pub(crate) fn unregister(hwnd: isize) {
    PAGES.with(|pages| pages.borrow_mut().remove(&hwnd));
}

/// The page window is going: what is kept for it goes too, as a later window can get its handle.
pub(crate) fn release_window(hwnd: HWND) {
    let page = hwnd.0 as isize;
    crate::scheme_fade::close(page);
    crate::recovery::forget(page);
    crate::composition::forget(page);
    crate::cut_out::release(page);
    crate::layered::release(page);
    crate::uia::window_destroyed(hwnd);
    crate::file_drop::revoke(hwnd);
}

pub(crate) fn page_for(hwnd: isize) -> Option<Rc<Page>> {
    PAGES.with(|pages| pages.borrow().get(&hwnd)?.upgrade())
}

/// [`page_for`] in a call from Windows, which may come as this thread ends.
pub(crate) fn page_in_callback(hwnd: isize, callback: &'static str) -> Option<Rc<Page>> {
    crate::in_callback(&PAGES, callback, |pages| {
        pages.borrow().get(&hwnd)?.upgrade()
    })
    .flatten()
}

/// Whether `hwnd` is a GPU page window, on any thread.
pub(crate) fn is_page_window(hwnd: isize) -> bool {
    let mut class = [0u16; 32];
    // SAFETY: a stack buffer for a window that may be gone.
    let length = unsafe { GetClassNameW(HWND(hwnd as *mut _), &mut class) } as usize;
    String::from_utf16_lossy(&class[..length]) == "LingXiaGpuPage"
}

fn page_of(hwnd: HWND) -> Option<Rc<Page>> {
    page_in_callback(hwnd.0 as isize, "page window")
}

/// A visible child of `parent` on this thread.
pub(crate) fn create(parent: isize) -> Result<isize, String> {
    make(
        parent,
        WINDOW_EX_STYLE(0),
        WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
    )
}

/// A page window as a hidden top-level popup owned by `owner`, for a window overlay.
pub(crate) fn create_popup(owner: isize, ex_style: WINDOW_EX_STYLE) -> Result<isize, String> {
    make(owner, ex_style, WS_POPUP | WS_CLIPCHILDREN)
}

fn make(parent: isize, ex_style: WINDOW_EX_STYLE, style: WINDOW_STYLE) -> Result<isize, String> {
    crate::touchpad::listen();
    let class = w!("LingXiaGpuPage");
    // SAFETY: plain Win32 calls; a repeat class registration fails harmlessly.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        RegisterClassW(&WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        });
        CreateWindowExW(
            ex_style,
            class,
            None,
            style,
            0,
            0,
            0,
            0,
            Some(HWND(parent as *mut _)),
            None,
            Some(instance.into()),
            None,
        )
        .map(|hwnd| hwnd.0 as isize)
        .map_err(|e| format!("GPU page window: {e}"))
    }
}

/// Whether the window and every window around it show.
pub(crate) fn on_screen(hwnd: isize) -> bool {
    // SAFETY: only looks; a window that is gone shows nowhere.
    hwnd != 0 && unsafe { IsWindowVisible(HWND(hwnd as *mut _)) }.as_bool()
}

/// Paint the newest CPU frame, or `[x0, y0, x1, y1]` of it, now; false when the window cannot
/// show it. A hidden window paints it whole as it shows, and `kept` is the answer for that.
pub(crate) fn repaint(hwnd: isize, area: Option<[u32; 4]>, kept: bool) -> bool {
    if hwnd == 0 {
        return false;
    }
    let hwnd = HWND(hwnd as *mut _);
    let area = area.map(|area| {
        let [left, top, right, bottom] = area.map(|v| v as i32);
        RECT {
            left,
            top,
            right,
            bottom,
        }
    });
    let area = area.as_ref().map(std::ptr::from_ref);
    // SAFETY: a window of this thread; `area` outlives the call.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return kept;
        }
        let _ = InvalidateRect(Some(hwnd), area, false);
        UpdateWindow(hwnd).as_bool()
    }
}

/// Client size in device pixels.
pub(crate) fn client_size(hwnd: isize) -> (u32, u32) {
    let mut rect = RECT::default();
    // SAFETY: an out-parameter on the stack.
    let _ = unsafe { GetClientRect(HWND(hwnd as *mut _), &mut rect) };
    (
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    )
}

fn point(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xffff) as u16 as i16;
    let y = ((lparam.0 >> 16) & 0xffff) as u16 as i16;
    (f32::from(x), f32::from(y))
}

/// A message's client position in the page's pixels.
fn at(page: &Page, lparam: LPARAM) -> (f32, f32) {
    page.page_pixels(point(lparam))
}

/// Set in `lParam` (a reserved bit) by automation's injected keys, which never reach
/// `GetKeyState`: the modifiers among them are tracked here instead.
const AUTOMATION_KEY: isize = 1 << 28;

thread_local! {
    /// Modifiers automation holds down on this thread, as `modifier_bit`s.
    static AUTOMATION_MODIFIERS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

fn modifier_bit(key: VIRTUAL_KEY) -> u8 {
    match key {
        VK_SHIFT => 1,
        VK_CONTROL => 2,
        VK_MENU => 4,
        _ => 0,
    }
}

fn held(key: VIRTUAL_KEY) -> bool {
    AUTOMATION_MODIFIERS.with(|held| held.get() & modifier_bit(key) != 0)
        // SAFETY: reads this thread's key state.
        || unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

fn held_keys() -> crate::keys::Held {
    crate::keys::Held {
        shift: held(VK_SHIFT),
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
    }
}

/// The key's unshifted character in the active layout; `None` for a dead or non-character key.
fn layout_char(vk: u16) -> Option<char> {
    // SAFETY: a pure keyboard-layout lookup.
    let mapped = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_CHAR) };
    // The high bit marks a dead key.
    (mapped & 0x8000_0000 == 0)
        .then(|| char::from_u32(mapped))
        .flatten()
        .filter(|c| !c.is_control())
}

/// How long ago the message being handled was posted, in microseconds.
fn input_age() -> u64 {
    // SAFETY: both read the tick count of this thread's queue.
    let (now, sent) = unsafe {
        (
            windows::Win32::System::SystemInformation::GetTickCount(),
            GetMessageTime() as u32,
        )
    };
    u64::from(now.wrapping_sub(sent).min(10_000)) * 1000
}

/// The message being handled's tick (`GetTickCount` milliseconds).
fn message_tick() -> u32 {
    // SAFETY: reads this thread's queue.
    unsafe { GetMessageTime() as u32 }
}

/// A `GetTickCount` time on the adapter's clock, the base `Pointer::time` uses.
fn tick_time(page: &Page, tick: u32) -> Option<Duration> {
    // SAFETY: no arguments.
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
    let age = Duration::from_millis(u64::from(now.wrapping_sub(tick).min(10_000)));
    page.host().adapter().now().checked_sub(age)
}

/// Most samples of one pointer update read back; the rest were coalesced long ago.
const HISTORY: usize = 16;

/// The samples a `WM_POINTERUPDATE` coalesced, oldest first and ending with its own: the screen
/// point, the tick and a pen's pressure. Empty when the system keeps none.
fn history(id: u32, pen: bool) -> Vec<(POINT, u32, Option<f32>)> {
    // Entry 0 is this message's sample; its `historyCount` says how many were coalesced into
    // it, so older entries already delivered are not sent twice.
    let mut count = HISTORY as u32;
    let mut samples: Vec<(POINT, u32, Option<f32>)> = if pen {
        let mut infos = vec![POINTER_PEN_INFO::default(); HISTORY];
        // SAFETY: a buffer of `count` entries; the call lowers `count` to those it filled.
        if unsafe { GetPointerPenInfoHistory(id, &mut count, Some(infos.as_mut_ptr())) }.is_err() {
            return Vec::new();
        }
        let fresh = infos
            .first()
            .map_or(1, |info| info.pointerInfo.historyCount);
        infos.truncate(count.min(fresh) as usize);
        infos
            .iter()
            .map(|info| {
                let base = &info.pointerInfo;
                (base.ptPixelLocation, base.dwTime, pressure(info))
            })
            .collect()
    } else {
        let mut infos = vec![POINTER_INFO::default(); HISTORY];
        // SAFETY: as above.
        if unsafe { GetPointerInfoHistory(id, &mut count, Some(infos.as_mut_ptr())) }.is_err() {
            return Vec::new();
        }
        let fresh = infos.first().map_or(1, |info| info.historyCount);
        infos.truncate(count.min(fresh) as usize);
        infos
            .iter()
            .map(|info| (info.ptPixelLocation, info.dwTime, None))
            .collect()
    };
    // The system lists the newest first.
    samples.reverse();
    samples
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(page) = page_of(hwnd) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match handle(&page, hwnd, msg, wparam, lparam) {
        Some(result) => result,
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn handle(
    page: &Rc<Page>,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    let host = page.host();
    if msg == touch_message() && msg != 0 {
        let phase = match wparam.0 & 0xff {
            0 => PointerPhase::Down,
            1 => PointerPhase::Move,
            2 => PointerPhase::Up,
            _ => PointerPhase::Cancel,
        };
        let id = SYNTHETIC_FINGERS | u64::from((wparam.0 >> 8) as u32);
        touch(
            page,
            hwnd,
            id,
            (PointerKind::Touch, None),
            phase,
            at(page, lparam),
            message_tick(),
        );
        return Some(LRESULT(0));
    }
    if msg == scroll_message() && msg != 0 {
        let host = page.host();
        if host.input_blocked() {
            return Some(LRESULT(0));
        }
        let pixels = page.scale() / page.shown_scale();
        let delta = |shift: usize| f32::from(((wparam.0 >> shift) & 0xffff) as u16 as i16) * pixels;
        let (phase, pull) = match (wparam.0 >> 32) & 0xff {
            0 => (WheelPhase::Began, crate::pull::Phase::Began),
            1 => (WheelPhase::Changed, crate::pull::Phase::Changed),
            2 => (WheelPhase::Ended, crate::pull::Phase::Ended),
            _ => (WheelPhase::Momentum, crate::pull::Phase::Momentum),
        };
        let modifiers = Modifiers::from_bits(((wparam.0 >> 40) & 0xff) as u8);
        let (x, y) = at(page, lparam);
        host.input_age(input_age());
        let down = f32::from(((wparam.0 >> 16) & 0xffff) as u16 as i16) / page.shown_scale();
        // Ctrl + scroll is a zoom: it never pulls.
        let pulled = !modifiers.ctrl && crate::pull::scroll(page, pull, [x, y], down);
        // The pull keeps the movement; the page still sees the gesture begin.
        if pulled && phase != WheelPhase::Began {
            return Some(LRESULT(0));
        }
        let moved = |v: f32| if pulled { 0.0 } else { v };
        host.wheel(Wheel {
            x,
            y,
            dx: moved(delta(0)),
            dy: moved(delta(16)),
            precise: true,
            phase,
            modifiers,
            touchpad_pinch: false,
        });
        return Some(LRESULT(0));
    }
    if msg == crate::uia::CALL {
        return Some(crate::uia::call(lparam));
    }
    if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP)
        && lparam.0 & AUTOMATION_KEY != 0
    {
        let bit = modifier_bit(VIRTUAL_KEY(wparam.0 as u16));
        let down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
        AUTOMATION_MODIFIERS.with(|held| {
            held.set(if down {
                held.get() | bit
            } else {
                held.get() & !bit
            })
        });
    }
    if !host.input_blocked() && crate::web_input::route(page, hwnd, msg, wparam, lparam) {
        return Some(LRESULT(0));
    }
    if matches!(msg, WM_KEYUP | WM_SYSKEYUP) {
        let vk = wparam.0 as u16;
        if host.adapter().ime.key_up(vk) {
            host.held_key(HeldKey::SpaceUp);
        }
    }
    match msg {
        WM_GETOBJECT => crate::uia::get_object(hwnd, wparam, lparam),
        WM_TIMER if wparam.0 == crate::pull::TIMER_ID => {
            crate::pull::wheel_idle(page, hwnd);
            Some(LRESULT(0))
        }
        WM_POINTERCAPTURECHANGED => {
            // The system took the gesture: every real finger ends, not just this one.
            cancel_fingers(page, |id| id < SYNTHETIC_FINGERS);
            None
        }
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => {
            let id = (wparam.0 & 0xffff) as u32;
            let mut kind = Default::default();
            // SAFETY: an out-parameter for this message's pointer.
            if unsafe { GetPointerType(id, &mut kind) }.is_err() {
                return None;
            }
            let kind = if kind == PT_TOUCH {
                (PointerKind::Touch, None)
            } else if kind == PT_PEN {
                (PointerKind::Pen, pen_pressure(id))
            } else {
                // Mouse and touchpad pointers come back as mouse messages.
                return None;
            };
            let phase = match msg {
                WM_POINTERDOWN => PointerPhase::Down,
                WM_POINTERUPDATE => PointerPhase::Move,
                _ => PointerPhase::Up,
            };
            let mut samples = if phase == PointerPhase::Move {
                history(id, kind.0 == PointerKind::Pen)
            } else {
                Vec::new()
            };
            if samples.is_empty() {
                let at = POINT {
                    x: i32::from((lparam.0 & 0xffff) as u16 as i16),
                    y: i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16),
                };
                samples.push((at, message_tick(), kind.1));
            }
            // Each coalesced sample is a move of its own, so ink and velocity see every one.
            for (mut at, tick, pressure) in samples {
                // SAFETY: converts in place for this thread's window.
                let _ = unsafe { ScreenToClient(hwnd, &mut at) };
                touch(
                    page,
                    hwnd,
                    u64::from(id),
                    (kind.0, pressure),
                    phase,
                    page.page_pixels((at.x as f32, at.y as f32)),
                    tick,
                );
            }
            // Handled pointer messages are not promoted to mouse messages.
            Some(LRESULT(0))
        }
        WM_SIZE | WM_DPICHANGED_AFTERPARENT => {
            page.report();
            crate::recovery::layout(hwnd.0 as isize);
            // Synchronously fill any newly exposed resize strip in the HWND's GDI
            // bitmap so DWM never composites an unpainted 0x00000000 hole showing
            // underlying desktop/apps while the async GPU render thread catches up.
            let _ = unsafe { UpdateWindow(hwnd) };
            None
        }
        // A host that destroys the window holding the page destroys the page's window too.
        WM_DESTROY => {
            release_window(hwnd);
            page.window_destroyed();
            None
        }
        // Over this window itself (not an embedded web view's), the page's cursor holds.
        WM_SETCURSOR if wparam.0 == hwnd.0 as usize && (lparam.0 & 0xffff) as u32 == HTCLIENT => {
            let code = host
                .adapter()
                .cursor
                .load(std::sync::atomic::Ordering::Relaxed);
            (code != 0).then(|| {
                show_cursor(code);
                LRESULT(1)
            })
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_PAINT => {
            paint(page, hwnd);
            Some(LRESULT(0))
        }
        WM_GETDLGCODE => {
            let ime = &host.adapter().ime;
            let mut code = DLGC_WANTALLKEYS;
            if !host.input_blocked() && (ime.connected() || ime.waits()) {
                code |= windows::Win32::UI::WindowsAndMessaging::DLGC_WANTCHARS;
            }
            Some(LRESULT(code as isize))
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => {
            let button = if matches!(msg, WM_MBUTTONDOWN | WM_MBUTTONDBLCLK) {
                PointerButton::Middle
            } else {
                PointerButton::Primary
            };
            if host.input_blocked() {
                return None;
            }
            end_synthetic(page, lparam);
            if page.input.borrow().excludes(button) {
                return None;
            }
            if button == PointerButton::Primary {
                // SAFETY: this thread's window. A middle press must leave focus alone.
                let _ = unsafe { SetFocus(Some(hwnd)) };
            } else if !pointer(page, button, PointerPhase::Down, lparam) {
                // The core ended a middle press that was still down here.
                let old = page.input.borrow_mut().release(button);
                if matches!(old, Some((false, _))) {
                    // SAFETY: as at the release that never came.
                    let _ = unsafe { ReleaseCapture() };
                }
                return None;
            }
            let synthetic = wparam.0 & 0xffff_0000 == SYNTHETIC_MOUSE;
            // SAFETY: windows of this thread.
            unsafe {
                if !synthetic {
                    SetCapture(hwnd);
                }
            }
            {
                let mut input = page.input.borrow_mut();
                input.pressed = Some(button);
                input.synthetic_press = synthetic;
                input.double = msg == WM_LBUTTONDBLCLK;
            }
            if button == PointerButton::Primary {
                pointer(page, button, PointerPhase::Down, lparam);
            }
            Some(LRESULT(0))
        }
        WM_MOUSEMOVE => {
            let (x, y) = at(page, lparam);
            // Automation's posted moves: tracking follows the physical cursor, which is
            // elsewhere, and would leave at once.
            let synthetic = wparam.0 & 0xffff_0000 == SYNTHETIC_MOUSE;
            let tracking =
                synthetic || std::mem::replace(&mut page.input.borrow_mut().tracking, true);
            if !tracking {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: a sized struct for a window of this thread.
                let _ = unsafe { TrackMouseEvent(&mut track) };
            }
            host.hover(Some([x, y]));
            let button = page.input.borrow().pressed;
            if let Some(button) = button {
                pointer(page, button, PointerPhase::Move, lparam);
            }
            Some(LRESULT(0))
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            let button = if msg == WM_MBUTTONUP {
                PointerButton::Middle
            } else {
                PointerButton::Primary
            };
            let (synthetic, double) = page.input.borrow_mut().release(button)?;
            if double {
                let (x, y) = at(page, lparam);
                host.select_word_at([x, y]);
            }
            pointer(page, button, PointerPhase::Up, lparam);
            if !synthetic {
                // SAFETY: releases this thread's capture; WM_CAPTURECHANGED sees no button.
                let _ = unsafe { ReleaseCapture() };
            }
            Some(LRESULT(0))
        }
        WM_CAPTURECHANGED => {
            crate::web_input::release(page);
            let cancelled = page.input.borrow_mut().lost_capture();
            if let Some(button) = cancelled {
                pointer(page, button, PointerPhase::Cancel, LPARAM(0));
            }
            None
        }
        WM_MOUSELEAVE => {
            page.input.borrow_mut().tracking = false;
            host.hover(None);
            Some(LRESULT(0))
        }
        WM_RBUTTONDOWN => {
            end_synthetic(page, lparam);
            None
        }
        WM_RBUTTONUP if page.input.borrow().pressed == Some(PointerButton::Middle) => {
            Some(LRESULT(0))
        }
        WM_RBUTTONUP => {
            let (x, y) = at(page, lparam);
            (!host.input_blocked() && host.context_menu([x, y])).then_some(LRESULT(0))
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            if host.input_blocked() {
                return None;
            }
            // A precision touchpad's pinch arrives as Ctrl + wheel; the core makes it a zoom.
            let keys = wparam.0 & 0xffff;
            // Automation marks a Ctrl it holds above the message's 32 bits (bit 40, as for its scroll).
            let held_ctrl = held(VK_CONTROL) || (wparam.0 as u64 >> 40) & 0x08 != 0;
            let modifiers = Modifiers {
                shift: keys & MK_SHIFT != 0 || held(VK_SHIFT),
                ctrl: keys & MK_CONTROL != 0 || held_ctrl,
                ..held_modifiers()
            };
            // The flag without the key held: the system made it from a touchpad pinch.
            let touchpad_pinch = keys & MK_CONTROL != 0 && !held_ctrl;
            let raw = ((wparam.0 >> 16) & 0xffff) as u16 as i16;
            let notches = f32::from(raw) / 120.0;
            let (x, y) = point(lparam);
            let mut at = POINT {
                x: x as i32,
                y: y as i32,
            };
            // SAFETY: an in-out point for a window of this thread.
            let _ = unsafe { ScreenToClient(hwnd, &mut at) };
            // The core takes AppKit's sign: positive moves toward the start of the axis, as a
            // vertical notch away from the user does; a horizontal notch right is the opposite.
            let (dx, dy) = if msg == WM_MOUSEWHEEL {
                (0.0, notches)
            } else {
                (-notches, 0.0)
            };
            host.input_age(input_age());
            let (x, y) = page.page_pixels((at.x as f32, at.y as f32));
            if msg == WM_MOUSEWHEEL
                && !modifiers.ctrl
                && crate::pull::wheel(page, hwnd, [x, y], notches)
            {
                return Some(LRESULT(0));
            }
            // A precision touchpad's stream, the system's inertia included, is one swipe until
            // it pauses; the core ends it when idle. Fractions of a notch do not mark it: a
            // high-resolution mouse wheel sends them too, and must not drag a sheet.
            let now = std::time::Instant::now();
            let open = {
                let mut input = page.input.borrow_mut();
                let open = input
                    .swipe
                    .is_some_and(|last| now.duration_since(last) < WHEEL_IDLE);
                let touchpad = !modifiers.ctrl && (open || crate::touchpad::touched());
                input.swipe = touchpad.then_some(now);
                touchpad.then_some(open)
            };
            let wheel = match open {
                Some(open) => {
                    let pixels = NOTCH * page.scale();
                    Wheel {
                        x,
                        y,
                        dx: dx * pixels,
                        dy: dy * pixels,
                        precise: true,
                        phase: if open {
                            WheelPhase::Changed
                        } else {
                            WheelPhase::Began
                        },
                        modifiers,
                        touchpad_pinch,
                    }
                }
                None => Wheel {
                    x,
                    y,
                    dx,
                    dy,
                    precise: false,
                    phase: WheelPhase::Discrete,
                    modifiers,
                    touchpad_pinch,
                },
            };
            host.wheel(wheel).then_some(LRESULT(0))
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if VIRTUAL_KEY(wparam.0 as u16) == VK_PROCESSKEY => {
            let mut input = page.input.borrow_mut();
            input.swallow_char = false;
            input.swallow_space = false;
            None
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            // Here, not as the `WM_APPCOMMAND` it becomes, so a held key keeps its repeat bit.
            if let Some(code) = crate::keys::media_vk(vk) {
                page.input.borrow_mut().swallow_char = false;
                return key(page, code, held_keys(), lparam.0).then_some(LRESULT(0));
            }
            press(page, Typed::key(vk, lparam.0, false))
        }
        // A media key or remote button the window did not take as a key; one the page does not
        // take goes on up to the shell's media session.
        WM_APPCOMMAND_MESSAGE => {
            let command = ((lparam.0 as u32) >> 16) & 0x0FFF;
            // A keyboard's (FAPPCOMMAND_KEY) was offered as its key already.
            if ((lparam.0 as u32) >> 16) & 0xF000 == 0 {
                return None;
            }
            let code = crate::keys::app_command(command)?;
            // A remote's held button arrives again and again with no repeat flag.
            let now = std::time::Instant::now();
            let again = LAST_APP_COMMAND.with(|last| {
                let again = last.get().is_some_and(|(previous, at)| {
                    previous == command && now.duration_since(at) < APP_COMMAND_REPEAT
                });
                last.set(Some((command, now)));
                again
            });
            let repeat = if again { 1 << 30 } else { 0 };
            key(page, code, held_keys(), repeat).then_some(LRESULT(1))
        }
        // Alt chords arrive as system keys: Alt+Up/Down are the page's, Alt+Left is Back, the rest
        // (Alt alone, Alt+Space, Alt+F4, mnemonics) the system's.
        WM_SYSKEYDOWN => {
            let vk = wparam.0 as u16;
            if crate::keys::is_back(vk, held_keys()) {
                // What lies over the page goes before the page does.
                let taken = !repeats(lparam.0)
                    && !host.adapter().ime.connected()
                    && (host.close_request() || host.adapter().shell.unused_back(page.hwnd()));
                page.input.borrow_mut().alt_chord |= taken;
                return taken.then_some(LRESULT(0));
            }
            if vk != VK_SPACE.0 {
                crate::keys::named_chord(vk, held_keys())?;
            }
            press(page, Typed::key(vk, lparam.0, true))
        }
        // Alt let go after a chord the page took: the system did not see the chord, so would
        // read a lone Alt and open the window menu.
        WM_SYSKEYUP | WM_KEYUP if VIRTUAL_KEY(wparam.0 as u16) == VK_MENU => {
            let taken = std::mem::take(&mut page.input.borrow_mut().alt_chord);
            (taken && msg == WM_SYSKEYUP).then_some(LRESULT(0))
        }
        WM_SYSCHAR if wparam.0 == usize::from(VK_SPACE.0) => {
            let ime = &host.adapter().ime;
            if ime.holds_key() && ime.waits() {
                ime.hold_text(Typed::SystemSpace(lparam.0));
                return Some(LRESULT(0));
            }
            std::mem::take(&mut page.input.borrow_mut().swallow_space).then_some(LRESULT(0))
        }
        WM_CHAR => {
            let typed = Typed::Char {
                unit: wparam.0 as u16,
                lparam: lparam.0,
            };
            // The character of a key taken at once is that key's, whatever waits since.
            let own = {
                let input = page.input.borrow();
                (input.swallow_char || wparam.0 == usize::from(VK_SPACE.0) && input.swallow_space)
                    && !host.adapter().ime.holds_key()
            };
            if !own && host.adapter().ime.waits() {
                host.adapter().ime.hold_text(typed);
                return Some(LRESULT(0));
            }
            act(page, typed, false)
        }
        // The page draws the composition in the editor; the system draws only candidates.
        WM_IME_SETCONTEXT => {
            let lparam = LPARAM(lparam.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize));
            // SAFETY: forwards this window's message.
            Some(unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
        }
        WM_IME_STARTCOMPOSITION => host.adapter().ime.connected().then_some(LRESULT(0)),
        WM_IME_COMPOSITION => {
            let flags = lparam.0 as u32;
            let read = |kind: IME_COMPOSITION_STRING| composition_text(hwnd, kind);
            let result = (flags & GCS_RESULTSTR.0 != 0)
                .then(|| read(GCS_RESULTSTR))
                .flatten();
            let composing =
                (flags & GCS_COMPSTR.0 != 0).then(|| read(GCS_COMPSTR).unwrap_or_default());
            compose(page, Typed::Composition { result, composing })
        }
        WM_IME_ENDCOMPOSITION => compose(page, Typed::CompositionEnd),
        // Focus that arrives by Tab walks into the page; a click only takes it, so the page
        // does not move a focus ring (and scroll) under the pointer.
        WM_SETFOCUS => {
            if held(VK_TAB) {
                host.focus_entered(held(VK_SHIFT));
            }
            None
        }
        WM_ENTERMENULOOP => {
            page.end_held_keys();
            None
        }
        WM_KILLFOCUS => {
            page.input.borrow_mut().alt_chord = false;
            host.adapter().ime.keys_up();
            AUTOMATION_MODIFIERS.with(|held| held.set(0));
            host.focus_left();
            None
        }
        _ => None,
    }
}

/// Keyboard input as the window got it, so that it can wait and still mean the same.
pub(crate) enum Typed {
    Held(HeldKey),
    SystemSpace(isize),
    Key {
        vk: u16,
        meta: bool,
        held: crate::keys::Held,
        lparam: isize,
        /// `WM_SYSKEYDOWN`: an Alt chord.
        system: bool,
    },
    Char {
        unit: u16,
        lparam: isize,
    },
    Composition {
        result: Option<String>,
        composing: Option<String>,
    },
    CompositionEnd,
}

/// Bit 30: the key was already down, an auto-repeat.
fn repeats(lparam: isize) -> bool {
    lparam & (1 << 30) != 0
}

impl Typed {
    fn space_down(&self) -> Option<HeldKey> {
        let Self::Key {
            vk,
            held,
            meta,
            lparam,
            ..
        } = *self
        else {
            return None;
        };
        (vk == VK_SPACE.0).then_some(HeldKey::SpaceDown {
            repeat: repeats(lparam),
            modifiers: Modifiers {
                shift: held.shift,
                alt: held.alt || lparam & (1 << 29) != 0,
                ctrl: held.ctrl,
                meta,
            },
        })
    }

    fn key(vk: u16, lparam: isize, system: bool) -> Self {
        Self::Key {
            vk,
            held: held_keys(),
            meta: held(VK_LWIN) || held(VK_RWIN),
            lparam,
            system,
        }
    }
}

fn press(page: &Page, typed: Typed) -> Option<LRESULT> {
    let ime = &page.host().adapter().ime;
    if let Typed::Key { vk, lparam, .. } = typed
        && ime.waits()
    {
        ime.hold_key(vk, repeats(lparam), typed);
        return Some(LRESULT(0));
    }
    act(page, typed, false)
}

fn compose(page: &Page, typed: Typed) -> Option<LRESULT> {
    let ime = &page.host().adapter().ime;
    if ime.waits() {
        ime.hold_composition(typed);
        return Some(LRESULT(0));
    }
    act(page, typed, false)
}

/// What waited goes on, until a key among it holds the rest again.
pub(crate) fn resume(hwnd: isize) {
    let Some(page) = page_of(HWND(hwnd as *mut _)) else {
        return;
    };
    let ime = &page.host().adapter().ime;
    while let Some(typed) = ime.next() {
        // SAFETY: no arguments; the calling thread's own focus.
        if !matches!(typed, Typed::Held(_))
            && !ime.connected()
            && unsafe { GetFocus() }.0 as isize != page.hwnd()
        {
            // After blur only releases and interruptions still belong to this window.
            continue;
        }
        act(&page, typed, false);
    }
}

/// What the window does, unlisted, with the key the page let pass; then what waits.
pub(crate) fn key_left(hwnd: isize) {
    let Some(page) = page_of(HWND(hwnd as *mut _)) else {
        return;
    };
    if let Some(typed) = page.host().adapter().ime.take_offered() {
        act(&page, typed, true);
        // Its character came and went.
        page.input.borrow_mut().swallow_char = false;
    }
    resume(hwnd);
}

/// `offered`: the page heard the key and let it pass.
fn act(page: &Page, typed: Typed, offered: bool) -> Option<LRESULT> {
    let host = page.host();
    let ime = &host.adapter().ime;
    let offer = |code: Option<i64>, repeat: bool| {
        !offered
            && ime.connected()
            && !host.input_blocked()
            && code
                .and_then(Key::from_code)
                .is_some_and(|key| host.editor_key_repeating(key, Some(repeat)))
    };
    if !offered
        && let Some(event) = typed.space_down()
        && !ime.composing()
        && !host.input_blocked()
    {
        let taken = host.held_key(event);
        let mut input = page.input.borrow_mut();
        input.swallow_char = false;
        input.swallow_space = taken;
        if taken {
            input.alt_chord |= matches!(typed, Typed::Key { system: true, .. });
            return Some(LRESULT(0));
        }
    }
    match typed {
        Typed::Held(event) => {
            host.held_key(event);
            Some(LRESULT(0))
        }
        Typed::Key {
            vk,
            held,
            lparam,
            system: true,
            ..
        } => {
            let code = crate::keys::named_chord(vk, held)?;
            let listed = offer(Some(code), repeats(lparam));
            if listed {
                ime.offered(typed);
            }
            let taken = listed || key(page, code, held, lparam);
            page.input.borrow_mut().alt_chord |= taken;
            taken.then_some(LRESULT(0))
        }
        Typed::Key {
            vk,
            held,
            lparam,
            system: false,
            meta,
        } => {
            page.input.borrow_mut().swallow_char = false;
            let again = || Typed::Key {
                vk,
                meta,
                held,
                lparam,
                system: false,
            };
            // An editor's `keys`, then the page's key commands, before the editor edits.
            if offer(
                crate::keys::editor_code(vk, held, layout_char(vk)),
                repeats(lparam),
            ) {
                ime.offered(again());
                page.input.borrow_mut().swallow_char = true;
                return Some(LRESULT(0));
            }
            match crate::ime::key(host, vk, held) {
                crate::ime::KeyUse::Taken => {
                    page.input.borrow_mut().swallow_char = true;
                    return Some(LRESULT(0));
                }
                crate::ime::KeyUse::Character => return Some(LRESULT(0)),
                crate::ime::KeyUse::Page => {}
            }
            let code = crate::keys::page_code(vk, held, layout_char(vk))?;
            // Held down, Escape closes one float of the host, not the next as well.
            let handled = key(page, code, held, lparam)
                || vk == crate::keys::VK_ESCAPE
                    && held == crate::keys::Held::default()
                    && !repeats(lparam)
                    && host.adapter().shell.unused_escape(page.hwnd());
            page.input.borrow_mut().swallow_char = handled;
            handled.then_some(LRESULT(0))
        }
        Typed::SystemSpace(flags) => {
            if std::mem::take(&mut page.input.borrow_mut().swallow_space) {
                return Some(LRESULT(0));
            }
            // A deferred Alt+Space the page left still opens the window menu.
            Some(unsafe {
                DefWindowProcW(
                    HWND(page.hwnd() as *mut _),
                    WM_SYSCHAR,
                    WPARAM(VK_SPACE.0.into()),
                    LPARAM(flags),
                )
            })
        }
        Typed::Char { unit, lparam } => {
            if page.input.borrow_mut().take_character(unit) {
                return Some(LRESULT(0));
            }
            if crate::ime::character(host, unit) {
                return Some(LRESULT(0));
            }
            // A printable character reaches the View's pickers (time digits, type-ahead).
            let printable = char::from_u32(u32::from(unit)).filter(|c| !c.is_control());
            let handled = printable.is_some_and(|c| {
                let code = CHAR_BASE + i64::from(u32::from(c));
                key(page, code, held_keys(), lparam)
            });
            handled.then_some(LRESULT(0))
        }
        Typed::Composition { result, composing } => {
            crate::ime::composition(host, result, composing).then_some(LRESULT(0))
        }
        Typed::CompositionEnd => {
            crate::ime::end_composition(host);
            ime.connected().then_some(LRESULT(0))
        }
    }
}

/// The input method's `kind` string for this window.
fn composition_text(hwnd: HWND, kind: IME_COMPOSITION_STRING) -> Option<String> {
    // SAFETY: the window's context, read into a buffer of the size it reports, then released.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return None;
        }
        let bytes = ImmGetCompositionStringW(himc, kind, None, 0);
        let text = (bytes >= 0).then(|| {
            let mut units = vec![0u16; bytes as usize / 2];
            ImmGetCompositionStringW(himc, kind, Some(units.as_mut_ptr().cast()), bytes as u32);
            String::from_utf16_lossy(&units)
        });
        let _ = ImmReleaseContext(hwnd, himc);
        text
    }
}

fn end_synthetic(page: &Page, lparam: LPARAM) {
    let held = page.input.borrow_mut().yielded();
    if let Some(button) = held {
        pointer(page, button, PointerPhase::Cancel, lparam);
    }
}

fn pointer(page: &Page, button: PointerButton, phase: PointerPhase, lparam: LPARAM) -> bool {
    let (x, y) = at(page, lparam);
    // SAFETY: no arguments.
    let slop =
        unsafe { GetSystemMetrics(SM_CXDRAG) }.max(1) as f32 * page.scale() / page.shown_scale();
    page.host().input_age(input_age());
    page.host().pointer(Pointer {
        phase,
        button,
        id: MOUSE_POINTER,
        kind: PointerKind::Mouse,
        x,
        y,
        pressure: None,
        modifiers: held_modifiers(),
        slop,
        velocity: [0.0, 0.0],
        min_fling: f32::MAX,
        time: tick_time(page, message_tick()),
    })
}

/// The modifier keys held now, in this thread's key state.
fn held_modifiers() -> Modifiers {
    Modifiers {
        shift: held(VK_SHIFT),
        alt: held(VK_MENU),
        meta: held(VK_LWIN) || held(VK_RWIN),
        ctrl: held(VK_CONTROL),
    }
}

/// A pen's pressure in `[0, 1]`, from the driver's 0 to 1024; `None` when it reports none.
fn pen_pressure(id: u32) -> Option<f32> {
    let mut info = POINTER_PEN_INFO::default();
    // SAFETY: an out-parameter for a pointer of the message being handled.
    unsafe { GetPointerPenInfo(id, &mut info) }.ok()?;
    pressure(&info)
}

fn pressure(info: &POINTER_PEN_INFO) -> Option<f32> {
    (info.penMask & PEN_MASK_PRESSURE != 0).then(|| (info.pressure as f32 / 1024.0).clamp(0.0, 1.0))
}

/// A finger or pen on the page. Every pointer goes to the core with its id; the core decides
/// what a second one means.
fn touch(
    page: &Page,
    hwnd: HWND,
    id: u64,
    (kind, pressure): (PointerKind, Option<f32>),
    phase: PointerPhase,
    (x, y): (f32, f32),
    tick: u32,
) {
    let host = page.host();
    if host.input_blocked() {
        // A finger lifted while blocked must not linger as down.
        if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
            page.input.borrow_mut().fingers.remove(&id);
        }
        return;
    }
    let ms = f64::from(tick);
    let scale = page.scale();
    let velocity = {
        let mut input = page.input.borrow_mut();
        let finger = if phase == PointerPhase::Down {
            let finger = input.fingers.entry(id).or_insert_with(|| Finger {
                velocity: Default::default(),
                kind,
                at: (x, y),
            });
            finger.velocity.reset();
            finger
        } else {
            // A pointer that went down before the page took input is not the page's.
            let Some(finger) = input.fingers.get_mut(&id) else {
                return;
            };
            finger
        };
        finger.velocity.add(ms, x, y);
        finger.at = (x, y);
        let velocity = if phase == PointerPhase::Up {
            let max = 8000.0 * scale;
            finger.velocity.release(ms).map(|v| v.clamp(-max, max))
        } else {
            [0.0, 0.0]
        };
        if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
            input.fingers.remove(&id);
        }
        velocity
    };
    if phase == PointerPhase::Down {
        // SAFETY: this thread's window.
        let _ = unsafe { SetFocus(Some(hwnd)) };
    }
    send_touch(page, id, (kind, pressure), phase, (x, y), velocity, tick);
}

/// Ends every tracked finger `which` picks with `Cancel`, at its last point.
fn cancel_fingers(page: &Page, which: impl Fn(u64) -> bool) {
    let cancelled: Vec<(u64, PointerKind, (f32, f32))> = {
        let mut input = page.input.borrow_mut();
        let ids: Vec<u64> = input
            .fingers
            .keys()
            .copied()
            .filter(|&id| which(id))
            .collect();
        ids.into_iter()
            .filter_map(|id| input.fingers.remove(&id).map(|f| (id, f.kind, f.at)))
            .collect()
    };
    for (id, kind, at) in cancelled {
        let tick = message_tick();
        send_touch(
            page,
            id,
            (kind, None),
            PointerPhase::Cancel,
            at,
            [0.0, 0.0],
            tick,
        );
    }
}

fn send_touch(
    page: &Page,
    id: u64,
    (kind, pressure): (PointerKind, Option<f32>),
    phase: PointerPhase,
    (x, y): (f32, f32),
    velocity: [f32; 2],
    tick: u32,
) {
    let scale = page.scale();
    page.host().input_age(input_age());
    page.host().pointer(Pointer {
        phase,
        button: Default::default(),
        id,
        kind,
        x,
        y,
        pressure,
        modifiers: held_modifiers(),
        slop: 8.0 * scale,
        velocity,
        min_fling: 50.0 * scale,
        time: tick_time(page, tick),
    });
}

fn key(page: &Page, code: i64, held: crate::keys::Held, lparam: isize) -> bool {
    let Some(key) = Key::from_code(code) else {
        return false;
    };
    let alt_chord = matches!(key, Key::AltUp | Key::AltDown);
    if (held.alt && !alt_chord) || page.host().input_blocked() {
        return false;
    }
    // Ctrl+Home and Ctrl+End reach a grid's ends, a chord a page key command binds reaches it;
    // other Ctrl chords stay the platform's.
    let key = match (key, held.ctrl) {
        (Key::Home, true) => Key::ModHome,
        (Key::End, true) => Key::ModEnd,
        (
            key @ (Key::Mod(_)
            | Key::ModShift(_)
            | Key::ModShiftUp
            | Key::ModShiftDown
            | Key::ModEnter
            | Key::ModShiftEnter),
            true,
        ) => key,
        (_, true) => return false,
        (key, false) => key,
    };
    page.host().key(key, held.shift, repeats(lparam))
}

/// The window's GDI fill: the page palette's `canvas` (a `COLORREF`), or, while it is not
/// known (`u32::MAX`), the built-in palette's for the look the lxapp resolved.
fn fill_color(canvas: u32, dark: bool, high_contrast: bool) -> u32 {
    if canvas != u32::MAX {
        return canvas;
    }
    let [r, g, b, _] = lingxia_view::platform::HostChrome::builtin(dark, high_contrast).canvas;
    u32::from_le_bytes([r, g, b, 0])
}

fn paint(page: &Page, hwnd: HWND) {
    let adapter = page.host().adapter();
    let fill = fill_color(
        adapter.canvas.load(Ordering::Relaxed),
        page.dark(),
        page.high_contrast(),
    );
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: Begin/EndPaint pair on this thread's window.
    let dc = unsafe { BeginPaint(hwnd, &mut paint) };
    // See-through overlays composite via DirectComposition or `UpdateLayeredWindow`; never paint
    // an opaque GDI backdrop into them.
    if !adapter.see_through.load(Ordering::Relaxed) {
        let frame = adapter.cpu_frame.lock().unwrap_or_else(|p| p.into_inner());
        #[cfg(feature = "gpu")]
        let gpu = adapter.gpu.load(Ordering::Acquire) != 0;
        #[cfg(not(feature = "gpu"))]
        let gpu = false;
        draw(dc, paint.rcPaint, frame.as_ref().filter(|_| !gpu), fill);
    }
    // SAFETY: as above.
    let _ = unsafe { EndPaint(hwnd, &paint) };
}

/// `frame` at the window's top left, and `fill` over the rest of `dirty`.
fn draw(dc: HDC, dirty: RECT, frame: Option<&CpuFrame>, fill: u32) {
    // Keep the HWND's GDI surface painted in the page backdrop even after the
    // first GPU frame: the DirectComposition visual sits above this HWND and
    // WS_CLIPCHILDREN excludes child `<webview>`s, so filling `dirty` never
    // covers live content while sealing newly exposed strips during live resize
    // against transparent desktop bleed-through. A CPU frame is not filled under,
    // which would flicker.
    let (width, height) = frame.map_or((0, 0), |f| (f.width as i32, f.height as i32));
    let beside = RECT {
        left: dirty.left.max(width),
        ..dirty
    };
    let below = RECT {
        top: dirty.top.max(height),
        right: dirty.right.min(width),
        ..dirty
    };
    // SAFETY: the bitmap rows outlive the call.
    unsafe {
        for rect in [beside, below] {
            if rect.left < rect.right && rect.top < rect.bottom {
                fill_opaque(dc, &rect, fill);
            }
        }
        if let Some(frame) = frame
            && let top = dirty.top.max(0) as u32
            && let bottom = (dirty.bottom.max(0) as u32).min(frame.height)
            && top < bottom
        {
            // The rows to paint as a bitmap of their own; the DC clips the columns.
            let rows = bottom - top;
            let first = top as usize * frame.width as usize * 4;
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: frame.width as i32,
                    // Top-down rows.
                    biHeight: -(rows as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            SetDIBitsToDevice(
                dc,
                0,
                top as i32,
                frame.width,
                rows,
                0,
                0,
                0,
                rows,
                frame.bgra[first..].as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    }
}

/// Fills `rect` with COLORREF `color`, opaque. A GDI brush leaves alpha 0, and a window over Mica
/// blends its pixels by their alpha: such a fill shows the desktop's colour instead.
fn fill_opaque(dc: HDC, rect: &RECT, color: u32) {
    let [red, green, blue, _] = color.to_le_bytes();
    let pixel = [blue, green, red, 255];
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 1,
            biHeight: 1,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: one 32-bit pixel, stretched over the caller's live DC.
    unsafe {
        StretchDIBits(
            dc,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            0,
            0,
            1,
            1,
            Some(pixel.as_ptr().cast()),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

#[test]
fn cpu_frame_commits_before_host_reveal() {
    use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

    // SAFETY: both windows belong to this thread. Destroying the parent frees the child.
    unsafe {
        let host = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let child = create(host.0 as isize).unwrap();
        let committed = repaint(child, None, true);
        DestroyWindow(host).unwrap();
        assert!(committed);
        assert!(!repaint(0, None, true));
    }
}

#[cfg(test)]
mod tests {
    use super::{draw, fill_color};
    use crate::adapter::CpuFrame;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel,
        ReleaseDC, SelectObject,
    };

    #[test]
    fn another_button_cannot_release_a_drag_and_capture_loss_cancels_it_once() {
        use super::PointerButton::{Middle, Primary};
        for (button, other) in [(Middle, Primary), (Primary, Middle)] {
            let mut input = super::InputState {
                pressed: Some(button),
                ..Default::default()
            };
            assert_eq!(input.release(other), None);
            assert_eq!(input.lost_capture(), Some(button));
            assert_eq!(input.release(button), None);
            assert_eq!(input.lost_capture(), None);
        }
    }

    #[test]
    fn a_press_automation_never_released_gives_way_to_any_new_press() {
        use super::PointerButton::{Middle, Primary};
        for (held, other) in [(Primary, Middle), (Middle, Primary)] {
            let mut input = super::InputState {
                pressed: Some(held),
                synthetic_press: true,
                ..Default::default()
            };
            assert_eq!(input.lost_capture(), None);
            assert!(input.excludes(other));
            assert_eq!(input.yielded(), Some(held));
            assert!(!input.excludes(other));
            input.pressed = Some(other);
            assert_eq!(
                input.yielded(),
                None,
                "a person's press keeps out the other"
            );
            assert!(input.excludes(held));
        }
    }

    #[test]
    fn space_keeps_the_repeat_bit_and_modifiers_across_system_keys() {
        use super::{HeldKey, Modifiers, Typed, VK_PROCESSKEY, VK_SPACE};
        let key = |vk, system, lparam| Typed::Key {
            vk,
            system,
            lparam,
            meta: false,
            held: crate::keys::Held {
                shift: true,
                alt: system,
                ctrl: false,
            },
        };
        for system in [false, true] {
            assert!(key(VK_PROCESSKEY.0, system, 1).space_down().is_none());
            for (lparam, repeated) in [(1, false), ((1 << 30) | 1, true)] {
                let Some(HeldKey::SpaceDown { repeat, modifiers }) =
                    key(VK_SPACE.0, system, lparam).space_down()
                else {
                    panic!("missing Space")
                };
                assert_eq!(repeat, repeated);
                assert_eq!(
                    modifiers,
                    Modifiers {
                        shift: true,
                        alt: system,
                        ..Default::default()
                    }
                );
            }
        }
    }

    #[test]
    fn only_the_translated_space_is_suppressed_once() {
        let mut input = super::InputState {
            swallow_space: true,
            ..Default::default()
        };
        assert!(!input.take_character(0x3000));
        assert!(input.take_character(b' ' as u16));
        assert!(!input.take_character(b' ' as u16));
    }

    #[test]
    fn a_window_grown_past_its_cpu_frame_shows_the_page_background_beside_it() {
        const FILL: u32 = 0x0012_3456;
        let frame = CpuFrame {
            width: 4,
            height: 3,
            bgra: [0, 0, 255, 0].repeat(4 * 3),
        };
        // SAFETY: a memory bitmap made, drawn into, read and deleted here.
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, 8, 6);
            let before = SelectObject(dc, bitmap.into());
            let window = RECT {
                right: 8,
                bottom: 6,
                ..Default::default()
            };
            for (frame, name) in [(Some(&frame), "a smaller frame"), (None, "no frame yet")] {
                // What an earlier paint left there.
                draw(dc, window, None, 0x00FF_FFFF);
                draw(dc, window, frame, FILL);
                for y in 0..6 {
                    for x in 0..8 {
                        let drawn = frame.is_some() && x < 4 && y < 3;
                        let wanted = if drawn { 0x0000_00FF } else { FILL };
                        assert_eq!(GetPixel(dc, x, y).0, wanted, "{name}: ({x}, {y})");
                    }
                }
            }
            SelectObject(dc, before);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
        }
    }

    #[test]
    fn a_window_without_its_palette_fills_with_the_canvas_of_its_look() {
        let light = fill_color(u32::MAX, false, false);
        let dark = fill_color(u32::MAX, true, false);
        assert_ne!(light, 0x00FF_FFFF, "never pure white");
        // GDI's COLORREF is 0x00BBGGRR.
        let luma = |c: u32| {
            c.to_le_bytes()[..3]
                .iter()
                .map(|&v| u32::from(v))
                .sum::<u32>()
        };
        assert!(
            luma(dark) < 3 * 64,
            "a dark app's window is dark: {dark:#08x}"
        );
        assert!(
            luma(light) > 3 * 192,
            "a light app's window is light: {light:#08x}"
        );
        assert_eq!(
            fill_color(0x0012_3456, true, true),
            0x0012_3456,
            "the page's own canvas wins"
        );
    }
}
