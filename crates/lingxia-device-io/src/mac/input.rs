//! Synthetic pointer/keyboard input built as `CGEvent`s. Coordinates are global
//! display points with a top-left origin, matching `windows()`.
//!
//! Input that lands in this process's own window — the topmost window under the
//! pointer, or the key window when this app takes the keyboard — enters the app's
//! own event queue and needs no grant. Anything else is posted to the system, which
//! needs the Accessibility permission; a denied post surfaces as `Error::Permission`.
//!
//! Every entry point takes a `target: Option<u32>` pid. When `Some`, events are
//! delivered straight to that process with `CGEventPostToPid` — this drives an
//! app **in the background** without bringing it to the foreground. When `None`,
//! events go to the active session (foreground app), like a physical device.

use super::keymap::keycode;
use super::own;
use crate::error::{Error, Result};
use crate::model::{Ack, Modifier, MouseButton};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventType, CGMouseButton, CGPreflightPostEventAccess, CGScrollEventUnit,
    CGWarpMouseCursorPosition,
};

fn point(x: i32, y: i32) -> CGPoint {
    CGPoint::new(x as f64, y as f64)
}

/// A synthetic HID event source. Events created without a source are rejected by
/// some apps (Calculator, secure fields); a real source makes them behave like
/// physical input.
fn source() -> Option<CFRetained<CGEventSource>> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
}

/// Fail early with a permission error if we cannot post events.
fn ensure_can_post() -> Result<()> {
    if CGPreflightPostEventAccess() {
        Ok(())
    } else {
        Err(Error::Permission(format!(
            "input denied: grant Accessibility to {} in System Settings › Privacy & Security",
            crate::responsible_app()
        )))
    }
}

/// Where a gesture's events go: one of this process's windows, or the system.
#[derive(Clone, Copy)]
enum Route {
    Own(u32),
    System(Option<u32>),
}

/// Route pointer input at a point: to this process's window when it is the one the
/// pointer reaches there, else to the system, which needs the grant.
fn pointer_route(x: i32, y: i32, target: Option<u32>) -> Result<Route> {
    match target {
        Some(pid) if own::is_own(pid) => own::window_at(x, y)?
            .map(Route::Own)
            .ok_or_else(|| Error::NotFound(format!("no window of this app is on top at {x},{y}"))),
        None => match own::window_at(x, y)? {
            Some(window) => Ok(Route::Own(window)),
            None => system(None),
        },
        Some(_) => system(target),
    }
}

/// Route keyboard input: to this process's key window when this app takes it, else
/// to the system, which needs the grant.
fn key_route(target: Option<u32>) -> Result<Route> {
    let pid = target.map(|p| p as i32).or_else(super::frontmost_pid);
    if pid.is_some_and(|pid| own::is_own(pid as u32)) {
        return Ok(Route::Own(own::key_window()?));
    }
    system(target)
}

fn system(target: Option<u32>) -> Result<Route> {
    ensure_can_post()?;
    Ok(Route::System(target))
}

/// Deliver a mouse event: to a specific process when `target` is given (background),
/// otherwise to the HID tap (foreground/active app).
fn post(event: &CGEvent, route: Route) -> Result<()> {
    match route {
        Route::Own(window) => own::post_mouse(
            window,
            CGEvent::r#type(Some(event)).0,
            CGEvent::location(Some(event)),
            CGEvent::integer_value_field(Some(event), CGEventField::MouseEventClickState),
            CGEvent::flags(Some(event)).0,
        ),
        Route::System(Some(pid)) => {
            CGEvent::post_to_pid(pid as i32, Some(event));
            Ok(())
        }
        Route::System(None) => {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
            Ok(())
        }
    }
}

/// Keyboard delivery. With an explicit `target` it goes straight to that pid;
/// otherwise it targets the frontmost app's process directly (more reliable for
/// a short-lived injector than tap routing), falling back to the HID tap.
fn post_key(event: &CGEvent, route: Route) -> Result<()> {
    let target = match route {
        Route::Own(window) => return own::post_key(window, event),
        Route::System(target) => target,
    };
    let pid = target.map(|p| p as i32).or_else(super::frontmost_pid);
    match pid {
        Some(pid) if pid > 0 => CGEvent::post_to_pid(pid, Some(event)),
        _ => CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event)),
    }
    Ok(())
}

/// Keep the process (and the CGEventSource) alive briefly so the WindowServer
/// drains injected events before `lxdev` exits — otherwise a one-shot injector
/// can post a key and die before the event is delivered.
fn flush() {
    std::thread::sleep(std::time::Duration::from_millis(40));
}

