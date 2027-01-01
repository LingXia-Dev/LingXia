use super::{
    BuildArtifacts, BuildConfig, Device, DeviceType, InstallConfig, Platform, RunConfig,
    project_named_artifact, resolve_cargo_target_dir, resolve_lingxia_target_dir,
};
use crate::cargo::{Artifact, HostBuild};
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use indicatif::{ProgressBar, ProgressStyle};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) mod dialog_operator;
mod doctor;
pub use doctor::doctor_checks;

const ARMV7: &str = "armv7-linux-androideabi";

/// Android platform implementation
pub struct AndroidPlatform;

impl AndroidPlatform {
    fn unsupported_target_error(target: &str) -> anyhow::Error {
        anyhow!(
            "Unsupported Android target: {}.\n\
Supported Rust target triples:\n\
  - aarch64-linux-android\n\
  - armv7-linux-androideabi",
            target
        )
    }

    /// Normalize Android target aliases to Rust target triples.
    fn normalize_target(target: &str) -> Option<&'static str> {
        match target {
            "aarch64-linux-android" | "arm64-v8a" => Some("aarch64-linux-android"),
            "armv7-linux-androideabi" | "armv7a-linux-androideabi" | "armeabi-v7a" => {
                Some("armv7-linux-androideabi")
            }
            _ => None,
        }
    }

    /// Whether a release build compiles the CPU raster for speed. 32-bit devices often have no
    /// Vulkan and draw every page on the CPU, even in a build with the GPU renderer, and the
    /// raster's 32-bit loops are slower than plain ones below opt-level 3.
    fn raster_for_speed(target: &str, gpu: bool) -> bool {
        !gpu || target == ARMV7
    }

    /// Map a Rust target triple to the matching Android ABI name (the form
    /// used in `lib/<abi>/` and `ndk.abiFilters`).
    fn target_to_abi(target: &str) -> Option<&'static str> {
        match target {
            "aarch64-linux-android" => Some("arm64-v8a"),
            "armv7-linux-androideabi" | "armv7a-linux-androideabi" => Some("armeabi-v7a"),
            _ => None,
        }
    }

    /// Materialize an init script that:
    ///   1. reads `lingxia.abis` and pins `ndk.abiFilters` on every
    ///      `com.android.application` project — the only place that can prune
    ///      .so contributed by transitive AARs from the final APK without
    ///      requiring the app's build script to opt in; and
    ///   2. (external projects only) injects the cached LingXia SDK Maven repo
    ///      into `dependencyResolutionManagement.repositories` via a
    ///      `settingsEvaluated` hook. Adding the repo here bypasses
    ///      `RepositoriesMode.FAIL_ON_PROJECT_REPOS` in settings.gradle.kts —
    ///      declaring it in a project build.gradle.kts would fail that mode.
    ///
    /// `sdk_maven_repo` is `Some(dir)` for external user projects (the cache
    /// dir containing `io/github/...`) and `None` inside the workspace, where
    /// the SDK resolves from a source/project dependency.
    fn write_abi_filter_init_script(sdk_maven_repo: Option<&Path>) -> Result<PathBuf> {
        const ABI_FILTER_BLOCK: &str = r#"
gradle.allprojects { proj ->
    proj.plugins.withId("com.android.application") {
        // finalizeDsl runs after the project's android {} block and before
        // variants lock. afterEvaluate is too late on AGP 8.9 ("It is too
        // late to set versionName").
        proj.androidComponents.finalizeDsl { ext ->
            def name = proj.findProperty("lingxia.versionName")
            def code = proj.findProperty("lingxia.versionCode")
            if (name != null && !name.toString().isEmpty()) {
                ext.defaultConfig.versionName = name.toString()
                proj.logger.lifecycle("[lingxia] versionName set to ${name}")
            }
            if (code != null && !code.toString().isEmpty()) {
                ext.defaultConfig.versionCode = code.toString().toInteger()
                proj.logger.lifecycle("[lingxia] versionCode set to ${code}")
            }
            // Here too, not when the plugin applies: the project's own
            // `abiFilters += ...` runs after that and would add its ABIs back.
            def raw = proj.findProperty("lingxia.abis")
            def abis = raw == null ? [] : raw.toString().split(',').collect { it.trim() }.findAll { it }
            if (!abis.isEmpty()) {
                ext.defaultConfig.ndk.abiFilters.clear()
                ext.defaultConfig.ndk.abiFilters.addAll(abis)
                proj.logger.lifecycle("[lingxia] abiFilters pinned to ${abis}")
            }
            def compileSdk = proj.findProperty("lingxia.compileSdk")
            if (compileSdk != null && !compileSdk.toString().isEmpty()) {
                ext.compileSdk = compileSdk.toString().toInteger()
                proj.logger.lifecycle("[lingxia] compileSdk set to ${compileSdk}")
            }
            def targetSdk = proj.findProperty("lingxia.targetSdk")
            if (targetSdk != null && !targetSdk.toString().isEmpty()) {
                ext.defaultConfig.targetSdk = targetSdk.toString().toInteger()
                proj.logger.lifecycle("[lingxia] targetSdk set to ${targetSdk}")
            }
            // lingxia.yaml's minSdk also sets the native API level: the two must agree.
            def minSdk = proj.findProperty("lingxia.minSdk")
            if (minSdk != null && !minSdk.toString().isEmpty()) {
                ext.defaultConfig.minSdk = minSdk.toString().toInteger()
                proj.logger.lifecycle("[lingxia] minSdk set to ${minSdk}")
            }
        }
        def overlay = proj.findProperty("lingxia.manifestOverlay")
        if (overlay != null && !overlay.toString().isEmpty()) {
            proj.androidComponents.onVariants(proj.androidComponents.selector().all()) { variant ->
                variant.sources.manifests.addStaticManifestFile(overlay.toString())
            }
        }
    }
}
"#;

        let mut script = String::from(ABI_FILTER_BLOCK);

        if let Some(repo) = sdk_maven_repo {
            // Gradle URIs use forward slashes even on Windows; escape backslashes
            // defensively so the Groovy string literal stays valid.
            let repo_uri = repo.to_string_lossy().replace('\\', "/");
            script.push_str(&format!(
                r#"
gradle.settingsEvaluated {{ settings ->
    settings.dependencyResolutionManagement {{
        repositories {{
            maven {{
                url = uri("{repo_uri}")
            }}
        }}
    }}
}}
"#
            ));
        }

        let path = env::temp_dir().join("lingxia-abi-filter.init.gradle");
        fs::write(&path, &script)
            .with_context(|| format!("Failed to write init script: {}", path.display()))?;
        Ok(path)
    }

    /// Create a new Android platform instance
    pub fn new() -> Self {
        Self
    }

    /// Detect Android NDK path from environment
    fn detect_ndk_path() -> Result<PathBuf> {
        if let Ok(value) = env::var("ANDROID_NDK_ROOT") {
            let path = PathBuf::from(&value);
            if path.exists() {
                return Ok(path);
            }
            return Err(anyhow!(
                "ANDROID_NDK_ROOT is set to '{}' but path does not exist",
                value
            ));
        }

        Err(anyhow!(
            "Android NDK not found. Set ANDROID_NDK_ROOT (for example: $ANDROID_SDK_ROOT/ndk/28.2.13676358)"
        ))
    }

    /// Get NDK host platform string (darwin-x86_64, linux-x86_64, windows-x86_64)
    fn get_ndk_host_platform() -> Result<&'static str> {
        #[cfg(target_os = "macos")]
        return Ok("darwin-x86_64");

        #[cfg(target_os = "linux")]
        return Ok("linux-x86_64");

        #[cfg(target_os = "windows")]
        return Ok("windows-x86_64");

        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        return Err(anyhow!("Unsupported host platform for Android NDK"));
    }

    /// Build Rust library for Android
    fn do_build_rust_library(&self, project_root: &Path, config: &BuildConfig) -> Result<()> {
        println!("{}", "Compiling native code...".cyan());

        let ndk_path = Self::detect_ndk_path()?;
        let host_platform = Self::get_ndk_host_platform()?;
        let toolchain_base = ndk_path.join(format!("toolchains/llvm/prebuilt/{}", host_platform));

        if !toolchain_base.exists() {
            return Err(anyhow!(
                "NDK toolchain not found at: {}",
                toolchain_base.display()
            ));
        }

        // Build for each target
        for target in &config.targets {
            self.build_rust_target(project_root, config, &ndk_path, &toolchain_base, target)?;
        }

        Ok(())
    }

    /// Build Rust for a specific target
    fn build_rust_target(
        &self,
        project_root: &Path,
        config: &BuildConfig,
        ndk_path: &Path,
        toolchain_base: &Path,
        target: &str,
    ) -> Result<()> {
        let normalized_target =
            Self::normalize_target(target).ok_or_else(|| Self::unsupported_target_error(target))?;
        let target = normalized_target;

        let lingxia_config = config
            .lingxia_config
            .as_ref()
            .ok_or_else(|| anyhow!("lingxia.yaml is required to build native libraries"))?;

        let rust_lib_name = lingxia_config
            .get_rust_lib_name()
            .ok_or_else(|| anyhow!("app.projectName is required in lingxia.yaml"))?;
        let rust_lib_dir = project_root.join(&rust_lib_name);
        let rust_manifest = rust_lib_dir.join("Cargo.toml");
        if !rust_manifest.exists() {
            return Err(anyhow!(
                "Rust library manifest not found: {}",
                rust_manifest.display()
            ));
        }
        // `android.gpu` decides per ABI; the GPU renderer is built in unless it says otherwise.
        let gpu = Self::target_to_abi(target).is_some_and(|abi| {
            lingxia_config
                .android
                .as_ref()
                .and_then(|android| android.gpu.as_ref())
                .is_none_or(|gpu| gpu.built_for(abi))
        });
        println!(
            "  • {target}: {}",
            if gpu { "GPU renderer" } else { "CPU only" }
        );

        // Get API level from config or default to 33 for arm64, 21 for armv7
        let default_api_level = if target == "armv7-linux-androideabi" {
            21
        } else {
            33
        };
        let api_level = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.android.as_ref())
            .map(|a| a.get_api_level())
            .unwrap_or(default_api_level);

        // On Windows the NDK clang wrappers are `.cmd` batch files; the
        // extension-less siblings are POSIX shell scripts that rustc cannot exec
        // as a linker (os error 193). llvm-ar needs no suffix (CreateProcess
        // appends `.exe`).
        let clang_ext = if cfg!(windows) { ".cmd" } else { "" };
        let (cc_bin, cxx_bin) = match target {
            "aarch64-linux-android" => (
                format!("aarch64-linux-android{}-clang{}", api_level, clang_ext),
                format!("aarch64-linux-android{}-clang++{}", api_level, clang_ext),
            ),
            "armv7-linux-androideabi" => (
                format!("armv7a-linux-androideabi{}-clang{}", api_level, clang_ext),
                format!("armv7a-linux-androideabi{}-clang++{}", api_level, clang_ext),
            ),
            _ => return Err(Self::unsupported_target_error(target)),
        };

        let target_dir = resolve_cargo_target_dir(project_root);
        let bin_dir = toolchain_base.join("bin");
        let clang = bin_dir.join(if cfg!(windows) { "clang.exe" } else { "clang" });
        let resource_output = Command::new(&clang)
            .arg("--print-resource-dir")
            .output()
            .with_context(|| format!("Failed to inspect NDK clang at {}", clang.display()))?;
        if !resource_output.status.success() {
            return Err(anyhow!(
                "NDK clang --print-resource-dir failed: {}",
                String::from_utf8_lossy(&resource_output.stderr).trim()
            ));
        }
        let resource_include = PathBuf::from(
            String::from_utf8(resource_output.stdout)
                .context("NDK clang resource directory was not UTF-8")?
                .trim(),
        )
        .join("include");
        let sysroot_include = toolchain_base.join("sysroot/usr/include");
        let target_include = sysroot_include.join(match target {
            "aarch64-linux-android" => "aarch64-linux-android",
            "armv7-linux-androideabi" => "arm-linux-androideabi",
            _ => unreachable!("target was normalized above"),
        });
        // `BINDGEN_EXTRA_CLANG_ARGS` is shell-split even on Windows. Use
        // forward slashes and quote each path so drive letters, backslashes,
        // and spaces in an SDK installation path survive that parse.
        let bindgen_include_args = [&resource_include, &sysroot_include, &target_include]
            .iter()
            .map(|dir| {
                let path = dir.to_string_lossy().replace('\\', "/");
                format!(r#"-I"{}""#, path)
            })
            .collect::<Vec<_>>()
            .join(" ");
        let bindgen_extra_clang_args = match env::var("BINDGEN_EXTRA_CLANG_ARGS") {
            Ok(existing) if !existing.trim().is_empty() => {
                format!("{} {}", existing.trim(), bindgen_include_args)
            }
            _ => bindgen_include_args,
        };
        let lib = Artifact::Lib {
            crate_type: "cdylib",
            package: None,
        };
        let build = HostBuild::new(config, "android", &rust_manifest, Some(target), lib);
        let build = if gpu {
            build.with_feature("android-gpu")
        } else {
            build
        };
        let build = if Self::raster_for_speed(target, gpu) {
            build.cpu_raster()
        } else {
            build
        };
        build.run(|cmd| {
            // Set Android NDK environment variables
            cmd.env("ANDROID_NDK_ROOT", ndk_path);
            cmd.env("ANDROID_API_LEVEL", api_level.to_string());

            // Clear macOS SDK pollution
            cmd.env_remove("SDKROOT");
            cmd.env_remove("MACOSX_DEPLOYMENT_TARGET");

            // Set target-specific toolchain
            let ar_path = bin_dir.join("llvm-ar");
            let cc_path = bin_dir.join(&cc_bin);
            let cxx_path = bin_dir.join(&cxx_bin);

            let target_upper = target.to_uppercase().replace('-', "_");
            let target_env = target.replace('-', "_");
            cmd.env(format!("AR_{}", target_env), &ar_path);
            cmd.env(format!("CARGO_TARGET_{}_LINKER", target_upper), &cc_path);
            cmd.env(format!("CC_{}", target_env), &cc_path);
            cmd.env(format!("CXX_{}", target_env), &cxx_path);
            // NDK r28's sysroot omits Clang builtin headers such as
            // stdbool.h. Bindgen uses the host libclang, so give it both
            // the NDK resource headers and target sysroot explicitly.
            // Scope the extra includes to bindgen only: a global CPATH
            // would also reach every cc invocation in this build and can
            // reorder NDK header resolution (seen as rong_quickjs_sys
            // failing on NDK r27 with unknown fixed-width int types).
            cmd.env("BINDGEN_EXTRA_CLANG_ARGS", &bindgen_extra_clang_args);
            // Bindgen checks the target-qualified variable first during a
            // cross-compile. Cargo can provide that variable independently,
            // so set it explicitly instead of relying on the generic
            // fallback.
            cmd.env(
                format!("BINDGEN_EXTRA_CLANG_ARGS_{}", target_env),
                &bindgen_extra_clang_args,
            );

            // Old Android (API < 23) requires DT_HASH, not just DT_GNU_HASH.
            // Rust's armv7 target disables NEON; enabling it lets LLVM vectorize the
            // raster's pixel loops. Cores without NEON (Tegra 2 era) cannot load the library.
            if target == ARMV7 {
                cmd.env(
                    format!("CARGO_TARGET_{}_RUSTFLAGS", target_upper),
                    "-C link-arg=-Wl,--hash-style=both -C target-feature=+neon",
                );
            }
        })?;

        // Copy .so file to jniLibs directory
        let profile_dir = if matches!(config.profile, super::BuildProfile::Release) {
            "release"
        } else {
            "debug"
        };
        let (_, lib_name) = crate::cargo::crate_and_lib_name(&rust_manifest)?;
        let so_path = target_dir
            .join(target)
            .join(profile_dir)
            .join(format!("lib{lib_name}.so"));

        if so_path.exists() {
            let abi = match target {
                "aarch64-linux-android" => "arm64-v8a",
                "armv7-linux-androideabi" => "armeabi-v7a",
                _ => return Err(anyhow!("Unknown ABI for target: {}", target)),
            };
            let android_root = super::detector::resolve_android_dir(project_root);
            let jni_dir = android_root.join(format!("app/src/main/jniLibs/{}", abi));
            std::fs::create_dir_all(&jni_dir)?;
            let dest = jni_dir.join("liblingxia.so");
            std::fs::copy(&so_path, &dest)?;
        }

        Ok(())
    }

    /// Build Gradle project
    fn build_gradle(
        &self,
        project_root: &Path,
        config: &BuildConfig,
        res_overlay: &ResOverlay,
        sdk_maven_repo: Option<&Path>,
    ) -> Result<PathBuf> {
        let artifact_kind = if config.android_aab { "AAB" } else { "APK" };
        println!("{}", format!("Building {artifact_kind}...").cyan());

        let gradlew = if cfg!(windows) {
            project_root.join("gradlew.bat")
        } else {
            project_root.join("gradlew")
        };

        if !gradlew.exists() {
            return Err(anyhow!(
                "Gradle wrapper not found at: {}",
                gradlew.display()
            ));
        }

        let task = match (config.profile, config.android_aab) {
            (super::BuildProfile::Debug, false) => "assembleDebug",
            (super::BuildProfile::Release, false) => "assembleRelease",
            (super::BuildProfile::Debug, true) => "bundleDebug",
            (super::BuildProfile::Release, true) => "bundleRelease",
        };

        // Inject env overrides via Gradle project properties. Android
        // projects are expected to consume these in app/build.gradle(.kts).
        // Empty suffix props are still passed so the build is deterministic.
        let app_id_suffix = config
            .resolved_env
            .effective_package_id_suffix()
            .unwrap_or("");
        let application_id = config
            .lingxia_config
            .as_ref()
            .ok_or_else(|| anyhow!("lingxia.yaml is required to build Android"))?
            .resolved_package_id("android")?;
        let app_id_arg = format!("-Plingxia.applicationIdSuffix={app_id_suffix}");
        let application_id_arg = format!("-Plingxia.applicationId={application_id}");
        let app_name_arg = "-Plingxia.appName=@string/lx_app_name".to_string();
        let os_version = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.app.as_ref())
            .map(|app| crate::platform::app_version::os_package_version(&app.product_version))
            .transpose()?;

        // Translate Rust targets back to Android ABI names so we can pass them
        // to Gradle. The init script below uses this to constrain the merged
        // APK's `lib/<abi>/` set, including .so contributed by transitive AARs
        // (mlkit, camera, etc.) — which native target selection alone cannot control.
        let abis: Vec<&str> = config
            .targets
            .iter()
            .filter_map(|t| Self::target_to_abi(t))
            .collect();
        let abis_arg = format!("-Plingxia.abis={}", abis.join(","));
        let init_script_path = Self::write_abi_filter_init_script(sdk_maven_repo)?;
        let init_script_arg_value = init_script_path.to_string_lossy().to_string();

        let mut command = Command::new(&gradlew);
        command
            .arg(task)
            .arg(app_id_arg)
            .arg(application_id_arg)
            .arg(app_name_arg)
            .arg(abis_arg);
        if let Some(android) = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.android.as_ref())
        {
            for (name, level) in [
                ("minSdk", android.min_sdk),
                ("targetSdk", android.target_sdk),
                ("compileSdk", android.compile_sdk),
            ] {
                if let Some(level) = level {
                    command.arg(format!("-Plingxia.{name}={level}"));
                }
            }
        }
        if config.android_aab {
            let host = project_root.join("app/src/main/AndroidManifest.xml");
            let manifest = fs::read_to_string(&host)
                .with_context(|| format!("Failed to read {}", host.display()))?;
            let manifest = play_manifest_overlay(&manifest)
                .with_context(|| format!("Failed to parse {}", host.display()))?;
            let overlay = res_overlay
                .res_overlay_dir
                .with_file_name("play-AndroidManifest.xml");
            write_overlay_file(&overlay, manifest.as_bytes())?;
            command.arg(format!("-Plingxia.manifestOverlay={}", overlay.display()));
        }
        // Without capabilities.webview the app leaves the SDK's WebView module out.
        let webview = config
            .lingxia_config
            .as_ref()
            .is_some_and(crate::config::LingXiaConfig::webview_enabled);
        command.arg(format!("-Plingxia.webview={webview}"));
        if let Some(os_version) = &os_version {
            command.arg(format!("-Plingxia.versionName={}", os_version.marketing));
            command.arg(format!("-Plingxia.versionCode={}", os_version.build));
        }
        command
            .arg("-I")
            .arg(&init_script_arg_value)
            .current_dir(project_root);

        // Pin the SDK coordinate version to the version we fetched so the app
        // template's `io.github.lingxia-dev:lingxia:<v>` resolves from the
        // injected cache repo without version skew.
        if sdk_maven_repo.is_some() {
            command.arg(format!(
                "-Plingxia.sdkVersion={}",
                crate::sdk_cache::project_sdk_version(project_root)
            ));
        }
        command.arg(format!(
            "-Plingxia.resOverlayDir={}",
            res_overlay.res_overlay_dir.to_string_lossy()
        ));
        if let Some(icons) = &res_overlay.icons {
            // Manifest placeholders need both icon and roundIcon resolved.
            // For projects without a round icon, fall back to the standard
            // icon so the placeholder still resolves to something valid.
            let round_resource = if icons.has_round_icon {
                format!("{}_round", icons.icon_resource_name)
            } else {
                icons.icon_resource_name.clone()
            };
            command.arg(format!(
                "-Plingxia.appIcon=@mipmap/{}",
                icons.icon_resource_name
            ));
            command.arg(format!("-Plingxia.appRoundIcon=@mipmap/{round_resource}"));
        }
        if res_overlay.has_splash {
            command.arg(format!(
                "-Plingxia.splashTheme=@style/{}",
                crate::splash::ANDROID_SPLASH_THEME
            ));
        }
        command.arg(format!(
            "-Plingxia.launchOrientation={}",
            launch_orientation(&config.project_root, config.lingxia_config.as_ref())?
        ));
        let status = command.status().context("Failed to execute gradlew")?;

        if !status.success() {
            return Err(anyhow!("Gradle build failed"));
        }

        // Find the built artifact (AAB for Play, APK for sideload).
        let profile_name = config.profile.as_str();
        if config.android_aab {
            let aab_path = project_root
                .join("app")
                .join("build")
                .join("outputs")
                .join("bundle")
                .join(profile_name)
                .join(format!("app-{}.aab", profile_name));

            if !aab_path.exists() {
                return Err(anyhow!("AAB not found at: {}", aab_path.display()));
            }

            return Ok(aab_path);
        }

        let apk_path = project_root
            .join("app")
            .join("build")
            .join("outputs")
            .join("apk")
            .join(profile_name)
            .join(format!("app-{}.apk", profile_name));

        if !apk_path.exists() {
            return Err(anyhow!("APK not found at: {}", apk_path.display()));
        }

        Ok(apk_path)
    }

    /// Auto-detect APK path from build output
    fn auto_detect_apk(&self, android_root: &Path) -> Result<PathBuf> {
        let debug_apk = android_root.join("app/build/outputs/apk/debug/app-debug.apk");
        let release_apk = android_root.join("app/build/outputs/apk/release/app-release.apk");

        if release_apk.exists() {
            Ok(release_apk)
        } else if debug_apk.exists() {
            Ok(debug_apk)
        } else {
            Err(anyhow!(
                "No APK found. Build the project first with 'lingxia build'"
            ))
        }
    }
}

