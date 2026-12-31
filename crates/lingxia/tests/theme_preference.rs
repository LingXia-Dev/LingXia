use serde_json::{Value, json};

fn package(id: &str, renderer: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let logic = r#"
        __registerApp({});
        __registerDefinedPage("pages/home/index", {
            [Symbol.for("lingxia.page")]: true,
            data: { sample: null },
            setup(page) { globalThis.settingsPage = page; return {}; }
        });
    "#;
    std::fs::write(dir.path().join("logic.js"), logic).unwrap();
    let manifest = json!({
        "minRuntime": env!("CARGO_PKG_VERSION"),
        "appId": id, "version": "1.0.0", "logic": true, "renderer": renderer,
        "pages": [{"name":"home","path":"pages/home/index"}],
    });
    std::fs::write(dir.path().join("lxapp.json"), manifest.to_string()).unwrap();
    dir
}

async fn observed(app: &lingxia::testing::TestApp, expected: Value) {
    for _ in 0..100 {
        if app.eval::<Value>("globalThis.seen").await.unwrap() == expected {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(
        app.eval::<Value>("globalThis.seen").await.unwrap(),
        expected
    );
}

const HOME: &str = "com.example.control";
const GUEST: &str = "com.example.guest";
/// Has Views and no theme of its own; the guest has both.
const PLAIN: &str = "com.example.plain";

struct Product {
    store: lingxia::testing::TestStore,
    app: lingxia::testing::TestApp,
    guest: lingxia::testing::TestApp,
    own: lingxia_theme::Pack,
}

fn product() -> Product {
    let store = lingxia::testing::TestStore::__new(lxapp::host::register_builtin_routes).home(HOME);
    let app = store.install(package(HOME, "webview").path()).unwrap();
    #[cfg(feature = "devtool")]
    lxapp::register_gpu_page_view_factory(std::sync::Arc::new(Views)).unwrap();
    store.install(package(PLAIN, "gpu").path()).unwrap();
    let bundle = package(GUEST, "gpu");
    let own = serde_json::to_string(&lingxia_theme::default_pack()).unwrap();
    std::fs::write(bundle.path().join("theme.json"), &own).unwrap();
    let guest = store.install(bundle.path()).unwrap();
    let own = serde_json::from_str(&lingxia_theme::lxapp_pack(own)).unwrap();
    Product {
        store,
        app,
        guest,
        own,
    }
}

// The manager and its Logic workers live for the process.
fn run(test: impl AsyncFnOnce(&Product)) {
    use std::sync::{LazyLock, Mutex};
    static RUNTIME: LazyLock<tokio::runtime::Runtime> =
        LazyLock::new(|| tokio::runtime::Runtime::new().unwrap());
    static PRODUCT: LazyLock<Mutex<Product>> = LazyLock::new(|| Mutex::new(product()));
    let _runtime = RUNTIME.enter();
    let fixture = PRODUCT.lock().unwrap_or_else(|error| error.into_inner());
    RUNTIME.block_on(async {
        #[cfg(feature = "devtool")]
        lingxia::dev::apply_dev_theme(None, None, None).unwrap();
        fixture
            .app
            .eval::<Value>(
                r#"(async () => {
            globalThis.theme = lx.control.preferences.theme;
            globalThis.stopTheme?.();
            globalThis.stopTheme = undefined;
            await theme.set("auto");
            return theme.get();
        })()"#,
            )
            .await
            .unwrap();
        test(&fixture).await;
    });
}

#[test]
fn guests_are_denied_before_arguments_are_read() {
    run(async |product| {
        let guest = &product.guest;
        let denied = guest.eval::<Value>(r#"(async () => {
        const theme = lx.control.preferences.theme;
        const reasons = [];
        for (const call of [() => theme.get(), () => theme.watch(null), () => theme.check(null), () => theme.set(null), () => theme.repair(null), () => theme.withColor(null, null, null)]) {
            try { await call() } catch (e) { reasons.push(e.reason) }
        }
        return reasons;
    })()"#).await.unwrap();
        assert_eq!(denied, json!(vec!["notControlApp"; 6]));
    });
}

