use super::uri as lx_uri;
use http::{Request, Response, StatusCode, Uri};
use lingxia_platform::traits::app_runtime::AppRuntime;
use lingxia_webview::{WebResourceBody, WebResourceResponse};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::error;
use crate::lxapp::LxApp;
use crate::page::PageInstance;

enum ResolvedLxAsset {
    FilePath(PathBuf),
    BuiltinAsset(String),
}

impl LxApp {
    /// Handler for lx:// scheme requests to access static app assets (images, CSS, JS, etc.)
    /// HTML files are handled separately through generate_page_html and load_data
    pub fn handle_lingxia_request(
        &self,
        page: &PageInstance,
        req: Request<Vec<u8>>,
    ) -> Option<WebResourceResponse> {
        let uri = req.uri();
        match uri.host() {
            Some(lx_uri::HOST_ASSETS) => {
                return self.handle_sdk_asset(uri);
            }
            Some(lx_uri::HOST_LXAPP)
            | Some(lx_uri::HOST_PLUGIN)
            | Some(lx_uri::HOST_TEMP)
            | Some(lx_uri::HOST_USER_CACHE)
            | Some(lx_uri::HOST_USER_DATA) => {}
            Some(other) => {
                error!("Unknown lx host: {}", other).with_appid(self.appid.clone());
                return Some(self.create_error_response(
                    StatusCode::BAD_REQUEST,
                    "Unknown Host",
                    &format!("Unknown lx host '{}'.", other),
                ));
            }
            None => {
                error!("lx request missing host: {}", uri).with_appid(self.appid.clone());
                return Some(self.create_error_response(
                    StatusCode::BAD_REQUEST,
                    "Invalid URL",
                    "The URL is missing a host component and cannot be processed.",
                ));
            }
        }

        let asset_path = match self.resolve_lx_uri(page, uri) {
            Ok(ResolvedLxAsset::BuiltinAsset(relative)) => {
                return self
                    .handle_builtin_lxapp_asset(&relative, req.headers().get(http::header::RANGE));
            }
            Ok(ResolvedLxAsset::FilePath(path)) => path,
            Err(e) => {
                error!("resolve_lx_uri failed for {}: {}", uri.path(), e)
                    .with_appid(self.appid.clone());
                return Some(self.create_error_response(
                    StatusCode::NOT_FOUND,
                    "Asset Not Found",
                    &format!("The requested asset '{}' could not be found.", uri.path()),
                ));
            }
        };

        let metadata = match fs::metadata(&asset_path) {
            Ok(meta) => meta,
            Err(e) => {
                error!(
                    "Failed to read asset metadata: {} - {}",
                    asset_path.display(),
                    e
                )
                .with_appid(self.appid.clone());
                return Some(self.create_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Asset Error",
                    "Failed to read asset metadata.",
                ));
            }
        };

        let file_len = metadata.len();
        // Infer the MIME from the resolved file path, not the request URL: temp
        // grants are addressed by an extension-less token (`lx://temp/<uuid>`),
        // so URL-based inference yields `application/octet-stream`. WebKit and
        // Android WebView sniff image bytes for `<img>` and render anyway, but
        // WebView2 honors the declared type strictly and refuses to render;
        // the resolved path keeps the real extension, so use it.
        let mime_type = Self::infer_mime_type(&asset_path.to_string_lossy());
        self.touch_user_cache_access_time(&asset_path);

