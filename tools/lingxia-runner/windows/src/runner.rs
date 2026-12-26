use crate::device::{
    ABOUT_COMMAND, APPEARANCE_COMMAND, CAPSULE_CLOSE_COMMAND, CLEAN_CACHE_COMMAND,
    MORE_ACTION_COMMAND_BASE, OPEN_DEVTOOLS_COMMAND, RESTART_LXAPP_COMMAND, ROTATE_COMMAND,
    browser_frame_spec, device_index_for_command, frame_spec, gpu_simulation, initial_device_index,
    is_compact_screen, is_handheld, is_tablet, posture_index_for_command, presets,
};
use lingxia_windows_sdk::WindowsShellTabBarPosition;
use lxapp::{LxAppDelegate, LxAppUiEventType};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// The device + orientation the simulator currently shows. The toolbar's
/// rotate button toggles `LANDSCAPE` for the active `CURRENT_DEVICE`; picking a
/// device from the selector resets to portrait.
static CURRENT_DEVICE: AtomicUsize = AtomicUsize::new(0);
static CURRENT_POSTURE: AtomicUsize = AtomicUsize::new(0);
static LANDSCAPE: AtomicBool = AtomicBool::new(false);
/// Simulated appearance as `lingxia::dev::Appearance` discriminant
/// (0 system / 1 light / 2 dark), applied through the WebView2 profile's
/// preferred color scheme, `lx.appearance` Auto, and `runner.get`.
static APPEARANCE: AtomicUsize = AtomicUsize::new(0);
/// The simulated system text size (`f64` bits) and increased-contrast setting, which GPU pages
/// read; WebView pages take Windows' own.
static TEXT_SCALE: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000);
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);
/// The enclosing host's home lxapp, when `lingxia dev` launched it: like the
/// real host, it gets no capsule. Only from the launch argument, never an
/// inherited environment variable.
static HOST_HOME_APP_ID: OnceLock<String> = OnceLock::new();
static HOME_APP_ID: OnceLock<String> = OnceLock::new();
static BROWSER_HOST: OnceLock<lingxia_windows_sdk::WindowsHost> = OnceLock::new();
static MORE_ACTION_TOKENS: OnceLock<Mutex<HashMap<u32, (String, String)>>> = OnceLock::new();

const ARG_ASSET_DIR: &str = "--asset-dir";
const ARG_LXAPP_PATH: &str = "--lxapp-path";
const ARG_WEB_URL: &str = "--web-url";
const ARG_STATE_ROOT: &str = "--state-root";
const ARG_DEV_WS_URL: &str = "--dev-ws-url";
const ARG_RUNNER_DEVICE: &str = "--runner-device";
const ARG_RUNNER_ENV: &str = "--runner-env";
const ARG_LINGXIA_SERVER: &str = "--lingxia-server";
const ARG_DISPLAY_LANGUAGE: &str = "--display-language";
const ARG_HEADLESS: &str = "--headless";
const ARG_HOST_HOME_APP_ID: &str = "--host-home-app-id";
const ARG_RESOURCE_LXAPP_PATHS: &str = "--resource-lxapp-paths";
const ENV_LXAPP_PATH: &str = "LINGXIA_LXAPP_PATH";
const ENV_WEB_URL: &str = "LINGXIA_RUNNER_WEB_URL";
const ENV_DEV_WS_URL: &str = "LINGXIA_DEV_WS_URL";
const ENV_STATE_ROOT: &str = "LINGXIA_STATE_ROOT";
const ENV_RUNNER_DEVICE: &str = "LINGXIA_RUNNER_DEVICE";
const ENV_RUNNER_ENV: &str = "LINGXIA_RUNNER_ENV";
const ENV_LINGXIA_SERVER: &str = "LINGXIA_RUNNER_SERVER";
const ENV_DISPLAY_LANGUAGE: &str = "LINGXIA_RUNNER_DISPLAY_LANGUAGE";
const ENV_HEADLESS: &str = "LINGXIA_RUNNER_HEADLESS";
const ENV_RESOURCE_LXAPP_PATHS: &str = "LINGXIA_RESOURCE_LXAPP_PATHS";

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResourceLxAppPath {
    app_id: String,
    path: std::path::PathBuf,
}

struct RunnerDevtoolAddon;

impl lingxia::HostAddon for RunnerDevtoolAddon {
    fn before_init(&self) {
        lingxia::register_runner_host();
        lingxia_control_runtime::start_runner_inspector();
        // An injected provider owns the registry when one is linked in — only
        // one may register.
        #[cfg(not(feature = "cloud"))]
        if let Some(provider) = lingxia_runner_config::RunnerRegistryProvider::from_env() {
            lingxia::provider::register_lxapp_registry_provider(Box::new(provider));
        }
    }

