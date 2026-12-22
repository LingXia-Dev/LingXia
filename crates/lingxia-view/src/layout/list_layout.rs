use crate::layout::list::decode_item_keys;
use crate::protocol::{field, tag};
use crate::{
    DisplayList,
    layout::list::{Align, Anchor, ListMetrics},
    protocol::Record,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Request {
    start: usize,
    end: usize,
    leading: f64,
    trailing: f64,
    /// A row the engine pins outside the window, built too: one lifted to reorder, or one a key
    /// moved; `pinned_spacer` is the extent of the rows between it and the window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pinned: Option<usize>,
    #[serde(rename = "pinnedSpacer", skip_serializing_if = "Option::is_none")]
    pinned_spacer: Option<f64>,
}

impl Request {
    fn matches(&self, other: &Self) -> bool {
        self.start == other.start
            && self.end == other.end
            && self.pinned == other.pinned
            && (self.leading as f32 - other.leading as f32).abs() < 0.01
            && (self.trailing as f32 - other.trailing as f32).abs() < 0.01
    }

    /// Also build row `pinned`: next to the window it widens it, apart from it the spacers split
    /// around it.
    fn pinning(mut self, metrics: &ListMetrics, pinned: Option<usize>) -> Self {
        let Some(keep) = pinned.filter(|keep| *keep < metrics.len() && self.start < self.end)
        else {
            return self;
        };
        let before = |row: usize| metrics.spacers(row..row).0;
        if keep + 1 == self.start {
            self.start = keep;
            self.leading = before(keep);
        } else if keep == self.end {
            self.end = keep + 1;
            self.trailing = metrics.spacers(0..keep + 1).1;
        } else if keep < self.start {
            self.pinned_spacer = Some(before(self.start) - before(keep + 1));
            self.leading = before(keep);
            self.pinned = Some(keep);
        } else if keep > self.end {
            self.pinned_spacer = Some(before(keep) - before(self.end));
            self.trailing = metrics.spacers(0..keep + 1).1;
            self.pinned = Some(keep);
        }
        self
    }
}

/// Rows the engine pins built, by list id.
pub(crate) type Pinned = HashMap<String, usize>;

#[derive(Clone)]
pub(crate) struct ListState {
    metrics: ListMetrics,
    width: f32,
    measurement_dirty: bool,
    padding: f32,
    window: Request,
    /// The `anchor` prop as last laid out: where the list rests.
    anchor: Option<serde_json::Value>,
    /// The newest handle request taken.
    request_seq: u64,
    /// Where a new prop value or a handle request is moving the list.
    moving: Option<Move>,
    /// The viewport height and the offset of the end, as last laid out.
    height: f32,
    end: f32,
    /// The list was at its end as last laid out, or a glide is taking it there. Until the reader
    /// scrolls or a reveal moves it, it stays there, wherever the end moves and whatever offset
    /// the host still shows.
    at_end: bool,
    /// How far measuring has moved the rows under an offset, in all, as last committed.
    basis: f64,
    /// This life of the list, never reused: a list made again under its id starts a new one.
    epoch: u64,
    /// The rows' `itemKeys` as last laid out, so a keyed insert or removal keeps the reader's row.
    keys: Option<serde_json::Value>,
}

pub(crate) type Lists = HashMap<String, ListState>;

/// A move to an anchor value (`"end"`, `{index, align}`, or a request's `{end: true}`); one with a
/// `durationMs` glides there.
#[derive(Clone)]
struct Move {
    to: serde_json::Value,
    /// A handle's request, not a prop value.
    request: bool,
    /// The first committed frame that moved there, until one presents: a frame the host drops
    /// must not use the move up.
    applied: Option<u64>,
    /// A frame that moved there presented.
    shown: bool,
}

impl Move {
    fn new(to: serde_json::Value, request: bool) -> Self {
        Self {
            to,
            request,
            applied: None,
            shown: false,
        }
    }

    fn duration_ms(&self) -> Option<f32> {
        self.to["durationMs"]
            .as_f64()
            .filter(|d| *d > 0.0)
            .map(|d| d as f32)
    }
}

/// Rows past the needed window a rendered window may hold and still be kept.
const SPARE_ROWS: usize = 2;
/// Scrolling keeps the rendered window while it covers the visible rows plus this share of
/// the viewport on each side; past that it is centred again with a full viewport each side.
/// Each new window runs the page's render.
const KEEP_SLACK: f64 = 0.5;
pub(crate) type Windows = HashMap<String, Request>;

pub(crate) fn invalidate_measurements(lists: &mut Lists) {
    for state in lists.values_mut() {
        state.measurement_dirty = true;
    }
}

/// The scroll offset that puts row `index` of list `id` at its top, from measured and
/// estimated row heights.
pub(crate) fn row_offset(lists: &Lists, id: &str, index: usize, viewport: f32) -> Option<f32> {
    let state = lists.get(id)?;
    let offset = state
        .metrics
        .anchor_offset(
            Anchor::Row {
                index,
                align: Align::Start,
            },
            viewport as f64,
        )
        .ok()?;
    Some(offset as f32 + state.padding)
}

/// The scroll offset anchor `value` puts list `node` at, from its measured and estimated rows.
fn anchor_target(
    state: &ListState,
    node: &crate::scene::node::NodeSnapshot,
    value: &serde_json::Value,
) -> Result<f32, String> {
    let scroll = node
        .scroll
        .as_ref()
        .ok_or("VIEW_LIST: missing scroll geometry")?;
    let [padding, _, bottom, _] = scroll.content_insets;
    if value == "end" || value["end"] == true {
        return Ok(
            (state.metrics.total() + (padding + bottom) as f64 - node.bounds[3] as f64).max(0.0)
                as f32,
        );
    }
    let row = value["index"]
        .as_u64()
        .ok_or("VIEW_LIST: invalid anchor index")? as usize;
    let align = if value["align"] == "end" {
        Align::End
    } else {
        Align::Start
    };
    Ok(state.metrics.anchor_offset(
        Anchor::Row { index: row, align },
        scroll.content_size[1] as f64,
    )? as f32)
}

/// Before a render is encoded: the windows and offsets its moved anchors land on, from the
/// committed lists and their last layout. A list either does not know stays where it is, and
/// `reconcile` moves it after layout.
pub(crate) fn anchor_windows(
    lists: &Lists,
    nodes: &[crate::scene::node::NodeSnapshot],
    moved: &HashMap<String, String>,
    windows: &mut Windows,
    offsets: &mut HashMap<String, f32>,
    pinned: &Pinned,
) -> Result<(), String> {
    for (id, encoded) in moved {
        let (Some(state), Some(node)) = (
            lists.get(id),
            nodes
                .iter()
                .find(|node| node.scroll.as_ref().is_some_and(|scroll| &scroll.id == id)),
        ) else {
            continue;
        };
        if state.metrics.is_empty() {
            continue;
        }
        let value: serde_json::Value =
            serde_json::from_str(encoded).map_err(|_| "VIEW_LIST: invalid anchor")?;
        // An index past a shrunk list is the render's error to report, after layout.
        let Ok(target) = anchor_target(state, node, &value) else {
            continue;
        };
        windows.insert(
            id.clone(),
            request(state, [node.bounds, node.visible_bounds], target)?
                .pinning(&state.metrics, pinned.get(id).copied()),
        );
        offsets.insert(id.clone(), target);
    }
    Ok(())
}

pub(crate) fn current(lists: &Lists) -> Windows {
    lists
        .iter()
        .map(|(id, state)| (id.clone(), state.window.clone()))
        .collect()
}

fn request(
    state: &ListState,
    [bounds, visible]: [[f32; 4]; 2],
    offset: f32,
) -> Result<Request, String> {
    request_with(state, [bounds, visible], offset, visible[3] as f64)
}

fn request_with(
    state: &ListState,
    [bounds, visible]: [[f32; 4]; 2],
    offset: f32,
    overscan: f64,
) -> Result<Request, String> {
    let clipped_top = (visible[1] - bounds[1]).max(0.0);
    // Overscan is the visible height, not the box's: a list grown to its rows inside another
    // scroll is as tall as all of them.
    let window = state.metrics.window(
        (offset - state.padding + clipped_top).max(0.0) as f64,
        visible[3] as f64,
        overscan,
    )?;
    Ok(Request {
        start: window.rows.start,
        end: window.rows.end,
        leading: window.leading,
        trailing: window.trailing,
        pinned: None,
        pinned_spacer: None,
    })
}

pub(crate) fn scroll_windows(
    display: &DisplayList,
    lists: &Lists,
    pinned: &Pinned,
) -> Result<Option<Windows>, String> {
    let mut windows = current(lists);
    let mut changed = false;
    for (index, node) in display.nodes.iter().enumerate() {
        let Some(scroll) = &node.scroll else {
            continue;
        };
        let Some(state) = lists.get(&scroll.id) else {
            continue;
        };
        // At rest: a moving animation never shifts a window.
        let at_rest = display.at_rest(index);
        let pin = pinned.get(&scroll.id).copied();
        let needed = request_with(
            state,
            at_rest,
            scroll.offset,
            f64::from(at_rest[1][3]) * KEEP_SLACK,
        )?;
        let kept = &state.window;
        let (leading, trailing) = state.metrics.spacers(kept.start..kept.end);
        let next = if kept.start < kept.end
            && kept.pinned.is_none()
            && pin.is_none()
            && kept.start <= needed.start
            && kept.end >= needed.end
            && (leading - kept.leading).abs() < 0.01
            && (trailing - kept.trailing).abs() < 0.01
        {
            kept.clone()
        } else {
            request(state, at_rest, scroll.offset)?.pinning(&state.metrics, pin)
        };
        changed |= !next.matches(&state.window);
        windows.insert(scroll.id.clone(), next);
    }
    Ok(changed.then_some(windows))
}

/// Reconcile measured row heights before publishing a candidate. All mutations are
/// confined to a cloned candidate cache until ViewSession commits the frame.
pub(crate) fn reconcile(
    records: &[Record],
    display: &mut DisplayList,
    lists: &mut Lists,
    offsets: &mut HashMap<String, f32>,
    pinned: &Pinned,
    moves: &HashMap<String, bool>,
    placements: &mut HashMap<String, crate::scene::node::Placement>,
) -> Result<Option<Windows>, String> {
    let mut glides = Vec::new();
    let mut alive = HashSet::new();
    let mut windows = Windows::new();
    let mut changed = false;
    for (index, record) in records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.tag == tag::LIST)
    {
        let id = record
            .string(field::LIST_ID)
            .ok_or("VIEW_LIST: missing identity")?
            .to_owned();
        alive.insert(id.clone());
        let node = &display.nodes[index];
        let scroll = node
            .scroll
            .as_ref()
            .ok_or("VIEW_LIST: missing scroll geometry")?;
        let count = record.number(field::LIST_COUNT).unwrap_or(0.0) as usize;
        let padding = scroll.content_insets[0];
        // Resolved by layout: the record still holds an `em` step as authored.
        let gap = scroll.row_gap;
        let width = scroll.content_size[0];
        // Measurement restoration must use the same content box as row anchors;
        // ignoring the bottom inset clamps an already anchored list on rerender.
        let viewport = scroll.content_size[1] as f64;
        let mut position = (scroll.offset - padding).max(0.0) as f64;
        let original_position = position;
        if !lists.contains_key(&id) {
            lists.insert(
                id.clone(),
                ListState {
                    metrics: ListMetrics::new(count, 64.0)?,
                    width,
                    measurement_dirty: false,
                    padding,
                    window: Request {
                        start: 0,
                        end: 0,
                        leading: 0.0,
                        trailing: 0.0,
                        pinned: None,
                        pinned_spacer: None,
                    },
                    anchor: None,
                    request_seq: 0,
                    moving: None,
                    height: node.bounds[3],
                    end: f32::INFINITY,
                    at_end: false,
                    basis: 0.0,
                    epoch: EPOCHS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    keys: None,
                },
            );
        }
        let state = lists.get_mut(&id).unwrap();
        placements.entry(id.clone()).or_default().epoch = state.epoch;
        if state.width != width || state.measurement_dirty {
            position = state.metrics.invalidate(64.0, position, viewport)?;
            state.width = width;
            state.measurement_dirty = false;
        }
        state.padding = padding;
        let keys = record.get(field::LIST_ITEM_KEYS);
        position = match (&state.keys, keys) {
            // At its start a list keeps none, as in CSS: rows added at the top show.
            (Some(old), Some(new)) if old != new && position > 0.0 => {
                let (old, new) = (decode_item_keys(old)?, decode_item_keys(new)?);
                if new.len() == count {
                    state.metrics.rekey(&old, &new, position, viewport)?
                } else {
                    state.metrics.resize(count, position, viewport)?
                }
            }
            _ => state.metrics.resize(count, position, viewport)?,
        };
        state.keys = keys.cloned();
        let rows: Vec<(usize, f64)> = records
            .iter()
            .enumerate()
            .filter(|(_, r)| r.parent == Some(index))
            .map(|(i, r)| {
                let row = r.number(field::LIST_ROW_INDEX).unwrap_or(0.0) as usize;
                (
                    row,
                    (display.nodes[i].bounds[3] + if row + 1 < count { gap } else { 0.0 }) as f64,
                )
            })
            .collect();
        let measured = state.metrics.measure(&rows, position, viewport)?;
        let measured = state.metrics.adapt_estimate(measured, viewport)?;
        let shift = (measured - original_position) as f32;
        let mut target = scroll.offset + shift;
        let mut glide = None;
        let anchor = record.get(field::LIST_ANCHOR).cloned();
        // A request moves the list; the prop is where it rests. Whichever changed last moves
        // it, a request in the same render as a new prop value.
        let seq = |request: &serde_json::Value| request["seq"].as_u64().unwrap_or(0);
        if let Some(request) = record
            .get(field::LIST_SCROLL)
            .filter(|request| seq(request) > state.request_seq)
        {
            state.request_seq = seq(request);
            state.moving = Some(Move::new(request.clone(), true));
        } else if anchor != state.anchor {
            state.moving = anchor.clone().map(|to| Move::new(to, false));
        }
        state.anchor = anchor;
        // A request whose row the list has since lost goes nowhere; a jump is spent once shown.
        if state.moving.as_ref().is_some_and(|m| {
            m.request && m.to["index"].as_u64().is_some_and(|i| i as usize >= count)
                || (m.shown && m.duration_ms().is_none())
        }) {
            state.moving = None;
        }
        let mut fresh = false;
        if let Some(m) = &state.moving {
            let to = anchor_target(state, node, &m.to)?;
            fresh = !m.shown;
            match m.duration_ms() {
                // The host scrolls there; each frame re-aims it as rows are measured. Frames
                // built before the first one commits start it.
                Some(duration) => {
                    glide = Some((
                        m.to.to_string(),
                        to,
                        duration,
                        m.applied.is_none() && !m.shown,
                    ))
                }
                None => target = to,
            }
        }
        // A glide that landed is over.
        if let Some((_, to, _, _)) = glide
            && state.moving.as_ref().is_some_and(|m| m.shown)
            && (scroll.offset - to.clamp(0.0, scroll.max_offset.max(0.0))).abs() <= 0.5
        {
            state.moving = None;
            glide = None;
        }
        // Anchored at its end and resting there, it stays there through whatever moves the end,
        // either way and by any amount: a row measured, growing or gone, a keyboard, a rotation.
        // The reader's scroll and a reveal let go; the reader back at the bottom the host shows
        // holds it again, though the end has moved on since. The host's offset may predate
        // frames the hold moved. Only the prop decides; a fresh move wins in its frame, and a
        // glide moves the list itself, resting at its end after only if it was going there.
        let end = anchor_target(state, node, &serde_json::Value::from("end"))?;
        let gliding_to = glide.as_ref().map(|(_, to, _, _)| *to);
        let held = gliding_to.is_none()
            && moves
                .get(&id)
                .copied()
                .unwrap_or(state.at_end || scroll.offset >= state.end - 1.0)
            && state
                .anchor
                .as_ref()
                .is_some_and(|anchor| anchors_end(anchor, count));
        state.height = node.bounds[3];
        state.end = end;
        if held && !fresh {
            target = end;
        }
        // The first pass measures from the offset the frame started at, and each later one
        // from the last one's: their shifts add up, until one placed the list somewhere else.
        let placement = placements.entry(id.clone()).or_default();
        if placement.placed.is_none() || !placement.measured {
            placement.shift += shift;
        }
        placement.measured = true;
        if fresh && gliding_to.is_none() && state.moving.is_some() {
            placement.placed = Some(true);
        } else if held && !fresh {
            placement.placed.get_or_insert(false);
        }
        if let Some((key, to, duration_ms, start)) = glide {
            glides.push((
                index,
                crate::scene::node::Glide {
                    key,
                    start,
                    to,
                    duration_ms,
                },
            ));
        }
        state.at_end = gliding_to.unwrap_or(target) >= end - 1.0;
        let moved = (target - scroll.offset).abs() > 0.01;
        if moved {
            offsets.insert(id.clone(), target);
            changed = true;
        }
        let mut desired = request(state, [node.bounds, node.visible_bounds], target)?
            .pinning(&state.metrics, pinned.get(&id).copied());
        // A pinned row apart from the window is the one whose neighbour is not the next row.
        let mut built: Vec<usize> = rows.iter().map(|r| r.0).collect();
        let mut keep = None;
        if built.len() > 1 && built[1] != built[0] + 1 {
            keep = Some(built.remove(0));
        } else if built.len() > 1 && built[built.len() - 1] != built[built.len() - 2] + 1 {
            keep = built.pop();
        }
        let start = built.first().copied().unwrap_or(desired.start);
        let end = built.last().map(|r| r + 1).unwrap_or(start);
        let actual = Request {
            start,
            end,
            leading: record.number(field::LIST_LEADING).unwrap_or(0.0) as f64,
            trailing: record.number(field::LIST_TRAILING).unwrap_or(0.0) as f64,
            pinned: keep,
            pinned_spacer: None,
        };
        // A rendered window that still covers the visible rows with slack, no more than a
        // few rows wider than a fresh one, with spacers that still fit the measurements, is
        // kept: rendering it again would only shift or drop rows.
        let needed = request_with(
            state,
            [node.bounds, node.visible_bounds],
            target,
            f64::from(node.visible_bounds[3]) * KEEP_SLACK,
        )?;
        let (leading, trailing) = state.metrics.spacers(actual.start..actual.end);
        if !moved
            && actual.pinned.is_none()
            && desired.pinned.is_none()
            && actual.start <= needed.start
            && actual.end >= needed.end
            && actual.end - actual.start <= desired.end - desired.start + SPARE_ROWS
            && (leading - actual.leading).abs() < 0.01
            && (trailing - actual.trailing).abs() < 0.01
        {
            desired = actual.clone();
        }
        changed |= !desired.matches(&actual);
        state.window = desired.clone();
        windows.insert(id, desired);
    }
    lists.retain(|id, _| alive.contains(id));
    for (index, glide) in glides {
        if let Some(scroll) = std::sync::Arc::make_mut(&mut display.nodes)[index]
            .scroll
            .as_mut()
        {
            scroll.glide = Some(glide);
        }
    }
    Ok(changed.then_some(windows))
}

