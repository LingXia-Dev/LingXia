//! Theme roles for native chrome and WebView pages, from the same resolver View pages use.

use lingxia_platform::traits::prelude::*;
use lingxia_theme::{GroundSteps, Rgba, Role, ThemeLooks, looks};
use std::sync::Arc;

/// Whether the product is in high contrast: the user's `more` override, or the system's
/// high-contrast setting when contrast preference is `auto`.
pub fn high_contrast() -> bool {
    match super::host_contrast_update().preference {
        super::ContrastPreference::More => true,
        super::ContrastPreference::Auto => super::system_high_contrast(),
    }
}

/// A role of the host's theme, for product chrome; `None` when the product ships no theme, so
/// desktop shells keep their native colours.
pub fn host_role(role: Role, dark: bool) -> Option<Rgba> {
    Some(host_looks()?.role(role, dark, high_contrast()))
}

/// What product chrome draws on `ground` itself, in the host's theme: rows and dividers as steps
/// of it. `None` without a host theme.
pub fn host_ground(ground: Role, dark: bool) -> Option<GroundSteps> {
    Some(host_looks()?.on_ground(ground, dark, high_contrast()))
}

/// The hairline round the page card on the shell in the host's theme, transparent where the two
/// grounds part without one. `None` without a host theme.
pub fn host_page_edge(dark: bool) -> Option<Rgba> {
    let edge = host_looks()?.page_edge(dark, high_contrast());
    Some(edge.unwrap_or(Rgba([0; 4])))
}

/// Whether product chrome draws no translucent material: the product is in high contrast, or the
/// host's theme turns glass off.
pub fn host_glass_solid() -> bool {
    high_contrast() || host_looks().is_some_and(|looks| looks.glass_solid())
}

/// How much of `ground` product chrome lays over a system material that at worst looks like
/// `beneath`; see [`lingxia_theme::share_over`]. `None` without a host theme.
pub fn host_ground_share(ground: Role, beneath: Rgba, dark: bool) -> Option<f64> {
    let looks = host_looks()?;
    let role = |role| looks.role(role, dark, high_contrast());
    Some(lingxia_theme::share_over(
        role(ground),
        role(Role::Text),
        role(Role::TextMuted),
        beneath,
    ))
}

/// The host theme's looks, cached by the pack's text, which a dev session may replace.
pub fn host_looks() -> Option<Arc<ThemeLooks>> {
    Some(looks(Some(&lingxia_host_config::host_theme_pack()?)))
}

/// A role of the theme `appid` renders with (its active plugin's, else its own, else the host's,
/// else the default).
pub fn app_role(appid: &str, role: Role, dark: bool) -> Rgba {
    let looks = match super::try_get(appid) {
        Some(app) => match app.peek_current_page_path() {
            Some(path) => app.theme_looks_for_path(&path),
            None => app.theme_looks(),
        },
        None => host_looks().unwrap_or_else(|| looks(None)),
    };
    looks.role(role, dark, high_contrast())
}

/// A role for native chrome: `appid`'s theme, or with an empty `appid`, and for a role
/// only a host's theme sets, the host's (`None` without a host theme). `None` for an unknown role
/// name.
pub fn theme_role(appid: &str, role: &str, dark: bool) -> Option<Rgba> {
    let role = Role::from_name(role)?;
    if appid.is_empty() || role.host_only() {
        host_role(role, dark)
    } else {
        Some(app_role(appid, role, dark))
    }
}

/// What lies under what a host shows, in the look it has now, until it has drawn and where it
/// draws nothing: `shown` is a page's instance id or webtag, a float's surface id, or empty for the
/// page `appid` shows. A float with a web document in it lies on its lxapp's. `None` once that is
/// gone.
pub fn floor_of(appid: &str, shown: &str) -> Option<Rgba> {
    super::try_get(appid)?.floor_of(shown)
}

