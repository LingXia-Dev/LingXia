use super::drive::{self, Back, Primitives};
use super::frame::{self, Client, HEADER, constant_time_eq, hmac, read_frame, write_frame};
use super::*;
use std::collections::VecDeque;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

// ---- the lifecycle, over a scripted backend ----

/// Waits on `release`, after telling `entered`.
struct Gate {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
}

fn gate() -> (Gate, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (entered, entered_rx) = mpsc::channel();
    let (release_tx, release) = mpsc::channel();
    (Gate { entered, release }, entered_rx, release_tx)
}

#[derive(Default)]
struct Script {
    /// Results of successive starts; empty means start succeeds.
    starts: Mutex<VecDeque<Result<(), OperatorError>>>,
    /// Held while the next start is in progress, when set.
    start_gate: Mutex<Option<Gate>>,
    /// Held while the next call is in progress, when set; a stop ends it.
    call_gate: Mutex<Option<Gate>>,
    preparation: Mutex<Option<Preparation>>,
    started: AtomicUsize,
    stopped: AtomicUsize,
    /// Ends the current start as if its process died.
    died: AtomicBool,
    /// Ops with the device ref they named, in order.
    calls: Mutex<Vec<String>>,
    in_call: AtomicUsize,
    most_in_call: AtomicUsize,
    lose_next: AtomicBool,
    /// The deadline the last start was given.
    deadline: Mutex<Option<Instant>>,
    /// The operator's answer to a `document.*` op.
    document: Mutex<Option<Result<Value, OperatorError>>>,
}

struct Fake(Arc<Script>);

struct FakeHandle {
    script: Arc<Script>,
    stopped: AtomicBool,
}

impl Handle for FakeHandle {
    fn exited(&self) -> Option<String> {
        self.script
            .died
            .load(Ordering::SeqCst)
            .then(|| "killed".to_string())
    }
    fn stop(&self) {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            self.script.stopped.fetch_add(1, Ordering::SeqCst);
        }
    }
}

struct FakeConnection {
    script: Arc<Script>,
    handle: Arc<FakeHandle>,
}

