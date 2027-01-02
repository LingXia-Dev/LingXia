//! macOS platform implementation.
//!
//! Builds and runs macOS applications using Swift Package Manager.
//! Simpler than iOS - no signing or device deployment needed.

use super::apple::{self};
use super::spm;
use super::{
    BuildArtifacts, BuildConfig, BuildProfile, Device, InstallConfig, Platform, RunConfig,
    resolve_cargo_target_dir, resolve_lingxia_target_dir,
};
use crate::config::MacosConfig;
use crate::permission_cache::{DEFAULT_MAX_AGE_SECONDS, PermissionCache, PermissionPlatform};
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

mod doctor;
mod ds_store;
pub use doctor::doctor_checks;

const MACOS_ARM_TARGET: &str = "aarch64-apple-darwin";
const MACOS_X86_TARGET: &str = "x86_64-apple-darwin";
const DEFAULT_MACOS_ARCH: &str = "arm64";
/// Info.plist key holding the declared `macos.arch`; read by `lingxia publish`.
pub(crate) const DECLARED_ARCH_PLIST_KEY: &str = "LingXiaMacosArch";

/// macOS platform implementation
pub struct MacosPlatform;

impl MacosPlatform {
    /// Create a new macOS platform instance
    pub fn new() -> Self {
        Self
    }

