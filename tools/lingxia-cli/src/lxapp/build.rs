use crate::host_assets::{HostCrates, ensure_host_renders};
use crate::lxapp::NativeClientStatus;
use crate::lxapp::logic::{self, LogicBuildStatus};
use crate::lxapp::options::{BuildOptions, ProgressMode};
use crate::lxapp::package;
use crate::lxapp::project::Project;
use crate::lxapp::typecheck;
use crate::lxapp::view::{self, ViewProgress};
use anyhow::{Result, anyhow};
use console::style;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

pub fn run(options: BuildOptions, cwd: &Path) -> Result<()> {
    run_with_options(options, cwd, false, None, |_| Ok(()))
}

/// A dev session's build; `output` replaces the project's `dist` when given.
pub fn run_for_dev(options: BuildOptions, cwd: &Path, output: Option<&Path>) -> Result<()> {
    run_with_options(options, cwd, true, output, |_| Ok(()))
}

pub(crate) fn build_for_publish(
    cwd: &Path,
    options: BuildOptions,
    prepare: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    run_with_options(options, cwd, false, None, |project| {
        prepare(&project.output_dir)?;
        super::hardening::write_integrity_manifest(project)
    })
}

fn run_with_options(
    mut options: BuildOptions,
    cwd: &Path,
    dev_session: bool,
    output: Option<&Path>,
    finish: impl FnOnce(&Project) -> Result<()>,
) -> Result<()> {
    let _preparation = crate::build_prepare::Scope::enter();
    let _ts_session = super::ts_worker::keep_alive();
    let build_started = Instant::now();
    options.dev_session = dev_session;
    let mut project = Project::discover(cwd)?;
    if let Some(output) = output {
        project.output_dir = output.to_path_buf();
        options.inputs_record = Some(super::session_inputs_record(output));
    }

    if options.package && !options.release {
        return Err(anyhow!("--package requires --release"));
    }

    // A dev session prepared once at start; its companion keeps outputs live.
    if !dev_session {
        crate::build_prepare::prepare(&project.root)?;
    }
    crate::preflight::lxapp(&project.root, options.release || options.package)?;
    // After the install, which a fresh clone still owed when the command first looked. A
    // playground's versions are its plugin's.
    if crate::commands::dev::playground::plugin_root_of(&project.root).is_none() {
        crate::compat::ensure_project(&project.root)?;
    }

    println!();
    println!(
        "  {} {}",
        style("LingXia Build").bold().cyan(),
        if options.release {
            style("(release)").yellow()
        } else {
            style("(debug)").dim()
        }
    );
    println!("  {} {}", style("Project").dim(), project.root.display());
    println!(
        "  {} {}",
        style("Output").dim(),
        project.output_dir.display()
    );
    // A GPU lxapp has no WebView framework; the one `discover` falls back to is not news.
    let framework = if crate::lxapp::framework::is_gpu_lxapp(&project.root) {
        "gpu"
    } else {
        project.framework.as_str()
    };
    println!("  {} {}", style("Framework").dim(), framework);
    println!();

    let reporter = Reporter::new(options.progress);

    // Before either half builds: the page names and native routes are what a Logic/View author's
    // editor completes against, so they must exist even if the build then fails.
    reporter.start_types_stage();
    let types_started = Instant::now();
    let native = match crate::lxapp::generate_types(&project) {
        Ok(native) => native,
        Err(err) => {
            reporter.clear_types_stage();
            return Err(err);
        }
    };
    reporter.types_summary(native.status, types_started.elapsed());
    native.report(|line| reporter.warn(&line));

    build_staged(&project.output_dir, |staging| {
        let staged = Project {
            output_dir: staging.to_path_buf(),
            ..project.clone()
        };
        build_output(&staged, &options, &reporter)?;
        finish(&staged)
    })?;

    if options.package {
        let package_started = Instant::now();
        let archive = package::package_dist(&project)?;
        reporter.package_built(&archive.display().to_string(), package_started.elapsed());
    }

    reporter.build_done(build_started.elapsed());

    Ok(())
}

