//! The text menu a finger asks an editor for: a tap on the caret, a double tap, a long press.
use super::editor_keys::Bench;
use super::*;
use crate::session::host::MenuAction::{self, Paste, SelectAll};

const PAGE: &str = "function render(){const a=useLocal('hi'),b=useLocal('hi'),c=useLocal('');const style={width:100,height:60,fontSize:16};return h('page',{},h('input',{'data-testid':'line',bind:a,style}),h('textarea',{'data-testid':'lines',bind:b,style}),h('input',{'data-testid':'empty',bind:c,style}))}";

/// Points in an editor: at the text's start, on it, and right of it where its end is meant.
const START: f32 = 1.0;
const WORD: f32 = 16.0;
const BLANK: f32 = 90.0;

impl Bench {
    fn at(&self, id: &str, x: f32) -> [f32; 2] {
        let snapshot = self.host.snapshot().unwrap();
        let node = snapshot
            .frame
            .nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap();
        [
            (node.bounds[0] + x) * snapshot.scale,
            (node.bounds[1] + 20.0) * snapshot.scale,
        ]
    }

    fn finger(&self, phase: PointerPhase, id: &str, x: f32) {
        self.press(phase, id, x, Default::default());
    }

    fn press(
        &self,
        phase: PointerPhase,
        id: &str,
        x: f32,
        kind: crate::interaction::view::PointerKind,
    ) {
        let [x, y] = self.at(id, x);
        self.host.pointer(Pointer {
            phase,
            x,
            y,
            slop: 8.0,
            velocity: [0.0; 2],
            min_fling: 50.0,
            kind,
            ..Default::default()
        });
        self.platform.settle(&[&self.host]);
    }

    fn tap(&self, id: &str, x: f32) {
        self.finger(PointerPhase::Down, id, x);
        self.finger(PointerPhase::Up, id, x);
    }

    /// Past the time in which a second tap counts as a double tap.
    fn pause(&self) {
        *self.host.adapter().clock.lock().unwrap() += Duration::from_secs(1);
    }

    fn typed(&self, id: &str) -> String {
        let snapshot = self.host.snapshot().unwrap();
        let node = snapshot.frame.nodes.iter().find(|node| node.test_id == id);
        let input = node.unwrap().input.as_ref().unwrap();
        input.edit.as_ref().unwrap().text.clone()
    }

    fn offered(&self) -> Option<Vec<MenuAction>> {
        menu(&self.host).map(|menu| menu.actions)
    }

    fn selects_word(&self) -> bool {
        let log = self.host.adapter().log.lock().unwrap();
        matches!(
            log.editors.last(),
            Some(Dispatch::Editor { word: true, .. })
        )
    }
}

#[test]
fn a_tap_on_the_caret_shows_the_menu_and_the_next_one_closes_it() {
    let bench = Bench::with("test-caret-tap", PAGE);
    for id in ["line", "lines"] {
        bench.pause();
        bench.tap(id, BLANK);
        assert_eq!(bench.offered(), None, "{id}: the tap that focuses it");
        bench.focus(id);
        assert_eq!(bench.offered(), None, "{id}: focused");
        bench.pause();
        bench.tap(id, BLANK);
        assert_eq!(bench.offered(), Some(vec![Paste, SelectAll]), "{id}");
        bench.pause();
        bench.tap(id, BLANK);
        assert_eq!(bench.offered(), None, "{id}: closed");
        bench.pause();
        bench.tap(id, BLANK);
        assert!(bench.offered().is_some(), "{id}: and shown again");
        bench.pause();
        bench.tap(id, START);
        assert_eq!(bench.offered(), None, "{id}: the caret moved");
        assert!(!bench.selects_word(), "{id}");
    }
}

#[test]
fn a_tap_closes_the_menu_the_platform_closed_for_it_first() {
    let bench = Bench::with("test-caret-tap-platform", PAGE);
    bench.focus("line");
    bench.tap("line", BLANK);
    assert!(bench.offered().is_some());
    bench.pause();
    bench.host.text_menu_dismissed();
    let shown = bench.host.adapter().log.lock().unwrap().menus.len();
    bench.tap("line", BLANK);
    let menus = bench.host.adapter().log.lock().unwrap().menus[shown..].to_vec();
    assert!(menus.iter().all(Option::is_none), "{menus:?}");
}

