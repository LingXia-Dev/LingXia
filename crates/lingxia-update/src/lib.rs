mod app;
mod error;
mod lxapp;
mod periodic;
mod signing;

use lingxia_provider::{BoxFuture, ProviderError};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

pub use app::{
    AppUpdateApply, AppUpdateEvent, AppUpdateEventReceiver, AppUpdateEventSender, AppUpdateHost,
    AppUpdateProgressReporter, AppUpdateStage, app_update_scope_key, check_app_update,
    ensure_app_update_candidate_version, send_app_update_event, send_app_update_failed,
    subscribe_app_update_events,
};
pub use error::{APP_INCOMPATIBLE_REASON, UpdateError};
pub use lxapp::{
    LxAppUpdateHost, ensure_first_install as ensure_lxapp_first_install,
    ensure_target_version_ready as ensure_lxapp_target_version_ready, lxapp_update_scope_key,
    spawn_background_update_check as spawn_lxapp_background_update_check,
};
pub use periodic::run_periodic_checks;
pub use signing::{
    SignRequest, UpdateAuthentication, UpdateVerifyTarget, archive_sha256_hex,
    check_package_update_enabled, check_update_enabled, compact_manifest, decode_base64url,
    embedded_update_public_keys, encode_base64url, env_requires_signature, host_requires_signature,
    host_update_platform, parse_signing_seed, public_key_base64url, sign_package,
    sign_package_from_key, verify_archive_bytes, verify_checked_update,
    verify_checked_update_as_prod_build, verify_trusted_keys,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Release,
    Draft,
}

impl From<Channel> for lingxia_provider::LxAppChannel {
    fn from(channel: Channel) -> Self {
        match channel {
            Channel::Release => Self::Release,
            Channel::Draft => Self::Draft,
        }
    }
}

/// Default lxapp channel, independent of the running service environment.
/// Explicit channel selectors can open draft on any host.
pub fn default_channel() -> Channel {
    Channel::Release
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Draft => "draft",
        }
    }

    pub fn parse(tag: &str) -> Result<Self, String> {
        match tag.trim() {
            "release" => Ok(Self::Release),
            "draft" => Ok(Self::Draft),
            value => Err(format!("invalid channel: {value}")),
        }
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A semantic version representation (`major.minor.patch`) shared by update policy
/// and lxapp metadata persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub fn parse(version_str: &str) -> Result<Self, VersionError> {
        let parts: Vec<&str> = version_str.split('.').collect();
        if parts.len() != 3 {
            return Err(VersionError::InvalidFormat);
        }

        if parts.iter().any(|part| {
            part.is_empty()
                || !part.bytes().all(|b| b.is_ascii_digit())
                || (part.len() > 1 && part.starts_with('0'))
        }) {
            return Err(VersionError::InvalidComponent);
        }
        let major = parts[0]
            .parse()
            .map_err(|_| VersionError::InvalidComponent)?;
        let minor = parts.get(1).map_or(Ok(0), |s| {
            s.parse().map_err(|_| VersionError::InvalidComponent)
        })?;
        let patch = parts.get(2).map_or(Ok(0), |s| {
            s.parse().map_err(|_| VersionError::InvalidComponent)
        })?;

        Ok(Self {
            major,
            minor,
            patch,
        })
    }
}

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.major.cmp(&other.major) {
            Ordering::Equal => match self.minor.cmp(&other.minor) {
                Ordering::Equal => self.patch.cmp(&other.patch),
                ordering => ordering,
            },
            ordering => ordering,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VersionError {
    #[error("invalid version format, expected 'major.minor.patch'")]
    InvalidFormat,
    #[error("invalid version component, expected unsigned integer")]
    InvalidComponent,
    #[error(
        "invalid plugin version requirement, expected 'major.minor.patch' or '^major.minor.patch'"
    )]
    InvalidPluginRequirement,
}

