//! The browser's start page: what it shows over a tab at its start, where its search field
//! and tiles go, and its background photo.
//!
//! The photo is re-encoded from decoded pixels into the browser lxapp's user data as
//! `start-page/<sha256-16>.jpg`; `browser-start-page.json` in the app state directory names it
//! with the veil drawn over it.

use lingxia_platform::traits::media_runtime::{CompressImageRequest, ImageInfo};
use lingxia_platform::traits::prelude::*;
use lingxia_service::media::{MediaSource, PickMediaMode, PickMediaRequest, UserChoice};
use lxapp::LxApp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::broadcast;

const STATE_FILE: &str = "browser-start-page.json";
const CURRENT_VERSION: u32 = 1;
const PHOTO_DIR: &str = "start-page";
/// The longest edge of the stored photo.
pub(crate) const MAX_PHOTO_EDGE: u32 = 2560;
/// A picked image larger than this is refused before it is decoded.
pub(crate) const MAX_PHOTO_PIXELS: u64 = 40_000_000;
pub(crate) const MAX_VEIL: f64 = 0.8;
const DEFAULT_VEIL: f64 = 0.35;
const PHOTO_QUALITY: u8 = 85;

// MARK: - The tab under the page

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum DataMode {
    Persistent,
    Ephemeral,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct StartPageState {
    /// The active main tab when it is at its start; `null` otherwise.
    tab_id: Option<String>,
    data_mode: DataMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    focus_token: Option<String>,
}

fn current_state() -> StartPageState {
    let tab_id = lingxia_browser::current_tab()
        .filter(|tab| tab.at_start)
        .map(|tab| tab.tab_id);
    let ephemeral = tab_id
        .as_deref()
        .is_some_and(lingxia_browser::tab_is_ephemeral);
    StartPageState {
        focus_token: tab_id
            .as_deref()
            .and_then(lingxia_browser::start_focus_token),
        tab_id,
        data_mode: if ephemeral {
            DataMode::Ephemeral
        } else {
            DataMode::Persistent
        },
    }
}

/// `tab_id` may be moved by its start page only while it is the active tab and at its start;
/// a page that outlived its tab cannot move another one.
fn require_start_target(
    tab_id: &str,
    active: Option<&str>,
    at_start: bool,
) -> lingxia_error::Result<()> {
    if active == Some(tab_id) && at_start {
        Ok(())
    } else {
        Err(
            lingxia_error::Error::not_found(format!("tab {tab_id} is not showing the start page"))
                .with_reason("staleTarget"),
        )
    }
}

fn require_live_start_target(tab_id: &str) -> lingxia_error::Result<()> {
    let active = lingxia_browser::current_tab().map(|tab| tab.tab_id);
    require_start_target(
        tab_id,
        active.as_deref(),
        lingxia_browser::tab_at_start(tab_id),
    )
}

/// Where typed text goes, classified as the address bar does: an address, or with an engine,
/// a search.
fn navigation_for_input(
    input: &str,
    search_template: Option<&str>,
) -> lingxia_error::Result<String> {
    let response = crate::address_bar::resolve_input_with(
        lingxia_browser::BrowserAddressInputRequest {
            raw_input: input.to_string(),
            trigger: lingxia_browser::BrowserAddressInputTrigger::Submit,
            context: lingxia_browser::BrowserAddressInputContext {
                allow_search_fallback: true,
                ..Default::default()
            },
        },
        || search_template.map(str::to_string),
    );
    match response.navigation {
        Some(navigation) if is_web_url(&navigation.url) => Ok(navigation.url),
        _ => Err(lingxia_error::Error::invalid_arg(match search_template {
            Some(_) => "the input is neither an address nor a search",
            None => "the input is not an address, and no search engine is declared",
        })),
    }
}

/// A tile's URL: `http` or `https` only, never classified, so a bookmarked `javascript:` URL
/// is refused rather than run.
fn tile_url(url: &str) -> lingxia_error::Result<String> {
    let url = url.trim();
    if is_web_url(url) && crate::address_bar::is_valid_explicit_http_url(url) {
        Ok(url.to_string())
    } else {
        Err(lingxia_error::Error::invalid_arg(
            "a start-page tile opens http or https URLs only",
        ))
    }
}

fn is_web_url(url: &str) -> bool {
    matches!(
        lingxia_browser::extract_url_scheme(url.trim()).as_deref(),
        Some("http" | "https")
    )
}

// MARK: - The background photo

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBackground {
    /// Relative to the browser lxapp's user data: `start-page/<name>.jpg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    veil: f64,
}

impl Default for StoredBackground {
    fn default() -> Self {
        Self {
            file: None,
            veil: DEFAULT_VEIL,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredState {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    background: StoredBackground,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackgroundView {
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    veil: f64,
}

/// Where the state file and the photo live.
struct Dirs {
    app_state: PathBuf,
    user_data: PathBuf,
}

impl Dirs {
    fn of(app: &LxApp) -> Self {
        Self {
            app_state: app.app_data_dir(),
            user_data: app.user_data_dir.clone(),
        }
    }

    fn state_file(&self) -> PathBuf {
        lingxia_host_config::app_state_file(&self.app_state, STATE_FILE)
    }
}

fn store_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn background_channel() -> &'static broadcast::Sender<StoredBackground> {
    static CHANNEL: OnceLock<broadcast::Sender<StoredBackground>> = OnceLock::new();
    CHANNEL.get_or_init(|| broadcast::channel(8).0)
}

fn load(dirs: &Dirs) -> StoredState {
    let path = dirs.state_file();
    let Ok(content) = std::fs::read_to_string(&path) else {
        return StoredState::default();
    };
    serde_json::from_str(&content).unwrap_or_else(|error| {
        log::error!(
            "[StartPage] corrupt {}: {error}; starting fresh",
            path.display()
        );
        let _ = std::fs::rename(&path, path.with_extension("json.corrupt"));
        StoredState::default()
    })
}

fn save(dirs: &Dirs, state: &StoredState) -> lingxia_error::Result<()> {
    let path = dirs.state_file();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| lingxia_error::Error::io(format!("mkdir {}: {e}", parent.display())))?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| lingxia_error::Error::internal(format!("JSON Processing Error: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .map_err(|e| lingxia_error::Error::io(format!("write {}: {e}", tmp.display())))?;
    crate::bookmarks::replace_saved_file(&tmp, &path)
}

/// Applies `edit` to the stored background, saves it, deletes a photo it no longer names and
/// tells the watchers.
fn update_background(
    dirs: &Dirs,
    edit: impl FnOnce(&mut StoredBackground),
) -> lingxia_error::Result<StoredBackground> {
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut state = load(dirs);
    let previous = state.background.file.clone();
    edit(&mut state.background);
    state.version = CURRENT_VERSION;
    save(dirs, &state)?;
    if let Some(previous) = previous.filter(|file| state.background.file.as_ref() != Some(file)) {
        let _ = std::fs::remove_file(dirs.user_data.join(previous));
    }
    let _ = background_channel().send(state.background.clone());
    Ok(state.background)
}

fn clamp_veil(veil: f64) -> lingxia_error::Result<f64> {
    if veil.is_finite() {
        Ok(veil.clamp(0.0, MAX_VEIL))
    } else {
        Err(lingxia_error::Error::invalid_arg("veil must be a number"))
    }
}

/// The platform's half of choosing a photo.
trait PhotoSource {
    async fn pick(&self) -> lingxia_error::Result<UserChoice<String>>;
    async fn info(&self, uri: &str) -> lingxia_error::Result<ImageInfo>;
    /// Decodes `uri` and writes it to `request.output_path` as a JPEG within the bounds.
    async fn reencode(&self, request: &CompressImageRequest) -> lingxia_error::Result<PathBuf>;
}

struct PlatformPhotos<'a>(&'a LxApp);

impl PhotoSource for PlatformPhotos<'_> {
    async fn pick(&self) -> lingxia_error::Result<UserChoice<String>> {
        let request = PickMediaRequest {
            max_count: 1,
            mode: PickMediaMode::Images,
            source_types: vec![MediaSource::Album],
            owner: self.0.dialog_owner(),
            ..Default::default()
        };
        let choice = lingxia_service::media::pick_media(&*self.0.platform, request).await?;
        Ok(match choice {
            UserChoice::Chosen(media) => match media.into_iter().next() {
                Some(item) => UserChoice::Chosen(item.uri),
                None => UserChoice::Dismissed,
            },
            UserChoice::Dismissed => UserChoice::Dismissed,
        })
    }

    async fn info(&self, uri: &str) -> lingxia_error::Result<ImageInfo> {
        self.0
            .platform
            .image_info(uri)
            .await
            .map_err(platform_error)
    }

    async fn reencode(&self, request: &CompressImageRequest) -> lingxia_error::Result<PathBuf> {
        self.0
            .platform
            .compress_image(request)
            .await
            .map_err(platform_error)
    }
}

/// The platform's error as the shell's; on Windows they are one type, so this stays generic.
fn platform_error(error: impl Into<lingxia_error::Error>) -> lingxia_error::Error {
    error.into()
}

fn decode_failed(detail: impl std::fmt::Display) -> lingxia_error::Error {
    lingxia_error::Error::invalid_data(format!("the photo could not be decoded: {detail}"))
        .with_reason("imageDecodeFailed")
}

/// Picks a photo, refuses one too large before decoding it, stores its re-encoded pixels under
/// a content name and makes it the background. `None` when the picker was dismissed.
async fn choose_background(
    dirs: &Dirs,
    photos: &impl PhotoSource,
) -> lingxia_error::Result<Option<StoredBackground>> {
    let UserChoice::Chosen(uri) = photos.pick().await? else {
        return Ok(None);
    };
    let info = photos.info(&uri).await.map_err(decode_failed)?;
    if u64::from(info.width) * u64::from(info.height) > MAX_PHOTO_PIXELS {
        return Err(lingxia_error::Error::new(
            lingxia_error::code::QUOTA,
            format!(
                "the photo is {}×{}; at most {} megapixels",
                info.width,
                info.height,
                MAX_PHOTO_PIXELS / 1_000_000
            ),
        )
        .with_reason("imageTooLarge"));
    }
    let dir = dirs.user_data.join(PHOTO_DIR);
    std::fs::create_dir_all(&dir)
        .map_err(|e| lingxia_error::Error::io(format!("mkdir {}: {e}", dir.display())))?;
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let incoming = dir.join(format!(
        ".incoming-{}-{}.jpg",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let request = CompressImageRequest {
        source_uri: uri,
        quality: PHOTO_QUALITY,
        max_width: Some(MAX_PHOTO_EDGE),
        max_height: Some(MAX_PHOTO_EDGE),
        output_path: incoming.clone(),
    };
    let written = match photos.reencode(&request).await {
        Ok(path) => path,
        Err(error) => {
            let _ = std::fs::remove_file(&incoming);
            return Err(decode_failed(error));
        }
    };
    let stored = std::fs::read(&written)
        .map_err(decode_failed)
        .and_then(|bytes| {
            let digest = Sha256::digest(&bytes);
            let name: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
            let file = format!("{PHOTO_DIR}/{name}.jpg");
            std::fs::rename(&written, dirs.user_data.join(&file))
                .map_err(|e| lingxia_error::Error::io(format!("store the photo: {e}")))?;
            Ok(file)
        });
    let file = match stored {
        Ok(file) => file,
        Err(error) => {
            let _ = std::fs::remove_file(&written);
            let _ = std::fs::remove_file(&incoming);
            return Err(error);
        }
    };
    update_background(dirs, |background| background.file = Some(file)).map(Some)
}

fn background_view(app: &LxApp, background: &StoredBackground) -> BackgroundView {
    BackgroundView {
        url: background.file.as_ref().and_then(|file| {
            app.to_uri(&app.user_data_dir.join(file))
                .map(|uri| uri.into_string())
        }),
        veil: background.veil,
    }
}

// MARK: - Routes

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaimInput {
    tab_id: String,
    focus_token: String,
}

#[derive(Debug, Serialize)]
struct ClaimOutput {
    granted: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NavigateInput {
    tab_id: String,
    input: String,
}

#[derive(Debug, Serialize)]
struct UrlOutput {
    url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenInput {
    tab_id: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct TileInput {
    url: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TabOutput {
    tab_id: String,
}

#[derive(Debug, Serialize)]
struct Empty {}

/// Where the control that opened the picker sits, in page points.
#[derive(Debug, Deserialize)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the photo pickers do not place a popover yet")
)]
struct Anchor {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Deserialize)]
struct ChooseInput {
    #[serde(default)]
    anchor: Option<Anchor>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum CanceledStatus {
    Canceled,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum ChooseOutput {
    Chosen(BackgroundView),
    Canceled { status: CanceledStatus },
}

#[derive(Debug, Deserialize)]
struct VeilInput {
    veil: f64,
}

#[derive(Debug, Serialize)]
struct VeilOutput {
    veil: f64,
}

#[lingxia::framework_native(
    "startPage.watch",
    watch,
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn watch_route(
    _app: Arc<LxApp>,
) -> lingxia_error::Result<impl futures::Stream<Item = StartPageState> + Send + 'static> {
    use futures::StreamExt;
    let changes = lingxia_browser::tabs_changes();
    let mut last: Option<StartPageState> = None;
    Ok(crate::state_then_changes((), || Some(()), changes)
        .map(|()| current_state())
        .filter(move |state| {
            let fresh = last.as_ref() != Some(state);
            last = Some(state.clone());
            std::future::ready(fresh)
        }))
}

#[lingxia::framework_native(
    "startPage.claimFocus",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn claim_focus_route(_app: Arc<LxApp>, input: ClaimInput) -> lingxia_error::Result<ClaimOutput> {
    Ok(ClaimOutput {
        granted: lingxia_browser::claim_start_focus(&input.tab_id, &input.focus_token),
    })
}

#[lingxia::framework_native(
    "startPage.navigate",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn navigate_route(_app: Arc<LxApp>, input: NavigateInput) -> lingxia_error::Result<UrlOutput> {
    require_live_start_target(&input.tab_id)?;
    let template = crate::search_engines::default_search_template();
    let url = navigation_for_input(&input.input, template.as_deref())?;
    lingxia_browser::open(&url, Some(&input.tab_id))?;
    Ok(UrlOutput { url })
}

#[lingxia::framework_native(
    "startPage.open",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn open_route(_app: Arc<LxApp>, input: OpenInput) -> lingxia_error::Result<Empty> {
    let url = tile_url(&input.url)?;
    require_live_start_target(&input.tab_id)?;
    lingxia_browser::open(&url, Some(&input.tab_id))?;
    Ok(Empty {})
}

#[lingxia::framework_native(
    "startPage.openInNewTab",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn open_in_new_tab_route(_app: Arc<LxApp>, input: TileInput) -> lingxia_error::Result<TabOutput> {
    let url = tile_url(&input.url)?;
    let tab_id = lingxia_browser::open(&url, None)?;
    Ok(TabOutput { tab_id })
}

#[lingxia::framework_native(
    "startPage.background",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn background_route(app: Arc<LxApp>) -> lingxia_error::Result<BackgroundView> {
    let background = {
        let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
        load(&Dirs::of(&app)).background
    };
    Ok(background_view(&app, &background))
}

#[lingxia::framework_native(
    "startPage.watchBackground",
    watch,
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn watch_background_route(
    app: Arc<LxApp>,
) -> lingxia_error::Result<impl futures::Stream<Item = BackgroundView> + Send + 'static> {
    use futures::StreamExt;
    let changes = background_channel().subscribe();
    let dirs = Dirs::of(&app);
    let read = move || {
        let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
        load(&dirs).background
    };
    let background = read();
    Ok(
        crate::state_then_changes(background, move || Some(read()), changes)
            .map(move |background| background_view(&app, &background)),
    )
}

#[lingxia::framework_native(
    "startPage.chooseBackground",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
async fn choose_background_route(
    app: Arc<LxApp>,
    input: Option<ChooseInput>,
) -> lingxia_error::Result<ChooseOutput> {
    // Placed by the macOS and iPad pickers, which show as a popover over it.
    let _anchor = input.and_then(|input| input.anchor);
    let chosen = choose_background(&Dirs::of(&app), &PlatformPhotos(&app)).await?;
    Ok(choose_output(
        chosen.map(|background| background_view(&app, &background)),
    ))
}

/// A dismissed picker is an answer, not a failure.
fn choose_output(chosen: Option<BackgroundView>) -> ChooseOutput {
    match chosen {
        Some(view) => ChooseOutput::Chosen(view),
        None => ChooseOutput::Canceled {
            status: CanceledStatus::Canceled,
        },
    }
}

#[lingxia::framework_native(
    "startPage.clearBackground",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn clear_background_route(app: Arc<LxApp>) -> lingxia_error::Result<VeilOutput> {
    update_background(&Dirs::of(&app), |background| background.file = None).map(|background| {
        VeilOutput {
            veil: background.veil,
        }
    })
}

#[lingxia::framework_native(
    "startPage.setVeil",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn set_veil_route(app: Arc<LxApp>, input: VeilInput) -> lingxia_error::Result<VeilOutput> {
    let veil = clamp_veil(input.veil)?;
    update_background(&Dirs::of(&app), |background| background.veil = veil).map(|background| {
        VeilOutput {
            veil: background.veil,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::Path;

    #[test]
    fn typed_text_goes_to_an_address_or_the_default_engine() {
        let template = Some("https://search.example/?q=%s");
        assert_eq!(
            navigation_for_input("example.com", template).unwrap(),
            "https://example.com"
        );
        assert_eq!(
            navigation_for_input("rust lang", template).unwrap(),
            "https://search.example/?q=rust+lang"
        );
        assert_eq!(
            navigation_for_input("rust lang", Some("https://search.example/find/%s")).unwrap(),
            "https://search.example/find/rust%20lang"
        );
        let error = navigation_for_input("rust lang", None).unwrap_err();
        assert!(error.is(lingxia_error::code::INVALID_ARG), "{error}");
        // Local files stay out of reach of the start page's field.
        assert!(navigation_for_input("file:///etc/hosts", template).is_err());
    }

    #[test]
    fn only_the_active_tab_at_its_start_can_be_moved() {
        assert!(require_start_target("tab-1", Some("tab-1"), true).is_ok());
        for (active, at_start) in [(Some("tab-2"), true), (Some("tab-1"), false), (None, true)] {
            let error = require_start_target("tab-1", active, at_start).unwrap_err();
            assert!(error.is(lingxia_error::code::NOT_FOUND));
            assert_eq!(error.reason(), Some("staleTarget"));
        }
    }

    #[test]
    fn tiles_open_web_urls_only() {
        assert_eq!(
            tile_url(" https://example.com/a ").unwrap(),
            "https://example.com/a"
        );
        assert!(tile_url("http://example.com").is_ok());
        for url in [
            "javascript:alert(1)",
            "file:///etc/hosts",
            "data:text/html,hi",
            "example.com",
        ] {
            assert!(tile_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn a_dismissed_picker_answers_canceled_and_a_chosen_photo_its_url_and_veil() {
        assert_eq!(
            serde_json::to_value(choose_output(None)).unwrap(),
            serde_json::json!({ "status": "canceled" })
        );
        let chosen = choose_output(Some(BackgroundView {
            url: Some("lx://userdata/start-page/a.jpg".into()),
            veil: 0.4,
        }));
        assert_eq!(
            serde_json::to_value(chosen).unwrap(),
            serde_json::json!({ "url": "lx://userdata/start-page/a.jpg", "veil": 0.4 })
        );
        let input: Option<ChooseInput> = serde_json::from_value(serde_json::json!({
            "anchor": { "x": 1.0, "y": 2.0, "width": 3.0, "height": 4.0 }
        }))
        .unwrap();
        let anchor = input.and_then(|input| input.anchor).unwrap();
        assert_eq!(
            (anchor.x, anchor.y, anchor.width, anchor.height),
            (1.0, 2.0, 3.0, 4.0)
        );
    }

    #[test]
    fn the_veil_is_clamped() {
        assert_eq!(clamp_veil(-1.0).unwrap(), 0.0);
        assert_eq!(clamp_veil(0.5).unwrap(), 0.5);
        assert_eq!(clamp_veil(3.0).unwrap(), MAX_VEIL);
        assert!(clamp_veil(f64::NAN).is_err());
    }

    /// A picker and decoder that answer as told, writing `bytes` as the re-encoded photo.
    struct FakePhotos {
        choice: Option<String>,
        size: (u32, u32),
        decodes: bool,
        /// Writes the output, then reports a failure.
        reencode_fails: bool,
        bytes: Vec<u8>,
        requests: RefCell<Vec<CompressImageRequest>>,
    }

    impl FakePhotos {
        fn picking(bytes: &[u8]) -> Self {
            Self {
                choice: Some("file:///picked.heic".into()),
                size: (4000, 3000),
                decodes: true,
                reencode_fails: false,
                bytes: bytes.to_vec(),
                requests: RefCell::default(),
            }
        }
    }

    impl PhotoSource for FakePhotos {
        async fn pick(&self) -> lingxia_error::Result<UserChoice<String>> {
            Ok(match &self.choice {
                Some(uri) => UserChoice::Chosen(uri.clone()),
                None => UserChoice::Dismissed,
            })
        }

        async fn info(&self, _uri: &str) -> lingxia_error::Result<ImageInfo> {
            if !self.decodes {
                return Err(lingxia_error::Error::invalid_data("not an image"));
            }
            Ok(ImageInfo {
                width: self.size.0,
                height: self.size.1,
                mime_type: None,
            })
        }

        async fn reencode(&self, request: &CompressImageRequest) -> lingxia_error::Result<PathBuf> {
            self.requests.borrow_mut().push(request.clone());
            std::fs::write(&request.output_path, &self.bytes).unwrap();
            if self.reencode_fails {
                return Err(lingxia_error::Error::invalid_data("encoder gave up"));
            }
            Ok(request.output_path.clone())
        }
    }

    fn dirs(root: &Path) -> Dirs {
        Dirs {
            app_state: root.join("data"),
            user_data: root.join("userdata"),
        }
    }

    fn photos_in(dirs: &Dirs) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dirs.user_data.join(PHOTO_DIR))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn run<T>(future: impl std::future::Future<Output = T>) -> T {
        futures::executor::block_on(future)
    }

    #[test]
    fn a_chosen_photo_is_stored_by_its_content_and_replaces_the_last() {
        let root = tempfile::tempdir().unwrap();
        let dirs = dirs(root.path());
        let first = FakePhotos::picking(b"first pixels");
        let stored = run(choose_background(&dirs, &first)).unwrap().unwrap();
        let file = stored.file.clone().unwrap();
        assert!(
            file.starts_with("start-page/") && file.ends_with(".jpg"),
            "{file}"
        );
        assert_eq!(stored.veil, DEFAULT_VEIL);
        let request = first.requests.borrow()[0].clone();
        assert_eq!(
            (request.max_width, request.max_height),
            (Some(MAX_PHOTO_EDGE), Some(MAX_PHOTO_EDGE))
        );
        assert_eq!(photos_in(&dirs), [file.trim_start_matches("start-page/")]);

        let second = run(choose_background(&dirs, &FakePhotos::picking(b"second")))
            .unwrap()
            .unwrap();
        assert_ne!(second.file, stored.file);
        assert_eq!(photos_in(&dirs).len(), 1, "the old photo is removed");
        assert_eq!(
            load(&dirs).background,
            second,
            "the state names the new photo"
        );

        let cleared = update_background(&dirs, |background| background.file = None).unwrap();
        assert_eq!(cleared.file, None);
        assert!(photos_in(&dirs).is_empty());
    }

    #[test]
    fn a_photo_too_large_or_undecodable_is_refused_and_nothing_is_stored() {
        let root = tempfile::tempdir().unwrap();
        let dirs = dirs(root.path());
        let mut huge = FakePhotos::picking(b"x");
        huge.size = (10_000, 5_000);
        let error = run(choose_background(&dirs, &huge)).unwrap_err();
        assert!(error.is(lingxia_error::code::QUOTA), "{error}");
        assert_eq!(error.reason(), Some("imageTooLarge"));
        assert!(huge.requests.borrow().is_empty(), "refused before decoding");

        let mut corrupt = FakePhotos::picking(b"x");
        corrupt.decodes = false;
        let error = run(choose_background(&dirs, &corrupt)).unwrap_err();
        assert!(error.is(lingxia_error::code::INVALID_DATA), "{error}");
        assert_eq!(error.reason(), Some("imageDecodeFailed"));

        let mut half_written = FakePhotos::picking(b"x");
        half_written.reencode_fails = true;
        let error = run(choose_background(&dirs, &half_written)).unwrap_err();
        assert_eq!(error.reason(), Some("imageDecodeFailed"));
        assert!(photos_in(&dirs).is_empty(), "no temporary file is left");

        let mut dismissed = FakePhotos::picking(b"x");
        dismissed.choice = None;
        assert_eq!(run(choose_background(&dirs, &dismissed)).unwrap(), None);
        assert!(photos_in(&dirs).is_empty());
        assert_eq!(load(&dirs).background, StoredBackground::default());
    }
}
