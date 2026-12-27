use crate::dialog_scope_kinds as kinds;
use crate::dismissal::{canceled, completed};
use crate::i18n::{
    js_error, js_error_from_business_code_with_detail, js_internal_error,
    js_invalid_parameter_error, js_resource_not_found_error, js_state_error,
};
use base64::{Engine as _, engine::general_purpose};
use lingxia_platform::dialog_scope::presented;
use lingxia_service::file::{
    FileDialogFilter, OpenFile, PickDirectory, PickFiles, PickedFiles, UserChoice,
};
use lxapp::LxApp;
use lxapp::lx::LxPluginScope;
use rong::{
    AnyJSTypedArray, Class, FromJSObject, HostError, IntoJSObject, JSArrayBuffer, JSContext,
    JSFunc, JSObject, JSResult, JSTypedArray, JSValue, JsonToJSValue, function::Optional, js_class,
    js_method,
};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs as tokio_fs;

mod download;
mod network_security;
pub(crate) mod storage;
mod upload;

pub(crate) use download::read_url_argument;

const READ_FILE_MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Who shows the file: the host's in-app viewer, the OS's default app for it, or the
/// in-app viewer with the OS app as fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenFileViewer {
    Auto,
    App,
    System,
}

impl OpenFileViewer {
    fn parse(raw: Option<&str>, api_name: &'static str) -> JSResult<Self> {
        match raw.map(str::trim).filter(|value| !value.is_empty()) {
            None | Some("auto") => Ok(Self::Auto),
            Some("app") => Ok(Self::App),
            Some("system") => Ok(Self::System),
            Some(other) => Err(js_error_from_business_code_with_detail(
                1002,
                format!("{api_name} viewer must be 'auto' | 'app' | 'system'; got {other}"),
            )),
        }
    }
}

fn mime_from_extension(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "pdf" => Some("application/pdf".to_string()),
        "doc" => Some("application/msword".to_string()),
        "docx" => Some(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string(),
        ),
        "ppt" => Some("application/vnd.ms-powerpoint".to_string()),
        "pptx" => Some(
            "application/vnd.openxmlformats-officedocument.presentationml.presentation".to_string(),
        ),
        "xls" => Some("application/vnd.ms-excel".to_string()),
        "xlsx" => {
            Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string())
        }
        "zip" => Some("application/zip".to_string()),
        _ => None,
    }
}

fn resolve_open_file_request(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    path: &str,
    api_name: &'static str,
) -> JSResult<OpenFile> {
    if path.is_empty() {
        return Err(js_error_from_business_code_with_detail(
            1002,
            format!("{api_name} requires path"),
        ));
    }

    let resolved_path = match plugin_id {
        Some(pid) => {
            let resolved = lxapp
                .resolve_plugin_accessible_path(pid, path.trim())
                .map_err(js_error)?;
            if !resolved.exists() {
                return Err(js_resource_not_found_error(format!("no such file: {path}")));
            }
            resolved
        }
        None => crate::media::resolve_input_file(lxapp, path)?,
    };

    Ok(OpenFile {
        mime_type: mime_from_extension(&resolved_path),
        path: resolved_path.to_string_lossy().into_owned(),
        show_menu: None,
    })
}

async fn open_file_with_viewer(
    lxapp: &LxApp,
    request: OpenFile,
    viewer: OpenFileViewer,
) -> JSResult<()> {
    crate::ui::ensure_may_show(lxapp, "openFile")?.await?;
    let runtime = &*lxapp.platform;
    // One scope for `Auto`: the in-app viewer may refuse the type before it reads a booked
    // answer, and the system viewer it falls back to is the one that shows.
    presented(
        lxapp.appid.as_str(),
        kinds::OPEN_FILE,
        Value::default,
        kinds::settled,
        || async move {
            match viewer {
                OpenFileViewer::Auto => {
                    if lingxia_service::file::preview_file(runtime, request.clone())
                        .await
                        .is_ok()
                    {
                        return Ok(());
                    }
                    lingxia_service::file::open_in_other_app(runtime, request).await
                }
                OpenFileViewer::App => lingxia_service::file::preview_file(runtime, request).await,
                OpenFileViewer::System => {
                    lingxia_service::file::open_in_other_app(runtime, request).await
                }
            }
        },
    )
    .await
    .map_err(js_error)
}

/// Open a local file for the person to read; its type comes from the path's
/// extension, or `type`. Resolves once it is shown.
///
/// @example
/// ```ts
/// await lx.openFile('lx://userdata/report.pdf');
/// await lx.openFile('lx://userdata/archive.zip', { viewer: 'system' });
/// ```
///
/// @throws {E_INVALID_ARG} An empty path, or one the lxapp may not read.
/// @throws {E_NOT_FOUND} No file at the path.
async fn open_file(ctx: JSContext, path: String, options: Optional<JSObject>) -> JSResult<()> {
    open_file_scoped(ctx, None, path, options).await
}

async fn open_file_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    path: String,
    options: Optional<JSObject>,
) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let (mut viewer, mut mime_type) = (None, None);
    if let Some(options) = options.0 {
        for key in options.keys_as::<String>()? {
            let value = options
                .get::<_, Option<String>>(key.as_str())
                .map_err(|_| {
                    js_error_from_business_code_with_detail(
                        1002,
                        format!("openFile {key} must be a string"),
                    )
                })?;
            match key.as_str() {
                "viewer" => viewer = value,
                "type" => mime_type = value,
                // `placement` is the name a surface API would use; a file has a viewer instead.
                _ => {
                    return Err(js_error_from_business_code_with_detail(
                        1002,
                        format!("openFile has no option '{key}'; it accepts 'viewer', 'type'"),
                    ));
                }
            }
        }
    }
    let viewer = OpenFileViewer::parse(viewer.as_deref(), "openFile")?;
    let mut request = resolve_open_file_request(&lxapp, plugin_id.as_deref(), &path, "openFile")?;
    if let Some(mime) = mime_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        request.mime_type = Some(mime.to_string());
    }
    open_file_with_viewer(&lxapp, request, viewer).await
}

#[derive(FromJSObject, Clone, Default)]
#[ts_skip]
struct JSFileDialogFilter {
    name: Option<String>,
    extensions: Vec<String>,
}

#[derive(FromJSObject, Clone, Default)]
#[ts_skip]
struct JSPickFileOptions {
    filters: Option<Vec<JSFileDialogFilter>>,
    #[js_name = "startIn"]
    start_in: Option<JSValue>,
    mode: Option<String>,
    signal: Option<JSObject>,
}

#[derive(FromJSObject, Clone, Default)]
#[ts_skip]
struct JSPickDirectoryOptions {
    #[js_name = "startIn"]
    start_in: Option<JSValue>,
    signal: Option<JSObject>,
}

#[derive(Default, FromJSObject)]
#[ts_skip]
struct JSFsMkdirOptions {
    recursive: Option<bool>,
}

#[derive(Default, FromJSObject)]
#[ts_skip]
struct JSFsWriteOptions {
    encoding: Option<String>,
    overwrite: Option<bool>,
}

/// `fs.copy` / `fs.rename` options: the destination and whether to replace it.
#[derive(FromJSObject)]
#[ts_skip]
struct JSFsMoveOptions {
    to: String,
    overwrite: Option<bool>,
}

#[derive(Default, FromJSObject)]
#[ts_skip]
struct JSFsRemoveOptions {
    recursive: Option<bool>,
}

/// A managed path's kind, size and times.
#[derive(Debug, Clone, IntoJSObject)]
struct FileStats {
    /// What the path is; for a `symlink` the other fields describe the link itself.
    #[ts_type = "FsEntryKind"]
    kind: String,
    /// Size in bytes.
    size: u64,
    /// Epoch milliseconds; absent where the file system does not record it.
    #[js_name = "modifiedAt"]
    last_modified_time: Option<u64>,
    /// Epoch milliseconds; absent where the file system does not record it.
    #[js_name = "accessedAt"]
    last_accessed_time: Option<u64>,
    /// Epoch milliseconds; absent where the file system does not record it.
    #[js_name = "createdAt"]
    create_time: Option<u64>,
}

#[js_class(clone)]
struct JSLxFile {
    lxapp: Weak<LxApp>,
    user_data_dir: PathBuf,
    plugin_id: Option<String>,
    path: String,
}

impl JSLxFile {
    fn new(lxapp: &Arc<LxApp>, plugin_id: Option<String>, path: String) -> Self {
        Self {
            lxapp: Arc::downgrade(lxapp),
            user_data_dir: lxapp.user_data_dir.clone(),
            plugin_id,
            path,
        }
    }

