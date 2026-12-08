use crate::commands::rust::resolve_build_profile;
use crate::config::{HOST_CONFIG_FILE, LingXiaConfig, append_native_features};
use crate::host_assets::prepare_configured_host_assets;
use crate::lxapp;
use crate::platform::detector::PlatformType;
use crate::platform::{self, BuildArtifacts, BuildConfig};
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

pub struct BuildExecuteOptions {
    pub release: bool,
    pub android_abis: Vec<String>,
    pub macos_arch: Option<String>,
    pub progress: Option<String>,
    pub platforms: Vec<String>,
    pub all_platforms: bool,
    pub ipa: bool,
    pub dmg: bool,
    /// Android distribution format: `Some("play")` builds an AAB; otherwise APK.
    pub android_dist: Option<String>,
    /// Package the Windows build as an (unsigned) MSIX installer.
    pub msix: bool,
    /// Self-sign the Windows MSIX (generate/reuse a self-signed cert, sign + trust).
    pub self_signed: bool,
    pub package: bool,
    pub windows_formats: Vec<crate::platform::windows::distribution::WindowsPackageFormat>,
    /// Build only the native library, skipping platform packaging (harmony
    /// stops after the `.so`, no ohpm/hvigor).
    pub native_only: bool,
    /// Raw `--env` value from CLI.
    pub env_version: Option<String>,
    /// Extra native Cargo features requested by CLI/env.
    pub extra_native_features: Vec<String>,
    /// Optional private provider crate(s) to inject for this build (e.g. `cloud`).
    pub with_provider: Vec<String>,
    /// Local checkout path for the provider crate (else resolved from env).
    pub provider_path: Option<String>,
}

fn validate_platform_target_options(
    has_android: bool,
    has_macos: bool,
    android_abis: &[String],
    macos_arch: Option<&str>,
) -> Result<()> {
    if !android_abis.is_empty() && !has_android {
        return Err(anyhow!(
            "--android-abis requires Android in the selected platforms"
        ));
    }
    if macos_arch.is_some() && !has_macos {
        return Err(anyhow!(
            "--macos-arch requires macOS in the selected platforms"
        ));
    }
    Ok(())
}

