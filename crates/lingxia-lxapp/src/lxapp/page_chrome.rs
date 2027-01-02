use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::navbar::NavigationBarPatch;
use super::tabbar::TabBarPatch;
use crate::{LxApp, PageInstance, debug, warn};
use lingxia_platform::traits::capabilities::HostCapabilities;
use lingxia_platform::traits::host::{ChromeApplied, ChromeReading};
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::ui::Appearance;
#[cfg(feature = "webview")]
use lingxia_webview::WebViewController;

/// Defined with the app config, where `theme.defaultAppearance` also uses it.
pub use lingxia_host_config::AppearancePreference;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResolvedAppearance {
    #[default]
    Light,
    Dark,
}

impl ResolvedAppearance {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisibilityPreference {
    #[default]
    Auto,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabBarVisibilityPreference {
    #[default]
    Auto,
    Visible,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum TabBarPresentation {
    /// The page ends above the bar, which is solid.
    #[default]
    Standard,
    /// The page runs on under the bar, which is a see-through material the host draws.
    Immersive,
}

/// A JSON patch field that distinguishes omission, explicit null, and a value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PatchField<T> {
    #[default]
    Missing,
    Null,
    Value(T),
}

/// A non-null JSON patch field that still distinguishes omission from a value.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ValuePatchField<T> {
    #[default]
    Missing,
    Value(T),
}

impl<'de, T> Deserialize<'de> for ValuePatchField<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        T::deserialize(deserializer).map(Self::Value)
    }
}

impl<'de, T> Deserialize<'de> for PatchField<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        if value.is_null() {
            return Ok(Self::Null);
        }
        T::deserialize(value)
            .map(Self::Value)
            .map_err(serde::de::Error::custom)
    }
}

/// A CSS-order RGBA color (`#RRGGBB` or `#RRGGBBAA`) parsed once by core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageChromeColor(u32);

impl PageChromeColor {
    pub const fn from_rgba(rgba: u32) -> Self {
        Self(rgba)
    }

    pub const fn rgba(self) -> u32 {
        self.0
    }

    /// Native bridge order used by Apple, Android, HarmonyOS, and Windows.
    pub const fn argb(self) -> u32 {
        self.0.rotate_right(8)
    }

    pub const fn alpha(self) -> u8 {
        self.0 as u8
    }

    pub const fn is_opaque(self) -> bool {
        self.alpha() == u8::MAX
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        let hex = value
            .strip_prefix('#')
            .ok_or_else(|| "expected #RRGGBB or #RRGGBBAA".to_string())?;
        let rgba = match hex.len() {
            6 => u32::from_str_radix(hex, 16)
                .map(|rgb| (rgb << 8) | 0xff)
                .map_err(|_| "expected hexadecimal #RRGGBB".to_string())?,
            8 => u32::from_str_radix(hex, 16)
                .map_err(|_| "expected hexadecimal #RRGGBBAA".to_string())?,
            _ => return Err("expected #RRGGBB or #RRGGBBAA".to_string()),
        };
        Ok(Self(rgba))
    }
}

impl std::fmt::Display for PageChromeColor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_opaque() {
            write!(formatter, "#{:06X}", self.0 >> 8)
        } else {
            write!(formatter, "#{:08X}", self.0)
        }
    }
}

impl Serialize for PageChromeColor {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for PageChromeColor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(serde::de::Error::custom)
    }
}

