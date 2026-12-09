//! What the core draws over the page in dev builds: the frame-statistics HUD, never part of its
//! nodes, semantics or hit testing, and the build-problems banner, which a press copies and
//! which reads as a button of its own.
use crate::layout::Renderer;
use crate::scene::paint::Paint;
use crate::text::Glyph;
use kurbo::Affine;
use parley::PositionedLayoutItem;
use parley::StyleProperty;

/// What the HUD draws, sampled on the main thread for the worker.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hud {
    pub lines: Vec<String>,
    /// Frame times in ms, oldest first.
    pub spark: Vec<f64>,
    /// The display refresh interval in ms.
    pub refresh: f64,
    /// Recent pointer positions in device px: as they arrived, and as of the frames that showed them.
    pub finger: Vec<[f32; 2]>,
    pub shown: Vec<[f32; 2]>,
}

const WIDTH: f32 = 188.0;
const PAD: f32 = 6.0;
const FONT: f32 = 11.0;
const LINE: f32 = 14.0;
const SPARK_HEIGHT: f32 = 32.0;
const MARGIN: f32 = 8.0;

const PANEL: [u8; 4] = [0, 0, 0, 191];
const TEXT: [u8; 4] = [255, 255, 255, 255];
const GUIDE: [u8; 4] = [255, 255, 255, 96];
const GOOD: [u8; 4] = [52, 211, 153, 255];
const SLOW: [u8; 4] = [251, 191, 36, 255];
const JANK: [u8; 4] = [248, 113, 113, 255];

fn rect(color: [u8; 4], bounds: [f32; 4], radius: f32) -> Paint {
    Paint::Rect {
        color,
        bounds,
        radius,
        corners: None,
    }
}

/// Paints for the top-right corner of a `width`-wide page, below `top` (logical px).
pub(crate) fn paints(
    renderer: &mut Renderer,
    hud: &Hud,
    width: f32,
    top: f32,
    scale: f32,
) -> Vec<Paint> {
    let height = PAD * 3.0 + LINE * hud.lines.len() as f32 + SPARK_HEIGHT;
    let x = (width - WIDTH - MARGIN).max(0.0);
    let y = top + MARGIN;
    let mut paints = vec![
        Paint::Transform(Affine::IDENTITY),
        rect(PANEL, [x, y, WIDTH, height], 6.0),
    ];
    for (index, line) in hud.lines.iter().enumerate() {
        text(
            renderer,
            line,
            [x + PAD, y + PAD + LINE * index as f32],
            &mut paints,
        );
    }
    // Bars scale to three refresh intervals; guides mark one and two.
    let spark_top = y + PAD * 2.0 + LINE * hud.lines.len() as f32;
    let inner = WIDTH - PAD * 2.0;
    let refresh = if hud.refresh > 0.0 {
        hud.refresh
    } else {
        16.667
    };
    let full = refresh * 3.0;
    let bar = inner / crate::session::host::HUD_SPARK as f32;
    let base = spark_top + SPARK_HEIGHT;
    for (index, ms) in hud.spark.iter().enumerate() {
        let tall = (ms.min(full) / full) as f32 * SPARK_HEIGHT;
        let color = if *ms > refresh * 2.0 {
            JANK
        } else if *ms > refresh * 1.5 {
            SLOW
        } else {
            GOOD
        };
        paints.push(rect(
            color,
            [
                x + PAD + bar * index as f32,
                base - tall,
                (bar - 1.0).max(1.0),
                tall.max(1.0),
            ],
            0.0,
        ));
    }
    for multiple in [1.0, 2.0] {
        let at = base - (multiple / 3.0) as f32 * SPARK_HEIGHT;
        paints.push(rect(GUIDE, [x + PAD, at, inner, 1.0], 0.0));
    }
    // The gap between the finger's dots and the frames' dots is the input latency, drawn.
    let scale = scale.max(f32::MIN_POSITIVE);
    for (trail, color, radius) in [(&hud.finger, JANK, 4.0), (&hud.shown, GOOD, 3.0)] {
        for [px, py] in trail {
            let (cx, cy) = (px / scale, py / scale);
            paints.push(rect(
                color,
                [cx - radius, cy - radius, radius * 2.0, radius * 2.0],
                radius,
            ));
        }
    }
    paints
}

/// `line` laid out in the overlay's monospace face, on one line.
fn shaped(renderer: &mut Renderer, line: &str) -> parley::Layout<crate::text::RunBrush> {
    use parley::style::{FontFamily, FontFamilyName, GenericFamily};
    let mut builder = renderer
        .text
        .ranged_builder(&mut renderer.fonts, line, 1.0, true);
    builder.push_default(StyleProperty::FontSize(FONT));
    builder.push_default(FontFamily::Single(FontFamilyName::Generic(
        GenericFamily::Monospace,
    )));
    let mut layout = builder.build(line);
    layout.break_all_lines(None);
    layout
}

/// `line` as it fits `width` drawn: whole, or its longest start that fits with an ellipsis.
fn fit(renderer: &mut Renderer, line: &str, width: f32) -> String {
    if shaped(renderer, line).width() <= width {
        return line.to_owned();
    }
    let chars: Vec<char> = line.chars().collect();
    let cut = |count: usize| chars[..count].iter().collect::<String>() + "…";
    let (mut fits, mut over) = (0, chars.len());
    while over - fits > 1 {
        let mid = (fits + over) / 2;
        if shaped(renderer, &cut(mid)).width() <= width {
            fits = mid;
        } else {
            over = mid;
        }
    }
    cut(fits)
}

