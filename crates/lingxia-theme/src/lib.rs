//! Theme packs: color roles per appearance plus numeric scales, resolved for user
//! preferences into one palette every renderer and host chrome paints from.

mod color;
mod colorspace;
mod derive;
mod fit;
mod font;
mod generated;
mod give;
mod glass;
mod ground;
mod looks;
mod lxapp;
mod origin;
mod place;
pub mod reader;

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

pub use color::{
    Color, ColorError, ColorMix, Cone, Oklch, Rgba, SYSTEM_COLORS, contrast, distance,
    ensure_contrast, over, parse_color, ratio_text,
};
pub use colorspace::{ColorSpace, HueMethod, mix_rgba};
pub use fit::{fit, fit_solid, fit_status, label_on};
pub use font::{FONTS_DIR, Font, Fonts, PackedFont, Worn, with_host_fonts};
pub use generated::{COMPOSITE_CONTRAST, CONTRAST, ROLE_COUNT, Role, SCALE_STEPS, Tier};
pub use give::{Given, Why, give_way, gives_way};
pub use glass::GlassMode;
pub use ground::{GroundSteps, LEAST_SHARE, share_over};
pub use looks::{ThemeLooks, installed_looks, looks};
pub use lxapp::{HostRoleUse, host_role_use, lxapp_pack, without_host_roles};

/// The pack shipped when a host names none.
pub fn default_pack() -> Pack {
    static DEFAULT: LazyLock<Pack> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../packs/default.json")).expect("default pack parses")
    });
    DEFAULT.clone()
}

static APP_THEMES: LazyLock<Mutex<HashMap<String, Worn>>> = LazyLock::new(Default::default);

/// Sets or clears the theme of an lxapp's pages, keyed by its app session's View worker key,
/// before they are created; page hosts read it at creation.
pub fn set_app_theme(key: &str, theme: Option<Worn>) {
    let mut themes = APP_THEMES.lock().unwrap_or_else(|p| p.into_inner());
    match theme {
        Some(theme) => themes.insert(key.to_owned(), theme),
        None => themes.remove(key),
    };
}

/// The theme registered for `key`, if any.
pub fn app_theme(key: &str) -> Option<Worn> {
    APP_THEMES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(key)
        .cloned()
}

/// `pack` with every role a person chooses, the accent seed and every scale step it leaves out
/// taken from the default pack, so a pack may be only its accent. [`resolve`] computes the rest,
/// its near-blacks included, from the pack's own colors.
pub fn complete(mut pack: Pack) -> Pack {
    let base = default_pack();
    let accent = Role::Accent.name();
    let set = &mut pack.appearance;
    if pack.accent.is_none() && !(set.light.contains_key(accent) && set.dark.contains_key(accent)) {
        pack.accent = base.accent;
    }
    for (colors, defaults) in [
        (&mut set.light, base.appearance.light),
        (&mut set.dark, base.appearance.dark),
    ] {
        for (name, color) in defaults {
            if !NEAR_BLACKS.iter().any(|role| role.name() == name) {
                colors.entry(name).or_insert(color);
            }
        }
    }
    for (values, defaults) in [
        (&mut pack.typography.scale, base.typography.scale),
        (&mut pack.typography.leading, base.typography.leading),
        (&mut pack.shape.radius, base.shape.radius),
    ] {
        for (key, value) in defaults {
            values.entry(key).or_insert(value);
        }
    }
    pack.glass = pack.glass.or(base.glass);
    pack
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub name: String,
    pub version: u32,
    /// Where a design system's names for the generated tokens come from. Nothing at run time reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<String>,
    #[serde(default)]
    pub appearance: Appearances,
    #[serde(
        default,
        deserialize_with = "place::app_colors",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub colors: BTreeMap<String, AppColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<Accent>,
    #[serde(default, rename = "type")]
    pub typography: Typography,
    /// Left out where the theme says nothing, for [`with_host_fonts`] to fill in.
    #[serde(default, skip_serializing_if = "Fonts::is_empty")]
    pub font: Fonts,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub space: Space,
    #[serde(default)]
    pub motion: Motion,
    /// Left out, the theme it extends decides, then the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass: Option<GlassMode>,
}

pub type Colors = BTreeMap<String, Rgba>;

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Appearances {
    pub light: Colors,
    pub dark: Colors,
    #[serde(
        rename = "high-contrast-light",
        skip_serializing_if = "Option::is_none"
    )]
    pub high_contrast_light: Option<Colors>,
    #[serde(rename = "high-contrast-dark", skip_serializing_if = "Option::is_none")]
    pub high_contrast_dark: Option<Colors>,
}

/// At most this many app colors, so each look's map stays small.
pub const APP_COLOR_LIMIT: usize = 32;

/// A color an app names for itself, proven against the surface roles it is drawn on.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AppColor {
    pub light: Rgba,
    pub dark: Rgba,
    /// Without one, high contrast boosts the color as it does an authored role.
    #[serde(
        default,
        rename = "high-contrast-light",
        skip_serializing_if = "Option::is_none"
    )]
    pub high_contrast_light: Option<Rgba>,
    #[serde(
        default,
        rename = "high-contrast-dark",
        skip_serializing_if = "Option::is_none"
    )]
    pub high_contrast_dark: Option<Rgba>,
    #[serde(rename = "use")]
    pub usage: ColorUse,
    /// The surface roles it appears on; a fill is held to its label and advised on these.
    #[serde(default = "default_grounds")]
    pub on: Vec<String>,
    /// A fill's label color; in a look without one, `text` or `on-accent`, whichever reads more.
    #[serde(default, rename = "on-color", skip_serializing_if = "Option::is_none")]
    pub on_color: Option<LabelColor>,
}

/// The color of a fill's label: one for both looks, or each look's own.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum LabelColor {
    Both(Rgba),
    Looks {
        #[serde(skip_serializing_if = "Option::is_none")]
        light: Option<Rgba>,
        #[serde(skip_serializing_if = "Option::is_none")]
        dark: Option<Rgba>,
    },
}

impl AppColor {
    /// The label color written for `appearance`.
    pub fn label(&self, appearance: Appearance) -> Option<Rgba> {
        match (self.on_color?, appearance) {
            (LabelColor::Both(color), _) => Some(color),
            (LabelColor::Looks { light, .. }, Appearance::Light) => light,
            (LabelColor::Looks { dark, .. }, Appearance::Dark) => dark,
        }
    }
}

