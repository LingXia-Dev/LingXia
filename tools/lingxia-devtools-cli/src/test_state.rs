//! `lxdev test --profile / --profile-save`: run a suite on an isolated data
//! profile of the app, empty or seeded from a snapshot, and save it back.
//!
//! The host does the isolating (it points the app's data at a throwaway
//! profile and restores it when the run ends); this side validates flags and
//! files before the run exists, moves snapshots over `session.profile.*`, and
//! writes them where only the developer can read them.

use crate::client::execute_command;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use clap::{Args, ValueEnum};
use lingxia_control_protocol::{dev_session::session_test::*, methods};
use owo_colors::OwoColorize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const STATE_EXT: &str = "lxstate";
/// A snapshot this old likely holds expired sessions; say so.
const STALE_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);
/// `--profile empty`: isolated, from nothing.
pub const EMPTY_PROFILE: &str = "empty";

#[derive(Args, Debug, Clone, Default)]
pub struct StateOptions {
    /// Run the app on an isolated data profile: `empty`, a snapshot NAME kept
    /// under ~/.lingxia/test-state, or a PATH to a .lxstate file. The app's
    /// own data is not touched and is back in place when the run ends
    #[arg(long, value_name = "empty|NAME|PATH", help_heading = "App data")]
    pub profile: Option<String>,

    /// Save the isolated data back to the --profile snapshot after the run:
    /// `pass` (the default) only after a passing run, `always` after any run
    /// that finished. A snapshot that does not exist yet, or that another
    /// install of the host took (moved to `<file>.stale`), starts empty
    #[arg(
        long,
        value_enum,
        value_name = "WHEN",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "pass",
        requires = "profile",
        help_heading = "App data"
    )]
    pub profile_save: Option<SaveOn>,
}

#[derive(ValueEnum, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SaveOn {
    /// Only after a run that passed
    #[default]
    Pass,
    /// After any run that finished
    Always,
}

impl StateOptions {
    pub fn isolated(&self) -> bool {
        self.profile.is_some()
    }

    /// The snapshot the run starts from, if any.
    fn seed(&self) -> Option<&str> {
        self.profile
            .as_deref()
            .filter(|profile| *profile != EMPTY_PROFILE)
    }

    /// Flags a rerun hint must repeat so the rerun sees the same data. A
    /// snapshot saved back is a rolling one — the app may rotate what it
    /// holds (a refresh token used once) — so a rerun saves it the same way,
    /// or it would leave the next run a stale copy.
    pub fn rerun_flags(&self, quote: impl Fn(&str) -> String) -> String {
        let Some(profile) = &self.profile else {
            return String::new();
        };
        let mut flags = format!(" --profile {}", quote(profile));
        match self.profile_save {
            Some(SaveOn::Pass) => flags.push_str(" --profile-save"),
            Some(SaveOn::Always) => flags.push_str(" --profile-save=always"),
            None => {}
        }
        flags
    }
}

/// Whether a `--profile` value is a PATH rather than a NAME.
pub fn names_a_path(value: &str) -> bool {
    value.contains('/') || value.contains('\\') || value.ends_with(&format!(".{STATE_EXT}"))
}

/// Where a `--profile` value points.
fn resolve(value: &str, project_root: &Path) -> Result<PathBuf> {
    if names_a_path(value) {
        return Ok(PathBuf::from(value));
    }
    let valid = !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if !valid || value.starts_with('.') {
        bail!("invalid state name {value:?}: use letters, digits, '-', '_' or '.'");
    }
    Ok(state_home()?
        .join(project_key(project_root))
        .join(format!("{value}.{STATE_EXT}")))
}

