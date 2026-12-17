use super::*;
use crate::commands::dev::operator::{
    Backend, Connection, DocumentRow, Handle, Placed, Preparation, Started,
};
use std::sync::atomic::AtomicUsize;

const RT: u64 = 7;
static NEXT: AtomicUsize = AtomicUsize::new(1);
const GRANT: &str = "content://downloads/document/msf:";
/// A save's grant by download id.
const OPAQUE: &str = "content://downloads/document/";

/// A phone with at most one app dialog and a Downloads folder.
#[derive(Default)]
struct Phone {
    dialog: Mutex<Option<Screen>>,
    rows: Mutex<Vec<DocumentRow>>,
    next: AtomicUsize,
    /// A dialog the app does not provably own is up.
    foreign: AtomicBool,
    /// The save button does nothing.
    stuck: AtomicBool,
    /// Each snapshot takes this long.
    slow: Mutex<Duration>,
    /// Device calls made.
    calls: AtomicUsize,
    /// Dialogs backed out of.
    backs: AtomicUsize,
}

#[derive(Clone)]
struct Screen {
    class: &'static str,
    field: String,
    chosen: Option<u64>,
    /// The open picker's place: `Recent`, the roots drawer, or `Downloads`.
    folder: &'static str,
}

impl Phone {
    fn add(&self, name: &str) -> u64 {
        let id = 100 + self.next.fetch_add(1, Ordering::SeqCst) as u64;
        self.rows.lock().unwrap().push(DocumentRow {
            id,
            name: name.into(),
            owner: None,
        });
        id
    }

    fn open(&self, class: &'static str, field: &str) {
        *self.dialog.lock().unwrap() = Some(Screen {
            class,
            field: field.into(),
            chosen: None,
            folder: "Recent",
        });
    }

    fn up(&self) -> bool {
        self.dialog.lock().unwrap().is_some()
    }

    fn names(&self) -> Vec<String> {
        self.rows
            .lock()
            .unwrap()
            .iter()
            .map(|row| row.name.clone())
            .collect()
    }
}

struct Device(Arc<Phone>);

impl Connection for Device {
    fn call(&mut self, op: &str, args: Value, _timeout: Duration) -> Result<Value, OperatorError> {
        let phone = &self.0;
        phone.calls.fetch_add(1, Ordering::SeqCst);
        if op == "dialog.snapshot" {
            std::thread::sleep(*phone.slow.lock().unwrap());
        }
        let mut dialog = phone.dialog.lock().unwrap();
        if phone.foreign.load(Ordering::SeqCst) && op != "dialog.back" {
            return Err(OperatorError::new(
                code::DIALOG_NOT_OWNED,
                "launched by uid 2000",
            ));
        }
        match op {
            "dialog.snapshot" => {
                let screen = dialog
                    .as_ref()
                    .ok_or_else(|| OperatorError::new("not_found", "no dialog"))?;
                let mut nodes = vec![
                    json!({ "ref": "d1", "role": "textField", "text": screen.field, "id": "android:id/title" }),
                    json!({ "ref": "d2", "role": "button", "text": "SAVE", "id": "android:id/button1" }),
                ];
                if screen.class == "openPicker" {
                    nodes = vec![
                        json!({ "ref": "o1", "role": "button", "label": "Show roots" }),
                        json!({ "ref": "o2", "role": "text", "text": screen.folder, "id": "com.google.android.documentsui:id/breadcrumb_text" }),
                    ];
                    match screen.folder {
                        "roots" => nodes.push(json!({ "ref": "o3", "role": "text", "text": "Downloads", "id": "android:id/title" })),
                        "Downloads" => nodes.extend(phone.rows.lock().unwrap().iter().map(|row| {
                            json!({ "ref": format!("t{}", row.id), "role": "text", "text": row.name, "id": "android:id/title" })
                        })),
                        // Recent shows the same titles, from anywhere.
                        _ => nodes.push(json!({ "ref": "t999", "role": "text", "text": "fixture.md", "id": "android:id/title" })),
                    }
                }
                Ok(
                    json!({ "dialog": { "class": screen.class, "record": "r1", "window": 7, "generation": 1, "snapshot": 1 }, "nodes": nodes }),
                )
            }
            "node.setText" => {
                let text = args["text"].as_str().unwrap_or_default().to_string();
                dialog.as_mut().unwrap().field = text.clone();
                Ok(json!({ "text": text }))
            }
            "node.click" => {
                let reference = args
                    .pointer("/node/ref")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if reference == "d2" {
                    if phone.stuck.load(Ordering::SeqCst) {
                        return Ok(json!({ "dialog": {} }));
                    }
                    let name = dialog.take().unwrap().field;
                    drop(dialog);
                    phone.add(&name);
                    return Ok(json!({ "dialog": null }));
                } else if reference == "o1" {
                    dialog.as_mut().unwrap().folder = "roots";
                } else if reference == "o3" {
                    dialog.as_mut().unwrap().folder = "Downloads";
                } else if let Some(id) = reference.strip_prefix('t') {
                    dialog.as_mut().unwrap().chosen = id.parse().ok();
                    *dialog = None;
                }
                if dialog.is_some() {
                    return Ok(json!({ "dialog": {} }));
                }
                Ok(json!({ "dialog": null }))
            }
            "dialog.back" => {
                phone.foreign.store(false, Ordering::SeqCst);
                let acted = dialog.take().is_some();
                if acted {
                    phone.backs.fetch_add(1, Ordering::SeqCst);
                }
                Ok(json!({ "gone": true, "acted": acted, "record": "r1" }))
            }
            _ => Ok(json!({})),
        }
    }
}