/// A frame of `generation` was committed. Its move stays unsettled until it, or a later
/// frame, presents: see [`presented`].
/// `placements` say how far its measuring moved each list's rows.
pub(crate) fn commit(
    lists: &mut Lists,
    generation: u64,
    placements: &HashMap<String, crate::scene::node::Placement>,
) {
    for (id, state) in lists.iter_mut() {
        if let Some(m) = &mut state.moving
            && !m.shown
        {
            m.applied.get_or_insert(generation);
        }
        if let Some(placement) = placements.get(id) {
            state.basis += f64::from(placement.shift);
        }
    }
}

/// The lives of lists, counted across sessions so that none repeats.
static EPOCHS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How far measuring has moved each list's rows, in all, and in which life of the list.
pub(crate) fn bases(lists: &Lists) -> impl Iterator<Item = (&String, (u64, f64))> {
    lists
        .iter()
        .map(|(id, state)| (id, (state.epoch, state.basis)))
}

/// What the host did since the frames the lists remember: a list the reader or a reveal moved
/// rests at its end only if that left it at the bottom, and a glide the host no longer runs is
/// over, landed or taken over.
pub(crate) fn settle_moves(
    lists: &mut Lists,
    moves: &HashMap<String, bool>,
    gliding: &HashSet<String>,
) {
    for (id, state) in lists.iter_mut() {
        if let Some(at_bottom) = moves.get(id) {
            state.at_end = *at_bottom;
        }
        if state.moving.as_ref().is_some_and(|m| {
            m.shown
                && m.duration_ms().is_some()
                && (moves.contains_key(id) || !gliding.contains(id))
        }) {
            state.moving = None;
        }
    }
}

