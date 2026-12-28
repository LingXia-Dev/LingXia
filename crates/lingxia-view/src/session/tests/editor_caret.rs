//! Caret keys in an editor: where they go on the lines it is drawn with.
use super::source;
use crate::ViewSession;
use crate::text::caret::{Act, CaretKey, Motion, Toward, Unit, WINDOWS, motions, resolve};
use crate::text::input::Edit;

struct Field {
    page: ViewSession,
    id: String,
    token: u64,
}

const AREA: &str = "'textarea',{key:'e',bind:v,autoFocus:true,'aria-label':'B',style:{width:200,height:300,fontSize:16}}";

impl Field {
    fn open(value: &str, element: &str) -> Self {
        let module = source(&format!(
            "function render(){{const s=t=>h('span',{{shorthand:true}},t);const v=useLocal({value:?});return h('view',{{}},h({element}))}}"
        ));
        let mut page = ViewSession::new(&module).unwrap();
        let first = page.layout(700, 400, 1.0).unwrap();
        let node = &first.nodes[1];
        let (id, token) = (
            node.identity.to_string(),
            node.input.as_ref().unwrap().edit_token.unwrap(),
        );
        Self { page, id, token }
    }

    /// The text and selection the edits leave, before any frame shows them.
    fn edit(&mut self, edits: &[Edit]) -> (String, [u32; 2]) {
        let reply = self.page.edit_input(self.token, &self.id, edits, false);
        let state = reply.unwrap().unwrap().state;
        (state.text, state.selection)
    }

    fn at(&mut self, offset: u32) -> &mut Self {
        self.edit(&[Edit::Selection {
            anchor: offset,
            focus: offset,
        }]);
        self.line();
        self
    }

    /// Where the caret is after a key, with its frame drawn.
    fn go(&mut self, unit: Unit, toward: Toward) -> u32 {
        let [_, focus] = self.act(unit, toward, Act::Move).1;
        self.line();
        focus
    }

    fn act(&mut self, unit: Unit, toward: Toward, act: Act) -> (String, [u32; 2]) {
        self.edit(&[Edit::Move(Motion::new(unit, toward, act))])
    }

    /// The drawn line the caret shows on, and how many there are.
    fn line(&mut self) -> [u32; 2] {
        let display = self.page.layout(700, 400, 1.0).unwrap();
        let input = display.nodes[1].input.as_ref().unwrap();
        input.geometry.as_ref().unwrap().line
    }
}

impl Field {
    /// Where a caret key goes by the rules of Windows, or of the rest, on any machine.
    fn resolve(&mut self, motion: Motion, windows: bool) -> Option<Edit> {
        self.line();
        let (state, column) = self.page.inputs.caret(&self.id).unwrap();
        let hits = self.page.input_hits.as_ref().unwrap();
        let (_, shaped) = hits.shaped(&self.id).unwrap();
        let (layout, shown) = (&shaped.layout, &shaped.shown);
        resolve(motion, layout, shown, &state.text, &state, column, windows)
    }
}

fn typed(text: &str) -> Edit {
    Edit::Replace {
        text: text.into(),
        cursor: 1,
        composing: false,
    }
}

#[test]
fn a_line_move_keeps_its_column_through_a_shorter_line() {
    let mut field = Field::open("abcdef\nab\nabcdef", AREA);
    field.at(5);
    assert_eq!(field.go(Unit::Line, Toward::Forward), 9);
    assert_eq!(field.go(Unit::Line, Toward::Forward), 15);
    assert_eq!(field.go(Unit::Line, Toward::Back), 9);
    assert_eq!(field.go(Unit::Line, Toward::Back), 5);
    // Any other move starts a new column.
    field.go(Unit::Line, Toward::Forward);
    field.go(Unit::Character, Toward::Back);
    assert_eq!(field.go(Unit::Line, Toward::Forward), 11);
}

#[test]
fn past_the_first_and_last_line_the_caret_goes_to_the_end_of_the_text_except_on_windows() {
    let mut field = Field::open("abc\nabc", AREA);
    field.at(1);
    let first = field.go(Unit::Line, Toward::Back);
    assert_eq!(first, if WINDOWS { 1 } else { 0 });
    field.at(5);
    let last = field.go(Unit::Line, Toward::Forward);
    assert_eq!(last, if WINDOWS { 5 } else { 7 });
}

