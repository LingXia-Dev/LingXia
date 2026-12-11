use super::app::Platform;
#[cfg(target_os = "macos")]
use super::ffi::reveal_in_file_manager;
use super::ffi::{open_document_external, review_document};
#[cfg(target_os = "ios")]
use super::ffi::{pick_directory, pick_file};
use crate::traits::UserChoice;
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
use crate::traits::file_handle::{
    FileHandleGrant, FileHandleStamp, FileHandles, OpenFileHandle, OpenedFileHandle,
    SaveFileHandle,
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
        let _ = req;
        Err(Error::not_supported("open_file_handle on iOS"))
    }

    async fn save_file_handle(
        &self,
        req: SaveFileHandle,
    ) -> Result<UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_save_file_handle(&req) {
            return result;
        }
        let _ = req;
        Err(Error::not_supported("save_file_handle on iOS"))
    }

    async fn stat_file_handle(&self, grant: &FileHandleGrant) -> Result<FileHandleStamp, Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || crate::path_file_handle::stat_path(&path)).await;
        }
        Err(Error::not_supported("stat_file_handle on iOS"))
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
        Err(Error::not_supported("read_file_handle on iOS"))
    }

    async fn replace_file_handle(
        &self,
        grant: &FileHandleGrant,
        data: Vec<u8>,
    ) -> Result<FileHandleStamp, Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || crate::path_file_handle::replace_path(&path, &data))
                .await;
        }
        Err(Error::not_supported("replace_file_handle on iOS"))
    }
}
