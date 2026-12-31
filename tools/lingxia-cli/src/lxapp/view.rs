mod action_types;
mod bundler;
pub(crate) mod compiler;
pub(in crate::lxapp) mod engine;
pub(crate) mod gpu;
mod host_roles;
mod react;
mod vite_assets;
mod vite_html;
mod vite_pipeline;
mod vite_tooling;

pub(crate) use vite_assets::load_local_plugin_overrides;
pub(crate) use vite_html::{read_view_build_config, stamp_output_html};

use crate::lxapp::framework::{PageAction, PageActionMode, ProjectFramework};
use crate::lxapp::options::BuildOptions;
use crate::lxapp::project::Project;
use anyhow::{Context, Result, anyhow, bail};
use indicatif::ProgressBar;
use oxc_allocator::Allocator;
use oxc_ast::ast::{BindingPattern, Expression, ObjectPropertyKind, PropertyKey, Statement};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::SourceType;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ViewBuildReport {
    pub framework: ProjectFramework,
    pub page_count: usize,
    pub prepare_duration: Duration,
    pub bundle_duration: Duration,
    pub finalize_duration: Duration,
    /// Each WebView page (`pages/x/index.tsx`) and the source files its View bundles.
    pub page_inputs: std::collections::BTreeMap<String, Vec<String>>,
}

#[derive(Clone)]
pub struct ViewProgress {
    bar: ProgressBar,
}

impl ViewProgress {
    pub fn new(bar: ProgressBar) -> Self {
        Self { bar }
    }

    pub fn ensuring_tooling(&self) {
        self.bar.set_message(format!(
            "{} checking tooling",
            console::style("View").cyan()
        ));
    }

    pub fn preparing_pages(&self, _page_count: usize, framework: ProjectFramework) {
        self.bar.set_message(format!(
            "{} preparing {} entries",
            console::style("View").cyan(),
            framework.as_str()
        ));
    }

    pub fn bundling_pages(&self, _page_count: usize, framework: ProjectFramework) {
        self.bar.set_message(format!(
            "{} bundling {} assets",
            console::style("View").cyan(),
            framework.as_str()
        ));
    }

    pub fn finalizing_pages(&self, _page_count: usize) {
        self.bar.set_message(format!(
            "{} finalizing outputs",
            console::style("View").cyan()
        ));
    }
}

pub fn build(
    project: &Project,
    options: &BuildOptions,
    progress: Option<ViewProgress>,
) -> Result<ViewBuildReport> {
    let mut web = project.clone();
    web.pages
        .retain(|page| !crate::lxapp::framework::is_gpu_page(&project.root, page));
    fs::create_dir_all(&project.output_dir)?;
    vite_assets::copy_static_assets(project, options)?;
    vite_assets::write_root_manifest(project)?;
    let looks = ship_theme(project)?;
    let mut report = if web.pages.is_empty() {
        ViewBuildReport {
            framework: project.framework,
            page_count: 0,
            prepare_duration: Duration::ZERO,
            bundle_duration: Duration::ZERO,
            finalize_duration: Duration::ZERO,
            page_inputs: Default::default(),
        }
    } else {
        vite_pipeline::build(&web, options, progress)?
    };
    if let Some(gpu_record) = &options.inputs_record {
        let record = crate::lxapp::record_beside(gpu_record, "webview");
        fs::write(&record, serde_json::to_string(&report.page_inputs)?)?;
    }
    let started = std::time::Instant::now();
    gpu::build(project, options, gpu_dev_build(options), looks)?;
    crate::lxapp::page_config::write(
        &project.root,
        &project.output_dir,
        &project.pages,
        project.logic_entry.is_some(),
    )?;
    report.bundle_duration += started.elapsed();
    report.page_count = project.pages.len();
    Ok(report)
}

/// Writes the lxapp's theme, completed, and its fonts beside its pages, whichever kind they are,
/// and returns what it makes of each color. It proves its contrast before any page builds against it.
fn ship_theme(project: &Project) -> Result<Value> {
    let theme = project.root.join(crate::theme::THEME_PATH);
    if !theme.exists() {
        crate::theme::place_fonts(&project.output_dir, &[])?;
        return Ok(Value::Null);
    }
    let theme = crate::theme::load_lxapp_whole(&theme)?;
    let output = project.output_dir.join(crate::theme::THEME_PATH);
    fs::create_dir_all(&project.output_dir)?;
    // The fonts first: a running app may read the theme as soon as it is written.
    crate::theme::place_fonts(&project.output_dir, &theme.fonts)?;
    fs::write(&output, serde_json::to_string(&theme.pack)?)
        .with_context(|| format!("write {}", output.display()))?;
    if let Some(line) = crate::theme::fonts_added(&theme.fonts) {
        eprintln!("{}: {line}", crate::theme::THEME_PATH);
    }
    Ok(crate::theme::looks(&theme.pack))
}

/// Dev sessions: rebuild the View of the WebView `pages` (`pages/x/index.tsx`) of the lxapp at
/// `dir` into its debug session build `output`, in place. Logic, the other pages and the chunks
/// they load are left as they are: each Vite build writes into its own scratch directory, and its
/// chunks are content-named, so a changed chunk lands beside the old one, never over it.
pub(crate) fn rebuild_pages(dir: &Path, output: &Path, pages: &[String]) -> Result<()> {
    let mut project = Project::discover(dir)?;
    project.output_dir = output.to_path_buf();
    let gpu_record = crate::lxapp::session_inputs_record(output);
    let options = BuildOptions {
        dev_session: true,
        inputs_record: Some(gpu_record.clone()),
        messages: crate::lxapp::dev_messages(dir),
        ..BuildOptions::cli(false, false, None)?
    };
    project.pages.retain(|page| {
        pages.contains(page) && !crate::lxapp::framework::is_gpu_page(&project.root, page)
    });
    if project.pages.is_empty() {
        bail!("no WebView page to rebuild among {}", pages.join(", "));
    }
    let report = vite_pipeline::build(&project, &options, None)?;
    crate::lxapp::page_config::write(
        &project.root,
        output,
        &project.pages,
        project.logic_entry.is_some(),
    )?;
    // The other pages keep what the last full build recorded for them.
    let record = crate::lxapp::record_beside(&gpu_record, "webview");
    let mut inputs: std::collections::BTreeMap<String, Vec<String>> = fs::read_to_string(&record)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    inputs.extend(report.page_inputs);
    fs::write(&record, serde_json::to_string(&inputs)?)?;
    crate::lxapp::stamp_output_html(output)?;
    Ok(())
}

pub(crate) fn page_logic_path(project: &Project, page_path: &str) -> Result<Option<PathBuf>> {
    let without_ext = PathBuf::from(crate::lxapp::framework::page_base(page_path));
    let ts_path = project.root.join(&without_ext).with_extension("ts");
    let js_path = project.root.join(&without_ext).with_extension("js");
    match (ts_path.exists(), js_path.exists()) {
        (true, true) => bail!("Logic layer conflict for {page_path}: found both .ts and .js"),
        (true, false) => Ok(Some(ts_path)),
        (false, true) => Ok(Some(js_path)),
        (false, false) => Ok(None),
    }
}

