use super::app::Platform;
use crate::traits::keyboard::{AppKeyboardRequest, AppKeyboardResult, NativeKeyboard};
// Keyboard synthesis is macOS-only; iOS has no hardware keyboard to drive.
#[cfg(target_os = "macos")]
use crate::traits::keyboard::{AppKeyboardAction, AppKeyboardModifier};
use async_trait::async_trait;

use lingxia_error::Error;
#[cfg(target_os = "macos")]
use std::time::Duration;
#[cfg(target_os = "macos")]
use tokio::sync::oneshot;
#[cfg(target_os = "macos")]
use tokio::time::timeout;

#[async_trait]
impl NativeKeyboard for Platform {
    async fn perform_app_keyboard(
        &self,
        request: AppKeyboardRequest,
    ) -> Result<AppKeyboardResult, Error> {
        #[cfg(target_os = "macos")]
        {
            perform_app_keyboard_macos(request).await
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = request;
            Err(Error::not_supported(
                "app keyboard input is not implemented on this Apple target".to_string(),
            ))
        }
    }
}

#[cfg(target_os = "macos")]
async fn perform_app_keyboard_macos(
    request: AppKeyboardRequest,
) -> Result<AppKeyboardResult, Error> {
    use super::mouse::parse_window_id;
    use dispatch2::DispatchQueue;

    const KEYBOARD_TIMEOUT: Duration = Duration::from_secs(2);

    let target_window_number = parse_window_id(request.window_id.as_deref())?;
    let action_kind = request.action.kind();
    let modifier_reliability = match &request.action {
        AppKeyboardAction::Press { modifiers, .. } if !modifiers.is_empty() => {
            Some("native".to_string())
        }
        _ => None,
    };
    let action = request.action;
    let (tx, rx) = oneshot::channel();

    DispatchQueue::main().exec_async(move || {
        let _ = tx.send(perform_app_keyboard_on_main(target_window_number, &action));
    });

    let window_id = match timeout(KEYBOARD_TIMEOUT, rx).await {
        Ok(Ok(result)) => result?,
        Ok(Err(_)) => {
            return Err(Error::internal(
                "app keyboard request was canceled".to_string(),
            ));
        }
        Err(_) => {
            return Err(Error::internal("app keyboard timed out".to_string()));
        }
    };

    Ok(AppKeyboardResult {
        window_id,
        action: action_kind.to_string(),
        modifier_reliability,
    })
}

#[cfg(target_os = "macos")]
fn perform_app_keyboard_on_main(
    target_window_number: Option<i64>,
    action: &AppKeyboardAction,
) -> Result<String, Error> {
    use super::mouse::resolve_window;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    unsafe {
        let app_class = class!(NSApplication);
        let app: *mut AnyObject = msg_send![app_class, sharedApplication];
        if app.is_null() {
            return Err(Error::internal("NSApplication.sharedApplication is null"));
        }

        let Some(window) = resolve_window(app, target_window_number) else {
            return Err(Error::internal(match target_window_number {
                Some(id) => format!("no NSWindow with windowNumber={} in this app", id),
                None => "no NSWindow available for keyboard input".to_string(),
            }));
        };
        let window_number: isize = msg_send![window, windowNumber];
        if cancel_file_panel((*window).class(), action)? {
            let _: () = msg_send![window, cancel: std::ptr::null_mut::<AnyObject>()];
            return Ok(window_number.to_string());
        }

        // Restore another app's activation without undoing a shortcut that hid this app.
        let active: bool = msg_send![app, isActive];
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let previous: *mut AnyObject = msg_send![workspace, frontmostApplication];
        let _: () = msg_send![window, makeKeyWindow];
        let result = dispatch_action(window, action);
        let current: *mut AnyObject = msg_send![workspace, frontmostApplication];
        if !active && !previous.is_null() && current != previous {
            let _: bool = msg_send![previous, activateWithOptions: 0usize];
        }
        result?;

        Ok(window_number.to_string())
    }
}

