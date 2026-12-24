//! The interactive session's lock state, and the display an automation run holds on.

use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired,
    PowerSetRequest,
};
use windows::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTS_CURRENT_SERVER_HANDLE, WTS_SESSIONSTATE_LOCK,
    WTS_SESSIONSTATE_UNLOCK, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW,
    WTSSessionInfoEx,
};
use windows::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::core::PWSTR;

/// Automation runs in progress.
static HOLDERS: AtomicUsize = AtomicUsize::new(0);

/// Whether an automation run is in progress: a lock then does not hide the pages it drives.
pub fn automation_holds_screen() -> bool {
    HOLDERS.load(Ordering::Acquire) > 0
}

/// Keeps the display and the system awake while it lives. An automation run holds one.
pub struct DisplayAwake(Option<PowerRequest>);

struct PowerRequest(HANDLE);

// SAFETY: a power request belongs to the process; any thread may clear and close it.
unsafe impl Send for PowerRequest {}
unsafe impl Sync for PowerRequest {}

impl Drop for PowerRequest {
    fn drop(&mut self) {
        // SAFETY: the handle is this request's own, closed once.
        unsafe {
            let _ = PowerClearRequest(self.0, PowerRequestDisplayRequired);
            let _ = PowerClearRequest(self.0, PowerRequestSystemRequired);
            let _ = CloseHandle(self.0);
        }
    }
}

impl Drop for DisplayAwake {
    fn drop(&mut self) {
        self.0 = None;
        if HOLDERS.fetch_sub(1, Ordering::AcqRel) == 1 {
            holder_changed();
        }
    }
}

/// Held by an automation run only: while one is held, a lock does not hide the lxapp. It does
/// not unlock a locked screen.
pub fn keep_display_awake(reason: &str) -> Option<DisplayAwake> {
    if HOLDERS.fetch_add(1, Ordering::AcqRel) == 0 {
        holder_changed();
    }
    Some(DisplayAwake(power_request(reason)))
}

fn power_request(reason: &str) -> Option<PowerRequest> {
    let mut reason: Vec<u16> = reason.encode_utf16().chain([0]).collect();
    let context = REASON_CONTEXT {
        Version: POWER_REQUEST_CONTEXT_VERSION,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 {
            SimpleReasonString: PWSTR(reason.as_mut_ptr()),
        },
    };
    // SAFETY: the context and its NUL-ended string outlive the call, which copies them.
    unsafe {
        let request = PowerRequest(PowerCreateRequest(&context).ok()?);
        PowerSetRequest(request.0, PowerRequestDisplayRequired).ok()?;
        let _ = PowerSetRequest(request.0, PowerRequestSystemRequired);
        Some(request)
    }
}

fn holder_changed() {
    if let Some(shell) = super::shell::shell() {
        shell.automation_hold_changed();
    }
}

/// Whether this process's session has its screen locked, or `None` when Windows
/// does not say. The input desktop's name stays `Default` while locked, so ask the
/// session itself.
///
/// A locked session keeps running, but Windows refuses its processes the clipboard.
pub fn screen_locked() -> Option<bool> {
    // SAFETY: the buffer the call allocates is read as the struct it returns for this
    // class, after checking its size, and freed below.
    unsafe {
        let mut session = 0u32;
        ProcessIdToSessionId(GetCurrentProcessId(), &mut session).ok()?;
        let mut buffer = PWSTR::null();
        let mut bytes = 0u32;
        WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            session,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
        .ok()?;
        let info = buffer.0 as *const WTSINFOEXW;
        let flags = (bytes as usize >= std::mem::size_of::<WTSINFOEXW>() && (*info).Level == 1)
            .then(|| (*info).Data.WTSInfoExLevel1.SessionFlags as u32);
        WTSFreeMemory(buffer.0.cast());
        match flags? {
            WTS_SESSIONSTATE_LOCK => Some(true),
            WTS_SESSIONSTATE_UNLOCK => Some(false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_holds_the_screen_until_the_last_one_ends() {
        assert!(!automation_holds_screen());
        let first = keep_display_awake("first");
        let second = keep_display_awake("second");
        drop(first);
        assert!(automation_holds_screen());
        drop(second);
        assert!(!automation_holds_screen());
    }
}
