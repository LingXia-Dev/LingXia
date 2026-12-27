//! Undo and redo asked for in an editor: the page hears them before the editor acts.
use super::editor_keys::Bench;
use super::editor_refusal::{Field, typed};
use super::*;
use crate::interaction::view::Key;
use crate::session::host::MenuAction;
use serde_json::{Value, json};

fn undo() -> Value {
    json!([{"op":"undo"}])
}

fn redo() -> Value {
    json!([{"op":"redo"}])
}

#[test]
fn the_page_hears_undo_and_redo_and_the_editor_acts_on_what_it_lets_pass() {
    let field = Field::open(
        "test-undo-heard",
        "",
        "bind:v,onUndo(e){e.preventDefault();say('undo'+e.selection.start)},onRedo(e){say('redo'+e.selection.start)}",
    );
    field.edit(json!([typed("ab")]));
    assert_eq!(field.edit(undo())["text"], "ab", "the page took it");
    assert_eq!(field.edit(redo())["text"], "ab", "nothing to redo here");
    field.bench.settle();
    assert_eq!(field.log(), "undo2 redo2 ");

    let field = Field::open(
        "test-undo-passed",
        "",
        "bind:v,onUndo(){say('undo')},onRedo(){say('redo')}",
    );
    field.edit(json!([typed("ab")]));
    assert_eq!(field.edit(undo())["text"], "");
    assert_eq!(field.edit(redo())["text"], "ab");
    field.bench.settle();
    assert_eq!(field.log(), "undo redo ");
    assert_eq!(field.bench.text("cell"), "ab");
}

#[test]
fn a_prevented_undo_keeps_what_was_typed_in_the_same_batch() {
    let props = "bind:v,onUndo(e){e.preventDefault();say('undo'+e.selection.start)},onRedo(){}";
    let field = Field::open("test-undo-batch", "", props);
    let left = field.edit(json!([typed("ab"), {"op":"undo"}]));
    assert_eq!(left["text"], "ab");
    field.bench.settle();
    assert_eq!(
        field.log(),
        "undo2 ",
        "it hears the caret behind the typing"
    );
}

// A development build fails the page instead.
#[cfg(not(feature = "dev"))]
#[test]
fn an_undo_whose_handler_throws_leaves_the_editor_as_it_is() {
    let field = Field::open(
        "test-undo-throws",
        "",
        "bind:v,onUndo(){throw new Error('half done')},onRedo(){}",
    );
    field.edit(json!([typed("ab")]));
    field.edit(undo());
    field.bench.settle();
    assert_eq!(field.state()["text"], "ab");
}

#[test]
fn a_composition_is_the_editors_to_take_back() {
    let field = Field::open(
        "test-undo-composing",
        "x",
        "bind:v,canUndo:false,onUndo(e){e.preventDefault();say('undo')},onRedo(){}",
    );
    let composing = field.edit(json!([
        {"op":"selection","anchor":1,"focus":1},
        {"op":"replace","text":"ni","cursor":1,"composing":true}
    ]));
    assert_eq!(composing["canUndo"], true, "the menus offer it too");
    let left = field.edit(undo());
    assert_eq!(left["text"], "x");
    assert_eq!(left["canUndo"], false);
    field.bench.settle();
    assert_eq!(field.log(), "-");
}

#[test]
fn the_menus_offer_what_the_page_says_it_can_undo() {
    let open = |name, can: &str| {
        let field = Field::open(
            name,
            "ab",
            &format!("bind:v,{can},onUndo(){{}},onRedo(){{}}"),
        );
        field.edit(json!([typed("c"), {"op":"selectAll"}]));
        field.bench.settle();
        field.bench.host.text_handle_drag(false);
        field.bench.settle();
        let shown = menu(&field.bench.host).unwrap().actions;
        let state = field.state();
        (
            [MenuAction::Undo, MenuAction::Redo].map(|action| shown.contains(&action)),
            [state["canUndo"] == true, state["canRedo"] == true],
        )
    };
    // Typed here, so the editor alone would offer undo and no redo.
    let other = [false, true];
    assert_eq!(
        open("test-undo-menu", "canUndo:false,canRedo:true"),
        (other, other)
    );
    let both = [true, true];
    assert_eq!(
        open("test-undo-menu-default", "disabled:false"),
        (both, both)
    );
}

#[test]
fn input_behind_an_undo_the_page_hears_waits_for_what_it_leaves() {
    let heard = Field::open("test-undo-holds", "", "bind:v,onUndo(){},onRedo(){}");
    heard.edit(undo());
    heard.bench.settle();
    assert_eq!(heard.holds(), [Hold::Begin, Hold::End]);
    let own = Field::open("test-undo-holds-not", "", "bind:v");
    own.edit(undo());
    own.bench.settle();
    assert_eq!(own.holds(), []);
}

