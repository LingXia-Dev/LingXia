//! An image of a page on the clipboard, for an engine that cannot put it there itself.

use base64::Engine;

#[cfg(any(target_os = "android", target_env = "ohos"))]
const LARGEST_IMAGE: u64 = 64 << 20;

/// Fetches the image the way the browser's downloads go, and puts it on the clipboard.
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(crate) fn copy_image(
    url: &str,
    user_agent: Option<String>,
    page_url: Option<String>,
    cookie: Option<String>,
) -> Result<(), lingxia_error::Error> {
    use lingxia_platform::traits::clipboard::ClipboardWrite;
    use lingxia_platform::traits::prelude::*;

    static COPIES: Copies = Copies::new();
    // Held from the look at what is newer until the clipboard has the image.
    static CLIPBOARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    let owner = crate::tabs::ensure_browser_lxapp()?;
    // The clipboard reads the file whenever someone pastes: it stays until the next image.
    let root = owner.platform.app_cache_dir().join("browser-clipboard");
    let source = lingxia_transfer::runtime::DownloadSource {
        url: url.to_string(),
        user_agent,
        source_page_url: page_url,
        cookie,
        ..Default::default()
    };
    let copy = COPIES.begin();
    rong::RongExecutor::global().spawn(async move {
        let dir = root.join(&copy.name);
        let copied = async {
            let image = fetch_image(source, &dir).await?;
            let _clipboard = CLIPBOARD.lock().await;
            if COPIES.is_late(&copy) {
                return Ok(false);
            }
            let path = image.to_string_lossy().into_owned();
            owner
                .platform
                .write_clipboard(ClipboardWrite::Image { path })
                .await
                .map_err(|e| e.to_string())?;
            COPIES.copied(&copy);
            Ok::<_, String>(true)
        }
        .await;
        match copied {
            Ok(true) => COPIES.remove_replaced(&root, &copy),
            // A newer image is on the clipboard, or this one failed: what lies there stays.
            Ok(false) => drop(std::fs::remove_dir_all(&dir)),
            Err(error) => {
                let _ = std::fs::remove_dir_all(&dir);
                if !COPIES.is_late(&copy) {
                    lxapp::warn!("[InternalBrowser] an image was not copied: {}", error);
                    tell_not_copied();
                }
            }
        }
        COPIES.end(&copy);
    });
    Ok(())
}

/// The image as a file in `dir`, named by its type: the one who pastes learns it from there.
#[cfg(any(target_os = "android", target_env = "ohos"))]
async fn fetch_image(
    source: lingxia_transfer::runtime::DownloadSource,
    dir: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    use std::io::Read;

    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join("image");
    match image_in(&source.url) {
        Some(bytes) => std::fs::write(&file, bytes).map_err(|e| e.to_string())?,
        None => crate::downloads::fetch(source, &file, LARGEST_IMAGE)
            .await
            // Its own words may hold the address.
            .map_err(|_| "the fetch failed".to_string())?,
    }
    let mut start = Vec::new();
    std::fs::File::open(&file)
        .and_then(|image| image.take(16).read_to_end(&mut start))
        .map_err(|e| e.to_string())?;
    let extension = image_extension(&start).ok_or("no image the clipboard takes")?;
    let named = file.with_extension(extension);
    std::fs::rename(&file, &named).map_err(|e| e.to_string())?;
    Ok(named)
}

/// The images on their way to the clipboard, each in a folder of its own.
struct Copies(std::sync::Mutex<CopiesState>);

struct CopiesState {
    begun: u64,
    /// The newest that reached the clipboard.
    copied: u64,
    running: Vec<String>,
}

struct ImageCopy {
    at: u64,
    name: String,
}