    /// Get Rust target for macOS based on architecture
    fn rust_target(arch: &str) -> &'static str {
        match arch {
            "arm64" => MACOS_ARM_TARGET,
            "x86_64" => MACOS_X86_TARGET,
            _ => MACOS_ARM_TARGET, // Default to ARM
        }
    }

    fn swift_triple(arch: &str, deployment_target: &str) -> String {
        format!("{arch}-apple-macosx{deployment_target}")
    }

    fn swift_scratch_dir(macos_dir: &Path, arch: &str) -> PathBuf {
        // SwiftPM shares its build database and plan across --triple values.
        // Switching architectures can reuse commands from the previous plan.
        macos_dir.join(".build").join("lingxia").join(arch)
    }

    /// Resolve the macOS-specific section of the project config, if any.
    fn macos_config<'a>(&self, config: &'a BuildConfig) -> Option<&'a MacosConfig> {
        config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.macos.as_ref())
    }

    /// Resolve the architectures to build and the deployment target. Single
    /// source of truth shared by `build` (Phase 3) and `build_rust_library`
    /// (Phase 1).
    fn resolve_macos_params(&self, config: &BuildConfig) -> Result<(Vec<&'static str>, String)> {
        let host_arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x86_64"
        };
        let declared = if (config.package || config.dmg) && config.lingxia_config.is_some() {
            Some(self.declared_macos_arch(config)?)
        } else {
            None
        };
        let archs = resolve_macos_archs(config.macos_arch.as_deref(), declared, host_arch)?;
        let deployment_target = self
            .macos_config(config)
            .and_then(|c| c.deployment_target.clone())
            .unwrap_or_else(|| "14.0".to_string());
        Ok((archs, deployment_target))
    }

    /// The `macos.arch` a project supports; recorded in the bundle so publish
    /// can hold the package to it.
    fn declared_macos_arch(&self, config: &BuildConfig) -> Result<&'static str> {
        let arch = self.macos_config(config).and_then(|c| c.arch.as_deref());
        match arch.unwrap_or(DEFAULT_MACOS_ARCH) {
            "arm64" => Ok("arm64"),
            "x86_64" => Ok("x86_64"),
            "universal" => Ok("universal"),
            other => Err(anyhow!(
                "macos.arch '{other}' is not supported; use arm64, x86_64, or universal"
            )),
        }
    }

    /// Compute the path cargo will produce for the macOS static library
    /// without invoking cargo. Mirrors `apple::build_rust_staticlib`'s
    /// output layout.
    fn rust_lib_path(project_root: &Path, arch: &str, profile: BuildProfile) -> PathBuf {
        resolve_cargo_target_dir(project_root)
            .join(Self::rust_target(arch))
            .join(profile.as_str())
            .join("liblingxia.a")
    }

    /// Build Rust static library for macOS
    fn do_build_rust_library(
        &self,
        project_root: &Path,
        config: &BuildConfig,
        arch: &str,
        deployment_target: &str,
    ) -> Result<PathBuf> {
        let rust_target = Self::rust_target(arch);
        let profile_dir = config.profile.as_str();
        let cargo_target_dir = resolve_cargo_target_dir(project_root);

        if config.lingxia_config.is_none() {
            return Ok(cargo_target_dir
                .join(rust_target)
                .join(profile_dir)
                .join("liblingxia.a"));
        }

        let lingxia_config = config
            .lingxia_config
            .as_ref()
            .ok_or_else(|| anyhow!("lingxia.config.json is required to build native libraries"))?;

        let rust_lib_name = lingxia_config
            .get_rust_lib_name()
            .ok_or_else(|| anyhow!("app.projectName is required in lingxia.config.json"))?;

        let rust_lib_dir = project_root.join(&rust_lib_name);

        apple::build_rust_staticlib(config, &rust_lib_dir, rust_target, Some(deployment_target))
    }

    /// Build Swift Package for macOS
    #[allow(clippy::too_many_arguments)]
    fn swift_build_and_get_bin_dir(
        &self,
        macos_dir: &Path,
        project_root: &Path,
        profile: BuildProfile,
        arch: &str,
        deployment_target: &str,
        native_features: &[String],
        webview: &str,
    ) -> Result<PathBuf> {
        println!("{}", "Building Swift Package for macOS...".cyan());

        let is_release = matches!(profile, BuildProfile::Release);
        let build_config = if is_release { "release" } else { "debug" };
        let triple = Self::swift_triple(arch, deployment_target);
        let scratch_dir = Self::swift_scratch_dir(macos_dir, arch);
        let cargo_target_dir = resolve_cargo_target_dir(project_root);

        let mut build_cmd = Command::new("swift");
        build_cmd
            .current_dir(macos_dir)
            .env("LINGXIA_PROJECT_ROOT", project_root)
            .env("LINGXIA_CARGO_TARGET_DIR", &cargo_target_dir)
            .env("LINGXIA_BUILD_CONFIG", build_config)
            .env("LINGXIA_NATIVE_FEATURES", native_features.join(","))
            .env("LINGXIA_WEBVIEW", webview)
            .env("RUNNER_TARGET_TRIPLE", &triple)
            .args(["build", "--disable-sandbox", "--triple", &triple])
            .args(super::apple::SWIFT_BUILD_SYSTEM)
            .arg("--scratch-path")
            .arg(&scratch_dir);

        if is_release {
            build_cmd.args(["-c", "release"]);
        }

        let build_status = build_cmd
            .status()
            .context("Failed to execute swift build for macOS")?;
        if !build_status.success() {
            return Err(anyhow!("Swift build failed"));
        }

        let mut cmd = Command::new("swift");
        cmd.current_dir(macos_dir)
            .env("LINGXIA_PROJECT_ROOT", project_root)
            .env("LINGXIA_CARGO_TARGET_DIR", &cargo_target_dir)
            .env("LINGXIA_BUILD_CONFIG", build_config)
            .env("LINGXIA_NATIVE_FEATURES", native_features.join(","))
            .env("LINGXIA_WEBVIEW", webview)
            .env("RUNNER_TARGET_TRIPLE", &triple)
            .args(["build", "--disable-sandbox", "--show-bin-path"])
            .args(super::apple::SWIFT_BUILD_SYSTEM);
        cmd.args(["--triple", &triple]);
        cmd.arg("--scratch-path").arg(&scratch_dir);

        if is_release {
            cmd.args(["-c", "release"]);
        }

        let output = cmd
            .output()
            .context("Failed to execute swift build --show-bin-path")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!("Swift build failed: {}", stderr.trim()));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let bin_path = stdout
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .map(str::trim)
            .unwrap_or("");
        if bin_path.is_empty() {
            return Err(anyhow!("swift build --show-bin-path returned empty output"));
        }

        let bin_dir = PathBuf::from(bin_path);
        if !bin_dir.exists() {
            return Err(anyhow!("SwiftPM bin dir not found: {}", bin_dir.display()));
        }

        println!("  {} Swift build complete", "✓".green());
        Ok(bin_dir)
    }

    /// Swift-build one arch, relinking from scratch when the executable is
    /// older than that arch's native library.
    #[allow(clippy::too_many_arguments)]
    fn swift_build_arch(
        &self,
        macos_dir: &Path,
        config: &BuildConfig,
        arch: &str,
        deployment_target: &str,
        preferred: &[String],
        explicit_executable: Option<&str>,
        native_lib_path: &Path,
    ) -> Result<(PathBuf, PathBuf)> {
        let build = || {
            let bin_dir = self.swift_build_and_get_bin_dir(
                macos_dir,
                &config.project_root,
                config.profile,
                arch,
                deployment_target,
                &config.native_features,
                apple::swift_webview(config.lingxia_config.is_some(), &config.native_features),
            )?;
            let executable =
                self.find_executable_in_bin_dir(&bin_dir, preferred, explicit_executable)?;
            Ok::<_, anyhow::Error>((bin_dir, executable))
        };
        let (bin_dir, executable) = build()?;
        if !executable_needs_native_relink(&executable, native_lib_path) {
            return Ok((bin_dir, executable));
        }
        println!(
            "  {} Swift executable is older than native library; forcing relink",
            "ℹ".blue()
        );
        fs::remove_dir_all(Self::swift_scratch_dir(macos_dir, arch))
            .context("Failed to clear SwiftPM cache for native relink")?;
        build()
    }

    fn find_executable_in_bin_dir(
        &self,
        bin_dir: &Path,
        preferred_names: &[String],
        explicit_name: Option<&str>,
    ) -> Result<PathBuf> {
        if !bin_dir.exists() {
            return Err(anyhow!("SwiftPM bin dir not found: {}", bin_dir.display()));
        }

        let mut executables = Vec::new();
        for entry in fs::read_dir(bin_dir)? {
            let path = entry?.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };

            // Skip libraries and build artifacts we might see next to the executable.
            if name.starts_with("lib")
                || name.ends_with(".a")
                || name.ends_with(".dylib")
                || name.ends_with(".o")
                || name.ends_with(".swiftmodule")
                || name.ends_with(".swiftdoc")
                || name.ends_with(".dSYM")
            {
                continue;
            }

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let Ok(meta) = path.metadata() else { continue };
                if meta.permissions().mode() & 0o111 == 0 {
                    continue;
                }
            }

            executables.push(path);
        }

        if executables.is_empty() {
            return Err(anyhow!("No executable found in {}", bin_dir.display()));
        }

        if let Some(name) = explicit_name {
            return executables
                .iter()
                .find(|path| path.file_name().and_then(|n| n.to_str()) == Some(name))
                .cloned()
                .ok_or_else(|| {
                    anyhow!(
                        "macos.executableName '{name}' was not built in {}",
                        bin_dir.display()
                    )
                });
        }

        // Prefer names derived from the project before requiring an override.
        for want in preferred_names {
            if want.trim().is_empty() {
                continue;
            }
            if let Some(found) = executables
                .iter()
                .find(|p| p.file_name().and_then(|n| n.to_str()) == Some(want.as_str()))
            {
                return Ok(found.to_path_buf());
            }
        }

        if executables.len() == 1 {
            return Ok(executables.remove(0));
        }

        executables.sort();
        Err(anyhow!(
            "Multiple macOS executables found: {}. Set macos.executableName to select one.",
            executables
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

impl Platform for MacosPlatform {
    fn build(&self, config: &BuildConfig) -> Result<BuildArtifacts> {
        apple::ensure_macos()?;

        let macos_config = self.macos_config(config);
        let (archs, deployment_target) = self.resolve_macos_params(config)?;
        if archs.len() > 1 {
            println!(
                "{} Building universal binary ({})",
                "[macOS]".cyan(),
                archs.join(" + ")
            );
        }

        // Resolve macOS project directory
        let macos_dir = resolve_macos_dir(&config.project_root, macos_config)?;
        let sdk_root = config.project_root.clone();
        let info_plist_path = macos_dir.join("Info.plist");
        let standalone_defaults = if config.lingxia_config.is_none() {
            spm::read_package_info_defaults(&info_plist_path).ok()
        } else {
            None
        };

        println!(
            "{} Building macOS app from {}",
            "[macOS]".cyan(),
            macos_dir.display()
        );

        let base_bundle_id = if let Some(host) = config.lingxia_config.as_ref() {
            host.resolved_package_id("macos")?
        } else {
            standalone_defaults
                .as_ref()
                .and_then(|d| d.bundle_id.clone())
                .unwrap_or_else(|| "com.example.app".to_string())
        };
        let bundle_id = match config.resolved_env.effective_package_id_suffix() {
            Some(suffix) => format!("{base_bundle_id}{suffix}"),
            None => base_bundle_id,
        };
        let granted_entitlements =
            load_cached_apple_entitlements(PermissionPlatform::Macos, &bundle_id);

        if let Err(err) = warn_missing_restricted_apple_entitlements(&granted_entitlements, "macOS")
        {
            eprintln!("{} {}", "Warning:".yellow(), err);
        }

        let hosts = apple::capabilities::AssociatedHosts {
            app_links: &config.resolved_env.app_link_hosts,
            web_credentials: &config.resolved_env.web_credential_hosts,
        };
        if apple::capabilities::sync_macos_capability_files(
            &macos_dir,
            &granted_entitlements,
            hosts,
        )? {
            println!(
                "{} Synced macOS capability metadata (Info.plist/App.entitlements)",
                "[macOS]".cyan()
            );
        }

        // Build Rust static library + refresh SwiftPM relink stamp.
        // Skipped when the orchestrator already ran Phase 1 via
        // `build_rust_library`.
        let mut native_lib_paths = Vec::with_capacity(archs.len());
        for &arch in &archs {
            let lib = if !config.skip_native_build {
                let lib = self.do_build_rust_library(
                    &config.project_root,
                    config,
                    arch,
                    &deployment_target,
                )?;
                if config.lingxia_config.is_some() {
                    apple::update_spm_rust_link_stamp(
                        &config.project_root,
                        &sdk_root,
                        Self::rust_target(arch),
                        config.profile.as_str(),
                    )?;
                }
                lib
            } else {
                Self::rust_lib_path(&config.project_root, arch, config.profile)
            };
            native_lib_paths.push(lib);
        }

        let mut preferred = Vec::new();
        if let Some(macos) = &macos_config
            && let Some(ref name) = macos.executable_name
        {
            preferred.push(name.clone());
        }
        if let Some(cfg) = &config.lingxia_config
            && let Some(app) = cfg.app.as_ref()
        {
            preferred.push(app.project_name.clone());
        }
        if let Some(dir_name) = macos_dir.file_name().and_then(|n| n.to_str()) {
            preferred.push(dir_name.to_string());
        }
        // A package that also builds a build-tool plugin leaves that tool's
        // executables next to the app; only the declared executable products
        // can be the app, so prefer those before reporting ambiguity.
        match spm::declared_executable_products(&macos_dir) {
            Ok(products) => preferred.extend(products),
            Err(err) => println!(
                "  {} Could not read the package's executable products: {err:#}",
                "⚠".yellow()
            ),
        }

        apple::ensure_sdk_package_dependency(&config.project_root, &macos_dir)?;

        let explicit_executable = macos_config.and_then(|c| c.executable_name.as_deref());
        let universal_stage = resolve_lingxia_target_dir(&config.project_root)
            .join("macos")
            .join("universal");
        let linked = apple::with_temporary_package_manifest(&macos_dir, || {
            // SwiftPM takes its minimum OS from Package.swift even when --triple
            // includes a newer version, so align the build-time manifest with
            // lingxia.yaml without changing the project copy.
            apple::sync_macos_deployment_target(&macos_dir, &deployment_target)?;

            let mut built = Vec::with_capacity(archs.len());
            for (&arch, native_lib_path) in archs.iter().zip(&native_lib_paths) {
                let (bin_dir, executable_path) = self.swift_build_arch(
                    &macos_dir,
                    config,
                    arch,
                    &deployment_target,
                    &preferred,
                    explicit_executable,
                    native_lib_path,
                )?;
                if archs.len() == 1 {
                    return Ok(LinkedOutputs {
                        linked_dir: bin_dir.clone(),
                        bin_dir,
                        executable: executable_path,
                    });
                }
                // Keep linked slices separate from the merged output.
                let staged =
                    stage_arch_outputs(&bin_dir, &executable_path, &universal_stage.join(arch))?;
                built.push((bin_dir, staged));
            }
            merge_universal_outputs(&built, &universal_stage.join("merged"))
        })?;
        let executable_path = linked.executable.clone();

        let product_name = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.app.as_ref())
            .map(|a| a.product_name.clone())
            .or_else(|| {
                standalone_defaults
                    .as_ref()
                    .and_then(|d| d.product_name.clone())
            })
            .unwrap_or_else(|| {
                executable_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("app")
                    .to_string()
            });

        let product_version = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.app.as_ref())
            .map(|a| a.product_version.clone())
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());

        let app_project_name = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.app.as_ref())
            .map(|a| a.project_name.as_str())
            .or_else(|| executable_path.file_name().and_then(|n| n.to_str()));
        let resources_dir = get_resources_dir(&macos_dir, macos_config, app_project_name)?;
        let host_target = apple::resolve_swiftpm_target_name(
            &macos_dir,
            macos_config.and_then(|c| c.target_name.as_deref()),
            app_project_name,
            "macos",
        )?;

        let info_plist = if info_plist_path.exists() {
            Some(info_plist_path)
        } else {
            None
        };

        // An exclusive tray hides the dock icon. Emit LSUIElement
        // statically so the app starts as an accessory with no dock-icon flash.
        let resolved_macos_ui = config
            .lingxia_config
            .as_ref()
            .map(|config| config.resolved_ui_for_platform("macos"))
            .transpose()?
            .flatten();
        let hide_dock_icon = resolved_macos_ui
            .as_ref()
            .and_then(|ui| ui.get("launch"))
            .and_then(|launch| launch.get("hideDockIcon"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);

        let declared_arch = if config.lingxia_config.is_some() {
            Some(self.declared_macos_arch(config)?)
        } else {
            None
        };
        let app_path = create_macos_app_bundle(
            &resolve_lingxia_target_dir(&config.project_root).join("macos"),
            &macos_dir,
            &linked,
            &host_target,
            &product_name,
            &product_version,
            &bundle_id,
            &deployment_target,
            info_plist.as_ref(),
            hide_dock_icon,
            declared_arch,
        )?;
        if let Some(app) = config.lingxia_config.as_ref().and_then(|c| c.app.as_ref()) {
            crate::product_i18n::write_apple_product_name_strings(
                &app_path.join("Contents/Resources"),
                app.display_name(),
            )?;
            crate::product_i18n::declare_apple_localizations(
                &app_path.join("Contents/Info.plist"),
                &app.product_languages(),
            )?;
            if let Some(text) =
                crate::sdk_text::load(&config.project_root, &app.product_languages())?
            {
                text.write_apple_overlay(&app_path)?;
            }
        }

        // Mirror the iOS env-icon overlay so a `dev` macOS build also
        // gets the D badge on the dock icon. macOS plates already carry
        // their margin in alpha; the shared corner seat follows that plate.
        let resources_for_compile = match apple::env_icon::prepare_overlay_resources_dir(
            &resolve_lingxia_target_dir(&config.project_root).join("macos"),
            &resources_dir,
            config.resolved_env.version,
            false,
        ) {
            Ok(Some(staging)) => staging,
            Ok(None) => resources_dir.clone(),
            Err(err) => {
                eprintln!(
                    "  {} Skipping env app-icon overlay: {}",
                    "Warning:".yellow(),
                    err
                );
                resources_dir.clone()
            }
        };
        if let Err(err) = apple::assets::compile_asset_catalog(
            &resources_for_compile,
            &app_path,
            &deployment_target,
            apple::assets::AssetPlatform::Macos,
        ) {
            eprintln!(
                "  {} Asset catalog compilation failed: {}",
                "Warning:".yellow(),
                err
            );
        }
        if let Err(err) = apple::assets::merge_assetcatalog_plist_with_platform(
            &app_path,
            apple::assets::AssetPlatform::Macos,
        ) {
            eprintln!(
                "  {} Failed to merge asset catalog plist: {}",
                "Warning:".yellow(),
                err
            );
        }

        // actool leaves build intermediates (assetcatalog_dependencies +
        // assetcatalog_generated_info.plist) in Contents/; the generated plist
        // was already merged into Info.plist above. Drop both so they never ship
        // inside the signed/notarized bundle.
        for stale in [
            "assetcatalog_dependencies",
            "assetcatalog_generated_info.plist",
        ] {
            let _ = fs::remove_file(app_path.join("Contents").join(stale));
        }

        if let Err(err) = stage_host_chrome_into_app(&config.project_root, &app_path) {
            eprintln!(
                "  {} Skipping host chrome icon: {}",
                "Warning:".yellow(),
                err
            );
        }

        // Developer ID signing + notarization is a distribution concern: only
        // packaged artifacts (.app.zip / DMG) go through it. Dev and plain
        // builds keep the SwiftPM default signature so a notary outage or slow
        // upload can never break the local loop.
        if config.package || config.dmg {
            // Without a lingxia.yaml this is the Runner, where every lxapp may record.
            let microphone = config.lingxia_config.is_none() || config.microphone();
            apple::notarize::maybe_sign_and_notarize(&app_path, microphone)?;
        } else {
            sign_dev_app(&app_path, &bundle_id);
        }

        let update_zip_path = if config.package {
            Some(create_update_zip(
                &app_path,
                &config.project_root,
                &product_version,
            )?)
        } else {
            None
        };

        let dmg_path = if config.dmg {
            let background = config
                .lingxia_config
                .as_ref()
                .and_then(|host| host.macos.as_ref())
                .and_then(|macos| macos.dmg.as_ref())
                .and_then(|dmg| dmg.background.as_deref());
            Some(create_dmg(
                &app_path,
                &config.project_root,
                super::artifact_stem(config.lingxia_config.as_ref(), config.resolved_env.version),
                background,
            )?)
        } else {
            None
        };

        Ok(BuildArtifacts::MacOs {
            app_path,
            update_zip_path,
            dmg_path,
        })
    }

    fn build_rust_library(&self, config: &BuildConfig) -> Result<()> {
        let (archs, deployment_target) = self.resolve_macos_params(config)?;
        for arch in archs {
            self.do_build_rust_library(&config.project_root, config, arch, &deployment_target)?;
            if config.lingxia_config.is_some() {
                apple::update_spm_rust_link_stamp(
                    &config.project_root,
                    &config.project_root,
                    Self::rust_target(arch),
                    config.profile.as_str(),
                )?;
            }
        }
        Ok(())
    }

    fn hoists_native_build(&self) -> bool {
        true
    }

    fn install(&self, _config: &InstallConfig) -> Result<()> {
        Err(anyhow!(
            "`lingxia device install` installs onto Android, iOS, and HarmonyOS devices; open the macOS .app or .dmg directly"
        ))
    }

    fn uninstall(&self, _package_id: &str, _device_id: Option<&str>) -> Result<()> {
        Err(anyhow!("Uninstall is not supported for macOS apps"))
    }

    fn run(&self, _config: &RunConfig) -> Result<()> {
        Err(anyhow!(
            "macOS apps run directly from the build output.\n\
             Use 'lingxia dev --platform macos' for the full build-and-run workflow."
        ))
    }

    fn list_devices(&self) -> Result<Vec<Device>> {
        // macOS runs on the local machine
        Ok(vec![Device {
            id: "localhost".to_string(),
            name: Some("This Mac".to_string()),
            device_type: super::DeviceType::Physical,
            online: true,
        }])
    }
}

