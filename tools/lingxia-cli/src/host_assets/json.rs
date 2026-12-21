use crate::config::{HOST_CONFIG_FILE, LingXiaConfig, ResolvedEnv, UpdateSigningConfig};
use anyhow::{Result, anyhow};
use colored::Colorize;
use std::collections::{BTreeMap, HashMap};

use super::bundles::PreparedResourceBundle;
use super::icons::{
    PreparedAppUiIcon, rewrite_app_ui_icon_paths, rewrite_windows_app_ui_icon_paths,
};
use super::ui::effective_ui_config;

/// Build the runtime `app.json` for the host app.
///
/// `resolved_env` is the build environment:
/// - `lingxiaServer` is the build-selected default URL.
/// - `lingxiaServers` retains every configured env so a prod build can switch.
/// - `lingxiaId` is emitted verbatim (env-independent).
/// - `env` is always emitted (defaults to `prod`).
/// - `appLinks.hosts` is the build-env list. Signing reads this list.
/// - `appLinks.hostsByEnv` retains every configured env, like `lingxiaServers`.
#[cfg(test)]
pub(super) fn build_app_json_from_config(
    config: &LingXiaConfig,
    home_bundle: Option<&PreparedResourceBundle>,
    dev_ws_url: Option<&str>,
    resolved_env: &ResolvedEnv,
) -> Result<String> {
    build_app_json_from_config_with_pairing(config, home_bundle, dev_ws_url, None, resolved_env)
}

