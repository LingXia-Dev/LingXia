use super::app::Platform;
use crate::traits::UserChoice;
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
use lingxia_error::Error;
use serde::Deserialize;
use std::path::Path;

impl Files for Platform {
    async fn preview_file(&self, request: OpenFile) -> Result<(), Error> {
        if !supports_native_review(&request) {
            return Err(Error::not_supported(
                "review_file is only supported for PDF and images on HarmonyOS".to_string(),
            ));
        }
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file(&request) {
            return result;
        }
        crate::rt::blocking(move || review_file_sync(request)).await
    }

    async fn open_in_other_app(&self, request: OpenFile) -> Result<(), Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file(&request) {
            return result;
        }
        crate::rt::blocking(move || open_external_sync(request)).await
    }

    async fn pick_files(&self, request: PickFiles) -> Result<PickedFiles, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_pick_file(&request) {
            return result;
        }
        let payload = crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            let multiple = if request.multiple { "1" } else { "0" };
            let title = request.title.clone().unwrap_or_default();
            let start_in = request.start_in.clone().unwrap_or_default();
            let filters_json = serde_json::to_string(
                &request
                    .filters
                    .iter()
                    .flat_map(|filter| filter.extensions.iter().cloned())
                    .collect::<Vec<String>>(),
            )
            .map_err(|e| Error::internal(format!("serialize filters failed: {e}")))?;
            lingxia_messaging::arkts::call_arkts(
                "chooseFile",
                &[&callback_id, multiple, &title, &start_in, &filters_json],
            )
            .map_err(|e| Error::internal(format!("Failed to choose file: {}", e)))
        })
        .await?;
        parse_file_dialog_result(&payload)
    }

    async fn pick_directory(
        &self,
        request: PickDirectory,
    ) -> Result<UserChoice<PickedPath>, Error> {
        let payload = crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            let title = request.title.clone().unwrap_or_default();
            let start_in = request.start_in.clone().unwrap_or_default();
            lingxia_messaging::arkts::call_arkts(
                "chooseDirectory",
                &[&callback_id, &title, &start_in],
            )
            .map_err(|e| Error::internal(format!("Failed to choose directory: {}", e)))
        })
        .await
        .map_err(|err| {
            if err.is(lingxia_error::code::NOT_SUPPORTED) {
                Error::not_supported(
                    "pickDirectory on this HarmonyOS device needs a startIn in lxapp storage: \
                     the system folder picker is 2-in-1 only"
                        .to_string(),
                )
            } else {
                err
            }
        })?;
        parse_file_dialog_result(&payload)?.into_directory()
    }

    async fn reveal_in_file_manager(&self, _path: &Path) -> Result<(), Error> {
        Err(Error::not_supported(
            "reveal in file manager on HarmonyOS".to_string(),
        ))
    }

    async fn read_file_reference(
        &self,
        reference: &str,
        dest: &Path,
        max_bytes: Option<u64>,
    ) -> Result<u64, Error> {
        let reference = reference.to_string();
        let dest = dest.to_string_lossy().into_owned();
        let max_bytes = max_bytes.map(|n| n.to_string()).unwrap_or_default();
        let payload = crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            lingxia_messaging::arkts::call_arkts(
                "readFileReference",
                &[&callback_id, &reference, &dest, &max_bytes],
            )
            .map_err(|e| Error::internal(format!("Failed to read file reference: {}", e)))
        })
        .await?;
        let parsed: serde_json::Value = serde_json::from_str(&payload).map_err(|e| {
            Error::internal(format!("parse read_file_reference result failed: {e}"))
        })?;
        if let Some(err) = parsed.get("error") {
            let code = err.get("code").and_then(|v| v.as_str()).unwrap_or("E_IO");
            let message = err
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("failed to read file reference")
                .to_string();
            return Err(match code {
                "E_NOT_FOUND" => Error::not_found(message),
                "E_PERMISSION_DENIED" => Error::permission_denied(message),
                "E_QUOTA" => Error::new(lingxia_error::code::QUOTA, message),
                "E_INVALID_ARG" => Error::invalid_arg(message),
                _ => Error::io(message),
            });
        }
        parsed
            .get("bytes")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| Error::internal("read_file_reference missing bytes"))
    }
}

async fn harmony_file_handle_call(op: &str, args: serde_json::Value) -> Result<String, Error> {
    let args_json = serde_json::to_string(&args)
        .map_err(|e| Error::internal(format!("serialize fileHandleCall args failed: {e}")))?;
    let op = op.to_string();
    crate::rt::native_call(|callback_id| {
        let callback_id = callback_id.to_string();
        lingxia_messaging::arkts::call_arkts("fileHandleCall", &[&callback_id, &op, &args_json])
            .map_err(|e| Error::internal(format!("Failed to call fileHandleCall({op}): {e}")))
    })
    .await
}