#[test]
fn a_wrapped_paragraph_is_walked_by_the_lines_it_is_drawn_in() {
    let text = "word ".repeat(30);
    let mut field = Field::open(text.trim_end(), AREA);
    let [last, count] = field.line();
    assert!(count > 3, "the text wraps: {count}");
    assert_eq!(last, count - 1);
    for line in (0..last).rev() {
        field.go(Unit::Line, Toward::Back);
        assert_eq!(field.line(), [line, count]);
    }
    field.go(Unit::Line, Toward::Forward);
    let end = field.go(Unit::LineEdge, Toward::Forward);
    assert_eq!(
        field.line(),
        [1, count],
        "the end of a wrapped line shows on it"
    );
    assert_eq!(field.go(Unit::LineEdge, Toward::Forward), end);
    let start = field.go(Unit::LineEdge, Toward::Back);
    assert_eq!(field.line(), [1, count]);
    assert!(start > 0 && start < end);
    assert_eq!(field.go(Unit::Paragraph, Toward::Back), 0);
    assert_eq!(field.go(Unit::Paragraph, Toward::Forward), 149);
}

#[test]
fn a_move_right_after_typing_reads_the_text_typed() {
    let mut field = Field::open("", AREA);
    let up = Edit::Move(Motion::new(Unit::Line, Toward::Back, Act::Move));
    let (text, selection) = field.edit(&[typed("abcd\nab"), up, typed("x")]);
    assert_eq!(text, "abxcd\nab");
    assert_eq!(selection, [3, 3]);
    // What a move laid out, the frame that shows it takes as it is.
    field.at(3);
    let up = Edit::Move(Motion::new(Unit::LineEdge, Toward::Back, Act::Move));
    field.edit(&[typed("y"), up]);
    field.page.renderer.text_cache.shaped = 0;
    field.line();
    assert_eq!(field.page.renderer.text_cache.shaped, 0);
}

#[test]
fn left_goes_left_in_text_that_runs_the_other_way() {
    let mut field = Field::open("\u{5d0}\u{5d1}\u{5d2}", AREA);
    field.at(0);
    assert_eq!(field.go(Unit::Character, Toward::Left), 1);
    assert_eq!(field.go(Unit::Character, Toward::Left), 2);
    assert_eq!(field.go(Unit::Character, Toward::Right), 1);
    assert_eq!(field.go(Unit::Character, Toward::Back), 0);
}

#[test]
fn left_and_right_read_the_paragraph_the_caret_is_in() {
    // Hebrew below English: its start is on the right.
    let mut field = Field::open("abc de\n\u{5d0}\u{5d1} \u{5d2}\u{5d3}", AREA);
    field.at(7);
    assert_eq!(
        field.go(Unit::Word, Toward::Right),
        if WINDOWS { 6 } else { 4 },
        "back into the line above"
    );
    field.at(7);
    assert_eq!(field.go(Unit::LineEdge, Toward::Left), 12);
    assert_eq!(field.go(Unit::LineEdge, Toward::Right), 7);
    field.at(1);
    assert_eq!(field.go(Unit::LineEdge, Toward::Left), 0);
    if !WINDOWS {
        field.at(7);
        assert_eq!(field.go(Unit::Word, Toward::Left), 9);
        field.at(0);
        assert_eq!(field.go(Unit::Word, Toward::Right), 3);
    }
}

#[test]
fn right_and_left_move_at_every_press_across_wrapped_lines() {
    let mut field = Field::open("word word word word word word word word", AREA);
    let [_, count] = field.line();
    assert!(count > 1, "the text wraps");
    field.at(0);
    let right: Vec<_> = (0..39)
        .map(|_| field.go(Unit::Character, Toward::Right))
        .collect();
    assert_eq!(right, (1..=39).collect::<Vec<_>>());
    let left: Vec<_> = (0..39)
        .map(|_| field.go(Unit::Character, Toward::Left))
        .collect();
    assert_eq!(left, (0..39).rev().collect::<Vec<_>>());
    // A selection that ends where a line wraps is left at that end, not a step beyond it.
    field.at(39);
    field.act(Unit::Line, Toward::Back, Act::Extend);
    field.line();
    let (_, [_, end]) = field.act(Unit::LineEdge, Toward::Forward, Act::Extend);
    field.line();
    assert!(end < 39);
    assert_eq!(field.go(Unit::Character, Toward::Left), end);
}

#[test]
fn right_and_left_stop_on_both_sides_of_a_digit_in_right_to_left_text() {
    let mut field = Field::open("\u{5d0}\u{5d1}1\u{5d2}\u{5d3}", AREA);
    field.at(0);
    let left = [(); 5].map(|()| field.go(Unit::Character, Toward::Left));
    assert_eq!(left, [1, 2, 2, 4, 5]);
    let right = [(); 5].map(|()| field.go(Unit::Character, Toward::Right));
    assert_eq!(right, [4, 3, 3, 1, 0]);
}

