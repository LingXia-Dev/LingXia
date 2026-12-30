//! The resolved role palette pages paint with; colours never reach the View.

use crate::protocol::{Record, field, tag};
use lingxia_theme::{Appearance, Color, Prefs, ROLE_COUNT, Role};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// The role slots, the app's own colours by name with `on-<name>` for each fill's label, and
/// whether it is a dark look, which picks the side of a `light-dark(…)` colour, a high-contrast
/// one, and one whose glass is solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette(
    pub [[u8; 4]; ROLE_COUNT],
    Arc<BTreeMap<String, [u8; 4]>>,
    bool,
    bool,
    bool,
);

/// What a page lies on, and paints when it has no background of its own: `floats` over others, as
/// a sheet, drawer or dialog, or not.
pub(crate) fn floor(floats: bool) -> Role {
    if floats {
        Role::SurfaceOverlay
    } else {
        Role::Canvas
    }
}

/// Whether any role draws as another one on `ground`, a node's nearest surface.
pub(crate) fn redraws(ground: Role) -> bool {
    Role::Line.under(ground) != Role::Line
}

/// The colour a node's text and its `currentColor` paint in. Only [`Palette::ink`] resolves it, so
/// no text is painted in a chart colour that does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ink {
    color: String,
    /// A drawing that names its colour itself matches that colour's lines and fills instead.
    mark: bool,
}

impl Ink {
    pub(crate) fn is_on_accent(&self) -> bool {
        self.color == "on-accent"
    }

    pub(crate) fn text(color: impl Into<String>) -> Ink {
        Ink {
            color: color.into(),
            mark: false,
        }
    }

    /// `color` as `record` itself names it.
    pub(crate) fn named(record: &Record, color: &str) -> Ink {
        Ink {
            color: color.into(),
            mark: matches!(record.tag, tag::VECTOR | tag::CANVAS)
                || record.tag == tag::VIEW && record.string(field::ROLE) == Some("img"),
        }
    }

    /// This colour as `record` inherits it: an image hands it to its drawing, never to a text.
    pub(crate) fn inherited(&self, record: &Record) -> Ink {
        Ink {
            color: self.color.clone(),
            mark: self.mark && matches!(record.tag, tag::VIEW | tag::VECTOR | tag::CANVAS),
        }
    }
}

