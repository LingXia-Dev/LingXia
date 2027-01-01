//! A page over a real window of the test's thread, with a host that answers nothing.
use crate::{Page, Pull, Scheme, Shell};
use lingxia_view::platform::HostEvents;
use lingxia_view::session::host::Failure;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Accessibility::UiaRootObjectId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetDesktopWindow, IsWindowVisible, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageW,
    SetWindowPos, WINDOW_EX_STYLE, WM_GETOBJECT, WS_POPUP,
};
use windows::core::w;

#[path = "../../lingxia-view/tests/support/module.rs"]
mod view_module;

#[derive(Default)]
struct Quiet {
    frames: AtomicUsize,
    /// How many frames come before the one the page takes as its first.
    early: usize,
    /// How many web views it was last told to show.
    web: Mutex<Option<usize>>,
}

impl Shell for Quiet {
    fn presented(&self, _: i64, _: u64) -> bool {
        self.frames.fetch_add(1, Ordering::AcqRel) >= self.early
    }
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
    fn sync_webviews(&self, _: i64, mounts: &[lingxia_view::scene::webview::WebViewMount]) {
        *self.web.lock().unwrap() = Some(mounts.len());
    }
    fn picture_webviews(&self, _: i64, _: &[String], _: f32) {}
    fn exit_webview_fullscreen(&self, _: i64, _: &str) {}
    fn command_webview(&self, _: i64, _: &str, _: lingxia_view::WebViewCommand) {}
    fn clear_webviews(&self, _: i64) {}
    fn can_pull_refresh(&self, _: i64) -> bool {
        false
    }
    fn pull_refresh(&self, _: i64, _: Pull) {}
}

