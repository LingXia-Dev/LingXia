//! This process's own windows, driven through AppKit on the main queue. Window
//! operations and input aimed at them need no Accessibility grant: AppKit owns
//! the windows, and synthetic events enter the app's own event queue instead of
//! the system's.

use crate::error::{Error, Result};
#[cfg(any(feature = "window", feature = "input"))]
use crate::model::Rect;
#[cfg(feature = "window")]
use crate::model::Window;
#[cfg(feature = "input")]
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
#[cfg(feature = "input")]
use objc2_core_foundation::CGPoint;
#[cfg(feature = "input")]
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventType};
#[cfg(any(feature = "input", feature = "ax"))]
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowAlpha, kCGWindowBounds,
    kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerPID,
};
#[cfg(feature = "window")]
use objc2_foundation::NSSize;
use objc2_foundation::{NSPoint, NSRect, NSString};

#[cfg(feature = "window")]
const NS_WINDOW_STYLE_CLOSABLE: usize = 1 << 1;

pub(super) fn is_own(pid: u32) -> bool {
    pid == std::process::id()
}

/// Run `work` on the main thread, which AppKit requires.
pub(super) fn on_main<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    if unsafe { libc::pthread_main_np() } != 0 {
        return work();
    }
    let mut work = Some(work);
    let mut out = None;
    dispatch2::DispatchQueue::main().exec_sync(|| {
        if let Some(work) = work.take() {
            out = Some(work());
        }
    });
    out.unwrap_or_else(|| {
        Err(Error::Failed(
            "the main thread did not run the window work".into(),
        ))
    })
}

#[cfg(any(feature = "input", feature = "ax"))]
#[derive(Clone, Copy)]
struct HitWindow {
    id: u32,
    pid: u32,
    bounds: Rect,
    always_on_top: bool,
}

/// The topmost window under a global point, when it is this process's: what a physical
/// pointer there would reach.
#[cfg(any(feature = "input", feature = "ax"))]
pub(super) fn window_at(x: i32, y: i32) -> Result<Option<u32>> {
    let option =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(info) = CGWindowListCopyWindowInfo(option, 0) else {
        return Err(Error::Unavailable(
            "CGWindowListCopyWindowInfo failed".into(),
        ));
    };
    let array = (&*info as *const objc2_core_foundation::CFArray).cast::<std::ffi::c_void>();
    let viewer_window = super::current_viewer_window();
    let mut windows = Vec::new();
    unsafe {
        let n = super::cf::array_count(array);
        for z in 0..n {
            let dict = super::cf::array_get(array, z);
            if dict.is_null() {
                continue;
            }
            let layer = super::cf::dict_i64(dict, kCGWindowLayer).unwrap_or(0);
            if layer < 0 {
                continue;
            }
            if super::cf::dict_f64(dict, kCGWindowAlpha).is_some_and(|a| a <= 0.0) {
                continue;
            }
            let Some(number) = super::cf::dict_i64(dict, kCGWindowNumber) else {
                continue;
            };
            let title = super::cf::dict_string(dict, kCGWindowName).unwrap_or_default();
            if super::is_viewer_window(number as u32, viewer_window, &title) {
                continue;
            }
            let Some(bounds) = super::cf::dict_rect(dict, kCGWindowBounds) else {
                continue;
            };
            let rect = super::rect_to(bounds);
            if rect.w <= 0 || rect.h <= 0 {
                continue;
            }
            let pid = super::cf::dict_i64(dict, kCGWindowOwnerPID).unwrap_or(0) as u32;
            windows.push(HitWindow {
                id: number as u32,
                pid,
                bounds: rect,
                always_on_top: layer > 0,
            });
        }
    }
    Ok(own_topmost_at(&windows, x, y, std::process::id()))
}

/// Front to back, the first window containing the point decides. System overlays above
/// the normal layer (the menu bar, the Dock's full-screen layer) let clicks through, so
/// only this process's own count there.
#[cfg(any(feature = "input", feature = "ax"))]
fn own_topmost_at(windows: &[HitWindow], x: i32, y: i32, own: u32) -> Option<u32> {
    let hit = windows.iter().find(|w| {
        let b = &w.bounds;
        !(w.always_on_top && w.pid != own) && x >= b.x && y >= b.y && x < b.x + b.w && y < b.y + b.h
    })?;
    (hit.pid == own).then_some(hit.id)
}