    fn issue_devtools_app_resource_grants(
        &self,
        authority: &mut lingxia::NativeDevtoolsAuthority<'_>,
    ) {
        authority.grant_automation();
    }

    // Cloud provider. Must register in this hook — the logic context is built
    // before `start_services`. Injected via `--with-provider cloud`. Only a
    // launch with a product id gets it.
    #[cfg(feature = "cloud")]
    fn install_logic_extensions(&self) {
        let Some(options) = cloud_options() else {
            return;
        };
        if let Err(err) = lingxia_cloud_client::init(options) {
            eprintln!("[cloud] provider init failed: {err}");
        }
    }

    fn start_services(&self) {
        lingxia_control_runtime::start_dev_session_bridge_from_env();
        lingxia_control_runtime::start_runner_inspector();
    }
}

/// Cloud client options from `lingxia_runner_config`; `None` without a
/// product id.
#[cfg(feature = "cloud")]
fn cloud_options() -> Option<lingxia_cloud_client::CloudOptions> {
    use lingxia_cloud_client::CloudOptions;
    let cfg = lingxia_runner_config::from_env();
    let mut options = CloudOptions::default().lingxia_id(cfg.lingxia_id?);
    if let Some(server) = cfg.lingxia_server {
        options = options.lingxia_server(server);
    }
    Some(options)
}

pub(crate) fn run() -> lingxia_windows_sdk::Result<()> {
    let asset_dir = install_launch_args_env();
    register_resource_lxapp_paths_from_env();
    lingxia::register_host_addon(Box::new(RunnerDevtoolAddon));

    let default_device = initial_device_index();
    let default_posture = presets()[default_device].default_posture_index();
    // Same orientation rule as the toolbar selector: tablets land in
    // landscape, phones/foldables/desktops in portrait.
    let initial_landscape = is_tablet(default_device);
    CURRENT_DEVICE.store(default_device, Ordering::Release);
    CURRENT_POSTURE.store(default_posture, Ordering::Release);
    LANDSCAPE.store(initial_landscape, Ordering::Release);
    lingxia_windows_sdk::window_host::set_native_pages_span_screen(is_handheld(default_device));
    simulate_gpu_pages();
    let web_url = std::env::var(ENV_WEB_URL).ok();
    let initial_frame = if web_url.is_some() {
        browser_frame_spec(default_device, default_posture, initial_landscape)
    } else {
        // The launched lxapp: the host's home one when that id was passed.
        frame_spec(
            default_device,
            default_posture,
            initial_landscape,
            HOST_HOME_APP_ID.get().is_none(),
        )
    };
    if let Err(err) = lingxia_windows_sdk::set_windows_browser_emulation_profile(
        presets()[default_device].browser_profile(),
        false,
    ) {
        eprintln!("lingxia-runner: failed to configure initial browser profile: {err}");
    }
    apply_simulated_host_class(default_device);
    lingxia_windows_sdk::set_windows_default_shell_tabbar_position(tabbar_position_for_device(
        default_device,
        default_posture,
        initial_landscape,
    ));
    lingxia_windows_sdk::set_initial_app_window_device_frame(initial_frame.clone());
    let mut app = lingxia_windows_sdk::WindowsApp::from_env()
        .with_window_size(initial_frame.screen_width, initial_frame.screen_height)
        .with_headless(headless_requested());
    if let Some(asset_dir) = asset_dir {
        app = app.with_asset_dir(asset_dir);
    }
    if let Some(url) = &web_url {
        app = app.with_browser(url);
    }
    lingxia::dev::register_device_controller(Box::new(RunnerDeviceController));
    let host = lingxia_windows_sdk::start_default_host(app)?;
    if web_url.is_some() {
        let _ = BROWSER_HOST.set(host.clone());
        install_browser_runner_commands(host);
    } else {
        let lxapp_id = host
            .runtime()
            .lxapp_id()
            .ok_or(lingxia_windows_sdk::WindowsHostError::MissingLxApp)?
            .to_string();
        let _ = HOME_APP_ID.set(lxapp_id.clone());
        install_runner_commands(lxapp_id.clone());
        maintain_device_frame(lxapp_id);
    }
    std::process::exit(lingxia_windows_sdk::run_message_loop());
}

fn install_launch_args_env() -> Option<std::path::PathBuf> {
    let mut asset_dir = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let Some(value) = args.next() else {
            break;
        };
        let env_key = match arg.as_str() {
            ARG_ASSET_DIR => {
                asset_dir = Some(std::path::PathBuf::from(&value));
                None
            }
            ARG_HOST_HOME_APP_ID => {
                let _ = HOST_HOME_APP_ID.set(value.clone());
                None
            }
            _ => launch_arg_env_key(&arg),
        };
        if let Some(env_key) = env_key {
            // Runs at process startup before LingXia starts any worker threads.
            unsafe {
                std::env::set_var(env_key, value);
            }
        }
    }
    install_dev_state_root_env();
    asset_dir
}