/// Execute the build command
///
/// Builds the project using the detected platform's build system.
/// Supports debug and release profiles and multi-target builds.
pub fn execute(options: BuildExecuteOptions) -> Result<()> {
    let _preparation = crate::build_prepare::Scope::enter();
    let BuildExecuteOptions {
        release,
        android_abis,
        macos_arch,
        progress,
        platforms,
        all_platforms,
        ipa,
        dmg,
        android_dist,
        msix,
        self_signed,
        package,
        windows_formats,
        native_only,
        env_version,
        extra_native_features,
        with_provider,
        provider_path,
    } = options;
    let mut extra_native_features = extra_native_features;

    // Detect project root (current directory)
    let current_dir = env::current_dir()?;
    // A project outside this CLI's window fails here, not after the build.
    crate::compat::ensure_project(&current_dir)?;
    let mut project_root = current_dir.clone();
    let mut inferred_platform_from_subdir = None;
    let mut standalone_apple_swift_package = false;
    let lxapp_json_exists = current_dir.join("lxapp.json").exists();
    let lxplugin_json_exists = current_dir.join("lxplugin.json").exists();

    let host_config_exists = current_dir.join(HOST_CONFIG_FILE).exists();

    // LxApp or LxPlugin project (no host config)
    if (lxapp_json_exists || lxplugin_json_exists) && !host_config_exists {
        validate_platform_target_options(false, false, &android_abis, macos_arch.as_deref())?;
        crate::platform::windows::distribution::validate_selection(
            false,
            &windows_formats,
            msix,
            self_signed,
        )?;
        if package && !release {
            return Err(anyhow!(
                "Packaging requires a release build for LxApp/LxPlugin projects."
            ));
        }
        let mut args = vec!["build".to_string()];
        if release {
            args.push("--release".to_string());
        }
        if package {
            args.push("--package".to_string());
        }
        if let Some(progress) = progress.as_deref() {
            args.push("--progress".to_string());
            args.push(progress.to_string());
        }

        return lxapp::run(&args);
    }

    if !host_config_exists {
        if let Some(ctx) =
            platform::spm::find_apple_swift_package_context(&current_dir, HOST_CONFIG_FILE)?
        {
            println!(
                "{} Detected Apple Swift Package in {}",
                "ℹ".blue(),
                current_dir.display()
            );
            println!(
                "  {} Host project: {}",
                "•".cyan(),
                ctx.host_project_root.display()
            );
            println!(
                "  {} Default platform: {}",
                "•".cyan(),
                ctx.inferred_platform.as_str()
            );
            println!();

            project_root = ctx.host_project_root;
            inferred_platform_from_subdir = Some(ctx.inferred_platform);
        } else if let Some(host_root) =
            platform::detector::find_host_project_root(&current_dir, HOST_CONFIG_FILE)
        {
            if let Ok(inferred_platform) = platform::detector::detect_platform_type(&current_dir) {
                println!(
                    "{} Detected {} project in {}",
                    "ℹ".blue(),
                    inferred_platform.as_str(),
                    current_dir.display()
                );
                println!("  {} Host project: {}", "•".cyan(), host_root.display());
                println!();

                project_root = host_root;
                inferred_platform_from_subdir = Some(inferred_platform);
            } else {
                return Err(anyhow!(
                    "No config file found in {}.\n\
                     Expected one of:\n\
                     - {} (native host project)\n\
                     - lxapp.json (LxApp project)",
                    current_dir.display(),
                    HOST_CONFIG_FILE
                ));
            }
        } else {
            if let Some(inferred_platform) =
                platform::spm::detect_local_apple_swift_package_platform(&current_dir)?
            {
                println!(
                    "{} Detected standalone Apple Swift Package in {}",
                    "ℹ".blue(),
                    current_dir.display()
                );
                println!("  {} Platform: {}", "•".cyan(), inferred_platform.as_str());
                println!(
                    "  {} lingxia.yaml: not required for standalone Swift Package builds",
                    "•".cyan()
                );
                println!();

                project_root = current_dir.clone();
                inferred_platform_from_subdir = Some(inferred_platform);
                standalone_apple_swift_package = true;
            } else {
                return Err(anyhow!(
                    "No config file found in {}.\n\
                     Expected one of:\n\
                     - {} (native host project)\n\
                     - lxapp.json (LxApp project)\n\
                     Tip: run from a host project, one of its platform subdirectories, or a standalone Apple Swift Package.",
                    current_dir.display(),
                    HOST_CONFIG_FILE
                ));
            }
        }
    }

    if standalone_apple_swift_package {
        crate::platform::windows::distribution::validate_selection(
            false,
            &windows_formats,
            msix,
            self_signed,
        )?;
        validate_platform_target_options(
            false,
            inferred_platform_from_subdir == Some(PlatformType::MacOs),
            &android_abis,
            macos_arch.as_deref(),
        )?;
        return build_standalone_apple_swift_package(
            &project_root,
            inferred_platform_from_subdir,
            release,
            macos_arch,
            platforms,
            all_platforms,
            ipa,
            dmg,
            package,
            extra_native_features,
            with_provider,
            provider_path,
        );
    }

    // Host/native build
    if package && !release {
        return Err(anyhow!("Packaging requires a release build."));
    }
    crate::pin::ensure_js_matches_cli(&project_root)?;
    let config = LingXiaConfig::load(&project_root)?;
    if let Err(err) = crate::config::write_editor_schema(&project_root) {
        eprintln!("Warning: {err:#}");
    }
    crate::native_features::sync_manifest(&project_root, &config)?;
    crate::commands::rust::set_fast_view(
        config
            .features
            .as_ref()
            .is_some_and(|features| features.fast_view),
    );

    let app = config.app.as_ref().ok_or_else(|| {
        anyhow!(
            "Missing app section in {}.\n\
             Please configure app.productName/app.productVersion/app.platforms.",
            HOST_CONFIG_FILE
        )
    })?;

    // Determine platforms from config (no auto-detection/fallback).
    let available_platforms: Vec<platform::detector::PlatformType> = app
        .platforms
        .iter()
        .map(|p| p.parse())
        .collect::<Result<Vec<_>, _>>()?;

    if available_platforms.is_empty() {
        return Err(anyhow!(
            "No platform configured in lingxia.config.json.\n\
             Set app.platforms to include at least one of: android, ios, macos, harmony, windows"
        ));
    }

    // Determine which platforms to build.
    let mut requested_platforms = platforms;
    if requested_platforms.is_empty()
        && !all_platforms
        && let Some(inferred_platform) = inferred_platform_from_subdir.as_ref()
    {
        requested_platforms.push(inferred_platform.as_str().to_string());
    }
    let (platforms_to_build, constrained_platforms): (Vec<platform::detector::PlatformType>, bool) =
        if !requested_platforms.is_empty() {
            let mut selected = Vec::new();
            for p in requested_platforms {
                let platform_type: platform::detector::PlatformType = p.parse()?;
                if !available_platforms.contains(&platform_type) {
                    let configured = available_platforms
                        .iter()
                        .map(|p| p.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(anyhow!(
                        "Platform '{}' is not configured in {} (app.platforms).\n\
Configured platforms: {}",
                        platform_type.as_str(),
                        HOST_CONFIG_FILE,
                        configured
                    ));
                }
                if !selected.contains(&platform_type) {
                    selected.push(platform_type);
                }
            }
            (selected, true)
        } else if all_platforms || available_platforms.len() == 1 {
            (available_platforms.clone(), true)
        } else {
            let available = available_platforms
                .iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(anyhow!(
                "Multiple platforms are configured: {available}\n\
Specify one with `--platform <name>` or build all with `--all-platforms`."
            ));
        };

    if native_only && (!windows_formats.is_empty() || msix || self_signed) {
        return Err(anyhow!(
            "Windows packaging cannot be combined with --native-only"
        ));
    }
    let has_windows = platforms_to_build.contains(&PlatformType::Windows);
    crate::platform::windows::distribution::validate_selection(
        has_windows,
        &windows_formats,
        msix,
        self_signed,
    )?;
    let windows_formats = crate::platform::windows::distribution::resolve_formats(
        &windows_formats,
        package,
        msix,
        self_signed,
    );
    if has_windows {
        crate::platform::windows::distribution::preflight(&windows_formats)?;
    }

    // If the user explicitly asked to build iOS/macOS, fail fast on non-macOS hosts
    // (Apple tooling requires macOS).
    if constrained_platforms
        && platforms_to_build.iter().any(|p| {
            matches!(
                p,
                platform::detector::PlatformType::Ios | platform::detector::PlatformType::MacOs
            )
        })
    {
        crate::platform::apple::ensure_macos().map_err(|e| {
            anyhow!(
                "{}\nTip: on non-macOS hosts, pass `--platform android` to build only Android.",
                e
            )
        })?;
    }

    // Parse build profile (cargo-like): debug unless explicitly set to release.
    let build_profile = resolve_build_profile(release);
    // Resolve environment-version independently from debug/release profile.
    let resolved_env = resolve_build_env(&config, env_version.as_deref())?;
    println!(
        "{} Build env: {}{}",
        "ℹ".blue(),
        resolved_env.version,
        if env_version.is_some() {
            " (--env)"
        } else {
            " (default)"
        }
    );

    let has_android = platforms_to_build
        .iter()
        .any(|p| matches!(p, platform::detector::PlatformType::Android));
    let has_macos = platforms_to_build
        .iter()
        .any(|p| matches!(p, platform::detector::PlatformType::MacOs));
    validate_platform_target_options(has_android, has_macos, &android_abis, macos_arch.as_deref())?;
    let build_targets = if has_android {
        crate::platform::android_abis::resolve_android_targets_from_abis(&android_abis)?
    } else {
        Vec::new()
    };

    validate_extra_native_features(
        &project_root,
        &config,
        &platforms_to_build,
        &extra_native_features,
    )?;
    crate::preflight::host(
        &project_root,
        &config,
        &platforms_to_build,
        release || package,
        true,
    )?;

    // Inject requested provider crate(s) into the native manifest; guard restores
    // manifest + lockfile on drop (end of fn, after all build phases).
    let provider_guard = if with_provider.is_empty() {
        None
    } else {
        let rust_lib_name = config.get_rust_lib_name().ok_or_else(|| {
            anyhow!("app.projectName or app.rustLibDir is required to inject a provider")
        })?;
        let native_crate_dir = project_root.join(&rust_lib_name);
        crate::commands::provider::inject(
            &native_crate_dir,
            &with_provider,
            provider_path.as_deref(),
        )?
    };
    if let Some(guard) = &provider_guard {
        for feature in guard.features() {
            if !extra_native_features.contains(feature) {
                extra_native_features.push(feature.clone());
            }
        }
    }

    // Create platforms and build configs once.
    let mut platform_builds: Vec<(Box<dyn platform::Platform>, BuildConfig, PlatformType)> =
        Vec::new();
    for platform_type in &platforms_to_build {
        let platform = match platform::detector::create_platform(platform_type) {
            Ok(p) => p,
            Err(e) => {
                if constrained_platforms {
                    return Err(e);
                }
                eprintln!(
                    "{} Skipping {}: {}",
                    "⚠".yellow(),
                    platform_type.as_str(),
                    e
                );
                continue;
            }
        };
        let build_config = BuildConfig {
            project_root: project_root.clone(),
            profile: build_profile,
            targets: if matches!(platform_type, PlatformType::Android) {
                build_targets.clone()
            } else {
                Vec::new()
            },
            lingxia_config: Some(config.clone()),
            ipa: ipa && matches!(platform_type, PlatformType::Ios),
            package: platform_package_requested(package, platform_type),
            dmg: dmg && matches!(platform_type, PlatformType::MacOs),
            android_aab: android_dist.as_deref() == Some("play")
                && matches!(platform_type, PlatformType::Android),
            macos_arch: if matches!(platform_type, PlatformType::MacOs) {
                macos_arch.clone()
            } else {
                None
            },
            native_features: refuse_release_devtools(
                build_profile,
                config.native_features_for_platform_with_extra(
                    platform_type.as_str(),
                    &extra_native_features,
                ),
            )?,
            resolved_env: resolved_env.clone(),
            skip_native_build: false,
            native_only,
        };
        println!(
            "  {} Native features ({}): {}",
            "•".cyan(),
            platform_type.as_str(),
            if build_config.native_features.is_empty() {
                "<none>".to_string()
            } else {
                build_config.native_features.join(",")
            }
        );
        platform_builds.push((platform, build_config, platform_type.clone()));
    }

    // Phase 1: Build the native Rust library first so that cargo build.rs
    // checks (e.g. muke-lib's cloud-types drift check) fail fast before the
    // slow lxapp asset build runs. Platforms that don't hoist their native
    // build (default `Platform::hoists_native_build() == false`) are no-ops
    // here and run native inline in Phase 3 as before.
    for (platform, build_config, _) in &platform_builds {
        platform.build_rust_library(build_config)?;
    }

    // Phase 2: Build lxapp assets.
    prepare_configured_host_assets(
        &project_root,
        &config,
        build_profile,
        progress.as_deref(),
        false,
        &platforms_to_build,
        constrained_platforms,
        None,
        &resolved_env,
        None,
    )?;

    // Phase 3: Build platform packages (Gradle / Swift / etc.).
    // For platforms that hoisted their native build into Phase 1 we set
    // skip_native_build so `build` doesn't re-invoke cargo. Platforms that
    // didn't opt in (Phase 1 was a no-op for them) keep the flag false and
    // build native inline as before.
    let mut all_artifacts = Vec::new();
    for (platform, mut build_config, platform_type) in platform_builds {
        build_config.skip_native_build = platform.hoists_native_build();
        let should_assemble_windows_dist = matches!(platform_type, PlatformType::Windows)
            && (matches!(build_config.profile, platform::BuildProfile::Release) || package || msix);
        let mut artifacts = platform.build(&build_config)?;
        let mut produced = Vec::new();
        if should_assemble_windows_dist {
            artifacts =
                assemble_windows_dist(&project_root, &config, resolved_env.version, artifacts)?;
            if !windows_formats.is_empty() {
                produced = crate::platform::windows::distribution::package(
                    &project_root,
                    &config,
                    artifacts.path(),
                    &windows_formats,
                    self_signed,
                )?;
            }
        }
        if package {
            if let Some(staged) = stage_package_artifact(&project_root, &platform_type, &artifacts)?
            {
                produced.extend(staged_format(&staged).map(|format| {
                    crate::dist_manifest::Produced {
                        format,
                        path: staged,
                    }
                }));
            }
            produced.extend(packaged_outputs(&artifacts));
            let app = config.app.as_ref();
            if let Some(manifest) = crate::dist_manifest::write(
                &project_root.join("dist").join(platform_type.as_str()),
                platform_type.as_str(),
                app.map(|app| app.product_version.trim())
                    .unwrap_or_default(),
                resolved_env.version.as_str(),
                app.and_then(|app| app.lingxia_id.as_deref()),
                &produced,
            )? {
                println!("{} manifest → {}", "✓".green(), manifest.display());
            }
        }
        if matches!(platform_type, PlatformType::Windows) {
            crate::platform::windows::record_last_build_exe(&project_root, artifacts.path())?;
        }
        all_artifacts.push((platform_type, artifacts));
    }

    if all_artifacts.is_empty() {
        return Err(anyhow!("No supported platforms to build."));
    }

    // Print build summary
    println!();
    for (platform_type, artifacts) in &all_artifacts {
        println!(
            "{} {} → {}",
            "✓".green(),
            platform_type.as_str(),
            artifacts.path().display()
        );
    }

    Ok(())
}

fn platform_package_requested(package: bool, platform: &PlatformType) -> bool {
    package && matches!(platform, PlatformType::MacOs | PlatformType::Harmony)
}

/// A release build ships: the dev session, its test runner and mocks stay out of it.
fn refuse_release_devtools(
    profile: platform::BuildProfile,
    features: Vec<String>,
) -> Result<Vec<String>> {
    if matches!(profile, platform::BuildProfile::Release)
        && features.iter().any(|f| f == "devtools")
    {
        return Err(anyhow!(
            "a release build cannot enable `devtools` (the dev session, tests and mocks); \
             drop features.devtools from lingxia.yaml or --native-feature devtools, or build without --release"
        ));
    }
    Ok(features)
}

pub(crate) fn validate_extra_native_features(
    project_root: &Path,
    config: &LingXiaConfig,
    platforms: &[PlatformType],
    extra_features: &[String],
) -> Result<()> {
    let requested = extra_features
        .iter()
        .map(|feature| feature.trim())
        .filter(|feature| !feature.is_empty() && !crate::native_features::is_framework(feature))
        .collect::<BTreeSet<_>>();
    if requested.is_empty() {
        return Ok(());
    }

    let rust_lib_name = config
        .get_rust_lib_name()
        .ok_or_else(|| anyhow!("app.projectName is required in lingxia.yaml"))?;
    validate_manifest_features(
        &project_root.join(rust_lib_name).join("Cargo.toml"),
        &requested,
        "host native crate",
    )?;

    if platforms
        .iter()
        .any(|platform| matches!(platform, PlatformType::Windows))
    {
        let windows_dir = crate::platform::windows::resolve_windows_dir(project_root)?;
        validate_manifest_features(
            &windows_dir.join("Cargo.toml"),
            &requested,
            "Windows native wrapper crate",
        )?;
    }

    Ok(())
}

fn validate_manifest_features(
    manifest_path: &Path,
    requested: &BTreeSet<&str>,
    label: &str,
) -> Result<()> {
    let content = fs::read_to_string(manifest_path)
        .with_context(|| format!("Failed to read {}", manifest_path.display()))?;
    let value = toml::from_str::<toml::Value>(&content)
        .with_context(|| format!("Failed to parse {}", manifest_path.display()))?;
    let declared = value
        .get("features")
        .and_then(toml::Value::as_table)
        .map(|features| features.keys().map(String::as_str).collect::<BTreeSet<_>>())
        .unwrap_or_default();
    let missing = requested
        .iter()
        .copied()
        .filter(|feature| !declared.contains(feature))
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Ok(());
    }

    Err(anyhow!(
        "{} does not declare native feature(s): {}. Add them to `[features]` in {} or remove `--native-feature` / LINGXIA_NATIVE_FEATURES.",
        label,
        missing.join(", "),
        manifest_path.display()
    ))
}