/// Release archive sidecar keyed by plugin id. Old runtimes read the exact manifest pins.
pub const PLUGIN_LOCK_FILE: &str = "lxplugin-lock.json";

/// A plugin version requirement declared in `lxapp.json`: either an exact
/// `major.minor.patch` lock or a caret range `^major.minor.patch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginVersionReq {
    Exact(Version),
    Caret(Version),
}

impl PluginVersionReq {
    pub fn parse(spec: &str) -> Result<Self, VersionError> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err(VersionError::InvalidPluginRequirement);
        }
        if let Some(rest) = trimmed.strip_prefix('^') {
            if rest.is_empty() || rest.starts_with('+') || rest.contains(char::is_whitespace) {
                return Err(VersionError::InvalidPluginRequirement);
            }
            let base = Version::parse(rest).map_err(|_| VersionError::InvalidPluginRequirement)?;
            return Ok(Self::Caret(base));
        }
        if trimmed.starts_with('+') || trimmed.contains(char::is_whitespace) {
            return Err(VersionError::InvalidPluginRequirement);
        }
        let exact = Version::parse(trimmed).map_err(|_| VersionError::InvalidPluginRequirement)?;
        Ok(Self::Exact(exact))
    }

    pub fn matches(&self, candidate: &Version) -> bool {
        match self {
            Self::Exact(exact) => candidate == exact,
            Self::Caret(base) => {
                if candidate < base {
                    return false;
                }
                if base.major > 0 {
                    candidate.major == base.major
                } else if base.minor > 0 {
                    candidate.major == 0 && candidate.minor == base.minor
                } else {
                    candidate == base
                }
            }
        }
    }

    pub fn exact_version(&self) -> Option<String> {
        match self {
            Self::Exact(version) => Some(version.to_string()),
            Self::Caret(_) => None,
        }
    }

    pub fn allows_auto_update(&self) -> bool {
        matches!(self, Self::Caret(_))
    }

    pub fn as_spec_string(&self) -> String {
        match self {
            Self::Exact(version) => version.to_string(),
            Self::Caret(version) => format!("^{version}"),
        }
    }
}

