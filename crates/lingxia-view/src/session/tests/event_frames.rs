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

fn click(host: &ViewHost<Fake>, id: &str) {
    host.automation_request(&serde_json::json!({"op": "act", "css": format!("[data-testid=\"{id}\"]"), "action": {"kind": "click"}}))
        .unwrap();
}

fn said(host: &ViewHost<Fake>) -> Vec<String> {
    std::mem::take(&mut host.adapter().log.lock().unwrap().console)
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
