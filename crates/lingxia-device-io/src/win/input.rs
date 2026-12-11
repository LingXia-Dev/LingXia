//! Synthetic pointer/keyboard input via SendInput. The cursor is positioned in
//! physical pixels with SetCursorPos (the process is DPI aware), then button /
//! wheel / key events are injected at that position.
//!
//! Windows SendInput is foreground-only. Targeted input is rejected explicitly
//! until a real app-directed backend exists, so callers never receive a false
//! success acknowledgement for an event delivered to the wrong application.

use crate::error::{Error, Result};
use crate::model::{Ack, Modifier, MouseButton};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS,
    MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
    MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9,
    VK_F10, VK_F11, VK_F12, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VkKeyScanW,
};
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

const WHEEL_DELTA: i32 = 120;

fn ensure_target_supported(target: Option<u32>) -> Result<()> {
    if target.is_some() {
        return Err(Error::Unsupported(
            "background --window/--pid input is not supported by the Windows backend; focus the window and omit the target".into(),
        ));
    }
    Ok(())
}

fn send(inputs: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(Error::Failed(
            "SendInput was blocked or partially delivered".into(),
        ))
    }
}

fn set_cursor(x: i32, y: i32) -> Result<()> {
    super::ensure_dpi_aware();
    unsafe { SetCursorPos(x, y) }.map_err(|e| Error::Failed(format!("SetCursorPos failed: {e}")))
}

fn mouse_event(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn button_flags(button: MouseButton) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    match button {
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    }
}

pub fn pointer_move(x: i32, y: i32, target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    set_cursor(x, y)?;
    Ok(Ack::new("pointer.move"))
}

pub fn pointer_down(x: i32, y: i32, button: MouseButton, target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    set_cursor(x, y)?;
    let (down, _) = button_flags(button);
    send(&[mouse_event(down, 0)])?;
    Ok(Ack::new("pointer.down"))
}

pub fn pointer_up(x: i32, y: i32, button: MouseButton, target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    set_cursor(x, y)?;
    let (_, up) = button_flags(button);
    send(&[mouse_event(up, 0)])?;
    Ok(Ack::new("pointer.up"))
}

pub fn pointer_click(
    x: i32,
    y: i32,
    button: MouseButton,
    count: u32,
    target: Option<u32>,
) -> Result<Ack> {
    ensure_target_supported(target)?;
    if count == 0 {
        return Err(Error::Usage("count must be greater than zero".into()));
    }
    set_cursor(x, y)?;
    let (down, up) = button_flags(button);
    for _ in 0..count {
        send(&[mouse_event(down, 0), mouse_event(up, 0)])?;
    }
    Ok(Ack::new("pointer.click"))
}

pub fn pointer_scroll(x: i32, y: i32, dx: i32, dy: i32, target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    set_cursor(x, y)?;
    if dy != 0 {
        send(&[mouse_event(MOUSEEVENTF_WHEEL, dy * WHEEL_DELTA)])?;
    }
    if dx != 0 {
        send(&[mouse_event(MOUSEEVENTF_HWHEEL, dx * WHEEL_DELTA)])?;
    }
    Ok(Ack::new("pointer.scroll"))
}

pub fn pointer_drag(
    fx: i32,
    fy: i32,
    tx: i32,
    ty: i32,
    button: MouseButton,
    target: Option<u32>,
) -> Result<Ack> {
    const STEPS: i32 = 12;
    const STEP_DELAY: std::time::Duration = std::time::Duration::from_millis(16);
    ensure_target_supported(target)?;
    let (down, up) = button_flags(button);
    set_cursor(fx, fy)?;
    send(&[mouse_event(down, 0)])?;
    // Once the button is down, always release it — even if a step fails — so a
    // failure can't leave the mouse button stuck down. The steps are paced:
    // the target coalesces instantaneous moves and could see only the release.
    let result = (|| {
        for i in 1..=STEPS {
            std::thread::sleep(STEP_DELAY);
            let x = fx + (tx - fx) * i / STEPS;
            let y = fy + (ty - fy) * i / STEPS;
            set_cursor(x, y)?;
        }
        std::thread::sleep(STEP_DELAY * 3);
        Ok(())
    })();
    let up_result = send(&[mouse_event(up, 0)]);
    result?;
    up_result?;
    Ok(Ack::new("pointer.drag"))
}

// ------------------------------- keyboard -------------------------------

