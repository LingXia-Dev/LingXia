//! Native context menu helper for shell chrome features
//! (e.g. the terminal panel's right-click menu).
#![cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]

use std::sync::{Arc, OnceLock};

use crate::{WindowsDesignIcon, design_icons::design_icon_argb_premultiplied};
use lingxia_windows_contract::post_to_window_thread;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
    HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, MENUITEMINFOW, MF_CHECKED, MF_DISABLED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MIIM_BITMAP, SetForegroundWindow, SetMenuItemInfoW, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenu,
};
use windows::core::{PCSTR, PCWSTR, w};

/// Shows a popup menu at `screen` (screen coordinates) owned by `window`
/// (an HWND handle as returned through the webview layer). Marshalled onto
/// the window's UI thread; `on_select` receives the zero-based index of the
/// chosen item, and is not called when the menu is dismissed.
/// Shows a popup menu; `checked[i] == true` draws item `i` with a checkmark
/// (a shorter `checked` slice leaves later items unchecked).
pub fn show_context_menu_checked(
    window: isize,
    screen: (i32, i32),
    items: Vec<String>,
    checked: Vec<bool>,
    on_select: Arc<dyn Fn(usize) + Send + Sync>,
) {
    let entries = items
        .into_iter()
        .enumerate()
        .map(|(index, label)| ContextMenuEntry {
            separator: label.is_empty(),
            label,
            enabled: true,
            checked: checked.get(index).copied().unwrap_or(false),
            icon: None,
            icon_svg: None,
        })
        .collect();
    show_context_menu_entries(window, screen, entries, on_select);
}

#[derive(Debug, Clone)]
pub struct ContextMenuEntry {
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
    pub separator: bool,
    pub icon: Option<WindowsDesignIcon>,
    /// An SVG file drawn as a template in the menu's text colour, when `icon` is `None`.
    pub icon_svg: Option<String>,
}

impl ContextMenuEntry {
    pub fn item(label: String, enabled: bool, icon: WindowsDesignIcon) -> Self {
        Self {
            label,
            enabled,
            checked: false,
            separator: false,
            icon: Some(icon),
            icon_svg: None,
        }
    }

    pub fn svg_item(label: String, enabled: bool, icon_svg: String) -> Self {
        Self {
            label,
            enabled,
            checked: false,
            separator: false,
            icon: None,
            icon_svg: Some(icon_svg),
        }
    }

    pub fn separator() -> Self {
        Self {
            label: String::new(),
            enabled: false,
            checked: false,
            separator: true,
            icon: None,
            icon_svg: None,
        }
    }
}

pub fn show_context_menu_entries(
    window: isize,
    screen: (i32, i32),
    entries: Vec<ContextMenuEntry>,
    on_select: Arc<dyn Fn(usize) + Send + Sync>,
) {
    if entries.is_empty() {
        return;
    }
    post_to_window_thread(
        window,
        Box::new(move || {
            let hwnd = HWND(window as *mut core::ffi::c_void);
            apply_menu_appearance();
            let icon_tint = super::style::shell_palette().text_primary;
            unsafe {
                let Ok(menu) = CreatePopupMenu() else {
                    return;
                };
                let mut icon_bitmaps = Vec::new();
                for (index, entry) in entries.iter().enumerate() {
                    // Empty items render as separator lines; they keep their
                    // slot in the index space but are not selectable.
                    if entry.separator {
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                        continue;
                    }
                    let mut text: Vec<u16> =
                        literal_menu_label(&entry.label).encode_utf16().collect();
                    text.push(0);
                    let mut flags = MF_STRING;
                    if entry.checked {
                        flags |= MF_CHECKED;
                    }
                    if !entry.enabled {
                        flags |= MF_DISABLED | MF_GRAYED;
                    }
                    // Command ids are 1-based: TrackPopupMenu returns 0 for
                    // "dismissed without a choice".
                    let _ = AppendMenuW(menu, flags, index + 1, PCWSTR(text.as_ptr()));
                    if let Some(bitmap) = menu_icon_pixels(entry, icon_tint)
                        .and_then(|pixels| create_menu_icon_bitmap(&pixels))
                    {
                        let info = MENUITEMINFOW {
                            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                            fMask: MIIM_BITMAP,
                            hbmpItem: bitmap,
                            ..Default::default()
                        };
                        let _ = SetMenuItemInfoW(menu, (index + 1) as u32, false, &info);
                        icon_bitmaps.push(bitmap);
                    }
                }
                crate::menu_opening();
                // Required for the menu to dismiss when clicking elsewhere.
                let _ = SetForegroundWindow(hwnd);
                let chosen = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_TOPALIGN,
                    screen.0,
                    screen.1,
                    None,
                    hwnd,
                    None,
                );
                let _ = DestroyMenu(menu);
                for bitmap in icon_bitmaps {
                    let _ = DeleteObject(HGDIOBJ(bitmap.0));
                }
                let chosen = chosen.0 as usize;
                if chosen > 0 {
                    on_select(chosen - 1);
                }
            }
        }),
    );
}