/// Within this of its end, a list is at it, as a scroll edge is.
pub(crate) const AT_END: f32 = 0.5;

/// Lists resting at their end that nothing moved since, with that end as last laid out: there
/// they are, whatever offset the host still has from older frames.
pub(crate) fn resting_at_end(lists: &Lists) -> impl Iterator<Item = (&String, f32)> {
    lists
        .iter()
        .filter(|(_, state)| {
            state.at_end
                && state.moving.is_none()
                && state
                    .anchor
                    .as_ref()
                    .is_some_and(|anchor| anchors_end(anchor, state.metrics.len()))
        })
        .map(|(id, state)| (id, state.end))
}

/// Lists moved by a frame the host has not shown yet, and whether the move glides.
pub(crate) fn unsettled(lists: &Lists) -> impl Iterator<Item = (&String, bool)> {
    lists.iter().filter_map(|(id, state)| {
        state
            .moving
            .as_ref()
            .filter(|m| m.applied.is_some() && !m.shown)
            .map(|m| (id, m.duration_ms().is_some()))
    })
}

/// The host showed the frame of `generation`: the moves it and earlier frames made are where
/// the host's lists now are.
pub(crate) fn presented(lists: &mut Lists, generation: u64) {
    for state in lists.values_mut() {
        if let Some(m) = &mut state.moving
            && m.applied.take_if(|first| *first <= generation).is_some()
        {
            m.shown = true;
        }
    }
}

