use super::*;
use lingxia_platform::dialog_scope::presented;
use lingxia_platform::system_answer::EntryState;
use std::sync::atomic::AtomicU64;

/// The edge registry, the presenter and the link are process-wide.
static LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

fn run<F: std::future::Future>(fut: F) -> F::Output {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap()
        .block_on(fut)
}

const APP: &str = "app.shown";

/// A dev session that answers each method from its table and records the order of calls.
#[derive(Default)]
struct Session {
    calls: Mutex<Vec<(String, Value)>>,
    epoch: AtomicU64,
    claims: AtomicU64,
    /// `present` waits until this is notified.
    hold_present: AtomicBool,
    present_released: tokio::sync::Notify,
    present_entered: tokio::sync::Notify,
    claim_error: Mutex<Option<LinkError>>,
    drive: Mutex<Option<DriveReport>>,
    documents: Mutex<Vec<(String, String)>>,
    settle_dismissed: AtomicBool,
    created: AtomicU64,
    present_error: Mutex<Option<LinkError>>,
    cancel_error: Mutex<Option<LinkError>>,
    cancel_state: Mutex<Option<&'static str>>,
    complete_error: Mutex<Option<LinkError>>,
}

impl Session {
    fn methods(&self) -> Vec<String> {
        lock(&self.calls).iter().map(|(m, _)| m.clone()).collect()
    }
    fn calls_of(&self, method: &str) -> Vec<Value> {
        lock(&self.calls)
            .iter()
            .filter(|(m, _)| m == method)
            .map(|(_, p)| p.clone())
            .collect()
    }
}

fn performed(request_id: &str) -> DriveReport {
    DriveReport {
        request_id: request_id.into(),
        status: DriveStatus::Performed,
        step: "done".into(),
        error: None,
        elapsed_ms: 1,
    }
}

impl Link for Arc<Session> {
    fn call(
        &self,
        method: &'static str,
        params: Value,
    ) -> BoxFuture<'static, Result<Value, LinkError>> {
        let session = self.clone();
        Box::pin(async move {
            lock(&session.calls).push((method.to_string(), params.clone()));
            match method {
                method::CLAIM => {
                    if let Some(error) = lock(&session.claim_error).clone() {
                        return Err(error);
                    }
                    let n = session.claims.fetch_add(1, Ordering::SeqCst) + 1;
                    Ok(json!({ "token": format!("tok-{n}") }))
                }
                method::PRESENT => {
                    if session.hold_present.load(Ordering::SeqCst) {
                        session.present_entered.notify_one();
                        session.present_released.notified().await;
                    }
                    if let Some(error) = lock(&session.present_error).clone() {
                        return Err(error);
                    }
                    Ok(json!({ "armed": true, "requestId": params["requestId"] }))
                }
                method::CANCEL => match lock(&session.cancel_error).clone() {
                    Some(error) => Err(error),
                    None => Ok(json!({
                        "state": lock(&session.cancel_state).unwrap_or("canceled")
                    })),
                },
                method::COMPLETE => {
                    if let Some(error) = lock(&session.complete_error).clone() {
                        return Err(error);
                    }
                    // A scripted drive with no id reports on the one completed.
                    let mut drive = lock(&session.drive)
                        .clone()
                        .unwrap_or_else(|| performed(""));
                    if drive.request_id.is_empty() {
                        drive.request_id = params["requestId"].as_str().unwrap().to_string();
                    }
                    Ok(json!({ "drive": drive }))
                }
                method::SETTLE => Ok(json!({
                    "drives": [],
                    "dismissed": session.settle_dismissed.load(Ordering::SeqCst),
                    "failures": [],
                })),
                method::DOCUMENT_CREATE => {
                    let name = params["name"].as_str().unwrap().to_string();
                    let mut documents = lock(&session.documents);
                    let id = format!("doc-{}", session.created.fetch_add(1, Ordering::SeqCst) + 1);
                    documents.push((id.clone(), name.clone()));
                    Ok(
                        json!({ "id": id, "name": name, "grant": format!("content://fixtures/document/{id}%20{name}") }),
                    )
                }
                method::DOCUMENT_REMOVE => {
                    let id = params["id"].as_str().unwrap();
                    lock(&session.documents).retain(|(doc, _)| doc != id);
                    Ok(json!({}))
                }
                method::ENSURE => Ok(
                    json!({ "platform": "android", "backend": "uiautomation", "state": "ready", "holder": null }),
                ),
                _ => Ok(json!({})),
            }
        })
    }

    fn notify(&self, method: &'static str, params: Value) {
        lock(&self.calls).push((method.to_string(), params));
    }

    fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct Reclaimer {
    deleted: Mutex<Vec<(String, String)>>,
    session: Mutex<Option<Arc<Session>>>,
    /// The app cannot prove the document its own.
    uncertain: AtomicBool,
}

