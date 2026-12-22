use super::{
    network_security, normalize_relative_path,
    storage::{self, Quota, StorageQuotaError, StorageShort},
};
use crate::i18n::{
    js_error, js_error_from_business_code_with_detail, js_internal_error,
    js_invalid_parameter_error,
};
use futures::channel::{mpsc, oneshot};
use futures::lock::Mutex;
use futures::{SinkExt, StreamExt};
use lingxia_transfer::user_cache::{
    self, DownloadBehavior, DownloadEvent as TransferDownloadEvent, DownloadFailure,
    DownloadFailureKind,
};
use lxapp::{LxApp, LxAppSecurityPrivilege};
use rong::{HostError, IntoJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, Promise};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
struct ParsedDownloadOptions {
    url: String,
    headers: Vec<(String, String)>,
    file_path: Option<String>,
    destination: DownloadDestination,
    signal: Option<JSObject>,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSDownloadResult {
    path: String,
    storage: String,
    #[js_name = "type"]
    mime_type: Option<String>,
    size: u64,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSDownloadEvent {
    kind: String,
    #[js_name = "downloadedBytes"]
    downloaded_bytes: Option<u64>,
    #[js_name = "totalBytes"]
    total_bytes: Option<u64>,
    progress: Option<f64>,
    result: Option<JSDownloadResult>,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSDownloadIteratorStep {
    done: bool,
    value: Option<JSDownloadEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DownloadTaskStatus {
    Running,
    Paused,
    Canceled,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DownloadDestination {
    App,
    Downloads,
}

impl DownloadTaskStatus {
    fn is_terminal(self) -> bool {
        matches!(
            self,
            DownloadTaskStatus::Canceled
                | DownloadTaskStatus::Succeeded
                | DownloadTaskStatus::Failed
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RequestedStop {
    Pause,
    Cancel,
}

#[derive(Clone)]
struct DownloadTaskConfig {
    lxapp: Arc<LxApp>,
    plugin_id: Option<String>,
    authority: DownloadTaskAuthority,
    task_id: String,
    app_data_dir: PathBuf,
    user_data_dir: PathBuf,
    user_cache_dir: PathBuf,
    temp_dir: PathBuf,
    owner: user_cache::DownloadOwner,
    request: user_cache::UserCacheDownloadRequest,
    user_agent: Option<String>,
    behavior: DownloadBehavior,
    staging_path: PathBuf,
    output_path: Option<(PathBuf, DownloadPathKind)>,
    reservation_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DownloadTaskAuthority {
    app_id: String,
    session_id: u64,
}

impl DownloadTaskAuthority {
    fn for_lxapp(lxapp: &LxApp) -> Self {
        Self {
            app_id: lxapp.appid.clone(),
            session_id: lxapp.session_id(),
        }
    }
}

#[derive(Debug, Clone)]
struct DownloadCompletion {
    path: PathBuf,
    path_kind: DownloadPathKind,
    mime_type: Option<String>,
    size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DownloadPathKind {
    Temp,
    UserData,
    Downloads,
}

struct DownloadIteratorState {
    receiver: Option<mpsc::Receiver<DownloadIteratorMessage>>,
    sender: mpsc::Sender<DownloadIteratorMessage>,
    pending_message: Option<DownloadIteratorMessage>,
    terminal_seen: bool,
    iteration_closed: bool,
    fallback_progress: f64,
    status: DownloadTaskStatus,
    stop_requested: Option<RequestedStop>,
    config: DownloadTaskConfig,
    completion: Option<oneshot::Sender<DownloadCompletionOutcome>>,
}

impl DownloadIteratorState {
    fn new(
        receiver: mpsc::Receiver<DownloadIteratorMessage>,
        sender: mpsc::Sender<DownloadIteratorMessage>,
        config: DownloadTaskConfig,
        completion: oneshot::Sender<DownloadCompletionOutcome>,
    ) -> Self {
        Self {
            receiver: Some(receiver),
            sender,
            pending_message: None,
            terminal_seen: false,
            iteration_closed: false,
            fallback_progress: 0.0,
            status: DownloadTaskStatus::Running,
            stop_requested: None,
            config,
            completion: Some(completion),
        }
    }
}

impl Drop for DownloadIteratorState {
    fn drop(&mut self) {
        release_output_reservation(self.config.reservation_key.take());
    }
}

enum DownloadCompletionOutcome {
    Success(DownloadCompletion),
    Failed(DownloadFailureReason),
    Canceled,
}

enum CompletedTransferResolution {
    Success(
        DownloadCompletion,
        Option<oneshot::Sender<DownloadCompletionOutcome>>,
    ),
    Failed(
        DownloadFailureReason,
        Option<oneshot::Sender<DownloadCompletionOutcome>>,
    ),
    Canceled {
        completion: Option<oneshot::Sender<DownloadCompletionOutcome>>,
        emit_event: bool,
    },
    Ignored,
}

#[derive(Debug, Clone)]
enum DownloadFailureReason {
    Quota(StorageQuotaError),
    StorageFull(StorageShort),
    Network {
        code: u32,
        message: String,
        status: Option<u16>,
    },
    Internal(String),
}

impl DownloadFailureReason {
    fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    /// A failed write: a full disk is `StorageFull`, with what the user must free
    /// when making room told it.
    fn write(error: std::io::Error, context: &str) -> Self {
        if lingxia_service::storage::is_storage_full(&error) {
            Self::StorageFull(StorageShort::of(&error).unwrap_or_else(StorageShort::unknown))
        } else {
            Self::internal(format!("{context}: {error}"))
        }
    }

    fn to_js_error(&self) -> rong::RongJSError {
        match self {
            Self::Quota(error) => storage::quota_error_to_js(*error),
            Self::StorageFull(short) => storage::storage_full_to_js(*short),
            Self::Network {
                code: 5003,
                message,
                status,
            } => crate::i18n::server_error_status(*status, message),
            Self::Network { code, message, .. } => {
                js_error_from_business_code_with_detail(*code, message)
            }
            Self::Internal(message) => js_internal_error(format!("download failed: {message}")),
        }
    }
}

/// The limit that bounds a download, so one that outgrows it reports that limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DownloadBound {
    Quota(StorageQuotaError),
    Disk,
}

/// The most a download may write, its part file included, and the limit that sets
/// it: the destination's quota room and the volume's room once caches are given up.
/// Finalisation checks quotas again; this only stops a transfer that cannot fit.
fn download_bound(config: &DownloadTaskConfig) -> Option<(u64, DownloadBound)> {
    let mut bounds = Vec::with_capacity(3);
    let part = storage::path_size(&user_cache::part_path_for(&config.staging_path));
    match config.output_path.as_ref().map(|(_, kind)| *kind) {
        // Other temp-bound staging holds its share; other temp files can be evicted.
        None => {
            let room = storage::TEMP_MAX_BYTES.saturating_sub(
                lingxia_service::storage::temp_staging_bytes(&config.temp_dir).saturating_sub(part),
            );
            let used_bytes =
                lingxia_service::storage::temp_used_bytes(&config.temp_dir).saturating_sub(part);
            bounds.push((
                room,
                DownloadBound::Quota(StorageQuotaError::exceeded(
                    Quota::Temp,
                    Some(used_bytes),
                    None,
                )),
            ));
        }
        // Other userdata-bound staging is room userdata already promised.
        Some(DownloadPathKind::UserData) => {
            let promised = lingxia_service::storage::userdata_staging_bytes(&config.temp_dir)
                .saturating_sub(part);
            let room = storage::userdata_room(&config.user_data_dir).saturating_sub(promised);
            let used_bytes = lingxia_service::storage::USERDATA_MAX_BYTES.saturating_sub(room);
            bounds.push((
                room,
                DownloadBound::Quota(StorageQuotaError::exceeded(
                    Quota::UserData,
                    Some(used_bytes),
                    None,
                )),
            ));
            bounds.push((
                storage::app_storage_room(&config.user_data_dir).saturating_sub(promised),
                DownloadBound::Quota(StorageQuotaError::exceeded(Quota::Host, None, None)),
            ));
        }
        Some(DownloadPathKind::Downloads | DownloadPathKind::Temp) => {}
    }
    // The disk binds only where its free space is tighter than every quota; only
    // then are the caches on it measured.
    let tightest_quota = bounds.iter().map(|(bytes, _)| *bytes).min();
    let disk_binds = |path: &Path, held: u64| {
        lingxia_service::storage::disk_space(path).is_some_and(|space| {
            tightest_quota.is_none_or(|quota| space.writable.saturating_add(held) < quota)
        })
    };
    if disk_binds(&config.staging_path, part)
        && let Some(room) = storage::disk_room(&config.staging_path)
    {
        bounds.push((room.saturating_add(part), DownloadBound::Disk));
    }
    // A destination on another volume takes a full copy at the end.
    if let Some((output, _)) = config.output_path.as_ref()
        && !storage::same_volume(&config.staging_path, output)
        && disk_binds(output, 0)
        && let Some(room) = storage::disk_room(output)
    {
        bounds.push((room, DownloadBound::Disk));
    }
    bounds.into_iter().min_by_key(|(bytes, _)| *bytes)
}

/// `short` is what the user must still free after a failed attempt to make room.
fn download_failure_to_reason(
    error: DownloadFailure,
    bound: Option<(u64, DownloadBound)>,
    short: Option<StorageShort>,
) -> DownloadFailureReason {
    if error.kind == DownloadFailureKind::StorageFull {
        return DownloadFailureReason::StorageFull(short.unwrap_or_else(StorageShort::unknown));
    }
    if error.kind == DownloadFailureKind::TooLarge {
        match bound {
            Some((_, DownloadBound::Quota(quota))) => {
                return DownloadFailureReason::Quota(match error.total_bytes {
                    Some(total) => quota.requesting(total),
                    None => quota,
                });
            }
            Some((room, DownloadBound::Disk)) => {
                return DownloadFailureReason::StorageFull(StorageShort {
                    bytes_to_free: error.total_bytes.map(|total| total.saturating_sub(room)),
                });
            }
            None => {}
        }
    }
    let code = match error.kind {
        DownloadFailureKind::Timeout => Some(5002),
        DownloadFailureKind::NetworkUnavailable => Some(5001),
        DownloadFailureKind::Server => Some(5003),
        DownloadFailureKind::Connection => Some(5004),
        DownloadFailureKind::AccessDenied => Some(3000),
        DownloadFailureKind::Canceled
        | DownloadFailureKind::InvalidRequest
        | DownloadFailureKind::Conflict
        | DownloadFailureKind::TooLarge
        | DownloadFailureKind::StorageFull
        | DownloadFailureKind::Internal => None,
    };

    if let Some(code) = code {
        DownloadFailureReason::Network {
            code,
            status: error.http_status(),
            message: error.error,
        }
    } else {
        DownloadFailureReason::internal(error.error)
    }
}

#[derive(Debug, Clone)]
enum DownloadIteratorMessage {
    Progress {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Paused,
    Resumed,
    Canceled,
    Success(DownloadCompletion),
    Error(DownloadFailureReason),
}

#[derive(Default)]
struct Fnv64Hasher(u64);

static DOWNLOAD_TASK_SEQ: AtomicU64 = AtomicU64::new(1);
static OUTPUT_RESERVATIONS: OnceLock<StdMutex<HashSet<String>>> = OnceLock::new();

impl Fnv64Hasher {
    fn new() -> Self {
        Self(0xcbf29ce484222325)
    }
}

impl Hasher for Fnv64Hasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        const FNV_PRIME: u64 = 0x00000100000001B3;
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }
}

fn stable_hash(value: impl Hash) -> String {
    let mut hasher = Fnv64Hasher::new();
    value.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn download_task_id(
    request: &user_cache::UserCacheDownloadRequest,
    output_path: Option<&(PathBuf, DownloadPathKind)>,
    authority: &DownloadTaskAuthority,
) -> String {
    let request_key = user_cache::download_request_task_id(request);
    let target_key = output_path
        .map(|(path, kind)| format!("{kind:?}:{}", path.to_string_lossy()))
        .unwrap_or_else(|| "temp".to_string());
    let sequence = DOWNLOAD_TASK_SEQ.fetch_add(1, Ordering::Relaxed);
    format!(
        "download_{request_key}_{}_{sequence}_{}",
        authority.session_id,
        stable_hash((&authority.app_id, target_key))
    )
}

/// Downloads stage apart by where they land (`None`: temp), so temp- and
/// userdata-bound staging can be counted toward those limits.
fn private_download_staging_path(
    temp_dir: &Path,
    bound_for: Option<DownloadPathKind>,
    authority: &DownloadTaskAuthority,
    task_id: &str,
) -> PathBuf {
    let root = match bound_for {
        None => lingxia_service::storage::temp_download_staging_dir(temp_dir),
        Some(DownloadPathKind::UserData) => {
            lingxia_service::storage::userdata_download_staging_dir(temp_dir)
        }
        Some(DownloadPathKind::Downloads | DownloadPathKind::Temp) => {
            temp_dir.join(".download-staging")
        }
    };
    root.join(stable_hash((&authority.app_id, authority.session_id)))
        .join(task_id)
}

fn output_reservations() -> &'static StdMutex<HashSet<String>> {
    OUTPUT_RESERVATIONS.get_or_init(|| StdMutex::new(HashSet::new()))
}

fn reserve_output_path(
    output_path: Option<&(PathBuf, DownloadPathKind)>,
) -> JSResult<Option<String>> {
    let Some((path, _kind)) = output_path else {
        return Ok(None);
    };
    let key = path.to_string_lossy().into_owned();
    let mut guard = output_reservations()
        .lock()
        .map_err(|_| js_internal_error("download output reservation lock poisoned"))?;
    if !guard.insert(key.clone()) {
        return Err(js_error_from_business_code_with_detail(
            1002,
            "network.download to is already in use",
        ));
    }
    Ok(Some(key))
}

fn release_output_reservation(key: Option<String>) {
    let Some(key) = key else {
        return;
    };
    if let Ok(mut guard) = output_reservations().lock() {
        guard.remove(&key);
    }
}

fn is_output_path_reserved(path: &Path) -> JSResult<bool> {
    let key = path.to_string_lossy().into_owned();
    let guard = output_reservations()
        .lock()
        .map_err(|_| js_internal_error("download output reservation lock poisoned"))?;
    Ok(guard.contains(&key))
}

fn progress_value(
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    fallback_progress: &mut f64,
) -> Option<f64> {
    if let Some(total) = total_bytes
        && total > 0
    {
        let precise = ((downloaded_bytes as f64) / (total as f64)).clamp(0.0, 1.0);
        *fallback_progress = precise;
        return Some(precise);
    }

    *fallback_progress = (downloaded_bytes as f64).max(*fallback_progress);
    None
}

fn path_to_result_string(lxapp: &LxApp, plugin_id: Option<&str>, path: &Path) -> String {
    let uri = match plugin_id {
        Some(pid) => lxapp.to_plugin_uri(pid, path),
        None => lxapp.to_uri(path),
    };
    uri.map(|value| value.into_string())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn to_js_download_result(
    ctx: &JSContext,
    plugin_id: Option<&str>,
    result: &DownloadCompletion,
) -> JSResult<JSDownloadResult> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let path = path_to_result_string(&lxapp, plugin_id, &result.path);
    let storage = match result.path_kind {
        DownloadPathKind::Temp => "temp",
        DownloadPathKind::UserData => "userdata",
        DownloadPathKind::Downloads => "downloads",
    };
    Ok(JSDownloadResult {
        path,
        storage: storage.to_string(),
        mime_type: result.mime_type.clone(),
        size: result.size,
    })
}

fn simple_event(kind: &str) -> JSDownloadEvent {
    JSDownloadEvent {
        kind: kind.to_string(),
        downloaded_bytes: None,
        total_bytes: None,
        progress: None,
        result: None,
    }
}

fn js_abort_error(detail: impl AsRef<str>) -> rong::RongJSError {
    HostError::new(rong::error::E_ABORT, detail.as_ref())
        .with_name("AbortError")
        .into()
}

fn get_present_property(obj: &JSObject, field: &str) -> Option<JSValue> {
    obj.get::<_, JSValue>(field)
        .ok()
        .filter(|value| !value.is_undefined() && !value.is_null())
}

fn read_optional_string_field(
    obj: &JSObject,
    field: &str,
    _api_name: &str,
) -> JSResult<Option<String>> {
    get_present_property(obj, field)
        .map(|value| options_string(value, &[field]))
        .transpose()
}

/// A string inside the options object, the second argument of `download` and `upload`, refused
/// with its argument and path like any other `lx` argument.
pub(super) fn options_string(value: JSValue, path: &[&str]) -> JSResult<String> {
    value.to_rust::<String>().map_err(|error| {
        path.iter()
            .rev()
            .fold(error, |error, field| error.at_field(field))
            .at_argument(2)
    })
}

fn read_optional_signal(obj: &JSObject) -> JSResult<Option<JSObject>> {
    let Some(value) = get_present_property(obj, "signal") else {
        return Ok(None);
    };
    value
        .into_object()
        .map(Some)
        .ok_or_else(|| js_invalid_parameter_error("network.download signal must be an AbortSignal"))
}

/// The positional subject of `download` / `upload`: a URL string.
pub(crate) fn read_url_argument(url: &JSValue, api_name: &str) -> JSResult<String> {
    if let Some(text) = crate::url::text_of(url) {
        // Checked before the domain policy, which would read a relative URL as a host.
        let trimmed = text.trim();
        if !crate::url::is_http_url(trimmed) || crate::url::split_url_scheme_host(trimmed).is_none()
        {
            return Err(js_invalid_parameter_error(format!(
                "{api_name} url must be an absolute http or https URL"
            )));
        }
        return Ok(text);
    }
    if url.is_object() {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} takes the URL first: {api_name}(url, options)"
        )));
    }
    Err(js_invalid_parameter_error(format!(
        "{api_name} url must be a string or a URL"
    )))
}

fn read_header_entries(obj: &JSObject, field: &str) -> JSResult<Vec<(String, String)>> {
    let Some(value) = get_present_property(obj, field) else {
        return Ok(Vec::new());
    };
    let Some(header_obj) = value.into_object() else {
        return Err(js_invalid_parameter_error(format!(
            "network.download {field} must be an object"
        )));
    };
    let mut headers = Vec::new();
    for entry in header_obj.entries()? {
        let (key, value) = entry.try_into::<String, JSValue>()?;
        if value.is_undefined() || value.is_null() {
            continue;
        }
        let parsed = options_string(value, &[field, &key])?;
        headers.push((key, parsed));
    }
    Ok(headers)
}

fn parse_download_options(
    ctx: &JSContext,
    url: JSValue,
    options: Option<JSValue>,
) -> JSResult<ParsedDownloadOptions> {
    let url = read_url_argument(&url, "network.download")?;
    let obj = match options.filter(|value| !value.is_undefined()) {
        None => JSObject::new(ctx),
        Some(value) => value.into_object().ok_or_else(|| {
            js_invalid_parameter_error("network.download options must be an object")
        })?,
    };
    let to = read_optional_string_field(&obj, "to", "network.download")?;
    if to.as_deref().is_some_and(|to| to.trim().is_empty()) {
        return Err(js_invalid_parameter_error(
            "network.download to must be a path or 'downloads'",
        ));
    }
    let destination = if to.as_deref() == Some("downloads") {
        DownloadDestination::Downloads
    } else {
        DownloadDestination::App
    };
    let file_path = match destination {
        DownloadDestination::Downloads => {
            read_optional_string_field(&obj, "suggestedName", "network.download")?
        }
        DownloadDestination::App => {
            if get_present_property(&obj, "suggestedName").is_some() {
                return Err(js_invalid_parameter_error(
                    "network.download suggestedName needs to: 'downloads'",
                ));
            }
            to
        }
    };
    Ok(ParsedDownloadOptions {
        url,
        headers: read_header_entries(&obj, "headers")?,
        file_path,
        destination,
        signal: read_optional_signal(&obj)?,
    })
}

fn resolve_output_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    file_path: Option<&str>,
) -> JSResult<Option<(PathBuf, DownloadPathKind)>> {
    let Some(file_path) = file_path.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let scoped_user_data = match plugin_id {
        Some(pid) => lxapp.plugin_user_data_dir(pid),
        None => lxapp.user_data_dir.clone(),
    };
    let scoped_user_cache = match plugin_id {
        Some(pid) => lxapp.plugin_user_cache_dir(pid),
        None => lxapp.user_cache_dir.clone(),
    };

    if file_path.starts_with("lx://") {
        // A picked directory can contain this lxapp's userdata, and a path
        // reached through the read-only grant must not become a destination.
        if crate::fs::is_directory_grant_child(file_path) {
            return Err(js_invalid_parameter_error(
                "network.download to must use lx://userdata or be omitted",
            ));
        }
        let resolved = match plugin_id {
            Some(pid) => lxapp.resolve_plugin_accessible_path(pid, file_path),
            None => lxapp.resolve_accessible_path(file_path),
        }
        .map_err(js_error)?;
        if resolved.starts_with(&scoped_user_cache) {
            return Err(js_invalid_parameter_error(
                "network.download to must use lx://userdata or be omitted",
            ));
        }
        if !resolved.starts_with(&scoped_user_data) {
            return Err(js_invalid_parameter_error(
                "network.download to must use lx://userdata or be omitted",
            ));
        }
        if resolved == scoped_user_data {
            return Err(js_invalid_parameter_error(
                "network.download to must reference a file under lx://userdata",
            ));
        }
        return Ok(Some((resolved, DownloadPathKind::UserData)));
    }

    let relative = normalize_relative_path(file_path, "network.download", "to")?;

    Ok(Some((
        scoped_user_data.join(relative),
        DownloadPathKind::UserData,
    )))
}

fn ensure_downloads_privilege(lxapp: &LxApp) -> JSResult<()> {
    let privilege = LxAppSecurityPrivilege::new("downloads").map_err(js_error)?;
    if downloads_access_allowed(
        lxapp.has_security_privilege(&privilege),
        lxapp.has_resource_grant(lxapp::host::AppResourceGrant::Downloads),
    ) {
        Ok(())
    } else {
        Err(js_error_from_business_code_with_detail(
            3005,
            "network.download destination 'downloads' requires a host privilege grant and a native Downloads grant",
        ))
    }
}

fn downloads_access_allowed(privilege_granted: bool, native_granted: bool) -> bool {
    privilege_granted && native_granted
}

fn ensure_download_task_grant(config: &DownloadTaskConfig) -> JSResult<()> {
    if matches!(
        config.output_path.as_ref(),
        Some((_, DownloadPathKind::Downloads))
    ) {
        let current = lxapp::try_get(&config.authority.app_id);
        let owner_is_current = current.as_ref().is_some_and(|current| {
            Arc::ptr_eq(current, &config.lxapp)
                && download_owner_matches_current(
                    &config.authority,
                    &current.appid,
                    current.session_id(),
                )
        });
        if !owner_is_current {
            return Err(js_error_from_business_code_with_detail(
                3005,
                "network.download destination 'downloads' belongs to a stale lxapp session",
            ));
        }
        ensure_downloads_privilege(&config.lxapp)
    } else {
        Ok(())
    }
}

fn download_owner_matches_current(
    authority: &DownloadTaskAuthority,
    app_id: &str,
    session_id: u64,
) -> bool {
    authority.app_id == app_id && authority.session_id == session_id
}

fn file_name_hint(raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let last = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .trim()
        .trim_matches('.');
    if last.is_empty() || last == "." || last == ".." {
        None
    } else {
        Some(last.to_string())
    }
}

fn sanitize_downloads_filename(raw: &str) -> String {
    let mut sanitized = raw
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                '_'
            } else {
                ch
            }
        })
        .collect::<String>();
    while sanitized.ends_with('.') {
        sanitized.pop();
    }
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        "download.bin".to_string()
    } else {
        sanitized
    }
}