/// A hidden window of the test's thread to put a page in. It has no size: the page in it then asks
/// for no GPU presenter, whose device would be shared with the video tests of this process.
fn host_window() -> HWND {
    // SAFETY: a plain window of this thread.
    unsafe {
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
    .unwrap()
}

/// A host shows its first window once the home page has a frame, and the page may have no GPU.
#[test]
fn a_page_without_a_gpu_has_a_first_frame_in_a_window_still_hidden_and_animates_once_it_shows() {
    let spin = r#"{"name":"spin","durationMs":1000,"delayMs":0,"iterations":null,"whenReduced":"keep","easing":"linear","opacity":null,"transforms":[{"kind":"rotate","angle":[{"offset":0,"value":0},{"offset":1,"value":360}]}]}"#;
    let shell = Arc::new(Quiet {
        early: 1,
        ..Default::default()
    });
    let parent = host_window();
    let page = Page::new(
        2,
        shell.clone(),
        "hidden-host-test",
        false,
        parent.0 as isize,
        Scheme::Auto,
    )
    .unwrap();
    page.attached.set(true);
    page.set_bounds(0, 0, 64, 64, [0; 4]);
    // As on a composed desktop, whatever session runs the test.
    page.host().window_covered_watched(false);
    page.host().load(view_module::view_module(&format!(
        "function render(){{return h('view',{{style:{{width:20,height:20,backgroundColor:'#ff0000',animation:{spin}}}}})}}"
    )));
    let frames = || shell.frames.load(Ordering::Acquire);
    let reach = |wanted: usize| {
        crate::pump_until(|| frames() >= wanted, Duration::from_secs(20));
        frames()
    };
    // Longer than the pause before a frame the window refused is tried again.
    let settle = || crate::pump_until(|| false, Duration::from_millis(1500));
    assert_eq!(reach(2), 2, "one of an older connection, then its first");
    let kept = || {
        let frame = page.host().adapter().cpu_frame.lock().unwrap();
        frame.as_ref().map(|frame| frame.bgra.clone())
    };
    settle();
    let still = kept();
    assert!(still.is_some());
    settle();
    assert!(kept() == still, "drawn on for a window nobody sees");
    // In a session without a desktop on screen, one over SSH say, no window ever shows.
    // SAFETY: only looks.
    if !unsafe { IsWindowVisible(GetDesktopWindow()) }.as_bool() {
        eprintln!("not checked here: the animation of a window that shows");
        return;
    }
    let show = |shown: bool| {
        let change = if shown {
            SWP_SHOWWINDOW
        } else {
            SWP_HIDEWINDOW
        };
        let place = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: this thread's window.
        unsafe {
            SetWindowPos(parent, None, 0, 0, 0, 0, change | place).unwrap();
            assert_eq!(IsWindowVisible(parent).as_bool(), shown);
        }
    };
    show(true);
    page.parent_position_changed();
    assert!(reach(12) >= 12, "the animation runs once the window shows");
    show(false);
    settle();
    let still = kept();
    settle();
    assert!(kept() == still, "drawn on for a window hidden again");
    // Only the page in front hears that its window shows.
    let before = frames();
    show(true);
    assert!(reach(before + 10) >= before + 10, "it stands still untold");
    drop(page);
    // SAFETY: this thread's window, destroyed once.
    let _ = unsafe { DestroyWindow(parent) };
}

/// GDI paints a page beneath its child windows: a web view would stay over it, taking its clicks.
#[test]
fn a_page_that_can_no_longer_draw_over_its_web_view_takes_it_away() {
    let shell = Arc::new(Quiet::default());
    let parent = host_window();
    let page = Page::new(
        3,
        shell.clone(),
        "web-view-test",
        false,
        parent.0 as isize,
        Scheme::Auto,
    )
    .unwrap();
    page.attached.set(true);
    page.set_bounds(0, 0, 64, 64, [0; 4]);
    page.host().window_covered_watched(false);
    page.host().load(view_module::view_module(
        "function render(){return h('view',{style:{width:60,height:60}},h('webview',{id:'w','aria-label':'W',src:'https://example.com/new',style:{width:40,height:40}}))}",
    ));
    let told = || *shell.web.lock().unwrap();
    let wait = |for_: Option<usize>| {
        crate::pump_until(|| told() == for_, Duration::from_secs(20));
        told()
    };
    assert_eq!(wait(Some(1)), Some(1), "its web view shows");
    let adapter = page.host().adapter();
    let new = adapter.web_mounts().clone();
    // SAFETY: only looks.
    if !unsafe { IsWindowVisible(GetDesktopWindow()) }.as_bool() {
        eprintln!("not checked here: a frame of a window that shows");
        return;
    }
    page.set_visible(false);
    page.release_cpu_buffers();
    crate::cut_out::lose();
    let place = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: this thread's window.
    unsafe { SetWindowPos(parent, None, 0, 0, 0, 0, SWP_SHOWWINDOW | place) }.unwrap();
    page.set_visible(true);
    assert_eq!(wait(Some(0)), Some(0), "it stays over a page drawn beneath");

    // A frame that also brings a new address: the page hears of that one last.
    let old = new.iter().cloned().map(|mut mount| {
        mount.src = "https://example.com/old".into();
        mount
    });
    *adapter.web_mounts() = old.collect();
    adapter.leave_webviews();
    adapter.sync_webviews(&new);
    crate::pump_until(|| false, Duration::from_millis(300));
    assert_eq!(page.host().prepare_web_capture(false), Ok(()));
    drop(page);
    // SAFETY: this thread's window, destroyed once.
    let _ = unsafe { DestroyWindow(parent) };
}

/// Windows gives a destroyed window's handle to later ones, which must not find this page's
/// accessibility root or frames.
#[test]
fn a_closed_page_leaves_nothing_under_its_window_handle() {
    let parent = host_window();
    let page = Page::new(
        1,
        Arc::new(Quiet::default()),
        "page-test",
        false,
        parent.0 as isize,
        Scheme::Auto,
    )
    .unwrap();
    let hwnd = page.hwnd();
    // None where Windows composes nothing.
    #[cfg(feature = "gpu")]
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
    #[cfg(feature = "gpu")]
    assert!(crate::composition::existing(hwnd).is_none(), "its frames");
    // SAFETY: this thread's window, destroyed once.
    let _ = unsafe { DestroyWindow(parent) };
}

#[test]
fn a_page_accepts_characters_once_its_editor_starts_connecting() {
    use windows::Win32::UI::WindowsAndMessaging::{DLGC_WANTCHARS, WM_GETDLGCODE};

    let parent = host_window();
    let page = Page::new(
        1,
        Arc::new(Quiet::default()),
        "editor-test",
        false,
        parent.0 as isize,
        Scheme::Auto,
    )
    .unwrap();
    let hwnd = HWND(page.hwnd() as *mut _);
    let wants_chars = || {
        let code = unsafe { SendMessageW(hwnd, WM_GETDLGCODE, None, None) };
        code.0 & DLGC_WANTCHARS as isize != 0
    };
    assert!(!wants_chars());
    crate::ime::focus(page.host().adapter(), "field", 1, None, None);
    assert!(wants_chars());
    drop(page);
    let _ = unsafe { DestroyWindow(parent) };
}