/// Whether `anchor` aims at the end of a list of `count` rows: `"end"`, or its last row's bottom.
fn anchors_end(value: &serde_json::Value, count: usize) -> bool {
    value == "end"
        || (value["align"] == "end"
            && value["index"]
                .as_u64()
                .is_some_and(|index| index as usize + 1 == count))
}

/// A dev hint naming a `<List>` grown to fit its rows past what shows: it never scrolls itself,
/// so the scroll around it carries it, and its anchor and scroll edges do nothing.
pub(crate) fn unbounded_hint(
    records: &[Record],
    nodes: &[crate::scene::node::NodeSnapshot],
    lists: &Lists,
) -> Option<String> {
    let (record, _) = records.iter().zip(nodes).find(|(record, node)| {
        let (Some(scroll), Some(state)) = (
            node.scroll.as_ref().filter(|_| record.tag == tag::LIST),
            record.string(field::LIST_ID).and_then(|id| lists.get(id)),
        ) else {
            return false;
        };
        let insets = scroll.content_insets[0] + scroll.content_insets[2];
        scroll.max_offset <= 0.0
            && state.metrics.total() as f32 + insets + 0.5 >= node.bounds[3]
            && node.bounds[3] > node.visible_bounds[3] + 0.5
    })?;
    let name = match &*record.key {
        "" => "<List>".to_owned(),
        key => format!("<List key=\"{key}\">"),
    };
    Some(format!(
        "VIEW_LIST_UNBOUNDED: {name} has no height bound and grows to fit its rows, so it never \
         scrolls itself; give it one (flex-1 inside a column of bounded height, or an h-* or \
         max-h-* class) so its anchor and scroll edges work"
    ))
}