pub(crate) fn page_title(project: &Project, page_path: &str) -> Result<String> {
    // A catalogue title bakes its source message into the document's `<title>`; the native
    // bar resolves the live language.
    let config = crate::lxapp::page_config::read(&project.root, page_path)?;
    if let Some(title) = config
        .as_ref()
        .and_then(|config| match config.title()? {
            Value::Object(_) => {
                crate::lxapp::i18n::source_message(&project.root, config.title_message()?)
            }
            other => other.as_str().map(str::to_string),
        })
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Ok(title.to_string());
    }
    let base = Path::new(page_path)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Page");
    let mut chars = base.chars();
    let first = chars.next().unwrap_or('P').to_ascii_uppercase();
    Ok(format!("{first}{}", chars.collect::<String>()))
}

#[derive(Debug, Clone)]
pub(crate) struct ViewUsageAudit {
    pub used_actions: BTreeSet<String>,
    /// Whether `used_actions` is complete enough to call the rest dead. False
    /// when the actions object reached code this audit could not read.
    pub unused_reportable: bool,
}

#[derive(Debug, Clone)]
struct ViewDirectLxUse {
    member: String,
    line: usize,
    column: usize,
    origin: &'static str,
}

#[derive(Debug, Default, Clone)]
pub(super) struct ViewBindingAnalyzer {
    pub(super) action_object_aliases: HashSet<String>,
    pub(super) local_action_aliases: HashMap<String, String>,
    pub(super) used_actions: BTreeSet<String>,
    pub(super) direct_lx_uses: Vec<(usize, String)>,
    /// True once an actions alias is referenced as a whole value rather than
    /// read through (`actions.foo`) or destructured.
    pub(super) actions_escaped: bool,
    /// Spans of alias references already accounted for, so the generic
    /// identifier visit does not read them as an escape.
    consumed_alias_spans: HashSet<u32>,
}

impl ViewBindingAnalyzer {
    pub(super) fn with_bindings(
        action_object_aliases: HashSet<String>,
        local_action_aliases: HashMap<String, String>,
    ) -> Self {
        Self {
            action_object_aliases,
            local_action_aliases,
            ..Self::default()
        }
    }

    fn register_binding_from_init(&mut self, pattern: &BindingPattern<'_>, init: &Expression<'_>) {
        let init = unwrap_expression(init);
        if is_use_view_call(init) {
            self.register_use_lx_page_pattern(pattern);
            return;
        }

        if let Expression::Identifier(identifier) = init {
            let name = identifier.name.as_str();
            if self.action_object_aliases.contains(name) {
                self.consumed_alias_spans.insert(identifier.span.start);
                match pattern {
                    // `const other = actions` just renames the object.
                    BindingPattern::BindingIdentifier(binding) => {
                        self.action_object_aliases
                            .insert(binding.name.as_str().to_string());
                    }
                    _ => self.register_action_object_pattern(pattern),
                }
                return;
            }
            if let Some(action_name) = self.local_action_aliases.get(name).cloned() {
                self.register_local_action_alias(pattern, &action_name);
            }
            return;
        }

        if let Some(action_name) = self.resolve_action_member(init) {
            self.register_local_action_alias(pattern, &action_name);
        }
    }

    fn register_use_lx_page_pattern(&mut self, pattern: &BindingPattern<'_>) {
        let BindingPattern::ObjectPattern(object) = pattern else {
            return;
        };

        for property in &object.properties {
            let Some(name) = property_name(&property.key) else {
                continue;
            };
            if name != "actions" {
                continue;
            }
            self.register_actions_binding(&property.value);
        }
    }

    fn register_actions_binding(&mut self, pattern: &BindingPattern<'_>) {
        match pattern {
            BindingPattern::BindingIdentifier(identifier) => {
                self.action_object_aliases
                    .insert(identifier.name.as_str().to_string());
            }
            BindingPattern::ObjectPattern(object) => {
                self.register_action_object_pattern_from_object(object);
            }
            BindingPattern::AssignmentPattern(pattern) => {
                self.register_actions_binding(&pattern.left);
            }
            _ => {}
        }
    }

    fn register_action_object_pattern(&mut self, pattern: &BindingPattern<'_>) {
        match pattern {
            BindingPattern::ObjectPattern(object) => {
                self.register_action_object_pattern_from_object(object);
            }
            BindingPattern::AssignmentPattern(pattern) => {
                self.register_action_object_pattern(&pattern.left);
            }
            _ => {}
        }
    }

    fn register_action_object_pattern_from_object(
        &mut self,
        object: &oxc_ast::ast::ObjectPattern<'_>,
    ) {
        for property in &object.properties {
            let Some(action_name) = property_name(&property.key) else {
                continue;
            };
            let mut bound_names = Vec::new();
            collect_binding_names(&property.value, &mut bound_names);
            for bound_name in bound_names {
                self.local_action_aliases
                    .insert(bound_name, action_name.clone());
            }
        }
    }

    fn register_local_action_alias(&mut self, pattern: &BindingPattern<'_>, action_name: &str) {
        let mut bound_names = Vec::new();
        collect_binding_names(pattern, &mut bound_names);
        for bound_name in bound_names {
            self.local_action_aliases
                .insert(bound_name, action_name.to_string());
        }
    }

    fn resolve_action_member(&self, expression: &Expression<'_>) -> Option<String> {
        match expression {
            Expression::Identifier(identifier) => self
                .local_action_aliases
                .get(identifier.name.as_str())
                .cloned(),
            Expression::StaticMemberExpression(member) => {
                let Expression::Identifier(identifier) = unwrap_expression(&member.object) else {
                    return None;
                };
                self.action_object_aliases
                    .contains(identifier.name.as_str())
                    .then(|| member.property.name.as_str().to_string())
            }
            _ => None,
        }
    }
}