#[test]
fn a_backspace_takes_a_whole_emoji_and_of_a_letter_with_marks_the_last_mark() {
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    for (text, left) in [
        (format!("a{family}"), "a"),
        ("a\u{1f1e9}\u{1f1ea}".into(), "a"),
        ("a\u{1f44d}\u{1f3fd}".into(), "a"),
        ("a\u{2764}\u{fe0f}".into(), "a"),
        ("a1\u{fe0f}\u{20e3}".into(), "a"),
        ("\u{e01}\u{e34}\u{e48}".into(), "\u{e01}\u{e34}"),
        ("\u{915}\u{93f}".into(), "\u{915}"),
        ("ab\n".into(), "ab"),
    ] {
        let mut field = Field::open(&text, AREA);
        let (after, _) = field.act(Unit::Character, Toward::Back, Act::Delete);
        assert_eq!(after, left, "{text:?}");
    }
    let mut field = Field::open("\u{e01}\u{e34}", AREA);
    assert_eq!(
        field.go(Unit::Character, Toward::Back),
        0,
        "a move takes both"
    );
    let element = "'input',{key:'e',bind:v,autoFocus:true,'aria-label':'P',type:'password'}";
    let mut field = Field::open("a\u{e01}\u{e34}", element);
    let (after, _) = field.act(Unit::Character, Toward::Back, Act::Delete);
    assert_eq!(after, "a\u{e01}", "each has its own dot");
    // Bytes 9 to 12 are the fourth dot, and three letters of the text.
    let mut field = Field::open("\u{1f600}\u{1f600}aaaa", element);
    let (after, _) = field.at(6).act(Unit::Character, Toward::Back, Act::Delete);
    assert_eq!(after, "\u{1f600}\u{1f600}aaa");
}

#[test]
fn windows_goes_to_the_next_word_s_start_and_stays_on_the_outer_lines() {
    let mut field = Field::open("one, two\nsix", AREA);
    let mut to = |at: u32, unit, toward, windows| {
        field.at(at);
        match field.resolve(Motion::new(unit, toward, Act::Move), windows) {
            Some(Edit::Caret { focus, .. }) => focus,
            other => panic!("{other:?}"),
        }
    };
    use Toward::{Back, Forward};
    assert_eq!(to(5, Unit::Word, Forward, true), 8);
    assert_eq!(to(8, Unit::Word, Forward, true), 9);
    assert_eq!(to(9, Unit::Word, Forward, true), 12);
    assert_eq!(to(8, Unit::Word, Back, true), 5);
    assert_eq!(to(2, Unit::Line, Back, true), 2);
    assert_eq!(to(2, Unit::Line, Back, false), 0);
    assert_eq!(to(10, Unit::Line, Forward, true), 10);
    assert_eq!(to(10, Unit::Line, Forward, false), 12);
    assert_eq!(to(10, Unit::Line, Back, true), 1);
    let mut field = Field::open("one two", AREA);
    field.at(0);
    let next = field.resolve(Motion::new(Unit::Word, Forward, Act::Delete), true);
    let Some(Edit::DeleteSurrounding { before, after, .. }) = next else {
        panic!("{next:?}")
    };
    assert_eq!([before, after], [0, 4], "the space goes with its word");
}

#[test]
fn windows_takes_one_line_break_at_a_time() {
    use Toward::{Back, Forward};
    // Where a move from `at` stops, and what a deletion there takes on each side.
    for (text, toward, at, stop, taken) in [
        ("one\n\n\ntwo", Forward, 3, 4, [0, 1]),
        ("one\ntwo", Forward, 3, 4, [0, 1]),
        ("one\n  two", Forward, 3, 6, [0, 1]),
        ("one\n   ", Forward, 3, 4, [0, 1]),
        ("one\n", Forward, 3, 4, [0, 1]),
        ("one\n\n\ntwo", Back, 6, 5, [1, 0]),
        ("one\ntwo", Back, 4, 3, [1, 0]),
        ("one\n  two", Back, 6, 3, [3, 0]),
        ("one\n", Back, 4, 3, [1, 0]),
        ("one\n\n", Back, 5, 4, [1, 0]),
        ("one\ntwo six", Back, 8, 4, [4, 0]),
    ] {
        let mut field = Field::open(text, AREA);
        field.at(at);
        let mut to = |act| field.resolve(Motion::new(Unit::Word, toward, act), true);
        match to(Act::Move) {
            Some(Edit::Caret { focus, .. }) => assert_eq!(focus, stop, "{text:?} {toward:?}"),
            other => panic!("{text:?}: {other:?}"),
        }
        match to(Act::Delete) {
            Some(Edit::DeleteSurrounding { before, after, .. }) => {
                assert_eq!([before, after], taken, "{text:?} {toward:?}")
            }
            other => panic!("{text:?}: {other:?}"),
        }
    }
}

