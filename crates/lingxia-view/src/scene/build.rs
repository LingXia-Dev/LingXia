//! Paint commands and node snapshots built from resolved layout.
use crate::layout::Renderer;
use crate::layout::style::*;
use crate::protocol::{Record, field, tag};
use crate::scene::node::*;
use crate::scene::paint::*;
use crate::scene::retained::*;
use crate::semantics::groups::ControlGroups;
use crate::text::shape::glyph_ink;

/// Glyph-run ink boxes kept between layout passes: past half of it, a pass keeps only what the
/// last one used; within a pass, runs past it go uncached.
const INK_ENTRIES: usize = 4 * crate::protocol::limits::NODES;
/// Resolved `<vector>` entries kept between layout passes, trimmed the same way.
const VECTOR_ENTRIES: usize = 256;
use crate::text::Glyph;
use crate::text::style::{Decoration, TextStyle};
use lingxia_theme::Role;
use parley::PositionedLayoutItem;
use std::hash::Hasher;
use std::sync::Arc;
use taffy::prelude::*;

/// The first of the consecutive link pieces that share `index`'s handle.
pub(crate) fn link_leader(records: &[Record], index: usize) -> usize {
    let handle = |i: usize| records[i].number(field::ON_CLICK);
    let mut leader = index;
    while leader > 0
        && records[leader].tag == tag::LINK
        && records[leader - 1].tag == tag::LINK
        && records[leader - 1].parent == records[leader].parent
        && handle(leader).is_some()
        && handle(leader - 1) == handle(leader)
    {
        leader -= 1;
    }
    leader
}

/// The axes `pointerAxis` keeps from scrolls, horizontal then vertical.
fn pointer_axes(axis: Option<&str>) -> [bool; 2] {
    match axis {
        Some("x") => [true, false],
        Some("y") => [false, true],
        Some("none") => [false, false],
        _ => [true, true],
    }
}

fn field_value(record: &Record, id: usize) -> Option<serde_json::Value> {
    record
        .fields
        .iter()
        .find(|(field, _)| *field == id)
        .map(|(_, value)| value.clone())
}

/// Whether a box around `index` is glass, which nothing inside samples again.
fn in_glass(records: &[Record], index: usize) -> bool {
    std::iter::successors(records[index].parent, |&at| records[at].parent).any(|at| {
        records[at]
            .string(field::GLASS)
            .is_some_and(|variant| variant != "none")
    })
}

/// On prominent glass with its own `glassTint`, `on-accent` means the ink that reads on that tint.
/// A descendant with its own fill is a surface of its own.
fn tinted_inks(
    records: &[Record],
    palette: &crate::theme::Palette,
    colors: &mut [&crate::theme::Ink],
) {
    if !records.iter().any(|record| record.has(field::GLASS_TINT)) {
        return;
    }
    static WHITE: std::sync::LazyLock<crate::theme::Ink> =
        std::sync::LazyLock::new(|| crate::theme::Ink::text("#ffffff"));
    static BLACK: std::sync::LazyLock<crate::theme::Ink> =
        std::sync::LazyLock::new(|| crate::theme::Ink::text("#000000"));
    let mut inks: Vec<Option<&crate::theme::Ink>> = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let glass = record.string(field::GLASS);
        let ink = match record.string(field::GLASS_TINT) {
            Some(tint) if glass == Some("prominent") => palette
                .resolve(tint)
                .ok()
                .map(|tint| {
                    let on_accent = palette.role(Role::OnAccent);
                    crate::scene::glass::tint_ink(tint, on_accent)
                })
                .and_then(|ink| match ink {
                    [255, 255, 255, _] => Some(&*WHITE),
                    [0, 0, 0, _] => Some(&*BLACK),
                    _ => None,
                }),
            _ if glass.is_some()
                || record.has(field::BACKGROUND)
                || record.has(field::BACKGROUND_GRADIENT) =>
            {
                None
            }
            _ => record.parent.and_then(|parent| inks[parent]),
        };
        if colors[index].is_on_accent()
            && let Some(ink) = ink
        {
            colors[index] = ink;
        }
        inks.push(ink);
    }
}