#[test]
fn refusal_preserves_the_saved_choice_and_watch_history() {
    run(async |product| {
        let app = &product.app;
        let first = app
            .eval::<Value>(
                r#"(async () => {
        globalThis.seen = [];
        globalThis.stopTheme = theme.watch(value => seen.push(value));
        const initial = theme.get();
        const bad = {radius:"12px"};
        const issue = theme.check(bad).problems[0];
        let error;
        try { await theme.set(bad) } catch (e) { error = [e.code, e.message === issue.message] }
        return [initial, error, theme.get(), seen];
    })()"#,
            )
            .await
            .unwrap();
        assert_eq!(
            first,
            json!(["auto", ["E_INVALID_ARG", true], "auto", ["auto"]])
        );
    });
}

#[test]
fn check_is_plain_data_and_editing_and_repair_are_independent() {
    run(async |product| {
        let sample = product.app.eval::<Value>(r##"(() => {
            const keep = {color: "text-muted", look: "light"};
            const start = {colors: {canvas: {light: "#e0e0e0"}}};
            const draft = theme.withColor(start, keep, "#737373");
            const check = theme.check(draft);
            const copy = JSON.parse(JSON.stringify(check));
            const fixed = theme.repair(draft, {keep});
            const after = theme.check(fixed.theme);
            return [Object.keys(copy).sort(), Object.values(Object.getOwnPropertyDescriptors(check)).every(d => "value" in d),
                copy.problems[0].against, copy.changed.light.includes(keep.color),
                after.colors.light[keep.color], after.problems.length, copy.settings["text-size"].base,
                theme.repair({accent:"#12"}) === undefined,
                theme.repair({accent:{light:"#e07010"}}, {keep:{color:"accent",look:"light"}}) === undefined,
                theme.check({accent:{light:"#c93434"}}).warnings.some(w => w.against === "danger"),
                fixed.moved[0], theme.withColor(draft,keep,null), start, theme.get()];
        })()"##).await.unwrap();
        let start = json!({"colors":{"canvas":{"light":"#e0e0e0"}}});
        assert_eq!(
            sample,
            json!([
                ["changed", "colors", "problems", "settings", "warnings"],
                true,
                "canvas",
                true,
                "#737373",
                0,
                "15/22",
                true,
                true,
                true,
                {"color":"canvas","look":"light"},
                start,
                start,
                "auto"
            ])
        );
    });
}

#[test]
fn the_saved_choice_keeps_the_wildcard_without_expanding_it() {
    run(async |product| {
        let result = product
            .app
            .eval::<Value>(
                r##"(async () => {
            const choice = {accent:"#0f766e", colors:{"*":"auto"}};
            const place = {color:"canvas", look:"dark"};
            const draft = theme.withColor(choice, place, "#000000");
            const reset = theme.withColor(draft, place, null);
            const fixed = theme.repair({...reset, radius:{lg:-1}});
            await theme.set(fixed.theme);
            const saved = theme.get();
            return [saved, theme.check(saved).changed, fixed.moved, theme.repair(saved).moved];
        })()"##,
            )
            .await
            .unwrap();
        assert_eq!(
            result,
            json!([
                {"accent":"#0f766e","colors":{"*":"auto"}},
                {"light":["accent"],"dark":["accent"]},
                [{"setting":"radius.lg"}], []
            ])
        );
    });
}

#[test]
fn a_page_can_store_the_whole_check_result() {
    run(async |product| {
        lxapp::try_get(HOME)
            .unwrap()
            .create_page_for_entry("pages/home/index");
        product.store.make_views(HOME).await.unwrap();
        let samples = product
            .app
            .eval::<Value>(
                r##"(() => {
            const sample = theme.check({colors:{text:{light:"#eeeeee"}}});
            settingsPage.set({sample});
            return [JSON.parse(JSON.stringify(sample)), settingsPage.data.sample];
        })()"##,
            )
            .await
            .unwrap();
        assert_eq!(samples[0], samples[1]);
        assert_eq!(samples[1]["problems"][0]["color"], "text");
    });
}

