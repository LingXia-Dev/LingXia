//! Box geometry, virtual-list window reconciliation and the layout pass.
use crate::protocol::{field, tag};
pub(crate) mod grid;
pub mod list;
pub(crate) mod list_layout;
pub(crate) mod persistent;
pub(crate) mod scroll_anchor;
pub(crate) mod style;
#[cfg(test)]
mod tests;

use crate::layout::style::*;
use crate::protocol::Record;
use crate::scene::display::*;
use crate::scene::node::*;
use crate::text::shape::*;
use parley::{FontContext, LayoutContext};
use std::{collections::HashMap, sync::Arc};
use taffy::prelude::*;
use taffy::util::ResolveOrZero;

/// A glyph run by its shaped text's entry, line breaks, line, run and scale.
pub(crate) type InkKey = (u64, crate::text::cache::Lines, u32, u32, u32);

/// A `<vector>`'s resolved geometry by its parsed source pointer, box and scale.
pub(crate) type VectorKey = (usize, [u32; 4], u32);

pub(crate) struct CachedVector {
    /// Keeps the parsed source alive so its pointer key cannot be reused while cached.
    pub(crate) _source: Arc<crate::scene::vector::Vector>,
    pub(crate) palette: crate::theme::Palette,
    pub(crate) vector: Arc<crate::scene::vector::Vector>,
    pub(crate) shapes: Vec<(Arc<kurbo::BezPath>, crate::scene::vector::Tint)>,
    pub(crate) work: usize,
    pub(crate) used: u64,
}

pub struct Renderer {
    pub(crate) text_scale: crate::text::scale::TextScale,
    pub(crate) fonts: FontContext,
    pub(crate) locale: Option<parley::fontique::Language>,
    pub(crate) text: LayoutContext<crate::text::RunBrush>,
    pub(crate) text_cache: crate::text::cache::TextCache,
    /// Text measurements Taffy asked for, so tests can see a relayout that reused them.
    #[cfg(test)]
    pub(crate) texts_measured: usize,
    pub(crate) shadow_cache: crate::scene::shadow::MaskCache,
    pub(crate) text_time: std::time::Duration,
    pub(crate) safe_area: style::SafeArea,
    /// The environment's inline direction; `dir` overrides it per subtree.
    pub(crate) rtl: bool,
    /// The environment's appearance; colours come from `palette`.
    pub(crate) dark: bool,
    pub(crate) palette: crate::theme::Palette,
    /// The page lies over others: see [`crate::theme::floor`].
    pub(crate) floats: bool,
    /// Whether the page's glass is drawn as glass; a held thumb swells only into a lens.
    pub(crate) shows_glass: bool,
    /// The pressed control: switches and checkboxes paint their own press state.
    pub(crate) pressed: Option<String>,
    /// The keyboard-focused control: switches and checkboxes ring their own indicator.
    pub(crate) focused: Option<String>,
    /// The editor holding text focus: a truncated input shows its whole value while editing.
    pub(crate) editing: Option<String>,
    /// That editor and the range of its value an input method composes, in UTF-16 units.
    pub(crate) composing: Option<(String, [u32; 2])>,
    /// `@font-face` names this page declared, to the families their loaded files registered.
    pub(crate) font_faces: std::collections::HashMap<String, Vec<String>>,
    /// The theme pack's faces for `sans`, `serif` and `mono`, from the page's scales.
    pub(crate) theme_families: crate::text::shape::ThemeFamilies,
    /// The theme's font files registered under those names.
    pub(crate) worn: crate::text::theme_fonts::Worn,
    /// The layout tree of the last frame, whose cached boxes the next one starts from.
    pub(crate) layout_tree: Option<persistent::LayoutTree>,
    /// Ink boxes of laid-out glyph runs, relative to the run origin, with the layout pass
    /// that last used each.
    pub(crate) ink_cache: HashMap<InkKey, (Option<[f32; 4]>, u64)>,
    pub(crate) ink_pass: u64,
    /// Resolved `<vector>` geometry kept across layout passes while source, box and palette hold.
    pub(crate) vector_cache: HashMap<VectorKey, CachedVector>,
    /// Single-line advances `ch` units and date and time fields size by, by shaping input.
    pub(crate) advances: HashMap<crate::text::cache::Key, f32>,
    pub(crate) videos: crate::scene::video::Sources,
    pub(crate) webviews: crate::scene::webview::WebViews,
    /// Whether `focused` shows: false when a pointer moved it, so no indicator ring.
    pub(crate) focus_visible: bool,
    /// The theme's small control radius (`radius.sm`), which a focused link's ring takes.
    pub(crate) control_radius: f32,
    /// This frame's min- and max-content widths of each content box a page reads, by record.
    pub(crate) intrinsic: HashMap<usize, [f32; 2]>,
    /// Popovers the last composition flipped off their authored side: `side-*:` follows them.
    pub(crate) flipped: HashMap<String, crate::scene::anchor::LogicalSide>,
    /// Popovers the last composition capped to the room on their side, by identity.
    pub(crate) popover_caps: HashMap<String, f32>,
    /// The focused editor's caret and selection, relative to its box, for popovers anchored to them.
    pub(crate) editor_parts: HashMap<String, [[f32; 4]; 2]>,
    /// The drawings this page's canvases show, by canvas id.
    pub(crate) canvases: crate::scene::canvas::Store,
    /// Dev sessions: texts this frame laid out past their box with nothing hiding it, by identity.
    pub(crate) text_overflows: Vec<(String, String)>,
    /// Pictures' own sizes by source, one pixel per point; a failed one is 0×0.
    pub(crate) natural: HashMap<String, [f32; 2]>,
}