fn default_grounds() -> Vec<String> {
    vec![Role::Surface.name().to_owned()]
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ColorUse {
    /// Marks and edges, 3:1 against each surface it is on.
    Graphic,
    /// Text, 4.5:1 against each surface it is on.
    Text,
    /// A solid that carries a label, named `on-<name>`, at 4.5:1.
    Fill,
}

impl ColorUse {
    /// The contrast it needs on each ground.
    pub fn ratio(self) -> f32 {
        match self {
            ColorUse::Graphic => 3.0,
            ColorUse::Text | ColorUse::Fill => 4.5,
        }
    }
}

/// The color every derived role starts from. Accent roles the pack wrote are used as written and
/// the rest come from the seed. With `derive`, a user accent preference replaces the seed and the
/// whole accent family then comes from it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Accent {
    #[serde(deserialize_with = "place::seed")]
    pub seed: Rgba,
    #[serde(default)]
    pub derive: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Typography {
    #[serde(skip_serializing_if = "Families::is_system")]
    pub family: Families,
    pub scale: BTreeMap<String, f32>,
    pub leading: BTreeMap<String, f32>,
}

/// The faces a pack of 0.41 names for `sans-serif`, `serif` and `monospace`: a family the lxapp
/// declares with `@font-face`, or `system`. Builds write [`Pack::font`] instead.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, default)]
pub struct Families {
    pub sans: String,
    pub serif: String,
    pub mono: String,
}

impl Default for Families {
    fn default() -> Self {
        let system = || SYSTEM_FAMILY.to_owned();
        Families {
            sans: system(),
            serif: system(),
            mono: system(),
        }
    }
}

/// The family name that means the platform's own face.
pub const SYSTEM_FAMILY: &str = "system";

impl Families {
    fn is_system(&self) -> bool {
        self.declared().iter().all(Option::is_none)
    }

    /// Each slot's declared family, `None` for the platform's.
    pub fn declared(&self) -> [Option<&str>; 3] {
        [&self.sans, &self.serif, &self.mono]
            .map(|name| (name != SYSTEM_FAMILY).then_some(name.as_str()))
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Shape {
    pub radius: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Space {
    pub unit: f32,
}

impl Default for Space {
    fn default() -> Self {
        Space { unit: 4.0 }
    }
}

/// Durations in milliseconds, three easings as CSS timing functions (`easing` is the
/// standard one, for a change in place; `enter` and `exit` for what arrives and leaves).
/// Pages name them: `duration-fast`, `ease-enter`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Motion {
    pub fast: u32,
    pub base: u32,
    pub slow: u32,
    pub easing: String,
    pub enter: String,
    pub exit: String,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            fast: 150,
            base: 200,
            slow: 300,
            easing: "cubic-bezier(0, 0, 0.2, 1)".into(),
            enter: "cubic-bezier(0, 0, 0.2, 1)".into(),
            exit: "cubic-bezier(0.4, 0, 1, 1)".into(),
        }
    }
}

/// Whether `value` is a timing function a transition takes: a keyword, or a cubic bezier
/// whose two x coordinates lie in 0–1.
pub fn is_easing(value: &str) -> bool {
    if matches!(
        value,
        "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out"
    ) {
        return true;
    }
    let Some(points) = value
        .strip_prefix("cubic-bezier(")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    let points: Vec<Option<f64>> = points
        .split(',')
        .map(|point| point.trim().parse().ok().filter(|n: &f64| n.is_finite()))
        .collect();
    matches!(points[..], [Some(x1), Some(_), Some(x2), Some(_)]
        if (0.0..=1.0).contains(&x1) && (0.0..=1.0).contains(&x2))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

/// User preferences; the host resolves `auto` appearance from the OS before this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub appearance: Appearance,
    pub high_contrast: bool,
    pub accent: Option<Rgba>,
    pub text_scale: f32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            appearance: Appearance::Light,
            high_contrast: false,
            accent: None,
            text_scale: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTheme {
    pub appearance: Appearance,
    pub high_contrast: bool,
    pub palette: [Rgba; ROLE_COUNT],
    /// App colors by name, with `on-<name>` for each fill's label.
    pub app: BTreeMap<String, Rgba>,
    pub typography: Typography,
    pub shape: Shape,
    pub space: Space,
    pub motion: Motion,
    pub glass: Option<GlassMode>,
    pub text_scale: f32,
}

impl ResolvedTheme {
    pub fn color(&self, role: Role) -> Rgba {
        self.palette[role as usize]
    }
}

const ACCENT_FAMILY: [Role; 7] = [
    Role::Accent,
    Role::OnAccent,
    Role::AccentSoft,
    Role::OnAccentSoft,
    Role::Focus,
    Role::AccentSolid,
    Role::OnAccentSolid,
];

/// Fixed roles a pack may leave out, taken from its own dark canvas.
const NEAR_BLACKS: [Role; 3] = [Role::Scrim, Role::Media, Role::MediaCanvas];

/// The pack resolved for `prefs`: its authored and fixed roles as written, boosted under high
/// contrast, then every derived role it left out, built to pass its pairs. A color the pack
/// wrote is proven by [`check`], not here.
pub fn resolve(pack: &Pack, prefs: &Prefs) -> Result<ResolvedTheme, String> {
    resolve_as(pack, prefs, true)
}

/// [`resolve`] without the slow step that parts the chart colors for color-blind readers. They only
/// move where they still pass, so every pair passes or misses as in the finished theme.
pub fn resolve_draft(pack: &Pack, prefs: &Prefs) -> Result<ResolvedTheme, String> {
    resolve_as(pack, prefs, false)
}

fn resolve_as(pack: &Pack, prefs: &Prefs, parted: bool) -> Result<ResolvedTheme, String> {
    let (normal, explicit_hc) = colors_for(pack, prefs.appearance, prefs.high_contrast);
    let seeded = pack.accent.filter(|accent| accent.derive);
    // Only a user accent overrides what the pack wrote for its own seed.
    let picked = seeded.is_some_and(|accent| prefs.accent.is_some_and(|user| user != accent.seed));
    let mut palette = [Rgba([0, 0, 0, 255]); ROLE_COUNT];
    let mut written = [false; ROLE_COUNT];
    let mut locked = [false; ROLE_COUNT];
    for role in Role::ALL {
        // The knob follows the track, so a user accent drops a written one with the family.
        if picked && (ACCENT_FAMILY.contains(&role) || role == Role::Knob) {
            continue;
        }
        let slot = role as usize;
        if derive::is_shade(role) {
            continue;
        }
        if let Some(color) = explicit_hc.and_then(|hc| hc.get(role.name())) {
            palette[slot] = *color;
            written[slot] = true;
            locked[slot] = true;
            continue;
        }
        if let Some(color) = normal.get(role.name()) {
            palette[slot] = *color;
            written[slot] = true;
            continue;
        }
        palette[slot] = match role {
            _ if role.tier() == Tier::Derived => continue,
            Role::Knob => Some(Rgba([255, 255, 255, 255])),
            _ if NEAR_BLACKS.contains(&role) => near_black(pack, normal, role, prefs.appearance),
            _ => None,
        }
        .ok_or_else(|| format!("THEME: {} has no {}", pack.name, role.name()))?;
    }
    let seed = match seeded {
        Some(accent) => prefs.accent.unwrap_or(accent.seed),
        None if written[Role::Accent as usize] => palette[Role::Accent as usize],
        None => pack
            .accent
            .map(|accent| accent.seed)
            .ok_or_else(|| format!("THEME: {} has no accent", pack.name))?,
    };
    // The overlay and the shell are in place before the boost, so text is boosted on them too.
    let dark = prefs.appearance == Appearance::Dark;
    let mut placed = written;
    for (role, ground) in [
        (
            Role::SurfaceOverlay,
            derive::overlay(palette[Role::SurfaceRaised as usize], dark),
        ),
        (
            Role::Shell,
            derive::shell(palette[Role::Canvas as usize], dark, |_| true),
        ),
    ] {
        if !written[role as usize] {
            palette[role as usize] = ground;
            placed[role as usize] = true;
        }
    }
    // The boost can move a written fill before its label and states are resolved.
    let normal_solid = if written[Role::AccentSolid as usize] {
        palette[Role::AccentSolid as usize]
    } else {
        derive::seed_solid(seed, dark)
    };
    if prefs.high_contrast {
        for _ in 0..2 {
            for &(foreground, background, ratio) in CONTRAST {
                let (fg, bg) = (foreground as usize, background as usize);
                if keeps_base_ratio(foreground, background) || !placed[fg] || !placed[bg] {
                    continue;
                }
                let target = boosted(ratio);
                if !locked[fg] {
                    palette[fg] = ensure_contrast(palette[fg], palette[bg], target);
                }
                // A foreground already at black or white leaves only an unlocked background to move.
                if !locked[fg] && !locked[bg] && contrast(palette[fg], palette[bg]) < target {
                    palette[bg] = ensure_contrast(palette[bg], palette[fg], target);
                }
            }
        }
    }
    // Both appearances move the same categorical colors, so each lends its side.
    let both = [&pack.appearance.light, &pack.appearance.dark];
    let side =
        |role: Role| both.map(|colors| *colors.get(role.name()).unwrap_or(&palette[role as usize]));
    let sides = derive::Sides {
        surface: side(Role::Surface),
        canvas: side(Role::Canvas),
        muted: side(Role::TextMuted),
        statuses: [Role::Danger, Role::Success, Role::Warning].map(side),
    };
    derive::Build {
        palette: &mut palette,
        written,
        locked,
        dark,
        normal_solid,
        strong: prefs.high_contrast,
        movable: prefs.high_contrast,
        parted,
        own: &own_on_overlay(pack, prefs),
    }
    .run(seed, &sides);
    if !written[Role::Selection as usize] {
        palette[Role::Selection as usize] = derive_selection(&palette);
    }
    let app = resolve_app_colors(pack, prefs, &palette);
    Ok(ResolvedTheme {
        appearance: prefs.appearance,
        high_contrast: prefs.high_contrast,
        palette,
        app,
        typography: pack.typography.clone(),
        shape: pack.shape.clone(),
        space: pack.space.clone(),
        motion: pack.motion.clone(),
        glass: pack.glass,
        text_scale: prefs.text_scale,
    })
}

/// Each app color for `prefs`, boosted under high contrast unless it wrote its own value there,
/// and each fill's label chosen after the boost.
fn resolve_app_colors(
    pack: &Pack,
    prefs: &Prefs,
    palette: &[Rgba; ROLE_COUNT],
) -> BTreeMap<String, Rgba> {
    let mut app = BTreeMap::new();
    for (name, color) in &pack.colors {
        let written = match (prefs.appearance, prefs.high_contrast) {
            (Appearance::Light, true) => color.high_contrast_light,
            (Appearance::Dark, true) => color.high_contrast_dark,
            _ => None,
        };
        let mut value = written.unwrap_or(match prefs.appearance {
            Appearance::Light => color.light,
            Appearance::Dark => color.dark,
        });
        let boost = prefs.high_contrast && written.is_none();
        if color.usage == ColorUse::Fill {
            let label = color.label(prefs.appearance);
            let mut ink = label.unwrap_or_else(|| auto_ink(value, palette));
            if boost {
                let need = boosted(4.5);
                let moved = ensure_contrast(value, ink, need);
                if label.is_none() || contrast(moved, ink) >= need {
                    value = moved;
                } else {
                    // The text goes further first, so that a pale tag keeps its tint.
                    let further = ensure_contrast(ink, value, need);
                    if contrast(further, value) < need {
                        value = moved;
                    }
                    ink = ensure_contrast(ink, value, need);
                }
            }
            app.insert(name.clone(), value);
            app.insert(format!("on-{name}"), ink);
            continue;
        }
        if boost {
            let (grounds, need) = (grounds(color, palette), boosted(color.usage.ratio()));
            // One that lets its ground through is drawn solid when it would not stand out so.
            let shows = |&ground: &Rgba| contrast(over(value, ground), ground) >= need;
            if value.0[3] < 255 && !grounds.iter().all(shows) {
                value.0[3] = 255;
            }
            for ground in grounds {
                value = ensure_contrast(value, ground, need);
            }
        }
        app.insert(name.clone(), value);
    }
    app
}

/// The app colors drawn on the overlay, with what each needs there. High contrast moves the colors
/// themselves.
fn own_on_overlay(pack: &Pack, prefs: &Prefs) -> Vec<(Rgba, f64)> {
    let overlay = Role::SurfaceOverlay.name();
    pack.colors
        .values()
        .filter(|color| {
            !prefs.high_contrast
                && color.usage != ColorUse::Fill
                && color.on.iter().any(|ground| ground == overlay)
        })
        .map(|color| {
            let value = match prefs.appearance {
                Appearance::Light => color.light,
                Appearance::Dark => color.dark,
            };
            (value, f64::from(color.usage.ratio()))
        })
        .collect()
}

/// The palette's dark or light ink, whichever stands further off `fill`.
fn auto_ink(fill: Rgba, palette: &[Rgba; ROLE_COUNT]) -> Rgba {
    let [text, on_accent] = [Role::Text, Role::OnAccent].map(|role| palette[role as usize]);
    if contrast(text, fill) >= contrast(on_accent, fill) {
        text
    } else {
        on_accent
    }
}

/// The resolved surfaces an app color declares; unknown names are left to [`check`].
fn grounds(color: &AppColor, palette: &[Rgba; ROLE_COUNT]) -> Vec<Rgba> {
    color
        .on
        .iter()
        .filter_map(|name| Role::from_name(name))
        .map(|role| palette[role as usize])
        .collect()
}

/// Whether `name` is lowercase words with dashes, as a color's name is.
pub fn is_kebab(name: &str) -> bool {
    name.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    }) && name.starts_with(|first: char| first.is_ascii_lowercase())
}

