//! Theme packs: color roles per appearance plus numeric scales, resolved for user
//! preferences into one palette every renderer and host chrome paints from.

mod color;
mod colorspace;
mod derive;
mod generated;
mod ground;
mod looks;
mod lxapp;
mod origin;
mod place;

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

pub use color::{
    Color, ColorError, ColorMix, Cone, Oklch, Rgba, SYSTEM_COLORS, contrast, distance,
    ensure_contrast, over, parse_color, ratio_text,
};
pub use colorspace::{ColorSpace, HueMethod, mix_rgba};
pub use generated::{COMPOSITE_CONTRAST, CONTRAST, ROLE_COUNT, Role, SCALE_STEPS, Tier};
pub use ground::GroundSteps;
pub use looks::{ThemeLooks, looks};
pub use lxapp::{HostRoleUse, check_lxapp, host_role_use, lxapp_pack, without_host_roles};
pub use place::unknown_key;

/// The pack shipped when a host names none.
pub fn default_pack() -> Pack {
    serde_json::from_str(include_str!("../packs/default.json")).expect("default pack parses")
}

static APP_PACKS: LazyLock<Mutex<HashMap<String, Pack>>> = LazyLock::new(Default::default);

/// Sets or clears the pack an lxapp bundles, keyed by its app session's View worker key,
/// before its pages are created; page hosts read it at creation.
pub fn set_app_pack(key: &str, pack: Option<Pack>) {
    let mut packs = APP_PACKS.lock().unwrap_or_else(|p| p.into_inner());
    match pack {
        Some(pack) => packs.insert(key.to_owned(), pack),
        None => packs.remove(key),
    };
}

/// The pack registered for `key`, if any.
pub fn app_pack(key: &str) -> Option<Pack> {
    APP_PACKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(key)
        .cloned()
}

/// `pack` with every role, the accent seed and every scale step it leaves out taken from the
/// default pack, so an lxapp pack may change only its accent. A pack that brings its own accent
/// takes none of the base's accent-derived roles or knob, one with its own dark canvas none of
/// its near-blacks, and one with its own canvas in a look not the base's shell there: [`resolve`]
/// computes those from the pack's own colors.
pub fn complete(pack: Pack) -> Pack {
    complete_from(pack, &default_pack())
}

