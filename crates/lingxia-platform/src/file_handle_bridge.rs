//! Shared JSON + scratch-file framing for mobile `fileHandleCall(callbackId, op, argsJson)`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use lingxia_error::Error;
use serde::Deserialize;

use crate::traits::UserChoice;
use crate::traits::file::FileDialogFilter;
use crate::traits::file_handle::{
    DialogStartIn, FileHandleGrant, FileHandleStamp, OpenedFileHandle, SavePayload,
};

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) struct ScratchFile(pub PathBuf);

impl ScratchFile {
    pub fn allocate(cache_dir: &Path, prefix: &str) -> Result<Self, Error> {
        let dir = cache_dir.join("lx-file-handle-scratch");
        fs::create_dir_all(&dir)
            .map_err(|e| Error::io(format!("create scratch dir failed: {e}")))?;
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        Ok(Self(
            dir.join(format!("{prefix}-{}-{seq}", std::process::id())),
        ))
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn filter_extensions(filters: &[FileDialogFilter]) -> Vec<String> {
    filters
        .iter()
        .flat_map(|f| f.extensions.iter().cloned())
        .collect()
}

pub(crate) fn start_in_wire(start_in: &Option<DialogStartIn>) -> Option<String> {
    match start_in {
        Some(DialogStartIn::Path(p)) => Some(p.to_string_lossy().into_owned()),
        Some(DialogStartIn::Grant(g)) => Some(g.0.clone()),
        None => None,
    }
}

pub(crate) fn stage_payload(
    cache_dir: &Path,
    payload: &SavePayload,
) -> Result<(PathBuf, Option<ScratchFile>), Error> {
    match payload {
        SavePayload::StreamFrom(path) => Ok((path.clone(), None)),
        SavePayload::Bytes(bytes) => {
            let scratch = ScratchFile::allocate(cache_dir, "save")?;
            fs::write(&scratch.0, bytes)
                .map_err(|e| Error::io(format!("stage save payload failed: {e}")))?;
            let path = scratch.0.clone();
            Ok((path, Some(scratch)))
        }
    }
}

#[derive(Deserialize)]
struct WireError {
    code: String,
    #[serde(default)]
    reason: Option<String>,
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireStamp {
    name: String,
    size: u64,
    #[serde(default)]
    modified_ns: Option<serde_json::Value>,
    #[serde(default)]
    file_id: Option<String>,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default = "default_true")]
    writable: bool,
    #[serde(default)]
    location: Option<String>,
}

fn default_true() -> bool {
    true
}

impl WireStamp {
    fn into_stamp(self) -> FileHandleStamp {
        let modified_ns = self.modified_ns.and_then(|v| match v {
            serde_json::Value::Number(n) => n.as_i64().map(i128::from),
            serde_json::Value::String(s) => s.parse::<i128>().ok(),
            _ => None,
        });
        FileHandleStamp {
            name: self.name,
            size: self.size,
            modified_ns,
            file_id: self.file_id,
            digest: self.digest,
            writable: self.writable,
            location: self.location,
            refreshed_grant: None,
        }
    }
}

fn map_wire_error(err: WireError) -> Error {
    let base = match err.code.as_str() {
        "E_NOT_FOUND" => Error::not_found(err.message),
        "E_PERMISSION_DENIED" => Error::permission_denied(err.message),
        "E_QUOTA" => Error::new(lingxia_error::code::QUOTA, err.message),
        "E_INVALID_ARG" => Error::invalid_arg(err.message),
        "E_NOT_SUPPORTED" => Error::not_supported(err.message),
        "E_INVALID_STATE" => Error::invalid_state(err.message),
        _ => Error::io(err.message),
    };
    match err.reason.as_deref() {
        Some("accessRevoked") => base.with_reason("accessRevoked"),
        Some("fileReadOnly") => base.with_reason("fileReadOnly"),
        Some("fileTooLarge") => base.with_reason("fileTooLarge"),
        Some("storageFull") => base.with_reason("storageFull"),
        Some("pickerOpen") => base.with_reason("pickerOpen"),
        _ => base,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenWireResponse {
    #[serde(default)]
    canceled: bool,
    #[serde(default)]
    grant: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mime_type: Option<String>,
    #[serde(default)]
    identity: Option<String>,
    #[serde(default)]
    error: Option<WireError>,
}

pub(crate) fn parse_open_response(payload: &str) -> Result<UserChoice<OpenedFileHandle>, Error> {
    let parsed: OpenWireResponse = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse open fileHandle response failed: {e}")))?;
    if let Some(err) = parsed.error {
        return Err(map_wire_error(err));
    }
    if parsed.canceled {
        return Ok(UserChoice::Dismissed);
    }
    let grant = parsed
        .grant
        .ok_or_else(|| Error::internal("open fileHandle missing grant"))?;
    let name = parsed.name.unwrap_or_default();
    Ok(UserChoice::Chosen(OpenedFileHandle {
        grant: FileHandleGrant(grant),
        name,
        mime_type: parsed.mime_type,
        identity: parsed.identity,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveWireResponse {
    #[serde(default)]
    canceled: bool,
    #[serde(default)]
    grant: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mime_type: Option<String>,
    #[serde(default)]
    identity: Option<String>,
    #[serde(default)]
    stamp: Option<WireStamp>,
    #[serde(default)]
    error: Option<WireError>,
}

pub(crate) fn parse_save_response(
    payload: &str,
) -> Result<UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error> {
    let parsed: SaveWireResponse = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse save fileHandle response failed: {e}")))?;
    if let Some(err) = parsed.error {
        return Err(map_wire_error(err));
    }
    if parsed.canceled {
        return Ok(UserChoice::Dismissed);
    }
    let grant = parsed
        .grant
        .ok_or_else(|| Error::internal("save fileHandle missing grant"))?;
    let stamp = parsed
        .stamp
        .ok_or_else(|| Error::internal("save fileHandle missing stamp"))?
        .into_stamp();
    let name = parsed.name.unwrap_or_else(|| stamp.name.clone());
    Ok(UserChoice::Chosen((
        OpenedFileHandle {
            grant: FileHandleGrant(grant),
            name,
            mime_type: parsed.mime_type,
            identity: parsed.identity,
        },
        stamp,
    )))
}

#[derive(Deserialize)]
struct StampWireResponse {
    #[serde(default)]
    stamp: Option<WireStamp>,
    /// Set when the platform re-minted the grant while resolving it.
    #[serde(default)]
    grant: Option<String>,
    #[serde(default)]
    error: Option<WireError>,
}

pub(crate) fn parse_stamp_response(payload: &str) -> Result<FileHandleStamp, Error> {
    let parsed: StampWireResponse = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse fileHandle stamp response failed: {e}")))?;
    if let Some(err) = parsed.error {
        return Err(map_wire_error(err));
    }
    let mut stamp = parsed
        .stamp
        .map(WireStamp::into_stamp)
        .ok_or_else(|| Error::internal("fileHandle response missing stamp"))?;
    stamp.refreshed_grant = parsed.grant.map(FileHandleGrant);
    Ok(stamp)
}

#[derive(Deserialize)]
struct RetainWireResponse {
    #[serde(default)]
    grant: Option<String>,
    #[serde(default)]
    error: Option<WireError>,
}

pub(crate) fn parse_retain_response(
    payload: &str,
    requested: &FileHandleGrant,
) -> Result<FileHandleGrant, Error> {
    let parsed: RetainWireResponse = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse fileHandle retain response failed: {e}")))?;
    if let Some(err) = parsed.error {
        return Err(map_wire_error(err));
    }
    Ok(parsed
        .grant
        .map(FileHandleGrant)
        .unwrap_or_else(|| requested.clone()))
}

#[derive(Deserialize)]
struct UnitWireResponse {
    #[serde(default)]
    error: Option<WireError>,
}

pub(crate) fn parse_unit_response(payload: &str) -> Result<(), Error> {
    let parsed: UnitWireResponse = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse fileHandle response failed: {e}")))?;
    parsed.error.map_or(Ok(()), |err| Err(map_wire_error(err)))
}

#[derive(Deserialize)]
struct RetainedWireResponse {
    #[serde(default)]
    grants: Vec<String>,
    #[serde(default)]
    error: Option<WireError>,
}

pub(crate) fn parse_retained_response(payload: &str) -> Result<Vec<FileHandleGrant>, Error> {
    let parsed: RetainedWireResponse = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse fileHandle retained response failed: {e}")))?;
    if let Some(err) = parsed.error {
        return Err(map_wire_error(err));
    }
    Ok(parsed.grants.into_iter().map(FileHandleGrant).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picker_already_open_keeps_its_code_and_reason() {
        let reply =
            r#"{"error":{"code":"E_INVALID_STATE","reason":"pickerOpen","message":"open"}}"#;
        let err = parse_open_response(reply).unwrap_err();
        assert!(err.is(lingxia_error::code::INVALID_STATE));
        assert_eq!(err.reason(), Some("pickerOpen"));
    }

    #[test]
    fn open_and_save_replies_carry_the_identity() {
        let UserChoice::Chosen(opened) =
            parse_open_response(r#"{"grant":"bookmark:a","name":"n.md","identity":"doc:v:7"}"#)
                .unwrap()
        else {
            panic!("dismissed");
        };
        assert_eq!(opened.identity.as_deref(), Some("doc:v:7"));
        let UserChoice::Chosen(opened) =
            parse_open_response(r#"{"grant":"content://a","name":"n.md"}"#).unwrap()
        else {
            panic!("dismissed");
        };
        assert_eq!(opened.identity, None);

        let saved = r#"{"grant":"bookmark:b","identity":"path:/d/n.md",
            "stamp":{"name":"n.md","size":1,"modifiedNs":"1"}}"#;
        let UserChoice::Chosen((opened, _)) = parse_save_response(saved).unwrap() else {
            panic!("dismissed");
        };
        assert_eq!(opened.identity.as_deref(), Some("path:/d/n.md"));
    }
}
