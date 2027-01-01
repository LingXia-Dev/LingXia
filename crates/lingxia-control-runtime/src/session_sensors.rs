//! Dev-only control handlers for `session.sensors.*` (`lxdev sensors`).

use lingxia_automation::SensorAct;
use lingxia_control_protocol::methods::session::sensors as method;
use serde_json::{Value, json};

/// The tag `lxdev` knows a refusal by, in place of the code JS sees.
fn tagged(refusal: String) -> String {
    for (code, tag) in [
        ("E_INVALID_ARG", "usage"),
        ("E_NOT_SUPPORTED", "unsupported"),
        ("E_INVALID_STATE", "unavailable"),
    ] {
        if let Some(message) = refusal
            .strip_prefix(code)
            .and_then(|rest| rest.strip_prefix(": "))
        {
            return format!("({tag}): {message}");
        }
    }
    refusal
}

pub(crate) fn handle(handler: &str, args: Option<Value>) -> Result<Option<Value>, String> {
    let act = match handler {
        method::POSE => SensorAct::Pose(
            serde_json::from_value(args.unwrap_or_else(|| json!({})))
                .map_err(|e| format!("(usage): invalid args for {handler}: {e}"))?,
        ),
        method::SHAKE => SensorAct::Shake,
        method::RESET => {
            lingxia_automation::reset_sensors().map_err(tagged)?;
            return Ok(Some(json!({ "ok": true })));
        }
        other => return Err(format!("unknown session sensors handler: {other}")),
    };
    let length = lingxia_automation::act_on_sensors(act).map_err(tagged)?;
    Ok(Some(
        json!({ "ok": true, "durationMs": length.as_millis() as u64 }),
    ))
}
