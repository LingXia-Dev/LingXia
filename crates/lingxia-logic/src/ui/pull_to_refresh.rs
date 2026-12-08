use crate::i18n::{js_error, js_error_from_business_code_with_detail};
use lingxia_platform::traits::prelude::*;
use lxapp::{LxApp, PageInstance};
use rong::JSResult;

/// Show `page`'s refresh indicator and run its `onRefresh`, as a
/// pull would. Throws `E_INVALID_STATE` unless the
/// page's View config sets `pullToRefresh: true`.
pub(super) fn start(app: &LxApp, page: &PageInstance) -> JSResult<()> {
    if !page.is_pull_down_refresh_enabled() {
        return Err(js_error_from_business_code_with_detail(
            4004,
            "page.refresh: this page's View config does not set pullToRefresh: true",
        ));
    }
    app.platform
        .start_pull_down_refresh(&app.appid, page.webtag().key())
        .map_err(js_error)
}

/// Put `page`'s refresh indicator away.
pub(super) fn stop(app: &LxApp, page: &PageInstance) -> JSResult<()> {
    app.platform
        .stop_pull_down_refresh(&app.appid, page.webtag().key())
        .map_err(js_error)
}