impl Palette {
    /// A palette of roles alone.
    pub fn from_roles(roles: [[u8; 4]; ROLE_COUNT]) -> Palette {
        Palette(roles, Arc::default(), false, false, false)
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
            theme.high_contrast,
            theme.glass == Some(lingxia_theme::GlassMode::Solid),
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
        let invalid = || "VIEW_ENVIRONMENT: invalid palette".to_string();
        let colors = value["colors"].as_array().ok_or_else(invalid)?;
        if colors.len() != ROLE_COUNT {
            return Err(format!(
                "VIEW_ENVIRONMENT: a palette has {ROLE_COUNT} colours, not {}",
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
        if let Some(pushed) = value.get("glass") {
            let mode = serde_json::from_value::<lingxia_theme::GlassMode>(pushed.clone())
                .map_err(|error| format!("VIEW_ENVIRONMENT: {error}"))?;
            palette.4 = mode == lingxia_theme::GlassMode::Solid;
        }
        Ok(palette)
    }

    /// This palette for a `dark` look, which a push does not carry itself.
    pub fn for_look(mut self, dark: bool) -> Palette {
        self.2 = dark;
        self
    }

    /// Carries the host's high-contrast flag onto a pushed Theme Pack palette.
    pub fn with_high_contrast(mut self, high_contrast: bool) -> Palette {
        self.3 = high_contrast;
        self
    }

    /// The app colour `name`, if the pushed theme has it.
    pub fn app(&self, name: &str) -> Option<[u8; 4]> {
        self.1.get(name).copied()
    }

    pub fn high_contrast(&self) -> bool {
        self.3
    }

    /// The theme draws glass as a plain fill.
    pub fn solid_glass(&self) -> bool {
        self.4
    }

    pub fn role(&self, role: Role) -> [u8; 4] {
        self.0[role as usize]
    }

    /// This palette as drawn on `ground`: a lifted surface hands its contents its own lines, an
    /// overlay its own fill too.
    pub(crate) fn under(&self, ground: Role) -> Palette {
        let mut scoped = self.clone();
        for role in Role::ALL {
            scoped.0[role as usize] = self.role(role.under(ground));
        }
        scoped
    }

    /// A wire colour: `#rrggbb[aa]`, a role or app colour, either with `/NN` alpha percent,
    /// `light-dark(light, dark)` of those, or a `color-mix()` of them blended at paint.
    pub fn resolve(&self, value: &str) -> Result<[u8; 4], String> {
        self.resolve_color(&parse(value)?, &|role| role)
    }

    /// What `ink` paints: a chart colour as text moves until it reads.
    pub(crate) fn ink(&self, ink: &Ink) -> Result<[u8; 4], String> {
        let color = parse(&ink.color)?;
        if ink.mark {
            self.resolve_color(&color, &|role| role)
        } else {
            self.resolve_color(&color, &Role::as_text)
        }
    }

    fn resolve_color(
        &self,
        color: &Color,
        drawn: &dyn Fn(Role) -> Role,
    ) -> Result<[u8; 4], String> {
        let ([r, g, b, a], percent) = match color {
            Color::Rgba(rgba) => return Ok(rgba.0),
            Color::LightDark(light, dark) => {
                return self.resolve_color(if self.2 { dark } else { light }, drawn);
            }
            Color::Mix(mix) => {
                let a = self.resolve_color(&mix.a, drawn)?;
                let b = self.resolve_color(&mix.b, drawn)?;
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
            Color::Role(role, percent) => (self.role(drawn(*role)), *percent),
            Color::App(name, percent) => (self.app_or_neutral(name)?, *percent),
            Color::CurrentColor => return Err(CURRENT.into()),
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
            return Err(format!("VIEW_COLOR: app.{name} is not in this app's theme"));
        }
        static LOGGED: OnceLock<()> = OnceLock::new();
        if LOGGED.set(()).is_ok() {
            log::warn!("VIEW_COLOR: app.{name} is not in this app's theme; painting text-muted");
        }
        Ok(self.role(Role::TextMuted))
    }
}

const CURRENT: &str = "VIEW_COLOR: currentColor is not taken here";

/// A wire colour through the one `<color>` grammar; `currentColor` is the caller's to handle.
/// Parses are cached, since a page repeats a few dozen colours every frame.
pub(crate) fn parse(value: &str) -> Result<Color, String> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    const CACHED: usize = 1024;
    thread_local! {
        static CACHE: RefCell<HashMap<String, Result<Color, String>>> = RefCell::new(HashMap::new());
    }
    let parsed = CACHE.with(|cache| {
        if let Some(hit) = cache.borrow().get(value) {
            return hit.clone();
        }
        let parsed = lingxia_theme::parse_color(value).map_err(|error| error.to_string());
        let mut cache = cache.borrow_mut();
        if cache.len() >= CACHED {
            cache.clear();
        }
        cache.insert(value.to_owned(), parsed.clone());
        parsed
    })?;
    if contains_current(&parsed) {
        return Err(CURRENT.into());
    }
    Ok(parsed)
}

fn contains_current(color: &Color) -> bool {
    match color {
        Color::CurrentColor => true,
        Color::LightDark(light, dark) => contains_current(light) || contains_current(dark),
        Color::Mix(mix) => contains_current(&mix.a) || contains_current(&mix.b),
        _ => false,
    }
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
        for bad in ["brand", "text/101", "text/x", "#12345", "currentColor"] {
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
        for bad in ["light-dark(text)", "light-dark(text, brand)"] {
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
