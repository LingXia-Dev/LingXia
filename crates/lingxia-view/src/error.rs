//! Structured internal errors for `lingxia-view`, keeping the exact `VIEW_*` wire/log `Display` text.
use crate::session::lifecycle::FailureKind;
use std::fmt;

/// Protocol decode and wire-value validation errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    Wire(String),
    Limit(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wire(msg) | Self::Limit(msg) => f.write_str(msg),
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
    /// Types a message by its leading `CODE:` alone, so a code quoted inside another failure's
    /// message never changes how that failure is handled.
    pub fn from_message(message: impl Into<String>) -> Self {
        let msg = message.into();
        if msg == crate::session::FRAME_DECLINED {
            return Self::FrameDeclined;
        }
        if msg == crate::session::AHEAD_REFUSED {
            return Self::AheadRefused;
        }
        if msg.starts_with(crate::session::NOT_READY) {
            return Self::NotReady;
        }
        if msg.starts_with(crate::session::OVERRUN) {
            return Self::Overrun(msg);
        }
        match leading_code(&msg) {
            Some("VIEW_COMPAT") => Self::Compat(msg),
            Some("VIEW_TIMEOUT") => Self::Timeout(msg),
            Some("VIEW_LIMIT") => Self::Protocol(ProtocolError::Limit(msg)),
            Some("VIEW_TAG" | "VIEW_PARENT") => Self::Protocol(ProtocolError::Wire(msg)),
            Some("VIEW_WORKER") => Self::Panic(msg),
            _ => Self::Other(msg),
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

/// The `CODE` of a `CODE: message`: capitals, digits and underscores before the first colon.
fn leading_code(message: &str) -> Option<&str> {
    let (code, _) = message.split_once(':')?;
    (!code.is_empty()
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'))
    .then_some(code)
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

    #[test]
    fn a_code_quoted_inside_another_failure_does_not_type_it() {
        for quoted in [
            "VIEW_PROP: invalid value \"VIEW_TIMEOUT: no\" (at <text>)",
            "VIEW_RENDER: a page threw: VIEW_COMPAT is fine",
            "a page threw VIEW_TIMEOUT: in its own words",
        ] {
            let error = ViewError::from_message(quoted);
            assert_eq!(error.failure_kind(), FailureKind::Candidate, "{quoted}");
            assert_eq!(error.to_string(), quoted);
        }
    }
}
