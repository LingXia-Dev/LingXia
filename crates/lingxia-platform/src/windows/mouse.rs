//! App-window mouse input for devtools (`app.mouse`).
//!
//! Input is injected with `PostMessage` to the deepest child window under
//! the target point (so clicks land in WebView2 content as well as the
//! shell chrome), not with `SendInput`: message injection works without an
//! interactive desktop or a real cursor, matching how the macOS backend
//! injects CGEvents directly into the app.

use async_trait::async_trait;

use super::Platform;
use super::screenshot::resolve_screenshot_window;
use crate::traits::mouse::{
    AppMouseAction, AppMouseButton, AppMouseRequest, AppMouseResult, NativeMouse,
};

use lingxia_error::Error;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    self, CWP_SKIPDISABLED, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, ChildWindowFromPointEx,
    WHEEL_DELTA,
};

#[async_trait]
impl NativeMouse for Platform {
    async fn perform_app_mouse(&self, request: AppMouseRequest) -> Result<AppMouseResult, Error> {
        let hwnd = resolve_screenshot_window(request.window_id.as_deref())?;
        // HWND is not Send; carry the raw handle across awaits instead.
        let window = hwnd.0 as isize;
        let window_id = super::screenshot::window_id_of(window as usize);
        let action_kind = request.action.kind().to_string();
        dispatch_action(window, &request.action).await?;
        Ok(AppMouseResult {
            window_id,
            action: action_kind,
        })
    }
}

async fn dispatch_action(window: isize, action: &AppMouseAction) -> Result<(), Error> {
    match *action {
        AppMouseAction::Move { x, y } => {
            post_mouse_message(window, (x, y), WindowsAndMessaging::WM_MOUSEMOVE, 0)
        }
        AppMouseAction::Down { x, y, button } => post_mouse_message(
            window,
            (x, y),
            button_message(button, true),
            button_mk(button),
        ),
        AppMouseAction::Up { x, y, button } => {
            post_mouse_message(window, (x, y), button_message(button, false), 0)
        }
        AppMouseAction::Click {
            x,
            y,
            button,
            click_count,
        } => {
            let point = (x, y);
            post_mouse_message(window, point, WindowsAndMessaging::WM_MOUSEMOVE, 0)?;
            let presses = click_count.max(1);
            for repeat in 0..presses {
                // The second press of a double click arrives as a DBLCLK
                // message on CS_DBLCLKS window classes (the shell's hosts).
                let down = if repeat % 2 == 1 {
                    button_dblclk_message(button)
                } else {
                    button_message(button, true)
                };
                // A dialog can change the hit target before the button comes up.
                let (receiver, client) = {
                    let (target, client) = deepest_child_at(window, point);
                    post_to_child(target, client, down, button_mk(button))?;
                    (target.0 as isize, client)
                };
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                {
                    let target = HWND(receiver as *mut _);
                    let up = button_message(button, false);
                    if let Err(error) = post_to_child(target, client, up, 0) {
                        // The press may have dismissed its own popup.
                        if !unsafe { WindowsAndMessaging::IsWindow(Some(target)).as_bool() } {
                            return Ok(());
                        }
                        return Err(error);
                    }
                }
                if repeat + 1 < presses {
                    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
                }
            }
            Ok(())
        }
        AppMouseAction::Drag {
            from_x,
            from_y,
            to_x,
            to_y,
            button,
        } => {
            post_mouse_message(
                window,
                (from_x, from_y),
                button_message(button, true),
                button_mk(button),
            )?;
            const STEPS: i32 = 8;
            for step in 1..=STEPS {
                let t = f64::from(step) / f64::from(STEPS);
                let x = from_x + (to_x - from_x) * t;
                let y = from_y + (to_y - from_y) * t;
                post_mouse_message(
                    window,
                    (x, y),
                    WindowsAndMessaging::WM_MOUSEMOVE,
                    button_mk(button),
                )?;
                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            }
            post_mouse_message(window, (to_x, to_y), button_message(button, false), 0)
        }
        AppMouseAction::Scroll { x, y, dx, dy } => {
            if dy.abs() > f64::EPSILON {
                post_wheel_message(window, (x, y), WindowsAndMessaging::WM_MOUSEWHEEL, dy)?;
            }
            if dx.abs() > f64::EPSILON {
                post_wheel_message(window, (x, y), WindowsAndMessaging::WM_MOUSEHWHEEL, dx)?;
            }
            Ok(())
        }
    }
}

