//! A GUI host can inherit a much shorter PATH than a terminal.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::process;
use super::routes::{Failure, StartCode};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProgramSpec {
    pub name: String,
    #[serde(default = "default_version_args")]
    pub version_args: Vec<String>,
    #[serde(default)]
    pub dirs: Vec<String>,
    #[serde(default)]
    pub app_bundles: AppBundles,
    #[serde(default)]
    pub releases: Vec<String>,
    #[serde(default)]
    pub login_env: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AppBundles {
    #[serde(default)]
    pub macos: Vec<String>,
    #[serde(default)]
    pub windows: Vec<String>,
}

fn default_version_args() -> Vec<String> {
    vec!["--version".to_string()]
}

const MAX_SPEC_ENTRIES: usize = 32;

impl ProgramSpec {
    pub(crate) fn check(&self) -> Result<(), String> {
        if !is_file_name(&self.name) {
            return Err(format!("{:?} is not an executable's name", self.name));
        }
        if self
            .version_args
            .iter()
            .chain(&self.dirs)
            .chain(&self.releases)
            .any(|s| s.contains('\0'))
            || self
                .app_bundles
                .macos
                .iter()
                .chain(&self.app_bundles.windows)
                .any(|s| !is_file_name(s))
        {
            return Err("invalid program argument or bundle".into());
        }
        let lists = [
            ("versionArgs", self.version_args.len()),
            ("dirs", self.dirs.len()),
            ("appBundles.macos", self.app_bundles.macos.len()),
            ("appBundles.windows", self.app_bundles.windows.len()),
            ("releases", self.releases.len()),
            ("loginEnv", self.login_env.len()),
        ];
        if let Some(name) = self.login_env.iter().find(|name| !is_env_name(name)) {
            return Err(format!("loginEnv: {name:?} cannot be passed on"));
        }
        match lists.iter().find(|(_, len)| *len > MAX_SPEC_ENTRIES) {
            Some((list, _)) => Err(format!("{list} holds more than {MAX_SPEC_ENTRIES} entries")),
            None => Ok(()),
        }
    }
}

pub(crate) fn is_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '\0'])
}

fn is_env_name(name: &str) -> bool {
    !name.is_empty() && !name.eq_ignore_ascii_case("PATH") && !name.contains(['=', '\0'])
}

fn expand(path: &str, home: Option<&Path>) -> Option<PathBuf> {
    match path.strip_prefix("~/") {
        Some(rest) => home.map(|home| home.join(rest)),
        None => Some(PathBuf::from(path)).filter(|p| p.is_absolute()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Source {
    Path,
    App,
    Managed,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Roots {
    pub home: Option<PathBuf>,
    pub applications: Vec<PathBuf>,
    pub local_app_data: Option<PathBuf>,
}

pub(crate) fn system_roots() -> Roots {
    let home = home_dir();
    let mut applications = Vec::new();
    if cfg!(target_os = "macos") {
        applications.push(PathBuf::from("/Applications"));
        if let Some(home) = &home {
            applications.push(home.join("Applications"));
        }
    }
    Roots {
        home,
        applications,
        local_app_data: std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from),
    }
}

#[cfg(windows)]
fn exe_file_name(base: &str) -> String {
    format!("{base}.exe")
}
#[cfg(not(windows))]
fn exe_file_name(base: &str) -> String {
    base.to_string()
}

fn find_embedded(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(exe_file_name(name));
    if is_executable(&exact) {
        return Some(exact);
    }
    let prefix = format!("{name}-");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let Some(file) = p.file_name().and_then(|f| f.to_str()) else {
                return false;
            };
            let stem = file.strip_suffix(".exe").unwrap_or(file);
            stem.starts_with(&prefix)
                && !stem.ends_with("-host")
                && !stem.contains("helper")
                && (cfg!(not(windows)) || file.ends_with(".exe"))
        })
        .filter(|p| is_executable(p))
        .min()
}

pub(crate) fn app_candidates(spec: &ProgramSpec, roots: &Roots) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for bundle in &spec.app_bundles.macos {
        for apps in &roots.applications {
            let contents = apps.join(bundle).join("Contents");
            for sub in ["Resources", "MacOS"] {
                if let Some(hit) = find_embedded(&contents.join(sub), &spec.name) {
                    out.push(hit);
                }
            }
        }
    }
    if let Some(local) = &roots.local_app_data {
        for dir in &spec.app_bundles.windows {
            let base = local.join("Programs").join(dir);
            for sub in [
                base.clone(),
                base.join("resources"),
                base.join("resources").join("bin"),
            ] {
                if let Some(hit) = find_embedded(&sub, &spec.name) {
                    out.push(hit);
                }
            }
        }
    }
    out
}

fn release_version(dir_name: &str) -> Option<Vec<u64>> {
    let version = dir_name.trim_start_matches('v');
    let version = version.split(['-', '+']).next()?;
    let parts: Option<Vec<u64>> = version.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty())
}

