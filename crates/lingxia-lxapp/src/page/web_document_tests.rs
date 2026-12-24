use super::*;
use lingxia_webview::{LoadError, LoadErrorKind, NavigationId};

const START: &str = "https://id.example/authorize?marker=start";
const CALLBACK: &str = "app-test://signed-in?code=marker-1";

fn document() -> (Arc<GrantedDocument>, WebDocument) {
    let (document, result) = GrantedDocument::for_page(
        Weak::new(),
        "page",
        START.to_string(),
        CallbackUrl::parse("app-test://signed-in").unwrap(),
    );
    let shown = Shown::InPage(Arc::clone(&document));
    (document, WebDocument { shown, result })
}

fn main_frame(url: &str) -> NavigationRequest {
    NavigationRequest::new(url, false, true)
}

/// What the page is told, in order.
type Heard = Arc<Mutex<Vec<String>>>;

fn delegate(document: &Arc<GrantedDocument>) -> (GrantedDocumentDelegate, Heard) {
    let heard = Heard::default();
    let load = heard.clone();
    let error = heard.clone();
    let delegate = GrantedDocumentDelegate {
        document: Arc::clone(document),
        on_load: Some(Arc::new(move |url, title| {
            load.lock().unwrap().push(format!("load {url:?} {title:?}"));
        })),
        on_error: Some(Arc::new(move |code, message| {
            error.lock().unwrap().push(format!("{code:?} {message}"));
        })),
    };
    (delegate, heard)
}

fn loaded(url: &str) -> NavigationEvent {
    NavigationEvent::Succeeded {
        id: NavigationId::from_raw(1),
        final_url: url.to_string(),
    }
}

fn failed(url: &str) -> NavigationEvent {
    NavigationEvent::Failed {
        id: NavigationId::from_raw(2),
        error: LoadError {
            failing_url: Some(url.to_string()),
            kind: LoadErrorKind::Unknown,
            description: format!("could not open {url}"),
        },
    }
}

fn taken(document: &mut WebDocument) -> Option<Outcome> {
    document.result.try_recv().ok()
}

/// A provider that answers its callback twice (a refresh and a script) on one page: native hears
/// it once and the page never, whichever of the three things that follow comes first.
#[test]
fn a_callback_ends_the_document_whatever_comes_next() {
    for order in [
        ["took", "removed", "again"],
        ["took", "again", "removed"],
        ["removed", "took", "again"],
        ["removed", "again", "took"],
        ["again", "took", "removed"],
        ["again", "removed", "took"],
    ] {
        let (shown, mut web) = document();
        let (delegate, heard) = delegate(&shown);
        assert_eq!(
            shown.on_navigation(&main_frame(CALLBACK)),
            NavigationPolicy::Cancel
        );
        let mut result = None;
        for step in order {
            match step {
                "took" => result = Some(taken(&mut web)),
                "removed" => {
                    assert!(!shown.end(Err(WebDocumentEnd::Closed)));
                }
                _ => {
                    for url in [CALLBACK, "https://id.example/again"] {
                        assert_eq!(
                            shown.on_navigation(&main_frame(url)),
                            NavigationPolicy::Cancel
                        );
                        assert_eq!(shown.on_new_window(url), NewWindowPolicy::Cancel);
                    }
                    delegate.on_navigation_event(failed(CALLBACK));
                    delegate.on_navigation_event(loaded(START));
                }
            }
        }
        assert_eq!(result, Some(Some(Ok(CALLBACK.to_string()))), "{order:?}");
        assert!(heard.lock().unwrap().is_empty(), "{order:?}: {heard:?}");
    }
}

#[test]
fn a_document_ends_once_and_then_does_nothing() {
    let native = NativeWebViewId::for_test(1);
    let (shown, mut web) = document();
    let (crashing, heard) = delegate(&shown);
    crashing.on_web_content_process_terminated(native);
    crashing.on_web_content_process_terminated(native);
    assert_eq!(taken(&mut web), Some(Err(WebDocumentEnd::Crashed)));
    assert_eq!(*heard.lock().unwrap(), [format!("Crashed {CRASHED}")]);

    let (shown, web) = document();
    let (delegate, heard) = delegate(&shown);
    drop(web);
    delegate.on_web_content_process_terminated(native);
    delegate.on_navigation_event(loaded(START));
    for url in [START, CALLBACK] {
        assert_eq!(
            shown.on_navigation(&main_frame(url)),
            NavigationPolicy::Cancel
        );
    }
    assert!(heard.lock().unwrap().is_empty(), "native gave it up");
}

#[test]
fn a_document_goes_to_any_secure_host_and_nowhere_else() {
    let (shown, _web) = document();
    let goes = |url: &str| {
        let direct = shown.on_navigation(&main_frame(url)) == NavigationPolicy::Allow;
        let window = shown.on_new_window(url) == NewWindowPolicy::LoadInSelf;
        assert_eq!(direct, window, "{url}");
        direct
    };
    for url in [
        "https://another.example/step",
        "http://127.0.0.1:9000/dev",
        "http://localhost/dev",
    ] {
        assert!(goes(url), "{url}");
    }
    for url in [
        "http://another.example/",
        "bank-app://pay",
        "about:blank",
        "lx://home/index.html",
        "javascript:alert(1)",
        "file:///etc/hosts",
    ] {
        assert!(!goes(url), "{url}");
    }
    let frame = NavigationRequest::new("http://ads.example/", false, false);
    assert_eq!(
        shown.on_navigation(&frame),
        NavigationPolicy::Allow,
        "a frame inside is the document's own"
    );
    assert!(!shown.wait.is_over());
}

#[test]
fn nothing_a_page_hears_names_the_document() {
    let (shown, _web) = document();
    let (delegate, heard) = delegate(&shown);
    delegate.on_navigation_event(loaded("about:blank"));
    delegate.on_navigation_event(loaded(START));
    delegate.on_navigation_event(failed(START));
    assert_eq!(
        *heard.lock().unwrap(),
        [
            r#"load "" """#.to_string(),
            format!("Network {LOAD_FAILED}")
        ]
    );
    assert!(!shown.wait.is_over(), "a failed load is not the end");

    let source = &shown.source;
    assert!(is_granted_source(source) && !source.contains("example"));
}

#[test]
fn an_author_who_passes_an_end_on_gives_a_code() {
    use lingxia_error::{Error, code};
    for (end, code, reason) in [
        (WebDocumentEnd::Closed, code::ABORT, None),
        (
            WebDocumentEnd::Crashed,
            code::INVALID_STATE,
            Some("webviewCrashed"),
        ),
        (
            WebDocumentEnd::Unavailable,
            code::NOT_SUPPORTED,
            Some("webviewUnsupported"),
        ),
    ] {
        let error = Error::from(end);
        assert_eq!((error.code(), error.reason()), (code, reason), "{end:?}");
    }
}
