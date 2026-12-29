//! Listed keys that the page lets pass, and what is typed behind a key the page took.
use super::editor_keys::Bench;
use super::*;
use crate::interaction::view::Key;

/// An outline: the block with the caret is an editor, the others text. Enter adds a block and
/// goes to it, Backspace at the start joins it with the first.
const BLOCKS: &str = "function render(){const n=useLocal(1),at=useLocal(0);return h('page',{},Array.from({length:n.value},(_,i)=>i!==at.value?h('text',{key:'t'+i},'B'+i):h('textarea',{key:'b'+i,'data-testid':'b'+i,value:'','aria-label':'B'+i,autoFocus:true,keys:{Enter(e){e.preventDefault();at.set(n.value);n.set(n.value+1)},Backspace(e){e.preventDefault();at.set(0);n.set(1)}}})))}";

fn open(name: &'static str, page: &str) -> Bench {
    let bench = Bench::with(name, page);
    // A page that loads lets go of what an earlier one held.
    bench.host.adapter().log.lock().unwrap().holds.clear();
    bench
}

fn holds(bench: &Bench) -> Vec<Hold> {
    let log = bench.host.adapter().log.lock().unwrap();
    log.holds.iter().map(|(hold, _)| *hold).collect()
}

/// Whether the platform was last asked to focus the editor `id`.
fn asked(bench: &Bench, id: &str) -> bool {
    let snapshot = bench.host.snapshot().unwrap();
    let log = bench.host.adapter().log.lock().unwrap();
    matches!(log.editors.last(), Some(Dispatch::Editor { node, .. })
        if snapshot.frame.nodes[*node].test_id == id)
}

/// The editor focused in the last frame the platform had taken at each hold.
fn focused_at(bench: &Bench) -> Vec<(Hold, Option<String>)> {
    let log = bench.host.adapter().log.lock().unwrap();
    log.holds
        .iter()
        .map(|(hold, frames)| (*hold, log.reconciled[frames - 1].clone()))
        .collect()
}

fn node(bench: &Bench, id: &str) -> serde_json::Value {
    let snapshot: serde_json::Value =
        serde_json::from_str(bench.host.snapshot().unwrap().json()).unwrap();
    let nodes = snapshot["nodes"].as_array().unwrap();
    nodes
        .iter()
        .find(|node| node["testId"] == id)
        .unwrap()
        .clone()
}

fn caret(bench: &Bench, id: &str) -> u64 {
    node(bench, id)["input"]["edit"]["selection"][1]
        .as_u64()
        .unwrap()
}

fn focused(bench: &Bench, id: &str) -> bool {
    node(bench, id)["input"]["editToken"].as_u64().is_some()
}