/// `$LINGXIA_STATE_HOME/test-state` (falling back to `$LINGXIA_HOME/test-state`,
/// then `~/.lingxia/test-state`): outside every project, so a snapshot (which
/// can hold sign-in tokens) is never committed by accident.
fn state_home() -> Result<PathBuf> {
    for var in ["LINGXIA_STATE_HOME", "LINGXIA_HOME"] {
        if let Some(value) = std::env::var_os(var)
            && !value.is_empty()
        {
            return Ok(PathBuf::from(value).join("test-state"));
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| anyhow!("cannot locate the home directory for saved test state"))?;
    Ok(PathBuf::from(home).join(".lingxia").join("test-state"))
}

/// `<dir-name>-<hash>` of the project, stable across runs.
fn project_key(project_root: &Path) -> String {
    // A relative entry run from the project itself resolves its root to "".
    let project_root = if project_root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        project_root
    };
    let canonical = project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf());
    let name = canonical
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string());
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!(
        "{slug}-{}",
        &sha256_hex(canonical.to_string_lossy().as_bytes())[..12]
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A snapshot path inside the project that git does not ignore would be one
/// `git add .` away from a commit.
fn in_project_warning(path: &Path, project_root: &Path) -> Option<String> {
    let absolute = std::path::absolute(path).ok()?;
    let root = std::path::absolute(project_root).ok()?;
    if !absolute.starts_with(&root) {
        return None;
    }
    let ignored = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["check-ignore", "-q"])
        .arg(&absolute)
        .status()
        .is_ok_and(|status| status.success());
    (!ignored).then(|| {
        format!(
            "{} is inside the project and not ignored by git; a snapshot can hold sign-in \
             tokens. Add `*.{STATE_EXT}` to .gitignore, or use a NAME to keep it under \
             ~/.lingxia/test-state.",
            path.display()
        )
    })
}

fn execute_typed<A: Serialize, R: DeserializeOwned>(
    ws_url: &str,
    handler: &str,
    args: &A,
) -> Result<R> {
    let args = serde_json::to_value(args)?;
    let value = execute_command(ws_url, handler, Some(args))?
        .ok_or_else(|| anyhow!("{handler} returned no data"))?;
    serde_json::from_value(value).with_context(|| format!("invalid {handler} response"))
}

/// Isolation settled before the run starts.
pub struct PreparedState {
    ws_url: String,
    pub profile: TestProfileArgs,
    /// Run controls the report records (`meta.run`): never paths or contents.
    pub control: Vec<(String, String)>,
    save: Option<PathBuf>,
    save_on: SaveOn,
}

/// Validate the flags, the seed and the save target, confirm the host can
/// isolate, and upload the seed. Everything that can fail locally fails here,
/// before a run exists.
pub fn prepare(
    ws_url: &str,
    options: &StateOptions,
    project_root: &Path,
    machine: bool,
) -> Result<Option<PreparedState>> {
    if !options.isolated() {
        return Ok(None);
    }
    if options.profile_save.is_some() && options.seed().is_none() {
        bail!(
            "--profile-save needs a snapshot to save to: pass --profile NAME or --profile PATH \
             instead of --profile {EMPTY_PROFILE}"
        );
    }
    let save = match options.profile_save {
        Some(_) => options
            .seed()
            .map(|value| resolve(value, project_root))
            .transpose()?,
        None => None,
    };
    if let Some(save) = &save {
        let parent = save
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        create_private_dir(parent)
            .with_context(|| format!("cannot create {} for --profile-save", parent.display()))?;
        if !machine && let Some(warning) = in_project_warning(save, project_root) {
            eprintln!("{} {warning}", "warning".yellow());
        }
    }
    let seed = match options.seed() {
        None => None,
        Some(value) => {
            let path = resolve(value, project_root)?;
            if path.is_file() {
                Some(path)
            } else if save.as_ref() == Some(&path) {
                if !machine {
                    eprintln!(
                        "{} no saved profile at {} yet; starting empty and saving it after the run",
                        "test".cyan(),
                        path.display()
                    );
                }
                None
            } else {
                bail!(
                    "no saved test profile at {} (add --profile-save to create it, or use \
                     --profile {EMPTY_PROFILE})",
                    path.display()
                );
            }
        }
    };

    let capabilities = require_profile_capability(ws_url)?;
    let mut control = vec![("profile".to_string(), "isolated".to_string())];
    let mut seed_state_id = None;
    if let Some(seed) = &seed {
        let bytes =
            std::fs::read(seed).with_context(|| format!("failed to read {}", seed.display()))?;
        if bytes.len() as u64 > capabilities.max_state_bytes {
            bail!(
                "{} is {} bytes; the host accepts at most {}",
                seed.display(),
                bytes.len(),
                capabilities.max_state_bytes
            );
        }
        let digest = sha256_hex(&bytes);
        match upload(ws_url, &bytes, &digest, capabilities.chunk_bytes) {
            Ok(state_id) => {
                if !machine && let Some(age) = age(seed).filter(|age| *age > STALE_AFTER) {
                    eprintln!(
                        "{} {} is {} days old; its sign-in may have expired",
                        "warning".yellow(),
                        seed.display(),
                        age.as_secs() / 86_400
                    );
                }
                let name = seed
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().to_string())
                    .unwrap_or_default();
                control.push((
                    "profile_seed".to_string(),
                    format!("{name}@{}", &digest[..8]),
                ));
                seed_state_id = Some(state_id);
            }
            // Taken by another install of this host: unusable here, so it is
            // treated as missing, and kept aside rather than deleted.
            Err(err) if is_stale_snapshot(&err) => {
                let aside = set_aside(seed)?;
                if save.as_ref() != Some(seed) {
                    bail!(
                        "{} does not fit this host ({}); moved it to {}. Add --profile-save to \
                         create it again, or use --profile {EMPTY_PROFILE}",
                        seed.display(),
                        stale_reason(&err),
                        aside.display()
                    );
                }
                if !machine {
                    eprintln!(
                        "{} {} does not fit this host ({}); moved it to {}, starting empty and \
                         saving it after the run",
                        "test".cyan(),
                        seed.display(),
                        stale_reason(&err),
                        aside.display()
                    );
                }
            }
            Err(err) => return Err(err),
        }
    }
    Ok(Some(PreparedState {
        ws_url: ws_url.to_string(),
        profile: TestProfileArgs {
            isolate: true,
            seed_state_id,
            retain: save.is_some(),
            appid: None,
        },
        control,
        save,
        save_on: options.profile_save.unwrap_or_default(),
    }))
}

