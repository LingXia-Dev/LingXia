use crate::i18n::{js_error, js_error_from_business_code_with_detail, js_invalid_parameter_error};
use crate::url::{is_http_url, split_url_scheme_host};
use futures::channel::oneshot;
use futures::future::{Either, select};
use lingxia_service::media::{
    MediaKind, MediaObjectFit, PreviewEnd, PreviewMedia, PreviewMediaAdvance, PreviewMediaItem,
};
use lxapp::LxApp;
use rong::{
    HostError, JSArray, JSContext, JSFunc, JSObject, JSResult, JSValue, Promise, RongJSError,
    function::Optional,
};

#[derive(Debug, Clone)]
struct RawPreviewMediaSource {
    path: Option<String>,
    kind: Option<String>,
    rotate: Option<u16>,
    object_fit: Option<String>,
    duration_ms: Option<f64>,
}

/// What the caller passed for one item, kept verbatim so the result hands the source back
/// without the caller re-indexing their own array.
#[derive(Debug, Clone)]
struct SourceMeta {
    /// The path exactly as the caller provided it (before resolution).
    path: String,
    kind: MediaKind,
}

struct AbortListener {
    signal: JSObject,
    callback: JSFunc,
}

struct ParsedPreviewMediaRequest {
    items: Vec<PreviewMediaItem>,
    metas: Vec<SourceMeta>,
    start_index: i32,
    advance: PreviewMediaAdvance,
    show_index_indicator: bool,
    signal: Option<JSObject>,
}

impl AbortListener {
    fn attach(ctx: &JSContext, signal: JSObject) -> JSResult<(Self, oneshot::Receiver<()>)> {
        let add_event_listener = signal.get::<_, JSFunc>("addEventListener").map_err(|_| {
            js_invalid_parameter_error("media.preview signal must be an AbortSignal")
        })?;

        let (abort_tx, abort_rx) = oneshot::channel();
        let callback = JSFunc::new_once(ctx, move || -> JSResult<()> {
            let _ = abort_tx.send(());
            Ok(())
        })?;

        add_event_listener.call::<_, ()>(Some(signal.clone()), ("abort", callback.clone()))?;

        Ok((Self { signal, callback }, abort_rx))
    }

    fn detach(self) {
        if let Ok(remove_event_listener) = self.signal.get::<_, JSFunc>("removeEventListener") {
            let _ = remove_event_listener
                .call::<_, ()>(Some(self.signal.clone()), ("abort", self.callback));
        }
    }
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace MediaApi = crate::media::media_namespace(ctx)?;
        fn preview(
            ts_params = "source: string | PreviewMediaSource | readonly (string | PreviewMediaSource)[], options?: PreviewMediaOptions",
            ts_return = "Promise<PreviewMediaResult>"
        ) = preview_media;
    }
}

/// Show images and videos full screen: one path or source, or a list. Resolves as the preview
/// closes, with why and the item on screen then; a person closing it is not a failure.
///
/// @throws {E_INVALID_ARG} A source or option it cannot take.
/// @throws {E_NOT_FOUND} No file at a local path.
/// @throws {E_PERMISSION_DENIED} A remote item the lxapp's network grant does not cover.
/// @throws {E_ABORT} `signal` aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
///
/// @example
/// ```ts
/// const { reason, index } = await lx.media.preview(['lx://userdata/a.jpg', 'lx://userdata/b.mp4'], { startIndex: 1 });
/// ```
fn preview_media(ctx: JSContext, source: JSValue, options: Optional<JSValue>) -> JSResult<Promise> {
    // A bad argument rejects like every other failure, so one `catch` sees them all.
    match start_preview(&ctx, source, options) {
        Ok(result) => Ok(result),
        Err(error) => {
            Promise::from_future(
                &ctx,
                None,
                async move { Err::<JSObject, RongJSError>(error) },
            )
        }
    }
}