/// The window that takes this process's keyboard input.
#[cfg(feature = "input")]
pub(super) fn key_window() -> Result<u32> {
    on_main(|| unsafe {
        let app = shared_app()?;
        let window = keyboard_target::<Retained<AnyObject>>(
            msg_send![app, modalWindow],
            msg_send![app, keyWindow],
            msg_send![app, mainWindow],
            |window| msg_send![&**window, attachedSheet],
        );
        let Some(window) = window else {
            return Err(Error::NotFound(
                "this app has no key window to take keyboard input".into(),
            ));
        };
        let number: isize = msg_send![&*window, windowNumber];
        Ok(number as u32)
    })
}

#[cfg(feature = "input")]
fn keyboard_target<T>(
    modal: Option<T>,
    key: Option<T>,
    main: Option<T>,
    sheet: impl Fn(&T) -> Option<T>,
) -> Option<T> {
    let mut window = modal.or(key).or(main)?;
    while let Some(child) = sheet(&window) {
        window = child;
    }
    Some(window)
}

unsafe fn shared_app() -> Result<*mut AnyObject> {
    let app: *mut AnyObject = unsafe { msg_send![class!(NSApplication), sharedApplication] };
    if app.is_null() {
        return Err(Error::Unavailable(
            "NSApplication.sharedApplication is unavailable".into(),
        ));
    }
    Ok(app)
}

/// This process's `NSWindow` with the given window number. Main thread only.
unsafe fn ns_window(number: u32) -> Result<*mut AnyObject> {
    let app = unsafe { shared_app()? };
    let windows: *mut AnyObject = unsafe { msg_send![app, windows] };
    let count: usize = unsafe { msg_send![windows, count] };
    for index in 0..count {
        let window: *mut AnyObject = unsafe { msg_send![windows, objectAtIndex: index] };
        let candidate: isize = unsafe { msg_send![window, windowNumber] };
        if candidate == number as isize {
            return Ok(window);
        }
    }
    Err(Error::Stale(format!("window {number} no longer exists")))
}

/// Height of the primary screen, which anchors both coordinate spaces: AppKit's
/// bottom-left and the backend's top-left global points. Main thread only.
unsafe fn primary_height() -> Result<f64> {
    let screens: *mut AnyObject = unsafe { msg_send![class!(NSScreen), screens] };
    let count: usize = unsafe { msg_send![screens, count] };
    if count == 0 {
        return Err(Error::Unavailable("no screen".into()));
    }
    let primary: *mut AnyObject = unsafe { msg_send![screens, objectAtIndex: 0usize] };
    let frame: NSRect = unsafe { msg_send![primary, frame] };
    Ok(frame.size.height)
}

#[cfg(feature = "window")]
unsafe fn top_left_frame(window: *mut AnyObject) -> Result<Rect> {
    let height = unsafe { primary_height()? };
    let frame: NSRect = unsafe { msg_send![window, frame] };
    Ok(Rect {
        x: frame.origin.x.round() as i32,
        y: (height - frame.origin.y - frame.size.height).round() as i32,
        w: frame.size.width.round() as i32,
        h: frame.size.height.round() as i32,
    })
}

/// Tell in-process shells that automation is about to set a window frame, so a
/// pending panel-layout frame restoration does not fight the new geometry. Main thread.
#[cfg(feature = "window")]
unsafe fn notify_mutation() {
    let center: *mut AnyObject = unsafe { msg_send![class!(NSNotificationCenter), defaultCenter] };
    if center.is_null() {
        return;
    }
    let name = NSString::from_str("LingXiaAutomationWindowMutation");
    let _: () = unsafe {
        msg_send![center, postNotificationName: &*name, object: std::ptr::null::<AnyObject>()]
    };
}

/// Run `op` against one of this process's windows and report its frame afterwards.
#[cfg(feature = "window")]
fn with_window(w: &Window, op: impl FnOnce(*mut AnyObject) -> Result<()> + Send) -> Result<Window> {
    let number: u32 = super::parse_window_id(&w.id)?;
    let bounds = on_main(move || unsafe {
        let window = ns_window(number)?;
        op(window)?;
        top_left_frame(window)
    })?;
    Ok(Window {
        bounds,
        ..w.clone()
    })
}

