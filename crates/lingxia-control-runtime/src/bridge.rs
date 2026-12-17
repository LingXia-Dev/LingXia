//! The development websocket bridge.
//!
//! Only development hosts carry this: it dials the `lingxia dev` session over
//! TCP and streams logs at it. A shipped product that wants automation uses
//! [`crate::local_control`] instead, which reaches the same [`crate::dispatch`]
//! without any of the network stack below.

use lingxia_control_protocol::dev_pairing::{
    cli_id_from_key_b64, compute_auth_proof, decrypt_bootstrap_device_token, random_nonce,
    verify_auth_challenge,
};
use lingxia_control_protocol::dev_session::{
    AuthMode, DEV_SESSION_PROTOCOL_VERSION, DevSessionEvent, DevSessionLog, DevSessionLogLevel,
    DevSessionMessage, DevSessionRole, PeerBuild, ViewWire, capabilities, dev_port,
};
use lingxia_control_protocol::{ControlRequest, ControlResponse};
use lingxia_host_config::{DevPairingConfig, DevPairingStatus};
use lingxia_log::{AttachedLogStream, LogLevel, LogMessage, LogTag, attach_log_stream_default};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::protocol::Message;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, WebSocket};

use crate::dispatch;

const DEV_WS_URL_ENV: &str = "LINGXIA_DEV_WS_URL";
const RUNNER_DISPLAY_LANGUAGE_ENV: &str = "LINGXIA_RUNNER_DISPLAY_LANGUAGE";
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
/// How long the bridge waits for a request's answer before moving on, so a
/// quick one answers on the turn it arrived, as when it ran inline.
const QUICK_ANSWER: Duration = Duration::from_millis(150);
const SESSION_STALE_AFTER: Duration = Duration::from_secs(15);

/// Holds this websocket session's display-language override: the launch
/// environment's, or a later `runner.set`. Dropping it clears either.
struct RunnerDisplayLanguageLease;

impl RunnerDisplayLanguageLease {
    fn acquire() -> Self {
        if let Some(value) = std::env::var(RUNNER_DISPLAY_LANGUAGE_ENV)
            .ok()
            .filter(|value| !value.trim().is_empty())
        {
            match value.parse::<lxapp::DisplayLanguagePreference>() {
                Ok(preference) => crate::runner::set_session_language(preference),
                Err(error) => log::warn!("Ignoring invalid Runner display language: {error}"),
            }
        }
        Self
    }
}

impl Drop for RunnerDisplayLanguageLease {
    fn drop(&mut self) {
        crate::runner::clear_session_language();
    }
}

pub fn start_dev_session_bridge_from_env() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }

    if let Some(ws_url) = dev_ws_url() {
        // Desktop / Runner / simulator loopback path (no pairing).
        lxapp::keep_responsive_for_development();
        #[cfg(feature = "browser")]
        lingxia_browser::page::set_input_file_policy(|_| true);
        #[cfg(feature = "test-runtime")]
        lingxia_network_dev::dev::session_starting();
        thread::spawn(move || run_dev_bridge(ws_url));
        return;
    }

    if let Some(pairing_cfg) = lingxia_host_config::app_config().and_then(|c| c.dev_pairing.clone())
    {
        if let Ok(tok) = std::env::var("LX_DEV_BOOTSTRAP") {
            crate::pairing::inject_usb_bootstrap(tok);
        }
        lxapp::keep_responsive_for_development();
        #[cfg(feature = "browser")]
        lingxia_browser::page::set_input_file_policy(|_| true);
        let state = crate::pairing::load_state();
        let has_creds = crate::pairing::has_credentials(&pairing_cfg, &state);
        crate::pairing::update_status(if has_creds {
            DevPairingStatus::Disconnected
        } else {
            DevPairingStatus::Unpaired
        });
        #[cfg(feature = "test-runtime")]
        if has_creds {
            lingxia_network_dev::dev::session_starting();
        }
        thread::spawn(move || run_pairing_bridge(pairing_cfg));
        return;
    }

    log::info!("Devtool bridge disabled because no dev websocket URL or pairing config is present");
}

/// What this runtime declares in its hello.
fn runtime_capabilities() -> Vec<String> {
    let mut declared = vec![
        capabilities::REQUESTS.to_string(),
        capabilities::LOG_EVENTS.to_string(),
    ];
    // Shown answers need the presenter only `test-runtime` registers.
    if cfg!(feature = "test-runtime") {
        declared.push(capabilities::SYSTEM_DIALOGS_SHOWN.to_string());
    }
    declared
}

fn dev_ws_url() -> Option<String> {
    std::env::var(DEV_WS_URL_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            lingxia_host_config::app_config()
                .and_then(|config| config.dev_ws_url.as_deref())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
        })
}

