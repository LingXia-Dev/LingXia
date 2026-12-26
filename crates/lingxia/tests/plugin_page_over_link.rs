//! A link or a notification started the app in another lxapp and home was never opened: native
//! code's plugin pages open over it with home's Logic alone.

use lingxia::plugin_page::{
    self, PluginPage, PluginPagePlacement, PluginPageRequest, PluginPageResult,
};
use lxapp::feedback::{FeedbackAnswer, FeedbackDialog, FeedbackLayer, FeedbackToast};
use lxapp::host::{
    ExtensionAccess, HostCancel, HostFuture, HostHandler, HostInvocationContext, HostOutput,
    HostRegistration, HostRegistrationEntry, RouteAudience,
};
use lxapp::{LxAppDelegate, LxAppUiEventResult, LxAppUiEventType};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::oneshot;

mod plugin_views;
use plugin_views::{Views, calls, calls_with, plugin, until, write};

const HOME: &str = "com.example.unopened-home";
const LINKED: &str = "com.example.linked";
const ACCOUNT: &str = "com.example.linked-account";
const PAY: &str = "com.example.linked-pay";
const COVER: PluginPagePlacement = PluginPagePlacement::Cover;
const SHEET: PluginPagePlacement = PluginPagePlacement::Sheet { height_ratio: 0.8 };
const DRAWER: PluginPagePlacement = PluginPagePlacement::Drawer { width: 320.0 };

/// A native extension home declares, such as the one that registers for push messages.
const PUSH: &str = "com.example.push";

struct Register;