/// The linker's ad-hoc signature is pinned to the binary's cdhash, so macOS
/// privacy grants (Accessibility, Screen Recording, camera…) reset on every
/// rebuild. A development certificate makes the designated requirement
/// "bundle id + certificate", which survives rebuilds. Without one the app is
/// signed ad-hoc. Either way it carries `allow-jit`: without it JavaScriptCore
/// runs GPU pages interpreted, several times slower than a release build.
fn sign_dev_app(app_path: &Path, bundle_id: &str) {
    let identity = match std::env::var("LINGXIA_MACOS_DEV_IDENTITY") {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => development_identity().unwrap_or_else(|| {
            eprintln!(
                "  {} No Apple Development certificate in the keychain; macOS privacy grants reset on each rebuild",
                "Note:".yellow()
            );
            "-".to_string()
        }),
    };
    let entitlements = app_path.with_extension("jit.entitlements");
    let signed = fs::write(&entitlements, JIT_ENTITLEMENTS)
        .map_err(|err| err.to_string())
        .and_then(|()| {
            let mut codesign = Command::new("codesign");
            codesign.args(["--force", "--sign"]).arg(&identity);
            if identity != "-" {
                codesign.args(["--identifier", bundle_id]);
            }
            let out = codesign
                .arg("--entitlements")
                .arg(&entitlements)
                .arg(app_path)
                .output()
                .map_err(|err| err.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        });
    let _ = fs::remove_file(&entitlements);
    if let Err(err) = signed {
        eprintln!(
            "  {} Kept the linker's signature, so GPU pages run interpreted: {err}",
            "Warning:".yellow()
        );
    }
}

const JIT_ENTITLEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>com.apple.security.cs.allow-jit</key>
	<true/>
</dict>
</plist>
"#;

/// Picks the same development identity on every build so the signature stays stable.
fn development_identity() -> Option<String> {
    let mut identities = apple::keychain::KeychainManager::new()
        .list_identities()
        .ok()?
        .into_iter()
        .filter_map(|id| {
            let rank = if id.common_name.starts_with("Apple Development:") {
                0
            } else if id.common_name.starts_with("Mac Developer:")
                || id.common_name.starts_with("iPhone Developer:")
            {
                1
            } else {
                return None;
            };
            Some((rank, id.common_name, id.sha1))
        })
        .collect::<Vec<_>>();
    identities.sort();
    identities.into_iter().next().map(|(_, _, sha1)| sha1)
}

fn load_cached_apple_entitlements(platform: PermissionPlatform, bundle_id: &str) -> Vec<String> {
    let Ok(cache) = PermissionCache::load() else {
        return Vec::new();
    };
    let current = cache
        .get(platform, bundle_id, Some(DEFAULT_MAX_AGE_SECONDS))
        .unwrap_or_default();
    if !current.is_empty() {
        return current;
    }
    if matches!(platform, PermissionPlatform::Macos) {
        return cache
            .get(
                PermissionPlatform::Ios,
                bundle_id,
                Some(DEFAULT_MAX_AGE_SECONDS),
            )
            .unwrap_or_default();
    }
    current
}

/// Architectures a build produces. Packaged host apps build what the project
/// declares; everything else builds the host arch to keep the local loop fast.
fn resolve_macos_archs(
    requested: Option<&str>,
    declared: Option<&str>,
    host_arch: &'static str,
) -> Result<Vec<&'static str>> {
    match requested.or(declared) {
        Some("arm64") => Ok(vec!["arm64"]),
        Some("x86_64") => Ok(vec!["x86_64"]),
        Some("universal") => Ok(vec!["arm64", "x86_64"]),
        Some(other) => Err(anyhow!(
            "Unsupported macOS arch '{other}'. Supported values: arm64, x86_64, universal"
        )),
        None => Ok(vec![host_arch]),
    }
}

