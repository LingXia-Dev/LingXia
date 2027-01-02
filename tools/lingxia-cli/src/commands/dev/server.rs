use super::log_store::{DevLogSession, create_session};
use crate::config::AppEnv;
use anyhow::{Context, Result, anyhow};
use lingxia_control_protocol::{
    ControlError, ControlRequest, ControlResponse,
    dev_session::{
        DEV_SESSION_MAX_MESSAGE_BYTES, DevSessionEvent, DevSessionMessage, DevSessionRole,
        DevSocket, ViewWire,
    },
};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{Request, Response};
use tungstenite::protocol::Message;
use tungstenite::{Error as WsError, WebSocket, accept_hdr};

const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// A swap is one module eval; a runtime that has not answered by then never will.
const HOT_SWAP_TIMEOUT: Duration = Duration::from_secs(10);
/// Each page after the first: a swap the View rolls back waits up to 5 s for its report.
const HOT_SWAP_PAGE_WAIT: Duration = Duration::from_secs(5);
const COMMAND_TIMEOUT_BUFFER: Duration = Duration::from_secs(5);
/// How long a relayed call waits for an app its host reports in the background.
/// Long enough for a spec that leaves the app and comes back on purpose.
const APP_BACKGROUND_GRACE: Duration = Duration::from_secs(5);
/// How long the cold restarts of Logic that started without the mocks may take.
const LOGIC_RESTART_WAIT: Duration = Duration::from_secs(60);
/// The same for a test start, which is not sent any more after 55 s.
const GATED_START_WAIT: Duration = Duration::from_secs(40);
/// An attach's open: a connected app in front answers at once.
const ATTACH_OPEN_TIMEOUT: Duration = Duration::from_secs(15);
/// Closing a replaced or ended listen's lxapp; a frozen app is not waited on longer.
const APP_CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const RUNTIME_EVENT_QUEUE_CAPACITY: usize = 64;

/// The attach answer's `reason` when the app was in the background.
pub(crate) const APP_IN_BACKGROUND: &str = "app_in_background";

/// A runtime call refused because the app stayed in the background past the grace.
#[derive(Debug)]
pub(crate) struct AppInBackground;

impl std::fmt::Display for AppInBackground {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the app is in the background (screen locked or another app in front)")
    }
}

impl std::error::Error for AppInBackground {}

/// A runtime call the app answered with an error.
#[derive(Debug)]
struct RefusedByApp(String);

impl std::fmt::Display for RefusedByApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RefusedByApp {}

/// What became of a save under an lxapp's `mocks/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MocksReload {
    Done,
    /// It is not valid; what loaded before answers.
    Refused,
    /// A test run has the app, another mock change goes on, or the app is away.
    Later,
}

/// The test run the connected app has.
#[derive(Debug, PartialEq)]
enum LiveRun {
    None,
    /// As `session.test.active` names it.
    Active(serde_json::Value),
    /// The app does not say.
    Unknown(String),
}
/// Error code of a call that found no app connected: nothing was sent.
const RUNTIME_UNAVAILABLE: &str = "runtime_unavailable";
/// Error code of a call whose app went away before it answered.
const RUNTIME_DISCONNECTED: &str = "runtime_disconnected";
const DEV_LXAPP_HTTP_PREFIX: &str = "/__lingxia/dev/lxapp/";
const DEV_HOST_FONT_HTTP_PREFIX: &str = "/__lingxia/dev/host-font/";
/// zstd window of the dev bundle archive (16 MiB); the client allows the same.
const DEV_BUNDLE_WINDOW_LOG: u32 = 24;
/// Mirrors the Runner's automation controller lease: a test run nobody has
/// polled for this long no longer holds back file-watch reloads.
const TEST_RUN_LEASE: Duration = Duration::from_secs(180);
/// Desktop/Runner: after the runtime has connected once, a disconnect that is
/// not replaced within this window ends the session. Closing the window is
/// the stop signal — the user should not need `lingxia dev stop`.
/// Mobile keeps waiting: swiping the app away is not the end of a device session.
#[cfg_attr(test, allow(dead_code))]
const RUNTIME_GONE_GRACE: Duration = Duration::from_secs(1);
/// The same window while a test run is active: a runtime that drops its
/// connection mid-run (a transient socket loss, a busy host) gets this long
/// to come back before the session — and the run with it — ends.
#[cfg_attr(test, allow(dead_code))]
const RUNTIME_GONE_GRACE_DURING_RUN: Duration = Duration::from_secs(30);
/// Error code a `session.test.poll` gets while its run's runtime is away
/// but may still reconnect.
pub(crate) const RUNTIME_RECONNECTING: &str = "runtime_reconnecting";

pub struct DevServerHandle {
    session: DevLogSession,
    ws_addr: SocketAddr,
    stop_flag: Arc<AtomicBool>,
    server_thread: Option<JoinHandle<()>>,
    companion: Option<super::companion::DevCompanion>,
    state: Arc<DevServerState>,
    watch: Option<super::lxapp_watch::LxAppWatch>,
    /// Removes the session's build output when the session ends.
    _output: super::session_output::RemoveOnDrop,
}

pub(crate) type PairingChannels = (
    std::sync::mpsc::Receiver<super::pairing::PinPromptRequest>,
    std::sync::mpsc::Receiver<(String, String)>,
);

impl DevServerHandle {
    /// Connectable ws URL for same-machine peers, with the session token when it has one.
    /// A physical-device server binds `0.0.0.0`, which is not a destination address, so
    /// render it as loopback for local `lxdev`.
    pub fn ws_url(&self) -> String {
        let url = if self.ws_addr.ip().is_unspecified() {
            format!("ws://127.0.0.1:{}", self.ws_addr.port())
        } else {
            format!("ws://{}", self.ws_addr)
        };
        match &self.state.auth_token {
            Some(token) => lingxia_control_protocol::dev_session::ws_url_with_token(&url, token),
            None => url,
        }
    }

    pub(super) fn set_runner_source(&self, source: Option<super::HostSource>) -> Result<()> {
        self.state.lock_host_theme().preview = true;
        self.state
            .host_source
            .set(source)
            .map_err(|_| anyhow!("Runner theme already resolved"))
    }

    pub(super) fn request(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        self.state
            .runtime_request(method, params, Duration::from_secs(30))
    }

    pub(super) fn runner_theme(&self) -> Result<Option<(PathBuf, crate::theme::LoadedTheme)>> {
        self.state.load_host_theme()
    }

    pub fn port(&self) -> u16 {
        self.ws_addr.port()
    }

    pub fn session(&self) -> &DevLogSession {
        &self.session
    }

    /// Enable mobile dev-bridge pairing & mutual auth on this server, optionally
    /// advertising `_lingxia-dev._tcp` over mDNS. Returns `(pin_prompt_rx, paired_done_rx)`
    /// so the main thread can prompt for the phone's 6-digit PIN after any build spinner ends.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn enable_pairing_interactive(
        &self,
        identity: lingxia_control_protocol::dev_pairing::CliIdentity,
        host_id: Option<String>,
        platform_filter: Option<String>,
        device_filter: Option<String>,
        bootstrap: Option<String>,
        advertise_mdns: bool,
        open_window: bool,
    ) -> Result<PairingChannels> {
        let devices = super::pairing::PairedDevicesStore::open_default()?;
        let (pin_tx, pin_rx) = std::sync::mpsc::channel();
        let (paired_tx, paired_rx) = std::sync::mpsc::channel();
        let pairing = Arc::new(PairingServerState::new(
            identity.clone(),
            devices,
            host_id.clone(),
            platform_filter,
            device_filter,
            pin_tx,
            paired_tx,
        ));
        if let Some(bs) = bootstrap {
            pairing.set_bootstrap(bs);
        }
        if open_window {
            pairing.open_pairing_window();
        }
        if advertise_mdns {
            let mdns_host = host_id.as_deref().unwrap_or("");
            match super::pairing::MdnsAdvertiser::start(
                &identity.cli_id(),
                mdns_host,
                &self.state.project_root,
                self.port(),
                open_window,
            ) {
                Ok(adv) => {
                    *pairing.mdns.lock().unwrap_or_else(|e| e.into_inner()) = Some(adv);
                }
                Err(err) => {
                    eprintln!(
                        "  ! mDNS advertising unavailable ({err}); manual host:port still works"
                    );
                }
            }
        }
        let _ = self.state.pairing.set(pairing);
        Ok((pin_rx, paired_rx))
    }

    pub(crate) fn open_pairing_window_now(&self) -> bool {
        if let Some(pairing) = self.state.pairing.get() {
            pairing.open_pairing_window();
            true
        } else {
            false
        }
    }

    /// Arms `token` as the session's one-time bootstrap. The payload a USB launch hands the
    /// app, `None` before pairing is enabled.
    pub(crate) fn set_usb_bootstrap(
        &self,
        host_id: Option<String>,
        token: String,
    ) -> Option<String> {
        let pairing = self.state.pairing.get()?;
        if let Some(hid) = host_id {
            *pairing.host_id.lock().unwrap_or_else(|e| e.into_inner()) = Some(hid);
        }
        let payload = lingxia_control_protocol::dev_pairing::usb_bootstrap_payload(
            &token,
            &pairing.identity.cli_key_b64(),
        );
        pairing.set_bootstrap(token);
        Some(payload)
    }

    /// The session's dialog operator; it stops with the session.
    pub(crate) fn set_operator(&self, operator: super::operator::DialogOperator) {
        let operator = Arc::new(operator);
        operator.attach();
        let _ = self.state.operator.set(operator);
    }

    /// Ends the operator on its own thread, so the caller's other teardown
    /// (the adb reverse rule) runs beside it; idempotent.
    pub(crate) fn stop_operator_beside(&self) -> thread::JoinHandle<()> {
        let operator = self.state.operator.get().cloned();
        thread::spawn(move || {
            if let Some(operator) = operator {
                operator.stop();
            }
        })
    }

    pub fn runtime_connected(&self) -> bool {
        self.state.runtime_sender().is_some()
    }

    /// Build `app_id` once and publish it, before anything is watched.
    pub fn rebuild_lxapp(&self, app_id: &str, release: bool) -> Result<()> {
        self.state.rebuild_lxapp(app_id, release)
    }

    /// Publish the host's path bundles from their embed build; see
    /// [`DevServerState::publish_configured`].
    pub(crate) fn publish_configured(
        &self,
        config: &crate::config::LingXiaConfig,
    ) -> Result<Vec<super::lxapp_manifest::DevLxAppManifest>> {
        self.state.publish_configured(config)
    }

    /// Where this session builds `app_id`.
    pub fn build_dir(&self, app_id: &str) -> PathBuf {
        self.state.build_dir(app_id)
    }

    /// Keep `app_id` open in the app; see [`DevServerState::present`].
    pub fn present(&self, app_id: &str) -> Result<()> {
        self.state.present(app_id)
    }

    /// Closes `app_id` in the app if this session opened it.
    pub fn close(&self, app_id: &str) {
        self.state.close_presented(app_id);
    }

    /// `--installed`: the app runs the lxapps it last synced, so each embedded one reloads from
    /// this tree on connect; a View too old for them ends the session at the hello.
    pub fn expect_installed_host(&self) {
        self.state.expect_installed_host();
    }

    /// Why an `--installed` session ended at the app's hello, if it did.
    pub fn installed_refusal(&self) -> Option<String> {
        self.state
            .installed_refusal
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Watch local lxapp sources and rebuild + reload them on save.
    /// The watcher thread starts even when nothing is watchable yet, so a
    /// standalone lxapp can attach later. A watcher failure is reported and
    /// ignored so the session still runs.
    pub fn watch_lxapps(&mut self, release: bool) {
        if self.watch.is_some() {
            return;
        }
        match super::lxapp_watch::LxAppWatch::spawn(
            self.state.clone(),
            super::lxapp_watch::LxAppWatchOptions { release },
        ) {
            Ok(watch) => self.watch = watch,
            Err(err) => eprintln!("⚠ lxapp auto-reload not started ({err:#})"),
        }
    }

    pub fn stop(mut self) -> Result<()> {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(operator) = self.state.operator.get() {
            operator.stop();
        }
        if let Some(watch) = self.watch.take()
            && !watch.join_within(WATCH_STOP_WITHIN)
        {
            eprintln!("[lingxia dev] an lxapp rebuild was still running; it ends with the session");
        }
        let result = if let Some(thread) = self.server_thread.take() {
            thread
                .join()
                .map_err(|_| anyhow!("dev server thread panicked"))
        } else {
            Ok(())
        };
        super::companion::finish(result, self.companion.as_ref())
    }
}

/// The watcher's share of the 5 s `lingxia dev stop` allows.
const WATCH_STOP_WITHIN: Duration = Duration::from_secs(2);

pub(super) struct SessionLogWriter {
    log: Mutex<super::log_store::RotatingLog>,
}

impl SessionLogWriter {
    pub(super) fn new(session: &DevLogSession) -> Result<Self> {
        Ok(Self {
            log: Mutex::new(super::log_store::RotatingLog::open(
                &session.log_file,
                lingxia_control_protocol::dev_session::log_files::MAX_LOG_BYTES,
            )?),
        })
    }

    pub(super) fn append_events(&self, events: &[DevSessionEvent]) -> Result<()> {
        let mut lines = Vec::new();
        for event in events {
            serde_json::to_writer(&mut lines, event).context("Failed to encode event line")?;
            lines.push(b'\n');
        }
        self.log
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .append(&lines)
    }
}

#[path = "companion_relay.rs"]
mod companion_relay;
#[path = "mock_control.rs"]
mod mock_control;
#[path = "operator_relay.rs"]
mod operator_relay;

#[derive(Default)]
struct HostTheme {
    preview: bool,
    saved: bool,
    current: Option<(PathBuf, Arc<crate::theme::LoadedTheme>)>,
    fault: Option<String>,
}

impl HostTheme {
    fn new_fault(&mut self, fault: String) -> Option<&str> {
        if self.fault.as_ref() == Some(&fault) {
            return None;
        }
        self.fault = Some(fault);
        self.fault.as_deref()
    }
}

pub(crate) struct DevServerState {
    pub(crate) project_root: PathBuf,
    /// This session's builds and the store it serves them from.
    output: super::session_output::SessionOutput,
    pub(crate) stop_flag: Arc<AtomicBool>,
    runtime_sender: Mutex<Option<(u64, Sender<DevSessionMessage>)>>,
    next_runtime_id: AtomicU64,
    pending_results: Mutex<std::collections::HashMap<String, Sender<DevSessionMessage>>>,
    /// Since when the runtime has reported the app in the background.
    app_background_since: Mutex<Option<Instant>>,
    /// Test-run cancels a background app could not take; sent when it comes back.
    held_cancels: Mutex<Vec<ControlRequest>>,
    command_lock: Mutex<()>,
    /// Held while an lxapp is rebuilt, and by a relayed `session.test` start
    /// until it is answered. A start may move the app onto an isolated
    /// profile, which closes and reopens it from its build output; a rebuild
    /// empties that output while it runs, so the two must not overlap.
    build_lock: Mutex<()>,
    /// When set (non-loopback bind), every peer must present this token in
    /// its `Hello` and HTTP requests must carry it as `?token=`.
    auth_token: Option<String>,
    /// A runtime peer failed token auth since the last successful runtime
    /// connection: an app built for another session. Folded into the "runtime is
    /// not connected" client error so the operator sees the cause on their side
    /// of the wire.
    runtime_rejected: AtomicBool,
    /// True for Runner / macOS / Windows: the launched UI *is* the session.
    end_on_runtime_gone: bool,
    /// Bumped on connect and on disconnect so an in-flight gone-timer is cancelled
    /// when a replacement runtime attaches during the grace window.
    runtime_epoch: AtomicU64,
    /// The `session.test` run relayed through this server that has not yet
    /// been seen to finish, with the time it was last polled.
    active_test_run: Mutex<Option<(String, Instant)>>,
    /// The active run whose runtime disconnected, with the disconnect time;
    /// restored as active if the runtime reconnects within the grace.
    interrupted_test_run: Mutex<Option<(String, Instant)>>,
    /// `session.watch.pause` leases holding the source watcher.
    watch_leases: Mutex<std::collections::HashMap<String, WatchLease>>,
    /// The build the connected runtime reported in its hello.
    runtime_build: Mutex<Option<lingxia_control_protocol::dev_session::PeerBuild>>,
    /// When the runtime connected, and whether it has since put its home on screen.
    runtime_presence: Mutex<(Option<Instant>, bool)>,
    /// The requirement each served GPU lxapp was last reported refused at, so a rebuild says so once.
    view_refused: Mutex<std::collections::HashMap<String, ViewWire>>,
    /// The session's companion, when one runs.
    companion: std::sync::OnceLock<Arc<super::companion::CompanionLink>>,
    /// Scenario owners with `function` rules installed in the companion.
    companion_owners: Mutex<std::collections::HashSet<String>>,
    /// Orders run preflight, explicit scenario changes and terminal cleanup.
    companion_scenario_lock: Mutex<()>,
    /// Mock selection owners the companion holds (`dev`, `test:<run>`).
    companion_mock_owners: Mutex<std::collections::HashSet<String>>,
    /// Orders a test run's mock changes and terminal cleanup.
    companion_mock_lock: Mutex<()>,
    /// The same for the `dev` owner, whose switch may wait for a rebuild.
    companion_dev_mock_lock: Mutex<()>,
    /// Owners whose cleanup was rejected or timed out. A later test must not
    /// run against companion state whose precedence is unknown.
    companion_cleanup_failed: Mutex<std::collections::HashSet<String>>,
    /// Held by the one change to who answers the app's calls (`session.mock.*`), and while a
    /// test run starts. Taken before the build and command locks.
    mock_change: Mutex<()>,
    /// Counts it being taken and given back: odd while it is held.
    mock_turns: AtomicU64,
    /// Disconnects whose leftovers in the companion still wait to be dropped. Counted with the
    /// connection's end, under the runtime lock.
    mock_cleanups: AtomicU64,
    /// Connections whose app still gets the session's mocks.
    mock_startups: AtomicU64,
    /// Each watched lxapp's last valid `mocks/`.
    mocks: Mutex<Vec<super::mocks::AppMocks>>,
    /// Held while one app's handlers go to the runtime and into `mocks`: a startup push must
    /// not put back what a save just replaced. Taken after `mock_change`.
    mock_loads: Mutex<()>,
    /// `--mock all` startup is held while an app's push has failed, until a save mends it.
    /// With the connection it was found on: one that is gone does not speak for its successor.
    mocks_gated: Mutex<(u64, bool)>,
    /// Those apps, and why. Changes, and is read for the gate, under `mock_loads`.
    mocks_failed: Mutex<BTreeMap<String, String>>,
    /// Lxapps whose last save under `mocks/` did not load, and why: what
    /// loaded before answers.
    mocks_refused: Mutex<BTreeMap<String, String>>,
    /// The mocks the app took last, by lxapp: a save made while no app was connected may turn
    /// out not to load.
    mocks_accepted: Mutex<BTreeMap<String, super::mocks::AppMocks>>,
    /// Lxapps that were attached and are not any more: a save still on its way is not loaded.
    detached: Mutex<std::collections::HashSet<String>>,
    /// Lxapps whose handlers were sent to the app, also when no answer said it took them.
    mocks_sent: Mutex<std::collections::HashSet<String>>,
    /// Logic runs without the mocks until a test run that outlived its connection ends.
    reload_owed: AtomicBool,
    /// Lxapps a standalone `lingxia dev listen` attached to this session.
    attached: Mutex<Vec<AttachedLxapp>>,
    /// Commands into the watcher thread. `None` until it is running.
    watch_commands: Mutex<Option<mpsc::Sender<super::lxapp_watch::WatchCmd>>>,
    /// `--release` this session was started with; an attach inherits it.
    watch_release: AtomicBool,
    /// Secret an attach must present. It is in a file only this user can
    /// read: a loopback peer may be any process on a USB-reversed device.
    attach_token: Mutex<Option<String>>,
    /// Lxapps this session keeps open: the one `listen --port` develops, and
    /// each attached one.
    presented: Mutex<Vec<Presented>>,
    /// Serializes opening presented lxapps, from an attach and a reconnect.
    present_lock: Mutex<()>,
    /// App ids rebuilt, or their theme saved, while the runtime could not take
    /// it. A reconnect restarts them.
    stale: Mutex<std::collections::BTreeSet<String>>,
    /// The dist hash of the bundle each lxapp last synced at a restart or page swap; absent
    /// while unknown, which always reloads.
    synced: Mutex<BTreeMap<String, String>>,
    /// What keeps each lxapp's theme from applying, as the terminal already names it.
    theme_faults: Mutex<BTreeMap<String, String>>,
    host_source: std::sync::OnceLock<Option<super::host_theme::HostSource>>,
    // Reconnecting pages still need the last good pack while a save is broken.
    host_theme: Mutex<HostTheme>,
    /// The app did not take the last host theme.
    host_theme_owed: AtomicBool,
    /// `--installed`: the app was not built by this session, so a View that cannot render
    /// its GPU lxapps ends the session instead of waiting for a rebuild.
    installed_host: AtomicBool,
    /// Why an `--installed` session ended at the app's hello.
    installed_refusal: Mutex<Option<String>>,
    /// Mobile dev-bridge pairing & mutual auth state (`Some` for mobile hosts).
    pairing: std::sync::OnceLock<Arc<PairingServerState>>,
    /// The dialog operator; set by a platform that has one.
    operator: std::sync::OnceLock<Arc<super::operator::DialogOperator>>,
    presentations: std::sync::OnceLock<Arc<super::operator::present::Presentations>>,
    /// The capabilities the connected runtime declared in its hello.
    runtime_capabilities: Mutex<Vec<String>>,
}

pub(crate) struct PairingServerState {
    pub(crate) identity: lingxia_control_protocol::dev_pairing::CliIdentity,
    pub(crate) devices: super::pairing::PairedDevicesStore,
    pub(crate) host_id: Mutex<Option<String>>,
    pub(crate) platform_filter: Option<String>,
    pub(crate) device_filter: Option<String>,
    pub(crate) bootstrap: Mutex<Option<super::pairing::ActiveBootstrap>>,
    pub(crate) pairing_open: AtomicBool,
    pub(crate) failed_attempts: std::sync::atomic::AtomicU32,
    pub(crate) pin_prompt_tx: Mutex<std::sync::mpsc::Sender<super::pairing::PinPromptRequest>>,
    pub(crate) paired_done_tx: Mutex<std::sync::mpsc::Sender<(String, String)>>,
    pub(crate) bound_device: Mutex<Option<(String, String)>>,
    pub(crate) mdns: Mutex<Option<super::pairing::MdnsAdvertiser>>,
}

impl PairingServerState {
    pub(crate) fn new(
        identity: lingxia_control_protocol::dev_pairing::CliIdentity,
        devices: super::pairing::PairedDevicesStore,
        host_id: Option<String>,
        platform_filter: Option<String>,
        device_filter: Option<String>,
        pin_prompt_tx: std::sync::mpsc::Sender<super::pairing::PinPromptRequest>,
        paired_done_tx: std::sync::mpsc::Sender<(String, String)>,
    ) -> Self {
        Self {
            identity,
            devices,
            host_id: Mutex::new(host_id),
            platform_filter,
            device_filter,
            bootstrap: Mutex::new(None),
            pairing_open: AtomicBool::new(false),
            failed_attempts: std::sync::atomic::AtomicU32::new(0),
            pin_prompt_tx: Mutex::new(pin_prompt_tx),
            paired_done_tx: Mutex::new(paired_done_tx),
            bound_device: Mutex::new(None),
            mdns: Mutex::new(None),
        }
    }

    pub(crate) fn set_bootstrap(&self, token: String) {
        *self.bootstrap.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(super::pairing::ActiveBootstrap { token, used: false });
    }

    pub(crate) fn open_pairing_window(&self) {
        self.pairing_open.store(true, Ordering::Release);
        self.failed_attempts.store(0, Ordering::Release);
        if let Some(adv) = self.mdns.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            adv.update_pairing_open(true);
        }
    }

    pub(crate) fn request_pin_from_user(
        &self,
        device_name: &str,
        platform: &str,
    ) -> Option<String> {
        let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
        let req = super::pairing::PinPromptRequest {
            device_name: device_name.to_string(),
            platform: platform.to_string(),
            reply: reply_tx,
        };
        let sent = self
            .pin_prompt_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(req)
            .is_ok();
        if !sent {
            return None;
        }
        reply_rx
            .recv_timeout(Duration::from_secs(120))
            .ok()
            .flatten()
    }

    fn close_pairing_window_mdns(&self) {
        if let Some(adv) = self.mdns.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            adv.update_pairing_open(false);
        }
    }

    fn matches_device_filter(&self, device_id: &str, device_name: &str) -> bool {
        let Some(filter) = self.device_filter.as_deref() else {
            return true;
        };
        let f = filter.trim();
        if f.is_empty() {
            return true;
        }
        device_id == f || device_id.starts_with(f) || device_name.eq_ignore_ascii_case(f)
    }

    /// Binds the session to `device_id` until the returned claim drops, however the
    /// connection ends.
    fn claim_device(&self, device_id: &str, device_name: &str) -> Result<DeviceClaim<'_>, String> {
        if !self.matches_device_filter(device_id, device_name) {
            return Err(format!(
                "This session is restricted to device '{}'; '{}' ({}) is not allowed.",
                self.device_filter.as_deref().unwrap_or_default(),
                device_name,
                &device_id[..device_id.len().min(8)]
            ));
        }
        self.bind_device(device_id, device_name)
    }

    /// Binds without the `--device` filter.
    fn bind_device(&self, device_id: &str, device_name: &str) -> Result<DeviceClaim<'_>, String> {
        let mut guard = self.bound_device.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((bound_id, bound_name)) = guard.as_ref()
            && bound_id != device_id
        {
            return Err(format!(
                "This session is already bound to '{bound_name}' ({}). \
                 Start a separate session or pass `--device` to select this device.",
                &bound_id[..bound_id.len().min(8)]
            ));
        }
        *guard = Some((device_id.to_string(), device_name.to_string()));
        Ok(DeviceClaim {
            pairing: self,
            device_id: device_id.to_string(),
        })
    }

    /// Spends the bootstrap token only once the device is bound, so a rejected claim
    /// leaves it for the retry. `proves` checks the device's proof against the token.
    /// The `--device` filter does not apply: it names the device as the CLI sees it (an
    /// adb serial, a CoreDevice UUID), and the token, handed only to the launch on that
    /// device, already proves which one it is.
    fn redeem_bootstrap(
        &self,
        device_id: &str,
        device_name: &str,
        proves: impl FnOnce(&str) -> bool,
    ) -> Result<(DeviceClaim<'_>, String), BootstrapRejection> {
        let mut bootstrap = self.bootstrap.lock().unwrap_or_else(|e| e.into_inner());
        let Some(bs) = bootstrap
            .as_mut()
            .filter(|bs| !bs.used && proves(&bs.token))
        else {
            return Err(BootstrapRejection::Token);
        };
        let claim = self
            .bind_device(device_id, device_name)
            .map_err(BootstrapRejection::Claim)?;
        bs.used = true;
        Ok((claim, bs.token.clone()))
    }

    fn release_device(&self, device_id: &str) {
        let mut guard = self.bound_device.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().is_some_and(|(id, _)| id == device_id) {
            *guard = None;
        }
    }
}

enum BootstrapRejection {
    Token,
    Claim(String),
}

/// A device's hold on its session; see [`PairingServerState::claim_device`].
struct DeviceClaim<'a> {
    pairing: &'a PairingServerState,
    device_id: String,
}

impl Drop for DeviceClaim<'_> {
    fn drop(&mut self) {
        self.pairing.release_device(&self.device_id);
    }
}

#[derive(Clone)]
struct Presented {
    app_id: String,
    /// Opened since it was presented. The first open restarts it, so an
    /// instance left from earlier shows the new build.
    shown: bool,
}

/// An lxapp this session builds and serves from outside `lingxia.yaml`.
#[derive(Clone)]
struct AttachedLxapp {
    app_id: String,
    source: PathBuf,
    release: bool,
}

/// Removes the attach when the listen connection ends, including on panic
/// after the lxapp was registered.
struct DetachOnDrop<'a> {
    state: &'a Arc<DevServerState>,
    app_id: String,
}

impl Drop for DetachOnDrop<'_> {
    fn drop(&mut self) {
        self.state.detach_attached(&self.app_id);
        DevServerState::unload_mocks(self.state, &self.app_id);
    }
}

/// One `session.watch.pause` lease.
#[derive(Debug, Clone)]
struct WatchLease {
    expires: Instant,
    ttl: Duration,
    /// A run whose terminal state releases the lease.
    run_id: Option<String>,
}

/// Longest lease a client may ask for; it renews, it does not park.
const MAX_WATCH_LEASE: Duration = Duration::from_secs(600);

impl DevServerState {
    fn new(
        project_root: PathBuf,
        output: super::session_output::SessionOutput,
        stop_flag: Arc<AtomicBool>,
        auth_token: Option<String>,
        end_on_runtime_gone: bool,
    ) -> Self {
        Self {
            project_root,
            output,
            stop_flag,
            runtime_sender: Mutex::new(None),
            next_runtime_id: AtomicU64::new(1),
            pending_results: Mutex::new(std::collections::HashMap::new()),
            app_background_since: Mutex::new(None),
            held_cancels: Mutex::new(Vec::new()),
            command_lock: Mutex::new(()),
            build_lock: Mutex::new(()),
            auth_token,
            runtime_rejected: AtomicBool::new(false),
            end_on_runtime_gone,
            runtime_epoch: AtomicU64::new(0),
            active_test_run: Mutex::new(None),
            interrupted_test_run: Mutex::new(None),
            watch_leases: Mutex::new(std::collections::HashMap::new()),
            runtime_build: Mutex::new(None),
            runtime_presence: Mutex::new((None, false)),
            view_refused: Mutex::new(std::collections::HashMap::new()),
            companion: std::sync::OnceLock::new(),
            companion_owners: Mutex::new(std::collections::HashSet::new()),
            companion_scenario_lock: Mutex::new(()),
            companion_mock_owners: Mutex::new(std::collections::HashSet::new()),
            companion_mock_lock: Mutex::new(()),
            companion_dev_mock_lock: Mutex::new(()),
            companion_cleanup_failed: Mutex::new(std::collections::HashSet::new()),
            mock_change: Mutex::new(()),
            mock_turns: AtomicU64::new(0),
            mock_cleanups: AtomicU64::new(0),
            mock_startups: AtomicU64::new(0),
            mocks: Mutex::new(Vec::new()),
            mock_loads: Mutex::new(()),
            mocks_gated: Mutex::new((0, false)),
            mocks_failed: Mutex::new(BTreeMap::new()),
            mocks_refused: Mutex::new(BTreeMap::new()),
            mocks_accepted: Mutex::new(BTreeMap::new()),
            detached: Mutex::new(std::collections::HashSet::new()),
            mocks_sent: Mutex::new(std::collections::HashSet::new()),
            reload_owed: AtomicBool::new(false),
            attached: Mutex::new(Vec::new()),
            watch_commands: Mutex::new(None),
            watch_release: AtomicBool::new(false),
            attach_token: Mutex::new(None),
            presented: Mutex::new(Vec::new()),
            present_lock: Mutex::new(()),
            stale: Mutex::new(std::collections::BTreeSet::new()),
            synced: Mutex::new(BTreeMap::new()),
            theme_faults: Mutex::new(BTreeMap::new()),
            host_source: std::sync::OnceLock::new(),
            host_theme: Mutex::new(HostTheme::default()),
            host_theme_owed: AtomicBool::new(false),
            installed_host: AtomicBool::new(false),
            installed_refusal: Mutex::new(None),
            pairing: std::sync::OnceLock::new(),
            operator: std::sync::OnceLock::new(),
            presentations: std::sync::OnceLock::new(),
            runtime_capabilities: Mutex::new(Vec::new()),
        }
    }

    fn lock_attached(&self) -> std::sync::MutexGuard<'_, Vec<AttachedLxapp>> {
        self.attached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn set_watch_commands(&self, sender: mpsc::Sender<super::lxapp_watch::WatchCmd>) {
        *self
            .watch_commands
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(sender);
    }

