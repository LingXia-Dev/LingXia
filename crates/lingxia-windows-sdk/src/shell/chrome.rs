//! Shell window chrome: chrome rect computation, product chrome drawing
//! orchestration, and hit-testing.
//!
//! Moved out of `lingxia-webview` so the webview crate stays generic; this
//! file is pure product policy registered through the
//! [`WindowsChromeRenderer`] seam.

use crate::dpi::px;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use lingxia_windows_contract::post_to_window_thread;
use lingxia_windows_contract::{
    WindowsAsidePanelTab, WindowsChromeAttachedLayout, WindowsChromeCommand, WindowsChromeHit,
    WindowsChromePanel, WindowsChromePanelLayout, WindowsChromePanelLayoutInput,
    WindowsChromeRenderer, WindowsChromeState, WindowsFrameButton, WindowsHostPanelContent,
    WindowsPanelPosition, WindowsTabCapsule, WindowsWindowLayout, aside_panel_tabs,
    set_windows_chrome_renderer,
};
use serde_json::json;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, ExcludeClipRect,
    FF_SWISS, GetTextFaceW, HDC, HFONT, HGDIOBJ, IntersectClipRect, OUT_DEFAULT_PRECIS, RestoreDC,
    SaveDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging;
use windows::core::PCWSTR;

use crate::WindowsDesignIcon;

use super::style::*;

mod aside_panel;
mod drawing;
mod floating_tab_bar;
mod icons;
mod layout;
mod native_panel;
mod notice;
mod phone_bar;
mod sidebar;
mod sidebar_peek;
mod tab_capsule;
mod tabbar_overflow;
mod top_bar;
pub(crate) use aside_panel::aside_tab_drag_source;
use aside_panel::*;
pub(super) use drawing::*;
use floating_tab_bar::*;
pub(crate) use floating_tab_bar::{floating_tabbar_overlay_rect, paint_floating_tabbar_overlay};
pub(crate) use icons::painting;
pub(super) use icons::svg_argb_premultiplied;
pub use layout::*;
pub(crate) use native_panel::terminal_tab_drag_source;
use native_panel::*;
pub(crate) use notice::paint_shell_notice;
pub(crate) use phone_bar::*;
use sidebar::*;
pub(crate) use sidebar_peek::{
    SidebarPeekLayout, SidebarShortcut, compose_sidebar_peek_pixels, is_sidebar_peek_command,
    paint_sidebar_peek, sidebar_peek_dismisses, sidebar_peek_layout, sidebar_shortcut,
    sidebar_toggle_command,
};
pub(super) use tab_capsule::TabCapsuleScreen;
pub use tab_capsule::WindowsShellTabCapsule;
pub(crate) use tab_capsule::paint_tab_capsule_overlay;
use tab_capsule::*;
pub(crate) use tabbar_overflow::*;
#[cfg(feature = "browser-runtime")]
pub use top_bar::begin_address_edit;
use top_bar::*;
pub(crate) use top_bar::{draw_frame_button_glyphs, window_frame_button_rects};

pub(in crate::shell) fn panel_footer_action_height(
    width: i32,
    footer_actions: &[WindowsShellFooterActionLayout],
) -> i32 {
    panel_footer_action_height_for_width(width, footer_actions)
}

/// More (horizontal ellipsis): the app-menu button at the leading edge.
/// Drawn as a subtle monochrome glyph so it sits cohesively in the same
/// caption row as the toggle and sidebar header actions (Arc-style) rather
/// than as a clashing full-color app icon.
pub(super) const GLYPH_APP_MENU: &str = "\u{e712}";

/// Side length of the square top-bar buttons (sidebar toggle, back/
/// forward/reload).
pub(super) fn top_bar_button_size() -> i32 {
    crate::dpi::px(26)
}

pub(super) fn top_bar_button_gap() -> i32 {
    crate::dpi::px(2)
}

pub(super) fn top_bar_padding() -> i32 {
    crate::dpi::px(6)
}

/// Maximum width of the centered URL capsule.
pub(super) fn address_capsule_max_width() -> i32 {
    crate::dpi::px(520)
}

pub(super) fn address_capsule_height() -> i32 {
    crate::dpi::px(24)
}

/// Gap between the nav-button cluster and the URL capsule.
pub(super) fn address_capsule_nav_gap() -> i32 {
    crate::dpi::px(8)
}

/// Side length of the star/pin buttons inside the URL capsule (macOS
/// address-bar parity).
pub(super) fn address_capsule_button_size() -> i32 {
    crate::dpi::px(20)
}

/// Side length of the sidebar header action buttons (settings/downloads),
/// and the gap between them.
pub(super) fn sidebar_header_action_size() -> i32 {
    crate::dpi::px(24)
}
pub(super) fn sidebar_header_action_gap() -> i32 {
    crate::dpi::px(4)
}

/// Floor of the expanded sidebar column; the user-chosen width starts here.
pub(super) fn shell_sidebar_width() -> i32 {
    crate::dpi::px(148)
}

/// The grab zone on the sidebar column's inner edge, where dragging resizes
/// the column (as on macOS). Returns the column's current width and whether
/// it docks on the left; `None` off the zone or without a side sidebar.
pub(crate) fn sidebar_resize_edge(
    state: &WindowsChromeState,
    point: (i32, i32),
) -> Option<(i32, bool)> {
    let layout = shell_layout(&state.layout)?;
    let tabbar = layout.tab_bar.as_ref()?;
    // A compact window cannot keep an expanded sidebar, so it has no width to drag.
    if tabbar.collapsed || tabbar.rail_expand_disabled || tabbar.tab_rail {
        return None;
    }
    let left = match tabbar.position {
        WindowsShellTabBarPosition::Left => true,
        WindowsShellTabBarPosition::Right => false,
        WindowsShellTabBarPosition::Bottom => return None,
    };
    let bar = chrome_rects_for_state(state, layout).tab_bar?;
    let edge = if left { bar.right } else { bar.left };
    let zone = px(4);
    if point.1 < bar.top || point.1 >= bar.bottom || (point.0 - edge).abs() > zone {
        return None;
    }
    Some((rect_width(&bar), left))
}

/// Width of the icon-only rail: `lingxia_surface::SIDEBAR_RAIL_WIDTH`, as on macOS.
pub(super) fn shell_sidebar_rail_width() -> i32 {
    crate::dpi::px(56)
}

/// Column width for a sidebar in its current state: 0 only for auto-hidden
/// legacy/full-hidden state, the rail width when collapsed to icons, else the
/// expanded width.
pub(super) fn sidebar_column_width(tabbar: &WindowsShellTabBarLayout) -> i32 {
    if tabbar.tab_rail {
        tab_rail_width()
    } else if tabbar.collapsed || tabbar.icon_rail {
        shell_sidebar_rail_width()
    } else {
        tabbar.dimension.max(shell_sidebar_width())
    }
}

/// Top-level lxapp/web rows share one vertical rhythm.
pub(super) fn sidebar_item_height() -> i32 {
    crate::dpi::px(36)
}
pub(super) fn sidebar_item_gap() -> i32 {
    crate::dpi::px(4)
}

/// Expanded lxapp children use a compact desktop rhythm; the whole 28px row
/// remains clickable even though the visual selection is deliberately quiet.
pub(super) fn sidebar_child_item_height() -> i32 {
    crate::dpi::px(28)
}
pub(super) fn sidebar_child_item_gap() -> i32 {
    crate::dpi::px(0)
}
pub(super) fn sidebar_parent_child_gap() -> i32 {
    crate::dpi::px(1)
}

/// macOS uses the same 8pt outer inset for lxapp and browser rows. Keeping
/// this shared is what makes both top-level tab types occupy one visual
/// column instead of letting browser tabs drift inward.
pub(super) fn sidebar_item_inset() -> i32 {
    crate::dpi::px(8)
}

/// Leading padding inside every top-level lxapp/web row. Their 16px icons
/// therefore share the exact same x axis (`8 + 8` from the sidebar edge).
pub(super) fn sidebar_top_level_icon_inset() -> i32 {
    crate::dpi::px(8)
}

/// Child navigation sits inside its owning lxapp group. The parent remains a
/// plain section header; only the active leaf receives a selection surface.
pub(super) fn sidebar_child_indent() -> i32 {
    crate::dpi::px(22)
}

/// Side of a sidebar row's trailing control cell (chevron, close, menu). The
/// hover circle fills the cell, so what a press hits is what lights up.
pub(super) fn sidebar_row_control_size() -> i32 {
    crate::dpi::px(20)
}

/// The `slot`-th trailing control of `row`, counted from its trailing edge:
/// inset from the row's rounded edge, vertically centred, 2 DIP apart.
pub(super) fn sidebar_row_control_rect(row: RECT, slot: usize) -> RECT {
    let size = sidebar_row_control_size();
    let right = row.right - crate::dpi::px(6) - slot as i32 * (size + crate::dpi::px(2));
    let top = row.top + (rect_height(&row) - size).max(0) / 2;
    normalize_rect(RECT {
        left: right - size,
        top,
        right,
        bottom: top + size,
    })
}

/// Trailing edge of a row title that leaves room for `visible` controls only:
/// controls that are not drawn do not truncate the title.
pub(super) fn sidebar_row_title_right(row: RECT, visible: usize) -> i32 {
    match visible {
        0 => row.right - crate::dpi::px(8),
        count => sidebar_row_control_rect(row, count - 1).left - crate::dpi::px(4),
    }
}

/// Close glyph for browser tab rows (multiplication X).
pub(super) const GLYPH_TAB_CLOSE: &str = "\u{2715}";

pub(super) fn sidebar_icon_size() -> i32 {
    crate::dpi::px(16)
}

/// One leading axis for every first-column icon in the sidebar: top-level
/// rows center their icon at item inset + icon inset + half the icon, and the
/// pinned grid and footer actions align to the same line.
pub(super) fn sidebar_icon_axis() -> i32 {
    sidebar_item_inset() + sidebar_top_level_icon_inset() + sidebar_icon_size() / 2
}

pub(super) fn sidebar_rail_item_size() -> i32 {
    crate::dpi::px(34)
}

pub(super) fn sidebar_rail_icon_size() -> i32 {
    crate::dpi::px(18)
}

pub(super) fn sidebar_tabbar_popup_width() -> i32 {
    crate::dpi::px(220)
}
pub(super) fn sidebar_tabbar_popup_padding() -> i32 {
    crate::dpi::px(8)
}
/// Corner radius of the collapsed-rail tabbar popup card; the host masks the
/// layered popup window to this same rounding.
fn sidebar_tabbar_popup_title_height() -> i32 {
    crate::dpi::px(22)
}
pub(crate) fn sidebar_tabbar_popup_radius() -> i32 {
    crate::dpi::px(10)
}
pub(crate) fn sidebar_rail_tooltip_radius() -> i32 {
    crate::dpi::px(6)
}
fn sidebar_rail_tooltip_height() -> i32 {
    crate::dpi::px(32)
}
fn sidebar_rail_tooltip_gap() -> i32 {
    crate::dpi::px(6)
}
fn sidebar_rail_tooltip_padding() -> i32 {
    crate::dpi::px(12)
}

/// Edge length of the favicon drawn on a sidebar browser-tab row.
pub(super) fn sidebar_favicon_size() -> i32 {
    crate::dpi::px(16)
}

/// Gap between a browser row's favicon and its title text.
pub(super) fn sidebar_favicon_text_gap() -> i32 {
    crate::dpi::px(8)
}

pub(super) fn footer_action_size() -> i32 {
    crate::dpi::px(30)
}

/// Footer glyphs match macOS (18 pt) and the rail's icons.
pub(super) fn footer_action_icon_size() -> i32 {
    crate::dpi::px(18)
}

pub(super) fn footer_action_gap() -> i32 {
    crate::dpi::px(4)
}

/// sidebar_icon_axis() − cell padding (8) − half icon: footer action icons
/// center on the shared first-column axis.
pub(super) fn footer_action_margin() -> i32 {
    crate::dpi::px(8)
}

pub(super) const FOOTER_ACTION_MAX_ROWS: usize = 5;

pub(super) fn browser_panel_header_padding() -> i32 {
    crate::dpi::px(8)
}
pub(super) fn browser_panel_button_size() -> i32 {
    crate::dpi::px(28)
}
pub(super) fn browser_panel_button_gap() -> i32 {
    crate::dpi::px(4)
}

pub(super) const SHELL_TEXT_POINT_SIZE: i32 = 9;

pub(super) const SHELL_TEXT_WEIGHT: i32 = 400;

/// A docked left/right aside's width; the sidebar budget subtracts it too.
pub(super) const ATTACHED_PANEL_WIDTH_DIP: i32 = 380;

pub(super) fn attached_panel_width() -> i32 {
    crate::dpi::px(ATTACHED_PANEL_WIDTH_DIP)
}

pub(super) fn attached_panel_bottom_height() -> i32 {
    crate::dpi::px(280)
}

/// Spec §3.3 minimums: 240 DIP for a left/right aside (the core admits a
/// docked slot only when 240 fits), 180 DIP for a top/bottom one.
pub(super) fn attached_panel_min_size(position: WindowsPanelPosition) -> i32 {
    match position {
        WindowsPanelPosition::Left | WindowsPanelPosition::Right => crate::dpi::px(240),
        WindowsPanelPosition::Top | WindowsPanelPosition::Bottom => crate::dpi::px(180),
    }
}

pub(super) fn attached_panel_max_size() -> i32 {
    crate::dpi::px(700)
}

pub(super) fn attached_panel_handle_size() -> i32 {
    crate::dpi::px(5)
}

pub(super) fn attached_main_min_width() -> i32 {
    crate::dpi::px(lingxia_surface::Policy::default().main_min_width as i32)
}

pub(super) fn attached_main_min_height() -> i32 {
    crate::dpi::px(240)
}

pub(super) mod command_id {
    pub(super) const TAB_BAR_CLICK: &str = "tabbar.click";
    /// The compact strip's overflow slot; opens the folded items as a menu.
    pub(super) const TAB_BAR_MORE_CLICK: &str = "tabbar.more.click";
    pub(super) const FOOTER_ACTION_CLICK: &str = "sidebar-footer-action.click";
    pub(super) const STATIC_SETTINGS_CLICK: &str = "static-settings.click";
    pub(super) const NAVIGATION_BACK: &str = "navigation.back";
    pub(super) const NAVIGATION_HOME: &str = "navigation.home";
    pub(super) const NAVIGATION_REFRESH: &str = "navigation.refresh";
    pub(super) const BROWSER_NEW_TAB: &str = "browser.new-tab";
    pub(super) const MAIN_WORKSPACE_ADD: &str = "main-workspace.add";
    pub(super) const BROWSER_TABS_CYCLE: &str = "browser.tabs.cycle";
    pub(super) const BROWSER_TAB_CLICK: &str = "browser.tab.click";
    pub(super) const BROWSER_TAB_CLOSE: &str = "browser.tab.close";
    pub(super) const SIDEBAR_AUXILIARY_CONTEXT_MENU: &str = "sidebar.auxiliary.context-menu";
    pub(super) const BROWSER_PANEL_CLOSE: &str = "browser-panel.close";
    pub(super) const BROWSER_PANEL_NAV_BACK: &str = "browser-panel.nav.back";
    pub(super) const BROWSER_PANEL_NAV_FORWARD: &str = "browser-panel.nav.forward";
    pub(super) const BROWSER_PANEL_NAV_RELOAD: &str = "browser-panel.nav.reload";
    pub(super) const ASIDE_PANEL_TAB_CLICK: &str = "aside-panel.tab.click";
    pub(super) const ASIDE_PANEL_TAB_CLOSE: &str = "aside-panel.tab.close";
    pub(super) const ASIDE_PANEL_TAB_MENU: &str = "aside-panel.tab.menu";
    pub(super) const ASIDE_PANEL_TAB_OVERFLOW: &str = "aside-panel.tab.overflow";
    pub(super) const ASIDE_PANEL_COLLAPSE: &str = "aside-panel.collapse";
    pub(super) const ASIDE_PANEL_MAXIMIZE: &str = "aside-panel.maximize";
    pub(super) const ASIDE_PANEL_NAV_BACK: &str = "aside-panel.nav.back";
    pub(super) const ASIDE_PANEL_NAV_HOME: &str = "aside-panel.nav.home";
    pub(super) const ASIDE_PANEL_NAV_REFRESH: &str = "aside-panel.nav.refresh";
    pub(super) const ASIDE_PANEL_RESTORE: &str = "aside-panel.restore";
    pub(super) const ASIDE_PANEL_TABBAR_CLICK: &str = "aside-panel.tabbar.click";
    pub(super) const ASIDE_PANEL_TABBAR_MENU: &str = "aside-panel.tabbar.menu";
    pub(super) const ASIDE_PANEL_NAV_FORWARD: &str = "aside-panel.nav.forward";
    pub(super) const ASIDE_PANEL_NAV_RELOAD: &str = "aside-panel.nav.reload";
    pub(super) const NATIVE_PANEL_TAB_CLICK: &str = "native-panel.tab.click";
    pub(super) const NATIVE_PANEL_TAB_CLOSE: &str = "native-panel.tab.close";
    pub(super) const NATIVE_PANEL_NEW_TAB: &str = "native-panel.new-tab";
    pub(super) const NATIVE_PANEL_MAXIMIZE: &str = "native-panel.maximize";
    pub(super) const NATIVE_PANEL_TAB_RENAME: &str = "native-panel.tab.rename";
    pub(super) const NATIVE_PANEL_RIGHT_CLICK: &str = "native-panel.right-click";
    pub(super) const NATIVE_PANEL_PANE_FOCUS: &str = "native-panel.pane-focus";
    pub(super) const BROWSER_NAV_BACK: &str = "browser.nav.back";
    pub(super) const BROWSER_NAV_FORWARD: &str = "browser.nav.forward";
    pub(super) const BROWSER_NAV_RELOAD: &str = "browser.nav.reload";
    pub(super) const BROWSER_ADDRESS_BAR: &str = "browser.address-bar";
    /// Payload `{id}`: the address-bar action pressed.
    pub(super) const BROWSER_ADDRESS_ACTION: &str = "browser.address-action";
    pub(super) const BROWSER_PIN_TOGGLE: &str = "browser.pin.toggle";
    pub(super) const BROWSER_PAGE_MENU: &str = "browser.page-menu";
    pub(super) const BROWSER_CLOSE: &str = "browser.close";
    pub(super) const SIDEBAR_TOGGLE: &str = "sidebar.toggle";
    /// Host-handled: opens the sidebar peek instead of reaching the runtime.
    pub(super) const SIDEBAR_PEEK: &str = "sidebar.peek";
    pub(super) const SIDEBAR_GROUP_TOGGLE: &str = "sidebar.group.toggle";
    pub(super) const SIDEBAR_ACTION: &str = "sidebar.action";
    pub(super) const SIDEBAR_SCROLL: &str = "sidebar.scroll";
    pub(super) const FOOTER_ACTION_SCROLL: &str = "sidebar-footer-action.scroll";
    pub(super) const APP_MENU_CLICK: &str = "app-menu.click";
}

#[derive(Debug, Clone)]
pub(crate) struct CollapsedSidebarTabbarPopup {
    pub(crate) anchor: RECT,
    pub(crate) popup: RECT,
    pub(crate) tabbar: WindowsShellTabBarLayout,
}

#[derive(Debug, Clone)]
pub(crate) struct CollapsedSidebarTooltip {
    pub(crate) anchor: RECT,
    pub(crate) popup: RECT,
    pub(crate) text: String,
    /// A control's label (expand, collapse, header action) waits for the
    /// system tooltip delay; rail entries name themselves at once.
    pub(crate) delayed: bool,
}

pub(super) fn chrome_command(
    id: impl Into<String>,
    payload: serde_json::Value,
) -> WindowsChromeHit {
    WindowsChromeHit::Command(WindowsChromeCommand::new(id).with_payload(payload))
}

pub(super) fn chrome_command_with_context(
    id: impl Into<String>,
    payload: serde_json::Value,
    context_id: impl Into<String>,
    context_payload: serde_json::Value,
) -> WindowsChromeHit {
    WindowsChromeHit::CommandWithContext {
        command: WindowsChromeCommand::new(id).with_payload(payload),
        context_menu: WindowsChromeCommand::new(context_id)
            .with_payload(context_payload)
            .with_screen_position(),
    }
}

/// The shell's window chrome renderer, registered into `lingxia-webview`.
struct ShellChromeRenderer;

impl WindowsChromeRenderer for ShellChromeRenderer {
    fn content_rect(&self, client: RECT, layout: &WindowsWindowLayout) -> RECT {
        let Some(layout) = shell_layout(layout) else {
            return client;
        };
        compute_chrome_rects(client, layout).content
    }

    fn bottom_tab_bar(&self, layout: &WindowsWindowLayout) -> bool {
        shell_layout(layout).is_none_or(|layout| {
            layout.tab_bar.as_ref().is_some_and(|tabbar| {
                tabbar.visible && matches!(tabbar.position, WindowsShellTabBarPosition::Bottom)
            }) || layout
                .touch_tab_bar
                .as_ref()
                .is_some_and(|tabbar| tabbar.visible && tabbar.floating)
        })
    }

    fn tab_capsule(&self, layout: &WindowsWindowLayout) -> Option<WindowsTabCapsule> {
        page_tab_capsule(layout)
    }

    fn attached_layout(
        &self,
        client: RECT,
        layout: &WindowsWindowLayout,
        panels: &[WindowsChromePanelLayoutInput],
    ) -> Option<WindowsChromeAttachedLayout> {
        let layout = shell_layout(layout)?;
        Some(compute_attached_layout(client, layout, panels))
    }

    fn paint(&self, hdc: HDC, state: &WindowsChromeState) {
        // An active inline text edit (e.g. a terminal tab rename) is a real
        // EDIT child window; the hosts do not use WS_CLIPCHILDREN, so its
        // rect is clipped out to keep chrome repaints from drawing over it.
        let saved = unsafe { SaveDC(hdc) };
        super::text_input::exclude_active_inline_edit(hdc, state.hwnd);
        if let Some(layout) = shell_layout(&state.layout) {
            sync_sidebar_surface_title_rects(state.hwnd, state.client, layout);
            draw_window_chrome(hdc, state, layout);
        } else {
            clear_sidebar_surface_title_rects(state.hwnd);
        }
        unsafe {
            let _ = RestoreDC(hdc, saved);
        }
    }

    fn paint_region(&self, hdc: HDC, state: &WindowsChromeState, invalid: RECT) {
        if paint_native_panel_region(hdc, state, invalid) {
            return;
        }
        self.paint(hdc, state);
    }

    fn hit_test(&self, state: &WindowsChromeState, point: (i32, i32)) -> Option<WindowsChromeHit> {
        let layout = shell_layout(&state.layout)?;
        chrome_hit_test(state, layout, point)
    }

    fn frame_button_rect(
        &self,
        state: &WindowsChromeState,
        button: WindowsFrameButton,
    ) -> Option<RECT> {
        window_frame_button_rects(state.client)
            .into_iter()
            .find(|(candidate, _)| *candidate == button)
            .map(|(_, rect)| rect)
    }

    fn hover_rect(&self, state: &WindowsChromeState, point: (i32, i32)) -> Option<RECT> {
        let layout = shell_layout(&state.layout)?;
        chrome_hover_rect(state, layout, point)
    }

    fn mouse_wheel(
        &self,
        state: &WindowsChromeState,
        point: (i32, i32),
        delta: i16,
    ) -> Option<WindowsChromeCommand> {
        let layout = shell_layout(&state.layout)?;
        chrome_mouse_wheel(state, layout, point, delta)
    }
}

fn sidebar_scroll_metrics(
    tabbar_rect: RECT,
    layout: &WindowsShellWindowLayout,
) -> Option<(i32, i32, i32)> {
    let tabbar = layout.tab_bar.as_ref()?;
    if !matches!(
        tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) {
        return None;
    }
    let viewport_bottom =
        sidebar_navigation_viewport_bottom(tabbar_rect, tabbar, &layout.footer_actions).clamp(
            tabbar_rect.top + sidebar_header_height(),
            tabbar_rect.bottom,
        );
    let (offset, max_offset) = clamp_sidebar_scroll(
        tabbar.main_scroll_offset,
        sidebar_content_bottom(tabbar_rect, tabbar),
        viewport_bottom,
    );
    Some((offset, max_offset, viewport_bottom))
}

fn clamp_sidebar_scroll(requested: i32, content_bottom: i32, viewport_bottom: i32) -> (i32, i32) {
    let max_offset = (content_bottom - viewport_bottom).max(0);
    (requested.clamp(0, max_offset), max_offset)
}

fn chrome_mouse_wheel(
    state: &WindowsChromeState,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
    delta: i16,
) -> Option<WindowsChromeCommand> {
    let covered_layout = covering_panel_layout(state, layout);
    let layout = covered_layout.as_ref().unwrap_or(layout);
    let rects = chrome_rects_for_state(state, layout);
    let group = layout.tab_bar.as_ref()?.group_id.clone();
    Some(
        match sidebar_wheel(state.client, &rects, layout, point, delta)? {
            SidebarWheel::FooterRow(row) => {
                WindowsChromeCommand::new(command_id::FOOTER_ACTION_SCROLL)
                    .with_payload(json!({ "group": group, "row": row }))
            }
            SidebarWheel::Scroll(offset) => WindowsChromeCommand::new(command_id::SIDEBAR_SCROLL)
                .with_payload(json!({ "group": group, "offset": offset })),
        },
    )
}

/// What one wheel notch over the sidebar moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SidebarWheel {
    FooterRow(usize),
    Scroll(i32),
}

