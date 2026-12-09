use crate::I18nKey;
use crate::i18n::{js_error, t_in};
use lxapp::{Channel, LxApp, register_app_handler, try_get, warn};
use rong::{
    Class, HostError, JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue,
    function::Optional, js_class, js_method,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Identifies one `pending.watch`/`onError` registration so an
/// unsubscribe handle clears only its own listener.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct UpdateSlotToken(u64);

struct UpdateListener {
    token: UpdateSlotToken,
    callback: JSFunc,
}

#[derive(Default)]
struct UpdateManagerState {
    manager: Option<JSObject>,
    lxappid: Option<String>,
    on_pending: Vec<UpdateListener>,
    on_error: Vec<UpdateListener>,
    next_token: u64,
    pending_ready: Option<JSObject>,
    handlers_registered: bool,
    /// The framework's own prompt is waiting or on screen.
    default_prompt: bool,
    /// Ends the framework's prompt when a `pending.watch` subscriber registers: that one asks.
    prompt_yield: Option<tokio::sync::oneshot::Sender<()>>,
    /// The version whose prompt the user answered; a periodic recheck does not ask again.
    prompted_version: Option<String>,
}

impl UpdateManagerState {
    /// The framework asks the user itself only while no `pending.watch` subscriber does: one prompt at
    /// a time, once per answered version. Returns what ends the prompt when a listener comes.
    fn begin_default_prompt(
        &mut self,
        version: &str,
    ) -> Option<tokio::sync::oneshot::Receiver<()>> {
        if !self.on_pending.is_empty()
            || self.default_prompt
            || self.prompted_version.as_deref() == Some(version)
        {
            return None;
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.default_prompt = true;
        self.prompt_yield = Some(tx);
        Some(rx)
    }

    /// A `pending.watch` subscriber registered: the framework's prompt, waiting or on screen, yields.
    fn yield_default_prompt(&mut self) {
        if let Some(prompt) = self.prompt_yield.take() {
            let _ = prompt.send(());
        }
    }

    /// The prompt settled; `answered` when the user chose, which ends asking about `version`.
    fn end_default_prompt(&mut self, version: &str, answered: bool) {
        self.default_prompt = false;
        self.prompt_yield = None;
        if answered {
            self.prompted_version = Some(version.to_string());
        }
    }
}

#[derive(Default)]
struct UpdateManagerRegistry {
    /// Shared so an unsubscribe handle can reach the slot without carrying a
    /// `JSContext` clone. Cloning a context bumps its lifecycle-owner count, and
    /// the handle lives *inside* that context — the pair would keep each other
    /// alive and the context would never shut down.
    state: Rc<RefCell<UpdateManagerState>>,
}

impl JSContextService for UpdateManagerRegistry {}

fn update_registry(ctx: &JSContext) -> &UpdateManagerRegistry {
    if ctx.get_service::<UpdateManagerRegistry>().is_none() {
        ctx.set_service(UpdateManagerRegistry::default());
    }
    ctx.get_service::<UpdateManagerRegistry>()
        .expect("update manager registry was inserted above")
}

/// Hands out the next slot token. Zero stays reserved for "no subscriber", so
/// a cleared slot never matches a live handle.
fn claim_slot_token(ctx: &JSContext) -> UpdateSlotToken {
    let mut token = UpdateSlotToken::default();
    with_update_state(ctx, |state| {
        state.next_token += 1;
        token = UpdateSlotToken(state.next_token);
    });
    token
}

fn with_update_state(ctx: &JSContext, update: impl FnOnce(&mut UpdateManagerState)) {
    let registry = update_registry(ctx);
    let mut state = registry.state.borrow_mut();
    update(&mut state);
}

fn read_update_state<R>(ctx: &JSContext, read: impl FnOnce(&UpdateManagerState) -> R) -> R {
    let registry = update_registry(ctx);
    let state = registry.state.borrow();
    read(&state)
}

fn callbacks_from_state(ctx: &JSContext) -> (Vec<JSFunc>, Vec<JSFunc>) {
    read_update_state(ctx, |state| {
        (
            state
                .on_pending
                .iter()
                .map(|listener| listener.callback.clone())
                .collect(),
            state
                .on_error
                .iter()
                .map(|listener| listener.callback.clone())
                .collect(),
        )
    })
}

fn pending_ready(ctx: &JSContext) -> Option<JSObject> {
    read_update_state(ctx, |state| state.pending_ready.clone())
}

fn same_update(held: &JSObject, next: &JSObject) -> bool {
    let key = |payload: &JSObject| {
        (
            payload.get::<_, String>("version").ok(),
            payload.get::<_, String>("channel").ok(),
        )
    };
    key(held) == key(next)
}

fn deliver_update_listeners(listeners: &[JSFunc], payload: &JSObject) {
    for callback in listeners {
        if callback.call::<_, ()>(None, (payload.clone(),)).is_err() {
            warn!("Update callback invocation failed");
        }
    }
}

// Register event handlers once per JSContext
fn ensure_update_handlers(ctx: &JSContext) -> JSResult<()> {
    let already_registered = read_update_state(ctx, |state| state.handlers_registered);

    if already_registered {
        return Ok(());
    }

    let ready_handler = JSFunc::new(ctx, |ctx: JSContext, payload: JSObject| -> JSResult<()> {
        // A periodic check re-announces the same download; `pending` changes only on a new one.
        let unchanged = pending_ready(&ctx).is_some_and(|held| same_update(&held, &payload));
        with_update_state(&ctx, |state| state.pending_ready = Some(payload.clone()));
        let (ready_cb, _) = callbacks_from_state(&ctx);
        if ready_cb.is_empty() {
            let version = payload.get::<_, String>("version").unwrap_or_default();
            offer_default_prompt(&ctx, &version);
        }
        if unchanged {
            return Ok(());
        }
        deliver_update_listeners(&ready_cb, &payload);
        Ok(())
    })?;
    register_app_handler(ctx, "UpdateReady", ready_handler)?;

    let error_handler = JSFunc::new(ctx, |ctx: JSContext, failure: JSObject| -> JSResult<()> {
        let (_, error_cb) = callbacks_from_state(&ctx);
        deliver_update_listeners(&error_cb, &failure);
        Ok(())
    })?;
    register_app_handler(ctx, "UpdateFailed", error_handler)?;

    with_update_state(ctx, |state| state.handlers_registered = true);

    Ok(())
}

/// Without a `pending.watch` subscriber once `App.onLaunch` settles, asks in the framework's words
/// whether to restart into the update.
fn offer_default_prompt(ctx: &JSContext, version: &str) {
    let Ok(lxapp) = LxApp::from_ctx(ctx) else {
        return;
    };
    if !lxapp.update_prompt_enabled() {
        return;
    }
    let mut yielded = None;
    with_update_state(ctx, |state| yielded = state.begin_default_prompt(version));
    let Some(yielded) = yielded else {
        return;
    };
    let ctx = ctx.clone();
    let version = version.to_string();
    ctx.clone().spawn_task(async move {
        // `onLaunch` is where an lxapp subscribes its own `pending.watch`.
        lxapp.wait_launch_settled().await;
        let mut answered = false;
        if read_update_state(&ctx, |state| state.on_pending.is_empty()) {
            let language = lxapp.content_language(&lxapp::display_language());
            let word = |key| t_in(key, &language);
            // A sender dropped without a listener is no reason to close the prompt.
            let yielded: crate::ui::OwnerEnd = Box::pin(async move {
                if yielded.await.is_err() {
                    std::future::pending::<()>().await;
                }
            });
            let restart = crate::ui::framework_confirm(
                ctx.clone(),
                word(I18nKey::LxappUpdateReadyTitle),
                word(I18nKey::LxappUpdateReadyMessage),
                word(I18nKey::LxappUpdateRestart),
                word(I18nKey::LxappUpdateLater),
                yielded,
            )
            .await;
            // A watcher that came while it showed now asks instead; this was no answer.
            let taken_over = read_update_state(&ctx, |state| !state.on_pending.is_empty());
            match restart {
                Ok(true) => {
                    answered = true;
                    if let Err(error) = lxapp.restart() {
                        warn!("Restarting into the update failed: {error}");
                    }
                }
                Ok(false) => answered = !taken_over,
                Err(_) => {
                    warn!("The update prompt could not be shown");
                }
            }
        }
        with_update_state(&ctx, |state| state.end_default_prompt(&version, answered));
    });
}

/// Callback-based update manager for this lxapp's bundle.
#[js_class(clone)]
pub(crate) struct JSUpdateManager {
    appid: String,
}

impl JSUpdateManager {
    pub fn new(appid: String) -> Self {
        Self { appid }
    }
}

#[js_class]
impl JSUpdateManager {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_NOT_SUPPORTED,
            "UpdateManager cannot be directly constructed",
        )
        .with_name("TypeError")
        .into())
    }

    /// Apply update by restarting the app
    #[js_method(rename = "applyUpdate")]
    fn apply_update(&self, ctx: JSContext) -> JSResult<()> {
        let target_appid = if !self.appid.is_empty() {
            self.appid.clone()
        } else {
            LxApp::from_ctx(&ctx)?.appid.clone()
        };
        if target_appid.is_empty() {
            return Err(HostError::new(
                rong::error::E_INTERNAL,
                "UpdateManager has no bound appid for applyUpdate",
            )
            .into());
        }

        let lxapp = match try_get(&target_appid) {
            Some(lxapp) => lxapp,
            None => {
                return Err(HostError::new(
                    rong::error::E_INTERNAL,
                    format!("LxApp '{}' not found for applyUpdate", target_appid),
                )
                .into());
            }
        };
        lxapp.restart().map_err(js_error)
    }

    /// Follows the pending update, starting with the current one (or null), and returns the
    /// unsubscribe fn.
    #[js_method(rename = "watchPending")]
    fn watch_pending(
        &self,
        ctx: JSContext,
        cb: JSFunc,
        options: Optional<JSValue>,
    ) -> JSResult<JSFunc> {
        let scope = ctx.clone();
        lxapp::lx::subscribe(&scope, options.0, move || {
            let token = claim_slot_token(&ctx);
            with_update_state(&ctx, |state| {
                state.on_pending.push(UpdateListener {
                    token,
                    callback: cb.clone(),
                });
                state.yield_default_prompt();
            });
            if cb.call::<_, ()>(None, (pending_value(&ctx),)).is_err() {
                warn!("Delivering the current pending update failed");
            }
            let slot = update_registry(&ctx).state.clone();
            JSFunc::new(&ctx, move || {
                let mut state = slot.borrow_mut();
                state.on_pending.retain(|listener| listener.token != token);
            })
        })
    }

    /// Subscribes to a failed update and returns the unsubscribe fn.
    #[js_method(rename = "onError")]
    fn on_error(&self, ctx: JSContext, cb: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
        let scope = ctx.clone();
        lxapp::lx::subscribe(&scope, options.0, move || {
            let token = claim_slot_token(&ctx);
            with_update_state(&ctx, |state| {
                state.on_error.push(UpdateListener {
                    token,
                    callback: cb.clone(),
                });
            });
            let slot = update_registry(&ctx).state.clone();
            JSFunc::new(&ctx, move || {
                let mut state = slot.borrow_mut();
                state.on_error.retain(|listener| listener.token != token);
            })
        })
    }
}

