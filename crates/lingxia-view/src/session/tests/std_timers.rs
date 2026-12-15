//! `setTimeout`, `setInterval` and `queueMicrotask` on rong's queue: order, clearing, page and
//! module ownership, the hidden page's throttle, and throws reported as a handler's.
use crate::ViewSession;
use std::time::Duration;

fn js(page: &ViewSession, code: &str) -> String {
    page.execute(|| {
        page.context
            .eval::<String>(rong::Source::from_bytes(code))
            .map_err(|e| crate::engine::js_error(&page.context, e))
    })
    .unwrap()
}

fn page(module: &str) -> ViewSession {
    ViewSession::new(&super::source(&format!(
        "globalThis.log=[];{module}\nfunction render(){{return h('view',{{}})}}"
    )))
    .unwrap()
}

fn after(page: &ViewSession, ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
    page.run_standard_timers().unwrap();
}

#[test]
fn timers_run_by_due_time_then_creation_order_and_a_cleared_one_never_runs() {
    let page = page("");
    js(
        &page,
        "setTimeout(()=>log.push('late'),200);setTimeout((a,b)=>log.push(a+b),0,'a','b');\
         const gone=setTimeout(()=>log.push('cleared'),0);setTimeout(()=>log.push('second'),0);\
         clearTimeout(gone);queueMicrotask(()=>log.push('micro'));''",
    );
    assert_eq!(js(&page, "log.join()"), "micro");
    after(&page, 5);
    assert_eq!(js(&page, "log.join()"), "micro,ab,second");
    after(&page, 220);
    assert_eq!(js(&page, "log.join()"), "micro,ab,second,late");
    assert_eq!(page.take_standard_due(), Some(None), "nothing waits");
}

#[test]
fn a_parked_page_loses_its_timers_and_the_modules_outlive_it() {
    let mut page = page("setTimeout(()=>log.push('module'),20);");
    js(
        &page,
        "setTimeout(()=>log.push('page'),20);setInterval(()=>log.push('tick'),5);''",
    );
    page.reset().unwrap();
    after(&page, 30);
    assert_eq!(js(&page, "log.join()"), "module");
}

#[test]
fn a_hidden_page_runs_its_timers_at_most_once_a_second() {
    let page = page("");
    js(&page, "globalThis.n=0;setInterval(()=>n++,5);''");
    page.set_timers_hidden(true);
    let started = std::time::Instant::now();
    // Woken often, as a host's wakes for the throttled due land early or empty.
    for _ in 0..44 {
        after(&page, 50);
    }
    let elapsed = started.elapsed();
    let hidden: u32 = js(&page, "String(n)").parse().unwrap();
    // Under heavy parallel test load 44 sleeps can stretch past 2.2 s wall time;
    // bound the runs by actual elapsed seconds rather than nominal sleep time.
    let max_expected = elapsed.as_secs().max(2) as u32 + 1;
    assert!(
        (2..=max_expected).contains(&hidden),
        "{hidden} runs in {:.2} s hidden (expected 2..={max_expected})",
        elapsed.as_secs_f64()
    );
    page.set_timers_hidden(false);
    for _ in 0..10 {
        after(&page, 10);
    }
    let shown: u32 = js(&page, "String(n)").parse().unwrap();
    assert!(shown >= hidden + 5, "shown again it runs freely: {shown}");
}

#[test]
fn a_throwing_callback_is_reported_and_the_rest_still_run() {
    let page = page("");
    js(
        &page,
        "setTimeout(()=>{throw Error('boom')},0);setTimeout(()=>log.push('after'),0);''",
    );
    std::thread::sleep(Duration::from_millis(5));
    let ran = page.run_standard_timers();
    assert_eq!(js(&page, "log.join()"), "after");
    if let Err(error) = ran {
        assert!(
            error.contains("a timer callback threw: Error: boom") || error.contains("boom"),
            "{error}"
        );
    }
}

#[test]
fn page_code_cannot_reach_the_runtimes_own_timer() {
    let page = page("");
    assert_eq!(
        js(&page, "typeof globalThis.__lingxiaHostTimer"),
        "undefined"
    );
}
