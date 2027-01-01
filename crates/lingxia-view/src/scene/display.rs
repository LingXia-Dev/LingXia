//! Immutable display lists shared by every renderer.
use crate::scene::node::*;
use crate::scene::paint::*;
use crate::scene::retained::*;
use crate::text::editing::*;
use crate::text::lines::{line_gap, within_line};
use kurbo::Affine;
use std::{collections::HashMap, ops::Range, sync::Arc};

/// Immutable layout output shared by CPU reference rendering and GPU scene encoding.
#[derive(Clone)]
pub struct DisplayList {
    /// Paint spans whose commands change from one animation frame to the next.
    pub(crate) animated: Vec<AnimatedSpan>,
    pub(crate) images: HashMap<String, crate::scene::image::Bitmap>,
    pub(crate) commands: Vec<Paint>,
    /// Nested glass drawn as an ink wash: rectangle paint, outer node, inner node.
    pub(crate) washes: Vec<(usize, usize, usize)>,
    /// An input's paint range; `None` when it is fully transparent and drew nothing.
    pub(crate) input_paints: Vec<(usize, Option<Range<usize>>)>,
    /// Where each selectable text's paints start, for the selection highlight.
    pub(crate) selectable_paints: Vec<(usize, usize)>,
    /// Image, web-picture and video paints of fully transparent nodes: not drawn, kept live.
    pub(crate) unseen_media: Vec<Paint>,
    pub(crate) caret_paint: Option<usize>,
    /// Shared with the presented frame; copied only if changed while shared.
    pub nodes: Arc<Vec<NodeSnapshot>>,
    pub width: u16,
    pub height: u16,
    pub scale: f32,
    /// The size and scale the page was laid out at, while it rasterizes at another; see
    /// [`DisplayList::raster_at`].
    pub(crate) device_raster: Option<(u16, u16, f32)>,
    /// A capture: every `<webview>` draws its picture instead of a hole to the native view.
    pub(crate) web_pictures: bool,
    /// Which web views were ready, by [`crate::scene::webview::epoch`]: the paints name a web
    /// view, not whether its hole is cut. `None` without one.
    pub(crate) web_epoch: Option<u64>,
    /// A window overlay: no frame fill, and the surface composites with alpha.
    pub(crate) see_through: bool,
    /// The page's frame under an overlay, for its glass alone.
    #[cfg(feature = "gpu")]
    pub(crate) underlay: Option<crate::renderer::gpu::underlay::Underlay>,
    /// The frame fill under the page: its palette's canvas, so nothing it leaves bare is lighter.
    pub(crate) canvas: [u8; 4],
    pub(crate) retained: Arc<RetainedLayout>,
    /// Optional live pointer/touch specular light position in device pixels for Liquid Glass.
    pub(crate) glass_light_pos: Option<[f32; 2]>,
    pub(crate) glass_press_glow: Option<[f32; 4]>,
    /// Anchored popovers this composition placed on another side than authored, by identity.
    pub(crate) flipped: HashMap<String, crate::scene::anchor::LogicalSide>,
    /// Anchored popovers whose content wants more height than their side has: the height each
    /// is capped to, by identity.
    pub(crate) popover_caps: HashMap<String, f32>,
    /// Capped popovers left less than `MIN_ROOM`: identity, the anchor's scroll, and the rect
    /// (anchor plus room) the page reveals to give them that room.
    pub(crate) popover_short: Vec<(String, Option<String>, [f32; 4])>,
    /// Each node's bounds and visible bounds at rest, then what of it its keyframes can bring
    /// into view; see [`DisplayList::at_rest`].
    pub(crate) rest: Option<Box<[[[f32; 4]; 3]]>>,
}

/// An outermost animated subtree's commands, holding this frame's sampled values. A span
/// opens from its parent's layer stack and closes back to it (pushes and pops balance), and
/// the command after it re-sets the parent's absolute transform. Commands outside spans
/// are identical across frames of one retained layout, offsets, images and caret.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimatedSpan {
    pub identity: String,
    pub commands: Range<usize>,
}

#[cfg(feature = "gpu")]
pub(crate) struct SceneKey {
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) scale: f32,
    pub(crate) commands: Vec<Paint>,
    pub(crate) images: HashMap<String, crate::scene::image::Bitmap>,
}

#[cfg(feature = "gpu")]
impl SceneKey {
    pub(crate) fn capture(display: &DisplayList) -> Option<Self> {
        Self::eligible(display, 256, 4096).then(|| Self {
            width: display.width,
            height: display.height,
            scale: display.scale,
            commands: display.commands.clone(),
            images: display.images.clone(),
        })
    }

    /// Whether a frame is small enough to keep its commands as a cache key.
    pub(crate) fn eligible(display: &DisplayList, max_commands: usize, max_glyphs: usize) -> bool {
        let glyphs: usize = display
            .commands
            .iter()
            .map(|paint| match paint {
                Paint::Text { glyphs, .. } => glyphs.len(),
                _ => 0,
            })
            .sum();
        let image_bytes: usize = display
            .images
            .values()
            .map(crate::scene::image::Bitmap::byte_len)
            .sum();
        !(display.commands.len() > max_commands
            || glyphs > max_glyphs
            || display.images.len() > 16
            || image_bytes > 8 * 1024 * 1024
            || u32::from(display.width) * u32::from(display.height) > 4 * 1024 * 1024
            || display
                .commands
                .iter()
                .any(|paint| matches!(paint, Paint::Text { size, .. } if *size > 256.0)))
    }

    pub(crate) fn matches(&self, display: &DisplayList) -> bool {
        self.width == display.width
            && self.height == display.height
            && self.scale == display.scale
            && self.commands == display.commands
            && self.images.len() == display.images.len()
            && self.images.iter().all(|(src, image)| {
                display
                    .images
                    .get(src)
                    .is_some_and(|other| Arc::ptr_eq(image.pixels(), other.pixels()))
            })
    }
}

/// A host bar the page draws under its top layer while it is raised over the bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromeEdge {
    Top,
    Bottom,
    /// A tab bar floating under the top bars, touching neither edge.
    Floating,
}

impl ChromeEdge {
    pub const ALL: [Self; 3] = [Self::Top, Self::Bottom, Self::Floating];

    /// Image sources no page can name: a page's `src` may not hold NUL.
    pub(crate) fn source(self) -> &'static str {
        match self {
            Self::Top => "\0chrome:top",
            Self::Bottom => "\0chrome:bottom",
            Self::Floating => "\0chrome:floating",
        }
    }

    pub(crate) fn of_source(src: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|edge| edge.source() == src)
    }

    /// An empty image paint that [`DisplayList::attach_chrome`] sizes and binds.
    pub(crate) fn slot(self) -> Paint {
        Paint::Image {
            src: self.source().to_owned(),
            bounds: [0.0; 4],
            radius: 0.0,
            fit: crate::scene::image::Fit::Fill,
            position: [0.0; 2],
        }
    }
}

impl DisplayList {
    /// Whether any glass in this frame shows what lies beneath it.
    #[cfg(feature = "gpu")]
    pub(crate) fn has_see_through_glass(&self) -> bool {
        self.commands.iter().any(|paint| {
            matches!(
                paint,
                Paint::Backdrop { glass: Some(material), .. }
                    if material.mode != crate::scene::glass::GlassTier::Solid
            )
        })
    }

