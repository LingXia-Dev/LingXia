//! iOS platform implementation.
//!
//! Builds, signs, and deploys iOS applications using Swift Package Manager.

use super::apple::{self, IOS_TARGET};
use super::spm;
use super::{
    BuildArtifacts, BuildConfig, BuildProfile, Device, InstallConfig, Platform, RunConfig,
    resolve_cargo_target_dir, resolve_lingxia_target_dir,
};
use crate::config::{AppEnv, IosConfig, LingXiaConfig};
use crate::permission_cache::{DEFAULT_MAX_AGE_SECONDS, PermissionCache, PermissionPlatform};
use anyhow::{Context, Result, anyhow, bail};
use colored::Colorize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

#[cfg(target_os = "macos")]
pub(crate) mod dialog_operator;
mod doctor;
pub use doctor::doctor_checks;

/// iOS platform implementation
pub struct IosPlatform;

/// An app as it was signed and installed.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct InstalledIosApp {
    pub bundle_id: String,
    /// The team that signed it.
    pub team_id: Option<String>,
    /// The CoreDevice identifier of the phone.
    pub device_identifier: String,
}

impl IosPlatform {
    /// Create a new iOS platform instance
    pub fn new() -> Self {
        Self
    }

    /// Resolve the iOS-specific section of the project config, if any.
    fn ios_config<'a>(&self, config: &'a BuildConfig) -> Option<&'a IosConfig> {
        config.lingxia_config.as_ref().and_then(|c| c.ios.as_ref())
    }

    /// Build Rust static library for iOS
    ///
    /// - `project_root`: Where to find the Rust library (e.g., examples/)
    /// - output is always under `{project_root}/target`
    /// - `ios_config`: iOS configuration for deployment target
    fn do_build_rust_library(
        &self,
        project_root: &Path,
        config: &BuildConfig,
        ios_config: Option<&IosConfig>,
    ) -> Result<PathBuf> {
        let profile_dir = config.profile.as_str();
        let cargo_target_dir = resolve_cargo_target_dir(project_root);

        if config.lingxia_config.is_none() {
            return Ok(cargo_target_dir
                .join(IOS_TARGET)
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

        // Get deployment target from config
        let deployment_target = ios_config.and_then(|c| c.deployment_target.as_deref());

        apple::build_rust_staticlib(config, &rust_lib_dir, IOS_TARGET, deployment_target)
    }

    /// Build Swift Package (library only, for dependency compilation)
    fn swift_build(
        &self,
        ios_dir: &Path,
        project_root: &Path,
        profile: BuildProfile,
        native_features: &[String],
    ) -> Result<()> {
        println!("{}", "Building Swift Package...".cyan());

        // Get the iOS SDK path using xcrun
        let sdk_path = get_ios_sdk_path()?;

        let is_release = matches!(profile, BuildProfile::Release);
        let build_config = if is_release { "release" } else { "debug" };
        let cargo_target_dir = resolve_cargo_target_dir(project_root);

        // Note: We intentionally don't set SDKROOT as it would affect manifest compilation.
        // The --sdk flag is sufficient for cross-compilation to iOS.
        let mut cmd = Command::new("swift");
        cmd.current_dir(ios_dir)
            .env("LINGXIA_PROJECT_ROOT", project_root)
            .env("LINGXIA_CARGO_TARGET_DIR", &cargo_target_dir)
            .env("LINGXIA_BUILD_CONFIG", build_config)
            .env("LINGXIA_NATIVE_FEATURES", native_features.join(","))
            .env(
                "LINGXIA_WEBVIEW",
                super::apple::swift_webview(true, native_features),
            )
            // Clear any existing SDKROOT to ensure manifest compiles correctly
            .env_remove("SDKROOT")
            .args([
                "build",
                "--disable-sandbox",
                "--triple",
                "arm64-apple-ios",
                "--sdk",
                &sdk_path,
            ]);
        cmd.args(super::apple::SWIFT_BUILD_SYSTEM);

        if is_release {
            cmd.arg("-c").arg("release");
        }

        let status = cmd.status().context("Failed to execute swift build")?;

        if !status.success() {
            return Err(anyhow!("Swift build failed"));
        }

        println!("  {} Swift build complete", "✓".green());
        Ok(())
    }

    /// Create .app bundle using the AppBundler
    fn create_app_bundle(
        &self,
        ios_dir: &Path,
        project_root: &Path,
        config: &BuildConfig,
        ios_config: Option<&IosConfig>,
    ) -> Result<PathBuf> {
        use apple::app_bundle::{AppBundleConfig, AppBundler};

        // Get bundle ID and other config. Apply env package suffixes
        // here without touching the source Info.plist on disk.
        let base_bundle_id = if let Some(host) = config.lingxia_config.as_ref() {
            host.resolved_package_id("ios")?
        } else {
            "com.example.app".to_string()
        };
        let bundle_id = match config.resolved_env.effective_package_id_suffix() {
            Some(suffix) => format!("{base_bundle_id}{suffix}"),
            None => base_bundle_id,
        };

        let app_config = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.app.as_ref())
            .ok_or_else(|| {
                anyhow!(
                    "Missing app config in lingxia.config.json. \
                     iOS bundle build requires app.projectName and app.productName."
                )
            })?;
        let app_name = app_config.product_name.clone();
        let bundle_name = app_config.project_name.clone();
        let swift_product_name = apple::resolve_swiftpm_target_name(
            ios_dir,
            ios_config.and_then(|c| c.target_name.as_deref()),
            Some(app_config.project_name.as_str()),
            "ios",
        )?;

        let deployment_target = ios_config
            .and_then(|c| c.deployment_target.clone())
            .unwrap_or_else(|| "17.0".to_string());

        // Look for Info.plist in the package directory
        let info_plist_path = ios_dir.join("Info.plist");
        let info_plist = if info_plist_path.exists() {
            Some(info_plist_path)
        } else {
            None
        };

        let splash = config
            .lingxia_config
            .as_ref()
            .and_then(|c| Some((c.splash.as_ref()?, c.theme.as_ref().and_then(|t| t.id()))))
            .map(|(splash, theme_id)| {
                crate::splash::ResolvedSplash::resolve(&config.project_root, splash, theme_id)
            })
            .transpose()?;
        let dev_bonjour = config.native_features.iter().any(|f| {
            f == "dev-bridge"
                || f.ends_with("/dev-bridge")
                || f == "devtools"
                || f.ends_with("/devtools")
        });

        let bundle_config = AppBundleConfig {
            bundle_id,
            bundle_name,
            app_name,
            swift_product_name,
            deployment_target,
            info_plist_path: info_plist,
            splash_ground: splash.as_ref().map(|s| s.ground().clone()),
            product_version: app_config.product_version.clone(),
            dev_bonjour,
        };

        let app_bundle = AppBundler::create_app_bundle(
            ios_dir,
            project_root,
            &bundle_config,
            matches!(config.profile, BuildProfile::Release),
            &config.native_features,
        )?;
        crate::product_i18n::write_apple_product_name_strings(
            &app_bundle,
            app_config.display_name(),
        )?;
        apple::settings_bundle::write_settings_bundle(
            &app_bundle,
            &app_config.product_version,
            config.resolved_env.version,
        )?;
        crate::product_i18n::declare_apple_localizations(
            &app_bundle.join("Info.plist"),
            &app_config.product_languages(),
        )?;
        if let Some(text) = crate::sdk_text::load(project_root, &app_config.product_languages())? {
            text.write_apple_overlay(&app_bundle)?;
        }
        Ok(app_bundle)
    }

    /// Find the .app bundle in build output.
    ///
    /// Searches in the target directory where AppBundler places the .app.
    /// Sign a copy of the app for the device and install it. Returns the
    /// bundle id the device now has, which signing may have changed.
    pub fn install_app(&self, config: &InstallConfig) -> Result<InstalledIosApp> {
        apple::ensure_macos()?;
        apple::devicectl::DeviceCtl::ensure_available()?;

        let host_config = crate::config::LingXiaConfig::load(&config.project_root).ok();
        let source = if let Some(ref path) = config.artifact_path {
            path.clone()
        } else {
            self.find_app_bundle(&config.project_root, None)?
        };

        if !source.exists() {
            return Err(anyhow!("App not found at: {}", source.display()));
        }

        // Device signing rewrites the bundle, so it works on a copy.
        let staged = stage_app_for_install(&source)?;
        let app_path = staged.app_path.clone();

        let (app_links, web_credentials) =
            associated_hosts_for_install(host_config.as_ref(), &app_path);
        let hosts = apple::capabilities::AssociatedHosts {
            app_links: &app_links,
            web_credentials: &web_credentials,
        };

        let device_identifier = if let Some(device_id) = config.device_id.as_deref() {
            device_id.to_string()
        } else {
            apple::devicectl::DeviceCtl::wait_for_device(30)?.identifier
        };

        // Sign the app before installing
        apple::provisioning::sign_app(&app_path, Some(&device_identifier), hosts)?;
        if !config.quiet {
            println!("Installing {}", describe_app(&app_path, &source));
        }

        if config.reinstall {
            let bundle_id = read_bundle_id(&app_path).ok();
            if let Some(bundle_id) = bundle_id {
                if let Err(err) =
                    apple::devicectl::uninstall_app(&bundle_id, Some(&device_identifier))
                {
                    eprintln!(
                        "{} failed to uninstall {} before install: {}",
                        "Warning:".yellow(),
                        bundle_id,
                        err
                    );
                }
            } else {
                eprintln!(
                    "{} could not resolve iOS bundle id for --reinstall; continuing install",
                    "Warning:".yellow()
                );
            }
        }

        apple::devicectl::install_app(&app_path, Some(&device_identifier))?;
        Ok(InstalledIosApp {
            bundle_id: read_bundle_id(&app_path)?,
            team_id: fs::read(app_path.join("embedded.mobileprovision"))
                .ok()
                .and_then(|profile| apple::signer::extract_team_id_from_profile(&profile).ok()),
            device_identifier,
        })
    }

    pub(crate) fn find_app_bundle(
        &self,
        project_root: &Path,
        _profile: Option<BuildProfile>,
    ) -> Result<PathBuf> {
        let output_dir = resolve_lingxia_target_dir(project_root).join("ios");
        if output_dir.exists() {
            for entry in fs::read_dir(&output_dir)? {
                let path = entry?.path();
                if path.extension().map(|e| e == "app").unwrap_or(false) {
                    return Ok(path);
                }
            }
        }

        Err(anyhow!(
            "No .app bundle found. Build the project first with 'lingxia build --platform ios'"
        ))
    }
}