    fn lxapp(&self) -> JSResult<Arc<LxApp>> {
        let lxapp = self
            .lxapp
            .upgrade()
            .ok_or_else(|| js_internal_error("LxFile owner LxApp has been released"))?;
        if lxapp.user_data_dir != self.user_data_dir {
            return Err(js_internal_error("LxFile owner LxApp changed"));
        }
        Ok(lxapp)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ManagedPathKind {
    Temp,
    UserData,
    UserCache,
    /// A transient grant to a file/directory the user explicitly picked
    /// (lx.pick on desktop). Read-only:
    /// the readable resolver accepts it, the writable resolver does not.
    Granted,
}

#[derive(Clone, Debug)]
struct ManagedPath {
    path: PathBuf,
    kind: ManagedPathKind,
}

impl ManagedPathKind {
    fn is_app_storage(self) -> bool {
        matches!(self, Self::UserData | Self::UserCache)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Temp => "lx://temp",
            Self::UserData => "lx://userdata",
            Self::UserCache => "lx://usercache",
            Self::Granted => "granted file",
        }
    }
}

fn managed_root(lxapp: &LxApp, plugin_id: Option<&str>, kind: ManagedPathKind) -> Option<PathBuf> {
    match kind {
        ManagedPathKind::Temp | ManagedPathKind::Granted => None,
        ManagedPathKind::UserData => Some(match plugin_id {
            Some(pid) => lxapp.plugin_user_data_dir(pid),
            None => lxapp.user_data_dir.clone(),
        }),
        ManagedPathKind::UserCache => Some(match plugin_id {
            Some(pid) => lxapp.plugin_user_cache_dir(pid),
            None => lxapp.user_cache_dir.clone(),
        }),
    }
}

/// One child of a managed directory.
#[derive(Debug, Clone, IntoJSObject)]
struct DirEntry {
    /// The entry's name, one path component.
    name: String,
    /// What the entry is; a `symlink` is not followed.
    #[ts_type = "FsEntryKind"]
    kind: String,
}

fn normalize_extensions(raw: Option<Vec<String>>) -> Vec<String> {
    raw.unwrap_or_default()
        .into_iter()
        .map(|ext| ext.trim().trim_start_matches('.').to_lowercase())
        .filter(|ext| !ext.is_empty())
        .collect()
}

fn dialog_filters(
    raw: Option<Vec<JSFileDialogFilter>>,
    api_name: &str,
) -> JSResult<Vec<FileDialogFilter>> {
    raw.unwrap_or_default()
        .into_iter()
        .map(|item| {
            let extensions = normalize_extensions(Some(item.extensions));
            if extensions.is_empty() {
                return Err(js_invalid_parameter_error(format!(
                    "{api_name} each filter requires non-empty extensions"
                )));
            }
            Ok(FileDialogFilter {
                name: item.name,
                extensions,
            })
        })
        .collect()
}

pub(crate) fn parse_filters_from_object(
    options: &JSObject,
    api_name: &str,
) -> JSResult<Vec<FileDialogFilter>> {
    let raw = match options.get::<_, JSValue>("filters") {
        Ok(v) if !v.is_undefined() && !v.is_null() => v,
        _ => return Ok(Vec::new()),
    };
    let parsed: Vec<JSFileDialogFilter> = raw.to_rust().map_err(|_| {
        js_invalid_parameter_error(format!(
            "{api_name} filters must be an array of {{ name?, extensions }}"
        ))
    })?;
    dialog_filters(Some(parsed), api_name)
}

pub(crate) fn resolve_dialog_start_in(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
    api_name: &str,
) -> JSResult<String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }

    let resolved = match plugin_id {
        Some(pid) => lxapp.resolve_plugin_accessible_path(pid, trimmed),
        None => lxapp.resolve_accessible_path(trimmed),
    };
    match resolved {
        Ok(path) => Ok(path.to_string_lossy().into_owned()),
        // A picked directory's grant ends with its session; the app cannot tell, so the dialog
        // opens where it would without one. Any other path that does not resolve is the app's
        // mistake.
        Err(error) if error.code() == lingxia_error::code::NOT_FOUND => {
            if lxapp.is_ended_transient_grant(trimmed) {
                log::warn!("{api_name} startIn no longer resolves; opening at the default");
                Ok(String::new())
            } else {
                Err(js_invalid_parameter_error(format!(
                    "{api_name} startIn is not a path in lxapp storage or a directory picked this session: {trimmed}"
                )))
            }
        }
        Err(error) => Err(js_error(error)),
    }
}

/// The picked path as the lxapp sees it, and the file on disk when the core
/// can read it (not a platform reference).
fn selected_file(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
) -> JSResult<(String, Option<PathBuf>)> {
    let path = raw_path.trim();
    if path.is_empty() {
        return Err(js_internal_error("pick.file returned an empty path"));
    }

    if is_platform_file_reference(path) {
        let uri = lxapp.grant_transient_file_reference(path).map_err(|err| {
            crate::i18n::js_refused_error(
                lingxia_error::code::IO,
                lingxia_error::Error::internal(format!(
                    "pick.file failed to grant file access: {err}"
                )),
            )
        })?;
        return Ok((uri, None));
    }

    let resolved_opt = match plugin_id {
        Some(pid) => lxapp.resolve_plugin_accessible_path(pid, path).ok(),
        None => lxapp.resolve_accessible_path(path).ok(),
    };
    if let Some(resolved) = resolved_opt {
        let uri_opt = match plugin_id {
            Some(pid) => lxapp.to_plugin_uri(pid, &resolved),
            None => lxapp.to_uri(&resolved),
        };
        if let Some(uri) = uri_opt {
            return Ok((uri.into_string(), Some(resolved)));
        }
    }

    let path_ref = Path::new(path);
    if path_ref.is_absolute() {
        // A file removed between the pick and the grant is not found, not an
        // internal failure.
        let uri = lxapp
            .grant_transient_file_access(path_ref)
            .map_err(js_error)?;
        return Ok((uri.into_string(), Some(path_ref.to_path_buf())));
    }

    Err(js_internal_error(format!(
        "pick.file returned an inaccessible path: {}",
        path
    )))
}

fn is_platform_file_reference(path: &str) -> bool {
    let Some((scheme, _)) = path.split_once(':') else {
        return false;
    };
    matches!(
        scheme.to_ascii_lowercase().as_str(),
        "content" | "datashare" | "file"
    )
}

fn selected_directory_path_to_uri(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
) -> JSResult<String> {
    let path = raw_path.trim();
    if path.is_empty() {
        return Err(js_internal_error("pick.directory returned an empty path"));
    }

    // Unlike a picked file, a directory reference has no consumer: nothing
    // can list or read through a content:// or file:// tree.
    if is_platform_file_reference(path) {
        return Err(js_error_from_business_code_with_detail(
            6000,
            "pick.directory returned a platform directory reference, which no file API can read",
        ));
    }

    let resolved_opt = match plugin_id {
        Some(pid) => lxapp.resolve_plugin_accessible_path(pid, path).ok(),
        None => lxapp.resolve_accessible_path(path).ok(),
    };
    if let Some(resolved) = resolved_opt {
        let uri_opt = match plugin_id {
            Some(pid) => lxapp.to_plugin_uri(pid, &resolved),
            None => lxapp.to_uri(&resolved),
        };
        if let Some(uri) = uri_opt {
            return Ok(uri.into_string());
        }
    }

    let path_ref = Path::new(path);
    if path_ref.is_absolute() {
        return lxapp
            .grant_transient_directory_access(path_ref)
            .map(|uri| uri.into_string())
            .map_err(js_error);
    }

    Err(js_internal_error(format!(
        "pick.directory returned an inaccessible path: {}",
        path
    )))
}

// Precise correlated overloads live in `packages/lingxia-logic/typegen/logic-prelude.ts`.
async fn pick_file(ctx: JSContext, options: Optional<JSPickFileOptions>) -> JSResult<JSObject> {
    pick_file_scoped(ctx, None, options).await
}

async fn pick_file_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    options: Optional<JSPickFileOptions>,
) -> JSResult<JSObject> {
    let opts = options.0.unwrap_or_default();
    if let Some(mode) = opts.mode.as_deref() {
        if mode != "readwrite" {
            return Err(js_invalid_parameter_error(format!(
                "pick.file mode must be 'readwrite', got '{mode}'"
            )));
        }
        let lxapp = LxApp::from_ctx(&ctx)?;
        let start_in = crate::file_handle::resolve_start_in(
            &lxapp,
            plugin_id.as_deref(),
            opts.start_in,
            "pick.file",
        )?;
        let filters = dialog_filters(opts.filters, "pick.file")?;
        return crate::file_handle::pick_editable_file_scoped(
            &ctx,
            plugin_id.as_deref(),
            filters,
            start_in,
            opts.signal,
        )
        .await;
    }
    let picked = run_file_picker(&ctx, plugin_id.as_deref(), opts, false).await?;
    match picked.and_then(|files| files.into_iter().next()) {
        Some(file) => crate::pick::file_result(&ctx, &file),
        None => canceled(&ctx),
    }
}

/// Pick one or more files to read in this session.
///
/// @throws {E_INVALID_ARG} A `startIn` that is neither a path in lxapp storage nor a directory picked this session, or a filter without `extensions`.
/// @throws {E_INVALID_STATE} Another system picker is open: `reason` `'pickerOpen'`.
/// @throws {E_ABORT} `signal` aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_IO} The picker failed or returned a file the lxapp cannot read.
async fn pick_files(ctx: JSContext, options: Optional<JSPickFileOptions>) -> JSResult<JSObject> {
    pick_files_scoped(ctx, None, options).await
}

async fn pick_files_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    options: Optional<JSPickFileOptions>,
) -> JSResult<JSObject> {
    let opts = options.0.unwrap_or_default();
    if opts.mode.is_some() {
        return Err(js_invalid_parameter_error(
            "pick.files does not accept mode; use pick.file({ mode: 'readwrite' }) for editable handles",
        ));
    }
    match run_file_picker(&ctx, plugin_id.as_deref(), opts, true).await? {
        Some(files) => crate::pick::files_result(&ctx, &files),
        None => canceled(&ctx),
    }
}

