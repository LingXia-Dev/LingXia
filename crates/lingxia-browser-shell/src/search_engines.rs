//! The browser's search engines: the host's declared ones, the user's custom ones and the
//! chosen default, in `browser-search-engines.json` in the app state directory. Every change
//! goes through the store lock and is broadcast to `searchEngines.watch`.

use lingxia_host_config::{SearchEngine, SearchEnginesConfig};
use lxapp::LxApp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::broadcast;

const STORE_FILE: &str = "browser-search-engines.json";
const CURRENT_VERSION: u32 = 1;
/// The most custom engines a user keeps.
pub(crate) const MAX_CUSTOM_ENGINES: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    #[serde(default)]
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_id: Option<String>,
    #[serde(default)]
    custom: Vec<SearchEngine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineItem {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) template: String,
    /// Declared by the host: it cannot be removed.
    pub(crate) declared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnginesView {
    pub(crate) items: Vec<EngineItem>,
    pub(crate) default_id: Option<String>,
}

impl EnginesView {
    fn default_template(&self) -> Option<&str> {
        let id = self.default_id.as_deref()?;
        self.items
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.template.as_str())
    }
}

/// What the store reads besides its file: the host's declaration and the device's region.
pub(crate) struct Policy {
    pub(crate) declared: SearchEnginesConfig,
    pub(crate) region: Option<String>,
}

impl Policy {
    fn current() -> Self {
        Self {
            declared: lingxia_host_config::browser_search_engines(),
            region: device_region_code(),
        }
    }
}

/// The region subtag of the user's first preferred language that names one (`zh-Hans-CN`).
fn device_region_code() -> Option<String> {
    lxapp::display_language_preferences()
        .iter()
        .find_map(|tag| region_of(tag))
}

fn region_of(tag: &str) -> Option<String> {
    tag.split(['-', '_'])
        .skip(1)
        .find(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase)
}

fn store_path(app_data_dir: &Path) -> PathBuf {
    lingxia_host_config::app_state_file(app_data_dir, STORE_FILE)
}

fn store_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn channel() -> &'static broadcast::Sender<EnginesView> {
    static CHANNEL: OnceLock<broadcast::Sender<EnginesView>> = OnceLock::new();
    CHANNEL.get_or_init(|| broadcast::channel(16).0)
}

fn load(app_data_dir: &Path) -> Result<Option<Stored>, lingxia_error::Error> {
    let path = store_path(app_data_dir);
    if !path.is_file() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| lingxia_error::Error::io(format!("read {}: {e}", path.display())))?;
    match serde_json::from_str(&content) {
        Ok(stored) => Ok(Some(stored)),
        Err(e) => {
            log::error!(
                "[SearchEngines] corrupt {}: {e}; starting fresh",
                path.display()
            );
            let _ = std::fs::rename(&path, path.with_extension("json.corrupt"));
            Ok(None)
        }
    }
}

