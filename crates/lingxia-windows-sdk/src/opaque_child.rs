//! GDI children of a window over Mica.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW,
    WS_EX_LAYERED,
};

/// Makes `child` and its children one opaque layer. GDI leaves alpha 0, and a host over Mica
/// blends by alpha: a plain child's dark text disappears. A window that cannot be layered (an
/// app manifest without Windows 8) stays as it was.
pub(crate) fn make_opaque(child: HWND) {
    // SAFETY: plain style calls on a window the caller just created on this thread.
    unsafe {
        let style = GetWindowLongPtrW(child, GWL_EXSTYLE);
        SetWindowLongPtrW(child, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        if SetLayeredWindowAttributes(child, COLORREF(0), 255, LWA_ALPHA).is_err() {
            SetWindowLongPtrW(child, GWL_EXSTYLE, style);
        }
    }
}