#[test]
fn input_behind_a_key_goes_on_once_the_editor_its_handler_made_is_connected() {
    let bench = open("test-hold-split", BLOCKS);
    let first = node(&bench, "b0")["identity"].as_str().unwrap().to_owned();
    assert!(bench.key(Key::Activate));
    let second = node(&bench, "b1")["identity"].as_str().unwrap().to_owned();
    assert_eq!(
        focused_at(&bench),
        [
            (Hold::Begin, Some(first.clone())),
            (Hold::End, Some(second.clone()))
        ]
    );
    // A keyboard's own Backspace, which no key event brings.
    let (identity, token) = bench.focus("b1");
    let back = serde_json::json!({"op":"move","unit":"character","toward":"back","act":"delete"});
    bench.ask(serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":[back]}));
    bench.settle();
    assert_eq!(
        focused_at(&bench)[2..],
        [
            (Hold::Begin, Some(second)),
            (Hold::End, Some(first.clone()))
        ],
        "the joined block has the caret again"
    );
    assert!(bench.key(Key::Activate));
    assert!(bench.key(Key::Backspace));
    assert_eq!(focused_at(&bench)[7..], [(Hold::End, Some(first))]);
}

#[test]
fn typing_behind_the_keyboard_s_return_resumes_in_the_new_block() {
    use serde_json::json;
    let bench = open("test-hold-return-key", BLOCKS);
    let (identity, token) = bench.focus("b0");
    bench.ask(json!({"op":"edit","identity":identity,"token":token,"submit":true,"edits":[]}));
    bench.settle();
    let next = node(&bench, "b1");
    assert_eq!(
        focused_at(&bench),
        [
            (Hold::Begin, identity.as_str().map(str::to_owned)),
            (Hold::End, next["identity"].as_str().map(str::to_owned)),
        ]
    );
    let reply = bench.ask(
        json!({"op":"edit","identity":next["identity"],"token":next["input"]["editToken"],
        "submit":false,"edits":[super::editor_refusal::typed("x")]}),
    );
    assert_eq!(reply["state"]["text"], "x");
}

#[test]
fn input_behind_a_key_waits_for_an_editor_that_was_there_all_along() {
    let page = "function render(){const next=useEditor();return h('page',{},h('textarea',{'data-testid':'a',value:'',autoFocus:true,'aria-label':'A',keys:{Enter(e){e.preventDefault();next.focus()}}}),h('textarea',{'data-testid':'b',value:'',ref:next,'aria-label':'B'}))}";
    let bench = open("test-hold-focus", page);
    assert!(bench.key(Key::Activate));
    let next = node(&bench, "b")["identity"].as_str().unwrap().to_owned();
    assert_eq!(focused_at(&bench)[1..], [(Hold::End, Some(next))]);
}

#[test]
fn input_behind_a_command_waits_for_the_editor_its_handler_leads_to() {
    for (name, op, handlers) in [
        ("test-hold-undo", "undo", "onUndo:go,onRedo:go"),
        ("test-hold-cut", "cut", "onCut:go"),
        ("test-hold-all", "selectAll", "onSelectAll:go"),
    ] {
        let page = format!(
            "function render(){{const next=useEditor();const go=e=>{{e.preventDefault();next.focus()}};return h('page',{{}},h('textarea',{{'data-testid':'a',value:'x',autoFocus:true,'aria-label':'A',{handlers}}}),h('textarea',{{'data-testid':'b',value:'',ref:next,'aria-label':'B'}}))}}"
        );
        let bench = open(name, &page);
        let (identity, token) = bench.focus("a");
        bench.ask(serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":[{"op":op}]}));
        bench.settle();
        let next = node(&bench, "b")["identity"].as_str().unwrap().to_owned();
        assert_eq!(focused_at(&bench)[1..], [(Hold::End, Some(next))], "{op}");
    }
}

#[test]
fn input_behind_return_waits_where_submitting_may_move_the_focus() {
    let page = "function render(){const next=useEditor();return h('page',{},h('input',{'data-testid':'a',value:'',autoFocus:true,'aria-label':'A',onSubmit(){next.focus()}}),h('input',{'data-testid':'b',value:'',ref:next,'aria-label':'B'}))}";
    let bench = open("test-hold-submit", page);
    let (identity, token) = bench.focus("a");
    let submit = |identity: &serde_json::Value, token: &serde_json::Value| {
        bench.ask(serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":true,"edits":[]}));
        bench.settle();
    };
    submit(&identity, &token);
    let next = node(&bench, "b")["identity"].as_str().unwrap().to_owned();
    assert_eq!(focused_at(&bench)[1..], [(Hold::End, Some(next))]);
    let (identity, token) = bench.focus("b");
    submit(&identity, &token);
    assert_eq!(holds(&bench).len(), 2, "nobody hears this one's Return");
}

#[test]
fn an_action_waits_for_enter_even_without_a_submit_handler() {
    let page = r#"function render(){
        const log=useLocal('');
        return h('page',{},
            h('input',{'data-testid':'a','aria-label':'A',enterKeyHint:'next',keys:{Enter(){log.set('next')}}}),
            h('input',{'data-testid':'b','aria-label':'B',enterKeyHint:'previous',keys:{Enter(e){log.set('stay');e.preventDefault()}}}),
            h('text',{'data-testid':'log'},log.value||'-'))
    }"#;
    let bench = open("test-action-direction", page);
    let (identity, token) = bench.focus("a");
    let reply = bench.ask(
        serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":true,"edits":[]}),
    );
    bench.settle();
    assert_eq!(bench.text("log"), "next");
    assert_eq!(reply["movedTo"], node(&bench, "b")["identity"]);
    bench.ask(serde_json::json!({"op":"edit","identity":reply["movedTo"],"token":reply["token"],"submit":false,"edits":[{"op":"returnKey"}]}));
    bench.settle();
    assert_eq!(bench.text("log"), "stay");
    assert!(focused(&bench, "b"));
    assert_eq!(
        holds(&bench),
        [Hold::Begin, Hold::End, Hold::Begin, Hold::End]
    );
}

#[test]
fn typing_and_keys_nobody_takes_wait_for_nothing() {
    let bench = open("test-hold-none", BLOCKS);
    let (identity, token) = bench.focus("b0");
    bench.ask(
        serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
        "edits":[{"op":"replace","text":"ab","cursor":1,"composing":false},
                 {"op":"move","unit":"character","toward":"back","act":"move"}]}),
    );
    assert!(!bench.key(Key::Up));
    assert!(!bench.key(Key::Left));
    assert!(!bench.key(Key::Backspace), "not at the start: the editor's");
    assert_eq!(holds(&bench), []);
}

