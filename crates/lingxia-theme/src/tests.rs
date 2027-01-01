use super::*;

fn hex(text: &str) -> Rgba {
    Rgba::parse(text).unwrap()
}

#[test]
fn the_default_pack_proves_every_pair_in_both_appearances() {
    let pack = default_pack();
    assert_eq!(check(&pack), vec![]);
    let light = resolve(&pack, &Prefs::default()).unwrap();
    assert_eq!(
        light.color(Role::Accent),
        hex("#365cdd"),
        "a passing seed is kept"
    );
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            high_contrast: true,
            ..Prefs::default()
        };
        let theme = resolve(&pack, &prefs).unwrap();
        for &(foreground, background, ratio) in CONTRAST {
            let actual = pair_contrast(&theme, foreground, background);
            let needed = if keeps_base_ratio(foreground, background) {
                f64::from(ratio)
            } else {
                boosted(ratio)
            };
            assert!(
                actual + 1e-9 >= needed,
                "{appearance:?} high contrast {} on {}: {actual:.2}",
                foreground.name(),
                background.name()
            );
        }
    }
}

#[test]
fn any_user_accent_derives_a_passing_family() {
    let pack = default_pack();
    for seed in [
        "#ffeb3b", "#00e5ff", "#b4232c", "#7c4dff", "#808080", "#000000", "#ffffff", "#019954",
    ] {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let prefs = Prefs {
                appearance,
                accent: Some(hex(seed)),
                ..Prefs::default()
            };
            let theme = resolve(&pack, &prefs).unwrap();
            for &(foreground, background, ratio) in CONTRAST {
                let actual = pair_contrast(&theme, foreground, background);
                assert!(
                    actual + 1e-9 >= f64::from(ratio),
                    "{seed} {appearance:?}: {} on {} is {actual:.2}",
                    foreground.name(),
                    background.name()
                );
            }
            assert_eq!(theme.color(Role::Focus), theme.color(Role::Accent));
            // A press deepens, under a dark label too; only a black fill has nowhere to go.
            let [fill, hover, pressed] = [
                Role::AccentSolid,
                Role::AccentSolidHover,
                Role::AccentSolidPressed,
            ]
            .map(|role| theme.color(role).oklch().l);
            if fill > 0.1 {
                assert!(
                    fill > hover && hover > pressed,
                    "{seed} {appearance:?}: press deepens"
                );
            }
        }
    }
}

#[test]
fn check_names_each_failing_pair_unknown_role_and_missing_role() {
    let mut pack = default_pack();
    pack.appearance
        .light
        .insert("text-muted".into(), hex("#b0b6c2"));
    pack.appearance.light.insert("brand".into(), hex("#123456"));
    pack.appearance.dark.remove("line");
    pack.version = 2;
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert!(
        problems.contains(&"theme: version 2 is unsupported; use 1".to_string()),
        "{problems:?}"
    );
    assert!(problems.contains(&"light: unknown role brand".to_string()));
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("light: text-muted on surface is ")
                && p.contains("needs 4.5:1; text-muted #")
                && p.ends_with(" is the nearest that passes"))
    );
    assert!(problems.contains(&"dark: THEME: lingxia-default has no line".to_string()));
}

#[test]
fn a_pair_that_misses_names_the_nearest_value_that_passes() {
    let mut pack = default_pack();
    pack.appearance
        .light
        .insert("text-muted".into(), hex("#b0b6c2"));
    let missed = |pack: &Pack| {
        check(pack)
            .into_iter()
            .find(|p| p.appearance == "light" && p.message.starts_with("text-muted on surface "))
    };
    let message = missed(&pack).expect("text-muted misses on surface").message;
    let nearest = message
        .rsplit_once("text-muted ")
        .and_then(|(_, tail)| tail.strip_suffix(" is the nearest that passes"))
        .map(hex)
        .expect(&message);
    pack.appearance.light.insert("text-muted".into(), nearest);
    assert_eq!(missed(&pack), None, "the suggested value passes");
}

/// The accent, a chart color and the text on a soft accent are derived until a theme writes them.
#[test]
fn a_miss_of_a_color_the_theme_wrote_names_a_value_for_that_color() {
    for (role, written, ground) in [
        ("accent", "#2f7bf6", "surface"),
        ("chart-3", "#f5b301", "surface"),
        ("on-accent-soft", "#8a8f98", "accent-soft"),
    ] {
        let mut pack = default_pack();
        pack.appearance.light.insert(role.into(), hex(written));
        let missed = |pack: &Pack| {
            check(pack).into_iter().find(|problem| {
                problem.appearance == "light"
                    && problem
                        .message
                        .starts_with(&format!("{role} on {ground} is "))
            })
        };
        let message = missed(&pack).expect(role).message;
        let nearest = message
            .rsplit_once(&format!("; {role} "))
            .and_then(|(_, tail)| tail.strip_suffix(" is the nearest that passes"))
            .map(hex)
            .expect(&message);
        pack.appearance.light.insert(role.into(), nearest);
        assert_eq!(missed(&pack), None, "{message}");
    }
}

#[test]
fn a_written_selection_that_misses_names_one_that_holds_every_pair() {
    let selections = |pack: &Pack| -> Vec<String> {
        check(pack)
            .into_iter()
            .filter(|p| p.appearance == "dark" && p.message.contains("selection"))
            .map(|p| p.message)
            .collect()
    };
    let mut pack = default_pack();
    pack.appearance
        .dark
        .insert("selection".into(), hex("#8fa3d8"));
    let messages = selections(&pack);
    assert!(!messages[0].contains("accent-soft"), "{}", messages[0]);
    let nearest = messages[0]
        .rsplit_once("selection ")
        .and_then(|(_, tail)| tail.strip_suffix(" is the nearest that passes"))
        .map(hex)
        .expect(&messages[0]);
    pack.appearance.dark.insert("selection".into(), nearest);
    assert_eq!(selections(&pack), Vec::<String>::new());
}

#[test]
fn a_selection_goes_as_far_as_the_text_on_it_still_reads() {
    use Appearance::{Dark, Light};
    for (appearance, colors) in [
        (Light, &[("text", "#333333")][..]),
        (Light, &[("text", "#374151")]),
        (Dark, &[("text", "#d1d5db")]),
        (Dark, &[("surface", "#1f2937")]),
        (Dark, &[("surface", "#27272a")]),
        (Dark, &[("canvas", "#111827"), ("surface", "#1f2937")]),
        (Dark, &[("text", "#c8ccd4"), ("surface", "#2a2d33")]),
    ] {
        let mut pack = default_pack();
        let set = match appearance {
            Light => &mut pack.appearance.light,
            Dark => &mut pack.appearance.dark,
        };
        for (role, color) in colors {
            set.insert((*role).into(), hex(color));
        }
        let marked: Vec<Problem> = check(&pack)
            .into_iter()
            .filter(|problem| problem.message.contains("selection"))
            .collect();
        assert_eq!(marked, vec![], "{colors:?}");
        for high_contrast in [false, true] {
            let prefs = Prefs {
                appearance,
                high_contrast,
                ..Prefs::default()
            };
            let theme = resolve(&pack, &prefs).unwrap();
            let selection = theme.color(Role::Selection);
            let text = contrast(theme.color(Role::Text), selection);
            let off = [Role::Surface, Role::Canvas]
                .map(|ground| contrast(selection, theme.color(ground)))
                .into_iter()
                .fold(f64::INFINITY, f64::min);
            assert!(text >= 4.5 && off >= SELECTION_FLOOR, "{colors:?}: {off}");
            // It gives way to the text only, and only as far as it has to.
            assert!(off >= 3.0 || text < 4.6, "{colors:?}: {off} and {text}");
        }
    }
}

#[test]
fn a_selection_without_room_is_about_the_text_and_its_ground() {
    let mut pack = default_pack();
    pack.appearance.light.insert("text".into(), hex("#6b7280"));
    let marked: Vec<Problem> = check(&pack)
        .into_iter()
        .filter(|problem| matches!(problem.about, About::Marked { .. }))
        .collect();
    assert!(!marked.is_empty());
    for problem in marked {
        assert_eq!(
            problem.places,
            ["light.text", "light.surface", "light.canvas"]
        );
    }
}

#[test]
fn a_near_miss_never_reads_as_the_ratio_it_misses() {
    let mut pack = default_pack();
    // 4.497:1 on white.
    pack.appearance
        .light
        .insert("text-muted".into(), hex("#00885a"));
    let messages: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("light: text-muted on surface is 4.49:1, needs 4.5:1")),
        "{messages:?}"
    );
}

#[test]
fn explicit_high_contrast_colors_win_and_are_held_to_boosted_pairs() {
    let mut pack = default_pack();
    let mut strong = pack.appearance.light.clone();
    strong.insert("text-muted".into(), hex("#596579"));
    pack.appearance.high_contrast_light = Some(strong);
    let prefs = Prefs {
        high_contrast: true,
        ..Prefs::default()
    };
    assert_eq!(
        resolve(&pack, &prefs).unwrap().color(Role::TextMuted),
        hex("#596579")
    );
    assert!(
        check(&pack)
            .iter()
            .any(|p| p.appearance == "high-contrast-light"
                && p.message.starts_with("text-muted on surface"))
    );
}

#[test]
fn roles_are_kebab_names_in_slot_order() {
    assert_eq!(Role::ALL.len(), ROLE_COUNT);
    for (slot, role) in Role::ALL.into_iter().enumerate() {
        assert_eq!(role as usize, slot);
        assert_eq!(Role::from_name(role.name()), Some(role));
    }
    assert_eq!(Role::from_name("chart-5"), Some(Role::Chart5));
}

#[test]
fn a_partial_pack_completes_from_the_default_and_derives_its_accent() {
    let pack: Pack = serde_json::from_str(
        r##"{"name":"brand","version":1,"accent":{"seed":"#0f9d58","derive":true}}"##,
    )
    .unwrap();
    assert!(
        !check(&pack).is_empty(),
        "missing roles stay visible before completion"
    );
    let pack = complete(pack);
    assert_eq!(check(&pack), Vec::new());
    let base = default_pack();
    assert_eq!(
        (&pack.typography, &pack.shape, &pack.space, &pack.motion),
        (&base.typography, &base.shape, &base.space, &base.motion)
    );
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let (ours, theirs) = (
            resolve(&pack, &prefs).unwrap(),
            resolve(&base, &prefs).unwrap(),
        );
        assert_ne!(ours.color(Role::Accent), theirs.color(Role::Accent));
        assert_eq!(ours.color(Role::Surface), theirs.color(Role::Surface));
    }
}

#[test]
fn overlays_float_on_surface_raised_a_step_lighter_in_dark() {
    let old: Pack = serde_json::from_str(
        r##"{"name":"old","version":1,"accent":{"seed":"#365cdd","derive":true},"appearance":{
            "light":{"surface-raised":"#ffffff"},
            "dark":{"surface-raised":"#202020"}}}"##,
    )
    .unwrap();
    let old = complete(old);
    assert!(
        !old.appearance
            .dark
            .contains_key(Role::SurfaceOverlay.name()),
        "the default pack's overlay is not copied"
    );
    assert_eq!(check(&old), Vec::new());
    let light = resolve(&old, &Prefs::default()).unwrap();
    assert_eq!(light.color(Role::SurfaceOverlay), hex("#ffffff"));
    for high_contrast in [false, true] {
        let prefs = Prefs {
            appearance: Appearance::Dark,
            high_contrast,
            ..Prefs::default()
        };
        let dark = resolve(&old, &prefs).unwrap();
        let (raised, overlay) = (
            dark.color(Role::SurfaceRaised).oklch(),
            dark.color(Role::SurfaceOverlay).oklch(),
        );
        assert!(
            overlay.l > raised.l + 0.03 && overlay.l < raised.l + 0.06,
            "{high_contrast}: {} against {}",
            overlay.l,
            raised.l
        );
    }

    // A raised surface too light for faint text to read on moves off it.
    let mut pale = default_pack();
    pale.appearance
        .light
        .insert("surface-raised".into(), hex("#f4f4f4"));
    let theme = resolve(&pale, &Prefs::default()).unwrap();
    assert!(
        contrast(
            theme.color(Role::TextFaint),
            theme.color(Role::SurfaceOverlay)
        ) >= 3.0
    );

    // An explicit high-contrast set is not completed; it still resolves without the role.
    let mut contrast_set = default_pack();
    let dark = contrast_set.appearance.dark.clone();
    contrast_set.appearance.high_contrast_dark = Some(dark);
    let prefs = Prefs {
        appearance: Appearance::Dark,
        high_contrast: true,
        ..Prefs::default()
    };
    assert!(resolve(&contrast_set, &prefs).is_ok());

    // A pack an overlay was written for keeps it.
    let mut own = default_pack();
    own.appearance
        .dark
        .insert("surface-overlay".into(), hex("#303846"));
    let prefs = Prefs {
        appearance: Appearance::Dark,
        ..Prefs::default()
    };
    assert_eq!(
        resolve(&own, &prefs).unwrap().color(Role::SurfaceOverlay),
        hex("#303846")
    );
}

#[test]
fn status_marks_are_fuller_in_light_and_the_status_tone_in_dark() {
    let pack = default_pack();
    let marks = [
        (Role::SuccessMark, Role::Success),
        (Role::WarningMark, Role::Warning),
        (Role::DangerMark, Role::Danger),
    ];
    let light = resolve(&pack, &Prefs::default()).unwrap();
    for (mark, status) in marks {
        let (dot, text) = (light.color(mark).oklch(), light.color(status).oklch());
        assert!(dot.l > text.l && dot.c >= text.c, "{}", mark.name());
    }
    let prefs = Prefs {
        appearance: Appearance::Dark,
        ..Prefs::default()
    };
    let dark = resolve(&pack, &prefs).unwrap();
    for (mark, status) in marks {
        assert_eq!(dark.color(mark), dark.color(status), "{}", mark.name());
    }
}

#[test]
fn a_pack_without_a_knob_keeps_the_white_thumb_where_it_stands_off_the_track() {
    let pale: Pack = serde_json::from_str(
        r##"{"name":"pale","version":1,"accent":{"seed":"#365cdd","derive":true},"appearance":{"light":{"on-accent":"#101010"}}}"##,
    )
    .unwrap();
    let mut packs = vec![complete(pale)];
    let mut contrast_set = default_pack();
    let mut dark = contrast_set.appearance.dark.clone();
    dark.remove(Role::Knob.name());
    contrast_set.appearance.high_contrast_dark = Some(dark);
    packs.push(contrast_set);
    for pack in &packs {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for high_contrast in [false, true] {
                let prefs = Prefs {
                    appearance,
                    high_contrast,
                    ..Prefs::default()
                };
                let theme = resolve(pack, &prefs).unwrap();
                let (knob, track) = (theme.color(Role::Knob), theme.color(Role::AccentSolid));
                let need = if high_contrast { 4.5 } else { 3.0 };
                let label = format!("{} {appearance:?} high {high_contrast}", pack.name);
                assert!(contrast(knob, track) >= need, "{label}");
                // Only a track that would hide white takes its own dark ink.
                if contrast(hex("#ffffff"), track) >= need {
                    assert_eq!(knob, hex("#ffffff"), "{label}");
                } else {
                    assert_eq!(knob, theme.color(Role::OnAccentSolid), "{label}");
                }
            }
        }
    }
}

