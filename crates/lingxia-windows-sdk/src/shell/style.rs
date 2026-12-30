use std::sync::{Arc, Mutex};

/// Side and bottom clearance around the elevated desktop content card. Its
/// top edge stays flush with the first sidebar row below the caption band.
pub(super) fn shell_content_inset() -> i32 {
    crate::dpi::px(12)
}

/// Separation belongs only between independently resizable main/aside panes.
pub(super) fn shell_panel_gap() -> i32 {
    crate::dpi::px(8)
}

/// Radius of the elevated content wrapper and its shadow. Windowed WebView2
/// content remains rectangular, but the wrapper is still visible while a
/// surface is loading and around native/attached regions.
pub(super) fn shell_content_radius() -> i32 {
    crate::dpi::px(10)
}

pub(super) fn shell_panel_radius() -> i32 {
    crate::dpi::px(14)
}

pub(super) const SHELL_BADGE_RED: u32 = 0xff3b30;

/// What rows and dividers draw on one ground: steps of it in a host theme, so they show on a
/// shell lighter than the page as well as on a darker one.
#[derive(Clone, Copy)]
pub(super) struct Steps {
    /// `0xAARRGGBB`: opaque in a host theme, a translucent wash without one.
    pub hovered: u32,
    pub pressed: u32,
    pub selected: u32,
    pub line: u32,
}

/// Themed shell palette, derived at paint time from the Win11 light/dark
/// setting and the system accent (see [`super::theme`]). Fields are
/// `0xRRGGBB` - the format `rgb_to_colorref` expects - unless noted.
#[derive(Clone, Copy)]
pub(super) struct ShellPalette {
    /// The ground around pages: window, sidebar, rail and gutters.
    pub window_background: u32,
    pub on_shell: Steps,
    /// What lies under a page until it paints: the page card and the docked asides.
    pub page_floor: u32,
    pub on_page: Steps,
    /// The hairline round a page card, where the shell and the page do not part without one.
    pub page_edge: Option<u32>,
    /// Menus, hints and sheets floating over the shell and its pages.
    pub overlay_background: u32,
    pub on_overlay: Steps,
    /// A bar on a page: the phone browser's and the floating tab bar.
    pub panel_background: u32,
    pub sidebar_background: u32,
    pub text_primary: u32,
    pub text_muted: u32,
    pub accent: u32,
    pub divider: u32,
    /// Inset control surface (phone URL pill / input field) that reads against
    /// a `panel_background` card.
    pub control_surface: u32,
    /// Quiet desktop address capsule on the shell's first layer.
    pub address_background: u32,
    pub frame_button_icon: u32,
    pub frame_button_hovered: u32,
    pub frame_button_pressed: u32,
    pub sidebar_header_text: u32,
}

fn composite_argb(argb: u32, background: u32) -> u32 {
    let alpha = argb >> 24;
    let foreground = argb & 0x00ff_ffff;
    let blend = |shift: u32| {
        let foreground = (foreground >> shift) & 0xffu32;
        let background = (background >> shift) & 0xffu32;
        ((foreground * alpha + background * (255 - alpha) + 127) / 255) << shift
    };
    blend(16) | blend(8) | blend(0)
}

/// Opaque equivalents of the WinUI common theme resources. The custom GDI
/// renderer cannot consume XAML brushes, so translucent Fluent tokens are
/// composited over `SolidBackgroundFillColorBase` before painting.
fn fluent_shell_palette(dark: bool, accent: u32) -> ShellPalette {
    let (
        window_background,
        panel_fill,
        selection_fill,
        text_primary_fill,
        text_muted_fill,
        divider_fill,
        control_fill,
    ) = if dark {
        (
            0x202020,
            0x0dff_ffff,
            0x1aff_ffff,
            0xffff_ffff,
            0xc5ff_ffff,
            0x15ff_ffff,
            0x0fff_ffff,
        )
    } else {
        (
            0xf3f3f3,
            0xb3ff_ffff,
            0x1400_0000,
            0xe400_0000,
            0x9e00_0000,
            0x0f00_0000,
            0xb3ff_ffff,
        )
    };
    let panel_background = composite_argb(panel_fill, window_background);
    let selection_background = composite_argb(selection_fill, window_background);
    let text_primary = composite_argb(text_primary_fill, window_background);
    let text_muted = composite_argb(text_muted_fill, window_background);
    let divider = composite_argb(divider_fill, window_background);
    let control_surface = composite_argb(control_fill, window_background);
    let steps = Steps {
        hovered: wash(dark),
        pressed: wash(dark),
        selected: selection_background,
        line: divider,
    };
    ShellPalette {
        window_background,
        on_shell: steps,
        page_floor: panel_background,
        on_page: steps,
        page_edge: None,
        overlay_background: panel_background,
        on_overlay: steps,
        panel_background,
        sidebar_background: window_background,
        text_primary,
        text_muted,
        accent,
        divider,
        control_surface,
        address_background: control_surface,
        frame_button_icon: text_primary,
        frame_button_hovered: darken_rgb(window_background, FRAME_BUTTON_HOVER_OVERLAY),
        frame_button_pressed: darken_rgb(window_background, FRAME_BUTTON_PRESSED_OVERLAY),
        sidebar_header_text: text_muted,
    }
}

