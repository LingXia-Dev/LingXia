//! One saved choice, always fitted over the current written host theme.

use super::runtime_registry::{get_lxapps_manager, get_platform};
use lingxia_error::Error;
use lingxia_platform::traits::prelude::*;
use lingxia_service::settings;
pub use lingxia_theme::reader::Keep;
use lingxia_theme::reader::{self, Check, file::Theme};
use serde_json::Value;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, RwLock};

pub const CHANGE_EVENT: &str = "HostThemeChange";

#[derive(Default)]
struct Base {
    pack: Option<Arc<str>>,
    written: Theme,
    name: String,
}

impl Base {
    fn new(pack: Option<&Value>, written: Option<Value>) -> Result<Self, String> {
        let written = written
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        let name = pack
            .and_then(|pack| pack["name"].as_str())
            .unwrap_or("theme")
            .to_owned();
        Ok(Self {
            pack: pack.map(|value| Arc::from(value.to_string())),
            written,
            name,
        })
    }

    fn read(&self, value: &Value) -> (lingxia_theme::Pack, Check) {
        reader::preference(&self.written, &self.name, value)
    }

    fn fit(&self, value: &Value) -> Result<Option<Arc<str>>, Error> {
        if automatic(value) {
            return Ok(self.pack.clone());
        }
        let (pack, check) = self.read(value);
        check.result().map_err(Error::invalid_arg)?;
        let text =
            serde_json::to_string(&pack).map_err(|error| Error::internal(error.to_string()))?;
        Ok(Some(Arc::from(text)))
    }
}

fn automatic(value: &Value) -> bool {
    value == "auto" || value.as_object().is_some_and(|map| map.is_empty())
}

#[derive(Clone, serde::Serialize)]
pub struct Update {
    pub revision: u64,
    pub preference: Value,
}

struct State {
    base: Arc<Base>,
    update: Update,
}

impl State {
    fn load(dir: &Path, base: Base) -> (Self, Option<Arc<str>>) {
        let mut preference = Value::from("auto");
        let mut pack = base.pack.clone();
        match settings::host_theme(dir) {
            Ok(Some(value)) if !value.is_object() && value != "auto" => {
                crate::warn!("ignoring saved theme: expected an object or 'auto'");
            }
            Ok(Some(mut value)) => {
                reader::prune(&mut value);
                if !automatic(&value) {
                    match base.fit(&value) {
                        Ok(fitted) => {
                            pack = fitted;
                            preference = value;
                        }
                        Err(error) => {
                            preference = value;
                            static WARN: std::sync::Once = std::sync::Once::new();
                            WARN.call_once(|| {
                                crate::warn!("saved theme does not fit: {error}");
                            });
                        }
                    }
                }
            }
            Err(error) => {
                crate::warn!("cannot read saved theme: {error}");
            }
            _ => {}
        }
        (
            Self {
                base: Arc::new(base),
                update: Update {
                    revision: 1,
                    preference,
                },
            },
            pack,
        )
    }
}

// Serialize writers through the page push. Native repaint may synchronously read the pack.
static WRITER: Mutex<()> = Mutex::new(());
static STATE: LazyLock<RwLock<State>> = LazyLock::new(|| {
    RwLock::new(State {
        base: Arc::default(),
        update: Update {
            revision: 1,
            preference: Value::from("auto"),
        },
    })
});

pub fn initialize(dir: &Path, theme: Option<&lingxia_host_config::ThemeConfig>) {
    let pack = theme.and_then(|theme| theme.pack.as_ref());
    let written = theme.and_then(|theme| theme.written.clone());
    let base = Base::new(pack, written).unwrap_or_else(|error| {
        crate::warn!("cannot read written theme: {error}");
        Base {
            pack: pack.map(|value| Arc::from(value.to_string())),
            ..Base::default()
        }
    });
    let (state, pack) = State::load(dir, base);
    lingxia_host_config::set_host_theme_pack(pack);
    *STATE.write().unwrap_or_else(|error| error.into_inner()) = state;
}

pub fn current() -> Update {
    STATE
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .update
        .clone()
}

fn base() -> Arc<Base> {
    STATE
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .base
        .clone()
}

/// The theme as the product has it, whatever the person chose over it.
pub(super) fn product_pack() -> Option<Arc<str>> {
    base().pack.clone()
}

pub fn check(mut value: Value) -> Check {
    let base = base();
    reader::prune(&mut value);
    if automatic(&value) {
        Check::product(&lingxia_theme::looks(base.pack.as_deref()))
    } else {
        base.read(&value).1
    }
}

pub fn repair(value: &Value, keep: Option<&Keep>) -> Result<Option<reader::Repair>, String> {
    reader::repair(&base().written, value, keep)
}

pub fn with_color(
    value: Value,
    color: &str,
    look: Option<usize>,
    paint: Option<&str>,
) -> Result<Value, String> {
    reader::with_color(&base().written, value, color, look, paint)
}

pub fn set(mut value: Value) -> Result<(), Error> {
    reader::prune(&mut value);
    let _writer = WRITER.lock().unwrap_or_else(|error| error.into_inner());
    let pack = base().fit(&value)?;
    let platform =
        get_platform().ok_or_else(|| Error::internal("platform runtime is not initialized"))?;
    let choice = (!automatic(&value)).then_some(value);
    // Reset clears even a saved choice that could not be applied at startup.
    settings::set_host_theme(&platform.app_data_dir(), choice.as_ref())
        .map_err(|error| Error::internal(error.to_string()))?;
    let preference = choice.unwrap_or_else(|| Value::from("auto"));
    if current().preference != preference {
        publish(preference, pack, None);
    }
    Ok(())
}

