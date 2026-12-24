//! `plugin`: open a home-declared plugin's page the way host native code does
//! (`open_home_plugin_page`), so a plugin playground and device tests reach
//! covers, sheets and drawers from JS.

use crate::resolve::js_object_to_json;
use crate::{PRIV_AUTOMATION, PRIV_HOST, auto_err, error, host_automation_authority};
use lxapp::{
    LxApp, NativePagePresentation, NativePluginPage, NativePluginPageRequest, PluginFlowResolution,
};
use rong::{
    Class, HostError, JSContext, JSObject, JSResult, JSValue, Promise, PropertyDescriptor,
    RongJSError, function::Optional, js_class, js_method,
};
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use tokio::sync::{oneshot, watch};

const DEFAULT_SHEET_HEIGHT_RATIO: f64 = 0.9;
const DEFAULT_DRAWER_WIDTH: f64 = 420.0;

fn illegal_ctor() -> RongJSError {
    HostError::new(
        rong::error::E_ILLEGAL_CONSTRUCTOR,
        "Use lx.automation().plugin",
    )
    .into()
}

fn invalid_arg(message: impl Into<String>) -> RongJSError {
    error::coded(lingxia_error::code::INVALID_ARG, message).into()
}

/// The open's own failure keeps its framework code (`E_NOT_FOUND`, `E_INVALID_STATE`, ...).
fn open_err(err: lingxia_error::Error) -> RongJSError {
    match lingxia_error::code::ALL
        .into_iter()
        .find(|code| err.is(code))
    {
        Some(code) => error::coded(code, err.message().to_string()).into(),
        None => auto_err(err.to_string()),
    }
}

/// Home's own Logic needs `automation`; any other lxapp opening on home needs `host`.
fn require_open_privilege(ctx: &JSContext) -> JSResult<()> {
    if let Some(authority) = host_automation_authority(ctx) {
        return authority.check();
    }
    let caller = LxApp::from_ctx(ctx)?;
    let privilege = if lxapp::automation::home_appid() == Some(caller.appid.as_str()) {
        PRIV_AUTOMATION
    } else {
        PRIV_HOST
    };
    crate::require_privilege(&caller, privilege)
}

#[cfg(feature = "webview")]
async fn url_callback(url: String, callback_url: String) -> JSResult<String> {
    use lxapp::web_document::{WebDocumentEnd, WebDocumentPlacement, WebDocumentRequest, open};
    let home = lxapp::automation::home_appid()
        .and_then(lxapp::try_get)
        .ok_or_else(|| auto_err("plugin.openUrlCallback: the home lxapp is not running"))?;
    let sheet = WebDocumentPlacement::Sheet {
        height_ratio: DEFAULT_SHEET_HEIGHT_RATIO,
    };
    let document =
        open(&home, WebDocumentRequest::new(url, callback_url), sheet).map_err(open_err)?;
    document.wait().await.map_err(|end| match end {
        WebDocumentEnd::Closed => error::coded(
            lingxia_error::code::ABORT,
            "plugin.openUrlCallback: the sheet was dismissed before the callback",
        )
        .into(),
        end => open_err(end.into()),
    })
}

#[cfg(not(feature = "webview"))]
async fn url_callback(_url: String, _callback_url: String) -> JSResult<String> {
    Err(error::coded(
        lingxia_error::code::NOT_SUPPORTED,
        "plugin.openUrlCallback needs a WebView host",
    )
    .into())
}

/// Grants the native plugin page in front a web document, as a host's route does for the page
/// that called it.
#[cfg(feature = "webview")]
fn granted(
    url: String,
    callback_url: String,
) -> JSResult<(String, lxapp::web_document::WebDocument)> {
    use lxapp::web_document::{WebDocumentRequest, grant};
    let page = lxapp::automation::front_plugin_page()
        .and_then(|(home, id)| home.get_page_by_instance_id_str(&id))
        .ok_or_else(|| {
            error::coded(
                lingxia_error::code::INVALID_STATE,
                "plugin.grantWebDocument: no native plugin page is open",
            )
        })?;
    grant(&page.handle(), WebDocumentRequest::new(url, callback_url)).map_err(open_err)
}

fn callback_url(options: &JSObject) -> JSResult<String> {
    let callback = options
        .get::<_, JSValue>("callbackUrl")
        .map_err(|_| invalid_arg("options.callbackUrl must be a string or a URL"))?;
    crate::resolve::url_text(callback, "options.callbackUrl")
}