struct Quiet;

impl Handle for Quiet {
    fn exited(&self) -> Option<String> {
        None
    }
    fn stop(&self) {}
}

struct Fake(Arc<Phone>);

impl Documents for Fake {
    fn latest(&self) -> Result<u64, OperatorError> {
        Ok(self
            .0
            .rows
            .lock()
            .unwrap()
            .iter()
            .map(|row| row.id)
            .max()
            .unwrap_or(0))
    }
    fn named(&self, name: &str) -> Result<Vec<DocumentRow>, OperatorError> {
        Ok(self
            .0
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|row| row.name == name)
            .cloned()
            .collect())
    }
    fn row(&self, id: u64) -> Result<Option<DocumentRow>, OperatorError> {
        Ok(self
            .0
            .rows
            .lock()
            .unwrap()
            .iter()
            .find(|row| row.id == id)
            .cloned())
    }
    fn create(&self, name: &str, _text: &str) -> Result<DocumentRow, OperatorError> {
        let id = self.0.add(name);
        Ok(self.row(id)?.unwrap())
    }
    fn write(&self, _id: u64, _text: &str) -> Result<(), OperatorError> {
        Ok(())
    }
    fn remove(&self, id: u64) -> Result<(), OperatorError> {
        self.0.rows.lock().unwrap().retain(|row| row.id != id);
        Ok(())
    }
    fn grant(&self, id: u64) -> String {
        format!("{GRANT}{id}")
    }
    fn place(&self, grant: &str) -> Placed {
        match grant.strip_prefix(GRANT) {
            Some(id) => id.parse().map_or(Placed::Elsewhere, Placed::Row),
            None if grant.starts_with(OPAQUE) => Placed::Opaque,
            None => Placed::Elsewhere,
        }
    }
}

struct Android {
    phone: Arc<Phone>,
    documents: Fake,
}

impl Backend for Android {
    fn name(&self) -> &'static str {
        "uiautomation"
    }
    fn platform(&self) -> &'static str {
        "android"
    }
    fn device(&self) -> Option<String> {
        None
    }
    fn unavailable(&self) -> Option<String> {
        None
    }
    fn preparation(&self) -> Preparation {
        Preparation::Ready
    }
    fn documents(&self) -> Option<&dyn Documents> {
        Some(&self.documents)
    }
    fn start(&self, _secret: &[u8; 32], _deadline: Instant) -> Result<Started, OperatorError> {
        Ok(Started {
            connection: Box::new(Device(Arc::clone(&self.phone))),
            handle: Arc::new(Quiet),
        })
    }
}

