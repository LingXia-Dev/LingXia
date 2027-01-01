use super::icons;
use super::locate_templates_dir;
use super::template::process_template_dir;
use super::types::{AppServiceMode, LxAppInfo, ProjectConfig};
use crate::lxapp::PLUGIN_OUTPUT;
use crate::versions::LingXiaVersions;
use anyhow::{Result, anyhow, bail};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub(super) fn create_lxapp_from_template(
    target_dir: &Path,
    project_name: &str,
    app_id: &str,
    product_name: &str,
    framework: &str,
    app_service: AppServiceMode,
    versions: &LingXiaVersions,
    lingxia_bridge_version: &str,
    template_override: Option<&Path>,
) -> Result<()> {
    if target_dir.exists() {
        return Err(anyhow!(
            "Directory '{}' already exists",
            target_dir.display()
        ));
    }

    let uses_custom_template = template_override.is_some();
    let embedded_template;
    let template_dir = if let Some(template) = template_override {
        template
    } else {
        embedded_template = locate_templates_dir()?.join("lxapp-create");
        &embedded_template
    };
    if !template_dir.exists() {
        return Err(anyhow!(
            "LxApp template not found at: {}",
            template_dir.display()
        ));
    }
    if uses_custom_template {
        let target_parent = target_dir
            .parent()
            .ok_or_else(|| anyhow!("Project directory has no parent: {}", target_dir.display()))?;
        ensure_custom_template_target_parent(template_dir, target_parent)?;
    }

    let vars = build_framework_vars(
        framework,
        project_name,
        app_id,
        product_name,
        versions,
        lingxia_bridge_version,
    )?;

    fs::create_dir_all(target_dir)?;
    let result = (|| {
        process_template_dir(template_dir, target_dir, &vars)?;
        if uses_custom_template {
            return Ok(());
        }

        remove_dir_if_exists(&target_dir.join("native"))?;
        remove_dir_if_exists(&target_dir.join("hosted"))?;
        remove_dir_if_exists(&target_dir.join("html"))?;
        remove_dir_if_exists(&target_dir.join("gpu"))?;
        remove_dir_if_exists(&target_dir.join("plugin"))?;
        if framework.eq_ignore_ascii_case("html") {
            let html_template_dir = template_dir.join("html");
            if !html_template_dir.exists() {
                return Err(anyhow!(
                    "HTML LxApp template overlay not found at: {}",
                    html_template_dir.display()
                ));
            }
            process_template_dir(&html_template_dir, target_dir, &vars)?;
        }
        if framework.eq_ignore_ascii_case("gpu") {
            let gpu_template_dir = template_dir.join("gpu");
            if !gpu_template_dir.exists() {
                return Err(anyhow!(
                    "GPU LxApp template overlay not found at: {}",
                    gpu_template_dir.display()
                ));
            }
            process_template_dir(&gpu_template_dir, target_dir, &vars)?;
            // A GPU View has no CSS; its TypeScript projects are generated into `.lingxia/`.
            for generated in [
                "app.css",
                "global.d.ts",
                "tsconfig.logic.json",
                "tsconfig.view.json",
                "tsconfig.tests.json",
            ] {
                remove_if_exists(&target_dir.join(generated))?;
            }
        }
        if !app_service.enabled() {
            configure_native_logic_shell(target_dir, framework, &vars)?;
        }
        icons::ensure_lxapp_public_icon(target_dir)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(target_dir);
    }
    result
}

pub(super) fn create_lxplugin_from_template(
    target_dir: &Path,
    project_name: &str,
    plugin_id: &str,
    product_name: &str,
    framework: &str,
    languages: &[String],
    versions: &LingXiaVersions,
    lingxia_bridge_version: &str,
) -> Result<()> {
    create_lxapp_from_template(
        target_dir,
        project_name,
        plugin_id,
        product_name,
        framework,
        AppServiceMode::Enabled,
        versions,
        lingxia_bridge_version,
        None,
    )?;

    let convert = (|| -> Result<()> {
        let framework = framework.to_lowercase();
        let lxapp_json_path = target_dir.join("lxapp.json");
        let lxapp_val: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&lxapp_json_path)?)?;
        remove_if_exists(&lxapp_json_path)?;
        remove_if_exists(&target_dir.join("lxapp.ts"))?;

        let vars = build_framework_vars(
            &framework,
            project_name,
            plugin_id,
            product_name,
            versions,
            lingxia_bridge_version,
        )?;
        let plugin_template_dir = locate_templates_dir()?.join("lxapp-create").join("plugin");
        if !plugin_template_dir.exists() {
            return Err(anyhow!(
                "lxplugin template not found at: {}",
                plugin_template_dir.display()
            ));
        }
        process_template_dir(&plugin_template_dir, target_dir, &vars)?;
        for overlay in ["flow", "gpu", "react", "html"] {
            remove_dir_if_exists(&target_dir.join(overlay))?;
        }
        // A GPU or React plugin page is the confirm flow its `openFlow` opens, worded from
        // i18n/, with its tests; an HTML plugin keeps the greeting page and opens it without params.
        let overlays: &[&str] = match framework.as_str() {
            "gpu" | "react" => &["flow", framework.as_str()],
            _ => &["html"],
        };
        for overlay in overlays {
            let dir = plugin_template_dir.join(overlay);
            if dir.exists() {
                process_template_dir(&dir, target_dir, &vars)?;
            }
        }

        // Worded pages need a language; an HTML page words itself until languages are asked for.
        let languages: Vec<String> = if !languages.is_empty() {
            languages.to_vec()
        } else if framework == "html" {
            Vec::new()
        } else {
            vec!["en".to_string()]
        };
        write_plugin_catalogues(target_dir, &languages)?;
        let mut plugin_manifest = serde_json::Map::new();
        plugin_manifest.insert(
            "lxPluginId".to_string(),
            serde_json::Value::String(plugin_id.to_string()),
        );
        plugin_manifest.insert(
            "version".to_string(),
            lxapp_val
                .get("version")
                .cloned()
                .unwrap_or_else(|| serde_json::Value::String("0.1.0".to_string())),
        );
        plugin_manifest.insert(
            "minRuntime".to_string(),
            serde_json::Value::String(crate::versions::min_runtime_floor()),
        );
        if !languages.is_empty() {
            plugin_manifest.insert("languages".to_string(), serde_json::json!(languages));
        }
        fs::write(
            target_dir.join("lxplugin.json"),
            serde_json::to_string_pretty(&serde_json::Value::Object(plugin_manifest))? + "\n",
        )?;
        describe_plugin_package(target_dir, &vars)?;

        let gitignore_path = target_dir.join(".gitignore");
        if let Ok(gitignore) = fs::read_to_string(&gitignore_path)
            && !gitignore
                .lines()
                .any(|l| l.trim().trim_end_matches('/') == PLUGIN_OUTPUT)
        {
            fs::write(&gitignore_path, format!("{gitignore}\n{PLUGIN_OUTPUT}/\n"))?;
        }
        Ok(())
    })();

    if convert.is_err() {
        let _ = fs::remove_dir_all(target_dir);
    }
    convert
}

