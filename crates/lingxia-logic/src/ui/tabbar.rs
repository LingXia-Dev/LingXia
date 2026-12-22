use crate::i18n::{js_internal_error, js_invalid_parameter_error, js_state_error};
use lxapp::LxApp;
use lxapp::tabbar::TabBarPatch;
use rong::{JSContext, JSObject, JSResult};

/// The tab bar declared by this lxapp: visibility, items and badges.
fn namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &crate::namespace::app(ctx)?, "tabBar")
}

/// Patch this lxapp's tab bar: items by tab name, badges and visibility. Unset
/// fields stay; the bar's colours are the theme's roles.
///
/// @platform macOS, Windows: the bar is the sidebar, which takes the host theme.
/// @throws {E_INVALID_ARG} An unknown field, or a name that is not a tab.
/// @throws {E_INVALID_STATE} The app declares no tab bar; `reason` is `'tabBarNotDeclared'`.
async fn update(ctx: JSContext, patch: JSObject) -> JSResult<()> {
    let app = LxApp::from_ctx(&ctx)?;
    let json = patch
        .to_json_string()
        .map_err(|_| js_invalid_parameter_error("tabBar: expected a JSON-compatible object"))?;
    let patch: TabBarPatch = serde_json::from_str(&json)
        .map_err(|error| js_invalid_parameter_error(format!("tabBar: {error}")))?;
    app.commit_tabbar(patch)
        .await
        .map_err(|error| match error.code() {
            lingxia_error::code::INVALID_ARG => js_invalid_parameter_error(error.message()),
            lingxia_error::code::NOT_FOUND => js_state_error("tabBarNotDeclared", error.message()),
            _ => js_internal_error(error.message()),
        })
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_property(ctx)?;
    register_api(ctx)
}

rong::js_api! {
    fn register_property(ctx) {
        namespace LxAppApi = crate::namespace::app(ctx)?;
        const tabBar: "TabBarApi" = namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_api(ctx) {
        namespace TabBarApi = namespace(ctx)?;
        fn update(ts_params = "patch: TabBarPatch") = update;
    }
}
