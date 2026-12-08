use lingxia_platform::subscription::TaskGuard;
use lingxia_platform::traits::connectivity::{Connectivity, NetworkStatus};
use lxapp::{
    LxApp, info, publish_app_event, register_app_handler, unregister_app_handler_token, warn,
};
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, function::Optional};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const NETWORK_CHANGE_EVENT: &str = "NetworkChange";

/// The latest connectivity the platform reported to this Logic context, kept
/// so `lx.network.status.get()` answers without a native round trip.
struct NetworkState {
    latest: Arc<Mutex<Option<JSNetworkInfoResult>>>,
    _listener: Option<NetworkListener>,
}

/// The platform connectivity listener, removed with the context that owns it.
struct NetworkListener {
    _task: TaskGuard,
}

#[derive(Debug, Clone)]
struct JSWifiNetworkInfo {
    ipv4: Option<String>,
}

#[derive(Debug, Clone)]
struct JSNetworkInfoResult {
    is_connected: bool,
    network_type: String,
    ipv4: Option<String>,
    ipv6: Option<String>,
    wifi: Option<JSWifiNetworkInfo>,
}

fn network_info_to_js(ctx: &JSContext, info: &JSNetworkInfoResult) -> JSResult<JSObject> {
    let obj = JSObject::new(ctx);
    obj.set("connected", info.is_connected)?;
    obj.set("networkType", info.network_type.clone())?;
    for (key, address) in [("ipv4", &info.ipv4), ("ipv6", &info.ipv6)] {
        match address {
            Some(address) => obj.set(key, address.clone())?,
            None => obj.set(key, JSValue::null(ctx))?,
        };
    }
    match &info.wifi {
        Some(w) => {
            let wifi_obj = JSObject::new(ctx);
            match &w.ipv4 {
                Some(ip) => {
                    wifi_obj.set("ipv4", ip.clone())?;
                }
                None => {
                    wifi_obj.set("ipv4", JSValue::null(ctx))?;
                }
            }
            obj.set("wifi", wifi_obj)?;
        }
        None => {
            obj.set("wifi", JSValue::null(ctx))?;
        }
    }
    Ok(obj)
}

fn normalize_network_type(raw: Option<&str>) -> &'static str {
    let Some(value) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "unknown";
    };
    match value.to_ascii_lowercase().as_str() {
        "wifi" => "wifi",
        "2g" => "2g",
        "3g" => "3g",
        "4g" => "4g",
        "5g" => "5g",
        "ethernet" => "ethernet",
        "none" => "none",
        // Legacy value from older native implementations.
        "cellular" | "unknown" => "unknown",
        _ => "unknown",
    }
}

fn normalize_primary_ipv4(values: Vec<String>) -> Option<String> {
    let mut normalized = BTreeSet::new();
    for value in values {
        let trimmed = value.trim();
        if let Ok(ip) = trimmed.parse::<Ipv4Addr>()
            && !ip.is_loopback()
            && !ip.is_unspecified()
        {
            normalized.insert(ip.to_string());
        }
    }
    normalized.into_iter().next()
}

fn normalize_primary_ipv6(values: Vec<String>) -> Option<String> {
    let mut normalized = BTreeSet::new();
    for value in values {
        let trimmed = value.trim();
        if let Ok(ip) = trimmed.parse::<Ipv6Addr>()
            && !ip.is_loopback()
            && !ip.is_unspecified()
            && !ip.is_multicast()
            && !ip.is_unicast_link_local()
        {
            normalized.insert(ip.to_string());
        }
    }
    normalized.into_iter().next()
}

fn normalize_wifi_info(status: &NetworkStatus) -> Option<JSWifiNetworkInfo> {
    let wifi = status.wifi.as_ref()?;
    let ipv4 = wifi
        .ipv4
        .as_deref()
        .and_then(|raw| raw.trim().parse::<Ipv4Addr>().ok())
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .map(|ip| ip.to_string());
    Some(JSWifiNetworkInfo { ipv4 })
}

