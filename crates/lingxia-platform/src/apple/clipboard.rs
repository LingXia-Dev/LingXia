use crate::traits::UserChoice;
use crate::traits::clipboard::{
    Clipboard, ClipboardContents, ClipboardKind, ClipboardRead, ClipboardWrite, parse_native_reply,
};

use super::Platform;
use super::ffi;
use lingxia_error::Error;

impl Clipboard for Platform {
    async fn write_clipboard(&self, item: ClipboardWrite) -> Result<(), Error> {
        let payload = match &item {
            ClipboardWrite::Text(text) => ffi::clipboard_write("text", text),
            ClipboardWrite::Image { path } => ffi::clipboard_write("image", path),
        };
        parse_native_reply(&payload)?.into_unit()
    }

    async fn read_clipboard(
        &self,
        request: ClipboardRead,
    ) -> Result<UserChoice<ClipboardContents>, Error> {
        let kind = request.kind.map(ClipboardKind::as_str).unwrap_or("");
        let dest = request.image_output_path.as_deref().unwrap_or("");
        let payload = ffi::clipboard_read(kind, dest);
        parse_native_reply(&payload)?.into_contents()
    }

    async fn clear_clipboard(&self) -> Result<(), Error> {
        parse_native_reply(&ffi::clipboard_clear())?.into_unit()
    }

    async fn clipboard_kinds(&self) -> Result<UserChoice<Vec<ClipboardKind>>, Error> {
        parse_native_reply(&ffi::clipboard_types())?.into_kinds()
    }
}
