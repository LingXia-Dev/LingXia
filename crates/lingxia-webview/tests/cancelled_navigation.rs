//! A navigation that is cancelled reaches no web server, whichever way the page set out. It needs a
//! web view: on Windows the desktop of somebody signed in, on macOS nothing on the screen.

#[cfg(any(all(target_os = "windows", feature = "webview2"), target_os = "macos"))]
#[allow(dead_code)]
#[path = "../examples/callback_site.rs"]
mod callback_site;

#[cfg(any(all(target_os = "windows", feature = "webview2"), target_os = "macos"))]
fn main() {
    real::prepare();
    let test = std::thread::spawn(real::cancelled_navigations_stay_here);
    std::thread::spawn(move || {
        let passed = test.join().is_ok();
        println!("test result: {}", if passed { "ok" } else { "FAILED" });
        std::process::exit(i32::from(!passed));
    });
    real::run_main_loop();
}

#[cfg(not(any(all(target_os = "windows", feature = "webview2"), target_os = "macos")))]
fn main() {}

#[cfg(any(all(target_os = "windows", feature = "webview2"), target_os = "macos"))]
mod real {
    use super::callback_site::{OWN, Site, WAYS};
    use lingxia_webview::events::NavigationEvent;
    use lingxia_webview::{
        IncomingWebMessage, LogLevel, NavigationPolicy, NavigationRequest, SchemeOutcome, WebTag,
        WebView, WebViewBuilder, WebViewController, WebViewDataMode, WebViewDelegate,
        WebViewSession,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    /// Longer than a request takes to follow a cancelled navigation.
    const SETTLES: Duration = Duration::from_millis(600);
    const PATIENCE: Duration = Duration::from_secs(20);

    struct Quiet;

    impl WebViewDelegate for Quiet {
        fn on_navigation_event(&self, _event: NavigationEvent) {}
        fn handle_post_message(&self, _message: IncomingWebMessage) {}
        fn log(&self, _level: LogLevel, _message: &str) {}
    }

    pub fn cancelled_navigations_stay_here() {
        let site = Site::serve("127.0.0.1", 0, "127.0.0.1", "localhost").unwrap();
        let (sender, asked) = mpsc::channel();
        let opened = Arc::new(AtomicBool::new(false));
        let (callback, may_go) = (site.callback.clone(), Arc::clone(&opened));
        let own_page = format!("<script>location.href = '{callback}?by=own-page'</script>");
        let judge = move || {
            let (sender, callback, may_go) =
                (sender.clone(), callback.clone(), Arc::clone(&may_go));
            move |request: &NavigationRequest| {
                let own = request.url.starts_with(OWN);
                if !own && !request.url.starts_with(&callback) {
                    return NavigationPolicy::Allow;
                }
                let _ = sender.send(request.url.clone());
                if !own && may_go.load(Ordering::SeqCst) {
                    NavigationPolicy::Allow
                } else {
                    NavigationPolicy::Cancel
                }
            }
        };
        // What a page's `<webview>` shows for native code.
        let flow = WebViewBuilder::web_flow(tag("flow"))
            .delegate(Arc::new(Quiet))
            .on_navigation(judge())
            .create();
        let tab = WebViewBuilder::browser_tab(tag("tab"))
            .data_mode(WebViewDataMode::Ephemeral)
            .delegate(Arc::new(Quiet))
            .on_scheme("lx", move |_request| {
                let page = own_page.clone();
                async move {
                    let page = http::Response::builder()
                        .header("content-type", "text/html")
                        .body(page.into_bytes())
                        .unwrap();
                    SchemeOutcome::Handled(page.into_parts().into())
                }
            })
            .on_navigation(judge())
            .create();
        let flow = ("flow", ready(flow));
        let tab = ("tab", ready(tab));
        #[cfg(all(target_os = "windows", feature = "webview-input"))]
        hidden_tab_input(&tab.1);

        // Each way to the callback's address and to one of the app's own scheme.
        let ways = |own: bool| {
            let base = format!("{}{}/way", site.site, if own { "/own" } else { "" });
            WAYS.map(|way| (own, way, format!("{base}/{way}")))
        };
        let own_page = (false, "own-page", "lx://tab/start".to_string());
        let ways = [ways(false), ways(true)].concat();
        let of_flow = ways.iter().map(|way| (&flow, way));
        let of_tab = ways.iter().chain([&own_page]).map(|way| (&tab, way));
        for ((view, shown), (own, way, start)) in of_flow.chain(of_tab) {
            shown.load_url(start).unwrap();
            let url = asked.recv_timeout(PATIENCE);
            let url =
                url.unwrap_or_else(|_| panic!("{view}, {way}: nobody asked, {:?}", site.seen()));
            assert!(url.ends_with(&format!("?by={way}")), "{view}, {way}: {url}");
            assert_eq!(url.starts_with(OWN), *own, "{view}, {way}: {url}");
            if *own {
                continue;
            }
            std::thread::sleep(SETTLES);
            let seen = site.seen();
            let arrived = seen.iter().filter(|it| it.contains("/done"));
            println!("{view}, {way}: {} arrived", arrived.count());
        }
        let seen = site.seen();
        let arrived: Vec<_> = seen.iter().filter(|it| it.contains("/done")).collect();
        assert!(arrived.is_empty(), "the server got {arrived:?}");
        let forms = seen.iter().filter(|it| it.ends_with("/submit name=Ada"));
        assert_eq!(
            forms.count(),
            4,
            "a form that may go arrives whole: {seen:?}"
        );

        // On purpose, the very address that was refused.
        opened.store(true, Ordering::SeqCst);
        for (nth, (view, shown)) in [&flow, &tab].into_iter().enumerate() {
            shown
                .load_url(&format!("{}?by=link", site.callback))
                .unwrap();
            let since = Instant::now();
            let arrived = || {
                let seen = site.seen();
                seen.iter().filter(|it| *it == "GET /done?by=link").count()
            };
            while arrived() <= nth {
                let late = since.elapsed() > PATIENCE;
                assert!(!late, "{view}: it never loads: {:?}", site.seen());
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    #[cfg(all(target_os = "windows", feature = "webview-input"))]
    fn hidden_tab_input(tab: &WebView) {
        use lingxia_webview::{PointerInput, WebViewInputError, page_script};
        use serde_json::json;

        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                tab.evaluate_javascript(
                    r#"(() => {
                        document.body.innerHTML = '<button>Go</button><input>';
                        document.body.style.height = '5000px';
                        window.hits = 0;
                        document.querySelector('button').onclick = () => hits++;
                        document.onkeydown = e => window.lastKey = e.key;
                        return true;
                    })()"#,
                )
                .await
                .unwrap();
                let click = PointerInput::Click {
                    x: 15.0,
                    y: 15.0,
                    button: Default::default(),
                    count: 1,
                };
                assert!(matches!(
                    tab.trusted_pointer(click).await,
                    Err(WebViewInputError::Unsupported(_))
                ));
                let script = page_script::install_and_call(
                    1,
                    "click",
                    &json!({"target": {"selector": "button"}}),
                );
                tab.evaluate_javascript(&script).await.unwrap();
                assert!(matches!(
                    tab.trusted_insert_text("x").await,
                    Err(WebViewInputError::Unsupported(_))
                ));
                tab.fill("input", "a", Default::default()).await.unwrap();
                tab.type_text("input", "b", Default::default())
                    .await
                    .unwrap();
                tab.press("enter", Default::default()).await.unwrap();
                tab.scroll(0.0, 100.0, lingxia_webview::ScrollOptions)
                    .await
                    .unwrap();
                assert_eq!(
                    tab.evaluate_javascript(
                        "[hits, document.querySelector('input').value, lastKey, scrollY > 0]"
                    )
                    .await
                    .unwrap(),
                    json!([1, "ab", "Enter", true])
                );
            });
    }

