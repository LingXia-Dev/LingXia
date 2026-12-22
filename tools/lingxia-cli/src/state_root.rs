//! Per-user CLI identity and state roots:
//! - Identity (`LINGXIA_HOME` or `~/.lingxia`): credentials, wallet, signing profiles, bindings, config.
//! - Disposable state (`LINGXIA_STATE_HOME`, else `LINGXIA_HOME`, else `~/.lingxia`): runner/sdk caches, broker sockets, temp state.

use anyhow::{Context, Result};
use std::path::PathBuf;

const LINGXIA_HOME_ENV: &str = "LINGXIA_HOME";
const LINGXIA_STATE_HOME_ENV: &str = "LINGXIA_STATE_HOME";

/// The `LINGXIA_HOME` override, if set to a non-empty value.
pub fn lingxia_home_override() -> Option<PathBuf> {
    let value = std::env::var_os(LINGXIA_HOME_ENV)?;
    if value.is_empty() {
        return None;
    }
    Some(PathBuf::from(value))
}

/// The `LINGXIA_STATE_HOME` override, if set to a non-empty value.
pub fn lingxia_state_home_override() -> Option<PathBuf> {
    let value = std::env::var_os(LINGXIA_STATE_HOME_ENV)?;
    if value.is_empty() {
        return None;
    }
    Some(PathBuf::from(value))
}

/// Root of persistent per-user CLI identity (credentials, signing, bindings, config).
pub fn lingxia_dir() -> Result<PathBuf> {
    if let Some(root) = lingxia_home_override() {
        return Ok(root);
    }
    let home = dirs::home_dir().context("Could not determine home directory")?;
    Ok(home.join(".lingxia"))
}

/// Root of disposable per-session/per-checkout CLI state (runner/sdk caches, broker, test state).
pub fn lingxia_state_dir() -> Result<PathBuf> {
    if let Some(root) = lingxia_state_home_override() {
        return Ok(root);
    }
    lingxia_dir()
}

/// Human-readable `(identity_path, identity_source, state_path, state_source)` for `lingxia doctor`.
pub fn describe_homes() -> Result<(PathBuf, &'static str, PathBuf, &'static str)> {
    let (id_path, id_src) = match lingxia_home_override() {
        Some(p) => (p, "from LINGXIA_HOME"),
        None => (lingxia_dir()?, "default"),
    };
    let (st_path, st_src) = match lingxia_state_home_override() {
        Some(p) => (p, "from LINGXIA_STATE_HOME"),
        None => match lingxia_home_override() {
            Some(p) => (p, "from LINGXIA_HOME"),
            None => (id_path.clone(), "default"),
        },
    };
    Ok((id_path, id_src, st_path, st_src))
}
