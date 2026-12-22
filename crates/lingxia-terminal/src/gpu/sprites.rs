//! Box drawing, block elements and powerline separators, drawn to the cell.
//!
//! Fonts disagree about where these sit and how thick they are, so borders
//! built from them meet with gaps or overlaps at some sizes and in some faces.
//! Drawing them from the cell's own geometry makes them meet exactly, always.
//!
//! Output is coverage in premultiplied BGRA8, so a sprite is placed in the
//! atlas and tinted by the run's color exactly like a glyph.

use super::RasterizedGlyph;

/// Whether this codepoint is drawn procedurally rather than looked up in the font.
pub fn handles(scalar: u32) -> bool {
    matches!(scalar, 0x2500..=0x259F | 0xE0B0..=0xE0B3)
}

/// The codepoint of a run that is exactly one drawn sprite character.
pub fn sole_sprite(run: &str) -> Option<u32> {
    let mut chars = run.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let scalar = u32::from(first);
    handles(scalar).then_some(scalar)
}

/// Line weight of one arm of a box-drawing character.
#[derive(Clone, Copy, PartialEq)]
enum Weight {
    Light,
    Heavy,
    Double,
}

impl Weight {
    fn thickness(self, light: f32) -> f32 {
        match self {
            Self::Light | Self::Double => light,
            Self::Heavy => (light * 2.0).round().max(light + 1.0),
        }
    }
}

/// The four arms leaving the cell's centre.
#[derive(Clone, Copy, Default)]
struct Arms {
    up: Option<Weight>,
    down: Option<Weight>,
    left: Option<Weight>,
    right: Option<Weight>,
}

