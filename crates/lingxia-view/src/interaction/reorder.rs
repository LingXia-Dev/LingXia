//! `onReorder` containers: a lifted child follows the pointer, its siblings make room for it,
//! and on release it settles into its new place before the View hears the drop. Offsets are
//! input-thread state, like drag offsets; the host steps them each refresh.
//!
//! Positions are along the container's axis in content coordinates: screen position plus the
//! auto-scrolled region's offset (`scroll`), so a scroll under a still finger moves the target.
use super::frame::PresentedFrame;
use crate::scene::node::{ReorderSnapshot, ScrollAxis};
use std::collections::HashMap;
use std::time::Duration;

/// How quickly siblings and a dropped child close on their place: the time constant of an
/// exponential approach, which lands in about four of them.
const TAU: f32 = 0.04;
/// How long a settled drop waits for the View's new order before the children go back.
pub const AWAIT: Duration = Duration::from_millis(1000);
/// The band at a scroll's edge that scrolls it, logical px, and its fastest speed in px/s.
const EDGE: f32 = 48.0;
const EDGE_SPEED: f32 = 900.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Lifted,
    /// Released: the child closes on its slot; the drop is reported when it lands.
    Dropping,
    /// Reported: the offsets hold the new order until a frame shows it, or `until` passes.
    Awaiting {
        until: Option<Duration>,
    },
    /// Cancelled or refused: every child goes back to its place.
    Returning,
}

/// A child as last laid out: its identity, its place, and its start and size at rest, in
/// content coordinates.
struct Built {
    identity: String,
    place: usize,
    start: f32,
    size: f32,
    /// `reorderFixed`: it never moves, and nothing is dropped across it.
    fixed: bool,
}

struct Lift {
    container: String,
    handle: u64,
    axis: ScrollAxis,
    /// `-1` when the children run against the axis (row-reverse, right to left).
    dir: f32,
    /// A `<List>`'s scroll id and row count: places are row indices, and the rows built are
    /// read again from each frame.
    list: Option<(String, usize)>,
    built: Vec<Built>,
    /// The places of the `reorderFixed` children seen, which bound where the lifted one drops.
    walls: std::collections::BTreeSet<usize>,
    lifted: String,
    /// How far a passed child moves to close the lifted child's room: after it, and before it.
    room: [f32; 2],
    from: usize,
    to: usize,
    /// Pointer less the lifted child's start, at the lift.
    grab: f32,
    pointer: f32,
    scroll: f32,
    phase: Phase,
}

impl Lift {
    fn find(&self, place: usize) -> Option<&Built> {
        self.built.iter().find(|built| built.place == place)
    }

    fn me(&self) -> Option<&Built> {
        self.built
            .iter()
            .find(|built| built.identity == self.lifted)
    }

    /// A child's begin and end along the children's own order.
    fn along(&self, built: &Built) -> (f32, f32) {
        if self.dir > 0.0 {
            (built.start, built.start + built.size)
        } else {
            (-(built.start + built.size), -built.start)
        }
    }

    /// Where child `built` goes, as an offset from its place, with the lifted child at `to`.
    fn shift(&self, built: &Built) -> f32 {
        let (from, to, at) = (self.from, self.to, built.place);
        let along = if from < at && at <= to {
            -self.room[0]
        } else if to <= at && at < from {
            self.room[1]
        } else {
            0.0
        };
        along * self.dir
    }

    /// The lifted child's offset at its new place: its end meets the end of the child it
    /// passed last, or its start that child's start. Unknown while that child is not built.
    fn landing(&self) -> Option<f32> {
        let me = self.along(self.me()?);
        let along = match self.to.cmp(&self.from) {
            std::cmp::Ordering::Greater => self.along(self.find(self.to)?).1 - me.1,
            std::cmp::Ordering::Less => self.along(self.find(self.to)?).0 - me.0,
            std::cmp::Ordering::Equal => 0.0,
        };
        Some(along * self.dir)
    }
}

/// What one step did.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub changed: bool,
    /// A drop landed: the View hears `fromIndex` and `toIndex` on `container`'s `onReorder`.
    pub dropped: Option<Dropped>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub container: String,
    pub handle: u64,
    pub from: usize,
    pub to: usize,
}

#[derive(Default)]
pub struct ReorderModel {
    lift: Option<Lift>,
    offsets: HashMap<String, f32>,
    targets: HashMap<String, f32>,
    last: Option<Duration>,
}

impl ReorderModel {
    pub fn lifted(&self) -> bool {
        self.lift
            .as_ref()
            .is_some_and(|lift| lift.phase == Phase::Lifted)
    }

