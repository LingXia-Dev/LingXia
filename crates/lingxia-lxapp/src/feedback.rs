//! `lx.ui.toast` and its dialogs as the window feedback layer takes them. The host registers the
//! layer; Logic shows every toast, dialog and action sheet on it.
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::oneshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackTone {
    Neutral,
    Success,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackPosition {
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FeedbackToast {
    pub title: String,
    pub tone: FeedbackTone,
    pub loading: bool,
    /// Blocks taps on the page while it shows; never takes focus.
    pub modal: bool,
    pub position: FeedbackPosition,
    /// `None` stays until hidden or replaced.
    pub duration: Option<Duration>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FeedbackDialog {
    /// One button; every way out answers [`FeedbackAnswer::Confirmed`].
    Alert {
        title: String,
        message: String,
        confirm: Option<String>,
        destructive: bool,
    },
    Confirm {
        title: String,
        message: String,
        confirm: Option<String>,
        cancel: Option<String>,
        destructive: bool,
    },
    Sheet {
        items: Vec<String>,
        destructive: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAnswer {
    Confirmed,
    Cancelled,
    Chose(usize),
}

/// The window feedback layer. `appid` is the calling lxapp: the layer presents over its window.
pub trait FeedbackLayer: Send + Sync {
    /// Replaces the toast showing over `appid`'s window.
    fn toast(&self, appid: &str, toast: FeedbackToast) -> Result<(), String>;
    /// Hides `appid`'s toast.
    fn hide_toast(&self, appid: &str);
    /// Queues a dialog; its default words are in `language`, the lxapp's page language. The
    /// receiver settles when it is answered, dismissed or its window closes.
    fn dialog(
        &self,
        appid: &str,
        language: &str,
        dialog: FeedbackDialog,
    ) -> Result<oneshot::Receiver<FeedbackAnswer>, String>;
    /// Settles `appid`'s dialogs, shown or queued, as dismissed.
    fn dismiss(&self, appid: &str);
    /// `appid` closed: its toast and dialogs go.
    fn forget(&self, appid: &str);
    /// `appid` shows another page: a dialog open over it looks at that one.
    fn page_shown(&self, appid: &str) {
        let _ = appid;
    }
    /// The product's contrast preference changed; every open layer takes it.
    fn contrast_changed(&self);
    fn theme_changed(&self) {}
    /// Open the layer over `appid`'s window hidden, so its first item shows without the cost of
    /// opening it.
    fn prewarm(&self, appid: &str) {
        let _ = appid;
    }
    /// The layer over `appid`'s window, automated as a GPU page is; `None` while none is open.
    #[cfg(feature = "automation")]
    fn automation(
        &self,
        appid: &str,
    ) -> Option<std::sync::Arc<dyn crate::automation::gpu::GpuPageAutomation>> {
        let _ = appid;
        None
    }
    /// Snapshot of the window feedback layer's model state (`toast`, `dialog`, `blocksInput`, `focused`).
    fn state(&self, appid: &str) -> serde_json::Value {
        let _ = appid;
        serde_json::json!({
            "toast": serde_json::Value::Null,
            "dialog": serde_json::Value::Null,
            "blocksInput": false,
            "focused": false,
        })
    }
}

static LAYER_IMPL: OnceLock<Box<dyn FeedbackLayer>> = OnceLock::new();

/// Register the process's feedback layer; later registrations are ignored.
pub fn register_feedback_layer(layer: Box<dyn FeedbackLayer>) {
    let _ = LAYER_IMPL.set(layer);
}

pub fn feedback_layer() -> Option<&'static dyn FeedbackLayer> {
    LAYER_IMPL.get().map(|layer| layer.as_ref())
}