impl Connection for FakeConnection {
    fn call(&mut self, op: &str, args: Value, _timeout: Duration) -> Result<Value, OperatorError> {
        let script = &self.script;
        let now = script.in_call.fetch_add(1, Ordering::SeqCst) + 1;
        script.most_in_call.fetch_max(now, Ordering::SeqCst);
        let result = (|| {
            if let Some(gate) = script.call_gate.lock().unwrap().take() {
                gate.entered.send(()).unwrap();
                // A stopped handle shuts the socket under the call.
                while gate.release.try_recv().is_err() {
                    if self.handle.stopped.load(Ordering::SeqCst) {
                        return Err(OperatorError::new(frame::LOST, "the socket closed"));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            if self.handle.stopped.load(Ordering::SeqCst)
                || script.lose_next.swap(false, Ordering::SeqCst)
            {
                return Err(OperatorError::new(frame::LOST, "the socket closed"));
            }
            let reference = args
                .pointer("/node/ref")
                .and_then(Value::as_str)
                .unwrap_or("-");
            script
                .calls
                .lock()
                .unwrap()
                .push(format!("{op} {reference}"));
            if op.starts_with("document.") {
                return script
                    .document
                    .lock()
                    .unwrap()
                    .clone()
                    .unwrap_or_else(|| Ok(json!({})));
            }
            Ok(match op {
                "dialog.snapshot" => json!({
                    "dialog": { "class": "savePicker", "package": "p", "generation": 1, "snapshot": 1, "record": "r1", "window": 7 },
                    "nodes": [
                        { "ref": "d1", "role": "button", "children": [ { "ref": "d2", "role": "text" } ] },
                    ],
                }),
                "node.click" => json!({ "dialog": null }),
                "dialog.back" => json!({ "gone": true, "acted": true, "record": "r1" }),
                _ => json!({}),
            })
        })();
        script.in_call.fetch_sub(1, Ordering::SeqCst);
        result
    }
}

impl Backend for Fake {
    fn name(&self) -> &'static str {
        "uiautomation"
    }
    fn platform(&self) -> &'static str {
        "android"
    }
    fn device(&self) -> Option<String> {
        Some("SERIAL".to_string())
    }
    fn unavailable(&self) -> Option<String> {
        None
    }
    fn preparation(&self) -> Preparation {
        self.0
            .preparation
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(Preparation::Ready)
    }
    fn start(&self, secret: &[u8; 32], deadline: Instant) -> Result<Started, OperatorError> {
        assert_ne!(secret, &[0u8; 32]);
        *self.0.deadline.lock().unwrap() = Some(deadline);
        self.0.started.fetch_add(1, Ordering::SeqCst);
        if let Some(gate) = self.0.start_gate.lock().unwrap().take() {
            gate.entered.send(()).unwrap();
            gate.release.recv().unwrap();
        }
        if let Some(Err(error)) = self.0.starts.lock().unwrap().pop_front() {
            return Err(error);
        }
        self.0.died.store(false, Ordering::SeqCst);
        let handle = Arc::new(FakeHandle {
            script: Arc::clone(&self.0),
            stopped: AtomicBool::new(false),
        });
        Ok(Started {
            connection: Box::new(FakeConnection {
                script: Arc::clone(&self.0),
                handle: Arc::clone(&handle),
            }),
            handle,
        })
    }
}

fn operator() -> (Arc<DialogOperator>, Arc<Script>) {
    let script = Arc::new(Script::default());
    let backend: Arc<dyn Backend> = Arc::new(Fake(Arc::clone(&script)));
    (
        Arc::new(DialogOperator::new("android", Some(backend))),
        script,
    )
}

fn started(script: &Script) -> usize {
    script.started.load(Ordering::SeqCst)
}

fn stopped(script: &Script) -> usize {
    script.stopped.load(Ordering::SeqCst)
}

const RUNTIME: u64 = 1;

fn ensure(operator: &Arc<DialogOperator>, run: &str) -> Result<OperatorDoctor, OperatorError> {
    operator.ensure(run, RUNTIME, Duration::from_secs(5))
}

#[test]
fn doctor_never_starts_the_operator() {
    let (operator, script) = operator();
    let doctor = operator.doctor();
    assert_eq!(doctor.state, OperatorState::Stopped);
    assert_eq!(doctor.holder, None);
    assert_eq!(started(&script), 0);
    *script.preparation.lock().unwrap() = Some(Preparation::Building);
    assert_eq!(operator.doctor().state, OperatorState::Building);
    assert_eq!(started(&script), 0);
}

#[test]
fn a_session_without_a_backend_is_unavailable() {
    let operator = Arc::new(DialogOperator::new("this platform", None));
    assert_eq!(operator.doctor().state, OperatorState::Unavailable);
    let error = operator.snapshot().unwrap_err();
    assert_eq!(error.code, code::UNAVAILABLE);
    assert!(error.to_string().starts_with("(unavailable): "));
}

#[test]
fn a_failed_start_is_reported_and_the_next_use_starts_again() {
    let (operator, script) = operator();
    script
        .starts
        .lock()
        .unwrap()
        .push_back(Err(OperatorError::new(
            code::START_FAILED,
            "adb shell exited",
        )));
    assert_eq!(operator.snapshot().unwrap_err().code, code::START_FAILED);
    let doctor = operator.doctor();
    assert_eq!(doctor.state, OperatorState::Failed);
    assert_eq!(doctor.detail.as_deref(), Some("adb shell exited"));
    operator.snapshot().unwrap();
    assert_eq!(started(&script), 2);
    assert_eq!(operator.doctor().state, OperatorState::Ready);
}

#[test]
fn a_stop_during_a_start_wins_over_the_start() {
    let (operator, script) = operator();
    let (gate, entered, release) = gate();
    *script.start_gate.lock().unwrap() = Some(gate);
    let worker = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || ensure(&operator, "run-1"))
    };
    entered.recv().unwrap();
    assert_eq!(operator.doctor().state, OperatorState::Starting);
    operator.stop();
    release.send(()).unwrap();
    // What the stopped start produced is stopped, and nothing starts again.
    let error = worker.join().unwrap().unwrap_err();
    assert_eq!(error.code, code::UNAVAILABLE);
    assert_eq!(started(&script), 1);
    assert_eq!(stopped(&script), 1);
    assert_eq!(operator.doctor().state, OperatorState::Stopped);
    assert_eq!(operator.snapshot().unwrap_err().code, code::UNAVAILABLE);
    assert_eq!(started(&script), 1);
}

