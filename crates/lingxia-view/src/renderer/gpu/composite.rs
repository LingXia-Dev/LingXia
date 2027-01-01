//! GPU implementation of the shared composition order; no CPU pixel readback.
use crate::{
    renderer::gpu::blur::{BlurPass, Edge, Source},
    renderer::gpu::color_filter::SaturationPass,
    renderer::gpu::kawase::KawaseBlurPass,
    renderer::gpu::liquid_glass::{GlassPassParams, LiquidGlassPass},
    renderer::gpu::pass::{SceneRenderer, Target},
    scene::backdrop_region,
    scene::composite::{Backend, Extent, Layer, Step},
    scene::glass::{GlassShape, GlassTier, ResolvedGlassMaterial, union_bounds},
    scene::node::ClipSnapshot,
};
use std::ops::Range;
use vello_gpu::{Scene, TargetInit, TextureBindings, TextureId};

pub use crate::renderer::gpu::surface::{Surface, TextureStats};

/// `clip` flattened finely in device pixels. The renderer's own curve tolerance leaves facets a
/// small rounded corner shows.
fn smooth_path(clip: &ClipSnapshot) -> kurbo::BezPath {
    let mut path = kurbo::BezPath::new();
    kurbo::flatten(clip.path(), 0.01, |el| path.push(el));
    path
}

/// What one composited frame did, for diagnostics: counts, pixels and CPU microseconds.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositeStats {
    /// Scene draws, each one renderer pass and one queue submit.
    pub draws: u32,
    /// Target pixels of those draws.
    pub draw_pixels: u64,
    /// Building the display's content scenes.
    pub content_scene_us: u64,
    /// Building the compositor's own scenes: layer composites, backdrop filters and placement.
    pub composite_scene_us: u64,
    /// Renderer encode and submit of the draws.
    pub encode_us: u64,
    pub submit_us: u64,
    /// Queue submits besides the draws': clears, copies, standalone filters.
    pub submits: u32,
    pub clears: u32,
    pub copies: u32,
    pub copy_pixels: u64,
    pub backdrop_hits: u32,
    pub backdrop_misses: u32,
    /// Pixels the missed backdrops captured, and blurred at the filter's resolution.
    pub capture_pixels: u64,
    pub filter_pixels: u64,
    /// Nested groups the texture budget drew flattened; nonzero means a visual downgrade.
    pub flattened: u32,
    /// Planning the frame and keying its backdrops, cache lookups, and the clear, copy and
    /// filter submits: what the counters above leave out of the frame's wall time.
    pub plan_us: u64,
    pub lookup_us: u64,
    pub other_submit_us: u64,
    pub total_us: u64,
    /// Number of Liquid Glass layers rendered in this frame.
    pub glass_groups: u32,
    /// The same by what they drew, ordered solid, liquid.
    pub glass_mode_counts: [u32; 2],
    /// CPU time encoding the Liquid Glass shader pass (µs).
    pub glass_pass_us: u64,
    /// Glass layers that reused their blurred page, as when only the pointer's light moved.
    pub glass_cache_hits: u32,
}

impl CompositeStats {
    fn record_glass(&mut self, mode: GlassTier) {
        self.glass_groups += 1;
        self.glass_mode_counts[mode as usize] += 1;
    }
}

/// One scene draw of a composited frame: which step issued it, its target size and CPU µs.
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawRecord {
    /// `root` draws into the frame's output; `layer` into a group's surface; `backdrop` places
    /// a filtered backdrop.
    pub kind: &'static str,
    pub width: u16,
    pub height: u16,
    pub encode_us: u64,
    pub submit_us: u64,
}

/// Device-bound pipelines and scratch reused across frames. A draw callback and
/// its borrowed display list live only for the duration of `render`.
pub struct Compositor {
    renderer: SceneRenderer,
    pool: crate::renderer::gpu::surface::Pool,
    saturation: Option<SaturationPass>,
    blur: Option<BlurPass>,
    kawase: Option<KawaseBlurPass>,
    liquid_glass: Option<LiquidGlassPass>,
    /// The display's light and press glow, for the time of its render.
    glass_light_pos: Option<[f32; 2]>,
    glass_press_glow: Option<[f32; 4]>,
    /// The page under the overlay being drawn, for the time of its render.
    underlay: Option<super::underlay::Underlay>,
    /// What glass sees where the page is cut open to a live web view, whose pixels are the
    /// system's: the page's canvas.
    canvas: [u8; 4],
    /// Where those holes are, in device pixels.
    holes: Vec<kurbo::Rect>,
    /// Frames in a row drawn without composition.
    direct_frames: u64,
    /// Cached `(sharp_bg, blur_bg)` pairs keyed by `BackdropKey`, reused when only the light moves.
    glass_blurs: crate::renderer::backdrop_cache::BackdropCache<(Surface, Surface)>,
    depth: Vec<(u16, u16, wgpu::TextureView)>,
    depth_allocations: u64,
    images: crate::renderer::gpu::images::ImageTextures,
    glyph_cache: glifo::GlyphPrepCache,
    budget_warned: bool,
    /// Filtered backdrop images reused while what lies beneath them stays the same.
    backdrops: crate::renderer::backdrop_cache::BackdropCache<Surface>,
    /// Backdrops captured and filtered, as opposed to taken from the cache.
    backdrop_filters: u64,
    /// The last rendered plan's work.
    stats: CompositeStats,
    draws: Vec<DrawRecord>,
}

impl Compositor {
    /// The scene renderer, so a test's reference can draw text through the same glyph atlas.
    #[cfg(test)]
    pub(crate) fn scene_renderer(&self) -> SceneRenderer {
        self.renderer.clone()
    }

    /// Discard idle textures and depth on suspend. Older leases cannot refill the pool.
    pub fn clear(&mut self) {
        self.backdrops.clear();
        self.glass_blurs.clear();
        self.pool.clear();
        self.depth.clear();
        self.images.clear();
        self.glyph_cache = Default::default();
    }

    /// The next composed frame can recreate these textures from its display list.
    pub(crate) fn release_transient(&mut self) {
        self.backdrops.clear();
        self.glass_blurs.clear();
        self.pool.release_idle();
        self.depth.clear();
        self.images.clear();
    }

    pub fn texture_stats(&self) -> TextureStats {
        let mut stats = self.pool.stats();
        stats.depth_textures = self.depth.len();
        stats.depth_pixels = self
            .depth
            .iter()
            .map(|(w, h, _)| u64::from(*w) * u64::from(*h))
            .sum();
        stats.depth_allocations = self.depth_allocations;
        stats
    }

    pub fn new(_device: &wgpu::Device) -> Self {
        Self::with_renderer(Default::default())
    }