    pub(super) fn clear_watch_commands(&self) {
        *self
            .watch_commands
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    fn watch_sender(&self) -> Option<mpsc::Sender<super::lxapp_watch::WatchCmd>> {
        self.watch_commands
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(super) fn set_watch_build(&self, release: bool) {
        self.watch_release.store(release, Ordering::Release);
    }

    fn attach_authorized(&self, presented: Option<&str>) -> bool {
        let expected = self
            .attach_token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        expected.is_some() && expected.as_deref() == presented
    }

    fn attached_spec(&self, app_id: &str) -> Option<AttachedLxapp> {
        self.lock_attached()
            .iter()
            .find(|item| item.app_id == app_id)
            .cloned()
    }

    /// Where this session builds `app_id`, attached or the project's own.
    pub(crate) fn build_dir(&self, app_id: &str) -> PathBuf {
        self.output.build_dir(app_id)
    }

    fn store(&self) -> PathBuf {
        self.output.store()
    }

    fn insert_attached(&self, spec: AttachedLxapp) -> Result<()> {
        {
            let mut attached = self.lock_attached();
            if attached.iter().any(|item| item.app_id == spec.app_id) {
                return Err(anyhow!(
                    "{} is already attached. Stop the other `lingxia dev --session` first.",
                    spec.app_id
                ));
            }
            self.lock_detached().remove(&spec.app_id);
            attached.push(spec);
        }
        self.publish_attached();
        Ok(())
    }

    /// The session output lists the attached lxapps, so `lxdev` in one's directory finds this
    /// session and runs its tests against that lxapp.
    fn publish_attached(&self) {
        let attached: Vec<_> = self
            .lock_attached()
            .iter()
            .map(
                |item| lingxia_control_protocol::dev_session::broker::AttachedLxApp {
                    app_id: item.app_id.clone(),
                    path: item.source.to_string_lossy().into_owned(),
                },
            )
            .collect();
        let root = self.output.root();
        if let Err(err) =
            lingxia_control_protocol::dev_session::broker::write_attached(root, &attached)
        {
            eprintln!(
                "⚠ Could not list the attached lxapps in {} ({err}); `lxdev` in their directories will not find this session.",
                root.display()
            );
        }
    }

    fn detach_attached(&self, app_id: &str) {
        {
            let mut attached = self.lock_attached();
            attached.retain(|item| item.app_id != app_id);
            self.lock_detached().insert(app_id.to_string());
        }
        self.publish_attached();
        self.close_presented(app_id);
        let _ = super::lxapp_manifest::remove_manifest(&self.store(), app_id);
        self.output.remove_app(app_id);
        if let Some(sender) = self.watch_sender() {
            let _ = sender.send(super::lxapp_watch::WatchCmd::Remove(app_id.to_string()));
        }
    }

    /// An attached lxapp's handlers, before it opens. Like at the session's
    /// start, a `mocks/` that is not valid is an error.
    fn load_attached_mocks(&self, app_id: &str, source: &Path) -> Result<()> {
        let root = super::mocks::root_for(source);
        // An earlier attachment's may still be there, or on their way.
        let left = self.has_mocks(app_id);
        if super::mocks::load_app(app_id, &root)?.is_none() && !left {
            return Ok(());
        }
        match self.reload_mocks(app_id, &root) {
            MocksReload::Done => Ok(()),
            MocksReload::Refused => Err(anyhow!(
                "its mocks/ cannot be loaded: {}",
                self.mock_load_errors()
                    .remove(app_id)
                    .unwrap_or_else(|| "the app refused it".into())
            )),
            MocksReload::Later => Err(anyhow!(
                "its mocks/ cannot be loaded now: a test run or another mock change is active, or the app is in the background; attach it again after that"
            )),
        }
    }

    /// A detached lxapp's handlers are not a later attachment's. They go once
    /// no test run or other change needs them to stay.
    fn unload_mocks(state: &Arc<Self>, app_id: &str) {
        let (state, app_id) = (Arc::clone(state), app_id.to_string());
        thread::spawn(move || {
            while !state.try_unload_mocks(&app_id) {
                thread::sleep(Duration::from_millis(500));
            }
        });
    }

    /// Whether a detached lxapp's handlers are gone, or a new attachment's.
    fn try_unload_mocks(&self, app_id: &str) -> bool {
        {
            // A save that was on its way is through.
            let _loads = self.lock_mock_loads();
            if !self.lock_detached().contains(app_id) {
                return true;
            }
            if !self.has_mocks(app_id) {
                self.forget_mocks(app_id);
                return true;
            }
        }
        if self.test_run_active() || self.app_is_away() {
            return false;
        }
        let Some(_change) = self.hold_mock_changes() else {
            return false;
        };
        if self.test_run_active() || !self.drop_detached_mocks(app_id) {
            return false;
        }
        // Logic may have waited for this one alone.
        if self.mocks_gated()
            && let Some(runtime) = self.runtime_entry()
        {
            self.release_mock_gate(&runtime, LOGIC_RESTART_WAIT);
        }
        true
    }

    fn has_mocks(&self, app_id: &str) -> bool {
        self.lock_mocks().iter().any(|app| app.app_id == app_id)
            || self.lock_mocks_sent().contains(app_id)
    }

    /// Drop a detached lxapp's handlers, here and in the app. The caller holds
    /// changes and no test run is active. False when the app is away.
    fn drop_detached_mocks(&self, app_id: &str) -> bool {
        let _loads = self.lock_mock_loads();
        if !self.lock_detached().contains(app_id) || !self.has_mocks(app_id) {
            return true;
        }
        if self.runtime_sender().is_some()
            && let Err(error) = self.runtime_request(
                lingxia_control_protocol::methods::session::network::MOCK_UNLOAD,
                serde_json::json!({ "appid": app_id }),
                Duration::from_secs(10),
            )
        {
            if error.is::<AppInBackground>() {
                return false;
            }
            eprintln!("[lingxia dev] the mocks of {app_id} were not dropped: {error:#}");
        }
        self.lock_mocks().retain(|app| app.app_id != app_id);
        self.forget_mocks(app_id);
        true
    }

    fn forget_mocks(&self, app_id: &str) {
        self.lock_mocks_failed().remove(app_id);
        self.lock_mocks_refused().remove(app_id);
        self.lock_mocks_accepted().remove(app_id);
        self.lock_mocks_sent().remove(app_id);
    }

    fn lock_mocks_sent(&self) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
        self.mocks_sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_detached(&self) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
        self.detached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_mocks_accepted(
        &self,
    ) -> std::sync::MutexGuard<'_, BTreeMap<String, super::mocks::AppMocks>> {
        self.mocks_accepted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether Logic waits for mocks that did not get through. A change of it
    /// holds only for the newest connection that said so.
    fn mocks_gated(&self) -> bool {
        self.mocks_gated
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .1
    }

    fn set_mocks_gated(&self, runtime_id: u64, gated: bool) {
        let mut now = self
            .mocks_gated
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if runtime_id >= now.0 {
            *now = (runtime_id, gated);
        }
    }

    fn lock_mocks(&self) -> std::sync::MutexGuard<'_, Vec<super::mocks::AppMocks>> {
        self.mocks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Bundle and validate every watched lxapp's `mocks/` and print the
    /// `Mock:` line. An invalid `mocks/` fails the session start.
    pub(crate) fn prepare_mocks(&self) -> Result<()> {
        let baseline = super::mocks::baseline();
        let roots = super::lxapp_watch::discover_watch_roots(&self.project_root)?;
        let mut loaded = Vec::new();
        let mut lines = Vec::new();
        for root in &roots {
            let mocks_root = super::mocks::root_for(&root.path);
            match super::mocks::load_app(&root.app_id, &mocks_root)
                .with_context(|| format!("lxapp {} ({})", root.app_id, mocks_root.display()))?
            {
                Some(app) => {
                    lines.push((root.app_id.clone(), app.summary(baseline)));
                    loaded.push(app);
                }
                None => {
                    lines.push((root.app_id.clone(), super::mocks::no_mocks_line(baseline)));
                }
            }
        }
        let functions = self.companion_mock_summary();
        for (app_id, line) in &lines {
            let prefix = if lines.len() > 1 {
                format!("{app_id}: ")
            } else {
                String::new()
            };
            let functions = functions
                .as_deref()
                .map(|text| format!(" · {text}"))
                .unwrap_or_default();
            println!("  Mock:     {prefix}{line}{functions}");
        }
        *self.lock_mocks() = loaded;
        Ok(())
    }

    /// `functions 7/12 mocked` when the companion switches mocks.
    fn companion_mock_summary(&self) -> Option<String> {
        let link = self.companion.get()?;
        if !link.supports(lingxia_control_protocol::dev_session::capabilities::MOCK) {
            return None;
        }
        let status = link
            .request(
                lingxia_control_protocol::mock::companion::STATUS,
                Some(serde_json::json!({})),
                Duration::from_secs(15),
            )
            .ok()??;
        let status: lingxia_control_protocol::mock::companion::StatusResult =
            serde_json::from_value(status).ok()?;
        Some(format!(
            "functions {}/{} mocked",
            status.mocked, status.total
        ))
    }

    /// Send one request to the connected runtime and wait for its answer.
    fn runtime_request(
        &self,
        method: &str,
        params: serde_json::Value,
        timeout: Duration,
    ) -> Result<serde_json::Value> {
        let runtime = self
            .runtime_entry()
            .ok_or_else(|| anyhow!("the runtime is not connected"))?;
        self.request_from(&runtime, method, params, timeout)
    }

    /// [`runtime_request`](Self::runtime_request) for one connection, never
    /// the one that replaced it.
    fn request_from(
        &self,
        (id, _): &(u64, Sender<DevSessionMessage>),
        method: &str,
        params: serde_json::Value,
        timeout: Duration,
    ) -> Result<serde_json::Value> {
        if self.current_runtime_id() != Some(*id) {
            return Err(anyhow!("the runtime reconnected"));
        }
        let Some(wait) = self.exchange(*id, method, params, timeout) else {
            return Err(anyhow!("the runtime disconnected"));
        };
        match wait {
            RelayWait::Answered(message) => match *message {
                DevSessionMessage::Response(response) => match response.error {
                    Some(error) => Err(RefusedByApp(error.message).into()),
                    None => Ok(response.result.unwrap_or_default()),
                },
                _ => Err(anyhow!("unexpected response to {method}")),
            },
            RelayWait::Background => Err(AppInBackground.into()),
            RelayWait::TimedOut | RelayWait::Disconnected => Err(anyhow!("{method} got no answer")),
        }
    }

    /// Send one request to the runtime connection `runtime_id` and wait for
    /// what comes of it; `None` when that is not connected any more.
    fn exchange(
        &self,
        runtime_id: u64,
        method: &str,
        params: serde_json::Value,
        timeout: Duration,
    ) -> Option<RelayWait> {
        let id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = mpsc::channel();
        let request = DevSessionMessage::Request(ControlRequest {
            id: id.clone(),
            method: method.to_string(),
            params: Some(params),
        });
        let wait = self
            .send_to_current(runtime_id, &id, tx, request)
            .then(|| self.await_runtime(&rx, timeout));
        let _ = self.take_pending_result(&id);
        wait
    }

    /// Push one lxapp's mocks to the runtime. Kept well under the runtime's
    /// 30 s startup idle window, which each load re-arms.
    fn push_mocks(
        &self,
        runtime: &(u64, Sender<DevSessionMessage>),
        app: &super::mocks::AppMocks,
    ) -> Result<serde_json::Value> {
        self.lock_mocks_sent().insert(app.app_id.clone());
        self.request_from(
            runtime,
            lingxia_control_protocol::methods::session::network::MOCK_LOAD,
            app.load_params(super::mocks::baseline()),
            Duration::from_secs(10),
        )
    }

    /// Load every app's mocks, then release Logic startup. The loads come
    /// before the wait for the last connection's leftovers in the companion,
    /// which stays within the app's own wait for its mocks. For a connection's
    /// start only: that cleanup needs the change a caller may hold.
    fn push_all_mocks(&self, runtime: &(u64, Sender<DevSessionMessage>)) {
        let apps: Vec<String> = {
            let _loads = self.lock_mock_loads();
            let mocks = self.lock_mocks();
            mocks.iter().map(|app| app.app_id.clone()).collect()
        };
        if !self.push_mocks_of(runtime, apps) {
            return;
        }
        if !self.await_mock_cleanup(Duration::from_secs(20)) {
            eprintln!(
                "[lingxia dev] the companion still drops the mocks of the last connection; the app starts before it is through"
            );
        }
        // What a run of the last process selected is above the session's.
        self.settle_test_runs(runtime);
        self.release_mock_gate(runtime, LOGIC_RESTART_WAIT);
    }

    /// Load what the app did not take or answer to, and no other: the
    /// handlers that are there keep their state. The caller holds changes, and
    /// waits this long for restarts.
    fn push_failed_mocks(&self, runtime: &(u64, Sender<DevSessionMessage>), wait: Duration) {
        let failed = self.lock_mocks_failed().keys().cloned().collect();
        if self.push_mocks_of(runtime, failed) {
            self.release_mock_gate(runtime, wait);
        }
    }

    /// Load these apps' mocks. False when the connection is another by now.
    fn push_mocks_of(&self, runtime: &(u64, Sender<DevSessionMessage>), apps: Vec<String>) -> bool {
        for app_id in apps {
            let _loads = self.lock_mock_loads();
            // As it is by now: a save may have replaced or removed it.
            let app = self
                .lock_mocks()
                .iter()
                .find(|app| app.app_id == app_id)
                .cloned();
            let Some(app) = app else {
                continue;
            };
            let mut pushed = self.push_mocks(runtime, &app);
            let mut taken = app;
            // Saved while no app was there to refuse it: the last it took goes on answering.
            let refused = pushed
                .as_ref()
                .err()
                .filter(|error| error.is::<RefusedByApp>())
                .map(|error| format!("{error:#}"));
            let accepted = self.lock_mocks_accepted().get(&app_id).cloned();
            if let (Some(refused), Some(accepted)) = (refused, accepted) {
                pushed = self.push_mocks(runtime, &accepted);
                if pushed.is_ok() {
                    eprintln!(
                        "[lingxia dev] mocks of {app_id} rejected by the runtime — {refused}; the last valid ones keep answering"
                    );
                    self.lock_mocks_refused().insert(app_id.clone(), refused);
                    let mut mocks = self.lock_mocks();
                    mocks.retain(|app| app.app_id != app_id);
                    mocks.push(accepted.clone());
                    taken = accepted;
                }
            }
            if self.current_runtime_id() != Some(runtime.0) {
                // Its successor has a push of its own, and what failed here is not its.
                return false;
            }
            self.note_mock_load(&app_id, pushed.as_ref().err());
            match pushed {
                Ok(_) => {
                    self.lock_mocks_accepted().insert(app_id, taken);
                }
                Err(error) => eprintln!(
                    "[lingxia dev] mocks of {app_id} not loaded into the runtime: {error:#}"
                ),
            }
        }
        true
    }

    /// Let Logic start once no app's mocks are missing. Under `--mock all` an
    /// incomplete load must keep it gated. Returns when Logic that had not
    /// waited, or had given up, runs under the mocks as well; when it does not
    /// yet, the gate stays for the next test start to ask again.
    fn release_mock_gate(&self, runtime: &(u64, Sender<DevSessionMessage>), wait: Duration) {
        {
            let _loads = self.lock_mock_loads();
            if self.current_runtime_id() != Some(runtime.0) {
                return;
            }
            // A save may have mended meanwhile what failed at first.
            let gated = !self.lock_mocks_failed().is_empty()
                && super::mocks::baseline() == Some(lingxia_control_protocol::mock::MockMode::All);
            self.set_mocks_gated(runtime.0, gated);
            if gated {
                eprintln!(
                    "[lingxia dev] mock initialization failed; Logic stays gated under --mock all until mocks/ reloads cleanly"
                );
                return;
            }
        }
        let deadline = Instant::now() + wait;
        loop {
            let ready = self.request_from(
                runtime,
                lingxia_control_protocol::methods::session::network::MOCK_READY,
                serde_json::json!({ "baseline": super::mocks::baseline() }),
                Duration::from_secs(10),
            );
            if let Ok(ready) = &ready {
                self.reload_owed
                    .store(ready["reloadOwed"] == true, Ordering::SeqCst);
            }
            match ready {
                Ok(ready) if ready["reloadOwed"] == true => {
                    // The test run that outlived its connection ends first.
                    self.set_mocks_gated(runtime.0, true);
                    return;
                }
                Ok(ready) if ready["restarting"] != true => return,
                Ok(_) if Instant::now() >= deadline => {
                    self.set_mocks_gated(runtime.0, true);
                    eprintln!(
                        "[lingxia dev] Logic still restarts under the mocks; a test starts after it"
                    );
                    return;
                }
                Ok(_) => thread::sleep(Duration::from_millis(250)),
                Err(error) => {
                    // The app's return to the foreground or the next save tries again.
                    self.set_mocks_gated(runtime.0, true);
                    if self.current_runtime_id() == Some(runtime.0) {
                        eprintln!(
                            "[lingxia dev] mock initialization was not acknowledged: {error:#}"
                        );
                    }
                    return;
                }
            }
        }
    }

    /// A test run that outlived its connection kept Logic from the mocks: see
    /// it end, however it does, and start Logic again then.
    fn follow_owed_reload(&self, runtime: &(u64, Sender<DevSessionMessage>)) {
        while self.reload_owed.load(Ordering::SeqCst)
            && self.current_runtime_id() == Some(runtime.0)
        {
            thread::sleep(Duration::from_secs(1));
            if self.settle_between_changes(runtime) {
                self.push_missed_mocks();
            }
        }
    }

    /// The app is back from the background, or its test run is over: load what
    /// it did not answer to, and start again what waited for the run's end.
    fn push_missed_mocks(&self) {
        let missed = || !self.lock_mocks_failed().is_empty() || self.mocks_gated();
        if !missed() || self.test_run_active() {
            return;
        }
        let Some(_change) = self.hold_mock_changes() else {
            return;
        };
        if let Some(runtime) = self.runtime_entry()
            && missed()
            && !self.test_run_active()
        {
            self.push_failed_mocks(&runtime, LOGIC_RESTART_WAIT);
        }
    }

    /// The connected app says which test run it has. What another left behind
    /// is over: it ended unseen, or with the process it ran in.
    fn settle_test_runs(&self, runtime: &(u64, Sender<DevSessionMessage>)) -> LiveRun {
        let followed = self.lock_active_test_run().clone();
        if followed.is_none() && !self.companion_has_runs() {
            return LiveRun::None;
        }
        let mut active = match self.request_from(
            runtime,
            lingxia_control_protocol::methods::session::test::ACTIVE,
            serde_json::json!({}),
            Duration::from_secs(10),
        ) {
            Ok(active) => active,
            Err(error) => return LiveRun::Unknown(format!("{error:#}")),
        };
        let run = active["run"].take();
        let live = run["run_id"].as_str();
        if let Some((run_id, _)) = followed
            && live != Some(run_id.as_str())
        {
            self.settle_watch_leases(&run_id, false);
            let mut active = self.lock_active_test_run();
            if active.as_ref().is_some_and(|(id, _)| *id == run_id) {
                *active = None;
            }
            drop(active);
            if let Some(presentations) = self.presentations.get() {
                presentations.end_run(&run_id);
            }
            if let Some(operator) = self.operator.get() {
                operator.release_run(&run_id, None);
            }
        }
        self.drop_ended_runs(live);
        if live.is_none() {
            LiveRun::None
        } else {
            LiveRun::Active(run)
        }
    }

    /// A saved lxapp `theme.json`: checked, shipped in the build so pages opened later read it,
    /// then pushed to the open pages and chrome. A failing theme keeps the last good one; a
    /// deleted one gives way to the host's or the default.
    pub(crate) fn reload_theme(&self, app_id: &str, root: &Path) {
        let file = root.join(crate::theme::THEME_PATH);
        let loaded = file
            .is_file()
            .then(|| crate::theme::load_lxapp_whole(&file))
            .transpose();
        let (pack, fonts) = match loaded {
            Ok(Some(theme)) => (Some(theme.pack), theme.fonts),
            Ok(None) => (None, Vec::new()),
            Err(error) => {
                let fault = self.theme_fault(app_id, format!("{error:#}"));
                eprintln!("  ✗ theme of {app_id}: {fault}\n  the last good theme stays");
                return;
            }
        };
        // GPU pages take the steps from the pack; the tokens serve editors and WebView builds.
        let tokens_changed = match crate::theme::tokens::write_changed(root) {
            Ok(changed) => {
                self.lock_theme_faults().remove(app_id);
                changed
            }
            Err(error) => {
                let fault = self.theme_fault(app_id, format!("{error:#}"));
                eprintln!("  ✗ tokens of {app_id}: {fault}");
                false
            }
        };
        let build_dir = self.build_dir(app_id);
        let output = build_dir.join(crate::theme::THEME_PATH);
        let previous_pack = std::fs::read_to_string(&output)
            .ok()
            .and_then(|text| serde_json::from_str::<lingxia_theme::Pack>(&text).ok());
        let webview_css_changed = tokens_changed
            || previous_pack
                .as_ref()
                .zip(pack.as_ref())
                .is_some_and(|(prev, pack)| prev.colors.keys().ne(pack.colors.keys()));
        // Fonts first: a page never reads a theme whose fonts are not beside it.
        let shipped = crate::theme::place_fonts(&build_dir, &fonts)
            .and_then(|()| match &pack {
                Some(pack) => serde_json::to_string(pack)
                    .map_err(anyhow::Error::from)
                    .and_then(|text| {
                        std::fs::write(&output, text)
                            .with_context(|| format!("write {}", output.display()))
                    }),
                None if output.exists() => std::fs::remove_file(&output)
                    .with_context(|| format!("remove {}", output.display())),
                None => Ok(()),
            })
            .and_then(|()| self.refresh_manifests(app_id));
        if let Err(error) = shipped {
            eprintln!("  ✗ theme of {app_id} not shipped: {error:#}");
            return;
        }
        self.push_theme(
            Some(app_id),
            pack.as_ref(),
            None,
            &format!("theme of {app_id}"),
        );
        if webview_css_changed && let Some(pages) = super::webview_swap::all_pages(root, &build_dir)
        {
            match self.rebuild_webview_pages(app_id, root, false, &pages) {
                Ok(true) => {
                    let paths: Vec<String> = pages
                        .iter()
                        .map(|page| super::gpu_swap::page_path(page))
                        .collect();
                    if let Err(error) = self.reload_web_pages(app_id, &paths) {
                        eprintln!("  ✗ WebView theme reload of {app_id}: {error:#}");
                    }
                }
                Ok(false) => {}
                Err(error) => eprintln!("  ✗ WebView theme rebuild of {app_id}: {error:#}"),
            }
        }
    }

    fn lock_host_theme(&self) -> std::sync::MutexGuard<'_, HostTheme> {
        self.host_theme
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The font `name` of the host's theme, as long as its file is still the one that was pushed.
    fn host_font(&self, name: &str) -> Option<Vec<u8>> {
        let theme = self.lock_host_theme().current.as_ref()?.1.clone();
        let font = theme.fonts.iter().find(|font| font.name.as_str() == name)?;
        font.read().ok()
    }

    fn lock_theme_faults(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.theme_faults
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `fault` of `app_id`'s theme in full the first time, and as a reminder while it stays the same.
    fn theme_fault(&self, app_id: &str, fault: String) -> String {
        let named = self
            .lock_theme_faults()
            .insert(app_id.to_owned(), fault.clone());
        if named.as_ref() == Some(&fault) {
            return "still does not pass, as named above".to_owned();
        }
        fault
    }

    /// Whether `app_id` cannot be built for the fault its saved theme was already reported with.
    pub(crate) fn theme_refused(&self, app_id: &str, root: &Path) -> bool {
        let Some(named) = self.lock_theme_faults().get(app_id).cloned() else {
            return false;
        };
        // The check the build itself runs: a theme it extends may have been saved since.
        let refused = crate::theme::tokens::write_changed(root)
            .is_err_and(|error| format!("{error:#}") == named);
        if !refused {
            self.lock_theme_faults().remove(app_id);
        }
        refused
    }

    pub(super) fn host_source(&self) -> Result<Option<&super::host_theme::HostSource>> {
        if let Some(source) = self.host_source.get() {
            return Ok(source.as_ref());
        }
        let source = super::host_theme::HostSource::resolve(&self.project_root)?;
        Ok(self.host_source.get_or_init(|| source).as_ref())
    }

    fn load_host_theme(&self) -> Result<Option<(PathBuf, crate::theme::LoadedTheme)>> {
        match self.host_source()? {
            Some(source) => source.load(),
            None => Ok(None),
        }
    }

    pub(crate) fn reload_host_theme(&self) {
        self.sync_host_theme(false);
    }

    pub(crate) fn push_host_theme(&self) {
        self.sync_host_theme(true);
    }

    fn sync_host_theme(&self, connecting: bool) {
        let mut host = self.lock_host_theme();
        let label = if host.preview { "theme" } else { "host theme" };
        if connecting
            && !host.saved
            && super::host_theme::file().is_none()
            && self
                .project_root
                .join(crate::config::HOST_CONFIG_FILE)
                .is_file()
        {
            // A host build already carries its project's theme.
            return;
        }
        match self.load_host_theme() {
            Ok(theme) => {
                host.fault = None;
                host.saved |= !connecting;
                host.current = theme.map(|(path, theme)| (path, Arc::new(theme)));
            }
            Err(error) => {
                if let Some(fault) = host.new_fault(format!("{error:#}")) {
                    eprintln!("  ✗ {label}: {fault}\n  the last good theme stays");
                }
                if !connecting {
                    return;
                }
            }
        }
        let current = host.current.clone();
        let saved = host.saved;
        drop(host);
        if let Some((file, theme)) = current {
            self.push_host(
                Some(&theme),
                &format!("{label} {}", crate::theme::shown_host(&file)),
            );
        } else if saved {
            self.push_host(None, label);
        }
    }

    /// The type-check's report for `app_id`, shown over its pages (`None`: clean, cleared).
    /// Best effort: the terminal already has it, and an app not connected yet gets the next one.
    pub(crate) fn show_problems(&self, app_id: &str, report: Option<&str>) {
        if self.runtime_sender().is_none() {
            return;
        }
        let params = serde_json::json!({ "appid": app_id, "report": report });
        if let Err(error) = self.runtime_request(
            lingxia_control_protocol::methods::lxapp::PROBLEMS,
            params,
            Duration::from_secs(5),
        ) {
            eprintln!("  • {app_id}: type errors not shown in the app: {error:#}");
        }
    }

    fn push_host(&self, theme: Option<&crate::theme::LoadedTheme>, what: &str) {
        self.push_theme(
            None,
            theme.map(|theme| &theme.pack),
            theme.map(|theme| &theme.written),
            what,
        );
    }

    /// Pushes a theme, or with no `pack` that its file is gone, and says in one line what came of
    /// it. What the app does not take is owed until it connects or comes back.
    fn push_theme(
        &self,
        app_id: Option<&str>,
        pack: Option<&lingxia_theme::Pack>,
        written: Option<&lingxia_theme::reader::file::Theme>,
        what: &str,
    ) {
        let took = self.request_theme(app_id, pack, written, what);
        match app_id {
            Some(app_id) if !took => {
                self.lock_stale().insert(app_id.to_owned());
            }
            Some(_) => {}
            None => self.host_theme_owed.store(!took, Ordering::SeqCst),
        }
    }

    fn request_theme(
        &self,
        app_id: Option<&str>,
        pack: Option<&lingxia_theme::Pack>,
        written: Option<&lingxia_theme::reader::file::Theme>,
        what: &str,
    ) -> bool {
        if self.runtime_sender().is_none() {
            println!("  • {what} saved; the app takes it when it connects");
            return false;
        }
        let params = serde_json::json!({ "appid": app_id, "pack": pack, "written": written });
        match self.runtime_request(
            lingxia_control_protocol::methods::lxapp::THEME,
            params,
            Duration::from_secs(10),
        ) {
            Ok(result) => {
                let pages = result["pages"].as_u64().unwrap_or(0);
                println!(
                    "  ✓ {what} {} {pages} open page{}, no rebuild",
                    if pack.is_some() {
                        "applied to"
                    } else {
                        "removed from"
                    },
                    if pages == 1 { "" } else { "s" }
                );
                true
            }
            Err(error) if error.is::<AppInBackground>() => {
                println!(
                    "  • {what}: the app is in the background and takes it when it comes back"
                );
                false
            }
            Err(error) => {
                eprintln!("  ✗ {what} not applied: {error:#} (retried when the app reconnects)");
                false
            }
        }
    }

    fn lock_mock_loads(&self) -> std::sync::MutexGuard<'_, ()> {
        self.mock_loads
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Why an lxapp's `mocks/` is not what answers, by lxapp.
    pub(super) fn mock_load_errors(&self) -> BTreeMap<String, String> {
        let mut errors = self.lock_mocks_failed().clone();
        errors.extend(self.lock_mocks_refused().clone());
        errors
    }

    fn lock_mocks_refused(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.mocks_refused
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_mocks_failed(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.mocks_failed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether the runtime has `app_id`'s mocks as they are here.
    fn note_mock_load(&self, app_id: &str, error: Option<&anyhow::Error>) {
        let mut failed = self.lock_mocks_failed();
        match error {
            None => failed.remove(app_id),
            Some(error) => failed.insert(app_id.to_string(), format!("{error:#}")),
        };
    }

    /// A save under an lxapp's `mocks/`: bundle it again and push it. An
    /// invalid save keeps the last valid mocks answering. Never rebuilds
    /// or restarts the app.
    pub(crate) fn reload_mocks(&self, app_id: &str, root: &Path) -> MocksReload {
        if self.app_is_away() {
            return MocksReload::Later;
        }
        let previous = self
            .lock_mocks()
            .iter()
            .find(|app| app.app_id == app_id)
            .map(|app| app.bundle.keys.len())
            // The app refused those.
            .filter(|_| !self.lock_mocks_failed().contains_key(app_id));
        let loaded = match super::mocks::load_app(app_id, root) {
            Ok(app) => app,
            Err(error) => {
                let kept = match previous {
                    Some(count) if count > 0 => format!(
                        "the last valid mocks ({count} handler{}) keep answering",
                        if count == 1 { "" } else { "s" }
                    ),
                    _ => "no mock handlers are loaded".to_string(),
                };
                eprintln!("  ✗ {error:#}; {kept}");
                self.lock_mocks_refused()
                    .insert(app_id.to_string(), format!("{error:#}"));
                return MocksReload::Refused;
            }
        };
        // Bundling took its time: a test that began since keeps the handlers it started with.
        let Some(change) = self.hold_mock_changes() else {
            return MocksReload::Later;
        };
        if self.watch_paused() || self.test_run_active() {
            return MocksReload::Later;
        }
        let loads = self.lock_mock_loads();
        if self.lock_detached().contains(app_id) {
            return MocksReload::Done;
        }
        let runtime = self.runtime_entry();
        let pushed = runtime.as_ref().map(|runtime| match &loaded {
            Some(loaded) => self.push_mocks(runtime, loaded),
            None => self.request_from(
                runtime,
                lingxia_control_protocol::methods::session::network::MOCK_UNLOAD,
                serde_json::json!({ "appid": app_id }),
                Duration::from_secs(30),
            ),
        });
        if let (Some(Err(error)), Some((id, _))) = (&pushed, &runtime) {
            if self.current_runtime_id() != Some(*id) || error.is::<AppInBackground>() {
                // Its successor gets it, or the app when it is back.
                return MocksReload::Later;
            }
            self.lock_mocks_refused()
                .insert(app_id.to_string(), format!("{error:#}"));
            match loaded {
                Some(_) => {
                    eprintln!("  ✗ mocks of {app_id} rejected by the runtime — {error:#}")
                }
                None => eprintln!(
                    "  ✗ mocks of {app_id} removed, but the runtime did not drop them — {error:#}"
                ),
            }
            return MocksReload::Refused;
        }
        match &loaded {
            Some(loaded) if runtime.is_some() => {
                self.lock_mocks_accepted()
                    .insert(app_id.to_string(), loaded.clone());
            }
            Some(_) => {}
            None => {
                self.lock_mocks_accepted().remove(app_id);
                self.lock_mocks_sent().remove(app_id);
            }
        }
        // One that was attached while no app was there waits for this to open.
        let mended = runtime.is_some() && self.lock_mocks_failed().contains_key(app_id);
        self.note_mock_load(app_id, None);
        self.lock_mocks_refused().remove(app_id);
        match &loaded {
            Some(loaded) => {
                let handlers = loaded.bundle.keys.len();
                let s = if handlers == 1 { "" } else { "s" };
                if runtime.is_some() {
                    println!("  ✓ mocks reloaded ({handlers} handler{s}), state reset");
                } else {
                    println!(
                        "  ✓ mocks bundled ({handlers} handler{s}; runtime not connected yet)"
                    );
                }
            }
            // The app has no mocks from now on, here and in the runtime.
            None => println!(
                "  ✓ {app_id}: mocks/ removed; mock: {}",
                super::mocks::no_mocks_line(super::mocks::baseline())
            ),
        }
        {
            let mut mocks = self.lock_mocks();
            mocks.retain(|app| app.app_id != app_id);
            mocks.extend(loaded);
        }
        // Taken again below; no test starts before Logic is released.
        drop(loads);
        if let Some(runtime) = &runtime
            && self.mocks_gated()
        {
            self.release_mock_gate(runtime, LOGIC_RESTART_WAIT);
        }
        drop(change);
        if mended {
            self.catch_up_current();
        }
        MocksReload::Done
    }

    /// Whether the connected app is in the background for longer than it is
    /// waited for.
    pub(crate) fn app_is_away(&self) -> bool {
        self.runtime_sender().is_some()
            && self
                .app_background_since()
                .is_some_and(|since| since.elapsed() >= APP_BACKGROUND_GRACE)
    }

    fn lock_watch_leases(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, WatchLease>> {
        self.watch_leases
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn watch_status(
        leases: &mut std::collections::HashMap<String, WatchLease>,
    ) -> lingxia_control_protocol::dev_session::WatchStatus {
        let now = Instant::now();
        leases.retain(|_, lease| lease.expires > now);
        lingxia_control_protocol::dev_session::WatchStatus {
            paused: !leases.is_empty(),
            leases: leases.len(),
        }
    }

    /// Take or renew a `session.watch.pause` lease.
    pub(crate) fn pause_watch(
        &self,
        args: lingxia_control_protocol::dev_session::WatchPauseArgs,
    ) -> lingxia_control_protocol::dev_session::WatchStatus {
        let ttl = Duration::from_millis(args.ttl_ms.max(1)).min(MAX_WATCH_LEASE);
        let mut leases = self.lock_watch_leases();
        let run_id = args.run_id.or_else(|| {
            leases
                .get(&args.lease)
                .and_then(|lease| lease.run_id.clone())
        });
        leases.insert(
            args.lease,
            WatchLease {
                expires: Instant::now() + ttl,
                ttl,
                run_id,
            },
        );
        Self::watch_status(&mut leases)
    }

    /// Release a `session.watch.pause` lease.
    pub(crate) fn resume_watch(
        &self,
        lease: &str,
    ) -> lingxia_control_protocol::dev_session::WatchStatus {
        let mut leases = self.lock_watch_leases();
        leases.remove(lease);
        Self::watch_status(&mut leases)
    }

    /// A relayed test response for `run_id`: a running run renews its
    /// leases, a finished one releases them.
    fn settle_watch_leases(&self, run_id: &str, running: bool) {
        let mut leases = self.lock_watch_leases();
        let now = Instant::now();
        leases.retain(|_, lease| {
            if lease.run_id.as_deref() != Some(run_id) {
                return true;
            }
            if running {
                lease.expires = now + lease.ttl;
            }
            running
        });
    }

    /// Whether saves must wait: a pause lease holds the watcher.
    pub(crate) fn watch_paused(&self) -> bool {
        Self::watch_status(&mut self.lock_watch_leases()).paused
    }

    fn set_runtime_capabilities(&self, capabilities: Vec<String>) {
        *self
            .runtime_capabilities
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = capabilities;
    }

    fn runtime_has(&self, capability: &str) -> bool {
        self.runtime_capabilities
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .any(|declared| declared == capability)
    }

    fn set_runtime_build(&self, build: Option<lingxia_control_protocol::dev_session::PeerBuild>) {
        *self
            .runtime_build
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = build;
    }

    /// The View wire each GPU lxapp this session serves was compiled for.
    fn view_needs(&self) -> Vec<(String, ViewWire)> {
        let mut app_ids = self.configured_app_ids();
        for item in self.lock_attached().iter() {
            app_ids.push(item.app_id.clone());
        }
        app_ids
            .into_iter()
            .filter_map(|app_id| {
                super::lxapp_manifest::view_requirement(&self.build_dir(&app_id))
                    .map(|need| (app_id, need))
            })
            .collect()
    }

    fn expect_installed_host(&self) {
        self.installed_host.store(true, Ordering::Release);
        let mut stale = self.lock_stale();
        for app_id in self.configured_app_ids() {
            stale.insert(app_id);
        }
    }

    /// Each lxapp the project serves: the host's path bundles, or the lxapp itself.
    fn configured_app_ids(&self) -> Vec<String> {
        let mut app_ids = Vec::new();
        if self.project_root.join("lingxia.yaml").is_file() {
            if let Ok(config) = crate::config::LingXiaConfig::load(&self.project_root) {
                for bundle in config
                    .resources
                    .iter()
                    .flat_map(|resources| resources.lxapp_bundles())
                {
                    if bundle
                        .path
                        .as_deref()
                        .is_some_and(|path| !path.trim().is_empty())
                    {
                        app_ids.push(bundle.app_id.clone());
                    }
                }
            }
        } else if let Ok(app_id) = super::lxapp_watch::read_app_id(&self.project_root) {
            app_ids.push(app_id);
        }
        app_ids
    }

    /// At a runtime's hello: say which served GPU lxapps its View cannot render, rather than
    /// leave each page to fail with VIEW_COMPAT.
    /// True when an `--installed` session refuses the app: the connection then ends unserved.
    fn report_view_wire(
        &self,
        build: Option<&lingxia_control_protocol::dev_session::PeerBuild>,
    ) -> bool {
        let needs = self.view_needs();
        if needs.is_empty() {
            return false;
        }
        if self.installed_host.load(Ordering::Acquire)
            && let Some(refusal) =
                installed_refusal(build.and_then(|build| build.view.clone()), &needs)
        {
            eprintln!("  ✗ {refusal}");
            *self
                .installed_refusal
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(refusal);
            // Nothing to reload into an app that cannot render it.
            self.lock_stale().clear();
            self.stop_flag.store(true, Ordering::Release);
            return true;
        }
        match build.and_then(|build| build.view.clone()) {
            Some(have) => {
                let mut refused = self.lock_view_refused();
                refused.clear();
                for (app_id, need) in newly_refused(&have, needs, &mut refused) {
                    eprintln!("  ✗ {}", view_mismatch(&app_id, &have, &need));
                }
            }
            None => eprintln!(
                "  • This app was built without the GPU View, so GPU pages cannot render; \
                 rebuild and reinstall it with `lingxia dev`."
            ),
        }
        false
    }

    /// After an lxapp (re)build: a served GPU lxapp that now needs more than the connected
    /// app's View says so once, as at the hello, rather than each page failing with VIEW_COMPAT.
    pub(crate) fn recheck_view_wire(&self) {
        let Some(have) = self.runtime_build().and_then(|build| build.view) else {
            return;
        };
        let needs = self.view_needs();
        for (app_id, need) in newly_refused(&have, needs, &mut self.lock_view_refused()) {
            eprintln!("  ✗ {}", view_mismatch(&app_id, &have, &need));
        }
    }

    fn lock_view_refused(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, ViewWire>> {
        self.view_refused
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn runtime_connected_now(&self) {
        *self
            .runtime_presence
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = (Some(Instant::now()), false);
    }

    fn mark_runtime_presented(&self) {
        self.runtime_presence
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .1 = true;
    }

    /// Since when the runtime has been connected, and whether its home is on screen.
    pub(super) fn runtime_presence(&self) -> (Option<Instant>, bool) {
        *self
            .runtime_presence
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn runtime_build(&self) -> Option<lingxia_control_protocol::dev_session::PeerBuild> {
        self.runtime_build
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn authorizes(&self, presented: Option<&str>) -> bool {
        match &self.auth_token {
            None => true,
            Some(expected) => presented == Some(expected.as_str()),
        }
    }

    fn claim_runtime_sender(&self, sender: Sender<DevSessionMessage>) -> (u64, bool) {
        let mut guard = self
            .runtime_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Under the lock: the later connection has the higher one.
        let runtime_id = self.next_runtime_id.fetch_add(1, Ordering::AcqRel);
        let replaced_id = guard.as_ref().map(|(id, _)| *id);
        let replaced = replaced_id.is_some();
        if replaced {
            self.mock_cleanups.fetch_add(1, Ordering::SeqCst);
        }
        *guard = Some((runtime_id, sender));
        // The replaced connection's runs hold nothing any more.
        if let (Some(replaced_id), Some(operator)) = (replaced_id, self.operator.get()) {
            if let Some(presentations) = self.presentations.get() {
                presentations.end_runtime(replaced_id);
            }
            operator.release_runtime(replaced_id);
        }
        // A new connection reports its own state; until then it is answering.
        self.set_app_foreground(true);
        // Cancel any in-flight "runtime gone" teardown from a previous disconnect.
        self.runtime_epoch.fetch_add(1, Ordering::AcqRel);
        // A run interrupted by the disconnect may have survived it.
        if let Some((run_id, since)) = self.lock_interrupted_test_run().take() {
            eprintln!(
                "[lingxia dev] runtime reconnected {:.1}s into test run {run_id}; resuming it.",
                since.elapsed().as_secs_f64()
            );
            *self.lock_active_test_run() = Some((run_id, Instant::now()));
        }
        if replaced {
            self.clear_pending_results();
        }
        (runtime_id, replaced)
    }

    fn clear_runtime_sender(&self, runtime_id: u64) -> Option<u64> {
        let mut guard = self
            .runtime_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.as_ref().is_some_and(|(id, _)| *id == runtime_id) {
            *guard = None;
            self.mock_cleanups.fetch_add(1, Ordering::SeqCst);
            // The run lived in that runtime: it is interrupted, not over,
            // until the grace decides.
            let active = self
                .lock_active_test_run()
                .take()
                .filter(|(_, last_seen)| last_seen.elapsed() < TEST_RUN_LEASE);
            *self.lock_interrupted_test_run() = active.map(|(run_id, _)| (run_id, Instant::now()));
            // Serialize cleanup and the disconnect epoch with replacement claims.
            self.clear_pending_results();
            return Some(self.runtime_epoch.fetch_add(1, Ordering::AcqRel) + 1);
        }
        None
    }

    /// Whether the app just came back from the background.
    fn set_app_foreground(&self, foreground: bool) -> bool {
        let mut since = self
            .app_background_since
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match (foreground, *since) {
            (true, was) => {
                *since = None;
                was.is_some()
            }
            (false, None) => {
                *since = Some(Instant::now());
                false
            }
            (false, Some(_)) => false,
        }
    }

    fn lock_held_cancels(&self) -> std::sync::MutexGuard<'_, Vec<ControlRequest>> {
        self.held_cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Keeps a cancel for when the app comes back, one per run.
    fn hold_cancel(&self, request: ControlRequest) {
        let run_id = held_run_id(&request);
        let mut held = self.lock_held_cancels();
        held.retain(|other| held_run_id(other) != run_id);
        held.push(request);
    }

    /// Sends the held cancels to the runtime that just reported the foreground.
    fn forward_held_cancels(self: &Arc<Self>) {
        let Some(sender) = self.runtime_sender() else {
            return;
        };
        for request in std::mem::take(&mut *self.lock_held_cancels()) {
            let state = Arc::clone(self);
            let sender = sender.clone();
            thread::spawn(move || {
                let (id, method) = (request.id.clone(), request.method.clone());
                let (tx, rx) = mpsc::channel();
                state.register_pending_result(id.clone(), tx);
                if sender.send(DevSessionMessage::Request(request)).is_err() {
                    state.take_pending_result(&id);
                    return;
                }
                match rx.recv_timeout(DEFAULT_COMMAND_TIMEOUT) {
                    Ok(result) => {
                        if let Some(owner) = state.observe_test_response(&method, &result) {
                            state.clear_companion_owner(owner.clone());
                            state.drop_companion_mock_owner(owner);
                        }
                    }
                    Err(_) => {
                        state.take_pending_result(&id);
                    }
                }
            });
        }
    }

    /// The runtime that should take a held cancel is gone. A killed app's
    /// runs end with it, so they stop holding the session here; a reconnect
    /// of the same app still gets the cancel. Returns the released runs.
    fn release_held_runs(&self) -> Vec<String> {
        let runs: Vec<String> = self
            .lock_held_cancels()
            .iter()
            .filter_map(held_run_id)
            .collect();
        for run_id in &runs {
            self.settle_watch_leases(run_id, false);
            let mut active = self.lock_active_test_run();
            if active.as_ref().is_some_and(|(id, _)| id == run_id) {
                *active = None;
            }
            drop(active);
            let mut interrupted = self.lock_interrupted_test_run();
            if interrupted.as_ref().is_some_and(|(id, _)| id == run_id) {
                *interrupted = None;
            }
        }
        runs
    }

    /// Waits for the runtime's answer; an app that stays in the background past the
    /// grace ends the wait early.
    fn await_runtime(
        &self,
        rx: &mpsc::Receiver<DevSessionMessage>,
        timeout: Duration,
    ) -> RelayWait {
        wait_for_result(rx, timeout, APP_BACKGROUND_GRACE, || {
            self.app_background_since()
        })
    }

    fn app_background_since(&self) -> Option<Instant> {
        *self
            .app_background_since
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Why no app is connected.
    fn not_connected(&self) -> &'static str {
        if self.runtime_rejected.load(Ordering::Acquire) {
            "devtool runtime is not connected: a runtime peer was rejected for a missing or \
             wrong session token; rebuild the app with `lingxia dev` in this session (or \
             reinstall the Runner)"
        } else {
            "devtool runtime is not connected"
        }
    }

    fn runtime_entry(&self) -> Option<(u64, Sender<DevSessionMessage>)> {
        self.runtime_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn runtime_sender(&self) -> Option<Sender<DevSessionMessage>> {
        self.runtime_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|(_, sender)| sender.clone())
    }

    fn register_pending_result(&self, command_id: String, tx: Sender<DevSessionMessage>) {
        self.pending_results
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(command_id, tx);
    }

    /// Send a request whose answer is waited for without end: only while
    /// `runtime_id` is the connection, whose end then ends the wait.
    fn send_to_current(
        &self,
        runtime_id: u64,
        id: &str,
        answer: Sender<DevSessionMessage>,
        request: DevSessionMessage,
    ) -> bool {
        let runtime = self
            .runtime_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some((_, sender)) = runtime.as_ref().filter(|(id, _)| *id == runtime_id) else {
            return false;
        };
        self.register_pending_result(id.to_string(), answer);
        let sent = sender.send(request).is_ok();
        if !sent {
            let _ = self.take_pending_result(id);
        }
        sent
    }

    fn take_pending_result(&self, command_id: &str) -> Option<Sender<DevSessionMessage>> {
        self.pending_results
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(command_id)
    }

    fn clear_pending_results(&self) {
        self.pending_results
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }

    fn lock_command_forwarding(&self) -> std::sync::MutexGuard<'_, ()> {
        self.command_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_build(&self) -> std::sync::MutexGuard<'_, ()> {
        self.build_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The locks relaying `method` holds until its response: every request
    /// but the immediate ones (`network::IMMEDIATE`, `test::IMMEDIATE`) takes the command lock;
    /// a test start first waits out a rebuild in progress (see
    /// `build_lock`). Always build lock, then command lock.
    fn lock_for_relay(
        &self,
        method: &str,
    ) -> (
        Option<std::sync::MutexGuard<'_, ()>>,
        Option<std::sync::MutexGuard<'_, ()>>,
    ) {
        use lingxia_control_protocol::methods::session::{network, test};
        if network::IMMEDIATE.contains(&method) || test::IMMEDIATE.contains(&method) {
            return (None, None);
        }
        let build = (method == lingxia_control_protocol::methods::session::test::START)
            .then(|| self.lock_build());
        (build, Some(self.lock_command_forwarding()))
    }

    fn request_shutdown(&self) {
        self.stop_flag.store(true, Ordering::Release);
    }

    /// Disconnect expiry and replacement claims share the runtime lock, so a
    /// timer cannot end a session after a replacement has already attached.
    fn finish_runtime_disconnect(&self, epoch: u64) {
        let guard = self
            .runtime_sender
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if self.end_on_runtime_gone
            && self.runtime_epoch.load(Ordering::Acquire) == epoch
            && guard.is_none()
        {
            let interrupted = self.lock_interrupted_test_run().take();
            match interrupted {
                Some((run_id, _)) => eprintln!(
                    "[lingxia dev] runtime did not reconnect during test run {run_id}; ending session."
                ),
                None => eprintln!("[lingxia dev] runtime disconnected; ending session."),
            }
            self.request_shutdown();
        }
    }

    fn drop_runtime(state: &Arc<Self>, runtime_id: u64) {
        let Some(epoch) = state.clear_runtime_sender(runtime_id) else {
            return;
        };
        let released = state.release_held_runs();
        state.set_runtime_capabilities(Vec::new());
        if let Some(presentations) = state.presentations.get() {
            presentations.end_runtime(runtime_id);
        }
        if let Some(operator) = state.operator.get() {
            operator.release_runtime(runtime_id);
        }
        // A dev scenario and the live mock selection fail closed with the
        // connection, on both sides.
        Self::drop_dev_mocks(state);
        // Apart from `dev`, whose drop waits for a switch still rebuilding.
        let companion = state.clone();
        std::thread::spawn(move || {
            for run_id in released {
                let owner = lingxia_control_protocol::scenario::test_owner(&run_id);
                companion.clear_companion_owner(owner.clone());
                companion.drop_companion_mock_owner(owner);
            }
        });
        if !state.end_on_runtime_gone {
            println!("  • app disconnected; waiting for it to reconnect");
            return;
        }
        let grace = match state.interrupted_test_run() {
            Some(run_id) => {
                let grace = runtime_gone_grace_during_run();
                eprintln!(
                    "[lingxia dev] runtime disconnected during test run {run_id}; \
                     waiting {}s for it to reconnect.",
                    grace.as_secs()
                );
                grace
            }
            None => runtime_gone_grace(),
        };
        let state = Arc::clone(state);
        thread::spawn(move || {
            thread::sleep(grace);
            state.finish_runtime_disconnect(epoch);
        });
    }

    fn lock_interrupted_test_run(&self) -> std::sync::MutexGuard<'_, Option<(String, Instant)>> {
        self.interrupted_test_run
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The run whose runtime is away but still within its reconnect grace.
    fn interrupted_test_run(&self) -> Option<String> {
        self.lock_interrupted_test_run()
            .as_ref()
            .filter(|(_, since)| since.elapsed() < runtime_gone_grace_during_run())
            .map(|(run_id, _)| run_id.clone())
    }

    /// The error a poll for `run_id` gets while its runtime may reconnect.
    fn reconnecting_poll_error(&self, id: String, run_id: &str) -> Option<DevSessionMessage> {
        let interrupted = self.interrupted_test_run()?;
        (interrupted == run_id).then(|| {
            DevSessionMessage::error(
                id,
                RUNTIME_RECONNECTING,
                format!(
                    "runtime disconnected during test run {run_id}; waiting up to {}s for it \
                     to reconnect",
                    runtime_gone_grace_during_run().as_secs()
                ),
            )
        })
    }

    fn lock_active_test_run(&self) -> std::sync::MutexGuard<'_, Option<(String, Instant)>> {
        self.active_test_run
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Track `session.test` runs from the responses this server relays, so
    /// file-watch reloads can wait for the run instead of replacing the app
    /// under it.
    /// Track the active run; returns the companion owner of a run this
    /// response ended, once per run.
    fn observe_test_response(&self, method: &str, response: &DevSessionMessage) -> Option<String> {
        use lingxia_control_protocol::methods::session::test;
        if !matches!(method, test::START | test::POLL | test::CANCEL) {
            return None;
        }
        let DevSessionMessage::Response(response) = response else {
            return None;
        };
        let result = response
            .result
            .as_ref()
            .filter(|_| response.error.is_none())?;
        let run_id = result.get("run_id").and_then(serde_json::Value::as_str)?;
        let running = result.get("state").and_then(serde_json::Value::as_str) == Some("running");
        self.settle_watch_leases(run_id, running);
        let mut active = self.lock_active_test_run();
        let ended = if method == test::START {
            if running {
                *active = Some((run_id.to_string(), Instant::now()));
            }
            !running
        } else if active.as_ref().is_some_and(|(id, _)| id == run_id) {
            *active = running.then(|| (run_id.to_string(), Instant::now()));
            !running
        } else {
            false
        };
        if ended && let Some(presentations) = self.presentations.get() {
            presentations.end_run(run_id);
        }
        if ended && let Some(operator) = self.operator.get() {
            operator.release_run(run_id, None);
        }
        ended.then(|| lingxia_control_protocol::scenario::test_owner(run_id))
    }

    /// A test start whose client gave up can still happen: `change` keeps mock
    /// changes back until the app has said what came of it, or is gone. From
    /// then on the run itself does.
    fn settle_late_start(
        &self,
        answer: &mpsc::Receiver<DevSessionMessage>,
        runtime: &(u64, Sender<DevSessionMessage>),
        change: Option<mock_control::MockChange<'_>>,
    ) {
        let Ok(result) = answer.recv() else {
            return;
        };
        use lingxia_control_protocol::methods::session::test;
        let mut ended = self.observe_test_response(test::START, &result);
        let started = match result {
            DevSessionMessage::Response(response) if response.error.is_none() => response
                .result
                .and_then(|run| Some(run.get("run_id")?.as_str()?.to_string())),
            _ => None,
        };
        // Nobody follows the run.
        if ended.is_none()
            && let Some(run_id) = started
            && let Ok(cancelled) = self.request_from(
                runtime,
                test::CANCEL,
                serde_json::json!({ "run_id": run_id, "reason": "its client gave up on the start" }),
                Duration::from_secs(20),
            )
        {
            let answer = DevSessionMessage::success(run_id, Some(cancelled));
            ended = self.observe_test_response(test::CANCEL, &answer);
        }
        if let Some(owner) = ended {
            self.clear_companion_owner(owner.clone());
            self.drop_companion_mock_owner(owner);
        }
        drop(change);
        // A cancelled run still tears down. Its lease ends this at the latest.
        while self.test_run_active()
            && self.current_runtime_id() == Some(runtime.0)
            && !self.settle_between_changes(runtime)
        {
            thread::sleep(Duration::from_millis(500));
        }
    }

    /// Whether no test run has the app, with what an ended one left dropped. A
    /// start in between would have what it selected dropped as well.
    fn settle_between_changes(&self, runtime: &(u64, Sender<DevSessionMessage>)) -> bool {
        self.hold_mock_changes()
            .is_some_and(|_change| self.settle_test_runs(runtime) == LiveRun::None)
    }

    pub(crate) fn test_run_active(&self) -> bool {
        self.lock_active_test_run()
            .as_ref()
            .is_some_and(|(_, last_seen)| last_seen.elapsed() < TEST_RUN_LEASE)
    }

    pub(crate) fn rebuild_lxapp(&self, appid: &str, release: bool) -> Result<()> {
        if self.attached_spec(appid).is_some() {
            return self.build_attached(appid);
        }
        let args = serde_json::json!({
            "release": release,
            "appid": appid,
        });
        let _build = self.lock_build();
        run_lxapp_build(&self.project_root, &self.output, Some(&args))
    }

    /// Rebuild the View of the WebView `pages` of the lxapp at `dir` into its session build
    /// and publish the result, so the app's next bundle pull fetches just the files that
    /// changed. False for a release build, hardened as a whole: it rebuilds whole.
    pub(crate) fn rebuild_webview_pages(
        &self,
        app_id: &str,
        dir: &Path,
        release: bool,
        pages: &[String],
    ) -> Result<bool> {
        let release = self
            .attached_spec(app_id)
            .map_or(release, |spec| spec.release);
        if release {
            return Ok(false);
        }
        let _build = self.lock_build();
        crate::lxapp::rebuild_webview_pages(dir, &self.build_dir(app_id), pages)?;
        self.refresh_manifests(app_id)?;
        Ok(true)
    }

    /// Each path bundle of the host from the `dist` its embed build wrote, copied into this
    /// session's own build and published from there.
    pub(super) fn publish_configured(
        &self,
        config: &crate::config::LingXiaConfig,
    ) -> Result<Vec<super::lxapp_manifest::DevLxAppManifest>> {
        let _build = self.lock_build();
        let manifests =
            super::lxapp_manifest::publish_configured(&self.project_root, config, &self.output)?;
        // The app syncs these as it starts.
        let mut synced = self.lock_synced();
        for manifest in &manifests {
            synced.insert(manifest.app_id.clone(), manifest.dist_hash.clone());
        }
        Ok(manifests)
    }

    /// Build an attached lxapp with the release it was attached with into this session's
    /// build, then publish it on this host's dev HTTP server.
    fn build_attached(&self, app_id: &str) -> Result<()> {
        if self.attached_spec(app_id).is_none() {
            return Err(anyhow!("{app_id} is not attached"));
        }
        let _build = self.lock_build();
        let Some(spec) = self.attached_spec(app_id) else {
            return Ok(());
        };
        let built = self.build_dir(app_id);
        build_lxapp_dir(&spec.source, spec.release, Some(&built))?;
        if self.attached_spec(app_id).is_none() {
            return Ok(());
        }
        let manifest = super::lxapp_manifest::publish_dist(&self.store(), &built)?;
        if manifest.app_id != app_id {
            let _ = super::lxapp_manifest::remove_manifest(&self.store(), &manifest.app_id);
            return Err(anyhow!(
                "built appId '{}' does not match {app_id}",
                manifest.app_id
            ));
        }
        // The build wrote which linked package files the pages compile from. The watcher may
        // have read the record before it: a save to one of those files alone would go unheard.
        self.watch_refresh();
        Ok(())
    }

    /// Restart a running lxapp unless a test run is active.
    ///
    /// The watcher checks for a run before it rebuilds, but a rebuild takes
    /// seconds and `lxdev test` can start one meanwhile; restarting then
    /// replaces the app under a running spec. The check is repeated here
    /// under the command lock, which every relayed `session.test` start holds
    /// until its response is observed, so no run can start between the check
    /// and the restart.
    pub(crate) fn restart_lxapp(&self, appid: &str) -> Result<RestartOutcome> {
        let outcome = self.forward_restart(appid);
        // What the runtime did not restart, a reconnect restarts.
        let mut stale = self.lock_stale();
        match &outcome {
            Ok(RestartOutcome::Restarted | RestartOutcome::NotOpen) => {
                stale.remove(appid);
            }
            Ok(RestartOutcome::NotConnected | RestartOutcome::Failed(_)) | Err(_) => {
                stale.insert(appid.to_string());
            }
            Ok(RestartOutcome::Deferred) => {}
        }
        outcome
    }

    /// After a full rebuild of `appid`: restart it, or `None` when the runtime already runs the
    /// bundle just published, so its pages keep their state.
    pub(crate) fn reload_rebuilt(&self, appid: &str) -> Option<Result<RestartOutcome>> {
        let published = self.published_hash(appid);
        let current = published.is_some()
            && !self.lock_stale().contains(appid)
            && self.lock_synced().get(appid) == published.as_ref();
        (!current).then(|| self.restart_lxapp(appid))
    }

    fn published_hash(&self, appid: &str) -> Option<String> {
        super::lxapp_manifest::load_manifest(&self.store(), appid)
            .ok()
            .map(|manifest| manifest.dist_hash)
    }

    /// Record what `appid` synced: `hash`, read before the request that made it sync, when
    /// every page took the request; otherwise what it runs is not known.
    fn note_synced(&self, appid: &str, hash: Option<String>, outcomes: &[RestartOutcome]) {
        let took = !outcomes.is_empty()
            && outcomes.iter().all(|outcome| {
                matches!(outcome, RestartOutcome::Restarted | RestartOutcome::NotOpen)
            });
        let mut synced = self.lock_synced();
        match hash.filter(|_| took) {
            Some(hash) => {
                synced.insert(appid.to_owned(), hash);
            }
            None => {
                synced.remove(appid);
            }
        }
    }

    fn lock_synced(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.synced
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Dev sessions: swap the GPU pages at `paths` in the running app, keeping their state,
    /// after one bundle sync. One outcome per page in order, or a single `NotConnected` or
    /// `Deferred` for all of them. `NotOpen` when no live page took one.
    pub(crate) fn hot_swap_pages(
        &self,
        appid: &str,
        paths: &[String],
    ) -> Result<Vec<RestartOutcome>> {
        let hash = self.published_hash(appid);
        let outcomes = self.request_hot_swap(appid, paths)?;
        self.note_synced(appid, hash, &outcomes);
        Ok(outcomes)
    }

    fn request_hot_swap(&self, appid: &str, paths: &[String]) -> Result<Vec<RestartOutcome>> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let wait = HOT_SWAP_TIMEOUT + HOT_SWAP_PAGE_WAIT * (paths.len() as u32 - 1);
        let params = serde_json::json!({ "appid": appid, "paths": paths });
        let method = lingxia_control_protocol::methods::lxapp::HOT_SWAP;
        let response = match self.page_request(method, params, wait)? {
            Ok(response) => response,
            Err(outcome) => return Ok(vec![outcome]),
        };
        let outcome = |result: &serde_json::Value| match result["error"].as_str() {
            Some(error) => RestartOutcome::Failed(error.to_owned()),
            None if result["pages"].as_u64() == Some(0) => RestartOutcome::NotOpen,
            None => RestartOutcome::Restarted,
        };
        match response["results"].as_array() {
            Some(results) => Ok(results.iter().map(outcome).collect()),
            // A refused request answers one error for the whole edit.
            None => Ok(vec![outcome(&response)]),
        }
    }

    /// Dev sessions: load the HTML of the WebView pages at `paths` (`pages/x/index`) again in
    /// the running app, after one bundle sync; Logic and its `data` stay. One outcome per page in
    /// order, or a single `NotConnected` or `Deferred` for all of them. `NotOpen` when no live
    /// page reloaded.
    pub(crate) fn reload_web_pages(
        &self,
        appid: &str,
        paths: &[String],
    ) -> Result<Vec<RestartOutcome>> {
        let hash = self.published_hash(appid);
        let outcomes = self.request_web_reload(appid, paths)?;
        self.note_synced(appid, hash, &outcomes);
        Ok(outcomes)
    }

    fn request_web_reload(&self, appid: &str, paths: &[String]) -> Result<Vec<RestartOutcome>> {
        let params = serde_json::json!({ "appid": appid, "paths": paths });
        let method = lingxia_control_protocol::methods::lxapp::RELOAD_VIEW;
        let response = match self.page_request(method, params, HOT_SWAP_TIMEOUT)? {
            Ok(response) => response,
            Err(outcome) => return Ok(vec![outcome]),
        };
        // A refused request answers one error for the whole edit.
        if let Some(error) = response["error"].as_str() {
            return Ok(vec![RestartOutcome::Failed(error.to_owned())]);
        }
        Ok(response["results"]
            .as_array()
            .map(|results| {
                results
                    .iter()
                    .map(|result| match result["error"].as_str() {
                        Some(error) => RestartOutcome::Failed(error.to_owned()),
                        None if result["pages"].as_u64() == Some(0) => RestartOutcome::NotOpen,
                        None => RestartOutcome::Restarted,
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// The runtime's answer to one page request (an error reads as `{"error": message}`), or
    /// why it was not sent.
    fn page_request(
        &self,
        method: &str,
        params: serde_json::Value,
        wait: Duration,
    ) -> Result<std::result::Result<serde_json::Value, RestartOutcome>> {
        let Some(sender) = self.runtime_sender() else {
            return Ok(Err(RestartOutcome::NotConnected));
        };
        let id = uuid::Uuid::new_v4().to_string();
        let _guard = self.lock_command_forwarding();
        if self.watch_paused() {
            return Ok(Err(RestartOutcome::Deferred));
        }
        let (tx, rx) = mpsc::channel();
        self.register_pending_result(id.clone(), tx);
        let request = DevSessionMessage::Request(ControlRequest {
            id: id.clone(),
            method: method.to_string(),
            params: Some(params),
        });
        if sender.send(request).is_err() {
            let _ = self.take_pending_result(&id);
            return Err(anyhow!("Failed to forward {method} to runtime"));
        }
        match rx.recv_timeout(wait) {
            Ok(DevSessionMessage::Response(response)) => Ok(Ok(match response.error {
                Some(error) => serde_json::json!({ "error": error.message }),
                None => response.result.unwrap_or_default(),
            })),
            Ok(_) => Err(anyhow!("unexpected {method} response")),
            Err(_) => {
                let _ = self.take_pending_result(&id);
                Err(anyhow!("{method} did not answer"))
            }
        }
    }

    /// After a hot swap of `app_id`: republish its build, so the app does not keep its cached
    /// bundle.
    pub(super) fn refresh_manifests(&self, app_id: &str) -> Result<()> {
        super::lxapp_manifest::publish_dist(&self.store(), &self.build_dir(app_id)).map(|_| ())
    }

    fn forward_restart(&self, appid: &str) -> Result<RestartOutcome> {
        let hash = self.published_hash(appid);
        let outcome = self.request_restart(appid);
        let outcomes = match &outcome {
            Ok(outcome) => std::slice::from_ref(outcome),
            Err(_) => &[],
        };
        self.note_synced(appid, hash, outcomes);
        outcome
    }

    fn request_restart(&self, appid: &str) -> Result<RestartOutcome> {
        let Some(sender) = self.runtime_sender() else {
            return Ok(RestartOutcome::NotConnected);
        };
        let id = uuid::Uuid::new_v4().to_string();
        let _guard = self.lock_command_forwarding();
        if self.watch_paused() {
            return Ok(RestartOutcome::Deferred);
        }
        let (tx, rx) = mpsc::channel();
        self.register_pending_result(id.clone(), tx);
        let request = DevSessionMessage::Request(ControlRequest {
            id: id.clone(),
            method: lingxia_control_protocol::methods::lxapp::RESTART.to_string(),
            params: Some(serde_json::json!({ "appid": appid })),
        });
        if sender.send(request).is_err() {
            let _ = self.take_pending_result(&id);
            return Err(anyhow!("Failed to forward restart to runtime"));
        }
        match self.await_runtime(&rx, DEFAULT_COMMAND_TIMEOUT) {
            RelayWait::Answered(message) => match *message {
                DevSessionMessage::Response(response) => match response.error {
                    Some(error) if error.code == "not_open" => Ok(RestartOutcome::NotOpen),
                    Some(error) => Ok(RestartOutcome::Failed(error.message)),
                    None => Ok(RestartOutcome::Restarted),
                },
                _ => Err(anyhow!("unexpected restart response")),
            },
            RelayWait::Background => {
                let _ = self.take_pending_result(&id);
                Err(AppInBackground.into())
            }
            RelayWait::TimedOut => {
                let _ = self.take_pending_result(&id);
                Err(anyhow!("lxapp restart timed out"))
            }
            RelayWait::Disconnected => {
                let _ = self.take_pending_result(&id);
                Err(anyhow!("runtime disconnected during restart"))
            }
        }
    }

    fn lock_stale(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeSet<String>> {
        self.stale
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_presented(&self) -> std::sync::MutexGuard<'_, Vec<Presented>> {
        self.presented
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Keep `app_id` open in the app: now if it is connected, and again on
    /// every reconnect that finds it closed.
    /// An app in the background fails it with [`AppInBackground`]; it opens when the app comes back.
    pub(crate) fn present(&self, app_id: &str) -> Result<()> {
        {
            let mut presented = self.lock_presented();
            if !presented.iter().any(|item| item.app_id == app_id) {
                presented.push(Presented {
                    app_id: app_id.to_string(),
                    shown: false,
                });
            }
        }
        if self.runtime_sender().is_none() {
            return Ok(());
        }
        self.show(app_id, ATTACH_OPEN_TIMEOUT)
    }

    /// Bring the connected app up to date: push a host theme it missed, restart
    /// what was rebuilt or themed while it was away, then open each presented
    /// lxapp it has not seen. Runs on
    /// every connect, and when a test run's pause ends.
    pub(crate) fn catch_up_current(&self) {
        if let Some(runtime_id) = self.current_runtime_id() {
            self.catch_up(runtime_id);
        }
    }

    /// `runtime_id` is the connection this pass is for. Once a newer one
    /// replaces it, that connection's own pass takes over; this one stops
    /// rather than fail against a dead sender and mark builds stale.
    fn catch_up(&self, runtime_id: u64) {
        if self.host_theme_owed.load(Ordering::SeqCst) {
            self.push_host_theme();
        }
        let stale: Vec<String> = self.lock_stale().iter().cloned().collect();
        for app_id in stale {
            if self.current_runtime_id() != Some(runtime_id) {
                return;
            }
            match self.forward_restart(&app_id) {
                Ok(RestartOutcome::Restarted) => {
                    self.lock_stale().remove(&app_id);
                    println!("  ✓ reloaded {app_id}");
                }
                Ok(RestartOutcome::NotOpen) => {
                    self.lock_stale().remove(&app_id);
                }
                // Still owed: it may run the bundle it had, so the next connect tries again.
                Ok(RestartOutcome::Failed(message)) => {
                    eprintln!("  ✗ reload {app_id} failed: {message}; {RELOAD_OWED}");
                }
                Ok(RestartOutcome::NotConnected | RestartOutcome::Deferred) | Err(_) => {}
            }
        }
        let presented: Vec<String> = self
            .lock_presented()
            .iter()
            .map(|item| item.app_id.clone())
            .collect();
        for app_id in presented {
            if self.current_runtime_id() != Some(runtime_id) {
                return;
            }
            if self.attached_spec(&app_id).is_some()
                && self.lock_mocks_failed().contains_key(&app_id)
            {
                eprintln!("  ✗ {app_id} opens when its mocks/ loads");
                continue;
            }
            match self.show(&app_id, DEFAULT_COMMAND_TIMEOUT) {
                Ok(()) => {}
                // It opens when the app reports the foreground.
                Err(err) if err.is::<AppInBackground>() => return,
                Err(err) => eprintln!("  ✗ open {app_id} failed: {err:#}"),
            }
        }
    }

    fn current_runtime_id(&self) -> Option<u64> {
        self.runtime_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|(id, _)| *id)
    }

    fn show(&self, app_id: &str, open_timeout: Duration) -> Result<()> {
        let _present = self
            .present_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(shown) = self
            .lock_presented()
            .iter()
            .find(|item| item.app_id == app_id)
            .map(|item| item.shown)
        else {
            return Ok(());
        };
        if shown {
            // Only a relaunched app has never heard of it. A foregrounded one
            // keeps its page, and one the developer closed stays closed.
            if self.runtime_knows(app_id)? {
                return Ok(());
            }
        } else {
            // The restart pulls the new build first, so an instance left
            // from earlier shows it.
            match self.forward_restart(app_id) {
                // A test run holds the app; this opens when its pause ends.
                Ok(RestartOutcome::Deferred) => return Ok(()),
                Err(err) if err.is::<AppInBackground>() => return Err(err),
                Ok(RestartOutcome::Failed(message)) => {
                    eprintln!("  ✗ restart {app_id} failed: {message}");
                }
                Err(err) => eprintln!("  ✗ restart {app_id} failed: {err:#}"),
                Ok(_) => {}
            }
        }
        self.open_lxapp(app_id, open_timeout)?;
        if let Some(item) = self
            .lock_presented()
            .iter_mut()
            .find(|item| item.app_id == app_id)
        {
            item.shown = true;
        }
        println!("  ✓ opened {app_id}");
        Ok(())
    }

    fn runtime_knows(&self, app_id: &str) -> Result<bool> {
        let apps = self.runtime_request(
            lingxia_control_protocol::methods::lxapp::LIST,
            serde_json::json!({ "all": true }),
            DEFAULT_COMMAND_TIMEOUT,
        )?;
        Ok(apps.as_array().is_some_and(|apps| {
            apps.iter()
                .any(|app| app.get("appid").and_then(serde_json::Value::as_str) == Some(app_id))
        }))
    }

    /// A listen that ends, or that another listen replaces, takes its lxapp with it: a game left
    /// open under the next one keeps its GPU and audio.
    fn close_presented(&self, app_id: &str) {
        let shown = {
            let mut presented = self.lock_presented();
            let shown = presented
                .iter()
                .any(|item| item.app_id == app_id && item.shown);
            presented.retain(|item| item.app_id != app_id);
            shown
        };
        if !shown || self.runtime_sender().is_none() {
            return;
        }
        let _guard = self.lock_command_forwarding();
        if let Err(err) = self.runtime_request(
            lingxia_control_protocol::methods::lxapp::CLOSE,
            serde_json::json!({ "appid": app_id }),
            APP_CLOSE_TIMEOUT,
        ) {
            eprintln!("  ✗ close {app_id} failed: {err:#}");
        }
    }

    /// Lxapps another listen presented, which a new listen replaces.
    fn replaced_by(&self, app_id: &str) -> Vec<String> {
        self.lock_presented()
            .iter()
            .filter(|item| item.app_id != app_id)
            .map(|item| item.app_id.clone())
            .collect()
    }

    fn open_lxapp(&self, app_id: &str, timeout: Duration) -> Result<()> {
        let _guard = self.lock_command_forwarding();
        let started = Instant::now();
        match self.runtime_request(
            lingxia_control_protocol::methods::lxapp::OPEN,
            serde_json::json!({ "appid": app_id }),
            timeout,
        ) {
            Ok(_) => Ok(()),
            Err(err) if err.is::<AppInBackground>() => Err(err),
            Err(_) if started.elapsed() >= timeout => Err(anyhow!(
                "The app did not answer the open in {}s. Is it frozen?",
                timeout.as_secs()
            )),
            Err(err) => Err(err),
        }
    }
}

fn handle_watch_request(
    state: &DevServerState,
    id: &str,
    method: &str,
    params: Option<serde_json::Value>,
) -> DevSessionMessage {
    use lingxia_control_protocol::dev_session::{WatchPauseArgs, WatchResumeArgs};
    let params = params.unwrap_or(serde_json::Value::Null);
    let status = if method == lingxia_control_protocol::methods::session::watch::PAUSE {
        serde_json::from_value::<WatchPauseArgs>(params).map(|args| state.pause_watch(args))
    } else {
        serde_json::from_value::<WatchResumeArgs>(params)
            .map(|args| state.resume_watch(&args.lease))
    };
    match status {
        Ok(status) => DevSessionMessage::success(
            id.to_string(),
            Some(serde_json::to_value(status).unwrap_or_default()),
        ),
        Err(err) => {
            DevSessionMessage::error(id.to_string(), "invalid_params", format!("{method}: {err}"))
        }
    }
}

/// What a failed reload leaves behind, for the developer.
pub(crate) const RELOAD_OWED: &str =
    "the app may still run its old bundle (retried when it reconnects or a test run ends)";

/// What [`DevServerState::restart_lxapp`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RestartOutcome {
    Restarted,
    /// The runtime answered with an error: its bundle download failed, or the app did not
    /// come back.
    Failed(String),
    /// The app does not have it open; the build loads on its next open.
    NotOpen,
    /// No runtime is attached yet.
    NotConnected,
    /// A test run is active; restart after it ends.
    Deferred,
}

fn runtime_gone_grace() -> Duration {
    #[cfg(test)]
    {
        Duration::from_millis(50)
    }
    #[cfg(not(test))]
    {
        RUNTIME_GONE_GRACE
    }
}

fn runtime_gone_grace_during_run() -> Duration {
    #[cfg(test)]
    {
        Duration::from_millis(300)
    }
    #[cfg(not(test))]
    {
        RUNTIME_GONE_GRACE_DURING_RUN
    }
}

fn session_ends_on_runtime_gone(platform: &str) -> bool {
    matches!(platform, "runner" | "windows" | "macos")
}

fn bind(addr: &str) -> Result<TcpListener> {
    TcpListener::bind(addr).context("Failed to bind dev websocket")
}

/// The fixed port, or an OS-assigned one when it is taken.
fn bind_or_any(host: &str, port: u16) -> Result<TcpListener> {
    bind(&format!("{host}:{port}")).or_else(|err| {
        eprintln!(
            "⚠ dev port {port} unavailable ({err:#}); using an OS-assigned port — \
             reconnection after a client restart may need a re-forward."
        );
        bind(&format!("{host}:0"))
    })
}

fn start_server_on_with_stop(
    project_root: &Path,
    listener: TcpListener,
    platform: &str,
    app_env: AppEnv,
    stop_flag: Arc<AtomicBool>,
    auth_token: Option<String>,
) -> Result<DevServerHandle> {
    start_server_on_with_roots(
        project_root,
        project_root,
        listener,
        session_ends_on_runtime_gone(platform),
        app_env,
        stop_flag,
        auth_token,
    )
}

/// The token a plain Hello must present. Past loopback anyone on the network could say Hello,
/// and adb/hdc reverse makes every app on the phone loopback: such a session mints one, which
/// `ws_url` gives this machine's `lxdev`.
fn session_token(given: Option<String>, addr: SocketAddr) -> Option<String> {
    given.or_else(|| {
        (!addr.ip().is_loopback()).then(lingxia_control_protocol::dev_pairing::random_token)
    })
}

fn start_server_on_with_roots(
    session_root: &Path,
    content_root: &Path,
    listener: TcpListener,
    end_on_runtime_gone: bool,
    app_env: AppEnv,
    stop_flag: Arc<AtomicBool>,
    auth_token: Option<String>,
) -> Result<DevServerHandle> {
    let mut session = create_session(session_root)?;
    let (output, unowned) =
        super::session_output::SessionOutput::create(content_root, &session.session_id)?;
    // Held from here so a start that fails below leaves no directory behind.
    let output_guard = super::session_output::RemoveOnDrop(output.clone());
    report_session_output(&output, &unowned);
    session.output = Some(output.root().to_path_buf());
    let attach_token = write_attach_token(&session.log_file)?;
    listener
        .set_nonblocking(true)
        .context("Failed to set dev websocket listener nonblocking")?;
    let ws_addr = listener
        .local_addr()
        .context("Failed to resolve dev websocket address")?;
    let auth_token = session_token(auth_token, ws_addr);
    let writer = Arc::new(SessionLogWriter::new(&session)?);
    // The one prepare a dev session runs: before the first build, then the
    // companion keeps generated inputs live and watcher rebuilds skip it.
    // Dependencies come with it: the mocks bundled below link them.
    for root in super::lxapp_watch::discover_watch_roots(content_root)? {
        crate::build_prepare::prepare(&root.path)?;
        crate::preflight::lxapp(&root.path, false)?;
    }
    // The companion learns the session's env and decides itself whether a
    // local backend belongs in it.
    let companion = super::companion::DevCompanion::start(
        session_root,
        app_env,
        stop_flag.clone(),
        writer.clone(),
    )?;
    let state = Arc::new(DevServerState::new(
        content_root.to_path_buf(),
        output.clone(),
        stop_flag.clone(),
        auth_token,
        end_on_runtime_gone,
    ));
    *state
        .attach_token
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(attach_token);
    if let Some(companion) = &companion {
        let _ = state.companion.set(companion.link());
    }
    state.prepare_mocks()?;
    let thread_state = state.clone();
    let thread_stop_flag = stop_flag.clone();
    let server_thread =
        thread::spawn(move || run_server(listener, writer, thread_state, thread_stop_flag));

    Ok(DevServerHandle {
        session,
        ws_addr,
        stop_flag,
        server_thread: Some(server_thread),
        companion,
        state,
        watch: None,
        _output: output_guard,
    })
}

/// What a session taken over prints: who took over, with which `lingxia`, and how to keep both.
fn takeover_notice(by: &str, executable: Option<&str>) -> String {
    let with = executable
        .filter(|path| !path.is_empty())
        .map(|path| format!(" ({path})"))
        .unwrap_or_default();
    format!(
        "Taken over by session {by}{with}; stopping this one.\n\
         To run both, start one under its own instance: \
         `LINGXIA_RUNNER_INSTANCE=<name> lingxia dev …` (`lxdev --instance <name>` reaches it)."
    )
}

/// Said once at start: during a session the project's `dist/` is not what is served.
fn report_session_output(output: &super::session_output::SessionOutput, unowned: &[PathBuf]) {
    use colored::Colorize;
    println!(
        "  {} session builds in {} (`dist/` is written only by `lingxia build`)",
        "*".cyan(),
        output.root().display()
    );
    for dir in unowned {
        println!(
            "  {} left {}: no session is recorded as its owner; delete it if none uses it",
            "!".yellow(),
            dir.display()
        );
    }
}

/// The session of `lingxia dev listen --port`. Bind `host:port` exactly:
/// unlike [`start_server_fixed_with_stop`], a busy port is an error, since it
/// is the port the app already dials. It launched nothing, so the app leaving
/// does not end it on any platform.
pub fn start_server_at_with_roots(
    session_root: &Path,
    content_root: &Path,
    host: &str,
    port: u16,
    stop_flag: Arc<AtomicBool>,
    auth_token: Option<String>,
) -> Result<DevServerHandle> {
    let _preparation = crate::build_prepare::Scope::enter();
    start_server_on_with_roots(
        session_root,
        content_root,
        bind(&format!("{host}:{port}"))?,
        false,
        // `listen` takes no `--env`: the session keeps the default env.
        AppEnv::Dev,
        stop_flag,
        auth_token,
    )
}

pub fn start_server_fixed_with_stop(
    project_root: &Path,
    host: &str,
    platform: &str,
    app_env: AppEnv,
    stop_flag: Arc<AtomicBool>,
    auth_token: Option<String>,
) -> Result<DevServerHandle> {
    let port = dev_port(&project_root.to_string_lossy(), platform);
    start_server_on_with_stop(
        project_root,
        bind_or_any(host, port)?,
        platform,
        app_env,
        stop_flag,
        auth_token,
    )
}

/// `--installed`: the app dials the fixed port it was built with, so a busy port is an error
/// rather than a fallback the app would never find.
pub fn start_server_installed(
    project_root: &Path,
    host: &str,
    platform: &str,
    app_env: AppEnv,
    stop_flag: Arc<AtomicBool>,
    auth_token: Option<String>,
) -> Result<DevServerHandle> {
    let _preparation = crate::build_prepare::Scope::enter();
    let port = dev_port(&project_root.to_string_lossy(), platform);
    let listener = bind(&format!("{host}:{port}")).with_context(|| {
        format!(
            "dev port {port} is busy, and the installed app dials only that port. Stop the \
             session holding it (`lingxia dev stop`)"
        )
    })?;
    start_server_on_with_stop(
        project_root,
        listener,
        platform,
        app_env,
        stop_flag,
        auth_token,
    )
}

pub fn start_server_fixed_with_roots(
    session_root: &Path,
    content_root: &Path,
    host: &str,
    platform: &str,
    app_env: AppEnv,
    stop_flag: Arc<AtomicBool>,
    auth_token: Option<String>,
) -> Result<DevServerHandle> {
    let port = dev_port(&session_root.to_string_lossy(), platform);
    start_server_on_with_roots(
        session_root,
        content_root,
        bind_or_any(host, port)?,
        session_ends_on_runtime_gone(platform),
        app_env,
        stop_flag,
        auth_token,
    )
}

/// Where a session keeps its attach secret: beside its log, readable only by
/// this user. `lingxia dev listen` reads it through the broker's log path.
pub(super) fn attach_token_path(log_file: &Path) -> PathBuf {
    log_file.with_extension("attach")
}

fn write_attach_token(log_file: &Path) -> Result<String> {
    let token = uuid::Uuid::new_v4().simple().to_string();
    let path = attach_token_path(log_file);
    std::fs::write(&path, &token).with_context(|| format!("Failed to write {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("Failed to restrict {}", path.display()))?;
    }
    Ok(token)
}

/// Deterministic dev-server port derived from a stable per-app key + platform,
/// so a restarted client reconnects to the same port (and the same adb/hdc
/// forward) without the host re-publishing a fresh OS-assigned port. FNV-1a over
/// `"{app_key}:{platform}"` mapped into a stable private range (39000–39999).
/// `app_key` is any value stable across the host's dev restarts (the dev flow
/// passes the project root path).
pub fn dev_port(app_key: &str, platform: &str) -> u16 {
    lingxia_control_protocol::dev_session::dev_port(app_key, platform)
}

fn run_server(
    listener: TcpListener,
    writer: Arc<SessionLogWriter>,
    state: Arc<DevServerState>,
    stop_flag: Arc<AtomicBool>,
) {
    while !stop_flag.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let writer = writer.clone();
                let state = state.clone();
                let stop_flag = stop_flag.clone();
                thread::spawn(move || {
                    if let Err(err) = handle_connection(stream, &writer, &state)
                        && !stop_flag.load(Ordering::Acquire)
                        && !is_expected_websocket_shutdown_error(&err)
                    {
                        eprintln!("[lingxia dev] websocket connection failed: {err}");
                    }
                });
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(err) => {
                eprintln!("[lingxia dev] websocket accept failed: {err}");
                break;
            }
        }
    }
}

fn handle_connection(
    stream: TcpStream,
    writer: &SessionLogWriter,
    state: &Arc<DevServerState>,
) -> Result<()> {
    // A peer that never finishes its request or handshake must not hold a thread for good.
    stream
        .set_read_timeout(Some(PRE_AUTH_TIMEOUT))
        .context("Failed to set the dev connection read timeout")?;
    stream
        .set_write_timeout(Some(PRE_AUTH_TIMEOUT))
        .context("Failed to set the dev connection write timeout")?;
    if !is_websocket_request(&stream)? {
        return handle_http_connection(stream, state.as_ref());
    }
    let (mut websocket, handshake_token) = accept_websocket(stream)?;
    let first = read_wire_message(&mut websocket)?;

    // Mobile dev-bridge pairing & mutual auth paths.
    if let Some(pairing) = state.pairing.get() {
        if let DevSessionMessage::PairInit { device_id, .. }
        | DevSessionMessage::AuthInit { device_id, .. } = &first
            && !lingxia_control_protocol::dev_pairing::is_device_id(device_id)
        {
            let _ = websocket.close(None);
            return Err(anyhow!("Rejected a device with a malformed id"));
        }
        match first {
            DevSessionMessage::PairInit {
                version,
                device_id,
                device_name,
                platform,
                spake2_msg,
            } => {
                return handle_pair_handshake(
                    &mut websocket,
                    pairing,
                    version,
                    device_id,
                    device_name,
                    platform,
                    spake2_msg,
                );
            }
            DevSessionMessage::AuthInit {
                version,
                device_id,
                device_name,
                platform,
                client_nonce,
                mode,
                cli_id,
            } => {
                let Some(claim) = handle_mutual_auth(
                    &mut websocket,
                    pairing,
                    version,
                    device_id,
                    device_name,
                    platform,
                    client_nonce,
                    mode,
                    cli_id,
                )?
                else {
                    let _ = websocket.close(None);
                    return Ok(());
                };
                let hello = read_wire_message(&mut websocket)?;
                let DevSessionMessage::Hello {
                    version,
                    role: DevSessionRole::Runtime,
                    capabilities: peer_capabilities,
                    build: peer_build,
                } = hello
                else {
                    return Err(anyhow!("Expected Runtime Hello after mutual auth"));
                };
                if !lingxia_control_protocol::dev_session::compat::speaks_dev_protocol(version) {
                    let _ = websocket.close(None);
                    return Err(anyhow!(
                        "Unsupported dev session protocol version {version}; this CLI speaks {}",
                        lingxia_control_protocol::dev_session::compat::protocol_span()
                    ));
                }
                state.runtime_rejected.store(false, Ordering::Release);
                if state.report_view_wire(peer_build.as_ref()) {
                    return Ok(());
                }
                admit(&mut websocket)?;
                state.set_runtime_build(peer_build);
                state.set_runtime_capabilities(peer_capabilities);
                state.runtime_connected_now();
                super::pairing::write_bound_device(
                    Some(state.output.root()),
                    Some(&claim.device_id),
                );
                let res = handle_devtool_connection(websocket, writer, state);
                drop(claim);
                super::pairing::write_bound_device(Some(state.output.root()), None);
                return res;
            }
            DevSessionMessage::Hello {
                role: DevSessionRole::Runtime,
                ..
            } => {
                state.runtime_rejected.store(true, Ordering::Release);
                let _ = websocket.close(None);
                return Err(anyhow!(
                    "Rejected legacy app (baked devWsUrl without pairing). \
                     Rebuild it once with the new CLI (`lingxia dev`)."
                ));
            }
            other => {
                // A paired session listens on every interface: a plain Hello is this
                // machine's `lxdev`, from loopback and with the session token.
                let local = websocket
                    .get_ref()
                    .peer_addr()
                    .is_ok_and(|addr| addr.ip().to_canonical().is_loopback());
                if !local {
                    let _ = websocket.close(None);
                    return Err(anyhow!(
                        "Rejected a dev websocket client from another machine: a paired session \
                         takes controllers only on loopback"
                    ));
                }
                return handle_hello_connection(websocket, handshake_token, other, writer, state);
            }
        }
    }

    handle_hello_connection(websocket, handshake_token, first, writer, state)
}

fn handle_hello_connection(
    mut websocket: WebSocket<DevSocket>,
    handshake_token: Option<String>,
    hello: DevSessionMessage,
    writer: &SessionLogWriter,
    state: &Arc<DevServerState>,
) -> Result<()> {
    let DevSessionMessage::Hello {
        version,
        role,
        capabilities: peer_capabilities,
        build: peer_build,
    } = hello
    else {
        return Err(anyhow!("First websocket message must be hello"));
    };
    if !lingxia_control_protocol::dev_session::compat::speaks_dev_protocol(version) {
        let _ = websocket.close(None);
        return Err(anyhow!(
            "Unsupported dev session protocol version {version}; this CLI speaks {}",
            lingxia_control_protocol::dev_session::compat::protocol_span()
        ));
    }
    if !state.authorizes(handshake_token.as_deref()) {
        let _ = websocket.close(None);
        if role == DevSessionRole::Runtime {
            state.runtime_rejected.store(true, Ordering::Release);
            return Err(anyhow!(
                "Rejected the app: its session token does not match this session. It was \
                 built for another session; rebuild it here with `lingxia dev` (or \
                 reinstall the Runner)"
            ));
        }
        return Err(anyhow!(
            "Rejected dev websocket client with a missing or wrong session token"
        ));
    }
    admit(&mut websocket)?;
    match role {
        DevSessionRole::Runtime => {
            state.runtime_rejected.store(false, Ordering::Release);
            if state.report_view_wire(peer_build.as_ref()) {
                return Ok(());
            }
            state.set_runtime_build(peer_build);
            state.set_runtime_capabilities(peer_capabilities);
            state.runtime_connected_now();
            handle_devtool_connection(websocket, writer, state)
        }
        DevSessionRole::Controller => handle_client_connection(websocket, state),
        DevSessionRole::Companion => Err(anyhow!(
            "Companion participants use the supervised session transport"
        )),
    }
}

fn handle_pair_handshake(
    websocket: &mut WebSocket<DevSocket>,
    pairing: &PairingServerState,
    version: u32,
    device_id: String,
    device_name: String,
    platform: String,
    spake2_msg: String,
) -> Result<()> {
    use lingxia_control_protocol::dev_pairing::{PairServer, random_token};

    if !lingxia_control_protocol::dev_session::compat::speaks_dev_protocol(version) {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::PairResult {
                ok: false,
                encrypted_grant: None,
                aead_nonce: None,
                error: Some(format!(
                    "Unsupported protocol version {version}; upgrade CLI or rebuild app"
                )),
            },
        );
        return Err(anyhow!("Unsupported pairing protocol version {version}"));
    }

    if let Some(expected_platform) = pairing.platform_filter.as_deref()
        && !platform.eq_ignore_ascii_case(expected_platform)
    {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::PairResult {
                ok: false,
                encrypted_grant: None,
                aead_nonce: None,
                error: Some(format!(
                    "This session targets {expected_platform}; ignoring {platform} device"
                )),
            },
        );
        let _ = websocket.close(None);
        return Ok(());
    }

    if !pairing.pairing_open.load(Ordering::Acquire) {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::PairResult {
                ok: false,
                encrypted_grant: None,
                aead_nonce: None,
                error: Some("Pairing window is closed".to_string()),
            },
        );
        let _ = websocket.close(None);
        return Ok(());
    }

    let Some(code) = pairing.request_pin_from_user(&device_name, &platform) else {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::PairResult {
                ok: false,
                encrypted_grant: None,
                aead_nonce: None,
                error: Some("Pairing cancelled".to_string()),
            },
        );
        let _ = websocket.close(None);
        return Ok(());
    };

    let (server, server_msg, server_confirm) =
        match PairServer::respond(&code, &spake2_msg, &device_id) {
            Ok(v) => v,
            Err(_) => {
                eprintln!("  ✗ Invalid PIN format — enter the 6-digit code shown on your phone.");
                let _ = send_wire_message(
                    websocket,
                    &DevSessionMessage::PairResult {
                        ok: false,
                        encrypted_grant: None,
                        aead_nonce: None,
                        error: Some("Wrong PIN".to_string()),
                    },
                );
                let _ = websocket.close(None);
                return Ok(());
            }
        };

    send_wire_message(
        websocket,
        &DevSessionMessage::PairChallenge {
            spake2_msg: server_msg,
            server_confirm,
        },
    )?;

    let confirm_msg = read_wire_message(websocket)?;
    let DevSessionMessage::PairConfirm { client_confirm } = confirm_msg else {
        return Err(anyhow!("Expected PairConfirm during SPAKE2 handshake"));
    };

    if !server.verify_client_confirm(&client_confirm) {
        let attempts = pairing.failed_attempts.fetch_add(1, Ordering::AcqRel) + 1;
        let locked = attempts >= 3;
        if locked {
            pairing.pairing_open.store(false, Ordering::Release);
            pairing.close_pairing_window_mdns();
            eprintln!("  ✗ Pairing locked after {attempts} wrong PINs.");
        } else {
            eprintln!("  ✗ Wrong PIN ({attempts}/3) — check your phone and try again.");
        }
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::PairResult {
                ok: false,
                encrypted_grant: None,
                aead_nonce: None,
                error: Some(if locked {
                    "Pairing locked after 3 failed attempts".to_string()
                } else {
                    "Wrong PIN".to_string()
                }),
            },
        );
        let _ = websocket.close(None);
        return Ok(());
    }

    // Close pairing window, issue fresh deviceToken bound to device_id, and persist. Taken
    // at once: handshakes queued behind the PIN prompt may not grant once another paired
    // or the window locked.
    if !pairing.pairing_open.swap(false, Ordering::AcqRel) {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::PairResult {
                ok: false,
                encrypted_grant: None,
                aead_nonce: None,
                error: Some("Pairing window is closed".to_string()),
            },
        );
        let _ = websocket.close(None);
        return Ok(());
    }
    pairing.close_pairing_window_mdns();

    let device_token = random_token();
    let (encrypted_grant, aead_nonce) = server
        .issue_encrypted_grant(&pairing.identity, &device_token)
        .map_err(|err| anyhow!("Failed to encrypt pairing grant: {err}"))?;

    let now = chrono::Utc::now();
    pairing.devices.upsert(super::pairing::PairedDeviceRecord {
        device_id: device_id.clone(),
        device_name: device_name.clone(),
        platform: platform.clone(),
        device_token,
        paired_at: now,
        last_seen: now,
        host_id: pairing
            .host_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
    })?;

    send_wire_message(
        websocket,
        &DevSessionMessage::PairResult {
            ok: true,
            encrypted_grant: Some(encrypted_grant),
            aead_nonce: Some(aead_nonce),
            error: None,
        },
    )?;

    eprintln!(
        "  ✓ Paired {} ({}, id: {})",
        device_name,
        platform,
        &device_id[..device_id.len().min(8)]
    );
    let _ = pairing
        .paired_done_tx
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send((device_name, platform));
    Ok(())
}

/// The authenticated device's claim on the session; `None` when it was turned away.
#[allow(clippy::too_many_arguments)]
fn handle_mutual_auth<'a>(
    websocket: &mut WebSocket<DevSocket>,
    pairing: &'a PairingServerState,
    version: u32,
    device_id: String,
    device_name: String,
    platform: String,
    client_nonce: String,
    mode: lingxia_control_protocol::dev_session::AuthMode,
    expected_cli_id: Option<String>,
) -> Result<Option<DeviceClaim<'a>>> {
    use lingxia_control_protocol::dev_pairing::{
        encrypt_bootstrap_device_token, random_nonce, random_token, verify_auth_proof,
    };
    use lingxia_control_protocol::dev_session::AuthMode;

    if !lingxia_control_protocol::dev_session::compat::speaks_dev_protocol(version) {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::AuthResult {
                ok: false,
                encrypted_device_token: None,
                aead_nonce: None,
                error: Some(format!("Unsupported protocol version {version}")),
                revoked: false,
            },
        );
        return Err(anyhow!("Unsupported auth protocol version {version}"));
    }

    if let Some(ref wanted) = expected_cli_id
        && wanted != &pairing.identity.cli_id()
    {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::AuthResult {
                ok: false,
                encrypted_device_token: None,
                aead_nonce: None,
                error: Some("CLI identity mismatch".to_string()),
                revoked: false,
            },
        );
        return Err(anyhow!("Rejected auth for different CLI id {wanted}"));
    }

    if let Some(expected_platform) = pairing.platform_filter.as_deref()
        && !platform.eq_ignore_ascii_case(expected_platform)
    {
        let _ = send_wire_message(
            websocket,
            &DevSessionMessage::AuthResult {
                ok: false,
                encrypted_device_token: None,
                aead_nonce: None,
                error: Some(format!(
                    "This session targets {expected_platform}; ignoring {platform} device '{device_name}'"
                )),
                revoked: false,
            },
        );
        // Silently ignore devices of another platform so we don't spam stderr or break progress bars.
        return Ok(None);
    }

    let server_nonce = random_nonce();
    let signature = pairing.identity.sign_auth_challenge(
        client_nonce.as_bytes(),
        server_nonce.as_bytes(),
        &device_id,
    );
    send_wire_message(
        websocket,
        &DevSessionMessage::AuthChallenge {
            cli_id: pairing.identity.cli_id(),
            cli_key: pairing.identity.cli_key_b64(),
            server_nonce: server_nonce.clone(),
            signature,
        },
    )?;

    let proof_msg = read_wire_message(websocket)?;
    let DevSessionMessage::AuthProof { proof } = proof_msg else {
        return Err(anyhow!("Expected AuthProof after AuthChallenge"));
    };

    match mode {
        AuthMode::DeviceToken => {
            let Some(record) = pairing.devices.find_by_id(&device_id)? else {
                let _ = send_wire_message(
                    websocket,
                    &DevSessionMessage::AuthResult {
                        ok: false,
                        encrypted_device_token: None,
                        aead_nonce: None,
                        error: Some("Device is not paired or was unpaired on this CLI".to_string()),
                        revoked: true,
                    },
                );
                let _ = websocket.close(None);
                return Ok(None);
            };
            if !verify_auth_proof(
                &record.device_token,
                server_nonce.as_bytes(),
                client_nonce.as_bytes(),
                &device_id,
                &proof,
            ) {
                let _ = send_wire_message(
                    websocket,
                    &DevSessionMessage::AuthResult {
                        ok: false,
                        encrypted_device_token: None,
                        aead_nonce: None,
                        error: Some("Invalid device token proof".to_string()),
                        revoked: true,
                    },
                );
                return Err(anyhow!(
                    "Rejected device '{device_name}' ({device_id}): invalid HMAC proof"
                ));
            }
            let claim = match pairing.claim_device(&device_id, &device_name) {
                Ok(claim) => claim,
                Err(reason) => {
                    let _ = send_wire_message(
                        websocket,
                        &DevSessionMessage::AuthResult {
                            ok: false,
                            encrypted_device_token: None,
                            aead_nonce: None,
                            error: Some(reason.clone()),
                            revoked: false,
                        },
                    );
                    return Err(anyhow!("{reason}"));
                }
            };
            let _ = pairing.devices.touch_last_seen(&device_id);
            send_wire_message(
                websocket,
                &DevSessionMessage::AuthResult {
                    ok: true,
                    encrypted_device_token: None,
                    aead_nonce: None,
                    error: None,
                    revoked: false,
                },
            )?;
            eprintln!(
                "  ✓ Authenticated {} ({}, id: {})",
                device_name,
                platform,
                &device_id[..device_id.len().min(8)]
            );
            Ok(Some(claim))
        }
        AuthMode::Bootstrap => {
            let redeemed = pairing.redeem_bootstrap(&device_id, &device_name, |token| {
                verify_auth_proof(
                    token,
                    server_nonce.as_bytes(),
                    client_nonce.as_bytes(),
                    &device_id,
                    &proof,
                )
            });
            let (claim, bootstrap_token) = match redeemed {
                Ok(redeemed) => redeemed,
                Err(BootstrapRejection::Token) => {
                    let _ = send_wire_message(
                        websocket,
                        &DevSessionMessage::AuthResult {
                            ok: false,
                            encrypted_device_token: None,
                            aead_nonce: None,
                            error: Some(
                                "Bootstrap token is missing, invalid, or already consumed"
                                    .to_string(),
                            ),
                            revoked: true,
                        },
                    );
                    return Err(anyhow!(
                        "Rejected bootstrap auth from '{device_name}' ({device_id}): token invalid or already used"
                    ));
                }
                Err(BootstrapRejection::Claim(reason)) => {
                    let _ = send_wire_message(
                        websocket,
                        &DevSessionMessage::AuthResult {
                            ok: false,
                            encrypted_device_token: None,
                            aead_nonce: None,
                            error: Some(reason.clone()),
                            revoked: false,
                        },
                    );
                    return Err(anyhow!("{reason}"));
                }
            };
            let new_device_token = random_token();
            let (ct, nonce) = encrypt_bootstrap_device_token(
                &bootstrap_token,
                server_nonce.as_bytes(),
                client_nonce.as_bytes(),
                &new_device_token,
            )
            .map_err(|err| anyhow!("Failed to encrypt rotated device token: {err}"))?;
            let now = chrono::Utc::now();
            pairing.devices.upsert(super::pairing::PairedDeviceRecord {
                device_id: device_id.clone(),
                device_name: device_name.clone(),
                platform: platform.clone(),
                device_token: new_device_token,
                paired_at: now,
                last_seen: now,
                host_id: pairing
                    .host_id
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone(),
            })?;
            send_wire_message(
                websocket,
                &DevSessionMessage::AuthResult {
                    ok: true,
                    encrypted_device_token: Some(ct),
                    aead_nonce: Some(nonce),
                    error: None,
                    revoked: false,
                },
            )?;
            eprintln!(
                "  ✓ Bootstrapped & paired {} ({}, id: {})",
                device_name,
                platform,
                &device_id[..device_id.len().min(8)]
            );
            let _ = pairing
                .paired_done_tx
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send((device_name, platform));
            Ok(Some(claim))
        }
    }
}

/// Capture the session credential from the HTTP upgrade target. Protocol
/// messages carry identity and capabilities, never transport credentials.
#[allow(clippy::result_large_err)] // Tungstenite fixes this type in its callback contract.
/// How long a peer that has not authenticated may take per read or write.
const PRE_AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// The largest message a peer that has not authenticated may send: a hello, a pairing step.
const PRE_AUTH_MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// Lifts the pre-auth bounds once `websocket`'s peer is admitted: a session idles for as long
/// as it likes and carries frames up to the session limit.
fn admit(websocket: &mut WebSocket<DevSocket>) -> Result<()> {
    let stream = websocket.get_mut();
    stream
        .set_read_timeout(None)
        .context("Failed to clear the dev websocket read timeout")?;
    stream
        .set_write_timeout(None)
        .context("Failed to clear the dev websocket write timeout")?;
    websocket.set_config(|config| {
        config.max_frame_size = Some(DEV_SESSION_MAX_MESSAGE_BYTES);
        config.max_message_size = Some(DEV_SESSION_MAX_MESSAGE_BYTES);
    });
    Ok(())
}

#[allow(clippy::result_large_err)]
fn accept_websocket(stream: TcpStream) -> Result<(WebSocket<DevSocket>, Option<String>)> {
    let mut handshake_token = None;
    let mut websocket = accept_hdr(
        DevSocket::new(stream),
        |request: &Request, response: Response| {
            handshake_token = lingxia_control_protocol::dev_session::token_from_ws_url(
                &request.uri().to_string(),
            );
            Ok(response)
        },
    )
    .map_err(|err| anyhow!("Failed to accept websocket: {err}"))?;
    // Until `admit`: a peer anyone on the network can be may not hold 40 MiB of memory.
    websocket.set_config(|config| {
        config.max_frame_size = Some(PRE_AUTH_MAX_MESSAGE_BYTES);
        config.max_message_size = Some(PRE_AUTH_MAX_MESSAGE_BYTES);
    });
    Ok((websocket, handshake_token))
}

fn is_websocket_request(stream: &TcpStream) -> Result<bool> {
    let mut buf = [0u8; 2048];
    let n = stream
        .peek(&mut buf)
        .context("Failed to inspect dev server request")?;
    let request = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
    Ok(request.contains("\r\nupgrade: websocket")
        || request.contains("\nupgrade: websocket")
        || request.contains("\r\nsec-websocket-key:")
        || request.contains("\nsec-websocket-key:"))
}

fn handle_http_connection(mut stream: TcpStream, state: &DevServerState) -> Result<()> {
    let request = read_http_request_head(&mut stream)?;
    let Some((method, raw_target)) = parse_http_request_line(&request) else {
        return write_http_error(&mut stream, 400, "Bad Request");
    };
    if method != "GET" {
        return write_http_error(&mut stream, 405, "Method Not Allowed");
    }
    let target = raw_target
        .split_once('?')
        .map(|(path, _)| path)
        .unwrap_or(raw_target);

    // A paired device's request is answered with a MAC it checks: see `sign_http_response`.
    let mut signer = None;
    if let Some(pairing) = state.pairing.get() {
        let Some(signed) = verify_paired_http_request(&request, pairing, method, target) else {
            return write_http_error(&mut stream, 403, "Forbidden");
        };
        signer = Some(signed);
    } else {
        let presented = lingxia_control_protocol::dev_session::token_from_ws_url(raw_target);
        if !state.authorizes(presented.as_deref()) {
            return write_http_error(&mut stream, 403, "Forbidden");
        }
    }
    // The runtime reads 404 as "not published here" and keeps its own
    // source; any other failure is an error it reports and backs off from.
    let (status, content_type, body) = match handle_dev_lxapp_http_request(state, target) {
        Ok(Some((content_type, body))) => (200, content_type, body),
        Ok(None) => (404, "text/plain; charset=utf-8", b"Not Found".to_vec()),
        Err(err) => (
            400,
            "text/plain; charset=utf-8",
            err.to_string().into_bytes(),
        ),
    };
    let response_auth = match signer {
        Some((token, nonce)) => Some(
            lingxia_control_protocol::dev_pairing::sign_http_response(
                &token, &nonce, status, &body,
            )
            .map_err(|err| anyhow!(err))?,
        ),
        None => None,
    };
    write_signed_http_response(
        &mut stream,
        status,
        content_type,
        &body,
        response_auth.as_deref(),
    )
}

/// The paired device's token and the request's nonce, which sign the response; `None` when
/// the request is not a paired device's.
fn verify_paired_http_request(
    raw_request: &str,
    pairing: &PairingServerState,
    method: &str,
    path: &str,
) -> Option<(String, String)> {
    use lingxia_control_protocol::dev_pairing::{
        HTTP_HEADER_AUTH, HTTP_HEADER_DEVICE, HTTP_HEADER_NONCE, HTTP_HEADER_TIMESTAMP,
        HttpAuthHeaders, verify_http_request,
    };
    let mut device_id = None;
    let mut timestamp = None;
    let mut nonce = None;
    let mut auth = None;
    for line in raw_request.lines().skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let val = value.trim();
        if name.eq_ignore_ascii_case(HTTP_HEADER_DEVICE) {
            device_id = Some(val.to_string());
        } else if name.eq_ignore_ascii_case(HTTP_HEADER_TIMESTAMP) {
            timestamp = val.parse::<i64>().ok();
        } else if name.eq_ignore_ascii_case(HTTP_HEADER_NONCE) {
            nonce = Some(val.to_string());
        } else if name.eq_ignore_ascii_case(HTTP_HEADER_AUTH) {
            auth = Some(val.to_string());
        }
    }
    let (Some(device_id), Some(timestamp), Some(nonce), Some(auth)) =
        (device_id, timestamp, nonce, auth)
    else {
        return None;
    };
    let Ok(Some(record)) = pairing.devices.find_by_id(&device_id) else {
        return None;
    };
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let headers = HttpAuthHeaders {
        device_id,
        timestamp,
        nonce,
        auth,
    };
    verify_http_request(&record.device_token, method, path, &headers, now_secs)
        .then_some((record.device_token, headers.nonce))
}

fn read_http_request_head(stream: &mut TcpStream) -> Result<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 512];
    loop {
        let n = stream
            .read(&mut chunk)
            .context("Failed to read HTTP request")?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|window| window == b"\r\n\r\n") || buf.len() > 16 * 1024 {
            break;
        }
    }
    String::from_utf8(buf).context("HTTP request was not valid UTF-8")
}

fn parse_http_request_line(request: &str) -> Option<(&str, &str)> {
    let line = request.lines().next()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    Some((method, target))
}

/// `None` is a 404: no such endpoint, an app id this session does not
/// publish, or a file its manifest does not list.
fn handle_dev_lxapp_http_request(
    state: &DevServerState,
    target: &str,
) -> Result<Option<(&'static str, Vec<u8>)>> {
    if let Some(name) = target.strip_prefix(DEV_HOST_FONT_HTTP_PREFIX) {
        return Ok(state
            .host_font(name)
            .map(|body| ("application/octet-stream", body)));
    }
    let Some(rest) = target.strip_prefix(DEV_LXAPP_HTTP_PREFIX) else {
        return Ok(None);
    };

    if let Some(app_id) = rest.strip_suffix("/manifest.json") {
        let app_id = decode_url_path_component(app_id)?;
        if !super::lxapp_manifest::is_published(&state.store(), &app_id) {
            return Ok(None);
        }
        let manifest = super::lxapp_manifest::load_manifest(&state.store(), &app_id)?;
        let body = serde_json::to_vec_pretty(&manifest)?;
        return Ok(Some(("application/json; charset=utf-8", body)));
    }

    if let Some((app_id, archive)) = rest.split_once("/bundle/") {
        let app_id = decode_url_path_component(app_id)?;
        let Some(hash) = decode_url_path_component(archive)?
            .strip_suffix(".tar.zst")
            .map(str::to_owned)
        else {
            return Ok(None);
        };
        return dev_lxapp_bundle_archive(state, &app_id, &hash);
    }

    // A file by the hash its manifest lists: the bytes that manifest described, whatever
    // a later build or hot swap has written since.
    if let Some((app_id, hash)) = rest.split_once("/blob/") {
        let app_id = decode_url_path_component(app_id)?;
        if !super::lxapp_manifest::is_published(&state.store(), &app_id) {
            return Ok(None);
        }
        return Ok(
            super::lxapp_manifest::read_blob(&state.store(), &app_id, hash)
                .map(|body| ("application/octet-stream", body)),
        );
    }

    let Some((app_id, relative_path)) = rest.split_once("/files/") else {
        return Ok(None);
    };
    let app_id = decode_url_path_component(app_id)?;
    let relative_path = decode_url_path_component(relative_path)?;
    if !super::lxapp_manifest::is_published(&state.store(), &app_id) {
        return Ok(None);
    }
    let manifest = super::lxapp_manifest::load_manifest(&state.store(), &app_id)?;
    let Some(listed) = manifest
        .files
        .iter()
        .find(|file| file.path == relative_path)
    else {
        return Ok(None);
    };
    if let Some(body) = super::lxapp_manifest::read_blob(&state.store(), &app_id, &listed.hash) {
        return Ok(Some((content_type_for_path(&relative_path), body)));
    }
    let file_path = super::lxapp_manifest::resolve_published_file(
        &state.store(),
        &app_id,
        &relative_path,
        &state.build_dir(&app_id),
    )?;
    let body = std::fs::read(&file_path)
        .with_context(|| format!("Failed to read {}", file_path.display()))?;
    Ok(Some((content_type_for_path(&relative_path), body)))
}

/// Every file of `app_id`'s published bundle as one zstd tar, for a client syncing
/// a whole bundle in one request; pages repeat the UI runtime, which the long
/// window compresses away (6.5 MB of pages to about 0.3 MB). `None` (a 404) when the bundle is not
/// published or `hash` is neither its current hash nor one of its kept snapshots.
fn dev_lxapp_bundle_archive(
    state: &DevServerState,
    app_id: &str,
    hash: &str,
) -> Result<Option<(&'static str, Vec<u8>)>> {
    let store = state.store();
    if !super::lxapp_manifest::is_published(&store, app_id) {
        return Ok(None);
    }
    let current = super::lxapp_manifest::load_manifest(&store, app_id)?;
    let manifest = if current.dist_hash == hash {
        current
    } else {
        // A client that read an earlier manifest gets that manifest's bytes.
        match super::lxapp_manifest::load_snapshot(&store, app_id, hash)? {
            Some(snapshot) => snapshot,
            None => return Ok(None),
        }
    };
    let built = state.build_dir(app_id);
    let mut archive = tar::Builder::new(Vec::new());
    for file in &manifest.files {
        if let Some(body) = super::lxapp_manifest::read_blob(&store, app_id, &file.hash) {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            archive
                .append_data(&mut header, &file.path, body.as_slice())
                .with_context(|| format!("Failed to archive {}", file.path))?;
            continue;
        }
        let file_path =
            super::lxapp_manifest::resolve_published_file(&store, app_id, &file.path, &built)?;
        let body = std::fs::read(&file_path)
            .with_context(|| format!("Failed to read {}", file_path.display()))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        archive
            .append_data(&mut header, &file.path, body.as_slice())
            .with_context(|| format!("Failed to archive {}", file.path))?;
    }
    let tar = archive
        .into_inner()
        .context("Failed to finish dev bundle archive")?;
    let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 3)
        .context("Failed to start dev bundle compression")?;
    encoder
        .long_distance_matching(true)
        .and_then(|()| encoder.window_log(DEV_BUNDLE_WINDOW_LOG))
        .context("Failed to configure dev bundle compression")?;
    std::io::Write::write_all(&mut encoder, &tar).context("Failed to compress dev bundle")?;
    let body = encoder
        .finish()
        .context("Failed to finish dev bundle compression")?;
    Ok(Some(("application/zstd", body)))
}

fn decode_url_path_component(value: &str) -> Result<String> {
    urlencoding::decode(value)
        .map(|value| value.into_owned())
        .map_err(|err| anyhow!("invalid URL path encoding: {}", err))
}

fn content_type_for_path(path: &str) -> &'static str {
    match Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<()> {
    write_signed_http_response(stream, status, content_type, body, None)
}

fn write_signed_http_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    response_auth: Option<&str>,
) -> Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Cache-Control: no-store\r\n\
         {}\
         Connection: close\r\n\r\n",
        body.len(),
        response_auth
            .map(|auth| format!(
                "{}: {auth}\r\n",
                lingxia_control_protocol::dev_pairing::HTTP_HEADER_RESPONSE_AUTH
            ))
            .unwrap_or_default(),
    )
    .context("Failed to write HTTP response headers")?;
    stream
        .write_all(body)
        .context("Failed to write HTTP response body")?;
    Ok(())
}

