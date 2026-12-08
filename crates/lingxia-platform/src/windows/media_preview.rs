//! Media-preview routing for Windows.
//!
//! `lx.media.preview` sessions are owned by the UI layer (a dedicated
//! preview window in `lingxia-windows-sdk`); the platform layer only routes
//! the request and the cancel to the shell's native components.

use crate::traits::media_interaction::PreviewMediaRequest;
use lingxia_error::Error;

pub(crate) fn open_preview(request: PreviewMediaRequest) -> Result<(), Error> {
    super::shell::native_components()?
        .open_preview(request)
        .map_err(Error::internal)
}

pub(crate) fn cancel_preview(callback_id: u64) -> Result<(), Error> {
    super::shell::native_components()?
        .cancel_preview(callback_id)
        .map_err(Error::internal)
}
