//! `onReorder` input: a long press (touch) or a moved `reorderHandle` (any pointer) lifts a
//! child; arrows on a focused handle and the reader's move actions move it one place.
use super::*;
use crate::interaction::reorder::Step;

/// How long a key or assistive move waits for the commit it asked for.
const REORDER_WAIT: std::time::Duration = std::time::Duration::from_millis(400);

/// A press inside a child of an `onReorder` container.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ReorderPress {
    pub container: usize,
    pub place: usize,
    /// On the child's `reorderHandle`: moving lifts it at once.
    pub handle: bool,
}

/// The container and place of the reorder child holding node `index`.
pub(crate) fn place_of(frame: &PresentedFrame, index: usize) -> Option<(usize, usize)> {
    let node = frame.node(index)?;
    let holds = |container: usize| {
        frame.nodes[container]
            .reorder
            .as_ref()?
            .items
            .iter()
            .position(|item| *item == index || frame::descends(node, &frame.nodes[*item]))
    };
    let container = frame.enclosing(index, |candidate| holds(candidate).is_some())?;
    Some((container, holds(container)?))
}

/// The child at `place` among `container`'s built children: its place among all of them (a
/// `<List>` row's index) and how many there are.
pub(crate) fn place_in(
    frame: &PresentedFrame,
    container: usize,
    place: usize,
) -> Option<(usize, usize)> {
    let reorder = frame.node(container)?.reorder.as_ref()?;
    match reorder.rows {
        Some(count) => {
            let row = frame.node(*reorder.items.get(place)?)?.list_row? as usize;
            Some((row, count))
        }
        None => (place < reorder.items.len()).then_some((place, reorder.items.len())),
    }
}

/// The handle whose child moves: the node itself, inside a reorder child that is not fixed.
pub(crate) fn handle_place(frame: &PresentedFrame, index: usize) -> Option<(usize, usize)> {
    frame
        .node(index)
        .filter(|node| node.reorder_handle && !node.inert)
        .and_then(|_| place_of(frame, index))
        .filter(|(container, place)| !fixed_at(frame, *container, *place))
}

fn fixed_at(frame: &PresentedFrame, container: usize, place: usize) -> bool {
    frame.nodes[container]
        .reorder
        .as_ref()
        .and_then(|reorder| reorder.items.get(place))
        .is_some_and(|item| frame.nodes[*item].reorder_fixed)
}

/// The places of `container`'s built `reorderFixed` children, and whether the child at place
/// `at` is built: a `<List>` knows only the rows near the screen.
fn walls(
    frame: &PresentedFrame,
    container: usize,
) -> (std::collections::BTreeSet<usize>, Vec<usize>) {
    let mut walls = std::collections::BTreeSet::new();
    let mut built = Vec::new();
    if let Some(reorder) = frame.nodes[container].reorder.as_ref() {
        for (at, item) in reorder.items.iter().enumerate() {
            let node = &frame.nodes[*item];
            let place = match reorder.rows {
                Some(_) => node.list_row.map_or(usize::MAX, |row| row as usize),
                None => at,
            };
            built.push(place);
            if node.reorder_fixed {
                walls.insert(place);
            }
        }
    }
    (walls, built)
}

/// A key or assistive move: resolved against a `<List>` row not yet built, then sent, then
/// followed until a frame shows its grip at its new place.
pub(super) struct Moving {
    container: String,
    grip: String,
    from: usize,
    to: usize,
    /// A `<List>`'s id: row `to` stays built until the move is shown.
    list: Option<String>,
    /// The commit the move was sent at; `None` while row `to` is still to be built and checked.
    sent: Option<CommitTicket>,
    reader: bool,
    at: std::time::Instant,
}

impl ViewInteraction {
    pub(super) fn reorder_press(frame: &PresentedFrame, point: [f32; 2]) -> Option<ReorderPress> {
        let (top, _) = frame
            .reachable(point)
            .find(|(_, node)| frame::contains(node, point, false))?;
        let (container, place) = place_of(frame, top)?;
        let item = frame.nodes[container].reorder.as_ref()?.items[place];
        if frame.nodes[item].reorder_fixed {
            return None;
        }
        let handle = std::iter::successors(Some(top), |at| {
            frame.enclosing(*at, |candidate| candidate >= item)
        })
        .take_while(|at| *at >= item)
        .any(|at| frame.nodes[at].reorder_handle);
        Some(ReorderPress {
            container,
            place,
            handle,
        })
    }

