//! The resolved role palette pages paint with; colours never reach the View.

use lingxia_theme::{Appearance, Prefs, ROLE_COUNT, Role};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// The role slots, the app's own colours by name with `on-<name>` for each fill's label, and
/// whether it is a dark look, which picks the side of a `light-dark(…)` colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette(
    pub [[u8; 4]; ROLE_COUNT],
    Arc<BTreeMap<String, [u8; 4]>>,
    bool,
);

impl Palette {
    /// A palette of roles alone.
    pub fn from_roles(roles: [[u8; 4]; ROLE_COUNT]) -> Palette {
        Palette(roles, Arc::default(), false)
    }

    /// `theme` as painted: its roles and its app colours.
    pub fn from_theme(theme: &lingxia_theme::ResolvedTheme) -> Palette {
        let app = theme
            .app
            .iter()
            .map(|(name, color)| (name.clone(), color.0))
            .collect();
        Palette(
            theme.palette.map(|color| color.0),
            Arc::new(app),
            theme.appearance == Appearance::Dark,
        )
    }

    /// The default pack for `dark`, used until the host pushes a palette.
    pub fn builtin(dark: bool) -> Palette {
        Self::builtin_for(dark, false)
    }

    /// The default pack for `dark` and the system's increased-contrast preference.
    pub fn builtin_for(dark: bool, high_contrast: bool) -> Palette {
        static BUILTIN: OnceLock<[Palette; 4]> = OnceLock::new();
        BUILTIN.get_or_init(|| {
            let pack = lingxia_theme::default_pack();
            [(false, false), (true, false), (false, true), (true, true)].map(
                |(dark, high_contrast)| {
                    let prefs = Prefs {
                        appearance: if dark {
                            Appearance::Dark
                        } else {
                            Appearance::Light
                        },
                        high_contrast,
                        ..Prefs::default()
                    };
                    let theme =
                        lingxia_theme::resolve(&pack, &prefs).expect("default pack resolves");
                    Palette::from_theme(&theme)
                },
            )
        })[usize::from(dark) + 2 * usize::from(high_contrast)]
        .clone()
    }

    /// The environment's `palette` push: `{ revision, colors, app? }`, one hex for each of the
    /// `ROLE_COUNT` slots and one per app colour.
    pub fn decode(value: &serde_json::Value) -> Result<Palette, String> {
        let invalid = || "UI_ENVIRONMENT: invalid palette".to_string();
        let colors = value["colors"].as_array().ok_or_else(invalid)?;
        if colors.len() != ROLE_COUNT {
            return Err(format!(
                "UI_ENVIRONMENT: a palette has {ROLE_COUNT} colours, not {}",
                colors.len()
            ));
        }
        if !value["revision"].is_u64() {
            return Err(invalid());
        }
        let mut roles = [[0; 4]; ROLE_COUNT];
        for (slot, color) in roles.iter_mut().zip(colors) {
            *slot = color
                .as_str()
                .and_then(lingxia_theme::Rgba::parse)
                .ok_or_else(invalid)?
                .0;
        }
        let mut palette = Palette::from_roles(roles);
        let mut app = BTreeMap::new();
        if let Some(pushed) = value.get("app") {
            let pushed = pushed
                .as_object()
                .filter(|colors| colors.len() <= 2 * lingxia_theme::APP_COLOR_LIMIT)
                .ok_or_else(invalid)?;
            for (name, color) in pushed {
                let color = color
                    .as_str()
                    .and_then(lingxia_theme::Rgba::parse)
                    .ok_or_else(invalid)?;
                app.insert(name.clone(), color.0);
            }
        }
        palette.1 = Arc::new(app);
        Ok(palette)
    }

    /// This palette for a `dark` look, which a push does not carry itself.
    pub fn for_look(mut self, dark: bool) -> Palette {
        self.2 = dark;
        self
    }

    /// The app colour `name`, if the pushed theme has it.
    pub fn app(&self, name: &str) -> Option<[u8; 4]> {
        self.1.get(name).copied()
    }

    pub fn role(&self, role: Role) -> [u8; 4] {
        self.0[role as usize]
    }

    /// This palette as drawn inside `surface`: a lifted surface hands its contents its own lines.
    pub fn under(&self, surface: Role) -> Palette {
        let mut scoped = self.clone();
        for role in Role::ALL {
            scoped.0[role as usize] = self.role(role.under(surface));
        }
        scoped
    }

