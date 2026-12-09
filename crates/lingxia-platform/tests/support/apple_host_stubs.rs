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

// A headless host has no audio devices.
#[unsafe(export_name = "__swift_bridge__$audio_capabilities")]
extern "C" fn audio_capabilities() -> u32 {
    0
}

// Listeners a Logic context attaches at boot; a headless host never fires them.
macro_rules! listener_stub {
    ($name:ident) => {
        #[unsafe(export_name = concat!("__swift_bridge__$", stringify!($name)))]
        extern "C" fn $name(_callback_id: u64) {}
    };
}
listener_stub!(audio_attach);
listener_stub!(add_network_change_listener);
listener_stub!(remove_network_change_listener);
listener_stub!(add_wifi_state_listener);
listener_stub!(remove_wifi_state_listener);

// A headless host has no network status to report.
#[unsafe(export_name = "__swift_bridge__$get_network_info")]
extern "C" fn get_network_info(callback_id: u64) {
    lingxia_messaging::invoke_callback(callback_id, Err(1000));
}

// A headless host registers no extension modules.
#[unsafe(export_name = "__swift_bridge__$native_extension_call")]
extern "C" fn native_extension_call(
    extension: RustStr,
    _method: RustStr,
    _payload: RustStr,
    call_id: u64,
) {
    crate::extension_channel::reject(
        call_id,
        crate::extension_channel::PlatformFailure::new(
            "E_NOT_SUPPORTED",
            format!(
                "no platform module for native extension {}",
                extension.to_str()
            ),
        ),
    );
}

// Never reached: the stub above answers every call at once, so none is cancelled.
#[unsafe(export_name = "__swift_bridge__$native_extension_cancel")]
extern "C" fn native_extension_cancel(_call_id: u64) {}

// Reached only through the Logic runtime's `lx` surface, which a test of an installed lxapp
// links. Link-only: a call aborts like the stubs above.
host_stub!(activate_browser_tab());
host_stub!(audio_send());
host_stub!(autostart_is_enabled());
host_stub!(autostart_is_supported());
host_stub!(autostart_set_enabled());
host_stub!(cancel_compress_video());
host_stub!(cancel_preview_media());
host_stub!(close_browser_tab());
host_stub!(compress_video());
host_stub!(connect_wifi());
host_stub!(desktop_banner_hide());
host_stub!(desktop_banner_show());
host_stub!(destroy_managed_surface());
host_stub!(device_permission());
host_stub!(device_request_permission());
host_stub!(dispatch_video_command());
host_stub!(exit_app());
host_stub!(extract_video_thumbnail());
host_stub!(get_connected_wifi());
host_stub!(get_video_info());
host_stub!(get_wifi_list());
host_stub!(hide_surface());
host_stub!(is_wifi_enabled());
host_stub!(notification_cancel());
host_stub!(notification_cancel_all());
host_stub!(notification_last_error());
host_stub!(notification_permission());
host_stub!(notification_request_permission());
host_stub!(notification_show());
host_stub!(notify_app_update_ready());
host_stub!(open_external());
host_stub!(open_managed_native_surface());
host_stub!(pick_media());
host_stub!(preview_media());
host_stub!(set_app_badge());
host_stub!(set_managed_surface_visible());
host_stub!(set_tray_badge());
host_stub!(set_tray_click_intercept());
host_stub!(set_tray_icon());
host_stub!(set_tray_menu());
host_stub!(set_tray_title());
host_stub!(set_tray_visible());
host_stub!(set_video_player_callback());
host_stub!(share());
host_stub!(show_surface());
host_stub!(start_wifi());
host_stub!(update_orientation_ui());
