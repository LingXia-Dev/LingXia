//! System dialogs: the kinds a test can answer and the dialog operator's wire
//! types (`session.operator.*`).

use serde::{Deserialize, Serialize};

/// Every system dialog kind, as `SystemDialogKind` in `@lingxia/logic/automation` spells it.
pub const KINDS: &[&str] = &[
    "pick.file",
    "pick.file.readwrite",
    "pick.saveFile",
    "openFile",
    "pick.media",
    "pick.capture",
    "pick.code",
    "share",
    "openExternal",
];

/// The protocol the iOS operator speaks; `DialogOperator.swift` holds the same number.
pub const IOS_OPERATOR_PROTOCOL: u32 = 1;
/// The protocol the Android operator speaks; `Protocol.kt` holds the same number.
pub const ANDROID_OPERATOR_PROTOCOL: u32 = 1;
/// Android API levels a phone has passed the operator's device checks on.
pub const ANDROID_VERIFIED_API: &[u32] = &[29, 31, 34];
/// MediaStore's `relative_path` and `is_pending` need Android 10.
pub const ANDROID_MIN_API: u32 = 29;

/// `session.operator.doctor` and `ensure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorDoctor {
    pub platform: String,
    /// `uiautomation`, `uitest`, `xcuitest`; none where nothing can run.
    pub backend: Option<String>,
    pub state: OperatorState,
    /// `run:<runId>` or `lxdev`.
    pub holder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The first 12 hex digits of the operator artifact's SHA-256.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OperatorState {
    Unavailable,
    Stopped,
    Building,
    Starting,
    Ready,
    Busy,
    Failed,
}

/// The dialog a snapshot or an act saw.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogInfo {
    pub class: DialogClass,
    /// The lx kind, when the class names one; for an iOS prompt, the permission asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The OS package drawing the dialog.
    pub package: String,
    pub generation: u64,
    pub snapshot: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DialogClass {
    SavePicker,
    OpenPicker,
    /// Dismiss-only on Android; on iOS a `click` on a ref presses a button of a prompt
    /// that carries the app's own usage text.
    Permission,
    /// Dismiss-only.
    Share,
}

/// One node of a snapshot, in `lxdev page snapshot`'s vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotNode {
    #[serde(rename = "ref")]
    pub reference: String,
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub editable: bool,
    pub enabled: bool,
    /// Picked in a list (HarmonyOS reports it; Android leaves it out).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub selected: bool,
    /// `[x, y, width, height]` in screen pixels.
    pub bounds: [i32; 4],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<SnapshotNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Button,
    TextField,
    Text,
    Cell,
    List,
    Image,
    Switch,
    Checkbox,
    Other,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::TextField => "textField",
            Self::Text => "text",
            Self::Cell => "cell",
            Self::List => "list",
            Self::Image => "image",
            Self::Switch => "switch",
            Self::Checkbox => "checkbox",
            Self::Other => "other",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_the_typescript_union() {
        let source = include_str!("../../../packages/lingxia-logic/src/automation/index.ts");
        let union = source
            .split("export type SystemDialogKind =")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .expect("SystemDialogKind union");
        let kinds: Vec<&str> = union
            .split('|')
            .map(|arm| arm.trim().trim_matches('\''))
            .filter(|arm| !arm.is_empty())
            .collect();
        assert_eq!(kinds, KINDS);
    }

    #[test]
    fn every_operator_method_has_its_peers() {
        use crate::methods::session::operator::{PEERS, PREFIX};
        let source = include_str!("lib.rs");
        let declared: Vec<&str> = source
            .match_indices("\"session.operator.")
            .map(|(at, _)| {
                let rest = &source[at + 1..];
                &rest[..rest.find('"').unwrap()]
            })
            .filter(|name| *name != PREFIX)
            .collect();
        assert!(!declared.is_empty());
        for name in &declared {
            assert!(
                PEERS
                    .iter()
                    .any(|(method, peers)| method == name && !peers.is_empty()),
                "{name} has no peer in operator::PEERS"
            );
        }
        assert_eq!(PEERS.len(), declared.len(), "PEERS lists a method twice");
    }

    #[test]
    fn a_method_is_refused_from_the_wrong_peer_and_when_unlisted() {
        use crate::methods::session::operator::{self as op, Peer, allows};
        assert!(allows(op::SNAPSHOT, Peer::Client));
        assert!(!allows(op::SNAPSHOT, Peer::Runtime));
        assert!(allows(op::PRESENT, Peer::Runtime));
        assert!(!allows(op::PRESENT, Peer::Client));
        assert!(allows(op::DOCTOR, Peer::Runtime) && allows(op::DOCTOR, Peer::Client));
        assert!(!allows("session.operator.snapshot.raw", Peer::Client));
    }
}