fn native_page_request(
    plugin_id: &str,
    options: &Value,
) -> Result<NativePluginPageRequest, String> {
    let plugin_id = plugin_id.trim();
    if plugin_id.is_empty() {
        return Err("plugin.openNative: pluginId must not be empty".into());
    }
    let empty = Map::new();
    let options = match options {
        Value::Null => &empty,
        Value::Object(options) => options,
        _ => return Err("plugin.openNative: options must be an object".into()),
    };
    if let Some(key) = options
        .keys()
        .find(|key| !matches!(key.as_str(), "page" | "params" | "placement"))
    {
        return Err(format!(
            "plugin.openNative: unknown option '{key}'; it takes page, params, placement"
        ));
    }
    let page = match options.get("page") {
        None | Some(Value::Null) => None,
        Some(Value::String(page)) if !page.trim().is_empty() => Some(page.trim().to_string()),
        Some(_) => return Err("plugin.openNative: page must be a non-empty string".into()),
    };
    let query = match options.get("params") {
        None | Some(Value::Null) => None,
        Some(Value::Object(params)) => params_query(params)?,
        Some(_) => return Err("plugin.openNative: params must be an object".into()),
    };
    Ok(NativePluginPageRequest {
        plugin_id: plugin_id.to_string(),
        page,
        query,
        presentation: placement(options.get("placement"))?,
    })
}

/// Encoded exactly as `lx.plugin.open` params are, so the page reads them the same way.
fn params_query(params: &Map<String, Value>) -> Result<Option<String>, String> {
    if let Some((key, _)) = params
        .iter()
        .find(|(_, value)| !matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_)))
    {
        return Err(format!(
            "plugin.openNative: params.{key} must be a string, number or boolean"
        ));
    }
    let url = lxapp::append_page_query(String::new(), &Value::Object(params.clone()))?;
    Ok(url.strip_prefix('?').map(str::to_string))
}

fn placement(value: Option<&Value>) -> Result<NativePagePresentation, String> {
    let sheet = |height_ratio| NativePagePresentation::Sheet { height_ratio };
    let drawer = |width| NativePagePresentation::Drawer { width };
    let invalid = || {
        "plugin.openNative: placement must be 'cover', 'sheet', 'drawer', \
         { sheet: { heightRatio } } or { drawer: { width } }"
            .to_string()
    };
    match value {
        None | Some(Value::Null) => Ok(sheet(DEFAULT_SHEET_HEIGHT_RATIO)),
        Some(Value::String(name)) => match name.as_str() {
            "cover" => Ok(NativePagePresentation::Cover),
            "sheet" => Ok(sheet(DEFAULT_SHEET_HEIGHT_RATIO)),
            "drawer" => Ok(drawer(DEFAULT_DRAWER_WIDTH)),
            _ => Err(invalid()),
        },
        Some(Value::Object(object)) if object.len() == 1 => {
            let (kind, sized) = object.iter().next().expect("one entry");
            let empty = Map::new();
            let sized = match sized {
                Value::Null => &empty,
                Value::Object(sized) => sized,
                _ => return Err(invalid()),
            };
            match kind.as_str() {
                "sheet" => {
                    let ratio = size(sized, "heightRatio", DEFAULT_SHEET_HEIGHT_RATIO)?;
                    if ratio > 1.0 {
                        return Err("plugin.openNative: sheet heightRatio must be in (0, 1]".into());
                    }
                    Ok(sheet(ratio))
                }
                "drawer" => Ok(drawer(size(sized, "width", DEFAULT_DRAWER_WIDTH)?)),
                _ => Err(invalid()),
            }
        }
        Some(_) => Err(invalid()),
    }
}

/// The one size field `key` of a placement object: a positive number, else `default`.
fn size(sized: &Map<String, Value>, key: &str, default: f64) -> Result<f64, String> {
    if let Some(other) = sized.keys().find(|other| other.as_str() != key) {
        return Err(format!(
            "plugin.openNative: unknown placement field '{other}'"
        ));
    }
    match sized.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_f64()
            .filter(|number| number.is_finite() && *number > 0.0)
            .ok_or_else(|| format!("plugin.openNative: {key} must be a positive number")),
    }
}

