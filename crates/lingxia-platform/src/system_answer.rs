//! Dev-only system dialog answer booking and normalized native request recording.
//!
//! Compiled only when the `dev` feature is enabled (development / test
//! runtime builds). Release builds omit this module entirely so no production
//! binary contains a bypass around OS dialogs.
//!
//! Platform implementations construct their real native request (Android Intent
//! extras, iOS `PHPickerConfiguration`, macOS `NSOpenPanel`, `rfd::AsyncFileDialog`,
//! Harmony picker options) first, call [`record`] with the normalized view of
//! what would be sent to the OS, and then call [`take`] immediately before
//! presenting the OS UI.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

/// A booked response for a system UI dialog (`pick.file`, `openFile`,
/// `pick.media`, `pick.capture`, `pick.code`, `share`, `openExternal`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemDialogAnswer {
    /// Paths (typically staged into the app's managed storage) returned by a picker.
    #[serde(default)]
    pub files: Vec<String>,
    /// User cancelled / dismissed the system UI.
    #[serde(default)]
    pub cancel: bool,
    /// OS permission was denied (`E_PERMISSION_DENIED`).
    #[serde(default)]
    pub denied: bool,
    /// Selection exceeded the caller's count/size limit (`E_INVALID_ARG`).
    #[serde(default)]
    pub over_limit: bool,
    /// Optional decoded/text payload (e.g. for `pick.code` when bypassing image decode).
    #[serde(default)]
    pub text: Option<String>,
    /// Inline test fixture payload for pickers (`"empty"` materializes a 0-byte temp file).
    #[serde(default)]
    pub data: Option<String>,
}

fn resolve_booked_files(
    mut files: Vec<String>,
    data: Option<&str>,
    ext: &str,
) -> Result<Vec<String>, lingxia_error::Error> {
    if let Some(kind) = data {
        if kind != "empty" {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "unknown system dialog fixture data '{kind}' (expected 'empty')"
            )));
        }
        if files.is_empty() {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let name = format!(
                "lingxia-system-answer-empty-{}-{n}.{ext}",
                std::process::id()
            );
            let path = std::env::temp_dir().join(name);
            std::fs::write(&path, []).map_err(|err| {
                lingxia_error::Error::internal(format!(
                    "failed to materialize empty fixture file {}: {err}",
                    path.display()
                ))
            })?;
            REGISTRY.lock().unwrap().temp_files.push(path.clone());
            files.push(path.to_string_lossy().into_owned());
        }
    }
    Ok(files)
}

/// A normalized snapshot of the native request a platform constructed right
/// before presenting a system dialog.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedSystemRequest {
    pub kind: String,
    pub platform: String,
    pub request: Value,
}

#[derive(Default)]
struct Registry {
    booked: HashMap<String, VecDeque<SystemDialogAnswer>>,
    recorded: Vec<RecordedSystemRequest>,
    temp_files: Vec<std::path::PathBuf>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

/// Queue `answer` for the next system dialog of `kind`.
pub fn book(kind: impl Into<String>, answer: SystemDialogAnswer) {
    let mut reg = REGISTRY.lock().unwrap();
    reg.booked.entry(kind.into()).or_default().push_back(answer);
}

/// Pop the next booked answer for `kind`, if any.
pub fn take(kind: &str) -> Option<SystemDialogAnswer> {
    let mut reg = REGISTRY.lock().unwrap();
    let queue = reg.booked.get_mut(kind)?;
    let answer = queue.pop_front();
    if queue.is_empty() {
        reg.booked.remove(kind);
    }
    answer
}

/// Record the normalized native request constructed by the platform immediately
/// before presenting the OS UI.
pub fn record(kind: impl Into<String>, request: Value) {
    let mut reg = REGISTRY.lock().unwrap();
    reg.recorded.push(RecordedSystemRequest {
        kind: kind.into(),
        platform: crate::os_id().to_string(),
        request,
    });
}

/// Read recorded requests (optionally filtered by `kind`), optionally clearing them.
pub fn requests(kind: Option<&str>, clear: bool) -> Vec<RecordedSystemRequest> {
    let mut reg = REGISTRY.lock().unwrap();
    let out: Vec<RecordedSystemRequest> = reg
        .recorded
        .iter()
        .filter(|entry| kind.is_none_or(|k| entry.kind == k))
        .cloned()
        .collect();
    if clear {
        if let Some(k) = kind {
            reg.recorded.retain(|entry| entry.kind != k);
        } else {
            reg.recorded.clear();
        }
    }
    out
}

/// Clear all booked answers, recorded requests, and materialized temp fixture files.
pub fn clear() {
    let paths: Vec<std::path::PathBuf> = {
        let mut reg = REGISTRY.lock().unwrap();
        reg.booked.clear();
        reg.recorded.clear();
        std::mem::take(&mut reg.temp_files)
    };
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

/// Platform-edge hook for `pick_file`.
pub fn try_pick_file(
    request: &crate::traits::file::PickFiles,
) -> Option<Result<crate::traits::file::PickedFiles, lingxia_error::Error>> {
    let answer = take("pick.file")?;
    record(
        "pick.file",
        serde_json::json!({
            "title": request.title,
            "multiple": request.multiple,
            "startIn": request.start_in,
            "filters": request.filters.iter().map(|f| serde_json::json!({
                "name": f.name,
                "extensions": f.extensions,
            })).collect::<Vec<_>>(),
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.file permission denied",
        )));
    }
    if answer.over_limit {
        return Some(Err(lingxia_error::Error::invalid_arg(
            "selected files exceed limit",
        )));
    }
    if answer.cancel {
        return Some(Ok(crate::traits::file::PickedFiles::Dismissed));
    }
    let files = match resolve_booked_files(answer.files, answer.data.as_deref(), "bin") {
        Ok(files) => files,
        Err(err) => return Some(Err(err)),
    };
    Some(Ok(crate::traits::file::PickedFiles::Chosen(
        files
            .into_iter()
            .map(|path| crate::traits::file::PickedPath {
                name: std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned),
                path,
                size: None,
            })
            .collect(),
    )))
}