fn key_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    // The navigation block is the keyboard's extended keys. Sent without the flag they are the
    // numeric keypad's, and Windows lifts Shift around them: Ctrl+Shift+Up arrives as Ctrl+Up.
    let extended = matches!(
        vk,
        VK_UP
            | VK_DOWN
            | VK_LEFT
            | VK_RIGHT
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_LWIN
    );
    let flags = if extended {
        flags | KEYEVENTF_EXTENDEDKEY
    } else {
        flags
    };
    // SAFETY: a pure keyboard-layout lookup.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_input(unit: u16, up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
    } else {
        KEYEVENTF_UNICODE
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn key_type(text: &str, target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    let mut inputs = Vec::new();
    for unit in text.encode_utf16() {
        inputs.push(unicode_input(unit, false));
        inputs.push(unicode_input(unit, true));
    }
    if !inputs.is_empty()
        && let Err(error) = send(&inputs)
    {
        // A partial delivery can stop between a unit's down and its up.
        let ups: Vec<INPUT> = text
            .encode_utf16()
            .map(|unit| unicode_input(unit, true))
            .collect();
        let _ = send(&ups);
        return Err(error);
    }
    Ok(Ack::new("key.type"))
}

fn modifier_vk(m: Modifier) -> VIRTUAL_KEY {
    match m {
        Modifier::Ctrl => VK_CONTROL,
        Modifier::Shift => VK_SHIFT,
        Modifier::Alt => VK_MENU,
        Modifier::Meta => VK_LWIN,
    }
}

/// Resolve a key name to a virtual key. Named keys first, then single printable
/// characters via VkKeyScanW.
fn key_vk(name: &str) -> Result<VIRTUAL_KEY> {
    let lower = name.to_lowercase();
    let vk = match lower.as_str() {
        "return" | "enter" => VK_RETURN,
        "tab" => VK_TAB,
        "escape" | "esc" => VK_ESCAPE,
        "space" => VK_SPACE,
        "delete" | "del" => VK_DELETE,
        "backspace" => VK_BACK,
        // Modifier keys, so `key down/up` can hold them for chords.
        "shift" => VK_SHIFT,
        "ctrl" | "control" => VK_CONTROL,
        "alt" | "option" => VK_MENU,
        "win" | "meta" | "cmd" | "command" => VK_LWIN,
        "capslock" => VK_CAPITAL,
        "insert" | "ins" => VK_INSERT,
        "left" | "arrowleft" => VK_LEFT,
        "right" | "arrowright" => VK_RIGHT,
        "up" | "arrowup" => VK_UP,
        "down" | "arrowdown" => VK_DOWN,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "f1" => VK_F1,
        "f2" => VK_F2,
        "f3" => VK_F3,
        "f4" => VK_F4,
        "f5" => VK_F5,
        "f6" => VK_F6,
        "f7" => VK_F7,
        "f8" => VK_F8,
        "f9" => VK_F9,
        "f10" => VK_F10,
        "f11" => VK_F11,
        "f12" => VK_F12,
        _ => {
            let mut chars = name.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                return Err(Error::Usage(format!("unknown key '{name}'")));
            };
            let scan = unsafe { VkKeyScanW(ch as u16) };
            if scan == -1 {
                return Err(Error::Usage(format!("unmappable key '{name}'")));
            }
            VIRTUAL_KEY((scan & 0xff) as u16)
        }
    };
    Ok(vk)
}

pub fn key_down(name: &str, target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    send(&[key_input(key_vk(name)?, KEYBD_EVENT_FLAGS(0))])?;
    Ok(Ack::new("key.down"))
}

pub fn key_up(name: &str, target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    send(&[key_input(key_vk(name)?, KEYEVENTF_KEYUP)])?;
    Ok(Ack::new("key.up"))
}

pub fn key_press(name: &str, mods: &[Modifier], target: Option<u32>) -> Result<Ack> {
    ensure_target_supported(target)?;
    let vk = key_vk(name)?;
    let mut downs = Vec::new();
    for m in mods {
        downs.push(key_input(modifier_vk(*m), KEYBD_EVENT_FLAGS(0)));
    }
    downs.push(key_input(vk, KEYBD_EVENT_FLAGS(0)));

    // Releases in reverse; always flush these so a partial/blocked SendInput can
    // never strand ctrl/shift/etc held down system-wide.
    let mut ups = vec![key_input(vk, KEYEVENTF_KEYUP)];
    for m in mods.iter().rev() {
        ups.push(key_input(modifier_vk(*m), KEYEVENTF_KEYUP));
    }

    let result = send(&downs).and_then(|_| send(&ups));
    if result.is_err() {
        let _ = send(&ups);
    }
    result?;
    Ok(Ack::new("key.press"))
}

#[cfg(test)]
mod tests {
    use super::key_vk;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_LEFT, VK_RIGHT, VK_UP};

    #[test]
    fn accepts_dom_arrow_key_names() {
        assert_eq!(key_vk("ArrowLeft").unwrap(), VK_LEFT);
        assert_eq!(key_vk("ArrowRight").unwrap(), VK_RIGHT);
        assert_eq!(key_vk("ArrowUp").unwrap(), VK_UP);
        assert_eq!(key_vk("ArrowDown").unwrap(), VK_DOWN);
    }
}