#[cfg(target_os = "macos")]
fn cancel_file_panel(
    class: &objc2::runtime::AnyClass,
    action: &AppKeyboardAction,
) -> Result<bool, Error> {
    // Open and Save panels have a remote first responder that cannot receive local events.
    if !std::iter::successors(Some(class), |&class| class.superclass())
        .any(|class| class == objc2::class!(NSSavePanel))
    {
        return Ok(false);
    }
    match action {
        AppKeyboardAction::Press { key, modifiers }
            if modifiers.is_empty() && matches!(named_key(key), Ok((_, "\u{1b}"))) =>
        {
            Ok(true)
        }
        _ => Err(Error::not_supported(
            "The system draws this file panel, so keystrokes cannot reach it. Press its buttons with `lxdev desktop ax invoke`.",
        )),
    }
}

#[cfg(target_os = "macos")]
fn dispatch_action(
    window: *mut objc2::runtime::AnyObject,
    action: &AppKeyboardAction,
) -> Result<(), Error> {
    use objc2_app_kit::NSEventModifierFlags;

    match action {
        AppKeyboardAction::Down { key } | AppKeyboardAction::Up { key } if key == "space" => {
            use objc2::msg_send;
            let down = matches!(action, AppKeyboardAction::Down { .. });
            let number: isize = unsafe { msg_send![window, windowNumber] };
            let event = space_event(number, down)?;
            // The application's event queue also reaches local key-up monitors.
            unsafe {
                let app: *mut objc2::runtime::AnyObject =
                    msg_send![objc2::class!(NSApplication), sharedApplication];
                let _: () = msg_send![app, postEvent: &*event, atStart: false];
            }
            Ok(())
        }
        AppKeyboardAction::Down { .. } | AppKeyboardAction::Up { .. } => {
            Err(Error::not_supported("Key down and up need a GPU page"))
        }
        AppKeyboardAction::Type { text, raw: true } => {
            post_key(window, 0, text, NSEventModifierFlags::empty(), true)?;
            post_key(window, 0, text, NSEventModifierFlags::empty(), false)
        }
        AppKeyboardAction::Type { text, raw: false } => {
            let layout = layout::keys();
            let mut buffer = [0u8; 4];
            for ch in text.chars() {
                match layout.get(&ch) {
                    Some(&(code, shift)) => {
                        post_layout_key(window, code, ch, shift, true)?;
                        post_layout_key(window, code, ch, shift, false)?;
                    }
                    // Not on the keyboard (CJK, emoji): delivered as its text.
                    None => {
                        let text = ch.encode_utf8(&mut buffer);
                        post_key(window, 0, text, NSEventModifierFlags::empty(), true)?;
                        post_key(window, 0, text, NSEventModifierFlags::empty(), false)?;
                    }
                }
            }
            Ok(())
        }
        AppKeyboardAction::Press { key, modifiers } => {
            let (key_code, characters, flags) =
                resolve_press(key, modifiers).map_err(Error::invalid_arg)?;
            post_key(window, key_code, &characters, flags, true)?;
            post_key(window, key_code, &characters, flags, false)
        }
    }
}

/// Maps a key name to its macOS virtual keycode and the character it emits
/// (so `insertText:`/key bindings on the focused control fire correctly).
#[cfg(target_os = "macos")]
fn named_key(name: &str) -> Result<(u16, &'static str), String> {
    Ok(match name.to_ascii_lowercase().as_str() {
        "return" | "enter" => (36, "\r"),
        "tab" => (48, "\t"),
        "escape" | "esc" => (53, "\u{1b}"),
        "delete" | "backspace" => (51, "\u{7f}"),
        "space" => (49, " "),
        "left" => (123, "\u{f702}"),
        "right" => (124, "\u{f703}"),
        "down" => (125, "\u{f701}"),
        "up" => (126, "\u{f700}"),
        "home" => (115, "\u{f729}"),
        "end" => (119, "\u{f72b}"),
        "pageup" => (116, "\u{f72c}"),
        "pagedown" => (121, "\u{f72d}"),
        other => return Err(format!("unknown key name: {other}")),
    })
}

