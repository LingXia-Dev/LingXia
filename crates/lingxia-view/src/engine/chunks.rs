//! Per-lxapp View chunk loading and specifier validation (`lx:view/<id>` and `lx:view/<id>/<lang>`).
//!
//! Only `lx:view/*` specifiers reach the dist loader. Every other specifier (relative paths,
//! `..`, absolute paths, bare packages) is rejected before any file is touched.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// Why a chunk file could not be served from the lxapp's dist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkLoadError {
    /// The chunk file is absent from the lxapp.
    NotFound,
    /// The chunk file failed the lxapp's integrity check (`lxapp.integrity.json`).
    IntegrityMismatch,
}

/// Reads a dist-relative View chunk path (e.g. `_view/<hash>.js` or `_view/<hash>/<lang>.js`).
pub type ChunkLoader = Arc<dyn Fn(&str) -> Result<String, ChunkLoadError> + Send + Sync>;

static APP_CHUNKS: LazyLock<Mutex<HashMap<String, ChunkLoader>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Registers or clears the View chunk loader for a View worker key (`"{appid}:{session}"`).
pub fn set_app_chunks(worker_key: &str, loader: Option<ChunkLoader>) {
    let mut map = APP_CHUNKS.lock().unwrap_or_else(|p| p.into_inner());
    match loader {
        Some(loader) => {
            map.insert(worker_key.to_owned(), loader);
        }
        None => {
            map.remove(worker_key);
        }
    }
}

/// Looks up the View chunk loader registered for `worker_key`.
pub(crate) fn app_chunks(worker_key: &str) -> Option<ChunkLoader> {
    APP_CHUNKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(worker_key)
        .cloned()
}

fn valid_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg != "."
        && seg != ".."
        && !seg.contains("..")
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Validates a module specifier against the `lx:view/<id>` or `lx:view/<id>/<lang>` grammar
/// and maps it to its dist-relative path (`_view/<id>.js` or `_view/<id>/<lang>.js`).
pub(crate) fn specifier_to_dist_path(specifier: &str) -> Result<String, String> {
    let Some(rest) = specifier.strip_prefix("lx:view/") else {
        return Err(format!(
            "VIEW_MODULE: a View page can import only its lxapp's View chunk (got '{specifier}')"
        ));
    };
    let mut parts = rest.split('/');
    let Some(id) = parts.next() else {
        return Err(format!(
            "VIEW_MODULE: a View page can import only its lxapp's View chunk (got '{specifier}')"
        ));
    };
    if !valid_segment(id) {
        return Err(format!(
            "VIEW_MODULE: a View page can import only its lxapp's View chunk (got '{specifier}')"
        ));
    }
    match (parts.next(), parts.next()) {
        (None, None) => Ok(format!("_view/{id}.js")),
        (Some(lang), None) if valid_segment(lang) => Ok(format!("_view/{id}/{lang}.js")),
        _ => Err(format!(
            "VIEW_MODULE: a View page can import only its lxapp's View chunk (got '{specifier}')"
        )),
    }
}

/// Validates `specifier`, loads the chunk source through `loader`, checks its compatibility
/// header, and verifies `chunkBuildId` in dev.
pub(crate) fn load_chunk(
    specifier: &str,
    loader: Option<&ChunkLoader>,
    expected_dev_build_id: Option<&str>,
) -> Result<String, String> {
    let dist_path = specifier_to_dist_path(specifier)?;
    let Some(loader) = loader else {
        return Err(format!(
            "VIEW_MODULE: the View chunk {specifier} is not in this lxapp; rebuild it"
        ));
    };
    let source = match loader(&dist_path) {
        Ok(source) => source,
        Err(ChunkLoadError::NotFound) => {
            return Err(format!(
                "VIEW_MODULE: the View chunk {specifier} is not in this lxapp; rebuild it"
            ));
        }
        Err(ChunkLoadError::IntegrityMismatch) => {
            return Err(format!(
                "VIEW_MODULE: the View chunk {specifier} does not match this lxapp's build"
            ));
        }
    };
    let manifest = crate::engine::compatibility::validate(&source)?;
    if let Some(expected) = expected_dev_build_id {
        let actual = manifest.chunk_build_id;
        if actual.as_deref() != Some(expected) {
            let actual_display = actual.as_deref().unwrap_or("none");
            return Err(format!(
                "VIEW_MODULE: this page was built against View chunk {expected}, the lxapp has {actual_display}; rebuild the page"
            ));
        }
    }
    Ok(source)
}