impl Renderer {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_scene(
        &mut self,
        records: &[Record],
        tree: &TaffyTree<usize>,
        ids: &[NodeId],
        (styles, texts, paragraphs): (
            &[TextStyle],
            &[String],
            &[Option<crate::text::runs::Paragraph>],
        ),
        layouts: &mut [Option<crate::text::cache::ShapedText>],
        groups: &ControlGroups,
        identities: &[crate::scene::node::Identity],
        (width, height, scale): (u16, u16, f32),
    ) -> Result<RetainedLayout, String> {
        let mut inks: Vec<&crate::theme::Ink> = styles.iter().map(|style| &style.color).collect();
        let palette = self.palette.clone();
        tinted_inks(records, &palette, &mut inks);
        let press_layer = crate::interaction::chrome::FeedbackStyle::press_layer(&palette);
        let pressed_identity = self.pressed.clone();
        let focused_identity = self.focused.clone();
        let editing_identity = self.editing.clone();
        let button_owners = &groups.owners;
        let button_hashes = &groups.content;
        let mut commands = Vec::new();
        let mut vector_work = 0;
        let mut shadow_masks = std::collections::HashSet::new();
        let mut shadow_bytes = 0;
        let mut origins: Vec<(f32, f32)> = Vec::new();
        // Taffy rounds sizes at page positions but locations per parent; summing rounded locations
        // drifts a point, so a box sits at its rounded page position, transforms on top.
        let mut exact: Vec<(f32, f32)> = Vec::with_capacity(records.len());
        let mut shifts: Vec<(f32, f32)> = Vec::with_capacity(records.len());
        let mut nodes: Vec<NodeSnapshot> = Vec::with_capacity(records.len());
        let viewport = [0.0, 0.0, width as f32 / scale, height as f32 / scale];
        let mut ranges = Vec::new();
        let mut paint_styles = Vec::with_capacity(records.len());
        let mut input_layouts = Vec::new();
        let mut scroll_parents: Vec<Option<String>> = Vec::new();
        let parents = crate::layout::style::layout_parents(records);
        let hidden = crate::layout::style::hidden(records);
        let directions = crate::layout::style::directions(records, self.rtl);
        // Left out of the semantic tree: `ariaHidden` removes a whole subtree; a `role="img"`
        // speaks for its content, so what it draws is not spoken again; a modal leaves only itself.
        let mut silenced: Vec<bool> = Vec::with_capacity(records.len());
        for record in records {
            silenced.push(
                record.number(field::ARIA_HIDDEN) == Some(1.0)
                    || record.parent.is_some_and(|parent| {
                        silenced[parent] || records[parent].string(field::ROLE) == Some("img")
                    }),
            );
        }
        // A modal dialog in the top layer: assistive tech reaches only it and its containers.
        let in_top_layer = |mut at: Option<usize>| {
            while let Some(index) = at {
                if records[index].number(field::TOP_LAYER).is_some() {
                    return true;
                }
                at = records[index].parent;
            }
            false
        };
        if let Some(modal) = (0..records.len()).rev().find(|&index| {
            records[index].number(field::MODAL) == Some(1.0)
                && !hidden[index]
                && in_top_layer(Some(index))
        }) {
            let mut around = vec![false; records.len()];
            let mut at = Some(modal);
            while let Some(index) = at {
                around[index] = true;
                at = records[index].parent;
            }
            let mut inside = vec![false; records.len()];
            for (index, record) in records.iter().enumerate() {
                inside[index] =
                    index == modal || record.parent.is_some_and(|parent| inside[parent]);
                silenced[index] |= !inside[index] && !around[index];
            }
        }
        let top_layer_z = |mut at: Option<usize>| -> i64 {
            while let Some(index) = at {
                if records[index].number(field::TOP_LAYER).is_some() {
                    return records[index]
                        .number(field::Z_INDEX)
                        .map(|v| v as i64)
                        .unwrap_or(0);
                }
                at = records[index].parent;
            }
            i64::MIN
        };
        let mut active_webviews: std::collections::HashMap<String, (usize, (bool, i64, usize))> =
            std::collections::HashMap::new();
        for (index, record) in records.iter().enumerate() {
            if record.tag == tag::WEBVIEW && !hidden[index] {
                let session = record.string(field::WEB_SESSION).unwrap_or_default();
                let rank = (in_top_layer(Some(index)), top_layer_z(Some(index)), index);
                match active_webviews.get(session) {
                    Some(&(_, prev_rank)) if prev_rank >= rank => {}
                    _ => {
                        active_webviews.insert(session.to_owned(), (index, rank));
                    }
                }
            }
        }
        let mut live_webviews: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut content_boxes: Vec<[f32; 4]> = Vec::with_capacity(records.len());
        let mut selectables = Vec::with_capacity(records.len());
        let mut stickies = Vec::with_capacity(records.len());
        let mut anchors = Vec::with_capacity(records.len());
        let mut anchor_insets = Vec::with_capacity(records.len());
        let mut run_rects: std::collections::HashMap<usize, Vec<[f32; 4]>> =
            std::collections::HashMap::new();
        // A link run's glyph box per line, from the ascent to just under the underline and
        // without whitespace hanging at a break: what its focus ring hugs.
        let mut ring_rects: std::collections::HashMap<usize, Vec<(usize, [f32; 4])>> =
            std::collections::HashMap::new();
        let transforms = records
            .iter()
            .map(|record| {
                record
                    .get(field::TRANSFORM)
                    .map(crate::scene::transform::StaticTransform::parse)
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        // A control repaints on press when it or a descendant has pressed paint (`group-active:`).
        let mut group_pressed = vec![false; records.len()];
        for (index, record) in records.iter().enumerate().rev() {
            if (record.has_state(crate::protocol::state::GROUP_PRESSED) || group_pressed[index])
                && let Some(parent) = record.parent
            {
                group_pressed[parent] = true;
            }
        }
        // A zero scale hides paint and hits for its subtree but keeps layout and semantics.
        let mut collapsed: Vec<bool> = Vec::with_capacity(records.len());
        for (index, record) in records.iter().enumerate() {
            collapsed.push(
                hidden[index]
                    || transforms[index].is_some_and(|t| t.collapsed())
                    || record.parent.is_some_and(|parent| collapsed[parent]),
            );
        }
        // Each node's nearest surface. A lifted one (a dialog, a menu, the floor of a page that
        // floats) hands its contents its own roles; only another surface background changes that,
        // never a filled control's.
        let floor = crate::theme::floor(self.floats);
        let mut grounds: Vec<Role> = Vec::with_capacity(records.len());
        for record in records {
            let around = match record.parent {
                Some(parent) => grounds[parent],
                // A background of the page's own is taken as written.
                None if paints_ground(record) => Role::Canvas,
                None => floor,
            };
            let own = surface_role(record.string(field::BACKGROUND));
            grounds.push(own.map_or(around, |own| own.under(around)));
        }
        let mut scoped: Vec<(Role, crate::theme::Palette)> = Vec::new();
        for ground in &grounds {
            if crate::theme::redraws(*ground) && !scoped.iter().any(|(known, _)| known == ground) {
                scoped.push((*ground, palette.under(*ground)));
            }
        }
        for (index, record) in records.iter().enumerate() {
            let palette = scoped
                .iter()
                .find(|(ground, _)| *ground == grounds[index])
                .map_or(&palette, |(_, palette)| palette);
            // `currentColor` is what this node's text paints in.
            let color = |value: &str| match value {
                "currentColor" => palette.ink(inks[index]),
                value => palette.resolve(value),
            };
            let mut layout = *tree.layout(ids[index]).map_err(|e| e.to_string())?;
            // Taffy stretches a child to its parent minus margins, which can go below zero.
            layout.size.width = layout.size.width.max(0.0);
            layout.size.height = layout.size.height.max(0.0);
            layout.padding.left += layout.border.left;
            layout.padding.right += layout.border.right;
            layout.padding.top += layout.border.top;
            layout.padding.bottom += layout.border.bottom;
            let [tx, ty] = transforms[index]
                .map(|t| t.translation([layout.size.width, layout.size.height]))
                .unwrap_or_default();
            let ((ex, ey), (sx, sy)) = parents[index]
                .map(|p| (exact[p], shifts[p]))
                .unwrap_or_default();
            let unrounded = tree.unrounded_layout(ids[index]).location;
            let (ex, ey) = (ex + unrounded.x, ey + unrounded.y);
            let (sx, sy) = (sx + tx, sy + ty);
            exact.push((ex, ey));
            shifts.push((sx, sy));
            // Taffy's rounding: half up, also below zero.
            let x = (ex + 0.5).floor() + sx;
            let y = (ey + 0.5).floor() + sy;
            let identity = identities[index].clone();
            let bounds = [x, y, layout.size.width, layout.size.height];
            // Nested percentages can multiply otherwise bounded authored lengths.
            if [
                x,
                y,
                x + layout.size.width,
                y + layout.size.height,
                layout.size.width,
                layout.size.height,
            ]
            .iter()
            .any(|value| {
                !value.is_finite()
                    || value.abs() > 1e12
                    || !(value * scale).is_finite()
                    || (value * scale).abs() > 1e12
            }) {
                return Err("VIEW_LIMIT: layout geometry exceeds coordinate budget".into());
            }

            let border_widths = [
                layout.border.top,
                layout.border.right,
                layout.border.bottom,
                layout.border.left,
            ];
            let default_radius = record.number(field::RADIUS).unwrap_or(
                if matches!(record.tag, tag::INPUT | tag::TEXTAREA | tag::SELECT) {
                    12.0
                } else {
                    0.0
                },
            );
            let authored = crate::layout::style::radius_corners(record, directions[index])
                .map(|id| record.number(id).unwrap_or(default_radius));
            let geometry = if authored.iter().all(|r| *r == authored[0]) {
                crate::scene::border::Border::new(bounds, border_widths, authored[0])
            } else {
                crate::scene::border::Border::with_radii(
                    bounds,
                    border_widths,
                    authored.map(|r| [r; 2]),
                )
            };
            let corners = (!authored.iter().all(|r| *r == authored[0]))
                .then(|| geometry.outer.radii.map(|pair| pair.map(|v| v as f32)));
            let radius = authored[0];
            let border = border_widths
                .iter()
                .any(|w| *w > 0.0)
                .then_some(geometry.clone());
            let clips_content = record.tag == tag::CANVAS;
            let content_clip =
                (border.is_some() || corners.is_some() || clips_content).then(|| ClipSnapshot {
                    bounds: geometry.inner.bounds.map(|v| v as f32),
                    radius: 0.0,
                    radii: Some(geometry.inner.radii.map(|pair| pair.map(|v| v as f32))),
                    transform: None,
                });
            let control_bounds = content_clip.map(|clip| clip.bounds).unwrap_or(bounds);
            let visible_bounds = intersect(bounds, viewport);
            let scroll_parent = parents[index].and_then(|p| scroll_parents[p].clone());
            let scroll = crate::layout::style::scrolls(record).then(|| {
                let axis = if record.string(field::SCROLL_AXIS) == Some("horizontal") {
                    ScrollAxis::Horizontal
                } else {
                    ScrollAxis::Vertical
                };
                let max_offset = match axis {
                    ScrollAxis::Horizontal => layout.scroll_width(),
                    ScrollAxis::Vertical => layout.scroll_height(),
                };
                let horizontal = axis == ScrollAxis::Horizontal;
                let span = tree
                    .children(ids[index])
                    .unwrap_or_default()
                    .into_iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(start, end), child| {
                        let Ok(child) = tree.layout(child) else {
                            return (start, end);
                        };
                        let (at, size, before, after) = if horizontal {
                            let m = child.margin;
                            (child.location.x, child.size.width, m.left, m.right)
                        } else {
                            let m = child.margin;
                            (child.location.y, child.size.height, m.top, m.bottom)
                        };
                        (start.min(at - before), end.max(at + size + after))
                    });
                ScrollSnapshot {
                    placement: None,
                    extent: (span.1 - span.0).max(0.0),
                    row_gap: if record.tag == tag::LIST {
                        record.number(field::GAP).unwrap_or(0.0)
                    } else {
                        0.0
                    },
                    rtl: axis == ScrollAxis::Horizontal && directions[index],
                    contain: matches!(record.string(field::OVERSCROLL), Some("contain" | "none")),
                    content_insets: [
                        layout.padding.top,
                        layout.padding.right,
                        layout.padding.bottom,
                        layout.padding.left,
                    ],
                    content_size: [
                        (layout.size.width - layout.padding.left - layout.padding.right).max(0.0),
                        (layout.size.height - layout.padding.top - layout.padding.bottom).max(0.0),
                    ],
                    axis,
                    on_scroll_edge: record
                        .fields
                        .iter()
                        .find(|(id, _)| *id == field::SCROLL_EDGE_ACTION)
                        .and_then(|(_, v)| v.as_u64()),
                    snap_stop: record.string(field::SNAP_STOP) == Some("always"),
                    snap_index: record.number(field::SNAP_INDEX).map(|index| index as usize),
                    on_snap: record
                        .fields
                        .iter()
                        .find(|(id, _)| *id == field::ON_SNAP_CHANGE)
                        .and_then(|(_, v)| v.as_u64())
                        .filter(|handle| *handle != 0),
                    on_visible: record
                        .fields
                        .iter()
                        .find(|(id, _)| *id == field::ON_VISIBLE_CHANGE)
                        .and_then(|(_, v)| v.as_u64())
                        .filter(|handle| *handle != 0),
                    glide: None,
                    parent: scroll_parent.clone(),
                    offset: 0.0,
                    max_offset,
                    snap: Vec::new(),
                    id: record
                        .string(field::LIST_ID)
                        .map(str::to_owned)
                        .unwrap_or_else(|| identity.to_string()),
                }
            });
            scroll_parents.push(
                scroll
                    .as_ref()
                    .map(|s| s.id.clone())
                    .or(scroll_parent.clone()),
            );
            origins.push((x, y));
            content_boxes.push([
                x + layout.padding.left,
                y + layout.padding.top,
                (layout.size.width - layout.padding.left - layout.padding.right).max(0.0),
                (layout.size.height - layout.padding.top - layout.padding.bottom).max(0.0),
            ]);
            anchors.push(record.string(field::ANCHOR_TO).map(|target| {
                let (target, part) = crate::scene::anchor::AnchorPart::split(target);
                let area = record.string(field::ANCHOR_AREA);
                let m = layout.margin;
                crate::scene::anchor::Anchoring {
                    target: anchor_identity(records, identities, target),
                    area: crate::scene::anchor::Area::parse(area, directions[index]),
                    margin: [m.top, m.right, m.bottom, m.left],
                    part,
                }
            }));
            anchor_insets.push(crate::scene::anchor::AnchorInset::of(
                record,
                directions[index],
                |at| {
                    let mut at = at;
                    loop {
                        at = parents[at]?;
                        if anchors[at].is_some() {
                            return Some(at);
                        }
                    }
                },
                index,
                || {
                    let parent = parents[index]?;
                    let (x, y) = origins[parent];
                    let layout = tree.layout(ids[parent]).ok()?;
                    Some([
                        x + layout.border.left,
                        y + layout.border.top,
                        x + layout.size.width - layout.border.right,
                        y + layout.size.height - layout.border.bottom,
                    ])
                },
            ));
            stickies.push((record.string(field::POSITION) == Some("sticky")).then(|| {
                let rtl = directions[index];
                let side = |physical, left| {
                    crate::layout::style::side(
                        record,
                        physical,
                        field::INSET_INLINE_START,
                        field::INSET_INLINE_END,
                        left,
                        rtl,
                    )
                };
                let along = |axis| {
                    let mut scroll = parents[index];
                    while let Some(ancestor) =
                        scroll.filter(|a| !crate::layout::style::scrolls_along(&records[*a], axis))
                    {
                        scroll = parents[ancestor];
                    }
                    scroll
                };
                let insets = [
                    record.number(field::INSET_TOP),
                    record.number(side(field::INSET_RIGHT, false)),
                    record.number(field::INSET_BOTTOM),
                    record.number(side(field::INSET_LEFT, true)),
                ];
                // An axis with no inset holds to nothing: a sticky first column moves with its row.
                let held = |axis: usize, a: usize, b: usize| {
                    (insets[a].is_some() || insets[b].is_some())
                        .then(|| along(axis))
                        .flatten()
                };
                let scroll = [held(0, 1, 3), held(1, 0, 2)];
                let parent = parents[index].unwrap_or(0);
                crate::scene::sticky::Sticky {
                    scroll,
                    insets,
                    container: Some(content_boxes[parent]),
                    contained: scroll.map(|scroll| scroll != Some(parent)),
                }
            }));
            let paint_start = commands.len();
            let mut paint_style = PaintStyle {
                glass_edge: record
                    .string(field::SCROLL_EDGE_EFFECT)
                    .and_then(crate::scene::chrome_material::Edge::parse),
                foreground: palette.ink(inks[index]).unwrap_or([0, 0, 0, 255]),
                own_color: record
                    .string(field::COLOR)
                    .is_some_and(|value| value != "currentColor"),
                transform: transforms[index],
                corners,
                radius,
                shadows: Some(Vec::new()),
                ..Default::default()
            };
            if let Some(source) = record.get(field::BOX_SHADOW) {
                for shadow in crate::scene::shadow::BoxShadow::parse(source)?
                    .into_iter()
                    .rev()
                {
                    let color = color(&shadow.color)?;
                    if color[3] != 0 {
                        if let Some(corners) = corners {
                            if let Some(mut raster) = self.shadow_cache.get(
                                [bounds[2], bounds[3]],
                                corners.map(|r| r[0]),
                                &shadow,
                                color,
                                scale,
                                crate::protocol::limits::SHADOW_MASK_BYTES - shadow_bytes,
                            )? {
                                let identity = Arc::as_ptr(raster.bitmap.pixels()) as usize;
                                if shadow_masks.insert(identity) {
                                    shadow_bytes += raster.bitmap.byte_len();
                                }
                                raster.bounds[0] += bounds[0];
                                raster.bounds[1] += bounds[1];
                                paint_style.shadows = None;
                                commands.push(Paint::RasterShadow { raster });
                            }
                        } else {
                            if let Some(layers) = &mut paint_style.shadows {
                                layers.push(commands.len());
                            }
                            commands.push(Paint::Shadow {
                                shadow,
                                color,
                                bounds,
                                radius,
                            });
                        }
                    }
                }
            }

            // `bg-clip-text`: the text's background paints its glyphs instead of its box.
            let clip_text =
                record.tag == tag::TEXT && record.string(field::BACKGROUND_CLIP) == Some("text");
            let mut text_fill: Option<[u8; 4]> = None;
            let mut text_gradient: Option<Arc<crate::scene::gradient::GradientBrush>> = None;
            // A pressed opaque fill with no `active:` style deepens, as a switch's track does;
            // the translucent press layer is only for clear or soft fills, which it cannot lighten.
            let mut default_press = false;
            if let Some(background) = record.string(field::BACKGROUND).or(
                if matches!(
                    record.tag,
                    tag::INPUT | tag::TEXTAREA | tag::SELECT | tag::WEBVIEW
                ) {
                    Some("surface")
                } else if index == 0 {
                    Some(floor.name())
                } else {
                    None
                },
            ) {
                let [mut r, mut g, mut b, a] = color(background)?;
                // A field is not a button: pressing it places a caret, so it deepens nothing.
                default_press = a == 255
                    && index > 0
                    && !matches!(
                        record.tag,
                        tag::INPUT | tag::TEXTAREA | tag::SELECT | tag::WEBVIEW
                    )
                    && !clip_text
                    && record.string(field::BACKGROUND).is_some()
                    && !record.has_state(crate::protocol::state::PRESSED);
                if default_press
                    && record.number(field::ENABLED) != Some(0.0)
                    && pressed_identity.as_deref() == identities.get(index).map(|id| &**id)
                {
                    [r, g, b, _] =
                        crate::scene::slider::pressed_fill(background, [r, g, b, a], palette);
                }
                if clip_text {
                    text_fill = Some([r, g, b, a]);
                } else {
                    paint_style.background = Some(commands.len());
                    commands.push(Paint::Rect {
                        corners,
                        color: [r, g, b, a],
                        bounds: [x, y, layout.size.width, layout.size.height],
                        radius,
                    });
                }
            }
            if let Some(source) = record.get(field::BACKGROUND_GRADIENT)
                && let Some(gradient) =
                    crate::scene::gradient::BackgroundGradient::parse_with(source, palette)?
            {
                paint_style.gradient = true;
                if clip_text {
                    let bounds = [x, y, layout.size.width, layout.size.height];
                    text_gradient = Some(Arc::new(gradient.brush(bounds)));
                    paint_style.text_gradient = Some((Arc::new(gradient.clone()), bounds));
                } else {
                    commands.push(Paint::Gradient {
                        corners,
                        gradient: Arc::new(gradient),
                        bounds: [x, y, layout.size.width, layout.size.height],
                        radius,
                    });
                }
            }
            if border.is_some() {
                let editor = matches!(record.tag, tag::INPUT | tag::TEXTAREA | tag::SELECT);
                let tint = match record.string(field::BORDER_COLOR) {
                    Some(value) => value,
                    None if editor => "line-strong",
                    None => "currentColor",
                };
                paint_style.border = Some(commands.len());
                commands.push(Paint::Border {
                    corners,
                    color: color(tint)?,
                    bounds,
                    widths: border_widths,
                    radius,
                    style: crate::scene::border::LineStyle::from_wire(
                        record.string(field::BORDER_STYLE),
                    ),
                });
            }
            let ring = match record
                .get(field::RING)
                .map(crate::scene::ring::Ring::parse)
                .transpose()?
                .flatten()
            {
                Some(ring) => ring.resolve(color)?,
                None => Default::default(),
            };
            let target = crate::scene::ring::RingBox {
                bounds,
                radius,
                corners,
                border: border_widths,
            };
            let start = commands.len();
            ring.paint(&target, &mut commands);
            paint_style.ring = Some(crate::scene::retained::RingSlot {
                commands: start..commands.len(),
                value: ring,
                border: border_widths,
            });
            if record.tag == tag::VECTOR {
                let source = record.fields.vector()?;
                let vector_bounds = [
                    control_bounds[0] + layout.padding.left,
                    control_bounds[1] + layout.padding.top,
                    (control_bounds[2] - layout.padding.left - layout.padding.right).max(0.0),
                    (control_bounds[3] - layout.padding.top - layout.padding.bottom).max(0.0),
                ];
                let cache_key = (
                    Arc::as_ptr(&source) as usize,
                    vector_bounds.map(f32::to_bits),
                    scale.to_bits(),
                );
                let (vector, shapes, work) = if let Some(cached) = self
                    .vector_cache
                    .get_mut(&cache_key)
                    .filter(|cached| cached.palette == *palette)
                {
                    cached.used = self.ink_pass;
                    (cached.vector.clone(), cached.shapes.clone(), cached.work)
                } else {
                    let vector = source.painted(palette);
                    let (resolved, work) = vector.resolved_shapes(vector_bounds)?;
                    let mut shapes = Vec::with_capacity(resolved.len());
                    for (path, tint) in resolved {
                        let box_ = path.control_box();
                        if !path.is_finite()
                            || [box_.x0, box_.y0, box_.x1, box_.y1]
                                .iter()
                                .any(|value| value.abs() * f64::from(scale.max(1.0)) > 1e12)
                        {
                            return Err(
                                "VIEW_LIMIT: vector geometry exceeds coordinate budget".into()
                            );
                        }
                        shapes.push((Arc::new(path), tint));
                    }
                    if self.vector_cache.len() < VECTOR_ENTRIES {
                        self.vector_cache.insert(
                            cache_key,
                            crate::layout::CachedVector {
                                _source: source,
                                palette: palette.clone(),
                                vector: vector.clone(),
                                shapes: shapes.clone(),
                                work,
                                used: self.ink_pass,
                            },
                        );
                    }
                    (vector, shapes, work)
                };
                let values = vector.values(|tint| match tint {
                    crate::scene::vector::Tint::Color(tint) => color(tint).ok(),
                    crate::scene::vector::Tint::Gradient(_) => None,
                });
                let mut slot = crate::scene::retained::VectorSlot {
                    commands: Vec::with_capacity(shapes.len()),
                    vector,
                    values: Arc::new(values),
                    bounds: vector_bounds,
                };
                vector_work += work;
                if vector_work > crate::protocol::limits::VECTOR_WORK {
                    return Err("VIEW_LIMIT: vector geometry budget exceeded".into());
                }
                for (path, tint) in shapes {
                    let (tint, gradient) = match tint {
                        crate::scene::vector::Tint::Color(tint) => (color(&tint)?, None),
                        crate::scene::vector::Tint::Gradient(brush) => ([0; 4], Some(brush)),
                    };
                    // Clipped at the border box: padding gives a stroke on an edge point room.
                    slot.commands.push(commands.len());
                    commands.push(Paint::Vector {
                        path,
                        color: tint,
                        gradient,
                        bounds,
                    });
                }
                paint_style.vector = Some(slot);
            }
            // Always one canvas paint, drawn or not, so a new drawing replaces it in place.
            if let Some(id) = crate::scene::canvas::id_of(record) {
                let drawing = self
                    .canvases
                    .get(id)
                    .cloned()
                    .unwrap_or_else(crate::scene::canvas::Drawing::none);
                let content = [
                    control_bounds[0] + layout.padding.left,
                    control_bounds[1] + layout.padding.top,
                    (control_bounds[2] - layout.padding.left - layout.padding.right).max(0.0),
                    (control_bounds[3] - layout.padding.top - layout.padding.bottom).max(0.0),
                ];
                // Roles resolve here, so an appearance change repaints without a redraw.
                let inks = crate::scene::canvas::inks(&drawing, palette.ink(inks[index])?, color)?;
                commands.push(Paint::Canvas {
                    id,
                    drawing: crate::scene::canvas::Shared(drawing),
                    inks,
                    origin: [content[0], content[1]],
                    bounds: content,
                });
                // A WebGPU canvas's frames: the ring its page draws into, shown through a player
                // at the canvas's own scale from the top-left (D1).
                #[cfg(feature = "gpu")]
                {
                    let key = crate::webgpu::ring::key(self.videos.scope(), id as i64);
                    if let Some(ring) = crate::webgpu::ring::existing(&key) {
                        crate::renderer::video_configure(
                            &key,
                            Ok(crate::scene::video::Media::Canvas(key.clone())),
                        );
                        let milli = (ring.scale() * 1000.0).round().clamp(1.0, 65535.0) as u16;
                        commands.push(Paint::Video {
                            player: key,
                            bounds: content,
                            radius: 0.0,
                            fit: crate::scene::image::Fit::Pixels(milli),
                            position: [0.0, 0.0],
                        });
                    }
                }
            }
            let range = if record.tag == tag::SLIDER {
                let mut range = crate::SliderSnapshot::from_record(record)?;
                let half = crate::scene::slider::widest_thumb(record)? / 2.0;
                range.inset = if range.vertical {
                    [layout.padding.bottom + half, layout.padding.top + half]
                } else {
                    [layout.padding.left + half, layout.padding.right + half]
                };
                Some(range)
            } else {
                None
            };
            if let Some(range) = &range {
                let accent = match record.string(field::COLOR) {
                    Some("currentColor") => paint_style.foreground,
                    value => color(value.unwrap_or("accent-solid"))?,
                };
                let [x, y, w, h] = control_bounds;
                let first = commands.len();
                // A vertical slider is the horizontal one drawn along its height, then turned.
                let frame = if range.vertical {
                    let center = x
                        + layout.padding.left
                        + (w - layout.padding.left - layout.padding.right).max(0.0) / 2.0;
                    [y, h, center]
                } else {
                    let center = y
                        + layout.padding.top
                        + (h - layout.padding.top - layout.padding.bottom).max(0.0) / 2.0;
                    [x, w, center]
                };
                let mut parts = crate::scene::slider::paint(
                    range,
                    record,
                    frame,
                    accent,
                    palette,
                    self.shows_glass && !in_glass(records, index),
                    &mut commands,
                )?;
                if range.vertical {
                    crate::scene::slider::turn_up(&mut commands[first..], 2.0 * y + h);
                    parts.vertical = true;
                }
                paint_style.slider = Some(parts);
            }
            let mut text_offset_y = 0.0;
            // Where the text's lines start across its content box: a right or centred line moved
            // onto the rounded box. Selection and hit testing read it as paint does.
            let mut text_offset_x = 0.0;
            let mut full_input = None;
            let mut broken_at = 0.0;
            let mut highlights = Vec::new();
            let text_start = commands.len();
            // Whether the text shows less than all of itself: cut with an ellipsis or at its line limit.
            let mut truncated = false;
            let mut ellipsized = false;
            if let Some(text) = &mut layouts[index] {
                let started = std::time::Instant::now();
                // Lines break at the unrounded width layout measured them at: the rounded box
                // can be a fraction narrower and wrap a line the row has no height for. The box
                // stays rounded, so start-aligned ink may sit a fraction past its edge.
                let exact = tree.unrounded_layout(ids[index]);
                let content_width = (exact.size.width
                    - exact.padding.left
                    - exact.padding.right
                    - exact.border.left
                    - exact.border.right
                    - check_reserve(record))
                .max(0.0);
                broken_at = content_width;
                // Here `layout`'s padding already holds its border; `exact`'s does not.
                let painted_width = (layout.size.width
                    - layout.padding.left
                    - layout.padding.right
                    - check_reserve(record))
                .max(0.0);
                // Overflowing single-line editors retain a nonnegative text origin;
                // caret scrolling, not alignment, reveals the hidden text.
                let alignment_width = if matches!(record.tag, tag::INPUT) {
                    content_width.max(text.full_width())
                } else {
                    content_width
                };
                // A select's label is one line, cut with an ellipsis. An input cuts its
                // placeholder, and its value only while unfocused: an editor scrolls instead.
                let select = record.tag == tag::SELECT;
                let editing = record.tag == tag::INPUT
                    && !record.string(field::INPUT_VALUE).unwrap_or("").is_empty()
                    && editing_identity.as_deref() == identities.get(index).map(|id| &**id);
                // A clamp that cuts ends in an ellipsis, as CSS's does.
                if (select
                    || record.string(field::TEXT_OVERFLOW) == Some("ellipsis")
                    || record.get(field::TEXT_LINES).is_some())
                    && !editing
                    && let Some(short) = self.ellipsize(
                        record,
                        &styles[index],
                        &texts[index],
                        &paragraphs[index]
                            .iter()
                            .flat_map(|p| p.runs.iter())
                            .map(|(run, range)| (range.clone(), &styles[*run]))
                            .collect::<Vec<_>>(),
                        content_width,
                        if select {
                            Some(1)
                        } else {
                            record.number(field::TEXT_LINES).map(|n| n as usize)
                        },
                    )
                {
                    truncated = true;
                    ellipsized = true;
                    // Taps and caret placement still map against the whole value.
                    if record.tag == tag::INPUT {
                        let mut full = std::mem::replace(text, short);
                        self.text_cache.break_lines(
                            &mut full,
                            Some(alignment_width),
                            Some(styles[index].align),
                            Default::default(),
                        );
                        full_input = Some(full);
                    } else {
                        *text = short;
                    }
                }
                let width = if full_input.is_some() {
                    content_width
                } else {
                    alignment_width
                };
                // A cut was made for the lines plain wrapping gives it.
                let wrap = if ellipsized {
                    Default::default()
                } else {
                    crate::text::cache::Wrap::of(record, &styles[index])
                };
                self.text_cache
                    .break_lines(text, Some(width), Some(styles[index].align), wrap);
                let placeholder = matches!(record.tag, tag::INPUT | tag::TEXTAREA | tag::SELECT)
                    && record.string(field::INPUT_VALUE).unwrap_or("").is_empty();
                let own = record
                    .string(field::PLACEHOLDER_COLOR)
                    .filter(|tint| placeholder && *tint != "currentColor")
                    .map(crate::theme::Ink::text);
                let [r, g, b, a] = palette.ink(own.as_ref().unwrap_or(inks[index]))?;
                self.text_time += started.elapsed();

                // Right and centred lines, aligned within the unrounded width, move onto the
                // rounded box so they end on its painted edge. An editor keeps its origin, which
                // its caret and hit testing share.
                let end_shift = if matches!(record.tag, tag::INPUT | tag::TEXTAREA) {
                    0.0
                } else {
                    let rtl = text.is_rtl();
                    match styles[index].align {
                        parley::Alignment::Right => 1.0,
                        parley::Alignment::End if !rtl => 1.0,
                        parley::Alignment::Start if rtl => 1.0,
                        parley::Alignment::Center => 0.5,
                        _ => 0.0,
                    }
                } * (painted_width - content_width);
                let label_x = if matches!(record.tag, tag::CHECKBOX | tag::SWITCH)
                    && crate::layout::style::mark_on_left(record, directions[index])
                {
                    check_reserve(record)
                } else {
                    0.0
                } + end_shift;
                let label_y = if matches!(
                    record.tag,
                    tag::BUTTON | tag::INPUT | tag::CHECKBOX | tag::SWITCH | tag::SELECT
                ) {
                    ((layout.size.height
                        - layout.padding.top
                        - layout.padding.bottom
                        - text.height())
                        / 2.0)
                        .max(0.0)
                } else {
                    0.0
                };
                text_offset_y = label_y;
                text_offset_x = label_x;
                let broken = text.broken_id();
                let shown_lines = record
                    .number(field::TEXT_LINES)
                    .map(|n| n as usize)
                    .unwrap_or(usize::MAX);
                // A line past the limit with nothing on it, as after a final newline, loses nothing.
                truncated |= text
                    .lines()
                    .skip(shown_lines)
                    .any(|line| !line.text_range().is_empty());
                if record.tag == tag::TEXT
                    && (cfg!(test) || crate::engine::dev_globals())
                    && let Some(message) = text_overflow(
                        record,
                        text,
                        shown_lines,
                        label_x,
                        label_y,
                        [painted_width, content_boxes[index][3]],
                        || {
                            std::iter::successors(Some(index), |at| parents[*at])
                                .any(|at| clips(&records[at]))
                        },
                    )
                {
                    self.text_overflows
                        .push((identities[index].to_string(), message));
                }
                for (line_at, line) in text.lines().enumerate().take(shown_lines) {
                    let metrics = line.metrics();
                    let line_gap = text.gap_at(line.text_range().end);
                    let mut items = line.items().enumerate().peekable();
                    // One run is shaped in pieces, by font and by gap: its background and its
                    // line are drawn whole, so no seam shows between them.
                    let mut last = None;
                    let mut ruled: Option<[f32; 4]> = None;
                    while let Some((item_at, item)) = items.next() {
                        if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                            // In rich text the brush names the run record that owns these glyphs.
                            let owner = paragraphs[index]
                                .as_ref()
                                .and_then(|p| p.run_at(glyph_run.style().brush))
                                .unwrap_or(index);
                            // A gap belongs to the run before it only inside that run.
                            let gap = if text.has_gaps() {
                                text.gap_at(last_byte(&glyph_run))
                            } else {
                                0.0
                            };
                            let next = items.peek().and_then(|(_, item)| match item {
                                PositionedLayoutItem::GlyphRun(next) => Some(
                                    paragraphs[index]
                                        .as_ref()
                                        .and_then(|p| p.run_at(next.style().brush))
                                        .unwrap_or(index),
                                ),
                                _ => None,
                            });
                            let past = if next == Some(owner) { 0.0 } else { gap };
                            let extent = [
                                x + layout.padding.left + label_x + glyph_run.offset(),
                                y + layout.padding.top + label_y + metrics.block_min_coord,
                                glyph_run.advance() - past,
                                metrics.block_max_coord - metrics.block_min_coord,
                            ];
                            let joins = last.replace(owner) == Some(owner);
                            let join = |before: &mut [f32; 4]| {
                                before[2] = extent[0] + extent[2] - before[0];
                            };
                            if owner != index {
                                if let Some(background) = records[owner].string(field::BACKGROUND) {
                                    if joins
                                        && let Some(Paint::Rect { bounds, .. }) =
                                            highlights.last_mut()
                                    {
                                        join(bounds);
                                    } else {
                                        highlights.push(Paint::Rect {
                                            corners: None,
                                            color: if background == "currentColor" {
                                                palette.ink(inks[owner])?
                                            } else {
                                                color(background)?
                                            },
                                            bounds: extent,
                                            radius: 0.0,
                                        });
                                    }
                                }
                                let rects = run_rects.entry(owner).or_default();
                                match rects.last_mut() {
                                    Some(before) if joins => join(before),
                                    _ => rects.push(extent),
                                }
                                if records[owner].tag == tag::LINK {
                                    let font = glyph_run.run().font_metrics();
                                    let top =
                                        y + layout.padding.top + label_y + glyph_run.baseline()
                                            - font.ascent;
                                    let bottom =
                                        y + layout.padding.top + label_y + glyph_run.baseline()
                                            - font.underline_offset
                                            + font.underline_size.max(1.0 / scale)
                                            + 1.0;
                                    let origin = x + layout.padding.left + label_x;
                                    let (start, end) = if text.is_rtl() {
                                        (
                                            metrics.offset + metrics.hanging_advance,
                                            metrics.offset + metrics.advance,
                                        )
                                    } else {
                                        (
                                            metrics.offset,
                                            metrics.offset + metrics.advance
                                                - metrics.hanging_advance
                                                - line_gap,
                                        )
                                    };
                                    // Never past its own line, so it stays off the one above.
                                    let (top, bottom) =
                                        (top.max(extent[1]), bottom.min(extent[1] + extent[3]));
                                    let left = extent[0].max(origin + start);
                                    let right = (extent[0] + extent[2]).min(origin + end);
                                    if right > left {
                                        ring_rects.entry(owner).or_default().push((
                                            line_at,
                                            [left, top, right - left, bottom - top],
                                        ));
                                    }
                                }
                            }
                            let [r, g, b, a] = if owner == index {
                                [r, g, b, a]
                            } else {
                                palette.ink(inks[owner])?
                            };
                            let run = glyph_run.run();
                            let coordinates: Vec<i16> = run
                                .normalized_coords()
                                .iter()
                                .map(|v| v.to_bits())
                                .collect();
                            let mut advance = glyph_run.offset();
                            let baseline = glyph_run.baseline();
                            let glyphs = glyph_run.glyphs().map(move |g| {
                                let glyph = Glyph {
                                    id: g.id,
                                    x: x + layout.padding.left + label_x + advance + g.x,
                                    y: y + layout.padding.top + label_y + baseline - g.y,
                                };
                                advance += g.advance;
                                glyph
                            });
                            let glyphs: Vec<Glyph> = glyphs.collect();
                            let skew =
                                f64::from(run.synthesis().skew().unwrap_or(0.0).to_radians().tan());
                            let embolden = crate::text::outlines::emboldens(run);
                            // Ink is kept relative to the run's origin, so a moved text reuses it.
                            let origin = [
                                x + layout.padding.left + label_x,
                                y + layout.padding.top + label_y,
                            ];
                            let key = broken.map(|(shape, lines)| {
                                (
                                    shape,
                                    lines,
                                    line_at as u32,
                                    item_at as u32,
                                    scale.to_bits(),
                                )
                            });
                            let pass = self.ink_pass;
                            let cached = key.and_then(|key| self.ink_cache.get_mut(&key)).map(
                                |(ink, used)| {
                                    *used = pass;
                                    *ink
                                },
                            );
                            let ink = match cached {
                                // An empty ink means "unknown" and stays so wherever the run is.
                                Some(ink) => ink.map(|[ix, iy, w, h]| {
                                    if w > 0.0 && h > 0.0 {
                                        [ix + origin[0], iy + origin[1], w, h]
                                    } else {
                                        [0.0; 4]
                                    }
                                }),
                                None => {
                                    let ink = glyph_ink(
                                        run.font(),
                                        run.font_size(),
                                        &coordinates,
                                        &glyphs,
                                        skew as f32,
                                        (1.0 / scale).max(1.0),
                                    );
                                    if let Some(key) = key
                                        && self.ink_cache.len() < INK_ENTRIES
                                    {
                                        self.ink_cache.insert(
                                            key,
                                            (
                                                ink.map(|[ix, iy, w, h]| {
                                                    [ix - origin[0], iy - origin[1], w, h]
                                                }),
                                                pass,
                                            ),
                                        );
                                    }
                                    ink
                                }
                            };
                            // Synthesized bold draws past the regular outlines.
                            let ink = ink.map(|[ix, iy, w, h]| {
                                let d = if embolden && w > 0.0 && h > 0.0 {
                                    crate::scene::paint::embolden_reach(run.font_size())
                                } else {
                                    0.0
                                };
                                [ix - d, iy - d, w + 2.0 * d, h + 2.0 * d]
                            });
                            if !placeholder {
                                paint_style.texts.push((commands.len(), owner));
                            }
                            commands.push(Paint::Text {
                                ink,
                                gradient: text_gradient.clone(),
                                color: text_fill.unwrap_or([r, g, b, a]),
                                font: run.font().clone(),
                                size: run.font_size(),
                                coordinates,
                                skew,
                                embolden,
                                glyphs,
                            });
                            if let Some((owner, decoration)) = styles[owner].decoration {
                                let metrics = run.font_metrics();
                                let (offset, size) = match decoration {
                                    Decoration::LineThrough => {
                                        (metrics.strikethrough_offset, metrics.strikethrough_size)
                                    }
                                    Decoration::Underline => {
                                        (metrics.underline_offset, metrics.underline_size)
                                    }
                                };
                                let size = size.max(1.0 / scale);
                                let goes_on = next.is_some_and(|next| {
                                    styles[next].decoration == Some((owner, decoration))
                                });
                                let mut bounds = [
                                    x + layout.padding.left + label_x + glyph_run.offset(),
                                    y + layout.padding.top + label_y + baseline - offset,
                                    glyph_run.advance() - if goes_on { 0.0 } else { gap },
                                    size,
                                ];
                                let color =
                                    match records[owner].string(field::TEXT_DECORATION_COLOR) {
                                        Some(tint) if tint != "currentColor" => color(tint)?,
                                        _ => palette.ink(inks[owner])?,
                                    };
                                let style = crate::scene::border::LineStyle::from_wire(
                                    records[owner].string(field::TEXT_DECORATION_STYLE),
                                );
                                let rule = |bounds: [f32; 4]| {
                                    if style == crate::scene::border::LineStyle::Solid {
                                        Paint::Rect {
                                            corners: None,
                                            color,
                                            bounds,
                                            radius: 0.0,
                                        }
                                    } else {
                                        // A border with only a top edge draws that edge's
                                        // dashes or dots along the line.
                                        Paint::Border {
                                            corners: None,
                                            color,
                                            bounds,
                                            widths: [bounds[3], 0.0, 0.0, 0.0],
                                            radius: 0.0,
                                            style,
                                        }
                                    }
                                };
                                if let Some(before) = ruled.take() {
                                    if [before[1], before[3]] == [bounds[1], bounds[3]] {
                                        bounds[2] += bounds[0] - before[0];
                                        bounds[0] = before[0];
                                    } else {
                                        commands.push(rule(before));
                                    }
                                }
                                if goes_on {
                                    ruled = Some(bounds);
                                } else {
                                    commands.push(rule(bounds));
                                }
                            }
                        }
                    }
                }
            }
            selectables.push(
                layouts[index]
                    .as_ref()
                    .filter(|_| {
                        // Truncated text paints a different string than it holds. A text with an
                        // `id` keeps its layout too, so a press over it can say where it landed.
                        record.tag == tag::TEXT
                            && (styles[index].select != 0
                                || record.get(field::ELEMENT_ID).is_some())
                            && record.string(field::TEXT_OVERFLOW) != Some("ellipsis")
                            && !ellipsized
                            && !collapsed[index]
                    })
                    .map(|text| {
                        Arc::new(crate::scene::retained::SelectableText {
                            layout: text.shared(),
                            origin: [
                                x + layout.padding.left + text_offset_x,
                                y + layout.padding.top + text_offset_y,
                            ],
                            content: [
                                x + layout.padding.left,
                                y + layout.padding.top,
                                (layout.size.width - layout.padding.left - layout.padding.right)
                                    .max(0.0),
                                (layout.size.height - layout.padding.top - layout.padding.bottom)
                                    .max(0.0),
                            ],
                            text: texts[index].clone(),
                            places: text.places(),
                            isolated_runs: paragraphs[index]
                                .as_ref()
                                .filter(|p| {
                                    p.runs.iter().any(|(r, _)| {
                                        matches!(
                                            styles[*r].run_dir,
                                            crate::text::style::RunDirection::Ltr
                                                | crate::text::style::RunDirection::Rtl
                                        )
                                    }) || (p.runs.iter().any(|(r, _)| {
                                        styles[*r].run_dir == crate::text::style::RunDirection::Auto
                                    }) && (styles[index].rtl
                                        || p.text.bytes().any(|b| b >= 0x80)))
                                })
                                .map(|p| {
                                    p.runs
                                        .iter()
                                        .filter(|(r, _)| {
                                            styles[*r].run_dir
                                                != crate::text::style::RunDirection::Inherit
                                        })
                                        .map(|(_, range)| range.clone())
                                        .collect()
                                })
                                .unwrap_or_default(),
                        })
                    }),
            );
            // Run backgrounds sit under every glyph of the paragraph.
            commands.splice(text_start..text_start, highlights);
            if matches!(record.tag, tag::CHECKBOX | tag::SWITCH)
                && !(record.tag == tag::CHECKBOX && button_hashes.contains_key(&index))
            {
                let checked = record.number(field::CHECKED) == Some(1.0);
                let mixed = record.number(field::MIXED) == Some(1.0);
                // A read-only control has no handler, yet draws at full strength.
                let enabled = record.number(field::ENABLED) != Some(0.0)
                    && (record.number(field::ON_CHECKED_CHANGE).is_some()
                        || record.number(field::READ_ONLY) == Some(1.0));
                // A disabled control that is on stays recognisably on, at reduced strength.
                let accent = {
                    let [r, g, b, a] = palette.role(Role::AccentSolid);
                    [
                        r,
                        g,
                        b,
                        if enabled {
                            a
                        } else {
                            (f32::from(a) * 0.4) as u8
                        },
                    ]
                };
                // A disabled ring keeps the outline's shape at reduced strength, as the accent does:
                // the faint hairline colour reads as a missing control, not an unavailable one.
                let neutral = {
                    let [r, g, b, a] = palette.role(Role::LineStrong);
                    [
                        r,
                        g,
                        b,
                        if enabled {
                            a
                        } else {
                            (f32::from(a) * 0.6) as u8
                        },
                    ]
                };
                let cy = y
                    + layout.padding.top
                    + (layout.size.height - layout.padding.top - layout.padding.bottom).max(0.0)
                        / 2.0;
                let pressed =
                    enabled && pressed_identity.as_deref() == identities.get(index).map(|id| &**id);
                // A filled mark pressed deepens to the pressed solid; an empty one takes the layer.
                let accent_pressed = palette.role(Role::AccentSolidPressed);
                let fill = if pressed { accent_pressed } else { accent };
                let focused = enabled
                    && self.focus_visible
                    && focused_identity.as_deref() == identities.get(index).map(|id| &**id);
                // The drawn indicator and its corner radius: press and focus follow its shape.
                let mut indicator = if record.tag == tag::CHECKBOX {
                    ([x + layout.padding.left, cy - 12.0, 24.0, 24.0], 5.0)
                } else {
                    // The switch's track, set once its parts are drawn.
                    ([0.0; 4], 0.0)
                };
                if record.tag == tag::CHECKBOX {
                    let cx = if crate::layout::style::mark_on_left(record, directions[index]) {
                        x + layout.padding.left
                    } else {
                        x + layout.size.width - layout.padding.right - 24.0
                    };
                    commands.push(Paint::Rect {
                        corners: None,
                        color: if checked || mixed { fill } else { neutral },
                        bounds: [cx, cy - 12.0, 24.0, 24.0],
                        radius: 5.0,
                    });
                    if mixed {
                        // Partly checked: a dash in the check mark's ink.
                        commands.push(Paint::Stroke {
                            color: palette.role(Role::OnAccentSolid),
                            points: vec![[cx + 7.0, cy], [cx + 17.0, cy]],
                            width: 2.5,
                        });
                    } else if checked {
                        commands.push(Paint::Stroke {
                            color: palette.role(Role::OnAccentSolid),
                            points: vec![
                                [cx + 6.0, cy],
                                [cx + 10.0, cy + 4.0],
                                [cx + 18.0, cy - 5.0],
                            ],
                            width: 2.5,
                        });
                    } else {
                        commands.push(Paint::Rect {
                            corners: None,
                            color: color(record.string(field::BACKGROUND).unwrap_or("surface"))?,
                            bounds: [cx + 2.0, cy - 10.0, 20.0, 20.0],
                            radius: 3.0,
                        });
                    }
                    if pressed && !(checked || mixed) {
                        commands.push(Paint::Rect {
                            corners: None,
                            color: press_layer,
                            bounds: [cx, cy - 12.0, 24.0, 24.0],
                            radius: 5.0,
                        });
                    }
                } else {
                    let (slots, track, radius) = crate::scene::slider::paint_switch(
                        &crate::scene::slider::Switch {
                            right: {
                                // Composed, the reserve is in the padding on the track's side.
                                let composed =
                                    crate::layout::style::composed_switch(records, index);
                                let reserve = if composed { check_reserve(record) } else { 0.0 };
                                if crate::layout::style::mark_on_left(record, directions[index]) {
                                    x + layout.padding.left - reserve
                                        + crate::scene::slider::switch_track(record)[0]
                                } else {
                                    x + layout.size.width - layout.padding.right + reserve
                                }
                            },
                            center: cy,
                            checked,
                            pressed,
                            rtl: directions[index],
                            on: accent,
                            on_pressed: accent_pressed,
                            off: neutral,
                            press_layer,
                            shows_glass: self.shows_glass && !in_glass(records, index),
                        },
                        record,
                        palette,
                        &mut commands,
                    )?;
                    paint_style.slider = Some(slots);
                    indicator = (track, radius);
                }
                // An authored `focus-visible:` style, on the control or a part, replaces the built-in ring.
                if focused && !record.has_state(crate::protocol::state::FOCUS_VISIBLE) {
                    // A focus ring 2 px outside the indicator, as the platform rings other controls.
                    let ([ix, iy, iw, ih], radius) = indicator;
                    commands.push(Paint::Border {
                        corners: None,
                        color: palette.role(Role::Focus),
                        bounds: [ix - 4.0, iy - 4.0, iw + 8.0, ih + 8.0],
                        widths: [2.0; 4],
                        radius: radius + 4.0,
                        style: crate::scene::border::LineStyle::Solid,
                    });
                }
            }
            if record.tag == tag::IMAGE {
                let fit = match record.string(field::IMAGE_FIT) {
                    Some("contain") => crate::scene::image::Fit::Contain,
                    Some("fill") => crate::scene::image::Fit::Fill,
                    _ => crate::scene::image::Fit::Cover,
                };
                let position = record
                    .get(field::IMAGE_POSITION)
                    .and_then(crate::protocol::image_position)
                    .unwrap_or([0.5, 0.5]);
                // A small stand-in, scaled smooth, shows until the image covers it.
                if let Some(placeholder) = record.string(field::IMAGE_PLACEHOLDER) {
                    commands.push(Paint::Image {
                        src: placeholder.to_owned(),
                        bounds: control_bounds,
                        radius: if content_clip.is_some() { 0.0 } else { radius },
                        fit,
                        position,
                    });
                }
                commands.push(Paint::Image {
                    src: record
                        .string(field::IMAGE_SRC)
                        .ok_or("VIEW_IMAGE: missing source")?
                        .to_owned(),
                    bounds: control_bounds,
                    radius: if content_clip.is_some() { 0.0 } else { radius },
                    fit,
                    position,
                });
            }
            if record.tag == tag::VIDEO {
                let key = self
                    .videos
                    .key(record.string(field::VIDEO_PLAYER).unwrap_or_default());
                // The view that names the source configures the player; others only show it.
                let authored = match record.string(field::VIDEO_SRC) {
                    Some(src) => Some(vec![(String::new(), src.to_owned())]),
                    None => record
                        .get(field::VIDEO_SOURCES)
                        .and_then(crate::scene::video::variants),
                };
                if let Some(authored) = authored {
                    let flag = |id| record.number(id) == Some(1.0);
                    let source = authored
                        .into_iter()
                        .map(|(label, src)| self.videos.url(&src).map(|url| (label, url)))
                        .collect::<Result<Vec<_>, _>>()
                        .map(|variants| {
                            crate::scene::video::Media::Url(crate::scene::video::Source {
                                variants,
                                settings: crate::scene::video::Settings {
                                    paused: flag(field::VIDEO_PAUSED),
                                    muted: flag(field::VIDEO_MUTED),
                                    looped: flag(field::VIDEO_LOOP),
                                    ..Default::default()
                                },
                            })
                        });
                    crate::renderer::video_layout(&key, control_bounds[3]);
                    crate::renderer::video_configure(&key, source);
                }
                let fit = match record.string(field::IMAGE_FIT) {
                    Some("contain") => crate::scene::image::Fit::Contain,
                    Some("fill") => crate::scene::image::Fit::Fill,
                    _ => crate::scene::image::Fit::Cover,
                };
                let position = record
                    .get(field::IMAGE_POSITION)
                    .and_then(crate::protocol::image_position)
                    .unwrap_or([0.5, 0.5]);
                let radius = if content_clip.is_some() { 0.0 } else { radius };
                // The poster shows until the player has a frame: a paused player can be ready
                // without having decoded one.
                if let Some(poster) = record.string(field::VIDEO_POSTER)
                    && !crate::renderer::video_has_frame(&key)
                {
                    commands.push(Paint::Image {
                        src: poster.to_owned(),
                        bounds: control_bounds,
                        radius,
                        fit,
                        position,
                    });
                }
                commands.push(Paint::Video {
                    player: key,
                    bounds: control_bounds,
                    radius,
                    fit,
                    position,
                });
            }
            let webview_node = if record.tag == tag::WEBVIEW && !hidden[index] {
                let session = record.string(field::WEB_SESSION).unwrap_or_default();
                live_webviews.insert(session.to_owned());
                let web_id = self.webviews.id_for(session);
                let active = active_webviews
                    .get(session)
                    .is_some_and(|&(winner, _)| winner == index);
                let key = crate::scene::webview::make_key(self.webviews.scope(), &web_id);
                let (inner_bounds, inner_radius, inner_corners) = match content_clip {
                    Some(clip) => (clip.bounds, clip.radius, clip.radii),
                    None => (control_bounds, radius, corners),
                };
                // Another box of this session holds the live view (a dialog fading in or out over
                // it): this one shows what the view showed, top-left aligned, not an empty slot.
                if !active && !collapsed[index] {
                    #[cfg(target_os = "android")]
                    commands.push(Paint::Video {
                        player: key.clone(),
                        bounds: inner_bounds,
                        radius: inner_radius,
                        fit: crate::scene::image::Fit::Natural,
                        position: [0.0, 0.0],
                    });
                    #[cfg(not(target_os = "android"))]
                    commands.push(Paint::Image {
                        src: crate::scene::webview::picture_src(&key),
                        bounds: inner_bounds,
                        radius: inner_radius,
                        fit: crate::scene::image::Fit::Cover,
                        position: [0.0, 0.0],
                    });
                }
                #[cfg(target_os = "android")]
                if active && !collapsed[index] {
                    let uniform_inner_radius = inner_corners
                        .and_then(|r| {
                            let first = r[0][0];
                            r.iter()
                                .flatten()
                                .all(|v| (*v - first).abs() < 0.01)
                                .then_some(first)
                        })
                        .unwrap_or(inner_radius);
                    crate::renderer::video_configure(
                        &key,
                        Ok(crate::scene::video::Media::WebView(key.clone())),
                    );
                    // The capture at its own size, top-left, clipped by the box: one taken at
                    // another size (a sheet opening or closing) is never scaled.
                    commands.push(Paint::Video {
                        player: key,
                        bounds: inner_bounds,
                        radius: uniform_inner_radius,
                        fit: crate::scene::image::Fit::Natural,
                        position: [0.0, 0.0],
                    });
                }
                #[cfg(not(target_os = "android"))]
                if active && !collapsed[index] {
                    commands.push(Paint::WebHole {
                        picture: crate::scene::webview::picture_src(&key),
                        key,
                        bounds: inner_bounds,
                        radius: inner_radius,
                        corners: inner_corners,
                        degraded: false,
                    });
                }
                Some(crate::scene::webview::WebViewNode {
                    scope: self.webviews.scope(),
                    web_id,
                    src: record.string(field::WEB_SRC).unwrap_or_default().to_owned(),
                    active,
                    in_top_layer: in_top_layer(Some(index)),
                    degraded: collapsed[index],
                    on_event: record
                        .fields
                        .iter()
                        .find(|(id, _)| *id == field::ON_WEB_EVENT)
                        .and_then(|(_, v)| v.as_u64())
                        .filter(|handle| *handle != 0),
                    handles_drags: record.number(field::WEB_HANDLES_DRAGS) == Some(1.0),
                    heard: record.number(field::WEB_HEARD) == Some(1.0),
                    dark: self.dark,
                    size: [inner_bounds[2], inner_bounds[3]],
                })
            } else {
                None
            };
            input_layouts.push(if matches!(record.tag, tag::INPUT | tag::TEXTAREA) {
                let text = full_input.take().or_else(|| layouts[index].take()).unwrap();
                Some(InputLayout {
                    places: text.places(),
                    layout: text.into_layout(),
                    padding: [layout.padding.left, layout.padding.top],
                    text_offset_y,
                    content_size: [
                        (layout.size.width - layout.padding.left - layout.padding.right).max(0.0),
                        (layout.size.height - layout.padding.top - layout.padding.bottom).max(0.0),
                    ],
                    width: broken_at,
                    color: palette.ink(inks[index])?,
                    shown: crate::text::runs::shown_map(record, paragraphs[index].as_ref()),
                })
            } else {
                None
            });
            let run = matches!(record.tag, tag::SPAN | tag::LINK);
            // A run paints through its paragraph; its own box is the union of its line pieces.
            if collapsed[index] || run {
                commands.truncate(paint_start);
                paint_style.shadows = Some(Vec::new());
                paint_style.background = None;
                paint_style.border = None;
                paint_style.ring = None;
                paint_style.texts.clear();
            }
            if let Some(layers) = &mut paint_style.shadows {
                // Pushed back to front; keep authored order.
                layers.reverse();
            }
            paint_styles.push(paint_style);
            // A styled link arrives as consecutive pieces sharing one handle; the first
            // piece carries the whole link for hits and semantics.
            let link_group: Vec<usize> =
                if record.tag == tag::LINK && link_leader(records, index) == index {
                    (index..records.len())
                        .take_while(|member| link_leader(records, *member) == index)
                        .collect()
                } else {
                    Vec::new()
                };
            let piece = record.tag == tag::LINK && link_leader(records, index) != index;
            let hit_rects = if !link_group.is_empty() {
                link_group
                    .iter()
                    .flat_map(|member| run_rects.remove(member).unwrap_or_default())
                    .collect()
            } else if run {
                run_rects.remove(&index).unwrap_or_default()
            } else {
                Vec::new()
            };
            let (bounds, visible_bounds) = match hit_rects.split_first() {
                Some((first, rest)) => {
                    let union = rest.iter().fold(*first, |[x, y, w, h], r| {
                        let (left, top) = (x.min(r[0]), y.min(r[1]));
                        let right = (x + w).max(r[0] + r[2]);
                        let bottom = (y + h).max(r[1] + r[3]);
                        [left, top, right - left, bottom - top]
                    });
                    (union, intersect(union, viewport))
                }
                None => (bounds, visible_bounds),
            };
            // A run drops its box styles, so a focused link rings its glyphs here, where
            // pictures of the page see the ring too: one ring per line, 2 pt clear of the
            // glyphs on both axes so it clears underlines and neighboring words, with the
            // theme's small control corners.
            if !link_group.is_empty()
                && self.focus_visible
                && focused_identity.as_deref() == identities.get(index).map(|id| &**id)
            {
                let mut lines: Vec<(usize, [f32; 4])> = Vec::new();
                for (line, [rx, ry, rw, rh]) in link_group
                    .iter()
                    .flat_map(|member| ring_rects.remove(member).unwrap_or_default())
                {
                    match lines.iter_mut().find(|(at, _)| *at == line) {
                        Some((_, [x, y, w, h])) => {
                            let (left, top) = (x.min(rx), y.min(ry));
                            let right = (*x + *w).max(rx + rw);
                            let bottom = (*y + *h).max(ry + rh);
                            [*x, *y, *w, *h] = [left, top, right - left, bottom - top];
                        }
                        None => lines.push((line, [rx, ry, rw, rh])),
                    }
                }
                const WIDTH: f32 = 2.0;
                const OFFSET: f32 = 2.0;
                for (_, [rx, ry, rw, rh]) in lines {
                    commands.push(Paint::Border {
                        corners: None,
                        color: palette.role(Role::Focus),
                        bounds: [
                            rx - OFFSET - WIDTH,
                            ry - OFFSET - WIDTH,
                            rw + 2.0 * (OFFSET + WIDTH),
                            rh + 2.0 * (OFFSET + WIDTH),
                        ],
                        widths: [WIDTH; 4],
                        radius: self.control_radius + OFFSET + WIDTH,
                        style: crate::scene::border::LineStyle::Solid,
                    });
                }
            }
            ranges.push(paint_start..commands.len());
            // Switches and checkboxes paint press and focus on their indicator; a
            // checkbox inside a button leaves both to the button.
            let indicator_control = matches!(record.tag, tag::CHECKBOX | tag::SWITCH)
                && !(record.tag == tag::CHECKBOX && button_hashes.contains_key(&index));
            let parent_pe_none = record
                .parent
                .and_then(|p| nodes.get(p))
                .is_some_and(|n| n.pointer_events_none);
            let pointer_events_none = match record.string(field::POINTER_EVENTS) {
                Some("none") => true,
                Some("auto") => false,
                _ => parent_pe_none,
            };
            let parent_inert = record
                .parent
                .and_then(|p| nodes.get(p))
                .is_some_and(|n| n.inert);
            let node_inert = parent_inert || record.number(field::INERT) == Some(1.0);
            let sticky = stickies[index]
                .as_ref()
                .map(|sticky: &crate::scene::sticky::Sticky| {
                    sticky.scroll.map(|scroll| {
                        scroll.and_then(|scroll| {
                            nodes.get(scroll)?.scroll.as_ref().map(|s| s.id.clone())
                        })
                    })
                });
            nodes.push(NodeSnapshot {
                pointer_events_none,
                inert: node_inert,
                sticky,
                sticky_insets: stickies[index]
                    .as_ref()
                    .map_or([None; 4], |sticky| sticky.insets),
                fixed: matches!(record.string(field::POSITION), Some("fixed")),
                drag: record.get(field::DRAG).and_then(|source| {
                    drag_snapshot(source, record, [bounds[2], bounds[3]], directions[index])
                }),
                reorder: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_REORDER)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0)
                    .map(|handle| crate::scene::node::ReorderSnapshot {
                        handle,
                        axis: reorder_axis(record),
                        items: (index + 1..records.len())
                            .filter(|child| {
                                records[*child].parent == Some(index) && !hidden[*child]
                            })
                            .collect(),
                        rows: (record.tag == crate::protocol::tag::LIST)
                            .then(|| record.number(field::LIST_COUNT).unwrap_or(0.0) as usize),
                    }),
                reorder_handle: record.number(field::REORDER_HANDLE) == Some(1.0),
                // A `<List>` row's wrapper takes the flag of the element its item renders.
                cursor: Default::default(),
                cursor_active: record
                    .string(field::CURSOR_ACTIVE)
                    .and_then(crate::interaction::cursor::Cursor::parse),
                reorder_fixed: record.number(field::REORDER_FIXED) == Some(1.0)
                    || (record.number(field::LIST_ROW_INDEX).is_some()
                        && records.get(index + 1).is_some_and(|child| {
                            child.parent == Some(index)
                                && child.number(field::REORDER_FIXED) == Some(1.0)
                        })),
                tab_index: record.number(field::TAB_INDEX).map(|n| n as i8),
                focus_request: record
                    .fields
                    .iter()
                    .find(|(id, _)| *id == field::FOCUS_REQUEST)
                    .and_then(|(_, v)| v.as_u64()),
                resolved_style: {
                    let hex = |rgba: [u8; 4]| {
                        if rgba[3] == 255 {
                            format!("#{:02x}{:02x}{:02x}", rgba[0], rgba[1], rgba[2])
                        } else {
                            format!(
                                "#{:02x}{:02x}{:02x}{:02x}",
                                rgba[0], rgba[1], rgba[2], rgba[3]
                            )
                        }
                    };
                    let style = crate::scene::node::ResolvedStyle {
                        background_color: record
                            .string(field::BACKGROUND)
                            .and_then(|v| palette.resolve(v).ok())
                            .map(hex),
                        color: record
                            .string(field::COLOR)
                            .and_then(|_| palette.ink(inks[index]).ok())
                            .map(hex),
                        border_color: record
                            .string(field::BORDER_COLOR)
                            .and_then(|v| palette.resolve(v).ok())
                            .map(hex),
                        opacity: record.number(field::OPACITY),
                        font_size: record.number(field::FONT_SIZE),
                        font_weight: record.number(field::FONT_WEIGHT),
                        font_family: record.string(field::FONT_FAMILY).map(str::to_owned),
                    };
                    (style != Default::default()).then_some(style)
                },
                close_request: record.number(field::TOP_LAYER) == Some(1.0),
                // The composed frame sets what it is drawn at.
                opacity: 1.0,
                modal: record.number(field::MODAL) == Some(1.0),
                drag_scrim: record.number(field::DRAG_SCRIM) == Some(1.0),
                // The hole goes around what the backdrop's own panel is anchored to.
                spotlight: record.number(field::SPOTLIGHT).and_then(|padding| {
                    let anchored = records
                        .iter()
                        .filter(|other| other.parent.is_some() && other.parent == record.parent)
                        .find_map(|other| other.string(field::ANCHOR_TO))?;
                    let (target, _) = crate::scene::anchor::AnchorPart::split(anchored);
                    Some(crate::scene::node::Spotlight {
                        target: anchor_identity(records, identities, target),
                        padding,
                        hole: None,
                    })
                }),
                keeps_focus: record.number(field::KEEP_FOCUS) == Some(1.0),
                link: record.tag == tag::LINK || record.number(field::LINK) == Some(1.0),
                list_row: record.number(field::LIST_ROW_INDEX).map(|row| row as u32),
                touch_target_none: record.string(field::TOUCH_TARGET) == Some("none"),
                panel: record.tag != tag::BUTTON
                    && record
                        .parent
                        .is_some_and(|p| records[p].number(field::TOP_LAYER).is_some()),
                top_layer: record.number(field::TOP_LAYER).is_some(),
                unspoken: crate::semantics::groups::unspoken(record)
                    || hidden[index]
                    || parent_inert,
                disabled: record.number(field::ENABLED) == Some(0.0),
                element_id: record.string(field::ELEMENT_ID).map(str::to_owned),
                hint: (record.number(field::HINT) == Some(1.0))
                    .then(|| {
                        let id = records
                            .iter()
                            .find(|child| child.parent == Some(index))?
                            .string(field::ELEMENT_ID)?;
                        let name = format!("--lx-popover-{id}");
                        let invoker = records
                            .iter()
                            .position(|other| crate::protocol::anchors(other, &name))
                            .map(|other| Arc::<str>::from(&*identities[other]));
                        Some((id.to_owned(), invoker))
                    })
                    .flatten(),
                close_after: record.number(field::CLOSE_AFTER_MS).and_then(|ms| {
                    let id = records
                        .iter()
                        .filter(|child| child.parent == Some(index))
                        .find_map(|child| child.string(field::ELEMENT_ID))?;
                    Some((id.to_owned(), ms as u32))
                }),
                // A link's later pieces are not triggers of their own: the first answers for
                // the whole link, so it is one Tab stop and one hover.
                interest_for: record
                    .string(field::INTEREST_FOR)
                    .filter(|_| !piece)
                    .map(str::to_owned),
                interest_delay: ["open", "close"].map(|half| {
                    record
                        .get(field::INTEREST_DELAY)
                        .and_then(|delay| delay[half].as_u64())
                        .map(|ms| ms as u32)
                }),
                aria_disabled: record.number(field::ARIA_DISABLED) == Some(1.0),
                no_auto_focus: record.number(field::NO_AUTO_FOCUS) == Some(1.0),
                repeat: record.number(field::REPEAT) == Some(1.0),
                menu_trigger: record.number(field::MENU_TRIGGER) == Some(1.0),
                read_only: (matches!(record.tag, tag::CHECKBOX | tag::SWITCH)
                    || (record.tag == tag::BUTTON && record.string(field::ROLE) == Some("radio")))
                    && record.number(field::READ_ONLY) == Some(1.0),
                on_press: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_SLIDER_PRESS)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0),
                on_pointer: [field::ON_POINTER_ENTER, field::ON_POINTER_LEAVE].map(|id| {
                    record
                        .fields
                        .iter()
                        .find(|(field, _)| *field == id)
                        .and_then(|(_, value)| value.as_u64())
                        .filter(|handle| *handle != 0)
                }),
                on_drop: [field::ON_DROP, field::ON_DROP_OVER].map(|id| {
                    record
                        .fields
                        .iter()
                        .find(|(field, _)| *field == id)
                        .and_then(|(_, value)| value.as_u64())
                        .filter(|handle| *handle != 0)
                }),
                active_descendant: record
                    .string(field::ARIA_ACTIVE_DESCENDANT)
                    .map(str::to_owned),
                on_held_space: record.handle(field::ON_HELD_SPACE),
                key_map: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_KEY_DOWN)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0)
                    .zip(record.string(field::KEY_MAP))
                    .map(|(handle, keys)| {
                        let keys = keys
                            .split(' ')
                            .filter_map(crate::interaction::view::Key::from_editor_name)
                            .collect();
                        (handle, keys)
                    }),
                on_focus: [field::ON_FOCUS, field::ON_BLUR].map(|id| {
                    record
                        .fields
                        .iter()
                        .find(|(field, _)| *field == id)
                        .and_then(|(_, value)| value.as_u64())
                        .filter(|handle| *handle != 0)
                }),
                on_page: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_PAGE)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0),
                on_context_menu: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_CONTEXT_MENU)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0),
                webview: webview_node,
                on_pointer_event: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_POINTER)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0)
                    .map(|handle| (handle, pointer_axes(record.string(field::POINTER_AXIS)))),
                middle_button: record.number(field::MIDDLE_BUTTON) == Some(1.0),
                multi_pointer: record.number(field::MULTI_POINTER) == Some(1.0),
                pointer_hold: record.number(field::POINTER_HOLD) == Some(1.0),
                on_pinch_event: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_PINCH)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0),
                on_wheel_event: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_WHEEL)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0)
                    .map(|handle| (handle, pointer_axes(record.string(field::POINTER_AXIS)))),
                on_layout: record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::ON_LAYOUT)
                    .and_then(|(_, value)| value.as_u64())
                    .filter(|handle| *handle != 0),
                intrinsic: self.intrinsic.get(&index).copied(),
                truncated,
                content_box: {
                    let [left, top, width, height] = content_boxes[index];
                    let (x, y) = origins[index];
                    [left - x, top - y, width, height]
                },
                aria_actions: record
                    .string(field::ARIA_ACTIONS)
                    .map(|ids| ids.split(' ').map(str::to_owned).collect())
                    .unwrap_or_default(),
                described_by: record
                    .string(field::ARIA_DESCRIBED_BY)
                    .map(|ids| ids.split(' ').map(str::to_owned).collect())
                    .unwrap_or_default(),
                controls: record
                    .string(field::ARIA_CONTROLS)
                    .map(|ids| ids.split(' ').map(str::to_owned).collect())
                    .unwrap_or_default(),
                autocomplete: record
                    .string(field::ARIA_AUTOCOMPLETE)
                    .filter(|value| *value != "none")
                    .map(str::to_owned),
                rtl: directions[index],
                local_frame: None,
                data: record
                    .get(field::DATA_ATTRIBUTES)
                    .and_then(|source| serde_json::from_value(source.clone()).ok())
                    .map(std::sync::Arc::new),
                // A clamped text clips what overflows it, as CSS's line clamp does.
                clips_children: record.string(field::OVERFLOW) == Some("hidden")
                    || (record.tag == tag::TEXT && record.get(field::TEXT_LINES).is_some()),
                // Indicator controls paint their own press state instead of a box overlay.
                pressed_style: group_pressed[index]
                    || indicator_control
                    || default_press
                    || record.has_state(crate::protocol::state::PRESSED),
                hover_style: record.has_state(crate::protocol::state::HOVER),
                // A select repaints its `focus:` delta; indicator controls ring their indicator.
                focus_style: (record.tag == tag::SELECT
                    && record.has_state(crate::protocol::state::FOCUS))
                    || indicator_control,
                focus_visible_style: record.has_state(crate::protocol::state::FOCUS_VISIBLE),
                order: 0,
                radii: corners,
                content_clip,
                control_bounds: (border.is_some()
                    && matches!(
                        record.tag,
                        tag::IMAGE | tag::SLIDER | tag::VIDEO | tag::WEBVIEW | tag::CANVAS
                    ))
                .then_some(control_bounds),
                scroll_parent,
                accessibility_label: record
                    .string(field::ARIA_LABEL)
                    .or_else(|| record.string(field::IMAGE_ALT))
                    .filter(|label| !label.is_empty())
                    .map(str::to_owned),
                hit_rects,
                selectable: (styles[index].select != 0)
                    .then(|| selectables.last().and_then(Option::as_ref))
                    .flatten()
                    .map(|_| {
                        if styles[index].select == 2 {
                            "all"
                        } else {
                            "text"
                        }
                    }),
                text_selection: None,
                selection_range: None,
                role: record.string(field::ROLE).map(str::to_owned),
                heading_level: record.number(field::HEADING_LEVEL).map(|level| level as u8),
                aria_level: record.number(field::ARIA_LEVEL).map(|level| level as u8),
                aria_current: record.string(field::ARIA_CURRENT).map(str::to_owned),
                aria_sort: record.string(field::ARIA_SORT).map(str::to_owned),
                select: (record.tag == tag::SELECT).then(|| {
                    let value = record.string(field::INPUT_VALUE).unwrap_or("");
                    let options: Vec<SelectOption> = record
                        .get(field::SELECT_OPTIONS)
                        .and_then(serde_json::Value::as_array)
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                        .iter()
                        .map(|option| SelectOption {
                            value: option["value"].as_str().unwrap_or("").to_owned(),
                            label: option["label"].as_str().unwrap_or("").to_owned(),
                            enabled: option["disabled"] != true,
                            group: option["group"].as_str().map(str::to_owned),
                        })
                        .collect();
                    SelectSnapshot {
                        selected: options.iter().position(|option| option.value == value),
                        on_select: record
                            .number(field::ENABLED)
                            .is_none_or(|enabled| enabled != 0.0)
                            .then(|| record.fields.iter().find(|(id, _)| *id == field::ON_SELECT))
                            .flatten()
                            .and_then(|(_, handle)| handle.as_u64()),
                        options,
                    }
                }),
                states: [
                    field::ARIA_PRESSED,
                    field::ARIA_SELECTED,
                    field::ARIA_EXPANDED,
                    field::ARIA_BUSY,
                    field::ARIA_INVALID,
                    field::ARIA_REQUIRED,
                    field::ARIA_CHECKED,
                ]
                .map(|id| record.number(id).map(|v| v == 1.0)),
                // A progressbar's amount, or the value an `onPointer` element steps.
                progress: (matches!(
                    record.string(field::ROLE),
                    Some("progressbar" | "spinbutton" | "combobox")
                ) || record.number(field::ON_POINTER).is_some())
                .then(|| {
                    let value = |id: usize| {
                        record
                            .fields
                            .iter()
                            .find(|(field, _)| *field == id)
                            .and_then(|(_, value)| value.as_f64())
                    };
                    crate::scene::node::ProgressSnapshot {
                        now: value(field::ARIA_VALUE_NOW),
                        min: value(field::ARIA_VALUE_MIN).unwrap_or(0.0),
                        max: value(field::ARIA_VALUE_MAX).unwrap_or(100.0),
                        text: record.string(field::ARIA_VALUE_TEXT).map(str::to_owned),
                    }
                }),
                live_region: match record.string(field::ARIA_LIVE) {
                    Some("off") => None,
                    Some(kind) => Some(kind.to_owned()),
                    None => match record.string(field::ROLE) {
                        Some("alert") => Some("assertive".into()),
                        Some("status") => Some("polite".into()),
                        _ => None,
                    },
                },
                accessibility_hidden: (hidden[index]
                    || node_inert
                    || silenced[index]
                    || record.tag == tag::SPAN
                    || piece
                    || button_owners[index].is_some()
                    || record.string(field::IMAGE_ALT) == Some(""))
                .then_some(true),
                button_content: button_hashes
                    .get(&index)
                    .map(|hash| format!("{:016x}", hash.finish())),
                identity,
                checked: matches!(record.tag, tag::CHECKBOX | tag::SWITCH)
                    .then(|| record.number(field::CHECKED) == Some(1.0)),
                mixed: record.number(field::MIXED) == Some(1.0),
                range,
                input: matches!(record.tag, tag::INPUT | tag::TEXTAREA).then(|| {
                    let mut input = InputSnapshot {
                        edit: None,
                        edit_token: None,
                        geometry: None,
                        scroll_offset: [0.0; 2],
                        scrolled: false,
                        value: record.string(field::INPUT_VALUE).unwrap_or("").into(),
                        display: record
                            .string(field::DISPLAY_VALUE)
                            .filter(|_| {
                                record
                                    .string(field::INPUT_VALUE)
                                    .is_some_and(|v| !v.is_empty())
                            })
                            .map(str::to_owned),
                        placeholder: record.string(field::PLACEHOLDER).unwrap_or("").into(),
                        secure: record.number(field::SECURE) == Some(1.0),
                        keyboard: record.string(field::KEYBOARD).unwrap_or("text").into(),
                        input_filter: record.string(field::INPUT_FILTER).map(str::to_owned),
                        auto_focus: record.number(field::AUTO_FOCUS) == Some(1.0),
                        submit_on_enter: record.number(field::SUBMIT_ON_ENTER) == Some(1.0),
                        enabled: record.number(field::ENABLED) != Some(0.0),
                        on_input: record
                            .fields
                            .iter()
                            .find(|(id, _)| *id == field::ON_INPUT)
                            .and_then(|(_, v)| v.as_u64()),
                        on_submit: record
                            .fields
                            .iter()
                            .find(|(id, _)| *id == field::ON_SUBMIT)
                            .and_then(|(_, v)| v.as_u64()),
                        on_paste: record
                            .fields
                            .iter()
                            .find(|(id, _)| *id == field::ON_PASTE)
                            .and_then(|(_, v)| v.as_u64()),
                        hears_history: record.fields.iter().any(|(id, _)| *id == field::ON_UNDO),
                        hears_copy: [field::ON_COPY, field::ON_CUT]
                            .map(|prop| record.fields.iter().any(|(id, _)| *id == prop)),
                        hears_select_all: record
                            .fields
                            .iter()
                            .any(|(id, _)| *id == field::ON_SELECT_ALL),
                        attributes: crate::scene::node::EditorAttributes {
                            max_length: record.number(field::MAX_LENGTH).map(|n| n as u32),
                            auto_complete: record.string(field::AUTO_COMPLETE).map(str::to_owned),
                            enter_key_hint: record.string(field::ENTER_KEY_HINT).map(str::to_owned),
                            auto_capitalize: record
                                .string(field::AUTO_CAPITALIZE)
                                .map(str::to_owned),
                            spell_check: record.number(field::SPELL_CHECK).map(|flag| flag == 1.0),
                            min: field_value(record, field::INPUT_MIN),
                            max: field_value(record, field::INPUT_MAX),
                            step: record.number(field::INPUT_STEP).map(f64::from),
                            read_only: record.number(field::READ_ONLY) == Some(1.0),
                            picker: record
                                .string(field::KEYBOARD)
                                .filter(|k| matches!(*k, "date" | "time"))
                                .map(str::to_owned),
                        },
                        ime: Default::default(),
                        raise_keyboard: false,
                        show_picker: false,
                    };
                    input.ime = crate::interaction::ime::ImeConfig::new(
                        &input,
                        record.tag == tag::TEXTAREA,
                    );
                    input
                }),
                tag: crate::protocol::TAGS[record.tag],
                test_id: record.test_id.to_string(),
                source: record
                    .string(field::SOURCE_LOCATION)
                    .map(std::sync::Arc::from),
                canvas: crate::scene::canvas::id_of(record),
                // Semantics read the authored text; transforms and truncation are paint-only.
                content: matches!(record.tag, tag::BUTTON | tag::CHECKBOX | tag::SWITCH)
                    .then(|| {
                        record
                            .string(field::ARIA_LABEL)
                            .or_else(|| groups.names.get(&index).map(String::as_str))
                    })
                    .flatten()
                    .map(|_| record.text.to_string()),
                text: if matches!(record.tag, tag::BUTTON | tag::CHECKBOX | tag::SWITCH) {
                    record
                        .string(field::ARIA_LABEL)
                        .or_else(|| groups.names.get(&index).map(String::as_str))
                        .unwrap_or(&record.text)
                        .to_owned()
                } else if matches!(record.tag, tag::INPUT | tag::TEXTAREA) {
                    texts[index].clone()
                } else if record.tag == tag::LINK
                    && let Some(label) = record.string(field::ARIA_LABEL)
                {
                    // An inline link's `aria-label` names it, as a block link's does: its runs are what is drawn.
                    label.to_owned()
                } else if link_group.len() > 1 {
                    link_group
                        .iter()
                        .map(|member| &*records[*member].text)
                        .collect()
                } else if let Some(paragraph) = &paragraphs[index] {
                    paragraph
                        .runs
                        .iter()
                        .map(|(run, _)| &*records[*run].text)
                        .collect()
                } else {
                    record.text.to_string()
                },
                bounds,
                visible_bounds,
                clips: Vec::new(),
                scroll,
                radius,
                on_click: if collapsed[index] || piece || record.number(field::ENABLED) == Some(0.0)
                {
                    None
                } else {
                    record
                        .fields
                        .iter()
                        .find(|(id, _)| {
                            *id == if matches!(record.tag, tag::CHECKBOX | tag::SWITCH) {
                                40
                            } else {
                                8
                            }
                        })
                        .and_then(|(_, value)| value.as_u64())
                },
            });
            let parent_cursor = record.parent.and_then(|p| nodes.get(p)).map(|n| n.cursor);
            if let Some(node) = nodes.last_mut() {
                node.cursor = crate::interaction::cursor::resolve(
                    record.string(field::CURSOR),
                    node,
                    parent_cursor,
                );
            }
        }
        self.webviews.retain_live(&live_webviews);
        // A `contents` view has no box: its hit, focus and reveal area is its children's union,
        // the gaps between them included. Children come later in tree order, so a reverse pass
        // finishes a nested one before its parent reads it.
        if records.iter().any(is_contents) {
            let mut unions: Vec<Option<[f32; 4]>> = vec![None; records.len()];
            for index in (0..records.len()).rev() {
                if let Some([x, y, w, h]) = unions[index] {
                    nodes[index].bounds = [x, y, w - x, h - y];
                    nodes[index].visible_bounds = intersect(nodes[index].bounds, viewport);
                }
                let Some(parent) = records[index].parent.filter(|&p| is_contents(&records[p]))
                else {
                    continue;
                };
                let [x, y, w, h] = nodes[index].bounds;
                let record = &records[index];
                // A popover, a fixed or an absolute child is not part of the pair's area.
                if hidden[index]
                    || (w <= 0.0 && h <= 0.0)
                    || record.number(field::TOP_LAYER).is_some()
                    || matches!(record.string(field::POSITION), Some("absolute" | "fixed"))
                {
                    continue;
                }
                let edges = unions[parent].get_or_insert([x, y, x + w, y + h]);
                *edges = [
                    edges[0].min(x),
                    edges[1].min(y),
                    edges[2].max(x + w),
                    edges[3].max(y + h),
                ];
            }
        }
        snap_points(records, &mut nodes);
        // The first node of an identity owns it, as the lookups it replaced found.
        let mut identity_index = std::collections::HashMap::with_capacity(nodes.len());
        for (i, node) in nodes.iter().enumerate() {
            identity_index.entry(node.identity.clone()).or_insert(i);
        }
        Ok(RetainedLayout {
            video_scope: self.videos.scope(),
            top_layer: records
                .iter()
                .zip(&collapsed)
                .map(|(record, collapsed)| record.number(field::TOP_LAYER).is_some() && !collapsed)
                .collect(),
            selection_fill: palette.role(Role::Selection),
            canvas: {
                let [r, g, b, _] = palette.role(floor);
                [r, g, b, 255]
            },
            editor_parts: self.editor_parts.clone(),
            unobscured: {
                let [top, right, bottom, left] = self.safe_area.insets;
                let bottom = bottom.max(self.safe_area.keyboard);
                let area = [
                    left,
                    top,
                    (f32::from(width) / scale - left - right).max(0.0),
                    (f32::from(height) / scale - top - bottom).max(0.0),
                ];
                let bars =
                    nodes
                        .iter()
                        .zip(records)
                        .enumerate()
                        .filter_map(|(i, (node, record))| {
                            (node.fixed && !hidden[i] && record.number(field::TOP_LAYER).is_none())
                                .then_some(node.bounds)
                        });
                crate::scene::anchor::clear_of_bars(area, bars)
            },
            paint_styles: Arc::new(paint_styles),
            commands: Arc::new(commands),
            nodes: Arc::new(nodes),
            identity_index: Arc::new(identity_index),
            ranges,
            order: crate::scene::retained::paint_order(
                &parents,
                &records
                    .iter()
                    .map(|record| {
                        (
                            record.number(field::Z_INDEX).unwrap_or(0.0) as i32,
                            // Stuck boxes lift above the in-flow siblings they pass over.
                            i32::from(record.string(field::POSITION) == Some("sticky")),
                            record.number(field::ORDER).unwrap_or(0.0) as i32,
                        )
                    })
                    .collect::<Vec<_>>(),
            ),
            parents,
            stickies,
            grounds,
            anchors,
            anchor_insets,
            transforms: transforms
                .iter()
                .zip(&collapsed)
                .map(|(t, collapsed)| t.filter(|t| t.paints() && !collapsed))
                .collect(),
            backdrops: records
                .iter()
                .map(|r| {
                    (r.number(field::BACKDROP_BLUR).is_some()
                        || r.number(field::BACKDROP_SATURATION).is_some())
                    .then(|| {
                        (
                            r.number(field::BACKDROP_BLUR).unwrap_or(0.0),
                            r.number(field::BACKDROP_SATURATION).unwrap_or(1.0),
                        )
                    })
                })
                .collect(),
            shows_glass: self.shows_glass,
            glasses: records
                .iter()
                .enumerate()
                .map(|(index, r)| {
                    let tint = r.string(field::GLASS_TINT);
                    let Some(variant) = r.string(field::GLASS) else {
                        return Ok(None);
                    };
                    let mut material = crate::scene::glass::resolve_from_theme(
                        variant, self.dark, false, &palette,
                    );
                    if let (Some(m), Some(tint)) = (material.as_mut(), tint) {
                        let tint = if tint == "currentColor" {
                            palette.ink(inks[index])?
                        } else {
                            palette.resolve(tint)?
                        };
                        m.retint(tint, variant == "prominent", &palette);
                    }
                    Ok(material)
                })
                .collect::<Result<Vec<_>, String>>()?,
            glass_groups: records
                .iter()
                .map(|r| {
                    // Authored as the gap at which two shapes meet, which is half of `smin`'s radius.
                    // Capped here, not refused: a theme's `spacing` can scale a legal step past it.
                    r.number(field::GLASS_MERGE)
                        .map(|gap| gap.clamp(0.0, 32.0) * 2.0)
                })
                .collect(),
            opacities: records
                .iter()
                .map(|record| record.number(field::OPACITY).unwrap_or(1.0))
                .collect(),
            blurs: records
                .iter()
                .map(|record| record.number(field::FILTER_BLUR).unwrap_or(0.0))
                .collect(),
            masks: records
                .iter()
                .map(|record| {
                    record
                        .get(field::MASK_IMAGE)
                        .map(|source| crate::scene::mask::parse(source).map(Arc::new))
                        .transpose()
                })
                .collect::<Result<_, _>>()?,
            width,
            height,
            scale,
            inputs: Arc::new(input_layouts),
            selectables,
        })
    }
}