/// What the app bundle is assembled from. `bin_dir` supplies SwiftPM resource
/// bundles (arch-independent); `linked_dir` supplies dylibs and frameworks.
struct LinkedOutputs {
    bin_dir: PathBuf,
    linked_dir: PathBuf,
    executable: PathBuf,
}

/// Copy one arch's executable and dylibs into `stage_dir`; returns the staged
/// executable.
fn stage_arch_outputs(bin_dir: &Path, executable: &Path, stage_dir: &Path) -> Result<PathBuf> {
    let _ = fs::remove_dir_all(stage_dir);
    fs::create_dir_all(stage_dir)
        .with_context(|| format!("Failed to create {}", stage_dir.display()))?;
    for entry in fs::read_dir(bin_dir)? {
        let path = entry?.path();
        match path.extension().and_then(|e| e.to_str()) {
            Some("framework") => {
                return Err(anyhow!(
                    "universal macOS builds do not support dynamic framework products ({}); use --macos-arch arm64 or x86_64",
                    path.display()
                ));
            }
            Some("dylib") => {
                fs::copy(&path, stage_dir.join(path.file_name().unwrap()))?;
            }
            _ => {}
        }
    }
    let staged = stage_dir.join(
        executable
            .file_name()
            .ok_or_else(|| anyhow!("Invalid executable path: {}", executable.display()))?,
    );
    fs::copy(executable, &staged)
        .with_context(|| format!("Failed to stage {}", executable.display()))?;
    Ok(staged)
}

/// `lipo` the staged per-arch executables and dylibs into `merged_dir`.
/// Resource bundles come from the last arch's bin dir, which no later build
/// can have wiped.
fn merge_universal_outputs(
    built: &[(PathBuf, PathBuf)],
    merged_dir: &Path,
) -> Result<LinkedOutputs> {
    let (last_bin_dir, last_exe) = built
        .last()
        .ok_or_else(|| anyhow!("no macOS architectures were built"))?;
    let _ = fs::remove_dir_all(merged_dir);
    fs::create_dir_all(merged_dir)
        .with_context(|| format!("Failed to create {}", merged_dir.display()))?;

    let stage_dirs: Vec<&Path> = built
        .iter()
        .map(|(_, exe)| exe.parent().expect("staged executable has a parent"))
        .collect();
    let mut names = vec![last_exe.file_name().unwrap().to_os_string()];
    for entry in fs::read_dir(stage_dirs[0])? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "dylib") {
            names.push(path.file_name().unwrap().to_os_string());
        }
    }

    for name in &names {
        let inputs: Vec<PathBuf> = stage_dirs.iter().map(|dir| dir.join(name)).collect();
        if let Some(missing) = inputs.iter().find(|p| !p.exists()) {
            return Err(anyhow!(
                "{} was not built for every architecture",
                missing.display()
            ));
        }
        lipo_create(&inputs, &merged_dir.join(name))?;
    }
    println!("  {} Merged universal binary", "✓".green());

    Ok(LinkedOutputs {
        bin_dir: last_bin_dir.clone(),
        linked_dir: merged_dir.to_path_buf(),
        executable: merged_dir.join(&names[0]),
    })
}

fn lipo_create(inputs: &[PathBuf], output: &Path) -> Result<()> {
    let status = Command::new("lipo")
        .arg("-create")
        .args(inputs)
        .arg("-output")
        .arg(output)
        .status()
        .context("Failed to execute lipo")?;
    if !status.success() {
        return Err(anyhow!("lipo failed to create {}", output.display()));
    }
    Ok(())
}

fn executable_needs_native_relink(executable_path: &Path, native_lib_path: &Path) -> bool {
    let Ok(executable_modified) = fs::metadata(executable_path).and_then(|m| m.modified()) else {
        return false;
    };
    let Ok(native_modified) = fs::metadata(native_lib_path).and_then(|m| m.modified()) else {
        return false;
    };
    native_modified > executable_modified
}

fn warn_missing_restricted_apple_entitlements(
    granted_entitlements: &[String],
    platform_label: &str,
) -> Result<()> {
    let missing = apple::capabilities::missing_restricted_apple_entitlements(granted_entitlements);
    if missing.is_empty() {
        return Ok(());
    }

    Err(anyhow!(
        "{platform_label} restricted permissions not verified yet: {}.\n\
LingXia will not inject these entitlements until approval is confirmed.",
        missing.join(", ")
    ))
}

