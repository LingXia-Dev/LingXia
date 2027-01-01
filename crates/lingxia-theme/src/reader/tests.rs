use super::*;
use serde_json::json;

fn accepted(base: &Theme, value: Value) -> (Pack, Check) {
    let (pack, check) = preference(base, "base", &value);
    check.result().unwrap();
    for (look, appearance) in LOOKS.into_iter().zip(build::APPEARANCES) {
        let resolved = crate::resolve(
            &pack,
            &crate::Prefs {
                appearance,
                ..Default::default()
            },
        )
        .unwrap();
        for role in Role::ALL {
            assert_eq!(check.colors[look][role.name()], resolved.color(role).hex());
        }
    }
    (pack, check)
}

fn written(value: Value) -> Theme {
    let root = json::parse(&value.to_string()).unwrap();
    let mut faults = vec![];
    let (theme, _) = file::read_file(&root, Owner::Host, 0, &mut faults);
    assert!(faults.is_empty(), "{faults:?}");
    theme
}

#[test]
fn accents_fit_both_looks_and_high_contrast() {
    let base = Theme::default();
    let (pack, _) = accepted(&base, json!({"accent":"#2563eb"}));
    assert!(crate::check_high_contrast(&pack).is_empty());
    let (_, check) = accepted(
        &base,
        json!({"accent":{"light":"#0b5fff","dark":"#6ea8ff"}}),
    );
    assert_eq!(check.colors["light"]["accent"], "#0b5fff");
    assert_eq!(check.colors["dark"]["accent"], "#6ea8ff");
}

#[test]
fn one_button_color_uses_one_readable_label_across_both_looks() {
    let white = [
        "#ff2366", "#0a84ff", "#fe2c55", "#007aff", "#1677ff", "#ff2442", "#eb2f96", "#b848c4",
        "#ff3b30",
    ];
    let near_black = [
        "#ff6a00", "#1890ff", "#ff5000", "#ffe66d", "#008aff", "#6691c3",
    ];
    for color in white.into_iter().chain(near_black) {
        let (_, check) = accepted(
            &Theme::default(),
            json!({"colors":{"accent-solid":color, "danger-solid":color}}),
        );
        let seed = crate::Rgba::parse(color).unwrap();
        let label = &check.colors["light"]["on-accent-solid"];
        let ink = crate::Rgba::parse(label).unwrap();
        if white.contains(&color) {
            assert_eq!(label, "#ffffff", "{color}");
        } else {
            assert!(ink.luminance() < 0.02, "{color} under {label}");
        }
        for look in LOOKS {
            let colors = &check.colors[look];
            for role in ["accent-solid", "danger-solid"] {
                assert_eq!(
                    &colors[&format!("on-{role}")],
                    label,
                    "{role} {color} {look}"
                );
                for suffix in ["", "-hover", "-pressed"] {
                    let fill = crate::Rgba::parse(&colors[&format!("{role}{suffix}")]).unwrap();
                    assert!(
                        crate::contrast(fill, ink) >= 4.5,
                        "{role}{suffix} {color} {look}"
                    );
                }
                let fill = crate::Rgba::parse(&colors[role]).unwrap();
                if white.contains(&color) {
                    assert!(fill.oklch().l < seed.oklch().l, "{role} {color} {look}");
                } else if look == "dark" || matches!(color, "#ff6a00" | "#ffe66d") {
                    assert_eq!(fill, seed, "{role} {color} {look}");
                } else {
                    assert!(fill.oklch().l > seed.oklch().l, "{role} {color} {look}");
                }
            }
        }
    }
}

#[test]
fn a_named_button_fill_chooses_its_own_label() {
    for role in ["accent-solid", "danger-solid"] {
        let (_, check) = accepted(
            &Theme::default(),
            json!({"colors":{(role):{"light":"#1659cf","dark":"#ff2366"}}}),
        );
        let label = format!("on-{role}");
        assert_eq!(check.colors["light"][role], "#1659cf");
        assert_eq!(check.colors["light"][&label], "#ffffff");
        assert_eq!(check.colors["dark"][role], "#ff2366");
        let ink = crate::Rgba::parse(&check.colors["dark"][&label]).unwrap();
        assert!(ink.luminance() < 0.02);
    }
}

#[test]
fn a_named_button_fill_stays_exact_and_its_suggested_replacement_reads() {
    let base = Theme::default();
    let mut file = json!({"colors":{"accent-solid":{"light":"#b848c4","dark":"#ff6a00"}}});
    let (_, check) = preference(&base, "base", &file);
    assert_eq!(check.colors["light"]["accent-solid"], "#b848c4");
    assert_eq!(check.colors["dark"]["accent-solid"], "#ff6a00");
    assert_eq!(check.problems.len(), 1);
    let issue = &check.problems[0];
    assert_eq!(issue.color, "accent-solid");
    assert_eq!(issue.look, Some("light"));
    assert_eq!(issue.reason, "pressed");
    let suggested = issue.suggested.as_deref().unwrap();
    assert!(issue.message.contains("#b848c4") && issue.message.contains(suggested));
    assert_eq!(issue.message.matches('#').count(), 2);
    file["colors"]["accent-solid"]["light"] = json!(suggested);
    accepted(&base, file);
}

