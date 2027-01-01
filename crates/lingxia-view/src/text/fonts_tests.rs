use super::*;
use parley::fontique::{Blob, CollectionOptions};
use parley::{GenericFamily as Generic, LayoutContext, StyleProperty};

#[test]
fn han_is_keyed_by_locale() {
    let hani = Script::from_bytes(*b"Hani");
    let defaults = |lang: &str| {
        keys(lang)
            .into_iter()
            .map(|(s, l)| {
                let key = FallbackKey::new(s, l.as_ref());
                (
                    key.script(),
                    key.is_default(),
                    key.locale_str().map(str::to_owned),
                )
            })
            .collect::<Vec<_>>()
    };
    assert!(defaults("zh-Hans").contains(&(hani, true, Some("zh-CN".into()))));
    assert!(defaults("zh-Hant").contains(&(hani, false, Some("zh-TW".into()))));
    assert!(defaults("ja").contains(&(hani, false, Some("ja".into()))));
    assert!(defaults("ja").contains(&(Script::from_bytes(*b"Kana"), true, None)));
    assert_eq!(
        defaults("und-Zsye"),
        [(Script::from_bytes(*b"Zsye"), true, None)]
    );
}

/// Shapes Latin from the generic family and Han only through the installed fallback.
#[test]
fn mixed_latin_and_han_have_no_notdef() {
    let latin = Path::new("/System/Library/Fonts/Supplemental/Arial.ttf");
    let han_dir = Path::new("/System/Library/Fonts");
    if !latin.exists() || !han_dir.join("Hiragino Sans GB.ttc").exists() {
        eprintln!("skipped: host fonts unavailable");
        return;
    }
    let shape = |install: bool| {
        let mut fonts = FontContext {
            collection: Collection::new(CollectionOptions {
                shared: false,
                system_fonts: false,
            }),
            source_cache: Default::default(),
        };
        let data = std::fs::read(latin).unwrap();
        let (family, _) = fonts
            .collection
            .register_fonts(Blob::new(std::sync::Arc::new(data)), None)
            .remove(0);
        fonts
            .collection
            .set_generic_families(GenericFamily::SansSerif, std::iter::once(family));
        // Android's system scan registers every face; only the fallback mapping is under test.
        let han = std::fs::read(han_dir.join("Hiragino Sans GB.ttc")).unwrap();
        fonts
            .collection
            .register_fonts(Blob::new(std::sync::Arc::new(han)), None);
        if install {
            let family = family_name(&han_dir.join("Hiragino Sans GB.ttc"), 0).unwrap();
            SystemFonts::from_families(vec![("zh-Hans".into(), family)], None)
                .apply(&mut fonts.collection);
        }
        let mut layouts = LayoutContext::<()>::new();
        let text = "Hello 你好";
        let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
        builder.push_default(Generic::SansSerif);
        builder.push_default(StyleProperty::Locale(locale("zh-Hans-CN")));
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        let mut glyphs = Vec::new();
        for line in layout.lines() {
            for item in line.items() {
                if let parley::PositionedLayoutItem::GlyphRun(run) = item {
                    glyphs.extend(run.glyphs().map(|g| g.id));
                }
            }
        }
        glyphs
    };
    assert!(
        shape(false).contains(&0),
        "the fixture must need the fallback"
    );
    let glyphs = shape(true);
    assert_eq!(glyphs.len(), 8);
    assert!(!glyphs.contains(&0), "{glyphs:?}");
}

/// A fallback face given by file is registered and keys its language, so Han text has no tofu
/// even where the system collection does not expose the face.
#[test]
fn a_fallback_face_by_file_shapes_han() {
    let han = Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc");
    if !han.exists() {
        eprintln!("skipped: host fonts unavailable");
        return;
    }
    let mut fonts = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: Default::default(),
    };
    SystemFonts::from_files(vec![(
        "zh-Hans".into(),
        han.to_path_buf(),
        "HiraginoSansGB-W3".into(),
    )])
    .apply(&mut fonts.collection);
    let mut layouts = LayoutContext::<()>::new();
    let text = "首页";
    let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
    builder.push_default(Generic::SansSerif);
    builder.push_default(StyleProperty::Locale(locale("zh-Hans-CN")));
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let mut glyphs = 0;
    for line in layout.lines() {
        for item in line.items() {
            if let parley::PositionedLayoutItem::GlyphRun(run) = item {
                for glyph in run.glyphs() {
                    assert_ne!(glyph.id, 0, "no notdef glyphs");
                    glyphs += 1;
                }
            }
        }
    }
    assert_eq!(glyphs, 2);
}

