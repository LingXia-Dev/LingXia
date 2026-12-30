//! From theme files to the [`Pack`] a build ships: completed, every color written once for both
//! looks fitted to each, and proven to read.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::Path;

use lingxia_theme::{
    About, Advice, AppColor, Appearance, ColorUse, Colors, Given, Hint, LabelColor, Oklch, Pack,
    Prefs, Problem, ResolvedTheme, Rgba, Role, Why, contrast, ratio_text,
};

use super::file::{
    self, At, Chain, Fault, Kind, LOOKS, Looks, Own, Owner, PLACES, Paint, RADIUS_STEPS, Radius,
    Theme, kind_of,
};

/// A theme read from its files, with everything that is wrong with it.
pub struct Reading {
    pub chain: Chain,
    pub theme: Theme,
    /// `None` when a file could not be read, so that nothing true can be made of the rest.
    pub pack: Option<Pack>,
    /// Warnings and notes, once someone asked for either.
    advice: OnceCell<(Vec<Fault>, Vec<Advice>)>,
}

/// Reads the theme at `path`; `name` is what a device's log calls it.
pub fn read(path: &Path, owner: Owner, name: &str) -> Reading {
    let mut chain = file::chain(path, owner);
    let mut theme = Theme::default();
    for file in chain.themes.iter().rev() {
        theme.take(file.clone());
    }
    let pack = chain.whole.then(|| {
        chain.faults.extend(misplaced(&theme));
        let pack = ship(&theme, owner, name);
        chain
            .faults
            .extend(misses(&theme, owner, &pack, &chain.shown));
        pack
    });
    chain.faults.sort_by_key(|fault| fault.at);
    Reading {
        chain,
        theme,
        pack,
        advice: OnceCell::new(),
    }
}

impl Reading {
    /// Every fault as `file:line: what is wrong`, in the order of the lines.
    pub fn faults(&self) -> Vec<String> {
        self.chain
            .faults
            .iter()
            .map(|fault| format!("{}: {}", place(&self.chain.shown, fault.at), fault.text))
            .collect()
    }

    /// What passes and may still not be meant, about colors the author wrote, as `faults` is said.
    pub fn warnings(&self, owner: Owner) -> Vec<String> {
        self.advice(owner)
            .0
            .iter()
            .map(|fault| format!("{}: {}", place(&self.chain.shown, fault.at), fault.text))
            .collect()
    }

    /// The rest of it, about colors that were computed.
    pub fn notes(&self, owner: Owner) -> Vec<String> {
        // `hue-2` is a name of the engine's.
        let word = |word: &str| {
            let color = word.strip_suffix("-soft").unwrap_or(word);
            place_in(color).map_or(word.to_owned(), |_| called(&self.theme, word))
        };
        let plain = |note: &Advice| {
            let words: Vec<String> = note.to_string().split(' ').map(word).collect();
            words.join(" ")
        };
        self.advice(owner).1.iter().map(plain).collect()
    }

    fn advice(&self, owner: Owner) -> &(Vec<Fault>, Vec<Advice>) {
        self.advice.get_or_init(|| self.advise(owner))
    }

    fn advise(&self, owner: Owner) -> (Vec<Fault>, Vec<Advice>) {
        let Some(pack) = &self.pack else {
            return Default::default();
        };
        let theme = &self.theme;
        let advice = match owner {
            Owner::Host => lingxia_theme::advise_host(pack),
            Owner::Lxapp => lingxia_theme::advise(pack),
        };
        // One line is enough for a color; the next check says what is left.
        let mut warned: Vec<(usize, Role, &Advice)> = Vec::new();
        let mut notes = Vec::new();
        for one in &advice {
            let look = look_of(one.appearance);
            match to_change(theme, look, one.hint) {
                Some(role)
                    if warned
                        .iter()
                        .any(|&(at, other, _)| (at, other) == (look, role)) => {}
                Some(role) => warned.push((look, role, one)),
                None => notes.push(*one),
            }
        }
        let settled: Vec<Option<Rgba>> = std::thread::scope(|scope| {
            let searches: Vec<_> = warned
                .iter()
                .map(|&(look, role, _)| scope.spawn(move || settling(theme, owner, look, role)))
                .collect();
            searches
                .into_iter()
                .map(|search| search.join().expect("a search ends"))
                .collect()
        });
        let mut warnings = Vec::new();
        for (&(look, role, one), near) in warned.iter().zip(settled) {
            match near.and_then(|near| warning(theme, look, role, one.hint, near)) {
                Some(warning) => warnings.push(warning),
                None => notes.push(*one),
            }
        }
        warnings.sort_by_key(|fault| fault.at);
        (warnings, notes)
    }
}