pub(crate) fn managed_candidate(spec: &ProgramSpec, roots: &Roots) -> Option<PathBuf> {
    let arch = std::env::consts::ARCH;
    let mut best: Option<(Vec<u64>, PathBuf)> = None;
    for dir in &spec.releases {
        let Some(dir) = expand(dir, roots.home.as_deref()) else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(version) = release_version(&name) else {
                continue;
            };
            // `0.163.0-x86_64-apple-darwin`: skip other architectures.
            if let Some((_, target)) = name.split_once('-')
                && !target.contains(arch)
            {
                continue;
            }
            let exe = entry.path().join("bin").join(exe_file_name(&spec.name));
            if is_executable(&exe) && best.as_ref().is_none_or(|(v, _)| version > *v) {
                best = Some((version, exe));
            }
        }
    }
    best.map(|(_, exe)| exe)
}

impl ProgramSpec {
    pub(crate) fn search_in(&self, dirs: &[PathBuf], roots: &Roots) -> Vec<PathBuf> {
        let own = self
            .dirs
            .iter()
            .filter_map(|dir| expand(dir, roots.home.as_deref()))
            .filter(|dir| dir.is_dir());
        dedup(dirs.iter().cloned().chain(own).collect())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Launcher {
    Native {
        exe: PathBuf,
    },
    Node {
        node: PathBuf,
        args: Vec<String>,
        script: PathBuf,
    },
    Cmd {
        cmd: PathBuf,
    },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProgramStatus {
    pub name: String,
    pub login_env: Option<Vec<String>>,
    pub found: bool,
    pub path: Option<String>,
    pub source: Option<Source>,
    pub version: Option<String>,
    pub node_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Located {
    pub exe: PathBuf,
    pub launcher: Launcher,
    pub source: Source,
    pub path_prepend: Vec<PathBuf>,
}

pub(crate) struct Resolved {
    pub exe: PathBuf,
    pub launcher: Launcher,
    pub child_path: OsString,
    pub extra_env: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BaseDirs {
    pub path: Vec<PathBuf>,
    pub fixed: Vec<PathBuf>,
    pub roots: Roots,
}

#[derive(Clone, Default)]
pub(crate) struct LoginEnv {
    pub path_only: bool,
    pub dirs: Vec<PathBuf>,
    pub extra_env: Vec<(String, String)>,
    pub others: PrivateEnv,
}

impl LoginEnv {
    pub(crate) fn present(&self, spec: &ProgramSpec) -> Vec<String> {
        spec.login_env
            .iter()
            .filter(|name| {
                std::env::var_os(name).is_some()
                    || self.others.0.contains_key(*name)
                    || self.extra_env.iter().any(|(k, _)| k == *name)
            })
            .cloned()
            .collect()
    }

    pub(crate) fn env_for(&self, program: &ProgramSpec) -> Vec<(String, String)> {
        let asked = program.login_env.iter().filter_map(|name| {
            let value = self.others.0.get(name)?;
            Some((name.clone(), value.clone()))
        });
        self.extra_env.iter().cloned().chain(asked).collect()
    }
}

#[derive(Clone, Default)]
pub(crate) struct PrivateEnv(pub BTreeMap<String, String>);

#[cfg(unix)]
const SHARED_ENV: &[&str] = &[
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "all_proxy",
    "no_proxy",
    "NVM_DIR",
];

#[cfg(unix)]
fn is_shared_env(name: &str) -> bool {
    SHARED_ENV.contains(&name)
}

pub(crate) fn search_dirs(base: &BaseDirs, login_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = base.path.clone();
    dirs.extend_from_slice(login_dirs);
    dirs.extend(base.fixed.iter().cloned());
    dedup(dirs)
}

pub(crate) fn child_path(prepend: &[PathBuf], dirs: &[PathBuf]) -> OsString {
    let mut all = prepend.to_vec();
    all.extend(dirs.iter().cloned());
    let all: Vec<PathBuf> = dedup(all)
        .into_iter()
        .filter(|d| {
            !d.to_string_lossy()
                .contains(if cfg!(windows) { ';' } else { ':' })
        })
        .collect();
    std::env::join_paths(all).unwrap_or_default()
}

// A CLI's first start after a boot, with an antivirus scan, takes seconds.
const VERSION_TIMEOUT: Duration = Duration::from_secs(15);
#[cfg(unix)]
const LOGIN_SHELL_TIMEOUT: Duration = Duration::from_secs(3);

pub(crate) fn base_dirs() -> BaseDirs {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut path: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    #[cfg(target_os = "windows")]
    path.extend(windows_registry::user_and_machine_path());
    let existing =
        |v: Vec<PathBuf>| -> Vec<PathBuf> { dedup(v).into_iter().filter(|d| d.is_dir()).collect() };
    BaseDirs {
        path: existing(path),
        fixed: existing(fixed_dirs()),
        roots: system_roots(),
    }
}

#[cfg(windows)]
pub(crate) async fn login_env() -> Option<LoginEnv> {
    Some(LoginEnv::default())
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let var = "USERPROFILE";
    #[cfg(not(windows))]
    let var = "HOME";
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(unix)]
fn fixed_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ["/opt/homebrew/bin", "/opt/homebrew/sbin", "/usr/local/bin"]
        .into_iter()
        .map(PathBuf::from)
        .collect();
    if let Some(home) = home_dir() {
        for rel in [
            ".local/bin",
            ".npm-global/bin",
            ".npm/bin",
            ".volta/bin",
            ".bun/bin",
            ".yarn/bin",
            "Library/pnpm",
            "Library/Application Support/fnm/aliases/default/bin",
            ".local/share/fnm/aliases/default/bin",
            ".fnm/aliases/default/bin",
        ] {
            v.push(home.join(rel));
        }
        v.extend(nvm_bins(&home));
    }
    v
}

#[cfg(unix)]
fn nvm_bins(home: &Path) -> Vec<PathBuf> {
    let nvm = std::env::var_os("NVM_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".nvm"));
    let Ok(entries) = std::fs::read_dir(nvm.join("versions/node")) else {
        return Vec::new();
    };
    let mut versions: Vec<(Vec<u64>, String)> = entries
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let parsed = name
                .trim_start_matches('v')
                .split('.')
                .map(|p| p.parse::<u64>().unwrap_or(0))
                .collect();
            (parsed, name)
        })
        .collect();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    let path = nvm.join("alias/default");
    let alias = std::fs::metadata(&path)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= 256)
        .and_then(|_| std::fs::read_to_string(path).ok())
        .map(|s| s.trim().trim_start_matches('v').to_string())
        .filter(|s| !s.is_empty() && s.chars().next().is_some_and(|c| c.is_ascii_digit()));
    if let Some(alias) = alias
        && let Some(pos) = versions.iter().position(|(_, name)| {
            let n = name.trim_start_matches('v');
            n == alias || n.starts_with(&format!("{alias}."))
        })
    {
        let hit = versions.remove(pos);
        versions.insert(0, hit);
    }
    let base = nvm.join("versions/node");
    versions
        .into_iter()
        .map(|(_, name)| base.join(name).join("bin"))
        .collect()
}

#[cfg(target_os = "windows")]
fn fixed_dirs() -> Vec<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut v = Vec::new();
    if let Some(appdata) = var("APPDATA") {
        v.push(appdata.join("npm"));
        v.push(appdata.join("nvm"));
    }
    if let Some(p) = var("NVM_SYMLINK") {
        v.push(p);
    }
    if let Some(p) = var("NVM_HOME") {
        v.push(p);
    }
    for k in ["ProgramFiles", "ProgramW6432"] {
        if let Some(pf) = var(k) {
            v.push(pf.join("nodejs"));
            v.push(pf.join("Volta"));
        }
    }
    if let Some(local) = var("LOCALAPPDATA") {
        v.push(local.join("Programs").join("nodejs"));
        v.push(local.join("Volta").join("bin"));
        v.push(local.join("pnpm"));
    }
    if let Some(home) = home_dir() {
        v.push(home.join(".local").join("bin"));
        v.push(home.join(".bun").join("bin"));
    }
    v
}

pub(crate) fn dedup(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    dirs.into_iter()
        .filter(|d| !d.as_os_str().is_empty())
        .filter(|d| {
            let key = d
                .to_string_lossy()
                .trim_end_matches(['/', '\\'])
                .to_string();
            #[cfg(windows)]
            let key = key.to_lowercase();
            seen.insert(key)
        })
        .collect()
}

pub(crate) fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
fn login_script(marker: &str) -> String {
    format!(
        r#"printf '\000{marker}\000'; /usr/bin/env -0 2>/dev/null || printf '\000{marker}_PATH\000PATH=%s\000' "$PATH""#
    )
}

#[cfg(unix)]
pub(crate) async fn login_env() -> Option<LoginEnv> {
    const MARKER: &str = "__LINGXIA_PROGRAM_ENV__";
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| s.starts_with('/') && Path::new(s).is_file())
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "/bin/zsh".into()
            } else {
                "/bin/sh".into()
            }
        });
    let mut cmd = tokio::process::Command::new(&shell);
    cmd.args(["-i", "-l", "-c"])
        .arg(login_script(MARKER))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    read_login_dump(cmd, LOGIN_SHELL_TIMEOUT, MARKER).await
}