/// `None` only when the user dismisses the picker; otherwise at least one
/// file. Rejects when the picker fails or returns an invalid payload.
async fn run_file_picker(
    ctx: &JSContext,
    plugin_id: Option<&str>,
    opts: JSPickFileOptions,
    multiple: bool,
) -> JSResult<Option<Vec<crate::pick::PickedFile>>> {
    let lxapp = LxApp::from_ctx(ctx)?;
    let api_name = if multiple { "pick.files" } else { "pick.file" };
    let start_in =
        crate::file_handle::resolve_start_in_path(&lxapp, plugin_id, opts.start_in, api_name)?;
    let filters = dialog_filters(opts.filters, api_name)?;

    crate::ui::wait_for_prompt(ctx, &lxapp, api_name, opts.signal.as_ref()).await?;
    let request = PickFiles {
        multiple,
        filters,
        title: None,
        start_in,
        owner: lxapp.dialog_owner(),
    };
    let app = lxapp.clone();
    let work = async move {
        // The picker's own future holds the gate: after an abort it runs on until the person
        // closes the picker.
        let _picker = app.begin_modal_picker().map_err(crate::i18n::js_error)?;
        let call = || lingxia_service::file::pick_files(&*app.platform, request);
        presented(
            &app.appid,
            kinds::PICK_FILE,
            Value::default,
            |result| {
                kinds::choice(result, |files| {
                    (kinds::first_file_name(files), String::new())
                })
            },
            call,
        )
        .await
        .map_err(|error| crate::i18n::js_refused_error(lingxia_error::code::IO, error))
    };
    let temp_dir = lxapp.temp_dir.clone();
    let owner = crate::ui::owner_end(&lxapp);
    let result = crate::pick::abortable(
        ctx,
        opts.signal,
        owner,
        work,
        || PickedFiles::Dismissed,
        move |late| {
            if let UserChoice::Chosen(entries) = late {
                let paths = entries.into_iter().map(|entry| entry.path.into());
                crate::pick::remove_copies(&temp_dir, paths);
            }
        },
    )
    .await?;

    let UserChoice::Chosen(entries) = result else {
        return Ok(None);
    };
    if entries.is_empty() {
        return Err(js_internal_error(
            "pick.file invalid payload: non-canceled result must include at least one path",
        ));
    }
    if !multiple && entries.len() != 1 {
        return Err(js_internal_error(
            "pick.file invalid payload: single selection must include exactly one path",
        ));
    }

    // The name is read from the platform entry before the grant replaces the
    // path with an opaque URI.
    entries
        .iter()
        .map(|entry| {
            let (path, local) = selected_file(&lxapp, plugin_id, &entry.path)?;
            Ok(crate::pick::PickedFile::new(
                path,
                local.as_deref(),
                Some(picked_name(entry.name.as_deref(), &entry.path)),
                entry.size,
            ))
        })
        .collect::<JSResult<Vec<_>>>()
        .map(Some)
}

/// Ask the person for a folder; resolves `canceled` only when they dismiss the picker.
/// The picked `path` is a read-only root that `lx.fs` reads and `lx.fs.copy`
/// take as `<path>/<relative>`, each segment percent-encoded; nothing outside
/// it resolves, including through a symlink.
///
/// @platform Android, HarmonyOS phones and tablets: no system folder picker, so only a `startIn` path in lxapp storage works.
/// @supports pick.directory
/// @throws {E_INVALID_ARG} A `startIn` that is neither a path in lxapp storage nor a directory picked this session.
/// @throws {E_NOT_SUPPORTED} No system folder picker and `startIn` is not a path in lxapp storage.
/// @throws {E_INVALID_STATE} Another system picker is open: `reason` `'pickerOpen'`.
/// @throws {E_ABORT} `signal` aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
async fn pick_directory(
    ctx: JSContext,
    options: Optional<JSPickDirectoryOptions>,
) -> JSResult<JSObject> {
    pick_directory_scoped(ctx, None, options).await
}

async fn pick_directory_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    options: Optional<JSPickDirectoryOptions>,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let opts = options.as_ref().cloned().unwrap_or_default();
    let start_in = crate::file_handle::resolve_start_in_path(
        &lxapp,
        plugin_id.as_deref(),
        opts.start_in,
        "pick.directory",
    )?;

    crate::ui::wait_for_prompt(&ctx, &lxapp, "pick.directory", opts.signal.as_ref()).await?;
    let request = PickDirectory {
        title: None,
        start_in,
        owner: lxapp.dialog_owner(),
    };
    let app = lxapp.clone();
    let work = async move {
        // The picker's own future holds the gate: after an abort it runs on until the person
        // closes the picker.
        let _picker = app.begin_modal_picker().map_err(crate::i18n::js_error)?;
        let call = || lingxia_service::file::pick_directory(&*app.platform, request);
        presented(
            &app.appid,
            kinds::PICK_DIRECTORY,
            Value::default,
            kinds::settled,
            call,
        )
        .await
        .map_err(|error| crate::i18n::js_refused_error(lingxia_error::code::IO, error))
    };
    let owner = crate::ui::owner_end(&lxapp);
    let result = crate::pick::abortable(
        &ctx,
        opts.signal.clone(),
        owner,
        work,
        || UserChoice::Dismissed,
        |_| {},
    )
    .await?;

    let UserChoice::Chosen(entry) = result else {
        return canceled(&ctx);
    };

    let directory = JSObject::new(&ctx);
    directory.set(
        "path",
        selected_directory_path_to_uri(&lxapp, plugin_id.as_deref(), &entry.path)?,
    )?;
    directory.set("name", picked_name(entry.name.as_deref(), &entry.path))?;
    let chosen = completed(&ctx)?;
    chosen.set("directory", directory)?;
    Ok(chosen)
}

const PICKED_NAME_FALLBACK: &str = "file";
const PICKED_NAME_MAX_BYTES: usize = 255;

/// Display name for a picked item. Display-only and untrusted: the platform
/// name wins, the tail of the platform path is the fallback, and the result is
/// always a single non-empty path component.
fn picked_name(platform_name: Option<&str>, raw_path: &str) -> String {
    platform_name
        .and_then(sanitize_picked_name)
        .or_else(|| sanitize_picked_name(raw_path))
        .unwrap_or_else(|| PICKED_NAME_FALLBACK.to_string())
}

fn sanitize_picked_name(raw: &str) -> Option<String> {
    let component = raw
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let cleaned: String = component
        .chars()
        .filter(|c| !c.is_control() && *c != ':' && !is_invisible_format_char(*c))
        .collect();
    let cleaned = cleaned.trim();
    if matches!(cleaned, "" | "." | "..") {
        return None;
    }
    let mut end = cleaned.len().min(PICKED_NAME_MAX_BYTES);
    while !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    Some(cleaned[..end].to_string())
}

/// Bidi controls can make `invoice\u{202E}fdp.exe` display as `invoiceexe.pdf`.
/// U+200C and U+200D stay: they are meaningful in emoji and several scripts.
fn is_invisible_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn system_time_millis(value: std::io::Result<SystemTime>) -> Option<u64> {
    value
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
}

fn normalize_relative_path<'a>(
    raw_path: &'a str,
    api_name: &'static str,
    field_name: &'static str,
) -> JSResult<&'a str> {
    let path = raw_path.trim();
    if path.is_empty() {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} requires {field_name}"
        )));
    }
    let path_ref = Path::new(path);
    if path_ref.is_absolute() || path.contains(':') || path.contains('\\') {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} {field_name} must be a clean relative path or supported lx:// URI"
        )));
    }
    if path
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} {field_name} must not contain empty, '.' or '..' segments"
        )));
    }
    Ok(path)
}

fn resolve_relative_managed_path(
    user_data_dir: &Path,
    raw_path: &str,
    api_name: &'static str,
    field_name: &'static str,
) -> JSResult<PathBuf> {
    let relative = normalize_relative_path(raw_path, api_name, field_name)?;
    Ok(user_data_dir.join(relative))
}

fn classify_managed_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    path: &Path,
) -> Option<ManagedPathKind> {
    fn path_starts_with_root(path: &Path, root: &Path) -> bool {
        if root.as_os_str().is_empty() {
            return false;
        }
        if path.starts_with(root) {
            return true;
        }
        if let Ok(canonical_root) = std::fs::canonicalize(root) {
            return path.starts_with(canonical_root);
        }
        false
    }

    let user_data = match plugin_id {
        Some(pid) => lxapp.plugin_user_data_dir(pid),
        None => lxapp.user_data_dir.clone(),
    };
    let user_cache = match plugin_id {
        Some(pid) => lxapp.plugin_user_cache_dir(pid),
        None => lxapp.user_cache_dir.clone(),
    };

    if path_starts_with_root(path, &lxapp.temp_dir) {
        Some(ManagedPathKind::Temp)
    } else if path_starts_with_root(path, &user_data) {
        Some(ManagedPathKind::UserData)
    } else if path_starts_with_root(path, &user_cache) {
        Some(ManagedPathKind::UserCache)
    } else {
        None
    }
}

fn is_storage_root(lxapp: &LxApp, plugin_id: Option<&str>, path: &ManagedPath) -> bool {
    match path.kind {
        ManagedPathKind::Temp | ManagedPathKind::Granted => false,
        ManagedPathKind::UserData => match plugin_id {
            Some(pid) => path.path == lxapp.plugin_user_data_dir(pid),
            None => path.path == lxapp.user_data_dir,
        },
        ManagedPathKind::UserCache => match plugin_id {
            Some(pid) => path.path == lxapp.plugin_user_cache_dir(pid),
            None => path.path == lxapp.user_cache_dir,
        },
    }
}

fn ensure_managed_path_kind_allowed(
    kind: ManagedPathKind,
    api_name: &'static str,
    field_name: &'static str,
    allow_temp: bool,
    allow_usercache: bool,
) -> JSResult<()> {
    if kind == ManagedPathKind::Temp && !allow_temp {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} {field_name} must not target lx://temp"
        )));
    }
    if kind == ManagedPathKind::UserCache && !allow_usercache {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} {field_name} must not target lx://usercache"
        )));
    }
    Ok(())
}