/// Posts a client-space mouse message to the deepest enabled, visible child
/// under `point` (falling back to the top-level window), translating the
/// point into that child's client coordinates.
fn post_mouse_message(
    window: isize,
    point: (f64, f64),
    message: u32,
    extra_mk: usize,
) -> Result<(), Error> {
    let (target, client) = deepest_child_at(window, point);
    post_to_child(target, client, message, extra_mk)
}

fn post_to_child(target: HWND, client: POINT, message: u32, extra_mk: usize) -> Result<(), Error> {
    let marked_keys = extra_mk | lingxia_webview::platform::windows::SYNTHETIC_MOUSE_WPARAM_MARKER;
    let lparam = LPARAM(((client.y as isize) << 16) | (client.x as isize & 0xFFFF));
    unsafe {
        WindowsAndMessaging::PostMessageW(Some(target), message, WPARAM(marked_keys), lparam)
            .map_err(|err| Error::internal(format!("PostMessageW failed: {err}")))
    }
}

/// Wheel messages carry SCREEN coordinates; deliver to the deepest child
/// under the point like the system would.
fn post_wheel_message(
    window: isize,
    point: (f64, f64),
    message: u32,
    amount: f64,
) -> Result<(), Error> {
    use windows::Win32::Graphics::Gdi::ClientToScreen;

    let (target, client) = deepest_child_at(window, point);
    let mut screen = client;
    unsafe {
        let _ = ClientToScreen(target, &mut screen);
    }
    let wparam = wheel_param(message, amount);
    let lparam = LPARAM(((screen.y as isize) << 16) | (screen.x as isize & 0xFFFF));
    unsafe {
        WindowsAndMessaging::PostMessageW(Some(target), message, wparam, lparam)
            .map_err(|err| Error::internal(format!("PostMessageW failed: {err}")))
    }
}

fn wheel_param(message: u32, amount: f64) -> WPARAM {
    // Positive wheel units go up on the vertical axis and right on the horizontal axis.
    let units = if message == WindowsAndMessaging::WM_MOUSEWHEEL {
        -amount
    } else {
        amount
    };
    let delta = (units * f64::from(WHEEL_DELTA)) as i16;
    WPARAM((delta as u16 as usize) << 16)
}

#[test]
fn positive_scroll_goes_down_and_right_without_modifier_keys() {
    use WindowsAndMessaging::{WM_MOUSEHWHEEL, WM_MOUSEWHEEL};
    let down = wheel_param(WM_MOUSEWHEEL, 1.0);
    assert_eq!(down.0 & 0xffff, 0);
    assert_eq!((down.0 >> 16) as i16, -120);
    assert_eq!((wheel_param(WM_MOUSEWHEEL, -0.5).0 >> 16) as i16, 60);
    assert_eq!((wheel_param(WM_MOUSEHWHEEL, 1.0).0 >> 16) as i16, 120);
}

#[tokio::test]
async fn a_press_that_dismisses_its_popup_completes_the_click() {
    use WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, WINDOW_EX_STYLE,
        WM_LBUTTONDOWN, WS_POPUP,
    };
    use windows::core::w;

    let popup = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            100,
            50,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let click = AppMouseAction::Click {
        x: 10.0,
        y: 10.0,
        button: AppMouseButton::Left,
        click_count: 2,
    };
    let (result, ()) = tokio::join!(
        biased;
        dispatch_action(popup.0 as isize, &click),
        async {
            let mut msg = MSG::default();
            unsafe {
                let down = WM_LBUTTONDOWN;
                assert!(PeekMessageW(&mut msg, Some(popup), down, down, PM_REMOVE).as_bool());
                DestroyWindow(popup).unwrap();
            }
        }
    );
    result.unwrap();
}

