//! How a paragraph breaks round an email address or a URL, at every width.
use crate::scene::paint::Paint;
use std::ops::Range;

/// A paragraph with bold text before an address that has no space on either side.
const NOTICE: &str = "本页说明服务的使用方式，请在开始之前仔细阅读。*重要的内容以加粗的方式提示，并附有简短的说明。* 如有疑问，可通过[support@example.com]联系我们。您的选择在确认之后生效，需要更改时可以随时回到本页，重新选择之后再次确认，原有的记录不会丢失。";

/// Text with its addresses and URLs marked: `[…]` as a link, `{…}` as plain text. `*…*` is bold.
struct Sample {
    text: String,
    children: String,
    links: Vec<Range<usize>>,
}

fn sample(markup: &str) -> Sample {
    let marks = ['*', '[', ']', '{', '}'];
    let (mut text, mut children, mut links) = (String::new(), String::new(), Vec::new());
    let mut open = None;
    for piece in markup.split_inclusive(marks) {
        let body = piece.trim_end_matches(marks);
        let start = text.len();
        text.push_str(body);
        if matches!(open, Some('[' | '{')) {
            links.push(start..text.len());
        }
        if !body.is_empty() {
            let string = serde_json::to_string(body).unwrap();
            children.push_str(&match open {
                Some('*') => format!(",h('span',{{style:{{fontWeight:700}}}},{string})"),
                Some('[') => format!(",h('link',{{'data-testid':'link',onClick(){{}}}},{string})"),
                _ => format!(",{string}"),
            });
        }
        open = piece
            .chars()
            .last()
            .filter(|mark| matches!(mark, '[' | '{') || (*mark == '*' && open != Some('*')));
    }
    Sample {
        text,
        children,
        links,
    }
}

/// Without automatic gaps, so that a line is as wide as its characters.
fn paragraph(sample: &Sample, style: &str) -> String {
    format!(
        "h('text',{{'data-testid':'p',dir:'auto',style:{{textAutospace:'no-autospace',userSelect:'text',fontSize:16,flexShrink:0,{style}}}}}{})",
        sample.children
    )
}

fn page(render: &str) -> crate::ViewSession {
    crate::ViewSession::new(&crate::session::tests::source(&format!(
        "function render(){{return {render}}}"
    )))
    .unwrap()
}

/// A drawn paragraph: the bytes and the width, hanging spaces aside, of each line.
struct Drawn {
    lines: Vec<(Range<usize>, f32)>,
    height: f32,
    layout: std::sync::Arc<parley::Layout<crate::text::RunBrush>>,
    bounds: [f32; 4],
}

fn drawn(display: &crate::DisplayList) -> Vec<Drawn> {
    display
        .retained
        .selectables
        .iter()
        .zip(display.nodes.iter())
        .filter_map(|(paragraph, node)| {
            let layout = paragraph.as_ref()?.layout.clone();
            Some(Drawn {
                lines: layout
                    .lines()
                    .map(|line| {
                        let metrics = line.metrics();
                        (line.text_range(), metrics.advance - metrics.hanging_advance)
                    })
                    .collect(),
                height: layout.height(),
                bounds: node.bounds,
                layout,
            })
        })
        .collect()
}

/// What a paragraph may do at any width, from its text alone.
struct Rules<'a> {
    sample: &'a Sample,
    /// Where Unicode lets a line start, each address and URL taken as one word.
    unicode: Vec<usize>,
    /// Whether a line may start between any two characters when nothing else is left.
    anywhere: bool,
    /// The advance from the paragraph's start to each byte.
    advance: Vec<f64>,
}

impl<'a> Rules<'a> {
    fn new(
        sample: &'a Sample,
        style: &str,
        layout: &parley::Layout<crate::text::RunBrush>,
    ) -> Self {
        let text = &sample.text;
        let break_all = style.contains("break-all");
        let mut words = text.clone();
        for link in sample.links.iter().filter(|_| !break_all) {
            words.replace_range(link.clone(), &"a".repeat(link.len()));
        }
        let mut layouts = parley::LayoutContext::<()>::new();
        let mut fonts = crate::text::fonts::context();
        let mut builder = layouts.ranged_builder(&mut fonts, &words, 1.0, true);
        if break_all {
            builder.push_default(parley::StyleProperty::WordBreak(
                parley::WordBreak::BreakAll,
            ));
        }
        let mut reference = builder.build(&words);
        reference.break_all_lines(Some(0.0));
        let mut unicode: Vec<usize> = reference
            .lines()
            .skip(1)
            .map(|line| line.text_range().start)
            .collect();
        // A list of addresses without spaces breaks between them.
        unicode.extend(
            sample
                .links
                .iter()
                .map(|link| link.start)
                .filter(|&start| text[..start].ends_with([',', ';'])),
        );
        unicode.sort_unstable();
        unicode.dedup();
        let mut advance = vec![0.0; text.len() + 1];
        for line in layout.lines() {
            for cluster in line.runs().flat_map(|run| run.clusters()) {
                advance[cluster.text_range().start + 1] += f64::from(cluster.advance());
            }
        }
        for at in 1..advance.len() {
            advance[at] += advance[at - 1];
        }
        Self {
            sample,
            unicode,
            anywhere: style.contains("overflowWrap"),
            advance,
        }
    }

