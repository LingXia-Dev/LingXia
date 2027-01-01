//! Sidebar and tab bar chrome.

use crate::WindowsDesignIcon;
use crate::dpi::px;

use super::*;

mod auxiliary;
mod footer_action;
pub(super) use auxiliary::*;
pub(super) use footer_action::*;

pub(super) fn sidebar_header_height() -> i32 {
    shell_top_bar_height()
}

/// Phone bottom tab bar: 49px item strip plus a lower safe-area hit region.
fn bottom_tab_icon_size() -> i32 {
    crate::dpi::px(22)
}
fn bottom_tab_item_height() -> i32 {
    crate::dpi::px(49)
}
fn bottom_tab_icon_top() -> i32 {
    crate::dpi::px(6)
}
fn bottom_tab_label_top_gap() -> i32 {
    crate::dpi::px(1)
}
/// Circle behind a selected single-icon tab, standing in for the selected
/// artwork it does not have. Matches the mobile hosts.
fn active_indicator_size() -> i32 {
    crate::dpi::px(32)
}
/// How far the indicator sits from the bar toward the selected colour. GDI has
/// no alpha here, so the tint is mixed against the plate instead.
const ACTIVE_INDICATOR_MIX_PERCENT: u32 = 20;

pub(super) fn draw_tab_bar(
    hdc: HDC,
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    cursor: Option<(i32, i32)>,
    scroll_offset: i32,
    viewport_bottom: i32,
) {
    draw_tab_bar_inner(
        hdc,
        rect,
        tabbar,
        cursor,
        scroll_offset,
        viewport_bottom,
        None,
    );
}

pub(super) fn draw_tab_bar_with_layered_text(
    hdc: HDC,
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    cursor: Option<(i32, i32)>,
    scroll_offset: i32,
    viewport_bottom: i32,
    text_runs: &mut Vec<LayeredTextRun>,
) {
    draw_tab_bar_inner(
        hdc,
        rect,
        tabbar,
        cursor,
        scroll_offset,
        viewport_bottom,
        Some(text_runs),
    );
}

fn draw_tab_bar_inner(
    hdc: HDC,
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    cursor: Option<(i32, i32)>,
    scroll_offset: i32,
    viewport_bottom: i32,
    mut text_runs: Option<&mut Vec<LayeredTextRun>>,
) {
    if matches!(
        tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) {
        draw_sidebar_tab_bar(hdc, rect, tabbar, cursor, scroll_offset, viewport_bottom);
        return;
    }

    if !tabbar.background_transparent {
        fill_rect(hdc, rect, tabbar.background_color);
        draw_tabbar_border(hdc, rect, tabbar);
    }

    // Past the strip's capacity the last cell becomes "more" and stands in for
    // every folded item, so slots and items stop being the same list.
    let count = tabbar.bottom_slot_count();
    if count == 0 {
        return;
    }
    let overflow_start = tabbar.bottom_overflow_start();

    for slot in 0..count {
        let Some(kind) = tabbar.bottom_slot(slot) else {
            continue;
        };
        let item_rect = tabbar.bottom_slot_rect(rect, slot);
        let selected = match kind {
            BottomSlot::Tab(visible) => tabbar
                .items
                .get(visible)
                .is_some_and(|item| tabbar.selected_index == item.index as i32),
            BottomSlot::More => overflow_start.is_some_and(|start| {
                tabbar.items[start..]
                    .iter()
                    .any(|item| tabbar.selected_index == item.index as i32)
            }),
        };
        draw_tab_cell(
            hdc,
            item_rect,
            item_rect.top + tabbar.item_offset,
            tabbar,
            kind,
            selected,
            text_runs.as_deref_mut(),
        );
    }
}

/// Width of the single-main tab rail (Material's navigation rail).
pub(super) fn tab_rail_width() -> i32 {
    px(80)
}

/// Tab-rail cells stack low in the column, where a hand holding the device
/// reaches them; a rail never stretches its items.
pub(super) fn tab_rail_item_rect(rect: RECT, slot: usize, count: usize) -> RECT {
    let height = px(60);
    let pitch = height + px(4);
    let block = count as i32 * pitch - px(4);
    let first = (rect.bottom - px(24) - block).max(rect.top + px(12));
    let top = first + slot as i32 * pitch;
    RECT {
        left: rect.left,
        top,
        right: rect.right,
        bottom: top + height,
    }
}

fn draw_tab_rail(hdc: HDC, rect: RECT, tabbar: &WindowsShellTabBarLayout) {
    for (slot, item) in tabbar.items.iter().enumerate() {
        let cell = tab_rail_item_rect(rect, slot, tabbar.items.len());
        if cell.bottom > rect.bottom {
            break;
        }
        let selected = tabbar.selected_index == item.index as i32;
        draw_tab_cell(
            hdc,
            cell,
            cell.top + px(4),
            tabbar,
            BottomSlot::Tab(slot),
            selected,
            None,
        );
    }
}

