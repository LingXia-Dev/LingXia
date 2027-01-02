//! Liuli's data text, in the other direction than its page: its letters keep their own order, and its
//! lines lie where the page's do.
use super::*;
use crate::scene::paint::Paint;

const PAGE: &str = r#"
import { Badge, DateInput, Item, ItemList, MetadataList, NumberInput, Table, TextInput, TimeInput, Timer, Token } from '@liulidesign/core';

const none = () => {};
// A cut leaves up to one letter of room: over these widths, some leave most of a wide one.
const cuts = [{ at: 26, className: 'max-w-26' }, { at: 27, className: 'max-w-27' }, { at: 28, className: 'max-w-28' }, { at: 29, className: 'max-w-29' }];
const columns = [{ field: 'name', header: 'A' }, { field: 'count', header: 'B', align: 'end' as const }, { field: 'note', header: 'C' }];
const summed = (of: string) => columns.map(column => column.field === 'note' ? column : { ...column, summary: () => `${column.header} of ${of} (all)` });

export function render() {
  return (
    <page className="bg-canvas">
      <view className="w-80 gap-4">
        <ItemList label="Items">
          <Item label="Plan 2.4 (beta)" description="יומן שינויים" startIcon="info" hasChevron onClick={none} />
          <Item label="מפת דרכים" description="Roadmap (draft)" endContent={<text>1</text>} />
          <Item label="Quarterly planning notes for the whole design team (final)" description="סיכום הפגישה הרבעונית של צוות העיצוב עם כל ההחלטות והמשימות" startIcon="info" />
          <Item label="A name beside a status that is cut short" labelEnd={<Badge label="New" />} />
          <Item label="Given" description={<text dir="rtl">אחת</text>} labelEnd={<text dir="rtl" className="w-32">שתיים</text>} />
          <Item label="Given" description={<text dir="ltr">One</text>} labelEnd={<text dir="ltr" className="w-32">Two</text>} />
          <Item label="Given" endContent={<text dir="rtl" className="w-40">שלוש</text>} />
          <Item label="Given" endContent={<text dir="ltr" className="w-40">Three</text>} />
          <Item label="Clamped" description="One line, then another, and then so many more words that the third is never drawn at all" descriptionLines={2} />
        </ItemList>
        <MetadataList label="Rows" items={[{ id: 'a', label: 'D', value: 'build-7 (arm64)' }, { id: 'b', label: 'E', value: 'ירושלים' }]} />
        <MetadataList label="Stacked" layout="stacked" columns={1} items={[{ id: 'a', label: 'F', value: 'build-8 (x64)' }]} />
        <MetadataList label="Given" layout="stacked" columns={1} className="text-center" items={[{ id: 'a', label: 'G', value: <text className="grow">Centered</text> }]} />
        <Item label="Centered label" description="תיאור" className="text-center" />
        <MetadataList label="Given" layout="stacked" columns={1} className="text-center" items={[{ id: 'a', label: 'H', value: 'Centered value' }]} />
        <Badge label="Waiting for a third look (3)" className="max-w-32 text-center" />
        <Badge label="Waiting for a second look (2)" className="max-w-32" />
        {cuts.map(({ at, className }) => (
          <view key={at} className="gap-1">
            <Token label={`Drawn ${at} WWWWWWWWWWWW`} className={className} />
            <Token label={`Press ${at} WWWWWWWWWWWW`} className={className} onClick={none} />
            <Token label={`Both ${at} WWWWWWWWWWWWWW`} className={className} onClick={none} onRemove={none} />
            <Token label={`Ends ${at} WWWWWWWWWWWWWW`} className={`${className} text-end`} onClick={none} onRemove={none} />
          </view>
        ))}
        <NumberInput label="Number" value={4071} onChange={none} />
        <DateInput label="Day" value="2026-03-05" onChange={none} data-testid="day" />
        <TimeInput label="Hour" value="09:30" onChange={none} data-testid="hour" />
        <DateInput label="Hint" value={null} onChange={none} placeholder="2026-03-05" data-testid="hint" />
        <text dir="rtl" className="tabular-nums" data-testid="day in Hebrew">5 במרץ 2026</text>
        <TextInput label="Phone" type="tel" value="+1 (555) 010-7788" onChange={none} />
        <TextInput label="Phone" type="tel" value="" onChange={none} placeholder="Mobile (home)" data-testid="phone hint" />
        <Timer seconds={3725} label="Left" />
        <Timer seconds={7325} size="lg" className="w-16 truncate" label="Cut" />
      </view>
      <Table label="Columns" layout="columns" keyField="name" columns={summed('whole')} defaultOpenRows={['Parent (1)']}
        rowChildren={row => row.name === 'Parent (1)' ? [{ name: 'Child (1)', count: '77', note: 'הערה' }] : undefined}
        rows={[{ name: 'Parent (1)', count: '1,204.50 (net)', note: 'Checked (twice)' }]} />
      <view className="w-64">
        <Table label="Stacked" data-testid="record" layout="stacked" keyField="name" columns={summed('record')}
          rows={[{ name: 'Lead (3)', count: '9', note: 'A longer remark that takes more than one line of the record (really)' }]} />
      </view>
    </page>
  );
}
"#;