fn resolve_managed_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
    api_name: &'static str,
    field_name: &'static str,
    allow_temp: bool,
    allow_usercache: bool,
    require_child: bool,
) -> JSResult<ManagedPath> {
    // Read-only callers accept transient grants; writers never do.
    let allow_granted = !require_child;
    let path = raw_path.trim();
    if path.starts_with("lx://") {
        let resolved = match plugin_id {
            Some(pid) => lxapp.resolve_plugin_accessible_path(pid, path),
            None => lxapp.resolve_accessible_path(path),
        }
        .map_err(js_error)?;
        // A picked directory can contain this lxapp's own storage; a path
        // reached through the grant stays read-only even then.
        let classified = if is_directory_grant_child(path) {
            None
        } else {
            classify_managed_path(lxapp, plugin_id, &resolved)
        };
        let kind = match classified {
            Some(kind) => kind,
            // The URI resolved (so the lxapp may access this path) but it is
            // not under managed storage: a transient grant to a file the
            // user explicitly picked (lx.pick on desktop).
            None if allow_granted => ManagedPathKind::Granted,
            None => {
                return Err(js_invalid_parameter_error(format!(
                    "{api_name} {field_name} must target LingXia-managed storage"
                )));
            }
        };
        ensure_managed_path_kind_allowed(kind, api_name, field_name, allow_temp, allow_usercache)?;
        let path = ManagedPath {
            path: resolved,
            kind,
        };
        if require_child && is_storage_root(lxapp, plugin_id, &path) {
            return Err(js_invalid_parameter_error(format!(
                "{api_name} {field_name} must reference a path under {}",
                kind.label()
            )));
        }
        return Ok(path);
    }

    let user_data_dir = match plugin_id {
        Some(pid) => lxapp.plugin_user_data_dir(pid),
        None => lxapp.user_data_dir.clone(),
    };
    Ok(ManagedPath {
        path: resolve_relative_managed_path(&user_data_dir, path, api_name, field_name)?,
        kind: ManagedPathKind::UserData,
    })
}

/// `lx://temp/<token>/<relative>`, the only multi-segment `lx://temp` form.
pub(crate) fn is_directory_grant_child(path: &str) -> bool {
    path.strip_prefix("lx://temp/")
        .is_some_and(|rest| rest.trim_matches('/').contains('/'))
}

/// A granted reference can still point at a file that was deleted or revoked since.
async fn platform_reference_exists(lxapp: &LxApp, reference: String) -> bool {
    let grant = lingxia_platform::traits::file_handle::FileHandleGrant(reference);
    lingxia_service::file::stat_file_handle(&*lxapp.platform, &grant)
        .await
        .is_ok()
}

enum ReadableSource {
    Managed(ManagedPath),
    PlatformRef(String),
}

struct ScratchFileGuard(PathBuf);

impl Drop for ScratchFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn resolve_readable_source(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
    api_name: &'static str,
    field_name: &'static str,
) -> JSResult<ReadableSource> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} requires {field_name}"
        )));
    }
    if crate::share::is_platform_file_reference(trimmed)
        && lxapp.has_transient_file_reference(trimmed)
    {
        return Ok(ReadableSource::PlatformRef(trimmed.to_string()));
    }
    resolve_readable_path(lxapp, plugin_id, trimmed, api_name, field_name)
        .map(ReadableSource::Managed)
}

fn resolve_readable_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
    api_name: &'static str,
    field_name: &'static str,
) -> JSResult<ManagedPath> {
    let path = raw_path.trim();
    if path.is_empty() {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} requires {field_name}"
        )));
    }
    resolve_managed_path(
        lxapp, plugin_id, path, api_name, field_name, true, true, false,
    )
}

fn resolve_writable_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
    api_name: &'static str,
    field_name: &'static str,
) -> JSResult<ManagedPath> {
    resolve_managed_path(
        lxapp, plugin_id, raw_path, api_name, field_name, false, true, true,
    )
}

pub(crate) fn resolve_writable_file_path(
    lxapp: &LxApp,
    raw_path: &str,
    api_name: &'static str,
    field_name: &'static str,
    allow_temp: bool,
) -> JSResult<PathBuf> {
    let path = resolve_managed_path(
        lxapp, None, raw_path, api_name, field_name, allow_temp, true, true,
    )?;
    ensure_no_symlink_ancestors(lxapp, None, &path, api_name, field_name)?;
    match std::fs::symlink_metadata(&path.path) {
        Ok(metadata) if metadata.file_type().is_file() => {}
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(js_invalid_parameter_error(format!(
                "{api_name} {field_name} must not target a symlink"
            )));
        }
        Ok(_) => {
            return Err(js_invalid_parameter_error(format!(
                "{api_name} {field_name} must target a regular file"
            )));
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(js_internal_error(format!(
                "{api_name} failed to inspect {field_name}: {err}"
            )));
        }
    }
    Ok(path.path)
}

fn entry_kind(file_type: std::fs::FileType) -> &'static str {
    if file_type.is_symlink() {
        "symlink"
    } else if file_type.is_dir() {
        "directory"
    } else {
        "file"
    }
}

fn file_stats(metadata: std::fs::Metadata) -> FileStats {
    let file_type = metadata.file_type();
    FileStats {
        kind: entry_kind(file_type).to_string(),
        size: metadata.len(),
        last_modified_time: system_time_millis(metadata.modified()),
        last_accessed_time: system_time_millis(metadata.accessed()),
        create_time: system_time_millis(metadata.created()),
    }
}

fn ensure_not_exists(path: &Path, api_name: &'static str) -> JSResult<()> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(already_exists(format!(
            "{api_name} destination already exists"
        )));
    }
    Ok(())
}

fn already_exists(detail: String) -> rong::RongJSError {
    rong::HostError::new(rong::error::E_ALREADY_EXISTS, detail).into()
}

fn ensure_no_symlink_ancestors(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    managed: &ManagedPath,
    api_name: &'static str,
    field_name: &'static str,
) -> JSResult<()> {
    let Some(root) = managed_root(lxapp, plugin_id, managed.kind) else {
        return Ok(());
    };
    let Ok(relative) = managed.path.strip_prefix(&root) else {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} {field_name} must stay inside {}",
            managed.kind.label()
        )));
    };
    let mut current = root;
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        if components.peek().is_none() {
            break;
        }
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(js_invalid_parameter_error(format!(
                    "{api_name} {field_name} must not pass through a symlink"
                )));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
            Err(err) => {
                return Err(js_internal_error(format!(
                    "{api_name} failed to inspect {field_name}: {err}"
                )));
            }
        }
    }
    Ok(())
}

fn symlink_metadata(managed: &ManagedPath, api_name: &'static str) -> JSResult<std::fs::Metadata> {
    std::fs::symlink_metadata(&managed.path).map_err(|err| filesystem_error(err, api_name))
}

/// "Does this file exist?" is the most common question asked of the filesystem
/// and its answer is not an internal error. Map the outcomes a caller can act
/// on; keep `E_INTERNAL` for the ones that really are our fault.
fn filesystem_error(err: std::io::Error, api_name: &'static str) -> rong::RongJSError {
    match err.kind() {
        std::io::ErrorKind::NotFound => {
            js_resource_not_found_error(format!("{api_name}: no such file or directory"))
        }
        // 3000-range business codes surface as E_PERMISSION_DENIED.
        std::io::ErrorKind::PermissionDenied => {
            js_error_from_business_code_with_detail(3000, format!("{api_name}: permission denied"))
        }
        _ => js_error(lingxia_error::Error::io(format!(
            "{api_name} failed: {err}"
        ))),
    }
}

fn mark_usercache_access(path: &ManagedPath) {
    if path.kind == ManagedPathKind::UserCache {
        lxapp::touch_access_time(&path.path);
    }
}

fn cleanup_usercache_preserving(lxapp: &LxApp, preserve: Option<&Path>) {
    lingxia_service::storage::cleanup_usercache_preserving(&lxapp.user_cache_dir, preserve);
}

fn finish_write(lxapp: &LxApp, destination: &ManagedPath) {
    if destination.kind == ManagedPathKind::UserCache {
        mark_usercache_access(destination);
        cleanup_usercache_preserving(lxapp, Some(&destination.path));
    }
}

fn ensure_write_quota(
    lxapp: &LxApp,
    destination: &ManagedPath,
    incoming_bytes: u64,
    source: Option<&ManagedPath>,
    is_move: bool,
) -> JSResult<()> {
    let same_storage_move = is_move && source.is_some_and(|source| source.kind == destination.kind);
    let removed_source = if is_move {
        source.map(|source| source.path.as_path())
    } else {
        None
    };
    if !same_storage_move {
        match destination.kind {
            ManagedPathKind::UserData => storage::ensure_userdata_quota_with_removed(
                &lxapp.user_data_dir,
                &destination.path,
                incoming_bytes,
                removed_source,
            ),
            ManagedPathKind::UserCache => match source
                .filter(|source| source.kind == ManagedPathKind::UserCache)
                .map(|source| source.path.as_path())
            {
                Some(source_path) => storage::ensure_usercache_quota_preserving(
                    &lxapp.user_cache_dir,
                    &destination.path,
                    incoming_bytes,
                    removed_source,
                    &[source_path],
                ),
                None => storage::ensure_usercache_quota(
                    &lxapp.user_cache_dir,
                    &destination.path,
                    incoming_bytes,
                    removed_source,
                ),
            },
            ManagedPathKind::Temp => Err(storage::StorageQuotaError::exceeded(
                storage::Quota::Temp,
                Some(lingxia_service::storage::temp_used_bytes(&lxapp.temp_dir)),
                Some(incoming_bytes),
            )),
            // The writable resolver never yields grants (allow_granted is
            // derived from !require_child), so a granted destination cannot
            // reach quota accounting.
            ManagedPathKind::Granted => unreachable!("granted paths are read-only"),
        }
        .map_err(storage::quota_error_to_js)?;
    }

    let app_storage_incoming = if is_move
        && source.is_some_and(|source| source.kind.is_app_storage())
        && destination.kind.is_app_storage()
    {
        0
    } else {
        incoming_bytes
    };
    if app_storage_incoming > 0 {
        let mut keep_cache_paths = Vec::with_capacity(2);
        if destination.kind == ManagedPathKind::UserCache {
            keep_cache_paths.push(destination.path.as_path());
        }
        if let Some(source) = source.filter(|source| source.kind == ManagedPathKind::UserCache) {
            keep_cache_paths.push(source.path.as_path());
        }
        storage::ensure_app_storage_quota_preserving_many(
            &lxapp.user_data_dir,
            &lxapp.user_cache_dir,
            &destination.path,
            app_storage_incoming,
            &keep_cache_paths,
        )
        .map_err(storage::quota_error_to_js)?;
    }
    Ok(())
}

