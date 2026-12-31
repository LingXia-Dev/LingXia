//! App-window keyboard input for devtools (`app.keyboard`).
//!
//! Messages reach the focused control without changing foreground focus.
//! The GPU host tracks marked modifiers because injected key events
//! leave GetKeyState unchanged. WebView chords remain best-effort.

use async_trait::async_trait;

use super::Platform;
use super::screenshot::resolve_screenshot_window;
use crate::traits::keyboard::{
    AppKeyboardAction, AppKeyboardModifier, AppKeyboardRequest, AppKeyboardResult, NativeKeyboard,
};

use lingxia_error::Error;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, HKL, MAPVK_VK_TO_VSC, MapVirtualKeyExW, ToUnicodeEx, VIRTUAL_KEY, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_MENU, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VkKeyScanExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    self, GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId, IsWindow, SMTO_ABORTIFHUNG,
    SMTO_BLOCK, SendMessageTimeoutW, SendNotifyMessageW,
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
    let focus = focus_target(window);
    match action {
        AppKeyboardAction::Down { key } | AppKeyboardAction::Up { key } if key == "space" => {
            let target = focus.unwrap_or(HWND(window as *mut _));
            let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(target, None)) };
            let down = matches!(action, AppKeyboardAction::Down { .. });
            let (msg, flags) = key_message(VK_SPACE.0, down, &[], layout);
            // The window's TranslateMessage produces the one WM_CHAR.
            unsafe {
                WindowsAndMessaging::PostMessageW(
                    Some(target),
                    msg,
                    WPARAM(VK_SPACE.0.into()),
                    LPARAM(flags),
                )
            }
            .map_err(|err| Error::internal(format!("PostMessageW failed: {err}")))
        }
        AppKeyboardAction::Down { .. } | AppKeyboardAction::Up { .. } => {
            Err(Error::not_supported("Key down and up need a GPU page"))
        }
        AppKeyboardAction::Type { text, .. } => {
            let target = focus
                .filter(|target| takes_text(*target))
                .ok_or_else(|| Error::not_found("Element not found: no editor has focus"))?;
            for unit in text.encode_utf16() {
                send(target, WindowsAndMessaging::WM_CHAR, unit as usize, 1)?;
            }
            Ok(())
        }
        AppKeyboardAction::Press { key, modifiers } => {
            let target = focus.unwrap_or(HWND(window as *mut _));
            let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(target, None)) };
            let mut mods: Vec<u16> = modifiers.iter().map(|m| modifier_vk(*m)).collect();
            let (vk, character) = resolve_key(key, layout, &mut mods)
                .ok_or_else(|| Error::invalid_arg(format!("unknown key '{key}'")))?;
            for (i, &modifier) in mods.iter().enumerate() {
                key_event(target, modifier, true, &mods[..=i], layout)?;
            }
            key_event(target, vk, true, &mods, layout)?;
            let finish = || {
                if let Some(unit) = character {
                    send(target, WindowsAndMessaging::WM_CHAR, unit as usize, 1)?;
                }
                key_event(target, vk, false, &mods, layout)?;
                for (i, &modifier) in mods.iter().enumerate().rev() {
                    key_event(target, modifier, false, &mods[..i], layout)?;
                }
                Ok(())
            };
            match finish() {
                // Key-down may have dismissed the receiving window.
                Err(_) if !unsafe { IsWindow(Some(target)).as_bool() } => Ok(()),
                result => result,
            }
        }
    }
}

// A GPU page keeps native focus when its editor blurs. WebView2 takes focus on
// its own hidden input window, which must receive the characters directly.
fn takes_text(target: HWND) -> bool {
    use WindowsAndMessaging::{DLGC_WANTCHARS, WM_GETDLGCODE};
    let class = super::gesture::class_of(target);
    if class.starts_with("Chrome_") || class == "LingXiaWebViewSurface" {
        return true;
    }
    let mut code = 0;
    let replied = unsafe {
        SendMessageTimeoutW(
            target,
            WM_GETDLGCODE,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            150,
            Some(&mut code),
        )
    };
    replied.0 != 0 && code & DLGC_WANTCHARS as usize != 0
}

fn focus_target(window: isize) -> Option<HWND> {
    let top = HWND(window as *mut core::ffi::c_void);
    let tid = unsafe { GetWindowThreadProcessId(top, None) };
    if tid != 0 {
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if GetGUIThreadInfo(tid, &mut gti).is_ok() && !gti.hwndFocus.is_invalid() {
                return Some(gti.hwndFocus);
            }
        }
    }
    None
}