fn high_contrast_shell_palette(colors: super::theme::SystemColors, dark: bool) -> ShellPalette {
    let steps = Steps {
        hovered: wash(dark),
        pressed: wash(dark),
        selected: colors.control,
        line: colors.window_text,
    };
    ShellPalette {
        window_background: colors.window,
        on_shell: steps,
        page_floor: colors.window,
        on_page: steps,
        page_edge: Some(colors.window_text),
        overlay_background: colors.window,
        on_overlay: steps,
        panel_background: colors.window,
        sidebar_background: colors.window,
        text_primary: colors.window_text,
        text_muted: colors.gray_text,
        accent: colors.highlight,
        divider: colors.window_text,
        control_surface: colors.control,
        address_background: colors.control,
        frame_button_icon: colors.window_text,
        frame_button_hovered: darken_rgb(colors.window, FRAME_BUTTON_HOVER_OVERLAY),
        frame_button_pressed: darken_rgb(colors.window, FRAME_BUTTON_PRESSED_OVERLAY),
        sidebar_header_text: colors.window_text,
    }
}

/// The host theme's roles the shell paints with, as `0xRRGGBB`.
#[derive(Clone, Copy)]
struct HostRoles {
    shell: u32,
    on_shell: Steps,
    canvas: u32,
    on_canvas: Steps,
    page_edge: Option<u32>,
    surface: u32,
    overlay: u32,
    on_overlay: Steps,
    text: u32,
    text_muted: u32,
    accent: u32,
    line: u32,
}

fn rgb(color: lingxia_theme::Rgba) -> u32 {
    let [r, g, b, _] = color.0;
    u32::from_be_bytes([0, r, g, b])
}

fn rgba(color: u32) -> lingxia_theme::Rgba {
    let [_, r, g, b] = color.to_be_bytes();
    lingxia_theme::Rgba([r, g, b, 0xff])
}

/// How much of `ground` lies over Mica, of 255, so the palette's text reads on it.
pub(super) fn share_over_material(ground: u32, palette: &ShellPalette, dark: bool) -> u32 {
    // Further than Mica strays from its own colour.
    let worst = if dark { 0x333333 } else { 0xd6d6d6 };
    let share = lingxia_theme::share_over(
        rgba(ground),
        rgba(palette.text_primary),
        rgba(palette.text_muted),
        rgba(worst),
    );
    (share * 255.0).round() as u32
}

/// What a symbol needs against its ground to be made out.
const SYMBOL_CONTRAST: f64 = 3.0;

/// `None` without a host theme: the shell keeps Fluent colours and the system accent. Kept while
/// the theme, look and contrast stay, since one paint asks for it dozens of times.
fn host_roles(dark: bool) -> Option<HostRoles> {
    type Kept = (Arc<lingxia_theme::ThemeLooks>, bool, bool, HostRoles);
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let looks = lxapp::theme::host_looks()?;
    let strong = lxapp::theme::high_contrast();
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((of, in_dark, in_strong, roles)) = kept.as_ref()
        && Arc::ptr_eq(of, &looks)
        && (*in_dark, *in_strong) == (dark, strong)
    {
        return Some(*roles);
    }
    let roles = resolve_host_roles(&looks, dark, strong);
    *kept = Some((looks, dark, strong, roles));
    Some(roles)
}

