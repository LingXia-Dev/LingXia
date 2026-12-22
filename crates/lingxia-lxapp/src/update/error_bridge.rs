use lingxia_error::code;
use lingxia_update::UpdateError;

pub(super) fn update_error(error: lingxia_error::Error) -> UpdateError {
    if crate::error::is_requires_runtime_upgrade(&error) {
        return UpdateError::requires_runtime_upgrade(error.message());
    }
    if crate::error::is_app_incompatible(&error) {
        return UpdateError::incompatible(error.message());
    }
    let message = error.message().to_string();
    match (error.code(), error.reason()) {
        (code::INVALID_ARG, _) => UpdateError::invalid_parameter(message),
        (code::NOT_SUPPORTED, _) | (code::INVALID_STATE, Some("rootSurfaceLocked")) => {
            UpdateError::unsupported(message)
        }
        (code::NOT_FOUND, _) => UpdateError::not_found(message),
        (code::IO, _) => UpdateError::io(message),
        _ => UpdateError::runtime(message),
    }
}