/// Every reason the pack's app colors would not stand as declared: their names and surfaces,
/// and each pair in light, dark and a high-contrast look they write. With `made`, only the pairs in
/// the high-contrast looks they leave to [`resolve`].
fn check_app_colors(
    pack: &Pack,
    only: Option<Appearance>,
    made: bool,
    problems: &mut Vec<Problem>,
) {
    let mut problem = |appearance, places: Vec<String>, message: String| {
        if made || only.is_some() {
            return;
        }
        problems.push(Problem {
            kind: ProblemKind::Flaw,
            about: About::Other,
            appearance,
            message,
            places,
        })
    };
    if pack.colors.len() > APP_COLOR_LIMIT {
        problem(
            "theme",
            Vec::new(),
            format!(
                "{} app colors; a theme names at most {APP_COLOR_LIMIT}",
                pack.colors.len()
            ),
        );
    }
    for (name, color) in &pack.colors {
        let place = |key: &str| vec![format!("colors.{name}{key}")];
        if !is_kebab(name) {
            problem(
                "theme",
                place(""),
                format!("color {name} must be a kebab-case name"),
            );
        } else if Role::from_name(name).is_some() {
            problem(
                "theme",
                place(""),
                format!("color {name} is a role; name it for what it marks"),
            );
        } else if name.starts_with("on-") {
            problem(
                "theme",
                place(""),
                format!("color {name}: on- names a fill's label and is made for each fill"),
            );
        }
        for ground in &color.on {
            let why = match Role::from_name(ground) {
                None => "which is not a role",
                Some(role) if role.host_only() => "which only the host draws on",
                Some(role) if role.is_ground() => continue,
                Some(_) => "which is no opaque ground; use canvas, a surface or a soft fill",
            };
            problem(
                "theme",
                place(".on"),
                format!("color {name} is on {ground}, {why}"),
            );
        }
        if color.on_color.is_some() && color.usage != ColorUse::Fill {
            problem(
                "theme",
                place(".on-color"),
                format!("color {name}: on-color labels a fill only"),
            );
        }
    }
    if pack.colors.is_empty() {
        return;
    }
    for (look, appearance, high_contrast) in [
        ("light", Appearance::Light, false),
        ("dark", Appearance::Dark, false),
        ("high-contrast-light", Appearance::Light, true),
        ("high-contrast-dark", Appearance::Dark, true),
    ] {
        let prefs = Prefs {
            appearance,
            high_contrast,
            ..Prefs::default()
        };
        if only.is_some_and(|only| only != appearance) {
            continue;
        }
        let wanted = |color: &&AppColor| match look {
            "high-contrast-light" => color.high_contrast_light.is_none() == made,
            "high-contrast-dark" => color.high_contrast_dark.is_none() == made,
            _ => !made,
        };
        if !pack.colors.values().any(|color| wanted(&color)) {
            continue;
        }
        // A pack that does not resolve is reported by the role checks.
        let Ok(theme) = resolve_as(pack, &prefs, only.is_none()) else {
            continue;
        };
        for (name, color) in pack.colors.iter().filter(|(_, color)| wanted(color)) {
            let value = theme.app[name];
            let base = color.usage.ratio();
            let needed = if high_contrast {
                boosted(base)
            } else {
                f64::from(base)
            };
            let mut pair = |about, places: Vec<String>, message: String| {
                problems.push(Problem {
                    kind: ProblemKind::Flaw,
                    about,
                    appearance: look,
                    message,
                    places,
                })
            };
            if color.usage == ColorUse::Fill {
                let label_name = format!("on-{name}");
                let label = theme.app[&label_name];
                let actual = contrast(label, value);
                if actual + 1e-9 < needed {
                    let near = ensure_contrast(value, label, needed);
                    let nearest = if contrast(near, label) + 1e-9 >= needed {
                        format!("; {name} {} is the nearest that passes", near.hex())
                    } else {
                        String::new()
                    };
                    let inks = Some((label, theme.color(Role::Text)));
                    pair(
                        About::Pair {
                            ink: label_name,
                            ground: name.clone(),
                            ratio: actual,
                            needed,
                        },
                        origin::of_app_color(pack, look, name, color, inks),
                        format!(
                            "on-{name} {} on {name} {} is {}, needs {needed:.1}:1{nearest}",
                            label.hex(),
                            value.hex(),
                            ratio_text(actual)
                        ),
                    );
                }
                continue;
            }
            for ground_name in &color.on {
                let Some(ground) = Role::from_name(ground_name) else {
                    continue;
                };
                let mut places = origin::of_app_color(pack, look, name, color, None);
                places.push(origin::of_role(pack, look, ground));
                let ground = theme.color(ground);
                let ink = if value.0[3] < 255 {
                    over(value, ground)
                } else {
                    value
                };
                let actual = contrast(ink, ground);
                if actual + 1e-9 >= needed {
                    continue;
                }
                let near = ensure_contrast(value, ground, needed);
                let nearest = if value.0[3] == 255 && contrast(near, ground) + 1e-9 >= needed {
                    format!("; {name} {} is the nearest that passes", near.hex())
                } else {
                    String::new()
                };
                let graphic = if color.usage == ColorUse::Text {
                    "; if it carries no text, declare use: graphic (3:1)"
                } else {
                    ""
                };
                pair(
                    About::Pair {
                        ink: name.clone(),
                        ground: ground_name.clone(),
                        ratio: actual,
                        needed,
                    },
                    places,
                    format!(
                        "{name} on {ground_name} is {}, needs {needed:.1}:1{nearest}{graphic}",
                        ratio_text(actual)
                    ),
                );
            }
        }
    }
}