#[test]
fn the_selection_highlight_stands_off_the_page_and_keeps_text_readable() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        for high_contrast in [false, true] {
            let theme = resolve(
                &default_pack(),
                &Prefs {
                    appearance,
                    high_contrast,
                    ..Prefs::default()
                },
            )
            .unwrap();
            let selection = theme.color(Role::Selection);
            for background in [Role::Surface, Role::Canvas] {
                assert!(
                    contrast(selection, theme.color(background)) >= 3.0,
                    "{appearance:?} {high_contrast}"
                );
            }
            assert!(
                contrast(theme.color(Role::Text), selection) >= 4.5,
                "{appearance:?} {high_contrast}"
            );
        }
    }
}

#[test]
fn media_roles_ignore_appearance_and_an_app_pack_may_override_them() {
    let pack = default_pack();
    let dark = Prefs {
        appearance: Appearance::Dark,
        ..Prefs::default()
    };
    let light = resolve(&pack, &Prefs::default()).unwrap();
    let night = resolve(&pack, &dark).unwrap();
    for role in [Role::Media, Role::OnMedia] {
        assert_eq!(light.color(role), night.color(role), "{}", role.name());
    }
    let brand: Pack = serde_json::from_str(
        r##"{"name":"brand","version":1,"accent":{"seed":"#365cdd","derive":true},"appearance":{"light":{"media":"#101820cc","on-media":"#fff8e7"},"dark":{}}}"##,
    )
    .unwrap();
    let brand = complete(brand);
    assert_eq!(check(&brand), vec![]);
    let theme = resolve(&brand, &Prefs::default()).unwrap();
    assert_eq!(theme.color(Role::OnMedia), hex("#fff8e7"));
    assert_eq!(
        resolve(&brand, &dark).unwrap().color(Role::OnMedia),
        hex("#ffffff")
    );
}

#[test]
fn the_resolved_default_palette_is_recorded_for_javascript() {
    // contracts/view/palette.json feeds @lingxia/view/theme; re-record with LINGXIA_UPDATE_PALETTE=1.
    let pack = default_pack();
    let looks = [
        ("light", Appearance::Light, false),
        ("dark", Appearance::Dark, false),
        ("high-contrast-light", Appearance::Light, true),
        ("high-contrast-dark", Appearance::Dark, true),
    ]
    .map(|(name, appearance, high_contrast)| {
        let prefs = Prefs {
            appearance,
            high_contrast,
            ..Prefs::default()
        };
        let theme = resolve(&pack, &prefs).unwrap();
        let roles: Vec<(String, String)> = Role::ALL
            .iter()
            .map(|role| {
                let [r, g, b, a] = theme.color(*role).0;
                (
                    role.name().to_owned(),
                    format!("#{r:02x}{g:02x}{b:02x}{a:02x}"),
                )
            })
            .collect();
        (name, roles)
    });
    let recorded = format!(
        "{{\n{}\n}}\n",
        looks
            .iter()
            .map(|(name, roles)| {
                let roles: Vec<String> = roles
                    .iter()
                    .map(|(role, color)| format!("    \"{role}\": \"{color}\""))
                    .collect();
                format!("  \"{name}\": {{\n{}\n  }}", roles.join(",\n"))
            })
            .collect::<Vec<_>>()
            .join(",\n")
    );
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let path = format!("{root}/contracts/view/palette.json");
    if std::env::var_os("LINGXIA_UPDATE_PALETTE").is_some() {
        std::fs::write(&path, &recorded).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed.replace("\r\n", "\n") == recorded,
        "contracts/view/palette.json is stale; re-record with LINGXIA_UPDATE_PALETTE=1 cargo test -p lingxia-theme, then run node contracts/view/generate.mjs"
    );
    // What Node tests read is the same resolve, so a stale generate fails here too.
    let module = std::fs::read_to_string(format!(
        "{root}/packages/lingxia-view/src/generated/palette.js"
    ))
    .unwrap();
    for (name, roles) in &looks {
        let prefix = format!("  \"{name}\": Object.freeze(");
        let object = module
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.strip_suffix("),"))
            .unwrap_or_else(|| {
                panic!("palette.js has no {name}; run node contracts/view/generate.mjs")
            });
        let generated: std::collections::BTreeMap<String, String> =
            serde_json::from_str(object).unwrap();
        // Pages prove their colors with it, so it holds only what a page may paint with.
        let resolved: std::collections::BTreeMap<String, String> = roles
            .iter()
            .filter(|(role, _)| {
                !Role::from_name(role).is_some_and(|role| {
                    role.host_only() || CHARTS.iter().any(|series| series.as_text() == role)
                })
            })
            .cloned()
            .collect();
        assert_eq!(
            generated, resolved,
            "palette.js {name} differs from resolve; run node contracts/view/generate.mjs"
        );
    }
}

#[test]
fn a_pack_without_its_near_blacks_takes_them_from_its_own_dark_canvas() {
    let warm = warm_pack();
    assert_eq!(check(&warm), Vec::new());
    let canvas = warm.appearance.dark["canvas"].oklch();
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let (theme, default) = (
            resolve(&warm, &prefs).unwrap(),
            resolve(&default_pack(), &prefs).unwrap(),
        );
        for role in [Role::Scrim, Role::Media, Role::MediaCanvas] {
            let color = theme.color(role);
            if role == Role::Scrim && appearance == Appearance::Dark {
                assert_eq!(color, default.color(role), "plain black");
                continue;
            }
            assert_ne!(color, default.color(role), "{appearance:?} {}", role.name());
            assert_eq!(color.0[3], default.color(role).0[3], "{}", role.name());
            let tone = color.oklch();
            assert!(
                tone.l <= 0.19 && derive::apart(tone.h, canvas.h) < 15.0,
                "{}",
                role.name()
            );
        }
        assert!(contrast(theme.color(Role::OnMedia), theme.color(Role::MediaCanvas)) >= 4.5);
    }
    // The default pack writes its own, so it reads the same as before.
    let mut bare = default_pack();
    for colors in [&mut bare.appearance.light, &mut bare.appearance.dark] {
        for role in [Role::Scrim, Role::Media, Role::MediaCanvas] {
            colors.remove(role.name());
        }
    }
    assert_eq!(check(&bare), Vec::new());
}

#[test]
fn the_default_media_canvas_is_opaque_and_carries_on_media_text() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let theme = resolve(&default_pack(), &prefs).unwrap();
        let canvas = theme.color(Role::MediaCanvas);
        assert_eq!(canvas.0[3], 255, "opaque");
        assert!(contrast(theme.color(Role::OnMedia), canvas) >= 4.5);
    }
}

#[test]
fn info_is_a_fixed_blue_and_a_blue_accent_lends_its_family() {
    let pack = default_pack();
    let family = [
        (Role::Info, Role::Accent),
        (Role::OnInfo, Role::OnAccent),
        (Role::InfoSoft, Role::AccentSoft),
        (Role::InfoMark, Role::Accent),
    ];
    for appearance in [Appearance::Light, Appearance::Dark] {
        for high_contrast in [false, true] {
            let prefs = Prefs {
                appearance,
                high_contrast,
                ..Prefs::default()
            };
            let theme = resolve(&pack, &prefs).unwrap();
            for (info, lender) in family {
                assert_eq!(theme.color(info), theme.color(lender), "{}", info.name());
            }
            // An orange accent leaves info blue, as light and as strong as the accent.
            let prefs = Prefs {
                accent: Some(hex("#b4532a")),
                ..prefs
            };
            let theme = resolve(&pack, &prefs).unwrap();
            let (info, accent) = (
                theme.color(Role::Info).oklch(),
                theme.color(Role::Accent).oklch(),
            );
            assert!((info.h - 250.0).abs() < 3.0, "{}", info.h);
            assert!((info.l - accent.l).abs() < 0.08, "{appearance:?}");
            assert!((theme.color(Role::InfoSoft).oklch().h - 250.0).abs() < 6.0);
        }
    }
    // A gray accent still gets a blue notice.
    let prefs = Prefs {
        accent: Some(hex("#808080")),
        ..Prefs::default()
    };
    let theme = resolve(&pack, &prefs).unwrap();
    assert!(theme.color(Role::Info).oklch().c >= 0.09);
}

#[test]
fn a_pack_with_its_own_info_is_held_to_the_info_pairs() {
    let mut pack = default_pack();
    for colors in [&mut pack.appearance.light, &mut pack.appearance.dark] {
        colors.insert(Role::Info.name().into(), hex("#8fb4e8"));
        colors.insert(Role::OnInfo.name().into(), hex("#ffffff"));
        colors.insert(Role::InfoSoft.name().into(), hex("#e8f0fb"));
    }
    let theme = resolve(&pack, &Prefs::default()).unwrap();
    assert_eq!(theme.color(Role::Info), hex("#8fb4e8"));
    assert_ne!(theme.color(Role::InfoMark), hex("#8fb4e8"));
    assert!(
        contrast(theme.color(Role::InfoMark), theme.color(Role::Surface)) >= 3.0,
        "its mark is built from it to stand off the surface"
    );
    let problems = check(&pack);
    assert!(
        problems
            .iter()
            .any(|problem| problem.message.contains("on-info on info")),
        "{problems:?}"
    );
}

/// Cream and brown surfaces under an orange accent, authored roles only.
fn warm_pack() -> Pack {
    let pack = serde_json::from_str(
        r##"{"name":"warm","version":1,"accent":{"seed":"#c4532a","derive":true},"appearance":{
            "light":{"canvas":"#faf6f0","surface":"#fffdf9","surface-raised":"#ffffff","surface-sunken":"#f2ebe1",
                "line":"#e7ddd0","line-strong":"#8c7f71","text":"#2a211b","text-muted":"#6a5c50","text-faint":"#978877",
                "danger":"#c2255a","success":"#2f7a48","warning":"#806a00"},
            "dark":{"canvas":"#161210","surface":"#201b17","surface-raised":"#2b2520","surface-sunken":"#110e0c",
                "line":"#3a322a","line-strong":"#7f7366","text":"#f2ece5","text-muted":"#b3a79a","text-faint":"#877b6f",
                "danger":"#f4728a","success":"#6fc48c","warning":"#e6b84a"}}}"##,
    )
    .unwrap();
    complete(pack)
}

/// The default pack with its success written on the color its teal hue would take.
fn status_on_a_hue_pack() -> Pack {
    let mut pack = default_pack();
    pack.name = "status-on-hue".into();
    for (appearance, colors) in [
        (Appearance::Light, &mut pack.appearance.light),
        (Appearance::Dark, &mut pack.appearance.dark),
    ] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let teal = resolve(&default_pack(), &prefs).unwrap().color(Role::Hue6);
        colors.insert("success".into(), teal);
    }
    pack
}

#[test]
fn a_derived_hue_gives_way_to_a_status_it_reads_as() {
    let pack = status_on_a_hue_pack();
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let (theme, default) = (
            resolve(&pack, &prefs).unwrap(),
            resolve(&default_pack(), &prefs).unwrap(),
        );
        assert_eq!(theme.color(Role::Success), default.color(Role::Hue6));
        let apart = distance(theme.color(Role::Hue6), theme.color(Role::Success));
        assert!(
            apart >= 5.0,
            "{appearance:?}: hue-6 is {apart:.1} from success"
        );
        // Nothing else moves, the series least of all: a chart is its own context.
        for role in [Role::Hue2, Role::Hue3, Role::Hue4, Role::Hue5, Role::Hue7] {
            assert_eq!(theme.color(role), default.color(role), "{}", role.name());
        }
        for role in [Role::Chart2, Role::Chart3, Role::Chart4, Role::Chart5] {
            assert_eq!(theme.color(role), default.color(role), "{}", role.name());
        }
    }
    assert_eq!(advise(&pack), Vec::new());
}

fn every(mut visit: impl FnMut(Prefs, &str)) {
    for (appearance, name) in [(Appearance::Light, "light"), (Appearance::Dark, "dark")] {
        for high_contrast in [false, true] {
            let prefs = Prefs {
                appearance,
                high_contrast,
                ..Prefs::default()
            };
            let label = format!("{name}{}", if high_contrast { " high" } else { "" });
            visit(prefs, &label);
        }
    }
}

#[test]
fn roles_fall_in_three_tiers() {
    let named = |tier| -> Vec<&str> {
        Role::ALL
            .into_iter()
            .filter(|role| role.tier() == tier)
            .map(Role::name)
            .collect()
    };
    assert_eq!(
        named(Tier::Authored),
        [
            "canvas",
            "surface",
            "surface-raised",
            "surface-sunken",
            "line",
            "text",
            "text-muted",
            "text-faint",
            "danger",
            "success",
            "warning",
            "line-strong"
        ]
    );
    assert_eq!(
        named(Tier::Fixed),
        [
            "scrim",
            "shadow",
            "media",
            "on-media",
            "knob",
            "media-canvas"
        ]
    );
    // The default pack writes no derived role: every one is computed.
    let pack = default_pack();
    for colors in [&pack.appearance.light, &pack.appearance.dark] {
        for name in colors.keys() {
            assert_ne!(
                Role::from_name(name).unwrap().tier(),
                Tier::Derived,
                "{name}"
            );
        }
    }
}

#[test]
fn completion_copies_authored_and_fixed_roles_and_never_a_derived_one() {
    let seed: Pack = serde_json::from_str(
        r##"{"name":"seed","version":1,"appearance":{"light":{"surface-sunken":"#f2ebe1"}}}"##,
    )
    .unwrap();
    let pack = complete(seed);
    let base = default_pack();
    assert_eq!(pack.accent, base.accent, "the seed is authored");
    assert_eq!(pack.appearance.light["surface-sunken"], hex("#f2ebe1"));
    assert_eq!(
        pack.appearance.light["shadow"],
        base.appearance.light["shadow"]
    );
    assert!(
        !pack.appearance.light.contains_key("scrim"),
        "near-blacks are the pack's own"
    );
    for colors in [&pack.appearance.light, &pack.appearance.dark] {
        for name in colors.keys() {
            assert_ne!(
                Role::from_name(name).unwrap().tier(),
                Tier::Derived,
                "{name}"
            );
        }
    }
    // A pack that writes its accent without a seed keeps it.
    let own: Pack = serde_json::from_str(
        r##"{"name":"own","version":1,"appearance":{"light":{"accent":"#0b6e4f"},"dark":{"accent":"#58c9a0"}}}"##,
    )
    .unwrap();
    let own = complete(own);
    assert_eq!(own.accent, None);
    assert_eq!(check(&own), Vec::new());
    let theme = resolve(&own, &Prefs::default()).unwrap();
    assert_eq!(theme.color(Role::Accent), hex("#0b6e4f"));
    assert_eq!(theme.color(Role::Chart1), hex("#0b6e4f"));
    assert!(contrast(theme.color(Role::OnAccent), hex("#0b6e4f")) >= 4.5);
}

