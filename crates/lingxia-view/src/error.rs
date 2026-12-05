//! Structured internal errors for `lingxia-view`, keeping the exact `VIEW_*` wire/log `Display` text.
use crate::session::lifecycle::FailureKind;
use std::fmt;

/// Protocol decode and wire-value validation errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    Wire(String),
    Limit(String),
    InvalidValue(String),
    Unsupported(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wire(msg)
            | Self::Limit(msg)
            | Self::InvalidValue(msg)
            | Self::Unsupported(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for ProtocolError {}

/// Structured View session and rendering error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewError {
    Compat(String),
    Timeout(String),
    Overrun(String),
    FrameDeclined,
    NotReady,
    AheadRefused,
    Protocol(ProtocolError),
    Panic(String),
    Other(String),
}

impl ViewError {
    /// Parse a string message into a typed `ViewError` at the crate's legacy boundary.
    pub fn from_message(message: impl Into<String>) -> Self {
        let msg = message.into();
        if msg == crate::session::FRAME_DECLINED {
            Self::FrameDeclined
        } else if msg.starts_with(crate::session::NOT_READY) {
            Self::NotReady
        } else if msg == crate::session::AHEAD_REFUSED {
            Self::AheadRefused
        } else if msg.contains("VIEW_COMPAT") {
            Self::Compat(msg)
        } else if msg.contains("VIEW_TIMEOUT:") {
            Self::Timeout(msg)
        } else if msg.starts_with(crate::session::OVERRUN) {
            Self::Overrun(msg)
        } else if msg.starts_with("VIEW_LIMIT:") {
            Self::Protocol(ProtocolError::Limit(msg))
        } else if msg.starts_with("VIEW_TAG:") || msg.starts_with("VIEW_PARENT:") {
            Self::Protocol(ProtocolError::Wire(msg))
        } else if msg.starts_with("VIEW_WORKER:") {
            Self::Panic(msg)
        } else {
            Self::Other(msg)
        }
    }

    pub fn failure_kind(&self) -> FailureKind {
        match self {
            Self::Compat(_) => FailureKind::Compatibility,
            Self::Timeout(_) => FailureKind::Session,
            _ => FailureKind::Candidate,
        }
    }

    pub fn is_timeout(&self) -> bool {
        matches!(self, Self::Timeout(_))
    }

    pub fn is_frame_declined(&self) -> bool {
        matches!(self, Self::FrameDeclined)
    }

    pub fn is_not_ready(&self) -> bool {
        matches!(self, Self::NotReady)
    }

    pub fn is_ahead_refused(&self) -> bool {
        matches!(self, Self::AheadRefused)
    }
}

impl fmt::Display for ViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compat(msg)
            | Self::Timeout(msg)
            | Self::Overrun(msg)
            | Self::Panic(msg)
            | Self::Other(msg) => f.write_str(msg),
            Self::FrameDeclined => f.write_str(crate::session::FRAME_DECLINED),
            Self::NotReady => f.write_str(crate::session::NOT_READY),
            Self::AheadRefused => f.write_str(crate::session::AHEAD_REFUSED),
            Self::Protocol(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl std::error::Error for ViewError {}

impl From<ProtocolError> for ViewError {
    fn from(err: ProtocolError) -> Self {
        Self::Protocol(err)
    }
}

impl From<String> for ViewError {
    fn from(msg: String) -> Self {
        Self::from_message(msg)
    }
}

impl From<&str> for ViewError {
    fn from(msg: &str) -> Self {
        Self::from_message(msg)
    }
}

impl From<ViewError> for String {
    fn from(err: ViewError) -> Self {
        err.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_and_preserves_display_text() {
        assert_eq!(
            ViewError::from_message("VIEW_COMPAT: newer host").failure_kind(),
            FailureKind::Compatibility
        );
        assert_eq!(
            ViewError::from_message("VIEW_TIMEOUT: budget").failure_kind(),
            FailureKind::Session
        );
        assert!(ViewError::from_message(crate::session::FRAME_DECLINED).is_frame_declined());
        assert!(ViewError::from_message(crate::session::NOT_READY).is_not_ready());
        assert!(ViewError::from_message(crate::session::AHEAD_REFUSED).is_ahead_refused());
        assert_eq!(
            ViewError::FrameDeclined.to_string(),
            crate::session::FRAME_DECLINED
        );
        assert_eq!(ViewError::NotReady.to_string(), crate::session::NOT_READY);
        assert_eq!(
            ViewError::AheadRefused.to_string(),
            crate::session::AHEAD_REFUSED
        );
        assert_eq!(
            ViewError::from_message("VIEW_TAG: bad tag"),
            ViewError::Protocol(ProtocolError::Wire("VIEW_TAG: bad tag".into()))
        );
        assert_eq!(
            ViewError::from_message("VIEW_LIMIT: too many nodes"),
            ViewError::Protocol(ProtocolError::Limit("VIEW_LIMIT: too many nodes".into()))
        );
    }
}
