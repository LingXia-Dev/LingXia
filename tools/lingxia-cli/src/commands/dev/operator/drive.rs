//! The operator's primitives over a backend connection, and the flows built
//! on them. Every act names the dialog it expects; the backend revalidates
//! ownership right before it acts.

use super::{ACT_TIMEOUT, Connection, OperatorError, SNAPSHOT_TIMEOUT};
use serde_json::{Value, json};

/// An open drawer eats the first Back; past this the dialog is not leaving.
const MAX_BACKS: usize = 4;

/// One Back's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Back {
    /// The bound dialog is no longer on top.
    pub gone: bool,
    /// A Back was pressed (false: no owned dialog was up).
    pub acted: bool,
    /// The activity record the Back went to.
    pub record: Option<String>,
}

pub(crate) trait Primitives {
    fn snapshot(&mut self) -> Result<Value, OperatorError>;
    fn set_text(
        &mut self,
        dialog: &Value,
        reference: &str,
        text: &str,
    ) -> Result<Value, OperatorError>;
    fn click(&mut self, dialog: &Value, reference: &str) -> Result<Value, OperatorError>;
    /// One Back after a fresh ownership check; `record` binds it to the dialog a previous Back went to.
    fn back(&mut self, record: Option<&str>) -> Result<Back, OperatorError>;
}

/// The dismiss-any check: the dialog belongs to the session's app, any class.
fn any_dialog() -> Value {
    json!({ "class": null, "action": null })
}

pub(crate) struct Ops<'a>(pub &'a mut dyn Connection);

impl Primitives for Ops<'_> {
    fn snapshot(&mut self) -> Result<Value, OperatorError> {
        self.0.call(
            "dialog.snapshot",
            json!({ "expect": any_dialog() }),
            SNAPSHOT_TIMEOUT,
        )
    }

    fn set_text(
        &mut self,
        dialog: &Value,
        reference: &str,
        text: &str,
    ) -> Result<Value, OperatorError> {
        self.0.call(
            "node.setText",
            json!({ "expect": expect_of(dialog), "dialog": dialog, "node": { "ref": reference }, "text": text }),
            ACT_TIMEOUT,
        )
    }

    fn click(&mut self, dialog: &Value, reference: &str) -> Result<Value, OperatorError> {
        self.0.call(
            "node.click",
            json!({ "expect": expect_of(dialog), "dialog": dialog, "node": { "ref": reference } }),
            ACT_TIMEOUT,
        )
    }

    fn back(&mut self, record: Option<&str>) -> Result<Back, OperatorError> {
        let mut args = json!({ "expect": any_dialog() });
        if let Some(record) = record {
            args["dialog"] = json!({ "record": record });
        }
        let reply = self.0.call("dialog.back", args, ACT_TIMEOUT)?;
        Ok(Back {
            gone: reply.get("gone").and_then(Value::as_bool).unwrap_or(false),
            acted: reply.get("acted").and_then(Value::as_bool).unwrap_or(false),
            record: reply
                .get("record")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }
}

/// An act expects the class its snapshot saw.
fn expect_of(dialog: &Value) -> Value {
    json!({ "class": dialog.get("class").cloned().unwrap_or(Value::Null), "action": null })
}

/// The device's binding fields stay with the session; a client sees `DialogInfo`.
pub(crate) fn public_dialog(dialog: &mut Value) {
    if let Some(dialog) = dialog.as_object_mut() {
        dialog.remove("record");
        dialog.remove("window");
    }
}

/// Back, one at a time with a fresh check each, until the app's dialog is gone.
/// `false` when no dialog of the app was up.
pub(crate) fn dismiss(primitives: &mut impl Primitives) -> Result<bool, OperatorError> {
    let mut record: Option<String> = None;
    for _ in 0..MAX_BACKS {
        let back = primitives.back(record.as_deref())?;
        if !back.acted && record.is_none() {
            return Ok(false);
        }
        if back.gone {
            return Ok(true);
        }
        record = back.record.or(record);
    }
    Err(OperatorError::new(
        "failed",
        format!("the dialog was still up after {MAX_BACKS} Backs"),
    ))
}