impl Platform for IosPlatform {
    fn build(&self, config: &BuildConfig) -> Result<BuildArtifacts> {
        // Ensure we're on macOS
        apple::ensure_macos()?;
        apple::ensure_tools()?;

        let ios_config = self.ios_config(config);

        // Resolve iOS project directory
        let ios_dir = resolve_ios_dir(&config.project_root, ios_config)?;

        // SDK/runtime/native artifacts are scoped to this host project.
        let sdk_root = config.project_root.clone();

        println!(
            "{} Building iOS app from {}",
            "[iOS]".cyan(),
            ios_dir.display()
        );

        let bundle_id = if let Some(host) = config.lingxia_config.as_ref() {
            host.resolved_package_id("ios")?
        } else {
            "com.example.app".to_string()
        };
        let granted_entitlements =
            load_cached_apple_entitlements(PermissionPlatform::Ios, &bundle_id);

        if let Err(err) = warn_missing_restricted_apple_entitlements(&granted_entitlements, "iOS") {
            eprintln!("{} {}", "Warning:".yellow(), err);
        }

        let hosts = apple::capabilities::AssociatedHosts {
            app_links: &config.resolved_env.app_link_hosts,
            web_credentials: &config.resolved_env.web_credential_hosts,
        };
        if apple::capabilities::sync_ios_capability_files(&ios_dir, &granted_entitlements, hosts)? {
            println!(
                "{} Synced iOS capability metadata (Info.plist/App.entitlements)",
                "[iOS]".cyan()
            );
        }

        // Build Rust static library + refresh SwiftPM relink stamp.
        // Skipped when the orchestrator already ran Phase 1 via
        // `build_rust_library`.
        if !config.skip_native_build {
            self.do_build_rust_library(&config.project_root, config, ios_config)?;
            if config.lingxia_config.is_some() {
                apple::update_spm_rust_link_stamp(
                    &config.project_root,
                    &sdk_root,
                    IOS_TARGET,
                    config.profile.as_str(),
                )?;
            }
        }

        apple::ensure_sdk_package_dependency(&config.project_root, &ios_dir)?;
        self.swift_build(
            &ios_dir,
            &config.project_root,
            config.profile,
            &config.native_features,
        )?;
        let app_path =
            self.create_app_bundle(&ios_dir, &config.project_root, config, ios_config)?;
        embed_packet_tunnel_extension_if_present(&ios_dir, &app_path, config.profile)?;

        // Compile asset catalog (includes AppIcon) and merge generated plist
        let deployment_target = ios_config
            .and_then(|c| c.deployment_target.clone())
            .unwrap_or_else(|| "17.0".to_string());
        let app_project_name = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.app.as_ref())
            .map(|a| a.project_name.as_str());
        let resources_dir = get_resources_dir(&ios_dir, ios_config, app_project_name)?;
        // For the `dev` env, point actool at a staging copy of
        // Assets.xcassets whose AppIcon.appiconset has each PNG composited
        // with a circular D badge — same visual language as the Android
        // launcher overlay. Source xcassets is never mutated.
        let staging_base = resolve_lingxia_target_dir(&config.project_root).join("ios");
        let env_staged = match apple::env_icon::prepare_overlay_resources_dir(
            &staging_base,
            &resources_dir,
            config.resolved_env.version,
            true,
        ) {
            Ok(staged) => staged,
            Err(err) => {
                eprintln!(
                    "  {} Skipping env app-icon overlay: {}",
                    "Warning:".yellow(),
                    err
                );
                None
            }
        };
        // Splash assets go into a staged catalog copy too (reusing the env
        // staging when it exists), keeping the source xcassets untouched.
        let splash_config = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.splash.as_ref());
        let resources_for_compile = match splash_config {
            Some(splash_config) => {
                let theme_id = config
                    .lingxia_config
                    .as_ref()
                    .and_then(|c| c.theme.as_ref())
                    .and_then(|t| t.id());
                let resolved = crate::splash::ResolvedSplash::resolve(
                    &config.project_root,
                    splash_config,
                    theme_id,
                )?
                .with_apple_app_icon(
                    &env_staged
                        .as_ref()
                        .unwrap_or(&resources_dir)
                        .join("Assets.xcassets"),
                )?;
                // Also install the images as plain bundle resources: the
                // runtime overlay reads those, so it survives an actool
                // failure that would leave the compiled catalog missing.
                crate::splash::install_apple_bundle_images(&app_path, &resolved)?;
                // The OS launch face, composed the way the overlay composes it.
                crate::splash::install_apple_launch_screen(&app_path, &resolved)?;
                crate::splash::stage_apple_splash_resources(
                    &staging_base,
                    &resources_dir,
                    env_staged,
                    &resolved,
                )?
            }
            None => env_staged.unwrap_or_else(|| resources_dir.clone()),
        };
        if let Err(err) = apple::assets::compile_asset_catalog(
            &resources_for_compile,
            &app_path,
            &deployment_target,
            apple::assets::AssetPlatform::Ios,
        ) {
            // App Store Connect rejects an upload without the catalog's icon,
            // whatever the env, so an IPA needs it as much as a prod build.
            if config.ipa {
                return Err(err).context(
                    "an App Store IPA requires a compiled asset catalog; App Store Connect \
                     rejects an upload without its app icon",
                );
            } else if matches!(config.resolved_env.version, crate::config::AppEnv::Prod) {
                return Err(err).context(
                    "prod iOS build requires a compiled asset catalog; without it the app icon and OS launch face are missing",
                );
            } else {
                eprintln!(
                    "  {} Asset catalog compilation failed: {}",
                    "Warning:".yellow(),
                    err
                );
                // The launch face is a bundle resource of its own, so this
                // costs the app its icon and nothing else.
                eprintln!(
                    "  {} No Assets.car: the app icon is missing.",
                    "Warning:".yellow()
                );
            }
        }
        if let Err(err) = apple::assets::merge_assetcatalog_plist_with_platform(
            &app_path,
            apple::assets::AssetPlatform::Ios,
        ) {
            eprintln!(
                "  {} Failed to merge asset catalog plist: {}",
                "Warning:".yellow(),
                err
            );
        }

        let ipa_path = if config.ipa {
            apple::provisioning::sign_app_for_app_store(&app_path, hosts)?;
            let app_name = app_path
                .file_stem()
                .and_then(|n| n.to_str())
                .ok_or_else(|| anyhow!("Invalid app bundle name: {}", app_path.display()))?;
            let ipa_output_dir = config.project_root.join("dist").join("ios");
            fs::create_dir_all(&ipa_output_dir).with_context(|| {
                format!(
                    "Failed to create iOS distribution directory: {}",
                    ipa_output_dir.display()
                )
            })?;
            let stem =
                super::artifact_stem(config.lingxia_config.as_ref(), config.resolved_env.version)
                    .unwrap_or_else(|| app_name.to_string());
            let ipa_path = ipa_output_dir.join(format!("{stem}.ipa"));
            super::remove_stale_artifacts(&ipa_path)?;
            let ipa_path = apple::signer::create_ipa(&app_path, &ipa_path)?;
            println!("{} IPA → {}", "✓".green(), ipa_path.display());
            Some(ipa_path)
        } else {
            None
        };

        Ok(BuildArtifacts::Ios { app_path, ipa_path })
    }

    fn build_rust_library(&self, config: &BuildConfig) -> Result<()> {
        let ios_config = self.ios_config(config);
        self.do_build_rust_library(&config.project_root, config, ios_config)?;
        if config.lingxia_config.is_some() {
            apple::update_spm_rust_link_stamp(
                &config.project_root,
                &config.project_root,
                IOS_TARGET,
                config.profile.as_str(),
            )?;
        }
        Ok(())
    }

    fn hoists_native_build(&self) -> bool {
        true
    }

    fn install(&self, config: &InstallConfig) -> Result<()> {
        self.install_app(config).map(|_| ())
    }

    fn uninstall(&self, package_id: &str, device_id: Option<&str>) -> Result<()> {
        apple::devicectl::uninstall_app(package_id, device_id)
    }

    fn run(&self, config: &RunConfig) -> Result<()> {
        apple::devicectl::launch_app(
            &config.package_id,
            config.device_id.as_deref(),
            config.restart,
            None,
        )
    }

    fn list_devices(&self) -> Result<Vec<Device>> {
        // Use devicectl (Xcode 15+).
        apple::devicectl::list_devices()
    }
}