fn colors_for(
    pack: &Pack,
    appearance: Appearance,
    high_contrast: bool,
) -> (&Colors, Option<&Colors>) {
    let set = &pack.appearance;
    match (appearance, high_contrast) {
        (Appearance::Light, true) => (&set.light, set.high_contrast_light.as_ref()),
        (Appearance::Dark, true) => (&set.dark, set.high_contrast_dark.as_ref()),
        (Appearance::Light, false) => (&set.light, None),
        (Appearance::Dark, false) => (&set.dark, None),
    }
}

/// The high-contrast threshold for a base minimum: AA text to AAA, UI to AA text.
pub(crate) fn boosted(ratio: f32) -> f64 {
    match ratio {
        r if r >= 4.5 => 7.0,
        r if r >= 3.0 => 4.5,
        _ => 3.0,
    }
}

/// A scrim, media dock or media canvas the pack left out: its dark canvas held to a near-black,
/// so a warm pack does not dim to the default's blue-black. The dark scrim is plain black.
fn near_black(pack: &Pack, colors: &Colors, role: Role, appearance: Appearance) -> Option<Rgba> {
    if role == Role::Scrim && appearance == Appearance::Dark {
        return Some(Rgba([0, 0, 0, 0xa0]));
    }
    let canvas = Role::Canvas.name();
    let tone = pack
        .appearance
        .dark
        .get(canvas)
        .or(colors.get(canvas))?
        .oklch();
    let (l, alpha) = match role {
        Role::Scrim => (0.19, 0x66),
        Role::Media => (0.165, 0xb8),
        _ => (0.155, 255),
    };
    let ink = Oklch {
        l: tone.l.min(l),
        c: tone.c.min(0.02),
        h: tone.h,
    };
    Some(ink.rgba(alpha))
}

/// Selection and `neutral-soft` keep their own ratios under high contrast: each is a light tint
/// that text reads on, so its edge comes from a line role rather than from darkening the tint.
fn keeps_base_ratio(foreground: Role, background: Role) -> bool {
    [foreground, background]
        .iter()
        .any(|&role| role == Role::Selection || role == Role::NeutralSoft)
}

/// The contrast a pair is held to: a translucent foreground is measured laid over its background.
pub fn pair_contrast(theme: &ResolvedTheme, foreground: Role, background: Role) -> f64 {
    let ground = theme.color(background);
    let ink = theme.color(foreground);
    let ink = if ink.0[3] < 255 {
        over(ink, ground)
    } else {
        ink
    };
    contrast(ink, ground)
}

