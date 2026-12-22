//! A selection end held near a scroll's edge scrolls it, faster the closer it is, and the end
//! follows the text that scrolls under it. The host steps it each refresh while it moves.
use super::*;

/// The band inside a scroll's edge that scrolls it, logical px, and its fastest speed in px/s.
const EDGE: f32 = 40.0;
const EDGE_SPEED: f32 = 1200.0;

/// Which end is held, and by what.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum End {
    /// A mouse drag that began in this text; it moves the focus.
    Mouse(String),
    /// A touch handle on the anchor (0) or focus (1) end.
    Handle(u8),
}

#[derive(Clone, Debug)]
pub(super) struct SelectDrag {
    end: End,
    /// Where the end is held, logical.
    point: [f32; 2],
}

/// How fast a point at `at` scrolls a viewport spanning `low..high`: negative toward its
/// start, positive toward its end, rising with the square of how deep into the edge band it
/// is; a point past the edge scrolls at full speed.
fn edge_speed(at: f32, low: f32, high: f32) -> f32 {
    let band = EDGE.min((high - low) / 4.0).max(1.0);
    let depth = if at < low + band {
        -((low + band - at) / band).min(1.0)
    } else if at > high - band {
        ((at - (high - band)) / band).min(1.0)
    } else {
        0.0
    };
    depth * depth.abs() * EDGE_SPEED
}

impl ViewInteraction {
    /// A held end moved to `point`: where it selects. Past the edge of a scroll around its
    /// text that can still move, that is inside the scroll, which the steps then scroll; once
    /// it cannot, the selection goes on past it.
    pub(super) fn select_drag_moved(&mut self, end: End, point: [f32; 2]) -> [f32; 2] {
        let held = self
            .frame
            .clone()
            .and_then(|frame| {
                let home = self.home(&frame, &end)?;
                self.edge_target(&frame, home, point)
            })
            .map_or(point, |(_, _, viewport)| inside(point, viewport));
        self.select_scroll = Some(SelectDrag { end, point });
        held
    }

    /// A touch selection handle on the anchor (0) or focus (1) end moved to a logical point:
    /// where the end goes. Near a scroll's edge it scrolls it.
    pub fn text_handle_moved(&mut self, which: u8, point: [f32; 2]) -> [f32; 2] {
        self.select_drag_moved(End::Handle(which.min(1)), point)
    }

    fn home(&self, frame: &PresentedFrame, end: &End) -> Option<usize> {
        match end {
            End::Mouse(identity) => frame.index_of(identity),
            End::Handle(which) => selection_end(frame, *which),
        }
    }

    /// The handle was let go.
    pub fn text_handle_released(&mut self) {
        if matches!(
            self.select_scroll,
            Some(SelectDrag {
                end: End::Handle(_),
                ..
            })
        ) {
            self.select_scroll = None;
        }
    }

    /// A held selection end may be scrolling its scroll, for the host to step.
    pub fn selection_scrolling(&self) -> bool {
        self.select_scroll.is_some()
    }

    /// Scroll the scroll the held end is at the edge of by the time since the last step, and
    /// move the end to the text now under it. False once there is nothing to scroll.
    pub fn selection_scroll_step(&mut self, now: std::time::Duration) -> (Vec<Effect>, bool) {
        let mut effects = Vec::new();
        if matches!(
            &self.select_scroll,
            Some(SelectDrag {
                end: End::Mouse(_),
                ..
            })
        ) && !(self.gesture.selecting && self.gesture.touching)
        {
            self.select_scroll = None;
        }
        let target = self.select_scroll.clone().and_then(|drag| {
            let frame = self.frame.clone()?;
            let home = self.home(&frame, &drag.end)?;
            self.edge_target(&frame, home, drag.point)
                .map(|target| (drag, target))
        });
        let Some((drag, (region, velocity, viewport))) = target else {
            self.select_clock = None;
            return (effects, false);
        };
        let dt = self
            .select_clock
            .map_or(0.0, |last| now.saturating_sub(last).as_secs_f32().min(0.05));
        self.select_clock = Some(now);
        let offset = self.scroll.offset(&region);
        if dt > 0.0
            && self
                .scroll
                .scroll_to_by_reader(&region, offset + velocity * dt)
        {
            effects.push(Effect::Redraw);
            // An end held past the scroll still selects inside it while it scrolls.
            let point = inside(drag.point, viewport);
            let which = match drag.end {
                End::Mouse(_) => 1,
                End::Handle(which) => which,
            };
            self.dispatches.push(Dispatch::ExtendTextSelection {
                which,
                point,
                offset: self.scroll.offset(&region),
                region,
            });
            effects.push(Effect::Dispatch);
        }
        (effects, true)
    }

    /// The innermost scroll around node `home` that a point held at its edge can move, its
    /// offset's velocity, and its visible box.
    fn edge_target(
        &self,
        frame: &PresentedFrame,
        home: usize,
        point: [f32; 2],
    ) -> Option<(String, f32, [f32; 4])> {
        let mut region = frame.node(home)?.scroll_parent.clone();
        for _ in 0..64 {
            let id = region?;
            let node = frame
                .nodes
                .iter()
                .find(|node| node.scroll.as_ref().is_some_and(|s| s.id == id))?;
            let scroll = node.scroll.as_ref()?;
            let axis = scroll.axis.index();
            let bounds = node.visible_bounds;
            let speed = edge_speed(point[axis], bounds[axis], bounds[axis] + bounds[axis + 2]);
            let sign = if scroll.axis == ScrollAxis::Horizontal && self.scroll.rtl(&id) {
                -1.0
            } else {
                1.0
            };
            let velocity = sign * speed;
            let offset = self.scroll.offset(&id);
            if (velocity < 0.0 && offset > 0.001)
                || (velocity > 0.0 && offset < self.scroll.max_offset(&id) - 0.001)
            {
                return Some((id, velocity, bounds));
            }
            region = scroll.parent.clone();
        }
        None
    }
}

/// `point` moved half a pixel inside `bounds`.
fn inside(point: [f32; 2], [left, top, width, height]: [f32; 4]) -> [f32; 2] {
    [
        point[0].clamp(left + 0.5, (left + width - 0.5).max(left + 0.5)),
        point[1].clamp(top + 0.5, (top + height - 0.5).max(top + 0.5)),
    ]
}

/// The text holding a selection's anchor (0) or focus (1) end on a frame: the first or last
/// covered text, by the direction the covered ranges run.
fn selection_end(frame: &PresentedFrame, which: u8) -> Option<usize> {
    let mut covered = frame
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.input.is_none() && node.selection_range.is_some())
        .map(|(index, _)| index);
    let first = covered.next()?;
    let last = covered.next_back().unwrap_or(first);
    let [start, end] = frame.nodes[first].selection_range?;
    let forward = first == last || start <= end;
    Some(if (which == 0) == forward { first } else { last })
}

#[cfg(test)]
mod tests {
    use super::edge_speed;

    #[test]
    fn the_edge_speed_rises_with_closeness_and_tops_out_past_the_edge() {
        assert_eq!(edge_speed(200.0, 0.0, 400.0), 0.0);
        let shallow = edge_speed(370.0, 0.0, 400.0);
        let deep = edge_speed(395.0, 0.0, 400.0);
        assert!(0.0 < shallow && shallow < deep, "{shallow} {deep}");
        assert_eq!(edge_speed(450.0, 0.0, 400.0), super::EDGE_SPEED);
        assert!(edge_speed(5.0, 0.0, 400.0) < 0.0);
        assert_eq!(edge_speed(-30.0, 0.0, 400.0), -super::EDGE_SPEED);
    }
}
