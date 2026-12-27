//! The count of `lx.control.badge.set` on the tray icon, which has no place for text of its own.

use std::ffi::c_void;

use image::RgbaImage;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FW_BOLD, GdiFlush, GetDIBits,
    GetObjectW, HDC, HGDIOBJ, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};
use windows::core::w;

const SIZE: i32 = 32;
const PILL_HEIGHT: f32 = 20.0;
/// The red of the count on the taskbar.
const RED: [f32; 3] = [232.0, 26.0, 26.0];

/// A new icon: `base` with `label` in its lower right corner. The caller destroys it.
pub(crate) fn icon_with_count(base: isize, label: &str) -> Option<isize> {
    let base = icon_image(base)?;
    let mut icon = image::imageops::resize(
        &base,
        SIZE as u32,
        SIZE as u32,
        image::imageops::FilterType::Lanczos3,
    );
    let glyphs = label.chars().count();
    let text = label_coverage(label, pill_width(glyphs))?;
    paint_count(&mut icon, pill_width(glyphs), &text);
    crate::app_icon::create_icon_from_image(&icon, SIZE as u32, "the tray count").ok()
}

/// `99+` takes the whole width; a single digit sits in a circle.
fn pill_width(glyphs: usize) -> f32 {
    match glyphs {
        0 | 1 => PILL_HEIGHT,
        2 => 26.0,
        _ => SIZE as f32,
    }
}

fn paint_count(icon: &mut RgbaImage, width: f32, text: &[u8]) {
    let radius = PILL_HEIGHT / 2.0;
    let edge = SIZE as f32;
    for (x, y, pixel) in icon.enumerate_pixels_mut() {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let across = px - px.clamp(edge - width + radius, edge - radius);
        let distance = across.hypot(py - (edge - radius)) - radius;
        let within = |margin: f32| (margin - distance + 0.5).clamp(0.0, 1.0);
        // A clear ring, so the count stands off an icon of any colour.
        let under = f32::from(pixel.0[3]) / 255.0 * (1.0 - within(1.5));
        let pill = within(0.0);
        let alpha = pill + under * (1.0 - pill);
        let white = f32::from(text[(y as i32 * SIZE + x as i32) as usize]) / 255.0;
        if alpha > 0.0 {
            for (channel, red) in pixel.0.iter_mut().zip(RED) {
                let front = red + (255.0 - red) * white;
                let behind = f32::from(*channel) * under * (1.0 - pill);
                *channel = ((front * pill + behind) / alpha).round() as u8;
            }
        }
        pixel.0[3] = (alpha * 255.0).round() as u8;
    }
}

/// How much of each pixel the glyphs of `label` take, centred in the pill.
fn label_coverage(label: &str, width: f32) -> Option<Vec<u8>> {
    let height = match label.chars().count() {
        0 | 1 => 18,
        2 => 17,
        _ => 14,
    };
    let info = bitmap_info(SIZE, SIZE);
    unsafe {
        let dc = OwnedDc(CreateCompatibleDC(None));
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(Some(dc.0), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let font = CreateFontW(
            -height,
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old_bitmap = SelectObject(dc.0, HGDIOBJ(bitmap.0));
        let old_font = SelectObject(dc.0, HGDIOBJ(font.0));
        SetBkMode(dc.0, TRANSPARENT);
        SetTextColor(dc.0, COLORREF(0x00ff_ffff));
        let mut text: Vec<u16> = label.encode_utf16().collect();
        let mut pill = RECT {
            left: SIZE - width as i32,
            top: SIZE - PILL_HEIGHT as i32,
            right: SIZE,
            bottom: SIZE,
        };
        DrawTextW(
            dc.0,
            &mut text,
            &mut pill,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts(bits as *const u32, (SIZE * SIZE) as usize);
        let coverage = pixels.iter().map(|pixel| (pixel >> 8) as u8).collect();
        SelectObject(dc.0, old_font);
        SelectObject(dc.0, old_bitmap);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        Some(coverage)
    }
}

fn icon_image(icon: isize) -> Option<RgbaImage> {
    let mut info = ICONINFO::default();
    unsafe {
        GetIconInfo(HICON(icon as *mut c_void), &mut info).ok()?;
        let image = bitmap_image(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
        image
    }
}

unsafe fn bitmap_image(bitmap: HGDIOBJ) -> Option<RgbaImage> {
    let mut size = BITMAP::default();
    let read = unsafe {
        GetObjectW(
            bitmap,
            std::mem::size_of::<BITMAP>() as i32,
            Some((&raw mut size).cast()),
        )
    };
    if read == 0 || size.bmWidth <= 0 || size.bmHeight <= 0 {
        return None;
    }
    let mut info = bitmap_info(size.bmWidth, size.bmHeight);
    let mut pixels = vec![0u8; (size.bmWidth * size.bmHeight * 4) as usize];
    let lines = unsafe {
        let dc = OwnedDc(CreateCompatibleDC(None));
        GetDIBits(
            dc.0,
            windows::Win32::Graphics::Gdi::HBITMAP(bitmap.0),
            0,
            size.bmHeight as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    if lines != size.bmHeight {
        return None;
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    RgbaImage::from_raw(size.bmWidth as u32, size.bmHeight as u32, pixels)
}

struct OwnedDc(HDC);

impl Drop for OwnedDc {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// 32 bits a pixel, from the top.
fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_fits_its_pill_and_leaves_the_rest_of_the_icon() {
        let blue = image::Rgba([20, 40, 220, 255]);
        for label in ["1", "42", "99+"] {
            let width = pill_width(label.chars().count());
            let text = label_coverage(label, width).unwrap();
            let left = SIZE - width as i32;
            let inked = |x: i32| (0..SIZE).any(|y| text[(y * SIZE + x) as usize] > 128);
            let inks: Vec<i32> = (0..SIZE).filter(|x| inked(*x)).collect();
            assert!(
                inks[0] > left && inks[inks.len() - 1] < SIZE - 1,
                "{label} is cut: {inks:?}"
            );

            let mut icon = RgbaImage::from_pixel(SIZE as u32, SIZE as u32, blue);
            paint_count(&mut icon, width, &text);
            assert_eq!(*icon.get_pixel(0, 0), blue, "{label}");
            assert!(
                icon.pixels()
                    .any(|pixel| pixel.0.iter().all(|channel| *channel > 230)),
                "{label} is not white on its pill"
            );
            let top = icon.get_pixel(SIZE as u32 - width as u32 / 2, 14);
            assert_eq!(top.0, [232, 26, 26, 255], "{label}");
            assert_eq!(icon.get_pixel(SIZE as u32 - 10, 11).0[3], 0, "the ring");
        }
    }
}