#[test]
fn a_new_accent_replaces_the_written_family_and_keeps_the_rest() {
    let base = written(json!({"accent":"#b6461c","colors":{
        "accent-soft":{"light":"#ffe0d2"}, "on-accent-soft":{"light":"#180805"},
        "shell":{"light":"#f0e8dc"}
    }}));
    let (product, before) = accepted(&base, json!({}));
    let (changed, check) = accepted(&base, json!({"accent":"#0f766e"}));
    let (_, fresh) = accepted(
        &Theme::default(),
        json!({"accent":"#0f766e","colors":{"shell":{"light":"#f0e8dc"}}}),
    );
    for name in ["accent-soft", "on-accent-soft"] {
        assert_ne!(before.colors["light"][name], check.colors["light"][name]);
        assert_eq!(check.colors["light"][name], fresh.colors["light"][name]);
        assert!(!changed.appearance.light.contains_key(name));
    }
    let (dark, _) = accepted(&base, json!({"colors":{"shell":{"dark":"#1e2c43"}}}));
    assert_eq!(
        serde_json::to_vec(&dark.appearance.light).unwrap(),
        serde_json::to_vec(&product.appearance.light).unwrap()
    );
    let other = written(json!({"colors":{"shell":{"light":"#edeff7"}}}));
    let (_, next) = accepted(&other, json!({"accent":"#0f766e"}));
    assert_eq!(next.colors["light"]["shell"], "#edeff7");
}

#[test]
fn unreadable_text_is_named_in_the_refusal() {
    let input = json!({"colors":{"text":{"light":"#eeeeee"}}});
    let (_, check) = preference(&Theme::default(), "base", &input);
    let message = check.result().unwrap_err();
    assert!(
        message.contains("text") && message.contains("light"),
        "{message}"
    );
}

#[test]
fn the_suggested_color_passes() {
    let base = Theme::default();
    for name in ["text-muted", "surface"] {
        let mut input =
            json!({"colors":{(name):{"light":if name == "surface" {"#777777"} else {"#9aa4b2"}}}});
        let (_, check) = preference(&base, "base", &input);
        let problem = &check.problems[0];
        assert_eq!(problem.color, name);
        assert!(matches!(problem.reason, "contrast" | "selection"));
        assert_eq!(problem.look, Some("light"));
        assert!(problem.message.contains(name) && problem.message.contains("light"));
        let suggestion = problem.suggested.as_deref().unwrap();
        assert!(suggestion.starts_with('#'));
        assert!(problem.message.contains(suggestion));
        input["colors"][name]["light"] = json!(suggestion);
        accepted(&base, input);
    }
}

#[test]
fn invalid_fields_keep_their_names() {
    for (input, path) in [
        (json!({"extends":"base.json"}), "extends"),
        (json!({"$schema":""}), "$schema"),
        (json!({"radius":"12px"}), "radius"),
        (json!({"radius":{"lg":-1}}), "radius.lg"),
        (json!({"duration":{"slow":-1}}), "duration.slow"),
        (json!({"text-size":{"base":1e-300}}), "text-size.base"),
        (json!({"spacing":1e-300}), "spacing"),
        (json!({"font":{"sans":"Brand Sans"}}), "font.sans"),
        (json!({"font":{"mono":["./fonts/brand.ttf"]}}), "font.mono"),
    ] {
        let (_, check) = preference(&Theme::default(), "base", &input);
        let issue = json!(&check.problems[0]);
        assert_eq!(issue["reason"], "invalid");
        assert_eq!(issue["setting"], path);
        assert!(issue.get("color").is_none() && issue.get("look").is_none());
    }
    for (input, name) in [
        (json!({"colors":{"canvas":{"dark":"#fffff"}}}), "canvas"),
        (
            json!({"colors":{"chart":{"dark":["red","#12"]}}}),
            "chart-2",
        ),
        (json!({"colors":{"hue":{"dark":["#12"]}}}), "hue-1"),
    ] {
        let (_, check) = preference(&Theme::default(), "base", &input);
        let issue = json!(&check.problems[0]);
        assert_eq!(issue["color"], name);
        assert_eq!(issue["look"], "dark");
        assert!(issue.get("setting").is_none());
        assert!(repair(&Theme::default(), &input, None).unwrap().is_none());
    }
}

#[test]
fn a_preference_hears_once_that_a_font_is_only_the_systems() {
    let only = |what: &str| {
        format!(
            "{what} in a theme preference can only be \"system\"; \
             font files are the product's to choose"
        )
    };
    for font in [
        json!("Brand Sans"),
        json!("./fonts/brand.ttf"),
        json!(["Brand Sans", "./a.woff2"]),
        json!(12),
    ] {
        let (_, check) = preference(&Theme::default(), "base", &json!({"font":{"sans":font}}));
        let said: Vec<_> = check.problems.iter().map(|p| &*p.message).collect();
        assert_eq!(said, [only("font.sans")]);
    }
    let (_, check) = preference(&Theme::default(), "base", &json!({"font":"Brand Sans"}));
    assert_eq!(check.problems.len(), 1);
    assert_eq!(
        check.problems[0].message,
        only("each of sans, serif and mono under font")
    );
    let (_, check) = preference(
        &Theme::default(),
        "base",
        &json!({"font":{"mono":"system"}}),
    );
    check.result().unwrap();
}

#[test]
#[ignore = "measure with --release --ignored --nocapture"]
fn picker_latency() {
    let base = written(json!({"accent":"#b6461c","colors":{"shell":{"light":"#f0e8dc"}}}));
    for (key, repairing) in [
        ("accent", false),
        ("accent", true),
        ("text-muted", false),
        ("text-muted", true),
        ("text", false),
        ("text", true),
    ] {
        let mut costs = Vec::new();
        for step in 0..=64 {
            let input = if key == "accent" {
                json!({"accent":format!("#25{step:02x}eb")})
            } else {
                json!({"colors":{(key):{"light":format!("#9aa4{step:02x}")}}})
            }
            .to_string();
            let start = std::time::Instant::now();
            let value = serde_json::from_str(&input).unwrap();
            if repairing {
                let keep = Keep::read(&json!({"color":key,"look":"light"})).unwrap();
                let choice = repair(&base, &value, Some(&keep)).unwrap();
                std::hint::black_box(serde_json::to_string(&choice).unwrap());
            } else {
                let (_, check) = preference(&base, "base", &value);
                std::hint::black_box(serde_json::to_string(&check).unwrap());
            }
            if step > 0 {
                costs.push(start.elapsed());
            }
        }
        costs.sort();
        eprintln!(
            "{key} repair={repairing} including JSON: median {:?}, p95 {:?}, max {:?}",
            costs[32], costs[60], costs[63]
        );
    }
}