fn decode_encoding(raw: Option<&str>, api_name: &'static str) -> JSResult<Option<&'static str>> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some("utf8") | Some("utf-8") => Ok(Some("utf8")),
        Some("base64") => Ok(Some("base64")),
        Some(_) => Err(js_invalid_parameter_error(format!(
            "{api_name} encoding must be utf8 or base64"
        ))),
    }
}

pub(crate) async fn resolve_save_from_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
) -> JSResult<(PathBuf, Option<PathBuf>)> {
    match resolve_readable_source(lxapp, plugin_id, raw_path, "pick.saveFile", "from")? {
        ReadableSource::Managed(path) => {
            ensure_no_symlink_ancestors(lxapp, plugin_id, &path, "pick.saveFile", "from")?;
            let meta = symlink_metadata(&path, "pick.saveFile")?;
            if !meta.file_type().is_file() {
                return Err(js_invalid_parameter_error(
                    "pick.saveFile from must reference a file",
                ));
            }
            mark_usercache_access(&path);
            Ok((path.path, None))
        }
        ReadableSource::PlatformRef(reference) => {
            let scratch = lxapp
                .temp_output_path("save-from", None)
                .map_err(js_error)?;
            if let Err(err) = lingxia_service::file::read_file_reference(
                &*lxapp.platform,
                &reference,
                &scratch,
                None,
            )
            .await
            {
                let _ = std::fs::remove_file(&scratch);
                return Err(js_error(err));
            }
            Ok((scratch.clone(), Some(scratch)))
        }
    }
}

pub(crate) fn js_value_to_bytes(
    value: JSValue,
    encoding: Option<&str>,
    api_name: &'static str,
) -> JSResult<Vec<u8>> {
    if value.is_string() {
        let text = value.to_rust::<String>()?;
        return match decode_encoding(encoding, api_name)? {
            Some("base64") => general_purpose::STANDARD.decode(text).map_err(|err| {
                js_invalid_parameter_error(format!("{api_name} invalid base64 data: {err}"))
            }),
            _ => Ok(text.into_bytes()),
        };
    }
    if encoding.is_some() {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} encoding is only valid for string data"
        )));
    }
    if value.is_array_buffer() {
        let buffer = value.to_rust::<JSArrayBuffer>().map_err(|_| {
            js_invalid_parameter_error(format!("{api_name} data must be ArrayBuffer"))
        })?;
        return Ok(buffer.as_bytes().to_vec());
    }
    if let Some(obj) = value.into_object()
        && let Some(typed_array) = AnyJSTypedArray::from_object(obj)
        && let Some(bytes) = typed_array.as_bytes()
    {
        return Ok(bytes.to_vec());
    }
    Err(js_invalid_parameter_error(format!(
        "{api_name} data must be string, ArrayBuffer, or TypedArray"
    )))
}

fn ensure_read_file_size(size: u64, api_name: &'static str) -> JSResult<()> {
    if size > READ_FILE_MAX_BYTES {
        return Err(js_invalid_parameter_error(format!(
            "{api_name} file exceeds the {} MiB limit",
            READ_FILE_MAX_BYTES / 1024 / 1024
        )));
    }
    Ok(())
}

fn read_file_bytes(path: &Path, expected_size: u64, api_name: &'static str) -> JSResult<Vec<u8>> {
    ensure_read_file_size(expected_size, api_name)?;
    let file = std::fs::File::open(path).map_err(|err| filesystem_error(err, api_name))?;
    let mut reader = file.take(READ_FILE_MAX_BYTES + 1);
    let mut bytes = Vec::with_capacity(expected_size as usize);
    reader
        .read_to_end(&mut bytes)
        .map_err(|err| filesystem_error(err, api_name))?;
    ensure_read_file_size(bytes.len() as u64, api_name)?;
    Ok(bytes)
}

async fn read_readable_file(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    raw_path: &str,
    api_name: &'static str,
) -> JSResult<Vec<u8>> {
    match resolve_readable_source(lxapp, plugin_id, raw_path, api_name, "path")? {
        ReadableSource::Managed(path) => {
            ensure_no_symlink_ancestors(lxapp, plugin_id, &path, api_name, "path")?;
            let metadata = symlink_metadata(&path, api_name)?;
            if !metadata.file_type().is_file() {
                return Err(js_invalid_parameter_error(format!(
                    "{api_name} path must reference a file"
                )));
            }
            mark_usercache_access(&path);
            read_file_bytes(&path.path, metadata.len(), api_name)
        }
        ReadableSource::PlatformRef(reference) => {
            let scratch = lxapp.temp_output_path("ref-read", None).map_err(js_error)?;
            let _guard = ScratchFileGuard(scratch.clone());
            let written = lingxia_service::file::read_file_reference(
                &*lxapp.platform,
                &reference,
                &scratch,
                Some(READ_FILE_MAX_BYTES),
            )
            .await
            .map_err(js_error)?;
            read_file_bytes(&scratch, written, api_name)
        }
    }
}

/// A lazy reference to a managed path from `lx.fs.file`; nothing is read until a method runs.
#[js_class(rename = "LxFile")]
impl JSLxFile {
    #[js_method(constructor, private)]
    fn _ctor() -> JSResult<()> {
        Err(
            HostError::new(rong::error::E_NOT_SUPPORTED, "Use lx.fs.file(path)")
                .with_name("TypeError")
                .into(),
        )
    }

    /// The path supplied to `lx.fs.file`.
    #[js_method(getter)]
    fn path(&self) -> String {
        self.path.clone()
    }

    /// Read the complete file as strict UTF-8 text.
    ///
    /// @throws {E_INVALID_DATA} The file is not UTF-8.
    #[js_method]
    async fn text(&self) -> JSResult<String> {
        let lxapp = self.lxapp()?;
        let bytes =
            read_readable_file(&lxapp, self.plugin_id.as_deref(), &self.path, "LxFile.text")
                .await?;
        String::from_utf8(bytes).map_err(|err| {
            js_error(lingxia_error::Error::invalid_data(format!(
                "LxFile.text invalid utf8 data: {err}"
            )))
        })
    }

    /// Read and parse the complete file as JSON; `json<T>()` names the
    /// parsed shape, unchecked.
    ///
    /// @throws {E_INVALID_DATA} The file is not UTF-8 or not valid JSON.
    #[js_method(ts_return = "Promise<unknown>")]
    async fn json(&self, ctx: JSContext) -> JSResult<JSValue> {
        let lxapp = self.lxapp()?;
        let bytes =
            read_readable_file(&lxapp, self.plugin_id.as_deref(), &self.path, "LxFile.json")
                .await?;
        let text = String::from_utf8(bytes).map_err(|err| {
            js_error(lingxia_error::Error::invalid_data(format!(
                "LxFile.json invalid utf8 data: {err}"
            )))
        })?;
        text.as_str().json_to_js_value(&ctx).map_err(|err| {
            js_error(lingxia_error::Error::invalid_data(format!(
                "LxFile.json invalid JSON: {err}"
            )))
        })
    }

    /// Read the complete file as a Base64 string.
    #[js_method]
    async fn base64(&self) -> JSResult<String> {
        let lxapp = self.lxapp()?;
        let bytes = read_readable_file(
            &lxapp,
            self.plugin_id.as_deref(),
            &self.path,
            "LxFile.base64",
        )
        .await?;
        Ok(general_purpose::STANDARD.encode(bytes))
    }

    /// Read the complete file as bytes.
    #[js_method]
    async fn bytes(&self, ctx: JSContext) -> JSResult<JSTypedArray> {
        let lxapp = self.lxapp()?;
        let bytes = read_readable_file(
            &lxapp,
            self.plugin_id.as_deref(),
            &self.path,
            "LxFile.bytes",
        )
        .await?;
        let len = bytes.len();
        let buffer = JSArrayBuffer::from_bytes_owned(&ctx, bytes)?;
        JSTypedArray::from_array_buffer(&ctx, buffer, 0, Some(len))
    }

    /// Read the complete file as an ArrayBuffer.
    #[js_method(rename = "arrayBuffer")]
    async fn array_buffer(&self, ctx: JSContext) -> JSResult<JSArrayBuffer> {
        let lxapp = self.lxapp()?;
        let bytes = read_readable_file(
            &lxapp,
            self.plugin_id.as_deref(),
            &self.path,
            "LxFile.arrayBuffer",
        )
        .await?;
        JSArrayBuffer::from_bytes_owned(&ctx, bytes)
    }

    /// Test whether this managed path currently exists.
    #[js_method]
    async fn exists(&self) -> JSResult<bool> {
        let lxapp = self.lxapp()?;
        match resolve_readable_source(
            &lxapp,
            self.plugin_id.as_deref(),
            &self.path,
            "LxFile.exists",
            "path",
        ) {
            Ok(ReadableSource::PlatformRef(reference)) => {
                Ok(platform_reference_exists(&lxapp, reference).await)
            }
            Ok(ReadableSource::Managed(path)) => {
                if ensure_no_symlink_ancestors(
                    &lxapp,
                    self.plugin_id.as_deref(),
                    &path,
                    "LxFile.exists",
                    "path",
                )
                .is_err()
                {
                    return Ok(false);
                }
                let exists = std::fs::symlink_metadata(&path.path).is_ok();
                if exists {
                    mark_usercache_access(&path);
                }
                Ok(exists)
            }
            Err(_) => Ok(false),
        }
    }