/// Runs what the worker and the main thread have, without a vsync; the page asks for one maybe.
fn pump(bench: &Bench) {
    let (done, wait) = channel();
    bench.platform.workers[0].run_background(move |_| {
        let _ = done.send(());
    });
    wait.recv_timeout(Duration::from_secs(30)).unwrap();
    while let Ok(task) = bench.platform.tasks.try_recv() {
        task();
    }
}

#[test]
fn input_waits_past_a_second_for_a_handler_that_still_runs() {
    let bench = open("test-hold-slow", BLOCKS);
    assert!(bench.host.editor_key(Key::Activate));
    for _ in 0..3 {
        bench.platform.advance(Duration::from_secs(1));
        assert_eq!(holds(&bench), [Hold::Begin]);
    }
    bench.settle();
    let second = node(&bench, "b1")["identity"].as_str().unwrap().to_owned();
    assert_eq!(focused_at(&bench)[1..], [(Hold::End, Some(second))]);
}

#[test]
fn input_waits_past_a_second_for_the_frame_being_built() {
    let bench = open("test-hold-build", BLOCKS);
    // A frame waits to be shown, so the handler runs by itself and its frame is built after it.
    bench.host.disable_frames_ahead();
    bench.host.request_frame();
    pump(&bench);
    pump(&bench);
    let (began, building) = channel();
    let (go, gate) = channel();
    *bench.host.adapter().build_gate.lock().unwrap() = Some((began, gate));
    assert!(bench.host.editor_key(Key::Activate));
    while building.try_recv().is_err() {
        if let Ok(task) = bench.platform.tasks.recv_timeout(Duration::from_millis(1)) {
            task();
        }
        if std::mem::take(&mut bench.host.adapter().log.lock().unwrap().vsync) {
            bench.host.vsync();
        }
    }
    while let Ok(task) = bench.platform.tasks.try_recv() {
        task();
    }
    for _ in 0..3 {
        bench.platform.advance(Duration::from_secs(1));
        assert_eq!(holds(&bench), [Hold::Begin]);
    }
    go.send(()).unwrap();
    bench.settle();
    let second = node(&bench, "b1")["identity"].as_str().unwrap().to_owned();
    assert_eq!(focused_at(&bench)[1..], [(Hold::End, Some(second))]);
}

#[test]
fn input_waits_two_idle_seconds_in_a_row_for_a_frame_that_never_shows() {
    let bench = open("test-hold-limit", BLOCKS);
    // The first second ends while the handler has not reported back.
    assert!(bench.host.editor_key(Key::Activate));
    bench.platform.advance(Duration::from_secs(1));
    for _ in 0..3 {
        pump(&bench);
    }
    bench.platform.advance(Duration::from_secs(1));
    assert_eq!(holds(&bench), [Hold::Begin], "one idle second");
    bench.platform.advance(Duration::from_millis(999));
    assert_eq!(holds(&bench), [Hold::Begin]);
    bench.platform.advance(Duration::from_millis(1));
    assert_eq!(holds(&bench), [Hold::Begin, Hold::End]);
    bench.settle();
    assert_eq!(
        holds(&bench),
        [Hold::Begin, Hold::End],
        "the late frame ends nothing"
    );
}

#[test]
fn select_all_behind_an_unanswered_deletion_takes_what_is_left() {
    let page = "function render(){const v=useLocal('abc');return h('page',{},h('textarea',{'data-testid':'q',bind:v,autoFocus:true,'aria-label':'Q'}),h('text',{'data-testid':'log'},v.value||'-'))}";
    let bench = open("test-select-all", page);
    let (identity, token) = bench.focus("q");
    for edit in [
        serde_json::json!({"op":"move","unit":"character","toward":"back","act":"delete"}),
        serde_json::json!({"op":"selectAll"}),
        serde_json::json!({"op":"replace","text":"x","cursor":1,"composing":false}),
    ] {
        let request = serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":[edit]});
        bench.host.input(request.to_string(), |_| {});
    }
    bench.settle();
    assert_eq!(bench.text("log"), "x");
    assert!(focused(&bench, "q"));
}

