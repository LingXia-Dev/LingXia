use super::*;
use crate::page::embedded_document::EmbeddedErrorCode;

const WEBKIT: Engine = Engine {
    keeps_document: true,
    reports_late: false,
};
/// WebView2: Chromium, and a load is reported as it sets out.
const EDGE: Engine = Engine {
    keeps_document: false,
    reports_late: false,
};
const ANDROID: Engine = Engine {
    keeps_document: false,
    reports_late: true,
};
const FORM: &str = "https://shop.example/form";
const PAY: &str = "https://bank.example/pay";

fn open_on(engine: Engine, url: &str) -> Screen {
    Screen::new(engine, url, url)
}

fn id(raw: u64) -> NavigationId {
    NavigationId::from_raw(raw)
}

fn network() -> EmbeddedSourceError {
    EmbeddedSourceError {
        code: EmbeddedErrorCode::Network,
        message: "offline".to_string(),
    }
}

fn offline(url: &str) -> FailedLoad {
    FailedLoad {
        url: Some(url.to_string()),
        error: network(),
    }
}

fn look(screen: &mut Screen) -> DocumentSnapshot {
    screen.told = None;
    screen
        .news(str::to_string)
        .expect("nothing was told before")
}

/// Status, loading, host and whether there is a way back.
fn seen(screen: &mut Screen) -> (DocumentStatus, bool, String, bool) {
    let now = look(screen);
    (now.status, now.loading, now.host, now.can_go_back)
}

fn shows(host: &str, loading: bool, back: bool) -> (DocumentStatus, bool, String, bool) {
    (DocumentStatus::Done, loading, host.to_string(), back)
}

const fn empty(
    status: DocumentStatus,
    loading: bool,
    back: bool,
) -> (DocumentStatus, bool, String, bool) {
    (status, loading, String::new(), back)
}

/// The engine sets out for `url`, by a link or by our command.
fn sets_out(screen: &mut Screen, raw: u64, url: &str) {
    goes(screen, raw, url, false);
}

/// The person sends a form to `url`.
fn sends(screen: &mut Screen, raw: u64, url: &str) {
    goes(screen, raw, url, true);
}

fn goes(screen: &mut Screen, raw: u64, url: &str, form: bool) {
    screen.allowed(url, form);
    // WebKit names the address it goes to before it reports the load, WebView2 after.
    if screen.engine.keeps_document {
        assert_eq!(screen.moved(url), None, "not on screen yet");
    }
    if !screen.engine.reports_late {
        screen.started(id(raw), url);
        assert_eq!(screen.moved(url), None, "not on screen yet");
    }
}

fn arrives(screen: &mut Screen, raw: u64, url: &str) {
    if screen.engine.reports_late {
        screen.started(id(raw), url);
    }
    screen.moved(url);
    screen.drawn(id(raw));
}

fn opens(screen: &mut Screen, raw: u64, url: &str) {
    sets_out(screen, raw, url);
    arrives(screen, raw, url);
    screen.loaded(id(raw), url);
}

/// `url` cannot be reached, as each engine tells it.
fn fails(screen: &mut Screen, raw: u64, url: &str, failed: FailedLoad) -> bool {
    sets_out(screen, raw, url);
    ends_failed(screen, raw, url, failed)
}

fn did_not_arrive(screen: &mut Screen, raw: u64, url: &str) {
    ends_failed(screen, raw, url, offline(url));
}

fn ends_failed(screen: &mut Screen, raw: u64, url: &str, failed: FailedLoad) -> bool {
    if screen.engine.reports_late {
        screen.started(id(raw), url);
    }
    // WebKit takes the address back before it says that the load failed.
    if screen.engine.keeps_document
        && let Some(page) = screen.page.as_ref().map(|page| page.url.clone())
    {
        assert_eq!(screen.moved(&page), None);
    }
    let empty = screen.failed(id(raw), failed, true);
    if !screen.engine.keeps_document {
        // Its error page is a step of the history.
        screen.moved(url);
        screen.history(true);
    }
    empty
}

