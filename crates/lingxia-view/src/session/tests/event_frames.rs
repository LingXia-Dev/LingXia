//! What the page's code leaves for a frame, and what it costs.
use super::*;

/// `render` shown and at rest, with a page action `go` under Logic.
fn page(
    platform: &Platform,
    worker: &Arc<ViewWorker>,
    logic: bool,
    render: &str,
) -> ViewHost<Fake> {
    log::set_max_level(log::LevelFilter::Trace);
    let catalog = "\nglobalThis.__lingxiaActionCatalog={__names:['go'],__modes:{go:'call'}};";
    let host = platform.host(worker, &source(&format!("{render}{catalog}")), logic);
    host.set_visible(true);
    if logic {
        let connection = ConnectionTicket::new(1);
        host.connect(connection);
        deliver(
            &host,
            connection,
            serde_json::json!({"v":2,"kind":"state.snapshot","rev":0,"state":{}}),
        );
    }
    platform.settle(&[&host]);
    run_frames(platform, &host, 3);
    host
}

/// The builds and presents `act` costs until the page rests.
fn cost(platform: &Platform, host: &ViewHost<Fake>, act: impl FnOnce()) -> (usize, usize) {
    let count = || {
        let log = host.adapter().log.lock().unwrap();
        (log.prepared.len(), log.presented.len())
    };
    let before = count();
    act();
    platform.settle(&[host]);
    run_frames(platform, host, 6);
    let after = count();
    (after.0 - before.0, after.1 - before.1)
}

fn click(host: &ViewHost<Fake>, id: &str) {
    host.automation_request(&serde_json::json!({"op": "act", "css": format!("[data-testid=\"{id}\"]"), "action": {"kind": "click"}}))
        .unwrap();
}

fn said(host: &ViewHost<Fake>) -> Vec<String> {
    std::mem::take(&mut host.adapter().log.lock().unwrap().console)
}

/// One button per way a handler changes the page.
const CLICKS: &str = "function render(){\
const n=useLocal(0),editor=useEditor(),pad=useCanvas(),dim=useLocal(false),up=()=>n.set(n.value+1);\
const ways={set:up,twice(){up();dim.set(!dim.value)},focus(){editor.focus()},draw(){pad.draw(g=>{g.fillRect(0,0,5,5)})}};\
return h('page',{},h('input',{ref:editor,defaultValue:'a','aria-label':'field',style:{height:20}}),...Object.entries(ways).map(([id,onClick])=>h('button',{key:id,'data-testid':id,onClick,style:{height:5}})),\
h('text',{},`n ${n.value}`),h('canvas',{ref:pad,'aria-label':'drawing',style:{width:20,height:20}}))}";

#[test]
fn one_change_is_one_frame() {
    for logic in [false, true] {
        let worker = ViewWorker::spawn("test-event-frames").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = page(&platform, &worker, logic, CLICKS);
        for way in ["set", "twice", "focus", "draw"] {
            let frames = cost(&platform, &host, || click(&host, way));
            assert_eq!(frames, (1, 1), "{way}, Logic {logic}");
        }
    }
}

/// How far the page's scroll is, also where a failure refuses automation.
fn scrolled(host: &ViewHost<Fake>) -> f32 {
    let snapshot = host.snapshot().unwrap();
    let mut nodes = snapshot.frame.nodes.iter();
    nodes.find_map(|node| node.scroll.as_ref()).unwrap().offset
}

/// A page whose buttons leave something for a frame in `later`, a task that answers nothing of it.
fn tasks(later: &str) -> String {
    format!(
        "let d;const open=async()=>{{d=await(await __lingxiaWebGPUTest.gpu.requestAdapter()).requestDevice();console.log('open')}};\
function render(){{const pad=useCanvas(),timer=useTimer();\
const ways={{nothing(){{}},draw(){{pad.draw(g=>g.fillRect(0,0,5,5))}},reveal(){{reveal('last')}},\
measure(){{measureFrames(20).then(()=>console.log('measured'))}},fails(){{reveal('last');throw Error('no')}}}};\
return h('scroll',{{style:{{height:150}}}},h('button',{{'data-testid':'open',onClick:open,style:{{height:5}}}}),\
...Object.entries(ways).map(([id,way])=>{{const run=()=>{{console.log('ran');way()}};return h('button',{{key:id,'data-testid':id,onClick:()=>{{{later}}},style:{{height:5}}}})}}),\
h('canvas',{{ref:pad,'aria-label':'drawing',style:{{width:20,height:20}}}}),h('view',{{style:{{height:600}}}}),h('text',{{id:'last'}},'last'))}}"
    )
}

