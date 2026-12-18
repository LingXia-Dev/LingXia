use std::future::Future;
use std::path::PathBuf;

use lingxia_error::Error;

use super::UserChoice;
use super::file::FileDialogFilter;

/// An absolute path (desktop, booked dev answers), `bookmark:<base64>` (iOS) or a URI (Android
/// `content://`, HarmonyOS `file://`). Opaque to the core and never exposed to an lxapp.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileHandleGrant(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedFileHandle {
    pub grant: FileHandleGrant,
    pub name: String,
    pub mime_type: Option<String>,
    /// Names the file where its grant changes from pick to pick (an iOS bookmark); `None` where
    /// the grant already does.
    pub identity: Option<String>,
}

/// A file's metadata snapshot. A stamp without `modified_ns` always carries `digest` (SHA-256 hex).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHandleStamp {
    pub name: String,
    pub size: u64,
    pub modified_ns: Option<i128>,
    pub file_id: Option<String>,
    pub digest: Option<String>,
    pub writable: bool,
    pub location: Option<String>,
    /// A re-minted grant for the same file (an iOS stale bookmark); the core stores it in place.
    pub refreshed_grant: Option<FileHandleGrant>,
}

/// Initial folder hint resolved by the core from a `ManagedPath` or a `FileHandle`'s grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogStartIn {
    Path(PathBuf),
    Grant(FileHandleGrant),
}

#[derive(Debug, Clone)]
pub struct OpenFileHandle {
    pub filters: Vec<FileDialogFilter>,
    pub start_in: Option<DialogStartIn>,
    /// Key of the window/surface owning the modal dialog (required on Windows for parent HWND).
    pub owner: Option<String>,
}

#[derive(Debug, Clone)]
pub enum SavePayload {
    Bytes(Vec<u8>),
    StreamFrom(PathBuf),
}

#[derive(Debug, Clone)]
pub struct SaveFileHandle {
    pub suggested_name: String,
    pub filters: Vec<FileDialogFilter>,
    pub start_in: Option<DialogStartIn>,
    pub payload: SavePayload,
    pub owner: Option<String>,
}

pub trait FileHandles: Send + Sync + 'static {
    fn open_file_handle(
        &self,
        req: OpenFileHandle,
    ) -> impl Future<Output = Result<UserChoice<OpenedFileHandle>, Error>> + Send;

    fn save_file_handle(
        &self,
        req: SaveFileHandle,
    ) -> impl Future<Output = Result<UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error>> + Send;

    fn stat_file_handle(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<FileHandleStamp, Error>> + Send;

    /// Single-pass read returning bytes and the stamp observed on the same open descriptor/stream.
    fn read_file_handle(
        &self,
        grant: &FileHandleGrant,
        max_bytes: u64,
    ) -> impl Future<Output = Result<(Vec<u8>, FileHandleStamp), Error>> + Send;

    fn replace_file_handle(
        &self,
        grant: &FileHandleGrant,
        data: Vec<u8>,
    ) -> impl Future<Output = Result<FileHandleStamp, Error>> + Send;

    /// Make `grant` usable now and after a restart (Android persistable URI permission, HarmonyOS
    /// persisted policy, activated); returns the grant to store. Idempotent. An error means the
    /// provider refuses persistence: the handle lasts this launch only.
    fn retain_file_handle(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<FileHandleGrant, Error>> + Send;

    /// Give back what `retain_file_handle` took.
    fn release_file_handle(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    /// Read-write grants this host holds across restarts, where the OS can list them (Android);
    /// empty elsewhere. The core releases the ones no stored handle names.
    fn retained_file_handles(
        &self,
    ) -> impl Future<Output = Result<Vec<FileHandleGrant>, Error>> + Send;

    /// Dev-only: delete the document `grant` names, through the app's own grant. A test's
    /// shown save is cleaned up this way; the handle is forgotten after.
    #[cfg(feature = "dev")]
    fn delete_file_handle_document(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = grant;
        async { Err(Error::not_supported("deleting a file handle's document")) }
    }
}

/// Dev-only: delete the file a path grant names. Windows deletes its documents itself.
#[cfg(all(feature = "dev", not(target_os = "windows")))]
pub(crate) async fn delete_path_document(grant: &FileHandleGrant) -> Result<(), Error> {
    let path = PathBuf::from(&grant.0);
    crate::rt::blocking(move || {
        std::fs::remove_file(&path)
            .map_err(|err| Error::io(format!("delete document failed: {err}")))
    })
    .await
}
