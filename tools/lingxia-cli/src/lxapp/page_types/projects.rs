//! The TypeScript projects a GPU lxapp's `tsconfig.json` lists: Logic, View and tests.
//!
//! Each extends the root `tsconfig.json`, so an option the user writes there reaches all three
//! with its paths resolved from the root. Options the projects depend on stay the CLI's.

use super::{HEADER, lexical};
use crate::lxapp::project::ProjectKind;
use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// Options that decide what a project is: the user's value would break the Logic/View split.
const OWNED: &[&str] = &[
    "target",
    "module",
    "moduleResolution",
    "lib",
    "types",
    "jsx",
    "jsxImportSource",
    "composite",
    "incremental",
    "rootDir",
    "rootDirs",
    "declaration",
    "declarationDir",
    "emitDeclarationOnly",
    "noEmit",
    "outDir",
    "tsBuildInfoFile",
    "isolatedModules",
];

pub(super) struct Projects {
    pub logic: String,
    pub view: String,
    pub tests: String,
    /// User options the projects keep their own values for.
    pub ignored: Vec<String>,
}

pub(super) fn render(root: &Path, kind: ProjectKind) -> Result<Projects> {
    let root = std::path::absolute(root).context("resolve the lxapp directory")?;
    let user = user_options(&root)?;
    let ignored = OWNED
        .iter()
        .filter(|key| user.contains_key(**key))
        .map(|key| key.to_string())
        .collect();
    let paths = Paths::new(&root, &user);
    let (entry, out) = match kind {
        ProjectKind::LxApp => ("../lxapp.ts", crate::lxapp::LXAPP_OUTPUT),
        ProjectKind::LxPlugin => ("../lxplugin.ts", crate::lxapp::PLUGIN_OUTPUT),
    };
    let out = format!("../{out}");
    let common = |lib: Value| {
        vec![
            ("target", json!("ES2020")),
            ("module", json!("ESNext")),
            ("moduleResolution", json!("bundler")),
            ("lib", lib),
            ("strict", json!(true)),
            ("esModuleInterop", json!(true)),
            ("allowSyntheticDefaultImports", json!(true)),
            ("skipLibCheck", json!(true)),
            ("forceConsistentCasingInFileNames", json!(true)),
            ("resolveJsonModule", json!(true)),
            ("isolatedModules", json!(true)),
        ]
    };

    // Logic emits only declarations, so the View reads its pages' types without their bodies:
    // Logic globals (timers, `fetch`, `App`) never enter the View program.
    // Only Logic is composite: the View and tests reference it. Composite holds a project to the
    // files it lists under the lxapp; a directory linked under logic/ or shared/ keeps its linked
    // path there, so a source-distributed package can be linked in.
    let mut logic = common(json!(["ES2020"]));
    logic.extend([
        ("composite", json!(true)),
        ("rootDir", json!("..")),
        ("preserveSymlinks", json!(true)),
        ("types", json!(["@lingxia/logic", "@lingxia/logic/globals"])),
        ("emitDeclarationOnly", json!(true)),
        // Node runs Logic tests from source, so relative imports name their `.ts` files.
        ("allowImportingTsExtensions", json!(true)),
        ("declarationDir", json!("./logic-decl")),
        ("tsBuildInfoFile", json!("./logic.tsbuildinfo")),
        (
            "paths",
            paths.render(&[
                ("@lingxia/page-types/*", ".lingxia/types/*"),
                ("@lingxia/native", ".lingxia/native.logic.ts"),
            ]),
        ),
    ]);
    let logic = project(
        &user,
        logic,
        json!([
            entry,
            "../lxapp.config.ts",
            "../logic/**/*.ts",
            "../pages/**/*.ts",
            "../shared/**/*.ts",
            "../mocks/**/*.ts",
            "../types/**/*.d.ts",
            "./types/**/*.d.ts",
            "./logic-types/**/*.d.ts",
            "./native.logic.ts"
        ]),
        json!(["../node_modules", out, "../pages/**/entry.ts"]),
        None,
    );

    // A View page is a worker scope: `lib.webworker`, no DOM and no Logic globals; the compiler
    // refuses the worker globals View lacks. `rootDirs` lays `./$types` beside each page.
    let mut view = common(json!(["ES2020", "WebWorker"]));
    view.extend([
        ("types", json!([])),
        ("jsx", json!("react-jsx")),
        ("jsxImportSource", json!("@lingxia/view")),
        ("noEmit", json!(true)),
        ("allowImportingTsExtensions", json!(true)),
        ("rootDirs", json!(["..", "./types"])),
        ("incremental", json!(true)),
        ("tsBuildInfoFile", json!("./view.tsbuildinfo")),
        (
            "paths",
            paths.render(&[("@lingxia/native", ".lingxia/native.logic.ts")]),
        ),
    ]);
    let view = project(
        &user,
        view,
        json!([
            "../pages/**/*.tsx",
            "../components/**/*.ts",
            "../components/**/*.tsx",
            "../shared/**/*.ts",
            "../types/**/*.d.ts",
            "./types/**/*.d.ts",
            "./types/**/$types.ts"
        ]),
        json!(["../node_modules", out]),
        Some("./tsconfig.logic.json"),
    );

    // A `tests/tsconfig.json` makes the tests the user's own project. Tests run under Node or
    // `lxdev test`, so the installed `@types/*` apply; page Logic comes through its declarations.
    // A `.tsx` there is View JSX: a harness page `render` loads, or a test run under tsx or Vitest.
    let mut tests = common(json!(["ES2020"]));
    tests.extend([
        ("jsx", json!("react-jsx")),
        ("jsxImportSource", json!("@lingxia/view")),
        ("noEmit", json!(true)),
        ("allowImportingTsExtensions", json!(true)),
        ("incremental", json!(true)),
        ("tsBuildInfoFile", json!("./tests.tsbuildinfo")),
    ]);
    let tests_include = if root.join("tests/tsconfig.json").is_file() {
        json!([])
    } else {
        json!([
            "../tests/**/*.ts",
            "../tests/**/*.tsx",
            "../types/**/*.d.ts"
        ])
    };
    let tests = project(
        &user,
        tests,
        tests_include,
        json!(["../node_modules"]),
        Some("./tsconfig.logic.json"),
    );

    Ok(Projects {
        logic,
        view,
        tests,
        ignored,
    })
}