fn launch_arg_env_key(arg: &str) -> Option<&'static str> {
    match arg {
        ARG_LXAPP_PATH => Some(ENV_LXAPP_PATH),
        ARG_WEB_URL => Some(ENV_WEB_URL),
        ARG_STATE_ROOT => Some(ENV_STATE_ROOT),
        ARG_DEV_WS_URL => Some(ENV_DEV_WS_URL),
        ARG_RUNNER_DEVICE => Some(ENV_RUNNER_DEVICE),
        ARG_RUNNER_ENV => Some(ENV_RUNNER_ENV),
        ARG_LINGXIA_SERVER => Some(ENV_LINGXIA_SERVER),
        ARG_DISPLAY_LANGUAGE => Some(ENV_DISPLAY_LANGUAGE),
        ARG_HEADLESS => Some(ENV_HEADLESS),
        ARG_RESOURCE_LXAPP_PATHS => Some(ENV_RESOURCE_LXAPP_PATHS),
        _ => None,
    }
}

fn headless_requested() -> bool {
    std::env::var(ENV_HEADLESS)
        .ok()
        .is_some_and(|value| matches!(value.trim(), "1" | "true" | "yes"))
}

/// Isolates this dev runner's data + cache under its own lxapp directory so two
/// runners for different projects can run at once. Without it every runner uses
/// the single per-product state root (`%LOCALAPPDATA%\LingXia Runner`), whose
/// metadata database (redb, exclusive file lock) and WebView2 profile can only
/// be held by one process — the second runner dies with "Database already open.
/// Cannot acquire lock." Honors an explicit `LINGXIA_STATE_ROOT` if one is set.
fn install_dev_state_root_env() {
    if std::env::var_os(ENV_STATE_ROOT).is_some() {
        return;
    }
    let Ok(lxapp_path) = std::env::var(ENV_LXAPP_PATH) else {
        return;
    };
    if lxapp_path.trim().is_empty() {
        return;
    }
    let state_root = std::path::Path::new(&lxapp_path)
        .join(".lingxia")
        .join("runner")
        .join("state");
    // Runs at process startup before LingXia starts any worker threads.
    unsafe {
        std::env::set_var(ENV_STATE_ROOT, state_root);
    }
}

fn register_resource_lxapp_paths_from_env() {
    let Ok(raw) = std::env::var(ENV_RESOURCE_LXAPP_PATHS) else {
        return;
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return;
    }
    let paths = match serde_json::from_str::<Vec<ResourceLxAppPath>>(raw) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("lingxia-runner: invalid {ENV_RESOURCE_LXAPP_PATHS}: {err}");
            return;
        }
    };
    for entry in paths {
        let app_id = entry.app_id.trim();
        if app_id.is_empty() {
            continue;
        }
        if !entry.path.join("lxapp.json").is_file() {
            eprintln!(
                "lingxia-runner: resource lxapp path for {app_id} is missing lxapp.json: {}",
                entry.path.display()
            );
            continue;
        }
        lxapp::register_dev_bundle_source(app_id.to_string(), entry.path);
    }
}

/// Exposes device switching to the devtool bridge (`runner.*`). The
/// runner owns the presets + window frame, so it implements the shared
/// `DeviceController` trait and registers it in `run()`; the bridge calls
/// through `lingxia::dev` without depending on the runner or the windows SDK.
struct RunnerDeviceController;

impl lingxia::dev::DeviceController for RunnerDeviceController {
    fn list(&self) -> Result<Vec<lingxia::dev::DeviceEntry>, String> {
        let current = CURRENT_DEVICE.load(Ordering::Acquire);
        Ok(presets()
            .iter()
            .enumerate()
            .map(|(index, preset)| lingxia::dev::DeviceEntry {
                id: preset.id().to_string(),
                name: preset.name.clone(),
                group: preset.group().to_string(),
                width: f64::from(preset.width),
                height: f64::from(preset.height),
                pixel_ratio: preset.pixel_ratio,
                current: index == current,
                postures: preset
                    .postures
                    .iter()
                    .map(|p| lingxia::dev::DevicePostureEntry {
                        id: p.id.clone(),
                        label: p.label.clone(),
                        width: f64::from(p.width),
                        height: f64::from(p.height),
                    })
                    .collect(),
            })
            .collect())
    }

