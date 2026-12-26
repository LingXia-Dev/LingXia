use std::sync::Arc;

#[derive(serde::Deserialize)]
struct EchoInput {
    value: String,
}

#[derive(serde::Serialize)]
struct EchoOutput {
    value: String,
}

#[lingxia::native("facade.echo")]
fn facade_echo(_app: Arc<lingxia::LxApp>, input: EchoInput) -> lingxia::Result<EchoOutput> {
    Ok(EchoOutput { value: input.value })
}

#[lingxia::native("facade.syncEcho", sync)]
fn facade_sync_echo(input: EchoInput) -> lingxia::Result<EchoOutput> {
    Ok(EchoOutput { value: input.value })
}

#[lingxia::native("facade.ping")]
fn facade_ping(input: EchoInput) -> String {
    input.value
}

#[lingxia::native("facade.touch")]
async fn facade_touch() {}

#[lingxia::native("facade.scope")]
fn facade_scope(context: lingxia::host::HostInvocationContext) -> lingxia::Result<()> {
    let _ = context.caller();
    let scope = context.app_scope();
    let _ = scope.identity().app_id();
    let _ = scope.identity().session_id();
    let _ = scope.storage().user_data();
    let _ = scope.resource_grants();
    let _ = context.lxapp();
    Ok(())
}

#[derive(serde::Serialize)]
struct StreamEvent {
    value: u32,
}

#[lingxia::native("facade.stream", stream)]
async fn facade_stream(progress: lingxia::Progress<StreamEvent>) -> lingxia::Result<String> {
    progress.send(StreamEvent { value: 1 })?;
    Ok("done".to_string())
}

#[lingxia::native("facade.scopeStream", stream)]
fn facade_scope_stream(
    context: lingxia::host::HostInvocationContext,
    progress: lingxia::Progress<StreamEvent>,
    input: EchoInput,
) -> lingxia::Result<String> {
    if progress.is_canceled() {
        return Err(lingxia::Error::aborted("Canceled"));
    }
    Ok(format!(
        "{}:{}",
        context.app_scope().identity().app_id(),
        input.value
    ))
}

#[lingxia::native("facade.watch", watch)]
fn facade_watch(
    input: EchoInput,
) -> lingxia::Result<impl futures::Stream<Item = StreamEvent> + Send + 'static> {
    let value = input.value.len() as u32;
    Ok(futures::stream::iter([StreamEvent { value }]))
}

#[lingxia::native("facade.bareWatch", watch)]
fn facade_bare_watch() -> impl futures::Stream<Item = StreamEvent> + Send + 'static {
    futures::stream::empty()
}

#[lingxia::native("facade.asyncWatch", watch)]
async fn facade_async_watch(
    _app: Arc<lingxia::LxApp>,
) -> Result<impl futures::Stream<Item = StreamEvent> + Send + 'static, NotesError> {
    Ok(futures::stream::empty())
}

#[derive(serde::Deserialize)]
struct ChannelIn {
    value: String,
}

#[derive(serde::Serialize)]
struct ChannelOut {
    value: String,
}

#[lingxia::native("facade.channel", channel)]
async fn facade_channel(
    mut channel: lingxia::host::ChannelContext<ChannelIn, ChannelOut>,
) -> lingxia::Result<()> {
    while let Some(message) = channel.recv().await? {
        if let lingxia::host::ChannelMessage::Data(input) = message {
            channel.send(ChannelOut { value: input.value })?;
        }
    }
    Ok(())
}

#[lingxia::native("facade.scopeChannel", channel)]
async fn facade_scope_channel(
    context: lingxia::host::HostInvocationContext,
    mut channel: lingxia::host::ChannelContext<ChannelIn, ChannelOut>,
) -> lingxia::Result<()> {
    let _ = context.caller();
    while let Some(message) = channel.recv().await? {
        if let lingxia::host::ChannelMessage::Data(input) = message {
            channel.send(ChannelOut { value: input.value })?;
        }
    }
    Ok(())
}

#[lingxia::native("facade.control", audience = "control-app-only")]
fn facade_control() -> lingxia::Result<()> {
    Ok(())
}