fn write_http_error(stream: &mut TcpStream, status: u16, message: &str) -> Result<()> {
    write_http_response(
        stream,
        status,
        "text/plain; charset=utf-8",
        message.as_bytes(),
    )
}

fn handle_devtool_connection(
    mut websocket: WebSocket<DevSocket>,
    writer: &SessionLogWriter,
    state: &Arc<DevServerState>,
) -> Result<()> {
    websocket
        .get_mut()
        .set_read_timeout(Some(Duration::from_millis(100)))
        .context("Failed to set devtool websocket read timeout")?;

    let (outgoing_tx, outgoing_rx) = mpsc::channel::<DevSessionMessage>();
    // Through `adb reverse` the app's connection arrives from loopback.
    let over_usb = websocket
        .get_ref()
        .peer_addr()
        .is_ok_and(|peer| peer.ip().is_loopback());
    let link_sender = outgoing_tx.clone();
    let push_sender = outgoing_tx.clone();
    let startup = state.begin_mock_startup();
    let (runtime_id, replaced_runtime) = state.claim_runtime_sender(outgoing_tx);
    let link = RuntimeLink {
        id: runtime_id,
        sender: link_sender,
        over_usb,
    };
    if replaced_runtime {
        eprintln!("[lingxia dev] devtool runtime reconnected; replacing stale runtime connection");
        DevServerState::drop_dev_mocks(state);
    } else {
        match state.runtime_build().and_then(|build| build.view) {
            Some(view) => println!("  ✓ app connected (View wire {view})"),
            None => println!("  ✓ app connected"),
        }
    }
    // The runtime's mocks end with its connection: load them again, off
    // this thread, which routes the answers.
    let pushing = Arc::clone(state);
    let runtime = (runtime_id, push_sender);
    thread::spawn(move || {
        pushing.push_host_theme();
        pushing.push_all_mocks(&runtime);
        drop(startup);
        pushing.catch_up(runtime_id);
        pushing.follow_owed_reload(&runtime);
    });

    let result = thread::scope(|scope| {
        let (event_tx, event_rx) = mpsc::sync_channel(RUNTIME_EVENT_QUEUE_CAPACITY);
        let persistence = scope
            .spawn(move || persist_runtime_events(event_rx, |events| writer.append_events(events)));
        let mut dropped_event_batch_warning = false;
        let connection_result = loop {
            if let Err(err) = drain_outgoing_messages(&mut websocket, &outgoing_rx) {
                if is_expected_websocket_shutdown_error(&err) {
                    break Ok(());
                }
                break Err(err);
            }

            match websocket.read() {
                Ok(message) => match parse_text_message(message)? {
                    ParsedWireMessage::Wire(message) => {
                        route_runtime_message(
                            *message,
                            &link,
                            state,
                            &event_tx,
                            &mut dropped_event_batch_warning,
                        )?;
                    }
                    ParsedWireMessage::Ignored => {}
                    ParsedWireMessage::Closed => break Ok(()),
                },
                Err(WsError::Io(err))
                    if err.kind() == std::io::ErrorKind::WouldBlock
                        || err.kind() == std::io::ErrorKind::TimedOut => {}
                Err(err) if is_expected_tungstenite_shutdown_error(&err) => break Ok(()),
                Err(WsError::ConnectionClosed) | Err(WsError::AlreadyClosed) => break Ok(()),
                Err(err) => break Err(err.into()),
            }
        };
        drop(event_tx);
        let persistence_result = persistence
            .join()
            .map_err(|_| anyhow!("session log writer thread panicked"))?;
        connection_result.and(persistence_result)
    });

    DevServerState::drop_runtime(state, runtime_id);
    result
}

