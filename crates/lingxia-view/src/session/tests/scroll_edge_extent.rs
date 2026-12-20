//! `scrollEdgeAction` reports an edge again after a layout that changes the content's extent while
//! the scroll is still at it, on a plain scroll and a virtual list.
use crate::ViewSession;
use crate::interaction::{frame::PresentedFrame, reach::ReachTracker};
use crate::session::lifecycle::CommitTicket;
use std::collections::HashMap;

/// `n` rows of 40 in a 200-high region; the last row is `last` high.
fn feed(list: bool) -> ViewSession {
    let rows =
        "(i)=>h('view',{key:String(i),style:{height:i===globalThis.n-1?globalThis.last:40}})";
    let region = if list {
        format!(
            "h(listTag,{{'data-testid':'feed',count:globalThis.n,style:{{height:200}},scrollEdgeAction(){{}},row:{rows}}})"
        )
    } else {
        format!(
            "h('scroll',{{'data-testid':'feed',style:{{height:200}},scrollEdgeAction(){{}}}},...Array.from({{length:globalThis.n}},(_,i)=>({rows})(i)))"
        )
    };
    let module = super::source(&format!(
        "globalThis.n=3;globalThis.last=40;function render(){{return h('page',{{}},{region})}}"
    ));
    ViewSession::new(&module).unwrap()
}

struct Edges {
    page: ViewSession,
    reach: ReachTracker,
    commit: u64,
}

impl Edges {
    /// Lays out after `script`, at `offset` if given, and returns what the tracker tells.
    fn told(&mut self, script: &str, offset: Option<f32>) -> Vec<String> {
        self.page.eval(script).unwrap();
        let mut frame = self.page.layout(200, 400, 1.0).unwrap();
        if let Some(offset) = offset {
            let id = scroll(&frame).id.clone();
            frame = self
                .page
                .prepare_native(
                    200,
                    400,
                    1.0,
                    false,
                    Some(&HashMap::from([(id, offset)])),
                    Ok,
                )
                .unwrap();
        }
        self.commit += 1;
        let presented =
            PresentedFrame::new(CommitTicket::new(self.commit), 1.0, frame.nodes.clone());
        // An offset the test sets is the reader's scroll.
        self.reach
            .presented(&presented, |_| offset.is_some())
            .edges
            .into_iter()
            .map(|edge| edge.payload)
            .collect()
    }

    fn end(&mut self) -> f32 {
        scroll(&self.page.layout(200, 400, 1.0).unwrap()).max_offset
    }
}

fn scroll(frame: &crate::DisplayList) -> &crate::scene::node::ScrollSnapshot {
    frame
        .nodes
        .iter()
        .find(|n| n.test_id == "feed")
        .and_then(|n| n.scroll.as_ref())
        .unwrap()
}

const END: &str = r#"{"edge":"end","at":true,"reason":"scroll"}"#;
const LEFT_START: &str = r#"{"edge":"start","at":false,"reason":"scroll"}"#;
const LEFT_END: &str = r#"{"edge":"end","at":false,"reason":"scroll"}"#;
// Left by growing, not by the reader.
const GREW_PAST_END: &str = r#"{"edge":"end","at":false,"reason":"layout"}"#;
// Told on mount, or again for an edge it is still at because the content changed under it.
const STILL_START: &str = r#"{"edge":"start","at":true,"reason":"layout"}"#;
const STILL_END: &str = r#"{"edge":"end","at":true,"reason":"layout"}"#;

#[test]
fn an_edge_reports_again_when_the_content_changes_under_it() {
    for list in [false, true] {
        let kind = if list { "list" } else { "scroll" };
        let mut edges = Edges {
            page: feed(list),
            reach: ReachTracker::default(),
            commit: 0,
        };
        assert_eq!(
            edges.told("", None),
            [STILL_START, STILL_END],
            "{kind}: mount"
        );
        assert_eq!(
            edges.told("globalThis.n=4", None),
            [STILL_START, STILL_END],
            "{kind}: a row added that still fits asks again"
        );
        assert!(
            edges.told("globalThis.n=4", None).is_empty(),
            "{kind}: a load that added nothing cannot loop"
        );
        assert_eq!(
            edges.told("globalThis.last=20", None),
            [STILL_START, STILL_END],
            "{kind}: an end row that shrank asks again"
        );
        assert_eq!(
            edges.told("globalThis.n=3", None),
            [STILL_START, STILL_END],
            "{kind}: an end row removed asks again"
        );
        assert_eq!(
            edges.told("globalThis.n=20;globalThis.last=40", None),
            [STILL_START, GREW_PAST_END],
            "{kind}: grown past the viewport, it is still at its start and leaves its end"
        );
        let end = edges.end();
        assert_eq!(
            edges.told("", Some(end)),
            [LEFT_START, END],
            "{kind}: scrolled to its end"
        );
        assert_eq!(
            edges.told("globalThis.last=20", None),
            [STILL_END],
            "{kind}: the end row shrank while at the end"
        );
        assert_eq!(
            edges.told("", Some(100.0)),
            [LEFT_END],
            "{kind}: scrolled to the middle"
        );
        assert!(
            edges.told("globalThis.n=30", None).is_empty(),
            "{kind}: rows added in mid-list report nothing"
        );
    }
}
