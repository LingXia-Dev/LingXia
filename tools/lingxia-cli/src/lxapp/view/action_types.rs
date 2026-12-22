//! Page actions for pages whose Logic composes actions across helpers, spreads, or imports.
//!
//! Resolves composed `definePage({ actions / setup })` definitions statically in Rust using
//! `oxc_parser` and `oxc_resolver` — following spreads, local/imported functions, helper return
//! values, and TypeScript return type annotations — without spawning Node.js or TypeScript.
//! Only if an exotic type-level construct cannot be resolved statically AND the project has
//! TypeScript installed does it fall back to `ts_worker`.

use super::super::{page_types, typecheck};
use crate::lxapp::framework::{PageAction, PageActionMode, page_base};
use anyhow::{Context, Result, bail};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingPattern, Declaration, ExportDefaultDeclarationKind, Expression,
    ImportDeclarationSpecifier, ObjectPropertyKind, PropertyKey, Statement, TSFunctionType,
    TSInterfaceDeclaration, TSMethodSignatureKind, TSSignature, TSType, TSTypeName,
    VariableDeclarator,
};
use oxc_parser::Parser;
use oxc_resolver::{
    ResolveOptions, Resolver, TsconfigDiscovery, TsconfigOptions, TsconfigReferences,
};
use oxc_span::SourceType;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::super::ts_worker;

const CACHE: &str = "action-types.json";

#[derive(Clone, Serialize, Deserialize)]
struct Reply {
    #[serde(default)]
    actions: Vec<Found>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    name: Option<String>,
    files: Vec<PathBuf>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Found {
    name: String,
    stream: bool,
}

#[derive(Serialize, Deserialize)]
struct Cached {
    /// Each file of the graph and the SHA-256 of its content.
    hashes: BTreeMap<PathBuf, String>,
    reply: Reply,
}

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    /// The CLI and TypeScript versions the answers came from; any other reads as empty.
    version: String,
    pages: BTreeMap<PathBuf, Cached>,
}

/// A page whose actions are composed beyond a single inline object literal.
pub(crate) struct Composed<'a> {
    pub page: &'a str,
    pub logic: PathBuf,
}

fn hash(file: &Path) -> Option<String> {
    let bytes = std::fs::read(file).ok()?;
    let digest = sha2::Sha256::digest(&bytes);
    Some(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The tsconfigs that decide how the graph resolves.
fn configs(root: &Path) -> Vec<PathBuf> {
    [root.to_path_buf(), root.join(".lingxia")]
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("tsconfig") && name.ends_with(".json"))
        })
        .collect()
}

fn fresh(cached: &Cached) -> bool {
    !cached.hashes.is_empty()
        && cached
            .hashes
            .iter()
            .all(|(file, digest)| hash(file).as_deref() == Some(digest.as_str()))
}