fn percent_decode_lossy(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = [bytes[i + 1], bytes[i + 2]];
            if let Ok(hex_str) = std::str::from_utf8(&hex)
                && let Ok(value) = u8::from_str_radix(hex_str, 16)
            {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn file_name_from_url(url: &str) -> Option<String> {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let last = without_query.rsplit('/').next()?.trim();
    if last.is_empty() {
        return None;
    }
    Some(sanitize_downloads_filename(&percent_decode_lossy(last)))
}

fn split_filename(filename: &str) -> (String, Option<String>) {
    if let Some((stem, ext)) = filename.rsplit_once('.')
        && !stem.is_empty()
        && !ext.is_empty()
    {
        return (stem.to_string(), Some(ext.to_string()));
    }
    (filename.to_string(), None)
}

fn unique_downloads_path(root: &Path, filename: &str) -> JSResult<PathBuf> {
    let sanitized = sanitize_downloads_filename(filename);
    let (stem, ext) = split_filename(&sanitized);
    let mut index = 0u32;
    loop {
        let candidate_name = if index == 0 {
            sanitized.clone()
        } else if let Some(ext) = ext.as_ref() {
            format!("{stem} ({index}).{ext}")
        } else {
            format!("{stem} ({index})")
        };
        let candidate = root.join(candidate_name);
        if !candidate.exists()
            && !candidate.with_extension("part").exists()
            && !is_output_path_reserved(&candidate)?
        {
            return Ok(candidate);
        }
        index += 1;
    }
}

fn resolve_downloads_output_path(
    lxapp: &LxApp,
    file_path: Option<&str>,
    url: &str,
) -> JSResult<(PathBuf, DownloadPathKind)> {
    ensure_downloads_privilege(lxapp)?;
    let root = lingxia_service::downloads::dir(&lxapp.app_data_dir());
    if let Ok(metadata) = std::fs::symlink_metadata(&root)
        && metadata.file_type().is_symlink()
    {
        return Err(js_error_from_business_code_with_detail(
            3005,
            "download directory must not be a symlink",
        ));
    }
    let filename = file_name_hint(file_path)
        .or_else(|| file_name_from_url(url))
        .unwrap_or_else(|| "download.bin".to_string());
    Ok((
        unique_downloads_path(&root, &filename)?,
        DownloadPathKind::Downloads,
    ))
}

fn ensure_no_symlink_ancestors(
    user_data_dir: &Path,
    destination: &Path,
) -> Result<(), DownloadFailureReason> {
    let Ok(relative) = destination.strip_prefix(user_data_dir) else {
        return Err(DownloadFailureReason::internal(
            "download output must stay inside userdata",
        ));
    };
    let mut current = user_data_dir.to_path_buf();
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        if components.peek().is_none() {
            break;
        }
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(DownloadFailureReason::internal(
                    "download output must not pass through a symlink",
                ));
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(())
}

fn finalize_download_result(
    temp_dir: &Path,
    user_data_dir: &Path,
    user_cache_dir: &Path,
    source_url: &str,
    output_path: Option<&(PathBuf, DownloadPathKind)>,
    result: user_cache::UserCacheDownloadResult,
) -> Result<DownloadCompletion, DownloadFailureReason> {
    let Some((output_path, path_kind)) = output_path else {
        let download_temp_dir = temp_dir.join("download");
        std::fs::create_dir_all(&download_temp_dir).map_err(|e| {
            cleanup_staging_file(&result.temp_path);
            DownloadFailureReason::write(e, "create temp dir failed")
        })?;
        // A body that names no type is still the bytes asked for: keep it as opaque data.
        let (ext, mime_type) = match download_extension(source_url, result.mime_type.as_deref()) {
            Some(ext) => (ext, result.mime_type),
            None => (
                "bin".to_string(),
                result
                    .mime_type
                    .or_else(|| Some("application/octet-stream".to_string())),
            ),
        };
        let mut filename = unique_temp_download_name(source_url, &result.temp_path, result.size);
        filename.push('.');
        filename.push_str(&ext);
        let temp_path = download_temp_dir.join(filename);
        storage::ensure_temp_quota_from_staging(temp_dir, &temp_path, &result.temp_path).map_err(
            |err| {
                cleanup_staging_file(&result.temp_path);
                DownloadFailureReason::Quota(err)
            },
        )?;
        storage::with_disk_pressure_recovery(&temp_path, result.size, &[], || {
            storage::move_file_atomic(&result.temp_path, &temp_path)
        })
        .map_err(|e| {
            cleanup_staging_file(&result.temp_path);
            DownloadFailureReason::write(e, "move download to temp failed")
        })?;
        return Ok(DownloadCompletion {
            path: temp_path,
            path_kind: DownloadPathKind::Temp,
            mime_type,
            size: result.size,
        });
    };

    match *path_kind {
        DownloadPathKind::UserData => {
            ensure_no_symlink_ancestors(user_data_dir, output_path)?;
            if std::fs::symlink_metadata(output_path).is_ok() {
                cleanup_staging_file(&result.temp_path);
                return Err(DownloadFailureReason::Quota(
                    StorageQuotaError::DestinationExists,
                ));
            }
            storage::ensure_userdata_quota(user_data_dir, output_path, result.size).map_err(
                |err| {
                    cleanup_staging_file(&result.temp_path);
                    DownloadFailureReason::Quota(err)
                },
            )?;
            storage::ensure_app_storage_quota(
                user_data_dir,
                user_cache_dir,
                output_path,
                result.size,
            )
            .map_err(|err| {
                cleanup_staging_file(&result.temp_path);
                DownloadFailureReason::Quota(err)
            })?;
        }
        DownloadPathKind::Downloads | DownloadPathKind::Temp => {}
    }

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            cleanup_staging_file(&result.temp_path);
            DownloadFailureReason::write(e, "create output dir failed")
        })?;
    }
    if result.temp_path != *output_path {
        // Across volumes the move is a full copy.
        storage::with_disk_pressure_recovery(output_path, result.size, &[], || {
            storage::move_file_atomic(&result.temp_path, output_path)
        })
        .map_err(|e| {
            cleanup_staging_file(&result.temp_path);
            DownloadFailureReason::write(e, "move download to filePath failed")
        })?;
    }

    Ok(DownloadCompletion {
        path: output_path.clone(),
        path_kind: *path_kind,
        mime_type: result.mime_type,
        size: result.size,
    })
}

