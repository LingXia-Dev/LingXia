use super::cache::{HostAssetsCache, LxAppBuildStamp};
use super::embed_cache::EmbedCache;
use super::hash::{hash_tree, path_key, sha256_hex};
use super::lxapp_package::{resolve_lxapp_package, resolve_lxplugin_package};
use super::system_lxapps::{SystemLxapp, resolve_system_lxapp};
use crate::config::{HOST_CONFIG_FILE, LingXiaConfig, ResourceBundleConfig};
use crate::lxapp;
use crate::platform::BuildProfile;
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use semver::Version;
use sha2::Digest;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub(super) struct PreparedResourceBundle {
    pub(super) dist_dir: PathBuf,
    pub(super) asset_name: String,
    pub(super) dist_hash: String,
    pub(super) version: String,
}

struct ResourceBundlePlan {
    bundle_dir: PathBuf,
    asset_name: String,
    output_dir: PathBuf,
    version: String,
    dev: bool,
    build: bool,
    /// Built into the dev session's own directory rather than the bundle's output folder, seeded
    /// from and recorded in this cache.
    embed_cache: Option<EmbedCache>,
}

/// A bundle a dev session builds goes to that session's directory; a prebuilt bundle, an
/// explicit build and packaging keep `<bundle>/dist`.
fn embed_output_dir(
    bundle_dir: &Path,
    app_id: &str,
    dev: bool,
    build: bool,
    dev_output: super::DevOutput<'_>,
) -> (PathBuf, bool) {
    match dev_output.filter(|_| dev && build) {
        Some(output) => (output(app_id), true),
        None => (bundle_dir.join(lxapp::LXAPP_OUTPUT), false),
    }
}

/// As [`embed_output_dir`], but with a plugin's output folder, which a package brings too.
fn plugin_output_dir(
    bundle_dir: &Path,
    asset_name: &str,
    dev: bool,
    build: bool,
    dev_output: super::DevOutput<'_>,
) -> (PathBuf, bool) {
    match embed_output_dir(bundle_dir, asset_name, dev, build, dev_output) {
        (_, false) => (bundle_dir.join(lxapp::PLUGIN_OUTPUT), false),
        output => output,
    }
}

pub(super) fn validate_home_page(
    config: &LingXiaConfig,
    platforms: &[crate::platform::detector::PlatformType],
    dist: &Path,
) -> Result<()> {
    let home = config
        .app
        .as_ref()
        .and_then(|app| app.home_app_id.as_deref())
        .map(str::trim);
    for surface in config.surfaces.iter().flatten() {
        let Some(page) = surface.page.as_deref().map(str::trim) else {
            continue;
        };
        if surface.role != crate::config::SurfaceRole::Main
            || surface.lxapp.as_deref().map(str::trim) != home
            || !platforms.iter().any(|platform| {
                crate::config::surface_available_for_target(surface, platform.as_str())
            })
        {
            continue;
        }
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(dist.join("lxapp.json"))?)?;
        let names: Vec<_> = manifest["pages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry["name"].as_str())
            .collect();
        if !names.contains(&page) {
            return Err(anyhow!(
                "surfaces: home page '{page}' is missing from lxapp.json. Available pages: {}",
                names.join(", ")
            ));
        }
    }
    Ok(())
}

pub(super) fn prepare_home_app_bundle(
    project_root: &Path,
    config: &LingXiaConfig,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    dev_output: super::DevOutput<'_>,
    cache: &mut HostAssetsCache,
) -> Result<Option<PreparedResourceBundle>> {
    let app = config
        .app
        .as_ref()
        .ok_or_else(|| anyhow!("Missing app settings in {}", HOST_CONFIG_FILE))?;
    let Some(home_app_id) = app.home_app_id.as_deref() else {
        return Ok(None);
    };
    if let Some(bundle) = resource_bundle_for_app_id(config, home_app_id)
        && resource_bundle_has_source(bundle)
    {
        println!("{}", "Preparing home LxApp bundle...".bold());
        return prepare_resource_bundle(
            project_root,
            config,
            bundle,
            "home-lxapp",
            build_profile,
            progress_override,
            dev,
            dev_output,
            cache,
        )
        .map(Some);
    }

    Err(anyhow!(
        "app.controlAppId '{}' requires a matching resources.bundles entry with path or package",
        home_app_id
    ))
}

/// Every `resources.bundles` entry with a source except the home lxapp: guest lxapps under
/// `<appId>/`, plugins under `lxplugin/<lxPluginId>/`.
pub(super) fn prepare_resource_bundles(
    project_root: &Path,
    config: &LingXiaConfig,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    dev_output: super::DevOutput<'_>,
    cache: &mut HostAssetsCache,
) -> Result<Vec<PreparedResourceBundle>> {
    let home_app_id = config
        .app
        .as_ref()
        .and_then(|app| app.home_app_id.as_deref())
        .unwrap_or_default();
    let Some(resources) = config.resources.as_ref() else {
        return Ok(Vec::new());
    };

    let mut bundles = Vec::new();
    for bundle in &resources.bundles {
        // home_app_id is staged by `prepare_home_app_bundle`. SDK-reserved appIds
        // (e.g. `BROWSER_WEBUI.app_id`) are rejected by `LingXiaConfig::validate`.
        if bundle.is_lxapp() && bundle.app_id == home_app_id {
            continue;
        }
        if !resource_bundle_has_source(bundle) {
            continue;
        }
        if let Some(plugin_id) = bundle.plugin_id() {
            println!("{}", format!("Preparing plugin bundle: {plugin_id}").bold());
            bundles.push(prepare_plugin_bundle(
                project_root,
                bundle,
                plugin_id,
                build_profile,
                progress_override,
                dev,
                dev_output,
                cache,
            )?);
            continue;
        }
        println!(
            "{}",
            format!("Preparing resource bundle: {}", bundle.app_id).bold()
        );
        bundles.push(prepare_resource_bundle(
            project_root,
            config,
            bundle,
            "resource-lxapp",
            build_profile,
            progress_override,
            dev,
            dev_output,
            cache,
        )?);
    }
    Ok(bundles)
}

fn resource_bundle_for_app_id<'a>(
    config: &'a LingXiaConfig,
    app_id: &str,
) -> Option<&'a ResourceBundleConfig> {
    config
        .resources
        .as_ref()?
        .lxapp_bundles()
        .find(|bundle| bundle.app_id == app_id)
}

fn resource_bundle_has_source(bundle: &ResourceBundleConfig) -> bool {
    bundle
        .path
        .as_deref()
        .map(str::trim)
        .is_some_and(|value| !value.is_empty())
        || bundle
            .package
            .as_deref()
            .map(str::trim)
            .is_some_and(|value| !value.is_empty())
}

/// Resolve the configured home lxapp source for build-time consumers that
/// need its manifest before platform packaging. Package sources use the same
/// resolver and cache as asset preparation, so callers never invent a
/// path-only approximation of the bundle model.
pub(crate) fn resolve_home_bundle_dir(
    project_root: &Path,
    config: &LingXiaConfig,
) -> Result<Option<PathBuf>> {
    let Some(home_app_id) = config
        .app
        .as_ref()
        .and_then(|app| app.home_app_id.as_deref())
    else {
        return Ok(None);
    };
    let Some(bundle) = resource_bundle_for_app_id(config, home_app_id) else {
        return Ok(None);
    };
    if !resource_bundle_has_source(bundle) {
        return Ok(None);
    }
    resolve_resource_bundle_source(project_root, bundle).map(|source| Some(source.bundle_dir))
}

fn prepare_resource_bundle(
    project_root: &Path,
    config: &LingXiaConfig,
    bundle: &ResourceBundleConfig,
    cache_kind: &str,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    dev_output: super::DevOutput<'_>,
    cache: &mut HostAssetsCache,
) -> Result<PreparedResourceBundle> {
    let source = resolve_resource_bundle_source(project_root, bundle)?;
    ensure_webview_capability(config, &source.bundle_dir, &bundle.app_id)?;
    prepare_lxapp_bundle_dir(
        project_root,
        source.bundle_dir,
        &bundle.app_id,
        &format!("resources.bundles[{}]", bundle.app_id),
        cache_kind,
        build_profile,
        progress_override,
        dev,
        source.build,
        dev_output,
        cache,
    )
}

/// Without `capabilities.webview` the host links no WebView, so an lxapp that needs one is
/// refused here rather than failing on the device.
fn ensure_webview_capability(
    config: &LingXiaConfig,
    bundle_dir: &Path,
    app_id: &str,
) -> Result<()> {
    if config.webview_enabled() || !bundle_dir.join("lxapp.json").is_file() {
        return Ok(());
    }
    match lxapp::webview_use(bundle_dir)? {
        Some(reason) => Err(anyhow!(
            "lxapp '{app_id}' needs WebView ({reason}); enable capabilities.webview in {HOST_CONFIG_FILE}"
        )),
        None => Ok(()),
    }
}

