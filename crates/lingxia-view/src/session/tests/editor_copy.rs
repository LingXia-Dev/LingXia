//! Copy and cut asked for in an editor, and what `copy()` puts in the place of its text.
use super::editor_refusal::{Field, typed};
use super::*;
use crate::interaction::view::AccessibilityAction;
use crate::session::host::MenuAction;
use serde_json::{Value, json};

fn select(anchor: u32, focus: u32) -> Value {
    json!({"op":"selection","anchor":anchor,"focus":focus})
}

fn copy() -> Value {
    json!([{"op":"copy"}])
}

fn cut() -> Value {
    json!([{"op":"cut"}])
}

/// What went on the clipboard, `html` after a bar.
fn copied(field: &Field) -> Vec<String> {
    let log = field.bench.host.adapter().log.lock().unwrap();
    let of = |(text, html): (&String, &Option<String>)| match html {
        Some(html) => format!("{text}|{html}"),
        None => text.clone(),
    };
    log.copied.iter().zip(&log.copied_html).map(of).collect()
}

/// The clipboard keeps `field` waiting until it is told.
fn slow_clipboard(field: &Field) {
    field.bench.host.adapter().log.lock().unwrap().clipboard = Some(Vec::new());
}

fn clipboard_answers(field: &Field, done: bool) {
    let waiting = field
        .bench
        .host
        .adapter()
        .log
        .lock()
        .unwrap()
        .clipboard
        .replace(Vec::new());
    for tell in waiting.unwrap() {
        tell.tell(done);
    }
    field.bench.settle();
}

/// The field as a screen reader knows it.
fn projected(field: &Field) -> u32 {
    field.bench.host.semantics(|projection, _| {
        let projection = projection.unwrap();
        (0..projection.frame.nodes.len())
            .filter_map(|index| projection.ids.id(index))
            .find(|id| projection.node(*id).is_some_and(|n| n.test_id == "q"))
            .unwrap()
    })
}

