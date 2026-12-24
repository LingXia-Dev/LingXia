//! Theme roles for native chrome and WebView pages, from the same resolver View pages use.

use lingxia_theme::{GroundSteps, Rgba, Role, ThemeLooks, looks, lxapp_pack};
use std::sync::{Arc, Mutex};

type HostThemeListener = Box<dyn Fn() + Send + Sync>;

static HOST_THEME_LISTENER: Mutex<Option<HostThemeListener>> = Mutex::new(None);

/// Native product chrome reads the host's roles when it paints or its appearance changes;
/// nothing else tells it a dev session replaced the host's theme.
pub fn set_host_theme_change_listener(listener: HostThemeListener) {
    *HOST_THEME_LISTENER
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(listener);
}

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

/// A role as `#rrggbb` for native chrome: `appid`'s theme, or with an empty `appid`, and for a role
/// only a host's theme sets, the host's (`None` without a host theme). `None` for an unknown role
/// name.
pub fn theme_role_hex(appid: &str, role: &str, dark: bool) -> Option<String> {
    let role = Role::from_name(role)?;
    let color = if appid.is_empty() || role.host_only() {
        host_role(role, dark)?
    } else {
        app_role(appid, role, dark)
    };
    Some(color.hex())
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

/// Dev sessions: a saved theme (JSON, completed and checked by the CLI) replaces `appid`'s own
/// theme, or with `None` the host's, in every open page and its chrome without a rebuild.
/// Returns how many pages took it. The lxapp's bundle must already carry the new `theme.json`,
/// so pages opened later read it too.
pub fn apply_dev_theme(appid: Option<&str>, pack: &str) -> usize {
    use std::sync::atomic::{AtomicU64, Ordering};
    // Past every seeded pack (revision 0), and rising so a View drops an older push.
    static REVISION: AtomicU64 = AtomicU64::new(0);
    let revision = REVISION.fetch_add(1, Ordering::AcqRel) + 1;
    let own = appid.map(|_| lxapp_pack(pack.to_owned()));
    let pack = own.as_deref().unwrap_or(pack);
    let apps: Vec<Arc<super::LxApp>> = match appid {
        Some(appid) => super::try_get(appid).into_iter().collect(),
        None => {
            lingxia_host_config::set_dev_host_theme_pack(pack.to_owned());
            if let Some(listener) = HOST_THEME_LISTENER
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
            {
                listener();
            }
            super::get_lxapps_manager()
                .map(|manager| {
                    manager
                        .lxapps
                        .iter()
                        .map(|entry| entry.value().clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
                .into_iter()
                // An lxapp's own theme is completed from the default, never from the host's.
                .filter(|app: &Arc<super::LxApp>| app.read_theme_pack().is_none())
                .collect()
        }
    };
    let mut pages = 0;
    for app in apps {
        {
            let mut state = app.state.lock().unwrap();
            if appid.is_some() {
                state.dev_theme_pack = Some(pack.to_owned());
            }
            state.theme_looks = None;
        }
        app.sync_host_ui();
        for page in app.live_page_instances() {
            // A plugin page that bundles its own theme keeps its isolated palette.
            if page
                .plugin_id()
                .is_some_and(|id| app.read_own_plugin_theme_pack(&id).is_some())
            {
                continue;
            }
            page.push_theme(pack, revision);
            pages += 1;
        }
    }
    pages
}

/// The id of the `<style>` element holding [`role_stylesheet`].
const ROLE_STYLE_ID: &str = "lx-roles";

impl super::LxApp {
    /// The looks of the theme this lxapp renders with.
    pub fn theme_looks(&self) -> Arc<ThemeLooks> {
        if let Some(looks) = self.state.lock().unwrap().theme_looks.clone() {
            return looks;
        }
        let resolved = looks(self.theme_pack().as_deref());
        self.state.lock().unwrap().theme_looks = Some(resolved.clone());
        resolved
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
        let css =
            serde_json::to_string(&self.role_stylesheet_for_path(path, dark)).unwrap_or_default();
        format!(
            "(function(){{var s=document.getElementById('{ROLE_STYLE_ID}');if(s)s.textContent={css};}})();"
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
