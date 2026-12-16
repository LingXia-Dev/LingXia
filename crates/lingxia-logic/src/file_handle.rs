//! Editable external file handles (`FileHandle`), per-app registry, version hashing,
//! `lx.pick.file({ mode: 'readwrite' })`, `lx.pick.saveFile`, and `lx.fs.handle`.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use lingxia_error::Error;
use lingxia_platform::traits::UserChoice;
use lingxia_platform::traits::file::FileDialogFilter;
use lingxia_platform::traits::file_handle::{
    DialogStartIn, FileHandleGrant, FileHandleStamp, FileHandles, OpenFileHandle, OpenedFileHandle,
    SaveFileHandle, SavePayload,
};
use lxapp::LxApp;
use rong::{
    Class, HostError, JSArrayBuffer, JSContext, JSContextService, JSObject, JSResult, JSTypedArray,
    JSValue, js_class, js_method,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::dismissal::canceled;
use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};

pub(crate) const FILE_HANDLE_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// An observation this close to the file's mtime cannot rule out a later same-size edit inside
/// the same timestamp tick (whole seconds on FAT, HFS+ and HarmonyOS).
const RACY_WINDOW_NS: i128 = 2_000_000_000;

/// Who a handle belongs to: one lxapp session, and the plugin inside it if any.
#[derive(Debug, Clone, Copy)]
struct Scope<'a> {
    appid: &'a str,
    session_id: u64,
    plugin_id: Option<&'a str>,
}

impl<'a> Scope<'a> {
    fn of(lxapp: &'a LxApp, plugin_id: Option<&'a str>) -> Self {
        Self {
            appid: &lxapp.appid,
            session_id: lxapp.session_id(),
            plugin_id,
        }
    }

    fn key(&self, id: &str) -> RegistryKey {
        RegistryKey {
            appid: self.appid.to_string(),
            session_id: self.session_id,
            plugin_id: self.plugin_id.map(str::to_string),
            id: id.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RegistryKey {
    appid: String,
    session_id: u64,
    plugin_id: Option<String>,
    id: String,
}

/// Content seen at a racy observation, kept so a same-stamp edit is told apart by its bytes.
#[derive(Debug, Clone)]
struct RacyObservation {
    modified_ns: i128,
    size: u64,
    digest: String,
}

pub(crate) struct RegisteredHandle {
    grant: FileHandleGrant,
    name: String,
    mime_type: String,
    racy: Mutex<Option<RacyObservation>>,
}

impl RegisteredHandle {
    fn new(opened: OpenedFileHandle) -> Self {
        let mime_type = opened
            .mime_type
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| mime_from_name(&opened.name));
        Self {
            grant: opened.grant,
            name: opened.name,
            mime_type,
            racy: Mutex::new(None),
        }
    }

    fn racy(&self) -> std::sync::MutexGuard<'_, Option<RacyObservation>> {
        self.racy.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records content read or written at wall time `now_ns`. `digest` runs only when racy; `None`
    /// leaves nothing to verify against.
    fn observe(
        &self,
        stamp: &FileHandleStamp,
        now_ns: i128,
        digest: impl FnOnce() -> Option<String>,
    ) {
        let observation = stamp
            .modified_ns
            .filter(|&mtime| now_ns - mtime < RACY_WINDOW_NS)
            .and_then(|modified_ns| {
                Some(RacyObservation {
                    modified_ns,
                    size: stamp.size,
                    digest: digest()?,
                })
            });
        *self.racy() = observation;
    }

    /// Records a picker save onto this handle's file and returns its version. A same-stamp overwrite
    /// of content seen racily keeps the old digest, so a reader holding the old version conflicts.
    fn observe_saved(
        &self,
        stamp: &FileHandleStamp,
        now_ns: i128,
        digest: Option<String>,
    ) -> String {
        if let Some(new) = digest.as_deref()
            && self.racy().as_ref().is_some_and(|r| {
                Some(r.modified_ns) == stamp.modified_ns && r.size == stamp.size && r.digest != new
            })
        {
            return salted_version(stamp, new);
        }
        self.observe(stamp, now_ns, || digest);
        stamp_version(stamp)
    }

    fn needs_verify(&self, stamp: &FileHandleStamp) -> bool {
        self.racy()
            .as_ref()
            .is_some_and(|r| Some(r.modified_ns) == stamp.modified_ns && r.size == stamp.size)
    }

    /// Version of `stamp` given its current content `digest`; only differing content under a
    /// racy-matching stamp changes it.
    fn verified_version(&self, stamp: &FileHandleStamp, digest: &str, now_ns: i128) -> String {
        let mut racy = self.racy();
        let Some((same_content, settled)) = racy
            .as_ref()
            .filter(|r| Some(r.modified_ns) == stamp.modified_ns && r.size == stamp.size)
            .map(|r| (r.digest == digest, now_ns - r.modified_ns >= RACY_WINDOW_NS))
        else {
            return stamp_version(stamp);
        };
        if !same_content {
            return salted_version(stamp, digest);
        }
        // Past the window, a later edit must move the mtime: stop re-reading.
        if settled {
            *racy = None;
        }
        stamp_version(stamp)
    }
}

static HANDLE_REGISTRY: OnceLock<Mutex<HashMap<RegistryKey, Arc<RegisteredHandle>>>> =
    OnceLock::new();

fn registry() -> std::sync::MutexGuard<'static, HashMap<RegistryKey, Arc<RegisteredHandle>>> {
    HANDLE_REGISTRY
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// A file picked again in the same scope keeps its handle, so every opener edits one document.
fn register(scope: Scope<'_>, opened: OpenedFileHandle) -> (String, Arc<RegisteredHandle>) {
    let mut handles = registry();
    let probe = scope.key("");
    if let Some((key, entry)) = handles.iter().find(|(key, entry)| {
        key.appid == probe.appid
            && key.session_id == probe.session_id
            && key.plugin_id == probe.plugin_id
            && entry.grant == opened.grant
    }) {
        return (key.id.clone(), entry.clone());
    }
    let id = Uuid::new_v4().to_string();
    let entry = Arc::new(RegisteredHandle::new(opened));
    handles.insert(scope.key(&id), entry.clone());
    (id, entry)
}

fn lookup(scope: Scope<'_>, id: &str) -> Option<Arc<RegisteredHandle>> {
    registry().get(&scope.key(id)).cloned()
}

fn clear_session_handles(appid: &str, session_id: u64) {
    registry().retain(|k, _| k.appid != appid || k.session_id != session_id);
}

/// Drops a session's handles when its Logic context shuts down.
#[derive(Clone)]
struct FileHandleSessionScope {
    appid: String,
    session_id: u64,
}

impl JSContextService for FileHandleSessionScope {
    fn on_shutdown(&self) {
        clear_session_handles(&self.appid, self.session_id);
    }
}

fn register_handle(
    ctx: &JSContext,
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    opened: OpenedFileHandle,
) -> (String, Arc<RegisteredHandle>) {
    if ctx.get_service::<FileHandleSessionScope>().is_none() {
        ctx.set_service(FileHandleSessionScope {
            appid: lxapp.appid.clone(),
            session_id: lxapp.session_id(),
        });
    }
    register(Scope::of(lxapp, plugin_id), opened)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(&mut out, "{b:02x}");
            out
        })
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn file_sha256_hex(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex(&hasher.finalize()))
}