fn user_options(root: &Path) -> Result<Map<String, Value>> {
    let path = root.join("tsconfig.json");
    let Ok(source) = fs::read_to_string(&path) else {
        return Ok(Map::new());
    };
    let config: Value =
        json5::from_str(&source).with_context(|| format!("parse {}", path.display()))?;
    Ok(config
        .get("compilerOptions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default())
}

/// Every project the same way: it extends the root and lists its own files; `files: []` keeps
/// an empty project (no tests yet) from being an error.
fn project(
    user: &Map<String, Value>,
    options: Vec<(&str, Value)>,
    include: Value,
    exclude: Value,
    reference: Option<&str>,
) -> String {
    // An option the user set and the CLI does not own comes from the root through `extends`.
    let options: Vec<(&str, Value)> = options
        .into_iter()
        .filter(|(key, _)| *key == "paths" || OWNED.contains(key) || !user.contains_key(*key))
        .collect();
    let mut out = HEADER.replace(
        "// Regenerated",
        "// Options belong in the lxapp's tsconfig.json. Regenerated",
    );
    out.push_str("{\n  \"extends\": \"../tsconfig.json\",\n  \"compilerOptions\": {\n");
    let lines: Vec<String> = options
        .iter()
        .map(|(key, value)| format!("    {key:?}: {}", inline(value)))
        .collect();
    out.push_str(&lines.join(",\n"));
    out.push_str("\n  },\n  \"files\": [],\n");
    out.push_str(&format!("  \"include\": {},\n", inline(&include)));
    out.push_str(&format!("  \"exclude\": {}", inline(&exclude)));
    if let Some(reference) = reference {
        out.push_str(&format!(
            ",\n  \"references\": [{{ \"path\": {reference:?} }}]"
        ));
    }
    out.push_str("\n}\n");
    out
}

fn inline(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    text.replace("\",\"", "\", \"")
        .replace("\":[", "\": [")
        .replace("\":\"", "\": \"")
        .replace("],\"", "], \"")
}

/// `paths` entries, written from where TypeScript resolves them: the root's `baseUrl` when it
/// sets one (the projects inherit it), else the generated project's own directory.
struct Paths {
    root: PathBuf,
    base: PathBuf,
    user: Map<String, Value>,
}

impl Paths {
    fn new(root: &Path, user: &Map<String, Value>) -> Self {
        let base = match user.get("baseUrl").and_then(Value::as_str) {
            Some(base_url) => lexical(&root.join(base_url)),
            None => root.join(".lingxia"),
        };
        Self {
            root: root.to_path_buf(),
            base,
            user: user
                .get("paths")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// The CLI's aliases, then the user's (written from the root) beside them.
    fn render(&self, own: &[(&str, &str)]) -> Value {
        let mut paths = Map::new();
        for (alias, target) in own {
            paths.insert(alias.to_string(), json!([self.resolved(target)]));
        }
        for (alias, targets) in &self.user {
            let targets: Vec<Value> = targets
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|target| json!(self.resolved(target)))
                .collect();
            paths.insert(alias.clone(), Value::Array(targets));
        }
        Value::Object(paths)
    }

    fn resolved(&self, target: &str) -> String {
        relative(&self.base, &lexical(&self.root.join(target)))
    }
}

fn relative(from: &Path, to: &Path) -> String {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".to_string(); from.len() - shared];
    parts.extend(
        to[shared..]
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    let joined = parts.join("/");
    if joined.starts_with("..") {
        joined
    } else {
        format!("./{joined}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(root_config: &str) -> (tempfile::TempDir, Projects) {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("tsconfig.json"), root_config).unwrap();
        let projects = render(temp.path(), ProjectKind::LxApp).unwrap();
        (temp, projects)
    }

    fn parse(project: &str) -> Value {
        json5::from_str(project).unwrap()
    }

    #[test]
    fn the_projects_split_logic_view_and_tests() {
        let (_temp, projects) = rendered(super::super::ROOT_TSCONFIG);
        let logic = parse(&projects.logic);
        let view = parse(&projects.view);
        let tests = parse(&projects.tests);
        for project in [&logic, &view, &tests] {
            assert_eq!(project["extends"], "../tsconfig.json");
            assert_eq!(project["files"], json!([]));
        }
        assert_eq!(logic["compilerOptions"]["composite"], true);
        assert_eq!(logic["compilerOptions"]["rootDir"], "..");
        for project in [&view, &tests] {
            assert!(
                project["compilerOptions"].get("composite").is_none(),
                "{project}"
            );
            assert_eq!(project["compilerOptions"]["incremental"], true);
        }
        let includes = |project: &Value, file: &str| {
            project["include"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i == file)
        };
        // The lxapp's own global declarations reach every project.
        for project in [&logic, &view, &tests] {
            assert!(includes(project, "../types/**/*.d.ts"), "{project}");
        }
        assert!(includes(&logic, "../logic/**/*.ts"));
        assert!(includes(&logic, "../shared/**/*.ts"));
        assert!(!includes(&logic, "../components/**/*.ts"));
        assert!(includes(&view, "../components/**/*.tsx"));
        assert!(includes(&view, "../shared/**/*.ts"));
        assert!(!includes(&view, "../logic/**/*.ts"));
        assert_eq!(view["references"][0]["path"], "./tsconfig.logic.json");
        assert!(includes(&tests, "../tests/**/*.tsx"));
        assert_eq!(tests["compilerOptions"]["jsxImportSource"], "@lingxia/view");
        assert_eq!(
            logic["compilerOptions"]["paths"]["@lingxia/native"],
            json!(["./native.logic.ts"])
        );
        assert_eq!(view["compilerOptions"]["types"], json!([]));
        assert!(projects.ignored.is_empty());
    }

    #[test]
    fn root_options_reach_every_project_and_owned_ones_stay() {
        let (_temp, projects) = rendered(
            r#"{
              "compilerOptions": {
                "strict": false,
                "noUncheckedIndexedAccess": true,
                "jsx": "preserve",
                "jsxImportSource": "react",
                "paths": { "@ui": ["./vendor/ui/index.d.ts"] }
              },
              "files": []
            }"#,
        );
        let view = parse(&projects.view);
        let options = &view["compilerOptions"];
        // Inherited through `extends`, so the root's value stands.
        assert!(options.get("strict").is_none(), "{view}");
        assert_eq!(options["jsx"], "react-jsx");
        assert_eq!(options["jsxImportSource"], "@lingxia/view");
        assert_eq!(options["paths"]["@ui"], json!(["../vendor/ui/index.d.ts"]));
        assert_eq!(
            options["paths"]["@lingxia/native"],
            json!(["./native.logic.ts"])
        );
        assert_eq!(projects.ignored, ["jsx", "jsxImportSource"]);
    }

    #[test]
    fn paths_follow_a_root_base_url() {
        let (_temp, projects) = rendered(
            r#"{ "compilerOptions": { "baseUrl": "./src", "paths": { "@a/*": ["a/*"] } } }"#,
        );
        let logic = parse(&projects.logic);
        let paths = &logic["compilerOptions"]["paths"];
        assert_eq!(paths["@a/*"], json!(["../a/*"]));
        assert_eq!(
            paths["@lingxia/page-types/*"],
            json!(["../.lingxia/types/*"])
        );
    }

    #[test]
    fn tests_with_their_own_tsconfig_are_left_to_it() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("tests")).unwrap();
        fs::write(temp.path().join("tests/tsconfig.json"), "{}").unwrap();
        let projects = render(temp.path(), ProjectKind::LxApp).unwrap();
        assert_eq!(parse(&projects.tests)["include"], json!([]));
    }
}