#[cfg(test)]
#[path = "tests/ch_width.rs"]
mod ch_width_tests;
#[cfg(test)]
#[path = "tests/control_height.rs"]
mod control_height_tests;
#[cfg(test)]
#[path = "tests/overflow_center.rs"]
mod overflow_center_tests;
#[cfg(test)]
#[path = "tests/replaced_stretch.rs"]
mod replaced_stretch_tests;
#[cfg(test)]
#[path = "tests/squeezed_padding.rs"]
mod squeezed_padding_tests;
#[cfg(test)]
#[path = "tests/text_scale.rs"]
mod text_scale_layout_tests;

impl Default for Renderer {
    fn default() -> Self {
        let fonts = crate::text::fonts::context();
        let videos = crate::scene::video::Sources::default();
        let webviews = crate::scene::webview::WebViews::new(videos.scope());
        Self {
            text_scale: Default::default(),
            fonts,
            locale: None,
            text: LayoutContext::new(),
            text_cache: Default::default(),
            #[cfg(test)]
            texts_measured: 0,
            shadow_cache: Default::default(),
            text_time: std::time::Duration::ZERO,
            safe_area: Default::default(),
            rtl: false,
            dark: false,
            shows_glass: true,
            palette: crate::theme::Palette::builtin(false),
            floats: false,
            pressed: None,
            focused: None,
            editing: None,
            composing: None,
            font_faces: Default::default(),
            theme_families: Default::default(),
            worn: Default::default(),
            layout_tree: None,
            ink_cache: HashMap::new(),
            ink_pass: 0,
            vector_cache: HashMap::new(),
            advances: HashMap::new(),
            videos,
            webviews,
            focus_visible: true,
            control_radius: crate::protocol::scales::Scales::builtin().control_radius(),
            intrinsic: HashMap::new(),
            flipped: HashMap::new(),
            popover_caps: HashMap::new(),
            editor_parts: HashMap::new(),
            canvases: Default::default(),
            text_overflows: Vec::new(),
            natural: HashMap::new(),
        }
    }
}

impl Renderer {
    pub(crate) fn clear_text_cache(&mut self) {
        // Measured text sizes in the kept layout tree came from the cleared shapes.
        self.layout_tree = None;
        self.ink_cache.clear();
        self.vector_cache.clear();
        self.advances.clear();
        self.text_cache.clear();
        self.shadow_cache.clear();
    }
    /// Replaces a shared editor only when `edits` change it, so frame copies of the input
    /// state share every editor they do not edit.
    pub(crate) fn edit_text(
        &mut self,
        editor: &mut std::sync::Arc<crate::text::input::Editor>,
        edits: &[crate::text::input::Edit],
    ) -> Result<crate::text::input::Change, String> {
        let (next, change) = editor
            .batch_applied(edits, &mut self.fonts, &mut self.text)
            .map_err(crate::text::input::Error::message)?;
        if let Some(next) = next {
            *editor = std::sync::Arc::new(next);
        }
        Ok(change)
    }

