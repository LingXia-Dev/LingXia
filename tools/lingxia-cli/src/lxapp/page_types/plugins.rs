//! The types of the plugins an lxapp takes from a folder.
//!
//! They come from the plugin's source on every run: what was built in its folder may be missing or
//! older. They go into the lxapp's own `.lingxia/`, because the folder is another project.

use super::{declarations, projects, references_generated_projects, write_if_changed};
use crate::lxapp::framework::is_gpu_page;
use crate::lxapp::project::Project;
use crate::lxapp::ts_worker::{PluginLxApp, emit_plugin_dts};
use crate::lxapp::typecheck::{resolve_tsc, supported_typescript};
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn entry(plugin: &Path) -> PathBuf {
    plugin.join("lxplugin.ts")
}

pub(super) fn out_dir(lxapp: &Path, id: &str) -> PathBuf {
    lxapp.join(".lingxia/plugins").join(id)
}

fn problems_file(lxapp: &Path, id: &str) -> PathBuf {
    out_dir(lxapp, id).join("problems.json")
}

/// Makes `api.d.ts` of each plugin, and keeps the plugin's own errors for the type check. An
/// lxapp without TypeScript has nothing that reads them.
pub(super) fn write(lxapp: &Path) -> Result<()> {
    let plugins = from_folders(lxapp)?;
    if plugins.is_empty() {
        return Ok(());
    }
    let Ok(tsc) = resolve_tsc(lxapp) else {
        return Ok(());
    };
    let typescript = supported_typescript(&tsc)?;
    let lxapp = dunce::canonicalize(lxapp)?;
    for (id, dir) in plugins {
        let out = out_dir(&lxapp, &id);
        fs::create_dir_all(&out).with_context(|| format!("create {}", out.display()))?;
        let problems = generated(&dir)
            .and_then(|files| {
                let lxapp = PluginLxApp {
                    root: &lxapp,
                    files,
                };
                emit_plugin_dts(&dir, typescript, &entry(&dir), &out, Some(lxapp))
            })
            .unwrap_or_else(|error| vec![format!("{error:#}")]);
        write_if_changed(
            &problems_file(&lxapp, &id),
            &serde_json::to_string(&problems)?,
        )?;
    }
    Ok(())
}

/// The errors in the source of the lxapp's plugins, each named as its plugin's.
pub(crate) fn problems(lxapp: &Path) -> Result<Vec<String>> {
    let mut all = Vec::new();
    for id in from_folders(lxapp)?.into_keys() {
        let Ok(text) = fs::read_to_string(problems_file(lxapp, &id)) else {
            continue;
        };
        let problems: Vec<String> = serde_json::from_str(&text)?;
        all.extend(
            problems
                .iter()
                .map(|problem| format!("plugin {id}: {problem}")),
        );
    }
    Ok(all)
}

/// The plugins with TypeScript source, by id.
fn from_folders(lxapp: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let folders = crate::lxapp::load_local_plugin_overrides(lxapp)?;
    let manifest = fs::read_to_string(lxapp.join("lxapp.json")).unwrap_or_default();
    let manifest: Value = serde_json::from_str(&manifest).unwrap_or_default();
    Ok(folders
        .into_iter()
        .filter(|(_, dir)| entry(dir).is_file())
        .filter_map(|(alias, dir)| {
            let id = manifest["plugins"][&alias]["lxPluginId"].as_str()?;
            Some((id.to_string(), dunce::canonicalize(dir).ok()?))
        })
        .collect())
}

