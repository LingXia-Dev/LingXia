//! Language preference access follows the native opening of one plugin.
mod plugin_views;

use lingxia::plugin_page::{self, PluginPagePlacement, PluginPageRequest};
use lxapp::{AppSessionClass, LxApp, LxAppDelegate, LxAppStartupOptions};
use plugin_views::{Views, calls, until, write};
use serde_json::{Value, json};
use std::sync::Arc;

const HOME: &str = "com.example.home";
const GUEST: &str = "com.example.guest";
const FIRST: &str = "com.example.first";
const SECOND: &str = "com.example.second";
const REGISTERED: &str = "com.example.registered";
const DENIED: &str = "E_PERMISSION_DENIED";

const PLUGIN: &str = r#"
    const seen = [];
    const probe = {
        seen, has: () => lx.control !== undefined,
        open() { lx.plugin.open({ page: "choose" }, { placement: "float" }); },
    };
    registerPlugin(probe);
    globalThis[ID] = probe;
    __registerDefinedPage("lxplugin/" + ID + "/pages/choose/index.js", {
        [Symbol.for("lingxia.page")]: true, data: {},
        setup() {
            const language = lx.control?.preferences.language;
            if (language) probe.kept = language;
            const first = language?.get() ?? "none";
            probe.first = first;
            return { actions: {
                inspect() {
                    return {
                        first, current: language.get(), resolved: lx.app.language.get(),
                        own: Object.hasOwn(lx, "control"),
                        control: Object.keys(lx.control), preferences: Object.keys(lx.control.preferences),
                        exposed: "exit" in lx.control || "appearance" in lx.control.preferences ||
                            "contrast" in lx.control.preferences,
                    };
                },
                follow() { language.watch(value => seen.push(value)); },
                async choose(value) { await language.set(value); return [language.get(), lx.app.language.get()]; },
            } };
        },
    });
"#;

async fn eval(app: &LxApp, script: &str) -> Value {
    app.eval_logic(script.into()).await.unwrap()
}

async fn denied(app: &LxApp, source: &str) {
    let script = format!(
        r#"(async () => {{
        const {{ get, set, watch }} = {source};
        const code = async f => {{ try {{ await f(); return "allowed"; }} catch (e) {{ return e.code; }} }};
        return [await code(get), await code(() => set("bad tag")), await code(() => watch(null))];
    }})()"#
    );
    assert_eq!(
        eval(app, &script).await,
        json!([DENIED, DENIED, DENIED]),
        "{source}"
    );
}

fn open(appid: &str) -> Arc<LxApp> {
    let app = lxapp::open_lxapp(appid, LxAppStartupOptions::new("")).unwrap();
    app.clone().on_lxapp_opened(String::new(), app.session_id());
    app
}

