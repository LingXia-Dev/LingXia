use super::*;
use crate::appservice::LxAppWorkers;
use crate::lxapp::{AppSessionClass, LxApp, TestApp};
use serde_json::{Value, json};

/// Contents stand for a font here: nothing on this side reads one as a font.
fn packed(contents: &str) -> PackedFont {
    let digest = ring::digest::digest(&SHA256, contents.as_bytes());
    let hash: String = (digest.as_ref().iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    PackedFont::new(&hash, "ttf").unwrap()
}

fn name_of(contents: &str) -> String {
    packed(contents).to_string()
}

fn platform(root: &Path) -> Arc<Platform> {
    Arc::new(
        Platform::new(
            root.join("data").display().to_string(),
            root.join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .unwrap(),
    )
}

/// A theme whose keys draw in fonts with these contents; `"system"` is the word.
fn host(font: Value) -> Option<Arc<str>> {
    Some(theme(font).into())
}

fn theme(font: Value) -> String {
    let mut font = font;
    for slot in font.as_object_mut().unwrap().values_mut() {
        for file in slot.as_array_mut().into_iter().flatten() {
            *file = name_of(file.as_str().unwrap()).into();
        }
    }
    json!({ "name": "t", "version": 1, "font": font }).to_string()
}

fn package(platform: &Platform, contents: &str) {
    platform.put_asset(
        format!("{FONTS_DIR}/{}", name_of(contents)),
        contents.as_bytes().to_vec(),
    );
}

/// What each key of a worn theme is drawn in: the contents of its files, or the word.
fn drawn(theme: &Option<Worn>) -> [Option<String>; 3] {
    theme.as_ref().unwrap().fonts().slots().map(|font| {
        font.map(|font| match font {
            Font::System => "system".to_owned(),
            Font::Files(files) => (files.iter())
                .map(|file| fs::read_to_string(file).unwrap())
                .collect::<Vec<_>>()
                .join("+"),
        })
    })
}

fn keys(sans: &str, serif: &str, mono: &str) -> [Option<String>; 3] {
    [sans, serif, mono].map(|word| (!word.is_empty()).then(|| word.to_owned()))
}

/// Everything in the host's directory of copies.
fn copies(platform: &Platform) -> Vec<String> {
    let dir = Shelf::host().copies(platform);
    let mut names: Vec<String> = (fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_packaged_font_is_copied_once_and_the_copies_of_an_earlier_release_go() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    package(&platform, "latin");
    package(&platform, "han");
    let host = self::host(json!({ "sans": ["latin", "han"], "mono": ["latin"] }));

    let (first, missing) = wear_over(&platform, host.clone(), None);
    assert_eq!(drawn(&first), keys("system", "", "system"));
    copy(&platform, &missing);
    let (worn, missing) = wear_over(&platform, host.clone(), None);
    assert_eq!(drawn(&worn), keys("latin+han", "", "latin"));
    assert!(missing.is_empty());

    // The package is read no more: what it holds under the name has changed unseen.
    platform.put_asset(format!("{FONTS_DIR}/{}", name_of("latin")), b"x".to_vec());
    let (again, missing) = wear_over(&platform, host, None);
    copy(&platform, &missing);
    assert_eq!(drawn(&again), drawn(&worn));

    package(&platform, "newer");
    let host = self::host(json!({ "sans": ["newer"] }));
    let (_, missing) = wear_over(&platform, host, None);
    copy(&platform, &missing);
    assert_eq!(copies(&platform), [name_of("newer")]);
}

#[test]
fn a_damaged_or_missing_file_leaves_its_whole_key_to_the_system() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    package(&platform, "good");
    platform.put_asset(format!("{FONTS_DIR}/{}", name_of("torn")), b"to".to_vec());
    let host = self::host(json!({
        "sans": ["good", "torn"], "serif": ["good", "absent"], "mono": ["good"]
    }));

    let (_, missing) = wear_over(&platform, host.clone(), None);
    copy(&platform, &missing);
    let (worn, missing) = wear_over(&platform, host, None);
    assert_eq!(drawn(&worn), keys("system", "system", "good"));
    // Neither is tried again, and no part of one stays.
    assert!(missing.is_empty());
    assert_eq!(copies(&platform), [name_of("good")]);
}

#[test]
fn a_pack_that_names_anything_but_a_packed_font_is_no_theme() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    ship(root.path(), None, &["own"]);
    let secret = root.path().join("secret.ttf");
    fs::write(&secret, "secret").unwrap();
    let secret = json!([secret.to_str().unwrap()]).to_string();
    let own = json!([name_of("own")]).to_string();
    package(&platform, "host");
    let (_, missing) = wear_over(&platform, host(json!({ "sans": ["host"] })), None);
    copy(&platform, &missing);
    for font in [
        r#""font":{"sans":["../secret.ttf"]}"#.to_owned(),
        format!(r#""font":{{"sans":{secret}}}"#),
        format!(r#""\u0066ont":{{"sans":{secret}}}"#),
        format!(r#""font":{{"sans":{own}}},"font":{{"sans":{secret}}}"#),
        format!(r#""font":{{"sans":{own},"\u0073ans":{secret}}}"#),
    ] {
        let theme = format!(r#"{{"name":"own","version":1,{font}}}"#);
        for (host, sans) in [(None, ""), (host(json!({ "sans": ["host"] })), "host")] {
            let shelf = Shelf::folder("app", "app.example", root.path(), false);
            let (worn, missing) = wear_over(&platform, host, Some((theme.clone(), shelf)));
            assert_eq!(drawn(&worn), keys(sans, "", ""), "{theme}");
            assert_eq!(worn.unwrap().pack(), &lingxia_theme::default_pack());
            assert!(missing.is_empty());
        }
    }
}

/// An lxapp of a dev session in `root`, with plugins that ship these themes.
struct Fixture {
    app: TestApp,
    plugins: Vec<String>,
    root: tempfile::TempDir,
}

fn ship(dir: &Path, font: Option<Value>, contents: &[&str]) {
    fs::create_dir_all(dir.join(FONTS_DIR)).unwrap();
    for contents in contents {
        fs::write(dir.join(FONTS_DIR).join(name_of(contents)), contents).unwrap();
    }
    if let Some(font) = font {
        fs::write(dir.join("theme.json"), theme(font)).unwrap();
    }
}

fn fixture(plugins: &[Option<Value>]) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let mut declared = serde_json::Map::new();
    let mut ids = Vec::new();
    for font in plugins {
        let id = format!("plugin.fonts.{}", uuid::Uuid::new_v4());
        let dir = root.path().join(".dev-plugins").join(&id);
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(
            dir.join("lxplugin.json"),
            json!({
                "lxPluginId": id, "minRuntime": crate::SDK_RUNTIME_VERSION, "version": "1.0.0",
                "logic": false, "pages": [{ "name": "entry", "path": "pages/entry" }]
            })
            .to_string(),
        )
        .unwrap();
        fs::write(dir.join("pages/entry.json"), "{}").unwrap();
        ship(&dir, font.clone(), &["plugin"]);
        declared.insert(
            format!("p{}", ids.len()),
            json!({ "lxPluginId": id, "version": "^1.0.0" }),
        );
        ids.push(id);
    }
    fs::create_dir_all(root.path().join("pages")).unwrap();
    fs::write(root.path().join("pages/home.json"), "{}").unwrap();
    let appid = format!("app.lingxia.fonts.{}", uuid::Uuid::new_v4());
    fs::write(
        root.path().join("lxapp.json"),
        json!({
            "appId": appid, "minRuntime": crate::SDK_RUNTIME_VERSION, "version": "1.0.0",
            "logic": false, "pages": [{ "name": "home", "path": "pages/home" }],
            "plugins": declared
        })
        .to_string(),
    )
    .unwrap();
    crate::lxapp::register_dev_bundle_source(appid.clone(), root.path());
    let app = LxApp::new_with_session_class_for_test(
        appid,
        platform(root.path()),
        LxAppWorkers::init(1).unwrap(),
        AppSessionClass::StandardApp,
    )
    .unwrap();
    let app = Arc::new(app);
    app.bind_arc();
    let app = TestApp(app);
    for id in &ids {
        app.get_or_create_page(&crate::plugin::build_plugin_page_path(id, "pages/entry"));
    }
    Fixture {
        app,
        plugins: ids,
        root,
    }
}

impl Fixture {
    /// The theme of a page once its fonts are there, as its first frame has it.
    fn worn(&self, plugin: Option<usize>) -> [Option<String>; 3] {
        let plugin = plugin.map(|index| self.plugins[index].as_str());
        futures::executor::block_on(self.app.fonts_ready(plugin));
        let (worn, missing) = self.app.worn_theme(plugin);
        assert!(missing.is_empty());
        drawn(&worn)
    }
}

#[test]
fn a_plugin_draws_in_its_own_theme_and_without_one_in_its_callers() {
    let f = fixture(&[Some(json!({ "sans": ["plugin"] })), None]);
    ship(
        f.root.path(),
        Some(json!({ "sans": ["app"], "mono": ["app"] })),
        &["app"],
    );
    assert_eq!(f.worn(None), keys("app", "", "app"));
    // Its own theme stands over the host's, never over the lxapp's that opened it.
    assert_eq!(f.worn(Some(0)), keys("plugin", "", ""));
    assert_eq!(f.worn(Some(1)), keys("app", "", "app"));
}

#[test]
fn a_dev_session_draws_in_a_copy_and_takes_a_replaced_font() {
    let f = fixture(&[]);
    ship(f.root.path(), Some(json!({ "sans": ["one"] })), &["one"]);
    assert_eq!(f.worn(None), keys("one", "", ""));
    // The build overwrites and removes its own files under an open page.
    let built = f.root.path().join(FONTS_DIR).join(name_of("one"));
    fs::write(&built, "torn").unwrap();
    assert_eq!(f.worn(None), keys("one", "", ""));
    fs::remove_file(&built).unwrap();
    ship(f.root.path(), Some(json!({ "sans": ["two"] })), &["two"]);
    assert_eq!(f.worn(None), keys("two", "", ""));
}

#[test]
fn an_lxapps_theme_takes_the_hosts_font_for_the_keys_it_leaves() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    package(&platform, "host");
    ship(root.path(), None, &["own"]);
    let host = self::host(json!({ "sans": ["host"], "mono": ["host"] }));
    let worn = |own: String| {
        let shelf = || Shelf::folder("app", "app.example", root.path(), false);
        let (_, missing) = wear_over(&platform, host.clone(), Some((own.clone(), shelf())));
        copy(&platform, &missing);
        drawn(&wear_over(&platform, host.clone(), Some((own, shelf()))).0)
    };
    assert_eq!(
        worn(theme(json!({ "sans": ["own"] }))),
        keys("own", "", "host")
    );
    assert_eq!(
        worn(theme(json!({ "sans": "system" }))),
        keys("system", "", "host")
    );
    let published = r#"{"name":"old","version":1,"type":{"family":{"sans":"system","serif":"system","mono":"system"}}}"#;
    assert_eq!(worn(published.to_owned()), keys("host", "", "host"));
}

#[test]
fn a_page_waits_only_for_the_host_fonts_it_draws_in() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    for contents in ["large", "small"] {
        package(&platform, contents);
    }
    let host = self::host(json!({ "sans": ["large"], "mono": ["small"] }));
    let own = theme(json!({ "sans": "system" }));
    let shelf = Shelf::folder("app", "app.example", root.path(), false);
    let (_, missing) = wear_over(&platform, host.clone(), Some((own, shelf)));
    let waited: Vec<_> = missing.iter().map(|font| font.name.clone()).collect();
    assert_eq!(waited, [packed("small")]);

    // Another page is still copying the large one.
    let large = copying(&Shelf::host().copies(&platform).join(name_of("large")));
    let _large = lock(&large);
    copy(&platform, &missing);
    assert_eq!(copies(&platform), [name_of("small")]);
    drop(_large);

    // What this page left is still a font of the host's.
    let (_, rest) = wear_over(&platform, host.clone(), None);
    copy(&platform, &rest);
    copy(&platform, &missing);
    let (worn, _) = wear_over(&platform, host, None);
    assert_eq!(drawn(&worn), keys("large", "", "small"));
}

#[test]
fn a_copy_that_failed_for_want_of_room_is_made_for_the_next_page() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    package(&platform, "font");
    let host = self::host(json!({ "sans": ["font"] }));
    // A file where the directory should be fails as a full disk does.
    let blocked = Shelf::host().copies(&platform);
    fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    fs::write(&blocked, "").unwrap();
    let (_, missing) = wear_over(&platform, host.clone(), None);
    copy(&platform, &missing);
    fs::remove_file(&blocked).unwrap();
    let (worn, missing) = wear_over(&platform, host.clone(), None);
    assert_eq!(drawn(&worn), keys("system", "", ""));
    copy(&platform, &missing);
    let (worn, _) = wear_over(&platform, host, None);
    assert_eq!(drawn(&worn), keys("font", "", ""));
}

/// A font during whose copying the system clears the cache.
#[cfg(unix)]
struct Cleared<'a>(PathBuf, &'a [u8]);

#[cfg(unix)]
impl Read for Cleared<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let _ = fs::remove_dir_all(&self.0);
        self.1.read(buffer)
    }
}