/// The look the page `shown` (its instance id or webtag) pins; `None` where it follows its lxapp.
pub fn pin_of(appid: &str, shown: &str) -> Option<super::page_chrome::ResolvedAppearance> {
    super::try_get(appid)?.pin_of(shown)
}

/// `role` in the theme and look of what [`floor_of`] answers for, for the edge round it.
pub fn role_of(appid: &str, shown: &str, role: &str) -> Option<Rgba> {
    super::try_get(appid)?.role_of(shown, role)
}

/// What a host shows of an lxapp.
struct Shown {
    /// `None` for a web document.
    page: Option<crate::PageInstance>,
    floats: bool,
}

/// `--lx-<role>` for every role but the host's own and `--lx-app-<name>` for every app colour of
/// one look, as CSS declarations.
fn declarations(looks: &ThemeLooks, dark: bool, high_contrast: bool) -> String {
    let palette = looks.palette(dark, high_contrast);
    let mut out = String::new();
    for role in Role::ALL.into_iter().filter(|role| !role.host_only()) {
        out.push_str("--lx-");
        out.push_str(role.name());
        out.push(':');
        out.push_str(&palette[role as usize].hex());
        out.push(';');
    }
    for (name, color) in looks.app_colors(dark, high_contrast) {
        out.push_str("--lx-app-");
        out.push_str(name);
        out.push(':');
        out.push_str(&color.hex());
        out.push(';');
    }
    out
}

/// The role and app-colour variables a WebView page reads, for one look. Plain `:root`, injected
/// first in `<head>`: a page stylesheet declaring the same name comes later and wins.
pub fn role_stylesheet(looks: &ThemeLooks, dark: bool, high_contrast: bool) -> String {
    format!(":root{{{}}}", declarations(looks, dark, high_contrast))
}

#[cfg(feature = "dev")]
pub fn apply_dev_theme(
    appid: Option<&str>,
    pack: Option<&str>,
    written: Option<serde_json::Value>,
) -> Result<usize, String> {
    let Some(appid) = appid else {
        return super::host_theme::replace_base(pack, written);
    };
    let Some(app) = super::try_get(appid) else {
        return Ok(0);
    };
    app.state.lock().unwrap().dev_theme_pack =
        pack.map(|pack| lingxia_theme::lxapp_pack(pack.to_owned()));
    app.copy_fonts();
    Ok(app.show_theme())
}

/// The fonts of the host theme `pack` this device does not have yet; pages draw in the system's
/// until [`show_host_fonts`].
#[cfg(feature = "dev")]
pub fn absent_host_fonts(pack: &str) -> Vec<lingxia_theme::PackedFont> {
    super::runtime_registry::get_platform()
        .map(|platform| super::theme_fonts::dev::absent(&platform, pack))
        .unwrap_or_default()
}

/// Keeps a font of [`absent_host_fonts`]; false when there is none to show.
#[cfg(feature = "dev")]
pub fn receive_host_font(
    name: &lingxia_theme::PackedFont,
    contents: Result<Vec<u8>, String>,
) -> bool {
    super::runtime_registry::get_platform().is_some_and(|platform| {
        let contents = contents.map(std::io::Cursor::new);
        super::theme_fonts::dev::receive(&platform, name, contents)
    })
}

/// Every font that was to come has: pages take those that `arrived`.
#[cfg(feature = "dev")]
pub fn show_host_fonts(arrived: bool) {
    if let Some(platform) = super::runtime_registry::get_platform() {
        super::theme_fonts::dev::settle(&platform);
    }
    if arrived {
        super::host_theme::show_again();
    }
}

/// Keeps the fonts of the host's theme that lie in `beside`, before the first page.
#[cfg(feature = "dev")]
pub fn take_host_fonts(platform: &lingxia_platform::Platform, beside: &std::path::Path) {
    super::theme_fonts::dev::take_all(platform, beside);
}

