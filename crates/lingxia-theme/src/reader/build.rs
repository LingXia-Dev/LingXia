//! From theme files to the [`Pack`] a build ships: completed, every color written once for both
//! looks fitted to each, and proven to read.

use std::collections::BTreeMap;

use crate::{
    About, AppColor, Appearance, ColorUse, Colors, Font, Given, LabelColor, Oklch, Pack, Prefs,
    Problem, ResolvedTheme, Rgba, Role, ratio_text,
};

use super::file::{
    self, At, Fault, GROUNDS, Kind, LOOKS, Looks, Own, Owner, PLACES, Paint, RADIUS_STEPS, Radius,
    Source, Theme, kind_of,
};

pub fn look_of(appearance: Appearance) -> usize {
    usize::from(appearance == Appearance::Dark)
}

pub const APPEARANCES: [Appearance; 2] = [Appearance::Light, Appearance::Dark];

/// The text written for fills that are none, and too many colors.
pub(super) fn misplaced(theme: &Theme) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (fill, (at, _)) in &theme.labels {
        if theme.broken.contains(fill) {
            continue;
        }
        let text = match theme.own.get(fill) {
            Some(own) if own.usage == ColorUse::Fill => continue,
            Some(own) => {
                let usage = if own.usage == ColorUse::Text {
                    "text"
                } else {
                    "graphic"
                };
                format!(r#"on-{fill} is the text on a fill, and {fill} has "use": "{usage}""#)
            }
            None => {
                let fills = theme
                    .own
                    .iter()
                    .filter(|(_, own)| own.usage == ColorUse::Fill)
                    .map(|(name, _)| name.as_str());
                let meant = file::meant(fill, fills)
                    .map_or("write that fill first".to_owned(), |name| {
                        format!("did you mean on-{name}?")
                    });
                format!(
                    "on-{fill} is the text on a fill of your own, and there is no {fill}; {meant}"
                )
            }
        };
        faults.push(Fault { at: *at, text });
    }
    let limit = crate::APP_COLOR_LIMIT;
    if theme.own.len() > limit {
        let mut lines: Vec<At> = theme
            .own
            .values()
            .map(|own| {
                own.looks
                    .iter()
                    .flatten()
                    .map(|paint| paint.at)
                    .min()
                    .unwrap_or_default()
            })
            .collect();
        lines.sort();
        faults.push(Fault {
            at: lines[limit.min(lines.len() - 1)],
            text: format!(
                "a theme has at most {limit} colors of your own; this one has {}",
                theme.own.len()
            ),
        });
    }
    faults
}

/// `pack`'s colors in one look; its chart colors may still be moved apart.
pub fn resolved(pack: &Pack, appearance: Appearance, high_contrast: bool) -> Option<ResolvedTheme> {
    let prefs = Prefs {
        appearance,
        high_contrast,
        ..Prefs::default()
    };
    crate::resolve_draft(&crate::complete(pack.clone()), &prefs).ok()
}

/// `looks` with the one left out made from the one written.
fn both<T: Clone>(looks: &[Option<T>; 2], unnamed: impl Fn(T) -> T) -> [Option<T>; 2] {
    match looks {
        [Some(one), None] => [Some(one.clone()), Some(unnamed(one.clone()))],
        [None, Some(one)] => [Some(unnamed(one.clone())), Some(one.clone())],
        looks => looks.clone(),
    }
}

fn unnamed(paint: Paint) -> Paint {
    Paint {
        named: false,
        ..paint
    }
}

fn both_paints(looks: &Looks) -> Looks {
    both(looks, unnamed)
}

/// `name` in both looks, but for one that is made again from a new color.
pub fn filled(theme: &Theme, name: &str, looks: &Looks) -> Looks {
    let mut filled = both_paints(looks);
    for (look, paint) in filled.iter_mut().enumerate() {
        if theme.again.contains(&(name.to_owned(), look)) {
            *paint = looks[look];
        }
    }
    filled
}

/// The grounds `list` is seen on, but for `overlay` and the tint of each hue.
fn grounds_of(list: &str, at: &ResolvedTheme, overlay: Rgba) -> Vec<Rgba> {
    let second = if list == "hue" {
        Role::SurfaceSunken
    } else {
        Role::Canvas
    };
    vec![at.color(Role::Surface), at.color(second), overlay]
}

/// The colors of `look` that are used exactly as they stand, so that everything else goes by them.
fn written(theme: &Theme, owner: Owner, look: usize) -> Colors {
    let roles = theme.colors.keys().filter(|name| {
        // Nothing of an lxapp lies on the shell.
        owner == Owner::Host || *name != "shell"
    });
    let lists = theme.lists.iter().flat_map(|(name, looks)| {
        let places = 1..=looks[look].as_ref().map_or(0, Vec::len);
        places.map(move |place| format!("{name}-{place}"))
    });
    roles
        .cloned()
        .chain(lists)
        .filter_map(|name| {
            let paint = paint_of(theme, &name, look).filter(|paint| paint.named)?;
            Some((name, paint.color))
        })
        .collect()
}

/// LingXia's own colors that move in `look`, so that what the author wrote can stay.
pub fn given(theme: &Theme, owner: Owner, look: usize) -> Vec<Given> {
    let mut exact = written(theme, owner, look);
    exact.extend(tints(theme, owner, look));
    given_for(&exact, look)
}

fn given_for(written: &Colors, look: usize) -> Vec<Given> {
    if written.is_empty() {
        return Vec::new();
    }
    let defaults = crate::default_pack().appearance;
    let defaults = [defaults.light, defaults.dark];
    crate::give_way(&defaults[look], written, look == 1)
}

pub(super) fn ink_room(name: &str, ground: Role, ratio: f32) -> f64 {
    if name == "text" && matches!(ground, Role::Canvas | Role::Surface | Role::SurfaceOverlay) {
        crate::derive::MARKED_ROOM
    } else {
        f64::from(ratio)
    }
}

pub(super) fn in_look(color: Rgba, look: usize) -> bool {
    let lightness = color.oklch().l;
    if look == 0 {
        lightness >= 0.72
    } else {
        lightness <= 0.45
    }
}

