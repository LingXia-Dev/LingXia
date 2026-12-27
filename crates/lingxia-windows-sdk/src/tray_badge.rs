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

/// The red of the count on the taskbar.
const RED: [f32; 3] = [232.0, 26.0, 26.0];

/// `99+` on a 100 % screen, where no font fits three characters into the icon.
const SMALL_99_PLUS: [&str; 7] = [
    ".##...##.....",
    "#..#.#..#....",
    "#..#.#..#..#.",
    ".###..###.###",
    "...#....#..#.",
    "...#....#....",
    ".##...##.....",
];

/// A new icon of `size` pixels: `base` with `label` in its lower right corner. The caller
/// destroys it.
pub(crate) fn icon_with_count(base: isize, label: &str, size: i32) -> Option<isize> {
    let mut icon = icon_image(base)?;
    if icon.dimensions() != (size as u32, size as u32) {
        icon = image::imageops::resize(
            &icon,
            size as u32,
            size as u32,
            image::imageops::FilterType::Lanczos3,
        );
    }
    let pill = Pill::of(label, size);
    let text = label_coverage(label, &pill)?;
    paint_count(&mut icon, &pill, &text);
    crate::app_icon::create_icon_from_image(&icon, size as u32, "the tray count").ok()
}

/// The plate of a count in an icon of `size` pixels, in whole pixels so its edges stay sharp.
struct Pill {
    size: i32,
    width: i32,
    height: i32,
    font: i32,
}

impl Pill {
    /// `99+` takes the whole width; a single digit sits in a circle.
    fn of(label: &str, size: i32) -> Self {
        let part = |of_32: i32| (of_32 * size + 16) / 32;
        let (width, font) = match label.chars().count() {
            0 | 1 => (20, 18),
            2 => (26, 17),
            _ => (32, 14),
        };
        Self {
            size,
            width: part(width),
            height: part(20),
            font: part(font),
        }
    }
}

fn paint_count(icon: &mut RgbaImage, pill: &Pill, text: &[u8]) {
    let radius = pill.height as f32 / 2.0;
    let edge = pill.size as f32;
    let ring = (1.5 * edge / 32.0).max(1.0);
    for (x, y, pixel) in icon.enumerate_pixels_mut() {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let across = px - px.clamp(edge - pill.width as f32 + radius, edge - radius);
        let distance = across.hypot(py - (edge - radius)) - radius;
        let within = |margin: f32| (margin - distance + 0.5).clamp(0.0, 1.0);
        // A clear ring, so the count stands off an icon of any colour.
        let under = f32::from(pixel.0[3]) / 255.0 * (1.0 - within(ring));
        let plate = within(0.0);
        let alpha = plate + under * (1.0 - plate);
        let white = f32::from(text[(y as i32 * pill.size + x as i32) as usize]) / 255.0;
        if alpha > 0.0 {
            for (channel, red) in pixel.0.iter_mut().zip(RED) {
                let front = red + (255.0 - red) * white;
                let behind = f32::from(*channel) * under * (1.0 - plate);
                *channel = ((front * plate + behind) / alpha).round() as u8;
            }
        }
        pixel.0[3] = (alpha * 255.0).round() as u8;
    }
}

/// How much of each pixel the glyphs of `label` take, centred in the pill.
fn label_coverage(label: &str, pill: &Pill) -> Option<Vec<u8>> {
    let size = pill.size;
    if label == "99+" && size < 20 {
        return Some(small_99_plus(pill));
    }
    let info = bitmap_info(size, size);
    unsafe {
        let dc = OwnedDc(CreateCompatibleDC(None));
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(Some(dc.0), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let font = CreateFontW(
            -pill.font,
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
        let mut plate = RECT {
            left: size - pill.width,
            top: size - pill.height,
            right: size,
            bottom: size,
        };
        DrawTextW(
            dc.0,
            &mut text,
            &mut plate,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts(bits as *const u32, (size * size) as usize);
        let coverage = pixels.iter().map(|pixel| (pixel >> 8) as u8).collect();
        SelectObject(dc.0, old_font);
        SelectObject(dc.0, old_bitmap);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        Some(coverage)
    }
}

fn small_99_plus(pill: &Pill) -> Vec<u8> {
    let rows = SMALL_99_PLUS.len() as i32;
    let columns = SMALL_99_PLUS[0].len() as i32;
    let left = pill.size - pill.width + (pill.width - columns + 1) / 2;
    let top = pill.size - pill.height + (pill.height - rows) / 2;
    let mut coverage = vec![0; (pill.size * pill.size) as usize];
    for (y, row) in (top..).zip(SMALL_99_PLUS) {
        for (x, _) in (left..).zip(row.bytes()).filter(|(_, ink)| *ink == b'#') {
            coverage[(y * pill.size + x) as usize] = 255;
        }
    }
    coverage
}

pub(crate) fn icon_image(icon: isize) -> Option<RgbaImage> {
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
    for pixel in pixels.as_chunks_mut::<4>().0 {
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
        // The tray's icon from 100 % to 300 %.
        for size in [16, 20, 24, 28, 32, 48] {
            for label in ["1", "42", "88", "99+"] {
                let pill = Pill::of(label, size);
                let text = label_coverage(label, &pill).unwrap();
                let left = size - pill.width;
                let inked = |x: i32| (0..size).any(|y| text[(y * size + x) as usize] > 128);
                let inks: Vec<i32> = (0..size).filter(|x| inked(*x)).collect();
                assert!(
                    inks[0] > left && inks[inks.len() - 1] < size - 1,
                    "{label} is cut at {size}: {inks:?}"
                );

                let mut icon = RgbaImage::from_pixel(size as u32, size as u32, blue);
                paint_count(&mut icon, &pill, &text);
                assert_eq!(*icon.get_pixel(0, 0), blue, "{label} at {size}");
                let white = |pixel: &image::Rgba<u8>| pixel.0.iter().all(|c| *c > 200);
                assert!(
                    icon.pixels().any(white),
                    "{label} is not white on its pill at {size}"
                );
                let middle = (size - pill.width / 2) as u32;
                let above = (size - pill.height - 1) as u32;
                assert!(
                    icon.get_pixel(middle, above).0[3] < 128,
                    "the ring at {size}"
                );
            }
        }
    }
}
