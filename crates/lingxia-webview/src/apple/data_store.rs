//! Global WebKit website-data operations on the shared default data store.
//!
//! Browser tabs (BrowserRelaxed policy) share `WKWebsiteDataStore.default`,
//! so privacy actions ("clear cache", "clear cookies & site data") operate on
//! the store directly — no live webview needed. All WK calls are dispatched
//! to the main thread and complete through a oneshot, mirroring the per-view
//! patterns in `webview.rs`.

use crate::data_store::SiteDataUsage;
use crate::{ClearSiteDataOptions, ClearSiteDataResult, WebViewError};
use block2::StackBlock;
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSDate, NSHTTPCookie, NSSet, NSString};
use objc2_web_kit::{
    WKWebsiteDataRecord, WKWebsiteDataStore, WKWebsiteDataTypeDiskCache,
    WKWebsiteDataTypeMemoryCache, WKWebsiteDataTypeOfflineWebApplicationCache,
};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time::timeout;

const DATA_STORE_TIMEOUT: Duration = Duration::from_secs(10);
/// Destructive clears can churn through multi-GB caches; give them far longer
/// than usage queries so a slow-but-succeeding clear isn't reported as failed.
const DATA_STORE_CLEAR_TIMEOUT: Duration = Duration::from_secs(60);

/// Regenerable caches — clearing never logs anyone out.
fn cache_types(_: MainThreadMarker) -> Retained<NSSet<NSString>> {
    // SAFETY: WebKit's data-type constants are immutable NSString statics.
    unsafe {
        NSSet::from_slice(&[
            WKWebsiteDataTypeDiskCache,
            WKWebsiteDataTypeMemoryCache,
            WKWebsiteDataTypeOfflineWebApplicationCache,
        ])
    }
}

/// The system's own record of use, which parents rely on: no site stored it. By name, because the
/// oldest system we run on has no constant for it.
const SCREEN_TIME: &str = "WKWebsiteDataTypeScreenTime";

/// All a site stores itself, Cache Storage too, as on Windows. Named by what it is not, because
/// the system adds types that have no constant in the oldest one we run on.
fn site_data_types(mtm: MainThreadMarker) -> Retained<NSSet<NSString>> {
    let caches = cache_types(mtm);
    // SAFETY: the set and its strings are immutable.
    let all = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) };
    let own: Vec<_> = all
        .iter()
        .filter(|kind| !caches.containsObject(kind) && kind.to_string() != SCREEN_TIME)
        .collect();
    NSSet::from_retained_slice(&own)
}

fn selected_types(
    options: ClearSiteDataOptions,
    mtm: MainThreadMarker,
) -> Retained<NSSet<NSString>> {
    match (options.cache, options.site_data) {
        (true, true) => {
            let both: Vec<_> = cache_types(mtm)
                .iter()
                .chain(site_data_types(mtm).iter())
                .collect();
            NSSet::from_retained_slice(&both)
        }
        (true, false) => cache_types(mtm),
        (false, _) => site_data_types(mtm),
    }
}

fn record_matches_host(record_name: &str, host: &str) -> bool {
    let record_name = record_name.trim_start_matches('.').to_ascii_lowercase();
    let host = host.trim_start_matches('.').to_ascii_lowercase();
    !record_name.is_empty()
        && (host == record_name
            || host
                .strip_suffix(&record_name)
                .is_some_and(|prefix| prefix.ends_with('.')))
}

fn send_once<T>(state: &Arc<Mutex<Option<oneshot::Sender<T>>>>, value: T) {
    if let Some(sender) = state.lock().ok().and_then(|mut guard| guard.take()) {
        let _ = sender.send(value);
    }
}

async fn await_store_op<T: Send + 'static>(
    rx: oneshot::Receiver<Result<T, WebViewError>>,
    what: &str,
    deadline: Duration,
) -> Result<T, WebViewError> {
    match timeout(deadline, rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err(WebViewError::WebView(format!("{what} was canceled"))),
        Err(_) => Err(WebViewError::WebView(format!("{what} timed out"))),
    }
}

