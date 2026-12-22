//! The system's light/dark scheme and high contrast, followed by every host: the shell's
//! palette is a reader of them like any page.

use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

/// Reads both again and tells the lxapps that follow the system. True when the scheme changed.
pub(crate) fn refresh() -> bool {
    lxapp::set_system_high_contrast(high_contrast());
    let changed = lingxia_platform::windows::refresh_windows_system_appearance();
    if changed {
        lxapp::refresh_auto_appearances();
    }
    changed
}

pub(crate) fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: SPI_GETHIGHCONTRAST fills the sized struct.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
    }
}