/// Matches `language` against `declared` tags as `i18n.js` (`catalogueFor`) does:
/// case-insensitive exact match, then primary subtag, then `source`.
pub(crate) fn resolve_catalogue_tag(
    language: &str,
    declared: &[String],
    source: Option<&str>,
) -> Option<String> {
    let lower = language.trim().to_ascii_lowercase();
    if let Some(exact) = declared.iter().find(|t| t.to_ascii_lowercase() == lower) {
        return Some(exact.clone());
    }
    let primary = lower.split('-').next().unwrap_or("");
    if !primary.is_empty()
        && let Some(by_primary) = declared
            .iter()
            .find(|t| t.to_ascii_lowercase().split('-').next() == Some(primary))
    {
        return Some(by_primary.clone());
    }
    source.map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ViewApp, ViewSession,
        engine::bytecode,
        session::tests::{page, script_module},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::session::tests::manifest;

    fn chunk_with_runtime(extra: &str, build_id: Option<&str>) -> String {
        let mut manifest = manifest();
        if let Some(id) = build_id {
            manifest["chunkBuildId"] = serde_json::json!(id);
        }
        script_module(
            &format!(
                "{}\nfunction render(){{return h('text',{{}},'unused')}}\n__lingxiaPublish(render);\n{extra}\nexports.runtimeReady = true;",
                include_str!("../session/tests/runtime.js")
            ),
            manifest,
        )
    }

    fn page_importing_chunk(
        specifier: &str,
        body: &str,
        build_id: Option<&str>,
        catalogue_chunk: Option<&str>,
    ) -> String {
        let mut manifest = manifest();
        if let Some(id) = build_id {
            manifest["chunkBuildId"] = serde_json::json!(id);
        }
        if let Some(cat) = catalogue_chunk {
            manifest["catalogueChunk"] = serde_json::json!(cat);
        }
        script_module(
            &format!(
                "const {{ runtimeReady }} = require('{specifier}');\nif (!runtimeReady) throw Error('missing chunk');\n{body}"
            ),
            manifest,
        )
    }

    fn catalogue(tag: &str, messages: &str) -> String {
        script_module(
            &format!("globalThis.__lingxiaRegisterCatalogue('{tag}', {messages});"),
            manifest(),
        )
    }

    #[test]
    fn sdk_runtime_is_cached_per_context_and_never_resolved_from_dist() {
        let loader: ChunkLoader = Arc::new(|_| panic!("SDK runtime reached dist"));
        let source = script_module(
            r#"const ui = require("lx:sdk-view/1");
               if (ui !== require("lx:sdk-view/1") || ui.seen) throw Error("wrong realm");
               ui.seen = true;
               ui.publishHost(() => ui.h("text", {}, "SDK"), {}, "home");
               ui.configureClasses([]);
               ui.configureRelease();"#,
            manifest(),
        );
        for _ in 0..2 {
            let mut session = ViewSession::new_with_chunks(&source, false, loader.clone()).unwrap();
            assert_eq!(session.layout(320, 640, 1.0).unwrap().nodes[0].text, "SDK");
        }
        let future = source.replace("lx:sdk-view/1", "lx:sdk-view/2");
        let error = ViewSession::new_with_chunks(&future, false, loader)
            .err()
            .unwrap();
        assert!(error.starts_with("VIEW_COMPAT:"), "{error}");
    }

    #[test]
    fn loader_refuses_every_specifier_outside_lx_view() {
        let loader: ChunkLoader = Arc::new(|_| Err(ChunkLoadError::NotFound));
        for bad in [
            "./local.js",
            "../escape.js",
            "/etc/passwd",
            "lodash",
            "lx:view/",
            "lx:view/..",
            "lx:view/abc/../def",
            "lx:view/a/b/c",
        ] {
            let page = page(&format!("require('{bad}');"));
            let err = ViewSession::new_with_chunks(&page, false, loader.clone())
                .err()
                .expect(bad);
            assert_eq!(
                err,
                format!(
                    "VIEW_MODULE: a View page can import only its lxapp's View chunk (got '{bad}')"
                ),
                "specifier: {bad}"
            );
        }
    }

    #[test]
    fn a_panicking_chunk_loader_fails_the_page_instead_of_the_process() {
        let loader: ChunkLoader = Arc::new(|_| panic!("loader broke"));
        let page = page_importing_chunk(
            "lx:view/abc123",
            "globalThis.__lingxiaRender = () => h('text', {}, 'hi');",
            None,
            None,
        );
        let err = ViewSession::new_with_chunks(&page, false, loader)
            .err()
            .expect("the page must fail");
        assert!(
            err.contains("VIEW_MODULE: the chunk loader panicked"),
            "{err}"
        );
    }

    #[test]
    fn missing_integrity_and_stale_dev_chunk_return_exact_diagnostics() {
        let missing: ChunkLoader = Arc::new(|_| Err(ChunkLoadError::NotFound));
        let page = page_importing_chunk(
            "lx:view/abc123",
            "globalThis.__lingxiaRender = () => h('text', {}, 'hi');",
            None,
            None,
        );
        assert_eq!(
            ViewSession::new_with_chunks(&page, false, missing)
                .err()
                .unwrap(),
            "VIEW_MODULE: the View chunk lx:view/abc123 is not in this lxapp; rebuild it"
        );

        let tampered: ChunkLoader = Arc::new(|_| Err(ChunkLoadError::IntegrityMismatch));
        assert_eq!(
            ViewSession::new_with_chunks(&page, false, tampered)
                .err()
                .unwrap(),
            "VIEW_MODULE: the View chunk lx:view/abc123 does not match this lxapp's build"
        );

        let chunk_v2 = chunk_with_runtime("", Some("build-b"));
        let stale_loader: ChunkLoader = Arc::new(move |path| {
            if path == "_view/dev.js" {
                Ok(chunk_v2.clone())
            } else {
                Err(ChunkLoadError::NotFound)
            }
        });
        let stale_page = page_importing_chunk(
            "lx:view/dev",
            "globalThis.__lingxiaRender = () => h('text', {}, 'hi');",
            Some("build-a"),
            None,
        );
        assert_eq!(
            ViewSession::new_with_chunks(&stale_page, false, stale_loader)
                .err()
                .unwrap(),
            "VIEW_MODULE: this page was built against View chunk build-a, the lxapp has build-b; rebuild the page"
        );
    }

    #[test]
    fn shared_chunk_caches_bytecode_per_module_across_pages_and_edits() {
        let chunk = chunk_with_runtime("exports.tag = 'shared-cache-v1';", None);
        let chunk_key = bytecode::key_for("lx:view/cachetest1", &chunk);
        bytecode::forget(&chunk_key);
        let loads = Arc::new(AtomicUsize::new(0));
        let loads_ref = loads.clone();
        let chunk_ref = chunk.clone();
        let loader: ChunkLoader = Arc::new(move |path| {
            if path == "_view/cachetest1.js" {
                loads_ref.fetch_add(1, Ordering::Relaxed);
                Ok(chunk_ref.clone())
            } else {
                Err(ChunkLoadError::NotFound)
            }
        });

        let page_a = page_importing_chunk(
            "lx:view/cachetest1",
            "globalThis.__lingxiaRender = () => h('text', {}, 'Page A');",
            None,
            None,
        );
        let page_b = page_importing_chunk(
            "lx:view/cachetest1",
            "globalThis.__lingxiaRender = () => h('text', {}, 'Page B');",
            None,
            None,
        );
        let page_a_key = bytecode::key(&page_a);
        let page_b_key = bytecode::key(&page_b);
        assert_ne!(page_a_key, page_b_key);
        assert_ne!(chunk_key, page_a_key);

        let mut app = ViewApp::new(2).unwrap();
        app.set_chunks(Some(loader));
        let a = app.create(&page_a, false).unwrap();
        assert_eq!(
            bytecode::load(&chunk_key).is_some(),
            <crate::engine::Active as crate::engine::Engine>::CODE_CACHE,
            "chunk cached after page A"
        );
        let b = app.create(&page_b, false).unwrap();
        assert_eq!(loads.load(Ordering::Relaxed), 2);
        assert_eq!(
            app.page(a).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
            "Page A"
        );
        assert_eq!(
            app.page(b).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
            "Page B"
        );
    }

    #[test]
    fn per_language_catalogue_module_loads_synchronously_on_language_switch() {
        let chunk = chunk_with_runtime(
            "globalThis.__cat = {}; globalThis.__lingxiaRegisterCatalogue = (tag, msgs) => { globalThis.__cat[tag] = msgs; };",
            None,
        );
        let en = catalogue("en-US", "{ greet: 'Hello' }");
        let zh = catalogue("zh-CN", "{ greet: '你好' }");
        let loader: ChunkLoader = Arc::new(move |path| match path {
            "_view/i18ntest.js" => Ok(chunk.clone()),
            "_view/i18ntest/en-US.js" => Ok(en.clone()),
            "_view/i18ntest/zh-CN.js" => Ok(zh.clone()),
            _ => Err(ChunkLoadError::NotFound),
        });
        let mut manifest = manifest();
        manifest["catalogueChunk"] = "lx:view/i18ntest".into();
        manifest["catalogueSource"] = "en-US".into();
        manifest["catalogueLanguages"] = serde_json::json!(["en-US", "zh-CN"]);
        let page = script_module(
            "const { runtimeReady } = require('lx:view/i18ntest');
if (!runtimeReady) throw Error('missing');
globalThis.__lingxiaRender = () => h('text', {}, (globalThis.__cat[useEnv().language]?.greet) || 'missing');",
            manifest,
        );

        let mut session = ViewSession::new_with_chunks(&page, false, loader).unwrap();
        let env = |lang: &str| {
            serde_json::json!({
                "appearance": "light",
                "language": lang,
                "insets": { "top": 0, "right": 0, "bottom": 0, "left": 0 },
                "keyboard": { "height": 0 },
                "os": "android",
                "canDock": false
            })
        };
        session.set_environment(env("en-US")).unwrap();
        assert_eq!(
            session.layout(320, 640, 1.0).unwrap().nodes[0].text,
            "Hello"
        );

        session.set_environment(env("zh-CN")).unwrap();
        assert_eq!(session.layout(320, 640, 1.0).unwrap().nodes[0].text, "你好");
    }

    #[test]
    fn bcp47_language_matching_and_source_fallback_load_correctly() {
        let chunk = chunk_with_runtime(
            "globalThis.__cat = {}; globalThis.__lingxiaRegisterCatalogue = (tag, msgs) => { globalThis.__cat[tag] = msgs; };",
            None,
        );
        let en = catalogue("en-US", "{ greet: 'Hello', onlyEn: 'Fallback' }");
        let zh = catalogue("zh-CN", "{ greet: '你好' }");
        let loader: ChunkLoader = Arc::new(move |path| match path {
            "_view/i18nbcp.js" => Ok(chunk.clone()),
            "_view/i18nbcp/en-US.js" => Ok(en.clone()),
            "_view/i18nbcp/zh-CN.js" => Ok(zh.clone()),
            _ => Err(ChunkLoadError::NotFound),
        });
        let mut manifest = manifest();
        manifest["catalogueChunk"] = "lx:view/i18nbcp".into();
        manifest["catalogueSource"] = "en-US".into();
        manifest["catalogueLanguages"] = serde_json::json!(["en-US", "zh-CN"]);
        let page = script_module(
            "const { runtimeReady } = require('lx:view/i18nbcp');
if (!runtimeReady) throw Error('missing');
globalThis.__lingxiaRender = () => h('text', {}, (globalThis.__cat['zh-CN']?.greet || '') + '|' + (globalThis.__cat['en-US']?.onlyEn || ''));",
            manifest,
        );
        let mut session = ViewSession::new_with_chunks(&page, false, loader).unwrap();
        let env = |lang: &str| {
            serde_json::json!({
                "appearance": "light",
                "language": lang,
                "insets": { "top": 0, "right": 0, "bottom": 0, "left": 0 },
                "keyboard": { "height": 0 },
                "os": "android",
                "canDock": false
            })
        };
        // Unsupported locale still preloads source fallback (en-US).
        session.set_environment(env("fr-FR")).unwrap();
        assert_eq!(
            session.layout(320, 640, 1.0).unwrap().nodes[0].text,
            "|Fallback"
        );
        // BCP-47 script tag zh-Hans-CN matches declared zh-CN while keeping en-US fallback.
        session.set_environment(env("zh-Hans-CN")).unwrap();
        assert_eq!(
            session.layout(320, 640, 1.0).unwrap().nodes[0].text,
            "你好|Fallback"
        );
    }

    #[test]
    fn require_runs_a_chunk_once_per_page_and_refuses_cycles_and_old_bundles() {
        let counted = chunk_with_runtime(
            "globalThis.__runs = (globalThis.__runs || 0) + 1; exports.same = {};",
            None,
        );
        let cycle_a = script_module("exports.a = require('lx:view/cycleb');", manifest());
        let cycle_b = script_module("exports.b = require('lx:view/cyclea');", manifest());
        // An older compiler's bundle: another contract, and an ES module.
        let mut old_manifest = manifest();
        old_manifest["contract"] = "0000000000000000".into();
        let esm =
            format!("// LingXia View module; {old_manifest}\nexport const runtimeReady = true;");
        let loader: ChunkLoader = Arc::new(move |path| match path {
            "_view/counted.js" => Ok(counted.clone()),
            "_view/cyclea.js" => Ok(cycle_a.clone()),
            "_view/cycleb.js" => Ok(cycle_b.clone()),
            "_view/esm.js" => Ok(esm.clone()),
            _ => Err(ChunkLoadError::NotFound),
        });
        let page = page_importing_chunk(
            "lx:view/counted",
            "if (require('lx:view/counted').same !== require('lx:view/counted').same) throw Error('exports not cached');\
             globalThis.__lingxiaRender = () => h('text', {}, 'runs ' + globalThis.__runs);",
            None,
            None,
        );
        let mut app = ViewApp::new(2).unwrap();
        app.set_chunks(Some(loader.clone()));
        for _ in 0..2 {
            let id = app.create(&page, false).unwrap();
            assert_eq!(
                app.page(id).unwrap().layout(320, 640, 1.0).unwrap().nodes[0].text,
                "runs 1",
                "each page runs the chunk once, into its own context"
            );
        }
        let cycle = page_importing_chunk("lx:view/cyclea", "", None, None);
        let error = ViewSession::new_with_chunks(&cycle, false, loader.clone())
            .err()
            .unwrap();
        assert!(
            error.starts_with("VIEW_MODULE:") && error.contains("lx:view/cyclea"),
            "{error}"
        );
        let old = page_importing_chunk("lx:view/esm", "", None, None);
        let error = ViewSession::new_with_chunks(&old, false, loader)
            .err()
            .unwrap();
        assert!(error.starts_with("VIEW_COMPAT:"), "{error}");
    }
}