/// Embed the convention-based Packet Tunnel product when the host declares
/// `ios/PacketTunnel/Info.plist`.
///
/// SwiftPM builds the sibling executable target during `swift build`; this step
/// gives that executable the `.appex` structure Xcode would normally create.
/// Projects without the directory keep the existing build path unchanged.
fn embed_packet_tunnel_extension_if_present(
    ios_dir: &Path,
    app_path: &Path,
    profile: BuildProfile,
) -> Result<()> {
    let source_dir = ios_dir.join("PacketTunnel");
    let source_plist = source_dir.join("Info.plist");
    if !source_plist.is_file() {
        return Ok(());
    }

    let build_config = if matches!(profile, BuildProfile::Release) {
        "release"
    } else {
        "debug"
    };
    let executable_name = "PacketTunnel";
    let executable = ios_dir
        .join(".build")
        .join(build_config)
        .join(executable_name);
    if !executable.is_file() {
        return Err(anyhow!(
            "Packet Tunnel source exists, but SwiftPM did not build the `{executable_name}` executable product at {}",
            executable.display()
        ));
    }

    let main_plist = plist::Value::from_file(app_path.join("Info.plist"))
        .context("Failed to read the generated iOS app Info.plist")?;
    let main = main_plist
        .as_dictionary()
        .ok_or_else(|| anyhow!("Generated iOS app Info.plist is not a dictionary"))?;
    let app_bundle_id = plist_string(main, "CFBundleIdentifier")?;

    let mut extension_plist = plist::Value::from_file(&source_plist)
        .with_context(|| format!("Failed to read {}", source_plist.display()))?;
    let extension = extension_plist
        .as_dictionary_mut()
        .ok_or_else(|| anyhow!("{} is not a dictionary", source_plist.display()))?;
    extension.insert(
        "CFBundleIdentifier".into(),
        plist::Value::String(format!("{app_bundle_id}.PacketTunnel")),
    );
    extension.insert(
        "CFBundleExecutable".into(),
        plist::Value::String(executable_name.into()),
    );
    for key in [
        "CFBundleVersion",
        "CFBundleShortVersionString",
        "MinimumOSVersion",
    ] {
        if let Some(value) = main.get(key) {
            extension.insert(key.into(), value.clone());
        }
    }
    if let Some(plist::Value::Dictionary(nsextension)) = extension.get_mut("NSExtension") {
        nsextension.insert(
            "NSExtensionPrincipalClass".into(),
            plist::Value::String("PacketTunnel.PacketTunnelProvider".into()),
        );
    }

    let destination = app_path.join("PlugIns").join("PacketTunnel.appex");
    if destination.exists() {
        fs::remove_dir_all(&destination)?;
    }
    fs::create_dir_all(&destination)?;
    fs::copy(&executable, destination.join(executable_name)).with_context(|| {
        format!(
            "Failed to copy Packet Tunnel executable from {}",
            executable.display()
        )
    })?;
    extension_plist
        .to_file_xml(destination.join("Info.plist"))
        .context("Failed to write Packet Tunnel Info.plist")?;
    let entitlements = source_dir.join("PacketTunnel.entitlements");
    if entitlements.is_file() {
        fs::copy(&entitlements, destination.join("PacketTunnel.entitlements"))?;
    }
    println!("  {} Embedded PacketTunnel.appex", "✓".green());
    Ok(())
}

