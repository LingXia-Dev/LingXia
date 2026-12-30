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

#[test]
fn a_webgpu_canvas_opens_on_a_shown_page_and_a_lost_device_reopens_it() {
    // onContext, the abort listener and the disposer each run as a page task the host drives.
    let module = super::source(
        "let log=[];function render(){const seen=useLocal('');return h('view',{},h('canvas',{context:'webgpu','aria-label':'Game',style:{width:40,height:20},onContext:e=>{log.push('open '+e.width+'x'+e.height+' '+e.canvas.width);e.signal.addEventListener('abort',()=>log.push('abort'));seen.set(log.join(','));return()=>{log.push('dispose');seen.set(log.join(','))}}}),h('text',{'data-testid':'out'},seen.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let run = |page: &mut ViewSession| {
        page.report_frame_events().unwrap();
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        text(page)
    };
    run(&mut page);
    assert_eq!(
        run(&mut page),
        "",
        "a hidden page opens nothing, laid out or not"
    );
    page.gpu_canvas_visible(true).unwrap();
    assert_eq!(run(&mut page), "open 40x20 40");
    assert_eq!(
        page.lose_gpu_canvases(None).unwrap(),
        serde_json::json!({ "devices": 0, "canvases": ["Game"] })
    );
    assert_eq!(
        run(&mut page),
        "open 40x20 40,abort,dispose,open 40x20 40",
        "one replacement on the shown page"
    );
}

/// A task that submits without yielding past the plain limit finishes in the long window, its
/// stream crossing as it fills; once onContext settles the plain limit holds again.
#[cfg(feature = "gpu")]
#[test]
fn a_task_that_submits_without_yielding_keeps_the_long_window() {
    if crate::webgpu::adapter::publish_for_tests().is_none() {
        return;
    }
    super::one_budget_limit();
    let limit = crate::session::eval_limit().as_millis();
    let module = super::source(&format!(
        "let finish,d,b;const raw={{count:(...a)=>__lingxiaWebGPUTest.raw.count(...a),counters:d=>__lingxiaWebGPUTest.raw.counters(d),decodeOnly:(...a)=>__lingxiaWebGPUTest.raw.decodeOnly(...a)}};\
         globalThis.setup=async()=>{{d=await (await __lingxiaWebGPUTest.gpu.requestAdapter()).requestDevice();raw.decodeOnly(d,true);b=d.createBuffer({{size:4096,usage:8}});globalThis.ready=true}};\
         globalThis.spin=limits=>scheduler.yield().then(()=>{{raw.count(d,true);const end=Date.now()+limits*{limit},data=new Uint8Array(4096);while(Date.now()<end){{d.queue.writeBuffer(b,0,data);d.queue.submit([d.createCommandEncoder().finish()])}}}});\
         globalThis.crossed=()=>{{if(raw.counters(d).flushes<2)throw Error('the stream crossed only at the task end')}};\
         globalThis.finishContext=()=>finish();\
         function render(){{return h('view',{{}},h('canvas',{{context:'webgpu','aria-label':'Game',style:{{width:40,height:20}},onContext:()=>new Promise(r=>{{finish=r}})}}),h('text',{{'data-testid':'out'}},'x'))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    page.gpu_canvas_visible(true).unwrap();
    let pump = |page: &mut ViewSession| -> Result<(), String> {
        page.report_frame_events()?;
        while page.take_yield() {
            page.run_yields()?;
        }
        Ok(())
    };
    text(&mut page);
    pump(&mut page).unwrap();
    page.eval("setup()").unwrap();
    for _ in 0..2000 {
        pump(&mut page).unwrap();
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        if page
            .eval("if(!globalThis.ready)throw Error('not yet')")
            .is_ok()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    page.eval("if(!globalThis.ready)throw Error('no device')")
        .unwrap();
    page.eval("spin(2)").unwrap();
    pump(&mut page).expect("a submitting task past the plain limit finishes while onContext loads");
    page.eval("crossed()").unwrap();
    // The limit counts CPU time, the spin wall time: a busy host still reaches it in forty.
    page.eval("finishContext(); spin(40)").unwrap();
    let error = pump(&mut page).expect_err("settled, the plain limit holds again");
    assert!(error.starts_with("VIEW_TIMEOUT:"), "{error}");
}

#[test]
fn a_pending_on_context_gives_its_page_tasks_the_long_window() {
    super::one_budget_limit();
    let limit = crate::session::eval_limit().as_millis();
    // The page's onContext stays pending until `finish`; each yield task spins past the plain limit.
    let module = super::source(&format!(
        "let finish;globalThis.spin=limits=>scheduler.yield().then(()=>{{const end=Date.now()+limits*{limit};while(Date.now()<end);}});globalThis.finishContext=()=>finish();function render(){{return h('view',{{}},h('canvas',{{context:'webgpu','aria-label':'Game',style:{{width:40,height:20}},onContext:()=>new Promise(r=>{{finish=r}})}}),h('text',{{'data-testid':'out'}},'x'))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    page.gpu_canvas_visible(true).unwrap();
    let pump = |page: &mut ViewSession| -> Result<(), String> {
        page.report_frame_events()?;
        while page.take_yield() {
            page.run_yields()?;
        }
        Ok(())
    };
    text(&mut page);
    pump(&mut page).unwrap();
    page.eval("spin(2)").unwrap();
    pump(&mut page).expect("a task past the plain limit finishes while onContext loads");
    // The limit counts CPU time, the spin wall time: a busy host still reaches it in forty.
    page.eval("finishContext(); spin(40)").unwrap();
    let error = pump(&mut page).expect_err("settled, the plain limit holds again");
    assert!(error.starts_with("VIEW_TIMEOUT:"), "{error}");
}
