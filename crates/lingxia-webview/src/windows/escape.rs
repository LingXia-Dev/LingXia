//! What a page did with an Escape or an Alt+Left. WebView2 reports a key before the page has it, and says
//! nothing afterwards; the host asks the page then, through DevTools, as a tab has no messages.

use super::*;
use std::time::Instant;

/// A page that has not answered within this time had a use for the key.
const ANSWER: Duration = Duration::from_secs(1);

/// Notes whether the page's code, an open dialog, a popover or a search field used an Escape, and
/// whether its code or a field used an Alt+Left.
/// The question may come before the key or after it.
const RECORDER: &str = r#"(() => {
    if (window !== window.top) return;
    const fresh = it => it && performance.now() - it.at < 1000;
    let asked = null, answer = null;
    window.addEventListener('keydown', event => {
        const back = event.key === 'ArrowLeft' && event.altKey;
        if (!(back || event.key === 'Escape') || !event.isTrusted) return;
        let used = event.repeat || event.isComposing
            || event.shiftKey || event.ctrlKey || event.altKey !== back || event.metaKey;
        try {
            const [target] = event.composedPath();
            used = used || !!document.querySelector(':modal, :popover-open') || (back
                ? target.isContentEditable || target.matches('input, textarea, select')
                : event.target.type === 'search' && !!event.target.value);
        } catch (_) {}
        setTimeout(() => {
            const unused = !used && !event.defaultPrevented;
            if (fresh(asked)) asked.tell(unused);
            else answer = { at: performance.now(), unused };
            asked = null;
        }, 0);
    }, true);
    const ask = () => new Promise(tell => {
        if (fresh(answer)) tell(answer.unused);
        else asked = { at: performance.now(), tell };
        answer = null;
    });
    Object.defineProperty(window, '__LingXiaKeyUnused', { value: ask });
})();"#;

/// Before its first page has come a view shows a blank one without the recorder, which has no use
/// for a key.
const QUESTION: &str = "window.__LingXiaKeyUnused ? window.__LingXiaKeyUnused() \
    : location.href === 'about:blank'";

pub(crate) fn install_key_recorder(webview: &ICoreWebView2) -> StdResult<()> {
    let webview = webview.clone();
    AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            let script = CoTaskMemPWSTR::from(RECORDER);
            webview
                .AddScriptToExecuteOnDocumentCreated(*script.as_ref().as_pcwstr(), &handler)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(|result, _id| result),
    )
    .map_err(map_webview2_error)
    .map(|_| ())
}

/// One of the two was pressed in the page and goes on to it; `unused` hears of it with the page's
/// window when the page had no use for it.
pub(crate) fn ask_about_key(
    webview: &ICoreWebView2,
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    unused: fn(isize),
) {
    let pressed = Instant::now();
    let answered =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
            if result.is_ok()
                && pressed.elapsed() <= ANSWER
                && says_unused(&answer)
                && let Some(page) = current_native_callback_webview(&webtag, native_view_id)
            {
                unused(page.inner.parent_window());
            }
            Ok(())
        }));
    let params = serde_json::json!({
        "expression": QUESTION,
        "awaitPromise": true,
        "returnByValue": true,
    })
    .to_string();
    unsafe {
        let method = CoTaskMemPWSTR::from("Runtime.evaluate");
        let params = CoTaskMemPWSTR::from(params.as_str());
        let _ = webview.CallDevToolsProtocolMethod(
            *method.as_ref().as_pcwstr(),
            *params.as_ref().as_pcwstr(),
            &answered,
        );
    }
}

fn says_unused(answer: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(answer)
        .is_ok_and(|answer| answer["result"]["value"] == true)
}

#[cfg(test)]
mod tests {
    use super::says_unused;

    #[test]
    fn only_a_page_that_says_so_had_no_use_for_the_key() {
        assert!(says_unused(r#"{"result":{"type":"boolean","value":true}}"#));
        assert!(!says_unused(
            r#"{"result":{"type":"boolean","value":false}}"#
        ));
        assert!(!says_unused(
            r#"{"result":{"type":"object"},"exceptionDetails":{"text":"Uncaught"}}"#
        ));
        assert!(!says_unused(""));
    }
}