        match parse_byte_range(req.headers().get(http::header::RANGE), file_len) {
            ByteRange::Full => {
                let parts = self.asset_response_parts(StatusCode::OK, mime_type, file_len, None);
                Some((parts, asset_path).into())
            }
            ByteRange::Partial { start, end } => {
                let len = end - start + 1;
                let parts = self.asset_response_parts(
                    StatusCode::PARTIAL_CONTENT,
                    mime_type,
                    len,
                    Some(format!("bytes {start}-{end}/{file_len}")),
                );
                let body = WebResourceBody::FileRange {
                    path: asset_path,
                    offset: start,
                    len,
                };
                Some((parts, body).into())
            }
            ByteRange::Unsatisfiable => {
                let parts = self.asset_response_parts(
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    mime_type,
                    0,
                    Some(format!("bytes */{file_len}")),
                );
                Some((parts, Vec::new()).into())
            }
        }
    }

    /// Headers shared by app-asset responses. Every one advertises byte ranges:
    /// `<video>` / `<audio>` only seek a source that answers `Range` with 206.
    fn asset_response_parts(
        &self,
        status: StatusCode,
        mime_type: &str,
        content_length: u64,
        content_range: Option<String>,
    ) -> http::response::Parts {
        let mut builder = Response::builder()
            .status(status)
            .header("Content-Type", mime_type)
            .header("Content-Length", content_length)
            .header("Accept-Ranges", "bytes")
            .header("Access-Control-Allow-Origin", "null");
        if let Some(range) = content_range {
            builder = builder.header("Content-Range", range);
        }
        // A dev rebuild keeps file names such as `./view.js`. Without this,
        // WebView2 replays the module from the first load after a reload.
        if self.dev_bundle_root().is_some() {
            builder = builder.header("Cache-Control", "no-store");
        }
        let response = builder.body(()).unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(())
                .expect("Failed to build fallback empty response")
        });
        response.into_parts().0
    }

    fn handle_sdk_asset(&self, uri: &Uri) -> Option<WebResourceResponse> {
        let path = uri.path().trim_start_matches('/');
        if path.is_empty() {
            return Some(self.create_error_response(
                StatusCode::BAD_REQUEST,
                "Invalid Asset Path",
                "Asset path is empty.",
            ));
        }
        if lx_uri::has_invalid_segment(path) {
            return Some(self.create_error_response(
                StatusCode::BAD_REQUEST,
                "Invalid Asset Path",
                "Asset path contains invalid segments.",
            ));
        }

        let mut reader = match self.platform.read_asset(path) {
            Ok(reader) => reader,
            Err(e) => {
                error!("Failed to read sdk asset {}: {}", path, e).with_appid(self.appid.clone());
                return Some(self.create_error_response(
                    StatusCode::NOT_FOUND,
                    "Asset Not Found",
                    &format!("The requested asset '{}' could not be found.", path),
                ));
            }
        };

        let mut data = Vec::new();
        if let Err(e) = reader.read_to_end(&mut data) {
            error!("Failed to read sdk asset {}: {}", path, e).with_appid(self.appid.clone());
            return Some(self.create_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Asset Read Error",
                "Failed to read asset data.",
            ));
        }

        let mime_type = Self::infer_mime_type(path);
        let mut builder = Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", mime_type)
            .header("Access-Control-Allow-Origin", "null");

        if let Ok(value) = http::HeaderValue::from_str(&data.len().to_string()) {
            builder = builder.header("Content-Length", value);
        }

        let response = builder.body(()).unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(())
                .expect("Failed to build fallback empty response")
        });

        let (parts, _) = response.into_parts();
        Some((parts, data).into())
    }

    fn resolve_lx_uri(
        &self,
        page: &PageInstance,
        uri: &Uri,
    ) -> Result<ResolvedLxAsset, lingxia_error::Error> {
        match uri.host() {
            Some(lx_uri::HOST_LXAPP) => {
                if self.synced_dev_root().is_some() {
                    self.resolve_lxapp_uri(page, uri)
                        .map(ResolvedLxAsset::FilePath)
                } else if matches!(
                    self.bundle_source,
                    crate::lxapp::LxAppBundleSource::BuiltinAssets
                ) {
                    self.resolve_lxapp_relative_path(page, uri)
                        .map(ResolvedLxAsset::BuiltinAsset)
                } else {
                    self.resolve_lxapp_uri(page, uri)
                        .map(ResolvedLxAsset::FilePath)
                }
            }
            Some(lx_uri::HOST_PLUGIN) => self
                .resolve_plugin_uri(page, uri)
                .map(ResolvedLxAsset::FilePath),
            Some(lx_uri::HOST_TEMP) => self
                .resolve_lx_path_uri(
                    &lx_uri::LxUri::from_str(&uri.to_string())
                        .map_err(|_| lingxia_error::Error::not_found(uri.to_string()))?,
                )
                .map(ResolvedLxAsset::FilePath),
            Some(lx_uri::HOST_USER_CACHE) => {
                let base = match page.plugin_id() {
                    Some(plugin_id) => self.plugin_user_cache_dir(&plugin_id),
                    None => self.user_cache_dir.clone(),
                };
                self.resolve_user_dir_uri_scoped(uri, &base, page.plugin_id().as_deref())
                    .map(ResolvedLxAsset::FilePath)
            }
            Some(lx_uri::HOST_USER_DATA) => {
                let base = match page.plugin_id() {
                    Some(plugin_id) => self.plugin_user_data_dir(&plugin_id),
                    None => self.user_data_dir.clone(),
                };
                self.resolve_user_dir_uri_scoped(uri, &base, page.plugin_id().as_deref())
                    .map(ResolvedLxAsset::FilePath)
            }
            _ => Err(lingxia_error::Error::not_found(uri.to_string())),
        }
    }

    fn handle_builtin_lxapp_asset(
        &self,
        relative_path: &str,
        range: Option<&http::HeaderValue>,
    ) -> Option<WebResourceResponse> {
        if !matches!(
            self.bundle_source,
            crate::lxapp::LxAppBundleSource::BuiltinAssets
        ) {
            return None;
        }
        let asset_path = format!(
            "{}/{}",
            self.appid.trim_end_matches('/'),
            relative_path.trim_start_matches('/')
        );

        let mut reader = match self.platform.read_asset(&asset_path) {
            Ok(reader) => reader,
            Err(e) => {
                error!("Failed to read builtin lxapp asset {}: {}", asset_path, e)
                    .with_appid(self.appid.clone());
                return Some(self.create_error_response(
                    StatusCode::NOT_FOUND,
                    "Asset Not Found",
                    &format!(
                        "The requested asset '{}' could not be found.",
                        relative_path
                    ),
                ));
            }
        };

        let mut data = Vec::new();
        if let Err(e) = reader.read_to_end(&mut data) {
            error!("Failed to read builtin lxapp asset {}: {}", asset_path, e)
                .with_appid(self.appid.clone());
            return Some(self.create_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Asset Read Error",
                "Failed to read asset data.",
            ));
        }

        let mime_type = Self::infer_mime_type(relative_path);
        let total = data.len() as u64;
        let (parts, body) = match parse_byte_range(range, total) {
            ByteRange::Full => (
                self.asset_response_parts(StatusCode::OK, mime_type, total, None),
                data,
            ),
            ByteRange::Partial { start, end } => {
                let slice = data[start as usize..=end as usize].to_vec();
                (
                    self.asset_response_parts(
                        StatusCode::PARTIAL_CONTENT,
                        mime_type,
                        slice.len() as u64,
                        Some(format!("bytes {start}-{end}/{total}")),
                    ),
                    slice,
                )
            }
            ByteRange::Unsatisfiable => (
                self.asset_response_parts(
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    mime_type,
                    0,
                    Some(format!("bytes */{total}")),
                ),
                Vec::new(),
            ),
        };
        Some((parts, body).into())
    }

    fn resolve_user_dir_uri_scoped(
        &self,
        uri: &Uri,
        base_dir: &Path,
        plugin_id: Option<&str>,
    ) -> Result<PathBuf, lingxia_error::Error> {
        let decoded_path = lx_uri::decode_lx_path(uri.path());
        let rel = decoded_path.trim_matches('/');
        if rel.is_empty()
            || lx_uri::has_invalid_segment(rel)
            || rel.contains(':')
            || rel.contains('\\')
        {
            return Err(lingxia_error::Error::not_found(uri.to_string()));
        }

        let absolute = base_dir.join(rel);
        let absolute_str = absolute.to_string_lossy();
        match plugin_id {
            Some(plugin_id) => {
                self.resolve_plugin_accessible_path(plugin_id, absolute_str.as_ref())
            }
            None => self.resolve_accessible_path(absolute_str.as_ref()),
        }
    }

    fn resolve_lxapp_uri(
        &self,
        page: &PageInstance,
        uri: &Uri,
    ) -> Result<PathBuf, lingxia_error::Error> {
        let relative = self.resolve_lxapp_relative_path(page, uri)?;
        if let Ok(local_path) = self.resolve_accessible_path(&relative) {
            return Ok(local_path);
        }

        let absolute_path = format!("/{}", relative);
        if let Ok(local_path) = self.resolve_accessible_path(&absolute_path) {
            return Ok(local_path);
        }

        Err(lingxia_error::Error::not_found(uri.to_string()))
    }

    fn resolve_lxapp_relative_path(
        &self,
        _page: &PageInstance,
        uri: &Uri,
    ) -> Result<String, lingxia_error::Error> {
        let decoded_path = lx_uri::decode_lx_path(uri.path());
        if Path::new(&decoded_path).is_absolute()
            && let Ok(local_path) = self.resolve_accessible_path(&decoded_path)
        {
            let relative = local_path
                .strip_prefix(&self.lxapp_dir)
                .map(|path| path.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| decoded_path.trim_start_matches('/').to_string());
            return Ok(relative);
        }
        let raw_path = decoded_path.trim_start_matches('/');
        // Support both:
        // - lx://lxapp/<appid>/<path> (explicit)
        // - lx://lxapp/<path>         (implicit appid = current page's appid)
        //
        // The implicit form enables common web patterns like <img src="/public/logo.png">,
        // which resolve (via URL rules) to lx://lxapp/public/logo.png (appid omitted).
        let (first, rest) = raw_path.split_once('/').unwrap_or(("", raw_path));
        let normalized = if first == self.appid.as_str() {
            rest.trim_matches('/')
        } else {
            raw_path.trim_matches('/')
        };
        if normalized.is_empty() {
            return Err(lingxia_error::Error::not_found(uri.to_string()));
        }
        if lx_uri::has_invalid_segment(normalized) {
            return Err(lingxia_error::Error::not_found(uri.to_string()));
        }
        let normalized = normalized.to_string();

        Ok(normalized)
    }

    fn resolve_plugin_uri(
        &self,
        _page: &PageInstance,
        uri: &Uri,
    ) -> Result<PathBuf, lingxia_error::Error> {
        let decoded_path = lx_uri::decode_lx_path(uri.path());
        let raw_path = decoded_path.trim_start_matches('/');
        // Support both `/<plugin_id>/<rest>` (base `lx://lxplugin/<plugin_id>/`) and
        // `/lxplugin/<plugin_id>/<rest>`.
        let raw_path = raw_path.strip_prefix("lxplugin/").unwrap_or(raw_path);
        let (plugin_id, rest) = raw_path
            .split_once('/')
            .ok_or_else(|| lingxia_error::Error::not_found(uri.to_string()))?;

        let normalized = rest.trim_matches('/');
        if normalized.is_empty() || lx_uri::has_invalid_segment(normalized) {
            return Err(lingxia_error::Error::not_found(uri.to_string()));
        }

        if !self.is_plugin_id_declared(plugin_id) {
            return Err(lingxia_error::Error::new(
                lingxia_error::code::CAPABILITY_MISSING,
                plugin_id.to_string(),
            ));
        }
        let locked = self.locked_plugin(plugin_id).ok_or_else(|| {
            lingxia_error::Error::not_found(format!("Plugin not loaded: {plugin_id}"))
        })?;
        crate::plugin::canonical_plugin_resource_path(&locked.dir, normalized).ok_or_else(|| {
            lingxia_error::Error::not_found(format!("lxplugin/{plugin_id}/{normalized}"))
        })
    }

    /// Text resources carry `charset=utf-8`.
    ///
    /// A custom scheme gives the engine no encoding to fall back on, so a
    /// script or stylesheet served without one is decoded as Latin-1 and every
    /// non-ASCII string in it renders as mojibake — the localized strings in an
    /// lxapp's own JS being the obvious casualty.
    pub(crate) fn infer_mime_type(path: &str) -> &'static str {
        // Camera files arrive upper-case (`IMG_0001.MOV`).
        let path = path.to_ascii_lowercase();
        if path.ends_with(".html") || path.ends_with(".htm") {
            "text/html; charset=utf-8"
        } else if path.ends_with(".xhtml") {
            "application/xhtml+xml; charset=utf-8"
        } else if path.ends_with(".js") || path.ends_with(".mjs") {
            "application/javascript; charset=utf-8"
        } else if path.ends_with(".css") {
            "text/css; charset=utf-8"
        } else if path.ends_with(".txt") {
            "text/plain; charset=utf-8"
        } else if path.ends_with(".xml") {
            "application/xml; charset=utf-8"
        } else if path.ends_with(".png") {
            "image/png"
        } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
            "image/jpeg"
        } else if path.ends_with(".gif") {
            "image/gif"
        } else if path.ends_with(".svg") {
            "image/svg+xml; charset=utf-8"
        } else if path.ends_with(".webp") {
            "image/webp"
        } else if path.ends_with(".ico") {
            "image/x-icon"
        } else if path.ends_with(".json") {
            "application/json; charset=utf-8"
        } else if path.ends_with(".wasm") {
            "application/wasm"
        } else if path.ends_with(".pdf") {
            "application/pdf"
        } else if path.ends_with(".woff") {
            "font/woff"
        } else if path.ends_with(".woff2") {
            "font/woff2"
        } else if path.ends_with(".ttf") {
            "font/ttf"
        } else if path.ends_with(".mp3") {
            "audio/mpeg"
        } else if path.ends_with(".wav") {
            "audio/wav"
        } else if path.ends_with(".m4a") {
            "audio/mp4"
        } else if path.ends_with(".aac") {
            "audio/aac"
        } else if path.ends_with(".ogg") || path.ends_with(".oga") || path.ends_with(".opus") {
            "audio/ogg"
        } else if path.ends_with(".flac") {
            "audio/flac"
        } else if path.ends_with(".mp4") || path.ends_with(".m4v") {
            "video/mp4"
        } else if path.ends_with(".mov") {
            "video/quicktime"
        } else if path.ends_with(".webm") {
            "video/webm"
        } else if path.ends_with(".ogv") {
            "video/ogg"
        } else {
            "application/octet-stream"
        }
    }

    fn touch_user_cache_access_time(&self, path: &Path) {
        if path.starts_with(&self.user_cache_dir) && path.exists() {
            crate::cache::touch_access_time(path);
        }
    }

    /// Create a simple centered error response (returned inline, no disk write).
    pub(crate) fn create_error_response(
        &self,
        status: StatusCode,
        title: &str,
        message: &str,
    ) -> WebResourceResponse {
        let html = format!(
            r#"<!DOCTYPE html>
<html>
<head>
    <meta charset="UTF-8">
    <title>{}</title>
    <style>
        body {{ font-family: system-ui, sans-serif; margin: 0; padding: 20px; background: #f5f5f5; display: flex; justify-content: center; align-items: center; min-height: 100vh; }}
        .error {{ background: white; border-radius: 8px; padding: 40px; text-align: center; max-width: 500px; box-shadow: 0 2px 10px rgba(0,0,0,0.1); }}
        .code {{ font-size: 48px; font-weight: bold; color: #e74c3c; margin-bottom: 16px; }}
        .title {{ font-size: 24px; font-weight: 600; color: #2c3e50; margin-bottom: 16px; }}
        .message {{ font-size: 16px; color: #7f8c8d; line-height: 1.5; }}
    </style>
</head>
<body>
    <div class="error">
        <div class="code">{}</div>
        <div class="title">{}</div>
        <div class="message">{}</div>
    </div>
</body>
</html>"#,
            title,
            status.as_u16(),
            title,
            message
        );
        let body = html.into_bytes();

        let mut builder = Response::builder()
            .status(status)
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Access-Control-Allow-Origin", "null");

        if let Ok(value) = http::HeaderValue::from_str(&body.len().to_string()) {
            builder = builder.header("Content-Length", value);
        }

        let response = builder.body(()).unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(())
                .expect("Failed to build fallback error response")
        });

        let (parts, _) = response.into_parts();
        (parts, body).into()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ByteRange {
    Full,
    Partial { start: u64, end: u64 },
    Unsatisfiable,
}

/// Single `bytes=` range only; anything else (multi-range, malformed, other
/// units) is ignored and served whole, which RFC 9110 permits.
fn parse_byte_range(header: Option<&http::HeaderValue>, len: u64) -> ByteRange {
    let Some(spec) = header
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().strip_prefix("bytes="))
    else {
        return ByteRange::Full;
    };
    if len == 0 || spec.contains(',') {
        return ByteRange::Full;
    }
    let Some((first, last)) = spec.split_once('-') else {
        return ByteRange::Full;
    };
    let (first, last) = (first.trim(), last.trim());
    let (start, end) = if first.is_empty() {
        match last.parse::<u64>() {
            Ok(0) => return ByteRange::Unsatisfiable,
            Ok(suffix) => (len.saturating_sub(suffix), len - 1),
            Err(_) => return ByteRange::Full,
        }
    } else {
        let Ok(start) = first.parse::<u64>() else {
            return ByteRange::Full;
        };
        if start >= len {
            return ByteRange::Unsatisfiable;
        }
        let end = if last.is_empty() {
            len - 1
        } else {
            match last.parse::<u64>() {
                Ok(end) if end >= start => end.min(len - 1),
                _ => return ByteRange::Full,
            }
        };
        (start, end)
    };
    // Never shorten the range: WebView2 treats a short 206 as end of stream.
    ByteRange::Partial { start, end }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(spec: &str, len: u64) -> ByteRange {
        parse_byte_range(Some(&http::HeaderValue::from_str(spec).unwrap()), len)
    }

    #[test]
    fn byte_range_forms() {
        assert_eq!(
            range("bytes=0-1", 100),
            ByteRange::Partial { start: 0, end: 1 }
        );
        assert_eq!(
            range("bytes=90-500", 100),
            ByteRange::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            range("bytes=-10", 100),
            ByteRange::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            range("bytes=-500", 100),
            ByteRange::Partial { start: 0, end: 99 }
        );
        assert_eq!(range("bytes=100-", 100), ByteRange::Unsatisfiable);
        assert_eq!(range("bytes=-0", 100), ByteRange::Unsatisfiable);
        // Ignored, served whole.
        assert_eq!(range("bytes=0-1,5-6", 100), ByteRange::Full);
        assert_eq!(range("bytes=5-2", 100), ByteRange::Full);
        assert_eq!(range("items=0-1", 100), ByteRange::Full);
        assert_eq!(range("bytes=0-", 0), ByteRange::Full);
    }

    #[test]
    fn open_range_runs_to_end_of_file() {
        let len = 600 * 1024 * 1024;
        assert_eq!(
            range("bytes=0-", len),
            ByteRange::Partial {
                start: 0,
                end: len - 1
            }
        );
    }
}