/// `lingxia check`: everything a build refuses and every type error, in one report; the
/// output is built aside and thrown away.
/// `host` is the host project around the lxapp, whose own refusals are reported with it.
pub fn check(cwd: &Path, host: Option<&Path>, quiet: bool) -> Result<()> {
    let _preparation = crate::build_prepare::Scope::enter();
    let _ts_session = super::ts_worker::keep_alive();
    let project = Project::discover(cwd)?;
    crate::build_prepare::prepare(&project.root)?;
    crate::preflight::lxapp(&project.root, false)?;
    if !quiet {
        println!();
        println!(
            "  {} {}",
            style("LingXia Check").bold().cyan(),
            style(project.root.display()).dim()
        );
    }
    let mut failures = host.map(crate::compat::project_errors).unwrap_or_default();
    if failures.is_empty() {
        failures = crate::compat::project_errors(&project.root);
    }
    let host = match host.map(host_config).transpose() {
        Ok(host) => host,
        Err(error) => {
            failures.push(format!("{error:#}"));
            None
        }
    };
    if let Some((root, config)) = &host {
        failures.extend(crate::platform::ios::check_host(root, config));
    }
    // Wiring that `tsc -b` cannot follow makes its errors misleading: report it instead of them.
    let wiring = crate::lxapp::generate_types(&project)
        .map(|native| native.report(|line| eprintln!("{line}")));
    let options = BuildOptions {
        dev_session: false,
        // What ships: a release build refuses more than a debug one.
        release: true,
        package: false,
        typecheck: wiring.is_ok(),
        progress: ProgressMode::Plain,
        inputs_record: None,
        messages: None,
    };
    let staging = sibling(&project.output_dir, "checking");
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    let checked = Project {
        output_dir: staging.clone(),
        ..project.clone()
    };
    let reporter = if quiet {
        Reporter::Silent
    } else {
        Reporter::new(ProgressMode::Plain)
    };
    let built = build_output(&checked, &options, &reporter).and_then(|()| match &host {
        Some((root, config)) => {
            ensure_host_renders(root, config, &[staging.as_path()], HostCrates::AsLocked)
        }
        None => Ok(()),
    });
    let _ = fs::remove_dir_all(&staging);
    failures.extend(
        [wiring.err(), built.err()]
            .into_iter()
            .flatten()
            .map(|error| format!("{error:#}")),
    );
    if !failures.is_empty() {
        return Err(anyhow!(failures.join("\n\n")));
    }
    if !quiet {
        println!("  {} no problems", style("✓").green());
    }
    Ok(())
}

/// The host at `root` and its config, or what its build refuses before it builds anything.
fn host_config(root: &Path) -> Result<(&Path, crate::config::LingXiaConfig)> {
    crate::pin::ensure_js_matches_cli(root)?;
    Ok((root, crate::config::LingXiaConfig::load(root)?))
}

/// Build into a staging directory and swap it in whole: a failed build leaves the last good
/// output in place, which a dev session keeps serving.
fn build_staged(output_dir: &Path, build: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let staging = staging_dir(output_dir);
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    if let Err(err) = build(&staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    replace_dir(&staging, output_dir)
}

/// `dist` builds into `.dist.building-<pid>` next to it: the same depth keeps relative paths
/// valid, and the pid keeps dev sessions of other platforms, which rebuild the same lxapp on
/// the same save, out of each other's staging.
fn staging_dir(output_dir: &Path) -> std::path::PathBuf {
    sibling(output_dir, "building")
}

fn sibling(output_dir: &Path, role: &str) -> std::path::PathBuf {
    let name = output_dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "dist".to_string());
    output_dir.with_file_name(format!(".{name}.{role}-{}", std::process::id()))
}

/// Swap `staging` in as `output_dir`; the old output is gone only once the new one is in place.
fn replace_dir(staging: &Path, output_dir: &Path) -> Result<()> {
    let previous = sibling(output_dir, "previous");
    if previous.exists() {
        fs::remove_dir_all(&previous)?;
    }
    if output_dir.exists() {
        fs::rename(output_dir, &previous)?;
    }
    fs::rename(staging, output_dir)?;
    if previous.exists() {
        fs::remove_dir_all(&previous)?;
    }
    Ok(())
}

