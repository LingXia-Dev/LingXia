use crate::commands::rust::cargo_version_line;
use crate::config::{HOST_CONFIG_FILE, LingXiaConfig, has_host_config};
use crate::platform::detector::PlatformType;
use crate::platform::doctor::{CheckResult, CheckStatus, command_version_line};
use crate::platform::{android, detector, harmony, ios, macos, windows};
use anyhow::Result;
use colored::Colorize;
use std::env;

/// Execute environment doctor checks.
///
/// If `platforms` is empty:
/// - Prefer platforms from `lingxia.yaml` when available.
/// - Otherwise, check all supported platforms.
pub fn execute(platforms: Vec<String>, json: bool) -> Result<()> {
    if !json {
        println!("{}", "🔍 LingXia Doctor".bold().cyan());
        if let Ok((id_path, id_src, st_path, st_src)) = crate::state_root::describe_homes() {
            println!("  identity: {} ({})", id_path.display(), id_src);
            println!("  state:    {} ({})", st_path.display(), st_src);
        }
        println!();
    }

    let mut all_checks: Vec<(String, CheckResult)> = Vec::new();

    if !json {
        println!("{}", "[common]".bold().cyan());
    }
    for check in common_checks() {
        if !json {
            print_check(&check);
        }
        all_checks.push(("common".to_string(), check));
    }
    if !json {
        println!();
    }

    let target_platforms = resolve_target_platforms(platforms)?;

    if let Some(root) = crate::commands::project_upgrade::find_project_root() {
        if !json {
            println!("{}", "[source]".bold().cyan());
        }
        for check in source_checks(&root, &target_platforms) {
            if !json {
                print_check(&check);
            }
            all_checks.push(("source".to_string(), check));
        }
        if !json {
            println!();
        }
    }

    for platform in target_platforms {
        if !json {
            println!("{}", format!("[{}]", platform.as_str()).bold().cyan());
        }
        let mut checks = platform_checks(&platform);
        checks.extend(rust_target_check(&platform));
        for check in checks {
            if !json {
                print_check(&check);
            }
            all_checks.push((platform.as_str().to_string(), check));
        }
        if !json {
            println!();
        }
    }

    let failed = all_checks
        .iter()
        .filter(|(_, c)| c.status == CheckStatus::Fail)
        .count();
    let warned = all_checks
        .iter()
        .filter(|(_, c)| c.status == CheckStatus::Warn)
        .count();
    let passed = all_checks
        .iter()
        .filter(|(_, c)| c.status == CheckStatus::Pass)
        .count();

    if json {
        let checks_json: Vec<serde_json::Value> = all_checks
            .iter()
            .map(|(section, c)| {
                serde_json::json!({
                    "section": section,
                    "name": c.name,
                    "status": match c.status {
                        CheckStatus::Pass => "pass",
                        CheckStatus::Warn => "warn",
                        CheckStatus::Fail => "fail",
                    },
                    "detail": c.detail,
                    "hint": c.hint,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "ok": failed == 0,
                "summary": { "passed": passed, "warned": warned, "failed": failed },
                "checks": checks_json,
            })
        );
        if failed == 0 {
            return Ok(());
        }
        std::process::exit(1);
    }

    println!(
        "{} passed, {} warnings, {} failed",
        passed.to_string().green(),
        warned.to_string().yellow(),
        failed.to_string().red()
    );
    if failed == 0 {
        println!("{}", "✅ Doctor finished with no blocking issues.".green());
        Ok(())
    } else {
        println!(
            "{}",
            "⚠️  Doctor found blocking issues. Fix failed checks first.".yellow()
        );
        std::process::exit(1);
    }
}

/// Which LingXia source the project builds against, and whether each
/// platform's SDK for it is ready or still to fetch or build.
fn source_checks(root: &std::path::Path, platforms: &[PlatformType]) -> Vec<CheckResult> {
    let mut checks = Vec::new();
    match crate::pin::overrides::source(root) {
        Ok(Some(source)) => checks.push(CheckResult::warn(
            "Source",
            format!(
                "local LingXia {} (overrides lingxia.lock)",
                source.display()
            ),
            Some("`lingxia pin --no-local` builds the pinned commit; `package` refuses it."),
        )),
        Err(err) => checks.push(CheckResult::fail("Source", err.to_string(), None::<String>)),
        Ok(None) => {}
    }
    let pinned = match crate::pin::read(root) {
        Ok(Some(lock)) => Some(lock.lingxia),
        Ok(None) => {
            checks.push(CheckResult::pass(
                "Lock",
                format!(
                    "none: this CLI's release line ({})",
                    crate::sdk_cache::sdk_version()
                ),
            ));
            None
        }
        Err(err) => {
            checks.push(CheckResult::fail(
                "Lock",
                err.to_string(),
                Some("Run `lingxia pin`."),
            ));
            None
        }
    };
    if let Some(pinned) = &pinned {
        let kind = if pinned.is_official_release() {
            "release"
        } else {
            "source"
        };
        checks.push(CheckResult::pass(
            "Lock",
            format!(
                "{} at {} ({}, {kind}, line {})",
                pinned.git,
                pinned.short_commit(),
                pinned.reference,
                pinned.workspace_version
            ),
        ));
        if which::which("git").is_err() {
            checks.push(CheckResult::fail(
                "git",
                "not found in PATH".to_string(),
                Some("Pinned sources are fetched with git."),
            ));
        }
    }
    for platform in platforms {
        let sdk = match platform {
            PlatformType::Android => crate::sdk_cache::SdkPlatform::Android,
            PlatformType::Ios | PlatformType::MacOs => crate::sdk_cache::SdkPlatform::Apple,
            PlatformType::Harmony => crate::sdk_cache::SdkPlatform::Harmony,
            PlatformType::Windows => continue,
        };
        let name = format!("{} SDK", platform.as_str());
        let detail = crate::sdk_cache::project_sdk_status(root, sdk);
        checks.push(CheckResult::pass(&name, detail));
    }
    checks
}

fn common_checks() -> Vec<CheckResult> {
    vec![check_rust(), check_cargo()]
}

fn check_rust() -> CheckResult {
    match command_version_line("rustc", &["--version"], false) {
        Some(version) => CheckResult::pass("Rust", version),
        None => CheckResult::fail(
            "Rust",
            "rustc not found in PATH".to_string(),
            Some("Install Rust from https://rustup.rs/"),
        ),
    }
}

fn check_cargo() -> CheckResult {
    match cargo_version_line() {
        Some(version) => CheckResult::pass("Cargo", version),
        None => CheckResult::fail(
            "Cargo",
            "cargo not found in PATH".to_string(),
            Some("Install Rust toolchain from https://rustup.rs/"),
        ),
    }
}

fn resolve_target_platforms(requested: Vec<String>) -> Result<Vec<PlatformType>> {
    if !requested.is_empty() {
        return parse_requested_platforms(requested);
    }

    if let Some(platforms) = platforms_from_project_config()? {
        return Ok(platforms);
    }

    Ok(vec![
        PlatformType::Android,
        PlatformType::Ios,
        PlatformType::MacOs,
        PlatformType::Harmony,
        PlatformType::Windows,
    ])
}

fn parse_requested_platforms(requested: Vec<String>) -> Result<Vec<PlatformType>> {
    let mut parsed = Vec::new();
    for item in requested {
        if item.eq_ignore_ascii_case("all") {
            for platform in [
                PlatformType::Android,
                PlatformType::Ios,
                PlatformType::MacOs,
                PlatformType::Harmony,
                PlatformType::Windows,
            ] {
                if !parsed.contains(&platform) {
                    parsed.push(platform);
                }
            }
            continue;
        }

        let platform: PlatformType = item.parse()?;
        if !parsed.contains(&platform) {
            parsed.push(platform);
        }
    }
    Ok(parsed)
}

fn platforms_from_project_config() -> Result<Option<Vec<PlatformType>>> {
    let current_dir = env::current_dir()?;
    let config_root = if has_host_config(&current_dir) {
        Some(current_dir.clone())
    } else if let Some(ctx) =
        crate::platform::spm::find_apple_swift_package_context(&current_dir, HOST_CONFIG_FILE)?
    {
        Some(ctx.host_project_root)
    } else {
        detector::find_host_project_root(&current_dir, HOST_CONFIG_FILE)
    };

    let Some(config_root) = config_root else {
        return Ok(None);
    };

    let config = match LingXiaConfig::load(&config_root) {
        Ok(cfg) => cfg,
        Err(_) => return Ok(None),
    };

    let Some(app) = config.app else {
        return Ok(None);
    };

    let mut platforms = Vec::new();
    for platform_name in app.platforms {
        let Ok(platform) = platform_name.parse::<PlatformType>() else {
            continue;
        };
        if !platforms.contains(&platform) {
            platforms.push(platform);
        }
    }

    if platforms.is_empty() {
        return Ok(None);
    }

    Ok(Some(platforms))
}

fn platform_checks(platform: &PlatformType) -> Vec<CheckResult> {
    match platform {
        PlatformType::Android => android::doctor_checks(),
        PlatformType::Ios => ios::doctor_checks(),
        PlatformType::MacOs => macos::doctor_checks(),
        PlatformType::Harmony => harmony::doctor_checks(),
        PlatformType::Windows => windows::doctor_checks(),
    }
}

/// Whether the toolchain this project builds with has the platform's cross target; the
/// desktop platforms build for the host itself.
fn rust_target_check(platform: &PlatformType) -> Option<CheckResult> {
    let target = match platform {
        PlatformType::Android => "aarch64-linux-android",
        PlatformType::Ios => crate::platform::apple::IOS_TARGET,
        PlatformType::Harmony => crate::platform::harmony::OHOS_TARGET,
        PlatformType::MacOs | PlatformType::Windows => return None,
    };
    let dir = crate::commands::project_upgrade::find_project_root()
        .or_else(|| env::current_dir().ok())?;
    Some(
        match crate::commands::rust::missing_rust_target(&dir, target) {
            Some(toolchain) => CheckResult::fail(
                "Rust target",
                format!("{target} is not installed for toolchain {toolchain}"),
                Some(format!("Run `rustup target add {target}`.")),
            ),
            None => CheckResult::pass("Rust target", target.to_string()),
        },
    )
}

fn print_check(check: &CheckResult) {
    let (symbol, colorized_name) = match check.status {
        CheckStatus::Pass => ("✓".green(), check.name.green()),
        CheckStatus::Warn => ("⚠".yellow(), check.name.yellow()),
        CheckStatus::Fail => ("✗".red(), check.name.red()),
    };
    println!("  {} {}: {}", symbol, colorized_name, check.detail);

    if let Some(hint) = &check.hint {
        let mut lines = hint.lines();
        if let Some(first) = lines.next() {
            println!("    {} {}", "Hint:".dimmed(), first.dimmed());
        }
        for line in lines {
            println!("          {}", line.dimmed());
        }
    }
}
