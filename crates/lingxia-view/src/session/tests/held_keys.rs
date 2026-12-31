use super::editor_keys::Bench;
use crate::interaction::held_input::HeldInput;
use crate::interaction::view::{HeldKey, Key, Modifiers};

const PAGE: &str = r#"function render() {
  const log = useLocal(''), step = useLocal(0), text = useLocal(''), plain = useLocal('');
  const frame = step.value;
  const heldKeys = { Space(e) { log.set(log.value + frame + e.key + e.held + ' ') } };
  return h('page', {},
    frame === 3 ? null : h('textarea', { 'aria-label':'A', 'data-testid':'a', bind:text,
      heldKeys: frame === 2 ? {} : heldKeys,
      keys: { Enter(e) { e.preventDefault(); step.set(frame + 1) } } }),
    h('input', { 'aria-label':'B', 'data-testid':'b', bind:plain }),
    h('text', { 'data-testid':'log' }, log.value || '-'));
}"#;

fn down(repeat: bool, bits: u8) -> HeldKey {
    HeldKey::SpaceDown {
        repeat,
        modifiers: Modifiers::from_bits(bits),
    }
}

#[test]
fn space_rebinds_both_edges_when_commits_run_ahead_of_presentation() {
    let mut page = crate::session::ViewSession::new(&super::source(
        r#"globalThis.rev = 0; globalThis.log = '';
        function render() {
          const rev = ++globalThis.rev;
          return h('input', {value:'', 'aria-label':'A',
            heldKeys:{Space:e=>{globalThis.log += rev + ':' + e.held + ' '}}});
        }"#,
    ))
    .unwrap();
    let frame = page.layout(240, 100, 1.0).unwrap();
    let field = &frame.nodes[0];
    let handle = field.on_held_space.unwrap();
    for held in [true, false] {
        for _ in 0..2 {
            page.layout(240, 100, 1.0).unwrap();
        }
        assert!(page.held_space(&field.identity, handle, held).unwrap());
    }
    page.eval("if(globalThis.log !== '3:true 5:false ') throw Error(globalThis.log)")
        .unwrap();
}

#[test]
fn automation_holds_only_the_focused_match_and_releases_without_a_selector() {
    let bench = Bench::with("test-space-action", PAGE);
    bench.focus("a");
    let edge = |css: &str, held| {
        bench.host.automation_request(&serde_json::json!({
            "op":"act", "css":css, "action":{"kind":"heldSpace","held":held}
        }))
    };
    assert!(edge("[data-testid='b']", true).is_err());
    edge("[data-testid='a']", true).unwrap();
    bench.settle();
    edge("", true).unwrap();
    edge("", false).unwrap();
    bench.settle();
    assert_eq!(bench.text("log"), "0Spacetrue 0Spacefalse ");
}

#[test]
fn a_space_tapped_behind_other_input_reports_both_edges_in_order() {
    let bench = Bench::with("test-space-queue", PAGE);
    bench.focus("a");
    let mut queue = HeldInput::default();
    queue.hold();
    queue.other(None);
    queue.key(32, false, Some(down(false, 0)));
    queue.key(32, true, Some(down(true, 0)));
    queue.key_up(32, Some(Some(HeldKey::SpaceUp)));
    assert!(queue.next(true).is_none());
    queue.release();
    assert!(matches!(queue.next(true), Some(None)));
    while let Some(Some(event)) = queue.next(true) {
        bench.host.held_key(event);
    }
    bench.settle();
    assert_eq!(bench.text("log"), "0Spacetrue 0Spacefalse ");
}

