//! A conversation on `<List anchor="end">`: rows that measure other than the estimate and grow at
//! the end, a reader who scrolls away and back, and the page's own moves through its `useList`
//! handle, with scroll edges delivered as a host delivers them from presented frames.
use crate::ViewSession;
use crate::interaction::{frame::PresentedFrame, reach::ReachTracker};
use std::collections::HashMap;

/// Rows are `globalThis.rows`, `{k, h}` keyed by `k`; `add`, `grow`, `older` and `drop` change
/// them, and `list` is the List's handle.
const PAGE: &str = r#"
globalThis.next=0;
globalThis.row=h=>({k:'r'+(globalThis.next++),h});
globalThis.rows=[row(90),row(150)];
globalThis.add=(...hs)=>{globalThis.rows=[...globalThis.rows,...hs.map(row)];};
globalThis.grow=d=>{const r=globalThis.rows.slice(),last=r.length-1;r[last]={...r[last],h:r[last].h+d};globalThis.rows=r;};
globalThis.older=n=>{globalThis.rows=[...Array.from({length:n},(_,i)=>({k:'o'+(globalThis.next++),h:45+i*9})),...globalThis.rows];};
globalThis.drop=n=>{globalThis.rows=globalThis.rows.slice(n);};
function render(){
  const list=useList();
  globalThis.list=list;
  const items=Object.freeze(globalThis.rows.map(r=>Object.freeze({...r})));
  return h('page',{},
    h(List,{'data-testid':'messages',items,getKey:r=>r.k,anchor:'end',ref:list,
      renderItem:r=>h('view',{'data-testid':r.k,style:{height:r.h}}),
      scrollEdgeAction:()=>{},style:{flexGrow:1,flexBasis:0}}),
    h('view',{style:{height:60}}));
}"#;

/// Twenty more rows of mixed heights, so the list is taller than its box.
const LONG: &str = "add(...Array.from({length:20},(_,i)=>40+i*7))";

/// A host for one page: it scrolls each list where a frame put it, presents the frame and
/// delivers the edges it reached.
struct Host {
    page: ViewSession,
    reach: ReachTracker,
    offsets: HashMap<String, f32>,
    /// Each scroll's bottom in the frame shown last.
    bottoms: HashMap<String, f32>,
    /// Scrolls a presented frame started a glide on, until `glide` lands it.
    gliding: std::collections::HashSet<String>,
    edges: Vec<String>,
    /// The reader scrolled since the last frame.
    by_reader: bool,
}

struct Shown {
    offset: f32,
    end: f32,
    /// Where a glide the frame asks for is going.
    glide: Option<f32>,
    /// Each row's top on the page, by key.
    rows: HashMap<String, f32>,
}

impl Shown {
    fn at_end(&self) -> bool {
        (self.offset - self.end).abs() < 0.5
    }
}

impl Host {
    fn new() -> Self {
        let mut host = Self {
            page: ViewSession::new(&super::source(PAGE)).unwrap(),
            reach: ReachTracker::default(),
            offsets: HashMap::new(),
            bottoms: HashMap::new(),
            gliding: Default::default(),
            edges: Vec::new(),
            by_reader: false,
        };
        host.settle("");
        host
    }

    /// Runs `script`, then frames until the page asks for none.
    fn settle(&mut self, script: &str) -> Shown {
        self.page.eval(script).unwrap();
        for _ in 0..12 {
            // As the host does: the frame after a drag names the regions the reader moved, and
            // whether each is at its bottom.
            self.page.set_scroll_moves(if self.by_reader {
                self.offsets
                    .iter()
                    .map(|(id, at)| (id.clone(), *at >= self.bottoms[id] - 1.0))
                    .collect()
            } else {
                Default::default()
            });
            self.page.set_gliding(self.gliding.clone());
            let frame = self
                .page
                .prepare_native(300, 500, 1.0, true, Some(&self.offsets), Ok)
                .unwrap();
            let generation = self.page.generation();
            self.page
                .animation_presented(
                    crate::session::lifecycle::SurfaceTicket::new(1),
                    generation,
                    std::time::Duration::ZERO,
                )
                .unwrap();
            for node in frame.nodes.iter() {
                if let Some(scroll) = &node.scroll {
                    self.offsets.insert(
                        scroll.id.clone(),
                        scroll.offset.clamp(0.0, scroll.max_offset.max(0.0)),
                    );
                    self.bottoms
                        .insert(scroll.id.clone(), scroll.max_offset.max(0.0));
                    if scroll.glide.is_some() {
                        self.gliding.insert(scroll.id.clone());
                    }
                }
            }
            let presented = PresentedFrame::new(generation, 1.0, frame.nodes.clone());
            let by_reader = std::mem::take(&mut self.by_reader);
            let edges = self.reach.presented(&presented, |_| by_reader).edges;
            if edges.is_empty() {
                let scroll = frame
                    .nodes
                    .iter()
                    .find(|n| n.test_id == "messages")
                    .and_then(|n| n.scroll.as_ref())
                    .unwrap();
                let rows = frame
                    .nodes
                    .iter()
                    .filter(|n| n.test_id.starts_with('r') || n.test_id.starts_with('o'))
                    .map(|n| (n.test_id.to_string(), n.bounds[1]))
                    .collect();
                return Shown {
                    offset: scroll.offset,
                    end: scroll.max_offset.max(0.0),
                    glide: scroll.glide.as_ref().map(|glide| glide.to),
                    rows,
                };
            }
            for edge in edges {
                self.edges.push(edge.payload.clone());
                self.page.scroll_edge(generation, &edge).unwrap();
            }
        }
        panic!("the page never settles: {:#?}", self.edges);
    }

