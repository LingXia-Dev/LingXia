//! Unified project-context discovery shared across lifecycle and diagnostic commands
//! (`build`, `clean`, `doctor`, `check`, `i18n`).
//!
//! Having one authoritative discovery path guarantees that every command agrees on whether a
//! working directory is:
//! - a standalone or hosted `lxapp.json` / `lxplugin.json` root,
//! - a native host root (`lingxia.yaml`) or one of its platform subdirectories (`android/`,
//!   `ios/`, `macos/`, `harmony/`, `windows/`), or
//! - a standalone Apple Swift Package (`Package.swift` without an enclosing `lingxia.yaml`).

use crate::config::{HOST_CONFIG_FILE, has_host_config};
use crate::platform;
use crate::platform::detector::PlatformType;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// How a host project was reached when `discover` started inside a subdirectory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HostSubdirOrigin {
    /// An Apple Swift Package subdirectory (`ios/` or `macos/`) under a host project.
    AppleSwiftPackage(PlatformType),
    /// A recognized platform subdirectory (`android/`, `ios/`, `macos/`, `harmony/`, `windows/`).
    PlatformSubdir(PlatformType),
    /// Another non-platform subdirectory inside a host project (e.g. `src/` or `docs/`).
    AncestorOnly,
}

/// Resolved project kind and root directory for a starting path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProjectContext {
    /// An `lxapp.json` or `lxplugin.json` directory without a sibling `lingxia.yaml`.
    LxApp { root: PathBuf },
    /// A native host project (`lingxia.yaml`), entered at its root or from a subdirectory.
    Host {
        root: PathBuf,
        subdir: Option<HostSubdirOrigin>,
    },
    /// A standalone Apple Swift Package (`Package.swift` with no ancestor `lingxia.yaml`).
    StandaloneAppleSwiftPackage {
        root: PathBuf,
        platform: PlatformType,
    },
}

impl ProjectContext {
    /// Discover the active LingXia project context starting at `current_dir`.
    ///
    /// Precedence:
    /// 1. Direct `lxapp.json` / `lxplugin.json` in `current_dir` (when `lingxia.yaml` is absent)
    ///    always selects that `LxApp` — even when nested inside a host repo (`examples/.../lxapp`).
    /// 2. Direct `lingxia.yaml` in `current_dir` selects `Host { subdir: None }`.
    /// 3. An Apple Swift Package in `current_dir` enclosed by an ancestor `lingxia.yaml` selects
    ///    `Host { subdir: Some(AppleSwiftPackage(platform)) }`.
    /// 4. An ancestor `lingxia.yaml` selects `Host`, recording `PlatformSubdir(platform)` when
    ///    `current_dir` is a recognizable single-platform project directory or `AncestorOnly`
    ///    otherwise.
    /// 5. A local `Package.swift` with an inferable Apple platform (`ios` / `macos`) selects
    ///    `StandaloneAppleSwiftPackage`.
    pub(crate) fn discover(current_dir: &Path) -> Result<Option<Self>> {
        let host_here = has_host_config(current_dir);
        let lxapp_here =
            current_dir.join("lxapp.json").is_file() || current_dir.join("lxplugin.json").is_file();

        if lxapp_here && !host_here {
            return Ok(Some(Self::LxApp {
                root: current_dir.to_path_buf(),
            }));
        }

        if host_here {
            return Ok(Some(Self::Host {
                root: current_dir.to_path_buf(),
                subdir: None,
            }));
        }

        if let Some(ctx) =
            platform::spm::find_apple_swift_package_context(current_dir, HOST_CONFIG_FILE)?
        {
            return Ok(Some(Self::Host {
                root: ctx.host_project_root,
                subdir: Some(HostSubdirOrigin::AppleSwiftPackage(ctx.inferred_platform)),
            }));
        }

        if let Some(host_root) =
            platform::detector::find_host_project_root(current_dir, HOST_CONFIG_FILE)
        {
            let subdir = match platform::detector::detect_platform_type(current_dir) {
                Ok(platform) => HostSubdirOrigin::PlatformSubdir(platform),
                Err(_) => HostSubdirOrigin::AncestorOnly,
            };
            return Ok(Some(Self::Host {
                root: host_root,
                subdir: Some(subdir),
            }));
        }

        if let Some(platform) =
            platform::spm::detect_local_apple_swift_package_platform(current_dir)?
        {
            return Ok(Some(Self::StandaloneAppleSwiftPackage {
                root: current_dir.to_path_buf(),
                platform,
            }));
        }

        Ok(None)
    }