#[lingxia::framework_native("facade.controlOrSurface", audience = "control-app-or-surface")]
fn facade_control_or_surface() -> lingxia::Result<()> {
    Ok(())
}

#[derive(Debug, thiserror::Error, serde::Serialize, lingxia::NativeError)]
#[serde(tag = "code", rename_all = "SCREAMING_SNAKE_CASE")]
enum NotesError {
    #[error("note {id} not found")]
    NotFound { id: i64 },
    #[error("notes are locked")]
    Locked,
    #[error(transparent)]
    #[serde(skip)]
    #[native_error(internal)]
    Io(#[from] std::io::Error),
}

#[lingxia::native("facade.appError")]
fn facade_app_error(id: i64) -> Result<(), NotesError> {
    Err(NotesError::NotFound { id })
}

#[lingxia::native("facade.anyhowError", stream)]
async fn facade_anyhow_error(_progress: lingxia::Progress<StreamEvent>) -> anyhow::Result<String> {
    anyhow::bail!("disk full")
}

/// The derive's helper attribute must not clash with an imported route macro.
mod imported_native {
    use lingxia::native;

    #[derive(Debug, thiserror::Error, serde::Serialize, lingxia::NativeError)]
    #[serde(tag = "code")]
    pub enum ImportedError {
        #[error("busy")]
        Busy,
        #[error(transparent)]
        #[serde(skip)]
        #[native_error(internal)]
        Io(#[from] std::io::Error),
    }