#[cfg(feature = "window")]
pub(super) fn focus(w: &Window) -> Result<Window> {
    let mut out = with_window(w, |window| unsafe {
        let app = shared_app()?;
        let _: () = msg_send![app, activateIgnoringOtherApps: true];
        // `makeMainWindow` asserts when the window refuses main status — a
        // panel such as Quick Look does — and that exception takes the host
        // down. `makeKeyAndOrderFront` orders a window that cannot become key
        // to the front and leaves key alone.
        let can_main: bool = msg_send![window, canBecomeMainWindow];
        if can_main {
            let _: () = msg_send![window, makeMainWindow];
        }
        let _: () = msg_send![window, makeKeyAndOrderFront: std::ptr::null_mut::<AnyObject>()];
        // Activation is cooperative: while another app stays active, only this lifts the
        // window above its windows.
        let _: () = msg_send![window, orderFrontRegardless];
        Ok(())
    })?;
    out.focused = true;
    Ok(out)
}

/// In front of every app's windows at its level, as AXRaise puts another app's window,
/// without activating this app.
#[cfg(feature = "window")]
pub(super) fn raise(w: &Window) -> Result<Window> {
    with_window(w, |window| unsafe {
        let _: () = msg_send![window, orderFrontRegardless];
        Ok(())
    })
}

/// Read and update on the same AppKit turn. The Window Server snapshot can
/// still have the previous size when a move immediately follows a resize.
#[cfg(feature = "window")]
pub(super) fn update_frame(w: &Window, update: impl FnOnce(Rect) -> Rect + Send) -> Result<Window> {
    with_window(w, move |window| unsafe {
        notify_mutation();
        let minimized: bool = msg_send![window, isMiniaturized];
        if minimized {
            let _: () = msg_send![window, deminiaturize: std::ptr::null_mut::<AnyObject>()];
        }
        let rect = update(top_left_frame(window)?);
        let height = primary_height()?;
        let frame = NSRect::new(
            NSPoint::new(rect.x as f64, height - rect.y as f64 - rect.h as f64),
            NSSize::new(rect.w as f64, rect.h as f64),
        );
        let _: () = msg_send![window, setFrame: frame, display: true];
        Ok(())
    })
}

#[cfg(feature = "window")]
pub(super) fn minimize(w: &Window) -> Result<Window> {
    with_window(w, |window| unsafe {
        let _: () = msg_send![window, miniaturize: std::ptr::null_mut::<AnyObject>()];
        Ok(())
    })
}

#[cfg(feature = "window")]
pub(super) fn restore(w: &Window) -> Result<Window> {
    with_window(w, |window| unsafe {
        let _: () = msg_send![window, deminiaturize: std::ptr::null_mut::<AnyObject>()];
        Ok(())
    })
}

/// Close as the title-bar close button does, so `windowShouldClose:` still decides.
#[cfg(feature = "window")]
pub(super) fn close(w: &Window) -> Result<()> {
    let number: u32 = super::parse_window_id(&w.id)?;
    on_main(move || unsafe {
        let window = ns_window(number)?;
        let mask: usize = msg_send![window, styleMask];
        if mask & NS_WINDOW_STYLE_CLOSABLE == 0 {
            return Err(Error::Unsupported("window has no close button".into()));
        }
        let _: () = msg_send![window, performClose: std::ptr::null_mut::<AnyObject>()];
        Ok(())
    })
}

#[cfg(feature = "input")]
fn uptime() -> f64 {
    unsafe {
        let info: *mut AnyObject = msg_send![class!(NSProcessInfo), processInfo];
        msg_send![info, systemUptime]
    }
}

#[cfg(feature = "input")]
/// Post a mouse event at a global point into this app's queue for `window`. The CG and
/// AppKit event types and modifier masks share their raw values.
pub(super) fn post_mouse(
    window: u32,
    kind: u32,
    at: CGPoint,
    click_count: i64,
    flags: u64,
) -> Result<()> {
    on_main(move || unsafe {
        let target = ns_window(window)?;
        let height = primary_height()?;
        let screen = NSPoint::new(at.x, height - at.y);
        let location: NSPoint = msg_send![target, convertPointFromScreen: screen];
        let pressure: f32 = match kind {
            1 | 3 | 25 | 6 | 7 | 27 => 1.0,
            _ => 0.0,
        };
        let event: Option<Retained<AnyObject>> = msg_send![
            class!(NSEvent),
            mouseEventWithType: kind as usize,
            location: location,
            modifierFlags: flags as usize,
            timestamp: uptime(),
            windowNumber: window as isize,
            context: std::ptr::null_mut::<AnyObject>(),
            eventNumber: 0isize,
            clickCount: click_count as isize,
            pressure: pressure
        ];
        let event = event.ok_or_else(|| Error::Failed("could not create a mouse event".into()))?;
        post(&event)
    })
}

