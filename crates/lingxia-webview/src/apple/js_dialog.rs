//! `alert`, `confirm` and `prompt` of a WKWebView, and the login a server asks for. The SDK's
//! `LingXiaWebDialog` draws them; this side owns the answers, since WebKit raises when one is missing or given twice.

use std::cell::{Cell, RefCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{msg_send, sel};
use objc2_foundation::{NSInteger, NSString};

use crate::js_dialog::login_server;

/// Numbered as `LingXiaWebDialog` reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DialogKind {
    Alert = 0,
    Confirm = 1,
    Prompt = 2,
    /// Its message is a [`LoginQuestion`]'s.
    Login = 3,
    /// Its message is the key of its sentence.
    SendAgain = 4,
}

/// Whether OK was pressed, the text a prompt held then (a login's user name), and a login's
/// password.
pub(super) type Answer = Box<dyn FnOnce(bool, Option<&NSString>, Option<&NSString>)>;

/// What a login says.
pub struct LoginQuestion {
    pub title: String,
    /// The keys of its sentences, one a line; the SDK has the words.
    pub message: String,
}

/// `host` asks in a view at `page`. WebKit tells its scheme and port, too, so a server that is not
/// the page's is named in full like any other.
pub fn login_question(scheme: &str, host: &str, port: isize, page: &str) -> LoginQuestion {
    let authority = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let server = login_server(host, &format!("{scheme}://{authority}:{port}"));
    let asks = if login_server(host, page).elsewhere {
        "lx_browser_ask_login_elsewhere"
    } else {
        "lx_browser_ask_login"
    };
    let message = if server.unprotected {
        format!("{asks}\nlx_browser_login_unprotected")
    } else {
        asks.to_string()
    };
    LoginQuestion {
        title: server.name,
        message,
    }
}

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

    pub(super) fn answer(
        &self,
        id: u64,
        accepted: bool,
        text: Option<&NSString>,
        password: Option<&NSString>,
    ) {
        let dialog = {
            let mut open = self.open.borrow_mut();
            open.iter()
                .position(|dialog| dialog.id == id)
                .map(|index| open.remove(index))
        };
        if let Some(dialog) = dialog {
            (dialog.answer)(accepted, text, password);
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
            (dialog.answer)(false, None, None);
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
    answer: impl Fn(bool, Option<&NSString>, Option<&NSString>) + 'static,
) -> Option<Box<dyn FnOnce()>> {
    let class = AnyClass::get(c"LingXiaWebDialog")?;
    let selector = sel!(showOver:kind:title:message:defaultText:answer:);
    if !class.metaclass().responds_to(selector) {
        return None;
    }
    let block = RcBlock::new(
        move |accepted: Bool, text: *mut NSString, password: *mut NSString| {
            let (text, password) = unsafe { (text.as_ref(), password.as_ref()) };
            answer(accepted.as_bool(), text, password);
        },
    );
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
    fn a_login_names_its_server_and_says_what_is_unusual() {
        let asked = |scheme: &str, host: &str, port, page: &str| {
            let question = login_question(scheme, host, port, page);
            (question.title, question.message)
        };
        let says = |title: &str, keys: &[&str]| (title.to_string(), keys.join("\n"));
        assert_eq!(
            asked("https", "bank.test", 443, "https://bank.test/a"),
            says("https://bank.test", &["lx_browser_ask_login"])
        );
        assert_eq!(
            asked("http", "img.test", 8080, "https://bank.test/a"),
            says(
                "http://img.test:8080",
                &[
                    "lx_browser_ask_login_elsewhere",
                    "lx_browser_login_unprotected"
                ]
            )
        );
        assert_eq!(
            asked("http", "::1", 81, "http://[::1]:81/"),
            says(
                "http://[::1]:81",
                &["lx_browser_ask_login", "lx_browser_login_unprotected"]
            )
        );
    }

    #[test]
    fn an_open_dialog_answers_once_whoever_ends_it() {
        let dialogs = OpenDialogs::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        let ask = |name: &'static str| {
            let answers = log.clone();
            let id = dialogs.open(Box::new(move |accepted, text, password| {
                let text = text.or(password).map(|text| text.to_string());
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
        dialogs.answer(pressed, true, Some(&NSString::from_str("typed")), None);
        let login = ask("login");
        dialogs.answer(login, true, None, Some(&NSString::from_str("secret")));
        let below = ask("below");
        ask("above");
        dialogs.dismiss_all();
        dialogs.answer(pressed, false, None, None);
        dialogs.answer(below, true, None, None);
        dialogs.dismiss_all();

        assert_eq!(
            *log.borrow(),
            [
                ("pressed", true, Some("typed".to_string())),
                ("login", true, Some("secret".to_string())),
                ("above", false, Some("off".to_string())),
                ("above", false, None),
                ("below", false, Some("off".to_string())),
                ("below", false, None),
            ]
        );
    }
}
