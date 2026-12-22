//! Ordered, mixed sidebar Pins and cached site icons, exposed to trusted control surfaces.
use lingxia_platform::traits::prelude::*;
use lingxia_shell::{MAX_SHELL_PINS, ShellPin, ShellPinTarget};
use lxapp::LxApp;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::sync::broadcast;

/// A full sidebar, as a code a caller can branch on.
///
/// Every other rejection here is a programming error the caller cannot act on,
/// but this one is ordinary: the person pinned one thing too many. A caller
/// that must say so in its own language needs to recognise it without matching
/// this crate's English prose, so it travels as a code with the limit in
/// `data` rather than as a sentence.
pub const SHELL_PIN_LIMIT_CODE: &str = "SHELL_PIN_LIMIT";

/// Map a Pin mutation failure, giving the full-sidebar case its own code.
pub(crate) fn map_pin_error(error: lingxia_shell::ShellError) -> lingxia_error::Error {
    match error {
        lingxia_shell::ShellError::LimitReached { max } => lingxia_error::Error::new(
            SHELL_PIN_LIMIT_CODE,
            format!("the sidebar holds {max} Pins"),
        )
        .with_data(serde_json::json!({ "max": max })),
        lingxia_shell::ShellError::InvalidState(_) => {
            lingxia_error::Error::invalid_arg(error.to_string())
        }
        other => lingxia_error::Error::internal(other.to_string()),
    }
}

fn pins_broadcast() -> &'static broadcast::Sender<()> {
    static TX: OnceLock<broadcast::Sender<()>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, _) = broadcast::channel(32);
        let sender = tx.clone();
        lingxia_shell::add_pins_change_listener(Arc::new(move || {
            let _ = sender.send(());
        }));
        tx
    })
}

#[derive(serde::Deserialize)]
struct ReorderPinsInput {
    items: Vec<ShellPin>,
}

#[derive(serde::Deserialize)]
struct PinSiteInput {
    url: String,
    #[serde(default)]
    title: Option<String>,
}

#[derive(serde::Deserialize)]
struct UpdateSitePinInput {
    id: String,
    title: String,
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum UnpinInput {
    Lxapp { key: String },
    Site { id: String },
}

/// The sidebar's Pins and how many it holds.
///
/// The budget is shared with pinned lxapps, so a caller cannot derive the room
/// it has left from its own rows, and hard-coding the total would copy a
/// constant that lives here.
#[derive(Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ShellPins {
    items: Vec<ShellPin>,
    max: usize,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PinSiteOutput {
    item: ShellPin,
    items: Vec<ShellPin>,
    max: usize,
}

fn shell_pins() -> lingxia_error::Result<ShellPins> {
    Ok(ShellPins {
        items: lingxia_shell::pins()
            .map_err(|error| lingxia_error::Error::internal(error.to_string()))?,
        max: MAX_SHELL_PINS,
    })
}

#[lingxia::framework_native("shell.pins", audience = "control-app-or-surface")]
fn pins(_app: Arc<LxApp>) -> lingxia_error::Result<ShellPins> {
    shell_pins()
}

#[lingxia::framework_native("shell.watchPins", watch, audience = "control-app-or-surface")]
fn watch_pins(
    _app: Arc<LxApp>,
) -> lingxia_error::Result<impl futures::Stream<Item = ShellPins> + Send + 'static> {
    use futures::StreamExt;
    let changes = pins_broadcast().subscribe();
    let mut last: Option<ShellPins> = None;
    Ok(crate::state_then_changes((), || Some(()), changes)
        .filter_map(|()| std::future::ready(shell_pins().ok()))
        .filter(move |state| {
            let fresh = last.as_ref() != Some(state);
            last = Some(state.clone());
            std::future::ready(fresh)
        }))
}

