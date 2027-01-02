//! The window overlay surface: a transparent View surface over one window, above every LingXia
//! surface in it and below the system viewers. It knows nothing of what its page shows; its Logic
//! is whoever opened it.
use super::lingxia_view::platform::Task;
use super::lingxia_view::session::logic::{ToLogic, ToView};
use super::lingxia_view::session::state::StateWrite;
use std::sync::Arc;
use std::time::Duration;

/// A host window, as the overlay host names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub u64);

/// Where input on the overlay goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayInput {
    /// Every touch, click and wheel reaches the window below, as if the overlay were not there.
    PassThrough,
    /// The overlay takes all input over the whole window.
    Block,
}

/// What an overlay covers of its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayCover {
    /// The page area: a sheet sits over the page and not a sidebar.
    Page,
    /// The whole window but its title bar's controls, as a desktop media viewer takes it.
    Window,
}

/// What the overlay's page sends its Logic, in order, from the View worker.
pub type OverlayLogic = Arc<dyn Fn(Vec<ToLogic>) + Send + Sync>;

/// The host's overlays. Any thread.
pub trait WindowOverlays: Send + Sync + 'static {
    /// The window showing `appid`'s presentation; the main window for `None` or an lxapp with none.
    fn window_of(&self, appid: Option<&str>) -> Option<WindowId>;
    /// Put a transparent overlay over `cover` of `window` running the View page `module`, whose
    /// Logic is `logic`. It starts passing input through, without focus, and takes the window's
    /// environment (insets, keyboard, appearance, text scale, size) as a page does. `logic` is
    /// called from the View worker, never inside `open`.
    fn open(
        &self,
        window: WindowId,
        module: &'static str,
        cover: OverlayCover,
        logic: OverlayLogic,
    ) -> Result<Box<dyn OverlaySurface>, String>;
    /// Run `task` once, `delay` from now, on any thread but never inside this call.
    fn after(&self, delay: Duration, task: Task);
}

/// One open overlay; dropping it removes the surface and ends its page.
pub trait OverlaySurface: Send + Sync {
    /// A state write for the page, applied in order with [`Self::send`].
    fn write_state(&self, write: StateWrite);
    fn send(&self, message: ToView);
    fn set_input(&self, input: OverlayInput);
    /// The lxapp whose item the overlay shows from now on; its appearance is that lxapp's where
    /// the host can tell them apart.
    fn set_raised_by(&self, appid: &str) {
        let _ = appid;
    }
    /// The GPU page the overlay covers, for its glass to look at; `None` for a WebView page or
    /// nothing to cover, where glass is solid.
    fn set_beneath(&self, page: Option<i64>) {
        let _ = page;
    }
    /// Focused, the overlay takes key focus and the soft keyboard goes; unfocused, focus returns
    /// to what had it.
    fn set_focus(&self, focused: bool);
    /// An automation request as a GPU page answers it (`ViewHost::automation_request`, plus
    /// `{op: "screenshot"}`), answered once from any thread after the presented frame.
    fn automation(&self, request: serde_json::Value, reply: OverlayAutomationReply);
    /// A runtime environment push, as a page takes one (`{"kind": "contrast", …}`).
    fn update_environment(&self, update: serde_json::Value);
    /// Hide the overlay but keep its window, surface and page for the next [`Self::show`]: a
    /// new window costs the system a surface. False where the host cannot; it is dropped then.
    fn keep_hidden(&self) -> bool {
        false
    }
    /// Show an overlay [`Self::keep_hidden`] kept.
    fn show(&self) {}
}

/// Answers one overlay automation request.
pub type OverlayAutomationReply = Box<dyn FnOnce(Result<serde_json::Value, String>) + Send>;
