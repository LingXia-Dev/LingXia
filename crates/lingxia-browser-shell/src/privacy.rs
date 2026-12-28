//! Privacy host routes: browsing-data usage and clearing.
//!
//! Backed by the engine's shared default data store (`lingxia_webview::data_store`)
//! — every browser tab writes there, so clearing covers the whole in-app
//! browser without needing a live tab. The pages offer what `privacy.getUsage`
//! reports in `clearingLimits`; Settings hides the Privacy section when it fails.

use lingxia_webview::WebViewError;
use lxapp::LxApp;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PrivacyUsage {
    /// Stored browser history entries.
    history_entries: u64,
    /// Sites with cached data; null where the engine cannot count them.
    cache_sites: Option<u64>,
    /// Sites storing cookies or other site data; null where the engine cannot count them.
    site_data_sites: Option<u64>,
    /// Total cookie count across all sites; null where the engine cannot count them.
    cookies: Option<u64>,
    /// What the engine cannot do when it clears.
    clearing_limits: ClearingLimits,
}

/// Where `privacy.clearBrowsingData` clears cache and site data less exactly than it is asked to.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClearingLimits {
    /// Whether cache and site data can only be cleared for all time, not for a time range.
    all_time_only: bool,
    /// Whether some sites' offline data may stay when site data is cleared.
    keeps_offline_data: bool,
    /// Whether what was entered in a server's sign-in dialog stays until the app ends.
    keeps_server_passwords: bool,
    /// An lxapp's own pages are cleared too. A web address an app opens is a browser page
    /// everywhere.
    includes_app_pages: bool,
}

