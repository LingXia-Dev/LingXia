use super::RUST_LIB_DIR_NAME;
use super::android;
use super::harmony;
use super::ios;
use super::locate_templates_dir;
use super::macos;
use super::template::process_template_dir;
use super::types::{MainSurface, Platform, ProjectConfig};
use super::windows;
use crate::versions::LingXiaVersions;
use anyhow::{Result, anyhow};
use colored::Colorize;
use std::collections::HashMap;
use std::fs;
#[cfg(test)]
use std::path::Path;

pub(super) fn create_project(config: &ProjectConfig, versions: &LingXiaVersions) -> Result<()> {
    super::target::ensure_available(&config.target_dir)?;

    println!();
    println!("{}", "Creating project structure...".bold());

    fs::create_dir_all(&config.target_dir)?;
    create_root_gitignore(config)?;

    let mut created_any = false;
    for platform in &config.platforms {
        match platform {
            Platform::Android => {
                android::create_android_project(config, versions)?;
                created_any = true;
            }
            Platform::Ios => {
                ios::create_ios_project(config)?;
                created_any = true;
            }
            Platform::Macos => {
                macos::create_macos_project(config)?;
                created_any = true;
            }
            Platform::Harmony => {
                harmony::create_harmony_project(config)?;
                created_any = true;
            }
            Platform::Windows => {
                windows::create_windows_project(config)?;
                created_any = true;
            }
        }
    }

    if !created_any {
        return Err(anyhow!("No platforms selected"));
    }

    Ok(())
}

fn create_root_gitignore(config: &ProjectConfig) -> Result<()> {
    let mut lines: Vec<&str> = vec![
        "# LingXia generated",
        ".lingxia/",
        "target/",
        "",
        "# Tests: run output, and secret args for `lxdev test --secrets-file .env.test`",
        "test-results/",
        ".env.test",
        "*.lxstate",
    ];

    if config.platforms.contains(&Platform::Android) {
        lines.extend([
            "",
            "# Android generated",
            "android/.gradle/",
            "android/build/",
            "android/app/build/",
            "android/app/src/main/assets/",
            "android/app/src/main/jniLibs/",
        ]);
    }

    // `lingxia build` stages host config, the bridge runtime, packaged assets,
    // and one directory per bundled lxapp into the Swift package's resources.
    // Ignoring the whole staging area and re-including the asset catalog beats
    // listing entries: the lxapp directories are named by appId, so a fixed list
    // goes stale on a rename, and `**` covers both target layouts.
    // `App.entitlements` and the `.lproj` strings are seeded rather than staged
    // — the CLI merges into them and keeps hand edits, so they stay tracked.
    if config.platforms.contains(&Platform::Ios) {
        lines.extend([
            "",
            "# iOS generated",
            "ios/Sources/**/Resources/*",
            "!ios/Sources/**/Resources/Assets.xcassets/",
        ]);
    }

    if config.platforms.contains(&Platform::Macos) {
        lines.extend([
            "",
            "# macOS generated",
            "macos/Sources/**/Resources/*",
            "!macos/Sources/**/Resources/Assets.xcassets/",
        ]);
    }

    if config.platforms.contains(&Platform::Harmony) {
        lines.extend([
            "",
            "# Harmony generated",
            "harmony/.hvigor/",
            "harmony/build/",
            "harmony/entry/build/",
            "harmony/entry/.preview/",
            "harmony/entry/src/main/resources/rawfile/",
        ]);
    }

    if config.platforms.contains(&Platform::Windows) {
        lines.extend([
            "",
            "# Windows generated",
            "windows/Cargo.lock",
            "windows/target/",
        ]);
    }

    let mut content = lines.join("\n");
    content.push('\n');
    super::target::write_gitignore(&config.target_dir, &content)
}