/// The offsets each `scroll-snap-type` region settles on: one per child with a `scroll-snap-align`
/// on the region's axis, measured as laid out (unscrolled) and kept inside the scroll range.
fn snap_points(records: &[crate::protocol::Record], nodes: &mut [NodeSnapshot]) {
    for (index, record) in records.iter().enumerate() {
        let Some(kind) = record
            .string(field::SCROLL_SNAP)
            .filter(|kind| *kind != "none")
        else {
            continue;
        };
        let Some(scroll) = nodes[index].scroll.as_ref() else {
            continue;
        };
        let horizontal = scroll.axis == ScrollAxis::Horizontal;
        if (kind == "x") != horizontal {
            continue;
        }
        let axis = usize::from(!horizontal);
        let [top, right, bottom, left] = scroll.content_insets;
        let (lead, trail) = if horizontal {
            (left, right)
        } else {
            (top, bottom)
        };
        let origin = nodes[index].bounds[axis];
        let extent = nodes[index].bounds[axis + 2];
        let max = scroll.max_offset.max(0.0);
        // Snap areas are the region's children, or the children of a wrapper that has no
        // alignment of its own (a horizontal scroll's content row).
        let area = |child: usize| {
            let parent = flow_parent(records, child);
            parent == Some(index)
                || parent.is_some_and(|parent| {
                    flow_parent(records, parent) == Some(index)
                        && records[parent].string(field::SNAP_ALIGN).is_none()
                })
        };
        let mut points: Vec<f32> = records
            .iter()
            .enumerate()
            .filter(|(child, _)| area(*child))
            .filter_map(|(child, record)| {
                let start = nodes[child].bounds[axis] - origin;
                let size = nodes[child].bounds[axis + 2];
                let point = match record.string(field::SNAP_ALIGN)? {
                    "start" => start - lead,
                    "center" => start + size / 2.0 - extent / 2.0,
                    "end" => start + size - (extent - trail),
                    _ => return None,
                };
                Some(point.clamp(0.0, max))
            })
            .collect();
        points.sort_by(f32::total_cmp);
        points.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        if let Some(scroll) = nodes[index].scroll.as_mut() {
            scroll.snap = points;
        }
    }
}