    /// Read metadata for this managed path.
    #[js_method]
    async fn stat(&self) -> JSResult<FileStats> {
        let lxapp = self.lxapp()?;
        let path = resolve_readable_path(
            &lxapp,
            self.plugin_id.as_deref(),
            &self.path,
            "LxFile.stat",
            "path",
        )?;
        ensure_no_symlink_ancestors(
            &lxapp,
            self.plugin_id.as_deref(),
            &path,
            "LxFile.stat",
            "path",
        )?;
        let metadata = symlink_metadata(&path, "LxFile.stat")?;
        mark_usercache_access(&path);
        Ok(file_stats(metadata))
    }
}

/// LingXia-managed file access, isolated to this lxapp's storage and
/// explicitly granted paths.
fn fs_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let lx = ctx.global().get::<_, JSObject>("lx")?;
    match lx.get::<_, JSObject>("fs") {
        Ok(namespace) => Ok(namespace),
        Err(_) => {
            let namespace = JSObject::new(ctx);
            lx.set("fs", namespace.clone())?;
            Ok(namespace)
        }
    }
}

/// Create a lazy reference to a LingXia-managed path.
///
/// Relative paths resolve under `lx.fs.userData`. Creating a reference
/// does not require the path to exist.
fn fs_file(ctx: JSContext, path: String) -> JSResult<JSObject> {
    fs_file_scoped(ctx, None, path)
}

fn fs_file_scoped(ctx: JSContext, plugin_id: Option<String>, path: String) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    // Validate the namespace and traversal rules now; existence is deliberately
    // checked only by operations on the lazy reference.
    let _ = resolve_readable_source(&lxapp, plugin_id.as_deref(), &path, "fs.file", "path")?;
    let class = Class::lookup::<JSLxFile>(&ctx)?;
    Ok(class.instance(JSLxFile::new(&lxapp, plugin_id, path)))
}

/// Test whether a managed path currently exists. Never rejects: a path it may
/// not read, or one outside lxapp storage, is `false`.
async fn fs_exists(ctx: JSContext, path: String) -> JSResult<bool> {
    fs_exists_scoped(ctx, None, path).await
}

async fn fs_exists_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    path: String,
) -> JSResult<bool> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    match resolve_readable_source(&lxapp, plugin_id.as_deref(), &path, "fs.exists", "path") {
        Ok(ReadableSource::PlatformRef(reference)) => {
            Ok(platform_reference_exists(&lxapp, reference).await)
        }
        Ok(ReadableSource::Managed(path)) => {
            if ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &path, "fs.exists", "path")
                .is_err()
            {
                return Ok(false);
            }
            let exists = std::fs::symlink_metadata(&path.path).is_ok();
            if exists {
                mark_usercache_access(&path);
            }
            Ok(exists)
        }
        Err(_) => Ok(false),
    }
}

/// Read metadata for a managed path.
///
/// @throws {E_NOT_FOUND} Nothing at the path.
/// @throws {E_INVALID_ARG} An empty path, one outside lxapp storage, or one through a symlink.
/// @throws {E_PERMISSION_DENIED} The OS refused access.
async fn fs_stat(ctx: JSContext, path: String) -> JSResult<FileStats> {
    fs_stat_scoped(ctx, None, path).await
}

async fn fs_stat_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    path: String,
) -> JSResult<FileStats> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let path = resolve_readable_path(&lxapp, plugin_id.as_deref(), &path, "fs.stat", "path")?;
    ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &path, "fs.stat", "path")?;
    let metadata = symlink_metadata(&path, "fs.stat")?;
    mark_usercache_access(&path);
    Ok(file_stats(metadata))
}

/// The direct children of a managed directory.
///
/// @throws {E_NOT_FOUND} Nothing at the path.
/// @throws {E_INVALID_ARG} Not a directory, outside lxapp storage, or through a symlink.
async fn fs_read_dir(ctx: JSContext, path: String) -> JSResult<Vec<DirEntry>> {
    fs_read_dir_scoped(ctx, None, path).await
}

async fn fs_read_dir_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    path: String,
) -> JSResult<Vec<DirEntry>> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let path = resolve_readable_path(&lxapp, plugin_id.as_deref(), &path, "fs.readDir", "path")?;
    ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &path, "fs.readDir", "path")?;
    if !symlink_metadata(&path, "fs.readDir")?.file_type().is_dir() {
        return Err(js_invalid_parameter_error(
            "fs.readDir path must reference a directory",
        ));
    }
    // Eviction ranks files, not directories, so listing refreshes the listed files.
    let touch_files = path.kind == ManagedPathKind::UserCache;
    let mut entries = tokio_fs::read_dir(&path.path)
        .await
        .map_err(|err| js_internal_error(format!("fs.readDir failed: {err}")))?;
    let mut children = Vec::new();
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|err| js_internal_error(format!("fs.readDir entry failed: {err}")))?
    {
        let file_type = tokio_fs::symlink_metadata(entry.path())
            .await
            .map(|metadata| metadata.file_type())
            .map_err(|err| js_internal_error(format!("fs.readDir file type failed: {err}")))?;
        if touch_files && file_type.is_file() {
            lxapp::touch_access_time(&entry.path());
        }
        children.push(DirEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            kind: entry_kind(file_type).to_string(),
        });
    }
    Ok(children)
}

/// Create a managed directory. An existing directory resolves.
///
/// @throws {E_INVALID_ARG} A read-only or outside path, or one through a symlink.
/// @throws {E_NOT_FOUND} The parent is missing without `recursive`.
/// @throws {E_PERMISSION_DENIED} The OS refused access.
/// @throws {E_IO} The OS failed the write.
async fn fs_mkdir(
    ctx: JSContext,
    path: String,
    options: Optional<JSFsMkdirOptions>,
) -> JSResult<()> {
    fs_mkdir_scoped(ctx, None, path, options).await
}

async fn fs_mkdir_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    path: String,
    options: Optional<JSFsMkdirOptions>,
) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let path = resolve_writable_path(&lxapp, plugin_id.as_deref(), &path, "fs.mkdir", "path")?;
    ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &path, "fs.mkdir", "path")?;
    if std::fs::symlink_metadata(&path.path)
        .map(|metadata| metadata.file_type().is_dir())
        .unwrap_or(false)
    {
        finish_write(&lxapp, &path);
        return Ok(());
    }
    if let Some(root) = managed_root(&lxapp, plugin_id.as_deref(), path.kind) {
        let _ = std::fs::create_dir_all(&root);
    }
    if options.0.unwrap_or_default().recursive.unwrap_or(false) {
        std::fs::create_dir_all(&path.path)
    } else {
        std::fs::create_dir(&path.path)
    }
    .map_err(|err| filesystem_error(err, "fs.mkdir"))?;
    finish_write(&lxapp, &path);
    Ok(())
}

/// Write UTF-8 text or bytes to a managed file, replacing one already there.
///
/// @example
/// ```ts
/// await lx.fs.write('notes/today.md', '# Today');
/// ```
///
/// @throws {E_INVALID_ARG} A read-only path, or data that does not encode.
/// @throws {E_QUOTA} Over a storage limit LingXia keeps: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData`.
/// @throws {E_IO} The device is full: `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
/// @throws {E_ALREADY_EXISTS} A file already there with `overwrite: false`.
async fn fs_write(
    ctx: JSContext,
    path: String,
    data: JSValue,
    options: Optional<JSFsWriteOptions>,
) -> JSResult<()> {
    fs_write_scoped(ctx, None, path, data, options).await
}

async fn fs_write_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    path: String,
    data: JSValue,
    options: Optional<JSFsWriteOptions>,
) -> JSResult<()> {
    let options = options.0.unwrap_or_default();
    let lxapp = LxApp::from_ctx(&ctx)?;
    let path = resolve_writable_path(&lxapp, plugin_id.as_deref(), &path, "fs.write", "path")?;
    ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &path, "fs.write", "path")?;
    let overwrite = options.overwrite.unwrap_or(true);
    if !overwrite {
        ensure_not_exists(&path.path, "fs.write")?;
    }
    let bytes = js_value_to_bytes(data, options.encoding.as_deref(), "fs.write")?;
    ensure_write_quota(&lxapp, &path, bytes.len() as u64, None, false)?;
    storage::with_disk_pressure_recovery(
        &path.path,
        bytes.len() as u64,
        &[path.path.as_path()],
        || storage::write_file_atomic(&bytes, &path.path, overwrite),
    )
    .map(|_| ())
    .map_err(|err| storage::write_error_to_js(err, "fs.write failed"))?;
    finish_write(&lxapp, &path);
    Ok(())
}

/// Copy a managed file.
///
/// @example
/// ```ts
/// await lx.fs.copy(picked, { to: 'lx://userdata/avatar.jpg', overwrite: true });
/// ```
///
/// @throws {E_NOT_FOUND} No source file.
/// @throws {E_INVALID_ARG} A source that is not a file, or a read-only destination.
/// @throws {E_QUOTA} Over a storage limit LingXia keeps: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData`.
/// @throws {E_IO} The device is full: `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
/// @throws {E_ALREADY_EXISTS} A destination already there without `overwrite`.
async fn fs_copy(ctx: JSContext, source: String, options: JSFsMoveOptions) -> JSResult<()> {
    fs_copy_scoped(ctx, None, source, options).await
}