    /// Where the pointer lights the glass, in device pixels.
    pub fn set_glass_light_pos(&mut self, pos: Option<[f32; 2]>) {
        self.glass_light_pos = pos;
    }

    /// The glow of a press on glass, `(x, y, radius, intensity)` in device pixels.
    pub fn set_glass_press_glow(&mut self, glow: Option<[f32; 4]>) {
        self.glass_press_glow = glow;
    }

    /// Node `index`'s bounds and visible bounds where layout puts it, animations aside: what
    /// list windows and the on-screen test go by.
    pub(crate) fn at_rest(&self, index: usize) -> [[f32; 4]; 2] {
        let node = &self.nodes[index];
        self.rest.as_ref().and_then(|rest| rest.get(index)).map_or(
            [node.bounds, node.visible_bounds],
            |[bounds, visible, _]| [*bounds, *visible],
        )
    }

    /// What of node `index` its keyframes can bring into view, from its rest box: the test for
    /// whether they run.
    pub(crate) fn reachable(&self, index: usize) -> [f32; 4] {
        self.rest
            .as_ref()
            .and_then(|rest| rest.get(index))
            .map_or(self.nodes[index].visible_bounds, |[_, _, reached]| *reached)
    }

    /// Rasterizes at `scale` pixels per point instead of the device's: a host that shows a
    /// simulated device at another size draws it sharp for the screen it is on. The paints stay
    /// as laid out on the device's pixel grid; only the target and its scale change.
    pub fn raster_at(&mut self, scale: f32) {
        if let Some(device) = self.device_raster.take() {
            (self.width, self.height, self.scale) = device;
        }
        if !(scale.is_finite() && scale > 0.0) || scale == self.scale {
            return;
        }
        let fit = |extent: u16| {
            (f32::from(extent) / self.scale * scale)
                .round()
                .clamp(1.0, f32::from(u16::MAX)) as u16
        };
        self.device_raster = Some((self.width, self.height, self.scale));
        (self.width, self.height) = (fit(self.width), fit(self.height));
        self.scale = scale;
    }

    /// The device's size and scale when the list rasterizes at another, see [`Self::raster_at`].
    pub fn device_raster(&self) -> Option<(u16, u16, f32)> {
        self.device_raster
    }

    /// Exchanges the raster with the device's; twice restores it.
    pub(crate) fn swap_raster(&mut self) {
        if let Some(other) = self.device_raster.as_mut() {
            let current = (self.width, self.height, self.scale);
            (self.width, self.height, self.scale) = *other;
            *other = current;
        }
    }

    /// The host lifts the page over its chrome: a shown modal dialog, or its exit ghost. A
    /// popover, a non-modal dialog included, stays under the chrome.
    pub fn top_layer_open(&self) -> bool {
        self.nodes
            .iter()
            .any(|node| node.modal && node.visible_bounds[2] > 0.0 && node.visible_bounds[3] > 0.0)
    }

    /// Draw the host's bar snapshots in their slots under the top layer; `rect` is in surface
    /// pixels. Whether any slot exists, i.e. whether this frame draws them.
    pub(crate) fn attach_chrome(
        &mut self,
        snapshots: &[(ChromeEdge, &crate::scene::image::Bitmap, [f32; 4])],
    ) -> bool {
        let mut slotted = false;
        for paint in &mut self.commands {
            let Paint::Image { src, bounds, .. } = paint else {
                continue;
            };
            let Some(edge) = ChromeEdge::of_source(src) else {
                continue;
            };
            slotted = true;
            if let Some((_, bitmap, rect)) = snapshots.iter().find(|(e, ..)| *e == edge) {
                *bounds = rect.map(|v| v / self.scale);
                self.images.insert(src.clone(), (*bitmap).clone());
            }
        }
        slotted
    }

    pub fn animated_spans(&self) -> &[AnimatedSpan] {
        &self.animated
    }

    #[cfg(test)]
    pub(crate) fn animate_for_test(self, index: usize, visual: crate::animation::Visual) -> Self {
        let offsets = self
            .nodes
            .iter()
            .filter_map(|node| node.scroll.as_ref())
            .map(|scroll| (scroll.id.clone(), scroll.offset))
            .collect();
        let visuals =
            std::collections::BTreeMap::from([(self.nodes[index].identity.clone(), visual)]);
        let mut display = self.retained.compose_animated(&offsets, &visuals).unwrap();
        display.bind_images(&self.images).unwrap();
        display
    }
    /// Draw `paints` over everything else as an animated span of their own, so the page's
    /// own commands keep their encoded scenes while the overlay changes every frame.
    pub(crate) fn push_overlay(&mut self, identity: &str, paints: Vec<crate::scene::paint::Paint>) {
        if paints.is_empty() {
            return;
        }
        let start = self.commands.len();
        self.commands.extend(paints);
        self.animated.push(AnimatedSpan {
            identity: identity.to_owned(),
            commands: start..self.commands.len(),
        });
    }

    /// A nested wash samples nothing. When its owner gave up glass it needs
    /// its own theme fill and hairline, just as on an all-solid page.
    pub(crate) fn solid_washes(&self, solid: &[usize]) -> Vec<(usize, [Paint; 2])> {
        if solid.is_empty() || self.washes.is_empty() {
            return Vec::new();
        }
        let lost = |owner| {
            solid.iter().any(|&i| {
                matches!(
                    &self.commands[i],
                    Paint::Backdrop { node, glass: Some(m), .. } if !m.chrome && *node == owner
                )
            })
        };
        let mut paints = Vec::new();
        for &(at, owner, child) in &self.washes {
            if !lost(owner) {
                continue;
            }
            let Paint::Rect {
                bounds,
                radius,
                corners,
                ..
            } = self.commands[at]
            else {
                continue;
            };
            let Some(material) = self.retained.glasses[child] else {
                continue;
            };
            let (color, Some(line)) = material.on_glass(false) else {
                continue;
            };
            let fill = Paint::Rect {
                color,
                bounds,
                radius,
                corners,
            };
            let border = Paint::Border {
                color: line,
                bounds,
                radius,
                corners,
                widths: [1.0 / self.scale; 4],
                style: crate::scene::border::LineStyle::Solid,
            };
            paints.push((at, [fill, border]));
        }
        paints
    }

    fn shift_washes(washes: &mut [(usize, usize, usize)], at: usize, delta: isize) {
        for (paint, ..) in washes {
            if *paint >= at {
                *paint = paint.checked_add_signed(delta).unwrap();
            }
        }
    }

    /// Keep the inserted decoration in its owner's animation span.
    pub(crate) fn insert_before_paint(&mut self, at: usize, paints: Vec<Paint>) {
        let len = paints.len();
        self.commands.splice(at..at, paints);
        Self::shift_washes(&mut self.washes, at, len as isize);
        for span in &mut self.animated {
            if span.commands.start > at {
                span.commands.start += len;
            }
            if span.commands.end > at {
                span.commands.end += len;
            }
        }
        for (_, range) in &mut self.input_paints {
            if let Some(range) = range {
                if range.start >= at {
                    range.start += len;
                    range.end += len;
                } else if range.end > at {
                    range.end += len;
                }
            }
        }
        for (_, start) in &mut self.selectable_paints {
            if *start >= at {
                *start += len;
            }
        }
        if let Some(caret) = &mut self.caret_paint
            && *caret >= at
        {
            *caret += len;
        }
    }