    #[native("facade.importedError")]
    pub fn facade_imported_error() -> Result<(), ImportedError> {
        Err(ImportedError::Busy)
    }
}

#[test]
fn native_error_sends_its_code_and_data_and_hides_internals() {
    let error = lingxia::Error::from(NotesError::NotFound { id: 7 });
    assert_eq!(
        serde_json::to_value(&error).unwrap(),
        serde_json::json!({ "code": "NOT_FOUND", "message": "note 7 not found", "data": { "id": 7 } })
    );
    assert_eq!(lingxia::Error::from(NotesError::Locked).code(), "LOCKED");
    let io = std::io::Error::other("disk full");
    let internal = lingxia::Error::from(NotesError::from(io));
    assert_eq!(
        (internal.code(), internal.message()),
        ("E_INTERNAL", "disk full")
    );
    assert!(std::error::Error::source(&internal).is_some());
}

/// The registry passes each route its name and audience.
fn registers(
    route: fn(
        &'static str,
        &'static str,
        lingxia::host::RouteAudience,
    ) -> lingxia::host::HostRegistrationEntry,
) {
    let _ = route(
        "facade",
        "route",
        lingxia::host::RouteAudience::AppSessionOnly,
    );
}

struct FacadeStore;

impl lingxia::FromLxApp for FacadeStore {
    async fn open(_app: &lingxia::LxApp) -> lingxia::Result<Self> {
        Ok(FacadeStore)
    }
}

#[derive(Default, lingxia::FromLxApp)]
struct FacadeCounter(std::sync::atomic::AtomicU32);

#[lingxia::native("facade.appState")]
async fn facade_app_state(
    _store: lingxia::LxAppState<FacadeStore>,
    counter: lingxia::LxAppState<FacadeCounter>,
) -> lingxia::Result<u32> {
    Ok(counter.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

#[test]
fn native_macro_accepts_lingxia_result_handlers() {
    registers(__lingxia_route_facade_app_error);
    registers(__lingxia_route_facade_anyhow_error);
    registers(imported_native::__lingxia_route_facade_imported_error);
    assert_eq!(
        lingxia::Error::from(imported_native::ImportedError::Busy).code(),
        "Busy"
    );
    registers(__lingxia_route_facade_echo);
    registers(__lingxia_route_facade_sync_echo);
    registers(__lingxia_route_facade_scope);
    registers(__lingxia_route_facade_stream);
    registers(__lingxia_route_facade_scope_stream);
    registers(__lingxia_route_facade_watch);
    registers(__lingxia_route_facade_bare_watch);
    registers(__lingxia_route_facade_ping);
    registers(__lingxia_route_facade_touch);
    registers(__lingxia_route_facade_async_watch);
    registers(__lingxia_route_facade_channel);
    registers(__lingxia_route_facade_scope_channel);
    registers(__lingxia_route_facade_control);
    registers(__lingxia_route_facade_control_or_surface);
    registers(__lingxia_route_facade_app_state);
}

#[test]
fn root_exports_leave_runtime_internals_behind() {
    let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
        .expect("read lingxia lib.rs");
    let root_exports = lib
        .split("pub mod log {")
        .next()
        .expect("root exports section");
    // Apps reach Logic through native routes; Logic extensions stay inside the runtime.
    assert!(!lib.contains("LxLogicExtension") && !lib.contains("pub mod js;"));
    assert!(!root_exports.contains("pub use lingxia_log::{"));
    assert!(!root_exports.contains("pub use lingxia_update::{"));
    assert!(!root_exports.contains("pub use lingxia_provider::{"));
    assert!(!root_exports.contains("pub use lingxia_media::{"));
    assert!(!root_exports.contains("pub use tokio;"));
    assert!(!root_exports.contains("pub use lxapp::set_num_workers"));
    assert!(!root_exports.contains("create_page_instance"));
    assert!(!root_exports.contains("PageInstance"));
    assert!(!root_exports.contains("PageOwner"));
    assert!(!root_exports.contains("PageTarget"));
    assert!(!root_exports.contains("pub mod browser;"));
    assert!(!root_exports.contains("pub mod downloads;"));
    assert!(!root_exports.contains("pub mod settings;"));
    assert!(!root_exports.contains("app_config"));
    assert!(!root_exports.contains("AppConfig"));
}

#[test]
fn media_playback_contracts_stay_in_the_playback_namespace() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/media.rs"))
        .expect("read lingxia media facade");
    assert!(source.contains("pub mod playback"));
    assert!(source.contains("pub use lingxia_media::playback::{"));
    assert!(!source.contains("pub use lingxia_media::{"));
}

#[test]
fn windows_facade_must_not_reexport_webview_internals() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/windows.rs"))
        .expect("read lingxia src/windows.rs");
    assert!(
        !source.contains("pub use lingxia_webview::"),
        "src/windows.rs must not re-export lingxia_webview internals"
    );
}

#[test]
fn file_download_facade_stays_user_cache_scoped() {
    let file = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/file.rs"))
        .expect("read lingxia file.rs");

    assert!(!file.contains("pub fn to_path("));
    assert!(!file.contains("download_to_path_with_behavior"));
    assert!(file.contains("download_to_user_cache"));
}

#[test]
fn log_facade_exports_app_authoring_surface_only() {
    let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs"))
        .expect("read lingxia lib.rs");
    let log_exports = lib
        .split("pub mod log {")
        .nth(1)
        .and_then(|rest| rest.split("/// Android platform bridge exports").next())
        .expect("log exports section");

    assert!(log_exports.contains("register_downstream_logger"));
    assert!(log_exports.contains("attach_log_stream"));
    assert!(!log_exports.contains("LogManager"));
    assert!(!log_exports.contains("LogBuffer"));
    assert!(!log_exports.contains("register_log_provider"));
    assert!(!log_exports.contains("tracing_layer"));
    assert!(!log_exports.contains("collect_logs"));
}

#[test]
fn update_facade_exposes_host_app_module_only() {
    let update = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/update.rs"))
        .expect("read lingxia update.rs");

    assert!(!update.contains("pub use lingxia_service::update"));
    assert!(!update.contains("pub use lingxia_update"));
    assert!(!update.contains("pub fn configure"));
    assert!(update.contains("pub mod host_app"));
    assert!(update.contains("pub fn set_installer"));
    assert!(update.contains("pub fn on_progress"));
    assert!(update.contains("pub async fn check()"));
    assert!(update.contains("pub enum Outcome"));
    assert!(update.contains("pub enum Progress"));
}

#[test]
fn lingxia_logic_must_not_depend_on_lingxia() {
    let manifest = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../lingxia-logic/Cargo.toml"
    ))
    .expect("read lingxia-logic manifest");
    assert!(
        !manifest
            .lines()
            .any(|line| line.trim_start().starts_with("lingxia ="))
    );
}