/// Every face of a collection gets its `hvgl` record renamed and nothing else, and the renamed
/// directory stays sorted.
#[test]
fn hide_hvgl_renames_the_record_in_every_face() {
    fn face(tags: &[&[u8; 4]]) -> Vec<u8> {
        let mut face = vec![0, 1, 0, 0];
        face.extend((tags.len() as u16).to_be_bytes());
        face.extend([0; 6]);
        for tag in tags {
            face.extend(*tag);
            face.extend([0; 12]);
        }
        face
    }
    let faces = [
        face(&[b"cmap", b"head", b"hvgl", b"name"]),
        face(&[b"glyf", b"head"]),
    ];
    let mut data = b"ttcf".to_vec();
    data.extend([0, 1, 0, 0]);
    data.extend((faces.len() as u32).to_be_bytes());
    let mut offset = 12 + 4 * faces.len();
    for face in &faces {
        data.extend((offset as u32).to_be_bytes());
        offset += face.len();
    }
    for face in &faces {
        data.extend(face);
    }
    let tags = |data: &[u8], at: usize, count: usize| -> Vec<[u8; 4]> {
        (0..count)
            .map(|i| data[at + 12 + 16 * i..][..4].try_into().unwrap())
            .collect()
    };
    let before = data.clone();
    super::hide_hvgl(&mut data);
    let first = 12 + 4 * faces.len();
    let renamed = tags(&data, first, 4);
    assert_eq!(renamed, [*b"cmap", *b"head", super::HIDDEN_HVGL, *b"name"]);
    assert!(renamed.is_sorted());
    assert_eq!(tags(&data, first + faces[0].len(), 2), [*b"glyf", *b"head"]);
    let changed = before.iter().zip(&data).filter(|(a, b)| a != b).count();
    assert_eq!(changed, 1, "only the tag's last byte differs");
}

/// A face whose outlines live only in `hvgl` registers by file, shapes Han from its own tables
/// and draws through the platform's outlines.
#[test]
fn an_hvgl_face_shapes_and_draws_through_platform_outlines() {
    use crate::text::outlines;
    use kurbo::Shape;
    let path = Path::new(
        "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc",
    );
    let Ok(data) = std::fs::read(path) else {
        eprintln!("skipped: no PingFang UI on this host");
        return;
    };
    assert!(postscript_name(&data, 0).is_some());
    // CoreText names an instance of the variable face, not the face the file lists.
    let postscript = "PingFangSC-Regular".to_owned();
    outlines::outline_squares();
    let mut fonts = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: Default::default(),
    };
    SystemFonts::from_files(vec![("zh-Hans".into(), path.to_path_buf(), postscript)])
        .apply(&mut fonts.collection);
    let mut layouts = LayoutContext::<()>::new();
    let text = "首页轻输语";
    let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
    builder.push_default(Generic::SansSerif);
    builder.push_default(StyleProperty::Locale(locale("zh-Hans-CN")));
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let mut drawn = 0;
    for line in layout.lines() {
        for item in line.items() {
            if let parley::PositionedLayoutItem::GlyphRun(run) = item {
                let font = run.run().font().clone();
                assert!(
                    outlines::external(&font),
                    "PingFang UI outlines through the platform"
                );
                assert!(
                    outlines::files().contains_key(&font.data.id()),
                    "the platform is told its file"
                );
                let glyphs: Vec<_> = run
                    .glyphs()
                    .map(|g| crate::text::Glyph {
                        id: g.id,
                        x: g.x,
                        y: g.y,
                    })
                    .collect();
                assert!(glyphs.iter().all(|g| g.id != 0), "no notdef glyphs");
                let path = outlines::run_path(&font, 16.0, &[], 0.0, false, &glyphs).unwrap();
                assert!(path.bounding_box().width() > 0.0);
                drawn += glyphs.len();
            }
        }
    }
    assert_eq!(drawn, 5);
}