/// Connect with explicit TCP + handshake timeouts. A plain `connect` blocks
/// forever when a stale port-forward listener accepts the socket but the far
/// side is gone — the bridge then never retries.
pub(crate) fn connect_with_timeout(
    ws_url: &str,
) -> Result<WebSocket<MaybeTlsStream<std::net::TcpStream>>, WsError> {
    let stream =
        lingxia::dev::connect_dev_server(ws_url, Duration::from_secs(5)).map_err(WsError::Io)?;
    prevent_sigpipe(&stream).map_err(WsError::Io)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(WsError::Io)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(WsError::Io)?;
    let (websocket, _) =
        tungstenite::client(ws_url, MaybeTlsStream::Plain(stream)).map_err(|err| match err {
            tungstenite::HandshakeError::Failure(err) => err,
            // A read timeout during the handshake surfaces as Interrupted —
            // exactly the stale-tunnel case this timeout exists to catch.
            tungstenite::HandshakeError::Interrupted(_) => WsError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "websocket handshake timed out",
            )),
        })?;
    Ok(websocket)
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
fn prevent_sigpipe(stream: &std::net::TcpStream) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;

    let enabled: libc::c_int = 1;
    // Rust is linked as a static library into Apple hosts, so its executable
    // startup cannot install the usual SIGPIPE disposition. Keep a stale dev
    // websocket write local to this connection instead of terminating the app.
    let result = unsafe {
        libc::setsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_NOSIGPIPE,
            std::ptr::from_ref(&enabled).cast(),
            std::mem::size_of_val(&enabled) as libc::socklen_t,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(any(target_os = "ios", target_os = "macos")))]
fn prevent_sigpipe(_stream: &std::net::TcpStream) -> std::io::Result<()> {
    Ok(())
}

