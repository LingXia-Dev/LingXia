//! App-side mobile dev-bridge pairing state, secure storage hook, mDNS
//! discovery registry, USB bootstrap injection, and SPAKE2 pairing client.
//!
//! Compiled only when `dev-bridge` is enabled; shipped production hosts carry
//! none of this code.

use lingxia_control_protocol::dev_pairing::{
    PairClient, decrypt_and_verify_pair_grant, format_pairing_code, random_device_id,
    random_pairing_code,
};
use lingxia_control_protocol::dev_session::{DEV_SESSION_PROTOCOL_VERSION, DevSessionMessage};
use lingxia_host_config::{DevPairingConfig, DevPairingStatus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAIRING_FILE_NAME: &str = "dev-pairing.json";

/// Platform-provided secure storage for pairing credentials (iOS Keychain,
/// Android Keystore-encrypted file, HarmonyOS Asset Store).
pub trait PairingStorage: Send + Sync {
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, value: &str) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedCli {
    pub cli_id: String,
    pub cli_key: String,
    pub device_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_addr: Option<String>,
    pub paired_at_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredPairingState {
    pub device_id: String,
    #[serde(default)]
    pub paired_clis: Vec<PairedCli>,
    /// Pre-paired bootstrap tokens already rotated to a deviceToken so they are
    /// never retried from `app.json`.
    #[serde(default)]
    pub consumed_bootstraps: Vec<String>,
}

/// One `_lingxia-dev._tcp` service discovered via native mDNS browsing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredCli {
    pub service_name: String,
    pub cli_id: String,
    pub host_id: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub protocol_version: u32,
    #[serde(default)]
    pub pairing_open: bool,
    pub addrs: Vec<String>,
    pub port: u16,
}

/// Snapshot rendered by the native pairing panel UI (pure native, never exposed to lxapp).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingPanelSnapshot {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    pub device_id: String,
    pub paired_clis: Vec<PairedCliSummary>,
    pub discovered_clis: Vec<DiscoveredCli>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_pin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_expires_in_secs: Option<u64>,
}

struct ActivePinSession {
    id: u64,
    code: String,
    expires_at: Instant,
    status_msg: String,
    cancelled: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedCliSummary {
    pub cli_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_addr: Option<String>,
    pub paired_at_ms: u64,
}

type StatusListener = Arc<dyn Fn(DevPairingStatus) + Send + Sync>;

struct PairingRuntime {
    storage: RwLock<Option<Arc<dyn PairingStorage>>>,
    fallback_dir: RwLock<Option<PathBuf>>,
    state: Mutex<Option<StoredPairingState>>,
    discovered: RwLock<BTreeMap<String, DiscoveredCli>>,
    usb_bootstrap: Mutex<Option<UsbBootstrap>>,
    device_name: RwLock<Option<String>>,
    last_error: RwLock<Option<String>>,
    active_pin: Mutex<Option<ActivePinSession>>,
    next_pin_id: AtomicU64,
    status_listener: RwLock<Option<StatusListener>>,
    wake_lock: Mutex<u64>,
    wake_cv: Condvar,
}

impl PairingRuntime {
    fn new() -> Self {
        Self {
            storage: RwLock::new(None),
            fallback_dir: RwLock::new(None),
            state: Mutex::new(None),
            discovered: RwLock::new(BTreeMap::new()),
            usb_bootstrap: Mutex::new(None),
            device_name: RwLock::new(None),
            last_error: RwLock::new(None),
            active_pin: Mutex::new(None),
            next_pin_id: AtomicU64::new(1),
            status_listener: RwLock::new(None),
            wake_lock: Mutex::new(0),
            wake_cv: Condvar::new(),
        }
    }
}

fn runtime() -> &'static PairingRuntime {
    static RT: OnceLock<PairingRuntime> = OnceLock::new();
    RT.get_or_init(PairingRuntime::new)
}