fn session() -> (Arc<Presentations>, Arc<Phone>, Arc<DialogOperator>) {
    let phone = Arc::new(Phone::default());
    let backend = Android {
        phone: Arc::clone(&phone),
        documents: Fake(Arc::clone(&phone)),
    };
    let operator = Arc::new(DialogOperator::new("android", Some(Arc::new(backend))));
    operator
        .ensure("run-1", RT, Duration::from_secs(2))
        .unwrap();
    (Presentations::new(Arc::clone(&operator)), phone, operator)
}

fn claim(p: &Arc<Presentations>, attempt: u64) -> String {
    p.claim(
        RT,
        ClaimParams {
            run_id: "run-1".into(),
            attempt,
            runtime_epoch: 1,
        },
    )
    .unwrap()
    .token
}

fn present(
    p: &Arc<Presentations>,
    token: &str,
    answer: WireShown,
    suggested: &str,
) -> Result<String, WireError> {
    p.present(
        RT,
        PresentParams {
            token: token.into(),
            request_id: format!("req-{}", NEXT.fetch_add(1, Ordering::SeqCst)),
            appid: "app".into(),
            kind: if matches!(answer, WireShown::Open { .. }) {
                "pick.file.readwrite"
            } else {
                "pick.saveFile"
            }
            .into(),
            answer,
            request: json!({ "suggestedName": suggested }),
        },
    )
    .map(|armed| armed.request_id)
}

fn complete(
    p: &Arc<Presentations>,
    token: &str,
    request: &str,
    outcome: WireOutcome,
) -> Result<DriveReport, WireError> {
    p.complete(
        RT,
        CompleteParams {
            token: token.into(),
            request_id: request.into(),
            outcome,
        },
    )
    .map(|done| done.drive)
}

fn wait_closed(phone: &Phone) {
    let until = Instant::now() + Duration::from_secs(5);
    while phone.up() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!phone.up(), "the drive left the dialog up");
}

#[test]
fn a_token_is_for_its_run_attempt_and_connection_only() {
    let (p, _phone, operator) = session();
    let other = p.claim(
        RT + 1,
        ClaimParams {
            run_id: "run-1".into(),
            attempt: 1,
            runtime_epoch: 1,
        },
    );
    assert_eq!(other.unwrap_err().code, code::UNAVAILABLE);
    let first = claim(&p, 1);
    assert_eq!(claim(&p, 1), first, "concurrent first uses share a token");
    // Another connection cannot use it.
    let error = p
        .settle(
            RT + 1,
            TokenParams {
                token: first.clone(),
            },
        )
        .unwrap_err();
    assert_eq!(error.code, code::TOKEN_STALE);
    // The next attempt supersedes it.
    let second = claim(&p, 2);
    assert_ne!(second, first);
    let error = p.settle(RT, TokenParams { token: first }).unwrap_err();
    assert_eq!(error.code, code::TOKEN_SUPERSEDED);
    // The run losing its hold ends the token.
    operator.release_run("run-1", None);
    assert_eq!(
        p.settle(RT, TokenParams { token: second })
            .unwrap_err()
            .code,
        code::TOKEN_STALE
    );
}

#[test]
fn a_suggested_save_is_driven_and_verified_on_the_saved_name() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    let request = present(&p, &token, WireShown::Save { name: None }, "灵霞.md").unwrap();
    phone.open("savePicker", "灵霞.md");
    wait_closed(&phone);
    let id = Fake(Arc::clone(&phone)).named("灵霞.md").unwrap()[0].id;
    let drive = complete(
        &p,
        &token,
        &request,
        WireOutcome::Ok {
            name: "灵霞.md".into(),
            grant: format!("{GRANT}{id}"),
        },
    )
    .unwrap();
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
    assert_eq!(drive.step, "confirm");
    let settled = p.settle(RT, TokenParams { token }).unwrap();
    assert!(!settled.dismissed);
    assert!(settled.failures.is_empty(), "{:?}", settled.failures);
}

