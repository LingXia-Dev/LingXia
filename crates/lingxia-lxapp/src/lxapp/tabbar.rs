use super::host_class::{HostClass, host_class, is_pad};
use super::localized_text::LocalizedText;
use super::page_chrome::{
    PageChromeColor, PatchField, TabBarPresentation, TabBarVisibilityPreference, ValuePatchField,
};
use crate::LxApp;
use lingxia_theme::{Role, ThemeLooks};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// One tab's changes in `lx.app.tabBar.update`, as the author writes them.
#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TabBarItemPatch {
    #[serde(default)]
    pub label: PatchField<String>,
    #[serde(default)]
    pub icon: PatchField<String>,
    #[serde(default)]
    pub badge: PatchField<TabBadge>,
}

/// A badge's text, or `true` for a dot without text.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum TabBadge {
    Dot(bool),
    Text(String),
}

/// `lx.app.tabBar.update`'s patch; `items` is keyed by the tab's page name.
#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TabBarPatch {
    #[serde(default)]
    pub visibility: ValuePatchField<TabBarVisibilityPreference>,
    #[serde(default)]
    pub items: ValuePatchField<BTreeMap<String, TabBarItemPatch>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedTabBarStyle {
    pub foreground_color: PageChromeColor,
    pub selected_foreground_color: PageChromeColor,
    pub background_color: Option<PageChromeColor>,
    pub divider_color: Option<PageChromeColor>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TabBarItem {
    /// Configured page name from `pages[]`. The join key with the catalog;
    /// same token `lx.nav.go({ tab })` takes.
    pub page: String,
    /// Resolved `pages[].path`. Empty until [`TabBar::validate`]; matching
    /// treats an empty path as no page.
    #[serde(skip, default)]
    pub page_path: String,
    /// The label as declared: a string, or a catalogue key. Readers use
    /// [`Self::text`], which is this resolved for the current language.
    #[serde(rename = "label", default, skip_serializing_if = "Option::is_none")]
    pub declared_text: Option<LocalizedText>,
    /// The label to draw: a runtime override (`lx.app.tabBar.update`) if one is
    /// set, otherwise [`Self::declared_text`] for the effective display
    /// language. Kept as a plain string so every host reads it unchanged.
    #[serde(skip)]
    pub text: Option<String>,
    /// One icon per item, drawn as a template: the host tints it for both
    /// states and marks the active tab with its own indicator, so an item
    /// never ships a second piece of artwork.
    #[serde(rename = "icon", default)]
    pub icon_path: Option<String>,
    /// Hosts this item appears on. Omitted means every host. A destination
    /// bound to a device — a camera scan, say — declares `["mobile"]` rather
    /// than shipping a tab that cannot do anything on a desktop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_on: Option<Vec<HostClass>>,

    #[serde(skip)]
    text_override: Option<String>,
    #[serde(skip)]
    manifest_icon_path: Option<String>,
    #[serde(skip)]
    pub badge: Option<String>,
    #[serde(skip)]
    pub has_red_dot: bool,
}

impl TabBarItem {
    fn initialize_runtime(&mut self, resolve: &dyn Fn(&str) -> String) {
        self.icon_path = Some(
            self.icon_path
                .as_deref()
                .filter(|path| !path.trim().is_empty())
                .map(resolve)
                .unwrap_or_default(),
        );
        self.text_override = None;
        self.localize();
        self.manifest_icon_path = self.icon_path.clone();
        self.badge = None;
        self.has_red_dot = false;
    }

    /// Whether this item belongs on `class`. Declaration order is unaffected:
    /// a hidden item keeps its index so badges and `switchTab` stay stable.
    pub fn shows_on(&self, class: HostClass) -> bool {
        self.show_on
            .as_ref()
            .is_none_or(|hosts| hosts.contains(&class))
    }

    /// Whether this item belongs on the host actually running.
    pub fn is_visible_here(&self) -> bool {
        self.shows_on(host_class())
    }

    fn set_text_override(&mut self, value: Option<String>) {
        self.text_override = value;
        self.localize();
    }

    /// Re-resolve [`Self::text`] for the effective display language. An
    /// override wins; clearing it falls back to the declaration.
    fn localize(&mut self) {
        self.localize_for(&super::display_language_preferences());
    }

    fn localize_for<S: AsRef<str>>(&mut self, preferred: &[S]) {
        self.text = self.text_override.clone().or_else(|| {
            self.declared_text
                .as_ref()
                .map(|text| text.resolve(preferred).to_string())
        });
    }

    fn set_icon_override(&mut self, value: Option<String>) {
        self.icon_path = value.or_else(|| self.manifest_icon_path.clone());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TabBar {
    #[serde(default)]
    pub presentation: TabBarPresentation,
    pub items: Vec<TabBarItem>,

    #[serde(skip)]
    pub visibility: TabBarVisibilityPreference,
    #[serde(skip)]
    pub selected_index: i32,
}

impl TabBar {
    pub const MIN_ITEMS: usize = 2;
    pub const MAX_ITEMS: usize = 10;
    /// Slots a compact (phone) tab strip renders. Beyond this the last slot
    /// becomes an overflow affordance instead of a tab.
    pub const COMPACT_SLOTS: usize = 5;
    /// Slots a pad tab strip renders. Equal to the declaration cap, so a pad
    /// never folds under the current maximum.
    pub const PAD_SLOTS: usize = Self::MAX_ITEMS;

    fn compact_strip_slots() -> usize {
        if is_pad() {
            Self::PAD_SLOTS
        } else {
            Self::COMPACT_SLOTS
        }
    }

    pub fn validate(&mut self, pages: &[(&str, &str)]) -> Result<(), String> {
        if !(Self::MIN_ITEMS..=Self::MAX_ITEMS).contains(&self.items.len()) {
            return Err(format!(
                "tabBar.items: expected {} to {} items",
                Self::MIN_ITEMS,
                Self::MAX_ITEMS
            ));
        }
        // `showOn` can starve one host while the declaration as a whole looks
        // fine, so each host is counted on its own.
        for class in [HostClass::Mobile, HostClass::Desktop] {
            let shown = self
                .items
                .iter()
                .filter(|item| item.shows_on(class))
                .count();
            if shown < Self::MIN_ITEMS {
                return Err(format!(
                    "tabBar.items: {shown} item(s) left for {}; showOn must leave every host at least {}",
                    serde_json::to_string(&class)
                        .unwrap_or_default()
                        .trim_matches('"'),
                    Self::MIN_ITEMS
                ));
            }
        }
        for (index, item) in self.items.iter_mut().enumerate() {
            let name = item.page.trim().to_string();
            if name.is_empty() {
                return Err(format!(
                    "tabBar.items[{index}].page: expected a non-empty configured page name"
                ));
            }
            let Some(path) = pages
                .iter()
                .find_map(|(page, path)| (*page == name).then_some(*path))
            else {
                return Err(format!(
                    "tabBar.items[{index}].page: '{name}' is not a registered page name"
                ));
            };
            item.page = name;
            item.page_path = path.trim().trim_start_matches('/').to_string();
            validate_asset_path(item.icon_path.as_deref(), index, "icon")?;
        }
        Ok(())
    }

    pub fn is_valid(&self) -> bool {
        (Self::MIN_ITEMS..=Self::MAX_ITEMS).contains(&self.items.len())
    }

    /// The bar with each declared icon mapped to the file a host reads it from.
    pub(crate) fn with_icon_files(&self, resolve: &dyn Fn(&str) -> String) -> Self {
        let mut result = self.clone();
        result.visibility = TabBarVisibilityPreference::Auto;
        result.selected_index = 0;
        for item in &mut result.items {
            item.initialize_runtime(resolve);
        }
        result
    }

    /// Items this host shows, paired with their declaration index. Hidden
    /// items keep their index, so a badge or `switchTab` targets the same tab
    /// whichever host is running.
    pub fn visible_items_for(
        &self,
        class: HostClass,
    ) -> impl Iterator<Item = (usize, &TabBarItem)> {
        self.items
            .iter()
            .enumerate()
            .filter(move |(_, item)| item.shows_on(class))
    }

    /// [`Self::visible_items_for`] on the host actually running.
    pub fn visible_items(&self) -> impl Iterator<Item = (usize, &TabBarItem)> {
        self.visible_items_for(host_class())
    }

    /// First item a compact (phone) strip must move into its overflow menu, as
    /// a declaration index, or `None` when every visible item fits
    /// [`Self::COMPACT_SLOTS`]. With overflow, the last strip slot is the
    /// "more" affordance, so one visible item gives up its slot too.
    ///
    /// The live snapshot is [`Self::compact_overflow_start`]: that one also
    /// widens to [`Self::PAD_SLOTS`] on a pad. `_for` stays on the phone
    /// capacity so a test can name a host class without racing the pad flag.
    pub fn compact_overflow_start_for(&self, class: HostClass) -> Option<usize> {
        self.compact_overflow_start_with(class, Self::COMPACT_SLOTS)
    }

    /// [`Self::compact_overflow_start_for`] on the host actually running,
    /// using this process's phone-or-pad strip capacity.
    pub fn compact_overflow_start(&self) -> Option<usize> {
        self.compact_overflow_start_with(host_class(), Self::compact_strip_slots())
    }

    fn compact_overflow_start_with(&self, class: HostClass, slots: usize) -> Option<usize> {
        let visible: Vec<usize> = self.visible_items_for(class).map(|(i, _)| i).collect();
        (visible.len() > slots)
            .then(|| visible.get(slots - 1).copied())
            .flatten()
    }

    /// How many cells a compact strip fills with tabs before the "more" slot,
    /// or `-1` when everything fits. This counts *shipped* items, not declared
    /// ones: a host receives only what it shows, so this is a position in that
    /// list and needs no translation on the far side.
    pub fn compact_overflow_slot_index(&self) -> i32 {
        self.compact_overflow_slot_index_with(host_class(), Self::compact_strip_slots())
    }

    pub fn compact_overflow_slot_index_for(&self, class: HostClass) -> i32 {
        self.compact_overflow_slot_index_with(class, Self::COMPACT_SLOTS)
    }

    fn compact_overflow_slot_index_with(&self, class: HostClass, slots: usize) -> i32 {
        if self.visible_items_for(class).count() > slots {
            slots as i32 - 1
        } else {
            -1
        }
    }

    /// Tab pages worth creating up front. Warming a tab costs a page service
    /// and a WebView, which only pays off for a destination that is one tap
    /// away.
    ///
    /// Desktop shows every item in the sidebar, so only the landing / selected
    /// tab is warmed — the rest load on first pick. Compact hosts still warm
    /// the strip slots; anything folded behind "more" waits.
    pub fn preload_page_paths_for(&self, class: HostClass) -> Vec<String> {
        match class {
            HostClass::Desktop => self.landing_preload_paths(class),
            HostClass::Mobile => self.preload_page_paths_with(class, Self::COMPACT_SLOTS),
        }
    }

    /// [`Self::preload_page_paths_for`] on the host actually running, using
    /// this process's phone-or-pad strip capacity on compact hosts.
    pub fn preload_page_paths(&self) -> Vec<String> {
        match host_class() {
            HostClass::Desktop => self.landing_preload_paths(HostClass::Desktop),
            HostClass::Mobile => {
                self.preload_page_paths_with(HostClass::Mobile, Self::compact_strip_slots())
            }
        }
    }

    fn landing_preload_paths(&self, class: HostClass) -> Vec<String> {
        let selected = usize::try_from(self.selected_index).ok();
        self.visible_items_for(class)
            .find(|(index, _)| selected == Some(*index))
            .or_else(|| self.visible_items_for(class).next())
            .map(|(_, item)| item.page_path.clone())
            .into_iter()
            .collect()
    }

    fn preload_page_paths_with(&self, class: HostClass, slots: usize) -> Vec<String> {
        let fold = self.compact_overflow_start_with(class, slots);
        self.visible_items_for(class)
            .take_while(|(index, _)| fold.is_none_or(|start| *index < start))
            .map(|(_, item)| item.page_path.clone())
            .collect()
    }

    pub fn get_item(&self, index: i32) -> Option<&TabBarItem> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.items.get(index))
    }

    /// Whether the bar shows over the page at `path`, whichever page is current.
    pub fn is_visible_on(&self, path: &str) -> bool {
        match self.visibility {
            TabBarVisibilityPreference::Auto => self.is_tabbar_page(path),
            TabBarVisibilityPreference::Visible => true,
            TabBarVisibilityPreference::Hidden => false,
        }
    }

    pub fn is_desktop_group_visible(&self) -> bool {
        self.visibility != TabBarVisibilityPreference::Hidden
    }

    pub fn set_api_hidden(&mut self, hidden: bool) {
        self.visibility = if hidden {
            TabBarVisibilityPreference::Hidden
        } else {
            TabBarVisibilityPreference::Auto
        };
    }

    pub fn set_visibility(&mut self, visibility: TabBarVisibilityPreference) {
        self.visibility = visibility;
    }

    pub fn set_badge(&mut self, index: i32, text: Option<String>) -> bool {
        let Some(item) = usize::try_from(index)
            .ok()
            .and_then(|index| self.items.get_mut(index))
        else {
            return false;
        };
        item.badge = text.filter(|text| !text.is_empty());
        if item.badge.is_some() {
            item.has_red_dot = false;
        }
        true
    }

    pub fn remove_badge(&mut self, index: i32) -> bool {
        self.set_badge(index, None)
    }

    pub fn set_red_dot(&mut self, index: i32, show: bool) -> bool {
        let Some(item) = usize::try_from(index)
            .ok()
            .and_then(|index| self.items.get_mut(index))
        else {
            return false;
        };
        item.has_red_dot = show;
        if show {
            item.badge = None;
        }
        true
    }

    pub fn set_item_text(&mut self, index: i32, text: Option<String>) -> bool {
        let Some(item) = usize::try_from(index)
            .ok()
            .and_then(|index| self.items.get_mut(index))
        else {
            return false;
        };
        item.set_text_override(text);
        true
    }

    pub fn set_item_icon(&mut self, index: i32, icon_path: Option<String>) -> bool {
        let Some(item) = usize::try_from(index)
            .ok()
            .and_then(|index| self.items.get_mut(index))
        else {
            return false;
        };
        item.set_icon_override(icon_path);
        true
    }

    pub fn get_selected_index(&self) -> i32 {
        self.selected_index
    }

    pub fn set_selected_index(&mut self, index: i32) -> &mut Self {
        if index >= 0 && (index as usize) < self.items.len() {
            self.selected_index = index;
        }
        self
    }

    pub fn clear_selected_index(&mut self) -> &mut Self {
        self.selected_index = -1;
        self
    }

    pub fn find_index_by_path(&self, path: &str) -> Option<i32> {
        if path.is_empty() {
            return None;
        }
        self.items
            .iter()
            .position(|item| item.page_path == path)
            .map(|index| index as i32)
    }

    pub fn is_tabbar_page(&self, path: &str) -> bool {
        !path.is_empty() && self.items.iter().any(|item| item.page_path == path)
    }

    pub fn get_tabbar_pages(&self) -> Vec<String> {
        self.items
            .iter()
            .map(|item| item.page_path.clone())
            .collect()
    }

    /// The bar takes the roles of the theme the page renders with; an immersive bar has no fill
    /// or divider of its own.
    pub fn resolved_style(
        &self,
        looks: &ThemeLooks,
        dark: bool,
        high_contrast: bool,
    ) -> ResolvedTabBarStyle {
        let role = |role| super::navbar::chrome_color(looks.role(role, dark, high_contrast));
        let standard = self.presentation == TabBarPresentation::Standard;
        ResolvedTabBarStyle {
            foreground_color: role(Role::TextMuted),
            selected_foreground_color: role(Role::Accent),
            background_color: standard.then(|| role(Role::Surface)),
            divider_color: standard.then(|| role(Role::Line)),
        }
    }

    pub fn apply_patch<F>(&mut self, patch: &TabBarPatch, mut resolve_icon: F) -> Result<(), String>
    where
        F: FnMut(&str, &str) -> Result<String, String>,
    {
        if let ValuePatchField::Value(visibility) = patch.visibility {
            self.set_visibility(visibility);
        }
        let items = match &patch.items {
            ValuePatchField::Missing => return Ok(()),
            ValuePatchField::Value(items) => items,
        };
        for (name, item) in items {
            let path = format!("items.{name}");
            let Some(index) = self.items.iter().position(|tab| tab.page == *name) else {
                return Err(format!("{path}: not a tab"));
            };
            let index = index as i32;
            apply_string_patch(&item.label, |value| {
                self.set_item_text(index, value);
            });
            let icon =
                resolve_string_patch(&item.icon, &mut resolve_icon, &format!("{path}.icon"))?;
            apply_string_patch(&icon, |value| {
                self.set_item_icon(index, value);
            });
            match &item.badge {
                PatchField::Missing => {}
                PatchField::Null => {
                    self.set_badge(index, None);
                    self.set_red_dot(index, false);
                }
                PatchField::Value(TabBadge::Dot(true)) => {
                    self.set_red_dot(index, true);
                }
                PatchField::Value(TabBadge::Dot(false)) => {
                    return Err(format!("{path}.badge: expected a string, true, or null"));
                }
                PatchField::Value(TabBadge::Text(text)) => {
                    self.set_badge(index, Some(text.clone()));
                    if text.is_empty() {
                        self.set_red_dot(index, false);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn apply_patch_transactionally<F>(
        &mut self,
        patch: &TabBarPatch,
        resolve_icon: F,
    ) -> Result<bool, String>
    where
        F: FnMut(&str, &str) -> Result<String, String>,
    {
        let mut candidate = self.clone();
        candidate.apply_patch(patch, resolve_icon)?;
        let changed = candidate != *self;
        if changed {
            self.restore_patchable_from(&candidate);
        }
        Ok(changed)
    }

    /// Binds each label that names a catalogue key, then resolves it.
    pub(crate) fn bind_text(&mut self, mut bind: impl FnMut(&mut LocalizedText)) {
        for item in &mut self.items {
            if let Some(text) = item.declared_text.as_mut() {
                bind(text);
            }
        }
        self.localize();
    }

    /// Re-resolve every label for the effective display language, after it
    /// changed. Runtime overrides are kept.
    pub(crate) fn localize(&mut self) {
        let preferred = super::display_language_preferences();
        for item in &mut self.items {
            item.localize_for(&preferred);
        }
    }

    pub(crate) fn restore_patchable_from(&mut self, original: &Self) {
        self.visibility = original.visibility;
        for (item, original_item) in self.items.iter_mut().zip(&original.items) {
            item.text.clone_from(&original_item.text);
            item.text_override.clone_from(&original_item.text_override);
            item.icon_path.clone_from(&original_item.icon_path);
            item.badge.clone_from(&original_item.badge);
            item.has_red_dot = original_item.has_red_dot;
        }
    }
}

fn apply_string_patch(field: &PatchField<String>, mut apply: impl FnMut(Option<String>)) {
    match field {
        PatchField::Missing => {}
        PatchField::Null => apply(None),
        PatchField::Value(value) => apply(Some(value.clone())),
    }
}

fn resolve_string_patch<F>(
    field: &PatchField<String>,
    resolve: &mut F,
    path: &str,
) -> Result<PatchField<String>, String>
where
    F: FnMut(&str, &str) -> Result<String, String>,
{
    match field {
        PatchField::Value(value) => resolve(value, path).map(PatchField::Value),
        PatchField::Missing => Ok(PatchField::Missing),
        PatchField::Null => Ok(PatchField::Null),
    }
}

fn validate_asset_path(value: Option<&str>, index: usize, field: &str) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    let path = Path::new(value);
    if path.is_absolute()
        || value.contains('\\')
        || path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(format!(
            "tabBar.items[{index}].{field}: path must stay within the lxapp package"
        ));
    }
    Ok(())
}

impl LxApp {
    /// Whether the tab bar shows over the current page: the app's show/hide first, then the page's route.
    pub fn tabbar_visible_now(&self) -> bool {
        self.get_tabbar().is_some_and(|tabbar| {
            tabbar.is_visible_on(&self.peek_current_page_path().unwrap_or_default())
        })
    }

    pub fn get_tabbar(&self) -> Option<TabBar> {
        let state = self.state.lock().unwrap();
        state
            .tabbar
            .as_ref()
            .filter(|tabbar| tabbar.is_valid())
            .cloned()
    }

    pub fn get_tabbar_item(&self, index: i32) -> Option<TabBarItem> {
        let state = self.state.lock().unwrap();
        let tabbar = state.tabbar.as_ref().filter(|tabbar| tabbar.is_valid())?;
        tabbar.get_item(index).cloned()
    }

    pub fn with_tabbar_mut<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&mut TabBar) -> R,
    {
        let mut state = self.state.lock().unwrap();
        state
            .tabbar
            .as_mut()
            .filter(|tabbar| tabbar.is_valid())
            .map(f)
    }

    pub fn resolved_tabbar_style(&self) -> Option<ResolvedTabBarStyle> {
        let tabbar = self.get_tabbar()?;
        // The bar belongs to the front tab page, so it takes that page's appearance.
        let dark = match self.current_page() {
            Ok(page) => self.appearance_of(&page),
            Err(_) => self.appearance_state().resolved,
        }
        .is_dark();
        Some(tabbar.resolved_style(&self.theme_looks(), dark, super::theme::high_contrast()))
    }
}

#[cfg(test)]
mod patch_tests {
    use super::*;

    fn tabbar() -> TabBar {
        serde_json::from_value::<TabBar>(serde_json::json!({
            "items": [
                {"page": "home", "label": "Home"},
                {"page": "profile", "label": "Profile"}
            ]
        }))
        .unwrap()
        .with_icon_files(&|path| format!("/tmp/lxapp/{path}"))
    }

    fn apply(tabbar: &mut TabBar, patch: &TabBarPatch) -> Result<(), String> {
        tabbar.apply_patch(patch, |value, _| Ok(value.to_string()))
    }

    #[test]
    fn patch_parser_rejects_unknown_fields_and_preserves_null_tristate() {
        let error = serde_json::from_value::<TabBarPatch>(serde_json::json!({
            "items": {"home": {"redDot": true}}
        }))
        .unwrap_err();
        assert!(error.to_string().contains("unknown field"));

        let style_rejected = serde_json::from_value::<TabBarPatch>(serde_json::json!({
            "style": null,
            "items": {"home": {"label": null}}
        }))
        .unwrap_err();
        assert!(style_rejected.to_string().contains("unknown field"));

        let patch: TabBarPatch = serde_json::from_value(serde_json::json!({
            "items": {"home": {"label": null, "badge": null}}
        }))
        .unwrap();
        let ValuePatchField::Value(items) = patch.items else {
            panic!("items parsed as missing");
        };
        assert_eq!(items["home"].label, PatchField::Null);
        assert_eq!(items["home"].badge, PatchField::Null);
    }

    #[test]
    fn patch_errors_name_the_tab_and_field_the_author_wrote() {
        let mut state = tabbar();
        let unknown: TabBarPatch = serde_json::from_value(serde_json::json!({
            "items": {"settings": {"label": "Other"}}
        }))
        .unwrap();
        assert_eq!(
            apply(&mut state, &unknown).unwrap_err(),
            "items.settings: not a tab"
        );

        let icon: TabBarPatch = serde_json::from_value(serde_json::json!({
            "items": {"profile": {"icon": "https://example.com/a.png"}}
        }))
        .unwrap();
        let error = state
            .apply_patch(&icon, |_, path| Err(format!("{path}: not a package path")))
            .unwrap_err();
        assert_eq!(error, "items.profile.icon: not a package path");

        let dot_false: TabBarPatch = serde_json::from_value(serde_json::json!({
            "items": {"home": {"badge": false}}
        }))
        .unwrap();
        assert_eq!(
            apply(&mut state, &dot_false).unwrap_err(),
            "items.home.badge: expected a string, true, or null"
        );
    }

    #[test]
    fn a_badge_is_text_or_a_dot_and_null_or_empty_clears_both() {
        let mut state = tabbar();
        let patch = |badge: serde_json::Value| -> TabBarPatch {
            serde_json::from_value(serde_json::json!({ "items": {"home": {"badge": badge}} }))
                .unwrap()
        };
        apply(&mut state, &patch(serde_json::json!("3"))).unwrap();
        assert_eq!(state.items[0].badge.as_deref(), Some("3"));
        apply(&mut state, &patch(serde_json::json!(true))).unwrap();
        assert_eq!(
            (state.items[0].badge.as_deref(), state.items[0].has_red_dot),
            (None, true)
        );
        apply(&mut state, &patch(serde_json::json!(""))).unwrap();
        assert_eq!(
            (state.items[0].badge.as_deref(), state.items[0].has_red_dot),
            (None, false)
        );
        apply(&mut state, &patch(serde_json::json!(true))).unwrap();
        apply(&mut state, &patch(serde_json::Value::Null)).unwrap();
        assert_eq!(
            (state.items[0].badge.as_deref(), state.items[0].has_red_dot),
            (None, false)
        );
    }

    #[test]
    fn validation_failure_does_not_apply_earlier_patch_fields() {
        let mut state = tabbar();
        let patch: TabBarPatch = serde_json::from_value(serde_json::json!({
            "visibility": "hidden",
            "items": {"settings": {"label": "Other"}}
        }))
        .unwrap();

        assert!(
            state
                .apply_patch_transactionally(&patch, |value, _| Ok(value.to_string()))
                .is_err()
        );
        assert_eq!(state.visibility, TabBarVisibilityPreference::Auto);
    }

    #[test]
    fn visibility_on_a_page_follows_that_page_not_the_current_route() {
        let mut state = tabbar();
        let home = "pages/home/index".to_string();
        state.items[0].page_path = home.clone();
        assert!(state.is_visible_on(&home));
        assert!(!state.is_visible_on("pages/detail/index"));

        state.set_visibility(TabBarVisibilityPreference::Hidden);
        assert!(!state.is_visible_on(&home));
        state.set_visibility(TabBarVisibilityPreference::Visible);
        assert!(state.is_visible_on("pages/detail/index"));
    }

    #[test]
    fn the_show_hide_api_hides_a_tab_page_bar_and_showing_returns_it_to_its_route() {
        let mut state = tabbar();
        let home = "pages/home/index".to_string();
        state.items[0].page_path = home.clone();
        assert!(state.is_visible_on(&home));

        state.set_api_hidden(true);
        assert!(!state.is_visible_on(&home));
        assert!(!state.is_desktop_group_visible());

        state.set_api_hidden(false);
        assert!(state.is_visible_on(&home));
        assert!(!state.is_visible_on("pages/detail/index"));
        assert!(state.is_desktop_group_visible());

        state.set_visibility(TabBarVisibilityPreference::Visible);
        assert!(state.is_visible_on("pages/detail/index"));
    }

    #[test]
    fn patch_and_rollback_preserve_navigation_owned_runtime_fields() {
        let mut state = tabbar();
        state.selected_index = 1;
        let original = state.clone();
        let patch: TabBarPatch = serde_json::from_value(serde_json::json!({
            "visibility": "hidden",
            "items": {"home": {"label": "Changed"}}
        }))
        .unwrap();

        apply(&mut state, &patch).unwrap();
        assert_eq!(state.selected_index, 1);

        state.selected_index = 0;
        state.restore_patchable_from(&original);
        assert_eq!(state.items[0].text.as_deref(), Some("Home"));
        assert_eq!(state.selected_index, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(value: serde_json::Value) -> TabBar {
        serde_json::from_value(value).unwrap()
    }

    fn validate_self(tabbar: &mut TabBar) -> Result<(), String> {
        let owned: Vec<(String, String)> = tabbar
            .items
            .iter()
            .map(|item| (item.page.clone(), format!("pages/{}/index", item.page)))
            .collect();
        let pages: Vec<_> = owned
            .iter()
            .map(|(name, path)| (name.as_str(), path.as_str()))
            .collect();
        tabbar.validate(&pages)
    }

    #[test]
    fn the_bar_takes_the_theme_roles_and_an_immersive_bar_has_no_fill() {
        let looks = lingxia_theme::looks(None);
        let standard = manifest(serde_json::json!({
            "items": [{ "page": "home" }, { "page": "settings" }]
        }));
        let style = standard.resolved_style(&looks, false, false);
        assert_eq!(
            style.selected_foreground_color,
            super::super::navbar::chrome_color(looks.role(Role::Accent, false, false))
        );
        assert!(style.background_color.is_some());
        let immersive = manifest(serde_json::json!({
            "presentation": "immersive",
            "items": [{ "page": "home" }, { "page": "settings" }]
        }));
        assert!(
            immersive
                .resolved_style(&looks, false, false)
                .background_color
                .is_none()
        );
    }

    #[test]
    fn unvalidated_items_do_not_match_a_path() {
        let tabbar = manifest(serde_json::json!({
            "items": [{ "page": "home" }, { "page": "settings" }]
        }));
        assert!(!tabbar.is_tabbar_page(""));
        assert!(!tabbar.is_tabbar_page("pages/home/index"));
        assert!(tabbar.find_index_by_path("").is_none());
    }

    #[test]
    fn a_label_naming_a_key_resolves_and_yields_to_an_override() {
        let mut item: TabBarItem = serde_json::from_value(serde_json::json!({
            "page": "profiles",
            "label": { "message": "tab.profiles" }
        }))
        .unwrap();
        let languages = ["en-US".to_string(), "zh-CN".to_string()];
        item.declared_text
            .as_mut()
            .unwrap()
            .bind(&languages, |tag| {
                Some(if tag == "zh-CN" { "节点" } else { "Profiles" }.to_string())
            });
        item.initialize_runtime(&|path| format!("/app/{path}"));
        item.localize_for(&["zh-Hans-CN"]);
        assert_eq!(item.text.as_deref(), Some("节点"));
        item.localize_for(&["en-GB"]);
        assert_eq!(item.text.as_deref(), Some("Profiles"));

        item.set_text_override(Some("Inbox".into()));
        // An override survives a language change until it is cleared.
        item.localize_for(&["zh-CN"]);
        assert_eq!(item.text.as_deref(), Some("Inbox"));
        item.set_text_override(None);
        item.localize_for(&["zh-CN"]);
        assert_eq!(item.text.as_deref(), Some("节点"));
    }

    #[test]
    fn runtime_null_reveals_manifest_item() {
        let mut item: TabBarItem = serde_json::from_value(serde_json::json!({
            "page": "home",
            "label": "Home"
        }))
        .unwrap();
        item.initialize_runtime(&|path| format!("/app/{path}"));
        item.set_text_override(Some("Inbox".into()));
        assert_eq!(item.text.as_deref(), Some("Inbox"));
        item.set_text_override(None);
        assert_eq!(item.text.as_deref(), Some("Home"));
    }

    #[test]
    fn compact_overflow_starts_only_past_the_strip_capacity() {
        let items = |count: usize| {
            manifest(serde_json::json!({
                "items": (0..count)
                    .map(|index| serde_json::json!({ "page": format!("p{index}") }))
                    .collect::<Vec<_>>()
            }))
        };
        assert_eq!(items(2).compact_overflow_start_for(HostClass::Mobile), None);
        assert_eq!(items(5).compact_overflow_start_for(HostClass::Mobile), None);
        assert_eq!(
            items(6).compact_overflow_start_for(HostClass::Mobile),
            Some(4)
        );
        assert_eq!(
            items(10).compact_overflow_start_for(HostClass::Mobile),
            Some(4)
        );
        assert_eq!(
            items(5).compact_overflow_slot_index_for(HostClass::Mobile),
            -1
        );
        assert_eq!(
            items(10).compact_overflow_slot_index_for(HostClass::Mobile),
            4
        );
    }

    #[test]
    fn pad_strip_fits_the_declaration_cap() {
        let items = |count: usize| {
            let mut tabbar = manifest(serde_json::json!({
                "items": (0..count)
                    .map(|index| serde_json::json!({ "page": format!("p{index}") }))
                    .collect::<Vec<_>>()
            }));
            validate_self(&mut tabbar).unwrap();
            tabbar
        };
        assert_eq!(
            items(6).compact_overflow_start_with(HostClass::Mobile, TabBar::PAD_SLOTS),
            None
        );
        assert_eq!(
            items(10).compact_overflow_start_with(HostClass::Mobile, TabBar::PAD_SLOTS),
            None
        );
        assert_eq!(
            items(10).compact_overflow_slot_index_with(HostClass::Mobile, TabBar::PAD_SLOTS),
            -1
        );
        assert_eq!(
            items(10)
                .preload_page_paths_with(HostClass::Mobile, TabBar::PAD_SLOTS)
                .len(),
            10
        );
    }

    #[test]
    fn show_on_hides_an_item_without_renumbering_the_rest() {
        let mut tabbar = manifest(serde_json::json!({
            "items": [
                { "page": "home" },
                { "page": "scan", "showOn": ["mobile"] },
                { "page": "me" }
            ]
        }));
        for item in &mut tabbar.items {
            item.initialize_runtime(&|path| format!("/app/{path}"));
        }
        let seen = |class| {
            tabbar
                .visible_items_for(class)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        assert_eq!(seen(HostClass::Mobile), vec![0, 1, 2]);
        // The scan tab is gone, but "me" keeps index 2 so a badge set against
        // it targets the same tab on either host.
        assert_eq!(seen(HostClass::Desktop), vec![0, 2]);
    }

    #[test]
    fn the_fold_counts_only_what_this_host_shows() {
        let items: Vec<_> = (0..8)
            .map(|index| {
                let mut item = serde_json::json!({ "page": format!("p{index}") });
                // Three desktop-only items sit among the first six.
                if [1, 3, 5].contains(&index) {
                    item["showOn"] = serde_json::json!(["desktop"]);
                }
                item
            })
            .collect();
        let tabbar = manifest(serde_json::json!({ "items": items }));

        // Desktop sees all 8, so the fold starts at the 5th visible item.
        assert_eq!(
            tabbar.compact_overflow_start_for(HostClass::Desktop),
            Some(4)
        );

        // Mobile sees only 5 (0,2,4,6,7) — they fit, so nothing folds.
        assert_eq!(tabbar.compact_overflow_start_for(HostClass::Mobile), None);
        assert_eq!(tabbar.preload_page_paths_for(HostClass::Mobile).len(), 5);
    }

    /// The showcase's shape: one mobile-only item in the middle. What each host
    /// ships, and the indices it carries back, is the whole contract.
    #[test]
    fn a_mobile_only_item_ships_to_one_host_and_keeps_its_index() {
        let tabbar = manifest(serde_json::json!({
            "items": [
                { "page": "home" },
                { "page": "api" },
                { "page": "media", "showOn": ["mobile"] },
                { "page": "components" },
                { "page": "todo" }
            ]
        }));
        let shipped = |class| {
            tabbar
                .visible_items_for(class)
                .map(|(index, _)| index)
                .collect::<Vec<_>>()
        };
        assert_eq!(shipped(HostClass::Mobile), vec![0, 1, 2, 3, 4]);
        // Desktop never sees media, and the items after it keep 3 and 4 — a
        // badge set on index 4 lands on todo whichever host is running.
        assert_eq!(shipped(HostClass::Desktop), vec![0, 1, 3, 4]);
        // Five fit the strip, four fit trivially: neither host folds.
        assert_eq!(
            tabbar.compact_overflow_slot_index_for(HostClass::Mobile),
            -1
        );
        assert_eq!(
            tabbar.compact_overflow_slot_index_for(HostClass::Desktop),
            -1
        );
    }

    #[test]
    fn show_on_may_not_starve_a_host() {
        let mut tabbar = manifest(serde_json::json!({
            "items": [
                { "page": "p0" },
                { "page": "p1", "showOn": ["mobile"] },
                { "page": "p2", "showOn": ["mobile"] }
            ]
        }));
        let error = validate_self(&mut tabbar).unwrap_err();
        assert!(error.contains("desktop"), "{error}");
    }

    #[test]
    fn preload_covers_the_strip_slots_only() {
        let items = |count: usize| {
            let mut tabbar = manifest(serde_json::json!({
                "items": (0..count)
                    .map(|index| serde_json::json!({ "page": format!("p{index}") }))
                    .collect::<Vec<_>>()
            }));
            validate_self(&mut tabbar).unwrap();
            tabbar
        };
        assert_eq!(items(2).preload_page_paths_for(HostClass::Mobile).len(), 2);
        assert_eq!(items(5).preload_page_paths_for(HostClass::Mobile).len(), 5);
        // Past the strip capacity the folded items stop being warmed, so a
        // 10-tab lxapp costs no more at launch than a 4-tab one.
        assert_eq!(items(6).preload_page_paths_for(HostClass::Mobile).len(), 4);
        assert_eq!(items(10).preload_page_paths_for(HostClass::Mobile).len(), 4);
        assert_eq!(
            items(10)
                .preload_page_paths_for(HostClass::Mobile)
                .last()
                .map(String::as_str),
            Some("pages/p3/index")
        );
        // Desktop items are all one click away, so only the landing tab is
        // warmed. Opening several 10-tab lxapps must not mint 4 WebViews each.
        assert_eq!(
            items(10).preload_page_paths_for(HostClass::Desktop),
            vec!["pages/p0/index".to_string()]
        );
        let mut selected = items(10);
        selected.set_selected_index(3);
        assert_eq!(
            selected.preload_page_paths_for(HostClass::Desktop),
            vec!["pages/p3/index".to_string()]
        );
    }

    #[test]
    fn ten_items_validate_but_eleven_do_not() {
        let of = |count: usize| {
            manifest(serde_json::json!({
                "items": (0..count)
                    .map(|index| serde_json::json!({ "page": format!("p{index}") }))
                    .collect::<Vec<_>>()
            }))
        };
        assert!(validate_self(&mut of(10)).is_ok());
        assert!(validate_self(&mut of(11)).is_err());
        assert!(validate_self(&mut of(1)).is_err());
    }

    #[test]
    fn badge_and_red_dot_clear_each_other() {
        let mut tabbar = manifest(serde_json::json!({
            "items": [
                { "page": "home" },
                { "page": "settings" }
            ]
        }));
        tabbar.set_badge(0, Some("3".into()));
        tabbar.set_red_dot(0, true);
        assert!(tabbar.items[0].badge.is_none());
        assert!(tabbar.items[0].has_red_dot);
        tabbar.set_badge(0, Some("4".into()));
        assert_eq!(tabbar.items[0].badge.as_deref(), Some("4"));
        assert!(!tabbar.items[0].has_red_dot);
    }
}
