//! `text-autospace`: the gap between Chinese or Japanese and the letters and digits beside it.
//! It is letter spacing after the character before the border, so the text itself stays as it is.
use std::ops::Range;

use crate::text::style::{Family, TextStyle};

/// A gap's share of the font size.
pub(crate) const SPACE: f32 = 0.125;
/// The most gaps one text gets. Each is a style of its own, and a layout holds 65,535 of those.
const GAPS: usize = 4096;

/// A border between the two scripts.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Border {
    /// The character before it, with its combining marks.
    pub(crate) before: Range<usize>,
    /// Where the character after it starts.
    pub(crate) at: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// Han and kana, but not their punctuation.
    Wide,
    /// Letters and digits of the scripts written like Latin.
    Narrow,
    /// `%` and `#`, which are as the digit they touch.
    Sign,
    Other,
}

/// The borders in `text` that get a gap. None where both sides are set in monospace, whose
/// columns it would break, at `edges`, and in a text with letters written from right to left,
/// whose lines do not end at their last character.
pub(crate) fn borders(
    text: &str,
    style: &TextStyle,
    runs: &[(Range<usize>, &TextStyle)],
    edges: Option<[usize; 2]>,
) -> Vec<Border> {
    let mono = |at: usize| {
        let next = runs.partition_point(|(range, _)| range.end <= at);
        let family = match runs.get(next) {
            Some((range, run)) if range.start <= at => &run.family,
            _ => &style.family,
        };
        is_mono(family)
    };
    let mut found = Vec::new();
    // Every Han character and kana starts with a byte this high.
    if !text.bytes().any(|byte| byte >= 0xe3) || style.rtl || has_rtl(text) {
        return found;
    }
    // The character before, as itself, as a side and where it lies.
    let mut before: Option<(char, Side, Range<usize>)> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if is_isolate(c) {
            continue;
        }
        if is_mark(c) {
            if let Some((_, side, range)) = &mut before {
                range.end = at + c.len_utf8();
                // A keycap is a picture, not the digit in it.
                if c == '\u{20e3}' {
                    *side = Side::Other;
                    found.pop_if(|border: &mut Border| border.at == range.start);
                }
            }
            continue;
        }
        let side = match side(c) {
            Side::Sign
                if before.as_ref().is_some_and(|(c, ..)| c.is_ascii_digit())
                    || chars.peek().is_some_and(|(_, c)| c.is_ascii_digit()) =>
            {
                Side::Narrow
            }
            side => side,
        };
        if let Some((_, last, range)) = &before
            && matches!(
                (*last, side),
                (Side::Wide, Side::Narrow) | (Side::Narrow, Side::Wide)
            )
            && !(mono(range.start) && mono(at))
            && edges.is_none_or(|edges| !edges.contains(&at))
        {
            found.push(Border {
                before: range.clone(),
                at,
            });
            if found.len() == GAPS {
                break;
            }
        }
        before = Some((c, side, at..at + c.len_utf8()));
    }
    found
}

fn is_mono(family: &Family) -> bool {
    family.generic() == parley::style::GenericFamily::Monospace
}

fn side(c: char) -> Side {
    match c {
        '%' | '#' => Side::Sign,
        '\u{3005}'..='\u{3007}'
        | '\u{3021}'..='\u{3029}'
        | '\u{3038}'..='\u{303b}'
        | '\u{3041}'..='\u{3096}'
        | '\u{309d}'..='\u{309f}'
        | '\u{30a1}'..='\u{30fa}'
        | '\u{30fc}'..='\u{30ff}'
        | '\u{31f0}'..='\u{31ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{3ffff}' => Side::Wide,
        '\0'..='\u{58f}' | '\u{1e00}'..='\u{1fff}' if c.is_alphanumeric() => Side::Narrow,
        _ => Side::Other,
    }
}

/// The controls set round a run with a direction of its own.
fn is_isolate(c: char) -> bool {
    matches!(c, '\u{2066}'..='\u{2069}')
}

/// Drawn on the character before it.
fn is_mark(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{36f}'
        | '\u{1ab0}'..='\u{1aff}'
        | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}'
        | '\u{3099}'..='\u{309a}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{e0100}'..='\u{e01ef}')
}

/// Whether `text` holds letters written from right to left.
pub(crate) fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c,
            '\u{590}'..='\u{8ff}'
            | '\u{200f}'
            | '\u{202b}'
            | '\u{202e}'
            | '\u{2067}'
            | '\u{fb1d}'..='\u{fdff}'
            | '\u{fe70}'..='\u{fefe}'
            | '\u{10800}'..='\u{10fff}'
            | '\u{1e800}'..='\u{1efff}')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with a `|` at each border.
    fn marked(text: &str, mono: Option<Range<usize>>) -> String {
        use crate::scene::test_prelude::*;
        let records = [node(crate::protocol::tag::TEXT, None, "", &[])];
        let style = crate::text::style::computed(&records, &[false]).remove(0);
        let mut code = style.clone();
        code.family = Family::Mono;
        let runs: Vec<_> = mono.into_iter().map(|range| (range, &code)).collect();
        let mut out = text.to_owned();
        for border in borders(text, &style, &runs, None).iter().rev() {
            out.insert(border.at, '|');
        }
        out
    }

    #[test]
    fn a_border_is_between_han_or_kana_and_letters_or_digits() {
        for (text, expected) in [
            ("使用iPhone拍照", "使用|iPhone|拍照"),
            ("涨了20%的", "涨了|20%|的"),
            ("第#3名", "第|#3|名"),
            ("用C#写", "用|C#写"),
            ("共¥99元", "共¥99|元"),
            ("約10分でテストA完了", "約|10|分でテスト|A|完了"),
            ("已有 3 个，见“A”（B）。C", "已有 3 个，见“A”（B）。C"),
            ("版本e\u{301}é好", "版本|e\u{301}é|好"),
            ("按1\u{fe0f}\u{20e3}继续", "按1\u{fe0f}\u{20e3}继续"),
            ("中한글文ไทย", "中한글文ไทย"),
            ("שלום 使用GPU渲染", "שלום 使用GPU渲染"),
            ("用\u{2068}Ana\u{2069}的", "用\u{2068}|Ana\u{2069}|的"),
            ("plain text 20%", "plain text 20%"),
        ] {
            assert_eq!(marked(text, None), expected);
        }
    }

    #[test]
    fn code_beside_prose_has_a_gap_and_mixed_code_has_none() {
        let text = "运行npm安装";
        assert_eq!(marked(text, Some(6..9)), "运行|npm|安装");
        assert_eq!(marked(text, Some(0..text.len())), text);
    }
}
