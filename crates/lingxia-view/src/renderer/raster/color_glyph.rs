//! Colour glyphs as small premultiplied images: COLR layers painted with the raster's own
//! filler and gradients, embedded bitmaps decoded and scaled.
use super::canvas::{self, IRect, Px};
use super::fill::fill;
use super::shader::{GradientShader, ImageShader, Shader};
use crate::pixmap::Pixmap;
use kurbo::{Affine, BezPath, Point, Rect, Shape};
use peniko::color::{AlphaColor, DynamicColor, Srgb};
use skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform};
use skrifa::instance::{NormalizedCoord, Size};
use skrifa::outline::DrawSettings;
use skrifa::raw::TableProvider;
use skrifa::raw::types::BoundingBox;
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// A colour glyph's pixels over `rect`, relative to the whole pixel of its origin.
pub(crate) struct GlyphImage {
    pub rect: IRect,
    pub px: Vec<Px>,
}

impl GlyphImage {
    pub fn bytes(&self) -> usize {
        self.px.len() * 4
    }
}

/// Glyph `gid` in colour at `size` pixels per em, its origin at `offset` into pixel `(0, 0)`;
/// `None` when the face draws it as a plain outline. `foreground` (unpremultiplied) fills
/// the layers that take the text's colour.
pub(crate) fn render(
    font: &FontRef,
    gid: u32,
    size: f32,
    coords: &[NormalizedCoord],
    skew: f64,
    offset: [f64; 2],
    foreground: [u8; 4],
) -> Option<GlyphImage> {
    let gid = GlyphId::new(gid);
    let place = Affine::translate((offset[0], offset[1]))
        * Affine::new([1.0, 0.0, -skew, 1.0, 0.0, 0.0])
        * Affine::FLIP_Y;
    if let Some(glyph) = font.color_glyphs().get(gid) {
        let upem = font.head().ok()?.units_per_em();
        let scale = f64::from(size) / f64::from(upem.max(1));
        let em = f64::from(size);
        // The clip box when the glyph has one, else a generous em box cropped afterwards.
        let reach = glyph
            .bounding_box(coords, Size::new(size))
            .map(|b| {
                Rect::new(
                    f64::from(b.x_min),
                    f64::from(b.y_min),
                    f64::from(b.x_max),
                    f64::from(b.y_max),
                )
            })
            .unwrap_or(Rect::new(-0.5 * em, -0.6 * em, 2.0 * em, 1.5 * em));
        let bounds = place.transform_rect_bbox(reach);
        let rect = IRect::covering(bounds.x0, bounds.y0, bounds.x1, bounds.y1).inflate(1);
        if rect.is_empty() || rect.area() > 1 << 22 {
            return None;
        }
        let mut canvas = Canvas {
            font,
            coords,
            foreground,
            rect,
            transforms: vec![place * Affine::scale(scale)],
            clips: Vec::new(),
            layers: vec![(vec![[0; 4]; rect.area()], CompositeMode::SrcOver)],
            colors: vec![[0; 4]; rect.width()],
        };
        glyph.paint(coords, &mut canvas).ok()?;
        let px = canvas.layers.pop()?.0;
        return Some(crop(GlyphImage { rect, px }));
    }
    bitmap(font, gid, size, offset)
}

/// An embedded bitmap's pixels and where they sit.
struct Strike {
    pixels: Pixmap,
    /// The image box's left and bottom, in font units.
    bearing: [f32; 2],
    /// The image's offset in it, in strike pixels.
    inner: [f32; 2],
    ppem: [f32; 2],
    bottom_left: bool,
}

