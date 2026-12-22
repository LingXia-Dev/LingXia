//! The surface handle lxapp code holds. Every open returns it at once; it stands in front of
//! the runtime's own handle once the surface exists, so one object answers for a surface
//! however it was reached.

use rong::{
    HostError, JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue, Promise, Source,
};

const HANDLES_JS: &str = include_str!("surface_handle.js");

#[derive(Clone)]
struct Handles(JSObject);

impl JSContextService for Handles {}

/// What a handle says before its surface exists.
pub(crate) struct Spec<'a> {
    pub(crate) kind: &'a str,
    pub(crate) placement: &'a str,
    /// The call the developer got the handle from; a failing `visible.watch` callback is
    /// reported under it.
    pub(crate) api: &'a str,
    pub(crate) key: Option<&'a str>,
    /// A browser handle's `scope`: `'tab'` or `'group'`.
    pub(crate) scope: Option<&'a str>,
    /// Another lxapp's id: every open of it hands back one handle.
    pub(crate) app: Option<&'a str>,
    /// A declaration's id: every open of it, or of its `key`, hands back one handle.
    pub(crate) declared: Option<&'a str>,
    /// The page's own view of its surface, `page.surface`.
    pub(crate) page_side: bool,
}

impl<'a> Spec<'a> {
    pub(crate) fn new(kind: &'a str, placement: &'a str, api: &'a str) -> Self {
        Self {
            kind,
            placement,
            api,
            key: None,
            scope: None,
            app: None,
            declared: None,
            page_side: false,
        }
    }

    fn to_object(&self, ctx: &JSContext) -> JSResult<JSObject> {
        let spec = JSObject::new(ctx);
        spec.set("kind", self.kind)?;
        spec.set("placement", self.placement)?;
        spec.set("api", self.api)?;
        if let Some(key) = self.key {
            spec.set("key", key)?;
        }
        if let Some(scope) = self.scope {
            spec.set("scope", scope)?;
        }
        if let Some(app) = self.app {
            spec.set("identity", format!("app:{app}"))?;
        } else if let Some(declared) = self.declared {
            let identity = match self.key {
                Some(key) => format!("declared:{declared}:{key}"),
                None => format!("declared:{declared}"),
            };
            spec.set("identity", identity)?;
        }
        if self.page_side {
            spec.set("side", "page")?;
        }
        Ok(spec)
    }
}

fn handles(ctx: &JSContext) -> JSResult<JSObject> {
    if let Some(handles) = ctx.get_service::<Handles>() {
        return Ok(handles.0.clone());
    }
    let factory: JSFunc = ctx.eval(Source::from_bytes(HANDLES_JS))?;
    let raise = JSFunc::new(ctx, |kind: String, detail: String| -> JSResult<()> {
        Err(match kind.as_str() {
            "abort" => HostError::new(rong::error::E_ABORT, detail)
                .with_name("AbortError")
                .into(),
            "closed" => crate::surface::closed_surface_error(),
            "unsupported" => crate::surface::unsupported_surface_error(detail),
            _ => HostError::new(rong::error::E_INVALID_ARG, detail).into(),
        })
    })?;
    let report = JSFunc::new(ctx, |ctx: JSContext, message: String, error: JSValue| {
        let detail = error
            .clone()
            .to_rust::<JSObject>()
            .ok()
            .and_then(|object| object.get::<_, String>("message").ok())
            .or_else(|| error.to_rust::<String>().ok())
            .unwrap_or_default();
        if let Ok(app) = lxapp::LxApp::from_ctx(&ctx) {
            lxapp::debug!("{message}: {detail}").with_appid(app.appid.clone());
        }
    })?;
    let handles: JSObject = factory.call(None, (raise, report))?;
    ctx.set_service(Handles(handles.clone()));
    Ok(handles)
}

fn method(ctx: &JSContext, name: &str) -> JSResult<(JSObject, JSFunc)> {
    let handles = handles(ctx)?;
    let method: JSFunc = handles.get(name)?;
    Ok((handles, method))
}

/// The handle of a surface opening now; `opening` resolves with the runtime's handle.
pub(crate) fn opening(ctx: &JSContext, spec: Spec<'_>, opening: Promise) -> JSResult<JSObject> {
    let (handles, open) = method(ctx, "open")?;
    open.call(Some(handles), (spec.to_object(ctx)?, opening.into_object()))
}

/// The handle in front of a runtime handle that exists. `opened` is this request's promise;
/// without one the surface counts as open.
pub(crate) fn wrap(
    ctx: &JSContext,
    spec: Spec<'_>,
    backing: &JSObject,
    opened: Option<JSObject>,
) -> JSResult<JSObject> {
    let (handles, wrap) = method(ctx, "wrap")?;
    let opened = opened
        .map(|opened| opened.into_js_value())
        .unwrap_or_else(|| JSValue::undefined(ctx));
    wrap.call(
        Some(handles),
        (spec.to_object(ctx)?, backing.clone(), opened),
    )
}

/// This lxapp's live page or tab opened with `key`.
pub(crate) fn keyed(ctx: &JSContext, key: &str) -> JSResult<Option<JSObject>> {
    let (handles, keyed) = method(ctx, "keyed")?;
    let found: JSValue = keyed.call(Some(handles), (key.to_string(),))?;
    Ok(found.into_object())
}

/// A live keyed surface opened again: the same handle, brought forward.
pub(crate) fn reopen(ctx: &JSContext, handle: &JSObject) -> JSResult<JSObject> {
    let (handles, reopen) = method(ctx, "reopen")?;
    reopen.call(Some(handles), (handle.clone(),))
}