    /// A wire colour: `#rrggbb[aa]`, a role or app colour, either with `/NN` alpha percent,
    /// `light-dark(light, dark)` of those, or a `color-mix()` of them blended at paint.
    pub fn resolve(&self, value: &str) -> Result<[u8; 4], String> {
        let ([r, g, b, a], percent) = match parse(value)? {
            WireColor::Literal(rgba) => return Ok(rgba),
            WireColor::Look(light, dark) => {
                return self.resolve(if self.2 { dark } else { light });
            }
            WireColor::Mix(mix) => {
                let (a, b) = (self.resolve(mix.a)?, self.resolve(mix.b)?);
                let mixed = lingxia_theme::mix_rgba(
                    mix.space,
                    mix.hue,
                    lingxia_theme::Rgba(a),
                    mix.a_percent,
                    lingxia_theme::Rgba(b),
                    mix.b_percent,
                );
                return Ok(mixed.0);
            }
            WireColor::Role(role, percent) => (self.role(role), percent),
            WireColor::App(name, percent) => (self.app_or_neutral(name)?, percent),
        };
        Ok([
            r,
            g,
            b,
            ((u32::from(a) * u32::from(percent) + 50) / 100) as u8,
        ])
    }

    /// A name the pushed theme lacks fails a debug build; a release one paints muted text,
    /// never transparent, and logs it once.
    fn app_or_neutral(&self, name: &str) -> Result<[u8; 4], String> {
        if let Some(color) = self.app(name) {
            return Ok(color);
        }
        if cfg!(debug_assertions) {
            return Err(format!("UI_COLOR: app.{name} is not in this app's theme"));
        }
        static LOGGED: OnceLock<()> = OnceLock::new();
        if LOGGED.set(()).is_ok() {
            log::warn!("UI_COLOR: app.{name} is not in this app's theme; painting text-muted");
        }
        Ok(self.role(Role::TextMuted))
    }
}

pub(crate) enum WireColor<'a> {
    Literal([u8; 4]),
    Role(Role, u8),
    /// An app colour by name; which names exist is the pushed theme's question.
    App(&'a str, u8),
    /// A class value that differs by appearance, lowered at paint so the switch needs no rerun.
    Look(&'a str, &'a str),
    /// `color-mix(in <space>[ <hue> hue], a p%, b q%)` of colours that follow the theme.
    Mix(WireMix<'a>),
}

pub(crate) struct WireMix<'a> {
    pub space: lingxia_theme::ColorSpace,
    pub hue: lingxia_theme::HueMethod,
    pub a: &'a str,
    pub a_percent: f64,
    pub b: &'a str,
    pub b_percent: f64,
}

/// `value` split at its top-level commas.
fn split_top(value: &str) -> Vec<&str> {
    let (mut parts, mut depth, mut start) = (Vec::new(), 0usize, 0);
    for (i, byte) in value.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                parts.push(value[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(value[start..].trim());
    parts
}

// `<wire colour> <p>%`; an operand is any wire colour but another mix.
fn mix_operand(part: &str) -> Result<(&str, f64), String> {
    let bad = || "UI_COLOR: a color-mix() operand is a colour and a percentage 0-100".to_string();
    let (color, percent) = part.rsplit_once(' ').ok_or_else(bad)?;
    let percent = percent
        .strip_suffix('%')
        .and_then(|p| p.parse::<f64>().ok())
        .filter(|p| (0.0..=100.0).contains(p))
        .ok_or_else(bad)?;
    let color = color.trim();
    if matches!(parse(color)?, WireColor::Mix(_)) {
        return Err("UI_COLOR: a color-mix() does not nest".into());
    }
    Ok((color, percent))
}

fn parse_mix(inner: &str) -> Result<WireMix<'_>, String> {
    let bad = || "UI_COLOR: expected color-mix(in <space>, a p%, b q%)".to_string();
    let [head, a, b] = split_top(inner)[..] else {
        return Err(bad());
    };
    let mut words = head.strip_prefix("in ").ok_or_else(bad)?.split_whitespace();
    let space = words
        .next()
        .and_then(lingxia_theme::ColorSpace::from_name)
        .ok_or_else(bad)?;
    let hue = match (words.next(), words.next(), words.next()) {
        (None, ..) => lingxia_theme::HueMethod::Shorter,
        (Some(method), Some("hue"), None) if space.polar() => {
            lingxia_theme::HueMethod::from_name(method).ok_or_else(bad)?
        }
        _ => return Err(bad()),
    };
    let ((a, a_percent), (b, b_percent)) = (mix_operand(a)?, mix_operand(b)?);
    if a_percent + b_percent <= 0.0 {
        return Err(bad());
    }
    Ok(WireMix {
        space,
        hue,
        a,
        a_percent,
        b,
        b_percent,
    })
}

pub(crate) fn parse(value: &str) -> Result<WireColor<'_>, String> {
    if let Some(inner) = value
        .strip_prefix("color-mix(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return parse_mix(inner).map(WireColor::Mix);
    }
    if let Some(pair) = value
        .strip_prefix("light-dark(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let [light, dark] = split_top(pair)[..] else {
            return Err("UI_COLOR: light-dark() takes two colours".into());
        };
        for side in [light, dark] {
            if matches!(parse(side)?, WireColor::Look(..)) {
                return Err("UI_COLOR: light-dark() does not nest".into());
            }
        }
        return Ok(WireColor::Look(light, dark));
    }
    parse_one(value)
}

