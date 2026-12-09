//! Whether fingers are on a precision touchpad, from the touchpad's own raw reports. Windows
//! turns a touchpad swipe into the wheel messages a high-resolution mouse wheel sends, in the
//! same fractions of a notch; only the touchpad's contact reports tell the two apart.

use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RegisterRawInputDevices};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassW, WINDOW_EX_STYLE, WM_INPUT, WNDCLASSW, WS_POPUP,
};
use windows::core::w;

/// HID usage page and usage of a precision touchpad's contact collection.
const DIGITIZER_PAGE: u16 = 0x0D;
const TOUCH_PAD: u16 = 0x05;
/// A touchpad reports about every 8 ms while touched; a wheel message this soon after a report
/// came from its fingers.
const CONTACT_WINDOW: Duration = Duration::from_millis(100);

thread_local! {
    static LAST_REPORT: Cell<Option<Instant>> = const { Cell::new(None) };
    static LISTENING: Cell<bool> = const { Cell::new(false) };
}

/// Listen for touchpad reports on this (UI) thread, once. A hidden window of its own receives
/// them, so no page window's lifetime ends the registration.
pub(crate) fn listen() {
    if LISTENING.with(|listening| listening.replace(true)) {
        return;
    }
    // SAFETY: plain Win32 calls; a failure leaves every wheel a mouse's.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = w!("LingXiaTouchpadInput");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        let device = RAWINPUTDEVICE {
            usUsagePage: DIGITIZER_PAGE,
            usUsage: TOUCH_PAD,
            // Also while another app is in front: Windows scrolls the window under the pointer.
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        if let Err(err) = RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) {
            log::warn!("touchpad reports unavailable: {err}");
        }
    }
}

/// Whether the touchpad reported fingers just now.
pub(crate) fn touched() -> bool {
    LAST_REPORT.with(|last| last.get().is_some_and(|at| at.elapsed() < CONTACT_WINDOW))
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        // Only the touchpad collection is registered: any report is its fingers.
        LAST_REPORT.with(|last| last.set(Some(Instant::now())));
    }
    // SAFETY: forwards this window's message; WM_INPUT needs it to release the report.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
