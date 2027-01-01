//! Retained layout and its scroll/animation composition.
use crate::protocol::Record;
use crate::protocol::{field, tag};
use crate::scene::display::*;
use crate::scene::node::*;
use crate::scene::paint::*;
use crate::text::Glyph;
use kurbo::Affine;
use parley::Layout;
use std::{collections::HashMap, ops::Range, sync::Arc};

#[cfg(test)]
thread_local! {
    /// Scene compositions on this thread, so tests can count them per frame.
    pub(crate) static COMPOSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone)]
/// A selectable static text's shaped paragraph, kept for hit-to-offset queries.
pub(crate) struct SelectableText {
    /// Shared with the shape cache: realizing a selectable copies no glyphs.
    pub(crate) layout: Arc<Layout<crate::text::RunBrush>>,
    /// The paragraph origin and content box in unscrolled layout space.
    pub(crate) origin: [f32; 2],
    pub(crate) content: [f32; 4],
    pub(crate) text: String,
    /// Where its automatic gaps are.
    pub(crate) places: Option<Arc<crate::text::lines::Places>>,
    /// Authored byte ranges wrapped in FSI/PDI (`\u{2068}`/`\u{2069}`) during shaping for `dir="auto"` runs.
    pub(crate) isolated_runs: Vec<Range<usize>>,
}

impl SelectableText {
    /// Convert an authored byte offset into `layout`'s shaped text byte offset.
    pub(crate) fn to_shaped_byte(&self, byte: usize) -> usize {
        if self.isolated_runs.is_empty() {
            return byte;
        }
        let mut shift = 0;
        for range in &self.isolated_runs {
            if byte >= range.start {
                shift += 3;
            }
            if byte > range.end {
                shift += 3;
            }
        }
        byte + shift
    }

    /// Convert a byte offset from `layout`'s shaped text back to an authored byte offset.
    pub(crate) fn authored_byte(&self, byte: usize) -> usize {
        if self.isolated_runs.is_empty() {
            return byte;
        }
        let mut authored = byte;
        let mut shift = 0;
        for range in &self.isolated_runs {
            let open = range.start + shift;
            if byte <= open {
                break;
            }
            authored -= (byte - open).min(3);
            shift += 3;
            let close = range.end + shift;
            if byte <= close {
                break;
            }
            authored -= (byte - close).min(3);
            shift += 3;
        }
        authored.min(self.text.len())
    }
}

#[derive(Clone)]
pub(crate) struct InputLayout {
    pub(crate) layout: Layout<crate::text::RunBrush>,
    pub(crate) padding: [f32; 2],
    pub(crate) text_offset_y: f32,
    pub(crate) content_size: [f32; 2],
    /// The unrounded width its lines broke at.
    pub(crate) width: f32,
    pub(crate) color: [u8; 4],
    /// Where its automatic gaps are.
    pub(crate) places: Option<Arc<crate::text::lines::Places>>,
    /// Where the value's offsets are drawn in `layout`.
    pub(crate) shown: crate::text::editing::ShownMap,
}

impl InputLayout {
    /// The width of its text: how far it can scroll sideways.
    pub(crate) fn text_width(&self) -> f32 {
        crate::text::lines::text_width(&self.layout, self.places.as_deref())
    }

    /// A logical page point in the coordinates of `layout`.
    pub(crate) fn local(
        &self,
        node: &NodeSnapshot,
        input: &InputSnapshot,
        point: [f32; 2],
    ) -> [f32; 2] {
        [
            point[0] - node.bounds[0] - self.padding[0] + input.scroll_offset[0],
            point[1] - node.bounds[1] - self.padding[1] - self.text_offset_y
                + input.scroll_offset[1],
        ]
    }
}

/// A box's ring strokes in `commands`, empty when it has none, so one can fade in.
#[derive(Clone, Debug)]
pub(crate) struct RingSlot {
    pub(crate) commands: Range<usize>,
    pub(crate) value: crate::scene::ring::RingValue,
    pub(crate) border: [f32; 4],
}

/// A vector's shapes in `commands`, and what redraws them from morphed geometry.
#[derive(Clone)]
pub(crate) struct VectorSlot {
    pub(crate) commands: Vec<usize>,
    pub(crate) vector: Arc<crate::scene::vector::Vector>,
    /// The paths and strokes as built, solid colours resolved: a transition's end point.
    pub(crate) values: Arc<crate::scene::vector::PathValues>,
    pub(crate) bounds: [f32; 4],
}

impl std::fmt::Debug for VectorSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VectorSlot({:?})", self.commands)
    }
}

/// Where a node's transitionable paint sits in `commands`, as the scene resolved it.
#[derive(Clone, Debug, Default)]
pub(crate) struct PaintStyle {
    pub(crate) glass_edge: Option<crate::scene::chrome_material::Edge>,
    /// The solid background rect.
    pub(crate) background: Option<usize>,
    pub(crate) gradient: bool,
    pub(crate) border: Option<usize>,
    /// Analytic shadow layers in authored order; `None` once a layer rasterized.
    pub(crate) shadows: Option<Vec<usize>>,
    pub(crate) ring: Option<RingSlot>,
    pub(crate) foreground: [u8; 4],
    pub(crate) own_color: bool,
    /// Text commands and the record whose inherited colour they paint.
    pub(crate) texts: Vec<(usize, usize)>,
    pub(crate) transform: Option<crate::scene::transform::StaticTransform>,
    pub(crate) corners: Option<[[f32; 2]; 4]>,
    pub(crate) radius: f32,
    /// Where a slider's parts sit in `commands`.
    pub(crate) slider: Option<crate::scene::slider::SliderPaint>,
    /// A `bg-clip-text` gradient and the box it was laid out in, for an animated position.
    pub(crate) text_gradient: Option<(Arc<crate::scene::gradient::BackgroundGradient>, [f32; 4])>,
    pub(crate) vector: Option<VectorSlot>,
}

/// Unscrolled geometry and shaped glyphs from one committed View render. The large tables are
/// shared with the layouts a rebind derives from it and copied only by the one that changes them.
#[derive(Clone)]
pub(crate) struct RetainedLayout {
    pub(crate) nodes: Arc<Vec<NodeSnapshot>>,
    /// Lookup from node identity to its index in `nodes`.
    pub(crate) identity_index: Arc<HashMap<crate::scene::node::Identity, usize>>,
    pub(crate) paint_styles: Arc<Vec<PaintStyle>>,
    pub(crate) commands: Arc<Vec<Paint>>,
    pub(crate) ranges: Vec<Range<usize>>,
    pub(crate) parents: Vec<Option<usize>>,
    /// Paint order: depth-first, siblings stably ordered by z-index.
    pub(crate) order: Vec<usize>,
    pub(crate) opacities: Vec<f32>,
    /// Static rotation and scale; translation is already in the geometry.
    pub(crate) transforms: Vec<Option<crate::scene::transform::StaticTransform>>,
    pub(crate) stickies: Vec<Option<crate::scene::sticky::Sticky>>,
    /// What each node's roles resolve on: its nearest surface.
    pub(crate) grounds: Vec<lingxia_theme::Role>,
    /// What each popover sits against; composition places it below or above.
    pub(crate) anchors: Vec<Option<crate::scene::anchor::Anchoring>>,
    /// The renderer's `editor_parts` this layout places part-anchored popovers by.
    pub(crate) editor_parts: HashMap<String, [[f32; 4]; 2]>,
    /// Insets at `anchor(center)`, resolved once their popover is placed.
    pub(crate) anchor_insets: Vec<Option<crate::scene::anchor::AnchorInset>>,
    /// The surface less the bars and keyboard over it: an anchored popover stays inside.
    pub(crate) unobscured: [f32; 4],
    pub(crate) backdrops: Vec<Option<(f32, f32)>>,
    pub(crate) glasses: Vec<Option<crate::scene::glass::ResolvedGlassMaterial>>,
    /// Whether the page's glass is drawn as glass.
    pub(crate) shows_glass: bool,
    pub(crate) glass_groups: Vec<Option<f32>>,
    pub(crate) masks: Vec<Option<Arc<Vec<crate::scene::mask::MaskLayer>>>>,
    pub(crate) blurs: Vec<f32>,
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) scale: f32,
    pub(crate) inputs: Arc<Vec<Option<InputLayout>>>,
    pub(crate) selectables: Vec<Option<Arc<SelectableText>>>,
    /// Behind selected text, resolved from the palette.
    pub(crate) selection_fill: [u8; 4],
    /// The frame's base fill: the page's floor, opaque.
    pub(crate) canvas: [u8; 4],
    /// Each node that roots a top-layer box (a dialog, a popover) that is shown.
    pub(crate) top_layer: Vec<bool>,
    /// The scope of the page's players, drawn or not.
    pub(crate) video_scope: u64,
}

impl RetainedLayout {
    /// This layout placing part-anchored popovers by `parts`.
    pub(crate) fn with_editor_parts(
        self: Arc<Self>,
        parts: &HashMap<String, [[f32; 4]; 2]>,
    ) -> Arc<Self> {
        if self.editor_parts == *parts {
            return self;
        }
        let mut next = Arc::unwrap_or_clone(self);
        next.editor_parts = parts.clone();
        Arc::new(next)
    }

    /// The drawing canvas `id` shows, its inks and its content box in points.
    pub(crate) fn canvas(
        &self,
        id: u64,
    ) -> Option<(
        &Arc<crate::scene::canvas::Drawing>,
        &Arc<crate::scene::canvas::Inks>,
        [f32; 4],
    )> {
        self.commands.iter().find_map(|paint| match paint {
            Paint::Canvas {
                id: shown,
                drawing,
                inks,
                bounds,
                ..
            } if *shown == id => Some((&drawing.0, inks, *bounds)),
            _ => None,
        })
    }

    /// `drawing`'s inks as canvas `id`'s node resolves them, and its content box.
    pub(crate) fn canvas_inks(
        &self,
        id: u64,
        drawing: &crate::scene::canvas::Drawing,
        palette: &crate::theme::Palette,
    ) -> Option<Result<CanvasInks, String>> {
        let (node, bounds) = self.ranges.iter().enumerate().find_map(|(node, range)| {
            range
                .clone()
                .find_map(|command| match &self.commands[command] {
                    Paint::Canvas {
                        id: shown, bounds, ..
                    } if *shown == id => Some((node, *bounds)),
                    _ => None,
                })
        })?;
        Some(
            self.node_inks(node, drawing, palette)
                .map(|inks| (inks, bounds)),
        )
    }

    /// As the scene resolved it: on the node's ground.
    fn node_inks(
        &self,
        node: usize,
        drawing: &crate::scene::canvas::Drawing,
        palette: &crate::theme::Palette,
    ) -> Result<Arc<crate::scene::canvas::Inks>, String> {
        let ground = self.grounds[node];
        let scoped = if crate::theme::redraws(ground) {
            palette.under(ground)
        } else {
            palette.clone()
        };
        let current = self.paint_styles[node].foreground;
        crate::scene::canvas::inks(drawing, current, |value: &str| scoped.resolve(value))
    }

    /// This layout with the canvases in `changed` showing their drawings from `store`. A drawing
    /// never moves a box, so nothing is laid out again.
    pub(crate) fn with_canvases(
        self: &Arc<Self>,
        changed: &std::collections::HashSet<u64>,
        store: &crate::scene::canvas::Store,
        palette: &crate::theme::Palette,
    ) -> Result<Arc<Self>, String> {
        let hits: Vec<(usize, usize)> = self
            .ranges
            .iter()
            .enumerate()
            .flat_map(|(node, range)| range.clone().map(move |command| (node, command)))
            .filter(|(_, command)| {
                matches!(&self.commands[*command], Paint::Canvas { id, .. } if changed.contains(id))
            })
            .collect();
        if hits.is_empty() {
            return Ok(Arc::clone(self));
        }
        let mut next = self.as_ref().clone();
        for (node, command) in hits {
            let Paint::Canvas { id, .. } = &next.commands[command] else {
                continue;
            };
            let fresh = store
                .get(*id)
                .cloned()
                .unwrap_or_else(crate::scene::canvas::Drawing::none);
            let fresh_inks = next.node_inks(node, &fresh, palette)?;
            if let Paint::Canvas { drawing, inks, .. } =
                &mut Arc::make_mut(&mut next.commands)[command]
            {
                *inks = fresh_inks;
                *drawing = crate::scene::canvas::Shared(fresh);
            }
        }
        Ok(Arc::new(next))
    }