/// `i18n/<tag>.json` per declared language: the first (the source) holds the plugin template's
/// messages, each other one starts as a copy of them to translate.
fn write_plugin_catalogues(target_dir: &Path, languages: &[String]) -> Result<()> {
    let i18n = target_dir.join("i18n");
    let template = i18n.join("en.json");
    let source: serde_json::Map<String, serde_json::Value> = if template.is_file() {
        serde_json::from_str(&fs::read_to_string(&template)?)?
    } else {
        serde_json::Map::new()
    };
    remove_dir_if_exists(&i18n)?;
    if languages.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(&i18n)?;
    for (index, tag) in languages.iter().enumerate() {
        let catalogue: serde_json::Map<String, serde_json::Value> = if index == 0 {
            source.clone()
        } else {
            source
                .iter()
                .map(|(key, message)| {
                    (
                        key.clone(),
                        serde_json::json!({ "defaultMessage": message["defaultMessage"] }),
                    )
                })
                .collect()
        };
        fs::write(
            i18n.join(format!("{tag}.json")),
            serde_json::to_string_pretty(&serde_json::Value::Object(catalogue))? + "\n",
        )?;
    }
    Ok(())
}

/// A plugin's package.json says it is one and installs `@lingxia/view`: the playground
/// `lingxia dev` opens is a GPU page, whatever the plugin's own pages are.
fn describe_plugin_package(target_dir: &Path, vars: &HashMap<String, String>) -> Result<()> {
    let path = target_dir.join("package.json");
    let mut package: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    package["description"] = format!(
        "A LingXia plugin with {} pages; `lingxia dev` opens its playground",
        vars["FRAMEWORK_DISPLAY"]
    )
    .into();
    package["keywords"] = serde_json::json!(["lingxia", "lxplugin", vars["FRAMEWORK"]]);
    // What a host takes by `package:`; npm would leave out the ignored build output.
    package["files"] = serde_json::json!(["lxplugin.json", format!("{PLUGIN_OUTPUT}/")]);
    if package["dependencies"].get("@lingxia/view").is_none() {
        package["devDependencies"]["@lingxia/view"] = vars["LINGXIA_VIEW_SPEC"].clone().into();
    }
    fs::write(
        &path,
        format!("{}\n", serde_json::to_string_pretty(&package)?),
    )?;
    Ok(())
}

pub(super) fn ensure_custom_template_target_parent(
    template_dir: &Path,
    target_parent: &Path,
) -> Result<()> {
    let template_dir = template_dir.canonicalize()?;
    let target_parent = target_parent.canonicalize()?;
    if target_parent.starts_with(&template_dir) {
        bail!(
            "Run `lingxia new` outside the custom template directory: {}",
            template_dir.display()
        );
    }
    Ok(())
}

/// Build the template variable map for the given framework.
/// Extracted so it can be tested independently of the filesystem.
pub(super) fn build_framework_vars(
    framework: &str,
    project_name: &str,
    app_id: &str,
    product_name: &str,
    versions: &LingXiaVersions,
    lingxia_bridge_version: &str,
) -> Result<HashMap<String, String>> {
    let fw = framework.to_lowercase();
    let slug = slugify(project_name);
    let mut vars = HashMap::new();

    // Package name stays an npm-safe slug; appId is the caller's chosen id.
    vars.insert("APP_PACKAGE_NAME".to_string(), slug);
    vars.insert("APP_ID".to_string(), app_id.to_string());
    vars.insert("APP_DISPLAY_NAME".to_string(), product_name.to_string());
    // Rong runtime version stays available to templates; the lxapp scaffold no
    // longer pins the `@rongjs/rong` npm type package (types come from the DOM lib).
    vars.insert("RONG_VERSION".to_string(), versions.rong.clone());
    vars.insert(
        "LINGXIA_BRIDGE_VERSION".to_string(),
        lingxia_bridge_version.to_string(),
    );
    // Registry dependencies follow the latest patch on this line.
    vars.insert(
        "LINGXIA_FRAMEWORK_RANGE".to_string(),
        crate::versions::minor_tilde_range(lingxia_bridge_version),
    );
    vars.insert(
        "TYPESCRIPT_RANGE".to_string(),
        crate::lxapp::TYPESCRIPT_RANGE.to_string(),
    );
    vars.insert(
        "MIN_RUNTIME".to_string(),
        crate::versions::min_runtime_floor(),
    );

    let (
        fw_display,
        fw_pkg,
        fw_jsx_mode,
        fw_view_include,
        fw_app_root_selector,
        fw_runtime_deps,
        fw_dev_deps_prefix,
        fw_vite_dev_deps,
    ) = match fw.as_str() {
        "react" => (
            "React",
            "@lingxia/webview",
            "react-jsx",
            r#""pages/**/*.tsx""#,
            "#root",
            ",\n    \"react\": \"^19.0.0\",\n    \"react-dom\": \"^19.0.0\"",
            "\"@types/react\": \"^19.0.0\",\n    \"@types/react-dom\": \"^19.0.0\",\n    ",
            "\"vite\": \"^8.4.5\",\n    ",
        ),
        "html" => (
            "HTML",
            "@lingxia/webview",
            "preserve",
            r#""pages/**/entry.ts""#,
            "body",
            "",
            "",
            "",
        ),
        "gpu" => (
            "GPU",
            "@lingxia/view",
            "preserve",
            r#""pages/**/*.tsx", "shared/**/*.tsx""#,
            "",
            "",
            "",
            "",
        ),
        other => {
            return Err(anyhow!(
                "Unsupported framework: {other}. Use 'react', 'html', or 'gpu'."
            ));
        }
    };

    // A GPU page is built from Liuli's parts.
    let fw_runtime_deps = if fw == "gpu" {
        format!(
            ",\n    \"@liulidesign/core\": \"{}\"",
            crate::versions::liuli_range()
        )
    } else {
        fw_runtime_deps.to_string()
    };
    let view = crate::versions::view_spec();
    let spec = if fw == "gpu" {
        view.clone()
    } else {
        vars["LINGXIA_FRAMEWORK_RANGE"].clone()
    };
    vars.insert("FRAMEWORK_SPEC".into(), spec);
    vars.insert("LINGXIA_VIEW_SPEC".into(), view);
    vars.insert("FRAMEWORK".to_string(), fw);
    vars.insert("FRAMEWORK_DISPLAY".to_string(), fw_display.to_string());
    vars.insert("FRAMEWORK_PKG".to_string(), fw_pkg.to_string());
    vars.insert("JSX_MODE".to_string(), fw_jsx_mode.to_string());
    vars.insert("VIEW_INCLUDE".to_string(), fw_view_include.to_string());
    vars.insert(
        "APP_ROOT_SELECTOR".to_string(),
        fw_app_root_selector.to_string(),
    );
    vars.insert("FRAMEWORK_RUNTIME_DEPS".to_string(), fw_runtime_deps);
    vars.insert(
        "FRAMEWORK_DEV_DEPS_PREFIX".to_string(),
        fw_dev_deps_prefix.to_string(),
    );
    vars.insert(
        "FRAMEWORK_VITE_DEV_DEPS".to_string(),
        fw_vite_dev_deps.to_string(),
    );

    Ok(vars)
}

