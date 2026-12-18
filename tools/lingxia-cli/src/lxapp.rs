mod boundary;
mod build;
mod bundle;
mod framework;
mod hardening;
mod i18n;
mod logic;
mod native_client;
mod options;
mod package;
pub(crate) mod page_config;
mod page_types;
mod project;
mod regex_lowering;
mod renderer;
mod ts_worker;
mod typecheck;
pub(crate) mod view;
mod webview_use;

use anyhow::Result;
use std::path::Path;

pub(crate) use bundle::is_built_bundle_dir;
pub(crate) use framework::ProjectFramework;
pub(crate) use framework::VIEW_MODULE_HEADER;
pub(crate) use logic::{
    MocksBundle, build_grants, build_mocks, grants_entry, grants_keys, plugin_exports,
};
pub use native_client::{NativeClient, NativeClientStatus};
pub use options::BuildOptions;
#[cfg(test)]
pub(crate) use page_types::ROOT_TSCONFIG;
pub(crate) use project::{Project, declared_languages, read_manifest};
pub(crate) use view::load_local_plugin_overrides;
pub(crate) use view::stamp_output_html;
pub(crate) use webview_use::webview_use;

/// What `.lingxia/` holds for editors and `tsc` before any build: theme tokens, page types and
/// native clients.
pub(crate) fn generate_types(project: &Project) -> Result<NativeClient> {
    generate_page_types(project)?;
    native_client::generate(project)
}

/// [`generate_types`] without the native clients.
pub(crate) fn generate_page_types(project: &Project) -> Result<()> {
    crate::theme::tokens::write(&project.root)?;
    page_types::generate(project)
}

pub(crate) fn check_plugin_api_compat(
    cwd: &Path,
    old_dts: &Path,
    new_dts: &Path,
) -> Result<Vec<String>> {
    let tsc = typecheck::resolve_tsc(cwd)?;
    let ts_dir = typecheck::supported_typescript(&tsc)?;
    ts_worker::check_plugin_api_compat(cwd, ts_dir, old_dts, new_dts)
}

pub fn build_in_dir(cwd: &Path, options: BuildOptions) -> Result<()> {
    build::run(options, cwd)
}

pub fn build_in_dir_for_dev(
    cwd: &Path,
    options: BuildOptions,
    output: Option<&Path>,
) -> Result<()> {
    build::run_for_dev(options, cwd, output)
}

/// Dev sessions: the build output directory of the lxapp at `dir` and the action
/// catalogs of the GPU `pages` (`pages/x/index.tsx`) it is about to recompile.
pub(crate) fn gpu_dev_inputs(dir: &Path, pages: &[String]) -> Result<serde_json::Value> {
    let project = project::Project::discover(dir)?;
    let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
    // Dev inputs serve a session, never a shipped bundle.
    let catalogs = view::gpu::catalogs(&project, &pages, true)?;
    Ok(serde_json::Value::Object(catalogs))
}

pub(crate) use ts_worker::keep_alive as keep_ts_worker_alive;
pub(crate) use typecheck::TYPESCRIPT_RANGE;

pub(crate) fn skip_typecheck() {
    typecheck::skip();
}

pub fn check_in_dir(cwd: &Path, host_problems: Vec<String>, quiet: bool) -> Result<()> {
    build::check(cwd, host_problems, quiet)
}

/// `lingxia i18n add`: declare `tag` and start its empty catalogue.
pub fn add_language(dir: &Path, tag: &str) -> Result<()> {
    i18n::add_language(dir, tag)
}

/// Dev sessions: the project type-check of the lxapp at `dir`, when it has one; `None` when
/// it does not, else its problems as one report (empty when clean). Catalogue problems are the
/// report, under their own heading; an `Err` is a check that could not run.
pub(crate) fn dev_typecheck(dir: &Path) -> Option<Result<String>> {
    typecheck::applies(dir).then(|| {
        // A saved catalogue changes the message keys pages may name, even before a build lands.
        if let Err(error) = i18n::refresh_types(dir) {
            return match error.downcast::<i18n::CatalogueProblems>() {
                Ok(problems) => Ok(catalogue_report(&problems.0)),
                Err(error) => Err(error),
            };
        }
        typecheck::run(dir).map(|problems| {
            if problems.is_empty() {
                String::new()
            } else {
                typecheck::report(&problems)
            }
        })
    })
}