/// Assembles the self-contained Windows app directory — the Windows
/// equivalent of a macOS `.app` bundle:
/// `<target>/lingxia/windows/dist/<ProjectName>/` holding the executable next
/// to the prepared `assets/` (the runtime's default asset dir is the `assets`
/// folder beside the exe, so the directory runs and ships as-is).
fn assemble_windows_dist(
    project_root: &Path,
    config: &LingXiaConfig,
    env: crate::config::AppEnv,
    artifacts: BuildArtifacts,
) -> Result<BuildArtifacts> {
    let BuildArtifacts::Windows { exe_path } = artifacts else {
        return Ok(artifacts);
    };
    let project_name = config
        .app
        .as_ref()
        .map(|app| app.project_name.as_str())
        .unwrap_or("LingXia");
    let dist_dir = crate::platform::windows::resolve_windows_build_dir(project_root)?
        .join("dist")
        .join(project_name);
    if dist_dir.exists() {
        std::fs::remove_dir_all(&dist_dir)
            .with_context(|| format!("Failed to clear {}", dist_dir.display()))?;
    }
    std::fs::create_dir_all(&dist_dir)
        .with_context(|| format!("Failed to create {}", dist_dir.display()))?;

    let exe_name = exe_path
        .file_name()
        .ok_or_else(|| anyhow!("Windows executable path has no file name"))?;
    let dist_exe = dist_dir.join(exe_name);
    std::fs::copy(&exe_path, &dist_exe)
        .with_context(|| format!("Failed to copy {} into dist", exe_path.display()))?;
    let assets_src = crate::platform::windows::resolve_windows_assets_dir(project_root)?;
    if assets_src.is_dir() {
        let dist_assets = dist_dir.join("assets");
        crate::platform::apple::copy_dir_recursive(&assets_src, &dist_assets)?;
        // Dev builds get the D badge — the Windows counterpart of the
        // macOS/iOS env-icon overlay — so a dev build sits beside a prod
        // build distinguishably. The badge goes on a host-owned icon at the
        // asset root, NOT the lxapp's served `<home>/public/AppIcon.png` (that
        // is app content the home page renders).
        let home_app_id = config
            .app
            .as_ref()
            .and_then(|app| app.home_app_id.as_deref());
        let host_icon_badged = crate::platform::windows::env_icon::stage_dist_host_icon(
            &dist_assets,
            home_app_id,
            env,
        )?;
        if host_icon_badged {
            println!(
                "{} Badged host app icon for {} env",
                "[Windows]".cyan(),
                env.as_str()
            );
        }
    }

    // Cargo and native dependencies may place loader DLLs beside the binary.
    if let Some(binary_dir) = exe_path.parent() {
        for entry in fs::read_dir(binary_dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("dll"))
            {
                fs::copy(entry.path(), dist_dir.join(entry.file_name()))?;
            }
        }
    }
    let icon = crate::platform::windows::resolve_windows_dir(project_root)?.join("AppIcon.ico");
    if icon.is_file() {
        fs::copy(icon, dist_dir.join("AppIcon.ico"))?;
    }
    if let Some(windows) = &config.windows {
        for file in &windows.extra_files {
            let source = project_root.join(file);
            let name = source
                .file_name()
                .ok_or_else(|| anyhow!("Invalid windows.extraFiles path: {file}"))?;
            let dest = dist_dir.join(name);
            if dest.exists() {
                return Err(anyhow!(
                    "windows.extraFiles collides with generated payload: {}",
                    dest.display()
                ));
            }
            if source.is_dir() {
                crate::platform::apple::copy_dir_recursive(&source, &dest)?;
            } else {
                fs::copy(&source, &dest)
                    .with_context(|| format!("Failed to copy windows.extraFiles {file}"))?;
            }
        }
    }
    Ok(BuildArtifacts::Windows { exe_path: dist_exe })
}

