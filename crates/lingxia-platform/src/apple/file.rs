use super::app::Platform;
#[cfg(target_os = "macos")]
use super::ffi::reveal_in_file_manager;
#[cfg(target_os = "ios")]
use super::ffi::{file_handle_call, pick_directory, pick_file};
use super::ffi::{open_document_external, review_document};
use crate::traits::UserChoice;
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
use crate::traits::file_handle::{
    FileHandleGrant, FileHandleStamp, FileHandles, OpenFileHandle, OpenedFileHandle, SaveFileHandle,
};
use lingxia_error::Error;
#[cfg(target_os = "ios")]
use serde::Deserialize;
use std::path::Path;

fn review_file_sync(request: OpenFile) -> Result<(), Error> {
    let mime = request.mime_type.unwrap_or_default();
    let show_menu = request.show_menu.unwrap_or(true);
    if review_document(&request.path, &mime, show_menu) {
        Ok(())
    } else {
        Err(Error::internal(
            "Failed to review file on Apple platform".to_string(),
        ))
    }
}

fn open_external_sync(request: OpenFile) -> Result<(), Error> {
    let mime = request.mime_type.unwrap_or_default();
    let show_menu = request.show_menu.unwrap_or(true);
    if open_document_external(&request.path, &mime, show_menu) {
        Ok(())
    } else {
        Err(Error::internal(
            "Failed to open file externally on Apple platform".to_string(),
        ))
    }
}

fn reveal_in_file_manager_sync(path: String) -> Result<(), Error> {
    #[cfg(target_os = "macos")]
    {
        if reveal_in_file_manager(&path) {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to reveal path in file manager on Apple platform".to_string(),
            ))
        }
    }
    #[cfg(target_os = "ios")]
    {
        let _ = path;
        Err(Error::not_supported(
            "reveal_in_file_manager is not supported on iOS".to_string(),
        ))
    }
}

#[cfg(target_os = "ios")]
#[derive(Deserialize)]
struct AppleFileDialogResult {
    canceled: bool,
    paths: Vec<String>,
    #[serde(default)]
    names: Option<Vec<Option<String>>>,
}

#[cfg(target_os = "ios")]
fn parse_file_dialog_result(payload: &str) -> Result<PickedFiles, Error> {
    let parsed: AppleFileDialogResult = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse file dialog result failed: {e}")))?;
    PickedFiles::from_wire(parsed.canceled, parsed.paths, parsed.names)
}

#[cfg(target_os = "ios")]
async fn pick_file_ios(request: PickFiles) -> Result<PickedFiles, Error> {
    let payload = crate::rt::native_call(|callback_id| {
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
        if pick_file(
            &title,
            &start_in,
            request.multiple,
            &filters_json,
            callback_id,
        ) {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to start pick_file on Apple platform".to_string(),
            ))
        }
    })
    .await?;
    parse_file_dialog_result(&payload)
}

#[cfg(target_os = "ios")]
async fn pick_directory_ios(request: PickDirectory) -> Result<PickedFiles, Error> {
    let payload = crate::rt::native_call(|callback_id| {
        let title = request.title.clone().unwrap_or_default();
        let start_in = request.start_in.clone().unwrap_or_default();
        if pick_directory(&title, &start_in, callback_id) {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to start pick_directory on Apple platform".to_string(),
            ))
        }
    })
    .await?;
    parse_file_dialog_result(&payload)
}

impl Files for Platform {
    async fn preview_file(&self, request: OpenFile) -> Result<(), Error> {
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

    async fn reveal_in_file_manager(&self, path: &Path) -> Result<(), Error> {
        let path = path.to_string_lossy().into_owned();
        crate::rt::blocking(move || reveal_in_file_manager_sync(path)).await
    }

    #[cfg(target_os = "macos")]
    async fn pick_files(&self, request: PickFiles) -> Result<PickedFiles, Error> {
        crate::desktop::file_dialog::pick_file_desktop(request).await
    }

    #[cfg(target_os = "ios")]
    async fn pick_files(&self, request: PickFiles) -> Result<PickedFiles, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_pick_file(&request) {
            return result;
        }
        pick_file_ios(request).await
    }

