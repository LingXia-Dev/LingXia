use crate::config::LingXiaConfig;
use crate::platform::{self, BuildProfile};
use crate::runtime;
use anyhow::{Result, anyhow};
pub(crate) use bundles::resolve_home_bundle_dir;
use bundles::{
    prepare_home_app_bundle, prepare_resource_lxapp_bundles, prepare_system_lxapp_bundle,
};
use cache::HostAssetsCache;
pub(crate) use clean::clean_configured_host_assets;
use colored::Colorize;
use destinations::{
    prepare_android_assets_root, prepare_apple_resources_root, prepare_harmony_rawfile_root,
    prepare_windows_assets_root, stage_windows_host_icon, sync_host_assets,
};
use hash::sha256_hex;
#[cfg(test)]
use icons::PreparedAppUiIcon;
#[cfg(test)]
use icons::validate_app_ui_svg_icon;
use icons::{prepare_app_ui_icons, sync_windows_design_icons};
use json::{
    build_app_json_from_config, build_ui_json_from_config, build_windows_ui_json_from_config,
};
use runtime_asset::{prepare_polyfills_es5_asset, prepare_runtime_asset};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[path = "assets/bundles.rs"]
mod bundles;
#[path = "assets/cache.rs"]
mod cache;
#[path = "assets/clean.rs"]
mod clean;
#[path = "assets/destinations.rs"]
mod destinations;
#[path = "assets/embed_cache.rs"]
mod embed_cache;
#[path = "assets/hash.rs"]
mod hash;
#[path = "assets/icons.rs"]
mod icons;
#[path = "assets/json.rs"]
mod json;
#[path = "assets/lxapp_package.rs"]
mod lxapp_package;
#[path = "assets/runtime.rs"]
mod runtime_asset;
#[path = "assets/system_lxapps.rs"]
mod system_lxapps;
pub(crate) use system_lxapps::{BROWSER_WEBUI, SYSTEM_LXAPPS, TERMINAL_SETTINGS, system_lxapp};
#[path = "assets/sync.rs"]
mod sync;
#[cfg(test)]
#[path = "assets/tests.rs"]
mod tests;
#[path = "assets/ui.rs"]
mod ui;

// There is no default: the CLI ships no webui, so a host enabling the browser names its own.
fn missing_browser_webui() -> anyhow::Error {
    anyhow!(
        "capabilities.browser is on, but browser.webui is not set.\n\n\
         The webui holds the browser's system pages — bookmarks, history, downloads, settings — so \
         every host that ships a browser owns its own. Point the host at \
         it:\n\n  \
         browser:\n    webui:\n      path: <your webui lxapp>\n\n\
         `browser.webui.package`/`version` takes one you publish yourself."
    )
}

pub(crate) fn prepare_windows_design_icon_assets(assets_root: &Path) -> Result<()> {
    let icons = icons::prepare_embedded_windows_design_icons();
    sync_windows_design_icons(assets_root, &icons, None, false)?;
    Ok(())
}

/// Collect build-time warnings for any path-based lxapp bundle whose
/// `view.target` won't run on the Android floor declared in `lingxia.yaml`.
///
/// Background: Vite's modulepreload polyfill (emitted whenever the build is
/// not in legacy/ES5 mode) uses `for...of` over a `NodeList`, which only works
/// from Chromium 51. Android 5.x/6.0 stock WebView is older than that, so a
/// `target: 'es2015'` bundle throws `TypeError: undefined is not a function`
/// on those devices at page load.
///
/// We only inspect *path-based* bundles (source visible in this repo).
/// Package-based bundles are pre-built upstream and outside our control.
fn collect_view_target_warnings(
    project_root: &Path,
    config: &LingXiaConfig,
    android_min_sdk: Option<u32>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let Some(min_sdk) = android_min_sdk else {
        return warnings;
    };
    if min_sdk >= runtime::MODERN_WEBVIEW_MIN_SDK {
        return warnings;
    }
    let Some(resources) = config.resources.as_ref() else {
        return warnings;
    };
    for bundle in &resources.bundles {
        let Some(path) = bundle
            .path
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        else {
            continue;
        };
        let bundle_dir = project_root.join(path);
        let target = match crate::lxapp::view_target_from_dir(&bundle_dir) {
            Ok(Some(t)) => t,
            // Missing target == default modern path, which is the dangerous case.
            Ok(None) => String::new(),
            // Unreadable lxapp.config.ts isn't worth failing for; skip silently.
            Err(_) => continue,
        };
        if target.eq_ignore_ascii_case("es5") {
            continue;
        }
        let displayed_target = if target.is_empty() {
            "(default, modern)".to_string()
        } else {
            format!("'{target}'")
        };
        warnings.push(format!(
            "android.minSdk = {min_sdk} but {path}/lxapp.config.ts has view.target = {displayed_target}.\n  \
             Stock WebView on Android < {threshold} (Chromium < 51) cannot iterate NodeList, \
             which Vite's modulepreload polyfill depends on. Set view.target = 'es5' to route \
             through the legacy pipeline (post-transpile to ES5, no modulepreload polyfill).",
            threshold = runtime::MODERN_WEBVIEW_MIN_SDK,
        ));
    }
    warnings
}

