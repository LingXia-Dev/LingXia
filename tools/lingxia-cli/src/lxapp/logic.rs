use crate::lxapp::options::BuildOptions;
use crate::lxapp::project::{Project, ProjectKind};
use anyhow::{Context, Result, anyhow, bail};
use indicatif::ProgressBar;
use lingxia_control_protocol::mock::SourceLines;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Declaration, ExportDefaultDeclarationKind, Expression, ImportDeclarationSpecifier,
    ImportOrExportKind, ModuleExportName, ObjectPropertyKind, PropertyKey, Statement,
};
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_parser::Parser;
use oxc_resolver::{
    ModuleType, ResolveOptions, Resolver, TsconfigDiscovery, TsconfigOptions, TsconfigReferences,
};
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan, SourceType};
use oxc_transformer::{TransformOptions, Transformer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum LogicBuildStatus {
    Built { output_path: PathBuf },
    Disabled,
    Skipped,
}

#[derive(Debug, Clone)]
pub struct LogicBuildReport {
    pub status: LogicBuildStatus,
    pub warnings: Vec<String>,
}

pub fn build(
    project: &Project,
    options: &BuildOptions,
    progress: Option<ProgressBar>,
) -> Result<LogicBuildReport> {
    if let Some(progress) = &progress {
        progress.set_message(format!(
            "{} scanning entries",
            console::style("Logic").cyan()
        ));
    }

    let Some(logic_entry) = &project.logic_entry else {
        write_logic_record(options, &[])?;
        return Ok(LogicBuildReport {
            status: LogicBuildStatus::Disabled,
            warnings: Vec::new(),
        });
    };

    let entry_logic = match project.kind {
        ProjectKind::LxApp => {
            discover_app_logic(project.root.as_path())?.map(|path| (path, ModuleRole::App))
        }
        ProjectKind::LxPlugin => {
            if discover_app_logic(project.root.as_path())?.is_some() {
                bail!("lxplugin projects use lxplugin.ts as their entry, not lxapp.ts");
            }
            discover_plugin_logic(project.root.as_path())?.map(|path| (path, ModuleRole::Plugin))
        }
    };
    let (page_logic_entries, view_only_pages) = discover_page_logic_entries(project)?;

    if entry_logic.is_none() && page_logic_entries.is_empty() {
        write_logic_record(options, &[])?;
        return Ok(LogicBuildReport {
            status: LogicBuildStatus::Skipped,
            warnings: Vec::new(),
        });
    }

    if let Some(progress) = &progress {
        progress.set_message(format!(
            "{} bundling modules",
            console::style("Logic").cyan()
        ));
    }

    let mut bundler = LogicBundler::new(project);
    // Each entry's refusal is collected, so one build names every page that has one.
    let mut failures = Vec::new();
    // The generated client installs `page.native`, so it ships first whether or not a module
    // imports it; an `@lingxia/native` import resolves to this same module.
    let native_client = native_client_path(&project.root);
    let entries = native_client
        .is_file()
        .then_some((native_client, ModuleRole::Plain))
        .into_iter()
        .chain(entry_logic)
        .chain(
            page_logic_entries
                .into_iter()
                .map(|(path, page_path)| (path, ModuleRole::Page { page_path })),
        );
    for (path, role) in entries {
        if let Err(error) = bundler.add_entry(path, role) {
            // A module abandoned mid-compile is not a cycle for the next entry that imports it.
            bundler.visiting.clear();
            let message = format!("{error:#}");
            // A shared module's refusal reached again through another page is said once.
            if !failures.contains(&message) {
                failures.push(message);
            }
        }
    }
    if !failures.is_empty() {
        bail!(failures.join("\n"));
    }
    for page_path in view_only_pages {
        bundler.add_view_only_page(&page_path)?;
    }
    let modules: Vec<PathBuf> = bundler.module_vars.keys().cloned().collect();
    write_logic_record(options, &modules)?;

    let warnings = std::mem::take(&mut bundler.warnings);
    let bundle = bundler.render_bundle(options.release)?;
    let output_path = project.output_dir.join(logic_entry);
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(progress) = &progress {
        progress.set_message(format!("{} writing bundle", console::style("Logic").cyan()));
    }
    fs::write(&output_path, bundle)
        .with_context(|| format!("Failed to write {}", output_path.display()))?;
    Ok(LogicBuildReport {
        status: LogicBuildStatus::Built { output_path },
        warnings,
    })
}

/// Dev sessions: the files the Logic bundle compiled, so a save to one of them never takes the
/// View-only reload path.
fn write_logic_record(options: &BuildOptions, modules: &[PathBuf]) -> Result<()> {
    let Some(gpu_record) = &options.inputs_record else {
        return Ok(());
    };
    let mut modules: Vec<String> = modules
        .iter()
        .map(|module| module.to_string_lossy().into_owned())
        .collect();
    modules.sort();
    let record = crate::lxapp::record_beside(gpu_record, "logic");
    fs::write(&record, serde_json::to_string(&modules)?)
        .with_context(|| format!("Failed to write {}", record.display()))
}

#[derive(Debug, Clone)]
enum ModuleRole {
    Plain,
    App,
    Plugin,
    Page {
        page_path: String,
    },
    /// `mocks/index.ts`: the bundle's value is its default export.
    Mocks,
}

/// An lxapp's bundled `mocks/index.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MocksBundle {
    /// A script whose value is the default export: the handler map.
    pub source: String,
    /// Where the lines of `source` come from.
    pub lines: SourceLines,
    /// Its keys, in object order.
    pub keys: Vec<String>,
    /// `mocks/index.ts` or `mocks/index.js`, relative to the lxapp root.
    pub entry: String,
}

/// The lxapp's handlers file, when it has one.
pub fn mocks_entry(root: &Path) -> Result<Option<PathBuf>> {
    let dir = root.join(lingxia_control_protocol::mock::MOCKS_DIR);
    let found: Vec<PathBuf> = lingxia_control_protocol::mock::HANDLERS_FILES
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .collect();
    match found.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        _ => bail!("mocks/: found both index.ts and index.js; keep one"),
    }
}

/// Bundle `mocks/index.ts` with the Logic bundler. Its default export must
/// be an object literal whose keys are HTTP targets (`'GET **/x'`), so the
/// complete set of handlers is visible in one place. `None` when the lxapp
/// has no `mocks/index.ts`.
pub fn build_mocks(root: &Path) -> Result<Option<MocksBundle>> {
    let Some(entry) = mocks_entry(root)? else {
        return Ok(None);
    };
    let label = relative_to(&entry, root);
    let source = fs::read_to_string(&entry)
        .with_context(|| format!("Failed to read {}", entry.display()))?;
    let keys = mock_keys(&entry, &source).map_err(|err| anyhow!("{label}: {err}"))?;
    let (source, lines) = bundle_default_export(root, entry)?;
    Ok(Some(MocksBundle {
        source,
        lines,
        keys,
        entry: label,
    }))
}

/// Bundle a plugin's `mocks/grants.ts` as `build_mocks` bundles the handlers: a script whose
/// value is its default export. `None` when it has none.
pub fn build_grants(root: &Path) -> Result<Option<String>> {
    grants_entry(root)?
        .map(|entry| bundle_default_export(root, entry).map(|(source, _)| source))
        .transpose()
}

/// A script whose value is the default export of the module at `entry`, with what it imports,
/// and where its lines come from.
fn bundle_default_export(root: &Path, entry: PathBuf) -> Result<(String, SourceLines)> {
    // A dev session bundles mocks before its first build: the `.lingxia/` projects the
    // tsconfig references carry the `paths` aliases imports resolve through.
    if crate::lxapp::page_types::references_generated_projects(root) {
        crate::lxapp::generate_page_types(&Project::discover(root)?)?;
    }
    // Mocks are plain modules: no app or page registration, so the
    // bundler needs only the root.
    let project = &Project {
        root: root.to_path_buf(),
        kind: ProjectKind::LxApp,
        framework: crate::lxapp::ProjectFramework::Html,
        output_dir: root.join("dist"),
        pages: Vec::new(),
        page_names: Vec::new(),
        logic_entry: None,
        plugin_id: None,
        package_name: None,
        version: String::new(),
    };
    let mut bundler = LogicBundler::new(project);
    bundler.map_lines = true;
    let module_var = bundler.add_entry(entry, ModuleRole::Mocks)?;
    let mut output = String::from("(function() {\n\n");
    let mut lines = SourceLines::default();
    for module in bundler.modules {
        let first = output.matches('\n').count() as u32;
        let source = lines.sources.len() as u32;
        lines.points.extend(
            module
                .points
                .iter()
                .map(|[line, column, from]| [first + line, *column, source, *from]),
        );
        lines.sources.push(module.label);
        output.push_str(&module.rendered);
        output.push('\n');
    }
    output.push_str(&format!(
        "return {};\n}})();\n",
        module_export_access_expr(&module_var, "default")
    ));
    Ok((output, lines))
}

/// A module's default export as written, through `satisfies`/`as` and a same-file
/// `export default name` of a `const name = …`.
fn default_export_value<'a>(program: &'a oxc_ast::ast::Program<'a>) -> Option<&'a Expression<'a>> {
    let expression = program
        .body
        .iter()
        .find_map(|statement| match statement {
            Statement::ExportDefaultDeclaration(export) => Some(&export.declaration),
            _ => None,
        })?
        .as_expression()
        .map(unwrap_expression)?;
    Some(resolve_const(program, expression))
}

/// `expression`, or for an identifier the initializer of its top-level `const`; an identifier
/// with none stays as it is.
fn resolve_const<'a>(
    program: &'a oxc_ast::ast::Program<'a>,
    expression: &'a Expression<'a>,
) -> &'a Expression<'a> {
    let Expression::Identifier(identifier) = expression else {
        return expression;
    };
    program
        .body
        .iter()
        .find_map(|statement| {
            let declaration = match statement {
                Statement::VariableDeclaration(declaration) => declaration,
                Statement::ExportDeclaration(export) => match &export.declaration {
                    Declaration::VariableDeclaration(declaration) => declaration,
                    _ => return None,
                },
                _ => return None,
            };
            declaration.declarations.iter().find_map(|declarator| {
                match (&declarator.id, &declarator.init) {
                    (oxc_ast::ast::BindingPattern::BindingIdentifier(id), Some(init))
                        if id.name == identifier.name =>
                    {
                        Some(unwrap_expression(init))
                    }
                    _ => None,
                }
            })
        })
        .unwrap_or(expression)
}

/// Parse a module for a shape check; a parse error names the file.
fn with_program<T>(
    path: &Path,
    check: impl for<'a> FnOnce(&'a oxc_ast::ast::Program<'a>) -> Result<T>,
) -> Result<T> {
    let source =
        fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?;
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).map_err(|_| anyhow!("unsupported file type"))?;
    let parsed = Parser::new(&allocator, &source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        bail!("{}", parse_errors(&source, &parsed));
    }
    check(&parsed.program)
}

/// The static keys of an object literal, in order; spreads and computed keys are skipped.
fn object_keys(object: &oxc_ast::ast::ObjectExpression<'_>) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for property in &object.properties {
        let key = match property {
            ObjectPropertyKind::ObjectProperty(property) if !property.key.is_computed() => {
                &property.key
            }
            ObjectPropertyKind::MethodProperty(method) if !method.key.is_computed() => &method.key,
            _ => continue,
        };
        if let Some(name) = key
            .static_name()
            .and_then(|n| n.as_str().map(str::to_owned))
            && !keys.contains(&name)
        {
            keys.push(name);
        }
    }
    keys
}

/// The member names a plugin's `lxplugin.ts` exports: the keys of
/// `export default definePlugin({ … })`, or of the `const` object it names. Spread members are
/// not listed. A shape it cannot read lists none and warns: the playground still runs.
pub fn plugin_exports(root: &Path) -> Result<Vec<String>> {
    let Some(entry) = discover_plugin_logic(root)? else {
        return Ok(Vec::new());
    };
    let read = with_program(&entry, |program| {
        let object = default_export_value(program).and_then(|value| {
            let value = match value {
                Expression::CallExpression(call) => call
                    .arguments
                    .first()
                    .and_then(|argument| argument.as_expression())
                    .map(|argument| resolve_const(program, unwrap_expression(argument)))?,
                other => other,
            };
            match value {
                Expression::ObjectExpression(object) => Some(object_keys(object)),
                _ => None,
            }
        });
        object.ok_or_else(|| {
            anyhow!(
                "exports are listed from definePlugin({{ name() {{ … }} }}) or a const object; \
                 the playground lists none"
            )
        })
    });
    Ok(read.unwrap_or_else(|err| {
        use colored::Colorize;
        eprintln!(
            "{} {}: {err}",
            "warning:".yellow(),
            relative_to(&entry, root)
        );
        Vec::new()
    }))
}

/// A plugin's `mocks/grants.ts` (or `.js`): what a host grants it, for the dev playground only.
pub fn grants_entry(root: &Path) -> Result<Option<PathBuf>> {
    let dir = root.join(lingxia_control_protocol::mock::MOCKS_DIR);
    let found: Vec<PathBuf> = ["grants.ts", "grants.js"]
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .collect();
    match found.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        _ => bail!("mocks/: found both grants.ts and grants.js; keep one"),
    }
}

/// The `lx` members `mocks/grants.ts` grants (`auth`, `device`, …), in order; `{}` grants none.
/// Its default export must be an object literal, so what the playground stands in for is visible
/// in one place.
pub fn grants_keys(root: &Path, entry: &Path) -> Result<Vec<String>> {
    let label = relative_to(entry, root);
    with_program(entry, |program| {
        let shape = "the default export must be the lx members the host grants: \
                     export default { auth: { account: { async session() { … } } } }";
        let Some(Expression::ObjectExpression(object)) = default_export_value(program) else {
            bail!("{shape}");
        };
        if object.properties.iter().any(|property| {
            !matches!(
                property,
                ObjectPropertyKind::ObjectProperty(property) if !property.key.is_computed()
            ) && !matches!(
                property,
                ObjectPropertyKind::MethodProperty(method) if !method.key.is_computed()
            )
        }) {
            bail!("list each lx member under its own key; a spread or computed key hides what is granted");
        }
        Ok(object_keys(object))
    })
    .map_err(|err| anyhow!("{label}: {err}"))
}

