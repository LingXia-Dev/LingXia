//! Every cargo invocation that builds a host app's Rust: one command shape, profile policy,
//! feature set, pinned source and build-graph check for all platforms. A platform adds only
//! its toolchain environment.

use crate::host_assets::{HostCrates, host_metadata};
use crate::native_features;
use crate::platform::doctor::command_version_line;
use crate::platform::{BuildConfig, BuildProfile, resolve_cargo_target_dir};
use anyhow::{Context, Result, anyhow};
use std::path::Path;
use std::process::Command;

/// Parse build profile from `--release` style flags.
pub fn resolve_build_profile(release: bool) -> BuildProfile {
    if release {
        BuildProfile::Release
    } else {
        BuildProfile::Debug
    }
}

/// Crates a debug build compiles at opt-level 2. Unoptimised, the View misleads: page
/// compilation takes seconds, frames miss their deadline so gestures and springs time
/// wrong, and a page's first date formatter lists ICU data for ~170 ms on a slow phone.
const DEBUG_OPTIMISED_CRATES: &[&str] = &[
    // The View JIT compiles every page.
    "rong_quickjs_jit",
    "cranelift-codegen",
    "cranelift-frontend",
    "cranelift-jit",
    "cranelift-module",
    "cranelift-entity",
    "cranelift-bforest",
    "cranelift-control",
    "regalloc2",
    "rong_quickjs",
    "rong_quickjs_sys",
    "rong_core",
    // Intl.
    "rong_intl",
    "icu_provider",
    "icu_provider_blob",
    "icu_locale_core",
    "icu_locale",
    "icu_datetime",
    "icu_calendar",
    "icu_decimal",
    "zerovec",
    "zerotrie",
    "writeable",
    "tinystr",
    "postcard",
    // The renderer, its text, layout and images; sha2 keys the bytecode cache per page open.
    "lingxia-view",
    "lingxia-view-android",
    "lingxia-view-apple",
    "lingxia-view-harmony",
    "lingxia-view-windows",
    "sha2",
    "vello_common",
    "lingxia-vello-gpu",
    "vello_cpu",
    "peniko",
    "kurbo",
    "color",
    "fearless_simd",
    "guillotiere",
    "bytemuck",
    "smallvec",
    "hashbrown",
    "serde_json",
    "parley",
    "fontique",
    "skrifa",
    "read-fonts",
    "harfrust",
    "glifo",
    "lingxia-taffy",
    "png",
    "fdeflate",
    "zune-inflate",
    "zune-jpeg",
    // wgpu and its backends (Metal on Apple) on every call; naga translates every shader when
    // the first page creates its renderer.
    "wgpu",
    "wgpu-core",
    "wgpu-hal",
    "wgpu-types",
    "naga",
    "objc2",
    "objc2-metal",
    "objc2-foundation",
    "objc2-quartz-core",
    "block2",
];

/// The View's per-frame crates (layout, text, scene encoding, image decoding), built at
/// opt-level 3 in a release build when `features.fastView` asks for it.
const FAST_VIEW_CRATES: &[&str] = &[
    "rong_quickjs_sys",
    "rong_quickjs",
    "rong_core",
    "lingxia-view",
    "lingxia-view-android",
    "lingxia-view-harmony",
    "lingxia-view-apple",
    "lingxia-view-windows",
    "vello_common",
    "vello_cpu",
    "lingxia-vello-gpu",
    "glifo",
    "lingxia-taffy",
    "parley",
    "fontique",
    "skrifa",
    "read-fonts",
    "harfrust",
    "png",
    "fdeflate",
    "zune-inflate",
    "zune-jpeg",
    "kurbo",
    "peniko",
    "fearless_simd",
    "hashbrown",
    "serde_json",
    "color",
];

/// The CPU renderer, its SIMD kernels, the path geometry it fills and strokes, the font outlines
/// it draws text from, the colour maths of its gradients, and the photo decoders. A pure-CPU
/// build draws every pixel through them, so its release build compiles them at opt-level 3
/// whatever `fastView` says.
const CPU_RASTER_CRATES: &[&str] = &[
    "lingxia-view",
    "vello_cpu",
    "vello_common",
    "peniko",
    "fearless_simd",
    "kurbo",
    "skrifa",
    "read-fonts",
    "color",
    "image",
    "png",
    "fdeflate",
    "zune-jpeg",
    "zune-core",
];