#[test]
fn a_pack_of_authored_roles_derives_a_whole_theme_from_its_own_colors() {
    let pack = warm_pack();
    assert_eq!(check(&pack), Vec::new());
    let base = default_pack();
    every(|prefs, label| {
        let theme = resolve(&pack, &prefs).unwrap();
        let default = resolve(&base, &prefs).unwrap();
        for &(foreground, background, ratio) in CONTRAST {
            let needed = if prefs.high_contrast && !keeps_base_ratio(foreground, background) {
                boosted(ratio)
            } else {
                f64::from(ratio)
            };
            let actual = pair_contrast(&theme, foreground, background);
            assert!(
                actual + 1e-9 >= needed,
                "{label}: {} on {} is {actual:.2}",
                foreground.name(),
                background.name()
            );
        }
        // Nothing derived is the default pack's: fills are tinted from this pack's surface.
        for role in [
            Role::DangerSoft,
            Role::Hue2Soft,
            Role::Hue8,
            Role::SurfaceOverlay,
            Role::Info,
            Role::WarningMark,
        ] {
            if prefs.appearance == Appearance::Light && role == Role::SurfaceOverlay {
                continue;
            }
            assert_ne!(
                theme.color(role),
                default.color(role),
                "{label}: {}",
                role.name()
            );
        }
        // A hue keeps its contrast with the surface whatever the surface is.
        if !prefs.high_contrast {
            for role in [Role::Hue2, Role::Hue6, Role::Chart4] {
                let (ours, theirs) = (
                    contrast(theme.color(role), theme.color(Role::Surface)),
                    contrast(default.color(role), default.color(Role::Surface)),
                );
                assert!((ours - theirs).abs() < 0.2, "{label}: {}", role.name());
            }
        }
    });
}

#[test]
fn a_crowded_color_gives_way_to_a_spare_in_both_appearances() {
    let angle = |theme: &ResolvedTheme, role: Role| theme.color(role).oklch().h;
    let near = |a: f64, b: f64| derive::apart(a, b) < 4.0;
    let warm = warm_pack();
    let base = default_pack();
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let theme = resolve(&warm, &prefs).unwrap();
        // The orange series sits on the orange accent and the brown hue on the warm neutral:
        // both take the blue this accent leaves empty. Pink, crowded by the accent's pastel in
        // dark, goes green in light too.
        assert!(near(angle(&theme, Role::Chart2), 267.0), "{appearance:?}");
        assert!(near(angle(&theme, Role::Hue3), 267.0), "{appearance:?}");
        assert!(near(angle(&theme, Role::Hue5), 150.0), "{appearance:?}");
        // The brown series, crowded by the accent in dark, goes violet: blue is taken, and a
        // series is never gray.
        let violet = theme.color(Role::Chart6).oklch();
        assert!(near(violet.h, 290.0) && violet.c > 0.1, "{appearance:?}");
        let default = resolve(&base, &prefs).unwrap();
        for role in [
            Role::Hue2,
            Role::Hue4,
            Role::Hue6,
            Role::Hue7,
            Role::Chart3,
            Role::Chart4,
            Role::Chart5,
            Role::Chart7,
            Role::Chart8,
        ] {
            assert!(
                near(angle(&theme, role), angle(&default, role)),
                "{appearance:?}: {} stays",
                role.name()
            );
        }
        assert!(near(angle(&theme, Role::Hue1), angle(&theme, Role::Accent)));
        assert_eq!(theme.color(Role::Chart1), theme.color(Role::Accent));
        assert!(near(
            angle(&theme, Role::Hue8),
            angle(&theme, Role::TextMuted)
        ));
    }
    // A small change of accent moves nothing: the choice has one threshold, not a slope.
    let moved = |seed: &str| {
        let prefs = Prefs {
            accent: Some(hex(seed)),
            ..Prefs::default()
        };
        let theme = resolve(&warm, &prefs).unwrap();
        (theme.color(Role::Chart2), theme.color(Role::Hue3))
    };
    assert_eq!(moved("#c4532a"), moved("#c65a2a"));
}

/// The least distance between two of `roles`, or from one of `roles` to one of `others`.
fn least(theme: &ResolvedTheme, roles: &[Role], others: Option<&[Role]>) -> (f64, Role, Role) {
    least_by(distance, theme, roles, others)
}

fn least_by(
    measure: fn(Rgba, Rgba) -> f64,
    theme: &ResolvedTheme,
    roles: &[Role],
    others: Option<&[Role]>,
) -> (f64, Role, Role) {
    let mut found = (f64::INFINITY, roles[0], roles[0]);
    for (index, &a) in roles.iter().enumerate() {
        for &b in others.unwrap_or(&roles[index + 1..]) {
            let gap = measure(theme.color(a), theme.color(b));
            if gap < found.0 {
                found = (gap, a, b);
            }
        }
    }
    found
}

#[test]
fn hues_and_series_stand_apart_under_any_accent() {
    // `hue-1` and `hue-8` are left out: both are the pack's own, the accent and the neutral, and
    // a dull accent brings them together whatever the rest does.
    let hues = [
        Role::Hue2,
        Role::Hue3,
        Role::Hue4,
        Role::Hue5,
        Role::Hue6,
        Role::Hue7,
    ];
    let own = [Role::Hue1, Role::Hue8];
    let series = [
        Role::Chart1,
        Role::Chart2,
        Role::Chart3,
        Role::Chart4,
        Role::Chart5,
        Role::Chart6,
        Role::Chart7,
        Role::Chart8,
    ];
    for pack in [default_pack(), warm_pack(), status_on_a_hue_pack()] {
        for (l, c) in [(0.6, 0.17), (0.75, 0.2), (0.5, 0.12)] {
            for step in 0..72 {
                let h = f64::from(step * 5);
                let seed = Oklch { l, c, h }.rgba(255);
                for appearance in [Appearance::Light, Appearance::Dark] {
                    let prefs = Prefs {
                        appearance,
                        accent: Some(seed),
                        ..Prefs::default()
                    };
                    let theme = resolve(&pack, &prefs).unwrap();
                    let label = format!("{} {} {appearance:?}", pack.name, seed.hex());
                    for &(foreground, background, ratio) in CONTRAST {
                        let actual = pair_contrast(&theme, foreground, background);
                        assert!(
                            actual + 1e-9 >= f64::from(ratio),
                            "{label}: {} on {} is {actual:.2}",
                            foreground.name(),
                            background.name()
                        );
                    }
                    for (found, floor) in [
                        (least(&theme, &hues, None), 9.4),
                        (least(&theme, &hues, Some(&own)), 9.4),
                        // An accent that crowds two series leaves the second's spare a little
                        // nearer its neighbors: series stay colors, never gray.
                        (least(&theme, &series, None), 9.5),
                    ] {
                        let (gap, a, b) = found;
                        assert!(
                            gap >= floor,
                            "{label}: {} and {} are {gap:.2} apart",
                            a.name(),
                            b.name()
                        );
                    }
                    // Apart in hue and chroma too: lightness alone does not make two categories.
                    let plane = derive::plane;
                    for (found, floor) in [
                        (least_by(plane, &theme, &hues, None), 4.7),
                        (least_by(plane, &theme, &hues, Some(&own)), 4.7),
                        (least_by(plane, &theme, &series, None), 5.0),
                    ] {
                        let (gap, a, b) = found;
                        assert!(
                            gap >= floor,
                            "{label}: {} and {} are {gap:.2} apart in the chroma plane",
                            a.name(),
                            b.name()
                        );
                    }
                }
            }
        }
    }
}

/// The packs that ship: the default and Liuli's warm, as the CLI makes it of its theme file (a test
/// there keeps the two equal).
fn shipped_packs() -> [Pack; 2] {
    let warm = include_str!("../packs/warm.shipped.json");
    [default_pack(), serde_json::from_str(warm).unwrap()]
}

#[test]
fn every_shipped_chart_color_is_a_color_apart_from_the_other_seven() {
    let series = [
        Role::Chart1,
        Role::Chart2,
        Role::Chart3,
        Role::Chart4,
        Role::Chart5,
        Role::Chart6,
        Role::Chart7,
        Role::Chart8,
    ];
    for pack in shipped_packs() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let prefs = Prefs {
                appearance,
                ..Prefs::default()
            };
            let theme = resolve(&pack, &prefs).unwrap();
            let label = format!("{} {appearance:?}", pack.name);
            for role in series {
                let chroma = theme.color(role).oklch().c;
                assert!(
                    chroma >= 0.08,
                    "{label}: {} is gray ({chroma:.3})",
                    role.name()
                );
            }
            for (found, floor) in [
                (least(&theme, &series, None), 10.5),
                (least_by(derive::plane, &theme, &series, None), 5.5),
            ] {
                let (gap, a, b) = found;
                assert!(
                    gap >= floor,
                    "{label}: {} and {} are {gap:.2} apart",
                    a.name(),
                    b.name()
                );
            }
        }
    }
}

#[test]
fn shipped_solids_keep_their_hue_and_carry_white_in_dark() {
    let pairs = [
        (
            Role::Accent,
            Role::OnAccent,
            Role::AccentSolid,
            Role::OnAccentSolid,
        ),
        (
            Role::Danger,
            Role::OnDanger,
            Role::DangerSolid,
            Role::OnDangerSolid,
        ),
    ];
    for pack in shipped_packs() {
        assert_eq!(check(&pack), Vec::new());
        every(|prefs, label| {
            let theme = resolve(&pack, &prefs).unwrap();
            for (plain, on_plain, solid, on_solid) in pairs {
                let label = format!("{} {label} {}", pack.name, solid.name());
                if prefs.appearance == Appearance::Light
                    && !prefs.high_contrast
                    && solid == Role::AccentSolid
                {
                    assert_eq!(theme.color(solid), pack.accent.unwrap().seed, "{label}");
                    continue;
                }
                if prefs.appearance == Appearance::Light || prefs.high_contrast {
                    assert_eq!(theme.color(solid), theme.color(plain), "{label}");
                    assert_eq!(theme.color(on_solid), theme.color(on_plain), "{label}");
                    continue;
                }
                let (fill, tone) = (theme.color(solid), theme.color(solid).oklch());
                assert_eq!(theme.color(on_solid), hex("#ffffff"), "{label}");
                assert!(contrast(hex("#ffffff"), fill) >= 4.6, "{label}");
                assert!(tone.c >= 0.12, "{label}: chroma {:.3}", tone.c);
                let hue = theme.color(plain).oklch().h;
                assert!(derive::apart(tone.h, hue) < 12.0, "{label}: hue");
            }
        });
    }
    // The default dark accent fill is a saturated blue near #3d63d6, not its pastel text tone.
    let dark = Prefs {
        appearance: Appearance::Dark,
        ..Prefs::default()
    };
    let theme = resolve(&default_pack(), &dark).unwrap();
    assert!(distance(theme.color(Role::AccentSolid), hex("#3d63d6")) < 5.0);
    // A pack may write its own fill; its text is chosen to read on it.
    let mut own = default_pack();
    own.appearance
        .dark
        .insert("danger-solid".into(), hex("#9b1c1c"));
    let theme = resolve(&own, &dark).unwrap();
    assert_eq!(theme.color(Role::DangerSolid), hex("#9b1c1c"));
    assert!(contrast(theme.color(Role::OnDangerSolid), hex("#9b1c1c")) >= 4.5);
    // A user accent recolours the fill with the rest of the accent family.
    let green = Prefs {
        accent: Some(hex("#0f9d58")),
        ..dark
    };
    let hue = resolve(&default_pack(), &green)
        .unwrap()
        .color(Role::AccentSolid)
        .oklch()
        .h;
    assert!(derive::apart(hue, hex("#0f9d58").oklch().h) < 12.0);
}

#[test]
fn status_fills_stand_apart_from_each_other_and_from_the_surfaces() {
    let fills = [
        Role::DangerSoft,
        Role::SuccessSoft,
        Role::WarningSoft,
        Role::InfoSoft,
    ];
    let surfaces = [
        Role::Canvas,
        Role::Surface,
        Role::SurfaceRaised,
        Role::SurfaceSunken,
    ];
    // Warning seeds from orange to yellow, light then dark, on both packs' surfaces.
    let mut packs = vec![default_pack(), warm_pack()];
    for (light, dark) in [
        ("#b45309", "#fbbf24"),
        ("#c2410c", "#fb923c"),
        ("#854d0e", "#facc15"),
        ("#806a00", "#e6b84a"),
    ] {
        for mut pack in [default_pack(), warm_pack()] {
            pack.name = format!("{} with {light}", pack.name);
            pack.appearance.light.insert("warning".into(), hex(light));
            pack.appearance.dark.insert("warning".into(), hex(dark));
            packs.push(pack);
        }
    }
    let accents = [
        None,
        Some("#c4532a"),
        Some("#0f9d58"),
        Some("#7c4dff"),
        Some("#ffeb3b"),
        Some("#00a3ad"),
    ];
    for pack in &packs {
        for accent in accents {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let prefs = Prefs {
                    appearance,
                    accent: accent.map(hex),
                    ..Prefs::default()
                };
                let theme = resolve(pack, &prefs).unwrap();
                let band = theme.color(Role::WarningSoft).oklch().h;
                assert!((72.0..=98.0).contains(&band), "{}: {band:.1}", pack.name);
                for (found, floor) in [
                    (least(&theme, &fills, None), 2.1),
                    (least(&theme, &fills, Some(&surfaces)), 1.3),
                ] {
                    let (gap, a, b) = found;
                    assert!(
                        gap >= floor,
                        "{} {accent:?} {appearance:?}: {} and {} are {gap:.2} apart",
                        pack.name,
                        a.name(),
                        b.name()
                    );
                }
            }
        }
    }
    // The default pack's warning fill is the peach-yellow picked by hand; the warm pack's is a
    // cream-yellow well clear of its sunken surface and its danger fill.
    let light = resolve(&default_pack(), &Prefs::default()).unwrap();
    assert!(distance(light.color(Role::WarningSoft), hex("#fdf1e1")) < 0.5);
    let warm = resolve(&warm_pack(), &Prefs::default()).unwrap();
    for other in [Role::SurfaceSunken, Role::DangerSoft] {
        let gap = distance(warm.color(Role::WarningSoft), warm.color(other));
        assert!(gap >= 4.0, "{}: {gap:.2}", other.name());
    }
}

