//! An end-anchored `<List>` through the whole host loop: the reader scrolling while a held frame
//! is in flight, glides beside an animation and cut short, a reveal in the turn that moves the
//! list, and automation scrolling a list that sits below the fold.
use super::*;
use crate::interaction::view::{Wheel, WheelPhase};

/// Thirty 40 pt rows in a 120 pt List under a row of buttons; `spin` keeps an animation running.
fn page(spin: bool) -> String {
    format!(
        "function render(){{const list=useList(),rows=useLocal(Array.from({{length:30}},(_,i)=>({{k:'r'+i,h:40}})));const items=rows.value;const b=(id,f)=>h('button',{{'data-testid':id,onClick:f,style:{{width:16,height:16}}}},'');return h('page',{{}},h('view',{{style:{{flexDirection:'row',height:16}}}},b('grow',()=>{{const l=items.length-1;rows.set([...items.slice(0,l),{{...items[l],h:items[l].h+200}}])}}),b('top',()=>list.scrollToIndex(0,{{durationMs:300}})),b('end',()=>list.scrollToEnd()),b('reveal',()=>{{list.scrollToEnd();reveal('r25')}}),b('above',()=>rows.set(items.map((r,i)=>i===18||i===26?{{...r,h:r.h+100}}:r)))),{spin}h(List,{{'data-testid':'list',items,getKey:r=>r.k,anchor:'end',ref:list,style:{{height:120}},renderItem:r=>h('view',{{id:r.k,'data-testid':r.k,style:{{height:r.h}}}})}}))}}",
        spin = if spin {
            format!("h('view',{{style:{{width:10,height:10,animation:{SPIN}}}}}),")
        } else {
            String::new()
        }
    )
}

fn open(name: &str, spin: bool) -> (Arc<ViewWorker>, Platform, ViewHost<Fake>) {
    let worker = ViewWorker::spawn(name).unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(&worker, &source(&page(spin)), false);
    host.set_visible(true);
    run_frames(&platform, &host, 4);
    (worker, platform, host)
}

/// The List's offset and the offset of its end, as last presented.
fn list(host: &ViewHost<Fake>) -> (f32, f32) {
    let snapshot = host.snapshot().unwrap();
    let scroll = snapshot
        .frame
        .nodes
        .iter()
        .find(|n| &*n.test_id == "list")
        .and_then(|n| n.scroll.clone())
        .unwrap();
    (scroll.offset, scroll.max_offset.max(0.0))
}

fn press(host: &ViewHost<Fake>, id: &str) {
    host.automation_request(&serde_json::json!({"op": "act", "css": format!("[data-testid=\"{id}\"]"), "action": {"kind": "click"}}))
        .unwrap();
}

fn in_viewport(host: &ViewHost<Fake>, id: &str) -> bool {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap()["inViewport"]
        .as_bool()
        .unwrap_or(false)
}

/// The reader's precise wheel over the List, in device pixels; a positive `dy` scrolls up.
pub(super) fn wheel(host: &ViewHost<Fake>, dy: f32) {
    let node = host
        .automation_request(&serde_json::json!({"op": "query", "css": "[data-testid=\"list\"]"}))
        .unwrap();
    let r = |key: &str| node["rect"][key].as_f64().unwrap() as f32;
    host.wheel(Wheel {
        x: (r("left") + r("width") / 2.0) * 2.0,
        y: (r("top") + r("height") / 2.0) * 2.0,
        dx: 0.0,
        dy,
        precise: true,
        phase: WheelPhase::Changed,
        modifiers: Default::default(),
        touchpad_pinch: false,
    });
}

/// Where a row's top is on the page, as last presented.
fn row_top(host: &ViewHost<Fake>, id: &str) -> f32 {
    let snapshot = host.snapshot().unwrap();
    snapshot
        .frame
        .nodes
        .iter()
        .find(|n| &*n.test_id == id)
        .map(|n| n.bounds[1])
        .unwrap_or_else(|| panic!("{id} is not laid out"))
}

