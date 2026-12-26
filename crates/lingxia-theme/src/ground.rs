//! What product chrome draws straight on a ground it does not share with pages: rows, dividers and
//! the edge of the page card. Each is a step of that ground, so it shows on any ground a host
//! writes, darker or lighter than the page.

use crate::derive::at_contrast;
use crate::{Oklch, ROLE_COUNT, Rgba, Role, ThemeLooks, boosted, contrast};

/// The fills of a row on a ground and the dividers between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundSteps {
    pub hovered: Rgba,
    pub pressed: Rgba,
    pub selected: Rgba,
    pub line: Rgba,
}

/// OKLCH lightness between a ground and its hovered, pressed and selected row, light then dark.
const ROWS: [[f64; 3]; 2] = [[0.028, 0.045, 0.07], [0.04, 0.06, 0.09]];
/// The same under high contrast, as a multiple.
const STRONG: f64 = 1.5;
/// What a row keeps of its step however little room the text on it leaves.
const LEAST: f64 = 0.5;
/// A light ground too pale to lift a row this far off steps its rows down instead.
const LIFTED: f64 = 1.12;
/// A divider's contrast with its ground.
const LINE: f64 = 1.25;
/// From this contrast on, page and shell part by themselves; a line there is a third color.
const PARTED: f64 = 1.2;

fn toned(ground: Rgba, step: f64) -> Rgba {
    let tone = ground.oklch();
    let l = (tone.l + step).clamp(0.0, 1.0);
    // The tint keeps its strength in view: with the light on dark, giving way toward white.
    let c = if tone.l < 0.5 {
        tone.c * l / tone.l.max(0.01)
    } else {
        tone.c * ((1.0 - l) / (1.0 - tone.l).max(0.01)).min(1.0)
    };
    Oklch { l, c, h: tone.h }.rgba(255)
}

fn steps(palette: &[Rgba; ROLE_COUNT], ground: Role, dark: bool, strong: bool) -> GroundSteps {
    let color = |role: Role| palette[role as usize];
    let base = color(ground);
    let rows = ROWS[usize::from(dark)];
    let full = if strong { STRONG } else { 1.0 };
    let lifts = dark || contrast(toned(base, rows[2] * full), base) >= LIFTED;
    // Fitted to the room above a pale ground, so its three rows stay three.
    let room = if lifts {
        1.0 - base.oklch().l
    } else {
        base.oklch().l
    };
    let full = full.min(room / rows[2]);
    let way = if lifts { 1.0 } else { -1.0 };
    let need = if strong { boosted(4.5) } else { 4.5 };
    // As strong as the text on a selected row allows, and never under half the plain step: past
    // that the text gives way, not the row.
    let kept = (0..=20)
        .map(|back| full - f64::from(back) / 20.0)
        .take_while(|&kept| kept >= LEAST)
        .find(|kept| {
            let row = toned(base, way * rows[2] * kept);
            [Role::Text, Role::TextMuted]
                .iter()
                .all(|&ink| contrast(color(ink), row) >= need)
        })
        .unwrap_or(full.min(LEAST));
    let row = |step: f64| toned(base, way * step * kept);
    GroundSteps {
        hovered: row(rows[0]),
        pressed: row(rows[1]),
        selected: row(rows[2]),
        line: at_contrast(
            base.oklch().h,
            base.oklch().c,
            if strong { 3.0 } else { LINE },
            base,
            dark,
        ),
    }
}

impl ThemeLooks {
    /// The rows and dividers drawn on `ground`.
    pub fn on_ground(&self, ground: Role, dark: bool, high_contrast: bool) -> GroundSteps {
        steps(
            self.palette(dark, high_contrast),
            ground,
            dark,
            high_contrast,
        )
    }

    /// The hairline round the page card on the shell, or `None` where the two grounds part by
    /// themselves.
    pub fn page_edge(&self, dark: bool, high_contrast: bool) -> Option<Rgba> {
        let color = |role| self.role(role, dark, high_contrast);
        let parted = contrast(color(Role::Shell), color(Role::Canvas)) >= PARTED;
        (high_contrast || !parted).then(|| color(Role::Line))
    }
}
