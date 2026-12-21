//! The browser's search engines as the host declares them (`browser.searchEngines` in
//! `lingxia.yaml`), and the template rules every engine follows, declared or added by the user.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// The longest template accepted, in bytes.
pub const MAX_SEARCH_TEMPLATE_LEN: usize = 2048;
/// The longest engine name accepted, in characters.
pub const MAX_SEARCH_ENGINE_NAME_CHARS: usize = 64;

/// Stands in for the words while a template is parsed; letters only, so a template that puts
/// it in the host still parses and is refused for the position.
const SENTINEL: &str = "lingxiasearchterms";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SearchEngine {
    /// Stable id: lowercase letters, digits and `-`.
    pub id: String,
    pub name: String,
    /// An `https` URL with one `%s` in its path or query, where the words go.
    pub template: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SearchEnginesConfig {
    /// The id of the engine a first run starts with, unless `regionDefaults` names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Engine ids by the device locale's region (`CN`), read at first run only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub region_defaults: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<SearchEngine>,
}

impl SearchEnginesConfig {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.default.is_none() && self.region_defaults.is_empty()
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for engine in &self.items {
            validate_search_engine_id(&engine.id)?;
            if !ids.insert(engine.id.as_str()) {
                return Err(format!("searchEngines lists `{}` twice", engine.id));
            }
            validate_search_engine_name(&engine.name)
                .and_then(|()| validate_search_template(&engine.template))
                .map_err(|error| format!("searchEngines `{}`: {error}", engine.id))?;
        }
        let known = |id: &str, field: &str| {
            if ids.contains(id) {
                Ok(())
            } else {
                Err(format!(
                    "searchEngines.{field} names `{id}`, which is not in items"
                ))
            }
        };
        match (&self.default, self.items.is_empty()) {
            (Some(id), _) => known(id, "default")?,
            (None, false) => return Err("searchEngines.default is required with items".into()),
            (None, true) => {}
        }
        for (region, id) in &self.region_defaults {
            if region.len() != 2 || !region.bytes().all(|b| b.is_ascii_uppercase()) {
                return Err(format!(
                    "searchEngines.regionDefaults key `{region}` is not a region code such as `CN`"
                ));
            }
            known(id, "regionDefaults")?;
        }
        Ok(())
    }

    /// The engine a first run starts with in `region`.
    pub fn first_run_default(&self, region: Option<&str>) -> Option<&str> {
        region
            .and_then(|region| self.region_defaults.get(region))
            .or(self.default.as_ref())
            .map(String::as_str)
    }
}

fn validate_search_engine_id(id: &str) -> Result<(), String> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "search engine id `{id}` must be 1–64 lowercase letters, digits or `-`"
        ))
    }
}

pub fn validate_search_engine_name(name: &str) -> Result<(), String> {
    let chars = name.trim().chars().count();
    if (1..=MAX_SEARCH_ENGINE_NAME_CHARS).contains(&chars) {
        Ok(())
    } else {
        Err(format!(
            "the name must be 1–{MAX_SEARCH_ENGINE_NAME_CHARS} characters"
        ))
    }
}