fn wall_now_ns() -> i128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i128)
}

fn version_hasher(stamp: &FileHandleStamp) -> Sha256 {
    let mut hasher = Sha256::new();
    hasher.update(b"lx-fh-v1\0");
    hasher.update(stamp.size.to_le_bytes());
    if let Some(ns) = stamp.modified_ns {
        hasher.update(b"m");
        hasher.update(ns.to_le_bytes());
    }
    if let Some(fid) = &stamp.file_id {
        hasher.update(b"i");
        hasher.update(fid.as_bytes());
    }
    if let Some(d) = &stamp.digest {
        hasher.update(b"d");
        hasher.update(d.as_bytes());
    }
    hasher
}

/// The version is a function of the stamp alone, so it holds however long ago it was observed.
fn stamp_version(stamp: &FileHandleStamp) -> String {
    hex(&version_hasher(stamp).finalize()[..16])
}

fn salted_version(stamp: &FileHandleStamp, digest: &str) -> String {
    let mut hasher = version_hasher(stamp);
    hasher.update(b"c");
    hasher.update(digest.as_bytes());
    hex(&hasher.finalize()[..16])
}

/// Reads the whole file and records the observation; returns bytes, stamp and version.
async fn read_observed<P: FileHandles + ?Sized>(
    platform: &P,
    entry: &RegisteredHandle,
    now_ns: i128,
) -> Result<(Vec<u8>, FileHandleStamp, String), Error> {
    let (bytes, stamp) =
        lingxia_service::file::read_file_handle(platform, &entry.grant, FILE_HANDLE_MAX_BYTES)
            .await?;
    entry.observe(&stamp, now_ns, || Some(sha256_hex(&bytes)));
    let version = stamp_version(&stamp);
    Ok((bytes, stamp, version))
}

/// Current stamp and version; re-reads only while a racy observation matches the stamp.
async fn current_version<P: FileHandles + ?Sized>(
    platform: &P,
    entry: &RegisteredHandle,
    now_ns: i128,
) -> Result<(FileHandleStamp, String), Error> {
    let stamp = lingxia_service::file::stat_file_handle(platform, &entry.grant).await?;
    if !entry.needs_verify(&stamp) {
        let version = stamp_version(&stamp);
        return Ok((stamp, version));
    }
    let (bytes, stamp) =
        lingxia_service::file::read_file_handle(platform, &entry.grant, FILE_HANDLE_MAX_BYTES)
            .await?;
    let version = entry.verified_version(&stamp, &sha256_hex(&bytes), now_ns);
    Ok((stamp, version))
}