/// On a near-black ground no hue shows, so the grounds made for dark are this much lighter.
pub(super) const DARK_LIFT: f64 = 0.03;
/// And the shell stands this much lighter than the page: darker, it would be black in every theme.
pub(super) const DARK_SHELL: f64 = 0.065;
/// Over a black page less than this still looks black.
const DARK_SHELL_LEAST: f64 = 0.22;

/// The six grounds of `look` that are left to LingXia, in the hue of the accent.
fn tints(theme: &Theme, owner: Owner, look: usize) -> Colors {
    let mut colors = Colors::new();
    if theme.automatic.is_empty() {
        return colors;
    }
    let defaults = crate::default_pack();
    let seed = theme
        .colors
        .get("accent")
        .and_then(|looks| looks[look].or(looks[1 - look]))
        .map_or_else(|| defaults.accent.unwrap().seed, |paint| paint.color)
        .oklch();
    let dark = look == 1;
    let mut grounds = if dark {
        defaults.appearance.dark
    } else {
        defaults.appearance.light
    };
    // A ground that was written moves the others as ever; the tint only colors them.
    let fixed = written(theme, owner, look);
    for given in given_for(&fixed, look) {
        grounds.insert(given.role.name().into(), given.color);
    }
    // Beside a ground that was written, the others keep the distance they have to it.
    let free = GROUNDS
        .iter()
        .all(|name| *name == "shell" || !fixed.contains_key(*name));
    let lift = if dark && free { DARK_LIFT } else { 0.0 };
    grounds.extend(fixed);
    // Shell follows the canvas after the other grounds have given way.
    let automatic = theme
        .automatic
        .iter()
        .filter(|(name, _)| name != "shell")
        .chain(theme.automatic.iter().filter(|(name, _)| name == "shell"));
    for (name, slot) in automatic {
        if *slot != look {
            continue;
        }
        let (l, share, limit) = match name.as_str() {
            "shell" if owner == Owner::Host => {
                let mut exact = written(theme, owner, look);
                exact.extend(colors.clone());
                let canvas = exact
                    .get("canvas")
                    .copied()
                    .or_else(|| {
                        given_for(&exact, look)
                            .into_iter()
                            .find(|given| given.role == Role::Canvas)
                            .map(|given| given.color)
                    })
                    .unwrap_or(grounds["canvas"]);
                if dark {
                    (
                        (canvas.oklch().l + DARK_SHELL).max(DARK_SHELL_LEAST),
                        0.3,
                        0.042,
                    )
                } else {
                    let shell = crate::derive::shell(canvas, dark, |_| true);
                    (shell.oklch().l, 0.15, 0.026)
                }
            }
            "canvas" | "surface" | "surface-raised" | "surface-sunken" | "surface-overlay" => {
                let ground = if name == "surface-overlay" {
                    crate::derive::overlay(grounds["surface-raised"], dark)
                } else {
                    grounds[name]
                };
                let limit = match (dark, name.as_str()) {
                    (true, _) => 0.022,
                    (false, "canvas") => 0.009,
                    (false, _) => 0.006,
                };
                (ground.oklch().l + lift, 0.15, limit)
            }
            _ => continue,
        };
        let c = if seed.c < 0.01 {
            0.0
        } else {
            (seed.c * share).min(limit)
        };
        let tint = Oklch { l, c, h: seed.h }.rgba(255);
        // A fixed ink may already be right at the contrast threshold.
        let standard = crate::CONTRAST.iter().filter_map(|&(ink, ground, need)| {
            if ground.name() != name {
                return None;
            }
            let paint = paint_of(theme, ink.name(), look).filter(|paint| paint.named)?;
            Some((paint.color, ink_room(ink.name(), ground, need)))
        });
        let custom = theme.own.values().filter_map(|own| {
            if own.usage == ColorUse::Fill || !own.on.contains(name) {
                return None;
            }
            Some((own.looks[look]?.color, f64::from(own.usage.ratio())))
        });
        let inks: Vec<_> = standard.chain(custom).collect();
        let holds = |&(ink, need): &(Rgba, f64), on| {
            crate::contrast(crate::over(ink, on), on) + 1e-9 >= need
        };
        let near = |inks: &[(Rgba, f64)]| {
            if inks.iter().all(|ink| holds(ink, tint)) {
                return Some(tint);
            }
            walk(tint, look, 255, |on| {
                Some(in_look(on, look) && inks.iter().all(|ink| holds(ink, on)))
            })
        };
        // An ink that reads on no ground of this look is its own problem: the ground keeps its hue.
        let made = near(&inks).or_else(|| {
            let possible: Vec<_> = inks
                .iter()
                .copied()
                .filter(|&ink| near(&[ink]).is_some())
                .collect();
            near(&possible)
        });
        colors.insert(name.clone(), made.unwrap_or(tint));
    }
    colors
}