fn plist_string<'a>(dictionary: &'a plist::Dictionary, key: &str) -> Result<&'a str> {
    dictionary
        .get(key)
        .and_then(plist::Value::as_string)
        .ok_or_else(|| anyhow!("Generated iOS app Info.plist has no {key}"))
}

fn load_cached_apple_entitlements(platform: PermissionPlatform, bundle_id: &str) -> Vec<String> {
    let Ok(cache) = PermissionCache::load() else {
        return Vec::new();
    };
    cache
        .get(platform, bundle_id, Some(DEFAULT_MAX_AGE_SECONDS))
        .unwrap_or_default()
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

/// Resolve the iOS Swift Package directory.
///
/// Expects Package.swift in: `{projectRoot}/ios/`
pub(crate) fn resolve_ios_dir(
    project_root: &Path,
    _ios_config: Option<&IosConfig>,
) -> Result<PathBuf> {
    spm::resolve_apple_swift_package_dir(project_root, "ios", None, "iOS")
}

/// The line an iOS host carries so the runtime sees a launch link before the first view.
pub(crate) const APP_DELEGATE_LINE: &str =
    "@UIApplicationDelegateAdaptor(LingxiaAppDelegate.self) private var appDelegate";

/// `lingxia check`: iOS host wiring that otherwise only shows at run time.
pub(crate) fn check_host(project_root: &Path, config: &LingXiaConfig) -> Vec<String> {
    let links = config
        .app_links
        .as_ref()
        .is_some_and(|links| !links.hosts.is_empty());
    if !links {
        return Vec::new();
    }
    let Ok(ios_dir) = resolve_ios_dir(project_root, config.ios.as_ref()) else {
        return Vec::new();
    };
    let mut sources = Vec::new();
    swift_sources(&ios_dir.join("Sources"), &mut sources);
    let texts: Vec<(PathBuf, String)> = sources
        .into_iter()
        .filter_map(|path| fs::read_to_string(&path).ok().map(|text| (path, text)))
        .collect();
    if texts.is_empty()
        || texts
            .iter()
            .any(|(_, text)| text.contains("LingxiaAppDelegate"))
    {
        return Vec::new();
    }
    let app = texts
        .iter()
        .find(|(_, text)| text.contains("@main"))
        .map_or_else(|| ios_dir.join("Sources"), |(path, _)| path.clone());
    let shown = app
        .strip_prefix(project_root)
        .unwrap_or(&app)
        .to_string_lossy()
        .replace('\\', "/");
    vec![format!(
        "{}: appLinks are configured but the iOS app does not install LingxiaAppDelegate, so a \
         cold link opens over the home page. Add to the App struct:\n    {APP_DELEGATE_LINE}",
        shown
    )]
}

fn swift_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            swift_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "swift") {
            out.push(path);
        }
    }
}

