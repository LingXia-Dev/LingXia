//! Terminal frame -> instanced `Quad` + `DrawBatch` scene builder and Kitty image layout.
//!
//! Pure CPU geometry shared by Windows and macOS; depends on no GPU device or OS API.

use std::ops::Range;

use crate::{
    ATTR_BOLD, ATTR_DIM, ATTR_HIDDEN, ATTR_INVERSE, ATTR_ITALIC, ATTR_STRIKE, CursorVisualStyle,
    FrameCell, TerminalFrame, TerminalImageSnapshot, TerminalScrollbar, UnicodePlaceholder,
    contrast, decode_unicode_placeholder,
};

use super::atlas::{GlyphAtlas, SPRITE_STYLE, sprite_atlas_key};
use super::{BOLD, BOLD_ITALIC, FontMetrics, FontRasterizer, ITALIC, REGULAR, sprites};

/// One instanced rectangle: pixel rect `[x, y, w, h]`, linear premultiplied RGBA color,
/// atlas/texture UV `[u0, v0, u1, v1]`, and shader params (`params[0] = 1.0` for colored
/// sprites/images that keep their own color instead of tinting).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub rect: [f32; 4],
    pub color: [f32; 4],
    pub uv: [f32; 4],
    pub params: [f32; 4],
}

/// Opaque handle to an uploaded GPU texture (Kitty image or host overlay icon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureId(pub u64);

/// A contiguous range of [`Quad`] instances drawn with the same texture and sampler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawBatch {
    pub range: Range<usize>,
    /// `None` selects the glyph atlas; `Some(id)` selects an uploaded texture.
    pub texture: Option<TextureId>,
    /// `true` uses linear filtering (Kitty images/icons); `false` uses nearest (snapped glyphs).
    pub linear: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GridPoint {
    pub row: u16,
    pub col: u16,
}

/// From one cell up to another, which is not part of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub start: GridPoint,
    pub end: GridPoint,
    /// The columns between the two in every row, instead of all that is read between them.
    pub block: bool,
}