impl<'a> Visit<'a> for ViewBindingAnalyzer {
    fn visit_variable_declarator(&mut self, it: &oxc_ast::ast::VariableDeclarator<'a>) {
        if let Some(init) = &it.init {
            self.register_binding_from_init(&it.id, init);
            if let Some(action_name) = self.resolve_action_member(init) {
                self.used_actions.insert(action_name);
            }
        }
        walk::walk_variable_declarator(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &oxc_ast::ast::IdentifierReference<'a>) {
        if let Some(action_name) = self.local_action_aliases.get(it.name.as_str()) {
            self.used_actions.insert(action_name.clone());
        }
        if self.action_object_aliases.contains(it.name.as_str())
            && !self.consumed_alias_spans.contains(&it.span.start)
        {
            self.actions_escaped = true;
        }
        walk::walk_identifier_reference(self, it);
    }

    fn visit_static_member_expression(&mut self, it: &oxc_ast::ast::StaticMemberExpression<'a>) {
        if let Expression::Identifier(identifier) = unwrap_expression(&it.object) {
            let object_name = identifier.name.as_str();
            if object_name == "lx" {
                self.direct_lx_uses.push((
                    it.span.start as usize,
                    it.property.name.as_str().to_string(),
                ));
            } else if self.action_object_aliases.contains(object_name) {
                self.consumed_alias_spans.insert(identifier.span.start);
                self.used_actions
                    .insert(it.property.name.as_str().to_string());
            }
        } else if let Expression::StaticMemberExpression(inner) = unwrap_expression(&it.object)
            && inner.property.name.as_str() == "actions"
        {
            // A view handed the page as one prop reaches through it:
            // `page.actions.foo`.
            self.used_actions
                .insert(it.property.name.as_str().to_string());
        }
        walk::walk_static_member_expression(self, it);
    }

    fn visit_computed_member_expression(
        &mut self,
        it: &oxc_ast::ast::ComputedMemberExpression<'a>,
    ) {
        if let Expression::Identifier(identifier) = unwrap_expression(&it.object)
            && identifier.name.as_str() == "lx"
        {
            self.direct_lx_uses
                .push((it.span.start as usize, "<computed>".to_string()));
        }
        walk::walk_computed_member_expression(self, it);
    }
}

pub(crate) fn validate_component_view_bindings(
    project: &Project,
    page_path: &str,
    actions: &[PageAction],
) -> Result<ViewUsageAudit> {
    match project.framework {
        ProjectFramework::React => react::validate_react_bindings(project, page_path, actions),
        ProjectFramework::Html => Ok(ViewUsageAudit {
            used_actions: BTreeSet::new(),
            // HTML pages bind through the bridge, so this audit sees no actions.
            unused_reportable: false,
        }),
    }
}

pub(super) fn analyze_script_bindings(
    source: &str,
    source_type: SourceType,
    bindings: Option<(HashSet<String>, HashMap<String, String>)>,
) -> Result<ViewBindingAnalyzer> {
    let allocator = Allocator::default();
    let parse_result = Parser::new(&allocator, source, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        bail!("Failed to parse view source");
    }

    let mut analyzer = if let Some((action_object_aliases, local_action_aliases)) = bindings {
        ViewBindingAnalyzer::with_bindings(action_object_aliases, local_action_aliases)
    } else {
        ViewBindingAnalyzer::default()
    };
    analyzer.visit_program(&parse_result.program);
    Ok(analyzer)
}

/// Collects the relative import specifiers a view source declares, so the
/// action audit can follow the components a page composition root renders.
fn local_import_specifiers(source: &str, source_type: SourceType) -> Vec<String> {
    let allocator = Allocator::default();
    let parse_result = Parser::new(&allocator, source, source_type).parse();
    let mut specifiers = Vec::new();
    for statement in &parse_result.program.body {
        let Statement::ImportDeclaration(declaration) = statement else {
            continue;
        };
        let Some(specifier) = declaration.source.value.as_str() else {
            continue;
        };
        if specifier.starts_with("./") || specifier.starts_with("../") {
            specifiers.push(specifier.to_string());
        }
    }
    specifiers
}

/// Resolves an import specifier the way the bundler does, but only far enough
/// to find a view source inside the project. Non-script imports (CSS, assets)
/// resolve to nothing — they hold no action bindings.
fn resolve_local_import(project: &Project, importer: &Path, specifier: &str) -> Option<PathBuf> {
    const EXTENSIONS: [&str; 4] = ["tsx", "ts", "jsx", "js"];
    let base = importer.parent()?.join(specifier);
    let candidates = std::iter::once(base.clone())
        .chain(EXTENSIONS.iter().map(|ext| base.with_extension(ext)))
        .chain(
            EXTENSIONS
                .iter()
                .map(|ext| base.join(format!("index.{ext}"))),
        );
    for candidate in candidates {
        let is_script = candidate
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| EXTENSIONS.contains(&ext));
        if is_script && candidate.is_file() && candidate.starts_with(&project.root) {
            return Some(candidate);
        }
    }
    None
}

/// Unions the action usage of every local view file reachable from `entry`.
///
/// A composition root hands `actions` to the views it renders, so the entry
/// alone cannot tell a wired action from a dead one. Children receive the
/// object under a prop, so `actions` is treated as the object name there — a
/// seed that can only add usage, never invent a missing binding.
///
/// The second field is false when a reachable file could not be read or
/// parsed: usage may live in it, so nothing may be called dead.
fn downstream_action_usage(project: &Project, entry: &Path) -> (BTreeSet<String>, bool) {
    let mut used_actions = BTreeSet::new();
    let mut complete = true;
    let mut visited = HashSet::from([entry.to_path_buf()]);
    let mut queue = vec![entry.to_path_buf()];

    while let Some(path) = queue.pop() {
        let Ok(source) = fs::read_to_string(&path) else {
            complete = false;
            continue;
        };
        let Ok(script_source_type) = SourceType::from_path(&path) else {
            complete = false;
            continue;
        };
        let script = source;

        if path != entry {
            let seed = HashSet::from(["actions".to_string()]);
            match analyze_script_bindings(&script, script_source_type, Some((seed, HashMap::new())))
            {
                Ok(analyzer) => used_actions.extend(analyzer.used_actions),
                Err(_) => complete = false,
            }
        }

        for specifier in local_import_specifiers(&script, script_source_type) {
            if let Some(resolved) = resolve_local_import(project, &path, &specifier)
                && visited.insert(resolved.clone())
            {
                queue.push(resolved);
            }
        }
    }

    (used_actions, complete)
}

pub(super) fn ensure_no_direct_lx_usage(
    page_path: &str,
    source: &str,
    uses: &[(usize, String)],
    origin: &'static str,
) -> Result<()> {
    if uses.is_empty() {
        return Ok(());
    }

    let mut locations = Vec::new();
    for (offset, member) in uses.iter().take(5) {
        let (line, column) = line_col_for_offset(source, *offset);
        locations.push(ViewDirectLxUse {
            member: member.clone(),
            line,
            column,
            origin,
        });
    }

    let detail = locations
        .iter()
        .map(|usage| {
            format!(
                "{}:{} {} lx.{}",
                usage.line, usage.column, usage.origin, usage.member
            )
        })
        .collect::<Vec<_>>()
        .join(", ");

    bail!(
        "View {page_path} must not call lx.* directly. Move host calls into the page's Logic actions. Found: {detail}"
    );
}

