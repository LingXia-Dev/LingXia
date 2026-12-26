//! How a float comes in over its ground, decided apart from the windows. Times count from its
//! opening.

use std::time::Duration;

/// The panel waits for its page no longer than this, then comes in with a spinner.
const WAIT_LIMIT: Duration = Duration::from_secs(1);
const MOVE_DURATION: Duration = Duration::from_millis(200);

/// A float on its way in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entrance {
    /// When the panel started to come in.
    came_in: Option<Duration>,
    /// The page has drawn.
    drawn: bool,
    /// Another step follows by itself.
    moves: bool,
    /// The panel lies where it belongs, as a whole.
    in_place: bool,
}

/// What a step shows, as shares of the movement that are still to come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub(super) dim: f32,
    /// `None` while the panel waits for its page.
    pub(super) panel: Option<f32>,
    /// The panel came in without its page.
    pub(super) spins: bool,
}

/// What a float finds at a step.
#[derive(Clone, Copy, Debug)]
pub(super) struct Now {
    pub(super) time: Duration,
    /// The page has something to show.
    pub(super) drawn: bool,
    /// The host has an area to lay the panel out in; a minimized one has none.
    pub(super) laid_out: bool,
    pub(super) animated: bool,
}

impl Entrance {
    pub(super) const fn new() -> Self {
        Self {
            came_in: None,
            drawn: false,
            moves: true,
            in_place: false,
        }
    }

    pub(super) fn moves(&self) -> bool {
        self.moves
    }

    pub(super) fn waits_for_page(&self) -> bool {
        self.came_in.is_none()
    }

    pub(super) fn has_drawn(&self) -> bool {
        self.drawn
    }

    /// Whether a layout pass has to take the next step: the movement ended while the host had no
    /// area, and the panel still has the shape of an earlier step.
    pub(super) fn needs_layout(&self) -> bool {
        !self.moves && !self.in_place
    }

    pub(super) fn step(&mut self, now: Now) -> Step {
        self.drawn |= now.drawn;
        if self.came_in.is_none() && (self.drawn || now.time >= WAIT_LIMIT) {
            self.came_in = Some(now.time);
        }
        let left = |since: Duration| {
            if !now.animated {
                return 0.0;
            }
            let gone = now.time.saturating_sub(since).as_secs_f32() / MOVE_DURATION.as_secs_f32();
            (1.0 - gone).clamp(0.0, 1.0).powi(3)
        };
        let (dim, panel) = (left(Duration::ZERO), self.came_in.map(left));
        self.in_place = panel == Some(0.0) && now.laid_out;
        let spins = panel.is_some() && !self.drawn;
        self.moves = dim > 0.0 || panel != Some(0.0) || spins;
        Step { dim, panel, spins }
    }
}

/// A rectangle as `[left, top, right, bottom]`.
type Edges = [i32; 4];

/// Where a panel comes in from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// From beyond the edge of its area that it belongs to, so far to the right and down.
    Beside(i32, i32),
    /// In the middle, out of nothing.
    Fade,
}

impl Way {
    /// `position` as a surface's: 1 bottom, 2 left, 3 right, 4 top, else the middle.
    pub(super) fn new(position: u8, panel: Edges, area: Edges) -> Self {
        match position {
            1 => Self::Beside(0, area[3] - panel[1]),
            2 => Self::Beside(area[0] - panel[2], 0),
            3 => Self::Beside(area[2] - panel[0], 0),
            4 => Self::Beside(0, area[1] - panel[3]),
            _ => Self::Fade,
        }
    }

    /// How far beside its place the panel lies while `left` of its way is still to come.
    pub(super) fn offset(self, left: f32) -> (i32, i32) {
        let part = |way: i32| (way as f32 * left).round() as i32;
        match self {
            Self::Beside(x, y) => (part(x), part(y)),
            Self::Fade => (0, 0),
        }
    }
}