impl Selection {
    fn columns(self, row: u16, cols: u16) -> Option<(u16, u16)> {
        if !(self.start.row..=self.end.row).contains(&row) {
            return None;
        }
        let first = if self.block || row == self.start.row {
            self.start.col
        } else {
            0
        };
        let last = if self.block || row == self.end.row {
            self.end.col
        } else {
            cols
        };
        (first < last).then_some((first, last))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchHighlight {
    pub row: u16,
    pub start_col: u16,
    pub end_col: u16,
    pub active: bool,
}

impl SearchHighlight {
    /// The color drawn over the cells, and how much of them it covers.
    fn fill(self) -> (u32, f32) {
        if self.active {
            (0xd99000, 0.52)
        } else {
            (0xc9a000, 0.25)
        }
    }
}

/// Part of the link under the pointer, on one visible row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkUnderline {
    pub row: u16,
    pub start_col: u16,
    /// Exclusive.
    pub end_col: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PaneView {
    pub scrollbar: Option<TerminalScrollbar>,
    pub exited: bool,
    /// The user types here; elsewhere the cursor is an outline.
    pub focused: bool,
    /// The cursor blinks and does not show now.
    pub cursor_off: bool,
}

/// Visual chrome parameters supplied by the host shell for a pane.
#[derive(Debug, Clone, Copy)]
pub struct PaneChrome {
    pub cursor: u32,
    pub selection_background: u32,
    pub selection_foreground: u32,
    pub padding: i32,
    pub dim_percent: u32,
    pub scrollbar_width: i32,
    pub scrollbar_margin: i32,
    pub scrollbar_min_thumb: i32,
    pub scrollbar_max_thumb: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageDraw {
    pub image_id: u32,
    pub placement_id: u32,
    pub z_index: i32,
    pub destination: [f32; 4],
    pub source: [f32; 4],
}

#[derive(Clone, Copy, PartialEq)]
struct RunStyle {
    face: usize,
    color: u32,
    strike: bool,
    underline: &'static str,
    underline_color: u32,
}

/// Converts a terminal pane's [`TerminalFrame`] into instanced [`Quad`]s.
pub struct PaneBuilder<'a, F: FontRasterizer + ?Sized> {
    pub quads: &'a mut Vec<Quad>,
    pub fonts: &'a mut F,
    pub atlas: &'a mut GlyphAtlas,
    pub metrics: FontMetrics,
    pub chrome: PaneChrome,
}

impl<F: FontRasterizer + ?Sized> PaneBuilder<'_, F> {
    /// Emits backgrounds, selection, search highlights, text, cursor, and scrollbar.
    ///
    /// Returns the index in `self.quads` where foreground elements (text/cursor/scrollbar)
    /// begin, so callers can interleave negative-`z_index` Kitty images between backgrounds
    /// and foregrounds.
    pub fn pane(
        &mut self,
        frame: &TerminalFrame,
        view: PaneView,
        selection: Option<Selection>,
        search: &[SearchHighlight],
        rect: Rect,
        dim: bool,
    ) -> usize {
        let origin = (
            (rect.left + self.chrome.padding) as f32,
            (rect.top + self.chrome.padding) as f32,
        );
        let background = frame.default_bg >> 8;
        let foreground = frame.default_fg >> 8;

        self.solid(
            rect.left as f32,
            rect.top as f32,
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
            background,
        );

        // Backgrounds first so a later cell never covers the right half of a wide glyph.
        for (index, cell) in frame.cells.iter().enumerate() {
            if cell.attrs & ATTR_INVERSE == 0 && cell.bg & 0xff == 0 {
                continue;
            }
            let (_, mut fill) = resolve_colors(cell, background, foreground);
            if dim {
                fill = blend_rgb(fill, background, self.chrome.dim_percent);
            }
            let (row, col) = frame.position(index);
            self.solid(
                origin.0 + f32::from(col) * self.metrics.cell_width,
                origin.1 + f32::from(row) * self.metrics.line_height,
                self.metrics.cell_width * f32::from(cell.columns.max(1)),
                self.metrics.line_height,
                fill,
            );
        }

        if let Some(selection) = selection {
            for row in selection.start.row..=selection.end.row {
                let Some((first, last)) = selection.columns(row, frame.cols) else {
                    continue;
                };
                self.solid(
                    origin.0 + f32::from(first) * self.metrics.cell_width,
                    origin.1 + f32::from(row) * self.metrics.line_height,
                    f32::from(last - first) * self.metrics.cell_width,
                    self.metrics.line_height,
                    self.chrome.selection_background,
                );
            }
        }

        for highlight in search {
            let (color, alpha) = highlight.fill();
            self.solid_alpha(
                origin.0 + f32::from(highlight.start_col) * self.metrics.cell_width,
                origin.1 + f32::from(highlight.row) * self.metrics.line_height,
                f32::from(highlight.end_col - highlight.start_col) * self.metrics.cell_width,
                self.metrics.line_height,
                color,
                alpha,
            );
        }

        let foreground_start = self.quads.len();
        self.text(
            frame,
            origin,
            (background, foreground),
            selection,
            search,
            dim,
        );

        if !view.exited && !view.cursor_off && frame.cursor.visible {
            self.cursor(frame, origin, background, foreground, view.focused);
        }

        for mark in &frame.marks {
            const WIDTH: f32 = 3.0;
            let height = (self.metrics.line_height * 0.6).round();
            let row = origin.1 + f32::from(mark.row) * self.metrics.line_height;
            self.solid(
                rect.left as f32 + ((self.chrome.padding as f32 - WIDTH) / 2.0).floor(),
                row + ((self.metrics.line_height - height) / 2.0).floor(),
                WIDTH,
                height,
                mark.color >> 8,
            );
        }

        if let Some(scrollbar) = view.scrollbar {
            self.scrollbar(scrollbar, rect, background, foreground);
        }
        foreground_start
    }

    fn cursor(
        &mut self,
        frame: &TerminalFrame,
        origin: (f32, f32),
        background: u32,
        foreground: u32,
        focused: bool,
    ) {
        const THICKNESS: f32 = 2.0;
        let cursor = frame.cursor;
        let color = match cursor.color {
            0 => self.chrome.cursor,
            color => color >> 8,
        };
        let cell = frame
            .cells
            .get(usize::from(cursor.row) * usize::from(frame.cols) + usize::from(cursor.col));
        let columns = cell.map_or(1, |cell| cell.columns.max(1));
        let x = origin.0 + f32::from(cursor.col) * self.metrics.cell_width;
        let y = origin.1 + f32::from(cursor.row) * self.metrics.line_height;
        let width = self.metrics.cell_width * f32::from(columns);
        let height = self.metrics.line_height;
        match cursor.style {
            _ if !focused => self.frame_of(x, y, width, height, 1.0, color),
            CursorVisualStyle::BlockHollow => self.frame_of(x, y, width, height, 1.0, color),
            CursorVisualStyle::Bar => self.solid(x, y, THICKNESS, height, color),
            CursorVisualStyle::Underline => {
                self.solid(x, y + height - THICKNESS, width, THICKNESS, color)
            }
            CursorVisualStyle::Block => {
                self.solid(x, y, width, height, color);
                let Some(cell) = cell.filter(|cell| cell.attrs & ATTR_HIDDEN == 0) else {
                    return;
                };
                let cluster = frame.cell_text(cell);
                if is_image_placeholder(cluster) {
                    return;
                }
                let style = RunStyle {
                    color: background,
                    underline: "none",
                    strike: false,
                    ..self.style_of(cell, background, foreground, false, false)
                };
                let cell_of = vec![0; cluster.encode_utf16().count()];
                let at = (cursor.row, cursor.col);
                self.flush(cluster, &cell_of, at, u16::from(columns), style, origin);
            }
        }
    }

    fn frame_of(&mut self, x: f32, y: f32, width: f32, height: f32, thickness: f32, color: u32) {
        self.solid(x, y, width, thickness, color);
        self.solid(x, y + height - thickness, width, thickness, color);
        self.solid(x, y, thickness, height, color);
        self.solid(x + width - thickness, y, thickness, height, color);
    }

    fn text(
        &mut self,
        frame: &TerminalFrame,
        origin: (f32, f32),
        (background, foreground): (u32, u32),
        selection: Option<Selection>,
        search: &[SearchHighlight],
        dim: bool,
    ) {
        let mut found: Vec<Option<(u32, f32)>> = Vec::new();
        if !search.is_empty() {
            found.resize(frame.cells.len(), None);
            for highlight in search {
                let row = usize::from(highlight.row) * usize::from(frame.cols);
                let cells =
                    row + usize::from(highlight.start_col)..row + usize::from(highlight.end_col);
                if let Some(cells) = found.get_mut(cells) {
                    cells.fill(Some(highlight.fill()));
                }
            }
        }
        let mut run = String::new();
        let mut cell_of: Vec<u16> = Vec::new();
        let mut columns = 0u16;
        let mut at = (0u16, 0u16);
        let mut style = RunStyle {
            face: REGULAR,
            color: foreground,
            strike: false,
            underline: "none",
            underline_color: foreground,
        };

        for (index, cell) in frame.cells.iter().enumerate() {
            if cell.columns == 0 {
                continue;
            }
            let (row, col) = frame.position(index);
            let selected = is_selected(row, col, cell.columns.max(1), selection, frame.cols);
            let mut cell_style = self.style_of(cell, background, foreground, selected, dim);
            if let Some(&Some(fill)) = found.get(index) {
                let behind = if selected {
                    self.chrome.selection_background
                } else {
                    resolve_colors(cell, background, foreground).1
                };
                let shown = readable_on_highlight(cell_style.color, behind, fill);
                if cell_style.underline_color == cell_style.color {
                    cell_style.underline_color = shown;
                }
                cell_style.color = shown;
            }
            let contiguous =
                !run.is_empty() && row == at.0 && col == at.1 + columns && cell_style == style;
            if !contiguous {
                self.flush(&run, &cell_of, at, columns, style, origin);
                run.clear();
                cell_of.clear();
                columns = 0;
                at = (row, col);
                style = cell_style;
            }
            let cluster = frame.cell_text(cell);
            if is_image_placeholder(cluster) {
                self.flush(&run, &cell_of, at, columns, style, origin);
                run.clear();
                cell_of.clear();
                columns = 0;
                at = (row, col.saturating_add(u16::from(cell.columns)));
                continue;
            } else if cell.attrs & ATTR_HIDDEN != 0 || cluster.is_empty() {
                run.push(' ');
                cell_of.push(columns);
            } else {
                run.push_str(cluster);
                cell_of.extend(std::iter::repeat_n(columns, cluster.encode_utf16().count()));
            }
            columns += u16::from(cell.columns);
        }
        self.flush(&run, &cell_of, at, columns, style, origin);
    }

    fn style_of(
        &self,
        cell: &FrameCell,
        background: u32,
        foreground: u32,
        selected: bool,
        dim: bool,
    ) -> RunStyle {
        let (mut color, cell_background) = resolve_colors(cell, background, foreground);
        if cell.attrs & ATTR_DIM != 0 {
            color = blend_rgb(color, cell_background, self.chrome.dim_percent);
        }
        if dim {
            color = blend_rgb(color, background, self.chrome.dim_percent);
        }
        if selected {
            color = self.chrome.selection_foreground;
        }
        RunStyle {
            face: match (cell.attrs & ATTR_BOLD != 0, cell.attrs & ATTR_ITALIC != 0) {
                (true, true) => BOLD_ITALIC,
                (true, false) => BOLD,
                (false, true) => ITALIC,
                (false, false) => REGULAR,
            },
            color,
            strike: cell.attrs & ATTR_STRIKE != 0,
            underline: underline_name(cell.underline),
            underline_color: if cell.underline_color & 0xff == 0 {
                color
            } else {
                cell.underline_color >> 8
            },
        }
    }

    fn flush(
        &mut self,
        run: &str,
        cell_of: &[u16],
        at: (u16, u16),
        columns: u16,
        style: RunStyle,
        origin: (f32, f32),
    ) {
        if run.is_empty() {
            return;
        }
        let x = origin.0 + f32::from(at.1) * self.metrics.cell_width;
        let y = origin.1 + f32::from(at.0) * self.metrics.line_height;
        let width = f32::from(columns) * self.metrics.cell_width;

        if let Some(scalar) = sprites::sole_sprite(run) {
            self.sprite(scalar, columns.clamp(1, 8) as u8, x, y, style.color);
        } else if !run.trim().is_empty() {
            let glyphs = self.fonts.shape(run, cell_of, columns, style.face).to_vec();
            for glyph in glyphs {
                let key = u32::from(glyph.index);
                let sprite = match self.atlas.sprite(key, glyph.slot) {
                    Some(sprite) => sprite,
                    None => {
                        let raster = self.fonts.rasterize(glyph.index, glyph.slot);
                        self.atlas.insert_sprite(key, glyph.slot, raster.as_ref())
                    }
                };
                let Some(sprite) = sprite else { continue };
                self.quads.push(Quad {
                    rect: [
                        (x + f32::from(glyph.cell) * self.metrics.cell_width + sprite.left).round(),
                        (y + self.metrics.baseline + sprite.top).round(),
                        sprite.width,
                        sprite.height,
                    ],
                    color: srgb_to_linear(style.color),
                    uv: sprite.uv,
                    // 2.0 = sRGB-premultiplied color glyph in Bgra8Unorm atlas; 0.0 = coverage glyph.
                    params: [if sprite.colored { 2.0 } else { 0.0 }, 0.0, 0.0, 0.0],
                });
            }
        }

        if style.underline != "none" {
            let thickness = self.metrics.underline_thickness;
            let top = y + self.metrics.baseline + self.metrics.underline_offset;
            self.solid(x, top, width, thickness, style.underline_color);
            if style.underline == "double" {
                self.solid(
                    x,
                    top + thickness * 2.0,
                    width,
                    thickness,
                    style.underline_color,
                );
            }
        }
        if style.strike {
            self.solid(
                x,
                y + self.metrics.baseline + self.metrics.strike_offset,
                width,
                self.metrics.underline_thickness,
                style.color,
            );
        }
    }

    fn sprite(&mut self, scalar: u32, columns: u8, x: f32, y: f32, color: u32) {
        let key = sprite_atlas_key(scalar, columns);
        let sprite = match self.atlas.sprite(key, SPRITE_STYLE) {
            Some(sprite) => sprite,
            None => {
                let drawn = sprites::draw(
                    scalar,
                    columns,
                    self.metrics.cell_width,
                    self.metrics.line_height,
                    self.metrics.baseline,
                );
                self.atlas.insert_sprite(key, SPRITE_STYLE, drawn.as_ref())
            }
        };
        let Some(sprite) = sprite else { return };
        self.quads.push(Quad {
            rect: [
                (x + sprite.left).round(),
                (y + self.metrics.baseline + sprite.top).round(),
                sprite.width,
                sprite.height,
            ],
            color: srgb_to_linear(color),
            uv: sprite.uv,
            params: [0.0; 4],
        });
    }

    fn scrollbar(
        &mut self,
        scrollbar: TerminalScrollbar,
        rect: Rect,
        background: u32,
        foreground: u32,
    ) {
        let margin = self.chrome.scrollbar_margin;
        let track_top = (rect.top + margin) as f32;
        let track = ((rect.bottom - margin) - (rect.top + margin)) as f32;
        if track <= 0.0 || scrollbar.total == 0 || scrollbar.len >= scrollbar.total {
            return;
        }
        let visible = scrollbar.len.min(scrollbar.total) as f32;
        let thumb = (track * visible / scrollbar.total as f32).clamp(
            (self.chrome.scrollbar_min_thumb as f32).min(track),
            (self.chrome.scrollbar_max_thumb as f32).min(track),
        );
        let max_offset = (scrollbar.total - scrollbar.len) as f32;
        let progress = (scrollbar.offset as f32 / max_offset).clamp(0.0, 1.0);
        self.solid(
            (rect.right - margin - self.chrome.scrollbar_width) as f32,
            track_top + (track - thumb) * progress,
            self.chrome.scrollbar_width as f32,
            thumb,
            blend_rgb(foreground, background, 38),
        );
    }

    /// Underlines the link under the pointer, over the text of [`Self::pane`].
    pub fn link(&mut self, spans: &[LinkUnderline], rect: Rect, color: u32) {
        for span in spans {
            let left = (rect.left + self.chrome.padding) as f32;
            let top = (rect.top + self.chrome.padding) as f32
                + f32::from(span.row) * self.metrics.line_height;
            self.solid(
                left + f32::from(span.start_col) * self.metrics.cell_width,
                top + self.metrics.baseline + self.metrics.underline_offset,
                f32::from(span.end_col.saturating_sub(span.start_col)) * self.metrics.cell_width,
                self.metrics.underline_thickness,
                color,
            );
        }
    }

    /// A rectangle drawn as its four edges (e.g. pane drop target).
    pub fn outline(&mut self, rect: Rect, thickness: f32, color: u32) {
        let (x, y) = (rect.left as f32, rect.top as f32);
        let (width, height) = (
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
        );
        self.frame_of(x, y, width, height, thickness, color);
    }

    pub fn solid(&mut self, x: f32, y: f32, width: f32, height: f32, color: u32) {
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        self.quads.push(solid_quad(
            x,
            y,
            width,
            height,
            color,
            self.atlas.solid_uv(),
        ));
    }

    pub fn solid_alpha(&mut self, x: f32, y: f32, width: f32, height: f32, color: u32, alpha: f32) {
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let mut quad = solid_quad(x, y, width, height, color, self.atlas.solid_uv());
        for channel in &mut quad.color[..3] {
            *channel *= alpha;
        }
        quad.color[3] = alpha;
        self.quads.push(quad);
    }
}

pub fn solid_quad(x: f32, y: f32, width: f32, height: f32, color: u32, uv: [f32; 4]) -> Quad {
    Quad {
        rect: [
            x.round(),
            y.round(),
            width.round().max(1.0),
            height.round().max(1.0),
        ],
        color: srgb_to_linear(color),
        uv,
        params: [0.0; 4],
    }
}

/// Computes clipped Kitty image draws (both direct placements and `U+10EEEE` Unicode placeholders).
pub fn image_draws(
    frame: &TerminalFrame,
    images: &TerminalImageSnapshot,
    view: PaneView,
    rect: Rect,
    padding: i32,
    cell: (f32, f32),
) -> Vec<ImageDraw> {
    let (cell_width, line_height) = cell;
    let origin_x = (rect.left + padding) as f32;
    let origin_y = (rect.top + padding) as f32;
    let clip = [
        origin_x,
        origin_y,
        (rect.right - padding) as f32,
        (rect.bottom - padding) as f32,
    ];
    let viewport_top = frame.first_line
        + view
            .scrollbar
            .map_or(0, |scrollbar| scrollbar.offset as i64);
    let mut draws = Vec::new();

    for placement in images.placements.iter().filter(|placement| {
        !placement.virtual_placement && placement.alternate_screen == frame.alternate_screen
    }) {
        let destination = [
            origin_x + f32::from(placement.col) * cell_width + f32::from(placement.x_offset),
            origin_y
                + (placement.line - viewport_top) as f32 * line_height
                + f32::from(placement.y_offset),
            f32::from(placement.columns) * cell_width,
            f32::from(placement.rows) * line_height,
        ];
        let source = [
            placement.source_x as f32,
            placement.source_y as f32,
            placement.source_width as f32,
            placement.source_height as f32,
        ];
        if let Some((destination, source)) = clip_image(destination, source, clip) {
            draws.push(ImageDraw {
                image_id: placement.image_id,
                placement_id: placement.placement_id,
                z_index: placement.z_index,
                destination,
                source,
            });
        }
    }

    for row in 0..frame.rows {
        let mut previous: Option<UnicodePlaceholder> = None;
        for col in 0..frame.cols {
            let Some(cell) = frame
                .cells
                .get(usize::from(row) * usize::from(frame.cols) + usize::from(col))
            else {
                previous = None;
                continue;
            };
            let cluster = frame.cell_text(cell);
            if !is_image_placeholder(cluster) {
                previous = None;
                continue;
            }
            let Some(decoded) =
                decode_unicode_placeholder(cluster, cell.fg, cell.underline_color, previous)
            else {
                continue;
            };
            previous = Some(decoded);
            let Some(prototype) = images.placements.iter().find(|placement| {
                placement.virtual_placement
                    && placement.image_id == decoded.image_id
                    && (decoded.placement_id == 0 || placement.placement_id == decoded.placement_id)
            }) else {
                continue;
            };
            if decoded.image_row >= usize::from(prototype.rows)
                || decoded.image_col >= usize::from(prototype.columns)
            {
                continue;
            }
            let source_width = prototype.source_width as f32 / f32::from(prototype.columns);
            let source_height = prototype.source_height as f32 / f32::from(prototype.rows);
            let destination = [
                origin_x + f32::from(col) * cell_width,
                origin_y + f32::from(row) * line_height,
                cell_width,
                line_height,
            ];
            let source = [
                prototype.source_x as f32 + decoded.image_col as f32 * source_width,
                prototype.source_y as f32 + decoded.image_row as f32 * source_height,
                source_width,
                source_height,
            ];
            if let Some((destination, source)) = clip_image(destination, source, clip) {
                draws.push(ImageDraw {
                    image_id: decoded.image_id,
                    placement_id: decoded.placement_id,
                    z_index: prototype.z_index,
                    destination,
                    source,
                });
            }
        }
    }

    draws.sort_by_key(|draw| (draw.z_index, draw.image_id, draw.placement_id));
    draws
}

/// Topmost Kitty image under a client point, sharing the exact clipped draw list as rendering.
pub fn image_id_at(
    frame: &TerminalFrame,
    images: &TerminalImageSnapshot,
    view: PaneView,
    rect: Rect,
    padding: i32,
    cell: (f32, f32),
    point: (i32, i32),
) -> Option<u32> {
    image_draws(
        frame,
        images,
        view,
        rect,
        padding,
        (cell.0.max(1.0), cell.1.max(1.0)),
    )
    .into_iter()
    .rev()
    .find(|draw| {
        let [left, top, width, height] = draw.destination;
        (point.0 as f32) >= left
            && (point.0 as f32) < left + width
            && (point.1 as f32) >= top
            && (point.1 as f32) < top + height
    })
    .map(|draw| draw.image_id)
}

pub fn clip_image(
    mut destination: [f32; 4],
    mut source: [f32; 4],
    clip: [f32; 4],
) -> Option<([f32; 4], [f32; 4])> {
    if destination[2] <= 0.0 || destination[3] <= 0.0 || source[2] <= 0.0 || source[3] <= 0.0 {
        return None;
    }
    let scale_x = source[2] / destination[2];
    let scale_y = source[3] / destination[3];
    let left = (clip[0] - destination[0]).max(0.0).min(destination[2]);
    let top = (clip[1] - destination[1]).max(0.0).min(destination[3]);
    let right = (destination[0] + destination[2] - clip[2])
        .max(0.0)
        .min(destination[2] - left);
    let bottom = (destination[1] + destination[3] - clip[3])
        .max(0.0)
        .min(destination[3] - top);
    destination[0] += left;
    destination[1] += top;
    destination[2] -= left + right;
    destination[3] -= top + bottom;
    source[0] += left * scale_x;
    source[1] += top * scale_y;
    source[2] -= (left + right) * scale_x;
    source[3] -= (top + bottom) * scale_y;
    (destination[2] > 0.0 && destination[3] > 0.0).then_some((destination, source))
}

/// Decodes a PNG image into premultiplied linear-light sRGB-encoded BGRA8 texels
/// suitable for upload to a `Bgra8UnormSrgb` texture.
pub fn decode_png_premultiplied_bgra_srgb(png: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    use image::ImageReader;
    use std::io::Cursor;

    let decoded = ImageReader::new(Cursor::new(png))
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .decode()
        .map_err(|error| error.to_string())?
        .to_rgba8();
    let (width, height) = decoded.dimensions();
    let mut bgra = decoded.into_raw();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        let alpha = f32::from(pixel[3]) / 255.0;
        for channel in &mut pixel[..3] {
            let encoded = f32::from(*channel) / 255.0;
            let linear = if encoded <= 0.04045 {
                encoded / 12.92
            } else {
                ((encoded + 0.055) / 1.055).powf(2.4)
            } * alpha;
            let reencoded = if linear <= 0.0031308 {
                linear * 12.92
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            *channel = (reencoded * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok((width, height, bgra))
}

pub fn blend_rgb(color: u32, towards: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        let from = (color >> shift) & 0xff;
        let to = (towards >> shift) & 0xff;
        ((from * percent + to * (100 - percent)) / 100) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// sRGB 0xRRGGBB to linear RGBA `[r, g, b, 1.0]` for an `_SRGB` render target.
pub fn srgb_to_linear(color: u32) -> [f32; 4] {
    let channel = |shift: u32| {
        let value = ((color >> shift) & 0xff) as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    [channel(16), channel(8), channel(0), 1.0]
}

/// sRGB 0xRRGGBB to premultiplied linear RGBA with `alpha`.
pub fn srgb_to_linear_alpha(color: u32, alpha: f32) -> [f32; 4] {
    let mut value = srgb_to_linear(color);
    for channel in &mut value[..3] {
        *channel *= alpha;
    }
    value[3] = alpha;
    value
}

fn is_image_placeholder(cluster: &str) -> bool {
    cluster.starts_with('\u{10EEEE}')
}

fn is_selected(row: u16, col: u16, span: u8, selection: Option<Selection>, cols: u16) -> bool {
    selection
        .and_then(|selection| selection.columns(row, cols))
        .is_some_and(|(first, last)| col < last && col.saturating_add(u16::from(span)) > first)
}

/// `text`, or the color nearest to it that can be read where a highlight covers `behind`.
fn readable_on_highlight(text: u32, behind: u32, (color, alpha): (u32, f32)) -> u32 {
    const MINIMUM: f32 = 4.5;
    let split = |color: u32| [16, 8, 0].map(|shift| (color >> shift) as u8);
    let behind = contrast::covered(split(behind), split(color), alpha);
    let [r, g, b] = contrast::readable(split(text), behind, MINIMUM);
    u32::from_be_bytes([0, r, g, b])
}

fn resolve_colors(cell: &FrameCell, background: u32, foreground: u32) -> (u32, u32) {
    let fg = if cell.fg & 0xff == 0 {
        foreground
    } else {
        cell.fg >> 8
    };
    let bg = if cell.bg & 0xff == 0 {
        background
    } else {
        cell.bg >> 8
    };
    if cell.attrs & ATTR_INVERSE != 0 {
        (bg, fg)
    } else {
        (fg, bg)
    }
}

fn underline_name(index: u8) -> &'static str {
    match index {
        1 => "single",
        2 => "double",
        3 => "curly",
        4 => "dotted",
        5 => "dashed",
        _ => "none",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TerminalImagePlacement;

    #[test]
    fn a_search_hit_keeps_its_color_where_it_can_be_read() {
        let hit = |active| {
            let highlight = SearchHighlight {
                row: 0,
                start_col: 0,
                end_col: 1,
                active,
            };
            highlight.fill()
        };
        // Solarized's gray on the highlight of the current hit, between dark and light.
        assert_ne!(
            readable_on_highlight(0x839496, 0x002b36, hit(true)),
            0x839496
        );
        assert_eq!(
            readable_on_highlight(0xffffff, 0x000000, hit(false)),
            0xffffff
        );
        assert_eq!(
            readable_on_highlight(0x000000, 0xffffff, hit(true)),
            0x000000
        );
    }

    #[test]
    fn image_clipping_crops_destination_and_source_together() {
        let clipped = clip_image(
            [5.0, 10.0, 100.0, 50.0],
            [20.0, 30.0, 200.0, 100.0],
            [25.0, 20.0, 85.0, 50.0],
        )
        .unwrap();
        assert_eq!(clipped.0, [25.0, 20.0, 60.0, 30.0]);
        assert_eq!(clipped.1, [60.0, 50.0, 120.0, 60.0]);
    }

    #[test]
    fn image_clipping_rejects_fully_hidden_or_empty_rectangles() {
        assert!(clip_image([0.0, 0.0, 10.0, 10.0], [0.0, 0.0, 10.0, 10.0], [20.0; 4]).is_none());
        assert!(clip_image([0.0; 4], [0.0, 0.0, 10.0, 10.0], [0.0, 0.0, 10.0, 10.0]).is_none());
    }

    #[test]
    fn image_hit_test_follows_topmost_clipped_draw() {
        let images = TerminalImageSnapshot {
            placements: vec![
                TerminalImagePlacement {
                    image_id: 1,
                    placement_id: 1,
                    line: 0,
                    col: 0,
                    columns: 4,
                    rows: 2,
                    x_offset: 0,
                    y_offset: 0,
                    source_x: 0,
                    source_y: 0,
                    source_width: 40,
                    source_height: 20,
                    z_index: 0,
                    alternate_screen: false,
                    virtual_placement: false,
                },
                TerminalImagePlacement {
                    image_id: 2,
                    placement_id: 2,
                    line: 0,
                    col: 1,
                    columns: 2,
                    rows: 2,
                    x_offset: 0,
                    y_offset: 0,
                    source_x: 0,
                    source_y: 0,
                    source_width: 20,
                    source_height: 20,
                    z_index: 1,
                    alternate_screen: false,
                    virtual_placement: false,
                },
            ],
            ..Default::default()
        };
        let rect = Rect {
            left: 100,
            top: 50,
            right: 300,
            bottom: 200,
        };
        let frame = TerminalFrame::default();
        let view = PaneView::default();

        assert_eq!(
            image_id_at(&frame, &images, view, rect, 8, (10.0, 20.0), (119, 59)),
            Some(2)
        );
        assert_eq!(
            image_id_at(&frame, &images, view, rect, 8, (10.0, 20.0), (109, 59)),
            Some(1)
        );
        assert_eq!(
            image_id_at(&frame, &images, view, rect, 8, (10.0, 20.0), (149, 59)),
            None
        );
    }
}