pub(super) fn sidebar_wheel(
    client: RECT,
    rects: &ChromeRects,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
    delta: i16,
) -> Option<SidebarWheel> {
    if delta == 0 {
        return None;
    }
    let tabbar_rect = rects.tab_bar?;
    let tabbar = layout.tab_bar.as_ref()?;
    if !matches!(
        tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) || !rect_contains(&tabbar_rect, point)
    {
        return None;
    }

    let footer_action_max =
        footer_action_max_scroll_row(tabbar_rect, tabbar, &layout.footer_actions);
    let over_footer_actions = footer_action_rects(client, rects, layout)
        .iter()
        .any(|(_, rect)| rect_contains(rect, point));
    if footer_action_max > 0 && over_footer_actions {
        let current = tabbar.footer_action_scroll_row.min(footer_action_max);
        let row = if delta > 0 {
            current.saturating_sub(1)
        } else {
            (current + 1).min(footer_action_max)
        };
        return (row != current).then_some(SidebarWheel::FooterRow(row));
    }

    let (current, max_offset, viewport_bottom) = sidebar_scroll_metrics(tabbar_rect, layout)?;
    if max_offset == 0
        || point.1 < tabbar_rect.top + sidebar_header_height()
        || point.1 >= viewport_bottom
    {
        return None;
    }
    let step = sidebar_item_height() + sidebar_item_gap();
    let offset = if delta > 0 {
        current.saturating_sub(step)
    } else {
        (current + step).min(max_offset)
    };
    (offset != current).then_some(SidebarWheel::Scroll(offset))
}

/// Bounding rect of the hover-highlightable element under `point`. Mirrors
/// `chrome_hit_test`'s geometry (minus caption/frame buttons, which track
/// hover separately) so invalidation and painting agree on what lights up.
fn chrome_hover_rect(
    state: &WindowsChromeState,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
) -> Option<RECT> {
    let covered_layout = covering_panel_layout(state, layout);
    let layout = covered_layout.as_ref().unwrap_or(layout);
    let client = state.client;
    let rects = chrome_rects_for_state(state, layout);

    let controls = top_bar_controls(client, rects.top_bar, layout);
    let top_bar_buttons = [
        (!layout.suppress_window_controls)
            .then_some(controls.app_icon)
            .flatten(),
        controls.sidebar_toggle,
        controls.nav_back,
        controls.nav_forward,
        controls.nav_reload,
        controls.browser_close,
        controls.pin,
        controls.page_menu,
    ];
    for rect in top_bar_buttons
        .into_iter()
        .flatten()
        .chain(controls.actions.iter().copied())
    {
        if rect_contains(&rect, point) {
            return Some(rect);
        }
    }

    // Compact browser bar: every button lights up on hover.
    if phone_browser_bar_active(client, layout)
        && let Some(address_bar) = &layout.address_bar
    {
        let phone_rects = phone_browser_bar_rects(
            rects.phone_bar.unwrap_or(client),
            address_bar.aside,
            address_bar.dismissible,
        );
        if rect_contains(&phone_rects.bar, point) {
            let buttons = [
                Some(phone_rects.back),
                Some(phone_rects.forward),
                phone_rects.row_reload,
                phone_rects.address_reload,
                phone_rects.new_tab,
                Some(phone_rects.tabs),
                phone_rects.close,
            ];
            for rect in buttons.into_iter().flatten() {
                if rect_contains(&rect, point) {
                    return Some(rect);
                }
            }
            return None;
        }
    }

    // Aside browser toolbar: nav cluster, tab strip (titles + closes), and
    // close-all light up on hover like the top-bar buttons.
    if let Some(attached) = &state.attached {
        if let Some((_, rect)) = collapsed_aside_handle_rects(attached.main_region)
            .into_iter()
            .find(|(_, rect)| rect_contains(rect, point))
        {
            return Some(rect);
        }
        // Overlays are laid out last and drawn on top: hover tests them first,
        // as `browser_panel_hit_test` does.
        for panel in attached.panels.iter().rev() {
            if panel.host_content.is_some()
                && let Some(rect) =
                    super::terminal_panel::pane_hover_rect(&panel.panel_id, point.0, point.1)
            {
                return Some(rect);
            }
            if let Some(rect) = aside_panel_navigation_hover_rect(panel, point) {
                return Some(rect);
            }
            if let Some(rect) = aside_panel_tabbar_hover_rect(panel, point) {
                return Some(rect);
            }
            if !browser_panel_header_visible(panel)
                || !rect_contains(&browser_panel_header_rect(panel), point)
            {
                continue;
            }
            if let Some(rect) = aside_panel_maximize_rect(panel)
                && rect_contains(&rect, point)
            {
                return Some(rect);
            }
            for (_, rect) in aside_panel_nav_button_rects(panel) {
                if rect_contains(&rect, point) {
                    return Some(rect);
                }
            }
            let close_all = browser_panel_close_rect(panel);
            if rect_contains(&close_all, point) {
                return Some(close_all);
            }
            let tabs = panel_aside_tabs(panel);
            let tab_layout = aside_panel_tab_layout(panel, &tabs);
            if let Some(overflow) = tab_layout.overflow
                && rect_contains(&overflow, point)
            {
                return Some(overflow);
            }
            for (tab, rect) in tabs.iter().zip(tab_layout.rects) {
                let Some(rect) = rect else {
                    continue;
                };
                let controls = aside_panel_tab_controls(rect, tab.active, tabs.len() == 1, true);
                // The tab pill repaints with its control, or leaving through
                // the control strands the pill's hover wash.
                if let Some(close) = controls.close
                    && rect_contains(&close, point)
                {
                    return Some(row_with_control_hover_rect(rect, close));
                }
                if let Some(more) = controls.more
                    && rect_contains(&more, point)
                {
                    return Some(row_with_control_hover_rect(rect, more));
                }
                if rect_contains(&rect, point) {
                    return Some(rect);
                }
            }
            return Some(browser_panel_header_rect(panel));
        }
    }

    if !address_bar_visible(layout)
        && let (Some(navbar), Some(navbar_rect)) = (&layout.navigation_bar, rects.navigation_bar)
        && rect_contains(&navbar_rect, point)
    {
        let buttons_left = navbar_buttons_left(navbar_rect);
        if navbar.show_back_button {
            let rect = nav_button_rect(navbar_rect, buttons_left, 0);
            if rect_contains(&rect, point) {
                return Some(rect);
            }
        }
        if navbar.show_home_button {
            let index = if navbar.show_back_button { 1 } else { 0 };
            let rect = nav_button_rect(navbar_rect, buttons_left, index);
            if rect_contains(&rect, point) {
                return Some(rect);
            }
        }
        if navbar.show_refresh_button {
            let rect = nav_button_rect(navbar_rect, buttons_left, navbar.refresh_button_index());
            if rect_contains(&rect, point) {
                return Some(rect);
            }
        }
        return None;
    }

    sidebar_hover_rect(client, &rects, layout, point)
}

/// Hover target among footer actions and the sidebar column; shared with the
/// sidebar peek.
pub(super) fn sidebar_hover_rect(
    client: RECT,
    rects: &ChromeRects,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
) -> Option<RECT> {
    for (_, rect) in footer_action_rects(client, rects, layout) {
        if rect_contains(&rect, point) {
            return Some(rect);
        }
    }

    let (tabbar, tabbar_rect) = match (&layout.tab_bar, rects.tab_bar) {
        (Some(tabbar), Some(rect)) if rect_contains(&rect, point) => (tabbar, rect),
        _ => return None,
    };
    if !matches!(
        tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) {
        return None;
    }

    if tabbar.tab_rail {
        return (0..tabbar.items.len())
            .map(|slot| tab_rail_item_rect(tabbar_rect, slot, tabbar.items.len()))
            .find(|rect| rect_contains(rect, point));
    }

    if tabbar.collapsed || tabbar.icon_rail {
        let (scroll_offset, _, viewport_bottom) =
            sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom));
        let expand = sidebar_rail_expand_rect(tabbar_rect);
        if rect_contains(&expand, point) {
            return Some(expand);
        }
        if point.1 < tabbar_rect.top + sidebar_header_height() || point.1 >= viewport_bottom {
            return None;
        }
        for index in 0..=tabbar.auxiliary_items.len() {
            let rect = sidebar_rail_item_rect(tabbar_rect, index, scroll_offset);
            if rect_contains(&rect, point) {
                return Some(rect);
            }
        }
        if tabbar.show_auxiliary_add {
            let rect = sidebar_rail_add_rect(tabbar_rect, tabbar, scroll_offset);
            if rect_contains(&rect, point) {
                return Some(rect);
            }
        }
        return None;
    }

    let (scroll_offset, _, viewport_bottom) =
        sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom));
    for (_, rect) in sidebar_header_action_rects(tabbar_rect, tabbar) {
        if rect_contains(&rect, point) {
            return Some(rect);
        }
    }
    if point.1 < tabbar_rect.top + sidebar_header_height() || point.1 >= viewport_bottom {
        return None;
    }
    // Row controls are their own hover targets so moving onto one from its
    // row repaints the circle behind it.
    let mut group_controls = vec![
        sidebar_group_chevron_rect(tabbar_rect, tabbar, scroll_offset),
        sidebar_group_menu_rect(tabbar_rect, tabbar, scroll_offset),
    ];
    if tabbar.group_closable {
        group_controls.push(sidebar_group_close_rect(tabbar_rect, tabbar, scroll_offset));
    }
    // The row stays part of the hover rect while a control is hovered:
    // leaving through the control must repaint the row's wash as well.
    let group = sidebar_group_rect(tabbar_rect, tabbar, scroll_offset);
    if let Some(control) = group_controls
        .into_iter()
        .find(|control| rect_contains(control, point))
    {
        return Some(row_with_control_hover_rect(group, control));
    }
    if rect_contains(&group, point) {
        return Some(group);
    }
    if !tabbar.items_collapsed {
        for index in 0..tabbar.items.len() {
            let rect = sidebar_item_rect(tabbar_rect, tabbar, index, scroll_offset);
            if rect_contains(&rect, point) {
                return Some(rect);
            }
        }
    }
    if let Some(auxiliary) =
        sidebar_auxiliary_rects(tabbar_rect, tabbar, scroll_offset, viewport_bottom)
    {
        for (index, rect) in &auxiliary.items {
            if !rect_contains(rect, point) {
                continue;
            }
            if let Some(item) = tabbar
                .auxiliary_items
                .get(*index)
                .filter(|item| !item.pinned)
            {
                let menu = sidebar_auxiliary_menu_rect(*rect, item);
                if rect_contains(&menu, point) {
                    return Some(row_with_control_hover_rect(*rect, menu));
                }
                let close = sidebar_auxiliary_close_rect(*rect);
                if item.closable && rect_contains(&close, point) {
                    return Some(row_with_control_hover_rect(*rect, close));
                }
            }
            return Some(*rect);
        }
        if let Some(add) = auxiliary.add
            && rect_contains(&add, point)
        {
            return Some(add);
        }
    }
    None
}

pub(super) fn install() {
    set_windows_chrome_renderer(Arc::new(ShellChromeRenderer));
}

fn shell_layout(layout: &WindowsWindowLayout) -> Option<&WindowsShellWindowLayout> {
    layout.downcast_ref::<WindowsShellWindowLayout>()
}

type SidebarSurfaceTitleRects = HashMap<isize, HashMap<String, RECT>>;
static SIDEBAR_SURFACE_TITLE_RECTS: OnceLock<Mutex<SidebarSurfaceTitleRects>> = OnceLock::new();

fn sidebar_surface_title_rects() -> std::sync::MutexGuard<'static, SidebarSurfaceTitleRects> {
    SIDEBAR_SURFACE_TITLE_RECTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn clear_sidebar_surface_title_rects(hwnd: HWND) {
    sidebar_surface_title_rects().remove(&(hwnd.0 as isize));
}

fn sync_sidebar_surface_title_rects(hwnd: HWND, client: RECT, layout: &WindowsShellWindowLayout) {
    let Some(tabbar) = layout.tab_bar.as_ref().filter(|tabbar| {
        tabbar.visible
            && !tabbar.collapsed
            && !tabbar.icon_rail
            && !tabbar.tab_rail
            && matches!(
                tabbar.position,
                WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
            )
    }) else {
        clear_sidebar_surface_title_rects(hwnd);
        return;
    };
    let rects = compute_chrome_rects(client, layout);
    let Some(tabbar_rect) = rects.tab_bar else {
        clear_sidebar_surface_title_rects(hwnd);
        return;
    };
    let (scroll_offset, _, viewport_bottom) =
        sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom));
    let mut titles = HashMap::new();
    titles.insert(
        tabbar.group_target_id.clone(),
        sidebar_group_title_rect(tabbar_rect, tabbar, scroll_offset, true),
    );
    if let Some(auxiliary) =
        sidebar_auxiliary_rects(tabbar_rect, tabbar, scroll_offset, viewport_bottom)
    {
        for (index, item_rect) in auxiliary.items {
            let Some(item) = tabbar
                .auxiliary_items
                .get(index)
                .filter(|item| !item.pinned)
            else {
                continue;
            };
            let icon_rect = sidebar_top_level_icon_rect(item_rect, sidebar_favicon_size());
            titles.insert(
                item.id.clone(),
                sidebar_auxiliary_title_rect(
                    item_rect,
                    item,
                    icon_rect.right + sidebar_favicon_text_gap(),
                    true,
                ),
            );
        }
    }
    sidebar_surface_title_rects().insert(hwnd.0 as isize, titles);
}

pub(crate) fn begin_sidebar_surface_rename(
    window: isize,
    target_id: &str,
    initial_text: &str,
    on_commit: super::text_input::InlineEditCommit,
) -> bool {
    let rect = sidebar_surface_title_rects()
        .get(&window)
        .and_then(|rects| rects.get(target_id))
        .copied();
    let Some(mut rect) = rect else {
        return false;
    };
    rect.top += 7;
    rect.bottom -= 7;
    let initial = initial_text.to_string();
    post_to_window_thread(
        window,
        Box::new(move || {
            super::text_input::begin_inline_edit(
                HWND(window as *mut core::ffi::c_void),
                rect,
                &initial,
                on_commit,
            );
        }),
    )
}

pub(crate) fn shell_chrome_dirty_rects(
    client: RECT,
    old_layout: &WindowsWindowLayout,
    new_layout: &WindowsWindowLayout,
) -> Option<Vec<RECT>> {
    let old_layout = shell_layout(old_layout)?;
    let new_layout = shell_layout(new_layout)?;
    if old_layout == new_layout {
        return Some(Vec::new());
    }

    let old_rects = compute_chrome_rects(client, old_layout);
    let new_rects = compute_chrome_rects(client, new_layout);
    if old_rects.content != new_rects.content
        || old_rects.panel != new_rects.panel
        || old_rects.tab_bar != new_rects.tab_bar
        || old_layout.navigation_bar != new_layout.navigation_bar
    {
        return None;
    }

    let mut dirty = Vec::new();
    if old_layout.address_bar != new_layout.address_bar {
        push_dirty_rect(&mut dirty, new_rects.top_bar, client);
        // A phone-width browser paints its address bar (URL, nav state, tab
        // count) in the bottom bar instead of the top band.
        if phone_browser_bar_active(client, new_layout) {
            push_dirty_rect(&mut dirty, new_rects.phone_bar.unwrap_or(client), client);
        }
    }

    let tabbar_dirty = tabbar_dirty_rects(
        client,
        new_rects.tab_bar,
        old_layout.tab_bar.as_ref(),
        new_layout.tab_bar.as_ref(),
    )?;
    dirty.extend(tabbar_dirty);
    dirty.extend(footer_action_dirty_rects(
        client, &old_rects, old_layout, new_layout,
    ));

    Some(dirty)
}

fn tabbar_dirty_rects(
    client: RECT,
    tabbar_rect: Option<RECT>,
    old_tabbar: Option<&WindowsShellTabBarLayout>,
    new_tabbar: Option<&WindowsShellTabBarLayout>,
) -> Option<Vec<RECT>> {
    match (old_tabbar, new_tabbar) {
        (None, None) => Some(Vec::new()),
        (Some(_), None) | (None, Some(_)) => None,
        (Some(old_tabbar), Some(new_tabbar)) => {
            if old_tabbar == new_tabbar {
                return Some(Vec::new());
            }
            let rect = tabbar_rect?;
            if tabbar_requires_full_repaint(old_tabbar, new_tabbar) {
                return Some(vec![clip_dirty_rect(rect, client)?]);
            }

            let mut dirty = Vec::new();
            push_tabbar_selected_rects(&mut dirty, client, rect, old_tabbar, new_tabbar);
            push_sidebar_auxiliary_dirty_rects(&mut dirty, client, rect, old_tabbar, new_tabbar);
            Some(dirty)
        }
    }
}

fn tabbar_requires_full_repaint(
    old_tabbar: &WindowsShellTabBarLayout,
    new_tabbar: &WindowsShellTabBarLayout,
) -> bool {
    old_tabbar.visible != new_tabbar.visible
        || old_tabbar.position != new_tabbar.position
        || old_tabbar.dimension != new_tabbar.dimension
        || old_tabbar.capsule != new_tabbar.capsule
        || old_tabbar.app_name != new_tabbar.app_name
        || old_tabbar.group_id != new_tabbar.group_id
        || old_tabbar.group_active != new_tabbar.group_active
        || old_tabbar.group_closable != new_tabbar.group_closable
        || old_tabbar.group_order_index != new_tabbar.group_order_index
        || old_tabbar.color != new_tabbar.color
        || old_tabbar.background_color != new_tabbar.background_color
        || old_tabbar.background_transparent != new_tabbar.background_transparent
        || old_tabbar.border_color != new_tabbar.border_color
        || old_tabbar.items != new_tabbar.items
        || old_tabbar.collapsed != new_tabbar.collapsed
        || old_tabbar.icon_rail != new_tabbar.icon_rail
        || old_tabbar.tab_rail != new_tabbar.tab_rail
        || old_tabbar.rail_expand_disabled != new_tabbar.rail_expand_disabled
        || old_tabbar.items_api_hidden != new_tabbar.items_api_hidden
        || old_tabbar.items_collapsed != new_tabbar.items_collapsed
        || old_tabbar.footer_action_height != new_tabbar.footer_action_height
        || old_tabbar.main_scroll_offset != new_tabbar.main_scroll_offset
        || old_tabbar.footer_action_scroll_row != new_tabbar.footer_action_scroll_row
        || old_tabbar.show_auxiliary_add != new_tabbar.show_auxiliary_add
        || old_tabbar.header_actions != new_tabbar.header_actions
        || !same_auxiliary_row_slots(old_tabbar, new_tabbar)
}

fn same_auxiliary_row_slots(
    old_tabbar: &WindowsShellTabBarLayout,
    new_tabbar: &WindowsShellTabBarLayout,
) -> bool {
    old_tabbar.auxiliary_items.len() == new_tabbar.auxiliary_items.len()
        && old_tabbar
            .auxiliary_items
            .iter()
            .zip(&new_tabbar.auxiliary_items)
            .all(|(old_item, new_item)| {
                old_item.id == new_item.id && old_item.pinned == new_item.pinned
            })
}

fn push_tabbar_selected_rects(
    dirty: &mut Vec<RECT>,
    client: RECT,
    rect: RECT,
    old_tabbar: &WindowsShellTabBarLayout,
    new_tabbar: &WindowsShellTabBarLayout,
) {
    if old_tabbar.selected_index == new_tabbar.selected_index
        && old_tabbar.selected_color == new_tabbar.selected_color
    {
        return;
    }
    for index in [old_tabbar.selected_index, new_tabbar.selected_index] {
        if index < 0 {
            continue;
        }
        let item_rect = if matches!(
            new_tabbar.position,
            WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
        ) {
            let Some(slot) = new_tabbar.visible_slot_for_item(index) else {
                continue;
            };
            sidebar_item_rect(rect, new_tabbar, slot, new_tabbar.main_scroll_offset)
        } else {
            // A folded item paints in the "more" slot, not one of its own.
            let Some(slot) = new_tabbar.bottom_slot_for_item(index) else {
                continue;
            };
            new_tabbar.bottom_slot_rect(rect, slot)
        };
        push_dirty_rect(dirty, item_rect, client);
    }
}

fn push_sidebar_auxiliary_dirty_rects(
    dirty: &mut Vec<RECT>,
    client: RECT,
    rect: RECT,
    old_tabbar: &WindowsShellTabBarLayout,
    new_tabbar: &WindowsShellTabBarLayout,
) {
    if !matches!(
        new_tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) {
        return;
    }
    let viewport_bottom = rect.bottom - new_tabbar.footer_action_height;
    let Some(auxiliary) = sidebar_auxiliary_rects(
        rect,
        new_tabbar,
        new_tabbar.main_scroll_offset,
        viewport_bottom,
    ) else {
        return;
    };
    for (index, (old_item, new_item)) in old_tabbar
        .auxiliary_items
        .iter()
        .zip(&new_tabbar.auxiliary_items)
        .enumerate()
    {
        if old_item == new_item && old_tabbar.selected_color == new_tabbar.selected_color {
            continue;
        }
        if let Some((_, item_rect)) = auxiliary
            .items
            .iter()
            .find(|(item_index, _)| *item_index == index)
        {
            push_dirty_rect(dirty, *item_rect, client);
        }
    }
}

fn footer_action_dirty_rects(
    client: RECT,
    rects: &ChromeRects,
    old_layout: &WindowsShellWindowLayout,
    new_layout: &WindowsShellWindowLayout,
) -> Vec<RECT> {
    if old_layout.footer_actions == new_layout.footer_actions {
        return Vec::new();
    }

    let mut dirty = Vec::new();
    for (_, rect) in footer_action_rects(client, rects, old_layout)
        .into_iter()
        .chain(footer_action_rects(client, rects, new_layout))
    {
        push_dirty_rect(&mut dirty, rect, client);
    }
    dirty
}

fn push_dirty_rect(dirty: &mut Vec<RECT>, rect: RECT, client: RECT) {
    let Some(rect) = clip_dirty_rect(rect, client) else {
        return;
    };
    if !dirty.contains(&rect) {
        dirty.push(rect);
    }
}