fn start_preview(
    ctx: &JSContext,
    source: JSValue,
    options: Optional<JSValue>,
) -> JSResult<Promise> {
    let ctx = ctx.clone();
    let lxapp = LxApp::from_ctx(&ctx)?;
    let parsed = parse_preview_request(&lxapp, source, options.0)?;
    let ParsedPreviewMediaRequest {
        items,
        metas,
        start_index,
        advance,
        show_index_indicator,
        signal,
    } = parsed;

    if let Some(signal_obj) = signal.as_ref()
        && signal_obj.get::<_, bool>("aborted").unwrap_or(false)
    {
        let aborted = crate::task_object::signal_abort_error(&ctx, signal_obj);
        return Promise::from_future(
            &ctx,
            None,
            async move { Err::<JSObject, RongJSError>(aborted) },
        );
    }

    let (abort_listener, abort_rx) = match signal {
        Some(signal_obj) => {
            let (listener, rx) = AbortListener::attach(&ctx, signal_obj)?;
            (Some(listener), Some(rx))
        }
        None => (None, None),
    };

    let request = PreviewMedia {
        items,
        start_index,
        advance,
        show_index_indicator,
    };

    let session = match lingxia_service::media::preview_media(lxapp.platform.clone(), request) {
        Ok(session) => session,
        Err(err) => {
            if let Some(listener) = abort_listener {
                listener.detach();
            }
            return Err(js_error(err));
        }
    };
    let (_presented, _changes, ending) = session.split();

    let result_ctx = ctx.clone();
    Promise::from_future(&ctx, None, async move {
        // Settles on the native end or the caller's abort. No wall-clock timeout: the preview
        // is a person's screen, closed by them or by the signal; a lost native callback is a
        // bug to fix at its source. Dropping an unfinished `finish` closes the preview.
        let outcome: Option<Result<PreviewEnd, lingxia_error::Error>> = match abort_rx {
            Some(abort_rx) => match select(Box::pin(ending.finish()), abort_rx).await {
                Either::Left((end, _)) => Some(end),
                Either::Right(_) => None,
            },
            None => Some(ending.finish().await),
        };

        let result: JSResult<JSObject> = match outcome {
            Some(end) => end.map_err(js_error).and_then(|raw| {
                let index = clamp_item_index(raw.last_index, metas.len());
                let result = JSObject::new(&result_ctx);
                result.set("reason", preview_close_reason(&raw.reason))?;
                result.set("index", index)?;
                result.set("source", build_source_obj(&result_ctx, index, &metas)?)?;
                Ok(result)
            }),
            None => Err(match abort_listener.as_ref() {
                Some(listener) => {
                    crate::task_object::signal_abort_error(&result_ctx, &listener.signal)
                }
                None => js_abort_error("media.preview aborted"),
            }),
        };

        if let Some(listener) = abort_listener {
            listener.detach();
        }
        result
    })
}

/// Clamp a native-reported item index into the items range.
fn clamp_item_index(index: i64, len: usize) -> u32 {
    let max = len.saturating_sub(1) as i64;
    index.clamp(0, max) as u32
}

/// `{ path, kind }` — the item as the caller passed it.
fn build_source_obj(ctx: &JSContext, index: u32, metas: &[SourceMeta]) -> JSResult<JSObject> {
    let source = JSObject::new(ctx);
    if let Some(meta) = metas.get(index as usize) {
        source.set("path", meta.path.as_str())?;
        let kind = match meta.kind {
            MediaKind::Video => "video",
            MediaKind::Image | MediaKind::Unknown => "image",
        };
        source.set("kind", kind)?;
    }
    Ok(source)
}

/// The items, from one source or a list (a path or a source object each), then the options.
fn parse_preview_request(
    lxapp: &LxApp,
    source: JSValue,
    options: Option<JSValue>,
) -> JSResult<ParsedPreviewMediaRequest> {
    let listed = source.clone().into_object().and_then(JSArray::from_object);
    let sources = match listed {
        Some(list) => {
            let values = list.iter_values()?.collect::<JSResult<Vec<_>>>()?;
            if values.is_empty() {
                return Err(js_invalid_parameter_error(
                    "media.preview requires at least one item",
                ));
            }
            values
                .into_iter()
                .enumerate()
                .map(|(index, value)| raw_source(value, Some(&format!("source[{index}]"))))
                .collect::<JSResult<Vec<_>>>()?
        }
        None => vec![raw_source(source, None)?],
    };
    let options = match options.filter(|value| !value.is_undefined() && !value.is_null()) {
        Some(value) => Some(value.into_object().ok_or_else(|| {
            js_invalid_parameter_error("media.preview options must be an object")
        })?),
        None => None,
    };
    let (start_index, advance, show_index_indicator, signal) = match &options {
        Some(obj) => (
            read_optional_number_field(obj, "startIndex", None)?,
            read_optional_string_field(obj, "advance", None)?,
            read_optional_bool_field(obj, "showIndexIndicator", None)?,
            parse_optional_signal(obj)?,
        ),
        None => (None, None, None, None),
    };
    // Every argument is checked before a path is resolved, which can fail E_NOT_FOUND.
    let start_index = normalize_start_index(start_index)?;
    let advance = parse_advance(advance)?;
    let (items, metas): (Vec<_>, Vec<_>) = sources
        .into_iter()
        .map(|item| parse_media_source(lxapp, item))
        .collect::<JSResult<Vec<_>>>()?
        .into_iter()
        .unzip();
    let show_index_indicator = show_index_indicator.unwrap_or(items.len() > 1);
    Ok(ParsedPreviewMediaRequest {
        items,
        metas,
        start_index,
        advance,
        show_index_indicator,
        signal,
    })
}