#[test]
fn auto_replaces_inherited_colors_lists_and_labels() {
    let base = written(json!({"accent":"#0f766e","colors":{
        "text":{"light":"#112233","dark":"#eeeeee"},
        "shell":{"light":"#eeeae3","dark":"#18191b"},
        "chart":["#0f766e","#c2410c"], "hue":["#6d28d9"],
        "coral":{"light":"#ff7a59","use":"fill"}, "on-coral":"#180805"
    }}));
    let (pack, check) = accepted(
        &base,
        json!({"accent":"auto","colors":{
            "text":{"dark":"auto"}, "shell":"auto", "chart":"auto",
            "hue":{"light":["auto","#152045"],"dark":"auto"}, "on-coral":"auto"
        }}),
    );
    assert_eq!(pack.accent, crate::default_pack().accent);
    assert_eq!(check.colors["light"]["text"], "#112233");
    assert_ne!(check.colors["dark"]["text"], "#eeeeee");
    assert!(pack.colors["coral"].on_color.is_none());
    for look in [&pack.appearance.light, &pack.appearance.dark] {
        assert!(!look.contains_key("chart-1") && !look.contains_key("hue-1"));
    }
    assert_eq!(check.colors["light"]["hue-2"], "#152045");
    assert!(!pack.appearance.dark.contains_key("hue-2"));
    assert_eq!(check.colors["light"]["coral"], "#ff7a59");
    assert!(check.colors["light"].contains_key("on-coral"));
    for color in [
        json!("auto"),
        json!({"light":"#ff000080","dark":"auto","use":"text"}),
    ] {
        let choice = json!({"colors":{"coral":color}});
        assert!(preference(&base, "base", &choice).1.result().is_err());
        assert!(repair(&base, &choice, None).unwrap().is_none());
    }
}

#[test]
fn wildcard_forgets_the_product_roles_but_keeps_its_accent_and_own_colors() {
    let mut base = product();
    base.take(written(json!({"accent":"#0f766e","spacing":5,"colors":{
        "canvas":{"light":"#f9f1f1","dark":"#151612"},
        "text":{"light":"#123123","dark":"#dedede"},
        "focus":"#003322","shell":{"dark":"#000000"},"shadow":"#010203"
    }})));
    let choice =
        json!({"colors":{"*":"auto","canvas":{"dark":"#000000"},"text":{"light":"#112233"}}});
    let (pack, check) = accepted(&base, choice.clone());
    let mut fresh = product();
    fresh.lists.clear();
    let (_, expected) = accepted(
        &fresh,
        json!({"accent":"#0f766e","spacing":5,"colors":{
            "canvas":{"light":"auto","dark":"#000000"},"text":{"light":"#112233"},
            "surface":"auto","surface-raised":"auto","surface-sunken":"auto",
            "surface-overlay":"auto","shell":"auto"
        }}),
    );
    assert_eq!(check.colors, expected.colors);
    assert_eq!(check.settings, expected.settings);
    assert_eq!(check.changed["light"], ["text"]);
    assert_eq!(check.changed["dark"], ["canvas"]);
    assert_eq!(check.colors["dark"]["on-coral"], "#201008");
    assert_eq!(pack.colors["coral"].light.hex(), "#ff7a59");
    let reset = with_color(&base, choice, "canvas", Some(1), None).unwrap();
    let (_, after) = accepted(&base, reset);
    assert!(after.changed["dark"].is_empty());
    assert_ne!(after.colors["dark"]["canvas"], "#151612");
}

#[test]
fn a_ground_written_beside_the_wildcard_takes_the_others_with_it() {
    let base = Theme::default();
    let lightness = |check: &Check, look: &str, name: &str| {
        crate::Rgba::parse(&check.colors[look][name])
            .unwrap()
            .oklch()
            .l
    };
    for written in [
        json!({"canvas":{"dark":"#26262b"}}),
        json!({"surface":{"light":"#f3eee6"}}),
        json!({"surface-raised":{"dark":"#3d3a37"}}),
    ] {
        let plain = accepted(&base, json!({"accent":"#0f766e","colors":written})).1;
        let mut colors = written.clone();
        colors["*"] = json!("auto");
        let made = accepted(&base, json!({"accent":"#0f766e","colors":colors})).1;
        assert!(made.warnings.is_empty(), "{written}");
        for look in LOOKS {
            if !written.to_string().contains(look) {
                continue;
            }
            for name in ["canvas", "surface", "surface-raised", "surface-overlay"] {
                let (made, plain) = (lightness(&made, look, name), lightness(&plain, look, name));
                assert!(
                    (made - plain).abs() < 0.015,
                    "{written} {look} {name}: {made} {plain}"
                );
            }
        }
    }
}

