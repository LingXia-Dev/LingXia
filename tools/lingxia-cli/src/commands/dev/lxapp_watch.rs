//! Watch lxapp sources during `lingxia dev` and rebuild + reload in place.
//!
//! Standalone projects watch the `lxapp.json` directory. Host apps watch each
//! `resources.bundles[].path` that is a local lxapp. A host session also
//! accepts one more directory while a standalone `lingxia dev listen` holds
//! its connection; that root leaves when the connection closes. Build outputs
//! (the session's under `.lingxia`, a `lingxia build`'s `dist`, `node_modules`, …) and
//! the lxapp's specs in `tests/` are ignored so a rebuild cannot loop. Outside the
//! roots, the files the last build's GPU, Logic and WebView records list are watched.
//! The `src/` of each lxapp's route crate is watched too: a saved `.rs` regenerates the native
//! clients and type-checks the pages against them, without cargo.

use super::host_theme::HostSource;
use super::server::{DevServerState, RestartOutcome};
use crate::lxapp::{DevReport, ViewProblems, view_problems};
use anyhow::{Context, Result};
use colored::Colorize;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(400);
/// An edit that only swaps GPU pages settles faster: atomic saves finish within milliseconds.
const SWAP_DEBOUNCE: Duration = Duration::from_millis(100);
const IDLE_POLL: Duration = Duration::from_millis(200);
/// Startup warm-ups wait for the app's home to show, at most this long after the app connects
/// (or after the watcher starts, when no app connects).
const LAUNCH_GRACE: Duration = Duration::from_secs(30);

