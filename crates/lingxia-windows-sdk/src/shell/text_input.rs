//! Reusable inline text-input helper for shell chrome.
//!
//! [`begin_inline_edit`] places a borderless Win32 `EDIT` child over a
//! chrome rect so chrome-drawn text becomes editable in place. It is used
//! for terminal tab renames today and is intentionally generic so the
//! address bar can reuse it.
//!
//! Lifecycle: the control commits on Enter or focus loss, cancels on Esc,
//! and always destroys itself afterwards (no caller-side teardown). The
//! commit callback receives the edited text exactly once.
//!
//! Threading: `begin_inline_edit` MUST run on the UI thread that owns
//! `host_hwnd` (a child window pumps messages on its creator's thread).
//! Callers on other threads marshal via
//! `lingxia_windows_contract::post_to_window_thread`; the commit
//! callback then also runs on that UI thread.
//!
//! Painting: the shell host windows do not use `WS_CLIPCHILDREN`, so a
//! full chrome repaint would draw over the control. The chrome painter
//! calls [`exclude_active_inline_edit`] to clip the control's rect out of
//! its repaints while an edit is active.
//!
//! The inline editor itself is shell-chrome infrastructure, but its only entry
//! points (`begin_inline_edit`) are reached through the browser address bar or
//! a terminal tab rename — so it is dead code when neither capability is built.
#![cfg_attr(
    not(any(feature = "browser-runtime", feature = "terminal-runtime")),
    allow(dead_code)
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
#[cfg(feature = "terminal-runtime")]
use windows::Win32::Graphics::Gdi::{BeginPaint, DT_CENTER, EndPaint, PAINTSTRUCT};
use windows::Win32::Graphics::Gdi::{ExcludeClipRect, HDC, InvalidateRect};
#[cfg(feature = "terminal-runtime")]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(feature = "terminal-runtime")]
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    self, ES_AUTOHSCROLL, WINDOW_EX_STYLE, WINDOW_STYLE, WNDPROC,
};
#[cfg(feature = "terminal-runtime")]
use windows::Win32::UI::WindowsAndMessaging::{CREATESTRUCTW, WNDCLASSW, WS_CLIPCHILDREN};
#[cfg(feature = "terminal-runtime")]
use windows::Win32::{
    Foundation::COLORREF,
    Graphics::Gdi::{CreateSolidBrush, DeleteObject, HBRUSH, HGDIOBJ, SetBkColor, SetTextColor},
};
use windows::core::{PCWSTR, w};

use crate::dpi::px;

/// Commit callback of an inline edit; receives the final text on Enter or
/// focus loss. Runs on the host window's UI thread.
pub type InlineEditCommit = Arc<dyn Fn(String) + Send + Sync>;

/// How the find field searches.
#[cfg(feature = "terminal-runtime")]
type SearchOptions = lingxia_terminal::TerminalSearchOptions;
#[cfg(not(feature = "terminal-runtime"))]
#[derive(Clone, Copy, Default)]
pub struct SearchOptions;

/// Callbacks for the terminal's persistent find field. Text changes search
/// immediately, Enter/Shift+Enter move between results, and Escape closes it.
pub struct SearchEditCallbacks {
    pub on_change: Arc<dyn Fn(String, SearchOptions) + Send + Sync>,
    pub on_navigate: Arc<dyn Fn(i32) + Send + Sync>,
    pub on_close: Arc<dyn Fn() + Send + Sync>,
}

/// `EM_SETSEL` (select text range) lives in `Win32::UI::Controls` in the
/// windows crate; defined locally to avoid pulling the whole feature.
const EM_SETSEL: u32 = 0x00b1;
#[cfg(feature = "terminal-runtime")]
const EM_SETMARGINS: u32 = 0x00d3;
#[cfg(feature = "terminal-runtime")]
const EC_LEFTMARGIN: usize = 0x0001;
#[cfg(feature = "terminal-runtime")]
const EC_RIGHTMARGIN: usize = 0x0002;
#[cfg(feature = "terminal-runtime")]
const SEARCH_OVERLAY_CLASS: PCWSTR = w!("LingXiaTerminalSearchOverlay");
#[cfg(feature = "terminal-runtime")]
struct SearchEditAppearance {
    background: COLORREF,
    foreground: COLORREF,
    brush: HBRUSH,
}

/// Per-control state stashed in the EDIT child's `GWLP_USERDATA`.
struct InlineEditState {
    /// The EDIT class window procedure being subclassed.
    original_proc: isize,
    /// Raw handle of the host (parent) window.
    host: isize,
    slot: EditSlot,
    on_commit: Option<InlineEditCommit>,
    search: Option<SearchEditCallbacks>,
    search_overlay: isize,
    search_options: SearchOptions,
    #[cfg(feature = "terminal-runtime")]
    search_active: Option<usize>,
    #[cfg(feature = "terminal-runtime")]
    search_total: u64,
    #[cfg(feature = "terminal-runtime")]
    search_appearance: Option<SearchEditAppearance>,
    last_search_text: Option<String>,
    /// Guards against double commit/cancel: destroying the control on
    /// Enter re-enters the proc with WM_KILLFOCUS.
    finished: bool,
}