/// One icon-over-label tab cell, shared by the bottom bar, the tab rail, and
/// the floating bar.
pub(super) fn draw_tab_cell(
    hdc: HDC,
    item_rect: RECT,
    item_top: i32,
    tabbar: &WindowsShellTabBarLayout,
    kind: BottomSlot,
    selected: bool,
    text_runs: Option<&mut Vec<LayeredTextRun>>,
) {
    {
        let is_more = kind == BottomSlot::More;
        let item = match kind {
            BottomSlot::Tab(visible) => tabbar.items.get(visible),
            BottomSlot::More => None,
        };
        let color = if selected {
            tabbar.selected_color
        } else {
            tabbar.color
        };

        let item_bottom = (item_top + bottom_tab_item_height()).min(item_rect.bottom);
        let center_x = (item_rect.left + item_rect.right) / 2;
        let icon_top = item_top + bottom_tab_icon_top();
        let icon_rect = RECT {
            left: center_x - bottom_tab_icon_size() / 2,
            top: icon_top,
            right: center_x + bottom_tab_icon_size() / 2,
            bottom: icon_top + bottom_tab_icon_size(),
        };

        // The indicator belongs to the bar, not to an item's artwork, so every
        // slot gets it when selected — "more" included, or a folded selection
        // would look unlike every other one.
        if selected {
            draw_active_indicator(hdc, icon_rect, tabbar);
        }

        let drew_icon = if is_more {
            // The overflow glyph is shell chrome, so it tints with the strip
            // instead of coming from the lxapp's bundle.
            draw_design_icon_button(
                hdc,
                icon_rect,
                WindowsDesignIcon::PageMenu,
                color,
                bottom_tab_icon_size(),
            );
            true
        } else {
            let Some(item) = item else { return };
            // Phone tab cell: the item's single icon stacked over its label,
            // both centered.
            let icon_path = item.icon_path.as_str();
            !icon_path.trim().is_empty() && draw_tinted_icon(hdc, icon_path, icon_rect, color)
        };

        let label = if is_more {
            lingxia_logic::i18n::t(lingxia_logic::I18nKey::TabbarMore)
        } else {
            match item {
                Some(item) => item.text.clone(),
                None => return,
            }
        };

        // Icon-less bars keep the label vertically centred; otherwise it sits
        // just under the icon.
        let label_rect = RECT {
            left: item_rect.left,
            top: if drew_icon {
                icon_rect.bottom + bottom_tab_label_top_gap()
            } else {
                item_top + px(6)
            },
            right: item_rect.right,
            bottom: item_bottom - px(2),
        };
        if tabbar.background_transparent {
            if let Some(text_runs) = text_runs {
                text_runs.push(LayeredTextRun {
                    rect: label_rect,
                    color,
                    text: label.clone(),
                    font_height: logical_font_height(SHELL_TEXT_POINT_SIZE),
                    font_weight: SHELL_TEXT_WEIGHT,
                    centered: true,
                });
            } else {
                draw_text_antialiased(hdc, &label, label_rect, color, DT_CENTER);
            }
        } else {
            draw_text(hdc, &label, label_rect, color, DT_CENTER);
        }

        // Folded badges still have to surface, so "more" aggregates them.
        let badge = item.and_then(|item| item.badge.as_deref());
        let red_dot = item.map_or(is_more && tabbar.overflow_has_notification(), |item| {
            item.has_red_dot
        });
        match badge.filter(|badge| !badge.is_empty()) {
            Some(badge) if drew_icon => draw_icon_badge(hdc, icon_rect, badge),
            Some(badge) => draw_badge(hdc, item_rect, badge),
            None if red_dot && drew_icon => draw_icon_red_dot(hdc, icon_rect),
            None if red_dot => draw_red_dot(hdc, item_rect),
            None => {}
        }
    }
}

/// Rounded plate behind the icon of a selected single-icon item, matching the
/// active indicator the mobile hosts draw.
fn draw_active_indicator(hdc: HDC, icon_rect: RECT, tabbar: &WindowsShellTabBarLayout) {
    let center_x = (icon_rect.left + icon_rect.right) / 2;
    let center_y = (icon_rect.top + icon_rect.bottom) / 2;
    let plate = RECT {
        left: center_x - active_indicator_size() / 2,
        top: center_y - active_indicator_size() / 2,
        right: center_x + active_indicator_size() / 2,
        bottom: center_y + active_indicator_size() / 2,
    };
    // An immersive bar paints no plate of its own, and a tab rail sits on the
    // sidebar, so both mix against the shell.
    let behind = if tabbar.floating {
        floating_tab_bar_fill()
    } else if tabbar.background_transparent || tabbar.tab_rail {
        shell_palette().sidebar_background
    } else {
        tabbar.background_color
    };
    fill_round_rect_aa(
        hdc,
        plate,
        active_indicator_size() / 2,
        blend_rgb(tabbar.selected_color, behind, ACTIVE_INDICATOR_MIX_PERCENT),
    );
}