/// What a check of the plugin itself would write into its `.lingxia/` for Logic.
fn generated(plugin: &Path) -> Result<BTreeMap<&'static str, String>> {
    let project = Project::discover(plugin)?;
    let mut files = BTreeMap::from(declarations(&project)?);
    let gpu = project
        .pages
        .iter()
        .any(|page| is_gpu_page(&project.root, page));
    if gpu || references_generated_projects(&project.root) {
        let logic = projects::render(&project.root, project.kind)?.logic;
        files.insert(super::LOGIC_PROJECT, logic);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::super::{ROOT_TSCONFIG, generate};
    use super::*;
    use crate::lxapp::typecheck;

    const LOGIC: &str = r#"
        export interface LxRuntimeScope {}
        export interface LxAppPlugins {}
        export interface LxAppPageTypes {}
        type Scope = 'plugin' extends keyof LxRuntimeScope
          ? { plugin: { open(page: { page: string }): Promise<string> } } : {};
        export declare const lx: Scope;
        export declare function definePlugin<T extends object>(api: T): T;
        export declare function requirePlugin<A extends keyof LxAppPlugins>(alias: A): Promise<LxAppPlugins[A]>;
    "#;
    const PLUGIN: &str = r#"
        import { definePlugin, lx } from '@lingxia/logic';
        import { cents } from './shared/cents';
        export default definePlugin({
          async confirm(params: { amount: number }) {
            return { page: await lx.plugin.open({ page: 'home' }), cents: cents(params.amount) };
          },
        });
    "#;
    const CALL: &str = r#"
        import { requirePlugin } from '@lingxia/logic';
        export async function pay() {
          const paid = await (await requirePlugin('pay')).confirm({ amount: 12 });
          const cents: number = paid.cents;
          return cents;
        }
    "#;

    fn write_file(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut all = Vec::new();
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                all.extend(files(&path));
            }
            all.push(path);
        }
        all.sort();
        all
    }

    fn link(target: &Path, at: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, at).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(target, at).unwrap();
    }

    /// A host project that ships a plugin nobody has built or installed packages in.
    struct Host {
        _temp: tempfile::TempDir,
        lxapp: PathBuf,
        plugin: PathBuf,
    }

    impl Host {
        /// `None` where the repo's TypeScript is not installed. `at`: the plugin's folder.
        fn new(at: &str) -> Option<Self> {
            let typescript = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages/node_modules/typescript");
            let typescript = fs::canonicalize(typescript).ok()?;
            let temp = tempfile::tempdir().unwrap();
            let host = temp.path().join("host");
            let (lxapp, plugin) = (host.join("home"), host.join(at));
            let yaml = format!(
                "app:\n  projectName: demo\n  packageId: app.demo\n  productName: Demo\n  \
                 productVersion: 0.1.0\n  platforms: [macos]\n  controlAppId: home\nsurfaces:\n  \
                 - {{ lxapp: home, role: main, launch: true }}\nmacos: {{}}\nresources:\n  bundles:\n    \
                 - {{ type: lxapp, appId: home, path: home }}\n    \
                 - {{ type: lxplugin, lxPluginId: com.example.pay, path: {at} }}\n"
            );
            write_file(&host, "lingxia.yaml", &yaml);
            let manifest = r#"{ "appId": "home", "version": "1.0.0",
                "plugins": { "pay": { "lxPluginId": "com.example.pay", "version": "^1.0.0" } } }"#;
            write_file(&lxapp, "lxapp.json", manifest);
            write_file(&lxapp, "tsconfig.json", ROOT_TSCONFIG);
            write_file(&lxapp, "lxapp.ts", "export {};");
            write_file(&lxapp, "pages/home/index.html", "");
            write_file(&lxapp, "logic/pay.ts", CALL);
            let package = r#"{ "name": "@lingxia/logic", "version": "1.0.0", "types": "index.d.ts",
                "exports": { ".": "./index.d.ts", "./globals": "./globals.d.ts" } }"#;
            write_file(&lxapp, "node_modules/@lingxia/logic/package.json", package);
            write_file(&lxapp, "node_modules/@lingxia/logic/index.d.ts", LOGIC);
            write_file(&lxapp, "node_modules/@lingxia/logic/globals.d.ts", "");
            link(&typescript, &lxapp.join("node_modules/typescript"));
            let manifest = r#"{ "lxPluginId": "com.example.pay", "version": "1.0.0" }"#;
            write_file(&plugin, "lxplugin.json", manifest);
            write_file(&plugin, "tsconfig.json", ROOT_TSCONFIG);
            write_file(&plugin, "lxplugin.ts", PLUGIN);
            write_file(&plugin, "pages/home/index.html", "");
            write_file(
                &plugin,
                "shared/cents.ts",
                "export const cents = (n: number) => n * 100;",
            );
            Some(Self {
                _temp: temp,
                lxapp,
                plugin,
            })
        }

        /// The type errors a check of the lxapp reports, and that the plugin's folder stayed as
        /// it was.
        fn check(&self) -> Vec<String> {
            let before = files(&self.plugin);
            generate(&Project::discover(&self.lxapp).unwrap()).unwrap();
            let problems = typecheck::run(&self.lxapp).unwrap();
            assert_eq!(
                files(&self.plugin),
                before,
                "a check writes nothing into the plugin"
            );
            problems
        }
    }

    const PLACES: [&str; 2] = ["pay", "../pay"];

    #[test]
    fn a_plugin_nobody_built_is_typed_from_its_source() {
        for at in PLACES {
            let Some(host) = Host::new(at) else { return };
            assert_eq!(host.check(), [""; 0], "{at}");
            let wrong = CALL.replace("12", "'12'");
            write_file(&host.lxapp, "logic/pay.ts", &wrong);
            let problems = host.check();
            assert_eq!(problems.len(), 1, "{at}: {problems:?}");
            assert!(
                problems[0].starts_with("logic/pay.ts:4:") && problems[0].contains("TS2322"),
                "{at}: {problems:?}"
            );
        }
    }

    #[test]
    fn a_plugin_changed_since_its_build_is_typed_as_it_is_now() {
        for at in PLACES {
            let Some(host) = Host::new(at) else { return };
            let built = "declare const _default: { confirm(params: { amount: number }): Promise<{ cents: number }> };\nexport default _default;\n";
            write_file(&host.plugin, "dist-plugin/api.d.ts", built);
            assert_eq!(host.check(), [""; 0], "{at}");
            let changed = PLUGIN.replace("amount: number", "amount: string");
            let changed = changed.replace("params.amount)", "Number(params.amount))");
            write_file(&host.plugin, "lxplugin.ts", &changed);
            let problems = host.check();
            assert_eq!(problems.len(), 1, "{at}: {problems:?}");
            assert!(
                problems[0].starts_with("logic/pay.ts:4:") && problems[0].contains("TS2322"),
                "{at}: {problems:?}"
            );
        }
    }

    #[test]
    fn an_error_in_a_plugin_is_named_as_the_plugins_once() {
        for at in PLACES {
            let Some(host) = Host::new(at) else { return };
            let wrong = "export const cents = (n: number): number => `${n}`;";
            write_file(&host.plugin, "shared/cents.ts", wrong);
            let problems = host.check();
            assert_eq!(problems.len(), 1, "{at}: {problems:?}");
            let place = format!("plugin com.example.pay: ../{at}/shared/cents.ts:1:");
            assert!(
                problems[0].starts_with(&place) && problems[0].contains("TS2322"),
                "{at}: {problems:?}"
            );
        }
    }
}
