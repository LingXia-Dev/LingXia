//! The small ring that turns in the middle of a panel without its page.

use super::*;
use crate::refresh_bar::{Surface, premultiply};
use std::f32::consts::TAU;
use std::time::Duration;

const DIAMETER: i32 = 20;
/// The ring's width, as a share of its diameter.
const STROKE: f32 = 0.125;
/// How far the ring reaches back from its head, as a share of a turn.
const TAIL: f32 = 0.8;
const TURN: Duration = Duration::from_millis(1000);
/// Told apart from a light and a dark ground alike.
const RGB: u32 = 0x808080;

/// Draws the ring in `window` as it is after `time`, in the middle of `panel` and over its page.
pub(super) fn turn(window: isize, panel: HWND, time: Duration) {
    let size = crate::dpi::px(DIAMETER);
    let mut area = RECT::default();
    let Some(mut surface) = Surface::new(size, size) else {
        return;
    };
    paint(
        surface.pixels(),
        size as usize,
        time.as_secs_f32() / TURN.as_secs_f32(),
    );
    let window = hwnd_from_handle(window);
    surface.present(window);
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(panel, &mut area);
        let _ = WindowsAndMessaging::SetWindowPos(
            window,
            Some(WindowsAndMessaging::HWND_TOP),
            (area.right - size) / 2,
            (area.bottom - size) / 2,
            size,
            size,
            WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
    }
}

/// The ring, its head after `turns` clockwise from the top.
fn paint(pixels: &mut [u32], size: usize, turns: f32) {
    let (radius, stroke) = (size as f32 / 2.0, size as f32 * STROKE);
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let x = (index % size) as f32 + 0.5 - radius;
        let y = (index / size) as f32 + 0.5 - radius;
        let from_middle = (x.hypot(y) - (radius - stroke / 2.0)).abs();
        let on_ring = (stroke / 2.0 + 0.5 - from_middle).clamp(0.0, 1.0);
        let behind_head = (turns - x.atan2(-y) / TAU).rem_euclid(1.0);
        *pixel = premultiply(RGB, on_ring * (1.0 - behind_head / TAIL).max(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::paint;

    fn alpha_at(turns: f32, x: usize, y: usize) -> u32 {
        let mut pixels = vec![0; 20 * 20];
        paint(&mut pixels, 20, turns);
        pixels[y * 20 + x] >> 24
    }

    #[test]
    fn the_ring_turns_clockwise_around_an_empty_middle() {
        let (right, left, bottom) = ((18, 10), (1, 10), (10, 18));
        let at = |turns, (x, y): (usize, usize)| alpha_at(turns, x, y);
        assert!(at(0.3, right) > at(0.3, left));
        assert!(at(0.55, bottom) > at(0.55, right));
        assert!(at(0.8, left) > at(0.8, bottom));
        assert_eq!(at(0.3, (10, 10)), 0);
        assert_eq!(at(0.3, (0, 0)), 0);
    }
}
