use lxapp::{
    DEVICE_REGION_CHANGE_EVENT, DeviceRegion, HandlerToken, register_app_handler,
    unregister_app_handler_token,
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
    #[js_name = "hourCycle"]
    hour_cycle: String,
}

/// One host region field exposed as a `Live<string>`.
#[derive(Clone, Copy)]
enum Field {
    TimeZone,
    HourCycle,
}

impl Field {
    fn of_region(self, region: DeviceRegion) -> String {
        match self {
            Field::TimeZone => region.time_zone,
            Field::HourCycle => region.hour_cycle,
        }
    }

    fn of_event(self, event: RegionEvent) -> String {
        match self {
            Field::TimeZone => event.time_zone,
            Field::HourCycle => event.hour_cycle,
        }
    }

    /// What the engine itself would use before the host reports, so `get` agrees with
    /// `Intl` and with what a View shows before its first report.
    fn engine_default(self) -> &'static str {
        match self {
            Field::TimeZone => {
                "typeof Intl === 'object' ? Intl.DateTimeFormat().resolvedOptions().timeZone : ''"
            }
            Field::HourCycle => {
                "(() => { try { const c = new Intl.DateTimeFormat(globalThis.lx?.app?.language?.get?.() || undefined, { hour: 'numeric' }).resolvedOptions().hourCycle; return c === 'h11' || c === 'h12' ? 'h12' : 'h23'; } catch { return ''; } })()"
            }
        }
    }
}

/// `lx.device.timeZone` — the device's IANA time zone.
pub(super) fn time_zone_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let ns = JSObject::new(ctx);
    ns.set("get", JSFunc::new(ctx, get_time_zone)?.name("get")?)?;
    ns.set("watch", JSFunc::new(ctx, watch_time_zone)?.name("watch")?)?;
    Ok(ns)
}

/// `lx.device.hourCycle` — the user's 12/24-hour clock.
pub(super) fn hour_cycle_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let ns = JSObject::new(ctx);
    ns.set("get", JSFunc::new(ctx, get_hour_cycle)?.name("get")?)?;
    ns.set("watch", JSFunc::new(ctx, watch_hour_cycle)?.name("watch")?)?;
    Ok(ns)
}

fn get_time_zone(ctx: JSContext) -> String {
    current(&ctx, Field::TimeZone).0
}

fn get_hour_cycle(ctx: JSContext) -> String {
    current(&ctx, Field::HourCycle).0
}

/// Follow the device's IANA time zone, starting with the current value; the callback runs
/// only when the time zone changes. Returns an unsubscribe.
fn watch_time_zone(
    ctx: JSContext,
    callback: JSFunc,
    options: Optional<JSValue>,
) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.device.timeZone.watch", callback)?;
    watch(ctx, callback, options, Field::TimeZone)
}

/// Follow the user's hour cycle, starting with the current value; the callback runs only
/// when it changes. Returns an unsubscribe.
fn watch_hour_cycle(
    ctx: JSContext,
    callback: JSFunc,
    options: Optional<JSValue>,
) -> JSResult<JSFunc> {
    let callback = crate::callback::reported(&ctx, "lx.device.hourCycle.watch", callback)?;
    watch(ctx, callback, options, Field::HourCycle)
}

/// The host's reported value; before the first report, the engine's own default.
fn current(ctx: &JSContext, field: Field) -> (String, u64) {
    let (region, revision) = lxapp::device_region_snapshot();
    if revision > 0 {
        return (field.of_region(region), revision);
    }
    let value = ctx
        .eval::<String>(rong::Source::from_bytes(field.engine_default()))
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| field.of_region(region));
    (value, revision)
}

fn watch(
    ctx: JSContext,
    callback: JSFunc,
    options: Optional<JSValue>,
    field: Field,
) -> JSResult<JSFunc> {
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let last_revision = Rc::new(Cell::new(0));
        let last: Rc<RefCell<Option<String>>> = Rc::default();
        let deliver = {
            let last = last.clone();
            let callback = callback.clone();
            move |value: String| {
                if last.borrow().as_deref() == Some(value.as_str()) {
                    return;
                }
                *last.borrow_mut() = Some(value.clone());
                let _ = callback.call::<_, ()>(None, (value,));
            }
        };
        let event_revision = last_revision.clone();
        let event_deliver = deliver.clone();
        let handler = JSFunc::new(&ctx, move |event: RegionEvent| {
            if event.revision <= event_revision.get() {
                return;
            }
            event_revision.set(event.revision);
            event_deliver(field.of_event(event));
        })?;
        // Register first, then snapshot. Events queued across this boundary carry
        // revisions and are discarded when the snapshot already includes them.
        let token = register_app_handler(&ctx, DEVICE_REGION_CHANGE_EVENT, handler)?;
        let (value, revision) = current(&ctx, field);
        if last.borrow().is_none() || revision > last_revision.get() {
            last_revision.set(revision.max(last_revision.get()));
            deliver(value);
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
