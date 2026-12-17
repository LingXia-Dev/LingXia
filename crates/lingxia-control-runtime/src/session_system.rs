//! Dev-only control handlers for `session.system.*` (`t.app.system.answer` /
//! `requests` / `clear`).

use lingxia_control_protocol::methods::session::system as method;
use lingxia_platform::system_answer;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BookArgs {
    kind: String,
    #[serde(default)]
    answer: Value,
    /// The app whose dialog it answers; the app in front when omitted.
    #[serde(default)]
    appid: Option<String>,
    #[serde(default)]
    shown: bool,
}

#[derive(Default, Deserialize)]
struct RequestsArgs {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    clear: bool,
}

pub(crate) fn handle(handler: &str, args: Option<Value>) -> Result<Option<Value>, String> {
    match handler {
        method::ANSWER => {
            let parsed: BookArgs = serde_json::from_value(args.unwrap_or_else(|| json!({})))
                .map_err(|e| format!("invalid args for {handler}: {e}"))?;
            let kind = parsed.kind.trim();
            if kind.is_empty() {
                return Err("usage: kind must not be empty".into());
            }
            let app =
                lxapp::automation::resolve_lxapp(parsed.appid.as_deref().unwrap_or("current"))?;
            let answer = if parsed.answer.is_null() {
                json!({})
            } else {
                parsed.answer
            };
            lingxia_automation::book_dev(&app.appid, kind, answer, parsed.shown)?;
            Ok(Some(
                json!({ "ok": true, "kind": kind, "appid": app.appid }),
            ))
        }
        method::REQUESTS => {
            let parsed: RequestsArgs = match args {
                Some(value) => serde_json::from_value(value)
                    .map_err(|e| format!("invalid args for {handler}: {e}"))?,
                None => RequestsArgs::default(),
            };
            let list = system_answer::requests(None, parsed.kind.as_deref(), parsed.clear);
            Ok(Some(json!({ "requests": list })))
        }
        method::CLEAR => {
            system_answer::drop_dev();
            Ok(Some(json!({ "ok": true })))
        }
        other => Err(format!("unknown session system handler: {other}")),
    }
}