/// Each text, the page's side its lines lie on, and whether a line leaves enough room to tell.
const TEXTS: [(&str, Side, bool); 30] = [
    ("Plan 2.4 (beta)", Side::Start, true),
    ("יומן שינויים", Side::Start, true),
    ("מפת דרכים", Side::Start, true),
    ("Roadmap (draft)", Side::Start, true),
    (
        "Quarterly planning notes for the whole design team (final)",
        Side::Start,
        true,
    ),
    (
        "סיכום הפגישה הרבעונית של צוות העיצוב עם כל ההחלטות והמשימות",
        Side::Start,
        true,
    ),
    (
        "A name beside a status that is cut short",
        Side::Start,
        false,
    ),
    (
        "One line, then another, and then so many more words that the third is never drawn at all",
        Side::Start,
        false,
    ),
    ("build-7 (arm64)", Side::Start, true),
    ("ירושלים", Side::Start, true),
    ("build-8 (x64)", Side::Start, true),
    ("Waiting for a second look (2)", Side::Start, true),
    ("1:02:05", Side::Start, true),
    // Cut: its mark comes after the digits.
    ("2:02:05", Side::Start, false),
    ("4071", Side::Start, true),
    ("hint", Side::Start, true),
    ("+1 (555) 010-7788", Side::Start, true),
    ("phone hint", Side::Start, true),
    ("A of whole (all)", Side::Start, true),
    ("B of whole (all)", Side::End, true),
    // As wide as their own text.
    ("A of record (all)", Side::Start, false),
    ("B of record (all)", Side::Start, false),
    ("Parent (1)", Side::Start, true),
    ("Child (1)", Side::Start, true),
    ("1,204.50 (net)", Side::End, true),
    ("77", Side::End, true),
    ("Checked (twice)", Side::Start, true),
    ("Lead (3)", Side::Start, true),
    // As wide as its own text: where its box lies is asked below.
    ("9", Side::End, false),
    (
        "A longer remark that takes more than one line of the record (really)",
        Side::Start,
        true,
    ),
];

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Start,
    End,
}

const SIZE: (u16, u16) = (900, 3000);

/// Texts whose side is not the page's: what an app gives a row or a list keeps its own, and a
/// string follows an alignment the app set.
const SET: [(&str, At); 11] = [
    ("אחת", At::Right),
    ("שתיים", At::Right),
    ("שלוש", At::Right),
    ("One", At::Left),
    ("Two", At::Left),
    ("Three", At::Left),
    ("Centered", At::Center),
    ("Centered label", At::Center),
    ("תיאור", At::Center),
    ("Centered value", At::Center),
    ("Waiting for a third look (3)", At::Center),
];

#[derive(Clone, Copy)]
enum At {
    Left,
    Center,
    Right,
}