/// The host's theme reaches what wears it, and with `fonts` also what only draws in its fonts.
pub(super) fn show_host_theme(fonts: bool) -> usize {
    let apps: Vec<_> = super::get_lxapps_manager()
        .map(|manager| {
            manager
                .lxapps
                .iter()
                .map(|entry| entry.value().clone())
                .collect()
        })
        .unwrap_or_default();
    let pages = apps
        .into_iter()
        .filter(|app| fonts || app.read_theme_pack().is_none())
        .map(|app| app.push_theme(fonts))
        .sum();
    if let Some(layer) = crate::feedback::feedback_layer() {
        layer.theme_changed();
    }
    if let Some(platform) = super::runtime_registry::get_platform() {
        platform.host_roles_changed();
    }
    pages
}

/// The id of the `<style>` element holding [`role_stylesheet`].
const ROLE_STYLE_ID: &str = "lx-roles";

impl super::LxApp {
    #[cfg(any(test, feature = "dev"))]
    pub(crate) fn show_theme(&self) -> usize {
        let count = self.push_theme(true);
        if let Some(layer) = crate::feedback::feedback_layer() {
            layer.theme_changed();
        }
        self.ask_for_floors();
        count
    }

    /// `all`: also the pages of a plugin in a theme of its own.
    fn push_theme(&self, all: bool) -> usize {
        use std::sync::atomic::{AtomicU64, Ordering};
        // Past every seeded pack (revision 0), and rising so a View drops an older push.
        static REVISION: AtomicU64 = AtomicU64::new(0);
        let revision = REVISION.fetch_add(1, Ordering::AcqRel) + 1;
        self.state.lock().unwrap().theme_looks = None;
        self.sync_host_ui();
        let mut pages = 0;
        for page in self.live_page_instances() {
            let own = page
                .plugin_id()
                .is_some_and(|id| self.read_own_plugin_theme_pack(&id).is_some());
            if all || !own {
                page.push_theme(page.theme_or_default(), revision);
            }
            if !own {
                pages += 1;
            }
        }
        pages
    }

    /// What [`floor_of`] answers may have moved: hosts ask again for what they show.
    pub(crate) fn ask_for_floors(&self) {
        self.platform.host_roles_changed();
    }

    /// See [`floor_of`].
    pub(crate) fn floor_of(&self, shown: &str) -> Option<Rgba> {
        let shown = self.shown(shown)?;
        let floor = if shown.floats {
            Role::SurfaceOverlay
        } else {
            Role::Canvas
        };
        Some(self.role_on(&shown, floor))
    }

    /// See [`pin_of`].
    pub(crate) fn pin_of(&self, shown: &str) -> Option<super::page_chrome::ResolvedAppearance> {
        self.shown(shown)?.page?.appearance_pin()
    }

    /// See [`role_of`].
    pub(crate) fn role_of(&self, shown: &str, role: &str) -> Option<Rgba> {
        let role = Role::from_name(role).filter(|role| !role.host_only())?;
        Some(self.role_on(&self.shown(shown)?, role))
    }

    fn shown(&self, shown: &str) -> Option<Shown> {
        let on_page = |page: crate::PageInstance| Shown {
            floats: page.floats(),
            page: Some(page),
        };
        if shown.is_empty() {
            let page = (self.peek_current_page_path()).and_then(|path| self.get_page(&path));
            return Some(page.map_or_else(
                || Shown {
                    page: None,
                    floats: self.current_open_region() == Some(super::LxAppOpenRegion::Sheet),
                },
                on_page,
            ));
        }
        let tag = lingxia_surface::WebTag::from(shown);
        let instance = tag.page_instance_id().unwrap_or(shown);
        self.get_page_by_instance_id_str(instance)
            .or_else(|| self.surface_page(shown))
            .map(on_page)
            .or_else(|| {
                Some(Shown {
                    page: None,
                    floats: self.surface_floats(shown)?,
                })
            })
    }

