use crate::lxapp::{framework::is_gpu_page, options::BuildOptions, project::Project};
use anyhow::{Context, Result};
#[cfg(test)]
use std::path::Path;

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
pub(super) fn build(project: &Project, options: &BuildOptions, dev: bool) -> Result<()> {
    let pages: Vec<&str> = project
        .pages
        .iter()
        .filter(|page| is_gpu_page(&project.root, page))
        .map(String::as_str)
        .collect();
    if pages.is_empty() {
        return Ok(());
    }
    // A theme the lxapp ships must prove its contrast before any page builds against it; it
    // ships completed, so the runtime resolves it without the defaults it was written against.
    let theme = project.root.join(crate::theme::THEME_PATH);
    let mut looks = serde_json::Value::Null;
    if theme.exists() {
        let pack = crate::theme::load(Some(&theme))?;
        looks = crate::theme::looks(&pack);
        let output = project.output_dir.join(crate::theme::THEME_PATH);
        std::fs::create_dir_all(output.parent().context("theme output")?)?;
        std::fs::write(&output, serde_json::to_string(&pack)?)
            .with_context(|| format!("write {}", output.display()))?;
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
    let compiler_opts = serde_json::json!({
        "dev": dev,
        "messages": options.messages,
        "inputsRecord": inputs_record,
        "looks": looks,
        "languages": crate::lxapp::declared_languages(&project.root),
    });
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
