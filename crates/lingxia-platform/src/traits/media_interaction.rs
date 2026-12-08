use lingxia_error::Error;
use std::future::Future;

use super::UserChoice;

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
    /// Preview media. Keeps callback_id pattern for AbortSignal support.
    fn preview_media(&self, request: PreviewMediaRequest) -> Result<(), Error>;
    fn cancel_preview(&self, callback_id: u64) -> Result<(), Error>;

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
}
