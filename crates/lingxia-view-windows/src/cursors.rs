//! The grab cursors Windows does not ship: an open and a closed hand, drawn at the system
//! cursor size for the display under the pointer, hotspot centred.
use std::collections::HashMap;
use std::sync::Mutex;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, HGDIOBJ,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetCursorPos, HCURSOR, ICONINFO, SM_CXCURSOR, SetCursor, WindowFromPoint,
};

/// Drawn cursors by (closed, size); kept for the process, as system cursors are.
static HANDS: Mutex<Option<HashMap<(bool, u32), isize>>> = Mutex::new(None);

/// Shows the open (`closed` false) or closed hand; false when it could not be made.
pub(crate) fn show_hand(closed: bool) -> bool {
    let size = cursor_size();
    let mut hands = HANDS.lock().unwrap_or_else(|p| p.into_inner());
    let hands = hands.get_or_insert_with(HashMap::new);
    let cursor = match hands.get(&(closed, size)) {
        Some(cursor) => *cursor,
        None => {
            let Some(cursor) = create(closed, size) else {
                return false;
            };
            hands.insert((closed, size), cursor.0 as isize);
            cursor.0 as isize
        }
    };
    // SAFETY: a cursor this process made and never destroys.
    unsafe { SetCursor(Some(HCURSOR(cursor as *mut _))) };
    true
}

/// The system cursor size at the DPI of the window under the pointer.
fn cursor_size() -> u32 {
    let mut point = POINT::default();
    // SAFETY: plain queries; a failed one leaves the default DPI.
    let size = unsafe {
        let dpi = if GetCursorPos(&mut point).is_ok() {
            GetDpiForWindow(WindowFromPoint(point))
        } else {
            0
        };
        GetSystemMetricsForDpi(SM_CXCURSOR, if dpi == 0 { 96 } else { dpi })
    };
    (size.max(0) as u32).clamp(16, 256)
}

fn create(closed: bool, size: u32) -> Option<HCURSOR> {
    let pixels = hand(closed, size);
    let side = size as i32;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            // Top-down rows.
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mask = mask(&pixels, size);
    // SAFETY: the DIB holds `size²` BGRA pixels, filled once; both bitmaps are copied into the
    // cursor and deleted here.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(color.0));
            return None;
        }
        std::ptr::copy_nonoverlapping(
            pixels.as_ptr().cast::<u8>(),
            bits.cast::<u8>(),
            pixels.len() * 4,
        );
        let mask = CreateBitmap(side, side, 1, 1, Some(mask.as_ptr().cast()));
        let cursor = CreateIconIndirect(&ICONINFO {
            fIcon: false.into(),
            xHotspot: size / 2,
            yHotspot: size / 2,
            hbmMask: mask,
            hbmColor: color,
        });
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        cursor.ok().map(|icon| HCURSOR(icon.0))
    }
}

/// The monochrome AND mask: set where the picture is fully transparent. Rows are padded to
/// 16 bits, as `CreateBitmap` reads them.
fn mask(pixels: &[[u8; 4]], size: u32) -> Vec<u8> {
    let size = size as usize;
    let stride = size.div_ceil(16) * 2;
    let mut mask = vec![0u8; stride * size];
    for (index, pixel) in pixels.iter().enumerate() {
        if pixel[3] == 0 {
            let (x, y) = (index % size, index / size);
            mask[y * stride + x / 8] |= 0x80 >> (x % 8);
        }
    }
    mask
}

/// A hand in a 32-unit square: a palm, and capsules (from, to, radius) for the four fingers
/// and the thumb.
struct Hand {
    palm: ([f32; 2], [f32; 2], f32),
    parts: [([f32; 2], [f32; 2], f32); 5],
}

const OPEN: Hand = Hand {
    palm: ([16.5, 22.0], [7.0, 5.5], 3.5),
    parts: [
        ([10.5, 19.0], [9.5, 9.0], 1.8),
        ([14.3, 18.0], [13.8, 6.0], 1.8),
        ([18.3, 18.0], [18.5, 6.5], 1.8),
        ([22.3, 19.0], [23.3, 10.0], 1.8),
        ([10.0, 24.0], [5.0, 18.0], 1.8),
    ],
};