    fn role_on(&self, shown: &Shown, role: Role) -> Rgba {
        match &shown.page {
            Some(page) => page.theme_role(role),
            None => {
                let dark = self.appearance_state().resolved.is_dark();
                self.theme_looks().role(role, dark, high_contrast())
            }
        }
    }

    /// The looks of the theme this lxapp renders with.
    pub fn theme_looks(&self) -> Arc<ThemeLooks> {
        let cached = self.state.lock().unwrap().theme_looks.clone();
        let own = cached.unwrap_or_else(|| {
            let own = self.read_theme_pack().map(|pack| looks(Some(&pack)));
            self.state.lock().unwrap().theme_looks = Some(own.clone());
            own
        });
        own.or_else(host_looks).unwrap_or_else(|| looks(None))
    }

    /// The looks of the theme the page at `path` renders with: its owning plugin's own
    /// `theme.json` if it is a plugin page that bundles one, else this lxapp's theme.
    pub fn theme_looks_for_path(&self, path: &str) -> Arc<ThemeLooks> {
        if let Some((plugin_id, _)) = crate::plugin::parse_plugin_page_path(path)
            && let Some(pack) = self.read_own_plugin_theme_pack(&plugin_id)
        {
            return looks(Some(&pack));
        }
        self.theme_looks()
    }

    fn role_stylesheet_for_path(&self, path: &str, dark: bool) -> String {
        role_stylesheet(&self.theme_looks_for_path(path), dark, high_contrast())
    }

    /// The `<style>` a WebView page's HTML carries, so the roles are there before first paint.
    pub(crate) fn role_style_tag(&self, path: &str) -> String {
        let dark = self.page_appearance(path).is_dark();
        format!(
            "<style id=\"{ROLE_STYLE_ID}\">{}</style>",
            self.role_stylesheet_for_path(path, dark)
        )
    }

    /// Replaces a loaded page's role variables in place after an appearance or contrast change.
    pub(crate) fn role_style_script(&self, path: &str, dark: bool) -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static REVISION: AtomicU64 = AtomicU64::new(0);
        let revision = REVISION.fetch_add(1, Ordering::Relaxed) + 1;
        let css =
            serde_json::to_string(&self.role_stylesheet_for_path(path, dark)).unwrap_or_default();
        format!(
            "(function(){{var s=document.getElementById('{ROLE_STYLE_ID}');if(s&&!(s.lxRevision>={revision})){{s.lxRevision={revision};s.textContent={css};}}}})();"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_is_a_root_variable_of_the_look() {
        let looks = looks(None);
        let css = role_stylesheet(&looks, true, false);
        let canvas_dark = looks.role(Role::Canvas, true, false).hex();
        assert!(
            css.starts_with(&format!(":root{{--lx-canvas:{canvas_dark};")),
            "{css}"
        );
        assert_eq!(css.matches("--lx-accent:").count(), 1);
        assert!(!css.contains("--lx-shell"), "the host's own ground: {css}");
        assert_eq!(css.matches('{').count(), 1);
    }

    #[test]
    fn app_colours_are_root_variables_beside_the_roles() {
        let mut pack = lingxia_theme::default_pack();
        pack.colors = serde_json::from_value(serde_json::json!({
            "brand": { "light": "#2584ff", "dark": "#3d9bff", "use": "fill" }
        }))
        .unwrap();
        let css = role_stylesheet(
            &looks(Some(&serde_json::to_string(&pack).unwrap())),
            false,
            false,
        );
        assert!(css.contains("--lx-app-brand:#2584ff;"), "{css}");
        assert!(css.contains("--lx-app-on-brand:"), "{css}");
    }

    #[test]
    fn a_pack_that_does_not_parse_renders_with_the_default() {
        let default = looks(None);
        let broken = looks(Some("{"));
        assert_eq!(broken.palette(false, false), default.palette(false, false));
    }
}