pub(super) fn create_rust_library(config: &ProjectConfig, main: MainSurface) -> Result<()> {
    let project_root = &config.target_dir;
    // Directory and Cargo package name are both `native`: named by layer, not
    // the project, and symmetric with the lxapp side (folder == appId). A
    // host project owns a workspace, so a bare name does not collide with
    // the framework workspace. The built artifact is always `liblingxia`
    // (see native/Cargo.toml `[lib] name`), independent of the package name.
    let lib_dir_name = RUST_LIB_DIR_NAME;
    let package_name = lib_dir_name.to_string();
    let lib_dir = project_root.join(lib_dir_name);

    // Create library directory
    fs::create_dir_all(&lib_dir)?;

    // Locate templates directory
    let templates_base = locate_templates_dir()?;
    let template_dir = templates_base.join("native");

    if !template_dir.exists() {
        return Err(anyhow!(
            "Rust library template not found at: {}",
            template_dir.display()
        ));
    }

    // Build variable substitution map
    let mut vars = HashMap::new();
    vars.insert("PROJECT_NAME".to_string(), package_name.clone());
    vars.insert("PACKAGE_ID".to_string(), config.package_id.clone());

    vars.insert(
        "LINGXIA_VERSION".to_string(),
        crate::versions::cargo_compat_req(),
    );
    vars.insert(
        "HARMONY_DEPS_BLOCK".to_string(),
        if config.platforms.contains(&Platform::Harmony) {
            "[target.'cfg(target_env = \"ohos\")'.dependencies]\nnapi-ohos = \"1.2\"\nnapi-derive-ohos = \"1.2\"".to_string()
        } else {
            String::new()
        },
    );

    // Process all template files into the native/ directory
    process_template_dir(&template_dir, &lib_dir, &vars)?;
    if main == MainSurface::Terminal {
        let path = lib_dir.join("src/lib.rs");
        let source = with_terminal_links(&fs::read_to_string(&path)?)?;
        fs::write(&path, source)?;
    }

    create_cargo_workspace(config)?;

    println!("  Created Rust library: {lib_dir_name}/ (package {package_name})");

    Ok(())
}

/// Nothing in a terminal can be clicked until the host registers it, so a terminal product starts
/// with web links.
fn with_terminal_links(source: &str) -> Result<String> {
    const EMPTY: &str = "impl lingxia::HostAddon for AppHostAddon {}\n";
    const LINKS: &str = r#"impl lingxia::HostAddon for AppHostAddon {
    /// What Cmd+Click (Ctrl+Click on Windows) opens in the terminal. Only what is registered
    /// here is a link; add `links.file_type(["md"], ..)` or `links.directory(..)` the same way.
    fn install_terminal_links(
        &self,
        links: &mut lingxia::terminal::Links,
    ) -> Result<(), String> {
        links.scheme(["https", "http"], |link| {
            lingxia::spawn(async move {
                if let Err(error) = lingxia::app::open_url(&link.url).await {
                    lingxia::log::warn!("could not open {}: {error}", link.url);
                }
            });
        })
    }
}
"#;
    if !source.contains(EMPTY) {
        return Err(anyhow!(
            "the native template has no empty HostAddon to fill"
        ));
    }
    Ok(source.replace(EMPTY, LINKS))
}

