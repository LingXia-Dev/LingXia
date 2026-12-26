use super::*;
use crate::page::embedded_document::EmbeddedDocumentOptions;
use crate::page::screen::DocumentSnapshot;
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
    let state = heard.clone();
    let load = heard.clone();
    let error = heard.clone();
    let mut options = EmbeddedDocumentOptions {
        on_state: Some(Arc::new(move |now: DocumentSnapshot| {
            let why = now.error.map(|error| error.message).unwrap_or_default();
            let going = if now.loading { "loading" } else { "still" };
            let known = [now.host, now.url, now.title, why].join(" ");
            let line = format!("{:?} {going} {}", now.status, known.trim());
            state.lock().unwrap().push(line.trim_end().to_string());
        })),
        on_load: Some(Arc::new(move |url, title| {
            load.lock().unwrap().push(format!("load {url:?} {title:?}"));
        })),
        on_error: Some(Arc::new(move |code, message| {
            error.lock().unwrap().push(format!("{code:?} {message}"));
        })),
        listens: Some(Arc::new(|| true)),
        ..Default::default()
    };
    let account = Account::new(
        &document.source,
        START,
        None,
        &mut options,
        Default::default(),
    );
    document.tell(&account);
    let delegate = GrantedDocumentDelegate {
        document: Arc::clone(document),
        account,
    };
    (delegate, heard)
}

fn started(raw: u64, url: &str) -> NavigationEvent {
    NavigationEvent::Started {
        id: NavigationId::from_raw(raw),
        requested_url: url.to_string(),
    }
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
/// it once and the page only that it is over, whichever of the three things that follow comes
/// first.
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
        assert_eq!(*heard.lock().unwrap(), ["Closed still"], "{order:?}");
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
    assert_eq!(*heard.lock().unwrap(), ["Closed still"]);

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
    assert_eq!(*heard.lock().unwrap(), ["Closed still"]);
}

#[test]
fn a_page_that_comes_late_hears_that_the_document_is_over() {
    let (shown, web) = document();
    drop(web);
    let (_delegate, heard) = delegate(&shown);
    assert_eq!(*heard.lock().unwrap(), ["Closed still"]);
}

/// The provider sends the first load to its own app, or answers with a file: no document will come
/// of it.
#[test]
fn a_first_load_without_a_document_has_failed_and_says_why() {
    let download = "https://files.example/bill.pdf";
    for (leads_to, code, says) in [
        (
            "bank-app://pay",
            "OpensApp",
            "the document leads to another app",
        ),
        (download, "Download", "the address answered with a download"),
        ("http://another.example/", "Network", LOAD_FAILED),
    ] {
        let (shown, _web) = document();
        let (_delegate, heard) = delegate(&shown);
        if leads_to == download {
            shown.on_download_blocked(leads_to);
        } else {
            assert_eq!(shown.on_new_window(leads_to), NewWindowPolicy::Cancel);
            assert!(heard.lock().unwrap().is_empty(), "only a window");
            shown.on_navigation(&main_frame(leads_to));
        }
        assert_eq!(
            *heard.lock().unwrap(),
            [format!("Failed still {says}"), format!("{code} {says}")]
        );
    }
}

#[test]
fn loading_a_failed_document_again_opens_it_again() {
    let (shown, _web) = document();
    let (delegate, _heard) = delegate(&shown);
    let lets_a_link_out = || shown.gate.admits(true, true).is_ok();
    assert!(lets_a_link_out());
    assert!(!lets_a_link_out());
    shown.on_navigation(&main_frame("bank-app://pay"));
    shown.reopens();
    assert!(lets_a_link_out());

    delegate.account.reload();
    delegate.on_navigation_event(started(1, START));
    delegate.on_navigation_event(loaded(START));
    shown.reopens();
    assert!(!lets_a_link_out(), "that one is only loaded anew");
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
fn a_page_hears_the_host_of_the_document_and_nothing_more() {
    const NEXT: &str = "https://id.example/password?marker=next";
    let (shown, _web) = document();
    let (delegate, heard) = delegate(&shown);
    let location = |url: &str| WebViewStateChange::Location {
        url: url.to_string(),
    };
    delegate.on_navigation_event(started(1, START));
    delegate.on_webview_state_change(location(START));
    delegate.on_webview_state_change(WebViewStateChange::Title {
        title: Some("Sign in as marker".to_string()),
    });
    delegate.on_navigation_event(loaded(START));
    delegate.on_webview_state_change(location(&format!("{START}#marker")));
    delegate.on_navigation_event(started(2, NEXT));
    delegate.on_navigation_event(failed(NEXT));
    assert_eq!(
        *heard.lock().unwrap(),
        [
            "Pending loading".to_string(),
            "Done still id.example".to_string(),
            r#"load "" """#.to_string(),
            "Done loading id.example".to_string(),
            format!("Failed still {LOAD_FAILED}"),
            format!("Network {LOAD_FAILED}"),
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