/// What the engine ships for `theme`: named colors as written, LingXia's own where they go with
/// those, and one color for both looks moved where it would not show. Grounds come first, since
/// they decide what shows.
pub fn ship(theme: &Theme, owner: Owner, name: &str) -> Pack {
    let mut pack = Pack {
        name: name.to_owned(),
        accent: None,
        appearance: Default::default(),
        ..crate::default_pack()
    };
    scales(theme, &mut pack);
    for (name, looks) in &theme.colors {
        if name != "accent" && kind_of(name) != Some(Kind::One) {
            for (look, paint) in looks.iter().enumerate() {
                if let Some(paint) = paint {
                    set(&mut pack, look, name, paint.color);
                }
            }
        }
    }
    for look in 0..2 {
        let mut exact = written(theme, owner, look);
        for (name, color) in tints(theme, owner, look) {
            set(&mut pack, look, &name, color);
            exact.insert(name, color);
        }
        for given in given_for(&exact, look) {
            set(&mut pack, look, given.role.name(), given.color);
        }
    }
    accent(theme, &mut pack);
    let mut ones: BTreeMap<&str, Looks> = theme
        .colors
        .iter()
        .filter(|(name, _)| kind_of(name) == Some(Kind::One))
        .map(|(name, looks)| (name.as_str(), filled(theme, name, looks)))
        .collect();
    let solids = [
        (Role::AccentSolid, Role::OnAccentSolid),
        (Role::DangerSolid, Role::OnDangerSolid),
    ]
    .map(|(fill, ink)| (fill, ink, ones.remove(fill.name())));
    for appearance in APPEARANCES {
        let look = look_of(appearance);
        // The overlay gives way to a written color, so read it before setting colors that can move.
        let needs_fit = ones
            .values()
            .any(|looks| looks[look].is_some_and(|paint| !paint.named));
        let overlay = needs_fit
            .then(|| color_of(&pack, "surface-overlay", look, false))
            .flatten();
        for (name, looks) in &ones {
            if let Some(paint) = looks[look] {
                set(&mut pack, look, name, paint.color);
            }
        }
        let Some(overlay) = overlay else { continue };
        let Some(at) = resolved(&pack, appearance, false) else {
            continue;
        };
        let [surface, canvas] = [Role::Surface, Role::Canvas].map(|role| at.color(role));
        for (name, looks) in &ones {
            let Some(paint) = looks[look].filter(|paint| !paint.named) else {
                continue;
            };
            let fitted = if *name == "focus" {
                let mut grounds = vec![surface, canvas, overlay];
                if owner == Owner::Host {
                    grounds.push(at.color(Role::Shell));
                }
                crate::fit(paint.color, &grounds, 3.0)
            } else {
                let dark = appearance == Appearance::Dark;
                let status = crate::fit_status(paint.color, surface, canvas, dark);
                // On an overlay `danger` gives way to a role of its own.
                if *name == "danger" {
                    status
                } else {
                    crate::fit(status, &[overlay], 3.0)
                }
            };
            set(&mut pack, look, name, fitted);
        }
    }
    let mut pack = crate::complete(pack);
    let grounds = [&pack.appearance.light, &pack.appearance.dark]
        .map(|colors| [colors["surface"], colors["canvas"]]);
    for (fill, label, looks) in solids {
        let Some(looks) = looks else { continue };
        if let [Some(light), Some(dark)] = looks
            && !light.named
            && !dark.named
            && light.color == dark.color
        {
            let (fills, ink) = crate::fit::fit_button(light.color, grounds);
            for (look, color) in fills.into_iter().enumerate() {
                set(&mut pack, look, fill.name(), color);
                set(&mut pack, look, label.name(), ink);
            }
            continue;
        }
        for (look, paint) in looks.into_iter().enumerate() {
            let Some(paint) = paint else { continue };
            if paint.named {
                set(&mut pack, look, fill.name(), paint.color);
            } else {
                let ([color], ink) = crate::fit::fit_button(paint.color, [grounds[look]]);
                set(&mut pack, look, fill.name(), color);
                set(&mut pack, look, label.name(), ink);
            }
        }
    }
    for appearance in APPEARANCES {
        let look = look_of(appearance);
        for (name, looks) in &theme.lists {
            let looks = both(looks, |series| {
                series.into_iter().map(|paint| paint.map(unnamed)).collect()
            });
            let Some(series) = &looks[look] else { continue };
            if series.iter().all(Option::is_none) {
                continue;
            }
            let overlay = series
                .iter()
                .flatten()
                .any(|paint| !paint.named)
                .then(|| color_of(&pack, "surface-overlay", look, false))
                .flatten();
            for (place, paint) in series.iter().enumerate() {
                let Some(paint) = paint else { continue };
                set(
                    &mut pack,
                    look,
                    &format!("{name}-{}", place + 1),
                    paint.color,
                );
            }
            // The tint of a hue is made from the hue, so it is a ground only once that is placed.
            let Some(overlay) = overlay else { continue };
            let passes = if name == "hue" { 3 } else { 1 };
            for pass in 0..passes {
                let Some(at) = resolved(&pack, appearance, false) else {
                    continue;
                };
                let grounds = grounds_of(name, &at, overlay);
                for (place, paint) in series.iter().enumerate() {
                    let Some(paint) = paint.filter(|one| !one.named) else {
                        continue;
                    };
                    let name = format!("{name}-{}", place + 1);
                    let mut grounds = grounds.clone();
                    let tint = Role::from_name(&format!("{name}-soft")).filter(|_| pass > 0);
                    grounds.extend(tint.map(|tint| at.color(tint)));
                    let color = crate::fit(paint.color, &grounds, 3.0);
                    set(&mut pack, look, &name, color);
                }
            }
        }
    }
    if theme.own.is_empty() {
        return pack;
    }
    let palettes = APPEARANCES.map(|appearance| resolved(&pack, appearance, false));
    for (name, own) in &theme.own {
        if let Some(color) = own_color(own, theme.labels.get(name).map(|label| &label.1), &palettes)
        {
            pack.colors.insert(name.clone(), color);
        }
    }
    pack
}

fn set(pack: &mut Pack, look: usize, name: &str, color: Rgba) {
    let colors = match look {
        0 => &mut pack.appearance.light,
        _ => &mut pack.appearance.dark,
    };
    colors.insert(name.to_owned(), color);
}

fn accent(theme: &Theme, pack: &mut Pack) {
    let Some(looks) = theme.colors.get("accent") else {
        return;
    };
    let Some(first) = looks[0].or(looks[1]) else {
        return;
    };
    let seed = first.color;
    pack.accent = Some(crate::Accent { seed, derive: true });
    for appearance in APPEARANCES {
        let look = look_of(appearance);
        let Some(paint) = looks[look].filter(|paint| paint.named || paint.color != seed) else {
            continue;
        };
        let tone = one_color(paint.color, seed);
        if paint.named {
            set(pack, look, "accent", paint.color);
            if tone {
                continue;
            }
        }
        // This look starts from a color of its own.
        let accent = crate::Accent {
            seed: paint.color,
            derive: true,
        };
        let alone = Pack {
            accent: Some(accent),
            ..pack.clone()
        };
        let Some(made) = resolved(&alone, appearance, false) else {
            continue;
        };
        if !paint.named {
            set(pack, look, "accent", made.color(Role::Accent));
        }
        // Two tones of one color share a seed. Of two colors, each has its own button and tint.
        if !tone {
            for role in [Role::AccentSolid, Role::AccentSoft, Role::OnAccentSoft] {
                if paint_of(theme, role.name(), look).is_none() {
                    set(pack, look, role.name(), made.color(role));
                }
            }
        }
    }
}

