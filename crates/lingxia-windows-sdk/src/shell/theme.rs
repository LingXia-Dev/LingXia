//! Win11 theme detection (light/dark + system accent) for the shell palette.
//!
//! The values are read from the registry and cached. [`refresh`] re-reads them
//! so a live theme/accent change (`WM_SETTINGCHANGE` /
//! `WM_DWMCOLORIZATIONCOLORCHANGED`) repaints the shell in the new theme
//! without a restart. All accessors lazily initialize on first use, so a paint
//! that happens before any explicit refresh still sees the real system theme.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::{
    COLOR_3DFACE, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::{PCWSTR, w};

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static IS_DARK: AtomicBool = AtomicBool::new(false);
static MATERIAL_ENABLED: AtomicBool = AtomicBool::new(false);
static IS_HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);
static ACCENT_RGB: AtomicU32 = AtomicU32::new(0);
static SYSTEM_WINDOW_RGB: AtomicU32 = AtomicU32::new(0xffffff);
static SYSTEM_WINDOW_TEXT_RGB: AtomicU32 = AtomicU32::new(0x000000);
static SYSTEM_GRAY_TEXT_RGB: AtomicU32 = AtomicU32::new(0x6d6d6d);
static SYSTEM_HIGHLIGHT_RGB: AtomicU32 = AtomicU32::new(0x0078d4);
static SYSTEM_CONTROL_RGB: AtomicU32 = AtomicU32::new(0xf0f0f0);

#[derive(Clone, Copy)]
pub(super) struct SystemColors {
    pub window: u32,
    pub window_text: u32,
    pub gray_text: u32,
    pub highlight: u32,
    pub control: u32,
}

/// Re-read the system theme into the cache, after [`crate::system_appearance::refresh`]. Safe to
/// call from the UI thread on a settings/colorization change. Returns `true` when the cached
/// values actually changed (or were uninitialized), so callers only repaint on a real theme
/// change rather than on every unrelated `WM_SETTINGCHANGE` broadcast.
pub(super) fn refresh() -> bool {
    let dark = lingxia_platform::windows::windows_system_is_dark();
    let high_contrast = crate::system_appearance::high_contrast();
    let transparency = read_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("EnableTransparency"),
    );
    let material = !high_contrast && transparency != Some(0) && !energy_saver();
    let material_changed = MATERIAL_ENABLED.swap(material, Ordering::Relaxed) != material;
    let colors = read_system_colors();
    let accent = read_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"))
        .map(accent_abgr_to_rgb)
        .unwrap_or(colors.highlight);
    let prev_dark = IS_DARK.swap(dark, Ordering::Relaxed);
    let prev_accent = ACCENT_RGB.swap(accent, Ordering::Relaxed);
    let prev_high_contrast = IS_HIGH_CONTRAST.swap(high_contrast, Ordering::Relaxed);
    let window_changed = SYSTEM_WINDOW_RGB.swap(colors.window, Ordering::Relaxed) != colors.window;
    let window_text_changed =
        SYSTEM_WINDOW_TEXT_RGB.swap(colors.window_text, Ordering::Relaxed) != colors.window_text;
    let gray_text_changed =
        SYSTEM_GRAY_TEXT_RGB.swap(colors.gray_text, Ordering::Relaxed) != colors.gray_text;
    let highlight_changed =
        SYSTEM_HIGHLIGHT_RGB.swap(colors.highlight, Ordering::Relaxed) != colors.highlight;
    let control_changed =
        SYSTEM_CONTROL_RGB.swap(colors.control, Ordering::Relaxed) != colors.control;
    let colors_changed = window_changed
        || window_text_changed
        || gray_text_changed
        || highlight_changed
        || control_changed;
    let was_initialized = INITIALIZED.swap(true, Ordering::Relaxed);
    #[cfg(feature = "terminal-runtime")]
    if was_initialized && prev_dark != dark {
        lingxia::terminal::refresh_appearance_for_app(lxapp::host_appearance_dark());
    }
    !was_initialized
        || material_changed
        || prev_dark != dark
        || prev_accent != accent
        || prev_high_contrast != high_contrast
        || colors_changed
}

