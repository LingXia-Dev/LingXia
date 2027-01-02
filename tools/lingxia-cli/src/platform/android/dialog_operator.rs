//! The Android dialog operator's artifact: built from this checkout's SDK
//! (its own Gradle run at the SDK root) or, for a release CLI, downloaded
//! from the CLI's release; cached by its SHA-256; pushed to the phone under
//! that digest.

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MODULE: &str = "dialog-operator";
const TASK: &str = ":lingxia-dialog-operator:assembleRelease";
const MAIN_DESCRIPTOR: &str = "Lcom/lingxia/dialogoperator/Main;";
pub(crate) const MAIN_CLASS: &str = "com.lingxia.dialogoperator.Main";
const MAIN_SEED: &str = "com.lingxia.dialogoperator.Main: void main(java.lang.String[])";
const CACHED_APK: &str = "lingxia-dialog-operator.apk";
const DEVICE_DIR: &str = "/data/local/tmp";
const DEVICE_PREFIX: &str = "lingxia-dialog-operator-";
/// Another session's operator may run from an older file; only stale ones go.
const PRUNE_AFTER_SECS: u64 = 7 * 24 * 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OperatorArtifact {
    pub apk: PathBuf,
    /// Full lowercase hex SHA-256 of the APK.
    pub digest: String,
    /// The identity the operator reports in `ready` and its hello.
    pub build: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ArtifactState {
    Idle,
    Building,
    Ready(OperatorArtifact),
    Failed(String),
}

/// The session's view of its artifact; a cold cache builds on a thread of its own.
pub(crate) struct ArtifactSource {
    state: Mutex<ArtifactState>,
}

impl ArtifactSource {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(ArtifactState::Idle),
        })
    }

    pub(crate) fn state(&self) -> ArtifactState {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set(&self, state: ArtifactState) {
        *self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
    }

    /// A cached artifact is ready at once; otherwise the build or download starts in the background.
    pub(crate) fn prepare(self: &Arc<Self>) {
        let plan = match plan() {
            Ok(plan) => plan,
            Err(err) => return self.set(ArtifactState::Failed(format!("{err:#}"))),
        };
        if let Some(artifact) = cached(plan.index()) {
            return self.set(ArtifactState::Ready(artifact));
        }
        self.set(ArtifactState::Building);
        let source = Arc::clone(self);
        std::thread::spawn(move || {
            let built = match &plan {
                Plan::Source { sdk, key } => build_from_source(sdk, key),
                Plan::Release { version } => download_release(version),
            };
            source.set(match built {
                Ok(artifact) => ArtifactState::Ready(artifact),
                Err(err) => {
                    ArtifactState::Failed(format!("building the dialog operator failed: {err:#}"))
                }
            });
        });
    }
}

enum Plan {
    Source { sdk: PathBuf, key: String },
    Release { version: String },
}

impl Plan {
    fn index(&self) -> &str {
        match self {
            Plan::Source { key, .. } => key,
            Plan::Release { version } => version,
        }
    }
}

fn plan() -> Result<Plan> {
    let build = crate::runner_cache::CliBuild::current();
    if build.release {
        return Ok(Plan::Release {
            version: build.version,
        });
    }
    // A checkout CLI may be cross-compiled on another machine. Only an
    // explicit local SDK override may replace its build-time checkout.
    let sdk = match std::env::var_os("LINGXIA_DIALOG_OPERATOR_SDK") {
        Some(path) => {
            let path = PathBuf::from(path);
            if !path.is_absolute() {
                bail!("LINGXIA_DIALOG_OPERATOR_SDK must be an absolute Android SDK source path");
            }
            path
        }
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lingxia-sdk/android"),
    };
    let sdk = dunce::canonicalize(&sdk).with_context(|| {
        format!(
            "no Android SDK to build the dialog operator from at {} (set LINGXIA_DIALOG_OPERATOR_SDK to the local lingxia-sdk/android directory)",
            sdk.display()
        )
    })?;
    if !sdk.join(MODULE).is_dir() {
        bail!("{} has no {MODULE} module", sdk.display());
    }
    let key = build_key(&sdk)?;
    Ok(Plan::Source { sdk, key })
}