/// Whether two colors are tones of one: their hues are close, or neither has one.
fn one_color(a: Rgba, b: Rgba) -> bool {
    let (a, b) = (a.oklch(), b.oklch());
    let turn = (a.h - b.h).rem_euclid(360.0);
    let gray = |tone: Oklch| tone.c < 0.03;
    match (gray(a), gray(b)) {
        (false, false) => turn.min(360.0 - turn) < 40.0,
        (a, b) => a == b,
    }
}

fn own_color(
    own: &Own,
    labels: Option<&Looks>,
    palettes: &[Option<ResolvedTheme>; 2],
) -> Option<AppColor> {
    let looks = both_paints(&own.looks);
    let mut made = [None, None];
    for look in 0..2 {
        let at = palettes[look].as_ref()?;
        let color = looks[look].map_or_else(|| at.color(Role::Accent), |paint| paint.color);
        made[look] = Some(if looks[look].is_some_and(|paint| paint.named) {
            color
        } else if own.usage == ColorUse::Fill {
            let label = labels
                .and_then(|labels| labels[look])
                .map_or_else(|| crate::label_on(at, color), |paint| paint.color);
            crate::fit(color, &[label], 4.5)
        } else {
            let on = own.on.iter().filter_map(|name| Role::from_name(name));
            let grounds: Vec<Rgba> = on.map(|role| at.color(role)).collect();
            let ratio = if own.usage == ColorUse::Text {
                4.5
            } else {
                3.0
            };
            crate::fit(color, &grounds, ratio)
        });
    }
    let on_color = labels
        .filter(|_| own.usage == ColorUse::Fill)
        .and_then(|labels| {
            let [light, dark] = labels.map(|paint| paint.map(|paint| paint.color));
            match (light, dark) {
                (None, None) => None,
                (Some(light), Some(dark)) if light == dark => Some(LabelColor::Both(light)),
                (light, dark) => Some(LabelColor::Looks { light, dark }),
            }
        });
    Some(AppColor {
        light: made[0]?,
        dark: made[1]?,
        high_contrast_light: None,
        high_contrast_dark: None,
        usage: own.usage,
        on: own.on.clone(),
        on_color,
    })
}

/// `font` as a pack has it; nothing while a file of it is not packed.
fn packed(font: &Font<Source>) -> Option<Font> {
    let files = match font {
        Font::System => return Some(Font::System),
        Font::Files(files) => files,
    };
    let packed = files.iter().map(|file| match file {
        Source::Packed(font) => Some(font.clone()),
        Source::Path(_) => None,
    });
    packed.collect::<Option<_>>().map(Font::Files)
}

fn scales(theme: &Theme, pack: &mut Pack) {
    for (slot, face) in pack.font.slots_mut().into_iter().zip(&theme.font) {
        *slot = face.as_ref().and_then(|face| packed(&face.font));
    }
    for (step, text) in &theme.text {
        let size = pack.typography.scale.entry(step.clone()).or_default();
        let leading = pack.typography.leading.entry(step.clone()).or_default();
        *leading = text
            .leading
            .unwrap_or_else(|| (text.size * *leading / *size).round().max(1.0));
        *size = text.size;
    }
    let defaults = crate::default_pack().shape.radius;
    let corners = &mut pack.shape.radius;
    for radius in &theme.radius {
        match radius {
            Radius::All(radius) => {
                let base = defaults["lg"];
                for step in RADIUS_STEPS {
                    let corner = if *radius <= base {
                        // Two decimals, so that a tenth is not shipped as 2.4000001.
                        (defaults[step] * radius / base * 100.0).round() / 100.0
                    } else if step == "sm" {
                        // A checkbox takes this corner and would become a circle.
                        defaults[step]
                    } else {
                        defaults[step] + (radius - base)
                    };
                    corners.insert(step.to_owned(), corner);
                }
            }
            Radius::Steps(steps) => {
                corners.extend(steps.iter().map(|(step, radius)| (step.clone(), *radius)));
            }
        }
    }
    corners.insert("DEFAULT".to_owned(), corners["md"]);
    pack.glass = theme.glass;
    if let Some(unit) = theme.spacing {
        pack.space.unit = unit;
    }
    let motion = &mut pack.motion;
    for (slot, time) in [&mut motion.fast, &mut motion.base, &mut motion.slow]
        .into_iter()
        .zip(theme.duration)
    {
        *slot = time.unwrap_or(*slot);
    }
    for (slot, ease) in [&mut motion.easing, &mut motion.enter, &mut motion.exit]
        .into_iter()
        .zip(&theme.ease)
    {
        if let Some(ease) = ease {
            slot.clone_from(ease);
        }
    }
}

/// What was written for `name` in `look`, or for its other look when that decides this one.
pub fn paint_of(theme: &Theme, name: &str, look: usize) -> Option<Paint> {
    if let Some(looks) = theme.colors.get(name) {
        let one = name == "accent" || kind_of(name) == Some(Kind::One);
        let looks = if one {
            filled(theme, name, looks)
        } else {
            *looks
        };
        return looks[look];
    }
    if let Some((list, place)) = place_in(name)
        && let Some(looks) = theme.lists.get(list)
    {
        return match &looks[look] {
            Some(series) => series.get(place).copied().flatten(),
            None => looks[1 - look]
                .as_ref()?
                .get(place)
                .copied()
                .flatten()
                .map(unnamed),
        };
    }
    if let Some(own) = theme.own.get(name) {
        return both_paints(&own.looks)[look];
    }
    let (_, looks) = theme.labels.get(name.strip_prefix("on-")?)?;
    looks[look]
}

/// The list `chart-2` is in, and its place there from 0.
pub fn place_in(name: &str) -> Option<(&str, usize)> {
    let (list, number) = name.rsplit_once('-')?;
    let number: usize = number.parse().ok()?;
    (name.len() == list.len() + 2 && (1..=8).contains(&number) && matches!(list, "chart" | "hue"))
        .then(|| (list, number - 1))
}

/// The line that writes `name` in `look`.
pub fn line_of(theme: &Theme, name: &str, look: usize) -> Option<At> {
    paint_of(theme, name, look).map(|paint| paint.at)
}