impl ClearingLimits {
    fn of_engine() -> Self {
        let engine = lingxia_webview::data_store::clearing_limits();
        Self {
            all_time_only: engine.all_time_only,
            keeps_offline_data: engine.keeps_offline_data,
            keeps_server_passwords: engine.keeps_server_passwords,
            includes_app_pages: engine.includes_app_pages,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum TimeRange {
    LastHour,
    Last24Hours,
    Last7Days,
    Last4Weeks,
    AllTime,
}

impl TimeRange {
    fn since_ms(&self) -> Option<u64> {
        let duration_ms = match self {
            Self::LastHour => 60 * 60 * 1_000,
            Self::Last24Hours => 24 * 60 * 60 * 1_000,
            Self::Last7Days => 7 * 24 * 60 * 60 * 1_000,
            Self::Last4Weeks => 28 * 24 * 60 * 60 * 1_000,
            Self::AllTime => return None,
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        Some(now.saturating_sub(duration_ms))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClearBrowsingDataInput {
    time_range: TimeRange,
    #[serde(default)]
    history: bool,
    #[serde(default)]
    cache: bool,
    #[serde(default)]
    site_data: bool,
}

impl ClearBrowsingDataInput {
    /// Refused before anything goes: a range never clears more than it says.
    fn check(&self, limits: ClearingLimits) -> lingxia_error::Result<()> {
        if !self.history && !self.cache && !self.site_data {
            return Err(lingxia_error::Error::invalid_arg(
                "select at least one browsing data category",
            ));
        }
        if (self.cache || self.site_data)
            && limits.all_time_only
            && !matches!(self.time_range, TimeRange::AllTime)
        {
            return Err(lingxia_error::Error::not_supported(
                "cache and site data can only be cleared with timeRange allTime here",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClearBrowsingDataResult {
    history_removed: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClearSiteDataInput {
    tab_id: String,
    #[serde(default)]
    cache: bool,
    #[serde(default)]
    site_data: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ClearSiteDataResult {
    cache_cleared: bool,
    site_data_cleared: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteDataContextInput {
    tab_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SiteDataContext {
    url: String,
    host: String,
}

fn map_webview_error(action: &str, err: WebViewError) -> lingxia_error::Error {
    match err {
        WebViewError::Unsupported(_) => {
            lingxia_error::Error::not_supported(format!("{action}: {err}"))
        }
        _ => lingxia_error::Error::internal(format!("{action}: {err}")),
    }
}

fn site_error(error: lingxia_browser::BrowserAutomationError) -> lingxia_error::Error {
    use lingxia_browser::BrowserAutomationError;
    match error {
        // Bad tab state is caller input, not a runtime fault — matches
        // getSiteDataContext's mapping for the same conditions.
        BrowserAutomationError::NativeInput(message) => lingxia_error::Error::invalid_arg(message),
        BrowserAutomationError::WebView(error) => map_webview_error("privacy.clearSiteData", error),
        other => lingxia_error::Error::internal(format!("privacy.clearSiteData: {other}")),
    }
}

#[lingxia::framework_native("privacy.getUsage", audience = "control-surface-only")]
async fn get_privacy_usage(app: Arc<LxApp>) -> lingxia_error::Result<PrivacyUsage> {
    let history_entries = crate::history::count_in(&app.app_data_dir())?;
    let cache_sites = lingxia_webview::data_store::cache_site_count()
        .await
        .map_err(|e| map_webview_error("privacy.getUsage", e))?;
    let usage = lingxia_webview::data_store::site_data_usage()
        .await
        .map_err(|e| map_webview_error("privacy.getUsage", e))?;
    Ok(PrivacyUsage {
        history_entries: history_entries as u64,
        cache_sites: cache_sites.map(|sites| sites as u64),
        site_data_sites: usage.map(|usage| usage.sites as u64),
        cookies: usage.map(|usage| usage.cookies as u64),
        clearing_limits: ClearingLimits::of_engine(),
    })
}

#[lingxia::framework_native("privacy.clearCache", audience = "control-surface-only")]
async fn clear_cache(_app: Arc<LxApp>) -> lingxia_error::Result<()> {
    clear_favicons(None)?;
    lingxia_webview::data_store::clear_cache(None)
        .await
        .map_err(|e| map_webview_error("privacy.clearCache", e))
}

#[lingxia::framework_native("privacy.clearAllSiteData", audience = "control-surface-only")]
async fn clear_all_site_data(_app: Arc<LxApp>) -> lingxia_error::Result<()> {
    lingxia_webview::data_store::clear_all_site_data(None)
        .await
        .map_err(|e| map_webview_error("privacy.clearAllSiteData", e))
}

#[lingxia::framework_native("privacy.clearBrowsingData", audience = "control-surface-only")]
async fn clear_browsing_data(
    app: Arc<LxApp>,
    input: ClearBrowsingDataInput,
) -> lingxia_error::Result<ClearBrowsingDataResult> {
    input.check(ClearingLimits::of_engine())?;
    // Clearing runs sequentially; when a later category fails, say which
    // earlier ones already succeeded so the error is not misread as "nothing
    // was cleared".
    fn with_progress(cleared: &[&str], error: lingxia_error::Error) -> lingxia_error::Error {
        if cleared.is_empty() {
            error
        } else {
            lingxia_error::Error::internal(format!("{} cleared; {error}", cleared.join(", ")))
        }
    }
    let since_ms = input.time_range.since_ms();
    let mut cleared: Vec<&str> = Vec::new();
    if input.cache {
        lingxia_webview::data_store::clear_cache(since_ms)
            .await
            .map_err(|error| {
                with_progress(
                    &cleared,
                    map_webview_error("privacy.clearBrowsingData.cache", error),
                )
            })?;
        clear_favicons(since_ms).map_err(|error| with_progress(&cleared, error))?;
        cleared.push("cache");
    }
    if input.site_data {
        lingxia_webview::data_store::clear_all_site_data(since_ms)
            .await
            .map_err(|error| {
                with_progress(
                    &cleared,
                    map_webview_error("privacy.clearBrowsingData.siteData", error),
                )
            })?;
        cleared.push("site data");
    }
    let history_removed = if input.history {
        crate::history::clear_since_in(&app.app_data_dir(), since_ms)
            .map_err(|error| with_progress(&cleared, error))?
    } else {
        0
    };
    Ok(ClearBrowsingDataResult { history_removed })
}

/// Clears data for the current site only, then reloads the tab so the page
/// reflects the cleared state.
#[lingxia::framework_native("privacy.clearSiteData", audience = "control-surface-only")]
async fn clear_site_data(
    _app: Arc<LxApp>,
    input: ClearSiteDataInput,
) -> lingxia_error::Result<ClearSiteDataResult> {
    if !input.cache && !input.site_data {
        return Err(lingxia_error::Error::invalid_arg(
            "select site data or cache to clear",
        ));
    }
    let result = lingxia_browser::clear_site_data(
        &input.tab_id,
        lingxia_webview::ClearSiteDataOptions {
            cache: input.cache,
            site_data: input.site_data,
        },
    )
    .await
    .map_err(site_error)?;
    // Best-effort: the data is already cleared, so a reload failure must not
    // fail the route (the page would report the clear itself as failed).
    if let Err(error) = lingxia_browser::reload(&input.tab_id) {
        log::warn!("privacy.clearSiteData.reload: {error}");
    }
    Ok(ClearSiteDataResult {
        cache_cleared: result.cache_cleared,
        site_data_cleared: result.site_data_cleared,
    })
}

#[lingxia::framework_native("privacy.getSiteDataContext", audience = "control-surface-only")]
async fn get_site_data_context(
    _app: Arc<LxApp>,
    input: SiteDataContextInput,
) -> lingxia_error::Result<SiteDataContext> {
    let url = lingxia_browser::current_url(&input.tab_id)
        .await
        .map_err(|error| {
            lingxia_error::Error::internal(format!("privacy.getSiteDataContext: {error}"))
        })?
        .ok_or_else(|| lingxia_error::Error::invalid_arg("current tab has no website URL"))?;
    let uri = url
        .parse::<http::Uri>()
        .map_err(|_| lingxia_error::Error::invalid_arg("current tab URL is not a website"))?;
    if !matches!(uri.scheme_str(), Some("http" | "https")) {
        return Err(lingxia_error::Error::invalid_arg(
            "current tab URL is not a website",
        ));
    }
    let host = uri
        .host()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| lingxia_error::Error::invalid_arg("current tab URL has no host"))?
        .to_string();
    Ok(SiteDataContext { url, host })
}

fn clear_favicons(since_ms: Option<u64>) -> lingxia_error::Result<()> {
    use lingxia_platform::traits::prelude::*;
    if let Some(runtime) = lxapp::get_platform() {
        lingxia_service::favicon::clear_since(&runtime.app_cache_dir(), since_ms).map_err(
            |error| lingxia_error::Error::internal(format!("clear favicon cache: {error}")),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_says_null_where_the_engine_counts_nothing_and_zero_where_it_found_nothing() {
        let usage = |cache_sites, cookies| {
            serde_json::to_value(PrivacyUsage {
                history_entries: 3,
                cache_sites,
                site_data_sites: None,
                cookies,
                clearing_limits: ClearingLimits {
                    all_time_only: true,
                    keeps_offline_data: true,
                    keeps_server_passwords: true,
                    includes_app_pages: false,
                },
            })
            .unwrap()
        };
        assert_eq!(
            usage(None, Some(0)),
            serde_json::json!({
                "historyEntries": 3,
                "cacheSites": null,
                "siteDataSites": null,
                "cookies": 0,
                "clearingLimits": {
                    "allTimeOnly": true,
                    "keepsOfflineData": true,
                    "keepsServerPasswords": true,
                    "includesAppPages": false,
                },
            })
        );
    }

    fn refused(input: &str, all_time_only: bool) -> Option<String> {
        let input: ClearBrowsingDataInput = serde_json::from_str(input).unwrap();
        let limits = ClearingLimits {
            all_time_only,
            keeps_offline_data: false,
            keeps_server_passwords: false,
            includes_app_pages: false,
        };
        input
            .check(limits)
            .err()
            .map(|error| error.code().to_string())
    }

    #[test]
    fn a_time_range_is_refused_where_the_engine_would_clear_everything() {
        let hour_of_cache = r#"{"timeRange":"lastHour","history":true,"cache":true}"#;
        let hour_of_cookies = r#"{"timeRange":"lastHour","siteData":true}"#;
        let unsupported = Some(lingxia_error::code::NOT_SUPPORTED.to_string());
        assert_eq!(refused(hour_of_cache, true), unsupported);
        assert_eq!(refused(hour_of_cookies, true), unsupported);
        assert_eq!(refused(hour_of_cache, false), None);
        assert_eq!(refused(hour_of_cookies, false), None);
        let everything = r#"{"timeRange":"allTime","cache":true,"siteData":true}"#;
        assert_eq!(refused(everything, true), None);
        let hour_of_history = r#"{"timeRange":"lastHour","history":true}"#;
        assert_eq!(refused(hour_of_history, true), None, "it is ours");
        let nothing = refused(r#"{"timeRange":"allTime"}"#, false);
        assert_eq!(nothing.as_deref(), Some(lingxia_error::code::INVALID_ARG));
    }

    #[test]
    fn one_site_alone_is_not_supported_where_the_engine_clears_only_everything() {
        let error = WebViewError::Unsupported("clear website data of one site".to_string());
        let error = site_error(lingxia_browser::BrowserAutomationError::WebView(error));
        assert_eq!(error.code(), lingxia_error::code::NOT_SUPPORTED);
    }
}