#[test]
fn invalid_arguments_name_the_position_and_expected_value() {
    run(async |product| {
        let result = product
            .app
            .eval::<Value>(
                r#"(async () => {
            const errors = [];
            for (const call of [() => theme.set(null), () => theme.repair({}, "x"),
                () => theme.withColor({}, {color:"selection"}, "red"),
                () => theme.withColor({}, {color:"accent"}, 42)]) {
                try { await call() } catch (e) { errors.push([e.code, e.message]) }
            }
            return errors;
        })()"#,
            )
            .await
            .unwrap();
        for (index, (argument, word)) in [
            (1, "auto"),
            (2, "options"),
            (2, "accent-soft"),
            (3, "color"),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(result[index][0], "E_INVALID_ARG");
            let message = result[index][1].as_str().unwrap();
            assert!(
                message.contains(&format!("argument {argument}")) && message.contains(word),
                "{message}"
            );
        }
    });
}

#[test]
fn watch_reports_each_change_once_and_stops_on_unsubscribe() {
    run(async |product| {
        let app = &product.app;
        app.eval::<Value>(
            "(() => { globalThis.seen = []; globalThis.stopTheme = theme.watch(v => seen.push(v)); return seen })()",
        )
        .await
        .unwrap();
        let choice = json!({"accent":"#0f766e"});
        let next = app
            .eval::<Value>(
                r##"(async () => {
        const value = {accent:"#0f766e"};
        await theme.set(value);
        await theme.set(value);
        return theme.get();
    })()"##,
            )
            .await
            .unwrap();
        assert_eq!(next, choice);
        observed(app, json!(["auto", choice])).await;
        let reset = app
            .eval::<Value>(
                "(async () => { await theme.set({colors:{},radius:{}}); return theme.get() })()",
            )
            .await
            .unwrap();
        assert_eq!(reset, "auto");
        observed(app, json!(["auto", choice, "auto"])).await;
        let last = app
            .eval::<Value>(
                r##"(async () => {
        stopTheme();
        await theme.set({accent:"#2563eb"});
        await theme.set("auto");
        return seen;
    })()"##,
            )
            .await
            .unwrap();
        assert_eq!(last, json!(["auto", choice, "auto"]));
    });
}

#[test]
fn set_updates_inheriting_pages_and_their_css_only() {
    run(async |product| {
        let app = &product.app;
        let own = &product.own;
        let home = lxapp::try_get(HOME).unwrap();
        let initial = home.theme_looks();
        app.eval::<Value>(
            r##"(async () => { await theme.set({accent:"#0f766e"}); return theme.get() })()"##,
        )
        .await
        .unwrap();
        assert_eq!(lxapp::theme_for(GUEST).unwrap().pack(), own);
        let selected = home.theme_looks();
        assert_ne!(initial.pack().accent, selected.pack().accent);
        assert_eq!(selected.pack().accent.unwrap().seed.hex(), "#0f766e");
        let css = lxapp::theme::role_stylesheet(&selected, false, false);
        let accent = app
            .eval::<String>("theme.check(theme.get()).colors.light.accent")
            .await
            .unwrap();
        assert!(css.contains(&format!("--lx-accent:{accent};")));
        let host = lingxia_host_config::host_theme_pack().unwrap();
        let host: lingxia_theme::Pack = serde_json::from_str(&host).unwrap();
        assert_eq!(lxapp::theme_for(HOME).unwrap().pack(), &host);

        app.eval::<Value>("(async () => { await theme.set({}); return theme.get() })()")
            .await
            .unwrap();
        assert_eq!(initial.pack(), home.theme_looks().pack());
    });
}