/// Get the iOS SDK path using xcrun
fn get_ios_sdk_path() -> Result<String> {
    let output = Command::new("xcrun")
        .args(["--sdk", "iphoneos", "--show-sdk-path"])
        .output()
        .context("Failed to get iOS SDK path")?;

    if !output.status.success() {
        return Err(anyhow!(
            "Failed to find iOS SDK. Make sure Xcode is installed."
        ));
    }

    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        return Err(anyhow!(
            "iOS SDK path is empty. Make sure Xcode is properly configured."
        ));
    }

    Ok(path)
}

/// Read the bundle ID from a built/signed iOS app bundle.
pub fn read_bundle_id(app_path: &Path) -> Result<String> {
    apple::provisioning::read_bundle_id(&app_path.join("Info.plist"))
}

/// Generate iOS app icons
///
/// # Arguments
/// * `project_root` - Project root directory
/// * `source_icon` - Path to source icon image
/// * `ios_config` - Optional iOS configuration from lingxia.config.json
/// * `app_project_name` - Optional app project name (used for SwiftPM target inference)
pub fn generate_icons(
    project_root: &Path,
    source_icon: &Path,
    ios_config: Option<&crate::config::IosConfig>,
    app_project_name: Option<&str>,
) -> Result<()> {
    let ios_dir = resolve_ios_dir(project_root, ios_config)?;
    let resources_dir = get_resources_dir(&ios_dir, ios_config, app_project_name)?;
    crate::appicon::generate_ios_icons(source_icon, &resources_dir)
}