fn cg_button(button: MouseButton) -> CGMouseButton {
    match button {
        MouseButton::Left => CGMouseButton::Left,
        MouseButton::Right => CGMouseButton::Right,
        MouseButton::Middle => CGMouseButton::Center,
    }
}

fn down_type(button: MouseButton) -> CGEventType {
    match button {
        MouseButton::Left => CGEventType::LeftMouseDown,
        MouseButton::Right => CGEventType::RightMouseDown,
        MouseButton::Middle => CGEventType::OtherMouseDown,
    }
}

fn up_type(button: MouseButton) -> CGEventType {
    match button {
        MouseButton::Left => CGEventType::LeftMouseUp,
        MouseButton::Right => CGEventType::RightMouseUp,
        MouseButton::Middle => CGEventType::OtherMouseUp,
    }
}

fn drag_type(button: MouseButton) -> CGEventType {
    match button {
        MouseButton::Left => CGEventType::LeftMouseDragged,
        MouseButton::Right => CGEventType::RightMouseDragged,
        MouseButton::Middle => CGEventType::OtherMouseDragged,
    }
}

fn mouse_event(kind: CGEventType, x: i32, y: i32, button: MouseButton, route: Route) -> Result<()> {
    let event = CGEvent::new_mouse_event(source().as_deref(), kind, point(x, y), cg_button(button))
        .ok_or_else(|| Error::Failed("could not create mouse event".into()))?;
    post(&event, route)
}

/// How long a click holds the button. WebKit takes focus on the press only once the
/// web process has seen it, so a release in the same instant leaves the field unfocused.
const CLICK_HOLD: std::time::Duration = std::time::Duration::from_millis(30);

pub fn pointer_move(x: i32, y: i32, target: Option<u32>) -> Result<Ack> {
    let route = pointer_route(x, y, target)?;
    // Warping the OS cursor only makes sense for foreground input; a background
    // target should not hijack the visible cursor.
    if target.is_none() {
        let _ = CGWarpMouseCursorPosition(point(x, y));
    }
    mouse_event(CGEventType::MouseMoved, x, y, MouseButton::Left, route)?;
    flush();
    Ok(Ack::new("pointer.move"))
}

pub fn pointer_down(x: i32, y: i32, button: MouseButton, target: Option<u32>) -> Result<Ack> {
    let route = pointer_route(x, y, target)?;
    mouse_event(down_type(button), x, y, button, route)?;
    flush();
    Ok(Ack::new("pointer.down"))
}

pub fn pointer_up(x: i32, y: i32, button: MouseButton, target: Option<u32>) -> Result<Ack> {
    let route = pointer_route(x, y, target)?;
    mouse_event(up_type(button), x, y, button, route)?;
    flush();
    Ok(Ack::new("pointer.up"))
}

pub fn pointer_click(
    x: i32,
    y: i32,
    button: MouseButton,
    count: u32,
    target: Option<u32>,
) -> Result<Ack> {
    if count == 0 {
        return Err(Error::Usage("count must be greater than zero".into()));
    }
    let route = pointer_route(x, y, target)?;
    // Each successive down/up carries the running click count so the target
    // recognizes double/triple clicks.
    for i in 1..=count {
        let down = CGEvent::new_mouse_event(
            source().as_deref(),
            down_type(button),
            point(x, y),
            cg_button(button),
        )
        .ok_or_else(|| Error::Failed("could not create mouse event".into()))?;
        CGEvent::set_integer_value_field(Some(&down), CGEventField::MouseEventClickState, i as i64);
        post(&down, route)?;
        std::thread::sleep(CLICK_HOLD);
        let up = CGEvent::new_mouse_event(
            source().as_deref(),
            up_type(button),
            point(x, y),
            cg_button(button),
        )
        .ok_or_else(|| Error::Failed("could not create mouse event".into()))?;
        CGEvent::set_integer_value_field(Some(&up), CGEventField::MouseEventClickState, i as i64);
        post(&up, route)?;
    }
    flush();
    Ok(Ack::new("pointer.click"))
}

