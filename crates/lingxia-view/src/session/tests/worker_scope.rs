//! The deny table: the globals TypeScript's `lib.webworker` types that a View isolate lacks, read
//! from a real isolate. The compiler refuses them at build (`VIEW_GLOBAL`).
use crate::ViewSession;

const TABLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packages/lingxia-view/compiler/worker-scope.json"
);

/// Globals some View engines have and others lack: QuickJS has no `WebAssembly`.
const ON_SOME_ENGINES: &[&str] = &["WebAssembly"];

/// `LINGXIA_WRITE_WORKER_SCOPE=1` rewrites `denied`; `node packages/lingxia-view/scripts/worker-scope.mjs`
/// runs this after refreshing `webworker`.
#[test]
fn worker_scope_denied_globals_are_what_the_isolate_lacks() {
    let mut table: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(TABLE).unwrap()).unwrap();
    let names = serde_json::to_string(&table["webworker"]).unwrap();
    let page = ViewSession::new(&super::source("function render(){return h('view',{})}")).unwrap();
    let absent = page
        .execute(|| {
            page.context
                .eval::<String>(rong::Source::from_bytes(format!(
                    "JSON.stringify({names}.filter(name => !(name in globalThis)))"
                )))
                .map_err(|e| crate::engine::js_error(&page.context, e))
        })
        .unwrap();
    let absent: Vec<String> = serde_json::from_str(&absent).unwrap();
    // A page runs on every engine: what any one lacks is denied, in `webworker`'s order.
    let denied: serde_json::Value = table["webworker"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|name| {
            let name = name.as_str().unwrap();
            absent.iter().any(|a| a == name) || ON_SOME_ENGINES.contains(&name)
        })
        .cloned()
        .collect();
    if std::env::var_os("LINGXIA_WRITE_WORKER_SCOPE").is_some() {
        table["denied"] = denied;
        std::fs::write(TABLE, serde_json::to_string_pretty(&table).unwrap() + "\n").unwrap();
        return;
    }
    assert_eq!(
        table["denied"], denied,
        "the View isolate's globals changed: run node packages/lingxia-view/scripts/worker-scope.mjs"
    );
}
