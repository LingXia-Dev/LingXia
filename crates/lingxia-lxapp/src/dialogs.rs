//! A test run's view of the dialogs an lxapp's Logic opens.
//!
//! `lx.ui.toast` reports each toast it presented; `lx.ui.alert` /
//! `confirm` and `lx.ui.actionSheet` ask before presenting and
//! report how a drawn one closed. With no hook registered, or a hook that is
//! not watching the app, every dialog is presented as usual; a watching test
//! run either records a drawn dialog or, once its spec queued answers,
//! answers it instead of the user.

use std::sync::OnceLock;

/// A toast the host accepted for presentation.
#[derive(Debug, Clone, PartialEq)]
pub struct ToastShown {
    pub message: String,
    /// `default` / `success` / `danger`, as the app passed it.
    pub tone: String,
    pub loading: bool,
    pub modal: bool,
    pub duration_ms: f64,
}

/// A modal about to be presented.
#[derive(Debug, Clone, PartialEq)]
pub struct ModalShown {
    pub title: String,
    pub content: String,
    /// Only the texts the app set: the defaults are localized.
    pub confirm_text: Option<String>,
    /// `None` without a cancel button, or when the app left the default.
    pub cancel_text: Option<String>,
    pub show_cancel: bool,
}

/// An `lx.ui.actionSheet` about to be presented.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionSheetShown {
    /// Item labels, in order.
    pub items: Vec<String>,
}

/// What happens to a dialog that asks.
#[derive(Debug, Clone, PartialEq)]
pub enum DialogDecision<T> {
    /// Nobody watches: present it.
    Present,
    /// Present it, then report how it closed with this id.
    Draw(u64),
    /// Answered without presenting it.
    Answer(T),
    /// Watched but not answered: the call rejects with this message.
    Refuse(String),
}

pub trait DialogHook: Send + Sync {
    fn toast(&self, appid: &str, toast: &ToastShown);
    /// `Answer(true)` confirms.
    fn modal(&self, appid: &str, modal: &ModalShown) -> DialogDecision<bool>;
    /// A modal presented after `Draw(id)` closed: `Some(confirm)`, or `None`
    /// when presenting it failed.
    fn modal_closed(&self, appid: &str, id: u64, confirm: Option<bool>);
    /// `Answer(Some(index))` picks an item, `Answer(None)` cancels.
    fn action_sheet(&self, appid: &str, sheet: &ActionSheetShown) -> DialogDecision<Option<usize>>;
    /// A sheet presented after `Draw(id)` closed: `Some(selection)`, or
    /// `None` when presenting it failed.
    fn action_sheet_closed(&self, appid: &str, id: u64, selection: Option<Option<usize>>);
}

static HOOK: OnceLock<Box<dyn DialogHook>> = OnceLock::new();

/// Register the process's dialog hook; later registrations are ignored.
pub fn register_dialog_hook(hook: Box<dyn DialogHook>) {
    let _ = HOOK.set(hook);
}

pub fn dialog_hook() -> Option<&'static dyn DialogHook> {
    HOOK.get().map(|hook| hook.as_ref())
}
