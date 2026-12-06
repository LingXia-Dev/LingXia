//! The CPU renderer: draws a display list straight into premultiplied RGBA8, a row at a time,
//! with boxes, rounded corners and shadows in closed form, and glyphs cached as masks or, for
//! colour glyphs, as images.
mod backend;
mod blur;
mod canvas;
mod clip;
mod color_glyph;
mod coverage;
mod fill;
mod glyph;
mod paint;
mod painter;
mod pool;
mod resampled;
mod shader;
mod shadow;

pub(crate) use painter::Buffers;

use crate::pixmap::Pixmap;
use crate::renderer::cpu::Scratch;
use crate::scene::display::DisplayList;
use crate::scene::node::Frame;
use canvas::IRect;
use kurbo::Affine;

/// The page background under every opaque frame.
const BACKGROUND: canvas::Px = [246, 247, 251, 255];

/// A partial frame met a backdrop to filter whose source lies past its limit: it is drawn
/// whole instead.
const STALE_BACKDROP: &str = "VIEW_RASTER: a spared backdrop is no longer kept";

/// The fewest rows a band has: below it, a thread costs more than it draws.
const MIN_BAND: usize = 32;

/// Threads a frame draws on: the cores, up to four.
fn threads() -> usize {
    static THREADS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *THREADS.get_or_init(|| {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(4)
    })
}

/// What draws one band: its rows of the frame, their box, and the band's own buffers.
type BandPaint<'p> =
    dyn Fn(&mut [canvas::Px], IRect, &mut Buffers) -> Result<bool, String> + Sync + 'p;

/// Runs `paint` over `px`, the rows of `frame`, band by band on up to [`threads`] threads,
/// each with its own buffers; whether any band cleared a pixel. A short frame is one band.
fn in_bands(
    px: &mut [canvas::Px],
    frame: IRect,
    own: &mut Buffers,
    workers: &mut Vec<Buffers>,
    paint: &BandPaint,
) -> Result<bool, String> {
    let threads = threads();
    if threads == 1 || frame.height() < 2 * MIN_BAND {
        return paint(px, frame, own);
    }
    // Sixteen bands a thread, taken in turn: a band through a shadow's edge or an image
    // costs several times another, and in coarser bands the thread drawing it holds the rest.
    let rows = (frame.height() / (16 * threads)).max(MIN_BAND);
    workers.resize_with(threads - 1, Default::default);
    for worker in workers.iter_mut() {
        worker.hidden = own.hidden;
    }
    let width = frame.width();
    let queue = std::sync::Mutex::new(px.chunks_mut(rows * width).enumerate());
    let work = |buffers: &mut Buffers| -> Result<bool, String> {
        let mut cleared = false;
        loop {
            let Some((index, band)) = queue.lock().unwrap_or_else(|p| p.into_inner()).next() else {
                return Ok(cleared);
            };
            let y0 = frame.y0 + (index * rows) as i32;
            let rect = IRect::new(frame.x0, y0, frame.x1, y0 + (band.len() / width) as i32);
            cleared |= paint(band, rect, buffers)?;
        }
    };
    let pool = pool::Pool::get(threads - 1);
    if pool.size() == threads - 1 {
        // The pool's threads keep their own buffers; the caller's are `own`.
        let own = std::sync::Mutex::new(Some(own));
        let outcome = std::sync::Mutex::new(Ok(false));
        let job = || {
            let taken = own.lock().unwrap_or_else(|p| p.into_inner()).take();
            let result = match taken {
                Some(buffers) => work(buffers),
                None => POOL_BUFFERS.with(|buffers| work(&mut buffers.borrow_mut())),
            };
            let mut outcome = outcome.lock().unwrap_or_else(|p| p.into_inner());
            *outcome = match (std::mem::replace(&mut *outcome, Ok(false)), result) {
                (Err(error), _) | (_, Err(error)) => Err(error),
                (Ok(a), Ok(b)) => Ok(a | b),
            };
        };
        match pool.run(&job) {
            Some(true) => outcome.into_inner().unwrap_or_else(|p| p.into_inner()),
            Some(false) => Err("UI_RENDER: a raster band panicked".to_string()),
            None => scoped(own.into_inner().unwrap().unwrap(), workers, &work),
        }
    } else {
        scoped(own, workers, &work)
    }
}

