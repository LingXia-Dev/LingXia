use super::{
    DEFAULT_ABILITY_NAME, HarmonyPlatform, HarmonySigner, ProvisioningManager, SigningConfig,
    SigningMode, project::resolve_harmony_dir, read_bundle_name, resolve_effective_acl_permissions,
};
use crate::config::{LingXiaConfig, ResolvedEnv};
use crate::platform::{
    BuildProfile, Device, DeviceType, InstallConfig, RunConfig, resolve_lingxia_target_dir,
};
use anyhow::{Context, Result, anyhow, bail};
use colored::Colorize;
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::HashSet;
use std::env;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

impl HarmonyPlatform {
    pub(super) fn install_impl(&self, config: &InstallConfig) -> Result<()> {
        let hdc = ensure_command("hdc")?;

        let explicit_artifact = config.artifact_path.is_some();
        let hap_path = if let Some(ref path) = config.artifact_path {
            path.clone()
        } else {
            let harmony_dir = resolve_harmony_dir(&config.project_root, None)?;
            auto_detect_hap(&config.project_root, &harmony_dir)?
        };

        if !hap_path.exists() {
            return Err(anyhow!("HAP not found at: {}", hap_path.display()));
        }
        let artifact = hap_path.clone();

        let target_udids = ensure_device_connected(config.device_id.as_deref())?;

        // An AppGallery `.app` carries release-signed HAPs a device will not take: unpack
        // them and sign each for the device like a plain `.hap`. The temp dir must outlive
        // the install.
        let unpacked = tempfile::tempdir().context("Failed to create a temp dir for the .app")?;
        let sources = if is_app_package(&hap_path) {
            unpack_app_haps(&hap_path, unpacked.path())?
        } else {
            vec![hap_path]
        };

        // Install path is strict: always sign first, then install.
        let haps = sources
            .iter()
            .map(|hap| self.sign_before_install(hap, &config.project_root, &target_udids))
            .collect::<Result<Vec<_>>>()?;
        // The entry module names the bundle.
        let hap_path = haps[0].clone();

        if config.reinstall {
            let package_id = read_hap_bundle_name(&hap_path)
                .ok()
                .or_else(|| infer_harmony_bundle_for_uninstall(&config.project_root));
            if let Some(package_id) = package_id {
                if let Err(err) = self.uninstall_impl(&package_id, config.device_id.as_deref()) {
                    eprintln!(
                        "  {} failed to uninstall {} before install: {}",
                        "Warning:".yellow(),
                        package_id,
                        err
                    );
                }
            } else {
                eprintln!(
                    "  {} could not resolve Harmony bundle name for --reinstall; continuing install",
                    "Warning:".yellow()
                );
            }
        }

        let mut cmd = Command::new(&hdc);
        if let Some(ref device_id) = config.device_id {
            cmd.arg("-t").arg(device_id);
        }
        cmd.arg("install").arg("-r").args(&haps);

        let install_progress = harmony_install_progress(&artifact, config.quiet)?;
        let output = cmd.output().context("Failed to execute hdc install")?;
        finish_harmony_install_progress(install_progress);

        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() || hdc_install_failed(&stdout, &stderr) {
            return Err(anyhow!(
                "hdc install failed:\n{}\n{}",
                stdout.trim(),
                stderr.trim()
            ));
        }

        if let Some(package_id) =
            install_verification_bundle(&hap_path, explicit_artifact, &config.project_root)?
        {
            verify_bundle_installed(&hdc, config.device_id.as_deref(), &package_id)?;
        }

        println!("{}", "  ✓ Installed".green());
        Ok(())
    }

    pub(super) fn uninstall_impl(&self, package_id: &str, device_id: Option<&str>) -> Result<()> {
        let hdc = ensure_command("hdc")?;

        let mut cmd = Command::new(&hdc);
        if let Some(id) = device_id {
            cmd.arg("-t").arg(id);
        }
        cmd.arg("uninstall").arg(package_id);

        let status = cmd.status().context("Failed to execute hdc uninstall")?;
        if !status.success() {
            return Err(anyhow!("Failed to uninstall {}", package_id));
        }

        println!("  {} Uninstalled {}", "✓".green(), package_id);
        Ok(())
    }

    pub(super) fn run_impl(&self, config: &RunConfig) -> Result<()> {
        if config.restart {
            bail!(
                "Restart is not supported for HarmonyOS yet. Use 'lingxia device uninstall' + 'lingxia device launch', or plain 'lingxia device launch'."
            );
        }

        let hdc = ensure_command("hdc")?;

        let ability = config
            .main_activity
            .as_deref()
            .unwrap_or(DEFAULT_ABILITY_NAME);

        let mut cmd = Command::new(&hdc);
        if let Some(ref device_id) = config.device_id {
            cmd.arg("-t").arg(device_id);
        }
        let package_id = match resolve_installed_harmony_bundle(
            &hdc,
            config.device_id.as_deref(),
            &config.package_id,
        ) {
            Ok(Some(id)) => id,
            Ok(None) => {
                return Err(anyhow!(
                    "No installed Harmony bundle matching {} (or {}.<env>) on device. \
                     Run `lingxia device install` first.",
                    config.package_id,
                    config.package_id
                ));
            }
            Err(err) => {
                eprintln!(
                    "{} could not list installed Harmony bundles ({err}); launching {}",
                    "Warning:".yellow(),
                    config.package_id
                );
                config.package_id.clone()
            }
        };

        cmd.arg("shell")
            .arg("aa")
            .arg("start")
            .arg("-a")
            .arg(ability)
            .arg("-b")
            .arg(&package_id);
        if let Some(token) = config
            .dev_bootstrap
            .as_deref()
            .filter(|t| !t.trim().is_empty())
        {
            cmd.arg("--ps").arg("lxDevBootstrap").arg(token);
        }

        let output = cmd
            .output()
            .context("Failed to execute hdc shell aa start")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() || stdout.contains("error:") || stderr.contains("error:") {
            let msg = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else {
                stdout.trim().to_string()
            };
            return Err(anyhow!(
                "Failed to launch app (bundle={}, ability={}): {}",
                package_id,
                ability,
                msg
            ));
        }

        println!("  {} App launched", "✓".green());
        Ok(())
    }