    fn get(&self) -> Result<lingxia::dev::DeviceState, String> {
        let index = CURRENT_DEVICE.load(Ordering::Acquire);
        let posture_index = CURRENT_POSTURE.load(Ordering::Acquire);
        let landscape = LANDSCAPE.load(Ordering::Acquire);
        Ok(device_state(index, posture_index, landscape))
    }

    fn set(
        &self,
        change: &lingxia::dev::DeviceChange,
    ) -> Result<lingxia::dev::DeviceState, String> {
        let (id, posture, landscape, appearance) = (
            change.id.as_deref(),
            change.posture.as_deref(),
            change.landscape,
            change.appearance,
        );
        // Validate the preset and posture before any side effect so a typo
        // cannot leave a half-applied environment.
        let index = match id {
            Some(id) => presets()
                .iter()
                .position(|preset| preset.id() == id)
                .ok_or_else(|| format!("unknown device id: {id}"))?,
            None => CURRENT_DEVICE.load(Ordering::Acquire),
        };
        let posture_index = match posture {
            Some(posture_id) => presets()[index].posture_index(posture_id).ok_or_else(|| {
                format!(
                    "device '{}' has no posture '{posture_id}'",
                    presets()[index].id()
                )
            })?,
            None if id.is_some() => presets()[index].default_posture_index(),
            None => CURRENT_POSTURE.load(Ordering::Acquire),
        };
        // Default orientation matches the toolbar selector: tablets landscape,
        // phones/foldables/desktops portrait — but only when switching devices;
        // a bare appearance or posture change keeps the current rotation.
        let landscape_value = match landscape {
            Some(landscape) => landscape,
            None if id.is_some() => is_tablet(index),
            None => LANDSCAPE.load(Ordering::Acquire),
        };
        if let Some(appearance) = appearance {
            set_appearance(appearance)?;
        }
        // A bare appearance change must not rebuild frames or re-run browser
        // emulation; only a device, posture, or orientation request touches the frame.
        if id.is_some() || posture.is_some() || landscape.is_some() {
            apply_device(index, posture_index, landscape_value)?;
        }
        // GPU pages only: WebView pages take their text size and contrast from Windows.
        if let Some(scale) = change.text_scale {
            TEXT_SCALE.store(scale.to_bits(), Ordering::Release);
        }
        if let Some(contrast) = change.contrast {
            HIGH_CONTRAST.store(contrast == lingxia::dev::Contrast::High, Ordering::Release);
        }
        simulate_gpu_pages();
        Ok(device_state(index, posture_index, landscape_value))
    }
}

/// Builds the reported device state for `index`/`posture_index`/`landscape`,
/// swapping the screen edges in landscape so the size matches what the frame shows.
fn device_state(index: usize, posture_index: usize, landscape: bool) -> lingxia::dev::DeviceState {
    let preset = &presets()[index];
    let (width, height) = preset.effective_dimensions(posture_index, landscape);
    lingxia::dev::DeviceState {
        id: preset.id().to_string(),
        name: preset.name.clone(),
        group: preset.group().to_string(),
        width: f64::from(width),
        height: f64::from(height),
        pixel_ratio: preset.pixel_ratio,
        landscape,
        appearance: simulated_appearance(),
        text_scale: f64::from_bits(TEXT_SCALE.load(Ordering::Acquire)),
        contrast: if HIGH_CONTRAST.load(Ordering::Acquire) {
            lingxia::dev::Contrast::High
        } else {
            lingxia::dev::Contrast::Standard
        },
        posture: preset.active_posture(posture_index).map(|p| p.id.clone()),
    }
}

/// GPU pages measure the current device as it is, whatever size its frame is shown at.
fn simulate_gpu_pages() {
    lingxia::windows::set_gpu_simulation(gpu_simulation(
        CURRENT_DEVICE.load(Ordering::Acquire),
        CURRENT_POSTURE.load(Ordering::Acquire),
        LANDSCAPE.load(Ordering::Acquire),
        f64::from_bits(TEXT_SCALE.load(Ordering::Acquire)) as f32,
        HIGH_CONTRAST.load(Ordering::Acquire),
    ));
}

/// Whether `appid`'s frame draws the capsule: every lxapp but the host's
/// home one, as on the real host.
fn capsule_shown(appid: &str) -> bool {
    HOST_HOME_APP_ID.get().is_none_or(|home| home != appid)
}

/// The configured simulated appearance (the `runner.set` pin, `Auto` when
/// following the OS).
fn simulated_appearance() -> lingxia::dev::Appearance {
    match APPEARANCE.load(Ordering::Acquire) {
        1 => lingxia::dev::Appearance::Light,
        2 => lingxia::dev::Appearance::Dark,
        _ => lingxia::dev::Appearance::Auto,
    }
}