/// What an author calls the color `name`.
pub fn called(theme: &Theme, name: &str) -> String {
    if let Some((list, place)) = place_in(name) {
        return format!("the {} color of {list}", PLACES[place]);
    }
    if let Some(hue) = name
        .strip_suffix("-soft")
        .filter(|hue| place_in(hue).is_some())
    {
        return format!("the tint of {}", called(theme, hue));
    }
    if let Some(status) = name.strip_suffix("-mark") {
        return format!("the dot of {status}");
    }
    if let Some(role) = name
        .strip_suffix("-on-raised")
        .or(name.strip_suffix("-on-overlay"))
    {
        return role.to_owned();
    }
    if name == "knob" {
        return "the knob of a switch".to_owned();
    }
    match name.strip_prefix("on-") {
        Some(fill)
            if line_of(theme, name, 0)
                .or(line_of(theme, name, 1))
                .is_none() =>
        {
            format!("the text on {fill}")
        }
        _ => name.to_owned(),
    }
}

/// The color a place of the engine's stands for (`light.canvas`, `accent.seed`,
/// `colors.route.dark`), and its look.
fn color_at(place: &str) -> Option<(String, Option<usize>)> {
    if place == "accent.seed" {
        return Some(("accent".to_owned(), None));
    }
    let look_of = |look: &str| {
        let look = look.strip_prefix("high-contrast-").unwrap_or(look);
        LOOKS.iter().position(|known| *known == look)
    };
    if let Some(rest) = place.strip_prefix("colors.") {
        let (name, key) = rest.split_once('.').unwrap_or((rest, ""));
        return Some(match key {
            "on-color" => (format!("on-{name}"), None),
            key => (name.to_owned(), look_of(key)),
        });
    }
    let (look, name) = place.split_once('.')?;
    Some((name.to_owned(), Some(look_of(look)?)))
}

/// One color's misses in one look.
struct Group<'a> {
    name: String,
    at: At,
    look: usize,
    problems: Vec<&'a Problem>,
}

/// The look a problem is in. A file cannot write high contrast, so none is there.
fn seen_in(problem: &Problem) -> Option<usize> {
    LOOKS.iter().position(|look| *look == problem.appearance)
}

/// The written color to change for `problem`: the text or mark, unless only what it stands on was
/// written; else the color either is made from. A color LingXia moves to where it shows is no help
/// where it still does not: then a written ground is in its way.
fn blamed(theme: &Theme, problem: &Problem, look: usize) -> Option<(String, At)> {
    let mut names = match &problem.about {
        About::Pair { ink, ground, .. } => vec![ink.clone(), ground.clone()],
        About::Pressed { fill } => vec![fill.name().to_owned()],
        About::Marked { ground, .. } => vec!["text".to_owned(), ground.name().to_owned()],
        About::Other => Vec::new(),
    };
    let sources = problem.places.iter().filter_map(|place| color_at(place));
    names.extend(sources.map(|(name, _)| name));
    let grounds = theme.colors.keys().filter(|name| {
        Role::from_name(name).is_some_and(|role| role.is_ground() || role.host_only())
    });
    let mut moved = Vec::new();
    let mut found = None;
    for name in names.iter().chain(grounds) {
        match paint_of(theme, name, look) {
            Some(paint) if paint.named => {
                found = Some((name.clone(), paint.at));
                break;
            }
            Some(paint) => moved.push((name.clone(), paint.at)),
            None => {}
        }
    }
    found.or_else(|| moved.into_iter().next())
}

/// Whether a color that could not be read has a part in `problem`.
fn unknown(theme: &Theme, problem: &Problem) -> bool {
    let named = match &problem.about {
        About::Pair { ink, ground, .. } => vec![ink.as_str(), ground.as_str()],
        _ => Vec::new(),
    };
    let from = problem.places.iter().filter_map(|place| color_at(place));
    let parts: Vec<String> = named
        .into_iter()
        .map(str::to_owned)
        .chain(from.map(|(name, _)| name))
        .collect();
    parts.iter().any(|name| {
        let list = name.rsplit_once('-').map_or("", |(list, _)| list);
        theme.broken.contains(name)
            || theme.broken.contains(list)
            || name
                .strip_prefix("on-")
                .is_some_and(|fill| theme.broken.contains(fill))
    })
}

/// How far a problem is from passing; what only its message tells comes last.
fn shortfall(problem: &Problem) -> f64 {
    match problem.about {
        About::Pair { ratio, needed, .. } => ratio / needed,
        About::Marked { ratio, .. } => ratio,
        About::Pressed { .. } => 0.9,
        About::Other => 1.0,
    }
}

fn grouped<'a>(theme: &Theme, problems: &'a [Problem]) -> (Vec<Group<'a>>, Vec<&'a Problem>) {
    let mut groups: Vec<Group> = Vec::new();
    let mut rest = Vec::new();
    for problem in problems.iter().filter(|problem| !unknown(theme, problem)) {
        let Some(look) = seen_in(problem) else {
            rest.push(problem);
            continue;
        };
        let Some((name, at)) = blamed(theme, problem, look) else {
            rest.push(problem);
            continue;
        };
        let found = groups
            .iter_mut()
            .find(|group| group.name == name && group.look == look);
        match found {
            Some(group) => group.problems.push(problem),
            None => groups.push(Group {
                name,
                at,
                look,
                problems: vec![problem],
            }),
        }
    }
    (groups, rest)
}

pub struct Issue {
    pub fault: Fault,
    pub(super) setting: Option<String>,
    pub color: String,
    pub look: usize,
    pub suggested: Option<Rgba>,
    pub against: Option<String>,
    pub reason: &'static str,
}