/// Close signals of this context's open pages. The registry, not the JS handle, owns each
/// page's lifetime: collecting an unclosed handle must not close a page still on screen.
/// The context's teardown drops it, which closes them all.
#[derive(Clone, Default)]
struct OpenPages {
    closers: Rc<RefCell<HashMap<u64, oneshot::Sender<()>>>>,
    last_id: Rc<Cell<u64>>,
}

impl OpenPages {
    fn of(ctx: &JSContext) -> Self {
        if let Some(pages) = ctx.get_state::<OpenPages>() {
            return pages.clone();
        }
        let pages = OpenPages::default();
        ctx.set_state(pages.clone());
        pages
    }
}

/// Watch `page` until it settles or its handle closes it; the page is dropped (closed) either way,
/// before `settled` is answered.
fn track(ctx: &JSContext, mut page: NativePluginPage) -> JSNativePluginPageHandle {
    let pages = OpenPages::of(ctx);
    let id = pages.last_id.get() + 1;
    pages.last_id.set(id);
    let (close_tx, close_rx) = oneshot::channel();
    pages.closers.borrow_mut().insert(id, close_tx);
    let (settled_tx, settled_rx) = watch::channel(None);
    let registry: Weak<_> = Rc::downgrade(&pages.closers);
    let app_id = page.host().appid.clone();
    let instance_id = page.page_instance_id().to_string();
    ctx.spawn_task(async move {
        let resolution = {
            let settled = std::pin::pin!(page.wait());
            match futures::future::select(settled, close_rx).await {
                futures::future::Either::Left((resolution, _)) => resolution,
                futures::future::Either::Right(_) => PluginFlowResolution::Canceled,
            }
        };
        drop(page);
        let _ = settled_tx.send(Some(resolution));
        if let Some(registry) = registry.upgrade() {
            registry.borrow_mut().remove(&id);
        }
    });
    JSNativePluginPageHandle {
        id,
        app_id,
        instance_id,
        settled: settled_rx,
    }
}

/// What the page settled with, once it has been dropped; canceled if its watcher is gone.
async fn settled(
    mut settled: watch::Receiver<Option<PluginFlowResolution>>,
) -> PluginFlowResolution {
    match settled.wait_for(Option::is_some).await {
        Ok(resolution) => resolution.clone(),
        Err(_) => None,
    }
    .unwrap_or(PluginFlowResolution::Canceled)
}

#[js_class(clone)]
pub(crate) struct JSPluginDriver {}

impl JSPluginDriver {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[js_class(rename = "PluginDriver")]
impl JSPluginDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// End plugin `pluginId`'s open native page, whoever opened it, as its native opener does
    /// once done with it; its flow resolves canceled. `false` when none is open.
    #[js_method(rename = "closeNative")]
    fn close_native(&self, ctx: JSContext, plugin_id: String) -> JSResult<bool> {
        require_open_privilege(&ctx)?;
        Ok(lxapp::close_home_plugin_page(plugin_id.trim()))
    }

    /// End every open native plugin page, whoever opened it; answers how many were open.
    #[js_method(rename = "closeAllNative")]
    fn close_all_native(&self, ctx: JSContext) -> JSResult<u32> {
        require_open_privilege(&ctx)?;
        Ok(u32::try_from(lxapp::close_home_plugin_pages()).unwrap_or(u32::MAX))
    }

    /// Show `url` in a sheet over home, as a host shows a web sign-in, and resolve with the
    /// first navigation to `options.callbackUrl` (query included); rejects `E_ABORT` when the
    /// sheet is dismissed first.
    #[js_method(rename = "openUrlCallback")]
    async fn open_url_callback(
        &self,
        ctx: JSContext,
        url: JSValue,
        options: JSObject,
    ) -> JSResult<String> {
        require_open_privilege(&ctx)?;
        let url = crate::resolve::url_text(url, "url")?;
        url_callback(url, callback_url(&options)?).await
    }

    /// Grant the native plugin page in front a document at `url` for its `<webview>`, as a host's
    /// route does: `source` is the `src`, `result` the first navigation to `options.callbackUrl`.
    #[js_method(rename = "grantWebDocument")]
    fn grant_web_document(
        &self,
        ctx: JSContext,
        url: JSValue,
        options: JSObject,
    ) -> JSResult<JSObject> {
        require_open_privilege(&ctx)?;
        let url = crate::resolve::url_text(url, "url")?;
        let callback_url = callback_url(&options)?;
        grant_to_front_page(&ctx, url, callback_url)
    }

