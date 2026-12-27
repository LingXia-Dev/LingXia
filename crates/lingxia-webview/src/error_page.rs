use crate::{WebViewController, WebViewError};

/// Localized content for the built-in WebView load-error document.
#[derive(Debug, Clone, Copy)]
pub struct LoadErrorPage<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub retry_label: &'a str,
    pub retry_url: &'a str,
}

/// Render the one cross-platform load-error document used by managed WebViews
/// and native URL surfaces.
pub fn render_load_error_page(content: LoadErrorPage<'_>) -> String {
    let title = html_text(content.title);
    let message = html_text(content.message);
    let retry_label = html_text(content.retry_label);
    let retry_url = html_attribute(content.retry_url);
    // WebKit gives this document no history entry: replaced, the page before it would be lost.
    let go = if cfg!(any(target_os = "ios", target_os = "macos")) {
        "assign"
    } else {
        "replace"
    };
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="color-scheme" content="light dark"><title>{title}</title><style>html,body{{height:100%;margin:0}}body{{display:flex;align-items:center;justify-content:center;padding:24px;font-family:system-ui,sans-serif;background:#f7f8fb;color:#1c2233}}main{{max-width:320px;text-align:center}}h1{{font-size:18px;margin:0 0 8px}}p{{font-size:14px;line-height:1.5;color:#70788f;margin:0 0 20px}}button{{border:0;border-radius:10px;padding:11px 28px;background:#2f6bff;color:white;font:600 15px system-ui;cursor:pointer}}@media (prefers-color-scheme:dark){{body{{background:#16181d;color:#e8eaf0}}p{{color:#9aa2b5}}}}</style></head><body><main><h1>{title}</h1><p>{message}</p><button id="retry" data-url="{retry_url}">{retry_label}</button></main><script>const retry=document.getElementById('retry');retry.addEventListener('click',()=>location.{go}(retry.dataset.url));</script></body></html>"#
    )
}

fn html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn html_attribute(value: &str) -> String {
    html_text(value)
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// The entry Back goes to in a browser's `history`, which ends with the document now shown.
/// `failed` are the addresses that failed in it. Chromium's engines give such an address an entry and
/// the error document after it another; the first would fail again, so the two are passed together.
/// A retry that succeeds takes the error document's place, and leaves the address twice.
pub fn page_before(history: &[String], failed: &[String]) -> Option<usize> {
    let bare = |index: usize| history[index].trim_end_matches('/');
    let dead = |index: usize| {
        failed
            .iter()
            .any(|url| url.trim_end_matches('/') == bare(index))
    };
    let error_document = |index: usize| {
        let url = history[index].as_str();
        index > 0
            && dead(index - 1)
            && (url.is_empty() || url == "about:blank" || url.starts_with("data:"))
    };
    let current = history.len().checked_sub(1)?;
    (0..current).rev().find(|&index| {
        let left = dead(index) && (error_document(index + 1) || bare(index) == bare(index + 1));
        !left && !error_document(index)
    })
}

/// Back in a browser tab. A history without a failure takes the engine's own way.
pub(crate) fn go_back(
    view: &dyn WebViewController,
    shown: Option<&str>,
    failed: &[String],
) -> Result<(), WebViewError> {
    if shown.is_none() && failed.is_empty() {
        view.go_back()
    } else {
        view.go_back_past_errors(shown, failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_localized_content_and_retry_url() {
        let html = render_load_error_page(LoadErrorPage {
            title: "<offline>",
            message: "A & B",
            retry_label: "Retry",
            retry_url: "https://example.test/?q=\"'><script>",
        });
        assert!(html.contains("<h1>&lt;offline&gt;</h1>"));
        assert!(
            html.contains("<title>&lt;offline&gt;</title>"),
            "names its tab"
        );
        assert!(html.contains("A &amp; B"));
        assert!(html.contains("&quot;&#39;&gt;&lt;script&gt;"));
    }

    #[test]
    fn back_passes_every_address_that_failed() {
        let before = |history: &[&str], failed: &[&str]| {
            let own = |urls: &[&str]| urls.iter().map(|url| url.to_string()).collect::<Vec<_>>();
            page_before(&own(history), &own(failed))
        };
        let (page, other) = ("https://a.example/", "https://d.example/");
        let (dead, dead2) = ("http://b.example/", "http://c.example/");
        let error = "about:blank";
        let one = [dead];
        assert_eq!(before(&[page, dead, error], &one), Some(0));
        assert_eq!(before(&[page, dead, error], &["http://b.example"]), Some(0));
        assert_eq!(before(&[page, dead, "data:text/html,x"], &one), Some(0));
        let again = [page, dead, error, dead, error];
        assert_eq!(before(&again, &one), Some(0), "tried again");
        let two = [page, dead, error, dead2, error];
        assert_eq!(before(&two, &[dead, dead2]), Some(0));
        let crashed = [other, page, error];
        assert_eq!(before(&crashed, &[page]), Some(0), "a page that crashed");
        assert_eq!(before(&[error, dead, error], &one), Some(0), "a new tab");
        assert_eq!(before(&[dead, error], &one), None);

        assert_eq!(before(&[page, dead, dead], &one), Some(0), "a good retry");
        let next = [page, dead, dead, other];
        assert_eq!(before(&next, &one), Some(2), "and stays a page");
        let left = [page, dead, error, other];
        assert_eq!(before(&left, &one), Some(0), "another address typed");
    }

    #[test]
    fn back_without_a_failure_is_the_call_the_engine_always_got() {
        #[derive(Default)]
        struct View(std::sync::Mutex<Vec<&'static str>>);
        #[async_trait::async_trait]
        impl WebViewController for View {
            fn go_back(&self) -> Result<(), WebViewError> {
                self.0.lock().unwrap().push("engine");
                Ok(())
            }
            fn go_back_past_errors(
                &self,
                _shown: Option<&str>,
                _failed: &[String],
            ) -> Result<(), WebViewError> {
                self.0.lock().unwrap().push("past errors");
                Ok(())
            }
            fn load_url(&self, _: &str) -> Result<(), WebViewError> {
                unreachable!()
            }
            fn load_data(&self, _: crate::LoadDataRequest<'_>) -> Result<(), WebViewError> {
                unreachable!()
            }
            fn exec_js(&self, _: &str) -> Result<(), WebViewError> {
                unreachable!()
            }
            async fn eval_js(
                &self,
                _: &str,
            ) -> Result<serde_json::Value, crate::WebViewScriptError> {
                unreachable!()
            }
            fn post_message(&self, _: &str) -> Result<(), WebViewError> {
                unreachable!()
            }
            fn clear_browsing_data(&self) -> Result<(), WebViewError> {
                unreachable!()
            }
            fn set_user_agent_override(
                &self,
                _: crate::UserAgentOverride,
            ) -> Result<(), WebViewError> {
                unreachable!()
            }
        }
        let view = View::default();
        go_back(&view, None, &[]).unwrap();
        assert_eq!(*view.0.lock().unwrap(), ["engine"]);
        go_back(&view, None, &["http://b.example/".into()]).unwrap();
        assert_eq!(*view.0.lock().unwrap(), ["engine", "past errors"]);

        // Pages of a site that are blank or the same twice are pages: nothing failed.
        for before in ["about:blank", "https://a.example/"] {
            let history = ["https://a.example/", before, "https://a.example/"];
            assert_eq!(page_before(&history.map(String::from), &[]), Some(1));
        }
    }
}