#[test]
fn one_color_for_both_looks_is_fitted_to_each() {
    let base = Theme::default();
    for (color, paint) in [("accent", "#0f766e"), ("danger", "#c2255a")] {
        for draft in [json!("auto"), json!({(color): "#2563eb"})] {
            let draft = if color == "accent" { draft } else { json!({}) };
            let choice = with_color(&base, draft, color, None, Some(paint)).unwrap();
            let (_, check) = accepted(&base, choice.clone());
            assert_ne!(check.colors["light"][color], check.colors["dark"][color]);
            for look in LOOKS {
                assert_eq!(check.changed[look], [color]);
            }
            let back = with_color(&base, choice, color, None, None).unwrap();
            assert_eq!(back, json!({}));
        }
    }
}

#[test]
fn a_list_that_is_wrong_as_a_whole_is_said_to_have_moved() {
    let base = Theme::default();
    for list in [json!([]), json!(vec!["#0f766e"; 9])] {
        let fixed = repair(&base, &json!({"colors":{"chart":list}}), None)
            .unwrap()
            .unwrap();
        assert_eq!(fixed.moved.len(), 16);
        let last = Moved::Color {
            color: "chart-8".into(),
            look: "dark",
        };
        assert_eq!(fixed.moved.last(), Some(&last));
    }
}

#[test]
fn wildcard_is_not_a_paint_or_a_place_to_edit() {
    let base = Theme::default();
    for wrong in [
        json!("red"),
        json!({"light":"auto"}),
        json!({}),
        Value::Null,
    ] {
        let (_, check) = preference(&base, "base", &json!({"colors":{"*":wrong}}));
        let issue = &check.problems[0];
        assert_eq!(issue.setting, "colors.*");
        assert_eq!(issue.look, None);
        assert!(issue.message.contains(r#""*" takes only "auto""#));
    }
    assert!(with_color(&base, json!({}), "*", None, Some("auto")).is_err());
}

#[test]
fn wildcard_is_the_starting_point_for_list_edits() {
    let base = product();
    let start = json!({"colors":{"*":"auto"}});
    let (_, before) = accepted(&base, start.clone());
    assert!(before.changed.values().all(Vec::is_empty));
    for (name, list) in [("chart-3", "chart"), ("hue-3", "hue")] {
        let draft = with_color(&base, start.clone(), name, Some(0), Some("#345678")).unwrap();
        let (_, sample) = accepted(&base, draft.clone());
        assert_eq!(sample.changed["light"], [name]);
        assert!(sample.changed["dark"].is_empty());
        assert_eq!(
            with_color(&base, draft, name, Some(0), None).unwrap(),
            start
        );
        let single = json!({"colors":{"*":"auto",(list):{"light":["#0f766e"]}}});
        assert_eq!(
            with_color(&base, single, &format!("{list}-1"), Some(0), None).unwrap(),
            start
        );
    }
}

#[test]
fn automatic_grounds_follow_the_accent() {
    let base = Theme::default();
    let (_, defaults) = accepted(&base, json!({}));
    for accent in ["#888888", "#ff0000", "#0000ff", "#00ff00", "#ff00ff"] {
        let (pack, sample) = accepted(
            &base,
            json!({"accent":accent,"colors":{
                "canvas":"auto","surface":"auto","surface-raised":"auto",
                "surface-sunken":"auto","surface-overlay":"auto","shell":"auto"
            }}),
        );
        let (_, all) = accepted(&base, json!({"accent":accent,"colors":{"*":"auto"}}));
        assert_eq!(all.colors, sample.colors);
        assert!(crate::check_high_contrast(&pack).is_empty(), "{accent}");
        for look in LOOKS {
            let tone = |check: &Check, key: &str| {
                crate::Rgba::parse(&check.colors[look][key])
                    .unwrap()
                    .oklch()
            };
            for name in [
                "canvas",
                "surface",
                "surface-raised",
                "surface-sunken",
                "shell",
            ] {
                let made = tone(&sample, name);
                // In dark the grounds are lifted, and the shell stands over the page.
                let (at, lift) = match (look, name) {
                    ("dark", "shell") => (tone(&sample, "canvas").l, super::build::DARK_SHELL),
                    ("dark", _) => (tone(&defaults, name).l, super::build::DARK_LIFT),
                    _ => (tone(&defaults, name).l, 0.0),
                };
                assert!((made.l - at - lift).abs() < 0.012, "{accent} {look} {name}");
                if accent == "#888888" {
                    assert!(made.c < 0.002);
                }
            }
            if accent != "#888888" {
                assert!(tone(&sample, "shell").c > tone(&sample, "canvas").c);
            }
        }
    }
}

#[test]
fn previews_include_complete_file_values_and_nonblocking_advice() {
    let mut base = written(
        json!({"radius":12,"font":{"mono":"system"},"text-size":{"base":"16/24"},
        "duration":{"fast":90},"ease":{"exit":"linear"},"spacing":5,"glass":"solid"}),
    );
    let secret = crate::PackedFont::new(&"1".repeat(64), "ttf").unwrap();
    base.font[0] = Some(crate::Font::Files(vec![file::Source::Packed(secret)]).into());
    let (_, sample) = accepted(
        &base,
        json!({"accent":{"light":"#c93434"},"radius":{"sm":1}}),
    );
    let warning = sample
        .warnings
        .iter()
        .find(|one| one.against == "danger")
        .unwrap();
    assert_eq!(
        (warning.color, warning.look, warning.reason),
        ("accent", "light", "alike")
    );
    let values = sample.settings;
    assert_eq!(values["text-size"]["base"], "16/24");
    assert_eq!(values["text-size"].as_object().unwrap().len(), 8);
    assert_eq!(values["radius"].as_object().unwrap().len(), 6);
    assert_eq!(values["radius"]["lg"].as_f64(), Some(12.0));
    assert_eq!(values["radius"]["sm"].as_f64(), Some(1.0));
    assert_eq!(
        values["font"],
        json!({"sans":"product","serif":"system","mono":"system"})
    );
    assert_eq!(values["duration"]["fast"], 90);
    assert_eq!(values["duration"]["slow"], 300);
    assert_eq!(values["ease"]["exit"], "linear");
    assert_eq!(values["spacing"].as_f64(), Some(5.0));
    assert_eq!(values["glass"], "solid");
}

#[test]
fn keeping_an_ink_moves_the_ground_and_preserves_unrelated_settings() {
    let base = Theme::default();
    let choice = json!({"colors":{"text-muted":{"light":"#737373"},"canvas":{"light":"#e0e0e0"}},
        "spacing":5,"glass":"solid"});
    let (_, check) = preference(&base, "base", &choice);
    assert!(
        check
            .problems
            .iter()
            .any(|one| one.color == "text-muted" && one.against.as_deref() == Some("canvas"))
    );
    let keep = Keep::read(&json!({"color":"text-muted","look":"light"})).unwrap();
    let repaired = repair(&base, &choice, Some(&keep)).unwrap().unwrap();
    assert_eq!(
        json!(repaired.moved[0]),
        json!({"color":"canvas","look":"light"})
    );
    let repaired = repaired.theme;
    assert_eq!(repaired["spacing"], 5);
    assert_eq!(repaired["glass"], "solid");
    let (_, sample) = accepted(&base, repaired);
    assert_eq!(sample.colors["light"]["text-muted"], "#737373");
    assert_ne!(sample.colors["light"]["canvas"], "#e0e0e0");
    let bad = json!({"accent":"#12"});
    assert!(repair(&base, &bad, None).unwrap().is_none());
}

// Probe each place independently, including product paints copied into a replacement list.
fn assert_moved(base: &Theme, input: &Value, result: &Repair) {
    fn paint<'a>(file: &'a Value, name: &str, look: &str) -> Option<&'a Value> {
        let list = build::place_in(name);
        let entry = if name == "accent" {
            file.get(name)?
        } else {
            file["colors"].get(list.map_or(name, |(key, _)| key))?
        };
        let one = if entry.is_object() {
            entry.get(look)?
        } else {
            entry
        };
        match list {
            Some((_, index)) if one != "auto" => one.get(index),
            _ => Some(one),
        }
    }

    let first = [
        "canvas",
        "surface",
        "surface-raised",
        "surface-sunken",
        "surface-overlay",
        "shell",
        "text",
        "text-muted",
        "text-faint",
        "accent",
    ];
    let mut rest: Vec<_> = Role::ALL
        .into_iter()
        .map(Role::name)
        .chain(["trend-up", "coral", "on-coral"])
        .filter(|name| !first.contains(name))
        .collect();
    rest.sort_unstable();
    let before = preference(base, "base", input).1.colors;
    let after = preference(base, "base", &result.theme).1.colors;
    let mut expected = Vec::new();
    for color in first.into_iter().chain(rest) {
        for look in LOOKS {
            let now = paint(&result.theme, color, look);
            let same = now.is_some() && before[look].get(color) == after[look].get(color);
            if paint(input, color, look) != now && !same {
                expected.push(Moved::Color {
                    color: color.to_owned(),
                    look,
                });
            }
        }
    }
    for path in ["duration.fast", "duration.slow", "radius"] {
        let pointer = format!("/{}", path.replace('.', "/"));
        if input.pointer(&pointer) != result.theme.pointer(&pointer) {
            expected.push(Moved::Setting {
                setting: path.to_owned(),
            });
        }
    }
    assert_eq!(result.moved, expected, "{input} -> {}", result.theme);
}