fn normalize_network_info(status: &NetworkStatus) -> JSNetworkInfoResult {
    let mut network_type = normalize_network_type(status.network_type.as_deref()).to_string();
    let is_connected = status.is_connected.unwrap_or(network_type != "none");
    let mut ipv4 = normalize_primary_ipv4(status.ipv4.clone());
    let mut ipv6 = normalize_primary_ipv6(status.ipv6.clone());
    let wifi = normalize_wifi_info(status);

    if !is_connected {
        network_type = "none".to_string();
        ipv4 = None;
        ipv6 = None;
    }

    JSNetworkInfoResult {
        is_connected,
        network_type,
        ipv4,
        ipv6,
        wifi,
    }
}

fn network_info_to_json(info: &JSNetworkInfoResult) -> String {
    json!({
        "connected": info.is_connected,
        "networkType": info.network_type,
        "ipv4": info.ipv4,
        "ipv6": info.ipv6,
        "wifi": info.wifi.as_ref().map(|w| json!({ "ipv4": w.ipv4 })),
    })
    .to_string()
}

/// What `get()` answers before the platform's first report: not known to be
/// connected, and `'unknown'` rather than `'none'`, which means offline.
fn not_yet_reported() -> JSNetworkInfoResult {
    JSNetworkInfoResult {
        is_connected: false,
        network_type: "unknown".to_string(),
        ipv4: None,
        ipv6: None,
        wifi: None,
    }
}

fn latest_network_info(ctx: &JSContext) -> JSNetworkInfoResult {
    ctx.get_state::<NetworkState>()
        .and_then(|state| state.latest.lock().ok().and_then(|latest| latest.clone()))
        .unwrap_or_else(not_yet_reported)
}

/// Subscribes this context to the platform's connectivity reports once, and
/// seeds the cache with one read. A host without the listener leaves `get()`
/// at its not-yet-reported value instead of failing Logic startup.
fn start_network_cache(ctx: &JSContext) {
    let latest = Arc::new(Mutex::new(None));
    let listener = match LxApp::from_ctx(ctx) {
        Ok(lxapp) => {
            let listener = add_listener(&lxapp, latest.clone());
            seed(ctx, &lxapp, latest.clone());
            listener
        }
        Err(err) => {
            warn!("lx.network.status has no lxapp to follow: {err}");
            None
        }
    };
    ctx.set_state(NetworkState {
        latest,
        _listener: listener,
    });
}

fn add_listener(
    lxapp: &Arc<LxApp>,
    latest: Arc<Mutex<Option<JSNetworkInfoResult>>>,
) -> Option<NetworkListener> {
    let appid = lxapp.appid.clone();
    let changes = match lxapp.platform.watch_network() {
        Ok(changes) => changes,
        Err(err) => {
            warn!("lx.network.status cannot follow connectivity: {err}");
            return None;
        }
    };
    let task = changes.for_each(move |status| {
        let info = normalize_network_info(&status);
        let payload_json = network_info_to_json(&info);
        if let Ok(mut latest) = latest.lock() {
            *latest = Some(info);
        }
        if !publish_app_event(&appid, NETWORK_CHANGE_EVENT, Some(payload_json)) {
            warn!("NetworkChange publish_app_event failed appid={}", appid);
        }
    });
    info!("NetworkChange listener registered appid={}", lxapp.appid);
    Some(NetworkListener { _task: task })
}

/// One read for the value before the first change; dropped if a report beat it.
fn seed(ctx: &JSContext, lxapp: &Arc<LxApp>, latest: Arc<Mutex<Option<JSNetworkInfoResult>>>) {
    let lxapp = lxapp.clone();
    ctx.spawn_task(async move {
        let info = match lxapp.platform.network_status().await {
            Ok(status) => normalize_network_info(&status),
            Err(err) => {
                warn!("lx.network.status could not read the current status: {err}");
                return;
            }
        };
        let payload_json = network_info_to_json(&info);
        {
            let Ok(mut latest) = latest.lock() else {
                return;
            };
            if latest.is_some() {
                return;
            }
            *latest = Some(info);
        }
        publish_app_event(&lxapp.appid, NETWORK_CHANGE_EVENT, Some(payload_json));
    });
}