fn build_output(project: &Project, options: &BuildOptions, reporter: &Reporter) -> Result<()> {
    let messages = super::i18n::compile(&project.root, &project.output_dir, options.dev_session)?;
    let options = &BuildOptions {
        messages,
        ..options.clone()
    };
    reporter.start_parallel_tasks();
    let logic_progress = reporter.logic_progress();
    let view_progress = reporter.view_progress();
    let logic_project = project.clone();
    let logic_options = options.clone();
    let view_project = project.clone();
    let view_options = options.clone();

    let logic_handle = std::thread::spawn(move || {
        let started = Instant::now();
        let report = logic::build(&logic_project, &logic_options, logic_progress)?;
        Ok::<_, anyhow::Error>((report, started.elapsed()))
    });
    let view_handle = std::thread::spawn(move || {
        let started = Instant::now();
        let report = view::build(&view_project, &view_options, view_progress)?;
        Ok::<_, anyhow::Error>((report, started.elapsed()))
    });

    // A dev session reports type errors from its watcher instead, without holding the swap.
    let types_handle = (options.typecheck
        && !options.dev_session
        && typecheck::applies(&project.root))
    .then(|| {
        let root = project.root.clone();
        std::thread::spawn(move || typecheck::run(&root))
    });

    let logic = logic_handle
        .join()
        .map_err(|_| anyhow!("Logic build thread panicked"))?;
    let view = view_handle
        .join()
        .map_err(|_| anyhow!("View build thread panicked"))?;
    let types = types_handle
        .map(|handle| {
            handle
                .join()
                .map_err(|_| anyhow!("Type check thread panicked"))
        })
        .transpose()?;
    // Every half's problems in one failure, so one run lists all of them.
    let mut failures = Vec::new();
    if let Err(error) = &logic {
        failures.push(format!("{error:#}"));
    }
    if let Err(error) = &view {
        failures.push(format!("{error:#}"));
    }
    match &types {
        Some(Ok(problems)) => {
            let said = match &view {
                Ok(_) => Default::default(),
                Err(error) => typecheck::view_problems(&format!("{error:#}")),
            };
            let problems = typecheck::beside_view(problems, &said);
            if !problems.is_empty() {
                failures.push(typecheck::report(&problems));
            }
        }
        Some(Err(error)) => failures.push(format!("{error:#}")),
        None => {}
    }
    if !failures.is_empty() {
        return Err(anyhow!(failures.join("\n\n")));
    }
    let (logic_report, logic_duration) = logic?;
    let (view_report, view_duration) = view?;

    for warning in &logic_report.warnings {
        reporter.warn(&format!("{} {warning}", style("warning:").yellow()));
    }
    match logic_report.status {
        LogicBuildStatus::Built { output_path } => {
            reporter.logic_built(&output_path.display().to_string(), logic_duration);
        }
        LogicBuildStatus::Disabled => {
            reporter.logic_disabled(logic_duration);
        }
        LogicBuildStatus::Skipped => {
            reporter.logic_skipped(logic_duration);
        }
    }

    reporter.view_summary(
        view_report.page_count,
        view_report.framework.as_str(),
        view_report.prepare_duration,
        view_report.bundle_duration,
        view_report.finalize_duration,
        view_duration,
    );

    crate::lxapp::stamp_output_html(&project.output_dir)?;
    if options.dev_session {
        super::i18n::declare_pseudo(&project.output_dir)?;
    }

    if project.kind == crate::lxapp::project::ProjectKind::LxPlugin {
        emit_plugin_declarations(project)?;
    }

    if project.kind == crate::lxapp::project::ProjectKind::LxApp && options.dev_session {
        build_dev_local_plugins(project, options)?;
    }

    // A dev session keeps its GPU pages hot-swappable (source maps, dev chunk) even with
    // `--release`; hardening is for shippable builds, not that session.
    if options.release && !options.dev_session {
        crate::lxapp::hardening::harden_release_output(project)?;
    }
    Ok(())
}

