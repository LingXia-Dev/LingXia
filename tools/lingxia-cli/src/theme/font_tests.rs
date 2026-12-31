use super::test_font::TestFont;
use super::*;
use lingxia_theme::{FONTS_DIR, Font, PackedFont};

const LETTERS: &str = "HamburgHnx0123456789";

/// A font nothing is to be said of.
fn plain(family: &str) -> TestFont {
    TestFont::new(family, LETTERS, 600)
}

fn put(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// What is said of `fonts` as the list of `slot`: what stops a build, and what does not.
fn said(slot: &str, languages: &[&str], fonts: Vec<(&str, TestFont)>) -> [Vec<String>; 2] {
    let dir = tempfile::tempdir().unwrap();
    let mut list = Vec::new();
    for (name, font) in fonts {
        put(&dir.path().join("fonts").join(name), font.bytes());
        list.push(format!("../fonts/{name}"));
    }
    let theme = dir.path().join("themes/brand.json");
    put(
        &theme,
        serde_json::json!({ "font": { slot: list } }).to_string(),
    );
    let mut chain = file::chain(&theme, Owner::Host);
    assert!(chain.faults.is_empty(), "{:?}", chain.faults);
    let languages: Vec<String> = languages.iter().map(|tag| (*tag).to_owned()).collect();
    let found = fonts::inspect(&mut chain.themes[0], &languages);
    [found.faults, found.warnings].map(|lines| lines.into_iter().map(|line| line.text).collect())
}

#[test]
fn a_font_that_cannot_be_used_is_said_at_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let theme = dir.path().join("themes/brand.json");
    let file = |name: &str| dir.path().join("fonts").join(name);
    put(&file("good.ttf"), plain("Brand Sans").bytes());
    put(&file("packed.ttf"), b"wOF2 and the rest");
    put(&file("several.otf"), b"ttcf and the rest");
    let whole = plain("Brand Sans").bytes();
    put(&file("cut.ttf"), &whole[..whole.len() / 2]);
    put(&file("empty.ttf"), b"");
    for (written, why) in [
        ("../fonts/none.ttf", "../fonts/none.ttf does not exist"),
        (
            "Brand Sans",
            "\"Brand Sans\" is not a file; write \"./…\" or \"../…\", or \"system\"",
        ),
        (
            "../fonts/packed.ttf",
            "packed.ttf cannot be used; convert it to .ttf or .otf",
        ),
        (
            "../fonts/several.otf",
            "several.otf holds several fonts; extract the one you need to .ttf or .otf",
        ),
        ("../fonts/cut.ttf", "cut.ttf is not a font, or is damaged"),
        (
            "../fonts/empty.ttf",
            "empty.ttf is not a font, or is damaged",
        ),
    ] {
        let text = format!(
            "{{\n  \"font\": {{\n    \"sans\": [\"../fonts/good.ttf\",\n      \"{written}\"]\n  }}\n}}"
        );
        put(&theme, text);
        let error = load_host(&theme).unwrap_err().to_string();
        assert!(
            error.ends_with(&format!("brand.json:4: font.sans: {why}")),
            "{error}"
        );
        assert_eq!(error.lines().count(), 1, "{error}");
    }
}

#[test]
fn a_font_no_character_comes_from_stops_the_build() {
    let two = |second| {
        said(
            "sans",
            &[],
            vec![("a.ttf", plain("Brand Sans")), ("b.ttf", second)],
        )
    };
    assert_eq!(
        two(plain("Brand Sans Medium").weight(500))[0],
        [
            "font.sans: b.ttf (\"Brand Sans Medium\") is never used after a.ttf (\"Brand Sans\"); \
             give both one family name, or use a variable font"
        ]
    );
    let twin = &two(plain("Brand Sans"))[0];
    assert!(
        twin[0].contains("the same weight and the same characters"),
        "{twin:?}"
    );
    for used in [
        plain("Brand Sans").weight(500),
        plain("Brand Sans").also("é", 600),
        plain("Other").also("é", 600),
    ] {
        assert_eq!(two(used)[0], [""; 0]);
    }
}