/// `sbix` decoded here, since its system emoji fonts also use `emjc` images and references;
/// `CBDT` and `EBDT` through skrifa.
fn strike(font: &FontRef, gid: GlyphId, size: f32) -> Option<Strike> {
    if let Ok(sbix) = font.sbix() {
        return sbix_strike(font, &sbix, gid, size);
    }
    let glyph = font.bitmap_strikes().glyph_for_size(Size::new(size), gid)?;
    let pixels = match glyph.data {
        skrifa::bitmap::BitmapData::Png(data) => png(data)?,
        skrifa::bitmap::BitmapData::Bgra(data) => {
            let (w, h) = (
                u16::try_from(glyph.width).ok()?,
                u16::try_from(glyph.height).ok()?,
            );
            let mut pixels = Pixmap::new(w, h);
            let out = pixels.data_as_u8_slice_mut();
            if data.len() < out.len() {
                return None;
            }
            for (o, p) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(data.as_chunks::<4>().0)
            {
                o.copy_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
            pixels
        }
        skrifa::bitmap::BitmapData::Mask(_) => return None,
    };
    Some(Strike {
        pixels,
        bearing: [glyph.bearing_x, glyph.bearing_y],
        inner: [glyph.inner_bearing_x, glyph.inner_bearing_y],
        ppem: [glyph.ppem_x, glyph.ppem_y],
        bottom_left: matches!(glyph.placement_origin, skrifa::bitmap::Origin::BottomLeft),
    })
}

/// The strike of the exact size, else the nearest larger, else the nearest smaller, that has
/// the glyph; its box is the outline's left bearing and bottom, as CoreText places it.
fn sbix_strike(
    font: &FontRef,
    sbix: &skrifa::raw::tables::sbix::Sbix,
    gid: GlyphId,
    size: f32,
) -> Option<Strike> {
    let (strike, glyph) = sbix
        .strikes()
        .iter()
        .filter_map(|strike| {
            let strike = strike.ok()?;
            let glyph = strike.glyph_data(gid).ok()??;
            Some((strike, glyph))
        })
        .min_by_key(|(strike, _)| {
            let ppem = strike.ppem();
            if f32::from(ppem) >= size {
                (false, ppem)
            } else {
                (true, u16::MAX - ppem)
            }
        })?;
    let (data, mirror) = match &glyph.graphic_type().to_be_bytes() {
        // A reference to another glyph's image in this strike, `flip` mirrored.
        kind @ (b"dupe" | b"flip") => {
            let to = u16::from_be_bytes(glyph.data().get(..2)?.try_into().ok()?);
            let target = strike.glyph_data(GlyphId::new(to.into())).ok()??;
            (target, kind == b"flip")
        }
        _ => (glyph.clone(), false),
    };
    let mut pixels = match &data.graphic_type().to_be_bytes() {
        b"png " => png(data.data())?,
        b"emjc" => {
            let (w, h, straight) = super::emjc::decode(data.data())?;
            let mut pixels = Pixmap::new(w, h);
            for (out, p) in pixels
                .data_as_u8_slice_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(straight)
            {
                out.copy_from_slice(&canvas::premultiply(p));
            }
            pixels
        }
        _ => return None,
    };
    if mirror {
        let w = usize::from(pixels.width());
        for line in pixels.data_as_u8_slice_mut().chunks_exact_mut(w * 4) {
            for x in 0..w / 2 {
                for c in 0..4 {
                    line.swap(x * 4 + c, (w - 1 - x) * 4 + c);
                }
            }
        }
    }
    let metrics = font.glyph_metrics(Size::unscaled(), skrifa::instance::LocationRef::default());
    let ppem = f32::from(strike.ppem());
    Some(Strike {
        pixels,
        bearing: [
            metrics.left_side_bearing(gid).unwrap_or_default(),
            metrics.bounds(gid).unwrap_or_default().y_min,
        ],
        inner: [
            f32::from(glyph.origin_offset_x()),
            f32::from(glyph.origin_offset_y()),
        ],
        ppem: [ppem, ppem],
        bottom_left: true,
    })
}

/// A PNG's pixels, premultiplied.
fn png(data: &[u8]) -> Option<Pixmap> {
    let decoded = image::load_from_memory_with_format(data, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (w, h) = decoded.dimensions();
    let mut pixels = Pixmap::new(u16::try_from(w).ok()?, u16::try_from(h).ok()?);
    for (out, p) in pixels
        .data_as_u8_slice_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(decoded.pixels())
    {
        out.copy_from_slice(&canvas::premultiply(p.0));
    }
    Some(pixels)
}

/// An embedded bitmap glyph, scaled to `size`.
fn bitmap(font: &FontRef, gid: GlyphId, size: f32, offset: [f64; 2]) -> Option<GlyphImage> {
    let Strike {
        pixels,
        bearing,
        inner,
        ppem,
        bottom_left,
    } = strike(font, gid, size)?;
    let upem = f64::from(font.head().ok()?.units_per_em().max(1));
    let units = f64::from(size) / upem;
    let (sx, sy) = (f64::from(size / ppem[0]), f64::from(size / ppem[1]));
    let origin_shift = if bottom_left {
        -f64::from(pixels.height())
    } else {
        0.0
    };
    let transform = Affine::translate((
        offset[0] + f64::from(bearing[0]) * units,
        offset[1] - f64::from(bearing[1]) * units,
    )) * Affine::scale_non_uniform(sx, sy)
        * Affine::translate((f64::from(inner[0]), -f64::from(inner[1]) + origin_shift));
    let bounds = transform.transform_rect_bbox(Rect::new(
        0.0,
        0.0,
        f64::from(pixels.width()),
        f64::from(pixels.height()),
    ));
    let rect = IRect::covering(bounds.x0, bounds.y0, bounds.x1, bounds.y1);
    if rect.is_empty() || rect.area() > 1 << 22 {
        return None;
    }
    let shader = ImageShader::new(&pixels, transform)?;
    let mut px = vec![[0; 4]; rect.area()];
    for (row, y) in px.chunks_exact_mut(rect.width()).zip(rect.y0..rect.y1) {
        shader.shade(y, rect.x0, row);
    }
    // The image's own edges: outside the bitmap nothing is drawn.
    let inside = fill(bounds.path_elements(0.1), Affine::IDENTITY, rect, 0)?;
    for (p, c) in px.iter_mut().zip(&inside.data) {
        *p = canvas::scale(*p, *c);
    }
    Some(GlyphImage { rect, px })
}

/// `image` without its transparent border.
fn crop(image: GlyphImage) -> GlyphImage {
    let GlyphImage { rect, px } = image;
    let w = rect.width();
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, p) in px.iter().enumerate() {
        if p[3] != 0 {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x0 >= x1 {
        return GlyphImage {
            rect: IRect::EMPTY,
            px: Vec::new(),
        };
    }
    let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        out.extend_from_slice(&px[y * w + x0..y * w + x1]);
    }
    GlyphImage {
        rect: IRect::new(
            rect.x0 + x0 as i32,
            rect.y0 + y0 as i32,
            rect.x0 + x1 as i32,
            rect.y0 + y1 as i32,
        ),
        px: out,
    }
}

/// Paints a COLR glyph's layers into `rect`.
struct Canvas<'a> {
    font: &'a FontRef<'a>,
    coords: &'a [NormalizedCoord],
    foreground: [u8; 4],
    rect: IRect,
    /// Font units to device pixels, innermost last.
    transforms: Vec<Affine>,
    /// Coverage over `rect` of every clip so far, innermost last.
    clips: Vec<Vec<u8>>,
    /// Pixels over `rect` and how each merges into the one below.
    layers: Vec<(Vec<Px>, CompositeMode)>,
    colors: Vec<Px>,
}

impl Canvas<'_> {
    fn transform(&self) -> Affine {
        *self.transforms.last().expect("a base transform")
    }

    /// Clips to `path` (current space) intersected with the clips so far.
    fn clip_to(&mut self, path: Option<BezPath>) {
        let rect = self.rect;
        let mut coverage = vec![0u8; rect.area()];
        if let Some(mask) = path.and_then(|p| fill(p.iter(), self.transform(), rect, 0)) {
            for row in 0..mask.h {
                let y = (mask.y - rect.y0) as usize + row;
                let x = (mask.x - rect.x0) as usize;
                coverage[y * rect.width() + x..y * rect.width() + x + mask.w]
                    .copy_from_slice(&mask.data[row * mask.w..(row + 1) * mask.w]);
            }
        }
        if let Some(outer) = self.clips.last() {
            for (c, o) in coverage.iter_mut().zip(outer) {
                *c = canvas::div255(u32::from(*c) * u32::from(*o)) as u8;
            }
        }
        self.clips.push(coverage);
    }

    fn color(&self, palette_index: u16, alpha: f32) -> AlphaColor<Srgb> {
        let [r, g, b, a] = if palette_index == u16::MAX {
            Some(self.foreground)
        } else {
            self.font
                .cpal()
                .ok()
                .and_then(|cpal| cpal.color_records_array()?.ok())
                .and_then(|records| records.get(usize::from(palette_index)).copied())
                .map(|c| [c.red, c.green, c.blue, c.alpha])
        }
        .unwrap_or([0, 0, 0, 255]);
        AlphaColor::from_rgba8(r, g, b, a).multiply_alpha(alpha)
    }

    fn gradient(
        &self,
        gradient: peniko::Gradient,
        stops: &[ColorStop],
        extend: Extend,
    ) -> peniko::Gradient {
        let stops: Vec<peniko::ColorStop> = stops
            .iter()
            .map(|s| peniko::ColorStop {
                offset: s.offset,
                color: DynamicColor::from_alpha_color(self.color(s.palette_index, s.alpha)),
            })
            .collect();
        gradient
            .with_extend(match extend {
                Extend::Repeat => peniko::Extend::Repeat,
                Extend::Reflect => peniko::Extend::Reflect,
                _ => peniko::Extend::Pad,
            })
            .with_stops(stops.as_slice())
    }
}