struct SharedReclaimer(Arc<Reclaimer>);

impl edge::DocumentReclaimer for SharedReclaimer {
    fn delete_and_forget(
        &self,
        appid: &str,
        grant: &str,
    ) -> BoxFuture<'static, Result<(), lingxia_error::Error>> {
        lock(&self.0.deleted).push((appid.into(), grant.into()));
        if let Some(session) = lock(&self.0.session).as_ref() {
            lock(&session.calls).push(("reclaimer.delete".into(), json!({ "grant": grant })));
        }
        let uncertain = self.0.uncertain.load(Ordering::SeqCst);
        Box::pin(async move {
            if uncertain {
                Err(lingxia_error::Error::invalid_state(
                    "the saved document was left in place: another handle names it",
                ))
            } else {
                Ok(())
            }
        })
    }
}

struct Harness {
    session: Arc<Session>,
    reclaimer: Arc<Reclaimer>,
    scope: Arc<SystemRunScope>,
    attempt: Arc<AtomicU64>,
    live: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<Value>>>,
}

impl Harness {
    fn new(run_id: &str) -> Self {
        set_platform(Some("android"));
        let session = Arc::new(Session::default());
        set_link(Arc::new(session.clone()));
        register_presenter();
        let reclaimer = Arc::new(Reclaimer::default());
        *lock(&reclaimer.session) = Some(session.clone());
        edge::set_document_reclaimer(Some(Arc::new(SharedReclaimer(reclaimer.clone()))));
        let attempt = Arc::new(AtomicU64::new(1));
        let live = Arc::new(AtomicBool::new(true));
        let events = Arc::new(Mutex::new(Vec::new()));
        let (a, l, e) = (attempt.clone(), live.clone(), events.clone());
        let scope = SystemRunScope::new(
            run_id.into(),
            move || match a.load(Ordering::SeqCst) {
                0 => Ok(None),
                n => Ok(Some(n)),
            },
            move || l.load(Ordering::SeqCst),
            move |event| lock(&e).push(event),
        );
        Self {
            session,
            reclaimer,
            scope,
            attempt,
            live,
            events,
        }
    }

    async fn prepared(run_id: &str) -> Self {
        let harness = Self::new(run_id);
        prepare(&harness.scope, "ensure").await.unwrap();
        harness
    }

    /// The test moves on to its next attempt.
    fn next_attempt(&self) {
        self.attempt.fetch_add(1, Ordering::SeqCst);
    }

    fn end(&self) {
        clear_run(&self.scope.run_id);
    }
}

/// The app's save: the platform answers `chosen` once the dialog was presented.
async fn app_saves(
    suggested: &str,
    chosen: (&str, &str),
) -> Result<(String, String), lingxia_error::Error> {
    let chosen = (chosen.0.to_string(), chosen.1.to_string());
    presented(
        APP,
        "pick.saveFile",
        || json!({ "suggestedName": suggested }),
        |result: &Result<(String, String), lingxia_error::Error>| match result {
            Ok((name, grant)) => DialogOutcome::Chosen {
                name: name.clone(),
                grant: grant.clone(),
            },
            Err(error) => DialogOutcome::failed(error),
        },
        || async move { Ok(chosen) },
    )
    .await
}

async fn app_opens(chosen: (&str, &str)) -> Result<(String, String), lingxia_error::Error> {
    let chosen = (chosen.0.to_string(), chosen.1.to_string());
    presented(
        APP,
        "pick.file.readwrite",
        || json!({}),
        |result: &Result<(String, String), lingxia_error::Error>| match result {
            Ok((name, grant)) => DialogOutcome::Chosen {
                name: name.clone(),
                grant: grant.clone(),
            },
            Err(error) => DialogOutcome::failed(error),
        },
        || async move { Ok(chosen) },
    )
    .await
}

