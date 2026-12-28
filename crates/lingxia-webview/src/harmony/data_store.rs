//! Clears the website data ArkWeb keeps for the whole app.
use super::tsfn::call_arkts;
use crate::WebViewError;
use std::time::Duration;
use tokio::time::timeout;

const CLEAR_TIMEOUT: Duration = Duration::from_secs(15);

/// Clears the HTTP cache, or with `site_data` the cookies and web storage.
pub(crate) async fn clear_shared_data(site_data: bool) -> Result<(), WebViewError> {
    let (id, answer) = lingxia_messaging::get_callback();
    let what = if site_data { "siteData" } else { "cache" };
    if let Err(error) = call_arkts("clearSharedWebData", &[what, &id.to_string()]) {
        lingxia_messaging::remove_callback(id);
        return Err(error);
    }
    match timeout(CLEAR_TIMEOUT, answer).await {
        Ok(Ok(result)) => result
            .into_result()
            .map(drop)
            .map_err(|code| WebViewError::WebView(format!("clearing {what} failed ({code})"))),
        Ok(Err(_)) => Err(WebViewError::WebView(format!(
            "clearing {what} was canceled"
        ))),
        Err(_) => {
            lingxia_messaging::remove_callback(id);
            Err(WebViewError::WebView(format!("clearing {what} timed out")))
        }
    }
}
