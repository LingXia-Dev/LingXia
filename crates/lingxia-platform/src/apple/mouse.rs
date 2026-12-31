use super::app::Platform;
use crate::traits::mouse::{AppMouseRequest, AppMouseResult, NativeMouse};
// Mouse synthesis is macOS-only; iOS has no pointer to drive.
#[cfg(target_os = "macos")]
use crate::traits::mouse::{AppMouseAction, AppMouseButton};
use async_trait::async_trait;

use lingxia_error::Error;
#[cfg(target_os = "macos")]
use std::time::Duration;
#[cfg(target_os = "macos")]
use tokio::sync::oneshot;
#[cfg(target_os = "macos")]
use tokio::time::timeout;

#[async_trait]
impl NativeMouse for Platform {
    async fn perform_app_mouse(&self, request: AppMouseRequest) -> Result<AppMouseResult, Error> {
        #[cfg(target_os = "macos")]
        {
            perform_app_mouse_macos(request).await
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = request;
            Err(Error::not_supported(
                "app mouse input is not implemented on this Apple target".to_string(),
            ))
        }
    }
}

#[cfg(target_os = "macos")]
async fn perform_app_mouse_macos(request: AppMouseRequest) -> Result<AppMouseResult, Error> {
    use dispatch2::DispatchQueue;

    const MOUSE_TIMEOUT: Duration = Duration::from_secs(2);

    validate_action(&request.action)?;
    let target_window_number = parse_window_id(request.window_id.as_deref())?;
    let action_kind = request.action.kind();
    let action = request.action;

    let (tx, rx) = oneshot::channel::<Result<String, String>>();

    DispatchQueue::main().exec_async(move || {
        let _ = tx.send(perform_app_mouse_on_main(target_window_number, &action));
    });

    let window_id = match timeout(MOUSE_TIMEOUT, rx).await {
        Ok(Ok(Ok(id))) => id,
        Ok(Ok(Err(err))) => return Err(Error::internal(err)),
        Ok(Err(_)) => {
            return Err(Error::internal(
                "app mouse request was canceled".to_string(),
            ));
        }
        Err(_) => return Err(Error::internal("app mouse timed out".to_string())),
    };

    Ok(AppMouseResult {
        window_id,
        action: action_kind.to_string(),
    })
}

#[cfg(target_os = "macos")]
pub(super) fn parse_window_id(raw: Option<&str>) -> Result<Option<i64>, Error> {
    match raw {
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            Error::invalid_arg(format!(
                "window id must be a numeric NSWindow.windowNumber, got: {value}"
            ))
        }),
        None => Ok(None),
    }
}

