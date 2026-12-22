//! File chooser support for browser tab WebViews: accept-type mapping and
//! routing chooser requests through the host file dialogs.

use crate::BUILTIN_BROWSER_APPID;
use lingxia_platform::traits::UserChoice;
use lingxia_platform::traits::file::{
    FileDialogFilter, Files, PickDirectory, PickFiles, PickedPath,
};
use lingxia_webview::{FileChooserFile, FileChooserRequest, FileChooserResponse};
use lxapp::{LxApp, publish_app_event};
use std::sync::Arc;

fn extensions_for_accept_token(value: &str) -> Vec<&'static str> {
    match value {
        "image/*" => vec![
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "heic", "heif",
        ],
        "audio/*" => vec!["mp3", "wav", "aac", "m4a", "ogg", "flac"],
        "video/*" => vec!["mp4", "mov", "m4v", "webm", "mkv", "avi"],
        "text/*" => vec!["txt", "md", "csv", "log"],
        "application/pdf" => vec!["pdf"],
        "application/zip" => vec!["zip"],
        "application/json" => vec!["json"],
        "text/plain" => vec!["txt"],
        "text/csv" => vec!["csv"],
        "text/markdown" => vec!["md"],
        "application/msword" => vec!["doc"],
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => vec!["docx"],
        "application/vnd.ms-excel" => vec!["xls"],
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => vec!["xlsx"],
        "application/vnd.ms-powerpoint" => vec!["ppt"],
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => vec!["pptx"],
        _ => Vec::new(),
    }
}

fn file_filters_from_accept_types(accept_types: &[String]) -> Vec<FileDialogFilter> {
    let mut extensions: Vec<String> = accept_types
        .iter()
        .flat_map(|raw| raw.split(','))
        .map(str::trim)
        .filter_map(|value| {
            if value.is_empty() {
                return None;
            }
            if let Some(stripped) = value.strip_prefix('.') {
                return (!stripped.is_empty()).then(|| stripped.to_ascii_lowercase());
            }
            if value.contains('/') {
                return None;
            }
            Some(value.to_ascii_lowercase())
        })
        .collect();

    for accept_type in accept_types
        .iter()
        .flat_map(|raw| raw.split(','))
        .map(str::trim)
    {
        if accept_type.is_empty() {
            continue;
        }
        extensions.extend(
            extensions_for_accept_token(&accept_type.to_ascii_lowercase())
                .into_iter()
                .map(str::to_string),
        );
    }

    extensions.sort();
    extensions.dedup();

    if extensions.is_empty() {
        Vec::new()
    } else {
        vec![FileDialogFilter {
            name: Some("Files".to_string()),
            extensions,
        }]
    }
}

fn publish_browser_file_chooser_failed_event(request: &FileChooserRequest, error: &str) {
    let payload = serde_json::json!({
        "error": error,
        "acceptTypes": request.accept_types,
        "allowMultiple": request.allow_multiple,
        "allowDirectories": request.allow_directories,
        "capture": request.capture,
        "sourcePageUrl": request.source_page_url,
    });
    let _ = publish_app_event(
        BUILTIN_BROWSER_APPID,
        "FileChooserFailed",
        Some(payload.to_string()),
    );
}

/// The chooser's dialog, scoped to the app that owns the browser: only its bookings answer it.
async fn presented<U, F: std::future::Future<Output = Result<U, lingxia_error::Error>>>(
    owner: &LxApp,
    kind: &'static str,
    call: impl FnOnce() -> F,
) -> Result<U, lingxia_error::Error> {
    lingxia_platform::dialog_scope::presented(
        &owner.appid,
        kind,
        serde_json::Value::default,
        |_| lingxia_platform::dialog_scope::DialogOutcome::Dismissed,
        call,
    )
    .await
}

pub(crate) async fn browser_choose_files(
    owner: Arc<LxApp>,
    request: FileChooserRequest,
) -> FileChooserResponse {
    if request.allow_directories {
        let picked = || {
            owner.platform.pick_directory(PickDirectory {
                title: Some("Choose folder".to_string()),
                start_in: None,
                owner: owner.dialog_owner(),
            })
        };
        return match presented(&owner, "pick.directory", picked).await {
            Ok(UserChoice::Chosen(entry)) => chosen_files(vec![entry]),
            Ok(UserChoice::Dismissed) => FileChooserResponse::Cancel,
            Err(err) => {
                publish_browser_file_chooser_failed_event(&request, &err.to_string());
                lxapp::warn!(
                    "[InternalBrowser] file chooser directory request failed: {}",
                    err
                );
                FileChooserResponse::Error(err.to_string())
            }
        };
    }

    let picked = || {
        owner.platform.pick_files(PickFiles {
            multiple: request.allow_multiple,
            filters: file_filters_from_accept_types(&request.accept_types),
            title: Some("Choose file".to_string()),
            start_in: None,
            owner: owner.dialog_owner(),
        })
    };
    match presented(&owner, "pick.file", picked).await {
        Ok(UserChoice::Chosen(entries)) => chosen_files(entries),
        Ok(UserChoice::Dismissed) => FileChooserResponse::Cancel,
        Err(err) => {
            publish_browser_file_chooser_failed_event(&request, &err.to_string());
            lxapp::warn!("[InternalBrowser] file chooser request failed: {}", err);
            FileChooserResponse::Error(err.to_string())
        }
    }
}

/// No entries is answered as a dismissal, as the page expects some file or none.
fn chosen_files(entries: Vec<PickedPath>) -> FileChooserResponse {
    if entries.is_empty() {
        return FileChooserResponse::Cancel;
    }
    FileChooserResponse::Files(
        entries
            .into_iter()
            .map(|entry| entry.path)
            .map(|value| FileChooserFile {
                path: (!value.contains("://")).then_some(value.clone()),
                uri: value.contains("://").then_some(value),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::file_filters_from_accept_types;

    fn extensions(accept: &[&str]) -> Vec<String> {
        let accept: Vec<String> = accept.iter().map(|value| value.to_string()).collect();
        file_filters_from_accept_types(&accept)
            .into_iter()
            .flat_map(|filter| filter.extensions)
            .collect()
    }

    #[test]
    fn maps_extensions_and_known_mime_types_to_one_filter() {
        assert_eq!(
            extensions(&[".PDF", "text/csv", "image/png"]),
            vec!["csv".to_string(), "pdf".to_string()]
        );
        assert!(extensions(&["image/*"]).contains(&"png".to_string()));
        assert_eq!(
            extensions(&[".txt, .md"]),
            vec!["md".to_string(), "txt".to_string()]
        );
    }

    #[test]
    fn an_empty_or_unknown_accept_list_leaves_the_chooser_unfiltered() {
        assert!(file_filters_from_accept_types(&[]).is_empty());
        assert!(extensions(&["application/x-unknown"]).is_empty());
    }
}