impl Platform for AndroidPlatform {
    fn build(&self, config: &BuildConfig) -> Result<BuildArtifacts> {
        // Resolve Android project directory (handle multi-platform layout)
        let android_root = super::detector::resolve_android_dir(&config.project_root);
        let app_link_hosts = config.resolved_env.app_link_hosts.as_slice();
        sync_android_manifest(&android_root, |manifest| {
            const MIC: &str = "<uses-permission android:name=\"android.permission.RECORD_AUDIO\" /> <!-- LingXia microphone -->\n    ";
            let clean = manifest.replace(MIC, "");
            Ok(
                if config.records() && !clean.contains("android.permission.RECORD_AUDIO") {
                    clean.replacen("<application", &format!("{MIC}<application"), 1)
                } else {
                    clean
                },
            )
        })?;
        if sync_android_app_links(&android_root, app_link_hosts)? {
            println!(
                "{} Synced Android AppLinks to AndroidManifest.xml",
                "[Android]".cyan()
            );
        }
        let web_credential_hosts = config.resolved_env.web_credential_hosts.as_slice();
        if sync_android_web_credentials(&android_root, web_credential_hosts)? {
            println!(
                "{} Synced Android web credentials to AndroidManifest.xml",
                "[Android]".cyan()
            );
        }

        // Build Rust libraries (skipped when the orchestrator already ran
        // Phase 1 via `build_rust_library`).
        if !config.skip_native_build {
            self.do_build_rust_library(&config.project_root, config)?;
        }

        // Stage build-time overlay resources (product name, env icons, splash)
        // outside the source tree and let Gradle merge them via
        // sourceSets.main.res.srcDirs. No source-tree mutation.
        let res_overlay = prepare_res_overlay(&android_root, config)?;

        // External user projects don't have the SDK in their source tree, so
        // fetch the published Maven artifact (verified, cached) and inject it
        // as a repository at build time. Inside the workspace, the SDK resolves
        // from `project(":lingxia")` with no network.
        let sdk_maven_repo = if super::is_inside_lingxia_workspace(&config.project_root) {
            None
        } else {
            Some(crate::sdk_cache::ensure_project_sdk(
                &config.project_root,
                crate::sdk_cache::SdkPlatform::Android,
            )?)
        };

        drop_case_stale_asset_intermediates(&android_root)?;
        // Build Gradle project
        let gradle_artifact = self.build_gradle(
            &android_root,
            config,
            &res_overlay,
            sdk_maven_repo.as_deref(),
        )?;
        verify_packaged_assets(
            &android_root.join(super::detector::ANDROID_ASSETS_REL_PATH),
            &gradle_artifact,
        )?;
        let apk_path = project_named_artifact(
            &gradle_artifact,
            config.lingxia_config.as_ref(),
            config.resolved_env.version,
        )?;

        Ok(BuildArtifacts::Android { apk_path })
    }