/// Catalogue problems under their own heading, in the shape of the type errors' report.
fn catalogue_report(lines: &[String]) -> String {
    let count = lines.len();
    format!(
        "i18n: {count} catalogue problem{}\n{}",
        if count == 1 { "" } else { "s" },
        lines.join("\n")
    )
}

/// The editable `src/` of every crate whose routes the lxapp at `dir` calls: its own crate and
/// its path-dependency route crates.
pub(crate) fn native_route_sources(dir: &Path) -> Vec<std::path::PathBuf> {
    let sources = native_client::route_sources(dir).ok().flatten();
    sources
        .into_iter()
        .flat_map(|sources| sources.crates)
        .filter(|route_crate| route_crate.local)
        .map(|route_crate| route_crate.src)
        .collect()
}

/// Rewrites the lxapp's native clients from its crate's routes; true when they changed.
pub(crate) fn regenerate_native_clients(dir: &Path) -> Result<bool> {
    let project = Project::discover(dir)?;
    let out = dir.join(".lingxia");
    let read = || {
        [
            lingxia_native_codegen::LOGIC_CLIENT,
            lingxia_native_codegen::ViewClient::TypeScript.file_name(),
            lingxia_native_codegen::ViewClient::BrowserGlobal.file_name(),
        ]
        .map(|name| std::fs::read(out.join(name)).ok())
    };
    let before = read();
    native_client::generate(&project)?.report(|line| eprintln!("{line}"));
    Ok(read() != before)
}

/// Where a session's build of an lxapp records its GPU pages' inputs: beside that build.
pub(crate) fn session_inputs_record(build_dir: &Path) -> std::path::PathBuf {
    session_record(build_dir, "gpu")
}

/// Where a session's build of an lxapp records the inputs of `kind` (`gpu`, `webview`,
/// `logic`): beside that build.
pub(crate) fn session_record(build_dir: &Path, kind: &str) -> std::path::PathBuf {
    let name = build_dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    build_dir.with_file_name(format!("{name}.{kind}-inputs.json"))
}

/// The `kind` record beside a session build's GPU inputs record.
pub(crate) fn record_beside(gpu_record: &Path, kind: &str) -> std::path::PathBuf {
    let name = gpu_record
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let build = name.strip_suffix(".gpu-inputs.json").unwrap_or(&name);
    gpu_record.with_file_name(format!("{build}.{kind}-inputs.json"))
}

/// The compiled i18n a dev build of the lxapp at `dir` last published, for a page recompile.
pub(crate) fn dev_messages(dir: &Path) -> Option<std::path::PathBuf> {
    i18n::compiled_messages(dir, true)
}

/// Dev sessions: rebuild only the View of these WebView pages into the session build `output`;
/// see [`view::rebuild_pages`].
pub(crate) fn rebuild_webview_pages(dir: &Path, output: &Path, pages: &[String]) -> Result<()> {
    view::rebuild_pages(dir, output, pages)
}

pub(crate) fn package_in_dir(cwd: &Path) -> Result<std::path::PathBuf> {
    let project = project::Project::discover(cwd)?;
    package::package_dist(&project)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalogue_problem_is_the_dev_report_under_its_own_heading() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("i18n")).unwrap();
        std::fs::create_dir_all(root.join("pages/cart")).unwrap();
        std::fs::write(root.join("tsconfig.json"), "{}").unwrap();
        std::fs::write(root.join("lxapp.json"), r#"{ "languages": ["en-US"] }"#).unwrap();
        std::fs::write(
            root.join("i18n/en-US.json"),
            r#"{ "cart.title": { "defaultMessage": "Cart", "description": "d" } }"#,
        )
        .unwrap();
        std::fs::write(
            root.join("pages/cart/index.tsx"),
            "import { t } from '@lingxia/view';\nt('cart.title'); t('cart.total');",
        )
        .unwrap();
        let report = dev_typecheck(root).unwrap().unwrap();
        let mut lines = report.lines();
        assert_eq!(lines.next(), Some("i18n: 1 catalogue problem"));
        assert!(lines.next().unwrap().contains("cart.total"), "{report}");
    }
}
