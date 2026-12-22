use super::{
    BuildArtifacts, BuildConfig, Device, DeviceType, InstallConfig, Platform, RunConfig,
    resolve_cargo_target_dir, resolve_lingxia_target_dir,
};
use crate::cargo::{Artifact, HostBuild};
use crate::config::{HOST_CONFIG_FILE, LingXiaConfig};
#[cfg(not(target_os = "windows"))]
use crate::platform::detector::PlatformType;
use crate::platform::doctor::{CheckResult, command_version_line};
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub mod distribution;
pub mod env_icon;
pub mod msix;
mod nsis;
pub mod signing;

pub struct WindowsPlatform;

impl WindowsPlatform {
    pub fn new() -> Self {
        Self
    }
}

/// Generate the Windows app icon as a committed `windows/AppIcon.ico` (the
/// Windows-native exe-icon format), the same way `lingxia icon` emits per-platform
/// resources elsewhere. `lingxia-windows-build::configure_windows_app` embeds it
/// at build time. Source may be SVG (rendered with resvg) or a raster PNG.
pub fn generate_icons(project_root: &Path, source_icon: &Path) -> Result<()> {
    let windows_dir = resolve_windows_dir(project_root)?;
    let out = windows_dir.join("AppIcon.ico");

    let is_svg = source_icon
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let ico = if is_svg {
        let svg = fs::read_to_string(source_icon)
            .with_context(|| format!("Failed to read {}", source_icon.display()))?;
        crate::r#gen::icons::svg_to_ico_bytes(&svg, crate::r#gen::icons::WINDOWS_ICO_SIZES)?
    } else {
        let png = fs::read(source_icon)
            .with_context(|| format!("Failed to read {}", source_icon.display()))?;
        crate::r#gen::icons::png_to_ico_bytes(&png, crate::r#gen::icons::WINDOWS_ICO_SIZES)?
    };
    fs::write(&out, &ico).with_context(|| format!("Failed to write {}", out.display()))?;
    println!("  Generated {} ({} bytes)", out.display(), ico.len());
    // Sidebar / Settings tile: full-bleed source, no Dock inset.
    crate::r#gen::icons::write_host_chrome_icon(source_icon, &windows_dir)?;
    Ok(())
}

impl Platform for WindowsPlatform {
    fn build(&self, config: &BuildConfig) -> Result<BuildArtifacts> {
        ensure_supported_host()?;
        let windows_dir = resolve_windows_dir(&config.project_root)?;
        let assets_dir = resolve_windows_assets_dir(&config.project_root)?;

        println!(
            "{} Building Windows app from {}",
            "[Windows]".cyan(),
            windows_dir.display()
        );

        let app = config.lingxia_config.as_ref().and_then(|c| c.app.as_ref());
        let name_translations = app
            .map(|app| windows_name_translations(&app.product_names))
            .transpose()?;
        // The exe's CompanyName is the publisher; left unset rather than guessed.
        let publisher = config
            .lingxia_config
            .as_ref()
            .and_then(|c| c.windows.as_ref())
            .and_then(|w| w.publisher_name());
        let manifest = windows_dir.join("Cargo.toml");
        HostBuild::new(config, "windows", &manifest, None, Artifact::Bin).run(|cmd| {
            cmd.env("LINGXIA_WINDOWS_ASSET_DIR", &assets_dir);
            if let (Some(app), Some(translations)) = (app, &name_translations) {
                cmd.env("LINGXIA_PRODUCT_NAME", &app.product_name)
                    .env("LINGXIA_PRODUCT_NAME_TRANSLATIONS", translations)
                    .env("LINGXIA_PRODUCT_VERSION", &app.product_version);
            }
            match publisher {
                Some(publisher) => cmd.env("LINGXIA_PUBLISHER_NAME", publisher),
                None => cmd.env_remove("LINGXIA_PUBLISHER_NAME"),
            };
        })?;

        let exe_path = built_executable(config)?;
        sync_assets_next_to_exe(&assets_dir, &exe_path)?;

        Ok(BuildArtifacts::Windows { exe_path })
    }

    fn install(&self, _config: &InstallConfig) -> Result<()> {
        Err(anyhow!(
            "`lingxia device install` installs onto Android, iOS, and HarmonyOS devices; run the Windows installer or .exe directly"
        ))
    }