    /// The region that scrolls when the lifted child nears its edge, with the sign that turns
    /// its offset into content coordinates (an RTL horizontal offset grows leftward).
    fn reorder_region(&self, frame: &PresentedFrame, container: usize) -> Option<(String, f32)> {
        let node = frame.node(container)?;
        let axis = node.reorder.as_ref()?.axis;
        let own = node
            .scroll
            .as_ref()
            .filter(|scroll| scroll.axis == axis)
            .map(|scroll| scroll.id.as_str());
        let region = self
            .scroll
            .target_for_axis(own.or(node.scroll_parent.as_deref()), axis)?;
        let sign = if axis == ScrollAxis::Horizontal && self.scroll.rtl(&region) {
            -1.0
        } else {
            1.0
        };
        Some((region, sign))
    }

    fn reorder_scroll(&self) -> f32 {
        let Some(frame) = self.frame.as_ref() else {
            return 0.0;
        };
        self.reorder_lifted_container(frame)
            .and_then(|container| self.reorder_region(frame, container))
            .map_or(0.0, |(region, sign)| sign * self.scroll.offset(&region))
    }

    fn reorder_lifted_container(&self, frame: &PresentedFrame) -> Option<usize> {
        frame.index_of(self.reorder.container()?)
    }

    /// The long-press timer fired on a reorder child: it lifts, unless what the finger holds
    /// takes a long press itself (a menu, an editor, a repeating button, selectable text, a
    /// hint); such a child lifts by its grip.
    pub(super) fn reorder_long_press(&mut self, frame: &PresentedFrame) -> Option<Vec<Effect>> {
        let press = self.gesture.reorder?;
        if !self.gesture.touching
            || self.gesture.moved
            || self.gesture.dragging
            || self.gesture.selecting
            || self.pointers.len() > 1
        {
            return None;
        }
        let item = *frame
            .node(press.container)?
            .reorder
            .as_ref()?
            .items
            .get(press.place)?;
        let within =
            |node: usize| node == item || frame::descends(&frame.nodes[node], &frame.nodes[item]);
        let pressed_own = self
            .gesture
            .pressed
            .and_then(|node| frame.node(node))
            .is_some_and(|node| frame::editable(node) || node.repeat);
        if self.gesture.context.is_some_and(within)
            || self.gesture.selectable.is_some_and(within)
            || self.gesture.hint.is_some_and(within)
            || pressed_own
        {
            return None;
        }
        let point = self.logical(self.gesture.down[0], self.gesture.down[1]);
        let effects = self.reorder_lift(point);
        (!effects.is_empty()).then_some(effects)
    }

    /// Lift the pressed child under a pointer at logical `point`.
    pub(super) fn reorder_lift(&mut self, point: [f32; 2]) -> Vec<Effect> {
        let (Some(frame), Some(press)) = (self.frame.clone(), self.gesture.reorder) else {
            return Vec::new();
        };
        let Some(axis) = frame
            .node(press.container)
            .and_then(|node| node.reorder.as_ref())
            .map(|reorder| reorder.axis)
        else {
            return Vec::new();
        };
        let scroll = self
            .reorder_region(&frame, press.container)
            .map_or(0.0, |(region, sign)| sign * self.scroll.offset(&region));
        // Held where the pointer went down, so the child keeps its place under it.
        let down = self.logical(self.gesture.down[0], self.gesture.down[1]);
        if !self.reorder.lift(
            &frame,
            press.container,
            press.place,
            down[axis.index()],
            scroll,
        ) {
            return Vec::new();
        }
        self.reorder.follow(point[axis.index()], scroll);
        self.gesture.long_pressed = true;
        let mut effects = self.cancel_press();
        effects.extend([
            Effect::StopFling,
            Effect::Claim { exclusive: true },
            Effect::Haptic {
                pulse: crate::interaction::view::HapticKind::Selection,
            },
            Effect::Redraw,
        ]);
        effects
    }