/// [`complete`] from `base`, itself complete, in place of the default pack.
pub fn complete_from(mut pack: Pack, base: &Pack) -> Pack {
    let default_ref = default_pack();
    let own_light = pack.appearance.light.clone();
    let own_dark = pack.appearance.dark.clone();
    let both_own_accent =
        own_light.contains_key(Role::Accent.name()) && own_dark.contains_key(Role::Accent.name());
    let any_own_accent =
        own_light.contains_key(Role::Accent.name()) || own_dark.contains_key(Role::Accent.name());
    let replaces_accent = pack.accent.is_some() || any_own_accent;
    if pack.accent.is_none() && !both_own_accent {
        pack.accent = base.accent;
    }
    let own_dark_canvas = own_dark.contains_key(Role::Canvas.name());
    let is_accent_derived = |role: Role| {
        ACCENT_FAMILY.contains(&role) || matches!(role, Role::Chart1 | Role::Hue1 | Role::Hue1Soft)
    };
    for (colors, defaults, def_side) in [
        (
            &mut pack.appearance.light,
            &base.appearance.light,
            &default_ref.appearance.light,
        ),
        (
            &mut pack.appearance.dark,
            &base.appearance.dark,
            &default_ref.appearance.dark,
        ),
    ] {
        let own_canvas = colors.contains_key(Role::Canvas.name());
        for (role_name, color) in defaults {
            let Some(role) = Role::from_name(role_name) else {
                continue;
            };
            let copy = if role == Role::Shell {
                !own_canvas
            } else if NEAR_BLACKS.contains(&role) {
                !own_dark_canvas && def_side.get(role_name) != Some(color)
            } else if role == Role::Knob {
                !replaces_accent && def_side.get(role_name) != Some(color)
            } else if role.tier() == Tier::Derived {
                !(replaces_accent && is_accent_derived(role))
            } else {
                true
            };
            if copy {
                colors.entry(role_name.clone()).or_insert(*color);
            }
        }
    }
    let canvas = Role::Canvas.name();
    for (hc, base_hc, own_side) in [
        (
            &mut pack.appearance.high_contrast_light,
            &base.appearance.high_contrast_light,
            &own_light,
        ),
        (
            &mut pack.appearance.high_contrast_dark,
            &base.appearance.high_contrast_dark,
            &own_dark,
        ),
    ] {
        let Some(base_colors) = base_hc else {
            continue;
        };
        let own_canvas = own_side.contains_key(canvas)
            || hc
                .as_ref()
                .is_some_and(|colors| colors.contains_key(canvas));
        let inherited: Colors = base_colors
            .iter()
            .filter(|(role_name, _)| {
                !own_side.contains_key(*role_name)
                    && Role::from_name(role_name).is_none_or(|role| {
                        !(replaces_accent && (is_accent_derived(role) || role == Role::Knob))
                            && !(role == Role::Shell && own_canvas)
                    })
            })
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        if !inherited.is_empty() {
            let target = hc.get_or_insert_with(Colors::new);
            for (k, v) in inherited {
                target.entry(k).or_insert(v);
            }
        }
    }
    for (name, color) in &base.colors {
        pack.colors
            .entry(name.clone())
            .or_insert_with(|| color.clone());
    }
    for (values, defaults) in [
        (&mut pack.typography.scale, &base.typography.scale),
        (&mut pack.typography.leading, &base.typography.leading),
        (&mut pack.shape.radius, &base.shape.radius),
    ] {
        for (key, value) in defaults {
            values.entry(key.clone()).or_insert(*value);
        }
    }
    for (slot, base_slot) in [
        (
            &mut pack.typography.family.sans,
            &base.typography.family.sans,
        ),
        (
            &mut pack.typography.family.serif,
            &base.typography.family.serif,
        ),
        (
            &mut pack.typography.family.mono,
            &base.typography.family.mono,
        ),
    ] {
        if slot == SYSTEM_FAMILY && base_slot != SYSTEM_FAMILY {
            slot.clone_from(base_slot);
        }
    }
    if (pack.space.unit - Space::default().unit).abs() < f32::EPSILON {
        pack.space.unit = base.space.unit;
    }
    let def_motion = Motion::default();
    if pack.motion.fast == def_motion.fast {
        pack.motion.fast = base.motion.fast;
    }
    if pack.motion.base == def_motion.base {
        pack.motion.base = base.motion.base;
    }
    if pack.motion.slow == def_motion.slow {
        pack.motion.slow = base.motion.slow;
    }
    if pack.motion.easing == def_motion.easing {
        pack.motion.easing.clone_from(&base.motion.easing);
    }
    if pack.motion.enter == def_motion.enter {
        pack.motion.enter.clone_from(&base.motion.enter);
    }
    if pack.motion.exit == def_motion.exit {
        pack.motion.exit.clone_from(&base.motion.exit);
    }
    pack
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub name: String,
    pub version: u32,
    /// Where the design system's names for the generated tokens come from: a names map file or a
    /// package. The build reads it; the runtime ignores it.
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
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub space: Space,
    #[serde(default)]
    pub motion: Motion,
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
    /// A fill's label color; without one, the look's `text` or `on-accent`, whichever reads more.
    #[serde(default, rename = "on-color", skip_serializing_if = "Option::is_none")]
    pub on_color: Option<Rgba>,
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
    fn ratio(self) -> f32 {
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
    pub family: Families,
    pub scale: BTreeMap<String, f32>,
    pub leading: BTreeMap<String, f32>,
}

/// The faces `sans-serif`, `serif` and `monospace` draw in: a family the lxapp declares with
/// `@font-face`, or `system` for the platform's. `system-ui` and `ui-*` stay the platform's.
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
fn is_easing(value: &str) -> bool {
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
        strong: prefs.high_contrast,
        movable: prefs.high_contrast,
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
            let ink = color.on_color.unwrap_or_else(|| auto_ink(value, palette));
            if boost {
                value = ensure_contrast(value, ink, boosted(4.5));
            }
            app.insert(name.clone(), value);
            app.insert(format!("on-{name}"), ink);
            continue;
        }
        if boost {
            for ground in grounds(color, palette) {
                value = ensure_contrast(value, ground, boosted(color.usage.ratio()));
            }
        }
        app.insert(name.clone(), value);
    }
    app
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

fn is_kebab(name: &str) -> bool {
    name.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    }) && name.starts_with(|first: char| first.is_ascii_lowercase())
}