pub(super) fn create_lxapp_project(
    config: &ProjectConfig,
    lxapp_dir_name: &str,
    framework: &str,
    app_service: AppServiceMode,
    versions: &LingXiaVersions,
    lingxia_bridge_version: &str,
) -> Result<LxAppInfo> {
    let lxapp_dir_name = lxapp_dir_name.trim();
    let lxapp_dir = config.target_dir.join(lxapp_dir_name);
    // Namespaced by host and lxapp, and must match the host's controlAppId /
    // bundle appId -- both read this value. Only the directory name stays
    // simple.
    let app_id = super::types::embedded_lxapp_app_id(&config.name, &slugify(lxapp_dir_name));
    println!("  Creating LxApp project...");
    create_lxapp_from_template(
        &lxapp_dir,
        lxapp_dir_name,
        &app_id,
        &config.product_name,
        framework,
        app_service,
        versions,
        lingxia_bridge_version,
        None,
    )?;
    if app_service.enabled() {
        call_hello_route(&lxapp_dir, framework)?;
    }
    Ok(LxAppInfo {
        app_id,
        dir_name: lxapp_dir_name.to_string(),
        webview: framework != "gpu",
    })
}

/// A host project's home page greets through the native crate's `hello.greet` route.
fn call_hello_route(target_dir: &Path, framework: &str) -> Result<()> {
    let hosted = locate_templates_dir()?.join("lxapp-create").join("hosted");
    let page = if framework.eq_ignore_ascii_case("gpu") {
        hosted.join("gpu/pages/home/index.ts")
    } else {
        hosted.join("pages/home/index.ts")
    };
    fs::copy(page, target_dir.join("pages/home/index.ts"))?;
    Ok(())
}

fn configure_native_logic_shell(
    target_dir: &Path,
    framework: &str,
    vars: &HashMap<String, String>,
) -> Result<()> {
    remove_if_exists(&target_dir.join("lxapp.ts"))?;
    remove_if_exists(&target_dir.join("pages").join("home").join("index.ts"))?;
    // Mocks answer Logic `fetch`; without Logic nothing calls them.
    remove_dir_if_exists(&target_dir.join("mocks"))?;
    // Node Logic unit tests mount JS page Logic; native-logic shells have none.
    remove_dir_if_exists(&target_dir.join("tests").join("logic"))?;
    let pkg_path = target_dir.join("package.json");
    if pkg_path.is_file() {
        let mut pkg: serde_json::Value = serde_json::from_str(&fs::read_to_string(&pkg_path)?)?;
        if let Some(scripts) = pkg.get_mut("scripts").and_then(|s| s.as_object_mut())
            && let Some(device) = scripts.remove("test:device")
        {
            scripts.insert("test".to_string(), device);
        }
        fs::write(
            &pkg_path,
            format!("{}\n", serde_json::to_string_pretty(&pkg)?),
        )?;
    }

    let templates_base = locate_templates_dir()?;
    let native_template_dir = templates_base.join("lxapp-create").join("native");
    process_template_dir(&native_template_dir, target_dir, vars)?;
    remove_dir_if_exists(&target_dir.join("html"))?;
    remove_dir_if_exists(&target_dir.join("gpu"))?;
    for overlay in ["html", "gpu"] {
        if framework.eq_ignore_ascii_case(overlay) {
            process_template_dir(&native_template_dir.join(overlay), target_dir, vars)?;
        }
    }

    Ok(())
}

