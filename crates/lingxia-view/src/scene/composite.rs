//! Shared ordered composition of isolated groups and backdrop captures.
use crate::scene::{
    backdrop_region::{self, Region},
    glass::GlassTier,
};
use crate::{scene::color_filter::Saturation, scene::node::ClipSnapshot};
use std::ops::Range;

fn bytes(w: u16, h: u16) -> u64 {
    u64::from(w) * u64::from(h) * 4
}

fn budget(frame: u64, frames: usize) -> u64 {
    (frame * frames as u64).clamp(
        64 * 1024 * 1024,
        crate::protocol::limits::COMPOSITE_BYTES as u64,
    )
}

pub(crate) fn lease_budget(width: u16, height: u16) -> u64 {
    budget(bytes(width, height), crate::protocol::limits::LEASE_FRAMES)
}

/// Reserve the other slot even before it has drawn its first frame.
pub(crate) fn plan_budget(width: u16, height: u16) -> u64 {
    lease_budget(width, height).saturating_sub(bytes(width, height))
}

#[derive(Clone, Debug)]
pub enum Layer {
    /// An overflow clip; unlike an opacity group, it is not a backdrop root.
    Clip(ClipSnapshot),
    Opacity(f32),
    /// Filter lengths and clips are already resolved into device coordinates.
    Backdrop {
        clip: ClipSnapshot,
        blur: f32,
        saturation: Saturation,
        opacity: f32,
        /// Its paint's index in the display list: every command before it lies beneath.
        paint: usize,
    },
    /// `mask-image` fades, in device coordinates: the group is drawn through them.
    Mask(std::sync::Arc<DeviceMask>),
    /// `blur-*`: the group is blurred by this standard deviation in device pixels.
    Blur(f32),
    /// Liquid glass material layer (single shape or a `glass-merge` with `smin` union).
    LiquidGlass {
        shapes: Vec<crate::scene::glass::GlassShape>,
        merge_k: f32,
        material: crate::scene::glass::ResolvedGlassMaterial,
        opacity: f32,
        /// Its paint's index in the display list: every command before it lies beneath.
        paint: usize,
    },
}

/// A mask's fades and the box they cover, placed in device pixels.
#[derive(Clone, Debug)]
pub struct DeviceMask {
    pub(crate) layers: Vec<crate::scene::gradient::GradientBrush>,
    pub(crate) path: kurbo::BezPath,
}

impl DeviceMask {
    pub(crate) fn new(mask: &crate::scene::mask::Mask, device: kurbo::Affine) -> Self {
        use kurbo::Shape;
        let [x, y, w, h] = mask.bounds.map(f64::from);
        let placed = device * mask.transform;
        Self {
            layers: mask.layers.iter().map(|layer| layer.then(placed)).collect(),
            path: placed * kurbo::Rect::new(x, y, x + w, y + h).to_path(0.1),
        }
    }
}

impl Layer {
    fn is_root(&self) -> bool {
        matches!(
            self,
            Self::Backdrop { .. } | Self::LiquidGlass { .. } | Self::Mask(_) | Self::Blur(_)
        ) || matches!(self, Self::Opacity(alpha) if *alpha < 1.0)
    }

    pub(crate) fn is_backdrop_like(&self) -> bool {
        matches!(self, Self::Backdrop { .. } | Self::LiquidGlass { .. })
    }

    /// The actual read, peak scratch and image still live during placement.
    fn capture(
        &self,
        width: u16,
        height: u16,
        cpu: bool,
    ) -> Result<(Option<Region>, u64, u64), String> {
        use backdrop_region::capture_size;
        match self {
            Self::Backdrop {
                clip,
                blur,
                saturation,
                ..
            } if clip.bounds[2] > 0.0 && clip.bounds[3] > 0.0 => {
                let read = Region::new(*clip, width, height, *blur)?;
                let (w, h) = capture_size(clip.bounds, width, height, 0);
                let (pixels, padded) = backdrop_region::filter_pixels(w, h, *blur);
                let filtered = 4 * pixels;
                let scratch = if cpu {
                    filtered + padded * if *blur > 0.0 { 8 } else { 4 }
                } else {
                    filtered * if saturation.is_identity() { 2 } else { 3 }
                };
                Ok((read, scratch, filtered))
            }
            Self::LiquidGlass {
                shapes, material, ..
            } if !cpu && material.mode == GlassTier::Liquid => {
                let Some(bounds) = crate::scene::glass::union_bounds(shapes) else {
                    return Ok((None, 0, 0));
                };
                let margin = material.refraction_margin();
                let read = Region::new_with_margin(
                    ClipSnapshot {
                        bounds,
                        radius: 0.0,
                        radii: None,
                        transform: None,
                    },
                    width,
                    height,
                    material.blur_radius,
                    margin,
                )?;
                // Avoid cancellation in (x + w) - x as a single card scrolls.
                let size = if let [shape] = shapes.as_slice() {
                    shape.bounds
                } else {
                    bounds
                };
                let (w, h) = capture_size(size, width, height, margin);
                let output = bytes(w, h);
                let scratch = if material.hides_page() {
                    output + 4
                } else {
                    let (levels, _) = backdrop_region::schedule(material.blur_radius);
                    let mips = backdrop_region::mip_levels(w, h, levels);
                    2 * output + mips.map(|(w, h)| bytes(w, h)).sum::<u64>()
                };
                Ok((read, scratch, output))
            }
            _ => Ok((None, 0, 0)),
        }
    }