type Location<'a> = Option<&'a (dyn Fn(At) -> String + Sync + 'a)>;

pub fn judge(
    theme: &Theme,
    owner: Owner,
    name: &str,
    location: Location<'_>,
    preview: impl FnMut(&ResolvedTheme),
) -> (Pack, Vec<Issue>) {
    let pack = ship(theme, owner, name);
    let problems = crate::check_as(&pack, None, preview);
    let (groups, rest) = grouped(theme, &problems);
    // Each looks for its color on its own, which takes long where several stand in each other's way.
    let say = |group: &Group| missed(theme, owner, &pack, group, location);
    let said: Vec<_> = if location.is_none() || groups.len() < 2 {
        groups.iter().map(say).collect()
    } else {
        std::thread::scope(|scope| {
            let searches: Vec<_> = groups
                .iter()
                .map(|group| scope.spawn(move || say(group)))
                .collect();
            searches
                .into_iter()
                .map(|search| search.join().expect("a search ends"))
                .collect()
        })
    };
    let mut faults: Vec<_> = misplaced(theme)
        .into_iter()
        .map(|fault| Issue {
            fault,
            setting: None,
            color: String::new(),
            look: 0,
            suggested: None,
            against: None,
            reason: "invalid",
        })
        .collect();
    for (at, (group, (text, moved, suggested))) in groups.iter().zip(&said).enumerate() {
        // One line for one color to write, whatever it is in the way of.
        let settled = moved.as_ref().is_some_and(|moved| {
            groups
                .iter()
                .zip(&said)
                .enumerate()
                .any(|(place, (other, (_, instead, _)))| {
                    other.look == group.look
                        && (other.name == *moved || place < at && instead.as_ref() == Some(moved))
                })
        });
        if !settled {
            let color = moved.as_ref().unwrap_or(&group.name).clone();
            let (reason, mut against) = detail(&worst(theme, group).about, &color);
            if moved.is_some() {
                against = Some(group.name.clone());
            }
            faults.push(Issue {
                setting: None,
                fault: Fault {
                    at: group.at,
                    text: text.clone(),
                },
                color,
                look: group.look,
                suggested: *suggested,
                against,
                reason,
            });
        }
    }
    let crowded = theme.own.len() > crate::APP_COLOR_LIMIT;
    // What no written color explains: the first line, so that nothing passes unsaid.
    let unsaid = rest.iter().filter(|problem| match seen_in(problem) {
        // It goes with what is said of the same look.
        Some(look) => !groups.iter().any(|group| group.look == look),
        // Too many colors are said at the line of the first one too many.
        None => !(crowded && problem.places.is_empty()),
    });
    faults.extend(unsaid.map(|problem| {
        let color = problem
            .places
            .first()
            .and_then(|place| color_at(place).map(|(name, _)| name))
            .unwrap_or_default();
        let (reason, against) = detail(&problem.about, &color);
        // A size alone inherits the product's line-height ratio.
        let setting = problem
            .places
            .first()
            .and_then(|place| place.strip_prefix("type.leading."))
            .map(|step| format!("text-size.{step}"));
        Issue {
            setting,
            fault: Fault {
                at: At { file: 0, line: 1 },
                text: problem.to_string(),
            },
            color,
            look: seen_in(problem).unwrap_or(0),
            suggested: None,
            reason,
            against,
        }
    }));
    (pack, faults)
}

/// `4.5:1`, `3:1`, `1.2:1`.
pub fn needed_text(ratio: f64) -> String {
    let text = format!("{ratio:.2}");
    format!("{}:1", text.trim_end_matches('0').trim_end_matches('.'))
}

/// The color `name` has in `look`.
pub fn color_of(pack: &Pack, name: &str, look: usize, high_contrast: bool) -> Option<Rgba> {
    let at = resolved(pack, APPEARANCES[look], high_contrast)?;
    color_in(&at, name)
}

pub(super) fn color_in(at: &ResolvedTheme, name: &str) -> Option<Rgba> {
    match Role::from_name(name) {
        Some(role) => Some(at.color(role)),
        None => at.app.get(name).copied(),
    }
}

fn worst<'a>(theme: &Theme, group: &Group<'a>) -> &'a Problem {
    let (name, look) = (group.name.as_str(), group.look);
    // A pair of two written colors says more than one with a color LingXia filled in, and least of
    // all does the overlay that `on` includes by itself.
    let known = |problem: &Problem| {
        let About::Pair { ink, ground, .. } = &problem.about else {
            return 0;
        };
        let other = if ink == name { ground } else { ink };
        match line_of(theme, other, look) {
            Some(_) => 0,
            None if other == Role::SurfaceOverlay.name() => 2,
            None => 1,
        }
    };
    group
        .problems
        .iter()
        .copied()
        .min_by(|a, b| {
            let by_shortfall = shortfall(a).total_cmp(&shortfall(b));
            known(a).cmp(&known(b)).then(by_shortfall)
        })
        .expect("a group has a problem")
}

fn detail(about: &About, name: &str) -> (&'static str, Option<String>) {
    match about {
        About::Pair { ink, ground, .. } => (
            "contrast",
            Some(if ink == name { ground } else { ink }.clone()),
        ),
        About::Pressed { fill } => ("pressed", Some(format!("on-{}", fill.name()))),
        About::Marked { ground, .. } => (
            "selection",
            Some(
                if name == "text" {
                    ground.name()
                } else {
                    "text"
                }
                .to_owned(),
            ),
        ),
        About::Other => ("invalid", None),
    }
}