/// Register the platform's secure credential storage (iOS Keychain, Android
/// Keystore, HarmonyOS Asset Store). Call before starting the dev bridge.
pub fn register_secure_storage(storage: Arc<dyn PairingStorage>) {
    *runtime().storage.write().unwrap_or_else(|e| e.into_inner()) = Some(storage);
    // Clear in-memory cache so the next read loads from secure storage.
    *runtime().state.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Register a fallback directory for file-backed storage when no platform
/// secure storage hook is installed (e.g. unit tests).
pub fn set_fallback_storage_dir(dir: PathBuf) {
    *runtime()
        .fallback_dir
        .write()
        .unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

/// Register a human-readable device name reported to the CLI during auth/pairing
/// (e.g. `UIDevice.current.name`, `Build.MODEL`, `deviceInfo.marketName`).
pub fn set_device_name(name: impl Into<String>) {
    let trimmed = name.into().trim().to_string();
    if !trimmed.is_empty() {
        *runtime()
            .device_name
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(trimmed);
    }
}

pub fn device_name() -> String {
    if let Some(name) = runtime()
        .device_name
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        return name;
    }
    current_platform_name().to_string()
}

pub fn current_platform_name() -> &'static str {
    #[cfg(target_os = "ios")]
    {
        "ios"
    }
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    {
        "harmony"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(not(any(
        target_os = "ios",
        target_os = "android",
        all(target_os = "linux", target_env = "ohos"),
        target_os = "macos",
        target_os = "windows"
    )))]
    {
        "linux"
    }
}

/// Register a callback fired whenever [`DevPairingStatus`] changes so the
/// native overlay badge updates without polling.
pub fn set_status_listener(listener: Arc<dyn Fn(DevPairingStatus) + Send + Sync>) {
    *runtime()
        .status_listener
        .write()
        .unwrap_or_else(|e| e.into_inner()) = Some(listener);
}

pub(crate) fn update_status(status: DevPairingStatus) {
    lingxia_host_config::set_dev_pairing_status(status);
    if let Some(cb) = runtime()
        .status_listener
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        cb(status);
    }
}

pub(crate) fn set_last_error(error: Option<String>) {
    *runtime()
        .last_error
        .write()
        .unwrap_or_else(|e| e.into_inner()) = error;
}

pub(crate) fn notify_bridge() {
    let mut seq = runtime()
        .wake_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *seq = seq.wrapping_add(1);
    runtime().wake_cv.notify_all();
}

pub(crate) fn wait_for_bridge_wake(timeout: Duration) {
    let guard = runtime()
        .wake_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _ = runtime().wake_cv.wait_timeout(guard, timeout);
}

/// Feed a discovered `_lingxia-dev._tcp` service from native mDNS browsing.
pub fn update_discovered_service(service: DiscoveredCli) {
    {
        let mut map = runtime()
            .discovered
            .write()
            .unwrap_or_else(|e| e.into_inner());
        map.insert(service.service_name.clone(), service);
    }
    notify_bridge();
}

/// Remove a vanished `_lingxia-dev._tcp` service.
pub fn remove_discovered_service(service_name: &str) {
    runtime()
        .discovered
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .remove(service_name);
}

pub fn discovered_clis() -> Vec<DiscoveredCli> {
    let host_filter = lingxia_host_config::app_config()
        .and_then(|c| c.dev_pairing.as_ref())
        .and_then(|p| p.host_id.clone());
    runtime()
        .discovered
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .filter(|svc| {
            host_filter
                .as_deref()
                .is_none_or(|h| svc.host_id.is_empty() || svc.host_id == h)
        })
        .cloned()
        .collect()
}

/// A USB launch's one-time token and the key of the CLI it is for.
#[derive(Clone)]
pub(crate) struct UsbBootstrap {
    pub token: String,
    pub cli_id: String,
    pub cli_key: String,
}

/// Inject a one-time USB bootstrap received from an Android Intent extra or HarmonyOS Want
/// parameter (`lxDevBootstrap`), or iOS `LX_DEV_BOOTSTRAP`. One without the CLI's key is
/// refused: any peer could then answer it.
pub fn inject_usb_bootstrap(payload: String) {
    let parsed = lingxia_control_protocol::dev_pairing::parse_usb_bootstrap(&payload).and_then(
        |(token, cli_key)| {
            let cli_id =
                lingxia_control_protocol::dev_pairing::cli_id_from_key_b64(cli_key).ok()?;
            Some(UsbBootstrap {
                token: token.to_string(),
                cli_id,
                cli_key: cli_key.to_string(),
            })
        },
    );
    let Some(bootstrap) = parsed else {
        if !payload.trim().is_empty() {
            log::warn!("Ignored a USB dev bootstrap without a valid CLI key; update `lingxia`");
        }
        return;
    };
    *runtime()
        .usb_bootstrap
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(bootstrap);
    notify_bridge();
}

