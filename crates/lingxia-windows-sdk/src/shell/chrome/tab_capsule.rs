//! A simulated phone's immersive tab bar: a capsule of cells floating over the page, measured as
//! the phone hosts measure theirs. A GPU page draws the material under it.

use windows::Win32::Graphics::Gdi::GdiFlush;

use super::icons::{Icon, cached_icon};
use super::*;

const HEIGHT: i32 = 64;
const PADDING: i32 = 4;
const MIN_CELL: i32 = 56;
const MAX_CELL: i32 = 96;
const SIDE_MARGIN: i32 = 16;
const ICON: f64 = 24.0;
const ICON_LABEL_GAP: f64 = 3.0;
const LABEL: f64 = 10.0;
/// A cell without an icon shows its label alone, larger.
const LABEL_ONLY: f64 = 13.0;
/// Labels stop growing at 16 points, and the cells with them.
const MAX_TEXT_PERCENT: i32 = 160;

/// The phone a capsule floats on, in its points.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(feature = "device-frame"), allow(dead_code))]
pub(in crate::shell) struct TabCapsuleScreen {
    pub(in crate::shell) width: i32,
    /// From the capsule to the screen's bottom edge.
    pub(in crate::shell) bottom_gap: i32,
    /// What the host keeps clear above it.
    pub(in crate::shell) top_margin: i32,
    pub(in crate::shell) text_percent: i32,
    /// The pixels the frame shows a point at; never NaN.
    pub(in crate::shell) scale: f64,
}

impl Eq for TabCapsuleScreen {}

impl TabCapsuleScreen {
    /// From the top of a capsule on it to its bottom edge.
    pub(in crate::shell) fn strip_height(&self) -> i32 {
        HEIGHT + self.bottom_gap
    }
}

/// The capsule's layout, in the phone's points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsShellTabCapsule {
    screen: TabCapsuleScreen,
    cell: i32,
    slots: usize,
    /// The first folded item, which "more" and the rest share a cell with.
    pub(super) fold: Option<usize>,
    pub(super) right_to_left: bool,
    dark: bool,
    /// "More" shows its list, and the selection with it.
    pub(in crate::shell) more_open: bool,
}

impl WindowsShellTabCapsule {
    /// Cells shrink to the minimum, then fewer show and "more" takes the rest. `overflow_start`
    /// is the runtime's fold, negative for none.
    pub(in crate::shell) fn new(
        mut screen: TabCapsuleScreen,
        items: usize,
        overflow_start: i32,
        right_to_left: bool,
        dark: bool,
    ) -> Self {
        screen.text_percent = screen.text_percent.min(MAX_TEXT_PERCENT);
        let room = screen.width - 2 * SIDE_MARGIN - 2 * PADDING;
        let fold = usize::try_from(overflow_start)
            .ok()
            .filter(|start| *start < items);
        let slots = fold.map_or(items, |start| start + 1);
        let narrowest = (MIN_CELL * screen.text_percent.max(100)).min(MAX_CELL * 100);
        let fits = (room * 100 / narrowest).max(2) as usize;
        let shown = slots.clamp(1, fits);
        Self {
            screen,
            cell: (room / shown as i32).clamp(MIN_CELL, MAX_CELL),
            slots: slots.min(fits),
            fold: if slots > fits { Some(fits - 1) } else { fold },
            right_to_left,
            dark,
            more_open: false,
        }
    }

    /// Whether `other` has the same cells in the same place, whatever its ink.
    pub(super) fn same_shape(&self, other: &Self) -> bool {
        let shape = |capsule: &Self| Self {
            dark: false,
            more_open: false,
            ..*capsule
        };
        shape(self) == shape(other)
    }

    pub(super) fn pixels(&self, points: f64) -> i32 {
        (points * self.screen.scale).round() as i32
    }

    pub(in crate::shell) fn is_dark(&self) -> bool {
        self.dark
    }

