//! The lxapp's own messages for text shown natively: `lx.app.t`, toasts and dialogs Logic opens.
//! The build ships each `i18n/<tag>.json` beside the compiled page catalogues.

use super::{LxApp, display_language, display_language_preferences};
use lingxia_i18n::Catalogue;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type Key = (String, String, String);
static CATALOGUES: Mutex<Option<HashMap<Key, Arc<Catalogue>>>> = Mutex::new(None);

impl LxApp {
    /// `key` in the lxapp's language, else in its source language (the first it declares).
    pub fn message(
        &self,
        key: &str,
        args: &serde_json::Value,
    ) -> Result<String, lingxia_error::Error> {
        let source = self.config().languages.first().cloned().ok_or_else(|| {
            lingxia_error::Error::not_supported("lxapp.json declares no languages")
        })?;
        let tag = self.content_language(&display_language());
        for tag in [tag, source] {
            if let Some(entry) = self
                .catalogue(&tag)?
                .and_then(|catalogue| catalogue.entries.get(key).cloned())
            {
                return Ok(lingxia_i18n::format::format(&entry.message, &tag, args));
            }
        }
        Err(lingxia_error::Error::not_found(format!(
            "no message '{key}'"
        )))
    }

    /// `key` in the catalogue the lxapp shows for `language`, and only there: no source fallback, so
    /// a package's own word stands when this language does not override it.
    pub fn message_in(
        &self,
        key: &str,
        language: &str,
        args: &serde_json::Value,
    ) -> Option<String> {
        let tag = super::localized_text::narrow(&[language], &self.config().languages)
            .unwrap_or(language)
            .to_string();
        let entry = self.catalogue(&tag).ok()??.entries.get(key).cloned()?;
        Some(lingxia_i18n::format::format(&entry.message, &tag, args))
    }

    /// Binds manifest text naming a key to the key's text in every declared language.
    pub(crate) fn bind_text(&self, text: &mut super::localized_text::LocalizedText) {
        let super::localized_text::LocalizedText::Message(key) = text else {
            return;
        };
        let key = key.clone();
        let languages = self.config().languages.clone();
        text.bind(&languages, |tag| {
            let catalogue = self.catalogue(tag).ok().flatten()?;
            let entry = catalogue.entries.get(&key)?;
            Some(lingxia_i18n::format::format(
                &entry.message,
                tag,
                &serde_json::Value::Null,
            ))
        });
    }

    /// Drops this lxapp's cached catalogues: a dev reload rewrites them under the same version.
    pub(crate) fn forget_catalogues(&self) {
        let mut cache = CATALOGUES.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(cache) = cache.as_mut() {
            let prefix = format!("{}::plugin::", self.appid);
            cache.retain(|(appid, _, _), _| *appid != self.appid && !appid.starts_with(&prefix));
        }
    }

    /// `key` in a declared plugin's `i18n/<tag>.json`, narrowed from the host display language.
    pub fn plugin_message(
        &self,
        plugin_id: &str,
        key: &str,
        args: &serde_json::Value,
    ) -> Result<String, lingxia_error::Error> {
        let locked = self.locked_plugin(plugin_id).ok_or_else(|| {
            lingxia_error::Error::new(
                lingxia_error::code::CAPABILITY_MISSING,
                plugin_id.to_string(),
            )
        })?;
        let source = locked.manifest.languages.first().cloned().ok_or_else(|| {
            lingxia_error::Error::not_supported(format!(
                "plugin '{plugin_id}' lxplugin.json declares no languages"
            ))
        })?;
        let preferred = display_language_preferences();
        let tag = super::localized_text::narrow(&preferred, &locked.manifest.languages)
            .map_or_else(display_language, str::to_string);
        for candidate in [tag, source] {
            if let Some(entry) = self
                .plugin_catalogue(plugin_id, &locked.manifest.version, &candidate)?
                .and_then(|catalogue| catalogue.entries.get(key).cloned())
            {
                return Ok(lingxia_i18n::format::format(
                    &entry.message,
                    &candidate,
                    args,
                ));
            }
        }
        Err(lingxia_error::Error::not_found(format!(
            "no message '{key}'"
        )))
    }

