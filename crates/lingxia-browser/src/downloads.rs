//! Browser-owned downloads: starting tab downloads, retrying persisted
//! downloads, and mapping runtime errors into the downloads error model.

use crate::BUILTIN_BROWSER_APPID;
use crate::automation::browser_cookie_header;
use crate::policy::extract_url_scheme;
use crate::tabs::{
    browser_tab_exists, browser_tab_info, browser_tab_is_ephemeral, ensure_browser_lxapp,
    normalize_optional_string, normalize_runtime_tab_id, tab_waits_for_callback,
};
use lingxia_platform::traits::prelude::*;
use lingxia_transfer as transfer;
use lingxia_transfer::network::BrowserNetwork;
use lingxia_transfer::runtime::{
    BROWSER_DOWNLOAD_EVENT_COMPLETED, BROWSER_DOWNLOAD_EVENT_FAILED,
    BROWSER_DOWNLOAD_EVENT_STARTED, DOWNLOAD_CANCELED_ERROR,
};
use lingxia_webview::DownloadRequest;
use lxapp::feedback::{FeedbackPosition, FeedbackToast, FeedbackTone};
use lxapp::{LxApp, publish_app_event};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

fn download_network() -> &'static std::sync::Mutex<BrowserNetwork> {
    static NETWORK: std::sync::OnceLock<std::sync::Mutex<BrowserNetwork>> =
        std::sync::OnceLock::new();
    NETWORK.get_or_init(|| std::sync::Mutex::new(BrowserNetwork::Runtime))
}

/// The browser's current network decision, for anything else it fetches for its pages.
pub(crate) fn network() -> BrowserNetwork {
    download_network()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}
fn active_browser_downloads() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static ACTIVE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    ACTIVE.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}
fn unregister_browser_download(id: &str) {
    active_browser_downloads()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(id);
    transfer::runtime::unregister_active_download(id);
}
fn set_download_network(next: BrowserNetwork) {
    let mut current = download_network().lock().unwrap_or_else(|e| e.into_inner());
    if *current == next {
        return;
    }
    // Include jobs that have registered but have not emitted their first
    // persisted record yet. Policy capture and registration share this lock.
    if let Ok(owner) = ensure_browser_lxapp() {
        for id in active_browser_downloads()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            let _ = transfer::pause(&owner.platform.app_data_dir(), id);
        }
    }
    *current = next;
}
pub(crate) fn require_proxy() {
    set_download_network(BrowserNetwork::Blocked);
}
pub(crate) fn configure_proxy(proxy: Option<String>) {
    set_download_network(BrowserNetwork::Explicit(proxy));
}
fn task_network(
    task: transfer::runtime::DownloadTask,
    id: &str,
) -> transfer::Result<transfer::runtime::DownloadTask> {
    let network = download_network().lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(*network, BrowserNetwork::Blocked) {
        active_browser_downloads()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.into());
    }
    match network.clone() {
        BrowserNetwork::Runtime => Ok(task),
        BrowserNetwork::Explicit(proxy) => Ok(task.with_http_proxy(proxy)),
        BrowserNetwork::Blocked => Err(transfer::DownloadsError::UnsupportedOperation(
            "browser proxy is disconnected; reconnect before downloading".into(),
        )),
    }
}