    pub(crate) fn rebind(
        self: &Arc<Self>,
        before: &[Record],
        after: &[Record],
    ) -> Option<Arc<Self>> {
        if before.len() != after.len() || after.len() != self.nodes.len() {
            return None;
        }
        let mut moved = Vec::new();
        for (index, (old, new)) in before.iter().zip(after).enumerate() {
            if old.tag != new.tag
                || old.parent != new.parent
                || old.key != new.key
                || old.test_id != new.test_id
                || old.text != new.text
            {
                return None;
            }
            if crate::protocol::Fields::ptr_eq(&old.fields, &new.fields) {
                continue;
            }
            // Anchors affect scroll reconciliation; callback identities do not affect paint; a
            // transform moves and scales paint without laying anything out again.
            let kept = |(id, _): &&(usize, serde_json::Value)| {
                !matches!(
                    *id,
                    field::LIST_ANCHOR | field::LIST_SCROLL | field::TRANSFORM
                )
            };
            let mut a = old.fields.iter().filter(kept);
            let mut b = new.fields.iter().filter(kept);
            loop {
                match (a.next(), b.next()) {
                    (None, None) => break,
                    (Some(a), Some(b))
                        if a.0 == b.0
                            && (matches!(
                                a.0,
                                field::ON_CLICK
                                    | field::SCROLL_EDGE_ACTION
                                    | field::ON_INPUT
                                    | field::ON_SUBMIT
                                    | field::ON_CHECKED_CHANGE
                                    | field::ON_SLIDER_CHANGE
                                    | field::ON_IMAGE_LOAD
                                    | field::ON_IMAGE_ERROR
                                    | field::ON_LAYOUT
                            ) || a.1 == b.1) => {}
                    _ => return None,
                }
            }
            if old.get(field::TRANSFORM) != new.get(field::TRANSFORM) {
                moved.push(index);
            }
        }
        let mut next = self.as_ref().clone();
        if !moved.is_empty() {
            next.retransform(after, &moved)?;
        }
        // Callback handles change with each render; only a node whose handles did is copied.
        for (index, record) in after.iter().enumerate() {
            let handle = |id| {
                record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == id)
                    .and_then(|(_, value)| value.as_u64())
            };
            let node = &next.nodes[index];
            let on_click = node.on_click.map(|_| {
                handle(if matches!(record.tag, tag::CHECKBOX | tag::SWITCH) {
                    40
                } else {
                    8
                })
            });
            let input = node.input.as_ref().map(|_| (handle(26), handle(27)));
            let scroll_edge = node
                .scroll
                .as_ref()
                .map(|_| handle(field::SCROLL_EDGE_ACTION));
            let on_layout = node
                .on_layout
                .map(|_| handle(field::ON_LAYOUT).filter(|handle| *handle != 0));
            let range_change = node
                .range
                .as_ref()
                .filter(|range| range.on_change.is_some())
                .map(|_| handle(46));
            let same = on_click.is_none_or(|now| now == node.on_click)
                && input.is_none_or(|(on_input, on_submit)| {
                    node.input.as_ref().is_some_and(|input| {
                        input.on_input == on_input && input.on_submit == on_submit
                    })
                })
                && scroll_edge.is_none_or(|now| {
                    node.scroll
                        .as_ref()
                        .is_some_and(|scroll| scroll.on_scroll_edge == now)
                })
                && on_layout.is_none_or(|now| now == node.on_layout)
                && range_change.is_none_or(|now| {
                    node.range
                        .as_ref()
                        .is_some_and(|range| range.on_change == now)
                });
            if same {
                continue;
            }
            let node = &mut Arc::make_mut(&mut next.nodes)[index];
            if let Some(now) = on_click {
                node.on_click = now;
            }
            if let (Some((on_input, on_submit)), Some(input)) = (input, &mut node.input) {
                input.on_input = on_input;
                input.on_submit = on_submit;
            }
            if let (Some(now), Some(scroll)) = (scroll_edge, &mut node.scroll) {
                scroll.on_scroll_edge = now;
            }
            if let Some(now) = on_layout {
                node.on_layout = now;
            }
            if let (Some(now), Some(range)) = (range_change, &mut node.range) {
                range.on_change = now;
            }
        }
        Some(Arc::new(next))
    }
    /// Takes the new `transform` of each node in `changed` without laying out again: a scale is
    /// a paint affine at composition, and a translation moves the node's subtree, which one
    /// pass over `parents` shifts. `None` where only layout gives the right answer: a subtree
    /// holding an editor, scroll, slider or web view, a box from its children's union, a
    /// snap area, or a scale that hides or shows paint.
    fn retransform(&mut self, records: &[Record], changed: &[usize]) -> Option<()> {
        use crate::layout::style::is_contents;
        use crate::scene::transform::StaticTransform;
        let hidden = crate::layout::style::hidden(records);
        let nodes = Arc::make_mut(&mut self.nodes);
        let styles = Arc::make_mut(&mut self.paint_styles);
        let commands = Arc::make_mut(&mut self.commands);
        let mut shifts = vec![[0.0f32; 2]; nodes.len()];
        for &index in changed {
            let record = &records[index];
            let now = record
                .get(field::TRANSFORM)
                .map(StaticTransform::parse)
                .transpose()
                .ok()?;
            let was = styles[index].transform;
            if matches!(record.tag, tag::SPAN | tag::LINK)
                || was.is_some_and(|t| t.collapsed())
                || now.is_some_and(|t| t.collapsed())
            {
                return None;
            }
            let collapsed =
                std::iter::successors(Some(index), |&at| records[at].parent).any(|at| {
                    hidden[at]
                        || (at != index && styles[at].transform.is_some_and(|t| t.collapsed()))
                });
            let [_, _, w, h] = nodes[index].bounds;
            let offset =
                |t: Option<StaticTransform>| t.map(|t| t.translation([w, h])).unwrap_or_default();
            let ([wx, wy], [nx, ny]) = (offset(was), offset(now));
            shifts[index] = [nx - wx, ny - wy];
            styles[index].transform = now;
            self.transforms[index] = now.filter(|t| t.paints() && !collapsed);
        }
        let viewport = [
            0.0,
            0.0,
            f32::from(self.width) / self.scale,
            f32::from(self.height) / self.scale,
        ];
        for index in 0..nodes.len() {
            let inherited = self.parents[index].map_or([0.0; 2], |parent| shifts[parent]);
            let [dx, dy] = [
                shifts[index][0] + inherited[0],
                shifts[index][1] + inherited[1],
            ];
            shifts[index] = [dx, dy];
            if inherited != [0.0; 2]
                && let Some(sticky) = &mut self.stickies[index]
                && let Some(container) = &mut sticky.container
            {
                container[0] += inherited[0];
                container[1] += inherited[1];
            }
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            let record = &records[index];
            let node = &mut nodes[index];
            if node.input.is_some()
                || node.scroll.is_some()
                || node.range.is_some()
                || node.webview.is_some()
                || self.inputs[index].is_some()
                || self.anchor_insets[index].is_some()
                || record.get(field::SNAP_ALIGN).is_some()
                || is_contents(record)
                || record
                    .parent
                    .is_some_and(|parent| is_contents(&records[parent]))
            {
                return None;
            }
            let at = |b: &mut [f32; 4]| {
                b[0] += dx;
                b[1] += dy;
            };
            at(&mut node.bounds);
            node.visible_bounds = crate::scene::node::intersect(node.bounds, viewport);
            node.hit_rects.iter_mut().for_each(at);
            if let Some(clip) = &mut node.content_clip {
                at(&mut clip.bounds);
            }
            if let Some(bounds) = &mut node.control_bounds {
                at(bounds);
            }
            if let Some(selectable) = &mut self.selectables[index] {
                let selectable = Arc::make_mut(selectable);
                selectable.origin[0] += dx;
                selectable.origin[1] += dy;
                at(&mut selectable.content);
            }
            let style = &mut styles[index];
            let text_brush = style.text_gradient.as_mut().map(|(gradient, bounds)| {
                at(bounds);
                Arc::new(gradient.brush(*bounds))
            });
            let move_by = Affine::translate((f64::from(dx), f64::from(dy)));
            let reshaped = style.vector.is_some();
            for paint in &mut commands[self.ranges[index].clone()] {
                match paint {
                    Paint::Rect { bounds, .. }
                    | Paint::Border { bounds, .. }
                    | Paint::Shadow { bounds, .. }
                    | Paint::Gradient { bounds, .. }
                    | Paint::Image { bounds, .. }
                    | Paint::Video { bounds, .. }
                    | Paint::WebHole { bounds, .. } => at(bounds),
                    Paint::RasterShadow { raster } => at(&mut raster.bounds),
                    Paint::Canvas { origin, bounds, .. } => {
                        origin[0] += dx;
                        origin[1] += dy;
                        at(bounds);
                    }
                    Paint::Stroke { points, .. } => points.iter_mut().for_each(|point| {
                        point[0] += dx;
                        point[1] += dy;
                    }),
                    Paint::Vector {
                        path,
                        gradient,
                        bounds,
                        ..
                    } => {
                        at(bounds);
                        if !reshaped {
                            *path = Arc::new(move_by * path.as_ref().clone());
                            if let Some(brush) = gradient {
                                *brush = Arc::new(brush.then(move_by));
                            }
                        }
                    }
                    Paint::Text {
                        glyphs,
                        ink,
                        gradient,
                        ..
                    } => {
                        for glyph in glyphs.iter_mut() {
                            glyph.x += dx;
                            glyph.y += dy;
                        }
                        if let Some(ink) = ink {
                            at(ink);
                        }
                        if let Some(brush) = gradient {
                            *brush = match &text_brush {
                                Some(fresh) => fresh.clone(),
                                None => Arc::new(brush.then(move_by)),
                            };
                        }
                    }
                    // Layers open at composition, never inside a node's own paint.
                    Paint::Transform(_)
                    | Paint::Clip(_)
                    | Paint::PopClip
                    | Paint::Opacity { .. }
                    | Paint::PopOpacity
                    | Paint::Backdrop { .. }
                    | Paint::PopBackdrop
                    | Paint::Mask { .. }
                    | Paint::PopMask(_)
                    | Paint::Blur { .. }
                    | Paint::PopBlur => return None,
                }
            }
            // Shapes resolve again at the new box, as layout resolves them.
            if let Some(slot) = &mut style.vector {
                at(&mut slot.bounds);
                let (shapes, _) = slot.vector.resolved_shapes(slot.bounds).ok()?;
                if shapes.len() != slot.commands.len() {
                    return None;
                }
                for ((path, tint), &command) in shapes.into_iter().zip(&slot.commands) {
                    if let Paint::Vector {
                        path: painted,
                        gradient,
                        ..
                    } = &mut commands[command]
                    {
                        *painted = Arc::new(path);
                        if let crate::scene::vector::Tint::Gradient(brush) = tint {
                            *gradient = Some(brush);
                        }
                    }
                }
            }
        }
        Some(())
    }

    /// Nodes whose subtree holds an editor, scroll or slider and so cannot take a paint affine.
    /// They still move: composition translates them.
    pub(crate) fn transform_blocked(&self) -> Vec<bool> {
        let mut blocked: Vec<bool> = self
            .nodes
            .iter()
            .map(|node| node.input.is_some() || node.scroll.is_some() || node.range.is_some())
            .collect();
        for index in (0..blocked.len()).rev() {
            if let Some(parent) = self.parents[index].filter(|p| *p < index) {
                blocked[parent] |= blocked[index];
            }
        }
        blocked
    }

    /// This layout with each exit ghost's subtree, copied from the layout it was last committed
    /// in, grafted under its nearest surviving ancestor: it scrolls with that ancestor's
    /// scrollers and is clipped by its clip chain. Ghosts take no input and no semantics.
    pub(crate) fn with_ghosts(
        self: &Arc<Self>,
        ghosts: &[(
            crate::scene::node::Identity,
            crate::animation::transition::Origin,
        )],
    ) -> Arc<Self> {
        let mut next = (**self).clone();
        // As they were painted: a leaving dialog stays above its scrim.
        let mut ghosts: Vec<_> = ghosts.iter().collect();
        ghosts.sort_by_cached_key(|(_, origin)| {
            let crate::animation::transition::Origin(old, root) = origin;
            old.order.iter().position(|index| index == root)
        });
        for (identity, crate::animation::transition::Origin(old, root)) in ghosts {
            let root = *root;
            if old
                .nodes
                .get(root)
                .is_none_or(|node| &node.identity != identity)
                || next.identity_index.contains_key(identity)
            {
                continue;
            }
            // Preorder: a subtree is the run of nodes whose parent chain reaches the root.
            let mut members = vec![root];
            for (index, parent) in old
                .parents
                .iter()
                .enumerate()
                .take(old.nodes.len())
                .skip(root + 1)
            {
                match *parent {
                    Some(parent) if members.contains(&parent) => members.push(index),
                    _ => break,
                }
            }
            let anchor = std::iter::successors(old.parents[root], |&p| old.parents[p])
                .find_map(|p| next.identity_index.get(&old.nodes[p].identity).copied());
            // The exit style sits on the panel, inside the layer box that is gone.
            let lifted =
                std::iter::successors(Some(root), |&p| old.parents[p]).any(|p| old.top_layer[p]);
            let base = next.nodes.len();
            let place = |old_index: usize| {
                members
                    .iter()
                    .position(|&m| m == old_index)
                    .map(|k| base + k)
            };
            for &index in &members {
                let mut node = old.nodes[index].clone();
                node.test_id.clear();
                node.data = None;
                node.on_click = None;
                node.accessibility_hidden = Some(true);
                node.unspoken = true;
                node.selectable = None;
                node.text_selection = None;
                node.input = None;
                node.select = None;
                node.range = None;
                node.webview = None;
                node.scroll_parent = None;
                if let Some(drag) = node.drag.as_mut() {
                    drag.ghost = true;
                }
                node.reorder = None;
                node.reorder_handle = false;
                let new_index = next.nodes.len();
                Arc::make_mut(&mut next.identity_index)
                    .entry(node.identity.clone())
                    .or_insert(new_index);
                Arc::make_mut(&mut next.nodes).push(node);
                let start = next.commands.len();
                let shift = |command: usize| command + start - old.ranges[index].start;
                Arc::make_mut(&mut next.commands).extend(
                    old.commands[old.ranges[index].clone()]
                        .iter()
                        .cloned()
                        .map(|cmd| match cmd {
                            Paint::WebHole {
                                key,
                                picture,
                                bounds,
                                radius,
                                corners,
                                ..
                            } => Paint::WebHole {
                                key,
                                picture,
                                bounds,
                                radius,
                                corners,
                                degraded: true,
                            },
                            other => other,
                        }),
                );
                next.ranges.push(start..next.commands.len());
                let mut style = old.paint_styles[index].clone();
                style.background = style.background.map(shift);
                style.border = style.border.map(shift);
                style.shadows = style
                    .shadows
                    .map(|layers| layers.into_iter().map(shift).collect());
                if let Some(ring) = &mut style.ring {
                    ring.commands = shift(ring.commands.start)..shift(ring.commands.end);
                }
                if let Some(vector) = &mut style.vector {
                    vector
                        .commands
                        .iter_mut()
                        .for_each(|command| *command = shift(*command));
                }
                style.texts = style
                    .texts
                    .into_iter()
                    .filter_map(|(command, record)| Some((shift(command), place(record)?)))
                    .collect();
                Arc::make_mut(&mut next.paint_styles).push(style);
                next.parents.push(if index == root {
                    anchor
                } else {
                    old.parents[index].and_then(place)
                });
                next.opacities.push(old.opacities[index]);
                next.transforms.push(old.transforms[index]);
                next.stickies.push(None);
                next.grounds.push(old.grounds[index]);
                // A departing popover still needs its invoker for placement
                // and the scale pivot. The invoker is looked up by stable identity.
                next.anchors.push(old.anchors[index].clone());
                next.anchor_insets
                    .push(old.anchor_insets[index].and_then(|mut inset| {
                        inset.popover = place(inset.popover)?;
                        Some(inset)
                    }));
                next.backdrops.push(old.backdrops[index]);
                next.glasses.push(old.glasses.get(index).copied().flatten());
                next.glass_groups
                    .push(old.glass_groups.get(index).copied().flatten());
                next.masks.push(old.masks[index].clone());
                next.blurs.push(old.blurs[index]);
                Arc::make_mut(&mut next.inputs).push(None);
                next.selectables.push(None);
                // An exiting dialog still owns the top layer until its exit ends.
                next.top_layer.push(index == root && lifted);
            }
            // Painted right after the anchor's subtree, so above its other children.
            let added: Vec<usize> = (base..next.nodes.len()).collect();
            let at = match anchor {
                Some(anchor) => {
                    let mut end = next
                        .order
                        .iter()
                        .position(|&i| i == anchor)
                        .map_or(next.order.len(), |p| p + 1);
                    while end < next.order.len() && next.descends(next.order[end], anchor) {
                        end += 1;
                    }
                    end
                }
                None => next.order.len(),
            };
            next.order.splice(at..at, added);
        }
        Arc::new(next)
    }

    /// Glass on `index` that lies on the glass `owner` draws; with `merged`, that one surface is
    /// the glass of `owner`'s children.
    fn glass_on_glass(
        &self,
        index: usize,
        owner: usize,
        merged: bool,
    ) -> Option<crate::scene::glass::ResolvedGlassMaterial> {
        let shape = merged && self.parents[index] == Some(owner);
        self.glasses
            .get(index)
            .copied()
            .flatten()
            .filter(|_| index != owner && !shape)
    }

    // A filled button on a toolbar owns its own contrast.
    fn ink_reaches(&self, index: usize, owner: usize, merged: bool) -> bool {
        for i in std::iter::successors(Some(index), |&i| self.parents[i]) {
            let style = &self.paint_styles[i];
            if self
                .glass_on_glass(i, owner, merged)
                .is_some_and(|glass| glass.on_glass(self.shows_glass).0[3] == 255)
                || style.gradient
                || matches!(
                    style.background.and_then(|slot| self.commands.get(slot)),
                    Some(Paint::Rect {
                        color: [_, _, _, 255],
                        ..
                    })
                )
            {
                return false;
            }
            if i == owner {
                return true;
            }
        }
        false
    }

    /// The one surface the glass children of group `group` can share, and their shapes; `None`
    /// leaves each its own: they differ in material or ink, one is fading or turned, or they are
    /// more than a surface holds.
    fn shared_glass(
        &self,
        group: usize,
        translation: [f32; 2],
        visuals: &std::collections::BTreeMap<
            crate::scene::node::Identity,
            crate::animation::Visual,
        >,
        (order, z_of): (&[usize], &[usize]),
    ) -> Option<(
        crate::scene::glass::ResolvedGlassMaterial,
        Vec<crate::scene::glass::GlassShape>,
    )> {
        let mut shapes = Vec::new();
        let mut shared = None;
        let mut ink = crate::scene::glass::Foreground::default();
        for (index, node) in self.nodes.iter().enumerate() {
            let Some(material) = self.glasses.get(index).copied().flatten() else {
                continue;
            };
            if self.parents[index] != Some(group) {
                continue;
            }
            // Children compose after their parent: read their own opacity.
            let visual = visuals.get(&*node.identity);
            let alpha = visual
                .and_then(|v| v.opacity.or(v.transition.opacity))
                .unwrap_or(f64::from(self.opacities[index]));
            if alpha <= 0.0 {
                continue;
            }
            if alpha < 1.0
                || shapes.len() == crate::scene::glass::MAX_GLASS_SHAPES
                || shared.is_some_and(|first| first != material)
            {
                return None;
            }
            shared = Some(material);
            // One surface cannot guard white and dark labels both.
            for &part in order[z_of[index]..]
                .iter()
                .take_while(|&&part| descends_from(&self.parents, part, index))
            {
                if self.ink_reaches(part, index, false) {
                    ink.collect(&self.commands[self.ranges[part].clone()]);
                }
            }
            if ink.mixed() {
                return None;
            }
            let mut bounds = node.bounds;
            bounds[0] -= translation[0];
            bounds[1] -= translation[1];
            if let Some([dw, dh]) = visual.and_then(|v| v.transition.size) {
                bounds[2] = (bounds[2] + dw as f32).max(0.0);
                bounds[3] = (bounds[3] + dh as f32).max(0.0);
            }
            let mut matrix = Affine::IDENTITY;
            if let Some(transform) = visual.and_then(|v| v.transition.transform) {
                let laid = self.paint_styles[index]
                    .transform
                    .map(|t| t.translation([bounds[2], bounds[3]]))
                    .unwrap_or_default();
                matrix = transform.matrix(bounds.map(f64::from), laid.map(f64::from));
            } else if let Some(transform) = self.transforms[index] {
                matrix = transform.matrix(bounds);
            }
            if let Some(Ok(keyframes)) = visual.map(|v| v.matrix_in(bounds.map(f64::from))) {
                matrix *= keyframes;
            }
            let clip = ClipSnapshot {
                bounds,
                radius: node.radius,
                radii: visual
                    .and_then(|v| v.transition.glass_radii)
                    .map(|radii| radii.map(|r| [r; 2]))
                    .or(node.radii),
                transform: None,
            };
            let placed = transformed_clip(clip, matrix).ok()?;
            if placed.transform.is_some() {
                return None;
            }
            shapes.push(crate::scene::glass::GlassShape::from_clip(placed));
        }
        shared
            .filter(|_| !shapes.is_empty())
            .map(|material| (material, shapes))
    }

    fn descends(&self, mut index: usize, ancestor: usize) -> bool {
        while let Some(parent) = self.parents[index] {
            if parent == ancestor {
                return true;
            }
            index = parent;
        }
        false
    }

    /// The node's transitionable paint values after state variants.
    pub(crate) fn resolved(
        &self,
        index: usize,
        blocked: bool,
    ) -> crate::animation::transition::Resolved {
        let style = &self.paint_styles[index];
        let [x, y, w, h] = self.nodes[index].bounds;
        let moved = style
            .transform
            .map(|t| t.translation([w, h]))
            .unwrap_or_default();
        let painted = |command: usize| match &self.commands[command] {
            Paint::Rect { color, .. } | Paint::Border { color, .. } => *color,
            _ => [0; 4],
        };
        crate::animation::transition::Resolved {
            glass: None,
            opacity: f64::from(self.opacities[index]),
            // A live subtree carries only its translation, which composition applies.
            transform: Some(
                style
                    .transform
                    .map(|t| t.decomposed([w, h]))
                    .unwrap_or_default(),
            )
            .map(|t| if blocked { translation_of(t) } else { t }),
            translate_only: blocked,
            background: (!style.gradient).then(|| style.background.map(painted).unwrap_or([0; 4])),
            foreground: style.foreground,
            border: style.border.map(painted),
            shadows: style.shadows.as_ref().map(|layers| {
                layers
                    .iter()
                    .filter_map(|&command| match &self.commands[command] {
                        Paint::Shadow { shadow, color, .. } => {
                            Some(crate::animation::transition::ShadowLayer {
                                offset: [f64::from(shadow.offset_x), f64::from(shadow.offset_y)],
                                blur: f64::from(shadow.blur),
                                spread: f64::from(shadow.spread),
                                color: *color,
                            })
                        }
                        _ => None,
                    })
                    .collect()
            }),
            ring: style.ring.as_ref().map(|ring| ring.value),
            position: Some([f64::from(x - moved[0]), f64::from(y - moved[1])]),
            size: Some([f64::from(w), f64::from(h)]),
            parts: style
                .slider
                .as_ref()
                .map(|slider| slider.values(&self.commands)),
            paths: style.vector.as_ref().map(|slot| slot.values.clone()),
        }
    }

    pub(crate) fn compose(
        self: &Arc<Self>,
        offsets: &HashMap<String, f32>,
    ) -> Result<DisplayList, String> {
        self.compose_animated(offsets, &Default::default())
    }

    pub(crate) fn compose_animated(
        self: &Arc<Self>,
        offsets: &HashMap<String, f32>,
        visuals: &std::collections::BTreeMap<
            crate::scene::node::Identity,
            crate::animation::Visual,
        >,
    ) -> Result<DisplayList, String> {
        self.compose_keyframed(offsets, visuals, &Default::default())
    }

    /// `keyframed` nodes run their keyframes only while their rest box, widened by how far the
    /// keyframes can carry it, meets the screen; otherwise they paint without them.
    pub(crate) fn compose_keyframed(
        self: &Arc<Self>,
        offsets: &HashMap<String, f32>,
        visuals: &std::collections::BTreeMap<
            crate::scene::node::Identity,
            crate::animation::Visual,
        >,
        keyframed: &std::collections::BTreeMap<
            crate::scene::node::Identity,
            crate::animation::Reach,
        >,
    ) -> Result<DisplayList, String> {
        #[cfg(test)]
        COMPOSES.with(|count| count.set(count.get() + 1));
        if offsets.values().any(|offset| !offset.is_finite()) {
            return Err("VIEW_SCROLL: non-finite offset".into());
        }
        if visuals
            .keys()
            .any(|id| !self.identity_index.contains_key(id))
        {
            return Err("VIEW_ANIMATION: visual identity missing from layout".into());
        }
        let animated = !visuals.is_empty() || self.transforms.iter().any(Option::is_some);
        let count = self.nodes.len();
        // A subtree holding an editor, scroll or slider moves by composition, so its live parts follow.
        let blocked = (!visuals.is_empty()).then(|| self.transform_blocked());
        // Animations only paint: popover sides, list windows and what is on screen are taken
        // from where layout puts each node at rest, in the same pass.
        let tracked = !visuals.is_empty() || !keyframed.is_empty();
        let rest_len = if tracked { count } else { 0 };
        let mut extras: Vec<[f32; 2]> = vec![[0.0; 2]; rest_len];
        let mut rest_matrices: Vec<Affine> = vec![Affine::IDENTITY; rest_len];
        let mut rest_world: Vec<[f32; 4]> = vec![[0.0; 4]; rest_len];
        let mut rest: Vec<[[f32; 4]; 3]> = vec![[[0.0; 4]; 3]; rest_len];
        let at_rest = |mut rect: [f32; 4], by: [f32; 2]| {
            rect[0] += by[0];
            rect[1] += by[1];
            rect
        };
        let mut transforms: Vec<Affine> = vec![Affine::IDENTITY; count];
        let viewport = [
            0.0,
            0.0,
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        ];
        let mut nodes = Vec::clone(&self.nodes);
        let mut translations: Vec<[f32; 2]> = vec![[0.0; 2]; count];
        let mut flipped = HashMap::new();
        let mut popover_caps = HashMap::new();
        let mut popover_short = Vec::new();
        // The centre of each placed popover's anchor, for `anchor(center)` insets inside it.
        let mut anchor_centres: Vec<Option<[f32; 2]>> = vec![None; count];
        let mut clips = vec![[0.0f32; 4]; count];
        let mut commands = Vec::new();
        let mut inks = HashMap::<usize, crate::scene::glass::Foreground>::new();
        let mut washes = Vec::new();
        let mut rounded: Vec<Vec<ClipSnapshot>> = vec![Vec::new(); count];
        let mut snapshot_clips: Vec<Vec<ClipSnapshot>> = if animated {
            vec![Vec::new(); count]
        } else {
            Vec::new()
        };
        let mut active_layers: Vec<Paint> = Vec::new();
        let mut blurred = 0;
        let mut child_layers: Vec<Vec<Paint>> = vec![Vec::new(); count];
        // Fully transparent, itself or through an ancestor: laid out, hit-tested and read by
        // semantics, but nothing of it is drawn or composited.
        let mut unseen = vec![false; count];
        let mut shown = vec![1.0f32; count];
        let mut painted = Vec::new();
        let mut holds_webview = false;
        let mut input_paints = Vec::new();
        let mut selectable_paints = Vec::new();
        let mut unseen_media = Vec::new();
        // A transitioning text colour reaches descendants that inherit it.
        let mut foregrounds: Vec<Option<[u8; 4]>> = vec![None; count];
        if !visuals.is_empty() {
            for index in 0..count {
                let own = visuals
                    .get(&*self.nodes[index].identity)
                    .and_then(|v| v.transition.foreground);
                foregrounds[index] = own.or_else(|| {
                    if self.paint_styles[index].own_color {
                        None
                    } else {
                        self.parents[index]
                            .filter(|p| *p < index)
                            .and_then(|p| foregrounds[p])
                    }
                });
            }
        }
        // Outermost animated subtrees become self-contained command spans: they open from
        // and close back to the parent's layers, so everything outside them is unchanged
        // between animation frames.
        let mut subtree_end = vec![0usize; count];
        let mut spans = Vec::new();
        let mut open: Option<(usize, usize, usize)> = None;
        let mut chrome_slots = false;
        // A drag element off its resting point moves every frame: its subtree is a span too, as
        // is a reorder child input moved.
        let reorder_axis = |index: usize| {
            self.parents[index]
                .and_then(|parent| self.nodes[parent].reorder.as_ref())
                .map(|reorder| reorder.axis)
        };
        let reordered = |index: usize| {
            reorder_axis(index).and_then(|_| {
                offsets
                    .get(&crate::scene::node::ReorderSnapshot::key(
                        &self.nodes[index].identity,
                    ))
                    .copied()
            })
        };
        let lifted = |index: usize| {
            reorder_axis(index).is_some()
                && offsets.contains_key(&crate::scene::node::ReorderSnapshot::lift_key(
                    &self.nodes[index].identity,
                ))
        };
        let dragged: Vec<bool> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                node.drag.as_ref().is_some_and(|drag| {
                    offsets
                        .get(&crate::scene::node::DragSnapshot::key(&node.identity))
                        .is_some_and(|at| *at != drag.rest())
                }) || reordered(index).is_some_and(|at| at != 0.0)
                    || lifted(index)
            })
            .collect();
        let mut order = std::borrow::Cow::Borrowed(&self.order);
        if !visuals.is_empty() || dragged.contains(&true) {
            let mut sizes = vec![1usize; count];
            for index in (0..count).rev() {
                if let Some(parent) = self.parents[index].filter(|p| *p < index) {
                    sizes[parent] += sizes[index];
                }
            }
            // A lifted reorder child paints after its siblings, so it slides over them.
            if let Some(child) = (0..count).find(|index| lifted(*index))
                && let Some(parent) = self.parents[child]
                && let Some(at) = self.order.iter().position(|index| *index == child)
                && let Some(from) = self.order.iter().position(|index| *index == parent)
            {
                let end = from + sizes[parent];
                let block = at..at + sizes[child];
                if block.end <= end
                    && self.order[block.clone()]
                        .iter()
                        .all(|index| descends_from(&self.parents, *index, child))
                {
                    let raised = order.to_mut();
                    let moved: Vec<usize> = raised.drain(block.clone()).collect();
                    let at = end - moved.len();
                    raised.splice(at..at, moved);
                }
            }
            for (position, &index) in order.iter().enumerate() {
                subtree_end[index] = position + sizes[index];
            }
        }
        let mut top_root_of = vec![None; self.nodes.len()];
        for idx in 0..self.nodes.len() {
            top_root_of[idx] = if self.top_layer[idx] {
                Some(idx)
            } else {
                self.parents[idx].and_then(|p| top_root_of[p])
            };
        }
        let mut z_of = vec![0usize; self.nodes.len()];
        for (pos, &idx) in order.iter().enumerate() {
            z_of[idx] = pos;
        }
        let highest_modal_top_z = (0..self.nodes.len())
            .filter(|&idx| self.nodes[idx].drag_scrim || self.nodes[idx].modal)
            .filter_map(|idx| top_root_of[idx].map(|r| z_of[r]))
            .max();
        let close = |commands: &mut Vec<Paint>,
                     active_layers: &mut Vec<Paint>,
                     child_layers: &[Vec<Paint>],
                     spans: &mut Vec<AnimatedSpan>,
                     (root, start, _): (usize, usize, usize)| {
            let parent_layers = self.parents[root]
                .map(|p| child_layers[p].clone())
                .unwrap_or_default();
            sync_layers(commands, active_layers, parent_layers.clone());
            // A span clipped out this frame stays, empty: it keeps the static runs around it apart.
            spans.push(AnimatedSpan {
                identity: self.nodes[root].identity.to_string(),
                commands: start..commands.len(),
            });
            commands.push(Paint::Transform(last_transform(&parent_layers)));
        };
        for (position, &index) in order.iter().enumerate() {
            if let Some(span) = open.filter(|(_, _, end)| position >= *end) {
                close(
                    &mut commands,
                    &mut active_layers,
                    &child_layers,
                    &mut spans,
                    span,
                );
                open = None;
            }
            // The host's bar snapshots sit under the top layer, outside every page layer.
            if self.top_layer[index] && !chrome_slots {
                chrome_slots = true;
                sync_layers(&mut commands, &mut active_layers, Vec::new());
                commands.extend(crate::scene::display::ChromeEdge::ALL.map(|edge| edge.slot()));
            }
            let parent = self.parents[index];
            if open.is_none()
                && (dragged[index] || visuals.contains_key(&*self.nodes[index].identity))
            {
                let parent_layers = parent.map(|p| child_layers[p].clone()).unwrap_or_default();
                sync_layers(&mut commands, &mut active_layers, parent_layers);
                open = Some((index, commands.len(), subtree_end[index]));
            }
            let mut translation = parent.map(|p| translations[p]).unwrap_or([0.0; 2]);
            // How far animation moved this node from rest, as `translation` counts it.
            let mut extra = parent
                .and_then(|p| extras.get(p).copied())
                .unwrap_or_default();
            if let Some(sticky) = &self.stickies[index] {
                // Each axis's scroll is composed already; its content box is that axis's viewport.
                let viewports = sticky.scroll.map(|scroll| {
                    let scroll = &nodes[scroll?];
                    let insets = scroll
                        .scroll
                        .as_ref()
                        .map(|s| s.content_insets)
                        .unwrap_or_default();
                    Some(snap_to_pixels(
                        [
                            scroll.bounds[0] + insets[3],
                            scroll.bounds[1] + insets[0],
                            (scroll.bounds[2] - insets[1] - insets[3]).max(0.0),
                            (scroll.bounds[3] - insets[0] - insets[2]).max(0.0),
                        ],
                        self.scale,
                    ))
                });
                let mut natural = self.nodes[index].bounds;
                natural[0] -= translation[0];
                natural[1] -= translation[1];
                let container = sticky.container.map(|mut c| {
                    c[0] -= translation[0];
                    c[1] -= translation[1];
                    c
                });
                let [dx, dy] = sticky.shift(natural, viewports, container);
                translation = [translation[0] - dx, translation[1] - dy];
            }
            let mut invoker = None;
            if let Some(crate::scene::anchor::Anchoring {
                target: anchor,
                area,
                margin,
                part,
            }) = &self.anchors[index]
                && let Some(&target) = self.identity_index.get(anchor.as_str())
            {
                // The target is composed already: it precedes the popover in paint order.
                let mut natural = self.nodes[index].bounds;
                // A translate moves the placed popover, as a transform does after layout.
                let [tx, ty] = self.paint_styles[index]
                    .transform
                    .map(|t| t.translation([natural[2], natural[3]]))
                    .unwrap_or_default();
                natural[0] -= translation[0] + tx;
                natural[1] -= translation[1] + ty;
                // An editor's caret or selection, where it shows; else the editor itself.
                let target_extra = extras.get(target).copied().unwrap_or_default();
                let target_box = part
                    .and_then(|part| {
                        let local = self.editor_parts.get(anchor)?[part as usize];
                        let at = nodes[target].bounds;
                        Some([at[0] + local[0], at[1] + local[1], local[2], local[3]])
                    })
                    .unwrap_or_else(|| anchor_box(&nodes, target));
                if part.is_none() {
                    let source = &nodes[target];
                    invoker = Some((
                        target_box[2].min(target_box[3]),
                        source.radii.unwrap_or([[source.radius; 2]; 4]),
                    ));
                }
                anchor_centres[index] = Some([
                    target_box[0] + target_box[2] / 2.0,
                    target_box[1] + target_box[3] / 2.0,
                ]);
                // Capped earlier, it scrolls: its content's height is what it wants.
                let wanted = natural[3]
                    + self.nodes[index]
                        .scroll
                        .as_ref()
                        .map_or(0.0, |scroll| scroll.max_offset);
                let crate::scene::anchor::Placement {
                    shift: [dx, dy],
                    side,
                    cap,
                } = crate::scene::anchor::place(
                    at_rest(natural, extra),
                    wanted,
                    at_rest(target_box, target_extra),
                    self.unobscured,
                    *area,
                    *margin,
                );
                if let Some(cap) = cap.map(|room| self.peeking_cap(index, room)) {
                    let identity = self.nodes[index].identity.to_string();
                    if cap < crate::scene::anchor::MIN_ROOM {
                        popover_short.push((
                            identity.clone(),
                            nodes[target].scroll_parent.clone(),
                            crate::scene::anchor::room_rect(
                                at_rest(target_box, target_extra),
                                side,
                            ),
                        ));
                    }
                    popover_caps.insert(identity, cap);
                }
                if side != area.side {
                    flipped.insert(self.nodes[index].identity.to_string(), area.logical(side));
                }
                // Placed at rest, it then follows its anchor's animation.
                translation = [
                    translation[0] - dx - extra[0] + target_extra[0],
                    translation[1] - dy - extra[1] + target_extra[1],
                ];
                extra = target_extra;
            }
            if let Some(inset) = &self.anchor_insets[index]
                && let Some(centre) = anchor_centres[inset.popover]
            {
                // The popover is composed already: it is an ancestor.
                let popover = &nodes[inset.popover];
                let radius = popover.radii.map_or(popover.radius, |radii| {
                    radii
                        .iter()
                        .flatten()
                        .fold(popover.radius, |a, b| a.max(*b))
                });
                translation = inset.resolve(
                    self.nodes[index].bounds,
                    translation,
                    centre,
                    popover.bounds,
                    radius,
                );
            }
            // A drag element sits at its offset, its whole subtree with it.
            if let Some(drag) = &self.nodes[index].drag {
                let at = offsets
                    .get(&crate::scene::node::DragSnapshot::key(
                        &self.nodes[index].identity,
                    ))
                    .copied()
                    .unwrap_or_else(|| drag.rest());
                // The page's box, not the surface: on phones the surface also spans the system bars.
                let page = self.nodes.first().map_or(viewport, |root| root.bounds);
                let laid = shifted(self.nodes[index].bounds, translation, None);
                let hides = drag
                    .points
                    .iter()
                    .map(|point| {
                        !overlaps(shifted(laid, [0.0; 2], Some((drag.axis, *point))), page)
                    })
                    .collect();
                let (least, greatest) = drag.range();
                let side = |point| {
                    let at = shifted(laid, [0.0; 2], Some((drag.axis, point)));
                    let axis = drag.axis.index();
                    let end = page[axis] + page[axis + 2];
                    (at[axis] - page[axis], at[axis] + at[axis + 2] - end)
                };
                // Flush, or past the edge: a pull inwards would lift the element off it.
                let flush = [
                    side(least).1.abs() < 0.5 && side(least).0 > -0.5,
                    side(greatest).0.abs() < 0.5 && side(greatest).1 < 0.5,
                ];
                if let Some(composed) = nodes[index].drag.as_mut() {
                    composed.hides = hides;
                    composed.stops = flush;
                }
                translation[drag.axis.index()] -= at;
            }
            if let (Some(axis), Some(at)) = (reorder_axis(index), reordered(index)) {
                translation[axis.index()] -= at;
            }
            let composed = blocked.as_ref().is_some_and(|blocked| blocked[index]);
            if composed
                && let Some(moved) = visuals
                    .get(&*self.nodes[index].identity)
                    .and_then(|visual| visual.transition.transform)
            {
                let [_, _, w, h] = self.nodes[index].bounds;
                let laid_out = self.paint_styles[index]
                    .transform
                    .map(|t| t.translation([w, h]))
                    .unwrap_or_default();
                let moved = [
                    (moved.translate[0] - f64::from(laid_out[0])) as f32,
                    (moved.translate[1] - f64::from(laid_out[1])) as f32,
                ];
                translation = [translation[0] - moved[0], translation[1] - moved[1]];
                extra = [extra[0] - moved[0], extra[1] - moved[1]];
            }
            // The target is composed already: the page precedes the top layer in paint order.
            let hole = self.nodes[index].spotlight.as_ref().and_then(|spotlight| {
                let &target = self.identity_index.get(spotlight.target.as_str())?;
                let shown = intersect(anchor_box(&nodes, target), nodes[target].visible_bounds);
                (shown[2] > 0.0 && shown[3] > 0.0).then(|| {
                    let pad = spotlight.padding;
                    // Corners concentric with the target's own.
                    ClipSnapshot {
                        bounds: [
                            shown[0] - pad,
                            shown[1] - pad,
                            shown[2] + 2.0 * pad,
                            shown[3] + 2.0 * pad,
                        ],
                        radius: nodes[target].radius + pad,
                        radii: nodes[target]
                            .radii
                            .map(|radii| radii.map(|[x, y]| [x + pad, y + pad])),
                        transform: None,
                    }
                })
            });
            let node = &mut nodes[index];
            if let Some(spotlight) = &mut node.spotlight {
                spotlight.hole = hole;
            }
            node.order = position as u32;
            let mut desired = parent.map(|p| child_layers[p].clone()).unwrap_or_default();
            let world_clip = parent.map(|p| clips[p]).unwrap_or(viewport);
            node.bounds[0] -= translation[0];
            node.bounds[1] -= translation[1];
            if let Some(content) = &mut node.content_clip {
                content.bounds[0] -= translation[0];
                content.bounds[1] -= translation[1];
                // A scroll's edge meets the headers pinned to it on one device-pixel row,
                // so no antialiased half row lets content behind them through.
                if node.scroll.is_some() {
                    content.bounds = snap_to_pixels(content.bounds, self.scale);
                }
            }
            if let Some(control) = &mut node.control_bounds {
                control[0] -= translation[0];
                control[1] -= translation[1];
            }
            for rect in &mut node.hit_rects {
                rect[0] -= translation[0];
                rect[1] -= translation[1];
            }
            let reached = if tracked {
                let bounds = at_rest(node.bounds, extra);
                let inherited = parent.map_or(Affine::IDENTITY, |p| rest_matrices[p]);
                let matrix = match self.transforms[index] {
                    Some(transform) => {
                        checked_paint_transform(inherited * transform.matrix(bounds))
                            .unwrap_or(inherited)
                    }
                    None => inherited,
                };
                let clip = transformed_bounds(
                    parent.map_or(viewport, |p| rest_world[p]),
                    matrix.inverse(),
                )?;
                let visible = intersect(bounds, clip);
                rest_world[index] = transformed_bounds(
                    if node.scroll.is_some() || node.clips_children {
                        node.content_clip.as_ref().map_or(visible, |content| {
                            intersect(visible, at_rest(content.bounds, extra))
                        })
                    } else {
                        clip
                    },
                    matrix,
                )?;
                // Where its keyframes can carry it counts, so a slide in from off screen runs.
                let reached = keyframed
                    .get(&*node.identity)
                    .map_or(visible, |reach| intersect(reach.extent(bounds), clip));
                rest_matrices[index] = matrix;
                extras[index] = extra;
                rest[index] = [
                    transformed_bounds(bounds, matrix)?,
                    transformed_bounds(visible, matrix)?,
                    transformed_bounds(reached, matrix)?,
                ];
                Some(reached)
            } else {
                None
            };
            let inherited = parent.map(|p| transforms[p]).unwrap_or(Affine::IDENTITY);
            let visual = visuals.get(&*node.identity);
            let keyframes = visual.filter(|_| {
                !(reached.is_some_and(|[_, _, w, h]| w <= 0.0 || h <= 0.0)
                    && keyframed.contains_key(&*node.identity))
            });
            let paint_style = &self.paint_styles[index];
            let overrides = visual.map(|v| &v.transition);
            // A box whose size is in transition paints at the size it has reached and clips its
            // children there; layout, hit testing and semantics keep the size it is going to.
            let laid_out = node.bounds;
            let sized = overrides.and_then(|o| o.size).map(|[dw, dh]| {
                [
                    laid_out[0],
                    laid_out[1],
                    (laid_out[2] + dw as f32).max(0.0),
                    (laid_out[3] + dh as f32).max(0.0),
                ]
            });
            let resized = |bounds: [f32; 4]| match sized {
                Some(sized)
                    if bounds
                        .iter()
                        .zip(laid_out)
                        .all(|(a, b)| (a - b).abs() < 0.01) =>
                {
                    sized
                }
                _ => bounds,
            };
            let mut reveal_radii = None;
            let mut collapsed = false;
            let inherited = match (
                overrides.and_then(|o| o.transform).filter(|_| !composed),
                self.transforms[index],
            ) {
                (Some(mut transition), _) => {
                    let [x, y, w, h] = node.bounds;
                    // Resolve after placement so flipped and viewport-clamped panels
                    // expand from the actual invoker. Respect authored off-centre pivots.
                    if let Some([ax, ay]) = anchor_centres[index]
                        && self.glasses.get(index).is_some_and(Option::is_some)
                        && transition.origin == [0.5; 2]
                        && transition.rotate == 0.0
                        && w > 0.0
                        && h > 0.0
                    {
                        transition.origin = [f64::from((ax - x) / w), f64::from((ay - y) / h)];
                        // Interpolate in screen pixels so a round invoker stays round
                        // until the panel grows beyond its short side.
                        let scale = transition.scale[0] as f32;
                        let side = w.min(h);
                        if let Some((from, corners)) = invoker
                            && from > 0.0
                            && from < side
                            && transition.scale[0] == transition.scale[1]
                            && scale > 0.0
                            && scale < 1.0
                        {
                            let t = ((side * scale - from) / (side - from)).max(0.0);
                            let to = node.radii.unwrap_or([[node.radius; 2]; 4]);
                            reveal_radii = Some(std::array::from_fn(|i| {
                                std::array::from_fn(|j| {
                                    let start = corners[i][j].min(from * 0.5);
                                    ((start + (to[i][j] - start) * t) / scale).min(side * 0.5)
                                })
                            }));
                        }
                    }
                    let laid_out = paint_style
                        .transform
                        .map(|t| t.translation([w, h]))
                        .unwrap_or_default();
                    let sampled = inherited
                        * transition.matrix(node.bounds.map(f64::from), laid_out.map(f64::from));
                    match checked_paint_transform(sampled) {
                        Ok(matrix) => matrix,
                        // Sampled at scale 0 (a pop-in's start): nothing paints this frame, as
                        // with a static scale 0.
                        Err(_) if sampled.as_coeffs().iter().all(|n| n.is_finite()) => {
                            collapsed = true;
                            inherited
                        }
                        Err(error) => return Err(error),
                    }
                }
                (None, Some(transform)) => {
                    checked_paint_transform(inherited * transform.matrix(node.bounds))?
                }
                (None, None) => inherited,
            };
            let matrix = if let Some(visual) = keyframes {
                let [x, y, w, h] = node.bounds.map(f64::from);
                checked_paint_transform(inherited * visual.matrix_in([x, y, w, h])?)?
            } else {
                inherited
            };
            if matrix != Affine::IDENTITY
                && (node.input.is_some() || node.scroll.is_some() || node.range.is_some())
            {
                return Err(
                    "VIEW_TRANSFORM: editors, scrolls and sliders cannot rotate or scale".into(),
                );
            }
            let mut alpha = keyframes
                .and_then(|v| v.opacity)
                .or_else(|| visual.and_then(|v| v.transition.opacity))
                .unwrap_or(self.opacities[index] as f64);
            if self.nodes[index].drag_scrim {
                alpha *= self.scrim_share(index, translation, offsets, viewport);
            }
            if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
                return Err("VIEW_ANIMATION: invalid visual opacity".into());
            }
            unseen[index] = alpha == 0.0 || parent.is_some_and(|p| unseen[p]);
            shown[index] = alpha as f32 * parent.map_or(1.0, |p| shown[p]);
            node.opacity = shown[index];
            transforms[index] = matrix;
            if animated {
                desired.push(Paint::Transform(matrix));
            }
            let clip = if collapsed {
                [node.bounds[0], node.bounds[1], 0.0, 0.0]
            } else {
                transformed_bounds(world_clip, matrix.inverse())?
            };
            node.visible_bounds = intersect(node.bounds, clip);
            let world_clips = parent.map(|p| rounded[p].clone()).unwrap_or_default();
            let mut children_clips = world_clips.clone();
            if animated {
                snapshot_clips[index] = world_clips.clone();
            }
            node.clips = if matrix == Affine::IDENTITY {
                world_clips
            } else {
                world_clips
                    .into_iter()
                    .map(|clip| transformed_clip(clip, matrix.inverse()))
                    .collect::<Result<_, _>>()?
            };
            if node
                .clips
                .iter()
                .any(|shape| !shape.intersects(node.visible_bounds))
            {
                node.visible_bounds[2] = 0.0;
                node.visible_bounds[3] = 0.0;
            }
            let glass_radii = overrides
                .and_then(|o| o.glass_radii)
                .map(|radii| radii.map(|r| [r; 2]))
                .or(reveal_radii)
                .or(node.radii);
            let clips_children = node.scroll.is_some() || node.clips_children || sized.is_some();
            let content_clip = match sized {
                Some(bounds) => Some(ClipSnapshot {
                    radii: glass_radii,
                    bounds,
                    radius: node.radius,
                    transform: None,
                }),
                None => node.content_clip.map(|mut clip| {
                    if reveal_radii.is_some() && clip.bounds == node.bounds {
                        clip.radii = glass_radii;
                    }
                    clip
                }),
            };
            if clips_children {
                if let Some(content) = content_clip {
                    children_clips.push(transformed_clip(content, matrix)?);
                } else if node.radius > 0.0 || glass_radii.is_some() {
                    children_clips.push(transformed_clip(
                        ClipSnapshot {
                            radii: glass_radii,
                            bounds: node.bounds,
                            radius: node.radius,
                            transform: None,
                        },
                        matrix,
                    )?);
                }
            }
            let inside_glass = desired
                .iter()
                .any(|p| matches!(p, Paint::Backdrop { glass: Some(_), .. }));
            // A scroller's children move and clip apart from its own layers.
            let batched_group = (!unseen[index] && !inside_glass && node.scroll.is_none())
                .then(|| self.glass_groups.get(index).copied().flatten())
                .flatten()
                .and_then(|merge_k| {
                    self.shared_glass(index, translation, visuals, (&order, &z_of))
                        .map(|(material, shapes)| (material, shapes, merge_k))
                });
            if unseen[index] {
                // No layer for a box nothing of which draws; a backdrop behind it never blurs.
            } else if let Some((material, shapes, merge_k)) = batched_group {
                let bounds = crate::scene::glass::union_bounds(&shapes).unwrap_or(node.bounds);
                desired.push(Paint::Backdrop {
                    node: index,
                    clip: ClipSnapshot {
                        bounds,
                        radius: 0.0,
                        radii: None,
                        transform: None,
                    },
                    blur: material.blur_radius,
                    saturation: material.saturation,
                    opacity: alpha as f32,
                    brightness_clamp: None,
                    glass: Some(Box::new(material)),
                    glass_shapes: Some(Box::new((shapes, merge_k))),
                });
            } else if !inside_glass
                && let Some(material) = self.glasses.get(index).copied().flatten()
            {
                desired.push(Paint::Backdrop {
                    node: index,
                    clip: ClipSnapshot {
                        bounds: sized.unwrap_or(node.bounds),
                        radius: node.radius,
                        radii: glass_radii,
                        transform: None,
                    },
                    blur: material.blur_radius,
                    saturation: material.saturation,
                    opacity: alpha as f32,
                    brightness_clamp: None,
                    glass: Some(Box::new(material)),
                    glass_shapes: None,
                });
            } else if let Some((blur, saturation)) = self.backdrops[index] {
                desired.push(Paint::Backdrop {
                    node: index,
                    clip: ClipSnapshot {
                        bounds: node.bounds,
                        radius: node.radius,
                        radii: node.radii,
                        transform: None,
                    },
                    blur,
                    saturation,
                    opacity: alpha as f32,
                    brightness_clamp: None,
                    glass: None,
                    glass_shapes: None,
                });
            } else if alpha < 1.0 {
                desired.push(Paint::Opacity {
                    node: index,
                    alpha: alpha as f32,
                });
            }
            if let Some(layers) = &self.masks[index] {
                desired.push(Paint::Mask {
                    node: index,
                    mask: crate::scene::mask::Mask::new(layers, node.bounds, matrix),
                });
            }
            // Past the budget an element draws sharp rather than failing the frame.
            if self.blurs[index] > 0.0 && blurred < crate::protocol::limits::BLUR_LAYERS {
                blurred += 1;
                desired.push(Paint::Blur {
                    node: index,
                    radius: self.blurs[index],
                });
            }
            // A translation moves the live view with the box; anything else draws its picture.
            // Transparent, the native view hides and no picture draws.
            let [sx, b, c, sy, _, _] = matrix.as_coeffs();
            let web_degraded = unseen[index]
                || (sx, b, c, sy) != (1.0, 0.0, 0.0, 1.0)
                || desired.iter().any(|p| {
                    matches!(
                        p,
                        Paint::Opacity { .. }
                            | Paint::Mask { .. }
                            | Paint::Blur { .. }
                            | Paint::Backdrop { .. }
                    )
                });
            if let Some(wv) = &mut node.webview {
                wv.degraded |= web_degraded;
            }
            let mut descendants = desired.clone();
            if clips_children {
                descendants.push(Paint::Clip(content_clip.unwrap_or(ClipSnapshot {
                    bounds: node.bounds,
                    radius: node.radius,
                    radii: node.radii,
                    transform: None,
                })));
            }
            child_layers[index] = descendants;
            rounded[index] = children_clips;
            if let Some(scroll) = &mut node.scroll {
                scroll.offset = offsets
                    .get(&scroll.id)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(0.0, scroll.max_offset);
            }
            let mut child_translation = translation;
            if let Some(scroll) = &node.scroll {
                // RTL content overflows to the left, so its offsets move it right.
                child_translation[scroll.axis.index()] += if scroll.rtl {
                    -scroll.offset
                } else {
                    scroll.offset
                };
            }
            translations[index] = child_translation;
            clips[index] = transformed_bounds(
                if clips_children {
                    match (sized, content_clip) {
                        (Some(sized), _) => intersect(sized, clip),
                        (None, Some(content)) => intersect(node.visible_bounds, content.bounds),
                        (None, None) => node.visible_bounds,
                    }
                } else {
                    clip
                },
                matrix,
            )?;
            if clip[2] == 0.0 || clip[3] == 0.0 {
                continue;
            }
            if unseen[index] {
                // Its images stay decoded and its videos keep playing, so a fade back in draws
                // them at once.
                unseen_media.extend(
                    self.commands[self.ranges[index].clone()]
                        .iter()
                        .filter(|paint| {
                            matches!(
                                paint,
                                Paint::Image { .. } | Paint::WebHole { .. } | Paint::Video { .. }
                            )
                        })
                        .cloned(),
                );
                // A transparent editor still reports its caret and selection to the IME.
                if node.input.is_some() {
                    input_paints.push((index, None));
                }
                continue;
            }
            painted.clear();
            let background = overrides.and_then(|o| o.background);
            let border = overrides.and_then(|o| o.border);
            let shadows = overrides.and_then(|o| o.shadows.as_ref());
            let ring = paint_style
                .ring
                .as_ref()
                .zip(overrides.and_then(|o| o.ring))
                .map(|(slot, value)| {
                    let target = crate::scene::ring::RingBox {
                        bounds: sized.unwrap_or(node.bounds),
                        radius: paint_style.radius,
                        corners: paint_style.corners,
                        border: slot.border,
                    };
                    (slot.commands.clone(), value, target)
                });
            let first = self.ranges[index].start;
            let reshaped;
            let morph = overrides
                .and_then(|o| o.paths.as_ref())
                .zip(paint_style.vector.as_ref());
            let own = match (
                overrides.and_then(|o| o.parts.as_ref()),
                &paint_style.slider,
            ) {
                (Some(parts), Some(slider)) => {
                    reshaped =
                        slider.apply(&self.commands[self.ranges[index].clone()], first, parts);
                    &reshaped[..]
                }
                _ => match morph {
                    Some((values, slot)) => {
                        let mut paths =
                            slot.vector.resolved_morph(values, slot.bounds)?.into_iter();
                        let mut own = self.commands[self.ranges[index].clone()].to_vec();
                        for &command in &slot.commands {
                            if let (
                                Some(Paint::Vector { path, color, .. }),
                                Some((morphed, tint)),
                            ) = (own.get_mut(command - first), paths.next())
                            {
                                *path = Arc::new(morphed);
                                if let Some(tint) = tint {
                                    *color = tint;
                                }
                            }
                        }
                        reshaped = own;
                        &reshaped[..]
                    }
                    None => &self.commands[self.ranges[index].clone()],
                },
            };
            // Where the outer ring starts in `painted` and where it ends: built paints cull
            // off-screen bands, so the end is counted where it lands.
            let mut outer_ring = (0, 0);
            let built_ring = paint_style
                .ring
                .as_ref()
                .filter(|_| ring.is_none())
                .map(|slot| {
                    let start = slot.commands.start;
                    (start, start + slot.value.outer_paints())
                });
            for (offset, paint) in own.iter().enumerate() {
                let command = first + offset;
                if let Some((slot, value, target)) = &ring {
                    if command == slot.start {
                        let at = painted.len();
                        value.paint(target, &mut painted);
                        outer_ring = (at, at + value.outer_paints());
                    }
                    if slot.contains(&command) {
                        continue;
                    }
                } else if let Some((start, end)) = built_ring {
                    if command == start {
                        outer_ring = (painted.len(), painted.len());
                    }
                    if command == end && end > start {
                        outer_ring.1 = painted.len();
                    }
                }
                let tint = |color: &[u8; 4], replaced: Option<[u8; 4]>, slot: Option<usize>| {
                    replaced.filter(|_| slot == Some(command)).unwrap_or(*color)
                };
                if shadows.is_some()
                    && matches!(paint, Paint::Shadow { .. } | Paint::RasterShadow { .. })
                {
                    continue;
                }
                match paint {
                    Paint::Vector {
                        path,
                        color,
                        gradient,
                        bounds,
                    } => {
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            let (path, gradient) = if translation == [0.0, 0.0] {
                                (Arc::clone(path), gradient.clone())
                            } else {
                                let shift = Affine::translate((
                                    -f64::from(translation[0]),
                                    -f64::from(translation[1]),
                                ));
                                (
                                    Arc::new(shift * path.as_ref()),
                                    gradient.as_ref().map(|brush| Arc::new(brush.then(shift))),
                                )
                            };
                            painted.push(Paint::Vector {
                                path,
                                color: *color,
                                gradient,
                                bounds,
                            });
                        }
                    }
                    Paint::Canvas {
                        id,
                        drawing,
                        inks,
                        origin,
                        bounds,
                    } => {
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            // A scroll moves the origin; the decoded paths stand.
                            painted.push(Paint::Canvas {
                                id: *id,
                                drawing: drawing.clone(),
                                inks: Arc::clone(inks),
                                origin: [origin[0] - translation[0], origin[1] - translation[1]],
                                bounds,
                            });
                        }
                    }
                    Paint::RasterShadow { raster } => {
                        let mut raster = raster.clone();
                        raster.bounds[0] -= translation[0];
                        raster.bounds[1] -= translation[1];
                        let visible = intersect(raster.bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            painted.push(Paint::RasterShadow { raster });
                        }
                    }
                    Paint::Shadow {
                        shadow,
                        color,
                        bounds,
                        radius,
                    } => {
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let bounds = resized(bounds);
                        if let Some(shape) = shadow.geometry(bounds, *radius) {
                            let visible = intersect(shape.extent, clip);
                            if visible[2] > 0.0
                                && visible[3] > 0.0
                                && node.clips.iter().all(|clip| clip.intersects(visible))
                            {
                                painted.push(Paint::Shadow {
                                    shadow: shadow.clone(),
                                    color: *color,
                                    bounds,
                                    radius: *radius,
                                });
                            }
                        }
                    }
                    Paint::Stroke {
                        color,
                        points,
                        width,
                    } => {
                        let (mut left, mut right, mut top, mut bottom) = (
                            f32::INFINITY,
                            f32::NEG_INFINITY,
                            f32::INFINITY,
                            f32::NEG_INFINITY,
                        );
                        for &[x, y] in points {
                            let sx = x - translation[0];
                            let sy = y - translation[1];
                            left = left.min(sx);
                            right = right.max(sx);
                            top = top.min(sy);
                            bottom = bottom.max(sy);
                        }
                        let visible = intersect(
                            [
                                left - width,
                                top - width,
                                (right + width) - (left - width),
                                (bottom + width) - (top - width),
                            ],
                            clip,
                        );
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            let shifted = if translation == [0.0, 0.0] {
                                points.clone()
                            } else {
                                points
                                    .iter()
                                    .map(|[x, y]| [x - translation[0], y - translation[1]])
                                    .collect()
                            };
                            painted.push(Paint::Stroke {
                                color: *color,
                                points: shifted,
                                width: *width,
                            });
                        }
                    }
                    Paint::Border {
                        corners,
                        color,
                        bounds,
                        widths,
                        radius,
                        style,
                    } => {
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let bounds = resized(bounds);
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            painted.push(Paint::Border {
                                corners: *corners,
                                color: tint(color, border, paint_style.border),
                                bounds,
                                widths: *widths,
                                radius: *radius,
                                style: *style,
                            });
                        }
                    }
                    Paint::Gradient {
                        corners,
                        gradient,
                        bounds,
                        radius,
                    } => {
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let bounds = resized(bounds);
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            // A `background-position` keyframe moves the image inside the box.
                            let gradient = match keyframes.and_then(|v| v.background_position) {
                                Some(position) => Arc::new(gradient.at_position(position)),
                                None => gradient.clone(),
                            };
                            painted.push(Paint::Gradient {
                                corners: *corners,
                                gradient,
                                bounds,
                                radius: *radius,
                            });
                        }
                    }
                    Paint::Rect {
                        corners,
                        color,
                        bounds,
                        radius,
                    } => {
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let bounds = resized(bounds);
                        let visible = intersect(bounds, clip);
                        let color = tint(color, background, paint_style.background);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            match node.spotlight.as_ref().and_then(|s| s.hole) {
                                // Wound against the box, the hole stays unfilled.
                                Some(hole) => {
                                    let mut path = ClipSnapshot {
                                        bounds,
                                        radius: *radius,
                                        radii: *corners,
                                        transform: None,
                                    }
                                    .path();
                                    path.extend(hole.path().reverse_subpaths());
                                    painted.push(Paint::Vector {
                                        path: Arc::new(path),
                                        color,
                                        gradient: None,
                                        bounds,
                                    });
                                }
                                None => painted.push(Paint::Rect {
                                    corners: *corners,
                                    color,
                                    bounds,
                                    radius: *radius,
                                }),
                            }
                        }
                    }
                    Paint::Image {
                        src,
                        bounds,
                        radius,
                        fit,
                        position,
                    } => {
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            painted.push(Paint::Image {
                                src: src.clone(),
                                bounds,
                                radius: *radius,
                                fit: *fit,
                                position: *position,
                            });
                        } else if bounds[2] <= 0.0 || bounds[3] <= 0.0 {
                            // An unsized `<image>` is empty until its picture's size is known:
                            // it draws nothing but still asks for the picture.
                            unseen_media.push(Paint::Image {
                                src: src.clone(),
                                bounds,
                                radius: *radius,
                                fit: *fit,
                                position: *position,
                            });
                        }
                    }
                    Paint::Video {
                        player,
                        bounds,
                        radius,
                        fit,
                        position,
                    } => {
                        // A web view's texture stops updating while it cannot show live: drawn
                        // at its own size from the top-left, it is the view's still picture.
                        let still = node.webview.as_ref().is_some_and(|wv| wv.degraded);
                        let (fit, position) = if still {
                            (crate::scene::image::Fit::Cover, [0.0, 0.0])
                        } else {
                            (*fit, *position)
                        };
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            painted.push(Paint::Video {
                                player: player.clone(),
                                bounds,
                                radius: *radius,
                                fit,
                                position,
                            });
                        }
                    }
                    Paint::WebHole {
                        key,
                        picture,
                        bounds,
                        radius,
                        corners,
                        degraded,
                    } => {
                        let degraded =
                            *degraded || node.webview.as_ref().is_some_and(|wv| wv.degraded);
                        let mut bounds = *bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            holds_webview = true;
                            painted.push(Paint::WebHole {
                                key: key.clone(),
                                picture: picture.clone(),
                                bounds,
                                radius: *radius,
                                corners: *corners,
                                degraded,
                            });
                        }
                    }
                    Paint::Text {
                        color,
                        font,
                        size,
                        coordinates,
                        skew,
                        embolden,
                        glyphs,
                        ink,
                        gradient,
                    } => {
                        let ink = ink.map(|mut bounds| {
                            bounds[0] -= translation[0];
                            bounds[1] -= translation[1];
                            bounds
                        });
                        // Focused inputs may reveal initially offscreen glyphs below.
                        if node.input.is_none()
                            && ink.is_some_and(|bounds| {
                                let visible = intersect(bounds, clip);
                                visible[2] == 0.0
                                    || visible[3] == 0.0
                                    || node.clips.iter().any(|shape| !shape.intersects(visible))
                            })
                        {
                            continue;
                        }
                        let inherited = paint_style
                            .texts
                            .binary_search_by_key(&command, |(command, _)| *command)
                            .ok()
                            .and_then(|at| foregrounds[paint_style.texts[at].1]);
                        let [sx, sy] = match (
                            keyframes.and_then(|v| v.background_position),
                            &paint_style.text_gradient,
                        ) {
                            (Some(position), Some((source, bounds))) => {
                                source.position_shift(*bounds, position)
                            }
                            _ => [0.0, 0.0],
                        };
                        painted.push(Paint::Text {
                            gradient: gradient.as_ref().map(|brush| {
                                Arc::new(brush.then(Affine::translate((
                                    sx - f64::from(translation[0]),
                                    sy - f64::from(translation[1]),
                                ))))
                            }),
                            color: inherited.unwrap_or(*color),
                            font: font.clone(),
                            size: *size,
                            coordinates: coordinates.clone(),
                            skew: *skew,
                            embolden: *embolden,
                            ink,
                            glyphs: if translation == [0.0, 0.0] {
                                glyphs.clone()
                            } else {
                                glyphs
                                    .iter()
                                    .map(|g| Glyph {
                                        id: g.id,
                                        x: g.x - translation[0],
                                        y: g.y - translation[1],
                                    })
                                    .collect()
                            },
                        });
                    }
                    Paint::Backdrop {
                        clip: backdrop_clip,
                        blur,
                        saturation,
                        opacity,
                        brightness_clamp,
                        glass,
                        glass_shapes,
                        ..
                    } => {
                        let mut bounds = backdrop_clip.bounds;
                        bounds[0] -= translation[0];
                        bounds[1] -= translation[1];
                        let bounds = resized(bounds);
                        let visible = intersect(bounds, clip);
                        if visible[2] > 0.0
                            && visible[3] > 0.0
                            && node.clips.iter().all(|shape| shape.intersects(visible))
                        {
                            let nested_in_glass = desired
                                .iter()
                                .any(|p| matches!(p, Paint::Backdrop { glass: Some(_), .. }));
                            if nested_in_glass {
                                painted.push(Paint::Rect {
                                    corners: backdrop_clip.radii,
                                    color: glass.as_ref().map_or([255, 255, 255, 196], |m| {
                                        m.fallback_fill.map(|v| (v * 255.0).round() as u8)
                                    }),
                                    bounds,
                                    radius: backdrop_clip.radius,
                                });
                            } else {
                                painted.push(Paint::Backdrop {
                                    node: index,
                                    clip: ClipSnapshot {
                                        bounds,
                                        radius: backdrop_clip.radius,
                                        radii: backdrop_clip.radii,
                                        transform: backdrop_clip.transform,
                                    },
                                    blur: *blur,
                                    saturation: *saturation,
                                    opacity: *opacity,
                                    brightness_clamp: *brightness_clamp,
                                    glass: glass.clone(),
                                    glass_shapes: glass_shapes.clone(),
                                });
                                painted.push(Paint::PopBackdrop);
                                // The solid knob covers the lens by the interpolated alpha.
                                // Keep the source slot count fixed for borders and focus rings.
                                if glass.is_some()
                                    && let Some(color) = overrides
                                        .and_then(|o| o.parts.as_ref())
                                        .and_then(|parts| parts.thumb_cover())
                                {
                                    painted.push(Paint::Rect {
                                        color,
                                        bounds,
                                        radius: backdrop_clip.radius,
                                        corners: backdrop_clip.radii,
                                    });
                                }
                            }
                        }
                    }
                    _ => unreachable!("retained paint has no clipping commands"),
                }
            }
            if let Some((slot, value, target)) = &ring
                && slot.start == first + own.len()
            {
                let at = painted.len();
                value.paint(target, &mut painted);
                outer_ring = (at, at + value.outer_paints());
            }
            if let Some((start, end)) = built_ring
                && end == first + own.len()
                && end > start
            {
                outer_ring.1 = painted.len();
            }
            // Counted from the end: what goes in below goes in ahead of it.
            let outer_ring = (
                painted.len() - outer_ring.0,
                outer_ring.1.saturating_sub(outer_ring.0),
            );
            if let Some(color) = background.filter(|_| paint_style.background.is_none()) {
                let at = painted
                    .iter()
                    .take_while(|p| matches!(p, Paint::Shadow { .. } | Paint::RasterShadow { .. }))
                    .count();
                painted.insert(
                    at,
                    Paint::Rect {
                        corners: paint_style.corners,
                        color,
                        bounds: sized.unwrap_or(node.bounds),
                        radius: paint_style.radius,
                    },
                );
            }
            if let Some(layers) = shadows {
                painted.splice(
                    0..0,
                    layers.iter().rev().map(|layer| Paint::Shadow {
                        shadow: crate::scene::shadow::BoxShadow {
                            offset_x: layer.offset[0] as f32,
                            offset_y: layer.offset[1] as f32,
                            blur: layer.blur as f32,
                            spread: layer.spread as f32,
                            color: "currentColor".into(),
                        },
                        color: layer.color,
                        bounds: sized.unwrap_or(node.bounds),
                        radius: paint_style.radius,
                    }),
                );
            }
            if painted.is_empty()
                && self.backdrops[index].is_none()
                && self.glasses.get(index).copied().flatten().is_none()
                && self.glass_groups.get(index).copied().flatten().is_none()
            {
                continue;
            }
            let mut wash = None;
            if let Some((owner, merged)) = desired.iter().rev().find_map(|layer| match layer {
                Paint::Backdrop {
                    node,
                    glass: Some(_),
                    glass_shapes,
                    ..
                } => Some((*node, glass_shapes.is_some())),
                _ => None,
            }) {
                if self.ink_reaches(index, owner, merged) {
                    inks.entry(owner).or_default().collect(&painted);
                }
                if let Some(glass) = self.glass_on_glass(index, owner, merged) {
                    let bounds = sized.unwrap_or(node.bounds);
                    let (fill, line) = glass.on_glass(self.shows_glass);
                    if fill[3] < 255 && line.is_none() {
                        wash = Some(owner);
                    }
                    let at = painted
                        .iter()
                        .take_while(|p| {
                            matches!(p, Paint::Shadow { .. } | Paint::RasterShadow { .. })
                        })
                        .count();
                    let border = line.map(|color| Paint::Border {
                        color,
                        bounds,
                        widths: [1.0 / self.scale; 4],
                        radius: node.radius,
                        corners: glass_radii,
                        style: crate::scene::border::LineStyle::Solid,
                    });
                    let fill = Paint::Rect {
                        color: fill,
                        bounds,
                        radius: node.radius,
                        corners: glass_radii,
                    };
                    painted.splice(at..at, std::iter::once(fill).chain(border));
                }
            }
            sync_layers(&mut commands, &mut active_layers, desired);
            let shadows = painted
                .iter()
                .take_while(|p| matches!(p, Paint::Shadow { .. } | Paint::RasterShadow { .. }))
                .count();
            commands.extend(painted.drain(..shadows));
            // A text that clips hides its own glyphs past its padding box, as CSS's `overflow` does.
            let inner_clip = if node.tag == "text" && node.clips_children {
                Some(node.content_clip.unwrap_or(ClipSnapshot {
                    bounds: sized.unwrap_or(node.bounds),
                    radius: node.radius,
                    radii: node.radii,
                    transform: None,
                }))
            } else {
                node.content_clip.filter(|_| {
                    matches!(
                        node.tag,
                        "image"
                            | "vector"
                            | "canvas"
                            | "input"
                            | "textarea"
                            | "checkbox"
                            | "switch"
                            | "slider"
                    )
                })
            };
            // An outer ring lies outside the box: drawn once the clips below close.
            let (from_end, count) = outer_ring;
            let outer_ring: Vec<Paint> = if (node.input.is_some() || inner_clip.is_some())
                && count > 0
                && count <= from_end
                && from_end <= painted.len()
            {
                let at = painted.len() - from_end;
                painted.drain(at..at + count).collect()
            } else {
                Vec::new()
            };
            // Corners nothing paints would only cut an editor's glyphs and caret beneath them,
            // as on a clear `p-0` field with the default radius: its clips stay square.
            let shaped = node.input.is_none()
                || painted.iter().any(|paint| match paint {
                    Paint::Rect { color, .. } | Paint::Border { color, .. } => color[3] > 0,
                    Paint::Gradient { .. } | Paint::Image { .. } => true,
                    _ => false,
                });
            let square = |clip: ClipSnapshot| ClipSnapshot {
                radii: clip.radii.filter(|_| shaped),
                radius: if shaped { clip.radius } else { 0.0 },
                ..clip
            };
            // Editors clip their contents, but outer shadows belong outside that clip.
            if node.input.is_some() {
                commands.push(Paint::Clip(square(ClipSnapshot {
                    radii: node.radii,
                    bounds: node.bounds,
                    radius: node.radius,
                    transform: None,
                })));
            }
            let start = commands.len();
            if let Some(inner) = inner_clip {
                let background = painted
                    .iter()
                    .position(|paint| matches!(paint, Paint::Border { .. }))
                    .map(|index| index + 1)
                    .unwrap_or(0);
                commands.extend(painted.drain(..background));
                commands.push(Paint::Clip(square(inner)));
            }
            if node.input.is_some() {
                let background = painted
                    .iter()
                    .take_while(|p| !matches!(p, Paint::Text { .. }))
                    .count();
                input_paints.push((
                    index,
                    Some(commands.len() + background..commands.len() + painted.len()),
                ));
            }
            if self.selectables[index].is_some() && node.selectable.is_some() {
                selectable_paints.push((index, commands.len()));
            }
            commands.append(&mut painted);
            if let Some(owner) = wash {
                // The wash follows shadows and, sometimes, the content clip.
                let at = start + usize::from(matches!(commands[start], Paint::Clip(_)));
                washes.push((at, owner, index));
            }
            if inner_clip.is_some() {
                commands.push(Paint::PopClip);
            }
            if node.input.is_some() {
                commands.push(Paint::PopClip);
            }
            commands.extend(outer_ring);
        }
        if let Some(span) = open {
            close(
                &mut commands,
                &mut active_layers,
                &child_layers,
                &mut spans,
                span,
            );
        }
        for layer in active_layers.iter().rev() {
            if matches!(layer, Paint::Transform(_)) {
                continue;
            }
            commands.push(match layer {
                Paint::Opacity { .. } => Paint::PopOpacity,
                Paint::Backdrop { .. } => Paint::PopBackdrop,
                Paint::Mask { mask, .. } => Paint::PopMask(mask.clone()),
                Paint::Blur { .. } => Paint::PopBlur,
                _ => Paint::PopClip,
            });
        }
        for ((node, matrix), clips) in nodes.iter_mut().zip(transforms).zip(snapshot_clips) {
            node.clips = clips;
            if let Some(wv) = &mut node.webview {
                let inner = node
                    .content_clip
                    .as_ref()
                    .map_or(node.bounds, |clip| clip.bounds);
                wv.size = [inner[2], inner[3]];
            }
            if matrix == Affine::IDENTITY {
                continue;
            }
            if node.on_pointer_event.is_some()
                || node.on_pinch_event.is_some()
                || node.on_wheel_event.is_some()
            {
                node.local_frame = Some((node.bounds, matrix));
            }
            let border = transformed_clip(
                ClipSnapshot {
                    bounds: node.bounds,
                    radius: node.radius,
                    radii: node.radii,
                    transform: None,
                },
                matrix,
            )?;
            node.bounds = border.extent();
            if border.transform.is_some() {
                // Hits follow the rotated shape, not its extent.
                node.clips.push(border);
                node.radius = 0.0;
                node.radii = None;
            } else {
                node.radius = border.radius;
                node.radii = border.radii;
            }
            node.visible_bounds = transformed_bounds(node.visible_bounds, matrix)?;
            node.content_clip = node
                .content_clip
                .map(|clip| transformed_clip(clip, matrix))
                .transpose()?;
            node.control_bounds = node
                .control_bounds
                .map(|bounds| transformed_bounds(bounds, matrix))
                .transpose()?;
            for rect in &mut node.hit_rects {
                *rect = transformed_bounds(*rect, matrix)?;
            }
        }
        if !inks.is_empty() || highest_modal_top_z.is_some() {
            for command in &mut commands {
                if let Paint::Backdrop {
                    node,
                    glass: Some(material),
                    ..
                } = command
                {
                    // The animated scrim supplies the dimming. Keep the resting
                    // material visible while the modal enters and leaves.
                    if let Some(z) = highest_modal_top_z {
                        material.interactive &=
                            top_root_of[*node].is_some_and(|root| z_of[root] >= z);
                    }
                    if material.text_range != [0.0, 1.0]
                        && let Some(ink) = inks.get(node)
                    {
                        ink.apply(material);
                    }
                }
            }
        }
        let web_epoch = holds_webview.then(crate::scene::webview::epoch);
        Ok(DisplayList {
            animated: spans,
            images: HashMap::new(),
            commands,
            washes,
            input_paints,
            selectable_paints,
            unseen_media,
            caret_paint: None,
            nodes: Arc::new(nodes),
            width: self.width,
            height: self.height,
            scale: self.scale,
            device_raster: None,
            web_pictures: false,
            web_epoch,
            see_through: false,
            #[cfg(feature = "gpu")]
            underlay: None,
            canvas: self.canvas,
            retained: Arc::clone(self),
            glass_light_pos: None,
            glass_press_glow: None,
            flipped,
            popover_caps,
            popover_short,
            rest: tracked.then(|| rest.into_boxed_slice()),
        })
    }
}