fn remove_if_exists(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn remove_dir_if_exists(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

pub(super) fn slugify(value: &str) -> String {
    let mut out = String::new();
    let mut last_was_dash = false;

    for ch in value.trim().chars() {
        let ch = ch.to_ascii_lowercase();
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_was_dash = false;
        } else if !last_was_dash {
            out.push('-');
            last_was_dash = true;
        }
    }

    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "lingxia-app".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions::LingXiaVersions;
    use std::fs;
    use tempfile::tempdir;

    /// No scaffolded manifest may declare an `icon`. An lxapp's on-screen icon
    /// comes from the registry; a manifest field would be a second source that
    /// the runtime no longer reads, so it could only mislead.
    #[test]
    fn no_lxapp_template_declares_an_icon() {
        let templates =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/lxapp-create");
        for manifest in [
            "lxapp.json",
            "native/lxapp.json",
            "html/lxapp.json",
            "gpu/lxapp.json",
            "native/gpu/lxapp.json",
        ] {
            let body = fs::read_to_string(templates.join(manifest)).unwrap();
            assert!(
                !body
                    .lines()
                    .any(|line| line.trim().starts_with("\"icon\":")),
                "{manifest} still declares an icon"
            );
        }
    }

    #[test]
    fn built_in_scaffolds_keep_tests_in_their_own_project() {
        for framework in ["gpu", "react", "html"] {
            for mode in [AppServiceMode::Enabled, AppServiceMode::Disabled] {
                let output = tempdir().unwrap();
                let app = output.path().join("myapp");
                create_lxapp_from_template(
                    &app,
                    "myapp",
                    "myapp",
                    "My App",
                    framework,
                    mode,
                    &dummy_versions(),
                    "0.16.0",
                    None,
                )
                .unwrap();
                assert!(!app.join(crate::theme::THEME_PATH).exists());
                assert!(!app.join("tests/home.test.ts").exists());
                let spec = fs::read_to_string(app.join("tests/pages/home.test.ts")).unwrap();
                let expected = match (mode.enabled(), framework) {
                    (false, _) => "home shows the native shell title",
                    (true, "gpu") => "home streams a greeting by name",
                    (true, _) => "home greets by name",
                };
                assert!(spec.contains(expected), "{framework}: {spec}");
                let config: serde_json::Value =
                    serde_json::from_str(&fs::read_to_string(app.join("tsconfig.json")).unwrap())
                        .unwrap();
                // A GPU project's tests project is generated; WebView ones keep their own file.
                let tests_project = if framework == "gpu" {
                    "./.lingxia/tsconfig.tests.json"
                } else {
                    "./tsconfig.tests.json"
                };
                assert!(
                    config["references"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|reference| reference["path"] == tests_project)
                );
                assert_eq!(
                    app.join("tsconfig.tests.json").is_file(),
                    framework != "gpu"
                );
                let package: serde_json::Value =
                    serde_json::from_str(&fs::read_to_string(app.join("package.json")).unwrap())
                        .unwrap();
                assert_eq!(
                    app.join("tests/logic/home.test.ts").is_file(),
                    mode.enabled()
                );
                // The type-check a build runs, not a bare `tsc` that misses the build's refusals.
                assert_eq!(package["scripts"]["typecheck"], "lingxia check");
                // `npm install` writes the generated types, so a fresh clone type-checks.
                assert_eq!(package["scripts"]["prepare"], "lingxia-prepare");
                let test_script = package["scripts"]["test"].as_str().unwrap();
                // Node strips the types of `.test.ts` from 22.6; the View compiler's Rolldown needs 22.12.
                assert_eq!(package["engines"]["node"], ">=22.12");
                let device_script = if mode.enabled() {
                    assert!(test_script.contains("tests/logic/"), "{test_script}");
                    package["scripts"]["test:device"].as_str().unwrap()
                } else {
                    test_script
                };
                // Starts (or reuses) the session the specs need, then runs them.
                assert_eq!(
                    device_script,
                    "lingxia dev --background && lxdev test tests/pages/"
                );
                assert_eq!(package["devDependencies"]["@lingxia/test"], "~0.16.0");
                // Logic apps get the mocks/ starting point: one handler and
                // a config that keeps everything real.
                assert_eq!(app.join("mocks/index.ts").is_file(), mode.enabled());
                if mode.enabled() {
                    let handlers = fs::read_to_string(app.join("mocks/index.ts")).unwrap();
                    assert!(
                        handlers.contains("export default defineMocks({"),
                        "{handlers}"
                    );
                    let config: serde_json::Value = serde_json::from_str(
                        &fs::read_to_string(app.join("mocks/config.json")).unwrap(),
                    )
                    .unwrap();
                    assert_eq!(config["mock"], "none");
                    // What `npm install` brings: the mocks bundle links `defineMocks`. The
                    // generated `.lingxia/` projects the tsconfig references do not exist yet,
                    // as in a session whose first build has not run.
                    let logic = app.join("node_modules/@lingxia/logic");
                    fs::create_dir_all(logic.join("dist")).unwrap();
                    fs::write(
                        logic.join("package.json"),
                        include_str!("../../../../../packages/lingxia-logic/package.json"),
                    )
                    .unwrap();
                    fs::write(
                        logic.join("dist/mocks.js"),
                        "export function defineMocks(m) { return m; }\n",
                    )
                    .unwrap();
                    let bundle = crate::lxapp::build_mocks(&app).unwrap().unwrap();
                    assert_eq!(bundle.keys, ["GET https://api.example.com/greeting"]);
                    // A GPU project's Logic project, mocks/ among its files, is generated.
                    if framework != "gpu" {
                        let logic = fs::read_to_string(app.join("tsconfig.logic.json")).unwrap();
                        assert!(logic.contains("\"mocks/**/*.ts\""), "{logic}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_gpu_scaffold_types_its_view_from_dollar_types() {
        let output = tempdir().unwrap();
        let app = output.path().join("myapp");
        create_lxapp_from_template(
            &app,
            "myapp",
            "myapp",
            "My App",
            "gpu",
            AppServiceMode::Enabled,
            &dummy_versions(),
            "0.16.0",
            None,
        )
        .unwrap();
        let view = fs::read_to_string(app.join("pages/home/index.tsx")).unwrap();
        assert!(
            view.contains("import type { View } from './$types';"),
            "{view}"
        );
        assert!(!app.join("pages/home/contract.ts").exists());
        assert!(!app.join("gpu").exists());
        // One tsconfig, listing the projects `lingxia check` generates.
        assert_eq!(
            fs::read_to_string(app.join("tsconfig.json")).unwrap(),
            crate::lxapp::ROOT_TSCONFIG
        );
        for generated in [
            "tsconfig.logic.json",
            "tsconfig.view.json",
            "tsconfig.tests.json",
        ] {
            assert!(!app.join(generated).exists(), "{generated}");
        }
        assert!(!app.join("lxapp.config.ts").exists());
        assert!(!app.join("app.css").exists());
        let ignore = fs::read_to_string(app.join(".gitignore")).unwrap();
        assert!(ignore.contains(".lingxia/*"), "{ignore}");
    }

    #[test]
    fn only_an_lxapp_without_a_theme_needs_the_hint() {
        let output = tempdir().unwrap();
        let app = output.path();
        assert_eq!(
            super::super::theme_hint(app),
            Some("Run `lingxia theme new` to give this lxapp its own colors.")
        );
        fs::write(app.join(crate::theme::THEME_PATH), "{}").unwrap();
        assert_eq!(super::super::theme_hint(app), None);
    }

    #[test]
    fn a_new_host_and_its_pages_share_the_product_theme() {
        use super::super::types::{MainSurface, Platform, ProjectType};

        let output = tempdir().unwrap();
        let root = output.path();
        let config = ProjectConfig {
            name: "demo".into(),
            product_name: "Demo".into(),
            project_type: ProjectType::NativeApp,
            platforms: vec![Platform::Android],
            package_id: "com.example.demo".into(),
            app_link_hosts: vec![],
            languages: vec![],
            target_dir: root.to_owned(),
        };
        let service = AppServiceMode::Enabled;
        let info =
            create_lxapp_project(&config, "home", "gpu", service, &dummy_versions(), "0.16.0")
                .unwrap();
        super::super::generate_config_file(&config, Some(&info), MainSurface::LxApp, service)
            .unwrap();
        assert_eq!(
            super::super::theme_hint(root),
            Some("Run `lingxia theme new themes/brand.json` to give the app its colors.")
        );
        fs::create_dir(root.join("themes")).unwrap();
        fs::write(root.join("themes/warm.json"), r##"{"accent":"#be2440"}"##).unwrap();
        let app = root.join(&info.dir_name);
        let project = crate::lxapp::Project::discover(&app).unwrap();
        crate::lxapp::generate_page_types(&project).unwrap();
        assert!(!app.join(crate::theme::THEME_PATH).exists());
        assert!(!app.join(crate::theme::SCHEMA_PATH).exists());
        assert!(app.join(crate::theme::tokens::TOKENS_PATH).is_file());
        assert!(crate::theme::project_looks(&app, &project.output_dir).is_null());
        let (_, theme) = crate::commands::dev::runner_theme(&app).unwrap().unwrap();
        assert_eq!(theme.pack.accent.unwrap().seed.hex(), "#be2440");
    }

    #[test]
    fn the_gpu_scaffold_builds_its_page_from_liuli() {
        for service in [AppServiceMode::Enabled, AppServiceMode::Disabled] {
            let output = tempdir().unwrap();
            let app = output.path().join("myapp");
            create_lxapp_from_template(
                &app,
                "myapp",
                "myapp",
                "My App",
                "gpu",
                service,
                &dummy_versions(),
                "0.16.0",
                None,
            )
            .unwrap();
            let package: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(app.join("package.json")).unwrap())
                    .unwrap();
            assert_eq!(
                package["dependencies"]["@liulidesign/core"],
                crate::versions::liuli_range().as_str()
            );
            let manifest: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(app.join("lxapp.json")).unwrap()).unwrap();
            assert_eq!(
                manifest["languages"],
                serde_json::json!(["en"]),
                "{manifest}"
            );
            let messages: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(app.join("i18n/en.json")).unwrap())
                    .unwrap();
            let view = fs::read_to_string(app.join("pages/home/index.tsx")).unwrap();
            assert!(view.contains("from '@liulidesign/core/"), "{view}");
            // Every key the View words its text with is in the source catalogue.
            for key in view.split("{t('").skip(1) {
                let key = key.split('\'').next().unwrap();
                assert!(messages.get(key).is_some(), "i18n/en.json lacks {key}");
            }
        }
    }

    #[test]
    fn a_gpu_scaffold_without_app_service_has_a_view_only_page() {
        let output = tempdir().unwrap();
        let app = output.path().join("myapp");
        create_lxapp_from_template(
            &app,
            "myapp",
            "myapp",
            "My App",
            "gpu",
            AppServiceMode::Disabled,
            &dummy_versions(),
            "0.16.0",
            None,
        )
        .unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(app.join("lxapp.json")).unwrap()).unwrap();
        assert_eq!(manifest["logic"], false);
        assert!(manifest.get("pages").is_none(), "{manifest}");
        assert!(manifest.get("framework").is_none(), "{manifest}");
        let view = fs::read_to_string(app.join("pages/home/index.tsx")).unwrap();
        assert!(!view.contains("react"), "{view}");
        assert!(!app.join("pages/home/index.ts").exists());
        assert!(!app.join("gpu").exists() && !app.join("html").exists());
    }

    fn scaffold_plugin(
        framework: &str,
        languages: &[&str],
    ) -> (tempfile::TempDir, std::path::PathBuf) {
        let output = tempdir().unwrap();
        let plugin = output.path().join("pay");
        let languages: Vec<String> = languages.iter().map(|tag| tag.to_string()).collect();
        create_lxplugin_from_template(
            &plugin,
            "pay",
            "com.example.pay",
            "Pay",
            framework,
            &languages,
            &dummy_versions(),
            "0.16.0",
        )
        .unwrap();
        (output, plugin)
    }

    fn read_json(path: &Path) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    /// A plugin scaffold is a plugin throughout, ready for the playground `lingxia dev` opens.
    #[test]
    fn a_plugin_scaffold_is_worded_and_ready_for_its_playground() {
        for framework in ["gpu", "react", "html"] {
            let (_output, plugin) = scaffold_plugin(framework, &[]);
            let manifest = read_json(&plugin.join("lxplugin.json"));
            assert_eq!(manifest["lxPluginId"], "com.example.pay");
            assert!(!plugin.join("lxapp.json").exists() && !plugin.join("lxapp.ts").exists());

            let package = read_json(&plugin.join("package.json"));
            let description = package["description"].as_str().unwrap();
            assert!(
                description.contains("plugin") && description.contains("playground"),
                "{description}"
            );
            assert_eq!(package["keywords"][1], "lxplugin");
            assert_eq!(
                package["files"],
                serde_json::json!(["lxplugin.json", "dist-plugin/"])
            );
            // The playground's View resolves @lingxia/view from the plugin, whatever its pages are.
            let view = package["dependencies"]["@lingxia/view"]
                .as_str()
                .or(package["devDependencies"]["@lingxia/view"].as_str());
            assert_eq!(
                view,
                Some(crate::versions::view_spec().as_str()),
                "{framework}: {package}"
            );

            let readme = fs::read_to_string(plugin.join("README.md")).unwrap();
            for topic in [
                "lingxia dev",
                "playground.json",
                "mocks/grants.ts",
                "__playground.open",
            ] {
                assert!(readme.contains(topic), "{framework}: README lacks {topic}");
            }
            assert!(readme.contains("com.example.pay"), "{readme}");
            let scenarios = read_json(&plugin.join("playground.json"));
            assert_eq!(scenarios["scenarios"].as_array().unwrap().len(), 1);
            assert_eq!(scenarios["scenarios"][0]["page"], "home");
            assert!(plugin.join("pages/home").is_dir());

            let ignore = fs::read_to_string(plugin.join(".gitignore")).unwrap();
            assert!(
                ignore.contains(".lingxia/*") && ignore.contains("dist-plugin/"),
                "{ignore}"
            );

            if framework == "html" {
                assert!(manifest.get("languages").is_none(), "{manifest}");
                assert!(!plugin.join("i18n").exists());
                continue;
            }
            assert_eq!(
                manifest["languages"],
                serde_json::json!(["en"]),
                "{manifest}"
            );
            let messages = read_json(&plugin.join("i18n/en.json"));
            let keys: Vec<&String> = messages.as_object().unwrap().keys().collect();
            // The plugin's own words; none of the lxapp starter's.
            assert!(
                !keys.is_empty() && keys.iter().all(|key| key.starts_with("flow.")),
                "{keys:?}"
            );
            let page = fs::read_to_string(plugin.join("pages/home/index.tsx")).unwrap();
            for key in page.split("t('").skip(1) {
                let key = key.split('\'').next().unwrap();
                assert!(
                    messages.get(key).is_some(),
                    "{framework}: i18n/en.json lacks {key}"
                );
            }
        }
    }

    #[test]
    fn a_plugin_scaffold_declares_the_languages_asked_for() {
        let (_output, plugin) = scaffold_plugin("gpu", &["en-US", "zh-CN"]);
        let manifest = read_json(&plugin.join("lxplugin.json"));
        assert_eq!(manifest["languages"], serde_json::json!(["en-US", "zh-CN"]));
        assert!(!plugin.join("i18n/en.json").exists());
        let source = read_json(&plugin.join("i18n/en-US.json"));
        let translation = read_json(&plugin.join("i18n/zh-CN.json"));
        let source = source.as_object().unwrap();
        let translation = translation.as_object().unwrap();
        assert_eq!(
            source.keys().collect::<Vec<_>>(),
            translation.keys().collect::<Vec<_>>()
        );
        for (key, message) in source {
            assert!(message["description"].is_string(), "{key}");
            // A translation starts as the source's words, with nothing but the message.
            assert_eq!(
                translation[key],
                serde_json::json!({ "defaultMessage": message["defaultMessage"] })
            );
        }

        let (_output, plugin) = scaffold_plugin("html", &["en-US", "zh-CN"]);
        let manifest = read_json(&plugin.join("lxplugin.json"));
        assert_eq!(manifest["languages"], serde_json::json!(["en-US", "zh-CN"]));
        for tag in ["en-US", "zh-CN"] {
            assert_eq!(
                read_json(&plugin.join(format!("i18n/{tag}.json"))),
                serde_json::json!({})
            );
        }
    }

    #[test]
    fn rejects_target_inside_custom_template() {
        let template = tempdir().unwrap();

        let error =
            ensure_custom_template_target_parent(template.path(), template.path()).unwrap_err();

        assert!(error.to_string().contains("outside the custom template"));
    }

    fn dummy_versions() -> LingXiaVersions {
        LingXiaVersions {
            sdk: "0.1.0".to_string(),
            rong: "0.1.0".to_string(),
            lingxia_crate: "0.1.0".to_string(),
        }
    }

    /// Creates a minimal mock lxapp-create template directory that exercises
    /// all framework-specific placeholders.
    fn make_mock_template_dir() -> tempfile::TempDir {
        let root = tempdir().unwrap();
        let lxapp = root.path().join("lxapp-create");
        let lxapp_html = lxapp.join("html");
        let pages_home = lxapp.join("pages").join("home");
        let html_pages_home = lxapp_html.join("pages").join("home");
        fs::create_dir_all(&pages_home).unwrap();
        fs::create_dir_all(&html_pages_home).unwrap();
        fs::create_dir_all(lxapp.join("shared")).unwrap();

        fs::write(
            lxapp.join("package.json"),
            r#"{"name":"{{APP_PACKAGE_NAME}}","dependencies":{"{{FRAMEWORK_PKG}}":"{{FRAMEWORK_SPEC}}","@lingxia/logic":"{{LINGXIA_FRAMEWORK_RANGE}}"{{FRAMEWORK_RUNTIME_DEPS}}},"devDependencies":{{{FRAMEWORK_DEV_DEPS_PREFIX}}{{FRAMEWORK_VITE_DEV_DEPS}}"typescript":"^5"}}"#,
        ).unwrap();
        fs::write(
            lxapp.join("lxapp.json"),
            r#"{"framework":"{{FRAMEWORK}}","minRuntime":"{{MIN_RUNTIME}}"}"#,
        )
        .unwrap();
        fs::write(
            lxapp.join("tsconfig.json"),
            r#"{"files":[],"references":[{"path":"./tsconfig.logic.json"},{"path":"./tsconfig.view.json"}]}"#,
        )
        .unwrap();
        fs::write(
            lxapp.join("tsconfig.logic.json"),
            r#"{"compilerOptions":{"lib":["ES2020"],"types":["@lingxia/logic","@lingxia/logic/globals"]},"include":["pages/**/*.ts"]}"#,
        )
        .unwrap();
        fs::write(
            lxapp.join("tsconfig.view.json"),
            r#"{"compilerOptions":{"jsx":"{{JSX_MODE}}"},"include":[{{VIEW_INCLUDE}}]}"#,
        )
        .unwrap();
        fs::write(
            lxapp.join("global.d.ts"),
            "/// <reference types=\"@lingxia/logic\" />\n",
        )
        .unwrap();
        fs::write(
            lxapp.join("app.css"),
            "{{APP_ROOT_SELECTOR}} { min-height: 100%; }",
        )
        .unwrap();
        fs::write(lxapp.join("lxapp.ts"), "export default defineApp({});").unwrap();
        fs::write(lxapp.join("gitignore"), "node_modules/").unwrap();
        fs::write(
            pages_home.join("index.ts"),
            "export default definePage({});",
        )
        .unwrap();
        fs::write(
            pages_home.join("index.tsx"),
            "export const config = { navigationBar: 'none' };\nexport default function Page() {}",
        )
        .unwrap();
        fs::write(lxapp.join("shared").join(".gitkeep"), "").unwrap();
        fs::write(
            lxapp_html.join("package.json"),
            r#"{"name":"{{APP_PACKAGE_NAME}}-html"}"#,
        )
        .unwrap();
        fs::write(lxapp_html.join("lxapp.json"), r#"{"framework":"html"}"#).unwrap();
        fs::write(
            lxapp_html.join("lxapp.ts"),
            "export default defineApp({ html: true });",
        )
        .unwrap();
        fs::write(
            lxapp_html.join("lxapp.config.ts"),
            "export default { staticDirs: ['public'] };",
        )
        .unwrap();
        fs::write(
            html_pages_home.join("index.html"),
            "<!doctype html><body><script type=\"module\" src=\"./entry.ts\"></script></body>",
        )
        .unwrap();
        fs::write(
            html_pages_home.join("entry.ts"),
            "import { subscribe } from '@lingxia/webview'; void subscribe;",
        )
        .unwrap();

        root
    }

    fn scaffold(framework: &str) -> (tempfile::TempDir, tempfile::TempDir) {
        let templates_root = make_mock_template_dir();
        let out = tempdir().unwrap();
        let target = out.path().join("myapp");
        fs::create_dir_all(&target).unwrap();

        let vars = build_framework_vars(
            framework,
            "my-app",
            "my-app",
            "My App",
            &dummy_versions(),
            "0.4.0",
        )
        .unwrap();

        let template_dir = templates_root.path().join("lxapp-create");
        process_template_dir(&template_dir, &target, &vars).unwrap();
        if framework == "html" {
            process_template_dir(&template_dir.join("html"), &target, &vars).unwrap();
        }

        (templates_root, out)
    }

    // --- slugify ---

    #[test]
    fn slugify_lowercases_and_hyphenates() {
        assert_eq!(slugify("My App"), "my-app");
        assert_eq!(slugify("Hello World 123"), "hello-world-123");
    }

    #[test]
    fn slugify_strips_leading_trailing_dashes() {
        assert_eq!(slugify("  --abc--  "), "abc");
    }

    #[test]
    fn slugify_empty_returns_default() {
        assert_eq!(slugify(""), "lingxia-app");
        assert_eq!(slugify("---"), "lingxia-app");
    }

    // --- build_framework_vars ---

    #[test]
    fn react_vars_are_correct() {
        let vars = build_framework_vars(
            "react",
            "my-app",
            "my-app",
            "My App",
            &dummy_versions(),
            "0.4.0",
        )
        .unwrap();
        assert_eq!(vars["FRAMEWORK"], "react");
        assert_eq!(vars["FRAMEWORK_PKG"], "@lingxia/webview");
        assert_eq!(vars["JSX_MODE"], "react-jsx");
        assert_eq!(vars["APP_ROOT_SELECTOR"], "#root");
        assert!(vars["VIEW_INCLUDE"].contains("pages/**/*.tsx"));
        assert!(vars["FRAMEWORK_RUNTIME_DEPS"].contains("react-dom"));
        assert!(vars["FRAMEWORK_DEV_DEPS_PREFIX"].contains("@types/react"));
        assert!(vars["FRAMEWORK_VITE_DEV_DEPS"].contains("\"vite\""));
    }

    #[test]
    fn html_vars_are_correct() {
        let vars = build_framework_vars(
            "html",
            "my-app",
            "my-app",
            "My App",
            &dummy_versions(),
            "0.2.0",
        )
        .unwrap();

        assert_eq!(vars["FRAMEWORK"], "html");
        assert_eq!(vars["FRAMEWORK_DISPLAY"], "HTML");
        assert_eq!(vars["FRAMEWORK_PKG"], "@lingxia/webview");
        assert_eq!(vars["APP_ROOT_SELECTOR"], "body");
        assert_eq!(vars["FRAMEWORK_RUNTIME_DEPS"], "");
        assert_eq!(vars["FRAMEWORK_DEV_DEPS_PREFIX"], "");
        assert_eq!(vars["FRAMEWORK_VITE_DEV_DEPS"], "");
    }

    #[test]
    fn html_scaffold_overlays_specialized_files_and_keeps_shared_files() {
        let (_tmpl, out) = scaffold("html");
        let app = out.path().join("myapp");
        assert!(app.join("app.css").exists(), "shared app.css must exist");
        assert!(
            app.join("shared/.gitkeep").exists(),
            "shared directory must exist"
        );
        assert!(
            app.join("pages/home/index.ts").exists(),
            "shared logic page must exist"
        );
        assert!(
            app.join("pages/home/index.html").exists(),
            "html entry page must exist"
        );
        assert!(
            app.join("pages/home/entry.ts").exists(),
            "html module entry must exist"
        );
        let package_json = fs::read_to_string(app.join("package.json")).unwrap();
        assert!(
            package_json.contains("-html"),
            "html overlay should override shared package.json"
        );
    }

    #[test]
    fn gpu_framework_vars() {
        let vars =
            build_framework_vars("gpu", "app", "app", "App", &dummy_versions(), "0.28.0").unwrap();
        assert_eq!(vars["FRAMEWORK"], "gpu");
        assert_eq!(vars["FRAMEWORK_DISPLAY"], "GPU");
        assert_eq!(vars["FRAMEWORK_PKG"], "@lingxia/view");
        assert_eq!(vars["JSX_MODE"], "preserve");
        assert_eq!(
            vars["FRAMEWORK_RUNTIME_DEPS"],
            format!(
                ",\n    \"@liulidesign/core\": \"{}\"",
                crate::versions::liuli_range()
            )
        );
    }

    #[test]
    fn unknown_framework_returns_error() {
        let result = build_framework_vars("svelte", "x", "x", "X", &dummy_versions(), "0.1.0");
        assert!(result.is_err());
    }

    #[test]
    fn version_vars_are_passed_through() {
        let vars =
            build_framework_vars("react", "app", "app", "App", &dummy_versions(), "1.2.3").unwrap();
        assert_eq!(vars["LINGXIA_BRIDGE_VERSION"], "1.2.3");
        // One range for framework + types; npm install takes the latest patch.
        assert_eq!(vars["LINGXIA_FRAMEWORK_RANGE"], "~1.2.0");
        assert_eq!(vars["MIN_RUNTIME"], crate::versions::min_runtime_floor());
    }

    // --- scaffold output: React ---

    #[test]
    fn react_scaffold_creates_tsx_not_vue() {
        let (_tmpl, out) = scaffold("react");
        let app = out.path().join("myapp");
        assert!(
            app.join("pages/home/index.tsx").exists(),
            "index.tsx must exist"
        );
        assert!(
            !app.join("pages/home/index.vue").exists(),
            "index.vue must not exist"
        );
    }

    #[test]
    fn react_scaffold_package_json_framework() {
        let (_tmpl, out) = scaffold("react");
        let s = fs::read_to_string(out.path().join("myapp/package.json")).unwrap();
        assert!(
            s.contains("@lingxia/webview"),
            "must reference @lingxia/webview"
        );
        assert!(
            !s.contains("@rongjs/rong"),
            "must not reference the removed @rongjs/rong type dep"
        );
        assert!(
            !s.contains("@lingxia/rong"),
            "must not reference deprecated @lingxia/rong"
        );
        assert!(
            !s.contains("@lingxia/vue"),
            "must not reference @lingxia/vue"
        );
        assert!(s.contains("\"vite\""), "must include vite");
    }

    #[test]
    fn the_react_scaffold_types_its_view_from_its_logic() {
        let output = tempdir().unwrap();
        let app = output.path().join("myapp");
        create_lxapp_from_template(
            &app,
            "myapp",
            "myapp",
            "My App",
            "react",
            AppServiceMode::Enabled,
            &dummy_versions(),
            "0.16.0",
            None,
        )
        .unwrap();
        let view = fs::read_to_string(app.join("pages/home/index.tsx")).unwrap();
        assert!(view.contains("useView<typeof page>()"), "{view}");
        assert!(!app.join("pages/home/contract.ts").exists());
        let config = fs::read_to_string(app.join("tsconfig.view.json")).unwrap();
        assert!(
            config.contains(r#""path": "./tsconfig.logic.json""#),
            "{config}"
        );
    }

    #[test]
    fn the_html_scaffold_types_its_entry_from_its_logic() {
        let output = tempdir().unwrap();
        let app = output.path().join("myapp");
        create_lxapp_from_template(
            &app,
            "myapp",
            "myapp",
            "My App",
            "html",
            AppServiceMode::Enabled,
            &dummy_versions(),
            "0.16.0",
            None,
        )
        .unwrap();
        let entry = fs::read_to_string(app.join("pages/home/entry.ts")).unwrap();
        assert!(entry.contains("getView<typeof page>()"), "{entry}");
        assert!(!app.join("pages/home/contract.ts").exists());
        let config = fs::read_to_string(app.join("tsconfig.view.json")).unwrap();
        assert!(
            config.contains(r#""path": "./tsconfig.logic.json""#),
            "{config}"
        );
    }

    #[test]
    fn react_scaffold_tsconfig_jsx_mode() {
        let (_tmpl, out) = scaffold("react");
        let s = fs::read_to_string(out.path().join("myapp/tsconfig.view.json")).unwrap();
        assert!(s.contains("react-jsx"), "jsx must be react-jsx");
        assert!(!s.contains("preserve"), "jsx must not be preserve");
    }

    #[test]
    fn react_scaffold_app_css_root_selector() {
        let (_tmpl, out) = scaffold("react");
        let s = fs::read_to_string(out.path().join("myapp/app.css")).unwrap();
        assert!(s.contains("#root"), "app.css must use #root");
        assert!(!s.contains("#app"), "app.css must not use #app");
    }

    #[test]
    fn scaffold_lxapp_json_omits_empty_security() {
        let (_tmpl, out) = scaffold("react");
        let s = fs::read_to_string(out.path().join("myapp/lxapp.json")).unwrap();
        assert!(
            !s.contains("\"network\""),
            "new lxapps must not declare network grants"
        );
        assert!(
            !s.contains("\"security\""),
            "new lxapps omit security until they declare a host capability"
        );
        assert!(
            s.contains(&format!(
                "\"minRuntime\":\"{}\"",
                crate::versions::min_runtime_floor()
            )),
            "new lxapps declare the project-line minRuntime: {s}"
        );
    }

    // --- shared scaffold behaviour ---

    #[test]
    fn scaffolded_gitignores_keep_test_secrets_out_of_git() {
        // The html overlay inherits this file from the base scaffold.
        for template in [include_str!("../../../templates/lxapp-create/gitignore")] {
            for rule in [
                ".env.test",
                "*.lxstate",
                "test-results/",
                ".lingxia/*",
                "!.lingxia/template.json",
            ] {
                assert!(template.lines().any(|line| line == rule), "{rule}");
            }
        }
    }

    #[test]
    fn scaffold_renames_gitignore() {
        for framework in ["react", "html"] {
            let (_tmpl, out) = scaffold(framework);
            let app = out.path().join("myapp");
            assert_eq!(
                fs::read_to_string(app.join(".gitignore")).unwrap(),
                "node_modules/",
                "{framework} inherits the base .gitignore"
            );
            assert!(
                !app.join("gitignore").exists(),
                "bare gitignore must not exist"
            );
        }
    }

    #[test]
    fn scaffold_slugifies_project_name_in_package_json() {
        let (_tmpl, out) = scaffold("react");
        let s = fs::read_to_string(out.path().join("myapp/package.json")).unwrap();
        assert!(s.contains("my-app"), "package name must be slugified");
    }

    #[test]
    fn scaffold_shared_files_always_present() {
        let (_tmpl, out) = scaffold("react");
        let app = out.path().join("myapp");
        assert!(app.join("lxapp.ts").exists());
        assert!(app.join("pages/home/index.ts").exists());
        assert!(!app.join("pages/home/index.json").exists());
    }
}
