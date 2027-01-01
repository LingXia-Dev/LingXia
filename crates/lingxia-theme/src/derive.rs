//! Derived roles: computed from a pack's authored roles, so a seed and a few surfaces give a
//! whole theme. A role the pack wrote is never replaced.

use crate::color::{Cone, Oklch, Rgba, contrast, distance, ensure_contrast, over};
use crate::generated::{CONTRAST, ROLE_COUNT, Role};
use crate::{ALIKE, CHARTS};

/// The tinted fills a separator may sit on. `neutral-soft` is left out: under high contrast it is
/// itself an edge 3:1 off the floors.
const SOFT_FILLS: [Role; 13] = [
    Role::AccentSoft,
    Role::DangerSoft,
    Role::SuccessSoft,
    Role::WarningSoft,
    Role::InfoSoft,
    Role::Hue1Soft,
    Role::Hue2Soft,
    Role::Hue3Soft,
    Role::Hue4Soft,
    Role::Hue5Soft,
    Role::Hue6Soft,
    Role::Hue7Soft,
    Role::Hue8Soft,
];

pub(crate) const WHITE: Rgba = Rgba([255, 255, 255, 255]);

/// A categorical color, light then dark: hue angle, chroma, and contrast with the surface.
/// Only lightness is solved per pack, so the set keeps its character on any surface.
#[derive(Clone, Copy)]
struct Swatch {
    angle: [f64; 2],
    chroma: [f64; 2],
    ratio: [f64; 2],
}

const fn swatch(angle: [f64; 2], chroma: [f64; 2], ratio: [f64; 2]) -> Swatch {
    Swatch {
        angle,
        chroma,
        ratio,
    }
}

/// `hue-2` to `hue-7`: teal, brown, olive, pink, purple, cerulean.
const HUES: [Swatch; 6] = [
    swatch([189.0, 185.0], [0.088, 0.103], [5.25, 12.25]),
    swatch([57.0, 60.0], [0.094, 0.1], [7.65, 5.3]),
    swatch([110.0, 115.0], [0.114, 0.126], [4.85, 10.5]),
    swatch([357.0, 3.0], [0.184, 0.132], [8.25, 8.15]),
    swatch([308.0, 310.0], [0.189, 0.189], [6.4, 5.15]),
    swatch([236.0, 221.0], [0.094, 0.128], [7.35, 7.4]),
];
/// `hue-1` at the accent's angle and `hue-8` at the muted text's.
const HUE_ACCENT: Swatch = swatch([0.0; 2], [0.175, 0.086], [3.7, 9.9]);
const HUE_NEUTRAL: Swatch = swatch([0.0; 2], [0.031, 0.035], [3.7, 5.4]);
/// `chart-2` to `chart-8`: orange, green, magenta, cyan, then the brown and pink of the hues and
/// their olive, a little yellower in light to stand off the green.
const SERIES: [Swatch; 7] = [
    swatch([38.0, 47.0], [0.19, 0.161], [4.3, 7.2]),
    swatch([147.0, 159.0], [0.143, 0.136], [4.35, 7.6]),
    swatch([319.0, 317.0], [0.203, 0.158], [5.8, 7.1]),
    swatch([215.0, 208.0], [0.087, 0.117], [5.6, 8.3]),
    HUES[1],
    HUES[3],
    swatch([100.0, 115.0], HUES[2].chroma, HUES[2].ratio),
];
/// Where a crowded hue goes: blue, green, amber or vermilion. Blue is the default accent's
/// place, which another accent leaves empty.
const HUE_SPARES: [Swatch; 4] = [
    swatch([267.0; 2], HUE_ACCENT.chroma, HUE_ACCENT.ratio),
    swatch([150.0; 2], [0.13, 0.13], [7.5, 6.0]),
    swatch([80.0, 88.0], [0.14, 0.16], [3.7, 7.6]),
    swatch([38.0, 30.0], [0.17, 0.17], [4.3, 6.2]),
];
/// Where a crowded series goes: blue, teal, violet, gold, lime, sky, red or rose. Never a gray: a series
/// must read as a color beside the neutral hue and the page's text, so an accent that crowds two
/// series may leave the second a little nearer its neighbors than the rest.
const SERIES_SPARES: [Swatch; 8] = [
    swatch([267.0; 2], [0.202, 0.156], [5.6, 6.2]),
    swatch([180.0; 2], [0.11, 0.115], [4.6, 9.0]),
    swatch([290.0; 2], [0.19, 0.17], [9.5, 3.5]),
    swatch([85.0; 2], [0.13, 0.14], [3.4, 9.5]),
    swatch([125.0; 2], [0.15, 0.15], [3.6, 9.0]),
    swatch([240.0; 2], [0.13, 0.13], [4.0, 5.0]),
    swatch([25.0; 2], [0.19, 0.17], [6.5, 4.0]),
    swatch([340.0; 2], [0.17, 0.15], [4.0, 4.5]),
];
/// Hues, then series, with a smaller [`gap`] than this crowd each other. Series are read side
/// by side in one chart, so they keep further apart.
const CROWDED: [f64; 2] = [10.0, 12.0];
/// How far apart two series stay for a reader without red or green cones: past [`ALIKE`], so
/// rounding never takes a pair under it.
const SEEN_APART: f64 = 5.5;
/// The contrast with the surface a series is moved to at most, light then dark: past it the color
/// is nearly black or white.
const SERIES_REACH: [f64; 2] = [9.0, 13.5];
/// How close two series may come where the family has no room for [`CROWDED`].
const SERIES_LEAST: f64 = 8.0;
/// How much further one may go when no way within [`SERIES_REACH`] parts them all.
const SERIES_STRETCH: f64 = 1.0;
/// What a step in the chroma plane counts for in a [`gap`]: half of `CROWDED` there is crowded
/// at any lightness.
const PLANE: f64 = 2.0;
/// Angles closer than this read as one color.
const NEAR: f64 = 20.0;
const INFO_HUE: f64 = 250.0;
/// Below this chroma a color has no hue to speak of.
const GREY: f64 = 0.02;

/// Chroma of a soft fill, light then dark.
const HUE_TINT: [f64; 2] = [0.024, 0.045];
const NEUTRAL_TINT: [f64; 2] = [0.013, 0.019];
const STATUS_TINT: [f64; 2] = [0.02, 0.047];
/// A soft fill's share of its seed's chroma, light then dark.
const SEED_TINT: [f64; 2] = [0.25, 0.35];
/// How far a soft fill sits from the surface in lightness, light then dark.
const SOFT_STEP: [f64; 2] = [-0.045, 0.07];
const STATUS_STEP: [f64; 2] = [-0.045, 0.05];
/// Yellow is the lightest hue, so the warning fill sits lighter than the other statuses'.
const WARNING_STEP: [f64; 2] = [-0.037, 0.067];
/// The warning fill is held in this yellow band: outside it the pale tint of an amber or ochre
/// seed reads salmon or olive.
const WARNING_BAND: [f64; 2] = [75.0, 95.0];
/// Its share of the chroma sRGB shows at its lightness and angle, light then dark. The gamut
/// widens fast across the band, and a pale yellow at a set chroma turns beige where it is wide.
const WARNING_SHARE: [f64; 2] = [0.83, 0.7];
/// Ink must beat white by this much to be the text on a fill: on a mid tone white reads as
/// the label of a colored control, and the fill darkens a little to carry it.
const WHITE_BIAS: f64 = 1.25;
/// What text stands off a ground on which marked text shows: 4.5:1 on its own ground, which is
/// [`crate::SELECTION_FLOOR`] off the floor, and a little for rounding.
pub(crate) const MARKED_ROOM: f64 = 4.5 * crate::SELECTION_FLOOR + 0.15;
/// How far overlays lift off `surface-raised` in dark, where a shadow alone does not separate them.
const OVERLAY_LIFT: f64 = 0.045;
/// How far the shell sits below `canvas` in lightness, light then dark.
const SHELL_STEP: [f64; 2] = [0.035, 0.03];
/// A dark canvas under this lightness has no room below it, so its shell goes lighter, to at least
/// this: anything darker still looks black.
const SHELL_DARKEST: f64 = 0.15;
/// The shell's tint in light: a little stronger than the canvas's, and enough to be seen.
const SHELL_TINT: (f64, f64) = (1.15, 0.012);
/// Hover and pressed fills of each solid. A pack never writes them: a press must always go
/// past hover from the fill, which an opacity over the page cannot promise.
pub(crate) const SHADES: [(Role, Role, Role); 2] = [
    (
        Role::AccentSolid,
        Role::AccentSolidHover,
        Role::AccentSolidPressed,
    ),
    (
        Role::DangerSolid,
        Role::DangerSolidHover,
        Role::DangerSolidPressed,
    ),
];
/// The least OKLab lightness each state moves past the one before: hover off the fill, press off hover.
pub(crate) const SHADE_STEP: f64 = 0.04;