/// The two editors a host can show at once. A search stays open while a title is renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum EditSlot {
    Inline,
    #[cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]
    Search,
}

/// Active edits: (host window handle, slot) -> (edit handle, rect in host
/// client coordinates). Starting a new edit replaces the one in its slot.
type ActiveEdits = HashMap<(isize, EditSlot), (isize, RECT)>;

static ACTIVE_EDITS: OnceLock<Mutex<ActiveEdits>> = OnceLock::new();

fn active_edits() -> std::sync::MutexGuard<'static, ActiveEdits> {
    ACTIVE_EDITS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        // The registry has no invariants that poisoning can break.
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(feature = "terminal-runtime")]
fn active_search(host: HWND) -> Option<HWND> {
    active_edits()
        .get(&(host.0 as isize, EditSlot::Search))
        .map(|(edit, _)| HWND(*edit as *mut _))
}

/// Clips the host's active edit rects out of `hdc` so chrome repaints leave
/// the EDIT children's pixels alone. No-op when no edit is active on `host`.
pub(super) fn exclude_active_inline_edit(hdc: HDC, host: HWND) {
    let edits = active_edits();
    for slot in [EditSlot::Inline, EditSlot::Search] {
        if let Some((_, rect)) = edits.get(&(host.0 as isize, slot)) {
            unsafe {
                let _ = ExcludeClipRect(hdc, rect.left, rect.top, rect.right, rect.bottom);
            }
        }
    }
}

/// Starts an inline edit over `rect` (host client coordinates) prefilled
/// with `initial_text`, selected. See the module docs for lifecycle and
/// threading. Returns `false` when the control could not be created.
pub fn begin_inline_edit(
    host_hwnd: HWND,
    rect: RECT,
    initial_text: &str,
    on_commit: InlineEditCommit,
) -> bool {
    begin_inline_edit_impl(host_hwnd, rect, initial_text, on_commit, EditSlot::Inline)
}

