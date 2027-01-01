//! Windows SDK default shell UI.
//!
//! This module is the Windows counterpart of the Apple SDK shell: it owns
//! native window chrome, sidebar/tabbar/panel layout, and the host glue that
//! embeds LingXia WebViews into that native UI.

mod chrome;
pub mod clipboard;
pub mod context_menu;
mod runtime;
mod style;

#[cfg(feature = "browser-runtime")]
pub(crate) use runtime::install_start_page;

/// The panel card's colors. The terminal owns them — its scheme decides what
/// the card around it looks like — so both the real grid module and its stub
/// hand back the same shape and the painter never reaches past them.
#[derive(Clone, Copy)]
pub(crate) struct PanelChrome {
    pub surface: u32,
    pub header: u32,
    pub separator: u32,
    pub text: u32,
    pub text_muted: u32,
}

#[cfg(feature = "terminal-runtime")]
pub mod terminal_grid;
/// Terminal pane rendering lives behind `terminal-runtime` because it pulls
/// the terminal engine (`lingxia-terminal`). Hosts that enable the shell
/// chrome via `browser-runtime` but do not opt into a terminal (e.g. the
/// device-frame runner) must not carry that dependency, so provide inert
/// stubs for the handful of entry points the panel painter calls.
#[cfg(not(feature = "terminal-runtime"))]
pub mod terminal_grid {
    use windows::Win32::Foundation::RECT;

    pub(super) fn session_surface_background(_session_id: u64) -> Option<u32> {
        None
    }
    /// Never drawn without a terminal, but the painter is compiled either way.
    pub(crate) fn surface_chrome() -> super::PanelChrome {
        super::PanelChrome {
            surface: 0x1e1e1e,
            header: 0x252526,
            separator: 0x333333,
            text: 0xcccccc,
            text_muted: 0x8a8a8a,
        }
    }
    pub(super) fn set_panel_tab_title_rects(
        _panel_id: &str,
        _hwnd: isize,
        _titles: Vec<(u64, RECT)>,
    ) {
    }
}
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) mod terminal_drop;
#[cfg(feature = "terminal-runtime")]
mod terminal_gpu;
#[cfg(feature = "terminal-runtime")]
mod terminal_image_preview;
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) mod terminal_uia;
/// Without the terminal runtime there is no grid to composite, so the panel
/// painter's call compiles away to "GDI keeps it".
#[cfg(not(feature = "terminal-runtime"))]
mod terminal_gpu {
    use windows::Win32::Foundation::{HWND, RECT};

    pub(super) fn present(_: HWND, _: &str, _: RECT, _: [i32; 4], _: Option<(i32, i32)>) {}
}
pub(crate) mod terminal_panel;
pub mod text_input;
mod theme;

pub use chrome::{
    WindowsShellAddressBarLayout, WindowsShellAuxiliaryItemLayout, WindowsShellAuxiliaryTabs,
    WindowsShellFooterActionLayout, WindowsShellHeaderActionLayout,
    WindowsShellNavigationBarLayout, WindowsShellSidebarActionSource, WindowsShellTabBarItemLayout,
    WindowsShellTabBarLayout, WindowsShellTabBarPosition, WindowsShellWindowLayout,
};
// Inline address-bar editing exists only for self browser tabs.
#[cfg(feature = "browser-runtime")]
pub use chrome::begin_address_edit;