#[test]
fn a_document_is_there_once_drawn_and_reported_once_loaded() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        assert_eq!(
            seen(&mut screen),
            empty(DocumentStatus::Pending, true, false)
        );
        sets_out(&mut screen, 1, FORM);
        assert_eq!(
            seen(&mut screen),
            empty(DocumentStatus::Pending, true, false)
        );
        arrives(&mut screen, 1, FORM);
        assert_eq!(seen(&mut screen), shows("shop.example", true, false));
        screen.retitled("Form");
        let (report, _) = screen.loaded(id(1), FORM);
        assert_eq!(report, Some((FORM.to_string(), "Form".to_string())));
        assert_eq!(seen(&mut screen), shows("shop.example", false, false));
        assert!(screen.news(str::to_string).is_none(), "told already");
    }
}

#[test]
fn the_host_line_never_names_a_site_that_is_not_on_screen() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        sets_out(&mut screen, 2, "https://shop.example/next");
        assert_eq!(seen(&mut screen), shows("shop.example", true, false));
        // It redirects to another site.
        screen.allowed(PAY, false);
        assert_eq!(seen(&mut screen), shows("", true, false));
        arrives(&mut screen, 2, PAY);
        assert_eq!(seen(&mut screen), shows("bank.example", true, false));
    }
}

#[test]
fn a_canceled_load_leaves_the_page_with_its_host() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        sets_out(&mut screen, 2, PAY);
        assert_eq!(seen(&mut screen).2, "");
        // A download: the engine says so in its own way.
        assert!(!screen.refused(PAY, network()));
        if engine.reports_late {
            assert!(!screen.idle(network()));
        } else {
            assert!(!screen.canceled(id(2), network()));
        }
        assert_eq!(seen(&mut screen), shows("shop.example", false, false));
        assert_eq!(look(&mut screen).url, FORM);
    }
}

#[test]
fn a_step_inside_the_page_is_no_load() {
    for engine in [WEBKIT, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        let step = format!("{FORM}#terms");
        screen.allowed(&step, false);
        assert!(!look(&mut screen).loading);
        assert_eq!(screen.moved(&step), Some((step.clone(), String::new())));
        assert_eq!(look(&mut screen).url, step);
        // `pushState` asks nobody.
        let pushed = "https://shop.example/pushed".to_string();
        assert_eq!(screen.moved(&pushed), Some((pushed.clone(), String::new())));
        assert_eq!(screen.moved(&step), Some((step, String::new())), "and back");
    }
}

// In each engine's own order. The next one overtakes a load that is on its way.
#[test]
fn a_site_is_named_and_reported_only_once_it_is_on_screen() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Way {
        Link,
        Form,
        Redirect,
    }
    const HOP: &str = "https://hop.example/to";
    for engine in [WEBKIT, EDGE, ANDROID] {
        for way in [Way::Link, Way::Form, Way::Redirect] {
            let sets_out = |screen: &mut Screen| match way {
                Way::Link => sets_out(screen, 2, PAY),
                Way::Form => sends(screen, 2, PAY),
                Way::Redirect => {
                    sets_out(screen, 2, HOP);
                    screen.allowed(PAY, false);
                    if !engine.reports_late {
                        assert_eq!(screen.moved(PAY), None);
                    }
                }
            };
            let on_form = |screen: &mut Screen| {
                let now = look(screen);
                assert_eq!(
                    (now.status, now.url.as_str()),
                    (DocumentStatus::Done, FORM),
                    "{way:?}"
                );
                assert_ne!(now.host, "bank.example", "{way:?}");
            };

            let mut reached = open_on(engine, FORM);
            opens(&mut reached, 1, FORM);
            sets_out(&mut reached);
            on_form(&mut reached);
            arrives(&mut reached, 2, PAY);
            assert_eq!(seen(&mut reached).2, "bank.example");
            assert_eq!(
                reached.loaded(id(2), PAY).0,
                Some((PAY.to_string(), String::new()))
            );

            let mut failed = open_on(engine, FORM);
            opens(&mut failed, 1, FORM);
            sets_out(&mut failed);
            on_form(&mut failed);
            did_not_arrive(&mut failed, 2, PAY);
            let again = match (way, engine.keeps_document) {
                (Way::Form, true) => None,
                (Way::Form, false) => Some(Command::GoBack),
                (_, true) => Some(Command::Load(PAY.to_string())),
                (_, false) => Some(Command::Reload),
            };
            assert_eq!(failed.reload(), again, "{way:?}");

            let mut overtaken = open_on(engine, FORM);
            opens(&mut overtaken, 1, FORM);
            sets_out(&mut overtaken);
            if !engine.reports_late {
                if engine.keeps_document {
                    assert_eq!(overtaken.moved(FORM), None);
                }
                assert!(!overtaken.canceled(id(2), network()));
                on_form(&mut overtaken);
            }
            const NEXT: &str = "https://shop.example/next";
            opens(&mut overtaken, 3, NEXT);
            assert_eq!(seen(&mut overtaken), shows("shop.example", false, false));
            assert_eq!(look(&mut overtaken).url, NEXT);
        }
    }
}

