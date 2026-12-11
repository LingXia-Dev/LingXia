use lingxia_error::Error;
pub use lingxia_platform::traits::UserChoice;
pub use lingxia_platform::traits::file::{
    FileDialogFilter, Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath,
};
use std::path::Path;

pub type Result<T> = std::result::Result<T, Error>;

pub async fn preview_file(runtime: &(impl Files + ?Sized), request: OpenFile) -> Result<()> {
    runtime.preview_file(request).await
}

pub async fn open_in_other_app(runtime: &(impl Files + ?Sized), request: OpenFile) -> Result<()> {
    runtime.open_in_other_app(request).await
}

pub async fn reveal_in_file_manager(runtime: &(impl Files + ?Sized), path: &Path) -> Result<()> {
    runtime.reveal_in_file_manager(path).await
}

pub async fn pick_files(
    runtime: &(impl Files + ?Sized),
    request: PickFiles,
) -> Result<PickedFiles> {
    runtime.pick_files(request).await
}

pub async fn pick_directory(
    runtime: &(impl Files + ?Sized),
    request: PickDirectory,
) -> Result<UserChoice<PickedPath>> {
    runtime.pick_directory(request).await
}

pub async fn read_file_reference(
    runtime: &(impl Files + ?Sized),
    reference: &str,
    dest: &Path,
    max_bytes: Option<u64>,
) -> Result<u64> {
    runtime.read_file_reference(reference, dest, max_bytes).await
}
