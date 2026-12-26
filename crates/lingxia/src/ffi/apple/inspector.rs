//! Standalone Apple GPU page for the Runner Inspector.
//!
//! Runs the shared GPU Inspector UI (`crate::inspector::MODULE`) in its own
//! resizable desktop `NSWindow`, independent of any simulated mobile bezel or
//! lxapp lifecycle.

use super::live::{self, Bridge};
use crate::inspector::{InspectorSession, InspectorSurface};
use lingxia_view_apple::Page;
use lingxia_view_apple::lingxia_view::session::lifecycle::ConnectionTicket;
use lingxia_view_apple::lingxia_view::session::logic::ToView;
use lingxia_view_apple::lingxia_view::session::state::StateWrite;
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

const WORKER: &str = crate::inspector::INSPECTOR_APPID;
const INSPECTOR_TOKEN_START: i64 = -1_000_000;

/// Negative token space far below overlay tokens (`-1, -2, ...`) and lxapp page tokens (`> 0`).
static NEXT_TOKEN: AtomicI64 = AtomicI64::new(INSPECTOR_TOKEN_START);
static SESSIONS: LazyLock<Mutex<HashMap<i64, Arc<InspectorSession>>>> =
    LazyLock::new(Default::default);

fn sessions() -> MutexGuard<'static, HashMap<i64, Arc<InspectorSession>>> {
    SESSIONS.lock().unwrap_or_else(|p| p.into_inner())
}

/// True when `token` belongs to a standalone Runner Inspector page.
pub(super) fn is_inspector_token(token: i64) -> bool {
    token <= INSPECTOR_TOKEN_START
}

/// View worker: return the live Inspector session for `token`, if any.
pub(super) fn logic_of(token: i64) -> Option<Arc<InspectorSession>> {
    if !is_inspector_token(token) {
        return None;
    }
    sessions().get(&token).cloned()
}

struct AppleInspectorSurface {
    token: i64,
}

fn on_inspector(token: i64, work: impl FnOnce(&Page) + Send + 'static) {
    lingxia_view_apple::post_main(Box::new(move || live::with_page(token, work)));
}

impl InspectorSurface for AppleInspectorSurface {
    fn write_state(&self, write: StateWrite) {
        on_inspector(self.token, move |page| {
            page.host().write_state(ConnectionTicket::new(1), write)
        });
    }

    fn send(&self, message: ToView) {
        on_inspector(self.token, move |page| {
            page.host().deliver(ConnectionTicket::new(1), message)
        });
    }
}

/// Create a standalone Inspector GPU page on the main thread and return its token (or 0 on failure).
pub(super) fn open() -> i64 {
    crate::inspector::start();
    crate::inspector::set_clipboard_writer(Arc::new(|text: &str| {
        let owned = text.to_owned();
        lingxia_view_apple::post_main(Box::new(move || {
            super::bridge::gpu_pages_copy_text(&owned);
        }));
    }));

    let token = NEXT_TOKEN.fetch_sub(1, Ordering::Relaxed);
    let surface: Arc<dyn InspectorSurface> = Arc::new(AppleInspectorSurface { token });
    let session = crate::inspector::attach_session(surface);
    sessions().insert(token, session);

    match Page::new(token, Arc::new(Bridge), WORKER, true) {
        Ok(page) => {
            page.host().load(crate::inspector::MODULE.to_owned());
            page.host().connect(ConnectionTicket::new(1));
            live::insert_page(token, page);
            token
        }
        Err(error) => {
            log::warn!(
                target: "lingxia::inspector",
                "runner inspector page failed: {error}"
            );
            if let Some(session) = sessions().remove(&token) {
                session.close();
            }
            0
        }
    }
}

/// Close and tear down a standalone Inspector GPU page.
pub(super) fn close(token: i64) {
    if let Some(session) = sessions().remove(&token) {
        session.close();
    }
    lingxia_view_apple::post_main(Box::new(move || {
        drop(live::remove_page(token));
        super::bridge::gpu_pages_dispose(token);
    }));
}
