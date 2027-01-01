//! From theme files to the [`Pack`] a build ships: completed, every color written once for both
//! looks fitted to each, and proven to read.

use std::cell::OnceCell;
use std::path::Path;

use super::file::{self, At, Chain, Fault, Kind, LOOKS, Owner, Paint, Theme, kind_of};
use super::fonts::{self, Found};
use lingxia_theme::reader::build::*;
use lingxia_theme::{
    About, Advice, ColorUse, Given, Hint, Pack, Problem, ResolvedTheme, Rgba, Role, Why, contrast,
    ratio_text,
};

/// A theme read from its files, with everything that is wrong with it.
pub struct Reading {
    pub chain: Chain,
    pub theme: Theme,
    /// `None` when a file could not be read, so that nothing true can be made of the rest.
    pub pack: Option<Pack>,
    /// The files it draws in, and what is to be said of them.
    pub fonts: Found,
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
    let mut fonts = fonts::inspect(&mut theme, &super::languages(path, owner));
    chain.faults.append(&mut fonts.faults);
    if let Some(fault) = super::too_early(&theme, path, owner) {
        chain.faults.push(fault);
    }
    let pack = chain.whole.then(|| {
        let (pack, issues) = judge(
            &theme,
            owner,
            name,
            Some(&|at| place(&chain.shown, at)),
            |_| {},
        );
        chain
            .faults
            .extend(issues.into_iter().map(|issue| issue.fault));
        pack
    });
    chain.faults.sort_by_key(|fault| fault.at);
    Reading {
        chain,
        theme,
        pack,
        fonts,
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

    /// What passes and may still not be meant, about what the author wrote, as `faults` is said.
    pub fn warnings(&self, owner: Owner) -> Vec<String> {
        self.advice(owner)
            .0
            .iter()
            .chain(&self.fonts.warnings)
            .map(|fault| format!("{}: {}", place(&self.chain.shown, fault.at), fault.text))
            .collect()
    }

    /// The rest of it: about colors that were computed, and about the lxapps in a host.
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
        let files = |face: &file::Face| !face.font.files().is_empty();
        let part = (owner == Owner::Host
            && !self.theme.text.is_empty()
            && self.theme.font.iter().flatten().any(files))
        .then_some("an lxapp with a theme.json of its own takes the font and not the text-size");
        let colors = self.advice(owner).1.iter().map(plain);
        colors.chain(part.map(str::to_owned)).collect()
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
        let single = light.color == dark.color;
        let head = if single {
            format!("{name} {}", light.color.hex())
        } else {
            name.clone()
        };
        let separate = light.named && dark.named;
        if name == "accent-solid"
            || (name == "accent" && separate && !theme.colors.contains_key("accent-solid"))
        {
            let head = if name == "accent" { "buttons" } else { &head };
            if let Some((description, _)) = button_colors(pack, [light.color, dark.color]) {
                lines.push((
                    light.at.min(dark.at),
                    vec![format!("{head}: {description}")],
                ));
            }
            continue;
        }
        if separate {
            continue;
        }
        let parts: Vec<Option<String>> = [light, dark]
            .iter()
            .enumerate()
            .map(|(look, paint)| {
                let made = color_of(pack, name, look, false)?;
                if made == paint.color {
                    return Some(String::new());
                }
                let lighter = made.oklch().l > paint.color.oklch().l;
                let way = if lighter { "lighter" } else { "darker" };
                let why = if name == "accent" {
                    "to read as a link"
                } else {
                    "to show there"
                };
                Some(format!("{} ({way}, {why})", made.hex()))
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
                    .filter(|series| series.iter().flatten().all(|paint| paint.named)),
                looks[look].as_ref().or(looks[1 - look].as_ref()),
            ) else {
                continue;
            };
            let Some(first) = series.iter().flatten().next() else {
                continue;
            };
            let made: Vec<String> = (1..=series.len())
                .filter_map(|place| color_of(pack, &format!("{name}-{place}"), look, false))
                .map(Rgba::hex)
                .collect();
            let as_written = made
                .iter()
                .zip(series)
                .all(|(made, paint)| paint.is_none_or(|paint| *made == paint.color.hex()));
            let said = if as_written {
                "as written".to_owned()
            } else {
                made.join(", ")
            };
            lines.push((first.at, vec![format!("{name} in {}: {said}", LOOKS[look])]));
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

fn button_text(ink: Rgba) -> &'static str {
    if ink == Rgba([255; 4]) {
        "white"
    } else {
        "near-black"
    }
}

/// The fill and the text of buttons in each look, and whether both fills are as `written`.
fn button_colors(pack: &Pack, written: [Rgba; 2]) -> Option<(String, bool)> {
    let look = |index: usize| {
        let theme = resolved(pack, APPEARANCES[index], false)?;
        let fill = theme.color(Role::AccentSolid);
        let way = match fill.oklch().l > written[index].oklch().l {
            true => "lighter",
            false => "darker",
        };
        let made = (fill != written[index]).then(|| (fill.hex(), way));
        Some((made, button_text(theme.color(Role::OnAccentSolid))))
    };
    let ((light, light_ink), (dark, dark_ink)) = (look(0)?, look(1)?);
    let unchanged = light.is_none() && dark.is_none();
    let fill = |made: &Option<(String, &str)>, at: &str| match made {
        Some((hex, way)) => format!("{hex} in {at} ({way})"),
        None => format!("as written in {at}"),
    };
    let description = if light_ink != dark_ink {
        format!(
            "{} with {light_ink} text, {} with {dark_ink} text",
            fill(&light, "light"),
            fill(&dark, "dark")
        )
    } else if light == dark {
        format!("{}, with {light_ink} text", fill(&light, "light and dark"))
    } else {
        format!(
            "{}, {}, with {light_ink} text",
            fill(&light, "light"),
            fill(&dark, "dark")
        )
    };
    Some((description, unchanged))
}

fn buttons(theme: &Theme, owner: Owner, pack: &Pack, accent: Rgba) -> Option<String> {
    if theme.colors.contains_key("accent-solid") {
        return None;
    }
    let (shown, unchanged) = button_colors(pack, [accent; 2])?;
    if unchanged {
        return Some(format!("  buttons: {shown}"));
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
        let ink = button_text(color_of(&shipped, "on-accent-solid", 0, false)?);
        format!(
            r#"; for buttons in {hex} write "colors": {{ "accent-solid": "{hex}" }}, with {ink} text"#
        )
    } else {
        String::new()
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
