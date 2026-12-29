//! Keys an editor has nothing left for: its `keys` hear them with the edge they lead out of.
use super::editor_refusal::{Field, typed};
use super::*;
use serde_json::{Value, json};

fn go(unit: &str, toward: &str, act: &str) -> Value {
    json!([{"op":"move","unit":unit,"toward":toward,"act":act}])
}

fn select(anchor: u32, focus: u32) -> Value {
    json!([{"op":"selection","anchor":anchor,"focus":focus}])
}

fn left() -> Value {
    go("character", "left", "move")
}

fn right() -> Value {
    go("character", "right", "move")
}

/// Every key of these says its name and edge, and lets the key pass.
const HEARD: &str = "keys:Object.fromEntries(['ArrowLeft','ArrowRight','Backspace','Delete','Shift+ArrowUp','Shift+ArrowDown','ArrowUp','ArrowDown'].map(k=>[k,e=>say(e.key+':'+e.edge+e.selection.start)]))";

fn heard(name: &'static str, start: &str, props: &str) -> Field {
    Field::open(name, start, &format!("bind:v,{props}{HEARD}"))
}

#[test]
fn a_sideways_or_deleting_key_is_heard_only_where_the_editor_can_do_nothing() {
    let field = heard("test-edge-text", "ab", "onChange(){say('changed')},");
    field.edit(select(0, 0));
    assert_eq!(field.edit(right())["selection"], json!([1, 1]));
    field.edit(left());
    field.edit(left());
    let back = go("word", "back", "delete");
    assert_eq!(
        field.edit(back.clone())["text"],
        "ab",
        "by word it is Backspace"
    );
    field.edit(select(2, 2));
    field.edit(right());
    field.edit(json!([{"op":"deleteSurrounding","before":0,"after":1,"codePoints":true}]));
    field.edit(go("lineEdge", "forward", "delete"));
    field.bench.settle();
    let edges = "ArrowLeft:start0 Backspace:start0 ArrowRight:end2 Delete:end2 Delete:end2 ";
    assert_eq!(field.log(), edges);
    // A selection is something to collapse or to delete.
    field.edit(select(0, 2));
    field.edit(left());
    field.edit(select(0, 2));
    assert_eq!(field.edit(back)["text"], "");
    field.bench.settle();
    assert_eq!(field.log(), format!("{edges}changed "));
    // An empty text draws its placeholder, which is no way to go.
    let empty = heard("test-edge-placeholder", "", "placeholder:'Type here',");
    empty.edit(right());
    empty.bench.settle();
    assert_eq!(empty.log(), "ArrowRight:end0 ");
}

#[test]
fn left_leads_to_what_follows_a_right_to_left_text_an_empty_one_too() {
    let field = heard("test-edge-rtl", "\u{5d0}\u{5d1}", "dir:'rtl',");
    field.edit(select(0, 0));
    field.edit(right());
    assert_eq!(field.edit(left())["selection"], json!([1, 1]));
    field.edit(select(2, 2));
    field.edit(left());
    field.edit(json!([{"op":"selectAll"}, typed("")]));
    field.edit(left());
    field.edit(right());
    field.bench.settle();
    assert_eq!(
        field.log(),
        "ArrowRight:start0 ArrowLeft:end2 ArrowLeft:end0 ArrowRight:start0 "
    );
}

#[test]
fn up_and_down_are_heard_on_every_line_and_say_the_outer_ones_as_drawn() {
    use crate::interaction::view::Key;
    // One paragraph, in more than two lines.
    let text = "word ".repeat(30);
    let field = heard("test-edge-lines", text.trim_end(), "style:{width:200},");
    let last = text.trim_end().len() as u32;
    let press = |at: [u32; 2], keys: &[Key]| {
        for key in keys {
            field.edit(select(at[0], at[1]));
            field.bench.settle();
            assert!(field.bench.key(*key));
        }
    };
    press([1, 1], &[Key::Up, Key::Down]);
    press([last / 2, last / 2], &[Key::Up, Key::Down]);
    press([last, last], &[Key::Up, Key::Down]);
    // Without Shift the caret leaves a selection from the side it goes to.
    press([1, last], &[Key::Up, Key::Down]);
    let middle = last / 2;
    let said = [
        "ArrowUp:start1 ArrowDown:undefined1".to_owned(),
        format!("ArrowUp:undefined{middle} ArrowDown:undefined{middle}"),
        format!("ArrowUp:undefined{last} ArrowDown:end{last}"),
        "ArrowUp:start1 ArrowDown:end1 ".to_owned(),
    ];
    assert_eq!(field.log(), said.join(" "));
}