/// The axis an `onReorder` container's children move along: a scroll's, else its main axis.
fn reorder_axis(record: &Record) -> crate::scene::node::ScrollAxis {
    let row = if record.tag == crate::protocol::tag::LIST {
        false
    } else if record.tag == crate::protocol::tag::SCROLL {
        record.string(field::SCROLL_AXIS) == Some("horizontal")
    } else {
        matches!(
            record.string(field::FLEX_DIRECTION),
            Some("row" | "row-reverse")
        )
    };
    if row {
        crate::scene::node::ScrollAxis::Horizontal
    } else {
        crate::scene::node::ScrollAxis::Vertical
    }
}

/// A record's `drag` field, its `%` points resolved against its own size; RTL mirrors `x`.
fn drag_snapshot(
    value: &serde_json::Value,
    record: &crate::protocol::Record,
    [width, height]: [f32; 2],
    rtl: bool,
) -> Option<crate::scene::node::DragSnapshot> {
    let horizontal = value["axis"].as_str()? == "x";
    let extent = if horizontal { width } else { height };
    let mirror = if horizontal && rtl { -1.0 } else { 1.0 };
    let points = value["points"]
        .as_array()?
        .iter()
        .map(|point| match point {
            serde_json::Value::String(text) => text
                .strip_suffix('%')
                .and_then(|n| n.parse::<f32>().ok())
                .map(|n| n / 100.0 * extent),
            other => other.as_f64().map(|n| n as f32),
        })
        .map(|point| point.map(|p| p * mirror))
        .collect::<Option<Vec<_>>>()?;
    let index = usize::try_from(value["index"].as_u64()?).ok()?;
    let (duration, bounce) = record
        .get(field::TRANSITION)
        .and_then(|source| crate::animation::transition::TransitionDef::decode(source).ok())
        .or_else(|| {
            crate::animation::transition::TransitionDef::decode_release(&value["release"]).ok()
        })
        .map(|transition| transition.release())
        .unwrap_or((std::time::Duration::from_millis(300), 0.0));
    (index < points.len()).then(|| crate::scene::node::DragSnapshot {
        duration,
        bounce,
        hides: Vec::new(),
        stops: [false; 2],
        ghost: false,
        axis: if horizontal {
            crate::scene::node::ScrollAxis::Horizontal
        } else {
            crate::scene::node::ScrollAxis::Vertical
        },
        points,
        index,
        handle: record
            .number(field::ON_DRAG_EVENT)
            .map(|h| h as u64)
            .unwrap_or(0),
    })
}

