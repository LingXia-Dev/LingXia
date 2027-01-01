use crate::config::LingXiaConfig;
use crate::platform::{self, BuildProfile};
use anyhow::{Result, anyhow};
pub(crate) use bundles::resolve_home_bundle_dir;
use bundles::{
    prepare_home_app_bundle, prepare_resource_bundles, prepare_system_lxapp_bundle,
    warn_missing_gpu,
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
#[cfg(test)]
use json::build_app_json_from_config;
pub(crate) use json::set_dev_urls;
use json::{
    build_app_json_from_config_with_pairing, build_ui_json_from_config,
    build_windows_ui_json_from_config,
};
use runtime_asset::prepare_runtime_asset;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

mod bundles;
mod cache;
mod clean;
mod destinations;
mod embed_cache;
mod hash;
mod icons;
mod json;
mod lxapp_package;
mod runtime_asset;
mod system_lxapps;
pub(crate) use system_lxapps::{BROWSER_WEBUI, SYSTEM_LXAPPS, TERMINAL_SETTINGS, system_lxapp};
mod sync;
#[cfg(test)]
mod tests;
mod ui;
mod view_contract;
pub(crate) use view_contract::{HostCrates, host_metadata};

/// The folder a `path` of `lingxia.yaml` names. Its real path: builds count and compare the parts of
/// file names under it, and a `..` left in the middle puts both off.
pub(crate) fn configured_dir(project_root: &Path, path: &str) -> PathBuf {
    let dir = project_root.join(path);
    dunce::canonicalize(&dir).unwrap_or(dir)
}

/// Whether the crates the host at `dir` builds with link WebView without `capabilities.webview`.
/// Crates that cannot be read fail the build itself, with cargo's own words.
fn links_webview_anyway(dir: &Path, platform: &str) -> bool {
    host_metadata(dir, HostCrates::Resolve).is_ok_and(|crates| {
        crate::native_features::always_links_webview(&crates, platform).is_some()
    })
}

/// The device would refuse each page of `dists` compiled for another View contract with
/// VIEW_COMPAT; a build, or `lingxia check`, says so first.
pub(crate) fn ensure_host_renders(
    project_root: &Path,
    config: &LingXiaConfig,
    dists: &[&Path],
    crates: HostCrates,
) -> Result<()> {
    match config.get_rust_lib_name() {
        Some(native) => {
            view_contract::ensure_host_renders(&project_root.join(native), dists, crates)
        }
        None => Ok(()),
    }
}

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

/// Where a dev session builds each embedded lxapp (by app id), so two sessions of one project
/// never write the same output; `None` builds into the bundle's own output folder.
pub(crate) type DevOutput<'a> = Option<&'a dyn Fn(&str) -> PathBuf>;

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_configured_host_assets(
    project_root: &Path,
    config: &LingXiaConfig,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    platforms: &[platform::detector::PlatformType],
    explicit_platforms: bool,
    dev_ws_url: Option<&str>,
    resolved_env: &crate::config::ResolvedEnv,
    dev_output: DevOutput<'_>,
) -> Result<()> {
    prepare_configured_host_assets_with_pairing(
        project_root,
        config,
        build_profile,
        progress_override,
        dev,
        platforms,
        explicit_platforms,
        dev_ws_url,
        None,
        resolved_env,
        dev_output,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_configured_host_assets_with_pairing(
    project_root: &Path,
    config: &LingXiaConfig,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    platforms: &[platform::detector::PlatformType],
    _explicit_platforms: bool,
    dev_ws_url: Option<&str>,
    dev_pairing: Option<&lingxia_host_config::DevPairingConfig>,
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

    warn_missing_gpu(project_root, config, platforms);
    let home_bundle = prepare_home_app_bundle(
        project_root,
        config,
        build_profile,
        progress_override,
        dev,
        dev_output,
        &mut cache,
    )?;
    if let Some(bundle) = &home_bundle {
        bundles::validate_home_page(config, platforms, &bundle.dist_dir)?;
    }
    let mut app_json = build_app_json_from_config_with_pairing(
        config,
        home_bundle.as_ref(),
        dev_ws_url,
        dev_pairing,
        resolved_env,
    )?;
    if let Some(app) = config.app.as_ref()
        && let Some(text) = crate::sdk_text::load(project_root, &app.product_languages())?
    {
        let mut value: serde_json::Value = serde_json::from_str(&app_json)?;
        value["sdkText"] = text.app_json()?;
        app_json = serde_json::to_string_pretty(&value)?;
    }
    let theme_id = config.theme.as_ref().and_then(|theme| theme.id());
    let theme = crate::theme::host_theme(project_root, theme_id)?;
    let fonts = theme.as_ref().map_or(&[][..], |theme| &theme.fonts);
    if let Some(theme) = &theme {
        let mut value: serde_json::Value = serde_json::from_str(&app_json)?;
        if !value["theme"].is_object() {
            value["theme"] = serde_json::json!({});
        }
        value["theme"]["pack"] = serde_json::to_value(&theme.pack)?;
        value["theme"]["written"] = serde_json::to_value(&theme.written)?;
        app_json = serde_json::to_string_pretty(&value)?;
    }

    let mut common_bundles = home_bundle.into_iter().collect::<Vec<_>>();
    common_bundles.extend(prepare_resource_bundles(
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
    let dists: Vec<&Path> = common_bundles
        .iter()
        .map(|bundle| bundle.dist_dir.as_path())
        .collect();
    ensure_host_renders(project_root, config, &dists, HostCrates::Resolve)?;
    let _archives = bundles::stage_locked_plugins(project_root, &mut common_bundles)?;
    let prepared_app_ui_icons = prepare_app_ui_icons(project_root, config)?;

    let prepared_runtime = config.webview_enabled().then(prepare_runtime_asset);

    // Deduplicate resource destinations (iOS/macOS can share the same Swift package dir).
    let mut prepared_resource_roots: HashSet<PathBuf> = HashSet::new();

    let host_assets = config.assets.as_ref().map(|dir| project_root.join(dir));

    for platform in platforms {
        // Phones ignore the flag, and iOS may share its package, and this file, with macOS.
        let terminal = match platform.as_str() {
            "android" | "harmony" => true,
            "ios" => config.terminal_enabled("macos"),
            desktop => config.terminal_enabled(desktop),
        };
        let mut app_json = app_json.clone();
        if !terminal && config.capabilities.as_ref().is_some_and(|c| c.terminal) {
            let mut value: serde_json::Value = serde_json::from_str(&app_json)?;
            value["capabilities"]["terminal"] = false.into();
            app_json = serde_json::to_string_pretty(&value)?;
        }
        let app_json_hash = sha256_hex(app_json.as_bytes());
        let common_bundles = common_bundles
            .iter()
            .filter(|bundle| terminal || bundle.asset_name != TERMINAL_SETTINGS.app_id)
            .cloned()
            .collect::<Vec<_>>();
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
                    prepared_runtime.as_ref(),
                    &mut cache,
                )?;
                sync_host_assets(&assets_root, host_assets.as_deref())?;
                crate::theme::place_fonts(&assets_root, fonts)?;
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
                    prepared_runtime.as_ref(),
                    &mut prepared_resource_roots,
                    &mut cache,
                )?;
                sync_host_assets(&resources_dir, host_assets.as_deref())?;
                crate::theme::place_fonts(&resources_dir, fonts)?;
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
                    prepared_runtime.as_ref(),
                    &mut prepared_resource_roots,
                    &mut cache,
                )?;
                sync_host_assets(&resources_dir, host_assets.as_deref())?;
                crate::theme::place_fonts(&resources_dir, fonts)?;
            }
            platform::detector::PlatformType::Harmony => {
                let ui_json =
                    build_ui_json_from_config(config, &prepared_app_ui_icons, platform.as_str())?;
                let ui_json_hash = ui_json.as_ref().map(|json| sha256_hex(json.as_bytes()));
                let rawfile_root =
                    crate::platform::harmony::resolve_harmony_rawfile_dir(project_root)?;
                let linked_runtime = (prepared_runtime.is_none()
                    && (config.get_rust_lib_name()).is_some_and(|native| {
                        links_webview_anyway(&project_root.join(native), "harmony")
                    }))
                .then(prepare_runtime_asset);
                prepare_harmony_rawfile_root(
                    &rawfile_root,
                    &app_json,
                    &app_json_hash,
                    ui_json.as_deref(),
                    ui_json_hash.as_deref(),
                    &common_bundles,
                    prepared_runtime.as_ref().or(linked_runtime.as_ref()),
                    &mut cache,
                )?;
                sync_host_assets(&rawfile_root, host_assets.as_deref())?;
                crate::theme::place_fonts(&rawfile_root, fonts)?;
            }
            platform::detector::PlatformType::Windows => {
                let windows_dir = crate::platform::windows::resolve_windows_dir(project_root)?;
                let linked_runtime = (prepared_runtime.is_none()
                    && links_webview_anyway(&windows_dir, "windows"))
                .then(prepare_runtime_asset);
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
                    prepared_runtime.as_ref().or(linked_runtime.as_ref()),
                    &mut cache,
                )?;
                sync_host_assets(&assets_root, host_assets.as_deref())?;
                crate::theme::place_fonts(&assets_root, fonts)?;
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

    if let Some(line) = crate::theme::fonts_added(fonts) {
        println!("  {} {line}", "✓".green());
    }
    cache.save(project_root)?;
    Ok(())
}
