//! What the input method types, and how what waited behind a key is played back. The crate is
//! empty off HarmonyOS, so its platform-neutral half is compiled here.
#[allow(dead_code)]
#[path = "../src/typing.rs"]
mod typing;

use lingxia_view::interaction::held_input::HeldInput;
use lingxia_view::interaction::ime::ReturnKey;
use lingxia_view::interaction::view::{HeldKey, Key, Modifiers};
use lingxia_view::session::host::MenuAction;
use lingxia_view::text::caret::CaretKey;
use serde_json::{Value, json};
use typing::{
    Asks, Clipboard, Contents, Mirror, Next, Press, Turns, Typed, bar_anchor, extended, reaches,
    replay, take, takes, unsettled, view_key,
};

fn mirror(token: u64, text: &str) -> Mirror {
    let at = text.encode_utf16().count();
    let state = json!({"text": text, "selection": [at, at]});
    Mirror::from_state(1, &format!("field{token}"), token, &state, None)
}

fn ops(asks: Asks) -> Vec<Value> {
    match asks {
        Asks::Edits(edits) => edits,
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
        alt: false,
        repeat: false,
        space_meta: None,
    }
}

#[test]
fn only_keyboard_space_outside_composition_can_be_held() {
    let space = press(Key::Space);
    assert!(space.held_space(false).is_none());
    let hardware = Press {
        space_meta: Some(false),
        ..space
    };
    assert!(hardware.held_space(true).is_none());
    assert!(matches!(
        hardware.held_space(false),
        Some(HeldKey::SpaceDown { repeat: false, .. })
    ));
}

#[test]
fn long_press_keeps_the_modifiers_including_meta() {
    let space = Press {
        shift: true,
        alt: true,
        ctrl: true,
        space_meta: Some(true),
        repeat: true,
        ..press(Key::Space)
    };
    let Some(HeldKey::SpaceDown { repeat, modifiers }) = space.held_space(false) else {
        panic!("missing Space");
    };
    assert!(repeat);
    assert_eq!(
        modifiers,
        Modifiers {
            shift: true,
            alt: true,
            ctrl: true,
            meta: true
        }
    );
}

#[test]
fn release_and_interruption_follow_waiting_space_even_without_an_editor() {
    for end in [false, true] {
        let mut input = HeldInput::default();
        input.hold();
        let space = press(Key::Space);
        input.key(typing::SPACE as u32, false, Typed::Key(space));
        input.key(
            typing::SPACE as u32,
            true,
            Typed::Key(Press {
                repeat: true,
                ..space
            }),
        );
        input.other(Typed::Insert("字".into()));
        typing::release_space(&mut input, end);
        assert!(input.next(true).is_none());
        input.release();
        assert!(matches!(
            input.next(true),
            Some(Typed::Key(Press { repeat: false, .. }))
        ));
        assert!(matches!(input.next(true), Some(Typed::Insert(_))));
        assert!(matches!(
            (end, input.next(false)),
            (true, Some(Typed::Held(HeldKey::End))) | (false, Some(Typed::Held(HeldKey::SpaceUp)))
        ));
        assert!(input.next(false).is_none());
    }
}