fn text(renderer: &mut Renderer, line: &str, [x, y]: [f32; 2], paints: &mut Vec<Paint>) {
    let layout = shaped(renderer, line);
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let run = glyph_run.run();
            let baseline = glyph_run.baseline();
            let mut advance = glyph_run.offset();
            let glyphs: Vec<Glyph> = glyph_run
                .glyphs()
                .map(|g| {
                    let glyph = Glyph {
                        id: g.id,
                        x: x + advance + g.x,
                        y: y + baseline - g.y,
                    };
                    advance += g.advance;
                    glyph
                })
                .collect();
            paints.push(Paint::Text {
                color: TEXT,
                font: run.font().clone(),
                size: run.font_size(),
                coordinates: run
                    .normalized_coords()
                    .iter()
                    .map(|v| v.to_bits())
                    .collect(),
                skew: 0.0,
                embolden: false,
                glyphs,
                ink: None,
                gradient: None,
            });
        }
    }
}

const PROBLEMS: [u8; 4] = [153, 27, 27, 235];
/// Diagnostics the banner names before it stops; the terminal has them all.
const PROBLEM_LINES: usize = 3;

/// The dev session's problems banner across the top of a `width`-wide page, below `top`
/// (logical px): the report's count and first diagnostics, over the build still running. With
/// its bounds, where a press copies the whole report; `copied` confirms the last one did.
pub(crate) fn problems(
    renderer: &mut Renderer,
    report: &str,
    width: f32,
    top: f32,
    copied: bool,
) -> (Vec<Paint>, [f32; 4]) {
    let room = width - MARGIN * 2.0 - PAD * 2.0;
    let lines: Vec<String> = banner_lines(report, copied)
        .into_iter()
        .map(|line| fit(renderer, &line, room))
        .collect();
    let x = MARGIN;
    let y = top + MARGIN;
    let height = PAD * 2.0 + LINE * lines.len() as f32;
    let bounds = [x, y, (width - MARGIN * 2.0).max(0.0), height];
    let mut paints = vec![
        Paint::Transform(Affine::IDENTITY),
        rect(PROBLEMS, bounds, 6.0),
    ];
    for (index, line) in lines.iter().enumerate() {
        text(
            renderer,
            line,
            [x + PAD, y + PAD + LINE * index as f32],
            &mut paints,
        );
    }
    (paints, bounds)
}

/// The banner's last line: how to take the whole report, or that the last press took it.
pub(crate) fn problems_hint(copied: bool) -> &'static str {
    if copied {
        "Copied all errors to the clipboard."
    } else {
        "Click to copy all errors · the last good build runs on"
    }
}

/// The report's first line (its count) and first diagnostics, then the hint; a diagnostic's
/// indented detail lines stay in the terminal and the copy.
fn banner_lines(report: &str, copied: bool) -> Vec<String> {
    let mut lines = report
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with(char::is_whitespace));
    let mut shown: Vec<String> = lines
        .by_ref()
        .take(PROBLEM_LINES + 1)
        .map(str::to_owned)
        .collect();
    if lines.next().is_some() {
        shown.push("… more in the terminal and the copy".to_owned());
    }
    shown.push(problems_hint(copied).to_owned());
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_problems_banner_names_the_count_and_first_diagnostics_then_the_hint() {
        let report = "5 type errors\n\
            pages/a.tsx:1:1: TS2345: one\n  detail of one\n\
            pages/b.tsx:2:1: TS2345: two\npages/c.tsx:3:1: TS2345: three\n\
            pages/d.tsx:4:1: TS2345: four\npages/e.tsx:5:1: TS2345: five";
        let lines = banner_lines(report, false);
        assert_eq!(lines[0], "5 type errors");
        assert_eq!(lines[1], "pages/a.tsx:1:1: TS2345: one");
        assert_eq!(lines[3], "pages/c.tsx:3:1: TS2345: three");
        assert_eq!(lines[4], "… more in the terminal and the copy");
        assert_eq!(lines.last().unwrap(), problems_hint(false));
        assert!(!lines.iter().any(|line| line.contains("detail")));
    }

    #[test]
    fn a_copy_turns_the_hint_into_its_confirmation() {
        let lines = banner_lines("1 type error\npages/a.tsx:1:1: TS2345: one", true);
        assert_eq!(lines.last().unwrap(), problems_hint(true));
    }

    #[test]
    fn a_line_too_long_for_the_banner_ends_in_an_ellipsis_inside_it() {
        let mut renderer = Renderer::default();
        let width = 200.0;
        assert_eq!(fit(&mut renderer, "1 type error", width), "1 type error");
        let long = format!("pages/a.tsx:1:1: TS2353: {}", "wide words ".repeat(20));
        let cut = fit(&mut renderer, &long, width);
        assert!(cut.ends_with('…'), "{cut}");
        assert!(shaped(&mut renderer, &cut).width() <= width);
        // The longest start that fits: one more character would not.
        let kept = cut.chars().count() - 1;
        let longer: String = long.chars().take(kept + 1).chain(['…']).collect();
        assert!(shaped(&mut renderer, &longer).width() > width);
    }
}
