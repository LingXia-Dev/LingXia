use crate::error;
use crate::lx::extension::{LxPluginScope, with_registered_extensions};
use crate::lxapp::LxApp;
use crate::plugin;
use lingxia_log::{LogBuilder, LogLevel, LogTag};
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, Source, error::HostError};

fn lxapp_err_to_js(err: lingxia_error::Error) -> rong::RongJSError {
    let code_static: &'static str = match err.code() {
        "6002" => "6002",
        "E_INVALID_STATE" => rong::error::E_INVALID_STATE,
        "E_PERMISSION_DENIED" => "E_PERMISSION_DENIED",
        "E_NOT_FOUND" => rong::error::E_NOT_FOUND,
        "E_INVALID_ARG" => rong::error::E_INVALID_ARG,
        "E_NOT_SUPPORTED" => rong::error::E_NOT_SUPPORTED,
        _ => rong::error::E_INTERNAL,
    };
    let mut host = HostError::new(code_static, err.message().to_string());
    if let Some(reason) = err.reason() {
        host = host.with_data(rong::error::ErrorData::Object(
            [(
                "reason".to_string(),
                rong::error::ErrorData::String(reason.to_string()),
            )]
            .into_iter()
            .collect(),
        ));
    } else if let Some(Value::String(s)) = err.data() {
        host = host.with_data(rong::error::ErrorData::String(s.clone()));
    }
    host.into()
}

use serde_json::Value;

fn build_plugin_console(
    ctx: &JSContext,
    host_appid: String,
    plugin_id: String,
) -> JSResult<JSObject> {
    let format_fn: JSFunc = ctx.eval(Source::from_bytes(
        r#"(function(...args) {
            return args.map((v) => {
                if (typeof v === "string") return v;
                if (v instanceof Error) return v.stack || v.message || String(v);
                try { return JSON.stringify(v); } catch (_) { return String(v); }
            }).join(" ");
        })"#,
    ))?;

    let make_level = |level: LogLevel, name: &'static str| -> JSResult<JSFunc> {
        let appid = host_appid.clone();
        let pid = plugin_id.clone();
        let fmt = format_fn.clone();
        let emit_raw = JSFunc::new(ctx, move |msg: String| {
            LogBuilder::new(LogTag::LxAppServiceConsole, msg)
                .with_level(level)
                .with_appid(appid.clone())
                .with_plugin(pid.clone());
        })?;
        let wrapper: JSFunc = ctx
            .eval::<JSFunc>(Source::from_bytes(
                "(function(fmt, emit) { return function(...args) { emit(fmt(...args)); }; })",
            ))?
            .call(None, (fmt, emit_raw))?;
        wrapper.name(name)
    };

    let console_obj = JSObject::new(ctx);
    console_obj.set("log", make_level(LogLevel::Info, "log")?)?;
    console_obj.set("info", make_level(LogLevel::Info, "info")?)?;
    console_obj.set("warn", make_level(LogLevel::Warn, "warn")?)?;
    console_obj.set("error", make_level(LogLevel::Error, "error")?)?;
    console_obj.set("debug", make_level(LogLevel::Debug, "debug")?)?;
    Ok(console_obj)
}

