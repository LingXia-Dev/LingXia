//! `AudioSource` → something a native player can open, under the same file
//! and network rules as every other `lx` media API.

use crate::url::{is_http_url, split_url_scheme_host, text_of};
use lingxia_error::code;
use lingxia_media::audio::{AudioError, AudioErrorCode, QueueEntry};
use lxapp::LxApp;
use rong::{AnyJSTypedArray, JSArrayBuffer, JSObject, JSValue};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub(super) fn invalid_source(message: impl Into<String>) -> AudioError {
    AudioError::new(AudioErrorCode::InvalidSource, message)
}

pub(super) fn invalid_options(message: impl Into<String>) -> AudioError {
    AudioError::new(AudioErrorCode::InvalidOptions, message)
}

struct RawSource {
    url: String,
    headers: BTreeMap<String, String>,
    mime_type: Option<String>,
}

fn read_source(value: &JSValue) -> Result<RawSource, AudioError> {
    if let Some(url) = text_of(value) {
        return Ok(RawSource {
            url,
            headers: BTreeMap::new(),
            mime_type: None,
        });
    }
    let Some(object) = value.clone().into_object() else {
        return Err(invalid_source("source must be a string, URL, or { url }"));
    };
    let url_value = object
        .get::<_, JSValue>("url")
        .map_err(|_| invalid_source("source.url must be a string or URL"))?;
    let url =
        text_of(&url_value).ok_or_else(|| invalid_source("source.url must be a string or URL"))?;
    let mut headers = BTreeMap::new();
    if let Ok(value) = object.get::<_, JSValue>("headers")
        && !value.is_undefined()
        && !value.is_null()
    {
        let json = value
            .into_object()
            .ok_or_else(|| invalid_source("source.headers must be an object"))?
            .to_json_string()
            .map_err(|_| invalid_source("source.headers must be JSON-compatible"))?;
        let map: BTreeMap<String, serde_json::Value> = serde_json::from_str(&json)
            .map_err(|_| invalid_source("source.headers must map names to strings"))?;
        for (name, value) in map {
            let serde_json::Value::String(value) = value else {
                return Err(invalid_source(format!("header '{name}' must be a string")));
            };
            headers.insert(name, value);
        }
    }
    Ok(RawSource {
        url,
        headers,
        mime_type: optional_string(&object, "type")?,
    })
}

pub(super) fn optional_string(object: &JSObject, key: &str) -> Result<Option<String>, AudioError> {
    match object.get::<_, JSValue>(key) {
        Ok(value) if value.is_undefined() || value.is_null() => Ok(None),
        Ok(value) if value.is_string() => Ok(value.to_rust::<String>().ok()),
        Ok(_) => Err(invalid_options(format!("{key} must be a string"))),
        Err(_) => Ok(None),
    }
}

/// `lx://lxapp/<path>` names this lxapp's package; the runtime spells it with
/// the app id in front.
fn package_uri(app: &LxApp, uri: &str) -> String {
    match uri.strip_prefix("lx://lxapp/") {
        Some(rest) if !rest.starts_with(&format!("{}/", app.appid)) => {
            format!("lx://lxapp/{}/{rest}", app.appid)
        }
        _ => uri.to_string(),
    }
}

fn resolve_local(app: &LxApp, uri: &str) -> Result<PathBuf, AudioError> {
    if !uri.starts_with("lx://") {
        return Err(invalid_source(format!(
            "'{uri}' is not an http(s) URL or lx:// path; relative and native paths are not accepted"
        )));
    }
    let path = app
        .resolve_accessible_path(&package_uri(app, uri))
        .map_err(|error| {
            if error.is(code::INVALID_ARG) {
                invalid_source(error.message().to_string())
            } else {
                AudioError::new(AudioErrorCode::SourceNotFound, error.to_string())
            }
        })?;
    if !path.is_file() {
        return Err(AudioError::new(
            AudioErrorCode::SourceNotFound,
            format!("no file at {uri}"),
        ));
    }
    Ok(path)
}

pub(super) fn url_check_error(error: lxapp::network_access::UrlCheckError) -> AudioError {
    match error {
        lxapp::network_access::UrlCheckError::InvalidUrl(msg) => invalid_source(msg),
        lxapp::network_access::UrlCheckError::Denied(msg) => {
            AudioError::new(AudioErrorCode::NetworkDenied, msg)
        }
        lxapp::network_access::UrlCheckError::ResolveFailed(msg) => {
            AudioError::new(AudioErrorCode::Network, msg)
        }
    }
}