fn clip_dirty_rect(rect: RECT, client: RECT) -> Option<RECT> {
    let rect = normalize_rect(RECT {
        left: (rect.left - 2).max(client.left),
        top: (rect.top - 2).max(client.top),
        right: (rect.right + 2).min(client.right),
        bottom: (rect.bottom + 2).min(client.bottom),
    });
    if rect_width(&rect) == 0 || rect_height(&rect) == 0 {
        None
    } else {
        Some(rect)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ChromeRects {
    /// Main/aside workspace below global shell chrome, before aside splits.
    pub(super) workspace: RECT,
    /// Main WebView viewport when no aside layout is attached.
    pub(super) content: RECT,
    /// Unsplit workspace card used by the no-aside painter/footer-action layout.
    pub(super) panel: RECT,
    pub(super) top_bar: RECT,
    pub(super) navigation_bar: Option<RECT>,
    pub(super) tab_bar: Option<RECT>,
    /// Compact browser chrome, confined to the current content workspace.
    pub(super) phone_bar: Option<RECT>,
    /// The strip a floating tab bar keeps clear, and the bar's pill inside it.
    pub(super) touch_tab_strip: Option<RECT>,
    pub(super) touch_tab_bar: Option<RECT>,
}

/// Desktop windows draw the floating workspace card under native caption
/// buttons; framed/mobile presentations are edge-to-edge.
fn is_desktop_card(layout: &WindowsShellWindowLayout) -> bool {
    layout.top_inset.max(0) == 0 && !layout.suppress_window_controls
}

/// A right-docked sidebar starts below the native caption buttons, which own
/// that corner of a desktop window.
pub(super) fn right_sidebar_caption_clearance(layout: &WindowsShellWindowLayout) -> i32 {
    if is_desktop_card(layout) {
        shell_top_bar_height()
    } else {
        0
    }
}

pub(super) fn compute_chrome_rects(client: RECT, layout: &WindowsShellWindowLayout) -> ChromeRects {
    // Reserve the device frame's status-bar strip at the very top; the nav bar +
    // content stack below it (the device frame's status-bar overlay paints the
    // strip's time/signal). 0 for un-framed windows, so the browser shell is
    // unchanged.
    let top_inset = layout.top_inset.max(0);
    let desktop_card = is_desktop_card(layout);
    let mut content = client;
    content.top += top_inset;
    let sidebar_top = content
        .top
        .max(client.top + layout.sidebar_top_inset)
        .min(client.bottom);
    let tab_bar = layout
        .tab_bar
        .as_ref()
        .filter(|tabbar| {
            tabbar.visible
                && tabbar.dimension > 0
                && (!tabbar.group_target_id.trim().is_empty()
                    || !tabbar.items.is_empty()
                    || !tabbar.auxiliary_items.is_empty()
                    || tabbar.show_auxiliary_add
                    || !tabbar.header_actions.is_empty()
                    || tabbar.footer_action_height > 0)
        })
        .map(|tabbar| match tabbar.position {
            WindowsShellTabBarPosition::Left => {
                let width = sidebar_column_width(tabbar);
                let right = (content.left + width).min(content.right);
                let rect = RECT {
                    left: content.left,
                    top: sidebar_top,
                    right,
                    bottom: content.bottom,
                };
                content.left = right;
                rect
            }
            WindowsShellTabBarPosition::Right => {
                let width = sidebar_column_width(tabbar);
                let left = (content.right - width).max(content.left);
                let rect = RECT {
                    left,
                    top: sidebar_top + right_sidebar_caption_clearance(layout),
                    right: content.right,
                    bottom: content.bottom,
                };
                content.right = left;
                rect
            }
            WindowsShellTabBarPosition::Bottom => {
                let top = (content.bottom - tabbar.dimension).max(content.top);
                let rect = RECT {
                    left: content.left,
                    top,
                    right: content.right,
                    bottom: content.bottom,
                };
                if !tabbar.background_transparent {
                    content.bottom = top;
                }
                rect
            }
        });

    // An immersive page runs under a floating bar's strip; any other keeps
    // clear of it. A tab column always takes its own width.
    let floating = layout
        .touch_tab_bar
        .as_ref()
        .filter(|tabbar| tabbar.visible && !tabbar.items.is_empty())
        .map(|tabbar| match tabbar.position {
            WindowsShellTabBarPosition::Bottom => {
                let strip = RECT {
                    top: (content.bottom - tabbar.dimension).max(content.top),
                    ..content
                };
                if !tabbar.background_transparent {
                    content.bottom = strip.top;
                }
                (strip, floating_tab_bar_rect(strip, tabbar))
            }
            WindowsShellTabBarPosition::Left => {
                let right = (content.left + tabbar.dimension).min(content.right);
                let column = RECT {
                    top: sidebar_top,
                    right,
                    ..content
                };
                content.left = right;
                (column, column)
            }
            WindowsShellTabBarPosition::Right => {
                let left = (content.right - tabbar.dimension).max(content.left);
                let column = RECT {
                    top: sidebar_top,
                    left,
                    ..content
                };
                content.right = left;
                (column, column)
            }
        });

    let side_tabbar = tab_bar.is_some()
        && matches!(
            layout.tab_bar.as_ref().map(|tabbar| tabbar.position),
            Some(WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right)
        );
    // A device-framed screen has no caption, so a sidebar alone keeps its toggle in its own header
    // row instead of reserving an empty band across the page.
    let reserve_top_bar = (side_tabbar && !layout.suppress_window_controls)
        || desktop_card
        || (address_bar_visible(layout) && !phone_browser_bar_active(client, layout));

    // The caption/address row belongs to the shell's base layer. Keep it at
    // the real top of the client so its controls line up with minimize /
    // maximize / close instead of moving down with the content card.
    let top_bar = normalize_rect(RECT {
        left: content.left,
        top: client.top + top_inset,
        right: content.right,
        bottom: if reserve_top_bar {
            (client.top + top_inset + shell_top_bar_height()).min(client.bottom)
        } else {
            client.top + top_inset
        },
    });
    if reserve_top_bar {
        content.top = top_bar.bottom.max(content.top);
    }

    // The WebView workspace is the second layer. Side and bottom clearance
    // keep the card distinct from the shell base; its top edge aligns with
    // the sidebar control row below the caption/address band.
    if desktop_card {
        content = inset_desktop_workspace(content);
    }

    // The phone-frame browser chrome docks at the screen's bottom (the macOS
    // RunnerPhoneBrowserSurface layout); the webview ends above it.
    let phone_bar = if phone_browser_bar_active(client, layout) {
        let bar = phone_browser_bar_rects(
            content,
            phone_bar_is_aside(layout),
            layout
                .address_bar
                .as_ref()
                .is_some_and(|address_bar| address_bar.dismissible),
        )
        .bar;
        content.bottom = bar.top.max(content.top);
        Some(bar)
    } else {
        None
    };

    let workspace = normalize_rect(content);
    let panel = workspace;

    let (navigation_bar, content) = split_main_navigation_bar(workspace, layout);

    ChromeRects {
        workspace,
        content: normalize_rect(content),
        panel: normalize_rect(panel),
        top_bar,
        navigation_bar: navigation_bar.map(normalize_rect),
        tab_bar: tab_bar.map(normalize_rect),
        phone_bar,
        touch_tab_strip: floating.map(|(strip, _)| strip),
        touch_tab_bar: floating.map(|(_, bar)| bar),
    }
}

fn inset_desktop_workspace(rect: RECT) -> RECT {
    normalize_rect(RECT {
        left: rect.left + shell_content_inset(),
        top: rect.top,
        right: rect.right - shell_content_inset(),
        bottom: rect.bottom - shell_content_inset(),
    })
}

/// Reserve the lxapp navigation bar inside the concrete main region. Aside
/// slots are split before this helper is applied, so their viewports never
/// inherit or sit beneath main-owned chrome.
fn split_main_navigation_bar(
    main_region: RECT,
    layout: &WindowsShellWindowLayout,
) -> (Option<RECT>, RECT) {
    let Some(navbar) = layout
        .navigation_bar
        .as_ref()
        .filter(|navbar| navbar.visible && navbar.height > 0)
    else {
        return (None, main_region);
    };
    let height = navbar.height.clamp(0, rect_height(&main_region));
    if height == 0 || rect_width(&main_region) == 0 {
        return (None, main_region);
    }
    let navigation_bar = normalize_rect(RECT {
        left: main_region.left,
        top: main_region.top,
        right: main_region.right,
        bottom: main_region.top + height,
    });
    let content = normalize_rect(RECT {
        top: navigation_bar.bottom,
        ..main_region
    });
    (Some(navigation_bar), content)
}

pub(crate) fn transparent_tabbar_overlay_rect(
    client: RECT,
    layout: &WindowsWindowLayout,
) -> Option<RECT> {
    let layout = shell_layout(layout)?;
    let tabbar = layout.tab_bar.as_ref()?;
    if !tabbar.visible
        || !tabbar.background_transparent
        || !matches!(tabbar.position, WindowsShellTabBarPosition::Bottom)
    {
        return None;
    }
    let strip = compute_chrome_rects(client, layout).tab_bar?;
    Some(tabbar.capsule.map_or(strip, |capsule| capsule.rect(strip)))
}

/// Paints an opaque bottom tab bar into a `width × height` overlay surface; false when the
/// layout has none to paint.
pub(crate) fn paint_opaque_tabbar_overlay(
    hdc: HDC,
    layout: &WindowsWindowLayout,
    width: i32,
    height: i32,
) -> bool {
    let Some(tabbar) = shell_layout(layout).and_then(|layout| layout.tab_bar.as_ref()) else {
        return false;
    };
    if !tabbar.visible
        || tabbar.background_transparent
        || !matches!(tabbar.position, WindowsShellTabBarPosition::Bottom)
    {
        return false;
    }
    let rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    draw_tab_bar(hdc, rect, tabbar, None, 0, height);
    true
}

/// The lxapp navigation bar, when one shows: the address bar owns the top bar otherwise.
pub(crate) fn navigation_bar_rect(client: RECT, layout: &WindowsWindowLayout) -> Option<RECT> {
    let layout = shell_layout(layout)?;
    layout.navigation_bar.as_ref()?;
    if address_bar_visible(layout) {
        return None;
    }
    compute_chrome_rects(client, layout).navigation_bar
}

/// Paints the navigation bar into a `width × height` overlay surface.
pub(crate) fn paint_navigation_bar_overlay(
    hdc: HDC,
    layout: &WindowsWindowLayout,
    width: i32,
    height: i32,
) {
    let Some(navbar) = shell_layout(layout).and_then(|layout| layout.navigation_bar.as_ref())
    else {
        return;
    };
    let rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    draw_navigation_bar(
        hdc,
        rect,
        [0; 4],
        false,
        navbar_buttons_left(rect),
        navbar,
        None,
    );
}

pub(crate) fn bottom_tabbar_rect(client: RECT, layout: &WindowsWindowLayout) -> Option<RECT> {
    let layout = shell_layout(layout)?;
    let tabbar = layout.tab_bar.as_ref()?;
    if !tabbar.visible || !matches!(tabbar.position, WindowsShellTabBarPosition::Bottom) {
        return None;
    }
    compute_chrome_rects(client, layout).tab_bar
}

/// Rect of the page-level navigation bar (below the status bar on framed phones
/// and below the window caption strip on desktop), when visible.
pub(crate) fn top_navbar_rect(client: RECT, layout: &WindowsWindowLayout) -> Option<RECT> {
    let layout = shell_layout(layout)?;
    compute_chrome_rects(client, layout).navigation_bar
}

pub(crate) fn collapsed_sidebar_tabbar_popup(
    client: RECT,
    layout: &WindowsWindowLayout,
    point: (i32, i32),
) -> Option<CollapsedSidebarTabbarPopup> {
    let layout = shell_layout(layout)?;
    let tabbar = layout.tab_bar.as_ref()?;
    if !matches!(
        tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) || !(tabbar.collapsed || tabbar.icon_rail)
    {
        return None;
    }
    let tabbar_rect = compute_chrome_rects(client, layout).tab_bar?;
    let (scroll_offset, _, viewport_bottom) =
        sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom));
    let hit = |anchor: RECT| {
        anchor.top >= tabbar_rect.top + sidebar_header_height()
            && anchor.bottom <= viewport_bottom
            && rect_contains(&anchor, point)
    };
    // The expanded group lists its own pages; every other lxapp row brings
    // its pages along, so hovering any of them opens the same panel (macOS
    // parity) instead of a bare name tooltip.
    let group_anchor =
        sidebar_rail_item_rect(tabbar_rect, sidebar_group_rail_index(tabbar), scroll_offset);
    let (anchor, popup_tabbar) = if !tabbar.items.is_empty() && hit(group_anchor) {
        (group_anchor, tabbar.clone())
    } else {
        tabbar
            .auxiliary_items
            .iter()
            .enumerate()
            .find_map(|(index, item)| {
                let tabs = item.tabs.as_ref()?;
                let anchor = sidebar_rail_item_rect(
                    tabbar_rect,
                    sidebar_auxiliary_rail_index(tabbar, index),
                    scroll_offset,
                );
                hit(anchor).then(|| (anchor, auxiliary_popup_tabbar(tabbar, item, tabs)))
            })?
    };
    let tabbar = &popup_tabbar;
    let (width, height) = collapsed_sidebar_tabbar_popup_size(tabbar);
    let top = anchor.top.min(client.bottom - height).max(client.top);
    let left = match tabbar.position {
        WindowsShellTabBarPosition::Left => tabbar_rect.right - 2,
        WindowsShellTabBarPosition::Right => tabbar_rect.left - width + 2,
        WindowsShellTabBarPosition::Bottom => return None,
    };
    Some(CollapsedSidebarTabbarPopup {
        anchor,
        popup: normalize_rect(RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }),
        tabbar: tabbar.clone(),
    })
}

/// Hover label for sidebar chrome: rail entries float beside the rail; the
/// expanded header's actions and collapse toggle get one under the button.
pub(crate) fn sidebar_tooltip(
    state: &WindowsChromeState,
    point: (i32, i32),
) -> Option<CollapsedSidebarTooltip> {
    let client = state.client;
    let layout = shell_layout(&state.layout)?;
    let tabbar = layout.tab_bar.as_ref()?;
    if !matches!(
        tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) {
        return None;
    }
    if tabbar.tab_rail {
        return None;
    }
    if !(tabbar.collapsed || tabbar.icon_rail) {
        return expanded_header_tooltip(state, layout, point);
    }
    let rects = compute_chrome_rects(client, layout);
    let tabbar_rect = rects.tab_bar?;
    let (scroll_offset, _, viewport_bottom) =
        sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom));
    let in_sidebar_viewport = |anchor: RECT| {
        anchor.top >= tabbar_rect.top + sidebar_header_height()
            && anchor.bottom <= viewport_bottom
            && rect_contains(&anchor, point)
    };

    let mut hovered = None;
    // The group switcher names itself only when it has no page popup to show;
    // otherwise both would fire on the same anchor.
    if tabbar.items.is_empty() {
        let anchor =
            sidebar_rail_item_rect(tabbar_rect, sidebar_group_rail_index(tabbar), scroll_offset);
        if in_sidebar_viewport(anchor) {
            hovered = Some((anchor, tabbar.app_name.as_str()));
        }
    }
    if hovered.is_none() {
        for (index, item) in tabbar.auxiliary_items.iter().enumerate() {
            let anchor = sidebar_rail_item_rect(
                tabbar_rect,
                sidebar_auxiliary_rail_index(tabbar, index),
                scroll_offset,
            );
            if in_sidebar_viewport(anchor) {
                hovered = Some((anchor, item.title.as_str()));
                break;
            }
        }
    }
    if hovered.is_none() {
        for (action_id, anchor) in sidebar_header_action_rects(tabbar_rect, tabbar) {
            if rect_contains(&anchor, point)
                && let Some(action) = tabbar
                    .header_actions
                    .iter()
                    .find(|action| action.id == action_id)
            {
                hovered = Some((anchor, action.label.as_str()));
                break;
            }
        }
    }
    let footer_text;
    if hovered.is_none()
        && let Some((anchor, text)) = hovered_footer_action(client, &rects, layout, point)
    {
        footer_text = text;
        hovered = Some((anchor, footer_text.as_str()));
    }

    let (anchor, text) = hovered?;
    beside_sidebar_tooltip(anchor, text, tabbar_rect, tabbar.position, client)
}

/// The footer action under `point` and its tooltip text.
fn hovered_footer_action(
    client: RECT,
    rects: &ChromeRects,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
) -> Option<(RECT, String)> {
    footer_action_rects(client, rects, layout)
        .into_iter()
        .find(|(_, anchor)| rect_contains(anchor, point))
        .and_then(|(id, anchor)| {
            let action = layout
                .footer_actions
                .iter()
                .find(|action| action.id == id)?;
            Some((anchor, action.tooltip_text()))
        })
}

/// A hover label beside the sidebar, vertically centered on `anchor`.
fn beside_sidebar_tooltip(
    anchor: RECT,
    text: &str,
    tabbar_rect: RECT,
    position: WindowsShellTabBarPosition,
    client: RECT,
) -> Option<CollapsedSidebarTooltip> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (width, height) = sidebar_rail_tooltip_size(text, client);
    let desired_left = match position {
        WindowsShellTabBarPosition::Left => tabbar_rect.right + sidebar_rail_tooltip_gap(),
        WindowsShellTabBarPosition::Right => tabbar_rect.left - sidebar_rail_tooltip_gap() - width,
        WindowsShellTabBarPosition::Bottom => return None,
    };
    let left = desired_left.clamp(client.left, (client.right - width).max(client.left));
    let top = ((anchor.top + anchor.bottom - height) / 2)
        .clamp(client.top, (client.bottom - height).max(client.top));
    Some(CollapsedSidebarTooltip {
        anchor,
        popup: RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        },
        text: text.to_string(),
        delayed: false,
    })
}

fn expanded_header_tooltip(
    state: &WindowsChromeState,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
) -> Option<CollapsedSidebarTooltip> {
    // Same covering rules as `chrome_hit_test`: a control the click ignores
    // gets no label either.
    if maximized_native_panel_hit(state, point).is_some() {
        return None;
    }
    let covered_layout = covering_panel_layout(state, layout);
    let layout = covered_layout.as_ref().unwrap_or(layout);
    let client = state.client;
    let tabbar = layout.tab_bar.as_ref()?;
    let rects = chrome_rects_for_state(state, layout);
    let tabbar_rect = rects.tab_bar?;
    // Footer actions draw no label, so their name opens above the entry: the
    // footer sits on the window's bottom edge.
    if let Some((anchor, text)) = hovered_footer_action(client, &rects, layout, point) {
        return tooltip_above(anchor, &text, client);
    }
    let header_action = sidebar_header_action_rects(tabbar_rect, tabbar)
        .into_iter()
        .find(|(_, anchor)| rect_contains(anchor, point))
        .and_then(|(id, anchor)| {
            let action = tabbar
                .header_actions
                .iter()
                .find(|action| action.id == id)?;
            Some((anchor, action.label.clone()))
        });
    let (anchor, text) = header_action.or_else(|| {
        let toggle = top_bar_controls(client, rects.top_bar, layout).sidebar_toggle?;
        rect_contains(&toggle, point).then(|| {
            (
                toggle,
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::SidebarCollapse),
            )
        })
    })?;
    tooltip_below(anchor, &text, client)
}

/// A hover label centered under a header button, kept inside `client`.
pub(super) fn tooltip_below(
    anchor: RECT,
    text: &str,
    client: RECT,
) -> Option<CollapsedSidebarTooltip> {
    centered_tooltip(anchor, text, client, |_| {
        anchor.bottom + sidebar_rail_tooltip_gap()
    })
}

/// Where a terminal link goes, under its row or else over it, kept inside `client`.
pub(crate) fn terminal_link_tooltip(
    row: RECT,
    text: String,
    client: RECT,
) -> CollapsedSidebarTooltip {
    let (width, height) = sidebar_rail_tooltip_size(&text, client);
    let left = row
        .left
        .clamp(client.left, (client.right - width).max(client.left));
    let below = row.bottom + sidebar_rail_tooltip_gap();
    let top = if below + height <= client.bottom {
        below
    } else {
        (row.top - sidebar_rail_tooltip_gap() - height).max(client.top)
    };
    CollapsedSidebarTooltip {
        anchor: row,
        popup: RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        },
        text,
        delayed: false,
    }
}

/// A hover label centered over a footer action, kept inside `client`.
pub(super) fn tooltip_above(
    anchor: RECT,
    text: &str,
    client: RECT,
) -> Option<CollapsedSidebarTooltip> {
    centered_tooltip(anchor, text, client, |height| {
        anchor.top - sidebar_rail_tooltip_gap() - height
    })
}

fn centered_tooltip(
    anchor: RECT,
    text: &str,
    client: RECT,
    top: impl Fn(i32) -> i32,
) -> Option<CollapsedSidebarTooltip> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (width, height) = sidebar_rail_tooltip_size(text, client);
    let left = ((anchor.left + anchor.right - width) / 2)
        .clamp(client.left, (client.right - width).max(client.left));
    let top = top(height).clamp(client.top, (client.bottom - height).max(client.top));
    Some(CollapsedSidebarTooltip {
        anchor,
        popup: RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        },
        text: text.to_string(),
        delayed: true,
    })
}

pub(super) fn sidebar_rail_tooltip_size(text: &str, client: RECT) -> (i32, i32) {
    // Hug the real Segoe string, not a 7/14 guess — that undersizes at 125%+
    // DPI and DT_END_ELLIPSIS then clips the label. Cap to the window, not 240.
    let text_width = match measure_chrome_text_width(text) {
        w if w > 0 => w,
        _ => text
            .chars()
            .map(|ch| if ch.is_ascii() { px(8) } else { px(16) })
            .sum::<i32>(),
    };
    let max_width =
        (client.right - client.left - sidebar_rail_tooltip_gap() * 2).clamp(px(72), px(480));
    let width = (text_width + sidebar_rail_tooltip_padding() * 2 + px(4)).clamp(px(72), max_width);
    (width, sidebar_rail_tooltip_height())
}

/// True on the collapsed rail's expand control, where hovering arms the peek.
pub(crate) fn rail_expand_hit(
    client: RECT,
    layout: &WindowsWindowLayout,
    point: (i32, i32),
) -> bool {
    let Some(layout) = shell_layout(layout) else {
        return false;
    };
    let Some(tabbar) = layout.tab_bar.as_ref() else {
        return false;
    };
    if !(tabbar.collapsed || tabbar.icon_rail) {
        return false;
    }
    if !matches!(
        tabbar.position,
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
    ) {
        return false;
    }
    let Some(tabbar_rect) = compute_chrome_rects(client, layout).tab_bar else {
        return false;
    };
    rect_contains(&sidebar_rail_expand_rect(tabbar_rect), point)
}

/// Title band above the popup rows. The rail suppresses the group tooltip once
/// there are pages to show, so this panel is where the switcher names itself.
fn collapsed_sidebar_popup_title_height(tabbar: &WindowsShellTabBarLayout) -> i32 {
    if tabbar.app_name.trim().is_empty() {
        0
    } else {
        sidebar_tabbar_popup_title_height()
    }
}

/// Another lxapp's pages dressed as a tab bar for the rail panel. Colors come
/// from the shell theme: the owner's declared tints belong to its own app.
fn auxiliary_popup_tabbar(
    owner: &WindowsShellTabBarLayout,
    item: &WindowsShellAuxiliaryItemLayout,
    tabs: &WindowsShellAuxiliaryTabs,
) -> WindowsShellTabBarLayout {
    let mut tabbar = owner.clone();
    tabbar.app_name = item.title.clone();
    tabbar.app_icon_path = item.icon_path.clone();
    tabbar.group_id = tabs.app_id.clone();
    tabbar.group_target_id = item.id.clone();
    tabbar.group_active = item.active;
    tabbar.items = tabs.items.clone();
    tabbar.selected_index = tabs.selected_index;
    tabbar.overflow_start_index = -1;
    tabbar.items_api_hidden = false;
    tabbar.color = shell_palette().text_muted;
    tabbar.selected_color = shell_palette().accent;
    tabbar.paint_items_background = false;
    tabbar
}

pub(crate) fn collapsed_sidebar_tabbar_popup_size(tabbar: &WindowsShellTabBarLayout) -> (i32, i32) {
    let rows = tabbar.items.len().max(1) as i32;
    (
        sidebar_tabbar_popup_width(),
        sidebar_tabbar_popup_padding() * 2
            + collapsed_sidebar_popup_title_height(tabbar)
            + rows * sidebar_child_item_height()
            + (rows - 1).max(0) * sidebar_child_item_gap(),
    )
}

pub(crate) fn collapsed_sidebar_tabbar_popup_hit(
    tabbar: &WindowsShellTabBarLayout,
    point: (i32, i32),
) -> Option<usize> {
    // Hit-test against the same tabbar variant the popup paints; the raw
    // tabbar's auxiliary items would shift row rects by the pinned-grid height.
    let popup_tabbar = collapsed_sidebar_popup_tabbar(tabbar, sidebar_tabbar_popup_width());
    let bounds = normalize_rect(RECT {
        left: 0,
        top: 0,
        right: sidebar_tabbar_popup_width(),
        bottom: collapsed_sidebar_tabbar_popup_size(&popup_tabbar).1,
    });
    let item_bounds = collapsed_sidebar_tabbar_popup_item_bounds(bounds, &popup_tabbar);
    (0..popup_tabbar.items.len()).find_map(|slot| {
        rect_contains(
            &sidebar_item_rect(item_bounds, &popup_tabbar, slot, 0),
            point,
        )
        .then_some(())
        .and_then(|_| popup_tabbar.click_index_at_slot(slot))
    })
}

pub(crate) fn collapsed_sidebar_tabbar_click_command(
    group: &str,
    index: usize,
) -> WindowsChromeCommand {
    WindowsChromeCommand::new(command_id::TAB_BAR_CLICK)
        .with_payload(json!({ "group": group, "index": index }))
}

/// The tabbar variant the popup renders: expanded first-level rows only, no
/// header actions or auxiliary section. Paint and hit-test must both use this
/// so their row geometry agrees.
fn collapsed_sidebar_popup_tabbar(
    tabbar: &WindowsShellTabBarLayout,
    width: i32,
) -> WindowsShellTabBarLayout {
    let mut popup_tabbar = tabbar.clone();
    popup_tabbar.collapsed = false;
    popup_tabbar.icon_rail = false;
    popup_tabbar.items_collapsed = false;
    popup_tabbar.dimension = width;
    popup_tabbar.header_actions.clear();
    popup_tabbar.auxiliary_items.clear();
    popup_tabbar.group_order_index = 0;
    popup_tabbar.main_scroll_offset = 0;
    popup_tabbar.show_auxiliary_add = false;
    popup_tabbar
}

pub(crate) fn paint_collapsed_sidebar_tabbar_popup(
    hdc: HDC,
    tabbar: &WindowsShellTabBarLayout,
    width: i32,
    height: i32,
) {
    let bounds = normalize_rect(RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    });
    let popup_tabbar = collapsed_sidebar_popup_tabbar(tabbar, width);
    // The host alpha-masks the layered popup to the rounded shape; fill the
    // full bounds and draw only the hairline outline here.
    fill_rect(hdc, bounds, shell_palette().overlay_background);
    let title_height = collapsed_sidebar_popup_title_height(&popup_tabbar);
    if title_height > 0 {
        draw_text(
            hdc,
            &popup_tabbar.app_name,
            RECT {
                left: bounds.left + sidebar_tabbar_popup_padding(),
                top: bounds.top + sidebar_tabbar_popup_padding(),
                right: bounds.right - sidebar_tabbar_popup_padding(),
                bottom: bounds.top + sidebar_tabbar_popup_padding() + title_height,
            },
            shell_palette().text_muted,
            DT_LEFT,
        );
    }
    draw_sidebar_items(
        hdc,
        collapsed_sidebar_tabbar_popup_item_bounds(bounds, &popup_tabbar),
        &popup_tabbar,
        shell_palette().on_overlay,
        None,
        0,
    );
    stroke_round_rect_aa(
        hdc,
        bounds,
        sidebar_tabbar_popup_radius(),
        shell_palette().on_overlay.line,
    );
}

pub(crate) fn paint_sidebar_tooltip(hdc: HDC, text: &str, width: i32, height: i32) {
    let bounds = normalize_rect(RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    });
    fill_rect(hdc, bounds, shell_palette().overlay_background);
    draw_text(
        hdc,
        text,
        RECT {
            left: sidebar_rail_tooltip_padding(),
            top: 0,
            right: width - sidebar_rail_tooltip_padding(),
            bottom: height,
        },
        shell_palette().text_primary,
        DT_LEFT | DT_NOPREFIX,
    );
    stroke_round_rect_aa(
        hdc,
        bounds,
        sidebar_rail_tooltip_radius(),
        shell_palette().on_overlay.line,
    );
}

fn collapsed_sidebar_tabbar_popup_item_bounds(
    bounds: RECT,
    tabbar: &WindowsShellTabBarLayout,
) -> RECT {
    normalize_rect(RECT {
        left: bounds.left,
        // `sidebar_item_rect` adds the normal shell/header/group offsets.
        // Cancel them so the popup's first child starts below the title band.
        top: bounds.top
            + sidebar_tabbar_popup_padding()
            + collapsed_sidebar_popup_title_height(tabbar)
            - sidebar_header_height()
            - sidebar_item_height()
            - sidebar_parent_child_gap(),
        right: bounds.right,
        bottom: bounds.bottom,
    })
}

pub(crate) struct LayeredTextRun {
    pub(crate) rect: RECT,
    pub(crate) color: u32,
    pub(crate) text: String,
    pub(crate) font_height: i32,
    pub(crate) font_weight: i32,
    /// Otherwise the text starts at the left edge.
    pub(crate) centered: bool,
}

pub(crate) fn paint_transparent_tabbar_overlay(
    hdc: HDC,
    layout: &WindowsWindowLayout,
    width: i32,
    height: i32,
) -> Vec<LayeredTextRun> {
    let Some(layout) = shell_layout(layout) else {
        return Vec::new();
    };
    let Some(tabbar) = layout.tab_bar.as_ref() else {
        return Vec::new();
    };
    if !tabbar.visible
        || !tabbar.background_transparent
        || !matches!(tabbar.position, WindowsShellTabBarPosition::Bottom)
    {
        return Vec::new();
    }
    let mut text_runs = Vec::with_capacity(tabbar.items.len());
    draw_tab_bar_with_layered_text(
        hdc,
        RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        },
        tabbar,
        None,
        0,
        height,
        &mut text_runs,
    );
    text_runs
}

