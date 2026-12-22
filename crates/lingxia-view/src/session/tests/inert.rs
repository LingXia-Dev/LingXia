//! `<view inert>`: an inert subtree takes no taps and leaves the accessibility tree.
use crate::ViewSession;
use crate::interaction::frame::PresentedFrame;
use crate::session::lifecycle::CommitTicket;
use crate::session::tests::source;

fn frame(render: &str) -> PresentedFrame {
    let mut page = ViewSession::new(&source(render)).unwrap();
    let display = page.layout(300, 300, 1.0).unwrap();
    PresentedFrame::new(CommitTicket::new(1), 1.0, display.nodes)
}

/// A 60 x 40 button at the page's top-left inside a view with `wrap` props.
fn button(wrap: &str) -> String {
    format!(
        "function render(){{return h('page',{{}},h('view',{{{wrap}}},h('button',{{'data-testid':'go',onClick(){{}},style:{{width:60,height:40}}}},'Go')))}}"
    )
}

#[test]
fn an_inert_view_keeps_taps_and_assistive_tech_from_its_controls() {
    let live = frame(&button(""));
    assert!(
        live.hit([20.0, 20.0]).is_some(),
        "the control takes the tap"
    );
    let inert = frame(&button("inert:true"));
    assert_eq!(
        inert.hit([20.0, 20.0]),
        None,
        "its inert ancestor keeps the tap"
    );
    let node = inert.nodes.iter().find(|n| n.test_id == "go").unwrap();
    assert!(node.inert && node.accessibility_hidden == Some(true));
}

#[test]
fn inert_takes_a_boolean_on_a_view_only() {
    let refused = |element: &str| {
        let render = format!("function render(){{return h('page',{{}},h({element}))}}");
        match ViewSession::new(&source(&render)) {
            Err(error) => error,
            Ok(mut page) => page.layout(100, 100, 1.0).err().unwrap_or_default(),
        }
    };
    assert!(refused("'view',{inert:1}").contains("inert"));
    assert!(refused("'text',{inert:true},'x'").contains("inert"));
}