/// Each composite pair `theme` misses: the foreground on a role at an alpha laid over another.
fn composite_misses(
    theme: &ResolvedTheme,
    pairs: &[(Role, Role, u8, Role, f32)],
    high_contrast: bool,
) -> Vec<String> {
    let mut misses = Vec::new();
    for &(foreground, ground, percent, under, ratio) in pairs {
        let needed = if high_contrast {
            boosted(ratio)
        } else {
            f64::from(ratio)
        };
        let mut tint = theme.color(ground);
        tint.0[3] = (f64::from(tint.0[3]) * f64::from(percent) / 100.0).round() as u8;
        let actual = contrast(theme.color(foreground), over(tint, theme.color(under)));
        if actual + 1e-9 < needed {
            misses.push(format!(
                "{} on {}/{percent} over {} is {}, needs {needed:.1}:1",
                foreground.name(),
                ground.name(),
                under.name(),
                ratio_text(actual)
            ));
        }
    }
    misses
}

/// What a selection stands off each floor of a page, where the text on it leaves room.
const SELECTION_OFF: [(Role, f64); 3] = [
    (Role::Surface, 3.0),
    (Role::Canvas, 3.0),
    (Role::SurfaceOverlay, SELECTION_FLOOR),
];
/// The least it may stand off them and still be seen.
pub const SELECTION_FLOOR: f64 = 1.5;

/// The accent's soft tone moved in OKLCH lightness, by bisection, just far enough to stand 3:1
/// off surface and canvas and to be seen on the overlay, or as far as text still reads on it when
/// that comes first.
fn derive_selection(palette: &[Rgba; ROLE_COUNT]) -> Rgba {
    let soft = palette[Role::AccentSoft as usize];
    let text = palette[Role::Text as usize];
    let surface = palette[Role::Surface as usize];
    let passes = |color: Rgba| {
        SELECTION_OFF
            .iter()
            .all(|&(ground, off)| contrast(color, palette[ground as usize]) >= off)
    };
    let reads = |color: Rgba| contrast(over(text, color), color) >= 4.5;
    if passes(soft) && reads(soft) {
        return soft;
    }
    let tone = soft.oklch();
    let at = |l: f64| Oklch { l, ..tone }.rgba(255);
    // Away from the backgrounds: darker on a light page, lighter on a dark one.
    let target = if surface.luminance() > 0.18 { 0.0 } else { 1.0 };
    let (mut near, mut far) = (tone.l, target);
    for _ in 0..40 {
        let mid = (near + far) / 2.0;
        if passes(at(mid)) {
            far = mid;
        } else {
            near = mid;
        }
    }
    if reads(at(far)) {
        return at(far);
    }
    let Some(mut near) = [tone.l, surface.oklch().l]
        .into_iter()
        .find(|&l| reads(at(l)))
    else {
        return at(far);
    };
    for _ in 0..40 {
        let mid = (near + far) / 2.0;
        if reads(at(mid)) {
            near = mid;
        } else {
            far = mid;
        }
    }
    at(near)
}

/// The selection nearest a written one that holds all its pairs at once, or to leave it out.
fn selection_advice(theme: &ResolvedTheme) -> String {
    let text = theme.color(Role::Text);
    let start = theme.color(Role::Selection).oklch();
    let near = (0..=500).find_map(|step| {
        [1.0, -1.0].into_iter().find_map(|sign| {
            let l = start.l + sign * f64::from(step) * 0.002;
            let color = Oklch { l, ..start }.rgba(255);
            ((0.0..=1.0).contains(&l)
                && contrast(text, color) >= 4.5
                && SELECTION_OFF
                    .iter()
                    .all(|&(ground, off)| contrast(color, theme.color(ground)) >= off))
            .then_some(color)
        })
    });
    near.map_or(
        "; leave it out, and it goes as far as text on it still reads".to_owned(),
        |near| format!("; selection {} is the nearest that passes", near.hex()),
    )
}

/// How far a [`Problem`] goes. A build refuses either kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
    /// Nothing can be drawn from the pack as it stands.
    Unusable,
    /// The pack draws, but not all of it reads or is known.
    Flaw,
}

/// What a [`Problem`] is about, for a reader that words it for the author of a theme file.
#[derive(Clone, Debug, PartialEq)]
pub enum About {
    /// `ink` stands `ratio` off `ground` and needs `needed`; each a role or an app color.
    Pair {
        ink: String,
        ground: String,
        ratio: f64,
        needed: f64,
    },
    /// The text on `fill` does not read once it is pressed.
    Pressed { fill: Role },
    /// Text and `ground` stand too close for marked text to be seen between them.
    Marked { ground: Role, ratio: f64 },
    /// Only the message says it.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub about: About,
    /// `light`, `dark`, `high-contrast-light`, `high-contrast-dark` or `pack`.
    pub appearance: &'static str,
    pub message: String,
    /// Where a theme file sets each value this is about: `light.text`, `accent.seed`,
    /// `colors.brand.dark`, `type.scale.md`. Empty when no single value is at fault.
    pub places: Vec<String>,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.appearance, self.message)
    }
}

/// `pack` completed for drawing, as an installed product or lxapp carries it: it may come from an
/// older build, so a flaw is logged once and drawn. An error when nothing can be drawn from it.
pub fn installed(pack: Pack) -> Result<Pack, String> {
    static LOGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let pack = complete(pack);
    let (unusable, flaws): (Vec<_>, Vec<_>) = check(&pack)
        .into_iter()
        .partition(|problem| problem.kind == ProblemKind::Unusable);
    let list = |problems: &[Problem]| {
        let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
        format!("theme {}: {}", pack.name, lines.join("; "))
    };
    if !unusable.is_empty() {
        return Err(list(&unusable));
    }
    if !flaws.is_empty() {
        let line = list(&flaws);
        let mut logged = LOGGED.lock().unwrap_or_else(|error| error.into_inner());
        if !logged.contains(&line) {
            eprintln!("VIEW_ENVIRONMENT: {line}");
            logged.push(line);
        }
    }
    Ok(pack)
}

/// Every reason the pack would ship unreadable or incomplete; empty when it is sound.
pub fn check(pack: &Pack) -> Vec<Problem> {
    check_as(pack, None, |_| {})
}

/// What [`check`] says of the colors of one appearance, with and without high contrast.
pub fn check_look(pack: &Pack, appearance: Appearance) -> Vec<Problem> {
    check_as(pack, Some(appearance), |_| {})
}

/// Every pair that misses in a high-contrast look the pack does not write itself. That look is
/// [`resolve`]'s work, so each is a fault of the derivation and nothing an author can mend.
pub fn check_high_contrast(pack: &Pack) -> Vec<Problem> {
    let mut made = pack.clone();
    made.colors.clear();
    let set = &mut made.appearance;
    let mut looks = Vec::new();
    for (name, look) in [
        ("high-contrast-light", &mut set.high_contrast_light),
        ("high-contrast-dark", &mut set.high_contrast_dark),
    ] {
        if look.is_none() {
            *look = Some(Colors::new());
            looks.push(name);
        }
    }
    let mut problems = check_as(&made, None, |_| {});
    problems.retain(|problem| looks.contains(&problem.appearance));
    check_app_colors(pack, None, true, &mut problems);
    problems
}