fn cleanup_staging_file(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(path.with_extension("part"));
}

fn cleanup_canceled_download_files(
    output_path: Option<&(PathBuf, DownloadPathKind)>,
    staging_path: &Path,
) {
    if output_path.is_some_and(|(path, _)| path == staging_path) {
        let _ = std::fs::remove_file(staging_path.with_extension("part"));
        return;
    }
    cleanup_staging_file(staging_path);
}

fn should_cleanup_staging_file(_output_path: Option<&(PathBuf, DownloadPathKind)>) -> bool {
    true
}

fn unique_temp_download_name(source_url: &str, staging_path: &Path, size: u64) -> String {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let staging_path = staging_path.to_string_lossy();
    stable_hash((source_url, staging_path.as_ref(), size, nonce))
}

fn download_extension(url: &str, mime_type: Option<&str>) -> Option<String> {
    if let Some(ext) = Path::new(url.split(['?', '#']).next().unwrap_or(url))
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        && ext != "part"
    {
        return Some(ext);
    }
    let ext = match mime_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
    {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "audio/mpeg" => "mp3",
        "application/pdf" => "pdf",
        _ => return None,
    };
    Some(ext.to_string())
}

/// Forwards a transfer's progress to the task's iterator. Once the headers declare
/// the size, it makes room for the rest before the body is read, so the download
/// never fills the volume to its last byte; the bound already refused one that
/// cannot fit.
fn progress_forwarder(
    mut tx: mpsc::Sender<DownloadIteratorMessage>,
    staging_path: PathBuf,
) -> impl FnMut(TransferDownloadEvent) {
    move |event| match event {
        TransferDownloadEvent::Started {
            resumed_bytes,
            total_bytes,
            ..
        } => {
            if let Some(total) = total_bytes {
                // A shortfall here surfaces as `storageFull` from the write itself.
                let _ = lingxia_service::storage::make_room(
                    &staging_path,
                    total.saturating_sub(resumed_bytes),
                    lingxia_service::storage::Room::BeforeWrite,
                    &[],
                );
            }
            let _ = tx.try_send(DownloadIteratorMessage::Progress {
                downloaded_bytes: resumed_bytes,
                total_bytes,
            });
        }
        TransferDownloadEvent::Progress {
            downloaded_bytes,
            total_bytes,
            ..
        } => {
            let _ = tx.try_send(DownloadIteratorMessage::Progress {
                downloaded_bytes,
                total_bytes,
            });
        }
        _ => {}
    }
}

