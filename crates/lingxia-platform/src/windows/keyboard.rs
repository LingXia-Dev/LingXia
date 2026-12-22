//! App-window keyboard input for devtools (`app.keyboard`).
//!
//! Symmetric to the mouse backend: input is injected with `PostMessage` to the
//! target window's focused control (so keys reach WebView2 content and shell
//! chrome alike) rather than `SendInput`, so it works without an interactive
//! desktop or real foreground focus.
//!
//! Posted modifiers never reach the target's `GetKeyState`, so each posted key
//! carries `AUTOMATION_KEY`: the GPU View host tracks the modifiers from it, and
//! its chords are reliable. Elsewhere (WebView content) chords are best-effort.

use async_trait::async_trait;

use super::Platform;
use super::screenshot::resolve_screenshot_window;
use crate::traits::keyboard::{
    AppKeyboardAction, AppKeyboardModifier, AppKeyboardRequest, AppKeyboardResult, NativeKeyboard,
};

use lingxia_error::Error;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_VSC, MapVirtualKeyW, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP, VkKeyScanW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    self, GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId, PostMessageW,
};

#[async_trait]
impl NativeKeyboard for Platform {
    async fn perform_app_keyboard(
        &self,
        request: AppKeyboardRequest,
    ) -> Result<AppKeyboardResult, Error> {
        let hwnd = resolve_screenshot_window(request.window_id.as_deref())?;
        // HWND is not Send; carry the raw handle (no awaits below need it back).
        let window = hwnd.0 as isize;
        let window_id = super::screenshot::window_id_of(window as usize);
        let action_kind = request.action.kind().to_string();
        let modifier_reliability = match &request.action {
            AppKeyboardAction::Press { modifiers, .. } if !modifiers.is_empty() => {
                Some("best_effort".to_string())
            }
            _ => None,
        };
        dispatch_key(window, &request.action)?;
        Ok(AppKeyboardResult {
            window_id,
            action: action_kind,
            modifier_reliability,
        })
    }
}

fn dispatch_key(window: isize, action: &AppKeyboardAction) -> Result<(), Error> {
    let target = focus_target(window);
    match action {
        AppKeyboardAction::Type { text, .. } => {
            for unit in text.encode_utf16() {
                post(target, WindowsAndMessaging::WM_CHAR, unit as usize, 1)?;
            }
            Ok(())
        }
        AppKeyboardAction::Press { key, modifiers } => {
            let (vk, ch) = resolve_key(key)
                .ok_or_else(|| Error::invalid_arg(format!("unknown key '{key}'")))?;
            let mods: Vec<u16> = modifiers.iter().map(|m| modifier_vk(*m)).collect();
            // Modifier downs, key down (+ char), key up, modifier ups (reverse).
            let mut held = Vec::new();
            for &m in &mods {
                held.push(m);
                key_event(target, m, true, &held)?;
            }
            key_event(target, vk, true, &held)?;
            // Ctrl and Alt chords type no text.
            let chorded = held.contains(&VK_CONTROL.0) || held.contains(&VK_MENU.0);
            if let Some(ch) = ch.filter(|_| !chorded) {
                post(target, WindowsAndMessaging::WM_CHAR, ch as usize, 1)?;
            }
            key_event(target, vk, false, &held)?;
            for &m in mods.iter().rev() {
                held.pop();
                key_event(target, m, false, &held)?;
            }
            Ok(())
        }
    }
}

/// The focused control of the target window's GUI thread, falling back to the
/// top-level window when there is no distinct focus.
fn focus_target(window: isize) -> HWND {
    let top = HWND(window as *mut core::ffi::c_void);
    let tid = unsafe { GetWindowThreadProcessId(top, None) };
    if tid != 0 {
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if GetGUIThreadInfo(tid, &mut gti).is_ok() && !gti.hwndFocus.is_invalid() {
                return gti.hwndFocus;
            }
        }
    }
    top
}

/// A reserved `lParam` bit marking automation's keys; the GPU View host reads
/// modifiers from the keys carrying it.
const AUTOMATION_KEY: u32 = 1 << 28;

/// Post a key-down/up for a virtual-key, with a realistic lParam (scan code +
/// transition flags) so key-aware controls accept it. `held` are the modifiers
/// down while it is posted: Alt without Ctrl makes it a system key, as a keyboard does.
fn key_event(target: HWND, vk: u16, down: bool, held: &[u16]) -> Result<(), Error> {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } & 0xFF;
    let mut lparam = (scan << 16) | 1 | AUTOMATION_KEY;
    let system = held.contains(&VK_MENU.0) && !held.contains(&VK_CONTROL.0);
    if system {
        // The context bit: Alt is down.
        lparam |= 1 << 29;
    }
    if !down {
        // Key-up sets the previous-state (30) and transition (31) bits.
        lparam |= (1 << 30) | (1 << 31);
    }
    let msg = match (down, system) {
        (true, false) => WindowsAndMessaging::WM_KEYDOWN,
        (false, false) => WindowsAndMessaging::WM_KEYUP,
        (true, true) => WindowsAndMessaging::WM_SYSKEYDOWN,
        (false, true) => WindowsAndMessaging::WM_SYSKEYUP,
    };
    post(target, msg, vk as usize, lparam as isize)
}

fn post(target: HWND, msg: u32, wparam: usize, lparam: isize) -> Result<(), Error> {
    unsafe {
        PostMessageW(Some(target), msg, WPARAM(wparam), LPARAM(lparam))
            .map_err(|err| Error::internal(format!("PostMessageW failed: {err}")))
    }
}

fn modifier_vk(m: AppKeyboardModifier) -> u16 {
    match m {
        // Command has no Windows analogue; map it to Ctrl like the shell does.
        AppKeyboardModifier::Command | AppKeyboardModifier::Control => VK_CONTROL.0,
        AppKeyboardModifier::Shift => VK_SHIFT.0,
        AppKeyboardModifier::Option => VK_MENU.0,
    }
}

/// Resolve a key name to `(virtual_key, optional_char_to_also_emit)`. Named
/// keys map to their VK; a single character maps via the keyboard layout.
fn resolve_key(key: &str) -> Option<(u16, Option<u16>)> {
    let named: Option<(VIRTUAL_KEY, Option<u16>)> = match key.to_ascii_lowercase().as_str() {
        "return" | "enter" => Some((VK_RETURN, Some(b'\r' as u16))),
        "tab" => Some((VK_TAB, Some(b'\t' as u16))),
        "escape" | "esc" => Some((VK_ESCAPE, Some(0x1B))),
        "space" => Some((VK_SPACE, Some(b' ' as u16))),
        "backspace" => Some((VK_BACK, Some(0x08))),
        "delete" | "del" => Some((VK_DELETE, None)),
        "up" => Some((VK_UP, None)),
        "down" => Some((VK_DOWN, None)),
        "left" => Some((VK_LEFT, None)),
        "right" => Some((VK_RIGHT, None)),
        "home" => Some((VK_HOME, None)),
        "end" => Some((VK_END, None)),
        "pageup" => Some((VK_PRIOR, None)),
        "pagedown" => Some((VK_NEXT, None)),
        _ => None,
    };
    if let Some((vk, ch)) = named {
        return Some((vk.0, ch));
    }
    // Single printable character: derive the VK from the active layout and also
    // emit the character so text fields receive it.
    let mut chars = key.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let scan = unsafe { VkKeyScanW(ch as u16) };
    if scan == -1 {
        return None;
    }
    let vk = (scan & 0xFF) as u16;
    Some((vk, Some(ch as u16)))
}
