//! View timers through the host: real time while the page shows, paused while hidden, and
//! stepped by `advanceTime` on a still page with a frame between due times.
use super::*;

const FRAME: Duration = Duration::from_micros(16_667);

fn frames(ms: u64) -> u32 {
    (Duration::from_millis(ms).as_micros() as f64 / FRAME.as_micros() as f64).ceil() as u32
}

/// `go` starts a 500 ms one-shot that sets `done`; `ticks` counts a 100 ms repetition that a
/// 250 ms one-shot from `stop` disables.
fn timer_page(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let page = source(
        "function render(){const t=useTimer();const done=useLocal('no');const ticks=useLocal(0);const on=useLocal(false);const stop=useTimer();useEvery(100,()=>ticks.set(n=>n+1),{enabled:on.value});return h('page',{},h('button',{'data-testid':'go',onClick:()=>t.after(500,()=>done.set('yes'))},'Go'),h('button',{'data-testid':'stop',onClick:()=>{on.set(true);stop.after(250,()=>on.set(false))}},'Stop'),h('text',{'data-testid':'done'},done.value),h('text',{'data-testid':'ticks'},String(ticks.value)))}",
    );
    let host = platform.host(worker, &page, false);
    host.set_visible(true);
    platform.settle(&[&host]);
    host
}

fn text(host: &ViewHost<Fake>, id: &str) -> String {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn click(platform: &Platform, host: &ViewHost<Fake>, id: &str) {
    host.automation_request(&serde_json::json!({"op": "act", "css": format!("[data-testid=\"{id}\"]"), "action": {"kind": "click"}}))
        .unwrap();
    platform.settle(&[host]);
}

/// Run `advanceTime(ms)` and settle until it answers.
fn advance_time(platform: &Platform, host: &ViewHost<Fake>, ms: u64) -> serde_json::Value {
    let call = host
        .automation_request(&serde_json::json!({"op": "advanceTime", "ms": ms}))
        .unwrap()["call"]
        .clone();
    for _ in 0..200 {
        platform.settle(&[host]);
        let reply = host.automation_request(&serde_json::json!({"op": "result", "call": call}));
        match reply {
            Ok(reply) if reply["done"] == true => return reply,
            Ok(_) => {}
            Err(error) => return serde_json::json!({ "error": error }),
        }
    }
    panic!("advanceTime({ms}) never answered");
}

#[test]
fn a_one_shot_fires_on_its_time_while_the_page_shows() {
    let worker = ViewWorker::spawn("test-timers").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = timer_page(&platform, &worker);
    click(&platform, &host, "go");
    run_frames(&platform, &host, frames(450));
    assert_eq!(text(&host, "done"), "no", "never early");
    run_frames(&platform, &host, frames(100));
    assert_eq!(text(&host, "done"), "yes");
}

#[test]
fn a_hidden_page_holds_its_timers_and_resumes_the_remainder() {
    let worker = ViewWorker::spawn("test-timers-hidden").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = timer_page(&platform, &worker);
    click(&platform, &host, "go");
    run_frames(&platform, &host, frames(300));
    host.set_visible(false);
    run_frames(&platform, &host, frames(2000));
    host.set_visible(true);
    platform.settle(&[&host]);
    assert_eq!(text(&host, "done"), "no", "hidden time does not count");
    run_frames(&platform, &host, frames(250));
    assert_eq!(text(&host, "done"), "yes", "the remainder runs once shown");
}

#[test]
fn advance_time_steps_a_still_page_due_time_by_due_time() {
    let worker = ViewWorker::spawn("test-timers-advance").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = timer_page(&platform, &worker);
    let refused = host.automation_request(&serde_json::json!({"op": "advanceTime", "ms": 10}));
    assert!(
        refused.unwrap_err().starts_with("E_INVALID_STATE"),
        "only a still page steps"
    );
    host.automation_request(&serde_json::json!({"op": "environment", "still": true}))
        .unwrap();
    platform.settle(&[&host]);
    click(&platform, &host, "go");
    click(&platform, &host, "stop");
    run_frames(&platform, &host, frames(1000));
    assert_eq!(text(&host, "done"), "no", "still holds timers");
    assert_eq!(text(&host, "ticks"), "0");
    advance_time(&platform, &host, 499);
    assert_eq!(text(&host, "done"), "no", "never early");
    // The step that ends exactly on the due time runs it.
    advance_time(&platform, &host, 1);
    assert_eq!(text(&host, "done"), "yes");
    let answer = advance_time(&platform, &host, 500);
    assert_eq!(answer["done"], true, "{answer}");
    // Ticks at 100 and 200; the stop at 250 renders before a tick at 300 could run.
    assert_eq!(text(&host, "ticks"), "2");
}

#[test]
fn a_timer_restarting_itself_fails_advance_time() {
    let worker = ViewWorker::spawn("test-timers-busy").unwrap();
    let platform = Platform::new(&[&worker]);
    let page = source(
        "function render(){const t=useTimer();const again=()=>t.after(0,again);return h('button',{'data-testid':'go',onClick:()=>t.after(0,again)},'Go')}",
    );
    let host = platform.host(&worker, &page, false);
    host.set_visible(true);
    host.automation_request(&serde_json::json!({"op": "environment", "still": true}))
        .unwrap();
    platform.settle(&[&host]);
    click(&platform, &host, "go");
    let answer = advance_time(&platform, &host, 600_000);
    assert!(
        answer["error"]
            .as_str()
            .unwrap_or_default()
            .contains("VIEW_TIMER"),
        "{answer}"
    );
}

/// A closed page's pending timer never keeps its host, and so its View worker, alive.
#[test]
fn a_dropped_host_with_a_pending_timer_releases_its_worker() {
    let worker = ViewWorker::spawn("test-timer-drop").unwrap();
    let platform = Platform::new(&[&worker]);
    let without_host = Arc::strong_count(&worker);
    let host = timer_page(&platform, &worker);
    click(&platform, &host, "go");
    assert!(!platform.timers.lock().unwrap().is_empty());
    drop(host);
    assert_eq!(Arc::strong_count(&worker), without_host);
}

/// A timer wake queued as the page closes, whose follow-up never reaches a main thread that is
/// gone, leaves neither the host nor its worker behind.
#[test]
fn a_host_closed_with_a_timer_wake_queued_releases_its_worker() {
    let worker = ViewWorker::spawn("test-timer-wake-close").unwrap();
    let platform = Platform::new(&[&worker]);
    let without_host = Arc::strong_count(&worker);
    let host = timer_page(&platform, &worker);
    click(&platform, &host, "go");
    // The worker is busy, so the wake's input is still queued when the page closes.
    let (release, held) = channel::<()>();
    worker.run(move |_| {
        let _ = held.recv();
    });
    assert!(platform.advance_clocked(&[&host], Duration::from_millis(600)) > 0);
    host.dispose();
    drop(host);
    drop(release);
    let (done, idle) = channel();
    worker.run_background(move |_| {
        let _ = done.send(());
    });
    idle.recv_timeout(Duration::from_secs(30)).unwrap();
    while let Ok(task) = platform.tasks.try_recv() {
        drop(task);
    }
    platform.timers.lock().unwrap().clear();
    assert_eq!(Arc::strong_count(&worker), without_host);
}