/// Every action a child view calls must be one the entry actually handed it.
///
/// An entry that re-wraps `actions` into its own object literal —
/// `actions: { save: actions.save, … }` — is writing a whitelist, and a child
/// calling something the whitelist omits gets `undefined` at runtime. Nothing
/// else catches it: the action exists on the page, the child's call is
/// well-typed against the page contract, and the omission is a missing line
/// rather than a wrong one. The first symptom is a tap that does nothing.
///
/// Only reported when the downstream scan was complete. A view this analysis
/// could not read might be forwarding the action some other way, and a build
/// error has to be certain.
pub(super) fn ensure_forwarded_actions_cover_downstream(
    page_path: &str,
    forwarded: &BTreeSet<String>,
    downstream: &BTreeSet<String>,
    downstream_complete: bool,
) -> Result<()> {
    if !downstream_complete {
        return Ok(());
    }
    let missing = downstream
        .iter()
        .filter(|name| !forwarded.contains(name.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Ok(());
    }

    bail!(
        "View {page_path} does not forward page actions its child views call: {}. \
         The entry builds its own actions object, so anything left out of it is \
         undefined at runtime even though the action exists and the call type-checks. \
         Add each one to the object the entry passes down, or pass `actions` through \
         whole.",
        missing.join(", ")
    );
}

pub(super) fn ensure_used_actions_exist(
    page_path: &str,
    actions: &[PageAction],
    used_actions: &BTreeSet<String>,
) -> Result<()> {
    let defined = actions
        .iter()
        .map(|action| action.name.as_str())
        .collect::<HashSet<_>>();
    let missing = used_actions
        .iter()
        .filter(|name| !defined.contains(name.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Ok(());
    }

    bail!(
        "View {page_path} references missing page actions: {}",
        missing.join(", ")
    );
}

fn line_col_for_offset(source: &str, offset: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut column = 1usize;
    for ch in source[..offset.min(source.len())].chars() {
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn collect_binding_names(pattern: &BindingPattern<'_>, output: &mut Vec<String>) {
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => {
            output.push(identifier.name.as_str().to_string());
        }
        BindingPattern::ObjectPattern(pattern) => {
            for property in &pattern.properties {
                collect_binding_names(&property.value, output);
            }
            if let Some(rest) = &pattern.rest {
                collect_binding_names(&rest.argument, output);
            }
        }
        BindingPattern::ArrayPattern(pattern) => {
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
        BindingPattern::AssignmentPattern(pattern) => {
            collect_binding_names(&pattern.left, output);
        }
    }
}

fn is_use_view_call(expression: &Expression<'_>) -> bool {
    let Expression::CallExpression(call_expr) = expression else {
        return false;
    };
    let Expression::Identifier(identifier) = unwrap_expression(&call_expr.callee) else {
        return false;
    };
    identifier.name.as_str() == "useView"
}

/// Each page's actions, by page path: read from its source when the source spells them out,
/// else from the type checker, so a spread or a helper's return is seen as the View will call it.
/// `cached` reuses answers whose module graph is unchanged; a release build reads afresh.
pub(crate) fn page_actions(
    project: &Project,
    pages: &[&str],
    cached: bool,
) -> Result<HashMap<String, Vec<PageAction>>> {
    let mut known = HashMap::new();
    let mut composed = Vec::new();
    for page in pages {
        let logic = page_logic_path(project, page)?;
        match read_page_actions(logic.as_deref())? {
            ActionsRead::Known(actions) => {
                known.insert((*page).to_string(), actions);
            }
            ActionsRead::Composed(_) => composed.push(action_types::Composed {
                page,
                logic: logic.expect("composed actions come from a Logic file"),
            }),
        }
    }
    known.extend(action_types::actions(&project.root, &composed, cached)?);
    Ok(known)
}

/// What the source alone says about a page's actions.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ActionsRead {
    Known(Vec<PageAction>),
    /// The source does not spell the actions out; carries the expression to name in errors.
    Composed(String),
}

pub(crate) fn read_page_actions(logic_path: Option<&Path>) -> Result<ActionsRead> {
    let Some(logic_path) = logic_path else {
        return Ok(ActionsRead::Known(Vec::new()));
    };
    let source = fs::read_to_string(logic_path)?;
    let source_type = SourceType::from_path(logic_path)
        .map_err(|_| anyhow!("Unsupported page logic file {}", logic_path.display()))?;
    let allocator = Allocator::default();
    let parse_result = Parser::new(&allocator, &source, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        bail!("Failed to parse page logic {}", logic_path.display());
    }
    let function_bindings = collect_top_level_function_bindings(&parse_result.program);
    Ok(
        define_page_actions(&parse_result.program, &function_bindings, &source)
            .unwrap_or_else(|| ActionsRead::Composed("export default".to_string())),
    )
}

/// The actions of `export default definePage(…)`, read statically: the `actions` object, or
/// what an `actions(page)` function returns, or the `actions` that `setup` returns. `None`
/// when the default export is not a `definePage({ … })` call the source spells out.
fn define_page_actions<'a>(
    program: &'a oxc_ast::ast::Program<'a>,
    top_level: &HashMap<String, FunctionBinding>,
    source: &str,
) -> Option<ActionsRead> {
    use oxc_span::GetSpan;
    let text = |span: oxc_span::Span| source[span.start as usize..span.end as usize].to_string();
    let mut default = program.body.iter().find_map(|statement| match statement {
        Statement::ExportDefaultDeclaration(export) => export.declaration.as_expression(),
        _ => None,
    })?;
    if let Expression::Identifier(identifier) = unwrap_expression(default) {
        default = variable_init(&program.body, identifier.name.as_str())?;
    }
    let Expression::CallExpression(call) = unwrap_expression(default) else {
        return None;
    };
    let Expression::ObjectExpression(definition) =
        unwrap_expression(call.arguments.first()?.as_expression()?)
    else {
        return None;
    };
    let (found, written) = match (
        object_member(definition, "actions"),
        object_member(definition, "setup"),
    ) {
        (Some(ObjectMember::Property(property)), _) => (
            object_of(&program.body, Some(&property.value))
                .map(|object| (&[][..], object))
                .or_else(|| returned_by(&property.value)),
            text(property.value.span()),
        ),
        (Some(ObjectMember::Method(method)), _) => {
            (returned_by_function(&method.value), text(method.value.span))
        }
        (None, Some(setup)) => {
            let (setup_returned, setup_span) = match setup {
                ObjectMember::Property(property) => {
                    (returned_by(&property.value), property.value.span())
                }
                ObjectMember::Method(method) => {
                    (returned_by_function(&method.value), method.value.span)
                }
            };
            match setup_returned {
                Some((statements, returned)) => match object_member(returned, "actions") {
                    None => return Some(ActionsRead::Known(Vec::new())),
                    Some(ObjectMember::Property(property)) => (
                        object_of(statements, Some(&property.value))
                            .map(|object| (statements, object)),
                        text(property.value.span()),
                    ),
                    Some(ObjectMember::Method(method)) => {
                        (returned_by_function(&method.value), text(method.value.span))
                    }
                },
                None => (None, text(setup_span)),
            }
        }
        (None, None) => return Some(ActionsRead::Known(Vec::new())),
    };
    let Some((statements, actions_object)) = found else {
        return Some(ActionsRead::Composed(written));
    };
    let mut bindings = top_level.clone();
    bindings.extend(collect_function_bindings(statements));
    let mut actions = Vec::new();
    for property in &actions_object.properties {
        match property {
            ObjectPropertyKind::ObjectProperty(property) => {
                let Some(name) = property_name(&property.key) else {
                    return Some(ActionsRead::Composed(written));
                };
                if !is_function_like_property(property, &bindings) {
                    return Some(ActionsRead::Composed(written));
                }
                actions.push(PageAction {
                    mode: infer_property_mode(property, &bindings),
                    name,
                });
            }
            ObjectPropertyKind::MethodProperty(method) => {
                let Some(name) = property_name(&method.key) else {
                    return Some(ActionsRead::Composed(written));
                };
                actions.push(PageAction {
                    mode: if method.value.generator {
                        PageActionMode::Stream
                    } else {
                        PageActionMode::Call
                    },
                    name,
                });
            }
            ObjectPropertyKind::SpreadProperty(_) => {
                return Some(ActionsRead::Composed(written));
            }
        }
    }
    Some(ActionsRead::Known(actions))
}

/// An object literal, or a variable in `statements` initialised with one.
fn object_of<'a>(
    statements: &'a [Statement<'a>],
    value: Option<&'a Expression<'a>>,
) -> Option<&'a oxc_ast::ast::ObjectExpression<'a>> {
    match value.map(unwrap_expression)? {
        Expression::ObjectExpression(object) => Some(&**object),
        Expression::Identifier(identifier) => {
            match variable_init(statements, identifier.name.as_str()).map(unwrap_expression) {
                Some(Expression::ObjectExpression(object)) => Some(&**object),
                _ => None,
            }
        }
        _ => None,
    }
}