#[test]
fn concurrent_sets_apply_in_call_order() {
    run(async |product| {
        let app = &product.app;
        let own = &product.own;
        let home = lxapp::try_get(HOME).unwrap();
        let burst = app
            .eval::<Value>(
                r##"(async () => {
        const values = ["#0f766e", "#2563eb", "#b6461c"];
        const pending = values.map(accent => theme.set({accent}).then(() => theme.get().accent));
        return await Promise.all(pending);
    })()"##,
            )
            .await
            .unwrap();
        assert_eq!(burst, json!(["#b6461c", "#b6461c", "#b6461c"]));
        assert_eq!(
            home.theme_looks().pack().accent.unwrap().seed.hex(),
            "#b6461c"
        );
        assert_eq!(lxapp::theme_for(GUEST).unwrap().pack(), own);
        let latest = app
            .eval::<String>("theme.check(theme.get()).colors.light.accent")
            .await
            .unwrap();
        assert!(
            lxapp::theme::role_stylesheet(&home.theme_looks(), false, false)
                .contains(&format!("--lx-accent:{latest};"))
        );
    });
}

#[cfg(feature = "devtool")]
#[test]
fn replacing_the_product_refits_the_saved_choice() {
    run(async |product| {
        let app = &product.app;
        let home = lxapp::try_get(HOME).unwrap();
        let choice = app
            .eval::<Value>(
                r##"(async () => { await theme.set({accent:"#0f766e"}); return theme.get() })()"##,
            )
            .await
            .unwrap();
        use lingxia_theme::reader::{self, file, json as document};
        let root =
            document::parse(r##"{"accent":"#2563eb","colors":{"shell":{"light":"#edeff7"}}}"##)
                .unwrap();
        let mut faults = vec![];
        let (base, _) = file::read_file(&root, file::Owner::Host, 0, &mut faults);
        assert!(faults.is_empty());
        let (dev, _) = reader::preference(&base, "dev", &json!({}));
        let (expected, _) = reader::preference(&base, "dev", &choice);
        lingxia::dev::apply_dev_theme(None, Some(&json!(dev).to_string()), Some(json!(base)))
            .unwrap();
        let effective = || {
            serde_json::from_str::<lingxia_theme::Pack>(
                &lingxia_host_config::host_theme_pack().unwrap(),
            )
            .unwrap()
        };
        assert_eq!(effective(), expected);
        assert_eq!(
            app.eval::<String>("theme.check({}).colors.light.shell")
                .await
                .unwrap(),
            "#edeff7"
        );
        assert_eq!(app.eval::<Value>("theme.get()").await.unwrap(), choice);
        app.eval::<Value>("(async () => { await theme.set({}); return theme.get() })()")
            .await
            .unwrap();
        assert_eq!(
            home.theme_looks().pack().accent.unwrap().seed.hex(),
            "#2563eb"
        );
    });
}

#[cfg(feature = "devtool")]
#[test]
fn losing_a_products_fill_preserves_the_choice_for_explanation() {
    run(async |product| {
        let app = &product.app;
        let home = lxapp::try_get(HOME).unwrap();
        let initial = home.theme_looks();
        use lingxia_theme::reader::{self, file, json as document};
        let root =
            document::parse(r##"{"colors":{"coral":{"light":"#ff7a59","use":"fill"}}}"##).unwrap();
        let mut faults = vec![];
        let (base, _) = file::read_file(&root, file::Owner::Host, 0, &mut faults);
        assert!(faults.is_empty());
        let (dev, _) = reader::preference(&base, "dev", &json!({}));
        lingxia::dev::apply_dev_theme(None, Some(&json!(dev).to_string()), Some(json!(base)))
            .unwrap();
        let saved = app
            .eval::<Value>(
                r##"(async () => {
            await theme.set({colors: {"on-coral": "#180805"}});
            return theme.get();
        })()"##,
            )
            .await
            .unwrap();
        lingxia::dev::apply_dev_theme(None, None, None).unwrap();
        assert_eq!(app.eval::<Value>("theme.get()").await.unwrap(), saved);
        assert!(
            app.eval::<bool>("theme.check(theme.get()).problems.length > 0")
                .await
                .unwrap()
        );
        assert_eq!(home.theme_looks().pack(), initial.pack());
    });
}