pub(super) fn build_app_json_from_config_with_pairing(
    config: &LingXiaConfig,
    home_bundle: Option<&PreparedResourceBundle>,
    dev_ws_url: Option<&str>,
    dev_pairing: Option<&lingxia_host_config::DevPairingConfig>,
    resolved_env: &ResolvedEnv,
) -> Result<String> {
    let app = config
        .app
        .as_ref()
        .ok_or_else(|| anyhow!("Missing app settings in {}", HOST_CONFIG_FILE))?;
    let lingxia_server = resolved_env.lingxia_server.as_str();

    let mut obj = serde_json::Map::new();
    obj.insert(
        "productName".to_string(),
        serde_json::json!(app.product_name),
    );
    if !app.product_names.is_empty() {
        obj.insert(
            "productNames".to_string(),
            serde_json::to_value(&app.product_names)?,
        );
    }
    let dev_session = dev_ws_url.is_some_and(|url| !url.trim().is_empty()) || dev_pairing.is_some();
    if dev_session {
        // A dev session's lxapps carry the pseudo-languages; the host must let a preference for one through.
        let mut languages = app.product_languages();
        languages.extend(lingxia_i18n::pseudo::TAGS.map(String::from));
        obj.insert("languages".to_string(), serde_json::json!(languages));
    } else if !app.languages.is_empty() {
        obj.insert("languages".to_string(), serde_json::json!(app.languages));
    }
    obj.insert(
        "productVersion".to_string(),
        serde_json::json!(app.product_version),
    );

    if !lingxia_server.is_empty() {
        obj.insert(
            "lingxiaServer".to_string(),
            serde_json::json!(lingxia_server),
        );
    }
    if let Some(servers) = switchable_lingxia_servers(config) {
        obj.insert("lingxiaServers".to_string(), servers);
    }
    if let Some(lingxia_id) = app.lingxia_id.as_deref().filter(|s| !s.is_empty()) {
        // Verbatim: the env suffix is package-id only, never lingxiaId.
        obj.insert("lingxiaId".to_string(), serde_json::json!(lingxia_id));
    }
    if let Some(windows_app_id) = config.resolved_windows_app_id(resolved_env)? {
        obj.insert(
            "windowsAppId".to_string(),
            serde_json::json!(windows_app_id),
        );
    }
    obj.insert(
        "env".to_string(),
        serde_json::json!(resolved_env.version.as_str()),
    );

    if let Some(home_bundle) = home_bundle {
        let home_app_id = app.home_app_id.as_deref().ok_or_else(|| {
            anyhow!("prepared a control lxapp bundle but app.controlAppId is not configured")
        })?;
        obj.insert("homeAppId".to_string(), serde_json::json!(home_app_id));
        obj.insert(
            "homeAppVersion".to_string(),
            serde_json::json!(home_bundle.version.as_str()),
        );
    }
    if let Some(browser) = config.browser.as_ref() {
        obj.insert(
            "browser".to_string(),
            serde_json::json!({
                "bookmarks": browser.bookmarks,
                "systemPages": config.browser_system_pages_enabled(),
                "searchEngines": browser.search_engines,
            }),
        );
    }
    if let Some(dev_ws_url) = dev_ws_url.map(str::trim).filter(|value| !value.is_empty()) {
        set_dev_urls(&mut obj, dev_ws_url);
    }
    if let Some(pairing) = dev_pairing {
        obj.insert("devPairing".to_string(), serde_json::to_value(pairing)?);
    }
    if let Some(app_links) = app_links_json(config, resolved_env) {
        obj.insert("appLinks".to_string(), app_links);
    }
    if let Some(capabilities) = config.capabilities.as_ref() {
        obj.insert(
            "capabilities".to_string(),
            serde_json::to_value(capabilities)?,
        );
    }
    if let Some(theme) = config.theme.as_ref().and_then(|theme| theme.runtime()) {
        obj.insert("theme".to_string(), serde_json::to_value(theme)?);
    }
    if let Some(destination) = config.settings_destination.as_ref() {
        obj.insert(
            "settingsDestination".to_string(),
            serde_json::to_value(destination)?,
        );
    }
    // Only the minimum-hold time reaches the runtime: the images and colors are
    // platform resources, and the upper bound is a framework constant.
    if let Some(splash) = config.splash.as_ref() {
        obj.insert(
            "splash".to_string(),
            serde_json::json!({ "minDuration": splash.min_duration }),
        );
    }

    if let Some(update) = config.update.as_ref() {
        update.validate()?;
        warn_missing_store_listing_ids(config, update);
        if !update.trusted_public_keys.is_empty() {
            obj.insert(
                "updateTrustedPublicKeys".to_string(),
                serde_json::json!(update.trusted_public_keys),
            );
        }
        if let Some(channel) = update.channel {
            obj.insert("updateChannel".to_string(), serde_json::to_value(channel)?);
        }
        if !update.platforms.is_empty() {
            obj.insert(
                "updateChannels".to_string(),
                serde_json::to_value(&update.platforms)?,
            );
        }
        if let Some(secs) = update.check_interval_secs()? {
            obj.insert(
                "updateCheckIntervalSecs".to_string(),
                serde_json::json!(secs),
            );
        }
    }

    let guest_network: BTreeMap<&str, &Vec<String>> = config
        .resources
        .iter()
        .flat_map(|resources| &resources.bundles)
        .filter_map(|bundle| {
            let permissions = bundle.permissions.as_ref()?;
            Some((bundle.app_id.trim(), &permissions.network))
        })
        .collect();
    if !guest_network.is_empty() {
        obj.insert(
            "guestNetwork".to_string(),
            serde_json::to_value(guest_network)?,
        );
    }

    let store_listing_ids = store_listing_ids_from_config(config);
    if !store_listing_ids.is_empty() {
        obj.insert(
            "storeListingIds".to_string(),
            serde_json::to_value(store_listing_ids)?,
        );
    }

    Ok(serde_json::to_string_pretty(&serde_json::Value::Object(
        obj,
    ))?)
}

