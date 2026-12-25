//! `lingxia dev --host-theme <file>`: the host theme of this session, in place of the project's
//! own or its template's.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static FILE: OnceLock<PathBuf> = OnceLock::new();

/// The file, once it is known to hold a theme that passes its checks.
pub(super) fn checked(file: &str) -> Result<PathBuf> {
    let path = dunce::canonicalize(file).with_context(|| format!("--host-theme {file}"))?;
    crate::theme::load(Some(&path)).with_context(|| format!("--host-theme {file}"))?;
    Ok(path)
}

/// Record `--host-theme` for this process's session.
pub(super) fn set(file: PathBuf) {
    let _ = FILE.set(file);
}

/// The file `--host-theme` named.
pub(super) fn file() -> Option<&'static Path> {
    FILE.get().map(PathBuf::as_path)
}