fn create_cargo_workspace(config: &ProjectConfig) -> Result<()> {
    let windows = config.platforms.contains(&Platform::Windows);
    let members = if windows {
        r#"["native", "windows"]"#
    } else {
        r#"["native"]"#
    };
    let windows_dependencies = if windows {
        r#"lingxia-windows-sdk = { version = "{{LINGXIA_VERSION}}", default-features = false }
lingxia-windows-build = { version = "{{LINGXIA_VERSION}}" }
host = { package = "native", path = "native", default-features = false }
# 1.13.0 does not compile (Lokathor/tinyvec#225).
tinyvec = "=1.12.0"
"#
    } else {
        ""
    };
    let manifest = include_str!("../../../templates/Cargo.toml.template")
        .replace("{{WORKSPACE_MEMBERS}}", members)
        .replace("{{WINDOWS_DEPENDENCIES}}", windows_dependencies)
        .replace("{{LINGXIA_VERSION}}", &crate::versions::cargo_compat_req());
    fs::write(config.target_dir.join("Cargo.toml"), manifest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::new::ProjectType;
    use tempfile::TempDir;

    #[test]
    fn host_workspace_shares_windows_resolution_and_profiles() {
        for windows in [false, true] {
            let tmp = TempDir::new().unwrap();
            let root = tmp.path().join("app");
            fs::create_dir_all(root.join("native/src")).unwrap();
            let config = ProjectConfig {
                name: "demo".into(),
                product_name: "Demo".into(),
                project_type: ProjectType::NativeApp,
                platforms: if windows {
                    vec![Platform::Windows]
                } else {
                    vec![Platform::Macos]
                },
                package_id: "com.example.demo".into(),
                app_link_hosts: Vec::new(),
                languages: Vec::new(),
                target_dir: root.clone(),
            };
            create_cargo_workspace(&config).unwrap();
            // Minimal offline dependencies let Cargo itself check inheritance
            // and workspace membership without requiring registry access.
            fs::write(
                root.join("native/Cargo.toml"),
                r#"[package]
name = "native"
version = "0.1.0"
edition = "2024"
[features]
cloud = []
"#,
            )
            .unwrap();
            fs::write(root.join("native/src/lib.rs"), "").unwrap();
            let mut manifest: toml::Value =
                toml::from_str(&fs::read_to_string(root.join("Cargo.toml")).unwrap()).unwrap();
            assert_eq!(manifest["profile"]["release"]["lto"].as_bool(), Some(true));
            assert_eq!(
                manifest["profile"]["dev"]["debug"].as_str(),
                Some("line-tables-only")
            );
            if windows {
                fs::create_dir_all(root.join("windows/src")).unwrap();
                fs::write(root.join("windows/src/main.rs"), "fn main() {}").unwrap();
                let windows_manifest =
                    include_str!("../../../templates/windows/Cargo.toml.template")
                        .replace("{{WINDOWS_CRATE_NAME}}", "demo-windows")
                        .replace("{{WINDOWS_EXECUTABLE_NAME}}", "demo");
                fs::write(root.join("windows/Cargo.toml"), windows_manifest).unwrap();
                for name in [
                    "lingxia",
                    "lingxia-control-runtime",
                    "lingxia-device-io",
                    "lingxia-windows-sdk",
                    "lingxia-windows-build",
                    "tinyvec",
                ] {
                    let stub = tmp.path().join(name);
                    fs::create_dir_all(stub.join("src")).unwrap();
                    let version = if name == "tinyvec" {
                        "1.12.0".into()
                    } else {
                        crate::versions::current_versions().lingxia_crate
                    };
                    fs::write(stub.join("Cargo.toml"), format!(
                        "[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2024\"\n[features]\nstandard = []\nwebview = []\nbrowser-shell = []\nterminal-runtime = []\nwebview-input = []\nandroid-gpu = []\nios-gpu = []\nharmony-gpu = []\nmacos-gpu = []\nwindows-gpu = []\n")).unwrap();
                    fs::write(stub.join("src/lib.rs"), "").unwrap();
                    let mut dep = toml::Table::new();
                    dep.insert(
                        "path".into(),
                        toml::Value::String(stub.to_str().unwrap().into()),
                    );
                    dep.insert("default-features".into(), toml::Value::Boolean(false));
                    manifest["workspace"]["dependencies"][name] = toml::Value::Table(dep);
                }
                fs::write(root.join("Cargo.toml"), toml::to_string(&manifest).unwrap()).unwrap();
            }
            let output = std::process::Command::new("cargo")
                .args([
                    "metadata",
                    "--offline",
                    "--no-deps",
                    "--format-version",
                    "1",
                ])
                .current_dir(&root)
                .env_remove("CARGO_TARGET_DIR")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(
                metadata["workspace_members"].as_array().unwrap().len(),
                if windows { 2 } else { 1 }
            );
            assert_eq!(
                Path::new(metadata["workspace_root"].as_str().unwrap())
                    .canonicalize()
                    .unwrap(),
                root.canonicalize().unwrap()
            );
            assert_eq!(
                Path::new(metadata["target_directory"].as_str().unwrap()),
                Path::new(metadata["workspace_root"].as_str().unwrap()).join("target")
            );
            if windows {
                let package = metadata["packages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|package| package["name"] == "demo-windows")
                    .unwrap();
                let sdk = package["dependencies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|dep| dep["name"] == "lingxia-windows-sdk")
                    .unwrap();
                assert_eq!(sdk["uses_default_features"], false);
                assert!(
                    sdk["path"]
                        .as_str()
                        .unwrap()
                        .ends_with("lingxia-windows-sdk")
                );
            }
        }
    }

    /// The root ignore file and the per-platform template have to cover the same
    /// staged paths — Apple output once slipped through at both levels because
    /// only Android/Harmony/Windows had rules.
    #[test]
    fn apple_root_ignores_mirror_the_platform_templates() {
        let dir = TempDir::new().unwrap();
        let config = ProjectConfig {
            name: "demo".to_string(),
            product_name: "Demo".to_string(),
            project_type: ProjectType::NativeApp,
            platforms: vec![Platform::Ios, Platform::Macos],
            package_id: "com.example.demo".to_string(),
            app_link_hosts: Vec::new(),
            languages: Vec::new(),
            target_dir: dir.path().to_path_buf(),
        };
        create_root_gitignore(&config).unwrap();
        let root = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        for secret in [".env.test", "*.lxstate"] {
            assert!(
                root.lines().any(|line| line == secret),
                "{secret} is ignored"
            );
        }

        for (platform_dir, template) in [
            ("ios", include_str!("../../../templates/ios/gitignore")),
            ("macos", include_str!("../../../templates/macos/gitignore")),
        ] {
            for rule in template
                .lines()
                .filter(|line| line.trim_start_matches('!').starts_with("Sources/"))
            {
                let expected = match rule.strip_prefix('!') {
                    Some(rest) => format!("!{platform_dir}/{rest}"),
                    None => format!("{platform_dir}/{rule}"),
                };
                assert!(
                    root.lines().any(|line| line == expected),
                    "root .gitignore is missing `{expected}`"
                );
            }
        }

        // The CLI merges into these and keeps hand edits, so they stay tracked.
        assert!(!root.contains("App.entitlements"));
        assert!(!root.contains(".lproj"));
    }

    /// macOS honours app links too; without the placeholder the scaffolded
    /// entitlements silently omit the associated domains iOS gets.
    #[test]
    fn both_apple_entitlements_templates_carry_the_associated_domains_placeholder() {
        for template in [
            include_str!("../../../templates/ios/App.entitlements"),
            include_str!("../../../templates/macos/App.entitlements"),
        ] {
            assert!(template.contains("{{APPLE_ASSOCIATED_DOMAINS_ENTITLEMENT}}"));
        }
    }

    /// LingXia's features belong to the CLI: the host declares only its own, and no
    /// framework `#[cfg]` that would be always false.
    #[test]
    fn host_template_declares_no_framework_features() {
        let manifest = include_str!("../../../templates/native/Cargo.toml.template");
        let source = include_str!("../../../templates/native/src/lib.rs");
        let table: toml::Table =
            toml::from_str(&manifest.replace("{{HARMONY_DEPS_BLOCK}}", "")).unwrap();
        let features: Vec<&String> = table["features"].as_table().unwrap().keys().collect();
        assert_eq!(features, ["cloud"]);
        let deps = table["dependencies"].as_table().unwrap();
        for krate in ["lingxia", "lingxia-control-runtime"] {
            assert!(
                deps[krate].get("optional").is_none(),
                "{krate} is always a dependency"
            );
        }
        assert!(!source.contains("cfg(feature"));
    }

    #[test]
    fn a_terminal_main_starts_with_web_links() {
        let source = include_str!("../../../templates/native/src/lib.rs");
        let with_links = with_terminal_links(source).unwrap();
        assert!(with_links.contains("links.scheme([\"https\", \"http\"]"));
        assert!(!source.contains("install_terminal_links"));
    }

    #[test]
    fn native_template_registers_everything_through_host_macro() {
        let source = include_str!("../../../templates/native/src/lib.rs");
        assert!(source.contains("lingxia::host!(AppHostAddon);"));
        assert!(!source.contains("register_host_entry") && !source.contains("include!"));
        let build = include_str!("../../../templates/native/build.rs");
        assert!(build.contains("lingxia_native_codegen::build();"));
    }

    /// The scaffold is a worked example: a route, and a home page that calls it.
    #[test]
    fn host_template_calls_its_own_route() {
        let source = include_str!("../../../templates/native/src/lib.rs");
        let manifest = include_str!("../../../templates/native/Cargo.toml.template");
        assert!(source.contains("lingxia::route_defaults!(prefix = \"hello\");"));
        assert!(source.contains("#[lingxia::native]\nfn greet("));
        // Its test calls the route the way the page does.
        assert!(source.contains("lingxia::test_host!()") && source.contains("\"hello.greet\""));
        assert!(manifest.contains("lingxia = { workspace = true, features = [\"testing\"] }"));
        assert!(manifest.contains("serde = { version = \"1\", features = [\"derive\"] }"));
        // `host!` starts the dev session; the addon carries only product services.
        assert!(!source.contains("start_dev_session_bridge_from_env"));
        for page in [
            include_str!("../../../templates/lxapp-create/hosted/pages/home/index.ts"),
            include_str!("../../../templates/lxapp-create/hosted/gpu/pages/home/index.ts"),
        ] {
            assert!(page.contains("native.hello.greet({ name, count })"));
        }
    }
}