fn app_links_json(config: &LingXiaConfig, resolved_env: &ResolvedEnv) -> Option<serde_json::Value> {
    use crate::config::AppLinkHosts;

    let hosts = &config.app_links.as_ref()?.hosts;
    let mut by_env = serde_json::Map::new();
    let mut insert = |key: &str, list: &[String]| {
        let list: Vec<&str> = list
            .iter()
            .map(|host| host.trim())
            .filter(|host| !host.is_empty())
            .collect();
        if !list.is_empty() {
            by_env.insert(key.to_string(), serde_json::json!(list));
        }
    };
    match hosts {
        AppLinkHosts::Single(list) => {
            insert("dev", list);
            insert("prod", list);
        }
        AppLinkHosts::PerEnv(per) => {
            if let Some(dev) = per.dev.as_deref() {
                insert("dev", dev);
            }
            if let Some(prod) = per.prod.as_deref() {
                insert("prod", prod);
            }
        }
    }
    if resolved_env.app_link_hosts.is_empty() && by_env.is_empty() {
        return None;
    }
    let mut links = serde_json::Map::new();
    if !resolved_env.app_link_hosts.is_empty() {
        links.insert(
            "hosts".to_string(),
            serde_json::json!(resolved_env.app_link_hosts),
        );
    }
    if !by_env.is_empty() {
        links.insert("hostsByEnv".to_string(), serde_json::Value::Object(by_env));
    }
    Some(serde_json::Value::Object(links))
}

fn switchable_lingxia_servers(config: &LingXiaConfig) -> Option<serde_json::Value> {
    use crate::config::LingxiaServer;

    let server = config.app.as_ref()?.lingxia_server.as_ref()?;
    let mut map = serde_json::Map::new();
    let mut insert = |key: &str, url: &str| {
        let url = url.trim();
        if !url.is_empty() {
            map.insert(key.to_string(), serde_json::json!(url));
        }
    };
    match server {
        LingxiaServer::Single(url) => {
            insert("dev", url);
            insert("prod", url);
        }
        LingxiaServer::PerEnv(per) => {
            if let Some(dev) = per.dev.as_deref() {
                insert("dev", dev);
            }
            if let Some(prod) = per.prod.as_deref() {
                insert("prod", prod);
            }
        }
    }
    (!map.is_empty()).then_some(serde_json::Value::Object(map))
}

/// Platforms whose store listing cannot be opened at runtime: the channel
/// resolves to `store` but no listing id is configured. Android and Harmony
/// address the listing by package / bundle name, so they never appear here.
pub(super) fn store_platforms_missing_listing_id(
    app_platforms: &[String],
    update: &UpdateSigningConfig,
    listing_ids: &HashMap<String, String>,
) -> Vec<String> {
    use lingxia_host_config::update::{UpdateChannel, resolve_update_channel};

    app_platforms
        .iter()
        .filter(|platform| matches!(platform.as_str(), "ios" | "macos" | "windows"))
        .filter(|platform| {
            resolve_update_channel(update.channel, &update.platforms, platform)
                == UpdateChannel::Store
        })
        .filter(|platform| !listing_ids.contains_key(platform.as_str()))
        .cloned()
        .collect()
}

fn warn_missing_store_listing_ids(config: &LingXiaConfig, update: &UpdateSigningConfig) {
    let app_platforms = config
        .app
        .as_ref()
        .map(|app| app.platforms.as_slice())
        .unwrap_or(&[]);
    let listing_ids = store_listing_ids_from_config(config);
    for platform in store_platforms_missing_listing_id(app_platforms, update, &listing_ids) {
        eprintln!(
            "{}: {platform} uses update channel `store` but {platform}.store.appId is not set; the update prompt will have no listing to open",
            "warning".yellow().bold()
        );
    }
}

/// Numeric / Partner-Center listing ids used to open the store page.
/// Android Play uses the running package name, so it is not baked here.
fn store_listing_ids_from_config(config: &LingXiaConfig) -> HashMap<String, String> {
    let mut ids = HashMap::new();
    let mut push = |platform: &str, id: Option<&str>| {
        if let Some(id) = id.map(str::trim).filter(|id| !id.is_empty()) {
            ids.insert(platform.to_string(), id.to_string());
        }
    };
    push(
        "ios",
        config
            .ios
            .as_ref()
            .and_then(|cfg| cfg.store.as_ref())
            .and_then(|store| store.app_id.as_deref()),
    );
    push(
        "macos",
        config
            .macos
            .as_ref()
            .and_then(|cfg| cfg.store.as_ref())
            .and_then(|store| store.app_id.as_deref()),
    );
    push(
        "windows",
        config
            .windows
            .as_ref()
            .and_then(|cfg| cfg.store.as_ref())
            .map(|store| store.app_id.as_str()),
    );
    push(
        "harmony",
        config
            .harmony
            .as_ref()
            .and_then(|cfg| cfg.store.as_ref())
            .map(|store| store.app_id.as_str()),
    );
    ids
}