    fn uninstall(&self, _package_id: &str, _device_id: Option<&str>) -> Result<()> {
        Err(anyhow!("Uninstall is not supported for Windows apps"))
    }

    fn run(&self, config: &RunConfig) -> Result<()> {
        ensure_supported_host()?;
        let _ = (&config.package_id, &config.main_activity, &config.device_id);
        let project_root = current_windows_project_root()?;
        let exe_path = latest_runnable_windows_exe(&project_root)?;
        if config.restart
            && let Some(name) = exe_path.file_name().and_then(|name| name.to_str())
        {
            terminate_windows_process(name);
        }
        let mut command = Command::new(&exe_path);
        if let Some(parent) = exe_path.parent() {
            command.current_dir(parent);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to launch {}", exe_path.display()))?;
        println!("{} App launched -> {}", "✓".green(), exe_path.display());
        Ok(())
    }

    fn list_devices(&self) -> Result<Vec<Device>> {
        Ok(vec![Device {
            id: "localhost".to_string(),
            name: Some("This Windows PC".to_string()),
            device_type: DeviceType::Physical,
            online: true,
        }])
    }
}

pub fn resolve_windows_dir(project_root: &Path) -> Result<PathBuf> {
    let windows_dir = project_root.join("windows");
    if is_windows_manifest(&windows_dir.join("Cargo.toml")) {
        return Ok(windows_dir);
    }
    if is_windows_manifest(&project_root.join("Cargo.toml")) {
        return Ok(project_root.to_path_buf());
    }
    Err(anyhow!(
        "Windows host project not found. Expected windows/Cargo.toml with a lingxia-windows-sdk dependency."
    ))
}

pub fn resolve_windows_assets_dir(project_root: &Path) -> Result<PathBuf> {
    let _ = resolve_windows_dir(project_root)?;
    Ok(resolve_lingxia_target_dir(project_root)
        .join("windows")
        .join("assets"))
}

pub fn resolve_windows_build_dir(project_root: &Path) -> Result<PathBuf> {
    let _ = resolve_windows_dir(project_root)?;
    Ok(resolve_lingxia_target_dir(project_root).join("windows"))
}

pub fn doctor_checks() -> Vec<CheckResult> {
    vec![
        host_doctor_check(),
        check_cargo_build(),
        #[cfg(target_os = "windows")]
        clang_cl_doctor_check(),
    ]
}

/// `rong_quickjs_sys` builds QuickJS with clang-cl and fails without it. This looks where its
/// build script does.
#[cfg(target_os = "windows")]
fn clang_cl_doctor_check() -> CheckResult {
    const NAME: &str = "clang-cl";
    let choice = std::env::var("RONG_QUICKJS_CC").unwrap_or_default();
    if matches!(choice.as_str(), "msvc" | "auto") {
        return CheckResult::pass(NAME, format!("not required (RONG_QUICKJS_CC={choice})"));
    }
    match find_clang_cl() {
        Some(path) => CheckResult::pass(NAME, path.display().to_string()),
        None => CheckResult::fail(
            NAME,
            "not found".to_string(),
            Some(
                "Install LLVM (winget install LLVM.LLVM) or Visual Studio's \"C++ Clang tools for Windows\".",
            ),
        ),
    }
}

#[cfg(target_os = "windows")]
fn find_clang_cl() -> Option<std::path::PathBuf> {
    use std::env::{split_paths, var_os};
    use std::path::{Path, PathBuf};

    let on_path = var_os("PATH")
        .map(|paths| split_paths(&paths).collect::<Vec<_>>())
        .unwrap_or_default();
    let llvm = ["ProgramFiles", "ProgramW6432"]
        .into_iter()
        .filter_map(var_os)
        .map(|dir| Path::new(&dir).join(r"LLVM\bin"));
    let visual_studio = var_os("ProgramFiles(x86)")
        .map(|dir| Path::new(&dir).join(r"Microsoft Visual Studio\Installer\vswhere.exe"))
        .and_then(|vswhere| {
            std::process::Command::new(vswhere)
                .args(["-latest", "-products", "*", "-requires"])
                .arg("Microsoft.VisualStudio.Component.VC.Llvm.Clang")
                .args(["-property", "installationPath"])
                .output()
                .ok()
        })
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|out| out.lines().next().map(|line| PathBuf::from(line.trim())))
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(r"VC\Tools\Llvm\x64\bin"));
    on_path
        .into_iter()
        .chain(llvm)
        .chain(visual_studio)
        .map(|dir| dir.join("clang-cl.exe"))
        .find(|path| path.is_file())
}

