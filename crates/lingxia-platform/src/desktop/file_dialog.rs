use crate::traits::UserChoice;
use crate::traits::file::{FileDialogFilter, PickDirectory, PickFiles, PickedFiles, PickedPath};
use crate::traits::file_handle::{
    DialogStartIn, FileHandleStamp, OpenFileHandle, OpenedFileHandle, SaveFileHandle,
};
use lingxia_error::Error;

// Async dialogs, deliberately: the sync `rfd::FileDialog` runs `runModal` on
// the main thread, which parks the whole app's runloop for as long as the
// panel is up — WebView JS callbacks stop being delivered, so every Logic
// eval in every lxapp times out until a human dismisses the panel. The async
// dialog presents the same panel through a completion-driven future instead,
// so the runloop (and everything on it) stays live while the user decides.

pub async fn pick_file_desktop(request: PickFiles) -> Result<PickedFiles, Error> {
    let dialog = apply_filters(
        apply_common_options(
            rfd::AsyncFileDialog::new(),
            &request.title,
            &request.start_in,
        ),
        &request.filters,
    );

    #[cfg(feature = "dev")]
    if let Some(answer) = crate::system_answer::take("pick.file") {
        crate::system_answer::record(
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
        drop(dialog);
        return booked_file_result(answer);
    }

    if request.multiple {
        match dialog.pick_files().await {
            Some(handles) => Ok(completed(handles)),
            None => Ok(PickedFiles::Dismissed),
        }
    } else {
        match dialog.pick_file().await {
            Some(handle) => Ok(completed([handle])),
            None => Ok(PickedFiles::Dismissed),
        }
    }
}

#[cfg(feature = "dev")]
fn booked_file_result(
    answer: crate::system_answer::SystemDialogAnswer,
) -> Result<PickedFiles, Error> {
    if answer.denied {
        return Err(Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "system file picker permission denied",
        ));
    }
    if answer.over_limit {
        return Err(Error::invalid_arg("selected files exceed limit"));
    }
    if answer.cancel {
        return Ok(PickedFiles::Dismissed);
    }
    Ok(PickedFiles::Chosen(
        answer
            .files
            .into_iter()
            .map(|path| {
                let name = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned);
                PickedPath {
                    path,
                    name,
                    size: None,
                }
            })
            .collect(),
    ))
}

pub async fn pick_directory_desktop(
    request: PickDirectory,
) -> Result<UserChoice<PickedPath>, Error> {
    let dialog = apply_common_options(
        rfd::AsyncFileDialog::new(),
        &request.title,
        &request.start_in,
    );
    match dialog.pick_folder().await {
        Some(handle) => Ok(UserChoice::Chosen(picked(handle))),
        None => Ok(UserChoice::Dismissed),
    }
}

fn start_in_dir(start_in: &Option<DialogStartIn>) -> Option<String> {
    match start_in {
        Some(DialogStartIn::Path(path)) => {
            let dir = if path.is_dir() {
                path.as_path()
            } else {
                path.parent().unwrap_or(path.as_path())
            };
            Some(dir.to_string_lossy().into_owned())
        }
        Some(DialogStartIn::Grant(grant)) => {
            let path = std::path::Path::new(&grant.0);
            let dir = if path.is_dir() {
                path
            } else {
                path.parent().unwrap_or(path)
            };
            Some(dir.to_string_lossy().into_owned())
        }
        None => None,
    }
}

pub async fn open_file_handle_desktop(
    request: OpenFileHandle,
) -> Result<UserChoice<OpenedFileHandle>, Error> {
    #[cfg(feature = "dev")]
    if let Some(result) = crate::system_answer::try_open_file_handle(&request) {
        return result;
    }

    let start_dir = start_in_dir(&request.start_in);
    let dialog = apply_filters(
        apply_common_options(rfd::AsyncFileDialog::new(), &None, &start_dir),
        &request.filters,
    );
    match dialog.pick_file().await {
        Some(handle) => Ok(UserChoice::Chosen(
            crate::path_file_handle::opened_from_path(handle.path()),
        )),
        None => Ok(UserChoice::Dismissed),
    }
}

pub async fn save_file_handle_desktop(
    request: SaveFileHandle,
) -> Result<UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error> {
    #[cfg(feature = "dev")]
    if let Some(result) = crate::system_answer::try_save_file_handle(&request) {
        return result;
    }

    let start_dir = start_in_dir(&request.start_in);
    let mut dialog = apply_filters(
        apply_common_options(rfd::AsyncFileDialog::new(), &None, &start_dir),
        &request.filters,
    );
    if !request.suggested_name.is_empty() {
        dialog = dialog.set_file_name(&request.suggested_name);
    }
    let Some(handle) = dialog.save_file().await else {
        return Ok(UserChoice::Dismissed);
    };
    let path = handle.path().to_path_buf();
    let payload = request.payload;
    let saved = crate::rt::blocking(move || crate::path_file_handle::save_new_path(&path, payload))
        .await?;
    Ok(UserChoice::Chosen(saved))
}

fn completed(handles: impl IntoIterator<Item = rfd::FileHandle>) -> PickedFiles {
    PickedFiles::Chosen(handles.into_iter().map(picked).collect())
}

fn picked(handle: rfd::FileHandle) -> PickedPath {
    PickedPath {
        path: handle.path().to_string_lossy().into_owned(),
        name: Some(handle.file_name()),
        size: None,
    }
}

fn apply_common_options(
    mut dialog: rfd::AsyncFileDialog,
    title: &Option<String>,
    start_in: &Option<String>,
) -> rfd::AsyncFileDialog {
    if let Some(value) = title {
        dialog = dialog.set_title(value);
    }
    if let Some(value) = start_in {
        dialog = dialog.set_directory(value);
    }
    dialog
}

fn apply_filters(
    mut dialog: rfd::AsyncFileDialog,
    filters: &[FileDialogFilter],
) -> rfd::AsyncFileDialog {
    for filter in filters {
        if filter.extensions.is_empty() {
            continue;
        }
        let name = filter.name.as_deref().unwrap_or("Files");
        let exts: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(name, &exts);
    }
    dialog
}