/// The build's speed choices the profile overrides follow.
#[derive(Debug, Clone, Copy, Default)]
struct Tuning {
    fast_view: bool,
    cpu_raster: bool,
}

/// The `--config` profile overrides a build adds. A crate the app's manifest already tunes in
/// this profile (`app_tuned`) keeps the app's setting: `--config` would otherwise win.
fn profile_overrides(profile: BuildProfile, tuning: Tuning, app_tuned: &[String]) -> Vec<String> {
    let (name, level, groups): (&str, u8, Vec<&[&str]>) = match profile {
        BuildProfile::Debug => ("dev", 2, vec![DEBUG_OPTIMISED_CRATES]),
        BuildProfile::Release => {
            let mut groups = Vec::new();
            if tuning.fast_view {
                groups.push(FAST_VIEW_CRATES);
            }
            if tuning.cpu_raster {
                groups.push(CPU_RASTER_CRATES);
            }
            ("release", 3, groups)
        }
    };
    let mut crates: Vec<&str> = groups.concat();
    crates.sort_unstable();
    crates.dedup();
    crates
        .into_iter()
        .filter(|krate| !app_tuned.iter().any(|tuned| tuned == krate))
        .map(|krate| format!("profile.{name}.package.{krate}.opt-level={level}"))
        .collect()
}

/// The packages `manifest` gives their own settings in `profile`.
fn app_tuned_packages(manifest: &Path, profile: BuildProfile) -> Vec<String> {
    let name = match profile {
        BuildProfile::Debug => "dev",
        BuildProfile::Release => "release",
    };
    std::fs::read_to_string(manifest)
        .ok()
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
        .and_then(|value| {
            let packages = value
                .get("profile")?
                .get(name)?
                .get("package")?
                .as_table()?;
            Some(packages.keys().cloned().collect())
        })
        .unwrap_or_default()
}

/// What a host build produces.
pub enum Artifact<'a> {
    /// The host crate's library at one crate type: `cdylib` for Android and Harmony,
    /// `staticlib` for Apple. Host crates list several types so one manifest serves every
    /// platform; `cargo build` would build each of them.
    Lib {
        crate_type: &'static str,
        package: Option<&'a str>,
    },
    /// The Windows host executable.
    Bin,
}

/// One cargo build of a host app's Rust.
pub struct HostBuild<'a> {
    manifest: &'a Path,
    project_root: &'a Path,
    platform: &'static str,
    target: Option<&'a str>,
    artifact: Artifact<'a>,
    profile: BuildProfile,
    tuning: Tuning,
    features: Vec<String>,
}

impl<'a> HostBuild<'a> {
    /// `platform` names the platform for feature expansion; `target` is `None` for a build
    /// for the machine running it.
    pub fn new(
        config: &'a BuildConfig,
        platform: &'static str,
        manifest: &'a Path,
        target: Option<&'a str>,
        artifact: Artifact<'a>,
    ) -> Self {
        let fast_view = config
            .lingxia_config
            .as_ref()
            .and_then(|config| config.features.as_ref())
            .is_some_and(|features| features.fast_view);
        let gpu_feature = format!("{platform}-gpu");
        let cpu_raster = config.lingxia_config.is_some()
            && platform != "android"
            && !config.native_features.iter().any(|f| f == &gpu_feature);
        Self {
            manifest,
            project_root: &config.project_root,
            platform,
            target,
            artifact,
            profile: config.profile,
            tuning: Tuning {
                fast_view,
                cpu_raster,
            },
            features: config.native_features.clone(),
        }
    }

    /// Adds a feature the platform decides for this build alone.
    pub fn with_feature(mut self, feature: &str) -> Self {
        self.features.push(feature.to_string());
        self
    }

    /// A pure-CPU build (such as a CPU-only Android ABI): compile raster crates for speed in release.
    pub fn cpu_raster(mut self) -> Self {
        self.tuning.cpu_raster = true;
        self
    }

    fn working_dir(&self) -> &Path {
        self.manifest.parent().unwrap_or(Path::new("."))
    }

    /// The `--features` list, fitted to the crates the project resolves.
    fn fitted_features(&self) -> Result<Vec<String>> {
        let features = self.cargo_features();
        let without_gpu = self.tuning.cpu_raster && self.platform != "android";
        if !native_features::needs_crates(&features, without_gpu) {
            return Ok(features);
        }
        // Unreadable crates fail the build itself, with cargo's own words.
        match host_metadata(self.working_dir(), HostCrates::Resolve) {
            Ok(crates) => {
                native_features::fit_to_crates(features, &crates, self.platform, without_gpu)
            }
            Err(_) => Ok(features),
        }
    }