#[test]
fn back_names_the_page_before_only_once_it_is_on_screen() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let there = || {
            let mut screen = open_on(engine, FORM);
            opens(&mut screen, 1, FORM);
            opens(&mut screen, 2, PAY);
            screen.history(true);
            screen
        };
        let mut reached = there();
        assert_eq!(reached.go_back(), Some(Command::GoBack));
        if engine.keeps_document {
            assert_eq!(reached.moved(FORM), None);
            assert_eq!(seen(&mut reached).2, "bank.example");
        }
        arrives_back(&mut reached, 3, FORM);
        assert_eq!(seen(&mut reached), shows("shop.example", false, false));

        if engine.keeps_document {
            let mut failed = there();
            failed.go_back();
            assert_eq!(failed.moved(FORM), None);
            fails(&mut failed, 3, FORM, offline(FORM));
            assert_eq!(failed.reload(), Some(Command::Load(FORM.to_string())));

            let mut overtaken = there();
            overtaken.go_back();
            assert_eq!(overtaken.moved(FORM), None);
            opens(&mut overtaken, 3, "https://bank.example/next");
            assert_eq!(overtaken.settled(), None);
            assert_eq!(look(&mut overtaken).url, "https://bank.example/next");
        }
    }
}

#[test]
fn back_inside_the_page_counts_too() {
    let step = format!("{FORM}#terms");
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        screen.moved(&step);
        screen.history(true);
        assert_eq!(screen.go_back(), Some(Command::GoBack));
        let mut report = screen.moved(FORM);
        screen.history(false);
        if engine.keeps_document {
            assert_eq!(report, None, "it may be another page");
            report = screen.settled();
        }
        assert_eq!(report, Some((FORM.to_string(), String::new())));
        assert_eq!(screen.settled(), None, "once");
    }
}

#[test]
fn a_step_back_with_nothing_before_it_holds_nothing_up() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    screen.history(true);
    assert_eq!(screen.go_back(), Some(Command::GoBack));
    assert_eq!(screen.go_back(), None, "one at a time");
    screen.history(false);
    let step = "https://shop.example/step".to_string();
    assert_eq!(screen.moved(&step), Some((step, String::new())));
    screen.history(true);
    assert_eq!(screen.go_back(), Some(Command::GoBack));
    assert_eq!(screen.moved(FORM), None);
    screen.history(false);
    assert!(screen.settled().is_some(), "this one was a step");
}

#[test]
fn a_page_may_step_on_while_it_leaves_for_another() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    screen.allowed(PAY, false);
    // `pushState` in the same turn as the link asks nobody.
    let step = "https://shop.example/step".to_string();
    assert_eq!(screen.moved(&step), Some((step.clone(), String::new())));
    assert_eq!(screen.moved(PAY), None);
    screen.started(id(2), PAY);
    screen.failed(id(2), offline(PAY), true);
    assert_eq!(screen.reload(), Some(Command::Load(PAY.to_string())));
}