fn spawn_download_worker(state: Arc<Mutex<DownloadIteratorState>>) {
    std::mem::drop(rong::RongExecutor::global().spawn(async move {
        let (mut progress_tx, config) = {
            let guard = state.lock().await;
            if guard.status.is_terminal() {
                return;
            }
            (guard.sender.clone(), guard.config.clone())
        };
        if let Err(error) = ensure_download_task_grant(&config) {
            let failure = DownloadFailureReason::internal(error.to_string());
            let _ = progress_tx
                .send(DownloadIteratorMessage::Error(failure.clone()))
                .await;
            let mut guard = state.lock().await;
            guard.status = DownloadTaskStatus::Failed;
            if let Some(completion) = guard.completion.take() {
                let _ = completion.send(DownloadCompletionOutcome::Failed(failure));
            }
            release_output_reservation(guard.config.reservation_key.take());
            return;
        }
        let downloads_target = config
            .output_path
            .as_ref()
            .and_then(|(path, kind)| (*kind == DownloadPathKind::Downloads).then(|| path.clone()));
        let download_target = config.staging_path.clone();

        let persistence = user_cache::DownloadPersistence::new(
            config.app_data_dir.clone(),
            config.task_id.clone(),
            config.owner.clone(),
            downloads_target.is_some(),
        );
        // A full device mid-body keeps the part: make room and resume once.
        let mut made_room = false;
        let (download_result, bound, short) = loop {
            let bound = download_bound(&config);
            let behavior = DownloadBehavior {
                max_bytes: bound.map(|(bytes, _)| bytes),
                ..config.behavior
            };
            let result = network_security::scope_lxapp_network_access(
                config.lxapp.clone(),
                user_cache::download_to_path_with_behavior(
                    Some(persistence.clone()),
                    download_target.clone(),
                    config.request.clone(),
                    config.user_agent.clone(),
                    behavior,
                    progress_forwarder(progress_tx.clone(), config.staging_path.clone()),
                ),
            )
            .await;
            let failure = match result {
                Err(failure) if failure.kind == DownloadFailureKind::StorageFull && !made_room => {
                    failure
                }
                result => break (result, bound, None),
            };
            made_room = true;
            // A pause or cancel that landed while the write failed wins over a retry.
            {
                let guard = state.lock().await;
                if guard.stop_requested.is_some() || guard.status.is_terminal() {
                    break (Err(failure), bound, None);
                }
            }
            let target = &config.staging_path;
            match failure.total_bytes {
                // Room for the rest, or nothing.
                Some(total) => {
                    let needed = total.saturating_sub(failure.downloaded_bytes);
                    if let Err(short) = lingxia_service::storage::make_room(
                        target,
                        needed,
                        lingxia_service::storage::Room::AfterFull,
                        &[],
                    ) {
                        break (Err(failure), bound, Some(short));
                    }
                }
                // No declared size: free what the caches can, up to the reserve, and
                // try again if that freed anything.
                None => {
                    let freed = lingxia_service::storage::reclaim(target, None, &[]);
                    if freed == 0 {
                        break (Err(failure), bound, None);
                    }
                }
            }
        };

        match download_result {
            Ok(transfer_success) => {
                // Cancel/session takeover must linearize before publication. Holding the
                // task lock across the synchronous atomic move prevents cancel from
                // observing a half-published task and then deleting its final target.
                let resolution = {
                    let mut guard = state.lock().await;
                    let cancel_wins = matches!(guard.stop_requested, Some(RequestedStop::Cancel))
                        || guard.status == DownloadTaskStatus::Canceled;
                    if cancel_wins {
                        let emit_event = guard.status != DownloadTaskStatus::Canceled;
                        cleanup_canceled_download_files(
                            guard.config.output_path.as_ref(),
                            &transfer_success.temp_path,
                        );
                        release_output_reservation(guard.config.reservation_key.take());
                        guard.stop_requested = None;
                        guard.status = DownloadTaskStatus::Canceled;
                        guard.terminal_seen = false;
                        CompletedTransferResolution::Canceled {
                            completion: guard.completion.take(),
                            emit_event,
                        }
                    } else if guard.status.is_terminal() {
                        cleanup_canceled_download_files(
                            guard.config.output_path.as_ref(),
                            &transfer_success.temp_path,
                        );
                        release_output_reservation(guard.config.reservation_key.take());
                        CompletedTransferResolution::Ignored
                    } else if let Err(error) = ensure_download_task_grant(&config) {
                        cleanup_canceled_download_files(
                            guard.config.output_path.as_ref(),
                            &transfer_success.temp_path,
                        );
                        let failure = DownloadFailureReason::internal(error.to_string());
                        guard.stop_requested = None;
                        guard.status = DownloadTaskStatus::Failed;
                        release_output_reservation(guard.config.reservation_key.take());
                        CompletedTransferResolution::Failed(failure, guard.completion.take())
                    } else {
                        let finalized = finalize_download_result(
                            &config.temp_dir,
                            &config.user_data_dir,
                            &config.user_cache_dir,
                            &config.request.url,
                            config.output_path.as_ref(),
                            transfer_success,
                        );
                        guard.stop_requested = None;
                        release_output_reservation(guard.config.reservation_key.take());
                        match finalized {
                            Ok(success) => {
                                guard.status = DownloadTaskStatus::Succeeded;
                                CompletedTransferResolution::Success(
                                    success,
                                    guard.completion.take(),
                                )
                            }
                            Err(error) => {
                                guard.status = DownloadTaskStatus::Failed;
                                CompletedTransferResolution::Failed(error, guard.completion.take())
                            }
                        }
                    }
                };

                match resolution {
                    CompletedTransferResolution::Success(success, completion) => {
                        if let Some(completion) = completion {
                            let _ = completion
                                .send(DownloadCompletionOutcome::Success(success.clone()));
                        }
                        let _ = progress_tx
                            .send(DownloadIteratorMessage::Success(success))
                            .await;
                    }
                    CompletedTransferResolution::Failed(error, completion) => {
                        if let Some(completion) = completion {
                            let _ =
                                completion.send(DownloadCompletionOutcome::Failed(error.clone()));
                        }
                        let _ = progress_tx
                            .send(DownloadIteratorMessage::Error(error))
                            .await;
                    }
                    CompletedTransferResolution::Canceled {
                        completion,
                        emit_event,
                    } => {
                        if let Some(completion) = completion {
                            let _ = completion.send(DownloadCompletionOutcome::Canceled);
                        }
                        if emit_event {
                            let _ = progress_tx.send(DownloadIteratorMessage::Canceled).await;
                        }
                    }
                    CompletedTransferResolution::Ignored => {}
                }
            }
            Err(transfer_error) => {
                let error = download_failure_to_reason(transfer_error, bound, short);
                let (message, completion, pause_event) = {
                    let mut guard = state.lock().await;
                    match guard.stop_requested {
                        Some(RequestedStop::Pause) => {
                            guard.stop_requested = None;
                            guard.status = DownloadTaskStatus::Paused;
                            (None, None, Some(DownloadIteratorMessage::Paused))
                        }
                        Some(RequestedStop::Cancel) | None
                            if guard.status == DownloadTaskStatus::Canceled =>
                        {
                            cleanup_canceled_download_files(
                                guard.config.output_path.as_ref(),
                                &guard.config.staging_path,
                            );
                            release_output_reservation(guard.config.reservation_key.take());
                            guard.stop_requested = None;
                            return;
                        }
                        _ => {
                            guard.stop_requested = None;
                            guard.status = DownloadTaskStatus::Failed;
                            if should_cleanup_staging_file(guard.config.output_path.as_ref()) {
                                cleanup_staging_file(&guard.config.staging_path);
                            }
                            release_output_reservation(guard.config.reservation_key.take());
                            (Some(error.clone()), guard.completion.take(), None)
                        }
                    }
                };
                if let Some(event) = pause_event {
                    let _ = progress_tx.send(event).await;
                    return;
                }
                if let Some(error) = message {
                    if let Some(completion) = completion {
                        let _ = completion.send(DownloadCompletionOutcome::Failed(error.clone()));
                    }
                    let _ = progress_tx
                        .send(DownloadIteratorMessage::Error(error))
                        .await;
                }
            }
        }
    }));
}

