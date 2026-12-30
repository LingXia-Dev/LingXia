//! Cache executable metadata. Only a refresh or warm-up runs version probes.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use tokio::sync::{MutexGuard, OnceCell};

use super::locate::{
    self, BaseDirs, Launcher, Located, LoginEnv, ProgramSpec, ProgramStatus, Resolved, Source,
};
use super::routes::Failure;

const SCHEMA: u32 = 2;
const MAX_REMEMBERED: usize = 32;

pub(crate) trait Probe: Send + Sync + 'static {
    fn base_dirs(&self) -> BaseDirs;
    fn login_env(&self) -> impl Future<Output = Option<LoginEnv>> + Send;
    fn version(
        &self,
        program: ProgramSpec,
        resolved: Resolved,
    ) -> impl Future<Output = Option<String>> + Send;
    fn node_version(&self, node: PathBuf) -> impl Future<Output = Option<String>> + Send;
}

pub(crate) struct SystemProbe;

impl Probe for SystemProbe {
    fn base_dirs(&self) -> BaseDirs {
        locate::base_dirs()
    }

    async fn login_env(&self) -> Option<LoginEnv> {
        locate::login_env().await
    }

    async fn version(&self, program: ProgramSpec, resolved: Resolved) -> Option<String> {
        locate::probe_version(program, resolved).await
    }