fn check_as(
    pack: &Pack,
    only: Option<Appearance>,
    mut preview: impl FnMut(&ResolvedTheme),
) -> Vec<Problem> {
    use ProblemKind::{Flaw, Unusable};
    let mut problems = Vec::new();
    let mut problem = |kind, about, appearance, places: Vec<String>, message: String| {
        problems.push(Problem {
            kind,
            about,
            appearance,
            message,
            places,
        })
    };
    if pack.version != 1 {
        problem(
            Unusable,
            About::Other,
            "theme",
            vec!["version".to_owned()],
            format!("version {} is unsupported; use 1", pack.version),
        );
    }
    let set = &pack.appearance;
    let variants = [
        ("light", Some(&set.light), Appearance::Light, false),
        ("dark", Some(&set.dark), Appearance::Dark, false),
        (
            "high-contrast-light",
            set.high_contrast_light.as_ref(),
            Appearance::Light,
            true,
        ),
        (
            "high-contrast-dark",
            set.high_contrast_dark.as_ref(),
            Appearance::Dark,
            true,
        ),
    ];
    for (name, colors, appearance, high_contrast) in variants {
        let Some(colors) = colors else { continue };
        if only.is_some_and(|only| only != appearance) {
            continue;
        }
        let place = |role: Role| origin::of_role(pack, name, role);
        for key in colors.keys() {
            let at = vec![format!("{name}.{key}")];
            match Role::from_name(key) {
                None => {
                    let written = Role::ALL
                        .into_iter()
                        .filter(|role| role.authorable() || role.host_only())
                        .filter(|role| !derive::is_shade(*role))
                        .map(Role::name);
                    let meant = color::closest(key, written)
                        .map_or(String::new(), |role| format!("; did you mean {role}?"));
                    problem(
                        Flaw,
                        About::Other,
                        name,
                        at,
                        format!("unknown role {key}{meant}"),
                    );
                }
                Some(role) if derive::is_shade(role) => problem(
                    Flaw,
                    About::Other,
                    name,
                    at,
                    format!("{key} is derived from its solid fill; a theme does not write it"),
                ),
                Some(role) if !role.authorable() && !role.host_only() => {
                    let from = key
                        .rsplit_once("-on-")
                        .map_or(key.as_str(), |(from, _)| from);
                    problem(
                        Flaw,
                        About::Other,
                        name,
                        at,
                        format!("{key} is derived from {from}; a theme does not write it"),
                    );
                }
                Some(_) => {}
            }
        }
        let prefs = Prefs {
            appearance,
            high_contrast,
            ..Prefs::default()
        };
        let theme = match resolve_as(pack, &prefs, only.is_none()) {
            Ok(theme) => theme,
            Err(error) => {
                problem(Unusable, About::Other, name, Vec::new(), error);
                continue;
            }
        };
        preview(&theme);
        let need = if high_contrast { boosted(4.5) } else { 4.5 };
        let grounds = [theme.color(Role::Surface), theme.color(Role::Canvas)];
        let mut refused = Vec::new();
        for (solid, hover, pressed) in derive::SHADES {
            let label = if solid == Role::AccentSolid {
                Role::OnAccentSolid
            } else {
                Role::OnDangerSolid
            };
            let (fill, ink) = (theme.color(solid), theme.color(label));
            let Err(why) = derive::shade_states(fill, ink, &grounds, need) else {
                continue;
            };
            refused.extend([hover, pressed]);
            if !high_contrast && !colors.contains_key(label.name()) {
                let ([replacement], _) = fit::fit_button(fill, [grounds]);
                // A named replacement gets its near-black tint from the rounded fill.
                let reads = |color| {
                    derive::solid_reads(color, derive::solid_ink(color, need), &grounds, need)
                };
                let replacement = if reads(replacement) {
                    replacement
                } else {
                    derive::away(replacement, 1.0, reads)
                };
                problem(
                    Flaw,
                    About::Pressed { fill: solid },
                    name,
                    vec![place(solid)],
                    format!(
                        "{} {} cannot keep its text at {need:.1}:1 when pressed. Try {}",
                        solid.name(),
                        fill.hex(),
                        replacement.hex(),
                    ),
                );
                continue;
            }
            let lighter = match why.ground {
                Some(ground) if why.lighter >= need => {
                    format!(
                        "lighter, it stands {} off the surface behind it",
                        ratio_text(ground)
                    )
                }
                _ => format!("lighter, {}", ratio_text(why.lighter)),
            };
            let near = derive::nearest_passing(fill, ink, &grounds, need);
            let nearest = near.map_or(String::new(), |near| {
                format!("; {} is the nearest that passes", near.hex())
            });
            problem(
                Flaw,
                About::Pressed { fill: solid },
                name,
                vec![place(solid), place(label)],
                format!(
                    "{} {}: its pressed state does not read under {} {} either way (deeper, {}; {lighter}; needs {need:.1}:1){nearest}",
                    solid.name(),
                    fill.hex(),
                    label.name(),
                    ink.hex(),
                    ratio_text(why.deeper),
                ),
            );
        }
        // A derived shell gives way to what is drawn on it, so what misses there misses on canvas too.
        let normal = match appearance {
            Appearance::Light => &set.light,
            Appearance::Dark => &set.dark,
        };
        let wrote = |role: Role| {
            [colors, normal]
                .iter()
                .any(|look| look.contains_key(role.name()))
        };
        for &(foreground, background, ratio) in CONTRAST {
            // Refused above, as a role no pack writes.
            let internal = !foreground.authorable() && !foreground.host_only();
            if refused.contains(&background)
                || (background == Role::Shell && !wrote(Role::Shell))
                || (internal && wrote(foreground))
            {
                continue;
            }
            // A derived selection goes as far as the text on it lets it.
            let marked =
                [foreground, background].contains(&Role::Selection) && !wrote(Role::Selection);
            let needed = if marked && foreground == Role::Selection {
                SELECTION_FLOOR
            } else if high_contrast && !keeps_base_ratio(foreground, background) {
                boosted(ratio)
            } else {
                f64::from(ratio)
            };
            let (ink, ground) = (theme.color(foreground), theme.color(background));
            let actual = pair_contrast(&theme, foreground, background);
            if actual + 1e-9 < needed {
                // A derived foreground follows its ground, and a derived ground gives way to what is
                // on it, so either moves the ground. A role the pack wrote is not derived any more:
                // it is the color its author can change.
                let derived = |role: Role| role.tier() == Tier::Derived;
                let own = |role: Role| derived(role) && wrote(role);
                let ground_moves = if own(foreground) {
                    own(background)
                } else {
                    derived(foreground) || derived(background)
                };
                let (moved, near, against) = if ground_moves {
                    (background, ensure_contrast(ground, ink, needed), ink)
                } else {
                    (foreground, ensure_contrast(ink, ground, needed), ground)
                };
                // A translucent color's nearest value would also be a question of alpha.
                let selection = [foreground, background].contains(&Role::Selection);
                let nearest = if marked {
                    "; marked text has no room between text and what it stands on".to_owned()
                } else if selection {
                    selection_advice(&theme)
                } else if ink.0[3] == 255 && contrast(near, against) + 1e-9 >= needed {
                    format!(
                        "; {} {} is the nearest that passes",
                        moved.name(),
                        near.hex()
                    )
                } else {
                    String::new()
                };
                // What to move for a written selection takes both its pairs into account.
                let about = if marked {
                    let ground = if foreground == Role::Selection {
                        background
                    } else {
                        Role::Surface
                    };
                    About::Marked {
                        ground,
                        ratio: actual / needed,
                    }
                } else if selection {
                    About::Other
                } else {
                    About::Pair {
                        ink: foreground.name().to_owned(),
                        ground: background.name().to_owned(),
                        ratio: actual,
                        needed,
                    }
                };
                problem(
                    Flaw,
                    about,
                    name,
                    if marked {
                        vec![place(Role::Text), place(Role::Surface), place(Role::Canvas)]
                    } else {
                        vec![place(foreground), place(background)]
                    },
                    format!(
                        "{} on {} is {}, needs {needed:.1}:1{nearest}",
                        foreground.name(),
                        background.name(),
                        ratio_text(actual)
                    ),
                );
            }
        }
        for pair in COMPOSITE_CONTRAST {
            for miss in composite_misses(&theme, std::slice::from_ref(pair), high_contrast) {
                let &(foreground, ground, _, under, _) = pair;
                let places = [foreground, ground, under].map(place).to_vec();
                problem(Flaw, About::Other, name, places, miss);
            }
        }
    }
    if only.is_some() {
        check_app_colors(pack, only, false, &mut problems);
        return problems;
    }
    for (group, values) in [
        ("type.scale", &pack.typography.scale),
        ("type.leading", &pack.typography.leading),
        ("shape.radius", &pack.shape.radius),
    ] {
        let steps: Vec<&str> = SCALE_STEPS
            .iter()
            .filter(|(name, _)| *name == group)
            .map(|(_, step)| *step)
            .collect();
        for (key, value) in values {
            let at = vec![format!("{group}.{key}")];
            if !steps.contains(&key.as_str()) {
                problem(
                    Flaw,
                    About::Other,
                    "theme",
                    at,
                    format!("{group}.{key} is not a step; use {}", steps.join(", ")),
                );
            } else if group != "shape.radius" && *value == 0.0 {
                problem(
                    Unusable,
                    About::Other,
                    "theme",
                    at,
                    format!("{group}.{key} must be positive"),
                );
            } else if !(value.is_finite() && *value >= 0.0 && *value <= 16384.0) {
                problem(
                    Unusable,
                    About::Other,
                    "theme",
                    at,
                    format!("{group}.{key} must be 0-16384"),
                );
            }
        }
        for step in &steps {
            if !values.contains_key(*step) {
                problem(
                    Unusable,
                    About::Other,
                    "theme",
                    Vec::new(),
                    format!("{group} has no {step}"),
                );
            }
        }
    }
    if !(pack.space.unit.is_finite() && pack.space.unit > 0.0 && pack.space.unit <= 64.0) {
        problem(
            Unusable,
            About::Other,
            "theme",
            vec!["space.unit".to_owned()],
            "space.unit must be in (0, 64]".into(),
        );
    }
    let families = &pack.typography.family;
    for (slot, name) in [
        ("sans", &families.sans),
        ("serif", &families.serif),
        ("mono", &families.mono),
    ] {
        if name.is_empty()
            || name.len() > 64
            || name.contains(',')
            || name.chars().any(char::is_control)
        {
            problem(
                Unusable,
                About::Other,
                "theme",
                vec![format!("type.family.{slot}")],
                format!(
                    "type.family.{slot} is a declared family name (at most 64 characters, no comma) or \"system\""
                ),
            );
        }
    }
    let motion = &pack.motion;
    for (key, duration) in [
        ("fast", motion.fast),
        ("base", motion.base),
        ("slow", motion.slow),
    ] {
        if duration > 10_000 {
            problem(
                Unusable,
                About::Other,
                "theme",
                vec![format!("motion.{key}")],
                format!("motion.{key} must be 0-10000 ms"),
            );
        }
    }
    for (key, easing) in [
        ("easing", &motion.easing),
        ("enter", &motion.enter),
        ("exit", &motion.exit),
    ] {
        if !is_easing(easing) {
            problem(
                Unusable,
                About::Other,
                "theme",
                vec![format!("motion.{key}")],
                format!(
                    "motion.{key} must be linear, ease, ease-in, ease-out, ease-in-out or cubic-bezier(x1, y1, x2, y2) with x in 0-1"
                ),
            );
        }
    }
    check_app_colors(pack, None, false, &mut problems);
    problems
}