#[test]
fn a_named_save_types_the_name_and_a_wrong_outcome_fails_verification() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    let request = present(
        &p,
        &token,
        WireShown::Save {
            name: Some("b.md".into()),
        },
        "a.md",
    )
    .unwrap();
    phone.open("savePicker", "a.md");
    wait_closed(&phone);
    assert_eq!(phone.names(), ["b.md"]);
    let drive = complete(
        &p,
        &token,
        &request,
        WireOutcome::Ok {
            name: "a.md".into(),
            grant: format!("{GRANT}1"),
        },
    )
    .unwrap();
    assert_eq!(drive.status, DriveStatus::Failed);
    assert_eq!(drive.step, "verify");
}

#[test]
fn present_refuses_while_a_dialog_is_already_up() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    phone.open("savePicker", "x.md");
    let error = present(&p, &token, WireShown::Save { name: None }, "x.md").unwrap_err();
    assert_eq!(error.code, code::DIALOG_PRESENT);
    phone.foreign.store(true, Ordering::SeqCst);
    *phone.dialog.lock().unwrap() = None;
    let error = present(&p, &token, WireShown::Cancel(true), "x.md").unwrap_err();
    assert_eq!(error.code, code::DIALOG_PRESENT);
}

fn status(p: &Presentations, token: &str, request: &str) -> Option<DriveStatus> {
    Presentations::drive_mut(&mut p.lock(), token, request).and_then(|drive| drive.status)
}

fn wait_status(p: &Presentations, token: &str, request: &str) -> DriveStatus {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = status(p, token, request) {
            return status;
        }
        assert!(Instant::now() < until, "the drive never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn ok(name: &str, id: u64) -> WireOutcome {
    WireOutcome::Ok {
        name: name.into(),
        grant: format!("{GRANT}{id}"),
    }
}

#[test]
fn a_save_whose_outcome_never_arrives_is_reported_and_nothing_is_removed() {
    let (p, phone, _) = session();
    phone.add("keep.md");
    let token = claim(&p, 1);
    let request = present(&p, &token, WireShown::Save { name: None }, "keep.md").unwrap();
    phone.open("savePicker", "keep.md");
    wait_closed(&phone);
    assert_eq!(wait_status(&p, &token, &request), DriveStatus::Performed);
    let settled = p.settle(RT, TokenParams { token }).unwrap();
    assert!(
        settled
            .failures
            .iter()
            .any(|why| why.contains("was not removed")),
        "{:?}",
        settled.failures
    );
    // A name and a baseline prove nothing: both rows stay.
    assert_eq!(phone.names(), ["keep.md", "keep.md"]);
}

#[test]
fn a_late_save_is_removed_only_with_the_drives_own_record() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    let request = present(&p, &token, WireShown::Save { name: None }, "late.md").unwrap();
    phone.open("savePicker", "late.md");
    wait_closed(&phone);
    assert_eq!(wait_status(&p, &token, &request), DriveStatus::Performed);
    let saved = phone.rows.lock().unwrap()[0].id;
    p.release(
        RT,
        TokenParams {
            token: token.clone(),
        },
    )
    .unwrap();
    assert_eq!(
        phone.names(),
        ["late.md"],
        "release removes nothing it cannot prove"
    );
    // A grant naming another file is never removed.
    let other = phone.add("other.md");
    let error = complete(&p, &token, &request, ok("late.md", other)).unwrap_err();
    assert_eq!(error.code, code::CLEANUP_FAILED);
    // A grant naming no Downloads document is left too.
    let error = complete(
        &p,
        &token,
        &request,
        WireOutcome::Ok {
            name: "late.md".into(),
            grant: "content://elsewhere/1".into(),
        },
    )
    .unwrap_err();
    assert_eq!(error.code, code::CLEANUP_FAILED);
    // The drive's record and the app's grant together: that one goes.
    let error = complete(&p, &token, &request, ok("late.md", saved)).unwrap_err();
    assert_eq!(error.code, code::TOKEN_STALE);
    assert!(error.message.contains("removed it"), "{}", error.message);
    assert_eq!(phone.names(), ["other.md"]);
}

