use super::DEFAULT_LXAPP_DIR_NAME;
use super::lxapp_scaffold;
use super::types::{
    AppServiceMode, ControlMode, DEFAULT_PACKAGE_PREFIX, MainSurface, Platform, ProjectConfig,
    ProjectType,
};
use super::validation::{validate_lxapp_id, validate_package_id, validate_product_name};
use anyhow::{Result, anyhow};
use dialoguer::{Input, MultiSelect, Select, theme::ColorfulTheme};

pub(super) fn gather_product_name(project_name: &str, yes: bool) -> Result<String> {
    if yes {
        return Ok(project_name.to_string());
    }

    let input: String = Input::with_theme(&ColorfulTheme::default())
        .with_prompt("Product name")
        .with_initial_text(project_name.to_string())
        .validate_with(|input: &String| -> Result<(), String> {
            validate_product_name(input).map_err(|e| e.to_string())
        })
        .interact_text()?;
    Ok(input.trim().to_string())
}

/// Editable appId for a standalone lxapp. Defaults to the namespaced
/// `lingxia.lxapp.<name>` and accepts dotted ids. In --yes mode the default is
/// used unprompted.
pub(super) fn gather_lxapp_id(default: &str, yes: bool) -> Result<String> {
    if yes {
        validate_lxapp_id(default)?;
        return Ok(default.to_string());
    }

    let id: String = Input::with_theme(&ColorfulTheme::default())
        .with_prompt("LxApp ID")
        .with_initial_text(default.to_string())
        .validate_with(|input: &String| -> Result<(), String> {
            validate_lxapp_id(input.trim()).map_err(|e| e.to_string())
        })
        .interact_text()?;
    Ok(id.trim().to_string())
}

pub(super) fn gather_project_type(project_type: Option<String>) -> Result<ProjectType> {
    Ok(match project_type.and_then(|t| ProjectType::from_str(&t)) {
        Some(t) => t,
        None => {
            let types = vec![
                "Native Host App",
                "LingXia Lightweight App (LxApp)",
                "LingXia Plugin (LxPlugin)",
            ];
            let selection = Select::with_theme(&ColorfulTheme::default())
                .with_prompt("Project type")
                .items(&types)
                .default(0)
                .interact()?;

            match selection {
                0 => ProjectType::NativeApp,
                1 => ProjectType::LxApp,
                2 => ProjectType::LxPlugin,
                _ => unreachable!(),
            }
        }
    })
}

pub(super) fn gather_native_project_info(
    name: String,
    product_name: String,
    project_type: ProjectType,
    platforms: Vec<String>,
    package_id: Option<String>,
    yes: bool,
) -> Result<ProjectConfig> {
    let platforms = if !platforms.is_empty() {
        normalize_platforms(platforms)?
    } else if yes {
        vec![
            Platform::Android,
            Platform::Ios,
            Platform::Macos,
            Platform::Harmony,
            Platform::Windows,
        ]
    } else {
        println!("Use ↑/↓ to move, Space to select, Enter to confirm.");

        let items = vec![
            "Android",
            "iOS",
            "macOS",
            "Harmony",
            "Windows",
            "All (Android + iOS + macOS + Harmony + Windows)",
        ];
        let defaults = vec![false, false, false, false, false, false];
        let selections = MultiSelect::with_theme(&ColorfulTheme::default())
            .with_prompt("Target platforms")
            .items(&items)
            .defaults(&defaults)
            .interact()?;

        if selections.is_empty() {
            return Err(anyhow!(
                "At least one platform must be selected (press Space to toggle)"
            ));
        }

        let has_all = selections.contains(&5);
        let has_specific = selections.iter().any(|idx| *idx != 5);

        if has_all && !has_specific {
            vec![
                Platform::Android,
                Platform::Ios,
                Platform::Macos,
                Platform::Harmony,
                Platform::Windows,
            ]
        } else {
            let mut selected = Vec::new();
            for idx in selections {
                if idx == 5 {
                    continue;
                }
                let platform = match idx {
                    0 => Platform::Android,
                    1 => Platform::Ios,
                    2 => Platform::Macos,
                    3 => Platform::Harmony,
                    4 => Platform::Windows,
                    _ => unreachable!(),
                };
                if !selected.contains(&platform) {
                    selected.push(platform);
                }
            }
            selected
        }
    };

    let default_package_id = format!(
        "{}.{}",
        DEFAULT_PACKAGE_PREFIX,
        crate::commands::new::validation::package_segment_from_project_name(&name)
    );
    let package_id = match package_id {
        Some(p) => {
            validate_package_id(&p)?;
            p
        }
        None if yes => default_package_id,
        None => {
            let input: String = Input::with_theme(&ColorfulTheme::default())
                .with_prompt("Package ID")
                .with_initial_text(default_package_id.clone())
                .validate_with(|input: &String| -> Result<(), String> {
                    validate_package_id(input).map_err(|e| e.to_string())
                })
                .interact_text()?;
            input
        }
    };

    let target_dir = std::env::current_dir()?.join(&name);

    Ok(ProjectConfig {
        name,
        product_name,
        project_type,
        platforms,
        app_link_hosts: Vec::new(),
        languages: Vec::new(),
        package_id,
        target_dir,
    })
}