    pub(super) fn list_devices_impl(&self) -> Result<Vec<Device>> {
        let hdc = ensure_command("hdc")?;

        let output = Command::new(&hdc)
            .arg("list")
            .arg("targets")
            .output()
            .context("Failed to execute hdc list targets")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let devices: Vec<Device> = stdout
            .lines()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty() && *line != "[Empty]")
            .map(|line| Device {
                id: line.to_string(),
                name: None,
                device_type: if line.contains("emulator") || line.starts_with("127.0.0.1") {
                    DeviceType::Emulator
                } else {
                    DeviceType::Physical
                },
                online: true,
            })
            .collect();

        Ok(devices)
    }

    /// Sign input HAP before install regardless of current filename.
    fn sign_before_install(
        &self,
        hap_path: &Path,
        project_root: &Path,
        target_udids: &[String],
    ) -> Result<PathBuf> {
        let mut output_path = install_signed_output_path(hap_path);

        if output_path == hap_path {
            output_path = hap_path.with_file_name(format!(
                "{}-resigned.hap",
                hap_path.file_stem().unwrap_or_default().to_string_lossy()
            ));
        }

        self.sign_hap_with_project_config_at(
            hap_path,
            project_root,
            output_path,
            BuildProfile::Debug,
            target_udids,
            None,
        )
    }

    pub(super) fn sign_hap_with_project_config(
        &self,
        input_hap: &Path,
        project_root: &Path,
        build_profile: BuildProfile,
        resolved_env: Option<&ResolvedEnv>,
    ) -> Result<PathBuf> {
        let output_path = signed_output_path(input_hap);
        self.sign_hap_with_project_config_at(
            input_hap,
            project_root,
            output_path,
            build_profile,
            &[],
            resolved_env,
        )
    }

    fn sign_hap_with_project_config_at(
        &self,
        input_hap: &Path,
        project_root: &Path,
        output_path: PathBuf,
        build_profile: BuildProfile,
        target_udids: &[String],
        resolved_env: Option<&ResolvedEnv>,
    ) -> Result<PathBuf> {
        let bundle_name = signing_bundle_name(input_hap, project_root, resolved_env)?;
        let signing = load_signing_config(&bundle_name, build_profile, target_udids)?;
        let signer = HarmonySigner::new_native();
        let is_app = input_hap
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
        // Every HAP is re-laid out before signing, whatever its name and whether it is already
        // signed: an unaligned stored .abc cannot be mapped and the app dies at launch.
        let aligned_dir = tempfile::tempdir().context("Failed to create a temp dir for the HAP")?;
        let signing_input = if is_app {
            input_hap.to_path_buf()
        } else {
            let aligned = aligned_dir.path().join("aligned.hap");
            align_hap_entries(input_hap, &aligned)?;
            aligned
        };
        let signing_input = signing_input.as_path();
        println!(
            "  {} Signing Harmony package `{}` (Rust native signer)...",
            "→".dimmed(),
            bundle_name
        );
        let staging_path = output_path.with_extension(format!(
            "{}.signing",
            output_path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("hap")
        ));
        let _ = std::fs::remove_file(&staging_path);
        if let Err(err) = signer
            .sign_hap(&signing, signing_input, &staging_path)
            .context("HAP signing failed")
            .and_then(|()| {
                signer
                    .verify_hap(&staging_path)
                    .context("Signed HAP verification failed")
            })
        {
            let _ = std::fs::remove_file(&staging_path);
            return Err(err);
        }
        std::fs::rename(&staging_path, &output_path).with_context(|| {
            let _ = std::fs::remove_file(&staging_path);
            format!(
                "Failed to move verified HAP into place at {}",
                output_path.display()
            )
        })?;

        println!(
            "  {} Signed package created: {}",
            "✓".green(),
            output_path.display()
        );
        Ok(output_path)
    }
}

fn signing_bundle_name(
    hap_path: &Path,
    project_root: &Path,
    resolved_env: Option<&ResolvedEnv>,
) -> Result<String> {
    match read_hap_bundle_name(hap_path) {
        Ok(name) => Ok(name),
        Err(hap_err) => {
            fallback_signing_bundle_name(project_root, resolved_env).with_context(|| {
                format!(
                    "Could not read app.bundleName from HAP {} ({hap_err})",
                    hap_path.display()
                )
            })
        }
    }
}