#[test]
fn a_derived_role_a_pack_writes_is_used_as_written_and_held_to_its_pairs() {
    let mut pack = warm_pack();
    let soft = |appearance| match appearance {
        Appearance::Light => hex("#ffe0e6"),
        Appearance::Dark => hex("#45141f"),
    };
    for (appearance, colors) in [
        (Appearance::Light, &mut pack.appearance.light),
        (Appearance::Dark, &mut pack.appearance.dark),
    ] {
        colors.insert("hue-3".into(), hex("#8a5a2b"));
        colors.insert("danger-soft".into(), soft(appearance));
    }
    pack.appearance
        .light
        .insert("chart-2".into(), hex("#f6d9a8"));
    every(|prefs, label| {
        let theme = resolve(&pack, &prefs).unwrap();
        assert_eq!(
            theme.color(Role::DangerSoft),
            soft(prefs.appearance),
            "{label}"
        );
        // High contrast boosts what the pack wrote like any authored color.
        if prefs.high_contrast {
            let ratio = contrast(theme.color(Role::Hue3), theme.color(Role::Surface));
            assert!(ratio >= 4.5, "{label}: {ratio:.2}");
        } else {
            assert_eq!(theme.color(Role::Hue3), hex("#8a5a2b"), "{label}");
        }
        // Its fill is tinted at its own angle, not the one the rule would have picked.
        let (hue, fill) = (
            theme.color(Role::Hue3).oklch().h,
            theme.color(Role::Hue3Soft).oklch().h,
        );
        assert!((hue - fill).abs() < 12.0, "{label}: {hue} and {fill}");
    });
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert_eq!(
        problems
            .iter()
            .filter(|problem| problem.starts_with("light: chart-2 on "))
            .count(),
        3,
        "{problems:?}"
    );
}

#[test]
fn every_target_resolves_the_same_bytes() {
    // The resolver runs on the device: these palettes are what a pack must look like on all of
    // them. Re-record with LINGXIA_UPDATE_PALETTE=1 after a deliberate change of the rules.
    let mut green = default_pack();
    green.accent = Some(Accent {
        seed: hex("#0f9d58"),
        derive: true,
    });
    let mut lines = Vec::new();
    for (name, pack) in [
        ("default", default_pack()),
        ("warm", warm_pack()),
        ("green", green),
    ] {
        every(|prefs, label| {
            let theme = resolve(&pack, &prefs).unwrap();
            let colors: Vec<String> = theme.palette.iter().map(|color| color.hex()).collect();
            lines.push(format!("{name} {label}: {}", colors.join(" ")));
        });
    }
    let recorded = format!("{}\n", lines.join("\n"));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/golden.txt");
    if std::env::var_os("LINGXIA_UPDATE_PALETTE").is_some() {
        std::fs::write(path, &recorded).unwrap();
    }
    assert_eq!(
        include_str!("golden.txt").replace("\r\n", "\n"),
        recorded,
        "a palette changed; if the rules changed on purpose, re-record with LINGXIA_UPDATE_PALETTE=1 cargo test -p lingxia-theme"
    );
}

#[test]
fn the_default_hues_stand_off_their_surfaces_and_carry_text_on_their_fills() {
    let pack = default_pack();
    let hues = [
        (Role::Hue1, Role::Hue1Soft),
        (Role::Hue2, Role::Hue2Soft),
        (Role::Hue3, Role::Hue3Soft),
        (Role::Hue4, Role::Hue4Soft),
        (Role::Hue5, Role::Hue5Soft),
        (Role::Hue6, Role::Hue6Soft),
        (Role::Hue7, Role::Hue7Soft),
        (Role::Hue8, Role::Hue8Soft),
    ];
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let theme = resolve(&pack, &prefs).unwrap();
        for (hue, soft) in hues {
            for background in [Role::Surface, Role::SurfaceSunken, soft] {
                let ratio = contrast(theme.color(hue), theme.color(background));
                assert!(
                    ratio >= 3.0,
                    "{} on {}: {ratio:.2}",
                    hue.name(),
                    background.name()
                );
            }
            let ratio = contrast(theme.color(Role::Text), theme.color(soft));
            assert!(ratio >= 4.5, "text on {}: {ratio:.2}", soft.name());
        }
        // Neighbors in the series differ in lightness, so they stay apart without hue.
        for pair in hues.windows(2) {
            let (a, b) = (
                theme.color(pair[0].0).oklch(),
                theme.color(pair[1].0).oklch(),
            );
            assert!(
                (a.l - b.l).abs() >= 0.04,
                "{} and {}",
                pair[0].0.name(),
                pair[1].0.name()
            );
        }
    }
}

#[test]
fn advice_names_a_status_color_that_reads_as_a_hue() {
    assert_eq!(advise(&default_pack()), Vec::new());
    let lines =
        |pack: &Pack| -> Vec<String> { advise(pack).iter().map(ToString::to_string).collect() };
    let hue = "warning and hue-4 look like one color in light";
    assert_eq!(lines(&warm_pack()), [hue]);
    // The accent the engine makes reads as link text wherever one is drawn; a written one may not.
    let mut written = warm_pack();
    written
        .appearance
        .light
        .insert("accent".into(), hex("#bf4e25"));
    assert_eq!(
        lines(&written),
        [
            hue,
            "a link in accent is 4.09:1 on surface-sunken in light, less than the 4.5:1 it has elsewhere",
            "a link in accent is 4.15:1 on accent-soft in light, less than the 4.5:1 it has elsewhere",
        ]
    );
    // A solid the theme wrote is wanted as it is, however faint its edge.
    let mut faint = default_pack();
    for (role, color) in [("danger-solid", "#2a2f3c"), ("on-danger-solid", "#ffffff")] {
        faint.appearance.dark.insert(role.into(), hex(color));
    }
    assert_eq!(advise(&faint), Vec::new());
    assert_eq!(check(&warm_pack()), Vec::new(), "advice is not a failure");
}

#[test]
fn motion_defaults_are_the_default_packs_and_bad_values_are_named() {
    let base = default_pack();
    assert_eq!(base.motion, Motion::default());
    assert_eq!(
        (base.motion.fast, base.motion.base, base.motion.slow),
        (150, 200, 300)
    );
    let partial: Pack =
        serde_json::from_str(r##"{"name":"quick","version":1,"motion":{"fast":90}}"##).unwrap();
    assert_eq!(
        partial.motion,
        Motion {
            fast: 90,
            ..Motion::default()
        }
    );
    for easing in [
        "linear",
        "ease-out",
        "cubic-bezier(0.2, 0, 0, 1)",
        "cubic-bezier(.3,-0.4,1,1.6)",
    ] {
        assert!(is_easing(easing), "{easing}");
    }
    let mut pack = base;
    pack.motion.easing = "standard".into();
    pack.motion.exit = "cubic-bezier(1.2, 0, 1, 1)".into();
    pack.motion.slow = 60_000;
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    for start in [
        "theme: motion.easing must be",
        "theme: motion.exit must be",
        "theme: motion.slow must be",
    ] {
        assert!(
            problems.iter().any(|p| p.starts_with(start)),
            "{start}: {problems:?}"
        );
    }
    assert_eq!(problems.len(), 3, "{problems:?}");
}

#[test]
fn hover_and_pressed_solids_step_away_from_their_text_and_a_pack_cannot_write_them() {
    let shades = [
        (
            Role::AccentSolid,
            Role::AccentSolidHover,
            Role::AccentSolidPressed,
        ),
        (
            Role::DangerSolid,
            Role::DangerSolidHover,
            Role::DangerSolidPressed,
        ),
    ];
    let label = |solid: Role| {
        if solid == Role::AccentSolid {
            Role::OnAccentSolid
        } else {
            Role::OnDangerSolid
        }
    };
    for pack in shipped_packs() {
        every(|prefs, name| {
            let theme = resolve(&pack, &prefs).unwrap();
            for (solid, hover, pressed) in shades {
                let tag = format!("{} {name} {}", pack.name, solid.name());
                let [fill, hover, pressed] = [solid, hover, pressed].map(|role| theme.color(role));
                let lightness = |color: Rgba| color.oklch().l;
                // Each state steps away from its text: deeper under white, lighter under a dark ink.
                let away = if theme.color(label(solid)).oklch().l > 0.5 {
                    1.0
                } else {
                    -1.0
                };
                for (from, to) in [(fill, hover), (hover, pressed)] {
                    let step = away * (lightness(from) - lightness(to));
                    assert!(
                        step >= 0.04,
                        "{tag}: a state steps {step:.4} away from its text"
                    );
                }
                let chroma = |color: Rgba| color.oklch().c / color.oklch().l;
                for shade in [hover, pressed] {
                    let hue = (fill.oklch().h - shade.oklch().h).abs();
                    assert!(hue.min(360.0 - hue) < 2.0, "{tag}: hue held");
                    // Deepening keeps the fill's colourfulness; lightening toward white cannot.
                    let ratio = chroma(shade) / chroma(fill);
                    assert!(
                        away < 0.0 || (ratio - 1.0).abs() < 0.04,
                        "{tag}: chroma {ratio:.3} of the fill's"
                    );
                    let need = if prefs.high_contrast { 7.0 } else { 4.5 };
                    assert!(contrast(theme.color(label(solid)), shade) >= need, "{tag}");
                }
            }
        });
    }
    // The default pack's shades.
    for (appearance, expected) in [
        (
            Appearance::Light,
            ["#2f52c6", "#2948b0", "#b52e2e", "#a22828"],
        ),
        (
            Appearance::Dark,
            ["#385dd2", "#3152bc", "#b73a3f", "#a43337"],
        ),
    ] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let theme = resolve(&default_pack(), &prefs).unwrap();
        let got = [
            Role::AccentSolidHover,
            Role::AccentSolidPressed,
            Role::DangerSolidHover,
            Role::DangerSolidPressed,
        ]
        .map(|role| theme.color(role));
        assert_eq!(got, expected.map(hex), "{appearance:?}");
    }
    let mut own = default_pack();
    own.appearance
        .light
        .insert("accent-solid-pressed".into(), hex("#000000"));
    assert!(
        check(&own)
            .iter()
            .any(|problem| problem.message.contains("accent-solid-pressed is derived")),
        "{:?}",
        check(&own)
    );
    let theme = resolve(&own, &Prefs::default()).unwrap();
    assert_eq!(theme.color(Role::AccentSolidPressed), hex("#2948b0"));
}

#[test]
fn a_derived_accent_keeps_the_solids_the_pack_wrote_until_the_user_picks_an_accent() {
    let pack: Pack = serde_json::from_str(
        r##"{"name":"brand","version":1,"accent":{"seed":"#1b4fe0","derive":true},"appearance":{
            "light":{"accent-solid":"#1b4fe0","on-accent-solid":"#ffffff"},
            "dark":{"accent":"#5285ff","on-accent":"#0a1420","accent-solid":"#5285ff","on-accent-solid":"#0a1420"}}}"##,
    )
    .unwrap();
    let pack = complete(pack);
    let dark = Prefs {
        appearance: Appearance::Dark,
        ..Prefs::default()
    };
    let theme = resolve(&pack, &dark).unwrap();
    for (role, written) in [
        (Role::Accent, "#5285ff"),
        (Role::OnAccent, "#0a1420"),
        (Role::AccentSolid, "#5285ff"),
        (Role::OnAccentSolid, "#0a1420"),
    ] {
        assert_eq!(theme.color(role), hex(written), "{}", role.name());
    }
    let light = resolve(&pack, &Prefs::default()).unwrap();
    assert_eq!(light.color(Role::AccentSolid), hex("#1b4fe0"));
    // A user accent replaces the seed, and the whole family follows it.
    let picked = resolve(
        &pack,
        &Prefs {
            accent: Some(hex("#019954")),
            ..dark
        },
    )
    .unwrap();
    assert_ne!(picked.color(Role::AccentSolid), hex("#5285ff"));
    assert_ne!(picked.color(Role::Accent), hex("#5285ff"));
}

#[test]
fn a_written_solid_whose_text_does_not_read_is_caught_at_build() {
    let pack: Pack = serde_json::from_str(
        r##"{"name":"brand","version":1,"accent":{"seed":"#1b4fe0","derive":true},"appearance":{
            "dark":{"accent-solid":"#5285ff","on-accent-solid":"#ffffff"}}}"##,
    )
    .unwrap();
    let problems = check(&complete(pack));
    assert!(
        problems.iter().any(|problem| problem.appearance == "dark"
            && problem
                .message
                .starts_with("on-accent-solid on accent-solid is ")),
        "{problems:?}"
    );
}

/// The pack of a product app whose dark accent carries dark text.
const DARK_INK_PACK: &str = r##"{"name":"brand","version":1,"accent":{"seed":"#1b4fe0","derive":true},"appearance":{
    "light":{"canvas":"#f6f7f8","surface":"#ffffff","surface-raised":"#ffffff","surface-sunken":"#f0f2f4","surface-overlay":"#ffffff",
        "line":"#dee2e6","line-strong":"#6d7c8d","text":"#1b232b","text-muted":"#56616c","text-faint":"#7a8590",
        "accent":"#1b4fe0","on-accent":"#ffffff","accent-solid":"#1b4fe0","on-accent-solid":"#ffffff","accent-soft":"#eaf0ff",
        "on-accent-soft":"#163fb5","focus":"#2865ff","danger":"#b42318","on-danger":"#ffffff","danger-soft":"#f5e0df",
        "success":"#087a45","on-success":"#ffffff","success-soft":"#dcece5","warning":"#b87000","on-warning":"#0a1420",
        "warning-soft":"#fbf1e1","chart-1":"#1b4fe0","chart-2":"#9333ea","scrim":"#0a142066","shadow":"#0a1420",
        "media":"#0a1420b8","media-canvas":"#000000"},
    "dark":{"canvas":"#101214","surface":"#17191d","surface-raised":"#20252a","surface-sunken":"#1b1f23","surface-overlay":"#20252a",
        "line":"#30373e","line-strong":"#8399af","text":"#f0f3f5","text-muted":"#b6bec6","text-faint":"#7e8892",
        "accent":"#5285ff","on-accent":"#0a1420","accent-solid":"#5285ff","on-accent-solid":"#0a1420","accent-soft":"#16294f",
        "on-accent-soft":"#adc4ff","focus":"#7ba0ff","danger":"#ee6a60","on-danger":"#0a1420","danger-soft":"#362327",
        "success":"#57c482","on-success":"#0a1420","success-soft":"#1a332d","warning":"#e3a44b","on-warning":"#0a1420",
        "warning-soft":"#342d23","chart-1":"#5285ff","chart-2":"#a97fe0","scrim":"#000000a0","shadow":"#000000",
        "media":"#000000b8","media-canvas":"#000000"}}}"##;

#[test]
fn states_lighten_where_deepening_would_lose_their_label() {
    let pack = complete(serde_json::from_str(DARK_INK_PACK).unwrap());
    assert_eq!(
        check(&pack),
        Vec::new(),
        "the product pack builds unchanged"
    );
    let dark = resolve(
        &pack,
        &Prefs {
            appearance: Appearance::Dark,
            ..Prefs::default()
        },
    )
    .unwrap();
    let ink = dark.color(Role::OnAccentSolid);
    let [fill, hover, pressed] = [
        Role::AccentSolid,
        Role::AccentSolidHover,
        Role::AccentSolidPressed,
    ]
    .map(|role| dark.color(role));
    assert_eq!(fill, hex("#5285ff"));
    let l = |color: Rgba| color.oklch().l;
    assert!(
        l(hover) - l(fill) >= 0.04 && l(pressed) - l(hover) >= 0.04,
        "one direction, lighter"
    );
    for state in [fill, hover, pressed] {
        assert!(contrast(ink, state) >= 4.5, "{}", state.hex());
    }
    // Its derived danger solid carries white and still deepens.
    let [fill, pressed] =
        [Role::DangerSolid, Role::DangerSolidPressed].map(|role| dark.color(role));
    assert!(l(pressed) < l(fill));

    // A pale fill under dark text in light keeps a wide margin, so it deepens as every press does.
    let pale: Pack = serde_json::from_str(
        r##"{"name":"lime","version":1,"accent":{"seed":"#1b4fe0","derive":true},"appearance":{
            "light":{"accent-solid":"#c6f36b","on-accent-solid":"#1a2410"}}}"##,
    )
    .unwrap();
    let pale = complete(pale);
    assert_eq!(check(&pale), Vec::new());
    let light = resolve(&pale, &Prefs::default()).unwrap();
    let [fill, hover, pressed] = [
        Role::AccentSolid,
        Role::AccentSolidHover,
        Role::AccentSolidPressed,
    ]
    .map(|role| light.color(role));
    assert!(
        l(fill) - l(hover) >= 0.04 && l(hover) - l(pressed) >= 0.04,
        "deeper"
    );
}