/// The app bundle `install` signs and hands to the device, in a temporary
/// directory that lives as long as this value.
struct StagedApp {
    _dir: TempDir,
    app_path: PathBuf,
}

/// Copy a `.app` bundle, or unpack an `.ipa`, into a temporary directory.
fn stage_app_for_install(source: &Path) -> Result<StagedApp> {
    let dir = TempDir::new().context("Failed to create install staging directory")?;
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    let app_path = match extension.as_deref() {
        Some("app") if source.is_dir() => {
            let name = source
                .file_name()
                .ok_or_else(|| anyhow!("Invalid app path {}", source.display()))?;
            let dest = dir.path().join(name);
            apple::copy_dir_recursive(source, &dest)
                .with_context(|| format!("Failed to copy {}", source.display()))?;
            dest
        }
        Some("ipa") if source.is_file() => unpack_ipa(source, dir.path())?,
        _ => bail!(
            "{} is not an iOS app; pass a .app bundle, an .ipa, or a `lingxia package` dist/ios directory",
            source.display()
        ),
    };
    Ok(StagedApp {
        _dir: dir,
        app_path,
    })
}

/// Extract `ipa` into `dir` and return its single `Payload/*.app`.
fn unpack_ipa(ipa: &Path, dir: &Path) -> Result<PathBuf> {
    let file = fs::File::open(ipa).with_context(|| format!("Failed to open {}", ipa.display()))?;
    zip::ZipArchive::new(file)
        .and_then(|mut archive| archive.extract(dir))
        .with_context(|| format!("Failed to unpack {}", ipa.display()))?;

    let payload = dir.join("Payload");
    let apps: Vec<PathBuf> = fs::read_dir(&payload)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|path| path.is_dir() && path.extension().is_some_and(|ext| ext == "app"))
                .collect()
        })
        .unwrap_or_default();
    match apps.as_slice() {
        [app] => Ok(app.clone()),
        [] => bail!("{} has no Payload/*.app", ipa.display()),
        _ => bail!("{} has more than one Payload/*.app", ipa.display()),
    }
}

