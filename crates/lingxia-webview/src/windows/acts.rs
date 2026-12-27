//! When the person acts in a view. The surface window sees mouse, touch and pen. Ordinary keys go
//! straight to the engine, whose word on each navigation stands in for them.

use super::*;
use crate::activation::{EngineActivation, EngineWord};
use std::cell::{Cell, RefCell};
use std::time::Instant;
use windows::Win32::Foundation::POINT;

/// How far a finger or pen may move, in pixels at 96 dpi, and still tap.
const TAP_SLOP: i32 = 10;

pub(crate) struct Acts {
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    engine: RefCell<EngineActivation>,
    /// The one finger or pen that is down and may still become a tap, and where it went down.
    tap: Cell<Option<(u32, POINT)>>,
}

impl Acts {
    pub(crate) fn new(webtag: WebTag, native_view_id: NativeWebViewId) -> Self {
        Self {
            webtag,
            native_view_id,
            engine: RefCell::default(),
            tap: Cell::new(None),
        }
    }

    /// A mouse button or a key went down.
    pub(crate) fn pressed(&self) {
        self.engine.borrow_mut().seen(Instant::now());
        person_acted(&self.webtag, self.native_view_id, false);
    }

    /// A finger or pen. `at` is in physical pixels, as the message carries it.
    pub(crate) fn pointer(&self, msg: u32, id: u32, at: POINT, dpi: u32) {
        let slop = TAP_SLOP * dpi as i32 / 96;
        let still = |(tap, down): &(u32, POINT)| {
            *tap == id && (at.x - down.x).abs() <= slop && (at.y - down.y).abs() <= slop
        };
        match msg {
            // A second finger makes it a gesture.
            WindowsAndMessaging::WM_POINTERDOWN => {
                let first = self.tap.get().is_none();
                self.tap.set(first.then_some((id, at)));
            }
            WindowsAndMessaging::WM_POINTERUPDATE => {
                self.tap.set(self.tap.get().filter(still));
            }
            WindowsAndMessaging::WM_POINTERUP => {
                let tapped = self.tap.take().is_some_and(|tap| still(&tap));
                if tapped {
                    self.pressed();
                }
            }
            _ => {}
        }
    }

    /// Whether an address failed in this view's history, which only a browser tab notes.
    pub(crate) fn passes_errors(&self) -> bool {
        current_native_callback_webview(&self.webtag, self.native_view_id)
            .is_some_and(|view| !view.failed_urls().is_empty())
    }

    /// The person's own Back, by key or mouse button, where [`passes_errors`](Self::passes_errors)
    /// holds: the engine's would stop at the address that failed.
    pub(crate) fn goes_back(&self, webview: &ICoreWebView2) {
        let Some(view) = current_native_callback_webview(&self.webtag, self.native_view_id) else {
            return;
        };
        view.person_goes();
        self.host_loads();
        if let Err(err) = go_back_past_errors(webview, view.failed_urls()) {
            log::warn!("going back failed: {err}");
        }
    }

    /// The host is about to ask for a load of its own.
    pub(crate) fn host_loads(&self) {
        self.engine.borrow_mut().host_loads();
    }

    /// The document sets out for `url`; reports the act the engine credits it to, if it is new.
    /// Whether the person asked for it.
    pub(crate) fn navigates(&self, id: u64, user_initiated: bool, url: &str) -> bool {
        let word = self
            .engine
            .borrow_mut()
            .navigates(id, user_initiated, Instant::now());
        self.heed(word, url);
        self.by_person(word, url)
    }

    /// The document asks for a window for `url`. Whether the person asked for it.
    pub(crate) fn asks_for_window(&self, user_initiated: bool, url: &str) -> bool {
        let word = self
            .engine
            .borrow_mut()
            .asks(user_initiated, Instant::now());
        self.heed(word, url);
        self.by_person(word, url)
    }

    fn by_person(&self, word: EngineWord, url: &str) -> bool {
        self.engine.borrow_mut().by_person(word, leads_out(url))
    }

    fn heed(&self, word: EngineWord, url: &str) {
        match word {
            EngineWord::Act => person_acted(&self.webtag, self.native_view_id, false),
            EngineWord::SameAct if leads_out(url) => log::info!(
                "A link to another app counts to an act before it; a key pressed within {}s of that \
                 one cannot be told from it",
                crate::activation::TRANSIENT_ACTIVATION.as_secs()
            ),
            EngineWord::SameAct | EngineWord::Nothing => {}
        }
    }
}

/// Whether `url` is another app's: no engine shows a document there.
pub(crate) fn leads_out(url: &str) -> bool {
    let scheme = url.split_once(':').map(|(scheme, _)| scheme.trim_start());
    scheme.is_some_and(|scheme| {
        ![
            "http",
            "https",
            "about",
            "blob",
            "data",
            "file",
            "javascript",
            "lx",
        ]
        .iter()
        .any(|own| own.eq_ignore_ascii_case(scheme))
    })
}