#[lingxia::framework_native("shell.pinSite", audience = "control-app-or-surface")]
fn pin_site(_app: Arc<LxApp>, input: PinSiteInput) -> lingxia_error::Result<PinSiteOutput> {
    let (item, _) =
        lingxia_shell::pin_site(&input.url, input.title.as_deref()).map_err(map_pin_error)?;
    let snapshot = shell_pins()?;
    Ok(PinSiteOutput {
        item,
        items: snapshot.items,
        max: snapshot.max,
    })
}

#[lingxia::framework_native("shell.updateSitePin", audience = "control-app-or-surface")]
fn update_site_pin(
    _app: Arc<LxApp>,
    input: UpdateSitePinInput,
) -> lingxia_error::Result<PinSiteOutput> {
    let (item, _) =
        lingxia_shell::update_site_pin(&input.id, &input.title).map_err(map_pin_error)?;
    let snapshot = shell_pins()?;
    Ok(PinSiteOutput {
        item,
        items: snapshot.items,
        max: snapshot.max,
    })
}

#[lingxia::framework_native("shell.unpin", audience = "control-app-or-surface")]
fn unpin(_app: Arc<LxApp>, input: UnpinInput) -> lingxia_error::Result<ShellPins> {
    match input {
        UnpinInput::Lxapp { key } => {
            lingxia_shell::set_pinned(ShellPinTarget::Lxapp { key }, false)
                .map_err(map_pin_error)?;
        }
        UnpinInput::Site { id } => {
            lingxia_shell::unpin_site_id(&id).map_err(map_pin_error)?;
        }
    }
    shell_pins()
}

#[lingxia::framework_native("shell.reorderPins", audience = "control-app-or-surface")]
fn reorder_pins(_app: Arc<LxApp>, input: ReorderPinsInput) -> lingxia_error::Result<ShellPins> {
    lingxia_shell::reorder_pins(input.items).map_err(map_pin_error)?;
    shell_pins()
}

fn favicon_change_listener() -> &'static OnceLock<Box<dyn Fn() + Send + Sync>> {
    static LISTENER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
    &LISTENER
}

pub fn set_site_favicon_change_listener(listener: Box<dyn Fn() + Send + Sync>) {
    let _ = favicon_change_listener().set(listener);
}

fn notify_favicon_changed() {
    if let Some(listener) = favicon_change_listener().get() {
        listener();
    }
}

pub fn site_favicon_path(url: &str) -> Option<String> {
    let runtime = lxapp::get_platform()?;
    let notify = Arc::new(notify_favicon_changed);
    lingxia_service::favicon::cached_or_request(
        &runtime.app_cache_dir(),
        url,
        lingxia_browser::network(),
        notify,
    )
    .map(|path| path.to_string_lossy().into_owned())
}

pub fn store_site_favicon(url: &str, bytes: &[u8]) -> bool {
    let Some(runtime) = lxapp::get_platform() else {
        return false;
    };
    let stored =
        lingxia_service::favicon::store_for_url(&runtime.app_cache_dir(), url, bytes).is_some();
    if stored {
        notify_favicon_changed();
    }
    stored
}

/// One call covers a screenful of rows; more is a caller bug, not a bigger page.
const MAX_SITE_ICON_URLS: usize = 400;
const SITE_ICON_DIR: &str = "site-icons";

#[derive(serde::Deserialize)]
struct SiteIconsInput {
    urls: Vec<String>,
}

/// Each asked-for page URL whose site has a cached icon the View can draw, as an `lx://usercache` URI.
#[derive(serde::Serialize)]
struct SiteIcons {
    icons: HashMap<String, String>,
}

/// Copies a cached PNG or JPEG icon into `dir`, refreshing an older copy; `<image>` decodes no other format.
fn copy_icon(source: &Path, dir: &Path) -> Option<PathBuf> {
    let extension = source.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(extension.as_str(), "png" | "jpg" | "jpeg") {
        return None;
    }
    let target = dir.join(source.file_name()?);
    let modified = |path: &Path| path.metadata().and_then(|meta| meta.modified()).ok();
    if modified(&target).is_none() || modified(&target) < modified(source) {
        std::fs::create_dir_all(dir).ok()?;
        std::fs::copy(source, &target).ok()?;
    }
    Some(target)
}