fn layout_without_covered_main_chrome(
    layout: &WindowsShellWindowLayout,
) -> WindowsShellWindowLayout {
    let mut layout = layout.clone();
    layout.navigation_bar = None;
    layout.address_bar = None;
    if layout
        .tab_bar
        .as_ref()
        .is_some_and(|tabbar| matches!(tabbar.position, WindowsShellTabBarPosition::Bottom))
    {
        layout.tab_bar = None;
    }
    layout
}

fn layout_for_maximized_native_panel(
    layout: &WindowsShellWindowLayout,
) -> WindowsShellWindowLayout {
    let mut layout = layout_without_covered_main_chrome(layout);
    layout.tab_bar = None;
    layout
}

fn covering_panel_layout(
    state: &WindowsChromeState,
    layout: &WindowsShellWindowLayout,
) -> Option<WindowsShellWindowLayout> {
    let attached = state.attached.as_ref()?;
    if attached.panels.iter().any(panel_is_maximized) {
        Some(layout_for_maximized_native_panel(layout))
    } else if attached
        .panels
        .iter()
        .any(|panel| panel.overlay || panel_is_main_surface(panel))
    {
        Some(layout_without_covered_main_chrome(layout))
    } else {
        None
    }
}

fn compute_attached_layout(
    client: RECT,
    layout: &WindowsShellWindowLayout,
    panels: &[WindowsChromePanelLayoutInput],
) -> WindowsChromeAttachedLayout {
    // A docked slot the user maximized (`overlay && maximized`) keeps the
    // main's chrome and its docked room below: the main keeps its frame under
    // the overlay, like on macOS, so a restore relays out nothing in it. A
    // compact overlay never had a dock and still lets the main fill the area.
    let covered_layout = if panels
        .iter()
        .any(|panel| !panel.overlay && panel.docked && panel.maximized)
    {
        Some(layout_for_maximized_native_panel(layout))
    } else if panels
        .iter()
        .any(|panel| panel.main_surface || (panel.overlay && !panel.maximized))
    {
        Some(layout_without_covered_main_chrome(layout))
    } else {
        None
    };
    let layout = covered_layout.as_ref().unwrap_or(layout);
    let workspace = compute_chrome_rects(client, layout).workspace;
    let mut main_region = workspace;
    let mut out = Vec::new();

    let mut ordered = panels.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| attached_panel_order(left).cmp(&attached_panel_order(right)));

    if let Some(&maximized) = ordered
        .iter()
        .find(|panel| !panel.overlay && panel.docked && panel.maximized)
    {
        out.push(WindowsChromePanelLayout {
            panel_id: maximized.panel_id.clone(),
            webtag_key: maximized.webtag_key.clone(),
            rect: shell_maximized_panel_rect(main_region),
            header_rect: None,
            resize_handle: None,
            overlay: maximized.overlay,
        });
        main_region.bottom = main_region.top;
        return WindowsChromeAttachedLayout {
            main_region,
            main: main_region,
            panels: out,
        };
    }

    for &panel in &ordered {
        if panel.main_surface {
            continue;
        }
        if panel.overlay && !panel.maximized {
            let rect = shell_maximized_panel_rect(workspace);
            let header_rect = (matches!(
                panel.position,
                WindowsPanelPosition::Left | WindowsPanelPosition::Right
            ) && (panel.webtag_key.starts_with("app.lingxia.browser:")
                || !aside_panel_tabs(&panel.panel_id).is_empty()))
            .then(|| aside_panel_toolbar_rect(rect));
            out.push(WindowsChromePanelLayout {
                panel_id: panel.panel_id.clone(),
                webtag_key: panel.webtag_key.clone(),
                rect,
                header_rect,
                resize_handle: None,
                overlay: panel.overlay,
            });
            continue;
        }
        let (rect, resize_handle) = match panel.position {
            WindowsPanelPosition::Left => {
                let width = attached_panel_size(panel, main_region, attached_panel_width());
                let rect = RECT {
                    left: main_region.left,
                    top: main_region.top,
                    right: (main_region.left + width).min(main_region.right),
                    bottom: main_region.bottom,
                };
                let handle_width = attached_panel_handle_size();
                let handle = normalize_rect(RECT {
                    left: rect.right,
                    top: rect.top,
                    right: (rect.right + handle_width).min(main_region.right),
                    bottom: rect.bottom,
                });
                main_region.left = handle.right.min(main_region.right);
                (rect, Some(handle))
            }
            WindowsPanelPosition::Right => {
                let width = attached_panel_size(panel, main_region, attached_panel_width());
                let rect = RECT {
                    left: (main_region.right - width).max(main_region.left),
                    top: main_region.top,
                    right: main_region.right,
                    bottom: main_region.bottom,
                };
                let handle_width = attached_panel_handle_size();
                let handle = normalize_rect(RECT {
                    left: (rect.left - handle_width).max(main_region.left),
                    top: rect.top,
                    right: rect.left,
                    bottom: rect.bottom,
                });
                main_region.right = handle.left.max(main_region.left);
                (rect, Some(handle))
            }
            // Docked and floating share the geometry: the gutter between the
            // panel and the content shows the shell background and hosts the
            // resize handle, so the split reads as a divider — not the panel
            // covering the content. (Side panels already separate this way.)
            WindowsPanelPosition::Top => {
                let height =
                    attached_panel_size(panel, main_region, attached_panel_bottom_height());
                let rect = RECT {
                    left: main_region.left,
                    top: main_region.top,
                    right: main_region.right,
                    bottom: (main_region.top + height).min(main_region.bottom),
                };
                let handle_height = attached_panel_handle_size();
                let handle = normalize_rect(RECT {
                    left: rect.left,
                    top: rect.bottom,
                    right: rect.right,
                    bottom: (rect.bottom + handle_height).min(main_region.bottom),
                });
                main_region.top = handle.bottom.min(main_region.bottom);
                (rect, Some(handle))
            }
            WindowsPanelPosition::Bottom => {
                let height =
                    attached_panel_size(panel, main_region, attached_panel_bottom_height());
                // Docked panels split the space flat — flush with the content
                // edges, divided from the content by the gutter's hairline —
                // so both regions read as the same layer. A floating panel
                // keeps a bottom margin and draws as a rounded card instead.
                let bottom = if panel.docked {
                    main_region.bottom
                } else {
                    (main_region.bottom - shell_panel_gap()).max(main_region.top)
                };
                let rect = RECT {
                    left: main_region.left,
                    top: (bottom - height).max(main_region.top),
                    right: main_region.right,
                    bottom,
                };
                let handle_height = attached_panel_handle_size();
                let handle = normalize_rect(RECT {
                    left: rect.left,
                    top: (rect.top - handle_height).max(main_region.top),
                    right: rect.right,
                    bottom: rect.top,
                });
                main_region.bottom = handle.top.max(main_region.top);
                (rect, Some(handle))
            }
        };

        // A browser aside carries its chrome (nav cluster + tab strip +
        // close) as a toolbar row at the panel's own top, above the webview —
        // the macOS DockedBrowser layout. Side panels only: terminal asides
        // (top/bottom) keep their own native header.
        let header_rect = (matches!(
            panel.position,
            WindowsPanelPosition::Left | WindowsPanelPosition::Right
        ) && (panel.webtag_key.starts_with("app.lingxia.browser:")
            || !aside_panel_tabs(&panel.panel_id).is_empty()))
        .then(|| aside_panel_toolbar_rect(rect));

        // A maximized docked slot reserved its room above; it is drawn over
        // the whole workspace, with no resize handle, until restored.
        let (rect, resize_handle) = if panel.overlay {
            (shell_maximized_panel_rect(workspace), None)
        } else {
            (normalize_rect(rect), resize_handle)
        };
        let header_rect = header_rect.map(|_| aside_panel_toolbar_rect(rect));
        out.push(WindowsChromePanelLayout {
            panel_id: panel.panel_id.clone(),
            webtag_key: panel.webtag_key.clone(),
            rect,
            header_rect,
            resize_handle,
            overlay: panel.overlay,
        });
    }

    // A collapsed slot with content keeps a handle at its edge; the main
    // gives up that strip so the handle is never under the main's WebView.
    for (_, edge) in lingxia_windows_contract::collapsed_aside_panels() {
        match edge {
            WindowsPanelPosition::Right => main_region.right -= collapsed_aside_handle_width(),
            WindowsPanelPosition::Left => main_region.left += collapsed_aside_handle_width(),
            WindowsPanelPosition::Top | WindowsPanelPosition::Bottom => {}
        }
    }
    if let Some(&main_panel) = ordered.iter().find(|panel| panel.main_surface) {
        out.push(WindowsChromePanelLayout {
            panel_id: main_panel.panel_id.clone(),
            webtag_key: main_panel.webtag_key.clone(),
            rect: shell_maximized_panel_rect(main_region),
            header_rect: None,
            resize_handle: None,
            overlay: false,
        });
        main_region.bottom = main_region.top;
    }
    let main_region = normalize_rect(main_region);
    let (_, main) = split_main_navigation_bar(main_region, layout);
    WindowsChromeAttachedLayout {
        main_region,
        main: normalize_rect(main),
        panels: out,
    }
}

/// What the main gives up for a collapsed aside's handle. The tongue sits in
/// the workspace's own edge clearance (`shell_content_inset`, 12 DIP) flush
/// with the window edge, so the main only yields a hairline gap beside it and
/// room for the 2 DIP hover reach.
fn collapsed_aside_handle_width() -> i32 {
    px(4)
}

/// The tongue's drawn width, the same as macOS.
fn collapsed_aside_tongue_width() -> i32 {
    px(12)
}

/// The handles of collapsed aside slots, beside `main_region`: a slim tongue
/// flush with the window edge the slot docks to, its top and bottom sloped
/// (`collapsed_aside_handle_slope`), so it reads as a pull-out tab of the
/// edge itself — larger than a hairline, lighter than a card. Clicking one
/// restores the slot.
fn collapsed_aside_handle_rects(main_region: RECT) -> Vec<(String, RECT)> {
    let width = collapsed_aside_tongue_width();
    let center = (main_region.top + main_region.bottom) / 2;
    let half = px(28).min(rect_height(&main_region) / 2);
    lingxia_windows_contract::collapsed_aside_panels()
        .into_iter()
        .filter_map(|(panel_id, edge)| {
            // Flush with the window edge: past the main's yielded gap, the
            // tongue fills the workspace clearance.
            let gap = collapsed_aside_handle_width();
            let (left, right) = match edge {
                WindowsPanelPosition::Right => {
                    (main_region.right + gap, main_region.right + gap + width)
                }
                WindowsPanelPosition::Left => {
                    (main_region.left - gap - width, main_region.left - gap)
                }
                WindowsPanelPosition::Top | WindowsPanelPosition::Bottom => return None,
            };
            Some((
                panel_id,
                normalize_rect(RECT {
                    left,
                    top: center - half,
                    right,
                    bottom: center + half,
                }),
            ))
        })
        .collect()
}

/// Whether `point` (client coordinates) is on a collapsed aside's handle.
/// The tongue sits flush with the window edge, inside the host's resize
/// border, so the non-client hit test asks this first: the handle wins over
/// resizing there.
pub(crate) fn collapsed_aside_handle_hit(state: &WindowsChromeState, point: (i32, i32)) -> bool {
    state.attached.as_ref().is_some_and(|attached| {
        collapsed_aside_handle_rects(attached.main_region)
            .iter()
            .any(|(_, rect)| rect_contains(rect, point))
    })
}

/// Colors of the drag chip that follows a shell drag.
pub(crate) fn drag_ghost_colors() -> crate::drag_ghost::GhostColors {
    let pal = shell_palette();
    crate::drag_ghost::GhostColors {
        fill: pal.overlay_background,
        border: pal.on_overlay.line,
        text: pal.text_primary,
    }
}

/// Slope height of the tongue's top and bottom edges.
fn collapsed_aside_handle_slope() -> i32 {
    px(8)
}

/// The tongue polygon for a handle rect: its outer side (the window edge)
/// runs the full height, its inner side is shortened by a slope at each end.
fn collapsed_aside_handle_shape(rect: RECT, main_region: RECT) -> [(i32, i32); 4] {
    let slope = collapsed_aside_handle_slope().min(rect_height(&rect) / 2);
    if rect.left >= main_region.right {
        // Right edge: inner side is the left.
        [
            (rect.right, rect.top),
            (rect.left, rect.top + slope),
            (rect.left, rect.bottom - slope),
            (rect.right, rect.bottom),
        ]
    } else {
        [
            (rect.left, rect.top),
            (rect.right, rect.top + slope),
            (rect.right, rect.bottom - slope),
            (rect.left, rect.bottom),
        ]
    }
}

fn attached_panel_order(panel: &WindowsChromePanelLayoutInput) -> (u8, u8, u8, &str) {
    (
        // A maximized docked slot keeps its place among the docked panels, so
        // the main's region is the same as before the maximize.
        u8::from(panel.overlay && !panel.maximized),
        match panel.position {
            WindowsPanelPosition::Left | WindowsPanelPosition::Right => 0,
            WindowsPanelPosition::Top | WindowsPanelPosition::Bottom => 1,
        },
        match panel.position {
            WindowsPanelPosition::Left => 0,
            WindowsPanelPosition::Right => 1,
            WindowsPanelPosition::Top => 2,
            WindowsPanelPosition::Bottom => 3,
        },
        panel.panel_id.as_str(),
    )
}

fn attached_panel_size(
    panel: &WindowsChromePanelLayoutInput,
    content: RECT,
    default_size: i32,
) -> i32 {
    let requested = panel.requested_size.unwrap_or(default_size).max(1);
    let available = match panel.position {
        WindowsPanelPosition::Top | WindowsPanelPosition::Bottom => rect_height(&content),
        WindowsPanelPosition::Left | WindowsPanelPosition::Right => rect_width(&content),
    };
    if available <= 0 {
        return 0;
    }

    let max_with_main = match panel.position {
        WindowsPanelPosition::Top | WindowsPanelPosition::Bottom => {
            available - shell_panel_gap() - attached_main_min_height()
        }
        WindowsPanelPosition::Left | WindowsPanelPosition::Right => {
            available - shell_panel_gap() - attached_main_min_width()
        }
    };
    let max_size = if max_with_main > 0 {
        max_with_main
    } else {
        available / 2
    }
    .min(attached_panel_max_size())
    .min(available)
    .max(1);
    let min_size = attached_panel_min_size(panel.position).min(max_size);
    requested.clamp(min_size, max_size)
}

fn shell_maximized_panel_rect(content: RECT) -> RECT {
    normalize_rect(content)
}

/// Chrome rects for a concrete window state. Attached panels arbitrate the
/// workspace first; the navigation bar then occupies the top of the resulting
/// main region.
pub(super) fn chrome_rects_for_state(
    state: &WindowsChromeState,
    layout: &WindowsShellWindowLayout,
) -> ChromeRects {
    let mut rects = compute_chrome_rects(state.client, layout);
    if let Some(attached) = &state.attached {
        if attached.panels.iter().any(|panel| panel.overlay) {
            // A covering aside owns the complete workspace, including the
            // header band. Leaving the hidden main's navbar here overwrites the
            // aside tab strip and routes input back to the covered page.
            rects.navigation_bar = None;
            rects.touch_tab_strip = None;
            rects.touch_tab_bar = None;
            if layout
                .tab_bar
                .as_ref()
                .is_some_and(|tabbar| matches!(tabbar.position, WindowsShellTabBarPosition::Bottom))
            {
                rects.tab_bar = None;
            }
        } else if rects.navigation_bar.is_some() {
            rects.navigation_bar = split_main_navigation_bar(attached.main_region, layout).0;
        }
    }
    rects
}

static ASIDE_TAB_DROP_TARGETED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(crate) fn sidebar_material_rect(state: &WindowsChromeState) -> Option<RECT> {
    let layout = shell_layout(&state.layout)?;
    if !is_desktop_card(layout) || layout.tab_bar.as_ref()?.tab_rail {
        return None;
    }
    sidebar_drop_rect(state)
}

/// The sidebar column an aside tab can be dropped on, while it shows.
pub(crate) fn sidebar_drop_rect(state: &WindowsChromeState) -> Option<RECT> {
    let layout = shell_layout(&state.layout)?;
    let tabbar = layout.tab_bar.as_ref()?;
    if !tabbar.visible
        || !matches!(
            tabbar.position,
            WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
        )
    {
        return None;
    }
    chrome_rects_for_state(state, layout).tab_bar
}

/// The band along the main's trailing edge where a dragged sidebar group
/// drops into the side panel. The main's WebView covers this region, so no
/// outline is painted; the drag chip is the only feedback.
pub(crate) fn main_aside_drop_rect(state: &WindowsChromeState) -> Option<RECT> {
    let layout = shell_layout(&state.layout)?;
    let main = state
        .attached
        .as_ref()
        .map(|attached| attached.main_region)
        .unwrap_or_else(|| chrome_rects_for_state(state, layout).content);
    if rect_width(&main) <= 0 || rect_height(&main) <= 0 {
        return None;
    }
    Some(RECT {
        left: (main.right - px(72)).max(main.left),
        top: main.top,
        right: main.right,
        bottom: main.bottom,
    })
}

/// Outline the sidebar while a dragged aside tab is over it. Returns whether
/// the outline changed.
pub(crate) fn set_aside_tab_drop_targeted(targeted: bool) -> bool {
    ASIDE_TAB_DROP_TARGETED.swap(targeted, std::sync::atomic::Ordering::AcqRel) != targeted
}

pub(super) fn draw_window_chrome(
    hdc: HDC,
    state: &WindowsChromeState,
    layout: &WindowsShellWindowLayout,
) {
    let covered_layout = covering_panel_layout(state, layout);
    let layout = covered_layout.as_ref().unwrap_or(layout);
    let client = state.client;
    let rects = chrome_rects_for_state(state, layout);

    // A framed/mobile presentation has no floating workspace card: content is
    // edge-to-edge, the nav bar fuses with the status strip above and the page
    // below (square corners, no divider, flat backdrop).
    let desktop_card = is_desktop_card(layout);

    // The status strip over an edge-to-edge page is that page's floor, beside a
    // tab column the column's.
    let ground = shell_palette().window_background;
    let ground = if desktop_card || super::runtime::status_band_in(layout) {
        ground
    } else {
        layout
            .touch_tab_bar
            .as_ref()
            .or(layout.tab_bar.as_ref())
            .map_or_else(declared_page_background, |bar| {
                page_background(&bar.group_id)
            })
            .unwrap_or(ground)
    };
    fill_rect(hdc, client, ground);
    // Under a fused status strip the device frame's status-bar overlay fades
    // out with anti-aliased corners; paint the strip beneath it in the same
    // bar color so its translucent rim doesn't blend toward white and the
    // screen region's cut edge stays tone-on-tone (no jagged specks).
    if !desktop_card
        && layout.top_inset > 0
        && !address_bar_visible(layout)
        && let Some(navbar) = &layout.navigation_bar
    {
        fill_rect(
            hdc,
            RECT {
                left: client.left,
                top: client.top,
                right: client.right,
                bottom: (client.top + layout.top_inset).min(client.bottom),
            },
            navbar.background_color,
        );
    }
    draw_content_cards(hdc, state, &rects, desktop_card);
    if let (Some(tabbar), Some(column)) = (&layout.touch_tab_bar, rects.touch_tab_bar)
        && tabbar.tab_rail
    {
        draw_sidebar_tab_bar(hdc, column, tabbar, None, 0, column.bottom);
    }
    // The strip under a floating bar is page floor, not bar.
    if let (Some(tabbar), Some(strip)) = (&layout.touch_tab_bar, rects.touch_tab_strip)
        && tabbar.floating
        && !tabbar.background_transparent
    {
        fill_rect(
            hdc,
            strip,
            page_background(&tabbar.group_id).unwrap_or(shell_palette().window_background),
        );
    }
    draw_shell_top_bar(hdc, &rects);

    // The address bar owns the top bar while a browser surface is
    // presented; the lxapp navigation bar yields.
    if !address_bar_visible(layout)
        && let (Some(navbar), Some(navbar_rect)) = (&layout.navigation_bar, rects.navigation_bar)
    {
        let buttons_left = navbar_buttons_left(navbar_rect);
        // The band rounds against its own card: the main region when asides
        // split the workspace into individual cards.
        let silhouette = state
            .attached
            .as_ref()
            .map(|attached| attached.main_region)
            .unwrap_or(rects.workspace);
        let corner_radii = if desktop_card {
            workspace_corner_radii(navbar_rect, silhouette, shell_content_radius())
        } else {
            [0; 4]
        };
        draw_navigation_bar(
            hdc,
            navbar_rect,
            corner_radii,
            desktop_card,
            buttons_left,
            navbar,
            state.cursor,
        );
    }
    if let (Some(tabbar), Some(tabbar_rect)) = (&layout.tab_bar, rects.tab_bar) {
        let (scroll_offset, _, viewport_bottom) =
            sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom));
        draw_tab_bar(
            hdc,
            tabbar_rect,
            tabbar,
            state.cursor,
            scroll_offset,
            viewport_bottom,
        );
        if ASIDE_TAB_DROP_TARGETED.load(std::sync::atomic::Ordering::Acquire)
            && sidebar_scroll_metrics(tabbar_rect, layout).is_some()
        {
            stroke_round_rect_aa(
                hdc,
                inset_rect(tabbar_rect, px(4), px(4)),
                px(8),
                shell_palette().accent,
            );
        }
    }
    // After the top bar and the sidebar, whose fills reach the cards.
    if desktop_card {
        draw_page_card_edges(hdc, state, &rects);
    }
    // Global window/address controls remain in the shell-owned top strip;
    // the lxapp navigation bar above is confined to the main region below it.
    draw_top_bar_controls(hdc, state, &rects, layout);
    if phone_browser_bar_active(state.client, layout) {
        draw_phone_browser_bar(hdc, state, layout, rects.phone_bar.unwrap_or(client));
    }
    draw_footer_actions(hdc, client, &rects, layout, state.cursor);
    draw_maximized_native_panels(hdc, state);
    // A device-framed window's caption lives on the simulator toolbar, not the
    // shell screen.
    if !layout.suppress_window_controls {
        draw_window_frame_buttons(hdc, state);
    }
}

fn paint_native_panel_region(hdc: HDC, state: &WindowsChromeState, invalid: RECT) -> bool {
    if rect_width(&invalid) == 0 || rect_height(&invalid) == 0 {
        return false;
    }
    let Some(attached) = &state.attached else {
        return false;
    };
    let Some(panel) = attached.panels.iter().find(|panel| {
        panel.host_content.is_some()
            && rect_contains_rect(&panel.rect, &invalid)
            && rects_intersect(&panel.rect, &invalid)
    }) else {
        return false;
    };
    // The card is not opaque over its whole rect (translucent shadow rings,
    // anti-aliased arcs): restore the workspace backdrop first so repeated
    // panel-only repaints stay idempotent instead of compounding blends into
    // ever-darker, ever-squarer corners. The DC is already clipped to
    // `invalid`.
    fill_rect(hdc, panel.rect, shell_palette().window_background);
    draw_native_panel_content(hdc, state.hwnd, state.client, panel, state.cursor);
    true
}

