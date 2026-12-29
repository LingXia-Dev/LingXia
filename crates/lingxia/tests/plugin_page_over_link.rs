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
        "minRuntime": env!("CARGO_PKG_VERSION"),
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
            ("poster.jpg", ""),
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
/// The key of the plugin's publisher.
fn keys() -> [String; 1] {
    [lingxia_update::public_key_base64url(&[7; 32])]
}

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
        assert!(lxapp::plugin_page::register_plugin(ACCOUNT, "1.0.0", &keys()).is_err());
        let mut page = sign_in(placement).await.unwrap();
        let home = app(HOME);
        assert_eq!(
            lxapp::plugin_page::owner_app_id(ACCOUNT).as_deref(),
            Some(HOME)
        );
        assert!(Arc::ptr_eq(page.host(), &home));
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

#[tokio::test(flavor = "multi_thread")]
async fn a_launch_dialog_brings_up_the_start_page_and_hears_the_answer() {
    let launch = r#"
        if (await lx.ui.confirm("continue?")) hear("confirmed");
        return { page: "welcome" };
    "#;
    let _phone = starts(launch).await;
    let start = std::time::Instant::now();
    lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(dialogs().is_empty());
    reports(HOME, "");
    assert_eq!(app(HOME).get_page_stack_paths(), ["pages/home/index.js"]);
    answers("continue?", FeedbackAnswer::Confirmed).await;
    heard(HOME, "confirmed").await;
    until("late launch page", async || {
        (app(HOME).peek_current_page_path().as_deref() == Some("pages/welcome/index.js"))
            .then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn launch_prompts_release_the_hold_but_wait_for_the_first_page() {
    for (call, method) in [
        ("lx.pick.file()", "pick_files"),
        ("lx.device.location()", "current_location"),
        ("lx.share({ text: 'hello' })", "share"),
        ("lx.openFile('lxapp.json')", "preview_file"),
    ] {
        let launch = format!("await {call}.catch(() => {{}}); hear('done');");
        let phone = starts(&launch).await;
        let platform = phone.store.platform();
        let before = platform.calls_to(method).len();
        platform.fail("permission", lingxia::Error::internal("permission unknown"));
        let start = std::time::Instant::now();
        let opened = lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new(""));
        platform.succeed("permission");
        opened.unwrap();
        assert!(start.elapsed() < Duration::from_secs(1), "{call}");
        assert_eq!(platform.calls_to(method).len(), before, "{call}");
        reports(HOME, "");
        heard(HOME, "done").await;
        assert_eq!(platform.calls_to(method).len(), before + 1, "{call}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn granted_location_leaves_launch_free_to_choose_the_first_page() {
    use lingxia_platform::fake::Call;

    let launch = r#"
        await lx.device.location();
        return { page: "welcome" };
    "#;
    let phone = starts(launch).await;
    let platform = phone.store.platform();
    let before = platform.calls_to("current_location").len();
    let home = lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
    assert_eq!(platform.calls_to("current_location").len(), before + 1);
    let shows = platform.calls_to("show_lxapp");
    assert!(matches!(shows.last(), Some(Call::ShowApp { app, page, .. })
        if app == HOME && page.contains(":pages/welcome/index.js")));
    reports(HOME, "pages/welcome/index.js");
    assert_eq!(home.get_page_stack_paths(), ["pages/welcome/index.js"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn logic_alone_can_read_an_already_granted_location() {
    let launch = r#"
        const { latitude, longitude } = await lx.device.location();
        hear([latitude, longitude]);
        hear("done");
    "#;
    let phone = starts(launch).await;
    phone.store.start_logic(HOME).unwrap();
    assert_eq!(
        heard(HOME, "done").await,
        json!(["launch", [12.5, -45.25], "done"])
    );
    assert!(!app(HOME).is_opened());
}

#[tokio::test(flavor = "multi_thread")]
async fn logic_alone_cannot_prompt_over_another_app() {
    let launch = r#"
        const calls = [
            lx.pick.file(), lx.device.location(), lx.share({ text: "hello" }),
            lx.openFile("lxapp.json"), lx.media.preview("poster.jpg")
        ];
        const errors = await Promise.all(calls.map(call => call.catch(e => e.reason)));
        hear(errors.join(" "));
    "#;
    let phone = starts(launch).await;
    opens(LINKED);
    let platform = phone.store.platform();
    let count = || {
        [
            "pick_files",
            "current_location",
            "share",
            "preview_file",
            "preview_media",
        ]
        .map(|method| platform.calls_to(method).len())
    };
    let before = count();
    platform.fail("permission", lingxia::Error::permission_denied("location"));
    phone.store.start_logic(HOME).unwrap();
    heard(HOME, &["appClosed"; 5].join(" ")).await;
    platform.succeed("permission");
    assert_eq!(count(), before);
    assert_eq!(current(), LINKED);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sheet_that_cannot_show_releases_its_waiting_calls() {
    let launch = r#"
        const calls = [lx.pick.file(), lx.ui.confirm("continue?")];
        const errors = await Promise.all(calls.map(call => call.catch(e => e.reason)));
        hear(errors.join(" "));
    "#;
    let phone = starts(launch).await;
    opens(LINKED);
    let platform = phone.store.platform();
    let options = lxapp::LxAppStartupOptions::new("")
        .set_open_mode(lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet)
        .set_sheet(Some(Default::default()));
    platform.fail("show_lxapp", lingxia::Error::invalid_state("no activity"));
    let opened = app(LINKED).navigate_to(HOME.into(), options);
    platform.succeed("show_lxapp");
    assert!(opened.is_err());
    heard(HOME, "appClosed appClosed").await;
    assert!(dialogs().is_empty());
    opens(HOME);
    assert!(app(HOME).is_opened());
}

#[tokio::test(flavor = "multi_thread")]
async fn control_logic_can_navigate_without_ever_opening_home() {
    use lingxia_platform::fake::Call;
    use lingxia_platform::traits::links::OpenUrlTarget;

    let launch = format!(
        r#"
        await lx.nav.go({{ declared: "tools" }});
        await lx.nav.go({{ url: "https://example.com/help" }});
        await lx.nav.go({{ app: "{LINKED}" }});
        hear("done");
    "#
    );
    let phone = starts(&launch).await;
    phone.store.make_live(HOME).unwrap();
    let home = app(HOME);
    assert!(home.is_control_app());
    home.register_host_native_aside_declaration("tools", "tools", "end");
    let platform = phone.store.platform();
    let before = platform.calls().len();
    phone.store.start_logic(HOME).unwrap();
    assert_eq!(heard(HOME, "done").await, json!(["launch", "done"]));
    assert!(!home.is_opened());
    assert!(home.get_page_stack_paths().is_empty());
    let calls = platform.calls();
    let calls = &calls[before..];
    assert!(calls.contains(&Call::Other {
        method: "ensure_managed_surface_provider",
    }));
    assert!(calls.contains(&Call::OpenUrl {
        url: "https://example.com/help".into(),
        target: OpenUrlTarget::SelfTarget,
    }));
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, Call::ShowApp { app, .. } if app == LINKED))
    );
    reports(LINKED, "");
    assert_eq!(current(), LINKED);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_url_float_opens_another_app_only_while_on_screen() {
    use lingxia_platform::fake::Call;
    use lingxia_platform::traits::links::OpenUrlTarget;

    let phone = starts("").await;
    opens(HOME);
    let home = app(HOME);
    home.set_active_main();
    let platform = phone.store.platform();
    let opened = || platform.calls_to("open_url");
    let before = opened().len();
    let go = r#"lx.nav.go({ url: "https://example.com/help" }).then(() => true)"#;
    home.eval_logic(go.into()).await.unwrap();

    // The host presents the in-app URL as a float.
    let calls = opened();
    let [Call::OpenUrl { url, target }] = &calls[before..] else {
        panic!("expected one in-app URL");
    };
    assert_eq!(*target, OpenUrlTarget::SelfTarget);
    let target = lxapp::PageSurfaceTarget::Url(url.clone());
    let float = home
        .open_surface(lxapp::PageSurfaceRequest::new("help", target))
        .unwrap();
    assert_eq!(float.role, lxapp::SurfaceRole::Float);
    let loads = |url| lxapp::url_surface_loads(&float.id, url, true, false);
    assert!(loads(url));

    opens(LINKED);
    app(LINKED).set_active_main();
    assert!(loads("https://example.com/next"));
    assert!(!loads("example-app://hidden"));
    assert_eq!(opened(), calls);

    home.set_active_main();
    assert!(!loads("example-app://visible"));
    until("the visible float opens the app", async || {
        (opened().len() > calls.len()).then_some(())
    })
    .await;
    assert_eq!(
        &opened()[calls.len()..],
        &[Call::OpenUrl {
            url: "example-app://visible".into(),
            target: OpenUrlTarget::External,
        }]
    );
    home.close_surface(&float.id, "programmatic").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_and_a_url_each_wait_for_the_start_page() {
    for (target, method) in [
        ("{ declared: 'tools' }", "ensure_managed_surface_provider"),
        ("{ url: 'https://example.com/help' }", "open_url"),
    ] {
        let launch = format!("await lx.nav.go({target}); hear('done');");
        let phone = starts(&launch).await;
        phone.store.make_live(HOME).unwrap();
        let home = app(HOME);
        home.register_host_native_aside_declaration("tools", "tools", "end");
        let platform = phone.store.platform();
        let before = platform.calls_to(method).len();
        lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
        assert_eq!(platform.calls_to(method).len(), before, "{target}");
        reports(HOME, "");
        heard(HOME, "done").await;
        assert_eq!(platform.calls_to(method).len(), before + 1, "{target}");
        assert_eq!(home.get_page_stack_paths(), ["pages/home/index.js"]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_asked_for_at_launch_opens_over_the_start_page() {
    for launch in [
        format!("await lx.nav.go({{ app: '{LINKED}' }});"),
        format!(
            "await lx.control.workspace.open({{ app: '{LINKED}' }}, {{ placement: 'main' }}).opened;"
        ),
    ] {
        let phone = starts(&launch).await;
        let platform = phone.store.platform();
        let shows = || platform.calls_to("show_lxapp");
        let before = shows().len();
        lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
        assert_eq!(shows().len(), before + 1);
        reports(HOME, "");
        until("guest over home", async || {
            (shows().len() == before + 2).then_some(())
        })
        .await;
        reports(LINKED, "");
        assert_eq!(current(), LINKED);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn launch_cannot_put_a_page_under_the_start_page() {
    let launch = r#"
        for (const move of [
            () => lx.nav.go({ page: "welcome" }),
            () => lx.nav.go({ page: "welcome" }, { replace: true }),
            () => lx.nav.reset({ page: "welcome" }),
            () => lx.nav.open({ page: "welcome" }).result,
        ]) {
            try { await move(); }
            catch (error) { hear([error.code, error.message.includes("onLaunch") && error.message.includes("onOpen")]); }
        }
        hear("done");
    "#;
    let _phone = starts(launch).await;
    opens(HOME);
    let refused = json!(["E_INVALID_STATE", true]);
    let whole = json!([
        "launch",
        refused,
        refused,
        refused,
        refused,
        "done",
        "show open"
    ]);
    assert_eq!(heard(HOME, "done").await, whole);
    assert_eq!(app(HOME).get_page_stack_paths(), ["pages/home/index.js"]);
    assert!(app(HOME).get_page("pages/welcome/index.js").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reset_after_launch_waits_for_the_host_if_it_must() {
    let launch = r#"
        void new Promise(done => { globalThis.checked = done; }).then(() => {
            hear("reset");
            return lx.nav.reset({ page: "welcome" });
        }).then(() => hear("done"), e => hear(e.code));
    "#;
    for host_first in [false, true] {
        let _phone = starts(launch).await;
        let home = lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
        if host_first {
            reports(HOME, "");
        }
        home.eval_logic("checked(); true".into()).await.unwrap();
        if !host_first {
            assert_eq!(heard(HOME, "reset").await, json!(["launch", "reset"]));
            assert!(home.get_page_stack_paths().is_empty());
            reports(HOME, "");
        }
        heard(HOME, "done").await;
        assert_eq!(home.get_page_stack_paths(), ["pages/welcome/index.js"]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_launch_toast_shows_over_the_page_returned_as_the_root() {
    use lingxia_platform::fake::Call;

    let phone = starts("lx.ui.toast('expired'); return { page: 'welcome' };").await;
    let home = lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
    let shows = phone.store.platform().calls_to("show_lxapp");
    assert!(matches!(shows.last(), Some(Call::ShowApp { app, page, .. })
        if app == HOME && page.contains(":pages/welcome/index.js")));
    assert!(toasts().is_empty());
    reports(HOME, "pages/welcome/index.js");
    until("toast", async || (!toasts().is_empty()).then_some(())).await;
    assert_eq!(toasts(), [(HOME.into(), "expired".into())]);
    assert_eq!(home.get_page_stack_paths(), ["pages/welcome/index.js"]);
    let back = home.on_lxapp_event_result(LxAppUiEventType::BackPress, String::new());
    assert_eq!(back, LxAppUiEventResult::BackgroundHost);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dialog_can_be_aborted_before_the_host_reports_the_page() {
    let launch = r#"
        const stop = new AbortController();
        globalThis.cancel = () => stop.abort();
        const signal = stop.signal;
        const code = error => error.code;
        const answers = await Promise.all([
            lx.ui.confirm("continue?", { signal }).catch(code),
            lx.pick.file({ signal }).catch(code),
            lx.media.preview("poster.jpg", { signal }).catch(code),
            lx.ui.actionSheet({ items: [{ id: "a", label: "A" }], signal }).catch(code),
        ]);
        hear(answers.join(" "));
    "#;
    let _phone = starts(launch).await;
    let home = lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
    home.eval_logic("cancel(); true".into()).await.unwrap();
    let expected = ["E_ABORT"; 4].join(" ");
    let aborted = heard(HOME, &expected).await;
    assert_eq!(aborted, json!(["launch", expected]));
    reports(HOME, "");
    heard(HOME, "show open").await;
    assert!(dialogs().is_empty());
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
    assert!(dialogs().is_empty());

    // Once the person dismissed the page, home is closed as before, though its opener still has it.
    assert_eq!(back(&app(HOME)), LxAppUiEventResult::Handled);
    assert_eq!(page.wait().await, PluginPageResult::Canceled);
    let again = r#"__lingxiaNative.invoke("push.register").then(() => "in", error => error.code)"#;
    let again = app(HOME).eval_logic(again.into()).await.unwrap();
    assert_eq!(again, json!("E_NOT_FOUND"));
}

#[tokio::test(flavor = "multi_thread")]
async fn home_still_opens_when_an_update_removed_its_declared_page() {
    for by_host in [true, false] {
        let phone = starts("").await;
        phone.store.make_live(HOME).unwrap();
        let missing =
            lxapp::LxAppStartupOptions::for_page(Some("inbox"), Some(&json!({"id": 42}))).unwrap();
        assert!(missing.resolved_url(&app(HOME)).is_err());
        let declared = missing.start_only();
        if by_host {
            lxapp::__private::declare_home_start(&app(HOME), &declared);
            opens(HOME);
        } else {
            lxapp::open_lxapp(HOME, declared).unwrap();
            reports(HOME, "pages/home/index.js");
        }
        assert_eq!(
            app(HOME).nav_current().1,
            json!({"page": "home", "params": {}})
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn home_keeps_its_declared_page_and_params_after_a_linked_guest_closes() {
    let phone = starts("").await;
    phone.store.make_live(HOME).unwrap();
    let home = app(HOME);
    let params = json!({"id": 42, "from": "a&b"});
    let start = lxapp::LxAppStartupOptions::for_page(Some("welcome"), Some(&params)).unwrap();
    lxapp::__private::declare_home_start(&home, &start.start_only());
    let link = lxapp::LxAppStartupOptions::new("").set_link_url("https://example.com/".into());
    let guest = lxapp::open_lxapp(LINKED, link).unwrap();
    reports(LINKED, "");
    assert!(!home.is_opened());
    guest.on_lxapp_closed(guest.session_id());
    assert_eq!(current(), HOME);
    reports(HOME, "");
    assert_eq!(
        home.nav_current().1,
        json!({"page": "welcome", "params": params})
    );
    lxapp::__private::declare_home_start(&home, &lxapp::LxAppStartupOptions::new(""));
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

#[tokio::test(flavor = "multi_thread")]
async fn a_project_without_the_plugin_keeps_home_during_sign_in() {
    // Registration and home are process-wide. The other tests share an unregistered host.
    const CHILD: &str = "LINGXIA_TEST_PLUGIN_OWNER";
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "a_project_without_the_plugin_keeps_home_during_sign_in",
            ])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }

    use lxapp::plugin_page::{close, close_all, front, owner_app_id, register_plugin};
    const OWNER: &str = "app.lingxia.plugin-owner";
    let store = lingxia::testing::TestStore::__new(__lingxia_install_routes).home(HOME);
    lxapp::register_gpu_page_view_factory(Arc::new(Views)).unwrap();
    for call in [
        lxapp::ensure_ordinary_app_target(OWNER),
        lxapp::uninstall_lxapp(OWNER),
    ] {
        assert!(call.unwrap_err().message().contains("reserved"));
    }
    assert!(register_plugin("../bad", "^1.0.0", &keys()).is_err());
    assert!(register_plugin(ACCOUNT, "^1.0.0", &[keys(), keys(), keys()].concat()).is_err());
    assert!(register_plugin(ACCOUNT, "^1.0.0", &["no key".into()]).is_err());
    assert!(register_plugin(ACCOUNT, "bad", &keys()).is_err());
    register_plugin(ACCOUNT, "^1.0.0", &keys()).unwrap();
    assert!(register_plugin(PAY, "1.0.0", &keys()).is_err());

    let root = tempfile::tempdir().unwrap();
    let project = root.path().join(HOME);
    package(&project, HOME, "globalThis.project = true;");
    let manifest = project.join("lxapp.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    config["plugins"].as_object_mut().unwrap().remove("account");
    std::fs::write(manifest, config.to_string()).unwrap();
    lxapp::register_dev_bundle_source(HOME, &project);

    let platform = store.platform();
    let asset = |id: &str, name: &str, text: &str| {
        platform.put_asset(format!("lxplugin/{id}/{name}"), text.as_bytes().to_vec());
    };
    for id in [ACCOUNT, PAY] {
        asset(id, "lxplugin.json", &plugin(id));
        asset(id, "pages/signin/index.js", "export {};");
    }
    asset(
        PAY,
        "logic.js",
        &format!(r#"__registerPage("lxplugin/{PAY}/pages/signin/index.js", {{ data: {{}} }});"#),
    );
    asset(
        ACCOUNT,
        "logic.js",
        &format!(
            r#"__registerPage("lxplugin/{ACCOUNT}/pages/signin/index.js", {{
                data: {{}}, actions: {{
                    identity() {{ return [lx.app.info.appId, lx.app.info.role, !!globalThis.project]; }},
                    finish() {{ lx.plugin.close({{ signedIn: true }}); }},
                }},
            }});"#
        ),
    );

    let other = root.path().join(OWNER);
    package(&other, OWNER, "throw new Error('wrong bundle');");
    let forged = other.join(".dev-plugins").join(ACCOUNT);
    write(
        &forged,
        &[
            ("lxplugin.json", &plugin(ACCOUNT)),
            ("logic.js", "throw 1;"),
        ],
    );
    lxapp::register_dev_bundle_source(OWNER, &other);
    lxapp::register_dev_plugin_source(OWNER, ACCOUNT, forged);
    lxapp::register_builtin_asset_bundle(OWNER);
    lxapp::register_synthetic_lxapp(OWNER);
    assert!(!lxapp::is_dev_bundle_appid(OWNER));
    assert!(!lxapp::is_host_bundled_lxapp(OWNER));
    assert!(store.stage(&other).is_err());
    assert!(lxapp::ensure_ordinary_app_target(OWNER).is_err());
    assert!(lxapp::ensure_open_allowed(OWNER).await.is_err());
    assert!(lxapp::ensure_builtin_lxapp(OWNER).is_err());
    assert!(lxapp::open_lxapp(OWNER, lxapp::LxAppStartupOptions::new("")).is_err());
    assert!(lxapp::try_get(OWNER).is_none());

    opens(HOME);
    let home = app(HOME);
    tokio::time::timeout(Duration::from_secs(5), home.wait_launch_settled())
        .await
        .unwrap();
    assert_eq!(owner_app_id(ACCOUNT).as_deref(), Some(OWNER));
    assert_eq!(owner_app_id(PAY).as_deref(), Some(HOME));
    assert_eq!(
        home.eval_logic("globalThis.project".into()).await.unwrap(),
        json!(true)
    );
    let release = lxapp::Channel::Release;
    let updates = lxapp::UpdateManager::new(home.clone());
    assert!(
        lxapp::ensure_first_install(&home, OWNER, release)
            .await
            .is_err()
    );
    assert!(
        lxapp::ensure_target_version_ready(&home, OWNER, release, "1.0.0")
            .await
            .is_err()
    );
    assert!(lxapp::UpdateManager::install_from_assets(platform.clone(), OWNER, "1.0.0").is_err());
    let refused = updates
        .apply_update_archive(OWNER, release, "1.0.0", &other)
        .unwrap_err();
    assert!(refused.message().contains("reserved"));

    let shows = platform.calls_to("show_lxapp").len();
    use std::sync::atomic::Ordering;
    plugin_views::HELD.store(true, Ordering::SeqCst);
    let opening = tokio::spawn(sign_in(COVER));
    until("the owner starts", async || lxapp::try_get(OWNER)).await;
    until("the flow begins", async || front()).await;
    assert!(!store.preempt(OWNER));
    plugin_views::HELD.store(false, Ordering::SeqCst);
    let mut page = opening.await.unwrap().unwrap();
    let owner = app(OWNER);
    assert!(Arc::ptr_eq(page.host(), &owner));
    assert_eq!(
        owner.app_session_class(),
        lxapp::AppSessionClass::StandardApp
    );
    assert!(!owner.is_home_lxapp && !owner.is_opened() && !owner.is_shown());
    assert!(owner.current_page().is_err());
    assert!(owner.runtime_info().page_entries.is_empty());
    assert_ne!(owner.runtime_info().data_dir, home.runtime_info().data_dir);
    assert_eq!(platform.calls_to("show_lxapp").len(), shows);
    assert!(!lxapp::mark_lxapp_active(OWNER));
    owner.set_active_main();
    reports(OWNER, "");
    assert_eq!(current(), HOME);
    assert!(lxapp::list_lxapps().iter().all(|app| app.appid != OWNER));
    assert_eq!(front().unwrap().1, page.page_instance_id());
    let identity = json!([OWNER, "guest", false]);
    assert_eq!(
        calls(page.page_instance_id(), "identity").await,
        Ok(identity.clone())
    );
    let push = r#"__lingxiaNative.invoke("push.register").then(() => "in", error => error.code)"#;
    assert_eq!(
        owner.eval_logic(push.into()).await.unwrap(),
        json!("E_NOT_FOUND")
    );
    owner.adopt_dev_bundle(&other);
    assert!(owner.reload_dev_plugin(ACCOUNT).is_err());
    assert!(owner.restart().is_err());
    assert!(lxapp::ensure_lxapp(OWNER, release).is_err());
    assert!(
        lxapp::ensure_lxapp_ready(OWNER, lxapp::Channel::Draft)
            .await
            .is_err()
    );
    assert!(
        lxapp::show_lxapp_in_region(None, OWNER, lxapp::LxAppOpenRegion::Main, None)
            .await
            .is_err()
    );
    assert!(lxapp::uninstall_lxapp(OWNER).is_err());
    assert!(lxapp::terminate_lxapp(OWNER).is_err());
    assert!(lxapp::close_lxapp(OWNER).is_err());

    {
        home.run_in_logic(Box::new(|ctx| {
            lingxia_automation::init_automation_context(&ctx).unwrap();
        }))
        .unwrap();
        for (call, needed) in [
            ("closeAllNative()".to_string(), "host_privilege_required"),
            (
                format!("closeNative('{ACCOUNT}')"),
                "host_privilege_required",
            ),
            (
                format!("closeNative('{PAY}')"),
                "automation_privilege_required",
            ),
        ] {
            let attempt = format!(
                "(() => {{ try {{ return lx.automation().plugin.{call}; }} \
                 catch (error) {{ return error.message; }} }})()"
            );
            let denied = home.eval_logic(attempt).await.unwrap();
            assert!(
                denied.as_str().unwrap().contains(needed),
                "{call}: {denied}"
            );
        }
    }

    // The project's other plugin is still its own, beside the open sign-in.
    {
        let opening = || lxapp::plugin_page::open(PluginPageRequest::new(PAY), SHEET);
        let mut pay = opening().await.unwrap();
        assert!(Arc::ptr_eq(pay.host(), &home));
        let (host, instance) = front().unwrap();
        assert!(Arc::ptr_eq(&host, &home));
        assert_eq!(instance, pay.page_instance_id());
        assert!(close(PAY));
        assert_eq!(pay.wait().await, PluginPageResult::Canceled);
        assert_eq!(front().unwrap().1, page.page_instance_id());
    }

    // Home and the owner hold two of the four workers. Fill the rest.
    for id in [LINKED, "com.example.second", "com.example.third"] {
        let dir = root.path().join(id);
        package(&dir, id, "");
        lxapp::register_dev_bundle_source(id, dir);
    }
    store.start_logic(LINKED).unwrap();
    store.start_logic("com.example.second").unwrap();
    let full = lxapp::open_lxapp("com.example.third", lxapp::LxAppStartupOptions::new(""));
    assert_eq!(full.err().unwrap().code(), "E_QUOTA");
    assert!(!store.preempt(OWNER));

    lxapp::block_lxapp_admission(vec![HOME.into()]).unwrap();
    lxapp::drain_lxapps().unwrap().await.unwrap();
    assert!(lxapp::try_get(LINKED).is_none());
    assert_eq!(current(), HOME);
    assert_eq!(
        calls(page.page_instance_id(), "identity").await,
        Ok(identity)
    );
    calls(page.page_instance_id(), "finish").await.unwrap();
    let result = tokio::time::timeout(Duration::from_secs(5), page.wait())
        .await
        .unwrap();
    assert_eq!(result, PluginPageResult::Ok(json!({ "signedIn": true })));
    drop(page);
    assert!(store.preempt(OWNER));
    assert!(store.make_live(LINKED).is_err());
    let mut next = sign_in(SHEET).await.unwrap();
    assert_ne!(next.host().session_id(), owner.session_id());
    assert!(close(ACCOUNT));
    assert_eq!(next.wait().await, PluginPageResult::Canceled);
    drop(next);
    let _last = sign_in(DRAWER).await.unwrap();
    let _pay = lxapp::plugin_page::open(PluginPageRequest::new(PAY), SHEET)
        .await
        .unwrap();
    assert_eq!(close_all(), 2);
    assert!(front().is_none());
    assert!(store.make_live(LINKED).is_err());
    lxapp::resume_lxapp_admission().unwrap();
    let mut ending = sign_in(COVER).await.unwrap();
    lxapp::shutdown_lxapps_except(Vec::new())
        .unwrap()
        .await
        .unwrap();
    assert!(lxapp::try_get(OWNER).is_none());
    let result = tokio::time::timeout(Duration::from_secs(5), ending.wait())
        .await
        .unwrap();
    assert_eq!(result, PluginPageResult::Canceled);
}