pub(crate) fn peek_usb_bootstrap() -> Option<UsbBootstrap> {
    runtime()
        .usb_bootstrap
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub(crate) fn clear_usb_bootstrap() {
    *runtime()
        .usb_bootstrap
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
}

/// Load (or initialize with a fresh `device_id`) the persistent pairing state.
pub fn load_state() -> StoredPairingState {
    let mut guard = runtime().state.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cached) = guard.as_ref() {
        return cached.clone();
    }
    let loaded = read_raw_storage()
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<StoredPairingState>(&raw).ok());
    let state = match loaded {
        Some(mut s) => {
            if s.device_id.trim().is_empty() {
                s.device_id = random_device_id();
                let _ = persist_state_locked(&s);
            }
            s
        }
        None => {
            let s = StoredPairingState {
                device_id: random_device_id(),
                paired_clis: Vec::new(),
                consumed_bootstraps: Vec::new(),
            };
            let _ = persist_state_locked(&s);
            s
        }
    };
    *guard = Some(state.clone());
    state
}

pub(crate) fn save_paired_cli(cli: PairedCli, consumed_bootstrap: Option<&str>) {
    let mut guard = runtime().state.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(|| StoredPairingState {
        device_id: random_device_id(),
        paired_clis: Vec::new(),
        consumed_bootstraps: Vec::new(),
    });
    if let Some(existing) = state
        .paired_clis
        .iter_mut()
        .find(|item| item.cli_id == cli.cli_id)
    {
        *existing = cli;
    } else {
        state.paired_clis.push(cli);
    }
    if let Some(bs) = consumed_bootstrap
        && !state.consumed_bootstraps.iter().any(|item| item == bs)
    {
        state.consumed_bootstraps.push(bs.to_string());
    }
    if let Err(err) = persist_state_locked(state) {
        log::warn!("Failed to persist dev pairing state: {err}");
    }
}

pub(crate) fn update_last_addr(cli_id: &str, addr: &str) {
    let mut guard = runtime().state.lock().unwrap_or_else(|e| e.into_inner());
    let Some(state) = guard.as_mut() else {
        return;
    };
    if let Some(existing) = state
        .paired_clis
        .iter_mut()
        .find(|item| item.cli_id == cli_id)
        && existing.last_addr.as_deref() != Some(addr)
    {
        existing.last_addr = Some(addr.to_string());
        let _ = persist_state_locked(state);
    }
}

pub(crate) fn mark_bootstrap_consumed(bootstrap: &str) {
    let mut guard = runtime().state.lock().unwrap_or_else(|e| e.into_inner());
    let state = guard.get_or_insert_with(|| StoredPairingState {
        device_id: random_device_id(),
        paired_clis: Vec::new(),
        consumed_bootstraps: Vec::new(),
    });
    if !state
        .consumed_bootstraps
        .iter()
        .any(|item| item == bootstrap)
    {
        state.consumed_bootstraps.push(bootstrap.to_string());
        let _ = persist_state_locked(state);
    }
}

/// Remove a paired CLI by `cli_id`.
pub fn unpair_cli(cli_id: &str) -> Result<(), String> {
    let mut guard = runtime().state.lock().unwrap_or_else(|e| e.into_inner());
    let Some(state) = guard.as_mut() else {
        return Ok(());
    };
    let before = state.paired_clis.len();
    state.paired_clis.retain(|item| item.cli_id != cli_id);
    if state.paired_clis.len() != before {
        persist_state_locked(state)?;
    }
    let has_any = !state.paired_clis.is_empty();
    drop(guard);
    if !has_any {
        lingxia::dev::set_active_bundle_endpoint(None);
        update_status(DevPairingStatus::Unpaired);
    }
    notify_bridge();
    Ok(())
}

/// `LINGXIA_DEV_HOST`: the `host:port` list a USB launch hands the app.
pub(crate) fn env_dev_hosts() -> Vec<String> {
    std::env::var("LINGXIA_DEV_HOST")
        .map(|raw| parse_dev_hosts(&raw))
        .unwrap_or_default()
}