#[derive(Debug, PartialEq, Eq)]
enum WriteOutcome {
    Saved(String),
    Conflict(String),
}

async fn write_checked<P: FileHandles + ?Sized>(
    platform: &P,
    entry: &RegisteredHandle,
    bytes: Vec<u8>,
    base_version: Option<&str>,
    now_ns: i128,
) -> Result<WriteOutcome, Error> {
    if let Some(expected) = base_version {
        let (_, current) = current_version(platform, entry, now_ns).await?;
        if current != expected {
            return Ok(WriteOutcome::Conflict(current));
        }
    }
    let digest = sha256_hex(&bytes);
    let stamp = lingxia_service::file::replace_file_handle(platform, &entry.grant, bytes).await?;
    entry.observe(&stamp, now_ns, || Some(digest));
    Ok(WriteOutcome::Saved(stamp_version(&stamp)))
}

fn mime_from_name(name: &str) -> String {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("md" | "markdown") => "text/markdown",
        Some("txt") => "text/plain",
        Some("json") => "application/json",
        Some("html" | "htm") => "text/html",
        Some("css") => "text/css",
        Some("js" | "mjs") => "text/javascript",
        Some("ts") => "text/typescript",
        Some("csv") => "text/csv",
        Some("xml") => "application/xml",
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// A handle's grant as a dialog's initial location: a path grant opens its folder; a platform
/// grant goes to the platform picker, which opens the file's folder where it can.
fn start_in_for_grant(grant: FileHandleGrant) -> DialogStartIn {
    let path = Path::new(&grant.0);
    if path.is_absolute()
        && let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
    {
        return DialogStartIn::Path(parent.to_path_buf());
    }
    DialogStartIn::Grant(grant)
}

fn stamp_to_js(ctx: &JSContext, stamp: &FileHandleStamp, version: &str) -> JSResult<JSObject> {
    let obj = JSObject::new(ctx);
    obj.set("name", stamp.name.as_str())?;
    obj.set("size", stamp.size as f64)?;
    if let Some(ns) = stamp.modified_ns {
        obj.set("modifiedAt", (ns / 1_000_000) as f64)?;
    }
    obj.set("version", version)?;
    obj.set("writable", stamp.writable)?;
    if let Some(location) = &stamp.location {
        obj.set("location", location.as_str())?;
    }
    Ok(obj)
}

/// A person's file granted for in-place reading and writing in this launch. Holds no open descriptor
/// between calls, and never caches a mutable `version` on the object itself.
#[js_class(clone)]
pub(crate) struct JSFileHandle {
    lxapp: Weak<LxApp>,
    id: String,
    entry: Arc<RegisteredHandle>,
}

impl JSFileHandle {
    fn new(lxapp: &Arc<LxApp>, id: String, entry: Arc<RegisteredHandle>) -> Self {
        Self {
            lxapp: Arc::downgrade(lxapp),
            id,
            entry,
        }
    }

    fn lxapp(&self) -> JSResult<Arc<LxApp>> {
        self.lxapp
            .upgrade()
            .ok_or_else(|| js_internal_error("FileHandle runtime no longer active"))
    }
}

/// A person's file granted for in-place reading and writing in this launch. Holds no open descriptor
/// between calls, and never caches a mutable `version` on the object itself.
#[js_class(rename = "FileHandle")]
impl JSFileHandle {
    #[js_method(constructor, private)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_NOT_SUPPORTED,
            "Use lx.pick.file({ mode: 'readwrite' }), lx.pick.saveFile, or lx.fs.handle",
        )
        .with_name("TypeError")
        .into())
    }

    /// Opaque handle id; never a path or URI. Valid for this launch.
    #[js_method(getter)]
    fn id(&self) -> String {
        self.id.clone()
    }

    /// File name when the handle was created; `stat()` reports the current name.
    #[js_method(getter)]
    fn name(&self) -> String {
        self.entry.name.clone()
    }

    /// MIME type reported by the provider or derived from `name`'s extension.
    #[js_method(getter, rename = "type")]
    fn mime_type(&self) -> String {
        self.entry.mime_type.clone()
    }

    /// Query current metadata without reading content: the check to run when the window regains focus.
    ///
    /// @throws {E_NOT_FOUND} The file is gone.
    /// @throws {E_PERMISSION_DENIED} `reason` `'accessRevoked'`: the OS revoked access.
    /// @throws {E_IO} The provider failed.
    #[js_method(ts_return = "Promise<FileHandleStats>")]
    async fn stat(&self, ctx: JSContext) -> JSResult<JSObject> {
        let lxapp = self.lxapp()?;
        let (stamp, version) = current_version(&*lxapp.platform, &self.entry, wall_now_ns())
            .await
            .map_err(js_error)?;
        stamp_to_js(&ctx, &stamp, &version)
    }

    /// Read the whole file as strict UTF-8 text (up to 16 MiB), paired atomically with its version and writability.
    ///
    /// @throws {E_INVALID_DATA} The file is not UTF-8.
    /// @throws {E_QUOTA} The file exceeds 16 MiB: `reason` `'fileTooLarge'`.
    /// @throws {E_NOT_FOUND} The file is gone.
    /// @throws {E_PERMISSION_DENIED} `reason` `'accessRevoked'`: the OS revoked access.
    /// @throws {E_IO} Reading failed, or another program modified the file mid-read twice in a row.
    #[js_method(rename = "readText", ts_return = "Promise<FileHandleTextResult>")]
    async fn read_text(&self, ctx: JSContext) -> JSResult<JSObject> {
        let lxapp = self.lxapp()?;
        let (bytes, stamp, version) = read_observed(&*lxapp.platform, &self.entry, wall_now_ns())
            .await
            .map_err(js_error)?;
        let text = String::from_utf8(bytes).map_err(|err| {
            js_error(Error::invalid_data(format!(
                "FileHandle.readText invalid utf8 data: {err}"
            )))
        })?;
        let obj = JSObject::new(&ctx);
        obj.set("text", text)?;
        obj.set("version", version)?;
        obj.set("writable", stamp.writable)?;
        Ok(obj)
    }

    /// Read the whole file as bytes (up to 16 MiB), paired atomically with its version and writability.
    ///
    /// @throws {E_QUOTA} The file exceeds 16 MiB: `reason` `'fileTooLarge'`.
    /// @throws {E_NOT_FOUND} The file is gone.
    /// @throws {E_PERMISSION_DENIED} `reason` `'accessRevoked'`: the OS revoked access.
    /// @throws {E_IO} Reading failed, or another program modified the file mid-read twice in a row.
    #[js_method(rename = "readBytes", ts_return = "Promise<FileHandleBytesResult>")]
    async fn read_bytes(&self, ctx: JSContext) -> JSResult<JSObject> {
        let lxapp = self.lxapp()?;
        let (bytes, stamp, version) = read_observed(&*lxapp.platform, &self.entry, wall_now_ns())
            .await
            .map_err(js_error)?;
        let len = bytes.len();
        let buffer = JSArrayBuffer::from_bytes_owned(&ctx, bytes)?;
        let typed: JSTypedArray = JSTypedArray::from_array_buffer(&ctx, buffer, 0, Some(len))?;
        let obj = JSObject::new(&ctx);
        obj.set("bytes", typed)?;
        obj.set("version", version)?;
        obj.set("writable", stamp.writable)?;
        Ok(obj)
    }

    /// Replace the whole file. With `baseVersion`, a file whose current version differs from
    /// `baseVersion` is left untouched and the call resolves `{ outcome: 'conflict', version }`; with
    /// `{ overwrite: true }`, replaces unconditionally. Conflict protection is best-effort: checking
    /// the version and replacing the file are separate OS operations, not an atomic transaction.
    ///
    /// @throws {E_PERMISSION_DENIED} `reason` `'fileReadOnly'` or `'accessRevoked'`.
    /// @throws {E_NOT_FOUND} The file is gone.
    /// @throws {E_QUOTA} `data` exceeds 16 MiB: `reason` `'fileTooLarge'`.
    /// @throws {E_IO} The write failed, another program locks the file, or the device is full (`reason` `'storageFull'`, `data` a `StorageFullErrorData`).
    #[js_method(
        ts_params = "data: string | BinaryFileData, options: FileHandleWriteOptions",
        ts_return = "Promise<FileHandleWriteResult>"
    )]
    async fn write(&self, ctx: JSContext, data: JSValue, options: JSObject) -> JSResult<JSObject> {
        let lxapp = self.lxapp()?;
        let base_version = match options.get::<_, JSValue>("baseVersion") {
            Ok(v) if !v.is_undefined() => {
                if !v.is_string() {
                    return Err(js_invalid_parameter_error(
                        "FileHandle.write baseVersion must be a non-empty string",
                    ));
                }
                let s = v.to_rust::<String>().map_err(|_| {
                    js_invalid_parameter_error(
                        "FileHandle.write baseVersion must be a non-empty string",
                    )
                })?;
                if s.trim().is_empty() {
                    return Err(js_invalid_parameter_error(
                        "FileHandle.write baseVersion must be a non-empty string",
                    ));
                }
                Some(s)
            }
            _ => None,
        };
        let overwrite = match options.get::<_, JSValue>("overwrite") {
            Ok(v) if !v.is_undefined() => {
                if !v.is_boolean() || !v.to_rust::<bool>().unwrap_or(false) {
                    return Err(js_invalid_parameter_error(
                        "FileHandle.write overwrite must be true when provided",
                    ));
                }
                true
            }
            _ => false,
        };
        if base_version.is_some() == overwrite {
            return Err(js_invalid_parameter_error(
                "FileHandle.write requires either baseVersion or overwrite: true, not both",
            ));
        }

        let bytes = crate::fs::js_value_to_bytes(data, None, "FileHandle.write")?;
        if bytes.len() as u64 > FILE_HANDLE_MAX_BYTES {
            return Err(js_error(
                Error::new(
                    lingxia_error::code::QUOTA,
                    "FileHandle.write data exceeds 16 MiB limit",
                )
                .with_reason("fileTooLarge"),
            ));
        }
        let outcome = write_checked(
            &*lxapp.platform,
            &self.entry,
            bytes,
            base_version.as_deref(),
            wall_now_ns(),
        )
        .await
        .map_err(js_error)?;
        let (outcome, version) = match outcome {
            WriteOutcome::Saved(version) => ("saved", version),
            WriteOutcome::Conflict(version) => ("conflict", version),
        };
        let obj = JSObject::new(&ctx);
        obj.set("outcome", outcome)?;
        obj.set("version", version)?;
        Ok(obj)
    }
}