    fn build_rust_library(&self, config: &BuildConfig) -> Result<()> {
        self.do_build_rust_library(&config.project_root, config)
    }

    fn hoists_native_build(&self) -> bool {
        true
    }

    fn install(&self, config: &InstallConfig) -> Result<()> {
        // Resolve Android project directory
        let android_root = super::detector::resolve_android_dir(&config.project_root);

        // Determine APK path: use provided path or auto-detect
        let apk_path = if let Some(ref path) = config.artifact_path {
            path.clone()
        } else {
            self.auto_detect_apk(&android_root)?
        };

        if !apk_path.exists() {
            return Err(anyhow!("APK not found at: {}", apk_path.display()));
        }
        if apk_path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("aab"))
        {
            return Err(anyhow!(
                "{} is an Android App Bundle, which only a store installs; install the .apk instead",
                apk_path.display()
            ));
        }

        // Get APK file size
        let file_size = std::fs::metadata(&apk_path).map(|m| m.len()).unwrap_or(0);
        let size_mb = file_size as f64 / 1024.0 / 1024.0;

        let device_id = resolve_adb_device_id(config.device_id.as_deref())?;

        if config.reinstall {
            let spinner = (!config.quiet).then(|| {
                let spinner = ProgressBar::new_spinner();
                spinner.set_style(
                    ProgressStyle::default_spinner()
                        .template("{spinner:.cyan} {msg}")
                        .unwrap()
                        .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"),
                );
                spinner.enable_steady_tick(std::time::Duration::from_millis(80));
                spinner
            });
            let package_id = config
                .application_id
                .clone()
                .or_else(|| infer_android_package_id_for_uninstall(&config.project_root));
            if let Some(package_id) = package_id {
                if let Some(spinner) = spinner.as_ref() {
                    spinner.set_message(format!("Uninstalling {package_id}..."));
                }
                if let Err(err) = adb_uninstall_package(Some(device_id.as_str()), &package_id) {
                    eprintln!(
                        "{} failed to uninstall {} before install: {}",
                        "Warning:".yellow(),
                        package_id,
                        err
                    );
                }
            } else {
                eprintln!(
                    "{} could not resolve Android package id for --reinstall; continuing install",
                    "Warning:".yellow()
                );
            }
            if let Some(spinner) = spinner {
                spinner.finish_and_clear();
            }
        }

        if !config.quiet {
            println!("Installing ({:.1} MB) with adb...", size_mb);
        }
        install_with_adb(Some(device_id.as_str()), &apk_path, file_size, config.quiet)?;
        println!("{} APK → {}", "✓ Installed".green(), apk_path.display());
        Ok(())
    }

    fn uninstall(&self, package_id: &str, device_id: Option<&str>) -> Result<()> {
        let device_id = resolve_adb_device_id(device_id)?;
        adb_uninstall_package(Some(device_id.as_str()), package_id)?;

        Ok(())
    }

    fn run(&self, config: &RunConfig) -> Result<()> {
        let device_id = resolve_adb_device_id(config.device_id.as_deref())?;
        let base_id = config.package_id.as_str();

        // Gradle's `applicationIdSuffix` (env=dev) only changes
        // the *application* id on device — Kotlin/Java class FQCNs stay
        // canonical. Auto-detect which variant is installed so callers don't
        // have to track env state.
        let installed_id = resolve_installed_app_id(
            Some(device_id.as_str()),
            base_id,
            config.application_id.as_deref(),
        )?
        .ok_or_else(|| {
            anyhow!(
                "No installed package matching {base_id} (or {base_id}.<env>) on device. \
                     Run `lingxia device install` first."
            )
        })?;

        let class_fqcn = config
            .main_activity
            .clone()
            .unwrap_or_else(|| format!("{base_id}.MainActivity"));
        let activity = format!("{installed_id}/{class_fqcn}");

        let mut args = if config.restart {
            vec!["am", "start", "-S", "-n", activity.as_str()]
        } else {
            vec!["am", "start", "-n", activity.as_str()]
        };
        if let Some(token) = config
            .dev_bootstrap
            .as_deref()
            .filter(|t| !t.trim().is_empty())
        {
            args.extend(["--es", "lxDevBootstrap", token]);
        }

        let output = adb_command(Some(&device_id))
            .arg("shell")
            .args(args)
            .output()
            .with_context(|| {
                format!(
                    "Failed to run adb shell am start for {activity}. Check the device connection."
                )
            })?;
        check_am_start(
            &activity,
            output.status.success(),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        )?;

        println!("{}", "✓ App launched".green());

        Ok(())
    }

    fn list_devices(&self) -> Result<Vec<Device>> {
        list_adb_devices()
    }
}

/// Result of staging build-time res overlay resources. The Gradle template
/// reads all of it:
/// - `res_overlay_dir` is added to `sourceSets.main.res.srcDirs` so AGP picks
///   up the new (uniquely-named) resources.
/// - `icons.icon_resource_name` (e.g. `ic_launcher_lingxia_env`) flows into
///   the manifest via `manifestPlaceholders`, swapping which icon the launcher
///   shows. We deliberately *don't* override the existing `ic_launcher.xml`
///   in place — Gradle's resource merger treats duplicate qualified names as
///   build errors, not silent overrides.
/// - `has_splash` swaps the launcher activity's theme to the generated splash
///   theme through the `lxSplashTheme` manifest placeholder.
struct ResOverlay {
    res_overlay_dir: PathBuf,
    icons: Option<LauncherIconNames>,
    has_splash: bool,
}