pub(super) fn draw_sidebar_tab_bar(
    hdc: HDC,
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    cursor: Option<(i32, i32)>,
    scroll_offset: i32,
    viewport_bottom: i32,
) {
    if rect_width(&rect) == 0 {
        return;
    }
    // The app's tabbar background styles its expanded child strip on macOS;
    // it does not replace the whole desktop sidebar surface.
    fill_rect(hdc, rect, shell_palette().sidebar_background);

    if tabbar.tab_rail {
        draw_tab_rail(hdc, rect, tabbar);
        return;
    }

    // Icon-only rail: first-level entries only, centered in a compact column.
    if tabbar.collapsed || tabbar.icon_rail {
        draw_sidebar_rail(hdc, rect, tabbar, cursor, scroll_offset, viewport_bottom);
        return;
    }

    let saved = unsafe { SaveDC(hdc) };
    unsafe {
        let _ = IntersectClipRect(
            hdc,
            rect.left,
            rect.top + sidebar_header_height(),
            rect.right,
            viewport_bottom,
        );
    }

    let title = if tabbar.app_name.trim().is_empty() {
        "LxApp".to_string()
    } else {
        tabbar.app_name.clone()
    };
    let group_rect = sidebar_group_rect(rect, tabbar, scroll_offset);
    let chevron_rect = sidebar_group_chevron_rect(rect, tabbar, scroll_offset);
    let close_rect = sidebar_group_close_rect(rect, tabbar, scroll_offset);
    let menu_rect = sidebar_group_menu_rect(rect, tabbar, scroll_offset);
    let selected = tabbar.group_header_selected();
    if selected {
        fill_round_rect_aa(hdc, group_rect, px(6), shell_palette().on_shell.selected);
    } else {
        draw_shell_hover(hdc, group_rect, px(6), cursor);
    }
    let hovered = rect_contains(&group_rect, cursor.unwrap_or((-1, -1)));
    // The lxapp's own icon (via the app-info API) leads the group header.
    let icon_rect = sidebar_top_level_icon_rect(group_rect, sidebar_icon_size());
    draw_icon_or_default(
        hdc,
        &tabbar.app_icon_path,
        icon_rect,
        sidebar_icon_size() as u32,
    );
    let show_chevron = sidebar_group_shows_chevron(tabbar);
    let header_rect = sidebar_group_title_rect(rect, tabbar, scroll_offset, hovered);
    draw_text(
        hdc,
        &title,
        header_rect,
        shell_palette().text_primary,
        DT_LEFT,
    );
    if show_chevron {
        let chevron = if tabbar.items_collapsed {
            WindowsDesignIcon::DisclosureRight
        } else {
            WindowsDesignIcon::DisclosureDown
        };
        draw_hover_circle(hdc, chevron_rect, selected, cursor);
        draw_design_icon_button(
            hdc,
            chevron_rect,
            chevron,
            shell_palette().sidebar_header_text,
            px(12),
        );
    }
    if tabbar.group_closable && hovered {
        draw_hover_circle(hdc, close_rect, selected, cursor);
        draw_design_icon_button(
            hdc,
            close_rect,
            WindowsDesignIcon::CloseX,
            shell_palette().text_muted,
            px(12),
        );
    }
    if hovered {
        draw_hover_circle(hdc, menu_rect, selected, cursor);
        draw_design_icon_button(
            hdc,
            menu_rect,
            WindowsDesignIcon::MoreVertical,
            shell_palette().text_muted,
            px(16),
        );
    }
    if !tabbar.items_collapsed {
        let steps = shell_palette().on_shell;
        draw_sidebar_items(hdc, rect, tabbar, steps, cursor, scroll_offset);
    }

    draw_sidebar_auxiliary_section(hdc, rect, tabbar, cursor, scroll_offset, viewport_bottom);
    unsafe {
        let _ = RestoreDC(hdc, saved);
    }

    if tabbar.footer_action_height > 0 {
        let footer_top = rect.bottom - tabbar.footer_action_height;
        // The footer is host chrome, so its separator follows the shell theme
        // instead of inheriting the lxapp tabbar's page-owned border color.
        draw_top_border(
            hdc,
            RECT {
                left: rect.left + sidebar_item_inset(),
                top: footer_top,
                right: rect.right - sidebar_item_inset(),
                bottom: rect.bottom,
            },
            shell_palette().on_shell.line,
        );
    }
    for (action_id, action_rect) in sidebar_header_action_rects(rect, tabbar) {
        let Some(action) = tabbar
            .header_actions
            .iter()
            .find(|action| action.id == action_id)
        else {
            continue;
        };
        if !action.disabled {
            draw_shell_hover(hdc, action_rect, px(6), cursor);
        }
        draw_header_action_icon(hdc, action_rect, action);
    }
}

/// Draws a header action's glyph centred in `rect`: the built-in Settings
/// action as the tinted design icon (like the collapse toggle beside it),
/// an app action's icon as a template.
pub(in crate::shell::chrome) fn draw_header_action_icon(
    hdc: HDC,
    rect: RECT,
    action: &WindowsShellHeaderActionLayout,
) {
    if matches!(
        action.source,
        WindowsShellSidebarActionSource::StaticSettings(_)
    ) {
        draw_design_icon_button(
            hdc,
            rect,
            WindowsDesignIcon::BrowserSettings,
            action_icon_tint(action.disabled),
            px(16),
        );
        return;
    }
    let icon_rect = centered_icon_rect(rect, px(16));
    let _ = draw_action_icon(
        hdc,
        &action.icon_path,
        icon_rect,
        px(16) as u32,
        action.disabled,
    );
}