/// Work, in pixels or samples, below which waking the raster threads costs more than it
/// saves. Within a frame they are still spinning from the last job, so a backdrop's small
/// blur passes are worth sharing.
const MIN_SHARED: usize = 1 << 13;

/// Runs `work` on each `chunk`-long piece of `items`, with the piece's index: on the raster
/// threads when `cost` is worth sharing and they are free, here otherwise.
pub(super) fn in_chunks<T: Send>(
    items: &mut [T],
    chunk: usize,
    cost: usize,
    work: &(dyn Fn(usize, &mut [T]) + Sync),
) {
    let chunk = chunk.max(1);
    let shared = threads() > 1 && items.len() > chunk && cost >= MIN_SHARED;
    let queue = std::sync::Mutex::new(items.chunks_mut(chunk).enumerate());
    let job = || {
        loop {
            let next = queue.lock().unwrap_or_else(|p| p.into_inner()).next();
            let Some((index, piece)) = next else {
                return;
            };
            work(index, piece);
        }
    };
    if !shared {
        return job();
    }
    match pool::Pool::get(threads() - 1).run(&job) {
        Some(true) => {}
        // A piece a worker dropped would leave its items unwritten.
        Some(false) => panic!("UI_RENDER: a raster band panicked"),
        None => job(),
    }
}

/// Bytes below which a copy stays on the caller.
const SHARED_BYTES: usize = 256 << 10;

/// Runs `work` on each piece of whole rows of `target` (`stride` bytes a row, the last row
/// possibly shorter), with the piece's first row: on the raster threads when it writes
/// `bytes` or more and they are free. One little core copies a whole frame at a fraction of
/// what memory takes.
pub fn in_row_pieces(
    target: &mut [u8],
    stride: usize,
    bytes: usize,
    work: &(dyn Fn(usize, &mut [u8]) + Sync),
) {
    let stride = stride.max(1);
    let rows = rows_per_piece(target.len().div_ceil(stride));
    let cost = if bytes >= SHARED_BYTES { usize::MAX } else { 0 };
    in_chunks(target, rows * stride, cost, &|index, piece| {
        work(index * rows, piece)
    });
}

/// Rows of `height` a piece takes so the threads share them, with a few pieces each.
fn rows_per_piece(height: usize) -> usize {
    height.div_ceil(2 * threads()).max(1)
}

thread_local! {
    /// A pool thread's band buffers, kept between frames.
    static POOL_BUFFERS: std::cell::RefCell<Buffers> = Default::default();
}

/// Runs `work` on the caller and on a thread per worker's buffers, spawned for this call.
fn scoped(
    own: &mut Buffers,
    workers: &mut [Buffers],
    work: &(dyn Fn(&mut Buffers) -> Result<bool, String> + Sync),
) -> Result<bool, String> {
    std::thread::scope(|scope| {
        let others: Vec<_> = workers
            .iter_mut()
            .map(|buffers| scope.spawn(|| work(buffers)))
            .collect();
        let mut cleared = work(own)?;
        for other in others {
            cleared |= other
                .join()
                .map_err(|_| "UI_RENDER: a raster band panicked".to_string())??;
        }
        Ok(cleared)
    })
}

/// `value` over `rect` of a frame `width` pixels wide.
fn fill_rect(px: &mut [canvas::Px], width: usize, rect: IRect, value: canvas::Px) {
    for row in px
        .chunks_exact_mut(width)
        .take(rect.y1 as usize)
        .skip(rect.y0 as usize)
    {
        row[rect.x0 as usize..rect.x1 as usize].fill(value);
    }
}