pub(crate) use chrome::shell_chrome_dirty_rects;
pub(crate) use chrome::{ChromeItem, chrome_items};
pub(crate) use chrome::{
    PHONE_SWITCHER_SHEET_RADIUS, PhoneTabSwitcherHit, PhoneTabSwitcherLayout,
    paint_phone_tab_switcher, paint_shell_notice, phone_tab_click_command, phone_tab_close_command,
    phone_tab_switcher_hit, phone_tab_switcher_layout,
};
pub(crate) use chrome::{
    SidebarPeekLayout, SidebarShortcut, compose_sidebar_peek_pixels, is_sidebar_peek_command,
    paint_sidebar_peek, sidebar_peek_dismisses, sidebar_peek_layout, sidebar_shortcut,
    sidebar_toggle_command,
};
pub(crate) use chrome::{
    TabbarOverflowHit, TabbarOverflowLayout, paint_tab_capsule_overlay, paint_tabbar_overflow,
    tab_capsule_overflow_layout, tabbar_overflow_hit, tabbar_overflow_layout,
};
pub(crate) use chrome::{
    aside_tab_drag_source, set_aside_tab_drop_targeted, sidebar_drop_rect, sidebar_material_rect,
    terminal_tab_drag_source,
};
pub(crate) use chrome::{
    bottom_tabbar_rect, collapsed_sidebar_tabbar_click_command, collapsed_sidebar_tabbar_popup,
    collapsed_sidebar_tabbar_popup_hit, navigation_bar_rect, paint_collapsed_sidebar_tabbar_popup,
    paint_navigation_bar_overlay, paint_opaque_tabbar_overlay, paint_sidebar_tooltip,
    paint_transparent_tabbar_overlay, rail_expand_hit, sidebar_rail_tooltip_radius,
    sidebar_tabbar_popup_radius, sidebar_tooltip, terminal_link_tooltip, top_navbar_rect,
    transparent_tabbar_overlay_rect,
};
pub(crate) use chrome::{
    collapsed_aside_handle_hit, drag_ghost_colors, main_aside_drop_rect, sidebar_resize_edge,
};
pub(crate) use chrome::{floating_tabbar_overlay_rect, paint_floating_tabbar_overlay};
pub(crate) use runtime::{
    aside_tab_drag_label, aside_tab_promotable, cancel_sidebar_drag, demote_lxapp_main,
    promote_aside_tab, set_sidebar_drag_width, sidebar_main_drag_label, sidebar_main_drag_source,
};

pub(crate) use chrome::painting;
#[cfg(test)]
pub(crate) use chrome::{bottom_tabbar, phone_list};
pub(crate) use chrome::{draw_frame_button_glyphs, window_frame_button_rects};
pub(crate) use chrome::{workspace_corner_radii, workspace_silhouette_rect};
pub(crate) use runtime::{
    apply_windows_host_color_mode, apply_windows_layout_plan, close_managed_surface_for_api,
    handle_activate_browser_tab, handle_close_browser_tab, handle_managed_aside_event,
    handle_open_url_request, lxapp_main_shown, move_lxapp_region_for_api,
    open_managed_native_surface_for_api, request_lxapp_main_activation, request_related_shell_sync,
    restyle_frame_bars, set_managed_surface_visible_for_api, set_runtime_shell_pins,
    set_runtime_sidebar_actions, sync_related_shell_layouts, take_lxapp_main_activation,
};

#[cfg(feature = "device-frame")]
pub(crate) fn draw_icon_from_path(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    path: &str,
    rect: windows::Win32::Foundation::RECT,
    size: u32,
) -> bool {
    chrome::draw_icon_from_path(hdc, path, rect, size)
}

/// Height of the shell-owned top caption strip. Lxapp navigation bars belong
/// to the main region below it; browser address chrome may use this strip.
pub(crate) fn shell_top_bar_height() -> i32 {
    style::shell_top_bar_height()
}

/// Corner radius of the rounded workspace silhouette (the content card).
pub(crate) fn shell_content_radius() -> i32 {
    style::shell_content_radius()
}

/// Corner radius of free-standing (floating) panel cards.
pub(crate) fn shell_panel_radius() -> i32 {
    style::shell_panel_radius()
}

/// What a page card's webview shows outside its rounded corners: the shell and the card's edge.
pub(crate) fn page_card_corner_outside() -> lingxia_webview::platform::windows::CornerOutside {
    let palette = style::shell_palette();
    lingxia_webview::platform::windows::CornerOutside {
        backdrop: 0xff00_0000 | palette.window_background,
        edge: palette.page_edge,
    }
}

/// Re-read the Win11 light/dark + system-accent theme into the shell palette
/// cache. Returns `true` when the values changed, so the window proc can
/// repaint only on a real theme change.
pub(crate) fn refresh_system_theme() -> bool {
    theme::refresh()
}

#[cfg(feature = "browser-shell")]
pub(crate) use runtime::handle_menu_bar_surface_action;
#[cfg(feature = "browser-runtime")]
pub(crate) use runtime::open_declared_browser;
#[cfg(feature = "terminal-runtime")]
pub(crate) use runtime::open_declared_terminal;
#[cfg(feature = "browser-shell")]
pub(crate) use runtime::press_presented_address_action_key;
#[cfg(feature = "device-frame")]
pub(crate) use runtime::tab_capsule_cover;
pub(crate) use runtime::{
    configure_static_settings_source, open_home_app_with_target, open_self_browser,
    prime_lxapp_shell_layout, set_shell_owner_app_id, uncover_lxapp_main, update_surface_portrait,
    update_surface_width,
};
pub(crate) use runtime::{
    go_back_from_keyboard, restore_maximized_aside_from_keyboard, toggle_lxapp_aside_from_keyboard,
};