/// `text` composed in the editor of edit token 1.
fn preview(text: &str) -> Typed {
    Typed::Preview {
        editor: 1,
        text: text.into(),
        start: -1,
        end: -1,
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
fn return_waits_behind_the_last_candidate_even_in_another_editor() {
    for input in [Typed::Enter, Typed::Insert("\n".into())] {
        let mut queue = vec![preview("n"), preview("ni"), input].into_iter();
        let mut field = mirror(2, "x");
        let mut sent = Vec::new();
        replay(
            || Some((queue.next()?, Some(2))),
            |input| sent.extend(ops(take(&mut field, input))),
        );
        assert_eq!(
            sent,
            [
                json!({"op":"replace","text":"ni","cursor":1,"composing":false}),
                json!({"op":"returnKey"})
            ]
        );
    }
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
    let mut field = mirror(1, "abc");
    ops(take(&mut field, Typed::Menu(MenuAction::SelectAll)));
    assert!(field.moved, "the page may take it");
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
    assert_eq!(
        typed(press(Key::Activate), true),
        [json!({"op":"returnKey"})]
    );
    let shifted = Press {
        shift: true,
        ..press(Key::Activate)
    };
    let line = json!({"op": "replace", "text": "\n", "cursor": 1, "composing": false});
    assert_eq!(typed(shifted, true), [line]);
    assert!(typed(shifted, false).is_empty());
    assert!(typed(press(Key::Escape), true).is_empty());
}

#[test]
fn a_letter_the_input_method_leaves_is_typed_and_a_chord_types_none() {
    let typed = |press: Press| {
        let mut field = mirror(1, "x");
        if let Some(typed) = press.typed(true) {
            ops(take(&mut field, typed));
        }
        String::from_utf16(&field.text).unwrap()
    };
    let b = press(Key::Char('b'));
    assert_eq!(typed(b), "xb");
    assert_eq!(typed(press(Key::Space)), "x ");
    assert_eq!(typed(Press { ctrl: true, ..b }), "x");
    assert_eq!(typed(Press { alt: true, ..b }), "x");
    let held = Press { repeat: true, ..b };
    assert_eq!(typed(held), "xb", "a key held down types on");
}

#[test]
fn a_key_types_what_a_us_keyboard_has_on_it() {
    let typed = |codes: std::ops::RangeInclusive<i32>, shift, caps| -> String {
        codes
            .filter_map(|code| match view_key(code, shift, caps) {
                Some(Key::Char(typed)) => Some(typed),
                _ => None,
            })
            .collect()
    };
    let (letters, digits, marks) = (2017..=2042, 2000..=2009, 2056..=2064);
    assert_eq!(
        typed(letters.clone(), false, false),
        "abcdefghijklmnopqrstuvwxyz"
    );
    assert_eq!(
        typed(letters.clone(), true, false),
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    );
    assert_eq!(typed(2017..=2018, false, true), "AB", "Caps Lock");
    assert_eq!(typed(2017..=2018, true, true), "ab", "Caps Lock, Shift");
    assert_eq!(typed(digits.clone(), false, true), "0123456789");
    assert_eq!(typed(digits, true, false), ")!@#$%^&*(");
    assert_eq!(typed(marks.clone(), false, false), "`-=[]\\;'/");
    assert_eq!(typed(marks, true, false), "~_+{}|:\"?");
    assert_eq!(typed(2043..=2044, false, false), ",.");
    assert_eq!(typed(2043..=2044, true, false), "<>");
    assert_eq!(typed(2103..=2122, false, false), "0123456789/*-+.,=()");
    assert_eq!(view_key(2119, false, false), Some(Key::Activate));
    assert_eq!(view_key(2047, true, false), None, "Shift itself");
}

#[test]
fn a_key_typed_into_a_composition_goes_behind_it() {
    let typed = |typed: Typed| {
        let mut field = mirror(1, "x");
        field.multiline = true;
        field.return_key = ReturnKey::Newline;
        ops(take(&mut field, preview("ni")));
        let edits = ops(take(&mut field, typed));
        assert_eq!(field.composition, None);
        assert_eq!(edits[0], json!({"op": "finishComposition"}));
        String::from_utf16(&field.text).unwrap()
    };
    assert_eq!(typed(press(Key::Char('!')).typed(true).unwrap()), "xni!");
    assert_eq!(typed(Typed::Character('\n')), "xni\n");
    let mut field = mirror(1, "x");
    ops(take(&mut field, preview("ni")));
    ops(take(&mut field, Typed::Insert("\u{4f60}".into())));
    assert_eq!(String::from_utf16(&field.text).unwrap(), "x\u{4f60}");
}

#[test]
fn return_ends_composition_and_the_reply_can_take_back_the_break() {
    let mut field = mirror(1, "x");
    ops(take(&mut field, preview("n")));
    assert_eq!(
        ops(take(&mut field, Typed::Enter)),
        [json!({"op":"returnKey"})]
    );
    assert_eq!(field.composition, None);
    assert_eq!(field.caret().text, "xn");
    let mut field = mirror(1, "x");
    field.multiline = true;
    field.return_key = ReturnKey::Newline;
    ops(take(&mut field, preview("ni")));
    for input in [
        press(Key::Activate).typed(true).unwrap(),
        Typed::Insert("\n".into()),
    ] {
        assert_eq!(ops(take(&mut field, input)), [json!({"op":"returnKey"})]);
        assert_eq!(field.composition, None);
        assert_eq!(field.caret().text, "xni\n");
        field.in_flight += 1;
        assert!(field.answered(&json!({"token":1,"state":{"text":"xni","selection":[3,3]}})));
        assert_eq!(field.caret().text, "xni");
    }
    assert_eq!(
        ops(take(&mut field, Typed::Insert("a\nb".into())))[0]["text"],
        "a\nb"
    );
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
fn copy_and_cut_ask_the_core_with_nothing_selected_but_never_from_a_password() {
    let asked = |field: &mut Mirror, action| ops(take(field, Typed::Menu(action)));
    let mut field = mirror(1, "ab");
    assert_eq!(asked(&mut field, MenuAction::Copy), [json!({"op": "copy"})]);
    assert!(!field.moved, "a copy changes nothing");
    assert_eq!(asked(&mut field, MenuAction::Cut), [json!({"op": "cut"})]);
    assert!(field.moved, "what is typed waits behind it");
    assert_eq!(
        field.text.len(),
        2,
        "the text goes once the clipboard has it"
    );
    let mut secret = selected("abc", 0, 3);
    secret.secure = true;
    for action in [MenuAction::Copy, MenuAction::Cut] {
        assert!(asked(&mut secret, action).is_empty(), "{action:?}");
    }
}

#[test]
fn a_clipboard_that_has_text_and_gives_none_is_told_from_an_empty_one() {
    let holds = |text: &str, html: &str| Contents {
        text: text.into(),
        html: html.into(),
        ..Contents::default()
    };
    let read = |offered, text: &str| Clipboard::read(offered, holds(text, ""));
    assert_eq!(read(true, "a"), Clipboard::Holds(holds("a", "")));
    let formatted = holds("", "<b>a</b>");
    assert_eq!(
        Clipboard::read(true, formatted.clone()),
        Clipboard::Holds(formatted)
    );
    assert_eq!(read(true, ""), Clipboard::Withheld);
    assert_eq!(read(false, ""), Clipboard::Empty);
    let paste = |clipboard| {
        let mut field = mirror(7, "");
        let asked = field.ask_clipboard();
        (field.pasted(asked, clipboard), field.moved, field.in_flight)
    };
    let request = json!({"op": "paste", "identity": "field7", "token": 7, "text": "a\nb",
        "html": "<b>a</b>", "plain": false});
    let both = Clipboard::Holds(holds("a\nb", "<b>a</b>"));
    assert_eq!(paste(both), (Next::Ask(request), true, 1));
    let bar = paste(Clipboard::Withheld);
    assert_eq!(
        bar,
        (Next::Bar, false, 0),
        "the bar has the system's button"
    );
    assert_eq!(paste(Clipboard::Empty), (Next::Nothing, false, 0));
}

#[test]
fn a_paste_carries_html_and_files_and_names_what_it_left_out() {
    let file = json!({"path": "lx://temp/abc", "type": "image/png", "size": 3});
    let paste = |contents| {
        let mut field = mirror(7, "");
        let asked = field.ask_clipboard();
        let Next::Ask(request) = field.pasted(asked, Clipboard::read(true, contents)) else {
            panic!("nothing pasted");
        };
        (request, field.moved, field.in_flight)
    };
    let rich = Contents {
        text: "x".into(),
        html: "<b>x</b>".into(),
        files: vec![file.clone()],
        files_omitted: true,
    };
    let request = json!({
        "op": "paste", "identity": "field7", "token": 7, "text": "x", "plain": false,
        "html": "<b>x</b>", "files": [file], "omitted": ["files"],
    });
    assert_eq!(paste(rich), (request, true, 1));
    // The page hears of files that all failed; the bar would only offer them again.
    let failed = Contents {
        files_omitted: true,
        ..Contents::default()
    };
    assert_eq!(paste(failed).0["omitted"], json!(["files"]));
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
    let late = field.pasted(
        second,
        Clipboard::Holds(Contents {
            text: "p".into(),
            ..Contents::default()
        }),
    );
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

/// The system calls the editor of the last attachment even after it said "detached".
#[test]
fn the_editor_the_system_last_got_is_never_the_next_one() {
    let mut made = 0;
    let mut turns = Turns::new();
    let mut held = None;
    for _ in 0..5 {
        let next = turns.take(|| {
            made += 1;
            Some(made)
        });
        assert!(next.is_some() && next != held);
        held = next;
    }
    assert_eq!(made, 2);

    let mut refused = Turns::<u8>::new();
    assert_eq!(refused.take(|| None), None);
    assert_eq!(refused.take(|| Some(1)), Some(1), "asked again");
}