/// Pop and push from the active layer stack to `desired`.
fn sync_layers(commands: &mut Vec<Paint>, active_layers: &mut Vec<Paint>, desired: Vec<Paint>) {
    let shared = active_layers
        .iter()
        .zip(&desired)
        .take_while(|(a, b)| a == b)
        .count();
    let mut left_transform = false;
    for layer in active_layers[shared..].iter().rev() {
        if matches!(layer, Paint::Transform(_)) {
            left_transform = true;
            continue;
        }
        commands.push(match layer {
            Paint::Opacity { .. } => Paint::PopOpacity,
            Paint::Backdrop { .. } => Paint::PopBackdrop,
            Paint::Mask { mask, .. } => Paint::PopMask(mask.clone()),
            Paint::Blur { .. } => Paint::PopBlur,
            _ => Paint::PopClip,
        });
    }
    // Transforms are set, not pushed: leaving one restores the shared ancestor's,
    // which may compare equal to a sibling's and so is not in `desired[shared..]`.
    if left_transform {
        commands.push(Paint::Transform(last_transform(&desired[..shared])));
    }
    commands.extend_from_slice(&desired[shared..]);
    *active_layers = desired;
}

fn last_transform(layers: &[Paint]) -> Affine {
    layers
        .iter()
        .rev()
        .find_map(|layer| match layer {
            Paint::Transform(matrix) => Some(*matrix),
            _ => None,
        })
        .unwrap_or(Affine::IDENTITY)
}