    /// Draw `paints` like [`Self::push_overlay`], but under a modal top layer the host lifts
    /// over its bars: just before their snapshots, so the dialog and its scrim cover them too.
    pub(crate) fn push_under_top_layer(
        &mut self,
        identity: &str,
        paints: Vec<crate::scene::paint::Paint>,
    ) {
        let slot = self.commands.iter().position(|paint| {
            matches!(paint, Paint::Image { src, .. } if ChromeEdge::of_source(src).is_some())
        });
        let Some(at) = slot.filter(|&at| {
            self.top_layer_open()
                && !self
                    .animated
                    .iter()
                    .any(|span| span.commands.start < at && at < span.commands.end)
        }) else {
            return self.push_overlay(identity, paints);
        };
        if paints.is_empty() {
            return;
        }
        let len = paints.len();
        self.commands.splice(at..at, paints);
        Self::shift_washes(&mut self.washes, at, len as isize);
        for span in &mut self.animated {
            if span.commands.start >= at {
                span.commands = span.commands.start + len..span.commands.end + len;
            }
        }
        let index = self
            .animated
            .iter()
            .position(|span| span.commands.start >= at + len)
            .unwrap_or(self.animated.len());
        self.animated.insert(
            index,
            AnimatedSpan {
                identity: identity.to_owned(),
                commands: at..at + len,
            },
        );
    }

    /// Press (`ring` 0) or focus-ring feedback drawn into the frame, for a host that cannot
    /// layer it over the page: `shapes` as [`crate::interaction::chrome::feedback_shape`] gives
    /// them, `argb` its colour. A ring lies inside the node, as the native hosts stroke it.
    pub fn push_feedback(
        &mut self,
        identity: &str,
        shapes: &[crate::interaction::chrome::RoundedRect],
        argb: u32,
        ring: f32,
    ) {
        let Some((own, masks)) = shapes.split_first() else {
            return;
        };
        let [a, r, g, b] = argb.to_be_bytes();
        let color = [r, g, b, a];
        let corners = |shape: &[f32; 12]| {
            [
                [shape[4], shape[5]],
                [shape[6], shape[7]],
                [shape[8], shape[9]],
                [shape[10], shape[11]],
            ]
        };
        let bounds = |shape: &[f32; 12]| [shape[0], shape[1], shape[2], shape[3]];
        let mut paints = vec![Paint::Transform(Affine::IDENTITY)];
        paints.extend(masks.iter().map(|mask| {
            Paint::Clip(ClipSnapshot {
                radii: Some(corners(mask)),
                bounds: bounds(mask),
                radius: 0.0,
                transform: None,
            })
        }));
        paints.push(if ring > 0.0 {
            Paint::Border {
                color,
                bounds: bounds(own),
                widths: [ring; 4],
                radius: 0.0,
                corners: Some(corners(own)),
                style: crate::scene::border::LineStyle::Solid,
            }
        } else {
            Paint::Rect {
                color,
                bounds: bounds(own),
                radius: 0.0,
                corners: Some(corners(own)),
            }
        });
        paints.extend(masks.iter().map(|_| Paint::PopClip));
        self.push_overlay(identity, paints);
    }

    pub fn requires_composition(&self) -> bool {
        self.commands
            .iter()
            .any(|p| matches!(p, Paint::Backdrop { .. }))
    }

    /// Draw no frame fill: what the page leaves clear shows the window beneath.
    /// Its glass looks at `underlay`; without one it would see only the scrim, near black, so it
    /// is solid.
    pub fn set_see_through(&mut self) {
        self.see_through = true;
        #[cfg(feature = "gpu")]
        let lit = self.underlay.is_some();
        #[cfg(not(feature = "gpu"))]
        let lit = false;
        for paint in &mut self.commands {
            if let Paint::Backdrop {
                glass: Some(material),
                ..
            } = paint
                && !lit
            {
                material.mode = crate::scene::glass::GlassTier::Solid;
                // Unblurred, a trace of the window beneath reads as ghosted words.
                material.fallback_fill[3] = 1.0;
            }
        }
    }

    /// A copy to compare the next frame with, holding no other page's texture.
    #[cfg(feature = "gpu")]
    pub(crate) fn for_damage(&self) -> Self {
        let mut list = self.clone();
        if let Some(underlay) = &mut list.underlay {
            underlay.release();
        }
        list
    }

    /// Whether the surface must composite with alpha: a see-through page or a live web hole.
    pub fn composites_with_alpha(&self) -> bool {
        self.see_through || self.has_web_hole()
    }

    /// Whether the page holds a `<webview>` in this frame, live or as its picture.
    pub fn draws_webview(&self) -> bool {
        self.web_epoch.is_some()
    }

    pub fn has_web_hole(&self) -> bool {
        self.commands.iter().any(|p| match p {
            Paint::WebHole {
                degraded: false, ..
            } => true,
            Paint::WebHole { key, picture, .. } => self.held_live(key, picture),
            _ => false,
        })
    }

    /// Where the frame is cut open to live web views, in device pixels.
    #[cfg(feature = "gpu")]
    pub(crate) fn web_holes(&self) -> Result<Vec<kurbo::Rect>, String> {
        let (mut transform, mut holes) = (Affine::IDENTITY, Vec::new());
        for paint in &self.commands {
            match paint {
                Paint::Transform(matrix) => transform = checked_paint_transform(*matrix)?,
                Paint::WebHole {
                    key,
                    picture,
                    degraded,
                    ..
                } if !degraded || self.held_live(key, picture) => {
                    if let Some(Some(bounds)) = self.paint_box(paint, transform)? {
                        let [x, y, w, h] = bounds.map(|v| f64::from(v * self.scale));
                        holes.push(kurbo::Rect::new(x, y, x + w, y + h).inflate(1.0, 1.0));
                    }
                }
                _ => {}
            }
        }
        Ok(holes)
    }

    /// A degraded web view with no picture yet: held live and still rather than left empty.
    pub(crate) fn held_live(&self, key: &str, picture: &str) -> bool {
        !self.web_pictures
            && crate::scene::webview::is_ready_key(key)
            && !self.images.contains_key(picture)
    }

    /// Where a held-live web view's hole is cut a second time: just before the outermost
    /// opacity, blur or mask around it opens, which would otherwise fill the hole with the
    /// page behind. Each entry is that effect's index, the transform at the hole, and its shape.
    pub(crate) fn early_holes(
        &self,
        initial_transform: Affine,
        commands: &[Paint],
    ) -> Vec<(usize, Affine, ClipSnapshot)> {
        let (mut effects, mut logical, mut holes) = (Vec::new(), initial_transform, Vec::new());
        for (index, command) in commands.iter().enumerate() {
            match command {
                Paint::Transform(matrix) => logical = *matrix,
                Paint::Opacity { .. } | Paint::Blur { .. } | Paint::Mask { .. } => {
                    effects.push(index)
                }
                Paint::PopOpacity | Paint::PopBlur | Paint::PopMask(_) => {
                    effects.pop();
                }
                Paint::WebHole {
                    key,
                    picture,
                    bounds,
                    radius,
                    corners,
                    degraded: true,
                } if self.held_live(key, picture) => {
                    if let Some(&outer) = effects.first() {
                        let shape = ClipSnapshot {
                            bounds: *bounds,
                            radius: *radius,
                            radii: *corners,
                            transform: None,
                        };
                        holes.push((outer, logical, shape));
                    }
                }
                _ => {}
            }
        }
        holes
    }