    fn cargo_features(&self) -> Vec<String> {
        native_features::cargo_features(&self.features, self.platform)
    }

    fn command(&self, features: &[String]) -> Command {
        let mut cmd = Command::new("cargo");
        match self.artifact {
            Artifact::Lib { crate_type, .. } => {
                cmd.args(["rustc", "--lib"])
                    .arg(format!("--crate-type={crate_type}"));
            }
            Artifact::Bin => {
                cmd.arg("build");
            }
        }
        if let Some(target) = self.target {
            cmd.arg("--target").arg(target);
        }
        cmd.arg("--manifest-path")
            .arg(self.manifest)
            .env(
                "CARGO_TARGET_DIR",
                resolve_cargo_target_dir(self.project_root),
            )
            .current_dir(self.working_dir());
        if let Artifact::Lib {
            package: Some(package),
            ..
        } = self.artifact
        {
            cmd.arg("-p").arg(package);
        }
        if self.profile == BuildProfile::Release {
            cmd.arg("--release");
        }
        let app_tuned = app_tuned_packages(self.manifest, self.profile);
        for config in profile_overrides(self.profile, self.tuning, &app_tuned) {
            cmd.arg("--config").arg(config);
        }
        if !features.is_empty() {
            cmd.arg("--features").arg(features.join(","));
        }
        cmd
    }

    /// Runs the build; `toolchain` sets the platform's compiler environment.
    pub fn run(self, toolchain: impl FnOnce(&mut Command)) -> Result<()> {
        let mut cmd = self.command(&self.fitted_features()?);
        crate::pin::overrides::apply(&mut cmd, self.working_dir())?;
        toolchain(&mut cmd);
        if let Artifact::Lib {
            crate_type: "cdylib",
            ..
        } = self.artifact
        {
            // The SDKs load the library by this soname whatever the crate calls its lib.
            cmd.arg("--")
                .arg("-C")
                .arg(format!("link-arg=-Wl,-soname,lib{SDK_LIB}.so"));
        }
        if let Some(target) = self.target {
            ensure_rust_target(self.working_dir(), target)?;
        }
        check_build_graph(&cmd)?;

        let status = cmd.status().context("Failed to execute cargo")?;
        if !status.success() {
            return Err(anyhow!(
                "Rust build failed for {}",
                self.target.unwrap_or(self.platform)
            ));
        }
        Ok(())
    }
}

pub fn cargo_version_line() -> Option<String> {
    command_version_line("cargo", &["--version"], false)
}

/// Fails, naming the fix, when `target` is not installed for the toolchain rustup picks in
/// `dir` (its own `rust-toolchain.toml` applies there). Without rustup there is nothing to check.
pub fn ensure_rust_target(dir: &Path, target: &str) -> Result<()> {
    match missing_rust_target(dir, target) {
        Some(toolchain) => Err(anyhow!(
            "Rust target {target} is not installed for toolchain {toolchain}; run `rustup target add {target}`"
        )),
        None => Ok(()),
    }
}

/// The toolchain lacking `target` in `dir`, or `None` when it is installed or rustup is absent.
pub fn missing_rust_target(dir: &Path, target: &str) -> Option<String> {
    let installed = rustup_lines(dir, &["target", "list", "--installed"])?;
    if installed.iter().any(|line| line == target) {
        return None;
    }
    Some(
        rustup_lines(dir, &["show", "active-toolchain"])
            .and_then(|lines| lines.first()?.split_whitespace().next().map(str::to_string))
            .unwrap_or_else(|| "the active toolchain".to_string()),
    )
}

fn rustup_lines(dir: &Path, args: &[&str]) -> Option<Vec<String>> {
    let output = Command::new("rustup")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// The name the platform SDKs load the host library by.
pub const SDK_LIB: &str = "lingxia";

/// The host crate's package and `[lib]` names. The platform SDKs load `liblingxia`, which
/// the CLI copies the built library to, so the crate may name its lib anything.
pub fn crate_and_lib_name(manifest_path: &Path) -> Result<(String, String)> {
    let content = std::fs::read_to_string(manifest_path)
        .with_context(|| format!("Failed to read {}", manifest_path.display()))?;

    let mut section = "";
    let mut package_name: Option<String> = None;
    let mut lib_name: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "name" {
            continue;
        }

        let name = value.trim().trim_matches('"').trim_matches('\'').trim();
        if name.is_empty() {
            continue;
        }

        match section {
            "package" if package_name.is_none() => package_name = Some(name.to_string()),
            "lib" if lib_name.is_none() => lib_name = Some(name.to_string()),
            _ => {}
        }
    }

    let package_name = package_name.ok_or_else(|| {
        anyhow!(
            "Could not find [package].name in {}",
            manifest_path.display()
        )
    })?;
    let lib_name = lib_name.unwrap_or_else(|| package_name.replace('-', "_"));

    Ok((package_name, lib_name))
}

