//! Wi-Fi control and scanning APIs for native Rust code.
//!
//! One-shot operations are async functions. A Wi-Fi state listener is an RAII
//! [`Subscription`]; dropping the handle unregisters the listener.
//!
//! # Example
//!
//! ```ignore
//! use lingxia::wifi;
//!
//! wifi::start().await?;
//! let networks = wifi::scan().await?;
//! let _sub = wifi::subscribe(|info| log::info!("wifi: {}", info.ssid))?;
//! ```

use lingxia_platform::subscription::TaskGuard;
use lingxia_platform::traits::connectivity::{Connectivity, WifiReport};
pub use lingxia_platform::traits::wifi::WifiInfo;
use serde::Deserialize;

/// Connection request for [`connect`].
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectRequest {
    pub ssid: String,
    #[serde(default)]
    pub password: Option<String>,
}

impl ConnectRequest {
    /// Creates a request to connect to `ssid`.
    pub fn new(ssid: impl Into<String>) -> Self {
        Self {
            ssid: ssid.into(),
            password: None,
        }
    }

    /// Sets the network password.
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(password.into());
        self
    }
}

fn wifi_info(
    report: WifiReport,
    default_signal_strength: u8,
    default_secure: bool,
) -> crate::Result<WifiInfo> {
    let ssid = report
        .ssid
        .ok_or_else(|| crate::Error::internal("wifi info: the platform reported no ssid"))?;
    Ok(WifiInfo {
        ssid,
        bssid: report.bssid,
        secure: report.secure.unwrap_or(default_secure),
        signal_strength: report
            .signal_strength
            .map_or(default_signal_strength, |v| v.min(100) as u8),
        frequency: report.frequency.map(|v| v as u32),
    })
}

/// Initializes the platform Wi-Fi module.
pub async fn start() -> crate::Result<()> {
    crate::runtime::platform()?.start_wifi().await
}

/// Scans for nearby Wi-Fi access points.
pub async fn scan() -> crate::Result<Vec<WifiInfo>> {
    let reports = crate::runtime::platform()?.scan_wifi().await?;
    reports
        .into_iter()
        .map(|report| wifi_info(report, 0, false))
        .collect()
}

/// Returns the currently connected access point.
pub async fn connected() -> crate::Result<WifiInfo> {
    let report = crate::runtime::platform()?.connected_wifi().await?;
    wifi_info(report, 100, true)
}

/// Connects to the access point described by `req`.
pub async fn connect(req: ConnectRequest) -> crate::Result<()> {
    crate::runtime::platform()?
        .connect_wifi(&req.ssid, req.password.as_deref())
        .await
}

/// RAII handle for a registered Wi-Fi state subscription; dropping it
/// unregisters the platform listener.
#[must_use = "drop the subscription to stop receiving events"]
pub struct Subscription {
    _task: TaskGuard,
}

/// Subscribes to Wi-Fi connection-state changes. `handler` runs with the
/// decoded [`WifiInfo`] each time the platform reports a transition. Hold the
/// returned [`Subscription`] for as long as you want the callback active;
/// dropping it unregisters automatically.
pub fn subscribe<F>(handler: F) -> crate::Result<Subscription>
where
    F: Fn(WifiInfo) + Send + Sync + 'static,
{
    let changes = crate::runtime::platform()?.watch_wifi()?;
    let task = changes.for_each(move |report| match wifi_info(report, 0, false) {
        Ok(info) => handler(info),
        Err(err) => log::warn!("wifi state payload decode failed: {err}"),
    });
    Ok(Subscription { _task: task })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(ssid: &str) -> WifiReport {
        WifiReport {
            ssid: Some(ssid.into()),
            ..Default::default()
        }
    }

    #[test]
    fn scan_entries_keep_reported_fields_and_clamp_signal() {
        let info = wifi_info(
            WifiReport {
                bssid: Some("aa:bb:cc:dd:ee:ff".into()),
                secure: Some(true),
                signal_strength: Some(120),
                frequency: Some(2412),
                ..report("Office")
            },
            0,
            false,
        )
        .unwrap();
        assert_eq!(info.ssid, "Office");
        assert_eq!(info.bssid.as_deref(), Some("aa:bb:cc:dd:ee:ff"));
        assert!(info.secure);
        assert_eq!(info.signal_strength, 100);
        assert_eq!(info.frequency, Some(2412));
        assert!(wifi_info(WifiReport::default(), 0, false).is_err());
    }

    #[test]
    fn connected_wifi_defaults_only_when_fields_are_missing() {
        let missing = wifi_info(report("Home"), 100, true).unwrap();
        assert!(missing.secure);
        assert_eq!(missing.signal_strength, 100);

        let explicit = wifi_info(
            WifiReport {
                secure: Some(false),
                signal_strength: Some(0),
                ..report("Open")
            },
            100,
            true,
        )
        .unwrap();
        assert!(!explicit.secure);
        assert_eq!(explicit.signal_strength, 0);
    }
}