/// The handlers object of `defineMocks({ … })`; any other expression as is.
fn unwrap_define_mocks<'a>(expression: &'a Expression<'a>) -> &'a Expression<'a> {
    match expression {
        Expression::CallExpression(call)
            if matches!(&call.callee, Expression::Identifier(callee) if callee.name == "defineMocks")
                && call.arguments.len() == 1 =>
        {
            call.arguments[0]
                .as_expression()
                .map(unwrap_expression)
                .unwrap_or(expression)
        }
        _ => expression,
    }
}

/// The handler keys of a `mocks/index.ts` default export, in order.
fn mock_keys(path: &Path, source: &str) -> Result<Vec<String>> {
    use lingxia_control_protocol::mock::{MockTarget, SCENARIO_ONLY_FIELDS, parse_handler_key};
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).map_err(|_| anyhow!("unsupported file type"))?;
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        bail!("{}", parse_errors(source, &parsed));
    }
    let program = parsed.program;
    let shape = "the default export must be an object of handlers: \
                 export default defineMocks({ 'GET **/path': (req) => ({ json: … }) })";
    let expression = default_export_value(&program).ok_or_else(|| anyhow!("{shape}"))?;
    let Expression::ObjectExpression(object) = unwrap_define_mocks(expression) else {
        bail!("{shape}");
    };
    let mut keys: Vec<String> = Vec::new();
    for property in &object.properties {
        let (prop_key, prop_value) = match property {
            ObjectPropertyKind::ObjectProperty(property) => (&property.key, Some(&property.value)),
            ObjectPropertyKind::MethodProperty(method) => (&method.key, None),
            ObjectPropertyKind::SpreadProperty(_) => {
                bail!(
                    "list every handler in the default export under its own 'METHOD url-glob' or \
                     'native route' key; a spread (...) hides which calls it answers"
                );
            }
        };
        let key = match prop_key {
            PropertyKey::StaticStringLiteral(literal) => literal
                .value
                .as_str()
                .ok_or_else(|| anyhow!("a handler key must be valid UTF-8"))?
                .to_string(),
            PropertyKey::StaticIdentifier(identifier) => identifier.name.as_str().to_string(),
            _ => bail!(
                "a handler key must be a 'METHOD url-glob' or 'native route' string, like \
                 'GET **/devices/*'; a computed key hides which calls it answers"
            ),
        };
        let target = parse_handler_key(&key).map_err(|err| anyhow!("{err}"))?;
        if keys.contains(&key) {
            bail!("'{key}' is listed twice");
        }
        // A native answer is the route's result, whose fields are its own.
        if let (MockTarget::Http { .. }, Some(Expression::ObjectExpression(answer))) =
            (&target, prop_value.map(unwrap_expression))
        {
            for field in &answer.properties {
                if let ObjectPropertyKind::ObjectProperty(field) = field
                    && let Some(name) = field.key.static_name()
                    && let Some(name_str) = name.as_str()
                    && SCENARIO_ONLY_FIELDS.contains(&name_str)
                {
                    bail!(
                        "'{key}': '{name_str}' is a scenario field; a handler returns one answer per \
                         call"
                    );
                }
            }
        }
        keys.push(key);
    }
    Ok(keys)
}

/// The error for product code that imports `mocks/`.
fn mocks_import_error(importer: &str, imported: &str) -> anyhow::Error {
    anyhow!(
        "Logic build failed: {importer} imports from mocks/ ({imported}). Product code never \
         imports mocks; the app calls fetch and mocks/index.ts answers it in dev."
    )
}

#[derive(Debug, Clone)]
struct ImportBinding {
    imported: Option<String>,
    local: String,
    namespace: bool,
    type_only: bool,
}

#[derive(Debug, Clone)]
struct ImportRecord {
    statement_span: oxc_span::Span,
    resolved_local: Option<PathBuf>,
    bindings: Vec<ImportBinding>,
}

#[derive(Debug, Clone)]
struct ExportDependencyRecord {
    statement_span: oxc_span::Span,
    resolved_local: Option<PathBuf>,
    export_all: bool,
}

#[derive(Debug, Clone)]
struct ModuleArtifact {
    /// The file, relative to the project root.
    label: String,
    rendered: String,
    /// `[line, column, source line]` of `rendered`, 0-based; empty unless the bundler maps lines.
    points: Vec<[u32; 3]>,
}

struct LogicBundler<'a> {
    project: &'a Project,
    modules: Vec<ModuleArtifact>,
    module_vars: HashMap<PathBuf, String>,
    visiting: HashSet<PathBuf>,
    view_only: Vec<String>,
    map_lines: bool,
    warnings: Vec<String>,
}

impl<'a> LogicBundler<'a> {
    fn new(project: &'a Project) -> Self {
        Self {
            project,
            modules: Vec::new(),
            module_vars: HashMap::new(),
            visiting: HashSet::new(),
            view_only: Vec::new(),
            map_lines: false,
            warnings: Vec::new(),
        }
    }

    fn add_entry(&mut self, path: PathBuf, role: ModuleRole) -> Result<String> {
        self.compile_module(path, role)
    }

    /// A page without Logic still gets a service once the lxapp has Logic, so it
    /// registers an empty definition: no data, no actions.
    fn add_view_only_page(&mut self, page_path: &str) -> Result<()> {
        self.view_only.push(format!(
            "globalThis.__registerDefinedPage({}, Object.defineProperty({{}}, Symbol.for(\"lingxia.page\"), {{ value: true }}));\n",
            json_string_literal(&page_registration_path(self.project, page_path)?)
        ));
        Ok(())
    }

    fn render_bundle(self, release: bool) -> Result<String> {
        let mut output = String::from("(function() {\n");
        if self.project.kind == ProjectKind::LxPlugin {
            output.push_str("const __lx_scope__ = lx;\n");
        }
        output.push('\n');
        for module in self.modules {
            output.push_str(&module.rendered);
            output.push('\n');
        }
        for registration in self.view_only {
            output.push_str(&registration);
        }
        output.push_str("})();\n");
        if release {
            crate::lxapp::hardening::harden_logic_bundle(&output)
        } else {
            Ok(output)
        }
    }

    fn compile_module(&mut self, path: PathBuf, role: ModuleRole) -> Result<String> {
        let path = normalize_path(&path)?;
        if let Some(module_var) = self.module_vars.get(&path) {
            return Ok(module_var.clone());
        }
        if !self.visiting.insert(path.clone()) {
            return Err(anyhow!(
                "Circular logic import detected at {}",
                path.display()
            ));
        }

        let source = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read logic module {}", path.display()))?;
        let source_type = SourceType::from_path(&path)
            .map_err(|_| anyhow!("Unsupported logic file {}", path.display()))?;
        let allocator = Allocator::default();
        let parse_result = Parser::new(&allocator, &source, source_type).parse();
        if !parse_result.diagnostics.is_empty() {
            bail!(
                "Failed to parse logic module {}: {}",
                path.display(),
                format_diagnostics(&parse_result.diagnostics)
            );
        }
        let program = parse_result.program;
        let project_root =
            normalize_path(&self.project.root).unwrap_or_else(|_| self.project.root.clone());
        if path.starts_with(&project_root)
            && !path
                .components()
                .any(|part| part.as_os_str() == "node_modules")
        {
            if let Some(line) = unimported_lx_line(&program, &source) {
                bail!(
                    "{}:{line}: `lx` is not imported; add `import {{ lx }} from '@lingxia/logic'`",
                    relative_to(&path, &project_root)
                );
            }
            if let Some(line) = awaited_page_handle_line(&program, &source) {
                bail!(
                    "{}:{line}: `await lx.nav.open({{ page }})` waits for nothing: `lx.nav.open` \
                     returns a handle at once. Await `.opened` or `.result`, or use \
                     `await lx.nav.go({{ page }})` for plain navigation",
                    relative_to(&path, &project_root)
                );
            }
            if self.project.kind == ProjectKind::LxPlugin
                && let Some((line, expr_name)) = forbidden_plugin_global_lx(&program, &source)
            {
                bail!(
                    "{}:{line}: `{expr_name}` is forbidden in a plugin; use `import {{ lx }} from '@lingxia/logic'` so calls run in the plugin's isolated scope",
                    relative_to(&path, &project_root)
                );
            }
        }
        if normalize_path(&native_client_path(&self.project.root))
            .ok()
            .as_deref()
            != Some(path.as_path())
            && let Some(line) = native_bridge_line(&program, &source)
        {
            bail!(
                "{}:{line}: `{NATIVE_BRIDGE_GLOBAL}` is the runtime's private native bridge; \
                 call routes through `page.native` or `import {{ native }} from '@lingxia/native'`",
                relative_to(
                    &path,
                    &normalize_path(&self.project.root)
                        .unwrap_or_else(|_| self.project.root.clone())
                )
            );
        }

        let imports = collect_imports(&program, &source, &path, self.project.root.as_path())?;
        let export_dependencies =
            collect_export_dependencies(&program, &path, self.project.root.as_path())?;
        let mut dependency_vars = BTreeMap::new();
        // Mocks never ship: nothing outside `mocks/` may import from it.
        let mocks_dir = normalize_path(&self.project.root)
            .unwrap_or_else(|_| self.project.root.clone())
            .join(lingxia_control_protocol::mock::MOCKS_DIR);
        let root = normalize_path(&self.project.root).unwrap_or_else(|_| self.project.root.clone());
        for local_path in
            dependency_paths_in_source_order(&program, &imports, &export_dependencies)?
        {
            if local_path.starts_with(&mocks_dir) && !path.starts_with(&mocks_dir) {
                return Err(mocks_import_error(
                    &relative_to(&path, &root),
                    &relative_to(&local_path, &root),
                ));
            }
            let module_var = self.compile_module(local_path.clone(), ModuleRole::Plain)?;
            dependency_vars.insert(local_path, module_var);
        }

        let rewritten = rewrite_module_source(
            self.project,
            &program,
            &source,
            &path,
            &role,
            &imports,
            &export_dependencies,
            &dependency_vars,
        )?;
        let source_lines = self.map_lines.then(|| source.lines().count());
        let label = relative_to(&path, &project_root);
        let (transpiled, mut points) =
            transpile_module(&path, &rewritten, source_lines, &label, &mut self.warnings)?;

        let module_var = format!("__lx_mod_{}", self.modules.len());
        // The module body goes in as transpiled, not re-indented: a line-based
        // indent also shifts every continuation line of a multi-line template
        // literal, which changes the string the program sees.
        let header = format!("//#region {label}\nconst {module_var} = (() => {{\n");
        for point in &mut points {
            point[0] += header.matches('\n').count() as u32;
        }
        let rendered = format!(
            "{header}{}\n  return __lx_module_exports;\n}})();\n//#endregion",
            transpiled.trim_end_matches('\n')
        );
        self.module_vars.insert(path.clone(), module_var.clone());
        self.modules.push(ModuleArtifact {
            label,
            rendered,
            points,
        });
        self.visiting.remove(&path);
        Ok(module_var)
    }
}

fn dependency_paths_in_source_order(
    program: &oxc_ast::ast::Program<'_>,
    imports: &[ImportRecord],
    export_dependencies: &[ExportDependencyRecord],
) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for statement in &program.body {
        let path = match statement {
            Statement::ImportDeclaration(declaration) => imports
                .iter()
                .find(|record| record.statement_span == declaration.span)
                .ok_or_else(|| anyhow!("Internal import bookkeeping mismatch"))?
                .resolved_local
                .as_ref(),
            Statement::ExportFromDeclaration(declaration) => export_dependencies
                .iter()
                .find(|record| record.statement_span == declaration.span)
                .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?
                .resolved_local
                .as_ref(),
            Statement::ExportAllDeclaration(declaration) => export_dependencies
                .iter()
                .find(|record| record.statement_span == declaration.span)
                .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?
                .resolved_local
                .as_ref(),
            _ => None,
        };
        if let Some(path) = path
            && seen.insert(path.clone())
        {
            paths.push(path.clone());
        }
    }
    Ok(paths)
}

fn discover_app_logic(project_root: &Path) -> Result<Option<PathBuf>> {
    let ts_path = project_root.join("lxapp.ts");
    let js_path = project_root.join("lxapp.js");
    match (ts_path.exists(), js_path.exists()) {
        (true, true) => Err(anyhow!(
            "Logic layer conflict: found both lxapp.ts and lxapp.js"
        )),
        (true, false) => Ok(Some(ts_path)),
        (false, true) => Ok(Some(js_path)),
        (false, false) => Ok(None),
    }
}

pub(crate) fn discover_plugin_logic(project_root: &Path) -> Result<Option<PathBuf>> {
    let ts_path = project_root.join("lxplugin.ts");
    let js_path = project_root.join("lxplugin.js");
    match (ts_path.exists(), js_path.exists()) {
        (true, true) => Err(anyhow!(
            "Logic layer conflict: found both lxplugin.ts and lxplugin.js"
        )),
        (true, false) => Ok(Some(ts_path)),
        (false, true) => Ok(Some(js_path)),
        (false, false) => Ok(None),
    }
}

/// `(module, compiled page path)` for each page with Logic, then the compiled
/// paths of the pages without it.
type PageLogicEntries = (Vec<(PathBuf, String)>, Vec<String>);

fn discover_page_logic_entries(project: &Project) -> Result<PageLogicEntries> {
    let mut entries = Vec::new();
    let mut view_only = Vec::new();
    for page_path in &project.pages {
        let without_ext = PathBuf::from(crate::lxapp::framework::page_base(page_path));
        let ts_path = project.root.join(&without_ext).with_extension("ts");
        let js_path = project.root.join(&without_ext).with_extension("js");
        match (ts_path.exists(), js_path.exists()) {
            (true, true) => {
                return Err(anyhow!(
                    "Logic layer conflict for {page_path}: found both .ts and .js"
                ));
            }
            (true, false) => entries.push((
                ts_path,
                crate::lxapp::framework::compiled_page_path(&project.root, page_path),
            )),
            (false, true) => entries.push((
                js_path,
                crate::lxapp::framework::compiled_page_path(&project.root, page_path),
            )),
            (false, false) => view_only.push(crate::lxapp::framework::compiled_page_path(
                &project.root,
                page_path,
            )),
        }
    }
    Ok((entries, view_only))
}

