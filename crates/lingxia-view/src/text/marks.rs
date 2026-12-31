//! Punctuation Latin and Chinese share, and draw differently: a mark that stands against Chinese
//! or Japanese is drawn in the font of the character beside it, and a pair of quotes in one font.
use parley::FontContext;
use parley::style::{FontFamily, FontFamilyName};
use std::ops::Range;

fn is_mark(c: char) -> bool {
    matches!(c, '“' | '”' | '‘' | '’' | '…' | '—')
}

/// Chinese and Japanese, with the punctuation and the wide forms only they use.
fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{3001}'..='\u{30ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff01}'..='\u{ff9f}'
        | '\u{20000}'..='\u{3ffff}')
}

struct Mark {
    range: Range<usize>,
    c: char,
    /// The Chinese or Japanese character whose font it takes.
    beside: Option<char>,
}

/// Which quotes `c` is one of, and whether it opens.
fn quote(c: char) -> Option<(usize, bool)> {
    match c {
        '“' => Some((0, true)),
        '”' => Some((0, false)),
        '‘' => Some((1, true)),
        '’' => Some((1, false)),
        _ => None,
    }
}

/// The stretches of marks in `text` that go with Chinese or Japanese, each with the character.
fn stretches(text: &str) -> Vec<(Range<usize>, char)> {
    let mut marks: Vec<Mark> = Vec::new();
    // The quotes still open, and how many of either kind.
    let (mut open, mut waiting) = (Vec::new(), [0usize; 2]);
    let mut before = None;
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if !is_mark(c) {
            before = Some(c);
            continue;
        }
        let first = marks.len();
        let mut next = Some((start, c));
        while let Some((at, c)) = next {
            let range = at..at + c.len_utf8();
            marks.push(Mark {
                range,
                c,
                beside: None,
            });
            next = chars.next_if(|(_, c)| is_mark(*c));
        }
        let around = [before, chars.peek().map(|(_, c)| *c)];
        let beside = around.into_iter().flatten().find(|c| is_cjk(*c));
        for mark in &mut marks[first..] {
            mark.beside = beside;
        }
        let letter = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() && !is_cjk(c));
        let apostrophe = marks.len() == first + 1 && c == '’' && around.into_iter().all(letter);
        if !apostrophe {
            for at in first..marks.len() {
                pair(&mut marks, at, &mut open, &mut waiting);
            }
        }
    }
    let mut found: Vec<(Range<usize>, char)> = Vec::new();
    for mark in marks {
        let Some(beside) = mark.beside else { continue };
        match found.last_mut() {
            Some((range, same)) if range.end == mark.range.start && *same == beside => {
                range.end = mark.range.end;
            }
            _ => found.push((mark.range, beside)),
        }
    }
    found
}

/// Opens or closes the quote at `at`. Two that belong together go with one character, if either
/// stands against any; one left open inside them is passed over.
fn pair(marks: &mut [Mark], at: usize, open: &mut Vec<usize>, waiting: &mut [usize; 2]) {
    let Some((kind, opens)) = quote(marks[at].c) else {
        return;
    };
    if opens {
        open.push(at);
        waiting[kind] += 1;
        return;
    }
    if waiting[kind] == 0 {
        return;
    }
    while let Some(one) = open.pop() {
        let Some((other, _)) = quote(marks[one].c) else {
            continue;
        };
        waiting[other] -= 1;
        if other == kind {
            let beside = marks[one].beside.or(marks[at].beside);
            (marks[one].beside, marks[at].beside) = (beside, beside);
            return;
        }
    }
}

/// The ranges of `text` to draw in other families than their own, when a theme's files are among
/// those. `runs` are in order and apart; the rest is in `base`.
pub(crate) fn families(
    fonts: &mut FontContext,
    text: &str,
    base: &FontFamily<'static>,
    runs: &[(Range<usize>, FontFamily<'static>)],
) -> Vec<(Range<usize>, FontFamily<'static>)> {
    let mut found = Vec::new();
    for (range, beside) in stretches(text) {
        let mut at = range.start;
        while at < range.end {
            let next = runs.partition_point(|(run, _)| run.end <= at);
            let (own, end) = match runs.get(next) {
                Some((run, own)) if run.start <= at => (own, run.end),
                Some((run, _)) => (base, run.start),
                None => (base, range.end),
            };
            let end = end.min(range.end);
            found.extend(led(fonts, own, beside).map(|family| (at..end, family)));
            at = end;
        }
    }
    found
}

/// `family` with its first member that has `c` ahead of the others; `None` when it is that already.
fn led(
    fonts: &mut FontContext,
    family: &FontFamily<'static>,
    c: char,
) -> Option<FontFamily<'static>> {
    let FontFamily::List(list) = family else {
        return None;
    };
    let named = |name: &FontFamilyName<'static>| match name {
        FontFamilyName::Named(name) => Some(name.to_string()),
        FontFamilyName::Generic(_) => None,
    };
    if !list
        .iter()
        .filter_map(named)
        .any(|name| super::theme_fonts::is_of_theme(&name))
    {
        return None;
    }
    let first = list
        .iter()
        .position(|name| named(name).is_some_and(|name| has(fonts, &name, c)))
        .filter(|first| *first > 0)?;
    let mut list = list.to_vec();
    list[..=first].rotate_right(1);
    Some(FontFamily::List(list.into()))
}

fn has(fonts: &mut FontContext, family: &str, c: char) -> bool {
    let Some(family) = fonts.collection.family_by_name(family) else {
        return false;
    };
    family.fonts().iter().any(|font| {
        font.load(Some(&mut fonts.source_cache))
            .and_then(|data| font.charmap_index().charmap(data.data())?.map(c))
            .is_some_and(|glyph| glyph != 0)
    })
}
