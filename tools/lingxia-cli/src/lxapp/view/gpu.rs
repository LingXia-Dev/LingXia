use crate::lxapp::{framework::is_gpu_page, options::BuildOptions, project::Project};
use anyhow::Result;
#[cfg(test)]
use std::path::Path;

fn release_runtime(target: Option<&str>, sdk: &str) -> Result<bool> {
    let target = target
        .and_then(lingxia_control_protocol::dev_session::compat::patch_line)
        .ok_or_else(|| anyhow::anyhow!("missing or invalid GPU minRuntime"))?;
    if target >= (0, 41) {
        return Ok(true);
    }
    if crate::versions::sdk_supplies_view(sdk) {
        anyhow::bail!("GPU releases require minRuntime 0.41.0 or later for the SDK View runtime");
    }
    Ok(false)
}

/// Each page's action catalog, read from its Logic.
pub(crate) fn catalogs(
    project: &Project,
    pages: &[&str],
    cached: bool,
) -> Result<serde_json::Map<String, serde_json::Value>> {
    let actions = super::page_actions(project, pages, cached)?;
    Ok(pages
        .iter()
        .map(|page| ((*page).to_owned(), super::bridge_metadata(&actions[*page])))
        .collect())
}

/// `dev` keeps a source map in each page module so runtime errors name the author's line.
/// `looks` is what the lxapp's theme makes of each color, for the compiler to measure.
pub(super) fn build(
    project: &Project,
    options: &BuildOptions,
    dev: bool,
    looks: serde_json::Value,
) -> Result<()> {
    let pages: Vec<&str> = project
        .pages
        .iter()
        .filter(|page| is_gpu_page(&project.root, page))
        .map(String::as_str)
        .collect();
    if pages.is_empty() {
        return Ok(());
    }
    let catalogs = catalogs(project, &pages, dev)?;
    let inputs_record = options.inputs_record.clone().unwrap_or_else(|| {
        let mode = if options.dev_session { "dev" } else { "build" };
        project
            .root
            .join(".lingxia")
            .join("view")
            .join(mode)
            .join("gpu-inputs.json")
    });
    let sdk_runtime = if dev || !options.release {
        false
    } else {
        // Plugins without a source target acquire one in the built manifest.
        let manifest = match project.kind {
            crate::lxapp::project::ProjectKind::LxApp => "lxapp.json",
            crate::lxapp::project::ProjectKind::LxPlugin => "lxplugin.json",
        };
        let built = crate::lxapp::read_manifest(&project.output_dir, manifest)?;
        release_runtime(built["minRuntime"].as_str(), env!("LINGXIA_SDK_VERSION"))
            .map_err(|error| anyhow::anyhow!("{manifest}: {error}"))?
    };
    let compiler_opts = serde_json::json!({
        "sdkRuntime": sdk_runtime,
        "dev": dev,
        "messages": options.messages,
        "inputsRecord": inputs_record,
        "looks": looks,
        "languages": crate::lxapp::declared_languages(&project.root),
    });
    // A session follows its checkout's sources; `lingxia build` refuses a stale engine instead.
    if options.dev_session {
        super::compiler::current_engine(&project.root)?;
    }
    let page_list: Vec<String> = pages.iter().map(|p| (*p).to_owned()).collect();
    // The embedded compiler already streams grouped diagnostics through console.warn.
    let outcome = if dev {
        let mut compiler = super::compiler::ViewCompiler::new(&project.root)?;
        compiler.build_pages(
            &project.root,
            &page_list,
            &project.output_dir,
            &serde_json::Value::Object(catalogs),
            &compiler_opts,
        )
    } else {
        super::compiler::build_pages_cached(
            &project.root,
            &page_list,
            &project.output_dir,
            &serde_json::Value::Object(catalogs),
            &compiler_opts,
        )
    };
    outcome.map_err(|err| anyhow::anyhow!("GPU page compilation failed:\n{err:#}"))?;
    Ok(())
}

/// What Node could not load: a package by name, or a file by path, and who imported it.
#[cfg(test)]
#[derive(Debug, PartialEq)]
struct MissingModule {
    package: bool,
    name: String,
    importer: String,
}

/// Node's `ERR_MODULE_NOT_FOUND`, which arrives with a stack that names only Node internals.
#[cfg(test)]
fn missing_module(stderr: &str) -> Option<MissingModule> {
    let line = stderr
        .lines()
        .find(|line| line.contains("[ERR_MODULE_NOT_FOUND]: Cannot find "))?;
    let rest = &line[line.find("Cannot find ")? + "Cannot find ".len()..];
    let (kind, rest) = rest.split_once(" '")?;
    let (name, rest) = rest.split_once('\'')?;
    let importer = rest.trim().strip_prefix("imported from ")?.trim();
    Some(MissingModule {
        package: kind == "package",
        name: name.to_string(),
        importer: importer.to_string(),
    })
}