fn point(p: skrifa::raw::types::Point<f32>) -> Point {
    Point::new(f64::from(p.x), f64::from(p.y))
}

impl ColorPainter for Canvas<'_> {
    fn push_transform(&mut self, t: Transform) {
        let t = Affine::new([t.xx, t.yx, t.xy, t.yy, t.dx, t.dy].map(f64::from));
        self.transforms.push(self.transform() * t);
    }

    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        let path = self
            .font
            .outline_glyphs()
            .get(glyph_id)
            .and_then(|outline| {
                let mut pen = super::glyph::Pen::default();
                outline
                    .draw(
                        DrawSettings::unhinted(Size::unscaled(), self.coords),
                        &mut pen,
                    )
                    .ok()?;
                Some(pen.0)
            });
        self.clip_to(path);
    }

    fn push_clip_box(&mut self, b: BoundingBox<f32>) {
        let rect = Rect::new(
            f64::from(b.x_min),
            f64::from(b.y_min),
            f64::from(b.x_max),
            f64::from(b.y_max),
        );
        self.clip_to(Some(rect.to_path(0.1)));
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let shader = match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => {
                let c = self.color(palette_index, alpha).premultiply().to_rgba8();
                Err([c.r, c.g, c.b, c.a])
            }
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => Ok(self.gradient(
                peniko::Gradient::new_linear(point(p0), point(p1)),
                color_stops,
                extend,
            )),
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => Ok(self.gradient(
                peniko::Gradient::new_two_point_radial(point(c0), r0, point(c1), r1),
                color_stops,
                extend,
            )),
            // Angles turn counter-clockwise in the glyph's y-up space, as the shader measures
            // them there.
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => Ok(self.gradient(
                peniko::Gradient::new_sweep(
                    point(c0),
                    start_angle.to_radians(),
                    if end_angle == start_angle {
                        end_angle + 0.01
                    } else {
                        end_angle
                    }
                    .to_radians(),
                ),
                color_stops,
                extend,
            )),
        };
        let shader = match shader {
            Ok(gradient) => match GradientShader::new(&gradient, self.transform()) {
                Some(shader) => Ok(shader),
                None => return,
            },
            Err(color) => Err(color),
        };
        let rect = self.rect;
        let w = rect.width();
        let clip = self.clips.last();
        let target = &mut self.layers.last_mut().expect("a base layer").0;
        for (row, y) in (rect.y0..rect.y1).enumerate() {
            let dst = &mut target[row * w..(row + 1) * w];
            let coverage = clip.map(|c| &c[row * w..(row + 1) * w]);
            match &shader {
                Ok(shader) => {
                    shader.shade(y, rect.x0, &mut self.colors);
                    canvas::blend_colors(dst, &self.colors, coverage);
                }
                Err(color) => canvas::blend_solid(dst, *color, coverage),
            }
        }
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        self.layers.push((vec![[0; 4]; self.rect.area()], mode));
    }

    fn pop_layer_with_mode(&mut self, _mode: CompositeMode) {
        if self.layers.len() < 2 {
            return;
        }
        let (source, mode) = self.layers.pop().expect("an open layer");
        let target = &mut self.layers.last_mut().expect("a base layer").0;
        for (d, s) in target.iter_mut().zip(source) {
            *d = compose(mode, s, *d);
        }
    }
}