pub(super) fn gather_lxapp_dir_name(yes: bool) -> Result<String> {
    let default_name = DEFAULT_LXAPP_DIR_NAME.to_string();
    if yes {
        return Ok(default_name);
    }

    let name: String = Input::with_theme(&ColorfulTheme::default())
        .with_prompt("LxApp (lightweight application) name")
        .with_initial_text(default_name)
        .validate_with(|input: &String| -> Result<(), String> {
            let trimmed = input.trim();
            if trimmed.is_empty() {
                return Err("LxApp directory name cannot be empty".to_string());
            }
            if trimmed.contains('/') || trimmed.contains('\\') {
                return Err("LxApp directory name cannot contain path separators".to_string());
            }
            if lxapp_scaffold::slugify(trimmed) != trimmed {
                return Err(
                    "Use lowercase letters, numbers, and dashes only (e.g. 'home-lxapp')"
                        .to_string(),
                );
            }
            Ok(())
        })
        .interact_text()?;

    Ok(name.trim().to_string())
}

pub(super) fn gather_lxapp_framework(value: Option<String>, yes: bool) -> Result<String> {
    const FRAMEWORKS: [(&str, &str); 3] = [
        ("gpu", "GPU View (recommended)"),
        ("react", "React in a WebView"),
        ("html", "HTML in a WebView"),
    ];
    if let Some(value) = value {
        return Ok(value);
    }
    if yes {
        return Ok(FRAMEWORKS[0].0.to_string());
    }

    let choices: Vec<&str> = FRAMEWORKS.iter().map(|(_, label)| *label).collect();
    let selection = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("Choose the page framework")
        .items(&choices)
        .default(0)
        .interact()?;
    Ok(FRAMEWORKS[selection].0.to_string())
}

pub(super) fn gather_native_app_service_mode(yes: bool) -> Result<AppServiceMode> {
    if yes {
        return Ok(AppServiceMode::Enabled);
    }

    let enabled = dialoguer::Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt("Enable AppService for the native host?")
        .default(true)
        .interact()?;
    Ok(if enabled {
        AppServiceMode::Enabled
    } else {
        AppServiceMode::Disabled
    })
}

pub(super) fn gather_main_surface(value: Option<String>, yes: bool) -> Result<MainSurface> {
    if let Some(value) = value {
        return MainSurface::from_str(&value).ok_or_else(|| {
            anyhow!("Unknown main surface '{value}'; expected lxapp, terminal, or browser")
        });
    }
    if yes {
        return Ok(MainSurface::LxApp);
    }

    let choices = ["LxApp", "Terminal", "Browser"];
    let selection = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("Main experience")
        .items(choices)
        .default(0)
        .interact()?;
    Ok(match selection {
        0 => MainSurface::LxApp,
        1 => MainSurface::Terminal,
        2 => MainSurface::Browser,
        _ => unreachable!(),
    })
}

pub(super) fn gather_control_mode(
    value: Option<String>,
    main: MainSurface,
    yes: bool,
) -> Result<ControlMode> {
    if let Some(value) = value {
        let control = ControlMode::from_str(&value)
            .ok_or_else(|| anyhow!("Unknown control mode '{value}'; expected lxapp or native"))?;
        if main == MainSurface::LxApp && control == ControlMode::Native {
            return Err(anyhow!(
                "--control native cannot be used with --main lxapp; the main lxapp is also the host's control lxapp"
            ));
        }
        return Ok(control);
    }

    if main == MainSurface::LxApp {
        return Ok(ControlMode::LxApp);
    }
    if yes {
        return Ok(ControlMode::Native);
    }

    let choices = ["Native Rust (no bundled lxapp)", "Embedded control lxapp"];
    let selection = Select::with_theme(&ColorfulTheme::default())
        .with_prompt("Host control")
        .items(choices)
        .default(0)
        .interact()?;
    Ok(if selection == 0 {
        ControlMode::Native
    } else {
        ControlMode::LxApp
    })
}

pub(super) fn validate_native_main_platforms(
    main: MainSurface,
    platforms: &[Platform],
) -> Result<()> {
    if !main.is_native() {
        return Ok(());
    }
    let unsupported = platforms
        .iter()
        .filter(|platform| !matches!(platform, Platform::Macos | Platform::Windows))
        .map(|platform| platform.as_str())
        .collect::<Vec<_>>();
    if unsupported.is_empty() {
        Ok(())
    } else {
        Err(anyhow!(
            "Native {} main is currently supported only on macOS and Windows; remove: {}",
            main.as_str(),
            unsupported.join(", ")
        ))
    }
}

fn normalize_platforms(input: Vec<String>) -> Result<Vec<Platform>> {
    if input.iter().any(|p| p.eq_ignore_ascii_case("all")) {
        return Ok(vec![
            Platform::Android,
            Platform::Ios,
            Platform::Macos,
            Platform::Harmony,
            Platform::Windows,
        ]);
    }

    let mut platforms = Vec::new();
    for raw in input {
        let Some(platform) = Platform::from_str(&raw) else {
            return Err(anyhow!(
                "unknown platform '{raw}'; expected android, ios, macos, harmony, windows or all"
            ));
        };
        if !platforms.contains(&platform) {
            platforms.push(platform);
        }
    }
    Ok(platforms)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_non_interactive_lxapp_gets_a_gpu_view() {
        assert_eq!(super::gather_lxapp_framework(None, true).unwrap(), "gpu");
    }

    #[test]
    fn a_framework_flag_wins_over_the_default() {
        let framework = super::gather_lxapp_framework(Some("html".into()), true).unwrap();
        assert_eq!(framework, "html");
    }
}