pub(crate) fn instantiate_handle(
    ctx: &JSContext,
    lxapp: &Arc<LxApp>,
    id: String,
    entry: Arc<RegisteredHandle>,
) -> JSResult<JSObject> {
    let class = Class::lookup::<JSFileHandle>(ctx)?;
    Ok(class.instance(JSFileHandle::new(lxapp, id, entry)))
}

/// Return the `FileHandle` registered under `id` without accessing the underlying file.
///
/// @throws {E_INVALID_ARG} An empty `id`.
/// @throws {E_NOT_FOUND} No handle with `id` is registered for this lxapp.
pub(crate) async fn fs_handle(ctx: JSContext, id: String) -> JSResult<JSObject> {
    fs_handle_scoped(ctx, None, id).await
}

pub(crate) async fn fs_handle_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    id: String,
) -> JSResult<JSObject> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(js_invalid_parameter_error(
            "fs.handle requires a non-empty id",
        ));
    }
    let lxapp = LxApp::from_ctx(&ctx)?;
    let entry = lookup(Scope::of(&lxapp, plugin_id.as_deref()), trimmed).ok_or_else(|| {
        js_error(Error::not_found(format!(
            "no FileHandle registered for id '{trimmed}'"
        )))
    })?;
    instantiate_handle(&ctx, &lxapp, trimmed.to_string(), entry)
}

