// Download/upload persistence runs as detached background tasks spawned on the
// executor; the join handle is intentionally dropped (fire-and-forget).
#![allow(clippy::let_underscore_future)]

mod download;
pub mod fs;
pub mod network;
mod redirect;
pub mod store;
mod upload;

pub use download::manager::is_storage_full;
pub use download::{
    DownloadEvent, DownloadEventKind, DownloadRecord, DownloadStatus, DownloadsSnapshot,
};
pub use upload::{
    UploadBehavior, UploadBodyMode, UploadEvent, UploadFailure, UploadFailureKind, UploadMethod,
    UploadRequest, UploadResult, resolve_upload_file_name, upload_file_with_behavior,
};

use std::path::{Path, PathBuf};
use thiserror::Error;

/// The status of a server failure, which both transfers word as `http status <code>…`.
fn http_status_in(error: &str) -> Option<u16> {
    let rest = error.strip_prefix("http status ")?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}
use tokio::sync::broadcast;

pub type Result<T> = std::result::Result<T, DownloadsError>;

/// Integration hooks used by other LingXia runtime crates such as browser.
pub mod runtime {
    pub use crate::download::manager::{
        DownloadBehavior, DownloadSource, DownloadTask, browser_download_failed_event,
        run_browser_download_task,
    };
    pub use crate::download::{
        get_record, get_request_context, has_active_download, record_bridge_event,
        register_active_download, register_browser_retry_handler,
        register_browser_tab_path_resolver, unregister_active_download,
    };
}

/// Resumable user-cache download primitives used by lxapp logic/runtime.
pub mod user_cache {
    pub use crate::download::manager::{
        DownloadBehavior, DownloadEvent, DownloadFailure, DownloadFailureKind, DownloadOwner,
        DownloadOwnerKind, DownloadPersistence, UserCacheDownloadRequest, UserCacheDownloadResult,
        download_request_task_id, download_to_path_with_behavior, download_to_user_cache,
        download_to_user_cache_with_behavior, part_path_for,
    };
}

/// Prefix of a host subsystem's network owner, so it never collides with an appid.
pub const HOST_NETWORK_OWNER_PREFIX: &str = "host:";

/// Attribute the requests `future` sends to `owner` (an appid, or
/// `host:<subsystem>`) in a development host's network observer.
pub async fn scope_network_owner<F: std::future::Future>(owner: &str, future: F) -> F::Output {
    #[cfg(feature = "network-observer")]
    {
        rong_rt::http::scope_network_owner(rong_rt::http::NetworkOwner::new(owner), future).await
    }
    #[cfg(not(feature = "network-observer"))]
    {
        let _ = owner;
        future.await
    }
}

/// Which transfer a request is, for the network observer; without one it
/// reports as `other`.
#[derive(Clone, Copy)]
pub(crate) enum TransferKind {
    Download,
    Upload,
}

pub(crate) fn tag_network_kind<B>(request: &mut http::Request<B>, kind: TransferKind) {
    #[cfg(feature = "network-observer")]
    if rong_rt::http::network_observer_installed() {
        use rong_rt::http::{NetworkRequestKind, NetworkRequestTag};
        let kind = match kind {
            TransferKind::Download => NetworkRequestKind::Download,
            TransferKind::Upload => NetworkRequestKind::Upload,
        };
        NetworkRequestTag::new(kind).insert_into(request);
    }
    #[cfg(not(feature = "network-observer"))]
    let _ = (request, kind);
}

/// [`scope_network_owner`] for host subsystem `subsystem`.
pub async fn scope_host_network_owner<F: std::future::Future>(
    subsystem: &str,
    future: F,
) -> F::Output {
    scope_network_owner(&format!("{HOST_NETWORK_OWNER_PREFIX}{subsystem}"), future).await
}