fn save(app_data_dir: &Path, stored: &Stored) -> Result<(), lingxia_error::Error> {
    let path = store_path(app_data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| lingxia_error::Error::io(format!("mkdir {}: {e}", parent.display())))?;
    }
    let json = serde_json::to_string_pretty(stored)
        .map_err(|e| lingxia_error::Error::internal(format!("JSON Processing Error: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .map_err(|e| lingxia_error::Error::io(format!("write {}: {e}", tmp.display())))?;
    crate::bookmarks::replace_saved_file(&tmp, &path)
}

/// The stored state, seeded on first run with the region's default and saved, so a later
/// region change never moves the user's engine.
fn current(app_data_dir: &Path, policy: &Policy) -> Result<Stored, lingxia_error::Error> {
    if let Some(stored) = load(app_data_dir)? {
        return Ok(stored);
    }
    let stored = Stored {
        version: CURRENT_VERSION,
        default_id: policy
            .declared
            .first_run_default(policy.region.as_deref())
            .map(str::to_string),
        custom: Vec::new(),
    };
    // Until the device reports a region, the region's default may still apply.
    let region_pending = policy.region.is_none() && !policy.declared.region_defaults.is_empty();
    if !policy.declared.items.is_empty() && !region_pending {
        save(app_data_dir, &stored)?;
    }
    Ok(stored)
}

fn view(stored: &Stored, policy: &Policy) -> EnginesView {
    if policy.declared.items.is_empty() {
        return EnginesView {
            items: Vec::new(),
            default_id: None,
        };
    }
    let declared = policy.declared.items.iter().map(|engine| (engine, true));
    // A custom engine the host has since declared shows once, as the declared one.
    let custom = stored
        .custom
        .iter()
        .filter(|engine| {
            !policy
                .declared
                .items
                .iter()
                .any(|declared| declared.template == engine.template)
        })
        .map(|engine| (engine, false));
    let items: Vec<EngineItem> = declared
        .chain(custom)
        .map(|(engine, declared)| EngineItem {
            id: engine.id.clone(),
            name: engine.name.clone(),
            template: engine.template.clone(),
            declared,
        })
        .collect();
    // A stored default the host no longer declares falls back to the declared default.
    let default_id = stored
        .default_id
        .clone()
        .filter(|id| items.iter().any(|item| &item.id == id))
        .or_else(|| policy.declared.default.clone());
    EnginesView { items, default_id }
}

fn mutate<T>(
    app_data_dir: &Path,
    policy: &Policy,
    op: impl FnOnce(&mut Stored, &EnginesView) -> Result<T, lingxia_error::Error>,
) -> Result<(T, EnginesView), lingxia_error::Error> {
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    if policy.declared.items.is_empty() {
        return Err(lingxia_error::Error::not_supported(
            "the host declares no search engines",
        ));
    }
    let mut stored = current(app_data_dir, policy)?;
    let before = view(&stored, policy);
    let out = op(&mut stored, &before)?;
    stored.version = CURRENT_VERSION;
    save(app_data_dir, &stored)?;
    let after = view(&stored, policy);
    let _ = channel().send(after.clone());
    Ok((out, after))
}

pub(crate) fn list_in(
    app_data_dir: &Path,
    policy: &Policy,
) -> Result<EnginesView, lingxia_error::Error> {
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    Ok(view(&current(app_data_dir, policy)?, policy))
}

fn custom_id(template: &str) -> String {
    let digest = Sha256::digest(template.as_bytes());
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("custom-{hex}")
}

pub(crate) fn add_in(
    app_data_dir: &Path,
    policy: &Policy,
    name: &str,
    template: &str,
) -> Result<EngineItem, lingxia_error::Error> {
    let (name, template) = (name.trim(), template.trim());
    lingxia_host_config::validate_search_engine_name(name)
        .and_then(|()| lingxia_host_config::validate_search_template(template))
        .map_err(lingxia_error::Error::invalid_arg)?;
    let (item, _) = mutate(app_data_dir, policy, |stored, view| {
        if let Some(existing) = view.items.iter().find(|item| item.template == template) {
            return Ok(existing.clone());
        }
        if stored.custom.len() >= MAX_CUSTOM_ENGINES {
            return Err(lingxia_error::Error::new(
                lingxia_error::code::QUOTA,
                format!("at most {MAX_CUSTOM_ENGINES} custom search engines"),
            ));
        }
        let engine = SearchEngine {
            id: custom_id(template),
            name: name.to_string(),
            template: template.to_string(),
        };
        stored.custom.push(engine.clone());
        Ok(EngineItem {
            id: engine.id,
            name: engine.name,
            template: engine.template,
            declared: false,
        })
    })?;
    Ok(item)
}

pub(crate) fn remove_in(
    app_data_dir: &Path,
    policy: &Policy,
    id: &str,
) -> Result<Option<String>, lingxia_error::Error> {
    let (_, view) = mutate(app_data_dir, policy, |stored, view| {
        match view.items.iter().find(|item| item.id == id) {
            None => Err(lingxia_error::Error::not_found(format!(
                "search engine not found: {id}"
            ))),
            Some(item) if item.declared => Err(lingxia_error::Error::invalid_arg(format!(
                "`{id}` is declared by the host and cannot be removed"
            ))),
            Some(_) => {
                stored.custom.retain(|engine| engine.id != id);
                if stored.default_id.as_deref() == Some(id) {
                    stored.default_id = policy.declared.default.clone();
                }
                Ok(())
            }
        }
    })?;
    Ok(view.default_id)
}

pub(crate) fn set_default_in(
    app_data_dir: &Path,
    policy: &Policy,
    id: &str,
) -> Result<Option<String>, lingxia_error::Error> {
    let (_, view) = mutate(app_data_dir, policy, |stored, view| {
        if !view.items.iter().any(|item| item.id == id) {
            return Err(lingxia_error::Error::not_found(format!(
                "search engine not found: {id}"
            )));
        }
        stored.default_id = Some(id.to_string());
        Ok(())
    })?;
    Ok(view.default_id)
}

/// The default engine's template, which words in the address bar and the start page search
/// with; `None` when the host declares no engines or the runtime is not up.
pub fn default_search_template() -> Option<String> {
    let dir = lxapp::get_platform().map(|runtime| {
        use lingxia_platform::traits::prelude::*;
        runtime.app_data_dir()
    })?;
    list_in(&dir, &Policy::current())
        .ok()?
        .default_template()
        .map(str::to_string)
}

// MARK: - Routes

#[derive(Debug, Deserialize)]
struct AddInput {
    name: String,
    template: String,
}

#[derive(Debug, Deserialize)]
struct IdInput {
    id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AddOutput {
    item: EngineItem,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DefaultOutput {
    default_id: Option<String>,
}

#[lingxia::framework_native(
    "searchEngines.list",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn list_route(app: Arc<LxApp>) -> lingxia_error::Result<EnginesView> {
    list_in(&app.app_data_dir(), &Policy::current())
}

#[lingxia::framework_native(
    "searchEngines.add",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn add_route(app: Arc<LxApp>, input: AddInput) -> lingxia_error::Result<AddOutput> {
    add_in(
        &app.app_data_dir(),
        &Policy::current(),
        &input.name,
        &input.template,
    )
    .map(|item| AddOutput { item })
}

#[lingxia::framework_native(
    "searchEngines.remove",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn remove_route(app: Arc<LxApp>, input: IdInput) -> lingxia_error::Result<DefaultOutput> {
    remove_in(&app.app_data_dir(), &Policy::current(), &input.id)
        .map(|default_id| DefaultOutput { default_id })
}

#[lingxia::framework_native(
    "searchEngines.setDefault",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn set_default_route(app: Arc<LxApp>, input: IdInput) -> lingxia_error::Result<DefaultOutput> {
    set_default_in(&app.app_data_dir(), &Policy::current(), &input.id)
        .map(|default_id| DefaultOutput { default_id })
}

#[lingxia::framework_native(
    "searchEngines.watch",
    watch,
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn watch_route(
    app: Arc<LxApp>,
) -> lingxia_error::Result<impl futures::Stream<Item = EnginesView> + Send + 'static> {
    let changes = channel().subscribe();
    let dir = app.app_data_dir();
    let state = list_in(&dir, &Policy::current())?;
    let reread = move || list_in(&dir, &Policy::current()).ok();
    Ok(crate::state_then_changes(state, reread, changes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn engine(id: &str) -> SearchEngine {
        SearchEngine {
            id: id.into(),
            name: id.to_uppercase(),
            template: format!("https://{id}.example/?q=%s"),
        }
    }

    fn policy(region: Option<&str>) -> Policy {
        Policy {
            declared: SearchEnginesConfig {
                default: Some("one".into()),
                region_defaults: BTreeMap::from([("CN".into(), "two".into())]),
                items: vec![engine("one"), engine("two")],
            },
            region: region.map(str::to_string),
        }
    }

    #[test]
    fn the_region_default_applies_at_first_run_only_and_survives_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let first = list_in(dir.path(), &policy(Some("CN"))).unwrap();
        assert_eq!(first.default_id.as_deref(), Some("two"));
        assert_eq!(
            first
                .items
                .iter()
                .map(|i| (i.id.as_str(), i.declared))
                .collect::<Vec<_>>(),
            [("one", true), ("two", true)]
        );
        // The device moved region; the engine stays.
        let moved = list_in(dir.path(), &policy(Some("DE"))).unwrap();
        assert_eq!(moved.default_id.as_deref(), Some("two"));
        set_default_in(dir.path(), &policy(None), "one").unwrap();
        assert_eq!(
            list_in(dir.path(), &policy(Some("CN")))
                .unwrap()
                .default_id
                .as_deref(),
            Some("one")
        );
        let fresh = tempfile::tempdir().unwrap();
        assert_eq!(
            list_in(fresh.path(), &policy(Some("DE")))
                .unwrap()
                .default_id
                .as_deref(),
            Some("one")
        );
        // No region reported yet: the declared default shows, and the first run waits.
        let early = tempfile::tempdir().unwrap();
        let default_in = |policy: &Policy| list_in(early.path(), policy).unwrap().default_id;
        assert_eq!(default_in(&policy(None)).as_deref(), Some("one"));
        assert_eq!(default_in(&policy(Some("CN"))).as_deref(), Some("two"));
    }

    #[test]
    fn a_custom_engine_the_host_later_declares_shows_once_as_declared() {
        let dir = tempfile::tempdir().unwrap();
        let before = policy(None);
        let custom = add_in(dir.path(), &before, "Three", "https://three.example/?q=%s").unwrap();
        set_default_in(dir.path(), &before, &custom.id).unwrap();
        let mut after = policy(None);
        after.declared.items.push(engine("three"));
        let view = list_in(dir.path(), &after).unwrap();
        assert_eq!(
            view.items
                .iter()
                .map(|i| (i.id.as_str(), i.declared))
                .collect::<Vec<_>>(),
            [("one", true), ("two", true), ("three", true)]
        );
        assert_eq!(
            view.default_id.as_deref(),
            Some("one"),
            "the custom id is gone"
        );
    }

    #[test]
    fn custom_engines_are_validated_idempotent_bounded_and_removable() {
        let dir = tempfile::tempdir().unwrap();
        let policy = policy(None);
        for (name, template) in [
            ("Bad", "https://bad.example/?q="),
            ("Bad", "https://%s.example/"),
            ("Bad", "http://bad.example/?q=%s"),
            ("", "https://bad.example/?q=%s"),
        ] {
            let error = add_in(dir.path(), &policy, name, template).unwrap_err();
            assert!(
                error.is(lingxia_error::code::INVALID_ARG),
                "{template}: {error}"
            );
        }
        let added = add_in(dir.path(), &policy, "Mine", "https://mine.example/s/%s").unwrap();
        let again = add_in(
            dir.path(),
            &policy,
            "Other name",
            "https://mine.example/s/%s",
        )
        .unwrap();
        assert_eq!(added, again);
        assert!(!added.declared && added.id.starts_with("custom-"));
        let declared = add_in(dir.path(), &policy, "One", "https://one.example/?q=%s").unwrap();
        assert!(
            declared.declared,
            "a declared template returns the declared item"
        );

        set_default_in(dir.path(), &policy, &added.id).unwrap();
        let error = remove_in(dir.path(), &policy, "one").unwrap_err();
        assert!(error.is(lingxia_error::code::INVALID_ARG), "{error}");
        assert_eq!(
            remove_in(dir.path(), &policy, &added.id)
                .unwrap()
                .as_deref(),
            Some("one"),
            "removing the default falls back to the declared default"
        );
        let error = set_default_in(dir.path(), &policy, &added.id).unwrap_err();
        assert!(error.is(lingxia_error::code::NOT_FOUND), "{error}");

        for index in 0..MAX_CUSTOM_ENGINES {
            add_in(
                dir.path(),
                &policy,
                "Many",
                &format!("https://many.example/{index}?q=%s"),
            )
            .unwrap();
        }
        let error = add_in(dir.path(), &policy, "Late", "https://late.example/?q=%s").unwrap_err();
        assert!(error.is(lingxia_error::code::QUOTA), "{error}");
        let reloaded = list_in(dir.path(), &policy).unwrap();
        assert_eq!(reloaded.items.len(), 2 + MAX_CUSTOM_ENGINES);
    }

    #[test]
    fn with_no_declared_engines_the_list_is_empty_and_changes_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let none = Policy {
            declared: SearchEnginesConfig::default(),
            region: None,
        };
        let view = list_in(dir.path(), &none).unwrap();
        assert!(view.items.is_empty() && view.default_id.is_none());
        assert!(view.default_template().is_none());
        assert!(add_in(dir.path(), &none, "Mine", "https://mine.example/?q=%s").is_err());
    }

    #[test]
    fn the_region_is_the_first_preferred_language_that_names_one() {
        assert_eq!(region_of("zh-Hans-CN").as_deref(), Some("CN"));
        assert_eq!(region_of("en_us").as_deref(), Some("US"));
        assert_eq!(region_of("ja"), None);
        assert_eq!(region_of("zh-Hans"), None);
    }
}
