//! Why a plugin did not install, as the person who starts it reads it. What went wrong inside goes
//! to the log.

use lingxia_error::Error;
use std::fmt::Display;

/// Data of an error for a newest version outside the declared range: that version. For a host that
/// says what to do about it, not for lxapps.
pub const NEWEST_VERSION: &str = "newestVersion";
/// Data of an error for a signature that is missing or not trusted. For hosts as well.
pub const SIGNATURE: &str = "signature";

pub fn could_not_download(plugin_id: &str) -> Error {
    Error::network(format!(
        "Could not download the plugin {plugin_id}. Check the network connection, then try again."
    ))
}

/// `exact` is the version the declaration pins, if it does.
pub fn not_released(plugin_id: &str, exact: Option<&dyn Display>) -> Error {
    Error::not_found(match exact {
        Some(version) => format!("The server has no version {version} of the plugin {plugin_id}."),
        None => format!("The server has no released version of the plugin {plugin_id}."),
    })
}

pub fn out_of_range(plugin_id: &str, newest: &dyn Display, range: &dyn Display) -> Error {
    Error::not_found(format!(
        "The newest version of the plugin {plugin_id} is {newest}, but this app asks for {range}."
    ))
    .with_data(serde_json::json!({ NEWEST_VERSION: newest.to_string() }))
}

pub fn needs_newer_runtime(
    plugin_id: &str,
    version: &str,
    needed: &dyn Display,
    here: &dyn Display,
) -> Error {
    crate::error::requires_runtime_upgrade(format!(
        "The plugin {plugin_id} {version} needs LingXia {needed} or later; this app has {here}."
    ))
}

pub fn untrusted(plugin_id: &str, version: &str) -> Error {
    Error::invalid_data(format!(
        "The plugin {plugin_id} {version} was not installed: its signature is missing or not from \
         a publisher this app trusts."
    ))
    .with_data(serde_json::json!({ SIGNATURE: "untrusted" }))
}

pub fn damaged(plugin_id: &str, version: &str) -> Error {
    Error::invalid_data(format!(
        "The plugin {plugin_id} {version} was not installed: the download is damaged."
    ))
}
