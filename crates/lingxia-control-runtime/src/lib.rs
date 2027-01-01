//! Shared control dispatch and transports for LingXia apps.
//!
//! Host libraries decide how this service is installed into their own
//! `HostAddon`; this crate only exposes the service entry points.
//!
//! Two transports reach the same methods. The `dev-bridge` feature dials a
//! `lingxia dev` session over a websocket; the `local-control` feature listens
//! on a local IPC endpoint so a shipped product can offer a command line to
//! its own integrations. Both funnel through [`dispatch`], and a host enables only
//! what it ships.

mod app;
#[cfg(all(
    feature = "dev-bridge",
    any(target_os = "android", target_env = "ohos")
))]
mod app_state;
mod app_window;
#[cfg(feature = "dev-bridge")]
mod bridge;
#[cfg(all(feature = "dev-bridge", feature = "test-runtime"))]
mod bridge_upstream;
mod browser;
#[cfg(feature = "browser")]
mod browser_page;
#[cfg(feature = "computer-use")]
mod desktop;
#[cfg(feature = "devtool")]
mod devtool;
mod extra;
#[cfg(feature = "local-control")]
pub mod local_control;
#[cfg(feature = "devtool")]
mod lxapp;
#[cfg(feature = "devtool")]
mod lxapp_nav;
#[cfg(feature = "devtool")]
mod lxapp_page;
#[cfg(feature = "dev-bridge")]
pub mod pairing;
// Pairing's native bridge exists only where a phone host calls it.
#[cfg(all(
    feature = "dev-bridge",
    any(
        target_vendor = "apple",
        target_os = "android",
        all(target_os = "linux", target_env = "ohos")
    )
))]
mod pairing_ffi;
#[cfg(feature = "devtool")]
mod runner;
#[cfg(feature = "test-runtime")]
mod session_network;
#[cfg(feature = "test-runtime")]
mod session_profile;
#[cfg(feature = "test-runtime")]
mod session_sensors;
#[cfg(feature = "test-runtime")]
mod session_system;
#[cfg(feature = "test-runtime")]
mod session_test;
mod util;

#[cfg(feature = "dev-bridge")]
pub use bridge::start_dev_session_bridge_from_env;

/// The Runner has no sensors: give its pages those of a phone that lies flat until posed.
/// Call it from `HostAddon::before_init`, as the hardware is looked for once at startup.
#[cfg(feature = "test-runtime")]
pub fn stand_for_phone() {
    lingxia_platform::sensors::simulate::stand_for_phone();
}

/// Start background telemetry capture for the Runner Inspector (logs, View
/// fetches, and live Logic network traffic). Idempotent; safe to call at
/// Runner startup before any Inspector window is opened.
#[cfg(feature = "devtool")]
pub fn start_runner_inspector() {
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows"
    ))]
    {
        lingxia::inspector::start();
        #[cfg(feature = "test-runtime")]
        lingxia_network_dev::observer::set_inspector_tap(Some(std::sync::Arc::new(|event| {
            lingxia::inspector::ingest_network_event(event);
        })));
        #[cfg(feature = "test-runtime")]
        lingxia::inspector::set_mock_client(std::sync::Arc::new(session_mock));
    }
}