#[test]
fn a_shown_answer_is_refused_where_it_cannot_be_carried_out() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::new("run-refuse");
        let scope = Some(&harness.scope);
        let code = |r: Result<u64, Refusal>| r.unwrap_err().code;

        assert_eq!(
            code(book(scope, APP, "pick.saveFile", json!({})).await),
            crate::error::E_INVALID_STATE,
            "not prepared: requires.systemDialogs was not declared"
        );
        prepare(&harness.scope, "ensure").await.unwrap();
        assert_eq!(
            code(book(scope, APP, "pick.saveFile", json!({ "denied": true })).await),
            crate::error::E_NOT_SUPPORTED
        );
        assert_eq!(
            code(
                book(
                    scope,
                    APP,
                    "pick.file.readwrite",
                    json!({ "files": ["/tmp/a.md"] })
                )
                .await
            ),
            crate::error::E_INVALID_ARG,
            "a shown pick takes a SystemDocument, never a path"
        );
        assert_eq!(
            code(
                book(
                    scope,
                    APP,
                    "pick.file.readwrite",
                    json!({ "files": [{ "id": "doc-9", "name": "x.md" }] })
                )
                .await
            ),
            crate::error::E_INVALID_STATE,
            "a document this attempt did not create"
        );
        assert_eq!(
            code(book(scope, APP, "pick.saveFile", json!({ "files": ["../x.md"] })).await),
            crate::error::E_INVALID_ARG
        );
        assert_eq!(
            code(book(scope, APP, "share", json!({})).await),
            crate::error::E_NOT_SUPPORTED,
            "booked-only kind"
        );
        set_platform(Some("ios"));
        assert_eq!(
            code(book(scope, APP, "pick.saveFile", json!({})).await),
            crate::error::E_NOT_SUPPORTED
        );
        harness.attempt.store(0, Ordering::SeqCst);
        set_platform(Some("android"));
        assert_eq!(
            code(book(scope, APP, "pick.saveFile", json!({})).await),
            crate::error::E_INVALID_STATE,
            "outside a test"
        );
        assert!(
            harness.session.calls_of(method::CLAIM).is_empty(),
            "no refusal claims a token"
        );

        let (_, booked) = parse_booked("pick.file", json!({ "files": ["/tmp/a.md"] })).unwrap();
        assert_eq!(booked.files, ["/tmp/a.md"]);
        assert_eq!(
            parse_booked(
                "pick.file",
                json!({ "files": [{ "id": "d", "name": "a.md" }] })
            )
            .unwrap_err()
            .code,
            crate::error::E_INVALID_ARG,
            "a SystemDocument answers only a shown pick"
        );
        assert_eq!(
            parse_booked("pick.nothing", json!({})).unwrap_err().code,
            crate::error::E_INVALID_ARG
        );
        harness.end();
    });
}

#[test]
fn harmony_refuses_a_named_save_when_the_app_suggests_another_name() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-harmony").await;
        set_platform(Some("harmony"));
        book(
            Some(&harness.scope),
            APP,
            "pick.saveFile",
            json!({ "files": ["notes.md"] }),
        )
        .await
        .unwrap();
        let error = app_saves("draft.md", ("draft.md", "file://docs/draft.md"))
            .await
            .unwrap_err();
        assert_eq!(error.code(), lingxia_error::code::NOT_SUPPORTED);
        assert!(harness.session.calls_of(method::PRESENT).is_empty());
        let end = finalize(&harness.scope.run_id, 1).await;
        assert_eq!(end.incomplete.len(), 1, "{end:?}");
        assert!(end.incomplete[0].contains("suggested name"), "{end:?}");
        harness.end();
    });
}

#[test]
fn concurrent_first_uses_share_one_claim_and_a_reconnect_claims_anew() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-lease").await;
        let scope = Some(&harness.scope);
        let (a, b) = tokio::join!(
            book(scope, APP, "pick.saveFile", json!({})),
            book(scope, APP, "pick.saveFile", json!({ "cancel": true })),
        );
        a.unwrap();
        b.unwrap();
        assert_eq!(harness.session.calls_of(method::CLAIM).len(), 1);
        harness.session.epoch.store(7, Ordering::SeqCst);
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        let claims = harness.session.calls_of(method::CLAIM);
        assert_eq!(claims.len(), 2);
        assert_eq!(claims[1]["runtimeEpoch"], 7);
        assert_eq!(claims[1]["attempt"], 1);
        // The earlier claim's bookings were made on a connection that is gone.
        harness.end();
    });
}

#[test]
fn an_unknown_run_refuses_the_claim_as_a_state_error() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-unknown").await;
        *lock(&harness.session.claim_error) = Some(LinkError {
            code: code::RUN_UNKNOWN.into(),
            message: "(failed): no run run-unknown holds the operator".into(),
        });
        let refusal = book(Some(&harness.scope), APP, "pick.saveFile", json!({}))
            .await
            .unwrap_err();
        assert_eq!(refusal.code, crate::error::E_INVALID_STATE);
        assert_eq!(refusal.message, "no run run-unknown holds the operator");
        assert!(edge::requests(None, None, false).is_empty());
        let end = finalize(&harness.scope.run_id, 1).await;
        assert_eq!(end, AnswersEnd::default(), "nothing was booked");
        harness.end();
    });
}

