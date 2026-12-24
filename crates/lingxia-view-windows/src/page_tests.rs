//! A page over a real window of the test's thread, with a host that answers nothing.
use crate::{Page, Pull, Scheme, Shell};
use lingxia_view::session::host::Failure;
use std::sync::Arc;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Accessibility::UiaRootObjectId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WM_GETOBJECT, WS_POPUP,
};
use windows::core::w;

struct Quiet;

impl Shell for Quiet {
    fn presented(&self, _: i64, _: u64) {}
    fn logic(&self, _: i64, _: u64, _: Vec<lingxia_view::session::logic::ToLogic>) {}
    fn state(&self, _: i64, _: u64, _: lingxia_view::session::state::StateSignal) {}
    fn restart(&self, _: i64, _: u64) -> bool {
        false
    }
    fn recovery(&self, _: i64, _: Option<&Failure>) {}
    fn host_chrome(&self, _: i64, _: &lingxia_view::platform::HostChrome) {}
    fn top_layer(&self, _: i64, _: bool) {}
    fn load_image(
        &self,
        _: i64,
        _: String,
        _: Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>,
    ) -> Box<dyn Send> {
        Box::new(())
    }
    fn video_url(&self, _: i64, _: &str) -> Result<String, String> {
        Err("no video".into())
    }
    fn sync_webviews(&self, _: i64, _: &[lingxia_view::scene::webview::WebViewMount]) {}
    fn picture_webviews(&self, _: i64, _: &[String], _: f32) {}
    fn exit_webview_fullscreen(&self, _: i64, _: &str) {}
    fn command_webview(&self, _: i64, _: &str, _: lingxia_view::WebViewCommand) {}
    fn clear_webviews(&self, _: i64) {}
    fn can_pull_refresh(&self, _: i64) -> bool {
        false
    }
    fn pull_refresh(&self, _: i64, _: Pull) {}
}

/// Windows gives a destroyed window's handle to later ones, which must not find this page's
/// accessibility root or frames.
#[test]
fn a_closed_page_leaves_nothing_under_its_window_handle() {
    // Without a size the page asks for no GPU presenter, whose device would be shared with the
    // video tests of this process.
    // SAFETY: a plain window of this thread.
    let parent = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let page = Page::new(
        1,
        Arc::new(Quiet),
        "page-test",
        false,
        parent.0 as isize,
        Scheme::Auto,
    )
    .unwrap();
    let hwnd = page.hwnd();
    // None where Windows composes nothing.
    crate::composition::tree(hwnd);
    // SAFETY: a message to this thread's window, as UI Automation sends it.
    unsafe {
        SendMessageW(
            HWND(hwnd as *mut _),
            WM_GETOBJECT,
            Some(WPARAM(0)),
            Some(LPARAM(UiaRootObjectId as isize)),
        )
    };
    assert!(crate::uia::keeps(hwnd));
    drop(page);
    assert!(!crate::uia::keeps(hwnd), "its accessibility root");
    assert!(crate::composition::existing(hwnd).is_none(), "its frames");
    // SAFETY: this thread's window, destroyed once.
    let _ = unsafe { DestroyWindow(parent) };
}