#[test]
fn a_selection_that_grows_by_lines_is_heard_with_the_edge_of_its_moving_end() {
    let up = || go("line", "back", "extend");
    let down = || go("line", "forward", "extend");
    let field = heard("test-edge-extend", "ab\\ncd", "");
    field.edit(select(4, 1));
    field.edit(up());
    field.edit(select(1, 4));
    let grown = field.edit(up())["selection"].clone();
    assert_eq!(grown, json!([1, 1]), "unprevented, it goes a line");
    field.edit(select(0, 4));
    field.edit(down());
    field.bench.settle();
    assert_eq!(
        field.log(),
        "Shift+ArrowUp:start1 Shift+ArrowUp:undefined1 Shift+ArrowDown:end0 "
    );

    let taken = Field::open(
        "test-edge-extend-taken",
        "ab\\ncd",
        "bind:v,keys:{'Shift+ArrowUp'(e){e.preventDefault();say('up')}}",
    );
    taken.edit(select(4, 4));
    assert_eq!(taken.edit(up())["selection"], json!([4, 4]));
    taken.edit(select(1, 1));
    assert_eq!(taken.edit(down())["selection"], json!([1, 4]), "not listed");
    taken.bench.settle();
    assert_eq!(taken.log(), "up ");
}

#[test]
fn the_edge_is_that_of_the_text_when_the_key_runs() {
    let field = heard("test-edge-fast", "", "");
    field.at_once(&[json!([typed("a")]), left(), left()]);
    assert_eq!(field.log(), "ArrowLeft:start0 ");
    field.at_once(&[right(), json!([typed("b")]), left(), right(), right()]);
    assert_eq!(field.log(), "ArrowLeft:start0 ArrowRight:end2 ");
}

#[test]
fn an_input_method_that_composes_keeps_the_key_and_a_read_only_text_gives_it() {
    let field = heard("test-edge-composing", "", "");
    field.edit(json!([{"op":"replace","text":"ni","cursor":1,"composing":true}]));
    field.edit(json!([{"op":"finishComposition"}, {"op":"move","unit":"character","toward":"right","act":"move"}]));
    field.bench.settle();
    assert_eq!(field.log(), "-");

    let field = heard("test-edge-read-only", "ab", "readOnly:true,");
    field.edit(select(2, 2));
    let forward = || go("character", "forward", "delete");
    field.edit(forward());
    field.edit(select(1, 1));
    assert_eq!(field.edit(forward())["text"], "ab");
    field.bench.settle();
    assert_eq!(field.log(), "Delete:end2 ");
}

#[test]
fn input_behind_a_listed_caret_key_waits_whether_it_is_heard_or_not() {
    let field = heard("test-edge-holds", "ab", "");
    field.edit(select(1, 1));
    field.edit(left());
    field.bench.settle();
    assert_eq!(field.holds(), [Hold::Begin, Hold::End]);
    let own = Field::open("test-edge-holds-not", "ab", "bind:v,keys:{ArrowRight(){}}");
    own.edit(select(1, 1));
    own.edit(left());
    own.bench.settle();
    assert_eq!(own.holds(), []);
}

#[test]
fn automation_presses_a_key_at_the_edge_and_away_from_it() {
    let field = heard("test-edge-press", "ab", "");
    let press = |key: &str| {
        let act =
            json!({"op":"act","css":"[data-testid=\"q\"]","action":{"kind":"press","key":key}});
        field.bench.host.automation_request(&act).unwrap();
        field.bench.settle();
    };
    field.edit(select(2, 2));
    field.bench.settle();
    press("Delete");
    press("ArrowLeft");
    press("Delete");
    assert_eq!(field.state()["text"], "a");
    press("Shift+ArrowUp");
    assert_eq!(field.log(), "Delete:end2 Shift+ArrowUp:start1 ");
}

#[test]
fn a_selection_extended_by_a_key_shows_and_is_told_without_a_caret_to_draw() {
    let bench = super::editor_keys::Bench::with(
        "test-edge-extend",
        "function render(){const v=useLocal('abcde'),sel=useLocal('-');return h('page',{},h('textarea',{'data-testid':'f','aria-label':'F',bind:v,onSelectionChange:r=>sel.set(r.start+'-'+r.end)}),h('text',{'data-testid':'sel'},sel.value))}",
    );
    let (identity, token) = bench.focus("f");
    let ask = |edits: Value| {
        bench.ask(
            json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":edits}),
        )
    };
    ask(select(5, 5));
    for start in [4, 3] {
        // The platform asks for no frame: only the core knows that the selection moved.
        ask(go("character", "left", "extend"));
        let snapshot = bench.host.snapshot().unwrap();
        let mut nodes = snapshot.frame.nodes.iter();
        let input = nodes.find_map(|node| node.input.as_ref()).unwrap();
        assert_eq!(input.edit.as_ref().unwrap().selection, [5, start]);
        assert_eq!(bench.text("sel"), format!("{start}-5"));
    }
}