/// Walks `ChildWindowFromPointEx` down from `window` to the deepest child
/// containing `point`; returns that window and the point translated into
/// its client coordinates.
pub(super) fn deepest_child_at(window: isize, point: (f64, f64)) -> (HWND, POINT) {
    use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};

    let mut target = HWND(window as *mut core::ffi::c_void);
    let mut client = POINT {
        x: point.0.round() as i32,
        y: point.1.round() as i32,
    };
    loop {
        // Composition takes mouse input on the surface, including after WebView2
        // creates internal windows for a script dialog.
        if super::gesture::class_of(target) == "LingXiaWebViewSurface" {
            break;
        }
        let child = unsafe {
            ChildWindowFromPointEx(
                target,
                client,
                CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
            )
        };
        // A child rounded by its window region does not hit at its corners; posted input
        // still goes to the topmost visible child whose rectangle holds the point.
        let child = if child.is_invalid() || child == target {
            child_rect_at(target, client).unwrap_or(target)
        } else {
            child
        };
        if child == target {
            break;
        }
        let mut translated = client;
        unsafe {
            let _ = ClientToScreen(target, &mut translated);
            let _ = ScreenToClient(child, &mut translated);
        }
        target = child;
        client = translated;
    }
    (target, client)
}

/// The topmost visible, enabled, hit-testable child of `parent` whose rectangle holds client
/// point `at`.
fn child_rect_at(parent: HWND, at: POINT) -> Option<HWND> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    let mut screen = at;
    // SAFETY: reads of live windows; the walk follows z-order from the top child down.
    unsafe {
        let _ = ClientToScreen(parent, &mut screen);
        let mut child = WindowsAndMessaging::GetWindow(parent, WindowsAndMessaging::GW_CHILD).ok();
        while let Some(current) = child {
            let mut rect = RECT::default();
            let transparent =
                WindowsAndMessaging::GetWindowLongPtrW(current, WindowsAndMessaging::GWL_EXSTYLE)
                    as u32
                    & WindowsAndMessaging::WS_EX_TRANSPARENT.0
                    != 0;
            if WindowsAndMessaging::IsWindowVisible(current).as_bool()
                && IsWindowEnabled(current).as_bool()
                && !transparent
                && WindowsAndMessaging::GetWindowRect(current, &mut rect).is_ok()
                && screen.x >= rect.left
                && screen.x < rect.right
                && screen.y >= rect.top
                && screen.y < rect.bottom
            {
                return Some(current);
            }
            child = WindowsAndMessaging::GetWindow(current, WindowsAndMessaging::GW_HWNDNEXT).ok();
        }
    }
    None
}

pub(super) fn button_message(button: AppMouseButton, down: bool) -> u32 {
    match (button, down) {
        (AppMouseButton::Left, true) => WindowsAndMessaging::WM_LBUTTONDOWN,
        (AppMouseButton::Left, false) => WindowsAndMessaging::WM_LBUTTONUP,
        (AppMouseButton::Right, true) => WindowsAndMessaging::WM_RBUTTONDOWN,
        (AppMouseButton::Right, false) => WindowsAndMessaging::WM_RBUTTONUP,
        (AppMouseButton::Middle, true) => WindowsAndMessaging::WM_MBUTTONDOWN,
        (AppMouseButton::Middle, false) => WindowsAndMessaging::WM_MBUTTONUP,
    }
}

pub(super) fn button_dblclk_message(button: AppMouseButton) -> u32 {
    match button {
        AppMouseButton::Left => WindowsAndMessaging::WM_LBUTTONDBLCLK,
        AppMouseButton::Right => WindowsAndMessaging::WM_RBUTTONDBLCLK,
        AppMouseButton::Middle => WindowsAndMessaging::WM_MBUTTONDBLCLK,
    }
}

pub(super) fn button_mk(button: AppMouseButton) -> usize {
    match button {
        AppMouseButton::Left => 0x0001,   // MK_LBUTTON
        AppMouseButton::Right => 0x0002,  // MK_RBUTTON
        AppMouseButton::Middle => 0x0010, // MK_MBUTTON
    }
}