/// An lxapp whose pages need the GPU renderer still builds for a host without it, since a page
/// can check for WebGPU and handle a video's error; the build names the pages to check.
pub(super) fn warn_missing_gpu(
    project_root: &Path,
    config: &LingXiaConfig,
    platforms: &[crate::platform::detector::PlatformType],
) {
    let platforms: Vec<&str> = platforms
        .iter()
        .map(|platform| platform.as_str())
        .filter(|platform| config.leaves_out_gpu(platform))
        .collect();
    let terminal = config.capabilities.as_ref().is_some_and(|c| c.terminal);
    for platform in platforms.iter().filter(|_| terminal) {
        if matches!(*platform, "macos" | "windows") {
            eprintln!(
                "{}: capabilities.terminal is left out of {platform}, which builds without the GPU \
                 renderer the terminal needs; see {platform}.gpu in {HOST_CONFIG_FILE}",
                "warning".yellow().bold()
            );
        }
    }
    let Some(resources) = config.resources.as_ref().filter(|_| !platforms.is_empty()) else {
        return;
    };
    for bundle in resources.lxapp_bundles() {
        let Some(path) = bundle.path.as_deref().map(str::trim) else {
            continue;
        };
        let used = lxapp::gpu_use(&project_root.join(path));
        for platform in &platforms {
            if let Some(warning) = missing_gpu(platform, &bundle.app_id, &used) {
                eprintln!("{}: {warning}", "warning".yellow().bold());
            }
        }
    }
}

fn missing_gpu(platform: &str, app_id: &str, used: &lxapp::GpuUse) -> Option<String> {
    // Android's own player shows a video file under the page; a pushed stream has none.
    let video = if platform == "android" {
        ("pushed video streams", used.video_stream.as_ref())
    } else {
        let place = used.video.as_ref().or(used.video_stream.as_ref());
        ("<video>", place)
    };
    let missing: Vec<String> = [("WebGPU", used.webgpu.as_ref()), video]
        .into_iter()
        .filter_map(|(what, place)| place.map(|place| format!("{what} ({place})")))
        .collect();
    (!missing.is_empty()).then(|| {
        format!(
            "lxapp '{app_id}' uses {}, which {platform} builds without the GPU renderer cannot \
             show; see {platform}.gpu in {HOST_CONFIG_FILE}",
            missing.join(" and ")
        )
    })
}

struct ResourceBundleSource {
    bundle_dir: PathBuf,
    build: bool,
}

fn resolve_resource_bundle_source(
    project_root: &Path,
    bundle: &ResourceBundleConfig,
) -> Result<ResourceBundleSource> {
    if let Some(path) = bundle
        .path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        return Ok(ResourceBundleSource {
            bundle_dir: super::configured_dir(project_root, path),
            build: true,
        });
    }

    let id = bundle.plugin_id().unwrap_or(&bundle.app_id);
    let package = bundle
        .package
        .as_deref()
        .map(str::trim)
        .filter(|package| !package.is_empty())
        .ok_or_else(|| anyhow!("resources.bundles[{id}] must set path or package"))?;
    let version = bundle
        .version
        .as_deref()
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_string)
        .unwrap_or_else(crate::versions::npm_compat_range);
    let config_key = format!("resources.bundles[{id}]");
    let bundle_dir = if bundle.is_lxapp() {
        resolve_lxapp_package(
            project_root,
            package,
            &version,
            "resource-lxapp",
            &config_key,
        )?
    } else {
        resolve_lxplugin_package(
            project_root,
            package,
            &version,
            "resource-lxplugin",
            &config_key,
        )?
    };
    Ok(ResourceBundleSource {
        bundle_dir,
        build: false,
    })
}

/// Where a bundled plugin lands in the host assets; the runtime looks for it there.
fn plugin_asset_name(plugin_id: &str) -> String {
    format!("lxplugin/{plugin_id}")
}

/// Builds (or takes the prebuilt output of) a `type: lxplugin` bundle, like an lxapp bundle.
fn prepare_plugin_bundle(
    project_root: &Path,
    bundle: &ResourceBundleConfig,
    plugin_id: &str,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    dev_output: super::DevOutput<'_>,
    cache: &mut HostAssetsCache,
) -> Result<PreparedResourceBundle> {
    let config_key = format!("resources.bundles[{plugin_id}]");
    let source = resolve_resource_bundle_source(project_root, bundle)?;
    let manifest = source.bundle_dir.join("lxplugin.json");
    if !manifest.is_file() {
        return Err(anyhow!(
            "Configured {config_key} is not an lxplugin: no lxplugin.json in {}",
            source.bundle_dir.display()
        ));
    }
    if source.build && source.bundle_dir.join("lxapp.json").is_file() {
        return Err(anyhow!(
            "{config_key}: {} has both lxapp.json and lxplugin.json, and would build as an lxapp; \
             move the plugin into a folder of its own",
            source.bundle_dir.display()
        ));
    }
    let version = read_lxplugin_version(&manifest, plugin_id, &config_key, true)?;
    let asset_name = plugin_asset_name(plugin_id);
    let (output_dir, into_session) = plugin_output_dir(
        &source.bundle_dir,
        &asset_name,
        dev,
        source.build,
        dev_output,
    );
    let embed_cache =
        into_session.then(|| EmbedCache::new(project_root, build_profile, &asset_name));
    let plan = ResourceBundlePlan {
        bundle_dir: source.bundle_dir,
        asset_name,
        output_dir,
        version,
        dev,
        build: source.build,
        embed_cache,
    };
    let prepared = prepare_lxapp_plan(
        plan,
        build_profile,
        progress_override,
        "resource-lxplugin",
        cache,
    )?;
    let built = prepared.dist_dir.join("lxplugin.json");
    if !built.is_file() {
        return Err(anyhow!(
            "{config_key} build output has no lxplugin.json: {}",
            prepared.dist_dir.display()
        ));
    }
    read_lxplugin_version(&built, plugin_id, &config_key, false)?;
    Ok(prepared)
}

/// The `version` of an `lxplugin.json` whose `lxPluginId` is `plugin_id`. A `minRuntime` must lie
/// in the host lines this CLI builds, as for a bundled lxapp.
fn read_lxplugin_version(
    path: &Path,
    plugin_id: &str,
    config_key: &str,
    source: bool,
) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(&fs::read_to_string(path)?)
        .with_context(|| format!("{} is not valid JSON", path.display()))?;
    let declared = value
        .get("lxPluginId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or_default();
    if declared != plugin_id {
        return Err(anyhow!(
            "{config_key}.lxPluginId '{plugin_id}' does not match {} lxPluginId '{declared}'",
            path.display()
        ));
    }
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or_default();
    Version::parse(version).map_err(|_| {
        anyhow!(
            "version in {} must be a semantic version (major.minor.patch)",
            path.display()
        )
    })?;
    if source {
        crate::versions::plugin_build_target(&value).map(|_| ())
    } else {
        crate::versions::packaged_plugin_target(&value)
            .and_then(|min| crate::versions::ensure_build_target(&min))
    }
    .with_context(|| format!("{config_key}: {}", path.display()))?;
    Ok(version.to_string())
}

fn prepare_lxapp_bundle_dir(
    project_root: &Path,
    bundle_dir: PathBuf,
    expected_app_id: &str,
    config_key: &str,
    cache_kind: &str,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    dev: bool,
    build: bool,
    dev_output: super::DevOutput<'_>,
    cache: &mut HostAssetsCache,
) -> Result<PreparedResourceBundle> {
    if !bundle_dir.exists() {
        return Err(anyhow!(
            "Configured {config_key}.path not found: {}",
            bundle_dir.display()
        ));
    }
    // `lxapp.json` makes a directory an lxapp, as for `lingxia dev`; a source bundle without
    // `lxapp.config.ts` builds with the default pipeline.
    let lxapp_json = bundle_dir.join("lxapp.json");
    if !lxapp_json.exists() {
        return Err(anyhow!(
            "Configured {config_key} is not an lxapp: no lxapp.json in {}",
            bundle_dir.display()
        ));
    }
    let metadata = read_lxapp_metadata(&lxapp_json)?;
    if metadata.app_id != expected_app_id {
        return Err(anyhow!(
            "{config_key}.appId '{}' does not match {} appId '{}'",
            expected_app_id,
            lxapp_json.display(),
            metadata.app_id
        ));
    }

    let (output_dir, into_session) =
        embed_output_dir(&bundle_dir, &metadata.app_id, dev, build, dev_output);
    let embed_cache =
        into_session.then(|| EmbedCache::new(project_root, build_profile, &metadata.app_id));
    let plan = ResourceBundlePlan {
        bundle_dir: bundle_dir.clone(),
        asset_name: metadata.app_id,
        output_dir,
        version: metadata.version,
        dev,
        build,
        embed_cache,
    };

    prepare_lxapp_plan(plan, build_profile, progress_override, cache_kind, cache)
}