#[test]
fn native_channel_macro_closes_on_handler_error() {
    let macro_src = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../lingxia-native-macros/src/lib.rs"
    ))
    .expect("read lingxia-native-macros lib.rs");
    assert!(macro_src.contains("let __lingxia_close = __lingxia_ctx.close_handle();"));
    assert!(macro_src.contains("Err(err) => __lingxia_close.close_with(err),"));
}

#[test]
fn authority_escape_fixture_covers_all_feature_unification_paths() {
    let manifest = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/authority-escape/Cargo.toml"
    ))
    .expect("read authority escape fixture manifest");
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/authority-escape/src/main.rs"
    ))
    .expect("read authority escape fixture");
    // E0451 surfaces only in a target without resolution errors, so the sealed probe has its own.
    let sealed = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/authority-escape/src/bin/sealed.rs"
    ))
    .expect("read authority escape sealed probe");
    assert!(sealed.contains("lingxia::LogicLauncher { _sealed: () }"));

    assert!(manifest.contains("lxapp/test-utils"));
    assert!(manifest.contains("lingxia/standard"));
    for forbidden in [
        "__init_with_native_authority",
        "NativeHostRuntimeToken",
        "NativeControlPlaneAuthority::for_test",
        "NativeControlPlaneAuthority::for_native_runtime",
        "__install_app_resource_grant_resolver",
        "__install_devtools_resource_grant_resolver",
        "AuthenticatedCaller::LxAppSession",
        "add_global_page_script",
        "LxApp::add_page_script",
        "resolve_settings_destination",
        "apple::resolve_settings_destination_for_host",
        "lxapp::launch_lxapp_logic",
    ] {
        assert!(
            source.contains(forbidden),
            "fixture must attempt {forbidden}"
        );
    }
}

/// Starting another lxapp's Logic is a host addon's alone: the launcher has no public
/// constructor and reaches the runtime through a private symbol, and no rong type crosses.
#[test]
fn logic_launcher_is_handed_to_host_addons_only() {
    let addon = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/host_addon.rs"))
        .expect("read lingxia host_addon.rs");
    let launcher = addon
        .split("pub struct LogicLauncher {")
        .nth(1)
        .and_then(|rest| rest.split("}").next())
        .expect("LogicLauncher");
    assert_eq!(launcher.trim(), "_sealed: (),");
    assert!(addon.contains("pub(crate) fn run_install_logic_launchers()"));
    assert!(addon.contains("#[link_name = \"lingxia_lxapp_launch_lxapp_logic_v1\"]"));
    assert!(!addon.contains("rong::"));
    let lxapp_lib = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../lingxia-lxapp/src/lib.rs"
    ))
    .expect("read lingxia-lxapp lib.rs");
    assert!(!lxapp_lib.contains("launch_lxapp_logic"));
}

/// The facade's Logic call types carry no rong type, except the hidden constructor
/// first-party Logic extensions use.
#[test]
fn logic_call_surface_carries_no_engine_types_but_the_hidden_constructor() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../lingxia-lxapp/src");
    let mut exposed = Vec::new();
    for file in ["appservice/logic_call.rs", "lxapp/logic_lease.rs"] {
        let source = std::fs::read_to_string(format!("{root}/{file}")).expect("read source");
        let mut hidden = false;
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            let line = line.trim();
            if line == "#[doc(hidden)]" {
                hidden = true;
                continue;
            }
            if line.starts_with("///") || line.starts_with("#[") {
                continue;
            }
            if line.starts_with("pub fn") || line.starts_with("pub async fn") {
                let mut signature = line.to_string();
                while !signature.contains('{') {
                    signature.push_str(lines.next().expect("signature").trim());
                }
                let engine = ["JSContext", "JSFunc", "JSValue", "JSResult", "rong::"]
                    .iter()
                    .any(|name| signature.contains(name));
                if engine && !(hidden && signature.starts_with("pub fn hold(")) {
                    exposed.push(format!("{file}: {signature}"));
                }
            }
            hidden = false;
        }
    }
    assert!(exposed.is_empty(), "rong types on the facade: {exposed:#?}");
    let call = std::fs::read_to_string(format!("{root}/appservice/logic_call.rs")).unwrap();
    let call = call.replace("\r\n", "\n");
    assert!(call.contains("#[doc(hidden)]\n    pub fn hold("));
}