#[test]
fn a_terminal_during_the_start_ends_the_reservation_and_what_started() {
    let (operator, script) = operator();
    let (gate, entered, release) = gate();
    *script.start_gate.lock().unwrap() = Some(gate);
    let worker = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || ensure(&operator, "run-1"))
    };
    entered.recv().unwrap();
    // Reserved before the start finished.
    assert_eq!(operator.run_holds().as_deref(), Some("run-1"));
    operator.release_run("run-1", None);
    release.send(()).unwrap();
    assert_eq!(worker.join().unwrap().unwrap_err().code, code::TOKEN_STALE);
    assert_eq!(operator.run_holds(), None);
    assert_eq!(stopped(&script), 1);
    assert_eq!(operator.doctor().state, OperatorState::Stopped);
    // lxdev may use it again.
    operator.snapshot().unwrap();
}

#[test]
fn competing_ensures_get_busy_while_the_first_still_starts() {
    let (operator, script) = operator();
    let (gate, entered, release) = gate();
    *script.start_gate.lock().unwrap() = Some(gate);
    let first = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || ensure(&operator, "run-1"))
    };
    entered.recv().unwrap();
    let started_at = Instant::now();
    let error = ensure(&operator, "run-2").unwrap_err();
    assert_eq!(error.code, code::BUSY);
    assert!(started_at.elapsed() < Duration::from_secs(1));
    // The same run from another runtime is another holder.
    assert_eq!(
        operator
            .ensure("run-1", RUNTIME + 1, Duration::from_secs(1))
            .unwrap_err()
            .code,
        code::BUSY
    );
    release.send(()).unwrap();
    assert_eq!(
        first.join().unwrap().unwrap().holder.as_deref(),
        Some("run:run-1")
    );
    assert_eq!(started(&script), 1);
    // The runtime going away ends its runs' holds.
    operator.release_runtime(RUNTIME + 1);
    assert_eq!(operator.run_holds().as_deref(), Some("run-1"));
    operator.release_runtime(RUNTIME);
    assert_eq!(operator.run_holds(), None);
    assert_eq!(operator.doctor().state, OperatorState::Stopped);
}

#[test]
fn a_run_holds_the_operator_until_its_end_and_lxdev_is_refused_meanwhile() {
    let (operator, script) = operator();
    let doctor = ensure(&operator, "run-7").unwrap();
    assert_eq!(doctor.state, OperatorState::Ready);
    assert_eq!(doctor.holder.as_deref(), Some("run:run-7"));

    for error in [
        operator.snapshot().unwrap_err(),
        operator.click("e1").unwrap_err(),
        operator.fill("e1", "x").unwrap_err(),
        operator.dismiss().unwrap_err(),
    ] {
        assert_eq!(error.code, code::RESERVED);
        assert_eq!(error.slug(), "permission");
    }
    assert!(script.calls.lock().unwrap().is_empty());
    assert_eq!(ensure(&operator, "run-8").unwrap_err().code, code::BUSY);

    // A terminal for another run leaves the hold.
    operator.release_run("run-8", None);
    assert_eq!(operator.run_holds().as_deref(), Some("run-7"));
    operator.release_run("run-7", None);
    assert_eq!(stopped(&script), 1);
    assert_eq!(operator.doctor().holder, None);
    operator.snapshot().unwrap();
}

#[test]
fn an_ensure_waits_for_the_lxdev_verb_in_flight_then_takes_over() {
    let (operator, script) = operator();
    let (gate, entered, release) = gate();
    *script.call_gate.lock().unwrap() = Some(gate);
    let verb = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || operator.snapshot())
    };
    entered.recv().unwrap();
    let run = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || ensure(&operator, "run-1"))
    };
    std::thread::sleep(Duration::from_millis(100));
    // Reserved at once: a new lxdev verb is refused while the old one finishes.
    assert_eq!(operator.snapshot().unwrap_err().code, code::RESERVED);
    release.send(()).unwrap();
    verb.join().unwrap().unwrap();
    assert_eq!(
        run.join().unwrap().unwrap().holder.as_deref(),
        Some("run:run-1")
    );
    assert_eq!(started(&script), 1);
}