impl RetainedLayout {
    /// A popover capped to `room` ends halfway down a row, so the cut row shows the list goes
    /// on; with no row edge to use, `room` itself.
    fn peeking_cap(&self, popover: usize, room: f32) -> f32 {
        let top = self.nodes[popover].bounds[1];
        // Rows: its children no taller than half the room (a wrapper around them is not one).
        let rows: Vec<(f32, f32)> = (popover + 1..self.nodes.len())
            .filter(|&child| self.parents[child] == Some(popover))
            .map(|child| {
                let [_, y, _, h] = self.nodes[child].bounds;
                (y - top, h)
            })
            .filter(|&(_, h)| h > 0.0 && h <= room / 2.0)
            .collect();
        let middle = |(y, h): (f32, f32)| y + h / 2.0;
        let Some(cut) = rows.iter().position(|&(y, h)| y < room && room <= y + h) else {
            return room;
        };
        let peek = if middle(rows[cut]) <= room {
            Some(middle(rows[cut]))
        } else {
            cut.checked_sub(1).map(|before| middle(rows[before]))
        };
        // Never peek a list down to a sliver.
        peek.filter(|peek| *peek >= crate::scene::anchor::MIN_ROOM.min(room))
            .map_or(room, f32::floor)
    }
}

/// A run inside a paragraph anchors by its own lines: its first line piece's columns and the
/// rows from its first line to its last, so a popover above or below never covers any of it.
fn anchor_box(nodes: &[NodeSnapshot], target: usize) -> [f32; 4] {
    let node = &nodes[target];
    match node.hit_rects.first() {
        Some(first) => [first[0], node.bounds[1], first[2], node.bounds[3]],
        None => node.bounds,
    }
}