/// Win32 treats `&` as a mnemonic marker. Context-menu labels come from the
/// localization catalog as literal text, so escape ampersands before passing
/// them to `AppendMenuW`.
fn literal_menu_label(label: &str) -> String {
    label.replace('&', "&&")
}

/// Win32 popup menus paint light regardless of the system theme unless the
/// process opts in through uxtheme's unexported `SetPreferredAppMode`
/// (ordinal 135, Windows 10 1903+) and flushes the cached menu theme
/// (ordinal 136). Forcing the mode per popup makes menus follow the chrome
/// scheme, which a product can pin against the system's.
fn apply_menu_appearance() {
    type ProcAddress = unsafe extern "system" fn() -> isize;
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    const DEFAULT: i32 = 0;
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    static UXTHEME: OnceLock<Option<(SetPreferredAppMode, FlushMenuThemes)>> = OnceLock::new();
    let Some((set_mode, flush)) = *UXTHEME.get_or_init(|| unsafe {
        let module = LoadLibraryW(w!("uxtheme.dll")).ok()?;
        let set_mode = GetProcAddress(module, PCSTR(135 as *const u8))?;
        let flush = GetProcAddress(module, PCSTR(136 as *const u8))?;
        Some((
            std::mem::transmute::<ProcAddress, SetPreferredAppMode>(set_mode),
            std::mem::transmute::<ProcAddress, FlushMenuThemes>(flush),
        ))
    }) else {
        return;
    };
    // High contrast draws menus from system colors; leave it to the OS.
    let mode = if super::theme::is_high_contrast() {
        DEFAULT
    } else if super::theme::chrome_is_dark() {
        FORCE_DARK
    } else {
        FORCE_LIGHT
    };
    unsafe {
        set_mode(mode);
        flush();
    }
}

/// Physical pixels at the chrome scale, matching the menu's text.
fn menu_icon_size() -> i32 {
    crate::dpi::px(16)
}

fn menu_icon_pixels(entry: &ContextMenuEntry, tint: u32) -> Option<Vec<u32>> {
    let size = menu_icon_size() as u32;
    match (&entry.icon, &entry.icon_svg) {
        (Some(icon), _) => {
            design_icon_argb_premultiplied(*icon, size, Some(tint)).map(|pixels| (*pixels).clone())
        }
        (None, Some(path)) => super::chrome::svg_argb_premultiplied(path, size, tint),
        (None, None) => None,
    }
}

fn create_menu_icon_bitmap(pixels: &[u32]) -> Option<HBITMAP> {
    let size = menu_icon_size();
    if pixels.len() != (size * size) as usize {
        return None;
    }
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        Some(bitmap)
    }
}

#[cfg(test)]
mod tests {
    use super::literal_menu_label;

    #[test]
    fn localized_menu_labels_preserve_literal_ampersands() {
        assert_eq!(
            literal_menu_label("Clean cache & Restart"),
            "Clean cache && Restart"
        );
        assert_eq!(literal_menu_label("清理缓存并重启"), "清理缓存并重启");
    }
}