fn emit_plugin_declarations(project: &Project) -> Result<()> {
    let ts_entry = project.root.join("lxplugin.ts");
    if ts_entry.is_file()
        && let Ok(tsc) = super::typecheck::resolve_tsc(&project.root)
        && let Ok(ts_dir) = super::typecheck::supported_typescript(&tsc)
    {
        return super::ts_worker::emit_plugin_dts(
            &project.root,
            ts_dir,
            &ts_entry,
            &project.output_dir,
            None,
        )
        .map(drop);
    }
    fs::write(
        project.output_dir.join("api.d.ts"),
        "declare const _api: Record<string, unknown>;\nexport default _api;\n",
    )?;
    Ok(())
}

fn build_dev_local_plugins(project: &Project, options: &BuildOptions) -> Result<()> {
    let local_overrides = crate::lxapp::load_local_plugin_overrides(&project.root)?;
    if local_overrides.is_empty() {
        return Ok(());
    }
    let manifest_path = project.root.join("lxapp.json");
    let manifest: serde_json::Value = serde_json::from_str(&fs::read_to_string(&manifest_path)?)?;
    let declared = manifest
        .get("plugins")
        .and_then(serde_json::Value::as_object);
    let dev_plugins_root = project.output_dir.join(".dev-plugins");
    fs::create_dir_all(&dev_plugins_root)?;

    for (alias, plugin_dir) in local_overrides {
        let Some(expected_id) = declared
            .and_then(|map| map.get(&alias))
            .and_then(|decl| decl.get("lxPluginId"))
            .and_then(serde_json::Value::as_str)
        else {
            return Err(anyhow!(
                "lxapp.config.ts plugins.{alias} is not declared in lxapp.json \"plugins\""
            ));
        };
        if !plugin_dir.join("lxplugin.json").is_file() {
            return Err(anyhow!(
                "lxapp.config.ts plugins.{alias} does not point to an lxplugin directory (missing lxplugin.json): {}",
                plugin_dir.display()
            ));
        }
        let plugin_manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(plugin_dir.join("lxplugin.json"))?)?;
        let actual_id = plugin_manifest
            .get("lxPluginId")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if actual_id != expected_id {
            return Err(anyhow!(
                "lxapp.config.ts plugins.{alias} has lxPluginId {actual_id:?}, expected {expected_id:?} from lxapp.json"
            ));
        }
        let plugin_out = dev_plugins_root.join(expected_id);
        let plugin_options = BuildOptions::cli(options.release, false, Some("plain"))?;
        run_for_dev(plugin_options, &plugin_dir, Some(&plugin_out))?;
    }
    Ok(())
}

enum Reporter {
    Task(TaskReporter),
    Plain,
    Silent,
}

impl Reporter {
    fn new(mode: ProgressMode) -> Self {
        match mode {
            ProgressMode::Task => Self::Task(TaskReporter::new()),
            ProgressMode::Plain => Self::Plain,
        }
    }

    fn start_types_stage(&self) {
        if let Self::Task(reporter) = self {
            reporter.start_types();
        }
    }

    fn clear_types_stage(&self) {
        if let Self::Task(reporter) = self {
            reporter.types.finish_and_clear();
            reporter.build.finish_and_clear();
        }
    }

    /// A line above the progress bars, which would otherwise redraw over it.
    fn warn(&self, line: &str) {
        match self {
            Self::Task(reporter) => {
                let _ = reporter.multi.println(line);
            }
            Self::Plain | Self::Silent => eprintln!("{line}"),
        }
    }

    fn types_summary(&self, native_status: NativeClientStatus, duration: Duration) {
        let detail = match native_status {
            NativeClientStatus::None => None,
            NativeClientStatus::Cached => Some("native routes cached"),
            NativeClientStatus::RegeneratedFromCachedGraph => Some("native client updated"),
            NativeClientStatus::ResolvedAndGenerated => Some("native routes resolved"),
        };
        let msg = match detail {
            Some(note) => format!(
                "{} ready {} {}",
                style("Types").cyan(),
                style(format_duration(duration)).dim(),
                style(format!("({note})")).dim()
            ),
            None => format!(
                "{} ready {}",
                style("Types").cyan(),
                style(format_duration(duration)).dim()
            ),
        };
        match self {
            Self::Task(reporter) => reporter.types_done(&msg),
            Self::Plain => println!("  {} {}", style("✓").green(), msg),
            Self::Silent => {}
        }
    }