/// What is wrong with one color in one look: its worst pair, and what to write; and the name of the
/// color to write when that is another one.
fn missed(
    theme: &Theme,
    owner: Owner,
    pack: &Pack,
    group: &Group,
    location: Location<'_>,
) -> (String, Option<String>, Option<Rgba>) {
    let (name, look) = (group.name.as_str(), group.look);
    let looks = LOOKS[look];
    let worst = worst(theme, group);
    let at = resolved(pack, APPEARANCES[look], false);
    let color = |name: &str| color_in(at.as_ref()?, name);
    let hex = |name: &str| color(name).map_or(String::new(), Rgba::hex);
    // The other color of the pair, when another file writes it.
    let beside = |other: &str| match (line_of(theme, other, look), location) {
        (Some(at), Some(place)) if at.file != group.at.file => format!(" ({other}: {})", place(at)),
        _ => String::new(),
    };
    let label = name
        .strip_prefix("on-")
        .is_some_and(|fill| theme.own.contains_key(fill));
    let me = called(theme, name);
    let mut suggested = None;
    let mut moved = None;
    let mut way = |other: &str, there: &str| {
        let (way, instead, near) = way(theme, owner, at.as_ref(), name, look, other, there);
        suggested = near;
        moved = instead;
        way
    };
    let text = match &worst.about {
        About::Pair {
            ink,
            ground,
            ratio,
            needed,
        } if ink == name => {
            let way = if label {
                "; leave it out, and LingXia takes the one that reads".to_owned()
            } else {
                let verb = if *needed < 4.5 { "shows" } else { "reads" };
                let near = way(ground, &format!("that {verb}"));
                format!("{near}{}", without_a_look(theme, owner, name))
            };
            // A color of one's own names its grounds by the engine's names.
            let on = if theme.own.contains_key(name) {
                ground.clone()
            } else {
                called(theme, ground)
            };
            format!(
                "{me} is {} on {on} in {looks} and needs {}{way}{}",
                ratio_text(*ratio),
                needed_text(*needed),
                beside(ground)
            )
        }
        About::Pair {
            ink,
            ground,
            ratio,
            needed,
        } => {
            let other = called(theme, ink);
            let on = if ground == name {
                format!("where {other} is")
            } else {
                format!("which makes {other} on {}", called(theme, ground))
            };
            let verb = if *needed < 4.5 { "shows" } else { "reads" };
            let way = way(ink, &format!("on which it {verb}"));
            // LingXia took its own color as far as it goes, so the ground leaves no room for one.
            let spent = paint_of(theme, ink, look).is_none()
                && Role::from_name(ink).is_some_and(crate::gives_way);
            if spent {
                let on = if ground == name {
                    "where".to_owned()
                } else {
                    format!("so that on {}", called(theme, ground))
                };
                format!(
                    "{me} is {} in {looks}, {on} no {other} {verb}: it comes to {} at most and needs {}{way}",
                    hex(name),
                    ratio_text(*ratio),
                    needed_text(*needed)
                )
            } else {
                format!(
                    "{me} is {} in {looks}, {on} {} and needs {}{way}{}",
                    hex(name),
                    ratio_text(*ratio),
                    needed_text(*needed),
                    beside(ink)
                )
            }
        }
        About::Pressed { fill } => {
            let label = format!("on-{}", fill.name());
            let way = way(&label, "on which it does");
            format!(
                "{me} is {} in {looks}, and the text on it does not read once it is pressed{way}",
                hex(name)
            )
        }
        About::Marked { ground, .. } => {
            let other = if name == "text" {
                ground.name()
            } else {
                "text"
            };
            let light = |name: &str| color(name).map_or(0.0, |color| color.luminance());
            let too = match (name == "text", light("text") < light(ground.name())) {
                (true, true) => "too pale",
                (false, false) => "too light",
                _ => "too dark",
            };
            let seen = if name == "text" { "under" } else { "on" };
            let way = way(other, "that leaves room");
            format!(
                "{me} is {} in {looks}, {too} for marked text to show {seen} it{way}",
                hex(name)
            )
        }
        About::Other => format!("{me} is {} in {looks}: {}", hex(name), worst.message),
    };
    (text, moved, suggested)
}

/// What to write for `name` in `look`: the nearest color `there`. Where none is, another color is
/// in the way: that one is named, with a color that makes room.
fn way(
    theme: &Theme,
    owner: Owner,
    at: Option<&ResolvedTheme>,
    name: &str,
    look: usize,
    other: &str,
    there: &str,
) -> (String, Option<String>, Option<Rgba>) {
    let search = |moved: &str| nearest(theme, owner, at?, moved, look, &[name, moved]);
    if let Some((near, passes)) = search(name) {
        return (
            format!("; {} is the nearest {there}", near.hex()),
            None,
            passes.then_some(near),
        );
    }
    let grounds = theme.colors.iter().filter(|(ground, looks)| {
        looks[look].is_some() && Role::from_name(ground).is_some_and(Role::is_ground)
    });
    let others: Vec<&str> = std::iter::once(other)
        .chain(grounds.map(|(ground, _)| ground.as_str()))
        .filter(|other| *other != name)
        .collect();
    let found = others
        .iter()
        .find_map(|other| Some((other, search(other)?)));
    if let Some((other, (near, passes))) = found {
        let text = format!(
            r#"; no other tone does, so write "{other}": {{ "{}": "{}" }}"#,
            LOOKS[look],
            near.hex()
        );
        return (text, Some((*other).to_owned()), passes.then_some(near));
    }
    let light = |name: &str| {
        at.and_then(|at| color_in(at, name))
            .map_or(0.0, |color| color.luminance())
    };
    let further = if light(other) > light(name) {
        "lighter"
    } else {
        "darker"
    };
    let other = called(theme, other);
    let text = format!("; no other tone does, so make {other} {further}");
    (text, None, None)
}

/// The other way out for an accent named for one look: the same color without it, where that passes.
fn without_a_look(theme: &Theme, owner: Owner, name: &str) -> String {
    let looks = theme.colors.get(name).filter(|_| name == "accent");
    let Some([Some(paint), None] | [None, Some(paint)]) = looks else {
        return String::new();
    };
    let mut one = theme.clone();
    let looks = [Some(unnamed(*paint)); 2];
    one.colors.insert(name.to_owned(), looks);
    if !crate::check(&ship(&one, owner, "")).is_empty() {
        return String::new();
    }
    format!(
        r#", or write "accent": "{}" without a look and LingXia fits it"#,
        paint.color.hex()
    )
}

/// `theme` with `color` for `name` in `look`, when a single value may be written for it.
pub fn with(theme: &Theme, name: &str, look: usize, color: Rgba) -> Option<Theme> {
    let mut theme = theme.clone();
    theme.automatic.remove(&(name.to_owned(), look));
    let at = line_of(&theme, name, look).unwrap_or(At { file: 0, line: 1 });
    let paint = Paint {
        color,
        named: true,
        at,
    };
    if let Some((list, place)) = place_in(name) {
        let looks = theme.lists.get_mut(list)?;
        let mut series = looks[look].clone().or_else(|| looks[1 - look].clone())?;
        *series.get_mut(place)? = Some(paint);
        looks[look] = Some(series);
    } else if let Some(own) = theme.own.get_mut(name) {
        own.looks[look] = Some(paint);
    } else if name == "accent" || kind_of(name).is_some() {
        theme.colors.entry(name.to_owned()).or_default()[look] = Some(paint);
    } else {
        return None;
    }
    Some(theme)
}

/// The names of what misses in `look`.
fn missing(theme: &Theme, owner: Owner, look: usize) -> Vec<String> {
    let problems = crate::check_look(&ship(theme, owner, ""), APPEARANCES[look]);
    let (groups, _) = grouped(theme, &problems);
    groups.into_iter().map(|group| group.name).collect()
}

