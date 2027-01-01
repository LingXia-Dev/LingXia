//! iOS App Bundle packaging.
//!
//! Converts a SwiftPM library package into a runnable .app bundle.

use crate::platform::{resolve_cargo_target_dir, resolve_lingxia_target_dir};
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Configuration for app bundle creation
pub struct AppBundleConfig {
    /// Bundle identifier (e.g., "app.lingxia.example")
    pub bundle_id: String,
    /// Filesystem-safe app bundle name from `app.projectName`
    pub bundle_name: String,
    /// App display name (user-facing)
    pub app_name: String,
    /// Swift package product name from the root package
    pub swift_product_name: String,
    /// Deployment target (e.g., "17.0")
    pub deployment_target: String,
    /// Path to custom Info.plist (merged with generated one)
    pub info_plist_path: Option<PathBuf>,
    /// The splash ground, light and dark, from the host theme's canvas. Present
    /// when `splash:` is configured, and written to Info.plist so the runtime
    /// overlay always has it. The OS launch face itself is installed into the
    /// built bundle by `splash::install_apple_launch_screen`.
    pub splash_ground: Option<crate::splash::Ground>,
    /// `app.productVersion` — written as CFBundleShortVersionString plus a
    /// derived CFBundleVersion after any custom Info.plist is merged.
    pub product_version: String,
    /// Enable `NSLocalNetworkUsageDescription` and `NSBonjourServices`
    /// (`_lingxia-dev._tcp`) for dev-bridge / devtools builds ONLY; release
    /// builds keep this `false` and emit neither key in Info.plist.
    pub dev_bonjour: bool,
}

/// App bundle packager
pub struct AppBundler;

const APP_RUNNER_TARGET: &str = "LingXiaAppRunner";
const APP_BUILDER_PACKAGE: &str = "LingXiaAppBundleBuilder";

impl AppBundler {
    /// Create an iOS .app bundle from a SwiftPM library package.
    ///
    /// # Arguments
    /// * `package_dir` - Path to the SwiftPM package (containing Package.swift)
    /// * `project_root` - Host project root for LINGXIA_PROJECT_ROOT
    /// * `config` - App bundle configuration
    /// * `release` - Whether to build in release mode
    ///
    /// # Returns
    /// Path to the created .app bundle
    pub fn create_app_bundle(
        package_dir: &Path,
        project_root: &Path,
        config: &AppBundleConfig,
        release: bool,
        native_features: &[String],
    ) -> Result<PathBuf> {
        println!("{}", "Creating app bundle...".cyan());

        // 1. Create temporary executable package
        let tmp_package_dir = Self::create_executable_package(package_dir, project_root, config)?;

        // 2. Build the executable
        let build_dir = Self::build_executable(
            package_dir,
            &tmp_package_dir,
            project_root,
            release,
            native_features,
        )?;

        // 3. Create .app bundle structure
        let output_dir = resolve_lingxia_target_dir(project_root).join("ios");
        let app_bundle =
            Self::create_bundle_structure(package_dir, &output_dir, &build_dir, config)?;
        write_sdk_metadata(&app_bundle)?;

        // 4. Clean up temporary package
        let _ = fs::remove_dir_all(&tmp_package_dir);

        println!(
            "  {} App bundle created → {}",
            "✓".green(),
            app_bundle.display()
        );

        Ok(app_bundle)
    }