/// Shared icon box for top-level lxapp and web tabs. Keeping this geometry in
/// one function prevents their draw paths from silently acquiring different
/// leading padding again.
pub(super) fn sidebar_top_level_icon_rect(item_rect: RECT, icon_size: i32) -> RECT {
    let top = item_rect.top + (rect_height(&item_rect) - icon_size).max(0) / 2;
    normalize_rect(RECT {
        left: item_rect.left + sidebar_top_level_icon_inset(),
        top,
        right: item_rect.left + sidebar_top_level_icon_inset() + icon_size,
        bottom: top + icon_size,
    })
}

// The host owns desktop rows. Touch tabs keep the page's inks.
pub(super) fn sidebar_item_colors(
    bar: &WindowsShellTabBarLayout,
    palette: &ShellPalette,
) -> (u32, u32) {
    if bar.position == WindowsShellTabBarPosition::Bottom || bar.tab_rail {
        (bar.color, bar.selected_color)
    } else {
        (palette.text_muted, palette.accent)
    }
}

/// Draws the indented lxapp leaves plus a parent-child guide. The guide stays
/// outside the selected pill, so the group remains legible without another
/// enclosing card.
pub(super) fn draw_sidebar_items(
    hdc: HDC,
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    steps: Steps,
    cursor: Option<(i32, i32)>,
    scroll_offset: i32,
) {
    let palette = shell_palette();
    let (normal, accent) = sidebar_item_colors(tabbar, &palette);
    if !tabbar.background_transparent && tabbar.paint_items_background && !tabbar.items.is_empty() {
        let last = sidebar_item_rect(rect, tabbar, tabbar.items.len() - 1, scroll_offset);
        fill_round_rect_aa(
            hdc,
            RECT {
                left: rect.left + sidebar_item_inset(),
                top: sidebar_group_bottom(rect, tabbar, scroll_offset),
                right: rect.right - sidebar_item_inset(),
                bottom: last.bottom,
            },
            6,
            tabbar.background_color,
        );
    }

    if !tabbar.items.is_empty() {
        let last = sidebar_item_rect(rect, tabbar, tabbar.items.len() - 1, scroll_offset);
        // Same 12pt attribution axis as macOS (group inset + 12).
        let guide_x = rect.left + sidebar_item_inset() + px(12);
        fill_rect(
            hdc,
            RECT {
                left: guide_x,
                top: sidebar_group_bottom(rect, tabbar, scroll_offset) - px(2),
                right: guide_x + px(1),
                bottom: (last.bottom - px(7))
                    .max(sidebar_group_bottom(rect, tabbar, scroll_offset) - px(2)),
            },
            steps.line,
        );
    }

    for (index, item) in tabbar.items.iter().enumerate() {
        let item_rect = sidebar_item_rect(rect, tabbar, index, scroll_offset);
        // A page highlights only while its lxapp is what the main shows.
        let selected = tabbar.group_active && tabbar.selected_index == item.index as i32;
        if selected {
            // A flat selection avoids the horizontal shadow residue that was
            // especially visible while the old and new rows repainted during
            // tab switches. The accent guide already carries active emphasis.
            fill_round_rect_aa(hdc, item_rect, px(6), steps.selected);
            let guide_x = rect.left + sidebar_item_inset() + px(12);
            fill_round_rect_aa(
                hdc,
                RECT {
                    left: guide_x - px(1),
                    top: item_rect.top + px(6),
                    right: guide_x + px(2),
                    bottom: item_rect.bottom - px(6),
                },
                2,
                accent,
            );
        } else {
            draw_step_hover(hdc, item_rect, px(6), steps, cursor);
        }

        let label_rect = RECT {
            left: item_rect.left + px(32),
            top: item_rect.top,
            right: item_rect.right - px(8),
            bottom: item_rect.bottom,
        };
        let text_color = if selected {
            palette.text_primary
        } else {
            normal
        };
        let icon_path = &item.icon_path;
        let icon_rect = centered_icon_rect(
            RECT {
                left: item_rect.left + px(8),
                top: item_rect.top,
                right: item_rect.left + px(8) + sidebar_icon_size(),
                bottom: item_rect.bottom,
            },
            sidebar_icon_size(),
        );
        let icon_tint = if selected { accent } else { normal };
        if icon_path.trim().is_empty() || !draw_tinted_icon(hdc, icon_path, icon_rect, icon_tint) {
            draw_default_app_icon(hdc, icon_rect);
        }
        draw_text(hdc, &item.text, label_rect, text_color, DT_LEFT);

        if let Some(badge) = item.badge.as_ref().filter(|badge| !badge.is_empty()) {
            draw_badge(hdc, item_rect, badge);
        } else if item.has_red_dot {
            draw_red_dot(hdc, item_rect);
        }
    }
}