fn cache_root() -> Result<PathBuf> {
    Ok(crate::state_root::lingxia_state_dir()?
        .join("cache")
        .join("dialog-operator")
        .join("android"))
}

/// SHA-256 over everything the APK is built from: the module's tracked
/// files, the SDK's version catalogue, wrapper and properties, the compile
/// SDK, the installed build-tools and the JDK.
pub(crate) fn build_key(sdk: &Path) -> Result<String> {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    let mut files = module_files(sdk)?;
    files.sort();
    for name in files.iter().map(String::as_str).chain([
        "gradle/libs.versions.toml",
        "gradle/wrapper/gradle-wrapper.properties",
        "gradle.properties",
    ]) {
        let bytes = fs::read(sdk.join(name)).with_context(|| format!("reading {name}"))?;
        hasher.update(name.as_bytes());
        hasher.update([0]);
        hasher.update(&bytes);
        hasher.update([0]);
    }
    hasher.update(b"compileSdk=");
    hasher.update(
        std::env::var("ORG_GRADLE_PROJECT_compileSdk")
            .unwrap_or_default()
            .as_bytes(),
    );
    if let Some(root) =
        std::env::var_os("ANDROID_HOME").or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
    {
        let mut tools: Vec<String> = fs::read_dir(PathBuf::from(root).join("build-tools"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        tools.sort();
        hasher.update(format!("build-tools={}", tools.join(",")).as_bytes());
    }
    let java = Command::new("java")
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .map(|output| String::from_utf8_lossy(&output.stderr).into_owned())
        .unwrap_or_default();
    hasher.update(java.as_bytes());
    Ok(crate::commands::dev::operator::frame::hex(
        &hasher.finalize(),
    ))
}

/// The module's tracked files relative to the SDK root; a tree outside git is walked.
fn module_files(sdk: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            MODULE,
        ])
        .current_dir(sdk)
        .stdin(Stdio::null())
        .output();
    if let Ok(output) = output
        && output.status.success()
    {
        let files: Vec<String> = output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .filter(|name| sdk.join(name).is_file())
            .collect();
        if !files.is_empty() {
            return Ok(files);
        }
    }
    let mut files = Vec::new();
    walk(sdk, &sdk.join(MODULE), &mut files)?;
    Ok(files)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if matches!(name, "build" | ".gradle" | ".kotlin") {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out)?;
        } else if let Ok(relative) = path.strip_prefix(root) {
            out.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// The artifact an index names, if its APK is still the digest it was stored under.
fn cached(index: &str) -> Option<OperatorArtifact> {
    let root = cache_root().ok()?;
    let record = fs::read_to_string(root.join("index").join(index)).ok()?;
    let (digest, build) = record.trim().split_once(' ')?;
    let apk = root.join(digest).join(CACHED_APK);
    let bytes = fs::read(&apk).ok()?;
    (crate::sdk_cache::sha256_hex(&bytes) == digest).then(|| OperatorArtifact {
        apk,
        digest: digest.to_string(),
        build: build.to_string(),
    })
}

/// Write `bytes` under its digest, then the index that names it; both by rename.
fn store(bytes: &[u8], build: &str, index: &str) -> Result<OperatorArtifact> {
    let root = cache_root()?;
    let digest = crate::sdk_cache::sha256_hex(bytes);
    let dir = root.join(&digest);
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let apk = dir.join(CACHED_APK);
    let temp = dir.join(format!("{CACHED_APK}.tmp-{}", std::process::id()));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, &apk)?;
    let index_dir = root.join("index");
    fs::create_dir_all(&index_dir)?;
    let temp = index_dir.join(format!("{index}.tmp-{}", std::process::id()));
    fs::write(&temp, format!("{digest} {build}\n"))?;
    fs::rename(&temp, index_dir.join(index))?;
    Ok(OperatorArtifact {
        apk,
        digest,
        build: build.to_string(),
    })
}