pub use lingxia_platform::traits::host::ChromeRect as PageChromeRect;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EffectivePageChromeLayout {
    pub revision: u64,
    /// Height of the runtime-owned drag strip a `chrome: 'full'` window keeps
    /// above the page. Zero everywhere else.
    pub top_inset: f64,
    pub bottom_inset: f64,
    pub capsule_rect: Option<PageChromeRect>,
    pub capsule_inline_end_inset: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_class: Option<lingxia_surface::SizeClass>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LxAppAppearanceState {
    pub preference: AppearancePreference,
    pub resolved: ResolvedAppearance,
    pub revision: u64,
}

impl Default for LxAppAppearanceState {
    fn default() -> Self {
        Self {
            preference: AppearancePreference::Auto,
            resolved: ResolvedAppearance::Light,
            revision: 0,
        }
    }
}

/// Install the page-side snapshot contract before the page's own scripts run.
pub(crate) fn bootstrap_script(
    layout: &EffectivePageChromeLayout,
    appearance: ResolvedAppearance,
) -> String {
    let layout = serde_json::to_string(layout).unwrap_or_else(|_| "{}".to_string());
    let appearance = serde_json::to_string(&appearance).unwrap_or_else(|_| "\"light\"".to_string());
    format!(
        r#"(function () {{
  function copy(value) {{
    var result = {{}};
    Object.keys(value).forEach(function (key) {{ result[key] = value[key]; }});
    return result;
  }}
  var publish = function (raw, scheme) {{
    var current = window.__lingxiaPageChromeLayout;
    if (current && raw.revision < current.revision) return;
    var rect = raw.capsuleRect == null ? null : Object.freeze(copy(raw.capsuleRect));
    var layout = copy(raw);
    layout.capsuleRect = rect;
    Object.freeze(layout);
    var root = document.documentElement;
    if (root) {{
      root.style.setProperty('--lx-page-chrome-top-inset', layout.topInset + 'px');
      root.style.setProperty('--lx-page-chrome-bottom-inset', layout.bottomInset + 'px');
      root.style.setProperty('--lx-page-chrome-capsule-inline-end-inset', layout.capsuleInlineEndInset + 'px');
      ['top', 'right', 'bottom', 'left', 'width', 'height'].forEach(function (edge) {{
        root.style.setProperty('--lx-page-chrome-capsule-' + edge, (rect ? rect[edge] : 0) + 'px');
      }});
      root.style.colorScheme = scheme;
      root.setAttribute('data-theme', scheme);
      if (layout.sizeClass === 'compact' || layout.sizeClass === 'regular') {{
        root.setAttribute('data-size-class', layout.sizeClass);
        root.style.setProperty('--lx-size-class', layout.sizeClass);
      }}
    }}
    window.__lingxiaPageChromeLayout = layout;
    window.dispatchEvent(new CustomEvent('lxpagechromechange', {{ detail: layout }}));
  }};
  if (!window.__lingxiaApplyPageChrome) {{
    Object.defineProperty(window, 'lxPageChrome', {{
      configurable: false,
      enumerable: true,
      value: Object.freeze({{
        get layout() {{ return window.__lingxiaPageChromeLayout; }}
      }})
    }});
    Object.defineProperty(window, '__lingxiaApplyPageChrome', {{
      configurable: false,
      enumerable: false,
      value: publish
    }});
  }}
  window.__lingxiaApplyPageChrome({layout}, {appearance});
}})();"#
    )
}

fn publication_script(
    layout: &EffectivePageChromeLayout,
    appearance: ResolvedAppearance,
) -> String {
    let layout = serde_json::to_string(layout).unwrap_or_else(|_| "{}".to_string());
    format!(
        "var f = window.__lingxiaApplyPageChrome; if (f) f({layout}, {});",
        serde_json::to_string(&appearance).unwrap_or_else(|_| "\"light\"".to_string())
    )
}

impl LxApp {
    pub fn appearance_state(&self) -> LxAppAppearanceState {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .appearance
    }

    /// The appearance `page` renders in: its pin, else this lxapp's.
    pub fn appearance_of(&self, page: &PageInstance) -> ResolvedAppearance {
        page.appearance_pin()
            .unwrap_or_else(|| self.appearance_state().resolved)
    }

    /// The appearance the page at `path` renders in. Every instance of a path shares its
    /// page.json, so any live one (surface-isolated included) answers for the pin.
    pub fn page_appearance(&self, path: &str) -> ResolvedAppearance {
        let bare = path.split(['?', '#']).next().unwrap_or(path);
        let resolved = self.find_page_path(bare);
        self.live_page_instances()
            .into_iter()
            .find(|page| {
                let own = page.path();
                own == path || own == bare || resolved.as_deref() == Some(own.as_str())
            })
            .and_then(|page| page.appearance_pin())
            .unwrap_or_else(|| self.appearance_state().resolved)
    }