fn draw_sidebar_rail(
    hdc: HDC,
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    cursor: Option<(i32, i32)>,
    scroll_offset: i32,
    viewport_bottom: i32,
) {
    let saved = unsafe { SaveDC(hdc) };
    unsafe {
        let _ = IntersectClipRect(
            hdc,
            rect.left,
            rect.top + sidebar_header_height(),
            rect.right,
            viewport_bottom,
        );
    }
    if let Some(divider) = sidebar_rail_pinned_divider_rect(rect, tabbar, scroll_offset) {
        fill_rect(hdc, divider, shell_palette().on_shell.line);
    }
    let app_rect = sidebar_rail_item_rect(rect, sidebar_group_rail_index(tabbar), scroll_offset);
    if tabbar.group_active {
        fill_round_rect_aa(hdc, app_rect, px(6), shell_palette().on_shell.selected);
    } else {
        draw_shell_hover(hdc, app_rect, px(6), cursor);
    }
    let app_icon_rect = centered_icon_rect(app_rect, sidebar_rail_icon_size());
    draw_icon_or_default(
        hdc,
        &tabbar.app_icon_path,
        app_icon_rect,
        sidebar_rail_icon_size() as u32,
    );
    if tabbar.group_active
        && tabbar.group_closable
        && rect_contains(&app_rect, cursor.unwrap_or((-1, -1)))
    {
        draw_sidebar_rail_close(hdc, app_rect);
    }

    for (index, item) in tabbar.auxiliary_items.iter().enumerate() {
        let item_rect = sidebar_rail_item_rect(
            rect,
            sidebar_auxiliary_rail_index(tabbar, index),
            scroll_offset,
        );
        if item.active {
            fill_round_rect_aa(hdc, item_rect, px(6), shell_palette().on_shell.selected);
        } else {
            draw_shell_hover(hdc, item_rect, px(6), cursor);
        }
        let icon_rect = centered_icon_rect(item_rect, sidebar_rail_icon_size());
        let drew = match item.icon_png.as_deref() {
            Some(png) => draw_icon_from_png_bytes(hdc, &item.id, png, icon_rect),
            None => draw_icon_or_default(
                hdc,
                &item.icon_path,
                icon_rect,
                sidebar_rail_icon_size() as u32,
            ),
        };
        if !drew {
            draw_default_app_icon(hdc, icon_rect);
        }
        if item.active && item.closable && rect_contains(&item_rect, cursor.unwrap_or((-1, -1))) {
            draw_sidebar_rail_close(hdc, item_rect);
        }
    }

    // The new-tab "+" stays reachable while collapsed, mirroring the expanded
    // auxiliary section (full browser environment only).
    if tabbar.show_auxiliary_add {
        let add_rect = sidebar_rail_add_rect(rect, tabbar, scroll_offset);
        draw_shell_hover(hdc, add_rect, px(8), cursor);
        draw_frame_button_glyph(hdc, GLYPH_ADD, add_rect, shell_palette().text_muted);
    }

    unsafe {
        let _ = RestoreDC(hdc, saved);
    }

    // Keep the control outside the scrolling navigation clip. It stays
    // actionable in compact desktop, where it peeks instead of pinning.
    let expand_rect = sidebar_rail_expand_rect(rect);
    draw_shell_hover(hdc, expand_rect, px(6), cursor);
    draw_design_icon_button(
        hdc,
        expand_rect,
        WindowsDesignIcon::SidebarExpand,
        shell_palette().text_muted,
        sidebar_rail_icon_size(),
    );
}

fn draw_sidebar_rail_close(hdc: HDC, item_rect: RECT) {
    let close_rect = sidebar_rail_close_rect(item_rect);
    fill_round_rect_aa(hdc, close_rect, px(6), shell_palette().control_surface);
    draw_text(
        hdc,
        GLYPH_TAB_CLOSE,
        close_rect,
        shell_palette().text_primary,
        DT_CENTER,
    );
}

/// Direct-close target overlaid on a closable collapsed-rail switcher.
pub(super) fn sidebar_rail_close_rect(item_rect: RECT) -> RECT {
    let size = px(24);
    let left = item_rect.left + (rect_width(&item_rect) - size).max(0) / 2;
    let top = item_rect.top + (rect_height(&item_rect) - size).max(0) / 2;
    normalize_rect(RECT {
        left,
        top,
        right: left + size,
        bottom: top + size,
    })
}

/// Separator between user-owned pins and live workspace switchers.
pub(super) fn sidebar_rail_pinned_divider_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
) -> Option<RECT> {
    let pinned = sidebar_pinned_count(tabbar);
    let has_open_items = !tabbar.group_target_id.trim().is_empty()
        || tabbar.auxiliary_items.len().saturating_sub(pinned) > 0;
    if pinned == 0 || !has_open_items {
        return None;
    }

    let last_pin = sidebar_rail_item_rect(rect, pinned - 1, scroll_offset);
    let first_open = sidebar_rail_item_rect(rect, pinned, scroll_offset);
    let width = px(22).min(rect_width(&rect));
    let left = rect.left + (rect_width(&rect) - width).max(0) / 2;
    let top = (last_pin.bottom + first_open.top) / 2;
    Some(normalize_rect(RECT {
        left,
        top,
        right: left + width,
        bottom: top + px(1),
    }))
}

