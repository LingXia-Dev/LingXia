use super::*;

const CALLBACK: &str = "my-app://signed-in";
const TOP: (bool, bool) = (true, false);
const SUBFRAME: (bool, bool) = (false, false);
const NEW_WINDOW: (bool, bool) = (false, true);

/// A window that waits for [`CALLBACK`], and one that waits for nothing.
fn callback_window(id: &str) -> (OpenUrlSurface, oneshot::Receiver<Outcome>) {
    let (callback, result) = CallbackWait::new(CallbackUrl::parse(CALLBACK).unwrap());
    (OpenUrlSurface::new(id, "app.demo", Some(callback)), result)
}

fn plain_surface(id: &str) -> OpenUrlSurface {
    OpenUrlSurface::new(id, "app.demo", None)
}

fn step(surface: &OpenUrlSurface, url: &str, (main_frame, new_window): (bool, bool)) -> Step {
    surface.0.step(url, main_frame, new_window)
}

fn leave(address: &str) -> Step {
    Step::Leave(address.to_string())
}

#[test]
fn an_address_is_the_documents_the_systems_or_nobodys() {
    for url in ["https://id.example/", "HTTP://localhost:1/", " https://a/ "] {
        assert_eq!(Address::of(url), Address::Web, "{url}");
    }
    for url in ["about:blank", "about:srcdoc", "about:blank#top"] {
        assert_eq!(Address::of(url), Address::Blank, "{url}");
    }
    for url in ["data:text/html,x", "blob:https://a/1", "JavaScript:x()"] {
        assert_eq!(Address::of(url), Address::Inline, "{url}");
    }
    for url in ["sample://open?token=1", "tel:123", "mailto:a@example.com"] {
        assert_eq!(Address::of(url), Address::App(url.to_string()), "{url}");
    }
    for url in [
        "",
        "sign-in",
        "/path",
        "//host/path",
        "about:config",
        "content://contacts/1",
        "lx://page",
        "shell:startup",
        "ms-msdt:/id PCWDiagnostic",
        "search-ms:query=a",
        "local+app:open",
        "c:/windows/system32/calc.exe",
        "1x://a",
    ] {
        assert_eq!(Address::of(url), Address::Refused, "{url}");
    }
}

#[test]
fn an_intent_is_no_more_than_the_address_it_carries() {
    let intent = "intent://scan/?q=1#Intent;scheme=pay-app;package=com.example;\
                  component=com.example/.Admin;action=android.intent.action.DELETE;S.key=v;end";
    assert_eq!(
        Address::of(intent),
        Address::App("pay-app://scan/?q=1".to_string())
    );
    assert_eq!(
        Address::of("intent://id.example/a#Intent;scheme=https;end"),
        Address::App("https://id.example/a".to_string())
    );
    for url in [
        "intent:#Intent;component=com.example/.Admin;end",
        "intent://a#Intent;scheme=file;end",
        "intent://a#Intent;scheme=content;end",
        "intent://a#Intent;scheme=intent;end",
        "intent://a",
    ] {
        assert_eq!(Address::of(url), Address::Refused, "{url}");
    }
}

#[test]
fn a_callback_window_keeps_its_form_and_goes_nowhere_after_its_callback() {
    let (window, mut result) = callback_window("navigation-callback");
    let terms = "https://id.example/terms";
    assert_eq!(step(&window, "https://id.example/", TOP), Step::Load);
    assert_eq!(step(&window, "https://id.example/", SUBFRAME), Step::Load);
    assert_eq!(step(&window, terms, NEW_WINDOW), leave(terms));
    assert_eq!(step(&window, "file:///etc/hosts", TOP), Step::Cancel);
    assert_eq!(step(&window, "about:blank", NEW_WINDOW), Step::Cancel);
    assert!(result.try_recv().is_err());

    let callback = "My-App://signed-in/?code=c&state=s#x";
    assert_eq!(step(&window, callback, SUBFRAME), Step::Cancel);
    assert_eq!(result.try_recv().unwrap(), Ok(callback.to_string()));
    for url in ["https://id.example/", "sample://open", callback] {
        assert_eq!(step(&window, url, TOP), Step::Cancel, "{url}");
    }
}

#[test]
fn a_window_takes_its_callback_from_a_new_window_too() {
    let (window, mut result) = callback_window("navigation-new-window");
    assert_eq!(step(&window, CALLBACK, NEW_WINDOW), Step::Cancel);
    assert_eq!(result.try_recv().unwrap(), Ok(CALLBACK.to_string()));
}

