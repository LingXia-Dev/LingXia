//! The shared compositor's backend over the raster: groups with backdrops draw here.
use super::canvas::{IRect, Px, Surface};
use super::coverage::{Coverage, RectCov};
use super::painter::{Buffers, MaskFade, Painter, Source, apply_mask};
use super::shader::{GradientShader, ImageShader, SurfaceShader};
use crate::pixmap::Pixmap;
use crate::renderer::backdrop_cache::{BackdropCache, BackdropKey};
use crate::scene::composite::{Backend, Extent, Layer};
use crate::scene::display::DisplayList;
use crate::scene::node::ClipSnapshot;
use kurbo::Affine;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

pub(crate) struct RasterBackend<'a> {
    list: &'a DisplayList,
    buffers: &'a mut Buffers,
    /// Buffers of the threads that draw other bands of a surface.
    workers: &'a mut Vec<Buffers>,
    /// The page's filtered backdrops, kept between frames.
    backdrops: Option<&'a mut BackdropCache<Arc<Pixmap>>>,
    /// Each backdrop's cache key, in the order the frame filters them.
    keys: VecDeque<BackdropKey>,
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
        backdrops: Option<&'a mut BackdropCache<Arc<Pixmap>>>,
        keys: VecDeque<BackdropKey>,
        recycled: Option<Pixmap>,
        limit: Option<IRect>,
    ) -> Self {
        Self {
            list,
            buffers,
            workers,
            backdrops,
            keys,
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
    super::in_bands(px, strip, buffers, workers, &|rows, band, buffers| {
        super::paint_band(rows, band, buffers, draw)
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
            self.list.canvas
        };
        match self.limit {
            Some(limit) if self.list.covers(limit) => {}
            Some(limit) => super::fill_rect(
                self::pixels(&mut pixels),
                usize::from(width),
                limit,
                background,
            ),
            None if self.list.covers(IRect::frame(width, height)) => {}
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
                painter.draw(&RectCov::from(frame), Source::Solid(list.canvas));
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
        if list.has_blur(&commands) {
            let mut painter = Painter::band(px, strip, self.buffers);
            draw(&mut painter)?;
            painter.finish();
            self.cleared |= painter.cleared;
            return Ok(());
        }
        self.cleared |= super::in_bands(
            px,
            strip,
            self.buffers,
            self.workers,
            &|rows, band, buffers| super::paint_band(rows, band, buffers, &draw),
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
            Layer::Opacity(a)
            | Layer::Backdrop { opacity: a, .. }
            | Layer::LiquidGlass { opacity: a, .. } => {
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
        match layer {
            Layer::Backdrop {
                clip,
                blur,
                saturation,
                ..
            } => {
                let (width, height) = (source.width(), source.height());
                let Some((filtered, region, kept)) =
                    self.filtered(source, *clip, *blur, saturation)?
                else {
                    return self.blank(extent);
                };
                let mut output = Pixmap::new(width, height);
                place(
                    &mut output,
                    &filtered,
                    kept,
                    &region,
                    &[*clip],
                    self.limit,
                    self.buffers,
                    self.workers,
                )?;
                Ok(output)
            }
            Layer::LiquidGlass {
                shapes, material, ..
            } => {
                let mut output = Pixmap::new(source.width(), source.height());
                paint_solid_glass_raster(
                    &mut output,
                    shapes,
                    material,
                    &[],
                    self.limit,
                    self.buffers,
                    self.workers,
                )?;
                Ok(output)
            }
            _ => Err("VIEW_COMPOSITE: expected backdrop or liquid glass".into()),
        }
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
        match layer {
            Layer::Backdrop {
                clip,
                blur,
                saturation,
                ..
            } => {
                let Some((filtered, region, kept)) =
                    self.filtered(target, *clip, *blur, saturation)?
                else {
                    return Ok(());
                };
                let mut clips = clips.to_vec();
                clips.push(*clip);
                place(
                    target,
                    &filtered,
                    kept,
                    &region,
                    &clips,
                    self.limit,
                    self.buffers,
                    self.workers,
                )
            }
            Layer::LiquidGlass {
                shapes, material, ..
            } => paint_solid_glass_raster(
                target,
                shapes,
                material,
                clips,
                self.limit,
                self.buffers,
                self.workers,
            ),
            _ => Err("VIEW_COMPOSITE: expected backdrop or liquid glass".into()),
        }
    }
}

impl RasterBackend<'_> {
    /// The backdrop of `clip` in `source`, blurred and saturated, with where it goes: from the
    /// cache while what lies beneath it holds, and whether it came from there. Consumes the
    /// backdrop's cache key.
    fn filtered(
        &mut self,
        source: &Pixmap,
        clip: ClipSnapshot,
        blur: f32,
        saturation: &crate::scene::color_filter::Saturation,
    ) -> Result<Option<(Arc<Pixmap>, crate::scene::backdrop_region::Region, bool)>, String> {
        let key = self.keys.pop_front();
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
        if let (Some(key), Some(cache)) = (&key, self.backdrops.as_deref_mut())
            && let Some(kept) = cache.get(key)
        {
            return Ok(Some((kept, region, true)));
        }
        // The damage spared a backdrop the cache no longer holds: pixels past the limit are
        // the earlier frame's, not what lies beneath.
        if let Some(limit) = self.limit {
            let b = region.bounds();
            let within = b.x0 >= f64::from(limit.x0)
                && b.y0 >= f64::from(limit.y0)
                && b.x1 <= f64::from(limit.x1)
                && b.y1 <= f64::from(limit.y1);
            if !within {
                return Err(super::STALE_BACKDROP.into());
            }
        }
        let mut filtered = backdrop(source, &region, blur, &mut self.buffers.blur);
        // Filtered from an opaque capture it is opaque, and placing it needs no blend.
        let see_through = std::sync::atomic::AtomicBool::new(false);
        let width = usize::from(filtered.width());
        let rows = super::rows_per_piece(usize::from(filtered.height()));
        let cost = width * usize::from(filtered.height());
        super::in_chunks(pixels(&mut filtered), rows * width, cost, &|_, px| {
            let bytes = px.as_flattened_mut();
            if !saturation.is_identity() {
                saturation.apply_to(bytes);
            }
            if bytes.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
                see_through.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        });
        filtered.set_may_have_transparency(see_through.into_inner());
        let filtered = Arc::new(filtered);
        if let (Some(key), Some(cache)) = (key, self.backdrops.as_deref_mut()) {
            let bytes = u64::from(filtered.width()) * u64::from(filtered.height()) * 4;
            // At most a quarter of the surface's bytes.
            let budget = u64::from(source.width()) * u64::from(source.height());
            cache.insert(key, filtered.clone(), bytes, budget);
        }
        Ok(Some((filtered, region, false)))
    }
}

/// `filtered` stretched over its region of `target`, inside `clips`.
fn place(
    target: &mut Pixmap,
    filtered: &Arc<Pixmap>,
    kept: bool,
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
    let columns = IRect::new(
        r.x0.floor() as i32,
        r.y0.floor() as i32,
        r.x1.ceil() as i32,
        r.y1.ceil() as i32,
    );
    let shader = shader.over_columns(columns.x0, columns.x1);
    // A backdrop kept from an earlier frame is stretched once over its box, not on every
    // frame that places it; a new one is placed directly, as it may never return.
    let frame = IRect::frame(target.width(), target.height());
    let copy = kept
        .then(|| {
            let make = !buffers.hidden;
            super::resampled::Resampled::of(filtered, region.placement(), columns, frame, make)
        })
        .flatten();
    let (through, direct) = match copy.as_deref() {
        Some(copy) => (
            Some(super::resampled::CopyShader {
                copy,
                image: shader,
            }),
            None,
        ),
        None => (None, Some(shader)),
    };
    let area = RectCov::new(r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32);
    let mut rows = columns.y0..columns.y1;
    if let Some(limit) = limit {
        rows = rows.start.max(limit.y0)..rows.end.min(limit.y1);
    }
    banded_rows(target, rows, buffers, workers, &|painter| {
        hold(painter, limit);
        push_clips(painter, clips);
        if let Some(through) = &through {
            painter.draw(&area, Source::Shade(through));
        } else if let Some(direct) = &direct {
            painter.draw(&area, Source::Shade(direct));
        }
        Ok(())
    })
}

/// A hint to bring `p` into cache; nothing else.
#[inline(always)]
fn prefetch(p: &Px) {
    #[cfg(target_arch = "aarch64")]
    // SAFETY: a prefetch reads nothing architecturally and `p` is a live reference.
    unsafe {
        std::arch::asm!("prfm pldl1keep, [{0}]", in(reg) p, options(nostack, readonly, preserves_flags));
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = p;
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
    let reflect = |k: isize, n: usize| -> usize {
        let n = n as isize;
        let m = k.rem_euclid(2 * n);
        (if m >= n { 2 * n - 1 - m } else { m }) as usize
    };
    let sample = |reduced: usize, origin: u16, size: u16| -> usize {
        let at = f32::from(origin) + (reduced as f32 + 0.5) * scale;
        (at.floor() as i32).clamp(0, i32::from(size) - 1) as usize
    };
    let (sw, sh) = (source.width(), source.height());
    // Every padded row reads the same columns: map them once.
    let columns: Vec<usize> = (0..pw)
        .map(|i| sample(reflect(i as isize - pad as isize, fw), region.x, sw))
        .collect();
    let texels = source.data_as_u8_slice().as_chunks::<4>().0;
    let stride = usize::from(sw);
    let rows: Vec<usize> = (0..ph)
        .map(|j| sample(reflect(j as isize - pad as isize, fh), region.y, sh))
        .collect();
    let mut out = Pixmap::new(region.filtered_width, region.filtered_height);
    let px = pixels(&mut out);
    let factor = if blur > 0.0 {
        super::blur::reduction(sigma)
    } else {
        1
    };
    if factor == 1 {
        let mut padded = vec![[0u8; 4]; pw * ph];
        for (out, &y) in padded.chunks_exact_mut(pw).zip(&rows) {
            let row = &texels[y * stride..(y + 1) * stride];
            for (o, &x) in out.iter_mut().zip(&columns) {
                *o = row[x];
            }
        }
        if blur > 0.0 {
            super::blur::blur(&mut padded, pw, ph, sigma, scratch);
        }
        for j in 0..fh {
            let start = (j + pad) * pw + pad;
            px[j * fw..(j + 1) * fw].copy_from_slice(&padded[start..start + fw]);
        }
        return out;
    }
    // Wide: the padded capture is only ever seen shrunk by `factor`, so each small pixel
    // averages its block of samples straight from the source, and only the region's own
    // pixels are scaled back up.
    let (sw, sh) = (pw.div_ceil(factor), ph.div_ceil(factor));
    let mut small = vec![[0u8; 4]; sw * sh];
    let per = super::rows_per_piece(sh);
    super::in_chunks(
        &mut small,
        per * sw,
        sw * sh * factor * factor,
        &|piece, small| {
            // Each block's channels summed two to a word, 16 bits apiece: at most 8 × 8 samples
            // of 255 fit.
            let mut sums = vec![[0u32; 2]; sw];
            let blocks = columns.chunks(factor);
            let first = piece * per;
            for (sy, (out, block_rows)) in (first..).zip(
                small
                    .chunks_exact_mut(sw)
                    .zip(rows[first * factor..].chunks(factor)),
            ) {
                sums.fill([0; 2]);
                for (k, &y) in block_rows.iter().enumerate() {
                    let row = &texels[y * stride..(y + 1) * stride];
                    let next = rows.get(sy * factor + k + 1).map_or(y, |&next| next);
                    let next = &texels[next * stride..];
                    for (sum, block) in sums.iter_mut().zip(blocks.clone()) {
                        // The rows are a few apart and each read sparsely, which the hardware
                        // prefetcher does not follow: ask for the next row's block while on this one.
                        prefetch(&next[block[0]]);
                        for &x in block {
                            let p = u32::from_le_bytes(row[x]);
                            sum[0] += p & 0x00ff_00ff;
                            sum[1] += (p >> 8) & 0x00ff_00ff;
                        }
                    }
                }
                for ((o, &[even, odd]), block) in out.iter_mut().zip(&sums).zip(blocks.clone()) {
                    let n = (block_rows.len() * block.len()) as u64;
                    // `(s + n/2) / n` by a reciprocal: exact for sums under 2^16.
                    let m = (1u64 << 32).div_ceil(n);
                    let mean = |s: u32| (((u64::from(s & 0xffff) + n / 2) * m) >> 32) as u8;
                    *o = [mean(even), mean(odd), mean(even >> 16), mean(odd >> 16)];
                }
            }
        },
    );
    super::blur::box_blur(&mut small, sw, sh, sigma / factor as f32, scratch);
    super::blur::upsample_window(&small, sw, sh, factor, px, [pad, pad, fw, fh]);
    out
}

fn rgba_f32_to_premul([r, g, b, a]: [f32; 4]) -> Px {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    super::canvas::premultiply([to_u8(r), to_u8(g), to_u8(b), to_u8(a)])
}

/// CPU Raster renders `Layer::LiquidGlass` as Tier 0 (`Solid`): `fallback_fill` + 1px `fallback_border`.
fn paint_solid_glass_raster(
    target: &mut Pixmap,
    shapes: &[crate::scene::glass::GlassShape],
    material: &crate::scene::glass::ResolvedGlassMaterial,
    clips: &[ClipSnapshot],
    limit: Option<IRect>,
    buffers: &mut Buffers,
    workers: &mut Vec<Buffers>,
) -> Result<(), String> {
    let fill = rgba_f32_to_premul(material.fallback_fill);
    let border = rgba_f32_to_premul(material.fallback_border);
    let rows = limit.map_or(0..i32::from(target.height()), |l| l.y0..l.y1);
    let stroke_style = kurbo::Stroke::new(1.0);
    banded_rows(target, rows, buffers, workers, &|painter| {
        hold(painter, limit);
        push_clips(painter, clips);
        let visible = painter.visible();
        // Opaque fills cover the shadow interior, including adjacent group members.
        for shape in shapes {
            if let Some(g) = shape.elevation(material.pixel_scale) {
                let [x, y, w, h] = g.shape.bounds.map(|n| n as f32);
                let [l, t, width, height] = g.extent.map(f64::from);
                let shadow = super::shadow::ShadowCov::new(
                    [x, y, x + w, y + h],
                    g.shape.radii[0][0] as f32,
                    g.sigma,
                    Affine::IDENTITY,
                    IRect::covering(l, t, l + width, t + height),
                );
                painter.draw(
                    &shadow,
                    Source::Solid(rgba_f32_to_premul([
                        0.0,
                        0.0,
                        0.0,
                        shape.elevation_alpha(material.pixel_scale),
                    ])),
                );
            }
        }
        for shape in shapes {
            let path = shape.path();
            if let Some(mask) = super::fill::fill(path.iter(), Affine::IDENTITY, visible, 0) {
                painter.draw(&mask, Source::Solid(fill));
            }
            let outline = kurbo::stroke(path.iter(), &stroke_style, &Default::default(), 0.2);
            if let Some(mask) = super::fill::fill(outline.iter(), Affine::IDENTITY, visible, 0) {
                painter.draw(&mask, Source::Solid(border));
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::color_filter::Saturation;

    #[test]
    fn a_wide_backdrop_filters_like_the_padded_capture_blurred_whole() {
        let (w, h) = (300u16, 260u16);
        let mut source = Pixmap::new(w, h);
        for (index, pixel) in pixels(&mut source).iter_mut().enumerate() {
            let (x, y) = (index % 300, index / 300);
            let v = ((x * 7 + y * 13) % 256) as u8;
            *pixel = [v / 2, v, 255 - v, 255];
        }
        for (bounds, blur) in [
            ([20.0, 30.0, 250.0, 200.0], 66.0),
            ([0.0, 0.0, 300.0, 40.0], 33.0),
        ] {
            let clip = ClipSnapshot {
                radii: None,
                bounds,
                radius: 0.0,
                transform: None,
            };
            let region = crate::scene::backdrop_region::Region::new(clip, w, h, blur)
                .unwrap()
                .unwrap();
            // The reference: every padded sample materialised, then blurred whole.
            let (fw, fh) = (
                usize::from(region.filtered_width),
                usize::from(region.filtered_height),
            );
            let sigma = blur / region.scale;
            let pad = (3.0 * sigma).ceil() as usize + 1;
            let (pw, ph) = (fw + 2 * pad, fh + 2 * pad);
            let reflect = |k: isize, n: usize| {
                let n = n as isize;
                let m = k.rem_euclid(2 * n);
                (if m >= n { 2 * n - 1 - m } else { m }) as usize
            };
            let sample = |r: usize, origin: u16, size: u16| {
                ((f32::from(origin) + (r as f32 + 0.5) * region.scale).floor() as i32)
                    .clamp(0, i32::from(size) - 1) as usize
            };
            let texels = source.data_as_u8_slice().as_chunks::<4>().0;
            let mut padded = vec![[0u8; 4]; pw * ph];
            for j in 0..ph {
                for i in 0..pw {
                    let x = sample(reflect(i as isize - pad as isize, fw), region.x, w);
                    let y = sample(reflect(j as isize - pad as isize, fh), region.y, h);
                    padded[j * pw + i] = texels[y * usize::from(w) + x];
                }
            }
            super::super::blur::blur(&mut padded, pw, ph, sigma, &mut Vec::new());
            let filtered = backdrop(&source, &region, blur, &mut Vec::new());
            let got = filtered.data_as_u8_slice().as_chunks::<4>().0;
            for j in 0..fh {
                for i in 0..fw {
                    assert_eq!(
                        got[j * fw + i],
                        padded[(j + pad) * pw + pad + i],
                        "{bounds:?} {i},{j}"
                    );
                }
            }
        }
    }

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
        let mut backend = RasterBackend::new(
            &list,
            &mut buffers,
            &mut workers,
            None,
            Default::default(),
            None,
            None,
        );
        for blur in [4.0, 20.0] {
            let output = backend
                .filter(
                    &source,
                    [0, 0, 96, 96],
                    &Layer::Backdrop {
                        paint: 0,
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