fn staged_format(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()? {
        "apk" => Some("apk"),
        "aab" => Some("aab"),
        "app" => Some("app"),
        "hap" => Some("hap"),
        _ => None,
    }
}

/// Package outputs the platform builder already wrote into `dist/<platform>`.
fn packaged_outputs(artifacts: &BuildArtifacts) -> Vec<crate::dist_manifest::Produced> {
    let produced = |format, path: &Option<PathBuf>| {
        path.clone()
            .map(|path| crate::dist_manifest::Produced { format, path })
    };
    match artifacts {
        BuildArtifacts::Ios { ipa_path, .. } => produced("ipa", ipa_path).into_iter().collect(),
        BuildArtifacts::MacOs {
            update_zip_path,
            dmg_path,
            ..
        } => [
            produced("update", update_zip_path),
            produced("dmg", dmg_path),
        ]
        .into_iter()
        .flatten()
        .collect(),
        _ => Vec::new(),
    }
}

fn stage_package_artifact(
    project_root: &Path,
    platform_type: &PlatformType,
    artifacts: &BuildArtifacts,
) -> Result<Option<PathBuf>> {
    if !matches!(platform_type, PlatformType::Android | PlatformType::Harmony) {
        return Ok(None);
    }

    let source = artifacts.path();
    if !source.is_file() {
        return Ok(None);
    }

    let file_name = source
        .file_name()
        .ok_or_else(|| anyhow!("Invalid artifact path: {}", source.display()))?;
    let dist_dir = project_root.join("dist").join(platform_type.as_str());
    fs::create_dir_all(&dist_dir)?;
    let dest = dist_dir.join(file_name);

    platform::remove_stale_artifacts(&dest)?;

    if source != dest {
        fs::copy(source, &dest).map_err(|err| {
            anyhow!(
                "Failed to stage package artifact {} -> {}: {}",
                source.display(),
                dest.display(),
                err
            )
        })?;
    }

    println!("{} package → {}", "✓".green(), dest.display());
    Ok(Some(dest))
}