fn site_icons_for(
    urls: Vec<String>,
    cached: impl Fn(&str) -> Option<PathBuf>,
    publish: impl Fn(&Path) -> Option<String>,
) -> lingxia_error::Result<HashMap<String, String>> {
    if urls.len() > MAX_SITE_ICON_URLS {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "shell.siteIcons takes at most {MAX_SITE_ICON_URLS} urls"
        )));
    }
    Ok(urls
        .into_iter()
        .filter_map(|url| {
            let icon = publish(&cached(&url)?)?;
            Some((url, icon))
        })
        .collect())
}

/// Reads the icon cache only: icons arrive there from the tab's WebView, which already goes through the
/// browser's proxy, so this route never opens a connection of its own.
#[lingxia::framework_native("shell.siteIcons", audience = "control-surface-only")]
fn site_icons(app: Arc<LxApp>, input: SiteIconsInput) -> lingxia_error::Result<SiteIcons> {
    let Some(cache_root) = lxapp::get_platform().map(|runtime| runtime.app_cache_dir()) else {
        return Ok(SiteIcons {
            icons: HashMap::new(),
        });
    };
    let dir = app.user_cache_dir.join(SITE_ICON_DIR);
    let icons = site_icons_for(
        input.urls,
        |url| lingxia_service::favicon::cached(&cache_root, url),
        |source| {
            app.to_uri(&copy_icon(source, &dir)?)
                .map(|uri| uri.into_string())
        },
    )?;
    Ok(SiteIcons { icons })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_sidebar_is_a_code_and_a_number_not_a_sentence() {
        let error = map_pin_error(lingxia_shell::ShellError::LimitReached { max: 8 });
        assert_eq!(error.code(), SHELL_PIN_LIMIT_CODE);
        assert_eq!(error.data().and_then(|data| data["max"].as_u64()), Some(8));
        // Everything else stays an ordinary failure the caller cannot act on.
        assert!(
            map_pin_error(lingxia_shell::ShellError::InvalidState("x".into()))
                .is(lingxia_error::code::INVALID_ARG)
        );
    }

    #[test]
    fn site_icons_refuse_more_urls_than_a_screenful() {
        let urls = vec!["https://a.example/".to_string(); MAX_SITE_ICON_URLS + 1];
        let result = site_icons_for(urls, |_| panic!("not looked up"), |_| None);
        assert!(matches!(result, Err(error) if error.is(lingxia_error::code::INVALID_ARG)));
    }

    #[test]
    fn site_icons_map_each_cached_drawable_icon_to_its_url() {
        let cache = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let png = cache.path().join("a.png");
        let ico = cache.path().join("b.ico");
        std::fs::write(&png, b"png").unwrap();
        std::fs::write(&ico, b"ico").unwrap();
        let cached = |url: &str| match url {
            "https://a.example/page" => Some(png.clone()),
            "https://b.example/" => Some(ico.clone()),
            _ => None,
        };
        let urls = [
            "https://a.example/page",
            "https://b.example/",
            "https://c.example/",
        ]
        .map(String::from)
        .to_vec();
        let icons = site_icons_for(urls, cached, |source| {
            copy_icon(source, out.path()).map(|target| target.display().to_string())
        })
        .unwrap();

        // Only the PNG is drawable; the ICO and the uncached site keep their monograms.
        let copied = out.path().join("a.png");
        assert_eq!(icons.len(), 1);
        assert_eq!(
            icons["https://a.example/page"],
            copied.display().to_string()
        );
        assert_eq!(std::fs::read(copied).unwrap(), b"png");
    }
}