/// Platform-edge hook for `open_file_handle` (`pick.file({ mode: 'readwrite' })`).
pub fn try_open_file_handle(
    request: &crate::traits::file_handle::OpenFileHandle,
) -> Option<
    Result<
        crate::traits::UserChoice<crate::traits::file_handle::OpenedFileHandle>,
        lingxia_error::Error,
    >,
> {
    let answer = take("pick.file.readwrite")?;
    record(
        "pick.file.readwrite",
        serde_json::json!({
            "filters": request.filters.iter().map(|f| serde_json::json!({
                "name": f.name,
                "extensions": f.extensions,
            })).collect::<Vec<_>>(),
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.file.readwrite permission denied",
        )));
    }
    if answer.cancel {
        return Some(Ok(crate::traits::UserChoice::Dismissed));
    }
    let files = match resolve_booked_files(answer.files, answer.data.as_deref(), "md") {
        Ok(files) => files,
        Err(err) => return Some(Err(err)),
    };
    let Some(first) = files.into_iter().next() else {
        return Some(Ok(crate::traits::UserChoice::Dismissed));
    };
    Some(Ok(crate::traits::UserChoice::Chosen(
        crate::path_file_handle::opened_from_path(std::path::Path::new(&first)),
    )))
}

/// Platform-edge hook for `save_file_handle` (`pick.saveFile`).
pub fn try_save_file_handle(
    request: &crate::traits::file_handle::SaveFileHandle,
) -> Option<
    Result<
        crate::traits::UserChoice<(
            crate::traits::file_handle::OpenedFileHandle,
            crate::traits::file_handle::FileHandleStamp,
        )>,
        lingxia_error::Error,
    >,
> {
    let answer = take("pick.saveFile")?;
    record(
        "pick.saveFile",
        serde_json::json!({
            "suggestedName": request.suggested_name,
            "filters": request.filters.iter().map(|f| serde_json::json!({
                "name": f.name,
                "extensions": f.extensions,
            })).collect::<Vec<_>>(),
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.saveFile permission denied",
        )));
    }
    if answer.cancel {
        return Some(Ok(crate::traits::UserChoice::Dismissed));
    }
    let target = if let Some(first) = answer.files.into_iter().next() {
        std::path::PathBuf::from(first)
    } else {
        let dir = std::env::temp_dir().join("lingxia-booked-save");
        let _ = std::fs::create_dir_all(&dir);
        let name = if request.suggested_name.trim().is_empty() {
            "saved.bin".to_string()
        } else {
            request.suggested_name.clone()
        };
        let path = dir.join(format!("{}-{name}", std::process::id()));
        REGISTRY.lock().unwrap().temp_files.push(path.clone());
        path
    };
    Some(
        crate::path_file_handle::save_new_path(&target, request.payload.clone())
            .map(crate::traits::UserChoice::Chosen),
    )
}

/// Platform-edge hook for `openFile` (`Files::open_in_other_app`).
pub fn try_open_file(
    request: &crate::traits::file::OpenFile,
) -> Option<Result<(), lingxia_error::Error>> {
    let answer = take("openFile")?;
    record(
        "openFile",
        serde_json::json!({
            "path": request.path,
            "mimeType": request.mime_type,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "openFile permission denied",
        )));
    }
    Some(Ok(()))
}

/// Platform-edge hook for `share` (`Share::share`).
pub fn try_share(
    request: &crate::traits::share::ShareRequest,
) -> Option<Result<crate::traits::share::ShareOutcome, lingxia_error::Error>> {
    let answer = take("share")?;
    record(
        "share",
        serde_json::json!({
            "title": request.title,
            "text": request.text,
            "url": request.url,
            "files": request.files,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "share permission denied",
        )));
    }
    Some(Ok(crate::traits::share::ShareOutcome::from_completed(
        Some(!answer.cancel),
    )))
}

