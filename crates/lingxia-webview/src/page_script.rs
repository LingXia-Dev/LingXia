//! The page script every automated WebView document shares, the browser's tabs and lxapp
//! pages alike: snapshots with refs, actionability probes and DOM-synthesized input. It is
//! installed lazily into a document and called through `window.__LingXiaPage.call(op, args)`.
use std::sync::LazyLock;

const SOURCE: &str = include_str!("page_script.js");
const VERSION_PLACEHOLDER: &str = "__LX_PAGE_VERSION__";

/// The version is a hash of the source, so a document still holding the script from another
/// build gets this one installed over it.
static SCRIPT: LazyLock<(String, String)> = LazyLock::new(|| {
    // FNV-1a: stable across builds and platforms, unlike `DefaultHasher`.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in SOURCE.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let version = format!("{hash:016x}");
    let source = SOURCE.replace(VERSION_PLACEHOLDER, &version);
    (version, source)
});

/// An expression running `op` in a document that holds this script; one without it (or with
/// another build's) answers `{ __lx_page_missing: true }`, see [`missing`].
pub fn call(op: &str, args: &serde_json::Value) -> String {
    let (version, _) = &*SCRIPT;
    let (op, args) = encode(op, args);
    format!(
        "((a) => (a && a.version === '{version}') ? a.call({op}, {args}) : {{ __lx_page_missing: true }})(window.__LingXiaPage)"
    )
}

/// An expression installing the script, its refs numbered from `ref_start`, then running `op`.
pub fn install_and_call(ref_start: u64, op: &str, args: &serde_json::Value) -> String {
    let (_, source) = &*SCRIPT;
    let (op, args) = encode(op, args);
    format!(
        "(() => {{\nwindow.__LingXiaPageRefStart = {ref_start};\n{source}\nreturn window.__LingXiaPage.call({op}, {args});\n}})()"
    )
}

/// Whether a [`call`] found no script to run.
pub fn missing(value: &serde_json::Value) -> bool {
    value
        .get("__lx_page_missing")
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

fn encode(op: &str, args: &serde_json::Value) -> (String, String) {
    (
        serde_json::to_string(op).unwrap_or_default(),
        serde_json::to_string(args).unwrap_or_else(|_| "{}".to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_stamped_into_the_script() {
        let (version, source) = &*SCRIPT;
        assert_eq!(SOURCE.matches(VERSION_PLACEHOLDER).count(), 1);
        assert!(source.contains(&format!("const VERSION = '{version}';")));
        let call = call("snapshot", &serde_json::json!({}));
        assert!(call.contains(&format!("a.version === '{version}'")));
        assert!(missing(&serde_json::json!({ "__lx_page_missing": true })));
    }
}