pub(crate) fn add_zip_dir<W: std::io::Write + std::io::Seek>(
    writer: &mut zip::ZipWriter<W>,
    src_root: &Path,
    rel: &str,
    options: zip::write::SimpleFileOptions,
) -> Result<()> {
    use std::io::Write as _;
    let dir = if rel.is_empty() {
        src_root.to_path_buf()
    } else {
        src_root.join(rel)
    };
    let mut entries = fs::read_dir(&dir)
        .with_context(|| format!("Failed to read {}", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let entry_rel = if rel.is_empty() {
            name.to_string()
        } else {
            format!("{rel}/{name}")
        };
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            writer.add_directory(format!("{entry_rel}/"), options)?;
            add_zip_dir(writer, src_root, &entry_rel, options)?;
        } else if file_type.is_file() {
            writer.start_file(entry_rel, options)?;
            let bytes = fs::read(entry.path())?;
            writer.write_all(&bytes)?;
        }
    }
    Ok(())
}

/// Resolve the active environment for a build/dev/package invocation.
///
/// `--env <name>` chooses the env; omitted defaults to `dev` (callers
/// like `package` override the default before getting here). Env is a
/// build-time property with built-in defaults — no yaml block is required,
/// and an env without a `lingxiaServer` builds an app with no service server.
pub(crate) fn resolve_build_env(
    config: &LingXiaConfig,
    requested: Option<&str>,
) -> Result<crate::config::ResolvedEnv> {
    let version = requested
        .map(crate::config::AppEnv::parse_cli)
        .transpose()?
        .unwrap_or(crate::config::AppEnv::Dev);
    config.resolve_env(version)
}