/// A one-cell coverage bitmap under construction.
struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; (width * height) as usize],
        }
    }

    /// Fill a rectangle in float coordinates, antialiasing only the edges —
    /// the interior is solid, which is what keeps joins seamless.
    fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let (x0, x1) = (x0.min(x1), x0.max(x1));
        let (y0, y1) = (y0.min(y1), y0.max(y1));
        for y in 0..self.height {
            let top = y as f32;
            let cover_y = (y1.min(top + 1.0) - y0.max(top)).clamp(0.0, 1.0);
            if cover_y <= 0.0 {
                continue;
            }
            for x in 0..self.width {
                let left = x as f32;
                let cover_x = (x1.min(left + 1.0) - x0.max(left)).clamp(0.0, 1.0);
                if cover_x <= 0.0 {
                    continue;
                }
                let value = (cover_x * cover_y * 255.0).round() as u32;
                let index = (y * self.width + x) as usize;
                self.pixels[index] = self.pixels[index].max(value.min(255) as u8);
            }
        }
    }

    /// Fill the half-plane on one side of the line through two points, which
    /// is all a powerline separator needs.
    fn fill_triangle(&mut self, points: [(f32, f32); 3]) {
        let edge = |a: (f32, f32), b: (f32, f32), p: (f32, f32)| {
            (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
        };
        // 2x2 supersampling: these are the only diagonals in the set, and a
        // hard edge on them is the one place aliasing shows.
        const OFFSETS: [(f32, f32); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
        for y in 0..self.height {
            for x in 0..self.width {
                let mut inside = 0;
                for (dx, dy) in OFFSETS {
                    let p = (x as f32 + dx, y as f32 + dy);
                    let a = edge(points[0], points[1], p);
                    let b = edge(points[1], points[2], p);
                    let c = edge(points[2], points[0], p);
                    if (a >= 0.0 && b >= 0.0 && c >= 0.0) || (a <= 0.0 && b <= 0.0 && c <= 0.0) {
                        inside += 1;
                    }
                }
                if inside > 0 {
                    let index = (y * self.width + x) as usize;
                    let value = (inside * 255 / OFFSETS.len()) as u8;
                    self.pixels[index] = self.pixels[index].max(value);
                }
            }
        }
    }

    /// Cover each pixel by its centre's distance from a stroke's centre line. Matches `fill` on
    /// axis-aligned strokes, so curves join straight lines without a step.
    fn stroke(&mut self, thickness: f32, distance: impl Fn(f32, f32) -> Option<f32>) {
        for y in 0..self.height {
            for x in 0..self.width {
                let Some(distance) = distance(x as f32 + 0.5, y as f32 + 0.5) else {
                    continue;
                };
                let cover = (thickness / 2.0 + 0.5 - distance.abs()).clamp(0.0, 1.0);
                let index = (y * self.width + x) as usize;
                self.pixels[index] = self.pixels[index].max((cover * 255.0).round() as u8);
            }
        }
    }

    /// As a premultiplied-BGRA sprite: coverage in alpha, color at draw time.
    fn finish(self, left: i32, top: i32) -> RasterizedGlyph {
        let mut pixels = vec![0u8; (self.width * self.height * 4) as usize];
        for (texel, alpha) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(self.pixels) {
            texel[3] = alpha;
        }
        RasterizedGlyph {
            width: self.width,
            height: self.height,
            left,
            top,
            colored: false,
            pixels,
        }
    }
}

/// Draw one codepoint across `columns` cells, or `None` when it is not ours.
///
/// `baseline` is the pen's distance from the cell top, because sprites are
/// placed against the baseline like every other glyph.
pub fn draw(
    scalar: u32,
    columns: u8,
    cell_width: f32,
    line_height: f32,
    baseline: f32,
) -> Option<RasterizedGlyph> {
    let width = (cell_width * f32::from(columns.max(1))).round().max(1.0) as u32;
    let height = line_height.round().max(1.0) as u32;
    let mut canvas = Canvas::new(width, height);
    let (w, h) = (width as f32, height as f32);
    // One "light" line, snapped to a whole pixel so runs of the same character
    // never alternate between one and two pixels.
    let light = (line_height / 12.0).round().max(1.0);

    match scalar {
        0x2504..=0x250B | 0x254C..=0x254F => draw_dashes(&mut canvas, scalar, w, h, light),
        0x256D..=0x2570 => draw_corner(&mut canvas, scalar, w, h, light),
        0x2571..=0x2573 => draw_diagonals(&mut canvas, scalar, w, h, light),
        0x2550..=0x256C => draw_double(&mut canvas, arms(scalar)?, w, h, light),
        0x2500..=0x257F => draw_box(&mut canvas, arms(scalar)?, w, h, light),
        0x2580..=0x259F => draw_block(&mut canvas, scalar, w, h)?,
        0xE0B0..=0xE0B3 => draw_powerline(&mut canvas, scalar, w, h),
        _ => return None,
    }
    // The pen sits on the baseline; the sprite starts at the cell top.
    Some(canvas.finish(0, -(baseline.round() as i32)))
}

fn draw_box(canvas: &mut Canvas, arms: Arms, w: f32, h: f32, light: f32) {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let mut arm = |weight: Option<Weight>, horizontal: bool, positive: bool| {
        let Some(weight) = weight else { return };
        let thickness = weight.thickness(light);
        if thickness <= 0.0 {
            return;
        }
        let half = thickness / 2.0;
        match (horizontal, positive) {
            (true, true) => canvas.fill(cx - half, cy - half, w, cy + half),
            (true, false) => canvas.fill(0.0, cy - half, cx + half, cy + half),
            (false, true) => canvas.fill(cx - half, cy - half, cx + half, h),
            (false, false) => canvas.fill(cx - half, 0.0, cx + half, cy + half),
        }
    };
    arm(arms.right, true, true);
    arm(arms.left, true, false);
    arm(arms.down, false, true);
    arm(arms.up, false, false);
}

/// Joints of double lines (two light strokes a light gap apart) with double or light ones.
/// Each stroke stops at the perpendicular stroke it meets, so corners neither notch nor cross.
fn draw_double(canvas: &mut Canvas, arms: Arms, w: f32, h: f32, light: f32) {
    use Weight::Double;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let half = light / 2.0;
    let Arms {
        up,
        down,
        left,
        right,
    } = arms;
    // (arm, the one opposite, perpendicular arms on its negative and positive side,
    // horizontal, pointing right/down)
    for (arm, opposite, before, after, horizontal, positive) in [
        (right, left, up, down, true, true),
        (left, right, up, down, true, false),
        (down, up, left, right, false, true),
        (up, down, left, right, false, false),
    ] {
        let Some(weight) = arm else { continue };
        let crossing_double = before.or(after) == Some(Double);
        let sides: &[f32] = if weight == Double {
            &[-1.0, 1.0]
        } else {
            &[0.0]
        };
        for &side in sides {
            // How far along the arm the stroke starts: the near crossing stroke, the centre, or
            // the far one when it is the outside of a corner.
            let meets = if side == 0.0 {
                before.is_some() && after.is_some()
            } else if side < 0.0 {
                before.is_some()
            } else {
                after.is_some()
            };
            let start = match (crossing_double, meets, opposite.is_some()) {
                (false, ..) => 0.0,
                (true, _, true) if side == 0.0 => 0.0,
                (true, true, _) => light,
                (true, false, true) => 0.0,
                (true, false, false) => -light,
            } - half;
            let across = side * light;
            if horizontal {
                let (y0, y1) = (cy + across - half, cy + across + half);
                if positive {
                    canvas.fill(cx + start, y0, w, y1);
                } else {
                    canvas.fill(0.0, y0, cx - start, y1);
                }
            } else {
                let (x0, x1) = (cx + across - half, cx + across + half);
                if positive {
                    canvas.fill(x0, cy + start, x1, h);
                } else {
                    canvas.fill(x0, 0.0, x1, cy - start);
                }
            }
        }
    }
}

fn draw_dashes(canvas: &mut Canvas, scalar: u32, w: f32, h: f32, light: f32) {
    let (count, vertical) = match scalar {
        0x2504 | 0x2505 => (3, false),
        0x2506 | 0x2507 => (3, true),
        0x2508 | 0x2509 => (4, false),
        0x250A | 0x250B => (4, true),
        0x254C | 0x254D => (2, false),
        _ => (2, true),
    };
    let weight = if scalar.is_multiple_of(2) {
        Weight::Light
    } else {
        Weight::Heavy
    };
    let half = weight.thickness(light) / 2.0;
    let pitch = if vertical { h } else { w } / count as f32;
    let gap = (pitch / 3.0).round().max(1.0);
    for index in 0..count {
        // The gap trails each dash, so neighbouring cells continue the pattern.
        let start = (index as f32 * pitch).round();
        let end = (((index + 1) as f32 * pitch).round() - gap).max(start + 1.0);
        if vertical {
            canvas.fill(w / 2.0 - half, start, w / 2.0 + half, end);
        } else {
            canvas.fill(start, h / 2.0 - half, end, h / 2.0 + half);
        }
    }
}

fn draw_corner(canvas: &mut Canvas, scalar: u32, w: f32, h: f32, light: f32) {
    // Which way the two legs leave: right/left, down/up.
    let (sx, sy) = match scalar {
        0x256D => (1.0, 1.0),
        0x256E => (-1.0, 1.0),
        0x256F => (-1.0, -1.0),
        _ => (1.0, -1.0),
    };
    let (cx, cy) = (w / 2.0, h / 2.0);
    let radius = cx.min(cy);
    let (ox, oy) = (cx + sx * radius, cy + sy * radius);
    canvas.stroke(light, |x, y| {
        let (dx, dy) = ((x - ox) * sx, (y - oy) * sy);
        match (dx <= 0.0, dy <= 0.0) {
            (true, true) => Some(dx.hypot(dy) - radius),
            (false, true) => Some(y - cy),
            (true, false) => Some(x - cx),
            (false, false) => None,
        }
    });
}

fn draw_diagonals(canvas: &mut Canvas, scalar: u32, w: f32, h: f32, light: f32) {
    let length = w.hypot(h);
    if scalar != 0x2572 {
        canvas.stroke(light, |x, y| Some((h * x + w * y - w * h) / length));
    }
    if scalar != 0x2571 {
        canvas.stroke(light, |x, y| Some((h * x - w * y) / length));
    }
}

fn draw_block(canvas: &mut Canvas, scalar: u32, w: f32, h: f32) -> Option<()> {
    match scalar {
        0x2580 => canvas.fill(0.0, 0.0, w, h / 2.0),
        0x2581..=0x2588 => {
            let eighths = (scalar - 0x2580) as f32;
            canvas.fill(0.0, h - h * eighths / 8.0, w, h);
        }
        0x2589..=0x258F => {
            let eighths = 8.0 - (scalar - 0x2588) as f32;
            canvas.fill(0.0, 0.0, w * eighths / 8.0, h);
        }
        0x2590 => canvas.fill(w / 2.0, 0.0, w, h),
        0x2591..=0x2593 => {
            let level = match scalar {
                0x2591 => 0.25,
                0x2592 => 0.5,
                _ => 0.75,
            };
            canvas.fill(0.0, 0.0, w, h);
            for value in canvas.pixels.iter_mut() {
                *value = (f32::from(*value) * level).round() as u8;
            }
        }
        0x2594 => canvas.fill(0.0, 0.0, w, h / 8.0),
        0x2595 => canvas.fill(w * 7.0 / 8.0, 0.0, w, h),
        0x2596..=0x259F => {
            let quadrant = |canvas: &mut Canvas, index: u32| match index {
                0 => canvas.fill(0.0, 0.0, w / 2.0, h / 2.0),
                1 => canvas.fill(w / 2.0, 0.0, w, h / 2.0),
                2 => canvas.fill(0.0, h / 2.0, w / 2.0, h),
                _ => canvas.fill(w / 2.0, h / 2.0, w, h),
            };
            let mask = match scalar {
                0x2596 => 0b0100,
                0x2597 => 0b1000,
                0x2598 => 0b0001,
                0x2599 => 0b1101,
                0x259A => 0b1001,
                0x259B => 0b0111,
                0x259C => 0b1011,
                0x259D => 0b0010,
                0x259E => 0b0110,
                0x259F => 0b1110,
                _ => return None,
            };
            for index in 0..4 {
                if mask & (1 << index) != 0 {
                    quadrant(canvas, index);
                }
            }
        }
        _ => return None,
    }
    Some(())
}

fn draw_powerline(canvas: &mut Canvas, scalar: u32, w: f32, h: f32) {
    match scalar {
        0xE0B0 => canvas.fill_triangle([(0.0, 0.0), (w, h / 2.0), (0.0, h)]),
        0xE0B2 => canvas.fill_triangle([(w, 0.0), (0.0, h / 2.0), (w, h)]),
        0xE0B1 | 0xE0B3 => {
            // The outline minus itself shifted toward its back: two arms, no back edge.
            let shift = (w / 8.0).max(1.0) * 1.8;
            let (tip, back, toward) = if scalar == 0xE0B1 {
                ((w, h / 2.0), 0.0, -shift)
            } else {
                ((0.0, h / 2.0), w, shift)
            };
            canvas.fill_triangle([(back, 0.0), tip, (back, h)]);
            let mut hole = Canvas::new(canvas.width, canvas.height);
            hole.fill_triangle([
                (back + toward, 0.0),
                (tip.0 + toward, tip.1),
                (back + toward, h),
            ]);
            for (value, cut) in canvas.pixels.iter_mut().zip(hole.pixels) {
                *value = value.saturating_sub(cut);
            }
        }
        _ => {}
    }
}

fn arms(scalar: u32) -> Option<Arms> {
    use Weight::{Double, Heavy, Light};

    let both = |weight: Weight, horizontal: bool| {
        if horizontal {
            Arms {
                left: Some(weight),
                right: Some(weight),
                ..Default::default()
            }
        } else {
            Arms {
                up: Some(weight),
                down: Some(weight),
                ..Default::default()
            }
        }
    };
    let pair = |index: u32| -> (Weight, Weight) {
        match index {
            0 => (Light, Light),
            1 => (Heavy, Light),
            2 => (Light, Heavy),
            _ => (Heavy, Heavy),
        }
    };

    Some(match scalar {
        0x2500 => both(Light, true),
        0x2501 => both(Heavy, true),
        0x2502 => both(Light, false),
        0x2503 => both(Heavy, false),
        0x250C..=0x250F => {
            let (a, b) = pair(scalar - 0x250C);
            Arms {
                right: Some(a),
                down: Some(b),
                ..Default::default()
            }
        }
        0x2510..=0x2513 => {
            let (a, b) = pair(scalar - 0x2510);
            Arms {
                left: Some(a),
                down: Some(b),
                ..Default::default()
            }
        }
        0x2514..=0x2517 => {
            let (a, b) = pair(scalar - 0x2514);
            Arms {
                right: Some(a),
                up: Some(b),
                ..Default::default()
            }
        }
        0x2518..=0x251B => {
            let (a, b) = pair(scalar - 0x2518);
            Arms {
                left: Some(a),
                up: Some(b),
                ..Default::default()
            }
        }
        0x251C..=0x2523 => tee(scalar - 0x251C, Side::Right),
        0x2524..=0x252B => tee(scalar - 0x2524, Side::Left),
        0x252C..=0x2533 => tee(scalar - 0x252C, Side::Down),
        0x2534..=0x253B => tee(scalar - 0x2534, Side::Up),
        0x253C..=0x254B => cross(scalar - 0x253C),
        0x2550 => both(Double, true),
        0x2551 => both(Double, false),
        0x2552..=0x256C => double_joint(scalar)?,
        0x2574 => Arms {
            left: Some(Light),
            ..Default::default()
        },
        0x2575 => Arms {
            up: Some(Light),
            ..Default::default()
        },
        0x2576 => Arms {
            right: Some(Light),
            ..Default::default()
        },
        0x2577 => Arms {
            down: Some(Light),
            ..Default::default()
        },
        0x2578 => Arms {
            left: Some(Heavy),
            ..Default::default()
        },
        0x2579 => Arms {
            up: Some(Heavy),
            ..Default::default()
        },
        0x257A => Arms {
            right: Some(Heavy),
            ..Default::default()
        },
        0x257B => Arms {
            down: Some(Heavy),
            ..Default::default()
        },
        0x257C => Arms {
            left: Some(Light),
            right: Some(Heavy),
            ..Default::default()
        },
        0x257D => Arms {
            up: Some(Light),
            down: Some(Heavy),
            ..Default::default()
        },
        0x257E => Arms {
            left: Some(Heavy),
            right: Some(Light),
            ..Default::default()
        },
        0x257F => Arms {
            up: Some(Heavy),
            down: Some(Light),
            ..Default::default()
        },
        _ => return None,
    })
}

enum Side {
    Up,
    Down,
    Left,
    Right,
}

fn tee(index: u32, stem: Side) -> Arms {
    use Weight::{Heavy, Light};
    let heavy = |set: bool| if set { Heavy } else { Light };
    // Unicode orders vertical tees and horizontal tees differently.
    let (stem_heavy, first, second) = match stem {
        Side::Right | Side::Left => (
            matches!(index, 1 | 5 | 6 | 7),
            matches!(index, 2 | 4 | 5 | 7),
            matches!(index, 3 | 4 | 6 | 7),
        ),
        Side::Up | Side::Down => (index >= 4, index % 2 == 1, index % 4 >= 2),
    };
    let (stem_weight, first, second) = (heavy(stem_heavy), heavy(first), heavy(second));
    let mut arms = Arms::default();
    match stem {
        Side::Right => {
            arms.right = Some(stem_weight);
            arms.up = Some(first);
            arms.down = Some(second);
        }
        Side::Left => {
            arms.left = Some(stem_weight);
            arms.up = Some(first);
            arms.down = Some(second);
        }
        Side::Down => {
            arms.down = Some(stem_weight);
            arms.left = Some(first);
            arms.right = Some(second);
        }
        Side::Up => {
            arms.up = Some(stem_weight);
            arms.left = Some(first);
            arms.right = Some(second);
        }
    }
    arms
}

fn cross(index: u32) -> Arms {
    let heavy = |set: &[u32]| {
        Some(if set.contains(&index) {
            Weight::Heavy
        } else {
            Weight::Light
        })
    };
    Arms {
        up: heavy(&[4, 6, 7, 8, 11, 13, 14, 15]),
        down: heavy(&[5, 6, 9, 10, 12, 13, 14, 15]),
        left: heavy(&[1, 3, 7, 9, 11, 12, 13, 15]),
        right: heavy(&[2, 3, 8, 10, 11, 12, 14, 15]),
    }
}

fn double_joint(scalar: u32) -> Option<Arms> {
    use Weight::{Double, Light};
    let (h, v) = match (scalar - 0x2552) % 3 {
        0 => (Double, Light),
        1 => (Light, Double),
        _ => (Double, Double),
    };
    let mut arms = Arms::default();
    match scalar {
        0x2552..=0x2554 => {
            arms.right = Some(h);
            arms.down = Some(v);
        }
        0x2555..=0x2557 => {
            arms.left = Some(h);
            arms.down = Some(v);
        }
        0x2558..=0x255A => {
            arms.right = Some(h);
            arms.up = Some(v);
        }
        0x255B..=0x255D => {
            arms.left = Some(h);
            arms.up = Some(v);
        }
        0x255E..=0x2560 => {
            arms.right = Some(h);
            arms.up = Some(v);
            arms.down = Some(v);
        }
        0x2561..=0x2563 => {
            arms.left = Some(h);
            arms.up = Some(v);
            arms.down = Some(v);
        }
        0x2564..=0x2566 => {
            arms.left = Some(h);
            arms.right = Some(h);
            arms.down = Some(v);
        }
        0x2567..=0x2569 => {
            arms.left = Some(h);
            arms.right = Some(h);
            arms.up = Some(v);
        }
        0x256A..=0x256C => {
            arms.left = Some(h);
            arms.right = Some(h);
            arms.up = Some(v);
            arms.down = Some(v);
        }
        _ => return None,
    }
    Some(arms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_reach_the_cell_edges_they_point_at() {
        let horizontal = draw(0x2500, 1, 8.0, 16.0, 12.0).expect("horizontal");
        let row = (horizontal.height / 2) as usize * horizontal.width as usize;
        assert!(horizontal.pixels[row * 4 + 3] > 0, "left edge is covered");
        let last = row + horizontal.width as usize - 1;
        assert!(horizontal.pixels[last * 4 + 3] > 0, "right edge is covered");

        let vertical = draw(0x2502, 1, 8.0, 16.0, 12.0).expect("vertical");
        let column = (vertical.width / 2) as usize;
        assert!(vertical.pixels[column * 4 + 3] > 0, "top edge is covered");
        let bottom = ((vertical.height - 1) * vertical.width) as usize + column;
        assert!(
            vertical.pixels[bottom * 4 + 3] > 0,
            "bottom edge is covered"
        );
    }

    #[test]
    fn blocks_cover_what_they_name() {
        let full = draw(0x2588, 1, 8.0, 16.0, 12.0).expect("full block");
        assert!(
            full.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|texel| texel[3] == 0xff),
            "the full block leaves no gap"
        );
        let lower = draw(0x2584, 1, 8.0, 16.0, 12.0).expect("lower half");
        let covered = lower
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|texel| texel[3] > 0)
            .count();
        let total = (lower.width * lower.height) as usize;
        assert_eq!(covered, total / 2, "the lower half is exactly half");

        let wide = draw(0x2588, 2, 8.0, 16.0, 12.0).expect("2-column full block");
        assert_eq!(wide.width, 16);
    }

    #[test]
    fn thin_powerline_separators_have_no_back_edge() {
        for (scalar, back, tip) in [(0xE0B1, 0, 15), (0xE0B3, 15, 0)] {
            let glyph = draw(scalar, 1, 16.0, 32.0, 24.0).expect("separator");
            let alpha = |x: u32, y: u32| glyph.pixels[((y * glyph.width + x) * 4 + 3) as usize];
            let middle = glyph.height / 2;
            assert_eq!(
                alpha(back, middle),
                0,
                "{scalar:X}: the back edge stays open"
            );
            assert!(alpha(tip, middle) > 0, "{scalar:X}: the tip is drawn");
        }
    }

    fn covered(glyph: &RasterizedGlyph, x: u32, y: u32) -> bool {
        glyph.pixels[((y * glyph.width + x) * 4 + 3) as usize] > 0
    }

    #[test]
    fn every_claimed_codepoint_draws_something() {
        for scalar in (0x2500..=0x259F).chain(0xE0B0..=0xE0B3) {
            assert!(handles(scalar));
            let glyph = draw(scalar, 1, 8.0, 16.0, 12.0)
                .unwrap_or_else(|| panic!("{scalar:X} is claimed but not drawn"));
            assert!(
                glyph.pixels.iter().any(|value| *value > 0),
                "{scalar:X} is blank"
            );
        }
    }

    #[test]
    fn rounded_corners_reach_only_their_two_edges() {
        // (codepoint, left, right, top, bottom)
        for (scalar, left, right, top, bottom) in [
            (0x256D, false, true, false, true),
            (0x256E, true, false, false, true),
            (0x256F, true, false, true, false),
            (0x2570, false, true, true, false),
        ] {
            let glyph = draw(scalar, 1, 9.0, 17.0, 13.0).expect("corner");
            assert_eq!(covered(&glyph, 0, 8), left, "{scalar:X} left");
            assert_eq!(covered(&glyph, 8, 8), right, "{scalar:X} right");
            assert_eq!(covered(&glyph, 4, 0), top, "{scalar:X} top");
            assert_eq!(covered(&glyph, 4, 16), bottom, "{scalar:X} bottom");
        }
    }

    #[test]
    fn double_corners_nest_without_notches() {
        // Strokes sit on pixels 3 and 5 across, 7 and 9 down.
        let corner = draw(0x2554, 1, 9.0, 17.0, 13.0).expect("double corner");
        assert!(covered(&corner, 3, 7), "the outer corner is closed");
        assert!(covered(&corner, 5, 9), "the inner corner is closed");
        assert!(!covered(&corner, 4, 8), "the gap turns the corner");
        assert!(
            !covered(&corner, 4, 9),
            "the inner stroke stops at the corner"
        );

        // ╒ is single down, double right.
        let mixed = draw(0x2552, 1, 9.0, 17.0, 13.0).expect("mixed corner");
        assert!(covered(&mixed, 8, 7) && covered(&mixed, 8, 9));
        assert!(!covered(&mixed, 8, 8));
        assert!(covered(&mixed, 4, 16));
        assert!(!covered(&mixed, 3, 16) && !covered(&mixed, 5, 16));
    }

    #[test]
    fn mixed_weight_joints_follow_their_names() {
        let weights = |scalar| {
            let arms = arms(scalar).expect("a joint");
            [arms.up, arms.down, arms.left, arms.right].map(|arm| arm == Some(Weight::Heavy))
        };
        // [up, down, left, right]
        assert_eq!(weights(0x251D), [false, false, false, true]); // ┝
        assert_eq!(weights(0x2520), [true, true, false, false]); // ┠
        assert_eq!(weights(0x2529), [true, false, true, false]); // ┩
        assert_eq!(weights(0x252D), [false, false, true, false]); // ┭
        assert_eq!(weights(0x253F), [false, false, true, true]); // ┿
        assert_eq!(weights(0x2542), [true, true, false, false]); // ╂
        assert_eq!(weights(0x2547), [true, false, true, true]); // ╇
    }

    #[test]
    fn only_the_drawn_ranges_are_claimed() {
        assert!(handles(0x2500) && handles(0x259F) && handles(0xE0B0));
        assert!(!handles('A' as u32) && !handles(0x2600));
        assert!(draw('A' as u32, 1, 8.0, 16.0, 12.0).is_none());
    }
}