pub(super) fn chrome_hit_test(
    state: &WindowsChromeState,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
) -> Option<WindowsChromeHit> {
    let covered_layout = covering_panel_layout(state, layout);
    let layout = covered_layout.as_ref().unwrap_or(layout);
    let client = state.client;
    let rects = chrome_rects_for_state(state, layout);

    if let (Some(tabbar), Some(bar)) = (&layout.touch_tab_bar, rects.touch_tab_bar)
        && rect_contains(&bar, point)
    {
        let index = if tabbar.tab_rail {
            (0..tabbar.items.len())
                .find(|slot| {
                    rect_contains(&tab_rail_item_rect(bar, *slot, tabbar.items.len()), point)
                })
                .and_then(|slot| tabbar.click_index_at_slot(slot))
        } else {
            floating_tab_index_at(bar, tabbar, point)
        };
        return Some(match index {
            Some(index) => chrome_command(
                command_id::TAB_BAR_CLICK,
                json!({ "group": tabbar.group_id, "index": index }),
            ),
            None => WindowsChromeHit::Chrome,
        });
    }

    // Device-framed screens have no shell caption / app-menu (the simulator
    // toolbar owns them), so skip those hit regions entirely.
    if !layout.suppress_window_controls
        && let Some((button, _)) = window_frame_button_rects(client)
            .into_iter()
            .find(|(_, rect)| rect_contains(rect, point))
    {
        return Some(WindowsChromeHit::FrameButton(button));
    }

    if let Some(hit) = maximized_native_panel_hit(state, point) {
        return Some(hit);
    }

    let controls = top_bar_controls(client, rects.top_bar, layout);
    if !layout.suppress_window_controls
        && let Some(app_icon) = controls.app_icon
        && rect_contains(&app_icon, point)
    {
        // Carries the click's screen position so the runtime can anchor the
        // About/Exit popup menu under the icon.
        return Some(WindowsChromeHit::Command(
            WindowsChromeCommand::new(command_id::APP_MENU_CLICK).with_screen_position(),
        ));
    }
    if let Some(toggle) = controls.sidebar_toggle
        && rect_contains(&toggle, point)
    {
        return Some(chrome_command(command_id::SIDEBAR_TOGGLE, json!({})));
    }
    // The phone browser bar owns its bottom card; every element maps to the
    // same browser commands the top bar uses.
    if phone_browser_bar_active(client, layout)
        && let Some(address_bar) = &layout.address_bar
    {
        let phone_rects = phone_browser_bar_rects(
            rects.phone_bar.unwrap_or(client),
            address_bar.aside,
            address_bar.dismissible,
        );
        if rect_contains(&phone_rects.bar, point) {
            if rect_contains(&phone_rects.back, point) {
                return Some(chrome_command(command_id::BROWSER_NAV_BACK, json!({})));
            }
            if rect_contains(&phone_rects.forward, point) {
                return Some(chrome_command(command_id::BROWSER_NAV_FORWARD, json!({})));
            }
            if phone_rects
                .row_reload
                .or(phone_rects.address_reload)
                .is_some_and(|reload| rect_contains(&reload, point))
            {
                return Some(chrome_command(command_id::BROWSER_NAV_RELOAD, json!({})));
            }
            if phone_rects
                .new_tab
                .is_some_and(|new_tab| rect_contains(&new_tab, point))
            {
                return Some(chrome_command(command_id::BROWSER_NEW_TAB, json!({})));
            }
            if rect_contains(&phone_rects.tabs, point) {
                return Some(WindowsChromeHit::Command(
                    WindowsChromeCommand::new(command_id::BROWSER_TABS_CYCLE)
                        .with_payload(json!({}))
                        .with_screen_position(),
                ));
            }
            if phone_rects
                .close
                .is_some_and(|close| rect_contains(&close, point))
            {
                return Some(chrome_command(command_id::BROWSER_CLOSE, json!({})));
            }
            if phone_rects
                .address
                .is_some_and(|address| rect_contains(&address, point))
            {
                return Some(chrome_command(command_id::BROWSER_ADDRESS_BAR, json!({})));
            }
            return Some(WindowsChromeHit::Chrome);
        }
    }

    if let Some(back) = controls.nav_back
        && rect_contains(&back, point)
    {
        return Some(chrome_command(command_id::BROWSER_NAV_BACK, json!({})));
    }
    if let Some(forward) = controls.nav_forward
        && rect_contains(&forward, point)
    {
        return Some(chrome_command(command_id::BROWSER_NAV_FORWARD, json!({})));
    }
    if let Some(reload) = controls.nav_reload
        && rect_contains(&reload, point)
    {
        return Some(chrome_command(command_id::BROWSER_NAV_RELOAD, json!({})));
    }
    // The action and pin buttons sit inside the address capsule, so they must
    // win the hit-test over the address edit.
    if let Some(address_bar) = &layout.address_bar
        && let Some(action) = controls
            .actions
            .iter()
            .zip(&address_bar.actions)
            .find_map(|(rect, action)| rect_contains(rect, point).then_some(action))
    {
        return Some(chrome_command(
            command_id::BROWSER_ADDRESS_ACTION,
            json!({ "id": action.id }),
        ));
    }
    if let Some(pin) = controls.pin
        && rect_contains(&pin, point)
    {
        return Some(chrome_command(command_id::BROWSER_PIN_TOGGLE, json!({})));
    }
    if !layout
        .address_bar
        .as_ref()
        .is_some_and(|address_bar| address_bar.aside)
        && let Some(address) = controls.address
        && rect_contains(&address, point)
    {
        return Some(chrome_command(command_id::BROWSER_ADDRESS_BAR, json!({})));
    }
    if let Some(page_menu) = controls.page_menu
        && rect_contains(&page_menu, point)
    {
        return Some(WindowsChromeHit::Command(
            WindowsChromeCommand::new(command_id::BROWSER_PAGE_MENU).with_screen_position(),
        ));
    }
    if let Some(close) = controls.browser_close
        && rect_contains(&close, point)
    {
        return Some(chrome_command(command_id::BROWSER_CLOSE, json!({})));
    }

    if !address_bar_visible(layout)
        && let (Some(navbar), Some(navbar_rect)) = (&layout.navigation_bar, rects.navigation_bar)
        && rect_contains(&navbar_rect, point)
    {
        let buttons_left = navbar_buttons_left(navbar_rect);
        if navbar.show_back_button
            && rect_contains(&nav_button_rect(navbar_rect, buttons_left, 0), point)
        {
            return Some(chrome_command(command_id::NAVIGATION_BACK, json!({})));
        }
        let home_index = if navbar.show_back_button { 1 } else { 0 };
        if navbar.show_home_button
            && rect_contains(
                &nav_button_rect(navbar_rect, buttons_left, home_index),
                point,
            )
        {
            return Some(chrome_command(command_id::NAVIGATION_HOME, json!({})));
        }
        if navbar.show_refresh_button
            && rect_contains(
                &nav_button_rect(navbar_rect, buttons_left, navbar.refresh_button_index()),
                point,
            )
        {
            return Some(chrome_command(command_id::NAVIGATION_REFRESH, json!({})));
        }
        return Some(WindowsChromeHit::Caption);
    }

    if let Some(attached) = &state.attached {
        for (panel_id, rect) in collapsed_aside_handle_rects(attached.main_region) {
            if rect_contains(&rect, point) {
                return Some(chrome_command(
                    command_id::ASIDE_PANEL_RESTORE,
                    json!({ "panel_id": panel_id }),
                ));
            }
        }
    }
    if let Some(hit) = browser_panel_hit_test(state, point) {
        return Some(hit);
    }

    if let Some(hit) = sidebar_hit_test(client, &rects, layout, point) {
        return Some(hit);
    }

    if let Some(hit) = native_panel_hit(state, point) {
        return Some(hit);
    }

    if rect_contains(&rects.top_bar, point) {
        return Some(WindowsChromeHit::Caption);
    }

    None
}

/// Footer actions and the tab bar / sidebar column. Shared with the sidebar
/// peek, which hit-tests a synthesized expanded layout in its own coordinates.
pub(super) fn sidebar_hit_test(
    client: RECT,
    rects: &ChromeRects,
    layout: &WindowsShellWindowLayout,
    point: (i32, i32),
) -> Option<WindowsChromeHit> {
    for (panel_id, rect) in footer_action_rects(client, rects, layout) {
        let action = layout
            .footer_actions
            .iter()
            .find(|item| item.id == panel_id);
        if action.is_some_and(|item| !item.disabled) && rect_contains(&rect, point) {
            let command = match action.map(|item| &item.source) {
                Some(WindowsShellSidebarActionSource::StaticSettings(_)) => {
                    command_id::STATIC_SETTINGS_CLICK
                }
                _ => command_id::FOOTER_ACTION_CLICK,
            };
            return Some(chrome_command(
                command,
                json!({
                    "generation": action.map(|item| item.generation).unwrap_or_default(),
                    "panel_id": panel_id,
                }),
            ));
        }
    }

    if let (Some(tabbar), Some(tabbar_rect)) = (&layout.tab_bar, rects.tab_bar)
        && rect_contains(&tabbar_rect, point)
    {
        if tabbar.tab_rail {
            for slot in 0..tabbar.items.len() {
                if rect_contains(
                    &tab_rail_item_rect(tabbar_rect, slot, tabbar.items.len()),
                    point,
                ) && let Some(index) = tabbar.click_index_at_slot(slot)
                {
                    return Some(chrome_command(
                        command_id::TAB_BAR_CLICK,
                        json!({ "group": tabbar.group_id, "index": index }),
                    ));
                }
            }
            return Some(WindowsChromeHit::Chrome);
        }
        let sidebar = matches!(
            tabbar.position,
            WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right
        );
        let (scroll_offset, _, viewport_bottom) = if sidebar {
            sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom))
        } else {
            (0, 0, tabbar_rect.bottom)
        };
        let in_sidebar_viewport =
            point.1 >= tabbar_rect.top + sidebar_header_height() && point.1 < viewport_bottom;
        if sidebar {
            // Header actions remain interactive, while every unused pixel in
            // the sidebar's caption strip must behave like a native caption.
            // Treating the whole tab-bar column as client chrome made the most
            // obvious Arc-style drag affordance inert.
            for (action_id, action_rect) in sidebar_header_action_rects(tabbar_rect, tabbar) {
                let action = tabbar
                    .header_actions
                    .iter()
                    .find(|action| action.id == action_id);
                if action.is_some_and(|action| !action.disabled)
                    && rect_contains(&action_rect, point)
                {
                    let command = match action.map(|item| &item.source) {
                        Some(WindowsShellSidebarActionSource::StaticSettings(_)) => {
                            command_id::STATIC_SETTINGS_CLICK
                        }
                        _ => command_id::SIDEBAR_ACTION,
                    };
                    return Some(chrome_command(
                        command,
                        json!({
                            "generation": action.map(|item| item.generation).unwrap_or_default(),
                            "action_id": action_id,
                            "panel_id": action_id,
                        }),
                    ));
                }
            }
            if (tabbar.collapsed || tabbar.icon_rail)
                && rect_contains(&sidebar_rail_expand_rect(tabbar_rect), point)
            {
                // Compact cannot pin an expanded sidebar; the click peeks instead.
                let command = if tabbar.rail_expand_disabled {
                    command_id::SIDEBAR_PEEK
                } else {
                    command_id::SIDEBAR_TOGGLE
                };
                return Some(chrome_command(command, json!({})));
            }
            if sidebar_caption_contains(tabbar_rect, point) {
                return Some(WindowsChromeHit::Caption);
            }
        }
        if sidebar && (tabbar.collapsed || tabbar.icon_rail) {
            let group_rect = sidebar_rail_item_rect(
                tabbar_rect,
                sidebar_group_rail_index(tabbar),
                scroll_offset,
            );
            if in_sidebar_viewport
                && tabbar.group_active
                && tabbar.group_closable
                && rect_contains(&sidebar_rail_close_rect(group_rect), point)
            {
                return Some(chrome_command(
                    command_id::BROWSER_TAB_CLOSE,
                    json!({ "tab_id": tabbar.group_target_id.clone() }),
                ));
            }
            if in_sidebar_viewport && rect_contains(&group_rect, point) {
                let payload = json!({ "tab_id": tabbar.group_target_id.clone() });
                return Some(chrome_command_with_context(
                    command_id::BROWSER_TAB_CLICK,
                    payload.clone(),
                    command_id::SIDEBAR_AUXILIARY_CONTEXT_MENU,
                    payload,
                ));
            }
            for (index, item) in tabbar.auxiliary_items.iter().enumerate() {
                let item_rect = sidebar_rail_item_rect(
                    tabbar_rect,
                    sidebar_auxiliary_rail_index(tabbar, index),
                    scroll_offset,
                );
                if in_sidebar_viewport
                    && item.active
                    && item.closable
                    && rect_contains(&sidebar_rail_close_rect(item_rect), point)
                {
                    return Some(chrome_command(
                        command_id::BROWSER_TAB_CLOSE,
                        json!({ "tab_id": item.id.clone() }),
                    ));
                }
                if in_sidebar_viewport && rect_contains(&item_rect, point) {
                    let payload = json!({ "tab_id": item.id.clone() });
                    return Some(chrome_command_with_context(
                        command_id::BROWSER_TAB_CLICK,
                        payload.clone(),
                        command_id::SIDEBAR_AUXILIARY_CONTEXT_MENU,
                        payload,
                    ));
                }
            }
            if in_sidebar_viewport
                && tabbar.show_auxiliary_add
                && rect_contains(
                    &sidebar_rail_add_rect(tabbar_rect, tabbar, scroll_offset),
                    point,
                )
            {
                return Some(chrome_command(command_id::MAIN_WORKSPACE_ADD, json!({})));
            }
            return Some(WindowsChromeHit::Chrome);
        }
        if sidebar {
            if in_sidebar_viewport
                && rect_contains(
                    &sidebar_group_menu_rect(tabbar_rect, tabbar, scroll_offset),
                    point,
                )
            {
                let payload = json!({ "tab_id": tabbar.group_target_id.clone() });
                return Some(WindowsChromeHit::Command(
                    WindowsChromeCommand::new(command_id::SIDEBAR_AUXILIARY_CONTEXT_MENU)
                        .with_payload(payload)
                        .with_screen_position(),
                ));
            }
            if in_sidebar_viewport
                && tabbar.group_closable
                && rect_contains(
                    &sidebar_group_close_rect(tabbar_rect, tabbar, scroll_offset),
                    point,
                )
            {
                return Some(chrome_command(
                    command_id::BROWSER_TAB_CLOSE,
                    json!({ "tab_id": tabbar.group_target_id.clone() }),
                ));
            }
            if in_sidebar_viewport
                && !tabbar.items_api_hidden
                && !tabbar.items.is_empty()
                && rect_contains(
                    &sidebar_group_chevron_rect(tabbar_rect, tabbar, scroll_offset),
                    point,
                )
            {
                return Some(chrome_command(
                    command_id::SIDEBAR_GROUP_TOGGLE,
                    json!({ "group": tabbar.group_id.clone() }),
                ));
            }
            if in_sidebar_viewport
                && rect_contains(
                    &sidebar_group_rect(tabbar_rect, tabbar, scroll_offset),
                    point,
                )
            {
                // Same as macOS: the active lxapp's header toggles its page
                // list. Re-sending BROWSER_TAB_CLICK is a no-op and made the
                // chevron look broken when the hit landed on the name row.
                // A right-click opens the row menu either way, as on the "⋮".
                let payload = json!({ "tab_id": tabbar.group_target_id.clone() });
                if tabbar.group_active && !tabbar.items_api_hidden && !tabbar.items.is_empty() {
                    return Some(chrome_command_with_context(
                        command_id::SIDEBAR_GROUP_TOGGLE,
                        json!({ "group": tabbar.group_id.clone() }),
                        command_id::SIDEBAR_AUXILIARY_CONTEXT_MENU,
                        payload,
                    ));
                }
                return Some(chrome_command_with_context(
                    command_id::BROWSER_TAB_CLICK,
                    payload.clone(),
                    command_id::SIDEBAR_AUXILIARY_CONTEXT_MENU,
                    payload,
                ));
            }
        }
        if !sidebar || (!tabbar.items_collapsed && in_sidebar_viewport) {
            // A sidebar lists every item; a compact bottom strip renders slots,
            // whose last one may be "more" rather than a tab.
            let slot_count = if sidebar {
                tabbar.items.len()
            } else {
                tabbar.bottom_slot_count()
            };
            for slot in 0..slot_count {
                let item_rect = if sidebar {
                    sidebar_item_rect(tabbar_rect, tabbar, slot, scroll_offset)
                } else {
                    tabbar.bottom_slot_rect(tabbar_rect, slot)
                };
                if !rect_contains(&item_rect, point) {
                    continue;
                }
                // A slot's position is not an item's index once `showOn` drops
                // one, so the declaration index has to be resolved, not assumed.
                let index = if sidebar {
                    match tabbar.click_index_at_slot(slot) {
                        Some(index) => index,
                        None => continue,
                    }
                } else {
                    match tabbar.bottom_slot(slot) {
                        Some(BottomSlot::Tab(visible)) => {
                            match tabbar.click_index_at_slot(visible) {
                                Some(index) => index,
                                None => continue,
                            }
                        }
                        Some(BottomSlot::More) => {
                            return Some(WindowsChromeHit::Command(
                                WindowsChromeCommand::new(command_id::TAB_BAR_MORE_CLICK)
                                    .with_payload(json!({ "group": tabbar.group_id }))
                                    .with_screen_position(),
                            ));
                        }
                        None => continue,
                    }
                };
                return Some(chrome_command(
                    command_id::TAB_BAR_CLICK,
                    json!({ "group": tabbar.group_id, "index": index }),
                ));
            }
        }
        if sidebar
            && in_sidebar_viewport
            && let Some(hit) = sidebar_auxiliary_hit_test(
                tabbar_rect,
                tabbar,
                point,
                scroll_offset,
                viewport_bottom,
            )
        {
            return Some(hit);
        }
        return Some(WindowsChromeHit::Chrome);
    }
    None
}

/// One pressable piece of the shell's own chrome, as host automation reads it.
pub(crate) struct ChromeItem {
    pub label: String,
    pub scope: &'static str,
    pub selected: bool,
    pub rect: RECT,
}

/// The chrome a user can press, at the rects [`chrome_hit_test`] answers for.
pub(crate) fn chrome_items(state: &WindowsChromeState) -> Vec<ChromeItem> {
    let mut items = Vec::new();
    let Some(layout) = shell_layout(&state.layout) else {
        return items;
    };
    let covered_layout = covering_panel_layout(state, layout);
    let layout = covered_layout.as_ref().unwrap_or(layout);
    let rects = chrome_rects_for_state(state, layout);
    let mut push = |label: &str, scope, selected, rect: RECT| {
        if rect.right > rect.left && rect.bottom > rect.top {
            items.push(ChromeItem {
                label: label.to_owned(),
                scope,
                selected,
                rect,
            });
        }
    };
    if !layout.suppress_window_controls {
        for (button, rect) in window_frame_button_rects(state.client) {
            let label = match button {
                WindowsFrameButton::Minimize => "Minimize",
                WindowsFrameButton::Maximize => "Maximize",
                WindowsFrameButton::Close => "Close",
            };
            push(label, "window", false, rect);
        }
    }
    if let Some(address_bar) = layout.address_bar.as_ref().filter(|bar| bar.visible) {
        let controls = top_bar_controls(state.client, rects.top_bar, layout);
        for (rect, action) in controls.actions.iter().zip(&address_bar.actions) {
            push(&action.label, "navigationBar", action.selected, *rect);
        }
    }
    if !address_bar_visible(layout)
        && let (Some(navbar), Some(navbar_rect)) = (&layout.navigation_bar, rects.navigation_bar)
    {
        let left = navbar_buttons_left(navbar_rect);
        if navbar.show_back_button {
            push(
                "Back",
                "navigationBar",
                false,
                nav_button_rect(navbar_rect, left, 0),
            );
        }
        if navbar.show_home_button {
            let index = i32::from(navbar.show_back_button);
            push(
                "Home",
                "navigationBar",
                false,
                nav_button_rect(navbar_rect, left, index),
            );
        }
    }
    if let (Some(tabbar), Some(bar)) = (&layout.touch_tab_bar, rects.touch_tab_bar) {
        for (slot, item) in tabbar.items.iter().enumerate() {
            push(
                &item.text,
                "tabBar",
                tabbar.selected_index == item.index as i32,
                if tabbar.tab_rail {
                    tab_rail_item_rect(bar, slot, tabbar.items.len())
                } else {
                    floating_tab_cell_rect(bar, slot)
                },
            );
        }
    }
    let (Some(tabbar), Some(tabbar_rect)) = (&layout.tab_bar, rects.tab_bar) else {
        return items;
    };
    let selected = |index: usize| tabbar.selected_index == index as i32;
    match tabbar.position {
        WindowsShellTabBarPosition::Left | WindowsShellTabBarPosition::Right => {
            if tabbar.tab_rail {
                for (slot, item) in tabbar.items.iter().enumerate() {
                    push(
                        &item.text,
                        "tabBar",
                        selected(item.index),
                        tab_rail_item_rect(tabbar_rect, slot, tabbar.items.len()),
                    );
                }
                return items;
            }
            if tabbar.collapsed || tabbar.icon_rail {
                // A rail lists apps, not tabs: its expand control shows them.
                if !tabbar.rail_expand_disabled {
                    push(
                        "Show sidebar",
                        "sidebar",
                        false,
                        sidebar_rail_expand_rect(tabbar_rect),
                    );
                }
                return items;
            }
            items.extend(sidebar_rows(tabbar_rect, layout));
        }
        WindowsShellTabBarPosition::Bottom => {
            for slot in 0..tabbar.bottom_slot_count() {
                let rect = tabbar.bottom_slot_rect(tabbar_rect, slot);
                match tabbar.bottom_slot(slot) {
                    Some(BottomSlot::Tab(visible)) => {
                        if let Some(item) = tabbar.items.get(visible) {
                            push(&item.text, "tabBar", selected(item.index), rect);
                        }
                    }
                    Some(BottomSlot::More) => push(
                        &lingxia_logic::i18n::t(lingxia_logic::I18nKey::TabbarMore),
                        "tabBar",
                        tabbar.bottom_selected_slot() == Some(slot),
                        rect,
                    ),
                    None => {}
                }
            }
        }
    }
    items
}

/// The expanded sidebar's tab rows a press can reach; the list scrolls under its header.
pub(super) fn sidebar_rows(
    tabbar_rect: RECT,
    layout: &WindowsShellWindowLayout,
) -> Vec<ChromeItem> {
    let Some(tabbar) = layout.tab_bar.as_ref() else {
        return Vec::new();
    };
    if tabbar.items_collapsed || tabbar.items_api_hidden {
        return Vec::new();
    }
    let (scroll_offset, _, viewport_bottom) =
        sidebar_scroll_metrics(tabbar_rect, layout).unwrap_or((0, 0, tabbar_rect.bottom));
    let viewport_top = tabbar_rect.top + sidebar_header_height();
    tabbar
        .items
        .iter()
        .enumerate()
        .map(|(slot, item)| ChromeItem {
            label: item.text.clone(),
            scope: "sidebar",
            selected: tabbar.selected_index == item.index as i32,
            rect: sidebar_item_rect(tabbar_rect, tabbar, slot, scroll_offset),
        })
        .filter(|item| item.rect.top >= viewport_top && item.rect.bottom <= viewport_bottom)
        .collect()
}

fn sidebar_caption_contains(rect: RECT, point: (i32, i32)) -> bool {
    rect_contains(
        &RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: (rect.top + shell_top_bar_height()).min(rect.bottom),
        },
        point,
    )
}

fn maximized_native_panel_hit(
    state: &WindowsChromeState,
    point: (i32, i32),
) -> Option<WindowsChromeHit> {
    native_panel_hit_by(state, point, panel_is_maximized)
}

fn native_panel_hit(state: &WindowsChromeState, point: (i32, i32)) -> Option<WindowsChromeHit> {
    native_panel_hit_by(state, point, |_| true)
}

fn native_panel_hit_by(
    state: &WindowsChromeState,
    point: (i32, i32),
    include: impl Fn(&WindowsChromePanel) -> bool,
) -> Option<WindowsChromeHit> {
    let attached = state.attached.as_ref()?;
    for panel in &attached.panels {
        if panel.host_content.is_some() && include(panel) && rect_contains(&panel.rect, point) {
            // Header elements (tabs, new-tab, maximize) win over the
            // generic focus hit; the rest of the panel focuses it.
            if let Some(hit) = terminal_header_hit_test(panel, point) {
                return Some(hit);
            }
            return Some(WindowsChromeHit::Focusable {
                id: panel.panel_id.clone(),
                context_menu: Some(
                    WindowsChromeCommand::new(command_id::NATIVE_PANEL_RIGHT_CLICK)
                        .with_payload(json!({ "panel_id": panel.panel_id.clone() }))
                        .with_screen_position(),
                ),
                // Left-clicking the body focuses the pane under the cursor.
                click_command: Some(
                    WindowsChromeCommand::new(command_id::NATIVE_PANEL_PANE_FOCUS)
                        .with_payload(json!({ "panel_id": panel.panel_id.clone() }))
                        .with_screen_position(),
                ),
            });
        }
    }
    None
}

pub(super) fn draw_content_cards(
    hdc: HDC,
    state: &WindowsChromeState,
    rects: &ChromeRects,
    desktop_card: bool,
) {
    if let Some(attached) = &state.attached {
        // Main and each docked aside are individual cards floating on the
        // shell base — the macOS aside look. The resize gutters between them
        // show the base itself; side gutters need no hairline (the gap and
        // the card shadows carry the split), horizontal terminal splits keep
        // theirs since native panels stay flat.
        draw_content_card(hdc, attached.main_region, desktop_card);
        for (_, rect) in collapsed_aside_handle_rects(attached.main_region) {
            let pal = shell_palette();
            let hovered = state
                .cursor
                .is_some_and(|point| rect_contains(&rect, point));
            // A muted wash over the base, one step darker on hover, when
            // the tongue also reaches 2 DIP further toward the main.
            let color = blend_rgb(
                pal.text_muted,
                pal.window_background,
                if hovered { 38 } else { 22 },
            );
            let mut shape = rect;
            if hovered {
                if rect.left >= attached.main_region.right {
                    shape.left -= px(2);
                } else {
                    shape.right += px(2);
                }
            }
            fill_polygon_aa(
                hdc,
                &collapsed_aside_handle_shape(shape, attached.main_region),
                color,
            );
        }
        for panel in &attached.panels {
            if panel.host_content.is_some() {
                continue;
            }
            // A tab-strip aside paints its tinted cap as part of the card
            // itself — cap and body split at the header seam, each owning
            // its arcs, so the corner is rasterized exactly once (a tinted
            // overlay on a white card leaves a pale fringe on the arc).
            let header = browser_panel_header_rect(panel);
            let capped = desktop_card
                && browser_panel_header_visible(panel)
                && !panel_aside_tabs(panel).is_empty()
                && rect_height(&header) > 0
                && header.bottom < panel.rect.bottom;
            if capped {
                draw_content_card_shadow(hdc, panel.rect);
                let pal = shell_palette();
                fill_round_rect_aa_corners(
                    hdc,
                    header,
                    [shell_content_radius(), shell_content_radius(), 0, 0],
                    pal.on_page.selected,
                );
                fill_round_rect_aa_corners(
                    hdc,
                    RECT {
                        left: panel.rect.left,
                        top: header.bottom,
                        right: panel.rect.right,
                        bottom: panel.rect.bottom,
                    },
                    [0, 0, shell_content_radius(), shell_content_radius()],
                    pal.page_floor,
                );
            } else {
                draw_content_card(hdc, panel.rect, desktop_card);
            }
        }
        let pal = shell_palette();
        for panel in &attached.panels {
            let Some(handle) = panel.resize_handle else {
                continue;
            };
            // The gutter itself is the divider between rounded cards
            // (macOS-style) — no hairline, which would float between the
            // adjacent corner arcs.
            fill_rect(hdc, handle, pal.window_background);
        }
        for panel in &attached.panels {
            if panel.host_content.is_some() {
                continue;
            }
            if browser_panel_header_visible(panel) {
                draw_browser_panel_header(hdc, panel, state.cursor);
                draw_aside_panel_navigation(hdc, panel, state.cursor);
                draw_aside_panel_tabbar(hdc, panel, state.cursor);
            }
        }
        for panel in &attached.panels {
            // Maximized native panels are drawn as an overlay later in
            // `draw_window_chrome`, above sidebar/tabbar shell chrome.
            if panel.host_content.is_some() && !panel_is_maximized(panel) {
                draw_native_panel_content(hdc, state.hwnd, state.client, panel, state.cursor);
            }
        }
        // The card's arcs show wherever no surface covers them (loading,
        // gutters); composition-hosted webviews clip to the same silhouette
        // via `workspace_corner_radii`, windowed ones still overlay square.
        return;
    }

    draw_content_card(hdc, rects.panel, desktop_card);
}