#[test]
fn lxdev_verbs_never_overlap_on_the_connection() {
    let (operator, script) = operator();
    let (gate, entered, release) = gate();
    *script.call_gate.lock().unwrap() = Some(gate);
    let first = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || operator.snapshot())
    };
    entered.recv().unwrap();
    let others: Vec<_> = (0..3)
        .map(|_| {
            let operator = Arc::clone(&operator);
            std::thread::spawn(move || operator.snapshot())
        })
        .collect();
    std::thread::sleep(Duration::from_millis(100));
    // Queued behind the first, not on the wire.
    assert!(script.calls.lock().unwrap().is_empty());
    release.send(()).unwrap();
    first.join().unwrap().unwrap();
    for other in others {
        other.join().unwrap().unwrap();
    }
    assert_eq!(script.most_in_call.load(Ordering::SeqCst), 1);
    assert_eq!(script.calls.lock().unwrap().len(), 4);
}

#[test]
fn a_stop_ends_a_blocked_verb_without_waiting_for_it() {
    let (operator, script) = operator();
    let (gate, entered, _release) = gate();
    *script.call_gate.lock().unwrap() = Some(gate);
    let verb = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || operator.snapshot())
    };
    entered.recv().unwrap();
    let stopping = Instant::now();
    operator.stop();
    assert!(stopping.elapsed() < Duration::from_millis(500));
    let error = verb.join().unwrap().unwrap_err();
    assert_eq!(error.code, code::UNAVAILABLE, "{error}");
    assert_eq!(stopped(&script), 1);
    assert_eq!(started(&script), 1);
}

#[test]
fn a_run_takes_the_operator_from_lxdev_without_a_restart() {
    let (operator, script) = operator();
    operator.snapshot().unwrap();
    assert_eq!(operator.doctor().holder.as_deref(), Some("lxdev"));
    ensure(&operator, "run-1").unwrap();
    assert_eq!(started(&script), 1);
    assert_eq!(operator.doctor().holder.as_deref(), Some("run:run-1"));
}

#[test]
fn lxdev_lets_go_after_its_idle_time_but_not_a_run() {
    let script = Arc::new(Script::default());
    let backend: Arc<dyn Backend> = Arc::new(Fake(Arc::clone(&script)));
    let operator = Arc::new(
        DialogOperator::new("android", Some(backend)).with_idle_release(Duration::from_millis(80)),
    );
    operator.snapshot().unwrap();
    std::thread::sleep(Duration::from_millis(40));
    operator.snapshot().unwrap();
    std::thread::sleep(Duration::from_millis(50));
    // Each verb restarts the idle time.
    assert_eq!(operator.doctor().state, OperatorState::Ready);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(operator.doctor().state, OperatorState::Stopped);
    assert_eq!(stopped(&script), 1);

    ensure(&operator, "run-1").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(operator.doctor().state, OperatorState::Ready);
}

#[test]
fn a_document_op_outside_a_run_idles_out_but_never_ends_a_run() {
    let script = Arc::new(Script::default());
    *script.document.lock().unwrap() = Some(Ok(json!({ "rows": [] })));
    let backend: Arc<dyn Backend> = Arc::new(Fake(Arc::clone(&script)));
    let operator = Arc::new(
        DialogOperator::new("android", Some(backend)).with_idle_release(Duration::from_millis(80)),
    );
    // A fixture's cleanup after the run ended starts the operator; it lets go when idle.
    operator
        .document_call("document.remove", json!({ "id": 1 }))
        .unwrap();
    assert_eq!(operator.doctor().state, OperatorState::Ready);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(operator.doctor().state, OperatorState::Stopped);
    assert_eq!(stopped(&script), 1);

    ensure(&operator, "run-1").unwrap();
    operator
        .document_call("document.rows", json!({ "newest": true }))
        .unwrap();
    assert_eq!(operator.doctor().holder.as_deref(), Some("run:run-1"));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(operator.doctor().state, OperatorState::Ready);
}

#[test]
fn a_busy_phone_is_busy_and_retried_on_the_next_use() {
    let (operator, script) = operator();
    script
        .starts
        .lock()
        .unwrap()
        .push_back(Err(OperatorError::new(code::BUSY, "uiautomator runs")));
    assert_eq!(ensure(&operator, "run-1").unwrap_err().code, code::BUSY);
    assert_eq!(operator.doctor().state, OperatorState::Busy);
    assert_eq!(operator.run_holds(), None);
    ensure(&operator, "run-1").unwrap();
    assert_eq!(started(&script), 2);
}