    fn width(&self) -> i32 {
        self.slots as i32 * self.cell + 2 * PADDING
    }

    /// The strip from the capsule's top to the screen's bottom edge, in pixels.
    pub(in crate::shell) fn strip_pixels(&self) -> i32 {
        self.pixels(f64::from(self.screen.strip_height()))
    }

    /// What a GPU page pads by to clear it.
    fn reach(&self) -> i32 {
        self.screen.top_margin + self.screen.strip_height()
    }

    /// A cell in the capsule: left, top, width, height.
    fn cell_frame(&self, slot: usize) -> [i32; 4] {
        let column = if self.right_to_left {
            self.slots - 1 - slot
        } else {
            slot
        };
        [
            PADDING + column as i32 * self.cell,
            PADDING,
            self.cell,
            HEIGHT - 2 * PADDING,
        ]
    }

    /// The capsule in `strip`, the screen's bottom [`Self::strip_pixels`].
    pub(super) fn rect(&self, strip: RECT) -> RECT {
        let center = f64::from(strip.left + strip.right) / 2.0;
        let half = f64::from(self.width()) * self.screen.scale / 2.0;
        RECT {
            left: (center - half).round() as i32,
            top: strip.top,
            right: (center + half).round() as i32,
            bottom: strip.bottom - self.pixels(f64::from(self.screen.bottom_gap)),
        }
    }

    /// A cell of the capsule drawn at `bar`.
    pub(super) fn cell_rect(&self, bar: RECT, slot: usize) -> RECT {
        let pixels = |points: i32| self.pixels(f64::from(points));
        let [x, y, width, height] = self.cell_frame(slot);
        RECT {
            left: bar.left + pixels(x),
            top: bar.top + pixels(y),
            right: bar.left + pixels(x + width),
            bottom: bar.top + pixels(y + height),
        }
    }

    /// The line height of a label `size` points large, which GDI sizes a font by.
    pub(super) fn label_font_height(&self, size: f64) -> i32 {
        self.pixels(size * 96.0 / 72.0)
    }

    /// The selection shades what it lies on, and the accent marks the item: colour and opacity.
    fn pill(&self, text: u32) -> (u32, f32) {
        if self.dark {
            (0x000000, 0x3D as f32 / 255.0)
        } else {
            (text, 0x1F as f32 / 255.0)
        }
    }

    /// The selection's colour on an opaque `surface`.
    pub(super) fn pill_on(&self, surface: u32, text: u32) -> u32 {
        let (color, opacity) = self.pill(text);
        blend_rgb(color, surface, (opacity * 100.0).round() as u32)
    }
}

impl WindowsShellTabBarLayout {
    /// Where a bottom slot is, in a bar whose strip is `strip`.
    pub(super) fn bottom_slot_rect(&self, strip: RECT, slot: usize) -> RECT {
        match self.capsule {
            Some(capsule) => capsule.cell_rect(capsule.rect(strip), slot),
            None => tab_item_rect(strip, self.position, self.bottom_slot_count(), slot),
        }
    }
}

/// Whether `path` gives a tab an icon `side` pixels large. One still being drawn keeps its place.
fn shows_icon(path: &str, side: i32, tint: u32) -> bool {
    !path.trim().is_empty()
        && !matches!(
            cached_icon(path, side.max(1) as u32, Some(tint)),
            Icon::Missing
        )
}

/// A first-letter stand-in for an item with neither icon nor label.
pub(super) fn monogram(item: &WindowsShellTabBarItemLayout) -> String {
    item.page_path
        .rsplit('/')
        .map(|part| part.rsplit_once('.').map_or(part, |(stem, _)| stem))
        .find(|part| !part.is_empty() && *part != "index")
        .and_then(|part| part.chars().next())
        .map_or_else(
            || (item.index + 1).to_string(),
            |first| first.to_uppercase().collect(),
        )
}