/// Builds the host's copy of a system lxapp, or `None` when it configures none.
pub(super) fn prepare_system_lxapp_bundle(
    system: &SystemLxapp,
    project_root: &Path,
    config: &LingXiaConfig,
    build_profile: BuildProfile,
    dev: bool,
    dev_output: super::DevOutput<'_>,
    cache: &mut HostAssetsCache,
) -> Result<Option<PreparedResourceBundle>> {
    let Some(source) = resolve_system_lxapp(system, project_root, config)? else {
        return Ok(None);
    };
    let lxapp_json = source.bundle_dir.join("lxapp.json");
    if !lxapp_json.exists() {
        return Err(anyhow!(
            "Configured {} must contain lxapp.json: {}",
            system.key,
            source.bundle_dir.display()
        ));
    }
    let metadata = read_lxapp_metadata(&lxapp_json)?;
    validate_system_lxapp_metadata(system, &metadata, &lxapp_json)?;
    ensure_webview_capability(config, &source.bundle_dir, &metadata.app_id)?;

    let (output_dir, into_session) = embed_output_dir(
        &source.bundle_dir,
        &metadata.app_id,
        dev,
        source.build,
        dev_output,
    );
    let embed_cache =
        into_session.then(|| EmbedCache::new(project_root, build_profile, &metadata.app_id));

    let plan = ResourceBundlePlan {
        bundle_dir: source.bundle_dir,
        asset_name: metadata.app_id,
        output_dir,
        version: metadata.version,
        dev,
        build: source.build,
        embed_cache,
    };

    let bundle = prepare_lxapp_plan(plan, build_profile, None, system.kind, cache)?;
    let manifest = bundle.dist_dir.join("lxapp.json");
    if !manifest.is_file() {
        return Err(anyhow!(
            "{} build output has no manifest: {}",
            system.key,
            manifest.display()
        ));
    }
    let built_metadata = read_lxapp_metadata(&manifest)?;
    validate_system_lxapp_metadata(system, &built_metadata, &manifest)?;
    Ok(Some(bundle))
}

fn prepare_lxapp_plan(
    plan: ResourceBundlePlan,
    build_profile: BuildProfile,
    progress_override: Option<&str>,
    kind: &str,
    cache: &mut HostAssetsCache,
) -> Result<PreparedResourceBundle> {
    let _preparation = crate::build_prepare::Scope::enter();
    // A dev session prepared once at start; its companion keeps outputs live.
    if plan.build && !plan.dev {
        crate::build_prepare::prepare(&plan.bundle_dir)?;
    }
    let cache_key = format!(
        "{}|{}|{}|dev={}",
        path_key(&plan.bundle_dir),
        build_profile.as_str(),
        kind,
        plan.dev
    );
    let inputs_hash = hash_resource_bundle_inputs(&plan)?;
    let mut needs_build = plan.build;
    let embed = plan.embed_cache.as_ref();

    if let Some(embed_cache) = embed {
        // Clients that cannot be written are the build's to report.
        let seeded = refresh_native_clients(&plan.bundle_dir).is_ok()
            && embed_cache
                .seed(&plan.bundle_dir, &inputs_hash, &plan.output_dir)
                .unwrap_or_else(|error| {
                    eprintln!("  {} last embed build unreadable: {error:#}", "!".yellow());
                    false
                });
        needs_build = !seeded;
    } else if plan.build
        && let Some(stamp) = cache.lxapp_builds.get(&cache_key)
        && stamp.inputs_hash == inputs_hash
        && plan.output_dir.exists()
    {
        needs_build = hash_tree(&plan.output_dir, &[])? != stamp.dist_hash;
    }

    if needs_build {
        println!(
            "  {} {}",
            "Building bundle...".cyan(),
            plan.bundle_dir.display()
        );
        let lxapp_options = lxapp::BuildOptions::cli(
            matches!(build_profile, BuildProfile::Release),
            false,
            progress_override,
        )?;
        if embed.is_some() {
            lxapp::build_in_dir_for_dev(&plan.bundle_dir, lxapp_options, Some(&plan.output_dir))?;
        } else if plan.dev {
            lxapp::build_in_dir_for_dev(&plan.bundle_dir, lxapp_options, None)?;
        } else {
            lxapp::build_in_dir(&plan.bundle_dir, lxapp_options)?;
        }
    } else {
        let message = if embed.is_some() {
            "bundle unchanged, copied its last build"
        } else if plan.build {
            "bundle unchanged, skip build"
        } else {
            "using prebuilt bundle"
        };
        println!(
            "  {} {}: {}",
            "✓".green(),
            message,
            plan.bundle_dir.display()
        );
    }

    if !plan.output_dir.exists() {
        return Err(anyhow!(
            "Bundle build output not found: {}",
            plan.output_dir.display()
        ));
    }

    crate::lxapp::stamp_output_html(&plan.output_dir).with_context(|| {
        format!(
            "LxApp bundle {} failed to hide CSS scrollbars in {}",
            plan.asset_name,
            plan.output_dir.display()
        )
    })?;

    let dist_hash = hash_tree(&plan.output_dir, &[])?;
    if needs_build
        && let Some(embed_cache) = embed
        && let Err(error) =
            embed_cache.store(&plan.bundle_dir, &inputs_hash, &plan.output_dir, &dist_hash)
    {
        eprintln!(
            "  {} embed build not kept for the next session: {error:#}",
            "!".yellow()
        );
    }
    cache.lxapp_builds.insert(
        cache_key,
        LxAppBuildStamp {
            inputs_hash,
            dist_hash: dist_hash.clone(),
            asset_name: plan.asset_name.clone(),
        },
    );

    Ok(PreparedResourceBundle {
        dist_dir: plan.output_dir,
        asset_name: plan.asset_name,
        dist_hash,
        version: plan.version,
    })
}

/// Native routes live outside the bundle, so the clients are written again before the last build is
/// asked whether it was made with them.
fn refresh_native_clients(bundle_dir: &Path) -> Result<()> {
    if !lxapp::native_route_sources(bundle_dir).is_empty() {
        lxapp::regenerate_native_clients(bundle_dir)?;
    }
    Ok(())
}

struct LxAppMetadata {
    app_id: String,
    version: String,
}

fn read_lxapp_metadata(path: &Path) -> Result<LxAppMetadata> {
    let content = fs::read_to_string(path)?;
    let value: serde_json::Value = serde_json::from_str(&content)?;
    let app_id = value
        .get("appId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("appId missing in {}", path.display()))?;
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("version missing in {}", path.display()))?;
    Version::parse(version).map_err(|_| {
        anyhow!(
            "version in {} must be a semantic version (major.minor.patch)",
            path.display()
        )
    })?;
    Ok(LxAppMetadata {
        app_id: app_id.to_string(),
        version: version.to_string(),
    })
}

fn validate_system_lxapp_metadata(
    system: &SystemLxapp,
    metadata: &LxAppMetadata,
    path: &Path,
) -> Result<()> {
    if metadata.app_id != system.app_id {
        return Err(anyhow!(
            "{} appId must be '{}', got '{}' in {}",
            system.key,
            system.app_id,
            metadata.app_id,
            path.display()
        ));
    }
    Ok(())
}

fn hash_resource_bundle_inputs(plan: &ResourceBundlePlan) -> Result<String> {
    hash_bundle_inputs_for(plan, &cli_build_identity())
}

fn hash_bundle_inputs_for(plan: &ResourceBundlePlan, cli: &str) -> Result<String> {
    let mut hasher = sha2::Sha256::new();
    hasher.update(b"bundle");
    // The build output depends on the CLI that bundles it, not just the sources.
    hasher.update(cli.as_bytes());
    hasher.update(path_key(&plan.bundle_dir).as_bytes());
    hasher.update(hash_tree(
        &plan.bundle_dir,
        &[
            lxapp::LXAPP_OUTPUT,
            lxapp::PLUGIN_OUTPUT,
            "node_modules",
            ".git",
            ".lingxia",
        ],
    )?);
    // Linked packages may export source files and compiler entrypoints, not dist.
    for package in lingxia_packages(&plan.bundle_dir) {
        hasher.update(path_key(&package).as_bytes());
        hasher.update(hash_tree(&package, &["node_modules", ".git", ".lingxia"])?);
    }
    // The theme may extend files outside the bundle, which no build record names.
    for file in crate::theme::files(&plan.bundle_dir.join(crate::theme::THEME_PATH)) {
        hasher.update(path_key(&file).as_bytes());
        hasher.update([0]);
        match fs::read(&file) {
            Ok(data) => {
                hasher.update((data.len() as u64).to_le_bytes());
                hasher.update(&data);
            }
            Err(_) => hasher.update(b"missing"),
        }
        hasher.update([0]);
    }

    Ok(sha256_hex(&hasher.finalize()))
}

