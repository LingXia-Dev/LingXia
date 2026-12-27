use crate::i18n::{js_internal_error, js_invalid_parameter_error, js_service_unavailable_error};
use lxapp::LxApp;
use lxapp::dialogs::{DialogDecision, ModalShown};
use rong::{FromJSObject, JSContext, JSObject, JSResult, JSValue, RongJSError, function::Optional};
use std::sync::Arc;

/// `lx.ui.alert` / `lx.ui.confirm` options, after the title.
#[derive(Default, FromJSObject)]
#[ts_skip]
struct JSDialogOptions {
    message: Option<String>,
    tone: Option<String>,
    #[js_name = "confirmText"]
    confirm_text: Option<String>,
    #[js_name = "cancelText"]
    cancel_text: Option<String>,
    signal: Option<JSObject>,
}

struct JSModalOptions {
    title: Option<String>,
    content: Option<String>,
    show_cancel: Option<bool>,
    cancel_text: Option<String>,
    confirm_text: Option<String>,
    /// The confirm button is a destructive choice.
    destructive: bool,
}

/// The modal to show, and the `signal` that dismisses it.
fn dialog_options(
    title: String,
    options: Option<JSValue>,
    show_cancel: bool,
) -> JSResult<(JSModalOptions, Option<JSObject>)> {
    let options = match options.filter(|value| !value.is_undefined()) {
        Some(value) => value
            .to_rust::<JSDialogOptions>()
            .map_err(|error| error.at_argument(2))?,
        None => JSDialogOptions::default(),
    };
    // An empty title draws a dialog with no accessible name, which the View layer refuses.
    if title.trim().is_empty() {
        return Err(js_invalid_parameter_error(
            "a dialog needs a non-empty title",
        ));
    }
    crate::task_object::validate_abort_signal(options.signal.as_ref())?;
    let destructive = super::destructive(options.tone.as_deref())?;
    let modal = JSModalOptions {
        title: Some(title),
        content: options.message,
        show_cancel: Some(show_cancel),
        cancel_text: options.cancel_text.filter(|_| show_cancel),
        confirm_text: options.confirm_text,
        destructive,
    };
    Ok((modal, options.signal))
}

/// Resolves true when the user confirmed, false when they dismissed or
/// canceled. Rejects when presentation fails, and `E_ABORT` when `signal` aborts.
async fn show_modal(
    ctx: JSContext,
    (options, signal): (JSModalOptions, Option<JSObject>),
) -> JSResult<bool> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    crate::task_object::abortable(&ctx, signal.clone(), async {
        super::ensure_may_show(&lxapp, "modal")?.await
    })
    .await?;
    let owner = super::owner_end(&lxapp);
    show_modal_until(ctx, (options, signal), owner).await
}

/// [`show_modal`] that ends with `owner`.
async fn show_modal_until(
    ctx: JSContext,
    (options, signal): (JSModalOptions, Option<JSObject>),
    owner: Option<super::OwnerEnd>,
) -> JSResult<bool> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let work = async {
        match watched_modal(&lxapp.appid, &options) {
            DialogDecision::Present => present_modal(&lxapp, options).await,
            DialogDecision::Draw(id) => {
                let result = present_modal(&lxapp, options).await;
                if let Some(hook) = lxapp::dialogs::dialog_hook() {
                    hook.modal_closed(&lxapp.appid, id, result.as_ref().ok().copied());
                }
                result
            }
            DialogDecision::Answer(confirm) => Ok(confirm),
            DialogDecision::Refuse(message) => Err(js_service_unavailable_error(message)),
        }
    };
    super::dismissable(&ctx, signal, owner, work, || {
        super::dismiss_dialog(lxapp.clone())
    })
    .await
}

/// A test run watching the app records the modal, or answers it instead
/// of the user once its spec queued answers.
fn watched_modal(appid: &str, options: &JSModalOptions) -> DialogDecision<bool> {
    let Some(hook) = lxapp::dialogs::dialog_hook() else {
        return DialogDecision::Present;
    };
    let show_cancel = options.show_cancel.unwrap_or(true);
    hook.modal(
        appid,
        &ModalShown {
            title: options.title.clone().unwrap_or_default(),
            content: options.content.clone().unwrap_or_default(),
            confirm_text: options.confirm_text.clone(),
            cancel_text: options.cancel_text.clone().filter(|_| show_cancel),
            show_cancel,
        },
    )
}