    pub(crate) fn answered_text(
        &mut self,
        editor: &crate::text::input::Editor,
        before: &crate::text::input::Editor,
        left: Option<String>,
    ) -> Option<crate::text::input::Editor> {
        editor.answered(before, left, &mut self.fonts, &mut self.text)
    }

    /// The bytes of its drawn text between which editor `identity` composes.
    fn composed_edges(
        &self,
        identity: &str,
        record: &Record,
        paragraph: Option<&crate::text::runs::Paragraph>,
    ) -> Option<[usize; 2]> {
        let (_, [start, end]) = self.composing.as_ref().filter(|(id, _)| id == identity)?;
        let value = record.string(field::INPUT_VALUE)?;
        let shown = crate::text::runs::shown_map(record, paragraph);
        Some([
            shown.display_byte(value, *start)?,
            shown.display_byte(value, *end)?,
        ])
    }

    /// Editor `identity` of `records` alone, its lines broken at `width`: what its next frame
    /// draws while its box keeps its width.
    pub(crate) fn editor_layout(
        &mut self,
        records: &[Record],
        identity: &str,
        width: f32,
    ) -> Option<(
        parley::Layout<crate::text::RunBrush>,
        crate::text::editing::ShownMap,
    )> {
        let index = crate::protocol::identities(records)
            .iter()
            .position(|id| &**id == identity)?;
        let record = &records[index];
        let directions = style::directions(records, self.rtl);
        let styles = crate::text::style::computed(records, &directions);
        let paragraph = crate::text::runs::paragraphs(records, &styles).swap_remove(index);
        let (text, runs) = match &paragraph {
            Some(paragraph) => (
                paragraph.text.clone(),
                paragraph
                    .runs
                    .iter()
                    .map(|(run, range)| (range.clone(), &styles[*run]))
                    .collect(),
            ),
            None => (
                crate::text::style::display_texts(records, &styles).swap_remove(index),
                Vec::new(),
            ),
        };
        let edges = self.composed_edges(identity, record, paragraph.as_ref());
        let mut shaped = self.shape_composing(record, &styles[index], &text, &runs, edges)?;
        // A single line never wraps: it scrolls.
        let width = if record.tag == tag::INPUT {
            width.max(shaped.full_width())
        } else {
            width
        };
        self.text_cache.break_lines(
            &mut shaped,
            Some(width),
            Some(styles[index].align),
            Default::default(),
        );
        Some((
            shaped.into_layout(),
            crate::text::runs::shown_map(record, paragraph.as_ref()),
        ))
    }

    pub fn render(
        &mut self,
        records: &[Record],
        width: u16,
        height: u16,
        scale: f32,
    ) -> Result<Frame, String> {
        self.layout(records, width, height, scale)?.rasterize()
    }

    pub fn layout(
        &mut self,
        records: &[Record],
        width: u16,
        height: u16,
        scale: f32,
    ) -> Result<DisplayList, String> {
        self.layout_scrolled(records, width, height, scale, &HashMap::new())
    }

    /// `em` for a node of `font` px: its size after the text scale, that scale capped at 1.5×.
    fn em_px(&self, font: f32) -> f32 {
        if font > 0.0 {
            font * (self.text_scale.map(font) / font).min(1.5)
        } else {
            0.0
        }
    }