/// Past half the vector cache bound, keeps only the vectors the last layout pass used.
pub(crate) fn trim_vectors(
    cache: &mut std::collections::HashMap<crate::layout::VectorKey, crate::layout::CachedVector>,
    last: u64,
) {
    if cache.len() > VECTOR_ENTRIES / 2 {
        cache.retain(|_, entry| entry.used == last);
    }
}

/// Starts a layout pass: past half the bound, only the runs the last pass used stay.
pub(crate) fn trim_ink(
    cache: &mut std::collections::HashMap<crate::layout::InkKey, (Option<[f32; 4]>, u64)>,
    pass: &mut u64,
) {
    if cache.len() > INK_ENTRIES / 2 {
        let last = *pass;
        cache.retain(|_, (_, used)| *used == last);
    }
    *pass += 1;
}

/// A surface fill, at any alpha, is the ground of its descendants' roles; non-surface control fills
/// inherit their enclosing surface. A wash such as `surface/80` counts: what shows through is
/// mostly that surface.
pub(crate) fn surface_role(background: Option<&str>) -> Option<Role> {
    background
        .and_then(|value| match crate::theme::parse(value) {
            Ok(lingxia_theme::Color::Role(role, _)) => Some(role),
            _ => None,
        })
        .filter(|role| {
            matches!(
                role,
                Role::Canvas
                    | Role::Surface
                    | Role::SurfaceSunken
                    | Role::SurfaceRaised
                    | Role::SurfaceOverlay
            ) || Role::Line.under(*role) != Role::Line
        })
}