#[test]
fn a_chinese_font_before_a_latin_one_is_said_with_the_order_to_write() {
    let chinese = || ("han.otf", plain("Han").also("们的", 1000));
    let whole = || ("latin.ttf", plain("Latin").also("é", 600));
    let ascii = || ("latin.ttf", plain("Latin"));
    let none = || [const { Vec::<String>::new() }; 2];
    assert_eq!(
        said("sans", &[], vec![chinese(), whole()]),
        [
            vec![],
            vec![
                "font.sans: the Latin letters are drawn in han.otf and never in latin.ttf; \
                 put latin.ttf before han.otf"
                    .to_owned()
            ]
        ]
    );
    assert_eq!(
        said("sans", &[], vec![chinese(), ascii()]),
        [
            vec![
                "font.sans: latin.ttf (\"Latin\") is never used after han.otf (\"Han\"), \
                 which has Latin letters too; put latin.ttf before han.otf"
                    .to_owned()
            ],
            vec![]
        ]
    );
    for latin in [whole, ascii] {
        assert_eq!(said("sans", &[], vec![latin(), chinese()]), none());
    }
    // A Latin font stands first already: the order is not what is wrong.
    let more = ("more.ttf", plain("More").also("ñ", 600));
    assert_eq!(said("sans", &[], vec![whole(), chinese(), more]), none());
}

#[test]
fn a_warning_names_the_file_and_what_a_reader_will_see() {
    let one = |font| vec![("a.ttf", font)];
    type Case<'a> = (&'a str, &'a [&'a str], Vec<(&'a str, TestFont)>, &'a str);
    let cases: Vec<Case> = vec![
        (
            "sans",
            &["en-US", "zh-CN"],
            one(plain("Brand")),
            "no file here has Chinese characters",
        ),
        (
            "sans",
            &["zh-CN", "ja"],
            one(plain("Brand").also("们的", 1000)),
            "a.ttf draws characters as in mainland China, and so in ja too",
        ),
        (
            "sans",
            &[],
            one(TestFont::new("Brand", "Hamburg023456789", 600).also("1", 300)),
            "the digits of a.ttf differ in width",
        ),
        (
            "mono",
            &[],
            one(plain("Brand").also("iWm.", 700)),
            "a.ttf is not monospaced",
        ),
        (
            "sans",
            &[],
            one(plain("Brand").line(1000, 200).capital(600)),
            "a.ttf leaves 20% of the size more room above its letters",
        ),
        (
            "sans",
            &[],
            one(plain("Brand").embedding(2)),
            "forbid embedding",
        ),
        (
            "sans",
            &[],
            vec![
                ("a.ttf", plain("Brand")),
                ("b.ttf", plain("Brand").weight(700)),
            ],
            "\"Brand\" has only regular and bold",
        ),
        (
            "sans",
            &[],
            vec![
                ("a.ttf", plain("Brand").weights(100, 900)),
                ("b.ttf", TestFont::new("Han", "们的", 1000)),
                ("c.ttf", TestFont::new("Han", "们的", 1000).weight(700)),
            ],
            "b.ttf, c.ttf have no 500 or 600",
        ),
    ];
    for (slot, languages, fonts, wanted) in cases {
        let [faults, warnings] = said(slot, languages, fonts);
        assert_eq!(faults, [""; 0]);
        let [line] = &warnings[..] else {
            panic!("{wanted}: {warnings:?}");
        };
        assert!(line.contains(wanted), "{line}");
    }
}

#[test]
fn a_whole_list_is_shipped_without_a_word() {
    let han = |family| TestFont::new(family, "們们的", 1000);
    type Case<'a> = (&'a str, &'a [&'a str], Vec<(&'a str, TestFont)>);
    let cases: Vec<Case> = vec![
        (
            "sans",
            &["en-US", "zh-CN", "zh-TW"],
            vec![
                ("a.ttf", plain("Brand").weights(300, 700)),
                ("b.ttf", han("Han").weights(200, 900)),
            ],
        ),
        ("mono", &["zh-CN"], vec![("a.ttf", plain("Code"))]),
        // Icons are drawn in one weight whatever the text around them is in.
        (
            "sans",
            &[],
            vec![
                ("a.ttf", plain("Brand").weights(100, 900)),
                ("b.ttf", TestFont::new("Icons", "\u{e000}★", 1000)),
            ],
        ),
    ];
    for (slot, languages, fonts) in cases {
        assert_eq!(
            said(slot, languages, fonts),
            [const { Vec::<String>::new() }; 2]
        );
    }
}