    /// Open a page of a plugin the home lxapp declares, as host native code would; resolves
    /// once the page is open.
    #[js_method(rename = "openNative")]
    async fn open_native(
        &self,
        ctx: JSContext,
        plugin_id: String,
        options: Optional<JSObject>,
    ) -> JSResult<JSObject> {
        require_open_privilege(&ctx)?;
        let options = match options.0 {
            Some(options) => js_object_to_json(&options)?,
            None => Value::Null,
        };
        let request = native_page_request(&plugin_id, &options).map_err(invalid_arg)?;
        let page = lxapp::open_home_plugin_page(request)
            .await
            .map_err(open_err)?;
        let handle = track(&ctx, page);
        let resolution = settled(handle.settled.clone());
        let result_ctx = ctx.clone();
        let result =
            Promise::from_future(
                &ctx,
                None,
                async move { resolution.await.to_js(&result_ctx) },
            )?;
        let instance = Class::lookup::<JSNativePluginPageHandle>(&ctx)?.instance(handle);
        // An own read-only property, so every read answers the same promise.
        instance.define_property(
            "result",
            PropertyDescriptor::from_rust(&ctx, result)
                .readonly()
                .enumerable(),
        )?;
        Ok(instance)
    }
}

#[cfg(feature = "webview")]
fn grant_to_front_page(ctx: &JSContext, url: String, callback_url: String) -> JSResult<JSObject> {
    let (source, document) = granted(url, callback_url)?;
    let (close_tx, close_rx) = oneshot::channel();
    let result = Promise::from_future(ctx, None, async move {
        // A handle collected unclosed leaves the document on screen.
        let closed = std::pin::pin!(async move {
            if close_rx.await.is_err() {
                std::future::pending::<()>().await;
            }
        });
        let waited = std::pin::pin!(document.wait());
        match futures::future::select(waited, closed).await {
            futures::future::Either::Left((Ok(callback), _)) => Ok(callback),
            futures::future::Either::Left((Err(end), _)) => Err(open_err(end.into())),
            futures::future::Either::Right(_) => {
                Err(open_err(lxapp::web_document::WebDocumentEnd::Closed.into()))
            }
        }
    })?;
    // The page may leave while nobody awaits `result`; that is no unhandled rejection.
    let promise: JSObject = (*result).clone();
    let ignore = rong::JSFunc::new(ctx, |_: JSValue| {})?;
    promise
        .get::<_, rong::JSFunc>("catch")?
        .call::<_, JSValue>(Some(promise.clone()), (ignore,))?;
    let handle = JSGrantedWebDocument {
        source,
        closer: Rc::new(RefCell::new(Some(close_tx))),
    };
    let instance = Class::lookup::<JSGrantedWebDocument>(ctx)?.instance(handle);
    instance.define_property(
        "result",
        PropertyDescriptor::from_rust(ctx, result)
            .readonly()
            .enumerable(),
    )?;
    Ok(instance)
}

#[cfg(not(feature = "webview"))]
fn grant_to_front_page(
    _ctx: &JSContext,
    _url: String,
    _callback_url: String,
) -> JSResult<JSObject> {
    Err(error::coded(
        lingxia_error::code::NOT_SUPPORTED,
        "plugin.grantWebDocument needs a WebView host",
    )
    .into())
}

/// A web document granted to a plugin page; `result` is an own property its grant defines.
#[js_class(clone)]
pub(crate) struct JSGrantedWebDocument {
    source: String,
    closer: Rc<RefCell<Option<oneshot::Sender<()>>>>,
}

#[js_class(rename = "GrantedWebDocument")]
impl JSGrantedWebDocument {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// The `src` of the page's `<webview>`.
    #[js_method(getter, enumerable)]
    fn source(&self) -> String {
        self.source.clone()
    }

    /// End the document; `result` rejects `E_ABORT` unless it has settled.
    #[js_method]
    fn close(&self) {
        if let Some(closer) = self.closer.borrow_mut().take() {
            let _ = closer.send(());
        }
    }
}

/// An open native plugin page. It only reads or ends what an authorized open began; `result` is
/// an own property its open defines.
#[js_class(clone)]
pub(crate) struct JSNativePluginPageHandle {
    id: u64,
    app_id: String,
    instance_id: String,
    settled: watch::Receiver<Option<PluginFlowResolution>>,
}