#[test]
fn a_shown_save_is_verified_and_its_document_removed_at_the_attempt_end() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-save").await;
        book(
            Some(&harness.scope),
            APP,
            "pick.saveFile",
            json!({ "files": ["report-1.md"] }),
        )
        .await
        .unwrap();
        let saved = app_saves("draft.md", ("report-1.md", "content://docs/report-1.md"))
            .await
            .unwrap();
        assert_eq!(saved.0, "report-1.md");
        let present = &harness.session.calls_of(method::PRESENT)[0];
        assert_eq!(
            present["answer"],
            json!({ "save": { "name": "report-1.md" } })
        );
        assert_eq!(present["request"]["suggestedName"], "draft.md");
        assert_eq!(present["token"], "tok-1");

        let end = finalize(&harness.scope.run_id, 1).await;
        assert_eq!(end, AnswersEnd::default());
        assert_eq!(
            *lock(&harness.reclaimer.deleted),
            [(APP.to_string(), "content://docs/report-1.md".to_string())]
        );
        assert_eq!(lock(&harness.events).len(), 1);
        assert_eq!(lock(&harness.events)[0]["phase"], "system_dialog");
        assert!(
            lock(&harness.events)[0]["message"]
                .as_str()
                .unwrap()
                .contains("verified")
        );
        harness.end();
    });
}

#[test]
fn a_save_under_another_name_or_a_failed_drive_is_a_mismatch() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-mismatch").await;
        let scope = Some(&harness.scope);
        // The picker saved `name (1).md` beside an existing file.
        book(scope, APP, "pick.saveFile", json!({ "files": ["name.md"] }))
            .await
            .unwrap();
        app_saves("draft.md", ("name (1).md", "content://docs/name%20(1).md"))
            .await
            .unwrap();
        // A cancel the operator could not perform.
        book(scope, APP, "pick.saveFile", json!({ "cancel": true }))
            .await
            .unwrap();
        *lock(&harness.session.drive) = Some(DriveReport {
            status: DriveStatus::Failed,
            step: "tap-cancel".into(),
            ..performed("")
        });
        let _ = presented(
            APP,
            "pick.saveFile",
            || json!({}),
            |_: &Result<(), lingxia_error::Error>| DialogOutcome::Dismissed,
            || async { Ok(()) },
        )
        .await;

        let end = finalize(&harness.scope.run_id, 1).await;
        assert_eq!(end.mismatched.len(), 2, "{end:?}");
        assert!(end.mismatched[0].contains("name (1).md"), "{end:?}");
        assert!(end.mismatched[1].contains("tap-cancel"), "{end:?}");
        assert_eq!(
            lock(&harness.reclaimer.deleted).len(),
            0,
            "a save that is not the answer's deletes nothing"
        );
        harness.end();
    });
}

#[test]
fn a_shown_pick_is_verified_on_the_exact_grant_of_its_document() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-open").await;
        let scope = &harness.scope;
        let (id, name) = create_document(scope, "fixture.md", "hello").await.unwrap();
        let doc = json!({ "files": [{ "id": id, "name": name }] });
        book(Some(scope), APP, "pick.file.readwrite", doc.clone())
            .await
            .unwrap();
        // Same document, grant percent-encoded differently.
        app_opens(("fixture.md", "content://fixtures/document/doc-1 fixture.md"))
            .await
            .unwrap();
        book(Some(scope), APP, "pick.file.readwrite", doc)
            .await
            .unwrap();
        // A grant that only ends like the document's.
        app_opens(("fixture.md", "content://elsewhere/doc-1%20fixture.md"))
            .await
            .unwrap();

        let end = finalize(&scope.run_id, 1).await;
        assert_eq!(end.mismatched.len(), 1, "{end:?}");
        assert!(end.mismatched[0].contains("grant"), "{end:?}");
        assert_eq!(
            harness.session.calls_of(method::PRESENT)[0]["answer"],
            json!({ "open": { "document": "doc-1" } })
        );
        assert!(
            lock(&harness.session.documents).is_empty(),
            "the fixture was removed"
        );
        assert!(
            lock(&harness.reclaimer.deleted).is_empty(),
            "a pick saves nothing"
        );
        harness.end();
    });
}