#[tokio::test(flavor = "multi_thread")]
async fn language_follows_the_native_page_across_both_owner_classes() {
    let store = lingxia::testing::TestStore::__new(lxapp::host::register_builtin_routes).home(HOME);
    lxapp::register_gpu_page_view_factory(Arc::new(Views)).unwrap();
    lxapp::plugin_page::register_plugin(REGISTERED, "^1.0.0", &[]).unwrap();
    let platform = store.platform();
    for id in [FIRST, SECOND, REGISTERED] {
        let manifest = json!({
            "minRuntime": env!("CARGO_PKG_VERSION"),
            "lxPluginId": id, "version": "1.0.0", "logic": true, "renderer": "gpu",
            "pages": [{ "name": "choose", "path": "pages/choose/index.js" }],
        });
        for (path, text) in [
            ("lxplugin.json", manifest.to_string()),
            ("pages/choose/index.js", "export {};".into()),
            ("logic.js", format!("const ID = '{id}';{PLUGIN}")),
        ] {
            platform.put_asset(format!("lxplugin/{id}/{path}"), text.into_bytes());
        }
    }

    let root = tempfile::tempdir().unwrap();
    for id in [HOME, GUEST] {
        let mut manifest = json!({
            "minRuntime": env!("CARGO_PKG_VERSION"),
            "appId": id, "version": "1.0.0", "logic": true, "renderer": "gpu",
            "pages": [{ "name": "home", "path": "pages/home/index.js" }],
        });
        let mut logic = "__registerPage('pages/home/index.js', { data: {} });".to_string();
        if id == HOME {
            manifest["plugins"] = json!({
                "first": { "lxPluginId": FIRST, "version": "^1.0.0" },
                "second": { "lxPluginId": SECOND, "version": "^1.0.0" },
            });
            logic.push_str(
                r#"__registerApp({ async onLaunch() {
                const first = await requirePlugin("first");
                const second = await requirePlugin("second");
                globalThis.start = [first.has(), second.has()];
            }});"#,
            );
        } else {
            logic.push_str("__registerApp({});");
        }
        let dir = root.path().join(id);
        write(
            &dir,
            &[
                ("lxapp.json", &manifest.to_string()),
                ("logic.js", &logic),
                ("pages/home/index.js", "export {};"),
            ],
        );
        lxapp::register_dev_bundle_source(id, dir);
    }

    let guest = open(GUEST);
    let second = format!("globalThis['{SECOND}']");
    let native = |id| plugin_page::open(PluginPageRequest::new(id), PluginPagePlacement::Cover);
    for (id, class, choice) in [
        (FIRST, AppSessionClass::ControlApp, "zh-CN"),
        (REGISTERED, AppSessionClass::StandardApp, "en-US"),
    ] {
        let page = native(id).await.unwrap();
        let owner = page.host().clone();
        let instance = page.page_instance_id();
        let probe = format!("globalThis['{id}']");
        assert_eq!(owner.app_session_class(), class);
        let prior = lxapp::display_language_state().preference.to_string();
        assert_eq!(
            calls(instance, "inspect").await.unwrap(),
            json!({
                "first": prior, "current": prior, "resolved": lxapp::display_language(),
                "own": true, "control": ["preferences"], "preferences": ["language"], "exposed": false,
            })
        );
        if id == FIRST {
            assert_eq!(eval(&owner, "globalThis.start").await, json!([true, false]));
            native(SECOND).await.unwrap().close();
            denied(&owner, &format!("{second}.kept")).await;
            denied(&guest, "lx.control.preferences.language").await;
        } else {
            denied(&owner, "lx.control.preferences.language").await;
        }
        calls(instance, "follow").await.unwrap();
        let choose = |value| plugin_views::calls_with(instance, "choose", Some(json!(value)));
        assert_eq!(choose("bad tag").await.unwrap_err(), "E_INVALID_ARG");
        assert_eq!(choose(choice).await.unwrap(), json!([choice, choice]));
        assert_eq!(lxapp::display_language_state().preference.as_str(), choice);
        assert_eq!(eval(&guest, "lx.app.language.get()").await, choice);
        let seen = format!("{probe}.seen");
        until("watch sees the change", async || {
            (eval(&owner, &seen).await == json!([prior, choice])).then_some(())
        })
        .await;
        page.close();
        denied(&owner, &format!("{probe}.kept")).await;
        assert_eq!(eval(&owner, &format!("{probe}.has()")).await, false);

        let reopened = native(id).await.unwrap();
        lxapp::set_display_language_preference("auto".parse().unwrap()).unwrap();
        assert_eq!(eval(&owner, &seen).await, json!([prior, choice]));
        reopened.close();
    }

    let home = open(HOME);
    assert_eq!(
        eval(
            &home,
            "typeof lx.control.exit + ':' + typeof lx.control.preferences.appearance.get"
        )
        .await,
        "function:function"
    );
    eval(&home, &format!("{second}.open()")).await;
    until("lxapp-opened page runs setup", async || {
        (eval(&home, &format!("{second}.first ?? null")).await == "none").then_some(())
    })
    .await;
    assert_eq!(eval(&home, &format!("{second}.has()")).await, false);
}