impl crate::traits::file_handle::FileHandles for Platform {
    async fn open_file_handle(
        &self,
        req: crate::traits::file_handle::OpenFileHandle,
    ) -> Result<UserChoice<crate::traits::file_handle::OpenedFileHandle>, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file_handle(&req) {
            return result;
        }
        let args = serde_json::json!({
            "filters": crate::file_handle_bridge::filter_extensions(&req.filters),
            "startIn": crate::file_handle_bridge::start_in_wire(&req.start_in),
        });
        let payload = harmony_file_handle_call("open", args).await?;
        crate::file_handle_bridge::parse_open_response(&payload)
    }

    async fn save_file_handle(
        &self,
        req: crate::traits::file_handle::SaveFileHandle,
    ) -> Result<
        UserChoice<(
            crate::traits::file_handle::OpenedFileHandle,
            crate::traits::file_handle::FileHandleStamp,
        )>,
        Error,
    > {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_save_file_handle(&req) {
            return result;
        }
        let cache_dir = crate::traits::host::HostEnv::app_cache_dir(self);
        let (payload_path, _scratch) =
            crate::file_handle_bridge::stage_payload(&cache_dir, &req.payload)?;
        let args = serde_json::json!({
            "suggestedName": req.suggested_name,
            "filters": crate::file_handle_bridge::filter_extensions(&req.filters),
            "startIn": crate::file_handle_bridge::start_in_wire(&req.start_in),
            "payloadPath": payload_path.to_string_lossy(),
        });
        let payload = harmony_file_handle_call("save", args).await?;
        crate::file_handle_bridge::parse_save_response(&payload)
    }

    async fn stat_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<crate::traits::file_handle::FileHandleStamp, Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || crate::path_file_handle::stat_path(&path)).await;
        }
        let payload =
            harmony_file_handle_call("stat", serde_json::json!({ "grant": grant.0 })).await?;
        crate::file_handle_bridge::parse_stamp_response(&payload)
    }

    async fn read_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
        max_bytes: u64,
    ) -> Result<(Vec<u8>, crate::traits::file_handle::FileHandleStamp), Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || {
                crate::path_file_handle::read_path(&path, max_bytes)
            })
            .await;
        }
        let cache_dir = crate::traits::host::HostEnv::app_cache_dir(self);
        let dest = crate::file_handle_bridge::ScratchFile::allocate(&cache_dir, "read")?;
        let args = serde_json::json!({
            "grant": grant.0,
            "destPath": dest.0.to_string_lossy(),
            "maxBytes": max_bytes,
        });
        let payload = harmony_file_handle_call("read", args).await?;
        let stamp = crate::file_handle_bridge::parse_stamp_response(&payload)?;
        let bytes = std::fs::read(&dest.0)
            .map_err(|e| Error::io(format!("read scratch file failed: {e}")))?;
        Ok((bytes, stamp))
    }

    async fn replace_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
        data: Vec<u8>,
    ) -> Result<crate::traits::file_handle::FileHandleStamp, Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || {
                crate::path_file_handle::replace_path(&path, &data)
            })
            .await;
        }
        let cache_dir = crate::traits::host::HostEnv::app_cache_dir(self);
        let src = crate::file_handle_bridge::ScratchFile::allocate(&cache_dir, "write")?;
        std::fs::write(&src.0, &data)
            .map_err(|e| Error::io(format!("write scratch file failed: {e}")))?;
        let args = serde_json::json!({
            "grant": grant.0,
            "srcPath": src.0.to_string_lossy(),
        });
        let payload = harmony_file_handle_call("replace", args).await?;
        crate::file_handle_bridge::parse_stamp_response(&payload)
    }

    async fn retain_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<crate::traits::file_handle::FileHandleGrant, Error> {
        if grant.0.starts_with('/') {
            return Ok(grant.clone());
        }
        let payload =
            harmony_file_handle_call("retain", serde_json::json!({ "grant": grant.0 })).await?;
        crate::file_handle_bridge::parse_retain_response(&payload, grant)
    }

    async fn release_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<(), Error> {
        if grant.0.starts_with('/') {
            return Ok(());
        }
        let payload =
            harmony_file_handle_call("release", serde_json::json!({ "grant": grant.0 })).await?;
        crate::file_handle_bridge::parse_unit_response(&payload)
    }

    async fn retained_file_handles(
        &self,
    ) -> Result<Vec<crate::traits::file_handle::FileHandleGrant>, Error> {
        let payload = harmony_file_handle_call("retained", serde_json::json!({})).await?;
        crate::file_handle_bridge::parse_retained_response(&payload)
    }

    #[cfg(feature = "dev")]
    async fn delete_file_handle_document(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<(), Error> {
        if grant.0.starts_with('/') {
            return crate::traits::file_handle::delete_path_document(grant).await;
        }
        // A picker grant reads and writes but cannot unlink, so the dev session
        // removes a test's save first; gone is what a delete wants.
        if let Err(err) = self.stat_file_handle(grant).await
            && err.code() == lingxia_error::code::NOT_FOUND
        {
            return Ok(());
        }
        let uri = grant.0.clone();
        crate::rt::blocking(move || {
            let path = path_of_uri(&uri)?;
            std::fs::remove_file(&path).map_err(|err| match err.kind() {
                std::io::ErrorKind::NotFound => Error::not_found("document not found"),
                std::io::ErrorKind::PermissionDenied => {
                    Error::permission_denied("access to the document was revoked")
                }
                _ => Error::io(format!("delete document failed: {err}")),
            })
        })
        .await
    }
}