/// Fails when the build `cmd` describes resolves `lingxia/testing`, two `lingxia` crates, or
/// two crates claiming one native extension. Any dependency can cause each, so the resolved
/// graph decides; test sessions and link stubs belong in test binaries.
pub fn check_build_graph(cmd: &Command) -> Result<()> {
    const FORWARDED: [&str; 5] = [
        "--target",
        "--manifest-path",
        "--features",
        "--config",
        "-p",
    ];
    const FLAGS: [&str; 2] = ["--no-default-features", "--all-features"];
    let mut tree = Command::new("cargo");
    tree.args([
        "tree", "-e", "normal", "-i", "lingxia", "--depth", "0", "-f", "{f}",
    ]);
    let mut args = cmd.get_args().map(|arg| arg.to_string_lossy().into_owned());
    while let Some(arg) = args.next() {
        if FORWARDED.contains(&arg.as_str()) {
            if let Some(value) = args.next() {
                tree.arg(arg).arg(value);
            }
        } else if FLAGS.contains(&arg.as_str()) {
            tree.arg(arg);
        }
    }
    if let Some(dir) = cmd.get_current_dir() {
        tree.current_dir(dir);
    }
    for (key, value) in cmd.get_envs() {
        match value {
            Some(value) => tree.env(key, value),
            None => tree.env_remove(key),
        };
    }
    let output = tree.output().context("run cargo tree")?;
    // A graph without `lingxia`, or one cargo cannot read, fails in the build itself.
    if !output.status.success() {
        return match links_conflict(&String::from_utf8_lossy(&output.stderr)) {
            Some(conflict) => Err(anyhow!(conflict)),
            None => Ok(()),
        };
    }
    let resolved = String::from_utf8_lossy(&output.stdout);
    if resolved
        .lines()
        .any(|line| line.trim().split(',').any(|feature| feature == "testing"))
    {
        return Err(anyhow!(
            "this build resolves `lingxia/testing`, which is for `cargo test` only; \
             keep it under [dev-dependencies] (`cargo tree -e features -i lingxia` shows what enables it)"
        ));
    }
    Ok(())
}