struct LauncherIconNames {
    icon_resource_name: String,
    has_round_icon: bool,
}

/// Files Gradle leaves out of the package by design: VCS and OS clutter.
fn ignored_asset(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        ".svn" | ".git" | ".ds_store" | "cvs" | "thumbs.db" | "picasa.ini"
    ) || lower.ends_with(".scc")
        || lower.ends_with('~')
}

/// Every file staged under `assets_dir` must be in the built APK or AAB. Gradle's asset
/// filter drops paths by name without a word, and an lxapp missing a file fails only on
/// the device, so a host project with a narrower filter fails here instead.
fn verify_packaged_assets(assets_dir: &Path, artifact: &Path) -> Result<()> {
    if !assets_dir.is_dir() {
        return Ok(());
    }
    let mut staged = Vec::new();
    collect_asset_files(assets_dir, assets_dir, &mut staged)?;
    if staged.is_empty() {
        return Ok(());
    }
    let prefix = if artifact.extension().is_some_and(|ext| ext == "aab") {
        "base/assets/"
    } else {
        "assets/"
    };
    let file = fs::File::open(artifact)
        .with_context(|| format!("Failed to open {}", artifact.display()))?;
    let archive = zip::ZipArchive::new(file)
        .with_context(|| format!("Failed to read {}", artifact.display()))?;
    let packaged: std::collections::HashSet<String> = archive
        .file_names()
        .filter_map(|name| Some(name.ok()?.strip_prefix(prefix)?.to_owned()))
        .collect();
    let missing: Vec<&String> = staged
        .iter()
        .filter(|path| !packaged.contains(*path))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let shown: Vec<&str> = missing.iter().take(5).map(|path| path.as_str()).collect();
    Err(anyhow!(
        "{} staged asset file(s) are missing from {}, e.g. {}. The host app's asset filter dropped them \
         (Android's default skips `_`-prefixed directories and dotfiles); set \
         `androidResources.ignoreAssetsPatterns` in app/build.gradle.kts as `lingxia new` generates it",
        missing.len(),
        artifact.display(),
        shown.join(", ")
    ))
}

/// AGP's incremental asset outputs keep a directory under the casing it was first written with.
/// On a case-insensitive file system, a staged path renamed only by case leaves the old casing
/// there, and the incremental package adds the renamed entry twice ("already contains entry").
/// Such outputs, and the incremental state built on them, are dropped so the next build merges
/// and packages the assets whole.
fn drop_case_stale_asset_intermediates(android_root: &Path) -> Result<bool> {
    let assets = android_root.join(super::detector::ANDROID_ASSETS_REL_PATH);
    let intermediates = android_root.join("app/build/intermediates");
    if !assets.is_dir() || !intermediates.is_dir() {
        return Ok(false);
    }
    // Layout: <kind>/<variant>/<task>/[out/assets]; compressed files carry a `.jar` suffix.
    let outputs = [
        ("assets", "", ""),
        ("compressed_assets", "out/assets", ".jar"),
    ];
    let mut stale = false;
    for (kind, inner, suffix) in outputs {
        for variant in subdirs(&intermediates.join(kind))? {
            for task in subdirs(&variant)? {
                let built = if inner.is_empty() {
                    task
                } else {
                    task.join(inner)
                };
                if built.is_dir() && differs_in_case(&assets, &built, suffix)? {
                    stale = true;
                }
            }
        }
    }
    if !stale {
        return Ok(false);
    }
    let mut dropped = vec![
        intermediates.join("assets"),
        intermediates.join("compressed_assets"),
    ];
    for state in subdirs(&intermediates.join("incremental"))? {
        let name = state
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with("package") || (name.starts_with("merge") && name.ends_with("Assets")) {
            dropped.push(state);
        }
    }
    for dir in dropped {
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .with_context(|| format!("Failed to remove {}", dir.display()))?;
        }
    }
    println!(
        "  {} assets renamed by case: rebuilding Gradle's asset outputs",
        "✓".green()
    );
    Ok(true)
}

fn subdirs(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("Failed to read {}", dir.display()))? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            out.push(entry.path());
        }
    }
    Ok(out)
}

/// Whether an entry under `built` names a `staged` entry with other casing; built files may
/// carry `suffix`.
fn differs_in_case(staged: &Path, built: &Path, suffix: &str) -> Result<bool> {
    let mut names = std::collections::HashMap::new();
    for entry in
        fs::read_dir(staged).with_context(|| format!("Failed to read {}", staged.display()))?
    {
        let name = entry?.file_name().to_string_lossy().into_owned();
        names.insert(name.to_lowercase(), name);
    }
    for entry in
        fs::read_dir(built).with_context(|| format!("Failed to read {}", built.display()))?
    {
        let entry = entry?;
        let is_dir = entry.file_type()?.is_dir();
        let raw = entry.file_name().to_string_lossy().into_owned();
        let name = if is_dir {
            raw.as_str()
        } else {
            raw.strip_suffix(suffix).unwrap_or(&raw)
        };
        let Some(exact) = names.get(&name.to_lowercase()) else {
            continue;
        };
        if exact != name {
            return Ok(true);
        }
        let staged_entry = staged.join(exact);
        if is_dir && staged_entry.is_dir() && differs_in_case(&staged_entry, &entry.path(), suffix)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn collect_asset_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("Failed to read {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        if ignored_asset(&name.to_string_lossy()) {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_asset_files(root, &path, out)?;
        } else if let Ok(relative) = path.strip_prefix(root) {
            out.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// Permissions of the SDK that Google Play grants only to an app built around them: updating
/// itself is Play's job there, and picking a photo needs no read access.
const PLAY_RESTRICTED_PERMISSIONS: [&str; 4] = [
    "android.permission.REQUEST_INSTALL_PACKAGES",
    "android.permission.READ_MEDIA_IMAGES",
    "android.permission.READ_MEDIA_VIDEO",
    "android.permission.READ_MEDIA_VISUAL_USER_SELECTED",
];

/// The manifest merged over a Play bundle's: it drops [`PLAY_RESTRICTED_PERMISSIONS`], except
/// what the host's own manifest declares.
fn play_manifest_overlay(host_manifest: &str) -> Result<String> {
    const ANDROID: &str = "http://schemas.android.com/apk/res/android";
    const TOOLS: &str = "http://schemas.android.com/tools";
    let host = roxmltree::Document::parse(host_manifest)?;
    let declared: Vec<&str> = host
        .root_element()
        .children()
        .filter(|node| {
            node.tag_name().name().starts_with("uses-permission")
                && node.attribute((TOOLS, "node")) != Some("remove")
        })
        .filter_map(|node| node.attribute((ANDROID, "name")))
        .collect();
    let keeps = |permission: &str| {
        declared.contains(&permission)
            // Android 14's "Select photos" answer, which goes with the other two.
            || permission.ends_with("READ_MEDIA_VISUAL_USER_SELECTED")
                && declared
                    .iter()
                    .any(|name| PLAY_RESTRICTED_PERMISSIONS[1..3].contains(name))
    };
    let mut xml = format!("<manifest xmlns:android=\"{ANDROID}\" xmlns:tools=\"{TOOLS}\">\n");
    for permission in PLAY_RESTRICTED_PERMISSIONS {
        if !keeps(permission) {
            xml.push_str(&format!(
                "    <uses-permission android:name=\"{permission}\" tools:node=\"remove\" />\n"
            ));
        }
    }
    xml.push_str("</manifest>\n");
    Ok(xml)
}

/// The `android:screenOrientation` the launcher activity should declare,
/// resolved from the home lxapp's entry-page config at build time.
///
/// The launch face must come up in the orientation the home page will
/// actually use: pages default to portrait and apply it once the runtime
/// opens them, but everything before that — the OS splash window and the
/// bootstrap activity — follows the manifest, and an unspecified manifest
/// follows the sensor. A device lying flat then launches landscape and
/// rotates to portrait mid-splash, which both looks broken and leaves any
/// WebView warmed while hidden with a stale visual viewport from the
/// landscape beat.
///
/// Every failure path lands on "portrait" because that is the runtime's own
/// page default; a host whose entry page's config sets `orientation: 'auto'`
/// or `landscape` gets the matching manifest value instead.
fn launch_orientation(
    project_root: &Path,
    config: Option<&crate::config::LingXiaConfig>,
) -> Result<&'static str> {
    const DEFAULT: &str = "portrait";
    let Some(config) = config else {
        return Ok(DEFAULT);
    };
    let Some(lxapp_dir) = crate::host_assets::resolve_home_bundle_dir(project_root, config)? else {
        return Ok(DEFAULT);
    };
    // pages[0] is the entry page; its View's config is what the runtime will apply.
    let entry_page_config = crate::lxapp::read_manifest(&lxapp_dir, "lxapp.json")
        .ok()
        .and_then(|manifest| {
            let page_path = manifest
                .get("pages")?
                .get(0)?
                .get("path")?
                .as_str()?
                .to_owned();
            crate::lxapp::page_config::read(&lxapp_dir, &page_path)
                .ok()
                .flatten()
        });
    Ok(
        match entry_page_config
            .as_ref()
            .and_then(|page| page.orientation())
        {
            Some("landscape") => "sensorLandscape",
            Some("auto") => "unspecified",
            _ => DEFAULT,
        },
    )
}

/// Stage the build-time res overlay (product-name strings, env launcher
/// icons, splash) outside the source tree. Always produced: the launcher
/// label is `@string/lx_app_name` from this overlay, so yaml stays the
/// source of truth without mutating `values/strings.xml`.
///
/// Nothing under the user's git tree is modified, so SIGKILL/abort can never
/// leave the project dirty.
fn prepare_res_overlay(android_root: &Path, config: &BuildConfig) -> Result<ResOverlay> {
    let splash_config = config
        .lingxia_config
        .as_ref()
        .and_then(|c| c.splash.as_ref());
    let badge = android_env_icon_badge(config.resolved_env.version);
    let app = config
        .lingxia_config
        .as_ref()
        .and_then(|c| c.app.as_ref())
        .ok_or_else(|| anyhow!("lingxia.yaml is required to build Android"))?;

    // Stage under target/lingxia/android/overlay/<env>/res. Gradle's `clean`
    // won't touch this, but we wipe per-env on every build so stale resources
    // never leak.
    let staging_root = resolve_lingxia_target_dir(&config.project_root)
        .join("android")
        .join("overlay")
        .join(config.resolved_env.version.as_str());
    let staging_res = staging_root.join("res");
    if staging_root.exists() {
        fs::remove_dir_all(&staging_root)
            .with_context(|| format!("Failed to clean {}", staging_root.display()))?;
    }

    let icons = match badge {
        Some((badge, accent)) => stage_env_icon_overlay(android_root, &staging_res, badge, accent)?,
        None => None,
    };

    let mut has_splash = false;
    if let Some(splash_config) = splash_config {
        let theme_id = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.theme.as_ref())
            .and_then(|t| t.id());
        let resolved =
            crate::splash::ResolvedSplash::resolve(&config.project_root, splash_config, theme_id)?;
        crate::splash::stage_android_res(&resolved, &staging_res)?;
        has_splash = true;
    }

    crate::product_i18n::write_android_overlay(&staging_res, app.display_name())?;
    write_asset_statements(&staging_res, &config.resolved_env.web_credential_hosts)?;
    crate::product_i18n::write_android_locale_config(&staging_res, &app.product_languages())?;
    if let Some(text) = crate::sdk_text::load(&config.project_root, &app.product_languages())? {
        text.write_android_overlay(&staging_res)?;
    }
    Ok(ResOverlay {
        res_overlay_dir: staging_res,
        icons,
        has_splash,
    })
}

/// Write the badged env launcher icons into the staging res dir.
/// Returns `None` when the project has no badgeable adaptive icon.
fn stage_env_icon_overlay(
    android_root: &Path,
    staging_res: &Path,
    badge: &str,
    accent: &str,
) -> Result<Option<LauncherIconNames>> {
    let res_dir = android_root.join("app/src/main/res");
    let icon_path = res_dir.join("mipmap-anydpi-v26/ic_launcher.xml");
    let round_icon_path = res_dir.join("mipmap-anydpi-v26/ic_launcher_round.xml");
    if !icon_path.exists() {
        return Ok(None);
    }

    let icon_content = fs::read_to_string(&icon_path)
        .with_context(|| format!("Failed to read {}", icon_path.display()))?;
    let foreground = extract_adaptive_icon_foreground(&icon_content)
        .unwrap_or_else(|| "@mipmap/ic_launcher_foreground".to_string());
    let background = extract_adaptive_icon_background(&icon_content)
        .unwrap_or_else(|| "@color/ic_launcher_background".to_string());
    if !mipmap_resource_exists(&res_dir, &foreground) {
        return Ok(None);
    }

    let icon_resource_name = "ic_launcher_lingxia_env".to_string();
    let round_icon_resource_name = format!("{icon_resource_name}_round");
    let adaptive_icon = android_env_adaptive_icon_xml(&background);
    write_overlay_file(
        &staging_res.join(format!("mipmap-anydpi-v26/{icon_resource_name}.xml")),
        adaptive_icon.as_bytes(),
    )?;
    let has_round_icon = round_icon_path.exists();
    if has_round_icon {
        write_overlay_file(
            &staging_res.join(format!("mipmap-anydpi-v26/{round_icon_resource_name}.xml")),
            adaptive_icon.as_bytes(),
        )?;
    }
    write_overlay_file(
        &staging_res.join("drawable/lingxia_env_icon_foreground.xml"),
        android_env_icon_foreground_xml(&foreground, accent, badge).as_bytes(),
    )?;

    Ok(Some(LauncherIconNames {
        icon_resource_name,
        has_round_icon,
    }))
}

fn write_overlay_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    fs::write(path, bytes).with_context(|| format!("Failed to write {}", path.display()))
}

