//! CLI-side dev-pairing state: Ed25519 identity (`~/.lingxia/dev/identity`),
//! paired devices table (`~/.lingxia/dev/devices.json`), mDNS advertising
//! (`_lingxia-dev._tcp`), `lingxia dev pair`, and `lingxia dev devices [--unpair]`.

use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Utc};
use lingxia_control_protocol::dev_pairing::{
    self, CliIdentity, MDNS_SERVICE_TYPE_LOCAL, project_hash,
};
use lingxia_control_protocol::dev_session::DEV_SESSION_PROTOCOL_VERSION;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

const IDENTITY_FILE: &str = "identity";
const DEVICES_FILE: &str = "devices.json";

/// Dedicated exit code when `--background` encounters an unpaired mobile target.
pub const EXIT_CODE_NEEDS_PAIRING: i32 = 12;

/// Root directory for CLI dev-pairing state (`$LINGXIA_HOME/dev`, default `~/.lingxia/dev`).
pub fn dev_state_dir() -> Result<PathBuf> {
    if let Ok(home) = std::env::var("LINGXIA_HOME")
        && !home.trim().is_empty()
    {
        return Ok(PathBuf::from(home.trim()).join("dev"));
    }
    let home = dirs::home_dir().ok_or_else(|| anyhow!("Could not determine home directory"))?;
    Ok(home.join(".lingxia").join("dev"))
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdentityFile {
    version: u32,
    secret_key: String,
}

/// Load the CLI user's long-term Ed25519 identity from `~/.lingxia/dev/identity`,
/// creating it on first use with mode `0600`.
pub fn load_or_create_identity() -> Result<CliIdentity> {
    let dir = dev_state_dir()?;
    load_or_create_identity_in(&dir)
}

pub fn load_or_create_identity_in(dir: &Path) -> Result<CliIdentity> {
    let path = dir.join(IDENTITY_FILE);
    if path.is_file() {
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read CLI identity at {}", path.display()))?;
        let parsed: IdentityFile = serde_json::from_str(&raw)
            .with_context(|| format!("Invalid CLI identity JSON at {}", path.display()))?;
        return CliIdentity::from_secret_b64(&parsed.secret_key)
            .map_err(|err| anyhow!("Invalid CLI identity key at {}: {err}", path.display()));
    }

    let identity = CliIdentity::generate();
    let payload = serde_json::to_string_pretty(&IdentityFile {
        version: 1,
        secret_key: identity.secret_b64(),
    })?;
    write_private_file(&path, payload.as_bytes())?;
    Ok(identity)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedDeviceRecord {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub device_token: String,
    pub paired_at: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DevicesFile {
    version: u32,
    #[serde(default)]
    devices: Vec<PairedDeviceRecord>,
}

/// Persistent paired devices table stored at `~/.lingxia/dev/devices.json`.
#[derive(Debug, Clone)]
pub struct PairedDevicesStore {
    path: PathBuf,
}

impl PairedDevicesStore {
    pub fn open_default() -> Result<Self> {
        Ok(Self {
            path: dev_state_dir()?.join(DEVICES_FILE),
        })
    }

    #[cfg(test)]
    pub fn open_in(dir: &Path) -> Self {
        Self {
            path: dir.join(DEVICES_FILE),
        }
    }

    pub fn list(&self) -> Result<Vec<PairedDeviceRecord>> {
        if !self.path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.path)
            .with_context(|| format!("Failed to read {}", self.path.display()))?;
        let file: DevicesFile = serde_json::from_str(&raw)
            .with_context(|| format!("Invalid paired devices JSON at {}", self.path.display()))?;
        Ok(file.devices)
    }

    pub fn find_by_id(&self, device_id: &str) -> Result<Option<PairedDeviceRecord>> {
        Ok(self.list()?.into_iter().find(|d| d.device_id == device_id))
    }

    pub fn has_any_for_platform(&self, platform: &str) -> Result<bool> {
        Ok(self
            .list()?
            .iter()
            .any(|d| d.platform.eq_ignore_ascii_case(platform)))
    }

    pub fn upsert(&self, record: PairedDeviceRecord) -> Result<()> {
        let mut devices = self.list()?;
        if let Some(existing) = devices.iter_mut().find(|d| d.device_id == record.device_id) {
            *existing = record;
        } else {
            devices.push(record);
        }
        self.write_all(&devices)
    }

    pub fn touch_last_seen(&self, device_id: &str) -> Result<()> {
        let mut devices = self.list()?;
        if let Some(existing) = devices.iter_mut().find(|d| d.device_id == device_id) {
            existing.last_seen = Utc::now();
            self.write_all(&devices)?;
        }
        Ok(())
    }

    /// Revoke a paired device by exact `device_id`, unique `device_id` prefix,
    /// or case-insensitive `device_name`.
    pub fn unpair(&self, selector: &str) -> Result<PairedDeviceRecord> {
        let selector = selector.trim();
        if selector.is_empty() {
            return Err(anyhow!("Device selector cannot be empty"));
        }
        let mut devices = self.list()?;
        let matches: Vec<usize> = devices
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.device_id == selector
                    || d.device_id.starts_with(selector)
                    || d.device_name.eq_ignore_ascii_case(selector)
            })
            .map(|(idx, _)| idx)
            .collect();
        match matches.as_slice() {
            [] => Err(anyhow!(
                "No paired device matching '{selector}'. Run `lingxia dev devices` to list paired devices."
            )),
            [idx] => {
                let removed = devices.remove(*idx);
                self.write_all(&devices)?;
                Ok(removed)
            }
            _ => Err(anyhow!(
                "Multiple paired devices match '{selector}'. Specify a longer device ID prefix."
            )),
        }
    }

    fn write_all(&self, devices: &[PairedDeviceRecord]) -> Result<()> {
        let payload = serde_json::to_string_pretty(&DevicesFile {
            version: 1,
            devices: devices.to_vec(),
        })?;
        write_private_file(&self.path, payload.as_bytes())
    }
}