    #[cfg(target_os = "macos")]
    async fn pick_directory(
        &self,
        request: PickDirectory,
    ) -> Result<UserChoice<PickedPath>, Error> {
        crate::desktop::file_dialog::pick_directory_desktop(request).await
    }

    #[cfg(target_os = "ios")]
    async fn pick_directory(
        &self,
        request: PickDirectory,
    ) -> Result<UserChoice<PickedPath>, Error> {
        pick_directory_ios(request).await?.into_directory()
    }
}

#[cfg(target_os = "macos")]
impl FileHandles for Platform {
    async fn open_file_handle(
        &self,
        req: OpenFileHandle,
    ) -> Result<UserChoice<OpenedFileHandle>, Error> {
        crate::desktop::file_dialog::open_file_handle_desktop(req).await
    }

    async fn save_file_handle(
        &self,
        req: SaveFileHandle,
    ) -> Result<UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error> {
        crate::desktop::file_dialog::save_file_handle_desktop(req).await
    }

    async fn stat_file_handle(&self, grant: &FileHandleGrant) -> Result<FileHandleStamp, Error> {
        let path = std::path::PathBuf::from(&grant.0);
        crate::rt::blocking(move || crate::path_file_handle::stat_path(&path)).await
    }

    async fn read_file_handle(
        &self,
        grant: &FileHandleGrant,
        max_bytes: u64,
    ) -> Result<(Vec<u8>, FileHandleStamp), Error> {
        let path = std::path::PathBuf::from(&grant.0);
        crate::rt::blocking(move || crate::path_file_handle::read_path(&path, max_bytes)).await
    }

    async fn replace_file_handle(
        &self,
        grant: &FileHandleGrant,
        data: Vec<u8>,
    ) -> Result<FileHandleStamp, Error> {
        let path = std::path::PathBuf::from(&grant.0);
        crate::rt::blocking(move || crate::path_file_handle::replace_path(&path, &data)).await
    }

    async fn retain_file_handle(&self, grant: &FileHandleGrant) -> Result<FileHandleGrant, Error> {
        Ok(grant.clone())
    }

    async fn release_file_handle(&self, _grant: &FileHandleGrant) -> Result<(), Error> {
        Ok(())
    }

    async fn retained_file_handles(&self) -> Result<Vec<FileHandleGrant>, Error> {
        Ok(Vec::new())
    }

    #[cfg(feature = "dev")]
    async fn delete_file_handle_document(&self, grant: &FileHandleGrant) -> Result<(), Error> {
        crate::traits::file_handle::delete_path_document(grant).await
    }
}

#[cfg(target_os = "ios")]
async fn ios_file_handle_call(op: &str, args: serde_json::Value) -> Result<String, Error> {
    let args_json = serde_json::to_string(&args)
        .map_err(|e| Error::internal(format!("serialize fileHandleCall args failed: {e}")))?;
    let op = op.to_string();
    crate::rt::native_call(|callback_id| {
        if file_handle_call(callback_id, &op, &args_json) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to start iOS fileHandleCall({op})"
            )))
        }
    })
    .await
}