/// Depth-first paint order with siblings stably sorted by z-index, then CSS
/// `order`; subtrees stay contiguous.
pub(crate) fn paint_order(parents: &[Option<usize>], z: &[(i32, i32, i32)]) -> Vec<usize> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); parents.len()];
    let mut roots = Vec::new();
    for (index, parent) in parents.iter().enumerate() {
        match parent {
            Some(parent) => children[*parent].push(index),
            None => roots.push(index),
        }
    }
    let mut order = Vec::with_capacity(parents.len());
    let mut stack: Vec<usize> = roots.into_iter().rev().collect();
    while let Some(index) = stack.pop() {
        order.push(index);
        let mut siblings = std::mem::take(&mut children[index]);
        siblings.sort_by_key(|child| z[*child]);
        stack.extend(siblings.into_iter().rev());
    }
    order
}

/// Logical bounds shrunk inward until every edge lands on a whole device pixel at `scale`.
fn snap_to_pixels([x, y, w, h]: [f32; 4], scale: f32) -> [f32; 4] {
    if !(scale.is_finite() && scale > 0.0) {
        return [x, y, w, h];
    }
    // A hair of tolerance keeps an edge already on a pixel from moving a whole row.
    let up = |v: f32| (v * scale - 1e-3).ceil() / scale;
    let down = |v: f32| (v * scale + 1e-3).floor() / scale;
    let (left, top) = (up(x), up(y));
    [
        left,
        top,
        (down(x + w) - left).max(0.0),
        (down(y + h) - top).max(0.0),
    ]
}

