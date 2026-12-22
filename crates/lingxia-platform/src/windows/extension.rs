//! Delivers native extension calls to the modules a Windows host registered, on its UI thread.

pub use crate::extension_modules::{NativeExtensionModule, NativeExtensionReply};

use crate::extension_channel::{PlatformCall, PlatformFailure};
use crate::extension_modules::{self, Task};
use lingxia_error::Error;
use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, PostMessageW, RegisterClassW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSW,
};
use windows::core::w;

const WM_EXTENSION_CALLS: u32 = WM_APP + 0x45;

/// Message-only window on the UI thread; a modal loop there still dispatches its messages.
static UI_WINDOW: OnceLock<isize> = OnceLock::new();
/// The thread modules are registered on and run on: the first to register or bind.
static MODULE_THREAD: OnceLock<u32> = OnceLock::new();
/// Why the bind failed; registration and calls report it.
static BIND_ERROR: OnceLock<String> = OnceLock::new();

/// Makes the calling thread, which pumps the host's message loop, the one native extension
/// modules run on. The Windows SDK calls it while starting the runtime; it fails when modules
/// were registered on another thread.
#[doc(hidden)]
pub fn bind_native_extension_thread() -> Result<(), Error> {
    if UI_WINDOW.get().is_some() {
        return Ok(());
    }
    let result = create_window();
    if let Err(err) = &result {
        let _ = BIND_ERROR.set(err.to_string());
    }
    result
}

fn create_window() -> Result<(), Error> {
    // SAFETY: reads the calling thread's id.
    let current = unsafe { GetCurrentThreadId() };
    if *MODULE_THREAD.get_or_init(|| current) != current {
        return Err(Error::invalid_state(
            "native extension modules were registered on another thread; start the runtime on \
             the thread that registered them and runs the message loop",
        ));
    }
    let class = w!("LingXiaNativeExtensions");
    // SAFETY: plain Win32 calls with static strings; a repeat registration fails harmlessly.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| Error::internal(e.to_string()))?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| Error::internal(format!("native extension window: {e}")))?
    };
    if UI_WINDOW.set(hwnd.0 as isize).is_err() {
        // SAFETY: made above on this thread and never published.
        let _ = unsafe { DestroyWindow(hwnd) };
    }
    extension_modules::set_wake(wake);
    Ok(())
}

/// Posts a bare wake-up: the work waits in the registry's queue, so no pointer crosses.
fn wake() -> bool {
    let Some(&window) = UI_WINDOW.get() else {
        return false;
    };
    // SAFETY: posts a message without data to a window of this process.
    unsafe {
        PostMessageW(
            Some(HWND(window as *mut _)),
            WM_EXTENSION_CALLS,
            WPARAM(0),
            LPARAM(0),
        )
    }
    .is_ok()
}

/// Registers `module` as its extension's platform side. Call it on the UI thread, the one that
/// starts the runtime and runs the message loop, before `start_default_host`/`init_runtime`.
pub fn register_native_extension(module: impl NativeExtensionModule) -> Result<(), Error> {
    if let Some(err) = BIND_ERROR.get() {
        return Err(Error::invalid_state(format!(
            "native extension module {}: {err}",
            module.id()
        )));
    }
    // SAFETY: reads the calling thread's id.
    let current = unsafe { GetCurrentThreadId() };
    if *MODULE_THREAD.get_or_init(|| current) != current {
        return Err(Error::invalid_state(format!(
            "native extension module {} must be registered on the UI thread, the one running \
             the message loop",
            module.id()
        )));
    }
    extension_modules::register(module);
    Ok(())
}

#[cfg_attr(any(test, feature = "fake"), allow(dead_code))]
pub(crate) fn deliver_extension_call(call: PlatformCall) -> Result<(), PlatformFailure> {
    if UI_WINDOW.get().is_none() {
        let why = BIND_ERROR
            .get()
            .map_or("the runtime has not started", String::as_str);
        return Err(PlatformFailure::new(
            "E_INVALID_STATE",
            format!("native extension {}: {why}", call.extension),
        ));
    };
    let (call_id, name) = (call.call_id, format!("{}.{}", call.extension, call.method));
    // An earlier wake-up may already have run the call; then its answer still arrives.
    if !extension_modules::post(Task::Call(call)) && extension_modules::withdraw(call_id) {
        return Err(PlatformFailure::new(
            "E_INTERNAL",
            format!("{name} could not reach the UI thread"),
        ));
    }
    Ok(())
}

/// The call's Rust side is gone; its module's cancel handler runs on the UI thread.
#[cfg_attr(any(test, feature = "fake"), allow(dead_code))]
pub(crate) fn cancel_extension_call(call_id: u64) {
    // Unwoken, it still runs with the next wake-up.
    extension_modules::post(Task::Cancel(call_id));
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_EXTENSION_CALLS {
        extension_modules::drain();
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