    /// The width of `range` on one line, its trailing spaces hanging.
    fn width(&self, range: Range<usize>) -> f64 {
        let end = range.start + self.sample.text[range.clone()].trim_end().len();
        self.advance[end] - self.advance[range.start]
    }

    /// A link with what no line may end between: `（ana@example.com）。`
    fn unit(&self, link: &Range<usize>) -> Range<usize> {
        let text = &self.sample.text;
        let start = self.unicode.iter().rfind(|&&at| at <= link.start);
        let end = self.unicode.iter().find(|&&at| at >= link.end);
        start.copied().unwrap_or(0)..end.copied().unwrap_or(text.len())
    }

    /// Where a line may start inside `link`: before an address's `@` and its domain's dots; in a
    /// URL after slashes and hyphens and before dots. Never so that one or two letters end alone.
    fn inner(&self, link: &Range<usize>) -> Vec<usize> {
        let text = &self.sample.text[link.clone()];
        let at = text.find('@').filter(|_| !text.contains("://"));
        let mut inner: Vec<usize> = Vec::new();
        for (i, after) in text.char_indices().skip(1) {
            let before = text[..i].chars().last().unwrap();
            let open = match at {
                Some(at) => i == at || (i > at && after == '.'),
                None => {
                    (before == '/' && after != '/')
                        || before == '-'
                        || (after == '.' && before.is_alphanumeric())
                }
            };
            let left = text[i..].chars().filter(|c| c.is_alphanumeric()).count();
            if open && (inner.is_empty() || left > 2) {
                inner.push(link.start + i);
            }
        }
        inner
    }

    fn check(&self, drawn: &Drawn, width: f32) {
        let text = &self.sample.text;
        let lines: Vec<&str> = drawn
            .lines
            .iter()
            .map(|(at, _)| &text[at.clone()])
            .collect();
        let shown = format!("{width}: {lines:?}");
        assert_eq!(lines.concat(), *text, "a character is missing at {shown}");

        let whole: Vec<bool> = self
            .sample
            .links
            .iter()
            .map(|link| {
                let address = !text[link.clone()].contains('/') && text[link.clone()].contains('@');
                address && self.width(self.unit(link)) <= f64::from(width)
            })
            .collect();
        for (link, _) in self
            .sample
            .links
            .iter()
            .zip(&whole)
            .filter(|(_, whole)| **whole)
        {
            assert!(
                !drawn
                    .lines
                    .iter()
                    .any(|(at, _)| link.start < at.start && at.start < link.end),
                "{:?} fits a line whole and is cut at {shown}",
                &text[link.clone()]
            );
        }

        let links = || self.sample.links.iter().zip(&whole);
        let mut opportunities = self.unicode.clone();
        opportunities
            .retain(|&at| !links().any(|(link, whole)| *whole && link.start < at && at < link.end));
        for (link, _) in self
            .sample
            .links
            .iter()
            .zip(&whole)
            .filter(|(_, whole)| !**whole)
        {
            opportunities.extend(self.inner(link));
        }
        opportunities.sort_unstable();
        opportunities.dedup();
        let next = |from: usize| {
            let found = opportunities.iter().find(|&&at| at > from).copied();
            found.unwrap_or(text.len())
        };
        for (at, advance) in &drawn.lines {
            let end = at.start + text[at.clone()].trim_end().len();
            if *advance > width + 0.02 {
                assert!(
                    next(at.start) >= end
                        && (!self.anywhere || text[at.start..end].chars().count() == 1),
                    "{:?} runs past the column at {shown}",
                    &text[at.clone()]
                );
            }
        }
        for pair in drawn.lines.windows(2) {
            let (line, start) = (pair[0].0.start, pair[1].0.start);
            let cut = self.sample.links.iter().find(|link| {
                link.start < start && text[start..link.end.max(start)].starts_with('@')
            });
            let piece = if let Some(link) = cut {
                // A domain begins its line, whole while it fits there.
                self.unit(link).end
            } else if opportunities.contains(&start) {
                next(start)
            } else {
                assert!(self.anywhere, "a line starts mid-word at {shown}");
                assert!(next(line) > start, "a word is cut too early at {shown}");
                start + text[start..].chars().next().unwrap().len_utf8()
            };
            assert!(
                self.width(line..piece) > f64::from(width) - 0.02,
                "{:?} ends early, before {:?}, at {shown}",
                &text[line..start],
                &text[start..piece]
            );
        }

        assert!(
            (drawn.bounds[3] - drawn.height).abs() < 1.0,
            "measured {} and drawn {} high at {shown}",
            drawn.bounds[3],
            drawn.height
        );
    }
}

