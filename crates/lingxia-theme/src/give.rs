//! What gives way to the colors an author wrote: the grounds, lines, texts and states of the
//! default pack that stand beside them in one look.

use crate::derive::{self, away};
use crate::{CONTRAST, Colors, Oklch, Rgba, Role, SAME_GROUND, contrast, over};

/// A color nobody wrote, moved to go with those somebody did.
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    pub role: Role,
    pub color: Rgba,
    pub lighter: bool,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// A line, text or state, to show or read on this ground.
    On(Role),
    /// A line, in the tint of this ground.
    Tint(Role),
    /// A text, to stay a step from this one.
    Beside(Role),
    /// A ground, to keep its step under or over this one.
    Under(Role),
    Over(Role),
    /// A ground, so that this written text or line shows on it.
    For(Role),
}

const GROUNDS: [Role; 4] = [
    Role::Surface,
    Role::Canvas,
    Role::SurfaceRaised,
    Role::SurfaceSunken,
];
const TEXTS: [Role; 3] = [Role::Text, Role::TextMuted, Role::TextFaint];
const INKS: [Role; 8] = [
    Role::Text,
    Role::TextMuted,
    Role::TextFaint,
    Role::Line,
    Role::LineStrong,
    Role::Danger,
    Role::Success,
    Role::Warning,
];
/// What moves a ground of LingXia's when an author wrote it.
const MOVING: [Role; 5] = [
    Role::Text,
    Role::TextMuted,
    Role::TextFaint,
    Role::Line,
    Role::LineStrong,
];
/// The least OKLCH lightness between two of the three texts that is still seen as a step.
const TEXT_STEP: f64 = 0.07;

/// Whether LingXia's `role` is fitted to written colors.
pub fn gives_way(role: Role) -> bool {
    GROUNDS.contains(&role) || INKS.contains(&role)
}

struct Look<'a> {
    colors: Colors,
    defaults: &'a Colors,
    written: &'a Colors,
    dark: bool,
    given: Vec<Given>,
}

/// The colors of the default pack that move in one look for `written`, with why. A color of
/// `defaults` that already goes with them is not among them.
pub fn give_way(defaults: &Colors, written: &Colors, dark: bool) -> Vec<Given> {
    if written.is_empty() {
        return Vec::new();
    }
    let mut colors = defaults.clone();
    colors.extend(written.iter().map(|(name, color)| (name.clone(), *color)));
    let mut look = Look {
        colors,
        defaults,
        written,
        dark,
        given: Vec::new(),
    };
    // Again, for the neighbors of a ground that a written color moved.
    for _ in 0..2 {
        look.steps();
        look.grounds();
    }
    look.tint();
    look.inks();
    look.texts();
    look.given
}