    /// Create a temporary SwiftPM package with an executable target
    fn create_executable_package(
        package_dir: &Path,
        project_root: &Path,
        config: &AppBundleConfig,
    ) -> Result<PathBuf> {
        let build_dir = resolve_lingxia_target_dir(project_root)
            .join("ios")
            .join("bundle-builder");
        let tmp_package_dir = build_dir.join(".tmp");

        // Clean up any existing temp package
        let _ = fs::remove_dir_all(&tmp_package_dir);
        fs::create_dir_all(&tmp_package_dir)?;

        // Create Package.swift that wraps the library as an executable.
        // Keep package/target identifiers stable and technical.
        let target_name = APP_RUNNER_TARGET;
        let package_swift = format!(
            r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(
    name: "{builder_package}",
    platforms: [
        .iOS("{deployment_target}"),
    ],
    products: [
        .executable(
            name: "{target_name}",
            targets: ["{target_name}"]
        ),
    ],
    dependencies: [
        .package(name: "RootPackage", path: "{root_package_path}"),
    ],
    targets: [
        .executableTarget(
            name: "{target_name}",
            dependencies: [
                .product(name: "{swift_product_name}", package: "RootPackage"),
            ],
            linkerSettings: [
                .unsafeFlags([
                    "-Xlinker", "-rpath", "-Xlinker", "@executable_path/Frameworks",
                ]),
            ]
        )
    ]
)
"#,
            builder_package = APP_BUILDER_PACKAGE,
            root_package_path = package_dir.display(),
            swift_product_name = config.swift_product_name,
            deployment_target = config.deployment_target,
            target_name = target_name,
        );

        fs::write(tmp_package_dir.join("Package.swift"), package_swift)?;

        // Create stub source file
        let sources_dir = tmp_package_dir.join("Sources").join(target_name);
        fs::create_dir_all(&sources_dir)?;
        fs::write(sources_dir.join("stub.c"), "")?;

        Ok(tmp_package_dir)
    }

    /// Build the executable using swift build
    fn build_executable(
        package_dir: &Path,
        tmp_package_dir: &Path,
        project_root: &Path,
        release: bool,
        native_features: &[String],
    ) -> Result<PathBuf> {
        println!("  Building executable...");

        // Get iOS SDK path
        let sdk_path = get_ios_sdk_path()?;
        let build_config = if release { "release" } else { "debug" };
        let scratch_path = resolve_lingxia_target_dir(project_root)
            .join("ios")
            .join("swift-build");
        let cargo_target_dir = resolve_cargo_target_dir(project_root);

        let mut cmd = Command::new("swift");
        cmd.current_dir(package_dir)
            .env("LINGXIA_PROJECT_ROOT", project_root)
            .env("LINGXIA_CARGO_TARGET_DIR", &cargo_target_dir)
            .env("LINGXIA_BUILD_CONFIG", build_config)
            .env("LINGXIA_NATIVE_FEATURES", native_features.join(","))
            .env(
                "LINGXIA_WEBVIEW",
                super::swift_webview(true, native_features),
            )
            .env_remove("SDKROOT")
            .args([
                "build",
                "--package-path",
                tmp_package_dir.to_str().unwrap(),
                "--scratch-path",
                scratch_path.to_str().unwrap(),
                "--triple",
                "arm64-apple-ios",
                "--sdk",
                &sdk_path,
                "--disable-automatic-resolution",
            ]);
        cmd.args(crate::platform::apple::SWIFT_BUILD_SYSTEM);

        if release {
            cmd.args(["-c", "release"]);
        }

        let plan_dir = scratch_path.join("arm64-apple-ios").join(build_config);
        let listing = drop_stale_build_plan(&scratch_path, &plan_dir, package_dir)?;

        let status = cmd.status().context("Failed to execute swift build")?;

        if !status.success() {
            return Err(anyhow!("Swift build failed"));
        }

        // Only the native build system keeps a plan; swiftbuild (Swift 6.4's default)
        // puts products elsewhere, and `<scratch>/<config>` links to them under both.
        if plan_dir.is_dir() {
            fs::write(plan_dir.join(SOURCE_LISTING_STAMP), listing)?;
        }
        Ok(scratch_path.join(build_config))
    }