fn build_from_source(sdk: &Path, key: &str) -> Result<OperatorArtifact> {
    let root = cache_root()?;
    fs::create_dir_all(&root)?;
    // Two sessions of one checkout build once.
    let lock = fs::File::create(root.join("build.lock"))?;
    lock.lock().context("locking the dialog operator build")?;
    if let Some(artifact) = cached(key) {
        return Ok(artifact);
    }
    let gradlew = sdk.join(if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    });
    let log_path = root.join(format!("build-{}.log", &key[..12]));
    let log = fs::File::create(&log_path)?;
    let status = Command::new(&gradlew)
        .arg("-p")
        .arg(sdk)
        .arg(TASK)
        .arg(format!("-Plingxia.operator.build={key}"))
        .current_dir(sdk)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()
        .with_context(|| format!("running {}", gradlew.display()))?;
    if !status.success() {
        let log = fs::read_to_string(&log_path).unwrap_or_default();
        let tail: Vec<&str> = log.lines().rev().take(15).collect();
        bail!(
            "Gradle failed ({status}); log {}:\n{}",
            log_path.display(),
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    let module = sdk.join(MODULE);
    let apk = apk_from_output_metadata(&module.join("build/outputs/apk/release"))?;
    let bytes = fs::read(&apk).with_context(|| format!("reading {}", apk.display()))?;
    let seeds = fs::read_to_string(module.join("build/outputs/seeds.txt"))
        .context("R8 wrote no seeds.txt for the dialog operator")?;
    check_entrypoint(&seeds, &bytes)?;
    store(&bytes, key, key)
}

/// The release asset of this CLI's version, checked against the release's SHASUMS.
fn download_release(version: &str) -> Result<OperatorArtifact> {
    let repo = crate::github::release_repo();
    let tag = format!("lingxia-cli-v{version}");
    let asset = release_asset_name(version);
    let bytes = crate::github::download_release_asset_from_repo(&repo, &tag, &asset)
        .with_context(|| format!("downloading {asset} from {repo} ({tag})"))?;
    let shasums_name = format!("SHASUMS256-{version}.txt");
    let shasums = crate::github::download_release_asset_from_repo(&repo, &tag, &shasums_name)
        .with_context(|| format!("downloading {shasums_name}"))?;
    let expected = crate::sdk_cache::shasum_for(&String::from_utf8_lossy(&shasums), &asset)
        .ok_or_else(|| anyhow!("{shasums_name} has no entry for {asset}"))?;
    let actual = crate::sdk_cache::sha256_hex(&bytes);
    if actual != expected {
        bail!("{asset} has SHA-256 {actual}, the release lists {expected}");
    }
    check_dex(&bytes)?;
    store(&bytes, &release_build(version), version)
}

pub(crate) fn release_asset_name(version: &str) -> String {
    format!("lingxia-dialog-operator-android-{version}.apk")
}

/// The build id the release workflow passes as `-Plingxia.operator.build`.
pub(crate) fn release_build(version: &str) -> String {
    format!("release-{version}")
}

/// AGP's `output-metadata.json` names the APK; its file name is never guessed.
pub(crate) fn apk_from_output_metadata(dir: &Path) -> Result<PathBuf> {
    let path = dir.join("output-metadata.json");
    let metadata: Value = serde_json::from_str(
        &fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("parsing {}", path.display()))?;
    let name = metadata
        .pointer("/elements/0/outputFile")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("{} names no outputFile", path.display()))?;
    if name.contains('/') || name.contains('\\') {
        bail!(
            "{} names an APK outside its directory: {name}",
            path.display()
        );
    }
    Ok(dir.join(name))
}

/// R8 kept `Main.main`, and the APK passes [`check_dex`].
pub(crate) fn check_entrypoint(seeds: &str, apk: &[u8]) -> Result<()> {
    if !seeds.lines().any(|line| line.trim() == MAIN_SEED) {
        bail!("R8's seeds.txt does not keep `{MAIN_SEED}`");
    }
    check_dex(apk)
}

