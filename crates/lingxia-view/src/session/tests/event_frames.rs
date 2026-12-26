//! What an event costs: a handler that changes nothing the page shows draws no frame, one that
//! does draws one, and no change made another way than by state is lost.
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

/// One button per way a handler can end. `box` tells its width by `onLayout`, a frame behind.
const CLICKS: &str = "function render({actions}){\
const n=useLocal(0),wide=useLocal(20),seen=useLocal(0),editor=useEditor(),pad=useCanvas(),dim=useLocal(false),timer=useTimer();\
const say=what=>()=>console.log(what),up=()=>n.set(n.value+1);\
const ways={nothing(){},set:up,twice(){up();dim.set(!dim.value)},layout(){wide.set(wide.value+10)},\
focus(){editor.focus()},draw(){pad.draw(g=>{g.fillRect(0,0,5,5)})},frame(){requestAnimationFrame(say('frame'))},\
send(){actions?.go?.().then(say('reply'))},ask(){actions?.go?.().then(up)},\
timer(){timer.after(20,say('timer'))},standard(){setTimeout(say('standard'),20)},late(){setTimeout(up,20)},reveal(){reveal('last')}};\
return h('scroll',{style:{height:150}},h('input',{ref:editor,defaultValue:'a','aria-label':'field',style:{height:20}}),...Object.entries(ways).map(([id,onClick])=>h('button',{key:id,'data-testid':id,onClick,style:{height:5}})),\
h('view',{'data-testid':'pad',onPointer:say('pointer'),style:{height:10}}),\
h('text',{'data-testid':'n'},`n ${n.value} ${seen.value}`),\
h('view',{onLayout(e){if(seen.value!==e.width)seen.set(e.width)},style:{width:wide.value,height:5}}),\
h('canvas',{ref:pad,'aria-label':'drawing',style:{width:20,height:20}}),\
h('view',{style:{height:600}}),h('text',{id:'last','data-testid':'last'},'last'))}";

/// Presses `way`; answers the builds and presents it cost, and what the page logged.
fn press(platform: &Platform, host: &ViewHost<Fake>, way: &str) -> (usize, usize, Vec<String>) {
    let (builds, presents) = cost(platform, host, || click(host, way));
    (builds, presents, said(host))
}

#[test]
fn a_handler_costs_the_frames_its_change_needs() {
    for logic in [false, true] {
        let worker = ViewWorker::spawn("test-event-frames").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = page(&platform, &worker, logic, CLICKS);
        said(&host);
        for (way, frames, says) in [
            ("nothing", 0, ""),
            ("set", 1, ""),
            ("twice", 1, ""),
            ("layout", 2, ""),
            ("focus", 1, ""),
            ("draw", 1, ""),
            ("frame", 1, "frame"),
            // `running` turns on, then off.
            ("timer", 2, "timer"),
            ("standard", 0, "standard"),
            ("late", 1, ""),
        ] {
            let says: &[&str] = if says.is_empty() { &[] } else { &[says] };
            let (builds, presents, said) = press(&platform, &host, way);
            assert_eq!((builds, presents), (frames, frames), "{way}, Logic {logic}");
            assert_eq!(said, says, "{way}");
        }
        for (phase, y) in [
            (PointerPhase::Down, 88.0),
            (PointerPhase::Move, 90.0),
            (PointerPhase::Up, 90.0),
        ] {
            let frames = cost(&platform, &host, || {
                host.pointer(Pointer {
                    phase,
                    x: 40.0,
                    y: y * 2.0,
                    slop: 8.0,
                    min_fling: 50.0,
                    ..Default::default()
                });
            });
            assert_eq!(frames, (0, 0), "{phase:?}");
        }
        assert_eq!(said(&host), ["pointer", "pointer", "pointer"]);
        assert!(press(&platform, &host, "reveal").1 > 0);
        let last = host
            .automation_request(
                &serde_json::json!({"op": "query", "css": "[data-testid=\"last\"]"}),
            )
            .unwrap();
        assert!(last["rect"]["top"].as_f64().unwrap() < 200.0, "{last}");
    }
}

/// Out of sight, a page still runs its handlers; what they changed shows on the return.
#[test]
fn a_change_made_out_of_sight_shows_in_one_frame_on_the_return() {
    type Sight = fn(&ViewHost<Fake>, bool);
    let ways: [(&str, Sight); 3] = [
        ("stopped", |host, seen| host.window_visible(seen)),
        ("covered", |host, seen| host.window_covered(!seen)),
        ("watched", |host, seen| host.window_covered_watched(!seen)),
    ];
    for (way, sight) in ways {
        let worker = ViewWorker::spawn("test-event-out-of-sight").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = page(&platform, &worker, false, CLICKS);
        for handler in ["set", "nothing"] {
            let (_, presents) = cost(&platform, &host, || {
                sight(&host, false);
                click(&host, handler);
            });
            assert_eq!(presents, 0, "{way}, {handler}: nothing shows out of sight");
            let (_, presents) = cost(&platform, &host, || sight(&host, true));
            assert_eq!(presents, 1, "{way}, {handler}: one frame on the return");
            let shown = host
                .automation_request(
                    &serde_json::json!({"op": "query", "css": "[data-testid=\"n\"]"}),
                )
                .unwrap();
            assert_eq!(shown["text"], "n 1 20", "{way}, {handler}");
        }
    }
}