    fn start_parallel_tasks(&self) {
        match self {
            Self::Task(reporter) => reporter.start(),
            Self::Plain => println!("  {} running logic and view in parallel", style("▸").dim()),
            Self::Silent => {}
        }
    }

    fn logic_progress(&self) -> Option<ProgressBar> {
        match self {
            Self::Task(reporter) => Some(reporter.logic.clone()),
            Self::Plain | Self::Silent => None,
        }
    }

    fn view_progress(&self) -> Option<ViewProgress> {
        match self {
            Self::Task(reporter) => Some(ViewProgress::new(reporter.view.clone())),
            Self::Plain | Self::Silent => None,
        }
    }

    fn logic_built(&self, output_path: &str, duration: Duration) {
        let msg = format!(
            "{} built → {} {}",
            style("Logic").cyan(),
            output_path,
            style(format_duration(duration)).dim()
        );
        match self {
            Self::Task(reporter) => reporter.logic_done(&msg),
            Self::Plain => println!("  {} {}", style("✓").green(), msg),
            Self::Silent => {}
        }
    }

    fn logic_disabled(&self, duration: Duration) {
        let msg = format!(
            "{} disabled {}",
            style("Logic").cyan(),
            style(format_duration(duration)).dim()
        );
        match self {
            Self::Task(reporter) => reporter.logic_done(&msg),
            Self::Plain => println!("  {} {}", style("–").dim(), msg),
            Self::Silent => {}
        }
    }

    fn logic_skipped(&self, duration: Duration) {
        let msg = format!(
            "{} skipped {}",
            style("Logic").cyan(),
            style(format_duration(duration)).dim()
        );
        match self {
            Self::Task(reporter) => reporter.logic_done(&msg),
            Self::Plain => println!("  {} {}", style("–").dim(), msg),
            Self::Silent => {}
        }
    }

    fn view_summary(
        &self,
        page_count: usize,
        framework: &str,
        prepare_duration: Duration,
        bundle_duration: Duration,
        finalize_duration: Duration,
        total_duration: Duration,
    ) {
        let mut parts = vec![format!("prepare {}", format_duration(prepare_duration))];
        if !bundle_duration.is_zero() {
            parts.push(format!("bundle {}", format_duration(bundle_duration)));
        }
        if !finalize_duration.is_zero() {
            parts.push(format!("finalize {}", format_duration(finalize_duration)));
        }
        let breakdown = style(format!("({})", parts.join(" · "))).dim();
        let msg = format!(
            "{} {} {} pages {} {}",
            style("View").cyan(),
            page_count,
            framework,
            style(format_duration(total_duration)).dim(),
            breakdown
        );
        match self {
            Self::Task(reporter) => reporter.view_done(&msg),
            Self::Plain => println!("  {} {}", style("✓").green(), msg),
            Self::Silent => {}
        }
    }

    fn package_built(&self, archive_path: &str, duration: Duration) {
        let msg = format!(
            "{} → {} {}",
            style("Package").cyan(),
            archive_path,
            style(format_duration(duration)).dim()
        );
        match self {
            Self::Task(reporter) => reporter.package_done(&msg),
            Self::Plain => println!("  {} {}", style("✓").green(), msg),
            Self::Silent => {}
        }
    }

    fn build_done(&self, duration: Duration) {
        let msg = format!(
            "Build done in {}",
            style(format_duration(duration)).green().bold()
        );
        match self {
            Self::Task(reporter) => reporter.finish(&msg),
            Self::Plain => {
                println!();
                println!("  {} {}", style("✓").green().bold(), style(msg).bold());
            }
            Self::Silent => {}
        }
    }
}

struct TaskReporter {
    multi: MultiProgress,
    build: ProgressBar,
    types: ProgressBar,
    logic: ProgressBar,
    view: ProgressBar,
}

