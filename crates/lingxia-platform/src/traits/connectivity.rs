//! Network status and Wi-Fi, one trait over each platform's native listeners.

use super::network::NativeNetwork;
use super::wifi::{NativeWifi, WifiConnectRequest, WifiGetConnectedRequest};
use crate::subscription::{Broadcast, Subscription};
use lingxia_error::Error;
use lingxia_messaging::CallbackResult;
use serde_json::Value;
use std::future::Future;

/// One network report, field by field as the platform sent it. Consumers
/// apply their own defaults to what is missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkStatus {
    pub is_connected: Option<bool>,
    pub network_type: Option<String>,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    /// `Some` when the report carried a `wifi` object.
    pub wifi: Option<WifiAddress>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WifiAddress {
    pub ipv4: Option<String>,
}

impl NetworkStatus {
    pub(crate) fn from_native(json: &str) -> Result<Self, Error> {
        let value: Value = serde_json::from_str(json)
            .map_err(|error| Error::internal(format!("network status invalid payload: {error}")))?;
        Ok(Self::from_value(&value))
    }

    fn from_value(value: &Value) -> Self {
        let strings = |key: &str| -> Vec<String> {
            value
                .get(key)
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        Self {
            is_connected: value.get("isConnected").and_then(Value::as_bool),
            network_type: value
                .get("networkType")
                .and_then(Value::as_str)
                .map(str::to_string),
            ipv4: strings("ipv4"),
            ipv6: strings("ipv6"),
            wifi: value
                .get("wifi")
                .and_then(Value::as_object)
                .map(|wifi| WifiAddress {
                    ipv4: wifi.get("ipv4").and_then(Value::as_str).map(str::to_string),
                }),
        }
    }
}

/// One Wi-Fi report (a scan entry, the joined network, or a state change),
/// field by field as the platform sent it; `SSID`/`BSSID` spellings are folded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WifiReport {
    pub ssid: Option<String>,
    pub bssid: Option<String>,
    pub secure: Option<bool>,
    pub signal_strength: Option<u64>,
    pub frequency: Option<u64>,
    pub connected: Option<bool>,
    pub state: Option<String>,
}

impl WifiReport {
    fn from_value(value: &Value) -> Self {
        let text = |a: &str, b: &str| {
            value
                .get(a)
                .or_else(|| value.get(b))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        Self {
            ssid: text("ssid", "SSID"),
            bssid: text("bssid", "BSSID"),
            secure: value.get("secure").and_then(Value::as_bool),
            signal_strength: value.get("signalStrength").and_then(Value::as_u64),
            frequency: value.get("frequency").and_then(Value::as_u64),
            connected: value.get("connected").and_then(Value::as_bool),
            state: value
                .get("state")
                .and_then(Value::as_str)
                .map(str::to_string),
        }
    }

    pub(crate) fn from_native(json: &str) -> Result<Self, Error> {
        let value: Value = serde_json::from_str(json)
            .map_err(|error| Error::internal(format!("Failed to parse WiFi info: {error}")))?;
        Ok(Self::from_value(&value))
    }

    pub(crate) fn list_from_native(json: &str) -> Result<Vec<Self>, Error> {
        let value: Value = serde_json::from_str(json)
            .map_err(|error| Error::internal(format!("Failed to parse WiFi list: {error}")))?;
        let items = value
            .as_array()
            .ok_or_else(|| Error::internal("WiFi list is not an array"))?;
        Ok(items.iter().map(Self::from_value).collect())
    }
}

pub trait Connectivity: Send + Sync + 'static {
    fn network_status(&self) -> impl Future<Output = Result<NetworkStatus, Error>> + Send;
    /// Network changes; the first value is the current status where the
    /// platform reports one on subscribe.
    fn watch_network(&self) -> Result<Subscription<NetworkStatus>, Error>;

