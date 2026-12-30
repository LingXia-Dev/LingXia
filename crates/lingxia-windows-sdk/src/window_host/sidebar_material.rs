//! Mica behind the docked sidebar and the rail, which share the shell's GDI surface.
use super::*;
use std::cell::RefCell;
use windows::Win32::Graphics::{Dwm::*, Gdi};
use windows::Win32::UI::WindowsAndMessaging as wm;

thread_local! {
    // All changes run on the owning window thread. Never hold a borrow across Win32 callbacks.
    static DOCKS: RefCell<HashMap<isize, (bool, bool)>> = RefCell::default();
}

fn attribute(hwnd: HWND, key: DWMWINDOWATTRIBUTE, value: i32) -> bool {
    // All keys used here take a single 32-bit enum, BOOL or COLORREF.
    unsafe { DwmSetWindowAttribute(hwnd, key, std::ptr::from_ref(&value).cast(), 4) }.is_ok()
}

fn backdrop(hwnd: HWND, kind: DWM_SYSTEMBACKDROP_TYPE, dark: bool) -> bool {
    attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark))
        && attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, kind.0)
}

fn disable_mica(hwnd: HWND) {
    attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE.0);
    unsafe {
        let _ = DwmEnableBlurBehindWindow(
            hwnd,
            &DWM_BLURBEHIND {
                dwFlags: DWM_BB_ENABLE,
                ..Default::default()
            },
        );
    }
}

fn enable_mica(hwnd: HWND, dark: bool) -> bool {
    if !backdrop(hwnd, DWMSBT_MAINWINDOW, dark) {
        return false;
    }
    // Opt the redirected GDI surface into per-pixel alpha without extending
    // the non-client frame. DWM supplies Mica, the legacy blur region is empty.
    unsafe {
        let region = Gdi::CreateRectRgn(0, 0, 0, 0);
        if !region.is_invalid() {
            let result = DwmEnableBlurBehindWindow(
                hwnd,
                &DWM_BLURBEHIND {
                    dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                    fEnable: true.into(),
                    hRgnBlur: region,
                    ..Default::default()
                },
            );
            let _ = Gdi::DeleteObject(HGDIOBJ(region.0));
            // A composition policy change can reset the backdrop. Keep the
            // requested system material as the final policy on the window.
            if result.is_ok() && attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW.0) {
                return true;
            }
        }
    }
    disable_mica(hwnd);
    false
}

pub(super) fn forget(hwnd: HWND) {
    DOCKS.with_borrow_mut(|map| map.remove(&hwnd_handle(hwnd)));
}

pub(super) fn reset_dock(hwnd: HWND) {
    if let Some((_, true)) = DOCKS.with_borrow_mut(|map| map.remove(&hwnd_handle(hwnd))) {
        disable_mica(hwnd);
        invalidate_window(hwnd);
    }
}

pub(super) fn dock(state: &WindowsChromeState) -> Option<(RECT, u32, u32)> {
    let hwnd = state.hwnd;
    let key = hwnd_handle(hwnd);
    let old = DOCKS.with_borrow(|map| map.get(&key).copied());
    let wanted = crate::shell::sidebar_material_rect(state)
        .and_then(|rect| crate::shell::sidebar_material().map(|material| (rect, material)));
    let Some((rect, material)) = wanted else {
        reset_dock(hwnd);
        return None;
    };
    let (base, dark) = (material.ground, material.dark);
    let enabled = match old {
        Some((scheme, enabled)) if scheme == dark => enabled,
        _ => {
            if old.is_some_and(|(_, was)| was) {
                disable_mica(hwnd);
            }
            let enabled = enable_mica(hwnd, dark);
            DOCKS.with_borrow_mut(|map| map.insert(key, (dark, enabled)));
            if enabled || old.is_some_and(|(_, was)| was) {
                invalidate_window(hwnd);
            }
            enabled
        }
    };
    if !enabled {
        return None;
    }
    let active = unsafe { wm::GetForegroundWindow() } == hwnd;
    Some((
        rect,
        base,
        if active {
            premultiply(base, material.alpha)
        } else {
            0xff000000 | base
        },
    ))
}

fn premultiply(rgb: u32, alpha: u32) -> u32 {
    let channel = |shift: u32| ((((rgb >> shift) & 255) * alpha + 127) / 255) << shift;
    (alpha << 24) | channel(16) | channel(8) | channel(0)
}

pub(super) fn prepare_dib(
    hwnd: HWND,
    dc: HDC,
    invalid: RECT,
    (bar, base, tinted): (RECT, u32, u32),
) {
    // The DIB belongs to this window thread. Flush GDI before touching its pixels.
    unsafe {
        let _ = Gdi::GdiFlush();
    }
    let Some(buffers) = CHROME_BACK_BUFFERS.get().and_then(|m| m.lock().ok()) else {
        return;
    };
    let Some(b) = buffers
        .get(&hwnd_handle(hwnd))
        .filter(|b| b.dc == dc.0 as isize)
    else {
        return;
    };
    let width = b.width as usize;
    let left = invalid.left.clamp(0, b.width) as usize;
    let right = invalid.right.clamp(0, b.width) as usize;
    if right <= left {
        return;
    }
    for y in invalid.top.max(0)..invalid.bottom.min(b.height) {
        let offset = y as usize * width + left;
        // SAFETY: the selected, top-down 32-bit DIB is live under the buffer
        // lock and the row is clipped to its allocation. No GDI calls in scope.
        let row = unsafe {
            std::slice::from_raw_parts_mut((b.bits as *mut u32).add(offset), right - left)
        };
        prepare_row(row, left as i32, y, bar, base, tinted);
    }
}

fn prepare_row(row: &mut [u32], left: i32, y: i32, bar: RECT, base: u32, tinted: u32) {
    // GDI leaves the high byte undefined. Every other pixel must be opaque.
    for pixel in row.iter_mut() {
        *pixel |= 0xff000000;
    }
    if y < bar.top || y >= bar.bottom {
        return;
    }
    let right = left + row.len() as i32;
    let start = (bar.left.clamp(left, right) - left) as usize;
    let end = (bar.right.clamp(left, right) - left) as usize;
    if start < end {
        for pixel in &mut row[start..end] {
            if *pixel == (base | 0xff000000) {
                *pixel = tinted;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_repaint_only_opens_the_bar_background() {
        let bar = RECT {
            left: 10,
            top: 5,
            right: 13,
            bottom: 15,
        };
        let base = 0xffffff;
        let glass = premultiply(base, 96);
        assert_eq!(glass, 0x60606060);
        let mut row = [base, base, 0x00112233, base, base];
        prepare_row(&mut row, 9, 5, bar, base, glass);
        assert_eq!(row, [u32::MAX, glass, 0xff112233, glass, u32::MAX]);
        let mut dirty = [base; 3];
        prepare_row(&mut dirty, 11, 14, bar, base, glass);
        assert_eq!(dirty, [glass, glass, u32::MAX]);
        let mut below = [base; 3];
        prepare_row(&mut below, 11, 15, bar, base, glass);
        assert_eq!(below, [u32::MAX; 3]);
    }

    #[test]
    fn the_tint_is_premultiplied_in_bgra_memory_order() {
        assert_eq!(premultiply(0xff0080, 112), 0x70700038);
        assert_eq!(premultiply(0, 112), 0x70000000);
    }
}
