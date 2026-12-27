//! What the input method types, and how what waited behind a key is played back. The crate is
//! empty off HarmonyOS, so its platform-neutral half is compiled here.
#[allow(dead_code)]
#[path = "../src/typing.rs"]
mod typing;

use lingxia_view::interaction::held_input::HeldInput;
use lingxia_view::interaction::view::Key;
use lingxia_view::session::host::MenuAction;
use lingxia_view::text::caret::CaretKey;
use serde_json::{Value, json};
use typing::{
    Asks, Clipboard, Mirror, Next, Press, Typed, bar_anchor, extended, reaches, replay, take,
    takes, unsettled,
};

fn mirror(token: u64, text: &str) -> Mirror {
    let at = text.encode_utf16().count();
    let state = json!({"text": text, "selection": [at, at]});
    Mirror::from_state(1, &format!("field{token}"), token, &state, None)
}

fn ops(asks: Asks) -> Vec<Value> {
    match asks {
        Asks::Edits(edits) => edits,
        Asks::Submit => vec![json!("submit")],
        Asks::Copy(text) => vec![json!({ "copy": text })],
        Asks::Cut(text) => vec![json!({ "cut": text })],
        Asks::Paste => vec![json!("paste")],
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
        ops(take(&mut field, Typed::Menu(MenuAction::SelectAll))),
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
    let key = ops(take(&mut field, Typed::Caret(CaretKey::Backspace)));
    assert_eq!(asked, key);
    assert_eq!(asked[0]["toward"], "back");
}

#[test]
fn a_delete_of_one_is_a_key_press_and_takes_an_emoji_whole() {
    let delete = |before, after| {
        let mut field = mirror(1, "a\u{1f600}\u{1f600}");
        (field.anchor, field.focus) = (3, 3);
        let asked = ops(take(&mut field, Typed::Delete { before, after }));
        assert!(
            field.moved || before + after > 1,
            "only the core knows how much"
        );
        asked
    };
    let key = |key| ops(take(&mut mirror(1, "a"), Typed::Caret(key)));
    assert_eq!(delete(1, 0), key(CaretKey::Backspace));
    assert_eq!(delete(0, 1), key(CaretKey::Delete));
    // More than one is a stretch of text the keyboard counted itself.
    assert_eq!(delete(3, 0)[0]["op"], "deleteSurrounding");
}

fn selected(text: &str, anchor: u32, focus: u32) -> Mirror {
    let mut field = mirror(1, text);
    (field.anchor, field.focus) = (anchor, focus);
    field
}

fn removal() -> Value {
    json!({"op": "replace", "text": "", "cursor": 1, "composing": false})
}

#[test]
fn a_backspace_or_delete_removes_what_is_selected_and_no_more() {
    for (before, after) in [(1, 0), (0, 1)] {
        let mut field = selected("abcd", 3, 1);
        let asked = ops(take(&mut field, Typed::Delete { before, after }));
        assert_eq!(asked, [removal()]);
        assert_eq!(String::from_utf16(&field.text).unwrap(), "ad");
        assert_eq!((field.anchor, field.focus), (1, 1));
    }
}

#[test]
fn ctrl_keys_are_the_editor_s_commands() {
    for (key, action) in [
        (Key::Mod('A'), MenuAction::SelectAll),
        (Key::Mod('C'), MenuAction::Copy),
        (Key::Mod('X'), MenuAction::Cut),
        (Key::Mod('V'), MenuAction::Paste),
        (Key::Mod('Z'), MenuAction::Undo),
        (Key::Mod('Y'), MenuAction::Redo),
        (Key::ModShift('Z'), MenuAction::Redo),
    ] {
        assert!(
            matches!(press(key).typed(true), Some(Typed::Menu(does)) if does == action),
            "{action:?}"
        );
    }
    for key in [Key::Mod('B'), Key::ModShift('C')] {
        assert!(press(key).typed(true).is_none(), "{key:?}");
    }
    let mut field = mirror(1, "a");
    let undo = ops(take(&mut field, Typed::Menu(MenuAction::Undo)));
    assert_eq!(undo, [json!({"op": "undo"})]);
    assert!(field.moved, "only the core knows what it leaves");
}

#[test]
fn the_input_method_s_own_buttons_are_the_same_commands() {
    let named = [0, 3, 4, 5].map(extended);
    assert_eq!(
        named,
        [
            Some(MenuAction::SelectAll),
            Some(MenuAction::Cut),
            Some(MenuAction::Copy),
            Some(MenuAction::Paste),
        ]
    );
    assert_eq!(extended(1), None);
}

#[test]
fn copy_and_cut_take_the_selection_but_never_from_a_password() {
    let copied = |field: &mut Mirror, action| ops(take(field, Typed::Menu(action)));
    let mut field = selected("a\u{1f600}b", 3, 1);
    assert_eq!(
        copied(&mut field, MenuAction::Copy),
        [json!({"copy": "\u{1f600}"})]
    );
    assert_eq!(field.text.len(), 4);
    assert_eq!(
        copied(&mut field, MenuAction::Cut),
        [json!({"cut": "\u{1f600}"})]
    );
    assert_eq!(field.text.len(), 4, "it goes once the clipboard has it");
    (field.anchor, field.focus) = (1, 1);
    assert!(
        copied(&mut field, MenuAction::Copy).is_empty(),
        "no selection"
    );
    let mut secret = selected("abc", 0, 3);
    secret.secure = true;
    for action in [MenuAction::Copy, MenuAction::Cut] {
        assert!(copied(&mut secret, action).is_empty(), "{action:?}");
    }
    assert_eq!(secret.text.len(), 3);
}

#[test]
fn a_clipboard_that_has_text_and_gives_none_is_told_from_an_empty_one() {
    let read = |offered, text: &str| Clipboard::read(offered, text.into());
    assert_eq!(read(true, "a"), Clipboard::Text("a".into()));
    assert_eq!(read(true, ""), Clipboard::Withheld);
    assert_eq!(read(false, ""), Clipboard::Empty);
    let paste = |clipboard| {
        let mut field = mirror(7, "");
        let asked = field.ask_clipboard();
        (field.pasted(asked, clipboard), field.moved, field.in_flight)
    };
    let request =
        json!({"op": "paste", "identity": "field7", "token": 7, "text": "a\nb", "plain": false});
    let text = Clipboard::Text("a\nb".into());
    assert_eq!(paste(text), (Next::Ask(request), true, 1));
    let bar = paste(Clipboard::Withheld);
    assert_eq!(
        bar,
        (Next::Bar, false, 0),
        "the bar has the system's button"
    );
    assert_eq!(paste(Clipboard::Empty), (Next::Nothing, false, 0));
}

#[test]
fn a_cut_removes_only_what_the_clipboard_took() {
    let cut = |clipboard, at: [u32; 2]| {
        let mut field = selected("abcd", 1, 3);
        let asked = field.ask_clipboard();
        (field.anchor, field.focus) = (at[0], at[1]);
        let next = field.cut(asked, "bc".into(), clipboard);
        (next, String::from_utf16(&field.text).unwrap())
    };
    let took = || Clipboard::Text("bc".into());
    assert_eq!(
        cut(took(), [1, 3]),
        (Next::Edits(vec![removal()]), "ad".into())
    );
    assert_eq!(
        cut(Clipboard::Empty, [1, 3]),
        (Next::Nothing, "abcd".into())
    );
    let moved = cut(took(), [0, 1]);
    assert_eq!(moved, (Next::Nothing, "abcd".into()), "no longer selected");
}

#[test]
fn what_is_typed_while_the_clipboard_answers_waits_and_stays_in_its_field() {
    let mut field = mirror(1, "x");
    assert!(!unsettled(false, Some(&field)));
    assert!(unsettled(true, Some(&field)), "another field is on its way");
    let first = field.ask_clipboard();
    assert!(unsettled(false, Some(&field)));
    // The focus leaves, or it took too long: the letters go in before another field is there.
    assert!(field.stop_asking(None));
    assert!(!unsettled(false, Some(&field)));
    assert_eq!(field.in_flight, 0, "frames count again");
    let letters = ["a", "b"].map(|letter| Typed::Insert(letter.into()));
    assert_eq!(played(&mut field, letters.into()), "xab");
    // The end of that wait is not the end of the next one.
    let second = field.ask_clipboard();
    assert!(!field.stop_asking(Some(first)));
    assert!(unsettled(false, Some(&field)));
    assert!(field.stop_asking(Some(second)));
    // An answer after all is still pasted.
    let late = field.pasted(second, Clipboard::Text("p".into()));
    assert!(matches!(late, Next::Ask(_)));
    assert_eq!((field.in_flight, field.moved), (1, true));
}

#[test]
fn what_waits_for_the_core_goes_on_when_it_answers_at_all() {
    let mut field = mirror(1, "abc");
    ops(take(&mut field, Typed::Caret(CaretKey::Left)));
    field.in_flight += 1;
    assert!(field.moved);
    assert!(!field.answered(&Value::Null));
    assert!(!field.moved);
}

#[test]
fn the_bar_points_at_the_selected_lines_in_view_or_at_the_caret() {
    let view = [10.0, 100.0, 200.0, 50.0];
    let caret = [30.0, 110.0, 2.0, 20.0];
    assert_eq!(bar_anchor(&[], caret, view), caret);
    let lines = [[50.0, 80.0, 160.0, 20.0], [10.0, 100.0, 90.0, 20.0]];
    assert_eq!(bar_anchor(&lines, caret, view), [10.0, 100.0, 200.0, 20.0]);
    let above = bar_anchor(&[], [30.0, 40.0, 2.0, 20.0], view);
    assert_eq!(above, [30.0, 100.0, 2.0, 0.0], "scrolled out");
}

/// Pages on screen, each with a focused editor that raises the keyboard in every frame.
#[derive(Default)]
struct Screen {
    connected: Option<i64>,
    let_go: Vec<i64>,
}

impl Screen {
    fn frame(&mut self, page: i64) {
        if takes(page, self.connected, true, self.let_go.contains(&page)) {
            self.let_go
                .extend(self.connected.filter(|other| *other != page));
            self.connected = Some(page);
        }
    }
}

#[test]
fn a_page_below_never_takes_the_keyboard_back_from_the_page_above() {
    const BELOW: i64 = 1;
    const SHEET: i64 = 2;
    let mut screen = Screen::default();
    screen.frame(BELOW);
    screen.frame(SHEET);
    for page in [BELOW, SHEET, BELOW, BELOW, SHEET] {
        screen.frame(page);
        assert_eq!(screen.connected, Some(SHEET));
    }
    screen.connected = None;
    screen.frame(BELOW);
    assert_eq!(screen.connected, None, "nor once the sheet is closed");
}

#[test]
fn an_editor_the_page_focuses_itself_connects_only_where_its_page_has_the_keyboard() {
    assert!(takes(1, Some(1), false, false));
    assert!(!takes(1, Some(2), false, false));
    assert!(!takes(1, None, false, false));
}

#[test]
fn what_is_typed_for_one_page_reaches_no_other() {
    assert!(reaches(1, Some(1), None));
    assert!(
        !reaches(1, Some(2), None),
        "the other page has the keyboard"
    );
    assert!(
        !reaches(1, Some(1), Some(2)),
        "a tap in the other page asked for it"
    );
    assert!(reaches(2, None, Some(2)), "it waits for the editor to come");
}