#[cfg(feature = "dev")]
pub(super) fn replace_base(pack: Option<&str>, written: Option<Value>) -> Result<usize, String> {
    let pack = pack
        .map(serde_json::from_str::<Value>)
        .transpose()
        .map_err(|error| error.to_string())?;
    let next = Base::new(pack.as_ref(), written)?;
    let platform = get_platform().ok_or("platform runtime is not initialized")?;
    let _writer = WRITER.lock().unwrap_or_else(|error| error.into_inner());
    let (state, pack) = State::load(&platform.app_data_dir(), next);
    Ok(publish(state.update.preference, pack, Some(state.base)))
}

/// Every page takes its theme again: fonts it was drawn without are there now.
pub(super) fn show_again() -> usize {
    let _writer = WRITER.lock().unwrap_or_else(|error| error.into_inner());
    super::theme::show_host_theme(true)
}

fn publish(preference: Value, pack: Option<Arc<str>>, base: Option<Arc<Base>>) -> usize {
    let fonts = super::theme_fonts::differ(
        lingxia_host_config::host_theme_pack().as_deref(),
        pack.as_deref(),
    );
    let changed = {
        let mut state = STATE.write().unwrap_or_else(|error| error.into_inner());
        if let Some(base) = base {
            state.base = base;
        }
        lingxia_host_config::set_host_theme_pack(pack);
        let changed = state.update.preference != preference;
        if changed {
            state.update.revision += 1;
            state.update.preference = preference;
        }
        changed
    };
    let pages = super::theme::show_host_theme(fonts);
    if changed && let Some(manager) = get_lxapps_manager() {
        let payload = serde_json::json!(current()).to_string();
        let appids: Vec<_> = manager
            .lxapps
            .iter()
            .filter(|entry| {
                matches!(
                    entry.value().app_session_class(),
                    crate::AppSessionClass::ControlApp | crate::AppSessionClass::ControlSurface
                )
            })
            .map(|entry| entry.key().clone())
            .collect();
        for appid in appids {
            crate::publish_app_event(&appid, CHANGE_EVENT, Some(payload.clone()));
        }
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn product(value: Value) -> Base {
        let root = reader::json::parse(&value.to_string()).unwrap();
        let mut faults = vec![];
        let (written, _) =
            reader::file::read_file(&root, reader::file::Owner::Host, 0, &mut faults);
        assert!(faults.is_empty());
        let (pack, check) = reader::preference(&written, "base", &json!({}));
        check.result().unwrap();
        Base::new(Some(&json!(pack)), Some(json!(written))).unwrap()
    }

    #[test]
    fn only_the_choice_survives_and_a_refused_choice_can_fit_again() {
        let dir = tempfile::tempdir().unwrap();
        let base = || product(json!({"colors":{"coral":{"light":"#ff7a59","use":"fill"}}}));
        let choice = json!({"colors":{"on-coral":"#180805"}});
        settings::set_host_theme(dir.path(), Some(&choice)).unwrap();
        let (state, pack) = State::load(dir.path(), base());
        assert_eq!(state.update.preference, choice);
        assert_eq!(pack, base().fit(&choice).unwrap());
        let next = product(json!({"accent":"#2563eb"}));
        let fallback = next.pack.clone();
        let (state, pack) = State::load(dir.path(), next);
        assert_eq!(state.update.preference, choice);
        assert!(
            state
                .base
                .read(&state.update.preference)
                .1
                .result()
                .is_err()
        );
        assert_eq!(pack, fallback);
        assert_eq!(
            settings::host_theme(dir.path()).unwrap().as_ref(),
            Some(&choice)
        );
        assert_eq!(State::load(dir.path(), base()).0.update.preference, choice);
        settings::set_host_theme(dir.path(), None).unwrap();
        assert_eq!(State::load(dir.path(), base()).0.update.preference, "auto");
    }

    #[test]
    fn malformed_or_empty_saved_choices_show_the_product() {
        let dir = tempfile::tempdir().unwrap();
        for value in [json!(123), json!([]), json!("dark"), json!({"colors":{}})] {
            let base = product(json!({"accent":"#2563eb"}));
            let expected = base.pack.clone();
            settings::set_host_theme(dir.path(), Some(&value)).unwrap();
            let (state, pack) = State::load(dir.path(), base);
            assert_eq!(state.update.preference, "auto");
            assert_eq!(pack, expected);
        }
    }

    #[test]
    fn preview_and_apply_agree() {
        let base = product(json!({"accent":"#2563eb"}));
        for value in [
            json!({}),
            json!({"accent":"#0f766e"}),
            json!({"accent":"auto","colors":{"shell":"auto","chart":{"dark":"auto"}}}),
            json!({"accent":{"dark":"auto","light":"#ffffff"}}),
            json!({"colors":{"text":{"light":"#eeeeee"}}}),
            json!({"extends":"file"}),
            json!({"radius":-1}),
        ] {
            let (_, check) = base.read(&value);
            let result = base.fit(&value);
            assert_eq!(
                check.result().err().as_deref(),
                result.as_ref().err().map(|error| error.message())
            );
        }
        assert_eq!(
            base.fit(&json!({})).unwrap(),
            base.fit(&json!("auto")).unwrap()
        );
    }
}
