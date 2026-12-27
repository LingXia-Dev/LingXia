//! `alert`, `confirm` and `prompt` of a WKWebView. The SDK's `LingXiaWebDialog` draws them;
//! this side owns the answers, since WebKit raises when one is missing or given twice.

use std::cell::{Cell, RefCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{msg_send, sel};
use objc2_foundation::{NSInteger, NSString};

/// Numbered as `LingXiaWebDialog` reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DialogKind {
    Alert = 0,
    Confirm = 1,
    Prompt = 2,
}

/// Whether OK was pressed, and the text a prompt held then.
pub(super) type Answer = Box<dyn FnOnce(bool, Option<&NSString>)>;

struct OpenDialog {
    id: u64,
    answer: Answer,
    dismiss: Option<Box<dyn FnOnce()>>,
}

/// The dialogs one view has open: one a page, more when frames of other sites ask too.
#[derive(Default)]
pub(super) struct OpenDialogs {
    open: RefCell<Vec<OpenDialog>>,
    last_id: Cell<u64>,
}

impl OpenDialogs {
    pub(super) fn open(&self, answer: Answer) -> u64 {
        let id = self.last_id.get() + 1;
        self.last_id.set(id);
        self.open.borrow_mut().push(OpenDialog {
            id,
            answer,
            dismiss: None,
        });
        id
    }

    /// `dismiss` takes the dialog off the screen. Dropped when it was answered meanwhile.
    pub(super) fn shown(&self, id: u64, dismiss: Box<dyn FnOnce()>) {
        if let Some(dialog) = self.open.borrow_mut().iter_mut().find(|d| d.id == id) {
            dialog.dismiss = Some(dismiss);
        }
    }

    pub(super) fn answer(&self, id: u64, accepted: bool, text: Option<&NSString>) {
        let dialog = {
            let mut open = self.open.borrow_mut();
            open.iter()
                .position(|dialog| dialog.id == id)
                .map(|index| open.remove(index))
        };
        if let Some(dialog) = dialog {
            (dialog.answer)(accepted, text);
        }
    }

    /// Takes every open dialog off the screen and answers it as Cancel, the newest first: on iOS
    /// it lies over the others.
    pub(super) fn dismiss_all(&self) {
        let open = std::mem::take(&mut *self.open.borrow_mut());
        for dialog in open.into_iter().rev() {
            if let Some(dismiss) = dialog.dismiss {
                dismiss();
            }
            (dialog.answer)(false, None);
        }
    }
}

/// Puts a dialog on the screen `webview` is on. `None` when it is on none, or the host has no
/// `LingXiaWebDialog`. `answer` may run more than once, or before this returns.
///
/// # Safety
/// `webview` is a live WKWebView and `default_text` an `NSString` or null; main thread.
pub(super) unsafe fn show(
    webview: *mut AnyObject,
    kind: DialogKind,
    title: &str,
    message: &NSString,
    default_text: *mut AnyObject,
    answer: impl Fn(bool, Option<&NSString>) + 'static,
) -> Option<Box<dyn FnOnce()>> {
    let class = AnyClass::get(c"LingXiaWebDialog")?;
    let selector = sel!(showOver:kind:title:message:defaultText:answer:);
    if !class.metaclass().responds_to(selector) {
        return None;
    }
    let block = RcBlock::new(move |accepted: Bool, text: *mut NSString| {
        answer(accepted.as_bool(), unsafe { text.as_ref() });
    });
    let title = NSString::from_str(title);
    let dialog: Option<Retained<AnyObject>> = unsafe {
        msg_send![
            class,
            showOver: webview,
            kind: kind as NSInteger,
            title: &*title,
            message: message,
            defaultText: default_text,
            answer: &*block
        ]
    };
    let dialog = dialog?;
    Some(Box::new(move || unsafe {
        let _: () = msg_send![&*dialog, dismiss];
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn an_open_dialog_answers_once_whoever_ends_it() {
        let dialogs = OpenDialogs::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        let ask = |name: &'static str| {
            let answers = log.clone();
            let id = dialogs.open(Box::new(move |accepted, text| {
                let text = text.map(|text| text.to_string());
                answers.borrow_mut().push((name, accepted, text));
            }));
            let removed = log.clone();
            dialogs.shown(
                id,
                Box::new(move || removed.borrow_mut().push((name, false, Some("off".into())))),
            );
            id
        };

        let pressed = ask("pressed");
        dialogs.answer(pressed, true, Some(&NSString::from_str("typed")));
        let below = ask("below");
        ask("above");
        dialogs.dismiss_all();
        dialogs.answer(pressed, false, None);
        dialogs.answer(below, true, None);
        dialogs.dismiss_all();

        assert_eq!(
            *log.borrow(),
            [
                ("pressed", true, Some("typed".to_string())),
                ("above", false, Some("off".to_string())),
                ("above", false, None),
                ("below", false, Some("off".to_string())),
                ("below", false, None),
            ]
        );
    }
}