#[test]
fn a_press_that_did_not_take_is_no_record_of_a_save() {
    let (p, phone, _) = session();
    phone.stuck.store(true, Ordering::SeqCst);
    let token = claim(&p, 1);
    let request = present(&p, &token, WireShown::Save { name: None }, "s.md").unwrap();
    phone.open("savePicker", "s.md");
    assert_eq!(wait_status(&p, &token, &request), DriveStatus::Failed);
    {
        let mut book = p.lock();
        let drive = Presentations::drive_mut(&mut book, &token, &request).unwrap();
        assert!(drive.pressed && drive.confirmed.is_none());
    }
    p.release(
        RT,
        TokenParams {
            token: token.clone(),
        },
    )
    .unwrap();
    let id = phone.add("s.md");
    let error = complete(&p, &token, &request, ok("s.md", id)).unwrap_err();
    assert_eq!(error.code, code::CLEANUP_FAILED);
    assert_eq!(phone.names(), ["s.md"]);
}

#[test]
fn a_save_grant_the_operator_cannot_place_fails_verification() {
    let (p, phone, _) = session();
    phone.add("old.md");
    let token = claim(&p, 1);
    let request = present(&p, &token, WireShown::Save { name: None }, "v.md").unwrap();
    phone.open("savePicker", "v.md");
    wait_closed(&phone);
    for grant in [
        "content://elsewhere/document/7".to_string(),
        format!("{GRANT}100"),
    ] {
        let drive = complete(
            &p,
            &token,
            &request,
            WireOutcome::Ok {
                name: "v.md".into(),
                grant,
            },
        )
        .unwrap();
        assert_eq!(drive.status, DriveStatus::Failed);
        assert_eq!(drive.error.unwrap().code, OUTCOME_MISMATCH);
    }
}

#[test]
fn an_open_goes_to_downloads_and_takes_exactly_the_fixture() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    let created = p
        .document_create(
            RT,
            DocumentCreateParams {
                token: token.clone(),
                name: "fixture.md".into(),
                text: "# x".into(),
            },
        )
        .unwrap();
    let row = phone.rows.lock().unwrap()[0].id;
    assert_eq!(created.grant, format!("{GRANT}{row}"));
    phone.add("decoy.md");
    let error = present(
        &p,
        &token,
        WireShown::Open {
            document: "doc-999".into(),
        },
        "",
    )
    .unwrap_err();
    assert_eq!(error.code, "usage");
    // Recent lists a `fixture.md` from elsewhere first; the drive opens Downloads.
    let request = present(
        &p,
        &token,
        WireShown::Open {
            document: created.id.clone(),
        },
        "",
    )
    .unwrap();
    phone.open("openPicker", "");
    wait_closed(&phone);
    assert_eq!(wait_status(&p, &token, &request), DriveStatus::Performed);
    let drive = complete(
        &p,
        &token,
        &request,
        WireOutcome::Ok {
            name: "fixture.md".into(),
            grant: created.grant.replace(':', "%3A"),
        },
    )
    .unwrap();
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
    // A grant that is not the fixture's is reported for the runtime to withhold.
    let again = present(
        &p,
        &token,
        WireShown::Open {
            document: created.id.clone(),
        },
        "",
    )
    .unwrap();
    phone.open("openPicker", "");
    wait_closed(&phone);
    let drive = complete(&p, &token, &again, ok("fixture.md", row + 50)).unwrap();
    assert_eq!(drive.error.unwrap().code, OUTCOME_MISMATCH);
    // A second document of the fixture's name: the drive picks neither.
    phone.add("fixture.md");
    let twin = present(
        &p,
        &token,
        WireShown::Open {
            document: created.id.clone(),
        },
        "",
    )
    .unwrap();
    phone.open("openPicker", "");
    assert_eq!(wait_status(&p, &token, &twin), DriveStatus::Failed);
    assert!(!phone.up(), "a failed drive backs out");
    p.document_remove(
        RT,
        DocumentRemoveParams {
            token: token.clone(),
            id: created.id,
        },
    )
    .unwrap();
    assert!(!phone.rows.lock().unwrap().iter().any(|r| r.id == row));
    // Release removes fixtures left behind.
    let left = p
        .document_create(
            RT,
            DocumentCreateParams {
                token: token.clone(),
                name: "left.md".into(),
                text: String::new(),
            },
        )
        .unwrap();
    assert!(
        p.document_create(
            RT,
            DocumentCreateParams {
                token: token.clone(),
                name: "../x".into(),
                text: String::new()
            }
        )
        .is_err()
    );
    p.release(RT, TokenParams { token }).unwrap();
    let until = Instant::now() + Duration::from_secs(2);
    while phone.names().contains(&left.name) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!phone.names().contains(&left.name));
}

