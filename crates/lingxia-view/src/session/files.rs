//! Files a platform hands a page: pasted into an editor, or dropped on an `onDrop` element.
//! The platform copies each into the owning lxapp's temp storage first; the page sees only the
//! `lx://temp/<token>` grant, never a native path.
use serde::{Deserialize, Serialize};

/// One copied file, as the frame contract's `HostFile` and the page's `PastedFile`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HostFile {
    pub path: String,
    #[serde(rename = "type")]
    pub mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub size: u64,
}

/// A drop of files on the page: the frame contract's `FileDrop`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileDrop {
    pub files: Vec<HostFile>,
    #[serde(default)]
    pub omitted: Option<Vec<String>>,
}

const TEMP: &str = "lx://temp/";
const MAX_NAME_BYTES: usize = 255;
const MAX_TOKEN_BYTES: usize = 128;

fn printable(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

/// Refuses anything but temp grants: a native path would expose the host's file system.
pub(crate) fn check(files: &[HostFile]) -> Result<(), String> {
    if files.len() > crate::protocol::limits::TRANSFER_FILES {
        return Err("VIEW_INPUT: too many files".into());
    }
    for file in files {
        let token = file.path.strip_prefix(TEMP).unwrap_or_default();
        let path = !token.is_empty()
            && token.len() <= MAX_TOKEN_BYTES
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        let mime = !file.mime.is_empty()
            && file.mime.len() <= MAX_NAME_BYTES
            && file.mime.contains('/')
            && file.mime.bytes().all(|byte| byte.is_ascii_graphic());
        let name = file
            .name
            .as_deref()
            .is_none_or(|name| !name.is_empty() && name.len() <= MAX_NAME_BYTES && printable(name));
        if !path || !mime || !name || file.size > crate::protocol::MAX_FRAME_SAFE_INTEGER {
            return Err("VIEW_INPUT: invalid file".into());
        }
    }
    Ok(())
}

/// Whether `omitted` names `files`, refusing any flavour but `allowed`.
pub(crate) fn omits(omitted: &[String], allowed: &[&str], flavour: &str) -> Result<bool, String> {
    if let Some(other) = omitted
        .iter()
        .find(|name| !allowed.contains(&name.as_str()))
    {
        return Err(format!("VIEW_INPUT: unknown omitted flavour {other:?}"));
    }
    Ok(omitted.iter().any(|name| name == flavour))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> HostFile {
        HostFile {
            path: path.into(),
            mime: "image/png".into(),
            name: Some("Screenshot.png".into()),
            size: 3,
        }
    }

    #[test]
    fn only_temp_grants_pass() {
        assert!(check(&[file("lx://temp/0123abcdef")]).is_ok());
        for path in [
            "/Users/me/Desktop/a.png",
            "file:///tmp/a.png",
            "lx://userdata/a.png",
            "lx://temp/",
            "lx://temp/a/../b",
            "lx://temp/a b",
        ] {
            assert!(check(&[file(path)]).is_err(), "{path}");
        }
        let mut odd = file("lx://temp/abc");
        odd.name = Some("a\nb".into());
        assert!(check(&[odd]).is_err());
        let mut untyped = file("lx://temp/abc");
        untyped.mime = "png".into();
        assert!(check(&[untyped]).is_err());
        let many = vec![file("lx://temp/abc"); crate::protocol::limits::TRANSFER_FILES + 1];
        assert!(check(&many).is_err());
    }
}
