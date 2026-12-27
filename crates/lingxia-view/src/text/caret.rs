//! Where a caret key takes the caret, read on the layout the editor is drawn with.
use super::editing::ShownMap;
use super::input::{Edit, OffsetUnit, Snapshot};
use parley::{
    Affinity, Brush, Cluster, Layout,
    editing::{Cursor, Selection},
};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Unit {
    Character,
    Word,
    /// One drawn line up (`back`) or down (`forward`), keeping the column.
    Line,
    LineEdge,
    /// The start or end of the text between two line breaks.
    Paragraph,
    Text,
}

/// `Left` and `Right` go by what is seen; `Back` and `Forward` by reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Toward {
    Back,
    Forward,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Act {
    Move,
    Extend,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Motion {
    pub unit: Unit,
    pub toward: Toward,
    pub act: Act,
}

impl Motion {
    pub const fn new(unit: Unit, toward: Toward, act: Act) -> Self {
        Self { unit, toward, act }
    }

    /// The `move` edit of the input protocol.
    pub fn edit(self) -> serde_json::Value {
        serde_json::json!({
            "op": "move", "unit": self.unit, "toward": self.toward, "act": self.act,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaretKey {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Backspace,
    Delete,
}

/// What a caret key does on a keyboard with Ctrl, which is every platform but Apple's.
pub fn motions(key: CaretKey, shift: bool, ctrl: bool) -> Vec<Motion> {
    use CaretKey::*;
    let act = match key {
        Backspace | Delete => Act::Delete,
        _ if shift => Act::Extend,
        _ => Act::Move,
    };
    let go = |unit, toward| Motion::new(unit, toward, act);
    let step = if ctrl { Unit::Word } else { Unit::Character };
    let edge = if ctrl { Unit::Text } else { Unit::LineEdge };
    match key {
        Left => vec![go(step, Toward::Left)],
        Right => vec![go(step, Toward::Right)],
        Backspace => vec![go(step, Toward::Back)],
        Delete => vec![go(step, Toward::Forward)],
        Home => vec![go(edge, Toward::Back)],
        End => vec![go(edge, Toward::Forward)],
        // The start of this paragraph, or of the one before from there.
        Up if ctrl => vec![
            go(Unit::Character, Toward::Back),
            go(Unit::Paragraph, Toward::Back),
        ],
        // The start of the next paragraph.
        Down if ctrl => vec![
            go(Unit::Paragraph, Toward::Forward),
            go(Unit::Character, Toward::Forward),
        ],
        Up => vec![go(Unit::Line, Toward::Back)],
        Down => vec![go(Unit::Line, Toward::Forward)],
    }
}

/// Whether carets follow Windows: a word move forward stops at the next word's start instead of
/// this one's end, and Up on the first line or Down on the last stays put.
pub(crate) const WINDOWS: bool = cfg!(windows);

/// The edit `motion` makes in an editor showing `value` in `layout`; `None` when it does nothing.
/// `column` is the x that earlier line moves keep.
pub(crate) fn resolve<B: Brush>(
    motion: Motion,
    layout: &Layout<B>,
    shown: &ShownMap,
    value: &str,
    state: &Snapshot,
    column: Option<f32>,
    windows: bool,
) -> Option<Edit> {
    let [anchor, focus] = state.selection;
    if motion.act == Act::Delete && anchor != focus {
        return Some(Edit::Replace {
            text: String::new(),
            cursor: 1,
            composing: false,
        });
    }
    // An empty editor's layout holds its placeholder.
    if value.is_empty() {
        return None;
    }
    let at = |offset, affinity| {
        let byte = shown.display_byte(value, offset)?;
        Some(Cursor::from_byte_index(layout, byte, affinity))
    };
    let side = if state.line_end {
        Affinity::Upstream
    } else {
        Affinity::Downstream
    };
    let here = at(focus, side)?;
    let forward = match motion.toward {
        Toward::Back => false,
        Toward::Forward => true,
        Toward::Left => !rightward(layout, here, motion.unit),
        Toward::Right => rightward(layout, here, motion.unit),
    };
    let collapsing = motion.act == Act::Move && anchor != focus;
    // A plain move leaves a selection from its edge on that side.
    let from = if !collapsing {
        here
    } else if forward {
        at(anchor.max(focus), Affinity::Upstream)?
    } else {
        at(anchor.min(focus), Affinity::Downstream)?
    };
    // A mask must not tell where the words are.
    let unit = if shown.secure && motion.unit == Unit::Word {
        Unit::Text
    } else {
        motion.unit
    };
    let mut kept = None;
    let mut target = match unit {
        Unit::Character if collapsing => match motion.toward {
            Toward::Left => Selection::new(at(anchor, Affinity::Downstream)?, here)
                .previous_visual(layout, false)
                .focus(),
            Toward::Right => Selection::new(at(anchor, Affinity::Downstream)?, here)
                .next_visual(layout, false)
                .focus(),
            _ => from,
        },
        Unit::Character => match motion.toward {
            Toward::Left => from.previous_visual(layout),
            Toward::Right => from.next_visual(layout),
            Toward::Back => from.upstream_cluster(layout).map_or(from, |cluster| {
                cursor(layout, cluster.text_range().start, false)
            }),
            Toward::Forward => from.downstream_cluster(layout).map_or(from, |cluster| {
                cursor(layout, cluster.text_range().end, false)
            }),
        },
        Unit::Word if windows && forward => {
            let next = from.next_logical_word(layout);
            let end = Selection::new(from, from)
                .hard_line_end(layout, false)
                .focus();
            // The end of a paragraph is a stop of its own: deleting its last word joins nothing.
            if from.index() < end.index() && end.index() < next.index() {
                end
            } else if from.index() == end.index()
                && let Some(newline) = from.downstream_cluster(layout)
            {
                // One line break at a time; a move goes on to a word on that line.
                let start = cursor(layout, newline.text_range().end, false);
                let line = Selection::new(start, start).hard_line_end(layout, false);
                if motion.act != Act::Delete && next.index() < line.focus().index() {
                    next
                } else {
                    start
                }
            } else {
                next
            }
        }
        Unit::Word if windows => {
            // From the end of the text parley looks before the last letter, past a word of one.
            let text = shown.shown_text(value);
            let last = from.upstream_cluster(layout).filter(|last| {
                from.downstream_cluster(layout).is_none()
                    && last.is_word_boundary()
                    && text
                        .get(last.text_range())
                        .is_some_and(|last| !last.starts_with(char::is_whitespace))
            });
            let word = match last {
                Some(last) => cursor(layout, last.text_range().start, false),
                None => from.previous_logical_word(layout),
            };
            // A word on a line above is reached one line break at a time.
            let start = Selection::new(from, from)
                .hard_line_start(layout, false)
                .focus();
            match start.upstream_cluster(layout) {
                Some(newline) if word.index() < start.index() => {
                    cursor(layout, newline.text_range().start, false)
                }
                _ => word,
            }
        }
        Unit::Word => word(layout, &shown.shown_text(value), from.index(), forward),
        Unit::Line => {
            let x = column.unwrap_or_else(|| from.geometry(layout, 0.0).x0 as f32);
            kept = Some(x);
            line(layout, from, x, forward, windows)
        }
        Unit::LineEdge => edge(Selection::new(from, from), layout, forward),
        Unit::Paragraph if forward => Selection::new(from, from)
            .hard_line_end(layout, false)
            .focus(),
        Unit::Paragraph => Selection::new(from, from)
            .hard_line_start(layout, false)
            .focus(),
        Unit::Text => cursor(layout, if forward { usize::MAX } else { 0 }, forward),
    };
    // The end of a wrapped line and the start of the next are one place to a reader. On one line
    // the same offset twice is two places: the sides of a digit in right-to-left text.
    let top = |cursor: Cursor| cursor.geometry(layout, 0.0).y0;
    if unit == Unit::Character
        && !collapsing
        && target.index() == from.index()
        && top(target) != top(from)
    {
        target = match motion.toward {
            Toward::Left => target.previous_visual(layout),
            Toward::Right => target.next_visual(layout),
            _ => target,
        };
    }
    // At the edge already, a deletion takes the line break beyond it.
    if motion.act == Act::Delete
        && target.index() == here.index()
        && matches!(unit, Unit::LineEdge | Unit::Paragraph)
    {
        let toward = if forward {
            Toward::Forward
        } else {
            Toward::Back
        };
        let next = Motion::new(Unit::Character, toward, Act::Delete);
        return resolve(next, layout, shown, value, state, None, windows);
    }
    // Hidden text beside the target has a source offset on each of its sides. An edge or a word
    // reaches past it; a step stops on the side it came from, and a line move on the side drawn.
    let after = match unit {
        Unit::LineEdge | Unit::Paragraph | Unit::Text | Unit::Word => forward,
        Unit::Line => target.affinity() == Affinity::Downstream,
        Unit::Character => target.index() < from.index(),
    };
    let to = if target == from && !collapsing {
        focus
    } else {
        let mut byte = target.index();
        if motion.act == Act::Delete && unit == Unit::Character && !forward && !shown.secure {
            byte = backspace(layout, &shown.shown_text(value), from).unwrap_or(byte);
        }
        shown.display_offset(value, byte, after)?
    };
    if motion.act == Act::Delete {
        let to = whole_marks(shown, focus, to);
        return (to != focus).then_some(Edit::DeleteSurrounding {
            before: focus.saturating_sub(to),
            after: to.saturating_sub(focus),
            unit: OffsetUnit::Utf16,
        });
    }
    Some(Edit::Caret {
        anchor: if motion.act == Act::Extend {
            anchor
        } else {
            to
        },
        focus: to,
        line_end: target.affinity() == Affinity::Upstream,
        column: kept,
    })
}

/// A side of the text in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Edge {
    Start,
    End,
}

/// The side of the text that `key` (with Shift when it `extends`) leads out of, when an editor drawn
/// in `layout` has nothing left for it: no line for Up or Down, no text for the others.
pub(crate) fn leads_out<B: Brush>(
    key: CaretKey,
    extends: bool,
    layout: &Layout<B>,
    shown: &ShownMap,
    value: &str,
    state: &Snapshot,
) -> Option<Edge> {
    use CaretKey::*;
    let [anchor, focus] = state.selection;
    let lines = matches!(key, Up | Down);
    let forward = match key {
        Backspace | Up => false,
        Delete | Down => true,
        Left => layout.is_rtl(),
        Right => !layout.is_rtl(),
        Home | End => return None,
    };
    if !lines && anchor != focus {
        return None;
    }
    let edge = if forward { Edge::End } else { Edge::Start };
    // An empty editor's layout holds its placeholder.
    if value.is_empty() {
        return Some(edge);
    }
    // A plain move leaves a selection from its edge on that side.
    let (from, line_end) = match (extends || anchor == focus, forward) {
        (true, _) => (focus, state.line_end),
        (false, true) => (anchor.max(focus), true),
        (false, false) => (anchor.min(focus), false),
    };
    let here = cursor(layout, shown.display_byte(value, from)?, line_end);
    let out = match key {
        Left => here.previous_visual(layout) == here,
        Right => here.next_visual(layout) == here,
        Backspace => here.upstream_cluster(layout).is_none(),
        Delete => here.downstream_cluster(layout).is_none(),
        _ => {
            let [line, count] = caret_line(layout, &here.geometry(layout, 0.0));
            if forward {
                line + 1 >= count
            } else {
                line == 0
            }
        }
    };
    out.then_some(edge)
}

/// Whether the text runs to the right, so that Right goes forward: at the caret for a word, on
/// its whole line for the line's edges.
fn rightward<B: Brush>(layout: &Layout<B>, at: Cursor, unit: Unit) -> bool {
    if unit == Unit::LineEdge {
        let x = |end| {
            edge(Selection::new(at, at), layout, end)
                .geometry(layout, 0.0)
                .x0
        };
        return x(true) >= x(false);
    }
    let [before, after] = [at.upstream_cluster(layout), at.downstream_cluster(layout)];
    let nearest = if at.affinity() == Affinity::Upstream {
        before.or(after)
    } else {
        after.or(before)
    };
    !nearest.is_some_and(|cluster| cluster.is_rtl())
}

/// Where a backspace deletes from: an emoji or a line break goes as a whole, of a letter with
/// marks only the last mark.
fn backspace<B: Brush>(layout: &Layout<B>, text: &str, from: Cursor) -> Option<usize> {
    let cluster = from.upstream_cluster(layout)?;
    let range = cluster.text_range();
    let shown = text.get(range.clone())?;
    // Flags and keycaps, which the shaper does not count as emoji.
    let sign = shown.contains(|c| matches!(c, '\u{1f1e6}'..='\u{1f1ff}' | '\u{20e3}'));
    if sign || cluster.is_emoji() || cluster.is_hard_line_break() {
        return Some(range.start);
    }
    let (last, _) = shown.char_indices().next_back()?;
    Some(range.start + last)
}

/// `to`, or the nearest place short of it that leaves no hidden mark without its partner: one is
/// deleted only with all of its group.
fn whole_marks(shown: &ShownMap, focus: u32, mut to: u32) -> u32 {
    let hidden = |run: [u32; 2]| {
        let mut ranges = shown.hidden.iter();
        ranges.any(|range| range[0] <= run[0] && run[1] <= range[1])
    };
    loop {
        let (low, high) = (to.min(focus), to.max(focus));
        let broken = shown.shorthand.iter().filter(|mark| {
            mark.run[0] < high
                && mark.run[1] > low
                && !(low <= mark.group[0] && mark.group[1] <= high)
                && hidden(mark.run)
        });
        let short = if to < focus {
            broken.map(|mark| mark.run[1].min(focus)).max()
        } else {
            broken.map(|mark| mark.run[0].max(focus)).min()
        };
        match short {
            Some(short) if short != to => to = short,
            _ => return to,
        }
    }
}

fn cursor<B: Brush>(layout: &Layout<B>, byte: usize, line_end: bool) -> Cursor {
    let side = if line_end {
        Affinity::Upstream
    } else {
        Affinity::Downstream
    };
    Cursor::from_byte_index(layout, byte, side)
}

fn edge<B: Brush>(selection: Selection, layout: &Layout<B>, forward: bool) -> Cursor {
    if forward {
        selection.line_end(layout, false).focus()
    } else {
        selection.line_start(layout, false).focus()
    }
}

fn line<B: Brush>(
    layout: &Layout<B>,
    from: Cursor,
    x: f32,
    forward: bool,
    windows: bool,
) -> Cursor {
    let [at, count] = caret_line(layout, &from.geometry(layout, 0.0)).map(|n| n as usize);
    let next = if forward {
        (at + 1 < count).then_some(at + 1)
    } else {
        at.checked_sub(1)
    };
    match next.and_then(|next| layout.get(next)) {
        Some(line) => {
            let metrics = line.metrics();
            let middle = (metrics.block_min_coord + metrics.block_max_coord) / 2.0;
            Cursor::from_point(layout, x, middle)
        }
        None if windows => from,
        None => cursor(layout, if forward { usize::MAX } else { 0 }, forward),
    }
}

/// The line a caret box sits on, from 0, and how many lines there are.
pub(crate) fn caret_line<B: Brush>(layout: &Layout<B>, caret: &parley::BoundingBox) -> [u32; 2] {
    let middle = ((caret.y0 + caret.y1) / 2.0) as f32;
    let count = layout.len().max(1);
    let at = layout
        .lines()
        .position(|line| middle < line.metrics().block_max_coord)
        .unwrap_or(count - 1);
    [at as u32, count as u32]
}

/// The end of the word at or after `at`, or the start of the one at or before it.
fn word<B: Brush>(layout: &Layout<B>, text: &str, mut at: usize, forward: bool) -> Cursor {
    let worded = |range: Range<usize>| text.get(range).is_none_or(|text| text.chars().any(in_word));
    while let Some(byte) = if forward { Some(at) } else { at.checked_sub(1) } {
        let Some(cluster) = Cluster::from_byte_index(layout, byte) else {
            break;
        };
        let start = at;
        at = if forward {
            cluster
                .next_logical_word()
                .map_or(layout.text_len(), |next| next.text_range().start)
        } else if cluster.is_word_boundary() {
            cluster.text_range().start
        } else {
            cluster
                .previous_logical_word()
                .map_or(0, |previous| previous.text_range().start)
        };
        if at == start || worded(start.min(at)..start.max(at)) {
            break;
        }
    }
    cursor(layout, at, forward)
}

/// Whether `c` belongs to a word: neither space nor punctuation, so an emoji is one.
fn in_word(c: char) -> bool {
    c.is_alphanumeric()
        || !(c.is_ascii()
            || c.is_whitespace()
            || matches!(c, '\u{80}'..='\u{bf}' | '\u{2000}'..='\u{206f}' | '\u{3000}'..='\u{303f}'
                | '\u{ff00}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}' | '\u{ff3b}'..='\u{ff40}'
                | '\u{ff5b}'..='\u{ff65}'))
}