/// Acknowledgement-only dialog. Resolves when the user dismisses it. Given a caught failure, its
/// words (what the View's `errorText` says) are the title, and a cancel shows no dialog.
/// Back or Escape dismisses it; a tap outside does not.
/// A dialog asked for while another shows waits for it.
///
/// @example
/// ```ts
/// try {
///   await lx.clipboard.writeText('https://example.com');
/// } catch (e) {
///   await lx.ui.alert(e, { fallback: "Couldn't copy the link" });
/// }
/// ```
/// @throws {E_INVALID_ARG} A missing or empty title.
/// @throws {E_ABORT} `signal` aborted; the dialog is closed.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_INVALID_STATE} No dialog can show now. If the app never opens or closes first, `reason` is `'appClosed'`.
async fn alert(ctx: JSContext, subject: JSValue, options: Optional<JSValue>) -> JSResult<()> {
    let title = match dialog_title(&ctx, subject, options.0.as_ref())? {
        Some(title) => title,
        None => return Ok(()),
    };
    show_modal(ctx, dialog_options(title, options.0, false)?).await?;
    Ok(())
}

/// The title: a string as given, a failure's `errorText` words, or `None` for a cancel. A
/// failure's `fallback` is read by hand: it belongs to the error form alone.
fn dialog_title(
    ctx: &JSContext,
    subject: JSValue,
    options: Option<&JSValue>,
) -> JSResult<Option<String>> {
    if subject.is_string() {
        return subject.to_rust::<String>().map(Some);
    }
    if subject.is_undefined() || subject.is_null() {
        return Err(
            js_invalid_parameter_error("a dialog needs a title or an error").at_argument(1),
        );
    }
    let fallback = options
        .and_then(|value| value.clone().into_object())
        .map(|object| object.get_opt::<_, String>("fallback"))
        .transpose()
        .map_err(|error| error.at_argument(2))?
        .flatten();
    crate::lxapp::error_words(ctx, subject, fallback)
}

/// Ask a yes/no question. Dismissal resolves false; presentation failure rejects.
/// Cancel, Back or Escape dismiss it; a tap outside does not.
/// A dialog asked for while another shows waits for it.
///
/// @example
/// ```ts
/// if (await lx.ui.confirm('Delete the note?', { tone: 'danger', confirmText: 'Delete' })) {
///   await remove(note);
/// }
/// ```
/// @throws {E_INVALID_ARG} A missing or empty `title`.
/// @throws {E_ABORT} `signal` aborted; the dialog is closed.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_INVALID_STATE} No dialog can show now. If the app never opens or closes first, `reason` is `'appClosed'`.
async fn confirm(ctx: JSContext, title: JSValue, options: Optional<JSValue>) -> JSResult<bool> {
    if !title.is_string() {
        return Err(js_invalid_parameter_error("confirm needs a title").at_argument(1));
    }
    let title = title.to_rust::<String>()?;
    show_modal(ctx, dialog_options(title, options.0, true)?).await
}

/// A confirm the framework asks on its own, through the same path as `lx.ui.confirm`. When
/// `yielded` ends first, the dialog closes (or never shows) and the call settles `false`. It is
/// about the lxapp itself: it ends with the lxapp's own page, not with a plugin page in front, and a
/// closed one never asks, not even while it serves a plugin page.
pub(crate) async fn framework_confirm(
    ctx: JSContext,
    title: String,
    message: String,
    confirm_text: String,
    cancel_text: String,
    yielded: super::OwnerEnd,
) -> JSResult<bool> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    if !lxapp.is_opened() {
        return Err(super::app_closed("framework dialog"));
    }
    let owner: super::OwnerEnd = match lxapp.current_page() {
        Ok(page) => Box::pin(async move {
            futures::future::select(Box::pin(page.unloaded()), yielded).await;
        }),
        Err(_) => yielded,
    };
    let options = JSModalOptions {
        title: Some(title),
        content: Some(message),
        show_cancel: Some(true),
        cancel_text: Some(cancel_text),
        confirm_text: Some(confirm_text),
        destructive: false,
    };
    show_modal_until(ctx, (options, None), Some(owner)).await
}

/// Resolves true when the user confirmed.
async fn present_modal(lxapp: &Arc<LxApp>, options: JSModalOptions) -> Result<bool, RongJSError> {
    let language = lxapp.content_language(&lxapp::display_language());
    present_modal_layer(super::feedback_layer()?, &lxapp.appid, &language, options).await
}