fn parse_dev_hosts(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| s.contains(':'))
        .map(ToOwned::to_owned)
        .collect()
}

/// The CLI a USB launch's `LX_DEV_BOOTSTRAP` names, read before the bridge injects it.
fn env_bootstrap_cli_id() -> Option<String> {
    let payload = std::env::var("LX_DEV_BOOTSTRAP").ok()?;
    let (_, cli_key) = lingxia_control_protocol::dev_pairing::parse_usb_bootstrap(&payload)?;
    lingxia_control_protocol::dev_pairing::cli_id_from_key_b64(cli_key).ok()
}

/// Where the pre-init prefetch dials and whose token signs it: an address the
/// launch handed over beats a last-known one, which may be another network's.
fn prefetch_target<'a>(
    state: &'a StoredPairingState,
    env_hosts: &[String],
    usb_cli_id: Option<&str>,
) -> Option<(String, &'a PairedCli)> {
    if let Some(host) = env_hosts.first() {
        let cli = usb_cli_id
            .and_then(|id| state.paired_clis.iter().find(|c| c.cli_id == id))
            .or_else(|| state.paired_clis.last());
        if let Some(cli) = cli {
            return Some((host.clone(), cli));
        }
    }
    let cli = state
        .paired_clis
        .iter()
        .rev()
        .find(|c| c.last_addr.as_deref().is_some_and(|a| !a.is_empty()))?;
    Some((cli.last_addr.clone()?, cli))
}

/// Populate `lingxia::dev::set_active_bundle_endpoint` before `prepare_dev_bundles`
/// runs, enabling the 3-second pre-init prefetch on cold start.
pub fn preload_prefetch_endpoint() {
    let state = load_state();
    let usb_cli_id = env_bootstrap_cli_id();
    let Some((addr, cli)) = prefetch_target(&state, &env_dev_hosts(), usb_cli_id.as_deref()) else {
        return;
    };
    lingxia::dev::set_active_bundle_endpoint(Some(lingxia::dev::DevBundleEndpoint {
        base_url: format!("http://{addr}/__lingxia/dev"),
        auth: Some(lingxia::dev::DevBundleAuth {
            device_id: state.device_id.clone(),
            device_token: cli.device_token.clone(),
        }),
    }));
}

/// Whether this host has any pairing credential (paired CLI, unconsumed Path A
/// bootstrap, or USB-injected bootstrap).
pub(crate) fn has_credentials(cfg: &DevPairingConfig, state: &StoredPairingState) -> bool {
    if !state.paired_clis.is_empty() {
        return true;
    }
    if peek_usb_bootstrap().is_some() {
        return true;
    }
    if cfg.has_prepaired_bootstrap()
        && let Some(bs) = cfg.bootstrap.as_deref()
        && !state.consumed_bootstraps.iter().any(|c| c == bs)
    {
        return true;
    }
    false
}

const PIN_SESSION_TTL: Duration = Duration::from_secs(120);

/// Start a phone-displayed 6-digit PIN pairing session (2 min TTL).
/// Watches mDNS for any CLI advertising `pair=1` and returns the formatted
/// 6-digit PIN (`"123 456"`).
pub fn start_pin_session() -> String {
    let cancelled = Arc::new(AtomicBool::new(false));
    let id = runtime().next_pin_id.fetch_add(1, Ordering::Relaxed);
    let code = random_pairing_code();
    let formatted = format_pairing_code(&code);
    let expires_at = Instant::now() + PIN_SESSION_TTL;

    {
        let mut slot = runtime()
            .active_pin
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = slot.take() {
            prev.cancelled.store(true, Ordering::Relaxed);
        }
        *slot = Some(ActivePinSession {
            id,
            code: code.clone(),
            expires_at,
            status_msg: "Searching Wi-Fi…".to_string(),
            cancelled: Arc::clone(&cancelled),
        });
    }
    notify_bridge();

    let _ = std::thread::Builder::new()
        .name("lingxia-dev-pin-pair".to_string())
        .spawn(move || {
            run_pin_session_worker(id, code, expires_at, cancelled);
        });

    formatted
}