/// A page with undo of its own, and one editor that takes edits beside one that does not.
const BOARD: &str = "function render(){const log=useLocal('');const say=s=>()=>log.set(log.value+s+' ');useKeyCommand('Mod+Z',say('undo'));useKeyCommand('Mod+Shift+Z',say('redo'));return h('page',{},h('input',{'data-testid':'q',defaultValue:'','aria-label':'Q'}),h('input',{'data-testid':'r',value:'text',readOnly:true,'aria-label':'R'}),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn undo_is_the_pages_command_only_while_no_editor_takes_edits() {
    let bench = Bench::with("test-undo-command", BOARD);
    assert!(bench.host.key(Key::Mod('Z'), false, false));
    bench.settle();
    assert_eq!(bench.text("log"), "undo ");
    bench.focus("q");
    assert!(!bench.key(Key::Mod('Z')), "the field's");
    assert!(!bench.key(Key::ModShift('Z')));
    assert!(!bench.host.key(Key::Mod('Z'), false, false));
    assert_eq!(bench.text("log"), "undo ");
    bench.focus("r");
    assert!(bench.key(Key::Mod('Z')));
    assert!(bench.key(Key::ModShift('Z')));
    assert_eq!(bench.text("log"), "undo undo redo ");
}

#[test]
fn automation_presses_undo_into_the_editor_it_names_and_into_the_page() {
    let bench = Bench::with("test-undo-press", BOARD);
    let press = |css: &str, key: &str| {
        let act = json!({"op":"act","css":css,"action":{"kind":"press","key":key}});
        bench.host.automation_request(&act).unwrap();
        bench.settle();
    };
    press("", "Mod+Shift+Z");
    assert_eq!(bench.text("log"), "redo ");
    let (identity, token) = bench.focus("q");
    bench.ask(
        json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":[typed("ab")]}),
    );
    bench.settle();
    let text = || {
        let query = json!({"op":"query","identity":identity,"token":token});
        bench.ask(query)["state"]["text"].clone()
    };
    press("[data-testid=\"q\"]", "Mod+Z");
    assert_eq!(text(), "");
    press("[data-testid=\"q\"]", "Mod+Shift+Z");
    assert_eq!(text(), "ab");
    assert_eq!(bench.text("log"), "redo ");
}

fn select_all() -> Value {
    json!([{"op":"selectAll"}])
}

#[test]
fn the_page_hears_select_all_and_the_editor_selects_what_it_lets_pass() {
    let (heard, taken) = ("say('all'+e.selection.start)", "e.preventDefault()");
    for (name, more, handler, selection) in [
        ("test-all-prevented", "", format!("{taken};{heard}"), [1, 1]),
        ("test-all-passed", "", heard.to_owned(), [0, 2]),
        (
            "test-all-read-only",
            ",readOnly:true",
            heard.to_owned(),
            [0, 2],
        ),
    ] {
        let props = format!("bind:v{more},onSelectAll(e){{{handler}}}");
        let field = Field::open(name, "ab", &props);
        field.edit(json!([{"op":"selection","anchor":1,"focus":1}]));
        let left = field.edit(select_all());
        assert_eq!(left["selection"], json!(selection), "{name}");
        field.bench.settle();
        assert_eq!(field.log(), "all1 ", "{name}");
    }
}

// A development build fails the page instead.
#[cfg(not(feature = "dev"))]
#[test]
fn a_select_all_whose_handler_throws_still_selects() {
    let field = Field::open(
        "test-all-throws",
        "ab",
        "bind:v,onSelectAll(){throw new Error('late')}",
    );
    field.edit(json!([{"op":"selection","anchor":1,"focus":1}]));
    assert_eq!(field.edit(select_all())["selection"], json!([0, 2]));
    field.bench.settle();
}

#[test]
fn a_text_put_in_place_of_the_whole_is_not_a_select_all() {
    let field = Field::open(
        "test-all-replaced",
        "ab",
        "bind:v,onSelectAll(e){e.preventDefault();say('all')}",
    );
    let whole = json!([{"op":"finishComposition"}, {"op":"selectAll"}, typed("filled")]);
    assert_eq!(field.edit(whole)["text"], "filled");
    field.bench.settle();
    assert_eq!(field.log(), "-");
}

#[test]
fn select_all_ends_a_composition_and_the_next_letter_replaces_everything() {
    let field = Field::open("test-all-composed", "hello world", "bind:v");
    field.edit(json!([{"op":"composition","start":6,"end":11}]));
    let all = field.edit(json!([{"op":"finishComposition"}, {"op":"selectAll"}]));
    assert_eq!(all["composition"], json!(null));
    assert_eq!(all["selection"], json!([0, 11]));
    assert_eq!(field.edit(json!([typed("x")]))["text"], "x");
}

#[test]
fn input_behind_a_select_all_the_page_hears_goes_where_the_page_leads() {
    let heard = Field::open("test-all-holds", "ab", "bind:v,onSelectAll(){}");
    heard.edit(select_all());
    heard.bench.settle();
    assert_eq!(heard.holds(), [Hold::Begin, Hold::End]);
    let own = Field::open("test-all-holds-not", "ab", "bind:v");
    own.edit(select_all());
    own.bench.settle();
    assert_eq!(own.holds(), []);
}

#[test]
fn automation_presses_select_all() {
    let field = Field::open("test-all-pressed", "ab", "bind:v,onSelectAll(){say('all')}");
    let press =
        json!({"op":"act","css":"[data-testid=\"q\"]","action":{"kind":"press","key":"Mod+A"}});
    field.bench.host.automation_request(&press).unwrap();
    field.bench.settle();
    assert_eq!(field.state()["selection"], json!([0, 2]));
    assert_eq!(field.log(), "all ");
}