#[test]
fn an_answer_of_logic_costs_a_frame_only_for_what_it_changes() {
    let worker = ViewWorker::spawn("test-answer-frames").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, true, CLICKS);
    said(&host);
    for (way, frames, says) in [("send", 0, vec!["reply"]), ("ask", 1, vec![])] {
        assert_eq!(press(&platform, &host, way), (0, 0, vec![]), "{way}");
        let request: serde_json::Value = {
            let log = host.adapter().log.lock().unwrap();
            serde_json::from_str(&log.messages.last().unwrap().1).unwrap()
        };
        let cost = cost(&platform, &host, || {
            deliver(
                &host,
                ConnectionTicket::new(1),
                serde_json::json!({"v":2,"kind":"res","id":request["id"],"ok":true,"result":1}),
            );
        });
        assert_eq!(cost, (frames, frames), "{way}");
        assert_eq!(said(&host), says);
    }
}

/// `nothing` changes nothing; `go` starts what `on` shows.
fn moving(on: &str) -> String {
    format!(
        "function render(){{const on=useLocal(false);return h('page',{{}},\
h('button',{{'data-testid':'nothing',onClick(){{}},style:{{height:20}}}}),\
h('button',{{'data-testid':'go',onClick(){{on.set(true)}},style:{{height:20}}}}),\
on.value?{on}:null)}}"
    )
}

#[test]
fn an_animation_a_handler_starts_runs_on_through_handlers_that_change_nothing() {
    for logic in [false, true] {
        let worker = ViewWorker::spawn("test-event-animation").unwrap();
        let platform = Platform::new(&[&worker]);
        let spinner = format!(
            "h('view',{{style:{{width:20,height:20,backgroundColor:'#ff0000',animation:{SPIN}}}}})"
        );
        let host = page(&platform, &worker, logic, &moving(&spinner));
        click(&host, "go");
        run_frames(&platform, &host, 4);
        let before = presents(&host);
        for _ in 0..10 {
            click(&host, "nothing");
            run_frames(&platform, &host, 3);
        }
        assert!(presents(&host) - before >= 28, "Logic {logic}");
    }
}

#[test]
fn an_animation_that_waits_is_not_forgotten_over_a_handler_that_changes_nothing() {
    let worker = ViewWorker::spawn("test-event-delay").unwrap();
    let platform = Platform::new(&[&worker]);
    let spin = SPIN.replace("\"delayMs\":0", "\"delayMs\":200");
    let spinner = format!(
        "h('view',{{style:{{width:20,height:20,backgroundColor:'#ff0000',animation:{spin}}}}})"
    );
    let host = page(&platform, &worker, false, &moving(&spinner));
    click(&host, "go");
    for _ in 0..4 {
        click(&host, "nothing");
        run_frames(&platform, &host, 1);
    }
    let waiting = presents(&host);
    run_frames(&platform, &host, 30);
    assert!(presents(&host) - waiting >= 15);
}

#[test]
fn a_popover_whose_page_keeps_it_open_hears_every_press_outside_it() {
    let worker = ViewWorker::spawn("test-event-popover").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(
        &platform,
        &worker,
        false,
        "function render(){return h('page',{},h('popover',{id:'menu',open:true,onOpenChange(next){console.log('open '+next)},'data-testid':'menu',style:{width:40,height:20}},h('text',{},'menu')))}",
    );
    said(&host);
    for _ in 0..2 {
        tap(&host, 10.0, 380.0);
        platform.settle(&[&host]);
        run_frames(&platform, &host, 2);
        assert_eq!(said(&host), ["open false"]);
    }
}