/// What a font file holds and the name it ships under; no side of this reads one as a font. `sans`
/// and `mono`, other ones in each test, since a device keeps what it was sent.
#[cfg(feature = "devtool")]
type Fonts = [(&'static str, &'static str); 2];

/// A dev session that hands out both fonts, each once and only after the sender says so.
#[cfg(feature = "devtool")]
fn serves(fonts: Fonts) -> (std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}/__lingxia/dev", listener.local_addr().unwrap());
    lingxia::dev::set_active_bundle_endpoint(Some(lingxia::dev::DevBundleEndpoint {
        base_url,
        auth: None,
    }));
    let (send, ready) = std::sync::mpsc::channel();
    let served = std::thread::spawn(move || {
        ready.recv().unwrap();
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let asked = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let font = (fonts.into_iter())
                .find(|(_, name)| asked.contains(&format!("/host-font/{name} ")));
            let (contents, _) = font.unwrap_or_else(|| panic!("{asked}"));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{contents}",
                contents.len()
            )
            .unwrap();
        }
    });
    (send, served)
}

/// The dev session pushes a product theme that draws `sans` and `mono` in files.
#[cfg(feature = "devtool")]
fn push(fonts: Fonts) {
    use lingxia_theme::reader::{self, file};
    use lingxia_theme::{Font, PackedFont};
    let mut base = file::Theme::default();
    for (slot, (_, name)) in [0, 2].into_iter().zip(fonts) {
        let font = file::Source::Packed(PackedFont::parse(name).unwrap());
        base.font[slot] = Some(Font::Files(vec![font]).into());
    }
    let (pack, _) = reader::preference(&base, "dev", &json!({}));
    lingxia::dev::apply_dev_theme(None, Some(&json!(pack).to_string()), Some(json!(base))).unwrap();
}

/// What `sans` and `mono` are drawn in: what the file holds, or `system`.
#[cfg(feature = "devtool")]
fn drawn(worn: &lingxia_theme::Worn) -> [Option<String>; 2] {
    let fonts = worn.fonts();
    [&fonts.sans, &fonts.mono].map(|font| {
        font.as_ref().map(|font| match font.files() {
            [] => "system".to_owned(),
            files => std::fs::read_to_string(&files[0]).unwrap(),
        })
    })
}

#[cfg(feature = "devtool")]
fn keys(sans: &str, mono: &str) -> [Option<String>; 2] {
    [sans, mono].map(|font| Some(font.to_owned()))
}

/// A View that keeps the themes it is given.
#[cfg(feature = "devtool")]
#[derive(Default)]
struct View(std::sync::Mutex<Vec<lingxia_theme::Worn>>);

#[cfg(feature = "devtool")]
static VIEWS: std::sync::Mutex<Vec<(String, std::sync::Arc<View>)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(feature = "devtool")]
struct Views;

#[cfg(feature = "devtool")]
impl lxapp::GpuPageViewFactory for Views {
    fn create(&self, page: lxapp::PageInstance) -> lxapp::GpuViewCreation {
        let view = std::sync::Arc::new(View::default());
        VIEWS.lock().unwrap().push((page.appid(), view.clone()));
        Box::pin(std::future::ready(Ok(view as _)))
    }
}

/// The View of a page of `appid` that nobody shows, with nothing given to it yet.
#[cfg(feature = "devtool")]
async fn view_of(appid: &str) -> std::sync::Arc<View> {
    let made = || {
        let views = VIEWS.lock().unwrap();
        views
            .iter()
            .find(|(of, _)| of == appid)
            .map(|(_, view)| view.clone())
    };
    if made().is_none() {
        let app = lxapp::try_get(appid).unwrap();
        app.create_page_for_entry("pages/home/index");
    }
    until("the View is made", || made().is_some()).await;
    let view = made().unwrap();
    view.0.lock().unwrap().clear();
    view
}

#[cfg(feature = "devtool")]
impl View {
    fn given(&self) -> Vec<[Option<String>; 2]> {
        self.0.lock().unwrap().iter().map(drawn).collect()
    }
}