fn begin_inline_edit_impl(
    host_hwnd: HWND,
    rect: RECT,
    initial_text: &str,
    on_commit: InlineEditCommit,
    slot: EditSlot,
) -> bool {
    // Replace any previous edit in this slot, committing it before the new
    // control appears.
    let key = (host_hwnd.0 as isize, slot);
    let previous = active_edits().get(&key).map(|(edit, _)| *edit);
    if let Some(previous) = previous {
        finish_inline_edit(HWND(previous as *mut _), true, false);
    }

    let width = (rect.right - rect.left).max(px(48));
    let height = (rect.bottom - rect.top).max(px(16));
    let text: Vec<u16> = initial_text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let style = WINDOW_STYLE(
        WindowsAndMessaging::WS_CHILD.0
            | WindowsAndMessaging::WS_VISIBLE.0
            | WindowsAndMessaging::WS_CLIPSIBLINGS.0
            | ES_AUTOHSCROLL as u32,
    );
    let edit = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            PCWSTR(text.as_ptr()),
            style,
            rect.left,
            rect.top,
            width,
            height,
            Some(host_hwnd),
            None,
            None,
            None,
        )
    };
    let Ok(edit) = edit else {
        return false;
    };
    crate::opaque_child::make_opaque(edit);

    // Same font `chrome::draw_text` uses; a shared cache entry, not owned by
    // the control.
    let font = super::chrome::chrome_text_font();
    if !font.is_invalid() {
        unsafe {
            let _ = WindowsAndMessaging::SendMessageW(
                edit,
                WindowsAndMessaging::WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }

    let original_proc = unsafe {
        WindowsAndMessaging::SetWindowLongPtrW(
            edit,
            WindowsAndMessaging::GWLP_WNDPROC,
            inline_edit_proc as *const () as usize as isize,
        )
    };
    let state = Box::new(InlineEditState {
        original_proc,
        host: host_hwnd.0 as isize,
        slot,
        on_commit: Some(on_commit),
        search: None,
        search_overlay: 0,
        search_options: Default::default(),
        #[cfg(feature = "terminal-runtime")]
        search_active: None,
        #[cfg(feature = "terminal-runtime")]
        search_total: 0,
        #[cfg(feature = "terminal-runtime")]
        search_appearance: None,
        last_search_text: None,
        finished: false,
    });
    unsafe {
        WindowsAndMessaging::SetWindowLongPtrW(
            edit,
            WindowsAndMessaging::GWLP_USERDATA,
            Box::into_raw(state) as isize,
        );
    }

    active_edits().insert(
        key,
        (
            edit.0 as isize,
            RECT {
                left: rect.left,
                top: rect.top,
                right: rect.left + width,
                bottom: rect.top + height,
            },
        ),
    );

    unsafe {
        // The terminal body is a sibling GPU child window. Keep the editor
        // above it or the control exists and receives focus but remains
        // completely hidden behind the composed terminal surface.
        let _ = WindowsAndMessaging::SetWindowPos(
            edit,
            Some(WindowsAndMessaging::HWND_TOP),
            0,
            0,
            0,
            0,
            WindowsAndMessaging::SWP_NOMOVE
                | WindowsAndMessaging::SWP_NOSIZE
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
        if slot == EditSlot::Inline {
            let _ = SetFocus(Some(edit));
            // Select-all so typing replaces the previous title outright.
            let _ = WindowsAndMessaging::SendMessageW(
                edit,
                EM_SETSEL,
                Some(WPARAM(0)),
                Some(LPARAM(-1)),
            );
        }
    }
    true
}

/// Opens a live terminal search field. Unlike [`begin_inline_edit`], Enter
/// navigates without destroying the control; Escape or focus loss closes it.
#[cfg(feature = "terminal-runtime")]
pub fn begin_search_edit(
    host_hwnd: HWND,
    rect: RECT,
    initial_text: &str,
    callbacks: SearchEditCallbacks,
) -> bool {
    // Create the native editor without focusing it until the self-painted card
    // is above it; otherwise its focus transition can race the first frame.
    let started = begin_inline_edit_impl(
        host_hwnd,
        rect,
        initial_text,
        Arc::new(|_| {}),
        EditSlot::Search,
    );
    if !started {
        return false;
    }
    let Some(edit) = active_search(host_hwnd) else {
        return false;
    };
    let state = inline_edit_state(edit);
    if state.is_null() {
        return false;
    }
    unsafe {
        (*state).on_commit = None;
        (*state).search = Some(callbacks);
        (*state).last_search_text = Some(initial_text.to_string());

        let chrome = super::terminal_grid::surface_chrome();
        // Match the EDIT brush to the card's painted field. A different fill
        // becomes visible whenever the native caret invalidates the control.
        let background = blend_rgb(chrome.surface, chrome.header, 76);
        let background = rgb_to_colorref(background);
        let foreground = rgb_to_colorref(chrome.text);
        let brush = CreateSolidBrush(background);
        if !brush.is_invalid() {
            (*state).search_appearance = Some(SearchEditAppearance {
                background,
                foreground,
                brush,
            });
        }

        set_search_margins(edit);
        let rect = active_edits()
            .get(&(host_hwnd.0 as isize, EditSlot::Search))
            .map_or(rect, |(_, rect)| *rect);
        if let Some(overlay) = create_search_overlay(host_hwnd, edit, rect) {
            (*state).search_overlay = overlay.0 as isize;
            // Keep EDIT as a host sibling behind the self-painted card. It
            // retains native keyboard, selection, clipboard and IME behavior;
            // the card paints the query so D3D child composition cannot hide
            // the glyphs while leaving the caret visible.
            let _ = WindowsAndMessaging::SetWindowPos(
                overlay,
                Some(WindowsAndMessaging::HWND_TOP),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
            );
            let _ = SetFocus(Some(edit));
        }
    }
    true
}

#[cfg(feature = "terminal-runtime")]
fn set_search_margins(edit: HWND) {
    let margin = px(10) as isize;
    unsafe {
        let _ = WindowsAndMessaging::SendMessageW(
            edit,
            EM_SETMARGINS,
            Some(WPARAM(EC_LEFTMARGIN | EC_RIGHTMARGIN)),
            Some(LPARAM(margin | (margin << 16))),
        );
    }
}

/// Keeps an open search over `rect` as the terminal under it moves or changes scale.
#[cfg(feature = "terminal-runtime")]
pub(crate) fn move_search_edit(host: HWND, rect: RECT) {
    let edit = {
        let mut edits = active_edits();
        let Some((edit, current)) = edits.get_mut(&(host.0 as isize, EditSlot::Search)) else {
            return;
        };
        if *current == rect {
            return;
        }
        *current = rect;
        HWND(*edit as *mut _)
    };
    let state = inline_edit_state(edit);
    let overlay = unsafe { state.as_ref() }.map_or(0, |state| state.search_overlay);
    let font = super::chrome::chrome_text_font();
    unsafe {
        if !font.is_invalid() {
            let _ = WindowsAndMessaging::SendMessageW(
                edit,
                WindowsAndMessaging::WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(0)),
            );
        }
        for window in [edit, HWND(overlay as *mut _)] {
            if window.0.is_null() {
                continue;
            }
            let _ = WindowsAndMessaging::SetWindowPos(
                window,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_NOZORDER,
            );
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
    set_search_margins(edit);
}

/// Returns to an open search with its query selected. `false` when none is open.
#[cfg(feature = "terminal-runtime")]
pub(crate) fn focus_search_edit(host: HWND) -> bool {
    let Some(edit) = active_search(host) else {
        return false;
    };
    unsafe {
        let _ = SetFocus(Some(edit));
    }
    select_all(edit);
    true
}

fn select_all(edit: HWND) {
    unsafe {
        let _ =
            WindowsAndMessaging::SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
}

#[cfg(feature = "terminal-runtime")]
fn create_search_overlay(host: HWND, edit: HWND, rect: RECT) -> Option<HWND> {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| unsafe {
        let instance = GetModuleHandleW(None).ok();
        let class = WNDCLASSW {
            hInstance: instance.map(|module| module.into()).unwrap_or_default(),
            lpszClassName: SEARCH_OVERLAY_CLASS,
            lpfnWndProc: Some(search_overlay_proc),
            ..Default::default()
        };
        let _ = WindowsAndMessaging::RegisterClassW(&class);
    });
    let instance = unsafe { GetModuleHandleW(None).ok() };
    unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            SEARCH_OVERLAY_CLASS,
            PCWSTR::null(),
            WINDOW_STYLE(
                WindowsAndMessaging::WS_CHILD.0
                    | WindowsAndMessaging::WS_VISIBLE.0
                    | WS_CLIPCHILDREN.0,
            ),
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            Some(host),
            None,
            instance.map(|module| module.into()),
            Some(edit.0),
        )
        .ok()
        .inspect(|overlay| crate::opaque_child::make_opaque(*overlay))
        .inspect(|overlay| add_search_tooltips(*overlay))
    }
}

/// What the sign at `index` does; the count between them needs no words.
#[cfg(feature = "terminal-runtime")]
fn search_control_word(index: usize) -> Option<lingxia_logic::I18nKey> {
    use lingxia_logic::I18nKey;
    Some(match index {
        1 => I18nKey::TerminalSearchCase,
        2 => I18nKey::TerminalSearchWord,
        3 => I18nKey::TerminalMatchRegex,
        5 => I18nKey::TerminalSearchPrevious,
        6 => I18nKey::TerminalSearchNext,
        7 => I18nKey::TerminalSearchClear,
        8 => I18nKey::TerminalSearchClose,
        _ => return None,
    })
}

/// The tooltip window's name among the properties of the overlay.
#[cfg(feature = "terminal-runtime")]
const SEARCH_TOOLTIPS: PCWSTR = w!("LingXiaSearchTooltips");

/// The system makes the app's window the owner of the tooltip window, so the overlay has to end
/// it itself.
#[cfg(feature = "terminal-runtime")]
fn add_search_tooltips(overlay: HWND) {
    use windows::Win32::UI::Controls::{
        ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, TOOLTIPS_CLASSW, TTF_SUBCLASS,
        TTM_ADDTOOLW, TTS_ALWAYSTIP, TTS_NOPREFIX,
    };
    unsafe {
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        });
        let Ok(tooltips) = WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WINDOW_STYLE(WindowsAndMessaging::WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX),
            0,
            0,
            0,
            0,
            Some(overlay),
            None,
            None,
            None,
        ) else {
            return;
        };
        let _ = WindowsAndMessaging::SetPropW(
            overlay,
            SEARCH_TOOLTIPS,
            Some(windows::Win32::Foundation::HANDLE(tooltips.0)),
        );
        for mut tool in search_tools(overlay) {
            tool.uFlags = TTF_SUBCLASS;
            // Asked for each time, so it is in the language of the moment.
            tool.lpszText = windows::core::PWSTR(-1isize as *mut u16);
            WindowsAndMessaging::SendMessageW(
                tooltips,
                TTM_ADDTOOLW,
                None,
                Some(LPARAM(&raw const tool as isize)),
            );
        }
    }
}