#[test]
fn a_building_artifact_is_never_waited_on_by_lxdev() {
    let (operator, script) = operator();
    *script.preparation.lock().unwrap() = Some(Preparation::Building);
    let error = operator.snapshot().unwrap_err();
    assert_eq!(error.code, code::UNAVAILABLE);
    assert!(error.message.contains("building"));
    assert_eq!(started(&script), 0);
    let error = operator
        .ensure("run-1", RUNTIME, Duration::from_millis(300))
        .unwrap_err();
    assert_eq!(error.code, "timeout");
    assert_eq!(operator.run_holds(), None);
}

#[test]
fn refs_are_numbered_for_the_session_and_an_old_one_never_resolves() {
    let (operator, script) = operator();
    assert_eq!(operator.click("e1").unwrap_err().code, "stale");
    let first = operator.snapshot().unwrap();
    // The session's binding fields never reach the client.
    assert_eq!(first["dialog"].get("record"), None);
    assert_eq!(first["dialog"].get("window"), None);
    assert_eq!(first["nodes"][0]["ref"], "e1");
    assert_eq!(first["nodes"][0]["children"][0]["ref"], "e2");

    let second = operator.snapshot().unwrap();
    assert_eq!(second["nodes"][0]["ref"], "e3");
    let error = operator.click("e1").unwrap_err();
    assert_eq!(error.code, "stale");
    assert!(
        error.message.contains("older snapshot"),
        "{}",
        error.message
    );
    assert_eq!(operator.click("e5").unwrap_err().code, "stale");
    operator.click("e4").unwrap();
    assert_eq!(
        script.calls.lock().unwrap().last().unwrap(),
        "node.click d2"
    );

    script.died.store(true, Ordering::SeqCst);
    let error = operator.click("e4").unwrap_err();
    assert_eq!(error.code, "stale");
    assert!(error.message.contains("restarted"));
    assert_eq!(started(&script), 2);

    operator.snapshot().unwrap();
    operator.dismiss().unwrap();
    assert_eq!(operator.click("e5").unwrap_err().code, "stale");
}

#[test]
fn a_lost_connection_fails_the_verb_and_the_next_one_starts_fresh() {
    let (operator, script) = operator();
    operator.snapshot().unwrap();
    script.lose_next.store(true, Ordering::SeqCst);
    let error = operator.snapshot().unwrap_err();
    assert_eq!(error.code, code::START_FAILED);
    assert_eq!(stopped(&script), 1);
    assert_eq!(operator.doctor().state, OperatorState::Failed);
    operator.snapshot().unwrap();
    assert_eq!(started(&script), 2);
}

#[test]
fn every_device_code_maps_to_an_exit_slug() {
    for (code, slug) in [
        ("not_found", "not_found"),
        ("system_dialog_not_owned", "permission"),
        ("stale", "stale"),
        ("ambiguous", "ambiguous"),
        ("unavailable", "unavailable"),
        ("uiautomation_busy", "failed"),
        ("canceled", "failed"),
    ] {
        assert_eq!(OperatorError::new(code, "m").slug(), slug, "{code}");
    }
}

#[test]
fn a_start_runs_against_its_callers_deadline() {
    let (operator, script) = operator();
    let asked = Instant::now();
    operator
        .ensure("run-1", RUNTIME, Duration::from_secs(3))
        .unwrap();
    let deadline = script.deadline.lock().unwrap().unwrap();
    assert!(deadline <= asked + Duration::from_secs(3) + Duration::from_millis(50));
    assert!(deadline > asked);
}

/// Race A: a reservation that fails hands lxdev's hold back, idle release included.
#[test]
fn a_failed_reservation_gives_lxdev_its_hold_back_and_it_still_idles_out() {
    let script = Arc::new(Script::default());
    let backend: Arc<dyn Backend> = Arc::new(Fake(Arc::clone(&script)));
    let operator = Arc::new(
        DialogOperator::new("android", Some(backend)).with_idle_release(Duration::from_millis(500)),
    );
    operator.snapshot().unwrap();
    *script.preparation.lock().unwrap() = Some(Preparation::Building);
    let error = operator
        .ensure("run-1", RUNTIME, Duration::from_millis(150))
        .unwrap_err();
    assert_eq!(error.code, "timeout");
    *script.preparation.lock().unwrap() = None;
    assert_eq!(operator.doctor().holder.as_deref(), Some("lxdev"));
    assert_eq!(operator.doctor().state, OperatorState::Ready);
    std::thread::sleep(Duration::from_millis(1000));
    // Nobody holds UiAutomation any more.
    assert_eq!(operator.doctor().state, OperatorState::Stopped);
    assert_eq!(operator.doctor().holder, None);
    assert_eq!(stopped(&script), 1);
}

