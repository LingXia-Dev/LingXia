use super::set_app_svc_for_ctx;
use crate::lifecycle::AppServiceEvent;
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, Source, js_class, js_method};
use std::collections::HashMap;

#[js_class(clone)]
pub(crate) struct LxAppSvc {
    event_handlers: HashMap<AppServiceEvent, JSFunc>,
    this: JSObject,
}

#[js_class]
impl LxAppSvc {
    #[js_method(constructor)]
    fn _new(ctx: JSContext, obj: JSObject) -> JSResult<Self> {
        let mut app_svc = LxAppSvc {
            event_handlers: HashMap::new(),
            this: obj.clone(),
        };

        app_svc.assign_funcs(&obj)?;
        if let Ok(app) = crate::lxapp::LxApp::from_ctx(&ctx) {
            app.set_on_open(Some(obj.get::<_, JSFunc>("onOpen").is_ok()));
        }

        // Bind this AppSvc instance to the LxApp runtime context associated with ctx.
        set_app_svc_for_ctx(&ctx, app_svc.clone())?;

        Ok(app_svc)
    }
}

impl LxAppSvc {
    /// Every lifecycle hook the registered app object holds, by its own keys.
    fn assign_funcs(&mut self, obj: &JSObject) -> JSResult<()> {
        for key_value in obj.keys()? {
            let Ok(key_string) = key_value.to_rust::<String>() else {
                continue;
            };
            if key_string.starts_with('_') {
                continue;
            }
            if let Some(evt) = AppServiceEvent::from_name(&key_string)
                && let Ok(func) = obj.get::<_, JSFunc>(key_string.as_str())
            {
                self.event_handlers.insert(evt, func);
            }
        }
        Ok(())
    }

    pub async fn call_event(
        &self,
        ctx: &JSContext,
        event: AppServiceEvent,
        args: Option<String>,
    ) -> JSResult<()> {
        if let Some(func) = self.event_handlers.get(&event) {
            // The caller runs this outside the worker pump. Await the handler so
            // its task retains the JSContext through any returned Promise. Call
            // directly because Rong's runtime-wide invoke queue can outlive this
            // app context when an LxApp is restarted.
            let args_obj = args
                .as_ref()
                .and_then(|json| JSObject::from_json_string(ctx, json).ok());
            return match args_obj {
                Some(obj) => {
                    func.call_async::<_, ()>(Some(self.this.clone()), (obj,))
                        .await
                }
                None => func.call_async::<_, ()>(Some(self.this.clone()), ()).await,
            };
        }
        // App lifecycle handlers are optional, matching PageInstance handlers.
        Ok(())
    }

    /// Runs `onLaunch` or `onOpen` and returns what it settled on, as JSON (`null` for nothing).
    pub async fn call_answering(
        &self,
        ctx: &JSContext,
        event: AppServiceEvent,
        args: Option<String>,
    ) -> JSResult<String> {
        let Some(func) = self.event_handlers.get(&event) else {
            return Ok("null".to_string());
        };
        let args_obj = args
            .as_ref()
            .and_then(|json| JSObject::from_json_string(ctx, json).ok());
        let value: JSValue = match args_obj {
            Some(obj) => {
                func.call_async::<_, JSValue>(Some(self.this.clone()), (obj,))
                    .await?
            }
            None => {
                func.call_async::<_, JSValue>(Some(self.this.clone()), ())
                    .await?
            }
        };
        super::js_value_to_json_string(value).map_err(|error| {
            rong::error::HostError::new(rong::error::E_INTERNAL, error.to_string()).into()
        })
    }
}

// Register the global App function
pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    ctx.register_class::<LxAppSvc>()?;

    let ended = JSFunc::new(ctx, |own: JSContext| {
        super::runtime_ctx::session_ended(&own)
    })?;
    ctx.global().set("__LX_SESSION_ENDED__", ended)?;
    let app_js = Source::from_bytes(include_str!("scripts/App.js"));
    ctx.eval::<()>(app_js)?;
    // For `lxdev test` only; app code shares state through modules.
    #[cfg(feature = "dev")]
    ctx.eval::<()>(Source::from_bytes(
        "Object.defineProperty(globalThis, '__lxAppInstance', { value: () => __APP_INSTANCE__, configurable: true });",
    ))?;
    #[cfg(feature = "rejection-tracking")]
    track_unhandled_rejections(ctx)?;

    Ok(())
}

/// Report each promise rejection nothing handled to `App.onError`, as module-level: the engine's
/// event names no page or action. An engine that cannot track them is left as is.
#[cfg(feature = "rejection-tracking")]
fn track_unhandled_rejections(ctx: &rong::JSContext) -> rong::JSResult<()> {
    use rong::{JSFunc, JSObject, JSValue, RejectionEvent};
    if !ctx.supports_rejection_tracking().unhandled {
        return Ok(());
    }
    ctx.set_rejection_tracker(rong::RejectionEvents::UNHANDLED, |ctx, event| {
        let RejectionEvent::Unhandled { reason, .. } = event else {
            return Ok(());
        };
        let report: JSFunc = ctx.global().get("__LX_REPORT_FAILURE__")?;
        let source = JSObject::new(ctx);
        source.set("kind", "app")?;
        source.set("hook", JSValue::null(ctx))?;
        let failure = JSObject::new(ctx);
        failure.set("error", reason)?;
        failure.set("source", source)?;
        report.call::<_, ()>(None, (failure, JSValue::null(ctx)))
    })
}