/// Single-use bootstrap token (either baked into Path A build or USB-injected in Path B).
#[derive(Debug, Clone)]
pub struct ActiveBootstrap {
    pub token: String,
    pub used: bool,
}

/// Request sent from a WebSocket pairing handler thread to the main thread
/// so `stdin` is only read AFTER any `MultiProgress` build output has finished.
pub struct PinPromptRequest {
    pub device_name: String,
    pub platform: String,
    pub reply: mpsc::SyncSender<Option<String>>,
}

/// Drain any pending phone pairing requests on the main thread and prompt the
/// user on `stdin` for the 6-digit PIN shown on the phone.
pub fn poll_pin_prompt(rx: &mpsc::Receiver<PinPromptRequest>) {
    while let Ok(req) = rx.try_recv() {
        let pin = prompt_pin_stdin(&req.device_name, &req.platform);
        let _ = req.reply.send(pin);
    }
}

/// Prompt interactively on `stdin` for the 6-digit PIN displayed on the phone.
pub fn prompt_pin_stdin(device_name: &str, platform: &str) -> Option<String> {
    use std::io::Write;
    eprint!("  • {device_name} ({platform}) wants to pair — enter 6-digit PIN from phone: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            let trimmed = line.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }
    }
}

/// True when `stdin` is an interactive terminal capable of entering a PIN.
pub fn is_interactive_stdin() -> bool {
    std::io::stdin().is_terminal()
}

/// Print the concise pairing hint when the CLI is waiting for a phone to pair.
pub fn print_waiting_for_pair() {
    eprintln!("  • Pairing open — tap PAIR (or the dev dot) in the app on your phone.");
}

/// mDNS advertiser for `_lingxia-dev._tcp.local.` while a mobile dev session runs.
pub struct MdnsAdvertiser {
    daemon: mdns_sd::ServiceDaemon,
    fullname: String,
    instance: String,
    port: u16,
    cli_id: String,
    host_id: String,
    project: String,
}

