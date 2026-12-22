use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Command;

use lingxia_webview::{FileChooserFile, FileChooserResponse};

use super::Platform;
use super::file_dialog::{self, DialogFilter, DialogKind, OpenDialog, SaveDialog};
use crate::traits::UserChoice;
use crate::traits::file::{
    FileDialogFilter, Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath,
};
use crate::traits::file_handle::{
    DialogStartIn, FileHandleGrant, FileHandleStamp, FileHandles, OpenFileHandle, OpenedFileHandle,
    SaveFileHandle,
};
use lingxia_error::Error;

impl Platform {
    pub fn file_chooser_handler(
        &self,
    ) -> impl Fn(
        lingxia_webview::FileChooserRequest,
    ) -> std::pin::Pin<Box<dyn Future<Output = FileChooserResponse> + Send>>
    + Clone
    + Send
    + Sync
    + 'static {
        let platform = self.clone();
        move |request| {
            let platform = platform.clone();
            Box::pin(async move { platform.handle_file_chooser(request).await })
        }
    }

    async fn handle_file_chooser(
        &self,
        request: lingxia_webview::FileChooserRequest,
    ) -> FileChooserResponse {
        if request.capture {
            return FileChooserResponse::Error(
                "capture file chooser is not supported on Windows yet".to_string(),
            );
        }

        let result = if request.allow_directories {
            self.pick_directory(PickDirectory {
                title: Some(crate::i18n::text(
                    "file_chooser.select_folder",
                    "Select folder",
                )),
                start_in: None,
                owner: None,
            })
            .await
            .map(|choice| choice.map(|entry| vec![entry]))
        } else {
            self.pick_files(PickFiles {
                multiple: request.allow_multiple,
                filters: filters_from_accept_types(&request.accept_types),
                title: Some(crate::i18n::text("file_chooser.select_file", "Select file")),
                start_in: None,
                owner: None,
            })
            .await
        };

        match result {
            Ok(UserChoice::Dismissed) => FileChooserResponse::Cancel,
            Ok(UserChoice::Chosen(entries)) => FileChooserResponse::Files(
                entries
                    .into_iter()
                    .map(|entry| FileChooserFile {
                        path: Some(entry.path),
                        uri: None,
                    })
                    .collect(),
            ),
            Err(err) => FileChooserResponse::Error(err.to_string()),
        }
    }
}

impl Files for Platform {
    fn preview_file(&self, request: OpenFile) -> impl Future<Output = Result<(), Error>> + Send {
        async move {
            #[cfg(feature = "dev")]
            if let Some(result) = crate::system_answer::try_open_file(&request) {
                return result;
            }
            crate::rt::blocking(move || open_with_shell(&request.path)).await
        }
    }

    fn open_in_other_app(
        &self,
        request: OpenFile,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async move {
            #[cfg(feature = "dev")]
            if let Some(result) = crate::system_answer::try_open_file(&request) {
                return result;
            }
            crate::rt::blocking(move || open_with_shell(&request.path)).await
        }
    }

    fn reveal_in_file_manager(
        &self,
        path: &Path,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        // explorer /select, requires backslashes and exits non-zero even on
        // success, so only spawn failures are reported.
        let path = path.to_string_lossy().replace('/', "\\");
        async move {
            Command::new("explorer")
                .arg(format!("/select,{path}"))
                .spawn()
                .map(drop)
                .map_err(|err| Error::internal(format!("failed to start explorer: {err}")))
        }
    }

    fn pick_files(
        &self,
        request: PickFiles,
    ) -> impl Future<Output = Result<PickedFiles, Error>> + Send {
        #[cfg(feature = "dev")]
        let answered = crate::system_answer::try_pick_file(&request);
        #[cfg(not(feature = "dev"))]
        let answered = None;
        let dialog = OpenDialog {
            kind: DialogKind::File {
                multiple: request.multiple,
            },
            title: request.title,
            start_in: request.start_in,
            filters: request
                .filters
                .into_iter()
                .map(|filter| DialogFilter {
                    name: filter.name.unwrap_or_else(|| "Files".to_string()),
                    extensions: filter.extensions,
                })
                .collect(),
            owner: request.owner,
        };
        async move {
            match answered {
                Some(result) => result,
                None => pick(dialog).await,
            }
        }
    }

