//! Global website-data operations backed by the shared WebView2 profile.

#[cfg(feature = "webview2")]
use std::collections::HashSet;

use crate::WebViewError;
use crate::data_store::SiteDataUsage;
#[cfg(feature = "webview2")]
use crate::webview::first_browser_webview;

#[cfg(feature = "webview2")]
#[derive(Debug, Clone, Copy)]
pub(crate) enum BrowsingDataKind {
    Cache,
    SiteData,
}

#[cfg(feature = "webview2")]
fn live_webview() -> Result<std::sync::Arc<crate::WebView>, WebViewError> {
    first_browser_webview().ok_or_else(|| {
        WebViewError::WebView("website data requires a live WebView2 profile".to_string())
    })
}

/// WebView2 cannot enumerate the sites in its HTTP cache; clearing it works.
pub async fn cache_site_count() -> Result<Option<usize>, WebViewError> {
    #[cfg(feature = "webview2")]
    {
        let _ = live_webview()?;
        Ok(None)
    }
    #[cfg(not(feature = "webview2"))]
    {
        Err(WebViewError::Unsupported("cache usage query".to_string()))
    }
}

pub async fn site_data_usage() -> Result<Option<SiteDataUsage>, WebViewError> {
    #[cfg(feature = "webview2")]
    {
        let cookies = live_webview()?.list_cookies().await?;
        let sites = cookies
            .iter()
            .map(|cookie| cookie.domain.trim_start_matches('.').to_ascii_lowercase())
            .filter(|domain| !domain.is_empty())
            .collect::<HashSet<_>>()
            .len();
        Ok(Some(SiteDataUsage {
            sites,
            cookies: cookies.len(),
        }))
    }
    #[cfg(not(feature = "webview2"))]
    {
        Err(WebViewError::Unsupported(
            "site data usage query".to_string(),
        ))
    }
}

pub async fn clear_cache(since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
    #[cfg(feature = "webview2")]
    {
        live_webview()?
            .inner
            .clear_profile_data(BrowsingDataKind::Cache, since_unix_ms)
    }
    #[cfg(not(feature = "webview2"))]
    {
        let _ = since_unix_ms;
        Err(WebViewError::Unsupported("clear cache".to_string()))
    }
}

pub async fn clear_all_site_data(since_unix_ms: Option<u64>) -> Result<(), WebViewError> {
    #[cfg(feature = "webview2")]
    {
        live_webview()?
            .inner
            .clear_profile_data(BrowsingDataKind::SiteData, since_unix_ms)
    }
    #[cfg(not(feature = "webview2"))]
    {
        let _ = since_unix_ms;
        Err(WebViewError::Unsupported(
            "clear cookies & site data".to_string(),
        ))
    }
}
