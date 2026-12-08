use lxapp::{
    DEVICE_REGION_CHANGE_EVENT, HandlerToken, register_app_handler, unregister_app_handler_token,
};
use rong::{FromJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, function::Optional};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(FromJSObject)]
#[ts_skip]
struct RegionEvent {
    revision: u64,
    #[js_name = "timeZone"]
    time_zone: String,
}

/// `lx.device.timeZone` — the device's IANA time zone.
pub(super) fn namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let ns = JSObject::new(ctx);
    ns.set("get", JSFunc::new(ctx, get)?.name("get")?)?;
    ns.set("watch", JSFunc::new(ctx, watch)?.name("watch")?)?;
    Ok(ns)
}

fn get(ctx: JSContext) -> String {
    current(&ctx).0
}

/// The host's reported zone; before the first report, the engine's own `Intl` zone, so `get`
/// never contradicts `Intl.DateTimeFormat().resolvedOptions().timeZone`.
fn current(ctx: &JSContext) -> (String, u64) {
    let (region, revision) = lxapp::device_region_snapshot();
    if revision > 0 {
        return (region.time_zone, revision);
    }
    let script = "typeof Intl === 'object' ? Intl.DateTimeFormat().resolvedOptions().timeZone : ''";
    let zone = ctx
        .eval::<String>(rong::Source::from_bytes(script))
        .ok()
        .filter(|zone| !zone.is_empty())
        .unwrap_or(region.time_zone);
    (zone, revision)
}

/// Follow the device's IANA time zone, starting with the current value; the callback runs
/// only when the time zone changes. Returns an unsubscribe.
fn watch(ctx: JSContext, callback: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.device.timeZone.watch", callback)?;
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let last_revision = Rc::new(Cell::new(0));
        let last: Rc<RefCell<Option<String>>> = Rc::default();
        let deliver = {
            let last = last.clone();
            let callback = callback.clone();
            move |time_zone: String| {
                if last.borrow().as_deref() == Some(time_zone.as_str()) {
                    return;
                }
                *last.borrow_mut() = Some(time_zone.clone());
                let _ = callback.call::<_, ()>(None, (time_zone,));
            }
        };
        let event_revision = last_revision.clone();
        let event_deliver = deliver.clone();
        let handler = JSFunc::new(&ctx, move |event: RegionEvent| {
            if event.revision <= event_revision.get() {
                return;
            }
            event_revision.set(event.revision);
            event_deliver(event.time_zone);
        })?;
        // Register first, then snapshot. Events queued across this boundary carry
        // revisions and are discarded when the snapshot already includes them.
        let token = register_app_handler(&ctx, DEVICE_REGION_CHANGE_EVENT, handler)?;
        let (time_zone, revision) = current(&ctx);
        if last.borrow().is_none() || revision > last_revision.get() {
            last_revision.set(revision.max(last_revision.get()));
            deliver(time_zone);
        }
        unsubscribe(&ctx, DEVICE_REGION_CHANGE_EVENT, token)
    })
}

fn unsubscribe(ctx: &JSContext, event: &'static str, token: HandlerToken) -> JSResult<JSFunc> {
    let off_ctx = ctx.clone();
    let unsubscribed = Cell::new(false);
    JSFunc::new(ctx, move || {
        if unsubscribed.get() {
            return;
        }
        unregister_app_handler_token(&off_ctx, event, token);
        unsubscribed.set(true);
    })
}
