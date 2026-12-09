//! Desired scroll offsets owned by the input thread. A late frame never
//! overwrites newer finger movement: offsets carry a revision.
use super::frame::PresentedFrame;
use crate::scene::node::{NodeSnapshot, ScrollAxis, ScrollSnapshot};
use std::collections::HashMap;

/// Room a revealed field keeps from the keyboard and the scroll's edges: a focus, `fill` or
/// `scrollIntoView` never leaves it flush on an edge.
pub(crate) const FIELD_REVEAL_MARGIN: f32 = 12.0;

// The native schema bounds nesting; this also rejects malformed parent cycles.
const MAX_DEPTH: usize = 129;

#[derive(Default)]
pub struct ScrollModel {
    offsets: HashMap<String, f32>,
    regions: HashMap<String, ScrollSnapshot>,
    revision: u64,
    /// Snapping regions a finger, wheel or fling moved since the last settle.
    moved_snaps: std::collections::BTreeSet<String>,
    /// Snap points regions head for instead of the nearest: a `bind` the View set, a
    /// `snap-always` fling, an assistive step.
    goals: HashMap<String, f32>,
    /// The snap index each bound region last reported.
    reported: HashMap<String, usize>,
    /// Where a wheel or trackpad swipe found each `snap-always` region, for paging.
    wheeled_from: HashMap<String, f32>,
    /// List anchors with a `durationMs` the host is scrolling toward.
    glides: HashMap<String, GlideRun>,
    started_glides: Vec<String>,
    /// Root edges under all bars and the keyboard; a reveal stops clear of them.
    obscured: [f32; 4],
    /// The same without host bars, which an open dialog rises above.
    obscured_by_system: [f32; 4],
}

struct GlideRun {
    key: String,
    from: f32,
    to: f32,
    duration_ms: f32,
    started: Option<std::time::Duration>,
}

/// Grace past a glide's duration for the frame that confirms its landing.
const GLIDE_GRACE_MS: f32 = 1000.0;

fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

impl ScrollModel {
    /// Forgets every region; only the host's obscured edges outlive the page.
    pub fn clear(&mut self) {
        *self = Self {
            revision: self.revision + 1,
            obscured: self.obscured,
            obscured_by_system: self.obscured_by_system,
            ..Self::default()
        };
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Offsets to request with the next frame.
    pub fn snapshot(&self) -> HashMap<String, f32> {
        self.offsets.clone()
    }

    pub fn offset(&self, id: &str) -> f32 {
        self.offsets.get(id).copied().unwrap_or(0.0)
    }

    fn parent(region: &ScrollSnapshot) -> Option<&str> {
        region.parent.as_deref()
    }

    /// The first region at or above `id` that scrolls along `axis`.
    pub fn target_for_axis<'a>(
        &'a self,
        mut id: Option<&'a str>,
        axis: ScrollAxis,
    ) -> Option<String> {
        for _ in 0..MAX_DEPTH {
            let region = self.regions.get(id?)?;
            if region.axis == axis && region.max_offset > 0.0 {
                return Some(region.id.clone());
            }
            if region.axis == axis && region.contain {
                return None;
            }
            id = Self::parent(region);
        }
        None
    }

    pub fn axis(&self, id: &str) -> ScrollAxis {
        self.regions
            .get(id)
            .map(|region| region.axis)
            .unwrap_or(ScrollAxis::Vertical)
    }

