//! The row of a `<List>` that has the focus stays built when it leaves the window.
use super::editor_keys::Bench;
use super::list_end_hold::wheel;
use serde_json::json;

/// Forty rows of 40, each an editor, in a 200-high list; `older` puts thirty rows above them.
const PAGE: &str = "function render(){const rows=useLocal(Array.from({length:40},(_,i)=>'r'+i));return h('page',{},h('button',{'data-testid':'older',keepFocus:true,onClick(){rows.set([...Array.from({length:30},(_,i)=>'o'+i),...rows.value])}},'Older'),h(List,{'data-testid':'list',items:rows.value,getKey:k=>k,style:{height:200},renderItem:k=>h('view',{style:{height:40}},h('input',{'data-testid':k,defaultValue:'','aria-label':k}))}))}";

/// The top of the editor `id` under the list's top, when it is built.
fn top(bench: &Bench, id: &str) -> Option<f32> {
    let snapshot = bench.host.snapshot().unwrap();
    let of = |id: &str| {
        let nodes = &snapshot.frame.nodes;
        nodes.iter().find(|node| &*node.test_id == id).cloned()
    };
    Some(of(id)?.bounds[1] - of("list")?.bounds[1])
}

#[test]
fn typing_goes_on_in_a_row_scrolled_out_of_view() {
    let bench = Bench::with("test-focused-row", PAGE);
    let (identity, token) = bench.focus("r1");
    let edit = |edits: serde_json::Value| {
        bench.ask(
            json!({"op":"edit","identity":identity,"token":token,"submit":false,"edits":edits}),
        )["state"]["text"]
            .clone()
    };
    let typed = |text: &str| json!({"op":"replace","text":text,"cursor":1,"composing":false});
    edit(json!([typed("ab"), {"op":"selection","anchor":1,"focus":1}]));
    let at = top(&bench, "r1").unwrap();
    wheel(&bench.host, -2000.0);
    bench.settle();
    assert_eq!(top(&bench, "r0"), None, "its neighbours are gone");
    assert_eq!(top(&bench, "r2"), None);
    assert_eq!(top(&bench, "r1"), Some(at - 1000.0));
    let shown = top(&bench, "r26").expect("a row in view");
    assert_eq!(shown, at, "the rows in view stand where they did");
    // Older rows come in above: the focused one has another number now.
    let press = json!({"op":"act","css":"[data-testid=\"older\"]","action":{"kind":"click"}});
    bench.host.automation_request(&press).unwrap();
    bench.settle();
    assert_eq!(top(&bench, "r0"), None);
    assert!(
        top(&bench, "r1").is_some(),
        "the item is kept, not the number"
    );
    assert_eq!(edit(json!([typed("!")])), "a!b", "where the caret was");
}