#[test]
fn moves_name_the_ground_then_text_then_accent_then_other_colors() {
    let value = json!({"accent":{"dark":"#ffffff00"},"colors":{
        "*":"auto","canvas":{"light":"#ffffff00"},"text":{"light":"#eeeeee"},
        "danger":{"light":"#ffffff00"}
    }});
    let result = repair(&Theme::default(), &value, None).unwrap().unwrap();
    assert_moved(&Theme::default(), &value, &result);
    assert_eq!(
        json!(result.moved),
        json!([
            {"color":"canvas","look":"light"}, {"color":"text","look":"light"},
            {"color":"accent","look":"dark"}, {"color":"danger","look":"light"}
        ])
    );
}

#[test]
fn repaired_themes_pass_in_both_looks() {
    let bases = [
        Theme::default(),
        product(),
        written(json!({"accent":"#0f766e","colors":{"shell":{"light":"#edeff7"}}})),
    ];
    let mut seed = 42_u32;
    let mut color = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        format!("#{:06x}", seed >> 8)
    };
    for index in 0..128 {
        let base = &bases[index % bases.len()];
        let key = [
            "text-muted",
            "line-strong",
            "accent-soft",
            "text-faint",
            "text",
            "focus",
            "danger",
            "shell",
        ][index % 8];
        let mut input = json!({"accent":color(),"colors":{(key):{"light":color(),"dark":color()}},
            "radius":index%25, "duration":{"fast":index}});
        if index % 4 == 0 {
            input["colors"]["*"] = json!("auto");
        }
        if index % 5 == 0 {
            input["duration"]["slow"] = json!(-1);
        }
        let (_, check) = preference(base, "base", &input);
        let keep = Keep::read(&json!({"color":key,"look":LOOKS[(index/8)%2]})).unwrap();
        let held = repair(base, &input, Some(&keep)).unwrap();
        let repaired = if let Some(choice) = held {
            let (_, after) = preference(base, "base", &choice.theme);
            let look = LOOKS[(index / 8) % 2];
            assert_eq!(check.colors[look][key], after.colors[look][key]);
            choice
        } else {
            repair(base, &input, None).unwrap().unwrap()
        };
        assert_moved(base, &input, &repaired);
        let repaired = repaired.theme;
        let (_, after) = preference(base, "base", &repaired);
        assert!(
            after.problems.is_empty(),
            "{input} -> {repaired}: {:?}",
            after.problems
        );
        assert_eq!(repaired["radius"], input["radius"]);
        assert_eq!(repaired["duration"], json!({"fast":index}));
        assert_eq!(repaired["colors"]["*"], input["colors"]["*"]);
    }
}