/// Whether any path-based lxapp bundle in the host config emits HTML carrying
/// a `<script src="lx://assets/polyfills.es5.js">` tag (see vite_html.rs /
/// vite_pipeline.rs), so the polyfills asset has to ship alongside it: the
/// legacy ES5 view pipeline, or any build with View plugins.
/// Decoupled from the global runtime decision: a single such bundle still
/// needs the polyfills script even on a minSdk-modern app.
fn any_path_bundle_loads_es5_polyfills(project_root: &Path, config: &LingXiaConfig) -> bool {
    let Some(resources) = config.resources.as_ref() else {
        return false;
    };
    for bundle in &resources.bundles {
        let Some(path) = bundle
            .path
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        else {
            continue;
        };
        if crate::lxapp::read_view_build_config(&project_root.join(path))
            .is_ok_and(|view| view.es5() || view.plugins)
        {
            return true;
        }
    }
    false
}

/// Where a dev session builds each embedded lxapp (by app id), so two sessions of one project
/// never write the same output; `None` builds into `<bundle>/dist`.
pub(crate) type DevOutput<'a> = Option<&'a dyn Fn(&str) -> PathBuf>;

pub(crate) fn prepare_configured_host_assets(
    project_root: &Path,
    config: &LingXiaConfig,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    platforms: &[platform::detector::PlatformType],
    build_targets: &[String],
    _explicit_platforms: bool,
    dev_ws_url: Option<&str>,
    resolved_env: &crate::config::ResolvedEnv,
    dev_output: DevOutput<'_>,
) -> Result<()> {
    let _preparation = crate::build_prepare::Scope::enter();
    let mut cache = HostAssetsCache::load(project_root);
    let app_project_name = config.app.as_ref().map(|a| a.project_name.as_str());

    let needs_embedded_lxapp = platforms.iter().any(|p| {
        matches!(
            p,
            platform::detector::PlatformType::Android
                | platform::detector::PlatformType::Ios
                | platform::detector::PlatformType::MacOs
                | platform::detector::PlatformType::Harmony
                | platform::detector::PlatformType::Windows
        )
    });
    if !needs_embedded_lxapp {
        return Err(anyhow!(
            "No platform requires embedded home LxApp assets for this build"
        ));
    }

    let home_bundle = prepare_home_app_bundle(
        project_root,
        config,
        build_profile,
        progress_override,
        dev,
        dev_output,
        &mut cache,
    )?;
    let mut app_json =
        build_app_json_from_config(config, home_bundle.as_ref(), dev_ws_url, resolved_env)?;
    if let Some(app) = config.app.as_ref()
        && let Some(text) = crate::sdk_text::load(project_root, &app.product_languages())?
    {
        let mut value: serde_json::Value = serde_json::from_str(&app_json)?;
        value["sdkText"] = text.app_json()?;
        app_json = serde_json::to_string_pretty(&value)?;
    }
    let theme_id = config.theme.as_ref().and_then(|theme| theme.id());
    if let Some(pack) = crate::theme::host_theme(project_root, theme_id)? {
        let mut value: serde_json::Value = serde_json::from_str(&app_json)?;
        if !value["theme"].is_object() {
            value["theme"] = serde_json::json!({});
        }
        value["theme"]["pack"] = serde_json::to_value(&pack)?;
        app_json = serde_json::to_string_pretty(&value)?;
    }
    let app_json_hash = sha256_hex(app_json.as_bytes());
    let mut common_bundles = home_bundle.into_iter().collect::<Vec<_>>();
    common_bundles.extend(prepare_resource_lxapp_bundles(
        project_root,
        config,
        build_profile,
        progress_override,
        dev,
        dev_output,
        &mut cache,
    )?);
    if config.browser_system_pages_enabled()
        && platforms
            .iter()
            .any(|platform| config.browser_enabled_for(platform.as_str()))
    {
        let webui = prepare_system_lxapp_bundle(
            &BROWSER_WEBUI,
            project_root,
            config,
            build_profile,
            dev,
            dev_output,
            &mut cache,
        )?;
        common_bundles.push(webui.ok_or_else(missing_browser_webui)?);
    }
    if platforms
        .iter()
        .any(|platform| config.terminal_enabled(platform.as_str()))
        && let Some(settings) = prepare_system_lxapp_bundle(
            &TERMINAL_SETTINGS,
            project_root,
            config,
            build_profile,
            dev,
            dev_output,
            &mut cache,
        )?
    {
        common_bundles.push(settings);
    }
    let prepared_app_ui_icons = prepare_app_ui_icons(project_root, config)?;

    let has_android = platforms
        .iter()
        .any(|p| matches!(p, platform::detector::PlatformType::Android));
    let has_non_android = platforms
        .iter()
        .any(|p| !matches!(p, platform::detector::PlatformType::Android));
    let android_min_sdk = config.android.as_ref().and_then(|a| a.min_sdk);
    if has_android {
        for warning in collect_view_target_warnings(project_root, config, android_min_sdk) {
            eprintln!("{}: {warning}", "warning".yellow().bold());
        }
    }
    let needs_es5_runtime = has_android
        && runtime::target_from_build_targets(build_targets, android_min_sdk)
            == runtime::RuntimeEcmaTarget::Es5;

    // Only Android can require ES5 runtime here (for armv7 builds).
    let prepared_runtime_es5 = if needs_es5_runtime {
        Some(prepare_runtime_asset(runtime::RuntimeEcmaTarget::Es5))
    } else {
        None
    };
    let prepared_runtime_es2020 = if has_non_android || !needs_es5_runtime {
        Some(prepare_runtime_asset(runtime::RuntimeEcmaTarget::Es2020))
    } else {
        None
    };
    // Polyfills ship whenever a bundle's HTML references them — i.e., the
    // bundle opts into view.target = 'es5' or View plugins. Independent of
    // needs_es5_runtime: an app with minSdk >= 24 can still contain a single
    // such bundle whose HTML loads polyfills.es5.js.
    let prepared_polyfills_es5 =
        if has_android && any_path_bundle_loads_es5_polyfills(project_root, config) {
            Some(prepare_polyfills_es5_asset())
        } else {
            None
        };

    // Deduplicate resource destinations (iOS/macOS can share the same Swift package dir).
    let mut prepared_resource_roots: HashSet<PathBuf> = HashSet::new();

    let host_assets = config.assets.as_ref().map(|dir| project_root.join(dir));

    for platform in platforms {
        match platform {
            platform::detector::PlatformType::Android => {
                let ui_json =
                    build_ui_json_from_config(config, &prepared_app_ui_icons, platform.as_str())?;
                let ui_json_hash = ui_json.as_ref().map(|json| sha256_hex(json.as_bytes()));
                let assets_root = platform::detector::resolve_android_assets_dir(project_root);
                prepare_android_assets_root(
                    &assets_root,
                    &app_json,
                    &app_json_hash,
                    ui_json.as_deref(),
                    ui_json_hash.as_deref(),
                    &common_bundles,
                    prepared_runtime_es5
                        .as_ref()
                        .or(prepared_runtime_es2020.as_ref()),
                    prepared_polyfills_es5.as_ref(),
                    &mut cache,
                )?;
                sync_host_assets(&assets_root, host_assets.as_deref())?;
            }
            platform::detector::PlatformType::Ios => {
                if !crate::platform::apple::is_macos() {
                    // Keep parity with platform detection: iOS builds are skipped on non-macOS hosts.
                    continue;
                }
                let ui_json =
                    build_ui_json_from_config(config, &prepared_app_ui_icons, platform.as_str())?;
                let ui_json_hash = ui_json.as_ref().map(|json| sha256_hex(json.as_bytes()));
                let ios_dir =
                    crate::platform::ios::resolve_ios_dir(project_root, config.ios.as_ref())?;
                let resources_dir = crate::platform::ios::get_resources_dir(
                    &ios_dir,
                    config.ios.as_ref(),
                    app_project_name,
                )?;
                prepare_apple_resources_root(
                    &resources_dir,
                    &app_json,
                    &app_json_hash,
                    ui_json.as_deref(),
                    ui_json_hash.as_deref(),
                    &common_bundles,
                    &prepared_app_ui_icons,
                    prepared_runtime_es2020.as_ref(),
                    &mut prepared_resource_roots,
                    &mut cache,
                )?;
                sync_host_assets(&resources_dir, host_assets.as_deref())?;
            }
            platform::detector::PlatformType::MacOs => {
                if !crate::platform::apple::is_macos() {
                    // Keep parity with platform detection: macOS builds are skipped on non-macOS hosts.
                    continue;
                }
                let ui_json =
                    build_ui_json_from_config(config, &prepared_app_ui_icons, platform.as_str())?;
                let ui_json_hash = ui_json.as_ref().map(|json| sha256_hex(json.as_bytes()));
                let macos_dir =
                    crate::platform::macos::resolve_macos_dir(project_root, config.macos.as_ref())?;
                let resources_dir = crate::platform::macos::get_resources_dir(
                    &macos_dir,
                    config.macos.as_ref(),
                    app_project_name,
                )?;
                prepare_apple_resources_root(
                    &resources_dir,
                    &app_json,
                    &app_json_hash,
                    ui_json.as_deref(),
                    ui_json_hash.as_deref(),
                    &common_bundles,
                    &prepared_app_ui_icons,
                    prepared_runtime_es2020.as_ref(),
                    &mut prepared_resource_roots,
                    &mut cache,
                )?;
                sync_host_assets(&resources_dir, host_assets.as_deref())?;
            }
            platform::detector::PlatformType::Harmony => {
                let ui_json =
                    build_ui_json_from_config(config, &prepared_app_ui_icons, platform.as_str())?;
                let ui_json_hash = ui_json.as_ref().map(|json| sha256_hex(json.as_bytes()));
                let rawfile_root =
                    crate::platform::harmony::resolve_harmony_rawfile_dir(project_root)?;
                prepare_harmony_rawfile_root(
                    &rawfile_root,
                    &app_json,
                    &app_json_hash,
                    ui_json.as_deref(),
                    ui_json_hash.as_deref(),
                    &common_bundles,
                    prepared_runtime_es2020.as_ref(),
                    &mut cache,
                )?;
                sync_host_assets(&rawfile_root, host_assets.as_deref())?;
            }
            platform::detector::PlatformType::Windows => {
                let windows_ui_json =
                    build_windows_ui_json_from_config(config, &prepared_app_ui_icons)?;
                let windows_ui_json_hash = windows_ui_json
                    .as_ref()
                    .map(|json| sha256_hex(json.as_bytes()));
                let assets_root =
                    crate::platform::windows::resolve_windows_assets_dir(project_root)?;
                prepare_windows_assets_root(
                    &assets_root,
                    &app_json,
                    &app_json_hash,
                    windows_ui_json.as_deref(),
                    windows_ui_json_hash.as_deref(),
                    &common_bundles,
                    &prepared_app_ui_icons,
                    prepared_runtime_es2020.as_ref(),
                    &mut cache,
                )?;
                sync_host_assets(&assets_root, host_assets.as_deref())?;
                if config
                    .app
                    .as_ref()
                    .is_some_and(|app| app.home_app_id.is_none())
                {
                    stage_windows_host_icon(project_root, &assets_root)?;
                }
                // The chrome tile is a nicety: an unreadable launcher icon
                // must not fail the asset step (the macOS bundle path agrees).
                let host_icon = project_root.join("AppIcon.png");
                if host_icon.is_file()
                    && let Err(err) =
                        crate::r#gen::icons::write_host_chrome_icon(&host_icon, &assets_root)
                {
                    eprintln!(
                        "{}: skipping host chrome icon: {err:#}",
                        "warning".yellow().bold()
                    );
                }
            }
        }
    }

    cache.save(project_root)?;
    Ok(())
}