#[test]
fn a_cancel_that_outlasts_its_wait_is_unsettled_and_the_drive_acts_no_more() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    let request = present(&p, &token, WireShown::Save { name: None }, "u.md").unwrap();
    // The drive is inside a snapshot that takes longer than cancel waits.
    *phone.slow.lock().unwrap() = Duration::from_millis(3500);
    std::thread::sleep(Duration::from_millis(100));
    let state = p
        .cancel(
            RT,
            CancelParams {
                token: token.clone(),
                request_id: request.clone(),
                reason: "attemptEnded".into(),
            },
        )
        .unwrap();
    assert_eq!(state["state"], UNSETTLED);
    *phone.slow.lock().unwrap() = Duration::ZERO;
    assert_eq!(wait_status(&p, &token, &request), DriveStatus::Canceled);
    let calls = phone.calls.load(Ordering::SeqCst);
    phone.open("savePicker", "u.md");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(
        phone.calls.load(Ordering::SeqCst),
        calls,
        "a canceled drive touched the phone"
    );
    assert!(phone.up() && phone.names().is_empty());
}

#[test]
fn two_presents_at_once_arm_one_drive() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    *phone.slow.lock().unwrap() = Duration::from_millis(300);
    let racers: Vec<_> = (0..2)
        .map(|_| {
            let (p, token) = (Arc::clone(&p), token.clone());
            std::thread::spawn(move || present(&p, &token, WireShown::Cancel(true), ""))
        })
        .collect();
    let results: Vec<_> = racers
        .into_iter()
        .map(|racer| racer.join().unwrap())
        .collect();
    assert_eq!(
        results.iter().filter(|result| result.is_ok()).count(),
        1,
        "{results:?}"
    );
    let refused = results
        .iter()
        .find_map(|result| result.as_ref().err())
        .unwrap();
    assert_eq!(refused.code, code::DIALOG_PRESENT);
    // The token ending while a present arms leaves nothing armed.
    let armed = results
        .iter()
        .find_map(|result| result.as_ref().ok())
        .unwrap();
    let second = claim(&p, 2);
    assert_eq!(wait_status(&p, &token, armed), DriveStatus::Canceled);
    *phone.slow.lock().unwrap() = Duration::from_millis(400);
    let arming = {
        let (p, second) = (Arc::clone(&p), second.clone());
        std::thread::spawn(move || present(&p, &second, WireShown::Cancel(true), ""))
    };
    std::thread::sleep(Duration::from_millis(100));
    p.end_run("run-1");
    assert_eq!(arming.join().unwrap().unwrap_err().code, code::TOKEN_STALE);
    assert!(p.lock().tokens[&second].drives.is_empty());
}

#[test]
fn a_cancel_stops_the_drive_and_settle_leaves_no_dialog() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    phone.stuck.store(true, Ordering::SeqCst);
    let request = present(&p, &token, WireShown::Save { name: None }, "s.md").unwrap();
    phone.open("savePicker", "s.md");
    let state = p
        .cancel(
            RT,
            CancelParams {
                token: token.clone(),
                request_id: request.clone(),
                reason: "attemptEnded".into(),
            },
        )
        .unwrap();
    assert!(
        matches!(state["state"].as_str(), Some("canceled" | "failed")),
        "{state}"
    );
    // Settle, not the canceled drive, backs out of the dialog.
    let settled = p.settle(RT, TokenParams { token }).unwrap();
    assert_ne!(settled.drives[0].status, DriveStatus::Performed);
    assert!(settled.dismissed);
    assert!(!phone.up());
}