/// Check whether the launcher foreground reference resolves under any
/// density bucket. Earlier versions only probed `mipmap-mdpi`, which broke
/// projects that ship icons in higher-density buckets only.
fn mipmap_resource_exists(res_dir: &Path, drawable_ref: &str) -> bool {
    let Some(name) = drawable_ref.strip_prefix("@mipmap/") else {
        // `@drawable/...` or anything custom: assume the user knows what they
        // are doing; AGP will fail link-time with a clear error otherwise.
        return true;
    };
    const DENSITY_DIRS: &[&str] = &[
        "mipmap-mdpi",
        "mipmap-hdpi",
        "mipmap-xhdpi",
        "mipmap-xxhdpi",
        "mipmap-xxxhdpi",
        "mipmap-anydpi",
        "mipmap-anydpi-v26",
    ];
    const EXTS: &[&str] = &["webp", "png", "xml"];
    DENSITY_DIRS.iter().any(|density| {
        EXTS.iter()
            .any(|ext| res_dir.join(format!("{density}/{name}.{ext}")).exists())
    })
}

fn android_env_icon_badge(version: crate::config::AppEnv) -> Option<(&'static str, &'static str)> {
    match version {
        crate::config::AppEnv::Dev => Some(("D", "#D32F2F")),
        crate::config::AppEnv::Prod => None,
    }
}

fn extract_adaptive_icon_foreground(content: &str) -> Option<String> {
    extract_adaptive_icon_drawable(content, "foreground")
}

fn extract_adaptive_icon_background(content: &str) -> Option<String> {
    extract_adaptive_icon_drawable(content, "background")
}

fn extract_adaptive_icon_drawable(content: &str, tag_name: &str) -> Option<String> {
    let tag_start = content.find(&format!("<{tag_name}"))?;
    let tag_end = content[tag_start..].find('>')? + tag_start;
    let tag = &content[tag_start..tag_end];
    let attr_start = tag.find("android:drawable=")? + "android:drawable=".len();
    let quote = tag.as_bytes().get(attr_start).copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let value_start = attr_start + 1;
    let value_end = tag[value_start..].find(quote as char)? + value_start;
    Some(tag[value_start..value_end].to_string())
}

fn android_env_adaptive_icon_xml(background: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="{background}" />
    <foreground android:drawable="@drawable/lingxia_env_icon_foreground" />
</adaptive-icon>
"#
    )
}

fn android_env_icon_foreground_xml(foreground: &str, accent: &str, badge: &str) -> String {
    // Adaptive-icon foregrounds use a 108dp canvas but launchers scale and mask
    // the central 66dp safe zone. Keep the badge relative to that safe zone;
    // sizing it like a full-canvas overlay makes it dominate the icon on Pixel.
    format!(
        r###"<?xml version="1.0" encoding="utf-8"?>
<layer-list xmlns:android="http://schemas.android.com/apk/res/android">
    <item android:drawable="{foreground}" />
    <item
        android:width="20dp"
        android:height="20dp"
        android:gravity="bottom|end"
        android:bottom="18dp"
        android:right="18dp">
        <shape android:shape="oval">
            <solid android:color="{accent}" />
            <stroke android:width="2dp" android:color="#FFFFFF" />
        </shape>
    </item>
    <item
        android:width="20dp"
        android:height="20dp"
        android:gravity="bottom|end"
        android:bottom="18dp"
        android:right="18dp">
        <vector
            android:width="20dp"
            android:height="20dp"
            android:viewportWidth="42"
            android:viewportHeight="42">
            {badge_path}
        </vector>
    </item>
</layer-list>
"###,
        badge_path = android_env_icon_badge_path(badge),
    )
}

fn android_env_icon_badge_path(badge: &str) -> String {
    let Some(letter) = badge.chars().next() else {
        return String::new();
    };
    let Some(d) = crate::platform::env_badge::badge_letter_path(letter) else {
        return String::new();
    };
    format!(
        r##"<path
                android:fillColor="#FFFFFFFF"
                android:pathData="{d}" />"##
    )
}

fn install_with_adb(
    device_id: Option<&str>,
    apk_path: &Path,
    file_size: u64,
    quiet: bool,
) -> Result<()> {
    let output = match stream_install_with_adb(device_id, apk_path, file_size, quiet) {
        Ok(output) => output,
        Err(stream_err) => {
            if !quiet {
                eprintln!(
                    "{} adb streaming install failed, falling back to adb install: {}",
                    "Warning:".yellow(),
                    stream_err
                );
            }
            install_with_classic_adb(device_id, apk_path, file_size, quiet)?
        }
    };
    if output.lines().any(|line| line.trim() == "Success") {
        return Ok(());
    }
    Err(anyhow!("adb install failed: {}", output.trim()))
}

fn stream_install_with_adb(
    device_id: Option<&str>,
    apk_path: &Path,
    file_size: u64,
    quiet: bool,
) -> Result<String> {
    let progress = (!quiet).then(|| transfer_progress_bar(file_size));
    let mut child = adb_command(device_id)
        .arg("shell")
        .args(["pm", "install", "-r", "-S", &file_size.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| "Failed to execute adb streaming install")?;

    let write_result = (|| -> Result<()> {
        let mut apk = fs::File::open(apk_path)
            .with_context(|| format!("Failed to open APK {}", apk_path.display()))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Failed to open adb install stdin"))?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = apk
                .read(&mut buffer)
                .with_context(|| format!("Failed to read APK {}", apk_path.display()))?;
            if read == 0 {
                break;
            }
            stdin
                .write_all(&buffer[..read])
                .with_context(|| "Failed to stream APK to adb")?;
            if let Some(progress) = progress.as_ref() {
                progress.inc(read as u64);
            }
        }
        drop(stdin);
        if let Some(progress) = progress.as_ref() {
            progress.set_position(file_size);
            progress.set_message("Installing APK...");
        }
        Ok(())
    })();

    let output = child
        .wait_with_output()
        .with_context(|| "Failed to wait for adb streaming install")?;
    finish_progress(progress);
    write_result?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        return Ok(stdout);
    }
    Err(anyhow!(
        "adb install failed\nstdout: {}\nstderr: {}",
        stdout,
        stderr
    ))
}

fn install_with_classic_adb(
    device_id: Option<&str>,
    apk_path: &Path,
    file_size: u64,
    quiet: bool,
) -> Result<String> {
    let spinner = (!quiet).then(|| {
        status_spinner(&format!(
            "Transferring & installing APK ({})...",
            format_transfer_size(file_size)
        ))
    });
    let result = run_adb_checked(
        device_id,
        &["install", "-r", apk_path.to_string_lossy().as_ref()],
        "adb install",
    );
    finish_spinner(spinner);
    result
}

fn adb_command(device_id: Option<&str>) -> Command {
    let mut command = Command::new("adb");
    if let Some(device_id) = device_id {
        command.arg("-s").arg(device_id);
    }
    command
}