const CLOSED: Hand = Hand {
    palm: ([16.5, 19.5], [7.5, 5.5], 3.5),
    parts: [
        ([10.6, 11.5], [10.6, 14.0], 2.0),
        ([14.6, 10.5], [14.6, 14.0], 2.0),
        ([18.6, 10.5], [18.6, 14.0], 2.0),
        ([22.5, 11.5], [22.5, 14.0], 2.0),
        ([10.0, 20.0], [7.0, 16.0], 1.8),
    ],
};

/// The black outline's width, in the hand's units.
const OUTLINE: f32 = 1.3;

fn capsule(p: [f32; 2], a: [f32; 2], b: [f32; 2], radius: f32) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy) - radius
}

fn rounded_box(p: [f32; 2], centre: [f32; 2], half: [f32; 2], radius: f32) -> f32 {
    let qx = (p[0] - centre[0]).abs() - half[0] + radius;
    let qy = (p[1] - centre[1]).abs() - half[1] + radius;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

/// The hand's BGRA pixels, top-down, straight alpha: white with a black outline, and a line
/// where two fingers meet. Drawn from distances, so every size is sharp.
pub(crate) fn hand(closed: bool, size: u32) -> Vec<[u8; 4]> {
    let hand = if closed { &CLOSED } else { &OPEN };
    let unit = 32.0 / size as f32;
    let coverage = |distance: f32| (0.5 - distance / unit).clamp(0.0, 1.0);
    (0..size * size)
        .map(|index| {
            let p = [
                ((index % size) as f32 + 0.5) * unit,
                ((index / size) as f32 + 0.5) * unit,
            ];
            let (centre, half, radius) = hand.palm;
            let palm = rounded_box(p, centre, half, radius);
            let mut parts = hand.parts.map(|(a, b, r)| capsule(p, a, b, r));
            parts.sort_by(f32::total_cmp);
            let distance = palm.min(parts[0]);
            let alpha = coverage(distance - OUTLINE);
            let mut ink = 1.0 - coverage(distance);
            if palm > 0.0 {
                ink = ink.max(coverage(parts[1] - OUTLINE * 0.8));
            }
            let value = ((1.0 - ink) * 255.0).round() as u8;
            [value, value, value, (alpha * 255.0).round() as u8]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pixels: &[[u8; 4]], size: u32, x: f32, y: f32) -> [u8; 4] {
        let scale = size as f32 / 32.0;
        pixels[(y * scale) as usize * size as usize + (x * scale) as usize]
    }

    #[test]
    fn each_hand_is_a_white_palm_in_a_clear_square_at_every_size() {
        for closed in [false, true] {
            for size in [32, 48, 64] {
                let pixels = hand(closed, size);
                assert_eq!(pixels.len(), (size * size) as usize);
                assert_eq!(at(&pixels, size, 16.5, 22.0), [255; 4], "{closed} {size}");
                for corner in [[0.5, 0.5], [31.5, 0.5], [0.5, 31.5], [31.5, 31.5]] {
                    assert_eq!(at(&pixels, size, corner[0], corner[1])[3], 0);
                }
            }
        }
    }

    #[test]
    fn the_open_hand_reaches_up_with_fingers_the_closed_one_folds() {
        let (open, closed) = (hand(false, 32), hand(true, 32));
        // The middle finger's tip.
        assert_eq!(at(&open, 32, 13.9, 6.0)[3], 255);
        assert_eq!(at(&closed, 32, 13.9, 6.0)[3], 0);
        // Between two raised fingertips the outline meets, not the fill.
        assert!(at(&open, 32, 16.2, 8.0)[0] < 128);
    }

    #[test]
    fn the_mask_clears_only_fully_transparent_pixels() {
        let pixels = [
            [0, 0, 0, 0],
            [255, 255, 255, 255],
            [0, 0, 0, 1],
            [0, 0, 0, 0],
        ];
        // Two 2-pixel rows, each padded to two bytes.
        assert_eq!(mask(&pixels, 2), [0x80, 0, 0x40, 0]);
    }
}
