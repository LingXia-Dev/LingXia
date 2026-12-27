//! Opening URLs and the in-app browser tabs they land in.

use lingxia_error::Error;
use std::future::Future;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenUrlTarget {
    External = 0,
    SelfTarget = 1,
    /// Open a new browser tab unconditionally (skips "navigate current tab" heuristic).
    NewBrowserTab = 2,
    /// Open in the compact in-app browser as an API-managed aside tab. It uses
    /// the one-row toolbar without address editing or user tab creation.
    AsideBrowser = 3,
}

impl OpenUrlTarget {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(|v| v.trim().to_ascii_lowercase()) {
            Some(v) if v == "self" => Self::SelfTarget,
            Some(v) if v == "new_browser_tab" => Self::NewBrowserTab,
            Some(v) if v == "aside" => Self::AsideBrowser,
            Some(v) if v == "external" => Self::External,
            Some(v) => {
                log::warn!("Invalid openURL target='{}', fallback to external", v);
                Self::External
            }
            None => Self::External,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OpenUrlRequest {
    pub owner_appid: String,
    pub owner_session_id: u64,
    pub url: String,
    pub target: OpenUrlTarget,
}

/// Where [`Links::open_url`] put the URL. `InApp.tab` names the tab the host
/// opened; `None` means the browser chrome owns the strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    External,
    InApp { tab: Option<String> },
}

pub trait Links {
    /// Open `request.url` as its target asks. `External` hands it to the app
    /// the OS picks for its scheme and settles once the OS has answered:
    /// business code 1006 (`noAppForUrl`) when no app opens it. In-app
    /// targets the host cannot serve go to the OS without waiting.
    fn open_url(
        &self,
        request: OpenUrlRequest,
    ) -> impl Future<Output = Result<Opened, Error>> + Send;

    /// Close a tab [`Self::open_url`] named.
    fn close_tab(&self, tab_id: &str) -> impl Future<Output = Result<(), Error>> + Send;

    /// Bring a tab [`Self::open_url`] named to the front.
    fn activate_tab(&self, tab_id: &str) -> impl Future<Output = Result<(), Error>> + Send;
}

/// Open `request` without waiting, logging a failure. For callers on a UI
/// thread, which must not wait on the platform. The log holds the scheme
/// only: such an address may carry a token.
pub fn open_url_detached<P: Links + Send + Sync + 'static>(
    platform: std::sync::Arc<P>,
    request: OpenUrlRequest,
) {
    let scheme = match request.url.split_once(':') {
        Some((scheme, _)) => scheme.to_string(),
        None => String::new(),
    };
    crate::rt::spawn(async move {
        if let Err(error) = platform.open_url(request).await {
            // Its message may name the address.
            let why = error.reason().unwrap_or(error.code());
            log::warn!("opening a {scheme}: address failed: {why}");
        }
    });
}