#[cfg(feature = "input")]
fn plain_escape(code: u16, flags: CGEventFlags) -> bool {
    let modifiers = CGEventFlags::MaskShift
        | CGEventFlags::MaskControl
        | CGEventFlags::MaskAlternate
        | CGEventFlags::MaskCommand;
    code == 0x35 && !flags.intersects(modifiers)
}

#[cfg(feature = "input")]
fn file_panel_key(class: &objc2::runtime::AnyClass, escape: bool) -> Result<bool> {
    if !std::iter::successors(Some(class), |&class| class.superclass())
        .any(|class| class == class!(NSSavePanel))
    {
        return Ok(false);
    }
    if escape {
        return Ok(true);
    }
    Err(Error::Unsupported(
        "The system draws this file panel, so keystrokes cannot reach it. Press its buttons with `lxdev desktop ax invoke`.".into(),
    ))
}

#[cfg(feature = "input")]
/// Queue a window-bound copy of the key event unless the panel handles it directly.
pub(super) fn post_key(window: u32, event: &CGEvent) -> Result<()> {
    let code = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode);
    let escape = plain_escape(code as u16, CGEvent::flags(Some(event)));
    let release = CGEvent::r#type(Some(event)) == CGEventType::KeyUp;
    let event = event as *const CGEvent as usize;
    on_main(move || unsafe {
        let target = match ns_window(window) {
            // cancel: can remove the panel before the paired release arrives.
            Err(Error::Stale(_)) if escape && release => return Ok(()),
            target => target?,
        };
        if file_panel_key((*target).class(), escape)? {
            if !release {
                let _: () = msg_send![target, cancel: std::ptr::null_mut::<AnyObject>()];
            }
            return Ok(());
        }
        let source: Option<Retained<AnyObject>> =
            msg_send![class!(NSEvent), eventWithCGEvent: event as *const CGEvent];
        let source =
            source.ok_or_else(|| Error::Failed("could not read the keyboard event".into()))?;
        let kind: usize = msg_send![&*source, type];
        let flags: usize = msg_send![&*source, modifierFlags];
        let characters: Option<Retained<NSString>> = msg_send![&*source, characters];
        let ignoring: Option<Retained<NSString>> = msg_send![&*source, charactersIgnoringModifiers];
        let key_code: u16 = msg_send![&*source, keyCode];
        let empty = NSString::from_str("");
        let characters = characters.unwrap_or_else(|| empty.clone());
        let ignoring = ignoring.unwrap_or_else(|| characters.clone());
        let built: Option<Retained<AnyObject>> = msg_send![
            class!(NSEvent),
            keyEventWithType: kind,
            location: NSPoint::new(0.0, 0.0),
            modifierFlags: flags,
            timestamp: uptime(),
            windowNumber: window as isize,
            context: std::ptr::null_mut::<AnyObject>(),
            characters: &*characters,
            charactersIgnoringModifiers: &*ignoring,
            isARepeat: false,
            keyCode: key_code
        ];
        let built = built.ok_or_else(|| Error::Failed("could not create a key event".into()))?;
        post(&built)
    })
}

#[cfg(feature = "input")]
/// Deliver a scroll event built by CoreGraphics at a global point to `window`. AppKit
/// has no constructor that binds a scroll event to a window; one made from a CG event
/// carries no window, and its `locationInWindow` is then its screen location, so the
/// event is placed where that reads as the window-local point and sent to the window.
#[cfg(feature = "input")]
pub(super) fn send_scroll(window: u32, at: CGPoint, event: &CGEvent) -> Result<()> {
    let event = event as *const CGEvent as usize;
    on_main(move || unsafe {
        let target = ns_window(window)?;
        let height = primary_height()?;
        let screen = NSPoint::new(at.x, height - at.y);
        let local: NSPoint = msg_send![target, convertPointFromScreen: screen];
        let cg = &*(event as *const CGEvent);
        CGEvent::set_location(Some(cg), CGPoint::new(local.x, height - local.y));
        let ns: Option<Retained<AnyObject>> =
            msg_send![class!(NSEvent), eventWithCGEvent: event as *const CGEvent];
        let ns = ns.ok_or_else(|| Error::Failed("could not read the scroll event".into()))?;
        let _: () = msg_send![target, sendEvent: &*ns];
        Ok(())
    })
}