#[test]
fn light_buttons_keep_a_passing_seed_and_need_less_change_than_links() {
    for color in [
        "#007aff", "#1677ff", "#ff2442", "#eb2f96", "#b848c4", "#ff6a00", "#e2231a",
    ] {
        let seed = hex(color);
        let prefs = Prefs {
            accent: Some(seed),
            ..Prefs::default()
        };
        let theme = resolve_draft(&default_pack(), &prefs).unwrap();
        let fill = theme.color(Role::AccentSolid);
        let white = hex("#ffffff");
        assert_eq!(theme.color(Role::OnAccentSolid), white, "{color}");
        if contrast(seed, white) >= 4.5 {
            assert_eq!(fill, seed, "{color}");
        } else {
            assert!(fill.oklch().l < seed.oklch().l, "{color}");
            assert!(
                distance(seed, fill) < distance(seed, theme.color(Role::Accent)),
                "{color}"
            );
        }
    }
}

#[test]
fn buttons_read_in_every_state_and_gain_contrast_on_both_grounds() {
    let samples = [
        "#007aff", "#1677ff", "#ff2442", "#eb2f96", "#b848c4", "#ff6a00", "#1659cf", "#ffe66d",
        "#e2231a", "#ff5000", "#1890ff", "#000000", "#ffffff",
    ];
    let generated = seeded_packs()
        .into_iter()
        .map(|(_, pack)| pack.accent.unwrap().seed);
    for seed in samples.map(hex).into_iter().chain(generated) {
        let color = seed.hex();
        for written in [false, true] {
            let mut file = serde_json::json!({"accent": color});
            if written {
                file["colors"] = serde_json::json!({"accent-solid": color});
            }
            let (pack, check) = reader::preference(&reader::file::Theme::default(), "", &file);
            assert!(check.problems.is_empty(), "{file}: {:?}", check.problems);
            for appearance in reader::build::APPEARANCES {
                let label = format!("{file} {appearance:?}");
                let [normal, strong] = [false, true].map(|high_contrast| {
                    let prefs = Prefs {
                        appearance,
                        high_contrast,
                        ..Prefs::default()
                    };
                    let theme = resolve_draft(&pack, &prefs).unwrap();
                    for &(ink, ground, minimum) in CONTRAST {
                        if minimum >= 4.5 {
                            let need = if high_contrast && !keeps_base_ratio(ink, ground) {
                                7.0
                            } else {
                                4.5
                            };
                            let ratio = pair_contrast(&theme, ink, ground);
                            assert!(
                                ratio >= need,
                                "{label} high={high_contrast} {ink:?} on {ground:?}: {ratio}"
                            );
                        }
                    }
                    let knob = pair_contrast(&theme, Role::Knob, Role::AccentSolid);
                    assert!(knob >= if high_contrast { 4.5 } else { 3.0 }, "{label}");
                    theme
                });
                for ground in [Role::Surface, Role::Canvas] {
                    let before = pair_contrast(&normal, Role::AccentSolid, ground);
                    let after = pair_contrast(&strong, Role::AccentSolid, ground);
                    assert!(
                        after >= before.max(3.0),
                        "{label} {ground:?}: {before} to {after}"
                    );
                }
                let fill = normal.color(Role::AccentSolid);
                if written && fill != seed {
                    let mut exact = pack.clone();
                    let colors = match appearance {
                        Appearance::Light => &mut exact.appearance.light,
                        Appearance::Dark => &mut exact.appearance.dark,
                    };
                    colors.insert("accent-solid".into(), seed);
                    let ink = normal.color(Role::OnAccentSolid);
                    colors.insert("on-accent-solid".into(), ink);
                    assert!(
                        !check_look(&exact, appearance).is_empty(),
                        "{label} already passed with {}",
                        ink.hex()
                    );
                }
            }
        }
    }
}

#[test]
fn a_light_seed_keeps_its_fill_on_the_accent_solid_under_a_dark_ink() {
    let seed = hex("#f2d14b");
    let pack: Pack = serde_json::from_str(
        r##"{"name":"buttercup","version":1,"accent":{"seed":"#f2d14b","derive":true}}"##,
    )
    .unwrap();
    let pack = complete(pack);
    assert_eq!(check(&pack), Vec::new());
    every(|prefs, label| {
        let theme = resolve(&pack, &prefs).unwrap();
        let need = if prefs.high_contrast {
            boosted(4.5)
        } else {
            4.5
        };
        let ink = theme.color(Role::OnAccentSolid);
        if prefs.high_contrast && prefs.appearance == Appearance::Light {
            assert_eq!(theme.color(Role::AccentSolid), theme.color(Role::Accent));
        } else {
            assert_eq!(theme.color(Role::AccentSolid), seed, "{label}");
            assert!(ink.oklch().l < 0.3, "{label}: {}", ink.hex());
            assert_eq!(theme.color(Role::Knob), ink, "{label}");
        }
        for role in [
            Role::AccentSolid,
            Role::AccentSolidHover,
            Role::AccentSolidPressed,
        ] {
            assert!(
                contrast(ink, theme.color(role)) >= need,
                "{label} {}",
                role.name()
            );
        }
        // Text on a surface still needs a deeper accent than the fill.
        assert!(
            contrast(theme.color(Role::Accent), theme.color(Role::Surface)) >= need,
            "{label}"
        );
    });

    // A mid tone deepens to carry white, even where white does not read on the seed itself.
    for mid in ["#365cdd", "#0f9d58"] {
        let prefs = Prefs {
            accent: Some(hex(mid)),
            ..Prefs::default()
        };
        let theme = resolve(&default_pack(), &prefs).unwrap();
        assert_eq!(theme.color(Role::OnAccentSolid), hex("#ffffff"), "{mid}");
    }
}

#[test]
fn a_pressed_fill_with_automatic_text_suggests_a_fill_that_passes() {
    for role in ["accent-solid", "danger-solid"] {
        for color in ["#b848c4", "#1696c3"] {
            let mut pack = default_pack();
            pack.appearance.light.insert(role.into(), hex(color));
            let problems = check(&pack);
            assert_eq!(problems.len(), 1, "{problems:?}");
            let problem = &problems[0];
            assert_eq!(problem.places, [format!("light.{role}")]);
            let prefix = format!("{role} {color} cannot keep its text at 4.5:1 when pressed. Try ");
            let suggested = problem
                .message
                .strip_prefix(&prefix)
                .expect(&problem.message);
            pack.appearance.light.insert(role.into(), hex(suggested));
            assert_eq!(check(&pack), vec![], "{role} {color} to {suggested}");
        }
    }
}

#[test]
fn a_written_fill_neither_direction_holds_is_refused_with_the_nearest_that_passes() {
    // Deeper loses the dark label; lighter fades into the white surface.
    let pack: Pack = serde_json::from_str(
        r##"{"name":"mid","version":1,"accent":{"seed":"#1b4fe0","derive":true},"appearance":{
            "light":{"accent-solid":"#6b8cff","on-accent-solid":"#0a1420"}}}"##,
    )
    .unwrap();
    let problems = check(&complete(pack));
    let light: Vec<_> = problems
        .iter()
        .filter(|problem| problem.appearance == "light")
        .collect();
    assert_eq!(light.len(), 1, "{problems:?}");
    let message = &light[0].message;
    assert!(
        message.starts_with("accent-solid #6b8cff: its pressed state does not read under on-accent-solid #0a1420 either way (deeper, "),
        "{message}"
    );
    assert!(message.contains("off the surface behind it"), "{message}");
    let nearest = message
        .rsplit_once("; ")
        .and_then(|(_, tail)| tail.strip_suffix(" is the nearest that passes"))
        .map(hex)
        .expect(message);
    let fixed: Pack = serde_json::from_str(&format!(
        r##"{{"name":"mid","version":1,"accent":{{"seed":"#1b4fe0","derive":true}},"appearance":{{
            "light":{{"accent-solid":"{}","on-accent-solid":"#0a1420"}}}}}}"##,
        nearest.hex()
    ))
    .unwrap();
    assert!(
        check(&complete(fixed))
            .iter()
            .all(|problem| problem.appearance != "light"),
        "the suggested fill passes"
    );
}

#[test]
fn neutral_soft_is_a_translucent_neutral_that_stands_off_every_floor_in_every_look() {
    for pack in shipped_packs() {
        every(|prefs, label| {
            let theme = resolve(&pack, &prefs).unwrap();
            let fill = theme.color(Role::NeutralSoft);
            let floor = theme.color(Role::Surface);
            // Dark ink in light, light ink in dark, and never opaque.
            assert!(fill.0[3] < 255, "{label}: {}", fill.hex());
            assert_eq!(
                fill.luminance() < floor.luminance(),
                prefs.appearance == Appearance::Light,
                "{label}"
            );
            for ground in [
                Role::Surface,
                Role::SurfaceSunken,
                Role::SurfaceRaised,
                Role::Canvas,
            ] {
                let edge = pair_contrast(&theme, Role::NeutralSoft, ground);
                // High contrast keeps the tint: its edge is a line, and its text reaches 7:1.
                assert!(edge >= 1.3, "{label}: on {} {edge:.2}", ground.name());
            }
        });
    }
    // The light default starts at 10 % and rises only to the first alpha that reads as an edge.
    let theme = resolve(&default_pack(), &Prefs::default()).unwrap();
    let alpha = theme.color(Role::NeutralSoft).0[3];
    assert!((26..=40).contains(&alpha), "{alpha}");
}

#[test]
fn every_edge_stands_three_to_one_off_each_floor_under_high_contrast() {
    let green =
        r##"{ "name": "green", "version": 1, "accent": { "seed": "#0f9d58", "derive": true } }"##;
    let mut packs = shipped_packs().to_vec();
    packs.push(complete(serde_json::from_str(green).unwrap()));
    for pack in packs {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let prefs = Prefs {
                appearance,
                high_contrast: true,
                ..Prefs::default()
            };
            let theme = resolve(&pack, &prefs).unwrap();
            for edge in [Role::Line, Role::LineStrong, Role::Focus] {
                for floor in [
                    Role::Canvas,
                    Role::Surface,
                    Role::SurfaceSunken,
                    Role::SurfaceRaised,
                ] {
                    let ratio = pair_contrast(&theme, edge, floor);
                    assert!(
                        ratio + 1e-9 >= 3.0,
                        "{} {appearance:?}: {} on {} is {ratio:.2}:1",
                        pack.name,
                        edge.name(),
                        floor.name()
                    );
                }
            }
        }
    }
}

#[test]
fn a_composite_pair_is_measured_against_its_ground_laid_over_the_floor() {
    let theme = resolve(&default_pack(), &Prefs::default()).unwrap();
    let pairs = [(Role::Knob, Role::Accent, 80, Role::Surface, 3.0)];
    assert_eq!(
        composite_misses(&theme, &pairs, false),
        Vec::<String>::new()
    );
    let misses = composite_misses(
        &theme,
        &[(Role::Knob, Role::Accent, 10, Role::Surface, 3.0)],
        false,
    );
    assert_eq!(misses.len(), 1);
    assert!(
        misses[0].starts_with("knob on accent/10 over surface is ")
            && misses[0].ends_with("needs 3.0:1"),
        "{misses:?}"
    );
}

fn app_colors_pack() -> Pack {
    let mut pack = default_pack();
    pack.colors = serde_json::from_value(serde_json::json!({
        "net-ethernet": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic", "on": ["surface", "surface-sunken"] },
        "trend-up": { "light": "#0f7b3f", "dark": "#5bd28a", "use": "text" },
        "brand-band": { "light": "#1d4ed8", "dark": "#1e40af", "use": "fill" }
    }))
    .unwrap();
    pack
}

#[test]
fn app_colors_resolve_per_look_and_a_fill_gets_its_label() {
    let pack = app_colors_pack();
    assert_eq!(check(&pack), vec![]);
    let light = resolve(&pack, &Prefs::default()).unwrap();
    let dark = resolve(
        &pack,
        &Prefs {
            appearance: Appearance::Dark,
            ..Prefs::default()
        },
    )
    .unwrap();
    assert_eq!(light.app["net-ethernet"], hex("#1f7a4d"));
    assert_eq!(dark.app["net-ethernet"], hex("#4cc38a"));
    for theme in [&light, &dark] {
        let label = theme.app["on-brand-band"];
        assert!(contrast(label, theme.app["brand-band"]) >= 4.5);
        assert!(
            [Role::Text, Role::OnAccent]
                .iter()
                .any(|role| theme.color(*role) == label),
            "the label is one of the palette's inks"
        );
    }
    assert_eq!(light.app.len(), 4, "three colors and one label");
}

#[test]
fn high_contrast_boosts_an_app_color_unless_it_wrote_its_own() {
    let mut pack = app_colors_pack();
    for appearance in [Appearance::Light, Appearance::Dark] {
        let theme = resolve(
            &pack,
            &Prefs {
                appearance,
                high_contrast: true,
                ..Prefs::default()
            },
        )
        .unwrap();
        let surface = theme.color(Role::Surface);
        assert!(contrast(theme.app["trend-up"], surface) + 1e-9 >= 7.0);
        for ground in [Role::Surface, Role::SurfaceSunken] {
            assert!(contrast(theme.app["net-ethernet"], theme.color(ground)) + 1e-9 >= 4.5);
        }
        assert!(contrast(theme.app["on-brand-band"], theme.app["brand-band"]) + 1e-9 >= 7.0);
    }
    pack.colors.get_mut("trend-up").unwrap().high_contrast_light = Some(hex("#0f7b3f"));
    let strong = Prefs {
        high_contrast: true,
        ..Prefs::default()
    };
    assert_eq!(
        resolve(&pack, &strong).unwrap().app["trend-up"],
        hex("#0f7b3f")
    );
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert!(
        problems.iter().any(
            |p| p.starts_with("high-contrast-light: trend-up on surface is ")
                && p.contains("needs 7.0:1")
        ),
        "{problems:?}"
    );
}