// Register Update-related JS bindings
pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    ctx.register_class::<JSUpdateManager>()?;
    update_registry(ctx);
    // Register host event handlers early so UpdateReady/UpdateFailed are not lost
    // before app logic subscribes.
    ensure_update_handlers(ctx)?;

    register_update_property(ctx)?;
    register_update_api(ctx)
}

/// Return the callback-based update manager for this lxapp's bundle. This is
/// available to every lxapp and is distinct from the Control-app-only
/// `lx.control.update.check()`, which updates the native host app.
fn get_update_manager(ctx: JSContext) -> JSResult<JSObject> {
    ensure_update_handlers(&ctx)?;

    let current_appid = LxApp::from_ctx(&ctx)?.appid.clone();

    let existing = read_update_state(&ctx, |state| {
        if state.lxappid.as_deref() == Some(current_appid.as_str()) {
            state.manager.clone()
        } else {
            None
        }
    });
    if let Some(manager) = existing {
        return Ok(manager);
    }

    let class = Class::lookup::<JSUpdateManager>(&ctx)?;
    let instance = class.instance(JSUpdateManager::new(current_appid.clone()));
    with_update_state(&ctx, |state| {
        state.lxappid = Some(current_appid);
        state.manager = Some(instance.clone());
        // Drop callbacks/pending payload from any previous app binding. The
        // tokens go with them, so a handle from the old binding cannot match
        // and clear a subscriber the new one installs.
        state.on_pending.clear();
        state.on_error.clear();
        state.pending_ready = None;
    });
    Ok(instance)
}