pub(crate) fn ensure_supported_host() -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let version = current_windows_version().ok_or_else(|| {
            anyhow!("Unable to determine Windows version. LingXia Windows apps require Windows 10 or later.")
        })?;
        if version.is_supported() {
            return Ok(());
        }
        Err(anyhow!(
            "LingXia Windows apps require Windows 10 or later (detected Windows {}).",
            version
        ))
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err(crate::platform::host_support::unsupported_host(
            &PlatformType::Windows,
        ))
    }
}

pub(crate) fn host_doctor_check() -> CheckResult {
    #[cfg(target_os = "windows")]
    {
        match current_windows_version() {
            Some(version) if version.is_supported() => {
                CheckResult::pass("Host OS", format!("Windows {version}"))
            }
            Some(version) => CheckResult::fail(
                "Host OS",
                format!("Windows {version}"),
                Some("LingXia Windows apps require Windows 10 or later."),
            ),
            None => CheckResult::fail(
                "Host OS",
                "unable to determine Windows version".to_string(),
                Some("LingXia Windows apps require Windows 10 or later."),
            ),
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        CheckResult::fail(
            "Host OS",
            format!(
                "Windows builds are only supported on Windows 10 or later (current: {})",
                std::env::consts::OS
            ),
            None::<String>,
        )
    }
}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone, Copy)]
struct WindowsVersion {
    major: u32,
    minor: u32,
    build: u32,
}

#[cfg(target_os = "windows")]
impl WindowsVersion {
    fn is_supported(self) -> bool {
        self.major > 10 || (self.major == 10 && self.build >= 10240)
    }
}

#[cfg(target_os = "windows")]
impl std::fmt::Display for WindowsVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.build)
    }
}

#[cfg(target_os = "windows")]
fn current_windows_version() -> Option<WindowsVersion> {
    #[repr(C)]
    struct OsVersionInfoW {
        os_version_info_size: u32,
        major_version: u32,
        minor_version: u32,
        build_number: u32,
        platform_id: u32,
        csd_version: [u16; 128],
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(version_information: *mut OsVersionInfoW) -> i32;
    }

    let mut info = OsVersionInfoW {
        os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
        major_version: 0,
        minor_version: 0,
        build_number: 0,
        platform_id: 0,
        csd_version: [0; 128],
    };
    let status = unsafe { RtlGetVersion(&mut info) };
    (status == 0).then_some(WindowsVersion {
        major: info.major_version,
        minor: info.minor_version,
        build: info.build_number,
    })
}

fn check_cargo_build() -> CheckResult {
    match command_version_line("cargo", &["--version"], false) {
        Some(version) => CheckResult::pass("Cargo", version),
        None => CheckResult::fail(
            "Cargo",
            "cargo not found in PATH".to_string(),
            Some("Install Rust from https://rustup.rs/"),
        ),
    }
}

fn resolve_windows_executable_name(config: &BuildConfig, windows_dir: &Path) -> Result<String> {
    resolve_windows_executable_name_from_config(config.lingxia_config.as_ref(), windows_dir)
}

