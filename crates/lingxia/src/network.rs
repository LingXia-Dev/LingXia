//! Network status and change subscriptions for native Rust code.
//!
//! The platform reports network state as JSON payloads. This module exposes
//! typed Rust structs and RAII subscriptions.
//!
//! # Example
//!
//! ```ignore
//! use lingxia::network::{self, NetworkKind};
//!
//! let info = network::current().await?;
//! if info.kind != NetworkKind::Wifi {
//!     // ...
//! }
//!
//! let _subscription = network::subscribe(|info| {
//!     log::info!("network changed: {:?}", info);
//! })?;
//! ```

use lingxia_platform::subscription::TaskGuard;
use lingxia_platform::traits::connectivity::{Connectivity, NetworkStatus};
use serde::{Deserialize, Serialize};

/// Connection state plus IP addresses, as observed by the platform. A field
/// the platform left out takes its default.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInfo {
    #[serde(default)]
    pub is_connected: bool,
    #[serde(default, rename = "networkType")]
    pub kind: NetworkKind,
    #[serde(default)]
    pub ipv4: Vec<String>,
    #[serde(default)]
    pub ipv6: Vec<String>,
}

/// Connection technology. The platform reports a free-form lowercase
/// string (`"wifi"`, `"4g"`, …); this enum gives callers a typed match.
/// Any value the platform reports outside the known set — including the
/// legacy `"cellular"` — folds into [`NetworkKind::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NetworkKind {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "wifi")]
    Wifi,
    #[serde(rename = "ethernet")]
    Ethernet,
    #[serde(rename = "2g")]
    Cellular2G,
    #[serde(rename = "3g")]
    Cellular3G,
    #[serde(rename = "4g")]
    Cellular4G,
    #[serde(rename = "5g")]
    Cellular5G,
    #[serde(other)]
    #[default]
    Unknown,
}

impl NetworkKind {
    /// True for any `2G`/`3G`/`4G`/`5G` link.
    pub fn is_cellular(self) -> bool {
        matches!(
            self,
            NetworkKind::Cellular2G
                | NetworkKind::Cellular3G
                | NetworkKind::Cellular4G
                | NetworkKind::Cellular5G
        )
    }

    /// True only on Wi-Fi.
    pub fn is_wifi(self) -> bool {
        matches!(self, NetworkKind::Wifi)
    }
}

impl NetworkKind {
    fn from_native(raw: Option<&str>) -> Self {
        match raw {
            Some("none") => Self::None,
            Some("wifi") => Self::Wifi,
            Some("ethernet") => Self::Ethernet,
            Some("2g") => Self::Cellular2G,
            Some("3g") => Self::Cellular3G,
            Some("4g") => Self::Cellular4G,
            Some("5g") => Self::Cellular5G,
            _ => Self::Unknown,
        }
    }
}

impl From<NetworkStatus> for NetworkInfo {
    fn from(status: NetworkStatus) -> Self {
        Self {
            is_connected: status.is_connected.unwrap_or(false),
            kind: NetworkKind::from_native(status.network_type.as_deref()),
            ipv4: status.ipv4,
            ipv6: status.ipv6,
        }
    }
}

/// Fetch the current network state from the host platform.
pub async fn current() -> crate::Result<NetworkInfo> {
    let status = crate::runtime::platform()?
        .network_status()
        .await
        .map_err(|err| crate::Error::internal(format!("get_network_info: {err}")))?;
    Ok(status.into())
}

/// RAII handle for a registered network-change subscription; dropping it
/// removes the platform listener.
#[must_use = "drop the subscription to stop receiving events"]
pub struct Subscription {
    _task: TaskGuard,
}

/// Subscribe to network state changes. `handler` is invoked with the
/// decoded [`NetworkInfo`] on every platform-reported transition. Hold
/// the returned [`Subscription`] for the lifetime you want the callback
/// active; dropping it unregisters automatically.
pub fn subscribe<F>(handler: F) -> crate::Result<Subscription>
where
    F: Fn(NetworkInfo) + Send + Sync + 'static,
{
    let changes = crate::runtime::platform()?.watch_network()?;
    let task = changes.for_each(move |status| handler(status.into()));
    Ok(Subscription { _task: task })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wifi_info() {
        let raw = r#"{"isConnected":true,"networkType":"wifi","ipv4":["192.168.1.10"],"ipv6":[]}"#;
        let info: NetworkInfo = serde_json::from_str(raw).unwrap();
        assert!(info.is_connected);
        assert_eq!(info.kind, NetworkKind::Wifi);
        assert!(info.kind.is_wifi());
        assert!(!info.kind.is_cellular());
    }

    #[test]
    fn parses_cellular_levels() {
        for (raw_kind, expected) in [
            ("2g", NetworkKind::Cellular2G),
            ("3g", NetworkKind::Cellular3G),
            ("4g", NetworkKind::Cellular4G),
            ("5g", NetworkKind::Cellular5G),
        ] {
            let raw =
                format!(r#"{{"isConnected":true,"networkType":"{raw_kind}","ipv4":[],"ipv6":[]}}"#);
            let info: NetworkInfo = serde_json::from_str(&raw).unwrap();
            assert_eq!(info.kind, expected);
            assert!(info.kind.is_cellular());
        }
    }

    #[test]
    fn unknown_kinds_fold_into_unknown_variant() {
        // Legacy "cellular" and any unrecognized string both end up here.
        for raw_kind in ["cellular", "lte", "weirdfuturenet"] {
            let raw =
                format!(r#"{{"isConnected":true,"networkType":"{raw_kind}","ipv4":[],"ipv6":[]}}"#);
            let info: NetworkInfo = serde_json::from_str(&raw).unwrap();
            assert_eq!(info.kind, NetworkKind::Unknown);
        }
    }

    #[test]
    fn tolerates_missing_fields() {
        let raw = r#"{"isConnected":false}"#;
        let info: NetworkInfo = serde_json::from_str(raw).unwrap();
        assert!(!info.is_connected);
        assert_eq!(info.kind, NetworkKind::Unknown);
        assert!(info.ipv4.is_empty());
        assert!(info.ipv6.is_empty());
    }

    #[test]
    fn platform_status_maps_like_the_wire_format() {
        for kind in [
            "none", "wifi", "ethernet", "2g", "3g", "4g", "5g", "cellular", "LTE",
        ] {
            let wire: NetworkInfo =
                serde_json::from_str(&format!(r#"{{"networkType":"{kind}"}}"#)).unwrap();
            let status = NetworkInfo::from(NetworkStatus {
                network_type: Some(kind.to_string()),
                ..Default::default()
            });
            assert_eq!(status, wire, "{kind}");
        }
    }
}
