use lingxia_error::Error;
use lingxia_messaging::CallbackResult;
use std::future::Future;
use std::sync::Arc;
use tokio::sync::oneshot;

use super::UserChoice;
use crate::subscription::Subscription;

#[derive(Debug, Clone)]
pub struct PreviewMediaItem {
    pub path: String,
    pub media_type: MediaKind,
    pub rotate: Option<u16>,
    pub object_fit: Option<MediaObjectFit>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMediaAdvance {
    #[default]
    Manual,
    Next,
    Loop,
}

impl PreviewMediaAdvance {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Next => "next",
            Self::Loop => "loop",
        }
    }
}

/// What to preview full screen.
#[derive(Debug, Clone)]
pub struct PreviewMedia {
    pub items: Vec<PreviewMediaItem>,
    pub start_index: i32,
    pub advance: PreviewMediaAdvance,
    pub show_index_indicator: bool,
}

/// The native form of [`PreviewMedia`], with the callbacks the platform reports through.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct PreviewMediaRequest {
    pub items: Vec<PreviewMediaItem>,
    pub start_index: i32,
    pub advance: PreviewMediaAdvance,
    pub show_index_indicator: bool,
    /// Callback_id for the final preview result. Fires once when the session
    /// ends (manual/auto/interrupted/error). Payload: serialized
    /// `PreviewMediaResultObj` ({reason, lastIndex}).
    pub callback_id: u64,
    /// Callback_id for the "first frame composited" signal. Fires once when
    /// the first pixel of the underlying media has been painted to screen.
    /// Native MAY skip on degenerate paths (abort before any item rendered,
    /// process tear-down, etc.) — the JS-side `presented` Promise is also
    /// woken by a fallback when `completed` settles, and by a total timeout
    /// after that, so it never hangs. The callback payload, when fired, is
    /// an empty JSON object `{}`.
    pub presented_callback_id: u64,
    /// Stream callback_id for current-item changes. Native fires it with
    /// payload `{"index": N}` whenever the displayed item changes — including
    /// the initially displayed item — for swipes, taps, and auto-advance.
    /// Consecutive duplicates are tolerated (the JS side dedupes); missing
    /// the initial fire is also tolerated (the JS side seeds the snapshot
    /// from startIndex).
    pub change_callback_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaObjectFit {
    Cover,
    Contain,
    Fill,
    Fit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickMediaMode {
    Images,
    Videos,
    Mix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaSource {
    Album,
    Camera,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraFacing {
    Front,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaQuality {
    Original,
    Compressed,
}

#[derive(Debug, Clone)]
pub struct PickMediaRequest {
    pub max_count: u32,
    pub mode: PickMediaMode,
    pub source_types: Vec<MediaSource>,
    pub max_duration_seconds: Option<u32>,
    pub camera_facing: Option<CameraFacing>,
    /// Key of the WebView whose window owns the picker; used on Windows.
    pub owner: Option<String>,
}

impl Default for PickMediaRequest {
    fn default() -> Self {
        Self {
            max_count: 9,
            mode: PickMediaMode::Images,
            source_types: vec![MediaSource::Album, MediaSource::Camera],
            max_duration_seconds: None,
            camera_facing: None,
            owner: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ScanType {
    Aztec = 1,
    Code128 = 2,
    Code39 = 3,
    Code93 = 4,
    Codabar = 5,
    DataMatrix = 6,
    Ean13 = 7,
    Ean8 = 8,
    Itf = 9,
    Pdf417 = 10,
    QrCode = 11,
    UpcA = 12,
    UpcE = 13,
}

impl ScanType {
    pub const fn wire_code(self) -> i32 {
        self as i32
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aztec => "aztec",
            Self::Code128 => "code_128",
            Self::Code39 => "code_39",
            Self::Code93 => "code_93",
            Self::Codabar => "codabar",
            Self::DataMatrix => "data_matrix",
            Self::Ean13 => "ean_13",
            Self::Ean8 => "ean_8",
            Self::Itf => "itf",
            Self::Pdf417 => "pdf417",
            Self::QrCode => "qr_code",
            Self::UpcA => "upc_a",
            Self::UpcE => "upc_e",
        }
    }

    pub fn from_name(value: &str) -> Option<Self> {
        match value {
            "aztec" => Some(Self::Aztec),
            "code_128" => Some(Self::Code128),
            "code_39" => Some(Self::Code39),
            "code_93" => Some(Self::Code93),
            "codabar" => Some(Self::Codabar),
            "data_matrix" => Some(Self::DataMatrix),
            "ean_13" => Some(Self::Ean13),
            "ean_8" => Some(Self::Ean8),
            "itf" => Some(Self::Itf),
            "pdf417" => Some(Self::Pdf417),
            "qr_code" => Some(Self::QrCode),
            "upc_a" => Some(Self::UpcA),
            "upc_e" => Some(Self::UpcE),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScanCodeRequest {
    pub scan_types: Vec<ScanType>,
    pub only_from_camera: bool,
}

impl Default for ScanCodeRequest {
    fn default() -> Self {
        Self {
            scan_types: Vec::new(),
            only_from_camera: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SaveMediaRequest {
    pub file_uri: String,
}

/// One item a media picker answered. Fields are as the platform reported
/// them; each consumer applies its own defaults.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct PickedMedia {
    pub uri: String,
    #[serde(rename = "fileType", default)]
    pub file_type: Option<String>,
    #[serde(rename = "isOriginal", default)]
    pub is_original: Option<bool>,
    #[serde(rename = "fileExt", default)]
    pub file_ext: Option<String>,
    #[serde(rename = "fileName", default)]
    pub file_name: Option<String>,
}

/// What a scanner read. `format` is the platform's own word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedCode {
    pub value: String,
    pub format: String,
}

/// The picker's JSON array, or `Dismissed` for the dismissal error.
pub(crate) fn picked_media(
    native: Result<String, Error>,
) -> Result<UserChoice<Vec<PickedMedia>>, Error> {
    let data = match native {
        Ok(data) => data,
        Err(error) if crate::error::is_user_dismissed(&error) => return Ok(UserChoice::Dismissed),
        Err(error) => return Err(error),
    };
    let parsed: serde_json::Value = serde_json::from_str(&data)
        .map_err(|e| Error::internal(format!("pick.media invalid payload: {e}")))?;
    if !parsed.is_array() {
        return Err(Error::internal(
            "pick.media invalid payload: expected array",
        ));
    }
    serde_json::from_value(parsed)
        .map(UserChoice::Chosen)
        .map_err(|e| Error::internal(format!("pick.media invalid media array payload: {e}")))
}

/// The scanner's `{scanResult, scanType}`, or `Dismissed` for the dismissal error.
pub(crate) fn scanned_code(
    native: Result<String, Error>,
) -> Result<UserChoice<ScannedCode>, Error> {
    let data = match native {
        Ok(data) => data,
        Err(error) if crate::error::is_user_dismissed(&error) => return Ok(UserChoice::Dismissed),
        Err(error) => return Err(error),
    };
    let payload: serde_json::Value = serde_json::from_str(&data)
        .map_err(|e| Error::internal(format!("pick.code invalid payload: {e}")))?;
    let field = |key: &str| {
        payload
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Error::internal(format!("pick.code payload missing string `{key}`")))
    };
    Ok(UserChoice::Chosen(ScannedCode {
        value: field("scanResult")?,
        format: field("scanType")?,
    }))
}

/// A picker or scanner the person closes answers `Dismissed`.
pub trait MediaPicker: Send + Sync + 'static {
    /// Open a native preview session; callers use [`preview_media`].
    #[doc(hidden)]
    fn start_native_preview(&self, request: PreviewMediaRequest) -> Result<(), Error>;
    /// Close the session started with `callback_id`.
    #[doc(hidden)]
    fn close_native_preview(&self, callback_id: u64) -> Result<(), Error>;

    fn pick_media(
        &self,
        request: PickMediaRequest,
    ) -> impl Future<Output = Result<UserChoice<Vec<PickedMedia>>, Error>> + Send;

    fn scan_code(
        &self,
        request: ScanCodeRequest,
    ) -> impl Future<Output = Result<UserChoice<ScannedCode>, Error>> + Send;

    fn save_image_to_photos_album(
        &self,
        request: SaveMediaRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    fn save_video_to_photos_album(
        &self,
        request: SaveMediaRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send;
}

/// How a preview ended: `reason` as the platform words it (`manual`, `auto`,
/// `interrupted`, ..) and the item on screen then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewEnd {
    pub reason: String,
    pub last_index: i64,
}

/// An open preview. Split it to watch its parts on their own.
pub struct PreviewSession {
    presented: oneshot::Receiver<CallbackResult>,
    changes: Subscription<i64>,
    ending: PreviewEnding,
}

impl PreviewSession {
    /// `presented` resolves `true` once the first item is on screen and `false`
    /// if the session ended without saying so; `changes` reports each item the
    /// platform shows; `ending` closes the preview when dropped unfinished.
    pub fn split(
        self,
    ) -> (
        impl Future<Output = bool> + Send + 'static,
        Subscription<i64>,
        PreviewEnding,
    ) {
        let presented = self.presented;
        (
            async move { matches!(presented.await, Ok(CallbackResult::Success(_))) },
            self.changes,
            self.ending,
        )
    }
}

/// The end of a preview. Dropping it before [`Self::finish`] returns closes
/// the preview.
pub struct PreviewEnding {
    done: Option<oneshot::Receiver<CallbackResult>>,
    ids: PreviewIds,
    close: Option<Box<dyn FnOnce(u64) + Send>>,
}

struct PreviewIds {
    done: u64,
    presented: u64,
    changes: u64,
}

impl PreviewEnding {
    pub async fn finish(mut self) -> Result<PreviewEnd, Error> {
        let done = self.done.take().expect("finish runs once");
        let result = done.await;
        self.close = None;
        match result {
            Ok(CallbackResult::Success(json)) => parse_preview_end(&json),
            Ok(CallbackResult::Error(code)) => Err(Error::business(code, "media.preview failed")),
            Err(_) => Err(Error::internal("media.preview callback channel closed")),
        }
    }
}

impl Drop for PreviewEnding {
    fn drop(&mut self) {
        if let Some(close) = self.close.take() {
            lingxia_messaging::remove_callback(self.ids.done);
            close(self.ids.done);
        }
        // A presented signal that never came resolves `false`; the change
        // stream ends.
        lingxia_messaging::remove_callback(self.ids.presented);
        lingxia_messaging::remove_callback(self.ids.changes);
    }
}

fn parse_preview_end(json: &str) -> Result<PreviewEnd, Error> {
    #[derive(serde::Deserialize)]
    struct Raw {
        reason: String,
        #[serde(rename = "lastIndex")]
        last_index: i64,
    }
    let raw: Raw = serde_json::from_str(json)
        .map_err(|e| Error::internal(format!("media.preview invalid payload: {e}")))?;
    if raw.reason.trim().is_empty() {
        return Err(Error::internal(
            "media.preview payload reason must be a non-empty string",
        ));
    }
    Ok(PreviewEnd {
        reason: raw.reason,
        last_index: raw.last_index,
    })
}

fn parse_preview_change(json: &str) -> Option<i64> {
    #[derive(serde::Deserialize)]
    struct Raw {
        index: i64,
    }
    match serde_json::from_str::<Raw>(json) {
        Ok(raw) => Some(raw.index),
        Err(_) => {
            log::warn!("media.preview change payload is not valid JSON: {json}");
            None
        }
    }
}

/// Show `request` full screen.
pub fn preview_media<P: MediaPicker>(
    platform: Arc<P>,
    request: PreviewMedia,
) -> Result<PreviewSession, Error> {
    let (done, done_rx) = lingxia_messaging::get_callback();
    let (presented, presented_rx) = lingxia_messaging::get_callback();
    let (changes, mut changes_rx) = lingxia_messaging::get_stream_callback();
    let native = PreviewMediaRequest {
        items: request.items,
        start_index: request.start_index,
        advance: request.advance,
        show_index_indicator: request.show_index_indicator,
        callback_id: done,
        presented_callback_id: presented,
        change_callback_id: changes,
    };
    if let Err(error) = platform.start_native_preview(native) {
        lingxia_messaging::remove_callback(done);
        lingxia_messaging::remove_callback(presented);
        lingxia_messaging::remove_callback(changes);
        return Err(error);
    }
    let (change_tx, change_subscription) = Subscription::channel(|| {});
    crate::rt::spawn(async move {
        while let Some(report) = changes_rx.recv().await {
            if let CallbackResult::Success(json) = report
                && let Some(index) = parse_preview_change(&json)
                && change_tx.send(index).is_err()
            {
                break;
            }
        }
    });
    let close = move |done: u64| {
        if let Err(error) = platform.close_native_preview(done) {
            log::warn!("closing the media preview failed: {error}");
        }
    };
    Ok(PreviewSession {
        presented: presented_rx,
        changes: change_subscription,
        ending: PreviewEnding {
            done: Some(done_rx),
            ids: PreviewIds {
                done,
                presented,
                changes,
            },
            close: Some(Box::new(close)),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dismissed() -> Error {
        Error::business(2000, "dismissed")
    }

    #[test]
    fn a_media_answer_is_an_array_or_a_dismissal() {
        assert_eq!(
            picked_media(Err(dismissed())).unwrap(),
            UserChoice::Dismissed
        );
        assert!(picked_media(Err(Error::business(3001, "denied"))).is_err());
        for bad in ["null", "{}", "not json", r#"[{"fileType":"image"}]"#] {
            assert!(picked_media(Ok(bad.to_string())).is_err(), "{bad}");
        }
        let chosen = picked_media(Ok(
            r#"[{"uri":"ph://1","fileType":"video","fileName":"a.mov"}]"#.to_string(),
        ))
        .unwrap()
        .chosen()
        .unwrap();
        assert_eq!(chosen[0].file_type.as_deref(), Some("video"));
        assert_eq!(chosen[0].is_original, None);
        assert_eq!(chosen[0].file_name.as_deref(), Some("a.mov"));
    }

    #[test]
    fn a_scan_answer_needs_both_strings() {
        assert_eq!(
            scanned_code(Err(dismissed())).unwrap(),
            UserChoice::Dismissed
        );
        let code = scanned_code(Ok(r#"{"scanResult":"x","scanType":"QR_CODE"}"#.to_string()))
            .unwrap()
            .chosen()
            .unwrap();
        assert_eq!(
            (code.value.as_str(), code.format.as_str()),
            ("x", "QR_CODE")
        );
        assert!(scanned_code(Ok(r#"{"scanResult":"x"}"#.to_string())).is_err());
    }

    #[test]
    fn preview_reports_parse_as_logic_read_them() {
        assert_eq!(
            parse_preview_end(r#"{"reason":"manual","lastIndex":2}"#).unwrap(),
            PreviewEnd {
                reason: "manual".into(),
                last_index: 2
            }
        );
        assert!(parse_preview_end(r#"{"reason":" ","lastIndex":0}"#).is_err());
        assert_eq!(parse_preview_change(r#"{"index":3}"#), Some(3));
        assert_eq!(parse_preview_change("nope"), None);
    }
}