    fn validate(&self) -> Result<(), String> {
        let (clip, alpha) = match self {
            Self::Clip(clip) => (Some(clip), 1.0),
            Self::Mask(_) => (None, 1.0),
            Self::Blur(radius) => {
                if !radius.is_finite() || !(0.0..=256.0).contains(radius) {
                    return Err("VIEW_COMPOSITE: blur outside 0..256 device pixels".into());
                }
                (None, 1.0)
            }
            Self::Opacity(alpha) => (None, *alpha),
            Self::Backdrop {
                clip,
                blur,
                opacity,
                ..
            } => {
                if !blur.is_finite() || !(0.0..=256.0).contains(blur) {
                    return Err("VIEW_COMPOSITE: blur outside 0..256 device pixels".into());
                }
                (Some(clip), *opacity)
            }
            Self::LiquidGlass {
                shapes,
                merge_k,
                material,
                opacity,
                ..
            } => {
                if shapes.is_empty() || shapes.len() > crate::scene::glass::MAX_GLASS_SHAPES {
                    return Err("VIEW_COMPOSITE: invalid glass shape count".into());
                }
                for shape in shapes {
                    shape.validate()?;
                }
                if !merge_k.is_finite() || !(0.0..=64.0 * material.pixel_scale).contains(merge_k) {
                    return Err("VIEW_COMPOSITE: glass merge_k outside 0..64 logical pixels".into());
                }
                material.validate()?;
                (None, *opacity)
            }
        };
        if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
            return Err("VIEW_COMPOSITE: invalid opacity".into());
        }
        if let Some(clip) = clip {
            let valid = clip.bounds.iter().all(|n| n.is_finite() && n.abs() <= 1e12)
                && clip.bounds[2..].iter().all(|n| *n >= 0.0)
                && clip.radius.is_finite()
                && (0.0..=1e12).contains(&clip.radius)
                && clip.radii.is_none_or(|radii| {
                    radii
                        .iter()
                        .flatten()
                        .all(|n| n.is_finite() && (0.0..=1e12).contains(n))
                });
            if !valid {
                return Err("VIEW_COMPOSITE: invalid clip".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum Step {
    Draw(Range<usize>),
    Push(Layer),
    Pop,
}

/// A device-pixel box `[x0, y0, x1, y1]` within the frame.
pub type Extent = [u16; 4];

/// Preflighted program. Draw spans refer to the caller's immutable display list.
pub struct Plan {
    steps: Vec<Step>,
    /// Each push's surface box, in push order: all its group can paint, and every backdrop
    /// region read from it.
    extents: Vec<Extent>,
    width: u16,
    height: u16,
    working_bytes: u64,
    inline: Vec<bool>,
    flattened: Flattened,
}

/// Original push ordinals removed and glass paint indices drawn solid instead.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(crate) struct Flattened {
    removed: Vec<usize>,
    pub(crate) solid: Vec<usize>,
}

impl Flattened {
    pub(crate) fn len(&self) -> usize {
        self.removed.len() + self.solid.len()
    }
}

pub(crate) fn fits_frames(width: u16, height: u16, count: u64) -> bool {
    u64::from(width) * u64::from(height) * 4 * count
        <= crate::protocol::limits::COMPOSITE_BYTES as u64
}

pub(super) const OVER_BUDGET: &str = "VIEW_COMPOSITE: working surfaces exceed limit";

#[cfg(test)]
thread_local! {
    pub(crate) static PLANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Plan {
    /// Like [`Plan::new`], flattening groups that do not fit beside their ancestors.
    pub fn flattened(
        width: u16,
        height: u16,
        draw_count: usize,
        steps: Vec<Step>,
    ) -> Result<(Self, usize), String> {
        let extents = vec![[0, 0, width, height]; pushes(&steps)];
        Self::flattened_within(width, height, draw_count, steps, extents)
    }

    /// [`Plan::flattened`] with each push's content box.
    pub fn flattened_within(
        width: u16,
        height: u16,
        draw_count: usize,
        steps: Vec<Step>,
        extents: Vec<Extent>,
    ) -> Result<(Self, usize), String> {
        Self::for_backend(width, height, draw_count, steps, extents, false)
    }

    pub(crate) fn for_backend(
        width: u16,
        height: u16,
        draw_count: usize,
        steps: Vec<Step>,
        extents: Vec<Extent>,
        cpu: bool,
    ) -> Result<(Self, usize), String> {
        #[cfg(test)]
        PLANS.with(|plans| plans.set(plans.get() + 1));
        let mut plan = Self::checked(width, height, draw_count, steps, extents)?;
        plan.fit_to(
            budget(
                bytes(width, height),
                crate::protocol::limits::COMPOSITE_FRAMES,
            ),
            cpu,
        );
        let count = plan.flattened.len();
        Ok((plan, count))
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    pub fn extents(&self) -> &[Extent] {
        &self.extents
    }
    pub fn dimensions(&self) -> (u16, u16) {
        (self.width, self.height)
    }
    pub fn new(
        width: u16,
        height: u16,
        draw_count: usize,
        steps: Vec<Step>,
    ) -> Result<Self, String> {
        let extents = vec![[0, 0, width, height]; pushes(&steps)];
        Self::bounded(width, height, draw_count, steps, extents)
    }

    /// [`Plan::new`] with each push's content box, which backdrop regions then widen.
    pub fn bounded(
        width: u16,
        height: u16,
        draw_count: usize,
        steps: Vec<Step>,
        extents: Vec<Extent>,
    ) -> Result<Self, String> {
        let (plan, count) = Self::flattened_within(width, height, draw_count, steps, extents)?;
        if count != 0 {
            return Err(OVER_BUDGET.into());
        }
        Ok(plan)
    }

    fn checked(
        width: u16,
        height: u16,
        draw_count: usize,
        steps: Vec<Step>,
        mut extents: Vec<Extent>,
    ) -> Result<Self, String> {
        crate::viewport::dimensions("VIEW_COMPOSITE", width.into(), height.into())?;
        if steps.len() > 4096 {
            return Err("VIEW_COMPOSITE: program limit exceeded".into());
        }
        if extents.len() != pushes(&steps) {
            return Err("VIEW_COMPOSITE: extent count".into());
        }
        for extent in &mut extents {
            *extent = within_frame(*extent, width, height);
        }
        let mut depth = 0;
        let mut drawn = 0;
        for step in &steps {
            match step {
                Step::Draw(range)
                    if range.start < drawn || range.start > range.end || range.end > draw_count =>
                {
                    return Err("VIEW_COMPOSITE: invalid draw span".into());
                }
                Step::Draw(range) => drawn = range.end,
                Step::Push(layer) => {
                    layer.validate()?;
                    depth += 1;
                }
                Step::Pop if depth == 0 => return Err("VIEW_COMPOSITE: unmatched pop".into()),
                Step::Pop => depth -= 1,
            }
        }
        if depth != 0 {
            return Err("VIEW_COMPOSITE: unclosed layer".into());
        }
        Ok(Self {
            steps,
            extents,
            width,
            height,
            working_bytes: 0,
            inline: Vec::new(),
            flattened: Default::default(),
        })
    }

    pub fn working_bytes(&self) -> u64 {
        self.working_bytes
    }

    pub(crate) fn flattened_layers(&self) -> &Flattened {
        &self.flattened
    }

    /// Fit to a tighter budget. The root and solid fills always remain.
    pub fn within(mut self, bytes: u64) -> (Self, usize) {
        let before = self.flattened.len();
        if self.working_bytes > bytes {
            self.fit_to(bytes, false);
        }
        let removed = self.flattened.len() - before;
        (self, removed)
    }

    fn fit_to(&mut self, limit: u64, cpu: bool) {
        loop {
            let mut extents = self.extents.clone();
            self.inline = self.backdrops_in_place();
            match self.measure(&mut extents, limit, cpu) {
                Ok(peak) => {
                    self.extents = extents;
                    self.working_bytes = peak;
                    break;
                }
                Err(push) => self.flatten(push),
            }
        }
    }

    /// Return the first push that cannot fit. Widen all sources before charging them:
    /// a later capture can enlarge a surface already live at an earlier peak.
    fn measure(&self, extents: &mut [Extent], limit: u64, cpu: bool) -> Result<u64, usize> {
        let inline = &self.inline;
        let mut open: Vec<Option<(&Layer, usize)>> = Vec::new();
        let mut filters = Vec::with_capacity(extents.len());
        for (index, step) in self.steps.iter().enumerate() {
            match step {
                Step::Push(layer) => {
                    let (region, scratch, placed) = layer
                        .capture(self.width, self.height, cpu)
                        .map_err(|_| index)?;
                    if let Some(region) = region {
                        let read = [
                            region.x,
                            region.y,
                            region.x + region.width,
                            region.y + region.height,
                        ];
                        for (layer, at) in open.iter().rev().flatten() {
                            extents[*at] = union(extents[*at], read);
                            if layer.is_root() {
                                break;
                            }
                        }
                    }
                    open.push(
                        (!inline[index] && !matches!(layer, Layer::Clip(_)))
                            .then_some((layer, filters.len())),
                    );
                    filters.push((scratch, placed));
                }
                Step::Pop => {
                    open.pop();
                }
                _ => {}
            }
        }
        let frame = bytes(self.width, self.height);
        let mut live = frame;
        let mut peak = frame;
        // Each stack entry holds the surface bytes and whether it starts a backdrop root.
        let mut surfaces = vec![(frame, true)];
        let mut owned = Vec::new();
        let mut ordinal = 0;
        for (index, step) in self.steps.iter().enumerate() {
            match step {
                Step::Push(layer) => {
                    let [x, y, right, bottom] = extents[ordinal];
                    let (mut scratch, placed) = filters[ordinal];
                    ordinal += 1;
                    let mut merge = 0;
                    if layer.is_backdrop_like() && !inline[index] {
                        // snapshot(top), then a pair of adjacent snapshots per merge.
                        let mut capture = 0;
                        for &(size, root) in surfaces.iter().rev() {
                            if root && capture == 0 {
                                break;
                            }
                            merge = merge.max(capture + size);
                            capture = size;
                            if root {
                                break;
                            }
                        }
                        // A filter's scratch can return before its image is placed on the owner.
                        peak = peak.max(live + capture + scratch);
                        scratch = capture + placed;
                    }
                    let owns = !inline[index] && !matches!(layer, Layer::Clip(_));
                    owned.push(owns);
                    peak = peak.max(live + merge);
                    if owns {
                        let size = if cpu {
                            frame
                        } else {
                            bytes(right - x, bottom - y)
                        };
                        live += size;
                        surfaces.push((size, layer.is_root()));
                        match layer {
                            Layer::Mask(_) if cpu => scratch += frame,
                            // The raster blurs a copy, using another pixel buffer for the passes.
                            // Smaller frames have room for both outside the budget.
                            Layer::Blur(_) if cpu => {
                                if self.width.max(self.height) > 4096 {
                                    scratch += 2 * frame;
                                }
                            }
                            Layer::Blur(radius) if *radius > 0.0 => {
                                let (w, h, _) =
                                    backdrop_region::blur_size(right - x, bottom - y, *radius);
                                scratch += 2 * bytes(w, h);
                            }
                            _ => {}
                        }
                    }
                    peak = peak.max(live + scratch);
                    if surfaces.len() > 32 || peak > limit.max(frame) {
                        return Err(index);
                    }
                }
                Step::Pop => {
                    if owned.pop().unwrap() {
                        live -= surfaces.pop().unwrap().0;
                    }
                }
                Step::Draw(_) => {}
            }
        }
        Ok(peak)
    }

    fn flatten(&mut self, push: usize) {
        if let Step::Push(Layer::LiquidGlass {
            material,
            opacity,
            paint,
            ..
        }) = &mut self.steps[push]
        {
            material.mode = GlassTier::Solid;
            material.fallback_fill[3] = 1.0;
            *opacity = 1.0;
            self.flattened.solid.push(*paint);
            return;
        }
        let ordinal = pushes(&self.steps[..push]);
        self.extents.remove(ordinal);
        let mut original = ordinal;
        for &removed in &self.flattened.removed {
            if removed > original {
                break;
            }
            original += 1;
        }
        let at = self.flattened.removed.partition_point(|&p| p < original);
        self.flattened.removed.insert(at, original);
        let mut depth = 0;
        for pop in push + 1..self.steps.len() {
            match self.steps[pop] {
                Step::Push(_) => depth += 1,
                Step::Pop if depth == 0 => {
                    self.steps.remove(pop);
                    self.steps.remove(push);
                    return;
                }
                Step::Pop => depth -= 1,
                _ => {}
            }
        }
    }

    pub fn render<B: Backend>(&self, backend: &mut B) -> Result<B::Surface, String> {
        let frame = [0, 0, self.width, self.height];
        let size = (self.width, self.height);
        let mut extents = self.extents.iter();
        let mut stack = vec![Level {
            layer: None,
            surface: backend.root(frame)?,
            extent: frame,
            clips: Vec::new(),
        }];
        let mut opened: Vec<Opened> = Vec::new();
        for (index, step) in self.steps.iter().enumerate() {
            match step {
                Step::Draw(range) => {
                    let level = stack.last_mut().unwrap();
                    backend.draw(
                        &mut level.surface,
                        level.extent,
                        range.clone(),
                        &level.clips,
                    )?
                }
                Step::Push(Layer::Clip(clip)) => {
                    extents.next();
                    stack.last_mut().unwrap().clips.push(*clip);
                    opened.push(Opened::Clip);
                }
                Step::Push(layer) if B::INLINE_BACKDROPS && self.inline[index] => {
                    extents.next();
                    let live = stack.last_mut().unwrap();
                    backend.backdrop_into(
                        &mut live.surface,
                        live.extent,
                        layer,
                        size,
                        &live.clips,
                    )?;
                    opened.push(Opened::InPlace);
                }
                Step::Push(layer) => {
                    let pushed = *extents.next().unwrap();
                    let extent = if B::BOUNDED { pushed } else { frame };
                    let reused = if layer.is_backdrop_like() {
                        backend.reuse(layer, size, extent)?
                    } else {
                        None
                    };
                    let surface = if let Some(surface) = reused {
                        surface
                    } else if layer.is_backdrop_like() {
                        let nearest = stack
                            .iter()
                            .rposition(|level| level.layer.as_ref().is_some_and(Layer::is_root))
                            .unwrap_or(0);
                        if nearest + 1 >= stack.len() {
                            // Nothing to merge: the backdrop is read straight from the live surface.
                            let live = stack.last().unwrap();
                            backend.filter(&live.surface, live.extent, layer, size, extent)?
                        } else {
                            let top = stack.last().unwrap();
                            let mut capture = (backend.snapshot(&top.surface)?, top.extent);
                            // Merge unfinished groups from inner to outer. Each is composited
                            // once; never replay the display prefix.
                            for index in (nearest..stack.len() - 1).rev() {
                                let parent = &stack[index];
                                let mut merged = backend.snapshot(&parent.surface)?;
                                backend.composite(
                                    &mut merged,
                                    parent.extent,
                                    &capture.0,
                                    capture.1,
                                    stack[index + 1].layer.as_ref().unwrap(),
                                    &parent.clips,
                                )?;
                                capture = (merged, parent.extent);
                            }
                            backend.filter(&capture.0, capture.1, layer, size, extent)?
                        }
                    } else {
                        backend.blank(extent)?
                    };
                    stack.push(Level {
                        layer: Some(layer.clone()),
                        surface,
                        extent,
                        clips: Vec::new(),
                    });
                    opened.push(Opened::Surface);
                }
                Step::Pop => {
                    match opened.pop().unwrap() {
                        Opened::Clip => {
                            stack.last_mut().unwrap().clips.pop();
                            continue;
                        }
                        Opened::InPlace => continue,
                        Opened::Surface => {}
                    }
                    let level = stack.pop().unwrap();
                    let parent = stack.last_mut().unwrap();
                    backend.composite(
                        &mut parent.surface,
                        parent.extent,
                        &level.surface,
                        level.extent,
                        level.layer.as_ref().unwrap(),
                        &parent.clips,
                    )?;
                }
            }
        }
        Ok(stack.pop().unwrap().surface)
    }
}

/// What an open push made.
enum Opened {
    Surface,
    /// A clip on the surface it sits in.
    Clip,
    /// A backdrop drawn into the surface it sits in, its content after it.
    InPlace,
}

/// One surface of the composition stack and the clips open on it.
struct Level<S> {
    layer: Option<Layer>,
    surface: S,
    extent: Extent,
    /// Clip groups opened since this surface: they cut what is drawn or composited into it.
    clips: Vec<ClipSnapshot>,
}

impl Plan {
    /// Per step: a backdrop group at full opacity with no backdrop inside it. Its filtered image
    /// and content can draw straight into the surface it sits in.
    fn backdrops_in_place(&self) -> Vec<bool> {
        let mut result = vec![false; self.steps.len()];
        let mut open = Vec::new();
        let mut root = true;
        for (index, step) in self.steps.iter().enumerate() {
            let layer = match step {
                Step::Draw(_) => continue,
                Step::Pop => {
                    root = open.pop().unwrap();
                    continue;
                }
                Step::Push(layer) => layer,
            };
            open.push(root);
            if matches!(layer, Layer::Clip(_)) {
                continue;
            }
            if let Layer::LiquidGlass { paint, .. } = layer
                && self.flattened.solid.contains(paint)
            {
                result[index] = true;
                continue;
            }
            let parent = root;
            root = layer.is_root();
            if !parent
                || !matches!(layer, Layer::Backdrop { opacity, .. } | Layer::LiquidGlass { opacity, .. } if *opacity == 1.0)
            {
                continue;
            }
            let mut depth = 0;
            for inner in &self.steps[index + 1..] {
                match inner {
                    Step::Push(layer) if layer.is_backdrop_like() => break,
                    Step::Push(_) => depth += 1,
                    Step::Pop if depth == 0 => {
                        result[index] = true;
                        break;
                    }
                    Step::Pop => depth -= 1,
                    Step::Draw(_) => {}
                }
            }
        }
        result
    }
}

fn pushes(steps: &[Step]) -> usize {
    steps
        .iter()
        .filter(|step| matches!(step, Step::Push(_)))
        .count()
}

/// `extent` clamped to the frame, at least one pixel: a group that paints nothing still has
/// a surface.
fn within_frame([x0, y0, x1, y1]: Extent, width: u16, height: u16) -> Extent {
    let (x1, y1) = (x1.clamp(1, width.max(1)), y1.clamp(1, height.max(1)));
    [x0.min(x1 - 1), y0.min(y1 - 1), x1, y1]
}

fn union(a: Extent, b: Extent) -> Extent {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Surfaces cover an [`Extent`] of the frame. A backend that is not `BOUNDED` gets the whole
/// frame for every surface.
pub trait Backend {
    type Surface;
    const BOUNDED: bool = false;
    fn blank(&mut self, extent: Extent) -> Result<Self::Surface, String>;
    /// The frame's own surface, under every group; like [`Self::blank`] unless the backend
    /// keeps one between frames.
    fn root(&mut self, extent: Extent) -> Result<Self::Surface, String> {
        self.blank(extent)
    }
    /// Draws `span` into `target`, cut by `clips` (device pixels, outermost first).
    fn draw(
        &mut self,
        target: &mut Self::Surface,
        extent: Extent,
        span: Range<usize>,
        clips: &[ClipSnapshot],
    ) -> Result<(), String>;
    /// Must remain unchanged by subsequent writes to the original surface.
    fn snapshot(&mut self, source: &Self::Surface) -> Result<Self::Surface, String>;
    fn composite(
        &mut self,
        target: &mut Self::Surface,
        target_extent: Extent,
        source: &Self::Surface,
        source_extent: Extent,
        layer: &Layer,
        clips: &[ClipSnapshot],
    ) -> Result<(), String>;
    /// Initializes the owner's surface with its filtered, border-box-clipped backdrop. Reads
    /// only the backdrop's region of `source`, before anything else writes to it.
    fn filter(
        &mut self,
        source: &Self::Surface,
        source_extent: Extent,
        layer: &Layer,
        frame: (u16, u16),
        extent: Extent,
    ) -> Result<Self::Surface, String>;
    /// Whether [`Self::backdrop_into`] draws opaque-group backdrops straight into their parent.
    const INLINE_BACKDROPS: bool = false;
    /// Draws backdrop `layer`'s filtered image into `target`, read from `target` itself first,
    /// for a group that needs no surface of its own.
    fn backdrop_into(
        &mut self,
        _target: &mut Self::Surface,
        _target_extent: Extent,
        _layer: &Layer,
        _frame: (u16, u16),
        _clips: &[ClipSnapshot],
    ) -> Result<(), String> {
        Err("VIEW_COMPOSITE: backdrops need a surface on this backend".into())
    }
    /// The owner's surface for backdrop `layer` from an earlier frame's filtering, when nothing
    /// beneath it changed: no capture is needed.
    fn reuse(
        &mut self,
        _layer: &Layer,
        _frame: (u16, u16),
        _extent: Extent,
    ) -> Result<Option<Self::Surface>, String> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_displays_charge_the_card_and_its_two_blur_textures() {
        for (w, h) in [(5120, 2880), (6016, 3384), (7680, 4320)] {
            let steps = vec![Step::Push(Layer::Blur(2.0)), Step::Draw(0..1), Step::Pop];
            let extents = vec![[8, 16, 264, 176]];
            let plan = Plan::bounded(w, h, 1, steps.clone(), extents.clone()).unwrap();
            let (plan, lost) = plan.within(plan_budget(w, h));
            assert_eq!(lost, 0);
            assert_eq!(plan.working_bytes(), bytes(w, h) + 3 * bytes(256, 160));
            let (cpu, lost) = Plan::for_backend(w, h, 1, steps, extents, true).unwrap();
            assert_eq!(lost, usize::from(w != 5120));
            assert_eq!(
                cpu.working_bytes(),
                bytes(w, h) * if lost == 0 { 4 } else { 1 }
            );
        }
    }

    #[test]
    fn a_cpu_page_of_ordinary_size_keeps_a_blur_inside_three_groups() {
        let (w, h) = (2880, 1800);
        let mut steps = vec![Step::Push(Layer::Opacity(0.5)); 3];
        steps.extend([Step::Push(Layer::Blur(2.0)), Step::Draw(0..1)]);
        steps.extend(vec![Step::Pop; 4]);
        let (_, lost) = Plan::for_backend(w, h, 1, steps, vec![[0, 0, w, h]; 4], true).unwrap();
        assert_eq!(lost, 0);
    }

    #[test]
    fn large_displays_charge_widened_sources_and_in_place_filters() {
        let clip = ClipSnapshot {
            bounds: [32.5, 64.0, 255.5, 160.0],
            radius: 0.0,
            radii: None,
            transform: None,
        };
        let filter = Layer::Backdrop {
            clip,
            blur: 4.0,
            saturation: Saturation::new(0.5).unwrap(),
            opacity: 1.0,
            paint: 0,
        };
        let (w, h) = (7680, 4320);
        let steps = vec![
            Step::Push(Layer::Opacity(0.5)),
            Step::Push(filter),
            Step::Pop,
            Step::Pop,
        ];
        let plan = Plan::bounded(w, h, 0, steps, vec![[64, 64, 96, 96], [0, 0, w, h]]).unwrap();
        assert_eq!(plan.extents()[0], [32, 64, 288, 224]);
        assert_eq!(
            plan.working_bytes(),
            bytes(w, h) + bytes(256, 160) + 3 * bytes(129, 81)
        );
        assert_eq!(plan.within(plan_budget(w, h)).1, 0);
    }

    #[test]
    fn scrolling_into_an_8k_frame_keeps_the_same_capture_budget() {
        use crate::scene::glass::{GlassShape, ResolvedGlassMaterial};
        let (w, h) = (7680, 4320);
        for side in [256.0, 640.0] {
            for x in [-800.0, -600.5, -310.0, -0.25, 128.0] {
                let shape = GlassShape::new([x, 100.0, side, side], 16.0);
                for layer in [
                    Layer::LiquidGlass {
                        shapes: vec![shape],
                        merge_k: 0.0,
                        material: ResolvedGlassMaterial::shipped("regular", false),
                        opacity: 1.0,
                        paint: 0,
                    },
                    Layer::Backdrop {
                        clip: shape.to_clip(),
                        blur: 1.0,
                        saturation: Saturation::new(0.5).unwrap(),
                        opacity: 1.0,
                        paint: 0,
                    },
                ] {
                    let plan = Plan::new(w, h, 0, vec![Step::Push(layer), Step::Pop]).unwrap();
                    let (_, lost) = plan.within(plan_budget(w, h));
                    assert_eq!(lost, usize::from(side == 640.0), "side {side} at {x}");
                }
            }
        }
    }

    #[test]
    fn large_displays_track_which_group_was_flattened_even_on_retry() {
        let steps = vec![
            Step::Push(Layer::Opacity(0.5)),
            Step::Draw(0..1),
            Step::Pop,
            Step::Push(Layer::Opacity(0.5)),
            Step::Draw(1..2),
            Step::Pop,
        ];
        let frame = [0, 0, 7680, 4320];
        let card = [0, 0, 256, 160];
        let fit = |extents| {
            Plan::bounded(7680, 4320, 2, steps.clone(), extents)
                .unwrap()
                .within(plan_budget(7680, 4320))
                .0
        };
        let a = fit(vec![frame, card]);
        let b = fit(vec![card, frame]);
        assert_ne!(a.flattened_layers(), b.flattened_layers());
        let (retry, removed) = a.within(bytes(7680, 4320));
        assert_eq!(removed, 1);
        assert_ne!(b.flattened_layers(), retry.flattened_layers());
        assert_eq!(retry.flattened_layers().removed, [0, 1]);
    }

    #[test]
    fn large_displays_flatten_effects_before_losing_the_root() {
        let max = crate::viewport::MAX_SIDE;
        let steps = vec![Step::Push(Layer::Blur(2.0)), Step::Draw(0..1), Step::Pop];
        for (w, h) in [(7680, 4320), (max, max)] {
            let (plan, flattened) = Plan::flattened(w, h, 1, steps.clone()).unwrap();
            assert_eq!(flattened, 1);
            assert_eq!(plan.working_bytes(), u64::from(w) * u64::from(h) * 4);
            assert!(matches!(plan.steps(), [Step::Draw(_)]));
        }
        assert!(fits_frames(7680, 4320, 2));
        assert!(!fits_frames(max, max, 2));
    }

    #[test]
    fn preflight_rejects_unbalanced_invalid_and_oversized_programs() {
        for steps in [
            vec![Step::Pop],
            vec![Step::Push(Layer::Opacity(0.5))],
            vec![Step::Draw(0..2)],
            vec![Step::Draw(Range { start: 1, end: 0 })],
            vec![Step::Push(Layer::Opacity(f32::NAN)), Step::Pop],
        ] {
            assert!(Plan::new(96, 96, 1, steps).is_err());
        }
        assert!(Plan::new(crate::viewport::MAX_SIDE + 1, 2048, 0, vec![]).is_err());
        let nested = |depth| {
            let mut steps = vec![Step::Push(Layer::Opacity(0.5)); depth];
            steps.push(Step::Draw(0..1));
            steps.extend(vec![Step::Pop; depth]);
            steps
        };
        // The working budget scales with the frame: a 2x tablet nests as deep as a phone does.
        assert!(Plan::new(393 * 2, 852 * 2, 1, nested(4)).is_ok());
        assert!(Plan::new(1640, 2360, 1, nested(4)).is_ok());
        assert!(Plan::new(2732, 2048, 1, nested(4)).is_ok());
        assert!(Plan::new(1640, 2360, 1, nested(6)).is_err());
        // Over the budget, the deepest groups flatten instead of failing the frame.
        let (plan, flattened) = Plan::flattened(1640, 2360, 1, nested(8)).unwrap();
        assert!(flattened >= 1);
        assert!(
            plan.steps()
                .iter()
                .filter(|s| matches!(s, Step::Push(_)))
                .count()
                < 8
        );
        // Beside frames still held, a Retina desktop plan flattens to the room left, never fails.
        let frame = 2092 * 1576 * 4;
        let (plan, _) = Plan::flattened(2092, 1576, 1, nested(8)).unwrap();
        let (fitted, flattened) = plan.within(3 * frame);
        assert!(flattened >= 1);
        assert!(fitted.working_bytes() <= 3 * frame);
        let (bare, _) = fitted.within(0);
        assert!(!bare.steps().iter().any(|s| matches!(s, Step::Push(_))));
        let steps: Vec<_> = (0..20).map(|index| Step::Draw(index..index + 1)).collect();
        assert!(
            Plan::new(1024, 1024, 20, steps).is_ok(),
            "sequential spans reuse working storage"
        );
        assert!(
            Plan::new(96, 96, 1, vec![Step::Draw(0..1), Step::Draw(0..1)]).is_err(),
            "draw prefixes cannot be replayed"
        );
    }
}
