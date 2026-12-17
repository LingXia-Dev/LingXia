//! Shown system dialog answers: what each platform supports, and the
//! runtime-peer `session.operator.*` wire a runtime uses to have the dev
//! session answer a dialog on screen.
//!
//! The runtime claims a token for its spec attempt, arms each shown answer
//! with `present` before the dialog appears, reports the call's `outcome` with
//! `complete`, and at the attempt's end `cancel`s what is still open, waits in
//! `settle` and `release`s the token. [`OperatorPresentation`] is the dev
//! session's side of it.

use crate::system_dialog::KINDS;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A shape of shown answer a platform's operator can carry out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownAnswerShape {
    /// A save under the app's `suggestedName`: `{}`.
    SaveSuggested,
    /// A save under a name the test gives: `{ files: [name] }`.
    SaveNamed,
    /// `SaveNamed` only when the name equals the request's `suggestedName`.
    SaveNamedAsSuggested,
    /// An open of one fixture document: `{ files: [doc] }`.
    OpenOne,
    /// `{ cancel: true }`.
    Cancel,
}

/// What a kind supports on one platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindSupport {
    pub booked: bool,
    pub shown: &'static [ShownAnswerShape],
}

/// The platforms a runtime reports (`lingxia_platform::os_id`).
pub const PLATFORMS: &[&str] = &["android", "ios", "harmony", "macos", "windows"];

const BOOKED: KindSupport = KindSupport {
    booked: true,
    shown: &[],
};

/// `None` for a platform or kind the matrix does not know: callers refuse it.
pub fn support(platform: &str, kind: &str) -> Option<KindSupport> {
    use ShownAnswerShape::*;
    if !PLATFORMS.contains(&platform) || !KINDS.contains(&kind) {
        return None;
    }
    Some(match (platform, kind) {
        ("android", "pick.saveFile") => KindSupport {
            booked: true,
            shown: &[SaveSuggested, SaveNamed, Cancel],
        },
        ("harmony", "pick.saveFile") => KindSupport {
            booked: true,
            shown: &[SaveSuggested, SaveNamedAsSuggested, Cancel],
        },
        ("android" | "harmony", "pick.file.readwrite") => KindSupport {
            booked: true,
            shown: &[OpenOne, Cancel],
        },
        _ => BOOKED,
    })
}

/// Whether a platform's operator can create fixture documents.
pub fn supports_documents(platform: &str) -> bool {
    matches!(platform, "android" | "harmony")
}

/// A fixture body is uploaded in chunks; larger ones are refused.
pub const MAX_DOCUMENT_BYTES: usize = 1024 * 1024;

/// Why a fixture or shown save name is not one safe path component.
pub fn check_name(name: &str) -> Result<(), String> {
    let why = if name.is_empty() {
        "is empty"
    } else if name.len() > 255 {
        "is longer than 255 bytes"
    } else if name == "." || name == ".." || name.starts_with('.') {
        "starts with a dot"
    } else if name.contains(['/', '\\']) {
        "is a path, not a file name"
    } else if name.chars().any(char::is_control) {
        "holds a control character"
    } else {
        return Ok(());
    };
    Err(format!("the file name {name:?} {why}"))
}

/// `session.operator.ensure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnsureParams {
    pub run_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// `session.operator.claim`: one token per spec attempt of a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClaimParams {
    pub run_id: String,
    pub attempt: u64,
    /// Bumps on every dev reconnect of the runtime.
    pub runtime_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClaimResult {
    pub token: String,
}

/// The answer the operator carries out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum WireShown {
    /// `{ "save": {} }`: the request's `suggestedName`.
    Save {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// `{ "open": { "document": "doc-…" } }`, an id from `document.create`.
    Open { document: String },
    /// `{ "cancel": true }`.
    Cancel(bool),
}

/// `session.operator.present`, sent right before the app's dialog appears.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PresentParams {
    pub token: String,
    /// Minted by the runtime before it sends: a `cancel` can name the drive even when this
    /// request's answer never arrives.
    pub request_id: String,
    pub appid: String,
    pub kind: String,
    pub answer: WireShown,
    /// The app's request (`suggestedName`, `filters`).
    pub request: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PresentResult {
    pub armed: bool,
    /// The `requestId` the present sent.
    pub request_id: String,
}

/// `session.operator.cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelParams {
    pub token: String,
    pub request_id: String,
    /// `armFailed`, `revoked`, `dropped`, `completionLost`, `attemptEnded`.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum WireOutcome {
    Ok { name: String, grant: String },
    Canceled,
    Error { code: String, message: String },
}

/// `session.operator.complete`: the app's call settled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompleteParams {
    pub token: String,
    pub request_id: String,
    pub outcome: WireOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriveStatus {
    Performed,
    Failed,
    Canceled,
}

/// One drive as the dev session ran it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveReport {
    pub request_id: String,
    pub status: DriveStatus,
    /// `await`, `navigate`, `name`, `confirm`, `choose`, `close`, `dismiss`, `recover`.
    pub step: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<DriveError>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompleteResult {
    pub drive: DriveReport,
}