fn resolve_host_roles(looks: &lingxia_theme::ThemeLooks, dark: bool, strong: bool) -> HostRoles {
    use lingxia_theme::Role;
    let role = |role| rgb(looks.role(role, dark, strong));
    let steps = |ground| {
        let steps = looks.on_ground(ground, dark, strong);
        Steps {
            hovered: 0xff00_0000 | rgb(steps.hovered),
            pressed: 0xff00_0000 | rgb(steps.pressed),
            selected: rgb(steps.selected),
            line: rgb(steps.line),
        }
    };
    HostRoles {
        shell: role(Role::Shell),
        on_shell: steps(Role::Shell),
        canvas: role(Role::Canvas),
        on_canvas: steps(Role::Canvas),
        page_edge: looks
            .page_edge(dark, strong)
            .filter(|edge| edge.0[3] > 0)
            .map(rgb),
        surface: role(Role::Surface),
        overlay: role(Role::SurfaceOverlay),
        on_overlay: steps(Role::SurfaceOverlay),
        text: role(Role::Text),
        text_muted: role(Role::TextMuted),
        accent: role(Role::Accent),
        line: role(Role::Line),
    }
}

/// The floor of the host's own pages. `None` without a host theme leaves the caller on its own
/// system colour rather than guessing a page colour.
pub(super) fn declared_page_background() -> Option<u32> {
    let dark = super::theme::chrome_is_dark();
    lxapp::theme::host_role(lingxia_theme::Role::Canvas, dark).map(rgb)
}

pub(super) fn page_background(appid: &str) -> Option<u32> {
    lxapp::theme::floor_of(appid, "")
        .map(rgb)
        .or_else(declared_page_background)
}

/// The system accent where it stands out on the selected row, else lightened or darkened until it
/// does. That row is the ground closest to it: what shows there shows on every other one.
fn accent_seen_on(row: u32, accent: u32) -> u32 {
    static KEPT: Mutex<Option<(u32, u32, u32)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((on, of, seen)) = *kept
        && (on, of) == (row, accent)
    {
        return seen;
    }
    let seen = rgb(lingxia_theme::ensure_contrast(
        rgba(accent),
        rgba(row),
        SYMBOL_CONTRAST,
    ));
    *kept = Some((row, accent, seen));
    seen
}

fn palette_for(dark: bool, accent: u32, roles: Option<HostRoles>) -> ShellPalette {
    let mut palette = fluent_shell_palette(dark, accent);
    let Some(roles) = roles else {
        palette.accent = accent_seen_on(palette.on_shell.selected, accent);
        return palette;
    };
    palette.window_background = roles.shell;
    palette.sidebar_background = roles.shell;
    palette.on_shell = roles.on_shell;
    palette.frame_button_hovered = roles.on_shell.hovered & 0x00ff_ffff;
    palette.frame_button_pressed = roles.on_shell.pressed & 0x00ff_ffff;
    palette.page_floor = roles.canvas;
    palette.on_page = roles.on_canvas;
    palette.page_edge = roles.page_edge;
    palette.overlay_background = roles.overlay;
    palette.on_overlay = roles.on_overlay;
    palette.panel_background = roles.surface;
    palette.control_surface = roles.surface;
    palette.address_background = roles.surface;
    palette.text_primary = roles.text;
    palette.frame_button_icon = roles.text;
    palette.text_muted = roles.text_muted;
    palette.sidebar_header_text = roles.text_muted;
    palette.accent = roles.accent;
    palette.divider = roles.line;
    palette
}

/// The active palette for the current system theme. Its parts are cached, so
/// call sites can read it per-draw without querying system APIs.
pub(super) fn shell_palette() -> ShellPalette {
    let dark = super::theme::chrome_is_dark();
    if super::theme::is_high_contrast() {
        return high_contrast_shell_palette(super::theme::system_colors(), dark);
    }
    palette_for(dark, super::theme::system_accent(), host_roles(dark))
}

/// Hover wash (`0xAARRGGBB`) for interactive chrome; an alpha overlay reads
/// correctly on any surface, including colored lxapp navigation bars.
pub(super) fn hover_overlay() -> u32 {
    wash(super::theme::chrome_is_dark())
}

fn wash(dark: bool) -> u32 {
    if dark { 0x12ffffff } else { 0x0f000000 }
}

