//! `plugin`: open a plugin's page the way host native code does
//! (`plugin_page::open`), so a plugin playground and device tests reach
//! covers, sheets and drawers from JS.

use crate::resolve::js_object_to_json;
use crate::{PRIV_AUTOMATION, PRIV_HOST, auto_err, error, host_automation_authority};
use lxapp::plugin_page::{
    self, PluginPage, PluginPagePlacement, PluginPageRequest, PluginPageResult,
};
use lxapp::{LxApp, PageVisit, PluginFlowResult};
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
        Some(code) => {
            let coded = error::coded(code, err.message().to_string());
            match err.reason() {
                Some(reason) => coded.with_reason(reason.to_string()).into(),
                None => coded.into(),
            }
        }
        None => auto_err(err.to_string()),
    }
}

fn require_open_privilege(ctx: &JSContext, plugin_id: &str) -> JSResult<()> {
    require_as(ctx, plugin_page::owner_app_id(plugin_id).as_deref())
}

/// What reaches a plugin page without naming its plugin: as each lxapp that has one open, and as
/// home.
fn require_every_open(ctx: &JSContext) -> JSResult<()> {
    for owner in plugin_page::open_owners() {
        require_as(ctx, Some(&owner))?;
    }
    require_as(ctx, lxapp::automation::home_appid())
}

/// `automation` for `owner` itself, `host` for any other lxapp.
fn require_as(ctx: &JSContext, owner: Option<&str>) -> JSResult<()> {
    if let Some(authority) = host_automation_authority(ctx) {
        return authority.check();
    }
    let caller = LxApp::from_ctx(ctx)?;
    let privilege = if owner == Some(caller.appid.as_str()) {
        PRIV_AUTOMATION
    } else {
        PRIV_HOST
    };
    crate::require_privilege(&caller, privilege)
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
) -> Result<(PluginPageRequest, PluginPagePlacement), String> {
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
    let mut request = PluginPageRequest::new(plugin_id);
    match options.get("page") {
        None | Some(Value::Null) => {}
        Some(Value::String(page)) if !page.trim().is_empty() => request = request.page(page.trim()),
        Some(_) => return Err("plugin.openNative: page must be a non-empty string".into()),
    }
    match options.get("params") {
        None | Some(Value::Null) => {}
        Some(Value::Object(params)) => request = with_params(request, params)?,
        Some(_) => return Err("plugin.openNative: params must be an object".into()),
    }
    Ok((request, placement(options.get("placement"))?))
}

fn with_params(
    request: PluginPageRequest,
    params: &Map<String, Value>,
) -> Result<PluginPageRequest, String> {
    if let Some((key, _)) = params
        .iter()
        .find(|(_, value)| !matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_)))
    {
        return Err(format!(
            "plugin.openNative: params.{key} must be a string, number or boolean"
        ));
    }
    request
        .params(params)
        .map_err(|error| format!("plugin.openNative: {}", error.message()))
}