#[test]
fn each_word_deletion_is_an_undo_step_of_its_own() {
    let words = "one two six";
    let breaks = "one\n\n\ntwo";
    for (text, toward, at) in [
        (words, Toward::Forward, 0),
        (words, Toward::Back, 11),
        (breaks, Toward::Forward, 3),
        (breaks, Toward::Back, 6),
    ] {
        // Elsewhere one press takes the breaks and the word.
        if text == breaks && !WINDOWS {
            continue;
        }
        let mut field = Field::open(text, AREA);
        let (once, _) = field.at(at).act(Unit::Word, toward, Act::Delete);
        field.line();
        let (twice, _) = field.act(Unit::Word, toward, Act::Delete);
        assert_ne!(once, twice);
        assert_eq!(field.edit(&[Edit::Undo]).0, once, "{text:?} {toward:?}");
        assert_eq!(field.edit(&[Edit::Undo]).0, text, "{toward:?}");
    }
}

#[test]
fn a_character_is_what_is_drawn_as_one() {
    let mut field = Field::open("a\u{1f600}e\u{301}", AREA);
    assert_eq!(field.go(Unit::Character, Toward::Back), 3);
    assert_eq!(field.go(Unit::Character, Toward::Back), 1);
    let (text, _) = field.act(Unit::Character, Toward::Forward, Act::Delete);
    assert_eq!(text, "ae\u{301}");
}

#[test]
fn words_end_after_their_last_letter_and_on_windows_where_the_next_begins() {
    let mut field = Field::open("one, two", AREA);
    field.at(0);
    let first = field.go(Unit::Word, Toward::Forward);
    if !WINDOWS {
        assert_eq!(first, 3);
        assert_eq!(field.go(Unit::Word, Toward::Forward), 8);
    }
    field.at(8);
    assert_eq!(field.go(Unit::Word, Toward::Back), 5);
    field.at(8);
    let (text, selection) = field.act(Unit::Word, Toward::Back, Act::Delete);
    assert_eq!((text.as_str(), selection), ("one, ", [5, 5]));
}

#[test]
fn a_plain_move_leaves_a_selection_from_its_edge_and_an_extending_one_keeps_its_anchor() {
    let mut field = Field::open("one two three", AREA);
    field.at(4);
    field.act(Unit::Character, Toward::Right, Act::Extend);
    let (_, selection) = field.act(Unit::Character, Toward::Right, Act::Extend);
    assert_eq!(selection, [4, 6]);
    assert_eq!(field.go(Unit::Character, Toward::Left), 4);
    field.act(Unit::Text, Toward::Forward, Act::Extend);
    assert_eq!(field.go(Unit::Character, Toward::Right), 13);
    field.at(4).act(Unit::Text, Toward::Forward, Act::Extend);
    let (text, _) = field.act(Unit::Word, Toward::Back, Act::Delete);
    assert_eq!(text, "one ", "a selection is what a deletion takes");
}

#[test]
fn a_deletion_at_the_edge_of_a_line_takes_the_break() {
    let mut field = Field::open("ab\ncd", AREA);
    let (text, _) = field.act(Unit::LineEdge, Toward::Back, Act::Delete);
    assert_eq!(text, "ab\n");
    let (text, selection) = field.act(Unit::LineEdge, Toward::Back, Act::Delete);
    assert_eq!((text.as_str(), selection), ("ab", [2, 2]));
}

#[test]
fn paragraph_keys_go_on_to_the_next_paragraph() {
    let mut field = Field::open("ab\ncd\nef", AREA);
    let mut key = |key| {
        let edits: Vec<_> = motions(key, false, true)
            .into_iter()
            .map(Edit::Move)
            .collect();
        field.edit(&edits).1[1]
    };
    assert_eq!(key(CaretKey::Up), 6);
    assert_eq!(key(CaretKey::Up), 3);
    assert_eq!(key(CaretKey::Down), 6);
}