/// The simulated screen is effectively dark right now — the pin when one is
/// set, the host OS otherwise. Selects the toolbar glyph, and one click flips
/// it (the macOS `SimulatorToolbar` contract).
pub(crate) fn effective_appearance_dark() -> bool {
    match APPEARANCE.load(Ordering::Acquire) {
        1 => false,
        2 => true,
        _ => lingxia_windows_sdk::windows_system_dark_mode(),
    }
}

/// Applies a simulated appearance: pins the WebView2 profile scheme, the
/// host appearance Auto lxapps resolve against, and the toolbar glyph. CLI,
/// selector menu, and toolbar flip all funnel through here so every entry
/// point keeps the glyph honest.
fn set_appearance(appearance: lingxia::dev::Appearance) -> Result<(), String> {
    let scheme = match appearance {
        lingxia::dev::Appearance::Auto => lingxia_windows_sdk::WindowsPreferredColorScheme::Auto,
        lingxia::dev::Appearance::Light => lingxia_windows_sdk::WindowsPreferredColorScheme::Light,
        lingxia::dev::Appearance::Dark => lingxia_windows_sdk::WindowsPreferredColorScheme::Dark,
    };
    // Store first: the scheme below is armed for every future WebView
    // regardless of per-webview failures, and `runner.get` must report
    // what was configured rather than the pre-failure value.
    APPEARANCE.store(
        match appearance {
            lingxia::dev::Appearance::Auto => 0,
            lingxia::dev::Appearance::Light => 1,
            lingxia::dev::Appearance::Dark => 2,
        },
        Ordering::Release,
    );
    // macOS pins `NSApp.appearance` so Auto restamps `data-theme`. WebView2
    // `prefers-color-scheme` alone cannot: showcase CSS keys off `data-theme`.
    lingxia_windows_sdk::set_windows_simulated_host_appearance(match appearance {
        lingxia::dev::Appearance::Auto => None,
        lingxia::dev::Appearance::Light => Some(false),
        lingxia::dev::Appearance::Dark => Some(true),
    });
    lingxia_windows_sdk::set_windows_preferred_color_scheme(scheme)?;
    refresh_device_frame_toolbar();
    Ok(())
}

/// Re-sends the current frame spec so a toolbar-model change (the appearance
/// glyph) repaints in place — the SDK downgrades a same-geometry frame update
/// to a toolbar repaint, never a bezel rebuild.
fn refresh_device_frame_toolbar() {
    let index = CURRENT_DEVICE.load(Ordering::Acquire);
    let posture_index = CURRENT_POSTURE.load(Ordering::Acquire);
    let landscape = LANDSCAPE.load(Ordering::Acquire);
    if let Some(host) = BROWSER_HOST.get() {
        if let Err(err) = host.set_primary_device_frame(
            browser_frame_spec(index, posture_index, landscape),
            tabbar_position_for_device(index, posture_index, landscape),
        ) {
            eprintln!("lingxia-runner: failed to refresh frame toolbar: {err}");
        }
        return;
    }
    if let Some(appid) = active_lxapp_id()
        && let Err(err) = apply_device_to_app(&appid, index, posture_index, landscape)
    {
        eprintln!("lingxia-runner: failed to refresh frame toolbar for {appid}: {err}");
    }
}

/// Naming no device keeps the current one and its posture: a folded device rotates folded.
fn rotate() {
    lingxia::dev::request_device_change(lingxia::dev::DeviceChange {
        landscape: Some(!LANDSCAPE.load(Ordering::Acquire)),
        ..Default::default()
    });
}

fn apply_device(index: usize, posture_index: usize, landscape: bool) -> Result<(), String> {
    // Device switching, rotation, and DevTools live on the simulator frame's
    // toolbar (built in `frame_spec`), so the runner attaches no native menu
    // bar — the phone screen stays chrome-free like the macOS runner.
    //
    // Apply the frame and tab-bar shape together on the window thread. Splitting
    // these into separate immediate + posted updates lets layout briefly sync
    // against the previous device (e.g. iPhone status bar forcing bottom tabs
    // while switching to iPad).
    let previous_index = CURRENT_DEVICE.load(Ordering::Acquire);
    let profile_changed =
        presets()[previous_index].browser_profile() != presets()[index].browser_profile();
    let tabbar_position = tabbar_position_for_device(index, posture_index, landscape);
    apply_simulated_host_class(index);
    lingxia_windows_sdk::window_host::set_native_pages_span_screen(is_handheld(index));
    lingxia_windows_sdk::set_windows_default_shell_tabbar_position(tabbar_position);

    if let Some(host) = BROWSER_HOST.get() {
        host.set_primary_device_frame(
            browser_frame_spec(index, posture_index, landscape),
            tabbar_position,
        )
        .map_err(|error| error.to_string())?;
        CURRENT_DEVICE.store(index, Ordering::Release);
        CURRENT_POSTURE.store(posture_index, Ordering::Release);
        LANDSCAPE.store(landscape, Ordering::Release);
        return Ok(());
    }

    for app in lxapp::list_lxapps() {
        if app.status == "closed" {
            continue;
        }
        lingxia_windows_sdk::set_windows_shell_tabbar_position(&app.appid, tabbar_position);
    }
    let target =
        active_lxapp_id().ok_or_else(|| "no opened lxapp is ready for device frame".to_string())?;
    apply_device_to_app(&target, index, posture_index, landscape).map_err(|err| {
        eprintln!("lingxia-runner: failed to apply device to {target}: {err}");
        err
    })?;
    lingxia_windows_sdk::set_windows_browser_emulation_profile(
        presets()[index].browser_profile(),
        profile_changed,
    )?;
    CURRENT_DEVICE.store(index, Ordering::Release);
    CURRENT_POSTURE.store(posture_index, Ordering::Release);
    LANDSCAPE.store(landscape, Ordering::Release);
    Ok(())
}