/// Draws `band`'s rows into `rows` with `draw`. With a margin it draws over the band and the
/// rows around it, which start as `background`, and keeps the band's `columns`.
#[allow(clippy::too_many_arguments)]
fn paint_band(
    rows: &mut [canvas::Px],
    band: IRect,
    frame: IRect,
    margin: usize,
    background: canvas::Px,
    columns: &std::ops::Range<usize>,
    buffers: &mut Buffers,
    draw: &(dyn Fn(&mut painter::Painter) -> Result<(), String> + Sync),
) -> Result<bool, String> {
    if margin == 0 {
        let mut painter = painter::Painter::band(rows, band, buffers);
        draw(&mut painter)?;
        painter.finish();
        return Ok(painter.cleared);
    }
    let margin = margin as i32;
    let wide = IRect::new(band.x0, band.y0 - margin, band.x1, band.y1 + margin).intersect(&frame);
    let mut px = std::mem::take(&mut buffers.band);
    px.clear();
    px.resize(wide.area(), background);
    let mut painter = painter::Painter::band(&mut px, wide, buffers);
    let drawn = draw(&mut painter);
    painter.finish();
    let cleared = painter.cleared;
    drop(painter);
    // Only the band's own columns of the frame: around them it holds an earlier frame.
    let width = wide.width();
    let start = (band.y0 - wide.y0) as usize * width;
    let len = rows.len();
    for (row, drawn) in rows
        .chunks_exact_mut(width)
        .zip(px[start..start + len].chunks_exact(width))
    {
        row[columns.clone()].copy_from_slice(&drawn[columns.clone()]);
    }
    buffers.band = px;
    drawn.map(|()| cleared)
}

/// Memory pressure: drops the cached glyphs, image copies and shadow levels.
pub fn release() {
    glyph::release();
    resampled::release();
    shadow::release();
}

impl DisplayList {
    pub fn rasterize(self) -> Result<Frame, String> {
        self.rasterize_with(&mut Scratch::default())
    }

