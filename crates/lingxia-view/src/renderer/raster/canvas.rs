//! Device-pixel boxes and premultiplied RGBA8 blending.

/// One premultiplied RGBA8 pixel, in memory order.
pub(crate) type Px = [u8; 4];

/// A device-pixel box `[x0, x1) × [y0, y1)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
    pub const EMPTY: Self = Self {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };

    pub fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub fn frame(width: u16, height: u16) -> Self {
        Self::new(0, 0, i32::from(width), i32::from(height))
    }

    /// The pixels `[x0, y0, x1, y1]` touches, clamped to a sane range.
    pub fn covering(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        let clamp = |v: f64| v.clamp(-1_000_000.0, 1_000_000.0);
        if !(x0 < x1 && y0 < y1) {
            return Self::EMPTY;
        }
        Self::new(
            clamp(x0.floor()) as i32,
            clamp(y0.floor()) as i32,
            clamp(x1.ceil()) as i32,
            clamp(y1.ceil()) as i32,
        )
    }

    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub fn width(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }

    pub fn height(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }

    pub fn area(&self) -> usize {
        self.width() * self.height()
    }

    pub fn intersect(&self, other: &Self) -> Self {
        let r = Self::new(
            self.x0.max(other.x0),
            self.y0.max(other.y0),
            self.x1.min(other.x1),
            self.y1.min(other.y1),
        );
        if r.is_empty() { Self::EMPTY } else { r }
    }

    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self::new(
            self.x0.min(other.x0),
            self.y0.min(other.y0),
            self.x1.max(other.x1),
            self.y1.max(other.y1),
        )
    }

    pub fn inflate(&self, by: i32) -> Self {
        if self.is_empty() {
            return *self;
        }
        Self::new(self.x0 - by, self.y0 - by, self.x1 + by, self.y1 + by)
    }
}

/// `x / 255`, rounded, for `x <= 255 * 255`.
#[inline(always)]
pub(crate) fn div255(x: u32) -> u32 {
    let x = x + 128;
    (x + (x >> 8)) >> 8
}

/// `pixel` scaled by `amount / 255`.
#[inline(always)]
pub(crate) fn scale(pixel: Px, amount: u8) -> Px {
    let a = u32::from(amount);
    [
        div255(u32::from(pixel[0]) * a) as u8,
        div255(u32::from(pixel[1]) * a) as u8,
        div255(u32::from(pixel[2]) * a) as u8,
        div255(u32::from(pixel[3]) * a) as u8,
    ]
}

/// `src` over `dst`.
#[inline(always)]
pub(crate) fn over(src: Px, dst: Px) -> Px {
    let inv = 255 - u32::from(src[3]);
    [
        (u32::from(src[0]) + div255(u32::from(dst[0]) * inv)).min(255) as u8,
        (u32::from(src[1]) + div255(u32::from(dst[1]) * inv)).min(255) as u8,
        (u32::from(src[2]) + div255(u32::from(dst[2]) * inv)).min(255) as u8,
        (u32::from(src[3]) + div255(u32::from(dst[3]) * inv)).min(255) as u8,
    ]
}

/// A solid premultiplied `color` over `dst`, through `coverage` when there is one.
pub(crate) fn blend_solid(dst: &mut [Px], color: Px, coverage: Option<&[u8]>) {
    match coverage {
        None if color[3] == 255 => dst.fill(color),
        None if color[3] == 0 => {}
        None => {
            for d in dst.iter_mut() {
                *d = over(color, *d);
            }
        }
        Some(coverage) => {
            let opaque = color[3] == 255;
            for (d, &c) in dst.iter_mut().zip(coverage) {
                match c {
                    0 => {}
                    255 if opaque => *d = color,
                    255 => *d = over(color, *d),
                    c => *d = over(scale(color, c), *d),
                }
            }
        }
    }
}

/// Per-pixel premultiplied `src` over `dst`, through `coverage` when there is one.
pub(crate) fn blend_colors(dst: &mut [Px], src: &[Px], coverage: Option<&[u8]>) {
    match coverage {
        None => {
            for (d, &s) in dst.iter_mut().zip(src) {
                match s[3] {
                    255 => *d = s,
                    0 => {}
                    _ => *d = over(s, *d),
                }
            }
        }
        Some(coverage) => {
            for ((d, &s), &c) in dst.iter_mut().zip(src).zip(coverage) {
                match (c, s[3]) {
                    (0, _) | (_, 0) => {}
                    (255, 255) => *d = s,
                    (255, _) => *d = over(s, *d),
                    (c, _) => *d = over(scale(s, c), *d),
                }
            }
        }
    }
}

