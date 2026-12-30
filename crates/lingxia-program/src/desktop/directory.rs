use lingxia::{Error, Result};
use std::path::{Path, PathBuf};

pub(crate) fn resolve(
    reference: &str,
    create: bool,
    grant: impl FnOnce(&str) -> Result<PathBuf>,
) -> Result<String> {
    let path = reference.trim();
    let missing = || Error::not_found("directory not found");
    if path.is_empty() || path.contains('\0') {
        return Err(Error::invalid_arg("invalid directory path"));
    }
    let is_grant = path.starts_with("lx://");
    let dir = if is_grant {
        if path == "lx://" {
            return Err(Error::invalid_arg("empty directory grant"));
        }
        grant(path).map_err(|e| {
            if e.code() == "E_INVALID_ARG" {
                e
            } else {
                missing()
            }
        })?
    } else if let Some(tail) = path.strip_prefix("~/") {
        crate::desktop::locate::home_dir()
            .ok_or_else(missing)?
            .join(tail)
    } else if Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        return Err(Error::invalid_arg("expected an absolute path, ~/ or lx://"));
    };
    if create && !is_grant {
        std::fs::create_dir_all(&dir).map_err(|_| missing())?;
    }
    let dir = dir.canonicalize().map_err(|_| missing())?;
    if !dir.is_dir() {
        return Err(missing());
    }
    Ok(strip_verbatim(&dir.to_string_lossy()))
}

fn strip_verbatim(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn no_grant(_: &str) -> Result<PathBuf> {
        panic!("unexpected grant")
    }

    #[test]
    fn paths_and_creation() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("sub");
        let name = path.to_string_lossy();
        assert_eq!(
            resolve(&name, false, no_grant).unwrap_err().code(),
            "E_NOT_FOUND"
        );
        let got = resolve(&name, true, no_grant).unwrap();
        assert_eq!(
            got,
            strip_verbatim(&path.canonicalize().unwrap().to_string_lossy())
        );
        assert_eq!(
            resolve(&format!("  {name}/../sub "), true, no_grant).unwrap(),
            got
        );
        std::fs::write(path.join("file"), "").unwrap();
        assert_eq!(
            resolve(&format!("{name}/file"), false, no_grant)
                .unwrap_err()
                .code(),
            "E_NOT_FOUND"
        );
        if crate::desktop::locate::home_dir().is_some_and(|p| p.is_dir()) {
            assert!(resolve("~/", false, no_grant).is_ok());
        }
        for bad in [
            "",
            "  ",
            "relative",
            "https://example.com",
            "/a\0b",
            "lx://",
        ] {
            assert_eq!(
                resolve(bad, false, no_grant).unwrap_err().code(),
                "E_INVALID_ARG"
            );
        }
    }

    #[test]
    fn grants_never_create() {
        let root = tempfile::tempdir().unwrap();
        let grant = "lx://temp/tool";
        assert!(
            resolve(grant, false, |p| {
                assert_eq!(p, grant);
                Ok(root.path().into())
            })
            .is_ok()
        );
        assert!(resolve(grant, true, |_| Ok(root.path().join("gone"))).is_err());
        assert!(!root.path().join("gone").exists());
        assert!(resolve(grant, false, |_| Err(Error::not_found("expired"))).is_err());
    }

    #[test]
    fn verbatim_prefix_is_stripped() {
        assert_eq!(strip_verbatim(r"\\?\C:\work"), r"C:\work");
        assert_eq!(strip_verbatim(r"\\?\UNC\srv\share"), r"\\srv\share");
        assert_eq!(strip_verbatim("/Users/x"), "/Users/x");
    }
}
