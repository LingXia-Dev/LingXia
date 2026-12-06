//! The shared compositor's backend over the raster: groups with backdrops draw here.
use super::canvas::{IRect, Px, Surface};
use super::coverage::{Coverage, RectCov};
use super::painter::{Buffers, MaskFade, Painter, Source, apply_mask};
use super::shader::{GradientShader, ImageShader, SurfaceShader};
use crate::pixmap::Pixmap;
use crate::scene::composite::{Backend, Extent, Layer};
use crate::scene::display::DisplayList;
use crate::scene::node::ClipSnapshot;
use kurbo::Affine;
use std::ops::Range;

pub(crate) struct RasterBackend<'a> {
    list: &'a DisplayList,
    buffers: &'a mut Buffers,
    /// Buffers of the threads that draw other bands of a surface.
    workers: &'a mut Vec<Buffers>,
    /// The previous frame's pixels, taken for this frame's root surface.
    recycled: Option<Pixmap>,
    /// The root surface starts as the frame's background: its first span skips drawing it.
    filled: bool,
    /// Only these pixels are drawn; the rest of the root surface keeps the earlier frame.
    limit: Option<IRect>,
    /// Some draw cleared pixels, which may show through the frame.
    pub cleared: bool,
}

impl<'a> RasterBackend<'a> {
    pub fn new(
        list: &'a DisplayList,
        buffers: &'a mut Buffers,
        workers: &'a mut Vec<Buffers>,
        recycled: Option<Pixmap>,
        limit: Option<IRect>,
    ) -> Self {
        Self {
            list,
            buffers,
            workers,
            recycled,
            filled: false,
            limit,
            cleared: false,
        }
    }

    /// The rows draws cover in a surface `height` tall.
    fn rows(&self, height: u16) -> Range<i32> {
        self.limit.map_or(0..i32::from(height), |l| l.y0..l.y1)
    }
}

/// Keeps `painter` inside `limit`.
fn hold(painter: &mut Painter, limit: Option<IRect>) {
    if let Some(limit) = limit {
        painter.clips.rect = painter.clips.rect.intersect(&limit);
    }
}

pub(crate) fn pixels(pixmap: &mut Pixmap) -> &mut [Px] {
    pixmap.data_as_u8_slice_mut().as_chunks_mut::<4>().0
}

/// `clips` (device pixels, outermost first) on `painter`.
fn push_clips(painter: &mut Painter, clips: &[ClipSnapshot]) {
    for clip in clips {
        let shape = super::paint::clip_shape(clip, Affine::IDENTITY, painter.visible());
        painter.clips.push(shape);
    }
}

/// `draw` over the `rows` of `target`, split among the threads: a short strip (a tab bar's
/// material) is shared out rather than falling in one band of the whole frame.
fn banded_rows(
    target: &mut Pixmap,
    rows: Range<i32>,
    buffers: &mut Buffers,
    workers: &mut Vec<Buffers>,
    draw: &(dyn Fn(&mut Painter) -> Result<(), String> + Sync),
) -> Result<(), String> {
    let (width, height) = (i32::from(target.width()), i32::from(target.height()));
    let (y0, y1) = (rows.start.clamp(0, height), rows.end.clamp(0, height));
    if y0 >= y1 {
        return Ok(());
    }
    let strip = IRect::new(0, y0, width, y1);
    let w = width as usize;
    let px = &mut pixels(target)[y0 as usize * w..y1 as usize * w];
    let columns = 0..w;
    super::in_bands(px, strip, buffers, workers, &|rows, band, buffers| {
        super::paint_band(rows, band, strip, 0, [0; 4], &columns, buffers, draw)
    })
    .map(|_| ())
}

fn pixels_fill(pixmap: &mut Pixmap, value: Px) {
    pixels(pixmap).fill(value);
}

fn surface_of(pixmap: &Pixmap) -> Surface {
    Surface {
        px: pixmap.data_as_u8_slice().as_chunks::<4>().0.to_vec(),
        rect: IRect::frame(pixmap.width(), pixmap.height()),
    }
}

