use crate::traits::UserChoice;
use crate::traits::clipboard::{
    Clipboard, ClipboardContents, ClipboardKind, ClipboardRead, ClipboardWrite, parse_native_reply,
};

use super::Platform;
use lingxia_error::Error;

fn call_clipboard(
    method: &str,
    args: &[&str],
) -> impl std::future::Future<Output = Result<String, Error>> {
    let method = method.to_string();
    let args: Vec<String> = args.iter().map(|value| value.to_string()).collect();
    async move {
        let payload = crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            let mut forwarded: Vec<&str> = args.iter().map(String::as_str).collect();
            forwarded.push(&callback_id);
            lingxia_messaging::arkts::call_arkts(&method, &forwarded)
                .map_err(|e| Error::internal(format!("Failed to call clipboard: {e}")))
        })
        .await?;
        Ok(payload)
    }
}

impl Clipboard for Platform {
    async fn write_clipboard(&self, item: ClipboardWrite) -> Result<(), Error> {
        let payload = match &item {
            ClipboardWrite::Text(text) => call_clipboard("clipboardWrite", &["text", text]).await?,
            ClipboardWrite::Image { path } => {
                call_clipboard("clipboardWrite", &["image", path]).await?
            }
        };
        parse_native_reply(&payload)?.into_unit()
    }

    async fn read_clipboard(
        &self,
        request: ClipboardRead,
    ) -> Result<UserChoice<ClipboardContents>, Error> {
        let kind = request.kind.map(ClipboardKind::as_str).unwrap_or("");
        let dest = request.image_output_path.as_deref().unwrap_or("");
        let payload = call_clipboard("clipboardRead", &[kind, dest]).await?;
        parse_native_reply(&payload)?.into_contents()
    }

    async fn clear_clipboard(&self) -> Result<(), Error> {
        parse_native_reply(&call_clipboard("clipboardClear", &[]).await?)?.into_unit()
    }

    async fn clipboard_kinds(&self) -> Result<UserChoice<Vec<ClipboardKind>>, Error> {
        parse_native_reply(&call_clipboard("clipboardTypes", &[]).await?)?.into_kinds()
    }
}