fn holds_at_every_width(markup: &str, style: &str, widths: impl Iterator<Item = u16>) {
    let sample = sample(markup);
    let mut page = page(&format!("h('view',{{}},{})", paragraph(&sample, style)));
    let wide = page.layout(400, 400, 1.0).unwrap();
    let rules = Rules::new(&sample, style, &drawn(&wide)[0].layout);
    for width in widths {
        let display = page.layout(width, 400, 1.0).unwrap();
        rules.check(&drawn(&display)[0], f32::from(width));
    }
}

const SAMPLES: &[&str] = &[
    NOTICE,
    // Not a link, after a space, before a space.
    "如有疑问，可通过{support@example.com}联系我们。您的选择在确认之后生效，之后仍可以随时更改。",
    "如有疑问，可通过 {support@example.com} 联系我们。您的选择在确认之后生效，之后仍可以随时更改。",
    // Two addresses, brackets, a list.
    "请写信给{ana@example.com}或[bob.long.name@mail.example.org]，我们会尽快回复，并说明之后的步骤。",
    "联系人（{ana@example.com}）、（{bob@example.org}）会在两个工作日之内回复您的来信，请耐心等候。",
    "Copies go to {ana@example.com},{bob@example.org};{carol@example.net} and nobody else.",
    // A URL, alone and beside an address.
    "请访问{https://docs.example.com/guides/house/open-hours}查看完整的说明，或联系[help@example.com]。",
    "请访问{www.example.com}查看完整的说明，其中列出了所有的步骤，以及常见的问题和回答。",
    // Longer than most columns.
    "可通过{desk.house.manager.in.the.region@post.mail.example.com}联系我们，之后仍可以随时更改。",
    // Another word that does not fit leaves the address as it is.
    "Write to {ana@example.com} about Bundesausbildungsverordnungen and then to {bob@example.org}.",
    // Letters beside an address in scripts without spaces, and in one written right to left.
    "お問い合わせは{support@example.com}までご連絡ください。規約の変更はこのページでお知らせします。",
    "문의는 {support@example.com}으로 보내 주세요. 약관의 변경은 이 페이지에서 알려 드립니다.",
    "กรุณาติดต่อ{support@example.com}เพื่อสอบถามข้อมูลเพิ่มเติมเกี่ยวกับการใช้งานและสิทธิของคุณ",
    "اكتب إلى {support@example.com} إذا كان لديك سؤال حول الشروط أو حول حقوقك.",
    "Fragen (an {jörg.müller@example.com}) beantworten wir gern, meist am selben Tag.",
];

#[test]
fn a_line_is_full_and_fits_and_an_address_that_fits_is_whole() {
    for markup in SAMPLES {
        for style in ["", "overflowWrap:'anywhere'", "wordBreak:'break-all'"] {
            holds_at_every_width(markup, style, (12..760).step_by(9));
        }
    }
    holds_at_every_width(NOTICE, "", 560..760);
}

/// A URL whose query has 200 characters and nowhere to break.
fn long_url() -> String {
    format!("https://example.com/open?token={}", "x7k2m9q4s8".repeat(20))
}

#[test]
fn a_long_query_is_cut_rather_than_run_past_the_column() {
    let markup = format!("打开{{{}}}即可继续，之后仍可以随时更改。", long_url());
    for style in [
        "overflowWrap:'anywhere'",
        "overflowWrap:'break-word'",
        "wordBreak:'break-all'",
    ] {
        holds_at_every_width(&markup, style, 12..760);
    }
}