#[test]
fn an_app_color_that_misses_names_the_nearest_value_and_the_graphic_way_out() {
    let mut pack = app_colors_pack();
    pack.colors.get_mut("trend-up").unwrap().light = hex("#7fbf9f");
    let missed = |pack: &Pack| {
        check(pack)
            .into_iter()
            .find(|p| p.appearance == "light" && p.message.starts_with("trend-up on surface "))
    };
    let message = missed(&pack).expect("trend-up misses on surface").message;
    assert!(
        message.ends_with("; if it carries no text, declare use: graphic (3:1)"),
        "{message}"
    );
    let nearest = message
        .split_once("; trend-up ")
        .and_then(|(_, tail)| tail.split_once(" is the nearest that passes"))
        .map(|(value, _)| hex(value))
        .expect(&message);
    pack.colors.get_mut("trend-up").unwrap().light = nearest;
    assert_eq!(missed(&pack), None, "the suggested value passes");
}

#[test]
fn a_fill_under_an_unreadable_label_names_the_nearest_fill() {
    let mut pack = app_colors_pack();
    let band = pack.colors.get_mut("brand-band").unwrap();
    band.light = hex("#9ec5ff");
    band.on_color = Some(LabelColor::Both(hex("#ffffff")));
    let missed = |pack: &Pack| {
        check(pack).into_iter().find(|p| {
            p.appearance == "light"
                && p.message
                    .starts_with("on-brand-band #ffffff on brand-band ")
        })
    };
    let message = missed(&pack).expect("the label misses").message;
    let nearest = message
        .rsplit_once("; brand-band ")
        .and_then(|(_, tail)| tail.strip_suffix(" is the nearest that passes"))
        .map(hex)
        .expect(&message);
    pack.colors.get_mut("brand-band").unwrap().light = nearest;
    assert_eq!(missed(&pack), None, "the suggested fill passes");
}

#[test]
fn check_refuses_app_color_names_surfaces_and_labels_it_cannot_honor() {
    let mut pack = app_colors_pack();
    let mut extra: BTreeMap<String, AppColor> = serde_json::from_value(serde_json::json!({
        "accent": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic" },
        "on-band": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic" },
        "Trend_Down": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic" },
        "home-mode": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic", "on": ["paper"] },
        "rail-mode": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic", "on": ["shell"] },
        "ink-mode": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic", "on": ["text", "neutral-soft"] },
        "series-up": { "light": "#1f7a4d", "dark": "#4cc38a", "use": "graphic", "on-color": "#ffffff" }
    }))
    .unwrap();
    pack.colors.append(&mut extra);
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    for expected in [
        "theme: color accent is a role; name it for what it marks",
        "theme: color on-band: on- names a fill's label and is made for each fill",
        "theme: color Trend_Down must be a kebab-case name",
        "theme: color home-mode is on paper, which is not a role",
        "theme: color rail-mode is on shell, which only the host draws on",
        "theme: color ink-mode is on text, which is no opaque ground; use canvas, a surface or a soft fill",
        "theme: color ink-mode is on neutral-soft, which is no opaque ground; use canvas, a surface or a soft fill",
        "theme: color series-up: on-color labels a fill only",
    ] {
        assert!(
            problems.contains(&expected.to_string()),
            "{expected}: {problems:?}"
        );
    }
    for index in 0..APP_COLOR_LIMIT {
        pack.colors.insert(
            format!("series-{index}"),
            pack.colors["net-ethernet"].clone(),
        );
    }
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert!(
        problems
            .iter()
            .any(|p| p.ends_with("app colors; a theme names at most 32")),
        "{problems:?}"
    );
    assert!(
        serde_json::from_value::<AppColor>(
            serde_json::json!({ "light": "#000000", "dark": "#ffffff" })
        )
        .is_err(),
        "use is required"
    );
}

#[test]
fn a_fills_label_may_differ_by_look() {
    let pack = |label: serde_json::Value| -> Result<Pack, serde_json::Error> {
        let mut pack = serde_json::to_value(default_pack()).unwrap();
        pack["colors"] = serde_json::json!({
            "band": { "light": "#1d4ed8", "dark": "#a9c7ff", "use": "fill", "on-color": label }
        });
        serde_json::from_value(pack)
    };
    let labels = |pack: &Pack| {
        [Appearance::Light, Appearance::Dark].map(|appearance| {
            let prefs = Prefs {
                appearance,
                ..Prefs::default()
            };
            resolve(pack, &prefs).unwrap().app["on-band"]
        })
    };
    let own = pack(serde_json::json!({ "light": "#fefefe", "dark": "#101010" })).unwrap();
    assert_eq!(labels(&own), [hex("#fefefe"), hex("#101010")]);
    assert_eq!(check(&own), vec![]);
    // A look without one gets the ink that reads, as a fill without any does.
    let light = pack(serde_json::json!({ "light": "#fefefe" })).unwrap();
    let none = labels(&pack(serde_json::json!({})).unwrap());
    assert_eq!(labels(&light), [hex("#fefefe"), none[1]]);
    // The shipped form keeps what it read.
    for pack in [&own, &light] {
        let text = serde_json::to_string(pack).unwrap();
        assert_eq!(&serde_json::from_str::<Pack>(&text).unwrap(), pack);
    }
    // One color for both misses in the look it was not picked for.
    let white = pack(serde_json::json!("#ffffff")).unwrap();
    let missed = check(&white);
    assert!(
        missed.iter().any(|p| p.appearance == "dark"
            && matches!(&p.about, About::Pair { ink, ground, .. } if ink == "on-band" && ground == "band")),
        "{missed:?}"
    );
    let error = pack(serde_json::json!({ "drak": "#ffffff" })).unwrap_err();
    assert!(error.to_string().contains("colors.band"), "{error}");
}

#[test]
fn one_color_for_both_looks_is_kept_where_it_shows_and_moved_where_it_does_not() {
    let [light, dark] = [Appearance::Light, Appearance::Dark].map(|appearance| {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        resolve(&default_pack(), &prefs).unwrap()
    });
    let grounds = |theme: &ResolvedTheme| [theme.color(Role::Surface), theme.color(Role::Canvas)];
    let red = hex("#be2440");
    let [surface, canvas] = grounds(&light);
    assert_eq!(fit_status(red, surface, canvas, false), red);
    let [surface, canvas] = grounds(&dark);
    let moved = fit_status(red, surface, canvas, true);
    assert!(contrast(moved, surface) >= 4.5 && contrast(moved, canvas) >= 4.5);
    assert!(plane_hue(moved, red) < 25.0, "{}", moved.hex());

    let teal = hex("#0f766e");
    assert_eq!(fit(teal, &grounds(&light), 4.5), teal);
    for ground in grounds(&dark) {
        assert!(contrast(fit(teal, &grounds(&dark), 4.5), ground) >= 4.5);
    }

    let white = hex("#ffffff");
    assert_eq!(
        fit_solid(hex("#1d4ed8"), white, &grounds(&light)),
        hex("#1d4ed8")
    );
    let faint = hex("#8a8a8a");
    let solid = fit_solid(faint, white, &grounds(&light));
    assert!(contrast(white, solid) >= 4.5, "{}", solid.hex());
}

#[test]
fn check_names_every_unknown_and_missing_scale_step() {
    let mut pack = default_pack();
    pack.shape.radius.insert("full".into(), 9999.0);
    pack.typography.scale.remove("xs");
    pack.typography.leading.insert("huge".into(), 60.0);
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    for expected in [
        "theme: shape.radius.full is not a step; use sm, DEFAULT, md, lg, xl, 2xl, 3xl",
        "theme: type.scale has no xs",
        "theme: type.leading.huge is not a step; use xs, sm, base, lg, xl, 2xl, 3xl, 4xl",
    ] {
        assert!(
            problems.contains(&expected.to_string()),
            "{expected}: {problems:?}"
        );
    }
}

#[test]
fn danger_holds_text_contrast_inside_each_lifted_surface() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        for high_contrast in [false, true] {
            let prefs = Prefs {
                appearance,
                high_contrast,
                ..Prefs::default()
            };
            let theme = resolve(&default_pack(), &prefs).unwrap();
            let needed = if high_contrast { 7.0 } else { 4.5 };
            for surface in [Role::SurfaceRaised, Role::SurfaceOverlay] {
                let drawn = Role::Danger.under(surface);
                assert_ne!(drawn, Role::Danger);
                let ratio = contrast(theme.color(drawn), theme.color(surface));
                assert!(
                    ratio + 1e-9 >= needed,
                    "{appearance:?} high_contrast={high_contrast} danger in {}: {ratio:.2}",
                    surface.name()
                );
            }
        }
    }
}

#[test]
fn under_high_contrast_a_separator_stands_off_every_tint_it_sits_on() {
    let tints = [
        Role::AccentSoft,
        Role::DangerSoft,
        Role::SuccessSoft,
        Role::WarningSoft,
        Role::InfoSoft,
        Role::Hue1Soft,
        Role::Hue8Soft,
    ];
    for pack in shipped_packs() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let prefs = Prefs {
                appearance,
                high_contrast: true,
                ..Prefs::default()
            };
            let theme = resolve(&pack, &prefs).unwrap();
            let line = theme.color(Role::Line);
            let text = theme.color(Role::Text);
            for floor in [Role::Surface, Role::Canvas] {
                let floor = theme.color(floor);
                let wash = Rgba([text.0[0], text.0[1], text.0[2], 0x14]);
                for ground in tints
                    .map(|tint| theme.color(tint))
                    .into_iter()
                    .chain([wash])
                {
                    let ratio = contrast(line, over(ground, floor));
                    assert!(
                        ratio >= 3.0 - 1e-9,
                        "{} {appearance:?}: line {ratio:.2}",
                        pack.name
                    );
                }
            }
            // A separator stays lighter than an interactive boundary.
            let surface = theme.color(Role::Surface);
            assert!(contrast(line, surface) < contrast(theme.color(Role::LineStrong), surface));
        }
    }
}

#[test]
fn a_pack_color_is_any_fixed_css_color_and_never_a_role() {
    let pack: Pack = serde_json::from_str(
        r##"{ "name": "c", "version": 1, "appearance": { "light": { "accent": "oklch(0.55 0.2 265)", "danger": "#c00", "text": "rgb(23 32 51)" } } }"##,
    )
    .unwrap();
    let light = &pack.appearance.light;
    assert_eq!(light["danger"], hex("#cc0000"));
    assert_eq!(light["text"], hex("#172033"));
    assert_eq!(
        light["accent"],
        parse_color("oklch(0.55 0.2 265)")
            .map(|c| match c {
                Color::Rgba(rgba) => rgba,
                _ => unreachable!(),
            })
            .unwrap()
    );
    for bad in [
        "surface",
        "light-dark(#fff, #000)",
        "#12345",
        "currentColor",
    ] {
        let source = format!(
            r#"{{ "name": "c", "version": 1, "appearance": {{ "light": {{ "accent": "{bad}" }} }} }}"#
        );
        assert!(serde_json::from_str::<Pack>(&source).is_err(), "{bad}");
    }
}

#[test]
fn a_pack_of_0_41_names_a_declared_face_for_each_generic() {
    let pack: Pack = serde_json::from_str(
        r#"{ "name": "f", "version": 1, "type": { "family": { "sans": "Brand Sans" } } }"#,
    )
    .unwrap();
    assert_eq!(
        pack.typography.family.declared(),
        [Some("Brand Sans"), None, None]
    );
    assert_eq!(check(&complete(pack.clone())), vec![]);
    let mut bad = pack;
    bad.typography.family.mono = "A, B".into();
    assert!(
        check(&complete(bad))
            .iter()
            .any(|problem| problem.message.contains("type.family.mono"))
    );
}

#[test]
fn an_installed_theme_draws_with_its_flaws_and_gives_way_only_when_nothing_can_be_drawn() {
    let default_looks = looks(None);
    let partial = r##"{"name":"brand","version":1,"accent":{"seed":"#0f9d58","derive":true}}"##;
    let brand_looks = looks(Some(partial));
    assert_ne!(
        brand_looks.role(Role::Accent, false, false),
        default_looks.role(Role::Accent, false, false)
    );
    // Made before a pair was required, or for a role this build does not know: still its colors.
    let older = r##"{"name":"older","version":1,"appearance":{
        "light":{"text-muted":"#8f98a8","ribbon":"#112233"}}}"##;
    let kinds: Vec<ProblemKind> = check(&complete(serde_json::from_str(older).unwrap()))
        .iter()
        .map(|problem| problem.kind)
        .collect();
    assert!(!kinds.is_empty() && kinds.iter().all(|kind| *kind == ProblemKind::Flaw));
    assert_eq!(
        looks(Some(older)).role(Role::TextMuted, false, false),
        hex("#8f98a8")
    );
    for unusable in [
        r#"{"name":"later","version":2}"#,
        r#"{"name":"flat","version":1,"space":{"unit":0}}"#,
        "{",
    ] {
        assert_eq!(
            looks(Some(unusable)).palette(false, false),
            default_looks.palette(false, false),
            "{unusable}"
        );
    }
}

#[test]
fn partial_high_contrast_overrides_pin_named_roles_and_boost_the_rest() {
    let pack: Pack = serde_json::from_str(
        r##"{"name":"partial-hc","version":1,"accent":{"seed":"#365cdd","derive":true},"appearance":{
            "high-contrast-light":{"accent":"#10389e"},
            "high-contrast-dark":{"accent":"#b8ccff"}}}"##,
    )
    .unwrap();
    let pack = complete(pack);
    assert_eq!(check(&pack), Vec::new());

    let hc_light = resolve(
        &pack,
        &Prefs {
            appearance: Appearance::Light,
            high_contrast: true,
            ..Prefs::default()
        },
    )
    .unwrap();
    assert_eq!(hc_light.color(Role::Accent), hex("#10389e"));
    // Unpinned roles inherited from normal light are still boosted to AAA (7:1).
    assert!(pair_contrast(&hc_light, Role::TextMuted, Role::Surface) + 1e-9 >= 7.0);

    // An under-contrasting partial high-contrast override is not masked by moving the surface; check catches it.
    let mut weak = pack;
    weak.appearance
        .high_contrast_light
        .as_mut()
        .unwrap()
        .insert("accent".into(), hex("#5b7cfa"));
    let problems = check(&weak);
    assert!(
        problems
            .iter()
            .any(|p| p.appearance == "high-contrast-light" && p.message.starts_with("accent on ")),
        "{problems:?}"
    );
}

#[test]
fn ensure_contrast_falls_back_to_opposite_direction_when_threshold_guesses_short_side() {
    let mid = hex("#767676"); // luminance ~0.181 > 0.18 -> primary walks to black (4.54:1)
    let just_under = Rgba([119, 117, 119, 255]); // luminance ~0.17976 <= 0.18 -> white caps at 4.570, black reaches 4.595
    let chosen = ensure_contrast(just_under, just_under, 4.58);
    assert!(
        contrast(chosen, just_under) >= 4.58,
        "opposite direction reached 4.58:1 ({:.3})",
        contrast(chosen, just_under)
    );
    assert!(contrast(ensure_contrast(mid, mid, 4.54), mid) >= 4.54);
}

