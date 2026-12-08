//! Host code a newer LingXia line no longer builds, named before the build starts: each would
//! otherwise surface as a compile error deep in a native or Gradle build, one per attempt.
//! The project owns this code, so the CLI says what to change rather than rewriting it.

use anyhow::{Result, anyhow};
use std::path::Path;

/// Each retired form found in the host at `root`, with the change that replaces it.
pub fn retired(root: &Path) -> Vec<String> {
    let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap_or_default();
    let mut found = Vec::new();

    let build_rs = read("native/build.rs");
    if build_rs.contains("generate_ts_client") {
        found.push(
            "native/build.rs calls lingxia_native_codegen::generate_ts_client, which is gone: \
             the whole build script is `fn main() { lingxia_native_codegen::build(); }` \
             (the CLI writes the TS clients)"
                .to_string(),
        );
    }

    let lib_rs = read("native/src/lib.rs");
    if lib_rs.contains("register_host_addon(") && !lib_rs.contains("lingxia::host!") {
        found.push(
            "native/src/lib.rs registers its addon by hand: replace the registration function, \
             the JNI/C exports, the `pub use lingxia::<platform>::*` lines and the handler \
             `include!` with `lingxia::host!(YourAddon);`, which registers the addon and its \
             routes on every platform and starts the dev session bridge"
                .to_string(),
        );
    }

    let settings = read("android/settings.gradle.kts");
    if settings.contains(".lingxia/sdk/android-maven") {
        found.push(
            "android/settings.gradle.kts makes `.lingxia/sdk/android-maven` the LingXia \
             repository: remove that `localSdk` block, since `lingxia build` injects the \
             repository for the project's SDK and that folder may hold an older one"
                .to_string(),
        );
    }
    found
}

/// Fail a host build on code [`retired`] finds, listing every change at once.
pub fn ensure_current(root: &Path) -> Result<()> {
    let found = retired(root);
    if found.is_empty() {
        return Ok(());
    }
    Err(anyhow!(
        "this host has code the current LingXia line no longer builds:\n{}",
        found
            .iter()
            .map(|change| format!("  - {change}"))
            .collect::<Vec<_>>()
            .join("\n")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn a_0_30_host_is_told_each_change_before_it_builds() {
        let dir = host(&[
            (
                "native/build.rs",
                "lingxia_native_codegen::generate_ts_client(&src, &out);",
            ),
            (
                "native/src/lib.rs",
                "REGISTER.call_once(|| lingxia::register_host_addon(Box::new(App)));",
            ),
            (
                "android/settings.gradle.kts",
                r#"val localSdk = file("../.lingxia/sdk/android-maven")"#,
            ),
        ]);
        let found = retired(dir.path());
        assert_eq!(found.len(), 3, "{found:#?}");
        assert!(ensure_current(dir.path()).is_err());
    }

    #[test]
    fn a_current_host_passes() {
        let dir = host(&[
            (
                "native/build.rs",
                "fn main() { lingxia_native_codegen::build(); }",
            ),
            ("native/src/lib.rs", "lingxia::host!(App);"),
            ("android/settings.gradle.kts", "rootProject.name = \"app\""),
        ]);
        assert!(retired(dir.path()).is_empty());
        assert!(ensure_current(dir.path()).is_ok());
    }
}
