use super::*;
use crate::test_font::{Folder, TestFont};

// Tests run side by side and equal files of one name are one font, so each names its own.

#[test]
fn one_font_is_open_once_and_only_while_it_is_drawn() {
    let font = || TestFont::new("Brand", "abc", 1000);
    let folder = Folder::new(vec![
        ("host/shared.ttf", font()),
        ("app/shared.ttf", font()),
        ("other/shared.ttf", TestFont::new("Brand", "abc", 2000)),
    ]);
    let [host, app, other] =
        ["host/shared.ttf", "app/shared.ttf", "other/shared.ttf"].map(|name| folder.at(name));

    let first = open(&host).unwrap();
    assert_eq!(open(&host).unwrap().id(), first.id());
    assert_eq!(open(&app).unwrap().id(), first.id());
    // The name alone is no proof: an lxapp names its own files.
    assert_ne!(open(&other).unwrap().id(), first.id());

    drop(first);
    assert!(!is_open(&host) && !is_open(&app) && !is_open(&other));
    assert!(open(&folder.at("none.ttf")).is_err());
}

#[test]
fn pages_that_open_one_font_at_once_share_it() {
    const PAGES: usize = 8;
    let names: Vec<String> = (0..PAGES).map(|at| format!("{at}/at-once.ttf")).collect();
    let font = || TestFont::new("Brand", "abc", 1000);
    let folder = Folder::new(names.iter().map(|name| (&**name, font())).collect());
    for _ in 0..50 {
        let together = std::sync::Barrier::new(PAGES);
        let opened: Vec<Blob<u8>> = std::thread::scope(|scope| {
            let pages: Vec<_> = (names.iter())
                .map(|name| {
                    let (path, together) = (folder.at(name), &together);
                    scope.spawn(move || {
                        together.wait();
                        open(&path).unwrap()
                    })
                })
                .collect();
            pages.into_iter().map(|page| page.join().unwrap()).collect()
        });
        assert!(opened.iter().all(|font| font.id() == opened[0].id()));
    }
}

#[test]
fn a_page_that_changes_its_theme_lets_go_of_the_fonts_before() {
    let folder = Folder::new(vec![
        ("before.ttf", TestFont::new("Brand", "abc", 1000)),
        (
            "before-bold.ttf",
            TestFont::new("Brand", "abc", 1000).weight(700),
        ),
        ("after.ttf", TestFont::new("Next", "abc", 1000)),
    ]);
    let files = ["before.ttf", "before-bold.ttf", "after.ttf"].map(|name| folder.at(name));
    let [a, b, c] = &files;
    let named = |paths: &[&PathBuf]| {
        let files = paths.iter().map(|path| path.to_str().unwrap().into());
        Some(Face::Files(files.collect()))
    };
    let mut renderer = Renderer::default();
    renderer.wear(&[named(&[a, b]), None, named(&[a])]);
    assert!(is_open(a) && is_open(b));
    renderer.wear(&[named(&[c]), None, None]);
    assert!(is_open(c) && !is_open(a) && !is_open(b));
    renderer.wear(&Faces::default());
    assert!(!is_open(c));
    assert!(renderer.font_faces.is_empty());
}