/// Queue behind earlier input, as the system queue would deliver it. Main thread.
#[cfg(feature = "input")]
unsafe fn post(event: &AnyObject) -> Result<()> {
    let app = unsafe { shared_app()? };
    let _: () = unsafe { msg_send![app, postEvent: event, atStart: false] };
    Ok(())
}

#[cfg(all(test, any(feature = "input", feature = "ax")))]
mod tests {
    use super::{HitWindow, own_topmost_at};
    use crate::model::Rect;

    #[cfg(feature = "input")]
    #[test]
    fn file_panels_accept_only_unmodified_escape() {
        use super::super::keymap::keycode;
        use super::{CGEventFlags as Flags, file_panel_key, plain_escape};
        use objc2::class;

        let escape = keycode("escape").unwrap();
        let plain = plain_escape(escape, Flags::empty());
        assert!(!file_panel_key(class!(NSPanel), plain).unwrap());
        assert!(!file_panel_key(class!(NSWindow), false).unwrap());
        for panel in [class!(NSSavePanel), class!(NSOpenPanel)] {
            assert!(file_panel_key(panel, plain).unwrap());
            for code in [0, keycode("return").unwrap()] {
                let error = file_panel_key(panel, plain_escape(code, Flags::empty())).unwrap_err();
                assert_eq!(error.code(), crate::ErrorCode::Unsupported);
                assert!(error.to_string().contains("lxdev desktop ax invoke"));
            }
            for flag in [
                Flags::MaskShift,
                Flags::MaskCommand,
                Flags::MaskControl,
                Flags::MaskAlternate,
            ] {
                assert!(file_panel_key(panel, plain_escape(escape, flag)).is_err());
            }
        }
    }

    #[cfg(feature = "input")]
    #[test]
    fn keyboard_follows_the_blocking_dialog_and_its_sheets() {
        use super::keyboard_target;
        let sheet = |id: &u32| match id {
            1 => Some(2),
            2 => Some(3),
            _ => None,
        };
        assert_eq!(keyboard_target(None, None, Some(1), sheet), Some(3));
        assert_eq!(keyboard_target(None, Some(4), Some(1), sheet), Some(4));
        assert_eq!(keyboard_target(Some(5), Some(1), Some(1), sheet), Some(5));
        assert_eq!(keyboard_target(Some(1), Some(4), None, sheet), Some(3));
        assert_eq!(keyboard_target(None, None, None, sheet), None);
    }

    fn window(id: u32, pid: u32, bounds: (i32, i32, i32, i32), on_top: bool) -> HitWindow {
        HitWindow {
            id,
            pid,
            bounds: Rect {
                x: bounds.0,
                y: bounds.1,
                w: bounds.2,
                h: bounds.3,
            },
            always_on_top: on_top,
        }
    }

    #[test]
    fn a_point_reaches_this_process_only_when_its_window_is_on_top() {
        const OWN: u32 = 7;
        let windows = [
            window(1, 99, (0, 0, 1440, 900), true), // the Dock's full-screen layer
            window(2, OWN, (500, 500, 60, 20), true), // this app's floating panel
            window(3, 42, (0, 0, 400, 400), false), // another app, in front
            window(4, OWN, (0, 0, 1000, 800), false),
        ];
        assert_eq!(own_topmost_at(&windows, 600, 600, OWN), Some(4));
        assert_eq!(own_topmost_at(&windows, 510, 505, OWN), Some(2));
        assert_eq!(
            own_topmost_at(&windows, 100, 100, OWN),
            None,
            "another app covers it"
        );
        assert_eq!(
            own_topmost_at(&windows, 1200, 850, OWN),
            None,
            "nothing of ours there"
        );
    }
}
