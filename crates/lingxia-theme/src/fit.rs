//! One color an author wrote for both looks: kept where it shows, else moved in lightness until it does.

use crate::derive;
use crate::{ResolvedTheme, Rgba, auto_ink, contrast, distance, ensure_contrast, over};

/// `color` where it stands `ratio` off every ground, else moved until it does.
pub fn fit(color: Rgba, grounds: &[Rgba], ratio: f64) -> Rgba {
    grounds.iter().fold(color, |moved, &ground| {
        if contrast(over(moved, ground), ground) + 1e-9 >= ratio {
            moved
        } else {
            ensure_contrast(moved, ground, ratio)
        }
    })
}

/// A status color: kept at 3:1 on `surface`, else made as an accent is from its seed, so it stays
/// as strong in the look it was not picked for.
pub fn fit_status(color: Rgba, surface: Rgba, canvas: Rgba, dark: bool) -> Rgba {
    if contrast(color, surface) + 1e-9 >= 3.0 {
        color
    } else {
        derive::seeded(color, &[surface, canvas], 4.5, dark)
    }
}

/// A solid fill under `label`: kept when its hover and pressed states read, else the nearest that does.
pub fn fit_solid(fill: Rgba, label: Rgba, grounds: &[Rgba]) -> Rgba {
    if derive::shade_states(fill, label, grounds, 4.5).is_ok() {
        fill
    } else {
        derive::nearest_passing(fill, label, grounds, 4.5).unwrap_or(fill)
    }
}

pub(crate) fn fit_button<const N: usize>(fill: Rgba, grounds: [[Rgba; 2]; N]) -> ([Rgba; N], Rgba) {
    const NEAR_BLACK_SHARE: f64 = 0.5;
    let candidate = |ink, end| {
        let fills = grounds.map(|pair| {
            let reads = |color| derive::solid_reads(color, ink, &pair, 4.5);
            if reads(fill) {
                fill
            } else {
                derive::away(fill, end, reads)
            }
        });
        let shift = fills
            .map(|color| distance(fill, color))
            .into_iter()
            .fold(0.0, f64::max);
        (fills, shift)
    };
    // Tint the label once so rounding two different fills cannot give it two hues.
    let ink = derive::ink_of(fill);
    let (white, white_move) = candidate(derive::WHITE, 0.0);
    let (dark, dark_move) = candidate(ink, 1.0);
    if dark_move <= white_move * NEAR_BLACK_SHARE {
        (dark, ink)
    } else {
        (white, derive::WHITE)
    }
}

/// The text `theme` puts on an app color's fill whose author wrote none.
pub fn label_on(theme: &ResolvedTheme, fill: Rgba) -> Rgba {
    auto_ink(fill, &theme.palette)
}
