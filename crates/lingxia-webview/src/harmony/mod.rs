mod data_store;
pub(crate) mod schemehandler;
pub(crate) mod tsfn;
mod webview;

pub(crate) use data_store::clear_shared_data;
pub(crate) use webview::apply_http_proxy;
pub use webview::{
    WebViewInner, admit_js_dialog, check_navigation_policy, check_new_window_policy,
    check_web_permission_policy, complete_pending_screenshot_request, keep_site_answer,
    notify_webview_state, on_document_commit, on_download_start, on_file_chooser_requested,
    on_js_dialog_closed, on_load_error, on_loading_ended, on_page_begin, on_page_end,
    on_person_acted, on_render_exited, on_web_fullscreen_changed, site_answer,
    webview_controller_created, webview_controller_destroyed,
};