/// `s` merged onto `d` by `mode`, premultiplied.
fn compose(mode: CompositeMode, s: Px, d: Px) -> Px {
    use CompositeMode as M;
    let f = |p: Px| p.map(|c| f32::from(c) / 255.0);
    let (sf, df) = (f(s), f(d));
    let (sa, da) = (sf[3], df[3]);
    let porter_duff =
        |fs: f32, fd: f32| -> [f32; 4] { std::array::from_fn(|i| sf[i] * fs + df[i] * fd) };
    let out = match mode {
        M::Clear => [0.0; 4],
        M::Src => sf,
        M::Dest => df,
        M::DestOver => porter_duff(1.0 - da, 1.0),
        M::SrcIn => porter_duff(da, 0.0),
        M::DestIn => porter_duff(0.0, sa),
        M::SrcOut => porter_duff(1.0 - da, 0.0),
        M::DestOut => porter_duff(0.0, 1.0 - sa),
        M::SrcAtop => porter_duff(da, 1.0 - sa),
        M::DestAtop => porter_duff(1.0 - da, sa),
        M::Xor => porter_duff(1.0 - da, 1.0 - sa),
        M::Plus => std::array::from_fn(|i| (sf[i] + df[i]).min(1.0)),
        M::Screen
        | M::Overlay
        | M::Darken
        | M::Lighten
        | M::ColorDodge
        | M::ColorBurn
        | M::HardLight
        | M::SoftLight
        | M::Difference
        | M::Exclusion
        | M::Multiply => {
            let blend = |cs: f32, cd: f32| -> f32 {
                match mode {
                    M::Screen => cs + cd - cs * cd,
                    M::Multiply => cs * cd,
                    M::Darken => cs.min(cd),
                    M::Lighten => cs.max(cd),
                    M::Difference => (cs - cd).abs(),
                    M::Exclusion => cs + cd - 2.0 * cs * cd,
                    M::Overlay => hard_light(cd, cs),
                    M::HardLight => hard_light(cs, cd),
                    M::SoftLight => soft_light(cs, cd),
                    M::ColorDodge => {
                        if cd == 0.0 {
                            0.0
                        } else if cs >= 1.0 {
                            1.0
                        } else {
                            (cd / (1.0 - cs)).min(1.0)
                        }
                    }
                    M::ColorBurn => {
                        if cd >= 1.0 {
                            1.0
                        } else if cs <= 0.0 {
                            0.0
                        } else {
                            1.0 - ((1.0 - cd) / cs).min(1.0)
                        }
                    }
                    _ => cs,
                }
            };
            let un = |c: f32, a: f32| if a > 0.0 { c / a } else { 0.0 };
            let mut out = [0.0; 4];
            for i in 0..3 {
                let b = blend(un(sf[i], sa), un(df[i], da));
                out[i] = sf[i] * (1.0 - da) + df[i] * (1.0 - sa) + sa * da * b;
            }
            out[3] = sa + da - sa * da;
            out
        }
        // Source over, and the hue modes this renderer approximates by it.
        _ => porter_duff(1.0, 1.0 - sa),
    };
    let a = out[3].clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        let limit = if i == 3 { 1.0 } else { a };
        (out[i].clamp(0.0, limit) * 255.0 + 0.5) as u8
    })
}

