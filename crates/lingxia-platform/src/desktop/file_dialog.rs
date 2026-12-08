use crate::traits::UserChoice;
use crate::traits::file::{FileDialogFilter, PickDirectory, PickFiles, PickedFiles, PickedPath};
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
            &request.default_path,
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
                "defaultPath": request.default_path,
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
        &request.default_path,
    );
    match dialog.pick_folder().await {
        Some(handle) => Ok(UserChoice::Chosen(picked(handle))),
        None => Ok(UserChoice::Dismissed),
    }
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
    default_path: &Option<String>,
) -> rfd::AsyncFileDialog {
    if let Some(value) = title {
        dialog = dialog.set_title(value);
    }
    if let Some(value) = default_path {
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
