//! Link-only Swift host substitutes for standalone Rust test binaries.
//! Route metadata retains handlers that reference the host even when tests do
//! not invoke them. Unmodeled host calls fail immediately. Compiled only with
//! this crate's `testing` feature on Apple targets.

use swift_bridge::string::{RustStr, RustString};

macro_rules! host_stub {
    ($name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?) => {
        #[unsafe(export_name = concat!("__swift_bridge__$", stringify!($name)))]
        #[allow(clippy::too_many_arguments)]
        extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
            $(let _ = $arg;)*
            // Bypass libtest capture so the diagnostic survives abort().
            let _ = std::io::Write::write_all(
                &mut std::io::stderr(),
                concat!("unexpected Swift host call in Rust unit test: ", stringify!($name), "\n").as_bytes(),
            );
            std::process::abort();
        }
    };
}

// Opt-in headless lifecycle model. Other tests still fail on unexpected UI calls.
thread_local! { static HEADLESS_LIFECYCLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
#[allow(dead_code)]
pub fn headless_lifecycle() -> impl Drop {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            HEADLESS_LIFECYCLE.set(false);
        }
    }
    HEADLESS_LIFECYCLE.set(true);
    Reset
}
macro_rules! lifecycle_stub {
    ($name:ident($($arg:ident: $ty:ty),*)) => {
        #[unsafe(export_name = concat!("__swift_bridge__$", stringify!($name)))]
        extern "C" fn $name($($arg: $ty),*) -> bool {
            $(let _ = $arg;)*
            if HEADLESS_LIFECYCLE.get() { return true; }
            eprintln!("unexpected Swift lifecycle call: {}", stringify!($name));
            std::process::abort();
        }
    };
}

// Signatures mirror lingxia-platform/src/apple/ffi.rs after swift-bridge lowering.
// Lifecycle tests apply the resolved appearance when registering a headless
// app. There is no native view to update; Swift UI behavior is tested by the SDK.
#[unsafe(export_name = "__swift_bridge__$apply_appearance")]
extern "C" fn apply_appearance(_appid: RustStr, _dark: bool) -> bool {
    true
}
host_stub!(host_appearance_dark() -> bool);
host_stub!(set_host_color_mode(mode: i32));
host_stub!(get_capsule_rect(appid: RustStr, callback_id: u64));
host_stub!(get_immersive_tabbar_inset(appid: RustStr, callback_id: u64));
lifecycle_stub!(update_navbar_ui(appid: RustStr));
host_stub!(update_tabbar_ui_async(appid: RustStr, callback_id: u64));
host_stub!(clipboard_write(kind: RustStr, payload: RustStr) -> *mut RustString);
host_stub!(clipboard_read(kind: RustStr, image_output_path: RustStr) -> *mut RustString);
host_stub!(clipboard_clear() -> *mut RustString);
host_stub!(clipboard_types() -> *mut RustString);
host_stub!(open_url(owner_appid: RustStr, owner_session_id: u64, url: RustStr, target: i32) -> bool);
host_stub!(take_opened_url_tab_id() -> *mut RustString);
host_stub!(review_document(file_path: RustStr, mime_type: RustStr, show_menu: bool) -> bool);
host_stub!(open_document_external(file_path: RustStr, mime_type: RustStr, show_menu: bool) -> bool);
host_stub!(reveal_in_file_manager(path: RustStr) -> bool);
host_stub!(on_home_first_ready());
host_stub!(show_splash_campaign(image_path: RustStr, duration_ms: u32));
lifecycle_stub!(update_tabbar_ui(appid: RustStr));
host_stub!(start_pull_down_refresh(appid: RustStr, webtag: RustStr) -> bool);
host_stub!(stop_pull_down_refresh(appid: RustStr, webtag: RustStr) -> bool);
lifecycle_stub!(present_layout(window_id: RustStr, layout_json: RustStr));
host_stub!(close_surface(id: RustStr, appid: RustStr, reason: RustStr) -> bool);
host_stub!(request_lxapp_main_activation(appid: RustStr));
lifecycle_stub!(navigate(appid: RustStr, webtag: RustStr, animation_type: i32));
host_stub!(open_lxapp(appid: RustStr, webtag: RustStr, session_id: u64, presentation: i32, panel_id: RustStr) -> bool);
lifecycle_stub!(close_lxapp(appid: RustStr, session_id: u64));
host_stub!(present_surface(
    id: RustStr, appid: RustStr, owner_session_id: u64, content: i32,
    webtag: RustStr, url: RustStr, kind: i32, width: f64, height: f64,
    width_ratio: f64, height_ratio: f64, position: i32, role: i32,
    close_button: bool, dismiss_on_outside: bool, modal: bool,
    ephemeral_web_data: bool, url_callback: bool, chrome: i32,
) -> bool);