fn get_or_create_plugin_lx(
    ctx: &JSContext,
    lxapp: &std::sync::Arc<LxApp>,
    plugin_id: &str,
) -> JSResult<JSObject> {
    if let Some(existing) = super::runtime_ctx::get_plugin_lx_scope(ctx, plugin_id)? {
        return Ok(existing);
    }

    let host_lx: JSObject = ctx.global().get("lx")?;
    let create_proto: JSFunc = ctx.global().get::<_, JSObject>("Object")?.get("create")?;
    let plugin_lx: JSObject = create_proto.call(None, (host_lx,))?;

    let scope = LxPluginScope::new(lxapp.clone(), plugin_id.to_string());
    let mut init_err: Option<rong::RongJSError> = None;
    with_registered_extensions(lxapp.app_session_class(), |extensions| {
        for ext in extensions {
            if let Err(err) = ext.init_plugin_scope(ctx, &plugin_lx, &scope) {
                init_err = Some(err);
                break;
            }
        }
    });
    if let Some(err) = init_err {
        return Err(err);
    }
    // A no-op unless a dev playground set grants for this plugin.
    #[cfg(feature = "dev")]
    {
        let apply_grants: JSFunc = ctx.global().get("__LX_APPLY_PLUGIN_GRANTS__")?;
        apply_grants.call::<_, ()>(None, (plugin_id.to_string(), plugin_lx.clone()))?;
    }

    if let Ok(scopes) = ctx.global().get::<_, JSObject>("__LX_PLUGIN_SCOPES__") {
        let _ = scopes.set(plugin_id, plugin_lx.clone());
    }
    super::runtime_ctx::set_plugin_lx_scope(ctx, plugin_id, plugin_lx.clone())?;
    Ok(plugin_lx)
}

pub(crate) async fn ensure_plugin_logic_loaded_by_id(
    ctx: &JSContext,
    lxapp: &std::sync::Arc<LxApp>,
    plugin_id: &str,
    decl: &crate::lxapp::config::LxPlugin,
) -> JSResult<()> {
    // Boxed: the install's state is large, and every page creation would carry it on the
    // Logic thread's stack, plugin or not.
    let locked = Box::pin(plugin::ensure_plugin_installed_for_lxapp(
        lxapp, plugin_id, decl,
    ))
    .await
    .map_err(lxapp_err_to_js)?;

    let plugin_lx = get_or_create_plugin_lx(ctx, lxapp, plugin_id)?;

    let Some(logic_js_path) = locked.logic_js_path() else {
        return Ok(());
    };

    let should_load = super::runtime_ctx::mark_plugin_loaded_if_new(ctx, plugin_id)?;
    if !should_load {
        return Ok(());
    }

    let load_result: JSResult<()> = async {
        let raw_bytes = tokio::fs::read(&logic_js_path).await.map_err(|e| {
            HostError::new(
                rong::error::E_IO,
                format!(
                    "Failed to read plugin logic {}: {}",
                    logic_js_path.display(),
                    e
                ),
            )
        })?;
        let raw_code = String::from_utf8(raw_bytes).map_err(|e| {
            HostError::new(
                rong::error::E_INTERNAL,
                format!(
                    "Plugin logic {} is not UTF-8: {}",
                    logic_js_path.display(),
                    e
                ),
            )
        })?;

        // Keep the wrapper prefix on line 1 with no newline before `raw_code` so
        // stack trace line numbers in the plugin's `logic.js` never shift (`lxplugin.md` §二).
        let wrapped = format!("(function (lx, registerPlugin, console) {{{raw_code}\n}})");
        let source = Source::from_bytes(wrapped.into_bytes())
            .with_name(format!("lxplugin/{plugin_id}/logic.js"));
        let wrapper_fn: JSFunc = ctx.eval(source)?;

        let make_register: JSFunc = ctx.global().get("__LX_MAKE_PLUGIN_REGISTER__")?;
        let register_fn: JSValue = make_register.call(None, (plugin_id.to_string(),))?;
        let plugin_console = build_plugin_console(ctx, lxapp.appid.clone(), plugin_id.to_string())?;

        wrapper_fn.call::<_, ()>(None, (plugin_lx, register_fn, plugin_console))?;
        Ok(())
    }
    .await;

    if let Err(e) = &load_result {
        let _ = super::runtime_ctx::unmark_plugin_loaded(ctx, plugin_id);
        error!("Failed to load plugin logic.js: {}", e)
            .with_appid(lxapp.appid.clone())
            .with_plugin(plugin_id.to_string());
    }

    load_result
}