fn resolve_windows_executable_name_from_config(
    config: Option<&LingXiaConfig>,
    windows_dir: &Path,
) -> Result<String> {
    if let Some(name) = config
        .and_then(|cfg| cfg.windows.as_ref())
        .and_then(|cfg| cfg.executable_name.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Ok(name.to_string());
    }

    let output = Command::new("cargo")
        .current_dir(windows_dir)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .context("Failed to inspect Windows Cargo targets")?;
    if !output.status.success() {
        return Err(anyhow!(
            "Unable to inspect Windows Cargo targets: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    select_windows_executable(&metadata)
}

fn select_windows_executable(metadata: &serde_json::Value) -> Result<String> {
    let root_id = metadata["workspace_default_members"]
        .as_array()
        .filter(|members| members.len() == 1)
        .and_then(|members| members.first());
    let packages = metadata["packages"]
        .as_array()
        .context("Cargo metadata has no packages")?;
    let package = packages
        .iter()
        .find(|package| Some(&package["id"]) == root_id)
        .or_else(|| (packages.len() == 1).then(|| &packages[0]))
        .context(
            "Set windows.executableName when the Windows workspace has multiple default packages",
        )?;
    let targets = package["targets"]
        .as_array()
        .context("Cargo package has no targets")?;
    let names: Vec<&str> = targets
        .iter()
        .filter(|target| {
            target["kind"]
                .as_array()
                .is_some_and(|kind| kind.iter().any(|k| k == "bin"))
        })
        .filter_map(|target| target["name"].as_str())
        .collect();
    if let Some(default) = package["default_run"]
        .as_str()
        .filter(|name| names.contains(name))
    {
        return Ok(default.to_string());
    }
    match names.as_slice() {
        [name] => Ok((*name).to_string()),
        [] => Err(anyhow!("Windows Cargo package has no binary target")),
        _ => Err(anyhow!(
            "Multiple Windows binaries found: {}. Set windows.executableName or Cargo default-run to select one.",
            names.join(", ")
        )),
    }
}

fn executable_file_name(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    }
}

pub(crate) fn built_executable(config: &BuildConfig) -> Result<PathBuf> {
    let windows_dir = resolve_windows_dir(&config.project_root)?;
    let cargo_target_dir = resolve_cargo_target_dir(&config.project_root);
    let profile_dir = config.profile.as_str();
    let exe_name = resolve_windows_executable_name(config, &windows_dir)?;
    let exe_path = cargo_target_dir
        .join(profile_dir)
        .join(executable_file_name(&exe_name));
    if !exe_path.exists() {
        return Err(anyhow!(
            "Windows executable not found: {}",
            exe_path.display()
        ));
    }

    Ok(exe_path)
}

fn sync_assets_next_to_exe(assets_src: &Path, exe_path: &Path) -> Result<()> {
    if !assets_src.is_dir() {
        return Ok(());
    }
    let exe_dir = exe_path.parent().ok_or_else(|| {
        anyhow!(
            "Windows executable path has no parent: {}",
            exe_path.display()
        )
    })?;
    let assets_dest = exe_dir.join("assets");
    if assets_dest.exists() {
        fs::remove_dir_all(&assets_dest)
            .with_context(|| format!("Failed to clear {}", assets_dest.display()))?;
    }
    crate::platform::apple::copy_dir_recursive(assets_src, &assets_dest)
        .with_context(|| format!("Failed to copy Windows assets to {}", assets_dest.display()))?;
    Ok(())
}

fn current_windows_project_root() -> Result<PathBuf> {
    let current_dir = env::current_dir().context("Failed to get current directory")?;
    super::detector::find_host_project_root(&current_dir, HOST_CONFIG_FILE).ok_or_else(|| {
        anyhow!(
            "No {} found from {}. Run this command inside a LingXia app project.",
            HOST_CONFIG_FILE,
            current_dir.display()
        )
    })
}

pub(crate) fn record_last_build_exe(project_root: &Path, exe_path: &Path) -> Result<()> {
    let marker = last_build_marker_path(project_root)?;
    if let Some(parent) = marker.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    fs::write(&marker, exe_path.to_string_lossy().as_bytes())
        .with_context(|| format!("Failed to write {}", marker.display()))?;
    Ok(())
}

fn latest_runnable_windows_exe(project_root: &Path) -> Result<PathBuf> {
    if let Some(path) = read_last_build_exe(project_root)? {
        return Ok(path);
    }

    let windows_dir = resolve_windows_dir(project_root)?;
    let config = LingXiaConfig::load(project_root).ok();
    let exe_name = executable_file_name(&resolve_windows_executable_name_from_config(
        config.as_ref(),
        &windows_dir,
    )?);

    let mut candidates = Vec::new();
    let cargo_target_dir = resolve_cargo_target_dir(project_root);
    candidates.push((0, cargo_target_dir.join("debug").join(&exe_name)));
    candidates.push((1, cargo_target_dir.join("release").join(&exe_name)));

    if let Some(product_name) = config
        .as_ref()
        .and_then(|config| config.app.as_ref())
        .map(|app| app.product_name.as_str())
        .filter(|value| !value.trim().is_empty())
    {
        candidates.push((
            2,
            resolve_windows_build_dir(project_root)?
                .join("dist")
                .join(product_name)
                .join(&exe_name),
        ));
    }

    candidates
        .into_iter()
        .filter(|(_, path)| path.is_file() && path_sibling_assets_app_json(path).is_file())
        .max_by_key(|(priority, path)| {
            let assets_modified = path_sibling_assets_app_json(path)
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok();
            (assets_modified, *priority)
        })
        .map(|(_, path)| path)
        .ok_or_else(|| {
            anyhow!(
                "No runnable Windows build found. Run `lingxia build --platform windows` first."
            )
        })
}

fn read_last_build_exe(project_root: &Path) -> Result<Option<PathBuf>> {
    let marker = last_build_marker_path(project_root)?;
    if !marker.is_file() {
        return Ok(None);
    }
    let value = fs::read_to_string(&marker)
        .with_context(|| format!("Failed to read {}", marker.display()))?;
    let path = PathBuf::from(value.trim());
    if path.is_file() && path_sibling_assets_app_json(&path).is_file() {
        return Ok(Some(path));
    }
    Ok(None)
}

fn last_build_marker_path(project_root: &Path) -> Result<PathBuf> {
    Ok(resolve_windows_build_dir(project_root)?.join("last-build.txt"))
}

fn path_sibling_assets_app_json(exe_path: &Path) -> PathBuf {
    exe_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("assets")
        .join("app.json")
}

fn terminate_windows_process(exe_name: &str) {
    let _ = Command::new("taskkill")
        .args(["/IM", exe_name, "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn is_windows_manifest(path: &Path) -> bool {
    fs::read_to_string(path)
        .map(|content| content.contains("[package]") && content.contains("lingxia-windows-sdk"))
        .unwrap_or(false)
}

/// `productNames` locale tags → Windows language ids for the EXE's
/// VERSIONINFO blocks, serialized as JSON for the build script. Resolving a
/// tag needs `LocaleNameToLCID`, so this is only meaningful on a Windows host;
/// elsewhere it yields an empty map, which is fine because Windows hosts are
/// only ever built on Windows.
fn windows_name_translations(names: &std::collections::BTreeMap<String, String>) -> Result<String> {
    #[allow(unused_mut)]
    let mut translations: std::collections::BTreeMap<u16, &str> = std::collections::BTreeMap::new();
    for (locale, name) in names {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Globalization::{LOCALE_ALLOW_NEUTRAL_NAMES, LocaleNameToLCID};
            use windows::core::PCWSTR;
            let wide: Vec<u16> = locale.encode_utf16().chain(std::iter::once(0)).collect();
            let id = unsafe { LocaleNameToLCID(PCWSTR(wide.as_ptr()), LOCALE_ALLOW_NEUTRAL_NAMES) }
                as u16;
            if id == 0 || id == 0x1000 {
                eprintln!(
                    "Warning: Windows EXE version resources cannot represent '{locale}'; using productName as its fallback."
                );
                continue;
            }
            if translations.insert(id, name).is_some() {
                eprintln!(
                    "Warning: productNames locale '{locale}' overrides another entry for Windows EXE language {id:#06x}."
                );
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (locale, name);
        }
    }
    Ok(serde_json::to_string(&translations)?)
}

#[cfg(test)]
mod executable_tests {
    use super::*;
    use serde_json::json;

    fn metadata(names: &[&str], default_run: Option<&str>) -> serde_json::Value {
        json!({"workspace_default_members": ["host"], "packages": [{
            "id": "host", "name": "technical-package", "default_run": default_run,
            "targets": names.iter().map(|name| json!({"kind": ["bin"], "name": name})).collect::<Vec<_>>()
        }]})
    }

    #[test]
    fn uses_binary_target_not_package_or_product_name() {
        assert_eq!(
            select_windows_executable(&metadata(&["LingXiaDemo"], None)).unwrap(),
            "LingXiaDemo"
        );
    }

    #[test]
    fn multiple_binaries_require_default_run_or_override() {
        assert!(
            select_windows_executable(&metadata(&["app", "helper"], None))
                .unwrap_err()
                .to_string()
                .contains("windows.executableName")
        );
        assert_eq!(
            select_windows_executable(&metadata(&["app", "helper"], Some("app"))).unwrap(),
            "app"
        );
    }
}