fn visible_capsule(
    layout: &WindowsWindowLayout,
) -> Option<(&WindowsShellTabBarLayout, WindowsShellTabCapsule)> {
    let tabbar = shell_layout(layout)?.tab_bar.as_ref()?;
    Some((tabbar, tabbar.capsule.filter(|_| tabbar.visible)?))
}

/// What a page learns of the capsule over it.
pub(super) fn page_tab_capsule(layout: &WindowsWindowLayout) -> Option<WindowsTabCapsule> {
    let (tabbar, capsule) = visible_capsule(layout)?;
    Some(WindowsTabCapsule {
        size: [capsule.width() as f32, HEIGHT as f32],
        bottom_gap: capsule.screen.bottom_gap as f32,
        reach: capsule.reach() as f32,
        selected: tabbar
            .bottom_selected_slot()
            .map(|slot| capsule.cell_frame(slot).map(|edge| edge as f32)),
    })
}

/// Paints the capsule into `pixels`, the `width × height` surface behind `hdc`, premultiplied;
/// false when the layout has none. `plated`: no page draws a material under it.
pub(crate) fn paint_tab_capsule_overlay(
    hdc: HDC,
    pixels: &mut [u32],
    layout: &WindowsWindowLayout,
    width: i32,
    height: i32,
    plated: bool,
) -> bool {
    let Some((tabbar, capsule)) = visible_capsule(layout) else {
        return false;
    };
    let bar = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    // GDI records no coverage: the same ink over black and over white gives it back.
    let labels = draw_cells(hdc, bar, tabbar, capsule);
    unsafe {
        let _ = GdiFlush();
    }
    let on_black = pixels.to_vec();
    pixels.fill(0x00ff_ffff);
    let _ = draw_cells(hdc, bar, tabbar, capsule);
    unsafe {
        let _ = GdiFlush();
    }

    let hairline = (0.5 * capsule.screen.scale) as f32;
    let selected = tabbar
        .bottom_selected_slot()
        .map(|slot| capsule.cell_rect(bar, slot));
    let (pill, pill_opacity) = capsule.pill(tabbar.color);
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let at = (index as i32 % width, index as i32 / width);
        let inside = stadium_coverage(bar, at, 0.0);
        let mut under = 0;
        if plated {
            let rim = inside - stadium_coverage(bar, at, hairline);
            under = over(
                premultiplied(tabbar.border_color, rim),
                premultiplied(tabbar.background_color, inside),
            );
        }
        if let Some(selected) = selected {
            let covered = stadium_coverage(selected, at, 0.0);
            let rim = covered - stadium_coverage(selected, at, hairline);
            under = over(premultiplied(pill, covered * pill_opacity), under);
            under = over(premultiplied(0xff_ffff, rim * 0.18), under);
        }
        let shown = over(recovered(on_black[index], *pixel), under);
        // A press falls through an empty pixel of a layered window, to the page.
        *pixel = if shown >> 24 == 0 && inside > 0.0 {
            0x0100_0000
        } else {
            shown
        };
    }
    for label in labels {
        crate::layered_text::blend_supersampled_text_mask(
            hdc,
            pixels,
            width,
            height,
            &label.text,
            label.rect,
            label.color,
            label.font_height,
            label.font_weight,
            label.centered,
        );
    }
    true
}