    /// Like [`Self::rasterize`], reusing what the page's previous frame left in `scratch`:
    /// only what changed since that frame is drawn again.
    pub fn rasterize_with(self, scratch: &mut Scratch) -> Result<Frame, String> {
        let (recycled, damage) = scratch.redraw(&self);
        let (pixels, damage) = match self.redrawn(scratch, recycled, damage.as_deref()) {
            Err(e) if e == STALE_BACKDROP && damage.is_some() => {
                (self.redrawn(scratch, None, None)?, None)
            }
            drawn => (drawn?, damage),
        };
        // What the window is told changed: one box around them all.
        let damage = damage.map(|boxes| {
            boxes
                .iter()
                .copied()
                .reduce(|a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                })
                .unwrap_or([0; 4])
        });
        let nodes = self.nodes.clone();
        scratch.previous = Some(self);
        Ok(Frame {
            pixels,
            nodes,
            damage,
        })
    }

    /// The frame drawn over `recycled` inside `damage`'s boxes, or whole without them.
    fn redrawn(
        &self,
        scratch: &mut Scratch,
        recycled: Option<Pixmap>,
        damage: Option<&[[u16; 4]]>,
    ) -> Result<Pixmap, String> {
        let limits: Option<Vec<IRect>> = damage.map(|boxes| {
            boxes
                .iter()
                .map(|&[x0, y0, x1, y1]| {
                    IRect::new(i32::from(x0), i32::from(y0), i32::from(x1), i32::from(y1))
                })
                .collect()
        });
        let composited = self.requires_composition();
        let mut pixels = recycled;
        let mut cleared = false;
        // Each box is drawn over what the others left: they are disjoint.
        let passes: Vec<Option<IRect>> = match &limits {
            Some(limits) => limits.iter().copied().map(Some).collect(),
            None => vec![None],
        };
        for limit in passes {
            let (drawn, wiped) = if composited {
                let (buffers, workers) = (&mut scratch.raster, &mut scratch.workers);
                self.composited(
                    buffers,
                    workers,
                    Some(&mut scratch.backdrops),
                    pixels.take(),
                    limits.as_deref(),
                    limit,
                )?
            } else {
                self.flat(scratch, pixels.take(), limit)?
            };
            cleared |= wiped;
            pixels = Some(drawn);
        }
        let mut pixels = pixels.ok_or("UI_RENDER: no pixels for a partial frame")?;
        match &limits {
            // Drawn over an opaque background, only a cleared pixel shows through.
            None => pixels.set_may_have_transparency(self.see_through || cleared),
            // Pixels outside the boxes kept what was known of them.
            Some(_) => {
                let kept = pixels.may_have_transparency();
                pixels.set_may_have_transparency(self.see_through || kept || cleared);
            }
        }
        Ok(pixels)
    }

    /// The frame drawn straight into one surface, inside `limit` when set; whether a draw
    /// cleared a pixel.
    fn flat(
        &self,
        scratch: &mut Scratch,
        recycled: Option<Pixmap>,
        limit: Option<IRect>,
    ) -> Result<(Pixmap, bool), String> {
        let mut pixels = match recycled {
            Some(pixels) if (pixels.width(), pixels.height()) == (self.width, self.height) => {
                pixels
            }
            _ => Pixmap::new(self.width, self.height),
        };
        let full = IRect::frame(self.width, self.height);
        let area = limit.unwrap_or(full);
        if area.is_empty() {
            return Ok((pixels, false));
        }
        let mut commands = self.commands.clone();
        paint::fold_opacity(&mut commands);
        let background = if self.see_through { [0; 4] } else { BACKGROUND };
        let width = usize::from(self.width);
        let px = backend::pixels(&mut pixels);
        if !self.covers(area) {
            fill_rect(px, width, area, background);
        }
        let margin = self.blur_margin(&commands);
        let draw = |painter: &mut painter::Painter| {
            painter.clips.rect = painter.clips.rect.intersect(&area);
            self.paint_raster(painter, Affine::IDENTITY, &commands)
        };
        let strip = IRect::new(0, area.y0, full.x1, area.y1);
        let rows = &mut px[area.y0 as usize * width..area.y1 as usize * width];
        let columns = area.x0 as usize..area.x1 as usize;
        let cleared = in_bands(
            rows,
            strip,
            &mut scratch.raster,
            &mut scratch.workers,
            &|rows, band, buffers| {
                paint_band(
                    rows, band, full, margin, background, &columns, buffers, &draw,
                )
            },
        )?;
        Ok((pixels, cleared))
    }

    /// The frame drawn group by group through the shared composition plan, as frames with
    /// backdrops are; for any frame, to hold the two paths to each other.
    pub fn rasterize_composited(self) -> Result<Frame, String> {
        let (mut pixels, _) = self.composited(
            &mut Buffers::default(),
            &mut Vec::new(),
            None,
            None,
            None,
            None,
        )?;
        pixels.recompute_may_have_transparency();
        Ok(Frame {
            pixels,
            nodes: self.nodes,
            damage: None,
        })
    }

    /// Rows a band draws past each of its edges, so a blur at its edge sees what is beyond.
    pub(super) fn blur_margin(&self, commands: &[crate::scene::paint::Paint]) -> usize {
        use crate::scene::paint::Paint;
        let mut logical = Affine::IDENTITY;
        let mut reach = 0usize;
        for command in commands {
            match command {
                Paint::Transform(matrix) => logical = *matrix,
                Paint::Blur { radius, .. } => {
                    let [sx, _, _, sy, _, _] = logical.as_coeffs();
                    let sigma = radius * self.scale * ((sx * sy).abs().sqrt() as f32);
                    if sigma.is_finite() {
                        reach = reach.max((3.0 * sigma).ceil() as usize + 2);
                    }
                }
                _ => {}
            }
        }
        // A blur inside a blur reaches as far again.
        2 * reach
    }

    /// The frame drawn through the composition plan, inside `limit` when set: then
    /// `recycled` must hold the frame the limit was measured against; whether a draw cleared
    /// pixels.
    fn composited(
        &self,
        buffers: &mut Buffers,
        workers: &mut Vec<Buffers>,
        mut backdrops: Option<
            &mut crate::renderer::backdrop_cache::BackdropCache<std::sync::Arc<Pixmap>>,
        >,
        recycled: Option<Pixmap>,
        boxes: Option<&[IRect]>,
        limit: Option<IRect>,
    ) -> Result<(Pixmap, bool), String> {
        if let (Some(limit), Some(pixels)) = (limit, &recycled)
            && limit.is_empty()
            && (pixels.width(), pixels.height()) == (self.width, self.height)
        {
            return Ok((recycled.unwrap(), false));
        }
        let plan = self.composition_plan()?;
        let keys = match &mut backdrops {
            Some(cache) => {
                let keys = crate::renderer::backdrop_cache::keys(&plan, self);
                if let Some(boxes) = boxes {
                    cache.carry(&keys, |key| spared(key, boxes));
                }
                // An earlier frame's key does not return; dropping them keeps one this frame
                // spares from being evicted by backdrops that do change.
                cache.retain(|key| keys.contains(key));
                keys
            }
            None => Default::default(),
        };
        let mut backend =
            backend::RasterBackend::new(self, buffers, workers, backdrops, keys, recycled, limit);
        let pixels = plan.render(&mut backend)?;
        Ok((pixels, backend.cleared))
    }
}