fn place(shown: &[String], at: At) -> String {
    format!("{}:{}", shown[at.file], at.line)
}

fn look_of(appearance: Appearance) -> usize {
    usize::from(appearance == Appearance::Dark)
}

const APPEARANCES: [Appearance; 2] = [Appearance::Light, Appearance::Dark];

/// The text written for fills that are none, and too many colors.
fn misplaced(theme: &Theme) -> Vec<Fault> {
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
    let limit = lingxia_theme::APP_COLOR_LIMIT;
    if theme.own.len() > limit {
        let mut lines: Vec<At> = theme
            .own
            .values()
            .filter_map(|own| own.looks.iter().flatten().map(|paint| paint.at).min())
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
fn resolved(pack: &Pack, appearance: Appearance, high_contrast: bool) -> Option<ResolvedTheme> {
    let prefs = Prefs {
        appearance,
        high_contrast,
        ..Prefs::default()
    };
    lingxia_theme::resolve_draft(&lingxia_theme::complete(pack.clone()), &prefs).ok()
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
fn filled(theme: &Theme, name: &str, looks: &Looks) -> Looks {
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
fn given(theme: &Theme, owner: Owner, look: usize) -> Vec<Given> {
    given_for(&written(theme, owner, look), look)
}

fn given_for(written: &Colors, look: usize) -> Vec<Given> {
    if written.is_empty() {
        return Vec::new();
    }
    let defaults = lingxia_theme::default_pack().appearance;
    let defaults = [defaults.light, defaults.dark];
    lingxia_theme::give_way(&defaults[look], written, look == 1)
}

/// What the engine ships for `theme`: named colors as written, LingXia's own where they go with
/// those, and one color for both looks moved where it would not show. Grounds come first, since
/// they decide what shows.
fn ship(theme: &Theme, owner: Owner, name: &str) -> Pack {
    let mut pack = Pack {
        name: name.to_owned(),
        accent: None,
        appearance: Default::default(),
        ..lingxia_theme::default_pack()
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
        for given in given(theme, owner, look) {
            set(&mut pack, look, given.role.name(), given.color);
        }
    }
    accent(theme, &mut pack);
    let ones: BTreeMap<&str, Looks> = theme
        .colors
        .iter()
        .filter(|(name, _)| kind_of(name) == Some(Kind::One))
        .map(|(name, looks)| (name.as_str(), filled(theme, name, looks)))
        .collect();
    let host = owner == Owner::Host;
    // A solid's text and its pressed state follow the states, so the solids come after them.
    let solids = ["accent-solid", "danger-solid"];
    for solid in [false, true] {
        for appearance in APPEARANCES {
            let look = look_of(appearance);
            let of_step = |name: &str| solids.contains(&name) == solid;
            // The overlay gives way to a written color, so it is read before one to be moved is set.
            let overlay = color_of(&pack, "surface-overlay", look, false);
            for (name, looks) in ones.iter().filter(|(name, _)| of_step(name)) {
                if let Some(paint) = looks[look] {
                    set(&mut pack, look, name, paint.color);
                }
            }
            let mut fitted = ones.iter().filter(|(name, _)| of_step(name));
            if !fitted.any(|(_, looks)| looks[look].is_some_and(|paint| !paint.named)) {
                continue;
            }
            let (Some(at), Some(overlay)) = (resolved(&pack, appearance, false), overlay) else {
                continue;
            };
            let [surface, canvas] = [Role::Surface, Role::Canvas].map(|role| at.color(role));
            for (name, looks) in ones.iter().filter(|(name, _)| of_step(name)) {
                let Some(paint) = looks[look].filter(|paint| !paint.named) else {
                    continue;
                };
                let color = paint.color;
                let fitted = match *name {
                    "accent-solid" => {
                        let label = at.color(Role::OnAccentSolid);
                        lingxia_theme::fit_solid(color, label, &[surface, canvas])
                    }
                    "danger-solid" => {
                        let label = at.color(Role::OnDangerSolid);
                        lingxia_theme::fit_solid(color, label, &[surface, canvas])
                    }
                    "focus" => {
                        let mut grounds = vec![surface, canvas, overlay];
                        if host {
                            grounds.push(at.color(Role::Shell));
                        }
                        lingxia_theme::fit(color, &grounds, 3.0)
                    }
                    _ => {
                        let dark = appearance == Appearance::Dark;
                        let status = lingxia_theme::fit_status(color, surface, canvas, dark);
                        // On an overlay `danger` gives way to a role of its own.
                        if *name == "danger" {
                            status
                        } else {
                            lingxia_theme::fit(status, &[overlay], 3.0)
                        }
                    }
                };
                set(&mut pack, look, name, fitted);
            }
        }
    }
    for appearance in APPEARANCES {
        let look = look_of(appearance);
        for (name, looks) in &theme.lists {
            let looks = both(looks, |series| series.into_iter().map(unnamed).collect());
            let Some(series) = &looks[look] else { continue };
            let overlay = color_of(&pack, "surface-overlay", look, false);
            for (place, paint) in series.iter().enumerate() {
                set(
                    &mut pack,
                    look,
                    &format!("{name}-{}", place + 1),
                    paint.color,
                );
            }
            // The tint of a hue is made from the hue, so it is a ground only once that is placed.
            let passes = match name.as_str() {
                _ if series.iter().all(|paint| paint.named) => 0,
                "hue" => 3,
                _ => 1,
            };
            for pass in 0..passes {
                let (Some(at), Some(overlay)) = (resolved(&pack, appearance, false), overlay)
                else {
                    continue;
                };
                let grounds = grounds_of(name, &at, overlay);
                for (place, paint) in series.iter().enumerate().filter(|(_, one)| !one.named) {
                    let name = format!("{name}-{}", place + 1);
                    let mut grounds = grounds.clone();
                    let tint = Role::from_name(&format!("{name}-soft")).filter(|_| pass > 0);
                    grounds.extend(tint.map(|tint| at.color(tint)));
                    let color = lingxia_theme::fit(paint.color, &grounds, 3.0);
                    set(&mut pack, look, &name, color);
                }
            }
        }
    }
    if theme.own.is_empty() {
        return lingxia_theme::complete(pack);
    }
    let palettes = APPEARANCES.map(|appearance| resolved(&pack, appearance, false));
    for (name, own) in &theme.own {
        if let Some(color) = own_color(own, theme.labels.get(name).map(|label| &label.1), &palettes)
        {
            pack.colors.insert(name.clone(), color);
        }
    }
    lingxia_theme::complete(pack)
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
    pack.accent = Some(lingxia_theme::Accent { seed, derive: true });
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
        let accent = lingxia_theme::Accent {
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
        let (paint, at) = (looks[look]?, palettes[look].as_ref()?);
        let color = paint.color;
        made[look] = Some(if paint.named {
            color
        } else if own.usage == ColorUse::Fill {
            let label = labels
                .and_then(|labels| labels[look])
                .map_or_else(|| lingxia_theme::label_on(at, color), |paint| paint.color);
            lingxia_theme::fit(color, &[label], 4.5)
        } else {
            let on = own.on.iter().filter_map(|name| Role::from_name(name));
            let grounds: Vec<Rgba> = on.map(|role| at.color(role)).collect();
            let ratio = if own.usage == ColorUse::Text {
                4.5
            } else {
                3.0
            };
            lingxia_theme::fit(color, &grounds, ratio)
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

fn scales(theme: &Theme, pack: &mut Pack) {
    let family = &mut pack.typography.family;
    for (slot, name) in [&mut family.sans, &mut family.serif, &mut family.mono]
        .into_iter()
        .zip(&theme.font)
    {
        if let Some(name) = name {
            slot.clone_from(name);
        }
    }
    for (step, text) in &theme.text {
        let size = pack.typography.scale.entry((*step).to_owned()).or_default();
        let leading = pack
            .typography
            .leading
            .entry((*step).to_owned())
            .or_default();
        *leading = text
            .leading
            .unwrap_or_else(|| (text.size * *leading / *size).round());
        *size = text.size;
    }
    let defaults = lingxia_theme::default_pack().shape.radius;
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
                corners.extend(
                    steps
                        .iter()
                        .map(|(step, radius)| ((*step).to_owned(), *radius)),
                );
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
fn paint_of(theme: &Theme, name: &str, look: usize) -> Option<Paint> {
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
            Some(series) => series.get(place).copied(),
            None => looks[1 - look].as_ref()?.get(place).copied().map(unnamed),
        };
    }
    if let Some(own) = theme.own.get(name) {
        return both_paints(&own.looks)[look];
    }
    let (_, looks) = theme.labels.get(name.strip_prefix("on-")?)?;
    looks[look]
}

/// The list `chart-2` is in, and its place there from 0.
fn place_in(name: &str) -> Option<(&str, usize)> {
    let (list, number) = name.rsplit_once('-')?;
    let number: usize = number.parse().ok()?;
    ((1..=8).contains(&number) && matches!(list, "chart" | "hue")).then(|| (list, number - 1))
}

/// The line that writes `name` in `look`.
fn line_of(theme: &Theme, name: &str, look: usize) -> Option<At> {
    paint_of(theme, name, look).map(|paint| paint.at)
}

/// What an author calls the color `name`.
fn called(theme: &Theme, name: &str) -> String {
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

/// A miss in high contrast, which is LingXia's own: the author has nothing to do.
pub fn missed_by_lingxia(theme: &Theme, problem: &Problem) -> String {
    let look = problem.appearance.trim_start_matches("high-contrast-");
    let About::Pair {
        ink,
        ground,
        ratio,
        needed,
    } = &problem.about
    else {
        let what = problem.message.split("; ").next().unwrap_or_default();
        return format!(
            "in high contrast, which LingXia makes, {what} in {look}. Your theme is fine, there is nothing to change; please report it."
        );
    };
    // One of the author's own may be on two grounds that no single color shows on.
    let end = if theme.own.contains_key(ink) {
        ", which no color reaches on all it is drawn on. Your theme is fine, there is nothing to change."
    } else {
        ". Your theme is fine, there is nothing to change; please report it."
    };
    format!(
        "in high contrast, which LingXia makes, {} on {} is {} in {look} and should be {}{end}",
        called(theme, ink),
        called(theme, ground),
        ratio_text(*ratio),
        needed_text(*needed)
    )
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

fn misses(theme: &Theme, owner: Owner, pack: &Pack, shown: &[String]) -> Vec<Fault> {
    let problems = lingxia_theme::check(pack);
    let (groups, rest) = grouped(theme, &problems);
    // Each looks for its color on its own, which takes long where several stand in each other's way.
    let said: Vec<(String, Option<String>)> = std::thread::scope(|scope| {
        let searches: Vec<_> = groups
            .iter()
            .map(|group| scope.spawn(move || missed(theme, owner, pack, group, shown)))
            .collect();
        searches
            .into_iter()
            .map(|search| search.join().expect("a search ends"))
            .collect()
    });
    let mut faults = Vec::new();
    for (at, (group, (text, moved))) in groups.iter().zip(&said).enumerate() {
        // One line for one color to write, whatever it is in the way of.
        let settled = moved.as_ref().is_some_and(|moved| {
            groups
                .iter()
                .zip(&said)
                .enumerate()
                .any(|(place, (other, (_, instead)))| {
                    other.look == group.look
                        && (other.name == *moved || place < at && instead.as_ref() == Some(moved))
                })
        });
        if !settled {
            faults.push(Fault {
                at: group.at,
                text: text.clone(),
            });
        }
    }
    let crowded = theme.own.len() > lingxia_theme::APP_COLOR_LIMIT;
    // What no written color explains: the first line, so that nothing passes unsaid.
    let unsaid = rest.iter().filter(|problem| match seen_in(problem) {
        // It goes with what is said of the same look.
        Some(look) => !groups.iter().any(|group| group.look == look),
        // Too many colors are said at the line of the first one too many.
        None => !(crowded && problem.places.is_empty()),
    });
    faults.extend(unsaid.map(|problem| Fault {
        at: At { file: 0, line: 1 },
        text: problem.to_string(),
    }));
    faults
}

/// `4.5:1`, `3:1`, `1.2:1`.
fn needed_text(ratio: f64) -> String {
    let text = format!("{ratio:.2}");
    format!("{}:1", text.trim_end_matches('0').trim_end_matches('.'))
}

/// The color `name` has in `look`.
fn color_of(pack: &Pack, name: &str, look: usize, high_contrast: bool) -> Option<Rgba> {
    let at = resolved(pack, APPEARANCES[look], high_contrast)?;
    match Role::from_name(name) {
        Some(role) => Some(at.color(role)),
        None => at.app.get(name).copied(),
    }
}

/// What is wrong with one color in one look: its worst pair, and what to write; and the name of the
/// color to write when that is another one.
fn missed(
    theme: &Theme,
    owner: Owner,
    pack: &Pack,
    group: &Group,
    shown: &[String],
) -> (String, Option<String>) {
    let (name, look) = (group.name.as_str(), group.look);
    let looks = LOOKS[look];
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
    let worst = group
        .problems
        .iter()
        .min_by(|a, b| {
            let by_shortfall = shortfall(a).total_cmp(&shortfall(b));
            known(a).cmp(&known(b)).then(by_shortfall)
        })
        .expect("a group has a problem");
    let color = |name: &str| color_of(pack, name, look, false);
    let hex = |name: &str| color(name).map_or(String::new(), Rgba::hex);
    // The other color of the pair, when another file writes it.
    let beside = |other: &str| match line_of(theme, other, look) {
        Some(at) if at.file != group.at.file => format!(" ({other}: {})", place(shown, at)),
        _ => String::new(),
    };
    let label = name
        .strip_prefix("on-")
        .is_some_and(|fill| theme.own.contains_key(fill));
    let me = called(theme, name);
    let mut moved = None;
    let mut way = |other: &str, there: &str| {
        let (way, instead) = way(theme, owner, pack, name, look, other, there);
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
                && Role::from_name(ink).is_some_and(lingxia_theme::gives_way);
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
    (text, moved)
}

/// What to write for `name` in `look`: the nearest color `there`. Where none is, another color is
/// in the way: that one is named, with a color that makes room.
fn way(
    theme: &Theme,
    owner: Owner,
    pack: &Pack,
    name: &str,
    look: usize,
    other: &str,
    there: &str,
) -> (String, Option<String>) {
    let search = |moved: &str| nearest(theme, owner, pack, moved, look, &[name, moved]);
    if let Some(near) = search(name) {
        return (format!("; {} is the nearest {there}", near.hex()), None);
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
    if let Some((other, near)) = found {
        let text = format!(
            r#"; no other tone does, so write "{other}": {{ "{}": "{}" }}"#,
            LOOKS[look],
            near.hex()
        );
        return (text, Some((*other).to_owned()));
    }
    let light =
        |name: &str| color_of(pack, name, look, false).map_or(0.0, |color| color.luminance());
    let further = if light(other) > light(name) {
        "lighter"
    } else {
        "darker"
    };
    let other = called(theme, other);
    let text = format!("; no other tone does, so make {other} {further}");
    (text, None)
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
    if !lingxia_theme::check(&ship(&one, owner, "")).is_empty() {
        return String::new();
    }
    format!(
        r#", or write "accent": "{}" without a look and LingXia fits it"#,
        paint.color.hex()
    )
}

/// `theme` with `color` for `name` in `look`, when a single value may be written for it.
fn with(theme: &Theme, name: &str, look: usize, color: Rgba) -> Option<Theme> {
    let mut theme = theme.clone();
    let at = line_of(&theme, name, look).unwrap_or(At { file: 0, line: 1 });
    let paint = Paint {
        color,
        named: true,
        at,
    };
    if let Some((list, place)) = place_in(name) {
        let looks = theme.lists.get_mut(list)?;
        let mut series = looks[look].clone().or_else(|| looks[1 - look].clone())?;
        *series.get_mut(place)? = paint;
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
    let problems = lingxia_theme::check_look(&ship(theme, owner, ""), APPEARANCES[look]);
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
    pack: &Pack,
    name: &str,
    look: usize,
    settled: &[&str],
) -> Option<Rgba> {
    let start = color_of(pack, name, look, false)?;
    let before = missing(theme, owner, look);
    let found = |alpha: u8| {
        let mut second = None;
        let first = walk(start, look, alpha, |color| {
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
        first.or(second)
    };
    let alpha = start.0[3];
    // A color that lets its ground through may only show without doing so.
    found(alpha).or_else(|| (alpha < 255).then(|| found(255))?)
}

/// The color nearest `start` in lightness that `passes`, first the way its look leans.
fn walk(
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

/// The color to change for `hint`, when it is about colors the author wrote.
fn to_change(theme: &Theme, look: usize, hint: Hint) -> Option<Role> {
    let at = |role: Role| line_of(theme, role.name(), look);
    let first = |roles: [Role; 2]| roles.into_iter().find(|&role| at(role).is_some());
    // The same color written twice is meant.
    let twice = |one: Role, other: Role| {
        let color = |role: Role| paint_of(theme, role.name(), look).map(|paint| paint.color);
        color(one).is_some() && color(one) == color(other)
    };
    match hint {
        Hint::Same { over, under } if twice(over, under) => None,
        Hint::Alike { status, other } if twice(status, other) => None,
        Hint::OneSeries { one, other, .. } if twice(one, other) => None,
        // A shell like its canvas is how an app looked before there was one.
        Hint::Same {
            over: Role::Shell, ..
        } => None,
        Hint::Same { over, under } => first([under, over]),
        Hint::Below { over, under } => first([over, under]),
        Hint::Alike { status, other } => at(status).and(at(other)).map(|_| status),
        Hint::OneSeries { one, other, .. } => at(one).and(at(other)).map(|_| other),
        Hint::Held { .. } | Hint::Link { .. } | Hint::Edge { .. } => None,
    }
}

/// `hint` as a warning at the line of `named`, which `near` settles.
fn warning(theme: &Theme, look: usize, named: Role, hint: Hint, near: Rgba) -> Option<Fault> {
    let near = near.hex();
    let me = called(theme, named.name());
    let said = |role: Role| called(theme, role.name());
    let looks = LOOKS[look];
    let text = match hint {
        Hint::Same { over, under } => {
            let other = if named == over { under } else { over };
            format!(
                "{me} is nearly {} in {looks}, so cards show only by their edge; {near} sets them off",
                said(other)
            )
        }
        Hint::Below { over, under } if named == over => format!(
            "{me} is darker than {} in {looks}, so it looks like a hole; {near} lies above it",
            said(under)
        ),
        Hint::Below { over, .. } => format!(
            "{me} is lighter than {} in {looks}, which looks like a hole; {near} lies under it",
            said(over)
        ),
        Hint::Alike { other, .. } => format!(
            "{me} looks like {} in {looks}; {near} is told apart from it",
            said(other)
        ),
        Hint::OneSeries { one, reader, .. } => format!(
            "{me} looks like {} to a {reader} reader in {looks}; {near} is told apart from it",
            said(one)
        ),
        Hint::Held { .. } | Hint::Link { .. } | Hint::Edge { .. } => return None,
    };
    let at = line_of(theme, named.name(), look)?;
    Some(Fault { at, text })
}

/// Whether `hint` is about `role` in a way another color for it settles.
fn concerns(theme: &Theme, look: usize, hint: Hint, role: Role) -> bool {
    let written = |role: Role| line_of(theme, role.name(), look).is_some();
    match hint {
        Hint::Same { over, under } | Hint::Below { over, under } => [over, under].contains(&role),
        Hint::Alike { status: one, other } | Hint::OneSeries { one, other, .. } => {
            [one, other].contains(&role) && written(one) && written(other)
        }
        Hint::Held { .. } | Hint::Link { .. } | Hint::Edge { .. } => false,
    }
}

/// The color for `role` nearest its own that passes and about which nothing is left to advise.
fn settling(theme: &Theme, owner: Owner, look: usize, role: Role) -> Option<Rgba> {
    let start = color_of(&ship(theme, owner, ""), role.name(), look, false)?;
    walk(start, look, 255, |color| {
        let theme = with(theme, role.name(), look, color)?;
        let pack = ship(&theme, owner, "");
        let left = lingxia_theme::advise_look(&pack, APPEARANCES[look]);
        let settled = !left
            .iter()
            .any(|advice| concerns(&theme, look, advice.hint, role));
        Some(settled && lingxia_theme::check_look(&pack, APPEARANCES[look]).is_empty())
    })
}

/// What became of every color written for fewer looks than there are, one line for each.
pub fn fates(reading: &Reading, owner: Owner) -> Vec<String> {
    let (theme, Some(pack)) = (&reading.theme, &reading.pack) else {
        return Vec::new();
    };
    let mut lines: Vec<(At, Vec<String>)> = Vec::new();
    let singles = theme
        .colors
        .iter()
        .filter(|(name, _)| *name == "accent" || kind_of(name) == Some(Kind::One))
        .chain(theme.own.iter().map(|(name, own)| (name, &own.looks)));
    for (name, looks) in singles {
        let [Some(light), Some(dark)] = filled(theme, name, looks) else {
            continue;
        };
        if light.named && dark.named {
            continue;
        }
        let single = light.color == dark.color;
        let parts: Vec<Option<String>> = [light, dark]
            .iter()
            .enumerate()
            .map(|(look, paint)| {
                let made = color_of(pack, name, look, false)?;
                if made == paint.color {
                    return Some(String::new());
                }
                let lighter = made.oklch().l > paint.color.oklch().l;
                let why = match (name.as_str(), lighter) {
                    ("accent", false) => " (darker, to read as a link)",
                    ("accent", true) => " (lighter, to read as a link)",
                    (_, false) => " (darker, to show there)",
                    (_, true) => " (lighter, to show there)",
                };
                Some(format!("{}{why}", made.hex()))
            })
            .collect();
        let [Some(in_light), Some(in_dark)] = &parts[..] else {
            continue;
        };
        let said = match (in_light.is_empty(), in_dark.is_empty()) {
            (true, true) => "as written in light and dark".to_owned(),
            _ => [(in_light, "light"), (in_dark, "dark")]
                .map(|(part, look)| match part.split_once(' ') {
                    _ if part.is_empty() => format!("as written in {look}"),
                    Some((hex, why)) => format!("{hex} in {look} {why}"),
                    None => format!("{part} in {look}"),
                })
                .join(", "),
        };
        let head = if single {
            format!("{name} {}", light.color.hex())
        } else {
            name.clone()
        };
        let mut said = vec![format!("{head}: {said}")];
        if name == "accent" && single {
            said.extend(buttons(theme, owner, pack, light.color));
        }
        lines.push((light.at.min(dark.at), said));
    }
    for (name, looks) in &theme.lists {
        for look in 0..2 {
            // A list named for this look is used as it stands.
            let (None, Some(series)) = (
                looks[look]
                    .as_ref()
                    .filter(|series| series.iter().all(|paint| paint.named)),
                looks[look].as_ref().or(looks[1 - look].as_ref()),
            ) else {
                continue;
            };
            let made: Vec<String> = (1..=series.len())
                .filter_map(|place| color_of(pack, &format!("{name}-{place}"), look, false))
                .map(Rgba::hex)
                .collect();
            let as_written = made
                .iter()
                .zip(series)
                .all(|(made, paint)| *made == paint.color.hex());
            let said = if as_written {
                "as written".to_owned()
            } else {
                made.join(", ")
            };
            lines.push((
                series[0].at,
                vec![format!("{name} in {}: {said}", LOOKS[look])],
            ));
        }
    }
    lines.extend(moved(theme, owner));
    lines.sort_by_key(|(at, _)| *at);
    lines.into_iter().flat_map(|(_, said)| said).collect()
}

/// LingXia's colors that moved for those of the author, each with the reason, at the line of one.
fn moved(theme: &Theme, owner: Owner) -> Vec<(At, Vec<String>)> {
    let mut lines: Vec<(Role, At, Vec<String>)> = Vec::new();
    for (look, looks) in LOOKS.iter().enumerate() {
        for Given {
            role,
            color,
            lighter,
            why,
        } in given(theme, owner, look)
        {
            // A state written once has a line of its own.
            if kind_of(role.name()) == Some(Kind::One) && theme.colors.contains_key(role.name()) {
                continue;
            }
            let line = |name: &str| line_of(theme, name, look);
            let the = |role: Role| match line(role.name()) {
                Some(_) => format!("your {}", role.name()),
                None => role.name().to_owned(),
            };
            let verb = |role: Role| match role.name().starts_with("text") {
                true => "read",
                false => "show",
            };
            let way = if lighter { "lighter" } else { "darker" };
            let (why, at) = match &why {
                Why::On(ground) => (
                    format!("{way}, to {} on {}", verb(role), the(*ground)),
                    line(ground.name()),
                ),
                Why::Tint(ground) => (
                    format!("in the tint of {}", the(*ground)),
                    line(ground.name()),
                ),
                Why::Beside(other) => (
                    format!("{way}, to stay a step from {}", the(*other)),
                    line(other.name()),
                ),
                Why::Under(other) => (format!("a step below {}", the(*other)), line(other.name())),
                Why::Over(other) => (format!("a step above {}", the(*other)), line(other.name())),
                Why::For(ink) => (
                    format!("{way}, so that {} {}s", the(*ink), verb(*ink)),
                    line(ink.name()),
                ),
            };
            let said = format!("{} in {looks} ({why})", color.hex());
            let at = at.unwrap_or(At { file: 0, line: 1 });
            match lines.iter_mut().find(|(known, ..)| *known == role) {
                Some((.., parts)) => parts.push(said),
                None => lines.push((role, at, vec![said])),
            }
        }
    }
    lines
        .into_iter()
        .map(|(role, at, parts)| (at, vec![format!("{}: {}", role.name(), parts.join(", "))]))
        .collect()
}

/// How a full accent, as under a button, came out, and how to have it in the very color.
fn buttons(theme: &Theme, owner: Owner, pack: &Pack, accent: Rgba) -> Option<String> {
    if theme.colors.contains_key("accent-solid") {
        return None;
    }
    let made: Vec<Rgba> = (0..2)
        .filter_map(|look| color_of(pack, "accent-solid", look, false))
        .collect();
    let [light, dark] = made[..] else { return None };
    if [light, dark] == [accent; 2] {
        return None;
    }
    let mut exact = theme.clone();
    let paint = Paint {
        color: accent,
        named: false,
        at: At { file: 0, line: 1 },
    };
    exact
        .colors
        .insert("accent-solid".to_owned(), [Some(paint); 2]);
    let shipped = ship(&exact, owner, "");
    let kept = (0..2).all(|look| color_of(&shipped, "accent-solid", look, false) == Some(accent));
    let way = if kept && lingxia_theme::check(&shipped).is_empty() {
        let hex = accent.hex();
        format!(r#"; for buttons in {hex} write "colors": {{ "accent-solid": "{hex}" }}"#)
    } else {
        String::new()
    };
    let shown = if light == dark {
        light.hex()
    } else {
        format!("{} in light, {} in dark", light.hex(), dark.hex())
    };
    Some(format!("  buttons: {shown}{way}"))
}

/// Every pair of each color of the author's own with its ratio, one line for a pair.
pub fn own_pairs(pack: &Pack) -> Vec<String> {
    let looks: Vec<ResolvedTheme> = [false, true]
        .into_iter()
        .flat_map(|strong| APPEARANCES.map(|appearance| resolved(pack, appearance, strong)))
        .flatten()
        .collect();
    let mut lines = Vec::new();
    for (name, color) in &pack.colors {
        let pairs: Vec<(String, String)> = if color.usage == ColorUse::Fill {
            vec![(format!("on-{name}"), name.clone())]
        } else {
            let on = |ground: &String| (name.clone(), ground.clone());
            color.on.iter().map(on).collect()
        };
        for (ink, ground) in pairs {
            let ratios: Vec<String> = looks
                .iter()
                .filter_map(|at| {
                    let pick = |name: &str| match Role::from_name(name) {
                        Some(role) => Some(at.color(role)),
                        None => at.app.get(name).copied(),
                    };
                    let (ink, ground) = (pick(&ink)?, pick(&ground)?);
                    Some(ratio_text(contrast(
                        lingxia_theme::over(ink, ground),
                        ground,
                    )))
                })
                .collect();
            if let [light, dark, strong_light, strong_dark] = &ratios[..] {
                lines.push(format!(
                    "{ink} on {ground}: {light} in light, {dark} in dark; with high contrast {strong_light} and {strong_dark}"
                ));
            }
        }
    }
    lines
}