impl Backend for RasterBackend<'_> {
    type Surface = Pixmap;

    fn root(&mut self, extent: Extent) -> Result<Pixmap, String> {
        let [x0, y0, x1, y1] = extent;
        let (width, height) = (x1 - x0, y1 - y0);
        let Some(mut pixels) = self
            .recycled
            .take()
            .filter(|p| (p.width(), p.height()) == (width, height))
        else {
            return self.blank(extent);
        };
        // Filling in place beats a fresh zeroed allocation, and the background then needs no
        // blending pass.
        let background = if self.list.see_through {
            [0; 4]
        } else {
            super::BACKGROUND
        };
        match self.limit {
            Some(limit) => super::fill_rect(
                self::pixels(&mut pixels),
                usize::from(width),
                limit,
                background,
            ),
            None => pixels_fill(&mut pixels, background),
        }
        self.filled = true;
        Ok(pixels)
    }

    fn blank(&mut self, [x0, y0, x1, y1]: Extent) -> Result<Pixmap, String> {
        Ok(Pixmap::new(x1 - x0, y1 - y0))
    }

    fn draw(
        &mut self,
        target: &mut Pixmap,
        _extent: Extent,
        span: Range<usize>,
        clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        if span.is_empty() {
            return Ok(());
        }
        let list = self.list;
        let (background, paints) = list.composition_span(span)?;
        let filled = self.filled;
        let frame = IRect::frame(target.width(), target.height());
        let start = list.transform_before(paints.start);
        let mut commands = list.commands[paints].to_vec();
        super::paint::fold_opacity(&mut commands);
        let limit = self.limit;
        let draw = |painter: &mut Painter| {
            hold(painter, limit);
            push_clips(painter, clips);
            if background && !filled && !list.see_through {
                let frame = painter.frame;
                painter.draw(&RectCov::from(frame), Source::Solid(super::BACKGROUND));
            }
            list.paint_raster(painter, start, &commands)
        };
        let rows = self.rows(target.height());
        if rows.is_empty() {
            return Ok(());
        }
        let width = usize::from(target.width());
        let strip = IRect::new(frame.x0, rows.start, frame.x1, rows.end);
        let px = &mut pixels(target)[rows.start as usize * width..rows.end as usize * width];
        // A blur's band would read rows other bands are drawing: it draws on one thread.
        if list.blur_margin(&commands) > 0 {
            let mut painter = Painter::band(px, strip, self.buffers);
            draw(&mut painter)?;
            painter.finish();
            self.cleared |= painter.cleared;
            return Ok(());
        }
        let columns = 0..width;
        self.cleared |= super::in_bands(
            px,
            strip,
            self.buffers,
            self.workers,
            &|rows, band, buffers| {
                super::paint_band(rows, band, strip, 0, [0; 4], &columns, buffers, &draw)
            },
        )?;
        Ok(())
    }

    fn snapshot(&mut self, source: &Pixmap) -> Result<Pixmap, String> {
        Ok(source.clone())
    }

    fn composite(
        &mut self,
        target: &mut Pixmap,
        _target_extent: Extent,
        source: &Pixmap,
        _source_extent: Extent,
        layer: &Layer,
        clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        let mut alpha = 255;
        let mut clip = None;
        // Only a mask or a blur changes the source's pixels: those work on a copy.
        let mut changed = None;
        match layer {
            Layer::Clip(shape) => clip = Some(*shape),
            Layer::Opacity(a) | Layer::Backdrop { opacity: a, .. } => {
                alpha = (a.clamp(0.0, 1.0) * 255.0).round() as u8
            }
            Layer::Mask(mask) => {
                let mut surface = surface_of(source);
                let fades: Vec<GradientShader> = mask
                    .layers
                    .iter()
                    .filter_map(|b| GradientShader::new(&b.gradient, b.transform))
                    .collect();
                let fades: Vec<&dyn MaskFade> = fades.iter().map(|f| f as &dyn MaskFade).collect();
                let keep = super::fill::fill(mask.path.iter(), Affine::IDENTITY, surface.rect, 0)
                    .unwrap_or_default();
                apply_mask(&mut surface, &fades, Some(&keep as &dyn Coverage));
                changed = Some(surface);
            }
            Layer::Blur(sigma) => {
                let mut surface = surface_of(source);
                let rect = surface.rect;
                super::blur::blur(
                    &mut surface.px,
                    rect.width(),
                    rect.height(),
                    *sigma,
                    &mut self.buffers.blur,
                );
                changed = Some(surface);
            }
        }
        let shader = match &changed {
            Some(surface) => SurfaceShader::new(surface, alpha),
            None => SurfaceShader {
                px: source.data_as_u8_slice().as_chunks::<4>().0,
                rect: IRect::frame(source.width(), source.height()),
                alpha,
            },
        };
        let (limit, rows) = (self.limit, self.rows(target.height()));
        banded_rows(target, rows, self.buffers, self.workers, &|painter| {
            hold(painter, limit);
            push_clips(painter, clips);
            if let Some(shape) = clip {
                push_clips(painter, &[shape]);
            }
            let frame = painter.frame;
            painter.draw(&RectCov::from(frame), Source::Shade(&shader));
            Ok(())
        })
    }

    fn filter(
        &mut self,
        source: &Pixmap,
        _source_extent: Extent,
        layer: &Layer,
        _frame: (u16, u16),
        extent: Extent,
    ) -> Result<Pixmap, String> {
        let Layer::Backdrop {
            clip,
            blur,
            saturation,
            ..
        } = layer
        else {
            return Err("VIEW_COMPOSITE: expected backdrop".into());
        };
        let (width, height) = (source.width(), source.height());
        let Some((filtered, region)) = self.filtered(source, *clip, *blur, saturation)? else {
            return self.blank(extent);
        };
        let mut output = Pixmap::new(width, height);
        place(
            &mut output,
            &filtered,
            &region,
            &[*clip],
            self.limit,
            self.buffers,
            self.workers,
        )?;
        Ok(output)
    }

    const INLINE_BACKDROPS: bool = true;

    fn backdrop_into(
        &mut self,
        target: &mut Pixmap,
        _target_extent: Extent,
        layer: &Layer,
        _frame: (u16, u16),
        clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        let Layer::Backdrop {
            clip,
            blur,
            saturation,
            ..
        } = layer
        else {
            return Err("UI_COMPOSITE: expected backdrop".into());
        };
        let Some((filtered, region)) = self.filtered(target, *clip, *blur, saturation)? else {
            return Ok(());
        };
        let mut clips = clips.to_vec();
        clips.push(*clip);
        place(
            target,
            &filtered,
            &region,
            &clips,
            self.limit,
            self.buffers,
            self.workers,
        )
    }
}

