use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use rong::{
    Class, Held, HostError, JSContext, JSFunc, JSObject, JSResult, JSValue, Promise,
    function::Optional,
    function::{Rest, This},
    js_class, js_method,
};
use rong_event::{Emitter, EmitterExt, EventEmitter, EventKey};

/// Messages held for a side that has not subscribed yet; past this the newest are dropped.
const HELD_LIMIT: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delivery {
    /// No subscriber yet: messages wait in `pending`.
    Hold,
    /// Subscribed, held messages not all delivered: new ones queue behind them.
    Drain,
    Direct,
}

/// A port's JS values (its peer, held messages, listeners) are held by its own object, so a
/// pair nothing reaches is collected with everything it holds.
#[js_class(clone)]
pub(crate) struct JSMessagePort {
    event_emitter: EventEmitter,
    peer: RefCell<Option<Held<JSObject>>>,
    pending: RefCell<VecDeque<Held<JSValue>>>,
    delivery: Cell<Delivery>,
    warned_overflow: Cell<bool>,
    /// Where the developer reaches this side; a failing listener is reported under it.
    api: &'static str,
}

#[js_class]
impl JSMessagePort {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_NOT_SUPPORTED,
            "MessagePort cannot be directly constructed",
        )
        .with_name("TypeError")
        .into())
    }

    #[js_method(rename = "send")]
    fn post_message(this: This<JSObject>, payload: JSValue) -> JSResult<()> {
        emit_message(&this, payload)
    }

    #[js_method(rename = "onMessage")]
    fn on_message(
        this: This<JSObject>,
        handler: JSFunc,
        options: Optional<JSValue>,
    ) -> JSResult<JSFunc> {
        let ctx = this.context();
        lxapp::lx::subscribe(&ctx, options.0, || {
            let api = format!("{}.onMessage", this.borrow::<JSMessagePort>()?.api);
            let handler = crate::callback::reported(&ctx, &api, handler)?;
            add_message_listener(&this, handler)
        })
    }
}

impl Emitter for JSMessagePort {
    fn get_event_emitter(&self) -> EventEmitter {
        self.event_emitter.clone()
    }
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    ctx.register_hidden_class::<JSMessagePort>()
}

fn port(api: &'static str) -> JSMessagePort {
    JSMessagePort {
        api,
        event_emitter: EventEmitter::default(),
        peer: RefCell::new(None),
        pending: RefCell::new(VecDeque::new()),
        delivery: Cell::new(Delivery::Hold),
        warned_overflow: Cell::new(false),
    }
}

/// The opener's port, reached as `opener_api`, and the page's, reached as `page.opener`.
pub(crate) fn pair(ctx: &JSContext, opener_api: &'static str) -> JSResult<(JSObject, JSObject)> {
    let first = Class::lookup::<JSMessagePort>(ctx)?.instance(port(opener_api));
    let second = Class::lookup::<JSMessagePort>(ctx)?.instance(port("page.opener"));

    first
        .borrow::<JSMessagePort>()?
        .peer
        .replace(Some(Held::new(&first, second.clone())?));
    second
        .borrow::<JSMessagePort>()?
        .peer
        .replace(Some(Held::new(&second, first.clone())?));

    attach_methods(ctx, &first)?;
    attach_methods(ctx, &second)?;

    Ok((first, second))
}

pub(crate) fn emit_message(port: &JSObject, payload: JSValue) -> JSResult<()> {
    let ctx = port.context();
    let peer = {
        let port = port.borrow::<JSMessagePort>()?;
        port.peer.borrow().clone()
    };
    let Some(peer) = peer.map(|peer| peer.get(&ctx)).transpose()?.flatten() else {
        return Ok(());
    };
    {
        let receiver = peer.borrow::<JSMessagePort>()?;
        if receiver.delivery.get() != Delivery::Direct {
            let mut pending = receiver.pending.borrow_mut();
            if pending.len() >= HELD_LIMIT {
                if !receiver.warned_overflow.replace(true) {
                    log::warn!(
                        "a page message port holds {HELD_LIMIT} messages nobody has subscribed to; dropping newer ones"
                    );
                }
                return Ok(());
            }
            pending.push_back(Held::new(&peer, payload)?);
            return Ok(());
        }
    }

    <JSMessagePort as EmitterExt>::do_emit(This(peer), message_key(), Rest(vec![payload]))
        .map(|_| ())
}