#[allow(clippy::too_many_arguments)]
fn create_macos_app_bundle(
    output_dir: &Path,
    macos_dir: &Path,
    linked: &LinkedOutputs,
    host_target: &str,
    product_name: &str,
    product_version: &str,
    bundle_id: &str,
    deployment_target: &str,
    info_plist_path: Option<&PathBuf>,
    hide_dock_icon: bool,
    declared_arch: Option<&str>,
) -> Result<PathBuf> {
    // Finder only applies InfoPlist.strings names when the bundle filename
    // matches the default product name. Keep technical target names inside.
    let bundle_name: String = product_name
        .chars()
        .map(|ch| if matches!(ch, '/' | ':') { '-' } else { ch })
        .collect();
    let app_name = format!("{bundle_name}.app");
    fs::create_dir_all(output_dir)?;
    remove_renamed_macos_app_bundles(output_dir, &app_name, bundle_id)?;

    let app_bundle = output_dir.join(&app_name);
    let contents_dir = app_bundle.join("Contents");
    let macos_exec_dir = contents_dir.join("MacOS");
    let resources_dir = contents_dir.join("Resources");
    let frameworks_dir = contents_dir.join("Frameworks");

    let _ = fs::remove_dir_all(&app_bundle);
    fs::create_dir_all(&macos_exec_dir)?;
    fs::create_dir_all(&resources_dir)?;

    let executable_path = &linked.executable;
    let executable_name = executable_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Invalid executable name: {}", executable_path.display()))?;
    let exe_dst = macos_exec_dir.join(executable_name);
    fs::copy(executable_path, &exe_dst)?;

    apple::install_resource_bundles(macos_dir, &linked.bin_dir, host_target, &resources_dir)?;

    // Copy frameworks and dylibs into Contents/Frameworks
    for entry in fs::read_dir(&linked.linked_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().map(|e| e == "framework").unwrap_or(false) {
            fs::create_dir_all(&frameworks_dir)?;
            let dest = frameworks_dir.join(path.file_name().unwrap());
            apple::copy_dir_recursive(&path, &dest)?;
        }
        if path.extension().map(|e| e == "dylib").unwrap_or(false) {
            fs::create_dir_all(&frameworks_dir)?;
            let dest = frameworks_dir.join(path.file_name().unwrap());
            fs::copy(&path, &dest)?;
        }
    }

    copy_info_plist_localizations(macos_dir, &resources_dir)?;

    generate_macos_info_plist(
        macos_dir,
        &contents_dir,
        product_name,
        product_version,
        bundle_id,
        deployment_target,
        executable_name,
        info_plist_path,
        hide_dock_icon,
        declared_arch,
    )?;

    Ok(app_bundle)
}

/// Remove what this app left under an earlier name. Other apps build into the same folder.
fn remove_renamed_macos_app_bundles(
    output_dir: &Path,
    current_app_name: &str,
    bundle_id: &str,
) -> Result<()> {
    let Ok(entries) = fs::read_dir(output_dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.ends_with(".app") || name == current_app_name {
            continue;
        }
        let info = path.join("Contents/Info.plist");
        let id = spm::read_package_info_defaults(&info)
            .ok()
            .and_then(|info| info.bundle_id);
        if id.as_deref() != Some(bundle_id) {
            continue;
        }
        fs::remove_dir_all(&path)
            .with_context(|| format!("Failed to remove stale app bundle {}", path.display()))?;
        println!("  Removed stale macOS app bundle → {}", path.display());
    }
    Ok(())
}

/// Put the full-bleed chrome tile in the running .app so sidebar / Settings
/// do not pick the 16pt Dock slot from `applicationIconImage`.
fn stage_host_chrome_into_app(project_root: &Path, app_bundle: &Path) -> Result<()> {
    let source = project_root.join("AppIcon.png");
    if !source.exists() {
        return Ok(());
    }
    crate::r#gen::icons::write_host_chrome_icon(
        &source,
        &app_bundle.join("Contents").join("Resources"),
    )
}

fn copy_info_plist_localizations(source_root: &Path, resources_dir: &Path) -> Result<()> {
    for entry in fs::read_dir(source_root)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".lproj") {
            continue;
        }
        let src_strings = path.join("InfoPlist.strings");
        if !src_strings.exists() {
            continue;
        }
        let dest_dir = resources_dir.join(name);
        fs::create_dir_all(&dest_dir)?;
        let dest_strings = dest_dir.join("InfoPlist.strings");
        fs::copy(&src_strings, &dest_strings).with_context(|| {
            format!(
                "Failed to copy InfoPlist.strings from {} to {}",
                src_strings.display(),
                dest_strings.display()
            )
        })?;
    }
    Ok(())
}

fn create_dmg(
    app_path: &Path,
    project_root: &Path,
    stem: Option<String>,
    background: Option<&str>,
) -> Result<PathBuf> {
    let app_name = app_path
        .file_stem()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Invalid app bundle name: {}", app_path.display()))?;
    let app_bundle_name = app_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Invalid app bundle path: {}", app_path.display()))?;
    let dmg_output_dir = project_root.join("dist").join("macos");
    fs::create_dir_all(&dmg_output_dir).with_context(|| {
        format!(
            "Failed to create macOS distribution directory: {}",
            dmg_output_dir.display()
        )
    })?;
    let dmg_path = dmg_output_dir.join(format!("{}.dmg", stem.as_deref().unwrap_or(app_name)));
    super::remove_stale_artifacts(&dmg_path)?;

    if dmg_path.exists() {
        fs::remove_file(&dmg_path)
            .with_context(|| format!("Failed to remove existing {}", dmg_path.display()))?;
    }

    println!("  Packaging DMG...");
    let temp_dir = tempfile::tempdir().context("Failed to create temporary directory for DMG")?;
    let stage_dir = temp_dir.path().join("stage");
    fs::create_dir_all(&stage_dir)?;
    let staged_app = stage_dir.join(app_bundle_name);
    apple::copy_dir_recursive(app_path, &staged_app)?;

    // Create Applications symlink for drag-to-install
    let apps_link = stage_dir.join("Applications");
    if apps_link.exists() {
        fs::remove_file(&apps_link).context("Failed to remove existing Applications link")?;
    }
    // DMG staging only ever runs on macOS at runtime (hdiutil below). Gate the
    // unix-only symlink so the crate still compiles for Windows hosts.
    #[cfg(unix)]
    std::os::unix::fs::symlink("/Applications", &apps_link)
        .context("Failed to create /Applications symlink in DMG staging directory")?;

    // Verify symlink was created
    if !apps_link.exists() || apps_link.read_link().is_err() {
        eprintln!(
            "  {} Applications symlink verification failed",
            "Warning:".yellow()
        );
    } else {
        println!("  {} Created Applications symlink", "✓".green());
    }
    let background_name = stage_dmg_background(&stage_dir, project_root, background)?;

    let rw_dmg_path = temp_dir.path().join(format!("{app_name}-rw.dmg"));
    let status = Command::new("hdiutil")
        .arg("create")
        .arg("-quiet")
        .arg("-volname")
        .arg(app_name)
        .arg("-srcfolder")
        .arg(&stage_dir)
        .arg("-ov")
        .arg("-format")
        .arg("UDRW")
        .arg(&rw_dmg_path)
        .status()
        .context("Failed to execute hdiutil create for temporary DMG")?;
    if !status.success() {
        anyhow::bail!("Failed to create temporary writable DMG");
    }

    // Mounted only to stamp the window layout into the volume; the alias to
    // the background needs the volume's and the file's creation dates.
    let attach = Command::new("hdiutil")
        .arg("attach")
        .arg("-plist")
        .arg("-nobrowse")
        .arg(&rw_dmg_path)
        .arg("-readwrite")
        .arg("-noverify")
        .arg("-noautoopen")
        .output()
        .context("Failed to mount temporary DMG")?;
    if !attach.status.success() {
        anyhow::bail!("Failed to mount temporary DMG");
    }
    let mount_point = attached_mount_point(&attach.stdout)?;

    let layout = ds_store::write(
        &mount_point,
        &ds_store::DmgLayout {
            volume_name: app_name,
            app_bundle_name,
            app_position: DMG_APP_POSITION,
            applications_position: DMG_APPLICATIONS_POSITION,
            window_size: DMG_WINDOW_SIZE,
            background_name: &background_name,
        },
    );
    // Detach even when the layout failed, so no image stays mounted.
    detach_mount(&mount_point)?;
    layout?;

    let converted_base = temp_dir.path().join("release");
    let convert_status = Command::new("hdiutil")
        .arg("convert")
        .arg("-quiet")
        .arg(&rw_dmg_path)
        .arg("-ov")
        .arg("-format")
        .arg("UDZO")
        .arg("-o")
        .arg(&converted_base)
        .status()
        .context("Failed to convert DMG to compressed format")?;
    if !convert_status.success() {
        anyhow::bail!("Failed to convert DMG to compressed format");
    }
    let converted_dmg = converted_base.with_extension("dmg");
    if !converted_dmg.exists() {
        return Err(anyhow!(
            "Converted DMG not found at expected path: {}",
            converted_dmg.display()
        ));
    }
    fs::rename(&converted_dmg, &dmg_path)
        .with_context(|| format!("Failed to move DMG to {}", dmg_path.display()))?;

    println!("  {} DMG → {}", "✓".green(), dmg_path.display());
    Ok(dmg_path)
}