/// Under this distance two colors read as one.
pub(crate) const ALIKE: f64 = 5.0;

/// The categorical series, in order.
pub(crate) const CHARTS: [Role; 8] = [
    Role::Chart1,
    Role::Chart2,
    Role::Chart3,
    Role::Chart4,
    Role::Chart5,
    Role::Chart6,
    Role::Chart7,
    Role::Chart8,
];

/// Under this much OKLCH lightness two grounds look the same.
pub(crate) const SAME_GROUND: f64 = 0.015;

/// Whether `pack` writes `role` in its light or dark colors.
fn writes(pack: &Pack, appearance: Appearance, role: Role) -> bool {
    let colors = match appearance {
        Appearance::Light => &pack.appearance.light,
        Appearance::Dark => &pack.appearance.dark,
    };
    colors.contains_key(role.name())
}

/// The color a pack wrote that misses most on `full`, the place `ground` would take without it, and
/// whether it has to be lighter: what holds a derived ground back.
fn holding(
    pack: &Pack,
    theme: &ResolvedTheme,
    appearance: Appearance,
    ground: Role,
    full: Rgba,
) -> Option<(Role, bool)> {
    CONTRAST
        .iter()
        .filter(|(ink, on, _)| {
            *on == ground && (ink.tier() == Tier::Authored || writes(pack, appearance, *ink))
        })
        .map(|&(ink, _, ratio)| (ink, contrast(theme.color(ink), full) / f64::from(ratio)))
        .filter(|(_, held)| *held < 1.0)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(ink, _)| (ink, theme.color(ink).luminance() > full.luminance()))
}

/// What passes every pair and may still not be meant, in one look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Advice {
    pub appearance: Appearance,
    pub hint: Hint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hint {
    /// `over` lies on `under` and looks the same.
    Same { over: Role, under: Role },
    /// `over` lies on `under` and is darker, in dark.
    Below { over: Role, under: Role },
    /// The derived `ground` gave up its step off `from` so that the written `ink` reads on it.
    Held {
        ground: Role,
        from: Role,
        ink: Role,
        lighter: bool,
    },
    /// A status color and the accent or a hue read as one color.
    Alike { status: Role, other: Role },
    /// Two series of a chart are one to a `reader`.
    OneSeries {
        one: Role,
        other: Role,
        reader: &'static str,
    },
    /// The accent reads as a link on canvas and surface, not on `ground`.
    Link { ground: Role, ratio: f64 },
    /// The edge of a derived solid fill is faint on surface.
    Edge { fill: Role, ratio: f64 },
}

/// What a card, a menu or a page is seen by when its ground looks like the one under it.
fn lies_on(over: Role) -> &'static str {
    match over {
        Role::Shell => "a page",
        Role::SurfaceOverlay => "a menu",
        _ => "a card",
    }
}