fn collect_imports(
    program: &oxc_ast::ast::Program<'_>,
    _source: &str,
    module_path: &Path,
    project_root: &Path,
) -> Result<Vec<ImportRecord>> {
    let mut imports = Vec::new();
    for statement in &program.body {
        let Statement::ImportDeclaration(import_decl) = statement else {
            continue;
        };

        let import_source = import_decl
            .source
            .value
            .as_str()
            .ok_or_else(|| {
                anyhow!(
                    "Unsupported non-UTF-8 import source in {}",
                    module_path.display()
                )
            })?
            .to_string();
        let bindings = import_decl
            .specifiers
            .as_ref()
            .map(|specifiers| {
                specifiers
                    .iter()
                    .map(|specifier| match specifier {
                        ImportDeclarationSpecifier::ImportSpecifier(spec) => Ok(ImportBinding {
                            imported: Some(module_export_name(&spec.imported).ok_or_else(
                                || anyhow!("Unsupported import name in {}", module_path.display()),
                            )?),
                            local: spec.local.name.as_str().to_string(),
                            namespace: false,
                            type_only: import_decl.import_kind == ImportOrExportKind::Type
                                || spec.import_kind == ImportOrExportKind::Type,
                        }),
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(spec) => {
                            Ok(ImportBinding {
                                imported: Some("default".to_string()),
                                local: spec.local.name.as_str().to_string(),
                                namespace: false,
                                type_only: import_decl.import_kind == ImportOrExportKind::Type,
                            })
                        }
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(spec) => {
                            Ok(ImportBinding {
                                imported: None,
                                local: spec.local.name.as_str().to_string(),
                                namespace: true,
                                type_only: import_decl.import_kind == ImportOrExportKind::Type,
                            })
                        }
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();

        let side_effect_only = import_decl
            .specifiers
            .as_ref()
            .is_none_or(|specifiers| specifiers.is_empty());
        let has_runtime_bindings = bindings.iter().any(|binding| !binding.type_only);
        let resolved_local = if import_decl.import_kind == ImportOrExportKind::Type
            || (!has_runtime_bindings && !side_effect_only)
        {
            None
        } else if is_local_specifier(&import_source) {
            Some(resolve_local_import(
                module_path,
                &import_source,
                project_root,
            )?)
        } else {
            Some(resolve_bare_import(
                module_path,
                &import_source,
                project_root,
            )?)
        };

        imports.push(ImportRecord {
            statement_span: import_decl.span,
            resolved_local,
            bindings,
        });
    }
    Ok(imports)
}

fn collect_export_dependencies(
    program: &oxc_ast::ast::Program<'_>,
    module_path: &Path,
    project_root: &Path,
) -> Result<Vec<ExportDependencyRecord>> {
    let mut exports = Vec::new();
    for statement in &program.body {
        match statement {
            // `export { a }` and `export const a = 1` name no module, so only
            // the `from` forms below carry a dependency to record.
            Statement::ExportFromDeclaration(export_decl) => {
                let has_runtime_specifiers = export_decl.export_kind != ImportOrExportKind::Type
                    && export_decl
                        .specifiers
                        .iter()
                        .any(|specifier| specifier.export_kind != ImportOrExportKind::Type);
                let resolved_local = if has_runtime_specifiers {
                    let source = export_decl.source.value.as_str().ok_or_else(|| {
                        anyhow!(
                            "Unsupported non-UTF-8 export source in {}",
                            module_path.display()
                        )
                    })?;
                    Some(resolve_import_specifier(module_path, source, project_root)?)
                } else {
                    None
                };
                exports.push(ExportDependencyRecord {
                    statement_span: export_decl.span,
                    resolved_local,
                    export_all: false,
                });
            }
            Statement::ExportAllDeclaration(export_decl) => {
                let resolved_local = if export_decl.export_kind == ImportOrExportKind::Type {
                    None
                } else {
                    let source = export_decl.source.value.as_str().ok_or_else(|| {
                        anyhow!(
                            "Unsupported non-UTF-8 export source in {}",
                            module_path.display()
                        )
                    })?;
                    Some(resolve_import_specifier(module_path, source, project_root)?)
                };
                exports.push(ExportDependencyRecord {
                    statement_span: export_decl.span,
                    resolved_local,
                    export_all: export_decl.exported.is_none(),
                });
            }
            _ => {}
        }
    }
    Ok(exports)
}

/// The module's source with its imports and exports turned into plain statements. Every line
/// kept from the source stays on its own line number.
fn rewrite_module_source(
    project: &Project,
    program: &oxc_ast::ast::Program<'_>,
    source: &str,
    module_path: &Path,
    role: &ModuleRole,
    imports: &[ImportRecord],
    export_dependencies: &[ExportDependencyRecord],
    dependency_vars: &BTreeMap<PathBuf, String>,
) -> Result<String> {
    let mut output = String::new();
    let mut cursor = 0usize;
    let mut exports = Vec::<(String, String)>::new();
    let mut star_exports = Vec::<String>::new();

    for statement in &program.body {
        let span = statement.span();
        let start = span.start as usize;
        let end = span.end as usize;
        output.push_str(&source[cursor..start]);
        let lines = |text: &str| text.matches('\n').count();
        let written = output.len();
        // `export default` may end its line before the code that stays.
        let kept = match statement {
            Statement::ExportDeclaration(export) => export.declaration.span().start as usize,
            Statement::ExportDefaultDeclaration(export) => export.declaration.span().start as usize,
            _ => start,
        };
        // A decorator stands before `export`.
        output.push_str(&"\n".repeat(source.get(start..kept).map_or(0, lines)));

        match statement {
            Statement::ImportDeclaration(import_decl) => {
                let import = imports
                    .iter()
                    .find(|record| record.statement_span == import_decl.span)
                    .ok_or_else(|| anyhow!("Internal import bookkeeping mismatch"))?;
                output.push_str(&render_import_stub(import, dependency_vars)?);
            }
            Statement::ExportFromDeclaration(export_decl) => {
                if export_decl.export_kind != ImportOrExportKind::Type {
                    let export = export_dependencies
                        .iter()
                        .find(|record| record.statement_span == export_decl.span)
                        .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?;
                    if let Some(local_path) = &export.resolved_local {
                        let module_var = dependency_vars.get(local_path).ok_or_else(|| {
                            anyhow!("Missing dependency module for {}", local_path.display())
                        })?;
                        for specifier in &export_decl.specifiers {
                            if specifier.export_kind == ImportOrExportKind::Type {
                                continue;
                            }
                            let exported =
                                module_export_name(&specifier.exported).ok_or_else(|| {
                                    anyhow!(
                                        "Unsupported exported name in {}",
                                        module_path.display()
                                    )
                                })?;
                            let local = module_export_name(&specifier.local).ok_or_else(|| {
                                anyhow!(
                                    "Unsupported local export name in {}",
                                    module_path.display()
                                )
                            })?;
                            exports.push((exported, module_export_access_expr(module_var, &local)));
                        }
                    }
                }
            }
            Statement::ExportDeclaration(export_decl) => {
                let declaration = &export_decl.declaration;
                output.push_str(slice(source, declaration.span())?);
                collect_exports_from_declaration(declaration, &mut exports)?;
            }
            Statement::ExportNamedDeclaration(export_decl) => {
                for specifier in &export_decl.specifiers {
                    if export_decl.export_kind == ImportOrExportKind::Type
                        || specifier.export_kind == ImportOrExportKind::Type
                    {
                        continue;
                    }
                    // `export { T }` of a type-only import has no runtime value.
                    let local = module_export_name(&specifier.local);
                    if imports.iter().any(|import| {
                        import.bindings.iter().any(|binding| {
                            binding.type_only && Some(&binding.local) == local.as_ref()
                        })
                    }) {
                        continue;
                    }
                    exports.push((
                        module_export_name(&specifier.exported).ok_or_else(|| {
                            anyhow!("Unsupported exported name in {}", module_path.display())
                        })?,
                        module_export_name(&specifier.local).ok_or_else(|| {
                            anyhow!("Unsupported local export name in {}", module_path.display())
                        })?,
                    ));
                }
            }
            Statement::ExportAllDeclaration(export_all) => {
                if export_all.export_kind != ImportOrExportKind::Type {
                    let export = export_dependencies
                        .iter()
                        .find(|record| record.statement_span == export_all.span)
                        .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?;
                    if let Some(local_path) = &export.resolved_local {
                        let module_var = dependency_vars.get(local_path).ok_or_else(|| {
                            anyhow!("Missing dependency module for {}", local_path.display())
                        })?;
                        if export.export_all {
                            star_exports.push(module_var.clone());
                        } else if let Some(exported) = &export_all.exported {
                            exports.push((
                                module_export_name(exported).ok_or_else(|| {
                                    anyhow!(
                                        "Unsupported exported name in {}",
                                        module_path.display()
                                    )
                                })?,
                                module_var.clone(),
                            ));
                        }
                    }
                }
            }
            Statement::ExportDefaultDeclaration(export_default) => {
                if let Some(expression) = export_default.declaration.as_expression() {
                    refuse_app_in_plugin(expression, role)?;
                }
                if matches!(role, ModuleRole::App)
                    && !may_be_defined_app(&export_default.declaration)
                {
                    bail!(
                        "lxapp.ts must default-export defineApp({{ onLaunch }}) from '@lingxia/logic'"
                    );
                }
                let (replacement, export_name) =
                    rewrite_export_default(source, &export_default.declaration)?;
                output.push_str(&replacement);
                exports.push(("default".to_string(), export_name));
            }
            Statement::ExpressionStatement(expr_stmt) => {
                refuse_app_in_plugin(&expr_stmt.expression, role)?;
                output.push_str(slice(source, span)?);
            }
            _ => {
                output.push_str(slice(source, span)?);
            }
        }

        let dropped = lines(slice(source, span)?).saturating_sub(lines(&output[written..]));
        output.push_str(&"\n".repeat(dropped));
        cursor = end;
    }

    output.push_str(&source[cursor..]);
    output.push_str(
        "\nconst __lx_module_exports = {};\nconst __lx_star_export_names = new Set();\nconst __lx_ambiguous_star_exports = new Set();\n",
    );
    for module_var in &star_exports {
        output.push_str(&format!(
            "for (const __lx_export_name of Object.keys({module_var})) {{\n  if (__lx_export_name === \"default\") continue;\n  if (__lx_ambiguous_star_exports.has(__lx_export_name)) continue;\n  if (__lx_star_export_names.has(__lx_export_name)) {{\n    __lx_ambiguous_star_exports.add(__lx_export_name);\n    delete __lx_module_exports[__lx_export_name];\n    continue;\n  }}\n  __lx_star_export_names.add(__lx_export_name);\n  __lx_module_exports[__lx_export_name] = {module_var}[__lx_export_name];\n}}\n"
        ));
    }
    for (exported, local) in &exports {
        output.push_str(&format!("__lx_module_exports[\"{exported}\"] = {local};\n"));
    }
    // `export default defineApp({ ... })` is the app; `export default definePage({ ... })` is a page.
    if matches!(role, ModuleRole::App) {
        if !exports.iter().any(|(exported, _)| exported == "default") {
            bail!("lxapp.ts must default-export defineApp({{ onLaunch }}) from '@lingxia/logic'");
        }
        output.push_str("globalThis.__registerDefinedApp(__lx_module_exports[\"default\"]);\n");
    }
    if let ModuleRole::Page { page_path } = role {
        if !exports.iter().any(|(exported, _)| exported == "default") {
            bail!(
                "{page_path}: a page's Logic must `export default definePage({{ data, setup }})` from '@lingxia/logic'"
            );
        }
        output.push_str(&format!(
            "globalThis.__registerDefinedPage({}, __lx_module_exports[\"default\"]);\n",
            json_string_literal(&page_registration_path(project, page_path)?)
        ));
    }
    if matches!(role, ModuleRole::Plugin)
        && exports.iter().any(|(exported, _)| exported == "default")
    {
        output.push_str("registerPlugin(__lx_module_exports[\"default\"]);\n");
    }
    Ok(output)
}

fn render_import_stub(
    import: &ImportRecord,
    dependency_vars: &BTreeMap<PathBuf, String>,
) -> Result<String> {
    let Some(local_path) = &import.resolved_local else {
        return Ok(String::new());
    };
    let module_var = dependency_vars
        .get(local_path)
        .ok_or_else(|| anyhow!("Missing dependency module for {}", local_path.display()))?;

    if import.bindings.is_empty() {
        return Ok(format!("void {module_var};"));
    }

    let mut lines = Vec::new();
    let mut named_parts = Vec::new();
    for binding in &import.bindings {
        if binding.type_only {
            continue;
        }
        if binding.namespace {
            lines.push(format!("const {} = {};", binding.local, module_var));
            continue;
        }
        let imported = binding
            .imported
            .as_deref()
            .ok_or_else(|| anyhow!("Missing imported binding"))?;
        if imported == binding.local {
            named_parts.push(imported.to_string());
        } else {
            named_parts.push(format!("{imported}: {}", binding.local));
        }
    }

    if !named_parts.is_empty() {
        lines.push(format!(
            "const {{ {} }} = {};",
            named_parts.join(", "),
            module_var
        ));
    }

    Ok(lines.join(" "))
}

fn module_export_access_expr(module_var: &str, export_name: &str) -> String {
    format!("{module_var}[{}]", json_string_literal(export_name))
}

fn rewrite_export_default(
    source: &str,
    declaration: &ExportDefaultDeclarationKind<'_>,
) -> Result<(String, String)> {
    match declaration {
        ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
            let name = function
                .id
                .as_ref()
                .map(|id| id.name.as_str().to_string())
                .unwrap_or_else(|| "__lx_default__".to_string());
            let mut text = slice(source, declaration.span())?.to_string();
            if function.id.is_none() {
                text = format!("const {name} = {text};");
            }
            Ok((text, name))
        }
        ExportDefaultDeclarationKind::ClassDeclaration(class) => {
            let name = class
                .id
                .as_ref()
                .map(|id| id.name.as_str().to_string())
                .unwrap_or_else(|| "__lx_default__".to_string());
            let mut text = slice(source, declaration.span())?.to_string();
            if class.id.is_none() {
                text = format!("const {name} = {text};");
            }
            Ok((text, name))
        }
        ExportDefaultDeclarationKind::TSInterfaceDeclaration(_) => {
            Ok((String::new(), "__lx_default__".to_string()))
        }
        _ => {
            let expr = slice(source, declaration.span())?;
            Ok((
                format!("const __lx_default__ = {expr};"),
                "__lx_default__".to_string(),
            ))
        }
    }
}

fn collect_exports_from_declaration(
    declaration: &Declaration<'_>,
    exports: &mut Vec<(String, String)>,
) -> Result<()> {
    match declaration {
        Declaration::FunctionDeclaration(function) => {
            let name = function
                .id
                .as_ref()
                .ok_or_else(|| anyhow!("Anonymous exported function is unsupported"))?
                .name
                .as_str()
                .to_string();
            exports.push((name.clone(), name));
        }
        Declaration::ClassDeclaration(class) => {
            let name = class
                .id
                .as_ref()
                .ok_or_else(|| anyhow!("Anonymous exported class is unsupported"))?
                .name
                .as_str()
                .to_string();
            exports.push((name.clone(), name));
        }
        Declaration::VariableDeclaration(declaration) => {
            let mut names = Vec::new();
            for declarator in &declaration.declarations {
                collect_binding_names(&declarator.id, &mut names);
            }
            for name in names {
                exports.push((name.clone(), name));
            }
        }
        Declaration::TSEnumDeclaration(enum_decl) if !enum_decl.r#const => {
            let name = enum_decl.id.name.as_str().to_string();
            exports.push((name.clone(), name));
        }
        Declaration::TSTypeAliasDeclaration(_)
        | Declaration::TSInterfaceDeclaration(_)
        | Declaration::TSEnumDeclaration(_)
        | Declaration::TSExternalModuleDeclaration(_)
        | Declaration::TSNamespaceDeclaration(_)
        | Declaration::TSGlobalDeclaration(_)
        | Declaration::TSImportEqualsDeclaration(_) => {}
    }
    Ok(())
}

fn collect_binding_names(pattern: &oxc_ast::ast::BindingPattern<'_>, output: &mut Vec<String>) {
    match pattern {
        oxc_ast::ast::BindingPattern::BindingIdentifier(identifier) => {
            output.push(identifier.name.as_str().to_string());
        }
        oxc_ast::ast::BindingPattern::ObjectPattern(pattern) => {
            for property in &pattern.properties {
                collect_binding_names(&property.value, output);
            }
            if let Some(rest) = &pattern.rest {
                collect_binding_names(&rest.argument, output);
            }
        }
        oxc_ast::ast::BindingPattern::ArrayPattern(pattern) => {
            for element in pattern
                .elements
                .iter()
                .filter_map(|element| element.as_binding_pattern())
            {
                collect_binding_names(element, output);
            }
            if let Some(rest) = &pattern.rest {
                collect_binding_names(&rest.argument, output);
            }
        }
        oxc_ast::ast::BindingPattern::AssignmentPattern(pattern) => {
            collect_binding_names(&pattern.left, output);
        }
    }
}

/// A plugin's entry has no `App(`; it default-exports `definePlugin`.
fn refuse_app_in_plugin(expression: &Expression<'_>, role: &ModuleRole) -> Result<()> {
    let Expression::CallExpression(call_expr) = unwrap_expression(expression) else {
        return Ok(());
    };
    let Expression::Identifier(identifier) = unwrap_expression(&call_expr.callee) else {
        return Ok(());
    };
    match identifier.name.as_str() {
        "App" if matches!(role, ModuleRole::Plugin) => bail!(
            "App() is not available in a plugin; export default definePlugin({{ ... }}) from lxplugin.ts"
        ),
        _ => Ok(()),
    }
}

/// The path a page registers under: plugin pages are namespaced by `lxplugin/<plugin_id>/`.
fn page_registration_path(project: &Project, page_path: &str) -> Result<String> {
    Ok(match project.kind {
        ProjectKind::LxApp => page_path.to_string(),
        ProjectKind::LxPlugin => format!(
            "lxplugin/{}/{}",
            project
                .plugin_id
                .as_deref()
                .ok_or_else(|| anyhow!("Missing plugin id"))?,
            page_path
        ),
    })
}

fn module_export_name(name: &ModuleExportName<'_>) -> Option<String> {
    match name {
        ModuleExportName::IdentifierName(identifier) => Some(identifier.name.as_str().to_string()),
        ModuleExportName::IdentifierReference(identifier) => {
            Some(identifier.name.as_str().to_string())
        }
        ModuleExportName::StringLiteral(literal) => literal.value.as_str().map(str::to_owned),
    }
}

/// Whether an app's default export can be `defineApp(...)`. Only a value that is plainly
/// something else fails here; a call or a binding (possibly aliased) is left to the
/// runtime's brand check.
fn may_be_defined_app(declaration: &ExportDefaultDeclarationKind<'_>) -> bool {
    let Some(expression) = declaration.as_expression() else {
        return false;
    };
    !matches!(
        unwrap_expression(expression),
        Expression::ObjectExpression(_)
            | Expression::ArrayExpression(_)
            | Expression::ArrowFunctionExpression(_)
            | Expression::FunctionExpression(_)
            | Expression::ClassExpression(_)
            | Expression::StringLiteral(_)
            | Expression::NumericLiteral(_)
            | Expression::BooleanLiteral(_)
            | Expression::NullLiteral(_)
            | Expression::TemplateLiteral(_)
    )
}

fn unwrap_expression<'a>(expression: &'a Expression<'a>) -> &'a Expression<'a> {
    match expression {
        Expression::ParenthesizedExpression(expr) => unwrap_expression(&expr.expression),
        Expression::TSAsExpression(expr) => unwrap_expression(&expr.expression),
        Expression::TSSatisfiesExpression(expr) => unwrap_expression(&expr.expression),
        Expression::TSTypeAssertion(expr) => unwrap_expression(&expr.expression),
        Expression::TSNonNullExpression(expr) => unwrap_expression(&expr.expression),
        _ => expression,
    }
}

/// The line of the first `lx` that no import or local binding provides: the runtime has a
/// global `lx`, but Logic imports it so a View cannot reach it by mistake.
fn unimported_lx_line(program: &oxc_ast::ast::Program<'_>, source: &str) -> Option<usize> {
    use oxc_ast_visit::Visit;
    struct Uses<'s> {
        scoping: &'s oxc_semantic::Scoping,
        first: Option<u32>,
    }
    impl<'a> Visit<'a> for Uses<'_> {
        fn visit_identifier_reference(&mut self, ident: &oxc_ast::ast::IdentifierReference<'a>) {
            let unresolved = ident
                .reference_id
                .get()
                .is_some_and(|id| self.scoping.get_reference(id).symbol_id().is_none());
            if ident.name == "lx" && unresolved {
                self.first = Some(
                    self.first
                        .map_or(ident.span.start, |f| f.min(ident.span.start)),
                );
            }
        }
    }
    let semantic = SemanticBuilder::new().build(program).semantic;
    let mut uses = Uses {
        scoping: semantic.scoping(),
        first: None,
    };
    uses.visit_program(program);
    let start = uses.first?;
    Some(source[..start as usize].matches('\n').count() + 1)
}

