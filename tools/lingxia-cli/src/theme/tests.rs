use super::test_font::TestFont;
use super::*;
use lingxia_theme::{Appearance, Prefs, ResolvedTheme, Rgba, Role, contrast};

fn scratch() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A font nothing is to be said of.
fn write_font(path: &Path) {
    write_bytes(
        path,
        TestFont::new("Brand Sans", "Hamburg0123456789", 600).bytes(),
    );
}

fn write_bytes(path: &Path, bytes: Vec<u8>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// What the theme `text` ships in an lxapp, or everything that is wrong with it.
fn lxapp(text: &str) -> Result<Pack, String> {
    let dir = scratch();
    write(&dir.path().join("lxapp.json"), r#"{ "appId": "app" }"#);
    let file = dir.path().join(THEME_PATH);
    write(&file, text);
    load_lxapp(Some(&file)).map_err(|error| short(&error.to_string(), dir.path()))
}

/// `text` with the files in `dir` named from there.
fn short(text: &str, dir: &Path) -> String {
    text.replace(&format!("{}/", file::shown(dir)), "")
}

fn look(pack: &Pack, appearance: Appearance) -> ResolvedTheme {
    let prefs = Prefs {
        appearance,
        ..Prefs::default()
    };
    lingxia_theme::resolve(pack, &prefs).unwrap()
}

fn both(pack: &Pack, role: Role) -> [String; 2] {
    [Appearance::Light, Appearance::Dark].map(|at| look(pack, at).color(role).hex())
}

fn hex(text: &str) -> Rgba {
    Rgba::parse(text).unwrap()
}

#[test]
fn one_color_is_a_theme_and_ships_complete() {
    let pack = lxapp(r##"{ "accent": "#2563eb" }"##).unwrap();
    assert_eq!((pack.name.as_str(), pack.version), ("app", 1));
    assert_eq!(pack.accent.unwrap().seed, hex("#2563eb"));
    assert!(pack.appearance.dark.contains_key("canvas"));
    assert_eq!(
        lxapp("{}").unwrap().appearance,
        lxapp(r##"{ "accent": "#2563eb" }"##).unwrap().appearance
    );
}

#[test]
fn a_state_takes_one_color_and_a_ground_a_line_or_a_text_names_its_look() {
    for name in ["danger", "success", "warning", "info"] {
        let pack = lxapp(&format!(r##"{{ "colors": {{ "{name}": "#be2440" }} }}"##)).unwrap();
        let role = Role::from_name(name).unwrap();
        for at in [Appearance::Light, Appearance::Dark] {
            let theme = look(&pack, at);
            assert!(
                contrast(theme.color(role), theme.color(Role::Surface)) >= 3.0,
                "{name} in {at:?}"
            );
        }
        assert_eq!(both(&pack, role)[0], "#be2440", "kept where it shows");
    }
    let grounds = [
        "canvas",
        "surface",
        "surface-raised",
        "surface-sunken",
        "line",
        "line-strong",
    ];
    for name in grounds {
        for (color, line, other) in [("#ffffff", "light", "dark"), ("#101010", "dark", "light")] {
            let error = lxapp(&format!(
                "{{ \"colors\": {{\n \"{name}\": \"{color}\" }} }}"
            ))
            .unwrap_err();
            assert_eq!(
                error,
                format!(
                    r#"theme.json:2: {name} names its look: write {{ "{line}": "{color}" }}, and {other} stays as it is"#
                )
            );
        }
    }
    for name in ["text", "text-muted", "text-faint"] {
        let error = lxapp(&format!(r##"{{ "colors": {{ "{name}": "#222222" }} }}"##)).unwrap_err();
        assert!(
            error.contains(r##"write { "light": "#222222" }, and dark"##),
            "{error}"
        );
    }
}

#[test]
fn a_single_danger_stays_as_strong_in_dark() {
    let pack = lxapp(r##"{ "colors": { "danger": "#BE2440" } }"##).unwrap();
    assert_eq!(both(&pack, Role::Danger), ["#be2440", "#fd6372"]);
    // One look written: that one exactly, the other made from it.
    let named = lxapp(r##"{ "colors": { "danger": { "light": "#be2440" } } }"##).unwrap();
    assert_eq!(both(&named, Role::Danger), ["#be2440", "#fd6372"]);
}

/// How far apart two colors stand on the circle of hues.
fn apart(a: Rgba, b: Rgba) -> f64 {
    let turn = (a.oklch().h - b.oklch().h).rem_euclid(360.0);
    turn.min(360.0 - turn)
}

#[test]
fn a_list_with_one_look_keeps_its_hues_in_the_other() {
    let written = ["#2563eb", "#0f766e", "#c2410c"];
    let pack = lxapp(&format!(
        r#"{{ "colors": {{ "chart": {{ "light": {written:?} }} }} }}"#
    ))
    .unwrap();
    for (role, color) in [Role::Chart1, Role::Chart2, Role::Chart3]
        .into_iter()
        .zip(written)
    {
        let [light, dark] = both(&pack, role);
        assert_eq!(light, color);
        assert!(
            apart(hex(&dark), hex(color)) < 12.0,
            "{color} became {dark}"
        );
    }
}

#[test]
fn an_accent_with_two_looks_keeps_the_order_of_the_charts() {
    let pack = lxapp(r##"{ "accent": { "light": "#0b5fff", "dark": "#6ea8ff" } }"##).unwrap();
    assert_eq!(both(&pack, Role::Accent), ["#0b5fff", "#6ea8ff"]);
    let charts = [
        Role::Chart1,
        Role::Chart2,
        Role::Chart3,
        Role::Chart4,
        Role::Chart5,
        Role::Chart6,
        Role::Chart7,
        Role::Chart8,
    ];
    for role in charts {
        let [light, dark] = both(&pack, role).map(|color| hex(&color));
        // A gray has no hue to keep.
        if light.oklch().c > 0.04 {
            assert!(
                apart(light, dark) < 40.0,
                "{}: {} and {}",
                role.name(),
                light.hex(),
                dark.hex()
            );
        }
    }
    let one = lxapp(r##"{ "accent": { "dark": "#6ea8ff" } }"##).unwrap();
    assert_eq!(both(&one, Role::Accent)[1], "#6ea8ff");
    assert_eq!(one.accent.unwrap().seed, hex("#6ea8ff"));
}

#[test]
fn one_radius_sets_every_corner_and_keeps_a_checkbox_square() {
    let corners = |text: &str| {
        let pack = lxapp(&format!(r#"{{ "radius": {text} }}"#)).unwrap();
        assert_eq!(pack.shape.radius["DEFAULT"], pack.shape.radius["md"]);
        ["sm", "md", "lg", "xl", "2xl", "3xl"].map(|step| pack.shape.radius[step])
    };
    assert_eq!(corners("0"), [0.0; 6]);
    assert_eq!(corners("4"), [2.4, 3.2, 4.0, 5.6, 8.0, 11.2]);
    assert_eq!(corners("10"), [6.0, 8.0, 10.0, 14.0, 20.0, 28.0]);
    assert_eq!(corners("16"), [6.0, 14.0, 16.0, 20.0, 26.0, 34.0]);
    assert_eq!(corners("24"), [6.0, 22.0, 24.0, 28.0, 34.0, 42.0]);
    assert_eq!(
        corners(r#"{ "lg": 40 }"#),
        [6.0, 8.0, 40.0, 14.0, 20.0, 28.0]
    );
    assert_eq!(
        lxapp(r#"{ "radius": 25 }"#).unwrap_err(),
        "theme.json:1: radius goes from 0 to 24"
    );
}

#[test]
fn the_scales_ship_as_steps() {
    let pack = lxapp(
        r##"{
            "font": { "mono": "system" },
            "text-size": { "sm": "14/20", "lg": 18 },
            "spacing": 5,
            "duration": { "fast": 120 },
            "ease": { "standard": "cubic-bezier(0.2, 0, 0, 1)" }
        }"##,
    )
    .unwrap();
    // What is not written stays open for the host's theme.
    assert_eq!(
        pack.font.slots(),
        [None, None, Some(&lingxia_theme::Font::System)]
    );
    assert_eq!(
        (pack.typography.scale["sm"], pack.typography.leading["sm"]),
        (14.0, 20.0)
    );
    // 17/24 is the step it replaces.
    assert_eq!(
        (pack.typography.scale["lg"], pack.typography.leading["lg"]),
        (18.0, 25.0)
    );
    assert_eq!(pack.space.unit, 5.0);
    assert_eq!((pack.motion.fast, pack.motion.base), (120, 200));
    assert_eq!(pack.motion.easing, "cubic-bezier(0.2, 0, 0, 1)");
}

#[test]
fn a_color_of_ones_own_needs_one_look_and_its_text_may_differ_by_look() {
    let pack = lxapp(
        r##"{ "colors": {
            "coral": { "light": "#ff7a59", "use": "fill" },
            "on-coral": "#180805",
            "band": { "light": "#1d4ed8", "dark": "#a9c7ff", "use": "fill" },
            "on-band": { "light": "#fefefe", "dark": "#101010" },
            "route": { "light": "#0f766e", "use": "graphic" },
            "overdue": { "light": "#b42318", "use": "text", "on": ["surface", "surface-sunken"] }
        } }"##,
    )
    .unwrap();
    assert_eq!(
        pack.colors["route"].on,
        ["canvas", "surface", "surface-overlay"]
    );
    let dark = look(&pack, Appearance::Dark);
    for (ink, ground) in [("overdue", Role::Surface), ("overdue", Role::SurfaceSunken)] {
        assert!(contrast(dark.app[ink], dark.color(ground)) >= 4.5);
    }
    assert!(contrast(dark.app["on-coral"], dark.app["coral"]) >= 4.5);
    assert_eq!(dark.app["on-band"], hex("#101010"));
    assert_eq!(
        look(&pack, Appearance::Light).app["on-band"],
        hex("#fefefe")
    );
}

/// The lxapp's theme and the brand's it starts from.
fn brand_and_app(brand: &str, app: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = scratch();
    write(&dir.path().join("shared/brand.json"), brand);
    write(&dir.path().join("app/lxapp.json"), r#"{ "appId": "app" }"#);
    let theme = dir.path().join("app").join(THEME_PATH);
    write(&theme, app);
    (dir, theme)
}

const BRAND: &str = r##"{
    "accent": "#b6461c",
    "colors": {
        "canvas": { "light": "#faf6f0", "dark": "#161210" },
        "shell": { "light": "#f0e8dc" },
        "accent-soft": { "light": "#ffe0d2" },
        "danger": { "light": "#c2255a", "dark": "#f45a82" },
        "danger-soft": { "light": "#ffe3ea" },
        "chart": { "light": ["#b6461c", "#0f766e", "#6d28d9"], "dark": ["#f08a5d", "#2dd4bf", "#a78bfa"] },
        "coral": { "light": "#ff7a59", "use": "fill" },
        "on-coral": "#180805"
    },
    "radius": 16,
    "text-size": { "base": "16/28" }
}"##;

#[test]
fn an_lxapp_writes_over_the_brand_it_starts_from_color_by_color() {
    let (_dir, theme) = brand_and_app(
        BRAND,
        r##"{ "extends": "../shared/brand.json", "accent": "#0f766e", "radius": { "lg": 12 },
            "text-size": { "base": 18 },
            "colors": { "canvas": { "dark": "#000000" }, "danger": "#be2440", "chart": ["#0f766e", "#c2410c"] } }"##,
    );
    let pack = load_lxapp(Some(&theme)).unwrap();
    let plain = lxapp(r##"{ "accent": "#0f766e" }"##).unwrap();
    assert_eq!(both(&pack, Role::Accent)[0], both(&plain, Role::Accent)[0]);
    assert!(
        !pack.appearance.light.contains_key("accent-soft"),
        "made again"
    );
    assert_eq!(both(&pack, Role::Canvas), ["#faf6f0", "#000000"]);
    assert_eq!(both(&pack, Role::Danger)[0], "#be2440");
    assert!(
        !pack.appearance.light.contains_key("danger-soft"),
        "made again"
    );
    assert!(
        !pack.appearance.light.contains_key("shell"),
        "the app's, not an lxapp's"
    );
    assert_eq!(both(&pack, Role::Chart1)[0], "#0f766e");
    assert_eq!(both(&pack, Role::Chart2)[0], "#c2410c");
    assert!(
        !pack.appearance.light.contains_key("chart-3"),
        "a list is replaced whole"
    );
    assert_eq!(pack.colors["coral"].light, hex("#ff7a59"));
    assert_eq!(
        look(&pack, Appearance::Light).app["on-coral"],
        hex("#180805")
    );
    let corners = ["sm", "md", "lg", "xl", "2xl", "3xl"].map(|step| pack.shape.radius[step]);
    assert_eq!(corners, [6.0, 14.0, 12.0, 20.0, 26.0, 34.0]);
    assert_eq!(
        (
            pack.typography.scale["base"],
            pack.typography.leading["base"]
        ),
        (18.0, 32.0)
    );
}

#[test]
fn a_file_extending_a_wildcard_starts_from_its_reset_colors() {
    let (dir, theme) = brand_and_app(
        BRAND,
        r##"{ "extends": "../shared/reset.json", "colors": { "text": { "light": "#112233" } } }"##,
    );
    write(
        &dir.path().join("shared/reset.json"),
        r##"{ "extends": "./brand.json", "colors": { "canvas": { "dark": "#000000" }, "*": "auto" } }"##,
    );
    let pack = load_lxapp(Some(&theme)).unwrap();
    let expected = lxapp(
        r##"{ "accent": "#b6461c", "colors": {
        "*": "auto", "canvas": { "dark": "#000000" }, "text": { "light": "#112233" }
    } }"##,
    )
    .unwrap();
    assert_eq!(pack.accent, expected.accent);
    assert_eq!(pack.appearance, expected.appearance);
    assert_eq!(pack.colors["coral"].light, hex("#ff7a59"));
    assert_eq!(
        look(&pack, Appearance::Light).app["on-coral"],
        hex("#180805")
    );
    assert_eq!(pack.shape.radius["lg"], 16.0);
    for value in [r##""#123""##, r#"{ "light": "auto" }"#, "{}"] {
        let error = lxapp(&format!(r#"{{ "colors": {{ "*": {value} }} }}"#)).unwrap_err();
        assert!(error.contains(r#""*" takes only "auto""#), "{error}");
    }
}

#[test]
fn what_is_equal_to_the_default_still_writes_over_the_brand() {
    let (_dir, theme) = brand_and_app(
        r#"{ "glass": "solid", "spacing": 5, "font": { "sans": "./brand.ttf" }, "duration": { "fast": 90 } }"#,
        r#"{ "extends": "../shared/brand.json", "glass": "auto", "spacing": 4, "font": { "sans": "system" } }"#,
    );
    write_font(&theme.with_file_name("../shared/brand.ttf"));
    let pack = load_lxapp(Some(&theme)).unwrap();
    assert_eq!(pack.space.unit, 4.0);
    assert_eq!(pack.font.sans, Some(lingxia_theme::Font::System));
    assert_eq!(pack.motion.fast, 90);
    assert_eq!(pack.glass, Some(lingxia_theme::GlassMode::Auto));
}

#[test]
fn a_new_canvas_leaves_the_shell_of_the_file_under_it_only_in_the_other_look() {
    let dir = scratch();
    write(
        &dir.path().join("themes/shared/brand.json"),
        r##"{ "colors": { "shell": { "light": "#edeff7", "dark": "#1e2c43" } } }"##,
    );
    let theme = dir.path().join("themes/warm.json");
    write(
        &theme,
        r##"{ "extends": "./shared/brand.json", "colors": { "canvas": { "light": "#fbf7f0" } } }"##,
    );
    let pack = load(Some(&theme)).unwrap();
    assert!(!pack.appearance.light.contains_key("shell"));
    assert_eq!(pack.appearance.dark["shell"], hex("#1e2c43"));
    assert_eq!(pack.name, "warm");
}

#[test]
fn a_chain_reads_each_path_from_its_own_file_and_a_circle_is_named() {
    let dir = scratch();
    let at = |path: &str| dir.path().join(path);
    write(
        &at("base/colors.json"),
        r##"{ "accent": "#0f766e", "spacing": 5 }"##,
    );
    write(
        &at("shared/brand.json"),
        r#"{ "extends": "../base/colors.json", "spacing": 6 }"#,
    );
    write(
        &at("app/theme.json"),
        r#"{ "extends": "../shared/brand.json", "radius": 4 }"#,
    );
    let theme = at("app/theme.json");
    let pack = load_lxapp(Some(&theme)).unwrap();
    assert_eq!(pack.accent.unwrap().seed, hex("#0f766e"));
    assert_eq!((pack.space.unit, pack.shape.radius["lg"]), (6.0, 4.0));
    assert_eq!(files(&theme).len(), 3);

    write(
        &at("shared/brand.json"),
        "{\n  \"extends\": \"../app/theme.json\" }",
    );
    let error = load_lxapp(Some(&theme)).unwrap_err().to_string();
    assert_eq!(
        short(&error, dir.path()),
        "app/theme.json:1: extends ../shared/brand.json, which leads back to app/theme.json"
    );
    fs::remove_file(at("shared/brand.json")).unwrap();
    let error = short(
        &load_lxapp(Some(&theme)).unwrap_err().to_string(),
        dir.path(),
    );
    assert_eq!(
        error,
        "app/theme.json:1: extends ../shared/brand.json, but there is no such file (looked for shared/brand.json)"
    );
}

#[test]
fn a_miss_names_both_files_when_its_two_colors_stand_in_two() {
    let (dir, theme) = brand_and_app(
        "{ \"colors\": {\n \"text-muted\": { \"light\": \"#777777\" } } }",
        "{ \"extends\": \"../shared/brand.json\", \"colors\": {\n\n \"surface\": { \"light\": \"#cccccc\" } } }",
    );
    let error = short(
        &load_lxapp(Some(&theme)).unwrap_err().to_string(),
        dir.path(),
    );
    let line = error
        .lines()
        .find(|line| line.contains("text-muted is"))
        .unwrap_or_else(|| panic!("{error}"));
    assert!(
        line.starts_with("shared/brand.json:2: text-muted is "),
        "{line}"
    );
    assert!(line.ends_with("(surface: app/theme.json:3)"), "{line}");
}

#[test]
fn a_color_that_misses_is_said_once_with_a_value_that_passes_everything() {
    let theme =
        |light: &str| format!(r#"{{ "colors": {{ "text-muted": {{ "light": "{light}" }} }} }}"#);
    let error = lxapp(&theme("#9aa4b2")).unwrap_err();
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(
        error.starts_with("theme.json:1: text-muted is 2."),
        "{error}"
    );
    assert!(error.contains(" in light and needs 4.5:1; "), "{error}");
    let nearest = &error[error.find("; #").unwrap() + 2..][..7];
    lxapp(&theme(nearest)).unwrap();

    // A ground that carries nothing any more is blamed itself: nobody wrote the text on it.
    let error = lxapp(r##"{ "colors": { "surface": { "light": "#777777" } } }"##).unwrap_err();
    assert!(
        error
            .lines()
            .all(|line| line.starts_with("theme.json:1: surface is #777777 in light, ")),
        "{error}"
    );
    let at = error.rfind("; #").unwrap() + 2;
    let nearest = &error[at..][..7];
    let ground = format!(r#"{{ "colors": {{ "surface": {{ "light": "{nearest}" }} }} }}"#);
    lxapp(&ground).unwrap();
}

#[test]
fn a_written_accent_on_a_written_overlay_is_held_to_it_like_to_any_ground() {
    let theme = |accent: &str| {
        format!(
            r##"{{ "accent": {{ "light": "#1659cf", "dark": "{accent}" }},
"colors": {{ "surface-overlay": {{ "dark": "#35383d" }} }} }}"##
        )
    };
    let error = lxapp(&theme("#659cff")).unwrap_err();
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.starts_with("theme.json:1: accent is 4.3"), "{error}");
    assert!(error.contains("surface-overlay"), "{error}");
    let nearest = &error[error.find("; #").unwrap() + 2..][..7];
    lxapp(&theme(nearest)).unwrap();
}

#[test]
fn every_problem_is_said_in_one_run_in_the_order_of_the_lines() {
    let error = lxapp("{\n \"radius\": \"12px\",\n \"colors\": {\n  \"canvas\": { \"dark\": \"#fffff\" },\n  \"text-muted\": { \"light\": \"#9aa4b2\" }\n },\n \"version\": 1\n}")
        .unwrap_err();
    let lines: Vec<&str> = error
        .lines()
        .map(|line| &line[..line.find(": ").unwrap()])
        .collect();
    assert_eq!(
        lines,
        [
            "theme.json:2",
            "theme.json:4",
            "theme.json:5",
            "theme.json:7"
        ],
        "{error}"
    );
}

#[test]
fn what_is_written_wrong_is_said_with_what_to_write() {
    let colors = |text: &str| format!(r#"{{ "colors": {{ {text} }} }}"#);
    let cases = [
        (
            r##"{ "accent": { "blue": "#2563eb", "soft": true } }"##.to_owned(),
            r##"accent has no key blue or soft; a look is "light" or "dark"; one color is enough: "accent": "#2563eb""##,
        ),
        (
            r##"{ "accent": { "start": "#2563eb" } }"##.to_owned(),
            r#"accent has no key start; a look is "light" or "dark""#,
        ),
        (
            colors(r##""canvas": { "day": "#ffffff", "night": "#000000" }"##),
            r#"canvas has no key day or night; a look is "light" or "dark""#,
        ),
        (
            colors(r##""coral": { "drak": "#ff7a59", "use": "fill" }"##),
            r#"coral has no key drak; a look is "light" or "dark""#,
        ),
        (
            colors(r##""chart": { "night": ["#ff7a59"] }"##),
            r#"chart has no key night; a look is "light" or "dark""#,
        ),
        (
            colors(r##""chart": [{ "light": "#1d4ed8", "dark": "#8ab4ff" }]"##),
            r##"chart: each look has a list of its own: "chart": { "light": ["#1d4ed8", "##,
        ),
        (
            colors(r#""text": {}"#),
            r##"text has no color; write "text": { "light": "#18181b", "dark": "#f4f4f5" }"##,
        ),
        (
            colors(r#""coral": { "light": "red", "use": "fill" }, "on-coral": null"#),
            r##"on-coral is one color, not null; write "on-coral": "#ffffff""##,
        ),
        (
            r#"{ "accent": "notacolor" }"#.to_owned(),
            r##"'notacolor' is not a color such as "#2563eb""##,
        ),
        (
            r##"{ "canvas": { "dark": "#000000" } }"##.to_owned(),
            r#"canvas goes in colors: "colors": { "canvas": … }"#,
        ),
        (
            r##"{ "text": "#222222" }"##.to_owned(),
            r##"text is a color: "colors": { "text": { "light": "#222222" } }. The sizes of text are "text-size""##,
        ),
        (
            r##"{ "light": { "canvas": "#ffffff" } }"##.to_owned(),
            r##"the look goes inside the color: "colors": { "canvas": { "light": "#ffffff" } }"##,
        ),
        (
            r#"{ "raduis": 12 }"#.to_owned(),
            "a theme has no key raduis; did you mean radius?",
        ),
        (
            r#"{ "spacing": 4, "spacing": 5 }"#.to_owned(),
            "spacing is written twice (lines 1 and 1)",
        ),
        (
            r#"{ "radius": "12px" }"#.to_owned(),
            r#"radius is a number of pixels; write 12, not "12px""#,
        ),
        (
            r#"{ "duration": { "fast": "150ms" } }"#.to_owned(),
            "fast is a number of milliseconds; write 150",
        ),
        (
            r#"{ "text-size": { "base": "16px/24px" } }"#.to_owned(),
            r#"write "16/24""#,
        ),
        (
            r#"{ "ease": { "enter": "bounce" } }"#.to_owned(),
            "enter is written as in CSS",
        ),
        (
            r#"{ "extends": "brand" }"#.to_owned(),
            r#"did you mean "./brand.json"?"#,
        ),
        (
            r#"{ "extends": "..\\shared\\brand.json" }"#.to_owned(),
            r#"write / instead of \ in extends: "../shared/brand.json""#,
        ),
        (
            r#"{ "extends": "https://example.com/brand.json" }"#.to_owned(),
            "extends is a file on this disk",
        ),
        (
            r#"{ "extends": "" }"#.to_owned(),
            r#"such as "./brand.json""#,
        ),
        (
            r#"{ "extends": "./" }"#.to_owned(),
            r#"which is a folder; name a file, such as "./brand.json""#,
        ),
        (
            colors(r##""accent": "#2563eb""##),
            r##"at the top of the file: "accent": "#2563eb""##,
        ),
        (
            colors(r#""radius": 12"#),
            "radius stands beside colors, at the top of the file",
        ),
        (
            colors(r##""surfce": { "light": "#ffffff" }"##),
            "surfce is not a color of LingXia's; did you mean surface?",
        ),
        (
            colors(r##""brand": "#2563eb""##),
            r#"brand is not a color of LingXia's. The main color is "accent", at the top of the file; the colors to choose are canvas, surface, "#,
        ),
        (
            colors(r##""link": "#2563eb""##),
            r##"text-faint, danger, success, warning and info. For a color of your own: "link": { "light": "#2563eb", "use": "fill" }"##,
        ),
        (
            colors(r##""märz": { "light": "#2563eb", "use": "fill" }"##),
            "lowercase words with dashes, such as brand-band",
        ),
        (
            colors(r##""route": { "light": "#0f766ecc", "use": "graphic" }"##),
            r##"route lets its ground through, so it names both looks: "light": "#0f766ecc", "dark": "#"##,
        ),
        (
            colors(r##""danger-mark": "#ff0000""##),
            "danger-mark is not written: it follows danger",
        ),
        (
            colors(r##""on-accent-solid": "#ffffff""##),
            "on-accent-solid is not written: it is white or near-black, whichever reads on accent-solid",
        ),
        (
            colors(r##""chart-2": "#c2410c""##),
            "chart-2 is the second of the list chart",
        ),
        (
            colors(r##""shell": { "light": "#eeeeee" }"##),
            "only the theme of an app has shell",
        ),
        (
            colors(r##""canvas": { "high-contrast-dark": "#000000" }"##),
            "canvas takes light and dark; high contrast is made from them",
        ),
        (
            colors(r##""canvas": { "light": "#ffffff20" }"##),
            "lets what is behind it through",
        ),
        (
            colors(r##""canvas": { "light": "#ffffff", "use": "fill" }"##),
            r#"takes no "use""#,
        ),
        (
            colors(r##""accent-warm": { "light": "#b6461c", "use": "fill" }"##),
            "accent-warm begins with a word of LingXia's; turn it round: warm-accent",
        ),
        (
            colors(r##""text-success": { "light": "#0f7b3f", "use": "text" }"##),
            "text-success is already the class of success; give a color of your own another name, such as brand-text",
        ),
        (
            colors(r##""danger-line": { "light": "#c93434", "use": "graphic" }"##),
            "danger-line begins with a word of LingXia's; give it another name, such as brand-line",
        ),
        (
            colors(r##""background": { "light": "#ffffff" }"##),
            "background is not a color of LingXia's; its name here is canvas",
        ),
        (
            colors(r##""primary": "#2563eb""##),
            "its name here is accent, at the top of the file",
        ),
        (
            colors(r##""center": { "light": "#0f766e", "use": "graphic" }"##),
            "the class bg-center, which Tailwind has",
        ),
        (
            colors(r##""red-500": { "light": "#b42318", "use": "graphic" }"##),
            "the class bg-red-500",
        ),
        (
            colors(r##""brandBand": { "light": "#b42318", "use": "fill" }"##),
            "write brand-band",
        ),
        (
            colors(r##""route": { "light": "#0f766e", "use": "graphic" }, "on-route": "#ffffff""##),
            r#"on-route is the text on a fill, and route has "use": "graphic""#,
        ),
        (
            colors(r##""coral": { "light": "#ff7a59", "use": "fill" }, "on-corl": "#180805""##),
            "did you mean on-coral?",
        ),
        (
            colors(r##""coral": { "light": "#ff7a59", "use": "fill", "on": ["text"] }"##),
            "coral is on text, which is no ground",
        ),
        (
            colors(r#""coral": { "use": "fill" }"#),
            "coral has no color",
        ),
        (
            colors(r#""chart": "green""#),
            "chart is a list of colors in order",
        ),
        ("{ \"accent\": }".to_owned(), "not JSON"),
        (r##"{ "accent": "#2563eb", }"##.to_owned(), "take it out"),
    ];
    for (text, said) in cases {
        let error = lxapp(&text).unwrap_err();
        assert!(error.contains(said), "{text}\n  {error}");
        assert!(error.starts_with("theme.json:1: "), "{error}");
        assert_eq!(error.lines().count(), 1, "{text}\n  {error}");
    }
}

#[test]
fn the_colors_of_a_file_are_all_the_engine_lets_be_written() {
    for role in Role::ALL {
        let name = role.name();
        let text = format!(r##"{{ "colors": {{ "{name}": {{ "light": "#808080" }} }} }}"##);
        let error = lxapp(&text).err().unwrap_or_default();
        assert!(
            !error.contains("is not a color of LingXia's"),
            "{name}: {error}"
        );
    }
}

#[test]
fn a_theme_check_says_what_became_of_a_single_color() {
    let dir = scratch();
    let file = dir.path().join(THEME_PATH);
    write(
        &file,
        r##"{ "accent": "#ff6a00", "colors": { "danger": "#be2440" } }"##,
    );
    let fates = build::fates(&read(&file, Owner::Lxapp), Owner::Lxapp);
    assert_eq!(
        fates,
        [
            "accent #ff6a00: #b54900 in light (darker, to read as a link), #ff7428 in dark (lighter, to read as a link)",
            r##"  buttons: #c85200 in light (darker), #c14e00 in dark (darker), with white text; for buttons in #ff6a00 write "colors": { "accent-solid": "#ff6a00" }, with near-black text"##,
            "danger #be2440: as written in light, #fd6372 in dark (lighter, to show there)",
        ]
    );
    write(
        &file,
        r##"{ "accent": "#ff6a00", "colors": { "accent-solid": "#ff6a00" } }"##,
    );
    let pack = load_lxapp(Some(&file)).unwrap();
    assert_eq!(both(&pack, Role::AccentSolid), ["#ff6a00", "#ff6a00"]);

    assert!(
        build::fates(&read(&file, Owner::Lxapp), Owner::Lxapp)
            .iter()
            .any(|line| line
                == "accent-solid #ff6a00: as written in light and dark, with near-black text")
    );

    write(&file, r##"{ "accent": "#1659cf" }"##);
    assert!(
        build::fates(&read(&file, Owner::Lxapp), Owner::Lxapp)
            .iter()
            .any(|line| line.ends_with(r##"for buttons in #1659cf write "colors": { "accent-solid": "#1659cf" }, with white text"##))
    );

    write(&file, r##"{ "colors": { "accent-solid": "#007aff" } }"##);
    let fates = build::fates(&read(&file, Owner::Lxapp), Owner::Lxapp);
    assert_eq!(
        fates,
        ["accent-solid #007aff: #0072f0 in light and dark (darker), with white text"]
    );

    write(
        &file,
        r##"{ "colors": { "accent-solid": { "light": "#1659cf", "dark": "#ff6a00" } } }"##,
    );
    assert_eq!(
        build::fates(&read(&file, Owner::Lxapp), Owner::Lxapp),
        [
            "accent-solid: as written in light with white text, as written in dark with near-black text"
        ]
    );

    // One look of the accent: it stays as written, and the line says what fills the other.
    write(&file, r##"{ "accent": { "light": "#0b5fff" } }"##);
    let reading = read(&file, Owner::Lxapp);
    let dark = &both(reading.pack.as_ref().unwrap(), Role::Accent)[1];
    assert_ne!(dark, "#0b5fff");
    assert_eq!(
        build::fates(&reading, Owner::Lxapp)[0],
        format!("accent #0b5fff: as written in light, {dark} in dark (lighter, to read as a link)")
    );
}

#[test]
fn a_new_theme_is_one_line_or_starts_from_a_file() {
    let dir = scratch();
    let out = dir.path().join("app").join(THEME_PATH);
    new(&out, Some("#0f9d58"), None).unwrap();
    assert_eq!(
        fs::read_to_string(&out).unwrap(),
        "{\n  \"accent\": \"#0f9d58\"\n}\n"
    );
    let error = new(&out, None, None).unwrap_err().to_string();
    assert!(error.contains("exists"), "{error}");

    let brand = dir.path().join("shared/brand.json");
    write(&brand, r##"{ "accent": "#b6461c" }"##);
    let from = dir.path().join("other").join(THEME_PATH);
    new(&from, None, Some(&brand)).unwrap();
    assert_eq!(
        fs::read_to_string(&from).unwrap(),
        "{\n  \"extends\": \"../shared/brand.json\"\n}\n"
    );
    assert_eq!(
        load(Some(&from)).unwrap().accent.unwrap().seed,
        hex("#b6461c")
    );
}

#[test]
fn a_theme_file_names_the_schema_of_its_project() {
    let dir = scratch();
    let host = dir.path().join("host");
    write(&host.join("lingxia.yaml"), "app: {}\n");
    let ocean = host.join("themes/ocean.json");
    new(&ocean, Some("#0f766e"), None).unwrap();
    assert_eq!(
        fs::read_to_string(&ocean).unwrap(),
        "{\n  \"$schema\": \"../.lingxia/theme.schema.json\",\n  \"accent\": \"#0f766e\"\n}\n"
    );
    let lxapp = dir.path().join("app");
    write(&lxapp.join("lxapp.json"), r#"{ "appId": "app" }"#);
    new(&lxapp.join(THEME_PATH), None, None).unwrap();
    let written = fs::read_to_string(lxapp.join(THEME_PATH)).unwrap();
    assert!(
        written.contains(r#""$schema": "./.lingxia/theme.schema.json""#),
        "{written}"
    );
    // What others start from lies deeper and has the same help.
    let shared = host.join("themes/shared/brand.json");
    new(&shared, None, None).unwrap();
    let written = fs::read_to_string(shared).unwrap();
    assert!(
        written.contains(r#""$schema": "../../.lingxia/theme.schema.json""#),
        "{written}"
    );
    // Only the theme of an app offers `shell`.
    let shell = |root: &Path| {
        let schema = fs::read_to_string(root.join(SCHEMA_PATH)).unwrap();
        let schema: Value = serde_json::from_str(&schema).unwrap();
        schema["properties"]["colors"]["properties"]["shell"]["not"].is_null()
    };
    assert!(shell(&host) && !shell(&lxapp));
}

#[test]
fn the_schemas_and_the_reader_know_the_same_keys() {
    let keys = |value: &Value| -> std::collections::BTreeSet<String> {
        value["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    let set = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    let mut colors: std::collections::BTreeSet<String> = file::COLORS
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect();
    colors.extend(["chart".to_owned(), "hue".to_owned(), "*".to_owned()]);
    for text in [
        include_str!("../../schemas/lxapp-theme.schema.json"),
        include_str!("../../schemas/host-theme.schema.json"),
    ] {
        let schema: Value = serde_json::from_str(text).unwrap();
        let mut top: std::collections::BTreeSet<String> = set(&file::KEYS);
        top.insert("$schema".to_owned());
        assert_eq!(keys(&schema), top);
        assert_eq!(keys(&schema["properties"]["colors"]), colors);
        assert_eq!(
            schema["properties"]["colors"]["properties"]["*"]["enum"],
            serde_json::json!(["auto"])
        );
        let steps = |key: &str| keys(&schema["properties"][key]);
        assert_eq!(steps("font"), set(&file::SLOTS));
        assert_eq!(steps("text-size"), set(&file::TEXT_STEPS));
        assert_eq!(steps("duration"), set(&file::DURATIONS));
        assert_eq!(steps("ease"), set(&file::EASES));
        assert_eq!(
            keys(&schema["properties"]["radius"]["anyOf"][1]),
            set(&file::RADIUS_STEPS)
        );
        // How a color is written: a ground, a line and a text name their look.
        for (name, kind) in file::COLORS {
            let how = &schema["properties"]["colors"]["properties"][name]["allOf"][0]["$ref"];
            let one = how == "#/definitions/one";
            let named = matches!(kind, file::Kind::Ground | file::Kind::Ink);
            assert!(how.is_null() || one != named, "{name}: {how}");
        }
    }
}

#[test]
fn the_host_theme_is_the_named_file_or_the_only_one() {
    let dir = scratch();
    assert!(host_theme(dir.path(), None).unwrap().is_none());
    let themes = dir.path().join(HOST_THEMES_DIR);
    write(
        &themes.join("ocean.json"),
        r##"{ "colors": { "shell": { "light": "#edeff7" } } }"##,
    );
    // What others start from is no theme to choose.
    write(&themes.join("shared/brand.json"), "{}");
    let ocean = host_theme(dir.path(), None).unwrap().unwrap();
    assert_eq!(ocean.name, "ocean");
    assert_eq!(ocean.appearance.light["shell"], hex("#edeff7"));
    write(&themes.join("forest.json"), "{}");
    let error = host_theme(dir.path(), None).unwrap_err().to_string();
    assert!(error.contains("forest, ocean"), "{error}");
    let forest = host_theme(dir.path(), Some("forest")).unwrap().unwrap();
    assert_eq!(forest.name, "forest");
    let error = host_theme(dir.path(), Some("sky")).unwrap_err().to_string();
    assert!(error.contains("themes/ holds forest, ocean"), "{error}");
    write(&themes.join("Deep Sea.json"), "{}");
    let error = host_theme(dir.path(), Some("ocean"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("lowercase words with dashes"), "{error}");
}

#[test]
fn pages_keep_the_classes_of_the_last_theme_that_passed() {
    let dir = scratch();
    let (theme, output) = (dir.path().join(THEME_PATH), dir.path().join("dist"));
    assert_eq!(project_looks(dir.path(), &output), Value::Null);
    write(
        &theme,
        r##"{ "colors": { "route": { "light": "#0f766e", "use": "graphic" } } }"##,
    );
    let pack = load_lxapp(Some(&theme)).unwrap();
    write(
        &output.join(THEME_PATH),
        &serde_json::to_string(&pack).unwrap(),
    );
    let good = project_looks(dir.path(), &output);
    assert_eq!(good["light"]["app.route"], "#0f766e");
    write(&theme, "{");
    assert_eq!(project_looks(dir.path(), &output), good);
}

#[test]
fn checking_an_lxapp_needs_no_theme_but_an_explicit_file_must_exist() {
    let dir = scratch();
    let root = dir.path();
    let app = root.join("home");
    write(&app.join("lxapp.json"), r#"{"appId":"home"}"#);
    check(&app, None).unwrap();
    assert!(check(&app, Some(app.join(THEME_PATH))).is_err());
    let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "home");
    config.save(root).unwrap();
    check(root, None).unwrap();
    config.theme = Some(serde_yaml_ng::from_str("ocean").unwrap());
    config.save(root).unwrap();
    assert!(check(root, None).is_err());
    write(&root.join("themes/ocean.json"), "{}");
    check(&app, None).unwrap();
}

#[test]
fn each_bundled_lxapp_replacing_the_selected_theme_gets_one_note() {
    let dir = scratch();
    let root = dir.path();
    let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "lxapp");
    let notes = |config: &LingXiaConfig, session: Option<&Path>| {
        replacement_notes(root, config, session)
            .into_iter()
            .map(|line| short(&line, root))
            .collect::<Vec<_>>()
    };
    write(&root.join("lxapp/lxapp.json"), r#"{"appId":"lxapp"}"#);
    let own = root.join("lxapp/theme.json");
    write(&own, "{}");
    assert!(notes(&config, None).is_empty());
    assert!(notes(&config, Some(&own)).is_empty());
    fs::remove_file(&own).unwrap();
    write(&root.join("themes/brand.json"), "{}");
    assert!(notes(&config, None).is_empty());
    write(&own, "{}");
    let line = "note: lxapp/theme.json replaces themes/brand.json on this lxapp's pages; delete it to follow the app";
    assert_eq!(notes(&config, None), [line]);
    config.save(root).unwrap();
    check(root, None).unwrap();

    let other = root.join("themes/other.json");
    write(&other, "{}");
    assert!(notes(&config, None).is_empty());
    config.theme = Some(serde_yaml_ng::from_str("brand").unwrap());
    let bundles = &mut config.resources.as_mut().unwrap().bundles;
    let mut second = bundles[0].clone();
    second.app_id = "second".into();
    second.path = Some("apps/second".into());
    bundles.push(second.clone());
    second.path = Some("./apps/second".into());
    bundles.push(second);
    write(
        &root.join("apps/second/lxapp.json"),
        r#"{"appId":"second"}"#,
    );
    write(&root.join("apps/second/theme.json"), "{}");
    write(&root.join("unbundled/theme.json"), "{}");
    let expected = [line.to_owned(), line.replace("lxapp/", "apps/second/")];
    assert_eq!(notes(&config, None), expected);
    assert_eq!(
        notes(&config, Some(&other)),
        expected.map(|line| line.replace("brand", "other"))
    );
}

#[test]
fn a_check_without_a_file_checks_every_theme_the_project_ships() {
    let dir = scratch();
    let root = dir.path();
    let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "home");
    let bundles = &mut config.resources.as_mut().unwrap().bundles;
    let mut guest = bundles[0].clone();
    guest.app_id = "guest".into();
    guest.path = Some("apps/guest".into());
    bundles.push(guest);
    config.theme = Some(serde_yaml_ng::from_str("ocean").unwrap());
    config.save(root).unwrap();
    for (dir, id) in [("home", "home"), ("apps/guest", "guest")] {
        write(
            &root.join(dir).join("lxapp.json"),
            &format!(r#"{{"appId":"{id}"}}"#),
        );
    }
    write(&root.join("lxapp/theme.json"), "{");
    write(&root.join("themes/shared/base.json"), "{");
    write(&root.join("themes/ocean.json"), "{}");
    check(root, None).unwrap();
    let files = [
        "home/theme.json",
        "apps/guest/theme.json",
        "themes/sand.json",
    ];
    for file in files {
        write(&root.join(file), "{");
    }
    let error = check(root, None).unwrap_err().to_string();
    for file in files {
        assert!(error.contains(file), "{error}");
        write(&root.join(file), "{}");
    }
    check(root, None).unwrap();
}

/// The form that travels, byte for byte; `LINGXIA_BLESS=1` writes it anew.
#[test]
fn the_warm_theme_ships_as_recorded() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pack = load_lxapp(Some(&root.join("packages/liuli/themes/warm.json"))).unwrap();
    let text = serde_json::to_string_pretty(&pack).unwrap() + "\n";
    let recorded = root.join("crates/lingxia-theme/packs/warm.shipped.json");
    if std::env::var_os("LINGXIA_BLESS").is_some() {
        fs::write(&recorded, &text).unwrap();
    }
    let recorded = fs::read_to_string(recorded).unwrap().replace("\r\n", "\n");
    assert_eq!(recorded, text);
}

#[test]
fn every_theme_of_the_repository_passes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in [
        "examples/lingxia-game/theme.json",
        "examples/lingxia-showcase/conformance/theme.json",
        "packages/liuli/gallery/theme.json",
        "packages/liuli/themes/warm.json",
    ] {
        load_lxapp(Some(&root.join(file))).unwrap();
    }
    load(Some(
        &root.join("examples/lingxia-showcase/themes/showcase.json"),
    ))
    .unwrap();
}

/// Each `json` block of the documents is a theme, or a part of one shown with its braces; one is
/// of a template.
#[test]
fn every_example_of_the_documents_passes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut seen = 0;
    for doc in [
        "docs/view/guide/theme.md",
        "docs/view/guide/glass.md",
        "docs/skill/lxapp/view/theme.md",
    ] {
        let text = fs::read_to_string(root.join(doc))
            .unwrap()
            .replace("\r\n", "\n");
        for example in text.split("```json\n").skip(1) {
            let example = example.split("```").next().unwrap();
            if example.contains("\"host\"") {
                continue;
            }
            let dir = scratch();
            write(&dir.path().join("lxapp.json"), r#"{ "appId": "app" }"#);
            write(
                &dir.path().join("shared/brand.json"),
                r##"{ "accent": "#2563eb" }"##,
            );
            let host = example.contains("\"shell\"");
            let folder = if host { "themes" } else { "app" };
            let file = dir.path().join(folder).join("theme.json");
            write(&file, example);
            let named = |end: &'static str| {
                let names = example.split('"').filter(move |text| text.ends_with(end));
                names.map(|name| file.with_file_name(name))
            };
            for path in named(".ttf") {
                let name = path.file_stem().unwrap().to_string_lossy();
                let weight = match name.rsplit('-').next() {
                    Some("medium") => 500,
                    Some("bold") => 700,
                    _ => 400,
                };
                let font = TestFont::new("Brand", "Hamburg0123456789", 600);
                write_bytes(&path, font.weight(weight).bytes());
            }
            for path in named(".otf") {
                write_bytes(&path, TestFont::new("Chinese", "們们的", 1000).bytes());
            }
            let made = if host {
                load(Some(&file))
            } else {
                load_lxapp(Some(&file))
            };
            if let Err(error) = made {
                panic!("{doc}:\n{example}\n{error}");
            }
            let owner = if host { Owner::Host } else { Owner::Lxapp };
            let warnings = read(&file, owner).warnings(owner);
            assert_eq!(warnings, Vec::<String>::new(), "{doc}:\n{example}");
            seen += 1;
        }
    }
    assert!(seen >= 13, "{seen} examples");
}

#[test]
fn an_app_finds_its_theme_where_it_is_written() {
    let dir = scratch();
    let root = dir.path();
    let at = |path: &str| elsewhere(&root.join(path), root);
    assert_eq!(at("ocean"), None, "no app here");
    write(&root.join("lingxia.yaml"), "app: {}\n");
    for (written, instead) in [
        ("ocean", "themes/ocean.json"),
        ("theme.json", "themes/theme.json"),
        ("themes/Deep Sea.json", "themes/deep-sea.json"),
        ("themes/shared/Brand.json", "themes/shared/brand.json"),
    ] {
        assert_eq!(at(written).as_deref(), Some(instead));
    }
    for right in ["themes/ocean.json", "themes/shared/brand.json"] {
        assert_eq!(at(right), None);
    }
    write(&root.join("lxapp/lxapp.json"), "{}");
    assert_eq!(at("lxapp/theme.json"), None);
}

#[test]
fn a_new_color_in_one_look_makes_what_follows_it_again_there() {
    let brand = r##"{ "accent": "#ff6a00", "colors": {
        "accent-solid": "#ff6a00", "focus": "#ff6a00", "danger": "#be2440", "danger-solid": "#be2440" } }"##;
    let hue = |pack: &Pack, role: Role| {
        [Appearance::Light, Appearance::Dark].map(|at| look(pack, at).color(role))
    };
    let (_dir, theme) = brand_and_app(
        brand,
        r##"{ "extends": "../shared/brand.json", "accent": { "dark": "#2dd4bf" },
            "colors": { "danger": { "dark": "#f0abfc" } } }"##,
    );
    let pack = load_lxapp(Some(&theme)).unwrap();
    for role in [Role::AccentSolid, Role::Focus] {
        let [light, dark] = hue(&pack, role);
        assert!(apart(light, hex("#ff6a00")) < 15.0, "{}", light.hex());
        assert!(apart(dark, hex("#2dd4bf")) < 15.0, "{}", dark.hex());
    }
    let [light, dark] = hue(&pack, Role::DangerSolid);
    assert_eq!(light, hex("#be2440"));
    assert!(apart(dark, hex("#f0abfc")) < 20.0, "{}", dark.hex());

    // Written anew beside the accent, it is what it says.
    write(
        &theme,
        r##"{ "extends": "../shared/brand.json", "accent": { "dark": "#2dd4bf" },
            "colors": { "accent-solid": { "dark": "#0d6e64" } } }"##,
    );
    let pack = load_lxapp(Some(&theme)).unwrap();
    assert_eq!(both(&pack, Role::AccentSolid), ["#ff6a00", "#0d6e64"]);
}

#[test]
fn hues_written_once_show_on_their_own_tint() {
    for hues in [
        r##"["#2563eb", "#c2410c", "#0f766e"]"##,
        r##"["#e11d48", "#7c3aed", "#ca8a04", "#0891b2"]"##,
        r##"["#111827", "#6b7280"]"##,
        r##"{ "light": ["#2563eb", "#c2410c", "#0f766e", "#7e22ce"] }"##,
    ] {
        lxapp(&format!(r#"{{ "colors": {{ "hue": {hues} }} }}"#)).unwrap();
    }
}

#[test]
fn everyday_text_and_grounds_pass() {
    for colors in [
        r##""text": { "light": "#333333" }"##,
        r##""text": { "light": "#374151" }"##,
        r##""text": { "dark": "#d1d5db" }"##,
        r##""surface": { "dark": "#1f2937" }"##,
        r##""surface": { "dark": "#27272a" }"##,
    ] {
        lxapp(&format!(r#"{{ "colors": {{ {colors} }} }}"#)).unwrap();
    }
    for accent in ["#2563eb", "#ff6a00", "#0f766e", "#e11d48"] {
        lxapp(&format!(
            r##"{{ "accent": "{accent}", "colors": {{
                "canvas": {{ "dark": "#111827" }}, "surface": {{ "dark": "#1f2937" }} }} }}"##
        ))
        .unwrap();
    }
    let error = lxapp(r##"{ "colors": { "text": { "light": "#6b7280" } } }"##).unwrap_err();
    assert!(error.starts_with("theme.json:1: text is "), "{error}");
    assert!(error.contains("; #"), "{error}");
}

/// Usual grounds, each written alone; the first of each line is its name and look.
const USUAL_GROUNDS: [(&str, &str, &[&str]); 7] = [
    (
        "surface",
        "light",
        &[
            "#fafafa", "#f8fafc", "#f5f5f5", "#f3f4f6", "#fffbeb", "#fdf6e3", "#fef7ff", "#faf5ff",
            "#f0fdf4", "#eff6ff",
        ],
    ),
    (
        "canvas",
        "light",
        &[
            "#f3f4f6", "#e5e7eb", "#f2f2f7", "#eee8d5", "#ece6f0", "#e2e8f0",
        ],
    ),
    ("surface-raised", "light", &["#f5f5f5", "#ece6f0"]),
    ("surface-sunken", "light", &["#e5e7eb", "#e2e8f0"]),
    (
        "surface",
        "dark",
        &[
            "#1e1e1e", "#1f2937", "#262626", "#27272a", "#1e293b", "#2d2d2d", "#282c34", "#313244",
            "#3b4252",
        ],
    ),
    (
        "canvas",
        "dark",
        &["#1e1e1e", "#1f2937", "#282a36", "#2e3440", "#1e1e2e"],
    ),
    (
        "surface-raised",
        "dark",
        &["#303030", "#313244", "#374151", "#3f3f46"],
    ),
];

#[test]
fn a_usual_ground_alone_is_a_theme_and_the_rest_gives_way_to_it() {
    let default = lxapp("{}").unwrap();
    let mut tried = 0;
    for (name, at, grounds) in USUAL_GROUNDS {
        for ground in grounds {
            let text = format!(
                r##"{{ "accent": "#2563eb", "colors": {{ "{name}": {{ "{at}": "{ground}" }} }} }}"##
            );
            let pack = lxapp(&text).unwrap_or_else(|error| panic!("{text}\n{error}"));
            tried += 1;
            assert!(warned(&text).is_empty(), "{text}\n{:?}", warned(&text));
            assert_eq!(lingxia_theme::check_high_contrast(&pack), vec![], "{text}");
            let (appearance, sign) = match at {
                "light" => (Appearance::Light, -1.0),
                _ => (Appearance::Dark, 1.0),
            };
            let theme = look(&pack, appearance);
            let role = Role::from_name(name).unwrap();
            assert_eq!(theme.color(role), hex(ground), "used as written");
            // The three texts stay three, each in the hue it had.
            let texts = [Role::Text, Role::TextMuted, Role::TextFaint];
            let was = look(&default, appearance);
            let [text, muted, faint] = texts.map(|role| theme.color(role).oklch().l * sign);
            assert!(
                text - muted > 0.05 && muted - faint > 0.05,
                "{text} {muted} {faint}"
            );
            for role in texts {
                let hue = apart(theme.color(role), was.color(role));
                assert!(hue < 6.0, "{} turned by {hue} in {ground}", role.name());
            }
            // A card lies over its page, a field in it, and a line is seen from its strong side.
            let l = |role: Role| theme.color(role).oklch().l;
            assert!(
                (l(Role::Line) - l(Role::Surface)) * sign > 0.0,
                "{name} {ground}"
            );
            assert!(l(Role::Surface) > l(Role::SurfaceSunken), "{name} {ground}");
            assert!(
                l(Role::SurfaceOverlay) > l(Role::SurfaceRaised) - 0.002,
                "{name} {ground}"
            );
            // A field and a line belong to the surface they are on, so they have its tint.
            let tint = theme.color(Role::Surface);
            if name == "surface" && tint.oklch().c > 0.01 {
                for role in [Role::SurfaceSunken, Role::Line, Role::LineStrong] {
                    let turned = apart(theme.color(role), tint);
                    assert!(
                        turned < 12.0,
                        "{} on {ground} turned by {turned}",
                        role.name()
                    );
                }
            }
            assert!(l(Role::Surface) > l(Role::Canvas), "{name} {ground}");
        }
    }
    assert_eq!(tried, 38);
}

#[test]
fn what_nobody_wrote_gives_way_to_a_written_text_or_line() {
    for (name, at, color, ground) in [
        ("text-muted", "light", "#6b7280", Role::SurfaceSunken),
        ("line", "light", "#e5e7eb", Role::SurfaceSunken),
        ("text-muted", "dark", "#8b8b8b", Role::SurfaceRaised),
    ] {
        let pack = lxapp(&format!(
            r#"{{ "colors": {{ "{name}": {{ "{at}": "{color}" }} }} }}"#
        ))
        .unwrap();
        let dark = usize::from(at == "dark");
        assert_eq!(both(&pack, Role::from_name(name).unwrap())[dark], color);
        let default = lxapp("{}").unwrap();
        assert_ne!(both(&pack, ground)[dark], both(&default, ground)[dark]);
    }
    // Two written colors that do not go together are their author's.
    let error = lxapp(
        r##"{ "colors": { "text-faint": { "light": "#8a93a3" }, "surface": { "light": "#f5f5f5" } } }"##,
    )
    .unwrap_err();
    assert!(
        error.starts_with("theme.json:1: text-faint is 2.8"),
        "{error}"
    );
}

#[test]
fn a_check_says_which_of_its_colors_moved_and_what_for() {
    let said = |text: &str| {
        let dir = scratch();
        let file = dir.path().join(THEME_PATH);
        write(&file, text);
        let reading = read(&file, Owner::Lxapp);
        let pack = reading.pack.as_ref().unwrap();
        (
            build::fates(&reading, Owner::Lxapp),
            [Role::Canvas, Role::SurfaceSunken, Role::TextFaint]
                .map(|role| both(pack, role)[0].clone()),
        )
    };
    let (fates, [canvas, _, faint]) =
        said(r##"{ "colors": { "surface": { "light": "#f5f5f5" } } }"##);
    for line in [
        format!("canvas: {canvas} in light (a step below your surface)"),
        format!("text-faint: {faint} in light (darker, to read on your surface)"),
    ] {
        assert!(fates.contains(&line), "{fates:?}");
    }
    // Only what moved.
    for name in ["surface", "surface-raised", "text", "text-muted", "danger"] {
        assert!(
            !fates
                .iter()
                .any(|line| line.starts_with(&format!("{name}:"))),
            "{fates:?}"
        );
    }
    let (fates, [_, sunken, _]) =
        said(r##"{ "colors": { "text-muted": { "light": "#6b7280" } } }"##);
    let line =
        format!("surface-sunken: {sunken} in light (lighter, so that your text-muted reads)");
    assert!(fates.contains(&line), "{fates:?}");
    let (fates, _) = said(r##"{ "accent": { "light": "#1d4ed8", "dark": "#8ab4ff" } }"##);
    assert_eq!(
        fates,
        ["buttons: as written in light, #3267f3 in dark (darker), with white text"]
    );
    // A state written once has its own line, whatever the ground asks of it.
    let (fates, _) =
        said(r##"{ "colors": { "surface": { "dark": "#3b4252" }, "danger": "#be2440" } }"##);
    let about = fates.iter().filter(|line| line.starts_with("danger"));
    assert_eq!(about.count(), 1, "{fates:?}");
}

/// LingXia's own colors that an author may choose, in one look.
fn chosen(pack: &Pack, at: Appearance) -> Vec<Rgba> {
    let theme = look(pack, at);
    file::COLORS[..12]
        .iter()
        .map(|(name, _)| theme.color(Role::from_name(name).unwrap()))
        .collect()
}

#[test]
fn an_accent_moves_no_ground_and_a_ground_moves_nothing_in_the_other_look() {
    let default = lxapp("{}").unwrap();
    let was = [Appearance::Light, Appearance::Dark].map(|at| chosen(&default, at));
    for accent in [
        "#2563eb", "#ff6a00", "#fde047", "#111827", "#e11d48", "#0f766e",
    ] {
        let pack = lxapp(&format!(r#"{{ "accent": "{accent}" }}"#)).unwrap();
        assert_eq!(
            [
                chosen(&pack, Appearance::Light),
                chosen(&pack, Appearance::Dark)
            ],
            was
        );
    }
    // One that is named for a look and misses there is told so, on the ground as it was.
    let error = lxapp(r##"{ "accent": { "dark": "#2563eb" } }"##).unwrap_err();
    assert!(error.starts_with("theme.json:1: accent is "), "{error}");
    let one = r##" is the nearest that reads, or write "accent": "#2563eb" without a look and LingXia fits it"##;
    assert!(error.ends_with(one), "{error}");
    for (name, at, grounds) in USUAL_GROUNDS {
        let (other, slot) = if at == "light" {
            (Appearance::Dark, 1)
        } else {
            (Appearance::Light, 0)
        };
        for ground in grounds {
            let pack = lxapp(&format!(
                r#"{{ "colors": {{ "{name}": {{ "{at}": "{ground}" }} }} }}"#
            ))
            .unwrap();
            assert_eq!(chosen(&pack, other), was[slot], "{name} {ground}");
        }
    }
}

#[test]
fn a_tag_with_its_own_text_passes_and_keeps_its_hue_in_high_contrast() {
    let tags = [
        ["#fee2e2", "#b91c1c", "#450a0a", "#fca5a5"],
        ["#dcfce7", "#15803d", "#052e16", "#86efac"],
        ["#dbeafe", "#1d4ed8", "#172554", "#93c5fd"],
        ["#ede9fe", "#6d28d9", "#2e1065", "#c4b5fd"],
        ["#fef3c7", "#92400e", "#451a03", "#fcd34d"],
        ["#fce7f3", "#be185d", "#500724", "#f9a8d4"],
        ["#ccfbf1", "#0f766e", "#042f2e", "#5eead4"],
        ["#f3f4f6", "#4b5563", "#030712", "#9ca3af"],
        ["#ffffff", "#e11d48", "#ffffff", "#e11d48"],
        ["#ffffff", "#c2410c", "#ffffff", "#c2410c"],
    ];
    for [fill, text, dark_fill, dark_text] in tags {
        let pack = lxapp(&format!(
            r##"{{ "accent": "#2563eb", "colors": {{
                "tag": {{ "light": "{fill}", "dark": "{dark_fill}", "use": "fill" }},
                "on-tag": {{ "light": "{text}", "dark": "{dark_text}" }} }} }}"##
        ))
        .unwrap();
        assert_eq!(lingxia_theme::check_high_contrast(&pack), vec![], "{fill}");
        let light = look(&pack, Appearance::Light);
        assert_eq!(
            [light.app["tag"], light.app["on-tag"]],
            [hex(fill), hex(text)]
        );
        let strong = Prefs {
            high_contrast: true,
            ..Prefs::default()
        };
        let strong = lingxia_theme::resolve(&pack, &strong).unwrap();
        let turned = apart(strong.app["on-tag"], hex(text));
        assert!(
            turned < 12.0,
            "{text} became {}",
            strong.app["on-tag"].hex()
        );
    }
}

#[test]
fn an_own_color_no_high_contrast_reaches_is_a_note_and_never_an_error() {
    let dir = scratch();
    let file = dir.path().join(THEME_PATH);
    write(
        &file,
        r##"{ "colors": { "route": { "light": "#7a7a7a", "dark": "#8a8a8a",
            "use": "graphic", "on": ["canvas", "media-canvas"] } } }"##,
    );
    let reading = read(&file, Owner::Lxapp);
    assert_eq!(reading.faults(), Vec::<String>::new());
    let missed = lingxia_theme::check_high_contrast(reading.pack.as_ref().unwrap());
    let said = build::missed_by_lingxia(&reading.theme, &missed[0]);
    assert!(
        said.starts_with("in high contrast, which LingXia makes, route on "),
        "{said}"
    );
    assert!(
        said.ends_with("Your theme is fine, there is nothing to change."),
        "{said}"
    );
}

#[test]
fn a_color_on_a_page_is_held_to_the_page_shown_as_a_sheet() {
    let pack = lxapp(
        r##"{ "colors": { "route": { "light": "#0f766e", "use": "graphic", "on": ["surface"] },
            "field": { "light": "#0f766e", "use": "graphic", "on": ["surface-sunken"] } } }"##,
    )
    .unwrap();
    assert_eq!(pack.colors["route"].on, ["surface", "surface-overlay"]);
    assert_eq!(pack.colors["field"].on, ["surface-sunken"]);
    // A written one that shows on the page alone brings the computed overlay to it.
    let raised = r##""surface-raised": { "dark": "#33394a" }"##;
    let pack = lxapp(&format!(
        r##"{{ "colors": {{ {raised}, "route": {{ "dark": "#767d8c", "use": "graphic" }} }} }}"##
    ))
    .unwrap();
    let dark = look(&pack, Appearance::Dark);
    assert_eq!(dark.app["route"], hex("#767d8c"));
    assert!(contrast(dark.app["route"], dark.color(Role::SurfaceOverlay)) >= 3.0);
}

#[test]
fn a_file_that_is_not_utf_8_says_how_to_save_it() {
    let dir = scratch();
    let file = dir.path().join(THEME_PATH);
    let wide: Vec<u8> = "\u{feff}{}"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&file, wide).unwrap();
    let faults = read(&file, Owner::Lxapp).faults();
    assert_eq!(faults.len(), 1);
    assert!(faults[0].ends_with("save the file as UTF-8"), "{faults:?}");
}

#[test]
fn a_ratio_is_said_as_people_write_it() {
    let error = lxapp(r##"{ "colors": { "line": { "light": "#fafafa" } } }"##).unwrap_err();
    let (before, after) = error.split_once("; ").unwrap();
    assert!(
        before.starts_with("theme.json:1: line is 1.0")
            && before.contains(" in light and needs 1."),
        "{error}"
    );
    assert!(
        before.ends_with("1.2:1") || before.ends_with("1.1:1"),
        "{error}"
    );
    assert!(after.ends_with(" is the nearest that shows"), "{error}");
}

#[test]
fn a_color_of_a_list_is_named_by_its_place_on_its_own_line() {
    let error =
        lxapp("{ \"colors\": { \"chart\": { \"light\": [\n \"#1d4ed8\",\n \"#fde68a\"\n] } } }")
            .unwrap_err();
    assert!(
        error.starts_with("theme.json:3: the second color of chart is 1."),
        "{error}"
    );
    let near = &error[error.find("; #").unwrap() + 2..][..7];
    lxapp(&format!(
        r##"{{ "colors": {{ "chart": {{ "light": ["#1d4ed8", "{near}"] }} }} }}"##
    ))
    .unwrap();
}

#[test]
fn a_color_without_a_way_out_names_the_one_that_makes_room() {
    let theme = |raised: &str| {
        format!(
            r##"{{ "accent": "#2563eb", "colors": {{ "surface-raised": {{ "dark": "{raised}" }}, "text": {{ "dark": "#ffffff" }}, "text-muted": {{ "dark": "#ffffff" }} }} }}"##
        )
    };
    let error = lxapp(&theme("#7a7a7a")).unwrap_err();
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(
        error.starts_with("theme.json:1: surface-raised is #7a7a7a in dark"),
        "{error}"
    );
    lxapp(&theme(&error[error.find("; #").unwrap() + 2..][..7])).unwrap();
    // A canvas that nothing fits is blamed itself, not what LingXia tried to fit to it.
    let error = lxapp(
        "{ \"accent\": \"#2563eb\",\n\"colors\": { \"canvas\": { \"dark\": \"#ffffff\" } } }",
    )
    .unwrap_err();
    assert!(
        error
            .lines()
            .all(|line| line.starts_with("theme.json:2: canvas is #ffffff in dark")),
        "{error}"
    );
}

#[test]
fn too_many_colors_of_ones_own_are_said_once() {
    let own: Vec<String> = (1..=33)
        .map(|at| format!(r##""band-{at}": {{ "light": "#1d4ed8", "use": "fill" }}"##))
        .collect();
    let error = lxapp(&format!(r#"{{ "colors": {{ {} }} }}"#, own.join(","))).unwrap_err();
    assert_eq!(error.lines().count(), 1, "{error}");
}

#[test]
fn a_color_that_lets_its_ground_through_is_taken_as_written() {
    let theme = |light: &str, dark: &str| {
        format!(
            r##"{{ "colors": {{ "route": {{ "light": "{light}", "dark": "{dark}", "use": "graphic" }} }} }}"##
        )
    };
    let pack = lxapp(&theme("#0f766ecc", "#2dd4bfcc")).unwrap();
    assert_eq!(pack.colors["route"].light, hex("#0f766ecc"));
    let error = lxapp(&theme("#0f766ecc", "#0f766ecc")).unwrap_err();
    assert!(error.starts_with("theme.json:1: route is 2."), "{error}");
    let near = &error[error.find("; #").unwrap() + 2..][..9];
    assert!(near.ends_with("cc"), "{error}");
    lxapp(&theme("#0f766ecc", near)).unwrap();
}

fn warned(text: &str) -> Vec<String> {
    let dir = scratch();
    write(&dir.path().join("lxapp.json"), r#"{ "appId": "app" }"#);
    let file = dir.path().join(THEME_PATH);
    write(&file, text);
    let reading = read(&file, Owner::Lxapp);
    assert_eq!(reading.faults(), Vec::<String>::new());
    let warnings = reading.warnings(Owner::Lxapp);
    warnings
        .iter()
        .map(|line| short(line, dir.path()))
        .collect()
}

#[test]
fn a_warning_is_about_a_written_color_and_says_what_settles_it() {
    let white = |canvas: &str| {
        warned(&format!(
            "{{ \"colors\": {{\n\"canvas\": {{ \"light\": \"{canvas}\" }} }} }}"
        ))
    };
    let lines = white("#ffffff");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let said =
        "theme.json:2: canvas is nearly surface in light, so cards show only by their edge; #";
    assert!(lines[0].starts_with(said), "{lines:?}");
    let near = &lines[0][said.len() - 1..][..7];
    assert_eq!(white(near), Vec::<String>::new());

    // Two written colors that look alike; one of LingXia's own is not the author's to answer for.
    let brand = |colors: &str| {
        warned(&format!(
            "{{ \"accent\": \"#c2243f\",\n\"colors\": {{ {colors} }} }}"
        ))
    };
    assert_eq!(brand(""), Vec::<String>::new());
    let lines = brand(r##""danger": { "light": "#be2440" }"##);
    let said = "theme.json:2: danger looks like accent in light; #";
    assert!(lines[0].starts_with(said), "{lines:?}");
    let near = &lines[0][said.len() - 1..][..7];
    let lines = brand(&format!(r#""danger": {{ "light": "{near}" }}"#));
    assert!(
        !lines.iter().any(|line| line.contains(" in light")),
        "{lines:?}"
    );

    // The same color written twice is meant.
    assert_eq!(
        warned(
            r##"{ "colors": { "canvas": { "light": "#ffffff" }, "surface": { "light": "#ffffff" } } }"##
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        warned(r##"{ "accent": "#15803d", "colors": { "success": "#15803d" } }"##),
        Vec::<String>::new()
    );

    // What the check itself told an author to write is not held against it.
    let button = r##"{ "accent": "#ff6a00", "colors": { "accent-solid": "#ff6a00" } }"##;
    assert_eq!(warned(button), Vec::<String>::new());
    let band = r##"{ "colors": { "brand-band": { "light": "#ffe0d2", "use": "fill" } } }"##;
    assert_eq!(warned(band), Vec::<String>::new());
}

#[test]
fn a_note_calls_a_color_of_a_list_by_its_place() {
    let dir = scratch();
    let file = dir.path().join(THEME_PATH);
    write(
        &file,
        r##"{ "colors": { "hue": ["#2563eb", "#c2410c"] } }"##,
    );
    let notes = read(&file, Owner::Lxapp).notes(Owner::Lxapp);
    let expected = "danger and the second color of hue look like one color in light";
    assert!(notes.iter().any(|note| note == expected), "{notes:?}");
}

/// Random numbers that are the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn within(&mut self, low: f64, high: f64) -> f64 {
        low + self.roll() * (high - low)
    }

    fn color(&mut self, l: [f64; 2], chroma: f64) -> Value {
        let color = lingxia_theme::Oklch {
            l: self.within(l[0], l[1]),
            c: self.within(0.0, chroma),
            h: self.within(0.0, 360.0),
        };
        color.rgba(255).hex().into()
    }

    /// A theme such as people write: an accent, and one of the things they change.
    fn theme(&mut self) -> Value {
        const ANY: [f64; 2] = [0.3, 0.85];
        const PALE: [f64; 2] = [0.93, 1.0];
        const DARK: [f64; 2] = [0.1, 0.3];
        let mut theme = serde_json::json!({ "accent": self.color(ANY, 0.25) });
        let mut colors = serde_json::Map::new();
        let kind = (self.roll() * 7.0) as usize;
        match kind {
            0 => {}
            1 => {
                for name in ["canvas", "surface"] {
                    colors.insert(
                        name.into(),
                        serde_json::json!({ "light": self.color(PALE, 0.02), "dark": self.color(DARK, 0.03) }),
                    );
                }
            }
            2 => {
                let text = serde_json::json!({
                    "light": self.color([0.15, 0.45], 0.04), "dark": self.color([0.75, 1.0], 0.02)
                });
                colors.insert("text".into(), text);
            }
            3 => {
                for (name, usage) in [("one", "text"), ("two", "graphic"), ("three", "fill")] {
                    let mut own =
                        serde_json::json!({ "light": self.color(ANY, 0.2), "use": usage });
                    if self.roll() < 0.5 {
                        own["dark"] = self.color(ANY, 0.2);
                    }
                    if usage == "fill" && self.roll() < 0.5 {
                        let pale = self.roll() < 0.5;
                        let (fill, text) = if pale { (PALE, DARK) } else { (DARK, PALE) };
                        own["light"] = self.color(fill, 0.05);
                        let text = [text[0].max(0.15), text[1].max(0.45)];
                        colors.insert(format!("on-own-{name}"), self.color(text, 0.15));
                    }
                    colors.insert(format!("own-{name}"), own);
                }
            }
            4 => {
                let at = (self.roll() * USUAL_GROUNDS.len() as f64) as usize;
                let (name, look, _) = USUAL_GROUNDS[at];
                let l = if look == "light" { PALE } else { DARK };
                colors.insert(
                    name.into(),
                    serde_json::json!({ look: self.color(l, 0.03) }),
                );
            }
            kind => {
                let list: Vec<Value> = (0..4).map(|_| self.color(ANY, 0.2)).collect();
                let name = if kind == 5 { "chart" } else { "hue" };
                colors.insert(name.into(), list.into());
            }
        }
        theme["colors"] = colors.into();
        theme
    }
}

/// Writes about a third of the other colors a file may hold into `theme`.
fn dress(dice: &mut Dice, theme: &mut Value) {
    for (name, kind) in file::COLORS {
        if matches!(name, "shell" | "shadow" | "scrim") || dice.roll() > 0.3 {
            continue;
        }
        let (light, dark) = match kind {
            file::Kind::Ink => ([0.15, 0.5], [0.7, 1.0]),
            _ if name.starts_with("line") => ([0.6, 0.9], [0.3, 0.6]),
            _ => ([0.9, 1.0], [0.1, 0.35]),
        };
        theme["colors"][name] = if kind == file::Kind::One {
            dice.color([0.3, 0.85], 0.2)
        } else {
            serde_json::json!({ "light": dice.color(light, 0.03), "dark": dice.color(dark, 0.03) })
        };
    }
}

/// High contrast is LingXia's work: whatever a theme that passes in light and dark writes, every
/// pair holds there. `LINGXIA_THEMES` sets how many are tried.
#[test]
fn high_contrast_holds_every_pair_of_a_theme_that_passes() {
    let count: usize = std::env::var("LINGXIA_THEMES")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(24);
    let mut dice = Dice(0x0c0a_5e11);
    let (mut proven, mut missed) = (0, Vec::new());
    for _ in 0..count {
        let mut theme = dice.theme();
        dress(&mut dice, &mut theme);
        for _ in 0..4 {
            match lxapp(&theme.to_string()) {
                Ok(pack) => {
                    proven += 1;
                    for problem in lingxia_theme::check_high_contrast(&pack) {
                        missed.push(format!("{problem} in {theme}"));
                    }
                    break;
                }
                Err(error) => {
                    if !error.lines().all(|line| follow(&mut theme, line).is_some()) {
                        break;
                    }
                }
            }
        }
    }
    println!("proven in high contrast: {proven} of {count}");
    assert!(proven * 3 > count, "{proven} of {count} say enough");
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

/// Does in `theme` what `line` says to do.
fn follow(theme: &mut Value, line: &str) -> Option<()> {
    let hex_at = |text: &str| -> Option<String> {
        let at = text.find('#')?;
        let end = text[at + 1..].find(|c: char| !c.is_ascii_hexdigit())?;
        Some(text[at..=at + end].to_owned())
    };
    let (said, advice) = line.split_once(": ")?.1.rsplit_once("; ")?;
    let near = hex_at(advice)?;
    let (name, look) = if let Some(other) = advice.split('"').nth(1) {
        (other.to_owned(), advice.split('"').nth(3)?.to_owned())
    } else {
        let look = if said.contains(" in dark") {
            "dark"
        } else {
            "light"
        };
        (said.split(" is ").next()?.to_owned(), look.to_owned())
    };
    let colors = &mut theme["colors"];
    if let Some((place, list)) = name
        .strip_prefix("the ")
        .and_then(|name| name.split_once(" color of "))
    {
        let place = file::PLACES.iter().position(|known| *known == place)?;
        if colors[list].is_array() {
            let both = colors[list].clone();
            colors[list] = serde_json::json!({ "light": both, "dark": both });
        }
        colors[list][&look][place] = near.into();
    } else if name == "accent" {
        theme["accent"] = near.into();
    } else {
        if !colors[&name].is_object() {
            colors[&name] = serde_json::json!({});
        }
        colors[&name][&look] = near.into();
    }
    Some(())
}

/// Ordinary colors give a theme, or advice that gives one. `LINGXIA_THEMES` sets how many are
/// tried.
#[test]
fn ordinary_colors_pass_or_are_told_what_to_write() {
    let count: usize = std::env::var("LINGXIA_THEMES")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(24);
    let mut dice = Dice(0x5eed_2026);
    let mut rounds = [0; 3];
    for _ in 0..count {
        let first = dice.theme();
        let mut theme = first.clone();
        let mut said = Vec::new();
        for (round, passed) in rounds.iter_mut().enumerate() {
            let error = match lxapp(&theme.to_string()) {
                Ok(pack) => {
                    let strong = lingxia_theme::check_high_contrast(&pack);
                    assert!(strong.is_empty(), "{theme:#}\n{strong:#?}");
                    let dark = look(&pack, Appearance::Dark);
                    let l = |role: Role| dark.color(role).oklch().l;
                    let written = theme["colors"].get("surface-raised").is_some();
                    assert!(
                        written || l(Role::SurfaceRaised) - l(Role::Surface) > 0.015,
                        "{theme:#}"
                    );
                    *passed += 1;
                    break;
                }
                Err(error) => error,
            };
            said.push(error.clone());
            assert!(round < 2, "{first:#}\n{}", said.join("\n\n"));
            for line in error.lines() {
                assert!(follow(&mut theme, line).is_some(), "{first:#}\n{line}");
            }
        }
    }
    println!("passed at once, after one round, after two: {rounds:?}");
}

#[test]
fn a_page_keeps_its_color_beside_a_surface_that_leaves_it_its_step() {
    let pack = lxapp(r##"{ "colors": { "surface": { "dark": "#3b4252" } } }"##).unwrap();
    let ours = lxapp("{}").unwrap();
    let [was, now] = [&ours, &pack].map(|pack| look(pack, Appearance::Dark));
    assert_eq!(now.color(Role::Canvas), was.color(Role::Canvas));
    assert_ne!(
        now.color(Role::SurfaceSunken),
        was.color(Role::SurfaceSunken)
    );
}

#[test]
fn a_color_that_does_not_show_is_told_what_to_write_and_leaves_the_grounds_of_lingxia_alone() {
    let ours = look(&lxapp("{}").unwrap(), Appearance::Dark);
    for colors in [
        r##"{ "danger": { "dark": "#b91c1c" } }"##,
        r##"{ "focus": { "dark": "#1e3a8a" } }"##,
        r##"{ "chart": { "dark": ["#1447e6", "#fbbf24"] } }"##,
        r##"{ "note": { "light": "#00415a", "dark": "#313333", "use": "text" } }"##,
        r##"{ "text-muted": { "dark": "#767676" } }"##,
    ] {
        let mut theme =
            serde_json::json!({ "colors": serde_json::from_str::<Value>(colors).unwrap() });
        let error = lxapp(&theme.to_string()).unwrap_err();
        for line in error.lines() {
            assert!(follow(&mut theme, line).is_some(), "{line}");
        }
        let pack = lxapp(&theme.to_string()).unwrap();
        let pack = look(&pack, Appearance::Dark);
        for ground in [
            Role::Canvas,
            Role::Surface,
            Role::SurfaceRaised,
            Role::SurfaceSunken,
        ] {
            assert_eq!(
                pack.color(ground),
                ours.color(ground),
                "{colors} {}",
                ground.name()
            );
        }
    }
    // One a little too dim is kept, and the raised card gives way to it.
    lxapp(r##"{ "colors": { "text-muted": { "dark": "#8b8b8b" } } }"##).unwrap();
}