/// System red of the Win11 close button when hovered (#C42B1C).
pub(super) const SHELL_CLOSE_HOVER: u32 = 0xc42b1c;

/// Slightly darker close-button red while pressed.
pub(super) const SHELL_CLOSE_PRESSED: u32 = 0xb22a1b;

/// Black-overlay strength (percent) for hovered minimize/maximize buttons
/// (Win11 light theme: ~6% black).
const FRAME_BUTTON_HOVER_OVERLAY: u32 = 6;

/// Black-overlay strength (percent) for pressed minimize/maximize buttons.
const FRAME_BUTTON_PRESSED_OVERLAY: u32 = 9;

/// Blends `percent`% black into an `0xRRGGBB` color.
fn darken_rgb(rgb: u32, percent: u32) -> u32 {
    let blend = |channel: u32| channel * (100 - percent) / 100;
    (blend((rgb >> 16) & 0xff) << 16) | (blend((rgb >> 8) & 0xff) << 8) | blend(rgb & 0xff)
}

/// Height of the terminal panel header (tab strip + maximize) row.
pub(super) fn terminal_header_height() -> i32 {
    crate::dpi::px(34)
}

// The terminal card's colors — surface, header, separator and both text
// weights — are not constants: they are derived from the scheme in effect by
// `lingxia_terminal_config::runtime::current_chrome()`, which the Apple host
// reads too. Fixing them here left a hardcoded dark strip attached to a light
// terminal every time someone changed a theme.

/// Corner radius of the active tab's top-rounded pill; shared with the
/// macOS tab rail so both platforms draw the same shape.
pub(super) fn terminal_tab_radius() -> i32 {
    crate::dpi::px(8)
}

/// Maximum width of one header tab; tabs shrink evenly below this.
pub(super) fn terminal_tab_max_width() -> i32 {
    crate::dpi::px(190)
}

pub(super) fn terminal_tab_gap() -> i32 {
    crate::dpi::px(4)
}

/// Top inset of tabs inside the header; doubles as the draggable divider
/// thickness of a docked panel (`attached_panel_handle_size()` in
/// lingxia-webview), so tab clicks never collide with resize drags.
pub(super) fn terminal_tab_top_inset() -> i32 {
    crate::dpi::px(5)
}

/// Side length of the square header buttons (new tab, maximize).
pub(super) fn terminal_header_button_size() -> i32 {
    crate::dpi::px(22)
}

/// Width of the close-glyph hit area inside the active tab.
pub(super) fn terminal_tab_close_width() -> i32 {
    crate::dpi::px(20)
}

pub(super) fn terminal_header_padding() -> i32 {
    crate::dpi::px(8)
}

/// Segoe Fluent Icons "Add" glyph for the new-tab button.
pub(super) const GLYPH_ADD: &str = "\u{e710}";

/// Compact Arc-style caption strip.
pub(super) fn shell_top_bar_height() -> i32 {
    crate::dpi::px(32)
}

/// Win11 caption-button width.
pub(super) fn window_button_width() -> i32 {
    crate::dpi::px(46)
}

/// Caption glyph size.
pub(super) const WINDOW_BUTTON_GLYPH_POINT_SIZE: i32 = 9;

pub(super) const GLYPH_MINIMIZE: &str = "\u{e921}";

pub(super) const GLYPH_MAXIMIZE: &str = "\u{e922}";

pub(super) const GLYPH_RESTORE: &str = "\u{e923}";

pub(super) const GLYPH_CLOSE: &str = "\u{e8bb}";

pub(super) const GLYPH_PANEL_EXPAND: &str = "\u{e740}";
pub(super) const GLYPH_PANEL_SHRINK: &str = "\u{e73f}";

pub(super) const GLYPH_NAV_BACK: &str = "\u{e72b}";

pub(super) const GLYPH_NAV_FORWARD: &str = "\u{e72a}";

pub(super) const GLYPH_NAV_RELOAD: &str = "\u{e72c}";

pub(super) const GLYPH_NAV_HOME: &str = "\u{e80f}";

#[cfg(test)]
mod tests {
    use super::{HostRoles, Steps, high_contrast_shell_palette, palette_for, rgba};
    use crate::shell::theme::SystemColors;
    use lingxia_theme::contrast;