/// The signs of the bar that have a hint, where they are at its present width.
#[cfg(feature = "terminal-runtime")]
fn search_tools(overlay: HWND) -> impl Iterator<Item = windows::Win32::UI::Controls::TTTOOLINFOW> {
    use windows::Win32::UI::Controls::TTTOOLINFOW;
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(overlay, &mut client);
    }
    (1..9)
        .filter(|index| search_control_word(*index).is_some())
        .map(move |index| TTTOOLINFOW {
            // Without the last field, which the older library refuses.
            cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
            hwnd: overlay,
            uId: index,
            rect: search_control_rect(client.right, index),
            ..Default::default()
        })
}

/// The signs keep to the right end of the bar, so their hints move as its width changes.
#[cfg(feature = "terminal-runtime")]
fn move_search_tooltips(overlay: HWND) {
    unsafe {
        let tooltips = WindowsAndMessaging::GetPropW(overlay, SEARCH_TOOLTIPS);
        if tooltips.is_invalid() {
            return;
        }
        for tool in search_tools(overlay) {
            WindowsAndMessaging::SendMessageW(
                HWND(tooltips.0),
                windows::Win32::UI::Controls::TTM_NEWTOOLRECTW,
                None,
                Some(LPARAM(&raw const tool as isize)),
            );
        }
    }
}