/// Whether exactly `application_id` (env suffix included) is installed.
pub fn app_installed(device_id: Option<&str>, application_id: &str) -> Result<bool> {
    let output = adb_command(device_id)
        .arg("shell")
        .args(["pm", "list", "packages", application_id])
        .output()
        .with_context(|| "Failed to execute adb shell pm list packages")?;
    if !output.status.success() {
        return Err(anyhow!(
            "adb shell pm list packages failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let listed = format!("package:{application_id}");
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.trim() == listed))
}

/// The installed app's `app.json`, read out of its APK on the device; `None` when the device
/// cannot show it (no `unzip`, an unreadable APK).
pub fn installed_app_json(
    device_id: Option<&str>,
    application_id: &str,
) -> Result<Option<serde_json::Value>> {
    let output = adb_command(device_id)
        .args(["shell", "pm", "path", application_id])
        .output()
        .context("Failed to execute adb shell pm path")?;
    let paths = String::from_utf8_lossy(&output.stdout);
    let Some(apk) = paths
        .lines()
        .filter_map(|line| line.trim().strip_prefix("package:"))
        .find(|path| path.ends_with("/base.apk"))
    else {
        return Ok(None);
    };
    let output = adb_command(device_id)
        .args(["shell", "unzip", "-p", apk, "assets/app.json"])
        .output()
        .context("Failed to execute adb shell unzip")?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(serde_json::from_slice(&output.stdout).ok())
}

/// Pick the installed application id matching `base_id` (canonical) or
/// `base_id.<single-segment>` (env-suffixed via Gradle's
/// `applicationIdSuffix`): `preferred` when installed, else the canonical id.
fn resolve_installed_app_id(
    device_id: Option<&str>,
    base_id: &str,
    preferred: Option<&str>,
) -> Result<Option<String>> {
    let output = adb_command(device_id)
        .arg("shell")
        .args(["pm", "list", "packages"])
        .output()
        .with_context(|| "Failed to execute adb shell pm list packages")?;
    if !output.status.success() {
        return Err(anyhow!(
            "adb shell pm list packages failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(pick_installed_app_id(
        &String::from_utf8_lossy(&output.stdout),
        base_id,
        preferred,
    ))
}

fn pick_installed_app_id(packages: &str, base_id: &str, preferred: Option<&str>) -> Option<String> {
    let prefix = format!("{base_id}.");
    let mut matches: Vec<String> = packages
        .lines()
        .filter_map(|line| line.strip_prefix("package:").map(|s| s.trim().to_string()))
        .filter(|pkg| {
            pkg == base_id
                || pkg
                    .strip_prefix(&prefix)
                    .map(|rest| !rest.is_empty() && !rest.contains('.'))
                    .unwrap_or(false)
        })
        .collect();
    for wanted in preferred.into_iter().chain([base_id]) {
        if let Some(idx) = matches.iter().position(|p| p == wanted) {
            return Some(matches.swap_remove(idx));
        }
    }
    if matches.len() > 1 {
        eprintln!(
            "{} multiple installed variants of {base_id}: {:?} — picking {}",
            "warn:".yellow(),
            matches,
            matches[0]
        );
    }
    (!matches.is_empty()).then(|| matches.remove(0))
}

fn check_am_start(activity: &str, success: bool, stdout: &str, stderr: &str) -> Result<()> {
    // am start can report a missing activity on either stream and still exit zero.
    let failed = stdout.lines().chain(stderr.lines()).any(|line| {
        let line = line.trim_start();
        line.starts_with("Error:")
            || line.starts_with("Error type ")
            || line.starts_with("Security exception:")
            || line.starts_with("Exception occurred while executing")
    });
    if success && !failed {
        return Ok(());
    }
    Err(anyhow!(
        "adb shell am start failed for {activity}. Check the launcher activity in AndroidManifest.xml \
         and reinstall the app.\nstdout: {}\nstderr: {}",
        stdout.trim(),
        stderr.trim()
    ))
}

fn run_adb_checked(device_id: Option<&str>, args: &[&str], label: &str) -> Result<String> {
    let output = adb_command(device_id)
        .args(args)
        .output()
        .with_context(|| format!("Failed to execute {label}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        return Ok(stdout);
    }
    Err(anyhow!(
        "{label} failed\nstdout: {}\nstderr: {}",
        stdout,
        stderr
    ))
}

fn list_adb_devices() -> Result<Vec<Device>> {
    let output = run_adb_checked(None, &["devices", "-l"], "adb devices -l")?;
    let mut devices = Vec::new();

    for line in output.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let mut parts = line.split_whitespace();
        let Some(id) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };

        let name = line
            .split_whitespace()
            .find_map(|part| part.strip_prefix("model:"))
            .filter(|value| !value.is_empty())
            .map(|value| value.replace('_', " "));

        devices.push(Device {
            id: id.to_string(),
            name,
            device_type: if id.starts_with("emulator-") {
                DeviceType::Emulator
            } else {
                DeviceType::Physical
            },
            online: state == "device",
        });
    }

    Ok(devices)
}

fn resolve_adb_device_id(device_id: Option<&str>) -> Result<String> {
    if let Some(device_id) = device_id {
        return Ok(device_id.to_string());
    }

    let online_devices = list_adb_devices()?
        .into_iter()
        .filter(|device| device.online)
        .collect::<Vec<_>>();

    match online_devices.as_slice() {
        [] => Err(anyhow!("No Android devices connected")),
        [device] => Ok(device.id.clone()),
        _ => Err(anyhow!(
            "Multiple Android devices connected. Use --device to specify a target device"
        )),
    }
}

pub(crate) fn resolve_dev_device_target(device_id: Option<&str>) -> Result<(String, String)> {
    let device_id = resolve_adb_device_id(device_id)?;
    let abilist = run_adb_checked(
        Some(&device_id),
        &["shell", "getprop", "ro.product.cpu.abilist"],
        "adb shell getprop ro.product.cpu.abilist",
    )?;
    let abilist = if abilist.trim().is_empty() {
        run_adb_checked(
            Some(&device_id),
            &["shell", "getprop", "ro.product.cpu.abi"],
            "adb shell getprop ro.product.cpu.abi",
        )?
    } else {
        abilist
    };
    let target = crate::platform::android_abis::resolve_android_target_from_device_abis(&abilist)
        .with_context(|| {
        format!("Cannot select a native target for Android device {device_id}")
    })?;
    Ok((device_id, target))
}

fn status_spinner(message: &str) -> ProgressBar {
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(
        ProgressStyle::default_spinner()
            .template("{spinner:.cyan} {msg}")
            .unwrap()
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"),
    );
    spinner.enable_steady_tick(std::time::Duration::from_millis(80));
    spinner.set_message(message.to_string());
    spinner
}

fn finish_spinner(spinner: Option<ProgressBar>) {
    if let Some(spinner) = spinner {
        spinner.finish_and_clear();
    }
}

fn transfer_progress_bar(total_bytes: u64) -> ProgressBar {
    let progress = ProgressBar::new(total_bytes);
    progress.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg} {bytes}/{total_bytes}")
            .unwrap_or_else(|_| ProgressStyle::default_bar())
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"),
    );
    progress.enable_steady_tick(std::time::Duration::from_millis(80));
    progress.set_message("Transferring APK...");
    progress
}

fn finish_progress(progress: Option<ProgressBar>) {
    if let Some(progress) = progress {
        progress.finish_and_clear();
    }
}

fn format_transfer_size(bytes: u64) -> String {
    let mb = bytes as f64 / 1024.0 / 1024.0;
    format!("{mb:.1} MB")
}

fn adb_uninstall_package(device_id: Option<&str>, package_id: &str) -> Result<()> {
    let output = run_adb_checked(device_id, &["uninstall", package_id], "adb uninstall")?;
    if output.lines().any(|line| line.trim() == "Success") {
        return Ok(());
    }
    Err(anyhow!("adb uninstall failed: {}", output.trim()))
}

const APPLINKS_BEGIN: &str = "<!-- LingXia AppLinks BEGIN -->";
const APPLINKS_END: &str = "<!-- LingXia AppLinks END -->";

fn sync_android_app_links(android_root: &Path, hosts: &[String]) -> Result<bool> {
    sync_android_manifest(android_root, |content| apply_applinks(content, hosts))
}

fn sync_android_web_credentials(android_root: &Path, hosts: &[String]) -> Result<bool> {
    sync_android_manifest(android_root, |content| {
        apply_web_credentials(content, hosts)
    })
}

fn sync_android_manifest(
    android_root: &Path,
    apply: impl FnOnce(&str) -> Result<String>,
) -> Result<bool> {
    let manifest_path = android_root.join("app/src/main/AndroidManifest.xml");
    if !manifest_path.exists() {
        return Ok(false);
    }
    let content = fs::read_to_string(&manifest_path)
        .with_context(|| format!("Failed to read {}", manifest_path.display()))?;
    let updated = apply(&content)?;
    if updated == content {
        return Ok(false);
    }
    fs::write(&manifest_path, updated)
        .with_context(|| format!("Failed to write {}", manifest_path.display()))?;
    Ok(true)
}

const WEB_CREDENTIALS_BEGIN: &str = "<!-- LingXia WebCredentials BEGIN -->";
const WEB_CREDENTIALS_END: &str = "<!-- LingXia WebCredentials END -->";
const ASSET_STATEMENTS_RESOURCE: &str = "lx_asset_statements";

/// The manifest with the `asset_statements` meta-data (none when `hosts` is
/// empty) as the application's last child; the statements live in the res
/// overlay.
fn apply_web_credentials(content: &str, hosts: &[String]) -> Result<String> {
    let content = remove_managed_block(content, WEB_CREDENTIALS_BEGIN, WEB_CREDENTIALS_END);
    if hosts.is_empty() {
        return Ok(content);
    }
    let (Some(open), Some(close)) = (
        content.find("<application"),
        content.rfind("</application>"),
    ) else {
        return Err(anyhow!(
            "AndroidManifest.xml missing <application> for web credentials insertion"
        ));
    };
    let indent = line_indent(&content, open).to_string();
    let close_line = line_start(&content, close);
    let block = format!(
        "{WEB_CREDENTIALS_BEGIN}\n<meta-data android:name=\"asset_statements\" android:resource=\"@string/{ASSET_STATEMENTS_RESOURCE}\" />\n{WEB_CREDENTIALS_END}"
    )
    .lines()
    .map(|line| format!("{indent}    {line}\n"))
    .collect::<String>();
    let (insert_at, keep) = if content[close_line..close].trim().is_empty() {
        (close_line, String::new())
    } else {
        (close, "\n".to_string())
    };
    Ok(format!(
        "{}{keep}{block}{indent}{}",
        &content[..insert_at],
        &content[close..]
    ))
}