    fn pick_directory(
        &self,
        request: PickDirectory,
    ) -> impl Future<Output = Result<UserChoice<PickedPath>, Error>> + Send {
        let picked = pick(OpenDialog {
            kind: DialogKind::Folder,
            title: request.title,
            start_in: request.start_in,
            filters: Vec::new(),
            owner: request.owner,
        });
        async move { picked.await?.into_directory() }
    }
}

fn start_in_dir_windows(start_in: Option<DialogStartIn>) -> Option<String> {
    let path = match start_in? {
        DialogStartIn::Path(p) => p,
        DialogStartIn::Grant(g) => PathBuf::from(g.0),
    };
    let dir = if path.is_dir() {
        path
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or(path)
    };
    Some(dir.to_string_lossy().into_owned())
}

impl FileHandles for Platform {
    async fn open_file_handle(
        &self,
        req: OpenFileHandle,
    ) -> Result<UserChoice<OpenedFileHandle>, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file_handle(&req) {
            return result;
        }
        let dialog = OpenDialog {
            kind: DialogKind::File { multiple: false },
            title: None,
            start_in: start_in_dir_windows(req.start_in),
            filters: req
                .filters
                .into_iter()
                .map(|filter| DialogFilter {
                    name: filter.name.unwrap_or_else(|| "Files".to_string()),
                    extensions: filter.extensions,
                })
                .collect(),
            owner: req.owner,
        };
        let Some(paths) = file_dialog::show(dialog).await? else {
            return Ok(UserChoice::Dismissed);
        };
        let Some(first) = paths.into_iter().next() else {
            return Ok(UserChoice::Dismissed);
        };
        Ok(UserChoice::Chosen(
            crate::path_file_handle::opened_from_path(&first),
        ))
    }

    async fn save_file_handle(
        &self,
        req: SaveFileHandle,
    ) -> Result<UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_save_file_handle(&req) {
            return result;
        }
        let dialog = SaveDialog {
            suggested_name: req.suggested_name,
            start_in: start_in_dir_windows(req.start_in),
            filters: req
                .filters
                .into_iter()
                .map(|filter| DialogFilter {
                    name: filter.name.unwrap_or_else(|| "Files".to_string()),
                    extensions: filter.extensions,
                })
                .collect(),
            owner: req.owner,
        };
        let Some(path) = file_dialog::show_save(dialog).await? else {
            return Ok(UserChoice::Dismissed);
        };
        let payload = req.payload;
        let saved =
            crate::rt::blocking(move || crate::path_file_handle::save_new_path(&path, payload))
                .await?;
        Ok(UserChoice::Chosen(saved))
    }

    async fn stat_file_handle(&self, grant: &FileHandleGrant) -> Result<FileHandleStamp, Error> {
        let path = PathBuf::from(&grant.0);
        crate::rt::blocking(move || crate::path_file_handle::stat_path(&path)).await
    }

    async fn read_file_handle(
        &self,
        grant: &FileHandleGrant,
        max_bytes: u64,
    ) -> Result<(Vec<u8>, FileHandleStamp), Error> {
        let path = PathBuf::from(&grant.0);
        crate::rt::blocking(move || crate::path_file_handle::read_path(&path, max_bytes)).await
    }

    async fn replace_file_handle(
        &self,
        grant: &FileHandleGrant,
        data: Vec<u8>,
    ) -> Result<FileHandleStamp, Error> {
        let path = PathBuf::from(&grant.0);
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
}