pub fn pointer_scroll(x: i32, y: i32, dx: i32, dy: i32, target: Option<u32>) -> Result<Ack> {
    let route = pointer_route(x, y, target)?;
    if target.is_none() {
        let _ = CGWarpMouseCursorPosition(point(x, y));
    }
    // Positive dy scrolls content up on macOS; `dy` means "wheel up".
    let event = CGEvent::new_scroll_wheel_event2(
        source().as_deref(),
        CGScrollEventUnit::Line,
        2,
        dy,
        dx,
        0,
    )
    .ok_or_else(|| Error::Failed("could not create scroll event".into()))?;
    CGEvent::set_location(Some(&event), point(x, y));
    match route {
        Route::Own(window) => own::send_scroll(window, point(x, y), &event)?,
        Route::System(_) => post(&event, route)?,
    }
    flush();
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
    // Always the system's: a drag can start AppKit drag-and-drop, which follows the
    // hardware button, so events queued in this app would let it end without a drop.
    let route = system(target)?;
    if target.is_none() {
        let _ = CGWarpMouseCursorPosition(point(fx, fy));
    }
    mouse_event(down_type(button), fx, fy, button, route)?;
    // Once the button is down, always release it — even on a mid-drag failure —
    // so a stuck button can never strand the pointer. The steps are paced and
    // the cursor follows them: AppKit drag sessions track the real cursor and
    // drop a burst of instantaneous drag events.
    let steps = (|| {
        for i in 1..=STEPS {
            std::thread::sleep(STEP_DELAY);
            let x = fx + (tx - fx) * i / STEPS;
            let y = fy + (ty - fy) * i / STEPS;
            if target.is_none() {
                let _ = CGWarpMouseCursorPosition(point(x, y));
            }
            mouse_event(drag_type(button), x, y, button, route)?;
        }
        std::thread::sleep(STEP_DELAY * 3);
        Ok(())
    })();
    let up = mouse_event(up_type(button), tx, ty, button, route);
    steps?;
    up?;
    flush();
    Ok(Ack::new("pointer.drag"))
}

// ------------------------------- keyboard -------------------------------

pub fn key_type(text: &str, target: Option<u32>) -> Result<Ack> {
    let route = key_route(target)?;
    // Type the literal characters via Unicode-string events (keycode 0). This
    // bypasses the keyboard layout and the IME, so CJK/emoji/symbols all work.
    for ch in text.chars() {
        let mut utf16 = [0u16; 2];
        let units = ch.encode_utf16(&mut utf16);
        for &down in &[true, false] {
            let event = CGEvent::new_keyboard_event(source().as_deref(), 0, down)
                .ok_or_else(|| Error::Failed("could not create keyboard event".into()))?;
            unsafe {
                CGEvent::keyboard_set_unicode_string(
                    Some(&event),
                    units.len() as _,
                    units.as_ptr(),
                );
            }
            post_key(&event, route)?;
        }
    }
    flush();
    Ok(Ack::new("key.type"))
}

fn modifier_flag(m: Modifier) -> CGEventFlags {
    match m {
        Modifier::Ctrl => CGEventFlags::MaskControl,
        Modifier::Shift => CGEventFlags::MaskShift,
        Modifier::Alt => CGEventFlags::MaskAlternate,
        Modifier::Meta => CGEventFlags::MaskCommand,
    }
}

fn resolve_key(name: &str) -> Result<u16> {
    keycode(name).ok_or_else(|| Error::Usage(format!("unknown key '{name}'")))
}

pub fn key_down(name: &str, target: Option<u32>) -> Result<Ack> {
    let route = key_route(target)?;
    let code = resolve_key(name)?;
    let event = CGEvent::new_keyboard_event(source().as_deref(), code, true)
        .ok_or_else(|| Error::Failed("could not create keyboard event".into()))?;
    post_key(&event, route)?;
    flush();
    Ok(Ack::new("key.down"))
}

pub fn key_up(name: &str, target: Option<u32>) -> Result<Ack> {
    let route = key_route(target)?;
    let code = resolve_key(name)?;
    let event = CGEvent::new_keyboard_event(source().as_deref(), code, false)
        .ok_or_else(|| Error::Failed("could not create keyboard event".into()))?;
    post_key(&event, route)?;
    flush();
    Ok(Ack::new("key.up"))
}

pub fn key_press(name: &str, mods: &[Modifier], target: Option<u32>) -> Result<Ack> {
    let route = key_route(target)?;
    let code = resolve_key(name)?;
    let mut flags = CGEventFlags::empty();
    for m in mods {
        flags |= modifier_flag(*m);
    }
    let down = CGEvent::new_keyboard_event(source().as_deref(), code, true)
        .ok_or_else(|| Error::Failed("could not create keyboard event".into()))?;
    if !flags.is_empty() {
        CGEvent::set_flags(Some(&down), flags);
    }
    post_key(&down, route)?;
    // A sheet or a file dialog of another app drops a key released in the same moment.
    if let Route::System(_) = route {
        flush();
    }
    let up = CGEvent::new_keyboard_event(source().as_deref(), code, false)
        .ok_or_else(|| Error::Failed("could not create keyboard event".into()))?;
    if !flags.is_empty() {
        CGEvent::set_flags(Some(&up), flags);
    }
    post_key(&up, route)?;
    flush();
    Ok(Ack::new("key.press"))
}