/// The APK holds exactly one dex, which defines `Main` with a `main` method:
/// `app_process` loads `classes.dex` from the APK path and nothing else.
pub(crate) fn check_dex(apk: &[u8]) -> Result<()> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(apk)).context("the APK is not a zip")?;
    let dexes: Vec<String> = archive
        .file_names()
        .filter_map(|name| name.ok().map(|name| name.into_owned()))
        .filter(|name| name.starts_with("classes") && name.ends_with(".dex"))
        .collect();
    if dexes != ["classes.dex"] {
        bail!("the APK must hold exactly one classes.dex, it holds {dexes:?}");
    }
    let mut dex = Vec::new();
    archive.by_name("classes.dex")?.read_to_end(&mut dex)?;
    if !dex_defines_main(&dex, MAIN_DESCRIPTOR)? {
        bail!("classes.dex does not define {MAIN_DESCRIPTOR} with a `main` method");
    }
    Ok(())
}

fn read_u32(bytes: &[u8], at: usize) -> Result<usize> {
    bytes
        .get(at..at + 4)
        .map(|word| u32::from_le_bytes(word.try_into().expect("4 bytes")) as usize)
        .ok_or_else(|| anyhow!("the dex ends at {at}"))
}

fn read_u16(bytes: &[u8], at: usize) -> Result<usize> {
    bytes
        .get(at..at + 2)
        .map(|word| u16::from_le_bytes(word.try_into().expect("2 bytes")) as usize)
        .ok_or_else(|| anyhow!("the dex ends at {at}"))
}

/// The MUTF-8 bytes of string `index`.
fn dex_string(dex: &[u8], index: usize) -> Result<&[u8]> {
    let mut at = read_u32(dex, read_u32(dex, 0x3C)? + index * 4)?;
    // uleb128 UTF-16 length, then MUTF-8 bytes up to NUL.
    while *dex
        .get(at)
        .ok_or_else(|| anyhow!("the dex ends in a string"))?
        & 0x80
        != 0
    {
        at += 1;
    }
    at += 1;
    let end = dex
        .get(at..)
        .and_then(|rest| rest.iter().position(|byte| *byte == 0))
        .ok_or_else(|| anyhow!("an unterminated dex string"))?;
    Ok(&dex[at..at + end])
}

fn dex_type(dex: &[u8], index: usize) -> Result<&[u8]> {
    dex_string(dex, read_u32(dex, read_u32(dex, 0x44)? + index * 4)?)
}