/// Cancel any active phone-displayed PIN pairing session.
pub fn cancel_pin_session() {
    let mut slot = runtime()
        .active_pin
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = slot.take() {
        prev.cancelled.store(true, Ordering::Relaxed);
    }
    notify_bridge();
}

fn set_pin_status(id: u64, msg: impl Into<String>) {
    let mut slot = runtime()
        .active_pin
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(active) = slot.as_mut()
        && active.id == id
    {
        active.status_msg = msg.into();
    }
}

fn clear_pin_if_id(id: u64) {
    let mut slot = runtime()
        .active_pin
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|a| a.id == id) {
        *slot = None;
    }
}

/// What `pair_with_pin` fails with when the peer's SPAKE2 confirm shows it does not hold
/// this PIN: a wrong PIN typed in the terminal, or a guess.
const WRONG_PIN: &str = "Wrong PIN";
/// Wrong PINs one code survives, as the CLI allows: each peer that proves nothing is a
/// guess at the code, and a LAN peer could otherwise guess for the whole window.
const MAX_WRONG_PINS: u32 = 3;

fn run_pin_session_worker(id: u64, code: String, expires_at: Instant, cancelled: Arc<AtomicBool>) {
    let mut wrong = 0;
    loop {
        if cancelled.load(Ordering::Relaxed) || Instant::now() >= expires_at {
            clear_pin_if_id(id);
            return;
        }

        let candidates: Vec<(String, String, u16)> = discovered_clis()
            .into_iter()
            .filter(|c| c.pairing_open && !c.addrs.is_empty() && c.port > 0)
            .map(|c| (c.service_name, c.addrs[0].clone(), c.port))
            .collect();

        if candidates.is_empty() {
            set_pin_status(id, "Searching Wi-Fi…");
            wait_for_bridge_wake(Duration::from_millis(500));
            continue;
        }

        let mut any_tried = false;
        for (svc_name, host, port) in candidates {
            if cancelled.load(Ordering::Relaxed) || Instant::now() >= expires_at {
                clear_pin_if_id(id);
                return;
            }
            any_tried = true;
            set_pin_status(id, format!("Found {host} — enter PIN in terminal"));
            match pair_with_pin(&host, port, &code, Some(&cancelled), Some(expires_at)) {
                Ok(_) => {
                    clear_pin_if_id(id);
                    return;
                }
                Err(err) => {
                    if cancelled.load(Ordering::Relaxed) || Instant::now() >= expires_at {
                        clear_pin_if_id(id);
                        return;
                    }
                    if err == WRONG_PIN {
                        wrong += 1;
                        if wrong >= MAX_WRONG_PINS {
                            set_last_error(Some(
                                "Pairing stopped after 3 wrong PINs; start it again".to_string(),
                            ));
                            clear_pin_if_id(id);
                            return;
                        }
                        set_pin_status(id, "Wrong PIN — try again in terminal");
                        std::thread::sleep(Duration::from_millis(300));
                        break;
                    }
                    // Evict stale mDNS cache entries whose TCP port is no longer listening
                    // so dead records from exited CLI sessions never block live ones.
                    if err.contains("failed to connect") || err.contains("Pairing window is closed")
                    {
                        remove_discovered_service(&svc_name);
                    }
                }
            }
        }
        if any_tried {
            set_pin_status(id, "Searching Wi-Fi…");
            wait_for_bridge_wake(Duration::from_millis(600));
        }
    }
}