impl fmt::Display for PluginVersionReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exact(version) => write!(f, "{version}"),
            Self::Caret(version) => write!(f, "^{version}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemanticVersion {
    pub fn from_version(version: &Version) -> Self {
        Self {
            major: version.major,
            minor: version.minor,
            patch: version.patch,
        }
    }

    /// Recheck a staged package against the install present at activation.
    pub fn should_replace(
        &self,
        channel: Channel,
        checksum: Option<&str>,
        installed: &Self,
        installed_checksum: Option<&str>,
    ) -> bool {
        match self.cmp(installed) {
            Ordering::Greater => true,
            Ordering::Less => false,
            Ordering::Equal => {
                channel == Channel::Draft && checksum_differs(checksum, installed_checksum)
            }
        }
    }

    pub fn to_version_string(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl fmt::Display for SemanticVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LxAppUpdateQuery {
    Latest { current_version: Option<String> },
    TargetVersion(String),
}

impl LxAppUpdateQuery {
    pub fn latest(current_version: Option<impl Into<String>>) -> Self {
        Self::Latest {
            current_version: current_version.map(Into::into),
        }
    }

    pub fn target_version(version: impl Into<String>) -> Self {
        Self::TargetVersion(version.into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateTarget {
    App {
        current_version: Option<String>,
    },
    LxApp {
        id: String,
        channel: Channel,
        query: LxAppUpdateQuery,
    },
    Plugin {
        id: String,
        version: String,
        channel: Channel,
    },
}

impl UpdateTarget {
    pub fn app(current_version: Option<impl Into<String>>) -> Self {
        Self::App {
            current_version: current_version.map(Into::into),
        }
    }

    pub fn lxapp(id: impl Into<String>, channel: Channel, query: LxAppUpdateQuery) -> Self {
        Self::LxApp {
            id: id.into(),
            channel,
            query,
        }
    }

    pub fn plugin(id: impl Into<String>, version: impl Into<String>, channel: Channel) -> Self {
        Self::Plugin {
            id: id.into(),
            version: version.into(),
            channel,
        }
    }

    /// Stable routing key for dedupe, metrics, and diagnostics.
    pub fn scope_key(&self) -> String {
        match self {
            Self::App { .. } => "app".to_string(),
            Self::LxApp { id, channel, .. } => format!("lxapp:{id}@{}", channel.as_str()),
            Self::Plugin {
                id,
                version,
                channel,
            } => {
                format!("plugin:{id}@{version}@{}", channel.as_str())
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct UpdatePackageInfo {
    pub version: String,
    /// Empty only for a host app's store-only version signal.
    pub url: String,
    /// Empty only when that store signal has no downloadable archive.
    pub checksum_sha256: String,
    pub size: Option<u64>,
    pub release_notes: Option<Vec<String>>,
    /// The lxapp's `minRuntime` as the check-update response reported it; an
    /// early, unsigned hint. The archive's own `lxapp.json` is the gate that counts.
    pub min_runtime: Option<String>,
    pub authentication: Option<UpdateAuthentication>,
}

impl UpdatePackageInfo {
    /// Whether this package should replace what is already installed.
    ///
    /// Versions never go down: only a strictly higher semantic version
    /// installs, in every service env. On the `draft` channel alone, the same
    /// version also installs when `checksum_sha256` differs; an install with
    /// no stored checksum counts as different.
    pub fn should_replace(
        &self,
        channel: Channel,
        installed_version: Option<&str>,
        installed_checksum: Option<&str>,
    ) -> bool {
        let Ok(candidate) = Version::parse(&self.version) else {
            return false;
        };
        let Some(installed) = installed_version else {
            return true;
        };
        let Ok(installed) = Version::parse(installed.trim()) else {
            return true;
        };
        SemanticVersion::from_version(&candidate).should_replace(
            channel,
            Some(&self.checksum_sha256),
            &SemanticVersion::from_version(&installed),
            installed_checksum,
        )
    }

    /// Whether the install is already exactly this package: same version and,
    /// when the server reports one, the same checksum.
    pub fn matches_installed(
        &self,
        installed_version: Option<&str>,
        installed_checksum: Option<&str>,
    ) -> bool {
        installed_version.map(str::trim) == Some(self.version.trim())
            && !checksum_differs(Some(&self.checksum_sha256), installed_checksum)
    }

    pub fn min_runtime_trimmed(&self) -> Option<&str> {
        self.min_runtime
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }

    pub fn ensure_runtime_compatible(
        &self,
        current_runtime_version: &str,
        target_name: &str,
    ) -> Result<(), RuntimeCompatibilityError> {
        match self.min_runtime_trimmed() {
            Some(required) => ensure_runtime_satisfies(
                required,
                current_runtime_version,
                target_name,
                &self.version,
            ),
            None => Ok(()),
        }
    }
}

/// Refuses `target_name@version` when this runtime's major.minor line is below
/// its floor. Patches add no API surface, so they never gate.
pub fn ensure_runtime_satisfies(
    min_runtime: &str,
    current_runtime_version: &str,
    target_name: &str,
    version: &str,
) -> Result<(), RuntimeCompatibilityError> {
    let current = Version::parse(current_runtime_version).map_err(|_| {
        RuntimeCompatibilityError::InvalidCurrentRuntimeVersion {
            runtime_version: current_runtime_version.to_string(),
        }
    })?;
    let required =
        Version::parse(min_runtime).map_err(|_| RuntimeCompatibilityError::InvalidMinRuntime {
            target: target_name.to_string(),
            update_version: version.to_string(),
            runtime_version: min_runtime.to_string(),
        })?;
    if (current.major, current.minor) < (required.major, required.minor) {
        return Err(RuntimeCompatibilityError::RequiresRuntimeUpgrade {
            target: target_name.to_string(),
            update_version: version.to_string(),
            min_runtime: format!("{}.{}", required.major, required.minor),
            current_runtime_version: current.to_string(),
        });
    }
    Ok(())
}

/// Oldest app and plugin target this SDK can read. Independent of the CLI build floor.
pub const OLDEST_READABLE_PACKAGE_LINE: (u32, u32) = (0, 41);

/// Validate the floor written into an app or plugin archive. Server hints are optional.
pub fn ensure_package_line_readable<'a>(
    min_runtime: Option<&'a str>,
    target_name: &str,
    version: &str,
) -> Result<&'a str, UpdateError> {
    let raw = min_runtime.unwrap_or_default().trim();
    let required = Version::parse(raw).map_err(|_| UpdateError::incompatible(format!(
        "{target_name}@{version} needs a valid minRuntime (major.minor.patch) and must be republished"
    )))?;
    let (major, minor) = OLDEST_READABLE_PACKAGE_LINE;
    if (required.major, required.minor) < (major, minor) {
        return Err(UpdateError::incompatible(format!(
            "{target_name}@{version} is built for runtime {}.{}; this runtime reads packages from {major}.{minor} on, so it must be republished",
            required.major, required.minor
        )));
    }
    Ok(raw)
}

// A missing local checksum counts as different. A missing candidate checksum never does.
fn checksum_differs(candidate: Option<&str>, installed: Option<&str>) -> bool {
    candidate
        .and_then(normalize_checksum)
        .is_some_and(|candidate| {
            installed
                .and_then(normalize_checksum)
                .is_none_or(|local| !local.eq_ignore_ascii_case(candidate))
        })
}

fn normalize_checksum(value: &str) -> Option<&str> {
    let value = value.trim();
    if value.is_empty() { None } else { Some(value) }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeCompatibilityError {
    #[error("invalid SDK runtime version '{runtime_version}'")]
    InvalidCurrentRuntimeVersion { runtime_version: String },
    #[error(
        "invalid minRuntime '{runtime_version}' from update metadata for {target}@{update_version}"
    )]
    InvalidMinRuntime {
        target: String,
        update_version: String,
        runtime_version: String,
    },
    #[error(
        "{target} update {update_version} requires runtime >= {min_runtime}, current SDK runtime is {current_runtime_version}; update host app first"
    )]
    RequiresRuntimeUpgrade {
        target: String,
        update_version: String,
        min_runtime: String,
        current_runtime_version: String,
    },
}

/// Update contract shared by app and lxapp update implementations.
pub trait UpdateProvider: Send + Sync + 'static {
    /// Returns `Some(package)` when an update package exists and `None` when the target
    /// is already up to date or no matching package is available.
    fn check_update<'a>(
        &'a self,
        target: UpdateTarget,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, ProviderError>>;
}

// Keep the request and stage in order, including republished drafts with
// identical versions. Unrelated targets can still download concurrently.
#[doc(hidden)]
pub fn package_update_lock(scope: String) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    use std::{
        collections::HashMap,
        sync::{Arc, LazyLock, Mutex, Weak},
    };
    type Locks = HashMap<String, Weak<tokio::sync::Mutex<()>>>;
    static REQUESTS: LazyLock<Mutex<Locks>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut locks = REQUESTS.lock().unwrap_or_else(|e| e.into_inner());
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(&scope).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(tokio::sync::Mutex::new(()));
    locks.insert(scope, Arc::downgrade(&lock));
    lock
}

#[cfg(test)]
mod tests {
    use super::{
        Channel, RuntimeCompatibilityError, UpdatePackageInfo, UpdateTarget, Version,
        ensure_runtime_satisfies,
    };

    #[test]
    fn runtime_floor_compares_major_minor_only() {
        let check =
            |required, current| ensure_runtime_satisfies(required, current, "demo", "1.0.0");
        assert!(check("0.17.0", "0.17.0").is_ok());
        assert!(check("0.17.0", "0.17.3").is_ok());
        assert!(check("0.17.3", "0.17.0").is_ok());
        assert!(check("0.17.0", "1.0.0").is_ok());
        assert!(matches!(
            check("0.18.0", "0.17.9"),
            Err(RuntimeCompatibilityError::RequiresRuntimeUpgrade { .. })
        ));
        assert!(check("1.0.0", "0.99.0").is_err());
        assert!(matches!(
            check("seventeen", "0.17.0"),
            Err(RuntimeCompatibilityError::InvalidMinRuntime { .. })
        ));
    }

    fn package(version: &str, checksum: &str) -> UpdatePackageInfo {
        UpdatePackageInfo {
            version: version.to_string(),
            url: "https://example.test/pkg".to_string(),
            checksum_sha256: checksum.to_string(),
            size: None,
            release_notes: None,
            min_runtime: None,
            authentication: None,
        }
    }

    #[test]
    fn channel_parse_accepts_release_and_draft_only() {
        assert_eq!(Channel::parse("release").unwrap(), Channel::Release);
        assert_eq!(Channel::parse("draft").unwrap(), Channel::Draft);
        assert!(Channel::parse("preview").is_err());
        assert!(Channel::parse("developer").is_err());
    }

    #[test]
    fn version_parse_accepts_full_semver_only() {
        assert!(Version::parse("1.2.3").is_ok());
        assert!(Version::parse("1").is_err());
        assert!(Version::parse("1.2").is_err());
        for bad in ["01.2.3", "1.+2.3", "1.2.4294967296", "1.2.3-rc.1"] {
            assert!(Version::parse(bad).is_err());
            assert!(!package(bad, "a").should_replace(Channel::Release, None, None));
        }
        assert!(Version::parse("1.2.3.4").is_err());
    }

    #[test]
    fn only_a_newer_version_installs_without_republish() {
        let pkg = package("1.0.0", "aaa");
        assert!(pkg.should_replace(Channel::Release, None, None));
        assert!(pkg.should_replace(Channel::Release, Some("0.9.0"), Some("aaa")));
        assert!(!pkg.should_replace(Channel::Release, Some("1.0.0"), Some("bbb")));
        assert!(!pkg.should_replace(Channel::Release, Some("1.0.1"), Some("aaa")));
        // Numeric, not lexical: 1.10.0 is newer than 1.9.0.
        assert!(package("1.10.0", "aaa").should_replace(Channel::Release, Some("1.9.0"), None));
    }

    #[test]
    fn republish_installs_the_same_version_only_when_its_checksum_differs() {
        let pkg = package("1.0.0", "bbb");
        assert!(pkg.should_replace(Channel::Draft, Some("0.9.0"), Some("bbb")));
        assert!(pkg.should_replace(Channel::Draft, Some("1.0.0"), Some("aaa")));
        assert!(!pkg.should_replace(Channel::Draft, Some("1.0.0"), Some("BBB")));
        assert!(pkg.should_replace(Channel::Draft, Some("1.0.0"), None));
        assert!(!package("1.0.0", "").should_replace(Channel::Draft, Some("1.0.0"), None));
    }

    #[test]
    fn an_older_version_never_installs() {
        let pkg = package("1.0.0", "bbb");
        for channel in [Channel::Release, Channel::Draft] {
            assert!(!pkg.should_replace(channel, Some("1.1.0"), Some("aaa")));
            assert!(!pkg.should_replace(channel, Some("1.1.0"), None));
        }
    }

    #[test]
    fn only_draft_compares_checksums() {
        let pkg = package("1.0.0", "bbb");
        assert!(pkg.should_replace(Channel::Draft, Some("1.0.0"), Some("aaa")));
        assert!(!pkg.should_replace(Channel::Release, Some("1.0.0"), Some("aaa")));
    }

    #[test]
    fn an_exact_open_matches_only_the_same_package() {
        let pkg = package("1.0.0", "bbb");
        assert!(pkg.matches_installed(Some("1.0.0"), Some("BBB")));
        assert!(!pkg.matches_installed(Some("1.0.0"), Some("aaa")));
        assert!(!pkg.matches_installed(Some("1.0.0"), None));
        assert!(!pkg.matches_installed(Some("1.2.0"), Some("bbb")));
        assert!(!pkg.matches_installed(None, None));
        assert!(package("1.0.0", "").matches_installed(Some("1.0.0"), None));
    }

    #[test]
    fn unreadable_versions_never_downgrade() {
        for channel in [Channel::Release, Channel::Draft] {
            assert!(!package("latest", "bbb").should_replace(channel, Some("1.0.0"), Some("aaa")));
            assert!(package("1.0.0", "bbb").should_replace(channel, Some("bundled"), Some("aaa")));
        }
    }

    #[test]
    fn plugin_target_carries_the_requested_channel() {
        let target = UpdateTarget::plugin("plug", "1.0.0", Channel::Draft);
        assert_eq!(target.scope_key(), "plugin:plug@1.0.0@draft");
    }

    #[test]
    fn plugin_version_req_accepts_only_exact_and_caret_semver() {
        use super::PluginVersionReq;

        let exact = PluginVersionReq::parse("1.2.0").unwrap();
        assert!(!exact.allows_auto_update());
        assert_eq!(exact.exact_version().as_deref(), Some("1.2.0"));
        assert!(exact.matches(&Version::parse("1.2.0").unwrap()));
        assert!(!exact.matches(&Version::parse("1.2.1").unwrap()));

        let caret = PluginVersionReq::parse("^1.2.0").unwrap();
        assert!(caret.allows_auto_update());
        assert_eq!(caret.exact_version(), None);
        assert!(!caret.matches(&Version::parse("1.1.9").unwrap()));
        assert!(caret.matches(&Version::parse("1.2.0").unwrap()));
        assert!(caret.matches(&Version::parse("1.9.4").unwrap()));
        assert!(!caret.matches(&Version::parse("2.0.0").unwrap()));

        let zero_minor = PluginVersionReq::parse("^0.2.1").unwrap();
        assert!(!zero_minor.matches(&Version::parse("0.2.0").unwrap()));
        assert!(zero_minor.matches(&Version::parse("0.2.5").unwrap()));
        assert!(!zero_minor.matches(&Version::parse("0.3.0").unwrap()));

        let patch = PluginVersionReq::parse("^0.0.7").unwrap();
        assert!(patch.matches(&Version::parse("0.0.7").unwrap()));
        assert!(!patch.matches(&Version::parse("0.0.8").unwrap()));

        for rejected in [
            "",
            "~1.2.0",
            ">=1.2.0",
            "1.2",
            "^1.2",
            "*",
            "1.x",
            "^1.2.0 <2.0.0",
        ] {
            assert!(
                PluginVersionReq::parse(rejected).is_err(),
                "expected {rejected:?} to fail"
            );
        }
    }

    #[test]
    fn a_package_below_the_readable_line_is_incompatible() {
        let (major, minor) = super::OLDEST_READABLE_PACKAGE_LINE;
        let current = format!("{major}.{minor}.0");
        let older = format!("{major}.{}.9", minor - 1);
        let error = super::ensure_package_line_readable(Some(&older), "muke", "2.0.0").unwrap_err();
        assert!(
            matches!(error, super::UpdateError::Incompatible(_)),
            "{error:?}"
        );
        let error: lingxia_error::Error = error.into();
        assert_eq!(error.reason(), Some(super::APP_INCOMPATIBLE_REASON));
        assert!(super::ensure_package_line_readable(Some(&current), "muke", "2.0.0").is_ok());
        for floor in [None, Some(""), Some("0.41"), Some("invalid")] {
            assert!(matches!(
                super::ensure_package_line_readable(floor, "muke", "2.0.0"),
                Err(super::UpdateError::Incompatible(_))
            ));
        }
    }
}