impl RasterBackend<'_> {
    /// The backdrop of `clip` in `source`, blurred and saturated, with where it goes.
    fn filtered(
        &mut self,
        source: &Pixmap,
        clip: ClipSnapshot,
        blur: f32,
        saturation: &crate::scene::color_filter::Saturation,
    ) -> Result<Option<(Pixmap, crate::scene::backdrop_region::Region)>, String> {
        let Some(region) = crate::scene::backdrop_region::Region::new(
            clip,
            source.width(),
            source.height(),
            blur,
        )?
        else {
            return Ok(None);
        };
        // Damage that touches a backdrop takes in its whole box: one it misses keeps its pixels.
        if let Some(limit) = self.limit {
            let b = region.bounds();
            let outside = b.x1 <= f64::from(limit.x0)
                || b.x0 >= f64::from(limit.x1)
                || b.y1 <= f64::from(limit.y0)
                || b.y0 >= f64::from(limit.y1);
            if outside {
                return Ok(None);
            }
        }
        let mut filtered = backdrop(source, &region, blur, &mut self.buffers.blur);
        if !saturation.is_identity() {
            saturation.apply(&mut filtered);
        }
        Ok(Some((filtered, region)))
    }
}

/// `filtered` stretched over its region of `target`, inside `clips`.
fn place(
    target: &mut Pixmap,
    filtered: &Pixmap,
    region: &crate::scene::backdrop_region::Region,
    clips: &[ClipSnapshot],
    limit: Option<IRect>,
    buffers: &mut Buffers,
    workers: &mut Vec<Buffers>,
) -> Result<(), String> {
    let r = region.bounds();
    let Some(shader) = ImageShader::new(filtered, region.placement()) else {
        return Ok(());
    };
    let area = RectCov::new(r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32);
    let mut rows = r.y0.floor() as i32..r.y1.ceil() as i32;
    if let Some(limit) = limit {
        rows = rows.start.max(limit.y0)..rows.end.min(limit.y1);
    }
    banded_rows(target, rows, buffers, workers, &|painter| {
        hold(painter, limit);
        push_clips(painter, clips);
        painter.draw(&area, Source::Shade(&shader));
        Ok(())
    })
}