/// The connectivity last reported: whether it is up, its type, and addresses.
/// No native round trip; before the first report `networkType` is `'unknown'`.
fn get_network_status(ctx: JSContext) -> JSResult<JSObject> {
    network_info_to_js(&ctx, &latest_network_info(&ctx))
}

fn json_of(value: &JSValue) -> Option<Value> {
    let object = value.clone().to_rust::<JSObject>().ok()?;
    serde_json::from_str(&object.to_json_string().ok()?).ok()
}

/// Delivers the current connectivity before returning, then each change.
fn watch_network_status(
    ctx: JSContext,
    callback: JSFunc,
    options: Optional<JSValue>,
) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.network.status.watch", callback)?;
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let current = latest_network_info(&ctx);
        let delivered: Rc<RefCell<Option<Value>>> = Rc::new(RefCell::new(
            serde_json::from_str(&network_info_to_json(&current)).ok(),
        ));
        let on_change = {
            let delivered = delivered.clone();
            let callback = callback.clone();
            JSFunc::new(&ctx, move |info: JSValue| {
                let next = json_of(&info);
                if next.is_some() && *delivered.borrow() == next {
                    return;
                }
                *delivered.borrow_mut() = next;
                let _ = callback.call::<_, ()>(None, (info,));
            })?
        };
        let token = register_app_handler(&ctx, NETWORK_CHANGE_EVENT, on_change)?;
        let current_js = network_info_to_js(&ctx, &current)?;
        let _ = callback.call::<_, ()>(None, (current_js,));

        let off_ctx = ctx.clone();
        let unsubscribed = Cell::new(false);
        JSFunc::new(&ctx, move || {
            if unsubscribed.replace(true) {
                return;
            }
            unregister_app_handler_token(&off_ctx, NETWORK_CHANGE_EVENT, token);
        })
    })
}

fn status_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let status = JSObject::new(ctx);
    status.set("get", JSFunc::new(ctx, get_network_status)?.name("get")?)?;
    status.set(
        "watch",
        JSFunc::new(ctx, watch_network_status)?.name("watch")?,
    )?;
    Ok(status)
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)?;
    register_network_api(ctx)?;
    start_network_cache(ctx);
    Ok(())
}

rong::js_api! {
    fn register_api(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        const network: "NetworkApi" = crate::namespace::network(ctx)?;
    }
}

rong::js_api! {
    fn register_network_api(ctx) {
        namespace NetworkApi = crate::namespace::network(ctx)?;
        const wifi: "WifiApi" = crate::namespace::wifi(ctx)?;
        const status: "Live<NetworkInfo>" = status_namespace(ctx)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_normalize_as_before() {
        let offline = normalize_network_info(&NetworkStatus {
            network_type: Some("none".into()),
            ipv4: vec!["10.0.0.2".into()],
            ..Default::default()
        });
        assert!(!offline.is_connected);
        assert_eq!(offline.ipv4, None);

        let wifi = normalize_network_info(&NetworkStatus {
            network_type: Some(" WIFI ".into()),
            ipv4: vec!["127.0.0.1".into(), " 10.0.0.2 ".into()],
            wifi: Some(lingxia_platform::traits::connectivity::WifiAddress {
                ipv4: Some("0.0.0.0".into()),
            }),
            ..Default::default()
        });
        assert!(wifi.is_connected);
        assert_eq!(wifi.network_type, "wifi");
        assert_eq!(wifi.ipv4.as_deref(), Some("10.0.0.2"));
        assert_eq!(wifi.wifi.and_then(|w| w.ipv4), None);
    }
}