/// A reserved `lParam` bit marking automation's keys; the GPU View host reads
/// modifiers from the keys carrying it.
const AUTOMATION_KEY: u32 = 1 << 28;

/// Send a key-down/up for a virtual-key, with a realistic lParam (scan code +
/// transition flags) so key-aware controls accept it. `held` are the modifiers
/// down while it is sent: Alt without Ctrl makes it a system key, as a keyboard does.
fn key_event(target: HWND, vk: u16, down: bool, held: &[u16], layout: HKL) -> Result<(), Error> {
    let (msg, flags) = key_message(vk, down, held, layout);
    send(target, msg, vk as usize, flags)
}

fn key_message(vk: u16, down: bool, held: &[u16], layout: HKL) -> (u32, isize) {
    let scan = unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, Some(layout)) } & 0xFF;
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
    (msg, lparam as isize)
}

// Notifications bypass TranslateMessage, so only the explicit WM_CHAR types.
// Across threads, key-up can follow even when key-down opens a modal loop.
fn send(target: HWND, msg: u32, wparam: usize, lparam: isize) -> Result<(), Error> {
    unsafe { SendNotifyMessageW(target, msg, WPARAM(wparam), LPARAM(lparam)) }
        .map_err(|err| Error::internal(format!("SendNotifyMessageW failed: {err}")))
}

fn modifier_vk(m: AppKeyboardModifier) -> u16 {
    match m {
        // Command has no Windows analogue; map it to Ctrl like the shell does.
        AppKeyboardModifier::Command | AppKeyboardModifier::Control => VK_CONTROL.0,
        AppKeyboardModifier::Shift => VK_SHIFT.0,
        AppKeyboardModifier::Option => VK_MENU.0,
    }
}

fn resolve_key(key: &str, layout: HKL, mods: &mut Vec<u16>) -> Option<(u16, Option<u16>)> {
    let shortcut = mods.contains(&VK_CONTROL.0) || mods.contains(&VK_MENU.0);
    let named: Option<VIRTUAL_KEY> = match key.to_ascii_lowercase().as_str() {
        "return" | "enter" => Some(VK_RETURN),
        "tab" => Some(VK_TAB),
        "escape" | "esc" => Some(VK_ESCAPE),
        "space" => Some(VK_SPACE),
        "backspace" => Some(VK_BACK),
        "delete" | "del" => Some(VK_DELETE),
        "up" => Some(VK_UP),
        "down" => Some(VK_DOWN),
        "left" => Some(VK_LEFT),
        "right" => Some(VK_RIGHT),
        "home" => Some(VK_HOME),
        "end" => Some(VK_END),
        "pageup" => Some(VK_PRIOR),
        "pagedown" => Some(VK_NEXT),
        _ => None,
    };
    if let Some(vk) = named {
        let character = match vk {
            VK_RETURN | VK_TAB | VK_ESCAPE | VK_BACK | VK_SPACE if !shortcut => Some(vk.0),
            _ => None,
        };
        return Some((vk.0, character));
    }
    let mut units = key.encode_utf16();
    let unit = units.next()?;
    if units.next().is_some() {
        return None;
    }
    let scan = unsafe { VkKeyScanExW(unit, layout) };
    if scan == -1 {
        return None;
    }
    let vk = (scan & 0xff) as u16;
    if shortcut {
        return Some((vk, None));
    }
    // AltGr appears in the layout as Ctrl+Alt. Only caller-supplied chords
    // suppress text, so a literal on that layer still emits its own character.
    let shift = mods.contains(&VK_SHIFT.0);
    for (bit, modifier) in [(1, VK_SHIFT), (2, VK_CONTROL), (4, VK_MENU)] {
        if (scan >> 8) & bit != 0 && !mods.contains(&modifier.0) {
            mods.push(modifier.0);
        }
    }
    if !shift || scan & 0x100 != 0 {
        return Some((vk, Some(unit)));
    }
    let mut state = [0u8; 256];
    for &modifier in mods.iter() {
        state[modifier as usize] = 0x80;
    }
    let mut text = [0u16; 4];
    let scan_code = unsafe { MapVirtualKeyExW(vk.into(), MAPVK_VK_TO_VSC, Some(layout)) };
    // Flag 4 leaves the layout's pending dead key untouched.
    let count = unsafe { ToUnicodeEx(vk.into(), scan_code, &state, &mut text, 4, Some(layout)) };
    (count == 1).then_some((vk, Some(text[0])))
}

