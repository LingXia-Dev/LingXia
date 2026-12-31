//! Where a text's lines end: whole addresses, gaps that take no room at a line's end,
//! `text-wrap: balance` and `text-wrap: pretty`.
use parley::{BreakLines, BreakReason, BreakerState, Layout, YieldData};
use std::sync::Arc;

use crate::text::RunBrush;
use crate::text::autospace::Border;
use crate::text::cache::Wrap;
use crate::text::style::TextWrap;

type TextLayout = Layout<RunBrush>;

/// An email address or a URL in a shaped text, as advances from the text's start.
pub(crate) struct Link {
    start: f64,
    /// The `@` of an email address.
    at: Option<f64>,
    end: f64,
}

/// An automatic gap: spacing after the last character before `at`.
#[derive(Debug)]
struct Gap {
    /// The byte that character ends at, and the byte the next one starts at.
    from: usize,
    at: usize,
    /// The advance from the text's start to the gap's end.
    end: f64,
    space: f32,
}

/// What line breaking has to know of a shaped text's content, in text order.
pub(crate) struct Places {
    links: Box<[Link]>,
    gaps: Box<[Gap]>,
}

/// How far two sums of the same advances may lie apart; narrower than any letter.
const SLACK: f64 = 0.02;
/// The same between a line's end and a gap's, as wide as a gap at most.
const NEAR: f64 = 0.25;
/// How much narrower than a line a column is held for the line not to fit it any more.
const STEP: f32 = 0.05;
/// The most lines `balance` evens out: a title, not a paragraph.
const BALANCED: usize = 6;
/// The share of the widest line that a word alone on the last one may be short of: a word under a
/// third of the column is, as the widest line fills most of it.
const ALONE: f32 = 0.4;
/// Widths `balance` tries: ten halvings of a wide column and a few exact steps.
const TRIALS: usize = 24;

impl Places {
    /// Where the links at the byte offsets `spans` and the gaps at `borders`, each in order and
    /// each gap with its width, lie in `layout`.
    pub(crate) fn locate(
        layout: &TextLayout,
        spans: &[(usize, Option<usize>, usize)],
        borders: &[(Border, f32)],
    ) -> Option<Arc<Self>> {
        if spans.is_empty() && borders.is_empty() {
            return None;
        }
        let mut clusters: Vec<(usize, f64)> = layout
            .lines()
            .flat_map(|line| line.runs())
            .flat_map(|run| run.clusters())
            .filter(|cluster| !cluster.is_hard_line_break())
            .map(|cluster| (cluster.text_range().start, f64::from(cluster.advance())))
            .collect();
        // Runs stand in visual order.
        clusters.sort_unstable_by_key(|(byte, _)| *byte);
        // From each cluster's advance to the one its start lies at.
        let mut total = 0.0;
        for (_, advance) in &mut clusters {
            total += std::mem::replace(advance, total);
        }
        let advance = |byte: usize| {
            let next = clusters.partition_point(|(start, _)| *start < byte);
            clusters.get(next).map_or(total, |(_, before)| *before)
        };
        Some(Arc::new(Self {
            links: spans
                .iter()
                .map(|&(start, at, end)| Link {
                    start: advance(start),
                    at: at.map(advance),
                    end: advance(end),
                })
                .collect(),
            gaps: borders
                .iter()
                .map(|(border, space)| Gap {
                    from: border.before.end,
                    at: border.at,
                    end: advance(border.at),
                    space: *space,
                })
                .collect(),
        }))
    }

    /// The width of the gap that the text up to `byte` ends in; 0 when it ends in none.
    pub(crate) fn gap_at(&self, byte: usize) -> f32 {
        let next = self.gaps.partition_point(|gap| gap.at < byte);
        self.gaps
            .get(next)
            .filter(|gap| gap.from <= byte)
            .map_or(0.0, |gap| gap.space)
    }

    pub(crate) fn has_gaps(&self) -> bool {
        !self.gaps.is_empty()
    }
}

/// The widest line of `layout`, without the spaces and the gap past its end.
pub(crate) fn text_width(layout: &TextLayout, places: Option<&Places>) -> f32 {
    let Some(places) = places.filter(|places| places.has_gaps()) else {
        return layout.width();
    };
    layout.lines().fold(0.0, |widest: f32, line| {
        let metrics = line.metrics();
        let gap = places.gap_at(line.text_range().end);
        widest.max(metrics.advance - metrics.hanging_advance - gap)
    })
}

/// The gap past the last character of the line of `layout` that ends at `byte`, if one does.
pub(crate) fn line_gap(layout: &TextLayout, places: Option<&Places>, byte: usize) -> f64 {
    let gap = places.map_or(0.0, |places| places.gap_at(byte));
    if gap > 0.0 && layout.lines().any(|line| line.text_range().end == byte) {
        f64::from(gap)
    } else {
        0.0
    }
}