/// The single Rust crate directly under a standalone SPM project (the native
/// crate to inject a provider into, e.g. the runner's `native`).
fn find_standalone_native_crate(project_root: &std::path::Path) -> Result<std::path::PathBuf> {
    let mut found = None;
    for entry in std::fs::read_dir(project_root)?.flatten() {
        let dir = entry.path();
        if dir.is_dir() && dir.join("Cargo.toml").is_file() {
            if found.is_some() {
                return Err(anyhow!(
                    "multiple native crates under {}; cannot pick one for provider injection",
                    project_root.display()
                ));
            }
            found = Some(dir);
        }
    }
    found.ok_or_else(|| {
        anyhow!(
            "no native crate found under {} for provider injection",
            project_root.display()
        )
    })
}

fn build_standalone_apple_swift_package(
    project_root: &std::path::Path,
    inferred_platform: Option<PlatformType>,
    release: bool,
    macos_arch: Option<String>,
    platforms: Vec<String>,
    all_platforms: bool,
    ipa: bool,
    dmg: bool,
    package: bool,
    extra_native_features: Vec<String>,
    with_provider: Vec<String>,
    provider_path: Option<String>,
) -> Result<()> {
    if package && !release {
        return Err(anyhow!(
            "Packaging requires a release build for standalone Apple Swift Package projects."
        ));
    }

    let inferred_platform = inferred_platform
        .ok_or_else(|| anyhow!("Failed to infer platform for standalone Apple Swift Package"))?;

    let build_profile = resolve_build_profile(release);
    let mut requested_platforms = platforms;
    if requested_platforms.is_empty() && !all_platforms {
        requested_platforms.push(inferred_platform.as_str().to_string());
    }

    let platforms_to_build = if !requested_platforms.is_empty() {
        let mut selected = Vec::new();
        for p in requested_platforms {
            let platform_type: PlatformType = p.parse()?;
            if !matches!(platform_type, PlatformType::MacOs) {
                return Err(anyhow!(
                    "Standalone Apple Swift Package without {} only supports macos builds, got '{}'",
                    HOST_CONFIG_FILE,
                    platform_type.as_str()
                ));
            }
            if !selected.contains(&platform_type) {
                selected.push(platform_type);
            }
        }
        selected
    } else {
        vec![inferred_platform]
    };

    crate::platform::apple::ensure_macos()?;
    crate::preflight::sdk_resources(project_root, &platforms_to_build)?;

    // Inject requested provider crate(s) into the SPM's native crate (e.g. the
    // native). The guard restores manifest + lockfile on drop.
    let provider_guard = if with_provider.is_empty() {
        None
    } else {
        let native_crate_dir = find_standalone_native_crate(project_root)?;
        crate::commands::provider::inject(
            &native_crate_dir,
            &with_provider,
            provider_path.as_deref(),
        )?
    };
    let mut extra_native_features = extra_native_features;
    if let Some(guard) = &provider_guard {
        for feature in guard.features() {
            if !extra_native_features.contains(feature) {
                extra_native_features.push(feature.clone());
            }
        }
    }

    let mut all_artifacts = Vec::new();
    for platform_type in platforms_to_build {
        let platform = platform::detector::create_platform(&platform_type)?;
        let build_config = BuildConfig {
            project_root: project_root.to_path_buf(),
            profile: build_profile,
            targets: Vec::new(),
            lingxia_config: None,
            ipa: ipa && matches!(platform_type, PlatformType::Ios),
            package: package && matches!(platform_type, PlatformType::MacOs),
            dmg: dmg && matches!(platform_type, PlatformType::MacOs),
            android_aab: false,
            macos_arch: if matches!(platform_type, PlatformType::MacOs) {
                macos_arch.clone()
            } else {
                None
            },
            // The standalone SPM's native crate (e.g. native) only exposes
            // injected provider features; webview-input etc. live on its lingxia
            // dependency, not as crate features.
            native_features: {
                let mut features = Vec::new();
                append_native_features(&mut features, &extra_native_features);
                refuse_release_devtools(build_profile, features)?
            },
            // Standalone Apple SwiftPM builds have no `lingxia.yaml` to draw
            // env config from; they always run as the default release env.
            resolved_env: crate::config::ResolvedEnv {
                version: crate::config::AppEnv::Prod,
                lingxia_server: String::new(),
                package_id_suffix: None,
                app_link_hosts: Vec::new(),
                web_credential_hosts: Vec::new(),
            },
            skip_native_build: false,
            native_only: false,
        };

        let artifacts = platform.build(&build_config)?;
        all_artifacts.push((platform_type, artifacts));
    }

    println!();
    for (platform_type, artifacts) in &all_artifacts {
        println!(
            "{} {} → {}",
            "✓".green(),
            platform_type.as_str(),
            artifacts.path().display()
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_release_build_refuses_devtools() {
        let features = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let err = super::refuse_release_devtools(
            super::platform::BuildProfile::Release,
            features(&["standard", "devtools"]),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("devtools"), "{err}");
        super::refuse_release_devtools(
            super::platform::BuildProfile::Debug,
            features(&["devtools"]),
        )
        .unwrap();
        super::refuse_release_devtools(
            super::platform::BuildProfile::Release,
            features(&["standard"]),
        )
        .unwrap();
    }

    use super::{
        platform_package_requested, resolve_build_env, stage_package_artifact,
        validate_platform_target_options,
    };
    use crate::config::{AppEnv, LingXiaConfig};
    use crate::platform::BuildArtifacts;
    use crate::platform::detector::PlatformType;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn package_flag_reaches_harmony_and_macos_builders_only() {
        for (platform, expected) in [
            (PlatformType::Harmony, true),
            (PlatformType::MacOs, true),
            (PlatformType::Ios, false),
            (PlatformType::Android, false),
            (PlatformType::Windows, false),
        ] {
            assert_eq!(platform_package_requested(true, &platform), expected);
            assert!(!platform_package_requested(false, &platform));
        }
    }

    #[test]
    fn package_stages_harmony_app_instead_of_hap() {
        let temp = TempDir::new().unwrap();
        let hap_path = temp.path().join("demo.hap");
        let app_path = temp.path().join("demo.app");
        fs::write(&hap_path, b"hap").unwrap();
        fs::write(&app_path, b"app").unwrap();
        let artifacts = BuildArtifacts::Harmony {
            hap_path,
            app_path: Some(app_path),
        };

        let staged = stage_package_artifact(temp.path(), &PlatformType::Harmony, &artifacts)
            .unwrap()
            .unwrap();

        assert_eq!(staged, temp.path().join("dist/harmony/demo.app"));
        assert_eq!(fs::read(staged).unwrap(), b"app");
        assert!(!temp.path().join("dist/harmony/demo.hap").exists());
    }

    #[test]
    fn package_stages_project_named_android_apk_and_removes_stale_name() {
        let temp = TempDir::new().unwrap();
        let source = temp
            .path()
            .join("android/app/build/outputs/apk/release/demo-app.apk");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, b"apk").unwrap();
        let stale = temp.path().join("dist/android/Old Name.apk");
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, b"old").unwrap();

        let artifacts = BuildArtifacts::Android {
            apk_path: source.clone(),
        };
        let staged = stage_package_artifact(temp.path(), &PlatformType::Android, &artifacts)
            .unwrap()
            .unwrap();

        assert_eq!(staged, temp.path().join("dist/android/demo-app.apk"));
        assert_eq!(fs::read(staged).unwrap(), b"apk");
        assert!(!stale.exists());
    }

    #[test]
    fn package_does_not_restage_macos_artifact() {
        let temp = TempDir::new().unwrap();
        let source = temp.path().join("dist/macos/Demo-1.0.0-macos.zip");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, b"zip").unwrap();

        let artifacts = BuildArtifacts::MacOs {
            app_path: temp.path().join("macos/.build/Demo.app"),
            update_zip_path: Some(source),
            dmg_path: None,
        };

        assert!(
            stage_package_artifact(temp.path(), &PlatformType::MacOs, &artifacts)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn omitted_env_defaults_to_dev_with_builtin_suffix() {
        let config = LingXiaConfig::new_android("demo", "com.example.demo", "demo");

        let resolved = resolve_build_env(&config, None).unwrap();

        assert_eq!(resolved.version, AppEnv::Dev);
        assert_eq!(resolved.effective_package_id_suffix(), Some(".dev"));
    }

    #[test]
    fn explicit_env_prod_clears_suffix() {
        let config = LingXiaConfig::new_android("demo", "com.example.demo", "demo");

        let prod = resolve_build_env(&config, Some("prod")).unwrap();
        assert_eq!(prod.version, AppEnv::Prod);
        assert_eq!(prod.effective_package_id_suffix(), None);
        assert!(resolve_build_env(&config, Some("release")).is_err());
        assert!(resolve_build_env(&config, Some("preview")).is_err());
    }

    #[test]
    fn build_without_a_server_for_the_selected_env_has_none() {
        use crate::config::{LingxiaServer, PerEnvServer};

        let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "demo");
        config.app.as_mut().unwrap().lingxia_server = Some(LingxiaServer::PerEnv(PerEnvServer {
            dev: Some("https://dev.example.com".into()),
            prod: None,
        }));
        let dev = resolve_build_env(&config, Some("dev")).unwrap();
        assert_eq!(dev.lingxia_server, "https://dev.example.com");
        let prod = resolve_build_env(&config, Some("prod")).unwrap();
        assert_eq!(prod.lingxia_server, "");

        config.app.as_mut().unwrap().lingxia_server = None;
        assert_eq!(
            resolve_build_env(&config, Some("dev"))
                .unwrap()
                .lingxia_server,
            ""
        );
        assert_eq!(
            resolve_build_env(&config, Some("prod"))
                .unwrap()
                .lingxia_server,
            ""
        );
    }

    #[test]
    fn platform_target_options_require_their_platform() {
        let android = vec!["arm64-v8a".to_string()];

        assert!(validate_platform_target_options(true, false, &android, None).is_ok());
        assert!(validate_platform_target_options(false, true, &[], Some("arm64")).is_ok());
        assert!(validate_platform_target_options(false, false, &android, None).is_err());
        assert!(validate_platform_target_options(false, false, &[], Some("arm64")).is_err());
    }
}