#[cfg(target_os = "macos")]
fn resolve_press(
    key: &str,
    modifiers: &[AppKeyboardModifier],
) -> Result<(u16, String, objc2_app_kit::NSEventModifierFlags), String> {
    use objc2_app_kit::NSEventModifierFlags as Flags;

    let mut flags = modifier_flags(modifiers);
    let mut chars = key.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        let layout = layout::keys();
        let ch = if modifiers.is_empty() {
            ch
        } else {
            ch.to_ascii_lowercase()
        };
        let &(code, shift) = layout
            .get(&ch)
            .ok_or_else(|| format!("unknown key name: {key}"))?;
        if shift {
            flags |= Flags::Shift;
        }
        let ch = if flags.contains(Flags::Shift) {
            layout
                .iter()
                .find_map(|(&c, &k)| (k == (code, true)).then_some(c))
                .unwrap_or(ch)
        } else {
            ch
        };
        return Ok((code, ch.to_string(), flags));
    }
    let (code, text) = named_key(key)?;
    let text = if code == 48 && flags.contains(Flags::Shift) {
        "\u{19}"
    } else {
        text
    };
    Ok((code, text.to_owned(), flags))
}

#[cfg(target_os = "macos")]
fn modifier_flags(modifiers: &[AppKeyboardModifier]) -> objc2_app_kit::NSEventModifierFlags {
    use objc2_app_kit::NSEventModifierFlags;

    let mut flags = NSEventModifierFlags::empty();
    for modifier in modifiers {
        flags |= match modifier {
            AppKeyboardModifier::Command => NSEventModifierFlags::Command,
            AppKeyboardModifier::Shift => NSEventModifierFlags::Shift,
            AppKeyboardModifier::Option => NSEventModifierFlags::Option,
            AppKeyboardModifier::Control => NSEventModifierFlags::Control,
        };
    }
    flags
}

#[cfg(target_os = "macos")]
fn space_event(
    number: isize,
    down: bool,
) -> Result<objc2::rc::Retained<objc2_app_kit::NSEvent>, Error> {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_foundation::{NSPoint, NSString};
    let (code, text) = named_key("space").map_err(Error::invalid_arg)?;
    let chars = NSString::from_str(text);
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        if down { NSEventType::KeyDown } else { NSEventType::KeyUp },
        NSPoint::new(0.0, 0.0), NSEventModifierFlags::empty(), 0.0, number, None, &chars, &chars, false, code,
    ).ok_or_else(|| Error::internal("failed to create key event"))
}

#[cfg(target_os = "macos")]
fn post_key(
    window: *mut objc2::runtime::AnyObject,
    key_code: u16,
    characters: &str,
    modifiers: objc2_app_kit::NSEventModifierFlags,
    is_down: bool,
) -> Result<(), Error> {
    use super::mouse::send_event_to_window;
    use objc2::msg_send;
    use objc2_app_kit::{NSEvent, NSEventType};
    use objc2_foundation::{NSPoint, NSString};

    unsafe {
        let window_number: isize = msg_send![window, windowNumber];
        let chars = NSString::from_str(characters);
        let event_type = if is_down {
            NSEventType::KeyDown
        } else {
            NSEventType::KeyUp
        };
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            event_type,
            NSPoint::new(0.0, 0.0),
            modifiers,
            0.0,
            window_number,
            None,
            &chars,
            &chars,
            false,
            key_code,
        )
        .ok_or_else(|| Error::internal("failed to create key event"))?;

        // AppKit looks up menu key equivalents in the application before dispatch to the window.
        if modifiers.contains(objc2_app_kit::NSEventModifierFlags::Command) {
            let app: *mut objc2::runtime::AnyObject =
                msg_send![objc2::class!(NSApplication), sharedApplication];
            let _: () = msg_send![app, sendEvent: &*event];
        } else {
            send_event_to_window(window, event.as_ref());
        }
    }

    Ok(())
}