/// Resolves composed page actions in Rust with Oxc first (zero Node.js), falling back to
/// `ts_worker` only for unresolved type-level constructs when TypeScript is installed.
pub(crate) fn actions(
    root: &Path,
    composed: &[Composed<'_>],
    cached: bool,
) -> Result<HashMap<String, Vec<PageAction>>> {
    if composed.is_empty() {
        return Ok(HashMap::new());
    }

    let mut found = HashMap::new();
    let mut unresolved: Vec<&Composed<'_>> = Vec::new();
    let mut oxc_problems = Vec::new();
    let mut resolver = OxcActionResolver::new(root);

    for page in composed {
        let name = page_base(page.page);
        match resolver.resolve_page(&page.logic) {
            OxcOutcome::Known(actions) => {
                found.insert(page.page.to_string(), actions);
            }
            OxcOutcome::NonFunction(field) => {
                oxc_problems.push(format!(
                    "{name}: actions must be statically known: write them in the object, or type the helper's return (`{field}` is not a function)"
                ));
            }
            OxcOutcome::NotDefinedPage => {
                unresolved.push(page);
            }
            OxcOutcome::Dynamic => {
                unresolved.push(page);
            }
        }
    }

    if !oxc_problems.is_empty() && unresolved.is_empty() {
        bail!("{}", oxc_problems.join("\n"));
    }
    if unresolved.is_empty() {
        return Ok(found);
    }

    // Fallback to TypeScript worker only if installed; otherwise report the static error cleanly
    // without requiring Node.js.
    let Ok(tsc) = typecheck::resolve_tsc(root) else {
        for page in unresolved {
            let name = page_base(page.page);
            oxc_problems.push(format!(
                "{name}: actions must be statically known: write them in the object, or type the helper's return (the actions have no fixed names)"
            ));
        }
        bail!("{}", oxc_problems.join("\n"));
    };
    let typescript = typecheck::supported_typescript(&tsc)?;
    let first_page = page_base(unresolved[0].page);
    let ts_version = std::fs::read(typescript.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|package| package["version"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let version = format!("{}+typescript-{ts_version}", env!("CARGO_PKG_VERSION"));
    let cache_path = root.join(".lingxia").join(CACHE);
    let mut cache: Cache = std::fs::read(&cache_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Cache>(&bytes).ok())
        .filter(|cache| cached && cache.version == version)
        .unwrap_or_default();
    cache.version = version;
    let stale: Vec<&Composed<'_>> = unresolved
        .iter()
        .copied()
        .filter(|page| !cache.pages.get(&page.logic).is_some_and(fresh))
        .collect();
    let mut answers: HashMap<PathBuf, Reply> = HashMap::new();
    if !stale.is_empty() {
        let logics: Vec<&Path> = stale.iter().map(|page| page.logic.as_path()).collect();
        let raw = ts_worker::action_types(root, typescript, &logics).map_err(|err| {
            anyhow::anyhow!("{first_page}: cannot read page actions with TypeScript:\n{err}")
        })?;
        answers = serde_json::from_value(raw).context("unreadable page action types")?;
        let configs = configs(root);
        for page in &stale {
            let Some(reply) = answers.get(&page.logic) else {
                continue;
            };
            if reply.error.is_some() {
                cache.pages.remove(&page.logic);
                continue;
            }
            let hashes = reply
                .files
                .iter()
                .chain(&configs)
                .filter_map(|file| Some((file.clone(), hash(file)?)))
                .collect();
            cache.pages.insert(
                page.logic.clone(),
                Cached {
                    hashes,
                    reply: reply.clone(),
                },
            );
        }
        if let Some(dir) = cache_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&cache_path, serde_json::to_vec(&cache)?);
    }

    let mut unprojected = Vec::new();
    let mut problems = oxc_problems;
    for page in unresolved {
        let reply = answers.remove(&page.logic).or_else(|| {
            cache
                .pages
                .get(&page.logic)
                .map(|cached| cached.reply.clone())
        });
        let name = page_base(page.page);
        match reply {
            None => problems.push(format!("{name}: TypeScript gave no answer for its actions")),
            Some(reply) if reply.error.as_deref() == Some("unprojected") => unprojected.push(page),
            Some(reply) => match answer(&name, reply) {
                Ok(actions) => {
                    found.insert(page.page.to_string(), actions);
                }
                Err(problem) => problems.push(problem),
            },
        }
    }
    if !unprojected.is_empty() {
        problems.push(unprojected_problem(root, &unprojected));
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(found)
}

// ---------------------------------------------------------------------------
// Cross-module Oxc static action resolver (zero Node.js)
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
enum OxcOutcome {
    Known(Vec<PageAction>),
    NonFunction(String),
    NotDefinedPage,
    Dynamic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FnKind {
    Call,
    Stream,
    NotFunction,
    Unknown,
}

impl FnKind {
    fn to_mode(self) -> Option<PageActionMode> {
        match self {
            FnKind::Call => Some(PageActionMode::Call),
            FnKind::Stream => Some(PageActionMode::Stream),
            FnKind::NotFunction | FnKind::Unknown => None,
        }
    }
}

struct OxcActionResolver {
    resolver: Resolver,
    sources: HashMap<PathBuf, String>,
}

impl OxcActionResolver {
    fn new(root: &Path) -> Self {
        let mut options = ResolveOptions::default()
            .with_condition_names(&["types", "import", "module", "default"])
            .with_builtin_modules(true);
        options.extensions = vec![
            ".ts".into(),
            ".tsx".into(),
            ".mts".into(),
            ".cts".into(),
            ".d.ts".into(),
            ".js".into(),
            ".jsx".into(),
            ".mjs".into(),
            ".cjs".into(),
        ];
        options.extension_alias = vec![
            (
                ".js".into(),
                vec![".ts".into(), ".tsx".into(), ".d.ts".into(), ".js".into()],
            ),
            (
                ".mjs".into(),
                vec![".mts".into(), ".d.mts".into(), ".mjs".into()],
            ),
            (
                ".cjs".into(),
                vec![".cts".into(), ".d.cts".into(), ".cjs".into()],
            ),
        ];
        let config_file = root.join("tsconfig.json");
        if config_file.is_file() {
            options.tsconfig = Some(TsconfigDiscovery::Manual(TsconfigOptions {
                config_file,
                references: TsconfigReferences::Auto,
            }));
        }
        Self {
            resolver: Resolver::new(options),
            sources: HashMap::new(),
        }
    }

    fn load_source(&mut self, path: &Path) -> Option<(PathBuf, String)> {
        let canonical = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(src) = self.sources.get(&canonical) {
            return Some((canonical, src.clone()));
        }
        let src = std::fs::read_to_string(&canonical).ok()?;
        self.sources.insert(canonical.clone(), src.clone());
        Some((canonical, src))
    }

    fn resolve_import(&self, from_file: &Path, specifier: &str) -> Option<PathBuf> {
        let res = self.resolver.resolve_file(from_file, specifier).ok()?;
        Some(dunce::canonicalize(res.path()).unwrap_or_else(|_| res.path().to_path_buf()))
    }

    fn resolve_page(&mut self, logic_path: &Path) -> OxcOutcome {
        let Some((path, source)) = self.load_source(logic_path) else {
            return OxcOutcome::Dynamic;
        };
        let Ok(source_type) = SourceType::from_path(&path) else {
            return OxcOutcome::Dynamic;
        };
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            return OxcOutcome::Dynamic;
        }
        let mut visited = HashSet::new();
        self.resolve_default_export(&path, &parsed.program, &mut visited)
    }

    fn resolve_default_export(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        visited: &mut HashSet<String>,
    ) -> OxcOutcome {
        let Some(default_decl) = program.body.iter().find_map(|stmt| match stmt {
            Statement::ExportDefaultDeclaration(exp) => Some(&exp.declaration),
            _ => None,
        }) else {
            return OxcOutcome::NotDefinedPage;
        };
        let Some(expr) = default_decl.as_expression() else {
            return OxcOutcome::NotDefinedPage;
        };
        let expr = unwrap_expr(expr);
        // Follow local const: `const page = definePage(...); export default page;`
        let expr = if let Expression::Identifier(id) = expr {
            find_var_init(&program.body, id.name.as_str())
                .map(unwrap_expr)
                .unwrap_or(expr)
        } else {
            expr
        };
        let Expression::CallExpression(call) = expr else {
            return OxcOutcome::NotDefinedPage;
        };
        let Some(first_arg) = call.arguments.first().and_then(|a| a.as_expression()) else {
            return OxcOutcome::NotDefinedPage;
        };
        let def_expr = unwrap_expr(first_arg);
        let def_expr = if let Expression::Identifier(id) = def_expr {
            find_var_init(&program.body, id.name.as_str())
                .map(unwrap_expr)
                .unwrap_or(def_expr)
        } else {
            def_expr
        };
        let Expression::ObjectExpression(definition) = def_expr else {
            return OxcOutcome::Dynamic;
        };

        if let Some(actions_member) = find_obj_member(definition, "actions") {
            let mut map = BTreeMap::new();
            let res = match actions_member {
                ObjMember::Property(actions_prop) => self.collect_actions_from_expr(
                    file,
                    program,
                    &[],
                    &actions_prop.value,
                    &mut map,
                    visited,
                    0,
                ),
                ObjMember::Method(actions_method) => self.collect_actions_from_fn(
                    file,
                    program,
                    &actions_method.value,
                    &mut map,
                    visited,
                    0,
                ),
            };
            return match res {
                Ok(()) => OxcOutcome::Known(
                    map.into_iter()
                        .map(|(name, mode)| PageAction { name, mode })
                        .collect(),
                ),
                Err(CollectErr::NonFunction(field)) => OxcOutcome::NonFunction(field),
                Err(CollectErr::Dynamic) => OxcOutcome::Dynamic,
            };
        }

        if let Some(setup_member) = find_obj_member(definition, "setup") {
            let mut map = BTreeMap::new();
            let res = match setup_member {
                ObjMember::Property(setup_prop) => self.collect_actions_from_setup_expr(
                    file,
                    program,
                    &[],
                    &setup_prop.value,
                    &mut map,
                    visited,
                    0,
                ),
                ObjMember::Method(setup_method) => self.collect_actions_from_setup_fn(
                    file,
                    program,
                    &setup_method.value,
                    &mut map,
                    visited,
                    0,
                ),
            };
            return match res {
                Ok(()) => OxcOutcome::Known(
                    map.into_iter()
                        .map(|(name, mode)| PageAction { name, mode })
                        .collect(),
                ),
                Err(CollectErr::NonFunction(field)) => OxcOutcome::NonFunction(field),
                Err(CollectErr::Dynamic) => OxcOutcome::Dynamic,
            };
        }

        OxcOutcome::Known(Vec::new())
    }

    fn collect_actions_from_setup_fn(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        f: &oxc_ast::ast::Function<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        if let Some(body) = &f.body
            && let Some(ret) = find_return_expr(&body.statements)
        {
            return self.collect_actions_from_setup_return(
                file,
                program,
                &body.statements,
                ret,
                out,
                visited,
                depth + 1,
            );
        }
        if let Some(ret_ty) = &f.return_type {
            return self.collect_actions_from_setup_type(
                file,
                program,
                &ret_ty.type_annotation,
                out,
                visited,
                depth + 1,
            );
        }
        Err(CollectErr::Dynamic)
    }

    fn collect_actions_from_setup_expr(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        local_stmts: &[Statement<'_>],
        expr: &Expression<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        if depth > 16 {
            return Err(CollectErr::Dynamic);
        }
        let expr = unwrap_expr(expr);
        match expr {
            Expression::FunctionExpression(f) => {
                self.collect_actions_from_setup_fn(file, program, f, out, visited, depth)
            }
            Expression::ArrowFunctionExpression(arrow) => {
                if let Some(body) = arrow.get_function_body() {
                    if let Some(ret) = find_return_expr(&body.statements) {
                        return self.collect_actions_from_setup_return(
                            file,
                            program,
                            &body.statements,
                            ret,
                            out,
                            visited,
                            depth + 1,
                        );
                    }
                } else if let Some(ret) = arrow.get_expression() {
                    return self.collect_actions_from_setup_return(
                        file,
                        program,
                        local_stmts,
                        ret,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                if let Some(ret_ty) = &arrow.return_type {
                    return self.collect_actions_from_setup_type(
                        file,
                        program,
                        &ret_ty.type_annotation,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                Err(CollectErr::Dynamic)
            }
            Expression::Identifier(id) => {
                let name = id.name.as_str();
                if let Some(init) =
                    find_var_init(local_stmts, name).or_else(|| find_var_init(&program.body, name))
                {
                    return self.collect_actions_from_setup_expr(
                        file,
                        program,
                        local_stmts,
                        init,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                if let Some(func) =
                    find_fn_decl(local_stmts, name).or_else(|| find_fn_decl(&program.body, name))
                {
                    if let Some(body) = &func.body
                        && let Some(ret) = find_return_expr(&body.statements)
                    {
                        return self.collect_actions_from_setup_return(
                            file,
                            program,
                            &body.statements,
                            ret,
                            out,
                            visited,
                            depth + 1,
                        );
                    }
                    if let Some(ret_ty) = &func.return_type {
                        return self.collect_actions_from_setup_type(
                            file,
                            program,
                            &ret_ty.type_annotation,
                            out,
                            visited,
                            depth + 1,
                        );
                    }
                }
                if let Some((specifier, imported)) = find_import(program, name) {
                    return self.collect_actions_from_imported_setup(
                        file,
                        &specifier,
                        &imported,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                Err(CollectErr::Dynamic)
            }
            _ => Err(CollectErr::Dynamic),
        }
    }

    fn collect_actions_from_setup_return(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        local_stmts: &[Statement<'_>],
        ret: &Expression<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        if depth > 16 {
            return Err(CollectErr::Dynamic);
        }
        let ret = unwrap_expr(ret);
        match ret {
            Expression::ObjectExpression(obj) => {
                let Some(actions_member) = find_obj_member(obj, "actions") else {
                    return Ok(());
                };
                match actions_member {
                    ObjMember::Property(actions_prop) => self.collect_actions_from_expr(
                        file,
                        program,
                        local_stmts,
                        &actions_prop.value,
                        out,
                        visited,
                        depth + 1,
                    ),
                    ObjMember::Method(actions_method) => self.collect_actions_from_fn(
                        file,
                        program,
                        &actions_method.value,
                        out,
                        visited,
                        depth + 1,
                    ),
                }
            }
            Expression::CallExpression(call) => {
                // `setup: page => makeSetup(page)`
                self.collect_actions_from_setup_call(
                    file,
                    program,
                    local_stmts,
                    &call.callee,
                    out,
                    visited,
                    depth + 1,
                )
            }
            Expression::Identifier(id) => {
                let name = id.name.as_str();
                if let Some(init) =
                    find_var_init(local_stmts, name).or_else(|| find_var_init(&program.body, name))
                {
                    return self.collect_actions_from_setup_return(
                        file,
                        program,
                        local_stmts,
                        init,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                Err(CollectErr::Dynamic)
            }
            _ => Err(CollectErr::Dynamic),
        }
    }

    fn collect_actions_from_setup_call(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        local_stmts: &[Statement<'_>],
        callee: &Expression<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        let Expression::Identifier(id) = unwrap_expr(callee) else {
            return Err(CollectErr::Dynamic);
        };
        let name = id.name.as_str();
        if let Some(func) =
            find_fn_decl(local_stmts, name).or_else(|| find_fn_decl(&program.body, name))
        {
            if let Some(body) = &func.body
                && let Some(ret) = find_return_expr(&body.statements)
            {
                return self.collect_actions_from_setup_return(
                    file,
                    program,
                    &body.statements,
                    ret,
                    out,
                    visited,
                    depth + 1,
                );
            }
            if let Some(ret_ty) = &func.return_type {
                return self.collect_actions_from_setup_type(
                    file,
                    program,
                    &ret_ty.type_annotation,
                    out,
                    visited,
                    depth + 1,
                );
            }
        }
        if let Some(init) =
            find_var_init(local_stmts, name).or_else(|| find_var_init(&program.body, name))
        {
            return self.collect_actions_from_setup_expr(
                file,
                program,
                local_stmts,
                init,
                out,
                visited,
                depth + 1,
            );
        }
        if let Some((specifier, imported)) = find_import(program, name) {
            return self.collect_actions_from_imported_setup(
                file,
                &specifier,
                &imported,
                out,
                visited,
                depth + 1,
            );
        }
        Err(CollectErr::Dynamic)
    }

    fn collect_actions_from_imported_setup(
        &mut self,
        from_file: &Path,
        specifier: &str,
        export_name: &str,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        let Some(target) = self.resolve_import(from_file, specifier) else {
            return Err(CollectErr::Dynamic);
        };
        let key = format!("setup:{}:{export_name}", target.display());
        if !visited.insert(key) {
            return Err(CollectErr::Dynamic);
        }
        let Some((path, source)) = self.load_source(&target) else {
            return Err(CollectErr::Dynamic);
        };
        let Ok(source_type) = SourceType::from_path(&path) else {
            return Err(CollectErr::Dynamic);
        };
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            return Err(CollectErr::Dynamic);
        }
        if let Some(func) = find_exported_fn(&parsed.program, export_name) {
            if let Some(body) = &func.body
                && let Some(ret) = find_return_expr(&body.statements)
            {
                return self.collect_actions_from_setup_return(
                    &path,
                    &parsed.program,
                    &body.statements,
                    ret,
                    out,
                    visited,
                    depth + 1,
                );
            }
            if let Some(ret_ty) = &func.return_type {
                return self.collect_actions_from_setup_type(
                    &path,
                    &parsed.program,
                    &ret_ty.type_annotation,
                    out,
                    visited,
                    depth + 1,
                );
            }
        }
        if let Some(init) = find_exported_var_init(&parsed.program, export_name) {
            return self.collect_actions_from_setup_expr(
                &path,
                &parsed.program,
                &[],
                init,
                out,
                visited,
                depth + 1,
            );
        }
        if let Some((re_spec, re_name)) = find_reexport(&parsed.program, export_name) {
            return self.collect_actions_from_imported_setup(
                &path,
                &re_spec,
                &re_name,
                out,
                visited,
                depth + 1,
            );
        }
        Err(CollectErr::Dynamic)
    }

    fn collect_actions_from_setup_type(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        ty: &TSType<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        if depth > 16 {
            return Err(CollectErr::Dynamic);
        }
        match unwrap_ts_type(ty) {
            TSType::TSTypeLiteral(lit) => {
                for sig in &lit.members {
                    if let TSSignature::TSPropertySignature(prop) = sig
                        && prop_key_name(&prop.key).as_deref() == Some("actions")
                        && let Some(ann) = &prop.type_annotation
                    {
                        return self.collect_actions_from_type(
                            file,
                            program,
                            &ann.type_annotation,
                            out,
                            visited,
                            depth + 1,
                        );
                    }
                }
                Ok(())
            }
            TSType::TSTypeReference(type_ref) => {
                let Some(name) = type_name_ident(&type_ref.type_name) else {
                    return Err(CollectErr::Dynamic);
                };
                if let Some(alias) = find_type_alias(&program.body, name) {
                    return self.collect_actions_from_setup_type(
                        file,
                        program,
                        &alias.type_annotation,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                if let Some(iface) = find_interface(&program.body, name) {
                    for sig in &iface.body.body {
                        if let TSSignature::TSPropertySignature(prop) = sig
                            && prop_key_name(&prop.key).as_deref() == Some("actions")
                            && let Some(ann) = &prop.type_annotation
                        {
                            return self.collect_actions_from_type(
                                file,
                                program,
                                &ann.type_annotation,
                                out,
                                visited,
                                depth + 1,
                            );
                        }
                    }
                    return Ok(());
                }
                Err(CollectErr::Dynamic)
            }
            _ => Err(CollectErr::Dynamic),
        }
    }

    fn collect_actions_from_fn(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        f: &oxc_ast::ast::Function<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        if let Some(body) = &f.body
            && let Some(ret) = find_return_expr(&body.statements)
        {
            return self.collect_actions_from_expr(
                file,
                program,
                &body.statements,
                ret,
                out,
                visited,
                depth + 1,
            );
        }
        if let Some(ret_ty) = &f.return_type {
            return self.collect_actions_from_type(
                file,
                program,
                &ret_ty.type_annotation,
                out,
                visited,
                depth + 1,
            );
        }
        Err(CollectErr::Dynamic)
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_actions_from_expr(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        local_stmts: &[Statement<'_>],
        expr: &Expression<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        if depth > 16 {
            return Err(CollectErr::Dynamic);
        }
        // Check explicit `as Type` / `satisfies Type` if inner fails.
        let unwrapped = unwrap_expr(expr);
        match unwrapped {
            Expression::ObjectExpression(obj) => {
                for prop in &obj.properties {
                    match prop {
                        ObjectPropertyKind::SpreadProperty(spread) => {
                            self.collect_actions_from_expr(
                                file,
                                program,
                                local_stmts,
                                &spread.argument,
                                out,
                                visited,
                                depth + 1,
                            )?;
                        }
                        ObjectPropertyKind::ObjectProperty(prop) => {
                            if prop.key.is_computed()
                                && !matches!(prop.key, PropertyKey::StringLiteral(_))
                            {
                                return Err(CollectErr::Dynamic);
                            }
                            let Some(name) = prop_key_name(&prop.key) else {
                                return Err(CollectErr::Dynamic);
                            };
                            let kind = self.classify_value_expr(
                                file,
                                program,
                                local_stmts,
                                &prop.value,
                                visited,
                                depth + 1,
                            );
                            match kind {
                                FnKind::Call => {
                                    out.insert(name, PageActionMode::Call);
                                }
                                FnKind::Stream => {
                                    out.insert(name, PageActionMode::Stream);
                                }
                                FnKind::NotFunction => return Err(CollectErr::NonFunction(name)),
                                FnKind::Unknown => return Err(CollectErr::Dynamic),
                            }
                        }
                        ObjectPropertyKind::MethodProperty(method) => {
                            if method.key.is_computed()
                                && !matches!(method.key, PropertyKey::StringLiteral(_))
                            {
                                return Err(CollectErr::Dynamic);
                            }
                            let Some(name) = prop_key_name(&method.key) else {
                                return Err(CollectErr::Dynamic);
                            };
                            match classify_fn_expr(&method.value) {
                                FnKind::Call => {
                                    out.insert(name, PageActionMode::Call);
                                }
                                FnKind::Stream => {
                                    out.insert(name, PageActionMode::Stream);
                                }
                                FnKind::NotFunction => return Err(CollectErr::NonFunction(name)),
                                FnKind::Unknown => return Err(CollectErr::Dynamic),
                            }
                        }
                    }
                }
                Ok(())
            }
            Expression::FunctionExpression(f) => {
                self.collect_actions_from_fn(file, program, f, out, visited, depth)
            }
            Expression::ArrowFunctionExpression(arrow) => {
                if let Some(body) = arrow.get_function_body() {
                    if let Some(ret) = find_return_expr(&body.statements) {
                        return self.collect_actions_from_expr(
                            file,
                            program,
                            &body.statements,
                            ret,
                            out,
                            visited,
                            depth + 1,
                        );
                    }
                } else if let Some(ret) = arrow.get_expression() {
                    return self.collect_actions_from_expr(
                        file,
                        program,
                        local_stmts,
                        ret,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                if let Some(ret_ty) = &arrow.return_type {
                    return self.collect_actions_from_type(
                        file,
                        program,
                        &ret_ty.type_annotation,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                Err(CollectErr::Dynamic)
            }
            Expression::Identifier(id) => {
                let name = id.name.as_str();
                if let Some(decl) = find_var_declarator(local_stmts, name)
                    .or_else(|| find_var_declarator(&program.body, name))
                {
                    if let Some(init) = &decl.init {
                        let res = self.collect_actions_from_expr(
                            file,
                            program,
                            local_stmts,
                            init,
                            out,
                            visited,
                            depth + 1,
                        );
                        if res.is_ok() || matches!(res, Err(CollectErr::NonFunction(_))) {
                            return res;
                        }
                    }
                    if let Some(ann) = &decl.type_annotation {
                        return self.collect_actions_from_type(
                            file,
                            program,
                            &ann.type_annotation,
                            out,
                            visited,
                            depth + 1,
                        );
                    }
                }
                if let Some((specifier, imported)) = find_import(program, name) {
                    return self.collect_actions_from_imported_value(
                        file,
                        &specifier,
                        &imported,
                        false,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                Err(CollectErr::Dynamic)
            }
            Expression::CallExpression(call) => self.collect_actions_from_call(
                file,
                program,
                local_stmts,
                &call.callee,
                out,
                visited,
                depth + 1,
            ),
            _ => {
                // If original expr had a type assertion (`x as MyActions`), try its type.
                if let Expression::TSAsExpression(ts_as) = expr {
                    return self.collect_actions_from_type(
                        file,
                        program,
                        &ts_as.type_annotation,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                Err(CollectErr::Dynamic)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_actions_from_call(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        local_stmts: &[Statement<'_>],
        callee: &Expression<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        let Expression::Identifier(id) = unwrap_expr(callee) else {
            return Err(CollectErr::Dynamic);
        };
        let name = id.name.as_str();
        if let Some(func) =
            find_fn_decl(local_stmts, name).or_else(|| find_fn_decl(&program.body, name))
        {
            if let Some(body) = &func.body
                && let Some(ret) = find_return_expr(&body.statements)
            {
                let res = self.collect_actions_from_expr(
                    file,
                    program,
                    &body.statements,
                    ret,
                    out,
                    visited,
                    depth + 1,
                );
                if res.is_ok() || matches!(res, Err(CollectErr::NonFunction(_))) {
                    return res;
                }
            }
            if let Some(ret_ty) = &func.return_type {
                return self.collect_actions_from_type(
                    file,
                    program,
                    &ret_ty.type_annotation,
                    out,
                    visited,
                    depth + 1,
                );
            }
        }
        if let Some(init) =
            find_var_init(local_stmts, name).or_else(|| find_var_init(&program.body, name))
        {
            return self.collect_actions_from_expr(
                file,
                program,
                local_stmts,
                init,
                out,
                visited,
                depth + 1,
            );
        }
        if let Some((specifier, imported)) = find_import(program, name) {
            return self.collect_actions_from_imported_value(
                file,
                &specifier,
                &imported,
                true,
                out,
                visited,
                depth + 1,
            );
        }
        Err(CollectErr::Dynamic)
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_actions_from_imported_value(
        &mut self,
        from_file: &Path,
        specifier: &str,
        export_name: &str,
        is_call: bool,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        let Some(target) = self.resolve_import(from_file, specifier) else {
            return Err(CollectErr::Dynamic);
        };
        let key = format!("val:{}:{export_name}:{is_call}", target.display());
        if !visited.insert(key) {
            return Err(CollectErr::Dynamic);
        }
        let Some((path, source)) = self.load_source(&target) else {
            return Err(CollectErr::Dynamic);
        };
        let Ok(source_type) = SourceType::from_path(&path) else {
            return Err(CollectErr::Dynamic);
        };
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            return Err(CollectErr::Dynamic);
        }
        if is_call && let Some(func) = find_exported_fn(&parsed.program, export_name) {
            if let Some(body) = &func.body
                && let Some(ret) = find_return_expr(&body.statements)
            {
                let res = self.collect_actions_from_expr(
                    &path,
                    &parsed.program,
                    &body.statements,
                    ret,
                    out,
                    visited,
                    depth + 1,
                );
                if res.is_ok() || matches!(res, Err(CollectErr::NonFunction(_))) {
                    return res;
                }
            }
            if let Some(ret_ty) = &func.return_type {
                return self.collect_actions_from_type(
                    &path,
                    &parsed.program,
                    &ret_ty.type_annotation,
                    out,
                    visited,
                    depth + 1,
                );
            }
        }
        if let Some(decl) = find_exported_var_declarator(&parsed.program, export_name) {
            if let Some(init) = &decl.init {
                let res = self.collect_actions_from_expr(
                    &path,
                    &parsed.program,
                    &[],
                    init,
                    out,
                    visited,
                    depth + 1,
                );
                if res.is_ok() || matches!(res, Err(CollectErr::NonFunction(_))) {
                    return res;
                }
            }
            if let Some(ann) = &decl.type_annotation {
                return self.collect_actions_from_type(
                    &path,
                    &parsed.program,
                    &ann.type_annotation,
                    out,
                    visited,
                    depth + 1,
                );
            }
        }
        if let Some((re_spec, re_name)) = find_reexport(&parsed.program, export_name) {
            return self.collect_actions_from_imported_value(
                &path,
                &re_spec,
                &re_name,
                is_call,
                out,
                visited,
                depth + 1,
            );
        }
        Err(CollectErr::Dynamic)
    }

    fn collect_actions_from_type(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        ty: &TSType<'_>,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        if depth > 16 {
            return Err(CollectErr::Dynamic);
        }
        match unwrap_ts_type(ty) {
            TSType::TSTypeLiteral(lit) => self.collect_actions_from_signatures(
                file,
                program,
                &lit.members,
                out,
                visited,
                depth,
            ),
            TSType::TSIntersectionType(inter) => {
                for part in &inter.types {
                    self.collect_actions_from_type(file, program, part, out, visited, depth + 1)?;
                }
                Ok(())
            }
            TSType::TSTypeReference(type_ref) => {
                let Some(name) = type_name_ident(&type_ref.type_name) else {
                    return Err(CollectErr::Dynamic);
                };
                if name == "Record" {
                    return Err(CollectErr::Dynamic);
                }
                if let Some(alias) = find_type_alias(&program.body, name) {
                    return self.collect_actions_from_type(
                        file,
                        program,
                        &alias.type_annotation,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                if let Some(iface) = find_interface(&program.body, name) {
                    return self.collect_actions_from_signatures(
                        file,
                        program,
                        &iface.body.body,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                if let Some((specifier, imported)) = find_import(program, name) {
                    return self.collect_actions_from_imported_type(
                        file,
                        &specifier,
                        &imported,
                        out,
                        visited,
                        depth + 1,
                    );
                }
                Err(CollectErr::Dynamic)
            }
            _ => Err(CollectErr::Dynamic),
        }
    }

    fn collect_actions_from_imported_type(
        &mut self,
        from_file: &Path,
        specifier: &str,
        export_name: &str,
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        let Some(target) = self.resolve_import(from_file, specifier) else {
            return Err(CollectErr::Dynamic);
        };
        let key = format!("type:{}:{export_name}", target.display());
        if !visited.insert(key) {
            return Err(CollectErr::Dynamic);
        }
        let Some((path, source)) = self.load_source(&target) else {
            return Err(CollectErr::Dynamic);
        };
        let Ok(source_type) = SourceType::from_path(&path) else {
            return Err(CollectErr::Dynamic);
        };
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            return Err(CollectErr::Dynamic);
        }
        if let Some(alias) = find_type_alias(&parsed.program.body, export_name) {
            return self.collect_actions_from_type(
                &path,
                &parsed.program,
                &alias.type_annotation,
                out,
                visited,
                depth + 1,
            );
        }
        if let Some(iface) = find_interface(&parsed.program.body, export_name) {
            return self.collect_actions_from_signatures(
                &path,
                &parsed.program,
                &iface.body.body,
                out,
                visited,
                depth + 1,
            );
        }
        Err(CollectErr::Dynamic)
    }

    fn collect_actions_from_signatures(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        members: &[TSSignature<'_>],
        out: &mut BTreeMap<String, PageActionMode>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> std::result::Result<(), CollectErr> {
        for member in members {
            match member {
                TSSignature::TSIndexSignature(_) => return Err(CollectErr::Dynamic),
                TSSignature::TSMethodSignature(method) => {
                    if method.kind != TSMethodSignatureKind::Method {
                        continue;
                    }
                    let Some(name) = prop_key_name(&method.key) else {
                        return Err(CollectErr::Dynamic);
                    };
                    let mode = method
                        .return_type
                        .as_ref()
                        .filter(|rt| is_async_iterable_type(&rt.type_annotation))
                        .map_or(PageActionMode::Call, |_| PageActionMode::Stream);
                    out.insert(name, mode);
                }
                TSSignature::TSPropertySignature(prop) => {
                    let Some(name) = prop_key_name(&prop.key) else {
                        return Err(CollectErr::Dynamic);
                    };
                    let Some(ann) = &prop.type_annotation else {
                        return Err(CollectErr::Dynamic);
                    };
                    match classify_ts_type(&ann.type_annotation) {
                        FnKind::Call => {
                            out.insert(name, PageActionMode::Call);
                        }
                        FnKind::Stream => {
                            out.insert(name, PageActionMode::Stream);
                        }
                        FnKind::NotFunction => return Err(CollectErr::NonFunction(name)),
                        FnKind::Unknown => {
                            // Try following a type reference alias for a function type.
                            if let TSType::TSTypeReference(tr) =
                                unwrap_ts_type(&ann.type_annotation)
                                && let Some(ref_name) = type_name_ident(&tr.type_name)
                                && let Some(alias) = find_type_alias(&program.body, ref_name)
                                && let Some(mode) =
                                    classify_ts_type(&alias.type_annotation).to_mode()
                            {
                                out.insert(name, mode);
                                continue;
                            }
                            let _ = (file, visited, depth);
                            return Err(CollectErr::Dynamic);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn classify_value_expr(
        &mut self,
        file: &Path,
        program: &oxc_ast::ast::Program<'_>,
        local_stmts: &[Statement<'_>],
        expr: &Expression<'_>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> FnKind {
        if depth > 16 {
            return FnKind::Unknown;
        }
        match unwrap_expr(expr) {
            Expression::FunctionExpression(f) => classify_fn_expr(f),
            Expression::ArrowFunctionExpression(arrow) => {
                if arrow
                    .return_type
                    .as_ref()
                    .is_some_and(|rt| is_async_iterable_type(&rt.type_annotation))
                {
                    FnKind::Stream
                } else {
                    FnKind::Call
                }
            }
            Expression::StringLiteral(_)
            | Expression::NumericLiteral(_)
            | Expression::BooleanLiteral(_)
            | Expression::NullLiteral(_)
            | Expression::BigIntLiteral(_)
            | Expression::TemplateLiteral(_)
            | Expression::ArrayExpression(_)
            | Expression::ObjectExpression(_) => FnKind::NotFunction,
            Expression::Identifier(id) => {
                let name = id.name.as_str();
                if let Some(func) =
                    find_fn_decl(local_stmts, name).or_else(|| find_fn_decl(&program.body, name))
                {
                    return classify_fn_expr(func);
                }
                if let Some(decl) = find_var_declarator(local_stmts, name)
                    .or_else(|| find_var_declarator(&program.body, name))
                {
                    if let Some(init) = &decl.init {
                        let k = self.classify_value_expr(
                            file,
                            program,
                            local_stmts,
                            init,
                            visited,
                            depth + 1,
                        );
                        if k != FnKind::Unknown {
                            return k;
                        }
                    }
                    if let Some(ann) = &decl.type_annotation {
                        return classify_ts_type(&ann.type_annotation);
                    }
                }
                if let Some((specifier, imported)) = find_import(program, name) {
                    return self.classify_imported_binding(
                        file,
                        &specifier,
                        &imported,
                        visited,
                        depth + 1,
                    );
                }
                FnKind::Unknown
            }
            Expression::CallExpression(call) => {
                // `makeAction(...)`: inspect callee's return expression or return type.
                let Expression::Identifier(id) = unwrap_expr(&call.callee) else {
                    return FnKind::Unknown;
                };
                let name = id.name.as_str();
                if let Some(func) =
                    find_fn_decl(local_stmts, name).or_else(|| find_fn_decl(&program.body, name))
                {
                    if let Some(body) = &func.body
                        && let Some(ret) = find_return_expr(&body.statements)
                    {
                        let k = self.classify_value_expr(
                            file,
                            program,
                            &body.statements,
                            ret,
                            visited,
                            depth + 1,
                        );
                        if k != FnKind::Unknown {
                            return k;
                        }
                    }
                    if let Some(rt) = &func.return_type {
                        return classify_ts_type(&rt.type_annotation);
                    }
                }
                FnKind::Unknown
            }
            _ => FnKind::Unknown,
        }
    }

    fn classify_imported_binding(
        &mut self,
        from_file: &Path,
        specifier: &str,
        export_name: &str,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> FnKind {
        let Some(target) = self.resolve_import(from_file, specifier) else {
            return FnKind::Unknown;
        };
        let key = format!("bind:{}:{export_name}", target.display());
        if !visited.insert(key) {
            return FnKind::Unknown;
        }
        let Some((path, source)) = self.load_source(&target) else {
            return FnKind::Unknown;
        };
        let Ok(source_type) = SourceType::from_path(&path) else {
            return FnKind::Unknown;
        };
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            return FnKind::Unknown;
        }
        if let Some(func) = find_exported_fn(&parsed.program, export_name) {
            return classify_fn_expr(func);
        }
        if let Some(decl) = find_exported_var_declarator(&parsed.program, export_name) {
            if let Some(init) = &decl.init {
                let k =
                    self.classify_value_expr(&path, &parsed.program, &[], init, visited, depth + 1);
                if k != FnKind::Unknown {
                    return k;
                }
            }
            if let Some(ann) = &decl.type_annotation {
                return classify_ts_type(&ann.type_annotation);
            }
        }
        if let Some((re_spec, re_name)) = find_reexport(&parsed.program, export_name) {
            return self.classify_imported_binding(&path, &re_spec, &re_name, visited, depth + 1);
        }
        FnKind::Unknown
    }
}

enum CollectErr {
    NonFunction(String),
    Dynamic,
}

fn unwrap_expr<'a>(expr: &'a Expression<'a>) -> &'a Expression<'a> {
    match expr {
        Expression::ParenthesizedExpression(e) => unwrap_expr(&e.expression),
        Expression::TSAsExpression(e) => unwrap_expr(&e.expression),
        Expression::TSSatisfiesExpression(e) => unwrap_expr(&e.expression),
        Expression::TSTypeAssertion(e) => unwrap_expr(&e.expression),
        Expression::TSNonNullExpression(e) => unwrap_expr(&e.expression),
        _ => expr,
    }
}

fn unwrap_ts_type<'a>(ty: &'a TSType<'a>) -> &'a TSType<'a> {
    match ty {
        TSType::TSParenthesizedType(p) => unwrap_ts_type(&p.type_annotation),
        _ => ty,
    }
}

fn type_name_ident<'a>(name: &'a TSTypeName<'a>) -> Option<&'a str> {
    match name {
        TSTypeName::IdentifierReference(id) => Some(id.name.as_str()),
        _ => None,
    }
}

fn is_async_iterable_type(ty: &TSType<'_>) -> bool {
    match unwrap_ts_type(ty) {
        TSType::TSTypeReference(tr) => type_name_ident(&tr.type_name).is_some_and(|n| {
            matches!(
                n,
                "AsyncGenerator" | "AsyncIterable" | "AsyncIterableIterator"
            )
        }),
        _ => false,
    }
}

fn classify_fn_expr(func: &oxc_ast::ast::Function<'_>) -> FnKind {
    if func.generator
        || func
            .return_type
            .as_ref()
            .is_some_and(|rt| is_async_iterable_type(&rt.type_annotation))
    {
        FnKind::Stream
    } else {
        FnKind::Call
    }
}

fn classify_ts_type(ty: &TSType<'_>) -> FnKind {
    match unwrap_ts_type(ty) {
        TSType::TSFunctionType(fn_ty) => classify_ts_fn_type(fn_ty),
        TSType::TSStringKeyword(_)
        | TSType::TSNumberKeyword(_)
        | TSType::TSBooleanKeyword(_)
        | TSType::TSNullKeyword(_)
        | TSType::TSUndefinedKeyword(_)
        | TSType::TSLiteralType(_)
        | TSType::TSArrayType(_)
        | TSType::TSTupleType(_) => FnKind::NotFunction,
        TSType::TSTypeLiteral(lit) => {
            for member in &lit.members {
                if let TSSignature::TSCallSignatureDeclaration(call) = member {
                    return call
                        .return_type
                        .as_ref()
                        .filter(|rt| is_async_iterable_type(&rt.type_annotation))
                        .map_or(FnKind::Call, |_| FnKind::Stream);
                }
            }
            FnKind::NotFunction
        }
        _ => FnKind::Unknown,
    }
}

fn classify_ts_fn_type(fn_ty: &TSFunctionType<'_>) -> FnKind {
    if is_async_iterable_type(&fn_ty.return_type.type_annotation) {
        FnKind::Stream
    } else {
        FnKind::Call
    }
}

fn prop_key_name(key: &PropertyKey<'_>) -> Option<String> {
    match key {
        PropertyKey::StaticIdentifier(id) => Some(id.name.as_str().to_string()),
        PropertyKey::StaticStringLiteral(lit) | PropertyKey::StringLiteral(lit) => {
            lit.value.as_str().map(str::to_owned)
        }
        _ => None,
    }
}

enum ObjMember<'a> {
    Property(&'a oxc_ast::ast::ObjectProperty<'a>),
    Method(&'a oxc_ast::ast::ObjectMethodProperty<'a>),
}

fn find_obj_member<'a>(
    obj: &'a oxc_ast::ast::ObjectExpression<'a>,
    name: &str,
) -> Option<ObjMember<'a>> {
    obj.properties.iter().find_map(|p| match p {
        ObjectPropertyKind::ObjectProperty(p) if prop_key_name(&p.key).as_deref() == Some(name) => {
            Some(ObjMember::Property(p))
        }
        ObjectPropertyKind::MethodProperty(m) if prop_key_name(&m.key).as_deref() == Some(name) => {
            Some(ObjMember::Method(m))
        }
        _ => None,
    })
}

fn find_return_expr<'a>(stmts: &'a [Statement<'a>]) -> Option<&'a Expression<'a>> {
    stmts.iter().rev().find_map(|stmt| match stmt {
        Statement::ReturnStatement(ret) => ret.argument.as_ref(),
        _ => None,
    })
}

fn find_var_declarator<'a>(
    stmts: &'a [Statement<'a>],
    name: &str,
) -> Option<&'a VariableDeclarator<'a>> {
    stmts.iter().find_map(|stmt| {
        let decl = match stmt {
            Statement::VariableDeclaration(d) => d,
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::VariableDeclaration(d) => d,
                _ => return None,
            },
            _ => return None,
        };
        decl.declarations.iter().find(
            |d| matches!(&d.id, BindingPattern::BindingIdentifier(id) if id.name.as_str() == name),
        )
    })
}

fn find_var_init<'a>(stmts: &'a [Statement<'a>], name: &str) -> Option<&'a Expression<'a>> {
    find_var_declarator(stmts, name)?.init.as_ref()
}

fn find_fn_decl<'a>(
    stmts: &'a [Statement<'a>],
    name: &str,
) -> Option<&'a oxc_ast::ast::Function<'a>> {
    stmts.iter().find_map(|stmt| {
        let func = match stmt {
            Statement::FunctionDeclaration(f) => f,
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::FunctionDeclaration(f) => f,
                _ => return None,
            },
            _ => return None,
        };
        func.id
            .as_ref()
            .filter(|id| id.name.as_str() == name)
            .map(|_| &**func)
    })
}

fn find_type_alias<'a>(
    stmts: &'a [Statement<'a>],
    name: &str,
) -> Option<&'a oxc_ast::ast::TSTypeAliasDeclaration<'a>> {
    stmts.iter().find_map(|stmt| {
        let alias = match stmt {
            Statement::TSTypeAliasDeclaration(a) => a,
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::TSTypeAliasDeclaration(a) => a,
                _ => return None,
            },
            _ => return None,
        };
        (alias.id.name.as_str() == name).then_some(&**alias)
    })
}

fn find_interface<'a>(
    stmts: &'a [Statement<'a>],
    name: &str,
) -> Option<&'a TSInterfaceDeclaration<'a>> {
    stmts.iter().find_map(|stmt| {
        let iface = match stmt {
            Statement::TSInterfaceDeclaration(i) => i,
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::TSInterfaceDeclaration(i) => i,
                _ => return None,
            },
            _ => return None,
        };
        (iface.id.name.as_str() == name).then_some(&**iface)
    })
}

fn find_import(program: &oxc_ast::ast::Program<'_>, local_name: &str) -> Option<(String, String)> {
    for stmt in &program.body {
        let Statement::ImportDeclaration(decl) = stmt else {
            continue;
        };
        let Some(specs) = &decl.specifiers else {
            continue;
        };
        for spec in specs {
            match spec {
                ImportDeclarationSpecifier::ImportSpecifier(s)
                    if s.local.name.as_str() == local_name =>
                {
                    let imported = match &s.imported {
                        oxc_ast::ast::ModuleExportName::IdentifierName(id) => {
                            id.name.as_str().to_string()
                        }
                        oxc_ast::ast::ModuleExportName::IdentifierReference(id) => {
                            id.name.as_str().to_string()
                        }
                        oxc_ast::ast::ModuleExportName::StringLiteral(lit) => {
                            lit.value.as_str()?.to_string()
                        }
                    };
                    return Some((decl.source.value.as_str()?.to_string(), imported));
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(s)
                    if s.local.name.as_str() == local_name =>
                {
                    return Some((
                        decl.source.value.as_str()?.to_string(),
                        "default".to_string(),
                    ));
                }
                _ => {}
            }
        }
    }
    None
}

fn find_exported_fn<'a>(
    program: &'a oxc_ast::ast::Program<'a>,
    export_name: &str,
) -> Option<&'a oxc_ast::ast::Function<'a>> {
    if export_name == "default" {
        for stmt in &program.body {
            if let Statement::ExportDefaultDeclaration(exp) = stmt {
                match &exp.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) => return Some(f),
                    ExportDefaultDeclarationKind::Identifier(id) => {
                        return find_fn_decl(&program.body, id.name.as_str());
                    }
                    _ => {}
                }
            }
        }
        return None;
    }
    if let Some(f) = find_fn_decl(&program.body, export_name) {
        return Some(f);
    }
    for stmt in &program.body {
        if let Statement::ExportNamedDeclaration(exp) = stmt {
            for spec in &exp.specifiers {
                let exported = match &spec.exported {
                    oxc_ast::ast::ModuleExportName::IdentifierName(id) => Some(id.name.as_str()),
                    oxc_ast::ast::ModuleExportName::IdentifierReference(id) => {
                        Some(id.name.as_str())
                    }
                    oxc_ast::ast::ModuleExportName::StringLiteral(lit) => lit.value.as_str(),
                };
                if exported == Some(export_name) {
                    let local = match &spec.local {
                        oxc_ast::ast::ModuleExportName::IdentifierName(id) => id.name.as_str(),
                        oxc_ast::ast::ModuleExportName::IdentifierReference(id) => id.name.as_str(),
                        oxc_ast::ast::ModuleExportName::StringLiteral(lit) => lit.value.as_str()?,
                    };
                    return find_fn_decl(&program.body, local);
                }
            }
        }
    }
    None
}

fn find_exported_var_declarator<'a>(
    program: &'a oxc_ast::ast::Program<'a>,
    export_name: &str,
) -> Option<&'a VariableDeclarator<'a>> {
    if export_name == "default" {
        for stmt in &program.body {
            if let Statement::ExportDefaultDeclaration(exp) = stmt
                && let ExportDefaultDeclarationKind::Identifier(id) = &exp.declaration
            {
                return find_var_declarator(&program.body, id.name.as_str());
            }
        }
        return None;
    }
    if let Some(d) = find_var_declarator(&program.body, export_name) {
        return Some(d);
    }
    for stmt in &program.body {
        if let Statement::ExportNamedDeclaration(exp) = stmt {
            for spec in &exp.specifiers {
                let exported = match &spec.exported {
                    oxc_ast::ast::ModuleExportName::IdentifierName(id) => Some(id.name.as_str()),
                    oxc_ast::ast::ModuleExportName::IdentifierReference(id) => {
                        Some(id.name.as_str())
                    }
                    oxc_ast::ast::ModuleExportName::StringLiteral(lit) => lit.value.as_str(),
                };
                if exported == Some(export_name) {
                    let local = match &spec.local {
                        oxc_ast::ast::ModuleExportName::IdentifierName(id) => id.name.as_str(),
                        oxc_ast::ast::ModuleExportName::IdentifierReference(id) => id.name.as_str(),
                        oxc_ast::ast::ModuleExportName::StringLiteral(lit) => lit.value.as_str()?,
                    };
                    return find_var_declarator(&program.body, local);
                }
            }
        }
    }
    None
}

fn find_exported_var_init<'a>(
    program: &'a oxc_ast::ast::Program<'a>,
    export_name: &str,
) -> Option<&'a Expression<'a>> {
    find_exported_var_declarator(program, export_name)?
        .init
        .as_ref()
}

fn find_reexport(
    program: &oxc_ast::ast::Program<'_>,
    export_name: &str,
) -> Option<(String, String)> {
    for stmt in &program.body {
        let Statement::ExportFromDeclaration(exp) = stmt else {
            continue;
        };
        for spec in &exp.specifiers {
            let exported = match &spec.exported {
                oxc_ast::ast::ModuleExportName::IdentifierName(id) => Some(id.name.as_str()),
                oxc_ast::ast::ModuleExportName::IdentifierReference(id) => Some(id.name.as_str()),
                oxc_ast::ast::ModuleExportName::StringLiteral(lit) => lit.value.as_str(),
            };
            if exported == Some(export_name) {
                let local = match &spec.local {
                    oxc_ast::ast::ModuleExportName::IdentifierName(id) => {
                        id.name.as_str().to_string()
                    }
                    oxc_ast::ast::ModuleExportName::IdentifierReference(id) => {
                        id.name.as_str().to_string()
                    }
                    oxc_ast::ast::ModuleExportName::StringLiteral(lit) => {
                        lit.value.as_str()?.to_string()
                    }
                };
                return Some((exp.source.value.as_str()?.to_string(), local));
            }
        }
    }
    None
}

/// Pages listed in one problem before the rest are counted.
const LISTED: usize = 5;

/// One problem for every page no tsconfig project reaches, with the fix for this project's wiring.
fn unprojected_problem(root: &Path, pages: &[&Composed<'_>]) -> String {
    let mut lines = vec![if pages.len() == 1 {
        "A page composes its actions, which the build reads with TypeScript, \
         but no tsconfig project includes its Logic module:"
            .to_string()
    } else {
        format!(
            "{} pages compose their actions, which the build reads with TypeScript, \
             but no tsconfig project includes their Logic modules:",
            pages.len()
        )
    }];
    for page in pages.iter().take(LISTED) {
        let file = page.logic.strip_prefix(root).unwrap_or(&page.logic);
        lines.push(format!("  {} ({})", page_base(page.page), file.display()));
    }
    if pages.len() > LISTED {
        lines.push(format!("  and {} more", pages.len() - LISTED));
    }
    lines.push(if page_types::references_generated_projects(root) {
        format!(
            "Move {} under pages/ or logic/: the Logic project includes those.",
            if pages.len() == 1 { "it" } else { "them" }
        )
    } else {
        format!(
            "tsconfig.json does not reference the projects LingXia generates. Make it:\n{}",
            page_types::ROOT_TSCONFIG.trim_end()
        )
    });
    lines.join("\n")
}

fn answer(name: &str, reply: Reply) -> std::result::Result<Vec<PageAction>, String> {
    match reply.error.as_deref() {
        None => Ok(reply
            .actions
            .into_iter()
            .map(|found| PageAction {
                name: found.name,
                mode: if found.stream {
                    PageActionMode::Stream
                } else {
                    PageActionMode::Call
                },
            })
            .collect()),
        Some("unknown") => Err(format!(
            "{name}: actions must be statically known: write them in the object, or type the helper's return ({})",
            match reply.name {
                Some(action) => format!("`{action}` is not a function"),
                None => "the actions have no fixed names".to_string(),
            }
        )),
        Some(_) => Err(format!(
            "{name}: the Logic module must `export default definePage({{ … }})` from '@lingxia/logic'"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oxc_resolves_composed_spread_imported_and_setup_actions_without_node() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("pages/home")).unwrap();
        std::fs::create_dir_all(root.join("logic")).unwrap();

        std::fs::write(
            root.join("logic/shared.ts"),
            r#"
export function sharedActions(page: any) {
  return {
    save: async () => {},
    async *watch() { yield 1; },
  };
}
export async function tick() {}
export function makeSetup(page: any) {
  return {
    onLoad() {},
    actions: {
      ...sharedActions(page),
      tick,
    },
  };
}
"#,
        )
        .unwrap();

        // Case 1: spread helper + imported action + local action
        let p1 = root.join("pages/home/index.ts");
        std::fs::write(
            &p1,
            r#"
import { sharedActions, tick } from '../../logic/shared';
export default definePage({
  actions: page => ({
    ...sharedActions(page),
    tick,
    own() {},
  }),
});
"#,
        )
        .unwrap();

        // Case 2: setup delegates to imported helper
        std::fs::create_dir_all(root.join("pages/detail")).unwrap();
        let p2 = root.join("pages/detail/index.ts");
        std::fs::write(
            &p2,
            r#"
import { makeSetup } from '../../logic/shared';
export default definePage({
  setup: page => makeSetup(page),
});
"#,
        )
        .unwrap();

        // Note: NO node_modules / NO typescript installed in `root`!
        let resolved = actions(
            root,
            &[
                Composed {
                    page: "pages/home/index.tsx",
                    logic: p1,
                },
                Composed {
                    page: "pages/detail/index.tsx",
                    logic: p2,
                },
            ],
            false,
        )
        .expect("Oxc must resolve composed actions without Node or TypeScript");

        assert_eq!(
            resolved["pages/home/index.tsx"],
            vec![
                PageAction {
                    name: "own".into(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "save".into(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "tick".into(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "watch".into(),
                    mode: PageActionMode::Stream,
                },
            ]
        );
        assert_eq!(
            resolved["pages/detail/index.tsx"],
            vec![
                PageAction {
                    name: "save".into(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "tick".into(),
                    mode: PageActionMode::Call,
                },
                PageAction {
                    name: "watch".into(),
                    mode: PageActionMode::Stream,
                },
            ]
        );
    }

    #[test]
    fn oxc_rejects_non_function_action_field_without_node() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("pages/bad")).unwrap();
        let p = root.join("pages/bad/index.ts");
        std::fs::write(
            &p,
            r#"
const title = "demo";
export default definePage({
  setup: () => ({ actions: { title, doWork() {} } }),
});
"#,
        )
        .unwrap();
        let err = actions(
            root,
            &[Composed {
                page: "pages/bad/index.tsx",
                logic: p,
            }],
            false,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("`title` is not a function"), "{err}");
    }

    #[test]
    fn unreached_pages_are_one_problem_with_the_wiring_fix() {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..7).map(|n| format!("pages/p{n}/index")).collect();
        let pages: Vec<Composed<'_>> = names
            .iter()
            .map(|page| Composed {
                page,
                logic: dir.path().join(format!("{page}.ts")),
            })
            .collect();
        let refs: Vec<&Composed<'_>> = pages.iter().collect();
        let problem = unprojected_problem(dir.path(), &refs);
        let lines: Vec<&str> = problem.lines().collect();
        assert!(
            lines[0].starts_with("7 pages compose their actions"),
            "{problem}"
        );
        assert_eq!(
            lines[1],
            format!(
                "  pages/p0/index ({})",
                Path::new("pages/p0/index.ts").display()
            )
        );
        assert_eq!(lines[6], "  and 2 more");
        assert!(
            lines[7].starts_with("tsconfig.json does not reference the projects"),
            "{problem}"
        );

        std::fs::write(dir.path().join("tsconfig.json"), page_types::ROOT_TSCONFIG).unwrap();
        let problem = unprojected_problem(dir.path(), &refs[..1]);
        assert!(
            problem.starts_with("A page composes its actions"),
            "{problem}"
        );
        assert!(
            problem.ends_with("Move it under pages/ or logic/: the Logic project includes those."),
            "{problem}"
        );
    }

    #[test]
    fn an_answer_stands_only_while_its_graph_has_the_same_content() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("shared.ts");
        std::fs::write(&file, "export const a = 1;").unwrap();
        let when = std::fs::metadata(&file).unwrap().modified().unwrap();
        let cached = Cached {
            hashes: BTreeMap::from([(file.clone(), hash(&file).unwrap())]),
            reply: Reply {
                actions: Vec::new(),
                error: None,
                name: None,
                files: vec![file.clone()],
            },
        };
        assert!(fresh(&cached));
        // Same length, same modification time, different content.
        std::fs::write(&file, "export const b = 1;").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(when)
            .unwrap();
        assert!(!fresh(&cached));
        std::fs::remove_file(&file).unwrap();
        assert!(!fresh(&cached));
    }
}