#[test]
fn a_theme_with_fonts_and_sizes_says_who_gets_only_the_font() {
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("fonts/a.ttf"), plain("Brand").bytes());
    let theme = dir.path().join("themes/brand.json");
    put(
        &theme,
        r#"{ "font": { "sans": "../fonts/a.ttf" }, "text-size": { "base": "16/24" } }"#,
    );
    let reading = read(&theme, Owner::Host);
    assert_eq!(
        reading.warnings(Owner::Host),
        [""; 0],
        "a build says nothing"
    );
    let notes = reading.notes(Owner::Host);
    assert!(
        notes
            .iter()
            .any(|note| note.contains("takes the font and not the text-size")),
        "{notes:?}"
    );
}

#[test]
fn an_lxapp_ships_its_own_fonts_and_leaves_those_of_a_theme_outside() {
    let dir = tempfile::tempdir().unwrap();
    let at = |path: &str| dir.path().join(path);
    put(&at("app/lxapp.json"), r#"{ "appId": "app" }"#);
    put(&at("app/fonts/own.ttf"), plain("Own").bytes());
    put(&at("app/looks/code.ttf"), plain("Code").bytes());
    put(&at("shared/fonts/brand.ttf"), plain("Brand").bytes());
    put(
        &at("app/theme.json"),
        r#"{ "extends": "./looks/base.json", "font": { "serif": "./fonts/own.ttf" } }"#,
    );
    put(
        &at("app/looks/base.json"),
        r#"{ "extends": "../../shared/brand.json", "font": { "mono": "./code.ttf" } }"#,
    );
    put(
        &at("shared/brand.json"),
        r#"{ "font": { "sans": "./fonts/brand.ttf", "serif": "./fonts/brand.ttf", "mono": "system" } }"#,
    );
    let file = at("app/theme.json");
    let reading = read(&file, Owner::Lxapp);
    assert_eq!(reading.chain.notes.len(), 1, "{:?}", reading.chain.notes);
    let note = &reading.chain.notes[0];
    assert!(
        note.ends_with(
            "theme.json: font.sans from ../../shared/brand.json is not packed; pages use the host's font"
        ),
        "{note}"
    );
    let theme = load_lxapp_whole(&file).unwrap();
    assert_eq!(theme.pack.font.sans, None);
    let shipped: Vec<&Path> = theme.fonts.iter().map(|font| &*font.source).collect();
    let own = [&theme.pack.font.serif, &theme.pack.font.mono].map(|font| {
        let Some(Font::Files(files)) = font else {
            panic!("{font:?}");
        };
        let place = theme.fonts.iter().position(|font| font.name == files[0]);
        shipped[place.unwrap()].file_name().unwrap().to_owned()
    });
    assert_eq!(own, ["own.ttf", "code.ttf"]);
    assert_eq!(shipped.len(), 2, "{shipped:?}");

    // The build of a changed font leaves nothing of the one before.
    let output = at("out");
    place_fonts(&output, &theme.fonts).unwrap();
    put(
        &at("app/fonts/own.ttf"),
        plain("Own").also("é", 600).bytes(),
    );
    let next = load_lxapp_whole(&file).unwrap();
    assert_ne!(next.fonts, theme.fonts);
    place_fonts(&output, &next.fonts).unwrap();
    let mut placed: Vec<String> = fs::read_dir(output.join(FONTS_DIR))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    placed.sort();
    let mut names: Vec<String> = (next.fonts.iter())
        .map(|font| font.name.to_string())
        .collect();
    names.sort();
    assert_eq!(placed, names);
    place_fonts(&output, &[]).unwrap();
    assert!(!output.join(FONTS_DIR).exists());
}

#[test]
fn a_font_in_an_lxapp_needs_a_host_that_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    let theme = dir.path().join(THEME_PATH);
    put(&dir.path().join("own.ttf"), plain("Own").bytes());
    let least_with_fonts = crate::versions::THEME_FONTS_RUNTIME;
    for (font, least, passes) in [
        (r#""./own.ttf""#, "0.41.0", false),
        (r#""system""#, "0.41.3", false),
        (r#""./own.ttf""#, least_with_fonts, true),
        (r#""./own.ttf""#, "1.0.0", true),
    ] {
        put(
            &dir.path().join("lxapp.json"),
            format!(r#"{{ "appId": "app", "minRuntime": "{least}" }}"#),
        );
        put(&theme, format!(r#"{{ "font": {{ "sans": {font} }} }}"#));
        let loaded = load_lxapp(Some(&theme)).map_err(|error| error.to_string());
        assert_eq!(loaded.is_ok(), passes, "{least}: {loaded:?}");
        if let Err(error) = loaded {
            // What to do about it is never a line this CLI refuses in its turn.
            let line = match crate::versions::ensure_build_target(least_with_fonts) {
                Ok(()) => "theme.json:1: font needs \"minRuntime\"",
                Err(_) => "theme.json:1: this CLI builds for hosts up to",
            };
            assert!(error.contains(line), "{error}");
            assert!(error.contains(least_with_fonts), "{error}");
        }
    }
    put(&theme, r##"{ "accent": "#0f766e" }"##);
    put(
        &dir.path().join("lxapp.json"),
        r#"{ "appId": "app", "minRuntime": "0.41.0" }"#,
    );
    load_lxapp(Some(&theme)).unwrap();

    // A plugin that says nothing gets the line of the CLI that builds it.
    fs::remove_file(dir.path().join("lxapp.json")).unwrap();
    put(
        &dir.path().join("lxplugin.json"),
        r#"{ "lxPluginId": "p" }"#,
    );
    put(&theme, r#"{ "font": { "sans": "./own.ttf" } }"#);
    let floor = crate::versions::min_runtime_floor();
    assert_eq!(
        load_lxapp(Some(&theme)).is_ok(),
        crate::versions::carries_theme_fonts(&floor)
    );
}

#[test]
fn an_lxapp_that_speaks_chinese_hears_of_a_font_without_it() {
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("own.ttf"), plain("Own").bytes());
    let theme = dir.path().join(THEME_PATH);
    put(&theme, r#"{ "font": { "sans": "./own.ttf" } }"#);
    for (languages, count) in [(r#"["en-US"]"#, 0), (r#"["en-US", "zh-CN"]"#, 1)] {
        put(
            &dir.path().join("lxapp.json"),
            format!(r#"{{ "appId": "app", "languages": {languages} }}"#),
        );
        let warnings = read(&theme, Owner::Lxapp).warnings(Owner::Lxapp);
        assert_eq!(warnings.len(), count, "{warnings:?}");
    }
}

#[test]
fn files_with_one_content_ship_as_one_and_every_list_names_it() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.ttf", "b.ttf"] {
        put(&dir.path().join("fonts").join(name), plain("Brand").bytes());
    }
    let theme = dir.path().join("themes/brand.json");
    put(
        &theme,
        r#"{ "font": { "sans": "../fonts/a.ttf", "serif": "../fonts/b.ttf", "mono": "../fonts/a.ttf" } }"#,
    );
    let loaded = load_host(&theme).unwrap();
    let [font] = &loaded.fonts[..] else {
        panic!("{:?}", loaded.fonts);
    };
    for slot in loaded.pack.font.slots() {
        assert_eq!(slot.unwrap().files(), std::slice::from_ref(&font.name));
    }
    let here = dir.path().file_name().unwrap().to_str().unwrap();
    for text in [
        serde_json::to_string(&loaded.pack).unwrap(),
        serde_json::to_string(&loaded.written).unwrap(),
    ] {
        assert!(!text.contains(here), "{text}");
    }
}

#[test]
fn a_font_lies_in_the_project_of_its_theme_with_links_followed() {
    let dir = tempfile::tempdir().unwrap();
    let at = |path: &str| dir.path().join(path);
    for path in ["outside.ttf", "app/own.ttf", "app/lxapp/own.ttf"] {
        put(&at(path), plain("Brand").bytes());
    }
    put(&at("app/lingxia.yaml"), "");
    put(&at("app/lxapp/lxapp.json"), r#"{ "appId": "app" }"#);
    let said = |theme: &str, font: &str| {
        let owner = owner_of(&at(theme));
        put(
            &at(theme),
            format!("{{\n\"font\": {{ \"sans\": \"{font}\" }} }}"),
        );
        let faults = read(&at(theme), owner).faults();
        faults.first().cloned().unwrap_or_default()
    };
    // Anywhere in the project, above the theme's own folder too.
    for (theme, font) in [
        ("app/themes/brand.json", "../own.ttf"),
        ("app/themes/brand.json", "../lxapp/own.ttf"),
        ("app/lxapp/theme.json", "./own.ttf"),
    ] {
        assert_eq!(said(theme, font), "", "{theme} {font}");
    }
    let host = said("app/themes/brand.json", "../../outside.ttf");
    assert!(
        host.ends_with(
            "brand.json:2: font.sans: ../../outside.ttf lies outside the project of the app, \
             links followed; copy the font into it"
        ),
        "{host}"
    );
    let lxapp = said("app/lxapp/theme.json", "../own.ttf");
    assert!(lxapp.contains("outside the folder of the lxapp"), "{lxapp}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(at("outside.ttf"), at("app/lxapp/link.ttf")).unwrap();
        symlink(at("app/lxapp/own.ttf"), at("app/lxapp/inner.ttf")).unwrap();
        let link = said("app/lxapp/theme.json", "./link.ttf");
        assert!(link.contains("outside the folder of the lxapp"), "{link}");
        assert_eq!(said("app/lxapp/theme.json", "./inner.ttf"), "");

        // A theme that only looks as if it were in the folder brings no font.
        put(
            &at("shared.json"),
            r#"{ "font": { "sans": "./outside.ttf" } }"#,
        );
        symlink(at("shared.json"), at("app/lxapp/base.json")).unwrap();
        put(
            &at("app/lxapp/theme.json"),
            r#"{ "extends": "./base.json" }"#,
        );
        let reading = read(&at("app/lxapp/theme.json"), Owner::Lxapp);
        assert_eq!(reading.faults(), [""; 0]);
        assert_eq!(reading.chain.notes.len(), 1);
    }
}

/// The font is not even there: what an lxapp leaves is not looked for.
#[test]
fn a_font_an_lxapp_leaves_does_not_have_to_exist() {
    let dir = tempfile::tempdir().unwrap();
    put(
        &dir.path().join("shared/brand.json"),
        r#"{ "font": { "sans": "./gone.ttf" } }"#,
    );
    put(&dir.path().join("app/lxapp.json"), r#"{ "appId": "app" }"#);
    let theme = dir.path().join("app/theme.json");
    put(&theme, r#"{ "extends": "../shared/brand.json" }"#);
    let reading = read(&theme, Owner::Lxapp);
    assert_eq!(reading.faults(), [""; 0]);
    assert_eq!(reading.chain.notes.len(), 1);
}

#[test]
fn placing_fonts_takes_away_only_what_a_build_placed() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let theirs = out.join(FONTS_DIR).join("Brand.ttf");
    let partial = format!(".{}", PackedFont::new(&"a".repeat(64), "ttf").unwrap());
    let partial = out.join(FONTS_DIR).join(partial);
    put(&theirs, "theirs");
    put(&partial, "half");
    put(&dir.path().join("themes/a.ttf"), plain("Brand").bytes());
    let theme = dir.path().join("themes/brand.json");
    put(&theme, r#"{ "font": { "sans": "./a.ttf" } }"#);
    let fonts = load_host(&theme).unwrap().fonts;
    place_fonts(&out, &fonts).unwrap();
    let ours = out.join(FONTS_DIR).join(fonts[0].name.as_str());
    assert!(ours.is_file() && !partial.exists());
    place_fonts(&out, &[]).unwrap();
    assert!(!ours.exists());
    assert_eq!(fs::read_to_string(&theirs).unwrap(), "theirs");

    #[cfg(unix)]
    {
        let (elsewhere, out) = (dir.path().join("elsewhere"), dir.path().join("linked"));
        let kept = elsewhere.join(fonts[0].name.as_str());
        put(&kept, "theirs");
        fs::create_dir_all(&out).unwrap();
        std::os::unix::fs::symlink(&elsewhere, out.join(FONTS_DIR)).unwrap();
        place_fonts(&out, &[]).unwrap();
        let error = place_fonts(&out, &fonts).unwrap_err().to_string();
        assert!(error.contains("a folder of this build's own"), "{error}");
        assert_eq!(fs::read_to_string(&kept).unwrap(), "theirs");
    }
}