impl std::fmt::Display for Advice {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let look = match self.appearance {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        };
        match self.hint {
            Hint::Same { over, under } => write!(
                out,
                "{} and {} look the same in {look}, so {} shows only by its edge",
                over.name(),
                under.name(),
                lies_on(over)
            ),
            Hint::Below { over, under } => write!(
                out,
                "{} is darker than {} in {look}, so {} looks like a hole",
                over.name(),
                under.name(),
                lies_on(over)
            ),
            Hint::Held {
                ground,
                from,
                ink,
                lighter,
            } => write!(
                out,
                "{} stays close to {} in {look} so that {ink} reads on it; make {ink} {} to leave it room",
                ground.name(),
                from.name(),
                if lighter { "lighter" } else { "darker" },
                ink = ink.name(),
            ),
            Hint::Alike { status, other } => write!(
                out,
                "{} and {} look like one color in {look}",
                status.name(),
                other.name()
            ),
            Hint::OneSeries { one, other, reader } => write!(
                out,
                "{} and {} look like one color to a {reader} reader in {look}",
                one.name(),
                other.name()
            ),
            Hint::Link { ground, ratio } => write!(
                out,
                "a link in accent is {} on {} in {look}, less than the 4.5:1 it has elsewhere",
                ratio_text(ratio),
                ground.name()
            ),
            Hint::Edge { fill, ratio } => write!(
                out,
                "{} is {} on surface in {look}, so the edge of a button is faint there",
                fill.name(),
                ratio_text(ratio)
            ),
        }
    }
}

/// [`advise`] for a host's theme, which also draws the ground around its pages.
pub fn advise_host(pack: &Pack) -> Vec<Advice> {
    let mut advice = advise(pack);
    for appearance in [Appearance::Light, Appearance::Dark] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let Ok(theme) = resolve_draft(pack, &prefs) else {
            continue;
        };
        let canvas = theme.color(Role::Canvas);
        let step = (theme.color(Role::Shell).oklch().l - canvas.oklch().l).abs();
        if step >= SAME_GROUND {
            continue;
        }
        let held = if writes(pack, appearance, Role::Shell) {
            None
        } else {
            let full = derive::shell(canvas, appearance == Appearance::Dark, |_| true);
            holding(pack, &theme, appearance, Role::Shell, full)
        };
        let hint = match held {
            Some((ink, lighter)) => Hint::Held {
                ground: Role::Shell,
                from: Role::Canvas,
                ink,
                lighter,
            },
            None => Hint::Same {
                over: Role::Shell,
                under: Role::Canvas,
            },
        };
        advice.push(Advice { appearance, hint });
    }
    advice
}

/// Colors that pass every pair yet read alike or poorly: a status color beside a hue or the
/// accent, chart colors a red- or green-blind reader takes for one series, the accent as link text
/// on sunken and tinted grounds, a derived solid fill lost on the surface,
/// grounds that look the same or step down in dark.
/// Advice for the pack's author, not a failure.
pub fn advise(pack: &Pack) -> Vec<Advice> {
    [Appearance::Light, Appearance::Dark]
        .into_iter()
        .flat_map(|appearance| advise_as(pack, appearance, true))
        .collect()
}

/// [`advise`] for one appearance, its derived chart colors not yet parted.
pub fn advise_look(pack: &Pack, appearance: Appearance) -> Vec<Advice> {
    advise_as(pack, appearance, false)
}

fn advise_as(pack: &Pack, appearance: Appearance, parted: bool) -> Vec<Advice> {
    let mut hints = Vec::new();
    let prefs = Prefs {
        appearance,
        ..Prefs::default()
    };
    let Ok(theme) = resolve_as(pack, &prefs, parted) else {
        return Vec::new();
    };
    let above =
        |over: Role, under: Role| theme.color(over).oklch().l - theme.color(under).oklch().l;
    if above(Role::Surface, Role::Canvas).abs() < SAME_GROUND {
        hints.push(Hint::Same {
            over: Role::Surface,
            under: Role::Canvas,
        });
    }
    if appearance == Appearance::Dark {
        let full = derive::overlay(theme.color(Role::SurfaceRaised), true);
        let held = if !writes(pack, appearance, Role::SurfaceOverlay)
            && above(Role::SurfaceOverlay, Role::SurfaceRaised) < SAME_GROUND
        {
            holding(pack, &theme, appearance, Role::SurfaceOverlay, full)
        } else {
            None
        };
        for (over, under) in [
            (Role::Surface, Role::Canvas),
            (Role::SurfaceRaised, Role::Surface),
            (Role::SurfaceOverlay, Role::SurfaceRaised),
        ] {
            // What holds the overlay back says more than where it ended.
            let said = over == Role::SurfaceOverlay && held.is_some();
            if above(over, under) <= -SAME_GROUND && !said {
                hints.push(Hint::Below { over, under });
            }
        }
        if let Some((ink, lighter)) = held {
            hints.push(Hint::Held {
                ground: Role::SurfaceOverlay,
                from: Role::SurfaceRaised,
                ink,
                lighter,
            });
        }
    }
    for status in [Role::Danger, Role::Success, Role::Warning] {
        let others = Role::ALL.into_iter().filter(|role| {
            *role == Role::Accent
                || (role.name().starts_with("hue-") && !role.name().ends_with("-soft"))
        });
        for other in others {
            if distance(theme.color(status), theme.color(other)) < ALIKE {
                hints.push(Hint::Alike { status, other });
            }
        }
    }
    // The engine keeps its own chart colors apart; a written one is its author's to move.
    for (at, &one) in CHARTS.iter().enumerate() {
        for &other in &CHARTS[at + 1..] {
            if !(writes(pack, appearance, one) || writes(pack, appearance, other)) {
                continue;
            }
            let (a, b) = (theme.color(one), theme.color(other));
            let alike =
                |missing| distance(a.seen_without(missing), b.seen_without(missing)) < ALIKE;
            let reader = match (alike(Cone::Red), alike(Cone::Green)) {
                (true, true) => "red- or green-blind",
                (true, false) => "red-blind",
                (false, true) => "green-blind",
                (false, false) => continue,
            };
            hints.push(Hint::OneSeries { one, other, reader });
        }
    }
    let ratio = |ink: Role, ground: Role| contrast(theme.color(ink), theme.color(ground));
    // Canvas and surface are proven by the accent's contract.
    for ground in [Role::SurfaceSunken, Role::AccentSoft] {
        let ratio = ratio(Role::Accent, ground);
        if ratio + 1e-9 < 4.5 {
            hints.push(Hint::Link { ground, ratio });
        }
    }
    // A written one is wanted as it is: its text is proven, and that is what a fill promises.
    for fill in [Role::AccentSolid, Role::DangerSolid] {
        let ratio = ratio(fill, Role::Surface);
        if ratio + 1e-9 < 3.0 && !writes(pack, appearance, fill) {
            hints.push(Hint::Edge { fill, ratio });
        }
    }
    hints
        .into_iter()
        .map(|hint| Advice { appearance, hint })
        .collect()
}

#[cfg(test)]
mod tests;