fn fallback_signing_bundle_name(
    project_root: &Path,
    resolved_env: Option<&ResolvedEnv>,
) -> Result<String> {
    let config = LingXiaConfig::load(project_root)?;
    match resolved_env {
        Some(env) => config.resolved_package_id_with_suffix("harmony", env),
        None => bail!(
            "Could not resolve Harmony signing bundle without HAP app.bundleName or a build env"
        ),
    }
}

fn load_signing_config(
    bundle_name: &str,
    build_profile: BuildProfile,
    target_udids: &[String],
) -> Result<SigningConfig> {
    let mode = match build_profile {
        BuildProfile::Debug => SigningMode::Debug,
        BuildProfile::Release => SigningMode::Release,
    };
    let resolution = resolve_effective_acl_permissions(bundle_name);
    if !resolution.missing_permissions.is_empty() {
        eprintln!(
            "{} Harmony restricted ACL permissions not granted for `{}`: {}",
            "Warning:".yellow(),
            bundle_name,
            resolution.missing_permissions.join(", ")
        );
    }
    if !resolution.can_sync_managed_permissions {
        eprintln!(
            "{} Harmony ACL approvals are not verified; signing will proceed without requesting managed restricted ACL permissions.",
            "Warning:".yellow()
        );
    }
    let effective_acl_permissions = resolution.effective_permissions;

    // Debug profiles require a device list. Build-time signing does not
    // receive `--device`, so pick up whatever is currently connected.
    let resolved_udids = if target_udids.is_empty() && mode == SigningMode::Debug {
        discover_connected_harmony_udids()
    } else {
        target_udids.to_vec()
    };

    let mut provisioning = ProvisioningManager::from_storage()?;
    provisioning.prepare_signing_config(
        bundle_name,
        mode,
        &resolved_udids,
        &effective_acl_permissions,
    )
}

fn discover_connected_harmony_udids() -> Vec<String> {
    let Ok(targets) = connected_devices() else {
        return Vec::new();
    };
    targets
        .iter()
        .filter_map(|target| fetch_harmony_udid(target).ok())
        .collect()
}

pub(super) fn ensure_command(name: &str) -> Result<PathBuf> {
    resolve_command_path(name).ok_or_else(|| {
        anyhow!(
            "'{}' not found. Install Harmony command-line tools and set OHOS_NDK_HOME.\n\
             Also ensure '{}' is available in PATH or under the OHOS_NDK_HOME tool directories.",
            name,
            name
        )
    })
}

pub(super) fn resolve_command_path(name: &str) -> Option<PathBuf> {
    if let Ok(path) = which::which(name) {
        return Some(path);
    }
    resolve_command_from_ohos_ndk_home(name)
}

fn resolve_command_from_ohos_ndk_home(name: &str) -> Option<PathBuf> {
    let ndk_home = env::var("OHOS_NDK_HOME").ok()?;
    let ndk_home = PathBuf::from(ndk_home);
    if !ndk_home.exists() {
        return None;
    }

    let mut candidates = Vec::new();
    let toolchains = ndk_home.join("toolchains");
    let root = ndk_home
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf());

    if name == "hdc" {
        candidates.push(toolchains.join("hdc"));
        candidates.push(toolchains.join("hdc.exe"));
        candidates.push(toolchains.join("hdc.cmd"));
        candidates.push(toolchains.join("hdc.bat"));
    } else {
        candidates.push(toolchains.join(name));
        candidates.push(toolchains.join(format!("{name}.exe")));
        candidates.push(toolchains.join(format!("{name}.cmd")));
        candidates.push(toolchains.join(format!("{name}.bat")));
        candidates.push(toolchains.join(name).join("bin").join(name));
        candidates.push(
            toolchains
                .join(name)
                .join("bin")
                .join(format!("{name}.exe")),
        );
        candidates.push(
            toolchains
                .join(name)
                .join("bin")
                .join(format!("{name}.cmd")),
        );
        candidates.push(
            toolchains
                .join(name)
                .join("bin")
                .join(format!("{name}.bat")),
        );
    }

    if let Some(root) = root {
        candidates.push(root.join("bin").join(name));
        candidates.push(root.join("bin").join(format!("{name}.exe")));
        candidates.push(root.join("bin").join(format!("{name}.cmd")));
        candidates.push(root.join("bin").join(format!("{name}.bat")));
    }

    candidates.into_iter().find(|candidate| candidate.is_file())
}

fn ensure_device_connected(device_id: Option<&str>) -> Result<Vec<String>> {
    let targets = connected_devices()?;

    if targets.is_empty() {
        return Err(anyhow!(
            "No HarmonyOS device connected. Connect a device via USB or start an emulator."
        ));
    }

    if let Some(id) = device_id {
        if let Some(exact) = targets.iter().find(|candidate| candidate.as_str() == id) {
            return Ok(vec![fetch_harmony_udid(exact)?]);
        }
        if let Some(partial) = targets.iter().find(|candidate| candidate.contains(id)) {
            return Ok(vec![fetch_harmony_udid(partial)?]);
        }

        return Err(anyhow!(
            "Device '{}' not found. Available devices: {}",
            id,
            targets.join(", ")
        ));
    }

    targets
        .iter()
        .map(|target| fetch_harmony_udid(target))
        .collect()
}

fn infer_harmony_bundle_for_uninstall(project_root: &Path) -> Option<String> {
    let harmony_dir = resolve_harmony_dir(project_root, None).ok()?;
    read_bundle_name(&harmony_dir).ok()
}