fn present(value: Option<JSValue>) -> Option<JSValue> {
    value.filter(|v| !v.is_undefined() && !v.is_null())
}

fn start_in_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    value: &JSValue,
) -> JSResult<Option<String>> {
    let raw = value.clone().to_rust::<String>().unwrap_or_default();
    let resolved = crate::fs::resolve_dialog_start_in(lxapp, plugin_id, &raw)?;
    Ok(Some(resolved).filter(|p| !p.is_empty()))
}

/// `startIn` of the read-only pickers: a `ManagedPath` only.
pub(crate) fn resolve_start_in_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    value: Option<JSValue>,
    api_name: &str,
) -> JSResult<Option<String>> {
    match present(value) {
        None => Ok(None),
        Some(val) if val.is_string() => start_in_path(lxapp, plugin_id, &val),
        Some(_) => Err(js_invalid_parameter_error(format!(
            "{api_name} startIn must be a ManagedPath"
        ))),
    }
}

/// `startIn` of the editable picker and `saveFile`: a `ManagedPath`, or a `FileHandle` whose
/// folder the dialog opens in.
pub(crate) fn resolve_start_in(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    value: Option<JSValue>,
    api_name: &str,
) -> JSResult<Option<DialogStartIn>> {
    let Some(val) = present(value) else {
        return Ok(None);
    };
    if val.is_string() {
        return Ok(
            start_in_path(lxapp, plugin_id, &val)?.map(|p| DialogStartIn::Path(PathBuf::from(p)))
        );
    }
    if let Some(obj) = val.into_object()
        && let Ok(id_val) = obj.get::<_, JSValue>("id")
        && id_val.is_string()
        && let Ok(id) = id_val.to_rust::<String>()
        && let Some(entry) = lookup(Scope::of(lxapp, plugin_id), &id)
    {
        return Ok(Some(start_in_for_grant(entry.grant.clone())));
    }
    Err(js_invalid_parameter_error(format!(
        "{api_name} startIn must be a ManagedPath or a registered FileHandle"
    )))
}

pub(crate) async fn pick_editable_file_scoped(
    ctx: &JSContext,
    plugin_id: Option<&str>,
    filters: Vec<FileDialogFilter>,
    start_in: Option<DialogStartIn>,
    signal: Option<JSObject>,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let request = OpenFileHandle {
        filters,
        start_in,
        owner: lxapp.dialog_owner(),
    };
    let app = lxapp.clone();
    let _modal_picker = lxapp.begin_modal_picker();
    let work = async move {
        lingxia_service::file::open_file_handle(&*app.platform, request)
            .await
            .map_err(|error| crate::i18n::js_refused_error(lingxia_error::code::IO, error))
    };
    let owner = crate::ui::owner_end(&lxapp);
    let result =
        crate::pick::abortable(ctx, signal, owner, work, || UserChoice::Dismissed, |_| {}).await?;

    let UserChoice::Chosen(opened) = result else {
        return canceled(ctx);
    };
    let (id, entry) = register_handle(ctx, &lxapp, plugin_id, opened);
    let handle = instantiate_handle(ctx, &lxapp, id, entry)?;
    let out = JSObject::new(ctx);
    out.set("status", "ok")?;
    out.set("file", handle)?;
    Ok(out)
}