    /// Adopt a presented frame's regions, reapplying finger movement made since it was requested.
    pub fn accept(
        &mut self,
        frame: &PresentedFrame,
        requested_revision: u64,
        requested: &HashMap<String, f32>,
    ) {
        let previous = std::mem::take(&mut self.regions);
        for scroll in frame.nodes.iter().filter_map(|node| node.scroll.as_ref()) {
            if let Some(index) = scroll.snap_index
                && let Some(point) = scroll
                    .snap
                    .get(index.min(scroll.snap.len().saturating_sub(1)))
            {
                // A region's first frame starts on its bound point; later ones spring to a new one.
                let first = !previous.contains_key(&scroll.id);
                if first {
                    self.reported.insert(scroll.id.clone(), index);
                }
                let changed = previous
                    .get(&scroll.id)
                    .and_then(|before| before.snap_index)
                    != Some(index)
                    && self.reported.get(&scroll.id) != Some(&index);
                // Input made since the frame was requested wins over the View's older index.
                let newer_input =
                    requested_revision != self.revision && self.goals.contains_key(&scroll.id);
                if (changed && !newer_input) || (first && (point - scroll.offset).abs() > 0.25) {
                    // The View holds this index now: landing anywhere else is news to it.
                    self.reported.insert(scroll.id.clone(), index);
                    self.goals.insert(scroll.id.clone(), *point);
                    self.moved_snaps.insert(scroll.id.clone());
                }
            }
            self.regions.insert(scroll.id.clone(), scroll.clone());
            // Measurement can move the frame's origin while newer finger deltas are pending.
            let correction = scroll.offset - requested.get(&scroll.id).copied().unwrap_or(0.0);
            let desired = if requested_revision == self.revision {
                scroll.offset
            } else {
                self.offset(&scroll.id) + correction
            };
            let max = scroll.max_offset.max(0.0);
            let desired = desired.clamp(0.0, max);
            self.offsets.insert(scroll.id.clone(), desired);
            if let Some(glide) = &scroll.glide {
                let to = glide.to.clamp(0.0, max);
                if glide.start {
                    self.glides.insert(
                        scroll.id.clone(),
                        GlideRun {
                            key: glide.key.clone(),
                            from: desired,
                            to,
                            duration_ms: glide.duration_ms,
                            started: None,
                        },
                    );
                    self.started_glides.push(scroll.id.clone());
                } else if let Some(run) = self.glides.get_mut(&scroll.id)
                    && run.key == glide.key
                {
                    run.from += correction;
                    run.to = to;
                }
            } else if let Some(run) = self.glides.get_mut(&scroll.id) {
                run.from += correction;
                run.to = (run.to + correction).clamp(0.0, max);
            }
        }
        let regions = &self.regions;
        self.offsets.retain(|id, _| regions.contains_key(id));
        self.goals.retain(|id, _| regions.contains_key(id));
        self.wheeled_from.retain(|id, _| regions.contains_key(id));
        self.reported.retain(|id, _| regions.contains_key(id));
        self.glides.retain(|id, _| regions.contains_key(id));
    }

    /// Regions whose glide began with the last accepted frame.
    pub fn take_started_glides(&mut self) -> Vec<String> {
        std::mem::take(&mut self.started_glides)
    }

    /// Move a gliding region to where it is at `now`: `None` once input or a newer anchor
    /// took it over, `Some(true)` once a frame showed it landed.
    pub fn glide_step(&mut self, id: &str, now: std::time::Duration, jump: bool) -> Option<bool> {
        let run = self.glides.get_mut(id)?;
        let started = *run.started.get_or_insert(now);
        let elapsed = now.saturating_sub(started).as_secs_f32() * 1000.0;
        let t = if jump {
            1.0
        } else {
            (elapsed / run.duration_ms).min(1.0)
        };
        let (at, to, late) = (
            run.from + (run.to - run.from) * ease_in_out(t),
            run.to,
            elapsed > run.duration_ms + GLIDE_GRACE_MS,
        );
        self.scroll_to(id, at);
        if t >= 1.0 && ((self.offset(id) - to).abs() <= 0.5 || late) {
            self.glides.remove(id);
            return Some(true);
        }
        Some(false)
    }

    /// A wheel or trackpad swipe begins on `id`: a `snap-always` region pages from here.
    pub fn wheel_began(&mut self, id: &str) {
        if self.snap_stop(id) {
            self.wheeled_from.insert(id.to_owned(), self.offset(id));
        }
    }

    pub fn rtl(&self, id: &str) -> bool {
        self.regions.get(id).is_some_and(|region| region.rtl)
    }

    pub fn snap_stop(&self, id: &str) -> bool {
        self.regions
            .get(id)
            .is_some_and(|region| region.snap_stop && !region.snap.is_empty())
    }