    async fn node_version(&self, node: PathBuf) -> Option<String> {
        locate::probe_node_version(node).await
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedProgram {
    exe: PathBuf,
    launcher: Launcher,
    source: Source,
    path_prepend: Vec<PathBuf>,
    mtime_ms: Option<u64>,
    version: Option<String>,
    #[serde(default)]
    node_version: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Remembered {
    spec: ProgramSpec,
    owners: BTreeSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheFile {
    #[serde(default)]
    schema: u32,
    #[serde(default)]
    login_dirs: Option<Vec<PathBuf>>,
    #[serde(default)]
    nvm_dir: Option<String>,
    #[serde(default)]
    programs: BTreeMap<String, CachedProgram>,
    #[serde(default)]
    specs: BTreeMap<String, Remembered>,
}

#[derive(Default)]
struct State {
    loaded: bool,
    file: CacheFile,
    // Empty before the first attempt, initialized to None on failure.
    login: Arc<OnceCell<Option<LoginEnv>>>,
    published: bool,
    refilling: bool,
}

impl State {
    // Publish under the state lock so one lookup sees the same PATH throughout.
    fn publish(&mut self) {
        self.published = true;
        if let Some(Some(login)) = self.login.get() {
            self.file.login_dirs = Some(login.dirs.clone());
            self.file.nvm_dir = login
                .extra_env
                .iter()
                .find(|(key, _)| key == "NVM_DIR")
                .map(|(_, value)| value.clone());
        }
    }

    fn fresh(&self) -> Option<&LoginEnv> {
        if !self.published {
            return None;
        }
        self.login.get().and_then(Option::as_ref)
    }

    fn dirs(&self) -> &[PathBuf] {
        self.file.login_dirs.as_deref().unwrap_or_default()
    }

    fn search(&self, program: &ProgramSpec, base: &BaseDirs) -> Vec<PathBuf> {
        program.search_in(&locate::search_dirs(base, self.dirs()), &base.roots)
    }

    fn extra_env(&self, program: &ProgramSpec) -> Vec<(String, String)> {
        if let Some(login) = self.fresh() {
            return login.env_for(program);
        }
        self.file
            .nvm_dir
            .iter()
            .filter(|_| std::env::var_os("NVM_DIR").is_none())
            .map(|value| ("NVM_DIR".into(), value.clone()))
            .collect()
    }
}

pub(crate) struct Detector<P: Probe> {
    probe: Arc<P>,
    cache_file: OnceLock<PathBuf>,
    state: Arc<tokio::sync::Mutex<State>>,
    // Taken before `state`, by those that report versions; a run never waits for it.
    scanning: tokio::sync::Mutex<()>,
    background_env: bool,
}

fn mtime_ms(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

fn still_valid(entry: &CachedProgram) -> bool {
    if entry.mtime_ms.is_none()
        || mtime_ms(&entry.exe) != entry.mtime_ms
        || !locate::is_executable(&entry.exe)
    {
        return false;
    }
    match &entry.launcher {
        Launcher::Node { node, script, .. } => locate::is_executable(node) && script.is_file(),
        Launcher::Native { .. } | Launcher::Cmd { .. } => true,
    }
}

fn cached(located: Located, previous: Option<CachedProgram>) -> CachedProgram {
    let mut entry = CachedProgram {
        mtime_ms: mtime_ms(&located.exe),
        exe: located.exe,
        launcher: located.launcher,
        source: located.source,
        path_prepend: located.path_prepend,
        version: None,
        node_version: None,
    };
    // Same file as before (only node moved, say): the version still holds.
    if let Some(prev) = previous
        && prev.exe == entry.exe
        && prev.mtime_ms == entry.mtime_ms
    {
        entry.version = prev.version;
        if prev.launcher == entry.launcher {
            entry.node_version = prev.node_version;
        }
    }
    entry
}

fn resolved(
    program: &ProgramSpec,
    exe: &Path,
    launcher: &Launcher,
    prepend: &[PathBuf],
    dirs: &[PathBuf],
    st: Option<&State>,
) -> Resolved {
    Resolved {
        exe: exe.to_path_buf(),
        launcher: launcher.clone(),
        child_path: locate::child_path(prepend, dirs),
        extra_env: st.map(|s| s.extra_env(program)).unwrap_or_default(),
    }
}

impl<P: Probe> Detector<P> {
    pub(crate) fn new(probe: P) -> Self {
        Self {
            probe: Arc::new(probe),
            cache_file: OnceLock::new(),
            state: Default::default(),
            scanning: Default::default(),
            background_env: true,
        }
    }

    #[cfg(all(test, unix))]
    fn without_background_env(mut self) -> Self {
        self.background_env = false;
        self
    }

    fn refill_env_in_background(&self, st: &mut State) {
        if self.background_env && !st.published && !st.refilling {
            st.refilling = true;
            let login = st.login.clone();
            let probe = self.probe.clone();
            let state = Arc::downgrade(&self.state);
            let path = self.cache_file.get().cloned();
            tokio::spawn(async move {
                login.get_or_init(|| probe.login_env()).await;
                let Some(state) = state.upgrade() else { return };
                let mut st = state.lock().await;
                // A refresh may have replaced this read while the shell ran.
                if Arc::ptr_eq(&login, &st.login) && !st.published {
                    st.publish();
                    Self::persist_to(path.as_deref(), &mut st);
                }
            });
        }
    }

    pub(crate) fn set_cache_file(&self, path: PathBuf) {
        let _ = self.cache_file.set(path);
    }

    fn load(&self, st: &mut State) {
        if st.loaded {
            return;
        }
        st.loaded = true;
        if let Some(path) = self.cache_file.get()
            && let Ok(bytes) = std::fs::read(path)
            && let Ok(file) = serde_json::from_slice::<CacheFile>(&bytes)
            && file.schema == SCHEMA
        {
            st.file = file;
        }
    }

    fn persist(&self, st: &mut State) {
        Self::persist_to(self.cache_file.get().map(PathBuf::as_path), st);
    }

    fn persist_to(path: Option<&Path>, st: &mut State) {
        let Some(path) = path else { return };
        st.file.schema = SCHEMA;
        if let Some(dir) = path.parent()
            && let Ok(bytes) = serde_json::to_vec_pretty(&st.file)
            && std::fs::create_dir_all(dir).is_ok()
            && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(dir)
            && std::io::Write::write_all(&mut tmp, &bytes).is_ok()
        {
            let _ = tmp.persist(path);
        }
    }

    pub(crate) async fn warm_up(&self, named: impl Fn(&str) -> bool) {
        let _scanning = self.scanning.lock().await;
        let login = {
            let mut st = self.state.lock().await;
            self.load(&mut st);
            let file = &mut st.file;
            file.specs.retain(|name, saved| {
                saved.owners.retain(|id| named(id));
                !saved.owners.is_empty() && *name == saved.spec.name && saved.spec.check().is_ok()
            });
            file.programs
                .retain(|name, _| file.specs.contains_key(name));
            st.login.clone()
        };
        login.get_or_init(|| self.probe.login_env()).await;
        let st = self.state.lock().await;
        let wanted: Vec<_> = st.file.specs.values().map(|s| s.spec.clone()).collect();
        self.scan(st, &wanted).await;
    }

    /// Finds `wanted`, then reads the versions without the lock: a first start
    /// can take seconds, and no run should wait for it.
    async fn scan(&self, mut st: MutexGuard<'_, State>, wanted: &[ProgramSpec]) {
        st.publish();
        let base = self.probe.base_dirs();
        let shared_dirs = locate::search_dirs(&base, st.dirs());
        let mut versions = tokio::task::JoinSet::new();
        let workers = Arc::new(tokio::sync::Semaphore::new(crate::MAX_PROCESSES));
        for program in wanted {
            let dirs = program.search_in(&shared_dirs, &base.roots);
            let previous = st.file.programs.remove(&program.name);
            let Ok(located) = locate::locate_any(program, &dirs, &base.roots) else {
                continue;
            };
            // Persisted version output must not include shell credentials.
            let run = resolved(
                program,
                &located.exe,
                &located.launcher,
                &located.path_prepend,
                &dirs,
                None,
            );
            let entry = cached(located, previous);
            st.file.programs.insert(program.name.clone(), entry.clone());
            let node = match &entry.launcher {
                Launcher::Node { node, .. } => Some(node.clone()),
                Launcher::Native { .. } | Launcher::Cmd { .. } => None,
            };
            let probe = Arc::clone(&self.probe);
            let workers = workers.clone();
            let program = program.clone();
            versions.spawn(async move {
                let _worker = workers.acquire().await.unwrap();
                let version = probe.version(program.clone(), run).await;
                let node_version = match node {
                    Some(node) => probe.node_version(node).await,
                    None => None,
                };
                (program, entry, version, node_version)
            });
        }
        self.persist(&mut st);
        drop(st);
        let mut read = Vec::new();
        while let Some(joined) = versions.join_next().await {
            read.extend(joined);
        }
        let mut st = self.state.lock().await;
        for (program, found, version, node_version) in read {
            let same_spec = st
                .file
                .specs
                .get(&program.name)
                .is_some_and(|s| s.spec == program);
            if let Some(entry) = st.file.programs.get_mut(&program.name)
                && same_spec
                && entry.exe == found.exe
                && entry.mtime_ms == found.mtime_ms
                && entry.launcher == found.launcher
            {
                // Too slow to answer this time: the last known version still holds.
                entry.version = version.or(entry.version.take());
                entry.node_version = node_version.or(entry.node_version.take());
            }
        }
        self.persist(&mut st);
    }

    fn remember(&self, st: &mut State, owner: &str, wanted: &[ProgramSpec]) -> bool {
        let mut changed = false;
        for program in wanted {
            if let Some(saved) = st.file.specs.get_mut(&program.name)
                && saved.spec == *program
            {
                changed |= saved.owners.insert(owner.to_owned());
            } else {
                st.file.programs.remove(&program.name);
                st.file.specs.insert(
                    program.name.clone(),
                    Remembered {
                        spec: program.clone(),
                        owners: BTreeSet::from([owner.to_owned()]),
                    },
                );
                changed = true;
            }
        }
        // A cancelled shell read must not leave an oversized set for warm-up.
        while st.file.specs.len() > MAX_REMEMBERED {
            let Some(name) = st
                .file
                .specs
                .keys()
                .find(|name| !wanted.iter().any(|s| &s.name == *name))
                .cloned()
            else {
                break;
            };
            st.file.specs.remove(&name);
            st.file.programs.remove(&name);
            changed = true;
        }
        changed
    }

    async fn lookup(
        &self,
        st: &mut State,
        program: &ProgramSpec,
        base: &BaseDirs,
        dirty: &mut bool,
    ) -> Result<CachedProgram, Failure> {
        let previous = st.file.programs.get(&program.name);
        if let Some(entry) = previous {
            // A user-installed CLI that appeared since outranks an app or
            // managed copy; checking costs a few stats.
            let outranked = entry.source != Source::Path
                && locate::find_in(&st.search(program, base), &program.name).is_some();
            if still_valid(entry) && !outranked {
                return Ok(entry.clone());
            }
            *dirty = true;
        }
        let previous = st.file.programs.remove(&program.name);
        let mut found = locate::locate_any(program, &st.search(program, base), &base.roots);
        if found.is_err() && !st.published {
            st.login.get_or_init(|| self.probe.login_env()).await;
            st.publish();
            *dirty = true;
            found = locate::locate_any(program, &st.search(program, base), &base.roots);
        }
        let entry = cached(found?, previous);
        st.file.programs.insert(program.name.clone(), entry.clone());
        *dirty = true;
        Ok(entry)
    }

    pub(crate) async fn detect(
        &self,
        owner: &str,
        wanted: Vec<ProgramSpec>,
        refresh: bool,
    ) -> Vec<ProgramStatus> {
        let _scanning = self.scanning.lock().await;
        let mut st = self.state.lock().await;
        self.load(&mut st);
        if refresh {
            // A first read is shared with the runs that wait for it.
            let login = match st.published {
                true => Arc::default(),
                false => st.login.clone(),
            };
            drop(st);
            login.get_or_init(|| self.probe.login_env()).await;
            st = self.state.lock().await;
            st.login = login;
        }
        let mut dirty = self.remember(&mut st, owner, &wanted);
        if refresh {
            self.scan(st, &wanted).await;
            st = self.state.lock().await;
            // A run may have described one of them differently meanwhile.
            dirty = self.remember(&mut st, owner, &wanted);
        } else {
            self.refill_env_in_background(&mut st);
        }
        let base = self.probe.base_dirs();
        let mut entries = Vec::with_capacity(wanted.len());
        for program in &wanted {
            let entry = self.lookup(&mut st, program, &base, &mut dirty).await;
            entries.push(entry.ok());
        }
        let mut out = Vec::with_capacity(wanted.len());
        let login = st.fresh().filter(|env| !env.path_only);
        for (program, entry) in wanted.iter().zip(entries) {
            out.push(match entry {
                Some(entry) => ProgramStatus {
                    name: program.name.clone(),
                    login_env: login.map(|l| l.present(program)),
                    found: true,
                    path: Some(locate::display(&entry.exe)),
                    source: Some(entry.source),
                    version: entry.version,
                    node_version: entry.node_version,
                },
                None => ProgramStatus {
                    // A node shim without node: show where the shim is.
                    path: locate::find_in(&st.search(program, &base), &program.name)
                        .map(|p| locate::display(&p)),
                    name: program.name.clone(),
                    login_env: login.map(|l| l.present(program)),
                    found: false,
                    source: None,
                    version: None,
                    node_version: None,
                },
            });
        }
        if dirty {
            self.persist(&mut st);
        }
        out
    }

    pub(crate) async fn resolve(
        &self,
        owner: &str,
        program: &ProgramSpec,
        override_path: Option<&str>,
    ) -> Result<Resolved, Failure> {
        let mut st = self.state.lock().await;
        self.load(&mut st);
        // With the login PATH cached, a run that names no variables need not wait.
        if !st.published
            && (st.file.login_dirs.is_none()
                || program
                    .login_env
                    .iter()
                    .any(|key| std::env::var_os(key).is_none()))
        {
            let login = st.login.clone();
            drop(st);
            login.get_or_init(|| self.probe.login_env()).await;
            st = self.state.lock().await;
            if Arc::ptr_eq(&login, &st.login) && !st.published {
                st.publish();
                self.persist(&mut st);
            }
        } else {
            self.refill_env_in_background(&mut st);
        }
        let base = self.probe.base_dirs();
        if let Some(path) = override_path.map(str::trim).filter(|p| !p.is_empty()) {
            let dirs = st.search(program, &base);
            let located = locate::locate_path(Path::new(path), &dirs)?;
            return Ok(resolved(
                program,
                &located.exe,
                &located.launcher,
                &located.path_prepend,
                &dirs,
                Some(&st),
            ));
        }
        let mut dirty = self.remember(&mut st, owner, std::slice::from_ref(program));
        let entry = self.lookup(&mut st, program, &base, &mut dirty).await;
        if dirty {
            self.persist(&mut st);
        }
        let entry = entry?;
        Ok(resolved(
            program,
            &entry.exe,
            &entry.launcher,
            &entry.path_prepend,
            &st.search(program, &base),
            Some(&st),
        ))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::routes::StartCode;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::sync::Notify;

    use super::*;

    struct FakeProbe {
        base: Mutex<BaseDirs>,
        login: Mutex<Option<LoginEnv>>,
        paused: bool,
        slow_version: std::sync::atomic::AtomicBool,
        started: Notify,
        resume: Notify,
        login_calls: Arc<AtomicUsize>,
        version_calls: Arc<AtomicUsize>,
    }

    impl Probe for FakeProbe {
        fn base_dirs(&self) -> BaseDirs {
            self.base.lock().unwrap().clone()
        }

        async fn login_env(&self) -> Option<LoginEnv> {
            self.login_calls.fetch_add(1, Ordering::SeqCst);
            if self.paused {
                self.started.notify_one();
                self.resume.notified().await;
            }
            self.login.lock().unwrap().clone()
        }

        async fn version(&self, program: ProgramSpec, _: Resolved) -> Option<String> {
            self.version_calls.fetch_add(1, Ordering::SeqCst);
            if self.slow_version.load(Ordering::SeqCst) {
                self.started.notify_one();
                self.resume.notified().await;
                return None;
            }
            Some(format!("{} 1.0", program.name))
        }

        async fn node_version(&self, _: PathBuf) -> Option<String> {
            Some("24.24.0".to_string())
        }
    }

    struct Fixture {
        root: tempfile::TempDir,
        login_dir: PathBuf,
        fixed_dir: PathBuf,
        cache: PathBuf,
        login_calls: Arc<AtomicUsize>,
        version_calls: Arc<AtomicUsize>,
    }

    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let login_dir = root.path().join("login");
            let fixed_dir = root.path().join("fixed");
            std::fs::create_dir_all(&login_dir).unwrap();
            std::fs::create_dir_all(&fixed_dir).unwrap();
            Self {
                cache: root.path().join("state").join("programs.json"),
                root,
                login_dir,
                fixed_dir,
                login_calls: Arc::new(AtomicUsize::new(0)),
                version_calls: Arc::new(AtomicUsize::new(0)),
            }
        }

        fn detector(&self) -> Detector<FakeProbe> {
            self.make_detector(false).without_background_env()
        }

        fn make_detector(&self, paused: bool) -> Detector<FakeProbe> {
            let d = Detector::new(FakeProbe {
                base: Mutex::new(BaseDirs {
                    path: vec![],
                    fixed: vec![self.fixed_dir.clone()],
                    roots: locate::Roots {
                        home: Some(self.root.path().join("home")),
                        applications: vec![self.root.path().join("Applications")],
                        local_app_data: None,
                    },
                }),
                login: Mutex::new(Some(LoginEnv {
                    path_only: false,
                    dirs: vec![self.login_dir.clone()],
                    extra_env: vec![("HTTPS_PROXY".into(), "http://user:secret@p:1".into())],
                    others: locate::PrivateEnv(BTreeMap::from([(
                        "ACME_TEST_KEY".to_string(),
                        "sk-secret".to_string(),
                    )])),
                })),
                paused,
                slow_version: Default::default(),
                started: Notify::new(),
                resume: Notify::new(),
                login_calls: Arc::clone(&self.login_calls),
                version_calls: Arc::clone(&self.version_calls),
            });
            d.set_cache_file(self.cache.clone());
            d
        }

        fn logins(&self) -> usize {
            self.login_calls.load(Ordering::SeqCst)
        }

        fn versions(&self) -> usize {
            self.version_calls.load(Ordering::SeqCst)
        }
    }

    fn make_exec(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, b"#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[tokio::test]
    async fn empty_warm_up_still_loads_login_variables() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let fx = Fixture::new();
            let d = fx.detector();
            d.warm_up(|id| id == "app").await;
            assert_eq!((fx.logins(), fx.versions()), (1, 0));
            make_exec(&fx.login_dir.join("tool"));
            assert!(d.resolve("app", &tool(), None).await.is_ok());
            assert_eq!(fx.logins(), 1);
        })
        .await
        .unwrap();
    }

    fn tool() -> ProgramSpec {
        described(
            r#"{"name":"tool","appBundles":{"macos":["Tool.app"]},"releases":["~/.tool/releases"]}"#,
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cache_hit_runs_no_shell_and_no_version() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            let d = fx.detector();
            d.detect("app", vec![tool()], true).await;
            assert_eq!((fx.logins(), fx.versions()), (1, 1));
            assert!(fx.cache.is_file());

            for _ in 0..3 {
                let s = d.detect("app", vec![tool()], false).await;
                assert!(s[0].found);
                assert_eq!(s[0].version.as_deref(), Some("tool 1.0"));
            }
            assert_eq!((fx.logins(), fx.versions()), (1, 1));

            let r = d.resolve("app", &tool(), None).await.unwrap();
            assert_eq!(r.exe, fx.login_dir.join("tool"));
            assert!(
                r.extra_env
                    .contains(&("HTTPS_PROXY".into(), "http://user:secret@p:1".into()))
            );
            assert!(
                std::env::split_paths(&r.child_path).any(|p| p == fx.login_dir),
                "child PATH lacks the login dir"
            );
            assert_eq!(fx.logins(), 1);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn disk_cache_serves_a_new_process() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            fx.detector().detect("app", vec![tool()], true).await;
            assert_eq!(fx.logins(), 1);

            let d = fx.detector();
            let s = d.detect("app", vec![tool()], false).await;
            assert!(s[0].found);
            assert_eq!(s[0].version.as_deref(), Some("tool 1.0"));
            assert_eq!(s[0].login_env, None);
            let other = fx.fixed_dir.join("other");
            make_exec(&other);
            let child = d.resolve("app", &tool(), other.to_str()).await.unwrap();
            assert!(std::env::split_paths(&child.child_path).any(|p| p == fx.login_dir));
            assert_eq!((fx.logins(), fx.versions()), (1, 1));
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stale_entry_falls_back_to_fixed_dirs_then_login_shell() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            fx.detector().detect("app", vec![tool()], true).await;

            std::fs::remove_file(fx.login_dir.join("tool")).unwrap();
            make_exec(&fx.fixed_dir.join("tool"));
            let d = fx.detector();
            let s = d.detect("app", vec![tool()], false).await;
            assert!(s[0].found);
            assert_eq!(s[0].path, Some(locate::display(&fx.fixed_dir.join("tool"))));
            assert_eq!(s[0].version, None, "a different file has no known version");
            assert_eq!(fx.logins(), 1);

            std::fs::remove_file(fx.fixed_dir.join("tool")).unwrap();
            let d = fx.detector();
            assert_eq!(
                d.resolve("app", &tool(), None).await.err().unwrap().0,
                StartCode::ProgramNotFound
            );
            assert!(!d.detect("app", vec![tool()], false).await[0].found);
            assert_eq!(fx.logins(), 2, "a miss reads the shell again, once");

            make_exec(&fx.login_dir.join("tool"));
            let d = fx.detector();
            let child = d.resolve("app", &tool(), None).await.unwrap();
            assert_eq!(child.exe, fx.login_dir.join("tool"));
            assert!(d.detect("app", vec![tool()], false).await[0].found);
            assert_eq!(fx.logins(), 2);
            let s = d.detect("app", vec![tool()], true).await;
            assert!(s[0].found);
            assert_eq!(s[0].version.as_deref(), Some("tool 1.0"));
            assert_eq!(fx.logins(), 3);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn no_cache_falls_back_to_login_shell_once() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            let d = fx.detector();
            assert!(d.detect("app", vec![tool()], false).await[0].found);
            assert_eq!(fx.logins(), 1);
            assert!(d.detect("app", vec![tool()], false).await[0].found);
            assert!(d.resolve("app", &tool(), None).await.is_ok());
            assert_eq!((fx.logins(), fx.versions()), (1, 0));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn first_run_finds_a_login_tool_and_inherits_the_full_path() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let fx = Fixture::new();
            let d = fx.detector();
            let helpers = fx.root.path();
            {
                let mut login = d.probe.login.lock().unwrap();
                login.as_mut().unwrap().dirs.push(helpers.to_owned());
            }
            make_exec(&fx.login_dir.join("tool"));

            let child = d.resolve("app", &tool(), None).await.unwrap();
            assert_eq!(child.exe, fx.login_dir.join("tool"));
            assert!(std::env::split_paths(&child.child_path).any(|p| p == helpers));
            assert!(d.detect("app", vec![tool()], false).await[0].found);
            assert_eq!((fx.logins(), fx.versions()), (1, 0));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_first_run_found_elsewhere_still_gets_the_login_environment() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let fx = Fixture::new();
            let exe = fx.fixed_dir.join("tool");
            make_exec(&exe);
            for program_path in [None, exe.to_str()] {
                let _ = std::fs::remove_file(&fx.cache);
                let d = fx.detector();
                let child = d.resolve("app", &tool(), program_path).await.unwrap();
                assert_eq!(child.exe, exe);
                assert!(std::env::split_paths(&child.child_path).any(|p| p == fx.login_dir));
                assert!(child.extra_env.iter().any(|(k, _)| k == "HTTPS_PROXY"));
            }
            assert_eq!(fx.logins(), 2);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rewritten_executable_invalidates_version() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            let exe = fx.login_dir.join("tool");
            make_exec(&exe);
            let d = fx.detector();
            d.detect("app", vec![tool()], true).await;
            let f = std::fs::File::options().write(true).open(&exe).unwrap();
            f.set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
                .unwrap();
            let s = d.detect("app", vec![tool()], false).await;
            assert!(s[0].found);
            assert_eq!(s[0].version, None);
            assert_eq!(fx.logins(), 1);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn detect_during_warm_up_waits_instead_of_rescanning() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            let d = Arc::new(fx.make_detector(true));
            let warm = {
                let d = Arc::clone(&d);
                tokio::spawn(async move { d.detect("app", vec![tool()], true).await })
            };
            d.probe.started.notified().await;
            let program = tool();
            let detect = d.detect("app", vec![tool()], false);
            let resolve = d.resolve("app", &program, None);
            tokio::pin!(detect, resolve);
            tokio::select! {
                biased;
                _ = &mut detect => panic!("detect overtook scan"),
                _ = &mut resolve => panic!("resolve overtook scan"),
                _ = std::future::ready(()) => d.probe.resume.notify_one(),
            }
            let (a, b) = tokio::join!(detect, resolve);
            tokio::time::timeout(Duration::from_secs(5), warm)
                .await
                .unwrap()
                .unwrap();
            assert!(a[0].found);
            assert_eq!(a[0].version.as_deref(), Some("tool 1.0"));
            assert!(b.is_ok());
            assert_eq!((fx.logins(), fx.versions()), (1, 1));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_run_does_not_wait_for_a_slow_version() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            let d = Arc::new(fx.detector());
            d.detect("app", vec![tool()], true).await;
            d.probe.slow_version.store(true, Ordering::SeqCst);
            let refresh = {
                let d = Arc::clone(&d);
                tokio::spawn(async move { d.detect("app", vec![tool()], true).await })
            };
            d.probe.started.notified().await;
            assert!(d.resolve("app", &tool(), None).await.is_ok());
            assert!(!refresh.is_finished());
            d.probe.resume.notify_one();
            let status = refresh.await.unwrap();
            assert_eq!(status[0].version.as_deref(), Some("tool 1.0"));
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cache_file_never_holds_proxy_variables() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            fx.detector().detect("app", vec![tool()], true).await;
            let text = std::fs::read_to_string(&fx.cache).unwrap();
            assert!(!text.contains("PROXY"));
            assert!(!text.contains("secret"));
            assert!(text.contains(&locate::display(&fx.login_dir)));
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn disk_hit_refills_proxies_in_background_without_blocking() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            fx.detector().detect("app", vec![tool()], true).await;
            assert_eq!(fx.logins(), 1);

            let d = fx.make_detector(true);
            let new_dir = fx.root.path().join("new");
            std::fs::create_dir_all(&new_dir).unwrap();
            {
                let mut login = d.probe.login.lock().unwrap();
                let env = login.as_mut().unwrap();
                env.dirs = vec![new_dir.clone()];
                env.extra_env.push(("NVM_DIR".into(), "acme-nvm".into()));
            }
            assert!(d.detect("app", vec![tool()], false).await[0].found);
            let early = d.resolve("app", &tool(), None).await.unwrap();
            d.probe.started.notified().await;
            d.probe.resume.notify_one();
            let has_proxy = |r: &Resolved| r.extra_env.iter().any(|(k, _)| k == "HTTPS_PROXY");
            assert!(!has_proxy(&early));

            loop {
                let r = d.resolve("app", &tool(), None).await.unwrap();
                if has_proxy(&r) {
                    break;
                }
                tokio::task::yield_now().await;
            }
            let _ = d.detect("app", vec![tool()], false).await;
            assert_eq!(fx.logins(), 2);
            let data = std::fs::read(&fx.cache).unwrap();
            let file: CacheFile = serde_json::from_slice(&data).unwrap();
            assert_eq!(file.login_dirs, Some(vec![new_dir]));
            assert_eq!(file.nvm_dir.as_deref(), Some("acme-nvm"));
            assert!(!String::from_utf8_lossy(&data).contains("secret"));
            assert!(!String::from_utf8_lossy(&data).contains("PROXY"));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn path_only_login_finds_programs_but_leaves_variables_unknown() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            let d = fx.detector();
            *d.probe.login.lock().unwrap() = Some(LoginEnv {
                path_only: true,
                dirs: vec![fx.login_dir.clone()],
                ..Default::default()
            });
            let spec = described(r#"{"name":"tool","loginEnv":["HOME"]}"#);
            let status = d.detect("app", vec![spec], true).await;
            assert!(status[0].found);
            assert_eq!(status[0].login_env, None);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn failed_read_keeps_paths_and_reports_unknown_until_refresh() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let fx = Fixture::new();
            fx.detector().warm_up(|id| id == "app").await;
            make_exec(&fx.login_dir.join("tool"));
            let d = fx.detector();
            let good = d.probe.login.lock().unwrap().take();
            let spec = described(r#"{"name":"tool","loginEnv":["ACME_TEST_KEY"]}"#);
            let status = d.detect("app", vec![spec.clone()], true).await;
            assert!(status[0].found);
            assert_eq!(status[0].login_env, None);
            for _ in 0..2 {
                let child = d.resolve("app", &spec, None).await.unwrap();
                assert!(child.extra_env.is_empty());
                assert_eq!(
                    d.detect("app", vec![spec.clone()], false).await[0].login_env,
                    None
                );
            }
            assert_eq!(fx.logins(), 2);
            let data = std::fs::read(&fx.cache).unwrap();
            let file: CacheFile = serde_json::from_slice(&data).unwrap();
            assert_eq!(file.login_dirs, Some(vec![fx.login_dir.clone()]));
            *d.probe.login.lock().unwrap() = good;
            let status = d.detect("app", vec![spec], true).await;
            assert_eq!(status[0].login_env, Some(vec!["ACME_TEST_KEY".to_string()]));
            assert_eq!(fx.logins(), 3);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn path_outranks_app_outranks_managed() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            let managed = fx
                .root
                .path()
                .join("home/.tool/releases")
                .join(format!("0.9.0-{}-test", std::env::consts::ARCH))
                .join("bin");
            std::fs::create_dir_all(&managed).unwrap();
            make_exec(&managed.join("tool"));
            let d = fx.detector();
            let s = d.detect("app", vec![tool()], false).await;
            assert_eq!(s[0].source, Some(Source::Managed));
            assert_eq!(s[0].path, Some(locate::display(&managed.join("tool"))));

            let app = fx
                .root
                .path()
                .join("Applications/Tool.app/Contents/Resources");
            std::fs::create_dir_all(&app).unwrap();
            make_exec(&app.join("tool"));
            let s = d.detect("app", vec![tool()], true).await;
            assert_eq!(s[0].source, Some(Source::App));

            make_exec(&fx.fixed_dir.join("tool"));
            let s = d.detect("app", vec![tool()], false).await;
            assert_eq!(s[0].source, Some(Source::Path));
            assert_eq!(s[0].path, Some(locate::display(&fx.fixed_dir.join("tool"))));

            let text = std::fs::read_to_string(&fx.cache).unwrap();
            assert!(text.contains("\"source\": \"path\""));
        })
        .await
        .unwrap();
    }

    fn described(json: &str) -> ProgramSpec {
        serde_json::from_str(json).unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn refresh_probes_only_requested_specs_and_warm_up_forgets_removed_owners() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            make_exec(&fx.login_dir.join("other"));
            let d = fx.detector();
            let other = described(r#"{"name":"other"}"#);
            d.detect("kept", vec![tool(), other.clone()], false).await;
            let mut changed = tool();
            changed.version_args = vec!["--info".into()];
            d.resolve("removed", &changed, None).await.unwrap();
            d.detect("removed", vec![other], true).await;
            assert_eq!(fx.versions(), 1);

            fx.detector().warm_up(|id| id == "kept").await;
            assert_eq!(fx.versions(), 2);
            let file: CacheFile =
                serde_json::from_slice(&std::fs::read(&fx.cache).unwrap()).unwrap();
            assert!(!file.specs.contains_key("tool"));
            assert!(!file.programs.contains_key("tool"));
            assert_eq!(
                file.specs["other"].owners,
                BTreeSet::from(["kept".to_owned()])
            );
            assert_eq!(file.programs["other"].version.as_deref(), Some("other 1.0"));
            fx.detector().warm_up(|_| false).await;
            assert_eq!(fx.versions(), 2);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_described_program_is_scanned_at_the_next_startup() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            let own = fx.root.path().join("home/.acme/bin");
            std::fs::create_dir_all(&own).unwrap();
            make_exec(&own.join("acme"));
            let acme = described(r#"{"name":"acme","dirs":["~/.acme/bin"]}"#);

            let d = fx.detector();
            let s = d.detect("app", vec![acme.clone()], false).await;
            assert!(s[0].found);
            assert_eq!(s[0].path, Some(locate::display(&own.join("acme"))));
            assert_eq!(s[0].version, None);
            assert!(d.resolve("app", &acme, None).await.is_ok());
            assert!(d.detect("app", vec![], false).await.is_empty());

            let d = fx.detector();
            d.warm_up(|id| id == "app").await;
            let versions = fx.versions();
            let s = d.detect("app", vec![acme], false).await;
            assert_eq!(s[0].version.as_deref(), Some("acme 1.0"));
            assert_eq!(fx.versions(), versions);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_node_program_says_which_node_runs_it() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("node"));
            make_exec(&fx.login_dir.join("acme"));
            std::fs::write(fx.login_dir.join("acme"), "#!/usr/bin/env node\n").unwrap();
            make_exec(&fx.login_dir.join("tool"));
            let acme = described(r#"{"name":"acme"}"#);
            let d = fx.detector();
            let s = d.detect("app", vec![acme.clone(), tool()], true).await;
            assert_eq!(s[0].node_version.as_deref(), Some("24.24.0"));
            assert_eq!(s[1].node_version, None, "tool is not run by node");
            let s = d.detect("app", vec![acme], false).await;
            assert_eq!(s[0].node_version.as_deref(), Some("24.24.0"));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_run_does_not_wait_for_a_refresh_reading_the_shell() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            fx.detector().detect("app", vec![tool()], true).await;
            let d = Arc::new(fx.make_detector(true).without_background_env());
            let refresh = {
                let d = Arc::clone(&d);
                tokio::spawn(async move { d.detect("app", vec![tool()], true).await })
            };
            d.probe.started.notified().await;
            assert!(d.resolve("app", &tool(), None).await.is_ok());
            assert!(!refresh.is_finished());
            d.probe.resume.notify_one();
            assert!(refresh.await.unwrap()[0].found);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_run_describing_a_program_differently_during_a_refresh_keeps_its_own_answer() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            let app = fx.root.path().join("Applications/Tool.app/Contents/MacOS");
            std::fs::create_dir_all(&app).unwrap();
            make_exec(&app.join("tool"));
            let d = Arc::new(fx.detector());
            let with_app = described(r#"{"name":"tool","appBundles":{"macos":["Tool.app"]}}"#);
            let without = described(r#"{"name":"tool"}"#);
            d.probe.slow_version.store(true, Ordering::SeqCst);
            let refresh = {
                let d = Arc::clone(&d);
                tokio::spawn(async move { d.detect("one", vec![with_app], true).await })
            };
            d.probe.started.notified().await;
            assert!(d.resolve("two", &without, None).await.is_err());
            d.probe.resume.notify_one();
            assert!(refresh.await.unwrap()[0].found);
            assert!(d.resolve("two", &without, None).await.is_err());
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_changed_description_is_looked_up_again() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            let app = fx.root.path().join("Applications/Tool.app/Contents/MacOS");
            std::fs::create_dir_all(&app).unwrap();
            make_exec(&app.join("tool"));
            let d = fx.detector();
            let with_app = described(r#"{"name":"tool","appBundles":{"macos":["Tool.app"]}}"#);
            assert!(d.detect("app", vec![with_app], false).await[0].found);
            let without = described(r#"{"name":"tool"}"#);
            assert!(!d.detect("app", vec![without], false).await[0].found);
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_spawn_waits_for_the_variables_its_program_names() {
        tokio::time::timeout(Duration::from_secs(10), async {
            let fx = Fixture::new();
            make_exec(&fx.login_dir.join("tool"));
            make_exec(&fx.login_dir.join("acme"));
            let acme = described(r#"{"name":"acme","loginEnv":["ACME_TEST_KEY"]}"#);
            let has_key = |r: &Resolved| r.extra_env.iter().any(|(k, _)| k == "ACME_TEST_KEY");

            let d = fx.make_detector(false);
            assert!(has_key(&d.resolve("app", &acme, None).await.unwrap()));
            assert!(has_key(&d.resolve("app", &acme, None).await.unwrap()));
            assert!(!has_key(&d.resolve("app", &tool(), None).await.unwrap()));
            let status = d.detect("app", vec![acme.clone()], false).await;
            assert_eq!(
                status[0].login_env.as_deref(),
                Some(["ACME_TEST_KEY".to_string()].as_slice())
            );
            assert!(
                !serde_json::to_string(&status)
                    .unwrap()
                    .contains("sk-secret")
            );
            assert_eq!(fx.logins(), 1);

            let d = fx.make_detector(true);
            assert!(!has_key(&d.resolve("app", &tool(), None).await.unwrap()));
            d.probe.started.notified().await;
            let needs_key = d.resolve("app", &acme, None);
            tokio::pin!(needs_key);
            tokio::select! {
                biased;
                _ = &mut needs_key => panic!("missing key did not wait for refill"),
                _ = std::future::ready(()) => d.probe.resume.notify_one(),
            }
            assert!(has_key(&needs_key.await.unwrap()));
            assert_eq!(fx.logins(), 2);

            let text = std::fs::read_to_string(&fx.cache).unwrap();
            assert!(!text.contains("sk-secret"));
            assert!(text.contains("ACME_TEST_KEY"));
        })
        .await
        .unwrap();
    }
}