/// One item: a bare path, or a source object.
fn raw_source(value: JSValue, context: Option<&str>) -> JSResult<RawPreviewMediaSource> {
    if value.is_string() {
        return Ok(RawPreviewMediaSource {
            path: Some(value.to_rust::<String>()?),
            kind: None,
            rotate: None,
            object_fit: None,
            duration_ms: None,
        });
    }
    let Some(obj) = value.into_object() else {
        return Err(js_invalid_parameter_error(format!(
            "media.preview {} must be a path or a source object",
            context.unwrap_or("source")
        )));
    };
    parse_raw_source_object(&obj, context)
}

fn parse_raw_source_object(
    obj: &JSObject,
    context: Option<&str>,
) -> JSResult<RawPreviewMediaSource> {
    Ok(RawPreviewMediaSource {
        path: read_optional_string_field(obj, "path", context)?,
        kind: read_optional_string_field(obj, "kind", context)?,
        rotate: read_optional_u16_field(obj, "rotation", context)?,
        object_fit: read_optional_string_field(obj, "objectFit", context)?,
        duration_ms: read_optional_number_field(obj, "durationMs", context)?,
    })
}

fn parse_optional_signal(obj: &JSObject) -> JSResult<Option<JSObject>> {
    let Some(signal_value) = get_present_property(obj, "signal") else {
        return Ok(None);
    };
    signal_value
        .into_object()
        .map(Some)
        .ok_or_else(|| js_invalid_parameter_error("media.preview signal must be an AbortSignal"))
}

fn get_present_property(obj: &JSObject, field: &str) -> Option<JSValue> {
    obj.get::<_, JSValue>(field)
        .ok()
        .filter(|value| !value.is_undefined() && !value.is_null())
}

fn read_optional_string_field(
    obj: &JSObject,
    field: &str,
    context: Option<&str>,
) -> JSResult<Option<String>> {
    let Some(value) = get_present_property(obj, field) else {
        return Ok(None);
    };
    if !value.is_string() {
        return Err(invalid_preview_field(context, field, "a string"));
    }
    value
        .to_rust::<String>()
        .map(Some)
        .map_err(|_| invalid_preview_field(context, field, "a string"))
}

fn read_optional_number_field(
    obj: &JSObject,
    field: &str,
    context: Option<&str>,
) -> JSResult<Option<f64>> {
    let Some(value) = get_present_property(obj, field) else {
        return Ok(None);
    };
    if !value.is_number() {
        return Err(invalid_preview_field(context, field, "a number"));
    }
    value
        .to_rust::<f64>()
        .map(Some)
        .map_err(|_| invalid_preview_field(context, field, "a number"))
}

fn read_optional_bool_field(
    obj: &JSObject,
    field: &str,
    context: Option<&str>,
) -> JSResult<Option<bool>> {
    let Some(value) = get_present_property(obj, field) else {
        return Ok(None);
    };
    if !value.is_boolean() {
        return Err(invalid_preview_field(context, field, "a boolean"));
    }
    value
        .to_rust::<bool>()
        .map(Some)
        .map_err(|_| invalid_preview_field(context, field, "a boolean"))
}

fn read_optional_u16_field(
    obj: &JSObject,
    field: &str,
    context: Option<&str>,
) -> JSResult<Option<u16>> {
    let Some(value) = get_present_property(obj, field) else {
        return Ok(None);
    };
    if !value.is_number() {
        return Err(invalid_preview_field(context, field, "an integer"));
    }
    let number = value
        .to_rust::<f64>()
        .map_err(|_| invalid_preview_field(context, field, "an integer"))?;
    if !number.is_finite() || number.fract() != 0.0 || number < 0.0 || number > u16::MAX as f64 {
        return Err(invalid_preview_field(context, field, "an integer"));
    }
    Ok(Some(number as u16))
}