/// A real key: its virtual key code and, as a keyboard would, its characters,
/// so the focused view's input context (an IME) handles it.
#[cfg(target_os = "macos")]
fn post_layout_key(
    window: *mut objc2::runtime::AnyObject,
    code: u16,
    ch: char,
    shift: bool,
    is_down: bool,
) -> Result<(), Error> {
    use objc2_app_kit::NSEvent;
    use objc2_core_graphics::{CGEvent, CGEventFlags};

    let event = CGEvent::new_keyboard_event(None, code, is_down)
        .ok_or_else(|| Error::internal("failed to create key event"))?;
    let flags = if shift {
        CGEventFlags::MaskShift
    } else {
        CGEventFlags::empty()
    };
    CGEvent::set_flags(Some(&event), flags);
    let mut units = [0u16; 2];
    let units = ch.encode_utf16(&mut units);
    unsafe {
        CGEvent::keyboard_set_unicode_string(Some(&event), units.len() as _, units.as_ptr());
        let ns = NSEvent::eventWithCGEvent(&event)
            .ok_or_else(|| Error::internal("failed to convert key event"))?;
        super::mouse::send_event_to_window(window, ns.as_ref());
    }
    Ok(())
}

/// The current keyboard layout, reversed: which key (and shift) types a character.
/// An input method's layout is its ASCII-capable one (ABC under Pinyin).
#[cfg(target_os = "macos")]
mod layout {
    use std::collections::HashMap;
    use std::ffi::c_void;

    type CopySource = unsafe extern "C" fn() -> *mut c_void;
    type GetProperty = unsafe extern "C" fn(*mut c_void, *const c_void) -> *const c_void;
    type KbdType = unsafe extern "C" fn() -> u8;
    type Translate = unsafe extern "C" fn(
        *const c_void,
        u16,
        u16,
        u32,
        u32,
        u32,
        *mut u32,
        usize,
        *mut usize,
        *mut u16,
    ) -> i32;