    /// A `snap-always` release: on to the next point past where the gesture began, in the
    /// fling's direction (offset direction), or back to the nearest one when it was slow.
    pub fn snap_fling(&mut self, id: &str, from: f32, direction: f32) {
        let Some(region) = self.regions.get(id) else {
            return;
        };
        let offset = self.offset(id);
        let goal = if direction > 0.0 {
            region
                .snap
                .iter()
                .copied()
                .find(|point| *point > from + 0.5)
        } else if direction < 0.0 {
            region
                .snap
                .iter()
                .rev()
                .copied()
                .find(|point| *point < from - 0.5)
        } else {
            None
        }
        .or_else(|| nearest(&region.snap, offset));
        if let Some(goal) = goal {
            self.goals.insert(id.to_owned(), goal);
            self.moved_snaps.insert(id.to_owned());
            self.revision += 1;
        }
    }

    /// Step a snapping region one point on (`1`) or back (`-1`), for keys and assistive input.
    pub fn snap_step(&mut self, id: &str, direction: i32) -> bool {
        let Some(region) = self.regions.get(id) else {
            return false;
        };
        let at = self
            .goals
            .get(id)
            .copied()
            .unwrap_or_else(|| self.offset(id));
        let goal = if direction > 0 {
            region.snap.iter().copied().find(|point| *point > at + 0.5)
        } else {
            region
                .snap
                .iter()
                .rev()
                .copied()
                .find(|point| *point < at - 0.5)
        };
        let Some(goal) = goal else { return false };
        self.goals.insert(id.to_owned(), goal);
        self.moved_snaps.insert(id.to_owned());
        self.revision += 1;
        true
    }

    /// A region came to rest: its snap index, with the handle to tell when it changed.
    pub fn snap_settled(&mut self, id: &str) -> Option<(u64, usize)> {
        self.goals.remove(id);
        self.wheeled_from.remove(id);
        let region = self.regions.get(id)?;
        let handle = region.on_snap?;
        let offset = self.offset(id);
        let index = (0..region.snap.len()).min_by(|a, b| {
            (region.snap[*a] - offset)
                .abs()
                .total_cmp(&(region.snap[*b] - offset).abs())
        })?;
        (self.reported.insert(id.to_owned(), index) != Some(index)).then_some((handle, index))
    }

    /// How far a region scrolls; 0 for an unknown one.
    pub fn max_offset(&self, id: &str) -> f32 {
        self.regions
            .get(id)
            .map_or(0.0, |region| region.max_offset.max(0.0))
    }

    /// Put one region at `offset`, clamped; nothing hands over to ancestors.
    pub fn scroll_to(&mut self, id: &str, offset: f32) -> bool {
        let Some(region) = self.regions.get(id) else {
            return false;
        };
        let offset = offset.clamp(0.0, region.max_offset.max(0.0));
        if !offset.is_finite() || self.offset(id) == offset {
            return false;
        }
        self.offsets.insert(id.to_owned(), offset);
        self.revision += 1;
        true
    }

    /// Snapping regions moved by input since the last call.
    pub fn take_moved_snaps(&mut self) -> Vec<String> {
        std::mem::take(&mut self.moved_snaps).into_iter().collect()
    }

    /// The snap point region `id` settles on, when it is not on it: its goal, else the nearest.
    pub fn snap_target(&self, id: &str) -> Option<f32> {
        let region = self.regions.get(id)?;
        let offset = self.offset(id);
        if let Some(goal) = self.goals.get(id) {
            return ((goal - offset).abs() > 0.25).then_some(*goal);
        }
        // A swipe that moved a `snap-always` region an eighth of a page goes one page on.
        if let Some(from) = self.wheeled_from.get(id).copied()
            && region.snap_stop
        {
            let page = region
                .snap
                .windows(2)
                .map(|w| w[1] - w[0])
                .fold(f32::INFINITY, f32::min);
            let next = if offset > from + page / 8.0 {
                region
                    .snap
                    .iter()
                    .copied()
                    .find(|point| *point > from + 0.5)
            } else if offset < from - page / 8.0 {
                region
                    .snap
                    .iter()
                    .rev()
                    .copied()
                    .find(|point| *point < from - 0.5)
            } else {
                None
            };
            if let Some(next) = next.or_else(|| nearest(&region.snap, from)) {
                return ((next - offset).abs() > 0.25).then_some(next);
            }
        }
        let nearest = region
            .snap
            .iter()
            .copied()
            .min_by(|a, b| (a - offset).abs().total_cmp(&(b - offset).abs()))?;
        ((nearest - offset).abs() > 0.25).then_some(nearest)
    }