/// The line of the first `await lx.nav.open(…)` call: `lx.nav.open` always returns a handle
/// synchronously, not a promise, so the `await` passes at once.
fn awaited_page_handle_line(program: &oxc_ast::ast::Program<'_>, source: &str) -> Option<usize> {
    use oxc_ast_visit::{Visit, walk};
    fn opens_page(call: &oxc_ast::ast::CallExpression<'_>) -> bool {
        let Expression::StaticMemberExpression(open) = unwrap_expression(&call.callee) else {
            return false;
        };
        let Expression::StaticMemberExpression(nav) = unwrap_expression(&open.object) else {
            return false;
        };
        let names_lx =
            matches!(unwrap_expression(&nav.object), Expression::Identifier(id) if id.name == "lx");
        open.property.name == "open" && nav.property.name == "nav" && names_lx
    }
    struct Awaits {
        first: Option<u32>,
    }
    impl<'a> Visit<'a> for Awaits {
        fn visit_await_expression(&mut self, expr: &oxc_ast::ast::AwaitExpression<'a>) {
            if let Expression::CallExpression(call) = unwrap_expression(&expr.argument)
                && opens_page(call)
            {
                self.first = Some(
                    self.first
                        .map_or(expr.span.start, |f| f.min(expr.span.start)),
                );
            }
            walk::walk_await_expression(self, expr);
        }
    }
    let mut awaits = Awaits { first: None };
    awaits.visit_program(program);
    let start = awaits.first?;
    Some(source[..start as usize].matches('\n').count() + 1)
}

/// The Logic global the generated native client dispatches through; only that client may name it.
const NATIVE_BRIDGE_GLOBAL: &str = "__lingxiaNative";

/// The line of the first reach for the native bridge: the global itself (also when declared
/// ambient), the name as a property or key, or the name as a string
/// (`globalThis["__lingxiaNative"]`). Local bindings and comments are not reaches.
fn native_bridge_line(program: &oxc_ast::ast::Program<'_>, source: &str) -> Option<usize> {
    use oxc_ast_visit::{Visit, walk};
    struct Reaches<'s> {
        scoping: &'s oxc_semantic::Scoping,
        in_global: bool,
        first: Option<u32>,
    }
    impl Reaches<'_> {
        fn hit(&mut self, start: u32) {
            self.first = Some(self.first.map_or(start, |f| f.min(start)));
        }
    }
    impl<'a> Visit<'a> for Reaches<'_> {
        fn visit_identifier_reference(&mut self, ident: &oxc_ast::ast::IdentifierReference<'a>) {
            let global = ident.reference_id.get().is_some_and(|id| {
                self.scoping
                    .get_reference(id)
                    .symbol_id()
                    .is_none_or(|symbol| {
                        self.scoping
                            .symbol_flags(symbol)
                            .contains(oxc_semantic::SymbolFlags::Ambient)
                    })
            });
            if ident.name == NATIVE_BRIDGE_GLOBAL && global {
                self.hit(ident.span.start);
            }
        }
        fn visit_binding_identifier(&mut self, ident: &oxc_ast::ast::BindingIdentifier<'a>) {
            if self.in_global && ident.name == NATIVE_BRIDGE_GLOBAL {
                self.hit(ident.span.start);
            }
        }
        fn visit_ts_global_declaration(&mut self, decl: &oxc_ast::ast::TSGlobalDeclaration<'a>) {
            let outer = std::mem::replace(&mut self.in_global, true);
            walk::walk_ts_global_declaration(self, decl);
            self.in_global = outer;
        }
        fn visit_identifier_name(&mut self, ident: &oxc_ast::ast::IdentifierName<'a>) {
            if ident.name == NATIVE_BRIDGE_GLOBAL {
                self.hit(ident.span.start);
            }
        }
        fn visit_string_literal(&mut self, literal: &oxc_ast::ast::StringLiteral<'a>) {
            if literal.value.as_str() == Some(NATIVE_BRIDGE_GLOBAL) {
                self.hit(literal.span.start);
            }
        }
        fn visit_template_literal(&mut self, literal: &oxc_ast::ast::TemplateLiteral<'a>) {
            let plain = literal.expressions.is_empty()
                && literal
                    .quasis
                    .first()
                    .and_then(|q| q.value.cooked.as_ref())
                    .is_some_and(|cooked| cooked.as_str() == Some(NATIVE_BRIDGE_GLOBAL));
            if plain {
                self.hit(literal.span.start);
            }
            walk::walk_template_literal(self, literal);
        }
    }
    let semantic = SemanticBuilder::new().build(program).semantic;
    let mut reaches = Reaches {
        scoping: semantic.scoping(),
        in_global: false,
        first: None,
    };
    reaches.visit_program(program);
    let start = reaches.first?;
    Some(source[..start as usize].matches('\n').count() + 1)
}

/// Rejects `globalThis.lx`, `window.lx`, and `self.lx` (including bracket notation) in plugins
/// so plugin modules cannot escape their scoped `lx` parameter to reach the host lxapp's `lx`.
fn forbidden_plugin_global_lx(
    program: &oxc_ast::ast::Program<'_>,
    source: &str,
) -> Option<(usize, String)> {
    use oxc_ast_visit::Visit;
    struct GlobalLx<'s> {
        scoping: &'s oxc_semantic::Scoping,
        first: Option<(u32, String)>,
    }
    impl<'s> GlobalLx<'s> {
        fn is_unresolved_global_alias(&self, expr: &Expression<'_>) -> Option<&'static str> {
            let Expression::Identifier(ident) = unwrap_expression(expr) else {
                return None;
            };
            let name = match ident.name.as_str() {
                "globalThis" => "globalThis",
                "window" => "window",
                "self" => "self",
                _ => return None,
            };
            let unresolved = ident
                .reference_id
                .get()
                .is_some_and(|id| self.scoping.get_reference(id).symbol_id().is_none());
            unresolved.then_some(name)
        }
        fn record(&mut self, pos: u32, label: String) {
            if self.first.as_ref().is_none_or(|(prev, _)| pos < *prev) {
                self.first = Some((pos, label));
            }
        }
    }
    impl<'a> Visit<'a> for GlobalLx<'_> {
        fn visit_static_member_expression(
            &mut self,
            expr: &oxc_ast::ast::StaticMemberExpression<'a>,
        ) {
            if expr.property.name == "lx"
                && let Some(root) = self.is_unresolved_global_alias(&expr.object)
            {
                self.record(expr.span.start, format!("{root}.lx"));
            }
            oxc_ast_visit::walk::walk_static_member_expression(self, expr);
        }
        fn visit_computed_member_expression(
            &mut self,
            expr: &oxc_ast::ast::ComputedMemberExpression<'a>,
        ) {
            if let Expression::StringLiteral(lit) = unwrap_expression(&expr.expression)
                && lit.value == "lx"
                && let Some(root) = self.is_unresolved_global_alias(&expr.object)
            {
                self.record(expr.span.start, format!("{root}[\"lx\"]"));
            }
            oxc_ast_visit::walk::walk_computed_member_expression(self, expr);
        }
    }
    let semantic = SemanticBuilder::new().build(program).semantic;
    let mut visitor = GlobalLx {
        scoping: semantic.scoping(),
        first: None,
    };
    visitor.visit_program(program);
    let (start, label) = visitor.first?;
    Some((source[..start as usize].matches('\n').count() + 1, label))
}