/// Draws the cells' icons and badges, and returns their labels.
fn draw_cells(
    hdc: HDC,
    bar: RECT,
    tabbar: &WindowsShellTabBarLayout,
    capsule: WindowsShellTabCapsule,
) -> Vec<LayeredTextRun> {
    let pixels = |points: f64| capsule.pixels(points);
    let selected_slot = tabbar.bottom_selected_slot();
    let mut labels = Vec::with_capacity(capsule.slots);
    for slot in 0..capsule.slots {
        let item = match tabbar.bottom_slot(slot) {
            Some(BottomSlot::Tab(visible)) => tabbar.items.get(visible),
            Some(BottomSlot::More) => None,
            None => continue,
        };
        let selected = selected_slot == Some(slot);
        let color = if selected {
            tabbar.selected_color
        } else {
            tabbar.color
        };
        let has_icon = item.is_none_or(|item| shows_icon(&item.icon_path, pixels(ICON), color));
        let text = match item {
            None => lingxia_logic::i18n::t(lingxia_logic::I18nKey::TabbarMore),
            Some(item) if item.text.is_empty() && !has_icon => monogram(item),
            Some(item) => item.text.clone(),
        };
        let size = if has_icon { LABEL } else { LABEL_ONLY };
        let text_height = if text.is_empty() {
            0
        } else {
            let size = size * f64::from(capsule.screen.text_percent) / 100.0;
            capsule.label_font_height(size)
        };
        let (side, gap) = match (has_icon, text.is_empty()) {
            (false, _) => (0, 0),
            (true, true) => (pixels(ICON), 0),
            (true, false) => (pixels(ICON), pixels(ICON_LABEL_GAP)),
        };
        let cell = capsule.cell_rect(bar, slot);
        let top = cell.top + (rect_height(&cell) - side - gap - text_height) / 2;
        let left = (cell.left + cell.right - side) / 2;
        let icon = RECT {
            left,
            top,
            right: left + side,
            bottom: top + side,
        };
        match item {
            None => {
                draw_design_icon_button(hdc, icon, WindowsDesignIcon::PageMenu, color, side);
            }
            Some(item) if has_icon => {
                draw_tinted_icon(hdc, &item.icon_path, icon, color);
            }
            Some(_) => {}
        }
        // Folded badges still have to surface, so "more" aggregates them.
        let badge = item
            .and_then(|item| item.badge.as_deref())
            .filter(|badge| !badge.is_empty());
        let dot = item.map_or_else(
            || tabbar.overflow_has_notification(),
            |item| item.has_red_dot,
        );
        let font_weight = label_weight(selected);
        // A label alone carries them at its end.
        let marked = if has_icon {
            icon
        } else {
            let middle = (cell.left + cell.right) / 2;
            let half = label_width(&text, text_height, font_weight) / 2;
            RECT {
                right: (middle + half + pixels(6.0)).min(cell.right - pixels(8.0)),
                ..icon
            }
        };
        if let Some(badge) = badge {
            draw_icon_badge(hdc, marked, badge);
        } else if dot {
            draw_icon_red_dot(hdc, marked);
        }
        if !text.is_empty() {
            labels.push(LayeredTextRun {
                rect: RECT {
                    left: cell.left + pixels(4.0),
                    top: top + side + gap,
                    right: cell.right - pixels(4.0),
                    bottom: top + side + gap + text_height,
                },
                color,
                text,
                font_height: text_height,
                font_weight,
                centered: true,
            });
        }
    }
    labels
}

pub(super) fn label_weight(selected: bool) -> i32 {
    if selected { 600 } else { 500 }
}

/// How much of the pixel `at` lies in `rect`, inset by `inset`, with its ends round.
fn stadium_coverage(rect: RECT, at: (i32, i32), inset: f32) -> f32 {
    let half = [rect_width(&rect), rect_height(&rect)].map(|side| side as f32 / 2.0 - inset);
    let center = [rect.left + rect.right, rect.top + rect.bottom].map(|sum| sum as f32 / 2.0);
    let radius = half[0].min(half[1]);
    let dx = ((at.0 as f32 + 0.5 - center[0]).abs() - half[0] + radius).max(0.0);
    let dy = ((at.1 as f32 + 0.5 - center[1]).abs() - half[1] + radius).max(0.0);
    (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)
}