/// The expand control reads as the first rail tile but keeps the expanded
/// collapse toggle's vertical center, so it does not jump between modes.
pub(super) fn sidebar_rail_expand_rect(rect: RECT) -> RECT {
    let cell = sidebar_rail_item_size();
    let left = rect.left + (rect_width(&rect) - cell).max(0) / 2;
    let toggle = sidebar_header_toggle_rect(rect);
    let center_y = (toggle.top + toggle.bottom) / 2;
    let mut top = center_y - cell / 2;
    let mut bottom = top + cell;
    // The tile is taller than the caption row; trim it evenly so it stays in
    // the sidebar without moving its center.
    let overflow = rect.top - top;
    if overflow > 0 {
        top += overflow;
        bottom -= overflow;
    }
    normalize_rect(RECT {
        left,
        top,
        right: left + cell,
        bottom,
    })
}

/// The new-tab "+" cell, one slot past the app icon and auxiliary items.
pub(super) fn sidebar_rail_add_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
) -> RECT {
    sidebar_rail_item_rect(rect, 1 + tabbar.auxiliary_items.len(), scroll_offset)
}

pub(super) fn sidebar_group_rail_index(tabbar: &WindowsShellTabBarLayout) -> usize {
    let pinned = sidebar_pinned_count(tabbar);
    pinned
        + tabbar
            .group_order_index
            .min(tabbar.auxiliary_items.len().saturating_sub(pinned))
}

pub(super) fn sidebar_auxiliary_rail_index(
    tabbar: &WindowsShellTabBarLayout,
    auxiliary_index: usize,
) -> usize {
    let pinned = sidebar_pinned_count(tabbar);
    if auxiliary_index < pinned {
        return auxiliary_index;
    }
    let unpinned_index = auxiliary_index - pinned;
    pinned + unpinned_index + usize::from(unpinned_index >= tabbar.group_order_index)
}

pub(super) fn sidebar_rail_item_rect(rect: RECT, index: usize, scroll_offset: i32) -> RECT {
    let cell = sidebar_rail_item_size();
    let top = rect.top
        + sidebar_header_height()
        + sidebar_item_gap()
        + index as i32 * (cell + sidebar_item_gap())
        - scroll_offset;
    let left = rect.left + (rect_width(&rect) - cell).max(0) / 2;
    normalize_rect(RECT {
        left,
        top,
        right: left + cell,
        bottom: top + cell,
    })
}

/// Chevron hit/draw rect at the trailing edge of the sidebar group header
/// row (the lxapp name).
fn sidebar_group_top(rect: RECT, tabbar: &WindowsShellTabBarLayout, scroll_offset: i32) -> i32 {
    let pinned = sidebar_pinned_count(tabbar);
    let unpinned = tabbar.auxiliary_items.len().saturating_sub(pinned);
    rect.top
        + sidebar_header_height()
        + sidebar_pinned_grid_height(rect, tabbar)
        + tabbar.group_order_index.min(unpinned) as i32
            * (sidebar_item_height() + sidebar_item_gap())
        - scroll_offset
}

pub(in crate::shell::chrome) fn sidebar_group_bottom(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
) -> i32 {
    sidebar_group_top(rect, tabbar, scroll_offset) + sidebar_item_height()
}

pub(super) fn sidebar_group_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
) -> RECT {
    normalize_rect(RECT {
        left: rect.left + sidebar_item_inset(),
        top: sidebar_group_top(rect, tabbar, scroll_offset),
        right: rect.right - sidebar_item_inset(),
        bottom: sidebar_group_bottom(rect, tabbar, scroll_offset),
    })
}

/// Whether the group header draws its disclosure chevron.
pub(in crate::shell::chrome) fn sidebar_group_shows_chevron(
    tabbar: &WindowsShellTabBarLayout,
) -> bool {
    !tabbar.items_api_hidden && !tabbar.items.is_empty()
}

/// The group title, ending at the first control that is drawn: the chevron
/// at rest, the menu (and close) while `hovered`.
pub(in crate::shell::chrome) fn sidebar_group_title_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
    hovered: bool,
) -> RECT {
    let group_rect = sidebar_group_rect(rect, tabbar, scroll_offset);
    let icon_rect = sidebar_top_level_icon_rect(group_rect, sidebar_icon_size());
    let mut visible = usize::from(sidebar_group_shows_chevron(tabbar));
    if hovered {
        visible += 1 + usize::from(tabbar.group_closable);
    }
    let right = sidebar_row_title_right(group_rect, visible);
    normalize_rect(RECT {
        left: icon_rect.right + px(8),
        top: group_rect.top,
        right,
        bottom: group_rect.bottom,
    })
}

pub(super) fn sidebar_group_chevron_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
) -> RECT {
    sidebar_row_control_rect(sidebar_group_rect(rect, tabbar, scroll_offset), 0)
}

pub(super) fn sidebar_group_close_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
) -> RECT {
    sidebar_row_control_rect(
        sidebar_group_rect(rect, tabbar, scroll_offset),
        usize::from(sidebar_group_shows_chevron(tabbar)),
    )
}

pub(super) fn sidebar_group_menu_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    scroll_offset: i32,
) -> RECT {
    sidebar_row_control_rect(
        sidebar_group_rect(rect, tabbar, scroll_offset),
        usize::from(sidebar_group_shows_chevron(tabbar)) + usize::from(tabbar.group_closable),
    )
}

