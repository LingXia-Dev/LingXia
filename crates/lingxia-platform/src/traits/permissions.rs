//! Runtime permissions: notifications and the device permissions an lxapp asks for.

use std::future::Future;

use lingxia_error::Error;

/// Where a permission stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionState {
    Granted,
    Denied,
    /// The person has not been asked yet; a request would prompt.
    NotAsked,
}

impl PermissionState {
    /// The word every SDK answers with: `granted`, `denied` or `default`.
    pub fn from_native(word: &str) -> Result<Self, Error> {
        match word {
            "granted" => Ok(Self::Granted),
            "denied" => Ok(Self::Denied),
            "default" => Ok(Self::NotAsked),
            other => Err(Error::internal(format!(
                "unknown permission state from the platform: {other:?}"
            ))),
        }
    }

    /// The `lx.device.permission` word: `granted`, `denied` or `prompt`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::Denied => "denied",
            Self::NotAsked => "prompt",
        }
    }
}

/// A device permission an lxapp can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    Location,
    Camera,
    Photos,
    Microphone,
}

impl PermissionKind {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "location" => Some(Self::Location),
            "camera" => Some(Self::Camera),
            "photos" => Some(Self::Photos),
            "microphone" => Some(Self::Microphone),
            _ => None,
        }
    }

    /// The name the SDKs take.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Location => "location",
            Self::Camera => "camera",
            Self::Photos => "photos",
            Self::Microphone => "microphone",
        }
    }
}

/// Reads may wait on the OS (a settings query answered on its own thread), so
/// they are async like the requests.
pub trait Permissions: Send + Sync + 'static {
    /// Never prompts.
    fn notification_permission(
        &self,
    ) -> impl Future<Output = Result<PermissionState, Error>> + Send;

    /// Prompts where the OS has a prompt and the person has not answered;
    /// otherwise reports the setting.
    fn request_notification_permission(
        &self,
    ) -> impl Future<Output = Result<PermissionState, Error>> + Send;

    /// Never prompts.
    fn permission(
        &self,
        kind: PermissionKind,
    ) -> impl Future<Output = Result<PermissionState, Error>> + Send;

    fn request_permission(
        &self,
        kind: PermissionKind,
    ) -> impl Future<Output = Result<PermissionState, Error>> + Send;

    /// Opens the system settings where the person changes `name`: a `PermissionKind` name or
    /// `notifications`. Resolves once they are asked to open, not when the person returns.
    fn open_permission_settings(
        &self,
        name: &'static str,
    ) -> impl Future<Output = Result<(), Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_words_map_to_states_and_back_to_js_words() {
        for (native, state, js) in [
            ("granted", PermissionState::Granted, "granted"),
            ("denied", PermissionState::Denied, "denied"),
            ("default", PermissionState::NotAsked, "prompt"),
        ] {
            let parsed = PermissionState::from_native(native).unwrap();
            assert_eq!(parsed, state);
            assert_eq!(parsed.as_str(), js);
        }
        assert!(PermissionState::from_native("prompt").is_err());
        assert!(PermissionState::from_native("").is_err());
    }
}
