//! A field whose value is refused is left off its node; the rest of the page renders.
use crate::ViewSession;
use crate::protocol::field;
use crate::session::tests::source;

#[test]
fn a_refused_value_leaves_its_node_ringed_and_the_page_rendered() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('page',{},h('view',{'data-testid':'bad',style:{display:'grid',gridTemplateColumns:'repeat(auto-fill, 1fr)',height:20}}),h('text',{'data-testid':'fine'},'Still here'))}",
    ))
    .unwrap();
    let display = page.layout(300, 300, 1.0).expect("the page still renders");
    assert!(display.nodes.iter().any(|node| node.test_id == "fine"));
    let records = page.paint_records.as_deref().unwrap();
    let bad = records
        .iter()
        .find(|record| &*record.test_id == "bad")
        .unwrap();
    assert!(
        bad.get(field::GRID_TEMPLATE_COLUMNS).is_none(),
        "the refused tracks are left off"
    );
    assert!(bad.get(field::HEIGHT).is_some(), "its other fields stay");
    assert!(bad.get(field::RING).is_some(), "it is ringed");
    let refusals = page.take_refusals();
    assert_eq!(refusals.len(), 1);
    assert!(
        refusals[0].contains("data-testid=\"bad\"") && refusals[0].contains("VIEW_GRID"),
        "{refusals:?}"
    );
    page.layout(300, 300, 1.0).unwrap();
    assert!(
        page.take_refusals().is_empty(),
        "each refusal is logged once"
    );
}

#[test]
fn a_style_value_the_runtime_refuses_leaves_its_node_ringed_and_the_page_rendered() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('page',{},h('view',{'data-testid':'bad',style:{width:'wide',height:20}}),h('text',{'data-testid':'fine'},'Still here'))}",
    ))
    .unwrap();
    let display = page.layout(300, 300, 1.0).expect("the page still renders");
    assert!(display.nodes.iter().any(|node| node.test_id == "fine"));
    let records = page.paint_records.as_deref().unwrap();
    let bad = records
        .iter()
        .find(|record| &*record.test_id == "bad")
        .unwrap();
    assert!(
        bad.get(field::WIDTH).is_none(),
        "the refused width is left off"
    );
    assert!(bad.get(field::HEIGHT).is_some(), "its other fields stay");
    assert!(bad.get(field::RING).is_some(), "it is ringed");
}
