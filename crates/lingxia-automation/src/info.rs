//! `LxAppDriver` — one selected lxapp's page, navigation, and Logic surfaces.

use crate::resolve::{json_to_js, upgrade_authorized};
use crate::{host, nav, page};
use lxapp::LxApp;
use rong::{
    Class, FromJSObject, HostError, IntoJSObject, JSContext, JSObject, JSResult, JSValue, js_class,
    js_method,
};
use std::sync::{Arc, Weak};
use std::time::Duration;

fn normalize_surface_layout_keys(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Array(values) => {
            for value in values {
                normalize_surface_layout_keys(value);
            }
        }
        serde_json::Value::Object(fields) => {
            for value in fields.values_mut() {
                normalize_surface_layout_keys(value);
            }
            for (rust, js) in [
                ("app_id", "appId"),
                ("surface_id", "surfaceId"),
                ("active_id", "activeId"),
            ] {
                if let Some(value) = fields.remove(rust) {
                    fields.insert(js.to_string(), value);
                }
            }
        }
        _ => {}
    }
}

/// Map every surface id in the layout to its owner identity, so a test can
/// find a surface by app or declaration without a runtime id from Logic.
fn attach_surface_identities(app: &LxApp, layout: &mut serde_json::Value) {
    let Some(fields) = layout.as_object_mut() else {
        return;
    };
    let entry_ids = |name: &str, id_field: &str| -> Vec<String> {
        fields
            .get(name)
            .and_then(|list| list.as_array())
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.get(id_field)?.as_str().map(str::to_string))
            .collect()
    };
    let mut ids: Vec<String> = fields
        .get("mains")
        .and_then(|mains| mains.as_array())
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_string))
        .collect();
    ids.extend(entry_ids("asides", "id"));
    ids.extend(entry_ids("floats", "id"));
    if let Some(items) = fields
        .get("mainSwitcher")
        .and_then(|switcher| switcher.get("items"))
        .and_then(|items| items.as_array())
    {
        ids.extend(
            items
                .iter()
                .filter_map(|item| item.get("surfaceId")?.as_str().map(str::to_string)),
        );
    }
    let mut identities = serde_json::Map::new();
    for id in ids {
        if identities.contains_key(&id) {
            continue;
        }
        if let Some(identity) = app.shell_surface_identity(&id)
            && let Ok(identity) = serde_json::to_value(identity)
        {
            identities.insert(id, identity);
        }
    }
    fields.insert(
        "identities".to_string(),
        serde_json::Value::Object(identities),
    );
}

#[js_class(clone)]
pub(crate) struct JSLxAppDriver {
    lxapp: Weak<LxApp>,
    appid: Arc<str>,
}

impl JSLxAppDriver {
    pub(crate) fn new(lxapp: &Arc<LxApp>) -> Self {
        Self {
            lxapp: Arc::downgrade(lxapp),
            appid: Arc::from(lxapp.appid.as_str()),
        }
    }
}

/// A failed Logic evaluation. A script that threw is `E_EVAL_SCRIPT`, and a coded
/// throw (an `lx.*` error) rides along as `data.cause`, as a page action's does.
fn logic_eval_error(error: lxapp::EvalError) -> HostError {
    match error {
        lxapp::EvalError::Thrown(thrown) => {
            let error = crate::error::coded(crate::error::E_EVAL_SCRIPT, thrown.message());
            if thrown.is(lingxia_error::code::INTERNAL) {
                return error;
            }
            crate::error::with_json_data(error, &serde_json::json!({ "cause": thrown }))
        }
        lxapp::EvalError::Unavailable(error) => {
            let shown = error.to_string();
            crate::error::coded(crate::error::code_for(&shown), shown)
        }
    }
}

#[derive(FromJSObject)]
struct JSEvalOptions {
    script: String,
    #[js_name = "timeoutMs"]
    timeout_ms: Option<u64>,
    /// Resolve to `{ value, calls }`, where `calls` lists the `lx.*` members the
    /// script reached. Off by default: it changes the shape of the result, and
    /// only the test runner has a use for it.
    #[js_name = "captureCalls"]
    capture_calls: Option<bool>,
}

#[derive(FromJSObject)]
struct JSAsideCollapseOptions {
    collapsed: bool,
}

#[derive(Debug, Clone, IntoJSObject)]
struct JSPageConfig {
    name: String,
    path: String,
}

