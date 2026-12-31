//! Process-wide runtime/manager registry and lookup helpers.

use super::*;

// Global instance of LxApps manager
static LXAPPS_MANAGER: OnceLock<Arc<LxApps>> = OnceLock::new();
// Global runtime available as soon as facade-driven runtime initialization starts.
static RUNTIME: OnceLock<Arc<Platform>> = OnceLock::new();

pub(crate) fn set_runtime(runtime: Arc<Platform>) {
    crate::host::set_host_data_dir(runtime.app_data_dir());
    let _ = RUNTIME.set(runtime);
}

pub(crate) fn set_lxapps_manager(manager: Arc<LxApps>) -> Result<(), lingxia_error::Error> {
    LXAPPS_MANAGER.set(manager).map_err(|_| {
        lingxia_error::Error::internal(
            "LxApps manager singleton had been initialized by another instance",
        )
    })
}

/// Get access to the LxApps manager for navigation stack operations
pub(crate) fn get_lxapps_manager() -> Option<Arc<LxApps>> {
    LXAPPS_MANAGER.get().cloned()
}

/// Get the platform runtime instance.
/// Returns None if the SDK has not been initialized.
pub fn get_platform() -> Option<Arc<Platform>> {
    RUNTIME
        .get()
        .cloned()
        .or_else(|| LXAPPS_MANAGER.get().map(|manager| manager.platform.clone()))
}

/// Re-serve every open page after the simulated host class changed.
///
/// A page reads its class from the bridge config the host writes into the
/// document at load, so a page that is already rendering carries the old one.
/// Only the runner ever changes the class, and only when the developer picks a
/// device frame of a different shape — the same gesture that reloads the page
/// in a browser's device mode, and the same result as picking a different
/// simulator. A shipped host is one machine for its whole life and never
/// reaches this.
///
/// `load_html` rather than `WebView::reload`, for the reason the in-place
/// restart gives: these pages come from `loadHTMLString` with a logical base
/// URL, and reloading requests that URL's raw source, dropping the injected
/// config entirely.
pub(crate) fn reload_pages_for_host_class_change() {
    let Some(manager) = get_lxapps_manager() else {
        return;
    };
    // Collect first: looking the appid up in this same map while a writer is
    // queued deadlocks the caller.
    let apps: Vec<Arc<LxApp>> = manager
        .lxapps
        .iter()
        .map(|entry| entry.value().clone())
        .collect();
    for app in apps {
        // The device coordinator reloads these documents after replacing PageSvc.
        // View-only apps still need their host-class bridge config refreshed here.
        if app.logic_enabled() && crate::device::logic_creation_paused() {
            continue;
        }
        for page in app.live_page_instances() {
            // Only documents that are actually on screen. A page that left the
            // stack is parked awaiting re-entry and a headless or LRU-detached
            // one has no WebView at all; serving either would un-park it and
            // run its code off-screen against a service that is gone.
            if !page.has_live_view() || page.document_is_departing() {
                continue;
            }
            // The old document's in-flight view calls and channels belong to a
            // page that is about to be replaced.
            page.cancel_bridge_work();
            if let Err(error) = page.reload_view() {
                warn!("failed to re-serve page after a host class change: {error}")
                    .with_appid(app.appid.clone());
            }
        }
    }
}

/// Try to get a specific LxApp instance by lxappid
pub fn try_get(appid: &str) -> Option<Arc<LxApp>> {
    LXAPPS_MANAGER
        .get()
        .and_then(|manager| manager.lxapps.get(appid).map(|lxapp| lxapp.clone()))
}

/// The theme an lxapp renders with: its own, else the host's.
pub fn theme_for(appid: &str) -> Option<lingxia_theme::Worn> {
    match try_get(appid) {
        Some(app) => app.worn(),
        None => {
            let platform = get_platform()?;
            theme_fonts::now(&platform, theme_fonts::wear(&platform, None))
        }
    }
}

pub fn find_page_by_instance_id(id: &str) -> Option<PageInstance> {
    LXAPPS_MANAGER.get().and_then(|manager| {
        manager
            .lxapps
            .iter()
            .find_map(|entry| entry.value().get_page_by_instance_id_str(id))
    })
}

/// The live page instance of `appid` a full page webtag names.
pub fn find_page_by_webtag(appid: &str, webtag: &str) -> Option<PageInstance> {
    try_get(appid)?.get_page_by_webtag(webtag)
}

/// The page a platform container was told to present: `webtag` names one
/// instance exactly; without it, the app's current page.
fn resolve_presented_page(
    appid: &str,
    session_id: u64,
    webtag: Option<&str>,
) -> Option<PageInstance> {
    let app = try_get(appid).filter(|app| app.session_id() == session_id)?;
    match webtag {
        Some(key) => app.get_page_by_webtag(key),
        None => {
            let path = app.peek_current_page_path()?;
            app.get_page(&path)
        }
    }
}

/// Result of [`await_page_webview`].
pub enum PageWebView {
    /// Ready now; `done` is not called.
    Ready(PageInstance),
    /// Not ready; `done` is called once, later.
    Pending,
}

/// Find the WebView of a page a container must present, or be told when it
/// is ready. `done` is called exactly once unless the page is ready now,
/// including when there is no such page ([`crate::PageWebViewAwait::Gone`]).
pub fn await_page_webview(
    appid: &str,
    session_id: u64,
    webtag: Option<&str>,
    done: impl FnOnce(crate::PageWebViewAwait) + Send + 'static,
) -> PageWebView {
    let Some(page) = resolve_presented_page(appid, session_id, webtag) else {
        std::mem::drop(crate::executor::spawn(async move {
            done(crate::PageWebViewAwait::Gone);
        }));
        return PageWebView::Pending;
    };
    if page.webview_ready_now() {
        return PageWebView::Ready(page);
    }
    page.on_webview_ready(done);
    PageWebView::Pending
}

/// Like [`await_page_webview`] for callers that want one uniform callback:
/// `done` is called exactly once, at once when the WebView is ready already,
/// otherwise later from the runtime.
pub fn await_page_webview_then(
    appid: &str,
    session_id: u64,
    webtag: Option<&str>,
    done: impl FnOnce(crate::PageWebViewAwait) + Send + 'static,
) {
    let slot = Arc::new(Mutex::new(Some(done)));
    let later = slot.clone();
    let pending = await_page_webview(appid, session_id, webtag, move |outcome| {
        if let Some(done) = later.lock().ok().and_then(|mut slot| slot.take()) {
            done(outcome);
        }
    });
    if let PageWebView::Ready(page) = pending
        && let Some(done) = slot.lock().ok().and_then(|mut slot| slot.take())
    {
        done(crate::PageWebViewAwait::Ready(page));
    }
}