    /// The lifted child follows a pointer at logical `point`.
    pub(super) fn reorder_follow(&mut self, point: [f32; 2]) -> Vec<Effect> {
        let Some(axis) = self.reorder.axis() else {
            return Vec::new();
        };
        let scroll = self.reorder_scroll();
        self.reorder.follow(point[axis.index()], scroll);
        vec![Effect::Redraw]
    }

    /// One host step of a lift, drop or return: the edge scroll moves, offsets ease, and a
    /// landed drop reaches the View. False once nothing is left to step.
    pub fn reorder_step(&mut self, now: std::time::Duration, jump: bool) -> (Vec<Effect>, bool) {
        let mut effects = Vec::new();
        let Some(frame) = self.frame.clone() else {
            return (effects, false);
        };
        if self.reorder.lifted()
            && let Some(container) = self.reorder_lifted_container(&frame)
            && let Some((region, sign)) = self.reorder_region(&frame, container)
            && let Some(viewport) = frame
                .nodes
                .iter()
                .find(|node| node.scroll.as_ref().is_some_and(|s| s.id == region))
                .map(|node| {
                    let axis = self.reorder.axis().unwrap_or(ScrollAxis::Vertical).index();
                    let bounds = node.visible_bounds;
                    (bounds[axis], bounds[axis] + bounds[axis + 2])
                })
        {
            let speed = self.reorder.edge_speed(viewport);
            let dt = self
                .reorder_clock
                .map_or(0.0, |last| now.saturating_sub(last).as_secs_f32().min(0.05));
            if speed != 0.0 && dt > 0.0 {
                let offset = self.scroll.offset(&region);
                if self
                    .scroll
                    .scroll_to_by_reader(&region, offset + sign * speed * dt)
                {
                    let pointer = self.reorder.pointer().unwrap_or_default();
                    let scroll = sign * self.scroll.offset(&region);
                    self.reorder.follow(pointer, scroll);
                    effects.push(Effect::Redraw);
                }
            }
        }
        self.reorder_clock = Some(now);
        let Step { changed, dropped } = self.reorder.step(now, jump);
        if changed && !effects.contains(&Effect::Redraw) {
            effects.push(Effect::Redraw);
        }
        if let Some(dropped) = dropped {
            // A View rendered since the lift renumbered its handlers.
            let handle = frame
                .index_of(&dropped.container)
                .and_then(|index| frame.nodes[index].reorder.as_ref())
                .map_or(dropped.handle, |reorder| reorder.handle);
            self.reorder_dispatch(&frame, &dropped.container, handle, dropped.from, dropped.to);
            effects.push(Effect::Dispatch);
        }
        let active = self.reorder.active();
        if !active {
            self.reorder_clock = None;
        }
        (effects, active)
    }

    /// A lift, drop or return is under way, for the host to step.
    pub fn reordering(&self) -> bool {
        self.reorder.active()
    }

    /// The place the lifted child would drop at now.
    pub fn reorder_target(&self) -> Option<usize> {
        self.reorder.target()
    }

    fn reorder_dispatch(
        &mut self,
        frame: &PresentedFrame,
        container: &str,
        handle: u64,
        from: usize,
        to: usize,
    ) {
        // A `<List>`'s drop counts on the row it moves still standing at `from`.
        let order = frame
            .index_of(container)
            .and_then(|index| frame.node(index)?.reorder.as_ref())
            .map(|reorder| {
                reorder
                    .items
                    .iter()
                    .map(|item| &frame.nodes[*item])
                    .filter(|node| {
                        reorder.rows.is_none()
                            || node.list_row.map(|row| row as usize) == Some(from)
                    })
                    .map(|node| node.identity.to_string())
                    .collect()
            })
            .unwrap_or_default();
        self.dispatches.push(Dispatch::Reorder {
            commit: frame.commit,
            handle,
            identity: container.to_owned(),
            order,
            payload: serde_json::json!({ "fromIndex": from, "toIndex": to }).to_string(),
        });
    }