#[test]
fn a_double_tap_selects_the_word_under_it_and_only_shows_the_menu_beside_the_text() {
    let bench = Bench::with("test-editor-double-tap", PAGE);
    for (id, x, word) in [
        ("line", WORD, true),
        ("line", BLANK, false),
        ("lines", WORD, true),
        ("lines", BLANK, false),
        ("empty", WORD, false),
    ] {
        bench.focus(id);
        bench.pause();
        bench.tap(id, x);
        bench.tap(id, x);
        assert_eq!(bench.selects_word(), word, "{id} at {x}");
        assert!(bench.offered().unwrap().contains(&Paste), "{id} at {x}");
    }
}

#[test]
fn a_long_press_shows_the_menu_once_it_is_let_go() {
    let bench = Bench::with("test-editor-hold", PAGE);
    for (id, x, word) in [
        ("empty", WORD, false),
        ("line", WORD, true),
        ("lines", BLANK, false),
    ] {
        bench.pause();
        bench.finger(PointerPhase::Down, id, x);
        bench.host.long_press();
        bench.finger(PointerPhase::Up, id, x);
        assert_eq!(bench.offered(), None, "{id}: not focused yet");
        bench.focus(id);
        assert!(bench.offered().unwrap().contains(&Paste), "{id}: focused");
        assert!(
            !bench.selects_word(),
            "{id}: the caret goes where it was held"
        );
        bench.pause();
        bench.finger(PointerPhase::Down, id, x);
        bench.host.long_press();
        bench.settle();
        assert_eq!(bench.offered(), None, "{id}: still held");
        assert_eq!(bench.selects_word(), word, "{id}");
        bench.finger(PointerPhase::Up, id, x);
        assert!(bench.offered().unwrap().contains(&Paste), "{id}: let go");
    }
}

#[test]
fn an_empty_clipboard_offers_no_paste() {
    let bench = Bench::with("test-empty-clipboard", PAGE);
    let clipboard = &bench.host.adapter().clipboard_empty;
    clipboard.store(true, std::sync::atomic::Ordering::SeqCst);
    bench.focus("empty");
    bench.tap("empty", WORD);
    assert_eq!(bench.offered(), None, "nothing to offer");
    bench.focus("line");
    bench.pause();
    bench.tap("line", BLANK);
    assert_eq!(bench.offered(), Some(vec![SelectAll]));
    clipboard.store(false, std::sync::atomic::Ordering::SeqCst);
    bench.pause();
    bench.tap("line", WORD);
    bench.tap("line", WORD);
    assert!(bench.offered().unwrap().contains(&Paste), "asked again");
}

#[test]
fn a_wheel_scroll_closes_the_menu() {
    let page = PAGE
        .replace(
            "h('page',{},",
            "h('page',{},h('scroll',{style:{height:200}},",
        )
        .replace(
            "bind:c,style}))}",
            "bind:c,style}),h('view',{style:{height:400,flexShrink:0}})))}",
        );
    let bench = Bench::with("test-menu-wheel", &page);
    bench.focus("line");
    bench.tap("line", BLANK);
    assert!(bench.offered().is_some());
    let [x, y] = bench.at("line", BLANK);
    assert!(bench.host.wheel(crate::interaction::view::Wheel {
        x,
        y,
        dx: 0.0,
        dy: -40.0,
        precise: true,
        phase: crate::interaction::view::WheelPhase::Discrete,
        modifiers: Default::default(),
        touchpad_pinch: false,
    }));
    assert_eq!(bench.offered(), None);
}

#[test]
fn a_mouse_and_a_desktop_open_no_menu_by_pressing() {
    use crate::interaction::view::PointerKind;
    let mouse = |fine: bool, kind: PointerKind| {
        let bench = Bench::with("test-editor-mouse", PAGE);
        if fine {
            let mut environment = fake_environment();
            environment.value.pointer = crate::protocol::env::Pointer::Fine;
            *bench.host.adapter().environment.lock().unwrap() = Some(environment);
            bench.host.environment_changed();
            bench.settle();
        }
        bench.focus("line");
        for _ in 0..2 {
            bench.press(PointerPhase::Down, "line", BLANK, kind);
            bench.press(PointerPhase::Up, "line", BLANK, kind);
        }
        (bench.offered(), bench.selects_word())
    };
    assert_eq!(mouse(false, PointerKind::Mouse), (None, false));
    assert_eq!(mouse(true, PointerKind::Touch), (None, false));
}