async fn fs_copy_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    source: String,
    options: JSFsMoveOptions,
) -> JSResult<()> {
    let JSFsMoveOptions {
        to: destination,
        overwrite,
    } = options;
    let lxapp = LxApp::from_ctx(&ctx)?;
    let source =
        resolve_readable_source(&lxapp, plugin_id.as_deref(), &source, "fs.copy", "source")?;
    let destination =
        resolve_writable_path(&lxapp, plugin_id.as_deref(), &destination, "fs.copy", "to")?;
    ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &destination, "fs.copy", "to")?;
    let overwrite = overwrite.unwrap_or(false);
    if !overwrite {
        ensure_not_exists(&destination.path, "fs.copy")?;
    }
    match source {
        ReadableSource::Managed(source) => {
            ensure_no_symlink_ancestors(
                &lxapp,
                plugin_id.as_deref(),
                &source,
                "fs.copy",
                "source",
            )?;
            if !symlink_metadata(&source, "fs.copy")?.file_type().is_file() {
                return Err(js_invalid_parameter_error(
                    "fs.copy source must reference a file",
                ));
            }
            mark_usercache_access(&source);
            let incoming = std::fs::symlink_metadata(&source.path)
                .map_err(|err| js_internal_error(format!("fs.copy metadata failed: {err}")))?
                .len();
            ensure_write_quota(&lxapp, &destination, incoming, Some(&source), false)?;
            storage::with_disk_pressure_recovery(
                &destination.path,
                incoming,
                &[source.path.as_path(), destination.path.as_path()],
                || {
                    storage::copy_file_atomic_with_overwrite(
                        &source.path,
                        &destination.path,
                        overwrite,
                    )
                },
            )
            .map(|_| ())
            .map_err(|err| storage::write_error_to_js(err, "fs.copy failed"))?;
        }
        ReadableSource::PlatformRef(reference) => {
            let scratch = lxapp.temp_output_path("ref-copy", None).map_err(js_error)?;
            let _guard = ScratchFileGuard(scratch.clone());
            let incoming = lingxia_service::file::read_file_reference(
                &*lxapp.platform,
                &reference,
                &scratch,
                None,
            )
            .await
            .map_err(js_error)?;
            ensure_write_quota(&lxapp, &destination, incoming, None, false)?;
            storage::with_disk_pressure_recovery(
                &destination.path,
                incoming,
                &[scratch.as_path(), destination.path.as_path()],
                || storage::copy_file_atomic_with_overwrite(&scratch, &destination.path, overwrite),
            )
            .map(|_| ())
            .map_err(|err| storage::write_error_to_js(err, "fs.copy failed"))?;
        }
    }
    finish_write(&lxapp, &destination);
    Ok(())
}

/// Rename or move a managed file or directory.
///
/// @example
/// ```ts
/// await lx.fs.rename('drafts/a.txt', { to: 'notes/a.txt' });
/// ```
///
/// @throws {E_NOT_FOUND} No source.
/// @throws {E_INVALID_ARG} An overwrite of a directory.
/// @throws {E_QUOTA} Over a storage limit LingXia keeps: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData`.
/// @throws {E_IO} The device is full: `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
/// @throws {E_ALREADY_EXISTS} A destination already there without `overwrite`.
async fn fs_rename(ctx: JSContext, source: String, options: JSFsMoveOptions) -> JSResult<()> {
    fs_rename_scoped(ctx, None, source, options).await
}

async fn fs_rename_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    source: String,
    options: JSFsMoveOptions,
) -> JSResult<()> {
    let JSFsMoveOptions {
        to: destination,
        overwrite,
    } = options;
    let lxapp = LxApp::from_ctx(&ctx)?;
    let source = resolve_managed_path(
        &lxapp,
        plugin_id.as_deref(),
        &source,
        "fs.rename",
        "source",
        true,
        true,
        true,
    )?;
    let destination = resolve_writable_path(
        &lxapp,
        plugin_id.as_deref(),
        &destination,
        "fs.rename",
        "to",
    )?;
    ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &source, "fs.rename", "source")?;
    ensure_no_symlink_ancestors(
        &lxapp,
        plugin_id.as_deref(),
        &destination,
        "fs.rename",
        "to",
    )?;
    let overwrite = overwrite.unwrap_or(false);
    if source.path == destination.path {
        return Ok(());
    }
    if std::fs::symlink_metadata(&source.path).is_err() {
        return Err(js_error_from_business_code_with_detail(
            1003,
            "fs.rename source not found",
        ));
    }
    mark_usercache_access(&source);
    let incoming = storage::path_size(&source.path);
    ensure_write_quota(&lxapp, &destination, incoming, Some(&source), true)?;
    if std::fs::symlink_metadata(&destination.path).is_ok() {
        if !overwrite {
            return Err(already_exists(
                "fs.rename destination already exists".to_string(),
            ));
        }
        if !(symlink_metadata(&source, "fs.rename")?
            .file_type()
            .is_file()
            && symlink_metadata(&destination, "fs.rename")?
                .file_type()
                .is_file())
        {
            return Err(js_invalid_parameter_error(
                "fs.rename overwrite only supports file destinations",
            ));
        }
        storage::with_disk_pressure_recovery(
            &destination.path,
            incoming,
            &[source.path.as_path(), destination.path.as_path()],
            || storage::move_file_atomic_with_overwrite(&source.path, &destination.path, true),
        )
        .map_err(|err| storage::write_error_to_js(err, "fs.rename failed"))?;
        finish_write(&lxapp, &destination);
        return Ok(());
    }
    if let Some(parent) = destination.path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| js_internal_error(format!("fs.rename create dir failed: {err}")))?;
    }
    storage::with_disk_pressure_recovery(
        &destination.path,
        incoming,
        &[source.path.as_path(), destination.path.as_path()],
        || storage::move_file_atomic(&source.path, &destination.path),
    )
    .map_err(|err| storage::write_error_to_js(err, "fs.rename failed"))?;
    finish_write(&lxapp, &destination);
    Ok(())
}

/// Remove a managed file or directory.
///
/// @throws {E_NOT_FOUND} Nothing at the path.
/// @throws {E_INVALID_ARG} A read-only path, or one through a symlink.
/// @throws {E_INVALID_STATE} A non-empty directory without `recursive`; `reason` is `'directoryNotEmpty'`.
/// @throws {E_PERMISSION_DENIED} The OS refused access.
/// @throws {E_IO} The OS failed the removal.
async fn fs_remove(
    ctx: JSContext,
    path: String,
    options: Optional<JSFsRemoveOptions>,
) -> JSResult<()> {
    fs_remove_scoped(ctx, None, path, options).await
}

async fn fs_remove_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    path: String,
    options: Optional<JSFsRemoveOptions>,
) -> JSResult<()> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let path = resolve_writable_path(&lxapp, plugin_id.as_deref(), &path, "fs.remove", "path")?;
    ensure_no_symlink_ancestors(&lxapp, plugin_id.as_deref(), &path, "fs.remove", "path")?;
    let metadata = symlink_metadata(&path, "fs.remove")?;
    if metadata.is_file() || metadata.file_type().is_symlink() {
        std::fs::remove_file(&path.path).map_err(|err| filesystem_error(err, "fs.remove"))?;
    } else if metadata.is_dir() {
        if options.0.unwrap_or_default().recursive.unwrap_or(false) {
            std::fs::remove_dir_all(&path.path)
        } else {
            std::fs::remove_dir(&path.path)
        }
        .map_err(|err| match err.kind() {
            std::io::ErrorKind::DirectoryNotEmpty => js_state_error(
                "directoryNotEmpty",
                "fs.remove directory is not empty; pass recursive: true",
            ),
            _ => filesystem_error(err, "fs.remove"),
        })?;
    } else {
        return Err(js_invalid_parameter_error(
            "fs.remove path must reference a file, symlink, or directory",
        ));
    }
    Ok(())
}

pub(crate) fn plugin_open_file_func(ctx: &JSContext, scope: &LxPluginScope) -> JSResult<JSFunc> {
    let plugin_id = scope.plugin_id().to_string();
    JSFunc::new(ctx, move |ctx, path, options| {
        open_file_scoped(ctx, Some(plugin_id.clone()), path, options)
    })?
    .name("openFile")
}

pub(crate) fn plugin_pick_namespace(ctx: &JSContext, scope: &LxPluginScope) -> JSResult<JSObject> {
    let ns = JSObject::new(ctx);
    let pid = scope.plugin_id().to_string();

    let p = pid.clone();
    ns.set(
        "file",
        JSFunc::new(ctx, move |ctx, options| {
            pick_file_scoped(ctx, Some(p.clone()), options)
        })?
        .name("file")?,
    )?;
    let p = pid.clone();
    ns.set(
        "files",
        JSFunc::new(ctx, move |ctx, options| {
            pick_files_scoped(ctx, Some(p.clone()), options)
        })?
        .name("files")?,
    )?;
    let p = pid.clone();
    ns.set(
        "directory",
        JSFunc::new(ctx, move |ctx, options| {
            pick_directory_scoped(ctx, Some(p.clone()), options)
        })?
        .name("directory")?,
    )?;
    let p = pid;
    ns.set(
        "saveFile",
        JSFunc::new(ctx, move |ctx, options| {
            crate::file_handle::pick_save_file_scoped(ctx, Some(p.clone()), options)
        })?
        .name("saveFile")?,
    )?;
    Ok(ns)
}