fn ensure_initialized() {
    if !INITIALIZED.load(Ordering::Relaxed) {
        refresh();
    }
}

/// Whether Win11 apps are currently in dark mode.
/// Whether the *system* is dark. Use it only where the OS is genuinely the
/// question — a Runner resolving a simulated "follow system", say.
pub(super) fn is_dark() -> bool {
    ensure_initialized();
    IS_DARK.load(Ordering::Relaxed)
}

/// The scheme the product's own chrome renders in: the user's light/dark
/// setting where they pinned one, the system otherwise. Every colour the shell
/// paints reads this, so a product pinned to light does not sit in a dark
/// frame because the OS is.
pub(super) fn chrome_is_dark() -> bool {
    ensure_initialized();
    lxapp::host_appearance_dark()
}

/// The system accent color as `0xRRGGBB` (the format `rgb_to_colorref` expects).
pub(super) fn system_accent() -> u32 {
    ensure_initialized();
    ACCENT_RGB.load(Ordering::Relaxed)
}

pub(super) fn is_high_contrast() -> bool {
    ensure_initialized();
    IS_HIGH_CONTRAST.load(Ordering::Relaxed)
}

pub(super) fn system_colors() -> SystemColors {
    ensure_initialized();
    SystemColors {
        window: SYSTEM_WINDOW_RGB.load(Ordering::Relaxed),
        window_text: SYSTEM_WINDOW_TEXT_RGB.load(Ordering::Relaxed),
        gray_text: SYSTEM_GRAY_TEXT_RGB.load(Ordering::Relaxed),
        highlight: SYSTEM_HIGHLIGHT_RGB.load(Ordering::Relaxed),
        control: SYSTEM_CONTROL_RGB.load(Ordering::Relaxed),
    }
}

/// `DWM\AccentColor` stores the accent little-endian as `0xAABBGGRR` (low byte
/// is red); repack to the shell's `0xRRGGBB`.
fn accent_abgr_to_rgb(value: u32) -> u32 {
    let r = value & 0xff;
    let g = (value >> 8) & 0xff;
    let b = (value >> 16) & 0xff;
    (r << 16) | (g << 8) | b
}

pub(super) fn sidebar_material_enabled() -> bool {
    ensure_initialized();
    MATERIAL_ENABLED.load(Ordering::Relaxed)
}

fn energy_saver() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: one writable SYSTEM_POWER_STATUS for the synchronous query.
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.SystemStatusFlag != 0
}

fn read_system_colors() -> SystemColors {
    unsafe {
        SystemColors {
            window: colorref_to_rgb(GetSysColor(COLOR_WINDOW)),
            window_text: colorref_to_rgb(GetSysColor(COLOR_WINDOWTEXT)),
            gray_text: colorref_to_rgb(GetSysColor(COLOR_GRAYTEXT)),
            highlight: colorref_to_rgb(GetSysColor(COLOR_HIGHLIGHT)),
            control: colorref_to_rgb(GetSysColor(COLOR_3DFACE)),
        }
    }
}

fn colorref_to_rgb(value: u32) -> u32 {
    let r = value & 0xff;
    let g = (value >> 8) & 0xff;
    let b = (value >> 16) & 0xff;
    (r << 16) | (g << 8) | b
}

fn read_dword(subkey: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::{accent_abgr_to_rgb, colorref_to_rgb};

    #[test]
    fn native_color_encodings_are_normalized_to_rgb() {
        assert_eq!(accent_abgr_to_rgb(0xff33_2211), 0x112233);
        assert_eq!(colorref_to_rgb(0x0033_2211), 0x112233);
    }
}