pub(crate) fn set_dev_urls(obj: &mut serde_json::Map<String, serde_json::Value>, dev_ws_url: &str) {
    obj.insert("devWsUrl".to_string(), serde_json::json!(dev_ws_url));
    if let Some(dev_bundle_base_url) = dev_bundle_base_url(dev_ws_url) {
        obj.insert(
            "devBundleBaseUrl".to_string(),
            serde_json::json!(dev_bundle_base_url),
        );
    }
}

fn dev_bundle_base_url(dev_ws_url: &str) -> Option<String> {
    let rest = dev_ws_url
        .strip_prefix("ws://")
        .or_else(|| dev_ws_url.strip_prefix("wss://"))?;
    let scheme = if dev_ws_url.starts_with("wss://") {
        "https"
    } else {
        "http"
    };
    let (authority_and_path, query) = rest
        .split_once('?')
        .map(|(base, query)| (base, Some(query)))
        .unwrap_or((rest, None));
    let authority = authority_and_path
        .split('/')
        .next()
        .filter(|authority| !authority.is_empty())?;
    let mut url = format!("{scheme}://{authority}/__lingxia/dev");
    if let Some(query) = query.filter(|query| !query.is_empty()) {
        url.push('?');
        url.push_str(query);
    }
    Some(url)
}

pub(super) fn build_ui_json_from_config(
    config: &LingXiaConfig,
    app_ui_icons: &[PreparedAppUiIcon],
    platform: &str,
) -> Result<Option<String>> {
    let Some(ui) = effective_ui_config(config, Some(platform))? else {
        return Ok(None);
    };
    let mut rewritten = ui;
    if !app_ui_icons.is_empty() {
        let by_source = app_ui_icons
            .iter()
            .map(|icon| (icon.source_path.as_str(), icon.relative_path.as_str()))
            .collect::<HashMap<_, _>>();
        rewrite_app_ui_icon_paths(&mut rewritten, &by_source)?;
    }
    Ok(Some(serde_json::to_string_pretty(&rewritten)?))
}

pub(super) fn build_windows_ui_json_from_config(
    config: &LingXiaConfig,
    app_ui_icons: &[PreparedAppUiIcon],
) -> Result<Option<String>> {
    let Some(ui) = effective_ui_config(config, Some("windows"))? else {
        return Ok(None);
    };
    let mut rewritten = ui;
    if !app_ui_icons.is_empty() {
        let by_source = app_ui_icons
            .iter()
            .map(|icon| {
                (
                    icon.source_path.as_str(),
                    icon.windows_relative_path.as_str(),
                )
            })
            .collect::<HashMap<_, _>>();
        rewrite_windows_app_ui_icon_paths(&mut rewritten, &by_source)?;
    }
    Ok(Some(serde_json::to_string_pretty(&rewritten)?))
}

#[cfg(test)]
mod tests {
    use super::dev_bundle_base_url;

    #[test]
    fn dev_bundle_base_url_preserves_auth_after_the_http_path() {
        assert_eq!(
            dev_bundle_base_url("ws://127.0.0.1:39000").as_deref(),
            Some("http://127.0.0.1:39000/__lingxia/dev")
        );
        assert_eq!(
            dev_bundle_base_url("ws://192.168.1.20:39000/?token=abc").as_deref(),
            Some("http://192.168.1.20:39000/__lingxia/dev?token=abc")
        );
    }
}