#[test]
fn a_textarea_cuts_a_long_word_unless_told_not_to() {
    let value = format!("打开 {} 即可继续。", long_url());
    let field = |style: &str| {
        page(&format!(
            "h('view',{{}},h('textarea',{{value:{},'aria-label':'Note',style:{{width:'100%',padding:0,borderWidth:0,fontSize:16{style}}}}}))",
            serde_json::to_string(&value).unwrap()
        ))
    };
    let widest = |page: &mut crate::ViewSession, width: u16| {
        let display = page.layout(width, 400, 1.0).unwrap();
        let editor = display.retained.inputs.iter().flatten().next().unwrap();
        editor.layout.lines().fold(0.0_f32, |widest, line| {
            widest.max(line.metrics().advance - line.metrics().hanging_advance)
        })
    };
    let (mut default, mut normal) = (field(""), field(",overflowWrap:'normal'"));
    for width in (40..760).step_by(20) {
        assert!(
            widest(&mut default, width) <= f32::from(width) + 0.02,
            "{width}"
        );
        assert!(widest(&mut normal, width) > f32::from(width), "{width}");
    }
}

#[test]
fn an_address_in_a_chinese_notice_draws_and_hits_as_one_piece() {
    let notice = sample(NOTICE);
    let mut page = page(&format!("h('view',{{}},{})", paragraph(&notice, "")));
    for width in [340, 480, 675] {
        let display = page.layout(width, 600, 1.0).unwrap();
        let link = display.nodes.iter().find(|n| n.test_id == "link").unwrap();
        assert_eq!(link.hit_rects.len(), 1, "{width}: {:?}", link.hit_rects);
        for paint in display.retained.commands.iter() {
            if let Paint::Text { glyphs, .. } = paint {
                assert!(
                    glyphs.iter().all(|glyph| glyph.x < f32::from(width)),
                    "{width}: a glyph lies past the column"
                );
            }
        }
    }
}

#[test]
fn a_centred_line_that_ends_before_an_address_stays_centred() {
    let sample = sample("Write to us at {desk@ferries.example} today or tomorrow");
    let mut page = page(&format!(
        "h('view',{{}},{})",
        paragraph(&sample, "textAlign:'center'")
    ));
    for width in (60..260).step_by(5) {
        let display = page.layout(width, 400, 1.0).unwrap();
        let paragraph = &drawn(&display)[0];
        assert!(paragraph.lines.len() > 1);
        for (line, (_, content)) in paragraph.layout.lines().zip(&paragraph.lines) {
            let free = (f32::from(width) - content).max(0.0);
            assert!(
                (line.metrics().offset - free / 2.0).abs() < 0.1,
                "{width}: a line {content} wide starts at {}",
                line.metrics().offset
            );
        }
    }
}

#[test]
fn a_box_as_wide_as_its_longest_line_keeps_its_lines() {
    let sample = sample(NOTICE);
    let mut page = page(&format!(
        "h('view',{{}},{},{})",
        paragraph(&sample, ""),
        paragraph(&sample, "alignSelf:'flex-start'")
    ));
    for width in (90..700).step_by(13) {
        let display = page.layout(width, 4000, 1.0).unwrap();
        let [column, shrunk] = &drawn(&display)[..] else {
            panic!("two paragraphs")
        };
        let bytes =
            |drawn: &Drawn| -> Vec<_> { drawn.lines.iter().map(|(at, _)| at.clone()).collect() };
        assert_eq!(bytes(column), bytes(shrunk), "{width}");
        assert_eq!(column.bounds[3], shrunk.bounds[3], "{width}");
    }
}

#[test]
fn list_rows_holding_an_address_stand_as_high_as_their_lines() {
    let sample = sample(NOTICE);
    let mut page = page(&format!(
        "h('view',{{style:{{height:600}}}},h(listTag,{{count:30,style:{{height:600}},row:i=>{}}}))",
        paragraph(&sample, "")
    ));
    for width in [240, 337, 675] {
        let display = page.layout(width, 600, 1.0).unwrap();
        let rows = drawn(&display);
        assert!(rows.len() > 2, "{width}: {}", rows.len());
        for row in &rows {
            assert!((row.bounds[3] - row.height).abs() < 1.0, "{width}");
        }
        for pair in rows.windows(2) {
            let bottom = pair[0].bounds[1] + pair[0].bounds[3];
            assert!((pair[1].bounds[1] - bottom).abs() < 1.0, "{width}");
        }
    }
}