fn placement(value: Option<&Value>) -> Result<PluginPagePlacement, String> {
    let sheet = |height_ratio| PluginPagePlacement::Sheet { height_ratio };
    let drawer = |width| PluginPagePlacement::Drawer { width };
    let invalid = || {
        "plugin.openNative: placement must be 'cover', 'sheet', 'drawer', \
         { sheet: { heightRatio } } or { drawer: { width } }"
            .to_string()
    };
    match value {
        None | Some(Value::Null) => Ok(sheet(DEFAULT_SHEET_HEIGHT_RATIO)),
        Some(Value::String(name)) => match name.as_str() {
            "cover" => Ok(PluginPagePlacement::Cover),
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
fn track(ctx: &JSContext, mut page: PluginPage) -> JSNativePluginPageHandle {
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
        let result = {
            let settled = std::pin::pin!(page.wait());
            match futures::future::select(settled, close_rx).await {
                futures::future::Either::Left((result, _)) => result,
                futures::future::Either::Right(_) => PluginPageResult::Canceled,
            }
        };
        drop(page);
        let _ = settled_tx.send(Some(result));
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
async fn settled(mut settled: watch::Receiver<Option<PluginPageResult>>) -> PluginPageResult {
    match settled.wait_for(Option::is_some).await {
        Ok(result) => result.clone(),
        Err(_) => None,
    }
    .unwrap_or(PluginPageResult::Canceled)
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
        require_open_privilege(&ctx, &plugin_id)?;
        Ok(plugin_page::close(plugin_id.trim()))
    }

    /// End every open native plugin page, whoever opened it; answers how many were open.
    #[js_method(rename = "closeAllNative")]
    fn close_all_native(&self, ctx: JSContext) -> JSResult<u32> {
        require_every_open(&ctx)?;
        Ok(u32::try_from(plugin_page::close_all()).unwrap_or(u32::MAX))
    }

    /// Show `url` in a window over home, as a host shows a web sign-in: `result` is the first
    /// navigation to `options.callbackUrl`.
    #[js_method(rename = "openWebDocument")]
    fn open_web_document(
        &self,
        ctx: JSContext,
        url: JSValue,
        options: JSObject,
    ) -> JSResult<JSObject> {
        require_as(&ctx, lxapp::automation::home_appid())?;
        let url = crate::resolve::url_text(url, "url")?;
        let callback_url = callback_url(&options)?;
        open_over_home(&ctx, url, callback_url)
    }

    /// Grant the native plugin page in front a document at `url` for its `<webview>`, as a host's
    /// route does: `source` is the `src`, the rest is as with `openWebDocument`.
    #[js_method(rename = "grantWebDocument")]
    fn grant_web_document(
        &self,
        ctx: JSContext,
        url: JSValue,
        options: JSObject,
    ) -> JSResult<JSObject> {
        require_every_open(&ctx)?;
        grant_to(&ctx, &front_plugin_page()?, url, options)
    }

    /// Open a plugin page as host native code would. Resolves
    /// once the page is open.
    #[js_method(rename = "openNative")]
    async fn open_native(
        &self,
        ctx: JSContext,
        plugin_id: String,
        options: Optional<JSObject>,
    ) -> JSResult<JSObject> {
        require_open_privilege(&ctx, &plugin_id)?;
        let options = match options.0 {
            Some(options) => js_object_to_json(&options)?,
            None => Value::Null,
        };
        let (request, placement) =
            native_page_request(&plugin_id, &options).map_err(invalid_arg)?;
        let page = plugin_page::open(request, placement)
            .await
            .map_err(open_err)?;
        let handle = track(&ctx, page);
        let ended = settled(handle.settled.clone());
        let result_ctx = ctx.clone();
        let result = Promise::from_future(&ctx, None, async move {
            match ended.await {
                PluginPageResult::Ok(value) => PluginFlowResult::Ok(value.to_string()),
                PluginPageResult::Canceled => PluginFlowResult::Canceled,
            }
            .to_js(&result_ctx)
        })?;
        let instance = Class::lookup::<JSNativePluginPageHandle>(&ctx)?.instance(handle);
        define_own(&instance, "result", JSValue::from_rust(&ctx, result))?;
        Ok(instance)
    }
}

/// An own read-only property, so every read answers the same value.
fn define_own(object: &JSObject, name: &'static str, value: JSValue) -> JSResult<()> {
    let property = PropertyDescriptor::from_value(value);
    object.define_property(name, property.readonly().enumerable())?;
    Ok(())
}

#[cfg(feature = "webview")]
fn open_over_home(ctx: &JSContext, url: String, callback_url: String) -> JSResult<JSObject> {
    let home = lxapp::automation::home_appid()
        .and_then(lxapp::try_get)
        .ok_or_else(|| auto_err("plugin.openWebDocument: the home lxapp is not running"))?;
    opened_over(ctx, &home, url, callback_url)
}

#[cfg(feature = "webview")]
fn opened_over(
    ctx: &JSContext,
    app: &LxApp,
    url: String,
    callback_url: String,
) -> JSResult<JSObject> {
    use lxapp::web_document::{WebDocumentRequest, open};
    let request = WebDocumentRequest::new(url, callback_url);
    web_document(ctx, open(app, request).map_err(open_err)?)
}

fn front_plugin_page() -> JSResult<PageVisit> {
    let page = lxapp::automation::front_plugin_page()
        .and_then(|(owner, id)| owner.get_page_by_instance_id_str(&id))
        .ok_or_else(|| {
            error::coded(
                lingxia_error::code::INVALID_STATE,
                "plugin.grantWebDocument: no native plugin page is open",
            )
        })?;
    Ok(page.visit())
}

/// Grant `page` a document at `url` until it goes to `options.callbackUrl`.
pub(crate) fn grant_to(
    ctx: &JSContext,
    page: &PageVisit,
    url: JSValue,
    options: JSObject,
) -> JSResult<JSObject> {
    let url = crate::resolve::url_text(url, "url")?;
    granted_to(ctx, page, url, callback_url(&options)?)
}

#[cfg(feature = "webview")]
fn granted_to(
    ctx: &JSContext,
    page: &PageVisit,
    url: String,
    callback_url: String,
) -> JSResult<JSObject> {
    use lxapp::web_document::{WebDocumentRequest, grant};
    let request = WebDocumentRequest::new(url, callback_url);
    let (source, document) = grant(page, request).map_err(open_err)?;
    let handle = web_document(ctx, document)?;
    define_own(&handle, "source", JSValue::from_rust(ctx, source))?;
    Ok(handle)
}

#[cfg(feature = "webview")]
fn web_document(ctx: &JSContext, document: lxapp::web_document::WebDocument) -> JSResult<JSObject> {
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
    // It may end while nobody awaits `result`; that is no unhandled rejection.
    let promise: JSObject = (*result).clone();
    let ignore = rong::JSFunc::new(ctx, |_: JSValue| {})?;
    promise
        .get::<_, rong::JSFunc>("catch")?
        .call::<_, JSValue>(Some(promise.clone()), (ignore,))?;
    let handle = Class::lookup::<JSWebDocument>(ctx)?.instance(JSWebDocument {
        closer: Rc::new(RefCell::new(Some(close_tx))),
    });
    define_own(&handle, "result", JSValue::from_rust(ctx, result))?;
    Ok(handle)
}

#[cfg(not(feature = "webview"))]
fn open_over_home(_ctx: &JSContext, _url: String, _callback_url: String) -> JSResult<JSObject> {
    Err(needs_webview("plugin.openWebDocument"))
}

#[cfg(not(feature = "webview"))]
fn granted_to(
    _ctx: &JSContext,
    _page: &PageVisit,
    _url: String,
    _callback_url: String,
) -> JSResult<JSObject> {
    Err(needs_webview("a web document"))
}

#[cfg(not(feature = "webview"))]
fn needs_webview(call: &str) -> RongJSError {
    let message = format!("{call} needs a WebView host");
    error::coded(lingxia_error::code::NOT_SUPPORTED, message).into()
}

/// A web document over home or in a plugin page; `result`, and the `source` of a granted one, are
/// own properties.
#[js_class(clone)]
pub(crate) struct JSWebDocument {
    closer: Rc<RefCell<Option<oneshot::Sender<()>>>>,
}

#[js_class(rename = "WebDocument")]
impl JSWebDocument {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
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
    settled: watch::Receiver<Option<PluginPageResult>>,
}

#[js_class(rename = "NativePluginPageHandle")]
impl JSNativePluginPageHandle {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// The lxapp hosting the page.
    #[js_method(getter, enumerable, rename = "appId")]
    fn app_id(&self) -> String {
        self.app_id.clone()
    }

    /// The page's instance id in the owning lxapp, for `page` targets of its page driver.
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

    fn request(options: Value) -> Result<(PluginPageRequest, PluginPagePlacement), String> {
        native_page_request("com.example.account", &options)
    }

    fn account() -> PluginPageRequest {
        PluginPageRequest::new("com.example.account")
    }

    #[test]
    fn defaults_to_the_first_page_in_a_sheet() {
        let sheet = PluginPagePlacement::Sheet {
            height_ratio: DEFAULT_SHEET_HEIGHT_RATIO,
        };
        assert_eq!(request(Value::Null), Ok((account(), sheet)));
    }

    #[test]
    fn placements_take_names_or_sized_objects() {
        let shown = |placement: Value| {
            request(json!({ "placement": placement })).map(|(_, placement)| placement)
        };
        assert_eq!(shown(json!("cover")), Ok(PluginPagePlacement::Cover));
        assert_eq!(
            shown(json!("drawer")),
            Ok(PluginPagePlacement::Drawer {
                width: DEFAULT_DRAWER_WIDTH
            })
        );
        assert_eq!(
            shown(json!({ "sheet": { "heightRatio": 0.5 } })),
            Ok(PluginPagePlacement::Sheet { height_ratio: 0.5 })
        );
        assert_eq!(
            shown(json!({ "sheet": {} })),
            Ok(PluginPagePlacement::Sheet {
                height_ratio: DEFAULT_SHEET_HEIGHT_RATIO
            })
        );
        assert_eq!(
            shown(json!({ "drawer": { "width": 360 } })),
            Ok(PluginPagePlacement::Drawer { width: 360.0 })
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
            assert!(shown(bad.clone()).is_err(), "{bad} is not a placement");
        }
    }

    #[test]
    fn params_are_plain_values() {
        let params = json!({ "mode": "sign in", "step": 2, "fresh": true });
        let (with, _) = request(json!({ "params": params })).unwrap();
        assert_eq!(with, account().params(&params).unwrap());
        assert_ne!(with, account());
        assert_eq!(request(json!({ "params": {} })).unwrap().0, account());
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
        let (manage, _) = request(json!({ "page": " manage " })).unwrap();
        assert_eq!(manage, account().page("manage"));
    }
}

#[cfg(all(test, feature = "webview"))]
mod web_document_tests {
    use super::*;
    use lxapp::host::testing::TestSession;
    use rong::{JSEngine, RongJS, Source};

    const START: &str = "https://id.example/authorize";
    const CALLBACK: &str = "app-test://signed-in";

    /// What `result` of `document` came to: the URL, or its error's code.
    const ENDS: &str = "document.result.then(url => url, error => error.code)";

    async fn with_app(test: impl AsyncFnOnce(JSContext, TestSession)) {
        let local = tokio::task::LocalSet::new();
        let run = local.run_until(async {
            let runtime = RongJS::runtime();
            let ctx = runtime.context();
            ctx.register_hidden_class::<JSWebDocument>().unwrap();
            let app = TestSession::new(lxapp::AppSessionClass::StandardApp, None).unwrap();
            test(ctx, app).await;
        });
        run.await;
    }

    fn eval(ctx: &JSContext, code: &str) -> String {
        ctx.eval(Source::from_bytes(code)).unwrap()
    }

    async fn ends(ctx: &JSContext) -> String {
        let ended = ctx.eval_async(Source::from_bytes(ENDS));
        let in_time = tokio::time::timeout(std::time::Duration::from_secs(10), ended).await;
        in_time.expect("it goes on").unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn an_opened_document_ends_with_its_callback_a_dismissal_or_close() {
        with_app(async |ctx, session| {
            let app = session.lxapp();
            let windows = || app.runtime_surface_info();
            let done = format!("{CALLBACK}?code=c");
            for how in ["callback", "dismissed", "close"] {
                let document = opened_over(&ctx, &app, START.into(), CALLBACK.into()).unwrap();
                ctx.global().set("document", document).unwrap();
                assert_eq!(
                    eval(&ctx, "Object.keys(document).join()"),
                    "result",
                    "a sheet has no `source`"
                );
                let window = windows().pop().expect("the sheet shows").id;
                let ended = match how {
                    "callback" => {
                        assert!(!lxapp::url_surface_loads(&window, &done, true, false));
                        done.as_str()
                    }
                    "dismissed" => {
                        app.close_surface(&window, "user").unwrap();
                        "E_ABORT"
                    }
                    _ => {
                        eval(&ctx, "document.close(); document.close(); ''");
                        "E_ABORT"
                    }
                };
                assert_eq!(ends(&ctx).await, ended, "{how}");
                assert!(windows().is_empty(), "{how}");
            }
            let refused = opened_over(&ctx, &app, "http://id.example/".into(), CALLBACK.into());
            assert!(refused.is_err(), "it throws at once");
        })
        .await;
    }

    /// A mock's error keeps what tells it apart, so its caller hears what the real route's would.
    #[tokio::test(flavor = "current_thread")]
    async fn a_document_that_crashed_says_why() {
        use lxapp::web_document::TestDocument;
        with_app(async |ctx, session| {
            let page = session.page();
            let document = granted_to(&ctx, &page.visit(), START.into(), CALLBACK.into()).unwrap();
            ctx.global().set("document", document).unwrap();
            let source = eval(&ctx, "document.source");
            TestDocument::show(&page, &source).unwrap().crash();
            let why = "document.result.catch(error => error.code + ' ' + error.reason)";
            let why = ctx.eval_async::<String>(Source::from_bytes(why)).await;
            assert_eq!(why.unwrap(), "E_INVALID_STATE webviewCrashed");
        })
        .await;
    }

    #[cfg(feature = "runtime")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_mock_grants_to_the_page_that_called_and_to_no_other() {
        use lxapp::web_document::TestDocument;
        with_app(async |ctx, session| {
            let (page, other) = (session.page(), session.page());
            let grants = |page| {
                let invocation = session.invocation(page);
                let grants = crate::network::page_grants(&ctx, &invocation, grant_to).unwrap();
                ctx.global().set("grants", grants).unwrap();
            };
            let grant = format!("grants('{START}', {{ callbackUrl: '{CALLBACK}' }})");
            grants(Some(&page));
            let source = eval(&ctx, &format!("(globalThis.document = {grant}).source"));
            assert!(TestDocument::show(&other, &source).is_err());
            assert!(
                TestDocument::show(&page, &source)
                    .unwrap()
                    .goes_to(CALLBACK)
            );
            assert_eq!(ends(&ctx).await, CALLBACK);

            grants(None);
            let refused = format!("try {{ {grant}; 'granted' }} catch (error) {{ error.code }}");
            assert_eq!(eval(&ctx, &refused), "E_INVALID_ARG");
        })
        .await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_granted_document_has_the_source_its_page_shows() {
        use lxapp::web_document::TestDocument;
        with_app(async |ctx, session| {
            let page = session.page();
            let visit = page.visit();
            for closed in [false, true] {
                let document = granted_to(&ctx, &visit, START.into(), CALLBACK.into()).unwrap();
                ctx.global().set("document", document).unwrap();
                let source = eval(&ctx, "document.source");
                let shown = TestDocument::show(&page, &source).unwrap();
                if closed {
                    eval(&ctx, "document.close(); ''");
                    assert_eq!(ends(&ctx).await, "E_ABORT");
                } else {
                    assert!(shown.goes_to(CALLBACK));
                    assert_eq!(ends(&ctx).await, CALLBACK);
                }
            }
        })
        .await;
    }
}