#[test]
fn an_unused_answer_fails_the_attempt_and_a_shown_slot_never_falls_to_another_app() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-unused").await;
        let scope = Some(&harness.scope);
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        edge::book(
            "pick.file",
            harness.scope.owner(APP).unwrap(),
            Booking::Booked(Default::default()),
        )
        .unwrap();
        // Another app's save presents for real and takes nothing.
        let other: Result<(String, String), _> = presented(
            "app.other",
            "pick.saveFile",
            || json!({}),
            |_: &Result<(String, String), lingxia_error::Error>| DialogOutcome::Dismissed,
            || async { Ok(("x.md".to_string(), String::new())) },
        )
        .await;
        other.unwrap();
        assert!(harness.session.calls_of(method::PRESENT).is_empty());

        let end = finalize(&harness.scope.run_id, 1).await;
        assert_eq!(end.unused.len(), 2, "{end:?}");
        assert!(
            end.unused
                .iter()
                .any(|u| u.contains("shown `pick.saveFile`"))
        );
        assert!(end.unused.iter().any(|u| u.contains("booked `pick.file`")));
        assert!(
            harness
                .session
                .methods()
                .contains(&method::RELEASE.to_string()),
            "the claimed token is released"
        );
        harness.end();
    });
}

#[test]
fn an_attempt_ending_while_its_answer_arms_revokes_it_and_the_dialog_never_shows() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-race").await;
        book(Some(&harness.scope), APP, "pick.saveFile", json!({}))
            .await
            .unwrap();
        harness.session.hold_present.store(true, Ordering::SeqCst);
        let ran = Arc::new(AtomicBool::new(false));
        let flag = ran.clone();
        let entered = harness.session.clone();
        let app = tokio::spawn(async move {
            presented(
                APP,
                "pick.saveFile",
                || json!({ "suggestedName": "a.md" }),
                |_: &Result<(), lingxia_error::Error>| DialogOutcome::Dismissed,
                || async move {
                    flag.store(true, Ordering::SeqCst);
                    Ok(())
                },
            )
            .await
        });
        entered.present_entered.notified().await;
        let id = *lock(&TABLE).shown.keys().next().unwrap();
        assert_eq!(edge::state(id), Some(EntryState::Arming));

        // The attempt ends: its finalizer runs while `present` is in flight.
        harness.next_attempt();
        let end = finalize(&harness.scope.run_id, 1).await;
        assert_eq!(edge::state(id), Some(EntryState::Revoked));
        harness.session.present_released.notify_one();
        let error = app.await.unwrap().unwrap_err();

        assert_eq!(error.code(), lingxia_error::code::INVALID_STATE);
        assert!(!ran.load(Ordering::SeqCst), "the platform never presented");
        assert_eq!(end.incomplete.len(), 1, "{end:?}");
        assert!(end.incomplete[0].contains("arming"), "{end:?}");
        let cancels = harness.session.calls_of(method::CANCEL);
        assert_eq!(
            cancels.len(),
            1,
            "the armed drive is cancelled: {:?}",
            harness.session.methods()
        );
        assert_eq!(
            cancels[0]["reason"], "attemptEnded",
            "the finalizer names the drive it never saw armed"
        );
        assert_eq!(
            cancels[0]["requestId"],
            harness.session.calls_of(method::PRESENT)[0]["requestId"]
        );
        harness.end();
    });
}

#[test]
fn the_finalizer_cancels_and_settles_before_it_reports_then_removes_once() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-order").await;
        let scope = &harness.scope;
        create_document(scope, "kept.md", "x").await.unwrap();
        book(
            Some(scope),
            APP,
            "pick.saveFile",
            json!({ "files": ["out.md"] }),
        )
        .await
        .unwrap();
        app_saves("draft.md", ("out.md", "content://docs/out.md"))
            .await
            .unwrap();
        book(Some(scope), APP, "pick.saveFile", json!({}))
            .await
            .unwrap();
        harness
            .session
            .settle_dismissed
            .store(true, Ordering::SeqCst);
        let before = lock(&harness.session.calls).len();

        let end = finalize(&scope.run_id, 1).await;
        let order: Vec<String> = harness.session.methods()[before..].to_vec();
        assert_eq!(
            order,
            [
                method::SETTLE.to_string(),
                "reclaimer.delete".into(),
                method::DOCUMENT_REMOVE.into(),
                method::RELEASE.into(),
            ]
        );
        assert!(end.dismissed);
        assert_eq!(end.unused.len(), 1);
        assert_eq!(
            lock(&harness.events).len(),
            2,
            "one diagnostic per shown answer"
        );
        assert_eq!(
            finalize(&scope.run_id, 1).await,
            AnswersEnd::default(),
            "a second end finds nothing"
        );
        assert_eq!(lock(&harness.session.calls).len(), before + order.len());
        harness.end();
    });
}