#[test]
fn keys_follow_focus_into_an_owned_window_and_type_once() {
    use WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetWindowTextW, MSG, PM_REMOVE,
        PeekMessageW, TranslateMessage, WINDOW_EX_STYLE, WS_CHILD, WS_POPUP, WS_VISIBLE,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::core::w;

    unsafe extern "system" fn dismiss(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _: usize,
        _: usize,
    ) -> windows::Win32::Foundation::LRESULT {
        if msg == WindowsAndMessaging::WM_KEYDOWN {
            let _ = unsafe { DestroyWindow(hwnd) };
            return windows::Win32::Foundation::LRESULT(0);
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    // SendNotifyMessageW calls the window procedure directly on its own thread.
    unsafe {
        let create = |class, style, parent| {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                None,
                style,
                0,
                0,
                100,
                50,
                parent,
                None,
                None,
                None,
            )
            .unwrap()
        };
        let owner = create(w!("STATIC"), WS_POPUP, None);
        let popup = create(w!("STATIC"), WS_POPUP, Some(owner));
        let edit = create(w!("EDIT"), WS_CHILD | WS_VISIBLE, Some(popup));
        let window = owner.0 as isize;
        let text = AppKeyboardAction::Type {
            text: "a文".into(),
            raw: false,
        };
        let _ = SetFocus(Some(edit));
        dispatch_key(window, &text).unwrap();
        let press = |key: &str, modifiers| {
            dispatch_key(
                window,
                &AppKeyboardAction::Press {
                    key: key.into(),
                    modifiers,
                },
            )
            .unwrap();
        };
        press("space", vec![]);
        press("left", vec![]);
        let layout = GetKeyboardLayout(0);
        let mut expected = String::from("a文");
        for ch in ['A', '?', '@', '€'] {
            if VkKeyScanExW(ch as u16, layout) != -1 {
                press(&ch.to_string(), vec![]);
                expected.push(ch);
            }
        }
        for (plain, shifted) in [('a', 'A'), ('/', '?')] {
            let base = VkKeyScanExW(plain as u16, layout);
            if base != -1
                && base & 0x100 == 0
                && VkKeyScanExW(shifted as u16, layout) == (base | 0x100)
            {
                press(&plain.to_string(), vec![AppKeyboardModifier::Shift]);
                expected.push(shifted);
            }
        }
        expected.push(' ');
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, Some(edit), 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let mut contents = [0u16; 16];
        let len = GetWindowTextW(edit, &mut contents) as usize;
        assert_eq!(String::from_utf16_lossy(&contents[..len]), expected);
        dispatch_key(
            window,
            &AppKeyboardAction::Down {
                key: "space".into(),
            },
        )
        .unwrap();
        dispatch_key(
            window,
            &AppKeyboardAction::Up {
                key: "space".into(),
            },
        )
        .unwrap();
        for message in [
            WindowsAndMessaging::WM_KEYDOWN,
            WindowsAndMessaging::WM_KEYUP,
        ] {
            assert!(
                PeekMessageW(
                    &mut msg,
                    Some(edit),
                    WindowsAndMessaging::WM_KEYDOWN,
                    WindowsAndMessaging::WM_KEYUP,
                    PM_REMOVE,
                )
                .as_bool()
            );
            assert_eq!(msg.message, message);
            assert_eq!(msg.wParam.0, usize::from(VK_SPACE.0));
            assert_eq!(
                msg.lParam.0 & (1 << 30) != 0,
                message == WindowsAndMessaging::WM_KEYUP
            );
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while PeekMessageW(&mut msg, Some(edit), 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
        expected.push(' ');
        let len = GetWindowTextW(edit, &mut contents) as usize;
        assert_eq!(String::from_utf16_lossy(&contents[..len]), expected);
        assert!(SetWindowSubclass(edit, Some(dismiss), 1, 0).as_bool());
        press("enter", vec![]);
        assert!(!IsWindow(Some(edit)).as_bool());
        let _ = SetFocus(None);
        let error = dispatch_key(window, &text).unwrap_err();
        assert!(error.to_string().contains("no editor has focus"));
        DestroyWindow(owner).unwrap();
    }
}