/// Ask the dev session this host runs in. Without one nothing is sent.
#[cfg(all(
    feature = "devtool",
    feature = "test-runtime",
    any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows"
    )
))]
fn session_mock(
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, ControlError> {
    let Some(upstream) = lingxia_network_dev::companion::upstream() else {
        return Err(ControlError {
            code: methods::session::companion::NOT_SENT.into(),
            message: "this host has no dev session connection".into(),
            data: None,
        });
    };
    let answer = util::run_async(async { Ok::<_, String>(upstream(method, params).await) })
        .map_err(|message| ControlError {
            code: "internal".into(),
            message,
            data: None,
        })?;
    answer.map_err(|error| ControlError {
        code: error.code,
        message: error.message,
        data: error.data,
    })
}

/// What this build's features turn on: the `lingxia dev` session bridge, the product's
/// local control endpoint, or nothing. `lingxia::host!` calls it in every host.
pub fn install_host_services() {
    #[cfg(feature = "dev-bridge")]
    lingxia::register_host_addon(Box::new(DevSession));
    #[cfg(feature = "local-control")]
    lingxia::register_host_addon(Box::new(LocalControl));
}

#[cfg(feature = "dev-bridge")]
struct DevSession;

#[cfg(feature = "dev-bridge")]
impl lingxia::HostAddon for DevSession {
    fn start_services(&self) {
        start_dev_session_bridge_from_env();
    }
}

#[cfg(feature = "local-control")]
struct LocalControl;

#[cfg(feature = "local-control")]
impl lingxia::HostAddon for LocalControl {
    fn start_services(&self) {
        if let Err(error) = local_control::install(lingxia::__local_control_at_launch()) {
            log::warn!("local control unavailable: {error}");
        }
    }
}

pub use extra::register_control_namespace;
pub use lingxia_control_protocol::{
    ControlError, ControlRequest, ControlResponse, dev_session, methods,
};

/// Answer one request. Transport-free on purpose: the same methods serve the
/// development websocket and the product's local control socket, and a second
/// copy of this chain would drift the moment a namespace is added to one.
pub fn dispatch(request: ControlRequest) -> ControlResponse {
    let ControlRequest { id, method, params } = request;
    #[cfg(feature = "test-runtime")]
    if let Some(response) =
        session_test::handle_session_test_command(id.clone(), &method, params.clone())
    {
        return response;
    }

    #[cfg(feature = "test-runtime")]
    if method.starts_with("session.network.") {
        return command_result(id, session_network::handle(&method, params));
    }

    #[cfg(feature = "test-runtime")]
    if method.starts_with("session.sensors.") {
        return command_result(id, session_sensors::handle(&method, params));
    }

    #[cfg(feature = "test-runtime")]
    if method.starts_with("session.system.") {
        return command_result(id, session_system::handle(&method, params));
    }

    #[cfg(feature = "computer-use")]
    if let Some(response) = desktop::handle(id.clone(), &method, params.clone()) {
        return response;
    }

    if let Some(result) = app::handle_app_command(&method, params.clone()) {
        return command_result(id, result);
    }
    if let Some(result) = browser::handle_typed_browser_command(&method, params.clone()) {
        return typed_result(id, result);
    }
    if let Some(result) = browser::handle_browser_command(&method, params.clone()) {
        return command_result(id, result);
    }
    #[cfg(feature = "devtool")]
    if let Some(result) = devtool_command(&method, params.clone()) {
        return command_result(id, result);
    }
    if let Some(result) = extra::handle(&method, params.clone()) {
        return command_result(id, result);
    }
    match method.as_str() {
        methods::ECHO => ControlResponse::success(id, params),
        other => ControlResponse::error(id, "unknown_method", format!("unknown method: {other}")),
    }
}

/// The lxapp, page, navigation and simulated-device methods: development hosts only.
#[cfg(feature = "devtool")]
fn devtool_command(
    method: &str,
    params: Option<serde_json::Value>,
) -> Option<Result<Option<serde_json::Value>, String>> {
    lxapp_nav::handle_lxapp_nav_command(method, params.clone())
        .or_else(|| lxapp_page::handle_lxapp_page_command(method, params.clone()))
        .or_else(|| runner::handle_runner_command(method, params.clone()))
        .or_else(|| lxapp::handle_lxapp_command(method, params))
}

/// Parse one request line and answer it. The control socket's entry into the
/// handler chain.
#[cfg(feature = "local-control")]
pub(crate) fn dispatch_line(line: &str) -> ControlResponse {
    local_control::reply_with(line, dispatch)
}

fn command_result(
    command_id: String,
    result: Result<Option<serde_json::Value>, String>,
) -> ControlResponse {
    match result {
        Ok(data) => ControlResponse::success(command_id, data),
        Err(error) => {
            let (code, message) = tagged_handler_error(&error);
            ControlResponse::error(command_id, code, message)
        }
    }
}

fn typed_result(
    command_id: String,
    result: Result<Option<serde_json::Value>, ControlError>,
) -> ControlResponse {
    match result {
        Ok(data) => ControlResponse::success(command_id, data),
        Err(error) => ControlResponse {
            id: command_id,
            result: None,
            error: Some(error),
        },
    }
}

/// Handlers may prefix `Err` with `(slug): ` using the same slugs the CLI
/// already branches on (`usage`, `not_found`, `permission`, …). Untagged
/// strings stay `request_failed` so built-in prose errors do not change.
fn tagged_handler_error(error: &str) -> (&'static str, String) {
    const TAGS: &[&str] = &[
        "usage",
        "not_found",
        "not_open",
        "ambiguous",
        "timeout",
        "permission",
        "unsupported",
        "unavailable",
        "stale",
        "failed",
    ];
    for tag in TAGS {
        let prefix = format!("({tag}): ");
        if let Some(rest) = error.strip_prefix(&prefix) {
            return (*tag, rest.to_string());
        }
    }
    ("request_failed", error.to_string())
}