fn install_verification_bundle(
    hap_path: &Path,
    explicit_artifact: bool,
    project_root: &Path,
) -> Result<Option<String>> {
    match read_hap_bundle_name(hap_path) {
        Ok(package_id) => Ok(Some(package_id)),
        Err(err) if explicit_artifact => Err(err),
        Err(_) => Ok(infer_harmony_bundle_for_uninstall(project_root)),
    }
}

fn harmony_install_progress(hap_path: &Path, quiet: bool) -> Result<Option<ProgressBar>> {
    if quiet {
        return Ok(None);
    }
    let size_mb = hap_path
        .metadata()
        .map(|metadata| metadata.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    let file_name = hap_path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("HAP");
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(
        ProgressStyle::with_template("  {spinner:.cyan} {msg}")
            .unwrap_or_else(|_| ProgressStyle::default_spinner()),
    );
    spinner.set_message(format!("Installing {file_name} ({size_mb:.1} MB)..."));
    spinner.enable_steady_tick(std::time::Duration::from_millis(80));
    Ok(Some(spinner))
}

fn finish_harmony_install_progress(progress: Option<ProgressBar>) {
    if let Some(progress) = progress {
        progress.finish_and_clear();
    }
}

/// An AppGallery `.app`: a zip of signed HAPs. An iOS `.app` is a directory.
fn is_app_package(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
}

/// Unpack the HAPs of an AppGallery `.app` into `dir`, entry module first.
fn unpack_app_haps(app: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    let file = File::open(app).with_context(|| format!("Failed to open {}", app.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("{} is not an AppGallery .app (not a zip)", app.display()))?;
    let mut haps = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let extension = name
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("hap") => {}
            Some("hsp") => bail!(
                "{} carries a shared package ({}); `lingxia device install` installs HAPs only",
                app.display(),
                name.display()
            ),
            _ => continue,
        }
        let Some(file_name) = name.file_name() else {
            continue;
        };
        let dest = dir.join(file_name);
        let mut out =
            File::create(&dest).with_context(|| format!("Failed to unpack {}", dest.display()))?;
        std::io::copy(&mut entry, &mut out).with_context(|| {
            format!("Failed to unpack {} from {}", name.display(), app.display())
        })?;
        haps.push(dest);
    }
    if haps.is_empty() {
        bail!("{} carries no .hap", app.display());
    }
    haps.sort_by_key(|hap| !is_entry_hap(hap));
    Ok(haps)
}

fn is_entry_hap(hap_path: &Path) -> bool {
    read_hap_module_json(hap_path).is_ok_and(|root| {
        root.get("module")
            .and_then(|module| module.get("type"))
            .and_then(serde_json::Value::as_str)
            == Some("entry")
    })
}