fn apply_device_to_app(
    appid: &str,
    index: usize,
    posture_index: usize,
    landscape: bool,
) -> Result<(), String> {
    lingxia_windows_sdk::set_app_window_device_frame_and_tabbar_position(
        appid,
        frame_spec(index, posture_index, landscape, capsule_shown(appid)),
        tabbar_position_for_device(index, posture_index, landscape),
    )
}

/// Tell the runtime which kind of machine the selected frame stands in for.
/// The runner is a desktop binary, so without this a phone frame answers
/// `desktop` to everything that asks — the tab bar's `showOn` list included.
/// The macOS runner does the same through its own SPI.
///
/// Tablets and foldables count as mobile, as they do there: an iPad build targets
/// iOS, so a real one reports mobile. A tablet's or unfolded fold's wide layout
/// follows from its width, which the frame spec decides separately. `set_pad` is
/// the other half: it widens the compact tab strip to the declaration cap without
/// changing `showOn`.
fn apply_simulated_host_class(index: usize) {
    let mobile = is_handheld(index) || is_tablet(index);
    lxapp::host_class::set_host_class(if mobile {
        lxapp::host_class::HostClass::Mobile
    } else {
        lxapp::host_class::HostClass::Desktop
    });
    lxapp::host_class::set_pad(is_tablet(index));
}

fn tabbar_position_for_device(
    index: usize,
    posture_index: usize,
    landscape: bool,
) -> WindowsShellTabBarPosition {
    if is_handheld(index) && is_compact_screen(index, posture_index, landscape) {
        WindowsShellTabBarPosition::Bottom
    } else {
        WindowsShellTabBarPosition::Left
    }
}

/// Toolbar appearance glyph: always a visible flip — pin the opposite of
/// what the screen shows.
fn flip_appearance() {
    let target = if effective_appearance_dark() {
        lingxia::dev::Appearance::Light
    } else {
        lingxia::dev::Appearance::Dark
    };
    if let Err(err) = set_appearance(target) {
        eprintln!("lingxia-runner: failed to set appearance: {err}");
    }
}