#[cfg(target_os = "ios")]
impl FileHandles for Platform {
    async fn open_file_handle(
        &self,
        req: OpenFileHandle,
    ) -> Result<UserChoice<OpenedFileHandle>, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file_handle(&req) {
            return result;
        }
        let args = serde_json::json!({
            "filters": crate::file_handle_bridge::filter_extensions(&req.filters),
            "startIn": crate::file_handle_bridge::start_in_wire(&req.start_in),
        });
        let payload = ios_file_handle_call("open", args).await?;
        crate::file_handle_bridge::parse_open_response(&payload)
    }

    async fn save_file_handle(
        &self,
        req: SaveFileHandle,
    ) -> Result<UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error> {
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
        let payload = ios_file_handle_call("save", args).await?;
        crate::file_handle_bridge::parse_save_response(&payload)
    }

    async fn stat_file_handle(&self, grant: &FileHandleGrant) -> Result<FileHandleStamp, Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || crate::path_file_handle::stat_path(&path)).await;
        }
        let payload = ios_file_handle_call("stat", serde_json::json!({ "grant": grant.0 })).await?;
        crate::file_handle_bridge::parse_stamp_response(&payload)
    }

    async fn read_file_handle(
        &self,
        grant: &FileHandleGrant,
        max_bytes: u64,
    ) -> Result<(Vec<u8>, FileHandleStamp), Error> {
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
        let payload = ios_file_handle_call("read", args).await?;
        let stamp = crate::file_handle_bridge::parse_stamp_response(&payload)?;
        let bytes = std::fs::read(&dest.0)
            .map_err(|e| Error::io(format!("read scratch file failed: {e}")))?;
        Ok((bytes, stamp))
    }

    async fn replace_file_handle(
        &self,
        grant: &FileHandleGrant,
        data: Vec<u8>,
    ) -> Result<FileHandleStamp, Error> {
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
        let payload = ios_file_handle_call("replace", args).await?;
        crate::file_handle_bridge::parse_stamp_response(&payload)
    }

    // A bookmark grant outlives the process by itself; a stale one is re-minted on resolve.
    async fn retain_file_handle(&self, grant: &FileHandleGrant) -> Result<FileHandleGrant, Error> {
        Ok(grant.clone())
    }

    async fn release_file_handle(&self, _grant: &FileHandleGrant) -> Result<(), Error> {
        Ok(())
    }

    async fn retained_file_handles(&self) -> Result<Vec<FileHandleGrant>, Error> {
        Ok(Vec::new())
    }

    #[cfg(feature = "dev")]
    async fn delete_file_handle_document(&self, grant: &FileHandleGrant) -> Result<(), Error> {
        if grant.0.starts_with('/') {
            return crate::traits::file_handle::delete_path_document(grant).await;
        }
        let grant = grant.0.clone();
        crate::rt::blocking(move || delete_bookmarked_document(&grant)).await
    }
}

/// Dev builds only, so the SDK carries no delete operation: removes a test's saved document
/// under its bookmark's access.
#[cfg(all(target_os = "ios", feature = "dev"))]
fn delete_bookmarked_document(grant: &str) -> Result<(), Error> {
    use base64::Engine as _;
    use objc2_foundation::{NSData, NSFileManager, NSURL, NSURLBookmarkResolutionOptions};
    let revoked = || Error::permission_denied("access to the file was revoked");
    let missing = || Error::not_found("file not found");
    let Some(encoded) = grant.strip_prefix("bookmark:") else {
        return std::fs::remove_file(grant).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => missing(),
            _ => Error::io(format!("delete document failed: {err}")),
        });
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| revoked())?;
    let data = NSData::with_bytes(&bytes);
    let mut stale = objc2::runtime::Bool::NO;
    // SAFETY: `stale` outlives the call.
    let url = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &data,
            NSURLBookmarkResolutionOptions::empty(),
            None,
            &mut stale,
        )
    }
    .map_err(|error| match error.code() {
        4 | 260 => missing(),
        _ => revoked(),
    })?;
    // A deleted document sits in Recently Deleted, where its bookmark still resolves.
    if url
        .path()
        .is_some_and(|path| path.to_string().split('/').any(|part| part == ".Trash"))
    {
        return Err(missing());
    }
    // SAFETY: balanced below.
    let accessed = unsafe { url.startAccessingSecurityScopedResource() };
    let removed = NSFileManager::defaultManager().removeItemAtURL_error(&url);
    if accessed {
        unsafe { url.stopAccessingSecurityScopedResource() };
    }
    removed.map_err(|error| match error.code() {
        4 | 260 => missing(),
        _ => Error::io("delete document failed"),
    })
}