#[cfg(unix)]
#[test]
fn a_cache_cleared_while_a_font_is_copied_costs_it_only_this_time() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    package(&platform, "font");
    let host = self::host(json!({ "sans": ["font"] }));
    let (_, missing) = wear_over(&platform, host.clone(), None);
    let dir = missing[0].shelf.copies(&platform);
    copy_from(Ok(Cleared(dir.clone(), b"font")), &missing[0], &dir);
    assert!(!dir.exists());

    let (_, missing) = wear_over(&platform, host.clone(), None);
    copy(&platform, &missing);
    let (worn, _) = wear_over(&platform, host, None);
    assert_eq!(drawn(&worn), keys("font", "", ""));
}

#[test]
fn a_sweep_spares_what_another_process_still_writes() {
    let root = tempfile::tempdir().unwrap();
    let part = |name: &str, age: Duration| {
        let path = root.path().join(format!("{}.{name}.part", name_of(name)));
        let file = fs::File::create(&path).unwrap();
        file.set_modified(std::time::SystemTime::now() - age)
            .unwrap();
        path
    };
    let (writing, given_up) = (part("now", Duration::ZERO), part("before", UNFINISHED * 2));
    sweep(root.path(), &HashSet::new());
    assert!(writing.exists() && !given_up.exists());
}