/// The window feedback layer: default words in `language`, the lxapp's page language.
async fn present_modal_layer(
    layer: &dyn lxapp::feedback::FeedbackLayer,
    appid: &str,
    language: &str,
    options: JSModalOptions,
) -> Result<bool, RongJSError> {
    use lxapp::feedback::{FeedbackAnswer, FeedbackDialog};
    let title = options.title.unwrap_or_default();
    let message = options.content.unwrap_or_default();
    let destructive = options.destructive;
    let dialog = if options.show_cancel.unwrap_or(true) {
        FeedbackDialog::Confirm {
            title,
            message,
            confirm: options.confirm_text,
            cancel: options.cancel_text,
            destructive,
        }
    } else {
        FeedbackDialog::Alert {
            title,
            message,
            confirm: options.confirm_text,
            destructive,
        }
    };
    let answer = layer
        .dialog(appid, language, dialog)
        .map_err(|e| {
            crate::i18n::js_error(lingxia_error::Error::invalid_state(format!(
                "modal failed: {e}"
            )))
        })?
        .await
        .map_err(|_| js_internal_error("the feedback layer dropped the modal"))?;
    Ok(answer == FeedbackAnswer::Confirmed)
}

/// Initialize modal functions
pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace UiApi = super::ui_namespace(ctx)?;
        fn alert(
            ts_params = "title: string, options?: AlertOptions",
            ts_return = "Promise<void>"
        ) = alert;
        fn confirm(
            ts_params = "title: string, options?: ConfirmOptions",
            ts_return = "Promise<boolean>"
        ) = confirm;
    }
}

#[cfg(test)]
mod layer_tests {
    use super::{JSModalOptions, present_modal_layer};
    use crate::ui::test_layer::FakeLayer;
    use lxapp::feedback::{FeedbackAnswer, FeedbackDialog};

    fn options(show_cancel: bool, danger: bool) -> JSModalOptions {
        JSModalOptions {
            title: Some("Delete?".into()),
            content: Some("It cannot be undone.".into()),
            show_cancel: Some(show_cancel),
            cancel_text: None,
            confirm_text: Some("Delete".into()),
            destructive: danger,
        }
    }

    #[test]
    fn a_confirm_goes_to_the_layer_in_the_page_language_and_resolves_its_answer() {
        for (answer, confirmed) in [
            (FeedbackAnswer::Confirmed, true),
            (FeedbackAnswer::Cancelled, false),
        ] {
            let layer = FakeLayer::answering(answer);
            let result = futures::executor::block_on(present_modal_layer(
                &layer,
                "app",
                "zh-CN",
                options(true, true),
            ));
            assert_eq!(result.unwrap(), confirmed);
            assert_eq!(
                layer.dialogs.lock().unwrap().as_slice(),
                [(
                    "app".to_string(),
                    "zh-CN".to_string(),
                    FeedbackDialog::Confirm {
                        title: "Delete?".into(),
                        message: "It cannot be undone.".into(),
                        confirm: Some("Delete".into()),
                        cancel: None,
                        destructive: true,
                    }
                )]
            );
        }
    }

    #[test]
    fn a_modal_without_cancel_is_an_alert() {
        let layer = FakeLayer::answering(FeedbackAnswer::Confirmed);
        let result = futures::executor::block_on(present_modal_layer(
            &layer,
            "app",
            "en-US",
            options(false, false),
        ));
        assert!(result.unwrap());
        assert!(matches!(
            layer.dialogs.lock().unwrap()[0].2,
            FeedbackDialog::Alert {
                destructive: false,
                ..
            }
        ));
    }
}

#[cfg(test)]
mod dialog_title_tests {
    use super::dialog_title;
    use rong::{JSEngine, Source};

    fn title(subject: &str, options: Option<&str>) -> rong::JSResult<Option<String>> {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        let subject = ctx.eval(Source::from_bytes(subject)).unwrap();
        let options = options.map(|js| ctx.eval(Source::from_bytes(js)).unwrap());
        dialog_title(&ctx, subject, options.as_ref())
    }

    #[test]
    fn an_alert_takes_its_title_from_a_string_or_a_failure_and_shows_nothing_for_a_cancel() {
        assert_eq!(title("'Saved'", None).unwrap().as_deref(), Some("Saved"));
        assert_eq!(
            title(
                "Object.assign(new Error('stop'), { code: 'E_ABORT' })",
                None
            )
            .unwrap(),
            None
        );
        assert_eq!(
            title("new Error('boom')", Some("({ fallback: 'Not saved' })"))
                .unwrap()
                .as_deref(),
            Some("Not saved")
        );
        assert!(title("undefined", None).is_err());
    }
}