    /// `records` with each `em` step on a padding, margin, gap or inset resolved to px, so the
    /// box rules read it like any length. Borrowed when no node has one.
    fn em_spacing<'a>(
        &self,
        records: &'a [Record],
        styles: &[crate::text::style::TextStyle],
    ) -> std::borrow::Cow<'a, [Record]> {
        let spacing = crate::protocol::SCALED_FIELDS
            .iter()
            .find(|(scale, _)| *scale == "em")
            .map_or(&[][..], |(_, fields)| *fields);
        let spacing = |id: usize| {
            spacing.contains(&id)
                && !matches!(
                    id,
                    field::WIDTH
                        | field::HEIGHT
                        | field::MIN_WIDTH
                        | field::MIN_HEIGHT
                        | field::MAX_WIDTH
                        | field::MAX_HEIGHT
                )
        };
        let has = |record: &Record| {
            record
                .fields
                .iter()
                .any(|(id, _)| spacing(*id) && crate::protocol::scales::em(record, *id).is_some())
        };
        if !records.iter().any(has) {
            return std::borrow::Cow::Borrowed(records);
        }
        let mut resolved = records.to_vec();
        for (index, record) in resolved.iter_mut().enumerate() {
            let em_px = self.em_px(styles[index].size);
            let steps: Vec<(usize, f32)> = record
                .fields
                .iter()
                .filter(|(id, _)| spacing(*id))
                .filter_map(|(id, _)| {
                    let (times, plus) = crate::protocol::scales::em(record, *id)?;
                    let px = times * em_px + plus;
                    let signed = matches!(crate::protocol::FIELDS[*id].1, "margin" | "inset");
                    Some((*id, if signed { px } else { px.max(0.0) }))
                })
                .collect();
            for (id, px) in steps {
                record
                    .fields
                    .set(id, serde_json::Value::from(f64::from(px)));
            }
        }
        std::borrow::Cow::Owned(resolved)
    }

    /// Offsets belong to the native presenter; scrolling does not require a View render call.
    pub fn layout_scrolled(
        &mut self,
        records: &[Record],
        width: u16,
        height: u16,
        scale: f32,
        offsets: &HashMap<String, f32>,
    ) -> Result<DisplayList, String> {
        if records.iter().any(|record| {
            record
                .fields
                .iter()
                .any(|(field, _)| *field == field::ANIMATION)
        }) {
            return Err("VIEW_ANIMATION: page requires animation presentation scheduling".into());
        }
        self.text_time = std::time::Duration::ZERO;
        self.text_cache.begin_frame();
        crate::scene::build::trim_vectors(&mut self.vector_cache, self.ink_pass);
        crate::scene::build::trim_ink(&mut self.ink_cache, &mut self.ink_pass);
        if offsets.values().any(|value| !value.is_finite()) {
            return Err("VIEW_SCROLL: non-finite offset".into());
        }
        if width == 0
            || height == 0
            || width > 4096
            || height > 4096
            || !scale.is_finite()
            || scale <= 0.0
        {
            return Err("VIEW_VIEWPORT: invalid dimensions".into());
        }
        let groups = crate::semantics::groups::control_groups(records)?;
        let directions = style::directions(records, self.rtl);
        let styles = crate::text::style::computed(records, &directions);
        let mut texts = crate::text::style::display_texts(records, &styles);
        let paragraphs = crate::text::runs::paragraphs(records, &styles);
        let identities = crate::protocol::identities(records);
        let mut layouts: Vec<Option<crate::text::cache::ShapedText>> =
            Vec::with_capacity(records.len());
        for (index, record) in records.iter().enumerate() {
            let runs: Vec<_> = match &paragraphs[index] {
                Some(paragraph) => {
                    texts[index] = paragraph.text.clone();
                    paragraph
                        .runs
                        .iter()
                        .map(|(run, range)| (range.clone(), &styles[*run]))
                        .collect()
                }
                None => Vec::new(),
            };
            let edges = self.composed_edges(&identities[index], record, paragraphs[index].as_ref());
            let text = &texts[index];
            layouts.push(self.shape_composing(record, &styles[index], text, &runs, edges));
        }
        let parents = style::layout_parents(records);
        let needs_baselines = records.iter().any(|record| {
            record.string(field::ALIGN) == Some("baseline")
                || record.string(field::ALIGN_SELF) == Some("baseline")
        });
        let mut kept = persistent::LayoutTree::reuse(
            self.layout_tree.take(),
            persistent::FrameKey {
                width,
                height,
                scale: scale.to_bits(),
                baselines: needs_baselines,
            },
        );
        let mut ids = Vec::with_capacity(records.len());
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); records.len()];
        let mut pictures: Vec<Option<[f32; 2]>> = vec![None; records.len()];
        let spaced = self.em_spacing(records, &styles);
        for (index, record) in records.iter().enumerate() {
            let mut style = style::node_style(
                &spaced,
                index,
                (width, height, scale),
                self.safe_area,
                directions[index],
            )?;
            // Runs are shaped inside their paragraph and take no box of their own.
            let run = matches!(record.tag, tag::SPAN | tag::LINK);
            if run {
                style.display = Display::None;
            }
            let em_px = self.em_px(styles[index].size);
            let em = |id| {
                crate::protocol::scales::em(record, id)
                    .map(|(times, plus)| length((times * em_px + plus).max(0.0)))
            };
            if let Some(px) = em(field::WIDTH) {
                style.size.width = px;
            }
            if let Some(px) = em(field::HEIGHT) {
                style.size.height = px;
            }
            if let Some(px) = em(field::MIN_WIDTH) {
                style.min_size.width = px;
            }
            if let Some(px) = em(field::MIN_HEIGHT) {
                style.min_size.height = px;
            }
            if let Some(px) = em(field::MAX_WIDTH) {
                style.max_size.width = px;
            }
            if let Some(px) = em(field::MAX_HEIGHT) {
                style.max_size.height = px;
            }
            if let Some(cap) = style::popover_cap(record) {
                style.max_size.height = length(cap);
            }
            let ch = |id| record.number(id);
            let width_ch = ch(field::WIDTH_CH);
            let min_width_ch = ch(field::MIN_WIDTH_CH);
            let max_width_ch = ch(field::MAX_WIDTH_CH);
            if width_ch.is_some() || min_width_ch.is_some() || max_width_ch.is_some() {
                let zero = self.zero_advance(&styles[index]);
                if let Some(n) = width_ch {
                    style.size.width = length(n * zero);
                }
                if let Some(n) = min_width_ch {
                    style.min_size.width = length(n * zero);
                }
                if let Some(n) = max_width_ch {
                    style.max_size.width = length(n * zero);
                }
            }
            // A date or time field is never narrower than the widest value it can show.
            // A percent minimum is left to the author.
            let authored = match style.min_size.width.expand() {
                taffy::style::ExpandedDimension::Auto => Some(0.0),
                taffy::style::ExpandedDimension::Length(px) => Some(px),
                _ => None,
            };
            if let (Some(template), Some(authored)) = (record.string(field::SIZE_TEXT), authored) {
                let content = self.template_advance(&styles[index], template);
                let padding = style.padding.resolve_or_zero(None, |_, _| 0.0);
                let border = style.border.resolve_or_zero(None, |_, _| 0.0);
                let need =
                    (content + padding.left + padding.right + border.left + border.right).ceil();
                style.min_size.width = length(authored.max(need));
            }
            if record.tag == tag::IMAGE {
                let picture = self.picture_size(record, &style);
                // The picture's shape sets a free axis from the other, unless `aspect-*` does.
                if let Some([w, h]) = picture
                    && w > 0.0
                    && h > 0.0
                    && style.aspect_ratio.is_none()
                    && free_axes(&style).contains(&true)
                {
                    style.aspect_ratio = Some(w / h);
                }
                pictures[index] = Some(picture.unwrap_or([0.0; 2]));
            }
            let measure = match &layouts[index] {
                _ if record.tag == tag::IMAGE => {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    pictures[index]
                        .map(|size| size.map(f32::to_bits))
                        .hash(&mut hasher);
                    Some(hasher.finish())
                }
                Some(text) => text.measure_key().map(|shape| {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    shape.hash(&mut hasher);
                    record.tag.hash(&mut hasher);
                    (styles[index].nowrap, styles[index].text_wrap).hash(&mut hasher);
                    for id in [field::TEXT_LINES, field::ROWS, field::MAX_ROWS] {
                        record.number(id).map(f32::to_bits).hash(&mut hasher);
                    }
                    hasher.finish()
                }),
                None => Some(0),
            };
            ids.push(kept.node(&identities[index], style, index, measure)?);
            if let Some(parent) = parents[index].filter(|_| !run) {
                children[parent].push(index);
            }
        }
        // CSS `order` reorders flex and grid items for layout; reading order keeps the source.
        let mut nodes = Vec::new();
        for (parent, mut items) in children.into_iter().enumerate() {
            let record = &records[parent];
            if matches!(record.tag, tag::SPAN | tag::LINK) {
                continue;
            }
            nodes.clear();
            if record.tag == tag::LIST {
                let leading = record.number(field::LIST_LEADING).unwrap_or(0.0);
                nodes.push(kept.spacer(&identities[parent], 0, leading)?);
                nodes.extend(items.iter().map(|item| ids[*item]));
                // A row kept apart from the window stands off it by the rows between.
                if let Some(gaps) = record.get(field::LIST_GAPS).and_then(|g| g.as_array()) {
                    let row = |item: &usize| records[*item].number(field::LIST_ROW_INDEX);
                    let breaks = items
                        .windows(2)
                        .enumerate()
                        .filter(|(_, pair)| row(&pair[1]) != row(&pair[0]).map(|r| r + 1.0));
                    for (nth, ((at, _), gap)) in breaks.zip(gaps).enumerate() {
                        let height = gap.as_f64().unwrap_or(0.0) as f32;
                        let spacer = kept.spacer(&identities[parent], 2 + nth, height)?;
                        nodes.insert(at + 2 + nth, spacer);
                    }
                }
                let trailing = record.number(field::LIST_TRAILING).unwrap_or(0.0);
                nodes.push(kept.spacer(&identities[parent], 1, trailing)?);
            } else {
                items.sort_by_key(|item| records[*item].number(field::ORDER).unwrap_or(0.0) as i32);
                nodes.extend(items.iter().map(|item| ids[*item]));
            }
            kept.set_children(ids[parent], &nodes)?;
        }
        kept.prune()?;
        let root = *ids.first().ok_or("VIEW_ROOT: missing")?;
        let tree = &mut kept.tree;
        let mut measure = |mut inputs: taffy::LayoutInput,
                           _: taffy::NodeId,
                           context: Option<&mut usize>,
                           style: &taffy::Style|
         -> taffy::LayoutOutput {
            let index = context.as_ref().map(|index| **index);
            // Taffy applies `aspect-ratio` to styled sizes only; a size the parent
            // fixes (a flexed main size, a stretched cross size) must derive the other axis.
            if let Some(ratio) = style.aspect_ratio.filter(|r| r.is_finite() && *r > 0.0) {
                let known = &mut inputs.known_dimensions;
                match (known.width, known.height) {
                    (Some(width), None) => known.height = Some(width / ratio),
                    (None, Some(height)) => known.width = Some(height * ratio),
                    _ => {}
                }
            }
            let parent_size = inputs.parent_size;
            let mut output = taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, available| {
                    // A percentage of a box smaller than its own padding arrives below zero.
                    let known = known.map(|side| side.map(|side| side.max(0.0)));
                    if let Some(picture) = index.and_then(|i| pictures[i]) {
                        return replaced(picture, known, style, parent_size);
                    }
                    let tag = context.as_ref().map(|i| records[**i].tag).unwrap_or(0);
                    let control = context.as_ref().map(|i| &records[**i]);
                    let reserve = context
                        .as_ref()
                        .map_or(0.0, |i| check_reserve(&records[**i]));
                    let single_line = matches!(tag, tag::INPUT | tag::SELECT)
                        || context.as_ref().is_some_and(|i| styles[**i].nowrap);
                    let limit = context
                        .as_ref()
                        .and_then(|i| records[**i].number(field::TEXT_LINES))
                        .map(|n| n as usize);
                    let rows = context.as_ref().and_then(|i| {
                        let record = &records[**i];
                        record
                            .number(field::ROWS)
                            .map(|rows| (rows, record.number(field::MAX_ROWS)))
                    });
                    let wrap = context
                        .as_ref()
                        .map(|i| crate::text::cache::Wrap::of(&records[**i], &styles[**i]))
                        .unwrap_or_default();
                    let Some(layout) = context.and_then(|i| layouts[*i].as_mut()) else {
                        return Size::ZERO;
                    };
                    #[cfg(test)]
                    {
                        self.texts_measured += 1;
                    }
                    // Taffy supplies border-box known dimensions but content-box
                    // available space. Wrapping must match the painted content box.
                    // The narrowest width holds the longest word whole: `break-word` cuts it only
                    // in a box narrower still, while `anywhere` goes down to a letter, as in CSS.
                    let max_width = match available.width {
                        AvailableSpace::Definite(w) => Some(w),
                        AvailableSpace::MinContent => {
                            Some(layout.calculate_content_widths().min.ceil() + reserve)
                        }
                        AvailableSpace::MaxContent => None,
                    };
                    let started = std::time::Instant::now();
                    self.text_cache.break_lines(
                        layout,
                        if single_line {
                            None
                        } else {
                            max_width.map(|w| (w - reserve).max(0.0))
                        },
                        None,
                        wrap,
                    );
                    self.text_time += started.elapsed();
                    let (width, mut height) = text_extent(layout, limit);
                    // An editor's text clips or scrolls inside it, as on the web: it never
                    // holds a shrinking box open, only asks for room when there is some.
                    let width = if matches!(tag, tag::INPUT | tag::SELECT | tag::TEXTAREA)
                        && available.width == AvailableSpace::MinContent
                    {
                        0.0
                    } else {
                        width
                    };
                    // An autosizing textarea grows with its lines between `rows` and `maxRows`.
                    if let Some((rows, max_rows)) = rows {
                        let line = layout
                            .lines()
                            .next()
                            .map(|line| line.metrics().line_height)
                            .filter(|height| *height > 0.0)
                            .unwrap_or(16.0 * 1.25);
                        height = height.max(rows * line);
                        if let Some(max) = max_rows {
                            height = height.min(max * line);
                        }
                    }
                    Size {
                        width: known.width.unwrap_or(width.ceil() + reserve),
                        height: known
                            .height
                            .unwrap_or(height.ceil().max(control.map_or(0.0, check_height))),
                    }
                },
            );
            if let Some(index) = index.filter(|_| needs_baselines)
                && let Some(text) = layouts[index].as_mut()
            {
                let record = &records[index];
                let padding = style
                    .padding
                    .resolve_or_zero(inputs.parent_size.width, |_, _| 0.0);
                let border = style
                    .border
                    .resolve_or_zero(inputs.parent_size.width, |_, _| 0.0);
                let top = padding.top + border.top;
                let bottom = padding.bottom + border.bottom;
                // Known dimensions can bypass measurement. Reflow against
                // the final content width so the reported baseline matches paint.
                let started = std::time::Instant::now();
                let width = if record.tag == tag::INPUT {
                    None
                } else {
                    Some(
                        (output.size.width
                            - padding.left
                            - padding.right
                            - border.left
                            - border.right
                            - check_reserve(record))
                        .max(0.0),
                    )
                };
                self.text_cache.break_lines(
                    text,
                    width,
                    None,
                    crate::text::cache::Wrap::of(record, &styles[index]),
                );
                self.text_time += started.elapsed();
                let label_y = if matches!(
                    record.tag,
                    tag::BUTTON | tag::INPUT | tag::CHECKBOX | tag::SWITCH | tag::SELECT
                ) {
                    ((output.size.height - top - bottom - text.height()) / 2.0).max(0.0)
                } else {
                    0.0
                };
                output.baselines.first = text
                    .lines()
                    .next()
                    .map(|line| top + label_y + line.metrics().baseline);
            }
            output
        };
        tree.compute_layout_with_measure(
            root,
            Size {
                width: AvailableSpace::Definite(width as f32 / scale),
                height: AvailableSpace::Definite(height as f32 / scale),
            },
            &mut measure,
        )
        .map_err(|e| e.to_string())?;
        // A box a page reads (`onLayout`, a handle's `box`) also reports its content's intrinsic widths.
        let probed: Vec<usize> = (0..records.len())
            .filter(|&index| {
                records[index]
                    .fields
                    .iter()
                    .any(|(id, _)| *id == field::ON_LAYOUT)
            })
            .collect();
        let widths = if probed.is_empty() {
            Vec::new()
        } else {
            let nodes: Vec<_> = probed.iter().map(|&index| ids[index]).collect();
            tree.intrinsic_widths_with_measure(&nodes, &mut measure)
        };
        self.intrinsic.clear();
        for (&index, [min, max]) in probed.iter().zip(widths) {
            let layout = tree.layout(ids[index]).map_err(|e| e.to_string())?;
            let edges = layout.padding.left
                + layout.padding.right
                + layout.border.left
                + layout.border.right;
            self.intrinsic
                .insert(index, [(min - edges).max(0.0), (max - edges).max(0.0)]);
        }
        let retained = self.build_scene(
            &spaced,
            &*tree,
            &ids,
            (&styles, &texts, &paragraphs),
            &mut layouts,
            &groups,
            &identities,
            (width, height, scale),
        )?;
        self.layout_tree = Some(kept);
        Arc::new(retained).compose(offsets)
    }
}