    /// Resolve the host `lingxia.yaml` root when `current_dir` is at or inside a host project.
    pub(crate) fn discover_host_root(current_dir: &Path) -> Result<Option<PathBuf>> {
        if has_host_config(current_dir) {
            return Ok(Some(current_dir.to_path_buf()));
        }
        if let Some(ctx) =
            platform::spm::find_apple_swift_package_context(current_dir, HOST_CONFIG_FILE)?
        {
            return Ok(Some(ctx.host_project_root));
        }
        Ok(platform::detector::find_host_project_root(
            current_dir,
            HOST_CONFIG_FILE,
        ))
    }

    /// Resolve the lxapp directory for commands like `check` and `i18n add` that accept either
    /// an lxapp directory directly or a host root containing `lxapp/lxapp.json`.
    pub(crate) fn resolve_lxapp_or_hosted_subdir(dir: &Path) -> PathBuf {
        let hosted = dir.join("lxapp");
        if !dir.join("lxapp.json").is_file()
            && !dir.join("lxplugin.json").is_file()
            && hosted.join("lxapp.json").is_file()
        {
            hosted
        } else {
            dir.to_path_buf()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn write(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    #[test]
    fn prefers_direct_lxapp_over_enclosing_host() {
        let temp = TempDir::new().unwrap();
        write(
            &temp.path().join("lingxia.yaml"),
            "app:\n  projectName: host\n  productName: Host\n  productVersion: 1.0.0\n  platforms: [macos]\n",
        );
        let lxapp = temp.path().join("apps/home");
        write(&lxapp.join("lxapp.json"), r#"{"version":"1.0.0"}"#);

        assert_eq!(
            ProjectContext::discover(&lxapp).unwrap(),
            Some(ProjectContext::LxApp {
                root: lxapp.clone()
            })
        );
        // `discover_host_root` still finds the enclosing host when `doctor` asks for host platforms.
        assert_eq!(
            ProjectContext::discover_host_root(&lxapp).unwrap(),
            Some(temp.path().to_path_buf())
        );
    }

    #[test]
    fn discovers_host_from_swift_package_and_non_platform_subdirs() {
        let temp = TempDir::new().unwrap();
        write(
            &temp.path().join("lingxia.yaml"),
            "app:\n  projectName: host\n  productName: Host\n  productVersion: 1.0.0\n  platforms: [macos]\n",
        );
        let macos = temp.path().join("macos");
        write(
            &macos.join("Package.swift"),
            "// swift-tools-version: 6.0\n.platforms([.macOS(.v14)])",
        );
        let docs = temp.path().join("docs");
        fs::create_dir_all(&docs).unwrap();

        assert_eq!(
            ProjectContext::discover(&macos).unwrap(),
            Some(ProjectContext::Host {
                root: temp.path().to_path_buf(),
                subdir: Some(HostSubdirOrigin::AppleSwiftPackage(PlatformType::MacOs)),
            })
        );
        assert_eq!(
            ProjectContext::discover(&docs).unwrap(),
            Some(ProjectContext::Host {
                root: temp.path().to_path_buf(),
                subdir: Some(HostSubdirOrigin::AncestorOnly),
            })
        );
    }

    #[test]
    fn discovers_standalone_swift_package_and_returns_none_outside_projects() {
        let temp = TempDir::new().unwrap();
        assert_eq!(ProjectContext::discover(temp.path()).unwrap(), None);

        write(
            &temp.path().join("Package.swift"),
            "// swift-tools-version: 6.0\n.platforms([.iOS(.v17)])",
        );
        assert_eq!(
            ProjectContext::discover(temp.path()).unwrap(),
            Some(ProjectContext::StandaloneAppleSwiftPackage {
                root: temp.path().to_path_buf(),
                platform: PlatformType::Ios,
            })
        );
    }

    #[test]
    fn resolves_hosted_lxapp_subdir_when_at_host_root() {
        let temp = TempDir::new().unwrap();
        write(&temp.path().join("lingxia.yaml"), "app: {}\n");
        write(&temp.path().join("lxapp/lxapp.json"), "{}");

        assert_eq!(
            ProjectContext::resolve_lxapp_or_hosted_subdir(temp.path()),
            temp.path().join("lxapp")
        );
        assert_eq!(
            ProjectContext::resolve_lxapp_or_hosted_subdir(&temp.path().join("lxapp")),
            temp.path().join("lxapp")
        );
    }
}