/// The toast for an event of a download. `file_name` holds the name from the start, since a
/// failure does not carry it.
fn notice(
    file_name: &mut Option<String>,
    event_name: &str,
    payload: &serde_json::Value,
) -> Option<FeedbackToast> {
    if let Some(name) = payload["fileName"].as_str() {
        *file_name = Some(name.to_string());
    }
    let (key, word, tone) = match event_name {
        BROWSER_DOWNLOAD_EVENT_STARTED => {
            ("browser.downloading", "Downloading", FeedbackTone::Neutral)
        }
        BROWSER_DOWNLOAD_EVENT_COMPLETED => {
            ("browser.downloaded", "Downloaded", FeedbackTone::Success)
        }
        // Who stopped it knows.
        BROWSER_DOWNLOAD_EVENT_FAILED if payload["error"] != DOWNLOAD_CANCELED_ERROR => (
            "browser.download_failed",
            "Download failed",
            FeedbackTone::Danger,
        ),
        _ => return None,
    };
    let word = lingxia_platform::i18n::text(key, word);
    Some(FeedbackToast {
        title: match file_name {
            Some(name) => format!("{word} · {name}"),
            None => word,
        },
        tone,
        loading: event_name == BROWSER_DOWNLOAD_EVENT_STARTED,
        modal: false,
        position: FeedbackPosition::Bottom,
        duration: Some(Duration::from_secs(2)),
    })
}

fn publish_browser_download_event(
    file_name: &mut Option<String>,
    event_name: &str,
    mut payload: serde_json::Value,
) {
    drop_cookie(&mut payload);
    // The desktops show downloads in the bar of the window.
    if cfg!(any(
        target_os = "android",
        target_os = "ios",
        target_env = "ohos"
    )) && let Some(toast) = notice(file_name, event_name, &payload)
        && let Some(layer) = lxapp::feedback::feedback_layer()
        && let Err(error) = layer.toast(BUILTIN_BROWSER_APPID, toast)
    {
        lxapp::warn!("[InternalBrowser] no notice of a download: {}", error);
    }
    let payload_str = Some(payload.to_string());
    let _ = publish_app_event(BUILTIN_BROWSER_APPID, event_name, payload_str);
}

fn drop_cookie(payload: &mut serde_json::Value) {
    if let Some(fields) = payload.as_object_mut() {
        fields.remove("cookie");
    }
}

/// The platform's report of a download, as transfer takes it.
fn source(request: DownloadRequest) -> transfer::runtime::DownloadSource {
    transfer::runtime::DownloadSource {
        url: request.url,
        user_agent: request.user_agent,
        content_disposition: request.content_disposition,
        mime_type: request.mime_type,
        content_length: request.content_length,
        suggested_filename: request.suggested_filename,
        source_page_url: request.source_page_url,
        cookie: request.cookie,
    }
}

fn download_failure_log(err: &transfer::user_cache::DownloadFailure) -> String {
    let url = lingxia_webview::url_without_address(&err.url);
    match err.http_status() {
        Some(status) => format!("url={url} reason={:?} status={status}", err.kind),
        None => format!("url={url} reason={:?}", err.kind),
    }
}

pub(crate) async fn browser_download_resource(
    owner: Arc<LxApp>,
    tab_id: String,
    mut request: DownloadRequest,
) {
    let keeps_cookie = !browser_tab_is_ephemeral(&tab_id);
    // WebKit and WebView2 name the file without what they would ask for it with.
    if request.cookie.is_none() {
        let shown = || browser_tab_info(&tab_id).and_then(|tab| tab.current_url);
        let from = request.source_page_url.clone().or_else(shown);
        request.cookie = browser_cookie_header(&tab_id, &request.url, from.as_deref()).await;
    }
    let task_id = Uuid::new_v4().to_string();
    let url = request.url.clone();
    let cancel_rx = transfer::runtime::register_active_download(&task_id);
    let task = transfer::runtime::DownloadTask::for_browser(
        source(request),
        lingxia_service::downloads::dir(&owner.platform.app_data_dir()),
        Some(rong::get_user_agent()),
    )
    .with_browser_persistence(owner.platform.app_data_dir(), task_id.clone());
    let task = match task_network(task, &task_id) {
        Ok(task) => task,
        Err(error) => {
            unregister_browser_download(&task_id);
            // Report it as any other failed download so the UI surfaces it.
            let (event_name, payload) = transfer::runtime::browser_download_failed_event(
                &task_id,
                &tab_id,
                &url,
                &error.to_string(),
            );
            publish_browser_download_event(&mut None, event_name, payload);
            return;
        }
    };
    let tab_id_for_event = tab_id.clone();
    let mut file_name = None;

    let result = transfer::runtime::run_browser_download_task(
        task,
        &task_id,
        &tab_id_for_event,
        cancel_rx,
        |event_name, mut payload| {
            // Such a tab leaves nothing behind; its download is not retried with the sign-in.
            if !keeps_cookie {
                drop_cookie(&mut payload);
            }
            if let Err(err) = transfer::runtime::record_bridge_event(
                &owner.platform.app_data_dir(),
                event_name,
                &payload,
            ) {
                lxapp::warn!(
                    "[InternalBrowser] failed to record download event task_id={} event={} error={}",
                    task_id,
                    event_name,
                    err
                );
            }
            publish_browser_download_event(&mut file_name, event_name, payload);
        },
    )
    .await;
    unregister_browser_download(&task_id);
    if let Err(err) = result {
        if err.error == "Download paused" {
            return;
        }
        lxapp::warn!(
            "[InternalBrowser] download task failed tab_id={} {}",
            tab_id,
            download_failure_log(&err)
        );
    }
}