#[js_class(rename = "NativePluginPageHandle")]
impl JSNativePluginPageHandle {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// The home lxapp hosting the page.
    #[js_method(getter, enumerable, rename = "appId")]
    fn app_id(&self) -> String {
        self.app_id.clone()
    }

    /// The page's instance id in the home lxapp, for `page` targets of its page driver.
    #[js_method(getter, enumerable, rename = "instanceId")]
    fn instance_id(&self) -> String {
        self.instance_id.clone()
    }

    /// Close the page; an unsettled flow resolves canceled. Resolves once the page is gone, so
    /// the plugin may be opened again at once.
    #[js_method]
    async fn close(&self, ctx: JSContext) -> JSResult<()> {
        let closer = ctx
            .get_state::<OpenPages>()
            .and_then(|pages| pages.closers.borrow_mut().remove(&self.id));
        if let Some(closer) = closer {
            let _ = closer.send(());
        }
        settled(self.settled.clone()).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(options: Value) -> Result<NativePluginPageRequest, String> {
        native_page_request("com.example.account", &options)
    }

    #[test]
    fn defaults_to_the_first_page_in_a_sheet() {
        let request = request(Value::Null).unwrap();
        assert_eq!(request.plugin_id, "com.example.account");
        assert_eq!(request.page, None);
        assert_eq!(request.query, None);
        assert_eq!(
            request.presentation,
            NativePagePresentation::Sheet {
                height_ratio: DEFAULT_SHEET_HEIGHT_RATIO
            }
        );
    }

    #[test]
    fn placements_take_names_or_sized_objects() {
        let presentation = |placement: Value| {
            request(json!({ "placement": placement })).map(|request| request.presentation)
        };
        assert_eq!(
            presentation(json!("cover")),
            Ok(NativePagePresentation::Cover)
        );
        assert_eq!(
            presentation(json!("drawer")),
            Ok(NativePagePresentation::Drawer {
                width: DEFAULT_DRAWER_WIDTH
            })
        );
        assert_eq!(
            presentation(json!({ "sheet": { "heightRatio": 0.5 } })),
            Ok(NativePagePresentation::Sheet { height_ratio: 0.5 })
        );
        assert_eq!(
            presentation(json!({ "sheet": {} })),
            Ok(NativePagePresentation::Sheet {
                height_ratio: DEFAULT_SHEET_HEIGHT_RATIO
            })
        );
        assert_eq!(
            presentation(json!({ "drawer": { "width": 360 } })),
            Ok(NativePagePresentation::Drawer { width: 360.0 })
        );
        for bad in [
            json!("float"),
            json!({ "sheet": { "heightRatio": 1.5 } }),
            json!({ "sheet": { "heightRatio": 0 } }),
            json!({ "drawer": { "width": -1 } }),
            json!({ "drawer": { "height": 300 } }),
            json!({ "sheet": {}, "drawer": {} }),
            json!(3),
        ] {
            assert!(
                presentation(bad.clone()).is_err(),
                "{bad} is not a placement"
            );
        }
    }

    #[test]
    fn params_encode_as_plugin_open_params() {
        let query = request(json!({ "params": { "mode": "sign in", "step": 2, "fresh": true } }))
            .unwrap()
            .query
            .unwrap();
        assert_eq!(
            Some(query.clone()),
            lxapp::append_page_query(
                String::new(),
                &json!({ "mode": "sign in", "step": 2, "fresh": true })
            )
            .unwrap()
            .strip_prefix('?')
            .map(str::to_string)
        );
        assert!(query.starts_with("mode=sign%20in&"), "{query}");
        assert_eq!(request(json!({ "params": {} })).unwrap().query, None);
        assert!(request(json!({ "params": { "nested": { "a": 1 } } })).is_err());
        assert!(request(json!({ "params": { "gone": null } })).is_err());
    }

    #[test]
    fn rejects_what_it_does_not_know() {
        assert!(native_page_request("  ", &Value::Null).is_err());
        assert_eq!(
            request(json!({ "query": "a=1" })).unwrap_err(),
            "plugin.openNative: unknown option 'query'; it takes page, params, placement"
        );
        assert!(request(json!({ "page": "" })).is_err());
        assert!(request(json!("manage")).is_err());
        assert_eq!(
            request(json!({ "page": " manage " }))
                .unwrap()
                .page
                .as_deref(),
            Some("manage")
        );
    }
}