#[cfg(unix)]
async fn read_login_dump(
    cmd: tokio::process::Command,
    timeout: Duration,
    marker: &str,
) -> Option<LoginEnv> {
    let (output, success) = capture(cmd, timeout, 2 * 1024 * 1024).await?;
    if !success {
        return None;
    }
    let text = String::from_utf8_lossy(&output);
    let fallback = format!("{marker}_PATH");
    let path_only = text.contains(&format!("\0{fallback}\0"));
    let marker = if path_only { &fallback } else { marker };
    let mut env = LoginEnv {
        path_only,
        ..Default::default()
    };
    for (key, value) in parse_env_dump(&text, marker)? {
        if key == "PATH" {
            env.dirs = std::env::split_paths(&OsString::from(value))
                .filter(|d| d.is_dir())
                .collect();
        } else if std::env::var_os(&key).is_some() {
            // A child inherits the host's.
        } else if is_shared_env(&key) {
            env.extra_env.push((key, value));
        } else {
            env.others.0.insert(key, value);
        }
    }
    Some(env)
}

// A newline in a private value must never introduce a PATH or NVM_DIR record.
#[cfg(any(test, unix))]
fn parse_env_dump(text: &str, marker: &str) -> Option<Vec<(String, String)>> {
    let (_, dump) = text.split_once(&format!("\0{marker}\0"))?;
    if !dump.is_empty() && !dump.ends_with('\0') {
        return None;
    }
    Some(
        dump.split_terminator('\0')
            .filter_map(|entry| entry.split_once('='))
            .filter(|(key, _)| !key.is_empty())
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect(),
    )
}

