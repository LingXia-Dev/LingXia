//! Callbacks the framework calls: listeners, `onSelect` and the like.

use rong::{JSContext, JSFunc, JSResult};

/// `callback`, wrapped so a throw or a rejected promise reaches `App.onError` as
/// `{ kind: 'callback', api }` instead of being dropped. Without the App script (a bare
/// context) it is returned as is.
pub(crate) fn reported(ctx: &JSContext, api: &str, callback: JSFunc) -> JSResult<JSFunc> {
    let Ok(wrap) = ctx.global().get::<_, JSFunc>("__LX_CALLBACK__") else {
        return Ok(callback);
    };
    wrap.call::<_, JSFunc>(None, (api.to_string(), callback))
}

#[cfg(test)]
mod tests {
    /// Every callback the framework calls returns `unknown`: sync, async and expression-bodied
    /// (`x => list.push(x)`) callbacks all fit, which `void | Promise<void>` would refuse. The
    /// only `=> void` is a returned unsubscribe (`): () => void`).
    /// Scans every source file, so a new module is covered without being listed.
    #[test]
    fn every_framework_callback_returns_unknown() {
        fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    out.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&root, &mut files);
        assert!(files.len() > 20, "the scan found the sources");
        for file in files {
            if file.ends_with("callback.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&file).unwrap();
            for (at, _) in source.match_indices("=> void") {
                let line = source[..at].lines().count();
                if source[..at].ends_with("): () ") || source[..at].ends_with("ts_return = \"() ") {
                    continue;
                }
                panic!(
                    "{}:{line}: a callback returns `void`; write `=> unknown`",
                    file.display()
                );
            }
        }
    }
}