    /// Move a region, handing remaining distance to ancestors on the same axis.
    pub fn scroll_by(&mut self, id: &str, delta: f32) -> bool {
        self.move_by(id, delta, false)
    }

    /// A finger or fling distance: positive moves content toward the start of
    /// the screen axis, which advances an RTL horizontal region's offset backwards.
    pub fn drag_by(&mut self, id: &str, delta: f32) -> bool {
        self.move_by(id, delta, true)
    }

    fn move_by(&mut self, id: &str, mut delta: f32, visual: bool) -> bool {
        if !delta.is_finite() {
            return false;
        }
        let axis = self.axis(id);
        let mut id = Some(id.to_owned());
        let mut changed = false;
        for _ in 0..MAX_DEPTH {
            let Some(current) = id.take() else { break };
            if delta.abs() <= 0.001 {
                break;
            }
            let Some(region) = self.regions.get(&current) else {
                break;
            };
            let parent = region.parent.clone();
            if region.axis == axis {
                self.glides.remove(&current);
                let sign = if visual && region.rtl { -1.0 } else { 1.0 };
                let before = self.offset(&current);
                let after = (before + sign * delta).clamp(0.0, region.max_offset.max(0.0));
                if after != before {
                    if !region.snap.is_empty() {
                        self.moved_snaps.insert(current.clone());
                    }
                    self.offsets.insert(current, after);
                    changed = true;
                }
                delta -= sign * (after - before);
                if region.contain {
                    break;
                }
            }
            id = parent;
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    /// Move region `id` alone by a finger distance (as `drag_by`); returns the distance it took.
    pub fn drag_region(&mut self, id: &str, delta: f32) -> f32 {
        let Some(region) = self.regions.get(id) else {
            return 0.0;
        };
        if !delta.is_finite() {
            return 0.0;
        }
        let sign = if region.rtl { -1.0 } else { 1.0 };
        let before = self.offset(id);
        let after = (before + sign * delta).clamp(0.0, region.max_offset.max(0.0));
        self.glides.remove(id);
        if after == before {
            return 0.0;
        }
        if !region.snap.is_empty() {
            self.moved_snaps.insert(id.to_owned());
        }
        self.offsets.insert(id.to_owned(), after);
        self.revision += 1;
        sign * (after - before)
    }

    pub fn contains_region(&self, id: &str) -> bool {
        self.regions.get(id).is_some_and(|region| region.contain)
    }

    /// Whether a region or an ancestor on `axis` can still move in `direction`.
    pub fn can_scroll(&self, id: Option<&str>, direction: i32, axis: ScrollAxis) -> bool {
        self.movable_toward(id, direction, axis).is_some()
    }

    /// The innermost of a region and its ancestors on `axis` that can still move in
    /// `direction`; an `overscroll-contain` region at its edge ends the search.
    pub fn movable_toward<'a>(
        &'a self,
        mut id: Option<&'a str>,
        direction: i32,
        axis: ScrollAxis,
    ) -> Option<&'a str> {
        for _ in 0..MAX_DEPTH {
            let region = self.regions.get(id?)?;
            let value = self.offset(&region.id);
            if region.axis == axis
                && (if direction < 0 {
                    value > 0.001
                } else {
                    value < region.max_offset - 0.001
                })
            {
                return Some(&region.id);
            }
            if region.axis == axis && region.contain {
                return None;
            }
            id = Self::parent(region);
        }
        None
    }

    /// Offsets that bring `target` into view through every scroll ancestor, or `None` if it cannot be.
    pub fn reveal_offsets(
        &self,
        frame: &PresentedFrame,
        target: &NodeSnapshot,
    ) -> Option<HashMap<String, f32>> {
        self.reveal_offsets_with(frame, target, 0.0)
    }

    /// `margin` is room kept around the target inside each scroll it is revealed through.
    pub fn reveal_offsets_with(
        &self,
        frame: &PresentedFrame,
        target: &NodeSnapshot,
        margin: f32,
    ) -> Option<HashMap<String, f32>> {
        self.reveal_offsets_aligned(frame, target, margin, false)
    }

