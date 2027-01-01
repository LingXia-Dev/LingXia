//! Compact TabBar overflow geometry and painting.

use super::*;

const OVERFLOW_COLUMNS: usize = 5;
fn overflow_panel_radius() -> i32 {
    crate::dpi::px(16)
}
fn overflow_panel_padding() -> i32 {
    crate::dpi::px(8)
}
fn overflow_horizontal_inset() -> i32 {
    crate::dpi::px(12)
}
fn overflow_bottom_gap() -> i32 {
    crate::dpi::px(8)
}
fn overflow_cell_height() -> i32 {
    crate::dpi::px(64)
}
fn overflow_icon_size() -> i32 {
    crate::dpi::px(24)
}
fn overflow_icon_container() -> i32 {
    crate::dpi::px(32)
}
fn overflow_icon_text_gap() -> i32 {
    crate::dpi::px(4)
}
fn overflow_indicator_size() -> i32 {
    crate::dpi::px(32)
}
const OVERFLOW_INDICATOR_MIX_PERCENT: u32 = 20;
/// Matches iOS/macOS overflow labels (`UIFont.systemFont(ofSize: 10, weight: .medium)`).
const OVERFLOW_LABEL_POINT_SIZE: i32 = 10;
const OVERFLOW_LABEL_WEIGHT: i32 = 500;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabbarOverflowCell {
    pub(crate) index: usize,
    pub(crate) rect: RECT,
    pub(crate) icon: RECT,
    pub(crate) label: RECT,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabbarOverflowLayout {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) sheet: RECT,
    /// Top of the compact strip. The overlay is transparent here so the tab
    /// bar stays visible and clickable, matching iOS/macOS.
    pub(crate) strip_top: i32,
    pub(crate) cells: Vec<TabbarOverflowCell>,
    /// How far the cells are scrolled up, and how far they can be.
    scroll: i32,
    scroll_range: i32,
    pub(crate) tabbar: WindowsShellTabBarLayout,
}

impl TabbarOverflowLayout {
    /// Takes `fresh`, laid out from the bar as it is now, and answers whether it paints
    /// differently; `None` when it lists other items or lies elsewhere.
    pub(crate) fn refresh(&mut self, mut fresh: Self) -> Option<bool> {
        fresh.scroll_by(self.scroll - fresh.scroll);
        let (old, new) = (&self.tabbar, &fresh.tabbar);
        let same_capsule = match (old.capsule, new.capsule) {
            (Some(old), Some(new)) => old.same_shape(&new),
            (old, new) => old.is_none() && new.is_none(),
        };
        let same = same_capsule
            && old.group_id == new.group_id
            && old.items == new.items
            && old.selected_index == new.selected_index
            && (self.width, self.height) == (fresh.width, fresh.height)
            && (self.sheet, self.strip_top) == (fresh.sheet, fresh.strip_top)
            && self.cells == fresh.cells;
        if !same {
            return None;
        }
        let changed = old != new;
        *self = fresh;
        Some(changed)
    }

    /// Scrolls the cells up by `delta`; whether they moved.
    fn scroll_by(&mut self, delta: i32) -> bool {
        let scroll = (self.scroll + delta).clamp(0, self.scroll_range);
        let moved = scroll - self.scroll;
        self.scroll = scroll;
        for cell in &mut self.cells {
            for rect in [&mut cell.rect, &mut cell.icon, &mut cell.label] {
                rect.top -= moved;
                rect.bottom -= moved;
            }
        }
        moved != 0
    }

    /// A turn of the wheel, whose notch is 120 and moves one row.
    pub(crate) fn wheel(&mut self, delta: i16) -> bool {
        let row = self.cells.first().map_or(0, |cell| rect_height(&cell.rect));
        self.scroll_by(-i32::from(delta) * row / 120)
    }

    pub(crate) fn panel_radius(&self) -> i32 {
        if self.tabbar.capsule.is_some() {
            crate::dpi::px(24)
        } else {
            overflow_panel_radius()
        }
    }