fn create_update_zip(
    app_path: &Path,
    project_root: &Path,
    product_version: &str,
) -> Result<PathBuf> {
    let app_name = app_path
        .file_stem()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Invalid app bundle name: {}", app_path.display()))?;
    let output_dir = project_root.join("dist").join("macos");
    fs::create_dir_all(&output_dir).with_context(|| {
        format!(
            "Failed to create macOS distribution directory: {}",
            output_dir.display()
        )
    })?;

    let zip_path = output_dir.join(format!("{app_name}-{product_version}-macos.zip"));
    if zip_path.exists() {
        fs::remove_file(&zip_path)
            .with_context(|| format!("Failed to remove existing {}", zip_path.display()))?;
    }

    println!("  Packaging macOS update ZIP...");
    let parent_dir = app_path.parent().ok_or_else(|| {
        anyhow!(
            "Failed to determine app bundle parent directory for {}",
            app_path.display()
        )
    })?;
    let app_bundle_name = app_path.file_name().ok_or_else(|| {
        anyhow!(
            "Failed to determine app bundle name for {}",
            app_path.display()
        )
    })?;
    let status = Command::new("/usr/bin/ditto")
        .current_dir(parent_dir)
        .args(["-c", "-k", "--sequesterRsrc", "--keepParent"])
        .arg(app_bundle_name)
        .arg(&zip_path)
        .status()
        .context("Failed to execute ditto for macOS update ZIP")?;
    if !status.success() {
        anyhow::bail!("Failed to package macOS update ZIP");
    }

    println!("  {} Update ZIP → {}", "✓".green(), zip_path.display());
    Ok(zip_path)
}

/// Install window content size, in points. The background fills it exactly.
const DMG_WINDOW_SIZE: (u32, u32) = (660, 400);
/// Icon centres, in points, matching the arrow in [`DMG_DEFAULT_BACKGROUND`].
const DMG_APP_POSITION: (u32, u32) = (180, 190);
const DMG_APPLICATIONS_POSITION: (u32, u32) = (480, 190);

/// The built-in background: a quiet floor and an arrow from the app to the
/// Applications link. No text, so it needs no localization.
const DMG_DEFAULT_BACKGROUND: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="660" height="400" viewBox="0 0 660 400">
  <rect width="660" height="400" fill="#F5F6F8"/>
  <g fill="none" stroke="#A3ABB6" stroke-width="6" stroke-linecap="round" stroke-linejoin="round">
    <path d="M270 190 H384"/>
    <path d="M362 168 L390 190 L362 212"/>
  </g>
</svg>"##;

/// Put the window background in the staged volume's hidden `.background`
/// folder and return its file name there. With a Retina representation the
/// two scales are joined into one TIFF so Finder picks the sharp one.
fn stage_dmg_background(
    stage_dir: &Path,
    project_root: &Path,
    custom: Option<&str>,
) -> Result<String> {
    let dir = stage_dir.join(".background");
    fs::create_dir_all(&dir)?;
    let one_x = dir.join("background.png");
    let two_x = dir.join("background@2x.png");

    let has_two_x = match custom {
        Some(relative) => {
            let source = project_root.join(relative);
            fs::copy(&source, &one_x).with_context(|| {
                format!("Failed to read macos.dmg.background {}", source.display())
            })?;
            let retina = source.with_file_name(format!(
                "{}@2x.{}",
                source
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("background"),
                source.extension().and_then(|s| s.to_str()).unwrap_or("png"),
            ));
            retina.is_file() && fs::copy(&retina, &two_x).is_ok()
        }
        None => {
            fs::write(&one_x, render_dmg_background(1)?)?;
            fs::write(&two_x, render_dmg_background(2)?)?;
            true
        }
    };
    if !has_two_x {
        return Ok("background.png".to_string());
    }

    let tiff = dir.join("background.tiff");
    let status = Command::new("tiffutil")
        .arg("-cathidpicheck")
        .arg(&one_x)
        .arg(&two_x)
        .arg("-out")
        .arg(&tiff)
        .output()
        .context("Failed to execute tiffutil for the DMG background")?;
    if !status.status.success() {
        let _ = fs::remove_file(&two_x);
        return Ok("background.png".to_string());
    }
    fs::remove_file(&one_x)?;
    fs::remove_file(&two_x)?;
    Ok("background.tiff".to_string())
}

fn render_dmg_background(scale: u32) -> Result<Vec<u8>> {
    let tree = usvg::Tree::from_str(DMG_DEFAULT_BACKGROUND, &usvg::Options::default())
        .context("Failed to parse the DMG background")?;
    let (width, height) = DMG_WINDOW_SIZE;
    let mut pixmap = tiny_skia::Pixmap::new(width * scale, height * scale)
        .ok_or_else(|| anyhow!("Failed to allocate the DMG background"))?;
    let scale = scale as f32;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .context("Failed to encode the DMG background")
}

/// The mount point `hdiutil attach -plist` reports for the image's volume.
fn attached_mount_point(plist_bytes: &[u8]) -> Result<PathBuf> {
    let value = plist::Value::from_reader_xml(plist_bytes)
        .context("Failed to parse hdiutil attach output")?;
    value
        .as_dictionary()
        .and_then(|root| root.get("system-entities"))
        .and_then(|entities| entities.as_array())
        .into_iter()
        .flatten()
        .filter_map(|entity| entity.as_dictionary()?.get("mount-point")?.as_string())
        .map(PathBuf::from)
        .next()
        .ok_or_else(|| anyhow!("hdiutil attach reported no mount point"))
}