    fn tag(page: &str) -> WebTag {
        WebTag::new("com.example.callback", page, None)
    }

    fn ready(session: WebViewSession) -> Arc<WebView> {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(session.wait_ready())
            .expect("a web view")
    }

    #[cfg(target_os = "macos")]
    pub fn prepare() {}

    #[cfg(target_os = "macos")]
    pub fn run_main_loop() {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFRunLoopRunInMode(mode: *const std::ffi::c_void, seconds: f64, once: u8) -> i32;
            static kCFRunLoopDefaultMode: *const std::ffi::c_void;
        }
        loop {
            // SAFETY: the main thread runs its own loop.
            unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 1.0, 0) };
        }
    }

    /// Every web view lies in one window that is never shown.
    #[cfg(target_os = "windows")]
    pub fn prepare() {
        use lingxia_webview::WebViewError;
        use lingxia_webview::platform::windows::{
            WindowsWebViewNativeView, WindowsWebViewNativeViewHost, set_webview_native_view_host,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        };
        use windows::core::w;

        struct Hidden(isize);

        impl WindowsWebViewNativeViewHost for Hidden {
            fn create_webview_parent(
                &self,
                _webtag: &WebTag,
            ) -> Result<WindowsWebViewNativeView, WebViewError> {
                Ok(WindowsWebViewNativeView { window: self.0 })
            }

            fn destroy_webview_parent(&self, _key: &str, _view: WindowsWebViewNativeView) {}
        }

        // SAFETY: a system window class, and the thread that makes the window runs its messages.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("callback"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                480,
                640,
                None,
                None,
                None,
                None,
            )
        };
        set_webview_native_view_host(Arc::new(Hidden(window.unwrap().0 as isize)));
    }

    #[cfg(target_os = "windows")]
    pub fn run_main_loop() {
        use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG};
        let mut message = MSG::default();
        // SAFETY: the messages of this thread's own window.
        unsafe {
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }
}