fn read_hap_module_json(hap_path: &Path) -> Result<serde_json::Value> {
    let file = File::open(hap_path)
        .with_context(|| format!("Failed to open HAP {}", hap_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("Failed to read HAP {}", hap_path.display()))?;
    let mut module = archive
        .by_name("module.json")
        .with_context(|| format!("HAP {} is missing module.json", hap_path.display()))?;
    let mut content = String::new();
    module
        .read_to_string(&mut content)
        .with_context(|| format!("Failed to read module.json from {}", hap_path.display()))?;
    serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse module.json from {}", hap_path.display()))
}

fn read_hap_bundle_name(hap_path: &Path) -> Result<String> {
    let root = read_hap_module_json(hap_path)?;
    root.get("app")
        .and_then(|app| app.get("bundleName"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            anyhow!(
                "HAP {} module.json missing app.bundleName",
                hap_path.display()
            )
        })
}

fn resolve_installed_harmony_bundle(
    hdc: &Path,
    device_id: Option<&str>,
    base_id: &str,
) -> Result<Option<String>> {
    let installed = list_installed_harmony_bundles(hdc, device_id)?;
    Ok(pick_installed_package_variant(base_id, &installed))
}

/// Whether exactly `bundle_name` (env suffix included) is installed.
pub fn bundle_installed(device_id: Option<&str>, bundle_name: &str) -> Result<bool> {
    let hdc = ensure_command("hdc")?;
    Ok(list_installed_harmony_bundles(&hdc, device_id)?
        .iter()
        .any(|installed| installed == bundle_name))
}

fn list_installed_harmony_bundles(hdc: &Path, device_id: Option<&str>) -> Result<Vec<String>> {
    let mut cmd = Command::new(hdc);
    if let Some(device_id) = device_id {
        cmd.arg("-t").arg(device_id);
    }
    cmd.arg("shell").arg("bm").arg("dump").arg("-a");
    let output = cmd
        .output()
        .context("Failed to execute hdc shell bm dump -a")?;
    if !output.status.success() {
        return Err(anyhow!(
            "hdc shell bm dump -a failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(parse_harmony_bundle_names(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

fn parse_harmony_bundle_names(dump: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    for line in dump.lines() {
        let trimmed = line.trim().trim_end_matches(',');
        if trimmed.is_empty() {
            continue;
        }
        let value = if let Some(rest) = trimmed.strip_prefix("bundleName:") {
            rest.trim()
        } else if let Some(rest) = trimmed.strip_prefix("\"bundleName\"") {
            rest.trim().trim_start_matches(':').trim()
        } else if looks_like_harmony_bundle_id(trimmed) {
            trimmed
        } else {
            continue;
        };
        let name = value.trim_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace());
        if name.is_empty() || !seen.insert(name.to_string()) {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

fn looks_like_harmony_bundle_id(value: &str) -> bool {
    if !value.contains('.') || value.contains(' ') || value.ends_with(':') {
        return false;
    }
    value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

fn pick_installed_package_variant(base_id: &str, installed: &[String]) -> Option<String> {
    let prefix = format!("{base_id}.");
    let mut matches: Vec<String> = installed
        .iter()
        .filter(|pkg| {
            pkg.as_str() == base_id
                || pkg
                    .strip_prefix(&prefix)
                    .map(|rest| !rest.is_empty() && !rest.contains('.'))
                    .unwrap_or(false)
        })
        .cloned()
        .collect();
    if matches.is_empty() {
        return None;
    }
    if let Some(idx) = matches.iter().position(|pkg| pkg == base_id) {
        return Some(matches.swap_remove(idx));
    }
    if matches.len() > 1 {
        eprintln!(
            "{} multiple installed variants of {base_id}: {:?} — picking {}",
            "warn:".yellow(),
            matches,
            matches[0]
        );
    }
    Some(matches.remove(0))
}

fn verify_bundle_installed(hdc: &Path, device_id: Option<&str>, package_id: &str) -> Result<()> {
    let mut cmd = Command::new(hdc);
    if let Some(device_id) = device_id {
        cmd.arg("-t").arg(device_id);
    }
    cmd.arg("shell")
        .arg("bm")
        .arg("dump")
        .arg("-n")
        .arg(package_id);

    let output = cmd
        .output()
        .with_context(|| format!("Failed to verify installed Harmony bundle {package_id}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success()
        || hdc_command_failed(&stdout, &stderr)
        || stdout.contains("failed to get information")
    {
        return Err(anyhow!(
            "Harmony install did not register bundle `{}`.\n{}\n{}",
            package_id,
            stdout.trim(),
            stderr.trim()
        ));
    }
    Ok(())
}

fn connected_devices() -> Result<Vec<String>> {
    let hdc = ensure_command("hdc")?;
    let output = Command::new(&hdc)
        .arg("list")
        .arg("targets")
        .output()
        .context("Failed to execute hdc list targets")?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty() && line != "[Empty]")
        .collect())
}

fn fetch_harmony_udid(target: &str) -> Result<String> {
    let hdc = ensure_command("hdc")?;
    let output = Command::new(&hdc)
        .arg("-t")
        .arg(target)
        .arg("shell")
        .arg("bm")
        .arg("get")
        .arg("-u")
        .output()
        .with_context(|| format!("Failed to query Harmony UDID for target {target}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(anyhow!(
            "Failed to query Harmony UDID for target {}: {}\n{}",
            target,
            stdout.trim(),
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let udid = stdout
        .split(|ch: char| !ch.is_ascii_hexdigit())
        .find(|token| token.len() >= 32)
        .map(str::to_string)
        .ok_or_else(|| {
            anyhow!(
                "Failed to parse Harmony UDID from hdc output: {}",
                stdout.trim()
            )
        })?;

    Ok(udid)
}

fn auto_detect_hap(project_root: &Path, harmony_dir: &Path) -> Result<PathBuf> {
    // Builds emit the hap under `target/lingxia/harmony/build/<env>/`; a
    // DevEco build leaves it in the source tree. The newest wins.
    let mut candidates: Vec<PathBuf> = Vec::new();
    let staging_root = resolve_lingxia_target_dir(project_root)
        .join("harmony")
        .join("build");
    if let Ok(entries) = std::fs::read_dir(&staging_root) {
        for entry in entries.flatten() {
            collect_hap_candidates(&entry.path(), &mut candidates);
        }
    }
    collect_hap_candidates(harmony_dir, &mut candidates);

    candidates
        .into_iter()
        .filter(|p| p.is_file())
        .max_by_key(|p| std::fs::metadata(p).and_then(|meta| meta.modified()).ok())
        .ok_or_else(|| {
            anyhow!("No HAP found. Build the project first with 'lingxia build --platform harmony'")
        })
}

fn collect_hap_candidates(base: &Path, out: &mut Vec<PathBuf>) {
    let outputs = base.join("entry/build/default/outputs/default");
    let signed = outputs.join("entry-default-signed.hap");
    let unsigned = outputs.join("entry-default-unsigned.hap");
    if signed.exists() {
        out.push(signed);
    } else if unsigned.exists() {
        out.push(unsigned);
    }
}

fn signed_output_path(input_hap: &Path) -> PathBuf {
    let file_name = input_hap
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if file_name.contains("unsigned") {
        return input_hap.with_file_name(file_name.replace("unsigned", "signed"));
    }
    let stem = input_hap
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let extension = input_hap
        .extension()
        .unwrap_or(std::ffi::OsStr::new("hap"))
        .to_string_lossy();
    input_hap.with_file_name(format!("{stem}-signed.{extension}"))
}

fn install_signed_output_path(input_hap: &Path) -> PathBuf {
    let stem = input_hap
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let normalized = stem
        .trim_end_matches("-unsigned")
        .trim_end_matches("-signed")
        .trim_end_matches("-install-signed");
    input_hap.with_file_name(format!("{normalized}-install-signed.hap"))
}

#[derive(Debug)]
struct CentralEntry {
    start: usize,
    end: usize,
    name: String,
    local_offset: u32,
}

#[derive(Debug)]
struct LocalEntry {
    central_index: usize,
    local_offset: usize,
    name: String,
    method: u16,
    header: Vec<u8>,
    name_bytes: Vec<u8>,
    extra: Vec<u8>,
    data: Vec<u8>,
}

fn align_hap_entries(input_hap: &Path, output_hap: &Path) -> Result<()> {
    const EOCD_MIN_SIZE: usize = 22;
    const LOCAL_HEADER_SIZE: usize = 30;
    const ALIGNMENT: usize = 4096;

    let data = std::fs::read(input_hap)
        .with_context(|| format!("Failed to read HAP {}", input_hap.display()))?;
    let eocd = find_eocd(&data)?;
    let cd_size = read_u32(&data, eocd + 12)? as usize;
    let cd_offset = read_u32(&data, eocd + 16)? as usize;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| anyhow!("Central directory size overflow"))?;
    if eocd < EOCD_MIN_SIZE || cd_end > data.len() || cd_end > eocd {
        bail!("Invalid HAP central directory layout");
    }

    let entries = parse_central_entries(&data, cd_offset, cd_end)?;
    let mut local_entries = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| parse_local_entry(&data, cd_offset, index, entry))
        .collect::<Result<Vec<_>>>()?;
    local_entries.sort_by_key(|entry| {
        (
            runnable_order(&entry.name),
            entry.local_offset,
            entry.central_index,
        )
    });

    let mut out = Vec::with_capacity(data.len() + entries.len() * ALIGNMENT);
    let mut offset_map = std::collections::HashMap::new();
    let mut extra_len_map = std::collections::HashMap::new();
    let mut extra_map = std::collections::HashMap::new();

    for entry in local_entries {
        let new_local_offset = out.len();
        let current_data_offset =
            new_local_offset + LOCAL_HEADER_SIZE + entry.name_bytes.len() + entry.extra.len();
        let padding = if entry.method == 0 {
            (ALIGNMENT - (current_data_offset % ALIGNMENT)) % ALIGNMENT
        } else {
            0
        };
        let new_extra_len = entry.extra.len() + padding;
        if new_extra_len > u16::MAX as usize {
            bail!("ZIP extra field too large for {}", entry.name);
        }
        let mut header = entry.header;
        header[28..30].copy_from_slice(&(new_extra_len as u16).to_le_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(&entry.name_bytes);
        out.extend_from_slice(&entry.extra);
        out.resize(out.len() + padding, 0);
        out.extend_from_slice(&entry.data);

        let mut central_extra = entry.extra;
        central_extra.resize(central_extra.len() + padding, 0);
        offset_map.insert(entry.local_offset as u32, new_local_offset as u32);
        extra_len_map.insert(entry.central_index, new_extra_len);
        extra_map.insert(entry.central_index, central_extra);
    }

    let new_cd_offset = out.len();
    for (index, entry) in entries.iter().enumerate() {
        let Some(new_offset) = offset_map.get(&entry.local_offset) else {
            bail!("Missing rewritten local offset for {}", entry.name);
        };
        let Some(extra) = extra_map.get(&index) else {
            bail!("Missing rewritten central extra for {}", entry.name);
        };
        let Some(extra_len) = extra_len_map.get(&index) else {
            bail!("Missing rewritten central extra length for {}", entry.name);
        };
        let name_len = read_u16(&data, entry.start + 28)? as usize;
        let old_extra_len = read_u16(&data, entry.start + 30)? as usize;
        let name_start = entry.start + 46;
        let extra_start = name_start + name_len;
        let comment_start = extra_start + old_extra_len;
        let mut header = data[entry.start..entry.start + 46].to_vec();
        header[30..32].copy_from_slice(&(*extra_len as u16).to_le_bytes());
        header[42..46].copy_from_slice(&new_offset.to_le_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(&data[name_start..extra_start]);
        out.extend_from_slice(extra);
        out.extend_from_slice(&data[comment_start..entry.end]);
    }

    let mut eocd_bytes = data[eocd..].to_vec();
    let new_cd_size = out.len() - new_cd_offset;
    eocd_bytes[12..16].copy_from_slice(&(new_cd_size as u32).to_le_bytes());
    eocd_bytes[16..20].copy_from_slice(&(new_cd_offset as u32).to_le_bytes());
    out.extend_from_slice(&eocd_bytes);

    std::fs::write(output_hap, out)
        .with_context(|| format!("Failed to write aligned HAP {}", output_hap.display()))?;
    Ok(())
}

fn parse_local_entry(
    data: &[u8],
    cd_offset: usize,
    central_index: usize,
    central: &CentralEntry,
) -> Result<LocalEntry> {
    let local_offset = central.local_offset as usize;
    if local_offset + 30 > cd_offset || read_u32(data, local_offset)? != 0x0403_4b50 {
        bail!("Invalid local entry offset for {}", central.name);
    }
    let name_len = read_u16(data, local_offset + 26)? as usize;
    let extra_len = read_u16(data, local_offset + 28)? as usize;
    let method = read_u16(data, local_offset + 8)?;
    let compressed_size = read_u32(data, local_offset + 18)? as usize;
    let name_start = local_offset + 30;
    let extra_start = name_start + name_len;
    let data_offset = extra_start + extra_len;
    let data_end = data_offset
        .checked_add(compressed_size)
        .ok_or_else(|| anyhow!("Local entry size overflow"))?;
    if data_end > cd_offset {
        bail!("Invalid local entry data range for {}", central.name);
    }
    Ok(LocalEntry {
        central_index,
        local_offset,
        name: central.name.clone(),
        method,
        header: data[local_offset..local_offset + 30].to_vec(),
        name_bytes: data[name_start..extra_start].to_vec(),
        extra: data[extra_start..data_offset].to_vec(),
        data: data[data_offset..data_end].to_vec(),
    })
}

fn runnable_order(name: &str) -> u8 {
    if name.ends_with(".abc") {
        0
    } else if name.ends_with(".an") || name.starts_with("libs/") {
        1
    } else if name == ".pages.info" {
        2
    } else if name == "ets/sourceMaps.map" {
        3
    } else {
        4
    }
}

fn parse_central_entries(data: &[u8], mut offset: usize, end: usize) -> Result<Vec<CentralEntry>> {
    let mut entries = Vec::new();
    while offset < end {
        if offset + 46 > end || read_u32(data, offset)? != 0x0201_4b50 {
            bail!("Invalid central directory entry");
        }
        let name_len = read_u16(data, offset + 28)? as usize;
        let extra_len = read_u16(data, offset + 30)? as usize;
        let comment_len = read_u16(data, offset + 32)? as usize;
        let local_offset = read_u32(data, offset + 42)?;
        let name_start = offset + 46;
        let name_end = name_start + name_len;
        let next = name_end + extra_len + comment_len;
        if next > end {
            bail!("Invalid central directory entry size");
        }
        let name = std::str::from_utf8(&data[name_start..name_end])
            .unwrap_or_default()
            .to_string();
        entries.push(CentralEntry {
            start: offset,
            end: next,
            name,
            local_offset,
        });
        offset = next;
    }
    Ok(entries)
}

fn find_eocd(data: &[u8]) -> Result<usize> {
    let min = 22usize;
    if data.len() < min {
        bail!("File too small to be a ZIP");
    }
    let search_start = data.len().saturating_sub(min + 65535);
    for index in (search_start..=data.len() - min).rev() {
        if data[index..index + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let comment_len = read_u16(data, index + 20)? as usize;
            if index + min + comment_len == data.len() {
                return Ok(index);
            }
        }
    }
    bail!("End of central directory not found")
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16> {
    let bytes = data
        .get(offset..offset + 2)
        .ok_or_else(|| anyhow!("Unexpected EOF reading u16"))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| anyhow!("Unexpected EOF reading u32"))?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn hdc_install_failed(stdout: &str, stderr: &str) -> bool {
    hdc_command_failed(stdout, stderr)
}

fn hdc_command_failed(stdout: &str, stderr: &str) -> bool {
    fn has_failure_marker(text: &str) -> bool {
        let lower = text.to_ascii_lowercase();
        lower.contains("[fail]")
            || lower.contains("error:")
            || lower.contains("failed")
            || lower.contains("fail to")
            || lower.contains("install failed")
    }

    has_failure_marker(stdout) || has_failure_marker(stderr)
}

#[cfg(test)]
mod tests {
    use super::{
        align_hap_entries, hdc_install_failed, parse_harmony_bundle_names,
        pick_installed_package_variant, read_hap_bundle_name, signing_bundle_name, unpack_app_haps,
    };
    use std::fs;
    use std::io::Write;
    use tempfile::tempdir;

    fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn hap(module_type: &str) -> Vec<u8> {
        let module = format!(
            r#"{{"app":{{"bundleName":"com.example.demo"}},"module":{{"type":"{module_type}"}}}}"#
        );
        zip_bytes(&[("module.json", module.as_bytes())])
    }

    #[test]
    fn an_app_unpacks_its_haps_entry_first() {
        let temp = tempdir().unwrap();
        let app = temp.path().join("demo.app");
        let feature = hap("feature");
        let entry = hap("entry");
        fs::write(
            &app,
            zip_bytes(&[
                ("pack.info", b"{}"),
                ("demo-feature-default-signed.hap", &feature),
                ("demo-entry-default-signed.hap", &entry),
            ]),
        )
        .unwrap();
        let out = temp.path().join("out");
        fs::create_dir(&out).unwrap();

        let haps = unpack_app_haps(&app, &out).unwrap();

        let names: Vec<_> = haps
            .iter()
            .map(|hap| hap.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "demo-entry-default-signed.hap",
                "demo-feature-default-signed.hap"
            ]
        );
        assert_eq!(read_hap_bundle_name(&haps[0]).unwrap(), "com.example.demo");
    }

    #[test]
    fn an_app_with_a_shared_package_or_no_hap_is_refused() {
        let temp = tempdir().unwrap();
        let out = temp.path().join("out");
        fs::create_dir(&out).unwrap();
        let shared = temp.path().join("shared.app");
        fs::write(&shared, zip_bytes(&[("lib.hsp", b"hsp")])).unwrap();
        let empty = temp.path().join("empty.app");
        fs::write(&empty, zip_bytes(&[("pack.info", b"{}")])).unwrap();

        let err = unpack_app_haps(&shared, &out).unwrap_err().to_string();
        assert!(err.contains("shared package"), "{err}");
        let err = unpack_app_haps(&empty, &out).unwrap_err().to_string();
        assert!(err.contains("carries no .hap"), "{err}");
    }

    /// Offsets of each entry's data, by name, read from the local headers.
    fn data_offsets(bytes: &[u8]) -> Vec<(String, usize)> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        (0..archive.len())
            .map(|i| {
                let file = archive.by_index(i).unwrap();
                (
                    file.name().unwrap().to_string(),
                    file.data_start().unwrap() as usize,
                )
            })
            .collect()
    }

    #[test]
    fn a_hap_is_aligned_for_mapping_whatever_its_name_and_signature() {
        let temp = tempdir().unwrap();
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer.start_file("module.json", stored).unwrap();
        writer.write_all(b"{}").unwrap();
        writer.start_file("ets/modules.abc", stored).unwrap();
        writer.write_all(&[7u8; 5000]).unwrap();
        let plain = writer.finish().unwrap().into_inner();
        // A signed HAP carries its signing block between the entries and the central directory.
        let eocd = plain.len() - 22;
        let cd_offset =
            u32::from_le_bytes(plain[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
        let block = vec![0xAB; 333];
        let mut signed = plain[..cd_offset].to_vec();
        signed.extend_from_slice(&block);
        signed.extend_from_slice(&plain[cd_offset..]);
        let new_eocd = signed.len() - 22;
        signed[new_eocd + 16..new_eocd + 20]
            .copy_from_slice(&((cd_offset + block.len()) as u32).to_le_bytes());
        assert!(data_offsets(&signed).iter().any(|(_, at)| at % 4096 != 0));

        let input = temp.path().join("showcase.hap");
        fs::write(&input, &signed).unwrap();
        let output = temp.path().join("out.hap");
        align_hap_entries(&input, &output).unwrap();

        let aligned = fs::read(&output).unwrap();
        for (name, at) in data_offsets(&aligned) {
            assert_eq!(at % 4096, 0, "{name} starts at {at}");
        }
        assert!(!aligned.windows(block.len()).any(|w| w == block.as_slice()));
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(aligned)).unwrap();
        let mut abc = Vec::new();
        std::io::Read::read_to_end(&mut archive.by_name("ets/modules.abc").unwrap(), &mut abc)
            .unwrap();
        assert_eq!(abc, vec![7u8; 5000]);
    }

    #[test]
    fn hdc_install_failed_detects_fail_marker_with_success_exit() {
        assert!(hdc_install_failed(
            "[Fail][E001005] Device not found or connected",
            ""
        ));
    }

    #[test]
    fn read_hap_bundle_name_uses_app_bundle_name() {
        let temp = tempdir().unwrap();
        let hap_path = temp.path().join("entry-default.hap");
        let file = fs::File::create(&hap_path).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        archive
            .start_file("module.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(br#"{"app":{"bundleName":"app.lingxia.test"},"module":{"name":"entry"}}"#)
            .unwrap();
        archive.finish().unwrap();

        assert_eq!(read_hap_bundle_name(&hap_path).unwrap(), "app.lingxia.test");
    }

    #[test]
    fn signing_bundle_name_prefers_hap_module_json() {
        let temp = tempdir().unwrap();
        let hap_path = temp.path().join("entry-default-unsigned.hap");
        let file = fs::File::create(&hap_path).unwrap();
        let mut archive = zip::ZipWriter::new(file);
        archive
            .start_file("module.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(br#"{"app":{"bundleName":"com.example.app.dev"},"module":{"name":"entry"}}"#)
            .unwrap();
        archive.finish().unwrap();

        assert_eq!(
            signing_bundle_name(&hap_path, temp.path(), None).unwrap(),
            "com.example.app.dev"
        );
    }

    #[test]
    fn parse_harmony_bundle_names_reads_dump_a_list() {
        let dump = "ID: 100:\ncom.huawei.hmos.settings\ncom.example.app\ncom.example.app.dev\n";
        assert_eq!(
            parse_harmony_bundle_names(dump),
            vec![
                "com.huawei.hmos.settings".to_string(),
                "com.example.app".to_string(),
                "com.example.app.dev".to_string()
            ]
        );
    }

    #[test]
    fn parse_harmony_bundle_names_reads_plain_and_json_fields() {
        let dump = r#"
ID: 1
	bundleName: com.example.app
	appId: 123
"bundleName": "com.example.app.dev",
bundleName: com.example.app
"#;
        let names = parse_harmony_bundle_names(dump);
        assert_eq!(
            names,
            vec![
                "com.example.app".to_string(),
                "com.example.app.dev".to_string()
            ]
        );
    }

    #[test]
    fn pick_installed_package_variant_prefers_canonical_id() {
        let installed = vec![
            "com.example.app.dev".to_string(),
            "com.example.app".to_string(),
            "com.other.app".to_string(),
        ];
        assert_eq!(
            pick_installed_package_variant("com.example.app", &installed).as_deref(),
            Some("com.example.app")
        );
        assert_eq!(
            pick_installed_package_variant("com.example.app.dev", &installed).as_deref(),
            Some("com.example.app.dev")
        );
        assert_eq!(
            pick_installed_package_variant("com.missing.app", &installed),
            None
        );
    }

    #[test]
    fn pick_installed_package_variant_accepts_single_segment_suffix() {
        let installed = vec!["com.example.app.dev".to_string()];
        assert_eq!(
            pick_installed_package_variant("com.example.app", &installed).as_deref(),
            Some("com.example.app.dev")
        );
    }
}