    pub(crate) fn next_page_chrome_revision(&self) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.page_chrome_revision = state.page_chrome_revision.saturating_add(1);
        state.page_chrome_revision
    }

    pub(crate) fn publish_page_chrome(
        &self,
        page: &PageInstance,
        revision: u64,
    ) -> Result<(), lingxia_error::Error> {
        let appearance = self.appearance_of(page);
        let instance_id = page.instance_id_string();
        let layout = {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if state.page_chrome_revision != revision {
                return Ok(());
            }
            let layout = state.page_chrome_layouts.entry(instance_id).or_default();
            layout.revision = revision;
            layout.clone()
        };
        #[cfg(not(feature = "webview"))]
        let _ = (page, layout, appearance);
        #[cfg(feature = "webview")]
        if let Some(webview) = page.webview() {
            webview
                .exec_js(&publication_script(&layout, appearance))
                .map_err(lingxia_error::Error::from)?;
            // The role variables follow the scheme this publication stamps.
            let _ = webview.exec_js(&self.role_style_script(&page.path(), appearance.is_dark()));
        }
        Ok(())
    }

    pub(crate) async fn publish_realized_page_chrome(
        &self,
        page: &PageInstance,
        revision: u64,
    ) -> Result<(), lingxia_error::Error> {
        let capsule_rect = if self.get_navbar_state(&page.path()).native_bar_hidden() {
            match self
                .platform
                .measure_page_chrome_capsule(self.appid.clone())
                .await?
            {
                ChromeReading::Measured(rect) => rect,
                // The first presenter publishes once it mounts.
                ChromeReading::Deferred => return Ok(()),
            }
        } else {
            None
        };
        let top_inset = self.full_chrome_drag_strip_inset(page);
        let has_immersive_tabbar = self.get_tabbar().is_some_and(|tabbar| {
            tabbar.presentation == TabBarPresentation::Immersive
                && tabbar.is_visible_on(&page.path())
        });
        // Desktop has no mobile overlay bar, so immersive content needs no inset there.
        let immersive_tabbar_inset = || {
            self.platform
                .capabilities()
                .handheld
                .map_or(0.0, |h| h.immersive_tabbar_inset)
        };
        let bottom_inset = if has_immersive_tabbar {
            match self
                .platform
                .measure_page_chrome_tabbar_inset(self.appid.clone())
                .await
            {
                Ok(ChromeReading::Measured(Some(measured)))
                    if measured.is_finite() && measured >= 0.0 =>
                {
                    measured
                }
                Ok(ChromeReading::Deferred) => return Ok(()),
                Ok(ChromeReading::Measured(_)) | Err(_) => immersive_tabbar_inset(),
            }
        } else {
            0.0
        };
        let capsule_inline_end_inset = capsule_rect
            .map(|rect| rect.width + capsule_trailing_inset())
            .unwrap_or(0.0);
        let size_class = Some(
            crate::lxapp::surface::window_controller(
                crate::lxapp::surface::PRIMARY_WINDOW,
                &self.platform,
            )
            .size_class(),
        );
        {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if state.page_chrome_revision != revision {
                return Ok(());
            }
            state.page_chrome_layouts.insert(
                page.instance_id_string(),
                EffectivePageChromeLayout {
                    revision,
                    top_inset,
                    bottom_inset,
                    capsule_rect,
                    capsule_inline_end_inset,
                    size_class,
                },
            );
        }
        page.push_view_environment(crate::page::PageViewEnvironment::PageChrome {
            capsule: capsule_rect.map(|rect| [rect.left, rect.top, rect.width, rect.height]),
            revision,
        });
        self.publish_page_chrome(page, revision)
    }

    /// Persist chrome in rust, then ask native to paint.
    ///
    /// Paint may run before a presenter exists. That is not a failure: the
    /// patch stands in rust and the first presenter reads it, so the caller is
    /// told it succeeded. Every other native error means a mounted presenter
    /// refused the revision — surface it, or `lx.app.tabBar.update()` resolves
    /// while native still paints the old chrome.
    async fn apply_page_chrome_commit(
        &self,
        page: &PageInstance,
        revision: u64,
    ) -> Result<(), lingxia_error::Error> {
        if self
            .platform
            .apply_page_chrome_revision(self.appid.clone(), revision)
            .await?
            == ChromeApplied::Deferred
        {
            debug!("page chrome paint deferred until a presenter mounts")
                .with_appid(self.appid.clone());
            return Ok(());
        }
        self.publish_realized_page_chrome(page, revision).await
    }

    fn current_page_for_chrome(&self) -> Result<PageInstance, lingxia_error::Error> {
        self.current_page().map_err(|error| {
            if error.is(lingxia_error::code::INTERNAL) {
                lingxia_error::Error::not_found("active page")
            } else {
                error
            }
        })
    }

    pub async fn commit_navigation_bar(
        &self,
        page: PageInstance,
        patch: NavigationBarPatch,
    ) -> Result<(), lingxia_error::Error> {
        let _guard = self.page_chrome_mutation_lock.lock().await;
        let changed = page
            .get_navbar_state_mut(|state| patch.apply_transactionally(state))
            .ok_or_else(|| lingxia_error::Error::not_found("active page"))?
            .map_err(lingxia_error::Error::invalid_arg)?;
        if !changed {
            return Ok(());
        }
        let revision = self.next_page_chrome_revision();
        self.apply_page_chrome_commit(&page, revision).await
    }

    pub async fn commit_tabbar(&self, patch: TabBarPatch) -> Result<(), lingxia_error::Error> {
        let _guard = self.page_chrome_mutation_lock.lock().await;
        let changed = self
            .with_tabbar_mut(|tabbar| {
                tabbar.apply_patch_transactionally(&patch, |value, path| {
                    let resolved = self
                        .resolve_accessible_path(value)
                        // Keep the reason: a network URL, a missing file and a
                        // traversal attempt each fail differently.
                        .map_err(|error| format!("{path}: {}", error.message()))?;
                    // The native image view only fails later, out of the caller's reach.
                    if !resolved.is_file() {
                        return Err(format!("{path}: no file at '{value}'"));
                    }
                    Ok(resolved.to_string_lossy().into_owned())
                })
            })
            .ok_or_else(|| lingxia_error::Error::not_found("declared tabbar"))?
            .map_err(lingxia_error::Error::invalid_arg)?;
        if !changed {
            return Ok(());
        }
        let revision = self.next_page_chrome_revision();
        // The tab bar is the app's: with no page yet (an `onLaunch` update, a relaunch) it is
        // kept, and the first page to mount paints it.
        let Ok(page) = self.current_page_for_chrome() else {
            return Ok(());
        };
        self.apply_page_chrome_commit(&page, revision).await
    }

    /// Re-resolve Auto against the product's current scheme and apply it to
    /// native chrome. A cached lxapp that was last shown under a previous
    /// product scheme must not reopen with that stale palette — including
    /// when it currently has no page (closed, delayed-destroy).
    ///
    /// Returns the new resolution when it changed.
    pub(crate) fn adopt_host_appearance(&self) -> Option<(ResolvedAppearance, u64)> {
        let original = self.appearance_state();
        let resolved = resolve_appearance(original.preference);
        if original.resolved == resolved {
            return None;
        }
        let revision = self.next_page_chrome_revision();
        {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            state.appearance = LxAppAppearanceState {
                preference: original.preference,
                resolved,
                revision,
            };
        }
        if let Err(error) = self
            .platform
            .apply_lxapp_appearance(&self.appid, resolved.is_dark())
        {
            {
                let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
                restore_appearance_state(&mut state.appearance, original);
            }
            warn!("Failed to apply appearance: {error}").with_appid(self.appid.clone());
            return None;
        }
        debug!("appearance {}: applied to the host", resolved.as_str())
            .with_appid(self.appid.clone());
        crate::appservice::event_bus::publish_app_event(
            &self.appid,
            crate::APPEARANCE_CHANGE_EVENT,
            Some(format!(
                "{{\"revision\":{revision},\"resolved\":\"{}\"}}",
                resolved.as_str()
            )),
        );
        Some((resolved, revision))
    }

    /// [`Self::adopt_host_appearance`] for an open: close took the scheme off
    /// the host, so an unchanged one is handed back too, or the host's chrome
    /// would paint in its own default while the page follows the window.
    pub(crate) fn restore_host_appearance(&self) {
        if self.adopt_host_appearance().is_some() {
            return;
        }
        let resolved = self.appearance_state().resolved;
        if let Err(error) = self
            .platform
            .apply_lxapp_appearance(&self.appid, resolved.is_dark())
        {
            warn!("Failed to apply appearance: {error}").with_appid(self.appid.clone());
        }
    }

    /// Re-resolve this lxapp's scheme against the product's current one and
    /// apply it. An lxapp that pinned a scheme in its manifest keeps it; the
    /// rest follow. There is no lxapp-scoped preference to write.
    ///
    /// Native apply does not need a live page. Page-chrome paint is
    /// best-effort when one exists.
    pub async fn refresh_appearance(&self) -> Result<(), lingxia_error::Error> {
        let _guard = self.page_chrome_mutation_lock.lock().await;
        let Some((_, revision)) = self.adopt_host_appearance() else {
            return Ok(());
        };
        let current = self.current_page_for_chrome().ok();
        if let Some(page) = &current
            && let Err(error) = self.apply_page_chrome_commit(page, revision).await
        {
            warn!("Failed to repaint chrome for appearance: {error}")
                .with_appid(self.appid.clone());
        }
        // An app with no current page still has live documents: the built-in
        // browser app's pages are bound to tabs, not to a navigation stack.
        self.publish_appearance_to_background_pages(current.as_ref(), revision);
        Ok(())
    }

    /// Stamp the live scheme onto a page about to be (re)shown: a cached
    /// document may hold the palette from before an appearance change, and
    /// it must not enter the transition stale.
    pub fn republish_page_scheme(&self, page: &PageInstance) {
        let revision = self
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .page_chrome_revision;
        let _ = self.publish_page_chrome(page, revision);
    }

    /// The commit publishes the realized layout to the current page only;
    /// every other live page still carries the scheme in its own document
    /// (colorScheme/data-theme), so re-stamp them or platforms that cannot
    /// flip prefers-color-scheme in place (Android) keep stale palettes.
    fn publish_appearance_to_background_pages(
        &self,
        current: Option<&PageInstance>,
        revision: u64,
    ) {
        let current_id = current.map(PageInstance::instance_id_string);
        let others: Vec<PageInstance> = {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            let pages_by_id = state
                .pages_by_id
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            pages_by_id
                .values()
                .filter(|page| current_id.as_deref() != Some(page.instance_id_string().as_str()))
                .cloned()
                .collect()
        };
        for page in others {
            let _ = self.publish_page_chrome(&page, revision);
        }
    }
}