pub fn validate_search_template(template: &str) -> Result<(), String> {
    if template.len() > MAX_SEARCH_TEMPLATE_LEN {
        return Err(format!(
            "the template is longer than {MAX_SEARCH_TEMPLATE_LEN} characters"
        ));
    }
    if template.matches("%s").count() != 1 {
        return Err("the template needs exactly one `%s`, where the words go".into());
    }
    let url = url::Url::parse(&template.replace("%s", SENTINEL))
        .map_err(|_| "the template is not a URL".to_string())?;
    if url.scheme() != "https" {
        return Err("the template must be an https URL".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("the template must not carry a user or password".into());
    }
    let host = url.host_str().unwrap_or_default();
    if host.is_empty() {
        return Err("the template has no host".into());
    }
    let in_host = host.contains(SENTINEL);
    let in_fragment = url.fragment().is_some_and(|f| f.contains(SENTINEL));
    let in_path_or_query =
        url.path().contains(SENTINEL) || url.query().is_some_and(|q| q.contains(SENTINEL));
    if in_host || in_fragment || !in_path_or_query {
        return Err("`%s` must be in the template's path or query".into());
    }
    Ok(())
}

/// The URL `template` makes for `words`, encoded for where `%s` sits: a query value (spaces as
/// `+`) or one path segment (`/` encoded). `None` for a template without `%s`.
pub fn search_url(template: &str, words: &str) -> Option<String> {
    let (before, after) = template.split_once("%s")?;
    let words = words.trim();
    let in_query = before
        .split('#')
        .next()
        .is_some_and(|base| base.contains('?'));
    let encoded = if in_query {
        url::form_urlencoded::byte_serialize(words.as_bytes()).collect::<String>()
    } else {
        encode_path_segment(words)
    };
    Some(format!("{before}{encoded}{after}"))
}

fn encode_path_segment(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for byte in words.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(id: &str, template: &str) -> SearchEngine {
        SearchEngine {
            id: id.into(),
            name: id.into(),
            template: template.into(),
        }
    }

    #[test]
    fn each_template_rule_refuses_its_case() {
        assert!(validate_search_template("https://search.example/?q=%s").is_ok());
        assert!(validate_search_template("https://search.example/find/%s/all").is_ok());
        for (template, expected) in [
            ("https://search.example/?q=", "exactly one"),
            ("https://search.example/?q=%s&r=%s", "exactly one"),
            ("https://%s.example/", "path or query"),
            ("https://search.example/#%s", "path or query"),
            ("http://search.example/?q=%s", "https"),
            ("https://me:pw@search.example/?q=%s", "user or password"),
            ("https://me@search.example/?q=%s", "user or password"),
            ("javascript:alert(%s)", "https"),
            ("search.example/?q=%s", "not a URL"),
        ] {
            let error = validate_search_template(template).unwrap_err();
            assert!(error.contains(expected), "{template}: {error}");
        }
        let long = format!("https://search.example/?q=%s&pad={}", "a".repeat(2048));
        assert!(
            validate_search_template(&long)
                .unwrap_err()
                .contains("longer")
        );
        assert!(validate_search_engine_name(" ").is_err());
        assert!(validate_search_engine_name(&"n".repeat(65)).is_err());
        assert!(validate_search_engine_name(&"名".repeat(64)).is_ok());
    }

    #[test]
    fn words_are_encoded_for_the_position_of_the_placeholder() {
        assert_eq!(
            search_url("https://search.example/?q=%s&t=web", " a b/c&d ").as_deref(),
            Some("https://search.example/?q=a+b%2Fc%26d&t=web")
        );
        assert_eq!(
            search_url("https://search.example/find/%s", "a b/c").as_deref(),
            Some("https://search.example/find/a%20b%2Fc")
        );
        assert_eq!(
            search_url("https://search.example/?q=%s", "日本").as_deref(),
            Some("https://search.example/?q=%E6%97%A5%E6%9C%AC")
        );
    }

    #[test]
    fn a_declaration_names_known_engines_and_picks_the_region_default_first() {
        let mut config = SearchEnginesConfig {
            default: Some("one".into()),
            region_defaults: BTreeMap::from([("CN".into(), "two".into())]),
            items: vec![
                engine("one", "https://one.example/?q=%s"),
                engine("two", "https://two.example/s?wd=%s"),
            ],
        };
        assert_eq!(config.validate(), Ok(()));
        assert_eq!(config.first_run_default(Some("CN")), Some("two"));
        assert_eq!(config.first_run_default(Some("DE")), Some("one"));
        assert_eq!(config.first_run_default(None), Some("one"));

        config.region_defaults.insert("cn".into(), "two".into());
        assert!(config.validate().unwrap_err().contains("region code"));
        config.region_defaults.remove("cn");
        config.region_defaults.insert("JP".into(), "three".into());
        assert!(config.validate().unwrap_err().contains("not in items"));
        config.region_defaults.remove("JP");
        config.default = None;
        assert!(
            config
                .validate()
                .unwrap_err()
                .contains("default is required")
        );
        config.default = Some("one".into());
        config
            .items
            .push(engine("one", "https://three.example/?q=%s"));
        assert!(config.validate().unwrap_err().contains("twice"));
        config.items.pop();
        config
            .items
            .push(engine("Three", "https://three.example/?q=%s"));
        assert!(config.validate().unwrap_err().contains("lowercase"));
        config.items.pop();
        config
            .items
            .push(engine("three", "http://three.example/?q=%s"));
        assert!(
            config
                .validate()
                .unwrap_err()
                .contains("`three`: the template must be an https URL")
        );
        assert_eq!(SearchEnginesConfig::default().validate(), Ok(()));
    }
}