/// The host refused a snapshot as taken by another install of it.
fn is_stale_snapshot(err: &anyhow::Error) -> bool {
    err.downcast_ref::<crate::client::CommandError>()
        .is_some_and(|error| error.code == "stale")
}

fn stale_reason(err: &anyhow::Error) -> String {
    err.downcast_ref::<crate::client::CommandError>()
        .map_or_else(|| err.to_string(), |error| error.message.clone())
}

/// Move a snapshot this host cannot use to `<file>.stale`, replacing an
/// older one there.
fn set_aside(path: &Path) -> Result<PathBuf> {
    let mut aside = path.as_os_str().to_owned();
    aside.push(".stale");
    let aside = PathBuf::from(aside);
    let _ = std::fs::remove_file(&aside);
    std::fs::rename(path, &aside)
        .with_context(|| format!("failed to move {} aside", path.display()))?;
    Ok(aside)
}

/// A host without isolation would ignore the start field and run on the
/// developer's real data. Refuse instead.
fn require_profile_capability(ws_url: &str) -> Result<ProfileCapability> {
    let capabilities: TestCapabilities =
        execute_typed(ws_url, methods::session::test::CAPABILITIES, &json!({}))?;
    capabilities
        .profile
        .ok_or_else(|| anyhow!("this host does not support isolated test runs"))
}

fn age(path: &Path) -> Option<Duration> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
}

fn upload(ws_url: &str, bytes: &[u8], digest: &str, chunk_bytes: u64) -> Result<String> {
    let upload_id = format!(
        "lxdev-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default()
    );
    let chunk = usize::try_from(chunk_bytes.max(1)).unwrap_or(usize::MAX);
    let mut offset = 0usize;
    loop {
        let end = (offset + chunk).min(bytes.len());
        let done = end == bytes.len();
        let response: ProfileUploadResponse = execute_typed(
            ws_url,
            methods::session::profile::UPLOAD,
            &ProfileUploadArgs {
                upload_id: upload_id.clone(),
                offset: offset as u64,
                base64: BASE64.encode(&bytes[offset..end]),
                done,
                sha256: done.then(|| digest.to_string()),
            },
        )
        .context("failed to upload the saved test state")?;
        if done {
            return response
                .state_id
                .ok_or_else(|| anyhow!("the host did not accept the saved test state"));
        }
        offset = end;
    }
}

impl PreparedState {
    /// Delete the uploaded seed when the run never started (the host
    /// consumes it at start otherwise).
    pub fn discard_seed(&self) {
        if let Some(state_id) = &self.profile.seed_state_id {
            let _ = execute_command(
                &self.ws_url,
                methods::session::profile::DISCARD,
                serde_json::to_value(ProfileDiscardArgs {
                    state_id: Some(state_id.clone()),
                    run_id: None,
                })
                .ok(),
            );
        }
    }

    /// Guard for the profile the host retains for this run: dropped
    /// without [`RetainedProfile::release`], it discards it on the host.
    pub fn retained(&self, run_id: &str) -> Option<RetainedProfile> {
        self.profile.retain.then(|| RetainedProfile {
            ws_url: self.ws_url.clone(),
            run_id: run_id.to_string(),
            armed: true,
        })
    }