fn pair_with_pin(
    addr: &str,
    port: u16,
    code: &str,
    cancelled: Option<&AtomicBool>,
    deadline: Option<Instant>,
) -> Result<PairedCli, String> {
    let state = load_state();
    let device_id = state.device_id;
    let host_port = format_host_port(addr, port);
    let ws_url = format!("ws://{host_port}/");

    let (client, spake2_msg) = PairClient::start(code)?;
    let mut ws = crate::bridge::connect_with_timeout(&ws_url)
        .map_err(|err| format!("failed to connect to {host_port}: {err}"))?;

    crate::bridge::send_wire_message(
        &mut ws,
        &DevSessionMessage::PairInit {
            version: DEV_SESSION_PROTOCOL_VERSION,
            device_id: device_id.clone(),
            device_name: device_name(),
            platform: current_platform_name().to_string(),
            spake2_msg,
        },
    )
    .map_err(|err| format!("failed to send PairInit: {err}"))?;

    let challenge = match (cancelled, deadline) {
        (Some(cancel), Some(dl)) => {
            crate::bridge::read_wire_message_cancellable(&mut ws, cancel, dl)
        }
        _ => crate::bridge::read_wire_message(&mut ws),
    }
    .map_err(|err| format!("failed to read PairChallenge: {err}"))?;
    let (server_msg, server_confirm) = match challenge {
        DevSessionMessage::PairChallenge {
            spake2_msg,
            server_confirm,
        } => (spake2_msg, server_confirm),
        DevSessionMessage::PairResult {
            ok: false, error, ..
        } => {
            let msg = error.unwrap_or_else(|| "pairing rejected by CLI".to_string());
            set_last_error(Some(msg.clone()));
            return Err(msg);
        }
        other => {
            return Err(format!("unexpected message during pairing: {other:?}"));
        }
    };

    let (shared_key, client_confirm, server_ok) =
        client.finish(&server_msg, &server_confirm, &device_id)?;

    // Always send PairConfirm so the server tracks failed attempts accurately.
    crate::bridge::send_wire_message(&mut ws, &DevSessionMessage::PairConfirm { client_confirm })
        .map_err(|err| format!("failed to send PairConfirm: {err}"))?;

    let result = crate::bridge::read_wire_message(&mut ws)
        .map_err(|err| format!("failed to read PairResult: {err}"))?;
    let DevSessionMessage::PairResult {
        ok,
        encrypted_grant,
        aead_nonce,
        error,
    } = result
    else {
        return Err("unexpected message waiting for PairResult".to_string());
    };

    // The confirm, not the peer's word, says whether it holds the PIN.
    if !server_ok {
        set_last_error(Some(WRONG_PIN.to_string()));
        return Err(WRONG_PIN.to_string());
    }
    if !ok {
        let msg = error.unwrap_or_else(|| "pairing rejected by CLI".to_string());
        set_last_error(Some(msg.clone()));
        return Err(msg);
    }

    let ct = encrypted_grant.ok_or_else(|| "missing encrypted pairing grant".to_string())?;
    let nonce = aead_nonce.ok_or_else(|| "missing pairing grant nonce".to_string())?;
    let grant = decrypt_and_verify_pair_grant(&shared_key, &device_id, &ct, &nonce)?;

    let paired = PairedCli {
        cli_id: grant.cli_id,
        cli_key: grant.cli_key,
        device_token: grant.device_token,
        label: Some(addr.to_string()),
        last_addr: Some(host_port),
        paired_at_ms: now_ms(),
    };
    save_paired_cli(paired.clone(), None);
    set_last_error(None);
    update_status(DevPairingStatus::Disconnected);
    notify_bridge();
    Ok(paired)
}

/// Snapshot for the native pairing panel UI.
pub fn pairing_panel_snapshot() -> PairingPanelSnapshot {
    let state = load_state();
    let status = match lingxia_host_config::dev_pairing_status() {
        DevPairingStatus::Connected => "connected",
        DevPairingStatus::Disconnected => "disconnected",
        DevPairingStatus::Unpaired => "unpaired",
        DevPairingStatus::Disabled => "disabled",
    };
    let host_id = lingxia_host_config::app_config()
        .and_then(|c| c.dev_pairing.as_ref())
        .and_then(|p| p.host_id.clone());
    let paired_clis = state
        .paired_clis
        .iter()
        .map(|c| PairedCliSummary {
            cli_id: c.cli_id.clone(),
            label: c.label.clone(),
            last_addr: c.last_addr.clone(),
            paired_at_ms: c.paired_at_ms,
        })
        .collect();
    let last_error = runtime()
        .last_error
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let (active_pin, pin_status, pin_expires_in_secs) = {
        let mut slot = runtime()
            .active_pin
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(active) = slot.as_ref() {
            let now = Instant::now();
            if now < active.expires_at && !active.cancelled.load(Ordering::Relaxed) {
                let remaining = active.expires_at.saturating_duration_since(now).as_secs();
                (
                    Some(format_pairing_code(&active.code)),
                    Some(active.status_msg.clone()),
                    Some(remaining),
                )
            } else {
                *slot = None;
                (None, None, None)
            }
        } else {
            (None, None, None)
        }
    };
    PairingPanelSnapshot {
        status: status.to_string(),
        host_id,
        device_id: state.device_id,
        paired_clis,
        discovered_clis: discovered_clis(),
        last_error,
        active_pin,
        pin_status,
        pin_expires_in_secs,
    }
}