#[test]
fn an_animation_that_waits_is_not_forgotten_over_a_handler_that_fails() {
    for fails in ["()=>{throw Error('no')}", "async()=>{throw Error('no')}"] {
        let worker = ViewWorker::spawn("test-event-failure").unwrap();
        let platform = Platform::new(&[&worker]);
        let spin = SPIN.replace("\"delayMs\":0", "\"delayMs\":400");
        let render = format!(
            "function render(){{return h('page',{{}},h('button',{{'data-testid':'fails',onClick:{fails},style:{{height:20}}}}),\
h('view',{{style:{{width:20,height:20,backgroundColor:'#ff0000',animation:{spin}}}}}))}}"
        );
        let host = page(&platform, &worker, false, &render);
        click(&host, "fails");
        run_frames(&platform, &host, 6);
        assert!(host.failure().is_some(), "{fails}");
        let waiting = presents(&host);
        run_frames(&platform, &host, 60);
        assert!(presents(&host) - waiting >= 30, "{fails}");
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

/// While a frame waits for the display and none may be made ahead of it, no frame runs the input.
#[test]
fn input_that_no_frame_ran_draws_what_it_left() {
    for (way, frames) in [("nothing", 0), ("draw", 1), ("set", 1), ("reveal", 1)] {
        let worker = ViewWorker::spawn("test-input-alone").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = page(&platform, &worker, false, CLICKS);
        host.disable_frames_ahead();
        let before = presents(&host);
        click(&host, "set");
        drain(&platform);
        assert_eq!(presents(&host), before);
        click(&host, way);
        drain(&platform);
        run_frames(&platform, &host, 6);
        let after = presents(&host) - before;
        assert!(
            after > frames && (frames > 0 || after == 1),
            "{way}: {after}"
        );
    }
}

/// Two things count on the frame that is on its way. One started for input may end unbuilt.
#[test]
fn a_frame_that_ends_unbuilt_leaves_nobody_waiting() {
    let worker = ViewWorker::spawn("test-unbuilt-frame").unwrap();
    let platform = Platform::new(&[&worker]);
    let spin = SPIN.replace("\"delayMs\":0", "\"delayMs\":200");
    let spinner = format!(
        "h('view',{{style:{{width:20,height:20,backgroundColor:'#ff0000',animation:{spin}}}}})"
    );
    let host = page(&platform, &worker, false, &moving(&spinner));

    // A new target of the same size, which a frame on its way would fill.
    let before = presents(&host);
    click(&host, "nothing");
    host.surface_changed();
    platform.settle(&[&host]);
    assert_eq!(presents(&host) - before, 1, "the new target stays empty");

    // Another look, which a frame started for the click is the first to see.
    let before = presents(&host);
    if let Some(environment) = host.adapter().environment.lock().unwrap().as_mut() {
        environment.value.appearance = crate::protocol::env::Appearance::Dark;
    }
    click(&host, "nothing");
    platform.settle(&[&host]);
    assert!(presents(&host) > before, "the old look stays");

    // The wakeup of an animation, whose delay comes back while the click runs.
    click(&host, "go");
    let shown = presents(&host);
    while presents(&host) == shown {
        drain(&platform);
        if std::mem::take(&mut host.adapter().log.lock().unwrap().vsync) {
            host.vsync();
        }
    }
    click(&host, "nothing");
    let waiting = presents(&host);
    run_frames(&platform, &host, 30);
    assert!(
        presents(&host) - waiting >= 15,
        "the animation waits for ever"
    );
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

/// `fails` sets a cell and rejects; the text shows it beside what Logic last sent.
const FAILS: &str = "function render({data}){const n=useLocal(0);return h('view',{},\
h('button',{'data-testid':'fails',onClick:async()=>{n.set(n.value+1);throw Error('no')},style:{height:20}}),\
h('button',{'data-testid':'nothing',onClick(){},style:{height:20}}),h('text',{},`n ${n.value} ${data?.word}`))}";

/// Waits until `worker` has run what it holds; what that posted stays unheard.
fn worked(worker: &ViewWorker) {
    let (done, wait) = channel();
    worker.run_background(move |_| {
        let _ = done.send(());
    });
    wait.recv_timeout(Duration::from_secs(30)).unwrap();
}

#[test]
fn a_failure_goes_with_the_render_after_the_one_that_shows_what_it_left() {
    let worker = ViewWorker::spawn("test-failure-goes").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, true, FAILS);
    // A frame has passed its input, so the click runs by itself.
    host.redraw();
    worked(&worker);
    click(&host, "fails");
    drain(&platform);
    assert!(host.failure().is_some());
    // Logic answers while the frame that shows the click waits for the display.
    let state = serde_json::json!({"v":2,"kind":"state.snapshot","rev":1,"state":{"word":"hi"}});
    deliver(&host, ConnectionTicket::new(1), state);
    drain(&platform);
    run_frames(&platform, &host, 10);
    assert_eq!(last(&host), ["n 1 hi"]);
    assert!(host.failure().is_none(), "the page was drawn anew since");
}

#[test]
fn a_failure_stays_when_newer_input_replaces_the_frame_that_showed_what_it_left() {
    let worker = ViewWorker::spawn("test-failure-stays").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, false, FAILS);
    // A frame waits for the display; the click's own is made ahead, behind it.
    host.redraw();
    drain(&platform);
    click(&host, "fails");
    worked(&worker);
    click(&host, "nothing");
    drain(&platform);
    run_frames(&platform, &host, 10);
    assert_eq!(last(&host), ["n 1 undefined"]);
    assert!(host.failure().is_some());
}

/// A timer that changes nothing on the page but asks Logic after an `await` has its request sent.
#[test]
fn what_a_timer_asks_of_logic_is_sent_without_a_frame() {
    let worker = ViewWorker::spawn("test-timer-request").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = "function render({actions}){useEvery(200,async()=>{await null;actions?.go?.()});return h('text',{},'x')}";
    let host = page(&platform, &worker, true, render);
    let sent = || {
        let log = host.adapter().log.lock().unwrap();
        let go = |(_, message): &&(_, String)| message.contains("\"go\"");
        log.messages.iter().filter(go).count()
    };
    let before = (sent(), presents(&host));
    run_frames(&platform, &host, 14);
    assert_eq!((sent(), presents(&host)), (before.0 + 1, before.1));
}