pub(crate) fn is_shade(role: Role) -> bool {
    SHADES
        .iter()
        .any(|&(_, hover, pressed)| role == hover || role == pressed)
}

/// `from` at least `SHADE_STEP` deeper, or lighter, its hue and chroma-to-lightness ratio kept.
fn stepped(from: Rgba, lighter: bool) -> Rgba {
    let start = from.oklch();
    let sign = if lighter { 1.0 } else { -1.0 };
    let mut l = start.l;
    loop {
        l += 0.002 * sign;
        let shade = Oklch {
            l,
            c: start.c * l.clamp(0.0, 1.0) / start.l.max(f64::EPSILON),
            h: start.h,
        }
        .rgba(from.0[3]);
        if (shade.oklch().l - start.l) * sign >= SHADE_STEP || !(0.0..=1.0).contains(&l) {
            return shade;
        }
    }
}

/// Hover and pressed of `fill`, both a step past the state before.
fn states(fill: Rgba, lighter: bool) -> [Rgba; 2] {
    let hover = stepped(fill, lighter);
    [hover, stepped(hover, lighter)]
}

/// A fill's states deepen; where that leaves `label` under `need`, they lighten, as long as the
/// pressed state keeps the fill's own standing off each ground (3:1, or what the fill had).
pub(crate) fn shade_states(
    fill: Rgba,
    label: Rgba,
    grounds: &[Rgba],
    need: f64,
) -> Result<[Rgba; 2], Refused> {
    let reads = |shades: [Rgba; 2]| shades.iter().all(|&shade| contrast(label, shade) >= need);
    let deeper = states(fill, false);
    if reads(deeper) {
        return Ok(deeper);
    }
    let lighter = states(fill, true);
    let ground = grounds
        .iter()
        .map(|&ground| {
            (
                contrast(lighter[1], ground),
                contrast(fill, ground).min(3.0),
            )
        })
        .min_by(|a, b| (a.0 - a.1).total_cmp(&(b.0 - b.1)));
    if reads(lighter) && ground.is_none_or(|(has, keeps)| has + 1e-9 >= keeps) {
        return Ok(lighter);
    }
    Err(Refused {
        deeper: contrast(label, deeper[1]),
        lighter: contrast(label, lighter[1]),
        ground: ground.map(|(has, _)| has),
    })
}

pub(crate) fn solid_reads(fill: Rgba, ink: Rgba, grounds: &[Rgba], need: f64) -> bool {
    contrast(ink, fill) >= need && shade_states(fill, ink, grounds, need).is_ok()
}

/// Why neither direction holds a fill's states: the label's contrast on the pressed state each
/// way, and the lighter pressed state's contrast against its nearest ground.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Refused {
    pub deeper: f64,
    pub lighter: f64,
    pub ground: Option<f64>,
}

/// The fill nearest `fill` in lightness, hue and chroma ratio kept, whose label and states read.
pub(crate) fn nearest_passing(
    fill: Rgba,
    label: Rgba,
    grounds: &[Rgba],
    need: f64,
) -> Option<Rgba> {
    let start = fill.oklch();
    (1..=500).find_map(|step| {
        [1.0, -1.0].into_iter().find_map(|sign| {
            let l = start.l + sign * f64::from(step) * 0.002;
            if !(0.0..=1.0).contains(&l) {
                return None;
            }
            let candidate = Oklch {
                l,
                c: start.c * l / start.l.max(f64::EPSILON),
                h: start.h,
            }
            .rgba(fill.0[3]);
            solid_reads(candidate, label, grounds, need).then_some(candidate)
        })
    })
}

/// OKLab lightness from which an accent seed is light: a yellow or a pale tint keeps its color
/// on solids under dark ink, where a mid tone deepens to carry white.
const LIGHT_SEED: f64 = 0.75;
/// White on a dark-appearance solid fill: past the 4.5 it needs, so rounding never takes it under.
const SOLID_WHITE: f64 = 4.8;

const HUE_ROLES: [(Role, Role); 8] = [
    (Role::Hue1, Role::Hue1Soft),
    (Role::Hue2, Role::Hue2Soft),
    (Role::Hue3, Role::Hue3Soft),
    (Role::Hue4, Role::Hue4Soft),
    (Role::Hue5, Role::Hue5Soft),
    (Role::Hue6, Role::Hue6Soft),
    (Role::Hue7, Role::Hue7Soft),
    (Role::Hue8, Role::Hue8Soft),
];
const SERIES_ROLES: [Role; 7] = [
    Role::Chart2,
    Role::Chart3,
    Role::Chart4,
    Role::Chart5,
    Role::Chart6,
    Role::Chart7,
    Role::Chart8,
];
const STATUSES: [[Role; 4]; 3] = [
    [
        Role::Danger,
        Role::OnDanger,
        Role::DangerSoft,
        Role::DangerMark,
    ],
    [
        Role::Success,
        Role::OnSuccess,
        Role::SuccessSoft,
        Role::SuccessMark,
    ],
    [
        Role::Warning,
        Role::OnWarning,
        Role::WarningSoft,
        Role::WarningMark,
    ],
];