    /// Create the .app bundle structure under `output_dir`
    fn create_bundle_structure(
        package_dir: &Path,
        output_dir: &Path,
        build_dir: &Path,
        config: &AppBundleConfig,
    ) -> Result<PathBuf> {
        let target_name = APP_RUNNER_TARGET;
        let app_name = format!("{}.app", config.bundle_name);

        fs::create_dir_all(output_dir)?;

        let app_bundle = output_dir.join(&app_name);

        // Clean up existing bundle
        let _ = fs::remove_dir_all(&app_bundle);
        fs::create_dir_all(&app_bundle)?;

        // Copy executable
        let exe_src = build_dir.join(target_name);
        // Host resources are flattened here; projectName may also be a home appId.
        let exe_dst = app_bundle.join(APP_RUNNER_TARGET);
        if exe_src.exists() {
            fs::copy(&exe_src, &exe_dst)?;
        } else {
            return Err(anyhow!("Executable not found: {}", exe_src.display()));
        }

        super::install_resource_bundles(
            package_dir,
            build_dir,
            &config.swift_product_name,
            &app_bundle,
        )?;

        // Copy frameworks (if any)
        Self::copy_frameworks(build_dir, &app_bundle)?;

        // Copy InfoPlist.strings localizations from package root.
        Self::copy_info_plist_localizations(package_dir, &app_bundle)?;

        // Generate Info.plist
        Self::generate_info_plist(package_dir, &app_bundle, config)?;

        Ok(app_bundle)
    }

    /// Copy frameworks from build directory
    fn copy_frameworks(build_dir: &Path, app_bundle: &Path) -> Result<()> {
        let frameworks_dir = app_bundle.join("Frameworks");

        // swiftbuild keeps dynamic package frameworks in `PackageFrameworks`.
        let nested = build_dir.join("PackageFrameworks");
        let mut entries: Vec<fs::DirEntry> = fs::read_dir(build_dir)?.collect::<Result<_, _>>()?;
        if nested.is_dir() {
            entries.extend(fs::read_dir(&nested)?.collect::<Result<Vec<_>, _>>()?);
        }
        for entry in entries {
            let path = entry.path();

            // Copy .framework directories
            if path.extension().map(|e| e == "framework").unwrap_or(false) {
                // Check if it's a dynamic framework (not static)
                let fw_name = path.file_stem().unwrap().to_str().unwrap();
                let binary = path.join(fw_name);
                if binary.exists() && !is_static_archive(&binary)? {
                    fs::create_dir_all(&frameworks_dir)?;
                    let dest = frameworks_dir.join(path.file_name().unwrap());
                    super::copy_dir_recursive(&path, &dest)?;
                }
            }

            // Copy .dylib files
            if path.extension().map(|e| e == "dylib").unwrap_or(false) {
                fs::create_dir_all(&frameworks_dir)?;
                let dest = frameworks_dir.join(path.file_name().unwrap());
                fs::copy(&path, &dest)?;
            }
        }

        Ok(())
    }

