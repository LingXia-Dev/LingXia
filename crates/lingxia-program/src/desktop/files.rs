//! Private files for one run. Remove the directory when the run ends.

use serde::Deserialize;
use std::io::Write;
use std::path::Path;
use tempfile::TempDir;

use super::locate::is_file_name;
use super::routes::{Failure, StartCode};

const PLACEHOLDER: &str = "{files}";
const MAX_FILES: usize = 16;
const MAX_TOTAL_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
pub(crate) struct SpawnFile {
    name: String,
    text: String,
}

#[derive(Debug)]
pub(crate) struct RunFiles(TempDir);

impl RunFiles {
    pub(crate) fn write(root: &Path, files: &[SpawnFile]) -> Result<Option<Self>, Failure> {
        if files.is_empty() {
            return Ok(None);
        }
        if files.len() > MAX_FILES {
            return Err(refused(format!("more than {MAX_FILES} files")));
        }
        if files.iter().map(|f| f.text.len()).sum::<usize>() > MAX_TOTAL_BYTES {
            return Err(refused(format!(
                "files hold more than {MAX_TOTAL_BYTES} bytes"
            )));
        }
        if let Some(file) = files.iter().find(|f| !is_file_name(&f.name)) {
            return Err(refused(format!("{:?} is not a file name", file.name)));
        }
        let failed = |error: std::io::Error| refused(format!("cannot write files: {error}"));
        create_private_dir(root).map_err(failed)?;
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = Self(builder.prefix("run-").tempdir_in(root).map_err(failed)?);
        for file in files {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            options
                .open(dir.0.path().join(&file.name))
                .and_then(|mut out| out.write_all(file.text.as_bytes()))
                .map_err(failed)?;
        }
        Ok(Some(dir))
    }

    pub fn remove(self) -> std::io::Result<()> {
        self.0.close()
    }

    pub(crate) fn fill(&self, args: &[String]) -> Vec<String> {
        let dir = self.0.path().to_string_lossy();
        args.iter()
            .map(|arg| arg.replace(PLACEHOLDER, &dir))
            .collect()
    }
}

fn refused(detail: String) -> Failure {
    Failure(StartCode::InvalidInput, detail)
}

pub(crate) fn create_private_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, text: &str) -> SpawnFile {
        SpawnFile {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn files_live_in_a_private_directory_until_dropped() {
        let root = tempfile::tempdir().unwrap();
        let files = [file("plugin.mjs", "export {}"), file("acme.yml", "a: 1")];
        let written = RunFiles::write(root.path(), &files).unwrap().unwrap();
        let args = written.fill(&[
            "--patch".into(),
            "{files}/acme.yml".into(),
            "{other}".into(),
        ]);
        assert_eq!(args[0], "--patch");
        assert_eq!(args[2], "{other}");
        assert_eq!(std::fs::read_to_string(&args[1]).unwrap(), "a: 1");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(written.0.path()), 0o700);
            assert_eq!(mode(Path::new(&args[1])), 0o600);
        }
        let dir = written.0.path().to_owned();
        drop(written);
        assert!(!dir.exists());
        assert!(RunFiles::write(root.path(), &[]).unwrap().is_none());
    }

    #[test]
    fn a_refused_file_leaves_nothing_behind() {
        let root = tempfile::tempdir().unwrap();
        for (id, files) in [
            ("ap_up", vec![file("../x", "")]),
            ("ap_abs", vec![file("/x", "")]),
            ("ap_twice", vec![file("a", ""), file("a", "")]),
            ("ap_big", vec![file("a", &"x".repeat(MAX_TOTAL_BYTES + 1))]),
            (
                "ap_many",
                (0..=MAX_FILES).map(|i| file(&i.to_string(), "")).collect(),
            ),
        ] {
            let error = RunFiles::write(root.path(), &files).unwrap_err();
            assert_eq!(error.0, StartCode::InvalidInput, "{id}");
            assert!(
                std::fs::read_dir(root.path()).unwrap().next().is_none(),
                "{id}"
            );
        }
    }
}