    /// Like `reveal_offsets_with`, optionally aligning the target's start edge to the vertical
    /// scroll viewport's leading edge (`block: 'start'`).
    pub fn reveal_offsets_aligned(
        &self,
        frame: &PresentedFrame,
        target: &NodeSnapshot,
        margin: f32,
        block_start: bool,
    ) -> Option<HashMap<String, f32>> {
        let valid = |[x, y, w, h]: [f32; 4]| {
            [x, y, w, h].iter().all(|v| v.is_finite()) && w > 0.0 && h > 0.0
        };
        if !valid(target.bounds) {
            return None;
        }
        let margin = margin.max(0.0);
        let mut start = [target.bounds[0] - margin, target.bounds[1] - margin];
        let mut end = [
            target.bounds[0] + target.bounds[2] + margin,
            target.bounds[1] + target.bounds[3] + margin,
        ];
        let mut changes = HashMap::new();
        let mut id = target.scroll_parent.clone();
        for _ in 0..MAX_DEPTH {
            let Some(current) = id.take() else {
                return Some(changes);
            };
            let owner = frame.nodes.iter().find(|node| {
                node.scroll
                    .as_ref()
                    .is_some_and(|scroll| scroll.id == current)
            })?;
            let region = owner.scroll.as_ref()?;
            let bounds = if region.parent.is_none() {
                owner.visible_bounds
            } else {
                owner.bounds
            };
            if !valid(bounds) {
                return None;
            }
            let axis = match region.axis {
                ScrollAxis::Horizontal => 0,
                ScrollAxis::Vertical => 1,
            };
            let cross = 1 - axis;
            start[cross] = start[cross].max(bounds[cross]);
            end[cross] = end[cross].min(bounds[cross] + bounds[cross + 2]);
            if end[cross] <= start[cross] {
                return None;
            }
            let before = self.offset(&current);
            let pending = before - region.offset;
            start[axis] -= pending;
            end[axis] -= pending;
            // Its padding is scroll padding: a reveal stops clear of it, so of the bars a page scroll runs under.
            let (lead, trail) = match region.axis {
                ScrollAxis::Horizontal => (region.content_insets[3], region.content_insets[1]),
                ScrollAxis::Vertical => (region.content_insets[0], region.content_insets[2]),
            };
            let mut low = bounds[axis] + lead;
            let mut high = bounds[axis] + bounds[axis + 2] - trail;
            // A root region's visible part ends where bars and the keyboard begin.
            if region.parent.is_none()
                && let Some(root) = frame.nodes.first()
            {
                let obscured = self.obscured(frame);
                let (before_edge, after_edge) = match region.axis {
                    ScrollAxis::Horizontal => (obscured[3], obscured[1]),
                    ScrollAxis::Vertical => (obscured[0], obscured[2]),
                };
                low = low.max(root.bounds[axis] + before_edge);
                high = high.min(root.bounds[axis] + root.bounds[axis + 2] - after_edge);
            }
            // Sticky boxes this scroll holds on this axis cover its edge beside the target: a
            // table's pinned first column, a section header. A reveal stops clear of them.
            for node in frame.nodes.iter() {
                if node
                    .sticky
                    .as_ref()
                    .and_then(|sticky| sticky[axis].as_deref())
                    != Some(current.as_str())
                    || node.identity == target.identity
                    || super::frame::descends(target, node)
                    || super::frame::descends(node, target)
                {
                    continue;
                }
                let b = node.bounds;
                if b[cross] >= end[cross] || b[cross] + b[cross + 2] <= start[cross] {
                    continue;
                }
                // Only stuck at an edge it holds to, its inset from that edge.
                let (from, to) = (b[axis], b[axis] + b[axis + 2]);
                let [before, after] = match region.axis {
                    ScrollAxis::Horizontal => [node.sticky_insets[3], node.sticky_insets[1]],
                    ScrollAxis::Vertical => [node.sticky_insets[0], node.sticky_insets[2]],
                };
                if before.is_some_and(|inset| from <= low + inset + 0.5) && to > low {
                    low = low.max(to);
                } else if after.is_some_and(|inset| to >= high - inset - 0.5) && from < high {
                    high = high.min(from);
                }
            }
            let high = high.max(low);
            let delta = if (block_start && region.axis == ScrollAxis::Vertical)
                || start[axis] < low
                || end[axis] - start[axis] > high - low
            {
                start[axis] - low
            } else {
                (end[axis] - high).max(0.0)
            };
            let after = (before + delta).clamp(0.0, region.max_offset.max(0.0));
            if after != before {
                changes.insert(current.clone(), after);
            }
            start[axis] = low.max(start[axis] - (after - before));
            end[axis] = high.min(end[axis] - (after - before));
            if end[axis] <= start[axis] {
                return None;
            }
            id = region.parent.clone();
        }
        None
    }