fn download_file(
    ctx: JSContext,
    url: JSValue,
    options: rong::function::Optional<JSValue>,
) -> JSResult<JSObject> {
    download_file_scoped(ctx, None, url, options)
}

pub(super) fn plugin_download_func(
    ctx: &JSContext,
    scope: &::lxapp::lx::LxPluginScope,
) -> JSResult<JSFunc> {
    let plugin_id = scope.plugin_id().to_string();
    JSFunc::new(
        ctx,
        move |ctx: JSContext, url: JSValue, options: rong::function::Optional<JSValue>| {
            download_file_scoped(ctx, Some(plugin_id.clone()), url, options)
        },
    )?
    .name("download")
}

fn download_file_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    url: JSValue,
    options: rong::function::Optional<JSValue>,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let options = parse_download_options(&ctx, url, options.0)?;
    crate::task_object::validate_abort_signal(options.signal.as_ref())?;
    let url = options.url.trim().to_string();
    if url.is_empty() {
        return Err(js_error_from_business_code_with_detail(
            1002,
            "network.download requires url",
        ));
    }

    let behavior = DownloadBehavior::default();

    let output_path = match options.destination {
        DownloadDestination::App => {
            resolve_output_path(&lxapp, plugin_id.as_deref(), options.file_path.as_deref())?
        }
        DownloadDestination::Downloads => Some(resolve_downloads_output_path(
            &lxapp,
            options.file_path.as_deref(),
            &url,
        )?),
    };
    if let Some((path, DownloadPathKind::UserData)) = output_path.as_ref()
        && std::fs::symlink_metadata(path).is_ok()
    {
        return Err(storage::quota_error_to_js(
            StorageQuotaError::DestinationExists,
        ));
    }
    let scoped_user_data = match plugin_id.as_deref() {
        Some(pid) => lxapp.plugin_user_data_dir(pid),
        None => lxapp.user_data_dir.clone(),
    };
    if let Some((path, DownloadPathKind::UserData)) = output_path.as_ref() {
        ensure_no_symlink_ancestors(&scoped_user_data, path)
            .map_err(|reason| reason.to_js_error())?;
    }
    let reservation_key = reserve_output_path(output_path.as_ref())?;
    let request = user_cache::UserCacheDownloadRequest {
        url,
        headers: options.headers,
    };
    let authority = DownloadTaskAuthority::for_lxapp(&lxapp);
    let task_id = download_task_id(&request, output_path.as_ref(), &authority);
    let staging_path = private_download_staging_path(
        &lxapp.temp_dir,
        output_path.as_ref().map(|(_, kind)| *kind),
        &authority,
        &task_id,
    );
    let staging_dir = staging_path
        .parent()
        .expect("private download staging path has a parent");
    std::fs::create_dir_all(staging_dir).map_err(|err| {
        release_output_reservation(reservation_key.clone());
        storage::write_error_to_js(err, "download staging dir failed")
    })?;
    let (tx, rx) = mpsc::channel::<DownloadIteratorMessage>(64);
    let (completion_tx, completion_rx) = oneshot::channel::<DownloadCompletionOutcome>();
    let promise_ctx = ctx.clone();
    let promise_plugin_id = plugin_id.clone();
    let final_promise = match Promise::from_future(&ctx, None, async move {
        match completion_rx.await {
            Ok(DownloadCompletionOutcome::Success(result)) => {
                to_js_download_result(&promise_ctx, promise_plugin_id.as_deref(), &result)
            }
            Ok(DownloadCompletionOutcome::Failed(error)) => Err(error.to_js_error()),
            Ok(DownloadCompletionOutcome::Canceled) => {
                Err(js_abort_error("network.download canceled"))
            }
            Err(_) => Err(js_abort_error("network.download canceled")),
        }
    }) {
        Ok(promise) => promise,
        Err(err) => {
            release_output_reservation(reservation_key.clone());
            return Err(err);
        }
    };

    let state = Arc::new(Mutex::new(DownloadIteratorState::new(
        rx,
        tx.clone(),
        DownloadTaskConfig {
            lxapp: lxapp.clone(),
            plugin_id,
            authority,
            task_id: task_id.clone(),
            app_data_dir: lxapp.app_data_dir(),
            user_data_dir: lxapp.user_data_dir.clone(),
            user_cache_dir: lxapp.user_cache_dir.clone(),
            temp_dir: lxapp.temp_dir.clone(),
            owner: user_cache::DownloadOwner {
                kind: user_cache::DownloadOwnerKind::LxApp,
                appid: lxapp.appid.clone(),
                page_path: None,
                tab_id: None,
            },
            request,
            user_agent: Some(rong::get_user_agent()),
            behavior,
            staging_path,
            output_path,
            reservation_key,
        },
        completion_tx,
    )));

    let iterator = JSObject::new(&ctx);

    let next_state = state.clone();
    iterator.set(
        "next",
        JSFunc::new(&ctx, move |ctx: JSContext| {
            let state = next_state.clone();
            async move { download_next_step(&ctx, &state).await }
        })?,
    )?;

    let return_state = state.clone();
    iterator.set(
        "return",
        JSFunc::new(&ctx, move || {
            let state = return_state.clone();
            async move {
                let mut guard = state.lock().await;
                guard.iteration_closed = true;
                guard.pending_message = None;
                guard.receiver = None;
                Ok(JSDownloadIteratorStep {
                    done: true,
                    value: None,
                })
            }
        })?,
    )?;

    let pause_state = state.clone();
    iterator.set(
        "pause",
        JSFunc::new(&ctx, move || {
            let state = pause_state.clone();
            async move { download_pause_task(&state).await }
        })?,
    )?;

    let resume_state = state.clone();
    iterator.set(
        "resume",
        JSFunc::new(&ctx, move || {
            let state = resume_state.clone();
            async move { download_resume_task(&state).await }
        })?,
    )?;

    let cancel_state = state.clone();
    let cancel_fn = JSFunc::new(&ctx, move || {
        let state = cancel_state.clone();
        async move { download_cancel_task(&state).await }
    })?;
    iterator.set("cancel", cancel_fn)?;

    let aborted = match options.signal.as_ref() {
        Some(signal) => signal.get::<_, bool>("aborted")?,
        None => false,
    };
    if aborted {
        // Settled before any request starts; a fast network failure must not
        // win the race against an asynchronous cancel.
        let guard = state
            .try_lock()
            .expect("a download's state is unshared until its worker starts");
        settle_canceled_without_worker(guard);
    }
    // An aborted signal still requests the cancel, a no-op on the settled state.
    let task = crate::task_object::create_task(
        &ctx,
        iterator,
        final_promise,
        &["pause", "resume", "cancel"],
        crate::task_object::byte_events("downloadedBytes"),
        options.signal,
    )?;
    if !aborted {
        spawn_download_worker(state.clone());
    }
    Ok(task)
}