/// `Name 1.2.3 (bundle.id) from <source>`, with whatever the Info.plist has.
fn describe_app(app_path: &Path, source: &Path) -> String {
    let info = plist::Value::from_file(app_path.join("Info.plist")).ok();
    let field = |key: &str| {
        info.as_ref()
            .and_then(|value| value.as_dictionary())
            .and_then(|dict| dict.get(key))
            .and_then(|value| value.as_string())
            .map(str::to_string)
    };
    let name = field("CFBundleName").unwrap_or_else(|| {
        app_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    let mut text = name;
    if let Some(version) = field("CFBundleShortVersionString") {
        text.push_str(&format!(" {version}"));
    }
    if let Some(bundle_id) = field("CFBundleIdentifier") {
        text.push_str(&format!(" ({bundle_id})"));
    }
    format!("{text} from {}", source.display())
}

/// App Link and web-credential hosts to re-sign into an already-built app.
/// Both follow the bundle's `app.json` (its App Link list, its `env` for web
/// credentials) so a release artifact is not signed with developer domains.
fn associated_hosts_for_install(
    config: Option<&LingXiaConfig>,
    app_path: &Path,
) -> (Vec<String>, Vec<String>) {
    let app_json = built_app_json(app_path);
    let app_links = match &app_json {
        Some(value) => app_link_hosts_in(value),
        None => config
            .and_then(|config| config.app_links.as_ref())
            .map(|links| links.hosts.for_env(AppEnv::Prod).to_vec())
            .unwrap_or_default(),
    };
    let env = app_json
        .as_ref()
        .and_then(|value| value.get("env")?.as_str())
        .and_then(|env| AppEnv::parse_cli(env).ok())
        .unwrap_or(AppEnv::Prod);
    let web_credentials = config
        .and_then(|config| config.web_credentials.as_ref())
        .map(|credentials| credentials.hosts.for_env(env).to_vec())
        .unwrap_or_default();
    (app_links, web_credentials)
}

fn built_app_json(app_path: &Path) -> Option<serde_json::Value> {
    ["app.json", "Assets/app.json", "Contents/Resources/app.json"]
        .into_iter()
        .find_map(|rel| serde_json::from_slice(&fs::read(app_path.join(rel)).ok()?).ok())
}

fn app_link_hosts_in(value: &serde_json::Value) -> Vec<String> {
    value
        .get("appLinks")
        .and_then(|links| links.get("hosts"))
        .and_then(serde_json::Value::as_array)
        .map(|hosts| {
            hosts
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Get the resources directory path for an iOS Swift Package
pub fn get_resources_dir(
    ios_dir: &Path,
    ios_config: Option<&crate::config::IosConfig>,
    app_project_name: Option<&str>,
) -> Result<PathBuf> {
    apple::resolve_swiftpm_resources_dir(
        ios_dir,
        ios_config.and_then(|c| c.target_name.as_deref()),
        app_project_name,
        "ios",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_flags_an_ios_app_without_the_launch_link_delegate() {
        use crate::config::{AppLinkHosts, AppLinksConfig};
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let app = root.join("ios/Sources/App/App.swift");
        fs::create_dir_all(app.parent().unwrap()).unwrap();
        fs::write(root.join("ios/Package.swift"), "").unwrap();
        fs::write(&app, "@main\npublic struct LxAppApp: App {}\n").unwrap();
        let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "demo");

        assert!(
            check_host(root, &config).is_empty(),
            "no app links, no rule"
        );

        config.app_links = Some(AppLinksConfig {
            hosts: AppLinkHosts::Single(vec!["app.example.com".to_string()]),
        });
        let problems = check_host(root, &config);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("ios/Sources/App/App.swift: "));
        assert!(problems[0].contains(APP_DELEGATE_LINE));

        fs::write(
            &app,
            format!("@main\npublic struct LxAppApp: App {{\n    {APP_DELEGATE_LINE}\n}}\n"),
        )
        .unwrap();
        assert!(check_host(root, &config).is_empty());
    }

    fn write_app(dir: &Path, name: &str) -> PathBuf {
        let app = dir.join(name);
        fs::create_dir_all(&app).unwrap();
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleName".into(), "Demo".into());
        info.insert("CFBundleShortVersionString".into(), "1.2.3".into());
        info.insert("CFBundleIdentifier".into(), "com.example.demo".into());
        plist::Value::Dictionary(info)
            .to_file_xml(app.join("Info.plist"))
            .unwrap();
        fs::write(app.join("Demo"), b"binary").unwrap();
        app
    }

    #[test]
    fn installing_an_app_bundle_signs_a_copy() {
        let root = tempfile::tempdir().unwrap();
        let app = write_app(root.path(), "Demo.app");

        let staged = stage_app_for_install(&app).unwrap();

        assert_ne!(staged.app_path, app);
        assert_eq!(staged.app_path.file_name().unwrap(), "Demo.app");
        fs::write(staged.app_path.join("Demo"), b"signed").unwrap();
        assert_eq!(fs::read(app.join("Demo")).unwrap(), b"binary");
        assert_eq!(
            describe_app(&staged.app_path, &app),
            format!("Demo 1.2.3 (com.example.demo) from {}", app.display())
        );
    }

    #[test]
    fn installing_an_ipa_unpacks_its_payload_app() {
        let root = tempfile::tempdir().unwrap();
        let app = write_app(root.path(), "Demo.app");
        let ipa = apple::signer::create_ipa(&app, &root.path().join("Demo.ipa")).unwrap();

        let staged = stage_app_for_install(&ipa).unwrap();

        assert_eq!(staged.app_path.file_name().unwrap(), "Demo.app");
        assert_eq!(fs::read(staged.app_path.join("Demo")).unwrap(), b"binary");
        assert_eq!(
            read_bundle_id(&staged.app_path).unwrap(),
            "com.example.demo"
        );
    }

    #[test]
    fn an_ipa_without_an_app_or_a_stray_file_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let empty = root.path().join("Empty.ipa");
        zip::ZipWriter::new(fs::File::create(&empty).unwrap())
            .finish()
            .unwrap();
        let err = stage_app_for_install(&empty).err().unwrap().to_string();
        assert!(err.contains("has no Payload/*.app"), "{err}");

        let stray = root.path().join("notes.txt");
        fs::write(&stray, b"x").unwrap();
        let err = stage_app_for_install(&stray).err().unwrap().to_string();
        assert!(err.contains("is not an iOS app"), "{err}");
    }

    #[test]
    fn install_hosts_come_from_the_bundle_app_json() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("Demo.app");
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("app.json"),
            r#"{"env":"dev","appLinks":{"hosts":["app-dev.example.com"]}}"#,
        )
        .unwrap();

        let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "demo");
        config.app_links = Some(crate::config::AppLinksConfig {
            hosts: crate::config::AppLinkHosts::Single(vec!["app.example.com".to_string()]),
        });
        config.web_credentials = Some(crate::config::WebCredentialsConfig {
            hosts: crate::config::AppLinkHosts::PerEnv(crate::config::PerEnvHosts {
                dev: Some(vec!["id-dev.example.com".to_string()]),
                prod: Some(vec!["id.example.com".to_string()]),
            }),
        });

        assert_eq!(
            associated_hosts_for_install(Some(&config), &app),
            (
                vec!["app-dev.example.com".to_string()],
                vec!["id-dev.example.com".to_string()]
            )
        );

        fs::remove_file(app.join("app.json")).unwrap();
        assert_eq!(
            associated_hosts_for_install(Some(&config), &app),
            (
                vec!["app.example.com".to_string()],
                vec!["id.example.com".to_string()]
            )
        );
    }

    #[test]
    fn embeds_packet_tunnel_with_environment_specific_identity() {
        let root = tempfile::tempdir().unwrap();
        let ios = root.path().join("ios");
        let packet_tunnel = ios.join("PacketTunnel");
        let binary_dir = ios.join(".build/debug");
        let app = root.path().join("Farshore.app");
        fs::create_dir_all(&packet_tunnel).unwrap();
        fs::create_dir_all(&binary_dir).unwrap();
        fs::create_dir_all(&app).unwrap();
        fs::write(binary_dir.join("PacketTunnel"), b"mach-o").unwrap();
        fs::write(
            packet_tunnel.join("PacketTunnel.entitlements"),
            b"entitlements",
        )
        .unwrap();

        plist::Value::Dictionary(plist::Dictionary::from_iter([
            (
                String::from("CFBundleIdentifier"),
                plist::Value::String("com.example.app.dev".into()),
            ),
            (
                String::from("CFBundleVersion"),
                plist::Value::String("42".into()),
            ),
        ]))
        .to_file_xml(app.join("Info.plist"))
        .unwrap();
        plist::Value::Dictionary(plist::Dictionary::from_iter([
            (
                String::from("CFBundleIdentifier"),
                plist::Value::String("stale.identifier".into()),
            ),
            (
                String::from("NSExtension"),
                plist::Value::Dictionary(plist::Dictionary::new()),
            ),
        ]))
        .to_file_xml(packet_tunnel.join("Info.plist"))
        .unwrap();

        embed_packet_tunnel_extension_if_present(&ios, &app, BuildProfile::Debug).unwrap();

        let appex = app.join("PlugIns/PacketTunnel.appex");
        let embedded = plist::Value::from_file(appex.join("Info.plist")).unwrap();
        let embedded = embedded.as_dictionary().unwrap();
        assert_eq!(
            embedded["CFBundleIdentifier"].as_string(),
            Some("com.example.app.dev.PacketTunnel")
        );
        assert_eq!(
            embedded["CFBundleExecutable"].as_string(),
            Some("PacketTunnel")
        );
        assert_eq!(embedded["CFBundleVersion"].as_string(), Some("42"));
        assert!(appex.join("PacketTunnel").is_file());
        assert!(appex.join("PacketTunnel.entitlements").is_file());
    }
}