#[cfg(test)]
const fn rollback_revision(current: u64, failed: u64) -> u64 {
    if current == failed {
        failed.saturating_sub(1)
    } else {
        current
    }
}

fn restore_appearance_state(current: &mut LxAppAppearanceState, original: LxAppAppearanceState) {
    *current = original;
}

/// An lxapp that pinned a scheme in its manifest renders in it; every other
/// lxapp renders in the product's.
pub(crate) fn resolve_appearance(preference: AppearancePreference) -> ResolvedAppearance {
    match preference {
        AppearancePreference::Light => ResolvedAppearance::Light,
        AppearancePreference::Dark => ResolvedAppearance::Dark,
        AppearancePreference::Auto => {
            if super::host_appearance::host_appearance_dark() {
                ResolvedAppearance::Dark
            } else {
                ResolvedAppearance::Light
            }
        }
    }
}

const fn capsule_trailing_inset() -> f64 {
    // Applied only when a capsule was actually measured, and a measured capsule
    // means phone-chrome metrics — including on macOS, where the Runner's
    // simulated phone draws the same 12pt-trailing pill as iOS.
    12.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_tab_bar_update_before_any_page_is_current_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let platform = std::sync::Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let app = LxApp::_new(
            format!("app.lingxia.tabbar-launch.{}", uuid::Uuid::new_v4()),
            platform,
            crate::appservice::LxAppWorkers::init(1).unwrap(),
            crate::lxapp::Channel::Release,
            crate::lxapp::AppSessionClass::StandardApp,
        );
        let config = crate::lxapp::LxAppConfig::from_value(serde_json::json!({
            "version": "1.0.0",
            "logic": false,
            "pages": [
                { "name": "home", "path": "pages/home/index" },
                { "name": "me", "path": "pages/me/index" }
            ],
            "tabBar": { "items": [{ "page": "home" }, { "page": "me" }] }
        }))
        .unwrap();
        app.state.lock().unwrap().tabbar = config.tabBar.clone();
        *app.config.lock().unwrap() = config;
        let app = std::sync::Arc::new(app);
        app.bind_arc();
        assert!(app.current_page().is_err());

        let patch = serde_json::from_value(serde_json::json!({
            "items": { "me": { "label": "Yo" } }
        }))
        .unwrap();
        app.commit_tabbar(patch).await.unwrap();
        assert_eq!(
            app.get_tabbar().unwrap().items[1].text.as_deref(),
            Some("Yo")
        );
    }

    #[test]
    fn a_manifest_pin_ignores_the_product_scheme() {
        assert_eq!(
            resolve_appearance(AppearancePreference::Dark),
            ResolvedAppearance::Dark
        );
        assert_eq!(
            resolve_appearance(AppearancePreference::Light),
            ResolvedAppearance::Light
        );
    }

    fn set_roles(colors: &mut lingxia_theme::Colors, roles: &[(&str, u32)]) {
        for &(role, rgb) in roles {
            let [_, r, g, b] = rgb.to_be_bytes();
            colors.insert(role.into(), lingxia_theme::Rgba([r, g, b, 0xff]));
        }
    }

    /// An lxapp whose `pages/game` pins dark and whose `pages/home` follows, with its own pack.
    fn pinned_app(root: &std::path::Path) -> crate::lxapp::TestApp {
        let mut pack = lingxia_theme::default_pack();
        // Each surface comes with the roles that keep its pairs passing: a failing pack renders as the default.
        set_roles(
            &mut pack.appearance.light,
            &[
                ("surface", 0xeef3f8),
                ("line", 0xd9dee9),
                ("text-faint", 0x838b9b),
            ],
        );
        set_roles(
            &mut pack.appearance.dark,
            &[("surface", 0x1b2433), ("text", 0xedf0f7)],
        );
        std::fs::create_dir_all(root.join("pages")).unwrap();
        std::fs::write(
            root.join("theme.json"),
            serde_json::to_string(&pack).unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.join("pages/game.json"),
            r#"{"navigationBar":"none","appearance":"dark"}"#,
        )
        .unwrap();
        std::fs::write(root.join("pages/home.json"), "{}").unwrap();
        let appid = format!("app.lingxia.page-appearance.{}", uuid::Uuid::new_v4());
        std::fs::write(
            root.join("lxapp.json"),
            serde_json::json!({
                "appId": appid,
                "minRuntime": crate::SDK_RUNTIME_VERSION,
                "version": "1.0.0",
                "logic": false,
                "pages": [
                    {"name": "game", "path": "pages/game"},
                    {"name": "home", "path": "pages/home"}
                ]
            })
            .to_string(),
        )
        .unwrap();
        crate::lxapp::register_dev_bundle_source(appid.clone(), root);
        let platform = std::sync::Arc::new(
            lingxia_platform::Platform::new(
                root.join("data").display().to_string(),
                root.join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let app = LxApp::new_with_session_class_for_test(
            appid,
            platform,
            crate::appservice::LxAppWorkers::init(1).unwrap(),
            crate::lxapp::AppSessionClass::StandardApp,
        )
        .unwrap();
        let app = std::sync::Arc::new(app);
        app.bind_arc();
        crate::lxapp::TestApp(app)
    }

    fn set_lxapp_appearance(app: &LxApp, resolved: ResolvedAppearance) {
        app.state.lock().unwrap().appearance.resolved = resolved;
    }

    #[test]
    fn a_pinned_page_keeps_its_look_and_its_chrome_agrees_with_it() {
        use super::super::navbar::{ResolvedCapsuleStyle, chrome_color};
        use lingxia_theme::Role;

        let root = tempfile::tempdir().unwrap();
        let _host = crate::headless_views();
        let app = pinned_app(root.path());
        let game = app.get_or_create_page("pages/game");
        let home = app.get_or_create_page("pages/home");
        assert_eq!(game.appearance_pin(), Some(ResolvedAppearance::Dark));
        assert_eq!(home.appearance_pin(), None);

        let looks = app.theme_looks();
        let high_contrast = super::super::theme::high_contrast();
        for lxapp in [ResolvedAppearance::Light, ResolvedAppearance::Dark] {
            set_lxapp_appearance(&app, lxapp);
            for (page, path, expected) in [
                (&game, "pages/game", ResolvedAppearance::Dark),
                (&home, "pages/home", lxapp),
            ] {
                let dark = expected.is_dark();
                assert_eq!(
                    app.page_appearance(path),
                    expected,
                    "{path} under {lxapp:?}"
                );
                assert_eq!(app.appearance_of(page), expected, "{path} under {lxapp:?}");
                assert_eq!(
                    page.theme_role(Role::Canvas),
                    looks.role(Role::Canvas, dark, high_contrast),
                    "{path}: the floor under it, too"
                );
                assert_eq!(
                    app.floor_of(&page.instance_id_string()),
                    Some(page.theme_role(Role::Canvas)),
                    "{path}: and what its host lays there"
                );
                assert_eq!(
                    app.pin_of(&page.instance_id_string()).unwrap_or(lxapp),
                    expected,
                    "{path}: and the scheme its host gives its document"
                );
                let bar = app.resolved_navigation_bar_style(path);
                let capsule = app.resolved_capsule_style(path);
                assert_eq!(
                    capsule,
                    ResolvedCapsuleStyle::from_palette(&looks, dark, high_contrast),
                    "{path}: the capsule takes the lxapp's pack in the page's look"
                );
                assert_eq!(
                    bar.background_color,
                    chrome_color(looks.role(Role::Surface, dark, high_contrast))
                );
                assert_eq!(
                    (capsule.background_color, capsule.foreground_color),
                    (bar.background_color, bar.foreground_color),
                    "{path}: capsule and bar are one surface"
                );
                assert!(
                    app.role_style_tag(path).contains(&format!(
                        "--lx-canvas:{};",
                        looks.role(Role::Canvas, dark, high_contrast).hex()
                    )),
                    "{path}: a WebView page's roles follow the same look"
                );
            }
        }
        // The pack's own surface, not the default's: the capsule no longer takes the host's.
        assert_eq!(
            app.resolved_capsule_style("pages/game").background_color,
            chrome_color(lingxia_theme::Rgba([0x1b, 0x24, 0x33, 0xff]))
        );
    }

    #[test]
    fn color_parses_css_order_alpha() {
        let opaque = PageChromeColor::parse("#A1B2C3").unwrap();
        assert_eq!(opaque.rgba(), 0xA1B2C3FF);
        assert!(opaque.is_opaque());
        assert_eq!(opaque.to_string(), "#A1B2C3");

        let translucent = PageChromeColor::parse("#A1B2C380").unwrap();
        assert_eq!(translucent.rgba(), 0xA1B2C380);
        assert_eq!(translucent.alpha(), 0x80);
        assert_eq!(translucent.to_string(), "#A1B2C380");
    }

    #[test]
    fn appearance_rejects_host_global_system_spelling() {
        assert_eq!("auto".parse(), Ok(AppearancePreference::Auto));
        assert!("system".parse::<AppearancePreference>().is_err());
        assert!("DARK".parse::<AppearancePreference>().is_err());
        assert!(" dark ".parse::<AppearancePreference>().is_err());
    }

    /// Every script the runtime pushes into a page WebView must run there.
    #[test]
    fn view_scripts_run_in_a_page() {
        let mode = "runtime";
        use std::io::Write;
        use std::process::{Command, Stdio};

        let initial = EffectivePageChromeLayout {
            revision: 4,
            top_inset: 12.0,
            bottom_inset: 64.0,
            capsule_rect: Some(PageChromeRect {
                width: 80.0,
                ..Default::default()
            }),
            capsule_inline_end_inset: 92.0,
            size_class: Some(lingxia_surface::SizeClass::Compact),
        };
        let updated = EffectivePageChromeLayout {
            revision: 5,
            top_inset: 24.0,
            capsule_rect: None,
            ..initial.clone()
        };
        let input = serde_json::json!({
            "initial": initial,
            "updated": updated,
            "bootstrap": bootstrap_script(&initial, ResolvedAppearance::Dark),
            "publication": publication_script(&updated, ResolvedAppearance::Light),
            "stale": publication_script(&initial, ResolvedAppearance::Dark),
            "pushes": {
                "displayLanguage": super::super::display_language::view_display_language_script(
                    7,
                    &super::super::display_language::LanguageTag::parse("zh-CN").unwrap(),
                ),
                "surfaceContext": super::super::surface::view_surface_context_script_for(
                    r#"{"sizeClass":"regular"}"#,
                    3,
                ),
                "leaveRequest": crate::page::leave_request_script(crate::page::LeaveReason::Back, false),
            },
        });
        let spawned = Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/page-chrome-compat.cjs"
            ))
            .arg(mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            // CI always has Node; a bare local checkout may not.
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    && std::env::var_os("CI").is_none() =>
            {
                eprintln!("skipping View {mode} check: node is not on PATH");
                return;
            }
            Err(error) => panic!("View compatibility tests require Node.js: {error}"),
        };
        // A write error means node exited early; its stderr below says why.
        let _ = child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes());
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "View {mode} check failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn rollback_republishes_the_restored_current_revision() {
        assert_eq!(rollback_revision(5, 5), 4);
        assert_eq!(rollback_revision(6, 5), 6);
        assert_eq!(rollback_revision(0, 0), 0);
    }

    #[test]
    fn appearance_rollback_restores_preference_resolution_and_revision() {
        let original = LxAppAppearanceState {
            preference: AppearancePreference::Auto,
            resolved: ResolvedAppearance::Light,
            revision: 4,
        };
        let mut current = LxAppAppearanceState {
            preference: AppearancePreference::Dark,
            resolved: ResolvedAppearance::Dark,
            revision: 5,
        };

        restore_appearance_state(&mut current, original);

        assert_eq!(current, original);
        assert_eq!(rollback_revision(5, 5), current.revision);
    }

    #[test]
    fn a_plugin_page_keeps_its_own_theme_in_chrome_and_webview_roles() {
        use super::super::navbar::chrome_color;
        use lingxia_theme::Role;

        let root = tempfile::tempdir().unwrap();
        let _host = crate::headless_views();

        let mut host_pack = lingxia_theme::default_pack();
        set_roles(
            &mut host_pack.appearance.light,
            &[
                ("surface", 0xf1f2f3),
                ("line", 0xd9dee9),
                ("text-faint", 0x838b9b),
            ],
        );
        let mut plugin_pack = lingxia_theme::default_pack();
        set_roles(
            &mut plugin_pack.appearance.light,
            &[
                ("surface", 0xe1e8f5),
                ("line", 0xcfd4df),
                ("text", 0x151e30),
                ("text-faint", 0x7d8595),
                ("line-strong", 0x7c8493),
            ],
        );

        let plugin_id = format!("plugin.theme.{}", uuid::Uuid::new_v4());
        let plugin_dir = root.path().join(".dev-plugins").join(&plugin_id);
        std::fs::create_dir_all(plugin_dir.join("pages")).unwrap();
        std::fs::write(
            plugin_dir.join("lxplugin.json"),
            serde_json::json!({
                "lxPluginId": plugin_id,
                "minRuntime": crate::SDK_RUNTIME_VERSION,
                "version": "1.0.0",
                "logic": false,
                "pages": [{"name": "entry", "path": "pages/entry"}]
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            plugin_dir.join("theme.json"),
            serde_json::to_string(&plugin_pack).unwrap(),
        )
        .unwrap();
        std::fs::write(plugin_dir.join("pages/entry.json"), "{}").unwrap();

        std::fs::create_dir_all(root.path().join("pages")).unwrap();
        std::fs::write(
            root.path().join("theme.json"),
            serde_json::to_string(&host_pack).unwrap(),
        )
        .unwrap();
        std::fs::write(root.path().join("pages/home.json"), "{}").unwrap();

        let appid = format!("app.lingxia.plugin-theme.{}", uuid::Uuid::new_v4());
        std::fs::write(
            root.path().join("lxapp.json"),
            serde_json::json!({
                "appId": appid,
                "minRuntime": crate::SDK_RUNTIME_VERSION,
                "version": "1.0.0",
                "logic": false,
                "pages": [{"name": "home", "path": "pages/home"}],
                "plugins": {
                    "ext": {"lxPluginId": plugin_id, "version": "^1.0.0"}
                }
            })
            .to_string(),
        )
        .unwrap();
        crate::lxapp::register_dev_bundle_source(appid.clone(), root.path());
        let platform = std::sync::Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let app = LxApp::new_with_session_class_for_test(
            appid,
            platform,
            crate::appservice::LxAppWorkers::init(1).unwrap(),
            crate::lxapp::AppSessionClass::StandardApp,
        )
        .unwrap();
        let app = std::sync::Arc::new(app);
        app.bind_arc();
        let app = crate::lxapp::TestApp(app);

        let plugin_path = crate::plugin::build_plugin_page_path(&plugin_id, "pages/entry");
        // The host asks for the page it shows, whichever page is on top.
        let entry = app.get_or_create_page(&plugin_path).instance_id_string();
        let dark = app.appearance_state().resolved.is_dark();
        let own = app.theme_looks_for_path(&plugin_path);
        let contrast = super::super::theme::high_contrast();
        for role in [Role::Text, Role::LineStrong] {
            let its = own.role(role, dark, contrast);
            assert_eq!(app.role_of(&entry, role.name()), Some(its));
        }
        let host_surface = app.theme_looks().role(Role::Surface, false, false);
        let plugin_surface =
            app.theme_looks_for_path(&plugin_path)
                .role(Role::Surface, false, false);
        assert_eq!(host_surface, lingxia_theme::Rgba([0xf1, 0xf2, 0xf3, 0xff]));
        assert_eq!(
            plugin_surface,
            lingxia_theme::Rgba([0xe1, 0xe8, 0xf5, 0xff])
        );

        assert_eq!(
            app.resolved_navigation_bar_style(&plugin_path)
                .background_color,
            chrome_color(plugin_surface)
        );
        assert_eq!(
            app.resolved_capsule_style(&plugin_path).background_color,
            chrome_color(plugin_surface)
        );
        assert!(
            app.role_style_tag(&plugin_path)
                .contains(&format!("--lx-surface:{};", plugin_surface.hex()))
        );
    }
}