#[cfg(feature = "terminal-runtime")]
fn answer_search_tooltip(lparam: LPARAM) {
    use windows::Win32::UI::Controls::{NMHDR, NMTTDISPINFOW, TTN_GETDISPINFOW};
    let header = lparam.0 as *const NMHDR;
    let Some((code, index)) = (unsafe { header.as_ref() }).map(|head| (head.code, head.idFrom))
    else {
        return;
    };
    if code != TTN_GETDISPINFOW {
        return;
    }
    let Some(word) = search_control_word(index) else {
        return;
    };
    let info = unsafe { &mut *(lparam.0 as *mut NMTTDISPINFOW) };
    let word = lingxia_logic::i18n::t(word);
    let room = info.szText.len() - 1;
    info.szText.fill(0);
    for (slot, unit) in info.szText[..room].iter_mut().zip(word.encode_utf16()) {
        *slot = unit;
    }
}

#[cfg(feature = "terminal-runtime")]
unsafe extern "system" fn search_overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WindowsAndMessaging::WM_NCCREATE {
        let create = lparam.0 as *const CREATESTRUCTW;
        if !create.is_null() {
            unsafe {
                WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    WindowsAndMessaging::GWLP_USERDATA,
                    (*create).lpCreateParams as isize,
                );
            }
        }
    }
    let edit = HWND(unsafe {
        WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA)
    } as *mut _);
    let root = unsafe { WindowsAndMessaging::GetAncestor(hwnd, WindowsAndMessaging::GA_ROOT) };
    let _scale = crate::dpi::enter_window_message(if root.0.is_null() { hwnd } else { root });
    match msg {
        WindowsAndMessaging::WM_ERASEBKGND => LRESULT(1),
        WindowsAndMessaging::WM_CTLCOLOREDIT => {
            control_color(HWND(lparam.0 as *mut _), HDC(wparam.0 as *mut _)).unwrap_or(LRESULT(0))
        }
        WindowsAndMessaging::WM_PAINT => {
            paint_search_overlay(hwnd, edit);
            LRESULT(0)
        }
        WindowsAndMessaging::WM_NOTIFY => {
            answer_search_tooltip(lparam);
            LRESULT(0)
        }
        WindowsAndMessaging::WM_SIZE => {
            move_search_tooltips(hwnd);
            LRESULT(0)
        }
        WindowsAndMessaging::WM_DESTROY => {
            unsafe {
                if let Ok(tooltips) = WindowsAndMessaging::RemovePropW(hwnd, SEARCH_TOOLTIPS) {
                    let _ = WindowsAndMessaging::DestroyWindow(HWND(tooltips.0));
                }
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONUP => {
            let point = ((lparam.0 as i16) as i32, ((lparam.0 >> 16) as i16) as i32);
            handle_search_overlay_click(hwnd, edit, point);
            LRESULT(0)
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The query field.
#[cfg(feature = "terminal-runtime")]
const SEARCH_FIELD: usize = 0;

/// One part of the search card: the field, then its buttons left to right.
#[cfg(feature = "terminal-runtime")]
fn search_control_rect(width: i32, index: usize) -> RECT {
    /// From the right end of the bar; the field has the rest.
    const SPANS: [(i32, i32); 8] = [
        (283, 251),
        (247, 215),
        (211, 179),
        (175, 135),
        (131, 105),
        (103, 77),
        (71, 45),
        (39, 11),
    ];
    let (left, right) = match index.checked_sub(1) {
        Some(control) => {
            let (left, right) = SPANS[control];
            (width - px(left), width - px(right))
        }
        None => (px(12), width - px(289)),
    };
    RECT {
        left,
        top: px(9),
        right,
        bottom: px(37),
    }
}

#[cfg(feature = "terminal-runtime")]
fn paint_search_overlay(hwnd: HWND, edit: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    let chrome = super::terminal_grid::surface_chrome();
    let field = search_control_rect(client.right, SEARCH_FIELD);
    super::chrome::fill_round_rect_aa(
        hdc,
        client,
        px(11),
        blend_rgb(chrome.header, chrome.surface, 70),
    );
    super::chrome::stroke_round_rect_aa(
        hdc,
        client,
        px(11),
        blend_rgb(chrome.separator, chrome.text, 80),
    );
    super::chrome::fill_round_rect_aa(
        hdc,
        field,
        px(8),
        blend_rgb(chrome.surface, chrome.header, 76),
    );
    let state = inline_edit_state(edit);
    if let Some(state) = unsafe { state.as_ref() } {
        let query_rect = RECT {
            left: field.left + px(10),
            right: field.right - px(6),
            ..field
        };
        super::chrome::draw_text_antialiased(
            hdc,
            state.last_search_text.as_deref().unwrap_or_default(),
            query_rect,
            chrome.text,
            windows::Win32::Graphics::Gdi::DT_LEFT,
        );
        for (index, label) in ["Aa", "ab", ".*", "", "↑", "↓", "⌫", "×"]
            .into_iter()
            .enumerate()
        {
            let rect = search_control_rect(client.right, index + 1);
            let options = state.search_options;
            let selected = [options.case_sensitive, options.whole_word, options.regex]
                .get(index)
                .is_some_and(|on| *on);
            if selected {
                super::chrome::fill_round_rect_aa(
                    hdc,
                    rect,
                    px(7),
                    blend_rgb(chrome.text, chrome.surface, 22),
                );
            }
            let text = if index == 3 {
                match (state.search_active, state.search_total) {
                    (Some(active), total) if total > 0 => format!("{}/{}", active + 1, total),
                    (_, 0) => "0/0".to_string(),
                    _ => format!("0/{}", state.search_total),
                }
            } else {
                label.to_string()
            };
            super::chrome::draw_text_antialiased(
                hdc,
                &text,
                rect,
                if selected {
                    chrome.text
                } else {
                    chrome.text_muted
                },
                DT_CENTER,
            );
        }
    }
    unsafe {
        let _ = EndPaint(hwnd, &paint);
    }
}

#[cfg(feature = "terminal-runtime")]
fn handle_search_overlay_click(hwnd: HWND, edit: HWND, point: (i32, i32)) {
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    let hit = (1..9).find(|index| {
        let rect = search_control_rect(client.right, *index);
        point.0 >= rect.left && point.0 < rect.right && point.1 >= rect.top && point.1 < rect.bottom
    });
    let state = inline_edit_state(edit);
    let Some(state) = (unsafe { state.as_mut() }) else {
        return;
    };
    match hit {
        Some(option @ 1..=3) => {
            let options = &mut state.search_options;
            let option = match option {
                1 => &mut options.case_sensitive,
                2 => &mut options.whole_word,
                _ => &mut options.regex,
            };
            *option = !*option;
            notify_search_changed_force(edit, state);
        }
        Some(5) => {
            if let Some(search) = state.search.as_ref() {
                (search.on_navigate)(-1);
            }
        }
        Some(6) => {
            if let Some(search) = state.search.as_ref() {
                (search.on_navigate)(1);
            }
        }
        Some(7) => unsafe {
            let _ = WindowsAndMessaging::SetWindowTextW(edit, w!(""));
            notify_search_changed_force(edit, state);
        },
        Some(8) => {
            finish_inline_edit(edit, false, true);
            return;
        }
        _ => {}
    }
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
        let _ = SetFocus(Some(edit));
    }
}

#[cfg(feature = "terminal-runtime")]
pub(crate) fn update_search_status(host: HWND, status: (Option<usize>, u64)) {
    let host = host.0 as isize;
    lingxia_windows_contract::post_to_window_thread(
        host,
        Box::new(move || {
            let Some(edit) = active_search(HWND(host as *mut _)) else {
                return;
            };
            let state = inline_edit_state(edit);
            if let Some(state) = unsafe { state.as_mut() } {
                state.search_active = status.0;
                state.search_total = status.1;
                if state.search_overlay != 0 {
                    unsafe {
                        let _ =
                            InvalidateRect(Some(HWND(state.search_overlay as *mut _)), None, false);
                    }
                }
            }
        }),
    );
}

/// Close the persistent search popover owned by `host`. Returns whether an
/// active search was handled, so the terminal does not also receive Escape.
#[cfg(feature = "terminal-runtime")]
pub(crate) fn close_search_edit(host: HWND, refocus_host: bool) -> bool {
    let Some(edit) = active_search(host) else {
        return false;
    };
    // Destroying the focused edit would leave the window without keyboard focus.
    let focused = unsafe { GetFocus() } == edit;
    finish_inline_edit(edit, false, refocus_host || focused);
    true
}

/// Supplies the themed colors for an active search edit when its host receives
/// `WM_CTLCOLOREDIT`.
#[cfg(feature = "terminal-runtime")]
pub(crate) fn control_color(edit: HWND, hdc: HDC) -> Option<LRESULT> {
    let state = inline_edit_state(edit);
    let appearance = unsafe { state.as_ref()?.search_appearance.as_ref()? };
    unsafe {
        let _ = SetTextColor(hdc, appearance.foreground);
        let _ = SetBkColor(hdc, appearance.background);
    }
    Some(LRESULT(appearance.brush.0 as isize))
}

#[cfg(feature = "terminal-runtime")]
fn rgb_to_colorref(rgb: u32) -> COLORREF {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    COLORREF(r | (g << 8) | (b << 16))
}

#[cfg(feature = "terminal-runtime")]
fn blend_rgb(foreground: u32, background: u32, foreground_percent: u32) -> u32 {
    let blend = |shift: u32| {
        let foreground = (foreground >> shift) & 0xff;
        let background = (background >> shift) & 0xff;
        ((foreground * foreground_percent + background * (100 - foreground_percent)) / 100) << shift
    };
    blend(16) | blend(8) | blend(0)
}

fn inline_edit_state(hwnd: HWND) -> *mut InlineEditState {
    let raw =
        unsafe { WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA) };
    raw as *mut InlineEditState
}

/// Reads the control's current text.
fn inline_edit_text(hwnd: HWND) -> String {
    unsafe {
        let length = WindowsAndMessaging::GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; length + 1];
        let copied = WindowsAndMessaging::GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied.min(length)])
    }
}