/// Width the leading controls take before the action strip can start.
///
/// Only the product shell draws the app-menu button; a runner-style build has
/// none. Reserving for it regardless leaves a visibly empty slot the header
/// then refuses to use.
pub(super) fn header_leading_reserve() -> i32 {
    let app_menu = if cfg!(feature = "browser-shell") {
        top_bar_button_size()
    } else {
        0
    };
    top_bar_padding() + app_menu + sidebar_header_action_gap()
}

/// The collapse toggle: the control row's trailing slot, flush with the
/// chevron column below, so the strip reads window menu leading, sidebar
/// controls trailing (macOS order).
pub(super) fn sidebar_header_toggle_rect(sidebar_rect: RECT) -> RECT {
    let top = sidebar_rect.top + (shell_top_bar_height() - sidebar_header_action_size()).max(0) / 2;
    let right = sidebar_rect.right - sidebar_item_inset();
    normalize_rect(RECT {
        left: right - sidebar_header_action_size(),
        top,
        right,
        bottom: top + sidebar_header_action_size(),
    })
}

/// How many header actions a strip of `available` pixels can seat. The last
/// one needs no trailing gap, so the run is `n * SIZE + (n - 1) * GAP`.
///
/// `lingxia_shell::MAX_HEADER_SIDEBAR_ACTIONS` is the contract an lxapp is held
/// to at declaration time; this is what the window can actually show right now.
/// At `shell_sidebar_width()` the two agree — widening the buttons or the leading
/// controls without revisiting the limit would let an app declare an action
/// that never draws.
fn header_action_capacity(available: i32) -> usize {
    if available < sidebar_header_action_size() {
        return 0;
    }
    let stride = sidebar_header_action_size() + sidebar_header_action_gap();
    ((available + sidebar_header_action_gap()) / stride).max(0) as usize
}

/// Sidebar actions share the fixed control row with the collapse button,
/// right-aligned against it so the strip reads as two groups instead of packed
/// icons. Actions that would reach the leading buttons drop.
pub(super) fn sidebar_header_action_rects(
    sidebar_rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
) -> Vec<(String, RECT)> {
    if tabbar.header_actions.is_empty() || tabbar.collapsed || tabbar.icon_rail {
        return Vec::new();
    }
    let top = sidebar_rect.top + (shell_top_bar_height() - sidebar_header_action_size()).max(0) / 2;
    let leading_limit = sidebar_rect.left + header_leading_reserve();
    let mut right = sidebar_header_toggle_rect(sidebar_rect).left - sidebar_header_action_gap();
    // Draw the ones that fit rather than measuring the whole set and giving up
    // on it: a sidebar one icon too narrow would otherwise lose the buttons
    // that did fit, which reads as the header having lost them all.
    let shown = tabbar
        .header_actions
        .len()
        .min(header_action_capacity(right - leading_limit));
    if shown == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(shown);
    // Reverse order from the trailing edge keeps the declared left-to-right
    // reading order; an overflow drops the last declared, not the first.
    for action in tabbar.header_actions[..shown].iter().rev() {
        let left = right - sidebar_header_action_size();
        out.push((
            action.id.clone(),
            normalize_rect(RECT {
                left,
                top,
                right,
                bottom: top + sidebar_header_action_size(),
            }),
        ));
        right = left - sidebar_header_action_gap();
    }
    out
}

pub(super) fn draw_tabbar_border(hdc: HDC, rect: RECT, tabbar: &WindowsShellTabBarLayout) {
    match tabbar.position {
        WindowsShellTabBarPosition::Bottom => draw_top_border(hdc, rect, tabbar.border_color),
        WindowsShellTabBarPosition::Left => draw_right_border(hdc, rect, tabbar.border_color),
        WindowsShellTabBarPosition::Right => draw_left_border(hdc, rect, tabbar.border_color),
    }
}

pub(super) fn tab_item_rect(
    rect: RECT,
    position: WindowsShellTabBarPosition,
    count: usize,
    index: usize,
) -> RECT {
    let count_i32 = count.max(1) as i32;
    let index_i32 = index as i32;
    match position {
        WindowsShellTabBarPosition::Bottom => {
            let width = (rect_width(&rect) / count_i32).max(1);
            let left = rect.left + width * index_i32;
            RECT {
                left,
                top: rect.top,
                right: if index + 1 == count {
                    rect.right
                } else {
                    left + width
                },
                bottom: rect.bottom,
            }
        }
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right => {
            let height = (rect_height(&rect) / count_i32).max(1);
            let top = rect.top + height * index_i32;
            RECT {
                left: rect.left,
                top,
                right: rect.right,
                bottom: if index + 1 == count {
                    rect.bottom
                } else {
                    top + height
                },
            }
        }
    }
}