const IGNORED_DIR_NAMES: &[&str] = &[
    "node_modules",
    crate::lxapp::LXAPP_OUTPUT,
    crate::lxapp::PLUGIN_OUTPUT,
    "target",
    ".git",
    ".lingxia",
    "test-results",
    ".vite",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct WatchRoot {
    pub app_id: String,
    pub path: PathBuf,
}

/// Add or remove a root while the watcher is already running.
pub(super) enum WatchCmd {
    Add {
        root: WatchRoot,
        ack: mpsc::Sender<std::result::Result<(), String>>,
    },
    /// Drops a root this session attached. A yaml bundle with the same id
    /// stays: only an id added through [`WatchCmd::Add`] is removed.
    Remove(String),
    /// A build outside the watcher rewrote an app's inputs: look again for the linked package
    /// files its pages compile from.
    Refresh,
}

pub(super) struct LxAppWatchOptions {
    pub release: bool,
}

pub(super) struct LxAppWatch {
    thread: Option<JoinHandle<()>>,
}

impl LxAppWatch {
    pub(super) fn spawn(
        state: Arc<DevServerState>,
        options: LxAppWatchOptions,
    ) -> Result<Option<Self>> {
        let roots = discover_watch_roots(&state.project_root)?;
        // The thread starts even with nothing to watch, so a later attach has
        // a place to add a root. An empty list used to skip the thread, and
        // the session could not grow one.
        if !roots.is_empty() {
            let names = roots
                .iter()
                .map(|root| root.app_id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            println!(
                "  {} watching {} — save to rebuild and reload",
                "•".cyan(),
                names.cyan()
            );
        }

        state.set_watch_build(options.release);
        let (cmd_tx, cmd_rx) = mpsc::channel();
        state.set_watch_commands(cmd_tx);
        let stop_flag = state.stop_flag.clone();
        let watch_state = Arc::clone(&state);
        let ended = Arc::clone(&state);
        let thread = match thread::Builder::new()
            .name("lxapp-watch".into())
            .spawn(move || {
                if let Err(err) = run_watch(watch_state, roots, options, stop_flag, cmd_rx) {
                    eprintln!("⚠ lxapp auto-reload stopped ({err:#})");
                }
                ended.clear_watch_commands();
            }) {
            Ok(thread) => thread,
            Err(err) => {
                state.clear_watch_commands();
                return Err(err).context("Failed to start lxapp watcher");
            }
        };
        Ok(Some(Self {
            thread: Some(thread),
        }))
    }

    /// Wait for the watcher to see the stop, at most `within`. A rebuild in
    /// flight does not look at the stop flag, and `lingxia dev stop` gives the
    /// whole session 5 s before it kills it; the exit takes the rebuild with it.
    pub(super) fn join_within(mut self, within: Duration) -> bool {
        let Some(thread) = self.thread.take() else {
            return true;
        };
        let until = std::time::Instant::now() + within;
        while !thread.is_finished() {
            if std::time::Instant::now() >= until {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = thread.join();
        true
    }
}

pub(super) fn discover_watch_roots(project_root: &Path) -> Result<Vec<WatchRoot>> {
    if crate::lxapp::is_built_bundle_dir(project_root) {
        return Ok(Vec::new());
    }
    if project_root.join("lxapp.json").is_file() {
        return Ok(vec![WatchRoot {
            app_id: read_app_id(project_root)?,
            path: project_root.to_path_buf(),
        }]);
    }
    let dev_host = project_root.join(super::playground::DEV_HOST_DIR);
    if project_root.join("lxplugin.json").is_file() && dev_host.join("lxapp.json").is_file() {
        return Ok(vec![WatchRoot {
            app_id: read_app_id(&dev_host)?,
            path: dev_host,
        }]);
    }
    if !project_root.join("lingxia.yaml").is_file() {
        return Ok(Vec::new());
    }

    let config = crate::config::LingXiaConfig::load(project_root)?;
    let Some(resources) = config.resources.as_ref() else {
        return Ok(Vec::new());
    };
    let mut roots = Vec::new();
    for bundle in &resources.bundles {
        let Some(relative) = bundle.path.as_deref() else {
            continue;
        };
        let path = project_root.join(relative);
        if !path.join("lxapp.json").is_file() || crate::lxapp::is_built_bundle_dir(&path) {
            continue;
        }
        roots.push(WatchRoot {
            app_id: bundle.app_id.clone(),
            path,
        });
    }
    Ok(roots)
}

/// Where `lxdev test` writes runs for a project holding `root`: `test.outputRoot` of the nearest
/// `lxdev.json` above it. Its reports are output, never a source edit.
fn test_output_dir(root: &Path) -> Option<PathBuf> {
    let base = root
        .ancestors()
        .find(|dir| dir.join("lxdev.json").is_file())?;
    let text = fs::read_to_string(base.join("lxdev.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let dir = value["test"]["outputRoot"].as_str()?;
    Some(base.join(dir))
}

/// The lxapp's specs: `lxdev test` bundles them itself, so an edit there reloads nothing.
fn specs_dir(root: &Path) -> PathBuf {
    root.join("tests")
}

/// Output the watcher must not treat as edits: generated directories by name, editor junk,
/// and any configured test output directory.
fn is_output(path: &Path, outputs: &[PathBuf]) -> bool {
    is_ignored_path(path) || outputs.iter().any(|dir| path.starts_with(dir))
}

/// A file a linked package's build wrote that the last build compiled from (`kit/dist/x.js`):
/// an edit, though `dist` is an output name, since that package's build, not this session,
/// writes it.
fn is_linked_input(
    path: &Path,
    external: &std::collections::BTreeMap<PathBuf, Vec<String>>,
) -> bool {
    !has_ignored_dir(path, &["dist"]) && external.contains_key(&super::gpu_swap::canonical(path))
}

pub(super) fn is_ignored_path(path: &Path) -> bool {
    if has_ignored_dir(path, &[]) {
        return true;
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(is_ignored_file_name)
}

fn has_ignored_dir(path: &Path, except: &[&str]) -> bool {
    path.components().any(|component| {
        component.as_os_str().to_str().is_some_and(|name| {
            (IGNORED_DIR_NAMES.contains(&name) && !except.contains(&name)) || is_build_staging(name)
        })
    })
}

/// A build's `.dist.building-<pid>` / `.dist.previous-<pid>` siblings of its output.
fn is_build_staging(name: &str) -> bool {
    name.starts_with('.') && (name.contains(".building-") || name.contains(".previous-"))
}

fn is_ignored_file_name(name: &str) -> bool {
    // Editors' atomic-save temporaries: Vim, JetBrains, Chromium-based editors.
    name.ends_with('~')
        || name == "4913"
        || name.contains("___jb_tmp___")
        || name.contains("___jb_old___")
        || name.ends_with(".crswap")
        || name.ends_with(".swp")
        || name.ends_with(".swo")
        || name.ends_with(".tmp")
        || name.ends_with(".map")
        // The build's own type-check writes it; watching it rebuilds forever.
        || name.ends_with(".tsbuildinfo")
        || name == ".DS_Store"
        || is_tool_temp_file(name)
}

/// In-place rewriters' temporaries beside the file they replace: BSD `sed -i` (`.!<pid>!name`),
/// GNU `sed -i` (`sedXXXXXX`), and Emacs locks and autosaves (`.#name`, `#name#`).
fn is_tool_temp_file(name: &str) -> bool {
    let bsd_sed = name.strip_prefix(".!").is_some_and(|rest| {
        rest.split_once('!').is_some_and(|(pid, file)| {
            !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()) && !file.is_empty()
        })
    });
    let gnu_sed = name.strip_prefix("sed").is_some_and(|suffix| {
        suffix.len() == 6 && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
    });
    let emacs =
        name.starts_with(".#") || (name.len() > 2 && name.starts_with('#') && name.ends_with('#'));
    bsd_sed || gnu_sed || emacs
}

pub(super) fn watch_entries(root: &Path) -> Vec<(PathBuf, RecursiveMode)> {
    // FSEvents holds descriptors for each stream path and its ancestors. A recursive
    // root lets notify fold the child watches on that volume into one stream path.
    let mode = if cfg!(target_os = "macos") {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    let mut entries = vec![(root.to_path_buf(), mode)];
    let Ok(read) = fs::read_dir(root) else {
        return entries;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if is_ignored_path(&path) || !path.is_dir() {
            continue;
        }
        entries.push((path, RecursiveMode::Recursive));
    }
    entries
}

fn watch_root(
    watcher: &mut RecommendedWatcher,
    subtrees: &mut BTreeSet<PathBuf>,
    root: &Path,
) -> Result<()> {
    for (path, mode) in watch_entries(root) {
        watcher
            .watch(&path, mode)
            .with_context(|| format!("Failed to watch {}", path.display()))?;
        if path != root && mode == RecursiveMode::Recursive {
            subtrees.insert(path);
        }
    }
    Ok(())
}

fn unwatch_root(watcher: &mut RecommendedWatcher, subtrees: &mut BTreeSet<PathBuf>, root: &Path) {
    let root_key = strip_verbatim_prefix(root);
    let watched: Vec<PathBuf> = subtrees
        .iter()
        .filter(|path| strip_verbatim_prefix(path).starts_with(root_key))
        .cloned()
        .collect();
    for path in watched {
        let _ = watcher.unwatch(&path);
        subtrees.remove(&path);
    }
    let _ = watcher.unwatch(root);
}

fn apply_watch_cmd(
    cmd: WatchCmd,
    watcher: &mut RecommendedWatcher,
    subtrees: &mut BTreeSet<PathBuf>,
    roots: &mut Vec<WatchRoot>,
    attached: &mut BTreeSet<String>,
    dirty: &mut BTreeSet<String>,
    mocks_dirty: &mut BTreeSet<String>,
) {
    match cmd {
        WatchCmd::Add { root, ack } => {
            let root = resolved_root(root);
            let result = if roots.iter().any(|existing| existing.app_id == root.app_id) {
                Err(format!(
                    "{} is already watched by this session",
                    root.app_id
                ))
            } else {
                match watch_root(watcher, subtrees, &root.path) {
                    Ok(()) => {
                        println!(
                            "  {} watching {} — save to rebuild and reload",
                            "•".cyan(),
                            root.app_id.cyan()
                        );
                        attached.insert(root.app_id.clone());
                        roots.push(root);
                        Ok(())
                    }
                    Err(err) => {
                        unwatch_root(watcher, subtrees, &root.path);
                        Err(format!("{err:#}"))
                    }
                }
            };
            let _ = ack.send(result);
        }
        // Every command is followed by a refresh of the linked inputs.
        WatchCmd::Refresh => {}
        WatchCmd::Remove(app_id) => {
            if !attached.remove(&app_id) {
                return;
            }
            dirty.remove(&app_id);
            mocks_dirty.remove(&app_id);
            if let Some(index) = roots.iter().position(|existing| existing.app_id == app_id) {
                let root = roots.remove(index);
                unwatch_root(watcher, subtrees, &root.path);
                println!("  {} detached {}", "•".cyan(), app_id.cyan());
            }
        }
    }
}

pub(super) fn read_app_id(lxapp_dir: &Path) -> Result<String> {
    let manifest: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(lxapp_dir.join("lxapp.json")).with_context(|| {
            format!("Failed to read {}", lxapp_dir.join("lxapp.json").display())
        })?,
    )
    .context("lxapp.json is not valid JSON")?;
    manifest
        .get("appId")
        .and_then(|value| value.as_str())
        .filter(|app_id| !app_id.is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow::anyhow!("lxapp.json is missing appId"))
}

/// The `lxapp.json` keys a dev reload cannot apply, joined for the message, or `None`. A reload
/// recreates the lxapp from its rebuilt manifest, so every key applies except `appId`: the session
/// and the build address the lxapp by the id it started with.
fn relaunch_keys(root: &WatchRoot) -> Option<String> {
    let app_id = read_app_id(&root.path).ok()?;
    (app_id != root.app_id).then(|| "appId".to_string())
}

/// Events carry resolved paths (FSEvents on macOS), so a `../guest` bundle
/// root must be resolved too or no save under it ever matches.
fn resolved_root(mut root: WatchRoot) -> WatchRoot {
    if let Ok(path) = dunce::canonicalize(&root.path) {
        root.path = path;
    }
    root
}

fn run_watch(
    state: Arc<DevServerState>,
    roots: Vec<WatchRoot>,
    options: LxAppWatchOptions,
    stop_flag: Arc<AtomicBool>,
    commands: mpsc::Receiver<WatchCmd>,
) -> Result<()> {
    let _ts_session = crate::lxapp::keep_ts_worker_alive();
    let mut roots: Vec<WatchRoot> = roots.into_iter().map(resolved_root).collect();
    // Each app's GPU inputs, as the session's last build of it recorded them.
    let record_state = state.clone();
    let record = move |root: &WatchRoot| {
        crate::lxapp::session_inputs_record(&record_state.build_dir(&root.app_id))
    };
    let (tx, rx) = mpsc::channel();
    let mut watcher = RecommendedWatcher::new(tx, notify::Config::default())
        .context("Failed to create filesystem watcher")?;
    // Top-level directories watched recursively. One created later (a new
    // `mocks/`, `pages/`) is added when it appears, and re-added when it is
    // removed and made again.
    let mut subtrees: BTreeSet<PathBuf> = BTreeSet::new();
    let mut plugin_roots: Vec<(PathBuf, String)> = Vec::new();
    for root in &roots {
        watch_root(&mut watcher, &mut subtrees, &root.path)?;
        match crate::lxapp::load_local_plugin_overrides(&root.path) {
            Ok(overrides) => {
                for (alias, plugin_dir) in overrides {
                    let resolved_plugin = dunce::canonicalize(&plugin_dir).unwrap_or(plugin_dir);
                    if resolved_plugin.is_dir()
                        && watch_root(&mut watcher, &mut subtrees, &resolved_plugin).is_ok()
                    {
                        println!(
                            "  plugin {alias} ← {} (watching)",
                            resolved_plugin.display()
                        );
                        plugin_roots.push((resolved_plugin, root.app_id.clone()));
                    }
                }
            }
            Err(err) => eprintln!("⚠ lxapp watch: {}: {err:#}", root.app_id),
        }
    }
    // A template that cannot be read is named when the app connects; its pages still reload.
    let mut host_themes = state.host_source().ok().flatten().map(HostThemes::new);
    let mut theme_dirs: BTreeSet<PathBuf> = BTreeSet::new();
    refresh_theme_dirs(
        &mut watcher,
        &roots,
        host_themes.as_ref(),
        &subtrees,
        &mut theme_dirs,
    );
    let mut host_theme_dirty = false;

    let outputs: Vec<PathBuf> = roots
        .iter()
        .flat_map(|root| {
            test_output_dir(&root.path)
                .into_iter()
                .chain([specs_dir(&root.path)])
        })
        .filter_map(|dir| dunce::canonicalize(&dir).ok().or(Some(dir)))
        .collect();
    let mut stamps = super::source_stamps::SourceStamps::new();
    for dir in roots
        .iter()
        .map(|root| &root.path)
        .chain(plugin_roots.iter().map(|(dir, _)| dir))
    {
        stamps.seed(dir, |path| is_output(path, &outputs));
    }
    let mut dirty: BTreeSet<String> = BTreeSet::new();
    // What changed per app since its last reload, for the GPU hot-swap plan.
    let mut changed: std::collections::BTreeMap<String, BTreeSet<PathBuf>> = Default::default();
    // When each app's pending edit was first seen, so a swap reports the wait before it.
    let mut first_seen: std::collections::BTreeMap<String, std::time::Instant> = Default::default();
    // Page compilers warmed where a dev build has run, so the first swap is fast too, and then
    // the first type-checks: after the launch and one at a time, so they leave the CPU to it.
    let mut compilers: Vec<super::gpu_swap::Compiler> = Vec::new();
    let warm_roots: Vec<WatchRoot> = roots
        .iter()
        .filter(|root| record(root).is_file())
        .cloned()
        .collect();
    let warmed = warm_up(state.clone(), warm_roots, stop_flag.clone());
    let mut first_checks = Some(roots.clone());
    let mut attached: BTreeSet<String> = BTreeSet::new();
    // Linked packages' files the GPU pages compile from, outside every root: their directories
    // are watched, and a save to one of those files counts as an edit of the app it feeds.
    let mut external: std::collections::BTreeMap<PathBuf, Vec<String>> = Default::default();
    let mut external_dirs: BTreeSet<PathBuf> = BTreeSet::new();
    // Workspace members that build those files: a save under one's `src/` rebuilds it.
    let mut linked = LinkedBuilds::default();
    refresh_external(
        &mut watcher,
        &roots,
        &record,
        &mut external,
        &mut external_dirs,
        &mut linked,
    );
    let mut saved_builds: BTreeSet<PathBuf> = BTreeSet::new();
    // Each route crate's `src/`, with the apps that call it.
    let mut native_srcs: NativeSources = Default::default();
    refresh_native_sources(&mut watcher, &roots, &mut native_srcs);
    let mut native_dirty: BTreeSet<String> = BTreeSet::new();
    // Saves under `mocks/` reload the mocks only: no rebuild, no restart.
    let mut mocks_dirty: BTreeSet<String> = BTreeSet::new();
    let mut mocks_away = false;
    // Saves of an lxapp's `theme.json`, or of one it extends, push the theme only: no rebuild,
    // no restart.
    let mut themes_dirty: BTreeSet<String> = BTreeSet::new();
    // Edits of each lxapp that are in no build yet: its theme refuses one, or the last one failed.
    let mut held: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();
    let mut deferred = false;
    let mut was_paused = false;
    // The session's builds skip the type-check; it runs here, after each edit, beside the app.
    let mut type_checks = TypeChecks::new(state.clone());
    for root in &roots {
        // The native build can take minutes after the session's lxapp build, and nothing
        // watched then: an edit saved meanwhile rebuilds now, or the app starts without it.
        if edited_since_build(&root.path, &state.build_dir(&root.app_id)) {
            dirty.insert(root.app_id.clone());
        }
    }
    while !stop_flag.load(Ordering::Acquire) {
        loop {
            match warmed.try_recv() {
                Ok(compiler) => {
                    if !compilers.iter().any(|c| c.dir() == compiler.dir()) {
                        compilers.push(compiler);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    for root in first_checks.take().into_iter().flatten() {
                        type_checks.schedule(&root.app_id, &root.path);
                    }
                    break;
                }
            }
        }
        let mut applied = false;
        while let Ok(cmd) = commands.try_recv() {
            apply_watch_cmd(
                cmd,
                &mut watcher,
                &mut subtrees,
                &mut roots,
                &mut attached,
                &mut dirty,
                &mut mocks_dirty,
            );
            applied = true;
        }
        if applied {
            refresh_native_sources(&mut watcher, &roots, &mut native_srcs);
            refresh_external(
                &mut watcher,
                &roots,
                &record,
                &mut external,
                &mut external_dirs,
                &mut linked,
            );
        }
        let swaps_only = mocks_dirty.is_empty()
            && themes_dirty.is_empty()
            && !host_theme_dirty
            && dirty.iter().all(|app_id| {
                roots
                    .iter()
                    .find(|root| &root.app_id == app_id)
                    .zip(changed.get(app_id))
                    .is_some_and(|(root, paths)| {
                        super::gpu_swap::plan(&root.path, &record(root), paths).is_some()
                    })
            });
        let timeout = if dirty.is_empty()
            && mocks_dirty.is_empty()
            && themes_dirty.is_empty()
            && !host_theme_dirty
            && native_dirty.is_empty()
            && saved_builds.is_empty()
        {
            IDLE_POLL
        } else if swaps_only {
            SWAP_DEBOUNCE
        } else {
            DEBOUNCE
        };
        // The whole backlog is taken before the wait is chosen again: choosing it reads every
        // dirty app's page inputs, and a build or a drop of many files queues hundreds of events.
        let received = rx.recv_timeout(timeout).map(|first| {
            std::iter::once(first)
                .chain(std::iter::from_fn(|| rx.try_recv().ok()))
                .collect::<Vec<_>>()
        });
        match received {
            Ok(events) => {
                let mut paths = Vec::new();
                for event in events {
                    match event {
                        Ok(event) if is_reload_event(event.kind) => paths.extend(event.paths),
                        Ok(_) => {}
                        Err(err) => eprintln!("⚠ lxapp watch: {err}"),
                    }
                }
                for path in paths {
                    let path_in = strip_verbatim_prefix(&path);
                    // Installed templates can live under .lingxia.
                    let of_host = host_themes
                        .as_ref()
                        .is_some_and(|themes| themes.holds(path_in));
                    if (!of_host
                        && is_output(path_in, &outputs)
                        && !is_linked_input(path_in, &external))
                        || !stamps.changed(&path)
                    {
                        continue;
                    }
                    let of_lxapps: Vec<String> = roots
                        .iter()
                        .filter(|root| is_lxapp_theme(strip_verbatim_prefix(&root.path), path_in))
                        .map(|root| root.app_id.clone())
                        .collect();
                    if of_host || !of_lxapps.is_empty() {
                        host_theme_dirty |= of_host;
                        themes_dirty.extend(of_lxapps);
                        continue;
                    }
                    if let Some(app_ids) = native_srcs.callers(&path) {
                        native_dirty.extend(app_ids.iter().cloned());
                        continue;
                    }
                    if let Some(build) = linked.source_of(&path) {
                        saved_builds.insert(build.dir.clone());
                        continue;
                    }
                    if let Some(change) = subtree_change(&roots, &subtrees, &path) {
                        match change {
                            SubtreeChange::Appeared => {
                                if let Err(err) = watcher.watch(&path, RecursiveMode::Recursive) {
                                    eprintln!("⚠ lxapp watch: {}: {err}", path.display());
                                } else {
                                    subtrees.insert(path.clone());
                                }
                            }
                            SubtreeChange::Removed => {
                                let _ = watcher.unwatch(&path);
                                subtrees.remove(&path);
                            }
                        }
                    }
                    // A linked package's file or local plugin file is an edit of every app that depends on it.
                    let app_ids: Vec<String> = match root_for_path(&roots, &path) {
                        Some(root) => vec![root.app_id.clone()],
                        None => {
                            let canonical_path = strip_verbatim_prefix(&path);
                            let from_plugins: Vec<String> = plugin_roots
                                .iter()
                                .filter(|(plugin_dir, _)| {
                                    canonical_path.starts_with(strip_verbatim_prefix(plugin_dir))
                                })
                                .map(|(_, app_id)| app_id.clone())
                                .collect();
                            if !from_plugins.is_empty() {
                                from_plugins
                            } else {
                                external
                                    .get(&super::gpu_swap::canonical(&path))
                                    .cloned()
                                    .unwrap_or_default()
                            }
                        }
                    };
                    for root in app_ids
                        .iter()
                        .filter_map(|app_id| roots.iter().find(|root| &root.app_id == app_id))
                    {
                        let path = strip_verbatim_prefix(&path);
                        let root_path = strip_verbatim_prefix(&root.path);
                        let mocks_root = super::mocks::root_for(root_path);
                        let in_mocks = super::mocks::is_mocks_path(&mocks_root, path);
                        if in_mocks {
                            mocks_dirty.insert(root.app_id.clone());
                        }
                        // A plugin playground's Logic bundles mocks/grants.ts: it rebuilds.
                        let rebuild = if in_mocks {
                            mocks_root != root_path && super::mocks::feeds_grants(&mocks_root, path)
                        } else {
                            true
                        };
                        if rebuild {
                            dirty.insert(root.app_id.clone());
                            first_seen
                                .entry(root.app_id.clone())
                                .or_insert_with(std::time::Instant::now);
                            changed
                                .entry(root.app_id.clone())
                                .or_default()
                                .insert(path.to_path_buf());
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                // An lxapp a test run kept from opening opens when it ends.
                let paused = state.watch_paused();
                if was_paused && !paused {
                    state.catch_up_current();
                }
                was_paused = paused;
                for app_id in std::mem::take(&mut native_dirty) {
                    if let Some(root) = roots.iter().find(|root| root.app_id == app_id) {
                        regenerate_native(&app_id, &root.path, &mut type_checks);
                    }
                }
                // Each saved member builds once its saves settle; the files of it the apps
                // compile from are then their edit, as a save to them would be.
                for dir in std::mem::take(&mut saved_builds) {
                    let Some(build) = linked.builds.iter().find(|build| build.dir == dir) else {
                        continue;
                    };
                    if let Err(err) = crate::preflight::rebuild_member(&build.packages, &build.name)
                    {
                        eprintln!("  {} {err:#}", "✗".red());
                        continue;
                    }
                    // A build that empties its `dist` first can drop the watch on it.
                    for dir in external_dirs
                        .iter()
                        .filter(|dir| dir.starts_with(&build.dir))
                    {
                        let _ = watcher.unwatch(dir);
                        let _ = watcher.watch(dir, RecursiveMode::NonRecursive);
                    }
                    for (file, app_ids) in &external {
                        if !file.starts_with(&build.dir) || !stamps.changed(file) {
                            continue;
                        }
                        for app_id in app_ids {
                            dirty.insert(app_id.clone());
                            first_seen
                                .entry(app_id.clone())
                                .or_insert_with(std::time::Instant::now);
                            changed
                                .entry(app_id.clone())
                                .or_default()
                                .insert(file.clone());
                        }
                    }
                }
                if (dirty.is_empty()
                    && mocks_dirty.is_empty()
                    && themes_dirty.is_empty()
                    && !host_theme_dirty)
                    || stop_flag.load(Ordering::Acquire)
                {
                    continue;
                }
                // A test run pauses the watcher (`session.watch.pause`):
                // rebuilding empties the build output the app loads from, and
                // reloading replaces the app under a running spec. Keep the
                // changes queued; they rebuild once when the pause ends.
                if state.watch_paused() {
                    if !deferred {
                        let waiting: BTreeSet<String> = dirty
                            .iter()
                            .chain(&mocks_dirty)
                            .chain(&themes_dirty)
                            .cloned()
                            .collect();
                        // Name what each waits on: an unexpected rebuild is otherwise untraceable.
                        let mut waiting: Vec<String> = waiting
                            .into_iter()
                            .map(|app_id| {
                                let cause = changed
                                    .get(&app_id)
                                    .and_then(|paths| paths.iter().next())
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_else(|| {
                                        if themes_dirty.contains(&app_id) {
                                            crate::theme::THEME_PATH.to_string()
                                        } else {
                                            "edited since its build".to_string()
                                        }
                                    });
                                format!("{} ({cause})", app_id.cyan())
                            })
                            .collect();
                        if host_theme_dirty {
                            waiting.push("the host theme".to_string());
                        }
                        println!(
                            "  {} watcher paused by a test run — reload of {} waits until it ends",
                            "•".cyan(),
                            waiting.join(", ")
                        );
                        deferred = true;
                    }
                    continue;
                }
                deferred = false;
                for app_id in std::mem::take(&mut mocks_dirty) {
                    if let Some(root) = roots.iter().find(|root| root.app_id == app_id)
                        && state.reload_mocks(&app_id, &super::mocks::root_for(&root.path))
                            == super::server::MocksReload::Later
                    {
                        if state.app_is_away() && !std::mem::replace(&mut mocks_away, true) {
                            println!(
                                "  • the mocks of {app_id} are loaded when the app is back from the background"
                            );
                        }
                        mocks_dirty.insert(app_id);
                    } else {
                        mocks_away = false;
                    }
                }
                if host_theme_dirty || !themes_dirty.is_empty() {
                    // Read the new extends chain once the editor has finished replacing files.
                    if host_theme_dirty && let Some(themes) = &mut host_themes {
                        themes.refresh();
                    }
                    refresh_theme_dirs(
                        &mut watcher,
                        &roots,
                        host_themes.as_ref(),
                        &subtrees,
                        &mut theme_dirs,
                    );
                }
                push_themes(
                    &state,
                    &roots,
                    std::mem::take(&mut themes_dirty),
                    &held,
                    &mut dirty,
                );
                if std::mem::take(&mut host_theme_dirty) {
                    state.reload_host_theme();
                }
                let app_ids: Vec<String> = dirty.iter().cloned().collect();
                dirty.clear();
                for app_id in app_ids {
                    if stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                    let mut paths = changed.remove(&app_id).unwrap_or_default();
                    let waited = first_seen
                        .remove(&app_id)
                        .map(|seen| seen.elapsed())
                        .unwrap_or_default();
                    let root = roots.iter().find(|root| root.app_id == app_id);
                    // A plugin playground rereads the plugin's pages, exports, scenarios and
                    // grants; on an error it builds from what it last generated.
                    if let Some(root) = root
                        && let Err(err) = super::playground::refresh(&root.path)
                    {
                        eprintln!(
                            "  {} {app_id}: playground not regenerated: {err:#}",
                            "✗".red()
                        );
                    }
                    if let Some(root) = root
                        && let Some(keys) = relaunch_keys(root)
                    {
                        println!(
                            "  {} {}: lxapp.json needs a relaunch: {keys} (restart `lingxia dev`)",
                            "•".yellow(),
                            app_id.cyan()
                        );
                        continue;
                    }
                    let theme_refused =
                        root.is_some_and(|root| !release_held(&state, root, &mut held, &mut paths));
                    let view = type_checks.view(&app_id);
                    let mut view = view.lock().unwrap_or_else(|poison| poison.into_inner());
                    if let Some(root) = root
                        && reload_web_pages(
                            &state,
                            &app_id,
                            &root.path,
                            &paths,
                            options.release,
                            waited,
                        )
                    {
                        type_checks.schedule(&app_id, &root.path);
                        continue;
                    }
                    // Any dev session swaps, `--release` included: the host's dev features decide.
                    if let Some(root) = root
                        && hot_swap(
                            &state,
                            &app_id,
                            &root.path,
                            &paths,
                            &mut compilers,
                            &mut view,
                            waited,
                        )
                    {
                        type_checks.schedule(&app_id, &root.path);
                        continue;
                    }
                    if let Some(root) = root {
                        type_checks.schedule(&app_id, &root.path);
                    }
                    if theme_refused {
                        eprintln!(
                            "  {} {app_id} not rebuilt: its theme has to pass first",
                            "✗".red()
                        );
                        held.entry(app_id).or_default().extend(paths);
                        continue;
                    }
                    match reload_one(&state, &app_id, &options, &paths, &mut view, waited) {
                        Reload::Done => {}
                        Reload::Failed => {
                            if let Some(root) = root {
                                hold_failed(root, paths, &mut held);
                            }
                        }
                        Reload::Deferred => {
                            // A run started while it rebuilt: restart once it ends.
                            dirty.insert(app_id);
                            deferred = true;
                        }
                    }
                }
                // A build or swap rewrites the inputs: a page may import another package file now.
                refresh_external(
                    &mut watcher,
                    &roots,
                    &record,
                    &mut external,
                    &mut external_dirs,
                    &mut linked,
                );
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(watcher);
    Ok(())
}

/// Pushes each saved theme before its app's other edits go out: a page swap ships no theme. An
/// app whose build waited for its theme is due again.
pub(super) fn push_themes(
    state: &DevServerState,
    roots: &[WatchRoot],
    saved: BTreeSet<String>,
    held: &BTreeMap<String, BTreeSet<PathBuf>>,
    dirty: &mut BTreeSet<String>,
) {
    for app_id in saved {
        if let Some(root) = roots.iter().find(|root| root.app_id == app_id) {
            state.reload_theme(&app_id, &root.path);
            if held.contains_key(&app_id) && !state.theme_refused(&app_id, &root.path) {
                dirty.insert(app_id);
            }
        }
    }
}

/// Adds the edits of `root` that are in no build yet to `paths` once its theme passes. False while
/// it does not: they stay out of `paths`, so a page edit still swaps, which reads no theme.
pub(super) fn release_held(
    state: &DevServerState,
    root: &WatchRoot,
    held: &mut BTreeMap<String, BTreeSet<PathBuf>>,
    paths: &mut BTreeSet<PathBuf>,
) -> bool {
    if state.theme_refused(&root.app_id, &root.path) {
        return false;
    }
    paths.extend(held.remove(&root.app_id).unwrap_or_default());
    true
}

/// Keeps the edits of a rebuild that failed for the next save, which may ask for no more than a
/// page swap and would leave them out. Edits from before the session watched name no file: the
/// whole app stands for them.
pub(super) fn hold_failed(
    root: &WatchRoot,
    paths: BTreeSet<PathBuf>,
    held: &mut BTreeMap<String, BTreeSet<PathBuf>>,
) {
    let waiting = held.entry(root.app_id.clone()).or_default();
    waiting.extend(paths);
    if waiting.is_empty() {
        waiting.insert(root.path.clone());
    }
}

#[derive(Default)]
struct TypeCheck {
    running: bool,
    again: bool,
    /// The last report, so an edit that changes nothing about the errors stays quiet.
    last: Option<DevReport>,
}

/// What one finished type-check prints, and what it shows over the app's pages: `Some(None)`
/// clears them, `None` leaves them as they are.
#[derive(Debug, PartialEq)]
struct Outcome {
    line: Option<String>,
    pages: Option<Option<String>>,
}

/// A type-check's result as the session reports it. Only type errors reach the app; a check
/// that could not run is a terminal line. Neither stops the session, and the next clean check
/// clears what was shown.
fn outcome(last: &mut Option<DevReport>, result: Result<DevReport, String>) -> Outcome {
    let report = match result {
        Ok(report) => report,
        // The check did not run (no Node, a worker crash): the terminal says
        // so, and the app keeps what the last real check showed, so the next clean one clears it.
        Err(error) => {
            return Outcome {
                line: Some(format!("type check skipped: {error}")),
                pages: None,
            };
        }
    };
    let before = last.replace(report.clone());
    let shown = before.as_ref().map(|before| &before.app);
    let pages =
        (shown != Some(&report.app)).then(|| (!report.app.is_empty()).then(|| report.app.clone()));
    let told = before.map(|before| before.terminal).unwrap_or_default();
    let line = if report.app.is_empty() {
        (!told.is_empty()).then(|| "types clean".to_owned())
    } else {
        (!report.terminal.is_empty() && report.terminal != told).then_some(report.terminal)
    };
    Outcome { line, pages }
}

/// Waits for the launch, then primes a page compiler for each of `roots`, one at a time. The
/// channel closes when every compiler is primed.
fn warm_up(
    state: Arc<DevServerState>,
    roots: Vec<WatchRoot>,
    stop: Arc<AtomicBool>,
) -> mpsc::Receiver<super::gpu_swap::Compiler> {
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("lxapp-warm-up".into())
        .spawn(move || {
            let started = std::time::Instant::now();
            while !stop.load(Ordering::Acquire) && !launch_settled(&state, started) {
                thread::sleep(IDLE_POLL);
            }
            for root in roots {
                if stop.load(Ordering::Acquire) {
                    return;
                }
                let Ok(mut compiler) =
                    super::gpu_swap::Compiler::spawn(&root.path, &state.build_dir(&root.app_id))
                else {
                    continue;
                };
                compiler.prime();
                if tx.send(compiler).is_err() {
                    return;
                }
            }
        });
    if let Err(err) = spawned {
        eprintln!("⚠ lxapp warm-up not started ({err})");
    }
    rx
}

/// The app's home is on screen, or it is not coming soon.
fn launch_settled(state: &DevServerState, started: std::time::Instant) -> bool {
    match state.runtime_presence() {
        (_, true) => true,
        (Some(connected), false) => connected.elapsed() >= LAUNCH_GRACE,
        (None, false) => started.elapsed() >= LAUNCH_GRACE,
    }
}

/// Type-checks run one at a time across lxapps: each takes a core for seconds.
static TYPE_CHECK: Mutex<()> = Mutex::new(());

/// One background type-check per lxapp; an edit during a run queues exactly one more.
struct TypeChecks {
    checks: std::collections::BTreeMap<String, Arc<Mutex<TypeCheck>>>,
    view: std::collections::BTreeMap<String, Arc<Mutex<ViewProblems>>>,
    state: Arc<DevServerState>,
}

impl TypeChecks {
    fn new(state: Arc<DevServerState>) -> Self {
        Self {
            checks: Default::default(),
            view: Default::default(),
            state,
        }
    }

    /// What the View last said of `app_id`'s pages. The watcher holds it while they compile, so a
    /// type-check that ends meanwhile waits, and leaves to the View what the View has said.
    fn view(&mut self, app_id: &str) -> Arc<Mutex<ViewProblems>> {
        self.view.entry(app_id.to_string()).or_default().clone()
    }

    fn schedule(&mut self, app_id: &str, dir: &Path) {
        let check = self.checks.entry(app_id.to_string()).or_default().clone();
        {
            let mut state = check.lock().unwrap_or_else(|poison| poison.into_inner());
            if state.running {
                state.again = true;
                return;
            }
            state.running = true;
        }
        let view = self.view(app_id);
        let (app_id, dir) = (app_id.to_string(), dir.to_path_buf());
        let server = self.state.clone();
        thread::spawn(move || {
            loop {
                let result = {
                    let _one = TYPE_CHECK
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    crate::lxapp::dev_typecheck(&dir)
                };
                let result = result.map(|result| {
                    let view = view.lock().unwrap_or_else(|poison| poison.into_inner());
                    result.map(|problems| problems.report(&view))
                });
                let mut state = check.lock().unwrap_or_else(|poison| poison.into_inner());
                if let Some(result) = result {
                    let clean = matches!(&result, Ok(report) if report.app.is_empty());
                    let Outcome { line, pages } = outcome(
                        &mut state.last,
                        result.map_err(|error| format!("{error:#}")),
                    );
                    match line {
                        Some(line) if clean => {
                            println!("  {} {} {line}", "✓".green(), app_id.cyan())
                        }
                        Some(line) => println!("  {} {}: {line}", "⚠".yellow(), app_id.cyan()),
                        None => {}
                    }
                    if let Some(report) = pages {
                        server.show_problems(&app_id, report.as_deref());
                    }
                }
                if !std::mem::take(&mut state.again) {
                    state.running = false;
                    break;
                }
            }
        });
    }
}

/// Swap the GPU pages an edit touched into the running app; false when the
/// edit needs a full rebuild, or the swap did not land and one should follow.
fn hot_swap(
    state: &DevServerState,
    app_id: &str,
    dir: &Path,
    changed: &BTreeSet<PathBuf>,
    compilers: &mut Vec<super::gpu_swap::Compiler>,
    view: &mut ViewProblems,
    waited: Duration,
) -> bool {
    let record = crate::lxapp::session_inputs_record(&state.build_dir(app_id));
    let Some(pages) = super::gpu_swap::plan(dir, &record, changed) else {
        return false;
    };
    let started = std::time::Instant::now();
    if !compilers.iter().any(|compiler| compiler.dir() == dir) {
        match super::gpu_swap::Compiler::spawn(dir, &state.build_dir(app_id)) {
            Ok(compiler) => compilers.push(compiler),
            Err(err) => {
                eprintln!("  {} hot swap unavailable: {err:#}", "•".cyan());
                return false;
            }
        }
    }
    let index = compilers
        .iter()
        .position(|compiler| compiler.dir() == dir)
        .unwrap();
    for page in &pages {
        view.remove(page);
    }
    let (compiled_run, pages) = match compilers[index].compile_each(pages) {
        Ok(batch) => {
            for page in &batch.built {
                view.remove(page);
            }
            // A page that does not build keeps running; the next save tries it again.
            for (page, report) in batch.reports() {
                eprintln!(
                    "  {} {}: {report}",
                    "✗".red(),
                    super::gpu_swap::page_path(page)
                );
            }
            for (_, err) in &batch.failed {
                view.extend(view_problems(&format!("{err:#}")));
            }
            match batch.compiled {
                Some(compiled) => (compiled, batch.built),
                None => return true,
            }
        }
        Err(err) => {
            // The running page stays; the next save tries again.
            let report = format!("{err:#}");
            eprintln!("  {} {app_id}: {report}", "✗".red());
            view.extend(view_problems(&report));
            return true;
        }
    };
    let compiled = started.elapsed();
    // The manifest hash moves with the new module, so a cold start serves it too.
    if let Err(err) = state.refresh_manifests(app_id) {
        eprintln!("  {} {app_id}: {err:#}", "✗".red());
        return false;
    }
    state.recheck_view_wire();
    let published = started.elapsed();
    let paths: Vec<String> = pages
        .iter()
        .map(|page| super::gpu_swap::page_path(page))
        .collect();
    let outcomes = match state.hot_swap_pages(app_id, &paths) {
        Ok(outcomes) => outcomes,
        Err(err) => {
            eprintln!("  {} {app_id}: {err:#}; reloading instead", "✗".red());
            return false;
        }
    };
    for (path, outcome) in paths.iter().zip(outcomes) {
        match outcome {
            RestartOutcome::Restarted => println!(
                "  {} swapped {} in {} ms (edit settled {} ms, compile {} ms {}, manifests {} ms, runtime {} ms)",
                "✓".green(),
                path.cyan(),
                (waited + started.elapsed()).as_millis(),
                waited.as_millis(),
                compiled.as_millis(),
                if compiled_run.warm {
                    format!("warm, {} files reanalysed", compiled_run.analysed)
                } else {
                    "cold".to_string()
                },
                (published - compiled).as_millis(),
                (started.elapsed() - published).as_millis()
            ),
            RestartOutcome::Failed(message) => {
                eprintln!("  {} {path}: {message}", "✗".red());
                // A shared View chunk mismatch needs a full reload so the runtime drops the old chunk.
                if message.contains("VIEW_MODULE:") {
                    return false;
                }
            }
            RestartOutcome::NotOpen => println!(
                "  {} compiled {}; it is not open, so its next open loads it",
                "•".cyan(),
                path.cyan()
            ),
            // No runtime, or a test run holds the app: the full reload path handles both.
            RestartOutcome::NotConnected | RestartOutcome::Deferred => return false,
        }
    }
    true
}

/// Rebuild the WebView pages an edit touched and load just their documents again in the
/// running app; false when the edit needs a full rebuild, or the reload did not land and one
/// should follow.
fn reload_web_pages(
    state: &DevServerState,
    app_id: &str,
    dir: &Path,
    changed: &BTreeSet<PathBuf>,
    release: bool,
    waited: Duration,
) -> bool {
    let Some(pages) = super::webview_swap::plan(dir, &state.build_dir(app_id), changed) else {
        return false;
    };
    let started = std::time::Instant::now();
    match state.rebuild_webview_pages(app_id, dir, release, &pages) {
        Ok(true) => {}
        Ok(false) => return false,
        Err(err) => {
            // The open page keeps running; the next save tries again.
            eprintln!("  {} {app_id}: {err:#}", "✗".red());
            return true;
        }
    }
    let built = started.elapsed();
    let paths: Vec<String> = pages
        .iter()
        .map(|page| super::gpu_swap::page_path(page))
        .collect();
    let outcomes = match state.reload_web_pages(app_id, &paths) {
        Ok(outcomes) => outcomes,
        Err(err) => {
            eprintln!("  {} {app_id}: {err:#}; reloading instead", "✗".red());
            return false;
        }
    };
    for (path, outcome) in paths.iter().zip(outcomes) {
        match outcome {
            RestartOutcome::Restarted => println!(
                "  {} reloaded {} in {} ms (edit settled {} ms, build {} ms, runtime {} ms)",
                "✓".green(),
                path.cyan(),
                (waited + started.elapsed()).as_millis(),
                waited.as_millis(),
                built.as_millis(),
                (started.elapsed() - built).as_millis()
            ),
            RestartOutcome::NotOpen => println!(
                "  {} rebuilt {}; it is not open, so its next open loads it",
                "•".cyan(),
                path.cyan()
            ),
            // A page that would not load, no runtime or a test run holding the app: the full
            // reload path handles each.
            RestartOutcome::Failed(message) => {
                eprintln!("  {} {path}: {message}; reloading instead", "✗".red());
                return false;
            }
            RestartOutcome::NotConnected | RestartOutcome::Deferred => return false,
        }
    }
    true
}

#[derive(Debug, PartialEq, Eq)]
enum Reload {
    Done,
    /// It did not build: the app runs what it ran, without the edits.
    Failed,
    Deferred,
}

/// Where a full reload's time went, from the first save to the restart request.
struct ReloadTimes {
    waited: Duration,
    build: Duration,
    restart: Duration,
}

impl std::fmt::Display for ReloadTimes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} ms (edit settled {} ms, build {} ms, restart request {} ms)",
            (self.waited + self.build + self.restart).as_millis(),
            self.waited.as_millis(),
            self.build.as_millis(),
            self.restart.as_millis()
        )
    }
}

fn reload_one(
    state: &DevServerState,
    app_id: &str,
    options: &LxAppWatchOptions,
    changed: &BTreeSet<PathBuf>,
    view: &mut ViewProblems,
    waited: Duration,
) -> Reload {
    println!("  {} rebuilding {}...", "↻".cyan(), app_id.cyan());
    let started = std::time::Instant::now();
    view.clear();
    if let Err(err) = state.rebuild_lxapp(app_id, options.release) {
        let report = format!("{err:#}");
        eprintln!("  {} auto-reload {app_id} failed: {report}", "✗".red());
        *view = view_problems(&report);
        return Reload::Failed;
    }
    state.recheck_view_wire();
    let build = started.elapsed();
    let Some(outcome) = state.reload_rebuilt(app_id) else {
        let cause = match changed.iter().next() {
            Some(path) if changed.len() > 1 => {
                format!("{} and {} more", path.display(), changed.len() - 1)
            }
            Some(path) => path.display().to_string(),
            None => "an edit".to_string(),
        };
        println!(
            "  {} {} unchanged after {cause}, not reloaded",
            "·".dimmed(),
            app_id.cyan()
        );
        return Reload::Done;
    };
    let times = ReloadTimes {
        waited,
        build,
        restart: started.elapsed() - build,
    };
    match outcome {
        Ok(RestartOutcome::Restarted) => {
            // The restart itself runs in the app after this; its log shows the reopen.
            println!("  {} reloaded {} in {times}", "✓".green(), app_id.cyan());
        }
        Ok(RestartOutcome::NotConnected) => {
            println!(
                "  {} rebuilt {} (reloads when the app connects)",
                "✓".green(),
                app_id.cyan()
            );
        }
        Ok(RestartOutcome::Deferred) => {
            println!(
                "  {} rebuilt {}; a test run started meanwhile — reload deferred until it ends",
                "•".cyan(),
                app_id.cyan()
            );
            return Reload::Deferred;
        }
        Ok(RestartOutcome::NotOpen) => {
            println!(
                "  {} rebuilt {} (loads the next time it opens)",
                "✓".green(),
                app_id.cyan()
            );
        }
        Ok(RestartOutcome::Failed(message)) => {
            eprintln!(
                "  {} rebuilt {app_id}, restart failed: {message}; {}",
                "✗".red(),
                super::server::RELOAD_OWED
            );
        }
        Err(err) if err.is::<super::server::AppInBackground>() => {
            println!(
                "  {} rebuilt {}; the app is in the background, so it reloads when it comes back",
                "•".cyan(),
                app_id.cyan()
            );
        }
        Err(err) => {
            eprintln!(
                "  {} rebuilt {app_id}, restart failed: {err:#} (retried when the app reconnects)",
                "✗".red()
            );
        }
    }
    Reload::Done
}

#[derive(Debug, PartialEq, Eq)]
enum SubtreeChange {
    Appeared,
    Removed,
}

/// Whether `path`, reported by an event, is a top-level directory of a root
/// that has just appeared (not yet watched recursively) or is gone (and was).
fn subtree_change(
    roots: &[WatchRoot],
    subtrees: &BTreeSet<PathBuf>,
    path: &Path,
) -> Option<SubtreeChange> {
    let parent = path.parent()?;
    let top_level = roots
        .iter()
        .any(|root| strip_verbatim_prefix(&root.path) == strip_verbatim_prefix(parent));
    if !top_level {
        return None;
    }
    let watched = subtrees.contains(path);
    match (path.is_dir(), watched) {
        (true, false) => Some(SubtreeChange::Appeared),
        (false, true) if !path.exists() => Some(SubtreeChange::Removed),
        _ => None,
    }
}

/// The workspace members that build the apps' outside inputs and their watch roots.
#[derive(Default)]
struct LinkedBuilds {
    builds: Vec<crate::preflight::LinkedBuild>,
    watched: BTreeSet<PathBuf>,
}

impl LinkedBuilds {
    /// The member whose sources `path` is one of.
    fn source_of(&self, path: &Path) -> Option<&crate::preflight::LinkedBuild> {
        let path = super::gpu_swap::canonical(path);
        self.builds
            .iter()
            .find(|build| path.starts_with(&build.src))
    }

    fn refresh(
        &mut self,
        watcher: &mut RecommendedWatcher,
        external: &std::collections::BTreeMap<PathBuf, Vec<String>>,
    ) {
        self.builds = crate::preflight::linked_builds(external.keys().map(PathBuf::as_path));
        let mut wanted: BTreeSet<PathBuf> = self
            .builds
            .iter()
            .map(|build| {
                // One FSEvents root covers both sources and all nested output directories.
                if cfg!(target_os = "macos") {
                    build.packages.clone()
                } else {
                    build.src.clone()
                }
            })
            .filter(|src| src.is_dir())
            .collect();
        for dir in self.watched.difference(&wanted) {
            let _ = watcher.unwatch(dir);
        }
        wanted.retain(|dir| {
            if !self.watched.contains(dir)
                && let Err(err) = watcher.watch(dir, RecursiveMode::Recursive)
            {
                eprintln!("⚠ lxapp watch: {}: {err}", dir.display());
                return false;
            }
            true
        });
        self.watched = wanted;
    }
}

/// Points `external` at the GPU page inputs outside every root, and the watcher at their
/// directories and at the sources of the members that build them.
fn refresh_external(
    watcher: &mut RecommendedWatcher,
    roots: &[WatchRoot],
    record: &dyn Fn(&WatchRoot) -> PathBuf,
    external: &mut std::collections::BTreeMap<PathBuf, Vec<String>>,
    dirs: &mut BTreeSet<PathBuf>,
    linked: &mut LinkedBuilds,
) {
    *external = external_inputs(roots, record);
    linked.refresh(watcher, external);
    let wanted: BTreeSet<PathBuf> = external
        .keys()
        .filter(|file| {
            !cfg!(target_os = "macos")
                || (!has_ignored_dir(file, &["dist"])
                    && !linked.watched.iter().any(|root| file.starts_with(root)))
        })
        .filter_map(|file| file.parent().map(Path::to_path_buf))
        .collect();
    for dir in dirs.difference(&wanted) {
        if !linked.watched.contains(dir) {
            let _ = watcher.unwatch(dir);
        }
    }
    for dir in wanted.difference(dirs) {
        if let Err(err) = watcher.watch(dir, RecursiveMode::NonRecursive) {
            eprintln!("⚠ lxapp watch: {}: {err}", dir.display());
        }
    }
    *dirs = wanted;
}

/// Each GPU page input outside every root, with every app whose pages compile from it: two
/// apps can share a linked package, and a save to it is an edit of both.
fn external_inputs(
    roots: &[WatchRoot],
    record: &dyn Fn(&WatchRoot) -> PathBuf,
) -> std::collections::BTreeMap<PathBuf, Vec<String>> {
    let mut external: std::collections::BTreeMap<PathBuf, Vec<String>> = Default::default();
    for root in roots {
        for file in recorded_inputs(root, &record(root)) {
            if root_for_path(roots, &file).is_none() {
                let apps = external.entry(file).or_default();
                if !apps.contains(&root.app_id) {
                    apps.push(root.app_id.clone());
                }
            }
        }
    }
    external
}

/// The files `root`'s last build compiled from outside it: its GPU pages', its Logic
/// bundle's and its WebView pages', each as its record (`gpu_record` and those beside it) lists them.
fn recorded_inputs(root: &WatchRoot, gpu_record: &Path) -> BTreeSet<PathBuf> {
    let mut files = super::gpu_swap::external_inputs(&root.path, gpu_record);
    let read = |kind: &str| fs::read_to_string(crate::lxapp::record_beside(gpu_record, kind)).ok();
    let mut listed: Vec<String> = read("logic")
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    if let Some(pages) = read("webview").and_then(|text| {
        serde_json::from_str::<std::collections::BTreeMap<String, Vec<String>>>(&text).ok()
    }) {
        listed.extend(pages.into_values().flatten());
    }
    let inside = super::gpu_swap::canonical(&root.path);
    files.extend(
        listed
            .iter()
            .map(|file| super::gpu_swap::canonical(&root.path.join(file)))
            .filter(|file| !file.starts_with(&inside)),
    );
    files
}

/// The `src/` of each route crate the roots call, and the apps that call it.
#[derive(Default)]
struct NativeSources(std::collections::BTreeMap<PathBuf, Vec<String>>);

impl NativeSources {
    /// The apps a saved `.rs` file under a route crate's `src/` feeds.
    fn callers(&self, path: &Path) -> Option<&[String]> {
        if path.extension().is_none_or(|ext| ext != "rs") || is_ignored_path(path) {
            return None;
        }
        let path = super::gpu_swap::canonical(strip_verbatim_prefix(path));
        self.0
            .iter()
            .find(|(src, _)| path.starts_with(src))
            .map(|(_, apps)| apps.as_slice())
    }
}

fn native_sources(roots: &[WatchRoot]) -> NativeSources {
    let mut sources = NativeSources::default();
    for root in roots {
        for src in crate::lxapp::native_route_sources(&root.path) {
            let apps = sources
                .0
                .entry(super::gpu_swap::canonical(&src))
                .or_default();
            if !apps.contains(&root.app_id) {
                apps.push(root.app_id.clone());
            }
        }
    }
    sources
}

fn refresh_native_sources(
    watcher: &mut RecommendedWatcher,
    roots: &[WatchRoot],
    sources: &mut NativeSources,
) {
    let next = native_sources(roots);
    for src in sources.0.keys().filter(|src| !next.0.contains_key(*src)) {
        let _ = watcher.unwatch(src);
    }
    for src in next.0.keys().filter(|src| !sources.0.contains_key(*src)) {
        if let Err(err) = watcher.watch(src, RecursiveMode::Recursive) {
            eprintln!("⚠ lxapp watch: {}: {err}", src.display());
        }
    }
    *sources = next;
}

/// A route crate changed: rewrite the app's clients, type-check its pages against them, and
/// say that the running host still serves the old routes.
/// Whether a source under `root` changed after `build_dir` was last written, skipping what
/// the watcher never counts as an edit. A copy can keep its source's time, so the build's own
/// directory dates it.
fn edited_since_build(root: &Path, build_dir: &Path) -> bool {
    let modified = |path: &Path| fs::metadata(path).and_then(|meta| meta.modified()).ok();
    let Some(built) = modified(build_dir) else {
        return false;
    };
    let edited = |path: &Path| modified(path).is_some_and(|changed| changed > built);
    // A theme may extend files outside the lxapp.
    let theme = crate::theme::files(&root.join(crate::theme::THEME_PATH));
    if theme.iter().any(|file| edited(file)) {
        return true;
    }
    let specs = specs_dir(root);
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        if is_ignored_path(&path) || path.starts_with(&specs) {
            continue;
        }
        if path.is_dir() {
            if let Ok(entries) = fs::read_dir(&path) {
                pending.extend(entries.filter_map(|entry| entry.ok().map(|entry| entry.path())));
            }
        } else if edited(&path) {
            return true;
        }
    }
    false
}

fn regenerate_native(app_id: &str, dir: &Path, type_checks: &mut TypeChecks) {
    match crate::lxapp::regenerate_native_clients(dir) {
        Ok(true) => {
            println!(
                "  {} {}: native routes changed, clients regenerated; restart `lingxia dev` to rebuild the host",
                "•".yellow(),
                app_id.cyan()
            );
            type_checks.schedule(app_id, dir);
        }
        Ok(false) => println!(
            "  {} {}: native code changed; restart `lingxia dev` to rebuild the host",
            "•".yellow(),
            app_id.cyan()
        ),
        Err(err) => println!(
            "  {} {}: native clients not regenerated: {err:#}",
            "⚠".yellow(),
            app_id.cyan()
        ),
    }
}

/// The lxapp's own `theme.json`, at its root, or a file it extends or draws in, wherever that lies.
pub(super) fn is_lxapp_theme(root: &Path, path: &Path) -> bool {
    may_be_of_theme(path) && theme_files(&root.join(crate::theme::THEME_PATH)).contains(path)
}

fn is_json(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "json")
}

/// By its name alone, before any theme is read.
fn may_be_of_theme(path: &Path) -> bool {
    let font =
        |ext: &std::ffi::OsStr| ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf");
    is_json(path) || path.extension().is_some_and(font)
}

/// The files of the theme at `path`, as events name them: with their folders resolved.
fn theme_files(path: &Path) -> BTreeSet<PathBuf> {
    crate::theme::files(path)
        .iter()
        .map(|file| {
            let file = strip_verbatim_prefix(file);
            match (file.parent().map(dunce::canonicalize), file.file_name()) {
                (Some(Ok(dir)), Some(name)) => dir.join(name),
                _ => file.to_path_buf(),
            }
        })
        .collect()
}

/// Watches every folder a theme is read from that no other watch covers.
fn refresh_theme_dirs(
    watcher: &mut RecommendedWatcher,
    roots: &[WatchRoot],
    host_themes: Option<&HostThemes>,
    subtrees: &BTreeSet<PathBuf>,
    dirs: &mut BTreeSet<PathBuf>,
) {
    let of_lxapps = roots
        .iter()
        .flat_map(|root| folders_of(&root.path.join(crate::theme::THEME_PATH)));
    let wanted = of_lxapps.chain(host_themes.into_iter().flat_map(HostThemes::folders));
    dirs.retain(|dir| dir.is_dir());
    for dir in wanted.collect::<BTreeSet<_>>() {
        // A second watch would end the first.
        if dirs.contains(&dir)
            || roots.iter().any(|root| root.path == dir)
            || subtrees.iter().any(|subtree| dir.starts_with(subtree))
        {
            continue;
        }
        match watcher.watch(&dir, RecursiveMode::NonRecursive) {
            Ok(()) => {
                dirs.insert(dir);
            }
            Err(err) => eprintln!("⚠ lxapp watch: {}: {err}", dir.display()),
        }
    }
}

/// The folders of a theme's files: folders, as an editor may save by replacing the file.
fn folders_of(theme: &Path) -> BTreeSet<PathBuf> {
    theme_files(theme)
        .iter()
        .filter_map(|file| file.parent())
        .filter(|dir| dir.is_dir())
        .map(Path::to_path_buf)
        .collect()
}

struct HostThemes<'a> {
    source: &'a HostSource,
    inputs: BTreeSet<PathBuf>,
}

impl<'a> HostThemes<'a> {
    fn new(source: &'a HostSource) -> Self {
        let mut themes = Self {
            source,
            inputs: BTreeSet::new(),
        };
        themes.refresh();
        themes
    }

    fn refresh(&mut self) {
        self.inputs = match self.source {
            HostSource::File(file) => theme_files(file),
            HostSource::LxApp(file) => {
                let mut inputs = theme_files(file);
                if let Ok(Some(source)) = HostSource::resolve(file.parent().unwrap()) {
                    inputs.extend(HostThemes::new(&source).inputs);
                }
                inputs
            }
            HostSource::Template(theme) => theme_files(&theme.path),
            HostSource::Project(root) => {
                let mut inputs: BTreeSet<_> = crate::theme::host_files(root)
                    .iter()
                    .flat_map(|file| theme_files(file))
                    .collect();
                inputs.insert(root.join(crate::config::HOST_CONFIG_FILE));
                inputs.insert(root.join(crate::theme::HOST_THEMES_DIR));
                inputs
            }
        };
        // A missing base can be repaired by creating its whole folder.
        let missing: Vec<_> = self
            .inputs
            .iter()
            .flat_map(|file| file.ancestors().skip(1).take_while(|dir| !dir.is_dir()))
            .map(Path::to_owned)
            .collect();
        self.inputs.extend(missing);
    }

    fn holds(&self, path: &Path) -> bool {
        self.inputs.contains(path)
            || matches!(self.source, HostSource::Project(root)
                if is_json(path) && path.parent().is_some_and(|dir| dir == root.join(crate::theme::HOST_THEMES_DIR)))
    }

    fn folders(&self) -> BTreeSet<PathBuf> {
        let mut folders: BTreeSet<_> = self
            .inputs
            .iter()
            .filter_map(|file| file.parent())
            .filter(|dir| dir.is_dir())
            .map(Path::to_owned)
            .collect();
        if let HostSource::Project(root) = self.source {
            let dir = root.join(crate::theme::HOST_THEMES_DIR);
            if dir.is_dir() {
                folders.insert(dir);
            }
        }
        folders
    }
}

fn is_reload_event(kind: EventKind) -> bool {
    !matches!(kind, EventKind::Access(_) | EventKind::Other)
}

fn root_for_path<'a>(roots: &'a [WatchRoot], path: &Path) -> Option<&'a WatchRoot> {
    let path = strip_verbatim_prefix(path);
    roots
        .iter()
        .filter(|root| path.starts_with(strip_verbatim_prefix(&root.path)))
        .max_by_key(|root| root.path.as_os_str().len())
}

fn strip_verbatim_prefix(path: &Path) -> &Path {
    path.to_str()
        .and_then(|value| value.strip_prefix(r"\\?\"))
        .map(Path::new)
        .unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_does_not_wait_out_a_rebuild_in_flight() {
        let busy = LxAppWatch {
            thread: Some(thread::spawn(|| thread::sleep(Duration::from_secs(30)))),
        };
        let started = std::time::Instant::now();
        assert!(!busy.join_within(Duration::from_millis(200)));
        assert!(started.elapsed() < Duration::from_secs(2));
        let idle = LxAppWatch {
            thread: Some(thread::spawn(|| {})),
        };
        assert!(idle.join_within(Duration::from_secs(2)));
    }

    /// These tests keep each app's record in the app itself.
    fn record_in_root(root: &WatchRoot) -> PathBuf {
        root.path.join(".lingxia/gpu-inputs.json")
    }
    use std::fs;

    fn write(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, contents).unwrap();
    }

    /// A report the View has no part in.
    fn types(report: &str) -> DevReport {
        DevReport {
            terminal: report.to_owned(),
            app: report.to_owned(),
        }
    }

    #[test]
    fn a_type_error_the_view_has_told_is_shown_in_the_app_alone() {
        let mut last = Some(types(""));
        let app = "1 type error\npages/a.tsx:1:1: VIEW_PROP: x is not a property of <text>";
        let told = DevReport {
            terminal: String::new(),
            app: app.to_owned(),
        };
        assert_eq!(
            outcome(&mut last, Ok(told)),
            Outcome {
                line: None,
                pages: Some(Some(app.to_owned()))
            }
        );
        assert_eq!(
            outcome(&mut last, Ok(types(""))),
            Outcome {
                line: None,
                pages: Some(None)
            }
        );
    }

    #[test]
    fn a_check_that_cannot_run_never_paints_the_app() {
        let mut last = None;
        for _ in 0..2 {
            let failed = outcome(&mut last, Err("Type check failed:\nworker exited".into()));
            assert_eq!(failed.pages, None);
            assert!(failed.line.unwrap().starts_with("type check skipped: "));
        }
        // Nothing was shown, but the first real result still reaches the app.
        assert_eq!(outcome(&mut last, Ok(types(""))).pages, Some(None));
    }

    #[test]
    fn a_failing_type_check_is_shown_in_the_terminal_and_the_app_and_a_clean_one_clears_it() {
        let mut last = None;
        // The first check is clean: nothing to say, nothing shown.
        assert_eq!(
            outcome(&mut last, Ok(types(""))),
            Outcome {
                line: None,
                pages: Some(None)
            }
        );
        let report = "1 type error\npages/a.tsx:1:1: TS2345: x".to_string();
        assert_eq!(
            outcome(&mut last, Ok(types(&report))),
            Outcome {
                line: Some(report.clone()),
                pages: Some(Some(report.clone()))
            }
        );
        // The same errors after another save stay quiet.
        assert_eq!(
            outcome(&mut last, Ok(types(&report))),
            Outcome {
                line: None,
                pages: None
            }
        );
        // A check that cannot run is the terminal's alone: the app keeps the real errors it shows.
        let node = "Failed to start Node.js TypeScript worker; is Node.js installed?";
        assert_eq!(
            outcome(&mut last, Err(node.into())),
            Outcome {
                line: Some(format!("type check skipped: {node}")),
                pages: None
            }
        );
        // The next good save clears the app's banner.
        assert_eq!(
            outcome(&mut last, Ok(types(""))),
            Outcome {
                line: Some("types clean".into()),
                pages: Some(None)
            }
        );
        assert_eq!(
            outcome(&mut last, Ok(types(""))),
            Outcome {
                line: None,
                pages: None
            }
        );
        outcome(&mut last, Ok(types(&report)));
        assert_eq!(
            outcome(&mut last, Ok(types(""))).line.as_deref(),
            Some("types clean")
        );
    }

    #[test]
    fn an_edit_saved_while_the_host_built_is_found_at_startup() {
        let dir = tempfile::tempdir().unwrap();
        let (root, build) = (dir.path().join("app"), dir.path().join("build"));
        write(&root.join("pages/a/index.tsx"), "x");
        write(&root.join("node_modules/p/index.js"), "x");
        std::thread::sleep(Duration::from_millis(20));
        fs::create_dir_all(&build).unwrap();
        assert!(!edited_since_build(&root, &build));
        std::thread::sleep(Duration::from_millis(20));
        write(&root.join("node_modules/p/index.js"), "y");
        assert!(!edited_since_build(&root, &build), "outside the sources");
        write(&root.join("i18n/en-US.json"), "{}");
        assert!(edited_since_build(&root, &build));
        assert!(!edited_since_build(&root, &dir.path().join("never-built")));
    }

    #[test]
    fn an_edit_of_a_theme_file_outside_the_lxapp_is_found_at_startup() {
        let dir = tempfile::tempdir().unwrap();
        let (root, build) = (dir.path().join("app"), dir.path().join("build"));
        let base = dir.path().join("shared/base.json");
        write(
            &root.join("theme.json"),
            r#"{ "extends": "../shared/brand.json" }"#,
        );
        write(
            &dir.path().join("shared/brand.json"),
            r#"{ "extends": "./base.json" }"#,
        );
        write(&base, "{}");
        std::thread::sleep(Duration::from_millis(20));
        fs::create_dir_all(&build).unwrap();
        assert!(!edited_since_build(&root, &build));
        std::thread::sleep(Duration::from_millis(20));
        write(&dir.path().join("shared/other.json"), "{}");
        assert!(!edited_since_build(&root, &build), "nothing extends it");
        write(&base, r##"{ "accent": "#1d4ed8" }"##);
        assert!(edited_since_build(&root, &build));
    }

    #[test]
    fn a_theme_save_is_told_apart_from_other_edits() {
        let root = Path::new("/p/lxapp");
        assert!(is_lxapp_theme(root, &root.join("theme.json")));
        assert!(!is_lxapp_theme(root, &root.join("pages/theme.json")));
        let dir = tempfile::tempdir().unwrap();
        let project = dunce::canonicalize(dir.path()).unwrap();
        let (app, shared) = (project.join("app"), project.join("shared"));
        write(
            &app.join("theme.json"),
            r#"{ "extends": "../shared/brand.json" }"#,
        );
        write(
            &shared.join("brand.json"),
            r#"{ "extends": "./missing.json" }"#,
        );
        write(&shared.join("other.json"), "{}");
        assert!(is_lxapp_theme(&app, &shared.join("brand.json")));
        assert!(is_lxapp_theme(&app, &shared.join("missing.json")));
        assert!(!is_lxapp_theme(&app, &shared.join("other.json")));
        let source = HostSource::Project("/p".into());
        let themes = HostThemes::new(&source);
        assert!(themes.holds(Path::new("/p/themes/brand.json")));
        assert!(!themes.holds(Path::new("/p/themes/notes.md")));
        assert!(!themes.holds(Path::new("/p/lxapp/themes/brand.json")));
        for source in [
            HostSource::File(app.join("theme.json")),
            HostSource::LxApp(app.join("theme.json")),
        ] {
            let named = HostThemes::new(&source);
            assert!(named.holds(&app.join("theme.json")));
            assert!(named.holds(&shared.join("brand.json")), "it extends it");
            assert!(!named.holds(&shared.join("other.json")));
            assert!(!named.holds(&app.join("lxapp.json")));
            assert_eq!(
                named.folders(),
                BTreeSet::from([app.clone(), shared.clone()])
            );
        }
        let folder = project.join("themes");
        write(
            &folder.join("ocean.json"),
            r#"{ "extends": "../shared/other.json" }"#,
        );
        let source = HostSource::Project(project.clone());
        let themes = HostThemes::new(&source);
        assert!(themes.holds(&shared.join("other.json")));
        assert!(!themes.holds(&shared.join("brand.json")));
        assert_eq!(themes.folders(), BTreeSet::from([project, folder, shared]));
    }

    #[test]
    fn an_enclosing_project_can_gain_its_first_theme_and_change_what_it_extends() {
        let dir = tempfile::tempdir().unwrap();
        let project = dunce::canonicalize(dir.path()).unwrap();
        let app = project.join("apps/home");
        let config = project.join("lingxia.yaml");
        write(&app.join("lxapp.json"), r#"{"appId":"home"}"#);
        write(&config, "{}");
        let source = HostSource::resolve(&app).unwrap().unwrap();
        let mut themes = HostThemes::new(&source);
        let folder = project.join("themes");
        assert!(themes.folders().contains(&project));
        assert!(themes.holds(&folder));
        assert!(themes.holds(&config));
        let theme = folder.join("ocean.json");
        let base = project.join("shared/base.json");
        write(&theme, r#"{"extends":"../shared/base.json"}"#);
        assert!(themes.holds(&theme));
        themes.refresh();
        assert!(themes.folders().contains(&folder));
        assert!(themes.holds(base.parent().unwrap()));
        write(&base, "{}");
        themes.refresh();
        assert!(themes.folders().contains(base.parent().unwrap()));
        assert!(themes.holds(&base));
        write(&theme, "{}");
        themes.refresh();
        assert!(!themes.holds(&base));
        fs::remove_file(&theme).unwrap();
        assert!(themes.holds(&theme));
    }

    #[test]
    fn a_font_a_theme_names_is_saved_as_the_theme_is() {
        let dir = tempfile::tempdir().unwrap();
        let project = dunce::canonicalize(dir.path()).unwrap();
        let (app, fonts) = (project.join("app"), project.join("fonts"));
        write(
            &app.join("theme.json"),
            r#"{ "font": { "sans": "../fonts/brand.otf" } }"#,
        );
        write(&fonts.join("brand.otf"), "");
        write(&fonts.join("other.otf"), "");
        assert!(is_lxapp_theme(&app, &fonts.join("brand.otf")));
        assert!(!is_lxapp_theme(&app, &fonts.join("other.otf")));
        let source = HostSource::File(app.join("theme.json"));
        let themes = HostThemes::new(&source);
        assert!(themes.holds(&fonts.join("brand.otf")));
        assert_eq!(themes.folders(), BTreeSet::from([app.clone(), fonts]));
        // A font beside the product's themes is of none of them until one names it.
        let source = HostSource::Project(project);
        let themes = HostThemes::new(&source);
        assert!(!themes.holds(&app.join("spare.ttf")));
    }

    #[test]
    fn discover_standalone_lxapp_root() {
        let temp = tempfile::tempdir().unwrap();
        write(
            &temp.path().join("lxapp.json"),
            r#"{"appId":"chat","appName":"Chat","version":"1.0.0","pages":[]}"#,
        );
        let roots = discover_watch_roots(temp.path()).unwrap();
        assert_eq!(
            roots,
            vec![WatchRoot {
                app_id: "chat".into(),
                path: temp.path().to_path_buf(),
            }]
        );
    }

    #[test]
    fn a_reload_names_each_phase_and_their_sum() {
        let times = ReloadTimes {
            waited: Duration::from_millis(400),
            build: Duration::from_millis(1520),
            restart: Duration::from_millis(31),
        };
        assert_eq!(
            times.to_string(),
            "1951 ms (edit settled 400 ms, build 1520 ms, restart request 31 ms)"
        );
    }

    #[test]
    fn a_changed_app_id_needs_a_relaunch_and_other_keys_do_not() {
        let temp = tempfile::tempdir().unwrap();
        let manifest = temp.path().join("lxapp.json");
        let root = WatchRoot {
            app_id: "chat".into(),
            path: temp.path().to_path_buf(),
        };
        write(
            &manifest,
            r#"{"appId":"chat","appName":"Talk","languages":["fr"],"pages":[]}"#,
        );
        assert_eq!(relaunch_keys(&root), None);
        write(&manifest, r#"{"appId":"chat2","pages":[]}"#);
        assert_eq!(relaunch_keys(&root).as_deref(), Some("appId"));
        // A manifest mid-save is not a relaunch: the next save decides.
        write(&manifest, r#"{"appId":"#);
        assert_eq!(relaunch_keys(&root), None);
    }

    #[test]
    fn a_saved_rust_file_in_the_route_crate_is_a_native_edit_of_its_callers() {
        let temp = tempfile::tempdir().unwrap();
        write(
            &temp.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\n",
        );
        write(&temp.path().join("src/lib.rs"), "");
        write(
            &temp.path().join("app/lxapp.json"),
            r#"{"appId":"demo","appName":"Demo","version":"1.0.0","pages":[]}"#,
        );
        let roots = vec![WatchRoot {
            app_id: "demo".into(),
            path: temp.path().join("app"),
        }];
        let sources = native_sources(&roots);
        let demo = ["demo".to_string()];
        assert_eq!(
            sources.callers(&temp.path().join("src/notes/mod.rs")),
            Some(&demo[..])
        );
        assert_eq!(sources.callers(&temp.path().join("src/notes.txt")), None);
        assert_eq!(
            sources.callers(&temp.path().join("app/pages/home.rs")),
            None
        );
        assert_eq!(sources.callers(&temp.path().join("src/lib.rs~")), None);
    }

    #[test]
    fn discover_host_bundle_paths_and_skip_package_only() {
        let temp = tempfile::tempdir().unwrap();
        write(
            &temp.path().join("lingxia.yaml"),
            "app:\n  projectName: demo-host\n  packageId: app.example.demohost\n  productName: Demo Host\n  productVersion: 1.0.0\n  platforms: [windows]\n  controlAppId: demo\nresources:\n  bundles:\n    - type: lxapp\n      appId: demo\n      path: home\n    - type: lxapp\n      appId: settings\n      path: settings\n    - type: lxapp\n      appId: packaged\n      package: \"@demo/packaged\"\n      version: \"1.0.0\"\n    - type: lxapp\n      appId: missing\n      path: nowhere\n",
        );
        write(
            &temp.path().join("home/lxapp.json"),
            r#"{"appId":"demo","appName":"Demo","version":"1.0.0","pages":[]}"#,
        );
        write(
            &temp.path().join("settings/lxapp.json"),
            r#"{"appId":"settings","appName":"Settings","version":"1.0.0","pages":[]}"#,
        );

        let roots = discover_watch_roots(temp.path()).unwrap();
        assert_eq!(
            roots,
            vec![
                WatchRoot {
                    app_id: "demo".into(),
                    path: temp.path().join("home"),
                },
                WatchRoot {
                    app_id: "settings".into(),
                    path: temp.path().join("settings"),
                },
            ]
        );
    }

    #[test]
    fn a_top_level_directory_made_later_is_watched_and_one_removed_is_dropped() {
        let temp = tempfile::tempdir().unwrap();
        let roots = vec![WatchRoot {
            app_id: "demo".into(),
            path: temp.path().to_path_buf(),
        }];
        let mut subtrees = BTreeSet::new();
        let mocks = temp.path().join("mocks");
        // Not there yet: nothing to watch.
        assert_eq!(subtree_change(&roots, &subtrees, &mocks), None);
        fs::create_dir_all(mocks.join("fixtures")).unwrap();
        assert_eq!(
            subtree_change(&roots, &subtrees, &mocks),
            Some(SubtreeChange::Appeared)
        );
        // Only top-level directories: nested ones are covered recursively.
        assert_eq!(
            subtree_change(&roots, &subtrees, &mocks.join("fixtures")),
            None
        );
        subtrees.insert(mocks.clone());
        assert_eq!(subtree_change(&roots, &subtrees, &mocks), None);
        fs::remove_dir_all(&mocks).unwrap();
        assert_eq!(
            subtree_change(&roots, &subtrees, &mocks),
            Some(SubtreeChange::Removed)
        );
        subtrees.remove(&mocks);
        // Made again: watched again.
        fs::create_dir_all(&mocks).unwrap();
        assert_eq!(
            subtree_change(&roots, &subtrees, &mocks),
            Some(SubtreeChange::Appeared)
        );
        // A file at the top level is not a subtree.
        write(&temp.path().join("app.ts"), "");
        assert_eq!(
            subtree_change(&roots, &subtrees, &temp.path().join("app.ts")),
            None
        );
    }

    #[test]
    fn a_sibling_bundle_root_matches_resolved_event_paths() {
        let temp = tempfile::tempdir().unwrap();
        let workspace = dunce::canonicalize(temp.path()).unwrap();
        fs::create_dir_all(workspace.join("host")).unwrap();
        write(&workspace.join("chat/lxapp.json"), r#"{"appId":"chat"}"#);
        let root = resolved_root(WatchRoot {
            app_id: "chat".into(),
            path: workspace.join("host/../chat"),
        });
        let event = workspace.join("chat/pages/index.tsx");
        assert_eq!(
            root_for_path(&[root], &event).map(|r| r.app_id.as_str()),
            Some("chat")
        );
    }

    #[test]
    fn a_new_mocks_dir_is_watched_recursively_by_the_session() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let roots = vec![WatchRoot {
            app_id: "demo".into(),
            path: root.clone(),
        }];
        let (tx, rx) = mpsc::channel();
        let mut watcher = RecommendedWatcher::new(tx, notify::Config::default()).unwrap();
        let mut subtrees = BTreeSet::new();
        for (path, mode) in watch_entries(&root) {
            watcher.watch(&path, mode).unwrap();
        }
        let mocks = root.join("mocks");
        fs::create_dir_all(&mocks).unwrap();
        // The session's loop: a new top-level directory gets a recursive watch.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !subtrees.contains(&mocks) && std::time::Instant::now() < deadline {
            if let Ok(Ok(event)) = rx.recv_timeout(Duration::from_millis(100)) {
                for path in event.paths {
                    if subtree_change(&roots, &subtrees, &path) == Some(SubtreeChange::Appeared) {
                        watcher.watch(&path, RecursiveMode::Recursive).unwrap();
                        subtrees.insert(path);
                    }
                }
            }
        }
        assert!(subtrees.contains(&mocks), "the new mocks/ was noticed");
        // A nested edit inside it is now seen, and it is a mocks path.
        std::thread::sleep(Duration::from_millis(200));
        let nested = mocks.join("data/devices.ts");
        write(&nested, "export default {};");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut seen = false;
        while !seen && std::time::Instant::now() < deadline {
            if let Ok(Ok(event)) = rx.recv_timeout(Duration::from_millis(100)) {
                seen = event.paths.iter().any(|path| {
                    path.starts_with(&mocks)
                        && super::super::mocks::is_mocks_path(&root, path)
                        && path.ends_with("devices.ts")
                });
            }
        }
        assert!(seen, "an edit inside the new mocks/ reached the watcher");
    }

    #[test]
    fn discover_empty_without_lxapp_or_host() {
        let temp = tempfile::tempdir().unwrap();
        assert!(discover_watch_roots(temp.path()).unwrap().is_empty());
    }

    #[test]
    fn a_configured_test_output_dir_is_never_an_edit() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path().join("lxapp");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            project.path().join("lxdev.json"),
            r#"{"test":{"outputRoot":"build/runs"}}"#,
        )
        .unwrap();
        let outputs = vec![test_output_dir(&root).unwrap()];
        assert!(is_output(
            &project.path().join("build/runs/latest/report.json"),
            &outputs
        ));
        assert!(is_output(
            &root.join("test-results/run-1/report.json"),
            &outputs
        ));
        assert!(!is_output(&root.join("pages/home/index.tsx"), &outputs));
        assert!(test_output_dir(tempfile::tempdir().unwrap().path()).is_none());
    }

    #[test]
    fn an_edit_to_a_spec_reloads_nothing() {
        let root = tempfile::tempdir().unwrap();
        let outputs = vec![specs_dir(root.path())];
        assert!(is_output(
            &root.path().join("tests/perf-lab.test.ts"),
            &outputs
        ));
        assert!(!is_output(
            &root.path().join("pages/tests/index.tsx"),
            &outputs
        ));
    }

    #[test]
    fn editor_save_temporaries_are_never_edits() {
        for name in [
            "index.tsx~",
            "4913",
            "index.tsx___jb_tmp___",
            "index.tsx___jb_old___",
            "index.tsx.crswap",
        ] {
            assert!(is_ignored_path(Path::new(name)), "{name}");
        }
        assert!(!is_ignored_path(Path::new("pages/home/index.tsx")));
    }

    #[test]
    fn in_place_rewriters_temporaries_are_never_edits() {
        for name in [
            ".!48213!theme.json",
            "sedAb12Cd",
            ".#index.tsx",
            "#index.tsx#",
        ] {
            assert!(is_ignored_path(&Path::new("/p/lxapp").join(name)), "{name}");
        }
        for name in [
            "theme.json",
            ".!x!theme.json",
            "sedan.ts",
            "sediment",
            "#",
            "##",
        ] {
            assert!(!is_ignored_path(Path::new(name)), "{name}");
        }
    }

    /// A scripted `sed -i` save of `theme.json` on macOS: the batch holds the temp sibling and
    /// the renamed result, and only the theme is left to push.
    #[test]
    fn a_sed_save_of_the_theme_leaves_only_the_theme() {
        let root = Path::new("/p/lxapp");
        let batch = [root.join(".!48213!theme.json"), root.join("theme.json")];
        let left: Vec<_> = batch.iter().filter(|path| !is_ignored_path(path)).collect();
        assert_eq!(left.len(), 1);
        assert!(is_lxapp_theme(root, left[0]));
    }

    #[test]
    fn ignore_build_outputs_and_editor_junk() {
        assert!(is_ignored_path(Path::new("pages/dist/index.js")));
        assert!(is_ignored_path(Path::new("node_modules/foo/index.js")));
        assert!(is_ignored_path(Path::new(
            ".lingxia/dev/sessions/a1b2c3/build/demo/logic.js"
        )));
        assert!(is_ignored_path(Path::new("target/debug/lingxia.exe")));
        assert!(is_ignored_path(Path::new("pages/home/index.tsx~")));
        assert!(is_ignored_path(Path::new("pages/home/.index.tsx.swp")));
        assert!(is_ignored_path(Path::new(
            ".dist.building-42/pages/home/index.js"
        )));
        assert!(is_ignored_path(Path::new(".dist.previous-42/logic.js")));
        assert!(is_ignored_path(Path::new("tsconfig.tsbuildinfo")));
        assert!(!is_ignored_path(Path::new("pages/home/index.tsx")));
        assert!(!is_ignored_path(Path::new("lxapp.json")));
        assert!(!is_ignored_path(Path::new("pages/home/index.ts")));
    }

    #[test]
    fn watch_entries_skip_ignored_top_level_dirs() {
        let temp = tempfile::tempdir().unwrap();
        write(&temp.path().join("lxapp.json"), "{}");
        write(&temp.path().join("pages/home/index.tsx"), "export {}");
        write(
            &temp.path().join("node_modules/pkg/index.js"),
            "module.exports = {}",
        );
        write(&temp.path().join("dist/index.js"), "void 0");
        fs::create_dir_all(temp.path().join("public")).unwrap();

        let entries = watch_entries(temp.path());
        let paths: Vec<PathBuf> = entries.iter().map(|(path, _)| path.clone()).collect();
        assert!(paths.contains(&temp.path().to_path_buf()));
        assert!(paths.contains(&temp.path().join("pages")));
        assert!(paths.contains(&temp.path().join("public")));
        assert!(!paths.contains(&temp.path().join("node_modules")));
        assert!(!paths.contains(&temp.path().join("dist")));
        #[cfg(not(target_os = "macos"))]
        assert_eq!(entries[0].1, RecursiveMode::NonRecursive);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn many_apps_share_one_stream_path_per_app_and_still_report_nested_edits() {
        let temp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(temp.path()).unwrap();
        let (tx, rx) = mpsc::channel();
        let mut watcher = RecommendedWatcher::new(tx, notify::Config::default()).unwrap();
        let mut subtrees = BTreeSet::new();
        let mut edits = BTreeSet::new();
        for app in 0..9 {
            let root = base.join(app.to_string());
            for dir in 0..20 {
                fs::create_dir_all(root.join(dir.to_string())).unwrap();
            }
            watch_root(&mut watcher, &mut subtrees, &root).unwrap();
            assert_eq!(watch_entries(&root)[0].1, RecursiveMode::Recursive);
            edits.insert(root.join("19/page.tsx"));
        }
        check_edits(rx, edits);
    }

    #[cfg(target_os = "macos")]
    fn check_edits(
        rx: mpsc::Receiver<notify::Result<notify::Event>>,
        mut edits: BTreeSet<PathBuf>,
    ) {
        for file in &edits {
            write(file, "export {}");
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !edits.is_empty() && std::time::Instant::now() < deadline {
            if let Ok(Ok(event)) = rx.recv_timeout(Duration::from_millis(100)) {
                for path in event.paths {
                    edits.remove(&path);
                }
            }
        }
        assert!(edits.is_empty(), "missed edits: {edits:?}");
    }

    #[test]
    fn external_inputs_are_linked_package_files_outside_every_root() {
        let temp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(temp.path()).unwrap();
        for file in [
            "kit/src/chip.tsx",
            "guest/pages/g/index.tsx",
            "app/pages/a/index.tsx",
        ] {
            write(&base.join(file), "");
        }
        write(
            &base.join("app/.lingxia/gpu-inputs.json"),
            r#"{"pages/a/index.tsx":["pages/a/index.tsx","../kit/src/chip.tsx","../guest/pages/g/index.tsx"]}"#,
        );
        let root = |app_id: &str, dir: &str| WatchRoot {
            app_id: app_id.into(),
            path: base.join(dir),
        };
        // A file inside another watched root is that root's edit, not this app's.
        let external = external_inputs(
            &[root("app", "app"), root("guest", "guest")],
            &record_in_root,
        );
        assert_eq!(
            external.into_iter().collect::<Vec<_>>(),
            vec![(base.join("kit/src/chip.tsx"), vec!["app".to_owned()])]
        );
        assert_eq!(
            external_inputs(&[root("guest", "guest")], &record_in_root).len(),
            0
        );
    }

    #[test]
    fn a_linked_package_file_only_logic_or_a_webview_page_compiles_from_is_an_edit() {
        let temp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(temp.path()).unwrap();
        for file in [
            "kit/dist/time.js",
            "kit/src/util.ts",
            "kit/src/web.tsx",
            "app/lxapp.ts",
            "app/pages/a/index.tsx",
        ] {
            write(&base.join(file), "");
        }
        let root = WatchRoot {
            app_id: "app".into(),
            path: base.join("app"),
        };
        let gpu = record_in_root(&root);
        write(&gpu, r#"{"pages/a/index.tsx":["pages/a/index.tsx"]}"#);
        let abs = |file: &str| base.join(file).to_string_lossy().into_owned();
        write(
            &crate::lxapp::record_beside(&gpu, "logic"),
            &serde_json::json!([
                abs("app/lxapp.ts"),
                abs("kit/dist/time.js"),
                abs("kit/src/util.ts")
            ])
            .to_string(),
        );
        write(
            &crate::lxapp::record_beside(&gpu, "webview"),
            &serde_json::json!({ "pages/w/index.tsx": [abs("kit/src/web.tsx")] }).to_string(),
        );
        let external = external_inputs(std::slice::from_ref(&root), &record_in_root);
        assert_eq!(
            external.keys().cloned().collect::<Vec<_>>(),
            [
                base.join("kit/dist/time.js"),
                base.join("kit/src/util.ts"),
                base.join("kit/src/web.tsx"),
            ]
        );
        // A linked package's build output is what its importers compile from: a rebuilt
        // `dist` is an edit, though the lxapp's own `dist` never is.
        assert!(is_linked_input(&base.join("kit/dist/time.js"), &external));
        assert!(!is_linked_input(&base.join("kit/dist/other.js"), &external));
        assert!(!is_linked_input(&base.join("app/dist/time.js"), &external));
    }

    #[test]
    fn a_save_in_the_sources_of_a_package_an_app_compiles_from_the_dist_of_is_its_build() {
        let temp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(temp.path()).unwrap();
        write(
            &base.join("packages/package.json"),
            r#"{"workspaces":["*"]}"#,
        );
        write(
            &base.join("packages/kit/package.json"),
            r#"{"name":"@x/kit","scripts":{"build":"tsc"}}"#,
        );
        for file in [
            "lingxia-sdk/.keep",
            "packages/kit/src/time.ts",
            "packages/kit/dist/time.js",
            "app/lxapp.ts",
        ] {
            write(&base.join(file), "");
        }
        let root = WatchRoot {
            app_id: "app".into(),
            path: base.join("app"),
        };
        let gpu = record_in_root(&root);
        write(&gpu, "{}");
        write(
            &crate::lxapp::record_beside(&gpu, "logic"),
            &serde_json::json!([base.join("packages/kit/dist/time.js")]).to_string(),
        );
        let external = external_inputs(std::slice::from_ref(&root), &record_in_root);
        let (tx, _rx) = mpsc::channel();
        let mut watcher = RecommendedWatcher::new(tx, notify::Config::default()).unwrap();
        let mut linked = LinkedBuilds::default();
        linked.refresh(&mut watcher, &external);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(linked.watched, [base.join("packages/kit/src")].into());
        #[cfg(target_os = "macos")]
        {
            fs::remove_dir_all(base.join("packages/kit/dist")).unwrap();
            check_edits(
                _rx,
                [
                    base.join("packages/kit/src/time.ts"),
                    base.join("packages/kit/dist/new/time.js"),
                ]
                .into(),
            );
        }
        let kit = linked.source_of(&base.join("packages/kit/src/time.ts"));
        assert_eq!(kit.map(|build| build.name.as_str()), Some("@x/kit"));
        // Its rebuilt `dist` is the app's edit, and the app's own files are not the kit's.
        assert!(
            linked
                .source_of(&base.join("packages/kit/dist/time.js"))
                .is_none()
        );
        assert!(linked.source_of(&base.join("app/lxapp.ts")).is_none());
    }

    #[test]
    fn a_build_that_rewrites_the_inputs_is_followed_into_the_linked_package() {
        let temp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(temp.path()).unwrap();
        for file in ["kit/src/new/chip.tsx", "gallery/pages/g/index.tsx"] {
            write(&base.join(file), "");
        }
        // The record an attach finds: written before the page imported the kit.
        write(
            &base.join("gallery/.lingxia/gpu-inputs.json"),
            r#"{"pages/g/index.tsx":["pages/g/index.tsx"]}"#,
        );
        let roots = [WatchRoot {
            app_id: "gallery".into(),
            path: base.join("gallery"),
        }];
        let mut watcher = notify::recommended_watcher(|_| {}).unwrap();
        let mut external = Default::default();
        let mut dirs = BTreeSet::new();
        refresh_external(
            &mut watcher,
            &roots,
            &record_in_root,
            &mut external,
            &mut dirs,
            &mut LinkedBuilds::default(),
        );
        assert!(dirs.is_empty());
        // The attach's own build writes the record anew; the refresh after it watches the kit.
        write(
            &base.join("gallery/.lingxia/gpu-inputs.json"),
            r#"{"pages/g/index.tsx":["pages/g/index.tsx","../kit/src/new/chip.tsx"]}"#,
        );
        refresh_external(
            &mut watcher,
            &roots,
            &record_in_root,
            &mut external,
            &mut dirs,
            &mut LinkedBuilds::default(),
        );
        assert_eq!(
            dirs.into_iter().collect::<Vec<_>>(),
            vec![base.join("kit/src/new")]
        );
        assert_eq!(
            external[&base.join("kit/src/new/chip.tsx")],
            vec!["gallery".to_owned()]
        );
    }

    #[test]
    fn a_linked_package_file_two_apps_compile_from_is_an_edit_of_both() {
        let temp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(temp.path()).unwrap();
        for file in [
            "kit/src/chip.tsx",
            "kit/src/only-gallery.tsx",
            "host/pages/a/index.tsx",
            "gallery/pages/g/index.tsx",
        ] {
            write(&base.join(file), "");
        }
        write(
            &base.join("host/.lingxia/gpu-inputs.json"),
            r#"{"pages/a/index.tsx":["pages/a/index.tsx","../kit/src/chip.tsx"]}"#,
        );
        write(
            &base.join("gallery/.lingxia/gpu-inputs.json"),
            r#"{"pages/g/index.tsx":["pages/g/index.tsx","../kit/src/chip.tsx","../kit/src/only-gallery.tsx"]}"#,
        );
        let root = |app_id: &str, dir: &str| WatchRoot {
            app_id: app_id.into(),
            path: base.join(dir),
        };
        // The host app was there first; the gallery attached later still hears the shared file.
        let external = external_inputs(
            &[root("host", "host"), root("gallery", "gallery")],
            &record_in_root,
        );
        assert_eq!(
            external[&base.join("kit/src/chip.tsx")],
            vec!["host".to_owned(), "gallery".to_owned()]
        );
        assert_eq!(
            external[&base.join("kit/src/only-gallery.tsx")],
            vec!["gallery".to_owned()]
        );
    }

    #[test]
    fn root_for_path_picks_the_longest_matching_bundle() {
        let roots = vec![
            WatchRoot {
                app_id: "home".into(),
                path: PathBuf::from("/app/lxapp"),
            },
            WatchRoot {
                app_id: "settings".into(),
                path: PathBuf::from("/app/settings"),
            },
        ];
        assert_eq!(
            root_for_path(&roots, Path::new("/app/lxapp/pages/home/index.tsx"))
                .map(|root| root.app_id.as_str()),
            Some("home")
        );
        assert_eq!(
            root_for_path(&roots, Path::new("/app/settings/lxapp.json"))
                .map(|root| root.app_id.as_str()),
            Some("settings")
        );
        assert!(root_for_path(&roots, Path::new("/app/other/x")).is_none());
    }
}