fn notify_search_changed(hwnd: HWND, state: *mut InlineEditState) {
    let text = inline_edit_text(hwnd);
    let changed = unsafe { (*state).last_search_text.as_deref() != Some(text.as_str()) };
    if !changed {
        return;
    }
    unsafe {
        (*state).last_search_text = Some(text.clone());
        if (*state).search_overlay != 0 {
            let _ = InvalidateRect(Some(HWND((*state).search_overlay as *mut _)), None, false);
        }
    }
    if let Some(search) = unsafe { (*state).search.as_ref() } {
        (search.on_change)(text, unsafe { (*state).search_options });
    }
}

#[cfg(feature = "terminal-runtime")]
fn notify_search_changed_force(hwnd: HWND, state: &mut InlineEditState) {
    let text = inline_edit_text(hwnd);
    state.last_search_text = Some(text.clone());
    if let Some(search) = state.search.as_ref() {
        (search.on_change)(text, state.search_options);
    }
    if state.search_overlay != 0 {
        unsafe {
            let _ = InvalidateRect(Some(HWND(state.search_overlay as *mut _)), None, false);
        }
    }
}

/// Ends the edit: commits (unless cancelled), destroys the control, and
/// for keyboard-driven ends, returns focus to the host so terminal input
/// resumes without an extra click. Focus-loss ends leave focus where the
/// user put it.
fn finish_inline_edit(hwnd: HWND, commit: bool, refocus_host: bool) {
    let state = inline_edit_state(hwnd);
    if state.is_null() || unsafe { (*state).finished } {
        return;
    }
    unsafe {
        (*state).finished = true;
    }
    if commit {
        let text = inline_edit_text(hwnd);
        let on_commit = unsafe { (*state).on_commit.as_ref().map(Arc::clone) };
        if let Some(on_commit) = on_commit {
            on_commit(text);
        }
    }
    let on_close = unsafe {
        (*state)
            .search
            .as_ref()
            .map(|search| Arc::clone(&search.on_close))
    };
    if let Some(on_close) = on_close {
        on_close();
    }
    let host = unsafe { (*state).host };
    let overlay = unsafe { (*state).search_overlay };
    unsafe {
        if overlay != 0 {
            let _ = WindowsAndMessaging::DestroyWindow(HWND(overlay as *mut _));
        }
        let _ = WindowsAndMessaging::DestroyWindow(hwnd);
        if refocus_host {
            let _ = SetFocus(Some(HWND(host as *mut _)));
        }
    }
}