#[derive(Debug, Error)]
pub enum DownloadsError {
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),
    #[error("resource not found: {0}")]
    ResourceNotFound(String),
    #[error("unsupported operation: {0}")]
    UnsupportedOperation(String),
    #[error("runtime error: {0}")]
    Runtime(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub fn snapshot(app_data_dir: &Path) -> Result<DownloadsSnapshot> {
    download::snapshot(app_data_dir)
}

pub fn subscribe(app_data_dir: &Path) -> Result<broadcast::Receiver<DownloadEvent>> {
    download::subscribe(app_data_dir)
}

pub fn record(app_data_dir: &Path, task_id: &str) -> Result<Option<DownloadRecord>> {
    download::get_record(app_data_dir, task_id)
}

pub fn clear_completed(app_data_dir: &Path) -> Result<u64> {
    download::clear_completed(app_data_dir)
}

pub fn remove(app_data_dir: &Path, task_id: &str) -> Result<()> {
    let removed = download::remove(app_data_dir, task_id)?;
    if removed.is_none() {
        return Err(DownloadsError::ResourceNotFound(format!(
            "download not found: {task_id}"
        )));
    }
    Ok(())
}

pub fn cancel(app_data_dir: &Path, task_id: &str) -> Result<()> {
    if download::cancel_active_download(task_id) {
        log::info!("[Downloads] cancel requested for task_id={task_id}");
        return Ok(());
    }

    let record = download::get_record(app_data_dir, task_id)?.ok_or_else(|| {
        DownloadsError::ResourceNotFound(format!("download not found: {task_id}"))
    })?;
    if record.status != DownloadStatus::Downloading {
        return Err(DownloadsError::UnsupportedOperation(
            "download is not active".to_string(),
        ));
    }
    Err(DownloadsError::UnsupportedOperation(
        "download can no longer be canceled".to_string(),
    ))
}

pub fn pause(app_data_dir: &Path, task_id: &str) -> Result<()> {
    if download::pause_active_download(task_id) {
        if let Some(record) = download::get_record(app_data_dir, task_id)? {
            download::record_managed_download_paused(
                app_data_dir,
                task_id,
                record.downloaded_bytes,
                record.total_bytes,
            )?;
        }
        log::info!("[Downloads] pause requested for task_id={task_id}");
        return Ok(());
    }

    let record = download::get_record(app_data_dir, task_id)?.ok_or_else(|| {
        DownloadsError::ResourceNotFound(format!("download not found: {task_id}"))
    })?;
    if record.status == DownloadStatus::Paused {
        return Ok(());
    }
    if record.status != DownloadStatus::Downloading {
        return Err(DownloadsError::UnsupportedOperation(
            "download is not active".to_string(),
        ));
    }
    Err(DownloadsError::UnsupportedOperation(
        "download can no longer be paused".to_string(),
    ))
}

pub fn retry(app_data_dir: &Path, task_id: &str) -> Result<()> {
    let record = download::get_record(app_data_dir, task_id)?.ok_or_else(|| {
        DownloadsError::ResourceNotFound(format!("download not found: {task_id}"))
    })?;
    if record.status != DownloadStatus::Failed {
        return Err(DownloadsError::UnsupportedOperation(
            "download is not retryable".to_string(),
        ));
    }
    if !record.retry {
        return Err(DownloadsError::UnsupportedOperation(
            "download cannot be retried".to_string(),
        ));
    }
    if download::has_active_download(task_id) {
        return Err(DownloadsError::UnsupportedOperation(
            "download is already active".to_string(),
        ));
    }

    let request_context =
        download::get_request_context(app_data_dir, task_id)?.ok_or_else(|| {
            DownloadsError::UnsupportedOperation(
                "download retry context is unavailable".to_string(),
            )
        })?;

    if matches!(record.owner.kind, user_cache::DownloadOwnerKind::LxApp) {
        let task_id_owned = task_id.to_string();
        let app_data_dir_clone = app_data_dir.to_path_buf();
        let owner_appid = record.owner.appid.clone();
        let url = record.url.clone();
        let headers = request_context.headers.clone();
        let user_agent = request_context.user_agent.clone();
        let target_path = PathBuf::from(&record.target_path);
        let behavior = request_context.behavior;

        let _ = rong::RongExecutor::global().spawn(async move {
            let persistence = user_cache::DownloadPersistence::new(
                app_data_dir_clone.clone(),
                task_id_owned.clone(),
                user_cache::DownloadOwner {
                    kind: user_cache::DownloadOwnerKind::LxApp,
                    appid: owner_appid.clone(),
                    page_path: None,
                    tab_id: None,
                },
                true,
            );
            let result = scope_network_owner(
                &owner_appid,
                user_cache::download_to_path_with_behavior(
                    Some(persistence),
                    target_path,
                    user_cache::UserCacheDownloadRequest { url, headers },
                    user_agent,
                    behavior,
                    |_| {},
                ),
            )
            .await;
            if let Err(err) = result {
                log::warn!(
                    "[Downloads] retry download task failed task_id={} url={} reason={}",
                    task_id_owned,
                    err.url,
                    err.error
                );
            }
        });

        return Ok(());
    }

    download::retry_browser_owned_download(task_id)
}

pub fn resume(app_data_dir: &Path, task_id: &str) -> Result<()> {
    let record = download::get_record(app_data_dir, task_id)?.ok_or_else(|| {
        DownloadsError::ResourceNotFound(format!("download not found: {task_id}"))
    })?;
    if record.status != DownloadStatus::Paused {
        return Err(DownloadsError::UnsupportedOperation(
            "download is not paused".to_string(),
        ));
    }
    if download::has_active_download(task_id) {
        return Err(DownloadsError::UnsupportedOperation(
            "download is already active".to_string(),
        ));
    }

    let request_context =
        download::get_request_context(app_data_dir, task_id)?.ok_or_else(|| {
            DownloadsError::UnsupportedOperation(
                "download retry context is unavailable".to_string(),
            )
        })?;

    if matches!(record.owner.kind, user_cache::DownloadOwnerKind::LxApp) {
        let task_id_owned = task_id.to_string();
        let app_data_dir_clone = app_data_dir.to_path_buf();
        let owner_appid = record.owner.appid.clone();
        let url = record.url.clone();
        let headers = request_context.headers.clone();
        let user_agent = request_context.user_agent.clone();
        let target_path = PathBuf::from(&record.target_path);
        let behavior = request_context.behavior;

        let _ = rong::RongExecutor::global().spawn(async move {
            let persistence = user_cache::DownloadPersistence::new(
                app_data_dir_clone.clone(),
                task_id_owned.clone(),
                user_cache::DownloadOwner {
                    kind: user_cache::DownloadOwnerKind::LxApp,
                    appid: owner_appid.clone(),
                    page_path: None,
                    tab_id: None,
                },
                true,
            );
            let result = scope_network_owner(
                &owner_appid,
                user_cache::download_to_path_with_behavior(
                    Some(persistence),
                    target_path,
                    user_cache::UserCacheDownloadRequest { url, headers },
                    user_agent,
                    behavior,
                    |_| {},
                ),
            )
            .await;
            if let Err(err) = result
                && err.error != download::manager::DOWNLOAD_PAUSED_ERROR
            {
                log::warn!(
                    "[Downloads] resume download task failed task_id={} url={} reason={}",
                    task_id_owned,
                    err.url,
                    err.error
                );
            }
        });

        return Ok(());
    }

    download::retry_browser_owned_download(task_id)
}

impl From<DownloadsError> for lingxia_error::Error {
    fn from(error: DownloadsError) -> Self {
        use lingxia_error::Error;
        match error {
            DownloadsError::InvalidParameter(detail) => Error::invalid_arg(detail),
            DownloadsError::ResourceNotFound(detail) => Error::not_found(detail),
            DownloadsError::UnsupportedOperation(detail) => Error::not_supported(detail),
            DownloadsError::Runtime(detail) => Error::internal(detail),
            DownloadsError::Io(error) => error.into(),
            DownloadsError::Json(error) => error.into(),
        }
    }
}

#[cfg(test)]
mod http_status_tests {
    #[test]
    fn a_server_failure_gives_its_status_back() {
        assert_eq!(super::http_status_in("http status 404"), Some(404));
        assert_eq!(super::http_status_in("http status 503: busy"), Some(503));
        assert_eq!(super::http_status_in("connection reset"), None);
    }
}