    /// Move the child whose handle is node `index` to place `to` (keys, assistive input). A
    /// `<List>` row not yet built is built first, to see whether it is a wall.
    pub(super) fn reorder_move(
        &mut self,
        index: usize,
        to: Place,
        reader: bool,
    ) -> Option<Vec<Effect>> {
        let frame = self.frame.clone()?;
        let (container, place) = handle_place(&frame, index)?;
        let reorder = frame.nodes[container].reorder.as_ref()?;
        let (from, count) = place_in(&frame, container, place)?;
        let last = count.checked_sub(1)?;
        let to = match to {
            // At an end the key is still the handle's: it moves nothing.
            Place::By(step) => match from.checked_add_signed(step).filter(|to| *to <= last) {
                Some(to) => to,
                None => return Some(Vec::new()),
            },
            Place::First => 0,
            Place::Last => last,
        };
        // A move waits for the commit it causes, so the next reads the new order; a handler that
        // refuses and renders nothing must not hold the keys, so the wait ends after a while.
        let waiting =
            self.reorder_sent
                .is_some_and(|(commit, at)| commit == frame.commit && at.elapsed() < REORDER_WAIT)
                || self.reorder_moving.as_ref().is_some_and(|moving| {
                    moving.sent.is_none() && moving.at.elapsed() < REORDER_WAIT
                });
        let (walls, built) = walls(&frame, container);
        let to = crate::interaction::reorder::bounded(&walls, from, to);
        if to == from || self.reorder.active() || waiting {
            return Some(Vec::new());
        }
        let list = reorder
            .rows
            .and_then(|_| frame.nodes[container].scroll.as_ref())
            .map(|scroll| scroll.id.clone());
        self.reorder_moving = Some(Moving {
            container: frame.nodes[container].identity.to_string(),
            grip: frame.nodes[index].identity.to_string(),
            from,
            to,
            list: list.clone(),
            sent: None,
            reader,
            at: std::time::Instant::now(),
        });
        if list.is_some() && !built.contains(&to) {
            return Some(vec![Effect::Redraw]);
        }
        Some(self.reorder_send(&frame))
    }

    /// Send the move under way from `frame`.
    fn reorder_send(&mut self, frame: &PresentedFrame) -> Vec<Effect> {
        let Some(moving) = self.reorder_moving.as_mut() else {
            return Vec::new();
        };
        let Some(container) = frame.index_of(&moving.container) else {
            self.reorder_moving = None;
            return Vec::new();
        };
        let Some(handle) = frame.nodes[container].reorder.as_ref().map(|r| r.handle) else {
            self.reorder_moving = None;
            return Vec::new();
        };
        moving.sent = Some(frame.commit);
        moving.at = std::time::Instant::now();
        let (from, to, identity) = (moving.from, moving.to, moving.container.clone());
        self.reorder_sent = Some((frame.commit, std::time::Instant::now()));
        self.reorder_dispatch(frame, &identity, handle, from, to);
        vec![Effect::Dispatch]
    }

    /// The `<List>` rows kept built outside their windows: a lifted row, the place a key moves a
    /// row to, and the row with the focus.
    pub fn pinned_rows(&self) -> HashMap<String, Vec<usize>> {
        let mut pinned: HashMap<String, Vec<usize>> = HashMap::new();
        let mut pin = |list: &str, row| pinned.entry(list.to_owned()).or_default().push(row);
        if let Some((list, row)) = self.reorder.pinned() {
            pin(list, row);
        }
        if let Some(moving) = &self.reorder_moving
            && let Some(list) = &moving.list
        {
            pin(list, moving.to);
        }
        if let Some(frame) = &self.frame {
            let editing = |node: &NodeSnapshot| {
                (node.input.as_ref()).is_some_and(|input| input.edit_token.is_some())
            };
            let focused = [
                self.keyboard_focus,
                frame.nodes.iter().position(|node| editing(node)),
            ];
            for mut at in focused.into_iter().flatten() {
                if at >= frame.nodes.len() {
                    continue;
                }
                // The row it is in, and the row that one's list is in.
                loop {
                    if let Some(row) = frame.nodes[at].list_row
                        && let Some(list) = frame.enclosing(at, |i| frame.nodes[i].scroll.is_some())
                        && let Some(scroll) = &frame.nodes[list].scroll
                    {
                        pin(&scroll.id, row as usize);
                    }
                    let Some(outer) = frame.enclosing(at, |i| frame.nodes[i].list_row.is_some())
                    else {
                        break;
                    };
                    at = outer;
                }
            }
        }
        pinned
    }