impl Copies {
    const fn new() -> Self {
        Self(std::sync::Mutex::new(CopiesState {
            begun: 0,
            copied: 0,
            running: Vec::new(),
        }))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, CopiesState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn begin(&self) -> ImageCopy {
        let mut state = self.state();
        state.begun += 1;
        let name = uuid::Uuid::new_v4().to_string();
        state.running.push(name.clone());
        ImageCopy {
            at: state.begun,
            name,
        }
    }

    /// An image asked for later is on the clipboard already.
    fn is_late(&self, copy: &ImageCopy) -> bool {
        self.state().copied > copy.at
    }

    fn copied(&self, copy: &ImageCopy) {
        self.state().copied = copy.at;
    }

    fn end(&self, copy: &ImageCopy) {
        self.state().running.retain(|name| *name != copy.name);
    }

    /// `copy` is on the clipboard: the images before it go, but none that is still on its way.
    fn remove_replaced(&self, root: &std::path::Path, copy: &ImageCopy) {
        let state = self.state();
        if state.copied != copy.at {
            return;
        }
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let name = entry.file_name();
            if !state.running.iter().any(|running| name == running.as_str()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// The clipboard keeps what it held, so the person must not paste in good faith.
#[cfg(any(target_os = "android", target_env = "ohos"))]
fn tell_not_copied() {
    use lxapp::feedback::{FeedbackPosition, FeedbackToast, FeedbackTone, feedback_layer};

    let toast = FeedbackToast {
        title: lingxia_platform::i18n::text("browser.image_not_copied", "Couldn't copy the image"),
        tone: FeedbackTone::Danger,
        loading: false,
        modal: false,
        position: FeedbackPosition::Bottom,
        duration: Some(std::time::Duration::from_secs(2)),
    };
    if let Some(layer) = feedback_layer()
        && let Err(error) = layer.toast(crate::BUILTIN_BROWSER_APPID, toast)
    {
        lxapp::warn!("[InternalBrowser] no notice of an image: {}", error);
    }
}

/// The image a `data:` address holds itself.
fn image_in(url: &str) -> Option<Vec<u8>> {
    let (kind, data) = url.strip_prefix("data:")?.split_once(',')?;
    kind.to_ascii_lowercase()
        .ends_with(";base64")
        .then_some(())?;
    base64::engine::general_purpose::STANDARD
        .decode(
            data.replace("%2B", "+")
                .replace("%2F", "/")
                .replace("%3D", "="),
        )
        .ok()
}

fn image_extension(start: &[u8]) -> Option<&'static str> {
    let at =
        |offset: usize, magic: &[u8]| start.get(offset..).is_some_and(|b| b.starts_with(magic));
    [
        (at(0, b"\x89PNG"), "png"),
        (at(0, b"\xff\xd8\xff"), "jpg"),
        (at(0, b"GIF8"), "gif"),
        (at(0, b"RIFF") && at(8, b"WEBP"), "webp"),
        (at(0, b"BM"), "bmp"),
        (at(4, b"ftypavif"), "avif"),
    ]
    .into_iter()
    .find_map(|(is, extension)| is.then_some(extension))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_named_by_what_it_is_and_nothing_else_is_one() {
        assert_eq!(image_extension(b"\x89PNG\r\n\x1a\n"), Some("png"));
        assert_eq!(image_extension(b"\xff\xd8\xff\xe0"), Some("jpg"));
        assert_eq!(image_extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(image_extension(b"\0\0\0\x20ftypavif"), Some("avif"));
        assert_eq!(image_extension(b"RIFF\0\0\0\0WAVEfmt "), None);
        assert_eq!(image_extension(b"<!doctype html>"), None);
        assert_eq!(image_extension(b""), None);
    }

    #[test]
    fn a_copied_image_takes_away_only_the_ones_before_it() {
        let root = tempfile::tempdir().unwrap();
        let copies = Copies::new();
        let begin = || {
            let copy = copies.begin();
            std::fs::create_dir(root.path().join(&copy.name)).unwrap();
            copy
        };
        let there = |copy: &ImageCopy| root.path().join(&copy.name).exists();

        let first = begin();
        copies.copied(&first);
        copies.remove_replaced(root.path(), &first);
        copies.end(&first);
        assert!(there(&first));

        let slow = begin();
        let quick = begin();
        assert!(!copies.is_late(&slow) && !copies.is_late(&quick));
        copies.copied(&quick);
        copies.remove_replaced(root.path(), &quick);
        copies.end(&quick);
        assert!(!there(&first) && there(&quick));
        assert!(there(&slow), "still on its way");
        assert!(copies.is_late(&slow), "it must not replace the newer one");
    }

    #[test]
    fn a_data_address_holds_its_image() {
        assert_eq!(
            image_in("data:image/gif;base64,R0lGODlh").as_deref(),
            Some(b"GIF89a".as_slice())
        );
        assert_eq!(
            image_in("data:image/x;BASE64,/%2B8%3D").as_deref(),
            Some([0xff, 0xef].as_slice())
        );
        assert_eq!(image_in("data:image/svg+xml,<svg/>"), None);
        assert_eq!(image_in("https://a.test/x.png"), None);
    }
}