fn returned_by_function<'a>(
    function: &'a oxc_ast::ast::Function<'a>,
) -> Option<(&'a [Statement<'a>], &'a oxc_ast::ast::ObjectExpression<'a>)> {
    let body = function.body.as_ref()?;
    Some((&body.statements[..], returned_object(&body.statements)?))
}

/// The object a function expression returns, with the statements of its body.
fn returned_by<'a>(
    value: &'a Expression<'a>,
) -> Option<(&'a [Statement<'a>], &'a oxc_ast::ast::ObjectExpression<'a>)> {
    match unwrap_expression(value) {
        Expression::FunctionExpression(function) => returned_by_function(function),
        Expression::ArrowFunctionExpression(arrow) => match arrow.get_function_body() {
            Some(body) => Some((&body.statements[..], returned_object(&body.statements)?)),
            None => match arrow.get_expression().map(unwrap_expression) {
                Some(Expression::ObjectExpression(object)) => Some((&[][..], &**object)),
                _ => None,
            },
        },
        _ => None,
    }
}

enum ObjectMember<'a> {
    Property(&'a oxc_ast::ast::ObjectProperty<'a>),
    Method(&'a oxc_ast::ast::ObjectMethodProperty<'a>),
}

fn object_member<'a>(
    object: &'a oxc_ast::ast::ObjectExpression<'a>,
    name: &str,
) -> Option<ObjectMember<'a>> {
    object
        .properties
        .iter()
        .find_map(|property| match property {
            ObjectPropertyKind::ObjectProperty(property)
                if property_name(&property.key).as_deref() == Some(name) =>
            {
                Some(ObjectMember::Property(property))
            }
            ObjectPropertyKind::MethodProperty(method)
                if property_name(&method.key).as_deref() == Some(name) =>
            {
                Some(ObjectMember::Method(method))
            }
            _ => None,
        })
}

fn returned_object<'a>(
    statements: &'a [Statement<'a>],
) -> Option<&'a oxc_ast::ast::ObjectExpression<'a>> {
    statements
        .iter()
        .rev()
        .find_map(|statement| match statement {
            Statement::ReturnStatement(ret) => match ret.argument.as_ref().map(unwrap_expression) {
                Some(Expression::ObjectExpression(object)) => Some(&**object),
                _ => None,
            },
            _ => None,
        })
}

fn variable_init<'a>(statements: &'a [Statement<'a>], name: &str) -> Option<&'a Expression<'a>> {
    statements.iter().find_map(|statement| {
        let Statement::VariableDeclaration(declaration) = statement else {
            return None;
        };
        declaration.declarations.iter().find_map(|declarator| {
            match (&declarator.id, &declarator.init) {
                (BindingPattern::BindingIdentifier(id), Some(init)) if id.name == name => {
                    Some(init)
                }
                _ => None,
            }
        })
    })
}

#[derive(Clone, Copy)]
struct FunctionBinding {
    is_generator: bool,
}

fn collect_top_level_function_bindings<'a>(
    program: &'a oxc_ast::ast::Program<'a>,
) -> HashMap<String, FunctionBinding> {
    collect_function_bindings(&program.body)
}

