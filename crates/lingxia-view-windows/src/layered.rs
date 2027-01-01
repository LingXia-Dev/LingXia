//! Per-pixel alpha presentation for CPU-rendered see-through windows (overlays) on Windows.
//!
//! Plain GDI `SetDIBitsToDevice` carries no alpha channel, so see-through CPU windows present
//! through `UpdateLayeredWindow(ULW_ALPHA)` backed by a top-down 32-bit premultiplied BGRA
//! `DIBSection`. Cached DIBs are released on hide or destroy so idle overlays hold no pixel RAM.
use lingxia_view::renderer::change::Change;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush,
    HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, IsWindow, IsWindowVisible, SetWindowLongPtrW,
    ULW_ALPHA, UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TRANSPARENT,
};

struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    former: HGDIOBJ,
    pixels: *mut u8,
    width: u32,
    height: u32,
}

impl Bitmap {
    fn new(width: u32, height: u32) -> Option<Self> {
        let w = i32::try_from(width).ok()?;
        let h = i32::try_from(height).ok()?;
        if w <= 0 || h <= 0 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative height: top-down scanlines matching the CPU rasterizer.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: creates a screen-compatible memory DC and 32-bit DIB section; every created
        // handle is released on error or in `Drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let bitmap =
                match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0) {
                    Ok(bitmap) if !pixels.is_null() => bitmap,
                    Ok(bitmap) => {
                        let _ = DeleteObject(bitmap.into());
                        let _ = DeleteDC(dc);
                        return None;
                    }
                    Err(_) => {
                        let _ = DeleteDC(dc);
                        return None;
                    }
                };
            let former = SelectObject(dc, bitmap.into());
            Some(Self {
                dc,
                bitmap,
                former,
                pixels: pixels.cast::<u8>(),
                width,
                height,
            })
        }
    }
}

impl Bitmap {
    fn bytes(&mut self) -> &mut [u8] {
        let length = self.width as usize * self.height as usize * 4;
        // SAFETY: the DIB section holds as many, and is idle: every `UpdateLayeredWindow` of it
        // is followed by `GdiFlush`.
        unsafe { std::slice::from_raw_parts_mut(self.pixels, length) }
    }

    /// Shows the bitmap as `window`, `alpha` of 255 opaque.
    fn update(&self, window: HWND, alpha: u8) -> bool {
        let size = SIZE {
            cx: self.width as i32,
            cy: self.height as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: this thread's window and the bitmap's own DC.
        unsafe {
            let shown = UpdateLayeredWindow(
                window,
                None,
                None,
                Some(&size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = GdiFlush();
            shown.is_ok()
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: handles created in `Bitmap::new`; deselect bitmap before deleting it.
        unsafe {
            SelectObject(self.dc, self.former);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

thread_local! {
    /// Cached DIB sections per layered overlay window on this UI thread.
    static LAYERED: RefCell<HashMap<isize, Bitmap>> = RefCell::new(HashMap::new());
}

/// Whether clicks are to stop at `window`. Windows passes one on where a layered window is clear,
/// so a blocking overlay is nowhere quite clear.
fn blocks(window: HWND) -> bool {
    // SAFETY: a style query on this thread's window.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    style & (WS_EX_TRANSPARENT.0 as isize) == 0
}

/// Gives the clear pixels of `bgra` the least alpha there is.
fn take_clicks(bgra: &mut [u8]) {
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel[3] = pixel[3].max(1);
    }
}

/// The overlay `hwnd` began to block: what it shows takes clicks from now on.
pub(crate) fn block(hwnd: isize) {
    LAYERED.with_borrow_mut(|layered| {
        if let Some(bitmap) = layered.get_mut(&hwnd) {
            take_clicks(bitmap.bytes());
            bitmap.update(HWND(hwnd as *mut _), 255);
        }
    });
}

/// Ensures `hwnd` carries `WS_EX_LAYERED` and was not created with `WS_EX_NOREDIRECTIONBITMAP`
/// (which Win32 locks in at creation and rejects in `UpdateLayeredWindow`).
fn ensure_layered_style(hwnd: HWND) -> bool {
    // SAFETY: plain style queries and updates on this thread's window.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if style & (WS_EX_NOREDIRECTIONBITMAP.0 as isize) != 0 {
            return false;
        }
        let layered = WS_EX_LAYERED.0 as isize;
        if style & layered == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | layered);
        }
        true
    }
}

/// Presents `change` onto layered window `hwnd`. Returns `false` if the window is hidden, resized
/// away from the frame's size, no longer holds the frame a partial change rests on, or the update
/// fails.
pub(crate) fn present(hwnd: isize, change: &Change) -> bool {
    let (width, height) = (change.width, change.height);
    if hwnd == 0 || width == 0 || height == 0 {
        return false;
    }
    let window = HWND(hwnd as *mut _);
    let mut rect = RECT::default();
    // SAFETY: queries on this thread's window.
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return false;
        }
        if GetWindowRect(window, &mut rect).is_err()
            || (rect.right - rect.left, rect.bottom - rect.top) != (width as i32, height as i32)
        {
            return false;
        }
    }
    if !ensure_layered_style(window) {
        return false;
    }
    LAYERED.with(|layered| {
        let mut map = layered.borrow_mut();
        let needs_new = map
            .get(&hwnd)
            .is_none_or(|b| b.width != width || b.height != height);
        if needs_new {
            if !change.is_whole() {
                return false;
            }
            let Some(bitmap) = Bitmap::new(width, height) else {
                map.remove(&hwnd);
                return false;
            };
            map.insert(hwnd, bitmap);
        }
        let Some(bitmap) = map.get_mut(&hwnd) else {
            return false;
        };
        if change.is_empty() {
            return true;
        }
        let blocks = blocks(window);
        let pixels = bitmap.bytes();
        change.apply(pixels);
        if blocks {
            let [left, top, right, bottom] = change.area.map(|side| side as usize);
            for row in pixels
                .chunks_exact_mut(width as usize * 4)
                .take(bottom)
                .skip(top)
            {
                take_clicks(&mut row[left * 4..right * 4]);
            }
        }
        bitmap.update(window, 255)
    })
}

/// Clears DWM's cached layered surface and drops the cached DIB section for `hwnd`, releasing its
/// GDI and pixel memory immediately without leaving stale pixels for the next `Overlay::show`.
pub(crate) fn release(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    LAYERED.with(|layered| {
        if let Some(bitmap) = layered.borrow_mut().remove(&hwnd) {
            let window = HWND(hwnd as *mut _);
            // SAFETY: a query, for a window that may be gone.
            if unsafe { IsWindow(Some(window)) }.as_bool() {
                // Clears the layered surface DWM retains before `bitmap` drops.
                bitmap.update(window, 0);
            }
        }
    });
}