fn install_runner_commands(home_app_id: String) {
    // Handles both the simulator toolbar's device selector and its DevTools
    // action (the SDK routes frame-toolbar commands through this handler).
    lingxia_windows_sdk::set_windows_app_menu_command_handler(std::sync::Arc::new(
        move |command| {
            if command == OPEN_DEVTOOLS_COMMAND {
                if let Err(err) = lingxia::windows::open_inspector() {
                    eprintln!("lingxia-runner: failed to open LingXia Inspector: {err}");
                }
                return;
            }

            if command == ROTATE_COMMAND {
                rotate();
                return;
            }

            if command == APPEARANCE_COMMAND {
                flip_appearance();
                return;
            }

            if command == ABOUT_COMMAND {
                let target = current_or_home_app_id(&home_app_id);
                if is_handheld(CURRENT_DEVICE.load(Ordering::Acquire))
                    && let Err(err) = show_lxapp_info_sheet(&target)
                {
                    eprintln!("lingxia-runner: failed to show lxapp info: {err}");
                }
                return;
            }

            if command == CAPSULE_CLOSE_COMMAND {
                if let Err(err) = close_current_lxapp(&home_app_id) {
                    eprintln!("lingxia-runner: failed to close current lxapp: {err}");
                }
                return;
            }

            if command == RESTART_LXAPP_COMMAND {
                let target = current_or_home_app_id(&home_app_id);
                if let Err(err) = restart_lxapp(&target, false) {
                    eprintln!("lingxia-runner: failed to restart lxapp: {err}");
                }
                return;
            }

            if command == CLEAN_CACHE_COMMAND {
                let target = current_or_home_app_id(&home_app_id);
                if let Err(err) = restart_lxapp(&target, true) {
                    eprintln!("lingxia-runner: failed to clean cache + restart lxapp: {err}");
                }
                return;
            }

            if let Some((appid, token)) = MORE_ACTION_TOKENS
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .ok()
                .and_then(|tokens| tokens.get(&command).cloned())
            {
                if let Some(app) = lxapp::try_get(&appid) {
                    let _ = app.on_lxapp_event(LxAppUiEventType::CapsuleClick, token);
                }
                return;
            }

            if let Some(posture_index) = posture_index_for_command(command) {
                let current_index = CURRENT_DEVICE.load(Ordering::Acquire);
                if let Some(posture) = presets()
                    .get(current_index)
                    .and_then(|preset| preset.postures.get(posture_index))
                {
                    lingxia::dev::request_device_change(lingxia::dev::DeviceChange {
                        posture: Some(posture.id.clone()),
                        landscape: Some(false),
                        ..Default::default()
                    });
                }
                return;
            }

            let Some(index) = device_index_for_command(command) else {
                return;
            };
            let preset = &presets()[index];
            let posture_index = if index == CURRENT_DEVICE.load(Ordering::Acquire) {
                CURRENT_POSTURE.load(Ordering::Acquire)
            } else {
                preset.default_posture_index()
            };
            // Tablets default to landscape, phones/foldables/desktops to portrait.
            lingxia::dev::request_device_change(lingxia::dev::DeviceChange {
                id: Some(preset.id().to_string()),
                posture: preset.active_posture(posture_index).map(|p| p.id.clone()),
                landscape: Some(is_tablet(index)),
                ..Default::default()
            });
        },
    ));
}

fn install_browser_runner_commands(host: lingxia_windows_sdk::WindowsHost) {
    lingxia_windows_sdk::set_windows_app_menu_command_handler(std::sync::Arc::new(
        move |command| {
            if command == OPEN_DEVTOOLS_COMMAND {
                if let Err(error) = host.open_primary_devtools() {
                    eprintln!("lingxia-runner: failed to open DevTools: {error}");
                }
                return;
            }
            if command == ROTATE_COMMAND {
                rotate();
                return;
            }
            if command == APPEARANCE_COMMAND {
                flip_appearance();
                return;
            }
            if let Some(posture_index) = posture_index_for_command(command) {
                let current_index = CURRENT_DEVICE.load(Ordering::Acquire);
                if let Some(posture) = presets()
                    .get(current_index)
                    .and_then(|preset| preset.postures.get(posture_index))
                {
                    lingxia::dev::request_device_change(lingxia::dev::DeviceChange {
                        posture: Some(posture.id.clone()),
                        landscape: Some(false),
                        ..Default::default()
                    });
                }
                return;
            }
            let Some(index) = device_index_for_command(command) else {
                return;
            };
            let preset = &presets()[index];
            let posture_index = if index == CURRENT_DEVICE.load(Ordering::Acquire) {
                CURRENT_POSTURE.load(Ordering::Acquire)
            } else {
                preset.default_posture_index()
            };
            lingxia::dev::request_device_change(lingxia::dev::DeviceChange {
                id: Some(preset.id().to_string()),
                posture: preset.active_posture(posture_index).map(|p| p.id.clone()),
                landscape: Some(is_tablet(index)),
                ..Default::default()
            });
        },
    ));
}

fn active_lxapp_id() -> Option<String> {
    let (appid, _, _) = lxapp::get_current_lxapp();
    if !appid.is_empty() {
        return Some(appid);
    }
    if let Some(home) = HOME_APP_ID.get() {
        return Some(home.clone());
    }
    lxapp::list_lxapps()
        .into_iter()
        .find(|app| app.status != "closed")
        .map(|app| app.appid)
}

fn current_or_home_app_id(home_app_id: &str) -> String {
    let (appid, _, _) = lxapp::get_current_lxapp();
    if appid.is_empty() {
        home_app_id.to_string()
    } else {
        appid
    }
}

fn close_current_lxapp(home_app_id: &str) -> Result<(), String> {
    let target = current_or_home_app_id(home_app_id);
    let app = lxapp::try_get(&target).ok_or_else(|| format!("lxapp is not active: {target}"))?;
    let _ = app.on_lxapp_event(LxAppUiEventType::CapsuleClick, "close".to_string());
    Ok(())
}

