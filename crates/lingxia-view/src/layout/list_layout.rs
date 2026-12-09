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
    /// The anchor the host has shown a frame for.
    anchor: Option<serde_json::Value>,
    next_anchor: Option<serde_json::Value>,
    /// An anchor a committed frame moved to and the first such frame, until one presents: a
    /// frame the host drops must not use the anchor up.
    applied: Option<(u64, Option<serde_json::Value>)>,
    /// The viewport height and the offset of the end, as last laid out.
    height: f32,
    end: f32,
    /// This frame resized an end-anchored list that rested at its end: it stays there.
    held_at_end: bool,
    /// The rows' `itemKeys` as last laid out, so a keyed insert or removal keeps the reader's row.
    keys: Option<serde_json::Value>,
}

pub(crate) type Lists = HashMap<String, ListState>;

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
    if value == "end" {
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
                    next_anchor: None,
                    applied: None,
                    height: node.bounds[3],
                    end: f32::INFINITY,
                    held_at_end: false,
                    keys: None,
                },
            );
        }
        let state = lists.get_mut(&id).unwrap();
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
        let mut target = scroll.offset + (measured - original_position) as f32;
        let mut glide = None;
        let next_anchor = record.get(field::LIST_ANCHOR).cloned();
        let changed_anchor = next_anchor != state.anchor;
        if let Some(value) = &next_anchor
            && (changed_anchor || value.get("durationMs").is_some())
        {
            let to = anchor_target(state, node, value)?;
            match value["durationMs"].as_f64().filter(|d| *d > 0.0) {
                // The host scrolls there; each frame re-aims it as rows are measured.
                Some(duration) => glide = Some((value.to_string(), to, duration as f32)),
                None => target = to,
            }
        }
        // A keyboard, a rotation or a growing neighbour resized it: one that showed its end
        // still does, and one the reader scrolled away from keeps its place.
        let end = anchor_target(state, node, &serde_json::Value::from("end"))?;
        if (state.height - node.bounds[3]).abs() > 0.01
            && scroll.offset >= state.end - 1.0
            && next_anchor
                .as_ref()
                .is_some_and(|anchor| anchors_end(anchor, count))
        {
            state.held_at_end = true;
        }
        state.height = node.bounds[3];
        state.end = end;
        if state.held_at_end && glide.is_none() {
            target = end;
        }
        state.next_anchor = next_anchor;
        if let Some((key, to, duration_ms)) = glide {
            glides.push((
                index,
                crate::scene::node::Glide {
                    key,
                    // Frames built before the first one presents continue its glide.
                    start: changed_anchor
                        && state.applied.as_ref().map(|(_, anchor)| anchor)
                            != Some(&state.next_anchor),
                    to,
                    duration_ms,
                },
            ));
        }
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

/// A frame of `generation` was committed. Its anchors stay unsettled until it, or a later
/// frame, presents: see [`presented`].
pub(crate) fn commit(lists: &mut Lists, generation: u64) {
    for state in lists.values_mut() {
        if state.next_anchor == state.anchor {
            state.applied = None;
        } else if state.applied.as_ref().map(|(_, anchor)| anchor) != Some(&state.next_anchor) {
            state.applied = Some((generation, state.next_anchor.clone()));
        }
        state.held_at_end = false;
    }
}

/// Lists moved to an anchor by a frame the host has not shown yet.
pub(crate) fn unsettled(lists: &Lists) -> impl Iterator<Item = &String> {
    lists
        .iter()
        .filter(|(_, state)| state.applied.is_some())
        .map(|(id, _)| id)
}

/// The host showed the frame of `generation`: the anchors it and earlier frames moved to are
/// where the host's lists now are.
pub(crate) fn presented(lists: &mut Lists, generation: u64) {
    for state in lists.values_mut() {
        if let Some((_, anchor)) = state.applied.take_if(|(first, _)| *first <= generation) {
            state.anchor = anchor;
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