/// A selection's box on one line, without the gap past that line's last character.
pub(crate) fn within_line(
    layout: &TextLayout,
    places: Option<&Places>,
    (mut bounds, line): (parley::BoundingBox, usize),
) -> parley::BoundingBox {
    if let Some(places) = places
        && let Some(line) = layout.get(line)
        && let gap = places.gap_at(line.text_range().end)
        && gap > 0.0
    {
        let metrics = line.metrics();
        let end = f64::from(metrics.offset + metrics.advance - gap);
        bounds.x1 = bounds.x1.min(end).max(bounds.x0);
    }
    bounds
}

/// Breaks `layout`'s lines at `width`, divided as `wrap` says. No line ends inside an address
/// that fits a line whole.
pub(crate) fn divide(layout: &mut TextLayout, width: f32, places: Option<&Places>, wrap: Wrap) {
    let none = Places {
        links: Box::default(),
        gaps: Box::default(),
    };
    let places = places.unwrap_or(&none);
    match wrap.style {
        TextWrap::Balance => balance(layout, width, places, wrap.limit),
        TextWrap::Pretty => {
            let broken = column(layout, width, width, places, true);
            if wrap.limit.is_some_and(|limit| broken.lines > limit) {
                column(layout, width, width, places, false);
            }
        }
        TextWrap::Wrap
            if places.has_gaps() || places.links.iter().any(|link| link.at.is_some()) =>
        {
            column(layout, width, width, places, false);
        }
        TextWrap::Wrap => layout.break_all_lines(Some(width)),
    }
}

/// Breaks a title of a few lines at the narrowest width that takes no more lines, cuts no word
/// and splits no link. Being the narrowest, that width is the same found from any wider column,
/// so a box that shrinks to its lines keeps them.
fn balance(layout: &mut TextLayout, width: f32, places: &Places, limit: Option<usize>) {
    let plain = column(layout, width, width, places, false);
    if !(2..=BALANCED).contains(&plain.lines)
        || !plain.whole
        || limit.is_some_and(|limit| plain.lines > limit)
    {
        return;
    }
    let (mut low, mut high) = (plain.total / plain.lines as f32, plain.widest);
    for _ in 0..TRIALS {
        let last = high - low <= 1.0;
        let room = if last {
            high - STEP
        } else {
            (low + high) / 2.0
        };
        let trial = column(layout, room, width, places, false);
        if trial.whole && trial.lines == plain.lines {
            high = trial.widest;
        } else if last {
            break;
        } else {
            low = room;
        }
    }
    column(layout, high + SLACK as f32, width, places, false);
}

/// What breaking a whole text at one width came to.
struct Broken {
    lines: usize,
    /// The widest line, and all lines together, without the spaces and gaps past their ends.
    widest: f32,
    total: f32,
    /// No word is cut or runs past the width, and no link is split.
    whole: bool,
}

/// Breaks every line at `room`, to be aligned in a column `width` wide; with `pretty`, no
/// paragraph ends in a line of one short word or character that the line above can help.
fn column(layout: &mut TextLayout, room: f32, width: f32, places: &Places, pretty: bool) -> Broken {
    let mut lines = layout.break_lines();
    // A line that ends in a gap may be wider than the column by that gap.
    let widest = places
        .gaps
        .iter()
        .fold(0.0, |max: f32, gap| max.max(gap.space));
    lines.state_mut().set_layout_max_advance(width + widest);
    let mut breaker = Breaker {
        lines,
        places,
        room,
        width,
    };
    let mut broken = Broken {
        lines: 0,
        widest: 0.0,
        total: 0.0,
        whole: true,
    };
    let mut start = 0.0;
    let mut above: Option<Above> = None;
    loop {
        let state = pretty.then(|| breaker.lines.state().clone());
        let Some(mut line) = breaker.line(start) else {
            break;
        };
        let ends = matches!(line.reason, BreakReason::None | BreakReason::Explicit);
        if let (Some(above), Some(state)) = (above.take(), &state)
            && ends
        {
            line = breaker.fill_last(&above, state, start, line, broken.widest);
        }
        broken.lines += 1;
        broken.widest = broken.widest.max(line.width);
        broken.total += line.width;
        broken.whole &= line.reason != BreakReason::Emergency
            && f64::from(line.width) <= f64::from(room) + SLACK
            && breaker.inside(line.end).is_none();
        let wraps = line.reason == BreakReason::Regular;
        above = state.filter(|_| wraps).map(|state| Above {
            state,
            start,
            width: line.width,
        });
        start = line.end;
    }
    breaker.lines.finish();
    broken
}

/// A broken line: where it ends, as an advance from the text's start, and its width without the
/// spaces and the gap past its end.
struct Line {
    end: f64,
    width: f32,
    reason: BreakReason,
}

/// A line that wraps on to the next, and the state it was broken from.
struct Above {
    state: BreakerState,
    start: f64,
    width: f32,
}

struct Breaker<'a> {
    lines: BreakLines<'a, RunBrush>,
    places: &'a Places,
    /// What lines are held to, and the column they are aligned in.
    room: f32,
    width: f32,
}