/// Subclass procedure of the EDIT child: Enter commits, Esc cancels,
/// focus loss commits; `WM_NCDESTROY` unsubclasses and frees all state.
unsafe extern "system" fn inline_edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state = inline_edit_state(hwnd);
    if state.is_null() {
        return unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let original = unsafe { (*state).original_proc };

    match msg {
        WindowsAndMessaging::WM_KEYDOWN if wparam.0 == VK_RETURN.0 as usize => {
            if let Some(search) = unsafe { (*state).search.as_ref() } {
                let backwards = unsafe {
                    windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                        windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT.0 as i32,
                    ) < 0
                };
                (search.on_navigate)(if backwards { -1 } else { 1 });
                return LRESULT(0);
            }
            finish_inline_edit(hwnd, true, true);
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            finish_inline_edit(hwnd, false, true);
            return LRESULT(0);
        }
        // Ctrl+F in the field selects the query, as it does from the terminal.
        WindowsAndMessaging::WM_KEYDOWN
            if wparam.0 == 0x46
                && unsafe { (*state).search.is_some() }
                && unsafe {
                    windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                        windows::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL.0 as i32,
                    ) < 0
                } =>
        {
            select_all(hwnd);
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_CHAR if wparam.0 == 0x06 => return LRESULT(0),
        // Swallow the translated Enter/Esc characters (message beep).
        WindowsAndMessaging::WM_CHAR if wparam.0 == 0x0d || wparam.0 == 0x1b => {
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_KILLFOCUS => {
            // Search is a persistent popover, not a transient rename field.
            // Clicking the terminal body or one of the overlay's own buttons
            // may move focus away from the EDIT, but must not dismiss it.
            if unsafe { (*state).search.is_some() } {
                return unsafe { call_original(original, hwnd, msg, wparam, lparam) };
            }
            finish_inline_edit(hwnd, true, false);
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_NCDESTROY => {
            let state = unsafe { Box::from_raw(state) };
            #[cfg(feature = "terminal-runtime")]
            if let Some(appearance) = state.search_appearance.as_ref() {
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(appearance.brush.0));
                }
            }
            unsafe {
                WindowsAndMessaging::SetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA, 0);
                WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    WindowsAndMessaging::GWLP_WNDPROC,
                    state.original_proc,
                );
            }
            // Forget the edit (only if this control is still the host's
            // registered one) and repaint the chrome underneath it.
            let host = HWND(state.host as *mut _);
            {
                let mut edits = active_edits();
                let key = (state.host, state.slot);
                if edits
                    .get(&key)
                    .is_some_and(|(edit, _)| *edit == hwnd.0 as isize)
                {
                    edits.remove(&key);
                }
            }
            unsafe {
                let _ = InvalidateRect(Some(host), None, false);
            }
            return unsafe { call_original(original, hwnd, msg, wparam, lparam) };
        }
        _ => {}
    }
    let result = unsafe { call_original(original, hwnd, msg, wparam, lparam) };
    // The original EDIT proc may destroy the control for messages we do not
    // own. Never dereference its userdata after that teardown.
    if msg == WindowsAndMessaging::WM_NCDESTROY || inline_edit_state(hwnd) != state {
        return result;
    }
    let text_may_have_changed = matches!(
        msg,
        WindowsAndMessaging::WM_CHAR
            | WindowsAndMessaging::WM_KEYUP
            | WindowsAndMessaging::WM_PASTE
            | WindowsAndMessaging::WM_CUT
            | WindowsAndMessaging::WM_CLEAR
            | WindowsAndMessaging::WM_UNDO
    );
    if text_may_have_changed && unsafe { (*state).search.is_some() } {
        notify_search_changed(hwnd, state);
    }
    result
}

