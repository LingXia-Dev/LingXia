//! Shared types and helpers for `lingxia store` backends.

use anyhow::{Context, Result, anyhow};
use std::path::{Path, PathBuf};

use crate::config::AppEnv;

/// The store target selected by `--platform`; one spelling each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum StorePlatform {
    Windows,
    Ios,
    Macos,
    Harmony,
    #[value(name = "googleplay")]
    GooglePlay,
    Xiaomi,
    Oppo,
    Honor,
}

impl StorePlatform {
    pub fn parse(s: &str) -> Result<Self> {
        <Self as clap::ValueEnum>::from_str(s, false).map_err(|_| {
            anyhow!(
                "unsupported `--platform {s}` for store (expected: windows, ios, macos, \
                 harmony, googleplay, xiaomi, oppo, honor)"
            )
        })
    }

    /// Its one name: `--platform`, `account login|logout|forget`, and the credential channel.
    pub fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Ios => "ios",
            Self::Macos => "macos",
            Self::Harmony => "harmony",
            Self::GooglePlay => "googleplay",
            Self::Xiaomi => "xiaomi",
            Self::Oppo => "oppo",
            Self::Honor => "honor",
        }
    }

    pub fn store_name(self) -> &'static str {
        match self {
            Self::Windows => "Microsoft Store",
            Self::Ios | Self::Macos => "App Store",
            Self::Harmony => "AppGallery",
            Self::GooglePlay => "Google Play",
            Self::Xiaomi => "Xiaomi GetApps/小米应用商店",
            Self::Oppo => "OPPO 软件商店",
            Self::Honor => "Honor AppGallery/荣耀应用市场",
        }
    }

    /// `dist/<subdir>/` where `build` writes this platform's artifact.
    pub fn dist_subdir(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Ios => "ios",
            Self::Macos => "macos",
            Self::Harmony => "harmony",
            // All Android stores consume the same `dist/android/` output.
            Self::GooglePlay | Self::Xiaomi | Self::Oppo | Self::Honor => "android",
        }
    }

    /// `dist` manifest artifact formats this store takes, in priority order.
    pub fn artifact_formats(self) -> &'static [&'static str] {
        match self {
            Self::Windows => &["msix"],
            Self::Ios => &["ipa"],
            Self::Macos => &["pkg"],
            Self::Harmony => &["app", "hap"],
            // Google Play prefers App Bundles; the Chinese stores take APKs.
            Self::GooglePlay => &["aab", "apk"],
            Self::Xiaomi | Self::Oppo | Self::Honor => &["apk"],
        }
    }
}

/// Per-run intent from CLI flags (never persisted).
///
/// `lingxia store submit` only uploads. Review / rollout is started in the
/// store console, not by this CLI.
#[derive(Clone, Debug, Default)]
pub struct SubmitOptions {
    pub release_notes: Option<String>,
    /// Per-store release track/channel (e.g. Google Play `internal`/`production`).
    pub track: Option<String>,
    pub test_version_id: Option<String>,
}

/// A packaged artifact and the host env it was packaged for.
#[derive(Debug, PartialEq)]
pub struct PackagedArtifact {
    pub path: PathBuf,
    pub env: AppEnv,
}

/// The artifact `lingxia package` recorded for this store in
/// `dist/<platform>/manifest.json`. `submit` never builds, and never guesses
/// by file name or age.
pub fn find_artifact(project_root: &Path, platform: StorePlatform) -> Result<PackagedArtifact> {
    let dir = project_root.join("dist").join(platform.dist_subdir());
    let (manifest, path) = crate::dist_manifest::resolve(&dir, platform.artifact_formats())
        .with_context(|| format!("No {} artifact to submit", platform.store_name()))?;
    let env = AppEnv::parse_cli(&manifest.env).with_context(|| {
        format!(
            "{} records an unknown env",
            dir.join(crate::dist_manifest::FILE).display()
        )
    })?;
    Ok(PackagedArtifact { path, env })
}

/// A shared ureq agent for store API calls.
pub fn http() -> ureq::Agent {
    crate::http_client::create_agent(180)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_platforms() {
        assert_eq!(
            StorePlatform::parse("windows").unwrap(),
            StorePlatform::Windows
        );
        assert_eq!(
            StorePlatform::parse("googleplay").unwrap(),
            StorePlatform::GooglePlay
        );
        for other in ["android", "Windows"] {
            assert!(StorePlatform::parse(other).is_err(), "{other}");
        }
    }

    #[test]
    fn find_artifact_without_a_package_points_at_lingxia_package() {
        let tmp = tempfile::tempdir().unwrap();
        let err = format!(
            "{:#}",
            find_artifact(tmp.path(), StorePlatform::Windows).unwrap_err()
        );
        assert!(err.contains("lingxia package"), "{err}");
    }

    #[test]
    fn find_artifact_takes_the_store_format_from_the_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("dist").join("android");
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, format| {
            let path = dir.join(name);
            std::fs::write(&path, name).unwrap();
            crate::dist_manifest::Produced { format, path }
        };
        let files = [file("Demo.apk", "apk"), file("Demo.aab", "aab")];
        crate::dist_manifest::write(&dir, "android", "1.0.0", "prod", None, &files).unwrap();
        // A newer stray file is not what was packaged.
        std::fs::write(dir.join("Stray.aab"), b"x").unwrap();
        assert_eq!(
            find_artifact(tmp.path(), StorePlatform::GooglePlay).unwrap(),
            PackagedArtifact {
                path: dir.join("Demo.aab"),
                env: AppEnv::Prod
            }
        );
        assert_eq!(
            find_artifact(tmp.path(), StorePlatform::Xiaomi)
                .unwrap()
                .path,
            dir.join("Demo.apk")
        );
    }

    #[test]
    fn find_artifact_carries_the_packaged_env() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("dist").join("ios");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Demo-dev.ipa");
        std::fs::write(&path, b"ipa").unwrap();
        let files = [crate::dist_manifest::Produced {
            format: "ipa",
            path,
        }];
        crate::dist_manifest::write(&dir, "ios", "1.0.0", "dev", None, &files).unwrap();
        assert_eq!(
            find_artifact(tmp.path(), StorePlatform::Ios).unwrap().env,
            AppEnv::Dev
        );
    }
}