#[test]
fn user_accent_solids_hold_readable_hover_and_pressed_states_in_every_look() {
    let base = complete(default_pack());
    for seed in ["#fef08a", "#a3e635", "#38bdf8", "#f472b6", "#1e3a8a"] {
        let accent = Some(hex(seed));
        for high_contrast in [false, true] {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let palette = resolve(
                    &base,
                    &Prefs {
                        appearance,
                        high_contrast,
                        accent,
                        ..Prefs::default()
                    },
                )
                .expect("default pack with user accent resolves");
                let need = if high_contrast { boosted(4.5) } else { 4.5 };
                let knob_need = if high_contrast { boosted(3.0) } else { 3.0 };
                for role in [
                    Role::AccentSolid,
                    Role::AccentSolidHover,
                    Role::AccentSolidPressed,
                ] {
                    let ratio = pair_contrast(&palette, Role::OnAccentSolid, role);
                    assert!(
                        ratio >= need,
                        "seed {seed} ({appearance:?}, hc={high_contrast}) {role:?} vs OnAccentSolid: {ratio:.3} < {need:.3}",
                    );
                }
                let knob_ratio = pair_contrast(&palette, Role::Knob, Role::AccentSolid);
                assert!(
                    knob_ratio >= knob_need,
                    "seed {seed} ({appearance:?}, hc={high_contrast}) Knob vs AccentSolid: {knob_ratio:.3} < {knob_need:.3}",
                );
            }
        }
    }
}

const LOOKS: [(Appearance, bool); 4] = [
    (Appearance::Light, false),
    (Appearance::Dark, false),
    (Appearance::Light, true),
    (Appearance::Dark, true),
];

fn look(pack: &Pack, (appearance, high_contrast): (Appearance, bool)) -> ResolvedTheme {
    let prefs = Prefs {
        appearance,
        high_contrast,
        ..Prefs::default()
    };
    resolve(pack, &prefs).unwrap()
}

/// Each pair on the shell `theme` misses, as `text on shell 3.10`.
fn shell_misses(theme: &ResolvedTheme) -> Vec<String> {
    CONTRAST
        .iter()
        .filter(|(_, ground, _)| *ground == Role::Shell)
        .filter_map(|&(ink, ground, ratio)| {
            let need = if theme.high_contrast {
                boosted(ratio)
            } else {
                f64::from(ratio)
            };
            let actual = pair_contrast(theme, ink, ground);
            (actual + 1e-9 < need).then(|| format!("{} on shell {actual:.2}", ink.name()))
        })
        .collect()
}

#[test]
fn a_theme_that_writes_no_shell_gets_one_that_stands_off_its_canvas_and_reads() {
    let default = default_pack();
    assert_eq!(
        look(&default, LOOKS[0]).color(Role::Shell),
        hex("#e9ebf5"),
        "a step under the light canvas, its tint a little stronger"
    );
    assert_eq!(look(&default, LOOKS[1]).color(Role::Shell), hex("#090c13"));

    let mut packs: Vec<(String, Pack)> = shipped_packs()
        .into_iter()
        .map(|pack| (pack.name.clone(), pack))
        .collect();
    for seed in [
        "#365cdd", "#0f9d58", "#e91e63", "#ff5722", "#f5c518", "#7c3aed", "#00acc1", "#c6f36b",
        "#d32f2f", "#111111",
    ] {
        let pack = serde_json::json!({
            "name": "seed", "version": 1, "accent": { "seed": seed, "derive": true }
        });
        packs.push((
            seed.to_owned(),
            complete(serde_json::from_value(pack).unwrap()),
        ));
    }
    for (light, dark) in [
        ("#ffffff", "#000000"),
        ("#fafafa", "#0a0a0a"),
        ("#fbf7f0", "#1c1a17"),
    ] {
        let mut pack = default_pack();
        pack.appearance.light.insert("canvas".into(), hex(light));
        pack.appearance.dark.insert("canvas".into(), hex(dark));
        packs.push((format!("{light} {dark}"), pack));
    }
    for (name, pack) in &packs {
        assert_eq!(check(pack), vec![], "{name}");
        for which in LOOKS {
            let theme = look(pack, which);
            let place = format!("{name} {which:?}");
            assert_eq!(shell_misses(&theme), Vec::<String>::new(), "{place}");
            let (canvas, shell) = (
                theme.color(Role::Canvas).oklch(),
                theme.color(Role::Shell).oklch(),
            );
            let step = canvas.l - shell.l;
            // Under black there is nothing darker to go to.
            let step = if which.0 == Appearance::Dark && canvas.l < 0.15 {
                -step
            } else {
                step
            };
            assert!(step >= 0.02, "{place}: {step:.3} apart");
            assert!(
                canvas.c > 0.004 || shell.c < 0.004,
                "{place}: a gray canvas has a gray shell, not {:.3}",
                shell.c
            );
        }
    }
}

#[test]
fn a_derived_shell_gives_way_to_the_colors_written_on_it() {
    // Muted text at its minimum on the canvas leaves the shell no step at all; a little room, a
    // part of one. An accent the pack wrote counts too, where a derived one moves instead.
    let shell_under = |role: &str, ratio: f64| {
        let mut pack = default_pack();
        let canvas = pack.appearance.light["canvas"];
        let ink = ensure_contrast(hex("#9aa3b5"), canvas, ratio);
        pack.appearance.light.insert(role.into(), ink);
        if role == "accent" {
            pack.accent = None;
            let dark = look(&default_pack(), LOOKS[1]).color(Role::Accent);
            pack.appearance.dark.insert(role.into(), dark);
        }
        let theme = look(&pack, LOOKS[0]);
        assert_eq!(shell_misses(&theme), Vec::<String>::new());
        theme.color(Role::Canvas).oklch().l - theme.color(Role::Shell).oklch().l
    };
    for role in ["text-muted", "accent"] {
        let (tight, some, roomy) = (
            shell_under(role, 4.5),
            shell_under(role, 4.7),
            shell_under(role, 5.4),
        );
        assert!(tight < 0.01, "{role}: {tight}");
        assert!(tight < some && some < roomy, "{role}: {some} {roomy}");
        assert!(roomy > 0.03, "{role}: {roomy}");
    }

    // The same in high contrast, against a color pinned there.
    let mut pinned = default_pack();
    pinned.appearance.high_contrast_light =
        Some(BTreeMap::from([("text-muted".into(), hex("#475165"))]));
    let theme = look(&pinned, LOOKS[2]);
    assert_eq!(theme.color(Role::TextMuted), hex("#475165"));
    assert_eq!(shell_misses(&theme), Vec::<String>::new());
}

#[test]
fn a_written_shell_is_held_to_its_pairs_and_fits_the_derived_accent() {
    let mut pack = default_pack();
    pack.appearance.light.insert("shell".into(), hex("#dfe3ee"));
    assert_eq!(
        check(&pack)
            .iter()
            .map(|p| p.to_string())
            .filter(|p| p.contains("accent"))
            .collect::<Vec<_>>(),
        Vec::<String>::new(),
        "the accent the engine makes reads on it"
    );
    // The sidebar takes the keyboard, so its focus ring has to show there.
    pack.appearance.light.insert("focus".into(), hex("#a9b4d8"));
    assert!(
        check(&pack)
            .iter()
            .any(|p| p.message.starts_with("focus on shell is ")),
    );
    pack.appearance.light.remove("focus");
    pack.appearance.light.insert("shell".into(), hex("#b9c0d0"));
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("light: text-muted on shell is ") && p.contains("needs 4.5:1")),
        "{problems:?}"
    );
    assert!(!problems.iter().any(|p| p.starts_with("dark:")));

    // A theme that wrote no shell never hears of one: what misses, misses on its canvas.
    let mut faint = default_pack();
    faint
        .appearance
        .light
        .insert("text-muted".into(), hex("#9aa3b5"));
    let problems: Vec<String> = check(&faint).iter().map(ToString::to_string).collect();
    assert!(problems.iter().any(|p| p.contains("text-muted on canvas")));
    assert!(
        !problems.iter().any(|p| p.contains("shell")),
        "{problems:?}"
    );
}

/// A host theme over the default one, its dark look a lighter, tinted shell round a neutral page.
fn lighter_shell(shell: &str, canvas: &str, surface: &str, line: &str) -> Pack {
    let mut pack = default_pack();
    pack.appearance.dark.extend(
        [
            ("shell", shell),
            ("canvas", canvas),
            ("surface", surface),
            ("surface-raised", "#2a2d31"),
            ("surface-sunken", "#101214"),
            ("line", line),
            ("line-strong", "#7a8089"),
            ("text", "#ecf0f6"),
            ("text-muted", "#afb8c6"),
            ("text-faint", "#858c97"),
        ]
        .map(|(role, value)| (role.into(), hex(value))),
    );
    pack
}

#[test]
fn rows_on_a_ground_show_and_read_on_every_kind_of_shell() {
    let mut light = default_pack();
    light
        .appearance
        .light
        .insert("shell".into(), hex("#ffffff"));
    let packs = [
        default_pack(),
        light,
        lighter_shell("#1e2c43", "#17191c", "#222427", "#33363a"),
        lighter_shell("#24303f", "#16191d", "#212529", "#30353b"),
    ];
    for pack in &packs {
        let shell: Vec<String> = check(pack)
            .into_iter()
            .map(|problem| problem.message)
            .filter(|message| message.contains("shell"))
            .collect();
        assert_eq!(shell, Vec::<String>::new());
        let looks = ThemeLooks::resolve(pack.clone()).unwrap();
        for (appearance, strong) in LOOKS {
            let dark = appearance == Appearance::Dark;
            for ground in [Role::Shell, Role::SurfaceOverlay] {
                let base = looks.role(ground, dark, strong);
                let steps = looks.on_ground(ground, dark, strong);
                let place = format!("{ground:?} {} {appearance:?} {strong}", base.hex());
                let off =
                    [steps.hovered, steps.pressed, steps.selected].map(|row| contrast(row, base));
                assert!(
                    off[0] >= 1.03 && off[0] < off[1] && off[1] < off[2] && off[2] >= 1.12,
                    "{place}: {off:?}"
                );
                // A floating panel's rows carry body text only.
                let inks: &[Role] = if ground == Role::Shell {
                    &[Role::Text, Role::TextMuted]
                } else {
                    &[Role::Text]
                };
                for &ink in inks {
                    let need = if strong { boosted(4.5) } else { 4.5 };
                    let reads = contrast(looks.role(ink, dark, strong), steps.selected);
                    assert!(reads >= need, "{place}: {} {reads:.2}", ink.name());
                }
                let line = contrast(steps.line, base);
                let least = if strong { 2.98 } else { 1.2 };
                assert!(line >= least, "{place}: line {line:.2}");
            }
        }
    }
}

#[test]
fn a_selected_row_keeps_the_hue_of_a_tinted_shell() {
    let pack = lighter_shell("#1e2c43", "#17191c", "#222427", "#33363a");
    let row = ThemeLooks::resolve(pack.clone())
        .unwrap()
        .on_ground(Role::Shell, true, false)
        .selected;
    assert!(distance(row, hex("#304463")) < 1.0, "{}", row.hex());
}

#[test]
fn the_page_card_has_an_edge_only_where_the_shell_does_not_part_from_it() {
    let default = ThemeLooks::resolve(default_pack()).unwrap();
    let line = default.role(Role::Line, false, false);
    assert_eq!(default.page_edge(false, false), Some(line));
    let slate = lighter_shell("#24303f", "#16191d", "#212529", "#30353b");
    let slate = ThemeLooks::resolve(slate).unwrap();
    assert_eq!(slate.page_edge(true, false), None);
    assert_eq!(
        slate.page_edge(true, true),
        Some(slate.role(Role::Line, true, true)),
        "a reader who asked for contrast gets the edge too"
    );
}

/// The default pack and one derived from each of 120 seeds, strong, plain, deep and pale.
fn seeded_packs() -> Vec<(String, Pack)> {
    let mut packs = vec![("default".into(), default_pack())];
    for hue in (0..360).step_by(12) {
        for (saturation, value) in [(0.85, 0.85), (0.6, 0.6), (0.95, 0.45), (0.35, 0.9)] {
            let seed = picked(hue, saturation, value).hex();
            let pack = complete(
                serde_json::from_str(&format!(
                    r##"{{"name":"seeded","version":1,"accent":{{"seed":"{seed}","derive":true}}}}"##
                ))
                .unwrap(),
            );
            packs.push((seed, pack));
        }
    }
    packs
}

/// A seed at a hue angle, a saturation and a value, as a color picker gives it.
fn picked(hue: u16, saturation: f64, value: f64) -> Rgba {
    let channel = |n: f64| {
        let k = (n + f64::from(hue) / 60.0) % 6.0;
        let part = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
        (part * 255.0).round() as u8
    };
    Rgba([channel(5.0), channel(3.0), channel(1.0), 255])
}

#[test]
fn whatever_the_seed_no_reader_takes_two_series_for_one() {
    let mut misses = Vec::new();
    for (seed, pack) in seeded_packs() {
        every(|prefs, look| {
            let theme = resolve(&pack, &prefs).unwrap();
            let label = format!("{seed} {look}");
            assert_eq!(theme.color(Role::Chart1), theme.color(Role::Accent));
            for (at, one) in CHARTS.into_iter().enumerate() {
                let color = theme.color(one);
                for ground in [Role::Surface, Role::Canvas, Role::SurfaceOverlay] {
                    let ratio = contrast(color, theme.color(ground));
                    if ratio < 3.0 {
                        misses.push(format!(
                            "{label}: {} is {ratio:.2}:1 on {}",
                            one.name(),
                            ground.name()
                        ));
                    }
                }
                // Eight colors this dark leave no room to part them all.
                if look == "light high" {
                    continue;
                }
                // The accent is no part of the family and may stand nearer to one under high contrast.
                let near = if prefs.high_contrast { 7.0 } else { 10.0 };
                for other in &CHARTS[at + 1..] {
                    let beside = theme.color(*other);
                    let seen = |cone| distance(color.seen_without(cone), beside.seen_without(cone));
                    for (reader, apart, floor) in [
                        ("any", distance(color, beside), near),
                        ("a red-blind", seen(Cone::Red), ALIKE),
                        ("a green-blind", seen(Cone::Green), ALIKE),
                    ] {
                        if apart < floor {
                            misses.push(format!(
                                "{label}: {} and {} are {apart:.1} apart for {reader} reader",
                                one.name(),
                                other.name()
                            ));
                        }
                    }
                }
            }
        });
    }
    assert_eq!(misses, Vec::<String>::new());
}

#[test]
fn a_chart_color_reads_as_text_in_a_code_block_whatever_the_seed() {
    for (seed, pack) in seeded_packs() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for (high_contrast, needed) in [(false, 4.5), (true, 7.0)] {
                let prefs = Prefs {
                    appearance,
                    high_contrast,
                    ..Prefs::default()
                };
                let theme = resolve(&pack, &prefs).unwrap();
                let color = |role| theme.color(role);
                let Rgba([r, g, b, _]) = color(Role::Text);
                let wash = |floor| over(Rgba([r, g, b, 15]), color(floor));
                let tint = |soft| over(color(soft), color(Role::Surface));
                let grounds = [
                    ("a block on surface", wash(Role::Surface)),
                    ("a block on canvas", wash(Role::Canvas)),
                    ("a marked line", tint(Role::AccentSoft)),
                    ("an added line", tint(Role::SuccessSoft)),
                    ("a removed line", tint(Role::DangerSoft)),
                ];
                for series in CHARTS {
                    let read = color(series.as_text());
                    for (ground, under) in grounds {
                        let ratio = contrast(read, under);
                        assert!(
                            ratio >= needed,
                            "{seed} {appearance:?}: {} as text is {ratio:.2}:1 on {ground}",
                            series.name()
                        );
                    }
                    if grounds
                        .iter()
                        .all(|&(_, under)| contrast(color(series), under) >= needed)
                    {
                        assert_eq!(read, color(series), "{seed}: moved without need");
                    }
                }
            }
        }
    }
}