fn premultiplied(rgb: u32, opacity: f32) -> u32 {
    let opacity = opacity.clamp(0.0, 1.0);
    let channel = |shift: u32| (((rgb >> shift) & 0xff) as f32 * opacity).round() as u32;
    (((255.0 * opacity).round() as u32) << 24)
        | (channel(16) << 16)
        | (channel(8) << 8)
        | channel(0)
}

/// Premultiplied `top` over premultiplied `under`.
fn over(top: u32, under: u32) -> u32 {
    let through = 255 - (top >> 24);
    let channel = |shift: u32| {
        (((top >> shift) & 0xff) + (((under >> shift) & 0xff) * through + 127) / 255).min(255)
    };
    (channel(24) << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// The premultiplied ink that gave `on_black` and `on_white`.
fn recovered(on_black: u32, on_white: u32) -> u32 {
    let channel = |pixel: u32, shift: u32| (pixel >> shift) & 0xff;
    let opacity = [16, 8, 0]
        .into_iter()
        .map(|shift| 255 - channel(on_white, shift).saturating_sub(channel(on_black, shift)))
        .max()
        .unwrap_or(0);
    (opacity << 24) | (on_black & 0x00ff_ffff)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(width: i32, bottom_gap: i32) -> TabCapsuleScreen {
        TabCapsuleScreen {
            width,
            bottom_gap,
            top_margin: 0,
            text_percent: 100,
            scale: 1.0,
        }
    }

    fn capsule(width: i32, items: usize, overflow_start: i32) -> WindowsShellTabCapsule {
        WindowsShellTabCapsule::new(screen(width, 21), items, overflow_start, false, false)
    }

    #[test]
    fn cells_are_the_phones_at_phone_widths() {
        for (width, items, start, expected) in [
            (360, 3, -1, (96, None)),
            (360, 5, -1, (64, None)),
            (414, 5, -1, (74, None)),
            (360, 7, 4, (64, Some(4))),
            (296, 5, -1, (64, Some(3))),
            (240, 5, -1, (66, Some(2))),
            (160, 3, -1, (60, Some(1))),
        ] {
            let capsule = capsule(width, items, start);
            assert_eq!(
                (capsule.cell, capsule.fold),
                expected,
                "{items} items on {width}"
            );
        }
    }

    #[test]
    fn larger_text_folds_sooner() {
        let large = TabCapsuleScreen {
            text_percent: 200,
            ..screen(360, 21)
        };
        let capsule = WindowsShellTabCapsule::new(large, 5, -1, false, false);
        assert_eq!((capsule.cell, capsule.fold), (96, Some(2)));
        assert_eq!(capsule.screen.text_percent, MAX_TEXT_PERCENT);
    }

    #[test]
    fn the_capsule_keeps_its_measures_at_the_frames_own_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let screen = TabCapsuleScreen {
                scale,
                ..screen(393, 21)
            };
            let capsule = WindowsShellTabCapsule::new(screen, 4, -1, false, false);
            let pixels = |points: f64| (points * scale).round() as i32;
            let bottom = pixels(852.0);
            let strip = RECT {
                left: 0,
                top: bottom - capsule.strip_pixels(),
                right: pixels(393.0),
                bottom,
            };
            let bar = capsule.rect(strip);
            assert_eq!(
                (rect_width(&bar), rect_height(&bar)),
                (pixels(360.0), pixels(64.0)),
                "{scale}"
            );
            assert_eq!(strip.bottom - bar.bottom, pixels(21.0), "{scale}");
            assert!((bar.left + bar.right - strip.right).abs() <= 1, "{scale}");
            let last = capsule.cell_rect(bar, 3);
            assert_eq!(last.right, bar.right - pixels(4.0), "{scale}");
            assert_eq!(rect_width(&last), pixels(88.0), "{scale}");
        }
    }

    #[test]
    fn more_takes_the_selection_while_its_list_is_open() {
        let mut tabbar = super::super::tabbar_overflow::tests::tabbar(7, 1);
        tabbar.capsule = Some(capsule(360, 7, 4));
        assert_eq!(tabbar.bottom_selected_slot(), Some(1));
        tabbar.capsule.as_mut().unwrap().more_open = true;
        assert_eq!(tabbar.bottom_selected_slot(), Some(4));
    }

    #[test]
    fn a_tab_without_an_icon_shows_its_label_or_a_letter_and_keeps_its_badge() {
        let mut tabbar = super::super::tabbar_overflow::tests::tabbar(3, 0);
        tabbar.capsule = Some(capsule(360, 3, -1));
        tabbar.items[0].icon_path = "no-such-icon.png".to_string();
        tabbar.items[1].badge = Some("3".to_string());
        tabbar.items[2].text = String::new();
        assert_eq!(monogram(&tabbar.items[2]), "P");
        let (width, height) = (296, 64);
        let bar = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let cells = [0, 1, 2].map(|slot| capsule(360, 3, -1).cell_rect(bar, slot));
        let layout = WindowsWindowLayout::new(WindowsShellWindowLayout {
            tab_bar: Some(tabbar),
            ..Default::default()
        });
        let pixels = crate::layered_text::with_test_surface(width, height, |hdc, pixels| {
            assert!(paint_tab_capsule_overlay(
                hdc, pixels, &layout, width, height, false
            ));
            pixels.to_vec()
        });
        let at = |x: i32, y: i32| pixels[(y * width + x) as usize];
        assert_eq!(at(0, 0), 0, "a corner is the page's");
        assert_eq!(
            at(150, 1),
            0x0100_0000,
            "the bar takes a press between its ink"
        );
        for (slot, cell) in cells.iter().enumerate() {
            let inked = (cell.top..cell.bottom)
                .flat_map(|y| (cell.left..cell.right).map(move |x| (x, y)))
                .filter(|(x, y)| at(*x, *y) >> 24 > 0x80)
                .count();
            assert!(inked > 10, "tab {slot} shows nothing");
        }
        let badge = 0xff00_0000 | SHELL_BADGE_RED;
        assert_eq!(
            cells.map(|cell| {
                (cell.top..cell.bottom).any(|y| (cell.left..cell.right).any(|x| at(x, y) == badge))
            }),
            [false, true, false]
        );
    }

    #[test]
    fn folded_items_share_the_last_cell_and_a_mirrored_capsule_starts_at_the_right() {
        let mut tabbar = super::super::tabbar_overflow::tests::tabbar(7, 6);
        let screen = screen(360, 21);
        tabbar.capsule = Some(WindowsShellTabCapsule::new(screen, 7, 4, false, false));
        assert_eq!(tabbar.bottom_slot_count(), 5);
        assert_eq!(tabbar.bottom_slot_for_item(6), Some(4));
        assert_eq!(tabbar.bottom_slot(4), Some(BottomSlot::More));
        let mirrored = WindowsShellTabCapsule::new(screen, 7, 4, true, false);
        assert_eq!(
            mirrored.cell_frame(0),
            tabbar.capsule.unwrap().cell_frame(4)
        );
    }

    #[test]
    fn ink_drawn_over_black_and_white_gives_its_opacity_back() {
        assert_eq!(recovered(0x000000, 0xff_ffff), 0);
        assert_eq!(recovered(0x10_2030, 0x10_2030), 0xff10_2030);
        // Half-covered black ink.
        assert_eq!(recovered(0x000000, 0x80_8080) >> 24, 0x7f);
    }

    #[test]
    fn a_pill_covers_its_middle_and_not_its_corners() {
        let bar = RECT {
            left: 0,
            top: 0,
            right: 360,
            bottom: 64,
        };
        assert_eq!(stadium_coverage(bar, (180, 32), 0.0), 1.0);
        assert_eq!(stadium_coverage(bar, (0, 0), 0.0), 0.0);
        assert_eq!(stadium_coverage(bar, (359, 63), 0.0), 0.0);
    }
}