#[test]
fn a_retried_attempt_creates_its_documents_anew() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-retry").await;
        let scope = &harness.scope;
        let first = create_document(scope, "fixture.md", "v1").await.unwrap();
        finalize(&scope.run_id, 1).await;
        assert!(lock(&harness.session.documents).is_empty());

        harness.next_attempt();
        let stale = json!({ "files": [{ "id": first.0, "name": first.1 }] });
        assert_eq!(
            book(Some(scope), APP, "pick.file.readwrite", stale)
                .await
                .unwrap_err()
                .code,
            crate::error::E_INVALID_STATE,
            "the first try's document went with it"
        );
        let second = create_document(scope, "fixture.md", "v1").await.unwrap();
        assert_ne!(second.0, first.0);
        let claims = harness.session.calls_of(method::CLAIM);
        assert_eq!(claims.len(), 2, "each attempt claims its own token");
        assert_eq!(claims[1]["attempt"], 2);
        assert_eq!(
            write_document(scope, &first.0, &first.1, "v2")
                .await
                .unwrap_err()
                .code,
            crate::error::E_INVALID_STATE
        );
        write_document(scope, &second.0, &second.1, "v2")
            .await
            .unwrap();
        harness.end();
        assert!(
            harness
                .session
                .methods()
                .last()
                .is_some_and(|m| m == method::RELEASE)
        );
    });
}

#[test]
fn a_run_that_ended_admits_no_document_or_answer() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-ended").await;
        harness.live.store(false, Ordering::SeqCst);
        assert_eq!(
            create_document(&harness.scope, "a.md", "")
                .await
                .unwrap_err()
                .code,
            crate::error::E_INVALID_STATE
        );
        assert_eq!(
            book(Some(&harness.scope), APP, "pick.saveFile", json!({}))
                .await
                .unwrap_err()
                .code,
            crate::error::E_INVALID_STATE
        );
        harness.end();
    });
}

#[test]
fn dev_session_failures_take_the_codes_tests_branch_on() {
    let r = |code: &str, message: &str| {
        refusal(&LinkError {
            code: code.into(),
            message: message.into(),
        })
    };
    let none = r(code::UNAVAILABLE, "(unavailable): no operator drives macos");
    assert_eq!(none.code, crate::error::E_NOT_SUPPORTED);
    assert_eq!(none.message, "no operator drives macos");
    assert_eq!(r(NOT_SENT, "x").code, crate::error::E_NOT_SUPPORTED);
    assert_eq!(r("unsupported", "x").code, crate::error::E_NOT_SUPPORTED);
    assert_eq!(
        r(code::START_FAILED, "x").code,
        crate::error::E_INVALID_STATE
    );
    assert_eq!(
        r(code::TOKEN_STALE, "x").code,
        crate::error::E_INVALID_STATE
    );
    assert_eq!(r("request_timeout", "x").code, crate::error::E_TIMEOUT);
    assert_eq!(r("weird", "plain").message, "plain");
}

#[test]
fn grants_compare_percent_decoded() {
    assert_eq!(percent_decode("a%20b%2Fc"), "a b/c");
    assert_eq!(percent_decode("100%"), "100%");
    assert_eq!(percent_decode("%zz"), "%zz");
}

#[test]
fn a_save_of_another_drive_or_an_unprovable_document_deletes_nothing() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-unproven").await;
        let scope = Some(&harness.scope);
        // The dev session's report names a drive other than the one armed.
        *lock(&harness.session.drive) = Some(performed("req-9"));
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        app_saves("a.md", ("a.md", "content://docs/a.md"))
            .await
            .unwrap();
        *lock(&harness.session.drive) = None;
        // A verified save whose document the app cannot prove the test made.
        harness.reclaimer.uncertain.store(true, Ordering::SeqCst);
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        app_saves("b.md", ("b.md", "content://docs/b.md"))
            .await
            .unwrap();

        let end = finalize(&harness.scope.run_id, 1).await;
        assert_eq!(end.mismatched.len(), 1, "{end:?}");
        assert!(end.mismatched[0].contains("another drive"), "{end:?}");
        assert_eq!(
            *lock(&harness.reclaimer.deleted),
            [(APP.to_string(), "content://docs/b.md".to_string())],
            "only the verified save is offered for deletion"
        );
        assert_eq!(end.cleanup.len(), 1, "{end:?}");
        assert!(end.cleanup[0].contains("left in place"), "{end:?}");
        harness.end();
    });
}