/// Every `@lingxia/*` package node resolution can reach from `dir`, direct or
/// transitive, by real path and in a stable order.
fn lingxia_packages(dir: &Path) -> Vec<PathBuf> {
    let mut found = std::collections::BTreeSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(from) = pending.pop() {
        for ancestor in from.ancestors() {
            let Ok(entries) = fs::read_dir(ancestor.join("node_modules").join("@lingxia")) else {
                continue;
            };
            for entry in entries.flatten() {
                if let Ok(package) = entry.path().canonicalize()
                    && package.join("package.json").is_file()
                    && found.insert(package.clone())
                {
                    pending.push(package);
                }
            }
        }
    }
    found.into_iter().collect()
}

/// The CLI build that produces bundles. Dirty builds share a version string, so
/// they add the executable's size and modification time.
fn cli_build_identity() -> String {
    let version = env!("LINGXIA_BUILD_VERSION");
    if !version.contains("-dirty") {
        return version.to_string();
    }
    let stamp = std::env::current_exe()
        .and_then(std::fs::metadata)
        .map(|meta| {
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_nanos());
            format!("{}:{modified}", meta.len())
        })
        .unwrap_or_default();
    format!("{version}+{stamp}")
}

/// Preserve the exact signed bytes. Repacking a built plugin changes its digest.
/// Keep the overlay alive until every platform has synced the common bundles.
pub(super) fn stage_locked_plugins(
    root: &Path,
    bundles: &mut Vec<PreparedResourceBundle>,
) -> Result<Option<tempfile::TempDir>> {
    let mut overlay = None;
    for index in 0..bundles.len() {
        let app = &bundles[index];
        let lock = app.dist_dir.join(lingxia_update::PLUGIN_LOCK_FILE);
        if app.asset_name.starts_with("lxplugin/") || !lock.try_exists()? {
            continue;
        }
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(app.dist_dir.join("lxapp.json"))?)?;
        let floor = crate::versions::lxapp_min_runtime(&manifest)?;
        let pins: BTreeMap<String, serde_json::Value> = serde_json::from_slice(&fs::read(&lock)?)?;
        if pins.is_empty() {
            return Err(anyhow!("empty plugin lock {}", lock.display()));
        }
        let declarations = manifest["plugins"]
            .as_object()
            .context("lock without plugin declarations")?;
        for decl in declarations.values() {
            let id = decl["lxPluginId"].as_str().context("missing lxPluginId")?;
            if !pins
                .get(id)
                .is_some_and(|pin| pin["version"] == decl["version"])
            {
                return Err(anyhow!("missing or stale plugin lock for {id}"));
            }
        }
        for (id, pin) in pins {
            let version = pin["version"].as_str().context("missing locked version")?;
            crate::versions::check_package_version(version)?;
            let digest = pin["sha256"]
                .as_str()
                .context("missing locked sha256")?
                .to_ascii_lowercase();
            if id.is_empty()
                || id.contains(['/', '\\', ':'])
                || matches!(id.as_str(), "." | "..")
                || !declarations.values().any(|d| d["lxPluginId"] == id)
                || pin["channel"] != "release"
                || digest.len() != 64
                || !digest.bytes().all(|b| b.is_ascii_hexdigit())
                || !lingxia_update::PluginVersionReq::parse(
                    pin["requested"]
                        .as_str()
                        .context("missing plugin requirement")?,
                )?
                .matches(&lingxia_update::Version::parse(version)?)
            {
                return Err(anyhow!("invalid plugin lock for {id}"));
            }
            let name = plugin_asset_name(&id);
            let filename = format!("{digest}.lxplugin");
            let source = root.join(&name).join(&filename);
            let bytes = fs::read(&source).with_context(|| {
                format!("bundle the original plugin archive at {}", source.display())
            })?;
            lingxia_update::verify_archive_bytes(&bytes, &digest)?;
            crate::commands::publish::verify_plugin_archive(&bytes, &id, version, &floor)?;
            if overlay.is_none() {
                overlay = Some(tempfile::tempdir()?);
            }
            let dir = overlay.as_ref().unwrap().path().join(&name);
            let existing = bundles.iter().position(|b| b.asset_name == name);
            if !dir.exists() {
                if let Some(i) = existing {
                    copy_dir_recursive(&bundles[i].dist_dir, &dir)?;
                } else {
                    fs::create_dir_all(&dir)?;
                }
            }
            fs::write(dir.join(filename), bytes)?;
            let hash = hash_tree(&dir, &[])?;
            if let Some(i) = existing {
                bundles[i].dist_dir = dir;
                bundles[i].dist_hash = hash;
            } else {
                bundles.push(PreparedResourceBundle {
                    dist_dir: dir,
                    asset_name: name,
                    dist_hash: hash,
                    version: version.into(),
                });
            }
        }
    }
    Ok(overlay)
}

pub(super) fn bundle_hashes(bundles: &[PreparedResourceBundle]) -> BTreeMap<String, String> {
    bundles
        .iter()
        .map(|bundle| (bundle.asset_name.clone(), bundle.dist_hash.clone()))
        .collect()
}

pub(super) fn sync_resource_bundles(
    target_root: &Path,
    bundles: &[PreparedResourceBundle],
    prev_hashes: Option<&BTreeMap<String, String>>,
) -> Result<bool> {
    let desired_hashes = bundle_hashes(bundles);
    let mut changed = false;

    if let Some(prev_hashes) = prev_hashes {
        for prev_name in prev_hashes.keys() {
            if !desired_hashes.contains_key(prev_name) {
                let stale_dir = target_root.join(prev_name);
                if stale_dir.exists() {
                    fs::remove_dir_all(&stale_dir)
                        .with_context(|| format!("Failed to remove {}", stale_dir.display()))?;
                    changed = true;
                }
                // `lxplugin/` goes with its last plugin; `remove_dir` keeps a non-empty one.
                if let Some(parent) = stale_dir.parent()
                    && parent != target_root
                {
                    let _ = fs::remove_dir(parent);
                }
            }
        }
    }

    for bundle in bundles {
        let target_dir = target_root.join(&bundle.asset_name);
        let prev_hash = prev_hashes.and_then(|hashes| hashes.get(&bundle.asset_name));
        if prev_hash == Some(&bundle.dist_hash) && target_dir.exists() {
            continue;
        }
        if target_dir.exists() {
            fs::remove_dir_all(&target_dir)
                .with_context(|| format!("Failed to remove {}", target_dir.display()))?;
        }
        copy_dir_recursive(&bundle.dist_dir, &target_dir)?;
        println!(
            "  {} bundle {} → {}",
            "✓".green(),
            bundle.asset_name,
            target_dir.display()
        );
        changed = true;
    }

    Ok(changed)
}