fn invalid_preview_field(context: Option<&str>, field: &str, expected: &str) -> RongJSError {
    js_invalid_parameter_error(format!(
        "media.preview {} must be {}",
        field_label(context, field),
        expected
    ))
}

fn field_label(context: Option<&str>, field: &str) -> String {
    match context {
        Some(prefix) if !prefix.is_empty() => format!("{}.{}", prefix, field),
        _ => field.to_string(),
    }
}

fn parse_media_source(
    lxapp: &LxApp,
    item: RawPreviewMediaSource,
) -> JSResult<(PreviewMediaItem, SourceMeta)> {
    let raw_path = item
        .path
        .ok_or_else(|| js_invalid_parameter_error("media.preview item requires path"))?;
    let normalized_path = resolve_preview_path(lxapp, raw_path.as_str())?;
    let media_type = parse_media_kind(item.kind, normalized_path.as_str())?;

    let item = PreviewMediaItem {
        media_type,
        path: normalized_path,
        rotate: parse_rotation(item.rotate)?,
        object_fit: parse_object_fit(item.object_fit)?,
        duration_ms: normalize_duration_ms(item.duration_ms, "media.preview durationMs")?,
    };
    let meta = SourceMeta {
        path: raw_path,
        kind: media_type,
    };
    Ok((item, meta))
}

/// The platforms say `manual` for the person closing it and `error` for a playback failure.
fn preview_close_reason(raw: &str) -> &str {
    match raw {
        "manual" => "user",
        "error" => "failed",
        other => other,
    }
}

fn parse_advance(value: Option<String>) -> JSResult<PreviewMediaAdvance> {
    let Some(raw) = value else {
        return Ok(PreviewMediaAdvance::Manual);
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "wait" => Ok(PreviewMediaAdvance::Manual),
        "next" => Ok(PreviewMediaAdvance::Next),
        "loop" => Ok(PreviewMediaAdvance::Loop),
        _ => Err(js_invalid_parameter_error(format!(
            "media.preview invalid advance: {}",
            raw
        ))),
    }
}

fn normalize_duration_ms(value: Option<f64>, field_name: &str) -> JSResult<Option<u64>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    if !raw.is_finite() || raw < 0.0 {
        return Err(js_invalid_parameter_error(format!(
            "{} must be a finite non-negative number",
            field_name
        )));
    }
    if raw == 0.0 {
        return Ok(None);
    }
    Ok(Some(raw.round().min(u64::MAX as f64) as u64))
}

fn normalize_start_index(value: Option<f64>) -> JSResult<i32> {
    let Some(raw) = value else {
        return Ok(0);
    };
    if !raw.is_finite() || raw.fract() != 0.0 {
        return Err(js_invalid_parameter_error(
            "media.preview startIndex must be a finite integer",
        ));
    }
    Ok(raw.clamp(i32::MIN as f64, i32::MAX as f64) as i32)
}

fn parse_media_kind(value: Option<String>, path: &str) -> JSResult<MediaKind> {
    let Some(raw) = value else {
        return Ok(infer_media_kind_from_path(path));
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "video" => Ok(MediaKind::Video),
        "image" => Ok(MediaKind::Image),
        _ => Err(js_invalid_parameter_error(format!(
            "media.preview invalid kind: {}",
            raw
        ))),
    }
}

fn infer_media_kind_from_path(path: &str) -> MediaKind {
    let normalized = path
        .split(['?', '#'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    let extension = normalized.rsplit('.').next().unwrap_or("");
    match extension {
        // Universal: supported on all platforms
        "mp4" | "mov" | "m4v" | "3gp" | "3gpp" => MediaKind::Video,
        // Android (ExoPlayer): broad codec support
        #[cfg(target_os = "android")]
        "mkv" | "webm" => MediaKind::Video,
        _ => MediaKind::Image,
    }
}

fn parse_rotation(value: Option<u16>) -> JSResult<Option<u16>> {
    let Some(rotation) = value else {
        return Ok(None);
    };
    match rotation {
        0 | 90 | 180 | 270 => Ok(Some(rotation)),
        _ => Err(js_invalid_parameter_error(format!(
            "media.preview invalid rotation: {}",
            rotation
        ))),
    }
}

fn parse_object_fit(value: Option<String>) -> JSResult<Option<MediaObjectFit>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "cover" => Ok(Some(MediaObjectFit::Cover)),
        "contain" => Ok(Some(MediaObjectFit::Contain)),
        "fill" => Ok(Some(MediaObjectFit::Fill)),
        "fit" => Ok(Some(MediaObjectFit::Fit)),
        _ => Err(js_invalid_parameter_error(format!(
            "media.preview invalid objectFit: {}",
            raw
        ))),
    }
}