    /// Opacity of the scrim round the panel. A phone's list has none; the least opacity a layered
    /// window takes a press at still lets one dismiss it.
    pub(crate) fn dim(&self) -> f32 {
        if self.tabbar.capsule.is_some() {
            1.0
        } else {
            0x59 as f32
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TabbarOverflowHit {
    Item(usize),
    Sheet,
    Dismiss,
}

/// Places the folded items in a five-column grid immediately above the compact
/// strip. The full layout keeps the overlay inside the simulated screen; the
/// window host supplies the screen-sized layered surface and rounded clip.
pub(crate) fn tabbar_overflow_layout(
    width: i32,
    height: i32,
    strip_top: i32,
    tabbar: WindowsShellTabBarLayout,
) -> Option<TabbarOverflowLayout> {
    let start = tabbar.bottom_overflow_start()?;
    let folded = tabbar.items.len().saturating_sub(start);
    if folded == 0 || width <= 0 || height <= 0 {
        return None;
    }

    let rows = folded.div_ceil(OVERFLOW_COLUMNS) as i32;
    let panel_height = overflow_panel_padding() * 2 + rows * overflow_cell_height();
    let strip_top = strip_top.clamp(0, height);
    let bottom = (strip_top - overflow_bottom_gap()).clamp(0, height);
    let inset = overflow_horizontal_inset().min(width / 2);
    let sheet = normalize_rect(RECT {
        left: inset,
        top: (bottom - panel_height).max(0),
        right: width - inset,
        bottom,
    });
    let inner_left = sheet.left + overflow_panel_padding();
    let inner_right = sheet.right - overflow_panel_padding();
    let inner_width = (inner_right - inner_left).max(0);
    let column_width = inner_width / OVERFLOW_COLUMNS as i32;
    let mut cells = Vec::with_capacity(folded);
    for (offset, index) in (start..tabbar.items.len()).enumerate() {
        let row = offset / OVERFLOW_COLUMNS;
        let column = offset % OVERFLOW_COLUMNS;
        let left = inner_left + column as i32 * column_width;
        let right = if column + 1 == OVERFLOW_COLUMNS {
            inner_right
        } else {
            inner_left + (column as i32 + 1) * column_width
        };
        let rect = normalize_rect(RECT {
            left,
            top: sheet.top + overflow_panel_padding() + row as i32 * overflow_cell_height(),
            right,
            bottom: sheet.top
                + overflow_panel_padding()
                + (row as i32 + 1) * overflow_cell_height(),
        });
        let center_x = (rect.left + rect.right) / 2;
        // iOS: 32pt well + 24pt icon, so the 32pt selection plate sits fully
        // inside the cell instead of being clipped at the card's top edge.
        let icon_box_top = rect.top + overflow_panel_padding();
        let icon_inset = (overflow_icon_container() - overflow_icon_size()) / 2;
        let icon = normalize_rect(RECT {
            left: center_x - overflow_icon_size() / 2,
            top: icon_box_top + icon_inset,
            right: center_x + overflow_icon_size() / 2,
            bottom: icon_box_top + icon_inset + overflow_icon_size(),
        });
        let label = normalize_rect(RECT {
            left: rect.left + 4,
            top: icon.bottom + overflow_icon_text_gap(),
            right: rect.right - 4,
            bottom: rect.bottom - 2,
        });
        cells.push(TabbarOverflowCell {
            index,
            rect,
            icon,
            label,
        });
    }

    Some(TabbarOverflowLayout {
        width,
        height,
        sheet,
        strip_top,
        cells,
        scroll: 0,
        scroll_range: 0,
        tabbar,
    })
}

/// Lists the folded items over the "more" cell of a capsule in `strip`, as a phone does: as tall
/// as the room above the bar, scrolled to the selected one.
pub(crate) fn tab_capsule_overflow_layout(
    width: i32,
    height: i32,
    strip: RECT,
    tabbar: WindowsShellTabBarLayout,
) -> Option<TabbarOverflowLayout> {
    let capsule = tabbar.capsule?;
    let start = tabbar.bottom_overflow_start()?;
    let bar = capsule.rect(strip);
    let pixels = |points: i32| capsule.pixels(f64::from(points));
    let folded = tabbar.items.len().saturating_sub(start) as i32;
    let more = capsule.cell_rect(bar, start);
    let sheet_width = rect_width(&bar).min(pixels(240));
    let left =
        ((more.left + more.right - sheet_width) / 2).clamp(bar.left, bar.right - sheet_width);
    let bottom = bar.top - pixels(8);
    let content = pixels(8 + folded * 48);
    let sheet = RECT {
        left,
        top: (bottom - content).max(pixels(8)),
        right: left + sheet_width,
        bottom,
    };
    let cells = (start..tabbar.items.len())
        .enumerate()
        .map(|(row, index)| {
            let row = row as i32 * 48;
            let rect = RECT {
                left: sheet.left + pixels(4),
                top: sheet.top + pixels(4 + row),
                right: sheet.right - pixels(4),
                bottom: sheet.top + pixels(52 + row),
            };
            let side = pixels(24);
            let icon = RECT {
                left: rect.left + pixels(16),
                top: (rect.top + rect.bottom - side) / 2,
                right: rect.left + pixels(16) + side,
                bottom: (rect.top + rect.bottom + side) / 2,
            };
            let label = RECT {
                left: icon.right + pixels(12),
                right: rect.right - pixels(16),
                ..rect
            };
            let placed = |at: RECT| {
                if !capsule.right_to_left {
                    return at;
                }
                RECT {
                    left: rect.left + rect.right - at.right,
                    right: rect.left + rect.right - at.left,
                    ..at
                }
            };
            TabbarOverflowCell {
                index,
                rect,
                icon: placed(icon),
                label: placed(label),
            }
        })
        .collect();
    let mut list = TabbarOverflowLayout {
        width,
        height,
        sheet,
        strip_top: bar.top,
        cells,
        scroll: 0,
        scroll_range: content - rect_height(&sheet),
        tabbar,
    };
    let selected = list
        .cells
        .iter()
        .find(|cell| list.tabbar.items[cell.index].index as i32 == list.tabbar.selected_index)
        .map(|cell| cell.rect.bottom + pixels(4) - sheet.bottom);
    if let Some(below) = selected {
        list.scroll_by(below);
    }
    Some(list)
}

pub(crate) fn tabbar_overflow_hit(
    layout: &TabbarOverflowLayout,
    point: (i32, i32),
) -> TabbarOverflowHit {
    if !rect_contains(&layout.sheet, point) {
        return TabbarOverflowHit::Dismiss;
    }
    if let Some(cell) = layout
        .cells
        .iter()
        .find(|cell| rect_contains(&cell.rect, point))
    {
        return TabbarOverflowHit::Item(cell.index);
    }
    TabbarOverflowHit::Sheet
}

/// Paints the sliding panel and icons. Labels are returned as runs so the host
/// can composite them after geometric alpha — GDI text on this layered DIB
/// leaves gray fringes because the alpha pass cannot recover coverage from RGB.
pub(crate) fn paint_tabbar_overflow(
    hdc: HDC,
    layout: &TabbarOverflowLayout,
    panel_offset: i32,
) -> Vec<LayeredTextRun> {
    fill_rect(
        hdc,
        RECT {
            left: 0,
            top: 0,
            right: layout.width,
            bottom: layout.height,
        },
        0x000000,
    );

    let translate = |rect: RECT| RECT {
        left: rect.left,
        top: rect.top + panel_offset,
        right: rect.right,
        bottom: rect.bottom + panel_offset,
    };
    let sheet = translate(layout.sheet);
    let palette = shell_palette();
    let capsule = layout.tabbar.capsule;
    let surface = if layout.tabbar.background_transparent && capsule.is_none() {
        page_background(&layout.tabbar.group_id).unwrap_or(palette.panel_background)
    } else {
        layout.tabbar.background_color
    };
    fill_round_rect_aa_corners(hdc, sheet, [layout.panel_radius(); 4], surface);
    let unclipped = unsafe {
        let saved = SaveDC(hdc);
        let _ = IntersectClipRect(hdc, sheet.left, sheet.top, sheet.right, layout.sheet.bottom);
        saved
    };

    let font_height = logical_font_height(OVERFLOW_LABEL_POINT_SIZE);
    let mut text_runs = Vec::with_capacity(layout.cells.len());
    for cell in &layout.cells {
        let Some(item) = layout.tabbar.items.get(cell.index) else {
            continue;
        };
        let icon = translate(cell.icon);
        let selected = layout.tabbar.selected_index == item.index as i32;
        let color = if selected {
            layout.tabbar.selected_color
        } else {
            layout.tabbar.color
        };
        if let Some(capsule) = capsule.filter(|_| selected) {
            let row = translate(cell.rect);
            let inset = crate::dpi::px(4);
            let pill = RECT {
                top: row.top + inset,
                bottom: row.bottom - inset,
                ..row
            };
            fill_round_rect_aa(
                hdc,
                pill,
                rect_height(&pill) / 2,
                capsule.pill_on(surface, layout.tabbar.color),
            );
        } else if selected {
            let center_x = (icon.left + icon.right) / 2;
            let center_y = (icon.top + icon.bottom) / 2;
            fill_round_rect_aa(
                hdc,
                RECT {
                    left: center_x - overflow_indicator_size() / 2,
                    top: center_y - overflow_indicator_size() / 2,
                    right: center_x + overflow_indicator_size() / 2,
                    bottom: center_y + overflow_indicator_size() / 2,
                },
                overflow_indicator_size() / 2,
                blend_rgb(
                    layout.tabbar.selected_color,
                    surface,
                    OVERFLOW_INDICATOR_MIX_PERCENT,
                ),
            );
        }
        let drew_icon = !item.icon_path.trim().is_empty()
            && draw_tinted_icon(hdc, &item.icon_path, icon, color);
        if !drew_icon && capsule.is_none() {
            fill_round_rect_aa(hdc, icon, overflow_icon_size() / 2, color);
        }
        let badge = item.badge.as_deref().filter(|badge| !badge.is_empty());
        if let Some(capsule) = capsule {
            let row = PhoneRow {
                label: translate(cell.label),
                icon: drew_icon.then_some(icon),
                selected,
                color,
            };
            text_runs.push(row.paint(hdc, capsule, item, badge));
            continue;
        }
        if let Some(badge) = badge {
            draw_icon_badge(hdc, icon, badge);
        } else if item.has_red_dot {
            draw_icon_red_dot(hdc, icon);
        }

        let label = if item.text.trim().is_empty() {
            item.page_path.as_str()
        } else {
            item.text.as_str()
        };
        if !label.is_empty() {
            text_runs.push(LayeredTextRun {
                rect: translate(cell.label),
                color,
                text: label.to_string(),
                font_height,
                font_weight: OVERFLOW_LABEL_WEIGHT,
                centered: true,
            });
        }
    }
    unsafe {
        let _ = RestoreDC(hdc, unclipped);
    }
    text_runs
}

/// What follows the icon in a row of a phone's list: the label, then its badge or dot.
struct PhoneRow {
    /// The label's place beside an icon.
    label: RECT,
    icon: Option<RECT>,
    selected: bool,
    color: u32,
}

impl PhoneRow {
    fn paint(
        &self,
        hdc: HDC,
        capsule: WindowsShellTabCapsule,
        item: &WindowsShellTabBarItemLayout,
        badge: Option<&str>,
    ) -> LayeredTextRun {
        let text = if item.text.is_empty() {
            monogram(item)
        } else {
            item.text.clone()
        };
        let font_height = capsule.label_font_height(15.0);
        let font_weight = label_weight(self.selected);
        let gap = capsule.pixels(12.0);
        let without_icon = if self.icon.is_some() {
            0
        } else {
            capsule.pixels(24.0) + gap
        };
        let marked = badge.is_some() || item.has_red_dot;
        let (mark_width, mark_height) = mark_size(badge);
        let room = rect_width(&self.label) + without_icon;
        // A pixel more: a width cut to the text's own can still drop its end.
        let width = (label_width(&text, font_height, font_weight) + 1).min(if marked {
            room - gap - mark_width
        } else {
            room
        });
        let (label, mark_left) = if capsule.right_to_left {
            let right = self.label.right + without_icon;
            let left = right - width;
            (
                RECT {
                    left,
                    right,
                    ..self.label
                },
                left - gap - mark_width,
            )
        } else {
            let left = self.label.left - without_icon;
            let right = left + width;
            (
                RECT {
                    left,
                    right,
                    ..self.label
                },
                right + gap,
            )
        };
        if marked {
            let top = (label.top + label.bottom - mark_height) / 2;
            draw_badge_pill(
                hdc,
                RECT {
                    left: mark_left,
                    top,
                    right: mark_left + mark_width,
                    bottom: top + mark_height,
                },
                badge.unwrap_or_default(),
            );
        }
        LayeredTextRun {
            rect: label,
            color: self.color,
            text,
            font_height,
            font_weight,
            centered: false,
        }
    }
}

/// Ten tabs on a small phone held sideways, whose last one is selected.
#[cfg(test)]
pub(crate) fn phone_list() -> TabbarOverflowLayout {
    let mut bar = tests::tabbar(10, 9);
    let screen = TabCapsuleScreen {
        width: 812,
        bottom_gap: 16,
        top_margin: 0,
        text_percent: 100,
        scale: 1.0,
    };
    bar.capsule = Some(WindowsShellTabCapsule::new(screen, 10, 4, false, false));
    let strip = RECT {
        left: 0,
        top: 295,
        right: 812,
        bottom: 375,
    };
    tab_capsule_overflow_layout(812, 375, strip, bar).unwrap()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::shell::chrome) fn tabbar(
        count: usize,
        selected_index: i32,
    ) -> WindowsShellTabBarLayout {
        WindowsShellTabBarLayout {
            visible: true,
            position: WindowsShellTabBarPosition::Bottom,
            dimension: 49,
            item_offset: 0,
            app_name: "App".to_string(),
            app_icon_path: String::new(),
            group_id: "app".to_string(),
            group_target_id: "lxapp:app".to_string(),
            group_active: true,
            group_closable: false,
            group_order_index: 0,
            color: 0x666666,
            selected_color: 0x1677ff,
            background_color: 0,
            paint_items_background: false,
            background_transparent: true,
            border_color: 0,
            selected_index,
            items: (0..count)
                .map(|index| WindowsShellTabBarItemLayout {
                    index,
                    page_path: format!("pages/p{index}/index"),
                    text: format!("P{index}"),
                    icon_path: String::new(),
                    badge: None,
                    has_red_dot: false,
                })
                .collect(),
            overflow_start_index: if count > 5 { 4 } else { -1 },
            collapsed: false,
            icon_rail: false,
            rail_expand_disabled: false,
            tab_rail: false,
            floating: false,
            capsule: None,
            items_api_hidden: false,
            items_collapsed: false,
            footer_action_height: 0,
            main_scroll_offset: 0,
            footer_action_scroll_row: 0,
            auxiliary_items: Vec::new(),
            show_auxiliary_add: false,
            header_actions: Vec::new(),
        }
    }

    #[test]
    fn an_open_sheet_takes_the_colors_of_a_fresh_sheet() {
        let mut bar = tabbar(7, 5);
        let mut open = tabbar_overflow_layout(390, 844, 780, bar.clone()).unwrap();
        bar.color = 0x999999;
        bar.selected_color = 0x336699;
        bar.background_color = 0x161616;
        bar.border_color = 0x494949;
        let fresh = tabbar_overflow_layout(390, 844, 780, bar).unwrap();
        assert_eq!(open.refresh(fresh.clone()), Some(true));
        assert_eq!(open.refresh(fresh.clone()), Some(false));
        assert_eq!(open, fresh);
    }

    #[test]
    fn an_open_list_closes_once_its_bar_holds_or_measures_something_else() {
        type Change = fn(&mut WindowsShellTabBarLayout);
        let changes: [(&str, Change, bool); 6] = [
            (
                "its items",
                |bar| bar.items[6].badge = Some("3".into()),
                false,
            ),
            ("the selection", |bar| bar.selected_index = 4, false),
            ("its owner", |bar| bar.group_id = "other".into(), false),
            (
                "the text size",
                |bar| bar.capsule = Some(phone(130, false)),
                false,
            ),
            (
                "the appearance",
                |bar| bar.capsule = Some(phone(100, true)),
                true,
            ),
            (
                "more showing its list",
                |bar| bar.capsule.as_mut().unwrap().more_open = true,
                true,
            ),
        ];
        fn phone(text_percent: i32, dark: bool) -> WindowsShellTabCapsule {
            let screen = TabCapsuleScreen {
                width: 812,
                bottom_gap: 16,
                top_margin: 0,
                text_percent,
                scale: 1.0,
            };
            WindowsShellTabCapsule::new(screen, 10, 4, false, dark)
        }
        let strip = RECT {
            left: 0,
            top: 295,
            right: 812,
            bottom: 375,
        };
        for (what, change, stays) in changes {
            let mut open = phone_list();
            let mut bar = open.tabbar.clone();
            change(&mut bar);
            let fresh = tab_capsule_overflow_layout(812, 375, strip, bar).unwrap();
            assert_eq!(open.refresh(fresh).is_some(), stays, "{what}");
        }
    }

    #[test]
    fn a_list_taller_than_the_room_above_the_bar_scrolls_from_the_selected_row() {
        let mut list = phone_list();
        assert_eq!((list.sheet.top, list.sheet.bottom), (8, 287));
        let last = list.cells.last().unwrap().rect;
        assert_eq!(last.bottom, list.sheet.bottom - 4);
        let under = ((last.left + last.right) / 2, list.sheet.top - 2);
        assert_eq!(
            tabbar_overflow_hit(&list, under),
            TabbarOverflowHit::Dismiss
        );
        assert!(list.wheel(120));
        assert_eq!(list.cells[0].rect.top, list.sheet.top + 4);
        assert!(!list.wheel(120), "it stops at its first row");
        let scrolled = list.clone();
        assert_eq!(list.refresh(phone_list()), Some(false));
        assert_eq!(list, scrolled, "a fresh bar keeps it where it was");
    }

    #[test]
    fn a_mirrored_list_starts_its_rows_at_the_right() {
        let mut bar = phone_list().tabbar;
        bar.capsule.as_mut().unwrap().right_to_left = true;
        let strip = RECT {
            left: 0,
            top: 295,
            right: 812,
            bottom: 375,
        };
        let list = tab_capsule_overflow_layout(812, 375, strip, bar).unwrap();
        let cell = &list.cells[0];
        assert_eq!(cell.icon.right, cell.rect.right - 16);
        assert_eq!(cell.label.right, cell.icon.left - 12);
        assert_eq!(cell.label.left, cell.rect.left + 16);
    }

    #[test]
    fn a_capsules_folded_items_list_over_its_more_cell() {
        let mut bar = tabbar(7, 5);
        let screen = TabCapsuleScreen {
            width: 360,
            bottom_gap: 21,
            top_margin: 0,
            text_percent: 100,
            scale: 1.0,
        };
        let capsule = WindowsShellTabCapsule::new(screen, 7, 4, false, false);
        bar.capsule = Some(capsule);
        let strip = RECT {
            left: 0,
            top: 715,
            right: 360,
            bottom: 800,
        };
        let list = tab_capsule_overflow_layout(360, 800, strip, bar).unwrap();
        let pill = capsule.rect(strip);
        assert_eq!((list.sheet.right, list.sheet.bottom), (pill.right, 707));
        assert_eq!(list.sheet.bottom - list.sheet.top, 8 + 3 * 48);
        assert_eq!(list.strip_top, pill.top);
        assert_eq!(
            list.cells.iter().map(|cell| cell.index).collect::<Vec<_>>(),
            [4, 5, 6]
        );
    }

    #[test]
    fn six_items_create_one_fixed_column_row_above_the_strip() {
        let layout = tabbar_overflow_layout(393, 852, 803, tabbar(6, 0)).unwrap();
        assert_eq!(
            layout.sheet,
            RECT {
                left: 12,
                top: 715,
                right: 381,
                bottom: 795
            }
        );
        assert_eq!(layout.strip_top, 803);
        assert_eq!(layout.cells.len(), 2);
        assert_eq!(layout.cells[0].index, 4);
        assert_eq!(layout.cells[1].index, 5);
        // Five equal columns fill the inset plate; a short row stays left-aligned.
        assert_eq!(layout.cells[0].rect.left, 20);
        assert_eq!(layout.cells[1].rect.left, 90);
        assert_eq!(
            layout.cells[0].rect.right - layout.cells[0].rect.left,
            layout.cells[1].rect.right - layout.cells[1].rect.left
        );
        assert!(layout.cells[0].rect.right - layout.cells[0].rect.left >= 70);
    }

    #[test]
    fn five_character_labels_keep_a_wide_enough_cell() {
        let layout = tabbar_overflow_layout(393, 852, 803, tabbar(6, 0)).unwrap();
        let width = layout.cells[0].label.right - layout.cells[0].label.left;
        // 10pt CJK is ~10–12px wide; five glyphs need ~60px plus padding.
        assert!(
            width >= 62,
            "label slot {width}px is too narrow for five glyphs"
        );
    }

    #[test]
    fn ten_items_wrap_the_last_folded_item_to_a_second_row() {
        let layout = tabbar_overflow_layout(400, 800, 751, tabbar(10, 9)).unwrap();
        assert_eq!(layout.cells.len(), 6);
        assert_eq!(layout.cells[5].index, 9);
        assert!(layout.cells[5].rect.top > layout.cells[0].rect.top);
        assert_eq!(layout.sheet.bottom, 743);
        assert_eq!(layout.strip_top, 751);
    }

    #[test]
    fn hit_testing_distinguishes_items_sheet_padding_and_scrim() {
        let layout = tabbar_overflow_layout(400, 800, 751, tabbar(6, 0)).unwrap();
        let first = &layout.cells[0];
        assert_eq!(
            tabbar_overflow_hit(
                &layout,
                (
                    (first.rect.left + first.rect.right) / 2,
                    (first.rect.top + first.rect.bottom) / 2
                )
            ),
            TabbarOverflowHit::Item(4)
        );
        assert_eq!(
            tabbar_overflow_hit(&layout, (layout.sheet.right - 2, layout.sheet.top + 2)),
            TabbarOverflowHit::Sheet
        );
        assert_eq!(
            tabbar_overflow_hit(&layout, (20, 20)),
            TabbarOverflowHit::Dismiss
        );
    }

    #[test]
    fn folded_labels_sit_under_the_icon_inside_the_cell() {
        let layout = tabbar_overflow_layout(393, 852, 803, tabbar(6, 0)).unwrap();
        for cell in &layout.cells {
            assert!(cell.label.top >= cell.icon.bottom);
            assert!(cell.label.bottom <= cell.rect.bottom);
            assert!(cell.label.right > cell.label.left);
            assert!(cell.label.bottom > cell.label.top);
        }
    }

    #[test]
    fn selected_indicator_stays_inside_the_overflow_card() {
        // iOS: 32pt well + 24pt icon, plate centred on the well. A 36pt plate
        // at icon_top+4 used to clip the card's top edge.
        let layout = tabbar_overflow_layout(393, 852, 803, tabbar(6, 4)).unwrap();
        let cell = &layout.cells[0];
        let center_y = (cell.icon.top + cell.icon.bottom) / 2;
        let plate_top = center_y - overflow_indicator_size() / 2;
        let plate_bottom = center_y + overflow_indicator_size() / 2;
        assert!(
            plate_top >= layout.sheet.top,
            "plate top {plate_top} clips sheet top {}",
            layout.sheet.top
        );
        assert!(plate_top >= cell.rect.top);
        assert!(plate_bottom <= cell.rect.bottom);
        assert!(plate_bottom <= layout.sheet.bottom);
    }
}