fn run_dev_bridge(ws_url: String) {
    let mut connect_failures = 0u32;
    loop {
        match connect_with_timeout(ws_url.as_str()) {
            Ok(mut websocket) => {
                #[cfg(feature = "test-runtime")]
                lingxia_network_dev::dev::server_connected();
                if connect_failures > 0 {
                    log::info!(
                        "Connected devtool websocket after {} failed attempts",
                        connect_failures
                    );
                }
                connect_failures = 0;
                if let Err(err) = send_wire_message(
                    &mut websocket,
                    &DevSessionMessage::Hello {
                        version: DEV_SESSION_PROTOCOL_VERSION,
                        role: DevSessionRole::Runtime,
                        capabilities: runtime_capabilities(),
                        build: Some(PeerBuild::current(lingxia::dev::view_wire().map(
                            |(view_abi, contract)| ViewWire {
                                view_abi,
                                contract: contract.to_string(),
                            },
                        ))),
                    },
                ) {
                    #[cfg(feature = "test-runtime")]
                    crate::session_network::session_ended();
                    log::warn!("Failed to send devtool hello: {}", err);
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }

                lingxia::dev::dev_session_connected();

                // The override belongs to this concrete websocket session.
                // Dropping this lease clears normal disconnects, failed setup,
                // crashes of the peer, and every reconnect attempt.
                let _display_language_lease = RunnerDisplayLanguageLease::acquire();

                configure_read_timeout(&mut websocket);

                let attached = match attach_log_stream_default() {
                    Ok(attached) => attached,
                    Err(err) => {
                        log::warn!("Failed to attach devtool log stream: {}", err);
                        #[cfg(feature = "test-runtime")]
                        crate::session_network::session_ended();
                        drop(_display_language_lease);
                        thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                };

                #[cfg(feature = "test-runtime")]
                let outbox = {
                    crate::bridge_upstream::install();
                    Some(crate::bridge_upstream::attach())
                };
                #[cfg(not(feature = "test-runtime"))]
                let outbox = None;
                let result = bridge_loop(&mut websocket, attached, outbox.as_ref());
                #[cfg(feature = "test-runtime")]
                crate::bridge_upstream::detach();
                if let Err(err) = result {
                    log::warn!("Devtool bridge disconnected: {}", err);
                }
                // A dev network scenario belongs to the session that set it.
                #[cfg(feature = "test-runtime")]
                crate::session_network::session_ended();
            }
            Err(err) => {
                #[cfg(feature = "test-runtime")]
                crate::session_network::session_ended();
                connect_failures = connect_failures.saturating_add(1);
                log_connect_failure(connect_failures, &err);
            }
        }

        thread::sleep(reconnect_delay(connect_failures));
    }
}

struct DialCandidate {
    host_port: String,
    mode: AuthMode,
    expected_cli_id: Option<String>,
    expected_cli_key: Option<String>,
    token: String,
    is_usb_bootstrap: bool,
    is_prepaired_bootstrap: bool,
}

fn build_pairing_candidates(
    cfg: &DevPairingConfig,
    state: &crate::pairing::StoredPairingState,
) -> Vec<DialCandidate> {
    let mut candidates = Vec::new();
    let platform = crate::pairing::current_platform_name();
    let usb_port = match platform {
        "android" | "harmony" => cfg
            .host_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .map(|id| dev_port(id.trim(), platform)),
        _ => None,
    };
    let discovered = crate::pairing::discovered_clis();
    let env_hosts = crate::pairing::env_dev_hosts();

    // 1. USB-injected one-time bootstrap (Path B: adb reverse, hdc rport, or iOS devicectl env).
    // Its key is pinned like a paired CLI's, so a LAN peer cannot stand in for the CLI.
    if let Some(usb) = crate::pairing::peek_usb_bootstrap() {
        if let Some(port) = usb_port {
            candidates.push(DialCandidate {
                host_port: format!("127.0.0.1:{port}"),
                mode: AuthMode::Bootstrap,
                expected_cli_id: Some(usb.cli_id.clone()),
                expected_cli_key: Some(usb.cli_key.clone()),
                token: usb.token.clone(),
                is_usb_bootstrap: true,
                is_prepaired_bootstrap: false,
            });
        }
        for host in &env_hosts {
            candidates.push(DialCandidate {
                host_port: host.clone(),
                mode: AuthMode::Bootstrap,
                expected_cli_id: Some(usb.cli_id.clone()),
                expected_cli_key: Some(usb.cli_key.clone()),
                token: usb.token.clone(),
                is_usb_bootstrap: true,
                is_prepaired_bootstrap: false,
            });
        }
        for svc in discovered.iter().filter(|s| s.cli_id == usb.cli_id) {
            for addr in &svc.addrs {
                candidates.push(DialCandidate {
                    host_port: crate::pairing::format_host_port(addr, svc.port),
                    mode: AuthMode::Bootstrap,
                    expected_cli_id: Some(usb.cli_id.clone()),
                    expected_cli_key: Some(usb.cli_key.clone()),
                    token: usb.token.clone(),
                    is_usb_bootstrap: true,
                    is_prepaired_bootstrap: false,
                });
            }
        }
    }

    // 2. Paired CLIs (USB reverse -> mDNS discovered -> last_addr -> LINGXIA_DEV_HOST).
    for cli in &state.paired_clis {
        if let Some(port) = usb_port {
            candidates.push(DialCandidate {
                host_port: format!("127.0.0.1:{port}"),
                mode: AuthMode::DeviceToken,
                expected_cli_id: Some(cli.cli_id.clone()),
                expected_cli_key: Some(cli.cli_key.clone()),
                token: cli.device_token.clone(),
                is_usb_bootstrap: false,
                is_prepaired_bootstrap: false,
            });
        }
        for svc in discovered.iter().filter(|s| s.cli_id == cli.cli_id) {
            for addr in &svc.addrs {
                candidates.push(DialCandidate {
                    host_port: crate::pairing::format_host_port(addr, svc.port),
                    mode: AuthMode::DeviceToken,
                    expected_cli_id: Some(cli.cli_id.clone()),
                    expected_cli_key: Some(cli.cli_key.clone()),
                    token: cli.device_token.clone(),
                    is_usb_bootstrap: false,
                    is_prepaired_bootstrap: false,
                });
            }
        }
        if let Some(last_addr) = cli.last_addr.as_deref().filter(|a| !a.trim().is_empty()) {
            candidates.push(DialCandidate {
                host_port: last_addr.trim().to_string(),
                mode: AuthMode::DeviceToken,
                expected_cli_id: Some(cli.cli_id.clone()),
                expected_cli_key: Some(cli.cli_key.clone()),
                token: cli.device_token.clone(),
                is_usb_bootstrap: false,
                is_prepaired_bootstrap: false,
            });
        }
        for host in &env_hosts {
            candidates.push(DialCandidate {
                host_port: host.clone(),
                mode: AuthMode::DeviceToken,
                expected_cli_id: Some(cli.cli_id.clone()),
                expected_cli_key: Some(cli.cli_key.clone()),
                token: cli.device_token.clone(),
                is_usb_bootstrap: false,
                is_prepaired_bootstrap: false,
            });
        }
    }

    // 3. Unconsumed Path A pre-paired bootstrap from app.json.
    if cfg.has_prepaired_bootstrap()
        && let (Some(cli_id), Some(cli_key), Some(bootstrap)) = (
            cfg.cli_id.as_deref(),
            cfg.cli_key.as_deref(),
            cfg.bootstrap.as_deref(),
        )
        && !state.consumed_bootstraps.iter().any(|c| c == bootstrap)
    {
        if let Some(port) = usb_port {
            candidates.push(DialCandidate {
                host_port: format!("127.0.0.1:{port}"),
                mode: AuthMode::Bootstrap,
                expected_cli_id: Some(cli_id.to_string()),
                expected_cli_key: Some(cli_key.to_string()),
                token: bootstrap.to_string(),
                is_usb_bootstrap: false,
                is_prepaired_bootstrap: true,
            });
        }
        for svc in discovered.iter().filter(|s| s.cli_id == cli_id) {
            for addr in &svc.addrs {
                candidates.push(DialCandidate {
                    host_port: crate::pairing::format_host_port(addr, svc.port),
                    mode: AuthMode::Bootstrap,
                    expected_cli_id: Some(cli_id.to_string()),
                    expected_cli_key: Some(cli_key.to_string()),
                    token: bootstrap.to_string(),
                    is_usb_bootstrap: false,
                    is_prepaired_bootstrap: true,
                });
            }
        }
        for host in &env_hosts {
            candidates.push(DialCandidate {
                host_port: host.clone(),
                mode: AuthMode::Bootstrap,
                expected_cli_id: Some(cli_id.to_string()),
                expected_cli_key: Some(cli_key.to_string()),
                token: bootstrap.to_string(),
                is_usb_bootstrap: false,
                is_prepaired_bootstrap: true,
            });
        }
    }

    candidates
}

struct AuthenticatedPeer {
    cli_id: String,
    device_id: String,
    device_token: String,
    host_port: String,
}

fn perform_mutual_auth(
    websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    candidate: &DialCandidate,
    device_id: &str,
) -> Result<AuthenticatedPeer, String> {
    let client_nonce_b64 = random_nonce();
    send_wire_message(
        websocket,
        &DevSessionMessage::AuthInit {
            version: DEV_SESSION_PROTOCOL_VERSION,
            device_id: device_id.to_string(),
            device_name: crate::pairing::device_name(),
            platform: crate::pairing::current_platform_name().to_string(),
            client_nonce: client_nonce_b64.clone(),
            mode: candidate.mode,
            cli_id: candidate.expected_cli_id.clone(),
        },
    )?;

    let challenge = read_wire_message(websocket)?;
    let (cli_id, cli_key, server_nonce_b64, signature) = match challenge {
        DevSessionMessage::AuthChallenge {
            cli_id,
            cli_key,
            server_nonce,
            signature,
        } => (cli_id, cli_key, server_nonce, signature),
        // Not `revoked`: nothing has shown this peer is the CLI yet, and the CLI revokes
        // only after the challenge.
        DevSessionMessage::AuthResult {
            ok: false, error, ..
        } => {
            return Err(error.unwrap_or_else(|| "auth rejected before challenge".to_string()));
        }
        other => return Err(format!("unexpected auth message: {other:?}")),
    };

    // Verify CLI identity fingerprint and Ed25519 signature before proving our token.
    let derived_id = cli_id_from_key_b64(&cli_key)?;
    if derived_id != cli_id {
        return Err("CLI identity fingerprint mismatch".to_string());
    }
    if let Some(expected_id) = candidate.expected_cli_id.as_deref()
        && expected_id != cli_id
    {
        return Err(format!(
            "CLI identity mismatch (expected {expected_id}, got {cli_id})"
        ));
    }
    if let Some(expected_key) = candidate.expected_cli_key.as_deref()
        && expected_key != cli_key
    {
        return Err("CLI public key does not match paired identity".to_string());
    }

    verify_auth_challenge(
        &cli_key,
        client_nonce_b64.as_bytes(),
        server_nonce_b64.as_bytes(),
        device_id,
        &signature,
    )?;

    let proof = compute_auth_proof(
        &candidate.token,
        server_nonce_b64.as_bytes(),
        client_nonce_b64.as_bytes(),
        device_id,
    )?;
    send_wire_message(websocket, &DevSessionMessage::AuthProof { proof })?;

    let result = read_wire_message(websocket)?;
    let DevSessionMessage::AuthResult {
        ok,
        encrypted_device_token,
        aead_nonce,
        error,
        revoked,
    } = result
    else {
        return Err("unexpected message waiting for AuthResult".to_string());
    };

    if !ok {
        // Only from a CLI whose key this device already trusted: anyone may sign a challenge
        // with a key of their own, and a forged revoke would wipe the pairing.
        if revoked && candidate.expected_cli_key.is_some() {
            if candidate.is_prepaired_bootstrap {
                crate::pairing::mark_bootstrap_consumed(&candidate.token);
            } else if candidate.is_usb_bootstrap {
                crate::pairing::clear_usb_bootstrap();
            } else if let Some(cid) = candidate.expected_cli_id.as_deref() {
                let _ = crate::pairing::unpair_cli(cid);
            }
        }
        return Err(error.unwrap_or_else(|| "authentication rejected by CLI".to_string()));
    }

    let device_token = match candidate.mode {
        AuthMode::Bootstrap => {
            let ct = encrypted_device_token
                .ok_or_else(|| "CLI omitted rotated deviceToken on bootstrap auth".to_string())?;
            let nonce =
                aead_nonce.ok_or_else(|| "CLI omitted AEAD nonce on bootstrap auth".to_string())?;
            let rotated = decrypt_bootstrap_device_token(
                &candidate.token,
                server_nonce_b64.as_bytes(),
                client_nonce_b64.as_bytes(),
                &ct,
                &nonce,
            )?;
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let consumed = candidate
                .is_prepaired_bootstrap
                .then_some(candidate.token.as_str());
            if candidate.is_usb_bootstrap {
                crate::pairing::clear_usb_bootstrap();
            }
            crate::pairing::save_paired_cli(
                crate::pairing::PairedCli {
                    cli_id: cli_id.clone(),
                    cli_key,
                    device_token: rotated.clone(),
                    label: None,
                    last_addr: Some(candidate.host_port.clone()),
                    paired_at_ms: now_ms,
                },
                consumed,
            );
            rotated
        }
        AuthMode::DeviceToken => {
            crate::pairing::update_last_addr(&cli_id, &candidate.host_port);
            candidate.token.clone()
        }
    };

    Ok(AuthenticatedPeer {
        cli_id,
        device_id: device_id.to_string(),
        device_token,
        host_port: candidate.host_port.clone(),
    })
}

/// Dial failures already logged: each (address, error kind) once until a connection succeeds.
#[derive(Default)]
struct DialFailures(std::collections::HashSet<(String, String)>);

impl DialFailures {
    fn first(&mut self, host_port: &str, err: &WsError) -> bool {
        self.0.insert((host_port.to_string(), dial_error_kind(err)))
    }
}

fn dial_error_kind(err: &WsError) -> String {
    match err {
        WsError::Io(io) => format!("io:{:?}", io.kind()),
        other => format!("ws:{:?}", std::mem::discriminant(other)),
    }
}

fn dial_failure_message(host_port: &str, err: &WsError, ios: bool) -> String {
    // iOS refuses LAN connections of an app without Local Network access as unreachable,
    // but so does a network the phone is not on.
    let hint =
        ios && matches!(err, WsError::Io(io) if io.kind() == std::io::ErrorKind::HostUnreachable);
    if hint {
        format!(
            "Dev pairing could not reach {host_port}: {err}; if local network access for this app is off, turn it on in Settings → Privacy & Security → Local Network"
        )
    } else {
        format!("Dev pairing could not reach {host_port}: {err}")
    }
}

fn run_pairing_bridge(cfg: DevPairingConfig) {
    let mut connect_failures = 0u32;
    let mut dial_failures = DialFailures::default();
    loop {
        let state = crate::pairing::load_state();
        let has_creds = crate::pairing::has_credentials(&cfg, &state);
        if !has_creds {
            crate::pairing::update_status(DevPairingStatus::Unpaired);
            crate::pairing::wait_for_bridge_wake(Duration::from_secs(5));
            continue;
        }
        crate::pairing::update_status(DevPairingStatus::Disconnected);

        let candidates = build_pairing_candidates(&cfg, &state);
        if candidates.is_empty() {
            crate::pairing::wait_for_bridge_wake(Duration::from_secs(2));
            continue;
        }

        let mut connected_any = false;
        for candidate in &candidates {
            let ws_url = format!("ws://{}/", candidate.host_port);
            let mut websocket = match connect_with_timeout(&ws_url) {
                Ok(ws) => ws,
                Err(err) => {
                    if dial_failures.first(&candidate.host_port, &err) {
                        log::warn!(
                            "{}",
                            dial_failure_message(
                                &candidate.host_port,
                                &err,
                                cfg!(target_os = "ios")
                            )
                        );
                    }
                    continue;
                }
            };

            let peer = match perform_mutual_auth(&mut websocket, candidate, &state.device_id) {
                Ok(peer) => peer,
                Err(err) => {
                    log::warn!(
                        "Dev pairing auth failed for {}: {}",
                        candidate.host_port,
                        err
                    );
                    crate::pairing::set_last_error(Some(err));
                    continue;
                }
            };

            connected_any = true;
            connect_failures = 0;
            dial_failures = DialFailures::default();
            crate::pairing::set_last_error(None);
            crate::pairing::update_status(DevPairingStatus::Connected);

            lingxia::dev::set_active_bundle_endpoint(Some(lingxia::dev::DevBundleEndpoint {
                base_url: format!("http://{}/__lingxia/dev", peer.host_port),
                auth: Some(lingxia::dev::DevBundleAuth {
                    device_id: peer.device_id,
                    device_token: peer.device_token,
                }),
            }));

            #[cfg(feature = "test-runtime")]
            lingxia_network_dev::dev::server_connected();

            if let Err(err) = send_wire_message(
                &mut websocket,
                &DevSessionMessage::Hello {
                    version: DEV_SESSION_PROTOCOL_VERSION,
                    role: DevSessionRole::Runtime,
                    capabilities: runtime_capabilities(),
                    build: Some(PeerBuild::current(lingxia::dev::view_wire().map(
                        |(view_abi, contract)| ViewWire {
                            view_abi,
                            contract: contract.to_string(),
                        },
                    ))),
                },
            ) {
                #[cfg(feature = "test-runtime")]
                crate::session_network::session_ended();
                log::warn!("Failed to send devtool hello after pairing auth: {err}");
                break;
            }

            log::info!(
                "Connected authenticated devtool bridge to CLI {} at {}",
                peer.cli_id,
                peer.host_port
            );
            lingxia::dev::dev_session_connected();
            let _display_language_lease = RunnerDisplayLanguageLease::acquire();
            configure_read_timeout(&mut websocket);

            let attached = match attach_log_stream_default() {
                Ok(attached) => attached,
                Err(err) => {
                    log::warn!("Failed to attach devtool log stream: {err}");
                    #[cfg(feature = "test-runtime")]
                    crate::session_network::session_ended();
                    drop(_display_language_lease);
                    break;
                }
            };

            #[cfg(feature = "test-runtime")]
            let outbox = {
                crate::bridge_upstream::install();
                Some(crate::bridge_upstream::attach())
            };
            #[cfg(not(feature = "test-runtime"))]
            let outbox = None;

            let result = bridge_loop(&mut websocket, attached, outbox.as_ref());
            #[cfg(feature = "test-runtime")]
            crate::bridge_upstream::detach();
            if let Err(err) = result {
                log::warn!("Authenticated devtool bridge disconnected: {err}");
            }
            #[cfg(feature = "test-runtime")]
            crate::session_network::session_ended();
            break;
        }

        if !connected_any {
            #[cfg(feature = "test-runtime")]
            crate::session_network::session_ended();
            connect_failures = connect_failures.saturating_add(1);
        }
        let next_state = crate::pairing::load_state();
        crate::pairing::update_status(if crate::pairing::has_credentials(&cfg, &next_state) {
            DevPairingStatus::Disconnected
        } else {
            DevPairingStatus::Unpaired
        });
        crate::pairing::wait_for_bridge_wake(reconnect_delay(connect_failures));
    }
}

fn reconnect_delay(connect_failures: u32) -> Duration {
    match connect_failures {
        0 => Duration::from_millis(500),
        1 => Duration::from_secs(1),
        2 => Duration::from_secs(2),
        _ => Duration::from_secs(5),
    }
}

fn log_connect_failure(attempt: u32, err: &WsError) {
    if attempt == 1 {
        log::warn!(
            "Failed to connect devtool websocket; retrying in background: {}",
            err
        );
    } else if attempt.is_multiple_of(12) {
        log::warn!(
            "Still unable to connect devtool websocket after {} attempts: {}",
            attempt,
            err
        );
    } else {
        log::debug!(
            "Failed to connect devtool websocket attempt {}: {}",
            attempt,
            err
        );
    }
}

fn bridge_loop(
    websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    attached: AttachedLogStream,
    outbox: Option<&std::sync::mpsc::Receiver<ControlRequest>>,
) -> Result<(), String> {
    let (recent, mut receiver) = attached.into_parts();
    let dispatcher = Dispatcher::start();
    #[cfg(any(target_os = "android", target_env = "ohos"))]
    let app_state = crate::app_state::attach();
    let mut last_received = Instant::now();
    let mut last_ping = Instant::now();
    // Skipped records are reported at most every few seconds: the report is itself a record.
    let mut skipped_total = 0u64;
    let mut last_lag_report = Instant::now();
    // `lingxia dev` reports a session ready only once its home is on screen.
    let mut presented_sent = false;
    for chunk in recent.chunks(128) {
        send_log_batch(websocket, chunk)?;
    }

    loop {
        let mut batch = Vec::new();
        // Drain what arrived during the last pause, so a burst does not overrun the channel.
        while batch.len() < 1024 {
            match receiver.try_recv() {
                Ok(message) => batch.push(message),
                Err(tokio::sync::broadcast::error::TryRecvError::Empty) => break,
                Err(tokio::sync::broadcast::error::TryRecvError::Lagged(skipped)) => {
                    skipped_total += skipped;
                    break;
                }
                Err(tokio::sync::broadcast::error::TryRecvError::Closed) => {
                    return Err("log stream closed".to_string());
                }
            }
        }

        for chunk in batch.chunks(128) {
            send_log_batch(websocket, chunk)?;
        }
        if skipped_total > 0 && last_lag_report.elapsed() >= Duration::from_secs(5) {
            log::warn!("Devtool log stream lagged and skipped {skipped_total} messages");
            skipped_total = 0;
            last_lag_report = Instant::now();
        }

        // The live network feed rides the same stream as logs, so lxdev
        // follows it from the session log without a command per update.
        #[cfg(feature = "test-runtime")]
        send_network_events(websocket)?;

        while let Some(response) = dispatcher.answered() {
            send_wire_message(websocket, &DevSessionMessage::Response(response))?;
        }

        if !presented_sent && lingxia_host_config::home_presented() {
            send_wire_message(
                websocket,
                &DevSessionMessage::EventBatch {
                    events: vec![DevSessionEvent::presented(unix_ms())],
                },
            )?;
            presented_sent = true;
        }

        #[cfg(any(target_os = "android", target_env = "ohos"))]
        while let Ok((foreground, sent)) = app_state.try_recv() {
            let event = DevSessionEvent::app_state(unix_ms(), foreground);
            send_wire_message(
                websocket,
                &DevSessionMessage::EventBatch {
                    events: vec![event],
                },
            )?;
            if let Some(sent) = sent {
                let _ = sent.send(());
            }
        }

        // Requests this runtime sends up (a run's companion calls).
        if let Some(outbox) = outbox {
            while let Ok(request) = outbox.try_recv() {
                send_wire_message(websocket, &DevSessionMessage::Request(request))?;
            }
            #[cfg(feature = "test-runtime")]
            crate::bridge_upstream::expire();
        }

        match websocket.read() {
            Ok(message) => {
                if let Some(wire) = parse_wire_message(message)?
                    && handle_incoming_message(&dispatcher, wire)
                {
                    dispatcher.settle(QUICK_ANSWER);
                    while let Some(response) = dispatcher.answered() {
                        send_wire_message(websocket, &DevSessionMessage::Response(response))?;
                    }
                }
                last_received = Instant::now();
            }
            Err(WsError::Io(err)) if is_retryable_read_error(&err) => {}
            Err(WsError::ConnectionClosed) | Err(WsError::AlreadyClosed) => {
                return Err("websocket closed".to_string());
            }
            Err(err) => return Err(err.to_string()),
        }

        if last_received.elapsed() >= SESSION_STALE_AFTER {
            return Err("devtool websocket heartbeat timed out".to_string());
        }
        if last_ping.elapsed() >= HEARTBEAT_INTERVAL {
            websocket
                .send(Message::Ping(Vec::new().into()))
                .map_err(|error| error.to_string())?;
            last_ping = Instant::now();
        }

        thread::sleep(Duration::from_millis(50));
    }
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn is_retryable_read_error(err: &std::io::Error) -> bool {
    if matches!(
        err.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    ) {
        return true;
    }

    // A timed socket read can surface as ERROR_IO_PENDING instead of
    // WouldBlock on Windows. The overlapped read is still healthy.
    #[cfg(windows)]
    if err.raw_os_error() == Some(997) {
        return true;
    }

    false
}

/// Runs requests off the bridge thread, one at a time in arrival order, so
/// a long one (an `eval` that awaits) does not hold logs, the live network
/// feed, companion replies and heartbeats behind it. The immediate ones
/// (`network::IMMEDIATE`, `test::IMMEDIATE`) are answered on the bridge thread, ahead of it.
struct Dispatcher {
    dispatch: fn(ControlRequest) -> ControlResponse,
    requests: Option<std::sync::mpsc::Sender<ControlRequest>>,
    answers: std::sync::mpsc::Receiver<ControlResponse>,
    /// Answers made on the bridge thread: immediate requests, and all of
    /// them when the worker could not start.
    inline: std::cell::RefCell<std::collections::VecDeque<ControlResponse>>,
}

impl Dispatcher {
    fn start() -> Self {
        Self::with(dispatch)
    }

    fn with(dispatch: fn(ControlRequest) -> ControlResponse) -> Self {
        let (requests, queue) = std::sync::mpsc::channel::<ControlRequest>();
        let (answer, answers) = std::sync::mpsc::channel();
        let worker = thread::Builder::new()
            .name("lx-dev-dispatch".into())
            .spawn(move || {
                for request in queue {
                    if answer.send(dispatch(request)).is_err() {
                        break;
                    }
                }
            });
        if let Err(err) = &worker {
            log::warn!("dev dispatch worker unavailable; dispatching inline: {err}");
        }
        Self {
            dispatch,
            requests: worker.is_ok().then_some(requests),
            answers,
            inline: Default::default(),
        }
    }

    fn submit(&self, request: ControlRequest) {
        use lingxia_control_protocol::methods::session::{network, test};
        let method = request.method.as_str();
        let immediate = network::IMMEDIATE.contains(&method) || test::IMMEDIATE.contains(&method);
        let request = match &self.requests {
            Some(_) if immediate => request,
            Some(requests) => match requests.send(request) {
                Ok(()) => return,
                Err(std::sync::mpsc::SendError(request)) => request,
            },
            None => request,
        };
        self.inline.borrow_mut().push_back((self.dispatch)(request));
    }

    /// Wait up to `timeout` for an answer, so a quick request's goes out on
    /// this turn; a slow one is sent on a later turn.
    fn settle(&self, timeout: Duration) {
        if !self.inline.borrow().is_empty() {
            return;
        }
        if let Ok(answer) = self.answers.recv_timeout(timeout) {
            self.inline.borrow_mut().push_back(answer);
        }
    }

    fn answered(&self) -> Option<ControlResponse> {
        self.inline
            .borrow_mut()
            .pop_front()
            .or_else(|| self.answers.try_recv().ok())
    }
}

/// `true` when it was a request, now with the dispatcher.
fn handle_incoming_message(dispatcher: &Dispatcher, message: DevSessionMessage) -> bool {
    match message {
        DevSessionMessage::Request(request) => {
            dispatcher.submit(request);
            true
        }
        #[cfg(feature = "test-runtime")]
        DevSessionMessage::Response(response) => {
            crate::bridge_upstream::resolve(response);
            false
        }
        _ => false,
    }
}

fn send_log_batch(
    websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    logs: &[LogMessage],
) -> Result<(), String> {
    send_wire_message(
        websocket,
        &DevSessionMessage::EventBatch {
            events: logs.iter().map(dev_session_log_event).collect(),
        },
    )
}

#[cfg(feature = "test-runtime")]
fn send_network_events(
    websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
) -> Result<(), String> {
    let events = lingxia_network_dev::dev::drain_live();
    if events.is_empty() {
        return Ok(());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    for chunk in events.chunks(128) {
        send_wire_message(
            websocket,
            &DevSessionMessage::EventBatch {
                events: chunk
                    .iter()
                    .map(|event| DevSessionEvent::network(now, event.clone()))
                    .collect(),
            },
        )?;
    }
    Ok(())
}

fn dev_session_log_event(value: &LogMessage) -> DevSessionEvent {
    DevSessionEvent::log(
        value.timestamp_ms,
        dev_session_log_origin(value.tag),
        DevSessionLog {
            level: dev_session_log_level(value.level),
            appid: value.appid.clone(),
            path: value.path.clone(),
            target: value.target.clone(),
            message: value.message.clone(),
            attributes: Default::default(),
        },
    )
    .expect("DevSessionLog must serialize")
}

fn dev_session_log_level(value: LogLevel) -> DevSessionLogLevel {
    match value {
        LogLevel::Verbose => DevSessionLogLevel::Verbose,
        LogLevel::Debug => DevSessionLogLevel::Debug,
        LogLevel::Info => DevSessionLogLevel::Info,
        LogLevel::Warn => DevSessionLogLevel::Warn,
        LogLevel::Error => DevSessionLogLevel::Error,
    }
}

fn dev_session_log_origin(value: LogTag) -> &'static str {
    match value {
        LogTag::Native => "native",
        LogTag::WebViewConsole => "lxview",
        LogTag::LxAppServiceConsole => "lxlogic",
        LogTag::BrowserConsole => "browser",
        LogTag::Automation => "automation",
    }
}

pub(crate) fn send_wire_message(
    websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    message: &DevSessionMessage,
) -> Result<(), String> {
    let text = serde_json::to_string(message).map_err(|err| err.to_string())?;
    websocket
        .send(Message::Text(text.into()))
        .map_err(|err| err.to_string())
}

pub(crate) fn read_wire_message(
    websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
) -> Result<DevSessionMessage, String> {
    loop {
        let frame = websocket.read().map_err(|err| err.to_string())?;
        if let Some(msg) = parse_wire_message(frame)? {
            return Ok(msg);
        }
    }
}

pub(crate) fn read_wire_message_cancellable(
    websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>,
    cancelled: &std::sync::atomic::AtomicBool,
    deadline: std::time::Instant,
) -> Result<DevSessionMessage, String> {
    if let MaybeTlsStream::Plain(stream) = websocket.get_ref() {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    }
    loop {
        if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        if std::time::Instant::now() >= deadline {
            return Err("pairing timed out".to_string());
        }
        match websocket.read() {
            Ok(frame) => {
                if let Some(msg) = parse_wire_message(frame)? {
                    return Ok(msg);
                }
            }
            Err(WsError::Io(err))
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(err) => return Err(err.to_string()),
        }
    }
}

fn parse_wire_message(message: Message) -> Result<Option<DevSessionMessage>, String> {
    match message {
        Message::Text(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|err| err.to_string()),
        Message::Ping(_) | Message::Pong(_) | Message::Close(_) | Message::Frame(_) => Ok(None),
        Message::Binary(_) => Err("binary websocket messages are not supported".to_string()),
    }
}

fn configure_read_timeout(websocket: &mut WebSocket<MaybeTlsStream<std::net::TcpStream>>) {
    if let MaybeTlsStream::Plain(stream) = websocket.get_mut() {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    }
}

#[cfg(test)]
mod tests {
    use super::{Dispatcher, WsError, dial_failure_message, is_retryable_read_error};
    use lingxia_control_protocol::{ControlRequest, ControlResponse};
    use std::time::Duration;

    fn unreachable() -> WsError {
        WsError::Io(std::io::Error::from(std::io::ErrorKind::HostUnreachable))
    }

    fn refused() -> WsError {
        WsError::Io(std::io::Error::from(std::io::ErrorKind::ConnectionRefused))
    }

    #[test]
    fn an_unreachable_lan_on_ios_points_at_local_network_access() {
        let ios = dial_failure_message("192.168.1.6:39714", &unreachable(), true);
        assert!(
            ios.contains("192.168.1.6:39714")
                && ios.contains("Settings → Privacy & Security → Local Network"),
            "{ios}"
        );
        assert!(
            !dial_failure_message("192.168.1.6:39714", &unreachable(), false)
                .contains("Local Network")
        );
        assert!(
            !dial_failure_message("192.168.1.6:39714", &refused(), true).contains("Local Network")
        );
    }

    fn request(id: &str, method: &str) -> ControlRequest {
        ControlRequest {
            id: id.into(),
            method: method.into(),
            params: None,
        }
    }

    /// Answers at once, except `slow`, which takes 400ms.
    fn stand_in(request: ControlRequest) -> ControlResponse {
        if request.method == "slow" {
            std::thread::sleep(Duration::from_millis(400));
        }
        ControlResponse::success(request.id, None)
    }

    fn ids(dispatcher: &Dispatcher) -> Vec<String> {
        std::iter::from_fn(|| dispatcher.answered())
            .map(|answer| answer.id)
            .collect()
    }

    #[test]
    fn a_quick_request_answers_on_the_turn_it_arrived() {
        let dispatcher = Dispatcher::with(stand_in);
        dispatcher.submit(request("a", "lxapp.info"));
        dispatcher.settle(Duration::from_secs(2));
        assert_eq!(ids(&dispatcher), ["a"]);
    }

    #[test]
    fn a_slow_request_does_not_hold_back_the_turn() {
        let dispatcher = Dispatcher::with(stand_in);
        dispatcher.submit(request("slow", "slow"));
        dispatcher.settle(Duration::from_millis(50));
        assert!(ids(&dispatcher).is_empty(), "the turn moved on");
        // Others queue behind it and answer in arrival order.
        dispatcher.submit(request("b", "lxapp.info"));
        let mut answered = Vec::new();
        while answered.len() < 2 {
            dispatcher.settle(Duration::from_secs(2));
            answered.extend(ids(&dispatcher));
        }
        assert_eq!(answered, ["slow", "b"]);
    }

    #[test]
    fn the_live_feed_is_answered_while_a_slow_request_runs() {
        use lingxia_control_protocol::methods::session::network;
        let dispatcher = Dispatcher::with(stand_in);
        dispatcher.submit(request("slow", "slow"));
        dispatcher.submit(request("watch", network::WATCH));
        assert_eq!(ids(&dispatcher), ["watch"]);
    }

    #[test]
    fn retries_nonblocking_socket_reads() {
        for kind in [std::io::ErrorKind::WouldBlock, std::io::ErrorKind::TimedOut] {
            assert!(is_retryable_read_error(&std::io::Error::from(kind)));
        }
        assert!(!is_retryable_read_error(&std::io::Error::from(
            std::io::ErrorKind::ConnectionReset
        )));
    }

    #[cfg(windows)]
    #[test]
    fn retries_pending_windows_overlapped_reads() {
        assert!(is_retryable_read_error(&std::io::Error::from_raw_os_error(
            997
        )));
    }
}