fn detach_mount(mount_point: &Path) -> Result<()> {
    for _ in 0..5 {
        let status = Command::new("hdiutil")
            .arg("detach")
            .arg("-quiet")
            .arg(mount_point)
            .status()
            .context("Failed to execute hdiutil detach")?;
        if status.success() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(400));
    }

    let force_status = Command::new("hdiutil")
        .arg("detach")
        .arg("-quiet")
        .arg("-force")
        .arg(mount_point)
        .status()
        .context("Failed to execute forced hdiutil detach")?;
    if !force_status.success() {
        anyhow::bail!("Failed to detach mounted DMG volume");
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn generate_macos_info_plist(
    package_dir: &Path,
    contents_dir: &Path,
    product_name: &str,
    product_version: &str,
    bundle_id: &str,
    deployment_target: &str,
    executable_name: &str,
    info_plist_path: Option<&PathBuf>,
    hide_dock_icon: bool,
    declared_arch: Option<&str>,
) -> Result<()> {
    let mut info: std::collections::HashMap<String, plist::Value> =
        std::collections::HashMap::new();

    info.insert("CFBundleInfoDictionaryVersion".into(), "6.0".into());
    info.insert("CFBundleDevelopmentRegion".into(), "en".into());
    let os_version = crate::platform::app_version::os_package_version(product_version)?;
    info.insert(
        "CFBundleVersion".into(),
        os_version.build.to_string().into(),
    );
    info.insert(
        "CFBundleShortVersionString".into(),
        os_version.marketing.clone().into(),
    );
    info.insert("CFBundleIdentifier".into(), bundle_id.to_string().into());
    info.insert("CFBundleName".into(), product_name.to_string().into());
    info.insert(
        "CFBundleDisplayName".into(),
        product_name.to_string().into(),
    );
    info.insert(
        "CFBundleExecutable".into(),
        executable_name.to_string().into(),
    );
    info.insert("CFBundlePackageType".into(), "APPL".into());
    info.insert(
        "CFBundleSupportedPlatforms".into(),
        plist::Value::Array(vec!["MacOSX".into()]),
    );
    info.insert(
        "LSMinimumSystemVersion".into(),
        deployment_target.to_string().into(),
    );
    info.insert("NSHighResolutionCapable".into(), true.into());

    if let Some(plist_path) = info_plist_path {
        let full_path = if plist_path.is_absolute() {
            plist_path.clone()
        } else {
            package_dir.join(plist_path)
        };
        if full_path.exists() {
            let custom: plist::Dictionary = plist::from_file(&full_path)
                .map_err(|e| anyhow!("Failed to parse Info.plist: {}", e))?;
            for (key, value) in custom {
                info.insert(key, value);
            }
        }
    }

    info.insert(
        "CFBundleVersion".into(),
        os_version.build.to_string().into(),
    );
    info.insert(
        "CFBundleShortVersionString".into(),
        os_version.marketing.into(),
    );
    info.insert("CFBundleIdentifier".into(), bundle_id.to_string().into());
    info.insert("CFBundleName".into(), product_name.to_string().into());
    info.insert(
        "CFBundleDisplayName".into(),
        product_name.to_string().into(),
    );
    info.insert(
        "CFBundleExecutable".into(),
        executable_name.to_string().into(),
    );
    info.insert(
        "LSMinimumSystemVersion".into(),
        deployment_target.to_string().into(),
    );
    // The marketing string drops a prerelease suffix; the Runner's version
    // check needs the whole `0.31.0-preview.1`.
    info.insert(
        "LingXiaProductVersion".into(),
        product_version.trim().to_string().into(),
    );

    // Tray-exclusive apps run as a menu-bar agent with no dock icon.
    // Setting this statically avoids the dock-icon flash a runtime activation-policy
    // switch would cause.
    if hide_dock_icon {
        info.insert("LSUIElement".into(), true.into());
    }
    if let Some(arch) = declared_arch {
        info.insert(DECLARED_ARCH_PLIST_KEY.into(), arch.into());
    }

    let info_plist_path = contents_dir.join("Info.plist");
    let dict: plist::Dictionary = info.into_iter().collect();
    plist::to_file_xml(info_plist_path, &dict).context("Failed to write Info.plist")?;

    Ok(())
}

pub fn app_bundle_executable(app_path: &Path) -> Result<PathBuf> {
    let info_plist_path = app_path.join("Contents").join("Info.plist");
    let info: plist::Dictionary =
        plist::from_file(&info_plist_path).context("Failed to read Info.plist")?;
    let Some(plist::Value::String(name)) = info.get("CFBundleExecutable") else {
        return Err(anyhow!("CFBundleExecutable not found in Info.plist"));
    };
    Ok(app_path.join("Contents").join("MacOS").join(name))
}

/// Resolve the macOS Swift Package directory.
///
/// Expects Package.swift in:
/// - `{projectRoot}/macos/`
/// - `{projectRoot}/ios/` (shared codebase fallback)
pub(crate) fn resolve_macos_dir(
    project_root: &Path,
    _macos_config: Option<&MacosConfig>,
) -> Result<PathBuf> {
    spm::resolve_apple_swift_package_dir(project_root, "macos", Some("ios"), "macOS")
}

/// Generate macOS app icons
///
/// # Arguments
/// * `project_root` - Project root directory
/// * `source_icon` - Path to source icon image
/// * `macos_config` - Optional macOS configuration from lingxia.config.json
/// * `app_project_name` - Optional app project name (used for SwiftPM target inference)
pub fn generate_icons(
    project_root: &Path,
    source_icon: &Path,
    macos_config: Option<&crate::config::MacosConfig>,
    app_project_name: Option<&str>,
) -> Result<()> {
    let macos_dir = resolve_macos_dir(project_root, macos_config)?;
    let resources_dir = get_resources_dir(&macos_dir, macos_config, app_project_name)?;
    let normalized_icon = build_macos_icon_source(source_icon)?;
    crate::appicon::generate_macos_icons(normalized_icon.path(), &resources_dir)?;
    // The Dock catalog gets the Apple-grid plate. Sidebar / Settings need the
    // full-bleed source so a 16pt tile matches lxapp artwork.
    crate::r#gen::icons::write_host_chrome_icon(source_icon, &resources_dir)
}

/// Get the resources directory path for a macOS Swift Package
pub fn get_resources_dir(
    macos_dir: &Path,
    macos_config: Option<&crate::config::MacosConfig>,
    app_project_name: Option<&str>,
) -> Result<PathBuf> {
    apple::resolve_swiftpm_resources_dir(
        macos_dir,
        macos_config.and_then(|c| c.target_name.as_deref()),
        app_project_name,
        "macos",
    )
}

pub(crate) fn build_macos_icon_source(source_icon: &Path) -> Result<tempfile::NamedTempFile> {
    if !source_icon.exists() {
        anyhow::bail!("Source icon not found: {:?}", source_icon);
    }

    let img = image::open(source_icon).context("Failed to open source image")?;
    let (width, height) = img.dimensions();
    let canvas_size = width.max(height).max(1);

    let source_visual_ratio = estimate_nontransparent_bounds_ratio(&img);
    // A source already on the grid passes through at scale 1.
    let content_scale = (crate::appicon::DOCK_PLATE_RATIO / source_visual_ratio).clamp(0.60, 1.0);

    let icon_size = (canvas_size as f32 * content_scale).round().max(1.0) as u32;
    let offset = (canvas_size - icon_size) / 2;
    let mut resized = img
        .resize_exact(icon_size, icon_size, FilterType::Lanczos3)
        .to_rgba8();
    apply_rounded_corner_mask(
        &mut resized,
        icon_size as f32 * crate::appicon::DOCK_PLATE_CORNER_RATIO,
    );

    let mut canvas = image::RgbaImage::new(canvas_size, canvas_size);
    image::imageops::overlay(&mut canvas, &resized, offset as i64, offset as i64);
    let normalized = DynamicImage::ImageRgba8(canvas);

    let temp = tempfile::Builder::new()
        .prefix("lingxia-macos-icon-")
        .suffix(".png")
        .tempfile()
        .context("Failed to create temporary file for macOS icon generation")?;
    normalized
        .save_with_format(temp.path(), ImageFormat::Png)
        .context("Failed to write temporary normalized macOS icon")?;
    Ok(temp)
}

fn estimate_nontransparent_bounds_ratio(img: &DynamicImage) -> f32 {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    const ALPHA_THRESHOLD: u8 = 12;
    for y in 0..h {
        for x in 0..w {
            let a = rgba.get_pixel(x, y).0[3];
            if a <= ALPHA_THRESHOLD {
                continue;
            }
            found = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }

    if !found {
        return 1.0;
    }

    let bw = (max_x - min_x + 1) as f32 / w as f32;
    let bh = (max_y - min_y + 1) as f32 / h as f32;
    bw.max(bh).clamp(0.01, 1.0)
}

fn apply_rounded_corner_mask(img: &mut image::RgbaImage, radius: f32) {
    let (w, h) = img.dimensions();
    let r = radius.clamp(1.0, (w.min(h) as f32) * 0.5);
    let left = r;
    let top = r;
    let right = (w as f32) - r;
    let bottom = (h as f32) - r;

    for y in 0..h {
        for x in 0..w {
            let xf = x as f32 + 0.5;
            let yf = y as f32 + 0.5;
            let cx = if xf < left {
                left
            } else if xf > right {
                right
            } else {
                xf
            };
            let cy = if yf < top {
                top
            } else if yf > bottom {
                bottom
            } else {
                yf
            };

            let dx = xf - cx;
            let dy = yf - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r - 1.0 {
                continue;
            }

            let px = img.get_pixel_mut(x, y);
            if dist >= r {
                px.0[3] = 0;
                continue;
            }

            let edge_alpha = ((r - dist) * 255.0).clamp(0.0, 255.0) as u8;
            let current_alpha = px.0[3];
            px.0[3] = ((current_alpha as u16 * edge_alpha as u16) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires the macOS Swift toolchain and both architecture SDKs"]
    fn swift_builds_keep_architecture_caches_separate() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let macos = root.join("macos");
        fs::create_dir_all(macos.join("Sources/CacheProbe/Resources")).unwrap();
        fs::write(
            macos.join("Package.swift"),
            r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(name: "CacheProbe", platforms: [.macOS(.v12)], targets: [
    .executableTarget(name: "CacheProbe", resources: [.copy("Resources")])
])
"#,
        )
        .unwrap();
        fs::write(
            macos.join("Sources/CacheProbe/main.swift"),
            "print(\"probe\")\n",
        )
        .unwrap();
        let platform = MacosPlatform::new();
        let mut bins = std::collections::BTreeMap::new();
        // Alternate targets twice, changing a bundled resource between builds.
        for (i, arch) in ["arm64", "x86_64", "arm64", "x86_64"].iter().enumerate() {
            let version = i.to_string();
            fs::write(
                macos.join("Sources/CacheProbe/Resources/version.txt"),
                &version,
            )
            .unwrap();
            let bin = platform
                .swift_build_and_get_bin_dir(
                    &macos,
                    &root,
                    BuildProfile::Release,
                    arch,
                    "12.0",
                    &[],
                    "1",
                )
                .unwrap();
            let output = Command::new("lipo")
                .arg("-archs")
                .arg(bin.join("CacheProbe"))
                .output()
                .unwrap();
            assert!(output.status.success());
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), *arch);
            assert_eq!(
                fs::read_to_string(bin.join("CacheProbe_CacheProbe.bundle/Resources/version.txt"))
                    .unwrap(),
                version
            );
            bins.insert(*arch, bin);
        }
        // Native relinking must not invalidate the other architecture's output.
        fs::remove_dir_all(MacosPlatform::swift_scratch_dir(&macos, "arm64")).unwrap();
        assert!(!bins["arm64"].exists());
        assert!(bins["x86_64"].join("CacheProbe").is_file());
    }

    fn executable(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, "stub").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    #[test]
    fn executable_selection_rejects_ambiguity_and_invalid_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let platform = MacosPlatform::new();
        let app = executable(dir.path(), "Technical");
        assert_eq!(
            platform
                .find_executable_in_bin_dir(dir.path(), &[], None)
                .unwrap(),
            app
        );
        assert!(
            platform
                .find_executable_in_bin_dir(dir.path(), &[], Some("missing"))
                .is_err()
        );
        executable(dir.path(), "Helper");
        assert!(
            platform
                .find_executable_in_bin_dir(dir.path(), &[], None)
                .unwrap_err()
                .to_string()
                .contains("macos.executableName")
        );
        assert_eq!(
            platform
                .find_executable_in_bin_dir(dir.path(), &[], Some("Technical"))
                .unwrap(),
            app
        );
    }

    #[test]
    fn packaged_builds_follow_the_declared_arch() {
        assert_eq!(
            resolve_macos_archs(None, Some("arm64"), "x86_64").unwrap(),
            ["arm64"]
        );
        assert_eq!(
            resolve_macos_archs(None, Some("universal"), "x86_64").unwrap(),
            ["arm64", "x86_64"]
        );
        assert_eq!(
            resolve_macos_archs(None, None, "x86_64").unwrap(),
            ["x86_64"]
        );
        assert_eq!(
            resolve_macos_archs(Some("x86_64"), Some("universal"), "arm64").unwrap(),
            ["x86_64"]
        );
        assert!(resolve_macos_archs(Some("i386"), None, "arm64").is_err());
    }

    #[test]
    fn bundle_and_localizations_use_product_name_but_keep_executable() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let exe = executable(&bin, "Technical");
        let bundle = create_macos_app_bundle(
            &dir.path().join("output"),
            dir.path(),
            &LinkedOutputs {
                bin_dir: bin.clone(),
                linked_dir: bin.clone(),
                executable: exe,
            },
            "Technical",
            "Product Display",
            "1.2.3",
            "com.example.product",
            "12.0",
            None,
            false,
            Some("universal"),
        )
        .unwrap();
        assert_eq!(bundle.file_name().unwrap(), "Product Display.app");
        let info: plist::Dictionary = plist::from_file(bundle.join("Contents/Info.plist")).unwrap();
        assert_eq!(info["CFBundleName"].as_string(), Some("Product Display"));
        assert_eq!(
            info["CFBundleDisplayName"].as_string(),
            Some("Product Display")
        );
        assert_eq!(info["CFBundleExecutable"].as_string(), Some("Technical"));
        assert_eq!(info[DECLARED_ARCH_PLIST_KEY].as_string(), Some("universal"));
        let names = std::collections::BTreeMap::from([("zh-CN".into(), "产品名称".into())]);
        crate::product_i18n::write_apple_product_name_strings(
            &bundle.join("Contents/Resources"),
            crate::host_identity::ProductName {
                default: "Product Display",
                translations: &names,
            },
        )
        .unwrap();
        let localized =
            fs::read_to_string(bundle.join("Contents/Resources/zh-Hans.lproj/InfoPlist.strings"))
                .unwrap();
        assert!(localized.contains("产品名称"));
        assert!(bundle.join("Contents/MacOS/Technical").is_file());
    }

    #[test]
    fn a_build_replaces_its_own_app_and_leaves_the_others_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let exe = executable(&bin, "App");
        let output = dir.path().join("output");
        let build = |name: &str, id: &str| {
            create_macos_app_bundle(
                &output,
                dir.path(),
                &LinkedOutputs {
                    bin_dir: bin.clone(),
                    linked_dir: bin.clone(),
                    executable: exe.clone(),
                },
                "App",
                name,
                "1.2.3",
                id,
                "12.0",
                None,
                false,
                None,
            )
            .unwrap()
        };
        let other = build("Other", "com.example.other");
        let unknown = output.join("Unknown.app");
        fs::create_dir(&unknown).unwrap();
        let old = build("Old Name", "com.example.product");
        let renamed = build("New Name", "com.example.product");
        assert!(!old.exists(), "the app under its old name goes");
        assert!(renamed.join("Contents/Info.plist").is_file());
        assert!(other.join("Contents/MacOS/App").is_file());
        assert!(unknown.is_dir(), "a bundle that names no app stays");
    }
}