// Encoding a 600-glyph run of platform-outlined Han again, as every frame that draws it does.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib outlined_run -- --ignored --nocapture"]
fn outlined_run_cost() {
    use crate::text::outlines;
    let path = Path::new(
        "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc",
    );
    if std::fs::read(path).is_err() {
        eprintln!("skipped: no PingFang UI on this host");
        return;
    }
    outlines::outline_squares();
    let mut fonts = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: Default::default(),
    };
    SystemFonts::from_files(vec![(
        "zh-Hans".into(),
        path.to_path_buf(),
        "PingFangSC-Regular".to_owned(),
    )])
    .apply(&mut fonts.collection);
    let mut layouts = LayoutContext::<()>::new();
    let text = "首页轻输语设置消息通知".repeat(60);
    let mut builder = layouts.ranged_builder(&mut fonts, &text, 1.0, true);
    builder.push_default(Generic::SansSerif);
    builder.push_default(StyleProperty::Locale(locale("zh-Hans-CN")));
    let mut layout = builder.build(&text);
    layout.break_all_lines(None);
    let runs: Vec<_> = layout
        .lines()
        .flat_map(|line| line.items().collect::<Vec<_>>())
        .filter_map(|item| match item {
            parley::PositionedLayoutItem::GlyphRun(run) => Some((
                run.run().font().clone(),
                run.glyphs()
                    .map(|g| crate::text::Glyph {
                        id: g.id,
                        x: g.x,
                        y: g.y,
                    })
                    .collect::<Vec<_>>(),
            )),
            _ => None,
        })
        .collect();
    let encode = || {
        for (font, glyphs) in &runs {
            outlines::run_path(font, 16.0, &[], 0.0, false, glyphs).unwrap();
        }
    };
    encode();
    let started = std::time::Instant::now();
    for _ in 0..50 {
        encode();
    }
    println!(
        "600 outlined glyphs, encoded again: {} us",
        started.elapsed().as_micros() / 50
    );
}

#[test]
fn ui_sans_prefers_the_first_installed_family_and_keeps_the_old_fallback() {
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: false,
    });
    let [first, second] = [
        include_bytes!("../session/tests/wide.ttf").to_vec(),
        include_bytes!("../session/tests/star.ttf").to_vec(),
    ]
    .map(|data| collection.register_fonts(Blob::new(std::sync::Arc::new(data)), None)[0].0);
    let preferred = collection.family_name(first).unwrap().to_owned();
    let fallback = collection.family_name(second).unwrap().to_owned();
    let sans = GenericFamily::SansSerif;
    collection.set_generic_families(sans, std::iter::once(second));
    SystemFonts::default()
        .with_ui_sans(&["Missing", &preferred, &fallback])
        .apply(&mut collection);
    assert_eq!(
        collection.generic_families(sans).collect::<Vec<_>>(),
        [first, second]
    );
    for family in [GenericFamily::SystemUi, GenericFamily::UiSansSerif] {
        assert_eq!(collection.generic_families(family).next(), Some(first));
    }
}