/// The runtime connection a message came in on.
#[derive(Clone)]
struct RuntimeLink {
    id: u64,
    sender: Sender<DevSessionMessage>,
    over_usb: bool,
}

fn route_runtime_message(
    message: DevSessionMessage,
    link: &RuntimeLink,
    state: &Arc<DevServerState>,
    event_tx: &mpsc::SyncSender<Vec<DevSessionEvent>>,
    dropped_event_batch_warning: &mut bool,
) -> Result<()> {
    match message {
        DevSessionMessage::EventBatch { events } => {
            if events.iter().any(DevSessionEvent::is_presented) {
                state.mark_runtime_presented();
            }
            if let Some(foreground) = events.iter().rev().find_map(DevSessionEvent::as_app_state) {
                let came_back = state.set_app_foreground(foreground);
                if foreground {
                    state.forward_held_cancels();
                }
                // What the background held back: an open, a reload of a rebuilt lxapp.
                if came_back {
                    let state = Arc::clone(state);
                    thread::spawn(move || {
                        state.push_missed_mocks();
                        state.catch_up_current();
                    });
                }
            }
            match event_tx.try_send(events) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(events)) => {
                    if !*dropped_event_batch_warning {
                        eprintln!(
                            "[lingxia dev] session log writer fell behind; dropping a batch of {} events",
                            events.len()
                        );
                        *dropped_event_batch_warning = true;
                    }
                }
                Err(mpsc::TrySendError::Disconnected(_)) => {
                    return Err(anyhow!("session log writer stopped"));
                }
            }
        }
        DevSessionMessage::Response(response) => {
            let id = response.id.clone();
            let payload = DevSessionMessage::Response(response);
            if let Some(tx) = state.take_pending_result(&id) {
                let _ = tx.send(payload);
            }
        }
        // A host run's `t.scenario.use()` reaches the companion this way;
        // the relay can wait on it, so it must not hold up this connection.
        DevSessionMessage::Request(request)
            if request
                .method
                .starts_with(lingxia_control_protocol::methods::session::companion::PREFIX) =>
        {
            let state = Arc::clone(state);
            // Not to a successor, whose own request may have the same id.
            let sender = link.sender.clone();
            let runtime_id = link.id;
            thread::spawn(move || {
                let reply = state.companion_reply_to(
                    Some(runtime_id),
                    request.id,
                    &request.method,
                    request.params,
                );
                let _ = sender.send(reply);
            });
        }
        // The Runner's Inspector. A change waits on this very connection.
        DevSessionMessage::Request(request)
            if request
                .method
                .starts_with(lingxia_control_protocol::methods::session::mock::PREFIX) =>
        {
            let link = link.clone();
            let state = Arc::clone(state);
            thread::spawn(move || {
                let runtime = Some((link.id, link.sender.clone()));
                let reply = state.mock_reply(runtime, request.id, &request.method, request.params);
                let _ = link.sender.send(reply);
            });
        }
        // Answered here, never relayed; a drive can wait on the phone.
        DevSessionMessage::Request(request)
            if request
                .method
                .starts_with(lingxia_control_protocol::methods::session::operator::PREFIX) =>
        {
            // Answered for, and only to, the connection that asked.
            let link = link.clone();
            let state = Arc::clone(state);
            thread::spawn(move || {
                let reply = state.operator_reply(
                    operator_relay::Caller::Runtime {
                        id: link.id,
                        over_usb: link.over_usb,
                    },
                    request.id,
                    &request.method,
                    request.params,
                );
                let _ = link.sender.send(reply);
            });
        }
        DevSessionMessage::Hello { .. }
        | DevSessionMessage::Request(_)
        | DevSessionMessage::AuthInit { .. }
        | DevSessionMessage::AuthChallenge { .. }
        | DevSessionMessage::AuthProof { .. }
        | DevSessionMessage::AuthResult { .. }
        | DevSessionMessage::PairInit { .. }
        | DevSessionMessage::PairChallenge { .. }
        | DevSessionMessage::PairConfirm { .. }
        | DevSessionMessage::PairResult { .. } => {}
    }
    Ok(())
}

