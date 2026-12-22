use thiserror::Error;

/// The `reason` of a package this runtime refuses to read; Logic lists it in `LxErrorReason`.
pub const APP_INCOMPATIBLE_REASON: &str = "appIncompatible";

/// The `reason` of an app that is not installed and that nothing can install.
pub const APP_NOT_INSTALLED_REASON: &str = "appNotInstalled";

#[derive(Debug, Clone, Error)]
pub enum UpdateError {
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),
    #[error("unsupported operation: {0}")]
    UnsupportedOperation(String),
    #[error("{0}")]
    RequiresRuntimeUpgrade(String),
    /// The package is built for a line this runtime no longer reads; it must be republished.
    #[error("{0}")]
    Incompatible(String),
    #[error("resource not found: {0}")]
    ResourceNotFound(String),
    /// Not installed, and no update provider to install it: `E_NOT_FOUND` `appNotInstalled`.
    #[error("{0}")]
    NotInstalled(String),
    #[error("I/O error: {0}")]
    Io(String),
    /// The device has no room for the package: `E_IO` `storageFull`.
    #[error("the device storage is full: {0}")]
    StorageFull(String),
    #[error("runtime error: {0}")]
    Runtime(String),
}

impl UpdateError {
    pub fn invalid_parameter(detail: impl Into<String>) -> Self {
        Self::InvalidParameter(detail.into())
    }

    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self::UnsupportedOperation(detail.into())
    }

    pub fn requires_runtime_upgrade(detail: impl Into<String>) -> Self {
        Self::RequiresRuntimeUpgrade(detail.into())
    }

    pub fn incompatible(detail: impl Into<String>) -> Self {
        Self::Incompatible(detail.into())
    }

    pub fn not_found(detail: impl Into<String>) -> Self {
        Self::ResourceNotFound(detail.into())
    }

    pub fn not_installed(detail: impl Into<String>) -> Self {
        Self::NotInstalled(detail.into())
    }

    pub fn io(detail: impl Into<String>) -> Self {
        Self::Io(detail.into())
    }

    pub fn runtime(detail: impl Into<String>) -> Self {
        Self::Runtime(detail.into())
    }
}

impl From<std::io::Error> for UpdateError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl From<crate::RuntimeCompatibilityError> for UpdateError {
    fn from(error: crate::RuntimeCompatibilityError) -> Self {
        match error {
            crate::RuntimeCompatibilityError::InvalidCurrentRuntimeVersion { .. } => {
                Self::runtime(error.to_string())
            }
            crate::RuntimeCompatibilityError::InvalidMinRuntime { .. } => {
                Self::invalid_parameter(error.to_string())
            }
            crate::RuntimeCompatibilityError::RequiresRuntimeUpgrade { .. } => {
                Self::requires_runtime_upgrade(error.to_string())
            }
        }
    }
}

impl From<lingxia_provider::ProviderError> for UpdateError {
    fn from(error: lingxia_provider::ProviderError) -> Self {
        match error.code() {
            lingxia_provider::ProviderErrorCode::InvalidRequest => {
                Self::InvalidParameter(error.detail().to_string())
            }
            lingxia_provider::ProviderErrorCode::NotFound => {
                Self::ResourceNotFound(error.detail().to_string())
            }
            lingxia_provider::ProviderErrorCode::PermissionDenied => {
                Self::UnsupportedOperation(error.detail().to_string())
            }
            lingxia_provider::ProviderErrorCode::Network
            | lingxia_provider::ProviderErrorCode::Timeout
            | lingxia_provider::ProviderErrorCode::Server
            | lingxia_provider::ProviderErrorCode::Internal => Self::Runtime(error.to_string()),
        }
    }
}

impl From<UpdateError> for lingxia_error::Error {
    fn from(error: UpdateError) -> Self {
        use lingxia_error::Error;
        match error {
            UpdateError::InvalidParameter(detail) => Error::invalid_arg(detail),
            UpdateError::UnsupportedOperation(detail) => Error::not_supported(detail),
            UpdateError::RequiresRuntimeUpgrade(detail) => Error::business(6002, detail),
            UpdateError::Incompatible(detail) => {
                Error::not_supported(detail).with_reason(APP_INCOMPATIBLE_REASON)
            }
            UpdateError::ResourceNotFound(detail) => Error::not_found(detail),
            UpdateError::NotInstalled(detail) => {
                Error::not_found(detail).with_reason(APP_NOT_INSTALLED_REASON)
            }
            UpdateError::Io(detail) => Error::new(lingxia_error::code::IO, detail),
            UpdateError::StorageFull(detail) => {
                Error::new(lingxia_error::code::IO, detail).with_reason("storageFull")
            }
            UpdateError::Runtime(detail) => Error::internal(detail),
        }
    }
}