/// Code that runs after an event answers nothing of what it left, yet that is drawn.
#[test]
fn a_task_of_the_page_draws_what_it_leaves() {
    for (later, idle) in [
        ("setTimeout(run,200)", 0),
        ("setTimeout(()=>scheduler.yield().then(run),200)", 0),
        // The timer's own `running` turns off.
        ("timer.after(200,run)", 1),
    ] {
        for way in ["nothing", "draw", "reveal", "measure", "fails"] {
            if way == "fails" && later.starts_with("timer") {
                continue;
            }
            let worker = ViewWorker::spawn("test-task-frames").unwrap();
            let platform = Platform::new(&[&worker]);
            let host = page(&platform, &worker, false, &tasks(later));
            click(&host, way);
            run_frames(&platform, &host, 6);
            assert!(said(&host).is_empty(), "{later}");
            let before = presents(&host);
            run_frames(&platform, &host, 20);
            let (frames, said) = (presents(&host) - before, said(&host));
            assert!(said.contains(&"ran".into()), "{later} {way}: {said:?}");
            match way {
                "nothing" => assert_eq!(frames, idle, "{later}"),
                "draw" => assert_eq!(frames, 1, "{later}"),
                "measure" => assert!(said.contains(&"measured".into()), "{later}: {said:?}"),
                _ => assert!(scrolled(&host) > 0.0, "{later} {way}"),
            }
        }
    }
}

