use super::*;
use crate::scene::image::{Bitmap, Bucket};
use std::time::{Duration, Instant};

const DOT: &str = r#"<path d="M0 0h8v8h-8z"/>"#;

fn document(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">{body}</svg>"#)
}

fn dot(attributes: &str) -> String {
    format!(r#"<path d="M0 0h8v8h-8z" {attributes}/>"#)
}

fn pattern(id: usize, body: &str) -> String {
    format!(r#"<pattern id="d{id}" width="1" height="1">{body}</pattern>"#)
}

/// How many of its 64 pixels a page image draws.
fn drawn(svg: &str) -> usize {
    let bitmap = Bitmap::decode(svg.as_bytes()).unwrap_or_else(|error| panic!("{error}"));
    let pixels = bitmap.pixels().data_as_u8_slice().chunks(4);
    pixels.filter(|pixel| pixel[3] != 0).count()
}

/// Definition 0 holds a dot and each later one ten shapes that `name` the one before: ten times
/// the drawing with every level.
fn tower(
    levels: usize,
    define: impl Fn(usize, &str) -> String,
    name: impl Fn(usize) -> String,
) -> String {
    let mut body = define(0, DOT);
    for level in 1..levels {
        body += &define(level, &name(level - 1).repeat(10));
    }
    document(&(body + &name(levels - 1)))
}

/// `depth` definitions, each drawn by the one before.
fn chain(depth: usize, open: &str, close: &str, property: &str) -> String {
    let link = |id: usize| dot(&format!(r##"{property}="url(#d{id})""##));
    let mut body = String::new();
    for id in 0..depth {
        let held = if id + 1 < depth {
            link(id + 1)
        } else {
            DOT.into()
        };
        body += &format!(r#"<{open} id="d{id}">{held}</{close}>"#);
    }
    document(&(body + &link(0)))
}

#[test]
fn a_small_file_that_would_grow_without_end_is_refused_at_once() {
    let by =
        |property: &'static str| move |id: usize| dot(&format!(r##"{property}="url(#d{id})""##));
    let wrap = |open: &'static str, close: &'static str| {
        move |id: usize, body: &str| format!(r#"<{open} id="d{id}">{body}</{close}>"#)
    };
    let sheet: String = (0..12)
        .map(|id| format!(".c{id}{{fill:url(#d{id})}}"))
        .collect();
    let long = "x".repeat(1 << 20);
    let deep = |tag: &str| {
        document(&(format!("<{tag}>").repeat(100_000) + DOT + &format!("</{tag}>").repeat(100_000)))
    };
    let files = [
        ("patterns", tower(12, pattern, by("fill"))),
        (
            "patterns in user space",
            tower(
                12,
                wrap(
                    r#"pattern width="8" height="8" patternUnits="userSpaceOnUse""#,
                    "pattern",
                ),
                by("fill"),
            ),
        ),
        (
            "patterns by style",
            tower(12, pattern, |id| {
                dot(&format!(r##"style="fill:url(#d{id})""##))
            }),
        ),
        (
            "patterns by sheet",
            tower(12, pattern, |id| dot(&format!(r#"class="c{id}""#))).replacen(
                "<pattern",
                &format!("<style>{sheet}</style><pattern"),
                1,
            ),
        ),
        ("masks", tower(12, wrap("mask", "mask"), by("mask"))),
        (
            "clip paths",
            tower(12, wrap("clipPath", "clipPath"), by("clip-path")),
        ),
        (
            "markers",
            tower(
                12,
                wrap(r#"marker markerWidth="8" markerHeight="8""#, "marker"),
                by("marker-start"),
            ),
        ),
        (
            "filters",
            tower(
                12,
                |id, body| {
                    format!(
                        r##"<g id="g{id}">{body}</g><filter id="d{id}"><feImage href="#g{id}"/></filter>"##
                    )
                },
                by("filter"),
            ),
        ),
        (
            "copies",
            tower(12, wrap("g", "g"), |id| {
                format!(r##"<use href="#d{id}"/>"##)
            }),
        ),
        (
            "one long entity, a thousand times",
            format!(
                r#"<!-- <svg --><!DOCTYPE svg [<!ENTITY a "{long}">]>{}"#,
                document(&format!("<desc>{}</desc>", "&a;".repeat(1000)))
            ),
        ),
        (
            "one long value, a thousand elements",
            document(&format!(
                "<style>g{{font-family:{long}}}</style>{}",
                "<g/>".repeat(1000)
            )),
        ),
        (
            "one long text, a thousand times",
            document(&format!(
                r##"<text id="t">{long}</text><text>{}</text>"##,
                r##"<tref href="#t"/>"##.repeat(1000)
            )),
        ),
        (
            "every rule against every element",
            document(&format!(
                "<style>{}</style>{}",
                ".a{fill:red}".repeat(50_000),
                "<g/>".repeat(50_000)
            )),
        ),
        (
            "every ancestor for every part of a selector",
            document(&format!(
                "<style>b {}{{fill:red}}</style>{}{}",
                "g ".repeat(20),
                "<g>".repeat(60),
                "</g>".repeat(60)
            )),
        ),
        (
            "arcs a million curves long",
            document(r#"<path d="M0 0A1e37 1e37 0 1 1 1e37 1e37"/>"#),
        ),
        (
            "circles a million curves long",
            document(&r#"<circle r="1e37"/>"#.repeat(100)),
        ),
        (
            "strokes too long to be cut to a quarter pixel",
            document(
                &r#"<path stroke="red" stroke-width="1e7" d="M0 0C1e8 0 1e8 1e8 0 1e8"/>"#
                    .repeat(20),
            ),
        ),
        (
            "strokes as long by their scale",
            document(&format!(
                r#"<g transform="rotate(9) scale(1e7)" stroke="red" stroke-width="1e6">{}</g>"#,
                r#"<path d="M0 0C1 0 1 1 0 1"/>"#.repeat(20)
            )),
        ),
        (
            "one path with a wide stroke around every point",
            document(&format!(
                r#"<path stroke="red" stroke-width="1000" stroke-linejoin="round" d="M0 0{}"/>"#,
                "h1v1".repeat(200_000)
            )),
        ),
        (
            "a style sheet for every rule",
            document(&"<style>.a{fill:red}</style>".repeat(50_000)),
        ),
        (
            "every selector of a list with every declaration",
            document(&format!(
                "<style>{}g{{{}}}</style>",
                "a,".repeat(20_000),
                "x:y;".repeat(20_000)
            )),
        ),
        (
            "every pattern filled with itself",
            document(
                &(0..20_000)
                    .map(|id| pattern(id, &by("fill")(id)))
                    .collect::<String>(),
            ),
        ),
        (
            "a gradient held against every other",
            document(
                &(r#"<linearGradient id="d0"><stop/><stop offset="1"/></linearGradient>"#
                    .to_owned()
                    + &by("fill")(0).repeat(150_000)),
            ),
        ),
        (
            "every attribute against every other",
            document(&format!(
                "<g {}/>",
                (0..60_000)
                    .map(|id| format!("a{id}='' "))
                    .collect::<String>()
            )),
        ),
        (
            "every namespace listed for every element",
            document(&format!(
                "<g {}>{}</g>",
                (0..900)
                    .map(|id| format!("xmlns:n{id}='n{id}' "))
                    .collect::<String>(),
                "<g xmlns:a='a'/>".repeat(60_000)
            )),
        ),
        (
            "patterns that take their content from each other in a ring",
            document(
                &((0..4)
                    .map(|id| format!(r##"<pattern id="d{id}" href="#d{}"/>"##, id % 3 + 1))
                    .collect::<String>()
                    + &by("fill")(0)),
            ),
        ),
        (
            "patterns inside each other",
            chain(512, r#"pattern width="1" height="1""#, "pattern", "fill"),
        ),
        (
            "masks inside each other",
            chain(1000, "mask", "mask", "mask"),
        ),
        ("groups inside each other", deep("g")),
    ];
    for (name, file) in files {
        let begun = Instant::now();
        let error = Bitmap::decode(file.as_bytes()).expect_err(name);
        assert_eq!(error.code, ImageErrorCode::TooLarge, "{name}: {error}");
        assert!(
            begun.elapsed() < Duration::from_secs(30),
            "{name}: {:?}",
            begun.elapsed()
        );
    }
}

#[test]
fn a_definition_that_draws_itself_draws_the_rest_of_it_or_is_refused() {
    let red = dot(r#"fill="red""#);
    let by =
        |property: &str, id: usize| red.replace("/>", &format!(r##" {property}="url(#d{id})"/>"##));
    let filled = |property: &str, id: usize| dot(&format!(r##"{property}="url(#d{id})""##));
    let mask = |id: usize, body: &str| format!(r#"<mask id="d{id}">{body}</mask>"#);
    let ends = [
        (
            "a pattern filled with itself",
            pattern(0, &(red.clone() + &filled("fill", 0))) + &filled("fill", 0),
        ),
        (
            "two patterns filled with each other",
            pattern(0, &(red.clone() + &filled("fill", 1)))
                + &pattern(1, &(red.clone() + &filled("fill", 0)))
                + &filled("fill", 0),
        ),
        (
            "a mask masked by itself",
            mask(0, &(red.clone() + &by("mask", 0))) + &by("mask", 0),
        ),
        (
            "a group that holds a copy of itself",
            format!(r##"<g id="d0">{red}<use href="#d0"/></g>"##),
        ),
        (
            "a marker marked by itself",
            format!(
                r##"<marker id="d0" markerWidth="8" markerHeight="8">{}</marker>{}"##,
                by("marker-start", 0),
                by("marker-start", 0)
            ),
        ),
        (
            "a filter that draws what it filters",
            format!(
                r##"<filter id="d0"><feImage href="#r"/></filter>{}"##,
                by("filter", 0).replace("<path", r#"<path id="r""#)
            ),
        ),
    ];
    for (name, body) in ends {
        assert_ne!(drawn(&document(&body)), 0, "{name}");
    }
    let endless = [
        (
            "two patterns, by fill and by stroke",
            pattern(0, &filled("fill", 1)) + &pattern(1, &filled("stroke", 0)) + &filled("fill", 0),
        ),
        (
            "three patterns in a ring",
            (0..3)
                .map(|id| pattern(id, &filled("fill", (id + 1) % 3)))
                .collect::<String>()
                + &filled("fill", 0),
        ),
        (
            "a pattern in a group filled with it",
            format!(r##"<g fill="url(#d0)">{}{DOT}</g>"##, pattern(0, DOT)),
        ),
        (
            "a pattern and a mask",
            pattern(0, &filled("mask", 1)) + &mask(1, &filled("fill", 0)) + &filled("fill", 0),
        ),
        (
            "a filter that draws a group it filters a part of",
            format!(
                r##"<filter id="d0"><feImage href="#r"/></filter><g id="r">{}</g>"##,
                by("filter", 0)
            ),
        ),
    ];
    for (name, body) in endless {
        assert!(
            Bitmap::decode(document(&body).as_bytes()).is_err(),
            "{name}"
        );
    }
}

#[test]
fn a_file_that_refers_to_much_but_draws_little_draws() {
    // As drawing programs export: every reference in the sheet, each used once or twice.
    let mut sheet = String::new();
    let mut body = String::new();
    for id in 0..50 {
        sheet += &format!(
            ".clip{id}{{clip-path:url(#clip{id})}}.mask{id}{{mask:url(#mask{id})}}.fill{id}{{fill:url(#fill{id})}}"
        );
        body += &format!(
            r##"<clipPath id="clip{id}">{DOT}</clipPath><mask id="mask{id}">{}</mask><linearGradient id="fill{id}"><stop stop-color="red"/><stop offset="1"/></linearGradient><g class="clip{id}"><g class="mask{id}">{}</g></g>"##,
            dot(r#"fill="white""#),
            dot(&format!(r#"class="fill{id}""#)).repeat(2),
        );
    }
    let export = document(&format!("<style>{sheet}</style>{body}"));
    let red = dot(r#"fill="red""#);
    let shared = pattern(0, &red.repeat(5)) + &dot(r##"fill="url(#d0)""##).repeat(3000);
    let entities = r#"<!DOCTYPE svg [<!ENTITY ns_svg "http://www.w3.org/2000/svg">]><svg xmlns="&ns_svg;" width="8" height="8"><desc>a &amp; b</desc>"#;
    // A page of samples: one picture copied through hundreds of filters.
    let numbers = "0.12345678,0.23456789 0.34567891,0.45678912 0.56789123,0.67891234 ".repeat(400);
    let samples: String = (0..400)
        .map(|id| {
            format!(
                r##"<filter id="s{id}"><feGaussianBlur stdDeviation="1"/></filter><use href="#picture" filter="url(#s{id})"/>"##
            )
        })
        .collect();
    let samples = format!(r#"<path id="picture" d="M0 0h8v8c{numbers}"/>{samples}"#);
    let files = [
        ("an export", export),
        ("a page of samples", document(&samples)),
        ("one pattern in thousands of shapes", document(&shared)),
        (
            "three levels of ten patterns",
            tower(
                3,
                |id, body| pattern(id, &body.replace("z\"/>", "z\" fill=\"red\"/>")),
                |id| dot(&format!(r##"fill="url(#d{id})""##)),
            ),
        ),
        ("a large plain file", document(&red.repeat(50_000))),
        ("a namespace as an entity", format!("{entities}{red}</svg>")),
        (
            "elements that each name their namespaces",
            document(&red.replace("<path", r#"<path xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#).repeat(5_000)),
        ),
        (
            "one curve too long to be cut to a quarter pixel",
            document(&(red.clone() + r#"<path stroke="red" d="M0 0C1e7 0 1e7 1e7 0 1e7"/>"#)),
        ),
        (
            "circles by percentage",
            document(&r#"<circle cx="50%" cy="50%" r="50%"/>"#.repeat(500)),
        ),
    ];
    for (name, file) in files {
        assert_ne!(drawn(&file), 0, "{name}");
    }
}

#[test]
fn round_caps_and_joins_of_an_endless_width_parse_at_once() {
    let wide = r##"<path stroke="#f00" stroke-width="1e15" stroke-linecap="round" stroke-linejoin="round" d="M5 5H6V7"/>"##;
    let begun = Instant::now();
    assert!(parse(document(wide).as_bytes(), &usvg::Options::default()).is_ok());
    assert!(begun.elapsed() < Duration::from_secs(30));
}

#[test]
fn nesting_adds_up_along_references_and_draws_to_the_limit_on_half_a_decode_threads_stack() {
    let groups =
        |depth: usize| document(&("<g opacity='.9'>".repeat(depth) + DOT + &"</g>".repeat(depth)));
    let patterns =
        |depth: usize| chain(depth, r#"pattern width="1" height="1""#, "pattern", "fill");
    let masks = |depth: usize| chain(depth, "mask", "mask", "mask");
    let clips = |depth: usize| chain(depth, "clipPath", "clipPath", "clip-path");
    let markers = |depth: usize| {
        let open = r#"marker markerWidth="8" markerHeight="8""#;
        chain(depth, open, "marker", "marker-start")
    };
    let images = |depth: usize| {
        let mut body = String::new();
        for id in 0..depth {
            body += &format!(
                r##"<filter id="d{id}"><feImage href="#r{id}"/></filter>{}"##,
                dot(&format!(r##"id="r{id}" filter="url(#d{})""##, id + 1))
            );
        }
        document(&(body + &dot(r##"filter="url(#d0)""##)))
    };
    let both = |depth: usize| {
        let deep = "<g>".repeat(depth) + &dot(r##"fill="url(#d0)""##) + &"</g>".repeat(depth);
        patterns(10).replace("</svg>", &(deep + "</svg>"))
    };
    type Kind<'a> = (&'static str, &'a dyn Fn(usize) -> String, usize);
    let kinds: [Kind; 7] = [
        ("groups", &groups, 94),
        ("patterns", &patterns, 18),
        ("masks", &masks, 18),
        ("clip paths", &clips, 18),
        ("markers", &markers, 18),
        ("filters", &images, 9),
        ("groups around ten patterns", &both, 44),
    ];
    for (name, _, one_too_many) in kinds.map(|(name, file, most)| (name, most, file(most + 1))) {
        let error = Bitmap::decode(one_too_many.as_bytes()).expect_err(name);
        assert_eq!(error.code, ImageErrorCode::TooLarge, "{name}: {error}");
    }
    let deepest = kinds.map(|(name, file, most)| (name, file(most)));
    let thread = std::thread::Builder::new().stack_size(1 << 20);
    let drawn = thread.spawn(move || {
        for (name, file) in deepest {
            if let Err(error) = Bitmap::decode(file.as_bytes()) {
                panic!("{name}: {error}");
            }
        }
    });
    drawn.unwrap().join().unwrap();
}

#[test]
fn a_shape_that_begins_too_far_above_its_picture_is_refused_wherever_it_is_drawn() {
    // It has no curve and no stroke, and reaches down into the picture.
    let tall = r##"<path fill="#fff" d="M0-6e8H8V8L0 9z"/>"##;
    let units = r#"patternUnits="userSpaceOnUse" width="8" height="8""#;
    let files = [
        ("a fill", tall.to_owned()),
        (
            "a fill without end",
            r#"<path d="M0-1e12H8V1e12H0z"/>"#.to_owned(),
        ),
        (
            "a stroke",
            r##"<path stroke="#fff" stroke-width="1e12" stroke-linejoin="round" d="M5 5H6V7"/>"##
                .to_owned(),
        ),
        (
            "a pattern",
            format!(r#"<pattern id="d" {units}>{tall}</pattern>"#) + &dot(r##"fill="url(#d)""##),
        ),
        (
            "a stroke's pattern, stretched to its tile",
            format!(r#"<pattern id="d" {units} viewBox="0 0 1 1"><path d="M0-1e8H1V1L0 2z"/></pattern>"#)
                + &dot(r##"stroke="url(#d)""##),
        ),
        (
            "a mask",
            format!(r#"<mask id="d">{tall}</mask>"#) + &dot(r##"mask="url(#d)""##),
        ),
        (
            "the region of a mask",
            format!(r#"<mask id="d" maskUnits="userSpaceOnUse" x="0" y="-6e8" width="8" height="2e9">{DOT}</mask>"#)
                + &dot(r##"mask="url(#d)""##),
        ),
        (
            "a clip path",
            format!(r#"<clipPath id="d">{tall}</clipPath>"#) + &dot(r##"clip-path="url(#d)""##),
        ),
        (
            "the clip path of a clip path",
            format!(r##"<clipPath id="d">{tall}</clipPath><clipPath id="e" clip-path="url(#d)">{DOT}</clipPath>"##)
                + &dot(r##"clip-path="url(#e)""##),
        ),
        (
            "a marker",
            format!(r#"<marker id="d" markerWidth="8" markerHeight="8" overflow="visible">{tall}</marker>"#)
                + r##"<path d="M0 0h8" stroke="#000" marker-start="url(#d)"/>"##,
        ),
        (
            "a filter's picture",
            format!(r##"<g id="d">{tall}</g><filter id="f"><feImage href="#d"/></filter>"##)
                + &dot(r##"filter="url(#f)""##),
        ),
        (
            "groups that scale it",
            r#"<g transform="scale(1e3)"><g transform="scale(1e3)"><path d="M0-600H8V8L0 9z"/></g></g>"#
                .to_owned(),
        ),
        (
            "a group that turns it",
            r#"<g transform="rotate(90 4 4)"><path d="M-6e8 0V8L8 9V0z"/></g>"#.to_owned(),
        ),
    ];
    for (name, file) in files {
        let refused = Bitmap::decode(document(&file).as_bytes());
        assert_eq!(
            refused.unwrap_err().code,
            ImageErrorCode::TooLarge,
            "{name}"
        );
    }

    // The size it is drawn at counts too.
    let icon = document(r#"<path d="M0-2.5e6H8V8L0 9z"/>"#);
    assert_eq!(drawn(&icon), 64);
    let large = Bitmap::decode_to(icon.as_bytes(), Bucket::of(4096.0, 4096.0));
    assert_eq!(large.unwrap_err().code, ImageErrorCode::TooLarge);
}

#[test]
fn a_shape_may_reach_far_outside_its_picture() {
    let above = r##"<path fill="#fff" d="M0-2e9H8V-1e9H0z"/>"##;
    let below = |attributes: &str| format!(r#"<path d="M0 0H8V7e8H0z" {attributes}/>"#);
    for (name, file) in [
        (
            "a background on every side",
            r#"<path d="M-2e8-2e8H2e8V2e8H-2e8z"/>"#.to_owned(),
        ),
        (
            "to the left and right without end",
            r#"<path d="M-1e30 0H1e30V8H-1e30z"/>"#.to_owned(),
        ),
        (
            "wholly below and beside",
            DOT.to_owned() + r#"<path d="M0 1e11H8V1e12H0zM1e11 0H1e12V8H1e11z"/>"#,
        ),
        ("wholly above", DOT.to_owned() + above),
        (
            "wholly above, in a mask",
            format!(r#"{DOT}<mask id="d">{above}</mask>"#) + &dot(r##"mask="url(#d)""##),
        ),
        // These two are drawn into a layer, and count from its top.
        (
            "down past a faint group",
            DOT.to_owned() + &below(r#"opacity=".5""#),
        ),
        (
            "down past a filter that begins far below",
            format!(
                r#"{DOT}<filter id="f" filterUnits="userSpaceOnUse" x="0" y="6e8" width="8" height="8"><feOffset/></filter>"#
            ) + &below(r##"filter="url(#f)""##),
        ),
    ] {
        assert_eq!(drawn(&document(&file)), 64, "{name}");
    }
}

/// A document as it is drawn for a box of `side` pixels.
fn tree(svg: &str, side: u32) -> (usvg::Tree, usvg::Transform) {
    let tree = parse(svg.as_bytes(), &usvg::Options::default()).unwrap();
    let [x, y] = [tree.size().width(), tree.size().height()].map(|part| side as f32 / part);
    (tree, usvg::Transform::from_scale(x, y))
}

const SQUARE: &str = "M0 0H8V8H0z";
const EVERY_SIDE: &str = r#"<path d="M-999-999H999V999H-999z"/>"#;

/// Layers in each other, each several times as large as the picture.
fn faint(count: usize, body: &str) -> String {
    r#"<g opacity=".9">"#.repeat(count) + body + &"</g>".repeat(count)
}

fn crossing(count: usize) -> String {
    let at = |line: usize| 8.0 * line as f64 / count as f64;
    let line = |id: usize| format!("M0 {:.4}L8 {:.4}", at(id), at(count - id));
    format!(
        r#"<path d="{}"/>"#,
        (0..count).map(line).collect::<String>()
    )
}

/// `shapes` of one outline, each filled with one gradient of `stops` colours.
fn graded(stops: usize, shapes: usize, outline: &str) -> String {
    let stop = |id: usize| {
        let at = id as f64 / stops as f64;
        format!(
            r##"<stop offset="{at:.6}" stop-color="#{:03x}"/>"##,
            id % 4096
        )
    };
    format!(
        r##"<linearGradient id="d" gradientUnits="userSpaceOnUse" x2="8">{}</linearGradient>{}"##,
        (0..stops).map(stop).collect::<String>(),
        format!(r##"<path fill="url(#d)" d="{outline}"/>"##).repeat(shapes)
    )
}

#[test]
fn a_drawing_that_takes_too_much_even_when_small_is_refused_undrawn() {
    let every_side = EVERY_SIDE;
    // Each held while the one on it draws.
    let held = |count: usize, tag: &str, property: &str| {
        let link = |id: usize| format!(r##"{property}="url(#d{id})""##);
        let mut body = format!(r#"<{tag} id="d0">{every_side}</{tag}>"#);
        for id in 1..count {
            body += &format!(r#"<{tag} id="d{id}" {}>{every_side}</{tag}>"#, link(id - 1));
        }
        body + &faint(31, &format!(r#"<g {}>{every_side}</g>"#, link(count - 1)))
    };
    let filter = |primitives: &str| {
        format!(r##"<filter id="f">{primitives}</filter><g filter="url(#f)">{every_side}</g>"##)
    };
    let offsets = "<feOffset/>".repeat(30);
    // Each picture is drawn by a filter of the one before.
    let pictures = |count: usize| {
        let mut body = format!(r#"<g id="p0">{every_side}</g>"#);
        for id in 1..=count {
            let before = id - 1;
            body += &format!(
                r##"<filter id="f{id}">{offsets}<feImage href="#p{before}"/></filter><g id="p{id}" filter="url(#f{id})">{every_side}</g>"##
            );
        }
        body
    };
    let units = r#"patternUnits="userSpaceOnUse""#;
    let tile = |id: &str, side: &str, body: &str| {
        format!(r#"<pattern id="{id}" {units} width="{side}" height="{side}">{body}</pattern>"#)
    };
    let filled = dot(r##"fill="url(#d)""##);
    let strip = |id: usize| format!("M{} 0h.004v8h-.004z", id as f32 / 125.0);
    let line = |id: usize| format!("M0 {}h8", id as f32 / 18750.0);
    let files = [
        ("masks on each other", document(&held(12, "mask", "mask"))),
        (
            "clip paths on each other",
            document(&held(12, "clipPath", "clip-path")),
        ),
        (
            "the results of a filter",
            document(&filter(&"<feOffset/>".repeat(50))),
        ),
        ("pictures in filters, three deep", document(&pictures(3))),
        ("a tile", document(&(tile("d", "1e6", DOT) + &filled))),
        (
            "a tile past every integer",
            document(&(tile("d", "1e30", DOT) + &filled)),
        ),
        (
            "a tile of one pixel by sixty million",
            document(
                &(format!(
                    r#"<pattern id="d" {units} width=".03125" height="19e5"><path d="M0 0h8v19e5h-8z"/></pattern>"#
                ) + &filled),
            ),
        ),
        (
            "a tile under a scale",
            document(
                &(tile("d", "8", DOT) + &format!(r#"<g transform="scale(1e5)">{filled}</g>"#)),
            ),
        ),
        (
            "a tile of a pattern in a mask",
            document(
                &(tile("d", "1e6", DOT)
                    + &tile("e", "8", &filled)
                    + &format!(r##"<mask id="m">{}</mask>"##, dot(r##"fill="url(#e)""##))
                    + &dot(r##"mask="url(#m)""##)),
            ),
        ),
        (
            "dashes",
            document(r##"<path d="M0 0H3e5" stroke="#000" stroke-dasharray=".5"/>"##),
        ),
        ("lines that all cross", document(&crossing(40_000))),
        (
            "curves cut almost without end",
            document(&format!(
                r##"<path fill="none" stroke="#000" d="M0 0{}"/>"##,
                "C1e5 1e5 2e5-1e5 0 0".repeat(300)
            )),
        ),
        (
            "a shape again and again",
            tower(5, pattern, |id| dot(&format!(r##"fill="url(#d{id})""##))),
        ),
        (
            "a gradient in narrow strips",
            document(&graded(
                20_000,
                5,
                &(0..1000).map(strip).collect::<String>(),
            )),
        ),
        (
            "lines thinner than a pixel",
            document(&format!(
                r##"<path stroke="#000" stroke-width=".001" d="{}"/>"##,
                (0..150_000).map(line).collect::<String>()
            )),
        ),
        (
            "blurs of less than two pixels",
            document(&filter(
                &r#"<feGaussianBlur stdDeviation=".05"/>"#.repeat(12),
            )),
        ),
        (
            "a wide morphology",
            document(&filter(r#"<feMorphology radius="99"/>"#)),
        ),
        (
            "noise in many octaves",
            document(&filter(r#"<feTurbulence numOctaves="999999"/>"#)),
        ),
    ];
    for (name, file) in files {
        let (tree, at) = tree(&file, 256);
        let counted = budget::count(&tree, at, (256, 256), budget::LIMITS);
        assert!(counted.is_err(), "{name}: {counted:?} is allowed");
        let refused = Bitmap::decode_to(file.as_bytes(), Bucket::of(2048.0, 2048.0));
        assert_eq!(
            refused.unwrap_err().code,
            ImageErrorCode::TooLarge,
            "{name}"
        );
    }
    // What the third level adds is what makes it too much.
    let (tree, at) = tree(&document(&pictures(2)), 256);
    assert!(budget::count(&tree, at, (256, 256), budget::LIMITS).is_ok());
}

#[test]
fn a_drawing_just_within_its_limits_is_drawn_as_it_would_be_without_them() {
    // Kept: 64 Mi pixels at most, the picture among them.
    let tile = r##"<pattern id="d" patternUnits="userSpaceOnUse" width="8100" height="8100"><path fill="#28c" d="M1 1h5v6h-5z"/></pattern>"##;
    let svg = document(&(tile.to_owned() + &dot(r##"fill="url(#d)""##)));
    let (whole, at) = tree(&svg, 8);
    let [kept, _] = budget::count(&whole, at, (8, 8), budget::LIMITS).unwrap();
    assert!(kept > 97 * budget::LIMITS[0] / 100, "{kept}");
    let scale = kurbo::Affine::scale(f64::from(at.sx));
    let pixels = crate::renderer::svg_raster::render(&whole, scale, 8, 8).unwrap();
    let drawn = Bitmap::decode(svg.as_bytes()).unwrap();
    assert_eq!(drawn.pixels().data_as_u8_slice(), pixels.data_as_u8_slice());
    // Work: one octave more is refused.
    let noise = |octaves: u32| {
        let filter = format!(
            r##"<filter id="f"><feTurbulence numOctaves="{octaves}"/></filter><g filter="url(#f)">{DOT}</g>"##
        );
        let (tree, at) = tree(&document(&filter), 256);
        budget::fit(&tree, at, (256, 256)).map(|(size, _)| size)
    };
    let most = (1..2000)
        .take_while(|octaves| noise(*octaves).is_some())
        .count() as u32;
    assert!((300..1500).contains(&most), "{most}");
    assert_eq!(noise(most), Some((256, 256)));
}

/// The box and the size on the page stay: only the pixels are fewer.
#[test]
fn a_drawing_that_takes_too_much_at_the_size_of_its_box_is_drawn_smaller_and_fills_it() {
    let tile = r##"<pattern id="d" patternUnits="userSpaceOnUse" width="40000" height="1000"><path fill="#28c" d="M0 0h1000v1000h-1000z"/></pattern>"##;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="500">{tile}<path fill="url(#d)" d="M0 0h1000v500h-1000z"/></svg>"##
    );
    let small = Bitmap::decode(svg.as_bytes()).unwrap();
    assert_eq!(
        [small.pixels().width(), small.pixels().height()],
        [1000, 500]
    );
    let bucket = Bucket::of(2048.0, 1024.0);
    let bitmap = Bitmap::decode_to(svg.as_bytes(), bucket).unwrap();
    assert_eq!(
        [bitmap.pixels().width(), bitmap.pixels().height()],
        [1024, 512],
        "the largest that fits below the box"
    );
    assert_eq!(bitmap.source_size(), [1000.0, 500.0]);
    let pixels = bitmap.pixels().data_as_u8_slice().chunks(4);
    assert!(pixels.eq(std::iter::repeat_n(
        &[0x22, 0x88, 0xcc, 0xff][..],
        1024 * 512
    )));
    // Asked again for this box or a larger one, it would only be drawn the same.
    assert!(bitmap.serves(bucket) && bitmap.serves(Bucket::of(4096.0, 4096.0)));
    // Too much at 2048 pixels, each for its own reason.
    for (name, body) in [
        ("layers in each other", faint(30, EVERY_SIDE)),
        ("a gradient of many colours", graded(20_000, 4, SQUARE)),
    ] {
        let (tree, at) = tree(&document(&body), 2048);
        let ((side, _), _) = budget::fit(&tree, at, (2048, 2048)).unwrap();
        assert!((256..2048).contains(&side), "{name}: {side}");
    }
}