impl Renderer {
    /// An `<image>`'s own size: its picture's, else its placeholder's while both axes are
    /// unsized; `None` until one is known.
    fn picture_size(&self, record: &Record, style: &Style) -> Option<[f32; 2]> {
        let source = |id| {
            record
                .string(id)
                .and_then(|src| self.natural.get(src))
                .copied()
        };
        source(field::IMAGE_SRC).or_else(|| {
            (free_axes(style) == [true; 2])
                .then(|| source(field::IMAGE_PLACEHOLDER))
                .flatten()
        })
    }
}

/// The axes neither sized nor held by both insets: an `<image>` takes its picture's size there.
fn free_axes(style: &Style) -> [bool; 2] {
    let held = |a: LengthPercentageAuto, b: LengthPercentageAuto| {
        style.position == Position::Absolute && !a.is_auto() && !b.is_auto()
    };
    [
        style.size.width.is_auto() && !held(style.inset.left, style.inset.right),
        style.size.height.is_auto() && !held(style.inset.top, style.inset.bottom),
    ]
}

/// A replaced box's content size from its picture's: a known axis sets the other through the
/// picture's shape, and the min and max sizes cap it keeping that shape, as CSS sizes an `<img>`.
fn replaced(
    [width, height]: [f32; 2],
    known: Size<Option<f32>>,
    style: &Style,
    parent: Size<Option<f32>>,
) -> Size<f32> {
    use taffy::util::MaybeResolve;
    if width <= 0.0 || height <= 0.0 {
        return Size {
            width: known.width.unwrap_or(0.0),
            height: known.height.unwrap_or(0.0),
        };
    }
    let ratio = style.aspect_ratio.unwrap_or(width / height);
    match (known.width, known.height) {
        (Some(w), Some(h)) => Size {
            width: w,
            height: h,
        },
        (Some(w), None) => Size {
            width: w,
            height: w / ratio,
        },
        (None, Some(h)) => Size {
            width: h * ratio,
            height: h,
        },
        (None, None) => {
            let padding = style.padding.resolve_or_zero(parent.width, |_, _| 0.0);
            let border = style.border.resolve_or_zero(parent.width, |_, _| 0.0);
            let content = |value: Option<f32>, edge: f32| value.map(|v| (v - edge).max(0.0));
            let across = padding.left + padding.right + border.left + border.right;
            let down = padding.top + padding.bottom + border.top + border.bottom;
            let resolve = |d: Dimension, of: Option<f32>| d.maybe_resolve(of, |_, _| 0.0);
            let max_w = content(resolve(style.max_size.width, parent.width), across);
            let max_h = content(resolve(style.max_size.height, parent.height), down);
            let min_w = content(resolve(style.min_size.width, parent.width), across);
            let min_h = content(resolve(style.min_size.height, parent.height), down);
            let mut w = width;
            if let Some(max) = max_w {
                w = w.min(max);
            }
            if let Some(min) = min_w {
                w = w.max(min);
            }
            let mut h = w / ratio;
            if let Some(max) = max_h.filter(|max| h > *max) {
                h = max;
                w = h * ratio;
            }
            if let Some(min) = min_h.filter(|min| h < *min) {
                h = min;
                w = h * ratio;
            }
            Size {
                width: w,
                height: h,
            }
        }
    }
}