/// Per-ring shadow alphas for card shadows, spread 1..=8. Decaying values
/// keep the corner arcs clean (equal-strength rings band up visibly there).
/// Must match the wedge shading in `lingxia-webview`'s composition wedges.
pub(super) const CARD_SHADOW_RING_ALPHA: [u32; 8] = [5, 4, 3, 3, 2, 2, 1, 1];

pub(super) fn draw_content_card_shadow(hdc: HDC, rect: RECT) {
    // macOS uses an 8pt, 15%-opacity shadow on one wrapper around the whole
    // workspace. Layered translucent expansions approximate that blur in
    // GDI+ without creating a solid band around the card.
    for spread in (1..=8).rev() {
        let alpha = CARD_SHADOW_RING_ALPHA[spread as usize - 1];
        fill_round_rect_overlay(
            hdc,
            RECT {
                left: rect.left - spread,
                top: rect.top - spread + 2,
                right: rect.right + spread,
                bottom: rect.bottom + spread + 2,
            },
            shell_content_radius() + spread,
            alpha << 24,
        );
    }
}

pub(super) fn draw_content_card(hdc: HDC, rect: RECT, desktop_card: bool) {
    if rect_width(&rect) > 0 && rect_height(&rect) > 0 {
        // Mobile/framed form: edge-to-edge backdrop, no card silhouette.
        if !desktop_card {
            fill_rect(hdc, rect, shell_palette().page_floor);
            return;
        }
        draw_content_card_shadow(hdc, rect);
        fill_round_rect_aa(
            hdc,
            rect,
            shell_content_radius(),
            shell_palette().page_floor,
        );
    }
}

/// The hairline round each page card, just outside it and under the cards drawn
/// after it. `wedge_pixels` in `lingxia-webview` carries it past a webview's corner.
fn draw_page_card_edges(hdc: HDC, state: &WindowsChromeState, rects: &ChromeRects) {
    let Some(edge) = shell_palette().page_edge else {
        return;
    };
    let panels = state.attached.iter().flat_map(|attached| &attached.panels);
    let main = state
        .attached
        .as_ref()
        .map_or(rects.panel, |attached| attached.main_region);
    let cards = std::iter::once((main, true))
        .chain(panels.map(|panel| (panel.rect, panel.host_content.is_none())));
    let cards: Vec<_> = cards
        .filter(|(rect, _)| rect_width(rect) > 0 && rect_height(rect) > 0)
        .collect();
    for (index, (rect, page)) in cards.iter().enumerate() {
        if !page {
            continue;
        }
        unsafe {
            let saved = SaveDC(hdc);
            for (over, _) in &cards[index + 1..] {
                let _ = ExcludeClipRect(hdc, over.left, over.top, over.right, over.bottom);
            }
            stroke_round_rect_aa(
                hdc,
                inset_rect(*rect, -1, -1),
                shell_content_radius() + 1,
                edge,
            );
            let _ = RestoreDC(hdc, saved);
        }
    }
}

pub(super) fn inset_rect(rect: RECT, dx: i32, dy: i32) -> RECT {
    normalize_rect(RECT {
        left: rect.left + dx,
        top: rect.top + dy,
        right: rect.right - dx,
        bottom: rect.bottom - dy,
    })
}

pub(super) fn normalize_rect(mut rect: RECT) -> RECT {
    if rect.right < rect.left {
        rect.right = rect.left;
    }
    if rect.bottom < rect.top {
        rect.bottom = rect.top;
    }
    rect
}