/// No damage box of a partial frame reaches what the backdrop of `key` reads: what lies
/// beneath it there is the earlier frame's.
fn spared(key: &crate::renderer::backdrop_cache::BackdropKey, boxes: &[IRect]) -> bool {
    let [width, height] = key.size;
    let Ok(Some(region)) =
        crate::scene::backdrop_region::Region::new(key.clip, width, height, key.blur)
    else {
        return false;
    };
    // The filter samples up to a reduction past the box, as the damage's hold does.
    let b = region.bounds().inflate(
        f64::from(crate::scene::backdrop_region::MAX_SCALE + 1.0),
        f64::from(crate::scene::backdrop_region::MAX_SCALE + 1.0),
    );
    boxes.iter().all(|l| {
        b.x1 <= f64::from(l.x0)
            || b.x0 >= f64::from(l.x1)
            || b.y1 <= f64::from(l.y0)
            || b.y0 >= f64::from(l.y1)
    })
}

/// A box shadow with its own corner radii, `color` (unpremultiplied) blurred and outside its
/// owner, drawn under `transform` into a `width × height` mask.
pub(crate) fn corner_shadow(
    geometry: &crate::scene::shadow::CornerShadowGeometry,
    transform: Affine,
    width: u16,
    height: u16,
    color: [u8; 4],
) -> Pixmap {
    let mut pixels = Pixmap::new(width, height);
    let frame = IRect::frame(width, height);
    let (w, h) = (usize::from(width), usize::from(height));
    let px = backend::pixels(&mut pixels);
    let color = canvas::premultiply(color);
    if let Some(shape) = fill::fill(geometry.shape.path().iter(), transform, frame, 0) {
        for row in 0..shape.h {
            let start = (shape.y as usize + row) * w + shape.x as usize;
            for (p, c) in px[start..start + shape.w]
                .iter_mut()
                .zip(&shape.data[row * shape.w..(row + 1) * shape.w])
            {
                *p = canvas::scale(color, *c);
            }
        }
    }
    let sigma = geometry.sigma * transform.determinant().abs().sqrt() as f32;
    if sigma > 0.0 {
        blur::blur(px, w, h, sigma, &mut Vec::new());
    }
    let keep = fill::fill(geometry.knockout().iter(), transform, frame, 0).unwrap_or_default();
    let mut row = vec![0u8; w];
    for (y, line) in px.chunks_exact_mut(w).enumerate() {
        use coverage::Coverage;
        match keep.row(y as i32, 0, width.into(), &mut row) {
            coverage::Row::Empty => line.fill([0; 4]),
            coverage::Row::Full => {}
            coverage::Row::Partial => {
                for (p, c) in line.iter_mut().zip(&row) {
                    *p = canvas::scale(*p, *c);
                }
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests;
