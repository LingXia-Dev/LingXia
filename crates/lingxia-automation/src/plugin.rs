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
    use lxapp::{PageSurfaceRequest, PageSurfaceTarget, SurfaceKind, SurfacePosition, SurfaceRole};
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let home = lxapp::automation::home_appid()
        .and_then(lxapp::try_get)
        .ok_or_else(|| auto_err("plugin.openUrlCallback: the home lxapp is not running"))?;
    let request = PageSurfaceRequest::new(
        format!(
            "automation-url-callback-{}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ),
        PageSurfaceTarget::Url(url),
    )
    .kind(SurfaceKind::Overlay)
    .role(SurfaceRole::Float)
    .width_ratio(1.0)
    .height_ratio(DEFAULT_SHEET_HEIGHT_RATIO)
    .position(SurfacePosition::Bottom);
    let surface = home
        .open_url_callback_surface(callback_url, request)
        .map_err(open_err)?;
    surface.wait().await.map_err(|_| {
        error::coded(
            lingxia_error::code::ABORT,
            "plugin.openUrlCallback: the sheet was dismissed before the callback",
        )
        .into()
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
        let callback = options
            .get::<_, JSValue>("callbackUrl")
            .map_err(|_| invalid_arg("options.callbackUrl must be a string or a URL"))?;
        let callback_url = crate::resolve::url_text(callback, "options.callbackUrl")?;
        url_callback(url, callback_url).await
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