/// `values/lx_asset_statements.xml` in the res overlay: Digital Asset Links
/// statements that tie the app to each host's `assetlinks.json`.
fn write_asset_statements(res: &Path, hosts: &[String]) -> Result<()> {
    if hosts.is_empty() {
        return Ok(());
    }
    let values = res.join("values");
    fs::create_dir_all(&values)
        .with_context(|| format!("Failed to create {}", values.display()))?;
    let path = values.join(format!("{ASSET_STATEMENTS_RESOURCE}.xml"));
    fs::write(&path, asset_statements_xml(hosts))
        .with_context(|| format!("Failed to write {}", path.display()))
}

fn asset_statements_xml(hosts: &[String]) -> String {
    // Android string resources take a JSON quote as `\"`.
    let statements = hosts
        .iter()
        .map(|host| {
            format!("{{\\\"include\\\": \\\"https://{host}/.well-known/assetlinks.json\\\"}}")
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n    <string name=\"{ASSET_STATEMENTS_RESOURCE}\" translatable=\"false\">[{statements}]</string>\n</resources>\n"
    )
}

/// The manifest with the managed block for `hosts` (none when empty) as the
/// launcher activity's last children, indented one level inside it, and its
/// `</activity>` back at the activity's own indentation.
fn apply_applinks(content: &str, hosts: &[String]) -> Result<String> {
    let mut content = remove_managed_block(content, APPLINKS_BEGIN, APPLINKS_END);
    if hosts.is_empty() {
        return Ok(content);
    }
    let (open, close) = find_launcher_activity(&content).ok_or_else(|| {
        anyhow!("AndroidManifest.xml missing launcher activity for AppLinks insertion")
    })?;
    let indent = line_indent(&content, open).to_string();
    let close_line = line_start(&content, close);
    let block = render_android_applinks_block(hosts, &format!("{indent}    "));
    // Text before `</activity>` on its own line stays; only a bare indent is
    // replaced with the activity's.
    let (insert_at, keep) = if content[close_line..close].trim().is_empty() {
        (close_line, String::new())
    } else {
        (close, "\n".to_string())
    };
    content = format!(
        "{}{keep}{block}{indent}{}",
        &content[..insert_at],
        &content[close..]
    );
    Ok(content)
}

fn render_android_applinks_block(hosts: &[String], indent: &str) -> String {
    let filters = hosts
        .iter()
        .map(|host| {
            format!(
                "<intent-filter android:autoVerify=\"true\">
    <action android:name=\"android.intent.action.VIEW\" />
    <category android:name=\"android.intent.category.DEFAULT\" />
    <category android:name=\"android.intent.category.BROWSABLE\" />
    <data android:scheme=\"https\" android:host=\"{host}\" />
</intent-filter>"
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("{APPLINKS_BEGIN}\n{filters}\n{APPLINKS_END}")
        .lines()
        .map(|line| {
            if line.is_empty() {
                "\n".to_string()
            } else {
                format!("{indent}{line}\n")
            }
        })
        .collect()
}

/// The manifest without a managed block's lines.
fn remove_managed_block(content: &str, begin_marker: &str, end_marker: &str) -> String {
    let (Some(begin), Some(end)) = (content.find(begin_marker), content.find(end_marker)) else {
        return content.to_string();
    };
    let from = line_start(content, begin);
    let end = end + end_marker.len();
    let to = content[end..]
        .find('\n')
        .map_or(content.len(), |n| end + n + 1);
    format!("{}{}", &content[..from], &content[to..])
}

fn line_start(content: &str, at: usize) -> usize {
    content[..at].rfind('\n').map_or(0, |n| n + 1)
}

/// The whitespace a line begins with.
fn line_indent(content: &str, at: usize) -> &str {
    let start = line_start(content, at);
    let line = &content[start..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// `<activity` and `</activity>` offsets of the launcher activity.
fn find_launcher_activity(content: &str) -> Option<(usize, usize)> {
    let mut offset = 0;
    while let Some(relative_start) = content[offset..].find("<activity") {
        let start = offset + relative_start;
        let after_activity = content.as_bytes().get(start + "<activity".len()).copied();
        if !matches!(after_activity, Some(b' ' | b'\n' | b'\r' | b'\t' | b'>')) {
            offset = start + "<activity".len();
            continue;
        }
        let relative_end = content[start..].find("</activity>")?;
        let end = start + relative_end;
        let block = &content[start..end];
        if block.contains("android.intent.action.MAIN")
            && block.contains("android.intent.category.LAUNCHER")
        {
            return Some((start, end));
        }
        offset = end + "</activity>".len();
    }
    None
}

fn infer_android_package_id_for_uninstall(project_root: &Path) -> Option<String> {
    crate::config::LingXiaConfig::load(project_root)
        .ok()
        .and_then(|c| c.resolved_package_id("android").ok())
}

/// Generate Android app icons
///
/// # Arguments
/// * `project_root` - Project root directory
/// * `source_icon` - Path to source icon image
/// * `background_color` - Hex color for adaptive icon background; `None`
///   auto-detects from the source's flat backdrop
/// * `legacy` - Whether to generate legacy icons for minSdk < 26
pub fn generate_icons(
    project_root: &Path,
    source_icon: &Path,
    background_color: Option<&str>,
    legacy: bool,
    foreground_icon: Option<&Path>,
) -> Result<()> {
    let android_res = resolve_android_assets_dir(project_root);

    if !android_res.exists() {
        anyhow::bail!(
            "Android res directory not found: {}. Make sure you're in an Android project.",
            android_res.display()
        );
    }

    crate::appicon::generate_android_icons(
        source_icon,
        &android_res,
        background_color,
        legacy,
        foreground_icon,
    )
}

/// Resolve Android assets/res directory
fn resolve_android_assets_dir(project_root: &Path) -> PathBuf {
    project_root.join("android/app/src/main/res")
}

#[cfg(test)]
mod tests {
    fn file(path: std::path::PathBuf) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }

    /// An android project whose staged page dir is `staged`, built earlier as `built`.
    fn built_project(staged: &str, built: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let android = root.path();
        file(android.join(format!("app/src/main/assets/app/pages/{staged}/index.js")));
        let im = android.join("app/build/intermediates");
        file(im.join(format!(
            "assets/debug/mergeDebugAssets/app/pages/{staged}/index.js"
        )));
        file(im.join(format!(
            "compressed_assets/debug/compressDebugAssets/out/assets/app/pages/{built}/index.js.jar"
        )));
        file(im.join("incremental/packageDebug/tmp/state"));
        file(im.join("incremental/mergeDebugAssets/merger.xml"));
        file(im.join("incremental/mergeDebugJniLibFolders/merger.xml"));
        root
    }

    #[test]
    fn a_play_bundle_drops_restricted_permissions_the_host_does_not_declare() {
        let dropped = |permissions: &str| -> Vec<&'static str> {
            let xml = super::play_manifest_overlay(&format!(
                r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android"
                    xmlns:tools="http://schemas.android.com/tools">{permissions}</manifest>"#
            ))
            .unwrap();
            super::PLAY_RESTRICTED_PERMISSIONS
                .into_iter()
                .filter(|name| {
                    xml.contains(&format!(r#"android:name="{name}" tools:node="remove""#))
                })
                .collect()
        };
        let all = super::PLAY_RESTRICTED_PERMISSIONS;
        assert_eq!(dropped(""), all);
        assert_eq!(
            dropped(
                r#"<!-- <uses-permission android:name="android.permission.READ_MEDIA_IMAGES" /> -->"#
            ),
            all
        );
        assert_eq!(
            dropped(
                r#"<uses-permission android:name="android.permission.READ_MEDIA_IMAGES" tools:node="remove" />"#
            ),
            all
        );
        // "Select photos" stays with the permission it narrows.
        assert_eq!(
            dropped("<uses-permission android:name='android.permission.READ_MEDIA_IMAGES' />"),
            [
                "android.permission.REQUEST_INSTALL_PACKAGES",
                "android.permission.READ_MEDIA_VIDEO"
            ]
        );
    }

    #[test]
    fn a_32_bit_build_compiles_the_raster_for_speed_with_or_without_the_gpu() {
        use super::{ARMV7, AndroidPlatform};
        assert!(AndroidPlatform::raster_for_speed(ARMV7, true));
        assert!(AndroidPlatform::raster_for_speed(ARMV7, false));
        assert!(AndroidPlatform::raster_for_speed(
            "aarch64-linux-android",
            false
        ));
        assert!(!AndroidPlatform::raster_for_speed(
            "aarch64-linux-android",
            true
        ));
    }

    #[test]
    fn a_page_renamed_by_case_drops_the_asset_outputs_built_under_the_old_casing() {
        let project = built_project("leaveGuard", "leaveguard");
        let im = project.path().join("app/build/intermediates");
        assert!(super::drop_case_stale_asset_intermediates(project.path()).unwrap());
        assert!(!im.join("compressed_assets").exists());
        assert!(!im.join("assets").exists());
        assert!(!im.join("incremental/packageDebug").exists());
        assert!(!im.join("incremental/mergeDebugAssets").exists());
        // Outputs that hold no asset paths stay incremental.
        assert!(im.join("incremental/mergeDebugJniLibFolders").exists());
        assert!(
            project
                .path()
                .join("app/src/main/assets/app/pages/leaveGuard/index.js")
                .exists()
        );
    }

    #[test]
    fn asset_outputs_in_the_staged_casing_stay() {
        let project = built_project("leaveGuard", "leaveGuard");
        let im = project.path().join("app/build/intermediates");
        assert!(!super::drop_case_stale_asset_intermediates(project.path()).unwrap());
        assert!(im.join("compressed_assets").exists());
        assert!(im.join("incremental/packageDebug").exists());
    }

    fn package(path: &std::path::Path, entries: &[&str]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for entry in entries {
            zip.start_file(*entry, zip::write::SimpleFileOptions::default())
                .unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn a_staged_asset_the_package_left_out_fails_the_build() {
        let temp = tempfile::tempdir().unwrap();
        let assets = temp.path().join("assets");
        for file in [
            "home/_view/chunk.js",
            "home/pages/index.js",
            "home/.DS_Store",
        ] {
            let path = assets.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        let apk = temp.path().join("app.apk");

        package(&apk, &["assets/home/pages/index.js"]);
        let error = super::verify_packaged_assets(&assets, &apk)
            .unwrap_err()
            .to_string();
        assert!(error.contains("home/_view/chunk.js"), "{error}");

        package(
            &apk,
            &["assets/home/pages/index.js", "assets/home/_view/chunk.js"],
        );
        super::verify_packaged_assets(&assets, &apk).unwrap();

        let aab = temp.path().join("app.aab");
        package(
            &aab,
            &[
                "base/assets/home/pages/index.js",
                "base/assets/home/_view/chunk.js",
            ],
        );
        super::verify_packaged_assets(&assets, &aab).unwrap();
    }

    #[test]
    fn launch_rejects_activity_errors_on_either_stream_even_with_exit_zero() {
        let activity = "com.example.app.dev/com.example.app.MainActivity";
        let start = format!("Starting: Intent {{ cmp={activity} }}");
        let missing = format!("Error: Activity class {{{activity}}} does not exist.");
        let output = format!("{start}\r\n  {missing}\r\n");
        for (stdout, stderr) in [
            (output.as_str(), ""),
            (start.as_str(), missing.as_str()),
            ("Error type 3", ""),
        ] {
            let error = super::check_am_start(activity, true, stdout, stderr)
                .unwrap_err()
                .to_string();
            assert!(error.contains(activity), "{error}");
            assert!(error.contains("reinstall"), "{error}");
            assert!(error.contains("Error"), "{error}");
        }
        assert!(super::check_am_start(activity, false, &start, "device offline").is_err());
        super::check_am_start(activity, true, &start, "").unwrap();
        let warning =
            "Warning: Activity not started, its current task has been brought to the front";
        super::check_am_start(activity, true, &start, warning).unwrap();
    }

    #[test]
    fn launch_picks_the_variant_just_installed() {
        let packages = "package:com.example.app\npackage:com.example.app.dev\npackage:com.example.app.dev.extra\n";
        let pick = |preferred| super::pick_installed_app_id(packages, "com.example.app", preferred);
        assert_eq!(
            pick(Some("com.example.app.dev")).as_deref(),
            Some("com.example.app.dev")
        );
        assert_eq!(pick(None).as_deref(), Some("com.example.app"));
        // A preferred id that is not installed falls back to the canonical one.
        assert_eq!(
            pick(Some("com.example.app.qa")).as_deref(),
            Some("com.example.app")
        );
        let dev_only = "package:com.example.app.dev\n";
        assert_eq!(
            super::pick_installed_app_id(dev_only, "com.example.app", None).as_deref(),
            Some("com.example.app.dev")
        );
        assert_eq!(
            super::pick_installed_app_id("", "com.example.app", None),
            None
        );
    }

    use super::{
        android_env_adaptive_icon_xml, android_env_icon_foreground_xml,
        extract_adaptive_icon_background, extract_adaptive_icon_foreground,
    };
    use super::{apply_applinks, apply_web_credentials, asset_statements_xml};

    const MANIFEST: &str = "<manifest>\n    <application>\n        <activity\n            android:name=\".MainActivity\">\n            <intent-filter>\n                <action android:name=\"android.intent.action.MAIN\" />\n                <category android:name=\"android.intent.category.LAUNCHER\" />\n            </intent-filter>\n        </activity>\n    </application>\n</manifest>\n";

    #[test]
    fn applinks_sit_one_level_inside_the_launcher_activity() {
        let hosts = vec!["applink.example.com".to_string()];
        let out = apply_applinks(MANIFEST, &hosts).unwrap();
        assert!(out.contains(
            "            </intent-filter>\n            <!-- LingXia AppLinks BEGIN -->\n            <intent-filter android:autoVerify=\"true\">\n                <action android:name=\"android.intent.action.VIEW\" />"
        ), "{out}");
        assert!(
            out.contains("            <!-- LingXia AppLinks END -->\n        </activity>\n"),
            "{out}"
        );
        assert_eq!(apply_applinks(&out, &hosts).unwrap(), out);
        assert_eq!(apply_applinks(&out, &[]).unwrap(), MANIFEST);
    }

    #[test]
    fn a_misindented_block_is_repaired() {
        let hosts = vec!["applink.example.com".to_string()];
        let good = apply_applinks(MANIFEST, &hosts).unwrap();
        // What the CLI used to write: the marker on top of the closing tag's
        // indent, and `</activity>` at column 0.
        let broken = good
            .replace(
                "            <!-- LingXia AppLinks BEGIN -->",
                "                    <!-- LingXia AppLinks BEGIN -->",
            )
            .replace("END -->\n        </activity>", "END -->\n</activity>");
        assert_eq!(apply_applinks(&broken, &hosts).unwrap(), good);
    }

    #[test]
    fn web_credentials_sit_as_the_applications_last_child() {
        let hosts = vec!["id.example.com".to_string()];
        let out = apply_web_credentials(MANIFEST, &hosts).unwrap();
        assert!(
            out.contains(
                "        </activity>\n        <!-- LingXia WebCredentials BEGIN -->\n        <meta-data android:name=\"asset_statements\" android:resource=\"@string/lx_asset_statements\" />\n        <!-- LingXia WebCredentials END -->\n    </application>\n"
            ),
            "{out}"
        );
        assert_eq!(apply_web_credentials(&out, &hosts).unwrap(), out);
        assert_eq!(apply_web_credentials(&out, &[]).unwrap(), MANIFEST);
        let both = apply_applinks(&out, &["app.example.com".to_string()]).unwrap();
        assert_eq!(apply_web_credentials(&both, &hosts).unwrap(), both);
    }

    #[test]
    fn asset_statements_include_each_hosts_asset_links() {
        let xml = asset_statements_xml(&["id.example.com".to_string(), "example.org".to_string()]);
        assert!(xml.contains(
            r#"<string name="lx_asset_statements" translatable="false">[{\"include\": \"https://id.example.com/.well-known/assetlinks.json\"}, {\"include\": \"https://example.org/.well-known/assetlinks.json\"}]</string>"#
        ), "{xml}");
    }

    #[test]
    fn env_overlay_extracts_adaptive_icon_foreground() {
        let icon = r#"<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/ic_launcher_background" />
    <foreground android:drawable="@mipmap/ic_launcher_foreground" />
</adaptive-icon>"#;

        assert_eq!(
            extract_adaptive_icon_foreground(icon).as_deref(),
            Some("@mipmap/ic_launcher_foreground")
        );
        assert_eq!(
            extract_adaptive_icon_background(icon).as_deref(),
            Some("@color/ic_launcher_background")
        );
    }

    #[test]
    fn env_overlay_preserves_adaptive_icon_background() {
        let icon = android_env_adaptive_icon_xml("@color/ic_launcher_background");
        assert!(icon.contains(r#"android:drawable="@color/ic_launcher_background""#));
        assert!(icon.contains(r#"android:drawable="@drawable/lingxia_env_icon_foreground""#));
    }

    #[test]
    fn env_overlay_generates_badged_foreground_drawable() {
        let drawable =
            android_env_icon_foreground_xml("@mipmap/ic_launcher_foreground", "#D32F2F", "D");
        assert!(drawable.contains(r#"android:drawable="@mipmap/ic_launcher_foreground""#));
        assert!(drawable.contains(r##"android:color="#D32F2F""##));
        assert_eq!(drawable.matches("android:width=\"20dp\"").count(), 3);
        assert_eq!(drawable.matches("android:bottom=\"18dp\"").count(), 2);
        assert!(drawable.contains("android:viewportWidth=\"42\""));
    }

    /// The launch orientation resolver reads the home lxapp's entry page.
    mod launch_orientation {
        use super::super::launch_orientation;
        use crate::config::LingXiaConfig;

        /// A host project whose bundled home lxapp's entry page View is
        /// `view` (or absent, for `None`).
        fn project_at(
            page_path: &str,
            view_path: &str,
            view: Option<&str>,
        ) -> (tempfile::TempDir, LingXiaConfig) {
            let dir = tempfile::tempdir().unwrap();
            let lxapp = dir.path().join("home");
            std::fs::create_dir_all(lxapp.join("pages/home")).unwrap();
            std::fs::write(
                lxapp.join("lxapp.json"),
                serde_json::json!({
                    "appId": "demo.home",
                    "pages": [{"name": "home", "path": page_path}]
                })
                .to_string(),
            )
            .unwrap();
            if let Some(view) = view {
                std::fs::write(lxapp.join(view_path), view).unwrap();
            }

            let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [android]
  controlAppId: demo.home
android: {}
resources:
  bundles:
    - type: lxapp
      appId: demo.home
      path: home
"#;
            std::fs::write(dir.path().join("lingxia.yaml"), yaml).unwrap();
            let config = LingXiaConfig::load(dir.path()).unwrap();
            (dir, config)
        }

        fn project(config: Option<&str>) -> (tempfile::TempDir, LingXiaConfig) {
            let view = config.map(|config| {
                format!("export const config = {config};\nexport function render() {{}}\n")
            });
            project_at(
                "pages/home/index.tsx",
                "pages/home/index.tsx",
                view.as_deref(),
            )
        }

        /// Portrait is the runtime's own page default, so it is also what an
        /// entry page with no orientation config launches in.
        #[test]
        fn defaults_to_portrait() {
            let (dir, config) = project(Some("{ navigationBar: 'none' }"));
            assert_eq!(
                launch_orientation(dir.path(), Some(&config)).unwrap(),
                "portrait"
            );
            let (dir, config) = project(None);
            assert_eq!(
                launch_orientation(dir.path(), Some(&config)).unwrap(),
                "portrait"
            );
        }

        /// An entry page that declares an orientation launches in it — the
        /// whole point of resolving this at build time is that the OS splash
        /// window can only be steered through the manifest.
        #[test]
        fn respects_the_entry_page_config() {
            let (dir, config) = project(Some("{ orientation: 'landscape' }"));
            assert_eq!(
                launch_orientation(dir.path(), Some(&config)).unwrap(),
                "sensorLandscape"
            );
            let (dir, config) = project(Some("{ orientation: 'auto' }"));
            assert_eq!(
                launch_orientation(dir.path(), Some(&config)).unwrap(),
                "unspecified"
            );
        }

        /// The manifest path names the View, with or without its extension.
        #[test]
        fn reads_the_view_the_manifest_path_names() {
            for page_path in ["pages/home/main", "pages/home/main.tsx"] {
                let (dir, config) = project_at(
                    page_path,
                    "pages/home/main.tsx",
                    Some("export const config = { orientation: 'landscape' };\n"),
                );
                assert_eq!(
                    launch_orientation(dir.path(), Some(&config)).unwrap(),
                    "sensorLandscape"
                );
            }
        }

        /// Anything unreadable falls back to portrait rather than failing the
        /// build: the launch orientation is polish, not correctness.
        #[test]
        fn malformed_config_falls_back_to_portrait() {
            let (dir, config) = project(Some("{ orientation: sideways }"));
            assert_eq!(
                launch_orientation(dir.path(), Some(&config)).unwrap(),
                "portrait"
            );
            assert_eq!(launch_orientation(dir.path(), None).unwrap(), "portrait");
        }
    }
}