pub(super) fn rects_intersect(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Hover target of a row while one of its controls is hovered: the row and
/// the control's hover shape, one pixel wider than the bare row. Moving onto
/// or off the control then changes the target, so both the control's circle
/// and the row's wash repaint; returning only the control left the wash
/// stranded when the pointer left through it.
pub(super) fn row_with_control_hover_rect(row: RECT, control: RECT) -> RECT {
    let shape = row_control_hover_rect(control);
    RECT {
        left: row.left.min(shape.left),
        top: row.top.min(shape.top),
        right: row.right.max(shape.right) + 1,
        bottom: row.bottom.max(shape.bottom),
    }
}

pub(super) fn rect_contains_rect(outer: &RECT, inner: &RECT) -> bool {
    inner.left >= outer.left
        && inner.top >= outer.top
        && inner.right <= outer.right
        && inner.bottom <= outer.bottom
}

pub(super) fn rect_width(rect: &RECT) -> i32 {
    (rect.right - rect.left).max(0)
}

pub(super) fn rect_height(rect: &RECT) -> i32 {
    (rect.bottom - rect.top).max(0)
}

pub(super) fn rect_contains(rect: &RECT, point: (i32, i32)) -> bool {
    point.0 >= rect.left && point.0 < rect.right && point.1 >= rect.top && point.1 < rect.bottom
}

/// Per-corner clip radii for a composition-hosted surface,
/// `[top_left, top_right, bottom_right, bottom_left]`, in the same raw client
/// pixels as `set_content_bounds`.
pub(crate) type SurfaceCornerRadii = [i32; 4];

/// Corner radii for a surface rect inside the rounded workspace silhouette.
///
/// `compute_attached_layout` carves every surface from the workspace rect by
/// integer assignment, so a corner belongs to the silhouette iff both of its
/// coordinates are exactly equal — gutters, aside headers, and the navigation
/// bar break coincidence for interior seams by construction. The radius is
/// clamped so tiny surfaces never self-intersect.
pub(crate) fn workspace_corner_radii(
    surface: RECT,
    silhouette: RECT,
    radius: i32,
) -> SurfaceCornerRadii {
    let surface = normalize_rect(surface);
    if rect_width(&surface) == 0 || rect_height(&surface) == 0 {
        return [0; 4];
    }
    let radius = radius
        .min(rect_width(&surface) / 2)
        .min(rect_height(&surface) / 2)
        .max(0);
    let corner = |x: bool, y: bool| if x && y { radius } else { 0 };
    [
        corner(
            surface.left == silhouette.left,
            surface.top == silhouette.top,
        ),
        corner(
            surface.right == silhouette.right,
            surface.top == silhouette.top,
        ),
        corner(
            surface.right == silhouette.right,
            surface.bottom == silhouette.bottom,
        ),
        corner(
            surface.left == silhouette.left,
            surface.bottom == silhouette.bottom,
        ),
    ]
}

/// The workspace silhouette a window layout rounds — the union rect that
/// `compute_attached_layout` carves main and aside surfaces from.
pub(crate) fn workspace_silhouette_rect(
    client: RECT,
    layout: &WindowsWindowLayout,
) -> Option<RECT> {
    let layout = shell_layout(layout)?;
    Some(compute_chrome_rects(client, layout).workspace)
}

#[cfg(test)]
pub(crate) use scroll_tests::bottom_tabbar;

#[cfg(test)]
mod scroll_tests {
    use super::{
        WindowsChromeHit, WindowsChromePanelLayoutInput, WindowsChromeState, WindowsPanelPosition,
        WindowsShellAddressBarLayout, WindowsShellAuxiliaryItemLayout,
        WindowsShellFooterActionLayout, WindowsShellNavigationBarLayout,
        WindowsShellSidebarActionSource, WindowsShellTabBarItemLayout, WindowsShellTabBarLayout,
        WindowsShellTabBarPosition, WindowsShellWindowLayout, attached_panel_handle_size,
        chrome_hit_test, chrome_rects_for_state, clamp_sidebar_scroll,
        collapsed_sidebar_popup_tabbar, collapsed_sidebar_tabbar_click_command,
        collapsed_sidebar_tabbar_popup_hit, collapsed_sidebar_tabbar_popup_item_bounds,
        collapsed_sidebar_tabbar_popup_size, compute_attached_layout, compute_chrome_rects,
        covering_panel_layout, footer_action_rects, layout_for_maximized_native_panel,
        layout_without_covered_main_chrome, phone_browser_bar_active, phone_browser_bar_rects,
        rail_expand_hit, rect_height, shell_content_inset, shell_top_bar_height,
        sidebar_auxiliary_rail_index, sidebar_auxiliary_rects, sidebar_caption_contains,
        sidebar_group_rect, sidebar_icon_size, sidebar_item_height, sidebar_item_rect,
        sidebar_rail_close_rect, sidebar_rail_expand_rect, sidebar_rail_item_rect,
        sidebar_rail_pinned_divider_rect, sidebar_tabbar_popup_padding, sidebar_tabbar_popup_width,
        sidebar_tooltip, sidebar_top_level_icon_rect, tabbar_requires_full_repaint,
        top_bar_controls,
    };
    use lingxia_windows_contract::{
        WindowsChromeAttachedState, WindowsChromePanel, WindowsHostPanelContent,
        WindowsWindowLayout,
    };
    use windows::Win32::Foundation::{HWND, RECT};

    fn tooltip_state(client: RECT, layout: &WindowsWindowLayout) -> WindowsChromeState {
        WindowsChromeState {
            hwnd: HWND::default(),
            client,
            layout: layout.clone(),
            attached: None,
            frame_button_hover: None,
            frame_button_pressed: None,
            cursor: None,
        }
    }

    pub(crate) fn bottom_tabbar(
        visible: bool,
        background_transparent: bool,
    ) -> WindowsShellTabBarLayout {
        WindowsShellTabBarLayout {
            visible,
            position: WindowsShellTabBarPosition::Bottom,
            dimension: 64,
            item_offset: 0,
            app_name: "App".to_string(),
            app_icon_path: String::new(),
            group_id: "app".to_string(),
            group_target_id: "lxapp:app".to_string(),
            group_active: true,
            group_closable: false,
            group_order_index: 0,
            color: 0,
            selected_color: 0,
            background_color: 0xffffff,
            paint_items_background: false,
            background_transparent,
            border_color: 0,
            selected_index: 0,
            overflow_start_index: -1,
            items: vec![WindowsShellTabBarItemLayout {
                index: 0,
                page_path: "home".to_string(),
                text: "Home".to_string(),
                icon_path: String::new(),
                badge: None,
                has_red_dot: false,
            }],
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
    fn a_page_icon_takes_the_color_of_its_row_and_a_picture_keeps_its_own() {
        use windows::Win32::Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GetPixel, SelectObject,
        };
        let folder = std::env::temp_dir().join(format!("lx-page-icons-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (glyph, picture) = (folder.join("glyph.svg"), folder.join("picture.png"));
        std::fs::write(
            &glyph,
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M0 0h24v24H0z"/></svg>{}"#,
                crate::svg_icon::HOLDABLE
            ),
        )
        .unwrap();
        image::RgbaImage::from_pixel(32, 32, image::Rgba([0x20, 0x90, 0x40, 0xff]))
            .save(&picture)
            .unwrap();
        let mut bar = bottom_tabbar(true, false);
        bar.color = 0xa0a8b0;
        bar.selected_color = 0x3070f0;
        let page = bar.items[0].clone();
        bar.items = [&glyph, &glyph, &picture]
            .into_iter()
            .enumerate()
            .map(|(index, icon)| WindowsShellTabBarItemLayout {
                index,
                icon_path: icon.to_string_lossy().into_owned(),
                badge: Some("3".into()),
                ..page.clone()
            })
            .collect();
        let area = RECT {
            left: 0,
            top: 0,
            right: 240,
            bottom: 400,
        };
        let middle = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        // SAFETY: the DC and its bitmap live and die here.
        let paint = || unsafe {
            let hdc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: area.right,
                    biHeight: -area.bottom,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let before = SelectObject(hdc, bitmap.into());
            let at = |(x, y)| {
                let [r, g, b, _] = GetPixel(hdc, x, y).0.to_le_bytes();
                u32::from_be_bytes([0, r, g, b])
            };
            let pixels = std::slice::from_raw_parts_mut(
                bits.cast::<u32>(),
                (area.right * area.bottom) as usize,
            );
            // The pixels of all but the icons, whose places are left black.
            let mut beside = Vec::new();
            let mut note = |icons: &[RECT]| {
                let _ = windows::Win32::Graphics::Gdi::GdiFlush();
                for icon in icons {
                    for y in icon.top..icon.bottom {
                        let row = (y * area.right) as usize;
                        pixels[row + icon.left as usize..row + icon.right as usize].fill(0);
                    }
                }
                beside.push(pixels.to_vec());
                pixels.fill(0);
            };
            let around = |(x, y): (i32, i32), side: i32| RECT {
                left: x - side / 2,
                top: y - side / 2,
                right: x - side / 2 + side,
                bottom: y - side / 2 + side,
            };
            super::draw_sidebar_items(hdc, area, &bar, super::shell_palette().on_shell, None, 0);
            let places = [0, 1, 2].map(|index| {
                let row = super::sidebar_item_rect(area, &bar, index, 0);
                let icon = row.left + super::px(8) + super::sidebar_icon_size() / 2;
                (icon, middle(row).1)
            });
            let rows: Vec<_> = places.iter().copied().map(at).collect();
            note(&places.map(|place| around(place, super::sidebar_icon_size())));
            let cells: Vec<_> = (0..3)
                .map(|index| {
                    let cell = RECT {
                        bottom: super::px(49),
                        ..area
                    };
                    super::draw_tab_cell(
                        hdc,
                        cell,
                        0,
                        &bar,
                        super::BottomSlot::Tab(index),
                        index == 0,
                        None,
                    );
                    let place = (middle(cell).0, super::px(17));
                    // Above the badge, which covers the middle.
                    let icon = at((place.0, super::px(9)));
                    note(&[around(place, super::px(22))]);
                    icon
                })
                .collect();
            SelectObject(hdc, before);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(hdc);
            (rows, cells, beside)
        };
        // The first paint only asks for the SVG and leaves its place empty.
        let held = crate::svg_icon::hold();
        let (first_rows, first_cells, first_beside) = paint();
        drop(held);
        assert_eq!((first_rows[1], first_cells[1]), (0, 0));
        super::icons::wait_until_drawn(&glyph);
        let (rows, cells, beside) = paint();
        assert!(beside == first_beside, "a label or a badge moved");
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(rows, [0x3070f0, 0xa0a8b0, 0x209040]);
        assert_eq!(cells, [0x3070f0, 0xa0a8b0, 0x209040]);
    }

    #[test]
    fn more_is_listed_by_its_own_name_and_selected_for_a_folded_tab() {
        let mut tabbar = bottom_tabbar(true, false);
        tabbar.items = (0..3)
            .map(|index| WindowsShellTabBarItemLayout {
                index,
                ..tabbar.items[0].clone()
            })
            .collect();
        tabbar.overflow_start_index = 1;
        tabbar.selected_index = 2;
        let layout = WindowsWindowLayout::new(WindowsShellWindowLayout {
            tab_bar: Some(tabbar),
            ..Default::default()
        });
        let client = RECT {
            left: 0,
            top: 0,
            right: 360,
            bottom: 640,
        };
        let listed: Vec<_> = super::chrome_items(&tooltip_state(client, &layout))
            .into_iter()
            .filter(|item| item.scope == "tabBar")
            .map(|item| (item.label, item.selected))
            .collect();
        let more = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TabbarMore);
        assert_eq!(listed, [("Home".to_string(), false), (more, true)]);
    }

    #[test]
    fn retained_sidebar_rows_match_fresh_rows_after_a_palette_change() {
        let mut retained = bottom_tabbar(true, false);
        retained.position = WindowsShellTabBarPosition::Left;
        let mut palette = super::shell_palette();
        palette.text_muted = 0x233344;
        palette.accent = 0x665599;
        let mut fresh = retained.clone();
        fresh.color = palette.text_muted;
        fresh.selected_color = palette.accent;
        assert_ne!(retained.selected_color, fresh.selected_color);
        assert_eq!(
            super::sidebar_item_colors(&retained, &palette),
            (fresh.color, fresh.selected_color)
        );
        retained.tab_rail = true;
        assert_eq!(
            super::sidebar_item_colors(&retained, &palette),
            (retained.color, retained.selected_color)
        );
    }

    #[test]
    fn sidebar_scroll_is_bounded_by_content_overflow() {
        assert_eq!(clamp_sidebar_scroll(80, 600, 500), (80, 100));
        assert_eq!(clamp_sidebar_scroll(180, 600, 500), (100, 100));
        assert_eq!(clamp_sidebar_scroll(-20, 600, 500), (0, 100));
        assert_eq!(clamp_sidebar_scroll(20, 400, 500), (0, 0));
    }

    #[test]
    fn bottom_tabbar_reserves_content_only_when_opaque_and_visible() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 393,
            bottom: 852,
        };
        let layout_for = |visible, transparent| WindowsShellWindowLayout {
            top_inset: 54,
            suppress_window_controls: true,
            tab_bar: Some(bottom_tabbar(visible, transparent)),
            ..Default::default()
        };

        let opaque = compute_chrome_rects(client, &layout_for(true, false));
        assert_eq!(opaque.tab_bar.unwrap().top, 788);
        assert_eq!(opaque.content.bottom, 788);

        let transparent = compute_chrome_rects(client, &layout_for(true, true));
        assert_eq!(transparent.tab_bar.unwrap().top, 788);
        assert_eq!(transparent.content.bottom, 852);

        let hidden = compute_chrome_rects(client, &layout_for(false, false));
        assert!(hidden.tab_bar.is_none());
        assert_eq!(hidden.content.bottom, 852);
    }

    #[test]
    fn a_framed_rail_clears_the_status_bar_under_an_immersive_page() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 784,
            bottom: 868,
        };
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        rail.icon_rail = true;
        let layout = WindowsShellWindowLayout {
            top_inset: 0,
            sidebar_top_inset: 40,
            suppress_window_controls: true,
            tab_bar: Some(rail),
            ..Default::default()
        };
        let rects = compute_chrome_rects(client, &layout);
        let sidebar = rects.tab_bar.unwrap();
        assert_eq!(sidebar.top, 40);
        assert_eq!(rects.content.top, 0);
        assert_eq!(rects.content.left, sidebar.right);
        assert_eq!(super::rect_height(&rects.top_bar), 0);
    }

    #[test]
    fn a_tab_rail_cell_opens_its_declared_tab_and_ignores_the_rail_state() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 784,
            bottom: 868,
        };
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        // A persisted icon-rail choice must not turn the tab rail back into an app rail.
        rail.icon_rail = false;
        rail.tab_rail = true;
        // `showOn` dropped declaration 1, so the second cell is declaration 2.
        rail.items.push(WindowsShellTabBarItemLayout {
            index: 2,
            page_path: "perf".to_string(),
            text: "Perf".to_string(),
            icon_path: String::new(),
            badge: None,
            has_red_dot: false,
        });
        let layout = WindowsShellWindowLayout {
            sidebar_top_inset: 39,
            top_inset: 39,
            suppress_window_controls: true,
            tab_bar: Some(rail),
            ..Default::default()
        };
        let window_layout = WindowsWindowLayout::new(layout.clone());
        let state = tooltip_state(client, &window_layout);
        let rail_rect = compute_chrome_rects(client, &layout).tab_bar.unwrap();
        assert_eq!(super::rect_width(&rail_rect), super::tab_rail_width());

        let second =
            super::tab_rail_item_rect(rail_rect, 1, layout.tab_bar.as_ref().unwrap().items.len());
        let center = (
            (second.left + second.right) / 2,
            (second.top + second.bottom) / 2,
        );
        assert!(matches!(
            chrome_hit_test(&state, &layout, center),
            Some(WindowsChromeHit::Command(command))
                if command.id == super::command_id::TAB_BAR_CLICK
                    && command.payload["index"] == 2
        ));
        // Cells sit low, so the column above the first one is inert.
        let above = (center.0, rail_rect.top + 4);
        assert!(matches!(
            chrome_hit_test(&state, &layout, above),
            Some(WindowsChromeHit::Chrome)
        ));
        assert!(super::sidebar_resize_edge(&state, (rail_rect.right, center.1)).is_none());
    }

    #[test]
    fn compact_rail_exposes_web_tab_and_action_labels_as_tooltips() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 480,
            bottom: 737,
        };
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        rail.dimension = 184;
        rail.icon_rail = true;
        rail.auxiliary_items.push(WindowsShellAuxiliaryItemLayout {
            id: "web:docs".to_string(),
            title: "Documentation".to_string(),
            active: false,
            pinned: false,
            closable: true,
            icon_png: None,
            icon_path: String::new(),
            tabs: None,
        });
        let layout = WindowsShellWindowLayout {
            tab_bar: Some(rail.clone()),
            footer_actions: vec![WindowsShellFooterActionLayout {
                generation: 1,
                id: "terminal".to_string(),
                label: "Terminal".to_string(),
                value: None,
                icon_path: String::new(),
                disabled: false,
                source: WindowsShellSidebarActionSource::Runtime,
            }],
            ..Default::default()
        };
        let window_layout = WindowsWindowLayout::new(layout.clone());
        let rects = compute_chrome_rects(client, &layout);
        let rail_rect = rects.tab_bar.unwrap();
        let web_rect = sidebar_rail_item_rect(rail_rect, sidebar_auxiliary_rail_index(&rail, 0), 0);
        let web_tooltip = sidebar_tooltip(
            &tooltip_state(client, &window_layout),
            (
                (web_rect.left + web_rect.right) / 2,
                (web_rect.top + web_rect.bottom) / 2,
            ),
        )
        .unwrap();
        assert_eq!(web_tooltip.text, "Documentation");
        assert!(web_tooltip.popup.left > rail_rect.right);

        let action_rect = footer_action_rects(client, &rects, &layout)[0].1;
        let action_tooltip = sidebar_tooltip(
            &tooltip_state(client, &window_layout),
            (
                (action_rect.left + action_rect.right) / 2,
                (action_rect.top + action_rect.bottom) / 2,
            ),
        )
        .unwrap();
        assert_eq!(action_tooltip.text, "Terminal");
    }

    #[test]
    fn compact_rail_tooltip_hugs_a_long_label_instead_of_capping_at_240() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 720,
            bottom: 737,
        };
        let long_title = "Documentation and release notes for the compact rail";
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        rail.dimension = 184;
        rail.icon_rail = true;
        rail.auxiliary_items.push(WindowsShellAuxiliaryItemLayout {
            id: "web:docs".to_string(),
            title: long_title.to_string(),
            active: false,
            pinned: false,
            closable: true,
            icon_png: None,
            icon_path: String::new(),
            tabs: None,
        });
        let layout = WindowsShellWindowLayout {
            tab_bar: Some(rail.clone()),
            ..Default::default()
        };
        let window_layout = WindowsWindowLayout::new(layout.clone());
        let rail_rect = compute_chrome_rects(client, &layout).tab_bar.unwrap();
        let web_rect = sidebar_rail_item_rect(rail_rect, sidebar_auxiliary_rail_index(&rail, 0), 0);
        let tooltip = sidebar_tooltip(
            &tooltip_state(client, &window_layout),
            (
                (web_rect.left + web_rect.right) / 2,
                (web_rect.top + web_rect.bottom) / 2,
            ),
        )
        .unwrap();
        assert_eq!(tooltip.text, long_title);
        assert!(
            tooltip.popup.right - tooltip.popup.left > 240,
            "long rail tooltip must grow past the old 240px cap"
        );
    }

    #[test]
    fn sidebar_toggle_keeps_its_row_and_hit_target_across_modes() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1100,
            bottom: 737,
        };
        let center = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        for position in [
            WindowsShellTabBarPosition::Left,
            WindowsShellTabBarPosition::Right,
        ] {
            let mut previous_y = None;
            for icon_rail in [false, true] {
                let mut tabbar = bottom_tabbar(true, false);
                tabbar.position = position;
                tabbar.dimension = 184;
                tabbar.icon_rail = icon_rail;
                tabbar.main_scroll_offset = 300;
                let layout = WindowsShellWindowLayout {
                    tab_bar: Some(tabbar),
                    footer_actions: vec![super::WindowsShellFooterActionLayout {
                        generation: 1,
                        id: "action".into(),
                        label: "Action".into(),
                        value: None,
                        icon_path: String::new(),
                        disabled: false,
                        source: super::WindowsShellSidebarActionSource::Runtime,
                    }],
                    ..Default::default()
                };
                let state = WindowsChromeState {
                    hwnd: HWND::default(),
                    client,
                    layout: WindowsWindowLayout::new(layout.clone()),
                    attached: None,
                    frame_button_hover: None,
                    frame_button_pressed: None,
                    cursor: None,
                };
                let rects = compute_chrome_rects(client, &layout);
                let sidebar = rects.tab_bar.unwrap();
                let toggle = if icon_rail {
                    sidebar_rail_expand_rect(sidebar)
                } else {
                    super::sidebar_header_toggle_rect(sidebar)
                };
                assert!(toggle.top >= sidebar.top);
                if matches!(position, WindowsShellTabBarPosition::Left) {
                    assert!(toggle.bottom <= rects.top_bar.bottom);
                } else {
                    assert!(toggle.top >= rects.top_bar.bottom);
                }
                assert!(toggle.bottom <= sidebar.top + super::sidebar_header_height());
                if let Some(y) = previous_y {
                    assert_eq!(center(toggle).1, y);
                }
                previous_y = Some(center(toggle).1);
                if icon_rail {
                    let footer = footer_action_rects(client, &rects, &layout)[0].1;
                    assert!(footer.top > toggle.bottom);
                    assert_eq!(
                        footer.bottom,
                        sidebar.bottom - super::footer_action_margin()
                    );
                    assert!(
                        super::sidebar_navigation_viewport_bottom(
                            sidebar,
                            layout.tab_bar.as_ref().unwrap(),
                            &layout.footer_actions
                        ) <= footer.top
                    );
                }
                assert!(matches!(chrome_hit_test(&state, &layout, center(toggle)),
                    Some(WindowsChromeHit::Command(command))
                        if command.id == super::command_id::SIDEBAR_TOGGLE));
                if matches!(position, WindowsShellTabBarPosition::Left) {
                    assert!(matches!(
                        chrome_hit_test(&state, &layout, (sidebar.left + 2, 16)),
                        Some(WindowsChromeHit::Caption)
                    ));
                }
            }
        }
    }

    #[test]
    fn rail_entries_label_at_once_and_controls_wait_for_the_delay() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1100,
            bottom: 737,
        };
        let center = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        let footer = WindowsShellFooterActionLayout {
            generation: 1,
            id: "terminal".to_string(),
            label: "Terminal".to_string(),
            value: None,
            icon_path: String::new(),
            disabled: false,
            source: WindowsShellSidebarActionSource::Runtime,
        };
        let mut tabbar = bottom_tabbar(true, false);
        tabbar.position = WindowsShellTabBarPosition::Left;
        tabbar.dimension = 184;
        tabbar
            .auxiliary_items
            .push(WindowsShellAuxiliaryItemLayout {
                id: "web:docs".to_string(),
                title: "Docs".to_string(),
                active: false,
                pinned: false,
                closable: true,
                icon_png: None,
                icon_path: String::new(),
                tabs: None,
            });
        tabbar.header_actions = vec![super::WindowsShellHeaderActionLayout {
            generation: 1,
            id: "settings".to_string(),
            label: "Settings".to_string(),
            icon_path: String::new(),
            disabled: false,
            source: WindowsShellSidebarActionSource::Runtime,
        }];

        let mut rail = tabbar.clone();
        rail.icon_rail = true;
        let rail_layout = WindowsShellWindowLayout {
            tab_bar: Some(rail.clone()),
            footer_actions: vec![footer.clone()],
            ..Default::default()
        };
        let rail_state = tooltip_state(client, &WindowsWindowLayout::new(rail_layout.clone()));
        let rects = compute_chrome_rects(client, &rail_layout);
        let rail_rect = rects.tab_bar.unwrap();
        let web = sidebar_rail_item_rect(rail_rect, sidebar_auxiliary_rail_index(&rail, 0), 0);
        let rail_footer = footer_action_rects(client, &rects, &rail_layout)[0].1;
        for point in [center(web), center(rail_footer)] {
            assert!(!sidebar_tooltip(&rail_state, point).unwrap().delayed);
        }

        let pinned_layout = WindowsShellWindowLayout {
            tab_bar: Some(tabbar.clone()),
            footer_actions: vec![footer],
            ..Default::default()
        };
        let pinned_state = tooltip_state(client, &WindowsWindowLayout::new(pinned_layout.clone()));
        let rects = compute_chrome_rects(client, &pinned_layout);
        let action = super::sidebar_header_action_rects(rects.tab_bar.unwrap(), &tabbar)[0].1;
        let toggle = top_bar_controls(client, rects.top_bar, &pinned_layout)
            .sidebar_toggle
            .unwrap();
        for point in [center(action), center(toggle)] {
            assert!(sidebar_tooltip(&pinned_state, point).unwrap().delayed);
        }
    }

    #[test]
    fn pinned_header_controls_name_themselves_under_the_button() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1100,
            bottom: 737,
        };
        let action = |id: &str, label: &str| super::WindowsShellHeaderActionLayout {
            generation: 1,
            id: id.to_string(),
            label: label.to_string(),
            icon_path: String::new(),
            disabled: false,
            source: WindowsShellSidebarActionSource::Runtime,
        };
        let center = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        for position in [
            WindowsShellTabBarPosition::Left,
            WindowsShellTabBarPosition::Right,
        ] {
            let mut tabbar = bottom_tabbar(true, false);
            tabbar.position = position;
            tabbar.dimension = 184;
            tabbar.header_actions = vec![
                action("settings", "Settings"),
                action("downloads", "Downloads"),
            ];
            let layout = WindowsShellWindowLayout {
                tab_bar: Some(tabbar.clone()),
                ..Default::default()
            };
            let window_layout = WindowsWindowLayout::new(layout.clone());
            let rects = compute_chrome_rects(client, &layout);
            let sidebar = rects.tab_bar.unwrap();
            let actions = super::sidebar_header_action_rects(sidebar, &tabbar);
            assert_eq!(actions.len(), 2, "{position:?}");
            for (id, rect) in actions {
                let tooltip =
                    sidebar_tooltip(&tooltip_state(client, &window_layout), center(rect)).unwrap();
                let label = if id == "settings" {
                    "Settings"
                } else {
                    "Downloads"
                };
                assert_eq!(tooltip.text, label, "{position:?}");
                assert_eq!(tooltip.anchor, rect);
                assert!(tooltip.popup.top >= rect.bottom);
                assert!(tooltip.popup.left >= client.left && tooltip.popup.right <= client.right);
            }
            let toggle = top_bar_controls(client, rects.top_bar, &layout)
                .sidebar_toggle
                .unwrap();
            let tooltip =
                sidebar_tooltip(&tooltip_state(client, &window_layout), center(toggle)).unwrap();
            assert_eq!(
                tooltip.text,
                lingxia_logic::i18n::t(lingxia_logic::I18nKey::SidebarCollapse)
            );
            assert!(tooltip.popup.right <= client.right, "{position:?}");
            // Rows themselves carry visible titles and get no hover label.
            let row = sidebar_group_rect(sidebar, &tabbar, 0);
            assert!(sidebar_tooltip(&tooltip_state(client, &window_layout), center(row)).is_none());
        }
    }

    /// Footer actions draw no label, so the expanded footer names each one in
    /// a tooltip above it; a value-bearing one carries its value too.
    #[test]
    fn expanded_footer_actions_name_themselves_above_the_entry() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1100,
            bottom: 737,
        };
        let action = |id: &str, value: Option<&str>| WindowsShellFooterActionLayout {
            generation: 1,
            id: id.to_string(),
            label: id.to_string(),
            value: value.map(str::to_string),
            icon_path: String::new(),
            disabled: false,
            source: WindowsShellSidebarActionSource::Runtime,
        };
        let footer_actions = vec![action("Chat", None), action("Language", Some("English"))];
        let mut tabbar = bottom_tabbar(true, false);
        tabbar.position = WindowsShellTabBarPosition::Left;
        tabbar.dimension = 184;
        tabbar.footer_action_height = super::panel_footer_action_height(184, &footer_actions);
        let layout = WindowsShellWindowLayout {
            tab_bar: Some(tabbar),
            footer_actions: footer_actions.clone(),
            ..Default::default()
        };
        let window_layout = WindowsWindowLayout::new(layout.clone());
        let rects = compute_chrome_rects(client, &layout);
        let center = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);

        let cells = footer_action_rects(client, &rects, &layout);
        assert_eq!(cells.len(), 2);
        for ((_, rect), action) in cells.into_iter().zip(&footer_actions) {
            let tooltip =
                sidebar_tooltip(&tooltip_state(client, &window_layout), center(rect)).unwrap();
            assert_eq!(tooltip.text, action.tooltip_text());
            assert_eq!(tooltip.anchor, rect);
            assert!(tooltip.popup.bottom <= rect.top, "opens above the entry");
            assert!(tooltip.popup.left >= client.left && tooltip.popup.right <= client.right);
        }
        assert!(footer_actions[1].tooltip_text().ends_with("English"));
    }

    #[test]
    fn compact_rail_expand_peeks_instead_of_pinning() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 480,
            bottom: 737,
        };
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        rail.dimension = 184;
        rail.icon_rail = true;
        rail.rail_expand_disabled = true;
        let layout = WindowsShellWindowLayout {
            tab_bar: Some(rail),
            ..Default::default()
        };
        let window_layout = WindowsWindowLayout::new(layout.clone());
        let state = WindowsChromeState {
            hwnd: HWND::default(),
            client,
            layout: window_layout.clone(),
            attached: None,
            frame_button_hover: None,
            frame_button_pressed: None,
            cursor: None,
        };
        let rail_rect = compute_chrome_rects(client, &layout).tab_bar.unwrap();
        let expand = sidebar_rail_expand_rect(rail_rect);
        let center = (
            (expand.left + expand.right) / 2,
            (expand.top + expand.bottom) / 2,
        );

        assert!(matches!(
            chrome_hit_test(&state, &layout, center),
            Some(WindowsChromeHit::Command(command))
                if command.id == super::command_id::SIDEBAR_PEEK
        ));
        assert_eq!(
            super::chrome_hover_rect(&state, &layout, center),
            Some(expand)
        );
        assert!(sidebar_tooltip(&tooltip_state(client, &window_layout), center).is_none());
        assert!(rail_expand_hit(client, &window_layout, center));
        assert!(!rail_expand_hit(
            client,
            &window_layout,
            (
                (client.left + client.right) / 2,
                (client.top + client.bottom) / 2
            ),
        ));
    }

    #[test]
    fn collapsed_rail_page_popup_reserves_a_title_band_above_its_rows() {
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        rail.icon_rail = true;

        let mut untitled = rail.clone();
        untitled.app_name = String::new();

        let first_row = |tabbar: &WindowsShellTabBarLayout| {
            let (width, height) = collapsed_sidebar_tabbar_popup_size(tabbar);
            let bounds = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            let popup_tabbar = collapsed_sidebar_popup_tabbar(tabbar, sidebar_tabbar_popup_width());
            let rect = sidebar_item_rect(
                collapsed_sidebar_tabbar_popup_item_bounds(bounds, &popup_tabbar),
                &popup_tabbar,
                0,
                0,
            );
            (height, rect)
        };

        let (titled_height, titled_row) = first_row(&rail);
        let (untitled_height, untitled_row) = first_row(&untitled);
        // The band grows the panel and pushes the rows down by the same amount,
        // so the last row still lands inside the padded box.
        assert_eq!(titled_height - untitled_height, 22);
        assert_eq!(titled_row.top - untitled_row.top, 22);
        assert!(titled_row.bottom <= titled_height - sidebar_tabbar_popup_padding());
        // Paint and hit-test share `..._item_bounds`, so the shift must reach
        // both: hit-testing the drawn row still resolves to that row.
        assert_eq!(
            collapsed_sidebar_tabbar_popup_hit(
                &rail,
                (
                    (titled_row.left + titled_row.right) / 2,
                    (titled_row.top + titled_row.bottom) / 2,
                ),
            ),
            Some(0)
        );
    }

    #[test]
    fn compact_rail_separates_pins_from_open_switchers() {
        let rail_rect = RECT {
            left: 0,
            top: 0,
            right: 56,
            bottom: 737,
        };
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        rail.icon_rail = true;
        rail.auxiliary_items.push(WindowsShellAuxiliaryItemLayout {
            id: "pin:site:docs".to_string(),
            title: "Pinned docs".to_string(),
            active: false,
            pinned: true,
            closable: false,
            icon_png: None,
            icon_path: String::new(),
            tabs: None,
        });
        rail.auxiliary_items.push(WindowsShellAuxiliaryItemLayout {
            id: "web:docs".to_string(),
            title: "Open docs".to_string(),
            active: false,
            pinned: false,
            closable: true,
            icon_png: None,
            icon_path: String::new(),
            tabs: None,
        });

        let divider = sidebar_rail_pinned_divider_rect(rail_rect, &rail, 0).unwrap();
        let pin = sidebar_rail_item_rect(rail_rect, 0, 0);
        let first_open = sidebar_rail_item_rect(rail_rect, 1, 0);
        assert_eq!(divider.left, 17);
        assert_eq!(divider.right, 39);
        assert!(divider.top >= pin.bottom);
        assert!(divider.bottom <= first_open.top);

        rail.auxiliary_items.remove(0);
        assert!(sidebar_rail_pinned_divider_rect(rail_rect, &rail, 0).is_none());
    }

    #[test]
    fn switcher_row_controls_are_their_own_hover_targets() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 480,
            bottom: 737,
        };
        let mut sidebar = bottom_tabbar(true, false);
        sidebar.position = WindowsShellTabBarPosition::Left;
        sidebar.dimension = 184;
        sidebar.group_closable = true;
        sidebar
            .auxiliary_items
            .push(WindowsShellAuxiliaryItemLayout {
                id: "surface:docs".to_string(),
                title: "Documentation".to_string(),
                active: false,
                pinned: false,
                closable: true,
                icon_png: None,
                icon_path: String::new(),
                tabs: None,
            });
        let layout = WindowsShellWindowLayout {
            tab_bar: Some(sidebar.clone()),
            ..Default::default()
        };
        let rects = compute_chrome_rects(client, &layout);
        let tabbar_rect = rects.tab_bar.unwrap();
        let center = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
        let hover = |point| super::sidebar_hover_rect(client, &rects, &layout, point);

        // Moving from the row body onto a control must change the hover rect,
        // or the circle behind the control is never repainted.
        let group = sidebar_group_rect(tabbar_rect, &sidebar, 0);
        let group_menu = super::sidebar_group_menu_rect(tabbar_rect, &sidebar, 0);
        let group_close = super::sidebar_group_close_rect(tabbar_rect, &sidebar, 0);
        assert_eq!(hover((group.left + 4, center(group).1)), Some(group));
        for control in [group_menu, group_close] {
            let rect = hover(center(control)).unwrap();
            assert_ne!(rect, group);
            assert!(super::rect_contains_rect(&rect, &group));
            assert!(super::rect_contains_rect(
                &rect,
                &super::hover_circle_rect(control)
            ));
        }

        let row = sidebar_auxiliary_rects(tabbar_rect, &sidebar, 0, tabbar_rect.bottom)
            .unwrap()
            .items[0]
            .1;
        let item = &sidebar.auxiliary_items[0];
        let row_menu = super::sidebar_auxiliary_menu_rect(row, item);
        let row_close = super::sidebar_auxiliary_close_rect(row);
        assert_eq!(hover((row.left + 4, center(row).1)), Some(row));
        for control in [row_menu, row_close] {
            let rect = hover(center(control)).unwrap();
            assert_ne!(rect, row);
            assert!(super::rect_contains_rect(&rect, &row));
            assert!(super::rect_contains_rect(
                &rect,
                &super::hover_circle_rect(control)
            ));
        }
    }

    #[test]
    fn compact_rail_close_overlay_only_closes_the_current_switcher() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 480,
            bottom: 737,
        };
        let mut rail = bottom_tabbar(true, false);
        rail.position = WindowsShellTabBarPosition::Left;
        rail.dimension = 184;
        rail.icon_rail = true;
        rail.group_active = true;
        rail.group_closable = true;
        rail.auxiliary_items.push(WindowsShellAuxiliaryItemLayout {
            id: "web:docs".to_string(),
            title: "Documentation".to_string(),
            active: false,
            pinned: false,
            closable: true,
            icon_png: None,
            icon_path: String::new(),
            tabs: None,
        });
        let layout = WindowsShellWindowLayout {
            tab_bar: Some(rail.clone()),
            ..Default::default()
        };
        let state = WindowsChromeState {
            hwnd: HWND::default(),
            client,
            layout: WindowsWindowLayout::new(layout.clone()),
            attached: None,
            frame_button_hover: None,
            frame_button_pressed: None,
            cursor: None,
        };
        let rail_rect = compute_chrome_rects(client, &layout).tab_bar.unwrap();
        let center = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);

        let group = sidebar_rail_item_rect(rail_rect, super::sidebar_group_rail_index(&rail), 0);
        let WindowsChromeHit::Command(group_close) =
            chrome_hit_test(&state, &layout, center(sidebar_rail_close_rect(group))).unwrap()
        else {
            panic!("group close badge should produce a command")
        };
        assert_eq!(group_close.id, super::command_id::BROWSER_TAB_CLOSE);
        assert_eq!(group_close.payload["tab_id"], "lxapp:app");

        let mut web_rail = rail;
        web_rail.group_active = false;
        web_rail.auxiliary_items[0].active = true;
        let web_layout = WindowsShellWindowLayout {
            tab_bar: Some(web_rail.clone()),
            ..Default::default()
        };
        let web_state = WindowsChromeState {
            layout: WindowsWindowLayout::new(web_layout.clone()),
            ..state
        };
        let web = sidebar_rail_item_rect(rail_rect, sidebar_auxiliary_rail_index(&web_rail, 0), 0);
        let WindowsChromeHit::Command(web_close) = chrome_hit_test(
            &web_state,
            &web_layout,
            center(sidebar_rail_close_rect(web)),
        )
        .unwrap() else {
            panic!("web close badge should produce a command")
        };
        assert_eq!(web_close.id, super::command_id::BROWSER_TAB_CLOSE);
        assert_eq!(web_close.payload["tab_id"], "web:docs");

        let mut inactive_rail = web_rail;
        inactive_rail.auxiliary_items[0].active = false;
        let inactive_layout = WindowsShellWindowLayout {
            tab_bar: Some(inactive_rail),
            ..Default::default()
        };
        let inactive_state = WindowsChromeState {
            layout: WindowsWindowLayout::new(inactive_layout.clone()),
            ..web_state
        };
        let inactive_hit = chrome_hit_test(
            &inactive_state,
            &inactive_layout,
            center(sidebar_rail_close_rect(web)),
        );
        let Some(WindowsChromeHit::CommandWithContext {
            command: inactive_click,
            ..
        }) = inactive_hit
        else {
            panic!("inactive switcher should produce a selection command, got {inactive_hit:?}")
        };
        assert_eq!(inactive_click.id, super::command_id::BROWSER_TAB_CLICK);
    }

    #[test]
    fn desktop_aside_keeps_read_only_address_geometry() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        let top_bar = RECT {
            bottom: shell_top_bar_height(),
            ..client
        };
        let layout = WindowsShellWindowLayout {
            address_bar: Some(WindowsShellAddressBarLayout {
                visible: true,
                dismissible: true,
                aside: true,
                ..Default::default()
            }),
            ..Default::default()
        };

        let controls = top_bar_controls(client, top_bar, &layout);
        assert!(controls.address.is_some());
        assert!(controls.page_menu.is_none());
        assert!(controls.actions.is_empty());
        assert!(controls.pin.is_none());
    }

    #[test]
    fn address_actions_sit_in_order_before_the_pin_on_web_pages_only() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        let top_bar = RECT {
            bottom: shell_top_bar_height(),
            ..client
        };
        let action = |id: &str| super::WindowsShellAddressAction {
            id: id.to_string(),
            icon_path: String::new(),
            label: id.to_string(),
            selected: false,
        };
        let layout = |web: bool| WindowsShellWindowLayout {
            address_bar: Some(WindowsShellAddressBarLayout {
                visible: true,
                web,
                show_pin: true,
                show_page_menu: true,
                actions: vec![action("bookmark"), action("share")],
                ..Default::default()
            }),
            ..Default::default()
        };

        let controls = top_bar_controls(client, top_bar, &layout(true));
        let address = controls.address.unwrap();
        let pin = controls.pin.unwrap();
        assert_eq!(controls.actions.len(), 2);
        assert!(address.left < controls.actions[0].left);
        assert!(controls.actions[0].right < controls.actions[1].left);
        assert!(controls.actions[1].right < pin.left);
        assert!(pin.right <= address.right);

        let controls = top_bar_controls(client, top_bar, &layout(false));
        assert!(controls.actions.is_empty());
        assert!(controls.pin.is_none());
    }

    #[test]
    fn runner_browser_hides_pin_and_page_menu() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        let top_bar = RECT {
            bottom: shell_top_bar_height(),
            ..client
        };
        let layout = WindowsShellWindowLayout {
            address_bar: Some(WindowsShellAddressBarLayout {
                visible: true,
                web: true,
                show_pin: false,
                show_page_menu: false,
                ..Default::default()
            }),
            ..Default::default()
        };

        let controls = top_bar_controls(client, top_bar, &layout);
        assert!(controls.address.is_some());
        assert!(controls.actions.is_empty());
        assert!(controls.pin.is_none());
        assert!(controls.page_menu.is_none());
    }

    #[test]
    fn compact_aside_omits_address_and_tabs_remain_actionable() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 390,
            bottom: 844,
        };
        let layout = WindowsShellWindowLayout {
            address_bar: Some(WindowsShellAddressBarLayout {
                visible: true,
                dismissible: true,
                aside: true,
                ..Default::default()
            }),
            compact_browser_chrome: true,
            suppress_window_controls: true,
            ..Default::default()
        };
        let state = WindowsChromeState {
            hwnd: HWND::default(),
            client,
            layout: WindowsWindowLayout::new(layout.clone()),
            attached: None,
            frame_button_hover: None,
            frame_button_pressed: None,
            cursor: None,
        };
        let bar = compute_chrome_rects(client, &layout).phone_bar.unwrap();
        let rects = phone_browser_bar_rects(bar, true, true);
        let center = |rect: RECT| ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);

        assert!(rects.address.is_none());
        assert!(rects.row_reload.is_some());
        assert!(matches!(
            chrome_hit_test(&state, &layout, center(rects.tabs)),
            Some(WindowsChromeHit::Command(command))
                if command.id == super::command_id::BROWSER_TABS_CYCLE
                    && command.include_screen_position
        ));

        let mut self_layout = layout.clone();
        self_layout.address_bar.as_mut().unwrap().aside = false;
        assert!(
            compute_chrome_rects(client, &layout).content.bottom
                > compute_chrome_rects(client, &self_layout).content.bottom
        );
    }

    #[test]
    fn compact_desktop_browser_keeps_top_chrome_and_icon_rail() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 560,
            bottom: 700,
        };
        let tab_bar = WindowsShellTabBarLayout {
            visible: true,
            position: WindowsShellTabBarPosition::Left,
            dimension: 56,
            item_offset: 0,
            app_name: "App".to_string(),
            app_icon_path: String::new(),
            group_id: "app".to_string(),
            group_target_id: "lxapp:app".to_string(),
            group_active: false,
            group_closable: true,
            group_order_index: 0,
            color: 0,
            selected_color: 0,
            background_color: 0,
            paint_items_background: false,
            background_transparent: false,
            border_color: 0,
            selected_index: 0,
            overflow_start_index: -1,
            items: Vec::new(),
            collapsed: true,
            icon_rail: true,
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
        };
        let layout = WindowsShellWindowLayout {
            address_bar: Some(WindowsShellAddressBarLayout {
                visible: true,
                dismissible: true,
                tab_count: 2,
                ..Default::default()
            }),
            compact_browser_chrome: true,
            suppress_window_controls: false,
            tab_bar: Some(tab_bar),
            ..Default::default()
        };
        let rects = compute_chrome_rects(client, &layout);

        assert!(!phone_browser_bar_active(client, &layout));
        assert!(rects.phone_bar.is_none());
        assert_eq!(rect_height(&rects.top_bar), shell_top_bar_height());
        assert_eq!(rects.top_bar.left, super::shell_sidebar_rail_width());
        assert_eq!(rects.content.bottom, client.bottom - shell_content_inset());
    }

    #[test]
    fn unused_sidebar_top_bar_stays_draggable() {
        let sidebar = RECT {
            left: 0,
            top: 0,
            right: 220,
            bottom: 768,
        };
        assert!(sidebar_caption_contains(sidebar, (100, 20)));
        assert!(!sidebar_caption_contains(sidebar, (100, 40)));
    }

    #[test]
    fn desktop_top_bar_and_content_card_use_distinct_layers() {
        let tab_bar = WindowsShellTabBarLayout {
            visible: true,
            position: WindowsShellTabBarPosition::Left,
            dimension: 220,
            item_offset: 0,
            app_name: "App".to_string(),
            app_icon_path: String::new(),
            group_id: "app".to_string(),
            group_target_id: "lxapp:app".to_string(),
            group_active: true,
            group_closable: false,
            group_order_index: 0,
            color: 0,
            selected_color: 0,
            background_color: 0,
            paint_items_background: false,
            background_transparent: false,
            border_color: 0,
            selected_index: 0,
            overflow_start_index: -1,
            items: vec![WindowsShellTabBarItemLayout {
                index: 0,
                page_path: "home".to_string(),
                text: "Home".to_string(),
                icon_path: String::new(),
                badge: None,
                has_red_dot: false,
            }],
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
        };
        let mut layout = WindowsShellWindowLayout {
            tab_bar: Some(tab_bar),
            ..Default::default()
        };
        let client = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        let rects = compute_chrome_rects(client, &layout);

        assert_eq!(rects.top_bar.left, 220);
        assert_eq!(rects.top_bar.top, client.top);
        assert_eq!(rects.top_bar.bottom, client.top + shell_top_bar_height());
        assert_eq!(rects.panel.left, 220 + shell_content_inset());
        assert_eq!(rects.panel.top, shell_top_bar_height());
        assert_eq!(client.right - rects.panel.right, shell_content_inset());
        assert_eq!(client.bottom - rects.panel.bottom, shell_content_inset());
        assert_eq!(rects.content.top, shell_top_bar_height());

        layout.navigation_bar = Some(WindowsShellNavigationBarLayout {
            visible: true,
            title: "Page".to_string(),
            background_color: 0,
            text_color: 0,
            show_back_button: false,
            show_home_button: false,
            show_refresh_button: false,
            height: 38,
        });
        let rects = compute_chrome_rects(client, &layout);
        assert_eq!(rects.workspace.top, shell_top_bar_height());
        assert_eq!(rects.navigation_bar.unwrap().top, shell_top_bar_height());
    }

    #[test]
    fn attached_aside_has_only_an_internal_split_gap() {
        let layout = WindowsShellWindowLayout::default();
        let client = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        let panel = WindowsChromePanelLayoutInput {
            panel_id: "browser-aside".to_string(),
            webtag_key: "app.lingxia.browser:aside".to_string(),
            position: WindowsPanelPosition::Right,
            requested_size: Some(320),
            docked: true,
            overlay: false,
            maximized: false,
            main_surface: false,
        };

        let attached = compute_attached_layout(client, &layout, &[panel]);
        let aside = &attached.panels[0];

        assert_eq!(attached.main_region.top, shell_top_bar_height());
        assert_eq!(aside.rect.top, shell_top_bar_height());
        assert_eq!(aside.rect.right, client.right - shell_content_inset());
        assert_eq!(aside.rect.bottom, client.bottom - shell_content_inset());
        assert_eq!(
            aside.rect.left - attached.main_region.right,
            attached_panel_handle_size()
        );
        let handle = aside.resize_handle.unwrap();
        assert_eq!(handle.left, attached.main_region.right);
        assert_eq!(handle.right, aside.rect.left);
        assert_eq!(
            attached.main_region.bottom,
            client.bottom - shell_content_inset()
        );
    }

    #[test]
    fn overlay_aside_covers_workspace_without_resizing_main() {
        let layout = WindowsShellWindowLayout {
            navigation_bar: Some(WindowsShellNavigationBarLayout {
                visible: true,
                title: "API".to_string(),
                background_color: 0,
                text_color: 0,
                show_back_button: false,
                show_home_button: false,
                show_refresh_button: false,
                height: 38,
            }),
            tab_bar: Some(bottom_tabbar(true, false)),
            ..Default::default()
        };
        let client = RECT {
            left: 0,
            top: 0,
            right: 720,
            bottom: 768,
        };
        let main_workspace = compute_chrome_rects(client, &layout).workspace;
        let overlay_workspace =
            compute_chrome_rects(client, &layout_without_covered_main_chrome(&layout)).workspace;
        let panel = WindowsChromePanelLayoutInput {
            panel_id: "lxapp-aside".to_string(),
            webtag_key: "lingxia-chat:pages/chat/index".to_string(),
            position: WindowsPanelPosition::Right,
            requested_size: None,
            docked: false,
            overlay: true,
            maximized: false,
            main_surface: false,
        };

        let attached = compute_attached_layout(client, &layout, &[panel]);

        assert!(overlay_workspace.bottom > main_workspace.bottom);
        assert_eq!(attached.main_region, overlay_workspace);
        assert_eq!(attached.panels[0].rect, overlay_workspace);
        assert_eq!(attached.panels[0].resize_handle, None);
        assert!(attached.panels[0].overlay);

        let overlay = attached.panels[0].clone();
        let state = WindowsChromeState {
            hwnd: HWND::default(),
            client,
            layout: WindowsWindowLayout::new(layout.clone()),
            attached: Some(WindowsChromeAttachedState {
                main_region: attached.main_region,
                main: attached.main,
                panels: vec![WindowsChromePanel {
                    panel_id: overlay.panel_id,
                    webtag_key: overlay.webtag_key,
                    title: "Chat".to_string(),
                    rect: overlay.rect,
                    header_rect: overlay.header_rect,
                    resize_handle: overlay.resize_handle,
                    host_content: None,
                    docked: false,
                    overlay: overlay.overlay,
                }],
            }),
            frame_button_hover: None,
            frame_button_pressed: None,
            cursor: None,
        };
        assert!(
            compute_chrome_rects(client, &layout)
                .navigation_bar
                .is_some()
        );
        assert!(
            chrome_rects_for_state(&state, &layout)
                .navigation_bar
                .is_none()
        );
        assert!(chrome_rects_for_state(&state, &layout).tab_bar.is_none());
    }

    #[test]
    fn a_maximized_docked_aside_keeps_the_main_region_and_covers_the_workspace() {
        let layout = WindowsShellWindowLayout {
            navigation_bar: Some(WindowsShellNavigationBarLayout {
                visible: true,
                title: "API".to_string(),
                background_color: 0,
                text_color: 0,
                show_back_button: false,
                show_home_button: false,
                show_refresh_button: false,
                height: 38,
            }),
            ..Default::default()
        };
        let client = RECT {
            left: 0,
            top: 0,
            right: 1200,
            bottom: 768,
        };
        let docked = WindowsChromePanelLayoutInput {
            panel_id: "lxapp-aside".to_string(),
            webtag_key: "lingxia-chat:pages/chat/index".to_string(),
            position: WindowsPanelPosition::Right,
            requested_size: Some(320),
            docked: true,
            overlay: false,
            maximized: false,
            main_surface: false,
        };
        let before = compute_attached_layout(client, &layout, std::slice::from_ref(&docked));

        // The core marks a maximized docked slot `overlay` and `maximized`.
        let maximized = WindowsChromePanelLayoutInput {
            docked: false,
            overlay: true,
            maximized: true,
            ..docked
        };
        let during = compute_attached_layout(client, &layout, &[maximized]);

        // The main keeps its frame under the overlay: no relayout, and no
        // lifecycle for it when the slot restores.
        assert_eq!(during.main_region, before.main_region);
        assert_eq!(during.main, before.main);
        assert!(during.main.right < client.right);
        // The slot itself covers the whole workspace, with no resize handle.
        let workspace = compute_chrome_rects(client, &layout).workspace;
        assert_eq!(during.panels[0].rect, workspace);
        assert_eq!(during.panels[0].resize_handle, None);
        assert!(during.panels[0].overlay);
        assert_eq!(
            during.panels[0].header_rect,
            before.panels[0]
                .header_rect
                .map(|_| super::aside_panel_toolbar_rect(workspace))
        );
    }

    #[test]
    fn every_readable_chrome_element_presses_what_it_names() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        for position in [
            WindowsShellTabBarPosition::Left,
            WindowsShellTabBarPosition::Right,
            WindowsShellTabBarPosition::Bottom,
        ] {
            let mut tabbar = bottom_tabbar(true, false);
            tabbar.position = position;
            if position != WindowsShellTabBarPosition::Bottom {
                tabbar.dimension = 220;
            }
            // Declared index 2 is hidden here: a row's position is not its index.
            tabbar.selected_index = 3;
            tabbar.items.push(WindowsShellTabBarItemLayout {
                index: 3,
                page_path: "api".to_string(),
                text: "API".to_string(),
                ..tabbar.items[0].clone()
            });
            let layout = WindowsShellWindowLayout {
                navigation_bar: Some(WindowsShellNavigationBarLayout {
                    visible: true,
                    title: "API".to_string(),
                    background_color: 0,
                    text_color: 0,
                    show_back_button: true,
                    show_home_button: true,
                    show_refresh_button: false,
                    height: 38,
                }),
                tab_bar: Some(tabbar),
                ..Default::default()
            };
            let state = tooltip_state(client, &WindowsWindowLayout::new(layout.clone()));
            let items = super::chrome_items(&state);
            let labels: Vec<_> = items
                .iter()
                .map(|i| (i.label.as_str(), i.selected))
                .collect();
            for expected in [("Back", false), ("Home", false), ("API", true)] {
                assert!(labels.contains(&expected), "{position:?}: {labels:?}");
            }
            for item in &items {
                let center = (
                    (item.rect.left + item.rect.right) / 2,
                    (item.rect.top + item.rect.bottom) / 2,
                );
                let hit = chrome_hit_test(&state, &layout, center);
                let pressed = match &hit {
                    Some(WindowsChromeHit::FrameButton(_)) => item.scope == "window",
                    Some(WindowsChromeHit::Command(command))
                    | Some(WindowsChromeHit::CommandWithContext { command, .. }) => {
                        match item.label.as_str() {
                            "Back" => command.id == super::command_id::NAVIGATION_BACK,
                            "Home" if item.scope == "navigationBar" => {
                                command.id == super::command_id::NAVIGATION_HOME
                            }
                            "API" => {
                                command.id == super::command_id::TAB_BAR_CLICK
                                    && command.payload["index"].as_u64() == Some(3)
                            }
                            _ => command.id == super::command_id::TAB_BAR_CLICK,
                        }
                    }
                    _ => false,
                };
                assert!(
                    pressed,
                    "{position:?} {} at {center:?}: {hit:?}",
                    item.label
                );
            }
        }
    }

    #[test]
    fn maximized_native_panel_covers_lxapp_sidebar_and_navigation() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        };
        let mut sidebar = bottom_tabbar(true, false);
        sidebar.position = WindowsShellTabBarPosition::Left;
        sidebar.dimension = 220;
        sidebar.header_actions = vec![super::WindowsShellHeaderActionLayout {
            generation: 1,
            id: "settings".to_string(),
            label: "Settings".to_string(),
            icon_path: String::new(),
            disabled: false,
            source: WindowsShellSidebarActionSource::Runtime,
        }];
        let layout = WindowsShellWindowLayout {
            navigation_bar: Some(WindowsShellNavigationBarLayout {
                visible: true,
                title: "Device".to_string(),
                background_color: 0,
                text_color: 0,
                show_back_button: true,
                show_home_button: true,
                show_refresh_button: false,
                height: 38,
            }),
            tab_bar: Some(sidebar),
            ..Default::default()
        };
        let normal_workspace = compute_chrome_rects(client, &layout).workspace;
        let covered_layout = layout_for_maximized_native_panel(&layout);
        let covered_workspace = compute_chrome_rects(client, &covered_layout).workspace;
        let input = WindowsChromePanelLayoutInput {
            panel_id: "terminal".to_string(),
            webtag_key: "terminal:native".to_string(),
            position: WindowsPanelPosition::Bottom,
            requested_size: Some(240),
            docked: true,
            overlay: false,
            maximized: true,
            main_surface: false,
        };
        let attached = compute_attached_layout(client, &layout, &[input]);

        assert!(covered_layout.navigation_bar.is_none());
        assert!(covered_layout.tab_bar.is_none());
        assert!(covered_workspace.left < normal_workspace.left);
        assert_eq!(attached.panels[0].rect, covered_workspace);
        assert_eq!(attached.main_region.top, attached.main_region.bottom);

        let panel = &attached.panels[0];
        let state = WindowsChromeState {
            hwnd: HWND::default(),
            client,
            layout: WindowsWindowLayout::new(layout.clone()),
            attached: Some(WindowsChromeAttachedState {
                main_region: attached.main_region,
                main: attached.main,
                panels: vec![WindowsChromePanel {
                    panel_id: panel.panel_id.clone(),
                    webtag_key: panel.webtag_key.clone(),
                    title: "Terminal".to_string(),
                    rect: panel.rect,
                    header_rect: panel.header_rect,
                    resize_handle: panel.resize_handle,
                    host_content: Some(WindowsHostPanelContent {
                        title: None,
                        body: None,
                        tabs: Vec::new(),
                        maximized: true,
                        show_maximize: true,
                    }),
                    docked: true,
                    overlay: false,
                }],
            }),
            frame_button_hover: None,
            frame_button_pressed: None,
            cursor: None,
        };
        let painted_layout = covering_panel_layout(&state, &layout).unwrap();
        assert!(painted_layout.navigation_bar.is_none());
        assert!(painted_layout.tab_bar.is_none());

        // The covered header controls ignore clicks, so they get no label.
        let rects = compute_chrome_rects(client, &layout);
        let toggle = top_bar_controls(client, rects.top_bar, &layout)
            .sidebar_toggle
            .unwrap();
        let action = super::sidebar_header_action_rects(
            rects.tab_bar.unwrap(),
            layout.tab_bar.as_ref().unwrap(),
        )[0]
        .1;
        let uncovered = tooltip_state(client, &state.layout);
        for rect in [toggle, action] {
            let center = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
            assert!(sidebar_tooltip(&uncovered, center).is_some());
            assert!(sidebar_tooltip(&state, center).is_none());
            assert!(!matches!(
                chrome_hit_test(&state, &layout, center),
                Some(WindowsChromeHit::Command(command))
                    if command.id == super::command_id::SIDEBAR_TOGGLE
                        || command.id == super::command_id::SIDEBAR_ACTION
            ));
        }
    }

    #[test]
    fn lxapp_and_web_tabs_share_top_level_geometry() {
        let tabbar = WindowsShellTabBarLayout {
            visible: true,
            position: WindowsShellTabBarPosition::Left,
            dimension: 220,
            item_offset: 0,
            app_name: "App".to_string(),
            app_icon_path: String::new(),
            group_id: "app".to_string(),
            group_target_id: "lxapp:app".to_string(),
            group_active: true,
            group_closable: false,
            group_order_index: 0,
            color: 0,
            selected_color: 0,
            background_color: 0,
            paint_items_background: false,
            background_transparent: true,
            border_color: 0,
            selected_index: -1,
            overflow_start_index: -1,
            items: Vec::new(),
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
            auxiliary_items: vec![WindowsShellAuxiliaryItemLayout {
                id: "tab-1".to_string(),
                title: "Web".to_string(),
                active: false,
                pinned: false,
                closable: true,
                icon_png: None,
                icon_path: String::new(),
                tabs: None,
            }],
            show_auxiliary_add: false,
            header_actions: Vec::new(),
        };
        let sidebar = RECT {
            left: 0,
            top: 0,
            right: 220,
            bottom: 768,
        };
        let lxapp = sidebar_group_rect(sidebar, &tabbar, 0);
        let web = sidebar_auxiliary_rects(sidebar, &tabbar, 0, sidebar.bottom)
            .unwrap()
            .items[0]
            .1;

        assert_eq!((lxapp.left, lxapp.right), (web.left, web.right));
        assert_eq!(lxapp.bottom - lxapp.top, sidebar_item_height());
        assert_eq!(web.bottom - web.top, sidebar_item_height());
        assert_eq!(
            sidebar_top_level_icon_rect(lxapp, sidebar_icon_size()).left,
            sidebar_top_level_icon_rect(web, sidebar_icon_size()).left
        );
    }

    #[test]
    fn pinning_an_existing_auxiliary_id_repaints_its_old_geometry() {
        let old = WindowsShellTabBarLayout {
            visible: true,
            position: WindowsShellTabBarPosition::Left,
            dimension: 220,
            item_offset: 0,
            app_name: "App".to_string(),
            app_icon_path: String::new(),
            group_id: "app".to_string(),
            group_target_id: "lxapp:app".to_string(),
            group_active: true,
            group_closable: false,
            group_order_index: 0,
            color: 0,
            selected_color: 0,
            background_color: 0,
            paint_items_background: false,
            background_transparent: true,
            border_color: 0,
            selected_index: -1,
            overflow_start_index: -1,
            items: Vec::new(),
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
            auxiliary_items: vec![WindowsShellAuxiliaryItemLayout {
                id: "lxapp:chat".to_string(),
                title: "Chat".to_string(),
                active: true,
                pinned: false,
                closable: true,
                icon_png: None,
                icon_path: String::new(),
                tabs: None,
            }],
            show_auxiliary_add: true,
            header_actions: Vec::new(),
        };
        let mut pinned = old.clone();
        pinned.auxiliary_items[0].pinned = true;
        pinned.auxiliary_items[0].closable = false;

        assert!(tabbar_requires_full_repaint(&old, &pinned));
    }

    #[test]
    fn main_surface_terminal_docks_beside_right_aside() {
        let client = RECT {
            left: 0,
            top: 0,
            right: 1200,
            bottom: 768,
        };
        let mut sidebar = bottom_tabbar(true, false);
        sidebar.position = WindowsShellTabBarPosition::Left;
        sidebar.dimension = 220;
        let layout = WindowsShellWindowLayout {
            navigation_bar: Some(WindowsShellNavigationBarLayout {
                visible: true,
                title: "Home".to_string(),
                background_color: 0,
                text_color: 0,
                show_back_button: false,
                show_home_button: false,
                show_refresh_button: false,
                height: 38,
            }),
            tab_bar: Some(sidebar),
            ..Default::default()
        };
        let aside = WindowsChromePanelLayoutInput {
            panel_id: "lxapp-aside".to_string(),
            webtag_key: "app.lingxia.terminal-settings:pages/terminal-settings/index".to_string(),
            position: WindowsPanelPosition::Right,
            requested_size: Some(360),
            docked: true,
            overlay: false,
            maximized: false,
            main_surface: false,
        };
        let terminal = WindowsChromePanelLayoutInput {
            panel_id: "native:terminal:1".to_string(),
            webtag_key: String::new(),
            position: WindowsPanelPosition::Bottom,
            requested_size: None,
            docked: true,
            overlay: false,
            maximized: false,
            main_surface: true,
        };
        let attached = compute_attached_layout(client, &layout, &[aside, terminal]);

        assert_eq!(attached.panels.len(), 2);
        let aside_layout = attached
            .panels
            .iter()
            .find(|panel| panel.panel_id == "lxapp-aside")
            .unwrap();
        let terminal_layout = attached
            .panels
            .iter()
            .find(|panel| panel.panel_id == "native:terminal:1")
            .unwrap();
        assert!(aside_layout.rect.right > aside_layout.rect.left);
        assert!(terminal_layout.rect.right > terminal_layout.rect.left);
        assert_eq!(
            aside_layout.rect.left - terminal_layout.rect.right,
            attached_panel_handle_size()
        );
        assert_eq!(attached.main_region.top, attached.main_region.bottom);
    }

    #[test]
    fn collapsed_tabbar_click_keeps_its_group_owner() {
        let command = collapsed_sidebar_tabbar_click_command("home", 2);

        assert_eq!(command.payload["group"], "home");
        assert_eq!(command.payload["index"], 2);
    }
}