#[test]
fn typing_and_leaving_the_editor_close_the_menu() {
    let bench = Bench::with("test-menu-typing", PAGE);
    for leaves in [false, true] {
        let (identity, token) = bench.focus("line");
        bench.pause();
        bench.tap("line", BLANK);
        assert!(bench.offered().is_some(), "leaves: {leaves}");
        if leaves {
            bench.focus("empty");
        } else {
            bench.ask(serde_json::json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":[{"op":"replace","text":"x","cursor":1,"composing":false}]}));
            bench.settle();
            assert!(bench.typed("line").contains('x'));
        }
        assert_eq!(bench.offered(), None, "leaves: {leaves}");
    }
}

#[test]
fn a_menu_whose_focus_was_refused_does_not_show_when_the_editor_gets_it_later() {
    let bench = Bench::with("test-menu-refused-focus", PAGE);
    bench.finger(PointerPhase::Down, "line", BLANK);
    bench.host.long_press();
    bench.finger(PointerPhase::Up, "line", BLANK);
    bench.pause();
    bench.focus("line");
    assert_eq!(bench.offered(), None);
}

fn desktop(field: &str) -> Bench {
    let bench = Bench::with(
        "test-editor-pointer",
        &format!("function render(){{return {field}}}"),
    );
    let mut env = fake_environment();
    env.value.pointer = crate::protocol::env::Pointer::Fine;
    *bench.host.adapter().environment.lock().unwrap() = Some(env);
    bench.host.environment_changed();
    bench.settle();
    bench.host.adapter().main().holds.clear();
    bench
}

fn mouse_at(phase: PointerPhase, x: f32, y: f32) -> Pointer {
    Pointer {
        phase,
        kind: crate::interaction::view::PointerKind::Mouse,
        x: x * 2.0,
        y: y * 2.0,
        ..Default::default()
    }
}

#[test]
fn editor_clicks_test_the_release_once_in_logical_coordinates() {
    use crate::interaction::view::PointerKind;
    let bench = desktop(
        "h('input',{'data-testid':'line',value:'hello world',style:{height:40,padding:4,fontSize:14}})",
    );
    let host = &bench.host;
    for (kind, double) in [
        (PointerKind::Mouse, false),
        (PointerKind::Mouse, true),
        (PointerKind::Touch, false),
        (PointerKind::Pen, false),
    ] {
        bench.press(PointerPhase::Down, "line", 5.0, kind);
        if double {
            host.select_word_at(bench.at("line", 5.0));
        }
        assert!(host.adapter().main().editors.is_empty());
        bench.press(PointerPhase::Up, "line", 5.0, kind);
        let editors = std::mem::take(&mut host.adapter().main().editors);
        let [
            Dispatch::Editor {
                node,
                commit,
                point: Some(point),
                word,
                ..
            },
        ] = editors.as_slice()
        else {
            panic!("{editors:?}");
        };
        assert_eq!(*point, [5.0, 20.0]);
        let identity = host.snapshot().unwrap().frame.nodes[*node]
            .identity
            .to_string();
        let hit = bench.ask(serde_json::json!({
            "op": "hitTest", "identity": identity, "generation": commit, "point": point, "word": word
        }));
        assert_eq!(
            hit["selection"],
            serde_json::json!([0, if double { 5 } else { 0 }])
        );
        assert!(bench.offered().is_none());
        if kind == PointerKind::Mouse && !double {
            bench.focus("line");
        }
    }
}

#[test]
fn the_third_mouse_press_selects_and_drags_whole_paragraphs() {
    use PointerPhase::*;
    for field in [
        r"h('text',{style:{userSelect:'text',whiteSpace:'pre-line',fontSize:14,lineHeight:'20px'}},'ab\none two\nx😀')",
        r"h('textarea',{value:'ab\none two\nx😀',style:{height:90,padding:0,fontSize:14,lineHeight:'20px'}})",
    ] {
        let bench = desktop(field);
        let host = &bench.host;
        let mouse = |phase, y| host.pointer(mouse_at(phase, 6.0, y));
        let selection = || {
            bench.settle();
            let snapshot = host.snapshot().unwrap();
            let node = &snapshot.frame.nodes[0];
            match &node.input {
                Some(input) => input.edit.as_ref().map(|edit| edit.selection),
                None => node.selection_range,
            }
        };
        mouse(Down, 30.0);
        mouse(Up, 30.0);
        mouse(Down, 30.0);
        host.select_word_at([12.0, 60.0]);
        mouse(Up, 30.0);
        bench.settle();
        mouse(Down, 30.0);
        assert_eq!(selection(), Some([3, 10]), "{field}");
        mouse(Move, 10.0);
        assert_eq!(selection(), Some([10, 0]), "{field}");
        mouse(Move, 50.0);
        mouse(Up, 50.0);
        assert_eq!(selection(), Some([3, 14]), "{field}");
    }
}

#[test]
fn the_fourth_mouse_click_clears_the_paragraph_even_if_reported_as_a_double() {
    use PointerPhase::*;
    let bench = desktop("h('text',{style:{userSelect:'text'}},'one two three four five')");
    for (click, expected) in [None, Some([0, 3]), Some([0, 23]), None]
        .into_iter()
        .enumerate()
    {
        let host = &bench.host;
        host.pointer(mouse_at(Down, 3.0, 8.0));
        if click == 1 || click == 3 {
            host.select_word_at([6.0, 16.0]);
        }
        host.pointer(mouse_at(Up, 3.0, 8.0));
        bench.settle();
        assert_eq!(
            host.snapshot().unwrap().frame.nodes[0].selection_range,
            expected
        );
    }
}

#[test]
fn a_drag_keeps_its_press_across_lines_and_shift_keeps_the_backwards_anchor() {
    use PointerPhase::*;
    let bench = desktop(
        "h('textarea',{readOnly:true,value:'abc\\ndef',style:{height:80,padding:4,fontSize:14}})",
    );
    let host = &bench.host;
    let selection = || {
        bench.settle();
        let frame = host.snapshot().unwrap();
        let input = frame.frame.nodes[0].input.as_ref().unwrap();
        assert!(input.edit_token.is_some());
        input.edit.as_ref().unwrap().selection
    };
    host.pointer(mouse_at(Down, 90.0, 45.0));
    host.pointer(mouse_at(Move, 90.0, 10.0));
    assert_eq!(selection(), [7, 3]);
    host.pointer(mouse_at(Move, 15.0, 10.0));
    host.pointer(mouse_at(Up, 2.0, 10.0));
    assert_eq!(selection(), [7, 0]);
    for phase in [Down, Up] {
        let mut event = mouse_at(phase, 90.0, 10.0);
        event.modifiers.shift = true;
        host.pointer(event);
    }
    assert_eq!(selection(), [7, 3]);
    let log = host.adapter().main();
    assert!(log.editors.is_empty());
    assert_eq!(log.holds.first().unwrap().0, Hold::Begin);
    assert_eq!(log.holds.last().unwrap().0, Hold::End);
}

#[test]
fn a_mouse_held_outside_an_editor_scrolls_the_selection_to_the_end() {
    use PointerPhase::*;
    let bench =
        desktop("h('input',{value:'W'.repeat(40),style:{height:40,padding:4,fontSize:18}})");
    let host = &bench.host;
    host.pointer(mouse_at(Down, 2.0, 20.0));
    host.pointer(mouse_at(Move, 130.0, 20.0));
    bench.settle();
    host.pointer(mouse_at(Up, 130.0, 20.0));
    bench.settle();
    let frame = host.snapshot().unwrap();
    let input = frame.frame.nodes[0].input.as_ref().unwrap();
    assert!(input.scroll_offset[0] > 0.0);
    assert_eq!(input.edit.as_ref().unwrap().selection, [0, 40]);
}

#[test]
fn a_disabled_field_and_a_touch_pan_over_an_editor_do_not_select() {
    use PointerPhase::*;
    let bench = desktop(
        "h('scroll',{style:{height:120}},h('input',{disabled:true,value:'abc',style:{height:40}}),h('textarea',{value:'abcdef',style:{height:80}}),h('view',{style:{height:300,flexShrink:0}}))",
    );
    let host = &bench.host;
    for phase in [Down, Up] {
        host.pointer(mouse_at(phase, 10.0, 20.0));
    }
    for (phase, y) in [(Down, 100.0), (Move, 60.0), (Up, 60.0)] {
        host.pointer(Pointer {
            kind: crate::interaction::view::PointerKind::Touch,
            ..mouse_at(phase, 10.0, y)
        });
    }
    bench.settle();
    assert!(host.adapter().main().editors.is_empty());
    let frame = host.snapshot().unwrap();
    assert!(
        frame
            .frame
            .nodes
            .iter()
            .filter_map(|n| n.scroll.as_ref())
            .any(|s| s.offset > 0.0)
    );
    assert!(
        frame
            .frame
            .nodes
            .iter()
            .filter_map(|n| n.input.as_ref())
            .all(|i| i.edit_token.is_none())
    );
}