#[test]
fn a_person_who_stays_when_the_page_asks_goes_on_in_it() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    // Let go, and then the page's own "Leave?" was answered with no.
    screen.allowed(PAY, false);
    let step = "https://shop.example/step";
    assert_eq!(screen.moved(step), Some((step.to_string(), String::new())));
    assert_eq!(seen(&mut screen), shows("shop.example", false, false));
}

#[test]
fn a_first_load_that_leads_nowhere_has_failed_and_can_be_tried_again() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut refused = open_on(engine, FORM);
        sets_out(&mut refused, 1, FORM);
        assert!(refused.refused(PAY, network()));
        assert_eq!(
            seen(&mut refused),
            empty(DocumentStatus::Failed, false, false)
        );
        // Android reports the refused address as a loaded page.
        refused.started(id(2), PAY);
        assert_eq!(refused.loaded(id(2), PAY).0, None);
        assert_eq!(refused.status, DocumentStatus::Failed);
        assert_eq!(refused.reload(), Some(Command::Load(FORM.to_string())));
        assert_eq!(
            seen(&mut refused),
            empty(DocumentStatus::Pending, true, false)
        );
        opens(&mut refused, 3, FORM);
        assert_eq!(seen(&mut refused), shows("shop.example", false, false));

        // An answer without a document.
        let mut nothing = open_on(engine, FORM);
        sets_out(&mut nothing, 1, FORM);
        let gave_up = if engine.reports_late {
            nothing.idle(network())
        } else {
            nothing.canceled(id(1), network())
        };
        assert!(gave_up);
        assert_eq!(look(&mut nothing).error, Some(network()));
    }
}

#[test]
fn a_failed_load_does_not_cost_the_document_before_it() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        assert!(fails(&mut screen, 2, PAY, offline(PAY)));
        assert_eq!(
            seen(&mut screen),
            empty(DocumentStatus::Failed, false, true)
        );
        let now = look(&mut screen);
        assert_eq!((now.url.as_str(), now.error), ("", Some(network())));

        let back = screen.go_back();
        if engine.keeps_document {
            assert_eq!(back, None, "only shown again, never loaded again");
        } else {
            assert_eq!(back, Some(Command::GoBack));
            assert_eq!(seen(&mut screen).0, DocumentStatus::Pending);
            arrives_back(&mut screen, 3, FORM);
        }
        assert_eq!(seen(&mut screen), shows("shop.example", false, false));
        assert_eq!(look(&mut screen).error, None);
    }
}

/// The step back we asked for, or the page itself, leads to the page at `url`. Only WebKit asks.
fn arrives_back(screen: &mut Screen, raw: u64, url: &str) {
    if screen.engine.keeps_document {
        if screen.going_back.is_some() {
            assert_eq!(screen.moved(url), None, "not on screen yet");
        }
        screen.history(false);
        screen.allowed(url, false);
        assert_eq!(screen.moved(url), None, "not on screen yet");
    }
    screen.started(id(raw), url);
    screen.moved(url);
    screen.history(false);
    screen.drawn(id(raw));
    screen.loaded(id(raw), url);
}

#[test]
fn try_again_loads_the_address_that_failed() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        fails(&mut screen, 2, PAY, offline(PAY));
        let again = screen.reload();
        if engine.keeps_document {
            assert_eq!(again, Some(Command::Load(PAY.to_string())));
        } else {
            // The engine's error page is the one of that address.
            assert_eq!(again, Some(Command::Reload));
        }
        assert_eq!(
            seen(&mut screen),
            empty(DocumentStatus::Pending, true, true)
        );
        opens(&mut screen, 3, PAY);
        assert_eq!(seen(&mut screen).2, "bank.example");
    }
}

#[test]
fn back_during_another_try_shows_the_document_before() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    fails(&mut screen, 2, PAY, offline(PAY));
    screen.reload();
    sets_out(&mut screen, 3, PAY);
    assert_eq!(screen.go_back(), Some(Command::Stop));
    assert!(!screen.canceled(id(3), network()));
    assert_eq!(seen(&mut screen), shows("shop.example", false, false));
}