#[cfg(test)]
mod dock_icon_tests {
    use super::*;

    fn plate_width(path: &Path) -> u32 {
        let img = image::open(path).unwrap().to_rgba8();
        let row = img.height() / 2;
        (0..img.width())
            .filter(|&x| img.get_pixel(x, row).0[3] > 12)
            .count() as u32
    }

    fn write_source(dir: &Path, body: u32) -> PathBuf {
        let mut canvas = image::RgbaImage::new(1024, 1024);
        let offset = (1024 - body) / 2;
        for y in offset..offset + body {
            for x in offset..offset + body {
                canvas.put_pixel(x, y, image::Rgba([20, 110, 240, 255]));
            }
        }
        let path = dir.join(format!("icon-{body}.png"));
        canvas.save(&path).unwrap();
        path
    }

    #[test]
    fn dock_icons_use_the_apple_grid_plate() {
        let temp = tempfile::tempdir().unwrap();
        // Full-bleed art shrinks onto the 824 px plate neighbouring apps use.
        let full_bleed = build_macos_icon_source(&write_source(temp.path(), 1024)).unwrap();
        assert!((822..=826).contains(&plate_width(full_bleed.path())));
        // Art already on the grid passes through rather than shrinking again.
        let gridded = build_macos_icon_source(&write_source(temp.path(), 824)).unwrap();
        assert!((822..=826).contains(&plate_width(gridded.path())));
    }
}

#[cfg(test)]
mod dmg_tests {
    use super::*;

    #[test]
    fn mount_point_comes_from_the_entity_that_has_one() {
        let output = br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>system-entities</key><array>
  <dict><key>dev-entry</key><string>/dev/disk4</string></dict>
  <dict><key>dev-entry</key><string>/dev/disk4s1</string>
        <key>mount-point</key><string>/Volumes/MyApp 1</string></dict>
</array></dict></plist>"#;
        assert_eq!(
            attached_mount_point(output).unwrap(),
            PathBuf::from("/Volumes/MyApp 1")
        );
    }

    #[test]
    fn default_background_renders_at_both_scales() {
        for scale in [1, 2] {
            let png = image::load_from_memory(&render_dmg_background(scale).unwrap()).unwrap();
            assert_eq!(png.dimensions(), (660 * scale, 400 * scale));
        }
    }
}

#[cfg(test)]
mod info_plist_tests {
    use super::*;

    #[test]
    fn a_preview_keeps_its_whole_version_beside_the_marketing_string() {
        let temp = tempfile::tempdir().unwrap();
        let contents = temp.path().join("Contents");
        fs::create_dir_all(&contents).unwrap();
        generate_macos_info_plist(
            temp.path(),
            &contents,
            "Runner",
            "0.31.0-preview.1",
            "app.lingxia.runner",
            "14.0",
            "Runner",
            None,
            false,
            None,
        )
        .unwrap();
        let info: plist::Dictionary = plist::from_file(contents.join("Info.plist")).unwrap();
        let text = |key: &str| info.get(key).and_then(plist::Value::as_string);
        assert_eq!(text("CFBundleShortVersionString"), Some("0.31.0"));
        assert_eq!(text("LingXiaProductVersion"), Some("0.31.0-preview.1"));
    }
}