#[cfg(all(test, feature = "rejection-tracking"))]
mod rejection_tests {
    use rong::{JSEngine, RongJS, Source};

    #[test]
    fn a_rejection_nothing_handles_reaches_app_on_error_as_module_level() {
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        if !ctx.supports_rejection_tracking().unhandled {
            return;
        }
        ctx.eval::<()>(Source::from_bytes(
            "globalThis.seen = []; globalThis.__LX_REPORT_FAILURE__ = (raw, page) => \
             seen.push([raw.error.message, raw.source.kind, raw.source.hook, page]);",
        ))
        .unwrap();
        super::track_unhandled_rejections(&ctx).unwrap();
        ctx.eval::<()>(Source::from_bytes(
            "Promise.reject(new Error('lost')); \
             Promise.reject(new Error('caught')).catch(() => {}); undefined",
        ))
        .unwrap();
        runtime.run_pending_jobs();
        runtime.run_pending_jobs();
        let seen: String = ctx
            .eval(Source::from_bytes("JSON.stringify(seen)"))
            .unwrap();
        assert_eq!(seen, r#"[["lost","app",null,null]]"#);
    }
}

#[cfg(all(test, feature = "js-appservice"))]
mod failure_tests {
    use rong::{JSEngine, Source};

    /// Runs `script` after App.js with a stubbed `LxAppSvc`; returns `log` as JSON.
    fn run(script: &str) -> String {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        ctx.eval::<()>(Source::from_bytes(
            "globalThis.log = []; globalThis.LxAppSvc = class {}; \
             globalThis.__LX_SESSION_ENDED__ = () => false;",
        ))
        .unwrap();
        ctx.eval::<()>(Source::from_bytes(include_str!("scripts/App.js")))
            .unwrap();
        ctx.eval::<()>(Source::from_bytes(script)).unwrap();
        for _ in 0..20 {
            runtime.run_pending_jobs();
        }
        ctx.eval(Source::from_bytes("JSON.stringify(log)")).unwrap()
    }

    #[test]
    fn a_failing_framework_callback_reaches_on_error_and_goes_no_further() {
        let log = run(
            "__registerApp({ onError: (f) => log.push(['onError', f.source.kind, f.source.api, f.error.message]) }); \
             log.push(['threw', __LX_CALLBACK__('MoreAction.onSelect', () => { throw new Error('sync'); })()]); \
             __LX_CALLBACK__('lx.app.language.watch', async () => { throw new Error('async'); })() \
               .then(() => log.push(['settled'])); \
             log.push(['value', __LX_CALLBACK__('SidebarAction.onSelect', () => 7)()]);",
        );
        assert!(log.starts_with(r#"[["threw",null],["value",7],"#), "{log}");
        for entry in [
            r#"["settled"]"#,
            r#"["onError","callback","MoreAction.onSelect","sync"]"#,
            r#"["onError","callback","lx.app.language.watch","async"]"#,
        ] {
            assert!(log.contains(entry), "{entry} in {log}");
        }
    }

    #[test]
    fn a_failure_after_the_session_ended_is_not_reported() {
        let log = run(
            "__registerApp({ onError: (f) => log.push(['onError', f.error.message]) }); \
             __LX_REPORT_FAILURE__({ error: new Error('before'), source: { kind: 'hook', hook: 'onLoad' } }, null); \
             globalThis.__LX_SESSION_ENDED__ = () => true; \
             __LX_REPORT_FAILURE__({ error: new Error('after'), source: { kind: 'hook', hook: 'onLoad' } }, null);",
        );
        assert_eq!(log, r#"[["onError","before"]]"#);
    }
}

#[cfg(all(test, feature = "js-appservice"))]
mod dev_hook_tests {
    use rong::{JSEngine, Source};

    /// `lxdev test` reads the app instance through `__lxAppInstance`; a product build has no such global.
    #[test]
    fn the_app_instance_hook_exists_only_in_dev_builds() {
        let runtime = <rong::RongJS as JSEngine>::runtime();
        let ctx = runtime.context();
        super::init(&ctx).unwrap();
        let seen: String = ctx
            .eval(Source::from_bytes(
                "typeof __lxAppInstance === 'function' ? String(__lxAppInstance()) : typeof globalThis.__lxAppInstance",
            ))
            .unwrap();
        // Before registration the hook reads App.js's own `__APP_INSTANCE__`, which is null.
        let expected = if cfg!(feature = "dev") {
            "null"
        } else {
            "undefined"
        };
        assert_eq!(seen, expected);
        assert!(!include_str!("scripts/App.js").contains("__lxAppInstance"));
    }
}
