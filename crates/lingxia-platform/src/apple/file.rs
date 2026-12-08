use super::app::Platform;
#[cfg(target_os = "macos")]
use super::ffi::reveal_in_file_manager;
use super::ffi::{open_document_external, review_document};
#[cfg(target_os = "ios")]
use super::ffi::{pick_directory, pick_file};
use crate::traits::UserChoice;
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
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
        let default_path = request.default_path.clone().unwrap_or_default();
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
            &default_path,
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
        let default_path = request.default_path.clone().unwrap_or_default();
        if pick_directory(&title, &default_path, callback_id) {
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