fn show_lxapp_info_sheet(appid: &str) -> Result<(), String> {
    let app = lxapp::try_get(appid).ok_or_else(|| format!("lxapp is not active: {appid}"))?;
    let info = app.runtime_info();
    let snapshot = app.more_actions();
    let mut custom_actions = Vec::new();
    if let Ok(mut tokens) = MORE_ACTION_TOKENS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        tokens.clear();
        for (index, item) in snapshot.items.iter().enumerate() {
            let command = MORE_ACTION_COMMAND_BASE + index as u32;
            tokens.insert(
                command,
                (
                    appid.to_string(),
                    format!("more:{}:{index}", snapshot.generation),
                ),
            );
            custom_actions.push(lingxia_windows_sdk::WindowsDeviceFrameSheetAction {
                command,
                label: item.label.clone(),
                icon: lingxia_windows_sdk::WindowsDeviceFrameSheetIcon::Path(
                    item.icon_path.clone(),
                ),
            });
        }
    }
    let mut actions = vec![
        lingxia_windows_sdk::WindowsDeviceFrameSheetAction {
            command: CLEAN_CACHE_COMMAND,
            label: "Clear cache".to_string(),
            icon: lingxia_windows_sdk::WindowsDeviceFrameSheetIcon::Design(
                lingxia_windows_sdk::WindowsDesignIcon::CleanCache,
            ),
        },
        lingxia_windows_sdk::WindowsDeviceFrameSheetAction {
            command: RESTART_LXAPP_COMMAND,
            label: "Restart".to_string(),
            icon: lingxia_windows_sdk::WindowsDeviceFrameSheetIcon::Design(
                lingxia_windows_sdk::WindowsDesignIcon::Restart,
            ),
        },
    ];
    actions.extend(custom_actions);
    lingxia_windows_sdk::show_device_frame_info_sheet(
        appid,
        lingxia_windows_sdk::WindowsDeviceFrameInfoSheet {
            title: info.app_name,
            version: info.version,
            badge: release_badge(&info.release_type),
            actions,
        },
    )
}

/// Maps the lxapp release channel to the info-sheet header badge. Owned by the
/// runner so the SDK device frame stays free of lxapp/runner semantics.
fn release_badge(release_type: &str) -> Option<lingxia_windows_sdk::WindowsDeviceFrameBadge> {
    if release_type.eq_ignore_ascii_case("draft") {
        Some(lingxia_windows_sdk::WindowsDeviceFrameBadge {
            text: "DFT".to_string(),
            foreground: 0x1D4ED8,
            background: 0xDBEAFE,
        })
    } else {
        None
    }
}

/// Cold lxapp restart: recreate the JS app service (re-running `onLaunch`,
/// so app module state is rebuilt) and reload the page WebView in the
/// existing window. The device-frame window and its overlays stay put — no
/// teardown or flash, unlike the full-lifecycle restart which recreates the
/// host window and makes the whole app vanish and reappear.
///
/// `clean_cache` first clears the lxapp's user cache (the capsule sheet's
/// "Clean Cache && Restart").
fn restart_lxapp(appid: &str, clean_cache: bool) -> Result<(), String> {
    let app = lxapp::try_get(appid).ok_or_else(|| format!("lxapp is not active: {appid}"))?;
    if clean_cache {
        app.clear_user_cache().map_err(|err| err.to_string())?;
    }
    app.cold_restart().map_err(|err| err.to_string())
}

fn maintain_device_frame(home_app_id: String) {
    std::thread::spawn(move || {
        let mut consecutive_failures = 0u32;
        loop {
            let active = current_or_home_app_id(&home_app_id);
            let want_capsule = capsule_shown(&active);
            let has_frame =
                lingxia_windows_sdk::app_window_has_device_frame(&active).unwrap_or(false);
            let has_capsule =
                lingxia_windows_sdk::app_window_has_capsule(&active).unwrap_or(!want_capsule);
            let restored = if has_frame && has_capsule == want_capsule {
                true
            } else {
                let index = CURRENT_DEVICE.load(Ordering::Acquire);
                let posture_index = CURRENT_POSTURE.load(Ordering::Acquire);
                let landscape = LANDSCAPE.load(Ordering::Acquire);
                apply_device_to_app(&active, index, posture_index, landscape).is_ok()
            };
            if restored {
                consecutive_failures = 0;
            } else {
                consecutive_failures = consecutive_failures.saturating_add(1);
                if consecutive_failures == 80 {
                    eprintln!(
                        "lingxia-runner: active lxapp webview never became ready for the device frame"
                    );
                }
            }
            let delay_ms = if restored { 100 } else { 50 };
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lingxia_server_arg_becomes_the_launch_env() {
        assert_eq!(
            launch_arg_env_key(ARG_LINGXIA_SERVER),
            Some(ENV_LINGXIA_SERVER)
        );
    }
}