/// What a Cargo `links` conflict in `stderr` means here: two `lingxia` crates, or two crates
/// claiming one native extension id.
fn links_conflict(stderr: &str) -> Option<String> {
    let name = stderr.lines().find_map(|line| {
        let rest = line
            .split_once("more than one crate with links=")
            .map(|(_, rest)| rest)
            .or_else(|| {
                line.split_once("links to the native library `")
                    .map(|(_, rest)| rest)
            })?;
        let end = rest.find(['`', ' ']).unwrap_or(rest.len());
        Some(rest[..end].trim_end_matches('.').to_string())
    })?;
    Some(if name == "lingxia" {
        "two `lingxia` crates in this host's dependency graph: a native extension depends on \
         another LingXia line or source than the host. Give it the host's `lingxia` (a \
         `[patch]` for another source) so one runtime links"
            .to_string()
    } else {
        format!(
            "two crates in this host's dependency graph claim native extension `{name}`; \
             depend on one of them"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_that_resolves_lingxia_testing_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "lingxia/Cargo.toml",
            "[package]\nname = \"lingxia\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ntesting = []\n",
        );
        write("lingxia/src/lib.rs", "");
        write("host/src/lib.rs", "");
        let host = |deps: &str| {
            write(
                "host/Cargo.toml",
                &format!(
                    "[package]\nname = \"host\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n{deps}"
                ),
            );
            let mut cmd = Command::new("cargo");
            cmd.arg("rustc")
                .arg("--manifest-path")
                .arg(root.join("host/Cargo.toml"));
            check_build_graph(&cmd)
        };
        let dev_only = "[dependencies]\nlingxia = { path = \"../lingxia\" }\n\n[dev-dependencies]\nlingxia = { path = \"../lingxia\", features = [\"testing\"] }\n";
        host(dev_only).unwrap();
        let normal =
            "[dependencies]\nlingxia = { path = \"../lingxia\", features = [\"testing\"] }\n";
        let err = host(normal).unwrap_err().to_string();
        assert!(err.contains("lingxia/testing"), "{err}");
    }

    #[test]
    fn a_second_lingxia_or_a_shared_extension_id_is_named() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let linked = |dir: &str, links: &str| {
            write(
                &format!("{dir}/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{dir}\"\nversion = \"0.1.0\"\nedition = \"2024\"\nlinks = \"{links}\"\nbuild = \"build.rs\"\n"
                ),
            );
            write(&format!("{dir}/build.rs"), "fn main() {}\n");
            write(&format!("{dir}/src/lib.rs"), "");
        };
        linked("lingxia", "lingxia");
        linked("lingxia-other-line", "lingxia");
        linked("scanner-a", "com.foo.scanner");
        linked("scanner-b", "com.foo.scanner");
        write("host/src/lib.rs", "");
        let host = |deps: &[&str]| {
            let deps: String = deps
                .iter()
                .map(|dep| format!("{dep} = {{ path = \"../{dep}\" }}\n"))
                .collect();
            write(
                "host/Cargo.toml",
                &format!(
                    "[package]\nname = \"host\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{deps}"
                ),
            );
            let _ = std::fs::remove_file(root.join("host/Cargo.lock"));
            let mut cmd = Command::new("cargo");
            cmd.arg("rustc")
                .arg("--manifest-path")
                .arg(root.join("host/Cargo.toml"));
            check_build_graph(&cmd).map_err(|err| err.to_string())
        };
        host(&["lingxia", "scanner-a"]).unwrap();
        let lines = host(&["lingxia", "lingxia-other-line"]).unwrap_err();
        assert!(lines.contains("two `lingxia` crates"), "{lines}");
        let shared = host(&["lingxia", "scanner-a", "scanner-b"]).unwrap_err();
        assert!(
            shared.contains("claim native extension `com.foo.scanner`"),
            "{shared}"
        );
    }

    fn command_args(cmd: &Command) -> Vec<String> {
        cmd.get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect()
    }

    fn host_build(
        profile: BuildProfile,
        target: Option<&'static str>,
        artifact: Artifact<'static>,
    ) -> HostBuild<'static> {
        HostBuild {
            manifest: Path::new("native/Cargo.toml"),
            project_root: Path::new("."),
            platform: "android",
            target,
            artifact,
            profile,
            tuning: Tuning::default(),
            features: Vec::new(),
        }
    }

    fn overrides(profile: BuildProfile, fast_view: bool, cpu_raster: bool) -> Vec<String> {
        let tuning = Tuning {
            fast_view,
            cpu_raster,
        };
        profile_overrides(profile, tuning, &[])
    }

    #[test]
    fn a_debug_build_optimises_the_view_hot_path_and_a_release_build_only_what_is_asked() {
        let debug = overrides(BuildProfile::Debug, false, false);
        for name in [
            "rong_quickjs_jit",
            "lingxia-view",
            "wgpu-hal",
            "icu_datetime",
        ] {
            let config = format!("profile.dev.package.{name}.opt-level=2");
            assert!(debug.contains(&config), "{debug:?}");
        }
        assert!(overrides(BuildProfile::Release, false, false).is_empty());

        let raster = overrides(BuildProfile::Release, false, true);
        for name in [
            "vello_cpu",
            "vello_common",
            "peniko",
            "fearless_simd",
            "kurbo",
        ] {
            let config = format!("profile.release.package.{name}.opt-level=3");
            assert!(raster.contains(&config), "{raster:?}");
        }
        assert!(!raster.iter().any(|c| c.contains("parley")), "{raster:?}");

        let both = overrides(BuildProfile::Release, true, true);
        let view = "profile.release.package.lingxia-view.opt-level=3";
        assert_eq!(both.iter().filter(|c| *c == view).count(), 1, "{both:?}");
        assert!(both.iter().any(|c| c.contains("lingxia-view-windows")));
    }

    #[test]
    fn a_crate_the_app_tunes_itself_keeps_the_app_setting() {
        let temp = tempfile::tempdir().unwrap();
        let manifest = temp.path().join("Cargo.toml");
        std::fs::write(
            &manifest,
            "[package]\nname = \"host\"\n\n[profile.release.package.kurbo]\nopt-level = 1\n",
        )
        .unwrap();
        let tuned = app_tuned_packages(&manifest, BuildProfile::Release);
        assert_eq!(tuned, ["kurbo"]);
        assert!(app_tuned_packages(&manifest, BuildProfile::Debug).is_empty());

        let tuning = Tuning {
            fast_view: false,
            cpu_raster: true,
        };
        let raster = profile_overrides(BuildProfile::Release, tuning, &tuned);
        assert!(!raster.iter().any(|c| c.contains("kurbo")), "{raster:?}");
        assert!(raster.iter().any(|c| c.contains("skrifa")), "{raster:?}");
    }

    #[test]
    fn a_library_build_emits_only_the_requested_crate_type() {
        let lib = Artifact::Lib {
            crate_type: "cdylib",
            package: None,
        };
        let args = command_args(
            &host_build(BuildProfile::Debug, Some("aarch64-linux-android"), lib).command(&[]),
        );
        assert_eq!(
            args[..7],
            [
                "rustc",
                "--lib",
                "--crate-type=cdylib",
                "--target",
                "aarch64-linux-android",
                "--manifest-path",
                "native/Cargo.toml",
            ]
        );
        assert!(
            !args
                .iter()
                .any(|a| a.contains("staticlib") || a == "build" || a == "--release")
        );
    }

    #[test]
    fn a_library_build_forwards_package_and_release() {
        let lib = Artifact::Lib {
            crate_type: "cdylib",
            package: Some("native"),
        };
        let args = command_args(
            &host_build(
                BuildProfile::Release,
                Some("aarch64-unknown-linux-ohos"),
                lib,
            )
            .command(&[]),
        );
        assert!(args.windows(2).any(|w| w == ["-p", "native"]));
        assert!(args.iter().any(|a| a == "--release"));
    }

    #[test]
    fn an_executable_build_is_a_cargo_build_for_this_machine() {
        let args = command_args(&host_build(BuildProfile::Debug, None, Artifact::Bin).command(&[]));
        assert_eq!(args[..3], ["build", "--manifest-path", "native/Cargo.toml"]);
        assert!(!args.iter().any(|a| a == "--target" || a == "rustc"));
    }

    #[test]
    fn pure_cpu_platform_release_builds_enable_cpu_raster_optimisations() {
        let host = crate::config::LingXiaConfig::new_android("demo", "com.example.demo", "demo");
        let resolved_env = host.resolve_env(crate::config::AppEnv::Prod).unwrap();
        let make_config = |native_features: Vec<String>| BuildConfig {
            project_root: Path::new(".").to_path_buf(),
            profile: BuildProfile::Release,
            targets: Vec::new(),
            lingxia_config: Some(host.clone()),
            ipa: false,
            package: false,
            dmg: false,
            android_aab: false,
            macos_arch: None,
            native_features,
            resolved_env: resolved_env.clone(),
            skip_native_build: false,
            native_only: false,
        };

        for platform in ["macos", "windows", "ios", "harmony"] {
            let gpu_cfg = make_config(vec!["standard".into(), format!("{platform}-gpu")]);
            let gpu_build = HostBuild::new(
                &gpu_cfg,
                platform,
                Path::new("native/Cargo.toml"),
                None,
                Artifact::Bin,
            );
            assert!(
                !gpu_build.tuning.cpu_raster,
                "{platform} GPU build should not force cpu_raster"
            );

            let cpu_cfg = make_config(vec!["standard".into()]);
            let cpu_build = HostBuild::new(
                &cpu_cfg,
                platform,
                Path::new("native/Cargo.toml"),
                None,
                Artifact::Bin,
            );
            assert!(
                cpu_build.tuning.cpu_raster,
                "{platform} pure-CPU build must enable cpu_raster"
            );
            let args = command_args(&cpu_build.command(&[]));
            assert!(
                args.iter()
                    .any(|a| a == "profile.release.package.vello_cpu.opt-level=3")
            );
            assert!(
                args.iter()
                    .any(|a| a == "profile.release.package.fearless_simd.opt-level=3")
            );
        }

        // Android selects cpu_raster per-ABI via `.cpu_raster()`, never globally from native_features.
        let android_cfg = make_config(vec!["standard".into()]);
        let android_build = HostBuild::new(
            &android_cfg,
            "android",
            Path::new("native/Cargo.toml"),
            Some("aarch64-linux-android"),
            Artifact::Bin,
        );
        assert!(!android_build.tuning.cpu_raster);
    }
}