fn count_records(
    types: fn(MainThreadMarker) -> Retained<NSSet<NSString>>,
    tx: oneshot::Sender<Result<usize, WebViewError>>,
) {
    DispatchQueue::main().exec_async(move || unsafe {
        let Some(mtm) = MainThreadMarker::new() else {
            let _ = tx.send(Err(WebViewError::WebView("Not on main thread".to_string())));
            return;
        };
        let store = WKWebsiteDataStore::defaultDataStore(mtm);
        let tx_state = Arc::new(Mutex::new(Some(tx)));
        let tx_for_block = Arc::clone(&tx_state);
        let completion = StackBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
            send_once(&tx_for_block, Ok(records.as_ref().count()));
        })
        .copy();
        store.fetchDataRecordsOfTypes_completionHandler(&types(mtm), &completion);
    });
}

/// Count of sites with cached data in the default store.
pub async fn cache_site_count() -> Result<Option<usize>, WebViewError> {
    let (tx, rx) = oneshot::channel();
    count_records(cache_types, tx);
    await_store_op(rx, "cache usage query", DATA_STORE_TIMEOUT)
        .await
        .map(Some)
}

/// Count of sites with cookies/site data, plus the total cookie count.
pub async fn site_data_usage() -> Result<Option<SiteDataUsage>, WebViewError> {
    let (tx, rx) = oneshot::channel();
    count_records(site_data_types, tx);
    let sites = await_store_op(rx, "site data usage query", DATA_STORE_TIMEOUT).await?;

    let (tx, rx) = oneshot::channel::<Result<usize, WebViewError>>();
    DispatchQueue::main().exec_async(move || unsafe {
        let Some(mtm) = MainThreadMarker::new() else {
            let _ = tx.send(Err(WebViewError::WebView("Not on main thread".to_string())));
            return;
        };
        let cookie_store = WKWebsiteDataStore::defaultDataStore(mtm).httpCookieStore();
        let tx_state = Arc::new(Mutex::new(Some(tx)));
        let tx_for_block = Arc::clone(&tx_state);
        let completion = StackBlock::new(move |cookies: NonNull<NSArray<NSHTTPCookie>>| {
            send_once(&tx_for_block, Ok(cookies.as_ref().count()));
        })
        .copy();
        cookie_store.getAllCookies(&completion);
    });
    let cookies = await_store_op(rx, "cookie count query", DATA_STORE_TIMEOUT).await?;
    Ok(Some(SiteDataUsage { sites, cookies }))
}

fn clear_types(
    types: fn(MainThreadMarker) -> Retained<NSSet<NSString>>,
    since_unix_ms: Option<u64>,
) -> oneshot::Receiver<Result<(), WebViewError>> {
    let (tx, rx) = oneshot::channel();
    DispatchQueue::main().exec_async(move || unsafe {
        let Some(mtm) = MainThreadMarker::new() else {
            let _ = tx.send(Err(WebViewError::WebView("Not on main thread".to_string())));
            return;
        };
        let store = WKWebsiteDataStore::defaultDataStore(mtm);
        let tx_state = Arc::new(Mutex::new(Some(tx)));
        let tx_for_block = Arc::clone(&tx_state);
        let completion = StackBlock::new(move || {
            send_once(&tx_for_block, Ok(()));
        })
        .copy();
        let since = since_unix_ms
            .map(|milliseconds| NSDate::dateWithTimeIntervalSince1970(milliseconds as f64 / 1000.0))
            .unwrap_or_else(NSDate::distantPast);
        store.removeDataOfTypes_modifiedSince_completionHandler(&types(mtm), &since, &completion);
    });
    rx
}

/// Clear regenerable caches in the default store (`None` = everything).
pub async fn clear_cache(since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
    let rx = clear_types(cache_types, since_unix_ms);
    await_store_op(rx, "clear cache", DATA_STORE_CLEAR_TIMEOUT).await
}

/// Clear cookies and site data for every site — logs sites out (`None` = everything).
pub async fn clear_all_site_data(since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
    let rx = clear_types(site_data_types, since_unix_ms);
    await_store_op(rx, "clear cookies & site data", DATA_STORE_CLEAR_TIMEOUT).await
}