#[test]
fn a_handler_says_what_is_copied_and_whether_a_cut_removes_the_text() {
    let own = "copy({text:'mine',html:'<b>mine</b>'}).then(()=>say('there'))";
    let cases: [(&'static str, String, &str, &str); 5] = [
        ("test-copy-own", String::new(), "bc", "ad"),
        (
            "test-copy-heard",
            "say(e.selection.start+'-'+e.selection.end)".into(),
            "bc",
            "ad",
        ),
        ("test-copy-replaced", own.into(), "mine|<b>mine</b>", "ad"),
        (
            "test-copy-both",
            format!("e.preventDefault();{own}"),
            "mine|<b>mine</b>",
            "abcd",
        ),
        (
            "test-copy-prevented",
            "e.preventDefault()".into(),
            "",
            "abcd",
        ),
    ];
    for (name, body, clipboard, left) in cases {
        let heard = match body.as_str() {
            "" => String::new(),
            body => format!(",onCopy(e){{{body}}},onCut(e){{{body}}}"),
        };
        let field = Field::open(name, "abcd", &format!("bind:v{heard}"));
        field.edit(json!([select(1, 3)]));
        assert_eq!(field.edit(copy())["text"], "abcd", "{name}");
        assert_eq!(field.edit(cut())["text"], left, "{name}: in the answer");
        field.bench.settle();
        let clipboard: Vec<_> = Some(clipboard)
            .filter(|text| !text.is_empty())
            .into_iter()
            .collect();
        assert_eq!(copied(&field), clipboard.repeat(2), "{name}");
        assert_eq!(field.bench.text("cell"), left, "{name}: the page hears it");
        match name {
            "test-copy-heard" => assert_eq!(field.log(), "1-3 1-3 "),
            "test-copy-replaced" | "test-copy-both" => assert_eq!(field.log(), "there there "),
            _ => {}
        }
    }
}

#[test]
fn a_cut_is_one_step_that_undo_takes_back() {
    let field = Field::open("test-cut-undo", "abcd", "bind:v");
    field.edit(json!([select(1, 3)]));
    let left = field.edit(cut());
    assert_eq!(left["selection"], json!([1, 1]));
    assert_eq!(field.edit(json!([{"op":"undo"}]))["text"], "abcd");
}

#[test]
fn a_cut_removes_its_text_once_the_clipboard_has_it_and_input_waits_behind_it() {
    let field = Field::open("test-cut-waits", "abcd", "bind:v");
    slow_clipboard(&field);
    field.edit(json!([select(1, 3)]));
    field.at_once(&[cut()]);
    assert_eq!(field.state()["text"], "abcd");
    assert_eq!(field.holds(), [Hold::Begin]);
    clipboard_answers(&field, true);
    assert_eq!(field.state()["text"], "ad");
    assert_eq!(field.holds(), [Hold::Begin, Hold::End]);
}

#[test]
fn a_clipboard_that_refuses_keeps_the_text_and_tells_the_page() {
    let field = Field::open(
        "test-cut-refused",
        "abcd",
        "bind:v,onCut(){copy('mine').catch(error=>say(error.code+' '+error.message))}",
    );
    slow_clipboard(&field);
    field.edit(json!([select(1, 3)]));
    field.at_once(&[cut()]);
    clipboard_answers(&field, false);
    assert_eq!(field.state()["text"], "abcd");
    assert_eq!(
        field.log(),
        "E_INTERNAL copy: the system clipboard did not take it "
    );
    assert_eq!(field.holds(), [Hold::Begin, Hold::End]);
}

#[test]
fn a_cut_removes_only_the_text_it_copied() {
    let field = Field::open("test-cut-changed", "abcd", "bind:v,onCut(){v.set('xyz!')}");
    slow_clipboard(&field);
    field.edit(json!([select(1, 3)]));
    field.at_once(&[cut()]);
    clipboard_answers(&field, true);
    assert_eq!(field.state()["text"], "xyz!");
}

#[test]
fn a_copy_that_cannot_be_made_leaves_the_field_and_the_clipboard_alone() {
    let refused = "copy({text:'',html:''}).catch(error=>say(error.code))";
    let field = Field::open(
        "test-copy-empty",
        "abcd",
        &format!("bind:v,onCopy(){{{refused}}},onCut(){{{refused}}}"),
    );
    field.edit(json!([select(1, 3)]));
    field.edit(copy());
    assert_eq!(field.edit(cut())["text"], "abcd");
    field.bench.settle();
    assert_eq!(copied(&field), [""; 0]);
    assert_eq!(field.log(), "E_INVALID_ARG E_INVALID_ARG ");
}

// A development build fails the page instead.
#[cfg(not(feature = "dev"))]
#[test]
fn a_handler_that_throws_stops_a_cut_and_not_a_copy() {
    let throws = "(){throw new Error('half done')}";
    let field = Field::open(
        "test-copy-throws",
        "abcd",
        &format!("bind:v,onCopy{throws},onCut{throws}"),
    );
    field.edit(json!([select(1, 3)]));
    field.edit(copy());
    field.edit(cut());
    field.bench.settle();
    assert_eq!(copied(&field), ["bc"]);
    assert_eq!(field.state()["text"], "abcd");
}

#[test]
fn a_password_gives_nothing_away_and_a_read_only_text_is_only_copied() {
    let hears = "onCopy(){say('copy')},onCut(){say('cut')}";
    for (name, kind, log, clipboard) in [
        ("test-copy-password", "type:'password'", "-", &[][..]),
        ("test-copy-read-only", "readOnly:true", "copy ", &["abcd"]),
    ] {
        let field = Field::open_as("input", name, "abcd", &format!("bind:v,{kind},{hears}"));
        field.edit(json!([{"op":"selectAll"}]));
        field.edit(copy());
        assert_eq!(field.edit(cut())["text"], "abcd", "{name}");
        field.bench.settle();
        assert_eq!(field.log(), log, "{name}");
        assert_eq!(copied(&field), clipboard, "{name}");
    }
}

#[test]
fn the_menus_offer_copy_as_the_page_says_and_a_press_is_heard_with_nothing_selected() {
    let open = |name, can: &str| {
        let heard = "onCopy(){say('copy')},onCut(e){e.preventDefault();say('cut')}";
        Field::open(name, "ab", &format!("bind:v,{can}{heard}"))
    };
    let offers = |field: &Field| {
        field.bench.host.text_handle_drag(false);
        field.bench.settle();
        let shown = menu(&field.bench.host).unwrap().actions;
        [MenuAction::Cut, MenuAction::Copy].map(|action| shown.contains(&action))
    };
    let field = open("test-copy-menu", "canCopy:true,");
    assert_eq!(offers(&field), [true, true], "with nothing selected");
    assert_eq!(field.state()["canCopy"], true);
    field.edit(copy());
    field.edit(cut());
    field.bench.settle();
    assert_eq!(field.log(), "copy cut ");
    assert_eq!(copied(&field), [""; 0]);

    let field = open("test-copy-menu-not", "canCopy:false,");
    field.edit(json!([{"op":"selectAll"}]));
    assert_eq!(offers(&field), [false, false]);

    let field = open("test-copy-menu-default", "");
    assert_eq!(offers(&field), [false, false]);
    field.edit(json!([{"op":"selectAll"}]));
    assert_eq!(offers(&field), [true, true]);
}

#[test]
fn can_copy_speaks_for_the_command_the_page_hears() {
    let all = json!([{"op":"selectAll"}]);
    let of = |name, props: &str, selects: bool| {
        let field = Field::open(name, "ab", &format!("bind:v,{props}"));
        if selects {
            field.edit(all.clone());
        }
        field.bench.host.text_handle_drag(false);
        field.bench.settle();
        let shown = menu(&field.bench.host).unwrap().actions;
        [MenuAction::Copy, MenuAction::Cut].map(|action| shown.contains(&action))
    };
    let (yes, no) = ("canCopy:true,onCopy(){}", "canCopy:false,onCopy(){}");
    assert_eq!(of("test-can-copy", yes, false), [true, false]);
    assert_eq!(of("test-can-copy-not", no, true), [false, true]);
    let (yes, no) = ("canCopy:true,onCut(){}", "canCopy:false,onCut(){}");
    assert_eq!(of("test-can-cut", yes, false), [false, true]);
    assert_eq!(of("test-can-cut-not", no, true), [true, false]);
}

#[test]
fn a_cut_finds_its_text_while_the_platform_still_has_an_older_one() {
    let page = "bind:v,onChange(text){v.set(text.replace('x','XYZ'))}";
    let field = Field::open("test-cut-behind", "abcdef", page);
    slow_clipboard(&field);
    field.edit(json!([select(0, 0)]));
    // The page makes three letters of the one the platform typed, then "b" is cut.
    field.at_once(&[json!([typed("x")]), json!([select(2, 3)]), cut()]);
    assert_eq!(copied(&field), ["b"]);
    clipboard_answers(&field, true);
    assert_eq!(field.state()["text"], "XYZacdef");
}

#[test]
fn a_screen_reader_and_a_pressed_chord_take_the_same_way() {
    let field = Field::open(
        "test-copy-ways",
        "abcd",
        "bind:v,onCopy(){copy('mine')},onCut(){say('cut')}",
    );
    field.edit(json!([select(1, 3)]));
    field.bench.settle();
    let host = &field.bench.host;
    let id = projected(&field);
    assert!(host.accessibility(id, AccessibilityAction::Copy));
    field.bench.settle();
    assert!(host.accessibility(id, AccessibilityAction::Cut));
    field.bench.settle();
    assert_eq!(copied(&field), ["mine", "bc"]);
    assert_eq!(field.state()["text"], "ad");
    field.edit(json!([select(0, 1)]));
    field.bench.settle();
    let press =
        json!({"op":"act","css":"[data-testid=\"q\"]","action":{"kind":"press","key":"Mod+X"}});
    host.automation_request(&press).unwrap();
    field.bench.settle();
    assert_eq!(field.state()["text"], "d");
    assert_eq!(field.log(), "cut cut ");
}

#[test]
fn a_screen_readers_paste_of_no_text_leaves_what_is_selected() {
    let field = Field::open("test-paste-nothing", "abcd", "bind:v");
    field.edit(json!([select(1, 3)]));
    field.bench.settle();
    let id = projected(&field);
    let paste = |text: &str| {
        let host = &field.bench.host;
        host.accessibility(id, AccessibilityAction::Paste(text.into()))
    };
    assert!(!paste(""), "the clipboard holds html alone");
    assert!(paste("x"));
}

#[test]
fn a_paste_too_large_for_the_field_reaches_the_page_and_inserts_nothing() {
    let paste = |field: &Field, text: &str, omitted: Value| {
        let request = json!({"op":"paste","text":text,"html":null,"plain":false,"omitted":omitted});
        let state = field.ask(request)["state"].clone();
        field.bench.settle();
        assert_eq!(state["text"], "abcd");
        assert_eq!(state["selection"], json!([1, 3]));
    };
    let heard = "bind:v,onPaste(e){say(e.text.length+e.omitted.join())}";
    let field = Field::open("test-paste-large", "abcd", heard);
    field.edit(json!([select(1, 3)]));
    paste(&field, &"t".repeat(65_537), json!(null));
    paste(&field, &"t".repeat((2 << 20) + 1), json!(null));
    paste(&field, "", json!(["text"]));
    assert_eq!(field.log(), "65537 0text 0text ");
    let own = Field::open("test-paste-large-own", "abcd", "bind:v");
    own.edit(json!([select(1, 3)]));
    paste(&own, &"t".repeat(65_537), json!(null));
    own.edit(json!([typed("x")]));
    assert_eq!(own.state()["text"], "axd");
}