    /// After the run: save the snapshot when asked to and the outcome
    /// allows, then release the host's copy. Returns the saved path.
    pub fn finish(
        &self,
        retained: Option<RetainedProfile>,
        state: TestRunState,
        partial: bool,
        machine: bool,
    ) -> Result<Option<PathBuf>> {
        let (Some(save), Some(mut retained)) = (&self.save, retained) else {
            return Ok(None);
        };
        let wanted = match self.save_on {
            SaveOn::Always => state.is_terminal(),
            SaveOn::Pass => state == TestRunState::Passed && !partial,
        };
        if !wanted {
            if !machine {
                eprintln!(
                    "{} run did not pass; {} left unchanged",
                    "test".cyan(),
                    save.display()
                );
            }
            return Ok(None);
        }
        let bytes = export(&self.ws_url, &retained.run_id)?;
        write_private_atomic(save, &bytes)?;
        retained.release();
        if !machine {
            eprintln!("{} saved test state to {}", "test".cyan(), save.display());
        }
        Ok(Some(save.clone()))
    }
}

fn export(ws_url: &str, run_id: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut expected = None;
    loop {
        let response: ProfileExportResponse = execute_typed(
            ws_url,
            methods::session::profile::EXPORT,
            &ProfileExportArgs {
                run_id: run_id.to_string(),
                offset: bytes.len() as u64,
            },
        )
        .context("failed to export the run's test state")?;
        bytes.extend(
            BASE64
                .decode(response.base64.as_bytes())
                .context("invalid test state chunk")?,
        );
        expected.get_or_insert(response.sha256);
        if response.done || bytes.len() as u64 >= response.total {
            break;
        }
    }
    let expected = expected.unwrap_or_default();
    let actual = sha256_hex(&bytes);
    if !actual.eq_ignore_ascii_case(&expected) {
        bail!("exported test state is corrupt: digest {actual}, expected {expected}");
    }
    Ok(bytes)
}

/// The profile the host keeps for a `--profile-save` run.
pub struct RetainedProfile {
    ws_url: String,
    run_id: String,
    armed: bool,
}

impl RetainedProfile {
    /// Discard the host's copy now; the drop will not do it again.
    pub fn release(&mut self) {
        if std::mem::replace(&mut self.armed, false) {
            let _ = execute_command(
                &self.ws_url,
                methods::session::profile::DISCARD,
                serde_json::to_value(ProfileDiscardArgs {
                    run_id: Some(self.run_id.clone()),
                    state_id: None,
                })
                .ok(),
            );
        }
    }
}

impl Drop for RetainedProfile {
    fn drop(&mut self) {
        self.release();
    }
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    if let Ok(home) = state_home()
        && dir.starts_with(&home)
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Write `bytes` to `path` through a 0600 temp file and a rename, so a
/// crash never leaves a half-written snapshot where a good one was.
fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    create_private_dir(parent)?;
    let tmp = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default(),
        std::process::id()
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&tmp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(err) = written.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("failed to write {}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use lingxia_control_protocol::{ControlResponse, dev_session::DevSessionMessage};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        state: StateOptions,
    }

    #[test]
    fn a_project_run_from_its_own_directory_is_keyed_by_that_directory() {
        let here = std::env::current_dir().unwrap().canonicalize().unwrap();
        let name = here.file_name().unwrap().to_string_lossy().to_string();
        let key = project_key(Path::new(""));
        assert_eq!(key, project_key(&here));
        assert!(key.starts_with(&name.replace(|c: char| !c.is_ascii_alphanumeric(), "-")));
        // Not the key of an empty path.
        assert!(!key.ends_with(&sha256_hex(b"")[..12]));
    }

