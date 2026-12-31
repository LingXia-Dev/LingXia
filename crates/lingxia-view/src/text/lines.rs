//! Where a text's lines end: whole addresses, `text-wrap: balance` and `text-wrap: pretty`.
use parley::{BreakLines, BreakReason, BreakerState, Layout, YieldData};
use std::sync::Arc;

use crate::text::RunBrush;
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

/// How far two sums of the same advances may lie apart; narrower than any letter.
const SLACK: f64 = 0.02;
/// How much narrower than a line a column is held for the line not to fit it any more.
const STEP: f32 = 0.05;
/// The most lines `balance` evens out: a title, not a paragraph.
const BALANCED: usize = 6;
/// The share of the widest line that a word alone on the last one may be short of: a word under a
/// third of the column is, as the widest line fills most of it.
const ALONE: f32 = 0.4;
/// Widths `balance` tries: ten halvings of a wide column and a few exact steps.
const TRIALS: usize = 24;

impl Link {
    /// Where the links at the byte offsets `spans`, in order, lie in `layout`.
    pub(crate) fn locate(
        layout: &TextLayout,
        spans: &[(usize, Option<usize>, usize)],
    ) -> Option<Arc<[Self]>> {
        if spans.is_empty() {
            return None;
        }
        let mut clusters: Vec<(usize, f32)> = layout
            .lines()
            .flat_map(|line| line.runs())
            .flat_map(|run| run.clusters())
            .filter(|cluster| !cluster.is_hard_line_break())
            .map(|cluster| (cluster.text_range().start, cluster.advance()))
            .collect();
        // Runs stand in visual order.
        clusters.sort_unstable_by_key(|(byte, _)| *byte);
        let mut clusters = clusters.into_iter().peekable();
        let mut sum = 0.0;
        let mut advance = |to: usize| {
            while let Some((_, advance)) = clusters.next_if(|(byte, _)| *byte < to) {
                sum += f64::from(advance);
            }
            sum
        };
        Some(
            spans
                .iter()
                .map(|&(start, at, end)| Self {
                    start: advance(start),
                    at: at.map(&mut advance),
                    end: advance(end),
                })
                .collect(),
        )
    }
}

/// Breaks `layout`'s lines at `width`, divided as `wrap` says. No line ends inside an address
/// that fits a line whole.
pub(crate) fn divide(layout: &mut TextLayout, width: f32, links: &[Link], wrap: Wrap) {
    match wrap.style {
        TextWrap::Balance => balance(layout, width, links, wrap.limit),
        TextWrap::Pretty => {
            let broken = column(layout, width, width, links, true);
            if wrap.limit.is_some_and(|limit| broken.lines > limit) {
                column(layout, width, width, links, false);
            }
        }
        TextWrap::Wrap if links.iter().any(|link| link.at.is_some()) => {
            column(layout, width, width, links, false);
        }
        TextWrap::Wrap => layout.break_all_lines(Some(width)),
    }
}

/// Breaks a title of a few lines at the narrowest width that takes no more lines, cuts no word
/// and splits no link. Being the narrowest, that width is the same found from any wider column,
/// so a box that shrinks to its lines keeps them.
fn balance(layout: &mut TextLayout, width: f32, links: &[Link], limit: Option<usize>) {
    let plain = column(layout, width, width, links, false);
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
        let trial = column(layout, room, width, links, false);
        if trial.whole && trial.lines == plain.lines {
            high = trial.widest;
        } else if last {
            break;
        } else {
            low = room;
        }
    }
    column(layout, high + SLACK as f32, width, links, false);
}

/// What breaking a whole text at one width came to.
struct Broken {
    lines: usize,
    /// The widest line, and all lines together, without the spaces that hang past their ends.
    widest: f32,
    total: f32,
    /// No word is cut or runs past the width, and no link is split.
    whole: bool,
}

/// Breaks every line at `room`, to be aligned in a column `width` wide; with `pretty`, no
/// paragraph ends in a line of one short word or character that the line above can help.
fn column(layout: &mut TextLayout, room: f32, width: f32, links: &[Link], pretty: bool) -> Broken {
    let mut lines = layout.break_lines();
    lines.state_mut().set_layout_max_advance(width);
    let mut breaker = Breaker {
        lines,
        links,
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
/// spaces that hang past its end.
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
    links: &'a [Link],
    /// What lines are held to, and the column they are aligned in.
    room: f32,
    width: f32,
}

impl<'a> Breaker<'a> {
    /// The link a line ending at `end` splits.
    fn inside(&self, end: f64) -> Option<&'a Link> {
        let next = self.links.partition_point(|link| link.end <= end + SLACK);
        self.links.get(next).filter(|link| link.start < end - SLACK)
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
            && address.end - address.start <= f64::from(self.room) + SLACK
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

    /// The line starting at `start`, held to `room`.
    fn next(&mut self, start: f64, room: f32) -> Option<Line> {
        self.lines
            .state_mut()
            .set_line_max_advance(room.min(self.room));
        // Nothing else yields: text holds no inline boxes, and no line has a height limit.
        let YieldData::LineBreak(line) = self.lines.break_next()? else {
            return None;
        };
        // Alignment is within the column, not within what the line was held to.
        self.lines.set_prior_line_width(self.width);
        Some(Line {
            end: start + f64::from(line.metrics.advance),
            width: line.metrics.advance - line.metrics.hanging_advance,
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
