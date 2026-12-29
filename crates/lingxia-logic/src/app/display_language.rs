use crate::authorization::{self, LogicRoute};
use crate::i18n::{js_error, js_invalid_parameter_error};
use lxapp::lx::LxPluginScope;
use lxapp::{
    DISPLAY_LANGUAGE_CHANGE_EVENT, DISPLAY_LANGUAGE_STATE_CHANGE_EVENT, register_app_handler,
};
use rong::{FromJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, function::Optional};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(FromJSObject)]
#[ts_skip]
struct EffectiveEvent {
    revision: u64,
    effective: String,
}

#[derive(FromJSObject)]
#[ts_skip]
struct IncomingState {
    preference: String,
}

#[derive(FromJSObject)]
#[ts_skip]
struct StateEvent {
    revision: u64,
    state: IncomingState,
}

/// `lx.app.language` — the language this lxapp renders in: the product's, narrowed to the
/// `languages` its lxapp.json lists. Every context gets it.
pub(super) fn init_app(ctx: &JSContext, app: &JSObject) -> JSResult<()> {
    let namespace = JSObject::new(ctx);
    namespace.set("get", JSFunc::new(ctx, get)?.name("get")?)?;
    namespace.set("watch", JSFunc::new(ctx, watch)?.name("watch")?)?;
    app.set("language", namespace)?;
    Ok(())
}

pub(crate) fn init_preferences(
    ctx: &JSContext,
    preferences: &JSObject,
    plugin: Option<&LxPluginScope>,
) -> JSResult<()> {
    let namespace = JSObject::new(ctx);
    let get_scope = plugin.cloned();
    let get = JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<String> {
        authorization::require_scoped(
            &ctx,
            LogicRoute::AppDisplayLanguagePreferenceGet,
            get_scope.as_ref(),
        )?;
        Ok(lxapp::display_language_state().preference.to_string())
    })?;
    let set_scope = plugin.cloned();
    let set = JSFunc::new(ctx, move |ctx: JSContext, preference: JSValue| {
        set_preference(ctx, preference, set_scope.clone())
    })?;
    let watch_scope = plugin.cloned();
    let watch = JSFunc::new(
        ctx,
        move |ctx: JSContext, callback: JSValue, options: Optional<JSValue>| {
            watch_preference(ctx, callback, options, watch_scope.as_ref())
        },
    )?;
    namespace.set("get", get.name("get")?)?;
    namespace.set("set", set.name("set")?)?;
    namespace.set("watch", watch.name("watch")?)?;
    preferences.set("language", namespace)?;
    Ok(())
}

fn get(ctx: JSContext) -> JSResult<String> {
    Ok(lxapp::LxApp::from_ctx(&ctx)?.content_language(&lxapp::display_language()))
}

/// Follow the language this lxapp renders in, starting with the current value; the callback runs
/// only when the narrowed language changes. Returns an unsubscribe.
///
/// Logic needs this for the strings it hands to native chrome — modal and action-sheet text —
/// which nothing re-renders on its behalf.
fn watch(ctx: JSContext, callback: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.app.language.watch", callback)?;
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let app = lxapp::LxApp::from_ctx(&ctx)?;
        let last_revision = Rc::new(Cell::new(0));
        let last: Rc<RefCell<Option<String>>> = Rc::default();
        let deliver = {
            let last = last.clone();
            let callback = callback.clone();
            move |effective: &str| {
                let language = app.content_language(effective);
                if last.borrow().as_deref() == Some(language.as_str()) {
                    return;
                }
                *last.borrow_mut() = Some(language.clone());
                let _ = callback.call::<_, ()>(None, (language,));
            }
        };
        let event_revision = last_revision.clone();
        let event_deliver = deliver.clone();
        let handler = JSFunc::new(&ctx, move |event: EffectiveEvent| {
            if event.revision <= event_revision.get() {
                return;
            }
            event_revision.set(event.revision);
            event_deliver(&event.effective);
        })?;
        // Register first, then snapshot. Events queued across this boundary carry
        // revisions and are discarded when the snapshot already includes them.
        let token = register_app_handler(&ctx, DISPLAY_LANGUAGE_CHANGE_EVENT, handler)?;
        let snapshot = lxapp::display_language_state_update();
        if last.borrow().is_none() || snapshot.revision > last_revision.get() {
            last_revision.set(snapshot.revision.max(last_revision.get()));
            deliver(snapshot.state.effective.as_str());
        }
        crate::callback::unsubscriber(&ctx, DISPLAY_LANGUAGE_CHANGE_EVENT, token)
    })
}

async fn set_preference(
    ctx: JSContext,
    preference: JSValue,
    plugin: Option<LxPluginScope>,
) -> JSResult<()> {
    authorization::require_scoped(
        &ctx,
        LogicRoute::AppDisplayLanguagePreferenceSet,
        plugin.as_ref(),
    )?;
    let preference = preference
        .to_rust::<String>()
        .map_err(|error| error.at_argument(1))?;
    let preference = preference
        .parse::<lxapp::DisplayLanguagePreference>()
        .map_err(js_invalid_parameter_error)?;
    lxapp::set_display_language_preference(preference).map_err(js_error)
}

/// Follow what the user chose, not what it resolves to. A system locale change
/// under `'auto'` moves the language without moving the preference, so this
/// stays quiet where `lx.app.language.watch` fires.
fn watch_preference(
    ctx: JSContext,
    callback: JSValue,
    options: Optional<JSValue>,
    plugin: Option<&LxPluginScope>,
) -> JSResult<JSFunc> {
    let lifetime =
        authorization::require_scoped(&ctx, LogicRoute::AppDisplayLanguagePreferenceWatch, plugin)?;
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let callback = callback
            .to_rust::<JSFunc>()
            .map_err(|error| error.at_argument(1))?;
        let callback =
            crate::callback::reported(&ctx, "lx.control.preferences.language.watch", callback)?;
        let last_revision = Rc::new(Cell::new(None));
        let last_preference: Rc<RefCell<Option<String>>> = Rc::default();
        let page = lifetime.clone();
        let deliver = move |revision: u64, preference: String| {
            // A queued delivery can beat the unsubscribe on the Logic worker.
            if page
                .as_ref()
                .is_some_and(|page| page.has_changed().is_err())
                || last_revision.get().is_some_and(|last| revision <= last)
            {
                return;
            }
            last_revision.set(Some(revision));
            if last_preference.borrow().as_ref() == Some(&preference) {
                return;
            }
            *last_preference.borrow_mut() = Some(preference.clone());
            let _ = callback.call::<_, ()>(None, (preference,));
        };
        let event_deliver = deliver.clone();
        let handler = JSFunc::new(&ctx, move |event: StateEvent| {
            event_deliver(event.revision, event.state.preference);
        })?;
        let token = register_app_handler(&ctx, DISPLAY_LANGUAGE_STATE_CHANGE_EVENT, handler)?;
        let off = lxapp::app_handler_unsub(&ctx, DISPLAY_LANGUAGE_STATE_CHANGE_EVENT, token);
        let cleanup = lifetime.and_then(|mut page| {
            let off = off.clone();
            ctx.spawn_task_with_handle(async move {
                let _ = page.changed().await;
                off.unsubscribe();
            })
        });
        let snapshot = lxapp::display_language_state_update();
        deliver(snapshot.revision, snapshot.state.preference.to_string());
        JSFunc::new(&ctx, move || {
            if let Some(task) = &cleanup {
                task.abort();
            }
            off.unsubscribe();
        })
    })
}