/// Fetches `source` into `file` over the network downloads take, and records nothing of it.
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(crate) async fn fetch(
    source: transfer::runtime::DownloadSource,
    file: &std::path::Path,
    max_bytes: u64,
) -> Result<(), String> {
    let id = Uuid::new_v4().to_string();
    let cancel_rx = transfer::runtime::register_active_download(&id);
    let root = file.parent().unwrap_or(file).to_path_buf();
    let task =
        transfer::runtime::DownloadTask::for_browser(source, root, Some(rong::get_user_agent()))
            .with_target_path(file.to_path_buf())
            .with_behavior(transfer::runtime::DownloadBehavior {
                max_bytes: Some(max_bytes),
                ..Default::default()
            });
    let result = match task_network(task, &id) {
        Ok(task) => {
            transfer::runtime::run_browser_download_task(task, &id, "", cancel_rx, |_, _| {})
                .await
                .map_err(|failure| failure.error)
        }
        Err(error) => Err(error.to_string()),
    };
    unregister_browser_download(&id);
    result
}

fn map_lxapp_error_to_downloads(err: impl Into<lingxia_error::Error>) -> transfer::DownloadsError {
    use lingxia_error::code;
    let err = err.into();
    let message = err.message().to_string();
    match (err.code(), err.reason()) {
        (code::INVALID_ARG, _) | (code::INVALID_STATE, Some("appOpenInOtherRole")) => {
            transfer::DownloadsError::InvalidParameter(message)
        }
        (code::NOT_FOUND, _) => transfer::DownloadsError::ResourceNotFound(message),
        (code::NOT_SUPPORTED, _) | (code::INVALID_STATE, Some("rootSurfaceLocked")) => {
            transfer::DownloadsError::UnsupportedOperation(message)
        }
        _ => transfer::DownloadsError::Runtime(message),
    }
}