fn update_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &crate::namespace::app(ctx)?, "update")
}

/// `lx.app.update.pending` — the downloaded update waiting for `apply()`.
fn pending_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let ns = JSObject::new(ctx);
    ns.set("get", JSFunc::new(ctx, get_pending)?.name("get")?)?;
    ns.set("watch", JSFunc::new(ctx, watch_pending)?.name("watch")?)?;
    Ok(ns)
}

fn pending_value(ctx: &JSContext) -> JSValue {
    pending_ready(ctx)
        .map(|payload| payload.into_js_value())
        .unwrap_or_else(|| JSValue::null(ctx))
}

rong::js_api! {
    fn register_update_property(ctx) {
        namespace LxAppApi = crate::namespace::app(ctx)?;
        const update: "LxAppUpdateApi" = update_namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_update_api(ctx) {
        namespace LxAppUpdateApi = update_namespace(ctx)?;
        fn apply(ts_return = "void") = apply_update;
        const pending: "Live<AppUpdateInfo | null>" = pending_namespace(ctx)?;
        fn onError(
            ts_params = "callback: (failure: LxFailure<LxErrorCode, AppUpdateInfo>) => unknown, options?: SignalOptions",
            ts_return = "() => void"
        ) = on_error;
    }
}

/// Restarts this lxapp on the update `pending` holds.
fn apply_update(ctx: JSContext) -> JSResult<()> {
    let manager = get_update_manager(ctx.clone())?;
    manager.borrow::<JSUpdateManager>()?.apply_update(ctx)
}

/// The downloaded update waiting for `apply()`, or null when there is none.
fn get_pending(ctx: JSContext) -> JSResult<JSValue> {
    get_update_manager(ctx.clone())?;
    Ok(pending_value(&ctx))
}

/// Follow the pending update, starting with the current one (null when none); the
/// callback runs again when a newer bundle finishes downloading. Without a watcher once
/// `onLaunch` settles, LingXia asks the user whether to restart, once per version, unless
/// lxapp.json sets `update.prompt: false`; a watcher subscribed while that question waits
/// or shows replaces it. Returns the unsubscribe fn.
fn watch_pending(ctx: JSContext, callback: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.app.update.pending.watch", callback)?;
    let manager = get_update_manager(ctx.clone())?;
    manager
        .borrow::<JSUpdateManager>()?
        .watch_pending(ctx, callback, options)
}

/// Calls `callback` with an `LxFailure` each time downloading or checking an update fails from
/// now on; its `data` names the update. Returns the unsubscribe fn.
fn on_error(ctx: JSContext, callback: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.app.update.onError", callback)?;
    let manager = get_update_manager(ctx.clone())?;
    manager
        .borrow::<JSUpdateManager>()?
        .on_error(ctx, callback, options)
}

/// Ensure the target app is installed at least once (first-launch preparation).
pub async fn ensure_first_install(
    current_lxapp: &Arc<LxApp>,
    target_appid: &str,
    release_type: Channel,
) -> JSResult<()> {
    lxapp::ensure_first_install(current_lxapp, target_appid, release_type)
        .await
        .map_err(js_error)
}

#[cfg(test)]
mod tests {
    use super::{
        UpdateListener, UpdateManagerState, UpdateSlotToken, read_update_state, with_update_state,
    };
    use rong::{JSEngine, JSFunc, RongJS};

    #[test]
    fn a_pending_watcher_suppresses_the_framework_prompt() {
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        let mut state = UpdateManagerState::default();
        state.on_pending.push(UpdateListener {
            token: UpdateSlotToken(1),
            callback: JSFunc::new(&ctx, || ()).unwrap(),
        });
        assert!(
            state.begin_default_prompt("1.1.0").is_none(),
            "the lxapp's own pending.watch asks instead"
        );
    }

    #[test]
    fn the_framework_asks_once_at_a_time_and_once_per_answered_version() {
        let mut state = UpdateManagerState::default();
        assert!(
            state.begin_default_prompt("1.1.0").is_some(),
            "nothing listens: the framework asks"
        );
        assert!(
            state.begin_default_prompt("1.2.0").is_none(),
            "one prompt at a time"
        );
        // Not shown (no page, no feedback layer): the next recheck asks again.
        state.end_default_prompt("1.1.0", false);
        assert!(state.begin_default_prompt("1.1.0").is_some());
        state.end_default_prompt("1.1.0", true);
        assert!(
            state.begin_default_prompt("1.1.0").is_none(),
            "an answered version is not asked again"
        );
        assert!(state.begin_default_prompt("1.2.0").is_some());
    }

    #[test]
    fn a_listener_registered_while_the_prompt_waits_or_shows_ends_it() {
        let mut state = UpdateManagerState::default();
        let mut yielded = state.begin_default_prompt("1.1.0").unwrap();
        assert!(yielded.try_recv().is_err(), "nothing ended it yet");
        state.yield_default_prompt();
        assert!(
            yielded.try_recv().is_ok(),
            "the listener's registration ends it"
        );
        // A taken-over prompt is no answer: a later version or a recheck may still ask.
        state.end_default_prompt("1.1.0", false);
        assert!(!state.default_prompt);
        assert!(state.prompted_version.is_none());
    }

    #[test]
    fn no_prompt_starts_where_no_lxapp_runs() {
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        super::offer_default_prompt(&ctx, "1.1.0");
        assert!(
            !read_update_state(&ctx, |state| state.default_prompt),
            "a prompt that cannot start must not block the next one"
        );
    }

    #[test]
    fn update_state_does_not_cross_contexts() {
        let runtime = RongJS::runtime();
        let first = runtime.context();
        with_update_state(&first, |state| state.handlers_registered = true);
        assert!(read_update_state(&first, |state| state.handlers_registered));
        drop(first);

        let second = runtime.context();
        assert!(!read_update_state(&second, |state| state.handlers_registered));
    }
}