    pub(crate) fn bind_plugin_text(
        &self,
        plugin_id: &str,
        text: &mut super::localized_text::LocalizedText,
    ) {
        let super::localized_text::LocalizedText::Message(key) = text else {
            return;
        };
        let Some(locked) = self.locked_plugin(plugin_id) else {
            return;
        };
        let key = key.clone();
        let languages = locked.manifest.languages.clone();
        let version = locked.manifest.version.clone();
        text.bind(&languages, |tag| {
            let catalogue = self
                .plugin_catalogue(plugin_id, &version, tag)
                .ok()
                .flatten()?;
            let entry = catalogue.entries.get(&key)?;
            Some(lingxia_i18n::format::format(
                &entry.message,
                tag,
                &serde_json::Value::Null,
            ))
        });
    }

    fn plugin_catalogue(
        &self,
        plugin_id: &str,
        version: &str,
        tag: &str,
    ) -> Result<Option<Arc<Catalogue>>, lingxia_error::Error> {
        let cache_owner = format!("{}::plugin::{}", self.appid, plugin_id);
        let key = (cache_owner, version.to_string(), tag.to_string());
        let mut cache = CATALOGUES.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(found) = cache.get_or_insert_with(HashMap::new).get(&key) {
            return Ok(Some(found.clone()));
        }
        let rel = crate::plugin::build_plugin_page_path(plugin_id, &format!("i18n/{tag}.json"));
        let Ok(bytes) = self.read_bytes(&rel) else {
            return Ok(None);
        };
        let text = String::from_utf8(bytes).map_err(|_| {
            lingxia_error::Error::invalid_data(format!("{plugin_id} i18n/{tag}.json is not UTF-8"))
        })?;
        let catalogue = Catalogue::parse(&text, false).map_err(|problems| {
            lingxia_error::Error::invalid_data(format!(
                "{plugin_id} i18n/{tag}.json: {}",
                problems
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ")
            ))
        })?;
        let catalogue = Arc::new(catalogue);
        cache
            .get_or_insert_with(HashMap::new)
            .insert(key, catalogue.clone());
        Ok(Some(catalogue))
    }

    fn catalogue(&self, tag: &str) -> Result<Option<Arc<Catalogue>>, lingxia_error::Error> {
        const MAX_CACHED_CATALOGUES: usize = 64;
        let key = (
            self.appid.clone(),
            self.get_lxapp_info().version,
            tag.to_string(),
        );
        {
            let cache = CATALOGUES.lock().unwrap_or_else(|error| error.into_inner());
            if let Some(found) = cache.as_ref().and_then(|map| map.get(&key)) {
                return Ok(Some(found.clone()));
            }
        }
        // Release the global lock across file I/O and parsing.
        let Ok(bytes) = self.read_bytes(&format!("i18n/{tag}.json")) else {
            return Ok(None);
        };
        let text = String::from_utf8(bytes).map_err(|_| {
            lingxia_error::Error::invalid_data(format!("i18n/{tag}.json is not UTF-8"))
        })?;
        let catalogue = Catalogue::parse(&text, false).map_err(|problems| {
            lingxia_error::Error::invalid_data(format!(
                "i18n/{tag}.json: {}",
                problems
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ")
            ))
        })?;
        let catalogue = Arc::new(catalogue);
        let mut cache = CATALOGUES.lock().unwrap_or_else(|error| error.into_inner());
        let map = cache.get_or_insert_with(HashMap::new);
        if map.len() >= MAX_CACHED_CATALOGUES && !map.contains_key(&key) {
            map.clear();
        }
        map.insert(key, catalogue.clone());
        Ok(Some(catalogue))
    }
}