impl TaskReporter {
    fn new() -> Self {
        let multi = MultiProgress::new();
        let spinner_style = ProgressStyle::with_template("  {spinner} {msg}")
            .unwrap_or_else(|_| ProgressStyle::default_spinner())
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏", " "]);
        let build = multi.add(ProgressBar::new_spinner());
        build.set_style(spinner_style.clone());
        let types = multi.add(ProgressBar::new_spinner());
        types.set_style(spinner_style.clone());
        let logic = multi.add(ProgressBar::new_spinner());
        logic.set_style(spinner_style.clone());
        let view = multi.add(ProgressBar::new_spinner());
        view.set_style(spinner_style);
        Self {
            multi,
            build,
            types,
            logic,
            view,
        }
    }

    fn start_types(&self) {
        self.build
            .set_message(format!("{}", style("Building...").bold()));
        self.types.set_message(format!(
            "{} resolving page types & native routes...",
            style("Types").cyan()
        ));
        self.build.enable_steady_tick(Duration::from_millis(80));
        self.types.enable_steady_tick(Duration::from_millis(80));
    }

    fn types_done(&self, message: &str) {
        self.types
            .finish_with_message(format!("{} {}", style("✓").green(), message));
    }

    fn start(&self) {
        self.build
            .set_message(format!("{}", style("Building...").bold()));
        self.logic
            .set_message(format!("{} waiting", style("Logic").cyan()));
        self.view
            .set_message(format!("{} waiting", style("View").cyan()));
        let _ = &self.multi;
        self.build.enable_steady_tick(Duration::from_millis(80));
        self.logic.enable_steady_tick(Duration::from_millis(80));
        self.view.enable_steady_tick(Duration::from_millis(80));
    }

    fn logic_done(&self, message: &str) {
        self.logic
            .finish_with_message(format!("{} {}", style("✓").green(), message));
    }

    fn view_done(&self, message: &str) {
        self.view
            .finish_with_message(format!("{} {}", style("✓").green(), message));
    }

    fn package_done(&self, message: &str) {
        self.build
            .set_message(format!("{} {}", style("✓").green(), message));
    }

    fn finish(&self, message: &str) {
        self.build.finish_with_message(format!(
            "{} {}",
            style("✓").green().bold(),
            style(message).bold()
        ));
    }
}

fn format_duration(duration: Duration) -> String {
    if duration.as_secs_f64() >= 10.0 {
        format!("{:.1}s", duration.as_secs_f64())
    } else if duration.as_millis() >= 1000 {
        format!("{:.2}s", duration.as_secs_f64())
    } else {
        format!("{}ms", duration.as_millis())
    }
}

#[cfg(test)]
mod staging_tests {
    use super::*;

    #[test]
    fn a_failed_build_leaves_the_last_output_untouched() {
        let temp = tempfile::tempdir().unwrap();
        let dist = temp.path().join("dist");
        fs::create_dir_all(dist.join("pages/a")).unwrap();
        fs::write(dist.join("pages/a/index.js"), "old a").unwrap();
        fs::create_dir_all(dist.join("pages/b")).unwrap();
        fs::write(dist.join("pages/b/index.js"), "old b").unwrap();

        // Page a compiles, page b fails: nothing of the attempt reaches `dist`.
        let result = build_staged(&dist, |staging| {
            fs::create_dir_all(staging.join("pages/a")).unwrap();
            fs::write(staging.join("pages/a/index.js"), "new a").unwrap();
            Err(anyhow!("pages/b/index.tsx: 1 authoring problem"))
        });
        assert!(result.is_err());
        assert_eq!(
            fs::read_to_string(dist.join("pages/a/index.js")).unwrap(),
            "old a"
        );
        assert_eq!(
            fs::read_to_string(dist.join("pages/b/index.js")).unwrap(),
            "old b"
        );
        assert!(!staging_dir(&dist).exists());

        build_staged(&dist, |staging| {
            fs::create_dir_all(staging.join("pages/a")).unwrap();
            fs::write(staging.join("pages/a/index.js"), "new a").unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(dist.join("pages/a/index.js")).unwrap(),
            "new a"
        );
        assert!(!dist.join("pages/b").exists());
        let siblings: Vec<_> = fs::read_dir(temp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(siblings, vec![std::ffi::OsString::from("dist")]);
    }
}