/// `session.operator.settle` and `release`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TokenParams {
    pub token: String,
}

/// Every drive of the token at a terminal state, any owned dialog left dismissed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleResult {
    pub drives: Vec<DriveReport>,
    /// A dialog of the app was still up and the operator dismissed it.
    pub dismissed: bool,
    /// What could not be proven gone (a dialog, a recovery).
    #[serde(default)]
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseResult {
    pub canceled: u64,
    pub dismissed: bool,
}

/// `session.operator.document.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentCreateParams {
    pub token: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentCreated {
    /// Meaningful only under the token that created it.
    pub id: String,
    pub name: String,
    /// The grant URI a pick of exactly this document returns, compared after
    /// percent-decoding (Android `…downloads.documents/document/msf:<id>`).
    pub grant: String,
}

/// `session.operator.document.write`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentWriteParams {
    pub token: String,
    pub id: String,
    pub text: String,
}

/// `session.operator.document.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentRemoveParams {
    pub token: String,
    pub id: String,
}

/// A refusal: `code` from `methods::session::operator::code` or a generic slug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireError {
    pub code: String,
    pub message: String,
}

/// The dev session's side of the runtime-peer methods. `runtime` is the
/// connection the request came on; a token is accepted only from the
/// connection that claimed it.
pub trait OperatorPresentation: Send + Sync {
    fn claim(&self, runtime: u64, params: ClaimParams) -> Result<ClaimResult, WireError>;
    /// Answers once the drive is armed: no matching dialog is already up.
    fn present(&self, runtime: u64, params: PresentParams) -> Result<PresentResult, WireError>;
    fn cancel(&self, runtime: u64, params: CancelParams) -> Result<Value, WireError>;
    fn complete(&self, runtime: u64, params: CompleteParams) -> Result<CompleteResult, WireError>;
    fn settle(&self, runtime: u64, params: TokenParams) -> Result<SettleResult, WireError>;
    fn release(&self, runtime: u64, params: TokenParams) -> Result<ReleaseResult, WireError>;
    fn document_create(
        &self,
        runtime: u64,
        params: DocumentCreateParams,
    ) -> Result<DocumentCreated, WireError>;
    fn document_write(&self, runtime: u64, params: DocumentWriteParams) -> Result<(), WireError>;
    fn document_remove(&self, runtime: u64, params: DocumentRemoveParams) -> Result<(), WireError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_row_on_every_platform_and_shown_answers_are_rare() {
        for platform in PLATFORMS {
            for kind in KINDS {
                let row = support(platform, kind)
                    .unwrap_or_else(|| panic!("{platform} has no row for {kind}"));
                assert!(row.booked, "{platform} {kind}");
                let shown = !row.shown.is_empty();
                assert_eq!(
                    shown,
                    matches!(*platform, "android" | "harmony")
                        && matches!(*kind, "pick.saveFile" | "pick.file.readwrite"),
                    "{platform} {kind}"
                );
            }
        }
        assert!(support("linux", "pick.file").is_none());
        assert!(support("android", "pick.directory").is_none());
    }

    #[test]
    fn harmony_saves_only_under_the_suggested_name() {
        let harmony = support("harmony", "pick.saveFile").unwrap().shown;
        assert!(harmony.contains(&ShownAnswerShape::SaveNamedAsSuggested));
        assert!(!harmony.contains(&ShownAnswerShape::SaveNamed));
    }

    #[test]
    fn names_are_one_safe_path_component() {
        assert!(check_name("灵霞测试-笔记.md").is_ok());
        assert!(check_name(&"a".repeat(255)).is_ok());
        for bad in ["", ".", "..", ".hidden", "a/b", "a\\b", "a\u{0}b", "a\nb"] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
        // 86 three-byte characters: 258 bytes.
        assert!(check_name(&"灵".repeat(86)).is_err());
    }

    #[test]
    fn the_shown_answer_and_outcome_keep_their_wire_spelling() {
        let save: WireShown = serde_json::from_str(r#"{"save":{}}"#).unwrap();
        assert_eq!(save, WireShown::Save { name: None });
        let open: WireShown = serde_json::from_str(r#"{"open":{"document":"doc-1"}}"#).unwrap();
        assert_eq!(
            open,
            WireShown::Open {
                document: "doc-1".into()
            }
        );
        assert_eq!(
            serde_json::to_string(&WireShown::Cancel(true)).unwrap(),
            r#"{"cancel":true}"#
        );
        let ok = serde_json::to_value(WireOutcome::Ok {
            name: "n".into(),
            grant: "g".into(),
        })
        .unwrap();
        assert_eq!(
            ok,
            serde_json::json!({ "status": "ok", "name": "n", "grant": "g" })
        );
        assert_eq!(
            serde_json::to_value(WireOutcome::Canceled).unwrap()["status"],
            "canceled"
        );
    }
}