/// Fast syntax and domain-allowlist check on the JS thread (no DNS).
/// Full DNS/public-IP verification runs off-thread via [`verify_remote_urls`].
fn check_remote_policy(
    app: &LxApp,
    uri: &str,
    checked: &mut HashSet<String>,
) -> Result<(), AudioError> {
    let (_, host) = split_url_scheme_host(uri)
        .ok_or_else(|| invalid_source(format!("'{uri}' has no host or carries userinfo")))?;
    if checked.contains(host) {
        return Ok(());
    }
    lxapp::network_access::check_url_policy(app, uri).map_err(url_check_error)?;
    checked.insert(host.to_string());
    Ok(())
}

/// Blocking DNS/public-IP verification for remote player URLs (call on a blocking pool).
pub(super) fn verify_remote_urls(app: &LxApp, urls: &[String]) -> Result<(), AudioError> {
    let mut checked = HashSet::new();
    for uri in urls {
        let Some((_, host)) = split_url_scheme_host(uri) else {
            return Err(invalid_source(format!(
                "'{uri}' has no host or carries userinfo"
            )));
        };
        if !checked.insert(host.to_string()) {
            continue;
        }
        lxapp::network_access::check_url_classified(app, uri).map_err(url_check_error)?;
    }
    Ok(())
}

/// A player source: an http(s) URL under the network grant, or a package /
/// userdata / usercache / temp file. Returns `(entry, is_remote)`.
pub(super) fn resolve_player_source(
    app: &LxApp,
    value: &JSValue,
    start_ms: u64,
    checked: &mut HashSet<String>,
) -> Result<(QueueEntry, bool), AudioError> {
    let raw = read_source(value)?;
    let uri = raw.url.trim();
    if is_http_url(uri) {
        check_remote_policy(app, uri, checked)?;
        return Ok((
            QueueEntry {
                uri: uri.to_string(),
                headers: raw.headers,
                mime_type: raw.mime_type,
                start_ms,
            },
            true,
        ));
    }
    let path = resolve_local(app, uri)?;
    Ok((
        QueueEntry {
            uri: path.to_string_lossy().into_owned(),
            headers: BTreeMap::new(),
            mime_type: raw.mime_type,
            start_ms,
        },
        false,
    ))
}

/// In-memory cap for a sound: effects and short clips, not long-form media.
pub(super) const MAX_SOUND_BYTES: usize = 10 * 1024 * 1024;

pub(super) enum SoundSource {
    /// An existing local file to decode.
    Local { path: PathBuf },
    /// In-memory bytes to stage into session temp off the JS thread.
    Bytes { data: Vec<u8>, extension: String },
    /// A granted http(s) URL, fetched through the host HTTP store.
    Remote {
        url: String,
        headers: BTreeMap<String, String>,
        extension: String,
    },
}

/// A sound source: a local file, bytes to stage into session temp, or a
/// granted http(s) URL.
pub(super) fn resolve_sound_source(
    app: &LxApp,
    value: &JSValue,
) -> Result<SoundSource, AudioError> {
    if let Some(object) = value.clone().into_object()
        && let Ok(bytes) = object.get::<_, JSValue>("bytes")
        && !bytes.is_undefined()
    {
        let data = js_bytes(bytes, MAX_SOUND_BYTES)?;
        let mime = optional_string(&object, "type")?
            .ok_or_else(|| invalid_source("bytes need a MIME type"))?;
        return Ok(SoundSource::Bytes {
            data,
            extension: extension_for(&mime).to_string(),
        });
    }
    let raw = read_source(value)?;
    let uri = raw.url.trim();
    if is_http_url(uri) {
        check_remote_policy(app, uri, &mut HashSet::new())?;
        return Ok(SoundSource::Remote {
            url: uri.to_string(),
            headers: raw.headers,
            extension: remote_extension(uri, raw.mime_type.as_deref()),
        });
    }
    let path = resolve_local(app, uri)?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size > MAX_SOUND_BYTES as u64 {
        return Err(AudioError::new(
            AudioErrorCode::SourceTooLarge,
            format!("a sound holds at most {MAX_SOUND_BYTES} bytes; use a player for long audio"),
        ));
    }
    Ok(SoundSource::Local { path })
}

