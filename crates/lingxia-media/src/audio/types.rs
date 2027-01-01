use serde::{Deserialize, Serialize};

pub use lingxia_platform::traits::audio::{
    Focus, InterruptionPhase, InterruptionReason, RouteOutput, RouteReason,
};
use std::fmt;

/// What a player asks for; the route says where audio actually goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputRequest {
    #[default]
    Auto,
    Speaker,
    Earpiece,
}

impl OutputRequest {
    pub fn as_str(self) -> &'static str {
        match self {
            OutputRequest::Auto => "auto",
            OutputRequest::Speaker => "speaker",
            OutputRequest::Earpiece => "earpiece",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Off,
    One,
    All,
}

impl Repeat {
    pub fn as_str(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::One => "one",
            Repeat::All => "all",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlayerStatus {
    #[default]
    Idle,
    Loading,
    Paused,
    Playing,
    Stopped,
    Ended,
    Failed,
    Disposed,
}

impl PlayerStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PlayerStatus::Idle => "idle",
            PlayerStatus::Loading => "loading",
            PlayerStatus::Paused => "paused",
            PlayerStatus::Playing => "playing",
            PlayerStatus::Stopped => "stopped",
            PlayerStatus::Ended => "ended",
            PlayerStatus::Failed => "failed",
            PlayerStatus::Disposed => "disposed",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Route {
    pub output: RouteOutput,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteChange {
    pub route: Route,
    pub reason: RouteReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interruption {
    pub phase: InterruptionPhase,
    pub reason: InterruptionReason,
    pub should_resume: bool,
    pub resumed: bool,
}

/// Coordinator-level audio failure kind, mapped by Logic into `LxErrorCode`
/// and `LxErrorReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioErrorCode {
    InvalidSource,
    InvalidOptions,
    SourceNotFound,
    Network,
    NetworkDenied,
    UnsupportedFormat,
    OutputUnsupported,
    DecodeFailed,
    SourceTooLarge,
    /// Staging `requested_bytes` of sound would pass the session's temp limit,
    /// which holds `used_bytes` already.
    StorageQuota {
        used_bytes: Option<u64>,
        requested_bytes: Option<u64>,
    },
    /// The device has no room to stage the sound.
    StorageFull,
    Disposed,
    Interrupted,
    /// The lxapp is hidden: it plays again once shown.
    Hidden,
    /// A later command on the same player replaced this one.
    Superseded,
    /// The player has no item to act on yet.
    NotLoaded,
}

impl AudioErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            AudioErrorCode::InvalidSource => "invalid_source",
            AudioErrorCode::InvalidOptions => "invalid_options",
            AudioErrorCode::SourceNotFound => "source_not_found",
            AudioErrorCode::Network | AudioErrorCode::NetworkDenied => "network",
            AudioErrorCode::UnsupportedFormat => "unsupported_format",
            AudioErrorCode::OutputUnsupported => "output_unsupported",
            AudioErrorCode::DecodeFailed => "decode_failed",
            AudioErrorCode::SourceTooLarge => "source_too_large",
            AudioErrorCode::StorageQuota { .. } => "storage_quota",
            AudioErrorCode::StorageFull => "storage_full",
            AudioErrorCode::Disposed => "disposed",
            AudioErrorCode::Interrupted => "interrupted",
            AudioErrorCode::Hidden => "hidden",
            AudioErrorCode::Superseded => "superseded",
            AudioErrorCode::NotLoaded => "not_loaded",
        }
    }

    /// Codes a native backend reports for a failed load or playback.
    pub fn from_native(code: &str) -> AudioErrorCode {
        match code {
            "network" => AudioErrorCode::Network,
            "source_not_found" => AudioErrorCode::SourceNotFound,
            "unsupported_format" => AudioErrorCode::UnsupportedFormat,
            "invalid_source" => AudioErrorCode::InvalidSource,
            "output_unsupported" => AudioErrorCode::OutputUnsupported,
            _ => AudioErrorCode::DecodeFailed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioError {
    pub code: AudioErrorCode,
    pub message: String,
}

impl AudioError {
    pub fn new(code: AudioErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn disposed() -> Self {
        Self::new(AudioErrorCode::Disposed, "the audio object is disposed")
    }

    pub fn superseded(message: impl Into<String>) -> Self {
        Self::new(AudioErrorCode::Superseded, message)
    }
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for AudioError {}