pub(crate) fn add_message_listener(port: &JSObject, handler: JSFunc) -> JSResult<JSFunc> {
    let target = port.clone();
    let ctx = target.context();
    // The unsubscribe fn holds its port and handler, so a handler that keeps it (`off` in its
    // own closure) is no cycle the collector cannot see.
    let off_target = Held::unowned(&ctx, target.clone());
    let off_handler = Held::unowned(&ctx, handler.clone());
    <JSMessagePort as EmitterExt>::add_event_listener(
        This(target.clone()),
        message_key(),
        handler,
        false,
        false,
    )?;
    let drain = {
        let port = target.borrow::<JSMessagePort>()?;
        match port.delivery.get() {
            Delivery::Hold if port.pending.borrow().is_empty() => {
                port.delivery.set(Delivery::Direct);
                false
            }
            Delivery::Hold => {
                port.delivery.set(Delivery::Drain);
                true
            }
            Delivery::Drain | Delivery::Direct => false,
        }
    };
    if drain {
        // After onMessage returns, so the handler can already hold its unsubscribe.
        let receiver = target.clone();
        Promise::from_future(&ctx, None, async move { drain_held(&receiver) })?;
    }
    let off = {
        let (target, handler) = (off_target.clone(), off_handler.clone());
        JSFunc::new(&ctx, move |ctx: JSContext| {
            let (Some(target), Some(handler)) = (target.get(&ctx)?, handler.get(&ctx)?) else {
                return Ok(());
            };
            <JSMessagePort as EmitterExt>::remove_event_listener(
                This(target),
                message_key(),
                handler,
            )
        })?
    };
    off_target.adopt(&off)?;
    off_handler.adopt(&off)?;
    Ok(off)
}

/// Delivers held messages one at a time, so a message sent while draining
/// (a reply to one of them) queues behind the rest. With nobody left to
/// receive them, the rest wait for the next subscriber.
fn drain_held(receiver: &JSObject) -> JSResult<()> {
    let ctx = receiver.context();
    loop {
        let payload = {
            let port = receiver.borrow::<JSMessagePort>()?;
            if !port.event_emitter.has_listeners(&ctx, &message_key()) {
                port.delivery.set(Delivery::Hold);
                return Ok(());
            }
            let next = port.pending.borrow_mut().pop_front();
            match next {
                // A held message outlives no port: its owner is this one.
                Some(payload) => payload
                    .get(&ctx)?
                    .unwrap_or_else(|| JSValue::undefined(&ctx)),
                None => {
                    port.delivery.set(Delivery::Direct);
                    return Ok(());
                }
            }
        };
        <JSMessagePort as EmitterExt>::do_emit(
            This(receiver.clone()),
            message_key(),
            Rest(vec![payload]),
        )?;
    }
}

fn message_key() -> EventKey {
    EventKey::String("message".to_string())
}