#[test]
fn an_arm_whose_answer_never_came_is_cancelled_or_its_token_goes() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-lost-arm").await;
        let scope = Some(&harness.scope);
        let lost = || LinkError {
            code: "request_timeout".into(),
            message: "the dev session did not answer within 20s".into(),
        };
        // The present may have reached the dev session: the drive it named is cancelled.
        *lock(&harness.session.present_error) = Some(lost());
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        assert!(
            app_saves("a.md", ("a.md", "content://docs/a.md"))
                .await
                .is_err()
        );
        let present = harness.session.calls_of(method::PRESENT)[0].clone();
        let cancels = harness.session.calls_of(method::CANCEL);
        assert_eq!(cancels.len(), 1);
        assert_eq!(cancels[0]["requestId"], present["requestId"]);
        assert!(
            !harness
                .session
                .methods()
                .contains(&method::RELEASE.to_string())
        );

        // The cancel is lost too: the token goes, so nothing armed under it can drive a later picker.
        *lock(&harness.session.cancel_error) = Some(lost());
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        assert!(
            app_saves("b.md", ("b.md", "content://docs/b.md"))
                .await
                .is_err()
        );
        let releases = harness.session.calls_of(method::RELEASE);
        assert_eq!(releases, [json!({ "token": "tok-1" })]);
        *lock(&harness.session.present_error) = None;
        *lock(&harness.session.cancel_error) = None;
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        assert_eq!(
            harness.session.calls_of(method::CLAIM).len(),
            2,
            "a fresh token"
        );
        app_saves("c.md", ("c.md", "content://docs/c.md"))
            .await
            .unwrap();
        assert_eq!(
            harness.session.calls_of(method::PRESENT).last().unwrap()["token"],
            "tok-2"
        );
        harness.end();
    });
}

#[test]
fn an_open_that_chose_anything_but_the_arranged_document_is_refused_and_given_back() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-refuse-open").await;
        let scope = &harness.scope;
        let (id, name) = create_document(scope, "fixture.md", "hello").await.unwrap();
        let doc = json!({ "files": [{ "id": id, "name": name }] });
        let released = Mutex::new(Vec::<String>::new());
        let opens = |grant: &'static str| {
            lingxia_platform::dialog_scope::presented_refusable(
                APP,
                "pick.file.readwrite",
                || json!({}),
                |result: &Result<(String, String), lingxia_error::Error>| match result {
                    Ok((name, grant)) => DialogOutcome::Chosen {
                        name: name.clone(),
                        grant: grant.clone(),
                    },
                    Err(error) => DialogOutcome::failed(error),
                },
                move || async move { Ok(("fixture.md".to_string(), grant.to_string())) },
                |(_, grant): (String, String)| {
                    lock(&released).push(grant);
                    async {}
                },
            )
        };

        // The runtime's own check: a grant that is not the fixture's.
        book(Some(scope), APP, "pick.file.readwrite", doc.clone())
            .await
            .unwrap();
        let refused = opens("content://elsewhere/doc-1%20fixture.md").await;
        assert!(refused.unwrap_err().message().contains("refused"));

        // The dev session's: its drive failed.
        *lock(&harness.session.drive) = Some(DriveReport {
            status: DriveStatus::Failed,
            error: Some(lingxia_control_protocol::presentation::DriveError {
                code: "fixtureMismatch".into(),
                message: "the picker chose another document".into(),
            }),
            ..performed("")
        });
        book(Some(scope), APP, "pick.file.readwrite", doc.clone())
            .await
            .unwrap();
        let refused = opens("content://fixtures/document/doc-1%20fixture.md").await;
        assert!(
            refused.unwrap_err().message().contains("fixtureMismatch"),
            "keyed on the drive's failed status and its error"
        );
        assert_eq!(
            *lock(&released),
            [
                "content://elsewhere/doc-1%20fixture.md",
                "content://fixtures/document/doc-1%20fixture.md"
            ]
        );

        // Fails closed: an outcome the dev session never took is no verification.
        *lock(&harness.session.drive) = None;
        *lock(&harness.session.complete_error) = Some(LinkError {
            code: "request_timeout".into(),
            message: "the dev session did not answer".into(),
        });
        book(Some(scope), APP, "pick.file.readwrite", doc.clone())
            .await
            .unwrap();
        assert!(
            opens("content://fixtures/document/doc-1%20fixture.md")
                .await
                .is_err()
        );
        *lock(&harness.session.complete_error) = None;

        // A shown cancel whose picker handed back a document anyway.
        book(
            Some(scope),
            APP,
            "pick.file.readwrite",
            json!({ "cancel": true }),
        )
        .await
        .unwrap();
        assert!(
            opens("content://fixtures/document/doc-1%20fixture.md")
                .await
                .is_err()
        );
        assert_eq!(
            lock(&released).len(),
            4,
            "every refused grant is given back"
        );

        // The arranged document reaches the app.
        *lock(&harness.session.drive) = None;
        book(Some(scope), APP, "pick.file.readwrite", doc)
            .await
            .unwrap();
        opens("content://fixtures/document/doc-1%20fixture.md")
            .await
            .unwrap();
        assert_eq!(lock(&released).len(), 4);
        finalize(&scope.run_id, 1).await;
        harness.end();
    });
}