/// Degrees between two hue angles, 0–180.
pub(crate) fn apart(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

/// The hue angle of a color that has one.
fn hue_of(color: Rgba) -> Option<f64> {
    let tone = color.oklch();
    (tone.c >= GREY).then_some(tone.h)
}

/// `h` if it lies between the two angles, else the nearer of them.
fn held(h: f64, [low, high]: [f64; 2]) -> f64 {
    if (low..=high).contains(&h) {
        h
    } else if apart(h, low) <= apart(h, high) {
        low
    } else {
        high
    }
}

/// How strong a soft fill is.
#[derive(Clone, Copy)]
enum Tint {
    Chroma(f64),
    /// A share of the most chroma sRGB shows at the fill's lightness and angle.
    Share(f64),
}

/// What a pack's two appearances lend to the placing of its categorical colors, light then
/// dark, so both move the same ones.
pub(crate) struct Sides {
    pub surface: [Rgba; 2],
    pub canvas: [Rgba; 2],
    pub muted: [Rgba; 2],
    /// Danger, success and warning.
    pub statuses: [[Rgba; 2]; 3],
}

/// A swatch on each appearance's surface.
fn tones(swatch: &Swatch, surface: [Rgba; 2]) -> [Rgba; 2] {
    [0, 1].map(|side| {
        at_contrast(
            swatch.angle[side],
            swatch.chroma[side],
            swatch.ratio[side].max(3.0),
            surface[side],
            side == 1,
        )
    })
}

/// [`distance`] with lightness left out: how far apart two colors are in hue and chroma. Two
/// grays are together here and a gray is apart from any strong color, which an angle cannot say.
pub(crate) fn plane(a: Rgba, b: Rgba) -> f64 {
    let (x, y) = (a.oklch(), b.oklch());
    let turn = libm::cos((x.h - y.h).to_radians());
    let square = x.c * x.c + y.c * y.c - 2.0 * x.c * y.c * turn;
    100.0 * square.max(0.0).sqrt()
}

/// How far apart two colors of one family read: their [`distance`], but no more than `PLANE`
/// times their distance in the chroma plane. Lightness is not a category cue: a teal and a
/// deep teal are one color in a legend.
fn gap(a: Rgba, b: Rgba) -> f64 {
    distance(a, b).min(PLANE * plane(a, b))
}

/// How close the nearest of `others` comes to `color` in either appearance.
fn clearance(color: [Rgba; 2], others: &[[Rgba; 2]]) -> f64 {
    let gaps = others
        .iter()
        .flat_map(|other| [0, 1].map(|side| gap(color[side], other[side])));
    gaps.fold(f64::INFINITY, f64::min)
}

/// The swatch each color of a family uses in a pack. The family's own swatches stand clear of
/// each other; what a pack brings is `fixed`: the accent's color, the neutral. A swatch one of
/// those crowds in either appearance gives way, in both, to the first spare that stands clear of
/// the rest of the family, or to the one that stands farthest when none does. Clear is a
/// [`gap`], so neither a crowded swatch nor a spare is saved by lightness alone. A swatch that
/// reads as one of `statuses` in either appearance gives way too, after the crowded ones have
/// chosen, to the first clear spare that reads as none of them, and stays when there is none: a
/// category should not look like danger, success or warning, but must not crowd its family.
fn spread(
    family: &[Swatch],
    spares: &[Swatch],
    fixed: &[[Rgba; 2]],
    statuses: &[[Rgba; 2]],
    surface: [Rgba; 2],
    crowded: f64,
) -> Vec<Swatch> {
    /// What a choice depends on: the family by its gap, and the colors around it.
    type Given = (u64, Vec<[Rgba; 2]>, Vec<[Rgba; 2]>, [Rgba; 2]);
    thread_local! {
        static CHOSEN: std::cell::RefCell<Vec<(Given, Vec<Swatch>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let given: Given = (
        crowded.to_bits(),
        fixed.to_vec(),
        statuses.to_vec(),
        surface,
    );
    CHOSEN.with_borrow_mut(|chosen| {
        if let Some((_, found)) = chosen.iter().find(|(known, _)| *known == given) {
            return found.clone();
        }
        let found = choose(family, spares, fixed, statuses, surface, crowded);
        // Both families of the last few packs: the looks of one pack share them.
        if chosen.len() == 8 {
            chosen.remove(0);
        }
        chosen.push((given, found.clone()));
        found
    })
}

fn choose(
    family: &[Swatch],
    spares: &[Swatch],
    fixed: &[[Rgba; 2]],
    statuses: &[[Rgba; 2]],
    surface: [Rgba; 2],
    crowded: f64,
) -> Vec<Swatch> {
    let alike = |color: [Rgba; 2]| {
        statuses.iter().any(|status| {
            [0, 1]
                .iter()
                .any(|&side| distance(color[side], status[side]) < ALIKE)
        })
    };
    let mut chosen = family.to_vec();
    let mut colors = fixed.to_vec();
    colors.extend(family.iter().map(|swatch| tones(swatch, surface)));
    for for_status in [false, true] {
        for (index, choice) in chosen.iter_mut().enumerate() {
            let slot = fixed.len() + index;
            let gives_way = if for_status {
                alike(colors[slot])
            } else {
                clearance(colors[slot], fixed) < crowded
            };
            if !gives_way {
                continue;
            }
            let home = colors.remove(slot);
            // Leaving a status must not crowd the family: only a clear spare is worth the move.
            let stay = if for_status {
                crowded
            } else {
                clearance(home, &colors)
            };
            let (mut best, mut placed) = (stay, home);
            for spare in spares {
                let color = tones(spare, surface);
                if alike(color) {
                    continue;
                }
                let clear = clearance(color, &colors);
                if clear > best || (for_status && clear >= crowded) {
                    (best, placed, *choice) = (clear, color, *spare);
                }
                if clear >= crowded {
                    break;
                }
            }
            colors.insert(slot, placed);
        }
    }
    chosen
}

/// The accent a seed gives before its text is fitted: its own tone, moved to stand `off` each ground.
pub(crate) fn seeded(seed: Rgba, grounds: &[Rgba], off: f64, dark: bool) -> Rgba {
    let tone = seed.oklch();
    let l = if dark {
        tone.l.max(0.7)
    } else {
        tone.l.min(0.6)
    };
    let start = Oklch { l, ..tone }.rgba(255);
    grounds.iter().fold(start, |accent, &ground| {
        ensure_contrast(accent, ground, off)
    })
}

/// Where overlays float: `raised`, a step lighter in dark.
pub(crate) fn overlay(raised: Rgba, dark: bool) -> Rgba {
    if !dark {
        return raised;
    }
    let tone = raised.oklch();
    Oklch {
        l: tone.l + OVERLAY_LIFT,
        ..tone
    }
    .rgba(255)
}

/// The ground around pages: `canvas` a step darker, or lighter where a dark canvas leaves no room,
/// brought back toward `canvas` until it `holds` what is drawn on it.
pub(crate) fn shell(canvas: Rgba, dark: bool, holds: impl Fn(Rgba) -> bool) -> Rgba {
    let floor = canvas.oklch();
    let (l, c) = if !dark {
        let (gain, least) = SHELL_TINT;
        // A gray canvas has no hue to strengthen.
        let c = (floor.c.max(least) * gain).min(floor.c * 3.0);
        (floor.l - SHELL_STEP[0], c)
    } else if floor.l < SHELL_DARKEST {
        ((floor.l + SHELL_STEP[1]).max(SHELL_DARKEST), floor.c)
    } else {
        (floor.l - SHELL_STEP[1], floor.c)
    };
    (0..20)
        .map(|back| {
            let kept = 1.0 - f64::from(back) / 20.0;
            Oklch {
                l: floor.l + (l - floor.l) * kept,
                c: floor.c + (c - floor.c) * kept,
                h: floor.h,
            }
            .rgba(255)
        })
        .find(|&shell| holds(shell))
        .unwrap_or(canvas)
}

/// The near-black text of `fill`'s hue that reads on it where white does not.
pub(crate) fn ink_of(fill: Rgba) -> Rgba {
    let tone = fill.oklch();
    Oklch {
        l: 0.16,
        c: tone.c.min(0.03),
        h: tone.h,
    }
    .rgba(255)
}

pub(crate) fn carrying_white(source: Rgba, ratio: f64) -> Rgba {
    let Oklch { c, h, .. } = source.oklch();
    at_contrast(h, c, ratio, WHITE, false)
}

pub(crate) fn seed_solid(seed: Rgba, dark: bool) -> Rgba {
    if seed.oklch().l >= LIGHT_SEED {
        seed
    } else if dark {
        carrying_white(seed, SOLID_WHITE)
    } else if contrast(WHITE, seed) >= 4.5 {
        seed
    } else {
        carrying_white(seed, 4.5)
    }
}

pub(crate) fn solid_ink(fill: Rgba, need: f64) -> Rgba {
    if contrast(WHITE, fill) >= need {
        WHITE
    } else {
        ensure_contrast(ink_of(fill), fill, need)
    }
}

/// The tone of this hue and chroma that stands `ratio` off `surface`, by bisection in lightness.
pub(crate) fn at_contrast(h: f64, c: f64, ratio: f64, surface: Rgba, dark: bool) -> Rgba {
    let edge = surface.oklch().l;
    let (mut low, mut high) = if dark { (edge, 1.0) } else { (0.0, edge) };
    for _ in 0..40 {
        let mid = (low + high) / 2.0;
        let passes = contrast(Oklch { l: mid, c, h }.rgba(255), surface) >= ratio;
        if dark == passes {
            high = mid;
        } else {
            low = mid;
        }
    }
    Oklch {
        l: if dark { high } else { low },
        c,
        h,
    }
    .rgba(255)
}

/// `color` moved in OKLCH lightness toward `end`, as little as `passes` allows, or all the way
/// when nothing short of it passes. Alpha is kept.
pub(crate) fn away(color: Rgba, end: f64, passes: impl Fn(Rgba) -> bool) -> Rgba {
    let tone = color.oklch();
    let at = |l: f64| Oklch { l, ..tone }.rgba(color.0[3]);
    if !passes(at(end)) {
        return at(end);
    }
    let (mut near, mut far) = (tone.l, end);
    for _ in 0..40 {
        let mid = (near + far) / 2.0;
        if passes(at(mid)) {
            far = mid;
        } else {
            near = mid;
        }
    }
    at(far)
}

/// One palette being filled in. `written` marks what the pack set; `locked` marks roles
/// explicitly pinned in `high-contrast-*`; `strong` builds against the high-contrast thresholds;
/// `movable` lets unlocked high-contrast roles move to carry their text.
pub(crate) struct Build<'a> {
    pub palette: &'a mut [Rgba; ROLE_COUNT],
    pub written: [bool; ROLE_COUNT],
    pub locked: [bool; ROLE_COUNT],
    pub dark: bool,
    pub normal_solid: Rgba,
    pub strong: bool,
    pub movable: bool,
    /// Whether the series are parted for color-blind readers, which is most of the work.
    pub parted: bool,
    /// The app colors drawn on the overlay, with what each needs there.
    pub own: &'a [(Rgba, f64)],
}

impl Build<'_> {
    fn get(&self, role: Role) -> Rgba {
        self.palette[role as usize]
    }

    fn has(&self, role: Role) -> bool {
        self.written[role as usize]
    }

    fn is_locked(&self, role: Role) -> bool {
        self.locked[role as usize]
    }

    /// Whether `role` stays as the pack wrote it. High contrast is made from the pack's colors, so
    /// there one gives way too, unless it is written for that look.
    fn stays(&self, role: Role) -> bool {
        self.has(role) && !(self.strong && !self.is_locked(role))
    }

    fn put(&mut self, role: Role, color: Rgba) {
        if !self.has(role) {
            self.palette[role as usize] = color;
        }
    }

    fn need(&self, ratio: f32) -> f64 {
        if self.strong {
            crate::boosted(ratio)
        } else {
            f64::from(ratio)
        }
    }

    fn pick(&self, values: [f64; 2]) -> f64 {
        values[usize::from(self.dark)]
    }

    /// Every derived role the pack left out.
    pub(crate) fn run(&mut self, seed: Rgba, sides: &Sides) {
        self.shell();
        // The floor of a page shown as a sheet: what is derived is fitted to it.
        self.overlay();
        self.accent(seed);
        let tint = Tint::Chroma(self.pick(STATUS_TINT));
        for [status, on, soft, mark] in STATUSES {
            self.family(
                status,
                on,
                soft,
                mark,
                tint,
                self.movable && !self.is_locked(status),
            );
        }
        // Before the solids, info and the knob are taken from the colors it moves.
        self.text_on_tints();
        self.accent_solid(sides);
        let danger = self.get(Role::Danger);
        self.solid(
            [Role::Danger, Role::OnDanger],
            [Role::DangerSolid, Role::OnDangerSolid],
            danger,
        );
        for (solid, hover, pressed) in SHADES {
            let [over, down] = self.shade(solid);
            self.palette[hover as usize] = over;
            self.palette[pressed as usize] = down;
        }
        // The thumb must stand off the final track, including any move for the pressed state.
        if !self.stays(Role::Knob)
            && contrast(self.get(Role::Knob), self.get(Role::AccentSolid)) < self.need(3.0)
        {
            self.palette[Role::Knob as usize] = self.get(Role::OnAccentSolid);
        }
        self.info(seed);
        self.categorical(seed, sides);
        self.neutral_soft();
        self.late_text_on_tints();
        self.series_text();
        self.line_on_tints();
        self.surface_lines();
    }

    /// Under high contrast each text role reads 7:1 on the tints Liuli draws it on: soft fills, the
    /// sunken well, the overlay, `text/6`/`text/12` washes and a hovered row of the shell. The text
    /// moves first; a soft fill gives way toward its floor only when the text has reached black or
    /// white.
    fn text_on_tints(&mut self) {
        if !(self.strong && self.movable) {
            return;
        }
        let text = crate::boosted(4.5);
        let mut washes = self.washes().to_vec();
        washes.push(self.wash(0x0f, Role::Shell));
        let statuses = [Role::SuccessSoft, Role::WarningSoft, Role::DangerSoft];
        for (role, grounds, washed) in [
            (
                Role::TextMuted,
                &[Role::SurfaceSunken, Role::AccentSoft][..],
                true,
            ),
            (Role::Accent, &statuses[..], true),
            (Role::Accent, &[Role::SurfaceOverlay][..], false),
            (
                Role::Danger,
                &[Role::DangerSoft, Role::Canvas, Role::Surface][..],
                false,
            ),
            (Role::Success, &[Role::SuccessSoft][..], false),
        ] {
            self.hold(
                role,
                grounds,
                if washed { &washes } else { &[] },
                true,
                text,
            );
        }
    }

    /// The tints made after the accent family: info's soft fill gives way to the accent on it,
    /// and a strong edge stands off the well.
    fn late_text_on_tints(&mut self) {
        if !(self.strong && self.movable) {
            return;
        }
        let text = crate::boosted(4.5);
        self.hold(Role::Accent, &[Role::InfoSoft], &[], false, text);
        self.hold(
            Role::LineStrong,
            &[Role::SurfaceSunken],
            &[],
            true,
            crate::boosted(3.0),
        );
    }

    /// Each series as the color of text: moved in lightness alone, as far as it reads on a code
    /// block's wash and on the tints of its lines.
    fn series_text(&mut self) {
        let need = self.need(4.5);
        let surface = self.get(Role::Surface);
        let mut grounds = self.washes()[..2].to_vec();
        for soft in [Role::AccentSoft, Role::SuccessSoft, Role::DangerSoft] {
            grounds.push(over(self.get(soft), surface));
        }
        let reads = |color: Rgba| {
            grounds
                .iter()
                .all(|&ground| contrast(color, ground) >= need)
        };
        for series in CHARTS {
            let color = self.get(series);
            let text = if reads(color) {
                color
            } else {
                away(color, if self.dark { 1.0 } else { 0.0 }, reads)
            };
            self.put(series.as_text(), text);
        }
    }

    /// `text/6` over surface and canvas, and `text/12` over surface.
    fn washes(&self) -> [Rgba; 3] {
        [
            self.wash(0x0f, Role::Surface),
            self.wash(0x0f, Role::Canvas),
            self.wash(0x1f, Role::Surface),
        ]
    }

    fn wash(&self, alpha: u8, floor: Role) -> Rgba {
        let Rgba([r, g, b, _]) = self.get(Role::Text);
        over(Rgba([r, g, b, alpha]), self.get(floor))
    }

    /// Holds `role` `need` off each ground. With `moves`, it goes away from them, as far as black or
    /// white; a soft ground it still misses then fades toward the surface. A role or a soft fill
    /// the pack wrote as a derived role stays as written.
    fn hold(&mut self, role: Role, grounds: &[Role], washes: &[Rgba], moves: bool, need: f64) {
        let floor = self.get(Role::Surface);
        let mut all: Vec<Rgba> = grounds
            .iter()
            .map(|&ground| over(self.get(ground), floor))
            .collect();
        all.extend_from_slice(washes);
        let passes = |color: Rgba| all.iter().all(|&ground| contrast(color, ground) >= need);
        let fixed = |me: &Self, role: Role| {
            me.is_locked(role) || (me.has(role) && role.tier() == crate::Tier::Derived)
        };
        let color = self.get(role);
        if passes(color) {
            return;
        }
        if moves && !fixed(self, role) {
            // A color with solids keeps room for their hover and pressed steps.
            let room = if matches!(role, Role::Accent | Role::Danger) {
                2.0 * SHADE_STEP + 0.01
            } else {
                0.0
            };
            let mut end = if self.dark { 1.0 - room } else { room };
            let tone = color.oklch();
            let last = Oklch { l: end, ..tone }.rgba(255);
            // Reading on a ground that cannot give way comes before that room.
            if grounds.iter().any(|&ground| {
                !SOFT_FILLS.contains(&ground)
                    && contrast(last, over(self.get(ground), floor)) < need
            }) {
                end = if self.dark { 1.0 } else { 0.0 };
            }
            let toward = if self.dark { 1.0 } else { -1.0 };
            if (end - tone.l) * toward > 0.0 {
                self.palette[role as usize] = away(color, end, passes);
            }
        }
        let text = self.get(role);
        if self.is_locked(role) && contrast(text, floor) < need {
            return;
        }
        for &ground in grounds {
            if !SOFT_FILLS.contains(&ground) || fixed(self, ground) {
                continue;
            }
            let fill = self.get(ground);
            if contrast(text, over(fill, floor)) >= need {
                continue;
            }
            // Lighter in light, darker in dark: the tint fades toward the floor until the text reads.
            let end = if self.dark { 0.0 } else { 1.0 };
            let faded = away(fill, end, |candidate| {
                contrast(text, over(candidate, floor)) >= need
            });
            self.palette[ground as usize] = faded;
        }
    }

    /// Under high contrast a separator stands 3:1 off every ground it is drawn on: the floors,
    /// each soft fill and a `text/8` wash laid over surface or canvas. Moves only a boosted line.
    fn line_on_tints(&mut self) {
        if !(self.strong && self.movable) || self.is_locked(Role::Line) {
            return;
        }
        let floors = [Role::Surface, Role::Canvas, Role::SurfaceSunken].map(|role| self.get(role));
        let text = self.get(Role::Text);
        let mut grounds: Vec<Rgba> = floors.to_vec();
        for floor in [self.get(Role::Surface), self.get(Role::Canvas)] {
            for soft in SOFT_FILLS {
                grounds.push(over(self.get(soft), floor));
            }
            grounds.push(over(Rgba([text.0[0], text.0[1], text.0[2], 0x14]), floor));
        }
        let need = crate::boosted(1.2);
        let passes = |line: Rgba| grounds.iter().all(|&ground| contrast(line, ground) >= need);
        let line = self.get(Role::Line);
        if passes(line) {
            return;
        }
        // Away from the grounds, by bisection in OKLCH lightness: darker in light, lighter in dark.
        let tone = line.oklch();
        let (mut near, mut far) = (tone.l, if self.dark { 1.0 } else { 0.0 });
        for _ in 0..40 {
            let mid = (near + far) / 2.0;
            if passes(Oklch { l: mid, ..tone }.rgba(255)) {
                far = mid;
            } else {
                near = mid;
            }
        }
        self.palette[Role::Line as usize] = Oklch { l: far, ..tone }.rgba(255);
    }

    /// The roles each lifted surface hands its contents: a line, or `danger` as text, keeps the
    /// contrast it has on `surface`, at least its floor, so a divider or a destructive label on a
    /// dialog or menu reads as it does in the page. Light surfaces that equal `surface` keep the
    /// role itself.
    fn surface_lines(&mut self) {
        let home = self.get(Role::Surface);
        for (base_role, floor, strong_floor) in [
            (Role::Line, 1.3, 3.0),
            (Role::LineStrong, 3.0, 3.0),
            (Role::Danger, 4.5, crate::boosted(4.5)),
        ] {
            let base = self.get(base_role);
            let floor = if self.strong { strong_floor } else { floor };
            let want = contrast(base, home).max(floor);
            let targets = match base_role {
                Role::Line => [
                    (Role::SurfaceRaised, Role::LineOnRaised),
                    (Role::SurfaceOverlay, Role::LineOnOverlay),
                ],
                Role::LineStrong => [
                    (Role::SurfaceRaised, Role::LineStrongOnRaised),
                    (Role::SurfaceOverlay, Role::LineStrongOnOverlay),
                ],
                _ => [
                    (Role::SurfaceRaised, Role::DangerOnRaised),
                    (Role::SurfaceOverlay, Role::DangerOnOverlay),
                ],
            };
            for (surface, target) in targets {
                let ground = self.get(surface);
                // A hair less than on `surface` is the same line, but never less than the floor.
                let color = if contrast(base, ground) >= (want - 0.005).max(floor) {
                    base
                } else {
                    let tone = base.oklch();
                    at_contrast(tone.h, tone.c, want, ground, self.dark)
                };
                self.put(target, color);
            }
        }
    }

    /// The theme's own neutral at tone 10 in light and 90 in dark, at 10 % and 20 %, its alpha
    /// raised only as far as it stands off every floor; high contrast keeps the same tint.
    fn neutral_soft(&mut self) {
        let floors = [
            Role::Surface,
            Role::SurfaceSunken,
            Role::SurfaceRaised,
            Role::Canvas,
            Role::SurfaceOverlay,
        ]
        .map(|role| self.get(role));
        let edge = crate::CONTRAST
            .iter()
            .filter(|(role, ..)| *role == Role::NeutralSoft)
            .map(|&(.., ratio)| f64::from(ratio))
            .fold(1.0, f64::max);
        let neutral = self.get(Role::Canvas).oklch();
        let Rgba([r, g, b, _]) = tone(neutral, self.pick([10.0, 90.0]));
        let fill = |alpha: u8| Rgba([r, g, b, alpha]);
        let mut alpha = (self.pick([0.10, 0.20]) * 255.0).round() as u8;
        while alpha < u8::MAX
            && !floors
                .iter()
                .all(|&floor| contrast(over(fill(alpha), floor), floor) >= edge)
        {
            alpha += 1;
        }
        self.put(Role::NeutralSoft, fill(alpha));
    }

    /// The ground around pages, as far off `canvas` as the colors already placed on it allow. The
    /// accent and the focus ring count only when written: derived ones are fitted to the shell.
    fn shell(&mut self) {
        let derived = |ink| matches!(ink, Role::Accent | Role::Focus);
        let inks: Vec<(Rgba, f64)> = CONTRAST
            .iter()
            .filter(|&&(ink, ground, _)| ground == Role::Shell && (!derived(ink) || self.has(ink)))
            .map(|&(ink, _, ratio)| (self.get(ink), self.need(ratio)))
            .collect();
        let ground = shell(self.get(Role::Canvas), self.dark, |ground| {
            inks.iter()
                .all(|&(ink, need)| contrast(over(ink, ground), ground) >= need)
        });
        self.put(Role::Shell, ground);
    }

    fn accent(&mut self, seed: Rgba) {
        let tone = seed.oklch();
        // Links and text buttons are accent text, so it reads as text on every ground it is held to.
        let grounds: Vec<Rgba> = CONTRAST
            .iter()
            .filter(|(ink, ..)| *ink == Role::Accent)
            // Under high contrast it is held to the overlay with the other text, below.
            .filter(|(_, ground, _)| !(self.strong && *ground == Role::SurfaceOverlay))
            .map(|&(_, ground, _)| self.get(ground))
            .collect();
        let off = self.need(4.5);
        if self.has(Role::Accent) {
            let (_, on) = self.pair(self.get(Role::Accent), Role::OnAccent, &[], false);
            self.put(Role::OnAccent, on);
        } else {
            let start = seeded(seed, &grounds, off, self.dark);
            let (accent, on) = self.pair(start, Role::OnAccent, &grounds, true);
            self.put(Role::Accent, accent);
            self.put(Role::OnAccent, on);
        }
        self.put(
            Role::AccentSoft,
            self.soft(
                tone.h,
                Tint::Chroma(tone.c * self.pick(SEED_TINT)),
                SOFT_STEP,
            ),
        );
        let on_soft = Oklch {
            l: if self.dark { 0.88 } else { 0.4 },
            c: tone.c * 0.9,
            h: tone.h,
        }
        .rgba(255);
        let on_soft = if self.has(Role::OnAccentSoft) {
            self.get(Role::OnAccentSoft)
        } else {
            on_soft
        };
        if !self.stays(Role::OnAccentSoft) {
            self.palette[Role::OnAccentSoft as usize] =
                ensure_contrast(on_soft, self.get(Role::AccentSoft), self.need(4.5));
        }
        // The accent is lifted off the overlay later under high contrast, where the ring needs less.
        let overlay = self.get(Role::SurfaceOverlay);
        let ring = ensure_contrast(self.get(Role::Accent), overlay, self.need(3.0));
        self.put(Role::Focus, ring);
    }

    /// `fill` and the text that reads on it: white or a near-black ink of the fill's hue,
    /// whichever stands further off. A fill that may move does so until the text reads and it
    /// still stands off `grounds`; one that may not leaves the text to move.
    fn pair(&self, fill: Rgba, on: Role, grounds: &[Rgba], movable: bool) -> (Rgba, Rgba) {
        let need = self.need(4.5);
        if self.has(on) {
            let text = self.get(on);
            let fill = if movable {
                ensure_contrast(fill, text, need)
            } else {
                fill
            };
            return (fill, text);
        }
        let ink = ink_of(fill);
        let mut texts = [WHITE, ink];
        if contrast(ink, fill) > contrast(WHITE, fill) * WHITE_BIAS {
            texts.swap(0, 1);
        }
        if !movable {
            let moved = texts.map(|text| ensure_contrast(text, fill, need));
            let reads = moved.into_iter().find(|&text| contrast(text, fill) >= need);
            return (fill, reads.unwrap_or(moved[0]));
        }
        let off = self.need(3.0);
        let tries = texts.map(|text| (ensure_contrast(fill, text, need), text));
        tries
            .into_iter()
            .find(|&(moved, text)| {
                contrast(text, moved) >= need
                    && grounds.iter().all(|&ground| contrast(moved, ground) >= off)
            })
            .unwrap_or(tries[0])
    }

    fn accent_solid(&mut self, sides: &Sides) {
        let need = self.need(4.5);
        self.put(Role::AccentSolid, self.normal_solid);
        let fill = self.get(Role::AccentSolid);
        self.put(Role::OnAccentSolid, solid_ink(fill, need));
        if !self.strong || self.is_locked(Role::AccentSolid) || self.is_locked(Role::OnAccentSolid)
        {
            return;
        }

        let look = usize::from(self.dark);
        let grounds = [self.get(Role::Surface), self.get(Role::Canvas)];
        let minimum = [sides.surface[look], sides.canvas[look]]
            .map(|ground| contrast(self.normal_solid, ground).max(3.0));
        let shows = |color| {
            grounds
                .into_iter()
                .zip(minimum)
                .all(|(ground, floor)| contrast(color, ground) >= floor)
        };
        let ink = self.get(Role::OnAccentSolid);
        if shows(fill) && solid_reads(fill, ink, &grounds, need) {
            return;
        }

        // A very dark or pale control can stand out even more than the boosted link.
        let accent = self.get(Role::Accent);
        let fill = if shows(accent) {
            accent
        } else {
            away(accent, self.pick([0.0, 1.0]), shows)
        };
        let ink = self.get(Role::OnAccent);
        self.palette[Role::AccentSolid as usize] = fill;
        self.palette[Role::OnAccentSolid as usize] = if contrast(ink, fill) >= need {
            ink
        } else {
            solid_ink(fill, need)
        };
    }

    /// Hover and pressed fills of `solid`: deeper, or lighter where deeper would leave its label
    /// hard to read. A derived solid moves to carry white first, so a derived press always deepens.
    /// A written one neither way holds keeps the deeper states and [`crate::check`] refuses it.
    fn shade(&mut self, solid: Role) -> [Rgba; 2] {
        let need = self.need(4.5);
        let on = if solid == Role::AccentSolid {
            Role::OnAccentSolid
        } else {
            Role::OnDangerSolid
        };
        let (fill, label) = (self.get(solid), self.get(on));
        // High contrast steps away from the ink, so a press never lowers it; otherwise a press deepens.
        let lighter = self.strong && label.oklch().l < 0.5;
        let first = states(fill, lighter);
        let grounds = [self.get(Role::Surface), self.get(Role::Canvas)];
        let shows = |shade: Rgba| {
            grounds
                .iter()
                .all(|&ground| contrast(shade, ground) + 1e-9 >= contrast(fill, ground).min(3.0))
        };
        // Under high contrast the label of a written fill may still be short of it.
        let reads = !self.strong || contrast(label, fill) >= need;
        if reads
            && first.iter().all(|&shade| contrast(label, shade) >= need)
            && (!lighter || shows(first[1]))
        {
            return first;
        }
        let deeper = states(fill, false);
        let movable = !self.stays(solid) && !self.stays(on);
        if movable && label == WHITE {
            let fill = carrying_white(fill, need.max(SOLID_WHITE));
            self.palette[solid as usize] = fill;
            return states(fill, false);
        }
        if (reads || !movable)
            && let Ok(shades) = shade_states(fill, label, &grounds, need)
        {
            return shades;
        }
        if movable
            && let Some(adjusted) = nearest_passing(fill, label, &grounds, need)
            && let Ok(shades) = shade_states(adjusted, label, &grounds, need)
        {
            self.palette[solid as usize] = adjusted;
            return shades;
        }
        deeper
    }

    /// The fill of a control and its text. In light the plain role is already that; in dark, where
    /// the plain role is a pastel for text and rings, a fill at `source`'s hue and chroma, as light
    /// as white on it allows. Dark high contrast keeps the pastel with its dark text: white cannot
    /// reach 7:1 on a fill that still stands 3:1 off the dark surfaces.
    fn solid(&mut self, [plain, on_plain]: [Role; 2], [solid, on_solid]: [Role; 2], source: Rgba) {
        if (!self.dark || self.strong) && !self.has(solid) && !self.has(on_solid) {
            self.put(solid, self.get(plain));
            self.put(on_solid, self.get(on_plain));
            return;
        }
        let fill = if self.has(solid) {
            self.get(solid)
        } else if self.dark {
            carrying_white(source, self.need(4.5).max(SOLID_WHITE))
        } else {
            self.get(plain)
        };
        self.put(solid, fill);
        self.put(on_solid, solid_ink(fill, self.need(4.5)));
    }

    /// A tint `step` off the surface in lightness, moved back toward it until text reads on it.
    fn soft(&self, h: f64, tint: Tint, step: [f64; 2]) -> Rgba {
        let (text, need) = (self.get(Role::Text), self.need(4.5));
        let at = |l: f64| {
            let c = match tint {
                Tint::Chroma(c) => c,
                Tint::Share(share) => share * Oklch { l, c: 0.4, h }.rgba(255).oklch().c,
            };
            Oklch { l, c, h }.rgba(255)
        };
        let mut l = self.get(Role::Surface).oklch().l + self.pick(step);
        let mut color = at(l);
        for _ in 0..100 {
            if contrast(text, color) >= need {
                break;
            }
            l -= self.pick(step).signum() * 0.005;
            color = at(l);
        }
        color
    }

    /// A status color as a dot or shape. In light a fuller, lighter tone, so it reads as its
    /// color and not as brown; in dark the status tone is already that.
    fn mark(&self, status: Rgba) -> Rgba {
        let (surface, off) = (self.get(Role::Surface), self.need(3.0));
        let tone = status.oklch();
        let start = if self.dark {
            ensure_contrast(status, surface, off)
        } else {
            let chroma = (tone.c * 1.05).max(0.145);
            at_contrast(tone.h, chroma, off.max(3.7), surface, false)
        };
        let mark = ensure_contrast(start, self.get(Role::SurfaceSunken), off);
        ensure_contrast(mark, self.get(Role::SurfaceOverlay), off)
    }

    /// The text, soft fill and mark of a status color. The warning fill is a yellow whatever
    /// the seed.
    fn family(
        &mut self,
        status: Role,
        on: Role,
        soft: Role,
        mark: Role,
        tint: Tint,
        movable: bool,
    ) {
        let mut grounds = vec![self.get(Role::Surface)];
        if status.under(Role::SurfaceOverlay) == status {
            grounds.push(self.get(Role::SurfaceOverlay));
        }
        let (fill, text) = self.pair(self.get(status), on, &grounds, movable);
        self.palette[status as usize] = fill;
        self.put(on, text);
        let h = fill.oklch().h;
        let tinted = if status == Role::Warning {
            self.soft(
                held(h, WARNING_BAND),
                Tint::Share(self.pick(WARNING_SHARE)),
                WARNING_STEP,
            )
        } else {
            self.soft(h, tint, STATUS_STEP)
        };
        self.put(soft, tinted);
        self.put(mark, self.mark(fill));
    }

    /// A fixed blue at the accent's lightness and chroma; an accent that is itself that blue
    /// lends its family, since two blues would not read as two meanings.
    fn info(&mut self, seed: Rgba) {
        let (surface, off) = (self.get(Role::Surface), self.need(3.0));
        if !self.has(Role::Info) {
            if hue_of(seed).is_some_and(|hue| apart(hue, INFO_HUE) < NEAR) {
                let accent = self.get(Role::Accent);
                self.put(Role::Info, accent);
                self.put(Role::OnInfo, self.get(Role::OnAccent));
                self.put(Role::InfoSoft, self.get(Role::AccentSoft));
                let mark = ensure_contrast(accent, surface, off);
                let mark = ensure_contrast(mark, self.get(Role::SurfaceSunken), off);
                self.put(
                    Role::InfoMark,
                    ensure_contrast(mark, self.get(Role::SurfaceOverlay), off),
                );
                return;
            }
            let accent = self.get(Role::Accent).oklch();
            let blue = Oklch {
                // A gray accent would leave a gray notice.
                c: accent.c.max(0.1),
                h: INFO_HUE,
                ..accent
            }
            .rgba(255);
            let blue = ensure_contrast(blue, surface, off);
            self.palette[Role::Info as usize] =
                ensure_contrast(blue, self.get(Role::SurfaceOverlay), off);
        }
        let tint = Tint::Chroma(self.get(Role::Info).oklch().c * self.pick(SEED_TINT));
        let movable = (self.movable && !self.is_locked(Role::Info)) || !self.has(Role::Info);
        self.family(
            Role::Info,
            Role::OnInfo,
            Role::InfoSoft,
            Role::InfoMark,
            tint,
            movable,
        );
    }

    /// The overlay moves away from the text read on it until that text reads, with room for the
    /// ground of marked text between them, and from each color the pack wrote until that shows on it.
    fn overlay(&mut self) {
        if self.is_locked(Role::SurfaceOverlay) {
            return;
        }
        let mut overlay = self.get(Role::SurfaceOverlay);
        let surface = self.get(Role::Surface);
        let texts = [Role::Text, Role::TextMuted, Role::TextFaint];
        let mut inks: Vec<(Rgba, f64)> = Vec::new();
        for &(role, ground, ratio) in CONTRAST {
            if ground != Role::SurfaceOverlay {
                continue;
            }
            let (ink, need) = (self.get(role), self.need(ratio));
            if texts.contains(&role) {
                inks.push((ink, need));
            } else if self.has(role) && ink.0[3] == 255 && contrast(ink, surface) >= need {
                // One that misses on surface as well is its author's to change.
                inks.push((ink, need));
            }
        }
        let own = self.own.iter().copied();
        inks.extend(own.filter(|&(ink, need)| ink.0[3] == 255 && contrast(ink, surface) >= need));
        let text = self.get(Role::Text);
        if !self.has(Role::Selection) && contrast(text, surface) >= MARKED_ROOM {
            inks.push((text, MARKED_ROOM));
        }
        for (ink, need) in inks {
            let mut tone = overlay.oklch();
            let step = if overlay.luminance() >= ink.luminance() {
                0.005
            } else {
                -0.005
            };
            // One nothing reads on is walked to its end at once.
            let end = if step > 0.0 { 1.0 } else { 0.0 };
            let last = Oklch { l: end, ..tone }.rgba(255);
            if contrast(ink, overlay) < need && contrast(ink, last) < need {
                overlay = last;
                continue;
            }
            while contrast(ink, overlay) < need && tone.l > 0.0 && tone.l < 1.0 {
                tone.l = (tone.l + step).clamp(0.0, 1.0);
                overlay = tone.rgba(255);
            }
        }
        self.put(Role::SurfaceOverlay, overlay);
    }

    fn categorical(&mut self, seed: Rgba, sides: &Sides) {
        let (surface, off) = (self.get(Role::Surface), self.need(3.0));
        let accents = [0, 1].map(|side| {
            let grounds = [sides.surface[side], sides.canvas[side]];
            seeded(seed, &grounds, 4.5, side == 1)
        });
        let seed = seed.oklch();
        // The first hue is no stronger than the accent it follows.
        let first = swatch(
            [seed.h; 2],
            HUE_ACCENT.chroma.map(|chroma| chroma.min(seed.c)),
            HUE_ACCENT.ratio,
        );
        let neutral = swatch(
            sides.muted.map(|muted| muted.oklch().h),
            HUE_NEUTRAL.chroma,
            HUE_NEUTRAL.ratio,
        );
        let fixed = [&first, &neutral].map(|swatch| tones(swatch, sides.surface));
        let hues = spread(
            &HUES,
            &HUE_SPARES,
            &fixed,
            &sides.statuses,
            sides.surface,
            CROWDED[0],
        );
        // Series do not give way to a status: a chart is its own context.
        let series = spread(
            &SERIES,
            &SERIES_SPARES,
            &[accents],
            &[],
            sides.surface,
            CROWDED[1],
        );
        let muted = self.get(Role::TextMuted).oklch().h;
        for (index, (hue, soft)) in HUE_ROLES.into_iter().enumerate() {
            let (angle, swatch, tint) = match index {
                0 => (seed.h, &first, HUE_TINT),
                7 => (muted, &HUE_NEUTRAL, NEUTRAL_TINT),
                _ => (self.pick(hues[index - 1].angle), &hues[index - 1], HUE_TINT),
            };
            let chroma = self.pick(swatch.chroma);
            // A hue the pack wrote tints its own fill.
            let tinted = if self.has(hue) {
                self.get(hue).oklch().h
            } else {
                angle
            };
            self.put(
                soft,
                self.soft(tinted, Tint::Chroma(self.pick(tint).min(chroma)), SOFT_STEP),
            );
            let ratio = self.pick(swatch.ratio).max(off);
            let color = if self.has(hue) {
                self.get(hue)
            } else {
                at_contrast(angle, chroma, ratio, surface, self.dark)
            };
            let color = [Role::SurfaceSunken, soft, Role::SurfaceOverlay]
                .iter()
                .fold(color, |color, &ground| {
                    ensure_contrast(color, self.get(ground), off)
                });
            if !self.stays(hue) {
                self.palette[hue as usize] = color;
            }
        }
        self.put(Role::Chart1, self.get(Role::Accent));
        for (index, role) in SERIES_ROLES.into_iter().enumerate() {
            let swatch = series[index];
            let ratio = self.pick(swatch.ratio).max(off);
            let (angle, chroma) = (self.pick(swatch.angle), self.pick(swatch.chroma));
            let color = at_contrast(angle, chroma, ratio, surface, self.dark);
            self.put(role, ensure_contrast(color, self.get(Role::Canvas), off));
        }
        let chroma: Vec<f64> = series
            .iter()
            .map(|swatch| self.pick(swatch.chroma))
            .collect();
        if self.parted {
            self.part_series(&chroma, &[Role::Surface, Role::Canvas], off);
        }
        // From there only what does not show on the overlay moves, and what it then reads as.
        let overlay = self.get(Role::SurfaceOverlay);
        let set = CHARTS.map(|role| self.get(role));
        let mut lifted = false;
        for role in SERIES_ROLES {
            let color = self.get(role);
            if !self.has(role) && contrast(color, overlay) < off {
                self.put(role, ensure_contrast(color, overlay, off));
                lifted = true;
            }
        }
        if self.parted && lifted {
            let grounds = [Role::Surface, Role::Canvas, Role::SurfaceOverlay];
            let most = self.pick(SERIES_REACH) + SERIES_STRETCH;
            let home = CHARTS.map(|role| Reading::of(self.get(role)));
            let mut family = Series::at(home, set.map(Reading::of));
            if family.settled() {
                return;
            }
            family.steps = self.steps_of_series(&home, &chroma, &grounds, off, most);
            match family.nearest(&self.free_series()) {
                Some(series) => self.put_series(series),
                None => self.part_series(&chroma, &grounds, off),
            }
        }
    }

    /// The series the pack did not write. The first is the accent and stays as well.
    fn free_series(&self) -> Vec<usize> {
        (1..CHARTS.len())
            .filter(|&at| !self.has(CHARTS[at]))
            .collect()
    }

    fn put_series(&mut self, series: [Reading; 8]) {
        for (role, one) in CHARTS.into_iter().zip(series) {
            self.put(role, one.color);
        }
    }

    /// The steps in lightness each of the series at `home` may take, the nearest first: `off` its
    /// grounds and at most `most` off the first of them.
    fn steps_of_series(
        &self,
        home: &[Reading; 8],
        chroma: &[f64],
        grounds: &[Role],
        off: f64,
        most: f64,
    ) -> Vec<Vec<Reading>> {
        let grounds: Vec<Rgba> = grounds.iter().map(|&role| self.get(role)).collect();
        let first = if self.dark { 1.0 } else { -1.0 };
        let of = |(at, one): (usize, &Reading)| {
            let tone = Oklch {
                c: if at == 0 { 0.0 } else { chroma[at - 1] },
                ..one.color.oklch()
            };
            (1..=30)
                .flat_map(|step| [first, -first].map(|sign| tone.l + sign * f64::from(step) * 0.01))
                .filter(|l| (0.0..1.0).contains(l))
                .map(|l| Oklch { l, ..tone }.rgba(255))
                .filter(|&color| {
                    grounds.iter().all(|&ground| contrast(color, ground) >= off)
                        && contrast(color, grounds[0]) <= most
                })
                .map(Reading::of)
                .collect()
        };
        home.iter().enumerate().map(of).collect()
    }

    /// Moves the series a red- or green-blind reader takes for another in lightness alone, each as
    /// little as it takes. The first is the accent and a written one its author's: they stay.
    fn part_series(&mut self, chroma: &[f64], grounds: &[Role], off: f64) {
        let free = self.free_series();
        let most = self.pick(SERIES_REACH);
        let home = CHARTS.map(|role| Reading::of(self.get(role)));
        let mut family = Series::at(home, home);
        if family.least(&home) >= SEEN_APART {
            return;
        }
        family.steps = self.steps_of_series(&home, chroma, grounds, off, most);
        let last_first: Vec<usize> = free.iter().rev().copied().collect();
        let mut best = (family.least(&home), home);
        // One series at a time first: that moves the fewest.
        for (along, stretch) in [(false, false), (true, false), (true, true)] {
            if stretch && best.0 < SEEN_APART {
                let most = most + SERIES_STRETCH;
                family.steps = self.steps_of_series(&home, chroma, grounds, off, most);
            }
            for order in [&last_first, &free] {
                if best.0 >= SEEN_APART {
                    break;
                }
                let parted = family.part(order, along);
                let least = family.least(&parted);
                if least > best.0 {
                    best = (least, parted);
                }
            }
        }
        self.put_series(best.1);
    }
}

/// The categorical series while they are parted: where each stands, and where it may move to,
/// nearest first.
struct Series {
    home: [Reading; 8],
    /// How far two stay apart at least: as the family set them, or clear of each other.
    set: [[f64; 8]; 8],
    steps: Vec<Vec<Reading>>,
}

impl Series {
    /// The series at `home` that keep the gaps of `set`, before they have steps to take.
    fn at(home: [Reading; 8], set: [Reading; 8]) -> Self {
        let set = set.map(|one| set.map(|other| one.gap(&other).min(CROWDED[1]) - 0.01));
        Self {
            home,
            set,
            steps: Vec::new(),
        }
    }

    /// Whether `one` in place `at` and `other` in place `beside` read as two, for every reader.
    fn apart(&self, (at, one): (usize, &Reading), (beside, other): (usize, &Reading)) -> bool {
        one.seen_gap(other) >= SEEN_APART && self.clear((at, one), (beside, other))
    }

    /// Whether the two stand no closer than the family set them, or clear of each other.
    fn clear(&self, (at, one): (usize, &Reading), (beside, other): (usize, &Reading)) -> bool {
        one.gap(other) >= self.set[at][beside]
    }

    /// Whether every two read apart where they stand.
    fn settled(&self) -> bool {
        (0..self.home.len()).all(|at| {
            (0..at).all(|beside| {
                let (one, other) = (&self.home[at], &self.home[beside]);
                one.seen_gap(other) >= SEEN_APART
                    && one.gap(other) >= self.set[at][beside].min(CROWDED[0])
            })
        })
    }

    fn least(&self, series: &[Reading; 8]) -> f64 {
        (0..series.len())
            .map(|at| nearest_seen(&series[at], at, series))
            .fold(f64::INFINITY, f64::min)
    }

    /// The series nearest `home` of which every two read apart: the least sum of squared moves,
    /// so that none goes far where several can give way a little.
    fn nearest(&self, free: &[usize]) -> Option<[Reading; 8]> {
        // Where no family has that room, one that stands closer will do.
        let tries = [CROWDED[0], SERIES_LEAST].map(|gap| [0.08, 0.16, 0.3].map(|by| (gap, by)));
        tries.into_iter().flatten().find_map(|(least, reach)| {
            let choices: Vec<Vec<(f64, Reading)>> = (0..self.home.len())
                .map(|at| {
                    let home = self.home[at];
                    let steps = self.steps[at].iter().filter(|_| free.contains(&at));
                    let moved = steps.map(|&one| ((one.lightness() - home.lightness()).abs(), one));
                    std::iter::once((0.0, home))
                        .chain(moved.filter(|(by, _)| *by <= reach + 0.002))
                        .map(|(by, one)| (by * by, one))
                        .collect()
                })
                .collect();
            let fits = |at: usize, one: &Reading, beside: usize| {
                let stay = !free.contains(&at) && !free.contains(&beside);
                let set = self.set[at][beside].min(least);
                let bit = |(place, (_, other)): (usize, &(f64, Reading))| {
                    let fit = stay || one.seen_gap(other) >= SEEN_APART && one.gap(other) >= set;
                    u64::from(fit) << place
                };
                choices[beside].iter().enumerate().map(bit).sum()
            };
            let mut search = Search {
                fits: (0..choices.len())
                    .map(|at| {
                        let of = |(_, one): &(f64, Reading)| {
                            std::array::from_fn(|beside| {
                                if beside == at {
                                    0
                                } else {
                                    fits(at, one, beside)
                                }
                            })
                        };
                        choices[at].iter().map(of).collect()
                    })
                    .collect(),
                costs: choices
                    .iter()
                    .map(|of| of.iter().map(|(cost, _)| *cost).collect())
                    .collect(),
                best: (f64::INFINITY, None),
                left: 20_000,
            };
            let open = std::array::from_fn(|at| (1 << choices[at].len()) - 1);
            search.place(open, 0, 0.0);
            let picked = search.best.1?;
            Some(std::array::from_fn(|at| {
                choices[at][picked[at].trailing_zeros() as usize].1
            }))
        })
    }

    /// `home` with each series in `order` that reads as another moved to its first free step.
    /// With `along`, the one other series in the way moves too.
    fn part(&self, order: &[usize], along: bool) -> [Reading; 8] {
        let mut series = self.home;
        for _ in 0..4 {
            let before = series;
            for &at in order {
                let now = nearest_seen(&series[at], at, &series);
                if now >= SEEN_APART {
                    continue;
                }
                let blocked = |one: &Reading, series: &[Reading; 8]| -> Vec<usize> {
                    (0..series.len())
                        .filter(|&other| other != at)
                        .filter(|&other| !self.apart((at, one), (other, &series[other])))
                        .collect()
                };
                let found =
                    self.steps[at]
                        .iter()
                        .find_map(|&color| match blocked(&color, &series)[..] {
                            [] => Some((color, None)),
                            [other] if along && order.contains(&other) => self.steps[other]
                                .iter()
                                .copied()
                                .find(|moved| {
                                    (0..series.len()).filter(|&beside| beside != other).all(
                                        |beside| {
                                            let there = if beside == at {
                                                &color
                                            } else {
                                                &series[beside]
                                            };
                                            self.apart((other, moved), (beside, there))
                                        },
                                    )
                                })
                                .map(|moved| (color, Some((other, moved)))),
                            _ => None,
                        });
                if let Some((color, moved)) = found {
                    series[at] = color;
                    if let Some((other, moved)) = moved {
                        series[other] = moved;
                    }
                    continue;
                }
                let mut best = now;
                for color in &self.steps[at] {
                    let seen = nearest_seen(color, at, &series);
                    let clear = (0..series.len())
                        .filter(|&other| other != at)
                        .all(|other| self.clear((at, color), (other, &series[other])));
                    if clear && seen > best {
                        (best, series[at]) = (seen, *color);
                    }
                }
            }
            if series == before {
                break;
            }
        }
        series
    }
}

/// A color and what each reader sees of it in OKLab: every one, one without red cones and one
/// without green ones.
#[derive(Clone, Copy, PartialEq)]
struct Reading {
    color: Rgba,
    seen: [[f64; 3]; 3],
}

impl Reading {
    fn of(color: Rgba) -> Self {
        let [red, green] = [Cone::Red, Cone::Green].map(|cone| color.seen_without(cone));
        Self {
            color,
            seen: [color, red, green].map(Rgba::oklab),
        }
    }

    fn lightness(&self) -> f64 {
        self.seen[0][0]
    }

    /// How far apart the two read for the reader without red or green cones who takes them for
    /// each other soonest.
    fn seen_gap(&self, other: &Self) -> f64 {
        let apart = |reader: usize| length(&self.seen[reader], &other.seen[reader]);
        apart(1).min(apart(2))
    }

    /// [`gap`] of the two colors.
    fn gap(&self, other: &Self) -> f64 {
        let (one, other) = (&self.seen[0], &other.seen[0]);
        length(one, other).min(PLANE * length(&one[1..], &other[1..]))
    }
}

fn length(one: &[f64], other: &[f64]) -> f64 {
    let squares: f64 = one.iter().zip(other).map(|(a, b)| (a - b) * (a - b)).sum();
    100.0 * squares.sqrt()
}

/// A search through the choices of each series, a bit for each, the nearest in the lowest.
struct Search {
    /// For each choice of a series, the choices of every other that read apart from it.
    fits: Vec<Vec<[u64; 8]>>,
    costs: Vec<Vec<f64>>,
    best: (f64, Option<[u64; 8]>),
    /// The steps it may still take, so that a hopeless family ends.
    left: usize,
}

impl Search {
    /// Tries what is `open` for the series not yet in `placed`, the one with the fewest first.
    fn place(&mut self, open: [u64; 8], placed: u8, cost: f64) {
        let waiting = (0..open.len()).filter(|at| placed & (1 << at) == 0);
        let nearest = |at: usize| self.costs[at][open[at].trailing_zeros() as usize];
        let bound = cost + waiting.clone().map(nearest).sum::<f64>();
        if self.left == 0 || bound >= self.best.0 {
            return;
        }
        self.left -= 1;
        let Some(at) = waiting.clone().min_by_key(|&at| open[at].count_ones()) else {
            self.best = (cost, Some(open));
            return;
        };
        let mut choices = open[at];
        while choices != 0 {
            let choice = choices.trailing_zeros() as usize;
            choices &= choices - 1;
            let mut next = open;
            next[at] = 1 << choice;
            for beside in waiting.clone().filter(|&beside| beside != at) {
                next[beside] &= self.fits[at][choice][beside];
            }
            if next.iter().all(|&left| left != 0) {
                self.place(next, placed | (1 << at), cost + self.costs[at][choice]);
            }
        }
    }
}

/// The least [`Reading::seen_gap`] between `one` in place `at` and the rest of `series`.
fn nearest_seen(one: &Reading, at: usize, series: &[Reading; 8]) -> f64 {
    (0..series.len())
        .filter(|&other| other != at)
        .map(|other| one.seen_gap(&series[other]))
        .fold(f64::INFINITY, f64::min)
}

/// `neutral`'s hue at CIE lightness `lstar` (0-100), its chroma held to a neutral's.
fn tone(neutral: Oklch, lstar: f64) -> Rgba {
    let target = if lstar > 8.0 {
        ((lstar + 16.0) / 116.0).powi(3)
    } else {
        lstar / 903.3
    };
    let (mut low, mut high) = (0.0, 1.0);
    let at = |l: f64| {
        Oklch {
            l,
            c: neutral.c.min(0.02),
            h: neutral.h,
        }
        .rgba(255)
    };
    for _ in 0..40 {
        let mid = (low + high) / 2.0;
        if at(mid).luminance() < target {
            low = mid;
        } else {
            high = mid;
        }
    }
    at(high)
}