/// Whether a `class_def` (not merely a type reference) is `descriptor`, and a
/// method id of that class is named `main`.
pub(crate) fn dex_defines_main(dex: &[u8], descriptor: &str) -> Result<bool> {
    if !dex.starts_with(b"dex\n") {
        bail!("not a dex file");
    }
    let class_count = read_u32(dex, 0x60)?;
    let class_defs = read_u32(dex, 0x64)?;
    let mut class = None;
    for index in 0..class_count {
        let type_index = read_u32(dex, class_defs + index * 32)?;
        if dex_type(dex, type_index)? == descriptor.as_bytes() {
            class = Some(type_index);
            break;
        }
    }
    let Some(class) = class else {
        return Ok(false);
    };
    let method_count = read_u32(dex, 0x58)?;
    let method_ids = read_u32(dex, 0x5C)?;
    for index in 0..method_count {
        let at = method_ids + index * 8;
        if read_u16(dex, at)? == class && dex_string(dex, read_u32(dex, at + 4)?)? == b"main" {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn device_path(digest: &str) -> String {
    format!("{DEVICE_DIR}/{DEVICE_PREFIX}{}.apk", &digest[..12])
}

/// `sha256sum` output names the full expected digest; a file differing in any byte does not.
pub(crate) fn device_digest_matches(sha256sum: &str, digest: &str) -> bool {
    sha256sum
        .split_whitespace()
        .next()
        .is_some_and(|hash| hash.eq_ignore_ascii_case(digest))
}

fn adb(serial: &str) -> Command {
    let mut command = Command::new("adb");
    command.arg("-s").arg(serial);
    command
}

const ADB_SHELL_WITHIN: Duration = Duration::from_secs(10);
const ADB_PUSH_WITHIN: Duration = Duration::from_secs(60);

fn adb_shell(serial: &str, script: &str) -> Result<std::process::Output> {
    adb_shell_within(serial, script, ADB_SHELL_WITHIN)
}

fn adb_shell_within(serial: &str, script: &str, within: Duration) -> Result<std::process::Output> {
    output_within(adb(serial).arg("shell").arg(script), within).context("running adb shell")
}

/// `cap`, or what is left until `deadline` if less; an error once it has passed.
pub(crate) fn left(deadline: std::time::Instant, cap: Duration) -> Result<Duration> {
    let left = deadline.saturating_duration_since(std::time::Instant::now());
    if left.is_zero() {
        bail!("the start ran past its deadline");
    }
    Ok(left.min(cap))
}

/// `command`'s output, or an error once `within` passes; the command is killed then.
/// adb can hang on a wedged device; nothing the session waits on may.
pub(crate) fn output_within(
    command: &mut Command,
    within: Duration,
) -> std::io::Result<std::process::Output> {
    output_within_input(command, None, within)
}

/// [`output_within`], with `input` on the command's stdin.
pub(crate) fn output_within_input(
    command: &mut Command,
    input: Option<Vec<u8>>,
    within: Duration,
) -> std::io::Result<std::process::Output> {
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = std::io::Write::write_all(&mut stdin, &input);
        });
    }
    let pipe = |mut from: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = from.read_to_end(&mut bytes);
            bytes
        })
    };
    let stdout = pipe(Box::new(child.stdout.take().expect("piped")));
    let stderr = pipe(Box::new(child.stderr.take().expect("piped")));
    let deadline = std::time::Instant::now() + within;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("took over {}s", within.as_secs()),
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(std::process::Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Whether adb reaches `serial` over USB, from `adb devices -l`; `None` if adb cannot tell.
pub(crate) fn usb_transport(serial: &str) -> Option<bool> {
    let output = output_within(
        Command::new("adb").args(["devices", "-l"]),
        ADB_SHELL_WITHIN,
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let listing = String::from_utf8_lossy(&output.stdout).into_owned();
    usb_in_listing(&listing, serial)
}

/// Online devices in `adb devices -l` output, each with whether adb reaches it over USB.
/// One reading for doctor and the backend: the field of its port, never the serial's shape.
pub(crate) fn attached_devices(listing: &str) -> Vec<(String, bool)> {
    listing
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            (fields.next() == Some("device")).then(|| (serial.to_string(), fields.any(is_usb_port)))
        })
        .collect()
}

/// `usb:1-2.3`, or `1-2.3` from an adb that talks through libusb. A device on Wi-Fi has neither.
fn is_usb_port(field: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    field.starts_with("usb:")
        || field
            .split_once('-')
            .is_some_and(|(bus, ports)| digits(bus) && ports.split('.').all(digits))
}

pub(crate) fn usb_in_listing(listing: &str, serial: &str) -> Option<bool> {
    attached_devices(listing)
        .into_iter()
        .find_map(|(device, usb)| (device == serial).then_some(usb))
}

/// The artifact at its digest path on the phone: checked by full SHA-256,
/// else pushed to a temporary name, checked there, and renamed into place.
pub(crate) fn ensure_on_device(
    serial: &str,
    artifact: &OperatorArtifact,
    deadline: std::time::Instant,
) -> Result<String> {
    let shell = |script: &str| adb_shell_within(serial, script, left(deadline, ADB_SHELL_WITHIN)?);
    let path = device_path(&artifact.digest);
    let current = shell(&format!("sha256sum {path} 2>/dev/null"))?;
    if device_digest_matches(&String::from_utf8_lossy(&current.stdout), &artifact.digest) {
        return Ok(path);
    }
    let mut suffix = [0u8; 6];
    rand::Rng::fill_bytes(&mut rand::rng(), &mut suffix);
    let temp = format!(
        "{path}.tmp-{}",
        crate::commands::dev::operator::frame::hex(&suffix)
    );
    let pushed = output_within(
        adb(serial).arg("push").arg(&artifact.apk).arg(&temp),
        left(deadline, ADB_PUSH_WITHIN)?,
    )
    .context("running adb push")?;
    if !pushed.status.success() {
        bail!(
            "adb push failed: {}",
            String::from_utf8_lossy(&pushed.stderr).trim()
        );
    }
    let check = shell(&format!("sha256sum {temp}"))?;
    if !device_digest_matches(&String::from_utf8_lossy(&check.stdout), &artifact.digest) {
        let _ = shell(&format!("rm -f {temp}"));
        bail!(
            "the pushed operator does not have digest {}",
            artifact.digest
        );
    }
    let moved = shell(&format!("mv -f {temp} {path}"))?;
    if !moved.status.success() {
        bail!(
            "moving the operator into place failed: {}",
            String::from_utf8_lossy(&moved.stdout).trim()
        );
    }
    Ok(path)
}