/// Calls the EDIT class procedure captured at subclass time.
unsafe fn call_original(
    original: isize,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let proc: WNDPROC = unsafe { std::mem::transmute(original) };
    unsafe { WindowsAndMessaging::CallWindowProcW(proc, hwnd, msg, wparam, lparam) }
}

#[cfg(all(test, feature = "terminal-runtime"))]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::core::BOOL;

    fn tooltip_windows() -> usize {
        unsafe extern "system" fn count(window: HWND, found: LPARAM) -> BOOL {
            let mut class = [0u16; 32];
            let length = unsafe { WindowsAndMessaging::GetClassNameW(window, &mut class) };
            if String::from_utf16_lossy(&class[..length as usize]) == "tooltips_class32" {
                unsafe { *(found.0 as *mut usize) += 1 };
            }
            true.into()
        }
        let mut found = 0usize;
        unsafe {
            let _ = WindowsAndMessaging::EnumThreadWindows(
                GetCurrentThreadId(),
                Some(count),
                LPARAM(&raw mut found as isize),
            );
        }
        found
    }

    fn host_window() -> HWND {
        unsafe {
            WindowsAndMessaging::CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR::null(),
                WindowsAndMessaging::WS_POPUP,
                0,
                0,
                420,
                60,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap()
    }

    #[test]
    fn a_closed_search_leaves_no_tooltip_window_behind() {
        let host = host_window();
        let rect = RECT {
            right: 408,
            bottom: 46,
            ..Default::default()
        };
        for _ in 0..2 {
            let overlay = create_search_overlay(host, HWND::default(), rect).unwrap();
            assert_eq!(tooltip_windows(), 1);
            unsafe { WindowsAndMessaging::DestroyWindow(overlay) }.unwrap();
            assert_eq!(tooltip_windows(), 0);
        }
        unsafe { WindowsAndMessaging::DestroyWindow(host) }.unwrap();
    }

    #[test]
    fn the_hints_of_the_search_bar_stay_on_their_buttons() {
        let host = host_window();
        let _scale = crate::dpi::enter_window_message(host);
        let rect = RECT {
            right: 408,
            bottom: 46,
            ..Default::default()
        };
        let overlay = create_search_overlay(host, HWND::default(), rect).unwrap();
        let hints = || {
            let tooltips = unsafe { WindowsAndMessaging::GetPropW(overlay, SEARCH_TOOLTIPS) };
            search_tools(overlay)
                .map(|mut tool| {
                    tool.rect = RECT::default();
                    unsafe {
                        WindowsAndMessaging::SendMessageW(
                            HWND(tooltips.0),
                            windows::Win32::UI::Controls::TTM_GETTOOLINFOW,
                            None,
                            Some(LPARAM(&raw mut tool as isize)),
                        );
                    }
                    (tool.uId, tool.rect)
                })
                .collect::<Vec<_>>()
        };
        let buttons =
            |width| [1, 2, 3, 5, 6, 7, 8].map(|index| (index, search_control_rect(width, index)));
        assert_eq!(hints(), buttons(408));
        unsafe {
            WindowsAndMessaging::SetWindowPos(
                overlay,
                None,
                0,
                0,
                330,
                46,
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_NOZORDER,
            )
        }
        .unwrap();
        assert_eq!(hints(), buttons(330));
        unsafe { WindowsAndMessaging::DestroyWindow(host) }.unwrap();
    }
}