/// The same after GPU work, for which a thread wakes the page.
#[cfg(feature = "gpu")]
#[test]
fn what_follows_gpu_work_is_drawn() {
    if crate::webgpu::adapter::publish_for_tests().is_none() {
        return;
    }
    for way in ["draw", "reveal", "measure"] {
        let worker = ViewWorker::spawn("test-gpu-task-frames").unwrap();
        let platform = Platform::new(&[&worker]);
        let later = "setTimeout(()=>d.queue.onSubmittedWorkDone().then(run),200)";
        let host = page(&platform, &worker, false, &tasks(later));
        let mut heard = Vec::new();
        let mut until = |word: &str| {
            for _ in 0..2000 {
                run_frames(&platform, &host, 1);
                heard.extend(said(&host));
                if heard.iter().any(|said| said == word) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            false
        };
        click(&host, "open");
        assert!(until("open"));
        click(&host, way);
        run_frames(&platform, &host, 6);
        let before = presents(&host);
        assert!(until("ran"), "{way}");
        if way == "measure" {
            assert!(until("measured"));
            continue;
        }
        run_frames(&platform, &host, 6);
        if way == "draw" {
            assert_eq!(presents(&host) - before, 1);
        } else {
            assert!(scrolled(&host) > 0.0);
        }
    }
}

/// How many messages with `word` the page sent Logic or its host.
fn asked(host: &ViewHost<Fake>, word: &str) -> usize {
    let log = host.adapter().log.lock().unwrap();
    let sent = |(_, message): &&(_, String)| message.contains(word);
    log.messages.iter().filter(sent).count()
}

/// What such code asks of Logic, or of the host without Logic, is sent though the page draws
/// nothing, fails or is hidden.
#[test]
fn a_task_of_the_page_sends_what_it_asks() {
    for logic in [false, true] {
        for later in [
            "setTimeout(run,200)",
            "setTimeout(()=>scheduler.yield().then(run),200)",
        ] {
            for (fails, hidden) in [(false, false), (true, false), (false, true)] {
                let at = format!("{later}, Logic {logic}, fails {fails}, hidden {hidden}");
                let worker = ViewWorker::spawn("test-task-requests").unwrap();
                let platform = Platform::new(&[&worker]);
                let render = format!(
                    "function render(){{const run=()=>{{requestLeave('back');if({fails})throw Error('no')}};\
return h('button',{{'data-testid':'go',onClick(){{{later}}},style:{{height:20}}}})}}"
                );
                let host = page(&platform, &worker, logic, &render);
                click(&host, "go");
                run_frames(&platform, &host, 6);
                if hidden {
                    host.set_visible(false);
                }
                let before = (asked(&host, "navigation.leave"), presents(&host));
                run_frames(&platform, &host, 100);
                let after = (asked(&host, "navigation.leave"), presents(&host));
                assert_eq!(after, (before.0 + 1, before.1), "{at}");
            }
        }
    }
}

/// Without Logic, what a frame's own render asks of the host goes with that frame.
#[test]
fn a_render_without_logic_sends_what_it_asks() {
    let worker = ViewWorker::spawn("test-render-requests").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = "function render(){const n=useLocal(0),up=()=>n.set(n.value+1);return h('page',{title:`t${n.value}`},\
h('button',{'data-testid':'now',onClick:up,style:{height:20}}),h('button',{'data-testid':'later',onClick(){setTimeout(up,200)},style:{height:20}}))}";
    let host = page(&platform, &worker, false, render);
    assert_eq!(asked(&host, "t0"), 1);
    click(&host, "now");
    run_frames(&platform, &host, 6);
    assert_eq!(asked(&host, "t1"), 1);
    click(&host, "later");
    run_frames(&platform, &host, 30);
    assert_eq!(asked(&host, "t2"), 1);
}

/// An answer to `fetch` draws a frame, which sends what its continuation asked.
#[test]
fn what_follows_a_fetch_is_sent_without_logic() {
    let worker = ViewWorker::spawn("test-fetch-requests").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = "function render(){return h('button',{'data-testid':'go',onClick(){fetch('public/a.bin').then(()=>requestLeave('back'))},style:{height:20}})}";
    let host = page(&platform, &worker, false, render);
    click(&host, "go");
    run_frames(&platform, &host, 3);
    let (token, _) = host.adapter().log.lock().unwrap().fetched[0].clone();
    host.image_loaded(token, Ok(b"a".to_vec()));
    platform.settle(&[&host]);
    run_frames(&platform, &host, 3);
    assert_eq!(asked(&host, "navigation.leave"), 1);
}

/// What a handler changes after its first `await` shows in the frame that ran it, once.
#[test]
fn a_timer_that_awaits_before_it_sets_costs_one_frame() {
    let worker = ViewWorker::spawn("test-async-timer").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(
        &platform,
        &worker,
        false,
        "function render(){const n=useLocal(0);useEvery(100,async()=>{await null;n.set(n.value+1)},{enabled:n.value<3});return h('text',{},'n '+n.value)}",
    );
    let before = presents(&host);
    run_frames(&platform, &host, 40);
    assert_eq!(last(&host), ["n 3"]);
    assert_eq!(presents(&host) - before, 3);
}

/// Runs what is posted and what the worker holds, and no vsync.
fn drain(platform: &Platform) {
    for _ in 0..4 {
        for worker in &platform.workers {
            let (done, wait) = channel();
            worker.run_background(move |_| {
                let _ = done.send(());
            });
            wait.recv_timeout(Duration::from_secs(30)).unwrap();
        }
        while let Ok(task) = platform.tasks.try_recv() {
            task();
        }
    }
}

/// What a handler left before it failed shows, and the failure stays until the page is drawn anew.
#[test]
fn a_handler_that_fails_draws_what_it_left() {
    for logic in [false, true] {
        for ahead in [true, false] {
            for (way, handler) in [
                ("rejects", "async()=>{n.set(n.value+1);throw Error('no')}"),
                ("throws", "()=>{reveal('last');throw Error('no')}"),
            ] {
                let worker = ViewWorker::spawn("test-failed-change").unwrap();
                let platform = Platform::new(&[&worker]);
                let host = page(
                    &platform,
                    &worker,
                    logic,
                    &format!(
                        "function render(){{const n=useLocal(0);return h('scroll',{{style:{{height:150}}}},\
h('button',{{'data-testid':'fails',onClick:{handler},style:{{height:10}}}}),h('text',{{}},'n '+n.value),\
h('view',{{style:{{height:600}}}}),h('text',{{id:'last'}},'last'))}}"
                    ),
                );
                if !ahead {
                    // A frame that waits for the display: none runs the click.
                    host.disable_frames_ahead();
                    host.surface_changed();
                    drain(&platform);
                }
                click(&host, "fails");
                run_frames(&platform, &host, 30);
                let at = format!("{way}, Logic {logic}, ahead {ahead}");
                if way == "rejects" {
                    assert_eq!(last(&host)[0], "n 1", "{at}");
                } else {
                    assert!(scrolled(&host) > 0.0, "{at}");
                }
                assert!(host.failure().is_some(), "{at}");
            }
        }
    }
}
