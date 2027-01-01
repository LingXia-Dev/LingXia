use crate::commands::template_provider::{self, TemplateTheme};
use crate::config::{HOST_CONFIG_FILE, LingXiaConfig};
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

pub(super) enum HostSource {
    File(PathBuf),
    Template(TemplateTheme),
    Project(PathBuf),
}

impl HostSource {
    pub(super) fn resolve(root: &Path) -> Result<Option<Self>> {
        if let Some(file) = file() {
            return Ok(Some(Self::File(file.to_owned())));
        }
        if root.join(HOST_CONFIG_FILE).is_file() {
            return Ok(Some(Self::Project(dunce::canonicalize(root)?)));
        }
        if let Some(theme) = template_provider::project_host_theme(root)? {
            return Ok(Some(Self::Template(theme)));
        }
        Ok(super::runner::host_root_of(root).map(Self::Project))
    }

    pub(super) fn load(&self) -> Result<Option<(PathBuf, crate::theme::LoadedTheme)>> {
        match self {
            Self::File(path) => Ok(Some((path.clone(), crate::theme::load_host(path)?))),
            Self::Template(theme) => Ok(Some((theme.path.clone(), theme.load()?))),
            Self::Project(root) => {
                let config = LingXiaConfig::load(root)?;
                crate::theme::host_theme_with_file(
                    root,
                    config.theme.as_ref().and_then(|theme| theme.id()),
                )
            }
        }
    }
}