    /// A lift, drop or return is under way: the host keeps stepping.
    pub fn active(&self) -> bool {
        self.lift.is_some()
    }

    /// The identity of the container whose child is lifted or settling.
    pub fn container(&self) -> Option<&str> {
        self.lift.as_ref().map(|lift| lift.container.as_str())
    }

    pub fn axis(&self) -> Option<ScrollAxis> {
        self.lift.as_ref().map(|lift| lift.axis)
    }

    /// Lift the child at `place` among `container`'s built children, at pointer position
    /// `pointer` (screen, along the axis). Refused while an earlier drop has not settled.
    pub fn lift(
        &mut self,
        frame: &PresentedFrame,
        container: usize,
        place: usize,
        pointer: f32,
        scroll: f32,
    ) -> bool {
        if self.lift.is_some() {
            return false;
        }
        let Some(node) = frame.node(container) else {
            return false;
        };
        let Some(reorder) = node.reorder.as_ref() else {
            return false;
        };
        let Some(built) = built(frame, reorder, scroll, None) else {
            return false;
        };
        let Some(me) = built.get(place).filter(|me| !me.fixed) else {
            return false;
        };
        let dir = if built.len() > 1 && built[built.len() - 1].start < built[0].start {
            -1.0
        } else {
            1.0
        };
        let list = reorder.rows.map(|count| {
            let id = node
                .scroll
                .as_ref()
                .map_or_else(|| node.identity.to_string(), |scroll| scroll.id.clone());
            (id, count)
        });
        let mut lift = Lift {
            container: node.identity.to_string(),
            handle: reorder.handle,
            axis: reorder.axis,
            dir,
            list,
            walls: built
                .iter()
                .filter(|built| built.fixed)
                .map(|built| built.place)
                .collect(),
            lifted: me.identity.clone(),
            room: [me.size; 2],
            from: me.place,
            to: me.place,
            grab: pointer + scroll - me.start,
            pointer,
            scroll,
            phase: Phase::Lifted,
            built: Vec::new(),
        };
        let at = lift.along(me);
        let after = built
            .iter()
            .find(|built| built.place == me.place + 1)
            .map(|next| lift.along(next).0 - at.0);
        let before = me
            .place
            .checked_sub(1)
            .and_then(|previous| built.iter().find(|built| built.place == previous))
            .map(|previous| at.1 - lift.along(previous).1);
        lift.room = [
            after.or(before).unwrap_or(me.size),
            before.or(after).unwrap_or(me.size),
        ];
        lift.built = built;
        self.offsets.clear();
        self.targets.clear();
        self.last = None;
        self.lift = Some(lift);
        true
    }

    /// The pointer moved, or the region scrolled under it.
    pub fn follow(&mut self, pointer: f32, scroll: f32) {
        let Some(lift) = self
            .lift
            .as_mut()
            .filter(|lift| lift.phase == Phase::Lifted)
        else {
            return;
        };
        lift.pointer = pointer;
        lift.scroll = scroll;
        let Some((rest, size)) = lift.me().map(|me| (me.start, me.size)) else {
            return;
        };
        let start = pointer + scroll - lift.grab;
        self.offsets.insert(lift.lifted.clone(), start - rest);
        let centre = start + size / 2.0;
        let others = lift.built.iter().filter(|built| built.place != lift.from);
        // Places before the first built child (rows a list has not built) are all passed.
        let before = others
            .clone()
            .map(|built| built.place)
            .min()
            .map_or(0, |first| first - usize::from(lift.from < first));
        let passed = before
            + others
                .filter(|built| (built.start + built.size / 2.0 - centre) * lift.dir < 0.0)
                .count();
        lift.to = bounded(&lift.walls, lift.from, passed);
        for built in &lift.built {
            if built.identity != lift.lifted {
                self.targets
                    .insert(built.identity.clone(), lift.shift(built));
            }
        }
    }

    /// The pointer let go: the child closes on its new place.
    pub fn release(&mut self) {
        if let Some(lift) = self
            .lift
            .as_mut()
            .filter(|lift| lift.phase == Phase::Lifted)
        {
            lift.phase = Phase::Dropping;
            let landing = lift
                .landing()
                .unwrap_or_else(|| self.offsets.get(&lift.lifted).copied().unwrap_or(0.0));
            self.targets.insert(lift.lifted.clone(), landing);
        }
    }