/// `source` as plain JavaScript. With `source_lines`, how many lines the file had before its
/// rewrite, also `[line, column, source line]` for what comes from those lines.
fn transpile_module(
    path: &Path,
    source: &str,
    source_lines: Option<usize>,
    label: &str,
    warnings: &mut Vec<String>,
) -> Result<(String, Vec<[u32; 3]>)> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path)
        .map_err(|_| anyhow!("Unsupported logic file {}", path.display()))?;
    let parse_result = Parser::new(&allocator, source, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        bail!(
            "Failed to parse rewritten logic module {}: {}",
            path.display(),
            format_diagnostics(&parse_result.diagnostics)
        );
    }

    let mut program = parse_result.program;
    let semantic = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .with_enum_eval(true)
        .build(&program);
    if !semantic.diagnostics.is_empty() {
        bail!(
            "Semantic analysis failed for {}: {}",
            path.display(),
            format_diagnostics(&semantic.diagnostics)
        );
    }

    let transformer_return = Transformer::new(&allocator, path, &TransformOptions::default())
        .build_with_scoping(semantic.semantic.into_scoping(), &mut program);
    if !transformer_return.diagnostics.is_empty() {
        bail!(
            "Failed to transform {}: {}",
            path.display(),
            format_diagnostics(&transformer_return.diagnostics)
        );
    }

    let mut codegen = Codegen::new();
    codegen = codegen.with_options(CodegenOptions {
        source_map_path: (source_lines.is_some() || source.contains("p{") || source.contains("P{"))
            .then(|| path.to_path_buf()),
        ..CodegenOptions::default()
    });
    let built = codegen.build(&program);
    let (code, remaining) = crate::lxapp::regex_lowering::lower(&built.code, SourceType::cjs())
        .with_context(|| format!("Failed to lower patterns in {}", path.display()))?;
    if !remaining.is_empty() {
        let mut cursor = built.map.as_ref().map(|map| map.lookup_cursor());
        for offset in remaining {
            let before = &built.code[..offset];
            let line = before.matches('\n').count() as u32;
            let column = before.rsplit('\n').next().unwrap().encode_utf16().count() as u32;
            let place = cursor
                .as_mut()
                .and_then(|map| map.lookup_token_approx(line, column))
                .filter(|token| token.get_source_id().is_some())
                .map_or_else(
                    || label.to_owned(),
                    |token| format!("{label}:{}", token.get_src_line() + 1),
                );
            warnings.push(format!("{place}: HarmonyOS cannot run this pattern with \\p{{…}} or \\P{{…}}. Write the pattern directly in the RegExp call."));
        }
    }
    let points = match (&built.map, source_lines) {
        // Lowering a pattern that spans lines may move the lines after it: no place beats a
        // wrong one.
        (Some(map), Some(source_lines)) if built.code.lines().count() == code.lines().count() => {
            // Lowering moves a line's columns, and engines count those of non-ASCII text in
            // bytes or in UTF-16 units.
            let exact: Vec<bool> = built
                .code
                .lines()
                .zip(code.lines())
                .map(|(before, after)| before == after && after.is_ascii())
                .collect();
            line_points(map, source_lines, &exact)
        }
        _ => Vec::new(),
    };
    Ok((code, points))
}

/// The map's tokens where the source line changes, without the lines a rewrite added after the
/// source's own. A line whose columns are not `exact` keeps its first.
fn line_points(
    map: &oxc_sourcemap::SourceMap<'_>,
    source_lines: usize,
    exact: &[bool],
) -> Vec<[u32; 3]> {
    let mut points: Vec<[u32; 3]> = Vec::new();
    for token in map.get_tokens() {
        let (line, from) = (token.get_dst_line(), token.get_src_line());
        if token.get_source_id().is_none() || from as usize >= source_lines {
            continue;
        }
        let exact = exact.get(line as usize).copied().unwrap_or_default();
        if points
            .last()
            .is_none_or(|last| last[0] != line || (exact && last[2] != from))
        {
            points.push([line, token.get_dst_col(), from]);
        }
    }
    points
}

fn resolve_local_import(
    from_module: &Path,
    specifier: &str,
    project_root: &Path,
) -> Result<PathBuf> {
    let base_dir = from_module
        .parent()
        .ok_or_else(|| anyhow!("Missing parent directory for {}", from_module.display()))?;
    let candidate_base = if specifier.starts_with('/') {
        project_root.join(specifier.trim_start_matches('/'))
    } else {
        base_dir.join(specifier)
    };

    for candidate in candidate_candidates(&candidate_base) {
        if candidate.exists() {
            return normalize_path(&candidate);
        }
    }

    Err(anyhow!(
        "Failed to resolve local logic import {:?} from {}",
        specifier,
        from_module.display()
    ))
}

/// The module name the generated Logic native client is imported by.
const NATIVE_CLIENT_SPECIFIER: &str = "@lingxia/native";

fn native_client_path(project_root: &Path) -> PathBuf {
    project_root
        .join(".lingxia")
        .join(lingxia_native_codegen::LOGIC_CLIENT)
}

fn resolve_bare_import(
    from_module: &Path,
    specifier: &str,
    project_root: &Path,
) -> Result<PathBuf> {
    if specifier == NATIVE_CLIENT_SPECIFIER {
        let client = native_client_path(project_root);
        if !client.is_file() {
            bail!(
                "{} imports {specifier}, but this lxapp has no native client: no Rust crate serves it",
                relative_to(from_module, project_root)
            );
        }
        return normalize_path(&client);
    }
    let mut options = ResolveOptions::default()
        .with_condition_names(&["import", "module", "default"])
        .with_builtin_modules(true);
    options.module_type = true;
    options.main_fields = vec!["module".into(), "main".into()];
    options.extensions = vec![
        ".ts".into(),
        ".tsx".into(),
        ".mts".into(),
        ".js".into(),
        ".jsx".into(),
        ".mjs".into(),
        ".json".into(),
    ];
    options.extension_alias = vec![
        (
            ".js".into(),
            vec![
                ".ts".into(),
                ".tsx".into(),
                ".js".into(),
                ".jsx".into(),
                ".mjs".into(),
            ],
        ),
        (
            ".mjs".into(),
            vec![".mts".into(), ".mjs".into(), ".js".into()],
        ),
    ];

    // A runtime import through a tsconfig `paths` alias resolves as the type check resolved it.
    let config_file = project_root.join("tsconfig.json");
    if config_file.is_file() {
        options.tsconfig = Some(TsconfigDiscovery::Manual(TsconfigOptions {
            config_file,
            references: TsconfigReferences::Auto,
        }));
    }

    let resolution = Resolver::new(options)
        .resolve_file(from_module, specifier)
        .map_err(|error| {
            anyhow::anyhow!(unresolved_import(
                from_module,
                specifier,
                project_root,
                &error.to_string()
            ))
        })?;

    if is_commonjs_resolution(&resolution) {
        bail!(
            "Unsupported CommonJS logic import {specifier:?} from {} -> {}. \
The logic bundler inlines modules as ESM, so a CommonJS file would throw on \
`require` at evaluation time and take the whole logic layer down. \
Use an ESM package or ESM entrypoint for logic-layer imports.",
            relative_to(from_module, project_root),
            relative_to(resolution.path(), project_root)
        );
    }

    normalize_path(resolution.path())
}

/// Why a bare Logic import did not resolve: the package is not installed, or it is installed
/// without the file its export names (an unbuilt LingXia source package, or a broken install).
fn unresolved_import(
    from_module: &Path,
    specifier: &str,
    project_root: &Path,
    error: &str,
) -> String {
    let from = relative_to(from_module, project_root);
    let mut parts = specifier.split('/');
    let package = match (parts.next(), parts.next()) {
        (Some(scope), Some(name)) if scope.starts_with('@') => format!("{scope}/{name}"),
        (Some(name), _) => name.to_string(),
        _ => specifier.to_string(),
    };
    let installed = from_module
        .ancestors()
        .map(|dir| dir.join("node_modules").join(&package))
        .find(|dir| dir.join("package.json").is_file());
    let Some(installed) = installed else {
        return format!(
            "{from} imports {specifier:?}, but `{package}` is not installed in {}: add it to \
package.json and run `{}` there",
            project_root.display(),
            crate::npm::install_line(project_root)
        );
    };
    let real = dunce::canonicalize(&installed).unwrap_or(installed);
    let source_workspace = real.parent().filter(|packages| {
        packages.file_name().is_some_and(|name| name == "packages")
            && packages
                .parent()
                .is_some_and(|repo| repo.join("lingxia-sdk").is_dir())
    });
    match source_workspace {
        Some(packages) => format!(
            "{from} imports {specifier:?} from the LingXia source package {}, which is not built \
({error}); run `npm run build --workspace {package}` in {}",
            real.display(),
            packages.display()
        ),
        None => format!(
            "{from} imports {specifier:?}, which `{package}` at {} does not provide ({error}); \
reinstall it, or use a version that exports it",
            real.display()
        ),
    }
}

/// `oxc_resolver` reports a module type only when the extension or the nearest
/// `"type"` field settles it. A `.js` file in a package that declares no
/// `"type"` comes back as `None`, even though Node treats it as CommonJS — that
/// gap is how a CommonJS dependency used to be inlined verbatim, leaving the
/// bundle to throw `require is not defined` at eval time with no build error.
/// Fall back to the source itself there, so packages that ship extensionless
/// ESM keep resolving while real CommonJS is rejected at build time.
fn is_commonjs_resolution(resolution: &oxc_resolver::Resolution) -> bool {
    match resolution.module_type() {
        Some(ModuleType::CommonJs) => true,
        Some(_) => false,
        None => source_looks_commonjs(resolution.path()),
    }
}

fn source_looks_commonjs(path: &Path) -> bool {
    if !matches!(path.extension().and_then(|ext| ext.to_str()), Some("js")) {
        return false;
    }
    let Ok(source) = fs::read_to_string(path) else {
        return false;
    };
    if !source.contains("require(")
        && !source.contains("module.exports")
        && !source.contains("exports.")
    {
        return false;
    }
    let Ok(source_type) = SourceType::from_path(path) else {
        return false;
    };
    let allocator = Allocator::default();
    let parse_result = Parser::new(&allocator, &source, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        return false;
    }
    !parse_result.program.body.iter().any(|statement| {
        matches!(
            statement,
            Statement::ImportDeclaration(_)
                | Statement::ExportAllDeclaration(_)
                | Statement::ExportDeclaration(_)
                | Statement::ExportDefaultDeclaration(_)
                | Statement::ExportNamedDeclaration(_)
                | Statement::ExportFromDeclaration(_)
        )
    })
}

fn resolve_import_specifier(
    from_module: &Path,
    specifier: &str,
    project_root: &Path,
) -> Result<PathBuf> {
    if is_local_specifier(specifier) {
        resolve_local_import(from_module, specifier, project_root)
    } else {
        resolve_bare_import(from_module, specifier, project_root)
    }
}

fn candidate_candidates(base: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if base.extension().is_some() {
        candidates.push(base.to_path_buf());
    } else {
        candidates.push(base.with_extension("ts"));
        candidates.push(base.with_extension("js"));
        candidates.push(base.with_extension("mts"));
        candidates.push(base.with_extension("mjs"));
        candidates.push(base.join("index.ts"));
        candidates.push(base.join("index.js"));
        candidates.push(base.join("index.mts"));
        candidates.push(base.join("index.mjs"));
    }
    candidates
}

fn is_local_specifier(specifier: &str) -> bool {
    specifier.starts_with("./") || specifier.starts_with("../") || specifier.starts_with('/')
}

fn slice(source: &str, span: oxc_span::Span) -> Result<&str> {
    source
        .get(span.start as usize..span.end as usize)
        .ok_or_else(|| anyhow!("Invalid source span"))
}

fn json_string_literal(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

fn relative_to(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn normalize_path(path: &Path) -> Result<PathBuf> {
    let canonical = path
        .canonicalize()
        .with_context(|| format!("Failed to canonicalize {}", path.display()))?;
    Ok(strip_verbatim_prefix(canonical))
}

/// Windows `canonicalize` yields `\\?\D:\…`. That prefix never matches the
/// project root, so diagnostics printed absolute verbatim paths and every
/// module id carried it; keep plain drive paths.
#[cfg(windows)]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path
    }
}

#[cfg(not(windows))]
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

/// `12:5: Unexpected token`, a line for each, for whoever wrote the file.
fn parse_errors(source: &str, parsed: &oxc_parser::ParserReturn<'_>) -> String {
    let mut lines = Vec::new();
    for error in parsed.diagnostics.iter() {
        let at = error.labels.first().and_then(|label| {
            let before = source.get(..label.offset() as usize)?;
            let line = before.matches('\n').count() + 1;
            let column = before.rsplit('\n').next()?.chars().count() + 1;
            Some(format!("{line}:{column}: "))
        });
        lines.push(format!("{}{}", at.unwrap_or_default(), error.message));
    }
    lines.join("\n")
}