pub(crate) fn plugin_fs_namespace(ctx: &JSContext, scope: &LxPluginScope) -> JSResult<JSObject> {
    let ns = JSObject::new(ctx);
    let pid = scope.plugin_id().to_string();
    ns.set("userData", "lx://userdata")?;
    ns.set("userCache", "lx://usercache")?;

    let p = pid.clone();
    ns.set(
        "file",
        JSFunc::new(ctx, move |ctx, path| {
            fs_file_scoped(ctx, Some(p.clone()), path)
        })?
        .name("file")?,
    )?;
    let p = pid.clone();
    ns.set(
        "handle",
        JSFunc::new(ctx, move |ctx, id| {
            crate::file_handle::fs_handle_scoped(ctx, Some(p.clone()), id)
        })?
        .name("handle")?,
    )?;
    let p = pid.clone();
    ns.set(
        "handles",
        JSFunc::new(ctx, move |ctx| {
            crate::file_handle::fs_handles_scoped(ctx, Some(p.clone()))
        })?
        .name("handles")?,
    )?;
    let p = pid.clone();
    ns.set(
        "exists",
        JSFunc::new(ctx, move |ctx, path| {
            fs_exists_scoped(ctx, Some(p.clone()), path)
        })?
        .name("exists")?,
    )?;
    let p = pid.clone();
    ns.set(
        "stat",
        JSFunc::new(ctx, move |ctx, path| {
            fs_stat_scoped(ctx, Some(p.clone()), path)
        })?
        .name("stat")?,
    )?;
    let p = pid.clone();
    ns.set(
        "readDir",
        JSFunc::new(ctx, move |ctx, path| {
            fs_read_dir_scoped(ctx, Some(p.clone()), path)
        })?
        .name("readDir")?,
    )?;
    let p = pid.clone();
    ns.set(
        "mkdir",
        JSFunc::new(ctx, move |ctx, path, options| {
            fs_mkdir_scoped(ctx, Some(p.clone()), path, options)
        })?
        .name("mkdir")?,
    )?;
    let p = pid.clone();
    ns.set(
        "write",
        JSFunc::new(ctx, move |ctx, path, data, options| {
            fs_write_scoped(ctx, Some(p.clone()), path, data, options)
        })?
        .name("write")?,
    )?;
    let p = pid.clone();
    ns.set(
        "copy",
        JSFunc::new(ctx, move |ctx, source, options| {
            fs_copy_scoped(ctx, Some(p.clone()), source, options)
        })?
        .name("copy")?,
    )?;
    let p = pid.clone();
    ns.set(
        "rename",
        JSFunc::new(ctx, move |ctx, source, options| {
            fs_rename_scoped(ctx, Some(p.clone()), source, options)
        })?
        .name("rename")?,
    )?;
    let p = pid;
    ns.set(
        "remove",
        JSFunc::new(ctx, move |ctx, path, options| {
            fs_remove_scoped(ctx, Some(p.clone()), path, options)
        })?
        .name("remove")?,
    )?;
    Ok(ns)
}

pub(crate) fn plugin_download_func(ctx: &JSContext, scope: &LxPluginScope) -> JSResult<JSFunc> {
    download::plugin_download_func(ctx, scope)
}

pub(crate) fn plugin_upload_func(ctx: &JSContext, scope: &LxPluginScope) -> JSResult<JSFunc> {
    upload::plugin_upload_func(ctx, scope)
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    ctx.register_hidden_class::<JSLxFile>()?;
    ctx.register_hidden_class::<crate::file_handle::JSFileHandle>()?;
    register_file_api(ctx)?;
    register_pick_api(ctx)?;
    register_fs_property(ctx)?;
    register_fs_api(ctx)?;
    download::init(ctx)?;
    upload::init(ctx)?;

    Ok(())
}

#[cfg(feature = "terminal")]
pub(crate) fn init_download(ctx: &JSContext) -> JSResult<()> {
    download::init(ctx)
}

rong::js_api! {
    fn register_file_api(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        fn openFile(
            ts_params = "path: ManagedPath, options?: OpenFileOptions",
            ts_return = "Promise<void>"
        ) = open_file;
    }
}

rong::js_api! {
    fn register_pick_api(ctx) {
        namespace PickApi = crate::pick::pick_namespace(ctx)?;
        fn file(ts_params = "options: never", ts_return = "never") = pick_file;
        fn files(ts_params = "options?: PickFileOptions", ts_return = "Promise<PickFilesResult>") = pick_files;
        fn directory(
            ts_params = "options?: PickDirectoryOptions",
            ts_return = "Promise<PickDirectoryResult>"
        ) = pick_directory;
        fn saveFile(
            ts_params = "options: SaveFileOptions",
            ts_return = "Promise<SaveFileResult>"
        ) = crate::file_handle::pick_save_file;
    }
}

rong::js_api! {
    fn register_fs_property(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        const fs: "FileSystemApi" = fs_namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_fs_api(ctx) {
        namespace FileSystemApi = fs_namespace(ctx)?;
        const userData: "'lx://userdata'" = "lx://userdata";
        const userCache: "'lx://usercache'" = "lx://usercache";
        fn file(ts_params = "path: ManagedPath", ts_return = "LxFile") = fs_file;
        fn handle(ts_params = "id: string", ts_return = "Promise<FileHandle>") = crate::file_handle::fs_handle;
        fn handles(ts_return = "Promise<readonly FileHandle[]>") = crate::file_handle::fs_handles;
        fn exists(ts_params = "path: ManagedPath") = fs_exists;
        fn stat(ts_params = "path: ManagedPath") = fs_stat;
        fn readDir(
            ts_params = "path: ManagedPath",
            ts_return = "Promise<readonly DirEntry[]>"
        ) = fs_read_dir;
        fn mkdir(ts_params = "path: ManagedPath, options?: FsMkdirOptions") = fs_mkdir;
        fn write(
            ts_params = "path: ManagedPath, data: string | BinaryFileData, options?: FsWriteOptions"
        ) = fs_write;
        fn copy(ts_params = "source: ManagedPath, options: FsCopyOptions") = fs_copy;
        fn rename(ts_params = "source: ManagedPath, options: FsRenameOptions") = fs_rename;
        fn remove(ts_params = "path: ManagedPath, options?: FsRemoveOptions") = fs_remove;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ManagedPathKind, READ_FILE_MAX_BYTES, ensure_managed_path_kind_allowed,
        ensure_read_file_size, is_directory_grant_child, picked_name,
        resolve_relative_managed_path,
    };
    use std::path::Path;

    #[test]
    fn picked_name_is_one_sanitized_component() {
        assert_eq!(picked_name(Some("report.pdf"), "/tmp/x"), "report.pdf");
        assert_eq!(picked_name(None, r"C:\Users\me\a b.txt"), "a b.txt");
        assert_eq!(picked_name(Some("a/b\\c\0d"), "/x"), "cd");
        assert_eq!(picked_name(Some(".."), "/data/dir/"), "dir");
        assert_eq!(picked_name(Some(" "), "/"), "file");
        let long = "\u{4e2d}".repeat(100);
        let name = picked_name(Some(&long), "/x");
        assert_eq!(name.len(), 255);
        assert!(long.starts_with(&name));
    }

    #[test]
    fn picked_name_of_a_drive_root_is_a_plain_component() {
        assert_eq!(picked_name(None, "D:\\"), "D");
        assert_eq!(picked_name(Some("D:"), "/x"), "D");
        assert_eq!(
            picked_name(Some("report.txt:stream"), "/x"),
            "report.txtstream"
        );
        assert_eq!(picked_name(Some(":"), ":"), "file");
    }

    #[test]
    fn picked_name_drops_invisible_format_controls() {
        assert_eq!(
            picked_name(Some("invoice\u{202E}fdp.exe"), "/x"),
            "invoicefdp.exe"
        );
        assert_eq!(
            picked_name(Some("\u{FEFF}a\u{200B}\u{200E}\u{2066}b\u{061C}"), "/x"),
            "ab"
        );
        assert_eq!(picked_name(Some("\u{202E}\u{2069}"), "\u{200F}"), "file");
        // ZWJ keeps emoji sequences and joined scripts intact.
        assert_eq!(
            picked_name(Some("\u{1F468}\u{200D}\u{1F469}.png"), "/x"),
            "\u{1F468}\u{200D}\u{1F469}.png"
        );
    }

    #[test]
    fn only_a_multi_segment_temp_uri_is_a_directory_grant_child() {
        assert!(is_directory_grant_child("lx://temp/token/a.txt"));
        assert!(is_directory_grant_child("lx://temp/token/sub/a.txt"));
        assert!(!is_directory_grant_child("lx://temp/token"));
        assert!(!is_directory_grant_child("lx://temp/token/"));
        assert!(!is_directory_grant_child("lx://userdata/a/b"));
    }

    #[test]
    fn writable_relative_paths_resolve_under_userdata() {
        let user_data_dir = Path::new("sandbox").join("userdata");
        let resolved = resolve_relative_managed_path(
            &user_data_dir,
            "pages/home/index.js",
            "compressVideo",
            "to",
        )
        .unwrap();

        assert_eq!(resolved, user_data_dir.join("pages/home/index.js"));
    }

    #[test]
    fn writable_relative_paths_reject_escape_syntax() {
        let user_data_dir = Path::new("sandbox").join("userdata");
        for path in [
            "../bundle.js",
            "pages/../../bundle.js",
            "..\\bundle.js",
            "C:\\bundle.js",
            "/bundle.js",
        ] {
            assert!(
                resolve_relative_managed_path(&user_data_dir, path, "compressVideo", "to").is_err(),
                "path should be rejected: {path}"
            );
        }
    }

    #[test]
    fn media_writable_policy_can_preserve_explicit_temp_outputs() {
        assert!(
            ensure_managed_path_kind_allowed(
                ManagedPathKind::Temp,
                "compressVideo",
                "to",
                true,
                true,
            )
            .is_ok()
        );
        assert!(
            ensure_managed_path_kind_allowed(
                ManagedPathKind::Temp,
                "writeFile",
                "filePath",
                false,
                true,
            )
            .is_err()
        );
    }

    #[test]
    fn read_file_size_is_bounded() {
        assert!(ensure_read_file_size(READ_FILE_MAX_BYTES, "LxFile.bytes").is_ok());
        assert!(ensure_read_file_size(READ_FILE_MAX_BYTES + 1, "LxFile.bytes").is_err());
        assert!(ensure_read_file_size(u64::MAX, "LxFile.bytes").is_err());
    }
}