    /// The caret blink's off phase.
    pub(crate) fn hide_caret(&mut self) {
        if let Some(index) = self.caret_paint.take() {
            self.commands.remove(index);
            Self::shift_washes(&mut self.washes, index, -1);
            for span in &mut self.animated {
                let range = &mut span.commands;
                if range.start <= index && index < range.end {
                    range.end -= 1;
                } else if range.start > index {
                    *range = range.start - 1..range.end - 1;
                }
            }
        }
    }

    /// Keep animated spans on their commands when `count` paints are inserted at `at`
    /// for the node whose paints are `owner`.
    fn spans_inserted(spans: &mut [AnimatedSpan], owner: Range<usize>, at: usize, count: usize) {
        for span in spans {
            let range = &mut span.commands;
            if range.start <= owner.start && owner.end <= range.end {
                range.end += count;
            } else if range.start >= at {
                *range = range.start + count..range.end + count;
            }
        }
    }
    pub(crate) fn decorate_inputs(&mut self) {
        use parley::{
            Affinity,
            editing::{Cursor, Selection},
        };
        // Reverse insertion preserves the command offsets of earlier input nodes.
        for (index, range) in self.input_paints.iter().rev() {
            let node = &mut Arc::make_mut(&mut self.nodes)[*index];
            let Some(input) = &mut node.input else {
                continue;
            };
            let Some(state) = &input.edit else { continue };
            let Some(shaped) = &self.retained.inputs[*index] else {
                continue;
            };
            // A focused editor scrolled out of view keeps focus, but draws no caret and reports
            // no caret rect until it is back.
            let off_screen = node.visible_bounds[2] <= 0.0 || node.visible_bounds[3] <= 0.0;
            // A field showing a display form has no caret in its ISO value to map.
            if !state.focused || state.text != input.value || input.display.is_some() || off_screen
            {
                input.scroll_offset = [0.0; 2];
                continue;
            }
            let layout = &shaped.layout;
            let mut origin = [
                node.bounds[0] + shaped.padding[0],
                node.bounds[1] + shaped.padding[1],
            ];
            let placed = |offset, affinity| {
                shaped
                    .shown
                    .display_byte(&input.value, offset)
                    .map(|byte| Cursor::from_byte_index(layout, byte, affinity))
            };
            let cursor = |offset| placed(offset, Affinity::Downstream);
            let side = if state.line_end {
                Affinity::Upstream
            } else {
                Affinity::Downstream
            };
            let (Some(anchor), Some(focus)) =
                (cursor(state.selection[0]), placed(state.selection[1], side))
            else {
                continue;
            };
            let mut local_caret = focus.geometry(layout, 1.5);
            // At a line's end the caret stands at its last character, not past the gap there.
            if state.line_end {
                let gap = line_gap(layout, shaped.places.as_deref(), focus.index());
                local_caret.x0 -= gap;
                local_caret.x1 -= gap;
            }
            let content_bounds = [
                origin[0],
                origin[1],
                shaped.content_size[0],
                shaped.content_size[1],
            ];
            origin[1] += shaped.text_offset_y;
            input.scroll_offset = [
                reveal_caret(
                    input.scroll_offset[0],
                    local_caret.x0 as f32,
                    local_caret.x1 as f32,
                    shaped.content_size[0],
                    shaped.text_width(),
                ),
                if input.scrolled {
                    let room = layout.height() + shaped.text_offset_y - shaped.content_size[1];
                    input.scroll_offset[1].clamp(0.0, room.max(0.0))
                } else {
                    reveal_caret(
                        input.scroll_offset[1],
                        local_caret.y0 as f32 + shaped.text_offset_y,
                        local_caret.y1 as f32 + shaped.text_offset_y,
                        shaped.content_size[1],
                        layout.height() + shaped.text_offset_y,
                    )
                },
            ];
            for (origin, offset) in origin.iter_mut().zip(input.scroll_offset) {
                *origin -= offset;
            }
            let painted = match range {
                Some(range) => &mut self.commands[range.clone()],
                None => &mut [][..],
            };
            for paint in painted {
                if let Paint::Text { glyphs, ink, .. } = paint {
                    for glyph in glyphs {
                        glyph.x -= input.scroll_offset[0];
                        glyph.y -= input.scroll_offset[1];
                    }
                    if let Some(ink) = ink {
                        ink[0] -= input.scroll_offset[0];
                        ink[1] -= input.scroll_offset[1];
                    }
                }
            }
            let bounds = |rect: parley::BoundingBox| {
                [
                    origin[0] + rect.x0 as f32,
                    origin[1] + rect.y0 as f32,
                    (rect.x1 - rect.x0) as f32,
                    (rect.y1 - rect.y0) as f32,
                ]
            };
            let selection: Vec<_> = Selection::new(anchor, focus)
                .geometry(layout)
                .into_iter()
                .map(|rect| bounds(within_line(layout, shaped.places.as_deref(), rect)))
                .collect();
            let composition: Vec<_> = state
                .composition
                .and_then(|[a, b]| Some((cursor(a)?, cursor(b)?)))
                .map(|(a, b)| {
                    Selection::new(a, b)
                        .geometry(layout)
                        .into_iter()
                        .map(|rect| {
                            let mut rect =
                                bounds(within_line(layout, shaped.places.as_deref(), rect));
                            rect[1] += rect[3] - 1.0;
                            rect[3] = 1.0;
                            rect
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut caret = bounds(local_caret);
            // A caret straddling a content edge moves inside it, whole rather than cut.
            let [cx, _, cw, _] = content_bounds;
            if caret[0] < cx + cw && caret[0] + caret[2] > cx {
                caret[0] = caret[0].min(cx + cw - caret[2]).max(cx);
            }
            let line = crate::text::caret::caret_line(layout, &local_caret);
            let Some(range) = range else {
                input.geometry = Some(InputGeometry {
                    anchor: bounds(anchor.geometry(layout, 1.5)),
                    caret,
                    content_bounds,
                    selection,
                    composition,
                    line,
                    end_clips: None,
                });
                continue;
            };
            let rect = |bounds, color| Paint::Rect {
                corners: None,
                bounds,
                color,
                radius: 0.0,
            };
            let mut foreground: Vec<_> =
                composition.iter().map(|b| rect(*b, shaped.color)).collect();
            let shown = crate::scene::node::intersect(
                crate::scene::node::intersect(caret, content_bounds),
                node.visible_bounds,
            );
            if state.selection[0] == state.selection[1]
                && shaped.color[3] != 0
                && shown[2] > 0.0
                && shown[3] > 0.0
                && node.clips.iter().all(|clip| clip.intersects(shown))
            {
                // The content clip and selection paints are inserted before this range.
                self.caret_paint = Some(range.end + foreground.len() + 1 + selection.len());
                foreground.push(rect(caret, shaped.color));
            }
            foreground.push(Paint::PopClip);
            let owner = range.clone();
            Self::spans_inserted(
                &mut self.animated,
                owner.clone(),
                range.end,
                foreground.len(),
            );
            Self::shift_washes(&mut self.washes, range.end, foreground.len() as isize);
            Self::shift_washes(
                &mut self.washes,
                range.start,
                (1 + selection.len()) as isize,
            );
            self.commands.splice(range.end..range.end, foreground);
            let fill = self.retained.selection_fill;
            Self::spans_inserted(&mut self.animated, owner, range.start, 1 + selection.len());
            self.commands.splice(
                range.start..range.start,
                std::iter::once(Paint::Clip(ClipSnapshot {
                    radii: None,
                    bounds: content_bounds,
                    radius: 0.0,
                    transform: None,
                }))
                .chain(selection.iter().map(|b| rect(*b, fill))),
            );
            input.geometry = Some(InputGeometry {
                anchor: bounds(anchor.geometry(layout, 1.5)),
                caret,
                content_bounds,
                selection,
                composition,
                line,
                end_clips: None,
            });
        }
    }
    /// Each focused, shown editor's caret and the box around its selection (the caret when
    /// none), relative to the editor's box, to an eighth of a point so a re-layout settles.
    pub(crate) fn editor_parts(&self) -> HashMap<String, [[f32; 4]; 2]> {
        self.nodes
            .iter()
            .filter_map(|node| {
                let geometry = node.input.as_ref()?.geometry.as_ref()?;
                let local = |r: [f32; 4]| {
                    [r[0] - node.bounds[0], r[1] - node.bounds[1], r[2], r[3]]
                        .map(|v| (v * 8.0).round() / 8.0)
                };
                let union = geometry
                    .selection
                    .iter()
                    .copied()
                    .reduce(|a, b| {
                        let [x, y] = [a[0].min(b[0]), a[1].min(b[1])];
                        [
                            x,
                            y,
                            (a[0] + a[2]).max(b[0] + b[2]) - x,
                            (a[1] + a[3]).max(b[1] + b[3]) - y,
                        ]
                    })
                    .unwrap_or(geometry.caret);
                Some((
                    node.identity.to_string(),
                    [local(geometry.caret), local(union)],
                ))
            })
            .collect()
    }

    /// Everything that clips a selected text: its rounded clips, and the boxes of the scrolls
    /// and clipping views around it, which clip by their visible bounds alone.
    fn end_clips(&self, index: usize) -> Vec<ClipSnapshot> {
        let identity = &*self.nodes[index].identity;
        let mut clips = self.nodes[index].clips.clone();
        clips.extend(
            self.nodes
                .iter()
                .filter(|node| {
                    (node.scroll.is_some() || node.clips_children)
                        && identity.len() > node.identity.len()
                        && identity.starts_with(&*node.identity)
                        && identity.as_bytes()[node.identity.len()] == b'/'
                })
                .map(|node| ClipSnapshot {
                    radii: None,
                    bounds: node.visible_bounds,
                    radius: 0.0,
                    transform: None,
                }),
        );
        clips
    }

    /// Paint a static-text selection and publish its geometry for chrome; `false`
    /// when the selection no longer fits its nodes and must be dropped. One spanning
    /// several texts publishes its geometry on the first of them only, so platforms
    /// find one node holding both ends.
    pub(crate) fn decorate_selection(
        &mut self,
        selection: &crate::interaction::input_state::TextSelection,
    ) -> bool {
        use parley::{
            Affinity,
            editing::{Cursor, Selection},
        };
        let retained = self.retained.clone();
        let Some(parts) = selection.parts(&self.nodes, &retained.selectables) else {
            return false;
        };
        let position = |identity: &str| self.nodes.iter().position(|n| *n.identity == *identity);
        let (Some(anchor_node), Some(focus_node)) = (
            position(&selection.anchor.identity),
            position(&selection.focus.identity),
        ) else {
            return false;
        };
        // Composition moved each node (scrolls, sticky, transforms keep its size).
        let placed = |index: usize| {
            let text = retained.selectables[index].as_ref().unwrap();
            let base = &retained.nodes[index].bounds;
            let bounds = &self.nodes[index].bounds;
            let [dx, dy] = [bounds[0] - base[0], bounds[1] - base[1]];
            (
                text,
                [text.origin[0] + dx, text.origin[1] + dy],
                [
                    text.content[0] + dx,
                    text.content[1] + dy,
                    text.content[2],
                    text.content[3],
                ],
            )
        };
        let cursor = |text: &SelectableText, byte| {
            Cursor::from_byte_index(
                &*text.layout,
                text.to_shaped_byte(byte),
                Affinity::Downstream,
            )
        };
        let rect = |origin: [f32; 2], rect: parley::BoundingBox| {
            [
                origin[0] + rect.x0 as f32,
                origin[1] + rect.y0 as f32,
                (rect.x1 - rect.x0) as f32,
                (rect.y1 - rect.y0) as f32,
            ]
        };
        let (anchor_text, anchor_origin, _) = placed(anchor_node);
        let (focus_text, focus_origin, _) = placed(focus_node);
        let (anchor, focus) = (
            cursor(anchor_text, selection.anchor.at),
            cursor(focus_text, selection.focus.at),
        );
        let caret = focus.geometry(&*focus_text.layout, 1.5);
        let forward = anchor_node <= focus_node;
        let mut content: Option<[f32; 4]> = None;
        let mut all = Vec::new();
        let mut painted = Vec::new();
        let mut ranges = Vec::new();
        for (index, range) in &parts {
            let (text, origin, own) = placed(*index);
            let rects: Vec<_> = if anchor_node == focus_node {
                Selection::new(anchor, focus)
            } else {
                Selection::new(cursor(text, range.start), cursor(text, range.end))
            }
            .geometry(&*text.layout)
            .into_iter()
            .map(|r| rect(origin, within_line(&text.layout, text.places.as_deref(), r)))
            .collect();
            content = Some(content.map_or(own, |c| rect_union(c, own)));
            all.extend_from_slice(&rects);
            let units = |byte: usize| text.text[..byte].encode_utf16().count() as u32;
            let [start, end] = [units(range.start), units(range.end)];
            ranges.push((
                *index,
                if anchor_node != focus_node {
                    if forward { [start, end] } else { [end, start] }
                } else {
                    [units(selection.anchor.at), units(selection.focus.at)]
                },
            ));
            if let Some(&(_, at)) = self.selectable_paints.iter().find(|(n, _)| n == index) {
                painted.push((at, rects));
            }
        }
        let geometry = InputGeometry {
            anchor: rect(anchor_origin, anchor.geometry(&*anchor_text.layout, 1.5)),
            caret: rect(focus_origin, caret),
            content_bounds: content.unwrap_or_default(),
            selection: all,
            composition: Vec::new(),
            line: crate::text::caret::caret_line(&focus_text.layout, &caret),
            end_clips: (anchor_node != focus_node)
                .then(|| [anchor_node, focus_node].map(|index| self.end_clips(index))),
        };
        let nodes = Arc::make_mut(&mut self.nodes);
        for (index, range) in ranges {
            nodes[index].selection_range = Some(range);
        }
        nodes[anchor_node.min(focus_node)].text_selection = Some(geometry);
        // Splice from the last paint position back, so earlier positions stay valid.
        painted.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        for (start, rects) in painted {
            let count = rects.len();
            Self::spans_inserted(&mut self.animated, start..start, start, count);
            Self::shift_washes(&mut self.washes, start, count as isize);
            self.commands.splice(
                start..start,
                rects.into_iter().map(|bounds| Paint::Rect {
                    corners: None,
                    bounds,
                    color: retained.selection_fill,
                    radius: 0.0,
                }),
            );
            if let Some(caret) = &mut self.caret_paint
                && *caret >= start
            {
                *caret += count;
            }
        }
        true
    }

    /// Only currently painted sources are requested; list overscan does not load images.
    pub fn image_sources(&self) -> impl Iterator<Item = std::borrow::Cow<'_, str>> {
        use std::borrow::Cow;
        let commands = self.commands.iter().chain(&self.unseen_media);
        let drawn = self.commands.iter().flat_map(|paint| match paint {
            Paint::Canvas { drawing, .. } => drawing.0.image_sources(),
            _ => &[],
        });
        commands
            .filter_map(|paint| match paint {
                Paint::Image { src, .. } if ChromeEdge::of_source(src).is_none() => {
                    Some(Cow::Borrowed(src.as_str()))
                }
                Paint::WebHole { picture, .. } => Some(Cow::Borrowed(picture.as_str())),
                // A web view drawn as its capture texture: a CPU frame draws its picture.
                Paint::Video { player, .. } if crate::renderer::video::is_web_player(player) => {
                    Some(Cow::Owned(crate::scene::webview::picture_src(player)))
                }
                _ => None,
            })
            .chain(drawn.map(|src| Cow::Borrowed(src.as_str())))
    }
    /// Each painted source's decode bucket: the union of its boxes, in device pixels.
    pub fn image_buckets(&self) -> HashMap<String, crate::scene::image::Bucket> {
        let mut buckets = HashMap::new();
        for paint in self.commands.iter().chain(&self.unseen_media) {
            // A box with no area yet is an unsized `<image>` waiting on its picture's size:
            // with no bucket it decodes whole, and that decode gives the size.
            if let Paint::Image { src, bounds, .. } = paint
                && ChromeEdge::of_source(src).is_none()
                && bounds[2] > 0.0
                && bounds[3] > 0.0
            {
                let bucket =
                    crate::scene::image::Bucket::of(bounds[2] * self.scale, bounds[3] * self.scale);
                let entry = buckets.entry(src.clone()).or_insert(bucket);
                *entry = entry.union(bucket);
            }
            // A canvas image decodes for the canvas's box, the most of it a drawing shows.
            if let Paint::Canvas {
                drawing, bounds, ..
            } = paint
            {
                let bucket =
                    crate::scene::image::Bucket::of(bounds[2] * self.scale, bounds[3] * self.scale);
                for src in drawing.0.image_sources() {
                    let entry = buckets.entry(src.clone()).or_insert(bucket);
                    *entry = entry.union(bucket);
                }
            }
        }
        buckets
    }
    /// Bind authorized, decoded pixels without rerunning View or changing layout.
    pub fn bind_images(
        &mut self,
        images: &HashMap<String, crate::scene::image::Bitmap>,
    ) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        let mut bound = HashMap::new();
        for src in self.image_sources() {
            if seen.insert(src.clone()) {
                if seen.len() > 128 {
                    return Err("VIEW_IMAGE: too many visible sources".into());
                }
                if let Some(image) = images.get(src.as_ref()) {
                    bound.insert(src.into_owned(), image.clone());
                }
            }
        }
        self.images = bound;
        Ok(())
    }
    pub(crate) fn paint_count(&self) -> usize {
        self.commands.len()
    }

    pub fn loaded_image_count(&self) -> usize {
        self.images.len()
    }
    #[cfg(any(feature = "gpu", test))]
    pub(crate) fn bitmaps(&self) -> impl Iterator<Item = &crate::scene::image::Bitmap> {
        self.images
            .values()
            .chain(self.commands.iter().filter_map(|paint| match paint {
                Paint::RasterShadow { raster } => Some(&raster.bitmap),
                _ => None,
            }))
            // Pixels a canvas carries: putImageData's and its flattened appends.
            .chain(
                self.commands
                    .iter()
                    .flat_map(|paint| match paint {
                        Paint::Canvas { drawing, .. } => Some(drawing.0.bitmaps()),
                        _ => None,
                    })
                    .flatten(),
            )
    }

    /// Lower retained paint order into shared group scopes. Index zero draws the
    /// surface background; remaining span indices address paints plus one.
    pub fn composition_plan(&self) -> Result<crate::scene::composite::Plan, String> {
        self.composition_with_count().map(|(plan, _)| plan)
    }

    pub(crate) fn composition_with_count(
        &self,
    ) -> Result<(crate::scene::composite::Plan, usize), String> {
        self.composition_for(false)
    }

    pub(crate) fn composition_for(
        &self,
        cpu: bool,
    ) -> Result<(crate::scene::composite::Plan, usize), String> {
        use crate::scene::composite::{Layer, Plan, Step};
        let inline = self.inline_groups();
        let mut steps = Vec::new();
        let mut groups = Vec::new();
        let mut start = 0;
        let mut transform = Affine::IDENTITY;
        for (index, paint) in self.commands.iter().enumerate() {
            if inline[index] {
                // Drawn in its span, as the flat path draws it: no surface of its own.
                continue;
            }
            // `Some(None)` ends the span without a group: a clip that clips nothing.
            let marker = match paint {
                Paint::Transform(matrix) => {
                    transform = checked_paint_transform(*matrix)?;
                    None
                }
                Paint::Clip(clip) => {
                    let clip = transformed_clip(*clip, transform)?.scaled(self.scale);
                    if self.covers_frame(&clip) {
                        groups.push(5);
                        Some(None)
                    } else {
                        groups.push(0);
                        Some(Some(Step::Push(Layer::Clip(clip))))
                    }
                }
                Paint::Opacity { alpha, .. } => {
                    groups.push(1);
                    Some(Some(Step::Push(Layer::Opacity(*alpha))))
                }
                Paint::Backdrop {
                    clip,
                    blur,
                    saturation,
                    opacity,
                    brightness_clamp,
                    glass,
                    glass_shapes,
                    ..
                } => {
                    let sy = transform.as_coeffs()[3];
                    let mirrored = glass.is_some() && crate::scene::paint::mirrors(transform);
                    if !crate::scene::paint::takes_backdrop(transform, glass.is_some()) {
                        return Err(
                            "VIEW_TRANSFORM: backdrops need a uniform, unrotated transform".into(),
                        );
                    }
                    // RTL tracks mirror the whole subtree. Reflect the geometry before
                    // sampling so the underlying page and the light stay in screen space.
                    let place = |mut clip: ClipSnapshot| -> Result<ClipSnapshot, String> {
                        let matrix = if mirrored {
                            clip.bounds[0] = -clip.bounds[0] - clip.bounds[2];
                            clip.radii = clip.radii.map(|[tl, tr, br, bl]| [tr, tl, bl, br]);
                            transform * Affine::scale_non_uniform(-1.0, 1.0)
                        } else {
                            transform
                        };
                        Ok(transformed_clip(clip, matrix)?.scaled(self.scale))
                    };
                    let clip = place(*clip)?;
                    let [min_luma, max_luma] = brightness_clamp.unwrap_or([0.0, 1.0]);
                    groups.push(2);
                    if let Some(mut material) = glass.as_deref().copied() {
                        let scale = self.scale * sy as f32;
                        material.pixel_scale = self.scale;
                        material.blur_radius = (material.blur_radius * scale).clamp(0.0, 256.0);
                        material.edge_width = (material.edge_width * scale).clamp(0.0, 128.0);
                        let (shapes, merge_k) = match glass_shapes.as_deref() {
                            Some((group_shapes, k)) if !group_shapes.is_empty() => {
                                let mut scaled = Vec::with_capacity(group_shapes.len());
                                for shape in group_shapes {
                                    let c = place(shape.to_clip())?;
                                    scaled.push(crate::scene::glass::GlassShape::from_clip(c));
                                }
                                (scaled, (k * scale).clamp(0.0, 64.0 * self.scale))
                            }
                            _ => (vec![crate::scene::glass::GlassShape::from_clip(clip)], 0.0),
                        };
                        Some(Some(Step::Push(Layer::LiquidGlass {
                            shapes,
                            merge_k,
                            material,
                            opacity: *opacity,
                            paint: index,
                        })))
                    } else {
                        Some(Some(Step::Push(Layer::Backdrop {
                            clip,
                            blur: blur * self.scale * sy as f32,
                            saturation: crate::scene::color_filter::Saturation::with_luma_clamp(
                                *saturation,
                                min_luma,
                                max_luma,
                            )?,
                            opacity: *opacity,
                            paint: index,
                        })))
                    }
                }
                Paint::Mask { mask, .. } => {
                    groups.push(3);
                    Some(Some(Step::Push(Layer::Mask(std::sync::Arc::new(
                        crate::scene::composite::DeviceMask::new(
                            mask,
                            Affine::scale(f64::from(self.scale)),
                        ),
                    )))))
                }
                Paint::Blur { radius, .. } => {
                    let [sx, _, _, sy, _, _] = transform.as_coeffs();
                    groups.push(4);
                    Some(Some(Step::Push(Layer::Blur(
                        radius * self.scale * ((sx * sy).abs().sqrt() as f32),
                    ))))
                }
                Paint::PopClip
                | Paint::PopOpacity
                | Paint::PopBackdrop
                | Paint::PopMask(_)
                | Paint::PopBlur => {
                    let kind = match paint {
                        Paint::PopClip => 0,
                        Paint::PopOpacity => 1,
                        Paint::PopMask(_) => 3,
                        Paint::PopBlur => 4,
                        _ => 2,
                    };
                    match groups.pop() {
                        Some(5) if kind == 0 => Some(None),
                        Some(open) if open == kind => Some(Some(Step::Pop)),
                        _ => return Err("VIEW_COMPOSITE: mismatched display-list group".into()),
                    }
                }
                _ => None,
            };
            if let Some(marker) = marker {
                let end = index + 1;
                if start < end {
                    steps.push(Step::Draw(start..end));
                }
                steps.extend(marker);
                start = end + 1;
            }
        }
        if start < self.commands.len() + 1 {
            steps.push(Step::Draw(start..self.commands.len() + 1));
        }
        let extents = self.group_extents(&inline)?;
        Plan::for_backend(
            self.width,
            self.height,
            self.commands.len() + 1,
            steps,
            extents,
            cpu,
        )
    }

    /// The device box each group surface needs, in push order: what its commands and nested
    /// groups paint, cut to its own clip, spread by its blur and holding its backdrop.
    fn group_extents(
        &self,
        inline: &[bool],
    ) -> Result<Vec<crate::scene::composite::Extent>, String> {
        // Per open group: its push ordinal (none for a clip that keeps the frame), what it
        // paints, and how its box changes on the way out.
        let mut open: Vec<(Option<usize>, [f32; 4], Exit)> = vec![(None, EMPTY, Exit::Keep)];
        let mut extents = Vec::new();
        let mut transform = Affine::IDENTITY;
        let device = |b: [f32; 4]| -> [f32; 4] {
            let [x, y, w, h] = b.map(|v| v * self.scale);
            [x - 2.0, y - 2.0, x + w + 2.0, y + h + 2.0]
        };
        for (index, paint) in self.commands.iter().enumerate() {
            let exit = match paint {
                Paint::Transform(matrix) => {
                    transform = checked_paint_transform(*matrix)?;
                    continue;
                }
                _ if inline[index] => continue,
                Paint::Clip(clip) => {
                    let clip = transformed_clip(*clip, transform)?.scaled(self.scale);
                    if self.covers_frame(&clip) {
                        open.push((None, EMPTY, Exit::Keep));
                        continue;
                    }
                    let [x, y, w, h] = clip.extent();
                    Exit::Cut([x, y, x + w, y + h])
                }
                Paint::Opacity { .. } | Paint::Mask { .. } => Exit::Keep,
                Paint::Backdrop { clip, glass, .. } => {
                    let [x, y, w, h] = transformed_clip(*clip, transform)?
                        .scaled(self.scale)
                        .extent();
                    let margin = glass
                        .as_ref()
                        .map_or(0.0, |m| m.paint_margin(self.scale, transform));
                    Exit::Hold([x - margin, y - margin, x + w + margin, y + h + margin])
                }
                Paint::Blur { radius, .. } => {
                    let [sx, _, _, sy, _, _] = transform.as_coeffs();
                    Exit::Spread(3.0 * radius * self.scale * ((sx * sy).abs().sqrt() as f32) + 2.0)
                }
                Paint::PopClip
                | Paint::PopOpacity
                | Paint::PopBackdrop
                | Paint::PopMask(_)
                | Paint::PopBlur => {
                    let Some((ordinal, mut painted, exit)) = open.pop() else {
                        return Err("VIEW_COMPOSITE: mismatched display-list group".into());
                    };
                    painted = match exit {
                        Exit::Keep => painted,
                        Exit::Cut(clip) => intersect(painted, clip),
                        Exit::Hold(clip) => union(painted, clip),
                        Exit::Spread(by) if painted[0] <= painted[2] => [
                            painted[0] - by,
                            painted[1] - by,
                            painted[2] + by,
                            painted[3] + by,
                        ],
                        Exit::Spread(_) => painted,
                    };
                    if let Some(ordinal) = ordinal {
                        extents[ordinal] = self.extent(painted);
                    }
                    let parent = open
                        .last_mut()
                        .ok_or("VIEW_COMPOSITE: mismatched display-list group")?;
                    parent.1 = union(parent.1, painted);
                    continue;
                }
                _ => {
                    let painted = match self.paint_box(paint, transform)? {
                        Some(Some(b)) => device(b),
                        Some(None) => EMPTY,
                        None => [0.0, 0.0, f32::from(self.width), f32::from(self.height)],
                    };
                    let top = open.last_mut().unwrap();
                    top.1 = union(top.1, painted);
                    continue;
                }
            };
            open.push((Some(extents.len()), EMPTY, exit));
            extents.push([0, 0, self.width, self.height]);
        }
        Ok(extents)
    }

    /// The device box each drawn index of a plan's spans can touch, the canvas fill first; empty
    /// for one that paints nothing itself.
    #[cfg(feature = "gpu")]
    pub(crate) fn reaches(&self) -> Result<Vec<[f32; 4]>, String> {
        let whole = [0.0, 0.0, f32::from(self.width), f32::from(self.height)];
        let mut transform = Affine::IDENTITY;
        let mut reaches = Vec::with_capacity(self.commands.len() + 1);
        reaches.push(whole);
        for paint in self.commands.iter() {
            reaches.push(match paint {
                Paint::Transform(matrix) => {
                    transform = checked_paint_transform(*matrix)?;
                    EMPTY
                }
                Paint::Clip(_)
                | Paint::Opacity { .. }
                | Paint::Mask { .. }
                | Paint::Backdrop { .. }
                | Paint::Blur { .. }
                | Paint::PopClip
                | Paint::PopOpacity
                | Paint::PopBackdrop
                | Paint::PopMask(_)
                | Paint::PopBlur => EMPTY,
                _ => match self.paint_box(paint, transform)? {
                    Some(Some(b)) => {
                        let [x, y, w, h] = b.map(|v| v * self.scale);
                        [x - 2.0, y - 2.0, x + w + 2.0, y + h + 2.0]
                    }
                    Some(None) => EMPTY,
                    None => whole,
                },
            });
        }
        Ok(reaches)
    }

    /// The logical box `paint` can touch under `transform`: `Some(None)` when it paints nothing,
    /// `None` when it is not bounded.
    pub(crate) fn paint_box(
        &self,
        paint: &Paint,
        transform: Affine,
    ) -> Result<Option<Option<[f32; 4]>>, String> {
        let local = match paint {
            Paint::Rect { bounds, .. }
            | Paint::Gradient { bounds, .. }
            | Paint::Border { bounds, .. }
            | Paint::Image { bounds, .. }
            | Paint::Video { bounds, .. }
            | Paint::WebHole { bounds, .. }
            | Paint::Vector { bounds, .. }
            | Paint::Canvas { bounds, .. } => *bounds,
            Paint::RasterShadow { raster } => raster.bounds,
            Paint::Shadow {
                shadow,
                bounds,
                radius,
                ..
            } => match shadow.geometry(*bounds, *radius) {
                Some(shape) => {
                    let pad = 3.0 * shape.sigma + 1.0;
                    let r = shape.rect;
                    [
                        r.x0 as f32 - pad,
                        r.y0 as f32 - pad,
                        r.width() as f32 + 2.0 * pad,
                        r.height() as f32 + 2.0 * pad,
                    ]
                }
                None => return Ok(Some(None)),
            },
            Paint::Stroke { points, width, .. } if !points.is_empty() => {
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for [x, y] in points {
                    (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
                }
                let pad = width.max(0.0) + 1.0;
                [x0 - pad, y0 - pad, x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad]
            }
            Paint::Text { glyphs, .. } if glyphs.is_empty() => return Ok(Some(None)),
            Paint::Text { ink: Some(ink), .. } if *ink != [0.0; 4] => *ink,
            Paint::Text {
                glyphs, size, skew, ..
            } => crate::scene::paint::glyph_reach(glyphs, *size, *skew),
            _ => return Ok(None),
        };
        if !local.iter().all(|v| v.is_finite()) {
            return Ok(None);
        }
        Ok(Some(Some(transformed_bounds(local, transform)?)))
    }

    /// `painted` snapped outward to whole device pixels inside the frame.
    fn extent(&self, [x0, y0, x1, y1]: [f32; 4]) -> crate::scene::composite::Extent {
        let (width, height) = (f32::from(self.width), f32::from(self.height));
        if !(x0 < x1 && y0 < y1) {
            return [0, 0, 0, 0];
        }
        let clamp = |v: f32, max: f32| v.clamp(0.0, max) as u16;
        [
            clamp(x0.floor(), width),
            clamp(y0.floor(), height),
            clamp(x1.ceil(), width),
            clamp(y1.ceil(), height),
        ]
    }

    /// Opening and closing commands of groups that need no surface of their own: clips and
    /// opacity groups with no other surface inside, which their span draws as the flat path does.
    fn inline_groups(&self) -> Vec<bool> {
        let mut inline = vec![false; self.commands.len()];
        // Open groups: where each opened, whether it can be inline, and whether all inside is.
        let mut open: Vec<(usize, bool, bool)> = Vec::new();
        for (index, paint) in self.commands.iter().enumerate() {
            match paint {
                Paint::Clip(_) | Paint::Opacity { .. } => open.push((index, true, true)),
                Paint::Backdrop { .. } | Paint::Mask { .. } | Paint::Blur { .. } => {
                    open.push((index, false, true))
                }
                Paint::PopClip
                | Paint::PopOpacity
                | Paint::PopBackdrop
                | Paint::PopMask(_)
                | Paint::PopBlur => {
                    let Some((opened, kind, inside)) = open.pop() else {
                        // The plan reports the mismatch; nothing here is inline.
                        return vec![false; self.commands.len()];
                    };
                    let flat = kind && inside;
                    if flat {
                        inline[opened] = true;
                        inline[index] = true;
                    }
                    if let Some(parent) = open.last_mut() {
                        parent.2 &= flat;
                    }
                }
                _ => {}
            }
        }
        inline
    }

    /// A clip that keeps the whole frame: an axis-aligned, square-cornered box over every pixel.
    fn covers_frame(&self, clip: &crate::scene::node::ClipSnapshot) -> bool {
        let [x, y, w, h] = clip.bounds;
        clip.transform.is_none()
            && clip.radius == 0.0
            && clip.radii.is_none()
            && x <= 0.0
            && y <= 0.0
            && x + w >= f32::from(self.width)
            && y + h >= f32::from(self.height)
    }

    pub(crate) fn composition_span(
        &self,
        span: Range<usize>,
    ) -> Result<(bool, Range<usize>), String> {
        if span.start > span.end || span.end > self.commands.len() + 1 {
            return Err("VIEW_COMPOSITE: draw span outside display list".into());
        }
        Ok((
            span.start == 0 && !span.is_empty(),
            span.start.saturating_sub(1)..span.end.saturating_sub(1),
        ))
    }

    pub(crate) fn transform_before(&self, index: usize) -> Affine {
        self.commands[..index]
            .iter()
            .rev()
            .find_map(|paint| match paint {
                Paint::Transform(transform) => Some(*transform),
                _ => None,
            })
            .unwrap_or(Affine::IDENTITY)
    }
}

/// How a group's painted box changes as it composites into its parent.
enum Exit {
    Keep,
    /// Its clip cuts it.
    Cut([f32; 4]),
    /// Its backdrop fills this box.
    Hold([f32; 4]),
    /// Its blur spreads it by this many device pixels.
    Spread(f32),
}

/// Nothing painted, as `[x0, y0, x1, y1]`.
const EMPTY: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn intersect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

#[cfg(test)]
#[path = "tests/animation.rs"]
mod animation_tests;

#[cfg(test)]
#[path = "tests/raster.rs"]
mod raster_tests;

/// The line a caret's box sits in, by its middle, and the layout's line count (at least 1).
/// The box around two `[x, y, width, height]` rects.
fn rect_union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [x, y] = [a[0].min(b[0]), a[1].min(b[1])];
    [
        x,
        y,
        (a[0] + a[2]).max(b[0] + b[2]) - x,
        (a[1] + a[3]).max(b[1] + b[3]) - y,
    ]
}