#[test]
fn only_a_fresh_unmodified_or_shift_space_starts_and_repeats_never_type() {
    let bench = Bench::with("test-space-modifiers", PAGE);
    bench.focus("a");
    for bit in [2, 4, 8] {
        assert!(!bench.host.held_key(down(false, bit)));
        assert!(!bench.host.held_key(down(true, 0)));
        bench.host.held_key(HeldKey::SpaceUp);
    }
    assert!(bench.host.lists_held_space());
    assert!(bench.host.held_key(down(false, 1)));
    for bit in [0, 1, 2, 4, 8] {
        assert!(bench.host.held_key(down(true, bit)));
    }
    bench.settle();
    assert_eq!(bench.text("log"), "0Spacetrue ");
    let (identity, token) = bench.focus("b");
    assert!(!bench.host.lists_held_space());
    assert!(bench.host.held_key(down(true, 0)));
    bench.host.held_key(HeldKey::SpaceUp);
    assert!(!bench.host.held_key(down(false, 0)));
    let reply = bench.ask(
        serde_json::json!({"op":"edit","identity":identity,"token":token,
        "submit":false,"edits":[super::editor_refusal::typed(" ")]}),
    );
    assert_eq!(reply["state"]["text"], " ");
    assert_eq!(bench.text("log"), "0Spacetrue 0Spacefalse ");
}

#[test]
fn changing_editor_during_a_drag_ends_only_the_key() {
    use crate::interaction::view::{Pointer, PointerButton, PointerKind, PointerPhase};
    let page = r#"function render() {
      const log = useLocal(''), text = useLocal(''), other = useLocal('');
      const say = value => log.set(log.value + value + ' ');
      return h('page', {},
        h('view', {middleButton:true, onPointer:e=>say(e.phase), style:{width:80,height:40}},
          h('input', {'aria-label':'A','data-testid':'a',bind:text,heldKeys:{Space:e=>say(e.held)}})),
        h('input', {'aria-label':'B','data-testid':'b',bind:other}),
        h('text', {'data-testid':'log'}, log.value || '-'));
    }"#;
    let bench = Bench::with("test-space-drag", page);
    bench.focus("a");
    assert!(bench.host.held_key(down(false, 0)));
    bench.settle();
    let mouse = |phase, x| {
        assert!(bench.host.pointer(Pointer {
            phase,
            kind: PointerKind::Mouse,
            button: PointerButton::Middle,
            x,
            y: 20.0,
            ..Default::default()
        }));
        bench.settle();
    };
    mouse(PointerPhase::Down, 20.0);
    mouse(PointerPhase::Move, 60.0);
    bench.focus("b");
    assert_eq!(bench.text("log"), "true down move false ");
    mouse(PointerPhase::Up, 60.0);
    assert_eq!(bench.text("log"), "true down move false up ");
}

#[test]
fn each_interruption_spends_space_and_releases_the_last_listed_handler_once() {
    for cause in [
        "focus", "prop", "remove", "blur", "keyboard", "menu", "hide", "leave",
    ] {
        let page = if cause == "remove" {
            PAGE.replace("frame === 3", "frame === 2")
        } else {
            PAGE.to_owned()
        };
        let bench = Bench::with("test-space-end", &page);
        bench.focus("a");
        assert!(bench.host.held_key(down(false, 0)));
        bench.settle();
        assert!(bench.key(Key::Activate));
        match cause {
            "focus" => {
                bench.focus("b");
                bench.focus("a");
            }
            "prop" | "remove" => assert!(bench.key(Key::Activate)),
            "leave" => bench.host.focus_left(),
            "keyboard" => bench.host.keyboard_lost(),
            "blur" => {
                bench.host.window_focus(false);
                bench.host.window_focus(true);
            }
            "hide" => {
                bench.host.set_visible(false);
                bench.host.set_visible(true);
            }
            _ => {
                bench.host.held_key(HeldKey::End);
            }
        }
        bench.settle();
        assert_eq!(bench.text("log"), "0Spacetrue 1Spacefalse ", "{cause}");
        assert!(bench.host.held_key(down(true, 0)), "{cause}");
        bench.settle();
        assert_eq!(bench.text("log"), "0Spacetrue 1Spacefalse ", "{cause}");
        // Let go where nobody here heard it: the next press counts, and types where none is listed.
        let listed = !matches!(cause, "prop" | "remove");
        assert_eq!(bench.host.held_key(down(false, 0)), listed, "{cause}");
        bench.host.held_key(HeldKey::SpaceUp);
        bench.settle();
        if listed {
            assert_eq!(
                bench.text("log"),
                "0Spacetrue 1Spacefalse 1Spacetrue 1Spacefalse ",
                "{cause}"
            );
        }
    }
}