fn hard_light(cs: f32, cd: f32) -> f32 {
    if cs <= 0.5 {
        cd * 2.0 * cs
    } else {
        let s = 2.0 * cs - 1.0;
        cd + s - cd * s
    }
}

fn soft_light(cs: f32, cd: f32) -> f32 {
    if cs <= 0.5 {
        cd - (1.0 - 2.0 * cs) * cd * (1.0 - cd)
    } else {
        let d = if cd <= 0.25 {
            ((16.0 * cd - 12.0) * cd + 4.0) * cd
        } else {
            cd.sqrt()
        };
        cd + (2.0 * cs - 1.0) * (d - cd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_modes_follow_porter_duff() {
        let red = [255, 0, 0, 255];
        let half_blue = [0, 0, 128, 128];
        assert_eq!(
            compose(CompositeMode::SrcOver, half_blue, red),
            [127, 0, 128, 255]
        );
        assert_eq!(
            compose(CompositeMode::DestIn, half_blue, red),
            [128, 0, 0, 128]
        );
        assert_eq!(compose(CompositeMode::Clear, half_blue, red), [0; 4]);
        assert_eq!(compose(CompositeMode::Multiply, [255; 4], red), red);
        assert_eq!(compose(CompositeMode::Screen, [0, 0, 0, 255], red), red);
    }

    #[test]
    fn crop_keeps_only_the_drawn_pixels() {
        let mut px = vec![[0u8; 4]; 16];
        px[5] = [9; 4];
        px[10] = [9; 4];
        let image = crop(GlyphImage {
            rect: IRect::new(10, 10, 14, 14),
            px,
        });
        assert_eq!(image.rect, IRect::new(11, 11, 13, 13));
        assert_eq!(image.px, [[9; 4], [0; 4], [0; 4], [9; 4]]);
    }

    /// The test font's 32 px images at 40 ppem sit 4 px right of the origin: red, a blue 8 px
    /// square at (4,12), the top four rows half-transparent green; U+2B59 mirrors U+2B50.
    #[test]
    fn sbix_glyphs_decode_png_emjc_and_references_in_place() {
        let data = include_bytes!("../../session/tests/sbix.ttf");
        let font = FontRef::new(data).unwrap();
        // LZFSE, which `emjc` needs, is decoded by the system on Apple's platforms only.
        let glyphs: &[(char, usize)] = if cfg!(target_vendor = "apple") {
            &[
                ('\u{2B50}', 8),
                ('\u{2B55}', 8),
                ('\u{2B58}', 8),
                ('\u{2B59}', 23),
            ]
        } else {
            &[('\u{2B50}', 8), ('\u{2B59}', 23)]
        };
        for &(c, blue) in glyphs {
            let gid = font.charmap().map(c).unwrap().to_u32();
            let image = render(&font, gid, 40.0, &[], 0.0, [0.0, 0.0], [0, 0, 0, 255])
                .unwrap_or_else(|| panic!("{c:?} draws"));
            assert_eq!(image.rect, IRect::new(4, -32, 36, 0), "{c:?}");
            let at = |x: usize, y: usize| image.px[y * 32 + x];
            let near =
                |got: [u8; 4], want: [u8; 4]| got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2);
            assert!(
                near(at(blue, 16), [0, 0, 255, 255]),
                "{c:?} blue: {:?}",
                at(blue, 16)
            );
            assert!(near(at(31 - blue, 16), [255, 0, 0, 255]), "{c:?} red");
            assert!(
                near(at(16, 1), [0, 128, 0, 128]),
                "{c:?} premultiplied green"
            );
        }
    }
}