/// A staged sound counts against the session's temp quota like every other
/// temp writer; over it, `path` is removed.
pub(super) fn ensure_temp_quota(app: &LxApp, path: &Path, bytes: u64) -> Result<(), AudioError> {
    lingxia_service::storage::ensure_temp_quota(&app.temp_dir, path, bytes).map_err(|error| {
        let (used_bytes, requested_bytes) = match error {
            lingxia_service::storage::StorageQuotaError::Exceeded {
                used_bytes,
                requested_bytes,
                ..
            } => (used_bytes, requested_bytes),
            lingxia_service::storage::StorageQuotaError::DestinationExists => (None, None),
        };
        AudioError::new(
            AudioErrorCode::StorageQuota {
                used_bytes,
                requested_bytes,
            },
            error.to_error().message().to_string(),
        )
    })
}

/// Platform decoders pick a format by file extension: the MIME hint wins, then
/// the URL's own extension.
fn remote_extension(url: &str, mime: Option<&str>) -> String {
    if let Some(mime) = mime {
        return extension_for(mime).to_string();
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit_once('/')
        .and_then(|(_, name)| name.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| {
            !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric())
        })
        .unwrap_or_else(|| "mp3".to_string())
}

fn check_copy_bytes(slice: &[u8], max_bytes: usize) -> Result<Vec<u8>, AudioError> {
    if slice.len() > max_bytes {
        return Err(AudioError::new(
            AudioErrorCode::SourceTooLarge,
            format!("a sound holds at most {max_bytes} bytes"),
        ));
    }
    Ok(slice.to_vec())
}

fn js_bytes(value: JSValue, max_bytes: usize) -> Result<Vec<u8>, AudioError> {
    let invalid = || invalid_source("bytes must be an ArrayBuffer or ArrayBufferView");
    if value.is_array_buffer() {
        let buffer = value.to_rust::<JSArrayBuffer>().map_err(|_| invalid())?;
        return check_copy_bytes(buffer.as_bytes(), max_bytes);
    }
    let object = value.into_object().ok_or_else(invalid)?;
    if let Some(typed) = AnyJSTypedArray::from_object(object.clone()) {
        let slice = typed.as_bytes().ok_or_else(invalid)?;
        return check_copy_bytes(slice, max_bytes);
    }
    // `DataView` is an `ArrayBufferView` (`BinaryFileData`) without a typed-array tag.
    let buffer = object
        .get::<_, JSArrayBuffer>("buffer")
        .map_err(|_| invalid())?;
    let offset_f = object.get::<_, f64>("byteOffset").map_err(|_| invalid())?;
    let length_f = object.get::<_, f64>("byteLength").map_err(|_| invalid())?;
    if !offset_f.is_finite() || offset_f < 0.0 || !length_f.is_finite() || length_f < 0.0 {
        return Err(invalid());
    }
    let offset = offset_f as usize;
    let length = length_f as usize;
    let end = offset.checked_add(length).ok_or_else(invalid)?;
    let slice = buffer.as_bytes().get(offset..end).ok_or_else(invalid)?;
    check_copy_bytes(slice, max_bytes)
}

fn extension_for(mime: &str) -> &'static str {
    match mime.split(';').next().unwrap_or("").trim() {
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/mp4" | "audio/aac" | "audio/x-m4a" => "m4a",
        "audio/ogg" | "audio/opus" => "ogg",
        "audio/flac" => "flac",
        _ => "wav",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_types_pick_an_extension() {
        assert_eq!(extension_for("audio/mpeg"), "mp3");
        assert_eq!(extension_for("audio/wav; codecs=1"), "wav");
        assert_eq!(extension_for("audio/ogg"), "ogg");
    }

    #[test]
    fn remote_sounds_keep_their_extension() {
        assert_eq!(
            remote_extension("https://a.test/fx/tap.WAV?v=2", None),
            "wav"
        );
        assert_eq!(
            remote_extension("https://a.test/fx/tap", Some("audio/ogg")),
            "ogg"
        );
        assert_eq!(remote_extension("https://a.test/fx/tap", None), "mp3");
        assert_eq!(remote_extension("https://a.test/v1.2/tap", None), "mp3");
    }
}