pub fn set_windows_default_shell_tabbar_position(position: WindowsShellTabBarPosition) {
    runtime::set_default_tabbar_position(position);
}

pub fn set_windows_shell_tabbar_position(appid: &str, position: WindowsShellTabBarPosition) {
    runtime::set_tabbar_position(appid, position);
}

#[cfg(feature = "device-frame")]
pub(crate) fn set_windows_shell_tabbar_position_on_window_thread(
    appid: &str,
    position: WindowsShellTabBarPosition,
) {
    runtime::set_tabbar_position_on_window_thread(appid, position);
}

/// The shell window/chrome background color (`0xRRGGBB`), adapting to the
/// system light/dark theme. Runners use it to tint the device frame's rounded
/// screen corners so they blend with the surrounding chrome (status-bar area +
/// tab bar) instead of reading as hard dark wedges.
pub fn windows_shell_background_color() -> u32 {
    style::shell_palette().window_background
}

/// Whether Windows apps currently render dark. Runners use it to resolve a
/// "follow system" simulated appearance into the icon actually shown.
pub fn windows_system_dark_mode() -> bool {
    theme::is_dark()
}

/// What lies over the system material behind the sidebar.
#[derive(Clone, Copy)]
pub(crate) struct SidebarMaterial {
    /// `0xRRGGBB`.
    pub ground: u32,
    /// Its opacity over the material, of 255.
    pub alpha: u32,
    pub dark: bool,
}

/// `None` where the sidebar is solid. It is with a host theme: the window ground beside it is, and
/// the material's own grey would part the two by a seam.
pub(crate) fn sidebar_material() -> Option<SidebarMaterial> {
    if !theme::sidebar_material_enabled() || lxapp::theme::host_looks().is_some() {
        return None;
    }
    let palette = style::shell_palette();
    let ground = palette.sidebar_background;
    let dark = theme::chrome_is_dark();
    Some(SidebarMaterial {
        ground,
        alpha: style::share_over_material(ground, &palette, dark),
        dark,
    })
}

pub(crate) fn windows_shell_frame_colors() -> (u32, u32, bool) {
    let palette = style::shell_palette();
    (
        palette.window_background,
        palette.frame_button_icon,
        theme::chrome_is_dark(),
    )
}
#[cfg(feature = "terminal-runtime")]
pub(crate) use terminal_panel::install_terminal_automation_authority;
pub(crate) use terminal_panel::{
    MouseButton, begin_divider_drag, begin_pane_drag, begin_terminal_mouse,
    begin_terminal_selection, close_pane_at, divider_orientation_at, drag_terminal_tab,
    end_divider_drag, end_pane_drag, end_terminal_mouse, end_terminal_selection,
    hover_terminal_mouse, is_terminal_panel, open_terminal_link_in, pane_drag_handle_at,
    pane_hover_rect, scroll_pane_at, select_terminal_row_on_triple_click, select_terminal_word,
    shows_terminal_link_at, terminal_cell_at, terminal_mouse_held, update_divider_drag,
    update_pane_drag, update_terminal_mouse, update_terminal_selection,
};

#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
pub(crate) use terminal_gpu::hide_panel as hide_terminal_surface;
#[cfg(feature = "terminal-runtime")]
pub(crate) use terminal_grid::{TerminalImageHit, image_hit_at as terminal_image_hit_at};
#[cfg(feature = "terminal-runtime")]
pub(crate) use terminal_image_preview::{
    restyle as restyle_terminal_image_preview, show as show_terminal_image_preview,
};
#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
pub(crate) use terminal_panel::close_terminal_search;

#[cfg(feature = "terminal-runtime")]
pub(crate) fn terminal_preview_image(
    hit: TerminalImageHit,
) -> Option<terminal_grid::TerminalPreviewImage> {
    terminal_grid::preview_image(hit)
}

#[cfg(feature = "shell-chrome")]
pub(crate) use terminal_panel::{clear_terminal_link, hover_terminal_link};

/// Registers the Windows SDK default shell.
///
/// Must run before the first window is created so hosts get the custom
/// borderless frame and shell event routing.
pub(crate) fn install() {
    chrome::install();
    runtime::install();
}
