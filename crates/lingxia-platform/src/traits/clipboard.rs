use lingxia_error::Error;
use std::future::Future;

use super::UserChoice;

/// Representations the product clipboard can round-trip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardKind {
    Text,
    Image,
}

impl ClipboardKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(Self::Text),
            "image" => Some(Self::Image),
            _ => None,
        }
    }
}

/// One write: text or a local image file, never both.
#[derive(Debug, Clone)]
pub enum ClipboardWrite {
    Text(String),
    Image { path: String },
}

/// What to surface from a read. `None` means every representation this host can.
#[derive(Debug, Clone, Default)]
pub struct ClipboardRead {
    pub kind: Option<ClipboardKind>,
    /// Host writes a read image here as a regular file. Required when an image
    /// may be returned; Logic allocates it under the lxapp temp dir.
    pub image_output_path: Option<String>,
}

/// A completed clipboard read.
#[derive(Debug, Clone, Default)]
pub struct ClipboardContents {
    pub text: Option<String>,
    pub image_path: Option<String>,
    pub image_mime: Option<String>,
}

impl ClipboardContents {
    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.image_path.is_none()
    }
}

/// JSON envelope used by Apple / Android / Harmony native adapters.
// Windows and the stub read the clipboard directly.
#[allow(dead_code)]
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub(crate) struct NativeClipboardReply {
    #[serde(default)]
    pub ok: Option<bool>,
    #[serde(default)]
    pub canceled: bool,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default, rename = "imagePath")]
    pub image_path: Option<String>,
    #[serde(default, rename = "imageMime")]
    pub image_mime: Option<String>,
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub error: Option<u32>,
    #[serde(default)]
    pub detail: Option<String>,
}

#[allow(dead_code)]
pub(crate) fn parse_native_reply(payload: &str) -> Result<NativeClipboardReply, Error> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Ok(NativeClipboardReply {
            ok: Some(true),
            ..NativeClipboardReply::default()
        });
    }
    serde_json::from_str(trimmed)
        .map_err(|e| Error::internal(format!("clipboard returned invalid payload: {e}")))
}

#[allow(dead_code)]
impl NativeClipboardReply {
    pub(crate) fn into_unit(self) -> Result<(), Error> {
        self.ensure_ok()?;
        Ok(())
    }

    pub(crate) fn into_contents(self) -> Result<UserChoice<ClipboardContents>, Error> {
        self.ensure_ok()?;
        if self.canceled {
            return Ok(UserChoice::Dismissed);
        }
        Ok(UserChoice::Chosen(ClipboardContents {
            text: self.text,
            image_path: self.image_path.filter(|value| !value.is_empty()),
            image_mime: self.image_mime.filter(|value| !value.is_empty()),
        }))
    }

    pub(crate) fn into_kinds(self) -> Result<UserChoice<Vec<ClipboardKind>>, Error> {
        self.ensure_ok()?;
        if self.canceled {
            return Ok(UserChoice::Dismissed);
        }
        let mut kinds = Vec::new();
        for token in self.types {
            if let Some(kind) = ClipboardKind::parse(&token)
                && !kinds.contains(&kind)
            {
                kinds.push(kind);
            }
        }
        Ok(UserChoice::Chosen(kinds))
    }

    fn ensure_ok(&self) -> Result<(), Error> {
        if let Some(code) = self.error {
            return Err(Error::business(code, "clipboard call failed"));
        }
        if self.ok == Some(false) {
            return Err(Error::internal(
                self.detail
                    .clone()
                    .unwrap_or_else(|| "clipboard operation failed".to_string()),
            ));
        }
        Ok(())
    }
}

/// A paste prompt the person dismisses is `Dismissed`.
pub trait Clipboard: Send + Sync + 'static {
    fn write_clipboard(
        &self,
        item: ClipboardWrite,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    fn read_clipboard(
        &self,
        request: ClipboardRead,
    ) -> impl Future<Output = Result<UserChoice<ClipboardContents>, Error>> + Send;

    fn clear_clipboard(&self) -> impl Future<Output = Result<(), Error>> + Send;

    /// Never prompts.
    fn clipboard_kinds(
        &self,
    ) -> impl Future<Output = Result<UserChoice<Vec<ClipboardKind>>, Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::{ClipboardKind, parse_native_reply};

    #[test]
    fn empty_payload_is_success() {
        let reply = parse_native_reply("").unwrap();
        assert_eq!(reply.ok, Some(true));
        assert!(reply.into_unit().is_ok());
    }

    #[test]
    fn permission_error_is_business_code() {
        let reply = parse_native_reply(r#"{"ok":false,"error":3008,"detail":"denied"}"#).unwrap();
        let error = reply.into_unit().unwrap_err();
        assert_eq!(
            error.reason(),
            Some("clipboardPermissionDenied"),
            "{error:?}"
        );
    }

    #[test]
    fn canceled_read_has_no_payload() {
        let contents = parse_native_reply(r#"{"ok":true,"canceled":true}"#)
            .unwrap()
            .into_contents()
            .unwrap();
        assert!(contents.chosen().is_none());
    }

    #[test]
    fn types_ignore_unknown_tokens() {
        let peeked = parse_native_reply(r#"{"ok":true,"types":["text","html","image","text"]}"#)
            .unwrap()
            .into_kinds()
            .unwrap();
        assert_eq!(
            peeked.chosen().unwrap(),
            [ClipboardKind::Text, ClipboardKind::Image]
        );
    }
}