/// Platform-edge hook for `pick.media` and `pick.capture` (`MediaService::pick_media`).
pub fn try_pick_media(
    request: &crate::traits::media_interaction::PickMediaRequest,
) -> Option<Result<String, lingxia_error::Error>> {
    use crate::traits::media_interaction::{CameraFacing, MediaSource, PickMediaMode};
    let is_capture = request.source_types.as_slice() == [MediaSource::Camera];
    let kind = if is_capture {
        "pick.capture"
    } else {
        "pick.media"
    };
    let answer = take(kind).or_else(|| if is_capture { take("pick.media") } else { None })?;
    let mode = match request.mode {
        PickMediaMode::Images => "images",
        PickMediaMode::Videos => "videos",
        PickMediaMode::Mix => "mix",
    };
    let sources: Vec<&str> = request
        .source_types
        .iter()
        .map(|s| match s {
            MediaSource::Album => "album",
            MediaSource::Camera => "camera",
        })
        .collect();
    let camera = request.camera_facing.map(|c| match c {
        CameraFacing::Front => "front",
        CameraFacing::Back => "back",
    });
    record(
        kind,
        serde_json::json!({
            "maxCount": request.max_count,
            "mode": mode,
            "sourceTypes": sources,
            "maxDurationSeconds": request.max_duration_seconds,
            "cameraFacing": camera,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            format!("{kind} permission denied"),
        )));
    }
    if answer.over_limit {
        return Some(Err(lingxia_error::Error::invalid_arg(
            "selected media exceeds maxCount",
        )));
    }
    if answer.cancel {
        return Some(Err(crate::error::user_dismissed(format!(
            "{kind} canceled"
        ))));
    }
    let media_ext = if request.mode == PickMediaMode::Videos {
        "mp4"
    } else {
        "png"
    };
    let booked_files = match resolve_booked_files(answer.files, answer.data.as_deref(), media_ext) {
        Ok(files) => files,
        Err(err) => return Some(Err(err)),
    };
    let files: Vec<Value> = booked_files
        .into_iter()
        .map(|path| {
            let ext = std::path::Path::new(&path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            let file_type = match ext.as_deref() {
                Some("mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v") => "video",
                _ => "image",
            };
            let file_name = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string);
            serde_json::json!({
                "uri": path,
                "fileType": file_type,
                "isOriginal": true,
                "fileExt": ext,
                "fileName": file_name,
            })
        })
        .collect();
    Some(Ok(Value::Array(files).to_string()))
}

/// Platform-edge hook for `pick.code` (`MediaService::scan_code`).
pub fn try_scan_code(
    request: &crate::traits::media_interaction::ScanCodeRequest,
) -> Option<Result<String, lingxia_error::Error>> {
    let answer = take("pick.code")?;
    let scan_types: Vec<&str> = request.scan_types.iter().map(|t| t.as_str()).collect();
    record(
        "pick.code",
        serde_json::json!({
            "onlyFromCamera": request.only_from_camera,
            "scanTypes": scan_types,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.code permission denied",
        )));
    }
    if answer.cancel {
        return Some(Err(crate::error::user_dismissed("pick.code canceled")));
    }
    let result = answer.text.unwrap_or_default();
    Some(Ok(serde_json::json!({
        "scanResult": result,
        "scanType": "qr_code",
    })
    .to_string()))
}

/// Platform-edge hook for `openExternal` (`Links::open_url` with an external target).
pub fn try_open_external(
    req: &crate::traits::app_runtime::OpenUrlRequest,
) -> Option<Result<(), lingxia_error::Error>> {
    let answer = take("openExternal")?;
    record(
        "openExternal",
        serde_json::json!({
            "url": req.url,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "openExternal permission denied",
        )));
    }
    // `openExternal` settles once the system has taken the URL; no host reports a dismissal.
    if answer.cancel {
        return Some(Err(lingxia_error::Error::invalid_arg(
            "openExternal has no prompt to cancel; book {} or { denied: true }",
        )));
    }
    Some(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    #[test]
    fn empty_data_materializes_zero_byte_file_for_pick_file() {
        let _guard = TEST_LOCK.lock().unwrap();
        clear();
        book(
            "pick.file",
            SystemDialogAnswer {
                data: Some("empty".to_string()),
                ..Default::default()
            },
        );
        let req = crate::traits::file::PickFiles {
            title: None,
            multiple: false,
            start_in: None,
            filters: vec![],
            owner: None,
        };
        let res = try_pick_file(&req)
            .expect("booked answer")
            .expect("non-error result");
        let entries = res.chosen().expect("chosen");
        assert_eq!(entries.len(), 1);
        let path = std::path::PathBuf::from(&entries[0].path);
        let meta = std::fs::metadata(&path).expect("staged empty file exists");
        assert_eq!(meta.len(), 0);
        clear();
        assert!(
            !path.exists(),
            "clear() should remove materialized temp file"
        );
    }
}