#[test]
fn a_written_series_stays_and_the_derived_ones_part_from_it() {
    let mut pack = default_pack();
    let written = [
        (Role::Chart2, hex("#db5a33")),
        (Role::Chart3, hex("#1d7266")),
    ];
    for (role, color) in written {
        pack.appearance.light.insert(role.name().into(), color);
    }
    let theme = resolve(&pack, &Prefs::default()).unwrap();
    for (role, color) in written {
        assert_eq!(theme.color(role), color);
        for other in CHARTS.into_iter().filter(|&other| other != role) {
            for cone in [Cone::Red, Cone::Green] {
                let beside = theme.color(other).seen_without(cone);
                let apart = distance(color.seen_without(cone), beside);
                let (one, other) = (role.name(), other.name());
                assert!(apart >= ALIKE, "{one} and {other} are {apart:.1} apart");
            }
        }
    }
}

#[test]
fn advice_names_written_chart_colors_a_color_blind_reader_takes_for_one() {
    let told = |pack: &Pack| -> Vec<String> {
        advise(pack)
            .iter()
            .map(ToString::to_string)
            .filter(|line| line.contains("-blind"))
            .collect()
    };
    let mut pack = default_pack();
    assert_eq!(told(&pack), Vec::<String>::new());
    pack.appearance
        .light
        .insert("chart-2".into(), hex("#8a6a00"));
    pack.appearance
        .light
        .insert("chart-3".into(), hex("#b04a00"));
    let lines = told(&pack);
    assert!(
        lines.iter().any(
            |line| line.starts_with("chart-2 and chart-3 look like one color to a ")
                && line.contains("green-blind reader in light")
        ),
        "{lines:?}"
    );
}

/// Degrees between two colors' hues.
fn plane_hue(a: Rgba, b: Rgba) -> f64 {
    derive::apart(a.oklch().h, b.oklch().h)
}

#[test]
fn a_page_that_names_the_shell_is_told_what_to_paint_with() {
    for text in ["shell", "shell/40", "color-mix(in oklab, shell, red)"] {
        let message = parse_color(text).unwrap_err().to_string();
        assert!(message.contains("belongs to the host's theme"), "{message}");
        assert!(message.contains("background out"), "{message}");
        assert!(message.contains("'surface'"), "{message}");
    }
    assert!(!Role::Shell.authorable() && Role::Shell.host_only());
    assert!(Role::Canvas.authorable() && !Role::Canvas.host_only());
}

#[test]
fn text_is_proven_on_every_fill_and_floor_it_is_drawn_on() {
    let problems = |role: &str, color: &str| -> Vec<String> {
        let mut pack = default_pack();
        pack.appearance.light.insert(role.into(), hex(color));
        check(&pack).iter().map(ToString::to_string).collect()
    };
    for soft in ["accent", "danger", "success", "warning", "info"] {
        let soft = format!("{soft}-soft");
        let found = problems(&soft, "#401010");
        // The fill is what is out of step, so the fill is what gets a value.
        assert!(
            found.iter().any(|problem| {
                problem.starts_with(&format!("light: text on {soft} is "))
                    && problem.contains(&format!("needs 4.5:1; {soft} #"))
            }),
            "{soft}: {found:?}"
        );
    }
    for floor in ["surface-raised", "surface-sunken"] {
        let found = problems(floor, "#c3cad6");
        assert!(
            found
                .iter()
                .any(|problem| problem.starts_with(&format!("light: text-muted on {floor} is "))),
            "{floor}: {found:?}"
        );
    }
    let mut pack = default_pack();
    pack.accent = None;
    pack.appearance
        .light
        .insert("accent".into(), hex("#365cdd"));
    pack.appearance.dark.insert("accent".into(), hex("#5c7ff0"));
    pack.appearance
        .dark
        .insert("surface-raised".into(), hex("#343d50"));
    let found: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert!(
        found
            .iter()
            .any(|problem| problem.starts_with("dark: accent on surface-raised is ")),
        "{found:?}"
    );
}

#[test]
fn advice_names_grounds_that_look_the_same_or_step_down_in_dark() {
    let advice = |look: &str, colors: &[(&str, &str)]| -> Vec<String> {
        let mut pack = default_pack();
        let set = match look {
            "light" => &mut pack.appearance.light,
            _ => &mut pack.appearance.dark,
        };
        for (role, color) in colors {
            set.insert((*role).into(), hex(color));
        }
        let lines = advise(&pack)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        lines
            .into_iter()
            .filter(|line| line.contains("the same") || line.contains("hole"))
            .collect()
    };
    assert_eq!(
        advice("light", &[("canvas", "#ffffff")]),
        ["surface and canvas look the same in light, so a card shows only by its edge"]
    );
    assert_eq!(
        advice("dark", &[("canvas", "#181d28"), ("surface", "#0f131a")]),
        ["surface is darker than canvas in dark, so a card looks like a hole"]
    );
    assert_eq!(
        advice("dark", &[("surface-raised", "#0f131a")]),
        ["surface-raised is darker than surface in dark, so a card looks like a hole"]
    );
    // A light page may well be whiter than what is set into it.
    assert_eq!(
        advice("light", &[("canvas", "#ffffff"), ("surface", "#f1f3f8")]),
        Vec::<String>::new()
    );
}

#[test]
fn advice_names_the_text_that_flattens_a_derived_ground() {
    let mut pack = default_pack();
    let raised = pack.appearance.dark["surface-raised"];
    let faint = ensure_contrast(hex("#3a4150"), raised, 3.0);
    pack.appearance.dark.insert("text-faint".into(), faint);
    assert_eq!(check(&pack), vec![]);
    let flat = "surface-overlay stays close to surface-raised in dark so that text-faint reads on it; make text-faint lighter to leave it room";
    let lines =
        |advice: Vec<Advice>| -> Vec<String> { advice.iter().map(ToString::to_string).collect() };
    assert_eq!(lines(advise(&pack)), [flat]);
    // An overlay the theme wrote itself was not moved by anything.
    pack.appearance
        .dark
        .insert("surface-overlay".into(), raised);
    assert_eq!(lines(advise(&pack)), Vec::<String>::new());

    // The ground around pages is the host's to hear about.
    let mut pack = default_pack();
    let canvas = pack.appearance.light["canvas"];
    let muted = ensure_contrast(hex("#9aa3b5"), canvas, 4.5);
    pack.appearance.light.insert("text-muted".into(), muted);
    assert_eq!(lines(advise(&pack)), Vec::<String>::new());
    let told = lines(advise_host(&pack));
    assert!(
        matches!(&told[..], [line] if line.starts_with("shell stays close to canvas in light")
            && line.ends_with("; make text-muted darker to leave it room")),
        "{told:?}"
    );
    pack.appearance.light.insert("shell".into(), canvas);
    assert_eq!(
        lines(advise_host(&pack)),
        ["shell and canvas look the same in light, so a page shows only by its edge"]
    );
    assert_eq!(advise_host(&default_pack()), vec![]);
}

#[test]
fn what_is_wrong_in_a_theme_file_is_named_with_its_place() {
    let why = |body: &str| {
        let text = format!(r#"{{ "name": "t", "version": 1, {body} }}"#);
        serde_json::from_str::<Pack>(&text).unwrap_err().to_string()
    };
    for (body, place) in [
        (
            r##""appearance": { "light": { "line": "#fffff" } }"##,
            "light.line: #fffff is not a hex color",
        ),
        (
            r##""appearance": { "high-contrast-dark": { "text": "surface" } }"##,
            "high-contrast-dark.text: a theme color is a fixed CSS color",
        ),
        (
            r##""appearance": { "dark": { "canvas": 12 } }"##,
            "dark.canvas: invalid type",
        ),
        (
            r##""appearance": { "drak": {} }"##,
            "unknown look drak; use light, dark, ",
        ),
        (
            r##""colors": { "trend": { "light": "#0f7b3f", "dark": "#5bd28", "use": "text" } }"##,
            "colors.trend.dark: #5bd28 is not a hex color",
        ),
        (
            r##""colors": { "trend": { "light": "#0f7b3f", "use": "text" } }"##,
            "colors.trend: missing field `dark`",
        ),
        (
            r##""accent": { "seed": "#36", "derive": true }"##,
            "accent.seed: #36 is not a hex color",
        ),
    ] {
        let message = why(body);
        assert!(message.starts_with(place), "{message}");
    }

    let mut pack = default_pack();
    for role in ["canvass", "shel", "paper", "line-on-raised"] {
        pack.appearance.light.insert(role.into(), hex("#ffffff"));
    }
    let problems: Vec<String> = check(&pack).iter().map(ToString::to_string).collect();
    assert_eq!(
        problems,
        [
            "light: unknown role canvass; did you mean canvas?",
            "light: line-on-raised is derived from line; a theme does not write it",
            "light: unknown role paper",
            "light: unknown role shel; did you mean shell?",
        ]
    );
}

/// A page shown as a sheet or a float stands on the overlay: what shows on `canvas` shows there.
#[test]
fn what_stands_on_a_page_stands_on_a_floating_one() {
    let mut packs: Vec<(String, Pack)> = shipped_packs()
        .map(|pack| (pack.name.clone(), pack))
        .to_vec();
    packs.extend(seeded_packs().into_iter().step_by(12));
    assert!(packs.len() >= 12);
    for (name, pack) in &packs {
        every(|prefs, look| {
            let theme = resolve(pack, &prefs).unwrap();
            for &(role, _, ratio) in CONTRAST.iter().filter(|(_, on, _)| *on == Role::Canvas) {
                let there = role.under(Role::SurfaceOverlay);
                let needed = if role == Role::Selection {
                    SELECTION_FLOOR
                } else if role == Role::NeutralSoft || !prefs.high_contrast {
                    f64::from(ratio)
                } else {
                    boosted(ratio)
                };
                let actual = pair_contrast(&theme, there, Role::SurfaceOverlay);
                assert!(
                    actual + 1e-9 >= needed,
                    "{name} {look}: {} is {actual:.2}:1, needs {needed}:1",
                    there.name()
                );
            }
        });
        assert_eq!(check(pack), vec![], "{name}");
    }
}

#[test]
fn an_overlay_gives_way_to_a_written_color_and_never_the_color_to_it() {
    let mut pack = default_pack();
    let dark = &mut pack.appearance.dark;
    let written = ensure_contrast(hex("#2563eb"), dark["surface-raised"], 4.5);
    dark.insert("accent".into(), written);
    let prefs = Prefs {
        appearance: Appearance::Dark,
        ..Prefs::default()
    };
    let theme = resolve(&pack, &prefs).unwrap();
    assert_eq!(theme.color(Role::Accent), written);
    assert!(contrast(written, theme.color(Role::SurfaceOverlay)) >= 4.5);
    assert_eq!(check(&pack), vec![]);
}

#[test]
fn a_written_color_moves_in_high_contrast_alone_until_every_pair_holds() {
    let mut pack = default_pack();
    let written = [(Role::Hue2, "#0d8a7f"), (Role::AccentSolid, "#7c8cf0")];
    for (role, color) in written {
        pack.appearance.light.insert(role.name().into(), hex(color));
    }
    let light = resolve(&pack, &Prefs::default()).unwrap();
    let strong = Prefs {
        high_contrast: true,
        ..Prefs::default()
    };
    let strong = resolve(&pack, &strong).unwrap();
    for (role, color) in written {
        assert_eq!(light.color(role), hex(color));
        assert_ne!(strong.color(role), hex(color), "{}", role.name());
        if role == Role::AccentSolid {
            assert_eq!(strong.color(role), strong.color(Role::Accent));
        } else {
            let [was, now] = [light.color(role), strong.color(role)].map(Rgba::oklch);
            assert!((was.h - now.h).abs() < 2.0, "{}", role.name());
        }
    }
    assert_eq!(check_high_contrast(&pack), vec![]);
    // One written for that look is its author's, and `check` proves it.
    let own = Colors::from([("hue-2".to_owned(), hex("#0d8a7f"))]);
    pack.appearance.high_contrast_light = Some(own);
    assert!(
        check(&pack)
            .iter()
            .any(|problem| problem.message.starts_with("hue-2 on "))
    );
}

#[test]
fn high_contrast_holds_every_pair_whatever_the_seed() {
    let shipped = shipped_packs().map(|pack| (pack.name.clone(), pack));
    for (name, pack) in shipped.into_iter().chain(seeded_packs()) {
        assert_eq!(check_high_contrast(&pack), vec![], "{name}");
    }
}

#[test]
fn only_a_written_text_or_line_moves_a_ground_and_never_onto_its_neighbor() {
    use Role::{Canvas, Surface, SurfaceRaised, SurfaceSunken};
    const MOVING: [Role; 5] = [
        Role::Text,
        Role::TextMuted,
        Role::TextFaint,
        Role::Line,
        Role::LineStrong,
    ];
    let pack = default_pack();
    for (defaults, dark) in [
        (&pack.appearance.light, false),
        (&pack.appearance.dark, true),
    ] {
        let mut moved = 0;
        for role in Role::ALL.iter().filter(|role| !role.is_ground()) {
            for step in 0..=50 {
                let tone = Oklch {
                    l: f64::from(step) / 50.0,
                    c: 0.0,
                    h: 0.0,
                }
                .rgba(255);
                let written = Colors::from([(role.name().to_owned(), tone)]);
                let given = give_way(defaults, &written, dark);
                let ground = |ground: Role| {
                    let given = given.iter().find(|given| given.role == ground);
                    given.map_or(defaults[ground.name()], |given| given.color)
                };
                let about = format!("{} {} dark {dark}", role.name(), tone.hex());
                for (over, under) in [
                    (Surface, Canvas),
                    (Surface, SurfaceSunken),
                    (SurfaceRaised, Surface),
                ] {
                    let was = defaults[over.name()].oklch().l - defaults[under.name()].oklch().l;
                    let now = ground(over).oklch().l - ground(under).oklch().l;
                    // Half, but for the rounding to a hex color.
                    assert!(now >= was / 2.0 - 0.002, "{about}: {over:?} on {under:?}");
                }
                let grounds = [Canvas, Surface, SurfaceRaised, SurfaceSunken];
                let own = grounds
                    .iter()
                    .all(|&role| ground(role) == defaults[role.name()]);
                assert!(own || MOVING.contains(role), "{about}");
                moved += usize::from(!own);
            }
        }
        assert!(moved > 0, "dark {dark}");
    }
}
