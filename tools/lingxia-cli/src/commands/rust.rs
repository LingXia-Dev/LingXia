use crate::platform::BuildProfile;
use crate::platform::doctor::command_version_line;
use anyhow::{Context, Result, anyhow};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

/// Parse build profile from `--release` style flags.
pub fn resolve_build_profile(release: bool) -> BuildProfile {
    if release {
        BuildProfile::Release
    } else {
        BuildProfile::Debug
    }
}

/// Crates that compile View pages at run time. At opt-level 0 the compiler
/// itself costs seconds per page, so debug builds optimise them.
const DEBUG_OPTIMISED_CRATES: [&str; 9] = [
    "rong_quickjs_jit",
    "cranelift-codegen",
    "cranelift-frontend",
    "cranelift-jit",
    "cranelift-module",
    "cranelift-entity",
    "cranelift-bforest",
    "cranelift-control",
    "regalloc2",
];

/// The View's per-frame crates (layout, text, scene encoding, image decoding), built at
/// opt-level 3 in a release build when `features.fastView` asks for it.
const FAST_VIEW_CRATES: [&str; 26] = [
    "rong_quickjs_sys",
    "rong_quickjs",
    "rong_core",
    "lingxia-view",
    "lingxia-view-android",
    "lingxia-view-harmony",
    "lingxia-view-apple",
    "vello_common",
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

static FAST_VIEW: AtomicBool = AtomicBool::new(false);

/// `features.fastView` of the project this invocation builds.
pub fn set_fast_view(enabled: bool) {
    FAST_VIEW.store(enabled, Ordering::Relaxed);
}

/// Apply common cargo build switches for profile.
pub fn apply_cargo_profile(cmd: &mut Command, profile: BuildProfile) {
    match profile {
        BuildProfile::Release => {
            cmd.arg("--release");
            if FAST_VIEW.load(Ordering::Relaxed) {
                for name in FAST_VIEW_CRATES {
                    cmd.arg("--config")
                        .arg(format!("profile.release.package.{name}.opt-level=3"));
                }
            }
        }
        BuildProfile::Debug => {
            for name in DEBUG_OPTIMISED_CRATES {
                cmd.arg("--config")
                    .arg(format!("profile.dev.package.{name}.opt-level=2"));
            }
        }
    }
}

pub fn cargo_version_line() -> Option<String> {
    command_version_line("cargo", &["--version"], false)
}

/// Execute `cargo rustc --lib --crate-type=<crate_type>` for a target.
///
/// Host `native` crates list `cdylib` + `staticlib` + `rlib` so one manifest
/// covers every platform. `cargo build` rustc's that crate once per type.
/// Pass `cdylib` for Android/Harmony `.so`, `staticlib` for Apple `.a`.
pub fn run_cargo_rustc_for_target<F>(
    manifest_path: &Path,
    working_dir: &Path,
    target_dir: &Path,
    target: &str,
    crate_type: &str,
    package: Option<&str>,
    profile: BuildProfile,
    configure: F,
) -> Result<()>
where
    F: FnOnce(&mut Command),
{
    let mut cmd = cargo_rustc_command(
        manifest_path,
        working_dir,
        target_dir,
        target,
        crate_type,
        package,
        profile,
    );
    crate::pin::overrides::apply(&mut cmd, working_dir)?;
    configure(&mut cmd);
    ensure_rust_target(working_dir, target)?;
    check_build_graph(&cmd)?;

    let status = cmd.status().context("Failed to execute cargo rustc")?;
    if !status.success() {
        return Err(anyhow!("Rust build failed for target: {}", target));
    }
    Ok(())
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

/// Execute `cargo rustc --crate-type=staticlib` for a target with shared LingXia defaults.
/// The name the platform SDKs load the host library by.
pub const SDK_LIB: &str = "lingxia";

/// Gives a shared library the SDKs' soname whatever the crate calls its lib.
pub fn fixed_soname(cmd: &mut Command) {
    cmd.arg("--")
        .arg("-C")
        .arg(format!("link-arg=-Wl,-soname,lib{SDK_LIB}.so"));
}

pub fn run_cargo_rustc_staticlib_for_target<F>(
    manifest_path: &Path,
    working_dir: &Path,
    target_dir: &Path,
    target: &str,
    profile: BuildProfile,
    configure: F,
) -> Result<()>
where
    F: FnOnce(&mut Command),
{
    run_cargo_rustc_for_target(
        manifest_path,
        working_dir,
        target_dir,
        target,
        "staticlib",
        None,
        profile,
        configure,
    )
}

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

fn cargo_rustc_command(
    manifest_path: &Path,
    working_dir: &Path,
    target_dir: &Path,
    target: &str,
    crate_type: &str,
    package: Option<&str>,
    profile: BuildProfile,
) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.arg("rustc")
        .arg("--lib")
        .arg(format!("--crate-type={crate_type}"))
        .arg("--target")
        .arg(target)
        .arg("--manifest-path")
        .arg(manifest_path)
        .env("CARGO_TARGET_DIR", target_dir)
        .current_dir(working_dir);

    if let Some(package_name) = package {
        cmd.arg("-p").arg(package_name);
    }

    apply_cargo_profile(&mut cmd, profile);
    cmd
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

    #[test]
    fn apply_cargo_profile_only_adds_release_when_requested() {
        let mut cmd = Command::new("cargo");
        apply_cargo_profile(&mut cmd, BuildProfile::Debug);

        let args = command_args(&cmd);
        assert!(!args.iter().any(|a| a == "--no-default-features"));
        assert!(!args.iter().any(|a| a == "--release"));
    }

    #[test]
    fn a_debug_build_optimises_the_view_jit_and_release_leaves_it_to_the_manifest() {
        let mut debug = Command::new("cargo");
        apply_cargo_profile(&mut debug, BuildProfile::Debug);
        let args = command_args(&debug);
        for name in ["rong_quickjs_jit", "cranelift-codegen", "regalloc2"] {
            let config = format!("profile.dev.package.{name}.opt-level=2");
            assert!(
                args.windows(2)
                    .any(|w| w[0] == "--config" && w[1] == config),
                "{args:?}"
            );
        }

        let mut release = Command::new("cargo");
        apply_cargo_profile(&mut release, BuildProfile::Release);
        assert_eq!(command_args(&release), ["--release"]);
    }

    #[test]
    fn rustc_command_emits_only_the_requested_crate_type() {
        let cmd = cargo_rustc_command(
            Path::new("native/Cargo.toml"),
            Path::new("native"),
            Path::new("target"),
            "aarch64-linux-android",
            "cdylib",
            None,
            BuildProfile::Debug,
        );
        let args = command_args(&cmd);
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
                .any(|a| a.contains("staticlib") || *a == "build")
        );
    }

    #[test]
    fn rustc_command_forwards_package_and_release() {
        let cmd = cargo_rustc_command(
            Path::new("native/Cargo.toml"),
            Path::new("native"),
            Path::new("target"),
            "aarch64-unknown-linux-ohos",
            "cdylib",
            Some("native"),
            BuildProfile::Release,
        );
        let args = command_args(&cmd);
        assert!(args.windows(2).any(|w| w == ["-p", "native"]));
        assert!(args.iter().any(|a| a == "--release"));
        assert!(args.iter().any(|a| a == "--crate-type=cdylib"));
    }
}