impl HostHandler for Register {
    fn call<'a>(
        &'a self,
        _: HostInvocationContext,
        _: Option<String>,
        _: HostCancel,
    ) -> HostFuture<'a> {
        Box::pin(async { Ok(HostOutput::Json(r#""registered""#.into())) })
    }
}

fn __lingxia_install_routes() {
    lxapp::host::register_builtin_routes();
    lxapp::host::register_linked_extensions(&[(PUSH, "1.0.0")]);
    let audience = RouteAudience::AppSessionOnly;
    let route = HostRegistration::new("push", "register", audience, Arc::new(Register));
    let route = HostRegistrationEntry::Handler(route);
    lxapp::host::register_host_entry(route.in_extension(PUSH, ExtensionAccess::Default));
}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

fn package(dir: &Path, appid: &str, on_launch: &str) {
    let mut manifest = json!({
        "appId": appid, "version": "1.0.0", "logic": true, "renderer": "gpu",
        "pages": [
            { "name": "home", "path": "pages/home/index.js" },
            { "name": "welcome", "path": "pages/welcome/index.js" },
        ],
    });
    if appid == HOME {
        manifest["plugins"] = json!({
            "account": { "lxPluginId": ACCOUNT, "version": "^1.0.0" },
            "pay": { "lxPluginId": PAY, "version": "^1.0.0" },
        });
        manifest["nativeExtensions"] = json!({ PUSH: "1.0" });
    }
    let logic = format!(
        r#"globalThis.heard = [];
        const hear = what => {{ globalThis.heard.push(what); }};
        __registerApp({{
            async onLaunch() {{ hear("launch"); {on_launch} }},
            onShow(e) {{ hear(`show ${{e.reason}}`); }},
            onHide(e) {{ hear(`hide ${{e.reason}}`); }},
        }});
        __registerPage("pages/home/index.js", {{ data: {{}} }});
        __registerPage("pages/welcome/index.js", {{ data: {{}} }});"#
    );
    write(
        dir,
        &[
            ("lxapp.json", &manifest.to_string()),
            ("pages/home/index.js", "export {};"),
            ("pages/welcome/index.js", "export {};"),
            ("logic.js", &logic),
        ],
    );
}

struct Phone {
    store: lingxia::testing::TestStore,
    root: tempfile::TempDir,
}

/// The window's layer of toasts and dialogs, and what each lxapp has on it.
#[derive(Default)]
struct Shown {
    toasts: Vec<(String, String)>,
    dialogs: Vec<(String, String, oneshot::Sender<FeedbackAnswer>)>,
}

static SHOWN: Mutex<Shown> = Mutex::new(Shown {
    toasts: Vec::new(),
    dialogs: Vec::new(),
});

struct Layer;

impl FeedbackLayer for Layer {
    fn toast(&self, appid: &str, toast: FeedbackToast) -> Result<(), String> {
        let mut shown = SHOWN.lock().unwrap();
        shown.toasts = vec![(appid.into(), toast.title)];
        Ok(())
    }
    fn hide_toast(&self, appid: &str) {
        SHOWN
            .lock()
            .unwrap()
            .toasts
            .retain(|toast| toast.0 != appid);
    }
    fn dialog(
        &self,
        appid: &str,
        _: &str,
        dialog: FeedbackDialog,
    ) -> Result<oneshot::Receiver<FeedbackAnswer>, String> {
        let title = match dialog {
            FeedbackDialog::Alert { title, .. } | FeedbackDialog::Confirm { title, .. } => title,
            FeedbackDialog::Sheet { items, .. } => items.join(","),
        };
        let (answer, answered) = oneshot::channel();
        let dialog = (appid.into(), title, answer);
        SHOWN.lock().unwrap().dialogs.push(dialog);
        Ok(answered)
    }
    fn dismiss(&self, appid: &str) {
        let mut shown = SHOWN.lock().unwrap();
        while let Some(at) = shown.dialogs.iter().position(|it| it.0 == appid) {
            let _ = shown.dialogs.remove(at).2.send(FeedbackAnswer::Cancelled);
        }
    }
    fn forget(&self, appid: &str) {
        self.hide_toast(appid);
        self.dismiss(appid);
    }
    fn contrast_changed(&self) {}
}

fn toasts() -> Vec<(String, String)> {
    SHOWN.lock().unwrap().toasts.clone()
}

fn dialogs() -> Vec<(String, String)> {
    let shown = SHOWN.lock().unwrap();
    let titles = shown.dialogs.iter();
    titles.map(|it| (it.0.clone(), it.1.clone())).collect()
}

/// The person answers home's dialog `title` once it shows.
async fn answers(title: &str, answer: FeedbackAnswer) {
    until(title, async || (!dialogs().is_empty()).then_some(())).await;
    assert_eq!(dialogs(), [(HOME.to_string(), title.to_string())]);
    let dialog = SHOWN.lock().unwrap().dialogs.remove(0);
    dialog.2.send(answer).unwrap();
}

/// The app's process has started; nothing is on screen, and home's `onLaunch` does `on_launch`.
/// One test at a time has it.
async fn starts(on_launch: &str) -> tokio::sync::MutexGuard<'static, Phone> {
    static PHONE: OnceLock<tokio::sync::Mutex<Phone>> = OnceLock::new();
    let phone = PHONE.get_or_init(|| {
        let store = lingxia::testing::TestStore::__new(__lingxia_install_routes).home(HOME);
        lxapp::register_gpu_page_view_factory(Arc::new(Views)).unwrap();
        lxapp::feedback::register_feedback_layer(Box::new(Layer));
        let root = tempfile::tempdir().unwrap();
        for id in [ACCOUNT, PAY] {
            let page = format!("lxplugin/{id}/pages/signin/index.js");
            let logic = format!(
                r#"__registerPage("{page}", {{ data: {{}}, actions: {{
                    greet() {{ return "hello"; }},
                    async wrongPassword() {{
                        lx.ui.toast("wrong password");
                        await lx.ui.alert("wrong password");
                        const again = await lx.ui.confirm("try again?");
                        const other = await lx.ui.actionSheet({{
                            items: [{{ id: "code", label: "By code" }}],
                        }});
                        return {{ again, other }};
                    }},
                    async closesWhileBusy() {{
                        const busy = lx.ui.toast("signing in", {{ loading: true, durationMs: 0 }});
                        globalThis.busy = busy;
                        globalThis.asked = Promise.all([
                            lx.ui.confirm("stay?"),
                            lx.ui.alert("still here"),
                            lx.ui.actionSheet({{ items: [{{ id: "code", label: "By code" }}] }}),
                        ]);
                    }},
                    async opensAnother() {{
                        try {{ await lx.plugin.open({{ page: "signin" }}); }}
                        catch (error) {{ return [error.code, error.message]; }}
                    }},
                }} }});"#
            );
            write(
                &root.path().join(id),
                &[
                    ("lxplugin.json", &plugin(id)),
                    ("pages/signin/index.js", "export {};"),
                    ("logic.js", &logic),
                ],
            );
            lxapp::register_dev_plugin_source(HOME, id, root.path().join(id));
        }
        for appid in [HOME, LINKED] {
            lxapp::register_dev_bundle_source(appid, root.path().join(appid));
        }
        tokio::sync::Mutex::new(Phone { store, root })
    });
    let phone = phone.lock().await;
    for appid in [HOME, LINKED] {
        if lxapp::try_get(appid).is_some() {
            phone.store.__close(appid).unwrap();
        }
    }
    *SHOWN.lock().unwrap() = Shown::default();
    package(&phone.root.path().join(HOME), HOME, on_launch);
    package(&phone.root.path().join(LINKED), LINKED, "");
    phone
}