/// The digest prefix a device path names, if it is exactly one this CLI writes.
fn device_digest(path: &str) -> Option<&str> {
    let digest = path
        .strip_prefix(DEVICE_DIR)?
        .strip_prefix('/')?
        .strip_prefix(DEVICE_PREFIX)?
        .strip_suffix(".apk")?;
    (digest.len() == 12
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
    .then_some(digest)
}

/// The argument a running operator carries in its argv: the digest prefix of its APK.
pub(crate) fn live_marker(digest12: &str) -> String {
    format!("{MAIN_CLASS} {digest12}")
}

/// Operator files older than [`PRUNE_AFTER_SECS`] that no running operator names.
/// `listing` is `stat -c '%Y %n'` output; `processes` is `ps -A -o args`, whose
/// header must be there, else liveness is unknown and nothing is pruned.
/// Paths are rebuilt from their validated digest, never passed through.
pub(crate) fn prunable(listing: &str, now: u64, processes: &str, keep: &str) -> Vec<String> {
    if processes.lines().next().map(str::trim) != Some("ARGS") {
        return Vec::new();
    }
    listing
        .lines()
        .filter_map(|line| {
            let (mtime, path) = line.trim().split_once(' ')?;
            let mtime: u64 = mtime.parse().ok()?;
            let digest = device_digest(path)?;
            let path = format!("{DEVICE_DIR}/{DEVICE_PREFIX}{digest}.apk");
            let old = now.saturating_sub(mtime) > PRUNE_AFTER_SECS;
            let marker = live_marker(digest);
            let running = processes.lines().any(|args| {
                args.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .ends_with(&marker)
            });
            (old && !running && path != keep).then_some(path)
        })
        .collect()
}

/// Best effort; a session never removes a file another session's operator runs from.
pub(crate) fn prune_device(serial: &str, keep: &str) {
    let Ok(listing) = adb_shell(
        serial,
        &format!(
            "stat -c '%Y %n' {DEVICE_DIR}/{DEVICE_PREFIX}*.apk 2>/dev/null; echo now $(date +%s)"
        ),
    ) else {
        return;
    };
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    let Some(now) = listing
        .lines()
        .find_map(|line| line.strip_prefix("now "))
        .and_then(|now| now.trim().parse().ok())
    else {
        return;
    };
    let Ok(processes) = adb_shell(serial, "ps -A -o args") else {
        return;
    };
    if !processes.status.success() {
        return;
    }
    let stale = prunable(
        &listing,
        now,
        &String::from_utf8_lossy(&processes.stdout),
        keep,
    );
    if !stale.is_empty() {
        let _ = adb_shell(serial, &format!("rm -f {}", stale.join(" ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dex with a header, string ids, type ids, method ids and class defs: what the check reads.
    /// `methods` are `(type index, name)`; `defined` are the type indexes with a class_def.
    fn dex(types: &[&str], methods: &[(u16, &str)], defined: &[u32]) -> Vec<u8> {
        let strings: Vec<&str> = types
            .iter()
            .copied()
            .chain(methods.iter().map(|m| m.1))
            .collect();
        let string_ids = 0x70;
        let type_ids = string_ids + strings.len() * 4;
        let method_ids = type_ids + types.len() * 4;
        let class_defs = method_ids + methods.len() * 8;
        let mut bytes = vec![0u8; class_defs + defined.len() * 32];
        bytes[..8].copy_from_slice(b"dex\n035\0");
        let put = |bytes: &mut Vec<u8>, at: usize, value: usize| {
            bytes[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
        };
        put(&mut bytes, 0x38, strings.len());
        put(&mut bytes, 0x3C, string_ids);
        put(&mut bytes, 0x40, types.len());
        put(&mut bytes, 0x44, type_ids);
        put(&mut bytes, 0x58, methods.len());
        put(&mut bytes, 0x5C, method_ids);
        put(&mut bytes, 0x60, defined.len());
        put(&mut bytes, 0x64, class_defs);
        for index in 0..types.len() {
            put(&mut bytes, type_ids + index * 4, index);
        }
        for (index, (class, _)) in methods.iter().enumerate() {
            let at = method_ids + index * 8;
            bytes[at..at + 2].copy_from_slice(&class.to_le_bytes());
            put(&mut bytes, at + 4, types.len() + index);
        }
        for (index, class) in defined.iter().enumerate() {
            put(&mut bytes, class_defs + index * 32, *class as usize);
        }
        for (index, string) in strings.iter().enumerate() {
            let at = bytes.len();
            put(&mut bytes, string_ids + index * 4, at);
            bytes.push(string.len() as u8);
            bytes.extend_from_slice(string.as_bytes());
            bytes.push(0);
        }
        bytes
    }

    fn apk(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut out);
        for (name, bytes) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut writer, bytes).unwrap();
        }
        writer.finish().unwrap();
        out.into_inner()
    }

    const SEEDS: &str = "com.lingxia.dialogoperator.Main\ncom.lingxia.dialogoperator.Main: void main(java.lang.String[])\n";

    #[test]
    fn the_entrypoint_needs_the_kept_main_defined_in_the_one_dex() {
        let good = dex(&["La/a;", MAIN_DESCRIPTOR], &[(1, "main")], &[0, 1]);
        assert!(check_entrypoint(SEEDS, &apk(&[("classes.dex", &good)])).is_ok());

        let seeds_without_main = "com.lingxia.dialogoperator.Main\n";
        let error =
            check_entrypoint(seeds_without_main, &apk(&[("classes.dex", &good)])).unwrap_err();
        assert!(error.to_string().contains("seeds.txt"), "{error}");

        let two = apk(&[("classes.dex", &good), ("classes2.dex", &good)]);
        assert!(
            check_dex(&two)
                .unwrap_err()
                .to_string()
                .contains("exactly one")
        );

        // Referenced but defined elsewhere: a type id alone proves nothing.
        let referenced = dex(&["La/a;", MAIN_DESCRIPTOR], &[(1, "main")], &[0]);
        let error = check_dex(&apk(&[("classes.dex", &referenced)])).unwrap_err();
        assert!(error.to_string().contains("does not define"), "{error}");
        // Defined, but R8 renamed or dropped `main`.
        let no_main = dex(&["La/a;", MAIN_DESCRIPTOR], &[(1, "a")], &[0, 1]);
        assert!(check_dex(&apk(&[("classes.dex", &no_main)])).is_err());
        let renamed = dex(
            &["La/a;", "Lcom/lingxia/dialogoperator/a;"],
            &[(1, "main")],
            &[0, 1],
        );
        assert!(check_dex(&apk(&[("classes.dex", &renamed)])).is_err());
    }

    #[test]
    fn the_apk_is_the_one_output_metadata_names() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("output-metadata.json"),
            r#"{"elements":[{"type":"SINGLE","outputFile":"lingxia-dialog-operator-release.apk"}]}"#,
        )
        .unwrap();
        assert_eq!(
            apk_from_output_metadata(dir.path()).unwrap(),
            dir.path().join("lingxia-dialog-operator-release.apk")
        );
        fs::write(
            dir.path().join("output-metadata.json"),
            r#"{"elements":[{"outputFile":"../elsewhere.apk"}]}"#,
        )
        .unwrap();
        assert!(apk_from_output_metadata(dir.path()).is_err());
        fs::write(
            dir.path().join("output-metadata.json"),
            r#"{"elements":[]}"#,
        )
        .unwrap();
        assert!(apk_from_output_metadata(dir.path()).is_err());
    }

    #[test]
    fn a_device_file_differing_in_one_byte_is_pushed_again() {
        let digest = "a".repeat(64);
        let path = device_path(&digest);
        assert!(device_digest_matches(
            &format!("{digest}  {path}\n"),
            &digest
        ));
        let off_by_one = format!("{}b  {path}\n", "a".repeat(63));
        assert!(!device_digest_matches(&off_by_one, &digest));
        assert!(!device_digest_matches("", &digest));
        assert_eq!(
            path,
            "/data/local/tmp/lingxia-dialog-operator-aaaaaaaaaaaa.apk"
        );
    }

    #[test]
    fn pruning_spares_a_file_a_running_operator_names_and_recent_files() {
        let now = 10_000_000;
        let old = now - PRUNE_AFTER_SECS - 1;
        let listing = format!(
            "{old} /data/local/tmp/lingxia-dialog-operator-111111111111.apk\n\
             {old} /data/local/tmp/lingxia-dialog-operator-222222222222.apk\n\
             {now} /data/local/tmp/lingxia-dialog-operator-333333333333.apk\n\
             {old} /data/local/tmp/lingxia-dialog-operator-444444444444.apk\n\
             {old} /data/local/tmp/probe.dex\n"
        );
        // The real `ps -A -o args` shape: CLASSPATH is the environment, not argv.
        let processes = "ARGS\n\
             sh -c CLASSPATH=/data/local/tmp/lingxia-dialog-operator-111111111111.apk app_process /system/bin com.lingxia.dialogoperator.Main 222222222222\n\
             app_process /system/bin com.lingxia.dialogoperator.Main 222222222222\n";
        let keep = "/data/local/tmp/lingxia-dialog-operator-444444444444.apk";
        assert_eq!(
            prunable(&listing, now, processes, keep),
            ["/data/local/tmp/lingxia-dialog-operator-111111111111.apk"]
        );
        // No header: liveness is unknown, so nothing goes.
        assert!(prunable(&listing, now, "", keep).is_empty());
    }

    #[test]
    fn pruning_takes_only_paths_this_cli_writes() {
        let now = 10_000_000;
        let old = now - PRUNE_AFTER_SECS - 1;
        let listing = format!(
            "{old} /data/local/tmp/lingxia-dialog-operator-;rm -rf x.apk\n\
             {old} /data/local/tmp/lingxia-dialog-operator-ABCDEF123456.apk\n\
             {old} /data/local/tmp/sub/lingxia-dialog-operator-555555555555.apk\n\
             {old} /data/local/tmp/lingxia-dialog-operator-5555555555555.apk\n\
             {old} /data/local/tmp/lingxia-dialog-operator-666666666666.apk\n"
        );
        assert_eq!(
            prunable(&listing, now, "ARGS\n", ""),
            ["/data/local/tmp/lingxia-dialog-operator-666666666666.apk"]
        );
    }

    #[test]
    fn only_a_usb_transport_counts() {
        let listing = "List of devices attached\n\
            914X1UMW2              device usb:1-1 product:blueline model:Pixel_3 transport_id:7\n\
            192.168.1.9:5555       device product:x model:y transport_id:8\n\
            adb-ABC._adb-tls-connect._tcp device product:x transport_id:9\n";
        assert_eq!(usb_in_listing(listing, "914X1UMW2"), Some(true));
        assert_eq!(usb_in_listing(listing, "192.168.1.9:5555"), Some(false));
        assert_eq!(
            usb_in_listing(listing, "adb-ABC._adb-tls-connect._tcp"),
            Some(false)
        );
        assert_eq!(usb_in_listing(listing, "gone"), None);
        let offline = "List of devices attached\nX1 offline usb:1-2 transport_id:3\n";
        assert!(attached_devices(offline).is_empty());
    }

    #[test]
    fn a_port_without_its_usb_prefix_is_a_cable_too() {
        let listing = "List of devices attached\n\
            CABLE  device 0-1 product:pad model:pad device:pad transport_id:2\n\
            HUB    device 1-4.2 product:pad model:pad device:pad transport_id:3\n\
            10.0.0.5:5555 device product:pad model:0-1x device:pad transport_id:4\n";
        assert_eq!(usb_in_listing(listing, "CABLE"), Some(true));
        assert_eq!(usb_in_listing(listing, "HUB"), Some(true));
        assert_eq!(usb_in_listing(listing, "10.0.0.5:5555"), Some(false));
    }
}