/// Race B: a stale caller's release of the run leaves the replacement runtime's hold.
#[test]
fn a_stale_release_never_ends_another_runtimes_hold_of_the_run() {
    let (operator, script) = operator();
    ensure(&operator, "run-1").unwrap();
    // The connection is replaced; the new one asks for the same run.
    operator.release_runtime(RUNTIME);
    operator
        .ensure("run-1", RUNTIME + 1, Duration::from_secs(1))
        .unwrap();
    operator.release_run("run-1", Some(RUNTIME));
    assert_eq!(operator.run_holds().as_deref(), Some("run-1"));
    assert_eq!(operator.doctor().state, OperatorState::Ready);
    operator.release_run("run-1", Some(RUNTIME + 1));
    assert_eq!(operator.run_holds(), None);
    assert_eq!(started(&script), 2);
}

/// Race C: of two callers for one run, the one that gives up first takes only its own ticket.
#[test]
fn a_same_run_caller_that_times_out_leaves_the_other_callers_reservation() {
    let (operator, script) = operator();
    let (gate, entered, release) = gate();
    *script.start_gate.lock().unwrap() = Some(gate);
    let patient = {
        let operator = Arc::clone(&operator);
        std::thread::spawn(move || ensure(&operator, "run-1"))
    };
    entered.recv().unwrap();
    let error = operator
        .ensure("run-1", RUNTIME, Duration::from_millis(150))
        .unwrap_err();
    assert_eq!(error.code, "timeout");
    assert_eq!(operator.run_holds().as_deref(), Some("run-1"));
    release.send(()).unwrap();
    assert_eq!(
        patient.join().unwrap().unwrap().holder.as_deref(),
        Some("run:run-1")
    );
    assert_eq!(operator.doctor().state, OperatorState::Ready);
    assert_eq!(stopped(&script), 0);
    // A later caller of the held run is admitted at once.
    ensure(&operator, "run-1").unwrap();
    assert_eq!(started(&script), 1);
}

// ---- dismiss ----

struct Backs(VecDeque<Back>, Vec<Option<String>>);

impl Primitives for Backs {
    fn snapshot(&mut self) -> Result<Value, OperatorError> {
        unreachable!()
    }
    fn set_text(&mut self, _: &Value, _: &str, _: &str) -> Result<Value, OperatorError> {
        unreachable!()
    }
    fn click(&mut self, _: &Value, _: &str) -> Result<Value, OperatorError> {
        unreachable!()
    }
    fn back(&mut self, record: Option<&str>) -> Result<Back, OperatorError> {
        self.1.push(record.map(str::to_string));
        Ok(self.0.pop_front().expect("no more Backs scripted"))
    }
}

fn back(gone: bool, acted: bool) -> Back {
    Back {
        gone,
        acted,
        record: acted.then(|| "r1".to_string()),
    }
}

#[test]
fn dismiss_presses_back_until_the_bound_dialog_is_gone() {
    let mut none = Backs(VecDeque::from([back(false, false)]), vec![]);
    assert!(!drive::dismiss(&mut none).unwrap());

    // A drawer takes the first Back; the second is bound to the same record.
    let mut drawer = Backs(
        VecDeque::from([back(false, true), back(true, true)]),
        vec![],
    );
    assert!(drive::dismiss(&mut drawer).unwrap());
    assert_eq!(drawer.1, [None, Some("r1".to_string())]);

    // Once a Back went to a record, its vanishing is success, never a Back to what is under it.
    let mut vanished = Backs(
        VecDeque::from([back(false, true), back(true, false)]),
        vec![],
    );
    assert!(drive::dismiss(&mut vanished).unwrap());

    let mut stuck = Backs((0..4).map(|_| back(false, true)).collect(), vec![]);
    assert_eq!(drive::dismiss(&mut stuck).unwrap_err().code, "failed");
    assert_eq!(stuck.1.len(), 4);
}

// ---- the frame transport, against a stand-in device ----

const KEY: [u8; 32] = [7u8; 32];

/// The device's side, as `Channel.accept` and `Channel.seal` do it.
struct Device {
    stream: TcpStream,
    client_nonce: String,
    server_nonce: String,
    sent: u64,
}