pub(crate) async fn ensure_plugin_logic_loaded_for_page_path(
    ctx: &JSContext,
    page_path: &str,
) -> JSResult<()> {
    let Some((plugin_id, _)) = plugin::parse_plugin_page_path(page_path) else {
        return Ok(());
    };
    let lxapp = LxApp::from_ctx(ctx)?;
    let decl = lxapp
        .config()
        .plugins
        .values()
        .find(|d| d.lx_plugin_id == plugin_id)
        .cloned()
        .ok_or_else(|| {
            lxapp_err_to_js(lingxia_error::Error::not_found(format!(
                "Plugin not configured: {plugin_id}"
            )))
        })?;
    ensure_plugin_logic_loaded_by_id(ctx, &lxapp, &plugin_id, &decl).await
}

async fn require_plugin(ctx: JSContext, alias: String) -> JSResult<String> {
    let name = alias.trim();
    if name.is_empty() {
        return Err(HostError::new(
            rong::error::E_INVALID_ARG,
            "requirePlugin: plugin alias must not be empty",
        )
        .into());
    }
    let lxapp = LxApp::from_ctx(&ctx)?;
    let Some(decl) = lxapp.plugin_declaration_by_alias(name) else {
        error!("Plugin not configured: {}", name).with_appid(lxapp.appid.clone());
        return Err(lxapp_err_to_js(lingxia_error::Error::not_found(format!(
            "Plugin not configured: {name}"
        ))));
    };
    let plugin_id = decl.lx_plugin_id.clone();
    ensure_plugin_logic_loaded_by_id(&ctx, &lxapp, &plugin_id, &decl).await?;
    Ok(plugin_id)
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    let require_plugin = JSFunc::new(ctx, require_plugin)?;
    ctx.global().set("__LX_REQUIRE_PLUGIN__", require_plugin)?;

    let plugin_js = Source::from_bytes(include_str!("scripts/Plugin.js"));
    ctx.eval::<()>(plugin_js)?;
    #[cfg(feature = "dev")]
    ctx.eval::<()>(Source::from_bytes(include_str!("scripts/dev/Plugin.js")))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use rong::{Rong, RongJS, Source};

    /// Runs `script` after Plugin.js in a bare context; the script returns a JSON string.
    fn eval_after_plugin_js(script: &'static str) -> serde_json::Value {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let json = rt.block_on(async {
            let pool = Rong::<RongJS>::builder()
                .shared()
                .workers(1)
                .build()
                .unwrap();
            let worker = pool.worker(0).unwrap();
            let handle = worker
                .spawn(
                    async move |js_runtime, _receiver| -> rong::JSResult<String> {
                        let ctx = js_runtime.context();
                        super::init(&ctx)?;
                        ctx.eval::<String>(Source::from_bytes(script))
                    },
                )
                .await
                .unwrap();
            let json = handle.join().await.unwrap();
            pool.shutdown().unwrap();
            json
        });
        serde_json::from_str(&json).unwrap()
    }

    #[cfg(feature = "dev")]
    #[test]
    fn grants_layer_over_the_host_lx_without_hiding_its_other_members() {
        let seen = eval_after_plugin_js(
            r#"(() => {
                const hostLx = { auth: { signIn() { return "host"; }, account: { kind: "host", info() { return "info"; } } }, theme: "dark" };
                const pluginLx = Object.create(hostLx);
                __LX_SET_PLUGIN_GRANTS__("com.example.pay", {
                    auth: { account: { token() { return "granted"; } } },
                    wallet: { balance: 7 },
                });
                __LX_APPLY_PLUGIN_GRANTS__("com.example.pay", pluginLx);
                const untouched = Object.create(hostLx);
                __LX_APPLY_PLUGIN_GRANTS__("com.example.other", untouched);
                return JSON.stringify({
                    token: pluginLx.auth.account.token(),
                    info: pluginLx.auth.account.info(),
                    kind: pluginLx.auth.account.kind,
                    signIn: pluginLx.auth.signIn(),
                    theme: pluginLx.theme,
                    wallet: pluginLx.wallet.balance,
                    hostUnchanged: hostLx.auth.account.token === undefined,
                    otherUnchanged: untouched.auth === hostLx.auth && untouched.wallet === undefined,
                });
            })()"#,
        );
        assert_eq!(
            seen,
            serde_json::json!({
                "token": "granted",
                "info": "info",
                "kind": "host",
                "signIn": "host",
                "theme": "dark",
                "wallet": 7,
                "hostUnchanged": true,
                "otherUnchanged": true,
            })
        );
    }

    /// A granted layer over a class-backed member still calls its methods and getters on the
    /// instance, whose private state the layer does not have.
    #[cfg(feature = "dev")]
    #[test]
    fn grants_over_a_class_backed_member_keep_its_this() {
        let seen = eval_after_plugin_js(
            r#"(() => {
                class Account {
                    #token = "host-token";
                    token() { return this.#token; }
                    get length() { return this.#token.length; }
                }
                const account = new Account();
                const pluginLx = Object.create({ auth: { account } });
                __LX_SET_PLUGIN_GRANTS__("com.example.pay", {
                    auth: { account: { session() { return "granted"; } } },
                });
                __LX_APPLY_PLUGIN_GRANTS__("com.example.pay", pluginLx);
                const layered = pluginLx.auth.account;
                const detached = layered.token;
                return JSON.stringify({
                    session: layered.session(),
                    token: layered.token(),
                    detached: detached(),
                    length: layered.length,
                    layered: layered !== account,
                });
            })()"#,
        );
        assert_eq!(
            seen,
            serde_json::json!({
                "session": "granted",
                "token": "host-token",
                "detached": "host-token",
                "length": 10,
                "layered": true,
            })
        );
    }

    #[cfg(feature = "dev")]
    #[test]
    fn grants_set_later_reach_a_loaded_plugin_and_replace_the_previous_ones() {
        let seen = eval_after_plugin_js(
            r#"(() => {
                const hostLx = { auth: { signIn() { return "host"; } } };
                const pluginLx = Object.create(hostLx);
                __LX_APPLY_PLUGIN_GRANTS__("com.example.pay", pluginLx);
                __LX_PLUGIN_SCOPES__["com.example.pay"] = pluginLx;
                __LX_SET_PLUGIN_GRANTS__("com.example.pay", { auth: { account: { id: "a" } }, extra: 1 });
                const first = { id: pluginLx.auth.account.id, extra: pluginLx.extra };
                __LX_SET_PLUGIN_GRANTS__("com.example.pay", { auth: { account: { id: "b" } } });
                const second = { id: pluginLx.auth.account.id, extra: pluginLx.extra, own: Object.keys(pluginLx) };
                __LX_SET_PLUGIN_GRANTS__("com.example.pay", null);
                const cleared = { auth: pluginLx.auth === hostLx.auth, own: Object.keys(pluginLx) };
                return JSON.stringify({ first, second, cleared });
            })()"#,
        );
        assert_eq!(
            seen,
            serde_json::json!({
                "first": { "id": "a", "extra": 1 },
                "second": { "id": "b", "own": ["auth"] },
                "cleared": { "auth": true, "own": [] },
            })
        );
    }

    /// Mocks and grants are dev hooks: a product build's Logic has neither.
    #[test]
    fn plugin_dev_hooks_exist_only_in_dev_builds() {
        let seen = eval_after_plugin_js(
            r#"JSON.stringify([typeof __LX_SET_PLUGIN_MOCK__, typeof __LX_SET_PLUGIN_GRANTS__, typeof __LX_APPLY_PLUGIN_GRANTS__])"#,
        );
        let kind = if cfg!(feature = "dev") {
            "function"
        } else {
            "undefined"
        };
        assert_eq!(seen, serde_json::json!([kind, kind, kind]));
        assert!(!include_str!("scripts/Plugin.js").contains("MOCK"));
        assert!(!include_str!("scripts/Plugin.js").contains("GRANT"));
    }
}
