//! What the input method types, and how what waited behind a key is played back. The crate is
//! empty off HarmonyOS, so its platform-neutral half is compiled here.
#[allow(dead_code)]
#[path = "../src/typing.rs"]
mod typing;

use lingxia_view::interaction::held_input::HeldInput;
use lingxia_view::interaction::view::Key;
use lingxia_view::text::caret::CaretKey;
use serde_json::{Value, json};
use typing::{Asks, Mirror, Press, Typed, replay, take};

fn mirror(token: u64, text: &str) -> Mirror {
    let at = text.encode_utf16().count();
    let state = json!({"text": text, "selection": [at, at]});
    Mirror::from_state(1, &format!("field{token}"), token, &state, None)
}

fn ops(asks: Asks) -> Vec<Value> {
    match asks {
        Asks::Edits(edits) => edits,
        Asks::Submit => vec![json!("submit")],
        Asks::Nothing => Vec::new(),
    }
}

fn press(key: Key) -> Press {
    Press {
        key: Some(key),
        offered: Some(key),
        caret: None,
        shift: false,
        ctrl: false,
        repeat: false,
    }
}

/// Plays `waited` back into `field`, as it is connected by then; what the field shows after.
fn played(field: &mut Mirror, waited: Vec<Typed>) -> String {
    let mut held = HeldInput::default();
    held.hold();
    for input in waited {
        held.other(input);
    }
    held.release();
    let token = field.token;
    replay(
        || Some((held.next(true)?, Some(token))),
        |input| {
            ops(take(field, input));
        },
    );
    String::from_utf16(&field.text).unwrap()
}

#[test]
fn letters_behind_a_key_go_to_the_editor_connected_by_then_in_order() {
    let mut next = mirror(2, "");
    let letters = ["a", "b", "c"].map(|letter| Typed::Insert(letter.into()));
    assert_eq!(played(&mut next, letters.into()), "abc");
}

#[test]
fn a_composition_the_new_editor_never_saw_goes_on_as_plain_letters() {
    let preview = |text: &str| Typed::Preview {
        editor: 1,
        text: text.into(),
        start: -1,
        end: -1,
    };
    let mut next = mirror(2, "x");
    let waited = vec![
        preview("n"),
        preview("ni"),
        Typed::FinishPreview { editor: 1 },
        Typed::Insert("!".into()),
    ];
    assert_eq!(played(&mut next, waited), "xni!");
    let mut next = mirror(2, "x");
    let waited = vec![preview("ni"), Typed::Insert("\u{4f60}".into())];
    assert_eq!(played(&mut next, waited), "x\u{4f60}", "it was committed");
    let mut same = mirror(1, "x");
    played(&mut same, vec![preview("ni")]);
    assert_eq!(same.composition, Some((1, 3)), "its own editor composes on");
}

#[test]
fn a_selection_that_waited_is_dropped_in_another_editor() {
    let select = || Typed::Select {
        editor: 1,
        start: 0,
        end: 1,
    };
    let mut next = mirror(2, "abc");
    played(&mut next, vec![select()]);
    assert_eq!((next.anchor, next.focus), (3, 3));
    let mut same = mirror(1, "abc");
    played(&mut same, vec![select()]);
    assert_eq!((same.anchor, same.focus), (0, 1));
}

#[test]
fn select_all_behind_an_unanswered_deletion_leaves_the_length_to_the_core() {
    let mut field = mirror(1, "abc");
    ops(take(&mut field, Typed::Caret(CaretKey::Backspace)));
    assert_eq!(
        ops(take(&mut field, Typed::SelectAll)),
        [json!({"op": "selectAll"})]
    );
    let stale = Typed::Select {
        editor: 1,
        start: 0,
        end: 3,
    };
    assert!(ops(take(&mut field, stale)).is_empty());
}

#[test]
fn a_key_the_page_let_pass_does_what_the_system_does_with_it() {
    let typed = |press: Press, multiline| {
        let mut field = mirror(1, "abc");
        press
            .typed(multiline)
            .map(|typed| ops(take(&mut field, typed)))
            .unwrap_or_default()
    };
    assert_eq!(
        typed(press(Key::Mod('A')), true),
        [json!({"op": "selectAll"})]
    );
    assert_eq!(typed(press(Key::Activate), true), [json!("submit")]);
    let shifted = Press {
        shift: true,
        ..press(Key::Activate)
    };
    let line = json!({"op": "replace", "text": "\n", "cursor": 1, "composing": false});
    assert_eq!(typed(shifted, true), [line]);
    assert_eq!(typed(shifted, false), [json!("submit")]);
    assert!(typed(press(Key::Escape), true).is_empty());
}

#[test]
fn a_text_the_page_left_replaces_the_typed_once_nothing_else_is_out() {
    let reply = |text: &str| {
        let at = text.len();
        json!({"token": 1, "state": {"text": text, "selection": [at, at]}})
    };
    let mut field = mirror(1, "12");
    for letter in ["a", "b"] {
        ops(take(&mut field, Typed::Insert(letter.into())));
        field.in_flight += 1;
    }
    assert!(!field.answered(&reply("12")), "another letter is out");
    assert_eq!(field.text.len(), 4);
    assert!(field.answered(&reply("12")));
    assert_eq!((field.text.len(), field.focus), (2, 2));
    ops(take(&mut field, Typed::Insert("3".into())));
    field.in_flight += 1;
    assert!(!field.answered(&reply("123")), "what was typed stands");
}

#[test]
fn a_backspace_at_the_start_still_goes_to_the_core() {
    let mut field = mirror(1, "");
    let before = 1;
    let asked = ops(take(&mut field, Typed::Delete { before, after: 0 }));
    assert_eq!(
        asked,
        [json!({"op": "deleteSurrounding", "before": 1, "after": 0, "codePoints": false})]
    );
}