    /// A presented frame and a key or assistive move under way: a `<List>` row now built is
    /// checked and the move sent, or past the wall it is; once the new order shows, its grip is
    /// scrolled into view and keeps focus.
    pub(super) fn reorder_moved(&mut self, next: &PresentedFrame) -> Vec<Effect> {
        let Some(moving) = self.reorder_moving.as_mut() else {
            return Vec::new();
        };
        if moving.at.elapsed() > crate::interaction::reorder::AWAIT {
            self.reorder_moving = None;
            return Vec::new();
        }
        let Some(container) = next.index_of(&moving.container) else {
            return Vec::new();
        };
        let Some(sent) = moving.sent else {
            let (walls, built) = walls(next, container);
            if !built.contains(&moving.to) {
                return Vec::new();
            }
            let to = crate::interaction::reorder::bounded(&walls, moving.from, moving.to);
            if to == moving.from {
                self.reorder_moving = None;
                return Vec::new();
            }
            if to != moving.to {
                // Short of a wall: build the row before it, then look again.
                moving.to = to;
                return if built.contains(&to) {
                    self.reorder_send(next)
                } else {
                    vec![Effect::Redraw]
                };
            }
            return self.reorder_send(next);
        };
        if sent == next.commit {
            return Vec::new();
        }
        let Some(grip) = next.index_of(&moving.grip) else {
            return Vec::new();
        };
        let reader = moving.reader;
        self.reorder_moving = None;
        let mut effects = Vec::new();
        let row = next.nodes[container]
            .reorder
            .as_ref()
            .and_then(|reorder| {
                reorder.items.iter().copied().find(|item| {
                    *item == grip || frame::descends(&next.nodes[grip], &next.nodes[*item])
                })
            })
            .unwrap_or(grip);
        if self.scroll.reveal(next, &next.nodes[row]) {
            effects.push(Effect::Redraw);
        }
        if reader {
            if let Some(id) = self.ids.id(grip) {
                self.accessibility_focus = Some(id);
                effects.push(Effect::Accessibility(AccessibilityEffect::Focused { id }));
            }
        } else {
            self.keyboard_focus = Some(grip);
            effects.push(Effect::FocusRing {
                node: grip,
                visible: self.focus_visible,
            });
        }
        effects
    }

    /// An arrow, Home or End on a focused handle: its child's new place, along the axis the
    /// children run on screen.
    pub(super) fn reorder_key(&mut self, index: usize, key: Key) -> Option<Vec<Effect>> {
        let frame = self.frame.clone()?;
        let (container, _) = handle_place(&frame, index)?;
        let reorder = frame.nodes[container].reorder.as_ref()?;
        let axis = reorder.axis.index();
        let starts: Vec<f32> = reorder
            .items
            .iter()
            .map(|item| frame.nodes[*item].bounds[axis])
            .collect();
        let backward = starts.len() > 1 && starts[starts.len() - 1] < starts[0];
        // Home and End go to the ends on screen, as the arrows do.
        let (first, last) = if backward {
            (Place::Last, Place::First)
        } else {
            (Place::First, Place::Last)
        };
        let screen = match (reorder.axis, key) {
            (ScrollAxis::Vertical, Key::Up) | (ScrollAxis::Horizontal, Key::Left) => -1,
            (ScrollAxis::Vertical, Key::Down) | (ScrollAxis::Horizontal, Key::Right) => 1,
            (_, Key::Home) => return self.reorder_move(index, first, false),
            (_, Key::End) => return self.reorder_move(index, last, false),
            _ => return None,
        };
        self.reorder_move(
            index,
            Place::By(if backward { -screen } else { screen }),
            false,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Place {
    By(isize),
    First,
    Last,
}