#[test]
fn a_cleared_look_follows_the_same_rules_as_an_unwritten_look() {
    let base = written(json!({"accent":"#b6461c","colors":{"focus":"#0f766e"}}));
    let (_, first) = accepted(&base, json!({"accent":{"light":"auto"}}));
    let (_, other) = accepted(&Theme::default(), json!({"accent":"#b6461c"}));
    assert_eq!(
        first.colors["light"]["accent"],
        other.colors["light"]["accent"]
    );
    for (change, implicit) in [
        (json!({"dark":"auto"}), json!("#0f766e")),
        (
            json!({"light":"#ff0000","dark":"auto"}),
            json!({"light":"#ff0000"}),
        ),
    ] {
        let (_, sample) = accepted(&base, json!({"colors":{"focus":change}}));
        let (_, expected) = accepted(
            &Theme::default(),
            json!({"accent":"#b6461c","colors":{"focus":implicit}}),
        );
        assert_eq!(
            sample.colors["dark"]["focus"],
            expected.colors["dark"]["focus"]
        );
    }
    let (_, initial) = accepted(&base, json!({}));
    let (_, sample) = accepted(&base, json!({"accent":{"light":"#0f766e"}}));
    assert_eq!(
        sample.colors["dark"]["accent"],
        initial.colors["dark"]["accent"]
    );
}

#[test]
fn automatic_looks_and_a_written_look_share_one_format() {
    let base = Theme::default();
    let (auto, _) = accepted(
        &base,
        json!({"accent":{"light":"#0f766e","dark":"auto"},
        "colors":{"warning":{"light":"#a35600","dark":"auto"}}}),
    );
    let (implicit, _) = accepted(
        &base,
        json!({"accent":{"light":"#0f766e"},
        "colors":{"warning":{"light":"#a35600"}}}),
    );
    assert_eq!(auto, implicit);
}

#[test]
fn repair_keeps_other_steps_and_the_other_look() {
    let base = Theme::default();
    let value = json!({"duration":{"fast":100,"slow":-1},
        "colors":{"canvas":{"light":"#ffffff00","dark":"#10141a"}}});
    let (_, check) = preference(&base, "base", &value);
    assert!(!check.problems.is_empty());
    let repaired = repair(&base, &value, None).unwrap().unwrap();
    assert_eq!(
        json!(repaired.moved),
        json!([
            {"color":"canvas","look":"light"}, {"setting":"duration.slow"}
        ])
    );
    let repaired = repaired.theme;
    assert_eq!(
        repaired,
        json!({"duration":{"fast":100},"colors":{"canvas":{"dark":"#10141a"}}})
    );
    accepted(&base, repaired);
}

#[test]
fn fallback_tries_each_accent_look_and_setting_step() {
    let base = written(json!({"text-size":{"base":"1/100"}}));
    let value = json!({
        "accent":{"light":"#0f766e","dark":"#101010"},
        "colors":{"*":"auto"},
        "duration":{"fast":100,"slow":-1},
        "text-size":{"base":1000,"sm":"14/20"}
    });
    let repaired = repair(&base, &value, None).unwrap().unwrap();
    assert!(repaired.moved.contains(&Moved::Setting {
        setting: "text-size.base".into()
    }));
    let repaired = repaired.theme;
    assert_eq!(repaired["colors"]["*"], "auto");
    assert_eq!(repaired["accent"]["light"], "#0f766e");
    assert_eq!(repaired["duration"]["fast"], 100);
    assert_eq!(repaired["text-size"]["sm"], "14/20");
    accepted(&base, repaired);
}

#[test]
fn holding_a_ground_can_move_a_conflicting_sibling() {
    let base = Theme::default();
    let choice = json!({"colors":{"canvas":{"light":"#eeeeee"},"surface":{"light":"#101010"}}});
    let keep = Keep::read(&json!({"color":"canvas","look":"light"})).unwrap();
    let repaired = repair(&base, &choice, Some(&keep)).unwrap().unwrap();
    let (_, after) = accepted(&base, repaired.theme);
    assert_eq!(after.colors["light"]["canvas"], "#eeeeee");
    assert!(build::in_look(
        crate::Rgba::parse(&after.colors["light"]["surface"]).unwrap(),
        0
    ));
}

#[test]
fn an_impossible_pin_returns_nothing() {
    for (name, look, color) in [
        ("text", "light", "#00000000"),
        ("text-muted", "light", "#dddddd"),
        ("text-muted", "dark", "#111111"),
        ("canvas", "light", "#ffffff00"),
        ("canvas", "light", "#666666"),
        ("canvas", "light", "#777777"),
        ("accent", "light", "#e07010"),
    ] {
        let input = if name == "accent" {
            json!({"accent":{(look):color}})
        } else {
            json!({"colors":{(name):{(look):color}}})
        };
        let keep = Keep::read(&json!({"color":name,"look":look})).unwrap();
        assert!(
            repair(&Theme::default(), &input, Some(&keep))
                .unwrap()
                .is_none(),
            "{input}"
        );
        let choice = repair(&Theme::default(), &input, None).unwrap().unwrap();
        accepted(&Theme::default(), choice.theme);
    }
}