    // Text Input Sources live in Carbon, which the host app's link does not name;
    // AppKit has already loaded it, so the symbols resolve at run time.
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const std::ffi::c_char) -> *mut c_void;
        fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
        fn CFRelease(object: *const c_void);
    }
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

    unsafe fn symbol(name: &std::ffi::CStr) -> Option<*mut c_void> {
        let found = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
        (!found.is_null()).then_some(found)
    }

    const KEY_DOWN: u16 = 0;
    const NO_DEAD_KEYS: u32 = 1;
    /// `shiftKey >> 8`, as UCKeyTranslate takes modifier state.
    const SHIFT: u32 = 0x02;

    pub(super) fn keys() -> HashMap<char, (u16, bool)> {
        let mut keys = HashMap::new();
        unsafe {
            let (Some(copy), Some(get), Some(kbd), Some(translate), Some(property)) = (
                symbol(c"TISCopyCurrentKeyboardLayoutInputSource"),
                symbol(c"TISGetInputSourceProperty"),
                symbol(c"LMGetKbdType"),
                symbol(c"UCKeyTranslate"),
                symbol(c"kTISPropertyUnicodeKeyLayoutData"),
            ) else {
                return keys;
            };
            let copy: CopySource = std::mem::transmute(copy);
            let get: GetProperty = std::mem::transmute(get);
            let kbd: KbdType = std::mem::transmute(kbd);
            let translate: Translate = std::mem::transmute(translate);
            let property = *(property as *const *const c_void);
            let source = copy();
            if source.is_null() {
                return keys;
            }
            let data = get(source, property);
            if !data.is_null() {
                let layout = CFDataGetBytePtr(data) as *const c_void;
                let keyboard = u32::from(kbd());
                for shift in [false, true] {
                    for code in 0u16..128 {
                        let mut dead = 0u32;
                        let mut len = 0usize;
                        let mut out = [0u16; 4];
                        let status = translate(
                            layout,
                            code,
                            KEY_DOWN,
                            if shift { SHIFT } else { 0 },
                            keyboard,
                            NO_DEAD_KEYS,
                            &mut dead,
                            out.len(),
                            &mut len,
                            out.as_mut_ptr(),
                        );
                        if status != 0 || len != 1 {
                            continue;
                        }
                        if let Some(Ok(ch)) = char::decode_utf16([out[0]]).next()
                            && !ch.is_control()
                        {
                            keys.entry(ch).or_insert((code, shift));
                        }
                    }
                }
            }
            CFRelease(source);
        }
        keys
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    // The app gets Carbon through AppKit; a test binary has to ask for it.
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {}

    /// The system aborts a process that reads the layout on two threads at once.
    static LAYOUT: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn space_edges_target_the_window_without_repeating() {
        use objc2_app_kit::NSEventType;
        for (down, kind) in [(true, NSEventType::KeyDown), (false, NSEventType::KeyUp)] {
            let event = super::space_event(37, down).unwrap();
            assert_eq!(event.windowNumber(), 37);
            assert_eq!(event.r#type(), kind);
            assert_eq!(event.keyCode(), 49);
            assert_eq!(event.characters().unwrap().to_string(), " ");
            assert!(!event.isARepeat());
        }
    }

    #[test]
    fn only_plain_escape_cancels_open_and_save_panels() {
        use super::{AppKeyboardAction, AppKeyboardModifier, cancel_file_panel};
        use objc2::class;

        let press = |key: &str, modifiers| AppKeyboardAction::Press {
            key: key.into(),
            modifiers,
        };
        let escape = press("Escape", vec![]);
        assert!(!cancel_file_panel(class!(NSPanel), &escape).unwrap());
        assert!(!cancel_file_panel(class!(NSWindow), &press("enter", vec![])).unwrap());
        for panel in [class!(NSSavePanel), class!(NSOpenPanel)] {
            assert!(cancel_file_panel(panel, &escape).unwrap());
            assert!(cancel_file_panel(panel, &press("esc", vec![])).unwrap());
            for action in [
                press("escape", vec![AppKeyboardModifier::Shift]),
                press("enter", vec![]),
                AppKeyboardAction::Type {
                    text: "\u{1b}".into(),
                    raw: true,
                },
                AppKeyboardAction::Type {
                    text: "name".into(),
                    raw: false,
                },
            ] {
                let error = cancel_file_panel(panel, &action).unwrap_err();
                assert_eq!(error.code(), lingxia_error::code::NOT_SUPPORTED);
                assert!(error.message().contains("lxdev desktop ax invoke"));
            }
        }
    }

    #[test]
    fn shortcuts_use_the_current_layout_and_explicit_modifiers() {
        use super::{AppKeyboardModifier::*, resolve_press};
        use objc2_app_kit::NSEventModifierFlags as Flags;

        let _turn = LAYOUT.lock().unwrap();
        let h = super::layout::keys()[&'h'].0;
        assert_eq!(
            resolve_press("H", &[Command]).unwrap(),
            (h, "h".into(), Flags::Command)
        );
        assert_eq!(
            resolve_press("h", &[Shift, Command]).unwrap(),
            (h, "H".into(), Flags::Command | Flags::Shift)
        );
        assert_eq!(
            resolve_press("Tab", &[Shift]).unwrap(),
            (48, "\u{19}".into(), Flags::Shift)
        );
        assert!(resolve_press("unknown", &[Command]).is_err());
    }

    #[test]
    fn the_current_layout_types_letters_and_their_capitals() {
        let _turn = LAYOUT.lock().unwrap();
        let keys = super::layout::keys();
        for ch in 'a'..='z' {
            let (code, shift) = keys[&ch];
            assert!(!shift, "{ch}");
            assert_eq!(keys[&ch.to_ascii_uppercase()], (code, true), "{ch}");
        }
    }
}