/// Ask the person where to save a file, write its initial content there, and return a handle to
/// the saved file with the written `version`. The OS prompts before replacing an existing file.
///
/// @example
/// ```ts
/// const saved = await lx.pick.saveFile({
///   suggestedName: 'notes.md',
///   data: '# Notes\n',
/// });
/// ```
///
/// @throws {E_INVALID_ARG} An empty `suggestedName`, an unreadable `from` path, a `startIn` path outside lxapp storage, an unknown `startIn` handle, or a filter without `extensions`.
/// @throws {E_NOT_FOUND} `from` does not exist.
/// @throws {E_QUOTA} `data` exceeds 16 MiB: `reason` `'fileTooLarge'`.
/// @throws {E_ABORT} `signal` aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_IO} The picker or write failed, or the device is full (`reason` `'storageFull'`, `data` a `StorageFullErrorData`).
pub(crate) async fn pick_save_file(ctx: JSContext, options: JSObject) -> JSResult<JSObject> {
    pick_save_file_scoped(ctx, None, options).await
}

pub(crate) async fn pick_save_file_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    options: JSObject,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let suggested_name = options
        .get::<_, JSValue>("suggestedName")
        .ok()
        .filter(|v| v.is_string())
        .and_then(|v| v.to_rust::<String>().ok())
        .unwrap_or_default();
    if suggested_name.trim().is_empty() {
        return Err(js_invalid_parameter_error(
            "pick.saveFile requires a non-empty suggestedName",
        ));
    }

    let filters = crate::fs::parse_filters_from_object(&options, "pick.saveFile")?;
    let start_in = resolve_start_in(
        &lxapp,
        plugin_id.as_deref(),
        options.get::<_, JSValue>("startIn").ok(),
        "pick.saveFile",
    )?;
    let signal = present(options.get::<_, JSValue>("signal").ok()).and_then(|v| v.into_object());

    let data_val = options
        .get::<_, JSValue>("data")
        .ok()
        .filter(|v| !v.is_undefined());
    let from_val = options
        .get::<_, JSValue>("from")
        .ok()
        .filter(|v| !v.is_undefined());

    if data_val.is_some() && from_val.is_some() {
        return Err(js_invalid_parameter_error(
            "pick.saveFile accepts either data or from, not both",
        ));
    }

    let mut staged_guard: Option<PathBuf> = None;
    let payload_digest: Box<dyn FnOnce() -> Option<String>>;
    let payload = if let Some(from_v) = from_val {
        if !from_v.is_string() {
            return Err(js_invalid_parameter_error(
                "pick.saveFile from must be a ManagedPath string",
            ));
        }
        let from_str = from_v.to_rust::<String>().map_err(|_| {
            js_invalid_parameter_error("pick.saveFile from must be a ManagedPath string")
        })?;
        let (path, temp_guard) =
            crate::fs::resolve_save_from_path(&lxapp, plugin_id.as_deref(), &from_str).await?;
        staged_guard = temp_guard;
        let source = path.clone();
        payload_digest = Box::new(move || file_sha256_hex(&source));
        SavePayload::StreamFrom(path)
    } else if let Some(data_v) = data_val {
        let bytes = crate::fs::js_value_to_bytes(data_v, None, "pick.saveFile")?;
        if bytes.len() as u64 > FILE_HANDLE_MAX_BYTES {
            return Err(js_error(
                Error::new(
                    lingxia_error::code::QUOTA,
                    "pick.saveFile data exceeds 16 MiB limit",
                )
                .with_reason("fileTooLarge"),
            ));
        }
        let digest = sha256_hex(&bytes);
        payload_digest = Box::new(move || Some(digest));
        SavePayload::Bytes(bytes)
    } else {
        payload_digest = Box::new(|| Some(sha256_hex(&[])));
        SavePayload::Bytes(Vec::new())
    };

    let request = SaveFileHandle {
        suggested_name,
        filters,
        start_in,
        payload,
        owner: lxapp.dialog_owner(),
    };
    let app = lxapp.clone();
    let _modal_picker = lxapp.begin_modal_picker();
    let work = async move {
        lingxia_service::file::save_file_handle(&*app.platform, request)
            .await
            .map_err(|error| crate::i18n::js_refused_error(lingxia_error::code::IO, error))
    };
    let owner = crate::ui::owner_end(&lxapp);
    let now_ns = wall_now_ns();
    let result =
        crate::pick::abortable(&ctx, signal, owner, work, || UserChoice::Dismissed, |_| {}).await;
    // The digest may read the staged `from` copy, so register before it is removed.
    let registered = result.map(|choice| match choice {
        UserChoice::Chosen((opened, stamp)) => {
            let (id, entry) = register_handle(&ctx, &lxapp, plugin_id.as_deref(), opened);
            let version = entry.observe_saved(&stamp, now_ns, payload_digest());
            Some((id, entry, version))
        }
        UserChoice::Dismissed => None,
    });
    if let Some(temp_path) = staged_guard {
        let _ = std::fs::remove_file(temp_path);
    }
    let Some((id, entry, version)) = registered? else {
        return canceled(&ctx);
    };
    let handle = instantiate_handle(&ctx, &lxapp, id, entry)?;
    let out = JSObject::new(&ctx);
    out.set("status", "ok")?;
    out.set("file", handle)?;
    out.set("version", version)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use lingxia_platform::fake::{FakeFileHandleEntry, FakePlatform};

    const SECOND: i128 = 1_000_000_000;
    /// A whole-second mtime, as HarmonyOS and FAT report.
    const T: i128 = 1_800_000_000 * SECOND;

    fn put(platform: &FakePlatform, grant: &str, name: &str, bytes: &[u8], mtime: i128) {
        let mut entry = FakeFileHandleEntry::new(name, bytes.to_vec());
        entry.modified_ns = Some(mtime);
        platform.insert_file_handle(grant, entry);
    }

    fn handle(platform: &FakePlatform, grant: &str, bytes: &[u8], mtime: i128) -> RegisteredHandle {
        put(platform, grant, "notes.md", bytes, mtime);
        RegisteredHandle::new(opened(grant))
    }

    fn opened(grant: &str) -> OpenedFileHandle {
        OpenedFileHandle {
            grant: FileHandleGrant(grant.to_string()),
            name: "notes.md".to_string(),
            mime_type: None,
        }
    }

    fn read(platform: &FakePlatform, entry: &RegisteredHandle, now: i128) -> String {
        block_on(read_observed(platform, entry, now)).unwrap().2
    }

    fn stat(platform: &FakePlatform, entry: &RegisteredHandle, now: i128) -> String {
        block_on(current_version(platform, entry, now)).unwrap().1
    }

    fn write(
        platform: &FakePlatform,
        entry: &RegisteredHandle,
        bytes: &[u8],
        base: Option<&str>,
        now: i128,
    ) -> WriteOutcome {
        block_on(write_checked(platform, entry, bytes.to_vec(), base, now)).unwrap()
    }

    fn content(platform: &FakePlatform, entry: &RegisteredHandle) -> Vec<u8> {
        block_on(platform.read_file_handle(&entry.grant, FILE_HANDLE_MAX_BYTES))
            .unwrap()
            .0
    }

    #[test]
    fn whole_second_version_holds_long_after_a_racy_read() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/a.md", b"hello", T);
        let loaded = read(&platform, &entry, T + SECOND / 2);

        assert_eq!(stat(&platform, &entry, T + SECOND / 2 + 1), loaded);
        assert_eq!(stat(&platform, &entry, T + 10 * SECOND), loaded);
        // Verified past the window: later checks trust the stamp without re-reading.
        let reads = platform.file_handle_read_count();
        assert_eq!(stat(&platform, &entry, T + 60 * SECOND), loaded);
        assert_eq!(platform.file_handle_read_count(), reads);
        assert!(matches!(
            write(
                &platform,
                &entry,
                b"edited",
                Some(&loaded),
                T + 120 * SECOND
            ),
            WriteOutcome::Saved(_)
        ));
    }

    #[test]
    fn settled_read_never_rereads_and_ignores_renames() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/b.md", b"hello", T);
        let loaded = read(&platform, &entry, T + 5 * SECOND);
        put(&platform, "/docs/b.md", "renamed.md", b"hello", T);

        assert_eq!(stat(&platform, &entry, T + 6 * SECOND), loaded);
        assert_eq!(platform.file_handle_read_count(), 1);
    }

    #[test]
    fn same_second_same_size_edit_changes_the_version() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/c.md", b"aaaa", T);
        let loaded = read(&platform, &entry, T + SECOND / 2);
        put(&platform, "/docs/c.md", "notes.md", b"bbbb", T);

        let changed = stat(&platform, &entry, T + SECOND / 2 + 1);
        assert_ne!(changed, loaded);
        assert_eq!(stat(&platform, &entry, T + 10 * SECOND), changed);
        assert_eq!(
            write(&platform, &entry, b"mine", Some(&loaded), T + 11 * SECOND),
            WriteOutcome::Conflict(changed)
        );
        assert_eq!(content(&platform, &entry), b"bbbb");

        let reloaded = read(&platform, &entry, T + 12 * SECOND);
        assert!(matches!(
            write(&platform, &entry, b"mine", Some(&reloaded), T + 13 * SECOND),
            WriteOutcome::Saved(_)
        ));
        assert_eq!(content(&platform, &entry), b"mine");
    }

    #[test]
    fn compare_and_write_takes_only_the_current_version() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/d.md", b"v1", T);
        let v1 = read(&platform, &entry, T + 10 * SECOND);

        assert_eq!(
            write(&platform, &entry, b"lost", Some("stale"), T + 11 * SECOND),
            WriteOutcome::Conflict(v1.clone())
        );
        assert_eq!(content(&platform, &entry), b"v1");

        let WriteOutcome::Saved(v2) = write(&platform, &entry, b"v2", Some(&v1), T + 12 * SECOND)
        else {
            panic!("current baseVersion must save");
        };
        assert_ne!(v2, v1);
        assert_eq!(content(&platform, &entry), b"v2");
        assert_eq!(
            write(&platform, &entry, b"lost", Some(&v1), T + 13 * SECOND),
            WriteOutcome::Conflict(v2.clone())
        );
        assert_eq!(stat(&platform, &entry, T + 14 * SECOND), v2);
    }

    fn scope<'a>(appid: &'a str, session_id: u64, plugin_id: Option<&'static str>) -> Scope<'a> {
        Scope {
            appid,
            session_id,
            plugin_id,
        }
    }

    #[test]
    fn handles_resolve_only_in_their_own_app_session_and_plugin() {
        let (id, _) = register(scope("reg.app", 1, None), opened("/docs/e.md"));
        let (plugin_id, _) = register(scope("reg.app", 1, Some("pl")), opened("/docs/f.md"));

        assert!(lookup(scope("reg.app", 1, None), &id).is_some());
        assert!(lookup(scope("reg.app", 1, Some("pl")), &id).is_none());
        assert!(lookup(scope("reg.other", 1, None), &id).is_none());
        assert!(lookup(scope("reg.app", 2, None), &id).is_none());
        assert!(lookup(scope("reg.app", 1, Some("pl")), &plugin_id).is_some());
        assert!(lookup(scope("reg.app", 1, None), &plugin_id).is_none());
    }

    #[test]
    fn picking_an_open_file_again_returns_its_handle_in_that_scope_only() {
        let (first, entry) = register(scope("re.app", 1, None), opened("/docs/same.md"));
        let (again, again_entry) = register(scope("re.app", 1, None), opened("/docs/same.md"));
        assert_eq!(first, again);
        assert!(
            Arc::ptr_eq(&entry, &again_entry),
            "one entry keeps one version history"
        );

        let (other_file, _) = register(scope("re.app", 1, None), opened("/docs/other.md"));
        let (plugin, _) = register(scope("re.app", 1, Some("pl")), opened("/docs/same.md"));
        let (next_session, _) = register(scope("re.app", 2, None), opened("/docs/same.md"));
        assert_ne!(other_file, first);
        assert_ne!(plugin, first, "a plugin never shares the host app's handle");
        assert_ne!(next_session, first);
    }

    #[test]
    fn a_save_over_an_open_file_in_the_same_tick_still_conflicts_with_its_reader() {
        let platform = FakePlatform::default();
        put(&platform, "/docs/same-tick.md", "notes.md", b"old", T);
        let (_, entry) = register(scope("st.app", 1, None), opened("/docs/same-tick.md"));
        let loaded = read(&platform, &entry, T + SECOND / 2);

        // The save picker overwrites it within the same whole-second tick, same size.
        put(&platform, "/docs/same-tick.md", "notes.md", b"new", T);
        let (_, again) = register(scope("st.app", 1, None), opened("/docs/same-tick.md"));
        let stamp = block_on(lingxia_service::file::stat_file_handle(
            &platform,
            &again.grant,
        ))
        .unwrap();
        let saved = again.observe_saved(&stamp, T + SECOND / 2, Some(sha256_hex(b"new")));

        assert_ne!(saved, loaded, "the reader's base version no longer matches");
        assert_eq!(
            stat(&platform, &entry, T + SECOND),
            saved,
            "the file reports the saver's version"
        );
    }

    #[test]
    fn session_teardown_drops_only_that_sessions_handles() {
        let (ended, _) = register(scope("td.app", 1, None), opened("/docs/g.md"));
        let (ended_plugin, _) = register(scope("td.app", 1, Some("pl")), opened("/docs/h.md"));
        let (next, _) = register(scope("td.app", 2, None), opened("/docs/g.md"));
        let (other, _) = register(scope("td.other", 1, None), opened("/docs/g.md"));

        clear_session_handles("td.app", 1);

        assert!(lookup(scope("td.app", 1, None), &ended).is_none());
        assert!(lookup(scope("td.app", 1, Some("pl")), &ended_plugin).is_none());
        assert!(lookup(scope("td.app", 2, None), &next).is_some());
        assert!(lookup(scope("td.other", 1, None), &other).is_some());
    }

    #[test]
    fn a_path_handle_starts_dialogs_in_its_folder() {
        let file = std::env::temp_dir().join("notes.md");
        assert_eq!(
            start_in_for_grant(FileHandleGrant(file.to_string_lossy().into_owned())),
            DialogStartIn::Path(std::env::temp_dir())
        );
        let uri = FileHandleGrant("content://docs/document/1".to_string());
        assert_eq!(start_in_for_grant(uri.clone()), DialogStartIn::Grant(uri));
    }
}