/// Every reason the pack's app colors would not stand as declared: their names and surfaces,
/// and each pair in light, dark and both high-contrast looks.
fn check_app_colors(pack: &Pack, problems: &mut Vec<Problem>) {
    let mut problem = |appearance, places: Vec<String>, message: String| {
        problems.push(Problem {
            kind: ProblemKind::Flaw,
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
        // A pack that does not resolve is reported by the role checks.
        let Ok(theme) = resolve(pack, &prefs) else {
            continue;
        };
        for (name, color) in &pack.colors {
            let value = theme.app[name];
            let base = color.usage.ratio();
            let needed = if high_contrast {
                boosted(base)
            } else {
                f64::from(base)
            };
            if color.usage == ColorUse::Fill {
                let label = theme.app[&format!("on-{name}")];
                let actual = contrast(label, value);
                if actual + 1e-9 < needed {
                    let near = ensure_contrast(value, label, needed);
                    let nearest = if contrast(near, label) + 1e-9 >= needed {
                        format!("; {name} {} is the nearest that passes", near.hex())
                    } else {
                        String::new()
                    };
                    let inks = Some((label, theme.color(Role::Text)));
                    problem(
                        look,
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
                problem(
                    look,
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

/// Selection and `neutral-soft` keep their base ratios under high contrast: each is a light tint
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

/// The accent's soft tone moved in OKLCH lightness, by bisection, just far enough to stand 3:1
/// off surface and canvas, so text keeps as much contrast on it as the background allows.
fn derive_selection(palette: &[Rgba; ROLE_COUNT]) -> Rgba {
    let soft = palette[Role::AccentSoft as usize];
    let backgrounds = [
        palette[Role::Surface as usize],
        palette[Role::Canvas as usize],
    ];
    let passes = |color: Rgba| backgrounds.iter().all(|&bg| contrast(color, bg) >= 3.0);
    if passes(soft) {
        return soft;
    }
    let tone = soft.oklch();
    // Away from the backgrounds: darker on a light page, lighter on a dark one.
    let target = if palette[Role::Surface as usize].luminance() > 0.18 {
        0.0
    } else {
        1.0
    };
    let (mut near, mut far) = (tone.l, target);
    for _ in 0..40 {
        let mid = (near + far) / 2.0;
        if passes(Oklch { l: mid, ..tone }.rgba(255)) {
            far = mid;
        } else {
            near = mid;
        }
    }
    Oklch { l: far, ..tone }.rgba(255)
}

/// The selection nearest the theme's own that holds all its pairs at once, or what to move when
/// text and the grounds leave no room for one.
fn selection_advice(theme: &ResolvedTheme) -> String {
    let text = theme.color(Role::Text);
    let grounds = [Role::Surface, Role::Canvas];
    let start = theme.color(Role::Selection).oklch();
    let near = (0..=500).find_map(|step| {
        [1.0, -1.0].into_iter().find_map(|sign| {
            let l = start.l + sign * f64::from(step) * 0.002;
            let color = Oklch { l, ..start }.rgba(255);
            ((0.0..=1.0).contains(&l)
                && contrast(text, color) >= 4.5
                && grounds
                    .iter()
                    .all(|&ground| contrast(color, theme.color(ground)) >= 3.0))
            .then_some(color)
        })
    });
    if let Some(near) = near {
        return format!("; selection {} is the nearest that passes", near.hex());
    }
    let off_text = |ground: Role| contrast(text, theme.color(ground));
    let ground = if off_text(Role::Canvas) < off_text(Role::Surface) {
        Role::Canvas
    } else {
        Role::Surface
    }
    .name();
    format!(
        "; no selection reads under text and stands 3.0:1 off {ground}: move text or {ground} until text on {ground} is 13.5:1"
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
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
    use ProblemKind::{Flaw, Unusable};
    let mut problems = Vec::new();
    let mut problem = |kind, appearance, places: Vec<String>, message: String| {
        problems.push(Problem {
            kind,
            appearance,
            message,
            places,
        })
    };
    if pack.version != 1 {
        problem(
            Unusable,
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
                    problem(Flaw, name, at, format!("unknown role {key}{meant}"));
                }
                Some(role) if derive::is_shade(role) => problem(
                    Flaw,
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
        let theme = match resolve(pack, &prefs) {
            Ok(theme) => theme,
            Err(error) => {
                problem(Unusable, name, Vec::new(), error);
                continue;
            }
        };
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
            let lighter = match why.ground {
                Some(ground) if why.lighter >= need => {
                    format!(
                        "lighter, it stands {} off the surface behind it",
                        ratio_text(ground)
                    )
                }
                _ => format!("lighter, {}", ratio_text(why.lighter)),
            };
            let nearest = derive::nearest_passing(fill, ink, &grounds, need)
                .map_or(String::new(), |near| {
                    format!("; {} is the nearest that passes", near.hex())
                });
            problem(
                Flaw,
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
            let needed = if high_contrast && !keeps_base_ratio(foreground, background) {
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
                let nearest = if [foreground, background].contains(&Role::Selection) {
                    let from = if wrote(Role::Selection) {
                        ""
                    } else {
                        "; selection follows accent-soft"
                    };
                    format!("{from}{}", selection_advice(&theme))
                } else if ink.0[3] == 255 && contrast(near, against) + 1e-9 >= needed {
                    format!(
                        "; {} {} is the nearest that passes",
                        moved.name(),
                        near.hex()
                    )
                } else {
                    String::new()
                };
                problem(
                    Flaw,
                    name,
                    vec![place(foreground), place(background)],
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
                problem(Flaw, name, places, miss);
            }
        }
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
                    "theme",
                    at,
                    format!("{group}.{key} is not a step; use {}", steps.join(", ")),
                );
            } else if !(value.is_finite() && *value >= 0.0 && *value <= 16384.0) {
                problem(
                    Unusable,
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
                "theme",
                vec![format!("motion.{key}")],
                format!(
                    "motion.{key} must be linear, ease, ease-in, ease-out, ease-in-out or cubic-bezier(x1, y1, x2, y2) with x in 0-1"
                ),
            );
        }
    }
    check_app_colors(pack, &mut problems);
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
const SAME_GROUND: f64 = 0.015;

/// Whether `pack` writes `role` in its light or dark colors.
fn writes(pack: &Pack, appearance: Appearance, role: Role) -> bool {
    let colors = match appearance {
        Appearance::Light => &pack.appearance.light,
        Appearance::Dark => &pack.appearance.dark,
    };
    colors.contains_key(role.name())
}

/// The color a pack wrote that misses most on `full`, the place `ground` would take without it, and
/// which way to move it: what holds a derived ground back.
fn holding(
    pack: &Pack,
    theme: &ResolvedTheme,
    appearance: Appearance,
    ground: Role,
    full: Rgba,
) -> Option<(Role, &'static str)> {
    CONTRAST
        .iter()
        .filter(|(ink, on, _)| {
            *on == ground && (ink.tier() == Tier::Authored || writes(pack, appearance, *ink))
        })
        .map(|&(ink, _, ratio)| (ink, contrast(theme.color(ink), full) / f64::from(ratio)))
        .filter(|(_, held)| *held < 1.0)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(ink, _)| {
            let lighter = theme.color(ink).luminance() > full.luminance();
            (ink, if lighter { "lighten" } else { "darken" })
        })
}

/// [`advise`] for a host's theme, which also draws the ground around its pages.
pub fn advise_host(pack: &Pack) -> Vec<Problem> {
    let mut advice = advise(pack);
    for (name, appearance) in [("light", Appearance::Light), ("dark", Appearance::Dark)] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let Ok(theme) = resolve(pack, &prefs) else {
            continue;
        };
        let canvas = theme.color(Role::Canvas);
        let step = (theme.color(Role::Shell).oklch().l - canvas.oklch().l).abs();
        if step >= SAME_GROUND {
            continue;
        }
        let fix = if writes(pack, appearance, Role::Shell) {
            None
        } else {
            let full = derive::shell(canvas, appearance == Appearance::Dark, |_| true);
            holding(pack, &theme, appearance, Role::Shell, full)
        };
        advice.push(Problem {
            kind: ProblemKind::Flaw,
            places: Vec::new(),
            appearance: name,
            message: format!(
                "shell is {step:.3} from canvas in lightness; under {SAME_GROUND} a page does not stand out from what is around it{}",
                fix.map_or(String::new(), |(ink, way)| format!(
                    "; {way} {} to give a derived shell room",
                    ink.name()
                ))
            ),
        });
    }
    advice
}

/// Colors that pass every pair yet read alike or poorly: a status color beside a hue or the
/// accent, chart colors a red- or green-blind reader takes for one series, the accent as link text
/// on sunken and tinted grounds, a solid fill lost on the surface,
/// grounds that look the same or step down in dark.
/// Advice for the pack's author, not a failure.
pub fn advise(pack: &Pack) -> Vec<Problem> {
    let mut advice = Vec::new();
    for (name, appearance) in [("light", Appearance::Light), ("dark", Appearance::Dark)] {
        let prefs = Prefs {
            appearance,
            ..Prefs::default()
        };
        let Ok(theme) = resolve(pack, &prefs) else {
            continue;
        };
        let above =
            |over: Role, under: Role| theme.color(over).oklch().l - theme.color(under).oklch().l;
        let step = above(Role::Surface, Role::Canvas).abs();
        if step < SAME_GROUND {
            advice.push(Problem {
                kind: ProblemKind::Flaw,
                places: Vec::new(),
                appearance: name,
                message: format!(
                    "surface is {step:.3} from canvas in lightness; under {SAME_GROUND} a card shows only by its edge"
                ),
            });
        }
        if appearance == Appearance::Dark {
            for (over, under, what) in [
                (Role::Surface, Role::Canvas, "cards"),
                (Role::SurfaceRaised, Role::Surface, "raised cards"),
                (Role::SurfaceOverlay, Role::SurfaceRaised, "menus"),
            ] {
                if above(over, under) <= -SAME_GROUND {
                    advice.push(Problem {
                        kind: ProblemKind::Flaw,
                        places: Vec::new(),
                        appearance: name,
                        message: format!(
                            "{} is darker than {}; {what} will read as holes",
                            over.name(),
                            under.name()
                        ),
                    });
                }
            }
            let full = derive::overlay(theme.color(Role::SurfaceRaised), true);
            if !writes(pack, appearance, Role::SurfaceOverlay)
                && above(Role::SurfaceOverlay, Role::SurfaceRaised) < SAME_GROUND
                && let Some((ink, way)) =
                    holding(pack, &theme, appearance, Role::SurfaceOverlay, full)
            {
                advice.push(Problem {
                    kind: ProblemKind::Flaw,
                    places: Vec::new(),
                    appearance: name,
                    message: format!(
                        "surface-overlay lost its step above surface-raised to keep {0} readable; {way} {0}",
                        ink.name()
                    ),
                });
            }
        }
        for status in [Role::Danger, Role::Success, Role::Warning] {
            let others = Role::ALL.into_iter().filter(|role| {
                *role == Role::Accent
                    || (role.name().starts_with("hue-") && !role.name().ends_with("-soft"))
            });
            for other in others {
                let apart = distance(theme.color(status), theme.color(other));
                if apart < ALIKE {
                    advice.push(Problem {
                        kind: ProblemKind::Flaw,
                        places: Vec::new(),
                        appearance: name,
                        message: format!(
                            "{} is {apart:.1} from {}; under {ALIKE:.0} they read as one color",
                            status.name(),
                            other.name()
                        ),
                    });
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
                for (missing, reader) in [(Cone::Red, "red"), (Cone::Green, "green")] {
                    let apart = distance(a.seen_without(missing), b.seen_without(missing));
                    if apart < ALIKE {
                        advice.push(Problem {
                            kind: ProblemKind::Flaw,
                            places: Vec::new(),
                            appearance: name,
                            message: format!(
                                "{} {} is {apart:.1} from {} {} for a {reader}-blind reader; under {ALIKE:.0} they read as one series",
                                one.name(),
                                a.hex(),
                                other.name(),
                                b.hex()
                            ),
                        });
                    }
                }
            }
        }
        let mut weak = |foreground: Role, background: Role, needed: f64, use_: &str| {
            let ratio = contrast(theme.color(foreground), theme.color(background));
            if ratio + 1e-9 < needed {
                advice.push(Problem {
                    kind: ProblemKind::Flaw,
                    places: Vec::new(),
                    appearance: name,
                    message: format!(
                        "{} is {} on {}; {use_} needs {needed:.1}:1",
                        foreground.name(),
                        ratio_text(ratio),
                        background.name()
                    ),
                });
            }
        };
        // Canvas and surface are proven by the accent's contract.
        for ground in [Role::SurfaceSunken, Role::AccentSoft] {
            weak(Role::Accent, ground, 4.5, "as link text it");
        }
        for solid in [Role::AccentSolid, Role::DangerSolid] {
            weak(solid, Role::Surface, 3.0, "a filled control's edge");
        }
        for (color_name, color) in &pack.colors {
            if color.usage != ColorUse::Fill {
                continue;
            }
            let fill = theme.app[color_name];
            for ground_name in &color.on {
                let Some(ground) = Role::from_name(ground_name) else {
                    continue;
                };
                let ratio = contrast(fill, theme.color(ground));
                if ratio + 1e-9 < 3.0 {
                    advice.push(Problem {
                        kind: ProblemKind::Flaw,
                        places: Vec::new(),
                        appearance: name,
                        message: format!(
                            "{color_name} is {} on {ground_name}; a filled control's edge needs 3.0:1",
                            ratio_text(ratio)
                        ),
                    });
                }
            }
        }
    }
    advice
}

#[cfg(test)]
mod tests;