/// Dev builds only, so the SDK carries no delete operation: the document's path behind its
/// picker grant.
#[cfg(feature = "dev")]
fn path_of_uri(uri: &str) -> Result<std::path::PathBuf, Error> {
    #[link(name = "ohfileuri")]
    unsafe extern "C" {
        fn OH_FileUri_GetPathFromUri(
            uri: *const std::ffi::c_char,
            length: std::ffi::c_uint,
            result: *mut *mut std::ffi::c_char,
        ) -> std::ffi::c_int;
    }
    let length = std::ffi::c_uint::try_from(uri.len())
        .map_err(|_| Error::invalid_arg("the document's grant is too long"))?;
    let mut result: *mut std::ffi::c_char = std::ptr::null_mut();
    // SAFETY: `uri` is valid for `length` bytes; a returned path is ours to free.
    let code = unsafe { OH_FileUri_GetPathFromUri(uri.as_ptr().cast(), length, &mut result) };
    if code != 0 || result.is_null() {
        return Err(Error::io(format!(
            "the document's grant names no path (error {code})"
        )));
    }
    let path = unsafe { std::ffi::CStr::from_ptr(result) }
        .to_string_lossy()
        .into_owned();
    unsafe { libc::free(result.cast()) };
    Ok(path.into())
}

#[derive(Deserialize)]
struct HarmonyFileDialogResult {
    canceled: bool,
    paths: Vec<String>,
    #[serde(default)]
    names: Option<Vec<Option<String>>>,
}

fn supports_native_review(request: &OpenFile) -> bool {
    if request.is_pdf_like() {
        return true;
    }

    if let Some(mime) = request.mime_type.as_deref()
        && mime.to_ascii_lowercase().starts_with("image/")
    {
        return true;
    }

    Path::new(&request.path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "heic" | "heif"
            )
        })
        .unwrap_or(false)
}

fn review_file_sync(request: OpenFile) -> Result<(), Error> {
    let mime = request.mime_type.unwrap_or_default();
    let show_menu_flag = request.show_menu.unwrap_or(true);
    let show_menu = if show_menu_flag { "1" } else { "0" };
    lingxia_messaging::arkts::call_arkts(
        "reviewDocument",
        &[request.path.as_str(), mime.as_str(), show_menu],
    )
    .map(|_| ())
    .map_err(|e| Error::internal(format!("Failed to review file on HarmonyOS: {}", e)))
}

fn open_external_sync(request: OpenFile) -> Result<(), Error> {
    let mime = request.mime_type.unwrap_or_default();
    let show_menu_flag = request.show_menu.unwrap_or(true);
    let show_menu = if show_menu_flag { "1" } else { "0" };
    lingxia_messaging::arkts::call_arkts(
        "openDocumentExternal",
        &[request.path.as_str(), mime.as_str(), show_menu],
    )
    .map(|_| ())
    .map_err(|e| Error::internal(format!("Failed to open file externally: {}", e)))
}

fn parse_file_dialog_result(payload: &str) -> Result<PickedFiles, Error> {
    let parsed: HarmonyFileDialogResult = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse file dialog result failed: {e}")))?;
    // The system picker reports URIs whose tail is the percent-encoded file
    // name; the in-app chooser overlay reports plain paths, named by their tail
    // in the logic layer.
    let names = parsed.names.or_else(|| {
        Some(
            parsed
                .paths
                .iter()
                .map(|path| uri_tail_name(path))
                .collect(),
        )
    });
    PickedFiles::from_wire(parsed.canceled, parsed.paths, names)
}

fn uri_tail_name(uri: &str) -> Option<String> {
    if !uri.contains("://") {
        return None;
    }
    let tail = uri.trim_end_matches('/').rsplit('/').next()?;
    let decoded = percent_encoding::percent_decode_str(tail)
        .decode_utf8()
        .ok()?;
    (!decoded.is_empty()).then(|| decoded.into_owned())
}