/// The part of `panel` that lies in `area`, counted from the panel's own corner.
pub(super) fn seen(panel: Edges, area: Edges) -> Edges {
    let [left, top] = [panel[0], panel[1]];
    [
        area[0].max(left) - left,
        area[1].max(top) - top,
        area[2].min(panel[2]) - left,
        area[3].min(panel[3]) - top,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_comes_from_the_edge_it_lies_at() {
        let area = [100, 50, 1100, 650];
        let whole = |position, panel| Way::new(position, panel, area).offset(1.0);
        assert_eq!(whole(2, [100, 50, 400, 650]), (-300, 0));
        assert_eq!(whole(3, [780, 70, 1080, 630]), (320, 0));
        assert_eq!(whole(1, [100, 400, 1100, 650]), (0, 250));
        assert_eq!(whole(4, [100, 50, 1100, 250]), (0, -200));
        let middle = Way::new(0, [450, 250, 750, 450], area);
        assert_eq!((middle, middle.offset(1.0)), (Way::Fade, (0, 0)));
        let half_way = Way::new(2, [100, 50, 400, 650], area).offset(0.5);
        assert_eq!(half_way, (-150, 0));
    }

    #[test]
    fn a_panel_on_its_way_is_not_seen_beside_its_area() {
        let area = [100, 50, 1100, 650];
        assert_eq!(seen([-50, 50, 250, 650], area), [150, 0, 300, 600]);
        assert_eq!(seen([1000, 70, 1300, 630], area), [0, 0, 100, 560]);
        assert_eq!(seen([100, 600, 1100, 850], area), [0, 0, 1000, 50]);
        assert_eq!(seen([200, 100, 500, 300], area), [0, 0, 300, 200]);
    }

    fn at(ms: u64) -> Now {
        Now {
            time: Duration::from_millis(ms),
            drawn: true,
            laid_out: true,
            animated: true,
        }
    }

    fn undrawn(ms: u64) -> Now {
        Now {
            drawn: false,
            ..at(ms)
        }
    }

    fn minimized(ms: u64) -> Now {
        Now {
            laid_out: false,
            ..at(ms)
        }
    }

    #[test]
    fn a_drawn_panel_slides_in_with_the_ground_and_stops() {
        let mut entrance = Entrance::new();
        let first = entrance.step(at(0));
        assert_eq!((first.dim, first.panel), (1.0, Some(1.0)));
        assert!(entrance.step(at(100)).panel.unwrap() < 0.5);
        assert!(entrance.moves());
        let last = entrance.step(at(200));
        assert_eq!((last.dim, last.panel), (0.0, Some(0.0)));
        assert!(!entrance.moves() && !entrance.needs_layout());
    }

    #[test]
    fn a_slow_page_keeps_the_panel_out_until_it_draws_or_a_second_has_passed() {
        let mut entrance = Entrance::new();
        let waiting = entrance.step(undrawn(600));
        assert_eq!((waiting.dim, waiting.panel), (0.0, None));
        assert!(entrance.moves() && entrance.waits_for_page());
        let mut drew = entrance;
        let drawn = drew.step(at(610));
        assert_eq!((drawn.panel, drawn.spins), (Some(1.0), false));
        assert!(!drew.waits_for_page());
        assert_eq!(entrance.step(undrawn(1000)).panel, Some(1.0));
        assert_eq!(entrance.step(undrawn(1200)).panel, Some(0.0));
    }

    #[test]
    fn a_panel_without_its_page_turns_a_spinner_until_the_page_draws() {
        let mut entrance = Entrance::new();
        assert!(!entrance.step(undrawn(900)).spins);
        assert!(entrance.step(undrawn(1000)).spins);
        assert!(entrance.step(undrawn(30_000)).spins && entrance.moves());
        assert!(!entrance.step(at(30_010)).spins);
        assert!(!entrance.moves() && !entrance.needs_layout());
    }

    #[test]
    fn a_host_minimized_in_between_gets_the_last_step_when_it_is_back() {
        let mut entrance = Entrance::new();
        entrance.step(at(0));
        entrance.step(at(100));
        entrance.step(minimized(200));
        assert!(!entrance.moves() && entrance.needs_layout());
        let back = entrance.step(at(60_000));
        assert_eq!((back.dim, back.panel), (0.0, Some(0.0)));
        assert!(!entrance.moves() && !entrance.needs_layout());
    }

    #[test]
    fn a_host_back_before_the_end_goes_on_with_the_movement() {
        let mut entrance = Entrance::new();
        entrance.step(at(0));
        entrance.step(minimized(60));
        assert!(entrance.moves());
        entrance.step(at(120));
        assert!(entrance.moves() && !entrance.needs_layout());
    }

    #[test]
    fn without_animations_everything_is_in_place_at_once() {
        let still = |now: Now| Now {
            animated: false,
            ..now
        };
        let mut entrance = Entrance::new();
        let waiting = entrance.step(still(undrawn(0)));
        assert_eq!((waiting.dim, waiting.panel), (0.0, None));
        assert!(entrance.moves(), "the page is still to come");
        assert_eq!(entrance.step(still(at(30))).panel, Some(0.0));
        assert!(!entrance.moves() && !entrance.needs_layout());
    }
}