fn parse_one(value: &str) -> Result<WireColor<'_>, String> {
    if value.starts_with('#') {
        return lingxia_theme::Rgba::parse(value)
            .map(|color| WireColor::Literal(color.0))
            .ok_or_else(|| "UI_COLOR: expected #rrggbb or #rrggbbaa".into());
    }
    let (name, percent) = match value.split_once('/') {
        Some((name, alpha)) => (
            name,
            alpha
                .parse::<u8>()
                .ok()
                .filter(|p| *p <= 100 && !alpha.starts_with('+'))
                .ok_or("UI_COLOR: a role alpha is 0-100")?,
        ),
        None => (value, 100),
    };
    if let Some(app) = name.strip_prefix("app.") {
        let kebab = app.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        }) && app.starts_with(|first: char| first.is_ascii_lowercase());
        return if kebab {
            Ok(WireColor::App(app, percent))
        } else {
            Err(format!("UI_COLOR: {name} is not an app colour name"))
        };
    }
    let role = Role::from_name(name)
        .filter(|role| role.authorable())
        .ok_or_else(|| format!("UI_COLOR: unknown role {name}"))?;
    Ok(WireColor::Role(role, percent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_resolve_per_appearance_with_alpha_and_hex_passes_through() {
        let (light, dark) = (Palette::builtin(false), Palette::builtin(true));
        assert_ne!(light.resolve("canvas"), dark.resolve("canvas"));
        let text = light.role(Role::Text);
        assert_eq!(
            light.resolve("text/8").unwrap(),
            [text[0], text[1], text[2], 20]
        );
        assert_eq!(
            light.resolve("#12345680").unwrap(),
            [0x12, 0x34, 0x56, 0x80]
        );
        for bad in ["brand", "text/101", "text/x", "#1234", "Surface", "text/+5"] {
            assert!(light.resolve(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_increased_contrast_preference_resolves_the_high_contrast_variant() {
        for dark in [false, true] {
            let (base, high) = (Palette::builtin(dark), Palette::builtin_for(dark, true));
            let ratio = |p: &Palette| {
                lingxia_theme::contrast(
                    lingxia_theme::Rgba(p.role(Role::TextMuted)),
                    lingxia_theme::Rgba(p.role(Role::Surface)),
                )
            };
            assert!(ratio(&high) > ratio(&base), "dark={dark}");
            assert!(ratio(&high) >= 7.0, "AAA for body-like text, dark={dark}");
        }
        assert_eq!(
            Palette::builtin(false).resolve("shadow/10").unwrap(),
            [0, 0, 0, 26]
        );
    }

    #[test]
    fn a_light_dark_colour_resolves_by_the_palettes_look() {
        let value = "light-dark(shadow/5, #ff000080)";
        assert_eq!(
            Palette::builtin(false).resolve(value).unwrap(),
            [0, 0, 0, 13]
        );
        assert_eq!(
            Palette::builtin(true).resolve(value).unwrap(),
            [255, 0, 0, 128]
        );
        let pushed = Palette::builtin(false).clone().for_look(true);
        assert_eq!(pushed.resolve(value).unwrap(), [255, 0, 0, 128]);
        for bad in [
            "light-dark(text)",
            "light-dark(text, brand)",
            "light-dark(text, light-dark(text, text))",
        ] {
            assert!(Palette::builtin(false).resolve(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn app_colours_resolve_by_name_with_alpha_from_the_push() {
        let pushed = serde_json::json!({
            "revision": 1,
            "colors": vec!["#000000"; ROLE_COUNT],
            "app": {"trend-up": "#0f7b3f", "on-brand-band": "#ffffff"},
        });
        let palette = Palette::decode(&pushed).unwrap();
        assert_eq!(
            palette.resolve("app.trend-up").unwrap(),
            [0x0f, 0x7b, 0x3f, 255]
        );
        assert_eq!(
            palette.resolve("app.on-brand-band/40").unwrap(),
            [255, 255, 255, 102]
        );
        for bad in ["app.Trend", "app.", "app.trend-up/101", "app.-x"] {
            assert!(palette.resolve(bad).is_err(), "{bad}");
        }
        if cfg!(debug_assertions) {
            assert!(palette.resolve("app.trend-down").is_err());
        } else {
            assert_eq!(
                palette.resolve("app.trend-down").unwrap(),
                palette.role(Role::TextMuted)
            );
        }
        let bad = serde_json::json!({
            "revision": 1,
            "colors": vec!["#000000"; ROLE_COUNT],
            "app": {"x": "red"},
        });
        assert!(Palette::decode(&bad).is_err());
    }

    #[test]
    fn a_pushed_palette_has_every_slot() {
        let mut colors = vec!["#000000"; ROLE_COUNT];
        colors[Role::Surface as usize] = "#ff000080";
        let pushed = serde_json::json!({"revision": 3, "colors": colors});
        let palette = Palette::decode(&pushed).unwrap();
        assert_eq!(palette.role(Role::Canvas), [0, 0, 0, 255]);
        assert_eq!(palette.role(Role::Surface), [255, 0, 0, 128]);
        let mut red = vec!["#000000"; ROLE_COUNT];
        red[0] = "red";
        for bad in [
            serde_json::json!({"colors": vec!["#000000"; ROLE_COUNT]}),
            serde_json::json!({"revision": 1, "colors": ["#000000", "#ff000080"]}),
            serde_json::json!({"revision": 1, "colors": vec!["#000000"; ROLE_COUNT + 1]}),
            serde_json::json!({"revision": 1, "colors": red}),
        ] {
            assert!(Palette::decode(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_live_mix_blends_its_resolved_operands_per_look() {
        let (light, dark) = (Palette::builtin(false), Palette::builtin(true));
        let value = "color-mix(in srgb, light-dark(#ff0000,#0000ff) 50%, surface 50%)";
        let blend = |palette: &Palette, side: [u8; 4]| {
            let surface = palette.role(Role::Surface);
            lingxia_theme::mix_rgba(
                lingxia_theme::ColorSpace::Srgb,
                lingxia_theme::HueMethod::Shorter,
                lingxia_theme::Rgba(side),
                50.0,
                lingxia_theme::Rgba(surface),
                50.0,
            )
            .0
        };
        assert_eq!(
            light.resolve(value).unwrap(),
            blend(&light, [255, 0, 0, 255])
        );
        assert_eq!(dark.resolve(value).unwrap(), blend(&dark, [0, 0, 255, 255]));
        assert_eq!(
            light
                .resolve("color-mix(in srgb, #ff0000 30%, #0000ff 30%)")
                .unwrap(),
            [128, 0, 128, 153]
        );
        let inside = "light-dark(color-mix(in oklch longer hue, accent 40%, #ffffff 60%),#000000)";
        assert!(light.resolve(inside).is_ok());
        assert_eq!(dark.resolve(inside).unwrap(), [0, 0, 0, 255]);
        for bad in [
            "color-mix(in srgb, accent 50%)",
            "color-mix(in srgb, accent, surface)",
            "color-mix(in srgb longer hue, accent 50%, surface 50%)",
            "color-mix(in nowhere, accent 50%, surface 50%)",
            "color-mix(in srgb, accent 150%, surface 50%)",
            "color-mix(in srgb, accent 0%, surface 0%)",
            "color-mix(in srgb, color-mix(in srgb, accent 50%, text 50%) 50%, surface 50%)",
            "color-mix(in srgb, brand 50%, surface 50%)",
        ] {
            assert!(light.resolve(bad).is_err(), "{bad}");
        }
    }
}