pub(crate) fn retry_browser_owned_download(task_id: &str) -> transfer::Result<()> {
    let owner = ensure_browser_lxapp().map_err(map_lxapp_error_to_downloads)?;
    let app_data_dir = owner.platform.app_data_dir();
    let record = transfer::runtime::get_record(&app_data_dir, task_id)?.ok_or_else(|| {
        transfer::DownloadsError::ResourceNotFound(format!("download not found: {task_id}"))
    })?;
    if !matches!(
        record.status,
        transfer::DownloadStatus::Failed | transfer::DownloadStatus::Paused
    ) {
        return Err(transfer::DownloadsError::UnsupportedOperation(
            "download is not retryable".to_string(),
        ));
    }
    if !record.retry {
        return Err(transfer::DownloadsError::UnsupportedOperation(
            "download cannot be retried".to_string(),
        ));
    }
    if transfer::runtime::has_active_download(task_id) {
        return Err(transfer::DownloadsError::UnsupportedOperation(
            "download is already active".to_string(),
        ));
    }

    let request_context = transfer::runtime::get_request_context(&app_data_dir, task_id)?
        .ok_or_else(|| {
            transfer::DownloadsError::UnsupportedOperation(
                "download retry context is unavailable".to_string(),
            )
        })?;

    let request = transfer::runtime::DownloadSource {
        url: record.url.clone(),
        user_agent: request_context.user_agent.clone(),
        content_disposition: None,
        mime_type: record.mime_type.clone(),
        content_length: record.total_bytes,
        suggested_filename: request_context
            .suggested_filename
            .clone()
            .or_else(|| Some(record.file_name.clone())),
        source_page_url: request_context.source_page_url.clone(),
        cookie: request_context.cookie.clone(),
    };
    let cancel_rx = transfer::runtime::register_active_download(task_id);
    let task = transfer::runtime::DownloadTask::for_browser(
        request,
        lingxia_service::downloads::dir(&app_data_dir),
        Some(rong::get_user_agent()),
    )
    .with_target_path(PathBuf::from(&record.target_path))
    .with_browser_persistence(app_data_dir.clone(), task_id.to_string())
    .with_behavior(request_context.behavior);
    let task = match task_network(task, task_id) {
        Ok(task) => task,
        Err(error) => {
            unregister_browser_download(task_id);
            return Err(error);
        }
    };
    let owner_clone = owner.clone();
    let task_id_owned = task_id.to_string();
    let tab_id = record.tab_id.clone();
    let mut file_name = Some(record.file_name.clone());

    rong::RongExecutor::global().spawn(async move {
        let result = transfer::runtime::run_browser_download_task(
            task,
            &task_id_owned,
            &tab_id,
            cancel_rx,
            |event_name, payload| {
                if let Err(err) = transfer::runtime::record_bridge_event(
                    &owner_clone.platform.app_data_dir(),
                    event_name,
                    &payload,
                ) {
                    lxapp::warn!(
                        "[InternalBrowser] failed to record retry download event task_id={} event={} error={}",
                        task_id_owned,
                        event_name,
                        err
                    );
                }
                publish_browser_download_event(&mut file_name, event_name, payload);
            },
        )
        .await;
        unregister_browser_download(&task_id_owned);
        if let Err(err) = result {
            if err.error == "Download paused" {
                return;
            }
            lxapp::warn!(
                "[InternalBrowser] retry download task failed task_id={} {}",
                task_id_owned,
                download_failure_log(&err)
            );
        }
    });

    Ok(())
}