#[test]
fn hidden_shorthand_is_passed_over_in_one_step() {
    let mut field = Field::open(
        "ab **bold** end",
        &format!("{AREA},'ab ',h('span',{{}},s('**'),'bold',s('**')),' end'"),
    );
    field.at(15);
    for offset in [14, 13, 12] {
        assert_eq!(field.go(Unit::Character, Toward::Back), offset);
    }
    let before = field.go(Unit::Character, Toward::Back);
    assert_eq!(before, 11, "beside the marks, which show now");
    field.at(0);
    assert_eq!(field.go(Unit::LineEdge, Toward::Forward), 15);
}

#[test]
fn a_word_of_one_letter_at_the_end_is_a_word() {
    for windows in [false, true] {
        for (text, before) in [("on a", 1), ("on a ", 2), ("on ab", 2), ("a", 1)] {
            let mut field = Field::open(text, AREA);
            let motion = Motion::new(Unit::Word, Toward::Back, Act::Delete);
            match field.resolve(motion, windows) {
                Some(Edit::DeleteSurrounding { before: gone, .. }) => {
                    assert_eq!(gone, before, "{text:?}, {windows}")
                }
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn a_deleted_word_leaves_the_hidden_marks_beside_it() {
    let children = "'\u{4f60}\u{597d}',h('span',{},s('**'),'\u{4e16}\u{754c}',s('**')),'\u{4eca}'";
    let text = "\u{4f60}\u{597d}**\u{4e16}\u{754c}**\u{4eca}";
    let open = || Field::open(text, &format!("{AREA},{children}"));
    let deleted = |field: &mut Field, toward, windows| match field
        .resolve(Motion::new(Unit::Word, toward, Act::Delete), windows)
    {
        Some(Edit::DeleteSurrounding { before, after, .. }) => (before, after),
        other => panic!("{other:?}"),
    };
    for windows in [false, true] {
        let mut field = open();
        assert_eq!(deleted(&mut field, Toward::Back, windows), (1, 0));
        field.at(1);
        assert_eq!(deleted(&mut field, Toward::Forward, windows), (0, 1));
    }
    // Marks go with all they mark.
    let (after, _) = open().act(Unit::LineEdge, Toward::Back, Act::Delete);
    assert_eq!(after, "");
    let mut field = open();
    assert_eq!(field.go(Unit::LineEdge, Toward::Back), 0);
    let mut field = Field::open(
        "a **bc** d",
        &format!("{AREA},'a ',h('span',{{}},s('**'),'bc',s('**')),' d'"),
    );
    let (after, _) = field.act(Unit::Word, Toward::Back, Act::Delete);
    assert_eq!(after, "a **bc** ");
}

#[test]
fn a_read_only_editor_moves_its_caret_and_keeps_its_text() {
    let mut field = Field::open("one two", &AREA.replace("bind:v,", "bind:v,readOnly:true,"));
    assert_eq!(field.go(Unit::Word, Toward::Back), 4);
    let (text, _) = field.act(Unit::Character, Toward::Back, Act::Delete);
    assert_eq!(text, "one two");
}

#[test]
fn a_masked_field_does_not_tell_where_its_words_are() {
    let element = "'input',{key:'e',bind:v,autoFocus:true,'aria-label':'P',type:'password'}";
    let mut field = Field::open("one two", element);
    assert_eq!(field.go(Unit::Word, Toward::Back), 0);
    assert_eq!(field.go(Unit::Word, Toward::Forward), 7);
}

#[test]
fn an_empty_editor_keeps_its_caret_off_its_placeholder() {
    let element =
        "'input',{key:'e',bind:v,autoFocus:true,'aria-label':'P',placeholder:'Your name'}";
    let mut field = Field::open("", element);
    assert_eq!(field.go(Unit::Text, Toward::Forward), 0);
    assert_eq!(field.go(Unit::Character, Toward::Right), 0);
}

#[test]
fn marks_beside_the_caret_show_and_are_something_to_delete() {
    use crate::interaction::view::Key;
    let mut field = Field::open(
        "**ab** end",
        &format!("{AREA},h('span',{{}},s('**'),'ab',s('**')),' end'"),
    );
    let edge = |field: &mut Field, offset| {
        // The last frame hides the marks; the caret comes back beside them without one.
        field.at(10);
        field.edit(&[Edit::Selection {
            anchor: offset,
            focus: offset,
        }]);
        let inputs = field.page.inputs.clone();
        let edge = field.page.key_edge(&inputs, &field.id, Key::Backspace);
        edge.unwrap().is_some()
    };
    assert!(!edge(&mut field, 2), "the marks are before it");
    assert!(edge(&mut field, 0));
}