fn product() -> Theme {
    written(json!({"colors":{
        "trend-up":{"light":"#0f7b3f","dark":"#5bd28a","use":"text","on":["canvas"]},
        "coral":{"light":"#ff7a59","dark":"#ff9a70","use":"fill"},
        "on-coral":{"light":"#180805","dark":"#201008"},
        "chart":{"light":["#0f766e","#1d4ed8","#808080"],"dark":["#8ab4ff","#5bd28a","#eeeeee"]},
        "hue":{"light":["#0f766e","#1d4ed8"],"dark":["#8ab4ff","#5bd28a"]}
    }}))
}

#[test]
fn holding_a_ground_refits_inherited_inks_and_preserves_their_siblings() {
    let base = product();
    let (_, before) = accepted(&base, json!({}));
    let input = json!({"colors":{"canvas":{"light":"#d8d8d8"}}});
    let keep = Keep::read(&json!({"color":"canvas","look":"light"})).unwrap();
    let choice = repair(&base, &input, Some(&keep)).unwrap().unwrap();
    assert_moved(&base, &input, &choice);
    let choice = choice.theme;
    assert_eq!(choice["colors"]["trend-up"]["use"], "text");
    assert_eq!(
        choice["colors"]["trend-up"]["on"],
        json!(["canvas", "surface-overlay"])
    );
    let (_, after) = accepted(&base, choice);
    assert_eq!(after.colors["light"]["canvas"], "#d8d8d8");
    for name in ["trend-up", "chart-3"] {
        assert_ne!(before.colors["light"][name], after.colors["light"][name]);
    }
    for name in ["chart-1", "chart-2", "hue-1", "hue-2", "coral", "on-coral"] {
        assert_eq!(after.colors["light"][name], before.colors["light"][name]);
    }
    assert_eq!(after.colors["dark"], before.colors["dark"]);
}

#[test]
fn reset_takes_out_exactly_the_changed_colors() {
    let base = product();
    for name in [
        "accent", "canvas", "trend-up", "coral", "on-coral", "chart-3", "hue-1", "hue-6",
    ] {
        let draft = with_color(&base, json!({}), name, Some(0), Some("#345678")).unwrap();
        let (_, check) = preference(&base, "base", &draft);
        assert!(
            check.changed["light"].iter().any(|key| key == name),
            "{draft}"
        );
        assert!(
            !check.changed["dark"].iter().any(|key| key == name),
            "{draft}"
        );
        let reset = with_color(&base, draft, name, Some(0), None).unwrap();
        assert_eq!(reset, json!({}), "{name}");
    }
    let empty = Theme::default();
    let list = json!({"colors":{"chart":"auto"}});
    let reset = with_color(&empty, list, "chart-3", Some(0), None).unwrap();
    assert_eq!(reset, json!({"colors":{"chart":{"dark":"auto"}}}));
    assert_eq!(
        with_color(&empty, reset, "chart-3", Some(1), None).unwrap(),
        json!({})
    );
    let draft = with_color(&base, json!("auto"), "shell", None, Some("auto")).unwrap();
    assert_eq!(
        preference(&base, "base", &draft).1.changed["dark"],
        ["shell"]
    );
    assert_eq!(
        with_color(&base, draft, "shell", None, None).unwrap(),
        json!({})
    );
    assert!(
        with_color(&base, json!({}), "selection", None, None)
            .unwrap_err()
            .contains("accent-soft")
    );
}

#[test]
fn editing_an_own_color_preserves_its_fitted_look_and_label() {
    let base = written(json!({"colors":{
        "trend":{"light":"#124422","use":"text","on":["canvas"]},
        "coral":{"light":"#ff7a59","use":"fill"},
        "on-coral":{"light":"#180805","dark":"#201008"}
    }}));
    let (_, before) = accepted(&base, json!({}));
    for (name, paint) in [("trend", "#124477"), ("coral", "#ff7858")] {
        let draft = with_color(&base, json!({}), name, Some(0), Some(paint)).unwrap();
        let (_, after) = accepted(&base, draft.clone());
        assert_eq!(after.changed["light"], [name]);
        assert!(after.changed["dark"].is_empty());
        assert_eq!(after.colors["dark"], before.colors["dark"]);
        assert_eq!(after.colors["light"]["on-coral"], "#180805");
        assert_eq!(
            with_color(&base, draft, name, Some(0), None).unwrap(),
            json!({})
        );
    }
}

#[test]
fn one_list_entry_can_be_removed_without_removing_another() {
    let base = product();
    let first = with_color(&base, json!({}), "chart-3", Some(0), Some("#345678")).unwrap();
    let both = with_color(&base, first.clone(), "chart-2", Some(1), Some("#eeeeff")).unwrap();
    let (_, sample) = accepted(&base, both.clone());
    assert_eq!(sample.changed["light"], ["chart-3"]);
    assert_eq!(sample.changed["dark"], ["chart-2"]);
    assert_eq!(
        with_color(&base, both, "chart-2", Some(1), None).unwrap(),
        first
    );
}

#[test]
fn splitting_a_fitted_color_preserves_the_other_look() {
    let base = Theme::default();
    let file = json!({"accent":"#0055aa","colors":{"focus":"#004488","chart":["#004488","#0055aa"],"hue":["#0055aa"]}});
    let (_, before) = accepted(&base, file.clone());
    for name in ["accent", "focus", "chart-1", "hue-1"] {
        let draft = with_color(&base, file.clone(), name, Some(0), Some("#006633")).unwrap();
        let (_, check) = preference(&base, "base", &draft);
        assert_eq!(
            check.colors["dark"][name], before.colors["dark"][name],
            "{draft}"
        );
    }
}