/// The runtime opens `appid` and the host reports its page.
fn opens(appid: &str) {
    lxapp::open_lxapp(appid, lxapp::LxAppStartupOptions::new("")).unwrap();
    reports(appid, "");
}

/// The host shows `page` of `appid`, by itself when nothing was opened before: a phone goes back to
/// home this way when the last lxapp over it closed, and names no page.
fn reports(appid: &str, page: &str) {
    let app = app(appid);
    let session = app.session_id();
    app.on_lxapp_opened(page.into(), session);
}

async fn sign_in(placement: PluginPagePlacement) -> lingxia::Result<PluginPage> {
    let opening = plugin_page::open(PluginPageRequest::new(ACCOUNT), placement);
    let opened = tokio::time::timeout(Duration::from_secs(10), opening).await;
    opened.expect("it opens or fails")
}

/// What `appid`'s Logic heard, once it heard `last` and nothing more came for a while.
async fn heard(appid: &str, last: &str) -> Value {
    let heard = async || app(appid).eval_logic("globalThis.heard".into()).await.ok();
    until(last, async || {
        heard()
            .await?
            .as_array()?
            .contains(&json!(last))
            .then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    heard().await.unwrap()
}

fn current() -> String {
    lxapp::get_current_lxapp().0
}

fn back(home: &Arc<lingxia::LxApp>) -> LxAppUiEventResult {
    let page = home.runtime_surface_info().first().unwrap().id.clone();
    home.on_lxapp_event_result(LxAppUiEventType::BackPress, page)
}

#[tokio::test(flavor = "multi_thread")]
async fn it_opens_over_the_linked_lxapp_and_home_opens_when_that_closes() {
    for placement in [COVER, SHEET, DRAWER] {
        let _phone = starts("").await;
        opens(LINKED);
        let mut page = sign_in(placement).await.unwrap();
        let home = app(HOME);
        assert!(!home.is_opened(), "{placement:?}");
        assert!(home.current_page().is_err(), "{placement:?}");
        assert_eq!(current(), LINKED, "{placement:?}");
        assert_eq!(home.runtime_surface_info().len(), 1, "{placement:?}");
        let answer = calls(page.page_instance_id(), "greet").await;
        assert_eq!(answer, Ok(json!("hello")), "{placement:?}");

        if placement == COVER {
            assert_eq!(back(&home), LxAppUiEventResult::BackgroundHost);
            assert_eq!(home.runtime_surface_info().len(), 1, "it is still there");
            page.close();
        } else {
            assert_eq!(back(&home), LxAppUiEventResult::Handled, "{placement:?}");
            assert_eq!(page.wait().await, PluginPageResult::Canceled);
        }
        assert!(home.runtime_surface_info().is_empty(), "{placement:?}");
        assert_eq!(current(), LINKED, "{placement:?}");
        assert_eq!(heard(HOME, "launch").await, json!(["launch"]));
        let linked = json!(["launch", "show open"]);
        assert_eq!(heard(LINKED, "show open").await, linked, "{placement:?}");

        let linked = app(LINKED);
        linked.on_lxapp_closed(linked.session_id());
        assert_eq!(current(), HOME, "{placement:?}");
        reports(HOME, "");
        let whole = json!(["launch", "show open"]);
        assert_eq!(heard(HOME, "show open").await, whole, "{placement:?}");
    }
}

/// Native code asks before anything is on screen: it is the first lxapp there that counts.
#[tokio::test(flavor = "multi_thread")]
async fn an_early_open_waits_for_whichever_lxapp_comes_first() {
    for first in [LINKED, HOME] {
        let _phone = starts("").await;
        let opening = tokio::spawn(sign_in(COVER));
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!opening.is_finished());
        assert!(lxapp::try_get(HOME).is_none(), "nothing of home started");
        opens(first);
        let page = opening.await.unwrap().unwrap();
        assert_eq!(app(HOME).is_opened(), first == HOME);
        assert_eq!(current(), first);
        drop(page);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_pages_and_an_open_of_home_meanwhile_launch_it_once() {
    let _phone = starts("await new Promise(done => setTimeout(done, 600));").await;
    opens(LINKED);
    let pay = plugin_page::open(PluginPageRequest::new(PAY), SHEET);
    let both = tokio::spawn(async move { tokio::join!(sign_in(COVER), pay) });
    until("home's Logic runs", async || lxapp::try_get(HOME)).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!both.is_finished(), "onLaunch has not settled");
    tokio::task::spawn_blocking(|| opens(HOME)).await.unwrap();
    let (first, second) = both.await.unwrap();
    let (first, second) = (first.unwrap(), second.unwrap());
    assert_eq!(app(HOME).runtime_surface_info().len(), 2);
    let whole = json!(["launch", "show open"]);
    assert_eq!(heard(HOME, "show open").await, whole);
    drop((first, second));
    assert!(app(HOME).is_opened());
}

/// The start page home's `onLaunch` picks waits for home to open; nothing of it shows before.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_its_launch_picks_comes_when_home_opens() {
    for by_host in [true, false] {
        let _phone = starts("return { page: 'welcome' };").await;
        opens(LINKED);
        let page = sign_in(COVER).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(app(HOME).current_page().is_err());
        assert_eq!(current(), LINKED);
        drop(page);
        if by_host {
            reports(HOME, "");
        } else {
            lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
            reports(HOME, "pages/welcome/index.js");
        }
        let shown = app(HOME).current_page().unwrap().path();
        assert_eq!(shown, "pages/welcome/index.js", "by the host: {by_host}");
        let whole = json!(["launch", "show open"]);
        assert_eq!(heard(HOME, "show open").await, whole);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_launch_ends_as_it_does_with_home_open() {
    let phone = starts("throw new Error('no');").await;
    opens(LINKED);
    for _ in 0..2 {
        phone.store.fail_next_logic_start(HOME);
        let failed = sign_in(COVER).await.err().unwrap();
        assert_eq!(failed.code(), "E_INVALID_STATE");
        assert!(!app(HOME).is_opened());
    }

    // The next try starts Logic anew. `onLaunch` that throws has settled, and the page opens.
    let page = sign_in(COVER).await.unwrap();
    let answer = calls(page.page_instance_id(), "greet").await;
    assert_eq!(answer, Ok(json!("hello")));
    assert_eq!(heard(HOME, "launch").await, json!(["launch"]));
}

/// `onLaunch` runs once, so what it sets up works behind a sign-in page as in a home that opens.
/// It shows nothing over the linked lxapp, though.
#[tokio::test(flavor = "multi_thread")]
async fn its_launch_calls_native_extensions_and_shows_nothing() {
    let set_up = r#"
        const failed = error => error.reason ?? error.code;
        hear(await __lingxiaNative.invoke("push.register").catch(failed));
        hear(await lx.ui.alert("welcome").then(() => "shown", failed));
    "#;
    let _phone = starts(set_up).await;
    opens(LINKED);
    let mut page = sign_in(SHEET).await.unwrap();
    let whole = json!(["launch", "registered", "appClosed"]);
    assert_eq!(heard(HOME, "appClosed").await, whole);

    // Once the person dismissed the page, home is closed as before, though its opener still has it.
    assert_eq!(back(&app(HOME)), LxAppUiEventResult::Handled);
    assert_eq!(page.wait().await, PluginPageResult::Canceled);
    let again = r#"__lingxiaNative.invoke("push.register").then(() => "in", error => error.code)"#;
    let again = app(HOME).eval_logic(again.into()).await.unwrap();
    assert_eq!(again, json!("E_NOT_FOUND"));
}

/// However the person leaves the linked lxapp, home is what the host finds to show.
#[tokio::test(flavor = "multi_thread")]
async fn leaving_the_linked_lxapp_leaves_home_in_front() {
    for way in ["back", "guarded back", "close"] {
        let _phone = starts("").await;
        opens(LINKED);
        // The runtime made home at its start, which the tests' store does not.
        drop(sign_in(COVER).await.unwrap());
        let linked = app(LINKED);
        let session = linked.session_id();
        let page = linked.current_page().unwrap().instance_id_string();
        if way == "guarded back" {
            let guard = Some(json!({ "enabled": true }));
            let held = calls_with(&page, "host.navigation.setLeaveGuard", guard).await;
            held.unwrap();
        }
        if way == "close" {
            linked.on_lxapp_event_result(LxAppUiEventType::CapsuleClick, "close".into());
        } else {
            let back = linked.on_lxapp_event_result(LxAppUiEventType::BackPress, String::new());
            assert_eq!(back, LxAppUiEventResult::Handled, "{way}");
        }
        if way == "guarded back" {
            assert_eq!(current(), LINKED, "it asks first");
            let leave = Some(json!({ "reason": "back" }));
            // The View may be gone before its answer.
            tokio::select! {
                () = until(way, async || (current() == HOME).then_some(())) => {}
                _ = calls_with(&page, "host.navigation.leave", leave) => {}
            }
        }
        until(way, async || (current() == HOME).then_some(())).await;
        linked.on_lxapp_closed(session);
        assert_eq!(current(), HOME, "{way}");
        reports(HOME, "");
        assert!(app(HOME).is_opened(), "{way}");
        assert_eq!(
            heard(HOME, "show open").await,
            json!(["launch", "show open"]),
            "{way}"
        );
    }
}

/// A restart is no leaving: the host finds nothing to show until the lxapp comes back, and home
/// only when it does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_of_the_linked_lxapp_does_not_show_home() {
    for fails in [false, true] {
        let phone = starts("").await;
        opens(LINKED);
        drop(sign_in(COVER).await.unwrap());
        let linked = app(LINKED);
        let session = linked.session_id();
        if fails {
            let manifest = phone.root.path().join(LINKED).join("lxapp.json");
            std::fs::write(manifest, "broken").unwrap();
        }
        linked.on_lxapp_event_result(LxAppUiEventType::CapsuleClick, "restart".into());
        linked.on_lxapp_closed(session);
        assert_eq!(current(), "", "fails: {fails}");
        let comes = if fails { HOME } else { LINKED };
        until("it comes", async || {
            let app = lxapp::try_get(comes)?;
            (app.session_id() != session && app.runtime_info().status == "opening").then_some(())
        })
        .await;
        assert_eq!(current(), "", "nothing else came before");
        reports(comes, "");
        assert_eq!(current(), comes);
        assert_eq!(app(HOME).is_opened(), fails);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn its_page_shows_toasts_and_dialogs_as_with_home_open() {
    for first in [LINKED, HOME] {
        let _phone = starts("").await;
        opens(first);
        let page = sign_in(COVER).await.unwrap();
        let id = page.page_instance_id().to_string();
        let person = async {
            answers("wrong password", FeedbackAnswer::Confirmed).await;
            assert_eq!(toasts(), [(HOME.into(), "wrong password".into())]);
            answers("try again?", FeedbackAnswer::Confirmed).await;
            answers("By code", FeedbackAnswer::Chose(0)).await;
        };
        let (called, ()) = tokio::join!(calls(&id, "wrongPassword"), person);
        let whole = json!({ "again": true, "other": { "status": "ok", "id": "code" } });
        assert_eq!(called, Ok(whole), "{first} came first");
    }
}

/// A dialog ends with the page it was asked on; a toast's handle outlives it. Then a home that is
/// not open shows nothing again.
#[tokio::test(flavor = "multi_thread")]
async fn what_it_shows_does_not_outlive_it() {
    for first in [HOME, LINKED] {
        shows_and_closes(first).await;
    }
}

async fn shows_and_closes(first: &str) {
    let _phone = starts("").await;
    opens(first);
    let page = sign_in(COVER).await.unwrap();
    calls(page.page_instance_id(), "closesWhileBusy")
        .await
        .unwrap();
    until("all show", async || {
        (dialogs().len() == 3 && toasts().len() == 1).then_some(())
    })
    .await;
    page.close();
    until("the dialogs go", async || {
        dialogs().is_empty().then_some(())
    })
    .await;
    let home = app(HOME);
    // Whoever still waits for an answer hears that the person gave none.
    let asked = home.eval_logic("globalThis.asked".into());
    let asked = tokio::time::timeout(Duration::from_secs(5), asked).await;
    let none = json!([false, null, { "status": "canceled" }]);
    assert_eq!(asked.expect("it settles").unwrap(), none);
    home.eval_logic("(globalThis.busy.dismiss(), true)".into())
        .await
        .unwrap();
    until("the toast goes", async || toasts().is_empty().then_some(())).await;
    if first == HOME {
        return;
    }

    let refused = r#"(async () => {
        const reason = error => error.reason;
        const toast = (() => { try { lx.ui.toast("x"); } catch (error) { return reason(error); } })();
        const alert = await lx.ui.alert("x").then(() => "shown", reason);
        const sheet = await lx.ui.actionSheet({ items: [{ id: "a", label: "a" }] })
            .then(() => "shown", reason);
        return [toast, alert, sheet];
    })()"#;
    let closed = json!(["appClosed", "appClosed", "appClosed"]);
    assert_eq!(home.eval_logic(refused.into()).await.unwrap(), closed);
}

/// The framework's question about home itself waits for home, however open the plugin page is.
#[tokio::test(flavor = "multi_thread")]
async fn the_restart_into_an_update_is_not_offered_over_it() {
    for first in [LINKED, HOME] {
        let _phone = starts("").await;
        opens(first);
        let page = sign_in(COVER).await.unwrap();
        let update = json!({ "version": "2.0.0", "channel": "release" }).to_string();
        assert!(lxapp::publish_app_event(HOME, "UpdateReady", Some(update)));
        if first == HOME {
            until("it asks", async || (dialogs().len() == 1).then_some(())).await;
        } else {
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert!(dialogs().is_empty());
        }
        drop(page);
        if first == HOME {
            // The sign-in ended by itself: that is no "Later" to a question about home.
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert_eq!(dialogs().len(), 1);
        }
    }
}

/// A flow of the plugin's own takes home's place on screen, which home does not have.
#[tokio::test(flavor = "multi_thread")]
async fn its_page_hears_why_it_can_open_no_other() {
    let _phone = starts("").await;
    opens(LINKED);
    let page = sign_in(COVER).await.unwrap();
    let refused = calls(page.page_instance_id(), "opensAnother")
        .await
        .unwrap();
    assert_eq!(refused[0], "E_INVALID_STATE");
    let why = refused[1].as_str().unwrap();
    assert!(why.contains("visible on screen"), "{why}");
}