async fn download_next_step(
    ctx: &JSContext,
    state: &Arc<Mutex<DownloadIteratorState>>,
) -> JSResult<JSDownloadIteratorStep> {
    let mut receiver = {
        let mut state_guard = state.lock().await;
        ensure_download_task_grant(&state_guard.config)?;
        if let Some(message) = state_guard.pending_message.take() {
            drop(state_guard);
            return handle_download_message(ctx, state, message).await;
        }
        if state_guard.terminal_seen || state_guard.iteration_closed {
            return Ok(JSDownloadIteratorStep {
                done: true,
                value: None,
            });
        }

        state_guard
            .receiver
            .take()
            .ok_or_else(|| js_internal_error("download iterator receiver unexpectedly missing"))?
    };

    let message = receiver.next().await;

    let mut state_guard = state.lock().await;
    state_guard.receiver = Some(receiver);
    drop(state_guard);

    match message {
        Some(message) => handle_download_message(ctx, state, message).await,
        None => {
            let mut state_guard = state.lock().await;
            state_guard.terminal_seen = true;
            Ok(JSDownloadIteratorStep {
                done: true,
                value: None,
            })
        }
    }
}

async fn handle_download_message(
    ctx: &JSContext,
    state: &Arc<Mutex<DownloadIteratorState>>,
    message: DownloadIteratorMessage,
) -> JSResult<JSDownloadIteratorStep> {
    let mut state_guard = state.lock().await;

    match message {
        DownloadIteratorMessage::Progress {
            downloaded_bytes,
            total_bytes,
        } => {
            let progress = progress_value(
                downloaded_bytes,
                total_bytes,
                &mut state_guard.fallback_progress,
            );
            Ok(JSDownloadIteratorStep {
                done: false,
                value: Some(JSDownloadEvent {
                    kind: "progress".to_string(),
                    downloaded_bytes: Some(downloaded_bytes),
                    total_bytes,
                    progress,
                    result: None,
                }),
            })
        }
        DownloadIteratorMessage::Paused => Ok(JSDownloadIteratorStep {
            done: false,
            value: Some(simple_event("paused")),
        }),
        DownloadIteratorMessage::Resumed => Ok(JSDownloadIteratorStep {
            done: false,
            value: Some(simple_event("resumed")),
        }),
        DownloadIteratorMessage::Canceled => {
            state_guard.status = DownloadTaskStatus::Canceled;
            state_guard.terminal_seen = true;
            Ok(JSDownloadIteratorStep {
                done: false,
                value: Some(simple_event("canceled")),
            })
        }
        DownloadIteratorMessage::Success(result) => {
            state_guard.status = DownloadTaskStatus::Succeeded;
            state_guard.terminal_seen = true;
            let js_result =
                to_js_download_result(ctx, state_guard.config.plugin_id.as_deref(), &result)?;
            Ok(JSDownloadIteratorStep {
                done: false,
                value: Some(JSDownloadEvent {
                    kind: "completed".to_string(),
                    downloaded_bytes: Some(result.size),
                    total_bytes: Some(result.size),
                    progress: Some(1.0),
                    result: Some(js_result),
                }),
            })
        }
        DownloadIteratorMessage::Error(error) => {
            state_guard.status = DownloadTaskStatus::Failed;
            state_guard.terminal_seen = true;
            Err(error.to_js_error())
        }
    }
}

