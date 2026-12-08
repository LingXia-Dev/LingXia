//! A WebView page's half of snapshots and refs: the page script the browser's tabs use,
//! called in the page's document. A page instance numbers its refs past every earlier
//! document it showed, so a ref from before a reload never names an element of the new one.
use lingxia_webview::{WebView, page_script};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// A page instance's documents: (generation, highest ref issued), newest last.
type Documents = Vec<(String, u64)>;

/// Each page instance's documents.
static ISSUED: LazyLock<Mutex<HashMap<String, Documents>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
/// Page instances remembered at once; they come and go without telling this module.
const MAX_INSTANCES: usize = 64;

/// Run page-script `op` in the page's document, installing the script first where it has none.
/// Failures read `E_<KIND>: message`.
pub async fn call(
    webview: &WebView,
    instance: &str,
    op: &str,
    args: Value,
) -> Result<Value, String> {
    let evaluate = |script: String| async move {
        webview
            .evaluate_javascript(&script)
            .await
            .map_err(|error| error.to_string())
    };
    let mut value = evaluate(page_script::call(op, &args)).await?;
    if page_script::missing(&value) {
        let start = next_ref(instance);
        value = evaluate(page_script::install_and_call(start, op, &args)).await?;
    }
    interpret(instance, value)
}

/// The page-script target for a query string: `aria-ref=eN` is a ref, anything else a selector.
pub fn target(css: &str, index: Option<usize>) -> Value {
    match css.trim().strip_prefix("aria-ref=") {
        Some(reference) => json!({ "ref": reference }),
        None => json!({ "selector": css, "index": index }),
    }
}

/// A selector naming exactly the element of `reference`, for the WebView actions that take one.
pub async fn ref_selector(
    webview: &WebView,
    instance: &str,
    reference: &str,
) -> Result<String, String> {
    let found = call(
        webview,
        instance,
        "selector_of",
        json!({ "target": { "ref": reference } }),
    )
    .await?;
    found["selector"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "E_FAILED: the page script returned no selector".to_owned())
}

fn next_ref(instance: &str) -> u64 {
    let issued = ISSUED.lock().unwrap_or_else(|e| e.into_inner());
    issued
        .get(instance)
        .and_then(|documents| documents.iter().map(|(_, max)| *max).max())
        .unwrap_or(0)
        + 1
}

fn note(instance: &str, generation: &str, refs_issued: u64) {
    let mut issued = ISSUED.lock().unwrap_or_else(|e| e.into_inner());
    if issued.len() >= MAX_INSTANCES && !issued.contains_key(instance) {
        issued.clear();
    }
    let documents = issued.entry(instance.to_owned()).or_default();
    match documents.last_mut() {
        Some((last, max)) if last == generation => *max = (*max).max(refs_issued),
        _ => {
            documents.push((generation.to_owned(), refs_issued));
            if documents.len() > 8 {
                documents.remove(0);
            }
        }
    }
}

fn issued_by_earlier_document(instance: &str, generation: &str, reference: &str) -> bool {
    let Some(n) = reference
        .strip_prefix('e')
        .and_then(|n| n.parse::<u64>().ok())
    else {
        return false;
    };
    let issued = ISSUED.lock().unwrap_or_else(|e| e.into_inner());
    issued.get(instance).is_some_and(|documents| {
        documents
            .iter()
            .any(|(other, max)| other != generation && *max >= n)
    })
}

fn interpret(instance: &str, mut value: Value) -> Result<Value, String> {
    let generation = value["generation"].as_str().unwrap_or_default().to_owned();
    if !generation.is_empty() {
        note(
            instance,
            &generation,
            value["refs_issued"].as_u64().unwrap_or(0),
        );
    }
    let Some(object) = value.as_object_mut() else {
        return Err("E_FAILED: the page script returned no result".into());
    };
    for key in ["refs_issued", "console", "console_url", "console_dropped"] {
        object.remove(key);
    }
    if object.remove("ok").and_then(|ok| ok.as_bool()) == Some(true) {
        return Ok(value);
    }
    let error = object.get("error").cloned().unwrap_or(Value::Null);
    let kind = match error["kind"].as_str().unwrap_or("failed") {
        "script" => "failed",
        kind => kind,
    };
    let reference = error["ref"].as_str().unwrap_or_default();
    let message = if kind == "stale_ref"
        && error["reason"] == "unknown"
        && issued_by_earlier_document(instance, &generation, reference)
    {
        format!("ref {reference} belongs to an earlier document of this page; take a new snapshot")
    } else {
        error["message"]
            .as_str()
            .unwrap_or("the page script failed")
            .to_owned()
    };
    Err(format!("E_{}: {message}", kind.to_ascii_uppercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ref_from_an_earlier_document_says_the_page_reloaded() {
        let ok = interpret(
            "p1",
            json!({ "ok": true, "generation": "g1", "refs_issued": 7, "text": "- button" }),
        )
        .unwrap();
        assert_eq!(ok, json!({ "generation": "g1", "text": "- button" }));
        assert_eq!(next_ref("p1"), 8, "a new document numbers past the old one");
        let stale = json!({
            "ok": false, "generation": "g2",
            "error": { "kind": "stale_ref", "message": "not issued", "reason": "unknown", "ref": "e3" },
        });
        let error = interpret("p1", stale).unwrap_err();
        assert!(
            error.starts_with("E_STALE_REF: ref e3 belongs to an earlier document"),
            "{error}"
        );
        let removed = json!({
            "ok": false, "generation": "g2",
            "error": { "kind": "not_visible", "message": "element is not visible" },
        });
        assert_eq!(
            interpret("p1", removed).unwrap_err(),
            "E_NOT_VISIBLE: element is not visible"
        );
    }

    #[test]
    fn a_ref_query_string_is_a_page_script_ref() {
        assert_eq!(target("aria-ref=e4", None), json!({ "ref": "e4" }));
        assert_eq!(
            target("button", Some(2)),
            json!({ "selector": "button", "index": 2 })
        );
    }
}