#[cfg(feature = "devtool")]
impl lxapp::GpuPageView for View {
    fn update_environment(&self, update: lxapp::PageViewEnvironment) -> lingxia::Result<()> {
        if let lxapp::PageViewEnvironment::Theme { worn, .. } = update {
            self.0.lock().unwrap().push(*worn);
        }
        Ok(())
    }
    fn deliver(
        &self,
        _: lxapp::GpuViewGeneration,
        _: lxapp::GpuViewMessage,
    ) -> lingxia::Result<()> {
        Ok(())
    }
    fn write_state(
        &self,
        _: lxapp::GpuViewGeneration,
        _: lxapp::GpuStateWrite,
    ) -> lingxia::Result<()> {
        Ok(())
    }
    fn connect(&self, _: lxapp::GpuViewGeneration) -> lingxia::Result<()> {
        Ok(())
    }
    fn request_leave(&self, _: lxapp::LeaveReason, _: bool) -> lingxia::Result<()> {
        Ok(())
    }
    fn reload(&self) -> lingxia::Result<()> {
        Ok(())
    }
    fn park(&self) -> lingxia::Result<()> {
        Ok(())
    }
    fn retain_surface(&self, _: bool) -> lingxia::Result<()> {
        Ok(())
    }
    fn dispose(&self) {}
}

#[cfg(feature = "devtool")]
async fn until(what: &str, is: impl Fn() -> bool) {
    for _ in 0..500 {
        if is() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("never: {what}");
}

#[cfg(feature = "devtool")]
#[test]
fn pushed_fonts_reach_every_open_page_once_all_of_them_are_here() {
    const FONTS: Fonts = [
        (
            "one sans",
            "8c20a9d03ebf24b724c3152a85722622978a90d60099d7917a5b8a1a94768fcd.ttf",
        ),
        (
            "one mono",
            "8e7de4703f2b2432db4c2c39e2a21d8d6a21a638f1295795756070b998bf9548.ttf",
        ),
    ];
    run(async |_| {
        let views = [view_of(PLAIN).await, view_of(GUEST).await];
        let (send, served) = serves(FONTS);
        push(FONTS);
        let first = keys("system", "system");
        until("the pages are drawn without them", || {
            views.iter().all(|view| view.given() == [first.clone()])
        })
        .await;
        send.send(()).unwrap();
        served.join().unwrap();
        until("the pages take the fonts", || {
            views.iter().all(|view| view.given().len() > 1)
        })
        .await;
        lingxia::dev::set_active_bundle_endpoint(None);
        for view in &views {
            let expected = [first.clone(), keys(FONTS[0].0, FONTS[1].0)];
            assert_eq!(view.given(), expected);
        }
    });
}

#[cfg(feature = "devtool")]
#[test]
fn a_pushed_font_the_person_left_out_is_there_when_they_want_it_back() {
    const FONTS: Fonts = [
        (
            "two sans",
            "143df594ff8899b57503d35e0f8d366643a0006cd6f4fee7447e63679154bb41.ttf",
        ),
        (
            "two mono",
            "97d12cc0a25544ab2b9f972f09f03c367ea09cb8b6e17ef434d33a6f74b551f5.ttf",
        ),
    ];
    run(async |product| {
        let app = &product.app;
        let view = view_of(PLAIN).await;
        app.eval::<Value>(r#"theme.set({font:{sans:"system"}}).then(() => null)"#)
            .await
            .unwrap();
        let (send, served) = serves(FONTS);
        push(FONTS);
        send.send(()).unwrap();
        served.join().unwrap();
        // The pages are told once the device has dropped what it need not keep.
        let kept = keys("system", FONTS[1].0);
        until("the font they kept", || view.given().last() == Some(&kept)).await;
        lingxia::dev::set_active_bundle_endpoint(None);
        app.eval::<Value>(r#"theme.set("auto").then(() => null)"#)
            .await
            .unwrap();
        let worn = lxapp::theme_for(PLAIN).unwrap();
        assert_eq!(drawn(&worn), keys(FONTS[0].0, FONTS[1].0));
    });
}