pub(super) fn sidebar_item_rect(
    rect: RECT,
    tabbar: &WindowsShellTabBarLayout,
    index: usize,
    scroll_offset: i32,
) -> RECT {
    let top = sidebar_group_top(rect, tabbar, scroll_offset)
        + sidebar_item_height()
        + sidebar_parent_child_gap()
        + index as i32 * (sidebar_child_item_height() + sidebar_child_item_gap());
    normalize_rect(RECT {
        left: rect.left + sidebar_item_inset() + sidebar_child_indent(),
        top,
        right: rect.right - sidebar_item_inset(),
        bottom: top + sidebar_child_item_height(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingxia_shell::MAX_HEADER_SIDEBAR_ACTIONS;

    /// Space the strip has left once the leading controls and the trailing
    /// collapse toggle took theirs.
    fn available_at(sidebar_width: i32) -> i32 {
        sidebar_width
            - sidebar_item_inset()
            - sidebar_header_action_size()
            - sidebar_header_action_gap()
            - header_leading_reserve()
    }

    /// The declaration limit is only honest if the standard sidebar can seat
    /// every action it allows. Widening the buttons or the leading controls
    /// without revisiting the limit trips this, instead of a user finding a
    /// declared action that never draws.
    #[test]
    fn the_contract_limit_fits_the_standard_sidebar() {
        assert!(
            header_action_capacity(available_at(shell_sidebar_width()))
                >= MAX_HEADER_SIDEBAR_ACTIONS,
            "the standard sidebar must seat every action the contract allows"
        );
    }

    /// Dropping the app-menu button hands its slot to the actions rather than
    /// leaving a gap where it would have been.
    #[test]
    fn the_reserve_tracks_the_buttons_that_exist() {
        let expected = if cfg!(feature = "browser-shell") {
            top_bar_padding() + top_bar_button_size() + sidebar_header_action_gap()
        } else {
            top_bar_padding() + sidebar_header_action_gap()
        };
        assert_eq!(header_leading_reserve(), expected);
    }

    #[test]
    fn the_toggle_closes_the_header_row_after_the_actions() {
        let sidebar = RECT {
            left: 0,
            top: 0,
            right: shell_sidebar_width(),
            bottom: 600,
        };
        let toggle = sidebar_header_toggle_rect(sidebar);
        assert_eq!(toggle.right, shell_sidebar_width() - sidebar_item_inset());
        assert_eq!(toggle.right - toggle.left, sidebar_header_action_size());
        // Same vertical axis as the actions it sits beside.
        let top = (shell_top_bar_height() - sidebar_header_action_size()).max(0) / 2;
        assert_eq!(toggle.top, top);
    }

    #[test]
    fn rail_expand_uses_tile_metrics_on_the_toggle_axis() {
        let rail = RECT {
            left: 0,
            top: 0,
            right: shell_sidebar_rail_width(),
            bottom: 600,
        };
        let expand = sidebar_rail_expand_rect(rail);
        let toggle = sidebar_header_toggle_rect(RECT {
            right: shell_sidebar_width(),
            ..rail
        });
        assert_eq!(expand.right - expand.left, sidebar_rail_item_size());
        assert_eq!(
            expand.left - rail.left,
            rail.right - expand.right,
            "centered in the rail"
        );
        assert_eq!(
            (expand.top + expand.bottom) / 2,
            (toggle.top + toggle.bottom) / 2
        );
        assert!(expand.top >= rail.top);
        assert!(expand.bottom <= rail.top + sidebar_header_height());
        assert!(expand.bottom <= sidebar_rail_item_rect(rail, 0, 0).top);

        // A right rail starts below the caption clearance; same row rules.
        let clear = RECT {
            top: shell_top_bar_height(),
            ..rail
        };
        let expand = sidebar_rail_expand_rect(clear);
        assert!(expand.top >= clear.top);
        assert!(expand.bottom <= sidebar_rail_item_rect(clear, 0, 0).top);
    }

    #[test]
    fn capacity_counts_one_action_at_a_time() {
        let stride = sidebar_header_action_size() + sidebar_header_action_gap();
        assert_eq!(header_action_capacity(sidebar_header_action_size() - 1), 0);
        assert_eq!(header_action_capacity(sidebar_header_action_size()), 1);
        assert_eq!(
            header_action_capacity(stride + sidebar_header_action_size()),
            2
        );
    }

    /// A strip too narrow for the whole set keeps what it can draw. Coming back
    /// empty is what made one action too many look like losing them all.
    #[test]
    fn a_narrow_strip_still_seats_what_it_can() {
        // One button's worth, so the strip is short of the contract limit
        // however that limit is later set.
        let narrow = sidebar_header_action_size();
        assert_eq!(header_action_capacity(narrow), 1);
        assert!(header_action_capacity(narrow) < MAX_HEADER_SIDEBAR_ACTIONS);
        assert_eq!(header_action_capacity(0), 0);
    }

    #[test]
    fn selected_indicator_fits_inside_the_49px_strip() {
        // iOS UIKit draws a 32pt plate on a 32pt icon well. A 36px plate at
        // icon_top=5 sat at y=-2 and the overlay clipped its top.
        let center_y = bottom_tab_icon_top() + bottom_tab_icon_size() / 2;
        let plate_top = center_y - active_indicator_size() / 2;
        let plate_bottom = center_y + active_indicator_size() / 2;
        assert!(
            plate_top >= 0,
            "indicator top {plate_top} clips the overlay"
        );
        assert!(plate_bottom <= bottom_tab_item_height());
    }
}