#[test]
fn a_form_that_failed_is_gone_back_to() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        sends(&mut screen, 2, PAY);
        did_not_arrive(&mut screen, 2, PAY);
        let again = screen.reload();
        if engine.keeps_document {
            assert_eq!(again, None);
            assert_eq!(seen(&mut screen), shows("shop.example", false, false));
        } else {
            assert_eq!(again, Some(Command::GoBack));
            assert_eq!(screen.reload(), None, "it is on its way back");
        }
    }
}

#[test]
fn the_answer_to_a_form_is_asked_for_by_its_address() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        sends(&mut screen, 2, PAY);
        arrives(&mut screen, 2, PAY);
        screen.loaded(id(2), PAY);
        screen.moved(&format!("{PAY}#receipt"));
        let by_address = Some(Command::Load(PAY.to_string()));
        assert_eq!(screen.reload(), by_address);

        // Going on from there and back again asks nobody, and is the same answer.
        opens(&mut screen, 3, FORM);
        arrives_back(&mut screen, 4, PAY);
        assert_eq!(screen.reload(), by_address);
        fails(&mut screen, 5, PAY, offline(PAY));
        assert_eq!(screen.reload(), by_address, "nor after that failed");
    }
}

#[test]
fn a_redirect_carries_the_form_on_or_drops_it() {
    const THANKS: &str = "https://bank.example/thanks";
    for engine in [WEBKIT, EDGE, ANDROID] {
        for keeps_form in [false, true] {
            let on_its_way = |screen: &mut Screen| {
                opens(screen, 1, FORM);
                sends(screen, 2, PAY);
                screen.allowed(THANKS, keeps_form);
            };
            let mut screen = open_on(engine, FORM);
            on_its_way(&mut screen);
            arrives(&mut screen, 2, THANKS);
            screen.loaded(id(2), THANKS);
            let again = match keeps_form {
                true => Command::Load(THANKS.to_string()),
                false => Command::Reload,
            };
            assert_eq!(screen.reload(), Some(again));

            let mut screen = open_on(engine, FORM);
            on_its_way(&mut screen);
            did_not_arrive(&mut screen, 2, THANKS);
            let again = match (keeps_form, engine.keeps_document) {
                (true, true) => None,
                (true, false) => Some(Command::GoBack),
                (false, true) => Some(Command::Load(THANKS.to_string())),
                (false, false) => Some(Command::Reload),
            };
            assert_eq!(screen.reload(), again);
        }
    }
}

// Android and ArkWeb may answer a reload with nothing at all.
#[test]
fn a_reload_that_leads_to_no_load_is_over() {
    let mut screen = open_on(ANDROID, FORM);
    opens(&mut screen, 1, FORM);
    assert_eq!(screen.reload(), Some(Command::Reload));
    assert_eq!(seen(&mut screen), shows("shop.example", true, false));
    assert!(!screen.idle(network()));
    assert_eq!(seen(&mut screen), shows("shop.example", false, false));
}

#[test]
fn only_a_document_the_person_sees_or_opened_may_leave() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        assert!(screen.may_leave(), "the person opened it");
        opens(&mut screen, 1, FORM);
        assert!(screen.may_leave());
        fails(&mut screen, 2, PAY, offline(PAY));
        assert!(!screen.may_leave());
        screen.reload();
        // WebKit runs the document before, behind the empty box.
        assert_eq!(screen.may_leave(), !engine.keeps_document);
        screen.end();
        assert!(!screen.may_leave());
    }
}

// WebKit answers a load of the address it shows, up to its fragment, by scrolling.
#[test]
fn a_page_that_failed_to_load_again_is_loaded_again() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    let here = format!("{FORM}#terms");
    screen.moved(&here);
    assert_eq!(screen.reload(), Some(Command::Reload));
    fails(&mut screen, 2, &here, offline(&here));
    assert_eq!(screen.reload(), Some(Command::Reload));
}

#[test]
fn a_document_that_came_only_in_part_empties_the_box() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    sets_out(&mut screen, 2, PAY);
    arrives(&mut screen, 2, PAY);
    screen.history(true);
    assert!(screen.failed(id(2), offline(PAY), true));
    assert_eq!(
        seen(&mut screen),
        empty(DocumentStatus::Failed, false, true)
    );
    assert_eq!(screen.reload(), Some(Command::Reload));
}