#[test]
fn a_key_s_handler_hears_the_letter_typed_before_it_though_a_frame_was_queued_first() {
    let page = "function render(){const v=useLocal(''),sent=useLocal('');return h('page',{},h('textarea',{'data-testid':'q',bind:v,autoFocus:true,'aria-label':'Q',keys:{Enter(e){e.preventDefault();sent.set(v.value);v.set('')}}}),h('text',{'data-testid':'sent'},sent.value||'-'))}";
    let bench = open("test-key-order", page);
    let (identity, token) = bench.focus("q");
    let letter = |text: &str| {
        let request = serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
            "edits":[{"op":"replace","text":text,"cursor":1,"composing":false}]});
        bench.host.input(request.to_string(), |_| {});
    };
    letter("hell");
    bench.settle();
    // The worker is busy while a frame, the letter and the key arrive.
    let (go, busy) = channel();
    bench.platform.workers[0].run(move |_| {
        let _ = busy.recv_timeout(Duration::from_secs(30));
    });
    bench.host.request_frame();
    while let Ok(task) = bench.platform.tasks.try_recv() {
        task();
    }
    if std::mem::take(&mut bench.host.adapter().log.lock().unwrap().vsync) {
        bench.host.vsync();
    }
    letter("o");
    assert!(bench.host.editor_key(Key::Activate));
    go.send(()).unwrap();
    bench.settle();
    assert_eq!(bench.text("sent"), "hello");
    assert_eq!(node(&bench, "q")["input"]["value"], "");
}

#[test]
fn a_page_that_leaves_the_screen_forgets_what_waits() {
    let bench = open("test-hold-hidden", BLOCKS);
    assert!(bench.host.editor_key(Key::Activate));
    bench.host.set_visible(false);
    bench.settle();
    assert_eq!(holds(&bench), [Hold::Begin, Hold::Drop]);
}

/// A field that lists keys and lets every one but `Mod+K` pass, beside one that lists none.
const PASSES: &str = "function render(){const log=useLocal('');const say=s=>log.set(log.value+s+' ');useKeyCommand('Mod+B',()=>say('bold'));useKeyCommand('Mod+K',()=>say('link'));const v=useLocal('abcd\\nabcd\\nabcd');const pass={};for(const k of ['ArrowUp','ArrowDown','Tab','Escape','Mod+B'])pass[k]=()=>{};return h('page',{},h('textarea',{'data-testid':'q',bind:v,autoFocus:true,'aria-label':'Q',keys:{...pass,'Mod+K'(e){e.preventDefault()}}}),h('input',{'data-testid':'next',value:'','aria-label':'Next'}),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn a_listed_key_let_pass_does_what_it_does_unlisted_and_a_prevented_one_nothing() {
    let bench = open("test-hold-pass", PASSES);
    assert_eq!(caret(&bench, "q"), 14);
    assert!(bench.key(Key::Up));
    assert_eq!(caret(&bench, "q"), 9, "one line up, not to the start");
    assert!(bench.key(Key::Down));
    assert_eq!(caret(&bench, "q"), 14);
    assert!(bench.key(Key::Mod('B')));
    assert!(bench.key(Key::Mod('K')));
    assert_eq!(bench.text("log"), "bold ");
    assert!(bench.key(Key::Escape));
    let left = bench.host.adapter().log.lock().unwrap().keys_left.clone();
    assert_eq!(left, [Key::Escape], "nothing open here: the platform's");
    assert!(bench.key(Key::Tab));
    assert!(asked(&bench, "next"), "Tab moves on");
}

#[test]
fn a_held_chord_let_pass_runs_its_command_once() {
    let bench = open("test-hold-chord", PASSES);
    for repeat in [false, true, true] {
        let taken = bench.host.editor_key_repeating(Key::Mod('B'), Some(repeat));
        assert!(taken);
        bench.settle();
    }
    assert_eq!(bench.text("log"), "bold ");
}

#[test]
fn a_tab_let_pass_at_the_last_control_goes_round_to_the_first_as_unlisted() {
    for keys in ["", ",keys:{Tab(){}}"] {
        let page = format!(
            "function render(){{return h('page',{{}},h('input',{{'data-testid':'first',value:'','aria-label':'A'}}),h('input',{{'data-testid':'q',value:'',autoFocus:true,'aria-label':'Q'{keys}}}))}}"
        );
        let bench = open("test-hold-tab", &page);
        if keys.is_empty() {
            assert!(!bench.key(Key::Tab), "the platform's to send on");
            bench.host.key(Key::Tab, false, false);
            bench.settle();
        } else {
            assert!(bench.key(Key::Tab));
        }
        assert!(asked(&bench, "first"), "{keys}");
        assert_eq!(bench.host.adapter().log.lock().unwrap().keys_left, []);
    }
}