impl Look<'_> {
    fn get(&self, role: Role) -> Rgba {
        self.colors
            .get(role.name())
            .copied()
            .unwrap_or(Rgba([0, 0, 0, 255]))
    }

    fn l(&self, role: Role) -> f64 {
        self.get(role).oklch().l
    }

    fn has(&self, role: Role) -> bool {
        self.written.contains_key(role.name())
    }

    fn put(&mut self, role: Role, color: Rgba, why: Why) {
        let was = self.get(role);
        if color == was {
            return;
        }
        self.colors.insert(role.name().to_owned(), color);
        let lighter = color.luminance() > self.defaults[role.name()].luminance();
        // The first reason is the one that started it.
        match self.given.iter_mut().find(|given| given.role == role) {
            Some(given) => (given.color, given.lighter) = (color, lighter),
            None => self.given.push(Given {
                role,
                color,
                lighter,
                why,
            }),
        }
    }

    /// How far `over` lies above `under` in the default pack.
    fn step(&self, over: Role, under: Role) -> f64 {
        let l = |role: Role| self.defaults[role.name()].oklch().l;
        l(over) - l(under)
    }

    /// Half of that, less than which no longer parts them.
    fn least_step(&self, over: Role, under: Role) -> f64 {
        (self.step(over, under) / 2.0).max(SAME_GROUND)
    }

    /// A ground keeps its step from a neighbor that took more than half of it or passed it, and a
    /// sunken one goes with the surface it is cut into. Where there is no room for a step it stays,
    /// and `advise` says so.
    fn steps(&mut self) {
        use Role::{Canvas, Surface, SurfaceRaised, SurfaceSunken};
        // Light has no step from a surface to a raised one: both are white.
        let near = |me: &Self, over: Role, under: Role| {
            me.l(over) - me.l(under) < me.least_step(over, under)
        };
        if !self.has(Surface) {
            if self.has(Canvas) && near(self, Surface, Canvas) {
                self.lift(Surface, Canvas);
            } else if self.has(SurfaceRaised) && self.dark && near(self, SurfaceRaised, Surface) {
                self.lower(Surface, SurfaceRaised);
            }
        }
        if !self.has(Canvas) && near(self, Surface, Canvas) {
            self.lower(Canvas, Surface);
        }
        if !self.has(SurfaceSunken) && self.get(Surface) != self.defaults[Surface.name()] {
            self.lower(SurfaceSunken, Surface);
        }
        if self.dark && !self.has(SurfaceRaised) && near(self, SurfaceRaised, Surface) {
            self.lift(SurfaceRaised, Surface);
        }
    }

    fn lift(&mut self, role: Role, over: Role) {
        let step = self.step(role, over);
        self.place(role, over, step, Why::Over(over));
    }

    fn lower(&mut self, role: Role, under: Role) {
        let step = -self.step(under, role);
        self.place(role, under, step, Why::Under(under));
    }

    fn place(&mut self, role: Role, from: Role, step: f64, why: Why) {
        let tone = self.get(from).oklch();
        let l = (tone.l + step).clamp(0.0, 1.0);
        if (l - tone.l).abs() >= SAME_GROUND {
            self.put(role, Oklch { l, ..tone }.rgba(255), why);
        }
    }

    /// Every ground nobody wrote, away from the texts and lines somebody wrote, while it stays
    /// apart from its neighbors. No other color moves one: the page does not change for a `danger`.
    fn grounds(&mut self) {
        for ground in GROUNDS {
            if self.has(ground) {
                continue;
            }
            let inks: Vec<(Role, Rgba, f64)> = CONTRAST
                .iter()
                .filter(|(ink, on, _)| MOVING.contains(ink) && self.carries(ground, *on))
                .filter_map(|&(ink, _, need)| {
                    Some((ink, *self.written.get(ink.name())?, f64::from(need)))
                })
                .collect();
            let miss = |on: Rgba| {
                let mut inks = inks.iter();
                inks.find(|(_, ink, need)| contrast(over(*ink, on), on) + 1e-9 < *need)
            };
            let color = self.get(ground);
            let Some(&(ink, ..)) = miss(color) else {
                continue;
            };
            // Only further into its own look: a dark page does not turn gray for a dark text.
            let moved = away(color, 1.0 - self.end(), |on| miss(on).is_none());
            if miss(moved).is_none() && self.stands_apart(ground, moved) {
                self.put(ground, moved, Why::For(ink));
            }
        }
    }

    /// Whether `ground` as `color` keeps half its step to each neighbor, or what it had of it.
    fn stands_apart(&self, ground: Role, color: Rgba) -> bool {
        use Role::{Canvas, Surface, SurfaceRaised, SurfaceSunken};
        let l = |role: Role| {
            if role == ground {
                color.oklch().l
            } else {
                self.l(role)
            }
        };
        let steps = [
            (Surface, Canvas),
            (Surface, SurfaceSunken),
            (SurfaceRaised, Surface),
        ];
        steps
            .into_iter()
            .filter(|&(over, under)| ground == over || ground == under)
            // Light has no step from a surface to a raised one.
            .filter(|&(over, _)| self.dark || over != SurfaceRaised)
            .all(|(over, under)| {
                let was = self.l(over) - self.l(under);
                l(over) - l(under) >= was.min(self.least_step(over, under))
            })
    }

    /// The lines take the tint of a surface that is not LingXia's: a blue line on a cream card is
    /// one from another theme.
    fn tint(&mut self) {
        let surface = self.get(Role::Surface);
        if surface == self.defaults[Role::Surface.name()] {
            return;
        }
        let tint = surface.oklch();
        for line in [Role::Line, Role::LineStrong] {
            if !self.has(line) {
                let l = self.l(line);
                self.put(
                    line,
                    Oklch { l, ..tint }.rgba(255),
                    Why::Tint(Role::Surface),
                );
            }
        }
    }

    /// Whether `ground` is held to what is drawn on `on`: a raised one also to what an overlay made
    /// from it carries, or the overlay would back away below it.
    fn carries(&self, ground: Role, on: Role) -> bool {
        on == ground
            || ground == Role::SurfaceRaised
                && on == Role::SurfaceOverlay
                && !self.has(Role::SurfaceOverlay)
    }

    /// The grounds `ink` is held to, the overlay at its full step from `surface-raised`.
    fn pairs(&self, ink: Role) -> Vec<(Role, Rgba, f64)> {
        // Marked text needs its room on the overlay too, which must not lie below a raised card.
        let raised = self.get(Role::SurfaceRaised);
        let room = (ink == Role::Text && contrast(self.strongest(), raised) >= derive::MARKED_ROOM)
            .then_some((Role::SurfaceRaised, raised, derive::MARKED_ROOM));
        CONTRAST
            .iter()
            .filter(|(role, ground, _)| {
                *role == ink
                    && (GROUNDS.contains(ground)
                        || *ground == Role::SurfaceOverlay
                        || (ground.is_ground() || ground.host_only()) && self.has(*ground))
            })
            .map(|&(_, ground, ratio)| {
                let color = if ground == Role::SurfaceOverlay && !self.has(ground) {
                    derive::overlay(self.get(Role::SurfaceRaised), self.dark)
                } else {
                    self.get(ground)
                };
                (ground, color, f64::from(ratio))
            })
            .chain(room)
            .collect()
    }

    /// The strongest text there is: white in dark, black in light.
    fn strongest(&self) -> Rgba {
        let end = if self.dark { 255 } else { 0 };
        Rgba([end, end, end, 255])
    }

    fn end(&self) -> f64 {
        if self.dark { 1.0 } else { 0.0 }
    }

    fn inks(&mut self) {
        for ink in INKS {
            if self.has(ink) {
                continue;
            }
            let pairs = self.pairs(ink);
            let color = self.get(ink);
            // A line darker than a dark card is no line, whatever its contrast.
            let beyond = |color: Rgba, ground: Role, on: Rgba| {
                !matches!(ground, Role::Surface | Role::Canvas)
                    || (color.luminance() > on.luminance()) == self.dark
            };
            let holds = |color: Rgba, (ground, on, need): &(Role, Rgba, f64)| {
                contrast(color, *on) + 1e-9 >= *need && beyond(color, *ground, *on)
            };
            let misses: Vec<Role> = pairs
                .iter()
                .filter(|pair| !holds(color, pair))
                .map(|(ground, ..)| *ground)
                .collect();
            let Some(&first) = misses.first() else {
                continue;
            };
            // The ground to name is one the author knows.
            let known = misses
                .iter()
                .chain(&GROUNDS)
                .copied()
                .find(|&ground| self.has(ground))
                .unwrap_or(first);
            let moved = away(color, self.end(), |color| {
                pairs.iter().all(|pair| holds(color, pair))
            });
            self.put(ink, moved, Why::On(known));
        }
    }

    /// `text`, `text-muted` and `text-faint` stay three steps, as far as their grounds leave room.
    fn texts(&mut self) {
        let sign = if self.dark { 1.0 } else { -1.0 };
        // How strongly each stands off its grounds, and the least it may.
        let strength = |me: &Self, role: Role| sign * me.l(role);
        let set = |me: &mut Self, role: Role, strong: f64, why: Why| {
            let tone = me.get(role).oklch();
            let l = (sign * strong).clamp(0.0, 1.0);
            me.put(role, Oklch { l, ..tone }.rgba(255), why);
        };
        let least = |me: &Self, role: Role| {
            let pairs = me.pairs(role);
            let reads = |color: Rgba| {
                pairs
                    .iter()
                    .all(|(_, on, need)| contrast(color, *on) >= *need)
            };
            let ground =
                pairs
                    .iter()
                    .map(|(_, on, _)| on.oklch().l)
                    .fold(
                        1.0 - me.end(),
                        |a, b| if me.dark { a.max(b) } else { a.min(b) },
                    );
            let start = Oklch {
                l: ground,
                ..me.get(role).oklch()
            };
            sign * away(start.rgba(255), me.end(), reads).oklch().l
        };
        let [text, muted, faint] = TEXTS;
        if !TEXTS
            .iter()
            .any(|&role| self.has(role) || self.given.iter().any(|given| given.role == role))
        {
            return;
        }
        // A weaker one goes back toward its ground first, then the stronger one goes on.
        for (weak, strong) in [(muted, text), (faint, muted)] {
            let most = strength(self, strong) - TEXT_STEP;
            if !self.has(weak) && self.has(strong) && strength(self, weak) > most {
                let to = most.max(least(self, weak));
                set(self, weak, to, Why::Beside(strong));
            }
        }
        for (strong, weak) in [(muted, faint), (text, muted)] {
            let want = strength(self, weak) + TEXT_STEP;
            if !self.has(strong) && strength(self, strong) < want {
                set(self, strong, want, Why::Beside(weak));
            }
        }
        // Black or white is the end: the middle one then stands between the other two.
        let (high, low) = (strength(self, text), strength(self, faint));
        if !self.has(muted) && strength(self, muted) > high - TEXT_STEP {
            let to = ((high + low) / 2.0).max(least(self, muted));
            if to < strength(self, muted) {
                set(self, muted, to, Why::Beside(text));
            }
        }
    }
}