/// Whether a page writes a background of its own; a clear one leaves the floor to be seen.
fn paints_ground(page: &Record) -> bool {
    page.get(field::BACKGROUND_GRADIENT).is_some()
        || page.string(field::BACKGROUND).is_some_and(|value| {
            !matches!(crate::theme::parse(value), Ok(lingxia_theme::Color::Rgba(color)) if color.0[3] == 0)
        })
}

/// The identity an `anchorTo` names: the element carrying that anchor name, else the name itself.
fn anchor_identity(
    records: &[crate::protocol::Record],
    identities: &[crate::scene::node::Identity],
    target: &str,
) -> String {
    target
        .starts_with("--")
        .then(|| {
            records
                .iter()
                .position(|other| crate::protocol::anchors(other, target))
        })
        .flatten()
        .map_or_else(|| target.to_owned(), |other| identities[other].to_string())
}

/// Whether a box hides what overflows it: a scroll, `overflow: hidden`, or a line clamp.
fn clips(record: &Record) -> bool {
    record.string(field::OVERFLOW) == Some("hidden")
        || crate::layout::style::scrolls(record)
        || (record.tag == tag::TEXT && record.get(field::TEXT_LINES).is_some())
}

/// Where the text of `run` ends.
fn last_byte(run: &parley::GlyphRun<'_, crate::text::RunBrush>) -> usize {
    run.run()
        .clusters()
        .filter(|cluster| cluster.style_index() == run.style_index())
        .map(|cluster| cluster.text_range().end)
        .max()
        .unwrap_or(0)
}