fn translation_of(
    t: crate::animation::transition::Decomposed,
) -> crate::animation::transition::Decomposed {
    crate::animation::transition::Decomposed {
        translate: t.translate,
        ..Default::default()
    }
}

/// Whether `index` is `ancestor` or lies in its subtree.
pub(crate) fn descends_from(parents: &[Option<usize>], index: usize, ancestor: usize) -> bool {
    std::iter::successors(Some(index), |at| parents[*at]).any(|at| at == ancestor)
}

/// `bounds` less a composed `translation`, then moved `by` a drag offset along its axis.
fn shifted(
    bounds: [f32; 4],
    translation: [f32; 2],
    by: Option<(crate::scene::node::ScrollAxis, f32)>,
) -> [f32; 4] {
    let mut out = [
        bounds[0] - translation[0],
        bounds[1] - translation[1],
        bounds[2],
        bounds[3],
    ];
    if let Some((axis, offset)) = by {
        out[axis.index()] += offset;
    }
    out
}

fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// The share of `bounds` inside `viewport`.
fn on_screen(bounds: [f32; 4], viewport: [f32; 4]) -> f32 {
    let w = (bounds[0] + bounds[2]).min(viewport[0] + viewport[2]) - bounds[0].max(viewport[0]);
    let h = (bounds[1] + bounds[3]).min(viewport[1] + viewport[3]) - bounds[1].max(viewport[1]);
    let area = bounds[2] * bounds[3];
    if area <= 0.0 {
        return 1.0;
    }
    (w.max(0.0) * h.max(0.0) / area).clamp(0.0, 1.0)
}