/// Removes `coverage` from `dst`: what lies below the surface shows there.
pub(crate) fn clear(dst: &mut [Px], coverage: Option<&[u8]>) {
    match coverage {
        None => dst.fill([0; 4]),
        Some(coverage) => {
            for (d, &c) in dst.iter_mut().zip(coverage) {
                match c {
                    0 => {}
                    255 => *d = [0; 4],
                    c => *d = scale(*d, 255 - c),
                }
            }
        }
    }
}

/// `src` scaled by `alpha` over `dst`.
pub(crate) fn blend_alpha(dst: &mut [Px], src: &[Px], alpha: u8) {
    if alpha == 255 {
        return blend_colors(dst, src, None);
    }
    if alpha == 0 {
        return;
    }
    for (d, &s) in dst.iter_mut().zip(src) {
        if s[3] != 0 {
            *d = over(scale(s, alpha), *d);
        }
    }
}

/// Rows of a premultiplied surface covering `rect` of the frame.
pub(crate) struct Surface {
    pub px: Vec<Px>,
    pub rect: IRect,
}

impl Surface {
    /// A transparent surface over `rect`, reusing `px`'s allocation.
    pub fn cleared(mut px: Vec<Px>, rect: IRect) -> Self {
        px.clear();
        px.resize(rect.area(), [0; 4]);
        Self { px, rect }
    }

    /// Row `y` of the surface, `x0..x1` in frame pixels.
    pub fn row_mut(&mut self, y: i32, x0: i32, x1: i32) -> &mut [Px] {
        row_mut(&mut self.px, self.rect, y, x0, x1)
    }

    pub fn row(&self, y: i32, x0: i32, x1: i32) -> &[Px] {
        let stride = self.rect.width();
        let start = (y - self.rect.y0) as usize * stride + (x0 - self.rect.x0) as usize;
        &self.px[start..start + (x1 - x0) as usize]
    }
}

/// Row `y`, `x0..x1` in frame pixels, of `px` covering `rect`.
pub(crate) fn row_mut(px: &mut [Px], rect: IRect, y: i32, x0: i32, x1: i32) -> &mut [Px] {
    let stride = rect.width();
    let start = (y - rect.y0) as usize * stride + (x0 - rect.x0) as usize;
    &mut px[start..start + (x1 - x0) as usize]
}

/// A colour as premultiplied RGBA8.
pub(crate) fn premultiply([r, g, b, a]: [u8; 4]) -> Px {
    [
        div255(u32::from(r) * u32::from(a)) as u8,
        div255(u32::from(g) * u32::from(a)) as u8,
        div255(u32::from(b) * u32::from(a)) as u8,
        a,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn division_by_255_rounds_exactly_over_the_whole_range() {
        for x in 0..=255 * 255 {
            assert_eq!(div255(x), (x as f64 / 255.0).round() as u32, "{x}");
        }
    }

    #[test]
    fn blending_keeps_premultiplied_channels_within_alpha() {
        let mut row = [[10, 20, 30, 40], [200, 100, 0, 255], [0, 0, 0, 0]];
        blend_solid(
            &mut row,
            premultiply([255, 0, 0, 128]),
            Some(&[255, 128, 64]),
        );
        for pixel in row {
            assert!(pixel[..3].iter().all(|c| *c <= pixel[3]), "{pixel:?}");
        }
        let mut row = [[0, 0, 0, 255]; 2];
        blend_solid(&mut row, [255, 255, 255, 255], None);
        assert_eq!(row, [[255; 4]; 2]);
        clear(&mut row, Some(&[255, 128]));
        assert_eq!(row[0], [0; 4]);
        assert_eq!(row[1], [127; 4]);
    }

    #[test]
    fn boxes_intersect_and_cover_fractional_extents() {
        let a = IRect::covering(0.5, 0.5, 10.2, 3.0);
        assert_eq!(a, IRect::new(0, 0, 11, 3));
        assert_eq!(
            a.intersect(&IRect::new(5, 1, 20, 2)),
            IRect::new(5, 1, 11, 2)
        );
        assert!(a.intersect(&IRect::new(20, 20, 30, 30)).is_empty());
        assert_eq!(IRect::EMPTY.union(&a), a);
    }
}