#[cfg(target_os = "macos")]
fn validate_point(x: f64, y: f64) -> Result<(), Error> {
    if !x.is_finite() || !y.is_finite() {
        return Err(Error::invalid_arg(
            "mouse coordinates must be finite numbers".to_string(),
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn validate_delta(dx: f64, dy: f64) -> Result<(), Error> {
    if !dx.is_finite() || !dy.is_finite() {
        return Err(Error::invalid_arg(
            "mouse scroll deltas must be finite numbers".to_string(),
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn validate_action(action: &AppMouseAction) -> Result<(), Error> {
    match action {
        AppMouseAction::Move { x, y }
        | AppMouseAction::Down { x, y, .. }
        | AppMouseAction::Up { x, y, .. } => validate_point(*x, *y),
        AppMouseAction::Click {
            x, y, click_count, ..
        } => {
            validate_point(*x, *y)?;
            if *click_count == 0 {
                return Err(Error::invalid_arg(
                    "click_count must be greater than zero".to_string(),
                ));
            }
            Ok(())
        }
        AppMouseAction::Drag {
            from_x,
            from_y,
            to_x,
            to_y,
            ..
        } => {
            validate_point(*from_x, *from_y)?;
            validate_point(*to_x, *to_y)
        }
        AppMouseAction::Scroll { x, y, dx, dy } => {
            validate_point(*x, *y)?;
            validate_delta(*dx, *dy)
        }
    }
}

#[cfg(target_os = "macos")]
fn perform_app_mouse_on_main(
    target_window_number: Option<i64>,
    action: &AppMouseAction,
) -> Result<String, String> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    unsafe {
        let app_class = class!(NSApplication);
        let app: *mut AnyObject = msg_send![app_class, sharedApplication];
        if app.is_null() {
            return Err("NSApplication.sharedApplication is null".to_string());
        }

        let Some(window) = resolve_window(app, target_window_number) else {
            return match target_window_number {
                Some(id) => Err(format!("no NSWindow with windowNumber={} in this app", id)),
                None => Err("no NSWindow available for mouse input".to_string()),
            };
        };
        let window_number: isize = msg_send![window, windowNumber];

        let content_view: *mut AnyObject = msg_send![window, contentView];
        if content_view.is_null() {
            return Err("NSWindow has no contentView".to_string());
        }

        // Events go to the window directly: it needs neither key status nor to be in front.
        dispatch_action(window, window_number, content_view, action)?;

        Ok(window_number.to_string())
    }
}

/// The window that holds the pages, even while a popover or panel (picker,
/// dev mark) is key: geometry and chrome queries, not input.
#[cfg(target_os = "macos")]
pub(super) fn resolve_page_window(
    app: *mut objc2::runtime::AnyObject,
) -> Option<*mut objc2::runtime::AnyObject> {
    use objc2::msg_send;

    let window = resolve_window(app, None)?;
    unsafe {
        let can_be_main: bool = msg_send![window, canBecomeMainWindow];
        if can_be_main {
            return Some(window);
        }
        let main: *mut objc2::runtime::AnyObject = msg_send![app, mainWindow];
        Some(if main.is_null() { window } else { main })
    }
}

/// A developer tool's window, the Runner's Inspector, by the identifier the Runner gives it:
/// input and captures that name no window are meant for the app beside it.
#[cfg(target_os = "macos")]
pub(super) unsafe fn is_tool_window(window: *mut objc2::runtime::AnyObject) -> bool {
    use objc2::msg_send;

    unsafe {
        let identifier: *mut objc2_foundation::NSString = msg_send![window, identifier];
        !identifier.is_null() && (*identifier).to_string() == "lingxia.tool"
    }
}

/// The window numbered `target_window_number`, or without one the app's own: key, main, else
/// the largest shown.
#[cfg(target_os = "macos")]
pub(super) fn resolve_window(
    app: *mut objc2::runtime::AnyObject,
    target_window_number: Option<i64>,
) -> Option<*mut objc2::runtime::AnyObject> {
    use objc2::msg_send;

    unsafe {
        if let Some(requested) = target_window_number {
            let windows: *mut objc2::runtime::AnyObject = msg_send![app, windows];
            if windows.is_null() {
                return None;
            }
            let count: usize = msg_send![windows, count];
            for index in 0..count {
                let candidate: *mut objc2::runtime::AnyObject =
                    msg_send![windows, objectAtIndex: index];
                if candidate.is_null() {
                    continue;
                }
                let number: isize = msg_send![candidate, windowNumber];
                if number as i64 == requested {
                    return Some(candidate);
                }
            }
            return None;
        }

        let mut window: *mut objc2::runtime::AnyObject = msg_send![app, keyWindow];
        if window.is_null() || is_tool_window(window) {
            window = msg_send![app, mainWindow];
        }
        if window.is_null() || is_tool_window(window) {
            window = std::ptr::null_mut();
            // An inactive app has no key or main window; its first window may be
            // a panel such as the dev mark, so take the largest that can be main.
            let windows: *mut objc2::runtime::AnyObject = msg_send![app, windows];
            if !windows.is_null() {
                let count: usize = msg_send![windows, count];
                let mut best = 0.0;
                for index in 0..count {
                    let candidate: *mut objc2::runtime::AnyObject =
                        msg_send![windows, objectAtIndex: index];
                    let visible: bool = msg_send![candidate, isVisible];
                    let can_be_main: bool = msg_send![candidate, canBecomeMainWindow];
                    if !visible || !can_be_main || is_tool_window(candidate) {
                        continue;
                    }
                    let frame: objc2_foundation::NSRect = msg_send![candidate, frame];
                    let area = frame.size.width * frame.size.height;
                    if area > best {
                        best = area;
                        window = candidate;
                    }
                }
                if window.is_null() && count > 0 {
                    window = msg_send![windows, objectAtIndex: 0usize];
                }
            }
        }
        (!window.is_null()).then_some(window)
    }
}

#[cfg(target_os = "macos")]
fn dispatch_action(
    window: *mut objc2::runtime::AnyObject,
    window_number: isize,
    content_view: *mut objc2::runtime::AnyObject,
    action: &AppMouseAction,
) -> Result<(), String> {
    use std::cell::Cell;

    // AppKit does not count injected events in pressedMouseButtons. A move
    // between separate down/up calls must reach the pressed view as a drag.
    thread_local! {
        static HELD: Cell<Option<(isize, AppMouseButton)>> = const { Cell::new(None) };
    }
    match action {
        AppMouseAction::Move { x, y } => {
            let phase = match HELD.get() {
                Some((id, button)) if id == window_number => MousePhase::Drag(button),
                _ => MousePhase::Move,
            };
            post_mouse(window, content_view, *x, *y, phase)
        }
        AppMouseAction::Down { x, y, button } => {
            post_mouse(window, content_view, *x, *y, MousePhase::Down(*button, 1))?;
            HELD.set(Some((window_number, *button)));
            Ok(())
        }
        AppMouseAction::Up { x, y, button } => {
            if HELD.get() == Some((window_number, *button)) {
                HELD.set(None);
            }
            post_mouse(window, content_view, *x, *y, MousePhase::Up(*button, 1))
        }
        AppMouseAction::Click {
            x,
            y,
            button,
            click_count,
        } => {
            // click_count >= 1 is enforced by validate_action
            let count = isize::from(*click_count);
            // Deliver down+up through the app event queue (NSApp dispatch)
            // rather than window.sendEvent: a control hit by the down runs a
            // nested tracking loop that needs the up already queued (else the
            // main thread deadlocks) and reads NSApp.currentEvent, which only
            // the queue dispatch path maintains.
            queue_mouse(
                window,
                content_view,
                *x,
                *y,
                MousePhase::Down(*button, count),
            )?;
            queue_mouse(window, content_view, *x, *y, MousePhase::Up(*button, count))
        }
        AppMouseAction::Drag {
            from_x,
            from_y,
            to_x,
            to_y,
            button,
        } => {
            // Fully queued for the same reasons as Click.
            queue_mouse(
                window,
                content_view,
                *from_x,
                *from_y,
                MousePhase::Down(*button, 1),
            )?;
            queue_mouse(
                window,
                content_view,
                *to_x,
                *to_y,
                MousePhase::Drag(*button),
            )?;
            queue_mouse(
                window,
                content_view,
                *to_x,
                *to_y,
                MousePhase::Up(*button, 1),
            )
        }
        AppMouseAction::Scroll { x, y, dx, dy } => {
            post_scroll(window, content_view, *x, *y, *dx, *dy)
        }
    }
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy)]
pub(super) enum MousePhase {
    Move,
    Down(AppMouseButton, isize),
    Up(AppMouseButton, isize),
    Drag(AppMouseButton),
}

#[cfg(target_os = "macos")]
fn event_type(phase: MousePhase) -> objc2_app_kit::NSEventType {
    use objc2_app_kit::NSEventType;
    match phase {
        MousePhase::Move => NSEventType::MouseMoved,
        MousePhase::Down(AppMouseButton::Left, _) => NSEventType::LeftMouseDown,
        MousePhase::Down(AppMouseButton::Right, _) => NSEventType::RightMouseDown,
        MousePhase::Down(AppMouseButton::Middle, _) => NSEventType::OtherMouseDown,
        MousePhase::Up(AppMouseButton::Left, _) => NSEventType::LeftMouseUp,
        MousePhase::Up(AppMouseButton::Right, _) => NSEventType::RightMouseUp,
        MousePhase::Up(AppMouseButton::Middle, _) => NSEventType::OtherMouseUp,
        MousePhase::Drag(AppMouseButton::Left) => NSEventType::LeftMouseDragged,
        MousePhase::Drag(AppMouseButton::Right) => NSEventType::RightMouseDragged,
        MousePhase::Drag(AppMouseButton::Middle) => NSEventType::OtherMouseDragged,
    }
}

#[cfg(target_os = "macos")]
fn click_count(phase: MousePhase) -> isize {
    match phase {
        MousePhase::Down(_, count) | MousePhase::Up(_, count) => count,
        MousePhase::Move | MousePhase::Drag(_) => 0,
    }
}

#[cfg(target_os = "macos")]
pub(super) fn content_point_to_window_point(
    content_view: *mut objc2::runtime::AnyObject,
    x: f64,
    y: f64,
) -> Result<objc2_foundation::NSPoint, String> {
    use objc2_app_kit::NSView;
    use objc2_foundation::NSPoint;

    unsafe {
        let view = &*(content_view as *mut NSView);
        let bounds = view.bounds();
        if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
            return Err(format!(
                "contentView has empty bounds {}x{}",
                bounds.size.width, bounds.size.height
            ));
        }
        let local_y = if view.isFlipped() {
            y
        } else {
            bounds.size.height - y
        };
        Ok(view.convertPoint_toView(NSPoint::new(x, local_y), None))
    }
}

/// The `eventNumber` of the mouse events made here and in `gesture.rs`. The SDK knows such a
/// press by it (`AutomationPress.swift`) and leaves the window where it is, where a person's
/// click brings it in front.
#[cfg(target_os = "macos")]
pub(super) const INJECTED_EVENT: isize = 0x4C58;

/// Deliver an event through the target window. Mouse and key events are
/// created with the window's number and window coordinates; a scroll event,
/// made from a CGEvent, carries its window point as its location (see
/// `post_scroll`).
#[cfg(target_os = "macos")]
pub(super) unsafe fn send_event_to_window(
    window: *mut objc2::runtime::AnyObject,
    event: &objc2_app_kit::NSEvent,
) {
    use objc2::msg_send;
    use objc2_app_kit::NSEvent;

    let event_ptr = event as *const NSEvent as *mut objc2::runtime::AnyObject;
    let _: () = msg_send![window, sendEvent: event_ptr];
}

#[cfg(target_os = "macos")]
fn make_mouse_event(
    window: *mut objc2::runtime::AnyObject,
    content_view: *mut objc2::runtime::AnyObject,
    x: f64,
    y: f64,
    phase: MousePhase,
) -> Result<objc2::rc::Retained<objc2_app_kit::NSEvent>, String> {
    let location = content_point_to_window_point(content_view, x, y)?;
    let number: isize = unsafe { objc2::msg_send![window, windowNumber] };
    mouse_event(number, location, 0.0, phase)
}

#[cfg(target_os = "macos")]
pub(super) fn mouse_event(
    number: isize,
    location: objc2_foundation::NSPoint,
    time: f64,
    phase: MousePhase,
) -> Result<objc2::rc::Retained<objc2_app_kit::NSEvent>, String> {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags};
    use objc2_core_graphics::{CGEvent, CGEventField};
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        event_type(phase),
        location,
        NSEventModifierFlags::empty(),
        time,
        number,
        None,
        INJECTED_EVENT,
        click_count(phase),
        if matches!(phase, MousePhase::Up(..)) { 0.0 } else { 1.0 },
    )
    .ok_or("failed to create mouse event")?;
    if matches!(
        phase,
        MousePhase::Down(AppMouseButton::Middle, _)
            | MousePhase::Drag(AppMouseButton::Middle)
            | MousePhase::Up(AppMouseButton::Middle, _)
    ) {
        // AppKit creates OtherMouse events with buttonNumber zero and caches it on the NSEvent.
        let cg = event.CGEvent().ok_or("missing mouse CGEvent")?;
        CGEvent::set_integer_value_field(Some(&cg), CGEventField::MouseEventButtonNumber, 2);
        return NSEvent::eventWithCGEvent(&cg).ok_or_else(|| "failed to set mouse button".into());
    }
    Ok(event)
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn a_middle_drag_keeps_its_button_and_window_through_appkit() {
    use AppMouseButton::Middle;
    use objc2_app_kit::NSEventType;
    use objc2_foundation::NSPoint;
    let at = NSPoint::new(12.0, 35.0);
    for (phase, kind) in [
        (MousePhase::Down(Middle, 1), NSEventType::OtherMouseDown),
        (MousePhase::Drag(Middle), NSEventType::OtherMouseDragged),
        (MousePhase::Up(Middle, 1), NSEventType::OtherMouseUp),
    ] {
        let event = mouse_event(37, at, 1.0, phase).unwrap();
        assert_eq!(event.r#type(), kind);
        assert_eq!(event.buttonNumber(), 2);
        assert_eq!(event.windowNumber(), 37);
        assert_eq!(event.locationInWindow(), at);
        assert_eq!(event.eventNumber(), INJECTED_EVENT);
    }
}

#[cfg(target_os = "macos")]
fn post_mouse(
    window: *mut objc2::runtime::AnyObject,
    content_view: *mut objc2::runtime::AnyObject,
    x: f64,
    y: f64,
    phase: MousePhase,
) -> Result<(), String> {
    let event = make_mouse_event(window, content_view, x, y, phase)?;
    unsafe {
        if matches!(phase, MousePhase::Move) {
            // A move reaches a view through its tracking area, which is live only in the
            // key window under the real pointer: hand it to the page itself, and tell every
            // other page the pointer is not over it.
            use objc2::msg_send;
            use objc2_app_kit::NSEvent;
            let event_ptr = event.as_ref() as *const NSEvent as *mut objc2::runtime::AnyObject;
            let hit = gpu_page_at(content_view, event.as_ref());
            let mut pages = Vec::new();
            gpu_pages_under(content_view, &mut pages);
            for page in pages {
                if Some(page) != hit {
                    let _: () = msg_send![page, mouseExited: event_ptr];
                }
            }
            if let Some(page) = hit {
                let _: () = msg_send![page, mouseMoved: event_ptr];
                return Ok(());
            }
        }
        send_event_to_window(window, event.as_ref());
    }
    Ok(())
}

/// The GPU page view under the event's location, if that is what it hits.
#[cfg(target_os = "macos")]
unsafe fn gpu_page_at(
    content_view: *mut objc2::runtime::AnyObject,
    event: &objc2_app_kit::NSEvent,
) -> Option<*mut objc2::runtime::AnyObject> {
    unsafe { view_at(content_view, event.locationInWindow()).filter(|&hit| is_gpu_page(hit)) }
}

/// The view under window point `location` in `content_view`'s tree: what a real event there
/// reaches.
#[cfg(target_os = "macos")]
pub(super) unsafe fn view_at(
    content_view: *mut objc2::runtime::AnyObject,
    location: objc2_foundation::NSPoint,
) -> Option<*mut objc2::runtime::AnyObject> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSPoint;
    unsafe {
        // `hitTest:` takes a point in the superview's coordinates.
        let superview: *mut AnyObject = msg_send![content_view, superview];
        let point: NSPoint = if superview.is_null() {
            location
        } else {
            msg_send![superview, convertPoint: location, fromView: std::ptr::null::<AnyObject>()]
        };
        let hit: *mut AnyObject = msg_send![content_view, hitTest: point];
        (!hit.is_null()).then_some(hit)
    }
}

#[cfg(target_os = "macos")]
unsafe fn is_gpu_page(view: *mut objc2::runtime::AnyObject) -> bool {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    unsafe {
        let class: *const AnyObject = msg_send![view, className];
        let name: *const std::ffi::c_char = msg_send![class, UTF8String];
        !name.is_null()
            && std::ffi::CStr::from_ptr(name)
                .to_bytes()
                .ends_with(b"GpuPageView")
    }
}

/// Every GPU page view in `view`'s tree.
#[cfg(target_os = "macos")]
unsafe fn gpu_pages_under(
    view: *mut objc2::runtime::AnyObject,
    found: &mut Vec<*mut objc2::runtime::AnyObject>,
) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    unsafe {
        if is_gpu_page(view) {
            return found.push(view);
        }
        let subviews: *mut AnyObject = msg_send![view, subviews];
        let count: usize = msg_send![subviews, count];
        for index in 0..count {
            gpu_pages_under(msg_send![subviews, objectAtIndex: index], found);
        }
    }
}

/// Enqueue the event in the app event queue (`postEvent:atStart:NO`) instead
/// of delivering it synchronously, so a nested mouse-tracking loop started by
/// an earlier down can consume it.
#[cfg(target_os = "macos")]
fn queue_mouse(
    window: *mut objc2::runtime::AnyObject,
    content_view: *mut objc2::runtime::AnyObject,
    x: f64,
    y: f64,
    phase: MousePhase,
) -> Result<(), String> {
    use objc2::msg_send;
    use objc2_app_kit::NSEvent;

    let event = make_mouse_event(window, content_view, x, y, phase)?;
    unsafe {
        let event_ptr = event.as_ref() as *const NSEvent as *mut objc2::runtime::AnyObject;
        let app: *mut objc2::runtime::AnyObject =
            msg_send![objc2::class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, postEvent: event_ptr, atStart: false];
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn post_scroll(
    window: *mut objc2::runtime::AnyObject,
    content_view: *mut objc2::runtime::AnyObject,
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
) -> Result<(), String> {
    use objc2_app_kit::{NSEvent, NSView};
    use objc2_core_foundation::CGPoint;
    use objc2_core_graphics::{CGDisplayBounds, CGEvent, CGMainDisplayID, CGScrollEventUnit};

    let window_point = content_point_to_window_point(content_view, x, y)?;

    unsafe {
        let view = &*(content_view as *mut NSView);
        view.window()
            .ok_or_else(|| "contentView is not attached to a window".to_string())?;
        // An NSEvent made from a CGEvent has no window, so AppKit reports its
        // screen location as `locationInWindow`. Place it at the window point
        // (flipped to CoreGraphics' top-left origin) so the window's hit test
        // lands where the caller asked.
        let main_display_height = CGDisplayBounds(CGMainDisplayID()).size.height;
        let cg_point = CGPoint {
            x: window_point.x,
            y: main_display_height - window_point.y,
        };

        let event = CGEvent::new_scroll_wheel_event2(
            None,
            CGScrollEventUnit::Pixel,
            2,
            (-dy).round() as i32,
            (-dx).round() as i32,
            0,
        )
        .ok_or_else(|| "failed to create scroll event".to_string())?;
        CGEvent::set_location(Some(event.as_ref()), cg_point);

        let ns_event = NSEvent::eventWithCGEvent(event.as_ref())
            .ok_or_else(|| "failed to convert scroll event".to_string())?;
        // The view under the point takes the wheel, as AppKit routes a real one: `sendEvent:`
        // routes a synthesized, windowless scroll by its own rules, which missed a `<webview>`
        // showing through a GPU page.
        match view_at(content_view, window_point) {
            Some(view) => {
                let event = ns_event.as_ref() as *const NSEvent as *mut objc2::runtime::AnyObject;
                let _: () = objc2::msg_send![view, scrollWheel: event];
            }
            None => send_event_to_window(window, ns_event.as_ref()),
        }
    }

    Ok(())
}