#[cfg(target_os = "windows")]
mod windows_registry {
    use std::path::PathBuf;

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read(root: HKEY, subkey: &str, value: &str) -> Option<String> {
        let subkey = wide(subkey);
        let value = wide(value);
        let mut size: u32 = 0;
        // SAFETY: valid NUL-terminated strings; a null buffer asks for the size.
        let status = unsafe {
            RegGetValueW(
                root,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS || size == 0 {
            return None;
        }
        // Expansion may grow the value between the two calls; leave slack.
        let mut buf: Vec<u16> = vec![0; (size as usize / 2) + 1024];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: `buf` holds `size` bytes.
        let status = unsafe {
            RegGetValueW(
                root,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    pub(super) fn user_and_machine_path() -> Vec<PathBuf> {
        let mut out = Vec::new();
        for (root, subkey) in [
            (HKEY_CURRENT_USER, "Environment"),
            (
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
            ),
        ] {
            if let Some(value) = read(root, subkey, "Path") {
                out.extend(std::env::split_paths(&value));
            }
        }
        out
    }
}

#[cfg(windows)]
const EXE_SUFFIXES: &[&str] = &[".cmd", ".exe"];
#[cfg(not(windows))]
const EXE_SUFFIXES: &[&str] = &[""];

pub(crate) fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    let runnable = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let runnable = true;
    meta.is_file() && runnable
}

pub(crate) fn find_in(dirs: &[PathBuf], base: &str) -> Option<PathBuf> {
    dirs.iter().find_map(|dir| {
        EXE_SUFFIXES
            .iter()
            .map(|suffix| dir.join(format!("{base}{suffix}")))
            .find(|p| is_executable(p))
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileKind {
    Native,
    NodeScript {
        node: Option<PathBuf>,
        args: Vec<String>,
        script: PathBuf,
    },
    Cmd,
}

pub(crate) fn classify(exe: &Path) -> FileKind {
    let is_cmd = exe
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    if is_cmd {
        use std::io::Read;
        let text = std::fs::File::open(exe)
            .and_then(|f| {
                let mut b = Vec::new();
                f.take(1024 * 1024).read_to_end(&mut b)?;
                Ok(String::from_utf8_lossy(&b).into_owned())
            })
            .unwrap_or_default();
        let dir = exe.parent().unwrap_or(Path::new("."));
        return match cmd_shim_script(&text, dir) {
            Some(script) if script.is_file() => FileKind::NodeScript {
                node: None,
                args: Vec::new(),
                script,
            },
            _ => FileKind::Cmd,
        };
    }
    let mut head = [0u8; 4096];
    let n = std::fs::File::open(exe)
        .and_then(|mut f| std::io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    if !head[..n].starts_with(b"#!") {
        return FileKind::Native;
    }
    let first = head[..n].split(|&b| b == b'\n').next().unwrap_or_default();
    if first.len() == head.len() {
        return FileKind::Native;
    }
    node_shebang(exe, &first[2..]).unwrap_or(FileKind::Native)
}

fn node_shebang(exe: &Path, line: &[u8]) -> Option<FileKind> {
    let mut words = shlex::split(std::str::from_utf8(line).ok()?)?.into_iter();
    let mut interpreter = words.next()?;
    if Path::new(&interpreter).ends_with("env") {
        interpreter = words.next()?;
        if interpreter == "-S" {
            interpreter = words.next()?;
        }
    }
    let node = PathBuf::from(interpreter);
    if !node.ends_with("node") {
        return None;
    }
    Some(FileKind::NodeScript {
        node: node.is_absolute().then_some(node),
        args: words.collect(),
        script: std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf()),
    })
}

pub(crate) fn cmd_shim_script(text: &str, dir: &Path) -> Option<PathBuf> {
    for prefix in ["\"%dp0%\\", "\"%~dp0\\", "\"%dp0%/", "\"%~dp0/"] {
        let mut rest = text;
        while let Some(pos) = rest.find(prefix) {
            let after = &rest[pos + prefix.len()..];
            let Some(end) = after.find('"') else { break };
            let rel = &after[..end];
            let lower = rel.to_ascii_lowercase();
            if lower.ends_with(".js") || lower.ends_with(".cjs") || lower.ends_with(".mjs") {
                let mut path = dir.to_path_buf();
                for part in rel
                    .split(['\\', '/'])
                    .filter(|p| !p.is_empty() && *p != ".")
                {
                    if part == ".." {
                        path.pop();
                    } else {
                        path.push(part);
                    }
                }
                return Some(path);
            }
            rest = &after[end..];
        }
    }
    None
}

#[cfg(windows)]
const NODE_NAME: &str = "node.exe";
#[cfg(not(windows))]
const NODE_NAME: &str = "node";

fn find_node(exe: &Path, dirs: &[PathBuf]) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = exe.parent() {
        candidates.push(dir.to_path_buf());
    }
    // nvm-style layouts keep node next to the real script's bin dir.
    if let Ok(real) = std::fs::canonicalize(exe)
        && let Some(dir) = real.parent()
    {
        candidates.push(dir.to_path_buf());
    }
    candidates.extend(dirs.iter().cloned());
    candidates
        .into_iter()
        .map(|d| d.join(NODE_NAME))
        .find(|p| is_executable(p))
}

pub(crate) fn locate_path(exe: &Path, dirs: &[PathBuf]) -> Result<Located, Failure> {
    if !exe.is_absolute() || !is_executable(exe) {
        return Err(Failure(
            StartCode::ProgramNotFound,
            format!("{} is not an executable file", exe.display()),
        ));
    }
    let mut path_prepend = Vec::new();
    if let Some(dir) = exe.parent() {
        path_prepend.push(dir.to_path_buf());
    }
    let launcher = match classify(exe) {
        FileKind::Native => Launcher::Native {
            exe: exe.to_path_buf(),
        },
        FileKind::Cmd => Launcher::Cmd {
            cmd: exe.to_path_buf(),
        },
        FileKind::NodeScript { node, args, script } => {
            let node = node
                .filter(|p| is_executable(p))
                .or_else(|| find_node(exe, dirs))
                .ok_or_else(|| {
                    Failure(
                        StartCode::NodeNotFound,
                        format!(
                            "{} is a Node.js script but node was not found",
                            exe.display()
                        ),
                    )
                })?;
            if let Some(dir) = node.parent() {
                path_prepend.push(dir.to_path_buf());
            }
            Launcher::Node { node, args, script }
        }
    };
    Ok(Located {
        exe: exe.to_path_buf(),
        launcher,
        source: Source::Path,
        path_prepend,
    })
}

pub(crate) fn locate_in(program: &ProgramSpec, dirs: &[PathBuf]) -> Result<Located, Failure> {
    let exe = find_in(dirs, &program.name).ok_or_else(|| {
        Failure(
            StartCode::ProgramNotFound,
            format!(
                "{} was not found in {} searched directories",
                program.name,
                dirs.len()
            ),
        )
    })?;
    locate_path(&exe, dirs)
}

pub(crate) fn locate_any(
    program: &ProgramSpec,
    dirs: &[PathBuf],
    roots: &Roots,
) -> Result<Located, Failure> {
    let path_error = match locate_in(program, dirs) {
        Ok(located) => return Ok(located),
        Err(error) => error,
    };
    let spec = program;
    let others = app_candidates(spec, roots)
        .into_iter()
        .map(|p| (p, Source::App))
        .chain(managed_candidate(spec, roots).map(|p| (p, Source::Managed)));
    for (exe, source) in others {
        if let Ok(mut located) = locate_path(&exe, dirs) {
            located.source = source;
            return Ok(located);
        }
    }
    Err(path_error)
}

pub(crate) async fn probe_version(program: ProgramSpec, resolved: Resolved) -> Option<String> {
    let cmd = process::command(&resolved.launcher, &program.version_args);
    first_line(cmd, &resolved.child_path).await
}

pub(crate) async fn probe_node_version(node: PathBuf) -> Option<String> {
    let mut cmd = tokio::process::Command::new(&node);
    cmd.arg("--version");
    let line = first_line(cmd, &std::env::var_os("PATH").unwrap_or_default()).await?;
    Some(line.strip_prefix('v').unwrap_or(&line).to_string())
}

/// The same command, started by `cmd.exe`. Windows scans a program inside the call that starts it,
/// and std allows one such call at a time in a process: started directly, a program being scanned
/// would hold up every other start here. The words travel as variables, so `cmd` parses none.
/// A batch file std starts through `cmd` itself, with the quoting it needs.
#[cfg(windows)]
fn through_shell(cmd: tokio::process::Command) -> tokio::process::Command {
    let direct = cmd.as_std();
    let batch = Path::new(direct.get_program())
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    if batch {
        return cmd;
    }
    let words: Vec<_> = std::iter::once(direct.get_program())
        .chain(direct.get_args())
        .map(std::ffi::OsStr::to_os_string)
        .collect();
    let quotable = |word: &std::ffi::OsString| {
        let bytes = word.as_encoded_bytes();
        !bytes.is_empty() && !bytes.contains(&b'"') && !bytes.ends_with(b"\\")
    };
    let Some(root) = std::env::var_os("SystemRoot").filter(|_| words.iter().all(quotable)) else {
        return cmd;
    };
    let mut shell = tokio::process::Command::new(Path::new(&root).join("System32\\cmd.exe"));
    let mut line = String::from("/d /v:on /s /c \"");
    for (i, word) in words.iter().enumerate() {
        shell.env(format!("LINGXIA_WORD{i}"), word);
        // As std quotes: `cmd` itself, for one, does not take a quoted switch.
        let quote = if i == 0 || word.as_encoded_bytes().iter().any(|b| b" \t".contains(b)) {
            "\""
        } else {
            ""
        };
        line.push_str(&format!("{quote}!LINGXIA_WORD{i}!{quote} "));
    }
    line.push('"');
    shell.raw_arg(line);
    shell
}

async fn first_line(mut cmd: tokio::process::Command, path: &std::ffi::OsStr) -> Option<String> {
    #[cfg(windows)]
    {
        cmd = through_shell(cmd);
    }
    cmd.env("PATH", path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let (output, _) = capture(cmd, VERSION_TIMEOUT, 64 * 1024).await?;
    String::from_utf8_lossy(&output)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

async fn capture(
    cmd: tokio::process::Command,
    timeout: Duration,
    limit: u64,
) -> Option<(Vec<u8>, bool)> {
    tokio::time::timeout(timeout, process::Leader::capture(cmd, limit))
        .await
        .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[tokio::test]
    async fn a_version_is_read_whatever_the_path_holds() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("a b & c^ (1) %PATH% x!y");
        std::fs::create_dir(&dir).unwrap();
        let system = std::env::var("SystemRoot").unwrap();
        let exe = dir.join("tool.exe");
        std::fs::copy(format!("{system}\\System32\\where.exe"), &exe).unwrap();
        let mut cmd = tokio::process::Command::new(&exe);
        cmd.arg("cmd.exe");
        let path = std::ffi::OsString::from(format!("{system}\\System32"));
        let line = first_line(cmd, &path).await.unwrap();
        assert!(line.to_lowercase().ends_with("cmd.exe"), "{line}");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_batch_file_gets_its_arguments_unchanged() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("a!b");
        std::fs::create_dir(&dir).unwrap();
        let tool = dir.join("tool.cmd");
        std::fs::write(&tool, "@echo %~dp0^|%~1^|%~2\r\n").unwrap();
        let mut cmd = tokio::process::Command::new(&tool);
        cmd.args(["--format=short", "a!b"]);
        let line = first_line(cmd, &std::env::var_os("PATH").unwrap()).await;
        assert_eq!(
            line,
            Some(format!("{}\\|--format=short|a!b", dir.display()))
        );
    }

    fn spec(name: &str) -> ProgramSpec {
        serde_json::from_value(serde_json::json!({"name":name})).unwrap()
    }

    fn tool() -> ProgramSpec {
        serde_json::from_str(r#"{"name":"tool","appBundles":{"macos":["Tool.app","Acme.app"]},"releases":["~/.tool/releases"]}"#).unwrap()
    }

    #[cfg(unix)]
    fn make_exec(path: &Path, contents: &[u8]) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, contents).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn node_command_keeps_the_interpreter_and_its_arguments() {
        use std::ffi::OsStr;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let sibling = dir.join("node");
        let explicit = dir.join("bin/node");
        std::fs::create_dir(dir.join("bin")).unwrap();
        make_exec(&sibling, b"");
        make_exec(&explicit, b"");
        let shim = dir.join("tool");
        let check = |line: &str, expected: &Path, flags: &[&str]| {
            make_exec(&shim, line.as_bytes());
            let located = locate_path(&shim, &[]).unwrap();
            let cmd = process::command(&located.launcher, &["run".into()]);
            let script = std::fs::canonicalize(&shim).unwrap();
            let mut args: Vec<_> = flags.iter().map(OsStr::new).collect();
            args.extend([script.as_os_str(), OsStr::new("run")]);
            assert_eq!(cmd.as_std().get_program(), expected.as_os_str());
            assert_eq!(cmd.as_std().get_args().collect::<Vec<_>>(), args);
        };
        check(
            &format!("#!{} --no-warnings\n", explicit.display()),
            &explicit,
            &["--no-warnings"],
        );
        check(
            "#!/usr/bin/env -S node --require 'a b'\n",
            &sibling,
            &["--require", "a b"],
        );
        check("#!/usr/bin/env node\n", &sibling, &[]);
    }

    #[cfg(unix)]
    #[test]
    fn classify_shell_and_binary() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().to_path_buf();

        let sh = dir.join("wrapper");
        make_exec(&sh, b"#!/bin/sh\nexec nodemon \"$@\"\n");
        assert_eq!(classify(&sh), FileKind::Native);

        let bin = dir.join("other");
        make_exec(&bin, &[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0x00, 0x00, 0x01]);
        assert_eq!(classify(&bin), FileKind::Native);
    }

    #[test]
    fn classify_cmd_shim() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().to_path_buf();
        let script_dir = dir.join("node_modules/@acme/tool/bin");
        std::fs::create_dir_all(&script_dir).unwrap();
        std::fs::write(script_dir.join("tool.js"), "").unwrap();
        let shim = dir.join("tool.cmd");
        std::fs::write(
            &shim,
            "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\n\
             SETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  \
             SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  \
             SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || \
             title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@acme\\tool\\bin\\tool.js\" %*\r\n",
        )
        .unwrap();
        assert_eq!(
            classify(&shim),
            FileKind::NodeScript {
                node: None,
                args: Vec::new(),
                script: script_dir.join("tool.js")
            }
        );

        let other = dir.join("other.cmd");
        std::fs::write(&other, "@echo off\r\n\"%~dp0\\tool.exe\" %*\r\n").unwrap();
        assert_eq!(classify(&other), FileKind::Cmd);

        let broken = dir.join("broken.cmd");
        std::fs::write(&broken, "\"%dp0%\\node_modules\\x\\missing.js\" %*").unwrap();
        assert_eq!(classify(&broken), FileKind::Cmd);
    }

    #[test]
    fn cmd_shim_script_older_format() {
        let dir = Path::new("/x/npm");
        assert_eq!(
            cmd_shim_script("@\"%~dp0\\node.exe\" \"%~dp0\\..\\lib\\cli.js\" %*", dir),
            Some(PathBuf::from("/x/lib/cli.js"))
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn version_probe_inherits_host_env_but_skips_login_variables() {
        let mut program = spec("tool");
        program.version_args = vec![
            "-c".into(),
            r#"echo "$PATH:${HOME+set}:${ACME_LOGIN_ONLY-unset}""#.into(),
        ];
        let resolved = Resolved {
            exe: "/bin/sh".into(),
            launcher: Launcher::Native {
                exe: "/bin/sh".into(),
            },
            child_path: "/bin".into(),
            extra_env: vec![("ACME_LOGIN_ONLY".into(), "login".into())],
        };
        let home = if std::env::var_os("HOME").is_some() {
            "set"
        } else {
            ""
        };
        assert_eq!(
            probe_version(program, resolved).await,
            Some(format!("/bin:{home}:unset"))
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn login_without_env_zero_returns_only_the_path() {
        let script = login_script("__M__").replace("/usr/bin/env", "env");
        let path = "/bin:/two with spaces\nNAME=value";
        let mut cmd = tokio::process::Command::new("/bin/sh");
        cmd.arg("-c")
            .arg(format!(r#"env() {{ return 1; }}; {script}"#))
            .env("PATH", path)
            .stdout(std::process::Stdio::piped());
        let login = read_login_dump(cmd, LOGIN_SHELL_TIMEOUT, "__M__")
            .await
            .unwrap();
        assert!(login.path_only);
        assert_eq!(login.dirs, [PathBuf::from("/bin")]);
        assert!(login.others.0.is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_or_timed_out_shell_cannot_supply_a_partial_dump() {
        let shell = |script: &str| {
            let mut cmd = tokio::process::Command::new("/bin/sh");
            cmd.args(["-c", script])
                .stdout(std::process::Stdio::piped());
            cmd
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            let normal = Duration::from_secs(2);
            let login = read_login_dump(
                shell(r"printf '\000__M__\000PATH=/bin\000'"),
                normal,
                "__M__",
            )
            .await
            .unwrap();
            assert!(!login.path_only);
            assert_eq!(login.dirs, [PathBuf::from("/bin")]);
            let failed = shell(r"printf '\000__M__\000ACME_KEY=partial\000'; exit 1");
            assert!(read_login_dump(failed, normal, "__M__").await.is_none());
            let daemon = shell(r"printf '\000__M__\000PATH=/bin\000'; /bin/sleep 10 &");
            assert!(read_login_dump(daemon, normal, "__M__").await.is_some());
            let slow = shell(r"printf '\000__M__\000'; exec /bin/sleep 10");
            assert!(
                read_login_dump(slow, Duration::from_millis(50), "__M__")
                    .await
                    .is_none()
            );
        })
        .await
        .unwrap();
    }

    #[test]
    fn env_dump_reads_variables_after_marker() {
        assert!(parse_env_dump("no marker", "__M__").is_none());
        assert_eq!(parse_env_dump("\0__M__\0", "__M__"), Some(Vec::new()));
        let text = "motd PATH=/junk\n\0__M__\0PATH=/a:/b\0KEY=x=y\0NOTE=one\nNVM_DIR=private\0";
        assert_eq!(
            parse_env_dump(text, "__M__").unwrap(),
            vec![
                ("PATH".to_string(), "/a:/b".to_string()),
                ("KEY".to_string(), "x=y".to_string()),
                ("NOTE".to_string(), "one\nNVM_DIR=private".to_string())
            ]
        );
    }

    #[test]
    fn a_program_gets_only_the_private_variables_it_names() {
        let login = LoginEnv {
            path_only: false,
            dirs: Vec::new(),
            extra_env: vec![("HTTPS_PROXY".into(), "http://p:1".into())],
            others: PrivateEnv(BTreeMap::from([
                ("ACME_API_KEY".to_string(), "sk-secret".to_string()),
                ("OTHER_KEY".to_string(), "sk-other".to_string()),
            ])),
        };
        let acme: ProgramSpec =
            serde_json::from_str(r#"{"name":"acme","loginEnv":["ACME_API_KEY","UNSET"]}"#).unwrap();
        let names = |program: &ProgramSpec| -> Vec<String> {
            login.env_for(program).into_iter().map(|(k, _)| k).collect()
        };
        assert_eq!(names(&acme), ["HTTPS_PROXY", "ACME_API_KEY"]);
        assert_eq!(names(&tool()), ["HTTPS_PROXY"]);

        assert_eq!(login.present(&acme), ["ACME_API_KEY"]);
        let mut bad = spec("tool");
        bad.login_env.push("PATH".into());
        assert!(bad.check().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn locate_finds_node_next_to_shim() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().to_path_buf();
        make_exec(&dir.join("tool"), b"#!/usr/bin/env node\n");
        assert_eq!(
            locate_in(&tool(), std::slice::from_ref(&dir))
                .unwrap_err()
                .0,
            StartCode::NodeNotFound
        );
        make_exec(&dir.join("node"), b"\x7fELF");
        let dirs = vec![dir.clone()];
        let located = locate_in(&tool(), &dirs).unwrap();
        match located.launcher {
            Launcher::Node { node, .. } => assert_eq!(node, dir.join("node")),
            other => panic!("expected node launcher, got {other:?}"),
        }
        assert_eq!(
            locate_in(&spec("other"), &dirs).unwrap_err().0,
            StartCode::ProgramNotFound
        );
    }

    #[test]
    fn only_specs_are_accepted() {
        assert!(serde_json::from_str::<ProgramSpec>(r#""tool""#).is_err());
        let acme = spec("acme");
        assert_eq!(acme.version_args, ["--version"]);
        assert!(acme.dirs.is_empty());
        assert!(serde_json::from_str::<ProgramSpec>(r#"{"name":"acme","later":1}"#).is_ok());
        for bad in [
            r#"{}"#,
            r#"{"name":""}"#,
            r#"{"name":".."}"#,
            r#"{"name":"/bin/sh"}"#,
            r#"{"name":"a\\b"}"#,
            r#"{"name":"acme","dirs":"x"}"#,
        ] {
            assert!(
                serde_json::from_str::<ProgramSpec>(bad)
                    .ok()
                    .is_none_or(|s| s.check().is_err()),
                "{bad}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_spec_adds_its_own_directories_last() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().to_path_buf();
        std::fs::create_dir_all(home.join(".acme/bin")).unwrap();
        let roots = Roots {
            home: Some(home.clone()),
            ..Roots::default()
        };
        let program: ProgramSpec = serde_json::from_str(
            r#"{"name":"acme","dirs":["~/.acme/bin","~/.missing","relative","~"]}"#,
        )
        .unwrap();
        let path = home.join("path");
        assert_eq!(
            program.search_in(std::slice::from_ref(&path), &roots),
            vec![path, home.join(".acme/bin")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn app_bundle_lookup_is_defensive_and_skips_helpers() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        let roots = Roots {
            home: None,
            applications: vec![root.join("Applications"), root.join("missing")],
            local_app_data: None,
        };
        let tool = tool();
        let spec = &tool;
        assert!(app_candidates(spec, &roots).is_empty());

        let macos = root.join("Applications/Acme.app/Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        make_exec(&macos.join("tool-code-mode-host"), b"x");
        assert!(app_candidates(spec, &roots).is_empty());
        make_exec(&macos.join("tool-aarch64-apple-darwin"), b"x");
        assert_eq!(
            app_candidates(spec, &roots),
            vec![macos.join("tool-aarch64-apple-darwin")]
        );
        let res = root.join("Applications/Tool.app/Contents/Resources");
        std::fs::create_dir_all(&res).unwrap();
        make_exec(&res.join("tool"), b"x");
        assert_eq!(app_candidates(spec, &roots)[0], res.join("tool"));
    }

    #[cfg(unix)]
    #[test]
    fn managed_picks_highest_version_for_this_arch() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        let releases = root.join(".tool/releases");
        let arch = std::env::consts::ARCH;
        let other = if arch == "x86_64" {
            "aarch64"
        } else {
            "x86_64"
        };
        for dir in [
            format!("0.9.0-{arch}-apple-darwin"),
            format!("0.10.0-{arch}-apple-darwin"),
            format!("0.99.0-{other}-apple-darwin"),
            "0.11.0-broken".to_string(),
            "notes".to_string(),
        ] {
            let bin = releases.join(&dir).join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            if dir != "0.11.0-broken" {
                make_exec(&bin.join("tool"), b"x");
            }
        }
        let roots = Roots {
            home: Some(root.clone()),
            ..Roots::default()
        };
        let tool = tool();
        assert_eq!(
            managed_candidate(&tool, &roots),
            Some(releases.join(format!("0.10.0-{arch}-apple-darwin/bin/tool")))
        );
        assert_eq!(managed_candidate(&spec("other"), &roots), None);
    }
}