#[test]
fn a_start_drops_the_copies_nothing_needs_any_more() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    platform.put_asset(
        "app.kept/theme.json",
        theme(json!({ "sans": ["now"] })).into_bytes(),
    );
    let place = |directory: &str, contents: &str| {
        let dir = copies_of(&platform).join(directory);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name_of(contents)), contents).unwrap();
        dir.join(name_of(contents))
    };
    let kept = [place("host", "host"), place("app-app.kept", "now")];
    let gone = [
        place("host", "before"),
        place("app-app.kept", "before"),
        place("app-app.gone", "own"),
        place("plugin-plugin.gone", "own"),
    ];
    // One a page draws from by now is in use, whatever the package says.
    let shelf = Shelf::folder("app", "app.open", root.path(), true);
    let open = place("app-app.open", "own");
    ship(root.path(), None, &["own"]);
    wear_over(
        &platform,
        None,
        Some((theme(json!({ "sans": ["own"] })), shelf)),
    );

    leave(&platform, &HashSet::from([packed("host")]));
    assert!(kept.iter().chain([&open]).all(|file| file.is_file()));
    assert!(!gone.iter().any(|file| file.exists()));
    assert!(!gone[2].parent().unwrap().exists());
}

#[cfg(feature = "dev")]
#[test]
fn a_pushed_host_theme_draws_in_the_system_font_until_its_own_is_here() {
    let root = tempfile::tempdir().unwrap();
    let platform = platform(root.path());
    package(&platform, "packaged");
    let pushed = host(json!({ "sans": ["pushed"], "mono": ["packaged"] }));
    let absent = dev::absent(&platform, pushed.as_deref().unwrap());
    assert_eq!(absent, [packed("pushed")]);

    let (_, missing) = wear_over(&platform, pushed.clone(), None);
    copy(&platform, &missing);
    let (worn, missing) = wear_over(&platform, pushed.clone(), None);
    assert_eq!(drawn(&worn), keys("system", "", "packaged"));
    assert!(missing.is_empty(), "it is in no package to look for");

    let other = Ok("another font".as_bytes());
    assert!(!dev::receive(&platform, &packed("pushed"), other));
    assert!(!dev::receive(
        &platform,
        &packed("pushed"),
        Err::<&[u8], _>("offline".to_owned())
    ));
    let worn = || wear_over(&platform, pushed.clone(), None).0;
    assert_eq!(drawn(&worn()), keys("system", "", "packaged"));

    let own = Ok("pushed".as_bytes());
    assert!(dev::receive(&platform, &packed("pushed"), own));
    assert_eq!(drawn(&worn()), keys("pushed", "", "packaged"));
}