/// The capture under `region`, reduced by its scale, mirrored past its edges and blurred.
fn backdrop(
    source: &Pixmap,
    region: &crate::scene::backdrop_region::Region,
    blur: f32,
    scratch: &mut Vec<Px>,
) -> Pixmap {
    let (fw, fh) = (
        usize::from(region.filtered_width),
        usize::from(region.filtered_height),
    );
    let scale = region.scale;
    let sigma = blur / scale;
    let pad = if blur > 0.0 {
        (3.0 * sigma).ceil() as usize + 1
    } else {
        0
    };
    let (pw, ph) = (fw + 2 * pad, fh + 2 * pad);
    // The capture is sampled at each reduced pixel's centre; outside the region it is the
    // region mirrored, so the blur never pulls in colours from beyond the owner's box.
    let reduced = |i: usize, j: usize| -> Px {
        let u = region.x as f32 + (i as f32 + 0.5) * scale;
        let v = region.y as f32 + (j as f32 + 0.5) * scale;
        let x = (u.floor() as i32).clamp(0, i32::from(source.width()) - 1) as usize;
        let y = (v.floor() as i32).clamp(0, i32::from(source.height()) - 1) as usize;
        source.data_as_u8_slice().as_chunks::<4>().0[y * usize::from(source.width()) + x]
    };
    let reflect = |k: isize, n: usize| -> usize {
        let n = n as isize;
        let m = k.rem_euclid(2 * n);
        (if m >= n { 2 * n - 1 - m } else { m }) as usize
    };
    let mut padded = vec![[0u8; 4]; pw * ph];
    for j in 0..ph {
        let sj = reflect(j as isize - pad as isize, fh);
        for i in 0..pw {
            let si = reflect(i as isize - pad as isize, fw);
            padded[j * pw + i] = reduced(si, sj);
        }
    }
    if blur > 0.0 {
        super::blur::blur(&mut padded, pw, ph, sigma, scratch);
    }
    let mut out = Pixmap::new(region.filtered_width, region.filtered_height);
    let px = pixels(&mut out);
    for j in 0..fh {
        let start = (j + pad) * pw + pad;
        px[j * fw..(j + 1) * fw].copy_from_slice(&padded[start..start + fw]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::color_filter::Saturation;

    #[test]
    fn a_backdrop_mirrors_its_own_region_and_stays_inside_its_clip() {
        let mut source = Pixmap::new(96, 96);
        for (index, pixel) in pixels(&mut source).iter_mut().enumerate() {
            let (x, y) = (index % 96, index / 96);
            *pixel = if (16..80).contains(&x) && (16..80).contains(&y) {
                [0, 0, 128, 128]
            } else {
                [255, 0, 0, 255]
            };
        }
        let module = crate::session::tests::source("function render(){return h('view',{})}");
        let list = crate::ViewSession::new(&module)
            .unwrap()
            .layout(96, 96, 1.0)
            .unwrap();
        let mut buffers = Buffers::default();
        let mut workers = Vec::new();
        let mut backend = RasterBackend::new(&list, &mut buffers, &mut workers, None, None);
        for blur in [4.0, 20.0] {
            let output = backend
                .filter(
                    &source,
                    [0, 0, 96, 96],
                    &Layer::Backdrop {
                        clip: ClipSnapshot {
                            bounds: [16.0, 16.0, 64.0, 64.0],
                            radius: 0.0,
                            radii: None,
                            transform: None,
                        },
                        blur,
                        saturation: Saturation::new(1.0).unwrap(),
                        opacity: 1.0,
                    },
                    (96, 96),
                    [0, 0, 96, 96],
                )
                .unwrap();
            let at = |x: usize, y: usize| output.data_as_u8_slice().as_chunks::<4>().0[y * 96 + x];
            for (x, y) in [(16, 48), (79, 48), (48, 16), (48, 79), (48, 48)] {
                let p = at(x, y);
                assert!(
                    p[0] == 0 && p[3].abs_diff(128) <= 2,
                    "blur={blur}, {x},{y}: {p:?}"
                );
            }
            assert_eq!(at(15, 48), [0; 4]);
        }
    }
}