pub(crate) fn format_host_port(addr: &str, port: u16) -> String {
    let trimmed = addr.trim();
    if trimmed.contains(':') && !trimmed.starts_with('[') {
        format!("[{trimmed}]:{port}")
    } else {
        format!("{trimmed}:{port}")
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn read_raw_storage() -> Result<Option<String>, String> {
    if let Some(storage) = runtime()
        .storage
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        return storage.read();
    }
    let Some(path) = fallback_file_path() else {
        return Ok(None);
    };
    match std::fs::read_to_string(&path) {
        Ok(content) => Ok(Some(content)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("failed to read {}: {err}", path.display())),
    }
}

fn persist_state_locked(state: &StoredPairingState) -> Result<(), String> {
    let encoded = serde_json::to_string_pretty(state)
        .map_err(|err| format!("failed to serialize pairing state: {err}"))?;
    if let Some(storage) = runtime()
        .storage
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        return storage.write(&encoded);
    }
    let Some(path) = fallback_file_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    std::fs::write(&path, encoded)
        .map_err(|err| format!("failed to write {}: {err}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn fallback_file_path() -> Option<PathBuf> {
    runtime()
        .fallback_dir
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|dir| dir.join(PAIRING_FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingxia_control_protocol::dev_pairing::{CliIdentity, usb_bootstrap_payload};

    fn paired(cli_id: &str, last_addr: Option<&str>) -> PairedCli {
        PairedCli {
            cli_id: cli_id.to_string(),
            cli_key: String::new(),
            device_token: format!("token-{cli_id}"),
            label: None,
            last_addr: last_addr.map(ToOwned::to_owned),
            paired_at_ms: 0,
        }
    }

    #[test]
    fn the_prefetch_dials_the_launch_address_before_a_last_known_one() {
        let state = StoredPairingState {
            device_id: "d".to_string(),
            paired_clis: vec![
                paired("usb", Some("192.168.1.6:39714")),
                paired("old", Some("192.168.37.213:60562")),
            ],
            consumed_bootstraps: Vec::new(),
        };
        let hosts = parse_dev_hosts(" 192.168.1.6:39714 , 169.254.1.2:39714,junk");
        assert_eq!(hosts, ["192.168.1.6:39714", "169.254.1.2:39714"]);
        let target = |hosts: &[String], usb: Option<&str>| {
            prefetch_target(&state, hosts, usb).map(|(addr, cli)| (addr, cli.cli_id.clone()))
        };
        // A USB launch: its address, signed by the CLI its bootstrap names.
        assert_eq!(
            target(&hosts, Some("usb")),
            Some(("192.168.1.6:39714".into(), "usb".into()))
        );
        // An address without a bootstrap: the most recently paired CLI signs.
        assert_eq!(
            target(&hosts, None),
            Some(("192.168.1.6:39714".into(), "old".into()))
        );
        // No launch address: the last-known one.
        assert_eq!(
            target(&[], None),
            Some(("192.168.37.213:60562".into(), "old".into()))
        );
        let unpaired = StoredPairingState::default();
        assert!(
            prefetch_target(&unpaired, &hosts, Some("usb")).is_none(),
            "nothing to sign with"
        );
    }

    #[test]
    fn a_usb_bootstrap_pins_the_cli_it_names() {
        clear_usb_bootstrap();
        inject_usb_bootstrap("bare-token".to_string());
        assert!(peek_usb_bootstrap().is_none(), "no key, no bootstrap");

        let identity = CliIdentity::generate();
        inject_usb_bootstrap(usb_bootstrap_payload("tok", &identity.cli_key_b64()));
        let usb = peek_usb_bootstrap().unwrap();
        assert_eq!(usb.token, "tok");
        assert_eq!(usb.cli_id, identity.cli_id());
        assert_eq!(usb.cli_key, identity.cli_key_b64());
        clear_usb_bootstrap();
    }
}