    fn parse(args: &[&str]) -> Result<StateOptions, clap::Error> {
        Harness::try_parse_from(std::iter::once("test").chain(args.iter().copied()))
            .map(|harness| harness.state)
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lxdev-state-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_profile_isolates_the_run() {
        assert!(!parse(&[]).unwrap().isolated());
        let empty = parse(&["--profile", "empty"]).unwrap();
        assert!(empty.isolated());
        assert_eq!(empty.seed(), None);
        let named = parse(&["--profile", "auth"]).unwrap();
        assert_eq!(named.seed(), Some("auth"));
        assert_eq!(named.profile_save, None);
        assert_eq!(
            parse(&["--profile", "auth", "--profile-save"])
                .unwrap()
                .profile_save,
            Some(SaveOn::Pass)
        );
        assert_eq!(
            parse(&["--profile", "auth", "--profile-save=always"])
                .unwrap()
                .profile_save,
            Some(SaveOn::Always)
        );
        assert!(
            parse(&["--profile-save"]).is_err(),
            "--profile-save needs --profile"
        );
        assert!(parse(&["--profile", "a", "--profile-save=never"]).is_err());
        // The removed spellings are gone, not aliased.
        for removed in [
            &["--isolate"][..],
            &["--state", "auth"],
            &["--save-state", "auth"],
        ] {
            assert!(parse(removed).is_err(), "{removed:?}");
        }
    }

    #[test]
    fn saving_needs_a_snapshot_to_save_to() {
        let options = parse(&["--profile", "empty", "--profile-save"]).unwrap();
        let error = prepare("ws://127.0.0.1:9", &options, Path::new("."), true)
            .err()
            .expect("refused before contacting the host");
        assert!(error.to_string().contains("--profile NAME"), "{error}");
        let missing = parse(&["--profile", "./missing.lxstate"]).unwrap();
        let error = prepare("ws://127.0.0.1:9", &missing, Path::new("."), true)
            .err()
            .expect("a missing snapshot is refused");
        assert!(error.to_string().contains("--profile-save"), "{error}");
    }

    #[test]
    fn rerun_keeps_the_profile_flags() {
        let quote = |value: &str| format!("'{value}'");
        assert_eq!(parse(&[]).unwrap().rerun_flags(quote), "");
        assert_eq!(
            parse(&["--profile", "empty"]).unwrap().rerun_flags(quote),
            " --profile 'empty'"
        );
        assert_eq!(
            parse(&["--profile", "auth"]).unwrap().rerun_flags(quote),
            " --profile 'auth'"
        );
        // A rolling snapshot is read and saved back the same way.
        assert_eq!(
            parse(&["--profile", "auth", "--profile-save"])
                .unwrap()
                .rerun_flags(quote),
            " --profile 'auth' --profile-save"
        );
        assert_eq!(
            parse(&["--profile", "auth", "--profile-save=always"])
                .unwrap()
                .rerun_flags(quote),
            " --profile 'auth' --profile-save=always"
        );
    }

    #[test]
    fn names_live_outside_the_project_and_paths_stay_as_given() {
        let project = scratch("project");
        let named = resolve("auth", &project).unwrap();
        assert!(named.starts_with(state_home().unwrap()));
        assert!(!named.starts_with(&project));
        assert_eq!(named.extension().unwrap(), STATE_EXT);
        assert_eq!(
            resolve("auth", &project).unwrap(),
            named,
            "stable per project"
        );
        assert_eq!(
            resolve("./a.lxstate", &project).unwrap(),
            PathBuf::from("./a.lxstate")
        );
        assert_eq!(
            resolve("x.lxstate", &project).unwrap(),
            PathBuf::from("x.lxstate")
        );
        assert!(resolve("..", &project).is_err());
        assert!(resolve("a b", &project).is_err());
        let _ = std::fs::remove_dir_all(project);
    }

    #[test]
    fn a_snapshot_inside_the_project_is_flagged_unless_ignored() {
        let project = scratch("inside");
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&project)
                .args(args)
                .output()
                .unwrap()
        };
        git(&["init", "-q"]);
        let path = project.join("auth.lxstate");
        assert!(in_project_warning(&path, &project).is_some());
        std::fs::write(project.join(".gitignore"), "*.lxstate\n").unwrap();
        assert!(in_project_warning(&path, &project).is_none());
        assert!(in_project_warning(&std::env::temp_dir().join("x.lxstate"), &project).is_none());
        let _ = std::fs::remove_dir_all(project);
    }

    #[test]
    fn saved_state_is_written_atomically_and_private() {
        let dir = scratch("write");
        let path = dir.join("nested").join("auth.lxstate");
        write_private_atomic(&path, b"first").unwrap();
        write_private_atomic(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Accepts one command and records `(method, params)`.
    fn one_shot_server(
        answer: serde_json::Value,
    ) -> (String, std::thread::JoinHandle<(String, serde_json::Value)>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            loop {
                let message = socket.read().unwrap();
                let Ok(DevSessionMessage::Request(request)) =
                    serde_json::from_str(message.to_text().unwrap())
                else {
                    continue;
                };
                let seen = (
                    request.method.clone(),
                    request.params.clone().unwrap_or_default(),
                );
                let response =
                    DevSessionMessage::Response(ControlResponse::success(request.id, Some(answer)));
                socket
                    .send(tungstenite::Message::Text(
                        serde_json::to_string(&response).unwrap().into(),
                    ))
                    .unwrap();
                return seen;
            }
        });
        (url, handle)
    }

    #[test]
    fn a_retained_profile_is_discarded_when_the_client_gives_up() {
        let (url, server) = one_shot_server(json!({ "discarded": true }));
        let prepared = PreparedState {
            ws_url: url,
            profile: TestProfileArgs {
                isolate: true,
                retain: true,
                ..Default::default()
            },
            control: Vec::new(),
            save: None,
            save_on: SaveOn::Pass,
        };
        drop(prepared.retained("run-1").expect("retained"));
        let (method, params) = server.join().unwrap();
        assert_eq!(method, methods::session::profile::DISCARD);
        assert_eq!(params["run_id"], "run-1");
    }

    /// Answers one command per connection, in order: `Ok` a result,
    /// `Err((code, message))` an error.
    fn scripted_server(
        answers: Vec<Result<serde_json::Value, (&'static str, &'static str)>>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut methods = Vec::new();
            for answer in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut socket = tungstenite::accept(stream).unwrap();
                loop {
                    let message = socket.read().unwrap();
                    let Ok(DevSessionMessage::Request(request)) =
                        serde_json::from_str(message.to_text().unwrap())
                    else {
                        continue;
                    };
                    methods.push(request.method.clone());
                    let response = match &answer {
                        Ok(value) => ControlResponse::success(request.id, Some(value.clone())),
                        Err((code, text)) => ControlResponse::error(request.id, *code, *text),
                    };
                    socket
                        .send(tungstenite::Message::Text(
                            serde_json::to_string(&DevSessionMessage::Response(response))
                                .unwrap()
                                .into(),
                        ))
                        .unwrap();
                    break;
                }
            }
            methods
        });
        (url, handle)
    }

    #[test]
    fn a_snapshot_of_another_install_is_set_aside_like_a_missing_one() {
        let capabilities =
            json!({ "profile": { "max_state_bytes": 1 << 20, "chunk_bytes": 1 << 20 } });
        let stale = Err((
            "stale",
            "profile snapshot of app.one was taken for another channel, service env or device fingerprint",
        ));
        let dir = scratch("stale");
        let path = dir.join("auth.lxstate");
        let aside = dir.join("auth.lxstate.stale");
        let path_arg = path.to_string_lossy().to_string();

        // With --profile-save the run starts empty and saves a new one.
        std::fs::write(&path, b"old snapshot").unwrap();
        let (url, server) = scripted_server(vec![Ok(capabilities.clone()), stale.clone()]);
        let options = parse(&["--profile", &path_arg, "--profile-save=always"]).unwrap();
        let prepared = prepare(&url, &options, &dir, true).unwrap().unwrap();
        assert_eq!(
            server.join().unwrap(),
            [
                methods::session::test::CAPABILITIES,
                methods::session::profile::UPLOAD
            ]
        );
        assert!(prepared.profile.isolate && prepared.profile.retain);
        assert_eq!(prepared.profile.seed_state_id, None);
        assert_eq!(prepared.save.as_deref(), Some(path.as_path()));
        assert!(!path.exists());
        assert_eq!(std::fs::read(&aside).unwrap(), b"old snapshot");

        // Without it, the run is refused as for a missing snapshot.
        std::fs::write(&path, b"old again").unwrap();
        let (url, server) = scripted_server(vec![Ok(capabilities), stale]);
        let options = parse(&["--profile", &path_arg]).unwrap();
        let error = prepare(&url, &options, &dir, true)
            .err()
            .expect("refused like a missing snapshot")
            .to_string();
        server.join().unwrap();
        assert!(error.contains("--profile-save"), "{error}");
        assert!(
            error.contains("another channel, service env or device"),
            "{error}"
        );
        assert!(!path.exists());
        assert_eq!(std::fs::read(&aside).unwrap(), b"old again");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn isolation_is_refused_on_a_host_without_the_capability() {
        let (url, server) = one_shot_server(json!({}));
        let error = require_profile_capability(&url).unwrap_err();
        assert!(error.to_string().contains("does not support isolated"));
        assert_eq!(
            server.join().unwrap().0,
            methods::session::test::CAPABILITIES
        );
    }
}