fn collect_function_bindings(statements: &[Statement<'_>]) -> HashMap<String, FunctionBinding> {
    let mut direct = HashMap::new();
    let mut aliases = HashMap::new();

    for statement in statements {
        match statement {
            Statement::FunctionDeclaration(function) => {
                let Some(identifier) = &function.id else {
                    continue;
                };
                direct.insert(
                    identifier.name.as_str().to_string(),
                    FunctionBinding {
                        is_generator: function.generator,
                    },
                );
            }
            Statement::VariableDeclaration(declaration) => {
                for declarator in &declaration.declarations {
                    let BindingPattern::BindingIdentifier(identifier) = &declarator.id else {
                        continue;
                    };
                    let Some(init) = declarator.init.as_ref().map(unwrap_expression) else {
                        continue;
                    };
                    match init {
                        Expression::FunctionExpression(function) => {
                            direct.insert(
                                identifier.name.as_str().to_string(),
                                FunctionBinding {
                                    is_generator: function.generator,
                                },
                            );
                        }
                        Expression::ArrowFunctionExpression(_) => {
                            direct.insert(
                                identifier.name.as_str().to_string(),
                                FunctionBinding {
                                    is_generator: false,
                                },
                            );
                        }
                        Expression::Identifier(target) => {
                            aliases.insert(
                                identifier.name.as_str().to_string(),
                                target.name.as_str().to_string(),
                            );
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    let mut resolved = direct.clone();
    for (alias, target) in aliases {
        let cursor = target.as_str();
        let mut visited = HashSet::new();
        // Resolves a single alias hop; the visited-set/while scaffold is kept
        // for future cycle-safe chain walking.
        #[allow(clippy::never_loop)]
        while visited.insert(cursor.to_string()) {
            if let Some(binding) = direct.get(cursor).copied() {
                resolved.insert(alias.clone(), binding);
                break;
            }
            let Some(next) = resolved
                .get(cursor)
                .copied()
                .or_else(|| direct.get(cursor).copied())
            else {
                break;
            };
            resolved.insert(alias.clone(), next);
            break;
        }
    }
    resolved
}

/// Every framework ships the same page-bridge metadata; the page runtime builds
/// the action functions from it.
pub(crate) fn bridge_metadata_script(actions: &[PageAction]) -> String {
    let metadata = bridge_metadata(actions);
    format!("window.__pageBridge = {metadata};")
}

pub(crate) fn bridge_metadata(actions: &[PageAction]) -> Value {
    let names = actions
        .iter()
        .map(|action| action.name.as_str())
        .collect::<Vec<_>>();
    let modes = actions
        .iter()
        .map(|action| (action.name.as_str(), action.mode.as_str()))
        .collect::<std::collections::BTreeMap<_, _>>();
    serde_json::json!({"__names": names, "__modes": modes})
}

fn infer_property_mode(
    property: &oxc_ast::ast::ObjectProperty<'_>,
    function_bindings: &HashMap<String, FunctionBinding>,
) -> PageActionMode {
    let generator = match unwrap_expression(&property.value) {
        Expression::FunctionExpression(function) => function.generator,
        Expression::Identifier(identifier) => function_bindings
            .get(identifier.name.as_str())
            .is_some_and(|binding| binding.is_generator),
        _ => false,
    };
    if generator {
        PageActionMode::Stream
    } else {
        PageActionMode::Call
    }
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

fn property_name(key: &PropertyKey<'_>) -> Option<String> {
    match key {
        PropertyKey::StaticIdentifier(identifier) => Some(identifier.name.as_str().to_string()),
        PropertyKey::StaticStringLiteral(literal) | PropertyKey::StringLiteral(literal) => {
            literal.value.as_str().map(str::to_owned)
        }
        _ => None,
    }
}

fn is_function_like_property(
    property: &oxc_ast::ast::ObjectProperty<'_>,
    function_bindings: &HashMap<String, FunctionBinding>,
) -> bool {
    match unwrap_expression(&property.value) {
        Expression::FunctionExpression(_) | Expression::ArrowFunctionExpression(_) => true,
        Expression::Identifier(identifier) => {
            function_bindings.contains_key(identifier.name.as_str())
        }
        _ => false,
    }
}

/// GPU pages build for development (source maps, hot swap, recorded inputs) in any dev
/// session, `--release` included, and outside one unless releasing.
fn gpu_dev_build(options: &BuildOptions) -> bool {
    options.dev_session || !options.release
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_release_dev_session_still_builds_gpu_pages_for_hot_swap() {
        let options = |dev_session, release| BuildOptions {
            dev_session,
            release,
            package: false,
            typecheck: false,
            progress: crate::lxapp::options::ProgressMode::Plain,
            inputs_record: None,
            messages: None,
        };
        assert!(super::gpu_dev_build(&options(true, true)));
        assert!(super::gpu_dev_build(&options(false, false)));
        assert!(!super::gpu_dev_build(&options(false, true)));
    }

    #[test]
    fn an_lxapp_with_webview_pages_only_ships_its_theme() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("lxapp.json"),
            r#"{ "appId": "web", "version": "1.0.0", "minRuntime": "0.41.0" }"#,
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("pages/home")).unwrap();
        fs::write(
            dir.path().join("pages/home/index.tsx"),
            "export default () => null;",
        )
        .unwrap();
        let project = Project::discover(dir.path()).unwrap();
        assert!(!crate::lxapp::framework::is_gpu_page(
            &project.root,
            &project.pages[0]
        ));
        assert_eq!(ship_theme(&project).unwrap(), Value::Null);

        let theme = dir.path().join(crate::theme::THEME_PATH);
        fs::write(&theme, r##"{ "accent": "#0f766e" }"##).unwrap();
        let looks = ship_theme(&project).unwrap();
        assert_eq!(looks["light"]["accent"], "#0f766e");
        let shipped = fs::read(project.output_dir.join(crate::theme::THEME_PATH)).unwrap();
        let shipped: lingxia_theme::Pack = serde_json::from_slice(&shipped).unwrap();
        assert_eq!(shipped.accent.unwrap().seed.hex(), "#0f766e");
        assert!(shipped.appearance.dark.contains_key("canvas"));

        // A theme that cannot ship stops the build before its pages are bundled.
        fs::write(&theme, "{").unwrap();
        let options = BuildOptions::cli(false, false, None).unwrap();
        let error = format!("{:#}", build(&project, &options, None).unwrap_err());
        assert!(error.contains(crate::theme::THEME_PATH), "{error}");
    }

    use super::*;
    use tempfile::tempdir;

    fn extract_action_modes(source: &str) -> Vec<(String, PageActionMode)> {
        let temp = tempdir().unwrap();
        let logic_path = temp.path().join("index.ts");
        fs::write(&logic_path, source).unwrap();
        let ActionsRead::Known(actions) = read_page_actions(Some(&logic_path)).unwrap() else {
            panic!("the source spells the actions out");
        };
        actions
            .into_iter()
            .map(|action| (action.name, action.mode))
            .collect()
    }

    fn create_project(root: &Path, framework: ProjectFramework, page: &str) -> Project {
        Project {
            root: root.to_path_buf(),
            kind: crate::lxapp::project::ProjectKind::LxApp,
            framework,
            output_dir: root.join("dist"),
            pages: vec![page.to_string()],
            page_names: Vec::new(),
            logic_entry: Some("logic.js".to_string()),
            plugin_id: None,
            package_name: None,
            version: "1.0.0".to_string(),
        }
    }

    #[test]
    fn logic_disabled_react_view_ignores_component_action_props() {
        let temp = tempdir().unwrap();
        let page_path = "pages/workspace/index.tsx";
        write_whitelist_entry(
            temp.path(),
            page_path,
            &["openWorkspace"],
            "actions.addEntry()",
        );

        let mut project = create_project(temp.path(), ProjectFramework::React, page_path);
        project.logic_entry = None;
        validate_component_view_bindings(&project, page_path, &[])
            .expect("logic-disabled views have no Page actions to forward");
    }

    #[test]
    fn async_void_actions_are_awaitable_calls() {
        let actions = extract_action_modes(
            r#"
            export default definePage({
              setup: () => ({
                actions: {
                  navigateToUIPage: async function (params) {
                    await lx.nav.go({ page: "ui", params: { type: "toast" } });
                  },
                },
              }),
            });
            "#,
        );

        assert_eq!(
            actions,
            vec![("navigateToUIPage".to_string(), PageActionMode::Call)]
        );
    }

    #[test]
    fn explicit_return_actions_are_call() {
        let actions = extract_action_modes(
            r#"
            export default definePage({
              setup: () => ({
                actions: {
                  updateNavigationBarTitle: function (options) {
                    return lx.navigationBar.update(options);
                  },
                  chooseToastIcon: async function () {
                    const result = await lx.ui.actionSheet({ items: [{ id: "a", label: "A" }, { id: "b", label: "B" }] });
                    return result;
                  },
                  directArrow: (payload) => lx.callSomething(payload)
                },
              }),
            });
            "#,
        );

        assert_eq!(
            actions,
            vec![
                ("updateNavigationBarTitle".to_string(), PageActionMode::Call),
                ("chooseToastIcon".to_string(), PageActionMode::Call),
                ("directArrow".to_string(), PageActionMode::Call),
            ]
        );
    }

    #[test]
    fn define_page_actions_come_from_what_setup_returns() {
        // Block-bodied setup, a named local action and an `actions` binding.
        let block = extract_action_modes(
            r#"
            import { definePage } from '@lingxia/logic';
            export default definePage({
              data: { n: 0 },
              setup(page) {
                async function* watch() { yield 1; }
                const actions = { inc() { page.update(d => { d.n += 1; }); }, watch };
                return { onLoad() {}, actions };
              },
            });
            "#,
        );
        assert_eq!(
            block,
            vec![
                ("inc".to_string(), PageActionMode::Call),
                ("watch".to_string(), PageActionMode::Stream),
            ]
        );
        // Expression-bodied arrow, through a named const default export.
        let arrow = extract_action_modes(
            r#"
            const page = definePage({ setup: (page) => ({ actions: { save: async () => {} } }) });
            export default page;
            "#,
        );
        assert_eq!(arrow, vec![("save".to_string(), PageActionMode::Call)]);
    }

    #[test]
    fn define_page_actions_come_from_the_actions_key() {
        let function = extract_action_modes(
            r#"
            export default definePage({
              data: { n: 0 },
              actions: page => ({ inc() { page.update(d => { d.n += 1; }); }, async *watch() { yield 1; } }),
            });
            "#,
        );
        assert_eq!(
            function,
            vec![
                ("inc".to_string(), PageActionMode::Call),
                ("watch".to_string(), PageActionMode::Stream),
            ]
        );
        let block = extract_action_modes(
            r#"
            export default definePage({ actions(page) { let n = 0; return { next: () => ++n }; } });
            "#,
        );
        assert_eq!(block, vec![("next".to_string(), PageActionMode::Call)]);
        let object = extract_action_modes(
            r#"
            const actions = { open: async () => {} };
            export default definePage({ actions });
            "#,
        );
        assert_eq!(object, vec![("open".to_string(), PageActionMode::Call)]);
    }

    fn read(source: &str) -> ActionsRead {
        let temp = tempdir().unwrap();
        let logic_path = temp.path().join("index.ts");
        fs::write(&logic_path, source).unwrap();
        read_page_actions(Some(&logic_path)).unwrap()
    }

    #[test]
    fn actions_the_source_does_not_spell_out_go_to_the_type_checker() {
        for (source, expression) in [
            (
                "export default definePage({ actions: page => ({ ...shared(page), own() {} }) });",
                "page => ({ ...shared(page), own() {} })",
            ),
            (
                "export default definePage({ actions: sharedActions(page) });",
                "sharedActions(page)",
            ),
            (
                "export default definePage({ actions: { [key]() {} } });",
                "{ [key]() {} }",
            ),
            (
                "import { tick } from './tick';\nexport default definePage({ actions: { tick } });",
                "{ tick }",
            ),
            (
                "export default definePage({ setup: page => makeSetup(page) });",
                "page => makeSetup(page)",
            ),
        ] {
            assert_eq!(
                read(source),
                ActionsRead::Composed(expression.to_string()),
                "{source}"
            );
        }
        assert_eq!(
            read("export default definePage({ actions: { ['ping']() {}, \"pong\"() {} } });"),
            ActionsRead::Known(vec![
                PageAction {
                    name: "ping".into(),
                    mode: PageActionMode::Call
                },
                PageAction {
                    name: "pong".into(),
                    mode: PageActionMode::Call
                },
            ])
        );
    }

    #[test]
    fn generator_actions_are_stream() {
        let actions = extract_action_modes(
            r#"
            export default definePage({
              setup: () => ({
                actions: {
                  watchMessages: async function* () {
                    yield "hello";
                  },
                },
              }),
            });
            "#,
        );

        assert_eq!(
            actions,
            vec![("watchMessages".to_string(), PageActionMode::Stream)]
        );
    }

    #[test]
    fn named_function_refs_are_extracted() {
        let actions = extract_action_modes(
            r#"
            async function navigateToUIPage() {
              await lx.nav.go({ page: "ui", params: { type: "toast" } });
            }

            const chooseToastIcon = async () => {
              const result = await lx.ui.actionSheet({ items: [{ id: "a", label: "A" }, { id: "b", label: "B" }] });
              return result;
            };

            const aliasedAction = chooseToastIcon;

            export default definePage({
              setup: () => ({
                onLoad() {},
                actions: { navigateToUIPage, chooseToastIcon, aliasedAction },
              }),
            });
            "#,
        );

        assert_eq!(
            actions,
            vec![
                ("navigateToUIPage".to_string(), PageActionMode::Call),
                ("chooseToastIcon".to_string(), PageActionMode::Call),
                ("aliasedAction".to_string(), PageActionMode::Call),
            ]
        );
    }

    #[test]
    fn a_field_the_source_cannot_prove_a_function_goes_to_the_type_checker() {
        let source = r#"
            const title = "demo";
            export default definePage({
              setup: () => ({ actions: { title, doWork() {} } }),
            });
            "#;
        assert_eq!(
            read(source),
            ActionsRead::Composed("{ title, doWork() {} }".to_string())
        );
    }

    #[test]
    fn bridge_metadata_includes_action_modes() {
        let script = bridge_metadata_script(&[
            PageAction {
                name: "confirmOrientation".to_string(),
                mode: PageActionMode::Call,
            },
            PageAction {
                name: "watchMessages".to_string(),
                mode: PageActionMode::Stream,
            },
        ]);

        assert!(script.contains("__names"));
        assert!(script.contains("__modes"));
        assert!(script.contains("\"confirmOrientation\":\"call\""));
        assert!(script.contains("\"watchMessages\":\"stream\""));
    }

    #[test]
    fn react_view_must_not_call_lx_directly() {
        let temp = tempdir().unwrap();
        let page_path = "pages/api/index.tsx";
        let full_path = temp.path().join(page_path);
        fs::create_dir_all(full_path.parent().unwrap()).unwrap();
        fs::write(
            &full_path,
            r#"
            export default function ApiPage() {
              return <button onClick={() => lx.ui.toast({ title: "bad" })}>bad</button>;
            }
            "#,
        )
        .unwrap();

        let mut project = create_project(temp.path(), ProjectFramework::React, page_path);
        project.logic_entry = None;
        let error = validate_component_view_bindings(&project, page_path, &[])
            .unwrap_err()
            .to_string();

        assert!(error.contains("must not call lx.* directly"));
        assert!(error.contains("lx.ui"));
    }

    #[test]
    fn react_view_missing_page_action_fails() {
        let temp = tempdir().unwrap();
        let page_path = "pages/api/index.tsx";
        let full_path = temp.path().join(page_path);
        fs::create_dir_all(full_path.parent().unwrap()).unwrap();
        fs::write(
            &full_path,
            r#"
            import { useView } from "@lingxia/sdk";

            export default function ApiPage() {
              const { actions } = useView();
              return <button onClick={() => actions.navigateToUIPage()}>go</button>;
            }
            "#,
        )
        .unwrap();

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        let error = validate_component_view_bindings(&project, page_path, &[])
            .unwrap_err()
            .to_string();

        assert!(error.contains("references missing page actions"));
        assert!(error.contains("navigateToUIPage"));
    }

    /// Build an entry that re-wraps `actions` into its own object and hands it
    /// to a child view, plus that child. `forwarded` is what the entry names.
    fn write_whitelist_entry(root: &Path, page_path: &str, forwarded: &[&str], child_calls: &str) {
        let full_path = root.join(page_path);
        fs::create_dir_all(full_path.parent().unwrap()).unwrap();
        let forwarded_lines = forwarded
            .iter()
            .map(|name| format!("{name}: actions.{name},"))
            .collect::<Vec<_>>()
            .join("\n            ");
        fs::write(
            &full_path,
            format!(
                r#"
            import {{ useView }} from "@lingxia/sdk";
            import ChildView from "./views/child-view";

            export default function Page() {{
              const {{ data, actions }} = useView();
              const page = {{
                data,
                actions: {{
            {forwarded_lines}
                }},
              }};
              return <ChildView page={{page}} />;
            }}
            "#
            ),
        )
        .unwrap();

        let child_path = full_path.parent().unwrap().join("views/child-view.tsx");
        fs::create_dir_all(child_path.parent().unwrap()).unwrap();
        fs::write(
            &child_path,
            format!(
                r#"
            export default function ChildView({{ page }}) {{
              const {{ actions }} = page;
              return <button onClick={{() => {child_calls}}}>go</button>;
            }}
            "#
            ),
        )
        .unwrap();
    }

    #[test]
    fn entry_whitelist_missing_a_child_action_fails_the_build() {
        let temp = tempdir().unwrap();
        let page_path = "pages/account/index.tsx";
        // The entry forwards `save` but the child also calls `invite` — exactly
        // the shape that type-checks and then does nothing when tapped.
        write_whitelist_entry(temp.path(), page_path, &["save"], "actions.invite()");

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        let error = validate_component_view_bindings(
            &project,
            page_path,
            &[
                PageAction {
                    name: "save".to_string(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "invite".to_string(),
                    mode: PageActionMode::Call,
                },
            ],
        )
        .unwrap_err()
        .to_string();

        assert!(
            error.contains("does not forward page actions its child views call: invite"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn children_reading_use_lx_page_themselves_need_no_forwarding() {
        let temp = tempdir().unwrap();
        let page_path = "pages/home/index.tsx";
        let entry = temp.path().join(page_path);
        fs::create_dir_all(entry.parent().unwrap().join("views")).unwrap();
        // The entry only picks a View; it never takes `actions`.
        fs::write(
            &entry,
            r#"
            import ChildView from "./views/child-view";
            export default function Page() {
              return <ChildView />;
            }
            "#,
        )
        .unwrap();
        fs::write(
            entry.parent().unwrap().join("views/child-view.tsx"),
            r#"
            import { useView } from "@lingxia/sdk";
            export default function ChildView() {
              const { actions } = useView();
              return <button onClick={() => actions.greet()}>go</button>;
            }
            "#,
        )
        .unwrap();

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        validate_component_view_bindings(
            &project,
            page_path,
            &[PageAction {
                name: "greet".to_string(),
                mode: PageActionMode::Call,
            }],
        )
        .unwrap();
    }

    #[test]
    fn entry_whitelist_covering_every_child_action_passes() {
        let temp = tempdir().unwrap();
        let page_path = "pages/account/index.tsx";
        write_whitelist_entry(
            temp.path(),
            page_path,
            &["save", "invite"],
            "actions.invite()",
        );

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        validate_component_view_bindings(
            &project,
            page_path,
            &[
                PageAction {
                    name: "save".to_string(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "invite".to_string(),
                    mode: PageActionMode::Call,
                },
            ],
        )
        .expect("a complete whitelist must build");
    }

    #[test]
    fn react_view_marks_used_page_actions() {
        let temp = tempdir().unwrap();
        let page_path = "pages/api/index.tsx";
        let full_path = temp.path().join(page_path);
        fs::create_dir_all(full_path.parent().unwrap()).unwrap();
        fs::write(
            &full_path,
            r#"
            import { useView } from "@lingxia/sdk";

            export default function ApiPage() {
              const { actions: pageActions } = useView();
              const { navigateToUIPage } = pageActions;
              return (
                <>
                  <button onClick={() => navigateToUIPage()}>go</button>
                  <button onClick={() => pageActions.openDeepSeek()}>deepseek</button>
                </>
              );
            }
            "#,
        )
        .unwrap();

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        let audit = validate_component_view_bindings(
            &project,
            page_path,
            &[
                PageAction {
                    name: "navigateToUIPage".to_string(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "openDeepSeek".to_string(),
                    mode: PageActionMode::Call,
                },
            ],
        )
        .unwrap();

        assert_eq!(
            audit.used_actions,
            BTreeSet::from(["navigateToUIPage".to_string(), "openDeepSeek".to_string()])
        );
    }

    fn write_file(root: &Path, relative: &str, contents: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn action(name: &str) -> PageAction {
        PageAction {
            name: name.to_string(),
            mode: PageActionMode::Call,
        }
    }

    const COMPOSITION_ROOT: &str = r#"
        import { useView } from "@lingxia/webview/react";
        import CompactView from "./views/compact-view";

        export default function Page() {
          const { data, actions } = useView();
          const page = { data, actions };
          return <CompactView page={page} />;
        }
        "#;

    #[test]
    fn composition_root_credits_actions_wired_in_the_views_it_renders() {
        let temp = tempdir().unwrap();
        let page_path = "pages/speedtest/index.tsx";
        write_file(temp.path(), page_path, COMPOSITION_ROOT);
        write_file(
            temp.path(),
            "pages/speedtest/views/compact-view.tsx",
            r#"
            import Chart from "../components/chart";

            export default function CompactView({ page }) {
              const { actions } = page;
              return (
                <>
                  <button onClick={() => actions.start()}>start</button>
                  <Chart actions={actions} />
                </>
              );
            }
            "#,
        );
        write_file(
            temp.path(),
            "pages/speedtest/components/chart.tsx",
            r#"
            export default function Chart({ actions }) {
              return <button onClick={() => actions.reset()}>reset</button>;
            }
            "#,
        );

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        let audit = validate_component_view_bindings(
            &project,
            page_path,
            &[action("start"), action("reset")],
        )
        .unwrap();

        assert!(audit.unused_reportable);
        assert_eq!(
            audit.used_actions,
            BTreeSet::from(["reset".to_string(), "start".to_string()])
        );
    }

    #[test]
    fn composition_root_still_reports_an_action_no_view_wires() {
        let temp = tempdir().unwrap();
        let page_path = "pages/wifi/index.tsx";
        write_file(temp.path(), page_path, COMPOSITION_ROOT);
        write_file(
            temp.path(),
            "pages/wifi/views/compact-view.tsx",
            r#"
            export default function CompactView({ page }) {
              return <button onClick={() => page.actions.save()}>save</button>;
            }
            "#,
        );

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        let audit = validate_component_view_bindings(
            &project,
            page_path,
            &[action("save"), action("back")],
        )
        .unwrap();

        assert!(audit.unused_reportable);
        assert_eq!(audit.used_actions, BTreeSet::from(["save".to_string()]));
    }

    #[test]
    fn an_unreadable_view_keeps_every_action_unjudged() {
        let temp = tempdir().unwrap();
        let page_path = "pages/wifi/index.tsx";
        write_file(temp.path(), page_path, COMPOSITION_ROOT);
        // Reachable but unparseable: usage may live in it, so nothing is dead.
        write_file(
            temp.path(),
            "pages/wifi/views/compact-view.tsx",
            "export default function CompactView({ page } {",
        );

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        let audit =
            validate_component_view_bindings(&project, page_path, &[action("save")]).unwrap();

        assert!(!audit.unused_reportable);
    }

    #[test]
    fn a_view_that_keeps_actions_to_itself_is_judged_alone() {
        let temp = tempdir().unwrap();
        let page_path = "pages/api/index.tsx";
        write_file(
            temp.path(),
            page_path,
            r#"
            import { useView } from "@lingxia/webview/react";

            export default function Page() {
              const { actions } = useView();
              return <button onClick={() => actions.run()}>run</button>;
            }
            "#,
        );

        let project = create_project(temp.path(), ProjectFramework::React, page_path);
        let audit =
            validate_component_view_bindings(&project, page_path, &[action("run"), action("idle")])
                .unwrap();

        assert!(audit.unused_reportable);
        assert_eq!(audit.used_actions, BTreeSet::from(["run".to_string()]));
    }
}
