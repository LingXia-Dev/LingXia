//! A project's `.lingxia-version` pins the `lingxia` and `lxdev` it builds with. `lxdev` asks
//! its sibling `lingxia` which one that is (installing it if needed) and runs that `lxdev`.

use anyhow::{Context, Result, bail};
use lingxia_control_protocol::dev_session::compat::{CLI_PIN_FILE, PINNED_CLI_ENV};
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// The pinned `lxdev`'s exit code when it ran in place of this one.
pub fn delegate(args: &[OsString], cwd: &Path) -> Result<Option<i32>> {
    if std::env::var_os(PINNED_CLI_ENV).is_some() {
        return Ok(None);
    }
    let Some(pin) = cwd
        .ancestors()
        .map(|dir| dir.join(CLI_PIN_FILE))
        .find(|file| file.is_file())
    else {
        return Ok(None);
    };
    let exe = std::env::current_exe()?;
    let lingxia = exe.with_file_name(if cfg!(windows) {
        "lingxia.exe"
    } else {
        "lingxia"
    });
    if !lingxia.is_file() {
        eprintln!(
            "warning: {} names the CLI this project builds with, but there is no lingxia beside \
             this lxdev to install it; running lxdev {} as it is",
            pin.display(),
            env!("CARGO_PKG_VERSION")
        );
        return Ok(None);
    }
    let answer = Command::new(&lingxia)
        .arg("__pinned-cli")
        .current_dir(cwd)
        .output()
        .with_context(|| format!("run {}", lingxia.display()))?;
    if !answer.status.success() {
        bail!(
            "{}: {}",
            pin.display(),
            String::from_utf8_lossy(&answer.stderr).trim()
        );
    }
    let dir = String::from_utf8_lossy(&answer.stdout).trim().to_string();
    if dir.is_empty() {
        return Ok(None);
    }
    let pinned = Path::new(&dir).join(exe.file_name().context("lxdev's file name")?);
    let mut command = Command::new(&pinned);
    command.args(args.iter().skip(1)).env(PINNED_CLI_ENV, &pin);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = command.exec();
        Err(err).with_context(|| format!("run {}", pinned.display()))
    }
    #[cfg(not(unix))]
    {
        let status = command
            .status()
            .with_context(|| format!("run {}", pinned.display()))?;
        Ok(Some(status.code().unwrap_or(1)))
    }
}