#[test]
fn a_cancel_that_overtakes_its_present_refuses_the_present() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    let state = p
        .cancel(
            RT,
            CancelParams {
                token: token.clone(),
                request_id: "req-early".into(),
                reason: "armFailed".into(),
            },
        )
        .unwrap();
    assert_eq!(state["state"], "canceled");
    let late = p.present(
        RT,
        PresentParams {
            token: token.clone(),
            request_id: "req-early".into(),
            appid: "app".into(),
            kind: "pick.saveFile".into(),
            answer: WireShown::Save { name: None },
            request: json!({ "suggestedName": "x.md" }),
        },
    );
    assert_eq!(late.unwrap_err().code, "canceled");
    // Nothing was armed: a dialog that comes up now is left alone.
    phone.open("savePicker", "x.md");
    std::thread::sleep(Duration::from_millis(300));
    assert!(phone.up() && phone.names().is_empty());
    // The echo names the runtime's id.
    *phone.dialog.lock().unwrap() = None;
    let armed = p
        .present(
            RT,
            PresentParams {
                token,
                request_id: "req-own".into(),
                appid: "app".into(),
                kind: "pick.saveFile".into(),
                answer: WireShown::Cancel(true),
                request: json!({}),
            },
        )
        .unwrap();
    assert_eq!(armed.request_id, "req-own");
}

/// Android hands a save back by download id, which the shell cannot map to a row.
#[test]
fn a_save_by_download_id_verifies_but_is_never_removed_late() {
    let (p, phone, _) = session();
    let token = claim(&p, 1);
    let request = present(&p, &token, WireShown::Save { name: None }, "d.md").unwrap();
    phone.open("savePicker", "d.md");
    wait_closed(&phone);
    let by_download = WireOutcome::Ok {
        name: "d.md".into(),
        grant: format!("{OPAQUE}51"),
    };
    let drive = complete(&p, &token, &request, by_download.clone()).unwrap();
    assert_eq!(drive.status, DriveStatus::Performed, "{drive:?}");
    p.release(
        RT,
        TokenParams {
            token: token.clone(),
        },
    )
    .unwrap();
    let error = complete(&p, &token, &request, by_download).unwrap_err();
    assert_eq!(error.code, code::CLEANUP_FAILED);
    assert_eq!(phone.names(), ["d.md"]);
}

/// A release sent on and then delayed: by the time it acts, the next attempt
/// has claimed and its dialog is up. The old release leaves that dialog alone.
#[test]
fn a_late_release_never_dismisses_its_successors_dialog() {
    let (p, phone, operator) = session();
    let old = claim(&p, 1);
    let new = claim(&p, 2);
    let request = present(&p, &new, WireShown::Save { name: None }, "b.md").unwrap();
    // Hold the phone so the old release and the new drive both queue for it.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let holder = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || {
            operator
                .run_act("run-1", RT, Duration::from_secs(2), |_| {
                    held_tx.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(400));
                    Ok(())
                })
                .unwrap();
        })
    };
    held_rx.recv().unwrap();
    phone.open("savePicker", "b.md");
    // The old token is superseded already; an old release of a fresh attempt
    // behaves the same once it is ended before it acts.
    let releasing = {
        let (p, old) = (Arc::clone(&p), old.clone());
        std::thread::spawn(move || p.release(RT, TokenParams { token: old }))
    };
    holder.join().unwrap();
    let released = releasing.join().unwrap().unwrap();
    assert!(!released.dismissed);
    assert_eq!(wait_status(&p, &new, &request), DriveStatus::Performed);
    assert_eq!(phone.backs.load(Ordering::SeqCst), 0);
    assert_eq!(phone.names(), ["b.md"]);

    // The fence itself: a released token whose run has a successor never backs out.
    let third = claim(&p, 3);
    phone.open("savePicker", "c.md");
    {
        let mut book = p.lock();
        book.tokens.get_mut(&third).unwrap().ended = Some(Ended::Released);
    }
    let fourth = claim(&p, 4);
    assert!(!p.dismiss_for(&third, "run-1", RT).unwrap());
    assert!(phone.up());
    assert!(p.dismiss_for(&fourth, "run-1", RT).unwrap());
}