/// Posted work without a vsync: a frame waits to present.
fn pump(platform: &Platform) {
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

/// The reader wheels up over the List, in device pixels, while the frame that held the grown
/// end waits: the rows above did not move, so neither does where the reader put the list.
#[test]
fn the_reader_scrolling_while_a_held_frame_waits_keeps_their_place() {
    for spin in [false, true] {
        let place = |grow: bool| {
            let (_worker, platform, host) = open("test-hold-reader", spin);
            let (offset, end) = list(&host);
            assert!((offset - end).abs() < 0.5, "it opens at its end");
            if grow {
                press(&host, "grow");
                pump(&platform);
            }
            let node = host
                .automation_request(
                    &serde_json::json!({"op": "query", "css": "[data-testid=\"list\"]"}),
                )
                .unwrap();
            let r = |key: &str| node["rect"][key].as_f64().unwrap() as f32;
            host.wheel(Wheel {
                x: (r("left") + r("width") / 2.0) * 2.0,
                y: (r("top") + r("height") / 2.0) * 2.0,
                dx: 0.0,
                dy: 100.0,
                precise: true,
                phase: WheelPhase::Changed,
                modifiers: Default::default(),
                touchpad_pinch: false,
            });
            run_frames(&platform, &host, 8);
            let (offset, max) = list(&host);
            assert!(
                offset < max - 1.0,
                "spin {spin}: the reader scrolled up from {end}: at {offset} of {max}"
            );
            row_top(&host, "r27")
        };
        assert_eq!(place(true), place(false), "spin {spin}: the reader's row");
    }
}

/// A glide starts and lands beside a running animation.
#[test]
fn a_glide_beside_an_animation_lands() {
    let (_worker, platform, host) = open("test-hold-glide-spin", true);
    press(&host, "top");
    run_frames(&platform, &host, 40);
    let (offset, _) = list(&host);
    assert!(offset < 0.5, "at {offset}");
}

/// An instant jump to the end cuts a glide short: the list stays at the end.
#[test]
fn a_jump_during_a_glide_ends_it() {
    let (_worker, platform, host) = open("test-hold-glide-jump", false);
    press(&host, "top");
    run_frames(&platform, &host, 4);
    let (offset, end) = list(&host);
    assert!(
        offset < end - 1.0,
        "the glide is under way: {offset} of {end}"
    );
    press(&host, "end");
    run_frames(&platform, &host, 40);
    let (offset, end) = list(&host);
    assert!((offset - end).abs() < 0.5, "at {offset} of {end}");
}

/// A handler moves the list to its end and reveals a row above it: the reveal, last, shows.
#[test]
fn a_reveal_in_the_turn_that_moves_the_list_shows() {
    let (_worker, platform, host) = open("test-hold-reveal-move", false);
    assert!(!in_viewport(&host, "r25"));
    press(&host, "reveal");
    run_frames(&platform, &host, 8);
    assert!(in_viewport(&host, "r25"), "at {:?}", list(&host));
}

/// Automation scrolls a row of a List below the fold of an outer scroll into view: the outer
/// scroll moved for the reader, so its edge says so.
#[test]
fn automation_scrolling_a_list_below_the_fold_is_the_readers_scroll() {
    let worker = ViewWorker::spawn("test-hold-automation").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(
        &worker,
        &source("function render(){const reasons=useLocal('');const items=Array.from({length:50},(_,i)=>i);return h('page',{},h('text',{'data-testid':'reasons'},reasons.value),h('scroll',{style:{height:150},scrollEdgeAction:e=>reasons.set(reasons.value+e.edge+':'+e.reason+' ')},h('view',{style:{height:400}}),h(List,{items,getKey:i=>'r'+i,style:{height:100},renderItem:i=>h('view',{'data-testid':'r'+i,style:{height:30}})})))}"),
        false,
    );
    host.adapter()
        .environment
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .value
        .reduced_motion = Some(true);
    host.set_visible(true);
    platform.settle(&[&host]);
    let row = "[data-testid=\"r40\"]";
    let query = |css: &str| {
        host.automation_request(&serde_json::json!({"op":"query","css":css}))
            .unwrap()
    };
    assert_eq!(query(row)["exists"], false);
    platform.settle(&[&host]);
    for _ in 0..6 {
        if query(row)["inViewport"] == true {
            break;
        }
        let _ = host.automation_request(
            &serde_json::json!({"op":"act","css":row,"action":{"kind":"scroll"}}),
        );
        host.request_frame();
        platform.settle(&[&host]);
    }
    assert_eq!(query(row)["inViewport"], true, "{}", query(row));
    let reasons = query("[data-testid=\"reasons\"]")["text"].clone();
    assert!(
        reasons.as_str().is_some_and(|r| r.contains(":scroll")),
        "{reasons}"
    );
}

/// The reader wheels up while a frame waits that both holds the end and grew rows above where
/// they land: the rows below the grown ones end where the wheel alone would put them.
#[test]
fn the_reader_scrolling_while_a_held_frame_measures_rows_above_keeps_their_row() {
    let place = |grow: bool| {
        let (_worker, platform, host) = open("test-hold-measured", true);
        wheel(&host, 600.0);
        run_frames(&platform, &host, 8);
        let shown = list(&host);
        // Back to the bottom: the List rests at its end again.
        wheel(&host, -5000.0);
        run_frames(&platform, &host, 8);
        let (offset, end) = list(&host);
        assert!((offset - end).abs() < 0.5, "back at the end from {shown:?}");
        if grow {
            press(&host, "above");
            pump(&platform);
        }
        wheel(&host, 300.0);
        run_frames(&platform, &host, 8);
        row_top(&host, "r27")
    };
    let alone = place(false);
    let grown = place(true);
    assert_eq!(grown, alone, "the reader's row");
}

/// The page jumps to the end, and the reader's wheel lands before that frame shows: the jump,
/// asked for first, wins.
#[test]
fn a_jump_wins_over_a_wheel_before_it_shows() {
    let (_worker, platform, host) = open("test-hold-jump-wheel", true);
    wheel(&host, 600.0);
    run_frames(&platform, &host, 8);
    let (offset, end) = list(&host);
    assert!(offset < end - 100.0, "away from the end: {offset} of {end}");
    press(&host, "end");
    pump(&platform);
    wheel(&host, 100.0);
    run_frames(&platform, &host, 8);
    let (offset, end) = list(&host);
    assert!((offset - end).abs() < 0.5, "at {offset} of {end}");
}

/// Away from the end, rows above grow in a frame and the one prepared behind it while the
/// reader wheels before either shows: the row below the grown one ends where the wheel alone
/// would put it.
#[test]
fn a_pipelined_pair_shifts_the_readers_scroll_once() {
    let place = |grow: bool| {
        let (_worker, platform, host) = open("test-hold-pipelined", true);
        wheel(&host, 600.0);
        run_frames(&platform, &host, 8);
        if grow {
            press(&host, "above");
            pump(&platform);
            pump(&platform);
        }
        wheel(&host, 100.0);
        run_frames(&platform, &host, 8);
        row_top(&host, "r19")
    };
    let alone = place(false);
    let grown = place(true);
    assert_eq!(grown, alone, "the reader's row");
}