pub(crate) async fn clear_site_data_for_url(
    url: &str,
    options: ClearSiteDataOptions,
) -> Result<ClearSiteDataResult, WebViewError> {
    let uri = url
        .parse::<http::Uri>()
        .map_err(|_| WebViewError::WebView("site data URL is invalid".to_string()))?;
    let host = uri
        .host()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| WebViewError::WebView("site data URL has no host".to_string()))?
        .to_ascii_lowercase();
    if !matches!(uri.scheme_str(), Some("http" | "https")) {
        return Err(WebViewError::WebView(
            "site data URL must use HTTP or HTTPS".to_string(),
        ));
    }
    if !options.cache && !options.site_data {
        return Err(WebViewError::WebView(
            "select site data or cache to clear".to_string(),
        ));
    }

    let (tx, rx) = oneshot::channel();
    DispatchQueue::main().exec_async(move || unsafe {
        let Some(mtm) = MainThreadMarker::new() else {
            let _ = tx.send(Err(WebViewError::WebView("Not on main thread".to_string())));
            return;
        };
        let store = WKWebsiteDataStore::defaultDataStore(mtm);
        let types = selected_types(options, mtm);
        let store_for_records = store.clone();
        let types_for_records = types.clone();
        let tx_state = Arc::new(Mutex::new(Some(tx)));
        let tx_for_records = Arc::clone(&tx_state);
        let completion = StackBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
            let selected = records
                .as_ref()
                .iter()
                .filter(|record| record_matches_host(&record.displayName().to_string(), &host))
                .collect::<Vec<_>>();
            if selected.is_empty() {
                send_once(
                    &tx_for_records,
                    Ok(ClearSiteDataResult {
                        cache_cleared: options.cache,
                        site_data_cleared: options.site_data,
                    }),
                );
                return;
            }
            let selected = NSArray::from_retained_slice(&selected);
            let tx_for_remove = Arc::clone(&tx_for_records);
            let remove_completion = StackBlock::new(move || {
                send_once(
                    &tx_for_remove,
                    Ok(ClearSiteDataResult {
                        cache_cleared: options.cache,
                        site_data_cleared: options.site_data,
                    }),
                );
            })
            .copy();
            store_for_records.removeDataOfTypes_forDataRecords_completionHandler(
                &types_for_records,
                &selected,
                &remove_completion,
            );
        })
        .copy();
        store.fetchDataRecordsOfTypes_completionHandler(&types, &completion);
    });
    await_store_op(rx, "clear site data", DATA_STORE_CLEAR_TIMEOUT).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn website_data_record_matches_current_site() {
        assert!(record_matches_host("example.com", "example.com"));
        assert!(record_matches_host("example.com", "account.example.com"));
        assert!(!record_matches_host("notexample.com", "example.com"));
        assert!(!record_matches_host("example.com", "notexample.com"));
    }

    #[test]
    fn site_data_is_all_but_the_caches_and_the_record_of_screen_time() {
        // SAFETY: the sets are immutable, and nothing here touches a store.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let names = |types: Retained<NSSet<NSString>>| {
            let mut names: Vec<_> = types.iter().map(|kind| kind.to_string()).collect();
            names.sort();
            names
        };
        let site_data = names(site_data_types(mtm));
        for kind in [
            "Cookies",
            "LocalStorage",
            "IndexedDBDatabases",
            "ServiceWorkerRegistrations",
            "FetchCache",
            "FileSystem",
        ] {
            let kind = format!("WKWebsiteDataType{kind}");
            assert!(site_data.contains(&kind), "{kind} of {site_data:?}");
        }
        let caches = names(cache_types(mtm));
        assert!(caches.iter().all(|kind| !site_data.contains(kind)));
        let options = |cache, site_data| ClearSiteDataOptions { cache, site_data };
        assert_eq!(names(selected_types(options(true, false), mtm)), caches);
        assert_eq!(names(selected_types(options(false, true), mtm)), site_data);
        let mut both = [caches, site_data].concat();
        both.sort();
        assert_eq!(names(selected_types(options(true, true), mtm)), both);
        // SAFETY: as above.
        let all = names(unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) });
        assert!(!both.iter().any(|kind| kind == SCREEN_TIME));
        // An older system does not list it.
        let forgotten = |kind: &&String| !both.contains(kind) && *kind != SCREEN_TIME;
        assert_eq!(all.iter().find(forgotten), None, "nothing else stays");
    }
}
