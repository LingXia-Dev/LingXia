use crate::i18n::{js_error, js_error_from_business_code};
use lingxia_platform::subscription::TaskGuard;
use lingxia_platform::traits::connectivity::{Connectivity, WifiReport};
use lxapp::{LxApp, publish_app_event, register_app_handler, unregister_app_handler_token};
use lxapp::{info, warn};
use rong::{
    FromJSObject, IntoJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, function::Optional,
};
use serde_json::{Value, json};
use std::cell::Cell;

const WIFI_CONNECTED_EVENT: &str = "WifiConnected";

/// The platform Wi-Fi state listener while this context has `onConnected` handlers.
struct WifiListener(Option<TaskGuard>);

fn wifi_listening(ctx: &JSContext) -> bool {
    ctx.get_state::<WifiListener>()
        .is_some_and(|listener| listener.0.is_some())
}

fn normalize_wifi_connected_payload(report: &WifiReport) -> String {
    let ssid = report.ssid.as_deref().unwrap_or("");
    let bssid = report.bssid.as_deref();
    let connected = report.connected.unwrap_or(!ssid.is_empty());
    let secure = report.secure.unwrap_or(connected);
    let signal_strength = report
        .signal_strength
        .map(|v| v.min(100) as u8)
        .unwrap_or(if connected { 100 } else { 0 });
    let state = report.state.as_deref().unwrap_or(if connected {
        "connected"
    } else {
        "disconnected"
    });
    let frequency = report.frequency.map(|v| v as u32);

    // Build normalized payload
    let mut result = json!({
        "ssid": ssid,
        "secure": secure,
        "signalStrength": signal_strength,
        "connected": connected,
        "state": state,
    });

    if let Some(bssid) = bssid {
        result["bssid"] = Value::String(bssid.to_string());
    }
    if let Some(freq) = frequency {
        result["frequency"] = Value::from(freq);
    }

    result.to_string()
}

fn ensure_wifi_connected_callback(ctx: &JSContext) -> JSResult<()> {
    if wifi_listening(ctx) {
        return Ok(());
    }

    let lxapp = LxApp::from_ctx(ctx)?;
    let appid = lxapp.appid.clone();
    let changes = lxapp.platform.watch_wifi().map_err(js_error)?;
    let task = changes.for_each(move |report| {
        info!("WifiConnected native report received: {:?}", report);
        let payload_json = normalize_wifi_connected_payload(&report);
        if !publish_app_event(&appid, WIFI_CONNECTED_EVENT, Some(payload_json)) {
            warn!("WifiConnected publish_app_event failed appid={}", appid);
        }
    });
    info!("WifiConnected listener registered appid={}", lxapp.appid);
    ctx.set_state(WifiListener(Some(task)));
    Ok(())
}

fn clear_wifi_connected_callback(ctx: &JSContext) {
    if wifi_listening(ctx) {
        ctx.set_state(WifiListener(None));
        info!("WifiConnected listener cleared");
    }
}

/// A Wi-Fi network: one a scan found, or the one the device is joined to.
#[derive(Debug, Clone, IntoJSObject)]
pub struct WifiInfo {
    /// Service Set Identifier (network name)
    #[js_name = "ssid"]
    ssid: String,
    /// Basic Service Set Identifier (MAC address)
    #[js_name = "bssid"]
    bssid: Option<String>,
    /// Whether the network is secure (requires password)
    secure: bool,
    /// Signal strength (0-100, higher is better)
    #[js_name = "signalStrength"]
    signal_strength: u8,
    /// Center frequency in MHz (if available)
    #[js_name = "frequency"]
    frequency: Option<u32>,
}

fn wifi_info(report: WifiReport, default_signal: u8, default_secure: bool) -> WifiInfo {
    WifiInfo {
        ssid: report.ssid.unwrap_or_default(),
        bssid: report.bssid,
        secure: report.secure.unwrap_or(default_secure),
        signal_strength: report
            .signal_strength
            .map(|v| v.min(100) as u8)
            .unwrap_or(default_signal),
        frequency: report.frequency.map(|v| v as u32),
    }
}

/// WiFi connection options from JavaScript
#[derive(FromJSObject)]
#[ts_skip]
struct JSConnectWifiOptions {
    /// SSID of the network to connect to
    #[js_name = "ssid"]
    ssid: String,
    /// Network password (omit for open networks)
    password: Option<String>,
    signal: Option<JSObject>,
}

#[derive(Clone, Copy, Default)]
struct WifiStarted(bool);

/// Natives refuse every Wi-Fi call before their module starts; start it on first use.
async fn ensure_wifi_started(ctx: &JSContext) -> JSResult<()> {
    if ctx.get_state::<WifiStarted>().is_some_and(|s| s.0) {
        return Ok(());
    }
    let lxapp = LxApp::from_ctx(ctx)?;
    let wifi_enabled = lxapp.platform.wifi_enabled().map_err(js_error)?;
    if !wifi_enabled {
        return Err(js_error_from_business_code(12009));
    }
    lxapp.platform.start_wifi().await.map_err(js_error)?;
    ctx.set_state(WifiStarted(true));
    Ok(())
}