#[js_class(rename = "LxAppDriver")]
impl JSLxAppDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_ILLEGAL_CONSTRUCTOR,
            "Use lx.automation().lxapp()",
        )
        .into())
    }

    /// Reading `page`/`nav` never throws; their methods check the calling
    /// context and reject with `E_AUTOMATION_PRIVILEGE` when it may not drive
    /// this lxapp.
    #[js_method(getter, enumerable)]
    fn page(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(
            Class::lookup::<page::JSPageDriver>(&ctx)?.instance(page::JSPageDriver::new(
                self.lxapp.clone(),
                self.appid.clone(),
            )),
        )
    }

    /// The window feedback layer over this lxapp's window: its toast and dialogs.
    #[js_method(getter, enumerable)]
    fn feedback(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<page::JSFeedbackDriver>(&ctx)?
            .instance(page::JSFeedbackDriver::new(self.lxapp.clone())))
    }

    /// Dev-only system dialog answer booking and normalized native request recording.
    #[js_method(getter, enumerable)]
    fn system(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::system::JSSystemDriver>(&ctx)?
            .instance(crate::system::JSSystemDriver::new(self.appid.clone())))
    }

    #[js_method(getter, enumerable)]
    fn nav(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<nav::JSNavDriver>(&ctx)?
            .instance(nav::JSNavDriver::new(self.lxapp.clone())))
    }

    /// Test-only routing of this lxapp's Logic `fetch`, scoped to the host
    /// automation run that installs the routes. Reading the property never
    /// throws; calls outside a host run (or in a build without the automation
    /// runtime) reject.
    #[js_method(getter, enumerable)]
    fn network(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::network::JSNetworkDriver>(&ctx)?
            .instance(crate::network::JSNetworkDriver::new(self.lxapp.clone())))
    }

    /// This lxapp's mocks in the host run: `use(file, variant?)` installs a
    /// scenario, `reset()` starts handler state over. Reading the property
    /// never throws; calls outside a host run (or in a build without the
    /// automation runtime) reject.
    #[js_method(getter, enumerable)]
    fn mock(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::network::JSMockDriver>(&ctx)?
            .instance(crate::network::JSMockDriver::new(self.lxapp.clone())))
    }

    /// Checkpoint and roll back the isolated data profile of a host run.
    /// Reading the property never throws; calls outside an isolated run
    /// reject with `E_PROFILE_NOT_ISOLATED`.
    #[js_method(getter, enumerable)]
    fn profile(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::profile::JSProfileDriver>(&ctx)?
            .instance(crate::profile::JSProfileDriver::new(self.lxapp.clone())))
    }

    /// Test clock for this lxapp's Logic, scoped to the host automation run.
    /// Reading the property never throws; calls outside a host run reject.
    #[js_method(getter, enumerable)]
    fn clock(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::clock::JSClockDriver>(&ctx)?
            .instance(crate::clock::JSClockDriver::new(self.lxapp.clone())))
    }

    /// The dialogs this lxapp's Logic opens while a spec of a host run
    /// watches it. Reading the property never throws; calls outside a host
    /// run reject.
    #[js_method(getter, enumerable)]
    fn dialogs(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::dialogs::JSDialogDriver>(&ctx)?
            .instance(crate::dialogs::JSDialogDriver::new(self.lxapp.clone())))
    }

    #[js_method]
    async fn info(&self, ctx: JSContext) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let info = serde_json::to_value(app.runtime_info())
            .map_err(|err| crate::auto_err(err.to_string()))?;
        json_to_js(&ctx, &crate::js_payload::runtime_info(info))
    }

    #[js_method]
    async fn pages(&self, ctx: JSContext) -> JSResult<Vec<JSPageConfig>> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let pages = app
            .runtime_info()
            .page_entries
            .into_iter()
            .map(|entry| JSPageConfig {
                name: entry.name,
                path: entry.path,
            })
            .collect();
        Ok(pages)
    }

    /// Read the authoritative surface layout that the host skin reconciles.
    /// This is intentionally automation-only: app behavior should use the
    /// public SurfaceHandle contract instead of inspecting host layout state.
    #[js_method(rename = "surfaceLayout")]
    async fn surface_layout(&self, ctx: JSContext) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let layout = app
            .surface_derived_layout()
            .ok_or_else(|| crate::error::not_supported("surface layout is unavailable"))?;
        let mut layout = serde_json::to_value(layout)
            .map_err(|err| crate::error::internal(format!("serialize surface layout: {err}")))?;
        normalize_surface_layout_keys(&mut layout);
        crate::js_payload::surface_layout(&mut layout, lxapp::display_right_to_left());
        attach_surface_identities(&app, &mut layout);
        json_to_js(&ctx, &layout)
    }

    /// Collapse or restore a shell aside slot (`"panel"` or `"native"`).
    #[js_method(rename = "setAsideCollapsed")]
    async fn set_aside_collapsed(
        &self,
        ctx: JSContext,
        slot: String,
        options: JSAsideCollapseOptions,
    ) -> JSResult<bool> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        Ok(app.set_shell_slot_collapsed(&slot, options.collapsed))
    }

    /// Evaluate in the selected lxapp's Logic runtime. A driver created by a
    /// session test is safe; evaluating the calling Logic context rejects to
    /// avoid a re-entrant deadlock.
    #[js_method]
    async fn eval(&self, ctx: JSContext, options: JSEvalOptions) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        host::reject_self(&ctx, &app, "eval")?;
        let timeout = Duration::from_millis(options.timeout_ms.unwrap_or(5_000));
        let capture_calls = options.capture_calls.unwrap_or(false);
        let script = options.script;
        let evaluation = async move {
            if capture_calls {
                app.eval_logic_capturing_calls(script).await
            } else {
                app.eval_logic(script).await
            }
        };
        let value = tokio::time::timeout(timeout, evaluation)
            .await
            .map_err(|_| crate::error::coded(crate::error::E_TIMEOUT, "lxapp eval timed out"))?
            .map_err(logic_eval_error)?;
        json_to_js(&ctx, &value)
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_surface_layout_keys;

    #[test]
    fn surface_layout_snapshot_uses_javascript_field_names_recursively() {
        let mut value = serde_json::json!({
            "content": { "app_id": "demo" },
            "tree": {
                "active_id": "root",
                "children": [{ "surface_id": "root" }]
            }
        });

        normalize_surface_layout_keys(&mut value);

        assert_eq!(value["content"]["appId"], "demo");
        assert_eq!(value["tree"]["activeId"], "root");
        assert_eq!(value["tree"]["children"][0]["surfaceId"], "root");
        assert!(value["content"].get("app_id").is_none());
    }
}