impl Device {
    fn accept(listener: &TcpListener, build: &str) -> Self {
        let (mut stream, _) = listener.accept().unwrap();
        let (mac, body) = read_frame(&mut stream, frame::MAX_TO_DEVICE).unwrap();
        assert!(constant_time_eq(&mac, &hmac(&KEY, &[b"c2s|hello|", &body])));
        let hello: Value = serde_json::from_slice(&body).unwrap();
        let client_nonce = hello["hello"]["clientNonce"].as_str().unwrap().to_string();
        let server_nonce = "ab".repeat(16);
        let reply = serde_json::to_vec(
            &json!({ "hello": { "serverNonce": server_nonce, "build": build } }),
        )
        .unwrap();
        write_frame(
            &mut stream,
            &hmac(&KEY, &[b"s2c|hello|", client_nonce.as_bytes(), &reply]),
            &reply,
        )
        .unwrap();
        Self {
            stream,
            client_nonce,
            server_nonce,
            sent: 0,
        }
    }

    fn mac(&self, direction: &str, seq: u64, body: &[u8]) -> [u8; 32] {
        hmac(
            &KEY,
            &[
                format!("{direction}|{}|{}|", self.client_nonce, self.server_nonce).as_bytes(),
                &seq.to_be_bytes(),
                b"|",
                body,
            ],
        )
    }

    fn request(&mut self, seq: u64) -> Value {
        let (mac, body) = read_frame(&mut self.stream, frame::MAX_TO_DEVICE).unwrap();
        assert!(
            constant_time_eq(&mac, &self.mac("c2s", seq, &body)),
            "request {seq} MAC"
        );
        serde_json::from_slice(&body).unwrap()
    }

    fn reply(&mut self, body: &Value) -> ([u8; 32], Vec<u8>) {
        let bytes = serde_json::to_vec(body).unwrap();
        self.sent += 1;
        let mac = self.mac("s2c", self.sent, &bytes);
        write_frame(&mut self.stream, &mac, &bytes).unwrap();
        (mac, bytes)
    }
}

fn pair(build: &'static str) -> (Client<TcpStream>, std::thread::JoinHandle<Device>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let device = std::thread::spawn(move || Device::accept(&listener, build));
    let client = Client::handshake(TcpStream::connect(("127.0.0.1", port)).unwrap(), KEY).unwrap();
    (client, device)
}

#[test]
fn a_call_round_trips_and_a_late_reply_to_an_abandoned_op_is_skipped() {
    let (mut client, device) = pair("b1");
    assert_eq!(client.build, "b1");
    let server = std::thread::spawn(move || {
        let mut device = device.join().unwrap();
        let first = device.request(1);
        assert_eq!(first["op"], "status");
        // A reply for an id the client no longer waits on, then the real one.
        device.reply(&json!({ "id": 99, "result": "late" }));
        device.reply(&json!({ "id": first["id"], "result": { "ok": true } }));
        let second = device.request(2);
        device.reply(&json!({ "id": second["id"], "error": { "code": "not_found", "message": "no dialog" } }));
    });
    let result = client
        .call("status", json!({}), Duration::from_secs(2))
        .unwrap();
    assert_eq!(result, json!({ "ok": true }));
    let error = client
        .call("dialog.snapshot", json!({}), Duration::from_secs(2))
        .unwrap_err();
    assert_eq!(error, OperatorError::new("not_found", "no dialog"));
    server.join().unwrap();
}

#[test]
fn a_tampered_or_replayed_reply_kills_the_connection() {
    let (mut client, device) = pair("b1");
    let server = std::thread::spawn(move || {
        let mut device = device.join().unwrap();
        let request = device.request(1);
        let (mac, body) = device.reply(&json!({ "id": request["id"], "result": 1 }));
        let request = device.request(2);
        // The first reply again: its MAC is for seq 1, the client expects 2.
        write_frame(&mut device.stream, &mac, &body).unwrap();
        let _ = request;
    });
    client
        .call("status", json!({}), Duration::from_secs(2))
        .unwrap();
    assert_eq!(
        client
            .call("status", json!({}), Duration::from_secs(2))
            .unwrap_err()
            .code,
        frame::LOST
    );
    server.join().unwrap();

    let (mut client, device) = pair("b1");
    let server = std::thread::spawn(move || {
        let mut device = device.join().unwrap();
        let request = device.request(1);
        let body = serde_json::to_vec(&json!({ "id": request["id"], "result": 2 })).unwrap();
        let mac = device.mac("s2c", 1, &body);
        let mut tampered = body.clone();
        *tampered.last_mut().unwrap() = b']';
        write_frame(&mut device.stream, &mac, &tampered).unwrap();
    });
    assert_eq!(
        client
            .call("status", json!({}), Duration::from_secs(2))
            .unwrap_err()
            .code,
        frame::LOST
    );
    server.join().unwrap();
}

