//! `AudioSource` → something a native player can open, under the same file
//! and network rules as every other `lx` media API.

use crate::url::{is_http_url, split_url_scheme_host, text_of};
use lingxia_media::audio::{AudioError, AudioErrorCode, QueueEntry};
use lxapp::{LxApp, LxAppError};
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
        .map_err(|error| match error {
            LxAppError::InvalidParameter(message) => invalid_source(message),
            other => AudioError::new(AudioErrorCode::SourceNotFound, other.to_string()),
        })?;
    if !path.is_file() {
        return Err(AudioError::new(
            AudioErrorCode::SourceNotFound,
            format!("no file at {uri}"),
        ));
    }
    Ok(path)
}

/// The network guard every host fetch runs (session, grant, resolved
/// addresses), after the shared splitter refuses userinfo or a disguised
/// authority. `checked` skips hosts this call already passed.
fn authorize_remote(
    app: &LxApp,
    uri: &str,
    checked: &mut HashSet<String>,
) -> Result<(), AudioError> {
    let (_, host) = split_url_scheme_host(uri)
        .ok_or_else(|| invalid_source(format!("'{uri}' has no host or carries userinfo")))?;
    if checked.contains(host) {
        return Ok(());
    }
    lxapp::network_access::check_url(app, uri)
        .map_err(|error| AudioError::new(AudioErrorCode::NetworkDenied, error.message()))?;
    checked.insert(host.to_string());
    Ok(())
}

/// A player source: an http(s) URL under the network grant, or a package /
/// userdata / usercache / temp file.
pub(super) fn resolve_player_source(
    app: &LxApp,
    value: &JSValue,
    start_ms: u64,
    checked: &mut HashSet<String>,
) -> Result<QueueEntry, AudioError> {
    let raw = read_source(value)?;
    let uri = raw.url.trim();
    if is_http_url(uri) {
        authorize_remote(app, uri, checked)?;
        return Ok(QueueEntry {
            uri: uri.to_string(),
            headers: raw.headers,
            mime_type: raw.mime_type,
            start_ms,
        });
    }
    let path = resolve_local(app, uri)?;
    Ok(QueueEntry {
        uri: path.to_string_lossy().into_owned(),
        headers: BTreeMap::new(),
        mime_type: raw.mime_type,
        start_ms,
    })
}

/// In-memory cap for a sound: effects and short clips, not long-form media.
pub(super) const MAX_SOUND_BYTES: usize = 10 * 1024 * 1024;

pub(super) enum SoundSource {
    /// A file to decode; a `staged` file is this sound's own and removed with it.
    Local { path: PathBuf, staged: bool },
    /// A granted http(s) URL, fetched through the host HTTP store.
    Remote {
        url: String,
        headers: BTreeMap<String, String>,
        extension: String,
    },
}

/// A sound source: a local file, bytes staged into this session's temp, or a
/// granted http(s) URL.
pub(super) fn resolve_sound_source(
    app: &LxApp,
    value: &JSValue,
) -> Result<SoundSource, AudioError> {
    if let Some(object) = value.clone().into_object()
        && let Ok(bytes) = object.get::<_, JSValue>("bytes")
        && !bytes.is_undefined()
    {
        let data = js_bytes(bytes)
            .ok_or_else(|| invalid_source("bytes must be an ArrayBuffer or ArrayBufferView"))?;
        if data.len() > MAX_SOUND_BYTES {
            return Err(AudioError::new(
                AudioErrorCode::SourceTooLarge,
                format!("a sound holds at most {MAX_SOUND_BYTES} bytes"),
            ));
        }
        let mime = optional_string(&object, "type")?
            .ok_or_else(|| invalid_source("bytes need a MIME type"))?;
        let path = app
            .temp_output_path("audio", Some(extension_for(&mime)))
            .map_err(|e| invalid_source(e.to_string()))?;
        ensure_temp_quota(app, &path, data.len() as u64)?;
        if let Err(error) = std::fs::write(&path, data) {
            let _ = std::fs::remove_file(&path);
            return Err(invalid_source(error.to_string()));
        }
        return Ok(SoundSource::Local { path, staged: true });
    }
    let raw = read_source(value)?;
    let uri = raw.url.trim();
    if is_http_url(uri) {
        authorize_remote(app, uri, &mut HashSet::new())?;
        return Ok(SoundSource::Remote {
            url: uri.to_string(),
            headers: raw.headers,
            extension: remote_extension(uri, raw.mime_type.as_deref()),
        });
    }
    let path = resolve_local(app, uri)?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size as usize > MAX_SOUND_BYTES {
        return Err(AudioError::new(
            AudioErrorCode::SourceTooLarge,
            format!("a sound holds at most {MAX_SOUND_BYTES} bytes; use a player for long audio"),
        ));
    }
    Ok(SoundSource::Local {
        path,
        staged: false,
    })
}

/// A staged sound counts against the session's temp quota like every other
/// temp writer; over it, `path` is removed.
pub(super) fn ensure_temp_quota(app: &LxApp, path: &Path, bytes: u64) -> Result<(), AudioError> {
    lingxia_service::storage::ensure_temp_quota(&app.temp_dir, path, bytes).map_err(|error| {
        AudioError::new(
            AudioErrorCode::SourceTooLarge,
            format!("temporary storage is full: {}", error.detail()),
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

fn js_bytes(value: JSValue) -> Option<Vec<u8>> {
    if value.is_array_buffer() {
        return value
            .to_rust::<JSArrayBuffer>()
            .ok()
            .map(|buffer| buffer.as_bytes().to_vec());
    }
    let object = value.into_object()?;
    if let Some(typed) = AnyJSTypedArray::from_object(object.clone()) {
        return typed.as_bytes().map(<[u8]>::to_vec);
    }
    // `DataView` is an `ArrayBufferView` (`BinaryFileData`) without a typed-array tag.
    let buffer = object.get::<_, JSArrayBuffer>("buffer").ok()?;
    let offset = object.get::<_, f64>("byteOffset").ok()? as usize;
    let length = object.get::<_, f64>("byteLength").ok()? as usize;
    buffer
        .as_bytes()
        .get(offset..offset.checked_add(length)?)
        .map(<[u8]>::to_vec)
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
