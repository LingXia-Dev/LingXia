//! Callbacks the framework calls: listeners, `onSelect` and the like.

use lxapp::HandlerToken;
use rong::function::Optional;
use rong::{JSContext, JSFunc, JSResult, JSValue};
use std::cell::Cell;

/// `callback`, wrapped so a throw or a rejected promise reaches `App.onError` as
/// `{ kind: 'callback', api }` instead of being dropped. Without the App script (a bare
/// context) it is returned as is.
pub(crate) fn reported(ctx: &JSContext, api: &str, callback: JSFunc) -> JSResult<JSFunc> {
    let Ok(wrap) = ctx.global().get::<_, JSFunc>("__LX_CALLBACK__") else {
        return Ok(callback);
    };
    wrap.call::<_, JSFunc>(None, (api.to_string(), callback))
}

/// `watch` for state a script module keeps: `(callback, options, follow)`, where `follow(tell)`
/// delivers the current value, registers `tell` and returns its removal.
pub(crate) fn watcher(ctx: &JSContext, api: &'static str) -> JSResult<JSFunc> {
    JSFunc::new(
        ctx,
        move |ctx: JSContext,
              callback: JSFunc,
              options: Optional<JSValue>,
              follow: JSFunc|
              -> JSResult<JSFunc> {
            let callback = reported(&ctx, api, callback)?;
            lxapp::lx::subscribe(&ctx, options.0, move || follow.call(None, (callback,)))
        },
    )
}

/// The function a `watch` returns: removes the handler `token` registered for `event`, once.
/// It holds the registering context's registry weakly: a held context would keep the closed
/// app's alive, and the context it is called from need not be the one that registered.
pub(crate) fn unsubscriber(
    ctx: &JSContext,
    event: impl Into<String>,
    token: HandlerToken,
) -> JSResult<JSFunc> {
    let handle = lxapp::app_handler_unsub(ctx, event, token);
    let unsubscribed = Cell::new(false);
    JSFunc::new(ctx, move || {
        if !unsubscribed.replace(true) {
            handle.unsubscribe();
        }
    })
}

#[cfg(test)]
mod tests {
    use lxapp::unregister_app_handler_token;
    use rong::{JSEngine, JSFunc, RongJS};

    /// Called from script, as an app calls it, the unsubscribe removes its own registration.
    #[test]
    fn an_unsubscribe_called_from_script_removes_its_handler() {
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        let handler = || JSFunc::new(&ctx, || ()).unwrap();
        let first = lxapp::register_app_handler(&ctx, "probe", handler()).unwrap();
        let second = lxapp::register_app_handler(&ctx, "probe", handler()).unwrap();
        let off = super::unsubscriber(&ctx, "probe", first).unwrap();
        ctx.global().set("off", off).unwrap();
        ctx.eval::<()>(rong::Source::from_bytes("off(); off();"))
            .unwrap();
        assert_eq!(unregister_app_handler_token(&ctx, "probe", second), 0);
    }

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
