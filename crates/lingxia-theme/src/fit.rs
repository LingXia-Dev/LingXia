//! One color an author wrote for both looks: kept where it shows, else moved in lightness until it does.

use crate::derive;
use crate::{ResolvedTheme, Rgba, auto_ink, contrast, ensure_contrast, over};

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

/// The text `theme` puts on an app color's fill whose author wrote none.
pub fn label_on(theme: &ResolvedTheme, fill: Rgba) -> Rgba {
    auto_ink(fill, &theme.palette)
}