    pub fn set_obscured(&mut self, bars: [f32; 4], system: [f32; 4]) {
        let clean = |edges: [f32; 4]| edges.map(|e| if e.is_finite() { e.max(0.0) } else { 0.0 });
        self.obscured = clean(bars);
        self.obscured_by_system = clean(system);
    }

    /// The root edges covered while `frame` shows.
    pub fn obscured(&self, frame: &PresentedFrame) -> [f32; 4] {
        if crate::interaction::frame::has_open_dialog(frame) {
            self.obscured_by_system
        } else {
            self.obscured
        }
    }

    pub fn can_reveal(&self, frame: &PresentedFrame, target: &NodeSnapshot) -> bool {
        target.scroll_parent.is_some()
            && !clipped_away(frame, target)
            && self.reveal_offsets(frame, target).is_some()
    }

    /// Apply reveal offsets; returns whether any region moved.
    pub fn reveal(&mut self, frame: &PresentedFrame, target: &NodeSnapshot) -> bool {
        self.reveal_with(frame, target, 0.0)
    }

    /// Like `reveal`, keeping `margin` around the target: a field a script brings into view
    /// does not sit flush on an edge.
    pub fn reveal_with(
        &mut self,
        frame: &PresentedFrame,
        target: &NodeSnapshot,
        margin: f32,
    ) -> bool {
        self.reveal_aligned(frame, target, margin, false)
    }

    pub fn reveal_aligned(
        &mut self,
        frame: &PresentedFrame,
        target: &NodeSnapshot,
        margin: f32,
        block_start: bool,
    ) -> bool {
        if target.scroll_parent.is_none() {
            return false;
        }
        match self.reveal_offsets_aligned(frame, target, margin, block_start) {
            Some(changes) if !changes.is_empty() => {
                self.offsets.extend(changes);
                self.revision += 1;
                true
            }
            _ => false,
        }
    }
}

/// A box that clips its children, inside the scroll `target` is in, shows none of `target`:
/// the box moves with it, so no scrolling brings it into view.
fn clipped_away(frame: &PresentedFrame, target: &NodeSnapshot) -> bool {
    use super::frame::descends;
    let owner = frame.nodes.iter().find(|node| {
        node.scroll
            .as_ref()
            .is_some_and(|scroll| Some(&scroll.id) == target.scroll_parent.as_ref())
    });
    let [x, y, w, h] = target.bounds;
    frame.nodes.iter().any(|node| {
        let [cx, cy, cw, ch] = node.bounds;
        node.clips_children
            && node.scroll.is_none()
            && descends(target, node)
            && owner.is_none_or(|owner| descends(node, owner))
            && !(x < cx + cw && cx < x + w && y < cy + ch && cy < y + h)
    })
}

fn nearest(points: &[f32], at: f32) -> Option<f32> {
    points
        .iter()
        .copied()
        .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_forgets_snap_and_glide_state() {
        let mut scroll = ScrollModel::default();
        scroll.set_obscured([1.0; 4], [2.0; 4]);
        scroll.moved_snaps.insert("s".into());
        scroll.goals.insert("s".into(), 10.0);
        scroll.reported.insert("s".into(), 1);
        scroll.wheeled_from.insert("s".into(), 5.0);
        scroll.glides.insert(
            "s".into(),
            GlideRun {
                key: "k".into(),
                from: 0.0,
                to: 10.0,
                duration_ms: 100.0,
                started: None,
            },
        );
        scroll.started_glides.push("s".into());
        let revision = scroll.revision();
        scroll.clear();
        assert!(scroll.take_moved_snaps().is_empty());
        assert!(scroll.take_started_glides().is_empty());
        assert!(scroll.goals.is_empty() && scroll.reported.is_empty());
        assert!(scroll.wheeled_from.is_empty() && scroll.glides.is_empty());
        assert_eq!(scroll.revision(), revision + 1);
        assert_eq!(
            (scroll.obscured, scroll.obscured_by_system),
            ([1.0; 4], [2.0; 4])
        );
    }
}