    fn copy_info_plist_localizations(package_dir: &Path, app_bundle: &Path) -> Result<()> {
        for entry in fs::read_dir(package_dir)? {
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
            let dest_dir = app_bundle.join(name);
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

    /// Generate Info.plist for the app bundle
    fn generate_info_plist(
        package_dir: &Path,
        app_bundle: &Path,
        config: &AppBundleConfig,
    ) -> Result<()> {
        let mut info: HashMap<String, plist::Value> = HashMap::new();

        // Required fields
        info.insert("CFBundleInfoDictionaryVersion".into(), "6.0".into());
        info.insert("CFBundleDevelopmentRegion".into(), "en".into());
        info.insert("CFBundleVersion".into(), "1".into());
        info.insert("CFBundleShortVersionString".into(), "1.0.0".into());
        info.insert(
            "MinimumOSVersion".into(),
            config.deployment_target.clone().into(),
        );
        info.insert("CFBundleIdentifier".into(), config.bundle_id.clone().into());
        info.insert("CFBundleName".into(), config.app_name.clone().into());
        info.insert("CFBundleExecutable".into(), APP_RUNNER_TARGET.into());
        info.insert("CFBundleDisplayName".into(), config.app_name.clone().into());
        info.insert("CFBundlePackageType".into(), "APPL".into());

        // iOS required fields
        info.insert(
            "UIRequiredDeviceCapabilities".into(),
            plist::Value::Array(vec!["arm64".into()]),
        );
        info.insert("LSRequiresIPhoneOS".into(), true.into());
        info.insert(
            "CFBundleSupportedPlatforms".into(),
            plist::Value::Array(vec!["iPhoneOS".into()]),
        );
        info.insert(
            "UIDeviceFamily".into(),
            plist::Value::Array(vec![1.into(), 2.into()]),
        );
        info.insert(
            "UISupportedInterfaceOrientations".into(),
            plist::Value::Array(vec!["UIInterfaceOrientationPortrait".into()]),
        );
        // An empty `UILaunchScreen` is the baseline declaration that keeps the
        // app out of iOS's letterboxed compatibility mode; a configured splash
        // replaces it with the launch storyboard once the bundle exists. The
        // ground also goes in raw, for the runtime overlay to paint its window
        // with.
        info.insert(
            "UILaunchScreen".into(),
            plist::Value::Dictionary(plist::Dictionary::new()),
        );
        if let Some(ground) = &config.splash_ground {
            info.insert(
                "LingXiaSplashBackground".into(),
                ground.light.clone().into(),
            );
            info.insert(
                "LingXiaSplashBackgroundDark".into(),
                ground.dark.clone().into(),
            );
        }

        // Merge with custom Info.plist if provided
        if let Some(ref plist_path) = config.info_plist_path {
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

        // These values describe the artifact the CLI just built. A checked-in
        // Info.plist commonly contains the base release identifier, but must
        // not erase the active environment suffix (for example `.dev`) or
        // point at a different executable after the custom fields are merged.
        // Version keys in the source plist are scaffold placeholders — yaml
        // `app.productVersion` wins the same way the resolved bundle id does.
        let os_version = crate::platform::app_version::os_package_version(&config.product_version)?;
        info.insert("CFBundleIdentifier".into(), config.bundle_id.clone().into());
        info.insert("CFBundleExecutable".into(), APP_RUNNER_TARGET.into());
        info.insert(
            "CFBundleShortVersionString".into(),
            os_version.marketing.into(),
        );
        info.insert(
            "CFBundleVersion".into(),
            os_version.build.to_string().into(),
        );

        // Dev-bridge builds only: Local Network usage description and Bonjour
        // service type `_lingxia-dev._tcp`.
        if config.dev_bonjour {
            info.entry("NSLocalNetworkUsageDescription".into())
                .or_insert_with(|| {
                    "LingXia dev connects to your development machine on the local network for live reload and debugging."
                        .into()
                });
            let bonjour = info
                .entry("NSBonjourServices".into())
                .or_insert_with(|| plist::Value::Array(Vec::new()));
            if let plist::Value::Array(arr) = bonjour {
                let svc = plist::Value::String(
                    lingxia_control_protocol::dev_pairing::MDNS_SERVICE_TYPE.to_string(),
                );
                if !arr.contains(&svc) {
                    arr.push(svc);
                }
            }
        }

        // Write Info.plist
        let info_plist_path = app_bundle.join("Info.plist");
        let dict: plist::Dictionary = info.into_iter().collect();
        plist::to_file_xml(info_plist_path, &dict).context("Failed to write Info.plist")?;

        Ok(())
    }
}

/// Store validation needs the actual device SDK and Xcode that built the app.
fn write_sdk_metadata(app_bundle: &Path) -> Result<()> {
    let sdk_version = toolchain_value("xcrun", &["--sdk", "iphoneos", "--show-sdk-version"])?;
    let sdk_build = toolchain_value("xcrun", &["--sdk", "iphoneos", "--show-sdk-build-version"])?;
    let xcode = toolchain_value("xcodebuild", &["-version"])?;
    let path = app_bundle.join("Info.plist");
    let mut info: plist::Dictionary = plist::from_file(&path)?;
    insert_sdk_metadata(&mut info, &sdk_version, &sdk_build, &xcode)?;
    plist::to_file_xml(path, &info).context("write iOS SDK metadata")
}

fn toolchain_value(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("run {program} for iOS SDK metadata"))?;
    let value = String::from_utf8(output.stdout)?.trim().to_owned();
    if !output.status.success() || value.is_empty() {
        return Err(anyhow!("{program} failed to report iOS SDK metadata"));
    }
    Ok(value)
}

fn insert_sdk_metadata(
    info: &mut plist::Dictionary,
    sdk_version: &str,
    sdk_build: &str,
    xcode: &str,
) -> Result<()> {
    let version = xcode
        .lines()
        .find_map(|line| line.strip_prefix("Xcode "))
        .context("xcodebuild output missing Xcode version")?;
    let build = xcode
        .lines()
        .find_map(|line| line.strip_prefix("Build version "))
        .context("xcodebuild output missing build version")?;
    let mut parts = version.split('.');
    let major: u32 = parts
        .next()
        .context("missing Xcode major version")?
        .parse()?;
    let minor: u32 = parts.next().unwrap_or("0").parse()?;
    let patch: u32 = parts.next().unwrap_or("0").parse()?;
    let xcode_number = format!("{:04}", major * 100 + minor * 10 + patch);
    for (key, value) in [
        ("DTPlatformName", "iphoneos".to_owned()),
        ("DTPlatformVersion", sdk_version.to_owned()),
        ("DTPlatformBuild", sdk_build.to_owned()),
        ("DTSDKName", format!("iphoneos{sdk_version}")),
        ("DTSDKBuild", sdk_build.to_owned()),
        ("DTXcode", xcode_number),
        ("DTXcodeBuild", build.to_owned()),
    ] {
        info.insert(key.into(), value.into());
    }
    Ok(())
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

/// Check if a binary file is a static archive
fn is_static_archive(path: &Path) -> Result<bool> {
    use std::io::Read;

    let mut file = fs::File::open(path)?;
    let mut magic = [0u8; 8];

    if file.read_exact(&mut magic).is_ok() {
        // Static archive magic bytes: "!<arch>\n" or "!<thin>\n"
        return Ok(&magic == b"!<arch>\n" || &magic == b"!<thin>\n");
    }

    Ok(false)
}

/// The source listing the build plan in this directory was made from.
const SOURCE_LISTING_STAMP: &str = "lingxia-source-listing";

/// SwiftPM keeps its build plan when a local package gains or loses a source file, so
/// the build then fails on a symbol from a file it does not know. Drop the plan when the
/// listing changed since the last successful build; returns the listing to stamp.
fn drop_stale_build_plan(
    scratch_path: &Path,
    plan_dir: &Path,
    root_package: &Path,
) -> Result<String> {
    let mut packages = vec![root_package.to_path_buf()];
    packages.extend(local_package_dirs(scratch_path));
    let listing = source_listing(&packages);
    let stamp = fs::read_to_string(plan_dir.join(SOURCE_LISTING_STAMP)).ok();
    if stamp.as_deref() != Some(listing.as_str()) {
        // The plan is cached twice: the description and the llbuild manifest
        // `<scratch>/<config>.yaml`, which alone is enough for SwiftPM to reuse it.
        let config = plan_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let manifest = config.map(|config| scratch_path.join(format!("{config}.yaml")));
        for plan in std::iter::once(plan_dir.join("description.json")).chain(manifest) {
            if plan.exists() {
                fs::remove_file(&plan).with_context(|| {
                    format!("Failed to remove stale build plan {}", plan.display())
                })?;
            }
        }
    }
    Ok(listing)
}

/// Local (`path:`) packages SwiftPM resolved for this scratch directory.
fn local_package_dirs(scratch_path: &Path) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(scratch_path.join("workspace-state.json")) else {
        return Vec::new();
    };
    let Ok(state) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = state["object"]["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|dep| dep["packageRef"]["kind"] == "fileSystem")
        .filter_map(|dep| dep["packageRef"]["location"].as_str())
        .map(PathBuf::from)
        .collect();
    dirs.sort();
    dirs
}

/// Every file under each package's `Sources/`, one absolute path per line, sorted.
fn source_listing(packages: &[PathBuf]) -> String {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path.display().to_string());
            }
        }
    }
    let mut files = Vec::new();
    for package in packages {
        walk(&package.join("Sources"), &mut files);
    }
    files.sort();
    files.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{AppBundleConfig, AppBundler, SOURCE_LISTING_STAMP, drop_stale_build_plan};
    use plist::{Dictionary, Value};
    use std::fs;

    #[test]
    fn home_app_id_can_match_the_host_project_name() {
        let temp = tempfile::tempdir().unwrap();
        let package = temp.path().join("package");
        let build = temp.path().join("swift-build");
        let payload = build.join("myapp_myapp.bundle/Resources/myapp");
        fs::create_dir_all(&package).unwrap();
        fs::create_dir_all(&payload).unwrap();
        fs::write(build.join(super::APP_RUNNER_TARGET), b"executable").unwrap();
        fs::write(payload.join("lxapp.json"), b"{\"appId\":\"myapp\"}").unwrap();
        let config = AppBundleConfig {
            bundle_id: "com.example.myapp".into(),
            bundle_name: "myapp".into(),
            app_name: "My App".into(),
            swift_product_name: "myapp".into(),
            deployment_target: "17.0".into(),
            info_plist_path: None,
            splash_ground: None,
            product_version: "0.2.5".into(),
            dev_bonjour: false,
        };
        let app =
            AppBundler::create_bundle_structure(&package, temp.path(), &build, &config).unwrap();
        assert_eq!(app, temp.path().join("myapp.app"));
        let info: Dictionary = plist::from_file(app.join("Info.plist")).unwrap();
        let executable = info["CFBundleExecutable"].as_string().unwrap();
        assert_eq!(fs::read(app.join(executable)).unwrap(), b"executable");
        assert_eq!(
            fs::read(app.join("myapp/lxapp.json")).unwrap(),
            b"{\"appId\":\"myapp\"}"
        );
    }

    #[test]
    fn device_sdk_metadata_replaces_stale_source_values() {
        let mut info = Dictionary::new();
        info.insert("DTPlatformName".into(), "iphonesimulator".into());
        super::insert_sdk_metadata(
            &mut info,
            "26.2",
            "23C57",
            "Xcode 26.3\nBuild version 17C529",
        )
        .unwrap();
        for (key, expected) in [
            ("DTPlatformName", "iphoneos"),
            ("DTSDKName", "iphoneos26.2"),
            ("DTSDKBuild", "23C57"),
            ("DTPlatformBuild", "23C57"),
            ("DTPlatformVersion", "26.2"),
            ("DTXcode", "2630"),
            ("DTXcodeBuild", "17C529"),
        ] {
            assert_eq!(info.get(key).and_then(Value::as_string), Some(expected));
        }
        assert!(super::insert_sdk_metadata(&mut info, "26.2", "23C57", "unexpected").is_err());
    }

    #[test]
    fn custom_info_plist_cannot_override_the_resolved_bundle_identifier() {
        let temp = tempfile::tempdir().expect("temp dir");
        let package = temp.path().join("package");
        let app = temp.path().join("Demo.app");
        fs::create_dir_all(&package).expect("package dir");
        fs::create_dir_all(&app).expect("app dir");

        let custom_path = package.join("Info.plist");
        let mut custom = Dictionary::new();
        custom.insert(
            "CFBundleIdentifier".to_string(),
            Value::String("com.example.demo".to_string()),
        );
        custom.insert(
            "NSCameraUsageDescription".to_string(),
            Value::String("Camera".to_string()),
        );
        custom.insert(
            "CFBundleShortVersionString".to_string(),
            Value::String("9.9.9".to_string()),
        );
        custom.insert(
            "CFBundleVersion".to_string(),
            Value::String("1".to_string()),
        );
        Value::Dictionary(custom)
            .to_file_xml(&custom_path)
            .expect("custom plist");

        let mut config = AppBundleConfig {
            bundle_id: "com.example.demo.dev".to_string(),
            bundle_name: "Demo".to_string(),
            app_name: "Demo".to_string(),
            swift_product_name: "Demo".to_string(),
            deployment_target: "17.0".to_string(),
            info_plist_path: Some(custom_path),
            splash_ground: None,
            product_version: "1.2.3".to_string(),
            dev_bonjour: false,
        };
        AppBundler::generate_info_plist(&package, &app, &config).expect("generate plist");

        let generated = Value::from_file(app.join("Info.plist")).expect("generated plist");
        let generated = generated.as_dictionary().expect("plist dictionary");
        assert!(generated.get("NSBonjourServices").is_none());

        config.dev_bonjour = true;
        AppBundler::generate_info_plist(&package, &app, &config).expect("generate dev plist");
        let dev_plist = Value::from_file(app.join("Info.plist")).expect("dev plist");
        let dev_plist = dev_plist.as_dictionary().expect("dev plist dictionary");
        assert_eq!(
            dev_plist
                .get("NSBonjourServices")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_string),
            Some("_lingxia-dev._tcp")
        );
        assert_eq!(
            generated
                .get("CFBundleIdentifier")
                .and_then(Value::as_string),
            Some("com.example.demo.dev")
        );
        assert_eq!(
            generated
                .get("CFBundleExecutable")
                .and_then(Value::as_string),
            Some(super::APP_RUNNER_TARGET)
        );
        assert_eq!(
            generated
                .get("NSCameraUsageDescription")
                .and_then(Value::as_string),
            Some("Camera")
        );
        assert_eq!(
            generated
                .get("CFBundleShortVersionString")
                .and_then(Value::as_string),
            Some("1.2.3")
        );
        assert_eq!(
            generated.get("CFBundleVersion").and_then(Value::as_string),
            Some("1002003")
        );
    }

    #[test]
    fn build_plan_is_dropped_when_a_local_package_gains_a_source_file() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("host");
        let sdk = temp.path().join("sdk");
        let scratch = temp.path().join("swift-build");
        let plan_dir = scratch.join("arm64-apple-ios/debug");
        fs::create_dir_all(root.join("Sources/Host")).unwrap();
        fs::create_dir_all(sdk.join("Sources/Platform/iOS")).unwrap();
        fs::create_dir_all(&plan_dir).unwrap();
        fs::write(root.join("Sources/Host/App.swift"), "").unwrap();
        fs::write(sdk.join("Sources/Platform/iOS/Bar.swift"), "").unwrap();
        fs::write(
            scratch.join("workspace-state.json"),
            serde_json::json!({"object": {"dependencies": [
                {"packageRef": {"kind": "fileSystem", "location": sdk}},
                {"packageRef": {"kind": "remoteSourceControl", "location": "https://example.com/x"}}
            ]}})
            .to_string(),
        )
        .unwrap();
        let plan = plan_dir.join("description.json");
        let manifest = scratch.join("debug.yaml");
        let build =
            |listing: String| fs::write(plan_dir.join(SOURCE_LISTING_STAMP), listing).unwrap();

        // A plan without a stamp is re-planned once.
        fs::write(&plan, "{}").unwrap();
        build(drop_stale_build_plan(&scratch, &plan_dir, &root).unwrap());
        assert!(!plan.exists());

        fs::write(&plan, "{}").unwrap();
        build(drop_stale_build_plan(&scratch, &plan_dir, &root).unwrap());
        assert!(plan.exists(), "an unchanged listing keeps the plan");

        // An edit to an existing file is SwiftPM's own business.
        fs::write(sdk.join("Sources/Platform/iOS/Bar.swift"), "let x = 1").unwrap();
        build(drop_stale_build_plan(&scratch, &plan_dir, &root).unwrap());
        assert!(plan.exists());

        fs::write(&manifest, "").unwrap();
        fs::write(sdk.join("Sources/Platform/iOS/HostChrome.swift"), "").unwrap();
        build(drop_stale_build_plan(&scratch, &plan_dir, &root).unwrap());
        assert!(!plan.exists(), "a new SDK source file drops the plan");
        assert!(!manifest.exists(), "and the manifest that caches it");

        // A manifest left by a failed build, whose description is already gone.
        fs::write(&manifest, "").unwrap();
        fs::write(sdk.join("Sources/Platform/iOS/Gate.swift"), "").unwrap();
        build(drop_stale_build_plan(&scratch, &plan_dir, &root).unwrap());
        assert!(
            !manifest.exists(),
            "a stale manifest goes without a description"
        );

        fs::write(&plan, "{}").unwrap();
        fs::remove_file(root.join("Sources/Host/App.swift")).unwrap();
        drop_stale_build_plan(&scratch, &plan_dir, &root).unwrap();
        assert!(!plan.exists(), "a removed root source file drops the plan");
    }
}