#[cfg(test)]
mod corner_tests {
    use super::{
        WindowsChromePanelLayoutInput, WindowsPanelPosition, WindowsShellNavigationBarLayout,
        WindowsShellWindowLayout, compute_attached_layout, compute_chrome_rects,
        workspace_corner_radii,
    };
    use windows::Win32::Foundation::RECT;

    const R: i32 = 10;

    fn client() -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        }
    }

    fn panel(id: &str, position: WindowsPanelPosition) -> WindowsChromePanelLayoutInput {
        WindowsChromePanelLayoutInput {
            panel_id: id.to_string(),
            webtag_key: format!("{id}:webtag"),
            position,
            requested_size: Some(240),
            docked: true,
            overlay: false,
            maximized: false,
            main_surface: false,
        }
    }

    #[test]
    fn main_only_rounds_all_four_workspace_corners() {
        let layout = WindowsShellWindowLayout::default();
        let rects = compute_chrome_rects(client(), &layout);

        assert_eq!(
            workspace_corner_radii(rects.content, rects.workspace, R),
            [R, R, R, R]
        );
    }

    #[test]
    fn navigation_bar_band_owns_main_top_corners() {
        let layout = WindowsShellWindowLayout {
            navigation_bar: Some(WindowsShellNavigationBarLayout {
                visible: true,
                title: "Page".to_string(),
                background_color: 0,
                text_color: 0,
                show_back_button: false,
                show_home_button: false,
                show_refresh_button: false,
                height: 38,
            }),
            ..Default::default()
        };
        let rects = compute_chrome_rects(client(), &layout);
        let navbar = rects.navigation_bar.unwrap();

        assert_eq!(
            workspace_corner_radii(navbar, rects.workspace, R),
            [R, R, 0, 0]
        );
        assert_eq!(
            workspace_corner_radii(rects.content, rects.workspace, R),
            [0, 0, R, R]
        );
    }

    #[test]
    fn right_aside_takes_right_exterior_corners() {
        let layout = WindowsShellWindowLayout::default();
        let attached = compute_attached_layout(
            client(),
            &layout,
            &[panel("aside", WindowsPanelPosition::Right)],
        );
        let silhouette = compute_chrome_rects(client(), &layout).workspace;

        assert_eq!(
            workspace_corner_radii(attached.main, silhouette, R),
            [R, 0, 0, R]
        );
        assert_eq!(
            workspace_corner_radii(attached.panels[0].rect, silhouette, R),
            [0, R, R, 0]
        );
    }

    #[test]
    fn left_aside_mirrors_corner_ownership() {
        let layout = WindowsShellWindowLayout::default();
        let attached = compute_attached_layout(
            client(),
            &layout,
            &[panel("aside", WindowsPanelPosition::Left)],
        );
        let silhouette = compute_chrome_rects(client(), &layout).workspace;

        assert_eq!(
            workspace_corner_radii(attached.main, silhouette, R),
            [0, R, R, 0]
        );
        assert_eq!(
            workspace_corner_radii(attached.panels[0].rect, silhouette, R),
            [R, 0, 0, R]
        );
    }

    #[test]
    fn bottom_aside_owns_full_width_bottom_corners() {
        let layout = WindowsShellWindowLayout::default();
        let attached = compute_attached_layout(
            client(),
            &layout,
            &[panel("terminal", WindowsPanelPosition::Bottom)],
        );
        let silhouette = compute_chrome_rects(client(), &layout).workspace;

        assert_eq!(
            workspace_corner_radii(attached.main, silhouette, R),
            [R, R, 0, 0]
        );
        assert_eq!(
            workspace_corner_radii(attached.panels[0].rect, silhouette, R),
            [0, 0, R, R]
        );
    }

    #[test]
    fn browser_aside_header_leaves_webview_top_square() {
        let layout = WindowsShellWindowLayout::default();
        let browser = WindowsChromePanelLayoutInput {
            panel_id: "browser-aside".to_string(),
            webtag_key: "app.lingxia.browser:aside".to_string(),
            position: WindowsPanelPosition::Right,
            requested_size: Some(320),
            docked: true,
            overlay: false,
            maximized: false,
            main_surface: false,
        };
        let attached = compute_attached_layout(client(), &layout, &[browser]);
        let silhouette = compute_chrome_rects(client(), &layout).workspace;
        let aside = &attached.panels[0];
        let header = aside.header_rect.unwrap();

        // The header band owns the panel's exterior top corner; the webview
        // below it (top clamped to the header bottom) keeps only the bottom.
        assert_eq!(workspace_corner_radii(header, silhouette, R), [0, R, 0, 0]);
        let webview = RECT {
            top: header.bottom,
            ..aside.rect
        };
        assert_eq!(workspace_corner_radii(webview, silhouette, R), [0, 0, R, 0]);
    }

    #[test]
    fn stacked_side_asides_round_only_the_outermost() {
        let layout = WindowsShellWindowLayout::default();
        let attached = compute_attached_layout(
            client(),
            &layout,
            &[
                panel("a-outer", WindowsPanelPosition::Right),
                panel("b-inner", WindowsPanelPosition::Right),
            ],
        );
        let silhouette = compute_chrome_rects(client(), &layout).workspace;
        let outer = attached
            .panels
            .iter()
            .find(|panel| panel.panel_id == "a-outer")
            .unwrap();
        let inner = attached
            .panels
            .iter()
            .find(|panel| panel.panel_id == "b-inner")
            .unwrap();

        assert_eq!(
            workspace_corner_radii(outer.rect, silhouette, R),
            [0, R, R, 0]
        );
        assert_eq!(workspace_corner_radii(inner.rect, silhouette, R), [0; 4]);
    }

    #[test]
    fn side_plus_bottom_asides_split_bottom_corners() {
        let layout = WindowsShellWindowLayout::default();
        let attached = compute_attached_layout(
            client(),
            &layout,
            &[
                panel("aside", WindowsPanelPosition::Right),
                panel("terminal", WindowsPanelPosition::Bottom),
            ],
        );
        let silhouette = compute_chrome_rects(client(), &layout).workspace;
        let aside = attached
            .panels
            .iter()
            .find(|panel| panel.panel_id == "aside")
            .unwrap();
        let terminal = attached
            .panels
            .iter()
            .find(|panel| panel.panel_id == "terminal")
            .unwrap();

        // The side aside spans the full workspace height, so it owns the
        // right corners; the bottom panel spans only the narrowed main region
        // and owns the remaining bottom-left arc.
        assert_eq!(
            workspace_corner_radii(aside.rect, silhouette, R),
            [0, R, R, 0]
        );
        assert_eq!(
            workspace_corner_radii(terminal.rect, silhouette, R),
            [0, 0, 0, R]
        );
        assert_eq!(
            workspace_corner_radii(attached.main, silhouette, R),
            [R, 0, 0, 0]
        );
    }

    #[test]
    fn maximized_panel_owns_all_corners_and_main_collapses() {
        let layout = WindowsShellWindowLayout::default();
        let mut maximized = panel("terminal", WindowsPanelPosition::Bottom);
        maximized.maximized = true;
        let attached = compute_attached_layout(client(), &layout, &[maximized]);
        let silhouette = compute_chrome_rects(client(), &layout).workspace;

        assert_eq!(
            workspace_corner_radii(attached.panels[0].rect, silhouette, R),
            [R, R, R, R]
        );
        // The collapsed main region is zero-area and must clip square.
        assert_eq!(workspace_corner_radii(attached.main, silhouette, R), [0; 4]);
    }

    #[test]
    fn floating_bottom_panel_never_coincides_with_the_silhouette() {
        let layout = WindowsShellWindowLayout::default();
        let mut floating = panel("panel", WindowsPanelPosition::Bottom);
        floating.docked = false;
        let attached = compute_attached_layout(client(), &layout, &[floating]);
        let silhouette = compute_chrome_rects(client(), &layout).workspace;

        // The floating card keeps a bottom margin, so the coincidence rule
        // yields squares; the caller assigns the free-standing card radius.
        assert_eq!(
            workspace_corner_radii(attached.panels[0].rect, silhouette, R),
            [0; 4]
        );
    }

    #[test]
    fn device_frame_surface_rounds_screen_bottom_corners_only() {
        // Device-frame mode: silhouette = the content window's client rect,
        // radius = the device screen radius; the webview starts below the
        // simulated status-bar strip, whose overlay owns the top arcs.
        let screen = RECT {
            left: 0,
            top: 0,
            right: 393,
            bottom: 852,
        };
        let webview = RECT { top: 54, ..screen };

        assert_eq!(workspace_corner_radii(webview, screen, 54), [0, 0, 54, 54]);
    }

    #[test]
    fn tiny_surface_clamps_radius() {
        let silhouette = RECT {
            left: 0,
            top: 0,
            right: 400,
            bottom: 12,
        };

        assert_eq!(
            workspace_corner_radii(silhouette, silhouette, R),
            [6, 6, 6, 6]
        );
    }

    #[test]
    fn zero_area_surface_has_square_clip() {
        let silhouette = RECT {
            left: 0,
            top: 0,
            right: 400,
            bottom: 300,
        };
        let collapsed = RECT {
            left: 0,
            top: 300,
            right: 400,
            bottom: 300,
        };

        assert_eq!(workspace_corner_radii(collapsed, silhouette, R), [0; 4]);
        assert_eq!(
            workspace_corner_radii(RECT::default(), silhouette, R),
            [0; 4]
        );
    }
}
