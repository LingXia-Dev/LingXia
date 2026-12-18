use anyhow::{Result, anyhow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressMode {
    Task,
    Plain,
}

impl ProgressMode {
    pub fn from_option(value: Option<&str>) -> Result<Self> {
        match value {
            Some(v) => parse_progress_value(v),
            None => Ok(Self::Task),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub dev_session: bool,
    pub release: bool,
    pub package: bool,
    /// Run the project type-check (`--no-typecheck` skips it); a dev session never blocks on it.
    pub typecheck: bool,
    pub progress: ProgressMode,
    /// Where GPU pages record their inputs when a session gave the build its own output;
    /// otherwise the project's copy for this mode.
    pub inputs_record: Option<std::path::PathBuf>,
    /// The compiled i18n `index.js` this build's pages bundle; set once i18n has compiled.
    pub messages: Option<std::path::PathBuf>,
}

impl BuildOptions {
    /// A build outside a dev session; `--no-typecheck` reaches it process-wide.
    pub fn cli(release: bool, package: bool, progress: Option<&str>) -> Result<Self> {
        Ok(Self {
            dev_session: false,
            release,
            package,
            typecheck: !super::typecheck::skipped(),
            progress: ProgressMode::from_option(progress)?,
            inputs_record: None,
            messages: None,
        })
    }
}

fn parse_progress_value(value: &str) -> Result<ProgressMode> {
    match value {
        "task" => Ok(ProgressMode::Task),
        "plain" => Ok(ProgressMode::Plain),
        _ => Err(anyhow!(
            "Unsupported progress mode {value:?}; expected task or plain"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_task_unless_plain_and_refuses_anything_else() {
        assert_eq!(
            BuildOptions::cli(false, false, None).unwrap().progress,
            ProgressMode::Task
        );
        assert_eq!(
            BuildOptions::cli(true, true, Some("plain"))
                .unwrap()
                .progress,
            ProgressMode::Plain
        );
        let error = BuildOptions::cli(false, false, Some("dynamic"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("expected task or plain"));
    }
}