async fn pick(dialog: OpenDialog) -> Result<PickedFiles, Error> {
    let Some(paths) = file_dialog::show(dialog).await? else {
        return Ok(PickedFiles::Dismissed);
    };
    Ok(PickedFiles::Chosen(
        paths
            .into_iter()
            .map(|path| PickedPath {
                name: path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
                path: path.to_string_lossy().into_owned(),
                size: None,
            })
            .collect(),
    ))
}

fn filters_from_accept_types(accept_types: &[String]) -> Vec<FileDialogFilter> {
    let mut extensions: Vec<String> = Vec::new();
    for accept in accept_types {
        let accept = accept.trim().to_ascii_lowercase();
        let mapped: Vec<String> = if let Some(ext) = accept.strip_prefix('.') {
            vec![ext.to_string()]
        } else {
            match accept.as_str() {
                "image/*" => ["png", "jpg", "jpeg", "gif", "bmp", "webp"]
                    .map(String::from)
                    .to_vec(),
                "video/*" => ["mp4", "mov", "avi", "mkv", "webm"]
                    .map(String::from)
                    .to_vec(),
                "audio/*" => ["mp3", "wav", "m4a", "flac", "ogg"]
                    .map(String::from)
                    .to_vec(),
                _ => accept
                    .split_once('/')
                    .and_then(|(_, subtype)| subtype.split('+').next())
                    .map(|ext| vec![ext.to_string()])
                    .unwrap_or_default(),
            }
        };
        for ext in mapped {
            if !ext.is_empty() && !ext.contains('*') && !extensions.contains(&ext) {
                extensions.push(ext);
            }
        }
    }
    if extensions.is_empty() {
        Vec::new()
    } else {
        vec![FileDialogFilter {
            name: None,
            extensions,
        }]
    }
}

/// Blocking shell open; call via `crate::rt::blocking` from async contexts.
pub(super) fn open_with_shell(target: &str) -> Result<(), Error> {
    let status = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", target])
        .status()
        .map_err(|err| Error::internal(format!("failed to launch shell open: {err}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::internal(format!(
            "shell open exited with status {status}"
        )))
    }
}

/// Shell open for sync trait methods that cannot offload to a blocking task:
/// launch without waiting so the executor thread never blocks on the child.
pub(super) fn open_with_shell_detached(target: &str) -> Result<(), Error> {
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", target])
        .spawn()
        .map(drop)
        .map_err(|err| Error::internal(format!("failed to launch shell open: {err}")))
}

/// Open `target` with the app associated with its scheme or type, and wait for the shell's
/// answer: business code 1006 when nothing on this machine is associated with it.
pub(super) fn open_url_with_shell(target: &str) -> Result<(), Error> {
    use windows::Win32::Foundation::{ERROR_NO_ASSOCIATION, HWND};
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    let file = HSTRING::from(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // No shell dialog: a missing association is the caller's to report.
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        hwnd: HWND::default(),
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // Some protocol handlers are COM objects that need an apartment on this thread.
    let initialized =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
    let result = unsafe { ShellExecuteExW(&mut info) };
    if initialized {
        unsafe { CoUninitialize() };
    }
    match result {
        Ok(()) => Ok(()),
        Err(err) if err.code() == ERROR_NO_ASSOCIATION.to_hresult() => {
            Err(Error::business(1006, format!("no app opens {target}")))
        }
        Err(err) => Err(Error::internal(format!(
            "shell open failed: {}",
            err.message()
        ))),
    }
}

pub(super) fn normalize_file_uri(uri: &str) -> Result<PathBuf, Error> {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return Err(Error::invalid_arg("file uri is empty".to_string()));
    }
    let path = if let Some(rest) = trimmed.strip_prefix("file://") {
        if let Some(local) = rest.strip_prefix('/') {
            percent_decode(local)
        } else if rest.is_empty() {
            return Err(Error::invalid_arg(format!("file uri has no path: {uri}")));
        } else {
            // file://server/share -> \\server\share UNC path.
            format!("\\\\{}", percent_decode(rest))
        }
    } else {
        trimmed.to_string()
    };
    Ok(PathBuf::from(path.replace('/', "\\")))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