fn format_diagnostics<T: std::fmt::Debug>(diagnostics: &[T]) -> String {
    diagnostics
        .iter()
        .map(|error| format!("{error:?}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lxapp::framework::ProjectFramework;
    use crate::lxapp::project::Project;
    use std::fs;
    use tempfile::TempDir;

    fn parse_program<'a>(
        allocator: &'a Allocator,
        path: &Path,
        source: &'a str,
    ) -> oxc_ast::ast::Program<'a> {
        let source_type = SourceType::from_path(path).unwrap();
        let parse_result = Parser::new(allocator, source, source_type).parse();
        assert!(
            parse_result.diagnostics.is_empty(),
            "parse errors: {}",
            format_diagnostics(&parse_result.diagnostics)
        );
        parse_result.program
    }

    fn build_test_bundle(root: &Path, entry: &str) -> String {
        let project = Project {
            root: root.to_path_buf(),
            kind: ProjectKind::LxApp,
            framework: ProjectFramework::Html,
            output_dir: root.join("dist"),
            pages: Vec::new(),
            page_names: Vec::new(),
            logic_entry: Some("logic.js".to_string()),
            plugin_id: None,
            package_name: Some("@test/app".to_string()),
            version: "1.0.0".to_string(),
        };
        let mut bundler = LogicBundler::new(&project);
        bundler
            .add_entry(root.join(entry), ModuleRole::Plain)
            .unwrap();
        bundler.render_bundle(false).unwrap()
    }

    fn test_project(root: &Path) -> Project {
        Project {
            root: root.to_path_buf(),
            kind: ProjectKind::LxApp,
            framework: ProjectFramework::Html,
            output_dir: root.join("dist"),
            pages: Vec::new(),
            page_names: Vec::new(),
            logic_entry: Some("logic.js".to_string()),
            plugin_id: None,
            package_name: Some("@test/app".to_string()),
            version: "1.0.0".to_string(),
        }
    }

    fn write(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn logic_using_lx_without_the_import_names_the_import() {
        let temp = TempDir::new().unwrap();
        let error = page_build_error(temp.path(), "export default {};\n\nlx.nav.back();\n");
        assert!(
            error.contains("pages/home/index.ts:3: `lx` is not imported; add `import { lx } from '@lingxia/logic'`"),
            "{error}"
        );
    }

    #[test]
    fn an_indirect_pattern_warns_at_the_original_module_line() {
        let temp = TempDir::new().unwrap();
        let project = test_project(temp.path());
        write(
            temp.path(),
            "words.ts",
            r#"type Word = string;

const word: Word = '[\\p{L}\\p{N}]+';
export const pattern = new RegExp(`${word}|x`, 'gu');"#,
        );
        let mut bundler = LogicBundler::new(&project);
        bundler
            .add_entry(temp.path().join("words.ts"), ModuleRole::Plain)
            .unwrap();
        assert_eq!(bundler.warnings.len(), 1);
        let warning = &bundler.warnings[0];
        assert!(
            warning.starts_with("words.ts:3:")
                && warning.contains("HarmonyOS")
                && warning.contains("RegExp"),
            "{warning}"
        );
    }

    #[test]
    fn a_logic_module_reaches_the_bundle_without_property_escapes() {
        let temp = TempDir::new().unwrap();
        write(
            temp.path(),
            "words.ts",
            "export const ogham: RegExp = /^\\p{Script=Ogham}+$/u;\nexport const word = (tail: string) => new RegExp(`[\\\\p{Script=Ogham}${tail}]`, 'u');\n",
        );
        let bundle = build_test_bundle(temp.path(), "words.ts");
        assert!(!bundle.contains("p{"), "{bundle}");
        assert!(bundle.contains("/^[\\u{1680}-\\u{169C}]+$/u"), "{bundle}");
        assert!(
            bundle.contains("`[\\\\u{1680}-\\\\u{169C}${tail}]`"),
            "{bundle}"
        );
    }

    #[test]
    fn awaiting_a_pushed_page_names_opened_and_result() {
        let temp = TempDir::new().unwrap();
        let error = page_build_error(
            temp.path(),
            "import { lx } from '@lingxia/logic';\nexport default {};\n\nexport async function f() {\n  await lx.nav.open({ page: 'detail' }, { placement: 'float' });\n}\n",
        );
        assert!(
            error
                .contains("pages/home/index.ts:5: `await lx.nav.open({ page })` waits for nothing"),
            "{error}"
        );
        for fine in [
            "await lx.nav.go({ page: 'detail' });",
            "await lx.nav.open({ page: 'detail' }).opened;",
            "await lx.nav.go({ page: 'detail' }, { replace: true });",
            "await lx.nav.go({ tab: 'home' });",
            "await lx.nav.go({ app: 'other', page: 'chat' });",
            "await lx.nav.go({ page: 'detail' }, options);",
        ] {
            let source = format!(
                "import {{ lx }} from '@lingxia/logic';\nexport async function f(options) {{\n  {fine}\n}}\n"
            );
            let program_source = source.clone();
            let allocator = Allocator::default();
            let program = Parser::new(&allocator, &program_source, SourceType::ts())
                .parse()
                .program;
            assert_eq!(awaited_page_handle_line(&program, &source), None, "{fine}");
        }
    }

    #[test]
    fn logic_reaching_for_the_native_bridge_names_the_generated_client() {
        for reach in [
            "__lingxiaNative.invoke('a.b');",
            "globalThis.__lingxiaNative.invoke('a.b');",
            "globalThis['__lingxiaNative'].invoke('a.b');",
            "globalThis[`__lingxiaNative`].invoke('a.b');",
            "const { __lingxiaNative: bridge } = globalThis;",
            "const present = '__lingxiaNative' in globalThis;",
            "declare const __lingxiaNative: any; __lingxiaNative.invoke('a.b');",
            "declare global { var __lingxiaNative: any }",
        ] {
            let temp = TempDir::new().unwrap();
            let error =
                page_build_error(temp.path(), &format!("export default {{}};\n\n{reach}\n"));
            assert!(
                error.contains("pages/home/index.ts:3: `__lingxiaNative` is the runtime's private native bridge; call routes through `page.native` or `import { native } from '@lingxia/native'`"),
                "{reach}: {error}"
            );
        }
    }

    #[test]
    fn a_local_binding_or_comment_named_like_the_native_bridge_builds() {
        let temp = TempDir::new().unwrap();
        write(
            temp.path(),
            "lxapp.ts",
            "// __lingxiaNative stays private\nconst __lingxiaNative = 1;\nglobalThis.n = __lingxiaNative + 1;\nexport default {};\n",
        );
        build_test_bundle(temp.path(), "lxapp.ts");
    }

    /// The exemption is the generated client's own path, not its contents.
    #[test]
    fn a_copy_of_the_generated_client_outside_its_path_is_refused() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "rust/lib.rs",
            "#[lingxia::native(\"greet.hello\")]\npub async fn hello() -> lingxia::Result<()> { todo!() }\n",
        );
        lingxia_native_codegen::generate_clients(
            &[root.join("rust")],
            &root.join(".lingxia"),
            None,
            lingxia_native_codegen::CallerClass::StandardApp,
        )
        .unwrap();
        let client = fs::read_to_string(
            root.join(".lingxia")
                .join(lingxia_native_codegen::LOGIC_CLIENT),
        )
        .unwrap();
        let error = page_build_error(root, &client);
        assert!(
            error.contains("pages/home/index.ts:") && error.contains("private native bridge"),
            "{error}"
        );
    }

    /// The real `@lingxia/logic` runtime entry, bundled as a project would, run on this host's
    /// engine: the app entry and every page see the one injected `lx`, the app entry first.
    #[test]
    fn imported_lx_is_the_injected_object_in_the_app_entry_and_pages() {
        use crate::lxapp::view::engine::RongJS;
        use rong::{JSEngine, Source};
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "node_modules/@lingxia/logic/package.json",
            include_str!("../../../../packages/lingxia-logic/package.json"),
        );
        write(
            root,
            "node_modules/@lingxia/logic/index.js",
            include_str!("../../../../packages/lingxia-logic/index.js"),
        );
        write(
            root,
            "node_modules/@lingxia/logic/package-text.js",
            include_str!("../../../../packages/lingxia-logic/package-text.js"),
        );
        write(
            root,
            "node_modules/@lingxia/logic/dist/page.js",
            "export function definePage(d) { return d; }\nexport function defineApp(d) { return d; }\n",
        );
        write(
            root,
            "node_modules/@lingxia/logic/dist/error.js",
            "export function isLxError() { return false; }\n",
        );
        write(
            root,
            "node_modules/@lingxia/logic/format.js",
            include_str!("../../../../packages/lingxia-logic/format.js"),
        );
        write(
            root,
            "node_modules/@lingxia/logic/dist/format.js",
            "export function formatter() { return {}; }\n",
        );
        write(
            root,
            "lxapp.ts",
            "import { defineApp, lx } from '@lingxia/logic';\nglobalThis.seen.push(['app', lx]);\nexport default defineApp({});\n",
        );
        write(
            root,
            "pages/home/index.ts",
            "import { definePage, lx } from '@lingxia/logic';\nglobalThis.seen.push(['page', lx]);\nexport default definePage({});\n",
        );
        let project = test_project(root);
        let mut bundler = LogicBundler::new(&project);
        bundler
            .add_entry(root.join("lxapp.ts"), ModuleRole::App)
            .unwrap();
        bundler
            .add_entry(
                root.join("pages/home/index.ts"),
                ModuleRole::Page {
                    page_path: "pages/home/index".to_string(),
                },
            )
            .unwrap();
        let bundle = bundler.render_bundle(false).unwrap();

        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        let prelude = "globalThis.lx = { nav: {} }; globalThis.seen = []; \
                       globalThis.__registerDefinedApp = () => seen.push(['App', null]); \
                       globalThis.__registerDefinedPage = () => seen.push(['register', null]);";
        ctx.eval::<()>(Source::from_bytes(prelude)).unwrap();
        ctx.eval::<()>(Source::from_bytes(bundle)).unwrap();
        let order: String = ctx
            .eval(Source::from_bytes(
                "JSON.stringify(seen.map(([who, value]) => [who, value === null || value === globalThis.lx]))",
            ))
            .unwrap();
        assert_eq!(
            order,
            r#"[["app",true],["App",true],["page",true],["register",true]]"#
        );
    }

    /// A View-only page in an lxapp with Logic registers an empty, branded definition.
    #[test]
    fn a_page_without_logic_registers_an_empty_definition() {
        use crate::lxapp::view::engine::RongJS;
        use rong::{JSEngine, Source};
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "pages/home/index.tsx",
            "export default function Home() {}\n",
        );
        write(
            root,
            "pages/about/index.ts",
            "export default { data: {} };\n",
        );
        let mut project = test_project(root);
        project.pages = vec!["pages/home/index".into(), "pages/about/index".into()];
        let (entries, view_only) = discover_page_logic_entries(&project).unwrap();
        assert_eq!(entries.len(), 1);
        let home = crate::lxapp::framework::compiled_page_path(root, "pages/home/index");
        assert_eq!(view_only, std::slice::from_ref(&home));

        let mut bundler = LogicBundler::new(&project);
        for page_path in &view_only {
            bundler.add_view_only_page(page_path).unwrap();
        }
        let bundle = bundler.render_bundle(false).unwrap();
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        ctx.eval::<()>(Source::from_bytes(
            "globalThis.seen = []; globalThis.__registerDefinedPage = (path, d) => \
             seen.push([path, d[Symbol.for('lingxia.page')] === true, Object.keys(d).length]);",
        ))
        .unwrap();
        ctx.eval::<()>(Source::from_bytes(bundle)).unwrap();
        let seen: String = ctx
            .eval(Source::from_bytes("JSON.stringify(seen)"))
            .unwrap();
        assert_eq!(seen, format!(r#"[["{home}",true,0]]"#));
    }

    #[test]
    fn a_page_module_default_export_is_its_page() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "define.ts",
            "export const definePage = (d: object) => d;
",
        );
        write(
            root,
            "pages/home/index.ts",
            "import { definePage } from '../../define';
             export default definePage({ data: { n: 0 } });
",
        );
        let project = test_project(root);
        let mut bundler = LogicBundler::new(&project);
        bundler
            .add_entry(
                root.join("pages/home/index.ts"),
                ModuleRole::Page {
                    page_path: "pages/home/index".to_string(),
                },
            )
            .unwrap();
        let bundle = bundler.render_bundle(false).unwrap();
        assert!(
            bundle.contains(
                "globalThis.__registerDefinedPage(\"pages/home/index\", __lx_module_exports[\"default\"]);"
            ),
            "{bundle}"
        );
    }

    #[test]
    fn a_page_calling_page_fails_with_the_replacement() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "pages/home/index.ts",
            "Page({ data: {} });