fn shown(language: &str, text_scale: f32) -> crate::DisplayList {
    static MODULE: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| hot_swap::written_page_module(PAGE));
    let mut page = ViewSession::new(&MODULE).unwrap();
    page.set_environment(serde_json::json!({
        "appearance": "light", "insets": {"top": 0, "right": 0, "bottom": 0, "left": 0},
        "keyboard": {"height": 0}, "pointer": "coarse", "os": "unknown", "language": language, "canDock": false,
        "reducedMotion": true, "textScale": [[0.0, 0.0], [16384.0, 16384.0 * text_scale]],
    }))
    .unwrap();
    let surface = crate::session::lifecycle::SurfaceTicket::new(1);
    page.set_animation_surface(Some(surface), Duration::ZERO)
        .unwrap();
    let frame = |page: &mut ViewSession| {
        page.prepare_view_animated(SIZE.0, SIZE.1, 1.0, true, None, Duration::ZERO, Ok)
            .unwrap()
    };
    let mut display = frame(&mut page);
    while page.report_frame_events().unwrap() {
        display = frame(&mut page);
    }
    display
}

/// A text, or the field with that test id, as drawn: its box, and its glyphs as `(line, x, id)` from the left.
fn drawn(display: &crate::DisplayList, text: &str) -> ([f32; 4], Vec<(i32, f32, u32)>) {
    let (bounds, mut glyphs) = display
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.text == text || node.test_id == text)
        .find_map(|(index, node)| {
            let glyphs: Vec<_> = display.retained.commands[display.retained.ranges[index].clone()]
                .iter()
                .filter_map(|paint| match paint {
                    Paint::Text { glyphs, .. } => Some(glyphs),
                    _ => None,
                })
                .flatten()
                .map(|glyph| (glyph.y.round() as i32, glyph.x, glyph.id))
                .collect();
            (!glyphs.is_empty()).then_some((node.bounds, glyphs))
        })
        .unwrap_or_else(|| panic!("{text} is not drawn"));
    glyphs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    (bounds, glyphs)
}

/// The room each line's ink leaves at the left and at the right of the text's box.
fn gaps(display: &crate::DisplayList, pixels: &[u8], text: &str) -> Vec<[f32; 2]> {
    let (bounds, glyphs) = drawn(display, text);
    let mut lines: Vec<i32> = glyphs.iter().map(|glyph| glyph.0).collect();
    lines.dedup();
    let height = bounds[3] / lines.len() as f32;
    // Text is dark and every ground under it light.
    let is_ink = |x: usize, y: usize| pixels[(y * SIZE.0 as usize + x) * 4 + 1] < 128;
    let (left, right) = (bounds[0], bounds[0] + bounds[2]);
    (0..lines.len())
        .map(|line| {
            let top = bounds[1] + height * line as f32;
            let rows = top.ceil() as usize..(top + height).floor() as usize;
            let (x0, x1) = (left.ceil() as usize, right.floor() as usize);
            let inked = |x: &usize| rows.clone().any(|y| is_ink(*x, y));
            let first = (x0..x1).find(inked).expect("ink") as f32;
            let last = (x0..x1).rev().find(inked).unwrap() as f32 + 1.0;
            [first - left, right - last]
        })
        .collect()
}

