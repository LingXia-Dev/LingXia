//! Page tasks: module top level runs as no page's task, everything after it as the page's, and
//! `scheduler.yield()` resolves on the next task the host runs.
use crate::ViewSession;

fn text(page: &mut ViewSession) -> String {
    let frame = page.layout(200, 200, 1.0).unwrap();
    frame
        .nodes
        .iter()
        .find(|n| n.test_id == "out")
        .unwrap()
        .text
        .to_string()
}

#[test]
fn scheduler_yield_resolves_only_on_the_next_task() {
    let module = super::source(
        "let started=false;function render(){const runs=useLocal(0);if(!started){started=true;(async()=>{for(let i=0;i<3;i++){await scheduler.yield();runs.set(n=>n+1);}})();}return h('text',{'data-testid':'out'},String(runs.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(text(&mut page), "0");
    for runs in 1..=3 {
        assert!(page.take_yield(), "the page asked for task {runs}");
        assert!(!page.take_yield(), "one ask per task");
        assert!(
            page.run_yields().unwrap(),
            "task {runs} left state to render"
        );
        assert_eq!(text(&mut page), runs.to_string());
    }
    assert!(!page.take_yield(), "the loop is done");
}

#[test]
fn dom_exception_and_scheduler_are_worker_globals() {
    let module = super::source(
        "function render(){const e=new DOMException('m','InvalidStateError');return h('text',{'data-testid':'out'},[e instanceof Error,e.name,e.code,typeof scheduler.yield].join(' '))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(text(&mut page), "true InvalidStateError 11 function");
}

#[cfg(feature = "audio")]
#[test]
fn an_audio_context_needs_a_page_task_and_an_await_keeps_it() {
    // Module top level is no page's task; a continuation after `await` is the page's.
    let module = super::source(
        "let early;try{new AudioContext();early='made'}catch(e){early=e.name}let asked=false;function render(){const late=useLocal('-');if(!asked){asked=true;(async()=>{await scheduler.yield();late.set(new AudioContext().state);})();}return h('text',{'data-testid':'out'},early+' '+late.value)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(text(&mut page), "InvalidStateError -");
    assert!(page.take_yield());
    page.run_yields().unwrap();
    assert_eq!(text(&mut page), "InvalidStateError running");
}