impl MdnsAdvertiser {
    pub fn start(
        cli_id: &str,
        host_id: &str,
        project_root: &Path,
        port: u16,
        pairing_open: bool,
    ) -> Result<Self> {
        let daemon = mdns_sd::ServiceDaemon::new()
            .context("Failed to start mDNS service daemon for _lingxia-dev._tcp")?;
        let project = project_hash(&project_root.to_string_lossy());
        let short_cli = &cli_id[..cli_id.len().min(8)];
        let instance = format!("lingxia-{short_cli}-{project}-{port}");
        let mut adv = Self {
            daemon,
            fullname: String::new(),
            instance,
            port,
            cli_id: cli_id.to_string(),
            host_id: host_id.to_string(),
            project,
        };
        adv.register(pairing_open)?;
        Ok(adv)
    }

    pub fn update_pairing_open(&mut self, pairing_open: bool) {
        if !self.fullname.is_empty() {
            let _ = self.daemon.unregister(&self.fullname);
            self.fullname.clear();
        }
        if let Err(err) = self.register(pairing_open) {
            eprintln!("[lingxia dev] Failed to update mDNS pairing flag: {err}");
        }
    }

    fn register(&mut self, pairing_open: bool) -> Result<()> {
        let mut props: HashMap<String, String> = HashMap::new();
        props.insert("cli".to_string(), self.cli_id.clone());
        props.insert("host".to_string(), self.host_id.clone());
        props.insert("project".to_string(), self.project.clone());
        props.insert("v".to_string(), DEV_SESSION_PROTOCOL_VERSION.to_string());
        props.insert(
            "pair".to_string(),
            if pairing_open { "1" } else { "0" }.to_string(),
        );
        // Distinct instance AND host name when `pair=1` forces Android/HarmonyOS/iOS
        // mDNS browsers to emit a fresh `serviceFound` event, and prevents `unregister`
        // of the previous `pair=0` instance from sending a TTL=0 goodbye for the new A record.
        let instance = if pairing_open {
            format!("{}-pair", self.instance)
        } else {
            self.instance.clone()
        };
        let host_name = format!("{instance}.local.");
        // Advertise only routable private LAN IPv4 addresses (never lo0 / ::1 / fe80:: link-local),
        // preventing mobile mDNS resolvers from picking an unroutable IPv6 or empty AAAA record.
        let ipv4_list: Vec<String> = super::lan_addrs()
            .into_iter()
            .filter(|a| {
                a.parse::<std::net::Ipv4Addr>()
                    .is_ok_and(|ip| !ip.is_loopback())
            })
            .collect();
        if let Some(primary_ip) = ipv4_list.first() {
            props.insert("ip".to_string(), primary_ip.clone());
        }
        let service_info = if ipv4_list.is_empty() {
            mdns_sd::ServiceInfo::new(
                MDNS_SERVICE_TYPE_LOCAL,
                &instance,
                &host_name,
                "",
                self.port,
                Some(props),
            )
            .context("Failed to construct mDNS ServiceInfo")?
            .enable_addr_auto()
        } else {
            let ip_csv = ipv4_list.join(",");
            mdns_sd::ServiceInfo::new(
                MDNS_SERVICE_TYPE_LOCAL,
                &instance,
                &host_name,
                ip_csv.as_str(),
                self.port,
                Some(props),
            )
            .context("Failed to construct mDNS ServiceInfo")?
        };
        self.fullname = service_info.get_fullname().to_string();
        self.daemon
            .register(service_info)
            .context("Failed to register _lingxia-dev._tcp mDNS service")?;
        Ok(())
    }
}

impl Drop for MdnsAdvertiser {
    fn drop(&mut self) {
        if !self.fullname.is_empty() {
            let _ = self.daemon.unregister(&self.fullname);
            // Allow the mDNS daemon thread to flush TTL=0 goodbye packets onto UDP 5353.
            std::thread::sleep(Duration::from_millis(60));
        }
        let _ = self.daemon.shutdown();
    }
}

const BOUND_DEVICE_FILE: &str = "bound-device.json";