#[test]
fn data_text_lies_on_the_pages_side_in_its_own_order() {
    let pages = ["en", "he"].map(|language| shown(language, 1.0));
    let pictures = ["en", "he"].map(|language| shown(language, 1.0).rasterize().unwrap().pixels);
    let mut wrong = Vec::new();
    for (text, side, is_roomy) in TEXTS {
        for (rtl, page) in pages.iter().enumerate() {
            let gaps = gaps(page, pictures[rtl].data_as_u8_slice(), text);
            let at = usize::from((rtl == 1) == (side == Side::Start));
            if gaps.iter().any(|gap| gap[at] > 3.5) {
                wrong.push(format!("{text}, rtl {rtl}: {gaps:?}"));
            }
            if is_roomy && gaps.iter().all(|gap| gap[0].max(gap[1]) < 8.0) {
                wrong.push(format!("{text}, rtl {rtl}: too narrow to tell, {gaps:?}"));
            }
        }
        let [ltr, rtl] = pages.each_ref().map(|page| {
            let glyphs = drawn(page, text).1;
            glyphs.into_iter().map(|glyph| glyph.2).collect::<Vec<_>>()
        });
        assert_eq!(ltr, rtl, "{text}: the same letters from left to right");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // A record's figure keeps the end edge, as far in as its name is from the start.
    for (rtl, page) in pages.iter().enumerate() {
        let record = page
            .nodes
            .iter()
            .find(|node| node.test_id == "record-Lead (3)");
        let record = record.expect("the record").bounds;
        let [name, figure] = ["Lead (3)", "9"].map(|text| drawn(page, text).0);
        let left = |it: [f32; 4]| it[0] - record[0];
        let right = |it: [f32; 4]| record[0] + record[2] - it[0] - it[2];
        let (start, end) = if rtl == 1 {
            (right(name), left(figure))
        } else {
            (left(name), right(figure))
        };
        assert!((start - end).abs() <= 1.0, "rtl {rtl}: {start} and {end}");
    }
    // A level sets a row in from the page's start.
    for (rtl, page) in pages.iter().enumerate() {
        let [parent, child] = ["Parent (1)", "Child (1)"].map(|text| drawn(page, text).0);
        let inset = if rtl == 1 {
            parent[0] + parent[2] - child[0] - child[2]
        } else {
            child[0] - parent[0]
        };
        assert_eq!(inset, 20.0, "rtl {rtl}");
    }
}

#[test]
fn an_apps_own_alignment_stands() {
    let mut wrong = Vec::new();
    // At large text a row's end content goes under its words.
    for scale in [1.0, 2.0] {
        for language in ["en", "he"] {
            let page = shown(language, scale);
            let picture = shown(language, scale).rasterize().unwrap().pixels;
            for (text, at) in SET {
                let gaps = gaps(&page, picture.data_as_u8_slice(), text);
                let near = 3.5 * scale;
                let stands = |[left, right]: [f32; 2]| match at {
                    At::Left => left < near && right > 8.0,
                    At::Right => right < near && left > 8.0,
                    At::Center => (left - right).abs() < near,
                };
                if !gaps.iter().all(|gap| stands(*gap)) {
                    wrong.push(format!("{text}, {language} at {scale}: {gaps:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_cut_token_keeps_to_its_side() {
    let mut wrong = Vec::new();
    for (rtl, language) in ["en", "he"].into_iter().enumerate() {
        let page = shown(language, 1.0);
        let picture = shown(language, 1.0).rasterize().unwrap().pixels;
        for (kind, rest, side) in [
            ("Drawn", "WWWWWWWWWWWW", Side::Start),
            ("Press", "WWWWWWWWWWWW", Side::Start),
            ("Both", "WWWWWWWWWWWWWW", Side::Start),
            ("Ends", "WWWWWWWWWWWWWW", Side::End),
        ] {
            let cuts = [26, 27, 28, 29].map(|at| {
                gaps(
                    &page,
                    picture.data_as_u8_slice(),
                    &format!("{kind} {at} {rest}"),
                )[0]
            });
            let near = usize::from((rtl == 1) == (side == Side::Start));
            let far = 1 - near;
            let is_near = cuts.iter().all(|gap| gap[near] < 3.0);
            if !is_near || cuts.iter().all(|gap| gap[far] < 7.0) {
                wrong.push(format!("{kind}, {language}: {cuts:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_picked_day_and_hour_lie_on_the_pages_side() {
    for (rtl, language) in ["en", "he"].into_iter().enumerate() {
        let page = shown(language, 1.0);
        let picture = shown(language, 1.0).rasterize().unwrap().pixels;
        // Each language writes them its own way, so they are found by their field.
        for field in ["day", "hour"] {
            let gap = gaps(&page, picture.data_as_u8_slice(), field)[0];
            assert!(
                gap[rtl] < 3.5 && gap[1 - rtl] > 8.0,
                "{field}, {language}: {gap:?}"
            );
        }
    }
}

#[test]
fn a_hebrew_day_reads_from_right_to_left() {
    let page = shown("he", 1.0);
    let [field, text] = ["day", "day in Hebrew"].map(|at| {
        let glyphs = drawn(&page, at).1;
        glyphs.into_iter().map(|glyph| glyph.2).collect::<Vec<_>>()
    });
    assert_eq!(field, text, "day, month and year from the right");
}