#[test]
fn repair_is_an_identity_on_clean_input_and_keeps_own_labels() {
    let base = product();
    let value = json!({"radius":{"sm":6},"colors":{"shell":"auto"}});
    let fixed = repair(&base, &value, None).unwrap().unwrap();
    assert!(fixed.moved.is_empty());
    assert_eq!(fixed.theme, value);
    let draft = json!({"colors":{"on-coral":{"light":"#ffffff"}}});
    let keep = Keep::read(&json!({"color":"on-coral","look":"light"})).unwrap();
    let choice = repair(&base, &draft, Some(&keep)).unwrap().unwrap();
    assert_moved(&base, &draft, &choice);
    let (_, after) = accepted(&base, choice.theme);
    assert_eq!(after.colors["light"]["on-coral"], "#ffffff");
    assert_eq!(after.colors["dark"]["on-coral"], "#201008");
}

#[test]
fn a_size_that_overflows_the_inherited_line_height_names_the_file_step() {
    let base = written(json!({"text-size":{"base":"1/100"}}));
    let (_, check) = preference(&base, "base", &json!({"text-size":{"base":1000}}));
    let issue = &check.problems[0];
    assert_eq!(issue.setting, "text-size.base");
    assert_eq!(issue.look, None);
    assert!(!issue.message.contains("type.leading"));
}

#[test]
fn a_text_that_reads_nowhere_leaves_the_automatic_grounds_alone() {
    let theme = json!({"accent":"#6d4bb8","colors":{"*":"auto"}});
    let mut held = theme.clone();
    held["colors"]["text"] = json!({"light":"#c9c0dc","dark":"#3a3050"});
    let (_, before) = accepted(&Theme::default(), theme);
    let (_, after) = preference(&Theme::default(), "base", &held);
    assert!(!after.problems.is_empty());
    for look in LOOKS {
        for name in [
            "canvas",
            "surface",
            "surface-raised",
            "surface-sunken",
            "shell",
        ] {
            assert_eq!(
                after.colors[look][name], before.colors[look][name],
                "{look} {name}"
            );
        }
    }
}

#[test]
fn automatic_shell_uses_the_final_canvas() {
    for (canvas, lightness) in [("#000000", 0.22), ("#26262b", 0.337)] {
        let (_, sample) = accepted(
            &Theme::default(),
            json!({"colors":{"canvas":{"dark":canvas},"shell":{"dark":"auto"}}}),
        );
        let shell = crate::Rgba::parse(&sample.colors["dark"]["shell"]).unwrap();
        assert!(
            (shell.oklch().l - lightness).abs() < 0.015,
            "{canvas}: {}",
            shell.oklch().l
        );
    }
}

#[test]
fn the_reader_limits_the_size_of_a_preference() {
    let value = json!({"accent":format!("#123/*{}*/"," ".repeat(MAX_BYTES))});
    let (_, check) = preference(&Theme::default(), "base", &value);
    assert!(check.result().unwrap_err().contains("64 KB"));
    assert_eq!(repair(&Theme::default(), &value, None).unwrap(), None);
}

#[test]
fn a_font_file_that_cannot_be_used_is_said_at_its_line() {
    let read = |font: &str| {
        let root = json::parse(&format!("{{ \"font\": {{ \"sans\":\n{font} }} }}")).unwrap();
        let mut faults = vec![];
        let (theme, _) = file::read_file(&root, Owner::Host, 0, &mut faults);
        let faults: Vec<_> = faults
            .into_iter()
            .map(|fault| (fault.at.line, fault.text))
            .collect();
        (theme.font[0].clone().map(|face| face.font), faults)
    };
    let said = |line, text: &str| (None, vec![(line, format!("font.sans: {text}"))]);
    assert_eq!(
        read(r#""Brand Sans""#),
        said(
            2,
            r#""Brand Sans" is not a file; write "./…" or "../…", or "system""#
        )
    );
    assert_eq!(
        read("[\"./a.ttf\",\n\"../fonts/brand.woff2\"]"),
        said(3, "brand.woff2 cannot be used; convert it to .ttf or .otf")
    );
    assert_eq!(
        read(r#""./cjk.ttc""#),
        said(
            2,
            "cjk.ttc holds several fonts; extract the one you need to .ttf or .otf"
        )
    );
    assert_eq!(read(r#"["./a.ttf", "system"]"#).0, None);
    assert_eq!(read("[]").1.len(), 1);
    assert_eq!(read(r#""system""#), (Some(crate::Font::System), vec![]));
    let files = ["../a.TTF", "./b.otf"].map(|path| file::Source::Path(path.to_owned()));
    assert_eq!(
        read(r#"["../a.TTF", "./b.otf"]"#),
        (Some(crate::Font::Files(files.to_vec())), vec![])
    );
}

#[test]
fn a_file_on_top_takes_over_only_the_fonts_it_writes() {
    let mut theme = written(json!({"font":{"sans":"./base.ttf","mono":"./mono.ttf"}}));
    theme.take(written(json!({"font":{"sans":"system"}})));
    let unpacked = build::ship(&theme, Owner::Host, "t").font;
    assert_eq!(unpacked.slots(), [Some(&crate::Font::System), None, None]);
    let mono = crate::PackedFont::new(&"1".repeat(64), "ttf").unwrap();
    theme.font[2] = Some(crate::Font::Files(vec![file::Source::Packed(mono.clone())]).into());
    let pack = build::ship(&theme, Owner::Host, "t");
    assert_eq!(pack.font.slots()[0], Some(&crate::Font::System));
    assert_eq!(pack.font.slots()[1], None);
    assert_eq!(pack.font.slots()[2].unwrap().files(), [mono]);
}