async fn download_pause_task(state: &Arc<Mutex<DownloadIteratorState>>) -> JSResult<()> {
    let (app_data_dir, task_id) = {
        let mut guard = state.lock().await;
        ensure_download_task_grant(&guard.config)?;
        if guard.status != DownloadTaskStatus::Running {
            return Ok(());
        }
        guard.stop_requested = Some(RequestedStop::Pause);
        (
            guard.config.app_data_dir.clone(),
            guard.config.task_id.clone(),
        )
    };

    match lingxia_service::downloads::pause(&app_data_dir, &task_id) {
        Ok(()) => Ok(()),
        Err(err) => {
            let mut guard = state.lock().await;
            guard.stop_requested = None;
            Err(js_internal_error(format!("download pause failed: {err}")))
        }
    }
}

async fn download_resume_task(state: &Arc<Mutex<DownloadIteratorState>>) -> JSResult<()> {
    {
        let mut guard = state.lock().await;
        ensure_download_task_grant(&guard.config)?;
        if guard.status.is_terminal() || guard.status != DownloadTaskStatus::Paused {
            return Ok(());
        }
        guard.stop_requested = None;
        guard.status = DownloadTaskStatus::Running;
        if guard
            .sender
            .try_send(DownloadIteratorMessage::Resumed)
            .is_err()
        {
            guard.pending_message = Some(DownloadIteratorMessage::Resumed);
        }
    }

    spawn_download_worker(state.clone());

    Ok(())
}

/// Cancels a download no worker is running for (paused, or never started), settling
/// its iterator and result as `Canceled`.
fn settle_canceled_without_worker(mut guard: futures::lock::MutexGuard<'_, DownloadIteratorState>) {
    let completion = guard.completion.take();
    let staging_path = guard.config.staging_path.clone();
    let output_path = guard.config.output_path.clone();
    guard.stop_requested = None;
    guard.status = DownloadTaskStatus::Canceled;
    guard.terminal_seen = false;
    cleanup_canceled_download_files(output_path.as_ref(), &staging_path);
    release_output_reservation(guard.config.reservation_key.take());
    if guard
        .sender
        .try_send(DownloadIteratorMessage::Canceled)
        .is_err()
    {
        guard.pending_message = Some(DownloadIteratorMessage::Canceled);
    }
    drop(guard);
    if let Some(completion) = completion {
        let _ = completion.send(DownloadCompletionOutcome::Canceled);
    }
}