/// A generic family named by file is the default face where no system collection has one.
#[test]
fn a_generic_family_by_file_is_the_default_face() {
    let path = Path::new("/System/Library/Fonts/Supplemental/Arial.ttf");
    let Ok(data) = std::fs::read(path) else {
        eprintln!("skipped: host fonts unavailable");
        return;
    };
    let postscript = postscript_name(&data, 0).expect("Arial has a PostScript name");
    let mut fonts = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: Default::default(),
    };
    assert!(
        fonts
            .collection
            .generic_families(GenericFamily::SansSerif)
            .next()
            .is_none()
    );
    SystemFonts::default()
        .with_generic(
            GenericFamily::SansSerif,
            path.to_path_buf(),
            postscript.clone(),
        )
        .with_generic(
            GenericFamily::SansSerif,
            path.to_path_buf(),
            "Missing-Regular".into(),
        )
        .apply(&mut fonts.collection);
    let ids: Vec<_> = fonts
        .collection
        .generic_families(GenericFamily::SansSerif)
        .collect();
    assert_eq!(ids.len(), 1, "the missing face is skipped");
    let mut layouts = LayoutContext::<()>::new();
    let text = "Home";
    let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
    builder.push_default(Generic::SansSerif);
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let glyphs: Vec<u32> = layout
        .lines()
        .flat_map(|line| line.items().collect::<Vec<_>>())
        .filter_map(|item| match item {
            parley::PositionedLayoutItem::GlyphRun(run) => {
                Some(run.glyphs().map(|g| g.id).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(glyphs.len(), 4);
    assert!(glyphs.iter().all(|id| *id != 0), "no notdef glyphs");
}

/// An emoji-presentation character takes a colour face the configuration keys `und-Zsye`, as
/// OHOS does, over a symbols face listed first; with no colour face, the symbols face.
#[test]
fn emoji_presentation_prefers_a_configured_colour_face() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/session/tests");
    let face = |file: &str| {
        let path = tests.join(file);
        let name = postscript_name(&std::fs::read(&path).unwrap(), 0).unwrap();
        (path, name)
    };
    let (mono, colour) = (face("star.ttf"), face("sbix.ttf"));
    let drawn_by = |faces: &[&(std::path::PathBuf, String)]| {
        let mut fonts = FontContext {
            collection: Collection::new(CollectionOptions {
                shared: false,
                system_fonts: false,
            }),
            source_cache: Default::default(),
        };
        SystemFonts::from_files(
            faces
                .iter()
                .enumerate()
                .map(|(i, (path, name))| {
                    let tag = if i == 0 { "und-Zsym" } else { "und-Zsye" };
                    (tag.into(), path.clone(), name.clone())
                })
                .collect(),
        )
        .apply(&mut fonts.collection);
        let mut layouts = LayoutContext::<()>::new();
        let text = "\u{2B50}";
        let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
        builder.push_default(Generic::SansSerif);
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        let run = layout
            .lines()
            .flat_map(|line| line.items().collect::<Vec<_>>())
            .find_map(|item| match item {
                parley::PositionedLayoutItem::GlyphRun(run) => Some(run.run().font().clone()),
                _ => None,
            })
            .expect("a run for the star");
        postscript_name(run.data.as_ref(), run.index).unwrap()
    };
    assert_eq!(drawn_by(&[&mono, &colour]), colour.1);
    assert_eq!(drawn_by(&[&mono]), mono.1);
}

/// A symbols face the configuration tags `und-Zsym` draws a symbol the text face lacks, inside
/// Latin text: the symbol is Common, never script `Zsym`.
#[test]
fn a_symbols_fallback_serves_symbols_inside_text_of_another_script() {
    let text_face = Path::new("/System/Library/Fonts/Supplemental/Courier New.ttf");
    let symbols = Path::new("/System/Library/Fonts/Apple Symbols.ttf");
    let name = |path: &Path| postscript_name(&std::fs::read(path).ok()?, 0);
    let (Some(text_name), Some(symbols_name)) = (name(text_face), name(symbols)) else {
        eprintln!("skipped: host fonts unavailable");
        return;
    };
    let shaped = |tag: &str| {
        let mut fonts = FontContext {
            collection: Collection::new(CollectionOptions {
                shared: false,
                system_fonts: false,
            }),
            source_cache: Default::default(),
        };
        SystemFonts::from_files(vec![(
            tag.into(),
            symbols.to_path_buf(),
            symbols_name.clone(),
        )])
        .with_generic(
            GenericFamily::SansSerif,
            text_face.to_path_buf(),
            text_name.clone(),
        )
        .apply(&mut fonts.collection);
        let mut layouts = LayoutContext::<()>::new();
        let text = "a \u{2318} b";
        let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
        builder.push_default(Generic::SansSerif);
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        layout
            .lines()
            .flat_map(|line| line.items().collect::<Vec<_>>())
            .filter_map(|item| match item {
                parley::PositionedLayoutItem::GlyphRun(run) => {
                    Some(run.glyphs().map(|g| g.id).collect::<Vec<_>>())
                }
                _ => None,
            })
            .flatten()
            .collect::<Vec<u32>>()
    };
    let glyphs = shaped("und-Zsym");
    assert_eq!(glyphs.len(), 5);
    assert!(glyphs.iter().all(|id| *id != 0), "no notdef: {glyphs:?}");
    // The same face under a script the text is not in does not serve it.
    assert!(shaped("und-Thai").contains(&0));
}

/// Families named by a configuration resolve to the faces in a font directory, whatever the
/// configuration's spelling.
#[test]
fn configured_families_resolve_from_font_dirs() {
    let arial = Path::new("/System/Library/Fonts/Supplemental/Arial.ttf");
    if !arial.exists() {
        eprintln!("skipped: host fonts unavailable");
        return;
    }
    let dir = std::env::temp_dir().join(format!("lingxia-font-dirs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(arial, dir.join("Arial.ttf")).unwrap();
    let fonts = SystemFonts::from_font_dirs(
        std::slice::from_ref(&dir),
        &[
            ("en".into(), "ARIAL".into()),
            ("ja".into(), "Missing Sans".into()),
        ],
        &[(
            GenericFamily::SansSerif,
            vec!["Missing".into(), "ari-al".into()],
        )],
    );
    assert_eq!(fonts.faces, [("en".to_owned(), "ArialMT".to_owned())]);
    assert_eq!(
        fonts.generics,
        [(GenericFamily::SansSerif, "ArialMT".to_owned())]
    );
    assert_eq!(fonts.files, [dir.join("Arial.ttf")]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn renderers_share_one_font_set_and_keep_their_own_faces() {
    let builds = BUILDS.get();
    let mut page = context();
    let other = context();
    assert!(
        BUILDS.get() - builds <= 1,
        "the system font set is built once per thread"
    );
    let registered = page.collection.register_fonts(
        Blob::new(std::sync::Arc::new(
            include_bytes!("../session/tests/wide.ttf").to_vec(),
        )),
        None,
    );
    let name = page
        .collection
        .family_name(registered[0].0)
        .unwrap()
        .to_owned();
    assert!(page.collection.family_by_name(&name).is_some());
    let mut other = other;
    assert!(other.collection.family_by_name(&name).is_none());
    assert!(context().collection.family_by_name(&name).is_none());
}

#[test]
fn a_collection_claiming_more_faces_than_it_holds_is_read_within_the_file() {
    let mut data = b"ttcf".to_vec();
    data.extend([0, 1, 0, 0]);
    data.extend(u32::MAX.to_be_bytes());
    data.extend(u32::MAX.to_be_bytes());
    assert!(super::hvgl_records(&data).is_empty());
}

/// `×` between digits keeps the monospace face and its advance under a Chinese locale, with
/// the Apple stack: SF Mono for `monospace`, Hiragino Sans GB and PingFang keyed for zh-Hans.
#[test]
fn a_latin_symbol_between_digits_keeps_the_monospace_face_under_zh() {
    let mono = Path::new("/System/Library/Fonts/SFNSMono.ttf");
    let han = Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc");
    let (Ok(mono_data), true) = (std::fs::read(mono), han.exists()) else {
        eprintln!("skipped: host fonts unavailable");
        return;
    };
    let mono_name = postscript_name(&mono_data, 0).unwrap();
    let mut fonts = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: Default::default(),
    };
    SystemFonts::from_files(vec![(
        "zh-Hans".into(),
        han.to_path_buf(),
        "HiraginoSansGB-W3".into(),
    )])
    .with_generic(
        GenericFamily::Monospace,
        mono.to_path_buf(),
        mono_name.clone(),
    )
    .apply(&mut fonts.collection);
    let mut layouts = LayoutContext::<()>::new();
    let text = "12×34";
    let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
    builder.push_default(Generic::Monospace);
    builder.push_default(StyleProperty::FontSize(16.0));
    builder.push_default(StyleProperty::Locale(locale("zh-Hans-CN")));
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let mut glyphs = Vec::new();
    for line in layout.lines() {
        for item in line.items() {
            if let parley::PositionedLayoutItem::GlyphRun(run) = item {
                let font = run.run().font();
                let face = postscript_name(font.data.as_ref(), font.index).unwrap_or_default();
                glyphs.extend(run.glyphs().map(|g| (face.clone(), g.advance)));
            }
        }
    }
    assert_eq!(glyphs.len(), 5, "{glyphs:?}");
    assert!(
        glyphs.iter().all(|(face, _)| *face == mono_name),
        "{glyphs:?}"
    );
    assert!(
        glyphs.iter().all(|(_, advance)| *advance == glyphs[0].1),
        "{glyphs:?}"
    );
}

/// The text runs of a layout, each with whether its bold is synthesized.
fn emboldened(face: Vec<u8>, text: &str, weight: f32) -> Vec<bool> {
    let mut fonts = FontContext {
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        source_cache: Default::default(),
    };
    let blob = Blob::new(std::sync::Arc::new(face));
    let (family, _) = fonts.collection.register_fonts(blob, None).remove(0);
    fonts
        .collection
        .set_generic_families(GenericFamily::SansSerif, std::iter::once(family));
    let mut layouts = LayoutContext::<()>::new();
    let mut builder = layouts.ranged_builder(&mut fonts, text, 1.0, true);
    builder.push_default(Generic::SansSerif);
    builder.push_default(StyleProperty::FontWeight(parley::FontWeight::new(weight)));
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    layout
        .lines()
        .flat_map(|line| line.runs().collect::<Vec<_>>())
        .map(|run| crate::text::outlines::emboldens(&run))
        .collect()
}

#[test]
fn a_face_with_only_regular_is_emboldened_from_semibold() {
    let star = || include_bytes!("../session/tests/star.ttf").to_vec();
    for (weight, bold) in [(400.0, false), (500.0, false), (600.0, true), (700.0, true)] {
        assert_eq!(emboldened(star(), "\u{2605}", weight), [bold], "{weight}");
    }
}

/// A weight axis draws the weight itself.
#[test]
fn a_variable_face_is_never_emboldened() {
    let Ok(face) = std::fs::read("/System/Library/Fonts/SFNS.ttf") else {
        eprintln!("skipped: host fonts unavailable");
        return;
    };
    for weight in [600.0, 700.0, 900.0] {
        assert_eq!(
            emboldened(face.clone(), "Home", weight),
            [false],
            "{weight}"
        );
    }
}