/// Whether LingXia's grounds are in `look` what they are without `name`.
fn grounds_stay(theme: &Theme, owner: Owner, look: usize, name: &str) -> bool {
    if Role::from_name(name).is_some_and(Role::is_ground) {
        return true;
    }
    let grounds = |written: &Colors| -> Vec<(Role, Rgba)> {
        let given = given_for(written, look).into_iter();
        let grounds = given.filter(|given| given.role.is_ground());
        grounds.map(|given| (given.role, given.color)).collect()
    };
    let mut written = written(theme, owner, look);
    written.extend(tints(theme, owner, look));
    let with = grounds(&written);
    written.remove(name);
    with == grounds(&written)
}

/// The color for `name` in `look` nearest the one it has with which nothing is left to say about
/// `settled`; one that brings no new miss is taken before one that does. No ground of LingXia's
/// moves for it: nobody who takes our advice asked for another page.
fn nearest(
    theme: &Theme,
    owner: Owner,
    at: &ResolvedTheme,
    name: &str,
    look: usize,
    settled: &[&str],
) -> Option<(Rgba, bool)> {
    let start = color_in(at, name)?;
    // grounds_stay rejects every move of these grounds. Skip tones that cannot read there.
    let mut fixed = Vec::new();
    if theme.broken.is_empty()
        && matches!(
            name,
            "text" | "text-muted" | "text-faint" | "line" | "line-strong"
        )
    {
        let mut exact = written(theme, owner, look);
        exact.extend(tints(theme, owner, look));
        exact.remove(name);
        let defaults = crate::default_pack().appearance;
        let mut grounds = if look == 0 {
            defaults.light
        } else {
            defaults.dark
        };
        for given in given_for(&exact, look) {
            grounds.insert(given.role.name().to_owned(), given.color);
        }
        grounds.extend(exact);
        for &(ink, ground, need) in crate::CONTRAST {
            if ink.name() == name
                && matches!(
                    ground,
                    Role::Canvas | Role::Surface | Role::SurfaceRaised | Role::SurfaceSunken
                )
                && !theme.automatic.contains(&(ground.name().to_owned(), look))
            {
                fixed.push((grounds[ground.name()], f64::from(need)));
            }
        }
    }
    // For an ink, try its pairs alone. Confirm the candidate once with all dependencies.
    if !fixed.is_empty() && settled.iter().all(|other| *other == name) {
        let pairs = crate::CONTRAST
            .iter()
            .filter(|(ink, ground, _)| {
                ink.name() == name
                    && *ground != Role::Selection
                    && (ground.is_ground() || *ground == Role::Shell)
                    && paint_of(theme, ground.name(), look).is_some()
            })
            .map(|&(_, role, need)| (at.color(role), f64::from(need)));
        let pairs: Vec<_> = pairs.chain(fixed.iter().copied()).collect();
        let near = walk(start, look, start.0[3], |color| {
            if pairs
                .iter()
                .any(|&(on, need)| crate::contrast(crate::over(color, on), on) + 1e-9 < need)
            {
                return Some(false);
            }
            if name == "text" {
                let mut palette = at.palette;
                palette[Role::Text as usize] = color;
                let marked = crate::derive_selection(&palette);
                return Some(
                    crate::contrast(crate::over(color, marked), marked) + 1e-9 >= 4.5
                        && crate::SELECTION_OFF.iter().all(|&(role, _)| {
                            crate::contrast(marked, at.color(role)) + 1e-9 >= crate::SELECTION_FLOOR
                        }),
                );
            }
            Some(true)
        });
        if let Some(near) = near
            && let Some(candidate) = with(theme, name, look, near)
            && grounds_stay(&candidate, owner, look, name)
            && missing(&candidate, owner, look).is_empty()
        {
            return Some((near, true));
        }
    }
    let before = missing(theme, owner, look);
    let found = |alpha: u8| {
        let mut second = None;
        let first = walk(start, look, alpha, |color| {
            if fixed.iter().any(|&(ground, need)| {
                crate::contrast(crate::over(color, ground), ground) + 1e-9 < need
            }) {
                return Some(false);
            }
            let theme = with(theme, name, look, color)?;
            if !grounds_stay(&theme, owner, look, name) {
                return Some(false);
            }
            let left = missing(&theme, owner, look);
            if left.iter().any(|name| settled.contains(&name.as_str())) {
                return Some(false);
            }
            if left.iter().all(|name| before.contains(name)) {
                return Some(true);
            }
            second.get_or_insert(color);
            Some(false)
        });
        // A hint that introduces another miss is no one-click correction.
        first
            .map(|color| (color, true))
            .or_else(|| second.map(|color| (color, false)))
    };
    let alpha = start.0[3];
    // A color that lets its ground through may only show without doing so.
    found(alpha).or_else(|| (alpha < 255).then(|| found(255))?)
}

/// The color nearest `start` in lightness that `passes`, first the way its look leans.
pub fn walk(
    start: Rgba,
    look: usize,
    alpha: u8,
    mut passes: impl FnMut(Rgba) -> Option<bool>,
) -> Option<Rgba> {
    const STEP: f64 = 0.03;
    let tone = start.oklch();
    let mut try_at = |l: f64| {
        let color = Oklch { l, ..tone }.rgba(alpha);
        (passes(color) == Some(true)).then_some(color)
    };
    let sides = if LOOKS[look] == "light" {
        [-1.0, 1.0]
    } else {
        [1.0, -1.0]
    };
    let (mut near, mut far, mut found) = (1..=34).find_map(|step| {
        sides.into_iter().find_map(|side| {
            let far = tone.l + side * STEP * f64::from(step);
            if !(-STEP..=1.0 + STEP).contains(&far) {
                return None;
            }
            let far = far.clamp(0.0, 1.0);
            Some((
                tone.l + side * STEP * f64::from(step - 1),
                far,
                try_at(far)?,
            ))
        })
    })?;
    for _ in 0..7 {
        let middle = (near + far) / 2.0;
        match try_at(middle) {
            Some(color) => (far, found) = (middle, color),
            None => near = middle,
        }
    }
    Some(found)
}