#[test]
fn only_the_top_level_leads_to_another_app() {
    let (window, _result) = callback_window("navigation-apps");
    for surface in [window, plain_surface("navigation-plain")] {
        let link = "sample://open?token=1";
        assert_eq!(step(&surface, link, TOP), leave(link));
        assert_eq!(step(&surface, link, NEW_WINDOW), leave(link));
        assert_eq!(step(&surface, link, SUBFRAME), Step::Cancel);
        assert_eq!(step(&surface, "data:text/html,x", SUBFRAME), Step::Load);
        assert_eq!(step(&surface, "data:text/html,x", TOP), Step::Cancel);
    }
}

#[test]
fn a_surface_that_waits_for_nothing_may_show_a_file() {
    let surface = plain_surface("navigation-file");
    assert_eq!(step(&surface, "file:///a.html", TOP), Step::Load);
    assert_eq!(step(&surface, "https://a.example/", NEW_WINDOW), Step::Load);
}

#[test]
fn a_surface_answers_while_it_is_open() {
    let open = plain_surface("navigation-open");
    let loads = || url_surface_loads("navigation-open", "https://a.example/", true, false);
    assert!(loads());
    drop(open);
    assert!(!loads());
}

const SHOWN: (bool, bool) = (true, true);

fn leaves(gate: &LeaveGate, (on_screen, in_front): (bool, bool)) -> bool {
    gate.admits(on_screen, in_front).is_ok()
}

#[test]
fn a_tap_right_after_coming_back_opens_the_app_again() {
    let gate = LeaveGate::default();
    assert!(leaves(&gate, SHOWN), "opening the document counts");
    gate.acted();
    assert!(leaves(&gate, SHOWN));
}

#[test]
fn a_script_opens_one_app_however_long_it_tries() {
    let gate = LeaveGate::default();
    // What it tries while the app it opened covers this one goes nowhere either.
    let tries = [SHOWN, (true, false), (false, true), SHOWN, SHOWN];
    let opened = (0..6)
        .flat_map(|_| tries)
        .filter(|shown| leaves(&gate, *shown))
        .count();
    assert_eq!(opened, 1);
}

#[test]
fn many_taps_let_one_link_out() {
    let gate = LeaveGate::default();
    gate.acted();
    gate.acted();
    assert!(leaves(&gate, SHOWN));
    assert!(!leaves(&gate, SHOWN));
}

#[test]
fn a_dropped_link_uses_nothing_up() {
    let gate = LeaveGate::default();
    assert!(!leaves(&gate, (false, true)));
    assert!(!leaves(&gate, (true, false)));
    assert!(leaves(&gate, SHOWN));
}

#[test]
fn a_screen_reader_opens_the_app_again_and_a_script_after_it_does_not() {
    let window = plain_surface("navigation-reader");
    let gate = &window.0.gate;
    let engine_asks = || url_surface_person_acted("navigation-reader", true);
    assert!(leaves(gate, SHOWN), "opening the document counts");
    engine_asks();
    assert!(leaves(gate, SHOWN));
    engine_asks();
    assert!(!leaves(gate, SHOWN), "the engine still means the same tap");
}

#[test]
fn the_link_at_the_end_of_a_tapped_redirect_leaves() {
    let window = plain_surface("navigation-redirect");
    let gate = &window.0.gate;
    assert!(leaves(gate, SHOWN));
    url_surface_person_acted("navigation-redirect", false);
    for url in ["https://a.example/go", "https://b.example/next"] {
        assert!(url_surface_loads("navigation-redirect", url, true, false));
    }
    assert_eq!(step(&window, "sample://open", TOP), leave("sample://open"));
    assert!(leaves(gate, SHOWN));
}

#[tokio::test]
async fn a_callback_that_comes_as_the_window_closes_is_not_lost() {
    let (window, result) = callback_window("navigation-closing");
    drop(window);
    assert!(!url_surface_loads(
        "navigation-closing",
        CALLBACK,
        true,
        false
    ));
    assert_eq!(result.await.unwrap(), Ok(CALLBACK.to_string()));
}

#[tokio::test]
async fn a_closed_window_ends_the_wait() {
    let (window, result) = callback_window("navigation-closed");
    drop(window);
    let ended = tokio::time::timeout(Duration::from_secs(10), result).await;
    assert_eq!(
        ended.expect("the wait ends by itself").unwrap(),
        Err(UrlCallbackWaitError::Cancelled)
    );
}