#[test]
fn without_a_listener_a_document_the_engine_kept_stays() {
    for engine in [WEBKIT, EDGE] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        sets_out(&mut screen, 2, PAY);
        let emptied = screen.failed(id(2), offline(PAY), false);
        assert_eq!(emptied, !engine.keeps_document);
        assert_eq!(look(&mut screen).error.is_some(), emptied);
    }
}

#[test]
fn a_crash_leads_to_a_new_view_at_the_same_address() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    opens(&mut screen, 2, PAY);
    screen.history(true);
    screen.crashed(network());
    assert_eq!(
        seen(&mut screen),
        empty(DocumentStatus::Failed, false, false)
    );
    assert_eq!(screen.reload(), Some(Command::Reopen(PAY.to_string())));
}

#[test]
fn a_new_source_is_a_document_of_its_own() {
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FORM);
        opens(&mut screen, 1, FORM);
        sets_out(&mut screen, 2, PAY);
        screen.show("https://help.example/", "https://help.example/");
        assert_eq!(
            seen(&mut screen),
            empty(DocumentStatus::Pending, true, false)
        );
        // What is left of the one before.
        assert!(!screen.canceled(id(2), network()));
        assert_eq!(screen.loaded(id(1), FORM).0, None);
        screen.history(true);
        assert_eq!(
            seen(&mut screen),
            empty(DocumentStatus::Pending, true, false)
        );

        sets_out(&mut screen, 3, "https://help.example/");
        if engine.reports_late {
            screen.started(id(3), "https://help.example/");
        }
        screen.moved("https://help.example/");
        assert!(screen.drawn(id(3)), "the history begins here");
        assert_eq!(seen(&mut screen), shows("help.example", true, false));
    }
}

#[test]
fn an_ended_document_is_empty_and_takes_no_command() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    screen.history(true);
    screen.end();
    assert_eq!(
        seen(&mut screen),
        empty(DocumentStatus::Closed, false, false)
    );
    screen.started(id(2), PAY);
    screen.moved(PAY);
    assert!(!screen.failed(id(2), offline(PAY), true));
    assert_eq!(screen.status, DocumentStatus::Closed);
    assert_eq!((screen.reload(), screen.go_back()), (None, None));
}

#[test]
fn a_file_of_ours_has_no_host() {
    let mut screen = open_on(WEBKIT, "lx://embed-1/doc");
    opens(&mut screen, 1, "lx://embed-1/doc");
    assert_eq!(seen(&mut screen), shows("", false, false));
}

// A site could otherwise show the packaged file the page chose, with what the site adds to it.
#[test]
fn only_the_page_leads_back_to_a_file_of_ours() {
    const FILE: &str = "lx://embed-1/doc";
    for engine in [WEBKIT, EDGE, ANDROID] {
        let mut screen = open_on(engine, FILE);
        assert!(screen.may_show_files());
        opens(&mut screen, 1, FILE);
        assert!(screen.may_show_files(), "a link inside the file");
        opens(&mut screen, 2, PAY);
        screen.history(true);
        assert!(!screen.may_show_files());
        assert_eq!(screen.go_back(), Some(Command::GoBack));
        assert!(screen.may_show_files());
        arrives_back(&mut screen, 3, FILE);
        assert_eq!(look(&mut screen).url, FILE);
    }
}

#[test]
fn a_refused_source_is_judged_again() {
    let mut screen = open_on(WEBKIT, FORM);
    opens(&mut screen, 1, FORM);
    screen.unusable("pages/missing.html", network());
    let now = look(&mut screen);
    assert_eq!(
        (now.src.as_str(), now.status),
        ("pages/missing.html", DocumentStatus::Failed)
    );
    assert_eq!(screen.go_back(), None, "that was another document");
    for _ in 0..2 {
        assert_eq!(
            screen.reload(),
            Some(Command::Open("pages/missing.html".to_string()))
        );
    }
}