/// Own `send`/`onMessage` that work detached from the port. Each holds the port through itself:
/// a closure over the port would root it, and the port holds them back as properties.
fn attach_methods(ctx: &JSContext, port: &JSObject) -> JSResult<()> {
    let post_port = Held::unowned(ctx, port.clone());
    let send = {
        let port = post_port.clone();
        JSFunc::new(ctx, move |ctx: JSContext, payload: JSValue| {
            match port.get(&ctx)? {
                Some(port) => emit_message(&port, payload),
                None => Ok(()),
            }
        })?
    };
    post_port.adopt(&send)?;
    port.set("send", send)?;

    let listen_port = Held::unowned(ctx, port.clone());
    let on_message = {
        let port = listen_port.clone();
        JSFunc::new(
            ctx,
            move |ctx: JSContext, handler: JSFunc, options: Optional<JSValue>| {
                let Some(port) = port.get(&ctx)? else {
                    return Err(HostError::new(
                        rong::error::E_INVALID_STATE,
                        "the message port is gone",
                    )
                    .into());
                };
                lxapp::lx::subscribe(&ctx, options.0, || {
                    let api = format!("{}.onMessage", port.borrow::<JSMessagePort>()?.api);
                    let handler = crate::callback::reported(&ctx, &api, handler)?;
                    add_message_listener(&port, handler)
                })
            },
        )?
    };
    listen_port.adopt(&on_message)?;
    port.set("onMessage", on_message)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rong::{JSEngine, RongJS};

    /// A message sent before the other side subscribes waits for it, arrives
    /// after onMessage returns, and keeps its order ahead of later sends.
    #[tokio::test(flavor = "current_thread")]
    async fn messages_wait_for_the_first_subscriber() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                init(&ctx).unwrap();
                let (opener, page) = pair(&ctx, "test").unwrap();
                let seen = std::rc::Rc::new(RefCell::new(Vec::<i32>::new()));

                emit_message(&opener, JSValue::from_rust(&ctx, 1)).unwrap();
                emit_message(&opener, JSValue::from_rust(&ctx, 2)).unwrap();
                let sink = seen.clone();
                let handler =
                    JSFunc::new(&ctx, move |value: i32| sink.borrow_mut().push(value)).unwrap();
                add_message_listener(&page, handler).unwrap();
                assert!(
                    seen.borrow().is_empty(),
                    "queued messages arrive after onMessage returns"
                );

                tokio::task::yield_now().await;
                assert_eq!(*seen.borrow(), vec![1, 2]);
                emit_message(&opener, JSValue::from_rust(&ctx, 3)).unwrap();
                assert_eq!(*seen.borrow(), vec![1, 2, 3]);
            })
            .await;
    }

    /// A message sent after subscribing but before the held ones are out
    /// (a reply in the same turn) arrives after them.
    #[tokio::test(flavor = "current_thread")]
    async fn a_send_during_the_drain_keeps_its_place() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                init(&ctx).unwrap();
                let (opener, page) = pair(&ctx, "test").unwrap();
                let seen = std::rc::Rc::new(RefCell::new(Vec::<i32>::new()));

                emit_message(&opener, JSValue::from_rust(&ctx, 1)).unwrap();
                emit_message(&opener, JSValue::from_rust(&ctx, 2)).unwrap();
                let sink = seen.clone();
                let handler =
                    JSFunc::new(&ctx, move |value: i32| sink.borrow_mut().push(value)).unwrap();
                add_message_listener(&page, handler).unwrap();
                emit_message(&opener, JSValue::from_rust(&ctx, 3)).unwrap();

                tokio::task::yield_now().await;
                assert_eq!(*seen.borrow(), vec![1, 2, 3]);
            })
            .await;
    }

    /// Held messages survive a subscriber that leaves before they arrive.
    #[tokio::test(flavor = "current_thread")]
    async fn held_messages_wait_for_a_subscriber_that_stays() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                init(&ctx).unwrap();
                let (opener, page) = pair(&ctx, "test").unwrap();
                let seen = std::rc::Rc::new(RefCell::new(Vec::<i32>::new()));

                emit_message(&opener, JSValue::from_rust(&ctx, 1)).unwrap();
                let first = JSFunc::new(&ctx, |_: i32| {}).unwrap();
                let off = add_message_listener(&page, first).unwrap();
                off.call::<_, ()>(None, ()).unwrap();
                tokio::task::yield_now().await;

                let sink = seen.clone();
                let handler =
                    JSFunc::new(&ctx, move |value: i32| sink.borrow_mut().push(value)).unwrap();
                add_message_listener(&page, handler).unwrap();
                tokio::task::yield_now().await;
                assert_eq!(*seen.borrow(), vec![1]);
            })
            .await;
    }

    /// A fresh pair whose page side holds one tracked message; returns that side.
    fn port_with_a_message(
        ctx: &JSContext,
        drops: &std::rc::Rc<std::cell::Cell<usize>>,
    ) -> JSObject {
        let (opener, page) = pair(ctx, "test").unwrap();
        let message = crate::gc_probe::tracked(ctx, drops);
        emit_message(&opener, message.into_js_value()).unwrap();
        page
    }

    /// Out of line, so no stack slot of the test keeps a port: JavaScriptCore scans the stack.
    #[inline(never)]
    fn churn_and_keep(
        ctx: &JSContext,
        released: &std::rc::Rc<std::cell::Cell<usize>>,
        kept: &std::rc::Rc<std::cell::Cell<usize>>,
    ) {
        for _ in 0..50 {
            port_with_a_message(ctx, released);
        }
        ctx.global()
            .set("__kept", port_with_a_message(ctx, kept))
            .unwrap();
    }

    #[inline(never)]
    fn kept_port_holds_its_message(ctx: &JSContext) -> bool {
        let port: JSObject = ctx.global().get("__kept").unwrap();
        let held = port.borrow::<JSMessagePort>().unwrap().pending.borrow()[0].clone();
        held.get(ctx).unwrap().is_some()
    }

    /// A held message lives exactly as long as its port: ports nothing reaches go with their
    /// messages, their own `send`/`onMessage` keeping nothing, while a reachable port's message
    /// survives the same collections.
    #[test]
    fn a_held_message_lives_and_goes_with_its_port() {
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        init(&ctx).unwrap();
        let released = std::rc::Rc::new(std::cell::Cell::new(0));
        let kept = std::rc::Rc::new(std::cell::Cell::new(0));
        churn_and_keep(&ctx, &released, &kept);
        crate::gc_probe::collect_until(&runtime, "releasing messages with their ports", || {
            released.get() >= 40
        });
        assert_eq!(kept.get(), 0, "a reachable port lost its message");
        assert!(kept_port_holds_its_message(&ctx));
    }

    /// A side that never subscribes holds a bounded number of messages.
    #[tokio::test(flavor = "current_thread")]
    async fn held_messages_are_capped() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                init(&ctx).unwrap();
                let (opener, page) = pair(&ctx, "test").unwrap();
                for n in 0..(HELD_LIMIT as i32 + 10) {
                    emit_message(&opener, JSValue::from_rust(&ctx, n)).unwrap();
                }
                let held = page
                    .borrow::<JSMessagePort>()
                    .unwrap()
                    .pending
                    .borrow()
                    .len();
                assert_eq!(held, HELD_LIMIT);
            })
            .await;
    }
}