    pub(crate) fn with_renderer(renderer: SceneRenderer) -> Self {
        Self {
            renderer,
            pool: Default::default(),
            saturation: None,
            blur: None,
            kawase: None,
            liquid_glass: None,
            glass_light_pos: None,
            glass_press_glow: None,
            underlay: None,
            canvas: [0; 4],
            holes: Vec::new(),
            direct_frames: 0,
            glass_blurs: Default::default(),
            depth: Vec::new(),
            depth_allocations: 0,
            images: Default::default(),
            glyph_cache: Default::default(),
            budget_warned: false,
            backdrops: Default::default(),
            backdrop_filters: 0,
            stats: CompositeStats::default(),
            draws: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn lease(
        &mut self,
        device: &wgpu::Device,
        width: u16,
        height: u16,
    ) -> Result<Surface, String> {
        self.pool.lease(device, width, height)
    }

    #[cfg(test)]
    pub(crate) fn cache_backdrops(&mut self, surfaces: Vec<Surface>) {
        for (index, surface) in surfaces.into_iter().enumerate() {
            let size = surface.size();
            let bytes = u64::from(size.width) * u64::from(size.height) * 4;
            let key = crate::renderer::backdrop_cache::test_key(index as u16);
            self.backdrops.insert(key, surface, bytes, u64::MAX);
        }
    }

    #[cfg(test)]
    pub(crate) fn budget_warned(&self) -> bool {
        self.budget_warned
    }

    /// The page drew a frame without composition: after some of them it keeps nothing for one.
    pub(crate) fn drew_direct(&mut self) {
        self.direct_frames += 1;
        if self.direct_frames == super::surface::IDLE_FRAMES {
            self.release_transient();
        }
    }

    /// What glass over `region` sees where the page is cut open there, if it is.
    fn behind_holes(&self, region: &crate::scene::backdrop_region::Region) -> Option<[u8; 4]> {
        let region = region.bounds();
        (self.underlay.is_some() || self.holes.iter().any(|hole| hole.overlaps(region)))
            .then_some(self.canvas)
    }

    /// Reserve the other output, then let caches yield before flattening further groups.
    /// The flag marks a temporary downgrade that an unchanged frame should retry.
    pub(crate) fn fit(
        &mut self,
        plan: crate::scene::composite::Plan,
        reusing_root: bool,
    ) -> (crate::scene::composite::Plan, bool) {
        let (width, height) = plan.dimensions();
        self.direct_frames = 0;
        self.pool.start_frame(width, height);
        // A damaged slot already holds the root charged to this plan.
        let reused = if reusing_root {
            u64::from(width) * u64::from(height) * 4
        } else {
            0
        };
        let limit = crate::scene::composite::plan_budget(width, height);
        let (plan, reserved) = plan.within(limit);
        while plan.working_bytes() > self.pool.available() + reused
            && (self.backdrops.evict_oldest() || self.glass_blurs.evict_oldest())
        {}
        let available = (self.pool.available() + reused).min(limit);
        let (plan, extra) = plan.within(available);
        let flattened = reserved + extra;
        if flattened > 0 && !self.budget_warned {
            self.budget_warned = true;
            log::warn!(
                target: "lingxia_view",
                "VIEW_BUDGET: this page's layers need more GPU texture memory than `leaseFrames` allows ({available} bytes free at {width}x{height}); {flattened} nested group(s) draw flattened"
            );
        }
        (plan, extra > 0)
    }

    fn depth_view(
        &mut self,
        device: &wgpu::Device,
        size: &vello_gpu::RenderSize,
    ) -> wgpu::TextureView {
        let entry = if let Some(index) = self
            .depth
            .iter()
            .position(|(w, h, _)| *w == size.width && *h == size.height)
        {
            self.depth.remove(index)
        } else {
            let pixels = u64::from(size.width) * u64::from(size.height);
            while !self.depth.is_empty()
                && (self.depth.len() >= 4
                    || self
                        .depth
                        .iter()
                        .map(|(w, h, _)| u64::from(*w) * u64::from(*h))
                        .sum::<u64>()
                        + pixels
                        > 4 * 1024 * 1024)
            {
                self.depth.remove(0);
            }
            self.depth_allocations += 1;
            (
                size.width,
                size.height,
                crate::renderer::gpu::pass::depth_texture_view(device, size),
            )
        };
        let view = entry.2.clone();
        self.depth.push(entry);
        view
    }

    pub fn render<F>(
        &mut self,
        plan: &crate::scene::composite::Plan,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draw: F,
    ) -> Result<Surface, String>
    where
        F: FnMut(Range<usize>, (u16, u16), &mut Scene, &mut TextureBindings) -> Result<(), String>,
    {
        let (width, height) = plan.dimensions();
        self.pool.start_frame(width, height);
        self.render_keyed(
            plan,
            device,
            queue,
            draw,
            Default::default(),
            None,
            Vec::new(),
        )
    }

    fn render_keyed<F>(
        &mut self,
        plan: &crate::scene::composite::Plan,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draw: F,
        backdrops: std::collections::VecDeque<crate::renderer::backdrop_cache::BackdropKey>,
        kept: Option<Kept>,
        reaches: Vec<[f32; 4]>,
    ) -> Result<Surface, String>
    where
        F: FnMut(Range<usize>, (u16, u16), &mut Scene, &mut TextureBindings) -> Result<(), String>,
    {
        self.stats = CompositeStats::default();
        self.draws.clear();
        let mut gpu = Gpu {
            device,
            queue,
            resources: self,
            draw,
            backdrops,
            uncleared: Vec::new(),
            filter_commands: Vec::new(),
            filter_leases: Vec::new(),
            pending: Vec::new(),
            root: None,
            reaches,
            kept,
        };
        let result = plan.render(&mut gpu).and_then(|surface| {
            gpu.settle(&surface)?;
            Ok::<_, String>(surface)
        });
        // A rejected frame can still have published sharp/blur cache entries.
        gpu.flush_filters()?;
        result
    }

    /// Backdrop images held for later frames: their count and bytes.
    pub fn cached_backdrops(&self) -> (usize, u64) {
        (self.backdrops.len(), self.backdrops.bytes())
    }

    #[cfg(test)]
    pub(crate) fn cached_glass(&self) -> usize {
        self.glass_blurs.len()
    }

    /// Backdrops captured and filtered so far, rather than taken from the cache.
    pub fn backdrop_filters(&self) -> u64 {
        self.backdrop_filters
    }

    /// The last rendered plan's work.
    pub fn stats(&self) -> CompositeStats {
        self.stats
    }

    /// The last rendered plan's scene draws, in order.
    pub fn draws(&self) -> &[DrawRecord] {
        &self.draws
    }

    pub(super) fn unchanged(&mut self, surface: Surface) -> Surface {
        self.stats = CompositeStats {
            flattened: surface.flattened.len() as u32,
            ..Default::default()
        };
        self.draws.clear();
        surface
    }

    /// Render a retained display using the same text/image encoders as Presenter.
    pub fn render_display(
        &mut self,
        display: &crate::DisplayList,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Surface, String> {
        self.render_display_over(display, device, queue, None)
    }

    /// [`Self::render_display`]; with `kept`, drawn only inside its boxes over the frame its
    /// surface holds, which differs from `display` nowhere else.
    pub(crate) fn render_display_over(
        &mut self,
        display: &crate::DisplayList,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kept: Option<Kept>,
    ) -> Result<Surface, String> {
        let started = std::time::Instant::now();
        let (plan, mut refit) = self.fit(display.composition_plan()?, kept.is_some());
        let kept = kept.filter(|k| &k.surface.flattened == plan.flattened_layers());
        if let Some(kept) = kept.as_ref().filter(|k| k.boxes.is_empty()) {
            let mut surface = kept.surface.clone();
            surface.refit = refit;
            return Ok(self.unchanged(surface));
        }
        let result = self.draw_plan(display, device, queue, kept, &plan, started);
        let (result, plan) = if matches!(&result, Err(error) if error == super::surface::LEASE_LIMIT)
        {
            self.backdrops.clear();
            self.glass_blurs.clear();
            let frame = u64::from(display.width) * u64::from(display.height) * 4;
            let (flat, _) = plan.within(frame);
            refit = true;
            (
                self.draw_plan(display, device, queue, None, &flat, started),
                flat,
            )
        } else {
            (result, plan)
        };
        self.stats.flattened = plan.flattened_layers().len() as u32;
        let mut output = result?;
        output.flattened = plan.flattened_layers().clone();
        output.refit = refit;
        Ok(output)
    }

    fn draw_plan(
        &mut self,
        display: &crate::DisplayList,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kept: Option<Kept>,
        plan: &crate::scene::composite::Plan,
        started: std::time::Instant,
    ) -> Result<Surface, String> {
        let cull = kept.as_ref().map(|kept| kept.bounds());
        let washes = display.solid_washes(&plan.flattened_layers().solid);
        let backdrops = crate::renderer::backdrop_cache::keys(plan, display, true);
        // Scrolling under glass gives it a new key each frame, and an old one does not return.
        self.glass_blurs.retain(|key| backdrops.contains(key));
        let filters = plan
            .steps()
            .iter()
            .filter(|step| matches!(step, Step::Push(Layer::Backdrop { .. })))
            .count();
        let reaches = if backdrops.len() > 1 {
            display.reaches()?
        } else {
            Vec::new()
        };
        let plan_us = crate::renderer::micros(started);
        // Move caches out for the callback's lifetime; restore them on errors too.
        let mut images = std::mem::take(&mut self.images);
        let mut glyph_cache = std::mem::take(&mut self.glyph_cache);
        let mut glyph_images = std::collections::HashMap::new();
        let renderer = self.renderer.clone();
        let image_ids = display
            .bitmaps()
            .map(|bitmap| {
                let pixels = bitmap.pixels();
                (
                    std::sync::Arc::as_ptr(pixels) as usize,
                    crate::renderer::gpu::text::source(pixels),
                )
            })
            .collect();
        self.glass_light_pos = display.glass_light_pos;
        self.glass_press_glow = display.glass_press_glow;
        self.underlay = display.underlay.clone();
        self.canvas = display.canvas;
        self.holes = display.web_holes()?;
        let result = self.render_keyed(
            plan,
            device,
            queue,
            |span, origin, scene, bindings| {
                renderer.with_resources(
                    device,
                    queue,
                    scene.width(),
                    scene.height(),
                    |resources| {
                        display.sparse_span_within(
                            &mut crate::renderer::gpu::text::Glyphs {
                                prep: &mut glyph_cache,
                                atlas: Some(resources),
                            },
                            scene,
                            &image_ids,
                            &mut glyph_images,
                            span,
                            origin,
                            cull,
                            &washes,
                        )
                    },
                )??;
                *bindings = images.bind_retained(
                    device,
                    queue,
                    display
                        .bitmaps()
                        .map(|bitmap| bitmap.pixels().clone())
                        .chain(glyph_images.values().cloned()),
                )?;
                crate::renderer::gpu::video::bind(display, device, bindings);
                Ok(())
            },
            backdrops,
            kept,
            reaches,
        );
        self.backdrops.finish_gpu_frame(filters);
        self.glass_light_pos = None;
        self.glass_press_glow = None;
        self.underlay = None;
        self.holes.clear();
        images.retain(
            display
                .bitmaps()
                .map(|bitmap| bitmap.pixels().clone())
                .chain(glyph_images.into_values()),
        );
        self.stats.plan_us = plan_us;
        glyph_cache.maintain();
        self.images = images;
        self.glyph_cache = glyph_cache;
        self.stats.total_us = crate::renderer::micros(started);
        result
    }
}

struct Gpu<'a, F> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    resources: &'a mut Compositor,
    draw: F,
    /// The key of each backdrop still to filter, in plan order; empty when nothing is cached.
    backdrops: std::collections::VecDeque<crate::renderer::backdrop_cache::BackdropKey>,
    /// Blank surfaces not yet cleared: the first draw into one clears it in the same pass.
    uncleared: Vec<Surface>,
    /// Work recorded for a surface and not drawn yet: one pass draws it when the surface is read.
    pending: Vec<Pending>,
    // Glass, blur and saturation bind private uniforms. Submit them before the
    // next consumer in the same call. Vello's shared uploads cannot be deferred.
    filter_commands: Vec<wgpu::CommandBuffer>,
    // Keep a blur's scratch and inputs out of the pool until submission.
    filter_leases: Vec<Surface>,
    // Keep only the root for draw diagnostics. Holding every target pins finished groups.
    root: Option<Surface>,
    /// What each drawn index can touch; empty when no second backdrop could profit.
    reaches: Vec<[f32; 4]>,
    /// The previous frame's output and the boxes this frame changes: drawn only there.
    kept: Option<Kept>,
}

/// A frame's output kept for the next frame, with the device boxes `[x0, y0, x1, y1]` where
/// that frame differs from it.
pub(crate) struct Kept {
    pub(crate) surface: Surface,
    pub(crate) boxes: Vec<[u16; 4]>,
    /// The fill the boxes start from: the page's floor.
    pub(crate) canvas: [u8; 4],
}

impl Kept {
    /// The boxes as one path, in frame pixels.
    fn path(&self) -> kurbo::BezPath {
        let mut path = kurbo::BezPath::new();
        for &[x0, y0, x1, y1] in &self.boxes {
            let rect = kurbo::Rect::new(x0.into(), y0.into(), x1.into(), y1.into());
            path.extend(kurbo::Shape::path_elements(&rect, 0.1));
        }
        path
    }

    /// The box around them all, in frame pixels.
    fn bounds(&self) -> kurbo::Rect {
        self.boxes
            .iter()
            .map(|&[x0, y0, x1, y1]| kurbo::Rect::new(x0.into(), y0.into(), x1.into(), y1.into()))
            .reduce(|a, b| a.union(b))
            .unwrap_or(kurbo::Rect::ZERO)
    }

    fn touches(&self, area: kurbo::Rect) -> bool {
        self.boxes.iter().any(|&[x0, y0, x1, y1]| {
            let rect = kurbo::Rect::new(x0.into(), y0.into(), x1.into(), y1.into());
            !rect.intersect(area).is_zero_area()
        })
    }
}

/// Keeps what `scene` draws next inside the changed boxes, when the frame draws only those.
fn hold(scene: &mut Scene, kept: &Option<Kept>) {
    if let Some(kept) = kept {
        scene.push_clip_path(&kept.path());
    }
}

fn release(scene: &mut Scene, kept: &Option<Kept>) {
    if kept.is_some() {
        scene.pop_clip();
    }
}

/// A surface's recorded work. Each pass loads and stores the whole surface, so content spans,
/// composited groups and placed backdrops share one pass until something reads the surface.
struct Pending {
    target: Surface,
    scene: Scene,
    /// Content draws' image bindings; compositor images bind apart, so a draw that replaces
    /// the set keeps them.
    content: Option<TextureBindings>,
    placed: Vec<(TextureId, wgpu::TextureView)>,
    /// What the recording draws over, as frame boxes `[x0, y0, x1, y1]`: elsewhere the target
    /// already holds everything beneath.
    touched: Vec<[f32; 4]>,
    /// Surfaces the scene samples, held so the pool cannot lease them out before the pass.
    sources: Vec<Surface>,
    held_bytes: u64,
}

impl Pending {
    /// Binds `source` under a new id; the scene's image paints use it.
    fn place(&mut self, source: &Surface) -> TextureId {
        let id = TextureId(1 + self.placed.len() as u64);
        let size = source.size();
        self.held_bytes += u64::from(size.width) * u64::from(size.height) * 4;
        self.placed.push((id, source.view().clone()));
        self.sources.push(source.clone());
        id
    }
}

impl<F> Gpu<'_, F> {
    fn blank_surface(&mut self, extent: Extent) -> Result<Surface, String> {
        let (width, height) = size(extent);
        let surface = self.overwritten(width, height)?;
        self.uncleared.push(surface.clone());
        Ok(surface)
    }

    /// Only hold filter temporaries while the next surface still fits.
    fn overwritten(&mut self, width: u16, height: u16) -> Result<Surface, String> {
        loop {
            let lease = self.resources.pool.lease(self.device, width, height);
            if !matches!(&lease, Err(e) if e == super::surface::LEASE_LIMIT) {
                return lease;
            }
            // Admission counts live groups and one filter. Submit finished work and
            // evict optional captures before letting it displace another group.
            if !self.filter_commands.is_empty() {
                self.flush_filters()?;
            } else if let Some(target) = self
                .pending
                .iter()
                .find(|p| p.held_bytes > 0)
                .map(|p| p.target.clone())
            {
                self.settle(&target)?;
            } else if !(self.resources.backdrops.evict_oldest()
                || self.resources.glass_blurs.evict_oldest())
            {
                return lease;
            }
        }
    }

    fn flush_filters(&mut self) -> Result<(), String> {
        self.resources.renderer.loss.check()?;
        if self.filter_commands.is_empty() {
            return Ok(());
        }
        let started = std::time::Instant::now();
        self.queue.submit(self.filter_commands.drain(..));
        self.resources.stats.other_submit_us += crate::renderer::micros(started);
        self.resources.stats.submits += 1;
        self.filter_leases.clear();
        self.resources.renderer.loss.check()
    }

    /// The recording for `target`, started if there is none.
    fn pending(&mut self, target: &Surface) -> usize {
        if let Some(index) = self.pending.iter().position(|p| p.target.same(target)) {
            return index;
        }
        let size = target.size();
        self.pending.push(Pending {
            target: target.clone(),
            scene: Scene::new(size.width, size.height),
            content: None,
            placed: Vec::new(),
            touched: Vec::new(),
            sources: Vec::new(),
            held_bytes: 0,
        });
        self.pending.len() - 1
    }

    /// The recording for `target`, drawn first if holding `source` too would keep more than a
    /// frame's worth of finished groups out of the pool.
    fn pending_beside(&mut self, target: &Surface, source: &Surface) -> Result<usize, String> {
        let size = source.size();
        let bytes = u64::from(size.width) * u64::from(size.height) * 4;
        let target_size = target.size();
        let frame = u64::from(target_size.width) * u64::from(target_size.height) * 4;
        if self
            .pending
            .iter()
            .any(|p| p.target.same(target) && p.held_bytes > 0 && p.held_bytes + bytes > frame)
        {
            self.settle(target)?;
        }
        Ok(self.pending(target))
    }

    /// [`Self::settle`] before a backdrop reads `surface` under `area` (frame `[x, y, w, h]`).
    /// Each settle is a pass over the whole surface, the dearest thing a tiled GPU does, so work
    /// recorded elsewhere waits: a column of cards takes one pass, not one each. The blur's
    /// fringe may then miss a neighbour's shadow, which glass has no business sampling.
    fn settle_under(&mut self, surface: &Surface, area: [f32; 4]) -> Result<(), String> {
        let [x, y, w, h] = area;
        let clear = !self.uncleared.iter().any(|held| held.same(surface))
            && self
                .pending
                .iter()
                .find(|p| p.target.same(surface))
                .is_none_or(|p| {
                    p.touched.iter().all(|&[x0, y0, x1, y1]| {
                        x0 >= x + w || x1 <= x || y0 >= y + h || y1 <= y || x0 >= x1 || y0 >= y1
                    })
                });
        if clear {
            return Ok(());
        }
        self.settle(surface)
    }

    /// Draw `surface`'s recorded work, or clear it if it is still blank, before it is read.
    fn settle(&mut self, surface: &Surface) -> Result<(), String> {
        if let Some(index) = self.pending.iter().position(|p| p.target.same(surface)) {
            let pending = self.pending.swap_remove(index);
            let mut bindings = pending.content.unwrap_or_default();
            for (id, view) in pending.placed {
                bindings.insert(id, view);
            }
            return self.render(
                &pending.scene,
                &bindings,
                surface,
                TargetInit::SrcOver,
                "layer",
            );
        }
        if !self.take_uncleared(surface) {
            return Ok(());
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("LingXia clear composition surface"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: surface.view(),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        self.filter_commands.push(encoder.finish());
        self.flush_filters()?;
        self.resources.stats.clears += 1;
        Ok(())
    }

    fn take_uncleared(&mut self, surface: &Surface) -> bool {
        let Some(index) = self.uncleared.iter().position(|held| held.same(surface)) else {
            return false;
        };
        self.uncleared.swap_remove(index);
        true
    }

    fn render(
        &mut self,
        scene: &Scene,
        bindings: &TextureBindings,
        target: &Surface,
        init: TargetInit<'_>,
        kind: &'static str,
    ) -> Result<(), String> {
        let init = match init {
            TargetInit::SrcOver if self.take_uncleared(target) => {
                TargetInit::Clear(Default::default())
            }
            init => init,
        };
        let size = target.size();
        let (width, height) = (size.width, size.height);
        let pixels = u64::from(width) * u64::from(height);
        let depth = self.resources.depth_view(self.device, &size);
        let [encode, submit] = self.resources.renderer.draw_after(
            self.device,
            self.queue,
            scene,
            bindings,
            Target {
                size,
                view: target.view(),
                depth: Some(&depth),
                init,
            },
            &mut self.filter_commands,
        )?;
        self.filter_leases.clear();
        let stats = &mut self.resources.stats;
        stats.draws += 1;
        stats.draw_pixels += pixels;
        stats.encode_us += encode;
        stats.submit_us += submit;
        self.resources.draws.push(DrawRecord {
            kind: if self.root.as_ref().is_some_and(|root| root.same(target)) {
                "root"
            } else {
                kind
            },
            width,
            height,
            encode_us: encode,
            submit_us: submit,
        });
        Ok(())
    }
}

/// `source`, bound as `id`, drawn 1:1 with its top-left corner at `at`.
fn image(scene: &mut Scene, source: &Surface, id: TextureId, at: (f64, f64)) {
    image_paint(scene, source, Default::default(), id);
    let size = source.size();
    scene.set_paint_transform(kurbo::Affine::translate(at));
    scene.fill_rect(&kurbo::Rect::new(
        at.0,
        at.1,
        at.0 + size.width as f64,
        at.1 + size.height as f64,
    ));
    scene.reset_paint_transform();
}

fn corners([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    [x, y, x + w, y + h]
}

fn size([x0, y0, x1, y1]: Extent) -> (u16, u16) {
    (x1 - x0, y1 - y0)
}

/// Draws in frame coordinates onto a surface covering `extent`.
fn origin(scene: &mut Scene, extent: Extent) {
    scene.set_transform(kurbo::Affine::translate((
        -f64::from(extent[0]),
        -f64::from(extent[1]),
    )));
}

fn image_brush(
    scene: &mut Scene,
    source: &Surface,
    sampler: peniko::ImageSampler,
) -> TextureBindings {
    let mut bindings = TextureBindings::new();
    bindings.insert(TextureId(1), source.view().clone());
    image_paint(scene, source, sampler, TextureId(1));
    bindings
}

/// Sets `source`, bound as `id`, as the paint.
fn image_paint(scene: &mut Scene, source: &Surface, sampler: peniko::ImageSampler, id: TextureId) {
    let size = source.size();
    scene.set_paint(vello_gpu::Image {
        image: vello_gpu::ImageSource::external_texture(
            id,
            vello_gpu::TextureRegion::Rect(vello_gpu::RectU16::new(0, 0, size.width, size.height)),
            true,
        ),
        sampler,
    });
}

impl<F> Backend for Gpu<'_, F>
where
    F: FnMut(Range<usize>, (u16, u16), &mut Scene, &mut TextureBindings) -> Result<(), String>,
{
    type Surface = Surface;

    const BOUNDED: bool = true;

    fn root(&mut self, extent: Extent) -> Result<Surface, String> {
        let (width, height) = size(extent);
        let Some(kept) = self.kept.as_ref().filter(|kept| {
            let size = kept.surface.size();
            (size.width, size.height) == (width, height)
        }) else {
            self.kept = None;
            let surface = self.blank_surface(extent)?;
            self.root = Some(surface.clone());
            return Ok(surface);
        };
        let surface = kept.surface.clone();
        self.root = Some(surface.clone());
        let [r, g, b, a] = kept.canvas;
        let boxes: Vec<_> = kept.boxes.iter().map(|b| b.map(f32::from)).collect();
        // The boxes start from the page background, which is opaque: drawn over the kept
        // frame, they replace it there.
        let index = self.pending(&surface);
        self.pending[index].touched.extend(boxes);
        let scene = &mut self.pending[index].scene;
        origin(scene, extent);
        hold(scene, &self.kept);
        scene.set_paint(peniko::color::AlphaColor::<peniko::color::Srgb>::from_rgba8(r, g, b, a));
        scene.fill_rect(&kurbo::Rect::new(
            0.0,
            0.0,
            f64::from(width),
            f64::from(height),
        ));
        release(scene, &self.kept);
        Ok(surface)
    }

    fn blank(&mut self, extent: Extent) -> Result<Surface, String> {
        self.blank_surface(extent)
    }

    fn draw(
        &mut self,
        target: &mut Surface,
        extent: Extent,
        span: Range<usize>,
        clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        if span.is_empty() {
            return Ok(());
        }
        let started = std::time::Instant::now();
        let index = self.pending(target);
        let pending = &mut self.pending[index];
        match self.reaches.get(span.clone()) {
            Some(reaches) => pending
                .touched
                .extend(reaches.iter().filter(|r| r[0] < r[2] && r[1] < r[3])),
            None => pending.touched.push(extent.map(f32::from)),
        }
        origin(&mut pending.scene, extent);
        hold(&mut pending.scene, &self.kept);
        for clip in clips {
            pending.scene.push_clip_path(&smooth_path(clip));
        }
        (self.draw)(
            span,
            (extent[0], extent[1]),
            &mut pending.scene,
            pending.content.get_or_insert_default(),
        )?;
        for _ in clips {
            pending.scene.pop_clip();
        }
        release(&mut pending.scene, &self.kept);
        self.resources.stats.content_scene_us += crate::renderer::micros(started);
        Ok(())
    }

    fn snapshot(&mut self, source: &Surface) -> Result<Surface, String> {
        self.settle(source)?;
        let size = source.size();
        let target = self.overwritten(size.width, size.height)?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            source.texture().as_image_copy(),
            target.texture().as_image_copy(),
            source.texture().size(),
        );
        self.filter_commands.push(encoder.finish());
        self.flush_filters()?;
        let stats = &mut self.resources.stats;
        stats.copies += 1;
        stats.copy_pixels += u64::from(size.width) * u64::from(size.height);
        Ok(target)
    }

    fn composite(
        &mut self,
        target: &mut Surface,
        target_extent: Extent,
        source: &Surface,
        source_extent: Extent,
        layer: &Layer,
        clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        self.settle(source)?;
        let blurred = match layer {
            Layer::Blur(radius) if *radius > 0.0 => Some(self.blurred(source, *radius)?),
            _ => None,
        };
        let started = std::time::Instant::now();
        let index = self.pending_beside(target, source)?;
        let pending = &mut self.pending[index];
        pending.touched.push(source_extent.map(f32::from));
        let at = (f64::from(source_extent[0]), f64::from(source_extent[1]));
        if let Some((blurred, scale)) = &blurred {
            let id = pending.place(blurred);
            let scene = &mut pending.scene;
            origin(scene, target_extent);
            hold(scene, &self.kept);
            for clip in clips {
                scene.push_clip_path(&smooth_path(clip));
            }
            image_paint(scene, blurred, Default::default(), id);
            scene.set_paint_transform(kurbo::Affine::translate(at) * kurbo::Affine::scale(*scale));
            let (width, height) = size(source_extent);
            scene.fill_rect(&kurbo::Rect::new(
                at.0,
                at.1,
                at.0 + f64::from(width),
                at.1 + f64::from(height),
            ));
            scene.reset_paint_transform();
            for _ in clips {
                scene.pop_clip();
            }
            release(scene, &self.kept);
            self.resources.stats.composite_scene_us += crate::renderer::micros(started);
            return Ok(());
        }
        let id = pending.place(source);
        let scene = &mut pending.scene;
        origin(scene, target_extent);
        hold(scene, &self.kept);
        for clip in clips {
            scene.push_clip_path(&smooth_path(clip));
        }
        match layer {
            Layer::Clip(clip) => scene.push_clip_path(&smooth_path(clip)),
            Layer::Opacity(alpha)
            | Layer::Backdrop { opacity: alpha, .. }
            | Layer::LiquidGlass { opacity: alpha, .. } => scene.push_opacity_layer(*alpha),
            Layer::Mask(_) | Layer::Blur(_) => scene.push_layer(None, None, None, None, None),
        }
        image(scene, source, id, at);
        if let Layer::Mask(mask) = layer {
            for fade in &mask.layers {
                scene.push_layer(None, Some(crate::scene::mask::blend()), None, None, None);
                scene.set_paint(fade.gradient.clone());
                scene.set_paint_transform(fade.transform);
                scene.fill_path(&mask.path);
                scene.reset_paint_transform();
                scene.pop_layer();
            }
        }
        if matches!(layer, Layer::Clip(_)) {
            scene.pop_clip();
        } else {
            scene.pop_layer();
        }
        for _ in clips {
            scene.pop_clip();
        }
        release(scene, &self.kept);
        self.resources.stats.composite_scene_us += crate::renderer::micros(started);
        Ok(())
    }

    fn filter(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        layer: &Layer,
        frame: (u16, u16),
        extent: Extent,
    ) -> Result<Surface, String> {
        match layer {
            Layer::Backdrop { clip, .. } => {
                match self.backdrop(source, source_extent, layer, frame)? {
                    Some((filtered, region)) => self.place(&filtered, &region, clip, extent),
                    None => self.blank_surface(extent),
                }
            }
            Layer::LiquidGlass {
                shapes,
                merge_k,
                material,
                ..
            } => self.liquid_glass_surface(
                source,
                source_extent,
                shapes,
                *merge_k,
                *material,
                frame,
                extent,
            ),
            _ => Err("VIEW_COMPOSITE: expected backdrop or liquid glass".into()),
        }
    }

    const INLINE_BACKDROPS: bool = true;

    fn backdrop_into(
        &mut self,
        target: &mut Surface,
        target_extent: Extent,
        layer: &Layer,
        frame: (u16, u16),
        clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        match layer {
            Layer::Backdrop { clip, .. } => {
                let Some((filtered, region)) =
                    self.backdrop(target, target_extent, layer, frame)?
                else {
                    return Ok(());
                };
                let index = self.pending_beside(target, &filtered)?;
                let pending = &mut self.pending[index];
                pending.touched.push(corners(clip.extent()));
                let id = pending.place(&filtered);
                let scene = &mut pending.scene;
                origin(scene, target_extent);
                hold(scene, &self.kept);
                for clip in clips {
                    scene.push_clip_path(&smooth_path(clip));
                }
                scene.push_clip_path(&smooth_path(clip));
                image_paint(scene, &filtered, Default::default(), id);
                scene.set_paint_transform(region.placement());
                scene.fill_rect(&region.bounds());
                scene.reset_paint_transform();
                scene.pop_clip();
                for _ in clips {
                    scene.pop_clip();
                }
                release(scene, &self.kept);
                Ok(())
            }
            Layer::LiquidGlass {
                shapes,
                merge_k,
                material,
                ..
            } => self.liquid_glass_into(
                target,
                target_extent,
                shapes,
                *merge_k,
                *material,
                frame,
                clips,
            ),
            _ => Err("VIEW_COMPOSITE: expected backdrop or liquid glass".into()),
        }
    }

    fn reuse(
        &mut self,
        layer: &Layer,
        (width, height): (u16, u16),
        extent: Extent,
    ) -> Result<Option<Surface>, String> {
        let Layer::Backdrop { clip, blur, .. } = layer else {
            return Ok(None);
        };
        let started = std::time::Instant::now();
        let filtered = self
            .backdrops
            .front()
            .and_then(|key| self.resources.backdrops.get(key));
        self.resources.stats.lookup_us += crate::renderer::micros(started);
        let Some(filtered) = filtered else {
            return Ok(None);
        };
        let Some(region) = crate::scene::backdrop_region::Region::new(*clip, width, height, *blur)?
        else {
            return Ok(None);
        };
        self.backdrops.pop_front();
        self.resources.stats.backdrop_hits += 1;
        self.place(&filtered, &region, clip, extent).map(Some)
    }
}

impl<F> Gpu<'_, F> {
    /// The backdrop's filtered image and region, from the cache while what lies beneath holds;
    /// `None` when the backdrop covers nothing. Consumes the backdrop's cache key.
    fn backdrop(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        layer: &Layer,
        frame: (u16, u16),
    ) -> Result<Option<(Surface, crate::scene::backdrop_region::Region)>, String> {
        let Layer::Backdrop {
            clip,
            blur,
            saturation,
            ..
        } = layer
        else {
            return Err("VIEW_COMPOSITE: expected backdrop".into());
        };
        let key = self.backdrops.pop_front();
        let Some(region) =
            crate::scene::backdrop_region::Region::new(*clip, frame.0, frame.1, *blur)?
        else {
            return Ok(None);
        };
        // Changes that miss a backdrop leave its pixels as the kept frame shows them.
        if let Some(kept) = &self.kept
            && !kept.touches(region.bounds())
        {
            return Ok(None);
        }
        let filtered = self.cached_filter(
            source,
            source_extent,
            clip.extent(),
            &region,
            *blur,
            *saturation,
            key,
            frame,
            false,
        )?;
        Ok(Some((filtered, region)))
    }

    #[allow(clippy::too_many_arguments)]
    fn cached_filter(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        under: [f32; 4],
        region: &crate::scene::backdrop_region::Region,
        blur: f32,
        saturation: crate::scene::color_filter::Saturation,
        key: Option<crate::renderer::backdrop_cache::BackdropKey>,
        frame: (u16, u16),
        fills_holes: bool,
    ) -> Result<Surface, String> {
        let started = std::time::Instant::now();
        let cached = key
            .as_ref()
            .and_then(|key| self.resources.backdrops.get(key));
        self.resources.stats.lookup_us += crate::renderer::micros(started);
        if let Some(filtered) = cached {
            self.resources.stats.backdrop_hits += 1;
            return Ok(filtered);
        }
        // Only a miss reads the source. Keep cached layers in the pending draw.
        self.settle_under(source, under)?;
        self.resources.backdrop_filters += 1;
        self.resources.stats.backdrop_misses += 1;
        let filtered = match self.resources.behind_holes(region).filter(|_| fills_holes) {
            Some(canvas) => {
                let under = self.resources.underlay.clone();
                let filled = self.over_underlay(
                    source,
                    source_extent,
                    under.as_ref(),
                    canvas,
                    region,
                    frame,
                )?;
                let extent = [
                    region.x,
                    region.y,
                    region.x + region.width,
                    region.y + region.height,
                ];
                self.filtered(&filled, extent, region, blur, saturation)?
            }
            None => self.filtered(source, source_extent, region, blur, saturation)?,
        };
        if let Some(key) = key {
            let bytes = u64::from(region.filtered_width) * u64::from(region.filtered_height) * 4;
            // A quarter of the frame's lease budget, itself under `compositeBytes`;
            // `fit` evicts them before a frame would flatten.
            let budget = crate::renderer::gpu::surface::lease_budget(frame.0, frame.1) / 4;
            let started = std::time::Instant::now();
            self.resources
                .backdrops
                .insert(key, filtered.clone(), bytes, budget);
            self.resources.stats.lookup_us += crate::renderer::micros(started);
        }
        Ok(filtered)
    }

    /// The owner's surface: `filtered` stretched over the backdrop's region, within its clip.
    fn place(
        &mut self,
        filtered: &Surface,
        region: &crate::scene::backdrop_region::Region,
        clip: &crate::scene::node::ClipSnapshot,
        extent: Extent,
    ) -> Result<Surface, String> {
        let (width, height) = size(extent);
        let output = self.overwritten(width, height)?;
        let started = std::time::Instant::now();
        let mut scene = Scene::new(width, height);
        origin(&mut scene, extent);
        scene.push_clip_path(&smooth_path(clip));
        let bindings = image_brush(&mut scene, filtered, Default::default());
        scene.set_paint_transform(region.placement());
        scene.fill_rect(&region.bounds());
        scene.pop_clip();
        self.resources.stats.composite_scene_us += crate::renderer::micros(started);
        self.render(
            &scene,
            &bindings,
            &output,
            TargetInit::Clear(Default::default()),
            "backdrop",
        )?;
        Ok(output)
    }

    /// The backdrop's region of `source`, blurred and saturated at the filter's resolution.
    fn filtered(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        region: &crate::scene::backdrop_region::Region,
        blur: f32,
        saturation: crate::scene::color_filter::Saturation,
    ) -> Result<Surface, String> {
        let (x, y) = (
            region.x.checked_sub(source_extent[0]),
            region.y.checked_sub(source_extent[1]),
        );
        let (Some(x), Some(y)) = (x, y) else {
            return Err("VIEW_COMPOSITE: backdrop region outside its source".into());
        };
        if region.x + region.width > source_extent[2] || region.y + region.height > source_extent[3]
        {
            return Err("VIEW_COMPOSITE: backdrop region outside its source".into());
        }
        let (width, height) = (region.filtered_width, region.filtered_height);
        // A run of disjoint backdrops should still share a single scratch surface.
        if !self.filter_leases.is_empty() {
            self.flush_filters()?;
        }
        let filtered = self.overwritten(width, height)?;
        let scratch = self.overwritten(width, height)?;
        let colored = if !saturation.is_identity() {
            Some(self.overwritten(width, height)?)
        } else {
            None
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.resources
            .blur
            .get_or_insert_with(|| BlurPass::new(self.device))
            .apply(
                self.device,
                &mut encoder,
                Source {
                    texture: source.texture(),
                    origin: (x, y),
                    size: (region.width, region.height),
                },
                scratch.texture(),
                filtered.texture(),
                region.scale,
                blur / region.scale,
                Edge::Mirror,
            )?;
        if let Some(colored) = &colored {
            self.resources
                .saturation
                .get_or_insert_with(|| SaturationPass::new(self.device))
                .apply(
                    self.device,
                    &mut encoder,
                    filtered.texture(),
                    colored.texture(),
                    saturation,
                )?;
        }
        self.filter_commands.push(encoder.finish());
        self.filter_leases
            .extend([source.clone(), scratch, filtered.clone()]);
        if let Some(output) = &colored {
            self.filter_leases.push(output.clone());
        }
        let stats = &mut self.resources.stats;
        stats.capture_pixels += u64::from(region.width) * u64::from(region.height);
        stats.filter_pixels += u64::from(width) * u64::from(height);
        Ok(colored.unwrap_or(filtered))
    }

    /// A `blur-*` group's surface blurred by `radius` device pixels, at a fraction of its
    /// resolution, and that fraction's scale.
    fn blurred(&mut self, source: &Surface, radius: f32) -> Result<(Surface, f64), String> {
        let size = source.size();
        let (width, height, scale) = backdrop_region::blur_size(size.width, size.height, radius);
        let blurred = self.overwritten(width, height)?;
        let scratch = self.overwritten(width, height)?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.resources
            .blur
            .get_or_insert_with(|| BlurPass::new(self.device))
            .apply(
                self.device,
                &mut encoder,
                Source {
                    texture: source.texture(),
                    origin: (0, 0),
                    size: (size.width, size.height),
                },
                scratch.texture(),
                blurred.texture(),
                scale,
                radius / scale,
                Edge::Transparent,
            )?;
        self.filter_commands.push(encoder.finish());
        self.filter_leases
            .extend([source.clone(), scratch, blurred.clone()]);
        let stats = &mut self.resources.stats;
        stats.filter_pixels += u64::from(width) * u64::from(height);
        Ok((blurred, f64::from(scale)))
    }

    /// Filters what `shapes` show of `source`; `None` where the glass draws nothing.
    #[allow(clippy::too_many_arguments)]
    fn glass(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        shapes: &[GlassShape],
        merge_k: f32,
        material: ResolvedGlassMaterial,
        frame: (u16, u16),
    ) -> Result<Option<Glass>, String> {
        // Consume the slot even for solid and undamaged glass so the next backdrop never looks up
        // this layer's pixels.
        let key = self.backdrops.pop_front();
        self.resources.stats.record_glass(material.mode);
        let Some(bounds) = union_bounds(shapes) else {
            return Ok(None);
        };
        let union_clip = ClipSnapshot {
            bounds,
            radius: 0.0,
            radii: None,
            transform: None,
        };
        let filtered = match material.mode {
            GlassTier::Solid => None,
            GlassTier::Liquid => {
                let Some(drawn) = self.run_liquid_glass_pass(
                    source,
                    source_extent,
                    union_clip,
                    key,
                    shapes,
                    merge_k,
                    material,
                    frame,
                )?
                else {
                    return Ok(None);
                };
                Some(drawn)
            }
        };
        Ok(Some(Glass { bounds, filtered }))
    }

    /// Draws glass into `target`, over what it already holds.
    #[allow(clippy::too_many_arguments)]
    fn liquid_glass_into(
        &mut self,
        target: &mut Surface,
        target_extent: Extent,
        shapes: &[GlassShape],
        merge_k: f32,
        material: ResolvedGlassMaterial,
        frame: (u16, u16),
        clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        let Some(glass) = self.glass(target, target_extent, shapes, merge_k, material, frame)?
        else {
            return Ok(());
        };
        let index = match &glass.filtered {
            Some((filtered, _)) => self.pending_beside(target, filtered)?,
            None => self.pending(target),
        };
        let pending = &mut self.pending[index];
        pending.touched.push(corners(glass.bounds));
        let id = glass
            .filtered
            .as_ref()
            .map(|(filtered, _)| pending.place(filtered));
        let scene = &mut pending.scene;
        origin(scene, target_extent);
        hold(scene, &self.kept);
        for clip in clips {
            scene.push_clip_path(&smooth_path(clip));
        }
        glass.paint(scene, id, shapes, &material);
        for _ in clips {
            scene.pop_clip();
        }
        release(scene, &self.kept);
        Ok(())
    }

    /// Glass on a surface of its own, of `extent`: a group that fades or nests.
    #[allow(clippy::too_many_arguments)]
    fn liquid_glass_surface(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        shapes: &[GlassShape],
        merge_k: f32,
        material: ResolvedGlassMaterial,
        frame: (u16, u16),
        extent: Extent,
    ) -> Result<Surface, String> {
        let Some(glass) = self.glass(source, source_extent, shapes, merge_k, material, frame)?
        else {
            return self.blank_surface(extent);
        };
        let (width, height) = size(extent);
        let output = self.overwritten(width, height)?;
        let mut scene = Scene::new(width, height);
        origin(&mut scene, extent);
        let mut bindings = TextureBindings::new();
        let id = glass.filtered.as_ref().map(|(filtered, _)| {
            bindings.insert(TextureId(1), filtered.view().clone());
            TextureId(1)
        });
        glass.paint(&mut scene, id, shapes, &material);
        self.render(
            &scene,
            &bindings,
            &output,
            TargetInit::Clear(Default::default()),
            "backdrop",
        )?;
        Ok(output)
    }

    /// `region` of `source` over the page beneath the overlay, stretched to the `frame`.
    fn over_underlay(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        under: Option<&super::underlay::Underlay>,
        behind_holes: [u8; 4],
        region: &crate::scene::backdrop_region::Region,
        frame: (u16, u16),
    ) -> Result<Surface, String> {
        let output = self.overwritten(region.width, region.height)?;
        let mut scene = Scene::new(region.width, region.height);
        scene.set_transform(kurbo::Affine::translate((
            -f64::from(region.x),
            -f64::from(region.y),
        )));
        let mut bindings = TextureBindings::new();
        let whole = kurbo::Rect::new(0.0, 0.0, f64::from(frame.0), f64::from(frame.1));
        let [r, g, b, _] = behind_holes;
        scene.set_paint(peniko::color::AlphaColor::<peniko::color::Srgb>::from_rgba8(r, g, b, 255));
        scene.fill_rect(&whole);
        if let Some((view, [width, height], place)) =
            under.and_then(|under| Some((under.view.as_ref()?, under.size, under.place)))
        {
            let [x, y, w, h] = place.map(f64::from);
            let place = kurbo::Rect::from_origin_size(
                (x * whole.width(), y * whole.height()),
                (w * whole.width(), h * whole.height()),
            );
            bindings.insert(TextureId(1), view.clone());
            scene.set_paint(vello_gpu::Image {
                image: vello_gpu::ImageSource::external_texture(
                    TextureId(1),
                    vello_gpu::TextureRegion::Rect(vello_gpu::RectU16::new(0, 0, width, height)),
                    true,
                ),
                sampler: Default::default(),
            });
            scene.set_paint_transform(
                kurbo::Affine::translate(place.origin().to_vec2())
                    * kurbo::Affine::scale_non_uniform(
                        place.width() / f64::from(width),
                        place.height() / f64::from(height),
                    ),
            );
            scene.fill_rect(&place);
            scene.reset_paint_transform();
        }
        bindings.insert(TextureId(2), source.view().clone());
        image(
            &mut scene,
            source,
            TextureId(2),
            (f64::from(source_extent[0]), f64::from(source_extent[1])),
        );
        self.render(
            &scene,
            &bindings,
            &output,
            TargetInit::Clear(Default::default()),
            "underlay",
        )?;
        Ok(output)
    }

    /// Captures the expanded background region, runs `BlurPass` + `LiquidGlassPass` in a single
    /// command encoder, and returns the premultiplied glass texture covering `region`.
    #[allow(clippy::too_many_arguments)]
    fn run_liquid_glass_pass(
        &mut self,
        source: &Surface,
        source_extent: Extent,
        union_clip: ClipSnapshot,
        key: Option<crate::renderer::backdrop_cache::BackdropKey>,
        shapes: &[GlassShape],
        merge_k: f32,
        material: ResolvedGlassMaterial,
        frame: (u16, u16),
    ) -> Result<Option<(Surface, crate::scene::backdrop_region::Region)>, String> {
        let Some(region) = crate::scene::backdrop_region::Region::new_with_margin(
            union_clip,
            frame.0,
            frame.1,
            material.blur_radius,
            material.refraction_margin(),
        )?
        else {
            return Ok(None);
        };
        if let Some(kept) = &self.kept
            && !kept.touches(region.bounds())
        {
            return Ok(None);
        }
        let (x, y) = (
            region.x.checked_sub(source_extent[0]),
            region.y.checked_sub(source_extent[1]),
        );
        let (Some(x), Some(y)) = (x, y) else {
            return Err("VIEW_COMPOSITE: liquid glass region outside its source".into());
        };
        if region.x + region.width > source_extent[2] || region.y + region.height > source_extent[3]
        {
            return Err("VIEW_COMPOSITE: liquid glass region outside its source".into());
        }

        // Its tint is all it shows: no capture, no blur.
        let hides_page = material.hides_page();
        let cached = key
            .as_ref()
            .filter(|_| !hides_page)
            .and_then(|k| self.resources.glass_blurs.get(k))
            .filter(|(s, _)| {
                let sz = s.size();
                sz.width == region.width && sz.height == region.height
            });
        // Only a fresh capture reads the source. On a hit, keep recording
        // placement alongside the pending labels and controls.
        if cached.is_none() && !hides_page {
            self.settle_under(source, union_clip.bounds)?;
        }
        let output = self.overwritten(region.width, region.height)?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let (sharp, blurred, cache_hit) = if let Some((sharp, blurred)) = cached {
            self.resources.stats.glass_cache_hits += 1;
            (sharp, blurred, true)
        } else if hides_page {
            let tint = self.overwritten(1, 1)?;
            let [r, g, b, _] = material.tint_color.map(f64::from);
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lingxia glass tint"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: tint.view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            (tint.clone(), tint, false)
        } else {
            let under = self.resources.underlay.clone();
            let behind_holes = self.resources.behind_holes(&region);
            let sharp = match behind_holes {
                Some(canvas) => self.over_underlay(
                    source,
                    source_extent,
                    under.as_ref(),
                    canvas,
                    &region,
                    frame,
                )?,
                None => self.overwritten(region.width, region.height)?,
            };
            let (iterations, kawase_offset) = backdrop_region::schedule(material.blur_radius);
            let mip_dims = backdrop_region::mip_sizes(region.width, region.height, iterations);
            let mut mips = Vec::with_capacity(mip_dims.len());
            for (mw, mh) in mip_dims {
                mips.push(self.overwritten(mw, mh)?);
            }
            if behind_holes.is_none() {
                encoder.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: source.texture(),
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: u32::from(x),
                            y: u32::from(y),
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    sharp.texture().as_image_copy(),
                    wgpu::Extent3d {
                        width: u32::from(region.width),
                        height: u32::from(region.height),
                        depth_or_array_layers: 1,
                    },
                );
            }
            let mip_textures: Vec<&wgpu::Texture> = mips.iter().map(|s| s.texture()).collect();
            self.resources
                .kawase
                .get_or_insert_with(|| KawaseBlurPass::new(self.device))
                .apply(
                    self.device,
                    &mut encoder,
                    sharp.texture(),
                    &mip_textures,
                    kawase_offset,
                )?;
            let blurred = mips.swap_remove(0);
            if let Some(key) = key {
                let sharp_bytes = u64::from(region.width) * u64::from(region.height) * 4;
                let blur_sz = blurred.size();
                let blur_bytes = u64::from(blur_sz.width) * u64::from(blur_sz.height) * 4;
                let budget = crate::renderer::gpu::surface::lease_budget(frame.0, frame.1) / 4;
                self.resources.glass_blurs.insert(
                    key,
                    (sharp.clone(), blurred.clone()),
                    sharp_bytes + blur_bytes,
                    budget,
                );
            }
            (sharp, blurred, false)
        };

        let ox = f32::from(region.x);
        let oy = f32::from(region.y);
        let local_shapes: Vec<GlassShape> = shapes
            .iter()
            .map(|s| GlassShape {
                bounds: [s.bounds[0] - ox, s.bounds[1] - oy, s.bounds[2], s.bounds[3]],
                radii: s.radii,
            })
            .collect();
        let press_glow = match self.resources.glass_press_glow.filter(|&[gx, gy, ..]| {
            // The whole of a fused group is one piece of glass; the one beside it is not.
            material.interactive
                && shapes.iter().any(|shape| {
                    crate::scene::glass::pressed(shape.bounds, [gx, gy], material.pixel_scale)
                })
        }) {
            Some([gx, gy, gr, gi]) => [gx - ox, gy - oy, gr, gi],
            None => [0.0; 4],
        };
        let params = GlassPassParams {
            capture_width: region.width,
            capture_height: region.height,
            light_pos: self
                .resources
                .glass_light_pos
                .filter(|_| material.interactive)
                .map(|[x, y]| [x - ox, y - oy]),
            press_glow,
            merge_k,
            material,
            shapes: local_shapes,
        };
        let started = std::time::Instant::now();
        self.resources
            .liquid_glass
            .get_or_insert_with(|| LiquidGlassPass::new(self.device))
            .apply(
                self.device,
                &mut encoder,
                sharp.texture(),
                blurred.texture(),
                output.texture(),
                &params,
            )?;
        self.filter_commands.push(encoder.finish());
        let elapsed = crate::renderer::micros(started);
        let stats = &mut self.resources.stats;
        stats.glass_pass_us += elapsed;
        if !cache_hit && !hides_page {
            stats.copies += 1;
            let cap_px = u64::from(region.width) * u64::from(region.height);
            stats.copy_pixels += cap_px;
            stats.capture_pixels += cap_px;
            let blur_sz = blurred.size();
            stats.filter_pixels += u64::from(blur_sz.width) * u64::from(blur_sz.height);
        }
        Ok(Some((output, region)))
    }
}

fn srgb_rgba(c: [f32; 4]) -> peniko::color::AlphaColor<peniko::color::Srgb> {
    peniko::color::AlphaColor::<peniko::color::Srgb>::new(c)
}

fn paint_glass_elevation(scene: &mut Scene, shapes: &[GlassShape], scale: f32) {
    for shape in shapes {
        scene.set_paint(srgb_rgba([0.0, 0.0, 0.0, shape.elevation_alpha(scale)]));
        if let Some(g) = shape.elevation(scale) {
            let [x, y, w, h] = g.shape.bounds;
            scene.push_clip_path(&g.knockout());
            scene.fill_blurred_rounded_rect(
                &kurbo::Rect::new(x, y, x + w, y + h),
                g.shape.radii[0][0] as f32,
                g.sigma,
            );
            scene.pop_clip();
        }
    }
}

/// Glass ready to draw: its box, and what shows through it with the region that covers.
struct Glass {
    bounds: [f32; 4],
    filtered: Option<(Surface, crate::scene::backdrop_region::Region)>,
}

impl Glass {
    /// `id` is how the scene names the filtered surface.
    fn paint(
        &self,
        scene: &mut Scene,
        id: Option<TextureId>,
        shapes: &[GlassShape],
        material: &ResolvedGlassMaterial,
    ) {
        match self.filtered.as_ref().zip(id) {
            Some(((filtered, region), id)) => image(
                scene,
                filtered,
                id,
                (f64::from(region.x), f64::from(region.y)),
            ),
            None => paint_solid_glass(scene, shapes, material),
        }
    }
}

/// The device-pixel line just inside a shape's edge, whole pixels where the edge is on one.
fn hairline(shape: &GlassShape) -> kurbo::BezPath {
    let [x, y, w, h] = shape.bounds;
    GlassShape {
        bounds: [x + 0.5, y + 0.5, (w - 1.0).max(0.0), (h - 1.0).max(0.0)],
        radii: shape.radii.map(|r| (r - 0.5).max(0.0)),
    }
    .path()
}

fn paint_solid_glass(scene: &mut Scene, shapes: &[GlassShape], material: &ResolvedGlassMaterial) {
    paint_glass_elevation(scene, shapes, material.pixel_scale);
    let fill = srgb_rgba(material.fallback_fill);
    let border = srgb_rgba(material.fallback_border);
    let stroke = kurbo::Stroke::new(1.0);
    for shape in shapes {
        let path = shape.path();
        scene.set_paint(fill);
        scene.fill_path(&path);
        scene.set_paint(border);
        scene.set_stroke(stroke.clone());
        scene.stroke_path(&hairline(shape));
    }
}

#[cfg(test)]
mod retention_tests {
    use super::Compositor;
    use crate::renderer::gpu::{Context, surface::IDLE_FRAMES};
    use std::sync::Arc;

    #[test]
    fn large_displays_fit_both_slots_and_a_partial_redraw_the_same_way() {
        use crate::scene::composite::{Layer, Plan, Step};
        for (w, h) in [(4096, 4096), (5120, 2880), (6016, 3384)] {
            let frame = u64::from(w) * u64::from(h) * 4;
            for depth in [1, 2] {
                let mut compositor = Compositor::with_renderer(Default::default());
                let mut steps = vec![Step::Push(Layer::Opacity(0.5)); depth];
                steps.push(Step::Draw(0..1));
                steps.extend(vec![Step::Pop; depth]);
                let mut first = None;
                for (outputs, partial) in [(0, false), (1, false), (2, true)] {
                    compositor.pool.hold_outputs(outputs * frame);
                    let plan = Plan::new(w, h, 1, steps.clone()).unwrap();
                    let (plan, pressure) = compositor.fit(plan, partial);
                    assert!(!pressure);
                    let removed = plan.flattened_layers().len() as u32;
                    let expected = u32::from(w == 6016 && depth == 2);
                    assert_eq!(removed, expected, "{w}x{h}, depth {depth}, held {outputs}");
                    assert_eq!(
                        plan.working_bytes(),
                        frame * (1 + depth as u64 - u64::from(expected))
                    );
                    let prior = first.get_or_insert_with(|| plan.flattened_layers().clone());
                    assert_eq!(&*prior, plan.flattened_layers());
                }
            }
        }
    }

    #[test]
    #[ignore = "requires a GPU adapter"]
    fn resizing_keeps_compositor_uploads_and_releases_outputs() {
        let mut presenter = crate::renderer::gpu::Presenter::headless(Context::default()).unwrap();
        let (device, queue) = presenter.device_queue().unwrap();
        let mut compositor = Compositor::new(&device);
        let pixels = Arc::new(vello_gpu::Pixmap::new(16, 16));
        let weak = Arc::downgrade(&pixels);
        drop(
            compositor
                .images
                .bindings(&device, &queue, [pixels])
                .unwrap(),
        );
        presenter.composed[0] = Some(compositor.lease(&device, 96, 96).unwrap());
        presenter.compositor = Some(compositor);
        presenter.resized();
        assert!(presenter.composed.iter().all(Option::is_none));
        assert!(weak.upgrade().is_some());
        presenter.compositor.as_mut().unwrap().release_transient();
        assert!(weak.upgrade().is_none());
    }

    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn overlapping_filters_submit_with_their_consumers() {
        use crate::renderer::backdrop_tests::{READBACK_STRIDE, readback};
        use crate::scene::color_filter::Saturation;
        use crate::scene::composite::{Layer, Plan, Step};
        use crate::scene::node::ClipSnapshot;
        use peniko::color::palette::css;

        let domain = Context::default();
        let mut context = domain.lock().unwrap();
        let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
        let device = &context.devices[id].device;
        let queue = &context.devices[id].queue;
        let mut compositor = Compositor::new(device);
        let mut steps = vec![Step::Draw(0..1)];
        let mut extents = Vec::new();
        for (top, amount) in [(0u16, 1.0), (32, 0.0), (64, 1.0)] {
            extents.push([16, top, 80, 96]);
            steps.push(Step::Push(Layer::Backdrop {
                clip: ClipSnapshot {
                    bounds: [16.0, top.into(), 64.0, (96 - top).into()],
                    radius: 0.0,
                    radii: None,
                    transform: None,
                },
                paint: 1,
                blur: 4.0,
                saturation: Saturation::new(amount).unwrap(),
                opacity: 1.0,
            }));
            steps.push(Step::Pop);
        }
        steps.extend([Step::Push(Layer::Blur(2.0)), Step::Draw(1..2), Step::Pop]);
        extents.push([32, 32, 64, 64]);
        let plan = Plan::bounded(96, 96, 2, steps, extents).unwrap();
        let output = compositor
            .render(&plan, device, queue, |span, _, scene, _| {
                if span.start == 0 {
                    scene.set_paint(css::RED);
                    scene.fill_rect(&kurbo::Rect::new(0.0, 0.0, 96.0, 96.0));
                    scene.set_paint(css::WHITE);
                    scene.fill_rect(&kurbo::Rect::new(64.0, 0.0, 96.0, 96.0));
                } else {
                    scene.set_paint(css::LIME);
                    scene.fill_rect(&kurbo::Rect::new(40.0, 40.0, 56.0, 56.0));
                }
                Ok(())
            })
            .unwrap();
        let stats = compositor.stats();
        assert_eq!(stats.backdrop_misses, 3);
        assert_eq!(stats.draws, 5);
        assert_eq!(stats.submits, 0);
        let pixels = readback(device, queue, output.texture());
        let pixel = |x: usize, y: usize| {
            let start = y * READBACK_STRIDE as usize + x * 4;
            &pixels[start..start + 4]
        };
        // The staggered clips expose the same red/white edge after each pass.
        // Each blur spreads more of the red side onto the white side.
        let [one, two, three] = [16, 48, 80].map(|y| pixel(68, y));
        assert!(one[0] == 255 && one[1] < 255);
        assert!(
            one[0] > two[0] && two[0] > three[0],
            "{one:?} {two:?} {three:?}"
        );
        assert_eq!(pixel(4, 48), [255, 0, 0, 255]);
        let gray = pixel(28, 48);
        assert_eq!(gray[3], 255);
        assert!(gray[0] > 0 && gray[0] == gray[1] && gray[1] == gray[2]);
        assert!(pixel(39, 48)[1] > gray[1] && pixel(39, 48)[1] < pixel(48, 48)[1]);
        assert!(pixel(48, 48)[1] > 240);
    }

    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn unused_compositor_releases_uploaded_images() {
        let domain = Context::default();
        let mut context = domain.lock().unwrap();
        let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
        let device = &context.devices[id].device;
        let queue = &context.devices[id].queue;
        let mut compositor = Compositor::new(device);
        let upload = |c: &mut Compositor| {
            let pixels = Arc::new(vello_gpu::Pixmap::new(64, 64));
            let weak = Arc::downgrade(&pixels);
            drop(c.images.bindings(device, queue, [pixels]).unwrap());
            assert!(weak.upgrade().is_some());
            weak
        };

        let first = upload(&mut compositor);
        for _ in 1..IDLE_FRAMES {
            compositor.drew_direct();
        }
        assert!(first.upgrade().is_some());
        compositor.drew_direct();
        assert!(first.upgrade().is_none());

        let second = upload(&mut compositor);
        compositor.release_transient();
        assert!(second.upgrade().is_none());
    }
}
