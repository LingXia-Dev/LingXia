use crate::traits::gesture::PullRefreshIndicator;
use crate::traits::pull_to_refresh::NativePullRefresh;

use super::Platform;
use lingxia_error::Error;

/// A step of a pull on a page that measures its own (a GPU page), for the host to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PagePull {
    /// Travel in page points after the rubber band, and whether it is past the trigger.
    Moved { travel: f64, armed: bool },
    /// Dropped short of the trigger, or taken away.
    Cancelled,
    /// Let go past the trigger: the page refreshes.
    Released,
}

/// Hands a step of `webtag`'s pull to the host.
pub fn report_windows_page_pull(webtag: &str, pull: PagePull) {
    if let Ok(components) = super::shell::native_components() {
        components.page_pull(webtag, pull);
    }
}

/// Unsupported when no host reads indicators.
pub fn windows_pull_refresh_indicator(webtag: &str) -> Result<Option<PullRefreshIndicator>, Error> {
    Ok(super::shell::native_components()?.pull_indicator(webtag))
}

pub(crate) fn has_indicator_reader() -> bool {
    super::shell::native_components().is_ok()
}

fn set_refreshing(webtag: &str, refreshing: bool) -> Result<bool, Error> {
    Ok(super::shell::native_components()?.set_refreshing(webtag, refreshing))
}

impl NativePullRefresh for Platform {
    fn start_pull_down_refresh(&self, _app_id: &str, webtag: &str) -> Result<(), Error> {
        if set_refreshing(webtag, true)? {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to start pull down refresh".to_string(),
            ))
        }
    }

    fn stop_pull_down_refresh(&self, _app_id: &str, webtag: &str) -> Result<(), Error> {
        if set_refreshing(webtag, false)? {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to stop pull down refresh".to_string(),
            ))
        }
    }
}
