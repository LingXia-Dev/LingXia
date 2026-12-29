//! What product chrome draws straight on a ground it does not share with pages: rows, dividers and
//! the edge of the page card. Each is a step of that ground, so it shows on any ground a host
//! writes, darker or lighter than the page.

use crate::derive::at_contrast;
use crate::{Oklch, ROLE_COUNT, Rgba, Role, ThemeLooks, boosted, contrast, over};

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

/// The least of its own colour a ground keeps over a system material, so a brand's shell stays
/// that colour and does not jump when the window turns inactive and flat.
pub const LEAST_SHARE: f64 = 0.6;
/// What the contrasts over a material keep in hand: the system blends in the display's own colour
/// space, which on a measured monitor cost them a tenth.
const DISPLAY_MARGIN: f64 = 1.15;

/// How much of `ground` lies over a system material, from [`LEAST_SHARE`] to 1: as little as keeps
/// `text` at 4.5:1 and `muted` at 3:1, with a margin for the display, where the material looks like
/// `beneath`, its worst case.
/// `lingxia theme check` proves them on the opaque ground only.
pub fn share_over(ground: Rgba, text: Rgba, muted: Rgba, beneath: Rgba) -> f64 {
    let Rgba([r, g, b, _]) = ground;
    ((LEAST_SHARE * 255.0).ceil() as u8..255)
        .find(|&alpha| {
            let seen = over(Rgba([r, g, b, alpha]), beneath);
            contrast(text, seen) >= 4.5 * DISPLAY_MARGIN
                && contrast(muted, seen) >= 3.0 * DISPLAY_MARGIN
        })
        .map_or(1.0, |alpha| f64::from(alpha) / 255.0)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn color(text: &str) -> Rgba {
        Rgba::parse(text).unwrap()
    }

    #[test]
    fn a_ground_over_a_material_keeps_its_text_readable() {
        let black = color("#000000");
        let white = color("#ffffff");
        // Ground, text, muted text and the material at its worst.
        for (ground, text, muted, beneath) in [
            ("#e9ebf5", "#172033", "#596579", black),
            ("#090c13", "#e6e9f0", "#9aa3b5", white),
            ("#a9c4ec", "#14213a", "#33415c", black),
        ] {
            let (ground, text, muted) = (color(ground), color(text), color(muted));
            let share = share_over(ground, text, muted, beneath);
            assert!((LEAST_SHARE..1.0).contains(&share), "{share}");
            let Rgba([r, g, b, _]) = ground;
            let seen = over(Rgba([r, g, b, (share * 255.0).round() as u8]), beneath);
            assert!(contrast(text, seen) >= 4.5 * 1.1, "{}", seen.hex());
            assert!(contrast(muted, seen) >= 3.0 * 1.1, "{}", seen.hex());
        }
    }

    #[test]
    fn a_ground_over_a_material_like_itself_keeps_the_least_share() {
        let shell = color("#e9ebf5");
        let share = share_over(shell, color("#172033"), color("#596579"), shell);
        assert_eq!(share, LEAST_SHARE);
    }

    #[test]
    fn a_ground_its_text_does_not_read_on_stays_opaque() {
        let grey = color("#808080");
        assert_eq!(share_over(grey, grey, grey, color("#000000")), 1.0);
    }
}