impl<'a> Breaker<'a> {
    /// The link a line ending at `end` splits.
    fn inside(&self, end: f64) -> Option<&'a Link> {
        let links = &self.places.links;
        let next = links.partition_point(|link| link.end <= end + SLACK);
        links.get(next).filter(|link| link.start < end - SLACK)
    }

    /// The gap that ends at `end`.
    fn gap(&self, end: f64) -> Option<&'a Gap> {
        let gaps = &self.places.gaps;
        let next = gaps.partition_point(|gap| gap.end < end - NEAR);
        gaps.get(next).filter(|gap| gap.end <= end + NEAR)
    }

    /// The line starting at `start`. It ends before an address that would fit a line whole; one
    /// that would not starts a line at its `@` instead, so each part stays whole while it fits.
    fn line(&mut self, start: f64) -> Option<Line> {
        let natural = self.next(start, self.room)?;
        let Some((address, at)) = self.address(natural.end) else {
            return Some(natural);
        };
        self.lines.revert();
        let state = self.lines.state().clone();
        if start < address.start - SLACK
            && address.end
                - address.start
                - self
                    .gap(address.end)
                    .map_or(0.0, |gap| f64::from(gap.space))
                <= f64::from(self.room) + SLACK
            && let Some(before) = self.before(start, address.start)
            && self.address(before.end).is_none()
            && self
                .next(before.end, self.room)
                .is_some_and(|next| next.end >= address.end - SLACK)
        {
            self.lines.revert();
            return Some(before);
        }
        self.lines.revert_to(state.clone());
        if start < at - SLACK
            && at < natural.end - SLACK
            && let Some(before) = self.before(start, at)
        {
            return Some(before);
        }
        self.lines.revert_to(state);
        self.next(start, self.room)
    }

    /// The email address a line ending at `end` splits, and its `@`.
    fn address(&self, end: f64) -> Option<(&'a Link, f64)> {
        let link = self.inside(end)?;
        Some((link, link.at?))
    }

    /// The line starting at `start`, held to `room`. The character before a gap still fits when
    /// only the gap does not.
    fn next(&mut self, start: f64, room: f32) -> Option<Line> {
        let room = room.min(self.room);
        let natural = self.take(start, room)?;
        let places = self.places;
        let gaps = &places.gaps;
        let next = gaps.partition_point(|gap| gap.end <= natural.end + NEAR);
        let Some(gap) = gaps.get(next).filter(|gap| {
            matches!(
                natural.reason,
                BreakReason::Regular | BreakReason::Emergency
            ) && gap.end - start - f64::from(gap.space) <= f64::from(room) + SLACK
        }) else {
            return Some(natural);
        };
        self.lines.revert();
        if let Some(line) = self.take(start, (gap.end - start + SLACK) as f32)
            && (line.end - gap.end).abs() <= NEAR
            && (line.reason == BreakReason::Regular || line.reason == natural.reason)
        {
            return Some(line);
        }
        self.lines.revert();
        self.take(start, room)
    }

    fn take(&mut self, start: f64, room: f32) -> Option<Line> {
        self.lines.state_mut().set_line_max_advance(room);
        // Nothing else yields: text holds no inline boxes, and no line has a height limit.
        let YieldData::LineBreak(line) = self.lines.break_next()? else {
            return None;
        };
        let end = start + f64::from(line.metrics.advance);
        let gap = self.gap(end).map_or(0.0, |gap| gap.space);
        // Alignment is within the column, not within what the line was held to, and leaves the
        // gap past the column's edge.
        self.lines.set_prior_line_width(self.width + gap);
        Some(Line {
            end,
            width: line.metrics.advance - line.metrics.hanging_advance - gap,
            reason: line.reason,
        })
    }

    /// Ends the line starting at `start` at its last opportunity up to `limit`, if it has one.
    fn before(&mut self, start: f64, limit: f64) -> Option<Line> {
        let line = self.next(start, (limit - start + SLACK) as f32)?;
        (line.reason == BreakReason::Regular && line.end <= limit + SLACK).then_some(line)
    }

    /// `last` ends a paragraph under `above`. When it is one word or character, short of `ALONE`
    /// of the `widest` line, `above` gives up its own last one, unless that leaves it the shorter
    /// line. The room would not do: it is another where a box shrinks to its lines.
    fn fill_last(
        &mut self,
        above: &Above,
        state: &BreakerState,
        start: f64,
        last: Line,
        widest: f32,
    ) -> Line {
        if last.width <= 0.0 || last.width >= widest * ALONE {
            return last;
        }
        self.lines.revert_to(state.clone());
        let single = self
            .next(start, last.width - STEP)
            .is_some_and(|part| part.reason != BreakReason::Regular);
        if single {
            self.lines.revert_to(above.state.clone());
            if let Some(shorter) = self.next(above.start, above.width - STEP)
                && shorter.reason == BreakReason::Regular
                && shorter.end < start - SLACK
                && self.inside(shorter.end).is_none()
                && let Some(fuller) = self.line(shorter.end)
                && fuller.reason == last.reason
                && fuller.end >= last.end - SLACK
                && fuller.width <= shorter.width
            {
                return fuller;
            }
        }
        self.lines.revert_to(above.state.clone());
        self.line(above.start);
        self.line(start).unwrap_or(last)
    }
}