/// Asks the system to join a network. Resolves `{ status: 'ok' }` once the request is
/// submitted, not when the device has joined: `onChange` reports that. Resolves
/// `{ status: 'canceled' }` when the person declines or leaves the system prompt unanswered.
///
/// @throws {E_ABORT} `signal` was aborted.
/// @throws {E_INVALID_STATE} Wi-Fi is off.
/// @throws {E_NOT_FOUND} No network in range has that `ssid`.
/// @throws {E_PERMISSION_DENIED} The lxapp may not manage Wi-Fi: `reason` `'wifiPermissionDenied'`.
/// @throws {E_NETWORK} The system refused the request.
/// @throws {E_TIMEOUT} The system did not answer, or `signal` came from `AbortSignal.timeout` and its time ran out.
async fn connect_wifi(ctx: JSContext, options: JSConnectWifiOptions) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let JSConnectWifiOptions {
        ssid,
        password,
        signal,
    } = options;
    let work = async {
        ensure_wifi_started(&ctx).await?;
        match lxapp
            .platform
            .connect_wifi(&ssid, password.as_deref())
            .await
        {
            Ok(()) => crate::dismissal::completed(&ctx),
            Err(error) if lingxia_platform::error::is_user_dismissed(&error) => {
                crate::dismissal::canceled(&ctx)
            }
            Err(error) => Err(js_error(error)),
        }
    };
    crate::task_object::abortable(&ctx, signal, work).await
}

/// Scans and resolves the networks in range. Rejects when Wi-Fi is off.
///
/// @throws {E_ABORT} `signal` was aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_INVALID_STATE} Wi-Fi is off.
/// @throws {E_NETWORK} The scan failed.
async fn get_wifi_list(
    ctx: JSContext,
    options: Optional<crate::task_object::SignalOptions>,
) -> JSResult<Vec<WifiInfo>> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let signal = options.0.and_then(|options| options.signal);
    let work = async {
        ensure_wifi_started(&ctx).await?;
        let reports = lxapp.platform.scan_wifi().await.map_err(js_error)?;
        Ok(reports
            .into_iter()
            .map(|report| wifi_info(report, 0, false))
            .collect())
    };
    crate::task_object::abortable(&ctx, signal, work).await
}

/// The network the device is on now. Rejects when Wi-Fi is off.
///
/// @throws {E_INVALID_STATE} Wi-Fi is off.
/// @throws {E_NETWORK} The system could not report the network.
async fn get_connected_wifi(ctx: JSContext) -> JSResult<WifiInfo> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    ensure_wifi_started(&ctx).await?;
    let report = lxapp.platform.connected_wifi().await.map_err(js_error)?;
    Ok(wifi_info(report, 100, true))
}

/// Calls `callback` each time the device joins or leaves a Wi-Fi network from now on.
/// Returns the unsubscribe fn.
fn on_wifi_change(
    ctx: JSContext,
    callback: JSFunc,
    options: Optional<JSValue>,
) -> JSResult<JSFunc> {
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        info!("wifi.onChange called");
        let callback = crate::callback::reported(&ctx, "lx.network.wifi.onChange", callback)?;
        let token = register_app_handler(&ctx, WIFI_CONNECTED_EVENT, callback)?;
        if let Err(err) = ensure_wifi_connected_callback(&ctx) {
            let _ = unregister_app_handler_token(&ctx, WIFI_CONNECTED_EVENT, token);
            return Err(err);
        }
        let off_ctx = ctx.clone();
        let unsubscribed = Cell::new(false);
        JSFunc::new(&ctx, move || {
            if unsubscribed.get() {
                return;
            }
            info!("wifi.onChange unsubscribe called");
            let remaining = unregister_app_handler_token(&off_ctx, WIFI_CONNECTED_EVENT, token);
            if remaining == 0 {
                clear_wifi_connected_callback(&off_ctx);
            }
            unsubscribed.set(true);
        })
    })
}

/// Initialize WiFi API bindings
pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace WifiApi = crate::namespace::wifi(ctx)?;
        fn connect(
            ts_params = "options: ConnectWifiOptions",
            ts_return = "Promise<ConnectWifiResult>"
        ) = connect_wifi;
        fn list(ts_params = "options?: SignalOptions", ts_return = "Promise<readonly WifiInfo[]>") = get_wifi_list;
        fn current(ts_return = "Promise<WifiInfo>") = get_connected_wifi;
        fn onChange(
            ts_params = "callback: (change: WifiChange) => unknown, options?: SignalOptions",
            ts_return = "() => void"
        ) = on_wifi_change;
    }
}