#[test]
fn an_oversize_header_fails_without_reading_or_allocating_its_body() {
    let mut header = vec![0u8; HEADER];
    header[..4].copy_from_slice(&(1u32 << 30).to_be_bytes());
    // Only the header: a reader that went on to the body would fail on EOF, not the cap.
    let error = read_frame(&mut header.as_slice(), frame::MAX_FROM_DEVICE).unwrap_err();
    assert_eq!(error.code, frame::LOST);
    assert!(error.message.contains("over the"), "{}", error.message);
}

#[test]
fn a_hello_under_another_secret_or_too_late_is_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let (_, _) = read_frame(&mut stream, frame::MAX_TO_DEVICE).unwrap();
        let reply = serde_json::to_vec(
            &json!({ "hello": { "serverNonce": "ab".repeat(16), "build": "b" } }),
        )
        .unwrap();
        write_frame(
            &mut stream,
            &hmac(&[9u8; 32], &[b"s2c|hello|", &reply]),
            &reply,
        )
        .unwrap();
        // The second connection never answers.
        let (mut silent, _) = listener.accept().unwrap();
        let _ = read_frame(&mut silent, frame::MAX_TO_DEVICE);
        std::thread::sleep(Duration::from_secs(3));
    });
    let error = Client::handshake(TcpStream::connect(("127.0.0.1", port)).unwrap(), KEY)
        .err()
        .unwrap();
    assert!(
        error.message.contains("does not verify"),
        "{}",
        error.message
    );
    let started = Instant::now();
    let error = Client::handshake(TcpStream::connect(("127.0.0.1", port)).unwrap(), KEY)
        .err()
        .unwrap();
    assert_eq!(error.code, frame::LOST);
    assert!(started.elapsed() < Duration::from_millis(2900));
    server.join().unwrap();
}

#[test]
fn a_request_over_the_device_cap_is_refused_before_sending() {
    let (mut client, device) = pair("b1");
    let text = "x".repeat(frame::MAX_TO_DEVICE);
    let error = client
        .call(
            "node.setText",
            json!({ "text": text }),
            Duration::from_secs(1),
        )
        .unwrap_err();
    assert_eq!(error.code, "usage");
    // Nothing was sent, so the next call is still seq 1.
    let server = std::thread::spawn(move || {
        let mut device = device.join().unwrap();
        let request = device.request(1);
        device.reply(&json!({ "id": request["id"], "result": {} }));
    });
    client
        .call("status", json!({}), Duration::from_secs(2))
        .unwrap();
    server.join().unwrap();
}

#[test]
fn a_document_op_reaches_the_operator_without_a_hold_and_names_a_missing_api_unsupported() {
    let (operator, script) = operator();
    *script.document.lock().unwrap() = Some(Ok(json!({ "rows": [] })));
    // No run holds the operator: a fixture's cleanup may come after the hold ended.
    let rows = operator
        .document_call("document.rows", json!({ "newest": true }))
        .unwrap();
    assert_eq!(rows, json!({ "rows": [] }));
    assert_eq!(started(&script), 1);
    assert_eq!(*script.calls.lock().unwrap(), ["document.rows -"]);

    *script.document.lock().unwrap() = Some(Err(OperatorError::new(
        "unsupported_api",
        "IContentProvider on this Android matches no known calling convention",
    )));
    let error = operator
        .document_call("document.create", json!({ "name": "a.md", "text": "x" }))
        .unwrap_err();
    assert_eq!(error.code, "unsupported", "{error}");
    assert!(error.message.contains("calling convention"));
    // Any other refusal is the operator's own.
    *script.document.lock().unwrap() = Some(Err(OperatorError::new("usage", "taken")));
    assert_eq!(
        operator
            .document_call("document.create", json!({}))
            .unwrap_err()
            .code,
        "usage"
    );
}