/// A field with lines to scroll over a short one, in a page longer than the screen.
const SCROLLS: &str = "function render(){const a=useLocal(Array.from({length:40},(_,i)=>'line '+i).join('\\n')),b=useLocal('short');return h('scroll',{style:{height:400}},h('textarea',{'data-testid':'long',bind:a,'aria-label':'A',style:{height:100}}),h('textarea',{'data-testid':'short',bind:b,'aria-label':'B',style:{height:100}}),h('view',{style:{height:2000}}))}";

#[test]
fn a_scroll_key_scrolls_the_editor_or_else_what_is_around_it_and_leaves_the_caret() {
    let bench = open("test-hold-scroll", SCROLLS);
    let (identity, token) = bench.focus("long");
    let text = |id: &str| {
        node(&bench, id)["input"]["scrollOffset"][1]
            .as_f64()
            .unwrap()
    };
    let top = |id: &str| node(&bench, id)["bounds"][1].as_f64().unwrap();
    let (at, low, page) = (caret(&bench, "long"), text("long"), top("short"));
    assert!(low > 0.0, "the caret at the end is in view");
    assert!(bench.key(Key::PageUp));
    assert!(text("long") < low);
    assert_eq!(caret(&bench, "long"), at);
    assert_eq!(top("short"), page, "the page around it stays");
    let moved = serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,
        "edits":[{"op":"move","unit":"character","toward":"back","act":"move"}]});
    bench.ask(moved);
    bench.settle();
    assert_eq!(text("long"), low, "a caret key brings the caret back");

    bench.focus("short");
    let (at, before) = (caret(&bench, "short"), top("short"));
    assert!(bench.key(Key::PageDown));
    assert!(
        top("short") < before,
        "no room of its own: the page scrolls"
    );
    assert_eq!(caret(&bench, "short"), at);
    if Key::APPLE {
        assert!(bench.key(Key::Home));
        assert_eq!(top("short"), page);
    }
}

/// Enter gives the focus to a button.
const ASKS: &str = "function render(){const log=useLocal(''),go=useElement();return h('page',{},h('textarea',{'data-testid':'q',value:'',autoFocus:true,'aria-label':'Q',keys:{Enter(e){e.preventDefault();go.focus()}}}),h('button',{ref:go,onClick(){log.set(log.value+'pressed ')}},'Delete'),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn enter_still_held_does_not_press_the_button_its_handler_focused() {
    let bench = open("test-hold-repeat-press", ASKS);
    assert!(bench.key(Key::Activate));
    assert!(!focused(&bench, "q"));
    for repeat in [true, true] {
        bench.host.key(Key::Activate, false, repeat);
        bench.settle();
    }
    assert_eq!(bench.text("log"), "-");
    bench.host.key(Key::Activate, false, false);
    bench.settle();
    assert_eq!(bench.text("log"), "pressed ", "a fresh press does");
}

/// Prints how long a caret key takes to answer in a long wrapped text; run it by name.
#[test]
#[ignore]
fn time_a_caret_key_in_a_long_text() {
    let page = "function render(){const v=useLocal('word '.repeat(2000));return h('page',{},h('textarea',{'data-testid':'q',bind:v,autoFocus:true,'aria-label':'Q',style:{height:300}}))}";
    let bench = open("test-hold-time", page);
    let (identity, token) = bench.focus("q");
    let run = |edits: serde_json::Value| {
        let request = serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":edits});
        let (tx, rx) = channel();
        let started = Instant::now();
        bench.host.input(request.to_string(), move |reply| {
            let _ = tx.send((reply.is_some(), Instant::now()));
        });
        let answered = loop {
            if let Ok(answer) = rx.try_recv() {
                break answer;
            }
            if let Ok(task) = bench.platform.tasks.recv_timeout(Duration::from_millis(1)) {
                task();
            }
        };
        assert!(answered.0);
        let taken = answered.1 - started;
        bench.settle();
        taken
    };
    let up = serde_json::json!({"op":"move","unit":"line","toward":"back","act":"move"});
    let letter = serde_json::json!({"op":"replace","text":"x","cursor":1,"composing":false});
    let mut drawn: Vec<_> = (0..20).map(|_| run(serde_json::json!([up]))).collect();
    let mut newer: Vec<_> = (0..20)
        .map(|_| run(serde_json::json!([letter, up])))
        .collect();
    drawn.sort();
    newer.sort();
    println!(
        "drawn layout: median {:?}, worst {:?}",
        drawn[10], drawn[19]
    );
    println!(
        "laid out anew: median {:?}, worst {:?}",
        newer[10], newer[19]
    );
}
