use lingxia_error::Error;
use std::future::Future;
use std::path::Path;

/// A store-channel update to offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreUpdateInfo {
    pub version: String,
    pub size: Option<u64>,
    pub release_notes: Option<Vec<String>>,
    /// The store listing; `None` when this build has none configured.
    pub store_url: Option<String>,
}

impl StoreUpdateInfo {
    /// The prompt JSON the SDKs take. `openStore` tells the ready card to open
    /// the marketplace instead of installing a downloaded package.
    pub fn to_native_json(&self) -> String {
        serde_json::json!({
            "version": self.version,
            "size": self.size,
            "releaseNotes": self.release_notes,
            "openStore": true,
            "storeUrl": self.store_url,
        })
        .to_string()
    }

    /// The listing URL, blank treated as absent.
    pub fn listing_url(&self) -> Option<String> {
        self.store_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_string)
    }
}

/// How a store prompt was handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorePrompt {
    Shown,
    /// The platform has no prompt of its own; the runtime asks instead.
    UseRuntimeDialog,
}

/// Offering a store-delivered update. A listing that cannot be opened and a
/// prompt that did not show are errors.
pub trait StoreUpdate: Send + Sync + 'static {
    fn open_store_listing(
        &self,
        update: &StoreUpdateInfo,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    /// A "new version — open the store" prompt; confirming opens the listing.
    fn present_store_prompt(
        &self,
        update: &StoreUpdateInfo,
    ) -> impl Future<Output = Result<StorePrompt, Error>> + Send;
}

pub trait UpdateService: Send + Sync + 'static {
    /// Whether this platform installs host-app updates itself (download +
    /// in-place install/relaunch). Store-delivered platforms (iOS App Store,
    /// HarmonyOS AppGallery) return `false`: they must update through the
    /// store, so the update flow never downloads or self-installs there.
    fn self_update_supported(&self) -> bool;

    /// Whether this process was installed by a platform store (Play, App
    /// Store, MAS, Microsoft Store, AppGallery). Store-installed binaries
    /// never self-update, even when this build's yaml still says `direct`.
    fn installed_from_store(&self) -> bool;

    /// Requests installation of an application update from a local package file.
    ///
    /// This starts the platform-specific apply flow and returns once the request
    /// is handed off to the updater helper.
    ///
    /// # Arguments
    /// * `package_path` - Local, readable update package path (e.g. .apk on Android)
    /// * `info_json` - Prompt metadata `{version, releaseNotes}` shown in the
    ///   dismissible "ready to update" prompt.
    ///
    /// # Platform Support / Notes
    /// - Android: Shows the post-download "ready to install" prompt (with
    ///   release notes), then launches the system installer on confirm.
    ///   Requires `REQUEST_INSTALL_PACKAGES` and a `FileProvider` for APK sharing.
    /// - macOS: Stages a prepared `.zip` or `.app` update, shows the
    ///   "ready to update" callout, and relaunches on the user's click.
    /// - iOS: Not supported (App Store only).
    /// - HarmonyOS: Not implemented (returns error).
    fn install_update(&self, package_path: &Path, info_json: &str) -> Result<(), Error>;
}

/// `storeUrl` from the prompt JSON, for the paths that only hold the JSON.
#[allow(dead_code)]
pub(crate) fn store_url_in_update_info(info_json: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(info_json)
        .ok()
        .and_then(|value| {
            value
                .get("storeUrl")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_prompt_json_keeps_its_keys() {
        let info = StoreUpdateInfo {
            version: "1.2.0".into(),
            size: Some(10),
            release_notes: Some(vec!["Fixes".into()]),
            store_url: Some(" https://store/app ".into()),
        };
        let json: serde_json::Value = serde_json::from_str(&info.to_native_json()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "version": "1.2.0",
                "size": 10,
                "releaseNotes": ["Fixes"],
                "openStore": true,
                "storeUrl": " https://store/app ",
            })
        );
        assert_eq!(info.listing_url().as_deref(), Some("https://store/app"));
        let blank = StoreUpdateInfo {
            store_url: Some("  ".into()),
            ..info
        };
        assert_eq!(blank.listing_url(), None);
    }
}