    /// The reader drags the list to `offset`, which ends a glide.
    fn drag(&mut self, offset: f32) -> Shown {
        self.gliding.clear();
        for value in self.offsets.values_mut() {
            *value = offset;
        }
        self.by_reader = true;
        self.settle("")
    }

    /// Steps a glide the last frame asked for in `steps` frames, aiming each at where the
    /// previous frame said it goes, as the host does. Returns each frame's aim.
    fn glide(&mut self, mut shown: Shown, steps: usize) -> (Shown, Vec<f32>) {
        let from = shown.offset;
        let mut aims = Vec::new();
        for step in 1..=steps {
            let to = shown.glide.expect("a glide the host steps");
            aims.push(to);
            let at = from + (to - from) * step as f32 / steps as f32;
            for value in self.offsets.values_mut() {
                *value = at;
            }
            shown = self.settle("");
        }
        self.gliding.clear();
        (shown, aims)
    }
}

/// Turns of a conversation: a message, then an answer that streams in, every row measuring other
/// than the estimate. The list shows its end after every frame, and nothing it did reports
/// leaving the end.
#[test]
fn a_conversation_stays_at_its_end_as_answers_stream_in() {
    let mut host = Host::new();
    for turn in 0..4 {
        for (step, script) in std::iter::once("add(60, 30)")
            .chain(std::iter::repeat_n("grow(70)", 6))
            .enumerate()
        {
            let shown = host.settle(script);
            assert!(
                shown.at_end(),
                "turn {turn}, step {step}: at {} of {}; edges {:#?}",
                shown.offset,
                shown.end,
                host.edges
            );
        }
    }
    assert!(
        !host
            .edges
            .iter()
            .any(|edge| edge.contains(r#""at":false"#) && edge.contains(r#""edge":"end""#)),
        "{:#?}",
        host.edges
    );
}

/// A request to the last row's end is a move, not a new resting rule: rows that arrive next
/// are still followed.
#[test]
fn a_request_to_the_last_row_leaves_the_list_following() {
    let mut host = Host::new();
    host.settle(LONG);
    let shown = host.settle("list.scrollToIndex(globalThis.rows.length-1,{align:'end'})");
    assert!(shown.at_end());
    for script in ["add(80)", "grow(120)", "add(40, 40)"] {
        let shown = host.settle(script);
        assert!(
            shown.at_end(),
            "{script}: at {} of {}",
            shown.offset,
            shown.end
        );
    }
}

/// Moved away by `scrollToIndex`, the list holds the row in view as rows arrive; back at its end
/// by the reader's drag, it follows again.
#[test]
fn back_at_its_end_after_scroll_to_index_it_follows_again() {
    let mut host = Host::new();
    host.settle(LONG);
    let shown = host.settle("list.scrollToIndex(0)");
    assert!(shown.offset < 0.5);
    let shown = host.settle("add(80)");
    assert!(shown.offset < 0.5, "it holds the row it went to");
    let end = shown.end;
    assert!(host.drag(end).at_end());
    for script in ["add(80)", "grow(90)"] {
        let shown = host.settle(script);
        assert!(
            shown.at_end(),
            "{script}: at {} of {}",
            shown.offset,
            shown.end
        );
    }
}

/// A request made as the last row grows wins over the hold at the end in its frame.
#[test]
fn a_request_wins_over_the_hold_at_the_end_in_its_frame() {
    let mut host = Host::new();
    host.settle(LONG);
    let shown = host.settle("grow(200);list.scrollToIndex(0)");
    assert!(shown.offset < 0.5, "at {}", shown.offset);
    let shown = host.settle("grow(50)");
    assert!(shown.offset < 0.5, "at {}", shown.offset);
}

/// `scrollToEnd` from further up lands on the end of the render it causes, rows added with it
/// included, and the list follows from there.
#[test]
fn scroll_to_end_lands_on_the_end_of_the_render_it_causes() {
    let mut host = Host::new();
    host.settle(LONG);
    host.drag(100.0);
    let shown = host.settle("add(70, 70, 70);list.scrollToEnd()");
    assert!(shown.at_end(), "at {} of {}", shown.offset, shown.end);
    let shown = host.settle("add(80)");
    assert!(
        shown.at_end(),
        "it follows: at {} of {}",
        shown.offset,
        shown.end
    );
}

/// A gliding `scrollToEnd` re-aims as the rows it passes are measured, lands on the end, and
/// the list follows from there.
#[test]
fn a_gliding_scroll_to_end_re_aims_as_rows_are_measured() {
    let mut host = Host::new();
    host.settle(&format!("{LONG};{LONG}"));
    host.drag(0.0);
    let shown = host.settle("add(300, 300);list.scrollToEnd({durationMs:300})");
    assert!(shown.offset < 0.5, "a glide does not jump");
    let (shown, aims) = host.glide(shown, 6);
    assert!(
        aims.windows(2).any(|w| (w[0] - w[1]).abs() > 0.5),
        "the aim moves as rows are measured: {aims:?}"
    );
    assert!(
        shown.at_end(),
        "at {} of {}; aims {aims:?}",
        shown.offset,
        shown.end
    );
    let shown = host.settle("add(80)");
    assert!(
        shown.at_end(),
        "it follows: at {} of {}",
        shown.offset,
        shown.end
    );
}

/// A glide from the end to the first row lands there and stays there as rows arrive: the hold
/// at the end does not pull it back.
#[test]
fn a_glide_away_from_the_end_stays_where_it_lands() {
    let mut host = Host::new();
    host.settle(&format!("{LONG};{LONG}"));
    let shown = host.settle("list.scrollToIndex(0,{durationMs:300})");
    assert!(shown.at_end(), "a glide does not jump");
    let (shown, _) = host.glide(shown, 6);
    assert!(shown.offset < 0.5, "landed at {}", shown.offset);
    let shown = host.settle("add(80)");
    assert!(
        shown.offset < 0.5,
        "after a row arrives: at {}",
        shown.offset
    );
}

/// Only the reader's scrolling reports `reason: "scroll"`; the page's own moves say `layout`.
#[test]
fn only_the_readers_scroll_reports_a_scroll() {
    let mut host = Host::new();
    host.settle(LONG);
    host.edges.clear();
    let shown = host.settle("list.scrollToIndex(0)");
    assert!(shown.offset < 0.5);
    assert_eq!(
        host.edges,
        [
            r#"{"edge":"start","at":true,"reason":"layout"}"#,
            r#"{"edge":"end","at":false,"reason":"layout"}"#
        ]
    );
    assert!(host.settle("list.scrollToEnd()").at_end());
    host.edges.clear();
    host.drag(100.0);
    assert_eq!(
        host.edges,
        [r#"{"edge":"end","at":false,"reason":"scroll"}"#]
    );
}

/// Read further up, the reader's row stays where it is on screen as the last row grows, older
/// rows arrive above and the oldest are dropped.
#[test]
fn a_reader_further_up_keeps_their_row_in_place() {
    let mut host = Host::new();
    host.settle(&format!("{LONG};{LONG}"));
    let shown = host.drag(400.0);
    let (key, top) = shown
        .rows
        .iter()
        .filter(|(_, top)| **top >= 0.0)
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map(|(key, top)| (key.clone(), *top))
        .unwrap();
    for script in [
        "grow(90)",
        "add(80)",
        "older(5)",
        "drop(3)",
        "older(2);drop(4)",
    ] {
        let shown = host.settle(script);
        assert!(!shown.at_end(), "{script}");
        assert!(
            (shown.rows[&key] - top).abs() < 0.5,
            "{script}: row {key} at {} instead of {top}",
            shown.rows[&key]
        );
    }
}