pub(super) fn copy_dir_recursive(src: &Path, dest: &Path) -> Result<()> {
    if !dest.exists() {
        fs::create_dir_all(dest)?;
    }

    let mut entries: Vec<_> = fs::read_dir(src)?.collect::<std::result::Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        if is_apple_junk_entry(&entry.file_name()) {
            continue;
        }
        let path = entry.path();
        let target = dest.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

fn is_apple_junk_entry(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    name == ".DS_Store" || name == "__MACOSX" || name.starts_with("._")
}

#[cfg(test)]
mod tests {
    #[test]
    fn locked_plugins_ship_original_bytes_or_fail_before_sync() {
        use super::*;
        use serde_json::json;
        let tmp = tempfile::tempdir().unwrap();
        let floor = crate::versions::min_runtime_floor();
        let app = tmp.path().join("shop");
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("lxapp.json"),
            json!({"minRuntime":floor,"plugins":{"p":{"lxPluginId":"pay","version":"1.0.0"}}})
                .to_string(),
        )
        .unwrap();
        let mut bundles = vec![PreparedResourceBundle {
            dist_dir: app.clone(),
            asset_name: "shop".into(),
            dist_hash: String::new(),
            version: "1.0.0".into(),
        }];
        let mut tar = tar::Builder::new(zstd::stream::write::Encoder::new(Vec::new(), 0).unwrap());
        let manifest = json!({"lxPluginId":"pay","version":"1.0.0","minRuntime":floor}).to_string();
        let mut header = tar::Header::new_gnu();
        header.set_size(manifest.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, "lxplugin.json", manifest.as_bytes())
            .unwrap();
        let bytes = tar.into_inner().unwrap().finish().unwrap();
        let sha = lingxia_update::archive_sha256_hex(&bytes);
        fs::write(app.join(lingxia_update::PLUGIN_LOCK_FILE),json!({"pay":{"requested":"^1.0.0","version":"1.0.0","channel":"release","sha256":sha}}).to_string()).unwrap();
        let path = tmp.path().join(format!("lxplugin/pay/{sha}.lxplugin"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"wrong").unwrap();
        assert!(stage_locked_plugins(tmp.path(), &mut bundles).is_err());
        fs::write(&path, &bytes).unwrap();
        let _overlay = stage_locked_plugins(tmp.path(), &mut bundles).unwrap();
        let dest = tmp.path().join("assets");
        sync_resource_bundles(&dest, &bundles, None).unwrap();
        assert_eq!(
            fs::read(dest.join(format!("lxplugin/pay/{sha}.lxplugin"))).unwrap(),
            bytes
        );
        assert!(
            crate::commands::publish::verify_plugin_archive(&bytes, "other", "1.0.0", &floor)
                .is_err()
        );
    }

    #[test]
    fn the_home_main_must_name_a_page_in_the_built_bundle() {
        use crate::platform::detector::PlatformType;
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("lxapp.json"),
            r#"{"pages":[{"name":"list"},{"name":"chat"}]}"#,
        )
        .unwrap();
        let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "home");
        config.surfaces = Some(
            serde_json::from_value(serde_json::json!([
                {"lxapp":"home", "role":"main", "page":"inbox", "platforms":["android"]}
            ]))
            .unwrap(),
        );
        let check = |platform| validate_home_page(&config, &[platform], dir.path());
        check(PlatformType::Ios).unwrap();
        let error = check(PlatformType::Android).unwrap_err().to_string();
        assert!(
            error.contains("inbox") && error.contains("list, chat"),
            "{error}"
        );
        config.surfaces.as_mut().unwrap()[0].page = Some("chat".into());
        validate_home_page(&config, &[PlatformType::Android], dir.path()).unwrap();
    }

    #[test]
    fn only_a_dev_session_build_leaves_the_bundle_dist() {
        let bundle = Path::new("/p/lxapp");
        let debug = |id: &str| PathBuf::from(format!("/p/.lingxia/dev/sessions/aaaaaa/build/{id}"));
        let release =
            |id: &str| PathBuf::from(format!("/p/.lingxia/dev/sessions/bbbbbb/build/{id}"));
        let (a, into_a) = embed_output_dir(bundle, "demo", true, true, Some(&debug));
        let (b, into_b) = embed_output_dir(bundle, "demo", true, true, Some(&release));
        assert!(into_a && into_b);
        assert_ne!(
            a, b,
            "two sessions of one project never write the same embed build"
        );
        assert_ne!(a, bundle.join("dist"));
        // An explicit build, packaging and a prebuilt bundle keep `<bundle>/dist`.
        for (dev, build, output) in [
            (false, true, None),
            (true, true, None),
            (true, false, Some(&debug as &dyn Fn(&str) -> PathBuf)),
        ] {
            assert_eq!(
                embed_output_dir(bundle, "demo", dev, build, output),
                (bundle.join("dist"), false)
            );
        }
    }

    use super::*;

    #[cfg(unix)]
    #[test]
    fn linked_lingxia_packages_are_found_transitively_by_real_path() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let package = |name: &str| {
            let dir = root.join("packages").join(name);
            fs::create_dir_all(dir.join("dist")).unwrap();
            fs::write(dir.join("package.json"), "{}").unwrap();
            dir
        };
        let webview = package("webview");
        let bridge = package("bridge");
        // Workspace hoisting: webview's dependency resolves from packages/node_modules.
        let hoisted = root.join("packages/node_modules/@lingxia");
        fs::create_dir_all(&hoisted).unwrap();
        std::os::unix::fs::symlink(&bridge, hoisted.join("bridge")).unwrap();
        let app = root.join("app");
        fs::create_dir_all(app.join("node_modules/@lingxia")).unwrap();
        std::os::unix::fs::symlink(&webview, app.join("node_modules/@lingxia/webview")).unwrap();

        assert_eq!(lingxia_packages(&app), vec![bridge, webview]);
    }

    #[test]
    fn system_lxapp_manifests_require_their_reserved_app_id() {
        let temp = tempfile::tempdir().unwrap();
        let manifest = temp.path().join("lxapp.json");
        fs::write(&manifest, r#"{"appId":"example.fake","version":"1.2.3"}"#).unwrap();

        let metadata = read_lxapp_metadata(&manifest).unwrap();
        for system in [
            &super::super::system_lxapps::BROWSER_WEBUI,
            &super::super::system_lxapps::TERMINAL_SETTINGS,
        ] {
            let error = validate_system_lxapp_metadata(system, &metadata, &manifest)
                .unwrap_err()
                .to_string();
            assert!(
                error.contains(system.app_id) && error.contains(system.key),
                "{error}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn source_cache_hit_still_prepares_and_failure_stops_cached_build() {
        let temp = tempfile::tempdir().unwrap();
        let marker = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("dist")).unwrap();
        fs::write(root.join("dist/asset.txt"), "cached").unwrap();
        // Keep the marker outside the input tree so this really is a cache hit.
        let install = |body: &str| crate::build_prepare::test_support::declare(root, body);
        install(&format!("printf x >> '{}/count'", marker.path().display()));
        let plan = || ResourceBundlePlan {
            embed_cache: None,
            bundle_dir: root.to_path_buf(),
            asset_name: "app".into(),
            output_dir: root.join("dist"),
            version: "1.0.0".into(),
            dev: false,
            build: true,
        };
        let mut cache = HostAssetsCache::default();
        let key = format!("{}|debug|test|dev=false", path_key(root));
        cache.lxapp_builds.insert(
            key.clone(),
            LxAppBuildStamp {
                inputs_hash: hash_resource_bundle_inputs(&plan()).unwrap(),
                dist_hash: hash_tree(&root.join("dist"), &[]).unwrap(),
                asset_name: "app".into(),
            },
        );
        // No manifest/tooling exists, so an attempted lower build would fail.
        for _ in 0..2 {
            prepare_lxapp_plan(plan(), BuildProfile::Debug, None, "test", &mut cache).unwrap();
        }
        {
            let _multi_platform_build = crate::build_prepare::Scope::enter();
            for _ in 0..2 {
                prepare_lxapp_plan(plan(), BuildProfile::Debug, None, "test", &mut cache).unwrap();
            }
        }
        assert_eq!(fs::read(marker.path().join("count")).unwrap(), b"xxx");
        install("exit 7");
        cache.lxapp_builds.get_mut(&key).unwrap().inputs_hash =
            hash_resource_bundle_inputs(&plan()).unwrap();
        let error = prepare_lxapp_plan(plan(), BuildProfile::Debug, None, "test", &mut cache)
            .err()
            .unwrap();
        assert!(error.to_string().contains("build stopped"));
    }

    #[test]
    fn a_host_without_the_gpu_renderer_names_the_pages_that_need_it() {
        let used = lxapp::GpuUse {
            webgpu: Some("pages/a.tsx:3".into()),
            video: Some("pages/b.tsx:7".into()),
            video_stream: None,
        };
        let warning = missing_gpu("windows", "demo", &used).unwrap();
        assert!(
            warning
                .contains("lxapp 'demo' uses WebGPU (pages/a.tsx:3) and <video> (pages/b.tsx:7)")
        );
        assert!(warning.contains("windows.gpu"));
        let android = missing_gpu("android", "demo", &used).unwrap();
        assert!(!android.contains("video"), "it plays files: {android}");
        assert_eq!(
            missing_gpu("macos", "demo", &lxapp::GpuUse::default()),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn preparation_changes_inputs_before_cache_lookup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("dist")).unwrap();
        fs::write(root.join("dist/asset.txt"), "old build").unwrap();
        fs::write(root.join("source.ts"), "old input").unwrap();
        crate::build_prepare::test_support::declare(root, "printf 'new input' > source.ts");
        let plan = ResourceBundlePlan {
            embed_cache: None,
            bundle_dir: root.to_path_buf(),
            asset_name: "app".into(),
            output_dir: root.join("dist"),
            version: "1.0.0".into(),
            dev: false,
            build: true,
        };
        let mut cache = HostAssetsCache::default();
        cache.lxapp_builds.insert(
            format!("{}|debug|test|dev=false", path_key(root)),
            LxAppBuildStamp {
                inputs_hash: hash_resource_bundle_inputs(&plan).unwrap(),
                dist_hash: hash_tree(&root.join("dist"), &[]).unwrap(),
                asset_name: "app".into(),
            },
        );
        // The missing manifest makes reaching the lower builder observable,
        // without pulling a JS toolchain into this cache-ordering test.
        let error = prepare_lxapp_plan(plan, BuildProfile::Debug, None, "test", &mut cache)
            .err()
            .unwrap();
        assert!(error.to_string().contains("No lxapp.json"), "{error:#}");
        assert_eq!(
            fs::read_to_string(root.join("source.ts")).unwrap(),
            "new input"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_dev_plan_never_prepares() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("dist")).unwrap();
        fs::write(root.join("dist/asset.txt"), "dev build").unwrap();
        crate::build_prepare::test_support::declare(root, "exit 7");
        let plan = ResourceBundlePlan {
            embed_cache: None,
            bundle_dir: root.to_path_buf(),
            asset_name: "app".into(),
            output_dir: root.join("dist"),
            version: "1.0.0".into(),
            dev: true,
            build: true,
        };
        let mut cache = HostAssetsCache::default();
        cache.lxapp_builds.insert(
            format!("{}|debug|test|dev=true", path_key(root)),
            LxAppBuildStamp {
                inputs_hash: hash_resource_bundle_inputs(&plan).unwrap(),
                dist_hash: hash_tree(&root.join("dist"), &[]).unwrap(),
                asset_name: "app".into(),
            },
        );
        // The session prepared at start; a failing prepare here would surface.
        prepare_lxapp_plan(plan, BuildProfile::Debug, None, "test", &mut cache).unwrap();
    }

    #[test]
    fn source_exported_package_changes_invalidate_cached_bundle() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let package = root.join("node_modules/@lingxia/view");
        fs::create_dir_all(package.join("src")).unwrap();
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::write(
            package.join("package.json"),
            r#"{"exports":"./src/runtime.js"}"#,
        )
        .unwrap();
        fs::write(package.join("src/runtime.js"), "export const value=1").unwrap();
        fs::write(package.join("compiler.mjs"), "export const target=1").unwrap();
        fs::write(root.join("dist/asset.txt"), "old bundle").unwrap();
        let plan = ResourceBundlePlan {
            embed_cache: None,
            bundle_dir: root.to_path_buf(),
            asset_name: "app".into(),
            output_dir: root.join("dist"),
            version: "1.0.0".into(),
            dev: true,
            build: true,
        };
        let initial = hash_resource_bundle_inputs(&plan).unwrap();
        let mut cache = HostAssetsCache::default();
        cache.lxapp_builds.insert(
            format!("{}|debug|test|framework=auto|dev=true", path_key(root)),
            LxAppBuildStamp {
                inputs_hash: initial.clone(),
                dist_hash: hash_tree(&root.join("dist"), &[]).unwrap(),
                asset_name: "app".into(),
            },
        );
        for ignored in ["node_modules/other", ".git", ".lingxia/cache"] {
            fs::create_dir_all(package.join(ignored)).unwrap();
            fs::write(package.join(ignored).join("state"), "transient").unwrap();
        }
        assert_eq!(initial, hash_resource_bundle_inputs(&plan).unwrap());
        fs::write(package.join("compiler.mjs"), "export const target=2").unwrap();
        assert_ne!(initial, hash_resource_bundle_inputs(&plan).unwrap());
        fs::write(package.join("compiler.mjs"), "export const target=1").unwrap();
        assert_eq!(initial, hash_resource_bundle_inputs(&plan).unwrap());
        fs::write(package.join("src/runtime.js"), "export const value=2").unwrap();
        assert_ne!(initial, hash_resource_bundle_inputs(&plan).unwrap());
        // A rebuild reaches the missing source manifest instead of reusing dist.
        let error = prepare_lxapp_plan(plan, BuildProfile::Debug, None, "test", &mut cache)
            .err()
            .unwrap();
        assert!(error.to_string().contains("No lxapp.json"), "{error:#}");
    }

    #[test]
    fn state_cache_and_output_are_not_hashed() {
        let temp = tempfile::tempdir().unwrap();
        let plan = ResourceBundlePlan {
            embed_cache: None,
            bundle_dir: temp.path().to_path_buf(),
            asset_name: "app".into(),
            output_dir: temp.path().join("dist"),
            version: "1.0.0".into(),
            dev: false,
            build: true,
        };
        let initial = hash_resource_bundle_inputs(&plan).unwrap();
        fs::create_dir_all(temp.path().join(".lingxia/cache")).unwrap();
        fs::write(temp.path().join(".lingxia/cache/file"), "cache").unwrap();
        fs::create_dir(temp.path().join("dist-plugin")).unwrap();
        fs::write(temp.path().join("dist-plugin/logic.js"), "built").unwrap();
        assert_eq!(initial, hash_resource_bundle_inputs(&plan).unwrap());
    }

    /// A host session's plan for `bundle`: no lxapp.json, so a build attempt fails visibly.
    fn session_plan(project: &Path, session: &str, profile: BuildProfile) -> ResourceBundlePlan {
        ResourceBundlePlan {
            embed_cache: Some(EmbedCache::new(project, profile, "app")),
            bundle_dir: project.join("app"),
            asset_name: "app".into(),
            output_dir: project.join(format!(".lingxia/dev/sessions/{session}/build/app")),
            version: "1.0.0".into(),
            dev: true,
            build: true,
        }
    }

    fn embed_project() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("app")).unwrap();
        fs::write(temp.path().join("app/index.ts"), "export {}").unwrap();
        temp
    }

    /// Record `content` as the last embed build of `plan`'s current inputs, with `records`, each
    /// a kind and its text, beside it.
    fn record_build_with(plan: &ResourceBundlePlan, content: &str, records: &[(&str, &str)]) {
        let built = plan.bundle_dir.with_file_name(format!("built-{content}"));
        fs::create_dir_all(&built).unwrap();
        fs::write(built.join("logic.js"), content).unwrap();
        for (kind, text) in records {
            fs::write(crate::lxapp::session_record(&built, kind), text).unwrap();
        }
        let dist = hash_tree(&built, &[]).unwrap();
        plan.embed_cache
            .as_ref()
            .unwrap()
            .store(
                &plan.bundle_dir,
                &hash_resource_bundle_inputs(plan).unwrap(),
                &built,
                &dist,
            )
            .unwrap();
    }

    fn record_build(plan: &ResourceBundlePlan, content: &str) {
        record_build_with(plan, content, &[]);
    }

    fn prepare(plan: ResourceBundlePlan) -> Result<PreparedResourceBundle> {
        prepare_lxapp_plan(
            plan,
            BuildProfile::Debug,
            None,
            "resource-lxapp",
            &mut HostAssetsCache::default(),
        )
    }

    #[test]
    fn unchanged_embed_inputs_seed_a_session_without_building() {
        let temp = embed_project();
        record_build(
            &session_plan(temp.path(), "aaaaaa", BuildProfile::Debug),
            "v1",
        );
        for session in ["aaaaaa", "bbbbbb"] {
            let prepared =
                prepare(session_plan(temp.path(), session, BuildProfile::Debug)).unwrap();
            assert_eq!(
                fs::read_to_string(prepared.dist_dir.join("logic.js")).unwrap(),
                "v1"
            );
        }
    }

    /// Seeds `session` from `project`'s entry the way a start does; false means it would build.
    fn seeds(project: &Path, session: &str) -> bool {
        let plan = session_plan(project, session, BuildProfile::Debug);
        refresh_native_clients(&plan.bundle_dir).unwrap();
        plan.embed_cache
            .as_ref()
            .unwrap()
            .seed(
                &plan.bundle_dir,
                &hash_resource_bundle_inputs(&plan).unwrap(),
                &plan.output_dir,
            )
            .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_gpu_build_outlives_the_session_that_made_it() {
        let temp = tempfile::tempdir().unwrap();
        let app = temp.path().join("app");
        crate::lxapp::view::compiler::testing::gpu_lxapp(&app);
        let first = session_plan(temp.path(), "aaaaaa", BuildProfile::Debug);
        fs::create_dir_all(&first.output_dir).unwrap();
        crate::lxapp::view::compiler::ViewCompiler::new(&app)
            .unwrap()
            .build_pages(
                &app,
                &["pages/a/index.tsx".to_owned()],
                &first.output_dir,
                &serde_json::json!({}),
                &serde_json::json!({
                    "dev": true,
                    "messages": null,
                    "inputsRecord": crate::lxapp::session_inputs_record(&first.output_dir),
                    "looks": null,
                    "languages": [],
                }),
            )
            .unwrap();
        let store = |plan: &ResourceBundlePlan| {
            plan.embed_cache.as_ref().unwrap().store(
                &plan.bundle_dir,
                &hash_resource_bundle_inputs(plan).unwrap(),
                &plan.output_dir,
                &hash_tree(&plan.output_dir, &[]).unwrap(),
            )
        };
        store(&first).unwrap();
        fs::remove_dir_all(temp.path().join(".lingxia/dev/sessions/aaaaaa")).unwrap();

        assert!(seeds(temp.path(), "bbbbbb"));
        assert!(
            session_plan(temp.path(), "bbbbbb", BuildProfile::Debug)
                .output_dir
                .join("pages/a/index.js")
                .is_file()
        );
    }

    /// The project of an lxapp that the host at `apps/host` names as `../../packages/app`. Its one
    /// GPU page shows `components/label.tsx`, imported as `import`.
    #[cfg(unix)]
    fn lxapp_beside_its_host(base: &Path, import: &str) -> lxapp::Project {
        // Under a symlink (macOS's temporary folder) names counted from the wrong level can still fit.
        let base = &dunce::canonicalize(base).unwrap();
        let app = base.join("packages/app");
        crate::lxapp::view::compiler::testing::gpu_lxapp(&app);
        fs::create_dir_all(app.join("components")).unwrap();
        fs::write(
            app.join("pages/a/index.tsx"),
            format!(
                "import {{ Label }} from '{import}';\nexport function render() {{ return <view><Label /></view>; }}\n"
            ),
        )
        .unwrap();
        write_label(&app, "First");
        let host = base.join("apps/host");
        fs::create_dir_all(&host).unwrap();
        let bundle = serde_json::from_value(serde_json::json!({
            "type": "lxapp", "appId": "gpu-test", "path": "../../packages/app",
        }))
        .unwrap();
        let source = resolve_resource_bundle_source(&host, &bundle).unwrap();
        lxapp::Project::discover(&source.bundle_dir).unwrap()
    }

    #[cfg(unix)]
    fn write_label(app: &Path, text: &str) {
        fs::write(
            app.join("components/label.tsx"),
            format!("export function Label() {{ return <text>{text}</text>; }}\n"),
        )
        .unwrap();
    }

    /// The page as a release build writes it.
    #[cfg(unix)]
    fn release_page(project: &lxapp::Project) -> String {
        let options = lxapp::BuildOptions::cli(true, false, Some("plain")).unwrap();
        crate::lxapp::view::build(project, &options, None).unwrap();
        fs::read_to_string(project.output_dir.join("pages/a/index.js")).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_release_build_knows_the_files_of_an_lxapp_outside_its_host() {
        let temp = tempfile::tempdir().unwrap();
        let project = lxapp_beside_its_host(temp.path(), "../../components/label");
        let app = temp.path().join("packages/app");
        assert!(release_page(&project).contains("First"));

        let kept = fs::read(app.join(".lingxia/view/build/compile-cache.json")).unwrap();
        let kept: serde_json::Value = serde_json::from_slice(&kept).unwrap();
        let page = &kept["builds"]["release"]["pages"]["pages/a/index.tsx"]["recordedInputs"];
        let page: Vec<String> = serde_json::from_value(page.clone()).unwrap();
        assert!(
            page.contains(&"components/label.tsx".to_owned()),
            "{page:?}"
        );
        // `theme.json` is asked for whether or not the lxapp has one.
        let lost: Vec<_> = page
            .iter()
            .filter(|file| *file != "theme.json" && !app.join(file).is_file())
            .collect();
        assert!(lost.is_empty(), "{lost:?}");

        write_label(&app, "Second");
        assert!(release_page(&project).contains("Second"));
    }

    /// A module without a component is tracked by its bundled name alone.
    #[cfg(unix)]
    #[test]
    fn a_release_build_ships_an_edited_module_of_an_lxapp_outside_its_host() {
        let temp = tempfile::tempdir().unwrap();
        let project = lxapp_beside_its_host(temp.path(), "../../components/label");
        let components = temp.path().join("packages/app/components");
        let write_word = |word: &str| {
            fs::write(
                components.join("words.ts"),
                format!("export const word = '{word}';\n"),
            )
            .unwrap();
        };
        write_word("First");
        fs::write(
            components.join("label.tsx"),
            "import { word } from './words';\nexport function Label() { return <text>{word}</text>; }\n",
        )
        .unwrap();
        assert!(release_page(&project).contains("First"));

        write_word("Second");
        assert!(release_page(&project).contains("Second"));
    }

    #[cfg(unix)]
    #[test]
    fn an_lxapp_outside_its_host_keeps_its_path_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let project = lxapp_beside_its_host(temp.path(), "@parts/label");
        let mut config: serde_json::Value = serde_json::from_str(lxapp::ROOT_TSCONFIG).unwrap();
        config["compilerOptions"] =
            serde_json::json!({ "paths": { "@parts/*": ["./components/*"] } });
        fs::write(project.root.join("tsconfig.json"), config.to_string()).unwrap();
        crate::lxapp::generate_types(&project).unwrap();
        assert!(release_page(&project).contains("First"));
    }

    #[test]
    fn a_renamed_native_route_builds_and_another_rust_edit_does_not() {
        let temp = embed_project();
        let write = |path: &str, text: &str| {
            let path = temp.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let route = |name: &str| {
            format!(
                "#[lingxia::native(\"demo.{name}\")]\npub fn {name}() -> lingxia::Result<()> {{ todo!() }}\n"
            )
        };
        write(
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write("src/lib.rs", &route("ping"));
        write("app/lxapp.json", r#"{"appId":"app","version":"1.0.0"}"#);
        write("app/pages/home/index.html", "<h1>Hello</h1>");
        refresh_native_clients(&temp.path().join("app")).unwrap();
        record_build(
            &session_plan(temp.path(), "aaaaaa", BuildProfile::Debug),
            "v1",
        );

        write(
            "src/lib.rs",
            &format!("{}\nfn helper() {{}}\n", route("ping")),
        );
        assert!(seeds(temp.path(), "bbbbbb"));
        write("src/lib.rs", &route("pong"));
        assert!(!seeds(temp.path(), "cccccc"));
    }

    #[test]
    fn a_changed_embed_input_builds() {
        let temp = embed_project();
        let plan = || session_plan(temp.path(), "aaaaaa", BuildProfile::Debug);
        let outside = |name: &str| temp.path().join(name);
        for name in ["gpu.tsx", "webview.tsx", "logic.ts"] {
            fs::write(outside(name), "v1").unwrap();
        }
        let webview = serde_json::json!({ "pages/web/index.tsx": [outside("webview.tsx")] });
        let logic = serde_json::json!([outside("logic.ts")]);
        record_build_with(
            &plan(),
            "v1",
            &[
                ("gpu", r#"{"pages/home/index.tsx":["../gpu.tsx"]}"#),
                ("webview", &webview.to_string()),
                ("logic", &logic.to_string()),
            ],
        );
        prepare(plan()).unwrap();

        // Files outside the bundle that a GPU page, a WebView page or Logic alone compiled from.
        for name in ["gpu.tsx", "webview.tsx", "logic.ts"] {
            fs::write(outside(name), "v2").unwrap();
            let error = prepare(plan()).err().expect(name);
            assert!(error.to_string().contains("No lxapp.json"), "{error:#}");
            fs::write(outside(name), "v1").unwrap();
            prepare(plan()).unwrap();
        }

        for name in ["app/index.ts", "app/theme.json"] {
            let before = fs::read(outside(name)).ok();
            fs::write(outside(name), "{}").unwrap();
            let error = prepare(plan()).err().expect(name);
            assert!(error.to_string().contains("No lxapp.json"), "{error:#}");
            match before {
                Some(text) => fs::write(outside(name), text).unwrap(),
                None => fs::remove_file(outside(name)).unwrap(),
            }
            prepare(plan()).unwrap();
        }
        assert_ne!(
            hash_bundle_inputs_for(&plan(), "one CLI").unwrap(),
            hash_bundle_inputs_for(&plan(), "the next CLI").unwrap()
        );
    }

    #[test]
    fn a_theme_file_outside_the_bundle_is_an_input_through_the_whole_chain() {
        let temp = embed_project();
        let shared = temp.path().join("shared");
        fs::create_dir_all(&shared).unwrap();
        fs::write(
            temp.path().join("app/theme.json"),
            r#"{ "extends": "../shared/brand.json" }"#,
        )
        .unwrap();
        fs::write(shared.join("brand.json"), r#"{ "extends": "./base.json" }"#).unwrap();
        let base = shared.join("base.json");
        let plan = || session_plan(temp.path(), "aaaaaa", BuildProfile::Debug);
        let hash = || hash_resource_bundle_inputs(&plan()).unwrap();

        let missing = hash();
        fs::write(&base, "").unwrap();
        assert_ne!(hash(), missing, "an empty file is not a missing one");
        fs::write(&base, r##"{ "accent": "#0f766e" }"##).unwrap();
        let teal = hash();
        fs::write(shared.join("other.json"), "{}").unwrap();
        assert_eq!(hash(), teal, "nothing extends it");

        // The kept build of a dev session goes by the same inputs.
        record_build(&plan(), "teal");
        prepare(plan()).unwrap();
        fs::write(&base, r##"{ "accent": "#1d4ed8" }"##).unwrap();
        assert_ne!(hash(), teal);
        let error = prepare(plan()).err().unwrap();
        assert!(error.to_string().contains("No lxapp.json"), "{error:#}");
    }

    /// A session seeded from the cache hot-swaps on its first save, and rebuilds for a file that
    /// Logic holds too: the records of the build it copied land beside its output, where the
    /// watcher plans from.
    #[test]
    fn a_seeded_session_plans_its_first_save_from_the_restored_records() {
        let temp = embed_project();
        let app = temp.path().join("app");
        let page = app.join("pages/home/index.tsx");
        let shared = app.join("logic/messages.ts");
        for file in [&page, &shared] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "export {}").unwrap();
        }
        let gpu = r#"{"pages/home/index.tsx":["pages/home/index.tsx","logic/messages.ts"]}"#;
        let logic = serde_json::to_string(&[&shared]).unwrap();
        record_build_with(
            &session_plan(temp.path(), "aaaaaa", BuildProfile::Debug),
            "v1",
            &[("gpu", gpu), ("logic", &logic)],
        );
        let seeded = prepare(session_plan(temp.path(), "bbbbbb", BuildProfile::Debug)).unwrap();
        let restored = crate::lxapp::session_inputs_record(&seeded.dist_dir);
        assert_eq!(fs::read_to_string(&restored).unwrap(), gpu);
        let first_save = |file| {
            crate::commands::dev::gpu_swap::plan(
                &app,
                &restored,
                &std::collections::BTreeSet::from([file]),
            )
        };
        assert_eq!(
            first_save(page),
            Some(vec!["pages/home/index.tsx".to_owned()])
        );
        assert_eq!(first_save(shared), None);
    }

    #[test]
    fn debug_and_release_keep_separate_embed_builds() {
        let temp = embed_project();
        record_build(
            &session_plan(temp.path(), "aaaaaa", BuildProfile::Debug),
            "debug",
        );
        let error = prepare(session_plan(temp.path(), "bbbbbb", BuildProfile::Release))
            .err()
            .unwrap();
        assert!(error.to_string().contains("No lxapp.json"), "{error:#}");

        record_build(
            &session_plan(temp.path(), "bbbbbb", BuildProfile::Release),
            "release",
        );
        for (session, profile, content) in [
            ("cccccc", BuildProfile::Debug, "debug"),
            ("dddddd", BuildProfile::Release, "release"),
        ] {
            let prepared = prepare(session_plan(temp.path(), session, profile)).unwrap();
            assert_eq!(
                fs::read_to_string(prepared.dist_dir.join("logic.js")).unwrap(),
                content
            );
        }
    }

    #[test]
    fn sessions_starting_at_once_never_read_a_half_written_embed_build() {
        let temp = embed_project();
        let plan = session_plan(temp.path(), "writer", BuildProfile::Debug);
        let cache = plan.embed_cache.clone().unwrap();
        let tree = hash_resource_bundle_inputs(&plan).unwrap();
        let bundle = plan.bundle_dir.clone();
        // Many files, so a copy that overlaps a replacement would be torn or vanish midway.
        let build = |name: &str| {
            let dir = temp.path().join(name);
            for index in 0..64 {
                fs::create_dir_all(dir.join(format!("pages/{index}"))).unwrap();
                fs::write(dir.join(format!("pages/{index}/page.js")), name.repeat(512)).unwrap();
            }
            let dist = hash_tree(&dir, &[]).unwrap();
            (dir, dist)
        };
        let builds = [build("one"), build("two")];
        cache
            .store(&bundle, &tree, &builds[0].0, &builds[0].1)
            .unwrap();

        let start = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            for writer in 0..2 {
                let (cache, bundle, tree, builds, start) =
                    (&cache, &bundle, &tree, &builds, &start);
                scope.spawn(move || {
                    start.wait();
                    for round in 0..20 {
                        let (dir, dist) = &builds[(writer + round) % 2];
                        cache.store(bundle, tree, dir, dist).unwrap();
                    }
                });
            }
            for reader in 0..2 {
                let (cache, bundle, tree, start, root) =
                    (&cache, &bundle, &tree, &start, temp.path());
                scope.spawn(move || {
                    start.wait();
                    for round in 0..20 {
                        let output = root.join(format!("seeded-{reader}-{round}"));
                        assert!(
                            cache.seed(bundle, tree, &output).unwrap(),
                            "seed {reader}/{round}"
                        );
                    }
                });
            }
        });
        let leftovers: Vec<_> = fs::read_dir(temp.path().join(".lingxia/dev/embed/debug/app"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn a_source_bundle_needs_lxapp_json_but_not_a_build_config() {
        let temp = tempfile::tempdir().unwrap();
        let bundle_dir = temp.path().join("gallery");
        fs::create_dir_all(&bundle_dir).unwrap();
        let prepare = |bundle_dir: &Path| {
            prepare_lxapp_bundle_dir(
                temp.path(),
                bundle_dir.to_path_buf(),
                "gallery-app",
                "resources.bundles[gallery-app]",
                "resource-lxapp",
                BuildProfile::Debug,
                None,
                false,
                true,
                None,
                &mut HostAssetsCache::default(),
            )
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default()
        };
        let missing = prepare(&bundle_dir);
        assert!(
            missing.contains("is not an lxapp: no lxapp.json"),
            "{missing}"
        );
        // No lxapp.config.ts: the step reads lxapp.json (here its appId mismatches) and goes on.
        fs::write(
            bundle_dir.join("lxapp.json"),
            r#"{"appId":"other-app","version":"1.0.0","pages":[]}"#,
        )
        .unwrap();
        let mismatch = prepare(&bundle_dir);
        assert!(mismatch.contains("does not match"), "{mismatch}");
    }

    #[test]
    fn a_plugin_is_read_where_its_build_writes_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = &dunce::canonicalize(temp.path()).unwrap();
        fs::create_dir_all(root.join("pages/home")).unwrap();
        fs::write(root.join("pages/home/index.html"), "<!doctype html>").unwrap();
        fs::write(
            root.join("lxplugin.json"),
            r#"{"lxPluginId":"com.example.account","version":"1.0.0"}"#,
        )
        .unwrap();
        let written = lxapp::Project::discover(root).unwrap().output_dir;
        let read = |build| plugin_output_dir(root, "lxplugin/x", false, build, None);
        assert_eq!(read(true), (written.clone(), false));
        assert_eq!(read(false), (written, false), "a package");
    }

    #[test]
    fn a_plugin_bundle_lands_under_lxplugin_and_checks_its_manifest() {
        let temp = tempfile::tempdir().unwrap();
        let plugin_dir = temp.path().join("account");
        fs::create_dir_all(&plugin_dir).unwrap();
        let bundle: ResourceBundleConfig = serde_yaml_ng::from_str(
            "type: lxplugin\nlxPluginId: com.example.account\npath: account\n",
        )
        .unwrap();
        let prepare = || {
            prepare_plugin_bundle(
                temp.path(),
                &bundle,
                "com.example.account",
                BuildProfile::Debug,
                None,
                false,
                None,
                &mut HostAssetsCache::default(),
            )
            .err()
            .map(|error| format!("{error:#}"))
            .unwrap_or_default()
        };
        assert!(prepare().contains("is not an lxplugin"));
        fs::write(
            plugin_dir.join("lxplugin.json"),
            r#"{"lxPluginId":"com.example.other","version":"1.0.0"}"#,
        )
        .unwrap();
        assert!(prepare().contains("does not match"));
        fs::write(plugin_dir.join("lxapp.json"), "{}").unwrap();
        let both = prepare();
        assert!(both.contains("both lxapp.json and lxplugin.json"), "{both}");
        assert_eq!(
            plugin_asset_name("com.example.account"),
            "lxplugin/com.example.account"
        );
    }

    #[test]
    fn a_plugin_manifest_min_runtime_must_be_buildable() {
        let temp = tempfile::tempdir().unwrap();
        let manifest = temp.path().join("lxplugin.json");
        let read = |json: &str| {
            fs::write(&manifest, json).unwrap();
            read_lxplugin_version(
                &manifest,
                "com.example.account",
                "resources.bundles[x]",
                true,
            )
        };
        assert_eq!(
            read(r#"{"lxPluginId":"com.example.account","version":"1.2.0"}"#).unwrap(),
            "1.2.0"
        );
        assert!(
            read_lxplugin_version(
                &manifest,
                "com.example.account",
                "resources.bundles[x]",
                false
            )
            .is_err()
        );
        let floor = crate::versions::min_runtime_floor();
        let at_floor = format!(
            r#"{{"lxPluginId":"com.example.account","version":"1.2.0","minRuntime":"{floor}"}}"#
        );
        assert_eq!(read(&at_floor).unwrap(), "1.2.0");
        assert!(
            read(
                r#"{"lxPluginId":"com.example.account","version":"1.2.0","minRuntime":"999.0.0"}"#
            )
            .is_err()
        );
        assert!(read(r#"{"lxPluginId":"com.example.account","version":"1.2"}"#).is_err());
    }

    #[test]
    fn prebuilt_package_bundle_does_not_require_lxapp_build_config() {
        let temp = tempfile::tempdir().unwrap();
        let bundle_dir = temp.path().join("pkg");
        fs::create_dir_all(bundle_dir.join("dist")).unwrap();
        fs::write(
            bundle_dir.join("lxapp.json"),
            r#"{"appId":"pkg-app","version":"1.2.3","logic":false,"pages":[]}"#,
        )
        .unwrap();
        fs::write(bundle_dir.join("dist").join("asset.txt"), "ok").unwrap();

        // A prebuilt bundle never prepares, even when it declares a script.
        crate::build_prepare::test_support::declare(&bundle_dir, "exit 7");
        let mut cache = HostAssetsCache::default();
        let prepared = prepare_lxapp_bundle_dir(
            temp.path(),
            bundle_dir,
            "pkg-app",
            "resources.bundles[pkg-app]",
            "resource-lxapp",
            BuildProfile::Debug,
            None,
            false,
            false,
            None,
            &mut cache,
        )
        .unwrap();

        assert_eq!(prepared.asset_name, "pkg-app");
        assert_eq!(prepared.version, "1.2.3");
    }
}
