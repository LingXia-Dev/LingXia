//! Image loads for a native page: lxapp resolves the source under the owning
//! app's authority; dropping the handle drops the load future and its transport.
use super::{Token, page_of};
use tokio::sync::oneshot;

/// The View host names a `fetch` body with this prefix: it reads under the fetch cap. A `HEAD`
/// is `fetch-head:`. Both are `lingxia_view::platform::FETCH_SOURCE`'s.
const FETCH_SOURCE: &str = "fetch:";
const FETCH_HEAD_SOURCE: &str = "fetch-head:";
/// Ends a `fetch` answer: body, type, type length (u16 LE), status (u16 LE), this. The View
/// host's `fetch_answer` reads it back; the platform adapters between carry the bytes as they are.
const FETCH_TRAILER: &[u8; 4] = b"LXF1";

fn fetch_answer(response: lxapp::host::ViewFetchResponse) -> Vec<u8> {
    let mut bytes = response.body;
    let content_type = response.content_type.unwrap_or_default();
    let content_type = &content_type.as_bytes()[..content_type.len().min(u16::MAX as usize)];
    bytes.extend_from_slice(content_type);
    bytes.extend_from_slice(&(content_type.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&response.status.to_le_bytes());
    bytes.extend_from_slice(FETCH_TRAILER);
    bytes
}

/// An in-flight load; dropping it cancels the load.
pub(crate) struct ImageLoad {
    _cancel: Option<oneshot::Sender<()>>,
}

/// Load `source` for the page `token` belongs to on the runtime executor;
/// `done` runs once, unless the returned handle is dropped first.
pub(crate) fn load_image(
    token: Token,
    source: String,
    done: impl FnOnce(Result<Vec<u8>, String>) + Send + 'static,
) -> ImageLoad {
    #[cfg(all(feature = "standard", any(target_os = "macos", windows)))]
    if token < 0 && crate::preview::is_source(&source) {
        return load_preview_image(source, done);
    }
    let Some(page) = page_of(token) else {
        done(Err("E_INVALID_ARG: page closed".into()));
        return ImageLoad { _cancel: None };
    };
    let (cancel, cancelled) = oneshot::channel::<()>();
    std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
        let result = tokio::select! {
            biased;
            // Sent or dropped: either way the owner gave up on this load.
            _ = cancelled => return,
            result = async {
                if let Some(body) = source.strip_prefix(FETCH_HEAD_SOURCE) {
                    page.load_gpu_fetch(body, true).await.map(fetch_answer)
                } else if let Some(body) = source.strip_prefix(FETCH_SOURCE) {
                    page.load_gpu_fetch(body, false).await.map(fetch_answer)
                } else {
                    page.load_gpu_image_bytes(&source).await
                }
            } => result,
        };
        done(result.map_err(|error| {
            log::warn!("GPU image resource failed: {error}");
            image_failure(&error)
        }));
    }));
    ImageLoad {
        _cancel: Some(cancel),
    }
}

/// An overlay's preview item, on the runtime executor; dropping the handle cancels it.
#[cfg(all(feature = "standard", any(target_os = "macos", windows)))]
fn load_preview_image(
    source: String,
    done: impl FnOnce(Result<Vec<u8>, String>) + Send + 'static,
) -> ImageLoad {
    let (cancel, cancelled) = oneshot::channel::<()>();
    std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
        let result = tokio::select! {
            biased;
            _ = cancelled => return,
            result = crate::preview::image_bytes(&source) => result,
        };
        done(result.map_err(|error| {
            log::warn!("media preview picture failed: {error}");
            image_failure(&error)
        }));
    }));
    ImageLoad {
        _cancel: Some(cancel),
    }
}

/// The `E_*: message` a page's `onError` hears for a failed load.
fn image_failure(error: &lingxia_error::Error) -> String {
    use lingxia_error::code;
    let image = match error.code() {
        code::NOT_FOUND => code::NOT_FOUND,
        code::PERMISSION_DENIED => code::PERMISSION_DENIED,
        code::NETWORK | code::TIMEOUT => code::NETWORK,
        // Only a body past the fetch's byte bound is invalid data here: too large.
        code::QUOTA | code::INVALID_DATA => code::QUOTA,
        _ => code::INVALID_ARG,
    };
    format!("{image}: {}", error.message())
}

/// The player URL for a page's `<video src>`, resolved under the owning app's authority.
pub(crate) fn video_url(token: Token, source: &str) -> Result<String, String> {
    #[cfg(all(feature = "standard", any(target_os = "macos", windows)))]
    if token < 0 && crate::preview::is_source(source) {
        return crate::preview::video_url(source);
    }
    let page = page_of(token).ok_or("VIDEO_SOURCE: page closed")?;
    page.gpu_video_url(source)
        .map_err(|error| error.to_string())
}

/// Writes a canvas picture as a temporary file of the page's lxapp; answers its `lx://` uri.
pub(crate) fn write_picture(token: Token, bytes: &[u8], extension: &str) -> Result<String, String> {
    let page = page_of(token).ok_or("VIEW_CANVAS: page closed")?;
    page.write_gpu_picture(bytes, extension)
        .map_err(|error| error.to_string())
}

/// Copies a pasted or dropped file into the page's lxapp temp storage; answers the frame
/// contract's `HostFile` JSON, `mime` defaulting to `application/octet-stream`.
pub(crate) fn import_file(
    token: Token,
    source: lxapp::GpuFileSource<'_>,
    name: &str,
    mime: &str,
) -> Result<String, String> {
    let page = page_of(token).ok_or("VIEW_INPUT: page closed")?;
    let (path, size) = page
        .import_gpu_file(source, name)
        .map_err(|error| error.to_string())?;
    let name = name.trim();
    let mime = mime.trim();
    let mut file = serde_json::json!({
        "path": path,
        "type": if mime.contains('/') && mime.len() <= 255 && mime.bytes().all(|b| b.is_ascii_graphic()) {
            mime
        } else {
            "application/octet-stream"
        },
        "size": size,
    });
    if !name.is_empty() && name.len() <= 255 && !name.chars().any(char::is_control) {
        file["name"] = name.into();
    }
    Ok(file.to_string())
}