async fn download_cancel_task(state: &Arc<Mutex<DownloadIteratorState>>) -> JSResult<()> {
    let (app_data_dir, task_id) = {
        let mut guard = state.lock().await;
        if guard.status.is_terminal() {
            return Ok(());
        }
        if guard.status == DownloadTaskStatus::Paused {
            settle_canceled_without_worker(guard);
            return Ok(());
        }
        guard.stop_requested = Some(RequestedStop::Cancel);
        (
            guard.config.app_data_dir.clone(),
            guard.config.task_id.clone(),
        )
    };

    // `ResourceNotFound` means the cancel outran the worker's registration:
    // settle locally, and the worker discards its output on the terminal status.
    match lingxia_service::downloads::cancel(&app_data_dir, &task_id) {
        Ok(()) | Err(lingxia_service::downloads::DownloadsError::ResourceNotFound(_)) => {
            let completion = {
                let mut guard = state.lock().await;
                if guard.status.is_terminal() {
                    guard.stop_requested = None;
                    return Ok(());
                }
                guard.status = DownloadTaskStatus::Canceled;
                guard.terminal_seen = false;
                if guard
                    .sender
                    .try_send(DownloadIteratorMessage::Canceled)
                    .is_err()
                {
                    guard.pending_message = Some(DownloadIteratorMessage::Canceled);
                }
                guard.completion.take()
            };
            if let Some(completion) = completion {
                let _ = completion.send(DownloadCompletionOutcome::Canceled);
            }
            Ok(())
        }
        Err(err) => {
            let mut guard = state.lock().await;
            guard.stop_requested = None;
            Err(js_internal_error(format!("download cancel failed: {err}")))
        }
    }
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace NetworkApi = crate::namespace::network(ctx)?;
        // Precise correlated overloads remain in the curated NetworkApi augmentation.
        fn download(ts_params = "url: never", ts_return = "never") = download_file;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_requires_manifest_and_native_grant() {
        assert!(!downloads_access_allowed(false, false));
        assert!(!downloads_access_allowed(true, false));
        assert!(!downloads_access_allowed(false, true));
        assert!(downloads_access_allowed(true, true));
    }

    fn test_temp_dir(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "lingxia-logic-download-{name}-{}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn downloads_file_name_hint_uses_last_segment() {
        assert_eq!(
            file_name_hint(Some("../nested/report.pdf")),
            Some("report.pdf".to_string())
        );
        assert_eq!(
            file_name_hint(Some(r"..\nested\report.pdf")),
            Some("report.pdf".to_string())
        );
        assert_eq!(file_name_hint(Some(" . ")), None);
        assert_eq!(file_name_hint(Some(" .. ")), None);
    }

    #[test]
    fn downloads_file_name_from_url_decodes_and_sanitizes() {
        assert_eq!(
            file_name_from_url("https://example.com/files/a%20b.pdf?token=1#frag"),
            Some("a b.pdf".to_string())
        );
        assert_eq!(
            file_name_from_url("https://example.com/files/a%2Fb.txt"),
            Some("a_b.txt".to_string())
        );
        assert_eq!(file_name_from_url("https://example.com/files/"), None);
    }

    #[test]
    fn download_to_picks_the_destination() {
        let runtime = <rong::RongJS as rong::JSEngine>::runtime();
        let ctx = runtime.context();
        let url = || JSValue::from_rust(&ctx, "https://example.com/a.zip");
        let with = |key: &str, value: &str| {
            let obj = JSObject::new(&ctx);
            obj.set(key, value).unwrap();
            Some(JSValue::from_raw(&ctx, obj.into_value()))
        };

        let temp = parse_download_options(&ctx, url(), None).unwrap();
        assert!(temp.destination == DownloadDestination::App && temp.file_path.is_none());
        let kept = parse_download_options(&ctx, url(), with("to", "lx://userdata/a.zip")).unwrap();
        assert_eq!(kept.file_path.as_deref(), Some("lx://userdata/a.zip"));
        let downloads = parse_download_options(&ctx, url(), with("to", "downloads")).unwrap();
        assert!(downloads.destination == DownloadDestination::Downloads);
        assert!(parse_download_options(&ctx, url(), with("to", " ")).is_err());
        assert!(parse_download_options(&ctx, url(), with("suggestedName", "a.zip")).is_err());
        let legacy = with("url", "https://example.com/a.zip").unwrap();
        assert!(parse_download_options(&ctx, legacy, None).is_err());
    }

    #[test]
    fn unique_downloads_path_avoids_existing_part_and_reserved_paths() {
        let root = test_temp_dir("unique-path");
        std::fs::create_dir_all(&root).expect("create test dir");
        std::fs::write(root.join("report.pdf"), b"done").expect("write existing file");
        std::fs::write(root.join("report (1).part"), b"partial").expect("write part file");

        let reserved_path = root.join("report (2).pdf");
        let reserved = (reserved_path.clone(), DownloadPathKind::Downloads);
        let reservation = reserve_output_path(Some(&reserved)).expect("reserve output path");

        let result = unique_downloads_path(&root, "report.pdf").expect("resolve unique path");
        release_output_reservation(reservation);
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(result, root.join("report (3).pdf"));
    }

    #[test]
    fn cancel_cleanup_for_downloads_removes_part_without_deleting_target_name() {
        let root = test_temp_dir("cancel-cleanup");
        std::fs::create_dir_all(&root).expect("create test dir");
        let target = root.join("report.pdf");
        let part = target.with_extension("part");
        std::fs::write(&target, b"done").expect("write target file");
        std::fs::write(&part, b"partial").expect("write part file");

        cleanup_canceled_download_files(
            Some(&(target.clone(), DownloadPathKind::Downloads)),
            &target,
        );

        assert!(!part.exists());
        assert_eq!(std::fs::read(&target).expect("target remains"), b"done");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn downloads_cancel_cleans_private_staging_and_preserves_existing_final() {
        let root = test_temp_dir("private-cancel-cleanup");
        let staging = root.join("session-7/task-1");
        let target = root.join("Downloads/report.pdf");
        std::fs::create_dir_all(staging.parent().unwrap()).expect("create staging dir");
        std::fs::create_dir_all(target.parent().unwrap()).expect("create downloads dir");
        std::fs::write(&staging, b"partial").expect("write staging file");
        std::fs::write(staging.with_extension("part"), b"partial").expect("write staging part");
        std::fs::write(&target, b"successor").expect("write existing final");

        cleanup_canceled_download_files(
            Some(&(target.clone(), DownloadPathKind::Downloads)),
            &staging,
        );

        assert!(!staging.exists());
        assert!(!staging.with_extension("part").exists());
        assert_eq!(std::fs::read(&target).expect("final remains"), b"successor");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_download_completion_cannot_replace_successor_final() {
        let root = test_temp_dir("stale-completion");
        let staging = root.join("staging/task-1");
        let target = root.join("Downloads/report.pdf");
        std::fs::create_dir_all(staging.parent().unwrap()).expect("create staging dir");
        std::fs::create_dir_all(target.parent().unwrap()).expect("create downloads dir");
        std::fs::write(&staging, b"stale").expect("write stale staging");
        std::fs::write(&target, b"successor").expect("write successor final");

        let result = finalize_download_result(
            &root,
            &root,
            &root,
            "https://example.com/report.pdf",
            Some(&(target.clone(), DownloadPathKind::Downloads)),
            user_cache::UserCacheDownloadResult {
                temp_path: staging.clone(),
                file_name: "report.pdf".to_string(),
                mime_type: Some("application/pdf".to_string()),
                size: 5,
            },
        );

        assert!(result.is_err());
        assert!(!staging.exists());
        assert_eq!(std::fs::read(&target).expect("final remains"), b"successor");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_untyped_download_without_an_extension_lands_as_opaque_data() {
        let root = test_temp_dir("untyped-download");
        let staging = root.join("staging/task-1");
        std::fs::create_dir_all(staging.parent().unwrap()).expect("create staging dir");
        std::fs::write(&staging, b"bytes").expect("write staging");

        let completion = finalize_download_result(
            &root,
            &root,
            &root,
            "https://example.com/bytes?n=5",
            None,
            user_cache::UserCacheDownloadResult {
                temp_path: staging.clone(),
                file_name: "bytes".to_string(),
                mime_type: None,
                size: 5,
            },
        )
        .expect("an untyped body is kept");

        assert_eq!(completion.path_kind, DownloadPathKind::Temp);
        assert_eq!(
            completion.path.extension().and_then(|ext| ext.to_str()),
            Some("bin")
        );
        assert_eq!(
            completion.mime_type.as_deref(),
            Some("application/octet-stream")
        );
        assert_eq!(std::fs::read(&completion.path).expect("read"), b"bytes");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn successful_download_atomically_publishes_private_staging() {
        let root = test_temp_dir("successful-publish");
        let staging = root.join("staging/task-1");
        let target = root.join("Downloads/report.pdf");
        std::fs::create_dir_all(staging.parent().unwrap()).expect("create staging dir");
        std::fs::write(&staging, b"complete").expect("write complete staging");

        let completion = finalize_download_result(
            &root,
            &root,
            &root,
            "https://example.com/report.pdf",
            Some(&(target.clone(), DownloadPathKind::Downloads)),
            user_cache::UserCacheDownloadResult {
                temp_path: staging.clone(),
                file_name: "report.pdf".to_string(),
                mime_type: Some("application/pdf".to_string()),
                size: 8,
            },
        )
        .expect("publish completed download");

        assert_eq!(completion.path, target);
        assert!(!staging.exists());
        assert_eq!(
            std::fs::read(&completion.path).expect("read final"),
            b"complete"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn private_staging_paths_are_bound_to_owner_session_and_task() {
        let root = test_temp_dir("staging-authority");
        let first = DownloadTaskAuthority {
            app_id: "app.test".to_string(),
            session_id: 7,
        };
        let takeover = DownloadTaskAuthority {
            app_id: "app.test".to_string(),
            session_id: 8,
        };
        let first_path = private_download_staging_path(
            &root,
            Some(DownloadPathKind::Downloads),
            &first,
            "task-1",
        );
        assert_ne!(
            first_path,
            private_download_staging_path(
                &root,
                Some(DownloadPathKind::Downloads),
                &first,
                "task-2"
            )
        );
        assert_ne!(
            first_path,
            private_download_staging_path(
                &root,
                Some(DownloadPathKind::Downloads),
                &takeover,
                "task-1"
            )
        );
        assert!(
            private_download_staging_path(&root, None, &first, "task-1")
                .starts_with(lingxia_service::storage::temp_download_staging_dir(&root))
        );
        assert!(
            private_download_staging_path(
                &root,
                Some(DownloadPathKind::UserData),
                &first,
                "task-1"
            )
            .starts_with(lingxia_service::storage::userdata_download_staging_dir(
                &root
            ))
        );
        assert!(first_path.starts_with(root.join(".download-staging")));
    }

    #[test]
    fn stale_owner_fails_after_same_app_takeover() {
        let owner = DownloadTaskAuthority {
            app_id: "app.test".to_string(),
            session_id: 7,
        };
        assert!(download_owner_matches_current(&owner, "app.test", 7));
        assert!(!download_owner_matches_current(&owner, "app.test", 8));
        assert!(!download_owner_matches_current(&owner, "other.app", 7));
    }

    #[test]
    fn an_oversized_download_reports_the_limit_that_bounded_it() {
        let too_large = || DownloadFailure {
            kind: DownloadFailureKind::TooLarge,
            url: "https://example.com/big.bin".into(),
            error: "download exceeds byte limit".into(),
            downloaded_bytes: 0,
            total_bytes: Some(5 << 30),
        };
        assert!(matches!(
            download_failure_to_reason(
                too_large(),
                Some((
                    1 << 30,
                    DownloadBound::Quota(StorageQuotaError::exceeded(
                        Quota::UserData,
                        Some(3 << 30),
                        None
                    ))
                )),
                None,
            ),
            // The size the server declared is what the download asked for.
            DownloadFailureReason::Quota(StorageQuotaError::Exceeded {
                quota: Quota::UserData,
                used_bytes: Some(used),
                requested_bytes: Some(requested),
            }) if used == 3 << 30 && requested == 5 << 30
        ));
        // A disk bound: the user frees what the file needs beyond the room there was.
        assert!(matches!(
            download_failure_to_reason(too_large(), Some((1 << 30, DownloadBound::Disk)), None),
            DownloadFailureReason::StorageFull(StorageShort {
                bytes_to_free: Some(bytes)
            }) if bytes == 4 << 30
        ));
        assert!(matches!(
            download_failure_to_reason(too_large(), None, None),
            DownloadFailureReason::Internal(_)
        ));
        let full = DownloadFailure {
            kind: DownloadFailureKind::StorageFull,
            ..too_large()
        };
        assert!(matches!(
            download_failure_to_reason(
                full,
                None,
                Some(StorageShort {
                    bytes_to_free: Some(42)
                })
            ),
            DownloadFailureReason::StorageFull(StorageShort {
                bytes_to_free: Some(42)
            })
        ));
    }
}