    fn wifi_enabled(&self) -> Result<bool, Error>;
    /// Natives refuse the other Wi-Fi calls until this has run once.
    fn start_wifi(&self) -> impl Future<Output = Result<(), Error>> + Send;
    fn connect_wifi(
        &self,
        ssid: &str,
        password: Option<&str>,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    fn scan_wifi(&self) -> impl Future<Output = Result<Vec<WifiReport>, Error>> + Send;
    fn connected_wifi(&self) -> impl Future<Output = Result<WifiReport, Error>> + Send;
    /// Wi-Fi connection changes; the first value is the current state where
    /// the platform reports one on subscribe.
    fn watch_wifi(&self) -> Result<Subscription<WifiReport>, Error>;
}

static NETWORK: Broadcast<NetworkStatus> = Broadcast::new();
static WIFI: Broadcast<WifiReport> = Broadcast::new();

fn network_report(result: CallbackResult) -> Option<NetworkStatus> {
    let CallbackResult::Success(json) = result else {
        return None;
    };
    match NetworkStatus::from_native(&json) {
        Ok(status) => Some(status),
        Err(error) => {
            log::warn!("{error}");
            None
        }
    }
}

fn wifi_report(result: CallbackResult) -> Option<WifiReport> {
    let CallbackResult::Success(json) = result else {
        return None;
    };
    match WifiReport::from_native(&json) {
        Ok(report) => Some(report),
        Err(error) => {
            log::warn!("{error}");
            None
        }
    }
}

/// The codes a platform reports when the person left the join prompt unanswered or declined it.
const WIFI_PROMPT_DECLINED: [u32; 2] = [12007, 12008];

/// A Wi-Fi native call: a numeric code is that business error, a declined join prompt the
/// person's dismissal, and a callback that never answers is a timeout.
async fn wifi_call(
    operation: &str,
    init: impl FnOnce(u64) -> Result<(), Error>,
) -> Result<String, Error> {
    let (callback_id, receiver) = lingxia_messaging::get_callback();
    if let Err(error) = init(callback_id) {
        lingxia_messaging::remove_callback(callback_id);
        return Err(error);
    }
    match receiver.await {
        Ok(CallbackResult::Success(data)) => Ok(data),
        Ok(CallbackResult::Error(code)) if WIFI_PROMPT_DECLINED.contains(&code) => {
            Err(Error::business(2000, "wifi join prompt declined"))
        }
        Ok(CallbackResult::Error(code)) => Err(Error::business(code, "wifi call failed")),
        Err(_) => Err(Error::timeout(format!("{operation} callback timed out"))),
    }
}

impl<P: NativeNetwork + NativeWifi> Connectivity for P {
    async fn network_status(&self) -> Result<NetworkStatus, Error> {
        let json = self.get_network_info().await?;
        NetworkStatus::from_native(&json)
    }

    fn watch_network(&self) -> Result<Subscription<NetworkStatus>, Error> {
        NETWORK.subscribe(
            network_report,
            |callback_id| self.add_network_change_listener(callback_id),
            <P as NativeNetwork>::remove_network_change_listener,
        )
    }

    fn wifi_enabled(&self) -> Result<bool, Error> {
        self.is_wifi_enabled()
    }

    async fn start_wifi(&self) -> Result<(), Error> {
        wifi_call("start WiFi", |id| NativeWifi::start_wifi(self, id))
            .await
            .map(drop)
    }

    async fn connect_wifi(&self, ssid: &str, password: Option<&str>) -> Result<(), Error> {
        let (ssid, password) = (ssid.to_string(), password.map(str::to_string));
        wifi_call("connect WiFi", |callback_id| {
            NativeWifi::connect_wifi(
                self,
                WifiConnectRequest {
                    ssid,
                    password,
                    callback_id,
                },
            )
        })
        .await
        .map(drop)
    }

    async fn scan_wifi(&self) -> Result<Vec<WifiReport>, Error> {
        let json = wifi_call("get WiFi list", |id| self.get_wifi_list(id)).await?;
        WifiReport::list_from_native(&json)
    }

    async fn connected_wifi(&self) -> Result<WifiReport, Error> {
        let json = wifi_call("get connected WiFi", |callback_id| {
            self.get_connected_wifi(WifiGetConnectedRequest { callback_id })
        })
        .await?;
        WifiReport::from_native(&json)
    }

    fn watch_wifi(&self) -> Result<Subscription<WifiReport>, Error> {
        WIFI.subscribe(
            wifi_report,
            |callback_id| self.add_wifi_state_listener(callback_id),
            <P as NativeWifi>::remove_wifi_state_listener,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_keep_what_the_platform_sent() {
        let status = NetworkStatus::from_native(
            r#"{"networkType":"wifi","ipv4":["10.0.0.2",3],"wifi":{"ipv4":"10.0.0.2"}}"#,
        )
        .unwrap();
        assert_eq!(status.is_connected, None);
        assert_eq!(status.network_type.as_deref(), Some("wifi"));
        assert_eq!(status.ipv4, vec!["10.0.0.2".to_string()]);
        assert_eq!(status.wifi.unwrap().ipv4.as_deref(), Some("10.0.0.2"));

        let report =
            WifiReport::from_native(r#"{"SSID":"Cafe","signalStrength":120,"connected":true}"#)
                .unwrap();
        assert_eq!(report.ssid.as_deref(), Some("Cafe"));
        assert_eq!(report.signal_strength, Some(120));
        assert_eq!(report.connected, Some(true));
        assert!(WifiReport::list_from_native("{}").is_err());
    }
}