/// A dev warning for a text whose lines lay out past its content box `[width, height]` by more
/// than half a pixel, unless it or a box around it hides that. Glyph ink past the line box does
/// not count.
fn text_overflow(
    record: &Record,
    text: &crate::text::cache::ShapedText,
    shown: usize,
    x: f32,
    y: f32,
    [width, height]: [f32; 2],
    hidden: impl FnOnce() -> bool,
) -> Option<String> {
    let (mut start, mut end, mut bottom) = (0.0f32, 0.0f32, 0.0f32);
    let rtl = text.is_rtl();
    for line in text.lines().take(shown) {
        let metrics = line.metrics();
        let (mut left, mut right) = (x + metrics.offset, x + metrics.offset + metrics.advance);
        // Trailing spaces and a gap hang past the line's end and draw nothing.
        if rtl {
            left += metrics.hanging_advance;
        } else {
            right -= metrics.hanging_advance + text.gap_at(line.text_range().end);
        }
        start = start.max(-left);
        end = end.max(right - width);
        bottom = bottom.max(y + metrics.block_max_coord - height);
    }
    let past = |px: f32| px > 0.5;
    if !(past(start) || past(end) || past(bottom)) || hidden() {
        return None;
    }
    let name = match &*record.key {
        "" => "<text>".to_owned(),
        key => format!("<text key=\"{key}\">"),
    };
    let at = record
        .string(field::SOURCE_LOCATION)
        .map(|source| format!(" at {source}"))
        .unwrap_or_default();
    Some(if past(start) || past(end) {
        let (px, edge) = if end >= start {
            (end, "end")
        } else {
            (start, "start")
        };
        format!(
            "VIEW_TEXT_OVERFLOW: {name}{at} paints {} px past the {edge} of its box: a run that \
             cannot break is wider than the box. Let it break (wrap-break-word), cut it \
             (truncate, line-clamp-2) or hide it (overflow-hidden).",
            px.round()
        )
    } else {
        format!(
            "VIEW_TEXT_OVERFLOW: {name}{at} paints {} px below its box: its lines are taller \
             than the box's height. Use min-h-* so the box grows, or line-clamp-N to cut it.",
            bottom.round()
        )
    })
}

#[cfg(test)]
mod surface_tests {
    use super::surface_role;
    use lingxia_theme::Role;

    #[test]
    fn surface_roles_switch_the_enclosing_surface_context() {
        assert_eq!(
            surface_role(Some("surface-overlay")),
            Some(Role::SurfaceOverlay)
        );
        assert_eq!(
            surface_role(Some("surface-sunken")),
            Some(Role::SurfaceSunken)
        );
        assert_eq!(
            surface_role(Some("surface-raised")),
            Some(Role::SurfaceRaised)
        );
        assert_eq!(surface_role(Some("canvas")), Some(Role::Canvas));
        assert_eq!(surface_role(Some("surface")), Some(Role::Surface));
        // Alpha does not change the scope; filled controls inherit their parent surface.
        assert_eq!(
            surface_role(Some("surface-raised/90")),
            Some(Role::SurfaceRaised)
        );
        assert_eq!(surface_role(Some("surface/80")), Some(Role::Surface));
        assert_eq!(surface_role(Some("accent")), None);
        assert_eq!(surface_role(Some("#ffffff")), None);
    }
}