#[test]
fn a_save_that_fails_verification_is_refused_and_given_back() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-refuse-save").await;
        let scope = Some(&harness.scope);
        let released = Mutex::new(Vec::<String>::new());
        let saves = |name: &'static str, grant: &'static str| {
            lingxia_platform::dialog_scope::presented_refusable(
                APP,
                "pick.saveFile",
                || json!({ "suggestedName": "draft.md" }),
                |result: &Result<(String, String), lingxia_error::Error>| match result {
                    Ok((name, grant)) => DialogOutcome::Chosen {
                        name: name.clone(),
                        grant: grant.clone(),
                    },
                    Err(error) => DialogOutcome::failed(error),
                },
                move || async move { Ok((name.to_string(), grant.to_string())) },
                |(_, grant): (String, String)| {
                    lock(&released).push(grant);
                    async {}
                },
            )
        };

        // Saved under another name than the answer's: the app never gets the handle.
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        let refused = saves("name (1).md", "content://docs/name%20(1).md").await;
        assert!(refused.unwrap_err().message().contains("refused"));
        assert_eq!(*lock(&released), ["content://docs/name%20(1).md"]);

        // The answer's own save reaches the app, and nothing is given back.
        book(scope, APP, "pick.saveFile", json!({})).await.unwrap();
        saves("draft.md", "content://docs/draft.md").await.unwrap();
        assert_eq!(lock(&released).len(), 1);
        finalize(&harness.scope.run_id, 1).await;
        harness.end();
    });
}

#[test]
fn a_cancel_the_dev_session_has_not_finished_releases_the_token() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-canceling").await;
        *lock(&harness.session.present_error) = Some(LinkError {
            code: "request_timeout".into(),
            message: "the dev session did not answer within 20s".into(),
        });
        *lock(&harness.session.cancel_state) = Some("canceling");
        book(Some(&harness.scope), APP, "pick.saveFile", json!({}))
            .await
            .unwrap();
        assert!(
            app_saves("a.md", ("a.md", "content://docs/a.md"))
                .await
                .is_err()
        );
        assert_eq!(harness.session.calls_of(method::CANCEL).len(), 1);
        assert_eq!(
            harness.session.calls_of(method::RELEASE),
            [json!({ "token": "tok-1" })],
            "a drive still canceling is not settled"
        );
        *lock(&harness.session.present_error) = None;
        *lock(&harness.session.cancel_state) = None;
        harness.end();
    });
}

#[test]
fn a_booking_that_arrives_after_its_attempt_was_reclaimed_is_refused() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-closed").await;
        let late = Owner::attempt(APP, "run-closed", 1);
        let answer = || Booking::Booked(Default::default());
        edge::book("pick.file", late.clone(), answer()).unwrap();
        finalize("run-closed", 1).await;
        assert!(
            edge::book("pick.file", late, answer()).is_err(),
            "admission closed with the reclaim"
        );
        // A later attempt of the same app books and is answered as usual.
        edge::book("pick.file", Owner::attempt(APP, "run-closed", 2), answer()).unwrap();
        finalize("run-closed", 2).await;
        harness.end();
    });
}

#[test]
fn a_shown_booking_racing_its_finalizer_is_refused_or_reported_unused() {
    run(async {
        let _lock = LOCK.lock().await;
        let harness = Harness::prepared("run-book-race").await;
        for attempt in 1..=40u64 {
            if attempt > 1 {
                harness.next_attempt();
            }
            let scope = harness.scope.clone();
            let booked = tokio::spawn(async move {
                book(Some(&scope), APP, "pick.saveFile", json!({}))
                    .await
                    .is_ok()
            });
            let ended = tokio::spawn(async move { finalize("run-book-race", attempt).await });
            let (booked, end) = (booked.await.unwrap(), ended.await.unwrap());
            if booked {
                assert_eq!(end.unused.len(), 1, "attempt {attempt}: {end:?}");
            }
            assert!(
                !table()
                    .shown
                    .values()
                    .any(|shown| shown.run_id == "run-book-race" && shown.attempt == attempt),
                "attempt {attempt} left bookkeeping behind"
            );
        }
        harness.end();
    });
}