fn persist_runtime_events(
    event_rx: mpsc::Receiver<Vec<DevSessionEvent>>,
    mut persist: impl FnMut(&[DevSessionEvent]) -> Result<()>,
) -> Result<()> {
    while let Ok(events) = event_rx.recv() {
        persist(&events)?;
    }
    Ok(())
}

fn is_expected_websocket_shutdown_error(err: &anyhow::Error) -> bool {
    let message = err.to_string();
    message.contains("Connection reset without closing handshake")
        || message.contains("Connection reset by peer")
        || message.contains("Broken pipe")
}

fn is_expected_tungstenite_shutdown_error(err: &WsError) -> bool {
    match err {
        WsError::ConnectionClosed | WsError::AlreadyClosed => true,
        WsError::Io(io) => matches!(
            io.kind(),
            std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::UnexpectedEof
        ),
        _ => err
            .to_string()
            .contains("Connection reset without closing handshake"),
    }
}

fn finish_attach_error(
    websocket: &mut WebSocket<DevSocket>,
    id: String,
    message: String,
) -> Result<()> {
    send_wire_message(
        websocket,
        &DevSessionMessage::error(id, "attach_failed", message),
    )?;
    let _ = websocket.close(None);
    Ok(())
}

fn handle_lxapp_attach(
    mut websocket: WebSocket<DevSocket>,
    state: &Arc<DevServerState>,
    id: String,
    params: Option<serde_json::Value>,
) -> Result<()> {
    let spec = match validate_attach(state, params.as_ref()) {
        Ok(spec) => spec,
        Err(err) => return finish_attach_error(&mut websocket, id, format!("{err:#}")),
    };
    let app_id = spec.app_id.clone();
    if let Err(err) = state.insert_attached(spec.clone()) {
        return finish_attach_error(&mut websocket, id, format!("{err:#}"));
    }
    let _detach = DetachOnDrop {
        state,
        app_id: app_id.clone(),
    };
    // The session prepared only its own content at start. Prepare before
    // watching: generated inputs it writes are not a save.
    if let Err(err) = crate::build_prepare::prepare(&spec.source) {
        return finish_attach_error(&mut websocket, id, format!("{err:#}"));
    }
    if let Err(err) = state.watch_add(super::lxapp_watch::WatchRoot {
        app_id: app_id.clone(),
        path: spec.source.clone(),
    }) {
        return finish_attach_error(&mut websocket, id, format!("{err:#}"));
    }
    if let Err(err) = state.build_attached(&app_id) {
        return finish_attach_error(&mut websocket, id, format!("{err:#}"));
    }
    if let Err(err) = state.load_attached_mocks(&app_id, &spec.source) {
        return finish_attach_error(&mut websocket, id, format!("{err:#}"));
    }
    // A View of another contract would refuse every page; a WebView lxapp needs none.
    if let Some(need) = super::lxapp_manifest::view_requirement(&state.build_dir(&app_id))
        && let Some(have) = state.runtime_build().and_then(|build| build.view)
        && !have.renders(&need)
    {
        return finish_attach_error(&mut websocket, id, view_mismatch(&app_id, &have, &need));
    }
    // `open: false` builds and watches it only; nothing comes to the front.
    let open = params
        .as_ref()
        .and_then(|value| value.get("open"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let mut result = serde_json::json!({ "appId": app_id, "opened": false });
    if open {
        for replaced in state.replaced_by(&app_id) {
            state.close_presented(&replaced);
        }
        let connected = state.runtime_sender().is_some();
        match state.present(&app_id) {
            Ok(()) => result["opened"] = serde_json::Value::Bool(connected),
            Err(err) if err.is::<AppInBackground>() => {
                result["reason"] = serde_json::Value::from(APP_IN_BACKGROUND);
            }
            Err(err) => return finish_attach_error(&mut websocket, id, format!("{err:#}")),
        }
    }
    send_wire_message(
        &mut websocket,
        &DevSessionMessage::success(id, Some(result)),
    )?;
    hold_attach(&mut websocket);
    Ok(())
}

/// The served lxapps `have` cannot render whose requirement changed since last reported; one
/// it renders again is forgotten, so a later refusal is reported anew.
fn newly_refused(
    have: &ViewWire,
    needs: Vec<(String, ViewWire)>,
    reported: &mut std::collections::HashMap<String, ViewWire>,
) -> Vec<(String, ViewWire)> {
    let mut fresh = Vec::new();
    for (app_id, need) in needs {
        if have.renders(&need) {
            reported.remove(&app_id);
        } else if reported.get(&app_id) != Some(&need) {
            reported.insert(app_id.clone(), need.clone());
            fresh.push((app_id, need));
        }
    }
    fresh
}

/// Why an `--installed` app cannot serve this tree's GPU lxapps: it has no GPU View, or its View
/// has another contract. An installed app is never rebuilt, so the session ends.
fn installed_refusal(have: Option<ViewWire>, needs: &[(String, ViewWire)]) -> Option<String> {
    const REBUILD: &str = "Run `lingxia dev` without `--no-build` (or `--no-launch`) to rebuild \
                           and reinstall it.";
    let Some(have) = have else {
        let gpu = needs.first()?;
        return Some(format!(
            "The installed app was built without the GPU View, so it cannot render {}'s GPU \
             pages. {REBUILD}",
            gpu.0
        ));
    };
    let (app_id, need) = needs.iter().find(|(_, need)| !have.renders(need))?;
    Some(format!(
        "The installed app's View has contract {have}, but {app_id} was compiled for {need}. {REBUILD}"
    ))
}

/// Why the app's View cannot render `app_id`'s compiled pages, and what to do.
fn view_mismatch(app_id: &str, have: &ViewWire, need: &ViewWire) -> String {
    format!(
        "The app's View has contract {have}, but {app_id} was compiled for {need}, so its GPU \
         pages would be refused. Rebuild and reinstall the app with `lingxia dev`."
    )
}

fn validate_attach(
    state: &DevServerState,
    params: Option<&serde_json::Value>,
) -> Result<AttachedLxapp> {
    let path = params
        .and_then(|value| value.get("path"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("session.lxapp.attach requires path"))?;
    let source = PathBuf::from(path);
    if !source.join("lxapp.json").is_file() {
        return Err(anyhow!("{} has no lxapp.json", source.display()));
    }
    // Same `\\?\` prefix Node cannot load; see `resolve_source`.
    let source = dunce::canonicalize(&source)
        .with_context(|| format!("Failed to resolve {}", source.display()))?;
    let app_id = super::lxapp_watch::read_app_id(&source)?;
    if let Some(message) =
        super::lxapp_manifest::declared_bundle_conflict(&state.project_root, &source, &app_id)?
    {
        return Err(anyhow!(message));
    }
    // Its own content (a `listen --port` lxapp) is already built, served, and
    // watched; attaching it again would share, then delete, that state.
    if super::lxapp_watch::discover_watch_roots(&state.project_root)?
        .iter()
        .any(|root| root.app_id == app_id || root.path == source)
    {
        return Err(anyhow!(
            "this session already develops {app_id}; save in its directory to reload it"
        ));
    }
    if state.watch_sender().is_none() {
        return Err(anyhow!("this session is not watching lxapps"));
    }
    let release = params
        .and_then(|value| value.get("release"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or_else(|| state.watch_release.load(Ordering::Acquire));
    Ok(AttachedLxapp {
        app_id,
        source,
        release,
    })
}

impl DevServerState {
    fn watch_refresh(&self) {
        if let Some(sender) = self.watch_sender() {
            let _ = sender.send(super::lxapp_watch::WatchCmd::Refresh);
        }
    }

    fn watch_add(&self, root: super::lxapp_watch::WatchRoot) -> Result<()> {
        let sender = self
            .watch_sender()
            .ok_or_else(|| anyhow!("this session is not watching lxapps"))?;
        let (ack_tx, ack_rx) = mpsc::channel();
        sender
            .send(super::lxapp_watch::WatchCmd::Add { root, ack: ack_tx })
            .map_err(|_| anyhow!("the lxapp watcher stopped"))?;
        match ack_rx.recv() {
            Ok(Ok(())) => Ok(()),
            Ok(Err(err)) => Err(anyhow!(err)),
            Err(_) => Err(anyhow!("the lxapp watcher stopped")),
        }
    }
}

fn hold_attach(websocket: &mut WebSocket<DevSocket>) {
    let _ = websocket
        .get_mut()
        .set_read_timeout(Some(Duration::from_secs(1)));
    loop {
        match websocket.read() {
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(WsError::Io(err))
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) => {}
            Err(_) => return,
        }
    }
}

fn handle_client_connection(
    mut websocket: WebSocket<DevSocket>,
    state: &Arc<DevServerState>,
) -> Result<()> {
    let message = read_wire_message(&mut websocket)?;
    let DevSessionMessage::Request(ControlRequest { id, method, params }) = message else {
        return Err(anyhow!("Client websocket must send exactly one command"));
    };

    // Attach keeps this socket open. Disconnect is what unregisters the extra
    // watch, the same way a session's broker connection is its liveness.
    if method.as_str() == lingxia_control_protocol::methods::session::LXAPP_ATTACH {
        // An attach builds the directory it names. Only this machine may ask:
        // a LAN peer holding an iOS session's token must not run builds here.
        let local = websocket
            .get_ref()
            .peer_addr()
            .is_ok_and(|addr| addr.ip().to_canonical().is_loopback());
        let token = params
            .as_ref()
            .and_then(|value| value.get("attachToken"))
            .and_then(serde_json::Value::as_str);
        if !local || !state.attach_authorized(token) {
            return finish_attach_error(
                &mut websocket,
                id,
                "an lxapp can only be attached by `lingxia dev --session` as this user on this \
                 machine"
                    .to_string(),
            );
        }
        return handle_lxapp_attach(websocket, state, id, params);
    }

    // `lxapp.build` is an orchestrator-level rebuild operation: the dev server
    // owns the project + build pipeline, so it builds in-process rather than
    // forwarding to the runtime (which has no build toolchain). Works even with
    // no app attached.
    if method.as_str() == lingxia_control_protocol::methods::lxapp::BUILD {
        let attached = params
            .as_ref()
            .and_then(|value| value.get("appid"))
            .and_then(serde_json::Value::as_str)
            .filter(|appid| state.attached_spec(appid).is_some());
        let built = match attached {
            Some(appid) => state.build_attached(appid),
            None => {
                let _build = state.lock_build();
                run_lxapp_build(&state.project_root, &state.output, params.as_ref())
            }
        };
        let payload = match built {
            Ok(()) => DevSessionMessage::success(id, None),
            Err(err) => DevSessionMessage::error(id, "build_failed", format!("{err:#}")),
        };
        send_wire_message(&mut websocket, &payload)?;
        let _ = websocket.close(None);
        return Ok(());
    }

    if method.as_str() == lingxia_control_protocol::methods::ECHO {
        let runtime_connected = state.runtime_sender().is_some();
        let (connected_at, presented) = state.runtime_presence();
        let mut result = serde_json::json!({
            "runtimeConnected": runtime_connected,
            "presented": runtime_connected && presented,
            "connectedMs": connected_at
                .filter(|_| runtime_connected)
                .map_or(0, |at| at.elapsed().as_millis() as u64),
        });
        if runtime_connected && let Some(build) = state.runtime_build() {
            result["runtimeBuild"] = serde_json::to_value(build).unwrap_or_default();
        }
        send_wire_message(
            &mut websocket,
            &DevSessionMessage::success(id, Some(result)),
        )?;
        let _ = websocket.close(None);
        return Ok(());
    }

    if matches!(
        method.as_str(),
        lingxia_control_protocol::methods::session::watch::PAUSE
            | lingxia_control_protocol::methods::session::watch::RESUME
    ) {
        let reply = handle_watch_request(state, &id, &method, params);
        send_wire_message(&mut websocket, &reply)?;
        let _ = websocket.close(None);
        return Ok(());
    }

    if mock_control::changes_one_side(&method) {
        let message =
            format!("{method} changes only one side of the session; a client sends session.mock.*");
        send_wire_message(
            &mut websocket,
            &DevSessionMessage::error(id, "one_sided_change", message),
        )?;
        let _ = websocket.close(None);
        return Ok(());
    }

    if method.starts_with(lingxia_control_protocol::methods::session::companion::PREFIX) {
        let reply = state.companion_reply(id, &method, params);
        send_wire_message(&mut websocket, &reply)?;
        let _ = websocket.close(None);
        return Ok(());
    }

    if method.starts_with(lingxia_control_protocol::methods::session::mock::PREFIX) {
        let reply = state.mock_reply(None, id, &method, params);
        send_wire_message(&mut websocket, &reply)?;
        let _ = websocket.close(None);
        return Ok(());
    }

    if method.starts_with(lingxia_control_protocol::methods::session::operator::PREFIX) {
        let reply = state.operator_reply(operator_relay::Caller::Client, id, &method, params);
        send_wire_message(&mut websocket, &reply)?;
        let _ = websocket.close(None);
        return Ok(());
    }

    // A booking would be taken by the run's own dialogs.
    if method == lingxia_control_protocol::methods::session::system::ANSWER
        && let Some(reply) = state.system_answer_refusal(&id)
    {
        send_wire_message(&mut websocket, &reply)?;
        let _ = websocket.close(None);
        return Ok(());
    }

    if method.as_str() == lingxia_control_protocol::methods::session::SHUTDOWN {
        if let Some(by) = params
            .as_ref()
            .and_then(|params| params.get("takenOverBy"))
            .and_then(serde_json::Value::as_str)
        {
            let executable = params
                .as_ref()
                .and_then(|params| params.get("takenOverByExecutable"))
                .and_then(serde_json::Value::as_str);
            eprintln!();
            eprintln!("{}", takeover_notice(by, executable));
        }
        send_wire_message(&mut websocket, &DevSessionMessage::success(id, None))?;
        state.request_shutdown();
        let _ = websocket.close(None);
        return Ok(());
    }

    let Some((runtime_id, runtime_sender)) = state.runtime_entry() else {
        if method.as_str() == lingxia_control_protocol::methods::session::test::POLL
            && let Some(run_id) = params
                .as_ref()
                .and_then(|params| params.get("run_id"))
                .and_then(serde_json::Value::as_str)
            && let Some(reply) = state.reconnecting_poll_error(id.clone(), run_id)
        {
            send_wire_message(&mut websocket, &reply)?;
            let _ = websocket.close(None);
            return Ok(());
        }
        send_wire_message(
            &mut websocket,
            &DevSessionMessage::error(id, RUNTIME_UNAVAILABLE, state.not_connected()),
        )?;
        let _ = websocket.close(None);
        return Ok(());
    };

    // A frozen app would hold the cancel past its grace and lose it; keep
    // it for when the app comes back and answer now.
    if method == lingxia_control_protocol::methods::session::test::CANCEL
        && state.app_background_since().is_some()
    {
        state.hold_cancel(ControlRequest {
            id: format!("held-{id}"),
            method,
            params,
        });
        send_wire_message(
            &mut websocket,
            &DevSessionMessage::error(
                id,
                "app_in_background",
                "the app is in the background; the cancel is sent when it comes back",
            ),
        )?;
        let _ = websocket.close(None);
        return Ok(());
    }

    let starts_test = method == lingxia_control_protocol::methods::session::test::START;
    let asked = Instant::now();
    let mock_change = if starts_test {
        let held = state.hold_mock_changes();
        if held.is_none() {
            send_wire_message(
                &mut websocket,
                &DevSessionMessage::error(
                    id,
                    lingxia_control_protocol::methods::session::mock::BUSY,
                    "a mock change is still in progress; start the test when it is through",
                ),
            )?;
            let _ = websocket.close(None);
            return Ok(());
        }
        held
    } else {
        None
    };
    if starts_test {
        let runtime = (runtime_id, runtime_sender.clone());
        // A run that ends between this and the start would leave the new one its answers.
        let held = match state.settle_test_runs(&runtime) {
            LiveRun::None => None,
            LiveRun::Active(run) => Some(ControlError {
                code: lingxia_control_protocol::dev_session::session_test::RUN_IN_PROGRESS.into(),
                message: format!("test run {} is active", run["run_id"]),
                data: Some(run),
            }),
            LiveRun::Unknown(reason) => Some(ControlError {
                code: "test_run_unknown".into(),
                message: format!(
                    "the app did not say whether the last test run is over: {reason}; start the test again"
                ),
                data: None,
            }),
        };
        if let Some(error) = held {
            send_wire_message(
                &mut websocket,
                &DevSessionMessage::Response(ControlResponse {
                    id,
                    result: None,
                    error: Some(error),
                }),
            )?;
            let _ = websocket.close(None);
            return Ok(());
        }
        if state.mocks_gated() {
            // It may have been the app's one slow answer, or a restart a run held up.
            state.push_failed_mocks(&runtime, GATED_START_WAIT.saturating_sub(asked.elapsed()));
        }
        // What was detached during the last run is not this one's.
        let detached: Vec<String> = state.lock_detached().iter().cloned().collect();
        for app_id in detached {
            state.drop_detached_mocks(&app_id);
        }
        if state.mocks_gated() {
            send_wire_message(
                &mut websocket,
                &DevSessionMessage::error(
                    id,
                    "mocks_not_loaded",
                    "the app does not run under the session's mocks yet; `lingxia dev` prints why. Saving a fix loads them; an app that still restarts takes the test a moment later",
                ),
            )?;
            let _ = websocket.close(None);
            return Ok(());
        }
    }
    let mut relay_guards = Some(state.lock_for_relay(&method));
    if starts_test && let Some(reason) = state.companion_cleanup_error() {
        send_wire_message(
            &mut websocket,
            &DevSessionMessage::error(id, "companion_cleanup_unconfirmed", reason),
        )?;
        let _ = websocket.close(None);
        return Ok(());
    }
    let command_timeout = command_timeout(params.as_ref());
    if starts_test
        && let Some((code, reason)) = late_start(
            asked.elapsed(),
            state.current_runtime_id() == Some(runtime_id),
        )
    {
        send_wire_message(&mut websocket, &DevSessionMessage::error(id, code, reason))?;
        let _ = websocket.close(None);
        return Ok(());
    }
    let relayed_method = method.clone();
    let (result_tx, result_rx) = mpsc::channel::<DevSessionMessage>();
    let bridged_command = DevSessionMessage::Request(ControlRequest {
        id: id.clone(),
        method,
        params,
    });

    if starts_test {
        if !state.send_to_current(runtime_id, &id, result_tx, bridged_command) {
            send_wire_message(
                &mut websocket,
                &DevSessionMessage::error(id, RUNTIME_UNAVAILABLE, state.not_connected()),
            )?;
            let _ = websocket.close(None);
            return Ok(());
        }
    } else {
        state.register_pending_result(id.clone(), result_tx);
        runtime_sender.send(bridged_command).map_err(|_| {
            let _ = state.take_pending_result(&id);
            anyhow!("Failed to forward command to devtool")
        })?;
    }

    let wait = wait_for_result(&result_rx, command_timeout, APP_BACKGROUND_GRACE, || {
        state.app_background_since()
    });
    // The app still has the start in its queue.
    let start_is_out = starts_test && matches!(wait, RelayWait::TimedOut | RelayWait::Background);
    if !start_is_out {
        let _ = state.take_pending_result(&id);
    }
    let sent = match wait {
        RelayWait::Answered(result) => {
            let ended_owner = state.observe_test_response(&relayed_method, &result);
            let sent = send_wire_message(&mut websocket, &result);
            // Fallback for the host's own cleanup; not under the command
            // lock, and never in the way of the run's result.
            relay_guards.take();
            if let Some(owner) = ended_owner {
                state.clear_companion_owner(owner.clone());
                state.drop_companion_mock_owner(owner);
            }
            sent
        }
        RelayWait::TimedOut => send_wire_message(
            &mut websocket,
            &DevSessionMessage::error(id, "request_timeout", "request timed out"),
        ),
        RelayWait::Background => send_wire_message(
            &mut websocket,
            &DevSessionMessage::error(
                id,
                "app_in_background",
                format!(
                    "the app is in the background (screen locked or another app in front) \
                     and did not answer within {}s; unlock the device or bring the app to \
                     the foreground, then retry",
                    APP_BACKGROUND_GRACE.as_secs()
                ),
            ),
        ),
        RelayWait::Disconnected => send_wire_message(
            &mut websocket,
            &DevSessionMessage::error(id, RUNTIME_DISCONNECTED, "request channel disconnected"),
        ),
    };
    let _ = websocket.close(None);
    if start_is_out {
        // The app may be away for long.
        drop(websocket);
        relay_guards.take();
        state.settle_late_start(&result_rx, &(runtime_id, runtime_sender), mock_change);
    }
    sent
}

fn held_run_id(request: &ControlRequest) -> Option<String> {
    request
        .params
        .as_ref()?
        .get("run_id")?
        .as_str()
        .map(str::to_string)
}

enum RelayWait {
    Answered(Box<DevSessionMessage>),
    TimedOut,
    Background,
    Disconnected,
}

/// Waits for a relayed call's answer. While the app is in the background the
/// call gets `grace` from its start or from the moment the app left,
/// whichever is later; coming back to the foreground lifts it.
fn wait_for_result(
    result_rx: &mpsc::Receiver<DevSessionMessage>,
    timeout: Duration,
    grace: Duration,
    background_since: impl Fn() -> Option<Instant>,
) -> RelayWait {
    const SLICE: Duration = Duration::from_millis(100);
    let started = Instant::now();
    let deadline = started + timeout;
    loop {
        let now = Instant::now();
        let background_at = background_since().map(|since| since.max(started) + grace);
        if background_at.is_some_and(|at| now >= at) {
            return RelayWait::Background;
        }
        if now >= deadline {
            return RelayWait::TimedOut;
        }
        let wake = background_at.map_or(deadline, |at| at.min(deadline));
        match result_rx.recv_timeout((wake - now).min(SLICE)) {
            Ok(result) => return RelayWait::Answered(Box::new(result)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return RelayWait::Disconnected,
        }
    }
}

/// Why a test start that waited its turn must not go out any more: nobody
/// would follow the run.
fn late_start(waited: Duration, connected: bool) -> Option<(&'static str, &'static str)> {
    use lingxia_control_protocol::methods::session::mock::TEST_START_WAIT_MS;
    // The client waits this long on top of the command's own time, which the run still needs.
    let patience = Duration::from_millis(TEST_START_WAIT_MS) - Duration::from_secs(5);
    if !connected {
        Some((
            RUNTIME_UNAVAILABLE,
            "the app reconnected while the test waited to start; start it again",
        ))
    } else if waited > patience {
        Some((
            "session_busy",
            "the session was busy for too long; start the test again when it is free",
        ))
    } else {
        None
    }
}

fn command_timeout(args: Option<&serde_json::Value>) -> Duration {
    let Some(timeout_ms) = args
        .and_then(|value| value.get("timeout_ms"))
        .and_then(serde_json::Value::as_u64)
    else {
        return DEFAULT_COMMAND_TIMEOUT;
    };
    Duration::from_millis(timeout_ms).saturating_add(COMMAND_TIMEOUT_BUFFER)
}

/// Rebuild the lxapp front-end bundle in-process. The dev orchestrator owns the
/// project + build pipeline; this mirrors `lingxia build` run in a standalone
/// lxapp dir. Output streams to the `lingxia dev` terminal; the client receives
/// only ok/error.
fn build_lxapp_dir(dir: &Path, release: bool, output: Option<&Path>) -> Result<()> {
    let options = crate::lxapp::BuildOptions::cli(release, false, None)?;
    crate::lxapp::build_in_dir_for_dev(dir, options, output)
}

fn run_lxapp_build(
    project_root: &Path,
    output: &super::session_output::SessionOutput,
    args: Option<&serde_json::Value>,
) -> Result<()> {
    let release = args
        .and_then(|value| value.get("release"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let appid = args
        .and_then(|value| value.get("appid"))
        .and_then(serde_json::Value::as_str);
    let dir = resolve_lxapp_dir(project_root, appid)?;
    // A plugin has no app id and is not served.
    let Ok(app_id) = super::lxapp_watch::read_app_id(&dir) else {
        return build_lxapp_dir(&dir, release, None);
    };
    let built = output.build_dir(&app_id);
    build_lxapp_dir(&dir, release, Some(&built))?;
    // Without publishing here, the runtime sees the previous dist hash and a successful
    // in-place reload silently restarts stale assets.
    super::lxapp_manifest::publish_dist(&output.store(), &built)?;
    Ok(())
}

/// The directory holding the lxapp to build: the project root itself for a
/// standalone project, otherwise the requested resource or the host's home
/// lxapp when no runtime is currently open.
fn resolve_lxapp_dir(project_root: &Path, requested_appid: Option<&str>) -> Result<PathBuf> {
    if project_root.join("lxapp.json").exists() || project_root.join("lxplugin.json").exists() {
        return Ok(project_root.to_path_buf());
    }
    let config = crate::config::LingXiaConfig::load(project_root)?;
    let appid = match requested_appid {
        Some(appid) => appid,
        None => config
            .app
            .as_ref()
            .ok_or_else(|| anyhow!("Missing app settings in lingxia.yaml"))?
            .home_app_id
            .as_deref()
            .ok_or_else(|| {
                anyhow!(
                    "this host has no local control lxapp; rebuilding requires app.controlAppId"
                )
            })?,
    };
    let path = config
        .resources
        .as_ref()
        .and_then(|resources| {
            resources
                .bundles
                .iter()
                .find(|bundle| bundle.app_id == appid)
        })
        .and_then(|bundle| bundle.path.as_deref())
        .ok_or_else(|| anyhow!("lxapp '{appid}' has no local path in lingxia.yaml resources"))?;
    Ok(crate::host_assets::configured_dir(project_root, path))
}

fn drain_outgoing_messages(
    websocket: &mut WebSocket<DevSocket>,
    rx: &Receiver<DevSessionMessage>,
) -> Result<()> {
    while let Ok(message) = rx.try_recv() {
        send_wire_message(websocket, &message)?;
    }
    Ok(())
}

fn read_wire_message(websocket: &mut WebSocket<DevSocket>) -> Result<DevSessionMessage> {
    loop {
        let message = websocket.read()?;
        match parse_text_message(message)? {
            ParsedWireMessage::Wire(parsed) => return Ok(*parsed),
            ParsedWireMessage::Ignored => {}
            ParsedWireMessage::Closed => {
                return Err(anyhow!(
                    "websocket closed before receiving required message"
                ));
            }
        }
    }
}

enum ParsedWireMessage {
    Wire(Box<DevSessionMessage>),
    Ignored,
    Closed,
}

fn parse_text_message(message: Message) -> Result<ParsedWireMessage> {
    match message {
        Message::Text(text) => {
            let parsed = serde_json::from_str::<DevSessionMessage>(&text)
                .context("Failed to parse websocket JSON message")?;
            Ok(ParsedWireMessage::Wire(Box::new(parsed)))
        }
        Message::Binary(_) => Err(anyhow!("Binary websocket messages are not supported")),
        Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => Ok(ParsedWireMessage::Ignored),
        Message::Close(_) => Ok(ParsedWireMessage::Closed),
    }
}

pub fn send_wire_message<S>(websocket: &mut WebSocket<S>, message: &DevSessionMessage) -> Result<()>
where
    S: std::io::Read + std::io::Write,
{
    let text = serde_json::to_string(message).context("Failed to encode websocket JSON message")?;
    websocket
        .send(Message::Text(text.into()))
        .context("Failed to send websocket message")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        AttachedLxapp, BootstrapRejection, DevServerState, LiveRun, MocksReload,
        PairingServerState, RUNTIME_UNAVAILABLE, RelayWait, RuntimeLink, TEST_RUN_LEASE,
        WatchLease, accept_websocket, dev_port, handle_watch_request, late_start,
        persist_runtime_events, read_wire_message, resolve_lxapp_dir, route_runtime_message,
        send_wire_message, session_token, wait_for_result,
    };
    use crate::commands::dev::lxapp_watch::{
        WatchRoot, hold_failed, is_lxapp_theme, push_themes, release_held,
    };
    use lingxia_control_protocol::dev_session::{
        DEV_SESSION_PROTOCOL_VERSION, DevSessionMessage, DevSessionRole, WatchPauseArgs,
        capabilities,
    };
    use std::collections::{BTreeMap, BTreeSet};
    use std::net::{SocketAddr, TcpListener};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    const GRACE: Duration = Duration::from_millis(200);

    fn new_lxapp(root: &std::path::Path) {
        for (path, text) in [
            (
                "lxapp.json",
                r#"{ "appId": "demo.app", "appName": "Demo", "version": "1.0.0", "pages": [] }"#,
            ),
            (
                "package.json",
                r#"{ "private": true, "dependencies": { "demo-mocks": "file:./vendor" } }"#,
            ),
            (
                "vendor/package.json",
                r#"{ "name": "demo-mocks", "version": "1.0.0", "main": "index.js" }"#,
            ),
            ("vendor/index.js", "export const reply = { json: {} };\n"),
            (
                "mocks/index.ts",
                "import { reply } from 'demo-mocks';\nexport default { 'GET **/a': reply };\n",
            ),
        ] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    #[test]
    fn a_new_lxapps_dependencies_are_installed_before_its_mocks_are_bundled() {
        let root = tempfile::tempdir().unwrap();
        new_lxapp(root.path());
        let server = super::start_server_fixed_with_roots(
            root.path(),
            root.path(),
            "127.0.0.1",
            "runner",
            crate::config::AppEnv::Dev,
            Arc::new(AtomicBool::new(false)),
            None,
        )
        .unwrap();
        assert!(root.path().join("node_modules/demo-mocks").exists());
        assert_eq!(server.state.lock_mocks().len(), 1);
        server.stop().unwrap();
    }

    #[test]
    fn a_taken_dev_port_falls_back_to_a_free_one() {
        let taken = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let other = super::bind_or_any("127.0.0.1", port).unwrap();
        assert_ne!(other.local_addr().unwrap().port(), port);
    }

    #[test]
    fn a_background_app_fails_a_call_after_the_grace_not_at_once() {
        let (_tx, rx) = mpsc::channel::<DevSessionMessage>();
        let long_ago = Instant::now() - Duration::from_secs(60);
        let started = Instant::now();
        let outcome = wait_for_result(&rx, Duration::from_secs(5), GRACE, || Some(long_ago));
        assert!(matches!(outcome, RelayWait::Background));
        assert!(
            started.elapsed() >= GRACE,
            "the grace counts from the call's start"
        );
    }

    #[test]
    fn a_call_waiting_when_the_app_leaves_gets_the_grace_from_then() {
        let (_tx, rx) = mpsc::channel::<DevSessionMessage>();
        let started = Instant::now();
        let left = started + GRACE;
        let outcome = wait_for_result(&rx, Duration::from_secs(5), GRACE, || {
            (Instant::now() >= left).then_some(left)
        });
        assert!(matches!(outcome, RelayWait::Background));
        assert!(started.elapsed() >= GRACE * 2);
    }

    fn cancel(run_id: &str) -> lingxia_control_protocol::ControlRequest {
        lingxia_control_protocol::ControlRequest {
            id: "held-1".into(),
            method: lingxia_control_protocol::methods::session::test::CANCEL.into(),
            params: Some(serde_json::json!({ "run_id": run_id })),
        }
    }

    /// The link of the runtime `state` holds now, as its connection would carry it.
    fn current_link(state: &Arc<DevServerState>) -> RuntimeLink {
        let (id, sender) = state
            .runtime_entry()
            .unwrap_or_else(|| (0, mpsc::channel().0));
        RuntimeLink {
            id,
            sender,
            over_usb: true,
        }
    }

    fn app_state(state: &Arc<DevServerState>, foreground: bool) {
        let (events, _rx) = mpsc::sync_channel(4);
        let event =
            lingxia_control_protocol::dev_session::DevSessionEvent::app_state(0, foreground);
        route_runtime_message(
            DevSessionMessage::EventBatch {
                events: vec![event],
            },
            &current_link(state),
            state,
            &events,
            &mut false,
        )
        .unwrap();
    }

    fn runtime_request(
        state: &Arc<DevServerState>,
        id: &str,
        method: &str,
        params: Option<serde_json::Value>,
    ) {
        let (events, _rx) = mpsc::sync_channel(4);
        route_runtime_message(
            DevSessionMessage::Request(lingxia_control_protocol::ControlRequest {
                id: id.into(),
                method: method.into(),
                params,
            }),
            &current_link(state),
            state,
            &events,
            &mut false,
        )
        .unwrap();
    }

    fn error_of(message: DevSessionMessage) -> (String, String) {
        let DevSessionMessage::Response(response) = message else {
            panic!("{message:?}");
        };
        let error = response.error.expect("an error");
        (error.code, error.message)
    }

    /// The session answers `session.operator.*` itself, to the peer the allowlist names only.
    #[test]
    fn operator_methods_are_answered_here_and_only_for_their_peer() {
        use super::operator_relay::Caller;
        use lingxia_control_protocol::methods::session::operator as op;
        let state = Arc::new(authenticated_state());
        let (tx, rx) = mpsc::channel();
        let _ = state.claim_runtime_sender(tx);

        // The app may not drive the on-screen hand, and it gets the answer, not a relay.
        runtime_request(
            &state,
            "r1",
            op::CLICK,
            Some(serde_json::json!({ "ref": "e1" })),
        );
        let (code, message) = error_of(rx.recv_timeout(Duration::from_secs(2)).unwrap());
        assert_eq!(code, "permission");
        assert!(message.starts_with("(permission): "), "{message}");

        // Without `systemDialogs.shown` in its hello the app's ensure is unsupported.
        runtime_request(
            &state,
            "r2",
            op::ENSURE,
            Some(serde_json::json!({ "runId": "run-1" })),
        );
        assert_eq!(
            error_of(rx.recv_timeout(Duration::from_secs(2)).unwrap()).0,
            "unsupported"
        );
        assert!(rx.try_recv().is_err());

        // With the capability, a run the session did not admit is unknown.
        state.set_runtime_capabilities(vec![
            lingxia_control_protocol::dev_session::capabilities::SYSTEM_DIALOGS_SHOWN.to_string(),
        ]);
        runtime_request(
            &state,
            "r3",
            op::ENSURE,
            Some(serde_json::json!({ "runId": "run-x" })),
        );
        assert_eq!(
            error_of(rx.recv_timeout(Duration::from_secs(2)).unwrap()).0,
            op::code::RUN_UNKNOWN
        );

        // A replaced connection's ensure is stale, even for the active run, and is answered on it alone.
        *state.lock_active_test_run() = Some(("run-1".to_string(), Instant::now()));
        let stale = current_link(&state);
        let (new_tx, new_rx) = mpsc::channel();
        let (replacement, _) = state.claim_runtime_sender(new_tx);
        let (events, _events_rx) = mpsc::sync_channel(4);
        route_runtime_message(
            DevSessionMessage::Request(lingxia_control_protocol::ControlRequest {
                id: "r4".into(),
                method: op::ENSURE.into(),
                params: Some(serde_json::json!({ "runId": "run-1" })),
            }),
            &stale,
            &state,
            &events,
            &mut false,
        )
        .unwrap();
        assert_eq!(
            error_of(rx.recv_timeout(Duration::from_secs(2)).unwrap()).0,
            op::code::TOKEN_STALE
        );
        assert!(new_rx.recv_timeout(Duration::from_millis(200)).is_err());
        // A connection from off the USB phone gets no hold either.
        let (code, _) = error_of(state.operator_reply(
            Caller::Runtime {
                id: replacement,
                over_usb: false,
            },
            "r5".into(),
            op::ENSURE,
            Some(serde_json::json!({ "runId": "run-1" })),
        ));
        assert_eq!(code, op::code::UNAVAILABLE);
        let runtime = replacement;

        // A claim names an admitted run, and its run must already hold the operator.
        let claim = |run: &str, id: u64| {
            error_of(state.operator_reply(
                Caller::Runtime { id, over_usb: true },
                "r6".into(),
                op::CLAIM,
                Some(serde_json::json!({ "runId": run, "attempt": 1, "runtimeEpoch": 1 })),
            ))
            .0
        };
        assert_eq!(claim("run-x", runtime), op::code::RUN_UNKNOWN);
        assert_eq!(claim("run-1", runtime), op::code::UNAVAILABLE);
        assert_eq!(claim("run-1", stale.id), op::code::TOKEN_STALE);
        let (code, _) = error_of(state.operator_reply(
            Caller::Runtime {
                id: runtime,
                over_usb: true,
            },
            "r7".into(),
            op::SETTLE,
            Some(serde_json::json!({ "token": "tok-x", "extra": 1 })),
        ));
        assert_eq!(code, "usage", "unknown fields are refused");

        // A client may not call a runtime-only method; doctor answers both without starting anything.
        let (code, _) =
            error_of(state.operator_reply(Caller::Client, "c1".into(), op::ENSURE, None));
        assert_eq!(code, "permission");
        let (code, _) = error_of(state.operator_reply(
            Caller::Client,
            "c2".into(),
            "session.operator.unknown",
            None,
        ));
        assert_eq!(code, "permission");
        let DevSessionMessage::Response(doctor) = state.operator_reply(
            Caller::Runtime {
                id: runtime,
                over_usb: true,
            },
            "c3".into(),
            op::DOCTOR,
            None,
        ) else {
            panic!()
        };
        assert_eq!(doctor.result.unwrap()["state"], "unavailable");
        let (code, message) =
            error_of(state.operator_reply(Caller::Client, "c4".into(), op::SNAPSHOT, None));
        assert_eq!(code, op::code::UNAVAILABLE);
        assert!(message.starts_with("(unavailable): "), "{message}");
    }

    #[test]
    fn an_open_in_the_background_gives_up_within_the_grace_and_happens_when_the_app_comes_back() {
        use lingxia_control_protocol::methods::lxapp;
        let state = Arc::new(authenticated_state());
        let (tx, rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        app_state(&state, false);
        let started = Instant::now();
        let err = state.present("demo").unwrap_err();
        assert!(err.is::<super::AppInBackground>(), "{err:#}");
        assert!(started.elapsed() < super::APP_BACKGROUND_GRACE + Duration::from_secs(2));
        assert!(matches!(
            rx.try_recv(),
            Ok(DevSessionMessage::Request(request)) if request.method == lxapp::RESTART
        ));
        let runtime = {
            let state = state.clone();
            thread::spawn(move || {
                let mut methods = Vec::new();
                while let Ok(DevSessionMessage::Request(request)) =
                    rx.recv_timeout(Duration::from_secs(3))
                {
                    methods.push(request.method.clone());
                    let done = request.method == lxapp::OPEN;
                    state
                        .take_pending_result(&request.id)
                        .unwrap()
                        .send(DevSessionMessage::Response(
                            lingxia_control_protocol::ControlResponse {
                                id: request.id,
                                result: Some(serde_json::json!({})),
                                error: None,
                            },
                        ))
                        .unwrap();
                    if done {
                        break;
                    }
                }
                methods
            })
        };
        app_state(&state, true);
        assert_eq!(runtime.join().unwrap(), [lxapp::RESTART, lxapp::OPEN]);
    }

    #[test]
    fn a_listen_closes_the_lxapp_it_opened_when_replaced_and_when_it_ends() {
        use lingxia_control_protocol::methods::lxapp;
        let state = Arc::new(authenticated_state());
        let (tx, rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        let runtime = {
            let state = state.clone();
            thread::spawn(move || {
                let mut calls = Vec::new();
                while let Ok(DevSessionMessage::Request(request)) =
                    rx.recv_timeout(Duration::from_secs(3))
                {
                    calls.push(format!(
                        "{} {}",
                        request.method,
                        request
                            .params
                            .as_ref()
                            .map_or("", |p| p["appid"].as_str().unwrap_or(""))
                    ));
                    state
                        .take_pending_result(&request.id)
                        .unwrap()
                        .send(DevSessionMessage::Response(
                            lingxia_control_protocol::ControlResponse {
                                id: request.id,
                                result: Some(serde_json::json!({})),
                                error: None,
                            },
                        ))
                        .unwrap();
                }
                calls
            })
        };
        state.present("pond").unwrap();
        for replaced in state.replaced_by("lumen") {
            state.close_presented(&replaced);
        }
        state.present("lumen").unwrap();
        state.detach_attached("lumen");
        // Pond's own listen ending later closes nothing more.
        state.detach_attached("pond");
        assert_eq!(
            runtime.join().unwrap(),
            [
                format!("{} pond", lxapp::RESTART),
                format!("{} pond", lxapp::OPEN),
                format!("{} pond", lxapp::CLOSE),
                format!("{} lumen", lxapp::RESTART),
                format!("{} lumen", lxapp::OPEN),
                format!("{} lumen", lxapp::CLOSE),
            ]
        );
    }

    #[test]
    fn an_installed_app_is_refused_only_when_its_view_cannot_render_a_gpu_lxapp() {
        let wire = |contract: &str| super::ViewWire {
            view_abi: 1,
            contract: contract.into(),
        };
        let needs = vec![("demo".to_string(), wire("a1"))];
        assert_eq!(super::installed_refusal(Some(wire("a1")), &needs), None);
        assert_eq!(
            super::installed_refusal(None, &[]),
            None,
            "WebView-only lxapps need no View"
        );
        let other = super::installed_refusal(Some(wire("b2")), &needs).unwrap();
        assert!(
            other.contains("contract 1/b2, but demo was compiled for 1/a1"),
            "{other}"
        );
        assert!(other.contains("without `--no-build`"), "{other}");
        let unknown = super::installed_refusal(None, &needs).unwrap();
        assert!(unknown.contains("built without the GPU View"), "{unknown}");
    }

    #[test]
    fn an_installed_session_reloads_every_embedded_lxapp_when_the_app_connects() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("lingxia.yaml"),
            "app:\n  projectName: demo-host\n  packageId: app.example.demohost\n  productName: Demo Host\n  \
             productVersion: 1.0.0\n  platforms: [android]\n  controlAppId: demo\nresources:\n  bundles:\n    \
             - type: lxapp\n      appId: demo\n      path: lxapp\n",
        )
        .unwrap();
        let state = Arc::new(DevServerState::new(
            root.path().to_path_buf(),
            super::super::session_output::SessionOutput::at(PathBuf::from("unused-session")),
            Arc::new(AtomicBool::new(false)),
            None,
            false,
        ));
        state.expect_installed_host();
        assert!(
            state.lock_stale().contains("demo"),
            "reloaded from this tree on connect"
        );
        // No GPU pages built yet: an app of any age serves them.
        assert!(!state.report_view_wire(None));
        assert!(!state.stop_flag.load(std::sync::atomic::Ordering::Acquire));
    }

    #[test]
    fn a_rebuild_that_changes_an_lxapps_contract_is_reported_once_per_change() {
        let wire = |contract: &str| super::ViewWire {
            view_abi: 1,
            contract: contract.into(),
        };
        let have = wire("a1");
        let mut reported = std::collections::HashMap::new();
        let needs = |contract| vec![("demo".to_string(), wire(contract))];
        assert!(super::newly_refused(&have, needs("a1"), &mut reported).is_empty());
        let refused = super::newly_refused(&have, needs("b2"), &mut reported);
        assert_eq!(refused, [("demo".to_string(), wire("b2"))]);
        assert!(
            super::newly_refused(&have, needs("b2"), &mut reported).is_empty(),
            "the same requirement is not repeated on every save"
        );
        assert_eq!(
            super::newly_refused(&have, needs("c3"), &mut reported).len(),
            1
        );
        assert!(super::newly_refused(&have, needs("a1"), &mut reported).is_empty());
        assert_eq!(
            super::newly_refused(&have, needs("c3"), &mut reported).len(),
            1,
            "renderable again, then refused again: said again"
        );
    }

    #[test]
    fn a_view_mismatch_names_both_contracts_and_the_rebuild() {
        let have = super::ViewWire {
            view_abi: 6,
            contract: "a1".into(),
        };
        let need = super::ViewWire {
            view_abi: 6,
            contract: "b2".into(),
        };
        let message = super::view_mismatch("demo", &have, &need);
        assert!(
            message.contains("contract 6/a1, but demo was compiled for 6/b2"),
            "{message}"
        );
        assert!(message.ends_with("Rebuild and reinstall the app with `lingxia dev`."));
    }

    #[test]
    fn a_held_cancel_reaches_the_app_when_it_comes_back() {
        use lingxia_control_protocol::methods::session::test;
        let state = Arc::new(authenticated_state());
        let (tx, rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        app_state(&state, false);
        state.hold_cancel(cancel("run-1"));
        state.hold_cancel(cancel("run-1"));
        assert!(rx.try_recv().is_err(), "nothing reaches a frozen app");
        app_state(&state, true);
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(DevSessionMessage::Request(request)) => {
                assert_eq!(request.method, test::CANCEL);
                assert_eq!(request.params.unwrap()["run_id"], "run-1");
            }
            other => panic!("expected the held cancel, got {other:?}"),
        }
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "one cancel per run"
        );
    }

    #[test]
    fn a_disconnect_releases_a_held_run_and_a_reconnect_still_gets_the_cancel() {
        use lingxia_control_protocol::methods::session::test;
        let state = Arc::new(authenticated_state());
        let (tx, _rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(tx);
        state.observe_test_response(test::START, &test_response("run-1", "running"));
        app_state(&state, false);
        state.hold_cancel(cancel("run-1"));
        DevServerState::drop_runtime(&state, id);
        assert!(
            !state.test_run_active(),
            "a killed app does not hold the session"
        );
        assert!(state.interrupted_test_run().is_none());

        let (tx, rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        assert!(!state.test_run_active(), "the released run is not resumed");
        app_state(&state, true);
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(DevSessionMessage::Request(request)) if request.method == test::CANCEL
        ));
    }

    #[test]
    fn coming_back_to_the_foreground_lifts_the_grace() {
        let (tx, rx) = mpsc::channel::<DevSessionMessage>();
        let started = Instant::now();
        let back = started + GRACE / 2;
        thread::spawn(move || {
            thread::sleep(GRACE * 2);
            let _ = tx.send(DevSessionMessage::success("1", None));
        });
        let outcome = wait_for_result(&rx, Duration::from_secs(5), GRACE, || {
            (Instant::now() < back).then_some(started)
        });
        assert!(matches!(outcome, RelayWait::Answered(_)));
    }

    fn authenticated_state() -> DevServerState {
        DevServerState::new(
            PathBuf::from("project"),
            super::super::session_output::SessionOutput::at(PathBuf::from("unused-session")),
            Arc::new(AtomicBool::new(false)),
            Some("secret".to_string()),
            false,
        )
    }

    fn pairing_with_device_filter(filter: &str) -> (tempfile::TempDir, PairingServerState) {
        let dir = tempfile::tempdir().unwrap();
        let identity = super::super::pairing::load_or_create_identity_in(dir.path()).unwrap();
        let devices = super::super::pairing::PairedDevicesStore::open_in(dir.path());
        let (pin_tx, _) = std::sync::mpsc::channel();
        let (done_tx, _) = std::sync::mpsc::channel();
        let state = PairingServerState::new(
            identity,
            devices,
            None,
            None,
            Some(filter.to_string()),
            pin_tx,
            done_tx,
        );
        (dir, state)
    }

    #[test]
    fn a_bootstrap_token_admits_its_device_whatever_the_cli_calls_it() {
        // `--device` names the CoreDevice UUID; the app reports its own install id.
        let (_dir, pairing) = pairing_with_device_filter("24DDAFE5-18AC-5FD2-BEC5-63F4789623E5");
        assert!(pairing.claim_device("2a108a7e00", "iPhone").is_err());

        pairing.set_bootstrap("tok".to_string());
        let (_claim, token) = pairing
            .redeem_bootstrap("2a108a7e00", "iPhone", |t| t == "tok")
            .ok()
            .expect("the token proves the device");
        assert_eq!(token, "tok");
    }

    #[test]
    fn a_turned_away_bootstrap_leaves_its_token_for_the_retry() {
        let (_dir, pairing) = pairing_with_device_filter("any");
        pairing.set_bootstrap("tok".to_string());
        let held = pairing.bind_device("other-device", "Other").unwrap();

        let refused = pairing.redeem_bootstrap("2a108a7e00", "iPhone", |t| t == "tok");
        assert!(matches!(refused, Err(BootstrapRejection::Claim(_))));
        drop(held);

        let (claim, _) = pairing
            .redeem_bootstrap("2a108a7e00", "iPhone", |t| t == "tok")
            .ok()
            .expect("the retry redeems the unspent token");
        drop(claim);
        assert!(matches!(
            pairing.redeem_bootstrap("2a108a7e00", "iPhone", |t| t == "tok"),
            Err(BootstrapRejection::Token)
        ));
    }

    #[test]
    fn a_wrong_proof_does_not_spend_the_token() {
        let (_dir, pairing) = pairing_with_device_filter("any");
        pairing.set_bootstrap("tok".to_string());
        assert!(matches!(
            pairing.redeem_bootstrap("d", "D", |_| false),
            Err(BootstrapRejection::Token)
        ));
        assert!(pairing.redeem_bootstrap("d", "D", |t| t == "tok").is_ok());
    }

    #[test]
    fn an_attach_needs_the_session_attach_token() {
        let state = authenticated_state();
        assert!(!state.attach_authorized(Some("anything")));
        *state.attach_token.lock().unwrap() = Some("attach".to_string());
        assert!(!state.attach_authorized(None));
        assert!(!state.attach_authorized(Some("secret")));
        assert!(state.attach_authorized(Some("attach")));
    }

    #[test]
    fn a_removed_mocks_dir_leaves_the_app_without_mocks() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(
            root.join("lxapp.json"),
            r#"{ "appId": "demo.app", "appName": "Demo", "version": "1.0.0", "pages": [] }"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("mocks")).unwrap();
        std::fs::write(
            root.join("mocks/index.ts"),
            "export default { 'GET **/a': { json: {} } };\n",
        )
        .unwrap();
        let state = authenticated_state();
        // Created after the session started: the reload loads it.
        assert_eq!(state.reload_mocks("demo.app", root), MocksReload::Done);
        assert_eq!(state.lock_mocks().len(), 1);
        // One that does not load says where, until it is mended.
        std::fs::write(
            root.join("mocks/index.ts"),
            "export default {\n  'GET **/a': {,\n}",
        )
        .unwrap();
        assert_eq!(state.reload_mocks("demo.app", root), MocksReload::Refused);
        assert_eq!(state.lock_mocks().len(), 1);
        let errors = state.mock_load_errors();
        assert!(
            errors["demo.app"].starts_with("mocks/index.ts: 2:"),
            "{errors:?}"
        );
        // A save waits for an app that is in the background.
        std::fs::write(
            root.join("mocks/index.ts"),
            "export default { 'GET **/a': { json: {} }, 'GET **/b': { json: {} } };\n",
        )
        .unwrap();
        let (sender, sent) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(sender);
        *state.app_background_since.lock().unwrap() =
            Instant::now().checked_sub(super::APP_BACKGROUND_GRACE);
        assert_eq!(state.reload_mocks("demo.app", root), MocksReload::Later);
        assert!(sent.try_recv().is_err());
        assert_eq!(state.lock_mocks()[0].bundle.keys.len(), 1);
        state.set_app_foreground(true);
        state.clear_runtime_sender(id);
        state
            .mock_cleanups
            .store(0, std::sync::atomic::Ordering::SeqCst);
        // A test began while it was bundled.
        state.lock_watch_leases().insert(
            "test".into(),
            WatchLease {
                expires: Instant::now() + Duration::from_secs(60),
                ttl: Duration::from_secs(60),
                run_id: None,
            },
        );
        assert_eq!(state.reload_mocks("demo.app", root), MocksReload::Later);
        state.lock_watch_leases().clear();
        *state.lock_active_test_run() = Some(("run".into(), Instant::now()));
        assert_eq!(state.reload_mocks("demo.app", root), MocksReload::Later);
        *state.lock_active_test_run() = None;
        std::fs::remove_dir_all(root.join("mocks")).unwrap();
        assert_eq!(state.reload_mocks("demo.app", root), MocksReload::Done);
        assert!(state.mock_load_errors().is_empty());
        assert!(
            state.lock_mocks().is_empty(),
            "no mocks/ is reported as none, not the last loaded"
        );
        // A save that was on its way when its lxapp was detached is not loaded.
        std::fs::create_dir_all(root.join("mocks")).unwrap();
        std::fs::write(root.join("mocks/index.ts"), "export default {};\n").unwrap();
        state.lock_detached().insert("demo.app".into());
        assert_eq!(state.reload_mocks("demo.app", root), MocksReload::Done);
        assert!(state.lock_mocks().is_empty());
    }

    /// An app that gives these answers, one a request, and then none. The
    /// requests it got come out of the receiver.
    fn answering_app(
        state: &Arc<DevServerState>,
        answers: Vec<(
            &'static str,
            std::result::Result<serde_json::Value, &'static str>,
        )>,
    ) -> (
        (u64, Sender<DevSessionMessage>),
        mpsc::Receiver<serde_json::Value>,
    ) {
        let (sender, sent) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(sender.clone());
        let state = Arc::clone(state);
        let (seen, requests) = mpsc::channel();
        thread::spawn(move || {
            for (method, answer) in answers {
                let Ok(DevSessionMessage::Request(request)) = sent.recv() else {
                    return;
                };
                assert_eq!(request.method, method);
                let _ = seen.send(request.params.unwrap_or_default());
                let reply = state.take_pending_result(&request.id).unwrap();
                let answer = match answer {
                    Ok(result) => DevSessionMessage::success(request.id, Some(result)),
                    Err(message) => DevSessionMessage::error(request.id, "failed", message),
                };
                reply.send(answer).unwrap();
            }
        });
        ((id, sender), requests)
    }

    const ACTIVE: &str = "session.test.active";
    const LOAD: &str = "session.network.mock.load";
    const READY: &str = "session.network.mock.ready";

    fn app_mocks(app_id: &str, key: &str) -> super::super::mocks::AppMocks {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("mocks")).unwrap();
        std::fs::write(
            temp.path().join("mocks/index.ts"),
            format!("export default {{ '{key}': {{ json: {{}} }} }};\n"),
        )
        .unwrap();
        super::super::mocks::load_app(app_id, temp.path())
            .unwrap()
            .unwrap()
    }

    #[test]
    fn a_run_the_app_does_not_have_any_more_is_over() {
        let state = Arc::new(authenticated_state());
        let run = serde_json::json!({ "run_id": "a" });
        let (runtime, _requests) = answering_app(
            &state,
            vec![
                (ACTIVE, Ok(serde_json::json!({ "run": run }))),
                (ACTIVE, Err("busy")),
                (ACTIVE, Ok(serde_json::json!({ "run": null }))),
            ],
        );
        assert_eq!(
            state.settle_test_runs(&runtime),
            LiveRun::None,
            "none is followed"
        );
        *state.lock_active_test_run() = Some(("a".into(), Instant::now()));
        assert_eq!(state.settle_test_runs(&runtime), LiveRun::Active(run));
        // No answer is no reason to start another.
        assert_eq!(
            state.settle_test_runs(&runtime),
            LiveRun::Unknown("busy".into())
        );
        assert!(state.test_run_active());
        assert_eq!(state.settle_test_runs(&runtime), LiveRun::None);
        assert!(!state.test_run_active());
    }

    #[test]
    fn a_test_start_nobody_waits_for_is_followed_to_its_end() {
        let state = Arc::new(authenticated_state());
        let run = serde_json::json!({ "run": { "run_id": "late" } });
        let (runtime, requests) = answering_app(
            &state,
            vec![
                (
                    "session.test.cancel",
                    Ok(serde_json::json!({ "run_id": "late", "state": "running" })),
                ),
                (ACTIVE, Ok(run.clone())),
                (ACTIVE, Ok(run)),
                (ACTIVE, Ok(serde_json::json!({ "run": null }))),
            ],
        );
        let (answer, answered) = mpsc::channel();
        answer
            .send(DevSessionMessage::success(
                "start",
                Some(serde_json::json!({ "run_id": "late", "state": "running" })),
            ))
            .unwrap();
        state.settle_late_start(&answered, &runtime, state.hold_mock_changes());
        assert!(!state.test_run_active());
        assert_eq!(requests.try_iter().count(), 4);
        // The connection ended first.
        drop(answer);
        state.settle_late_start(&answered, &runtime, None);
    }

    #[test]
    fn only_the_mocks_the_app_did_not_take_are_sent_again() {
        let state = Arc::new(authenticated_state());
        *state.lock_mocks() = vec![app_mocks("a", "GET **/a"), app_mocks("b", "GET **/b")];
        state
            .lock_mocks_failed()
            .insert("b".into(), "no answer".into());
        let ready = serde_json::json!({ "ready": true });
        let (_runtime, requests) = answering_app(
            &state,
            vec![(LOAD, Ok(serde_json::json!({}))), (READY, Ok(ready))],
        );
        state.push_missed_mocks();
        let sent: Vec<_> = requests.try_iter().collect();
        assert_eq!(
            (sent.len(), &sent[0]["appid"]),
            (2, &serde_json::json!("b"))
        );
        assert!(state.lock_mocks_failed().is_empty());
        // Nothing is missing any more.
        state.push_missed_mocks();
        assert!(!state.mocks_gated());
    }

    #[test]
    fn a_save_the_app_refuses_on_its_return_leaves_the_last_valid_one() {
        let state = Arc::new(authenticated_state());
        let (valid, saved) = (app_mocks("a", "GET **/a"), app_mocks("a", "GET **/b"));
        state
            .lock_mocks_accepted()
            .insert("a".into(), valid.clone());
        *state.lock_mocks() = vec![saved];
        let (runtime, requests) = answering_app(
            &state,
            vec![
                (LOAD, Err("unclosed")),
                (LOAD, Ok(serde_json::json!({}))),
                (READY, Ok(serde_json::json!({ "ready": true }))),
            ],
        );
        state.push_all_mocks(&runtime);
        assert_eq!(requests.try_iter().count(), 3);
        assert_eq!(*state.lock_mocks(), [valid]);
        assert_eq!(state.mock_load_errors()["a"], "unclosed");
        assert!(state.lock_mocks_failed().is_empty(), "the app has mocks");
    }

    #[test]
    fn a_restart_owed_after_a_test_run_holds_the_next_start() {
        let state = Arc::new(authenticated_state());
        let (runtime, requests) = answering_app(
            &state,
            vec![
                (
                    READY,
                    Ok(serde_json::json!({ "ready": true, "reloadOwed": true })),
                ),
                (
                    READY,
                    Ok(serde_json::json!({ "ready": true, "restarting": true })),
                ),
                (
                    READY,
                    Ok(serde_json::json!({ "ready": true, "restarting": false })),
                ),
            ],
        );
        state.release_mock_gate(&runtime, Duration::ZERO);
        assert!(state.mocks_gated());
        // The run is over, which nobody saw: the app restarts, and the wait lasts until it has.
        state.follow_owed_reload(&runtime);
        assert!(!state.mocks_gated());
        assert_eq!(requests.try_iter().count(), 3);
        // What an earlier connection finds out late is not this one's.
        state.set_mocks_gated(runtime.0 - 1, true);
        assert!(!state.mocks_gated());
    }

    #[test]
    fn a_detached_lxapps_mocks_go_once_no_test_needs_them() {
        let state = Arc::new(authenticated_state());
        *state.lock_mocks() = vec![app_mocks("a", "GET **/a")];
        assert!(state.try_unload_mocks("a"), "it is attached");
        assert_eq!(state.lock_mocks().len(), 1);
        state.lock_detached().insert("a".into());
        *state.lock_active_test_run() = Some(("run".into(), Instant::now()));
        assert!(!state.try_unload_mocks("a"));
        assert_eq!(state.lock_mocks().len(), 1);
        *state.lock_active_test_run() = None;
        assert!(state.try_unload_mocks("a"));
        assert!(state.lock_mocks().is_empty());
        // Sent, and never answered: the app may have it.
        state.lock_mocks_sent().insert("a".into());
        let (_runtime, requests) = answering_app(
            &state,
            vec![(
                "session.network.mock.unload",
                Ok(serde_json::json!({ "unloaded": true })),
            )],
        );
        assert!(state.try_unload_mocks("a"));
        assert_eq!(requests.try_iter().count(), 1);
        assert!(!state.has_mocks("a"));
    }

    fn desktop_state(stop: Arc<AtomicBool>) -> Arc<DevServerState> {
        Arc::new(DevServerState::new(
            PathBuf::from("project"),
            super::super::session_output::SessionOutput::at(PathBuf::from("unused-session")),
            stop,
            None,
            true,
        ))
    }

    #[test]
    fn desktop_runtime_gone_ends_session_after_grace() {
        let stop = Arc::new(AtomicBool::new(false));
        let state = desktop_state(stop.clone());
        let (tx, _rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(tx);
        DevServerState::drop_runtime(&state, id);
        // The plain grace, not the longer one of a test run.
        assert!(state.interrupted_test_run().is_none());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !stop.load(std::sync::atomic::Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(
            stop.load(std::sync::atomic::Ordering::Acquire),
            "closing the runtime should end a desktop/Runner session"
        );
    }

    #[test]
    fn desktop_runtime_reconnect_cancels_gone_teardown() {
        let stop = Arc::new(AtomicBool::new(false));
        let state = desktop_state(stop.clone());
        let (tx, _rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(tx);
        DevServerState::drop_runtime(&state, id);
        let (tx2, _rx2) = mpsc::channel();
        let _ = state.claim_runtime_sender(tx2);
        thread::sleep(Duration::from_millis(120));
        assert!(
            !stop.load(std::sync::atomic::Ordering::Acquire),
            "a replacement runtime during the grace window must keep the session"
        );
    }

    #[test]
    fn mobile_runtime_gone_does_not_end_session() {
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(DevServerState::new(
            PathBuf::from("project"),
            super::super::session_output::SessionOutput::at(PathBuf::from("unused-session")),
            stop.clone(),
            None,
            false,
        ));
        let (tx, _rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(tx);
        DevServerState::drop_runtime(&state, id);
        thread::sleep(Duration::from_millis(120));
        assert!(
            !stop.load(std::sync::atomic::Ordering::Acquire),
            "swiping a device app away must not kill lingxia dev"
        );
    }

    #[test]
    fn never_connected_runtime_does_not_end_session() {
        let stop = Arc::new(AtomicBool::new(false));
        let state = desktop_state(stop.clone());
        DevServerState::drop_runtime(&state, 1);
        thread::sleep(Duration::from_millis(80));
        assert!(!stop.load(std::sync::atomic::Ordering::Acquire));
    }

    #[test]
    fn stale_disconnect_preserves_replacement_pending_commands() {
        let state = desktop_state(Arc::new(AtomicBool::new(false)));
        let (tx, _rx) = mpsc::channel();
        let (old, _) = state.claim_runtime_sender(tx);
        let (tx, _rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        let (tx, _rx) = mpsc::channel();
        state.register_pending_result("replacement".into(), tx);
        DevServerState::drop_runtime(&state, old);
        assert!(state.take_pending_result("replacement").is_some());
        assert!(state.runtime_sender().is_some());
    }

    #[test]
    fn older_disconnect_cannot_expire_a_new_disconnect_grace() {
        let stop = Arc::new(AtomicBool::new(false));
        let state = desktop_state(stop.clone());
        let (tx, _rx) = mpsc::channel();
        let (old, _) = state.claim_runtime_sender(tx);
        let old_epoch = state.clear_runtime_sender(old).unwrap();
        let (tx, _rx) = mpsc::channel();
        let (new, _) = state.claim_runtime_sender(tx);
        state.finish_runtime_disconnect(old_epoch);
        assert!(!stop.load(std::sync::atomic::Ordering::Acquire));
        let new_epoch = state.clear_runtime_sender(new).unwrap();
        state.finish_runtime_disconnect(old_epoch);
        assert!(!stop.load(std::sync::atomic::Ordering::Acquire));
        state.finish_runtime_disconnect(new_epoch);
        assert!(stop.load(std::sync::atomic::Ordering::Acquire));
    }

    fn test_response(run_id: &str, state: &str) -> DevSessionMessage {
        DevSessionMessage::success(
            "cmd".to_string(),
            Some(serde_json::json!({ "run_id": run_id, "state": state })),
        )
    }

    #[test]
    fn relayed_test_run_is_active_until_a_terminal_poll() {
        use lingxia_control_protocol::methods::session::test;
        let state = authenticated_state();
        assert!(!state.test_run_active());

        state.observe_test_response(test::START, &test_response("run-1", "running"));
        assert!(state.test_run_active());
        state.observe_test_response(test::POLL, &test_response("run-1", "running"));
        assert!(state.test_run_active());
        // A stale run id cannot end the active run.
        state.observe_test_response(test::POLL, &test_response("run-0", "passed"));
        assert!(state.test_run_active());
        state.observe_test_response(test::POLL, &test_response("run-1", "failed"));
        assert!(!state.test_run_active());
    }

    #[test]
    fn a_restart_waits_for_a_run_that_started_during_the_rebuild() {
        use lingxia_control_protocol::methods::session::test;
        let state = authenticated_state();
        let (tx, rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        // The watcher saw no pause and started rebuilding; `lxdev test` took
        // its lease and started a run meanwhile.
        let _ = state.pause_watch(pause("lxdev-test-1", 300_000, None));
        state.observe_test_response(test::START, &test_response("run-1", "running"));
        assert_eq!(
            state.restart_lxapp("demo").unwrap(),
            super::RestartOutcome::Deferred
        );
        assert!(rx.try_recv().is_err(), "no restart reaches the runtime");
    }

    #[test]
    fn a_test_start_waits_for_a_rebuild_in_progress() {
        use lingxia_control_protocol::methods::session::test;
        let state = Arc::new(authenticated_state());
        let rebuilding = state.lock_build();
        let relay = |method: &'static str| {
            let state = Arc::clone(&state);
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _guards = state.lock_for_relay(method);
                tx.send(()).unwrap();
            });
            rx
        };
        // Other requests are not held up by a rebuild.
        relay(test::POLL)
            .recv_timeout(Duration::from_secs(5))
            .expect("a poll is relayed during a rebuild");
        // A start would move the app onto an isolated profile, reopening it
        // from a half-written build output: it waits for the rebuild.
        let start = relay(test::START);
        assert!(start.recv_timeout(Duration::from_millis(200)).is_err());
        drop(rebuilding);
        start
            .recv_timeout(Duration::from_secs(5))
            .expect("the start is relayed once the rebuild ends");
    }

    #[test]
    fn the_live_network_feed_and_test_polls_never_wait_behind_a_command() {
        use lingxia_control_protocol::methods::{
            lxapp,
            session::{network, test},
        };
        let state = Arc::new(authenticated_state());
        let busy = state.lock_command_forwarding();
        let relay = |method: &'static str| {
            let state = Arc::clone(&state);
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _guards = state.lock_for_relay(method);
                tx.send(()).unwrap();
            });
            rx
        };
        for method in network::IMMEDIATE.iter().chain(test::IMMEDIATE) {
            relay(method)
                .recv_timeout(Duration::from_secs(5))
                .expect("an immediate request is relayed while a command runs");
        }
        let other = relay(lxapp::EVAL);
        assert!(other.recv_timeout(Duration::from_millis(200)).is_err());
        drop(busy);
        other
            .recv_timeout(Duration::from_secs(5))
            .expect("other commands still take turns");
    }

    #[test]
    fn a_test_start_nobody_waits_for_any_more_is_refused() {
        assert_eq!(late_start(Duration::from_secs(54), true), None);
        let busy = late_start(Duration::from_secs(56), true).unwrap();
        assert_eq!(busy.0, "session_busy");
        let gone = late_start(Duration::ZERO, false).unwrap();
        assert_eq!(gone.0, RUNTIME_UNAVAILABLE);
    }

    #[test]
    fn mocks_are_pushed_to_the_connection_they_are_for() {
        let state = Arc::new(authenticated_state());
        let (old, old_rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(old.clone());
        let (new, new_rx) = mpsc::channel();
        state.claim_runtime_sender(new);
        DevServerState::drop_dev_mocks(&state);
        state.push_all_mocks(&(id, old));
        assert!(old_rx.try_recv().is_err() && new_rx.try_recv().is_err());
    }

    fn pause(lease: &str, ttl_ms: u64, run_id: Option<&str>) -> WatchPauseArgs {
        WatchPauseArgs {
            lease: lease.to_string(),
            ttl_ms,
            run_id: run_id.map(str::to_string),
        }
    }

    #[test]
    fn a_watch_pause_holds_until_resumed_and_counts_leases() {
        let state = authenticated_state();
        assert!(!state.watch_paused());
        assert!(state.pause_watch(pause("a", 60_000, None)).paused);
        assert_eq!(state.pause_watch(pause("b", 60_000, None)).leases, 2);
        assert!(state.resume_watch("a").paused);
        assert!(state.watch_paused());
        let status = state.resume_watch("b");
        assert!(!status.paused && status.leases == 0);
        assert!(!state.watch_paused());
        // Resuming twice, or an unknown lease, is harmless.
        assert!(!state.resume_watch("b").paused);
    }

    #[test]
    fn a_watch_pause_lapses_without_renewal() {
        let state = authenticated_state();
        state.pause_watch(pause("a", 1, None));
        std::thread::sleep(Duration::from_millis(10));
        assert!(
            !state.watch_paused(),
            "a client that died cannot hold the watcher"
        );
        // A renewal extends it.
        state.pause_watch(pause("b", 60_000, None));
        state.pause_watch(pause("b", 60_000, None));
        assert!(state.watch_paused());
    }

    #[test]
    fn a_run_bound_pause_is_released_by_every_terminal_state() {
        use lingxia_control_protocol::methods::session::test;
        for terminal in ["passed", "failed", "timed_out", "cancelled", "error"] {
            let state = authenticated_state();
            state.pause_watch(pause("lease", 60_000, None));
            // Bound once the run exists; the binding survives renewals.
            state.pause_watch(pause("lease", 60_000, Some("run-1")));
            state.pause_watch(pause("lease", 60_000, None));
            state.observe_test_response(test::POLL, &test_response("run-1", "running"));
            assert!(state.watch_paused(), "{terminal}");
            // Another run's end does not release it.
            state.observe_test_response(test::POLL, &test_response("run-0", terminal));
            assert!(state.watch_paused(), "{terminal}");
            state.observe_test_response(test::POLL, &test_response("run-1", terminal));
            assert!(!state.watch_paused(), "{terminal} releases the pause");
        }
        // A cancel reply that already reports the end releases it too.
        let state = authenticated_state();
        state.pause_watch(pause("lease", 60_000, Some("run-2")));
        state.observe_test_response(test::CANCEL, &test_response("run-2", "cancelled"));
        assert!(!state.watch_paused());
    }

    #[test]
    fn a_hot_swap_sends_the_whole_edit_once() {
        let state = Arc::new(authenticated_state());
        let (tx, rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        let runtime = {
            let state = state.clone();
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                while let Ok(DevSessionMessage::Request(request)) =
                    rx.recv_timeout(std::time::Duration::from_secs(2))
                {
                    let params = request.params.unwrap();
                    seen.push(params.clone());
                    let result = serde_json::json!({ "pages": 1, "results": [
                        { "path": "pages/a/index", "pages": 1 },
                        { "path": "pages/b/index", "error": "rolled back" },
                        { "path": "pages/c/index", "pages": 0 },
                    ] });
                    let reply = state.take_pending_result(&request.id).unwrap();
                    reply
                        .send(DevSessionMessage::Response(
                            lingxia_control_protocol::ControlResponse {
                                id: request.id,
                                result: Some(result),
                                error: None,
                            },
                        ))
                        .unwrap();
                }
                seen
            })
        };
        let paths = ["pages/a/index", "pages/b/index", "pages/c/index"].map(String::from);
        let outcomes = state.hot_swap_pages("demo", &paths).unwrap();
        *state.runtime_sender.lock().unwrap() = None;
        let seen = runtime.join().unwrap();
        assert_eq!(seen.len(), 1, "one request carries the edit");
        assert_eq!(
            seen[0],
            serde_json::json!({ "appid": "demo", "paths": paths })
        );
        assert_eq!(
            outcomes,
            [
                super::RestartOutcome::Restarted,
                super::RestartOutcome::Failed("rolled back".into()),
                super::RestartOutcome::NotOpen,
            ]
        );
    }

    #[test]
    fn a_restart_waits_while_the_watch_is_paused() {
        let state = authenticated_state();
        let (tx, rx) = mpsc::channel();
        state.claim_runtime_sender(tx);
        state.pause_watch(pause("lease", 60_000, None));
        assert_eq!(
            state.restart_lxapp("demo").unwrap(),
            super::RestartOutcome::Deferred
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn watch_requests_are_answered_by_the_server() {
        use lingxia_control_protocol::methods::session::watch;
        let state = authenticated_state();
        let reply = handle_watch_request(
            &state,
            "1",
            watch::PAUSE,
            Some(serde_json::json!({ "lease": "l", "ttl_ms": 60000 })),
        );
        let DevSessionMessage::Response(response) = reply else {
            panic!("expected a response");
        };
        assert_eq!(response.result.unwrap()["paused"], true);
        let reply = handle_watch_request(&state, "2", watch::RESUME, Some(serde_json::json!({})));
        let DevSessionMessage::Response(response) = reply else {
            panic!("expected a response");
        };
        assert_eq!(response.error.unwrap().code, "invalid_params");
    }

    #[test]
    fn unpolled_test_run_stops_deferring_after_the_lease() {
        let state = authenticated_state();
        *state.lock_active_test_run() = Some((
            "run-1".to_string(),
            Instant::now() - TEST_RUN_LEASE - Duration::from_secs(1),
        ));
        assert!(!state.test_run_active());
    }

    #[test]
    fn a_disconnect_during_a_run_waits_longer_and_reports_it() {
        use lingxia_control_protocol::methods::session::test;
        let stop = Arc::new(AtomicBool::new(false));
        let state = desktop_state(stop.clone());
        let (tx, _rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(tx);
        state.observe_test_response(test::START, &test_response("run-1", "running"));
        DevServerState::drop_runtime(&state, id);
        // Past the plain grace, still inside the run grace.
        thread::sleep(Duration::from_millis(120));
        assert!(
            !stop.load(std::sync::atomic::Ordering::Acquire),
            "an active run extends the grace"
        );
        match state.reconnecting_poll_error("p1".into(), "run-1") {
            Some(DevSessionMessage::Response(response)) => {
                assert_eq!(response.error.unwrap().code, super::RUNTIME_RECONNECTING);
            }
            other => panic!("expected a reconnecting error, got {other:?}"),
        }
        assert!(
            state
                .reconnecting_poll_error("p2".into(), "run-0")
                .is_none()
        );

        // The runtime comes back: the run is active again, the session lives.
        let (tx2, _rx2) = mpsc::channel();
        let _ = state.claim_runtime_sender(tx2);
        assert!(state.test_run_active());
        thread::sleep(Duration::from_millis(350));
        assert!(!stop.load(std::sync::atomic::Ordering::Acquire));
        assert!(
            state
                .reconnecting_poll_error("p3".into(), "run-1")
                .is_none()
        );
    }

    #[test]
    fn a_runtime_that_stays_away_ends_the_run_and_session() {
        use lingxia_control_protocol::methods::session::test;
        let stop = Arc::new(AtomicBool::new(false));
        let state = desktop_state(stop.clone());
        let (tx, _rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(tx);
        state.observe_test_response(test::START, &test_response("run-1", "running"));
        DevServerState::drop_runtime(&state, id);
        thread::sleep(Duration::from_millis(450));
        assert!(stop.load(std::sync::atomic::Ordering::Acquire));
        assert!(state.reconnecting_poll_error("p".into(), "run-1").is_none());
    }

    #[test]
    fn runtime_disconnect_ends_the_tracked_test_run() {
        use lingxia_control_protocol::methods::session::test;
        let state = authenticated_state();
        let (tx, _rx) = mpsc::channel();
        let (runtime_id, _) = state.claim_runtime_sender(tx);
        state.observe_test_response(test::START, &test_response("run-1", "running"));
        assert!(state.test_run_active());
        state.clear_runtime_sender(runtime_id);
        assert!(!state.test_run_active());
    }

    const HOST_YAML: &str = "app:\n  projectName: demo-host\n  packageId: app.example.demohost\n  productName: Demo Host\n  productVersion: 1.0.0\n  platforms: [windows]\n  controlAppId: demo\nresources:\n  bundles:\n    - type: lxapp\n      appId: demo\n      path: lxapp\n";

    /// A host project whose embed build wrote `lxapp/dist`.
    fn host_project() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        let dist = temp.path().join("lxapp/dist");
        std::fs::create_dir_all(dist.join("pages")).unwrap();
        std::fs::write(temp.path().join("lingxia.yaml"), HOST_YAML).unwrap();
        std::fs::write(
            dist.join("lxapp.json"),
            r#"{"appId":"demo","version":"1.0.0","pages":{}}"#,
        )
        .unwrap();
        std::fs::write(dist.join("pages/index.js"), "embedded build").unwrap();
        temp
    }

    /// A session of `project`, as `lingxia dev` starts one.
    fn session(project: &std::path::Path, id: &str) -> DevServerState {
        let (output, _) = super::super::session_output::SessionOutput::create(project, id).unwrap();
        DevServerState::new(
            project.to_path_buf(),
            output,
            Arc::new(AtomicBool::new(false)),
            None,
            false,
        )
    }

    fn publish_host(state: &DevServerState) {
        let config = crate::config::LingXiaConfig::load(&state.project_root).unwrap();
        state.publish_configured(&config).unwrap();
    }

    /// What a finished build leaves in the session's build of `app_id`, published as a
    /// rebuild publishes it.
    fn build(state: &DevServerState, app_id: &str, files: &[(&str, &str)]) {
        let built = state.build_dir(app_id);
        let _ = std::fs::remove_dir_all(&built);
        std::fs::create_dir_all(&built).unwrap();
        std::fs::write(
            built.join("lxapp.json"),
            format!(r#"{{"appId":"{app_id}","version":"1.0.0","pages":{{}}}}"#),
        )
        .unwrap();
        for (path, text) in files {
            let path = built.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        state.refresh_manifests(app_id).unwrap();
    }

    fn get(state: &DevServerState, target: &str) -> Vec<u8> {
        super::handle_dev_lxapp_http_request(state, target)
            .unwrap()
            .expect(target)
            .1
    }

    fn manifest(
        state: &DevServerState,
        app_id: &str,
    ) -> super::super::lxapp_manifest::DevLxAppManifest {
        serde_json::from_slice(&get(
            state,
            &format!("/__lingxia/dev/lxapp/{app_id}/manifest.json"),
        ))
        .unwrap()
    }

    fn archived(state: &DevServerState, app_id: &str, hash: &str, path: &str) -> Option<Vec<u8>> {
        let body = get(
            state,
            &format!("/__lingxia/dev/lxapp/{app_id}/bundle/{hash}.tar.zst"),
        );
        let mut decoder = zstd::stream::read::Decoder::new(body.as_slice()).unwrap();
        decoder
            .window_log_max(super::DEV_BUNDLE_WINDOW_LOG)
            .unwrap();
        let mut entries = tar::Archive::new(decoder);
        for entry in entries.entries().unwrap() {
            let mut entry = entry.unwrap();
            if entry.path().unwrap().to_string_lossy() == path {
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
                return Some(bytes);
            }
        }
        None
    }

    #[test]
    fn a_session_taken_over_names_the_binary_and_how_to_keep_both() {
        let notice = super::takeover_notice("pid 42", Some("/opt/other/lingxia"));
        assert!(
            notice.starts_with("Taken over by session pid 42 (/opt/other/lingxia); stopping"),
            "{notice}"
        );
        assert!(
            notice.contains("LINGXIA_RUNNER_INSTANCE=<name>"),
            "{notice}"
        );
        // A taker whose executable is unknown.
        assert!(
            super::takeover_notice("demo", None)
                .starts_with("Taken over by session demo; stopping")
        );
    }

    /// A runtime that answers every restart and theme it is sent, reporting each.
    fn restarting_runtime(
        state: &Arc<DevServerState>,
    ) -> (mpsc::Receiver<String>, mpsc::Sender<DevSessionMessage>) {
        answering_runtime(state, None)
    }

    /// One whose bundle download fails.
    fn refusing_runtime(
        state: &Arc<DevServerState>,
    ) -> (mpsc::Receiver<String>, mpsc::Sender<DevSessionMessage>) {
        answering_runtime(state, Some("Connection refused"))
    }

    fn answering_runtime(
        state: &Arc<DevServerState>,
        refusal: Option<&'static str>,
    ) -> (mpsc::Receiver<String>, mpsc::Sender<DevSessionMessage>) {
        let (tx, rx) = mpsc::channel::<DevSessionMessage>();
        let (seen_tx, seen) = mpsc::channel();
        let state = state.clone();
        thread::spawn(move || {
            while let Ok(DevSessionMessage::Request(request)) = rx.recv() {
                let params = request.params.as_ref().unwrap();
                let appid = params["appid"].as_str().unwrap_or("host");
                let theme = match params.get("pack") {
                    Some(pack) => {
                        format!(" {}", pack["accent"]["seed"].as_str().unwrap_or("gone"))
                    }
                    None => String::new(),
                };
                let _ = seen_tx.send(format!("{} {appid}{theme}", request.method));
                if let Some(pending) = state.take_pending_result(&request.id) {
                    let _ = pending.send(match refusal {
                        Some(message) => {
                            DevSessionMessage::error(request.id, "restart_failed", message)
                        }
                        None => DevSessionMessage::success(request.id, Some(serde_json::json!({}))),
                    });
                }
            }
        });
        (seen, tx)
    }

    #[test]
    fn a_rebuild_that_changes_nothing_the_app_syncs_does_not_restart_it() {
        let project = host_project();
        let state = Arc::new(session(project.path(), "aaaaaa"));
        publish_host(&state);
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);

        // A save that leaves the bundle as the app launched with it.
        build(&state, "demo", &[("pages/index.js", "embedded build")]);
        assert!(state.reload_rebuilt("demo").is_none());
        assert!(seen.try_recv().is_err(), "no restart was sent");

        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert_eq!(
            state.reload_rebuilt("demo").unwrap().unwrap(),
            super::RestartOutcome::Restarted
        );
        assert_eq!(seen.try_recv().unwrap(), "lxapp.restart demo");

        // The app now runs the rebuilt bundle: the same build again is no edit of it.
        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert!(state.reload_rebuilt("demo").is_none());
        assert!(seen.try_recv().is_err());
    }

    #[test]
    fn a_reload_the_app_failed_is_still_owed() {
        let project = host_project();
        let state = Arc::new(session(project.path(), "aaaaaa"));
        publish_host(&state);
        build(&state, "demo", &[("pages/index.js", "rebuilt")]);

        let (seen, tx) = refusing_runtime(&state);
        state.claim_runtime_sender(tx);
        assert!(matches!(
            state.reload_rebuilt("demo").unwrap().unwrap(),
            super::RestartOutcome::Failed(_)
        ));
        assert_eq!(seen.try_recv().unwrap(), "lxapp.restart demo");
        // A failed catch-up owes it too.
        state.catch_up_current();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.restart demo");

        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        state.catch_up_current();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.restart demo");
        assert!(state.lock_stale().is_empty(), "the reload landed");
    }

    #[test]
    fn a_rebuild_the_app_missed_reloads_it_on_connect_and_then_is_unchanged() {
        let project = host_project();
        let state = Arc::new(session(project.path(), "aaaaaa"));
        publish_host(&state);

        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert_eq!(
            state.reload_rebuilt("demo").unwrap().unwrap(),
            super::RestartOutcome::NotConnected
        );
        // Built again unchanged before the app is back: it still owes the reload.
        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert_eq!(
            state.reload_rebuilt("demo").unwrap().unwrap(),
            super::RestartOutcome::NotConnected
        );
        assert!(state.lock_stale().contains("demo"));

        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        state.catch_up_current();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.restart demo");
        assert!(!state.lock_stale().contains("demo"));

        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert!(state.reload_rebuilt("demo").is_none());
    }

    /// A host project's session, `demo`'s sources in it, and what the watcher holds of it.
    fn themed(project: &std::path::Path) -> (Arc<DevServerState>, WatchRoot) {
        let state = Arc::new(session(project, "aaaaaa"));
        publish_host(&state);
        let root = WatchRoot {
            app_id: "demo".into(),
            path: project.join("lxapp"),
        };
        (state, root)
    }

    fn save_theme(root: &WatchRoot, text: &str) {
        std::fs::write(root.path.join("theme.json"), text).unwrap();
    }

    /// The accent of the theme the session serves with `demo`, if it serves one.
    fn served_theme(state: &DevServerState) -> Option<String> {
        let ships =
            |file: &super::super::lxapp_manifest::DevLxAppManifestFile| file.path == "theme.json";
        manifest(state, "demo").files.iter().any(ships).then(|| {
            let text = get(state, "/__lingxia/dev/lxapp/demo/files/theme.json");
            let pack: serde_json::Value = serde_json::from_slice(&text).unwrap();
            pack["accent"]["seed"].as_str().unwrap().to_owned()
        })
    }

    #[test]
    fn a_saved_font_is_served_by_what_is_in_it() {
        use crate::theme::test_font::TestFont;
        let project = host_project();
        let (state, root) = themed(project.path());
        let font = |family: &str| TestFont::new(family, "abc", 600).bytes();
        let own = root.path.join("own.ttf");
        std::fs::write(&own, font("One")).unwrap();
        save_theme(&root, r#"{ "font": { "sans": "./own.ttf" } }"#);
        // The fonts of the bundle, each as its manifest lists it and as the server hands it out.
        let shipped = || -> Vec<Vec<u8>> {
            (manifest(&state, "demo").files.iter())
                .filter(|file| file.path.starts_with(lingxia_theme::FONTS_DIR))
                .map(|file| {
                    get(
                        &state,
                        &format!("/__lingxia/dev/lxapp/demo/files/{}", file.path),
                    )
                })
                .collect()
        };
        state.reload_theme("demo", &root.path);
        assert_eq!(shipped(), [font("One")]);
        std::fs::write(&own, font("Two")).unwrap();
        state.reload_theme("demo", &root.path);
        assert_eq!(shipped(), [font("Two")]);
        save_theme(&root, "{}");
        state.reload_theme("demo", &root.path);
        assert_eq!(shipped(), Vec::<Vec<u8>>::new());

        // The host's go one by one, by the names its pack has them under.
        let host = project.path().join("themes/ocean.json");
        std::fs::create_dir_all(host.parent().unwrap()).unwrap();
        std::fs::write(project.path().join("themes/brand.ttf"), font("Host")).unwrap();
        std::fs::write(&host, r#"{ "font": { "mono": "./brand.ttf" } }"#).unwrap();
        state.reload_host_theme();
        let name = crate::theme::load_host(&host).unwrap().fonts[0]
            .name
            .clone();
        let path = format!("/__lingxia/dev/host-font/{name}");
        assert_eq!(get(&state, &path), font("Host"));
        // Saved again since: not under the name of what it was.
        std::fs::write(project.path().join("themes/brand.ttf"), font("Later")).unwrap();
        for gone in [&*path, "/__lingxia/dev/host-font/../ocean.json"] {
            let served = super::handle_dev_lxapp_http_request(&state, gone).unwrap();
            assert!(served.is_none(), "{gone}");
        }
    }

    fn watched_theme_save(
        state: &Arc<DevServerState>,
        seen: &mpsc::Receiver<String>,
        file: &std::path::Path,
        text: &str,
    ) -> String {
        use super::super::lxapp_watch::{LxAppWatch, LxAppWatchOptions};
        let watch = LxAppWatch::spawn(state.clone(), LxAppWatchOptions { release: false })
            .unwrap()
            .unwrap();
        // The acknowledgement comes after the initial watches are installed.
        let duplicate = WatchRoot {
            app_id: "demo".into(),
            path: state.project_root.clone(),
        };
        assert!(
            state
                .watch_add(duplicate)
                .unwrap_err()
                .to_string()
                .contains("already watched")
        );
        std::fs::write(file, text).unwrap();
        let pushed = seen.recv_timeout(Duration::from_secs(10));
        state
            .stop_flag
            .store(true, std::sync::atomic::Ordering::Release);
        assert!(watch.join_within(Duration::from_secs(3)));
        pushed.unwrap()
    }

    #[test]
    fn a_runner_watches_the_enclosing_theme_and_pushes_its_base_without_a_restart() {
        let project = host_project();
        let app = project.path().join("lxapp");
        std::fs::write(app.join("lxapp.json"), r#"{"appId":"demo"}"#).unwrap();
        let themes = project.path().join("themes");
        std::fs::create_dir_all(themes.join("shared")).unwrap();
        let base = themes.join("shared/base.json");
        std::fs::write(&base, r##"{"accent":"#0f766e"}"##).unwrap();
        std::fs::write(
            themes.join("ocean.json"),
            r#"{"extends":"./shared/base.json"}"#,
        )
        .unwrap();
        let state = Arc::new(session(&app, "aaaaaa"));
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        assert_eq!(
            watched_theme_save(&state, &seen, &base, r##"{"accent":"#b6461c"}"##),
            "lxapp.page.theme host #b6461c"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_template_theme_under_the_state_directory_updates_the_running_pages() {
        use crate::commands::template_provider::test_support;
        let project = host_project();
        let root = dunce::canonicalize(project.path()).unwrap();
        let app = root.join("lxapp");
        std::fs::write(app.join("lxapp.json"), r#"{"appId":"demo"}"#).unwrap();
        let _home = test_support::use_home(&root);
        test_support::install(&root, &app, &[]);
        let template = root.join(".lingxia/templates/example");
        std::fs::write(
            template.join("lingxia-template.json"),
            r#"{"name":"example","template":"template","host":{"theme":"ink.json"}}"#,
        )
        .unwrap();
        let file = template.join("ink.json");
        std::fs::write(&file, r##"{"accent":"#0f766e"}"##).unwrap();
        let state = Arc::new(session(&app, "aaaaaa"));
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        state.push_host_theme();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme host #0f766e");
        assert_eq!(
            watched_theme_save(&state, &seen, &file, r##"{"accent":"#6d28d9"}"##),
            "lxapp.page.theme host #6d28d9"
        );
    }

    #[test]
    fn a_runner_reselects_the_host_theme_and_reconnects_to_the_last_good_save() {
        let project = host_project();
        let app = project.path().join("lxapp");
        std::fs::write(app.join("lxapp.json"), r#"{"appId":"demo"}"#).unwrap();
        let state = Arc::new(session(&app, "aaaaaa"));
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        state.push_host_theme();
        assert!(seen.try_recv().is_err());
        let themes = project.path().join("themes");
        std::fs::create_dir(&themes).unwrap();
        let ocean = themes.join("ocean.json");
        std::fs::write(&ocean, r##"{"accent":"#0f766e"}"##).unwrap();
        state.reload_host_theme();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme host #0f766e");

        std::fs::write(&ocean, "{").unwrap();
        state.reload_host_theme();
        assert!(seen.try_recv().is_err());
        let named = state.lock_host_theme().fault.clone().unwrap();
        assert!(named.contains("ocean.json"), "{named}");
        assert!(state.lock_host_theme().new_fault(named).is_none());
        state.push_host_theme();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme host #0f766e");

        std::fs::write(&ocean, r##"{"accent":"#b6461c"}"##).unwrap();
        std::fs::write(themes.join("ink.json"), r##"{"accent":"#6d28d9"}"##).unwrap();
        let config = project.path().join("lingxia.yaml");
        for (id, color) in [("ink", "#6d28d9"), ("ocean", "#b6461c")] {
            std::fs::write(&config, format!("{HOST_YAML}theme: {id}\n")).unwrap();
            state.reload_host_theme();
            assert_eq!(
                seen.try_recv().unwrap(),
                format!("lxapp.page.theme host {color}")
            );
            assert!(state.lock_host_theme().fault.is_none());
        }
        std::fs::write(&config, HOST_YAML).unwrap();
        std::fs::remove_dir_all(themes).unwrap();
        state.reload_host_theme();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme host gone");
    }

    #[test]
    fn a_saved_theme_reaches_the_app_alone_beside_another_edit_and_when_it_is_deleted() {
        let project = host_project();
        let (state, root) = themed(project.path());
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        let roots = [root];
        let push = |mut dirty: BTreeSet<String>| {
            push_themes(
                &state,
                &roots,
                BTreeSet::from(["demo".to_owned()]),
                &Default::default(),
                &mut dirty,
            );
            (seen.try_recv().unwrap(), served_theme(&state))
        };

        save_theme(&roots[0], r##"{ "accent": "#0f766e" }"##);
        assert_eq!(
            push(BTreeSet::new()),
            (
                "lxapp.page.theme demo #0f766e".into(),
                Some("#0f766e".into())
            )
        );
        // A page swap follows, which ships no theme.
        save_theme(&roots[0], r##"{ "accent": "#b6461c" }"##);
        assert_eq!(
            push(BTreeSet::from(["demo".to_owned()])),
            (
                "lxapp.page.theme demo #b6461c".into(),
                Some("#b6461c".into())
            )
        );
        std::fs::remove_file(roots[0].path.join("theme.json")).unwrap();
        assert_eq!(
            push(BTreeSet::new()),
            ("lxapp.page.theme demo gone".into(), None)
        );
        assert!(state.lock_stale().is_empty(), "the app took each of them");
    }

    #[test]
    fn a_broken_theme_is_named_once_and_holds_the_rebuild_until_it_passes() {
        let project = host_project();
        let (state, root) = themed(project.path());
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        save_theme(&root, r##"{ "accent": "#0f766e" }"##);
        state.reload_theme("demo", &root.path);
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme demo #0f766e");

        save_theme(&root, r#"{ "accent": "blue-ish" }"#);
        state.reload_theme("demo", &root.path);
        assert!(seen.try_recv().is_err(), "the last good theme stays");
        assert_eq!(served_theme(&state).as_deref(), Some("#0f766e"));
        let named = state.lock_theme_faults()["demo"].clone();
        assert!(named.contains("theme.json"), "{named}");
        assert!(state.theme_refused("demo", &root.path));
        assert_ne!(state.theme_fault("demo", named.clone()), named);
        // Another fault is news again, and the rebuild's to name if it meets it first.
        assert_eq!(state.theme_fault("demo", "another".into()), "another");
        assert!(!state.theme_refused("demo", &root.path));

        state.reload_theme("demo", &root.path);
        save_theme(&root, r##"{ "accent": "#6d28d9" }"##);
        let held = [("demo".to_owned(), BTreeSet::from(["lxapp.json".into()]))].into();
        let mut dirty = BTreeSet::new();
        let saved = BTreeSet::from(["demo".to_owned()]);
        let root_path = root.path.clone();
        push_themes(&state, &[root], saved, &held, &mut dirty);
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme demo #6d28d9");
        assert!(dirty.contains("demo"), "the held edit is built now");
        assert!(!state.theme_refused("demo", &root_path));
    }

    #[test]
    fn a_page_edit_beside_a_broken_theme_goes_out_without_the_edits_that_wait() {
        let project = host_project();
        let (state, root) = themed(project.path());
        let page = root.path.join("pages/index.tsx");
        let manifest = root.path.join("lxapp.json");
        save_theme(&root, "{");
        state.reload_theme("demo", &root.path);

        let mut held = [("demo".to_owned(), BTreeSet::from([manifest.clone()]))].into();
        let mut paths = BTreeSet::from([page.clone()]);
        assert!(!release_held(&state, &root, &mut held, &mut paths));
        assert_eq!(paths, BTreeSet::from([page.clone()]), "it can still swap");

        save_theme(&root, r##"{ "accent": "#6d28d9" }"##);
        state.reload_theme("demo", &root.path);
        assert!(release_held(&state, &root, &mut held, &mut paths));
        assert_eq!(paths, BTreeSet::from([page, manifest]));
        assert!(held.is_empty());
    }

    #[test]
    fn a_page_repaired_after_a_failed_rebuild_brings_the_edit_that_failed_with_it() {
        let project = host_project();
        let (state, root) = themed(project.path());
        let page = root.path.join("pages/a/index.tsx");
        let logic = root.path.join("pages/a/index.ts");
        std::fs::create_dir_all(page.parent().unwrap()).unwrap();
        for file in [&page, &logic] {
            std::fs::write(file, "export {}").unwrap();
        }
        let record = crate::lxapp::session_inputs_record(&project.path().join("build"));
        std::fs::write(&record, r#"{"pages/a/index.tsx":["pages/a/index.tsx"]}"#).unwrap();
        std::fs::write(
            crate::lxapp::record_beside(&record, "logic"),
            serde_json::to_string(&[&logic]).unwrap(),
        )
        .unwrap();
        let mut held = BTreeMap::new();
        // Saves `file`, with what waits: the edits that go out, and whether a page swap will do.
        let save = |file: &PathBuf, held: &mut BTreeMap<_, _>| {
            let mut paths = BTreeSet::from([file.clone()]);
            assert!(release_held(&state, &root, held, &mut paths));
            let swaps = crate::commands::dev::gpu_swap::plan(&root.path, &record, &paths).is_some();
            (paths, swaps)
        };

        let (failed, swaps) = save(&logic, &mut held);
        assert!(!swaps);
        hold_failed(&root, failed, &mut held);
        // The page is saved with another mistake, then without one.
        let (failed, swaps) = save(&page, &mut held);
        assert!(!swaps);
        hold_failed(&root, failed, &mut held);
        assert!(!save(&page, &mut held).1);
        // That one was built: a page is a page again.
        assert!(save(&page, &mut held).1);

        // An edit from before the session watched has no name.
        hold_failed(&root, BTreeSet::new(), &mut held);
        assert!(!save(&page, &mut held).1);
    }

    #[test]
    fn mending_the_theme_an_lxapp_extends_pushes_it_and_releases_the_held_edit() {
        let project = host_project();
        let (state, root) = themed(project.path());
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        let folder = project.path().join("shared");
        std::fs::create_dir_all(&folder).unwrap();
        let base = dunce::canonicalize(folder).unwrap().join("brand.json");
        std::fs::write(&base, "{").unwrap();
        save_theme(&root, r#"{ "extends": "../shared/brand.json" }"#);
        state.reload_theme("demo", &root.path);
        assert!(seen.try_recv().is_err());

        let held = [("demo".to_owned(), BTreeSet::from(["lxapp.json".into()]))].into();
        let mut dirty = BTreeSet::new();
        let roots = [root];
        let mut save_base = |text: &str| {
            std::fs::write(&base, text).unwrap();
            assert!(is_lxapp_theme(&roots[0].path, &base));
            let saved = BTreeSet::from(["demo".to_owned()]);
            push_themes(&state, &roots, saved, &held, &mut dirty);
            dirty.contains("demo")
        };
        assert!(!save_base("{ "), "still broken, so it still waits");
        assert!(save_base(r##"{ "accent": "#b6461c" }"##));
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme demo #b6461c");
    }

    #[test]
    fn a_theme_saved_while_the_app_was_away_reaches_it_on_reconnect() {
        let project = host_project();
        let (state, root) = themed(project.path());
        save_theme(&root, r##"{ "accent": "#0f766e" }"##);
        state.reload_theme("demo", &root.path);
        let themes = project.path().join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(themes.join("host.json"), r##"{ "accent": "#1d4ed8" }"##).unwrap();
        state.reload_host_theme();

        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);
        state.catch_up_current();
        // The restart in place hands the open pages the theme their bundle has.
        assert_eq!(
            [seen.try_recv().unwrap(), seen.try_recv().unwrap()],
            ["lxapp.page.theme host #1d4ed8", "lxapp.restart demo"]
        );
        assert_eq!(served_theme(&state).as_deref(), Some("#0f766e"));
        // Back from the background with nothing missed.
        state.catch_up_current();
        assert!(seen.try_recv().is_err());
        // An app started again was built before the host's theme was saved.
        state.push_host_theme();
        assert_eq!(seen.try_recv().unwrap(), "lxapp.page.theme host #1d4ed8");
    }

    #[test]
    fn a_reload_a_test_run_deferred_is_not_skipped_when_it_ends() {
        let project = host_project();
        let state = Arc::new(session(project.path(), "aaaaaa"));
        publish_host(&state);
        let (seen, tx) = restarting_runtime(&state);
        state.claim_runtime_sender(tx);

        state.pause_watch(pause("lease", 60_000, None));
        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert_eq!(
            state.reload_rebuilt("demo").unwrap().unwrap(),
            super::RestartOutcome::Deferred
        );
        state.resume_watch("lease");
        // The watcher builds it again once the run ends; that build is what the app lacks.
        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert_eq!(
            state.reload_rebuilt("demo").unwrap().unwrap(),
            super::RestartOutcome::Restarted
        );
        assert_eq!(seen.try_recv().unwrap(), "lxapp.restart demo");
    }

    #[test]
    fn a_session_starts_from_a_copy_of_the_embed_build_and_publishes_its_rebuilds() {
        let project = host_project();
        let state = session(project.path(), "aaaaaa");
        publish_host(&state);
        let first = manifest(&state, "demo");
        assert_eq!(
            get(&state, "/__lingxia/dev/lxapp/demo/files/pages/index.js"),
            b"embedded build"
        );

        build(&state, "demo", &[("pages/index.js", "rebuilt")]);
        assert_ne!(manifest(&state, "demo").dist_hash, first.dist_hash);
        assert_eq!(
            std::fs::read(project.path().join("lxapp/dist/pages/index.js")).unwrap(),
            b"embedded build",
            "a session never writes dist"
        );
        assert!(!project.path().join(".lingxia/dev/lxapp").exists());
    }

    #[test]
    fn a_debug_and_a_release_host_session_publish_their_own_embed_builds() {
        let project = host_project();
        let debug = session(project.path(), "aaaaaa");
        let release = session(project.path(), "bbbbbb");
        // What the embed build writes for each session: its own directory, not `lxapp/dist`.
        for (state, body) in [(&debug, "debug embed"), (&release, "release embed")] {
            let dir = state.build_dir("demo");
            std::fs::create_dir_all(dir.join("pages")).unwrap();
            std::fs::write(
                dir.join("lxapp.json"),
                r#"{"appId":"demo","version":"1.0.0","pages":{}}"#,
            )
            .unwrap();
            std::fs::write(dir.join("pages/index.js"), body).unwrap();
            publish_host(state);
        }
        assert_ne!(debug.build_dir("demo"), release.build_dir("demo"));
        let path = "/__lingxia/dev/lxapp/demo/files/pages/index.js";
        assert_eq!(get(&debug, path), b"debug embed");
        assert_eq!(get(&release, path), b"release embed");
        assert_eq!(
            std::fs::read(project.path().join("lxapp/dist/pages/index.js")).unwrap(),
            b"embedded build"
        );
    }

    #[test]
    fn an_attached_lxapp_builds_into_the_host_session_not_its_own_dist() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("host");
        let source = temp.path().join("kit");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&source).unwrap();
        let state = session(&project, "aaaaaa");
        state
            .insert_attached(AttachedLxapp {
                app_id: "kit".into(),
                source: source.clone(),
                release: false,
            })
            .unwrap();
        build(&state, "kit", &[("logic.js", "Page({ value: 1 })")]);
        let first = manifest(&state, "kit");
        build(&state, "kit", &[("logic.js", "Page({ value: 2 })")]);
        assert_ne!(first.dist_hash, manifest(&state, "kit").dist_hash);
        assert!(!source.join("dist").exists());

        state.detach_attached("kit");
        assert!(!state.build_dir("kit").exists());
    }

    /// Two instances of one project: one rebuilds while the other serves a page.
    #[test]
    fn two_sessions_of_one_project_never_serve_each_others_bytes() {
        let project = host_project();
        let (first, second) = (
            session(project.path(), "aaaaaa"),
            session(project.path(), "bbbbbb"),
        );
        publish_host(&first);
        publish_host(&second);
        let served = manifest(&first, "demo");
        let page =
            |state: &DevServerState| get(state, "/__lingxia/dev/lxapp/demo/files/pages/index.js");
        assert_eq!(page(&first), b"embedded build");

        // The other session rebuilds and publishes while this one serves.
        build(
            &second,
            "demo",
            &[("pages/index.js", "the second session's rebuild")],
        );
        assert_eq!(page(&second), b"the second session's rebuild");
        assert_eq!(manifest(&first, "demo"), served);
        assert_eq!(page(&first), b"embedded build");
        assert_eq!(
            archived(&first, "demo", &served.dist_hash, "pages/index.js").as_deref(),
            Some(&b"embedded build"[..])
        );

        // This session's own hot swap rewrites its build before it publishes again.
        std::fs::write(
            first.build_dir("demo").join("pages/index.js"),
            "a swap still compiling",
        )
        .unwrap();
        assert_eq!(
            page(&first),
            b"embedded build",
            "served from the published bytes"
        );
        let listed = served
            .files
            .iter()
            .find(|file| file.path == "pages/index.js")
            .unwrap();
        assert_eq!(
            get(
                &first,
                &format!("/__lingxia/dev/lxapp/demo/blob/{}", listed.hash)
            ),
            b"embedded build"
        );
        assert_eq!(page(&second), b"the second session's rebuild");
    }

    #[test]
    fn a_debug_and_a_release_session_of_one_lxapp_serve_their_own_builds() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path();
        std::fs::write(
            project.join("lxapp.json"),
            r#"{"appId":"solo","version":"1.0.0","pages":{}}"#,
        )
        .unwrap();
        let (debug, release) = (session(project, "aaaaaa"), session(project, "bbbbbb"));
        build(
            &debug,
            "solo",
            &[("logic.js", "debug build"), ("logic.js.map", "{}")],
        );
        build(&release, "solo", &[("logic.js", "release build")]);
        build(
            &debug,
            "solo",
            &[("logic.js", "debug rebuild"), ("logic.js.map", "{}")],
        );

        let paths = |state: &DevServerState| -> Vec<String> {
            manifest(state, "solo")
                .files
                .into_iter()
                .map(|file| file.path)
                .collect()
        };
        assert_eq!(paths(&debug), ["logic.js", "logic.js.map", "lxapp.json"]);
        assert_eq!(paths(&release), ["logic.js", "lxapp.json"]);
        assert_eq!(
            get(&debug, "/__lingxia/dev/lxapp/solo/files/logic.js"),
            b"debug rebuild"
        );
        assert_eq!(
            get(&release, "/__lingxia/dev/lxapp/solo/files/logic.js"),
            b"release build"
        );
        assert!(!project.join("dist").exists());
    }

    #[test]
    fn a_published_bundle_comes_as_one_archive_of_its_current_hash() {
        let project = host_project();
        let state = session(project.path(), "aaaaaa");
        publish_host(&state);
        let manifest = manifest(&state, "demo");
        let target = format!(
            "/__lingxia/dev/lxapp/demo/bundle/{}.tar.zst",
            manifest.dist_hash
        );
        let (content_type, body) = super::handle_dev_lxapp_http_request(&state, &target)
            .unwrap()
            .expect("archive");
        assert_eq!(content_type, "application/zstd");
        let mut decoder = zstd::stream::read::Decoder::new(body.as_slice()).unwrap();
        decoder
            .window_log_max(super::DEV_BUNDLE_WINDOW_LOG)
            .unwrap();
        let mut archive = tar::Archive::new(decoder);
        let mut entries: Vec<(String, Vec<u8>)> = archive
            .entries()
            .unwrap()
            .map(|entry| {
                let mut entry = entry.unwrap();
                let path = entry.path().unwrap().to_string_lossy().into_owned();
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
                (path, bytes)
            })
            .collect();
        entries.sort();
        let mut expected: Vec<String> = manifest
            .files
            .iter()
            .map(|file| file.path.clone())
            .collect();
        expected.sort();
        assert_eq!(
            entries
                .iter()
                .map(|(path, _)| path.clone())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(entries.contains(&("pages/index.js".to_string(), b"embedded build".to_vec())));
        // A stale hash is a 404: the client then reads the manifest again or falls back per file.
        assert!(
            super::handle_dev_lxapp_http_request(
                &state,
                "/__lingxia/dev/lxapp/demo/bundle/stale.tar.zst"
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn reload_builds_the_selected_lxapp_resource() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path();
        std::fs::write(
            project.join("lingxia.yaml"),
            "app:\n  projectName: demo-host\n  packageId: app.example.demohost\n  productName: Demo Host\n  productVersion: 1.0.0\n  platforms: [windows]\n  controlAppId: demo\nresources:\n  bundles:\n    - type: lxapp\n      appId: demo\n      path: home\n    - type: lxapp\n      appId: settings\n      path: settings\n",
        )
        .unwrap();

        assert_eq!(
            resolve_lxapp_dir(project, Some("settings")).unwrap(),
            project.join("settings")
        );
        assert_eq!(
            resolve_lxapp_dir(project, None).unwrap(),
            project.join("home")
        );
    }

    #[test]
    fn websocket_auth_uses_handshake_token() {
        let state = authenticated_state();

        assert!(state.authorizes(Some("secret")));
        assert!(!state.authorizes(None));
        assert!(!state.authorizes(Some("wrong")));
    }

    #[test]
    fn a_session_past_loopback_needs_a_token() {
        let lan: SocketAddr = "0.0.0.0:0".parse().unwrap();
        let local: SocketAddr = "127.0.0.1:0".parse().unwrap();
        assert!(session_token(None, lan).is_some_and(|token| !token.is_empty()));
        assert_eq!(session_token(None, local), None);
        assert_eq!(session_token(Some("t".into()), lan).as_deref(), Some("t"));
    }

    #[test]
    fn websocket_upgrade_captures_token_independently_of_hello() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let (mut websocket, handshake_token) = accept_websocket(stream).unwrap();
            let hello = read_wire_message(&mut websocket).unwrap();
            let DevSessionMessage::Hello {
                version,
                role,
                capabilities: peer_capabilities,
                ..
            } = hello
            else {
                panic!("expected hello");
            };
            assert_eq!(version, DEV_SESSION_PROTOCOL_VERSION);
            assert_eq!(role, DevSessionRole::Runtime);
            assert_eq!(peer_capabilities, [capabilities::REQUESTS]);
            authenticated_state().authorizes(handshake_token.as_deref())
        });

        let url = format!("ws://{addr}/?token=secret");
        let (mut websocket, _) = tungstenite::connect(&url).unwrap();
        send_wire_message(
            &mut websocket,
            &DevSessionMessage::Hello {
                version: DEV_SESSION_PROTOCOL_VERSION,
                role: DevSessionRole::Runtime,
                capabilities: vec![capabilities::REQUESTS.to_string()],
                build: None,
            },
        )
        .unwrap();

        assert!(server.join().unwrap());
    }

    #[test]
    fn slow_session_log_persistence_does_not_block_runtime_responses() {
        let state = Arc::new(authenticated_state());
        let (event_tx, event_rx) = mpsc::sync_channel(1);
        let (persistence_started_tx, persistence_started_rx) = mpsc::channel();
        let (release_persistence_tx, release_persistence_rx) = mpsc::channel();
        let (response_tx, response_rx) = mpsc::channel();
        state.register_pending_result("poll".to_string(), response_tx);

        thread::scope(|scope| {
            let persistence = scope.spawn(move || {
                persist_runtime_events(event_rx, |_| {
                    persistence_started_tx.send(()).unwrap();
                    release_persistence_rx.recv().unwrap();
                    Ok(())
                })
            });
            let mut dropped_event_batch_warning = false;
            route_runtime_message(
                DevSessionMessage::EventBatch { events: Vec::new() },
                &current_link(&state),
                &state,
                &event_tx,
                &mut dropped_event_batch_warning,
            )
            .unwrap();
            persistence_started_rx
                .recv_timeout(Duration::from_secs(1))
                .unwrap();

            route_runtime_message(
                DevSessionMessage::success("poll".to_string(), None),
                &current_link(&state),
                &state,
                &event_tx,
                &mut dropped_event_batch_warning,
            )
            .unwrap();
            assert!(
                response_rx.recv_timeout(Duration::from_millis(100)).is_ok(),
                "runtime response waited for session log persistence"
            );

            release_persistence_tx.send(()).unwrap();
            drop(event_tx);
            persistence.join().unwrap().unwrap();
        });
    }

    #[test]
    fn dev_port_is_stable_and_in_range() {
        let port = dev_port("com.example.app", "android");
        assert_eq!(port, dev_port("com.example.app", "android"));
        assert!((39_000..40_000).contains(&port));
    }

    #[test]
    fn dev_port_distinguishes_platforms() {
        assert_ne!(
            dev_port("com.example.app", "android"),
            dev_port("com.example.app", "ios")
        );
    }
}

#[cfg(test)]
mod large_frame_tests {
    #[test]
    fn accepts_runtime_artifact_frames_above_tungstenite_default() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let bytes = 17 * 1024 * 1024;
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let (mut socket, _) = super::accept_websocket(stream).unwrap();
            super::admit(&mut socket).unwrap();
            assert_eq!(socket.read().unwrap().to_text().unwrap().len(), bytes);
        });
        let (mut socket, _) = tungstenite::connect(format!("ws://{address}")).unwrap();
        socket
            .send(tungstenite::Message::Text("a".repeat(bytes).into()))
            .unwrap();
        server.join().unwrap();
    }

    #[test]
    fn a_peer_not_yet_admitted_may_not_send_a_large_frame() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let (mut socket, _) = super::accept_websocket(stream).unwrap();
            assert!(socket.read().is_err());
        });
        let (mut socket, _) = tungstenite::connect(format!("ws://{address}")).unwrap();
        let _ = socket.send(tungstenite::Message::Text(
            "a".repeat(super::PRE_AUTH_MAX_MESSAGE_BYTES + 1).into(),
        ));
        server.join().unwrap();
    }
}