#[cfg(test)]
impl MissingModule {
    fn message(&self, lxapp: &Path) -> String {
        let folder = lxapp.display();
        // The compiler entry is evaluated in the lxapp folder, so Node names it as the importer.
        let from_lxapp = Path::new(&self.importer).parent().is_some_and(|dir| {
            dir == lxapp || dunce::canonicalize(lxapp).is_ok_and(|real| real == dir)
        });
        match (self.package, from_lxapp) {
            (true, true) => format!(
                "{folder}: `{}` is not installed; add it to package.json and run `npm install` there",
                self.name
            ),
            (true, false) => format!(
                "{folder}: `{}`, imported by {}, is not installed; run `npm install` in that package's folder",
                self.name, self.importer
            ),
            (false, _) => format!(
                "{folder}: {} is missing (imported by {}); build or reinstall the package it belongs to",
                self.name, self.importer
            ),
        }
    }
}

/// The compiler's message without Node's source excerpt and stack; all of stderr when it
/// threw nothing recognisable.
#[cfg(test)]
fn diagnostic(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().collect();
    let thrown = lines.iter().position(|line| {
        line.split_once(": ")
            .is_some_and(|(name, _)| name.ends_with("Error") && !name.contains(char::is_whitespace))
    });
    let Some(start) = thrown else {
        return stderr.trim().to_string();
    };
    let end = lines[start..]
        .iter()
        .position(|line| line.trim_start().starts_with("at ") && line.starts_with(' '))
        .map_or(lines.len(), |n| start + n);
    let message = lines[start..end].join("\n");
    let message = message.strip_prefix("Error: ").unwrap_or(&message);
    message.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// An lxapp with one GPU page whose `@lingxia/view` is a copy with an engine older than its
    /// sources, as a regenerated contract leaves a checkout.
    #[cfg(unix)]
    fn lxapp_on_a_stale_engine(base: &Path) -> std::path::PathBuf {
        let view = crate::lxapp::view::compiler::testing::editable_view(base);
        let wire = view.join("src/generated/wire.js");
        let text = std::fs::read_to_string(&wire).unwrap();
        std::fs::write(&wire, format!("{text}\n")).unwrap();
        let app = base.join("app");
        for (path, text) in [
            (
                "lxapp.json",
                r#"{"appId":"stale-engine","appName":"Stale","version":"1.0.0","entry":"a"}"#,
            ),
            ("package.json", r#"{"name":"stale-engine","private":true}"#),
            (
                "pages/a/index.tsx",
                "export function render() { return <view><text>Hello</text></view>; }\n",
            ),
        ] {
            let path = app.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(app.join("node_modules/@lingxia")).unwrap();
        std::os::unix::fs::symlink(&view, app.join("node_modules/@lingxia/view")).unwrap();
        app
    }

    #[test]
    fn sdk_release_rejects_old_gpu_targets() {
        assert!(super::release_runtime(Some("0.40.99"), "0.41.0").is_err());
        assert!(super::release_runtime(None, "0.41.0").is_err());
        assert!(super::release_runtime(Some("0.41.0"), "0.42.0").unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn sdk_runtime_is_external_in_the_cli_linker() {
        use std::fs;
        let root = tempfile::tempdir().unwrap();
        crate::lxapp::view::compiler::testing::gpu_lxapp(root.path());
        let kit = root.path().join("node_modules/@liulidesign/kit");
        fs::create_dir_all(&kit).unwrap();
        fs::write(
            kit.join("package.json"),
            r#"{"name":"@liulidesign/kit","type":"module","exports":"./index.tsx"}"#,
        )
        .unwrap();
        fs::write(kit.join("index.tsx"), "import { useLocal } from '@lingxia/view'; export function Badge() { const n = useLocal(1); return <text>Hello {n.value}</text>; }").unwrap();
        fs::write(root.path().join("pages/a/index.tsx"), "import { Badge } from '@liulidesign/kit'; export function render() { return <Badge />; }").unwrap();
        let project = crate::lxapp::project::Project::discover(root.path()).unwrap();
        fs::create_dir_all(&project.output_dir).unwrap();
        let options = crate::lxapp::options::BuildOptions::cli(true, false, None).unwrap();
        let manifest = project.output_dir.join("lxapp.json");
        fs::write(&manifest, r#"{"pages":[],"minRuntime":"0.41.0"}"#).unwrap();
        super::build(&project, &options, false, Default::default()).unwrap();
        let chunk = fs::read_dir(project.output_dir.join("_view"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let source = fs::read_to_string(chunk.path()).unwrap();
        assert!(source.contains("lx:sdk-view/1"));
        assert!(!source.contains("__lingxiaRender"));
        let output = std::process::Command::new("node")
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/lingxia-view"))
            .args(["--input-type=module", "-e", r#"
                import { createContext } from 'node:vm';
                import { readFileSync } from 'node:fs';
                import { loadScripts } from './tests/support/script.mjs';
                import { viewAbi, viewContract } from './src/generated/wire.js';
                const context = createContext({
                  __lingxiaViewHost: { viewAbi, contract: viewContract },
                  console, setTimeout, clearTimeout, queueMicrotask,
                });
                const dist = process.argv[1];
                loadScripts(dist, context).run(readFileSync(dist + '/pages/a/index.js', 'utf8'));
                const frame = context.__lingxiaDescribe(context.__lingxiaRender, { data: {}, env: {} });
                if (!frame.includes('Hello 1')) throw Error('missing rendered text');
            "#])
            .arg(&project.output_dir)
            .output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(unix)]
    #[test]
    fn only_a_dev_session_build_rebuilds_a_stale_checkout_engine() {
        let base = tempfile::tempdir().unwrap();
        let app = lxapp_on_a_stale_engine(base.path());
        let project = crate::lxapp::project::Project::discover(&app).unwrap();
        let mut options = crate::lxapp::options::BuildOptions::cli(false, false, None).unwrap();
        let refused = format!(
            "{:#}",
            super::build(&project, &options, false, Default::default()).unwrap_err()
        );
        assert!(refused.contains("run `npm run prepare`"), "{refused}");

        options.dev_session = true;
        super::build(&project, &options, true, Default::default()).unwrap();
        assert!(project.output_dir.join("pages/a/index.js").is_file());
    }

    #[test]
    fn a_package_the_compiler_cannot_find_is_named_with_its_lxapp_folder() {
        let stderr = "node:internal/modules/esm/resolve:873
  throw new ERR_MODULE_NOT_FOUND(packageName, fileURLToPath(base), null);
        ^

Error [ERR_MODULE_NOT_FOUND]: Cannot find package '@lingxia/view' imported from /repo/app/browser/[eval1]
    at packageResolve (node:internal/modules/esm/resolve:873:9)
    at moduleResolve (node:internal/modules/esm/resolve:946:18) {
  code: 'ERR_MODULE_NOT_FOUND'
}

Node.js v22.12.0
";
        let missing = super::missing_module(stderr).unwrap();
        let message = missing.message(Path::new("/repo/app/browser"));
        assert_eq!(
            message,
            "/repo/app/browser: `@lingxia/view` is not installed; add it to package.json and run `npm install` there"
        );
        assert!(!message.contains('\n'));

        let deep = "Error [ERR_MODULE_NOT_FOUND]: Cannot find module '/repo/packages/lingxia-logic/dist/page.js' imported from /repo/packages/lingxia-view/compiler/index.mjs\n";
        let missing = super::missing_module(deep).unwrap();
        assert!(!missing.package);
        assert!(missing.message(Path::new("/repo/app/browser")).starts_with(
            "/repo/app/browser: /repo/packages/lingxia-logic/dist/page.js is missing"
        ));
        assert_eq!(super::missing_module("SyntaxError: x\n"), None);
    }
    #[test]
    fn a_compile_failure_carries_the_authoring_problems_without_the_stack() {
        let stderr = "file:///repo/packages/lingxia-view/compiler/index.mjs:473
      throw Error(`${page}: ${lines.count} authoring problem`);
            ^

Error: pages/home/index.tsx: 2 authoring problems
pages/home/index.tsx:8:13, 9:13: VIEW_PROP: testId is not a property of <text>
pages/home/index.tsx:10:15: VIEW_PROP: testId is not a property of <button>
    at buildPages (file:///repo/packages/lingxia-view/compiler/index.mjs:473:13)
    at async file:///app/[eval1]:1:54

Node.js v25.8.1
";
        assert_eq!(
            super::diagnostic(stderr),
            "pages/home/index.tsx: 2 authoring problems
pages/home/index.tsx:8:13, 9:13: VIEW_PROP: testId is not a property of <text>
pages/home/index.tsx:10:15: VIEW_PROP: testId is not a property of <button>"
        );
        assert_eq!(
            super::diagnostic("node: bad option\n"),
            "node: bad option",
            "anything else is shown whole"
        );
        assert!(
            super::diagnostic("SyntaxError: Unexpected token\n    at x\n")
                == "SyntaxError: Unexpected token"
        );
    }
}