pub(crate) fn start_native_browser_download(
    tab_id: &str,
    url: &str,
    user_agent: Option<&str>,
    suggested_filename: Option<&str>,
    source_page_url: Option<&str>,
    cookie: Option<&str>,
) -> Result<(), lingxia_error::Error> {
    let normalized_tab_id = normalize_runtime_tab_id(tab_id).ok_or_else(|| {
        lingxia_error::Error::invalid_arg(
            "tab_id must be a valid runtime browser tab id".to_string(),
        )
    })?;

    let normalized_url = url.trim();
    if normalized_url.is_empty() {
        return Err(lingxia_error::Error::invalid_arg(
            "url is required".to_string(),
        ));
    }
    if !matches!(
        extract_url_scheme(normalized_url).as_deref(),
        Some("http" | "https")
    ) {
        return Err(lingxia_error::Error::invalid_arg(
            "browser download url must be http(s)".to_string(),
        ));
    }

    let source_page_url = normalize_optional_string(source_page_url)
        .or_else(|| browser_tab_info(&normalized_tab_id).and_then(|info| info.current_url));
    if !browser_tab_exists(&normalized_tab_id) {
        return Err(lingxia_error::Error::not_found(format!(
            "browser tab not found: {}",
            normalized_tab_id
        )));
    }
    if tab_waits_for_callback(&normalized_tab_id) {
        return Err(lingxia_error::Error::not_supported(
            "a sign-in downloads nothing".to_string(),
        ));
    }

    let owner = ensure_browser_lxapp()?;
    let request = DownloadRequest {
        url: normalized_url.to_string(),
        user_agent: normalize_optional_string(user_agent),
        content_disposition: None,
        mime_type: None,
        content_length: None,
        suggested_filename: normalize_optional_string(suggested_filename),
        source_page_url,
        cookie: normalize_optional_string(cookie),
    };

    rong::RongExecutor::global().spawn({
        let owner = owner.clone();
        let tab_id = normalized_tab_id.clone();
        async move {
            browser_download_resource(owner, tab_id, request).await;
        }
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabs;
    use serde_json::json;

    #[test]
    fn a_menu_of_the_shell_downloads_nothing_from_a_sign_in() {
        let _active = tabs::active_tab_test_lock_for_webview();
        let start = |tab_id: &str| {
            let url = "https://id.example/logo.png";
            start_native_browser_download(tab_id, url, None, None, None, None)
        };
        let tab_id = "sign-in-with-a-menu".to_string();
        tabs::insert_blank_main_tab_for_test(&tab_id, 5);
        tabs::lock_state()
            .tabs
            .get_mut(&tab_id)
            .unwrap()
            .callback_surface = Some("sign-in".into());
        let refused = start(&tab_id).unwrap_err();
        assert_eq!(refused.code(), lingxia_error::code::NOT_SUPPORTED);
        tabs::lock_state().tabs.remove(&tab_id);
    }

    #[test]
    fn a_failure_logs_the_status_without_echoing_the_address() {
        use transfer::user_cache::{DownloadFailure, DownloadFailureKind};

        let mut err = DownloadFailure {
            kind: DownloadFailureKind::Server,
            url: "https://example.com/private".into(),
            error: "http status 403 for https://example.com/private".into(),
            downloaded_bytes: 0,
            total_bytes: None,
        };
        let line = download_failure_log(&err);
        assert!(line.contains("status=403"));
        assert!(!line.contains("private"));
        err.kind = DownloadFailureKind::Timeout;
        assert!(!download_failure_log(&err).contains("status="));
    }

    #[test]
    fn a_download_is_told_at_its_start_and_end_but_not_when_the_person_stopped_it() {
        let mut file = None;
        let mut told = |event: &str, payload| {
            notice(&mut file, event, &payload).map(|toast| (toast.title, toast.tone, toast.loading))
        };
        let titled = |title: &str, tone, loading| Some((title.to_string(), tone, loading));
        assert_eq!(
            told(
                BROWSER_DOWNLOAD_EVENT_FAILED,
                json!({ "error": "no route" })
            ),
            titled("Download failed", FeedbackTone::Danger, false),
            "failed before it had a name"
        );
        assert_eq!(
            told(
                BROWSER_DOWNLOAD_EVENT_STARTED,
                json!({ "fileName": "a.pdf" })
            ),
            titled("Downloading · a.pdf", FeedbackTone::Neutral, true)
        );
        assert_eq!(
            told("BrowserDownloadProgress", json!({ "downloadedBytes": 1 })),
            None
        );
        assert_eq!(
            told(
                BROWSER_DOWNLOAD_EVENT_FAILED,
                json!({ "error": DOWNLOAD_CANCELED_ERROR })
            ),
            None
        );
        assert_eq!(
            told(
                BROWSER_DOWNLOAD_EVENT_FAILED,
                json!({ "error": "no route" })
            ),
            titled("Download failed · a.pdf", FeedbackTone::Danger, false)
        );
        assert_eq!(
            told(
                BROWSER_DOWNLOAD_EVENT_COMPLETED,
                json!({ "fileName": "a.pdf" })
            ),
            titled("Downloaded · a.pdf", FeedbackTone::Success, false)
        );
    }
}