/// Record (or clear) the currently connected mobile device ID in the session's
/// output directory so `lingxia dev devices` can report online status without
/// modifying the broker protocol.
pub fn write_bound_device(output: Option<&Path>, device_id: Option<&str>) {
    let Some(dir) = output else {
        return;
    };
    let path = dir.join(BOUND_DEVICE_FILE);
    match device_id {
        Some(id) => {
            let _ = fs::write(&path, id);
        }
        None => {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Active USB auto-bootstrap session guard (holds port-forward alive on Android/HarmonyOS).
pub(super) struct UsbAutoConnect {
    _forward: Option<super::forward::DevPortForward>,
}

/// Attempt zero-click USB bootstrap injection for an attached Android, HarmonyOS,
/// or iOS device. Returns `Some(UsbAutoConnect)` when a USB host app was found
/// and bootstrapped (keep the guard alive for the session).
pub(super) fn try_usb_auto_connect(
    platform_name: &str,
    device_filter: Option<&str>,
    project_root: &Path,
    server: &super::server::DevServerHandle,
) -> Option<UsbAutoConnect> {
    match platform_name {
        "android" => try_android_usb_auto_connect(device_filter, project_root, server)
            .map(|f| UsbAutoConnect { _forward: Some(f) }),
        "harmony" => try_harmony_usb_auto_connect(device_filter, project_root, server)
            .map(|f| UsbAutoConnect { _forward: Some(f) }),
        "ios" => try_ios_usb_auto_connect(device_filter, project_root, server)
            .map(|()| UsbAutoConnect { _forward: None }),
        _ => None,
    }
}

fn try_android_usb_auto_connect(
    device_filter: Option<&str>,
    project_root: &Path,
    server: &super::server::DevServerHandle,
) -> Option<super::forward::DevPortForward> {
    let serial = pick_usb_serial("android", device_filter)?;
    let host_pkg = detect_android_foreground_pkg(&serial)
        .or_else(|| resolve_ancestor_host_pkg(project_root, "android", &serial))
        .or_else(|| resolve_stored_host_pkg("android", &serial))?;

    let ports = super::forward::Ports {
        device: super::server::dev_port(&host_pkg, "android"),
        host: server.port(),
    };
    let forward = super::forward::DevPortForward::android(Some(&serial), ports).ok()?;
    let token = server.set_usb_bootstrap(Some(host_pkg.clone()), dev_pairing::random_token())?;

    for _ in 0..5 {
        if server.runtime_connected() {
            return Some(forward);
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    if let Some(activity) = resolve_android_launcher_activity(&serial, &host_pkg) {
        let _ = std::process::Command::new("adb")
            .args([
                "-s",
                &serial,
                "shell",
                "am",
                "start",
                "-n",
                &activity,
                "--es",
                "lxDevBootstrap",
                &token,
            ])
            .output();
    }
    Some(forward)
}

fn try_harmony_usb_auto_connect(
    device_filter: Option<&str>,
    project_root: &Path,
    server: &super::server::DevServerHandle,
) -> Option<super::forward::DevPortForward> {
    let serial = pick_usb_serial("harmony", device_filter)?;
    let (host_bundle, ability) = detect_harmony_foreground_bundle(&serial)
        .or_else(|| {
            resolve_ancestor_host_pkg(project_root, "harmony", &serial)
                .map(|b| (b, "EntryAbility".to_string()))
        })
        .or_else(|| {
            resolve_stored_host_pkg("harmony", &serial).map(|b| (b, "EntryAbility".to_string()))
        })?;

    let ports = super::forward::Ports {
        device: super::server::dev_port(&host_bundle, "harmony"),
        host: server.port(),
    };
    let forward = super::forward::DevPortForward::harmony(Some(&serial), ports).ok()?;
    let token = server.set_usb_bootstrap(Some(host_bundle.clone()), dev_pairing::random_token())?;

    for _ in 0..5 {
        if server.runtime_connected() {
            return Some(forward);
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    let _ = std::process::Command::new("hdc")
        .args([
            "-t",
            &serial,
            "shell",
            "aa",
            "start",
            "-a",
            &ability,
            "-b",
            &host_bundle,
            "--ps",
            "lxDevBootstrap",
            &token,
        ])
        .output();
    Some(forward)
}

#[cfg(target_os = "macos")]
fn try_ios_usb_auto_connect(
    device_filter: Option<&str>,
    project_root: &Path,
    server: &super::server::DevServerHandle,
) -> Option<()> {
    let devices = crate::platform::apple::devicectl::DeviceCtl::list_devices().ok()?;
    let usb_devices: Vec<_> = devices
        .into_iter()
        .filter(|d| d.is_available() && d.is_usb())
        .collect();
    let dev = if let Some(filter) = device_filter {
        let f = filter.trim();
        usb_devices.into_iter().find(|d| {
            d.identifier == f
                || d.udid().is_some_and(|u| u == f)
                || d.name().is_some_and(|n| n.eq_ignore_ascii_case(f))
        })?
    } else if usb_devices.len() == 1 {
        usb_devices.into_iter().next()?
    } else {
        return None;
    };

    let endpoints = ios_host_endpoints(server.port());
    if endpoints.is_empty() {
        return None;
    }

    let mut targets = Vec::new();
    let mut host_hint = None;
    for dir in project_root.ancestors() {
        if !dir.join("lingxia.yaml").is_file() {
            continue;
        }
        if let Ok(cfg) = crate::config::LingXiaConfig::load(dir)
            && let Ok(base) = cfg.resolved_package_id("ios")
        {
            let dev_id = format!("{base}.dev");
            host_hint = Some(dev_id.clone());
            targets.push(dev_id);
            targets.push(base);
            break;
        }
    }
    if let Some(app_path) = detect_ios_running_lingxia_app(&dev.identifier) {
        targets.push(app_path);
    }
    if let Ok(store) = PairedDevicesStore::open_default()
        && let Ok(records) = store.list()
    {
        for rec in records.into_iter().rev() {
            if rec.platform.eq_ignore_ascii_case("ios")
                && let Some(hid) = rec.host_id
                && !targets.contains(&hid)
            {
                targets.push(hid);
            }
        }
    }
    if targets.is_empty() {
        return None;
    }

    let token = server.set_usb_bootstrap(host_hint, dev_pairing::random_token())?;
    let env_json = ios_dev_launch_env(&endpoints, &token);

    for target in targets {
        let ok = std::process::Command::new("xcrun")
            .args([
                "devicectl",
                "device",
                "process",
                "launch",
                "--device",
                &dev.identifier,
                "--terminate-existing",
                "-e",
                &env_json,
                &target,
            ])
            .output()
            .is_ok_and(|o| o.status.success());
        if ok {
            return Some(());
        }
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn try_ios_usb_auto_connect(
    _device_filter: Option<&str>,
    _project_root: &Path,
    _server: &super::server::DevServerHandle,
) -> Option<()> {
    None
}

/// The `devicectl -e` environment that hands an iOS app this Mac's addresses and the
/// bootstrap `payload`.
#[cfg(target_os = "macos")]
fn ios_dev_launch_env(endpoints: &[String], payload: &str) -> String {
    serde_json::json!({
        "LINGXIA_DEV_HOST": endpoints.join(","),
        "LX_DEV_BOOTSTRAP": payload,
    })
    .to_string()
}

/// The launch environment for the session's already-armed bootstrap `payload`; `None`
/// when this Mac has no address the phone could dial.
#[cfg(target_os = "macos")]
pub(crate) fn ios_bootstrap_launch_env(port: u16, payload: &str) -> Option<String> {
    let endpoints = ios_host_endpoints(port);
    (!endpoints.is_empty()).then(|| ios_dev_launch_env(&endpoints, payload))
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn ios_bootstrap_launch_env(_port: u16, _payload: &str) -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn ios_host_endpoints(port: u16) -> Vec<String> {
    let mut endpoints = Vec::new();
    for addr in super::lan_addrs() {
        if let Ok(ip) = addr.parse::<std::net::Ipv4Addr>()
            && !ip.is_loopback()
            && !ip.is_link_local()
        {
            let ep = format!("{ip}:{port}");
            if !endpoints.contains(&ep) {
                endpoints.push(ep);
            }
        }
    }
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    unsafe {
        if libc::getifaddrs(&mut head) == 0 {
            let mut cursor = head;
            while let Some(entry) = cursor.as_ref() {
                if let Some(addr) = entry.ifa_addr.as_ref()
                    && i32::from(addr.sa_family) == libc::AF_INET
                {
                    let sin = &*(entry.ifa_addr as *const libc::sockaddr_in);
                    let ip = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                    if ip.is_link_local() {
                        let ep = format!("{ip}:{port}");
                        if !endpoints.contains(&ep) {
                            endpoints.push(ep);
                        }
                    }
                }
                cursor = entry.ifa_next;
            }
            libc::freeifaddrs(head);
        }
    }
    endpoints
}

#[cfg(target_os = "macos")]
fn detect_ios_running_lingxia_app(device_id: &str) -> Option<String> {
    let out = std::process::Command::new("xcrun")
        .args([
            "devicectl",
            "device",
            "info",
            "processes",
            "--device",
            device_id,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut best: Option<(u64, String)> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(exe_pos) = trimmed.find("/LingXiaAppRunner") else {
            continue;
        };
        let prefix = &trimmed[..exe_pos];
        let Some(path_start) = prefix.find("/private/var/containers/Bundle/Application/") else {
            continue;
        };
        let app_path = prefix[path_start..].trim().to_string();
        if !app_path.ends_with(".app") {
            continue;
        }
        let pid = trimmed
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        if best.as_ref().is_none_or(|(best_pid, _)| pid >= *best_pid) {
            best = Some((pid, app_path));
        }
    }
    best.map(|(_, path)| path)
}

fn pick_usb_serial(platform_name: &str, device_filter: Option<&str>) -> Option<String> {
    use crate::platform::Platform;
    let devices = match platform_name {
        "android" => crate::platform::android::AndroidPlatform::new()
            .list_devices()
            .ok()?,
        "harmony" => crate::platform::harmony::HarmonyPlatform::new()
            .list_devices()
            .ok()?,
        _ => return None,
    };
    if let Some(filter) = device_filter {
        let f = filter.trim();
        return devices
            .into_iter()
            .find(|d| d.id == f || d.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(f)))
            .map(|d| d.id);
    }
    (devices.len() == 1).then(|| devices[0].id.clone())
}

fn is_system_or_launcher_pkg(pkg: &str) -> bool {
    pkg.is_empty()
        || pkg == "android"
        || pkg.starts_with("com.android.")
        || pkg.starts_with("com.ohos.")
        || pkg.starts_with("com.huawei.")
        || pkg.starts_with("com.hihonor.")
        || pkg.contains(".launcher")
        || pkg.ends_with(".home")
        || pkg == "com.google.android.apps.nexuslauncher"
}

fn detect_android_foreground_pkg(serial: &str) -> Option<String> {
    let out = std::process::Command::new("adb")
        .args(["-s", serial, "shell", "dumpsys", "activity", "activities"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if !line.contains("topResumedActivity") && !line.contains("mResumedActivity") {
            continue;
        }
        for tok in line.split_whitespace() {
            if let Some((pkg, _rest)) = tok.split_once('/') {
                let clean =
                    pkg.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_');
                if clean.contains('.') && !is_system_or_launcher_pkg(clean) {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

fn resolve_android_launcher_activity(serial: &str, pkg: &str) -> Option<String> {
    let out = std::process::Command::new("adb")
        .args([
            "-s",
            serial,
            "shell",
            "cmd",
            "package",
            "resolve-activity",
            "--brief",
            pkg,
        ])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| l.contains('/') && !l.starts_with("priority="))
        .map(ToOwned::to_owned)
}

fn detect_harmony_foreground_bundle(serial: &str) -> Option<(String, String)> {
    let out = std::process::Command::new("hdc")
        .args(["-t", serial, "shell", "aa", "dump", "-l"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut cur_bundle = String::new();
    let mut cur_ability = String::new();
    let extract_bracket = |line: &str| -> Option<String> {
        let start = line.find('[')? + 1;
        let end = line[start..].find(']')? + start;
        Some(line[start..end].trim().to_string())
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("AbilityRecord ID") {
            cur_bundle.clear();
            cur_ability.clear();
        } else if trimmed.starts_with("bundle name [") {
            if let Some(b) = extract_bracket(trimmed) {
                cur_bundle = b;
            }
        } else if trimmed.starts_with("main name [") {
            if let Some(a) = extract_bracket(trimmed) {
                cur_ability = a;
            }
        } else if trimmed.starts_with("state #FOREGROUND")
            && !cur_bundle.is_empty()
            && !is_system_or_launcher_pkg(&cur_bundle)
        {
            let ability = if cur_ability.is_empty() {
                "EntryAbility".to_string()
            } else {
                cur_ability
            };
            return Some((cur_bundle, ability));
        }
    }
    None
}

fn resolve_ancestor_host_pkg(
    project_root: &Path,
    platform_name: &str,
    serial: &str,
) -> Option<String> {
    for dir in project_root.ancestors() {
        if !dir.join("lingxia.yaml").is_file() {
            continue;
        }
        let cfg = crate::config::LingXiaConfig::load(dir).ok()?;
        let base = cfg.resolved_package_id(platform_name).ok()?;
        let dev_candidate = format!("{base}.dev");
        let check = |cand: &str| -> bool {
            match platform_name {
                "android" => {
                    crate::platform::android::app_installed(Some(serial), cand).unwrap_or(false)
                }
                "harmony" => {
                    crate::platform::harmony::bundle_installed(Some(serial), cand).unwrap_or(false)
                }
                _ => false,
            }
        };
        if check(&dev_candidate) {
            return Some(dev_candidate);
        }
        if check(&base) {
            return Some(base);
        }
    }
    None
}

fn resolve_stored_host_pkg(platform_name: &str, serial: &str) -> Option<String> {
    let store = PairedDevicesStore::open_default().ok()?;
    for rec in store.list().ok()?.into_iter().rev() {
        if !rec.platform.eq_ignore_ascii_case(platform_name) {
            continue;
        }
        let Some(hid) = rec.host_id else {
            continue;
        };
        let installed = match platform_name {
            "android" => {
                crate::platform::android::app_installed(Some(serial), &hid).unwrap_or(false)
            }
            "harmony" => {
                crate::platform::harmony::bundle_installed(Some(serial), &hid).unwrap_or(false)
            }
            _ => false,
        };
        if installed {
            return Some(hid);
        }
    }
    None
}

/// Execute `lingxia dev pair [-p <platform>]` — 1-shot USB or wireless pairing.
pub fn execute_pair(platform: Option<String>) -> Result<()> {
    let platform_filter = platform.map(|p| p.trim().to_ascii_lowercase());
    let identity = load_or_create_identity()?;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    super::install_ctrlc_handler(stop.clone())?;
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let server =
        super::server::start_server_at_with_roots(&cwd, &cwd, "0.0.0.0", 0, stop.clone(), None)?;
    let (pin_rx, paired_rx) = server.enable_pairing_interactive(
        identity,
        None,
        platform_filter.clone(),
        None,
        None,
        true,
        true,
    )?;

    // Try automatic zero-click USB pairing first when Android/HarmonyOS/iOS is plugged in.
    let usb_targets: &[&str] = match platform_filter.as_deref() {
        Some("android") => &["android"],
        Some("harmony") => &["harmony"],
        Some("ios") => &["ios"],
        None => &["android", "harmony", "ios"],
        _ => &[],
    };
    let mut _usb_forward = None;
    for plat in usb_targets {
        if let Some(fwd) = try_usb_auto_connect(plat, None, &cwd, &server) {
            _usb_forward = Some(fwd);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                if paired_rx.try_recv().is_ok() {
                    let _ = server.stop();
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            break;
        }
    }

    if !is_interactive_stdin() {
        let _ = server.stop();
        return Err(anyhow!(
            "`lingxia dev pair` requires an attached USB device or an interactive terminal to enter the 6-digit PIN."
        ));
    }

    println!();
    print_waiting_for_pair();

    while !stop.load(std::sync::atomic::Ordering::Acquire) {
        if let Ok((_name, _plat)) = paired_rx.try_recv() {
            let _ = server.stop();
            return Ok(());
        }
        poll_pin_prompt(&pin_rx);
        std::thread::sleep(Duration::from_millis(80));
    }
    let _ = server.stop();
    Ok(())
}

/// Execute `lingxia dev devices [--unpair <selector>]`.
pub fn execute_devices(unpair: Option<String>) -> Result<()> {
    let store = PairedDevicesStore::open_default()?;
    if let Some(selector) = unpair {
        let removed = store.unpair(&selector)?;
        println!(
            "Unpaired {} ({}, id: {}). Its device token has been revoked.",
            removed.device_name,
            removed.platform,
            &removed.device_id[..removed.device_id.len().min(8)]
        );
        return Ok(());
    }

    let devices = store.list()?;
    if devices.is_empty() {
        println!("No paired mobile dev devices.");
        println!("Run `lingxia dev -p ios|android|harmony` to pair a device.");
        return Ok(());
    }

    // Check active broker sessions to show which devices are currently online.
    let online_ids: std::collections::HashSet<String> =
        lingxia_control_protocol::dev_session::broker::list_sessions()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|s| s.output)
            .filter_map(|out| fs::read_to_string(Path::new(&out).join(BOUND_DEVICE_FILE)).ok())
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect();

    println!(
        "{:<24} {:<10} {:<10} {:<12} {:<10}",
        "DEVICE", "PLATFORM", "STATUS", "PAIRED", "ID"
    );
    for dev in &devices {
        let status = if online_ids.contains(&dev.device_id) {
            "online"
        } else {
            "offline"
        };
        let short_id = &dev.device_id[..dev.device_id.len().min(8)];
        let paired_date = dev.paired_at.format("%Y-%m-%d");
        println!(
            "{:<24} {:<10} {:<10} {:<12} {:<10}",
            dev.device_name, dev.platform, status, paired_date, short_id
        );
    }
    Ok(())
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    // A temp file is created 0600 (the key is never readable by others, even briefly) and
    // under its own name, so two sessions saving at once do not write into one file.
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("Failed to create a temp file in {}", parent.display()))?;
    tmp.write_all(bytes)
        .with_context(|| format!("Failed to write {}", tmp.path().display()))?;
    tmp.persist(path)
        .with_context(|| format!("Failed to save {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_file_is_replaced_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("devices.json");
        write_private_file(&path, b"one").unwrap();
        write_private_file(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no temp file stays"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn identity_persists_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let a = load_or_create_identity_in(dir.path()).unwrap();
        let b = load_or_create_identity_in(dir.path()).unwrap();
        assert_eq!(a.cli_id(), b.cli_id());
        assert_eq!(a.cli_key_b64(), b.cli_key_b64());
    }

    #[test]
    fn devices_store_upsert_and_unpair() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDevicesStore::open_in(dir.path());
        assert!(store.list().unwrap().is_empty());

        let rec = PairedDeviceRecord {
            device_id: "abcdef0123456789abcdef0123456789".to_string(),
            device_name: "Pixel 8".to_string(),
            platform: "android".to_string(),
            device_token: dev_pairing::random_token(),
            paired_at: Utc::now(),
            last_seen: Utc::now(),
            host_id: Some("com.lingxia.showcase".to_string()),
        };
        store.upsert(rec.clone()).unwrap();
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(store.has_any_for_platform("android").unwrap());

        let removed = store.unpair("pixel 8").unwrap();
        assert_eq!(removed.device_id, rec.device_id);
        assert!(store.list().unwrap().is_empty());
    }
}