    /// The gesture was taken away: every child goes back.
    pub fn cancel(&mut self) {
        if let Some(lift) = self
            .lift
            .as_mut()
            .filter(|lift| lift.phase == Phase::Lifted)
        {
            lift.phase = Phase::Returning;
            for target in self.targets.values_mut() {
                *target = 0.0;
            }
            self.targets.insert(lift.lifted.clone(), 0.0);
        }
    }

    /// Move every offset toward its target by the time since the last step; `jump` lands them.
    pub fn step(&mut self, now: Duration, jump: bool) -> Step {
        let mut step = Step::default();
        let Some(lift) = self.lift.as_mut() else {
            self.last = None;
            return step;
        };
        let dt = self
            .last
            .map_or(0.0, |last| now.saturating_sub(last).as_secs_f32());
        self.last = Some(now);
        let approach = if jump { 1.0 } else { 1.0 - (-dt / TAU).exp() };
        let mut settled = true;
        for (item, target) in &self.targets {
            if lift.phase == Phase::Lifted && *item == lift.lifted {
                continue;
            }
            let offset = self.offsets.entry(item.clone()).or_insert(0.0);
            let next = if (*target - *offset).abs() < 0.5 {
                *target
            } else {
                *offset + (*target - *offset) * approach
            };
            if next != *offset {
                *offset = next;
                step.changed = true;
            }
            settled &= next == *target;
        }
        match lift.phase {
            Phase::Dropping if settled => {
                if lift.to == lift.from {
                    self.clear();
                    step.changed = true;
                } else {
                    lift.phase = Phase::Awaiting {
                        until: Some(now + AWAIT),
                    };
                    step.dropped = Some(Dropped {
                        container: lift.container.clone(),
                        handle: lift.handle,
                        from: lift.from,
                        to: lift.to,
                    });
                }
            }
            Phase::Awaiting { until } if until.is_some_and(|until| now >= until) => {
                lift.phase = Phase::Returning;
                for target in self.targets.values_mut() {
                    *target = 0.0;
                }
            }
            Phase::Returning if settled => {
                self.clear();
                step.changed = true;
            }
            _ => {}
        }
        step
    }

    /// A presented frame, laid out with the offsets in `requested`. One whose children differ
    /// from the lifted order took the drop (or changed under the finger), so its layout places
    /// them and the offsets go. A `<List>` reads the rows it built: its lifted row's key at
    /// another place is the new order, and rows new to the window take their offsets at once.
    pub fn accept(&mut self, frame: &PresentedFrame, requested: &HashMap<String, f32>) -> bool {
        let Some(lift) = &self.lift else {
            return false;
        };
        let current = frame
            .index_of(&lift.container)
            .and_then(|index| Some((index, frame.nodes[index].reorder.as_ref()?)));
        if lift.list.is_none() {
            let same = current.is_some_and(|(_, reorder)| {
                reorder.items.len() == lift.built.len()
                    && reorder
                        .items
                        .iter()
                        .zip(&lift.built)
                        .all(|(index, built)| *frame.nodes[*index].identity == *built.identity)
            });
            if same {
                return false;
            }
            self.clear();
            return true;
        }
        // Only the lifted row's key leaving `from` ends a list's lift: rows added or removed
        // elsewhere (more loaded at the end) leave it alone.
        let rows = current.and_then(|(index, reorder)| {
            let scroll = frame.nodes[index]
                .scroll
                .as_ref()
                .map_or(0.0, |scroll| scroll.offset);
            Some((
                reorder.rows?,
                built(frame, reorder, scroll, Some(requested))?,
            ))
        });
        let Some((count, rows)) = rows.filter(|(_, rows)| {
            rows.iter()
                .any(|row| row.identity == lift.lifted && row.place == lift.from)
        }) else {
            self.clear();
            return true;
        };
        let before = (self.offsets.clone(), lift.to);
        let lift = self.lift.as_mut().unwrap();
        if let Some((_, known)) = lift.list.as_mut() {
            *known = count;
        }
        let (low, high) = rows.iter().fold((usize::MAX, 0), |(low, high), row| {
            (low.min(row.place), high.max(row.place))
        });
        lift.walls.retain(|wall| *wall < low || *wall > high);
        lift.walls
            .extend(rows.iter().filter(|row| row.fixed).map(|row| row.place));
        lift.built = rows;
        let built: std::collections::HashSet<&str> =
            lift.built.iter().map(|row| row.identity.as_str()).collect();
        self.offsets
            .retain(|identity, _| built.contains(identity.as_str()));
        self.targets
            .retain(|identity, _| built.contains(identity.as_str()));
        match lift.phase {
            Phase::Lifted => {
                let (pointer, scroll) = (lift.pointer, lift.scroll);
                self.follow(pointer, scroll);
            }
            Phase::Returning => {}
            Phase::Dropping | Phase::Awaiting { .. } => {
                for row in &lift.built {
                    if row.identity != lift.lifted {
                        self.targets.insert(row.identity.clone(), lift.shift(row));
                    }
                }
                if let Some(landing) = lift.landing() {
                    self.targets.insert(lift.lifted.clone(), landing);
                }
            }
        }
        for (identity, target) in &self.targets {
            self.offsets.entry(identity.clone()).or_insert(*target);
        }
        let to = self.lift.as_ref().map_or(0, |lift| lift.to);
        before != (self.offsets.clone(), to)
    }