impl RetainedLayout {
    /// How much of the dragged panel beside scrim `index` is on screen, against its most open point.
    pub(crate) fn scrim_share(
        &self,
        index: usize,
        translation: [f32; 2],
        offsets: &HashMap<String, f32>,
        viewport: [f32; 4],
    ) -> f64 {
        let parent = self.parents[index];
        let Some(panel) = (0..self.nodes.len()).find(|candidate| {
            self.parents[*candidate] == parent && self.nodes[*candidate].drag.is_some()
        }) else {
            return 1.0;
        };
        let node = &self.nodes[panel];
        let drag = node.drag.as_ref().unwrap();
        let at = offsets
            .get(&crate::scene::node::DragSnapshot::key(&node.identity))
            .copied()
            .unwrap_or_else(|| drag.rest());
        let viewport = self.nodes.first().map_or(viewport, |root| root.bounds);
        let laid = shifted(node.bounds, translation, None);
        let open = on_screen(
            shifted(laid, [0.0; 2], Some((drag.axis, drag.range().0))),
            viewport,
        );
        let now = on_screen(shifted(laid, [0.0; 2], Some((drag.axis, at))), viewport);
        if open <= 0.0 {
            return 1.0;
        }
        f64::from((now / open).clamp(0.0, 1.0))
    }
}

/// A canvas's inks and its content box in points.
pub(crate) type CanvasInks = (Arc<crate::scene::canvas::Inks>, [f32; 4]);
