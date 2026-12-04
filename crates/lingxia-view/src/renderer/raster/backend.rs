//! The shared compositor's backend over the raster: groups with backdrops draw here.
use super::canvas::{IRect, Px, Surface};
use super::coverage::{Coverage, Mask, RectCov};
use super::painter::{Buffers, MaskFade, Painter, Source, apply_mask};
use super::shader::{GradientShader, ImageShader, SurfaceShader};
use crate::scene::composite::{Backend, Extent, Layer};
use crate::scene::display::DisplayList;
use crate::scene::node::ClipSnapshot;
use std::ops::Range;
use vello_cpu::Pixmap;
use vello_cpu::kurbo::Affine;

pub(crate) struct RasterBackend<'a> {
    list: &'a DisplayList,
    buffers: &'a mut Buffers,
}

impl<'a> RasterBackend<'a> {
    pub fn new(list: &'a DisplayList, buffers: &'a mut Buffers) -> Self {
        Self { list, buffers }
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

fn surface_of(pixmap: &Pixmap) -> Surface {
    Surface {
        px: pixmap.data().iter().map(|p| [p.r, p.g, p.b, p.a]).collect(),
        rect: IRect::frame(pixmap.width(), pixmap.height()),
    }
}

impl Backend for RasterBackend<'_> {
    type Surface = Pixmap;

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
        let (width, height) = (target.width(), target.height());
        let px = pixels(target);
        let mut painter = Painter::new(px, width, height, self.buffers);
        push_clips(&mut painter, clips);
        if background && !list.see_through {
            let frame = painter.frame;
            painter.draw(&RectCov::from(frame), Source::Solid(super::BACKGROUND));
        }
        let start = list.transform_before(paints.start);
        list.paint_raster(&mut painter, start, list.commands[paints].to_vec())?;
        painter.finish();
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
        let mut surface = surface_of(source);
        let mut alpha = 255;
        let mut clip = None;
        match layer {
            Layer::Clip(shape) => clip = Some(*shape),
            Layer::Opacity(a) | Layer::Backdrop { opacity: a, .. } => {
                alpha = (a.clamp(0.0, 1.0) * 255.0).round() as u8
            }
            Layer::Mask(mask) => {
                let fades: Vec<GradientShader> = mask
                    .layers
                    .iter()
                    .filter_map(|b| GradientShader::new(&b.gradient, b.transform))
                    .collect();
                let fades: Vec<&dyn MaskFade> = fades.iter().map(|f| f as &dyn MaskFade).collect();
                let keep = super::fill::fill(mask.path.iter(), Affine::IDENTITY, surface.rect, 0)
                    .unwrap_or_default();
                apply_mask(&mut surface, &fades, Some(&keep as &dyn Coverage));
            }
            Layer::Blur(sigma) => {
                let rect = surface.rect;
                super::blur::blur(
                    &mut surface.px,
                    rect.width(),
                    rect.height(),
                    *sigma,
                    &mut self.buffers.blur,
                );
            }
        }
        let (width, height) = (target.width(), target.height());
        let mut painter = Painter::new(pixels(target), width, height, self.buffers);
        push_clips(&mut painter, clips);
        if let Some(shape) = clip {
            push_clips(&mut painter, &[shape]);
        }
        let frame = painter.frame;
        let shader = SurfaceShader {
            surface: &surface,
            alpha,
        };
        painter.draw(&RectCov::from(frame), Source::Shade(&shader));
        Ok(())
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
            return Err("UI_COMPOSITE: expected backdrop".into());
        };
        let (width, height) = (source.width(), source.height());
        let Some(region) = crate::scene::backdrop_region::Region::new(*clip, width, height, *blur)?
        else {
            return self.blank(extent);
        };
        let mut filtered = backdrop(source, &region, *blur, &mut self.buffers.blur);
        if !saturation.is_identity() {
            saturation.apply(&mut filtered);
        }
        let mut output = Pixmap::new(width, height);
        let mut painter = Painter::new(pixels(&mut output), width, height, self.buffers);
        push_clips(&mut painter, &[*clip]);
        if let Some(shader) = ImageShader::new(&filtered, region.placement()) {
            let r = region.bounds();
            painter.draw(
                &RectCov::new(r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32),
                Source::Shade(&shader),
            );
        }
        drop(painter);
        Ok(output)
    }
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
        let p = source.data()[y * usize::from(source.width()) + x];
        [p.r, p.g, p.b, p.a]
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
        let mut backend = RasterBackend::new(&list, &mut buffers);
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
            let at = |x: usize, y: usize| {
                let p = output.data()[y * 96 + x];
                [p.r, p.g, p.b, p.a]
            };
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
