//! What the user set in Windows that a page's environment carries.
use windows::Win32::Globalization::{
    GetLocaleInfoEx, GetUserDefaultLocaleName, LOCALE_IFIRSTDAYOFWEEK, LOCALE_STIMEFORMAT,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SPI_GETMESSAGEDURATION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{PCWSTR, s, w};

const LOCALE_NAME_MAX: usize = 85;

/// The user's BCP 47 locale.
pub(crate) fn locale() -> String {
    let mut name = [0u16; LOCALE_NAME_MAX];
    // SAFETY: a buffer of the documented maximum.
    let len = unsafe { GetUserDefaultLocaleName(&mut name) };
    if len <= 1 {
        return "en-US".into();
    }
    String::from_utf16_lossy(&name[..len as usize - 1])
}

fn locale_info(kind: u32) -> Option<String> {
    let mut buffer = [0u16; 128];
    // SAFETY: the user's locale (null name) into a stack buffer.
    let len = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(&mut buffer)) };
    (len > 1).then(|| String::from_utf16_lossy(&buffer[..len as usize - 1]))
}

/// `h23` when the user's time format is 24-hour (`H`), else `h12`.
pub(crate) fn hour_cycle() -> String {
    match locale_info(LOCALE_STIMEFORMAT) {
        Some(format) if format.contains('H') => "h23".into(),
        _ => "h12".into(),
    }
}

/// The user's IANA time zone name (via system `icu.dll`, Windows 10 1903+), or `None`.
pub(crate) fn time_zone() -> Option<String> {
    type UcalGetTz = unsafe extern "C" fn(
        *const u16,
        i32,
        *const std::ffi::c_char,
        *mut u16,
        i32,
        *mut i32,
    ) -> i32;

    let mut win_id = [0u16; 128];
    let mut bytes = (win_id.len() * std::mem::size_of::<u16>()) as u32;
    // SAFETY: stack-allocated UTF-16 buffer for the system time zone key name.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation"),
            w!("TimeZoneKeyName"),
            RRF_RT_REG_SZ,
            None,
            Some(win_id.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status.is_err() || bytes < 2 {
        return None;
    }
    // Cache the `icu.dll` entry point once per process to avoid leaking module refcounts.
    static UCAL_GET_TZ: std::sync::OnceLock<Option<UcalGetTz>> = std::sync::OnceLock::new();
    let convert = (*UCAL_GET_TZ.get_or_init(|| {
        // SAFETY: `icu.dll` is a system DLL present on Windows 10 1903+; kept loaded for the process.
        let icu = unsafe { LoadLibraryW(w!("icu.dll")) }.ok()?;
        let proc = unsafe { GetProcAddress(icu, s!("ucal_getTimeZoneIDForWindowsID")) }?;
        // SAFETY: `ucal_getTimeZoneIDForWindowsID` matches the C ICU signature above.
        Some(unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, UcalGetTz>(proc)
        })
    }))?;
    let mut iana = [0u16; 128];
    let mut err: i32 = 0;
    let len = unsafe {
        convert(
            win_id.as_ptr(),
            -1,
            std::ptr::null(),
            iana.as_mut_ptr(),
            iana.len() as i32,
            &mut err,
        )
    };
    if err > 0 || len <= 0 || (len as usize) > iana.len() {
        return None;
    }
    Some(String::from_utf16_lossy(&iana[..len as usize]))
}

/// 1 = Monday to 7 = Sunday; Windows counts 0 = Monday.
pub(crate) fn first_weekday() -> u8 {
    locale_info(LOCALE_IFIRSTDAYOFWEEK)
        .and_then(|day| day.trim().parse::<u8>().ok())
        .map_or(7, |monday_based| monday_based % 7 + 1)
}

/// "Show animations in Windows" is off.
pub(crate) fn reduce_motion() -> bool {
    let mut animate = windows::core::BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animate as *mut windows::core::BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && !animate.as_bool()
}

/// "Show notifications for" (Accessibility > Visual effects), in seconds; Windows' own 5 s is no
/// choice, so only a longer time holds a toast.
pub(crate) fn message_duration() -> Option<std::time::Duration> {
    let mut seconds = 0u32;
    // SAFETY: SPI_GETMESSAGEDURATION writes one ULONG.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETMESSAGEDURATION,
            0,
            Some((&mut seconds as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    (ok.is_ok() && seconds > 5).then(|| std::time::Duration::from_secs(seconds.into()))
}

pub(crate) fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: SPI_GETHIGHCONTRAST fills the sized struct.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Apps follow the dark theme ("AppsUseLightTheme" is 0).
pub(crate) fn system_dark() -> bool {
    personalization_disabled(w!("AppsUseLightTheme"))
}

pub(crate) fn reduce_transparency() -> bool {
    personalization_disabled(w!("EnableTransparency"))
}

// Missing preferences keep the default appearance and adaptive material.
fn personalization_disabled(name: PCWSTR) -> bool {
    let mut value = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: a DWORD into a sized stack value.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status.is_ok() && value == 0
}