    fn steps(base: u32) -> Steps {
        Steps {
            hovered: 0xff00_0000 | (base + 1),
            pressed: 0xff00_0000 | (base + 2),
            selected: base + 3,
            line: base + 4,
        }
    }

    #[test]
    fn a_host_theme_keeps_the_shell_the_pages_and_what_floats_apart() {
        let roles = HostRoles {
            shell: 0x100000,
            on_shell: steps(0x100000),
            canvas: 0x200000,
            on_canvas: steps(0x200000),
            page_edge: Some(0x250000),
            surface: 0x300000,
            overlay: 0x400000,
            on_overlay: steps(0x400000),
            text: 0xF0F1F2,
            text_muted: 0xA0A1A2,
            accent: 0x304FFE,
            line: 0x303132,
        };

        let palette = palette_for(true, 0xABCDEF, Some(roles));

        assert_eq!(palette.window_background, 0x100000);
        assert_eq!(palette.sidebar_background, 0x100000);
        assert_eq!(palette.on_shell.selected, 0x100003);
        assert_eq!(palette.frame_button_hovered, 0x100001);
        assert_eq!(palette.frame_button_pressed, 0x100002);
        assert_eq!(palette.page_floor, 0x200000);
        assert_eq!(palette.on_page.selected, 0x200003);
        assert_eq!(palette.page_edge, Some(0x250000));
        assert_eq!(palette.overlay_background, 0x400000);
        assert_eq!(palette.on_overlay.line, 0x400004);
        assert_eq!(palette.panel_background, 0x300000);
        assert_eq!(palette.address_background, 0x300000);
        assert_eq!(palette.text_primary, 0xF0F1F2);
        assert_eq!(palette.text_muted, 0xA0A1A2);
        assert_eq!(palette.accent, 0x304FFE);
        assert_eq!(palette.divider, 0x303132);
    }

    #[test]
    fn absent_dark_theme_uses_fluent_dark_defaults() {
        let palette = palette_for(true, 0xABCDEF, None);

        assert_eq!(palette.window_background, 0x202020);
        assert_eq!(palette.panel_background, 0x2B2B2B);
        assert_eq!(palette.text_primary, 0xFFFFFF);
        assert_eq!(palette.text_muted, 0xCCCCCC);
        assert_eq!(palette.divider, 0x323232);
        assert_eq!(palette.on_shell.selected, 0x373737);
        assert_eq!(palette.page_edge, None);
        assert_eq!(palette.accent, 0xABCDEF);
    }

    #[test]
    fn the_system_accent_stands_out_on_the_selected_row() {
        const BLUE: u32 = 0x0078d4;
        const NAVY: u32 = 0x00188f;
        const YELLOW: u32 = 0xffb900;
        const GREY: u32 = 0x69797e;
        for dark in [false, true] {
            for accent in [BLUE, NAVY, YELLOW, GREY] {
                let palette = palette_for(dark, accent, None);
                let seen = contrast(rgba(palette.accent), rgba(palette.on_shell.selected));
                assert!(
                    seen >= 3.0,
                    "{accent:06x}, dark {dark}: {:06x} has {seen:.2}",
                    palette.accent
                );
            }
        }
        // One that does already is the user's own colour, to the bit.
        assert_eq!(palette_for(false, BLUE, None).accent, BLUE);
        assert_eq!(palette_for(false, NAVY, None).accent, NAVY);
        assert_eq!(palette_for(true, YELLOW, None).accent, YELLOW);
    }

    #[test]
    fn contrast_theme_uses_system_colors() {
        let palette = high_contrast_shell_palette(
            SystemColors {
                window: 0x010203,
                window_text: 0x111213,
                gray_text: 0x212223,
                highlight: 0x313233,
                control: 0x414243,
            },
            true,
        );

        assert_eq!(palette.window_background, 0x010203);
        assert_eq!(palette.panel_background, 0x010203);
        assert_eq!(palette.page_edge, Some(0x111213));
        assert_eq!(palette.text_primary, 0x111213);
        assert_eq!(palette.text_muted, 0x212223);
        assert_eq!(palette.accent, 0x313233);
        assert_eq!(palette.on_shell.selected, 0x414243);
        assert_eq!(palette.control_surface, 0x414243);
    }
}