/// How a preview `path` is handed to the host.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PreviewPath {
    /// Remote `http://` / `https://` URL, passed through verbatim.
    Remote(String),
    /// Local / `lx://` path that still needs `resolve_accessible_path`.
    Local(String),
}

fn classify_preview_path(raw: &str) -> Result<PreviewPath, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("media.preview item path cannot be empty".to_string());
    }
    if trimmed.contains("[object Object]") {
        return Err(
            "media.preview item path must be a string path, got [object Object]".to_string(),
        );
    }
    if is_http_url(trimmed) {
        Ok(PreviewPath::Remote(trimmed.to_string()))
    } else {
        Ok(PreviewPath::Local(trimmed.to_string()))
    }
}

/// A remote item makes the *host* fetch a caller-supplied URL, so it answers
/// to the same domain policy as `downloadFile` and `openUrl`. Without this the
/// one media API that skips `resolve_accessible_path` would also be the one
/// that skips the network grant.
fn authorize_remote_preview_url(lxapp: &LxApp, url: String) -> JSResult<String> {
    if split_url_scheme_host(&url).is_none() {
        return Err(js_invalid_parameter_error(
            "media.preview item path must be an http(s) URL with a host",
        ));
    }
    use lxapp::network_access::{UrlCheckError, check_url_policy};
    match check_url_policy(lxapp, &url) {
        Ok(()) => Ok(url),
        Err(UrlCheckError::Denied(detail)) => {
            Err(js_error_from_business_code_with_detail(3000, detail))
        }
        Err(error) => Err(js_invalid_parameter_error(error.message())),
    }
}

fn resolve_preview_path(lxapp: &LxApp, raw: &str) -> JSResult<String> {
    match classify_preview_path(raw).map_err(js_invalid_parameter_error)? {
        PreviewPath::Remote(url) => authorize_remote_preview_url(lxapp, url),
        PreviewPath::Local(path) => {
            let resolved = lxapp.resolve_accessible_path(&path).map_err(js_error)?;
            if !resolved.exists() {
                return Err(js_error(lingxia_error::Error::not_found(format!(
                    "media file not found: {raw}"
                ))));
            }
            Ok(resolved.to_string_lossy().into_owned())
        }
    }
}

fn js_abort_error(detail: impl AsRef<str>) -> RongJSError {
    // `AbortError` is what an AbortSignal caller checks for, the same name
    // `video_file.rs` already gives its own abort.
    HostError::new(rong::error::E_ABORT, detail.as_ref())
        .with_name("AbortError")
        .into()
}

#[cfg(test)]
mod tests {
    use super::{PreviewPath, classify_preview_path};

    #[test]
    fn https_image_and_video_pass_through_as_remote_urls() {
        assert_eq!(
            classify_preview_path("https://cdn.example.com/photo.jpg").unwrap(),
            PreviewPath::Remote("https://cdn.example.com/photo.jpg".into())
        );
        assert_eq!(
            classify_preview_path("https://cdn.example.com/clip.mp4").unwrap(),
            PreviewPath::Remote("https://cdn.example.com/clip.mp4".into())
        );
        assert_eq!(
            classify_preview_path("  HTTPS://cdn.example.com/photo.jpg  ").unwrap(),
            PreviewPath::Remote("HTTPS://cdn.example.com/photo.jpg".into())
        );
        assert_eq!(
            classify_preview_path("http://cdn.example.com/photo.jpg").unwrap(),
            PreviewPath::Remote("http://cdn.example.com/photo.jpg".into())
        );
    }

    #[test]
    fn local_and_lx_paths_still_resolve_as_files() {
        assert_eq!(
            classify_preview_path("lx://usercache/a.png").unwrap(),
            PreviewPath::Local("lx://usercache/a.png".into())
        );
        assert_eq!(
            classify_preview_path("/sandbox/photo.jpg").unwrap(),
            PreviewPath::Local("/sandbox/photo.jpg".into())
        );
        assert_eq!(
            classify_preview_path("C:\\Users\\me\\photo.jpg").unwrap(),
            PreviewPath::Local("C:\\Users\\me\\photo.jpg".into())
        );
    }

    #[test]
    fn empty_preview_path_is_rejected() {
        assert!(classify_preview_path("").is_err());
        assert!(classify_preview_path("   ").is_err());
        assert!(classify_preview_path("[object Object]").is_err());
    }
}
