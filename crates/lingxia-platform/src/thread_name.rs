/// The calling thread's name as the system keeps it. `std::thread::current()` panics in a callback
/// that comes once the thread's own data is gone, which is when a panic hook may have to ask.
pub fn thread_name() -> Option<String> {
    system_name().filter(|name| !name.is_empty())
}

#[cfg(windows)]
fn system_name() -> Option<String> {
    use ::windows::Win32::Foundation::{HLOCAL, LocalFree};
    use ::windows::Win32::System::Threading::{GetCurrentThread, GetThreadDescription};
    // SAFETY: the name is this call's own allocation, read before it is freed once.
    unsafe {
        let name = GetThreadDescription(GetCurrentThread()).ok()?;
        let text = String::from_utf16_lossy(name.as_wide());
        LocalFree(Some(HLOCAL(name.0.cast())));
        Some(text)
    }
}

#[cfg(unix)]
fn system_name() -> Option<String> {
    let mut name = [0u8; 64];
    // SAFETY: a buffer of the stated size; both calls end the name with a zero.
    #[cfg(target_vendor = "apple")]
    let failed =
        unsafe { libc::pthread_getname_np(libc::pthread_self(), name.as_mut_ptr().cast(), 64) };
    #[cfg(not(target_vendor = "apple"))]
    let failed = unsafe { libc::prctl(libc::PR_GET_NAME, name.as_mut_ptr()) };
    let name = std::ffi::CStr::from_bytes_until_nul(&name).ok()?;
    (failed == 0).then(|| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_named_thread_says_its_name() {
        let named = std::thread::Builder::new()
            .name("gpu-page".into())
            .spawn(super::thread_name)
            .unwrap();
        assert_eq!(named.join().unwrap().as_deref(), Some("gpu-page"));
    }
}