    fn clear(&mut self) {
        self.lift = None;
        self.offsets.clear();
        self.targets.clear();
        self.last = None;
    }

    /// Offsets for the next frame, keyed as composition reads them.
    pub fn snapshot_into(&self, offsets: &mut HashMap<String, f32>) {
        for (identity, offset) in &self.offsets {
            if *offset != 0.0 {
                offsets.insert(ReorderSnapshot::key(identity), *offset);
            }
        }
        let Some(lift) = self.lift.as_ref() else {
            return;
        };
        if matches!(lift.phase, Phase::Lifted | Phase::Dropping) {
            offsets.insert(ReorderSnapshot::lift_key(&lift.lifted), 1.0);
        }
    }

    /// The `<List>` and row a lift keeps built wherever the list scrolls.
    pub fn pinned(&self) -> Option<(&str, usize)> {
        let lift = self.lift.as_ref()?;
        lift.list
            .as_ref()
            .map(|(list, _)| (list.as_str(), lift.from))
    }

    /// The child's offset along the axis, for tests and automation.
    pub fn offset(&self, identity: &str) -> f32 {
        self.offsets.get(identity).copied().unwrap_or(0.0)
    }

    /// The place the lifted child would drop at now.
    pub fn target(&self) -> Option<usize> {
        self.lift.as_ref().map(|lift| lift.to)
    }

    pub fn pointer(&self) -> Option<f32> {
        self.lift.as_ref().map(|lift| lift.pointer)
    }

    pub fn scroll(&self) -> Option<f32> {
        self.lift.as_ref().map(|lift| lift.scroll)
    }

    /// How fast a pointer held in `viewport`'s edge band scrolls it, px/s in content
    /// coordinates: negative near its start, positive near its end.
    pub fn edge_speed(&self, viewport: (f32, f32)) -> f32 {
        let Some(lift) = self
            .lift
            .as_ref()
            .filter(|lift| lift.phase == Phase::Lifted)
        else {
            return 0.0;
        };
        let (low, high) = viewport;
        let band = EDGE.min((high - low) / 4.0).max(1.0);
        let depth = if lift.pointer < low + band {
            -((low + band - lift.pointer) / band).min(1.0)
        } else if lift.pointer > high - band {
            ((lift.pointer - (high - band)) / band).min(1.0)
        } else {
            0.0
        };
        depth * depth.abs() * EDGE_SPEED
    }
}

/// Each built child at rest along the axis, in content coordinates: its laid-out start less
/// the offset `requested` moved it by. A `<List>` row's place is its row index.
fn built(
    frame: &PresentedFrame,
    reorder: &ReorderSnapshot,
    scroll: f32,
    requested: Option<&HashMap<String, f32>>,
) -> Option<Vec<Built>> {
    let axis = reorder.axis.index();
    let built = reorder
        .items
        .iter()
        .enumerate()
        .map(|(at, index)| {
            let node = frame.node(*index)?;
            let place = match reorder.rows {
                Some(_) => node.list_row? as usize,
                None => at,
            };
            let moved = requested
                .and_then(|offsets| offsets.get(&ReorderSnapshot::key(&node.identity)))
                .copied()
                .unwrap_or(0.0);
            Some(Built {
                identity: node.identity.to_string(),
                place,
                start: node.bounds[axis] + scroll - moved,
                size: node.bounds[axis + 2],
                fixed: node.reorder_fixed,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (!built.is_empty()).then_some(built)
}

/// Place `to` for a child moving from `from`, kept between the `reorderFixed` children around
/// it: just after the wall before it, just before the wall after it.
pub(crate) fn bounded(walls: &std::collections::BTreeSet<usize>, from: usize, to: usize) -> usize {
    let low = walls.range(..from).next_back().map_or(0, |wall| wall + 1);
    let high = walls
        .range(from + 1..)
        .next()
        .map_or(usize::MAX, |wall| wall - 1);
    to.clamp(low, high.max(low))
}