",
        );
        let project = test_project(root);
        let mut bundler = LogicBundler::new(&project);
        let error = bundler
            .add_entry(
                root.join("pages/home/index.ts"),
                ModuleRole::Page {
                    page_path: "pages/home/index".to_string(),
                },
            )
            .and_then(|_| bundler.render_bundle(false))
            .unwrap_err();
        assert!(format!("{error:#}").contains("definePage"), "{error:#}");
    }

    fn page_build_error(root: &Path, source: &str) -> String {
        write(root, "pages/home/index.ts", source);
        let project = test_project(root);
        let mut bundler = LogicBundler::new(&project);
        let error = bundler
            .add_entry(
                root.join("pages/home/index.ts"),
                ModuleRole::Page {
                    page_path: "pages/home/index".to_string(),
                },
            )
            .and_then(|_| bundler.render_bundle(false))
            .unwrap_err();
        format!("{error:#}")
    }

    #[test]
    fn a_page_without_a_default_export_fails_with_the_fix() {
        let temp = TempDir::new().unwrap();
        let error = page_build_error(temp.path(), "export const data = { n: 0 };\n");
        assert!(
            error.contains("pages/home/index") && error.contains("export default definePage"),
            "{error}"
        );
    }

    #[test]
    fn an_app_calling_app_or_missing_default_export_fails_with_the_replacement() {
        for source in [
            "App({ onLaunch() {} });\n",
            "export const x = 1;\n",
            "export default { onLaunch() {} };\n",
            "export default ({ onLaunch() {} }) as const;\n",
            "export default function onLaunch() {}\n",
        ] {
            let temp = TempDir::new().unwrap();
            let root = temp.path();
            write(root, "lxapp.ts", source);
            let project = test_project(root);
            let mut bundler = LogicBundler::new(&project);
            let error = bundler
                .add_entry(root.join("lxapp.ts"), ModuleRole::App)
                .and_then(|_| bundler.render_bundle(false))
                .unwrap_err();
            assert!(
                format!("{error:#}").contains("defineApp({ onLaunch })"),
                "{error:#}"
            );
        }
    }

    /// A binding or a call may still be `defineApp(...)` (aliased or re-exported), so only the
    /// runtime's brand check can refuse it.
    #[test]
    fn an_app_exporting_a_binding_or_call_builds() {
        for source in [
            "const app = globalThis.made;\nexport default app;\n",
            "export default globalThis.make({});\n",
        ] {
            let temp = TempDir::new().unwrap();
            let root = temp.path();
            write(root, "lxapp.ts", source);
            let project = test_project(root);
            let mut bundler = LogicBundler::new(&project);
            bundler
                .add_entry(root.join("lxapp.ts"), ModuleRole::App)
                .unwrap();
            let bundle = bundler.render_bundle(false).unwrap();
            assert!(bundle.contains("__registerDefinedApp"), "{bundle}");
        }
    }

    #[test]
    fn mocks_bundle_to_a_script_whose_value_is_the_default_export() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        assert_eq!(build_mocks(root).unwrap(), None);
        write(
            root,
            "node_modules/@lingxia/logic/package.json",
            include_str!("../../../../packages/lingxia-logic/package.json"),
        );
        write(
            root,
            "node_modules/@lingxia/logic/dist/mocks.js",
            "export function defineMocks(m) { return m; }\n",
        );
        write(
            root,
            "shared/format.ts",
            "export const label = (n: number) => `#${n}`;\n",
        );
        write(
            root,
            "mocks/fixtures.ts",
            "export const DEVICES = [{ id: 'd1' }];\n",
        );
        write(
            root,
            "mocks/index.ts",
            "import { defineMocks } from '@lingxia/logic/mocks';\n\
             import { DEVICES } from './fixtures';\n\
             import { label } from '../shared/format';\n\
             let signedIn = true;\n\
             export default defineMocks({\n\
               'GET **/devices': () => (signedIn ? { json: DEVICES } : { status: 401 }),\n\
               \"DELETE **/sessions/current\": () => { signedIn = false; return { status: 204 }; },\n\
               'GET **/label': { json: label(1) },\n\
             });\n",
        );
        let bundle = build_mocks(root).unwrap().unwrap();
        assert_eq!(bundle.entry, "mocks/index.ts");
        assert_eq!(
            bundle.keys,
            [
                "GET **/devices",
                "DELETE **/sessions/current",
                "GET **/label"
            ]
        );
        assert!(
            bundle.source.starts_with("(function() {"),
            "{}",
            bundle.source
        );
        assert!(
            bundle.source.trim_end().ends_with("[\"default\"];\n})();")
                || bundle.source.contains("[\"default\"];\n})();"),
            "{}",
            bundle.source
        );
        assert!(!bundle.source.contains("satisfies"), "{}", bundle.source);
        assert!(bundle.source.contains("DEVICES"), "{}", bundle.source);
    }

    #[test]
    fn a_mocks_bundle_knows_the_file_and_line_its_code_came_from() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "mocks/fixtures.ts",
            "export const ONE = 1;\nexport const TWO = 2;\n",
        );
        write(
            root,
            "mocks/devices.ts",
            "import {\n  ONE,\n  TWO,\n} from './fixtures';\n\n\
             interface Device {\n  id: string;\n}\n\n\
             export const list = (device: Device) => {\n\
             \x20 if (ONE < TWO) throw new Error('in devices');\n\
             \x20 return device;\n};\n",
        );
        write(
            root,
            "mocks/index.ts",
            "import { list } from './devices';\n\n\
             export default\n{\n\
             \x20 'GET **/devices': () => list({ id: 'd1' }),\n\
             \x20 'GET **/broken': () => {\n\
             \x20   // why\n\
             \x20   throw new Error('in index');\n\
             \x20 },\n};\n",
        );
        let bundle = build_mocks(root).unwrap().unwrap();
        let place = |code: &str| {
            let (line, text) = bundle
                .source
                .lines()
                .enumerate()
                .find(|(_, text)| text.contains(code))
                .unwrap_or_else(|| panic!("no {code} in {}", bundle.source));
            let column = text.find(code).unwrap();
            let stack = format!("    at f (mocks.js:{}:{})", line + 1, column + 1);
            bundle.lines.locate(&stack, "mocks.js")
        };
        assert_eq!(
            place("new Error(\"in devices\")").as_deref(),
            Some("mocks/devices.ts:11")
        );
        assert_eq!(place("list({").as_deref(), Some("mocks/index.ts:5"));
        assert_eq!(
            place("new Error(\"in index\")").as_deref(),
            Some("mocks/index.ts:8")
        );
        // What the bundler added comes from no file.
        assert_eq!(place("return __lx_module_exports"), None);
    }

    #[test]
    fn mocks_resolve_a_paths_alias_before_any_build_generated_the_projects() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "lxapp.json",
            r#"{ "appId": "demo.app", "appName": "Demo", "version": "1.0.0" }"#,
        );
        write(
            root,
            "pages/home/index.tsx",
            "export default function Home() { return null; }\n",
        );
        // A GPU lxapp's tsconfig: the projects it references live in the gitignored `.lingxia/`.
        write(
            root,
            "tsconfig.json",
            r#"{
  "compilerOptions": { "paths": { "@fixtures/*": ["./mocks/fixtures/*"] } },
  "files": [],
  "references": [
    { "path": "./.lingxia/tsconfig.logic.json" },
    { "path": "./.lingxia/tsconfig.view.json" },
    { "path": "./.lingxia/tsconfig.tests.json" }
  ]
}"#,
        );
        write(
            root,
            "mocks/fixtures/devices.ts",
            "export const DEVICES = [{ id: 'd1' }];\n",
        );
        write(
            root,
            "mocks/index.ts",
            "import { DEVICES } from '@fixtures/devices';\n\
             export default { 'GET **/devices': { json: DEVICES } };\n",
        );
        assert!(!root.join(".lingxia").exists());
        let bundle = build_mocks(root).unwrap().unwrap();
        assert_eq!(bundle.keys, ["GET **/devices"]);
        assert!(bundle.source.contains("DEVICES"), "{}", bundle.source);
        assert!(root.join(".lingxia/tsconfig.logic.json").is_file());
    }

    #[test]
    fn mock_keys_must_be_visible_http_targets() {
        let cases = [
            (
                "export default { ...other } ;",
                "a spread (...) hides which calls it answers",
            ),
            (
                "const k = 'GET **/x'; export default { [k]: {} };",
                "a computed key hides which calls it answers",
            ),
            (
                "export default { 'GET/x': {} };",
                "'GET/x' is not a target: a handler key is 'METHOD url-glob'",
            ),
            (
                "export default { 'GET **/x': {}, 'GET **/x': {} };",
                "'GET **/x' is listed twice",
            ),
            (
                "export default { 'GET **/x': { sequence: [] } };",
                "'GET **/x': 'sequence' is a scenario field; a handler returns one answer per call",
            ),
            (
                "export default [];",
                "the default export must be an object of handlers",
            ),
            (
                "export const x = 1;",
                "the default export must be an object of handlers",
            ),
        ];
        for (source, message) in cases {
            let err = mock_keys(Path::new("index.ts"), source)
                .unwrap_err()
                .to_string();
            assert!(err.contains(message), "{source}: {err}");
        }
        assert_eq!(
            mock_keys(
                Path::new("index.ts"),
                "const mocks = defineMocks({ '* **/y': { continue: true } });\nexport default mocks;"
            )
            .unwrap(),
            ["* **/y"]
        );
        assert_eq!(
            mock_keys(
                Path::new("index.ts"),
                "export default { 'native notes.list': [{ match: 1 }], 'native notes.*': () => null };"
            )
            .unwrap(),
            ["native notes.list", "native notes.*"]
        );
    }

    /// A plugin playground's Logic bundles the plugin's `mocks/grants.ts` and what it imports;
    /// the plugin's own build refuses it like any mock.
    #[test]
    fn a_plugin_playground_bundles_the_plugins_grants_and_the_plugin_never_does() {
        let temp = TempDir::new().unwrap();
        let plugin = temp.path();
        write(
            plugin,
            "mocks/fixtures.ts",
            "export const ADA = { id: 'u1', name: 'Ada' };\n",
        );
        write(
            plugin,
            "mocks/grants.ts",
            "import { ADA } from './fixtures';\n\
             export default { auth: { account: { async session() { return { user: ADA }; } } } };\n",
        );
        assert_eq!(
            grants_keys(plugin, &grants_entry(plugin).unwrap().unwrap()).unwrap(),
            ["auth"]
        );
        let host = plugin.join(".lingxia/dev-host");
        write(
            &host,
            "playground/grants.ts",
            "import grants from '../../../mocks/grants';\nexport default grants;\n",
        );
        write(
            &host,
            "lxapp.ts",
            "import grants from './playground/grants';\n\
             globalThis.__LX_SET_PLUGIN_GRANTS__('com.example.pay', grants);\n",
        );
        let bundle = build_test_bundle(&host, "lxapp.ts");
        assert!(
            bundle.contains("name: 'Ada'") || bundle.contains("name: \"Ada\""),
            "{bundle}"
        );
        assert!(bundle.contains("async session()"), "{bundle}");
        assert!(bundle.contains("__LX_SET_PLUGIN_GRANTS__"), "{bundle}");

        write(
            plugin,
            "lxplugin.ts",
            "import grants from './mocks/grants';\nexport default { grants };\n",
        );
        let project = test_project(plugin);
        let err = LogicBundler::new(&project)
            .add_entry(plugin.join("lxplugin.ts"), ModuleRole::Plain)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("lxplugin.ts imports from mocks/ (mocks/grants.ts)"),
            "{err}"
        );
    }

    #[test]
    fn product_code_that_imports_mocks_fails_every_build() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        write(
            root,
            "mocks/fixtures.ts",
            "export const ME = { id: 'me' };\n",
        );
        write(
            root,
            "pages/home/index.ts",
            "import { ME } from '../../mocks/fixtures';\nexport const me = ME;\n",
        );
        let project = test_project(root);
        let mut bundler = LogicBundler::new(&project);
        let err = bundler
            .add_entry(root.join("pages/home/index.ts"), ModuleRole::App)
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "Logic build failed: pages/home/index.ts imports from mocks/ (mocks/fixtures.ts). \
             Product code never imports mocks; the app calls fetch and mocks/index.ts answers it \
             in dev."
        );
        // Through a shared module too.
        write(
            root,
            "shared/me.ts",
            "export { ME } from '../mocks/fixtures';\n",
        );
        write(
            root,
            "lxapp.ts",
            "import { ME } from './shared/me';\nvoid ME;\n",
        );
        let mut bundler = LogicBundler::new(&project);
        let err = bundler
            .add_entry(root.join("lxapp.ts"), ModuleRole::App)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("shared/me.ts imports from mocks/ (mocks/fixtures.ts)"),
            "{err}"
        );
    }

    #[test]
    fn allows_type_only_bare_imports_without_resolution() {
        let temp = TempDir::new().unwrap();
        let module_path = temp.path().join("index.ts");
        fs::write(
            &module_path,
            "import type { PreviewMediaOptions } from '@lingxia/logic';\nconst ok = true;\n",
        )
        .unwrap();
        let source = fs::read_to_string(&module_path).unwrap();
        let allocator = Allocator::default();
        let program = parse_program(&allocator, &module_path, &source);

        let imports = collect_imports(&program, &source, &module_path, temp.path()).unwrap();
        assert_eq!(imports.len(), 1);
        assert!(imports[0].resolved_local.is_none());
        assert!(imports[0].bindings.iter().all(|binding| binding.type_only));
    }

    #[test]
    fn a_paths_alias_resolves_through_the_project_reference_that_includes_the_file() {
        let temp = TempDir::new().unwrap();
        let module_path = temp.path().join("pages/home/index.ts");
        fs::create_dir_all(module_path.parent().unwrap()).unwrap();
        fs::create_dir_all(temp.path().join("shared")).unwrap();
        fs::write(&module_path, "import { label } from '@shared/format';\n").unwrap();
        fs::write(
            temp.path().join("shared/format.ts"),
            "export const label = 1;\n",
        )
        .unwrap();
        fs::write(
            temp.path().join("tsconfig.json"),
            r#"{ "files": [], "references": [{ "path": "./tsconfig.logic.json" }] }"#,
        )
        .unwrap();
        fs::write(
            temp.path().join("tsconfig.logic.json"),
            r#"{ "compilerOptions": { "composite": true, "paths": { "@shared/*": ["./shared/*"] } }, "include": ["pages/**/*.ts", "shared/**/*.ts"] }"#,
        )
        .unwrap();

        let resolved = resolve_bare_import(&module_path, "@shared/format", temp.path()).unwrap();
        assert_eq!(
            resolved,
            normalize_path(&temp.path().join("shared/format.ts")).unwrap()
        );
    }

    #[test]
    fn logic_bundle_has_no_unicode_property_escapes() {
        // Harmony's JSVM rejects `\p{…}` when it parses the bundle, which
        // fails every page of the app; dependencies are lowered too.
        let temp = TempDir::new().unwrap();
        write(
            temp.path(),
            "node_modules/tok/package.json",
            r#"{"name":"tok","type":"module","exports":"./index.js"}"#,
        );
        write(
            temp.path(),
            "node_modules/tok/index.js",
            "export const word = /[\\p{L}\\p{N}_./@+=%-]+/gu;\n",
        );
        write(
            temp.path(),
            "logic.js",
            "import { word } from 'tok';\nconst upper = /^\\P{Lu}$/u;\nconst plain = /\\p{L}/;\nApp({ onLaunch() { return [word, upper, plain]; } });\n",
        );
        let bundle = build_test_bundle(temp.path(), "logic.js");
        assert!(!bundle.contains("\\p{L}\\p{N}"), "{bundle}");
        assert!(!bundle.contains("\\P{Lu}"), "{bundle}");
        assert!(bundle.contains("_./@+=%-]+/gu"), "{bundle}");
        // Without `u`, `\p` is a plain `p` and is left as written.
        assert!(bundle.contains("/\\p{L}/"), "{bundle}");
    }

    #[test]
    fn logic_bundle_keeps_null_escape_separate_from_lowered_digits() {
        let temp = TempDir::new().unwrap();
        write(
            temp.path(),
            "logic.js",
            r"App({ onLaunch() { return /[\0\p{N}]/u; } });",
        );

        let bundle = build_test_bundle(temp.path(), "logic.js");

        assert!(bundle.contains(r"/[\0\u{30}-\u{39}"), "{bundle}");
    }

    #[test]
    fn resolves_bare_esm_package_from_node_modules() {
        let temp = TempDir::new().unwrap();
        let module_path = temp.path().join("pages").join("home.ts");
        fs::create_dir_all(module_path.parent().unwrap()).unwrap();
        fs::create_dir_all(temp.path().join("node_modules/demo-pkg/dist")).unwrap();
        fs::write(
            temp.path().join("node_modules/demo-pkg/package.json"),
            r#"{
  "name": "demo-pkg",
  "exports": {
    "import": "./dist/index.mjs"
  }
}"#,
        )
        .unwrap();
        fs::write(
            temp.path().join("node_modules/demo-pkg/dist/index.mjs"),
            "export const demo = 1;\n",
        )
        .unwrap();

        let resolved = resolve_bare_import(&module_path, "demo-pkg", temp.path()).unwrap();
        assert_eq!(
            resolved,
            normalize_path(&temp.path().join("node_modules/demo-pkg/dist/index.mjs")).unwrap()
        );
    }

    #[test]
    fn rejects_commonjs_package_without_a_type_field() {
        // Regression: `@lingxia/types` (now `@lingxia/logic`) shipped a CommonJS `dist/index.js` behind
        // the `import` condition and declared no `"type"`, so the resolver
        // reported no module type and the file was inlined verbatim. The bundle
        // then threw `require is not defined` while evaluating, registering no
        // page at all.
        let temp = TempDir::new().unwrap();
        let module_path = temp.path().join("pages").join("home.ts");
        fs::create_dir_all(module_path.parent().unwrap()).unwrap();
        fs::create_dir_all(temp.path().join("node_modules/cjs-pkg/dist")).unwrap();
        fs::write(
            temp.path().join("node_modules/cjs-pkg/package.json"),
            r#"{
  "name": "cjs-pkg",
  "exports": {
    "import": "./dist/index.js",
    "require": "./dist/index.js"
  }
}"#,
        )
        .unwrap();
        fs::write(
            temp.path().join("node_modules/cjs-pkg/dist/index.js"),
            "\"use strict\";\nObject.defineProperty(exports, \"__esModule\", { value: true });\nexports.demo = require(\"./demo\");\n",
        )
        .unwrap();

        let error = resolve_bare_import(&module_path, "cjs-pkg", temp.path()).unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains("Unsupported CommonJS logic import"),
            "{message}"
        );
    }

    #[test]
    fn allows_extensionless_esm_package_without_a_type_field() {
        let temp = TempDir::new().unwrap();
        let module_path = temp.path().join("pages").join("home.ts");
        fs::create_dir_all(module_path.parent().unwrap()).unwrap();
        fs::create_dir_all(temp.path().join("node_modules/esm-pkg/dist")).unwrap();
        fs::write(
            temp.path().join("node_modules/esm-pkg/package.json"),
            r#"{
  "name": "esm-pkg",
  "exports": {
    "import": "./dist/index.js"
  }
}"#,
        )
        .unwrap();
        fs::write(
            temp.path().join("node_modules/esm-pkg/dist/index.js"),
            "export const demo = 1;\n",
        )
        .unwrap();

        let resolved = resolve_bare_import(&module_path, "esm-pkg", temp.path()).unwrap();
        assert_eq!(
            resolved,
            normalize_path(&temp.path().join("node_modules/esm-pkg/dist/index.js")).unwrap()
        );
    }

    #[test]
    fn supports_named_reexports_from_dependencies() {
        let temp = TempDir::new().unwrap();
        fs::write(
            temp.path().join("dep.ts"),
            "export const alpha = 1;\nexport default 2;\n",
        )
        .unwrap();
        fs::write(
            temp.path().join("entry.ts"),
            "export { alpha as beta, default as gamma } from './dep';\n",
        )
        .unwrap();

        let bundle = build_test_bundle(temp.path(), "entry.ts");
        assert!(
            bundle.contains("__lx_module_exports[\"beta\"] = __lx_mod_0[\"alpha\"];"),
            "{bundle}"
        );
        assert!(
            bundle.contains("__lx_module_exports[\"gamma\"] = __lx_mod_0[\"default\"];"),
            "{bundle}"
        );
    }

    #[test]
    fn keeps_multi_line_template_literals_verbatim() {
        // Regression: every module body was re-indented line by line, and the
        // continuation lines of a multi-line template literal took the indent
        // too — a Markdown string's `## Section` reached the program as
        // `  ## Section`.
        let temp = TempDir::new().unwrap();
        fs::write(
            temp.path().join("entry.ts"),
            "export const text = `# Title\n\n## Section\nbody\n`;\n",
        )
        .unwrap();

        let bundle = build_test_bundle(temp.path(), "entry.ts");
        assert!(
            bundle.contains("`# Title\n\n## Section\nbody\n`"),
            "{bundle}"
        );
    }

    #[test]
    fn type_only_reexports_emit_no_runtime_export() {
        let temp = TempDir::new().unwrap();
        fs::write(
            temp.path().join("types.ts"),
            "export interface Chart { x: number }\nexport interface Point { y: number }\n",
        )
        .unwrap();
        fs::write(
            temp.path().join("entry.ts"),
            "import type { Chart, Point } from './types';\nexport type { Chart };\nexport { Point };\nexport const beta = 3;\n",
        )
        .unwrap();

        let bundle = build_test_bundle(temp.path(), "entry.ts");
        assert!(
            !bundle.contains("__lx_module_exports[\"Chart\"]"),
            "{bundle}"
        );
        assert!(
            !bundle.contains("__lx_module_exports[\"Point\"]"),
            "{bundle}"
        );
        assert!(
            bundle.contains("__lx_module_exports[\"beta\"] = beta;"),
            "{bundle}"
        );
    }

    #[test]
    fn supports_export_all_reexports_from_dependencies() {
        let temp = TempDir::new().unwrap();
        fs::write(
            temp.path().join("dep.ts"),
            "export const alpha = 1;\nexport default 2;\n",
        )
        .unwrap();
        fs::write(
            temp.path().join("entry.ts"),
            "export * from './dep';\nexport const beta = 3;\n",
        )
        .unwrap();

        let bundle = build_test_bundle(temp.path(), "entry.ts");
        assert!(
            bundle.contains("for (const __lx_export_name of Object.keys(__lx_mod_0)) {"),
            "{bundle}"
        );
        assert!(
            bundle.contains("if (__lx_export_name === \"default\") continue;"),
            "{bundle}"
        );
        assert!(
            bundle.contains("__lx_module_exports[\"beta\"] = beta;"),
            "{bundle}"
        );
    }

    #[test]
    fn export_all_conflicts_do_not_silently_override_previous_exports() {
        let temp = TempDir::new().unwrap();
        fs::write(temp.path().join("dep-a.ts"), "export const alpha = 1;\n").unwrap();
        fs::write(temp.path().join("dep-b.ts"), "export const alpha = 2;\n").unwrap();
        fs::write(
            temp.path().join("entry.ts"),
            "export * from './dep-a';\nexport * from './dep-b';\n",
        )
        .unwrap();

        let bundle = build_test_bundle(temp.path(), "entry.ts");
        assert!(
            bundle.contains("__lx_ambiguous_star_exports.add(__lx_export_name);"),
            "{bundle}"
        );
        assert!(
            bundle.contains("delete __lx_module_exports[__lx_export_name];"),
            "{bundle}"
        );
    }

    #[test]
    fn exports_runtime_enum() {
        let temp = TempDir::new().unwrap();
        fs::write(
            temp.path().join("entry.ts"),
            "export enum Color { Red, Green }\nexport const enum Erased { A }\n",
        )
        .unwrap();

        let bundle = build_test_bundle(temp.path(), "entry.ts");
        assert!(
            bundle.contains("__lx_module_exports[\"Color\"]"),
            "{bundle}"
        );
        assert!(!bundle.contains("__lx_module_exports[\"Erased\"]"));
    }

    /// An lxapp served by one `greet.hello` route, its client generated as the build does.
    fn native_project(root: &Path, app_logic: &str) -> String {
        write(
            root,
            "rust/lib.rs",
            r#"
            #[derive(serde::Deserialize)]
            pub struct HelloInput { pub name: String }
            #[lingxia::native("greet.hello")]
            pub async fn hello(input: HelloInput) -> lingxia::Result<String> { todo!() }
            "#,
        );
        lingxia_native_codegen::generate_clients(
            &[root.join("rust")],
            &root.join(".lingxia"),
            None,
            lingxia_native_codegen::CallerClass::StandardApp,
        )
        .unwrap();
        write(root, "lxapp.ts", app_logic);
        let options = BuildOptions {
            dev_session: false,
            release: false,
            package: false,
            typecheck: false,
            progress: crate::lxapp::options::ProgressMode::Plain,
            inputs_record: None,
            messages: None,
        };
        let report = build(&test_project(root), &options, None).unwrap();
        let LogicBuildStatus::Built { output_path } = report.status else {
            panic!("logic was not built");
        };
        fs::read_to_string(output_path).unwrap()
    }

    /// Runs `bundle` with a bridge that answers each call with its route, input name and page.
    fn run_with_bridge(bundle: &str, script: &str) -> String {
        use crate::lxapp::view::engine::RongJS;
        use rong::{JSEngine, Source};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        ctx.eval::<()>(Source::from_bytes(
            "globalThis.__registerDefinedApp = () => {}; globalThis.defineApp = (app) => app; \
             globalThis.__lingxiaNative = { invoke: (route, input, pageId) => `${route}:${input.name}:${pageId}` };",
        ))
        .unwrap();
        ctx.eval::<()>(Source::from_bytes(bundle)).unwrap();
        ctx.eval(Source::from_bytes(script)).unwrap()
    }

    #[test]
    fn the_generated_native_client_ships_first_without_an_import() {
        let temp = TempDir::new().unwrap();
        let bundle = native_project(
            &dunce::canonicalize(temp.path()).unwrap(),
            "export default globalThis.defineApp({});\n",
        );
        let client = bundle
            .find("//#region .lingxia/native.logic.ts")
            .expect("client bundled");
        assert!(
            client < bundle.find("//#region lxapp.ts").unwrap(),
            "{bundle}"
        );
        // What `page.native` builds for a page: its calls carry that page's id.
        let answer = run_with_bridge(
            &bundle,
            r#"globalThis.__lingxiaCreatePageNative("p1").greet.hello({ name: "ada" })"#,
        );
        assert_eq!(answer, "greet.hello:ada:p1");
    }

    #[test]
    fn an_lingxia_native_import_is_the_bundled_client() {
        let temp = TempDir::new().unwrap();
        let bundle = native_project(
            &dunce::canonicalize(temp.path()).unwrap(),
            "import { native } from '@lingxia/native';\nglobalThis.client = native;\nexport default globalThis.defineApp({});\n",
        );
        assert_eq!(
            bundle.matches("//#region .lingxia/native.logic.ts").count(),
            1
        );
        let answer = run_with_bridge(&bundle, r#"client.greet.hello({ name: "ada" })"#);
        assert_eq!(answer, "greet.hello:ada:undefined");
    }

    #[test]
    fn an_lingxia_native_import_without_a_client_names_the_cause() {
        let temp = TempDir::new().unwrap();
        write(
            temp.path(),
            "lxapp.ts",
            "import { native } from '@lingxia/native';\nexport default { native };\n",
        );
        let project = test_project(temp.path());
        let mut bundler = LogicBundler::new(&project);
        let error = bundler
            .add_entry(temp.path().join("lxapp.ts"), ModuleRole::App)
            .unwrap_err();
        assert!(
            format!("{error:#}")
                .contains("lxapp.ts imports @lingxia/native, but this lxapp has no native client"),
            "{error:#}"
        );
    }

    #[test]
    fn plugin_logic_bundles_scoped_lx_registers_plugin_and_forbids_global_lx() {
        let temp = TempDir::new().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("pages/checkout")).unwrap();
        fs::create_dir_all(root.join("node_modules/@lingxia/logic")).unwrap();
        fs::write(
            root.join("node_modules/@lingxia/logic/package.json"),
            r#"{"name":"@lingxia/logic","main":"index.js"}"#,
        )
        .unwrap();
        fs::write(
            root.join("node_modules/@lingxia/logic/index.js"),
            "export const lx = typeof __lx_scope__ !== 'undefined' ? __lx_scope__ : globalThis.lx;\nexport function definePlugin(p) { return p; }\nexport function definePage(p) { return p; }\n",
        )
        .unwrap();
        fs::write(
            root.join("lxplugin.json"),
            r#"{"lxPluginId":"com.example.pay","version":"1.0.0"}"#,
        )
        .unwrap();
        fs::write(root.join("pages/checkout/index.html"), "<!doctype html>").unwrap();
        fs::write(
            root.join("pages/checkout/index.ts"),
            "import { definePage } from '@lingxia/logic';\nexport default definePage({ data: {}, setup() { return {}; } });\n",
        )
        .unwrap();
        fs::write(
            root.join("lxplugin.ts"),
            "import { definePlugin, lx } from '@lingxia/logic';\nexport default definePlugin({ open() { return lx.plugin.open({ page: 'checkout' }); } });\n",
        )
        .unwrap();

        let project = Project::discover(root).unwrap();
        let options = BuildOptions {
            dev_session: false,
            release: false,
            package: false,
            typecheck: false,
            progress: crate::lxapp::options::ProgressMode::Plain,
            inputs_record: None,
            messages: None,
        };
        build(&project, &options, None).unwrap();
        let compiled = fs::read_to_string(project.output_dir.join("logic.js")).unwrap();
        assert!(compiled.contains("const __lx_scope__ = lx;"), "{compiled}");
        assert!(
            compiled.contains("registerPlugin(__lx_module_exports[\"default\"]);"),
            "{compiled}"
        );
        assert!(
            compiled.contains("\"lxplugin/com.example.pay/pages/checkout/index.html\""),
            "{compiled}"
        );

        // Escaping to globalThis.lx / window.lx / self.lx must fail the plugin build.
        fs::write(
            root.join("lxplugin.ts"),
            "export default { leak() { return (globalThis as any).lx.storage; } };\n",
        )
        .unwrap();
        let err = build(&project, &options, None).unwrap_err().to_string();
        assert!(err.contains("globalThis.lx"), "{err}");
    }

    /// Unix only: the package is linked as npm links a `file:` dependency.
    #[cfg(unix)]
    #[test]
    fn an_unresolved_import_names_whether_the_package_is_missing_or_unbuilt() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path();
        let app = repo.join("examples/app");
        let page = app.join("pages/home/index.ts");
        fs::create_dir_all(page.parent().unwrap()).unwrap();
        fs::write(&page, "").unwrap();
        let resolve = || resolve_bare_import(&page, "@lingxia/logic/page", &app).unwrap_err();

        let missing = format!("{:#}", resolve());
        assert!(
            missing.contains("`@lingxia/logic` is not installed in")
                && missing.contains("npm install"),
            "{missing}"
        );

        // A package linked from a LingXia source tree whose dist was never built.
        let source = repo.join("packages/lingxia-logic");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(repo.join("lingxia-sdk")).unwrap();
        fs::write(
            source.join("package.json"),
            r#"{"name":"@lingxia/logic","type":"module","exports":{"./page":"./dist/page.js"}}"#,
        )
        .unwrap();
        fs::create_dir_all(app.join("node_modules/@lingxia")).unwrap();
        std::os::unix::fs::symlink(&source, app.join("node_modules/@lingxia/logic")).unwrap();
        let unbuilt = format!("{:#}", resolve());
        assert!(
            unbuilt.contains("LingXia source package") && unbuilt.contains("not built"),
            "{unbuilt}"
        );
        assert!(!unbuilt.contains("is not installed"), "{unbuilt}");

        // The same package anywhere else is an incomplete install.
        fs::remove_dir_all(repo.join("lingxia-sdk")).unwrap();
        let broken = format!("{:#}", resolve());
        assert!(broken.contains("does not provide"), "{broken}");
    }
}
