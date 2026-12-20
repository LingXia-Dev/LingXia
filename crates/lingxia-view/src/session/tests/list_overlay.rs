//! A conversation as an app builds it, through the whole host loop: a `<List anchor="end">` in a box
//! with a button over its bottom corner while the List is away from its end, fed by its own end
//! edges. Once nothing changes the frames stop, and the list stays at its end.
use super::*;
use crate::interaction::view::{Wheel, WheelPhase};

/// `next` applies the next step of a turn as an app sees it: the send asks for the end before the
/// message arrives, the conversation gets its thread (a new List), a placeholder row waits for the
/// reply, an approval card below the List comes and goes, and the reply streams in.
const PAGE: &str = r#"
const words=n=>Array.from({length:n},(_,i)=>['tent','stove','rain','jackets','torch','map'][i%6]).join(' ');
const TURN=['jump','user:2','thinking:1','card:1','card:0','item:6','item:3','item:9','stream:30','done:0'];
const STEPS=[...TURN,'key:0',...TURN,...TURN,...TURN];
let next=0;
const row=(n,k)=>({k:k??'r'+(next++),t:words(n)});
function render(){
  const list=useList();
  const rows=useLocal([]);
  const at=useLocal(0);
  const end=useLocal(true);
  const card=useLocal(false);
  const thread=useLocal('session');
  const items=rows.value;
  const atEnd=items.length===0||end.value;
  const step=()=>{
    const [op,arg]=STEPS[at.value].split(':');const n=Number(arg);at.set(at.value+1);
    const r=items.filter(x=>x.k!=='thinking');
    if(op==='jump')list.scrollToEnd();
    else if(op==='user')rows.set([...r,row(n)]);
    else if(op==='thinking')rows.set([...r,row(n,'thinking')]);
    else if(op==='card')card.set(!!n);
    else if(op==='item')rows.set([...items.slice(0,-1).filter(x=>x.k!=='thinking'),...(items.length&&items[items.length-1].k!=='thinking'?[items[items.length-1]]:[]),row(n),row(1,'thinking')]);
    else if(op==='stream'){const l=r.length-1;rows.set([...r.slice(0,l),{...r[l],t:r[l].t+' '+words(n)}]);}
    else if(op==='done')rows.set(r);
    else thread.set('thread');
  };
  return h('page',{},
    h('view',{style:{flexGrow:1,flexBasis:0,minHeight:0}},
      h('view',{style:{flexGrow:1,flexBasis:0,minHeight:0}},
        h(List,{key:thread.value,'data-testid':atEnd?'pinned':'loose',items,getKey:r=>r.k,anchor:'end',ref:list,
          renderItem:r=>h('view',{style:{alignSelf:'center',width:'100%',maxWidth:768,paddingLeft:4,paddingRight:4}},
            h('text',{'data-testid':r.k,style:{fontSize:16,lineHeight:'24px'}},r.t)),
          scrollEdgeAction:e=>{if(e.edge==='end'&&e.at!==end.value)end.set(e.at);},
          style:{flexGrow:1,flexBasis:0,minHeight:0,paddingTop:8,paddingBottom:8}}),
        atEnd?null:h('button',{'aria-label':'Latest','data-testid':'latest',onClick(){list.scrollToEnd();},
          style:{position:'absolute',bottom:12,right:12,width:40,height:40}},h('view',{style:{width:20,height:20}}))),
      card.value?h('view',{style:{height:120}}):null,
      h('button',{'data-testid':'next',onClick:step,style:{height:44}},'Next')));
}"#;

fn list(host: &ViewHost<Fake>) -> (String, f32, f32) {
    let snapshot = host.snapshot().unwrap();
    let node = snapshot
        .frame
        .nodes
        .iter()
        .find(|n| matches!(&*n.test_id, "pinned" | "loose"))
        .unwrap();
    let scroll = node.scroll.as_ref().unwrap();
    (
        node.test_id.to_string(),
        scroll.offset,
        scroll.max_offset.max(0.0),
    )
}

/// Runs posted work and vsyncs until quiet, as `Platform::settle`; fails past `limit` vsyncs
/// with what the last frames showed.
fn settle(platform: &Platform, host: &ViewHost<Fake>, what: &str, limit: usize) {
    let mut shown = Vec::new();
    loop {
        crate::session::host::decode::wait_idle();
        for worker in &platform.workers {
            let (done, wait) = std::sync::mpsc::channel();
            worker.run_background(move |_| {
                let _ = done.send(());
            });
            wait.recv_timeout(Duration::from_secs(30)).unwrap();
        }
        let mut ran = false;
        while let Ok(task) = platform.tasks.try_recv() {
            task();
            ran = true;
        }
        if std::mem::take(&mut host.adapter().log.lock().unwrap().vsync) {
            host.vsync();
            shown.push(list(host));
            assert!(
                shown.len() <= limit,
                "{what}: still presenting after {limit} frames; the last: {:?}",
                &shown[shown.len() - 8..]
            );
            ran = true;
        }
        if !ran {
            break;
        }
    }
}

/// The card shrinking the List moves its end, and the hold moves the list there; the page's
/// render that follows, before the host has shown that frame, must not read the host's older
/// offset as the reader leaving the end.
#[test]
fn a_conversation_under_its_overlay_settles_at_its_end() {
    let worker = ViewWorker::spawn("test-list-overlay").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(&worker, &source(PAGE), false);
    host.set_visible(true);
    settle(&platform, &host, "open", 12);
    for step in 0..41 {
        host.automation_request(&serde_json::json!({"op": "act", "css": "[data-testid=\"next\"]", "action": {"kind": "click"}}))
            .unwrap();
        settle(&platform, &host, &format!("step {step}"), 12);
        let (id, offset, end) = list(&host);
        assert!(
            id == "pinned" && (offset - end).abs() < 0.5,
            "step {step}: {id} at {offset} of {end}"
        );
    }
}

/// A chat transcript's turns: rows far off the 64 px estimate, a composer and header around a
/// List shorter than one answer, a thread arriving with the first send (a new List). A turn: the
/// send asks for the end, the user's row and a thinking row arrive, an approval card above the
/// composer shrinks the List and goes, a command row, thinking again, the answer replaces it and
/// streams in, and when it is done the same row grows by its copy button in one render. The second
/// turn's card comes back for the last step, so the List grows in the render the row does.
const TURNS: &str = r#"
const stream=Array.from({length:40},()=>'grow:12');
const TURN=['jump','user:44','thinking:30','card:1','card:0','item:52','answer:24',...stream,'final:34'];
const CARDED=['jump','user:44','thinking:30','card:1','card:0','item:52','answer:24',...stream,'card:1','finalcard:34'];
const STEPS=[...TURN,...CARDED,...TURN];
let next=0;
function render(){
  const list=useList();
  const rows=useLocal([]);
  const at=useLocal(0);
  const end=useLocal(true);
  const card=useLocal(false);
  const thread=useLocal('session');
  const items=rows.value;
  const atEnd=items.length===0||end.value;
  const step=()=>{
    const [op,arg]=STEPS[at.value].split(':');const n=Number(arg);at.set(at.value+1);
    const kept=items.filter(x=>x.k!=='thinking');
    const add=(h,k)=>({k:k??'r'+(next++),h});
    const grown=n=>{const l=items.length-1;return [...items.slice(0,l),{...items[l],h:items[l].h+n}];};
    if(op==='jump')list.scrollToEnd();
    else if(op==='user'){rows.set([...kept,add(n)]);thread.set('thread');}
    else if(op==='thinking')rows.set([...kept,add(n,'thinking')]);
    else if(op==='card')card.set(!!n);
    else if(op==='item')rows.set([...kept,add(n),add(30,'thinking')]);
    else if(op==='answer')rows.set([...kept,add(n)]);
    else if(op==='grow'||op==='final')rows.set(grown(n));
    else {rows.set(grown(n));card.set(false);}
  };
  return h('page',{},
    h('view',{style:{height:60}}),
    h('view',{style:{flexGrow:1,flexBasis:0,minHeight:0}},
      h('view',{style:{flexGrow:1,flexBasis:0,minHeight:0}},
        h(List,{key:thread.value,'data-testid':atEnd?'pinned':'loose',items,getKey:r=>r.k,anchor:'end',ref:list,
          renderItem:r=>h('view',{style:{alignSelf:'center',width:'100%',maxWidth:768,paddingLeft:4,paddingRight:4}},
            h('view',{'data-testid':r.k,style:{height:r.h}})),
          scrollEdgeAction:e=>{if(e.edge==='end'&&e.at!==end.value)end.set(e.at);},
          style:{flexGrow:1,flexBasis:0,minHeight:0,paddingTop:8,paddingBottom:8}}),
        atEnd?null:h('button',{'aria-label':'Latest','data-testid':'latest',onClick(){list.scrollToEnd();},
          style:{position:'absolute',bottom:12,right:12,width:40,height:40}},h('view',{style:{width:20,height:20}}))),
      card.value?h('view',{style:{height:120}}):null,
      h('button',{'data-testid':'next',onClick:step,style:{height:44}},'Next'),
      h('view',{style:{height:60}})));
}"#;
/// Where each turn of `TURNS` ends, and the step of the third turn's answer the reader scrolls at.
const TURN_ENDS: [usize; 3] = [47, 96, 144];
const READER_STEP: usize = 124;

/// Posted work, then a vsync only when `present`: steps land between frames, as streamed ones do.
fn pump(platform: &Platform, host: &ViewHost<Fake>, present: bool) -> Option<(String, f32, f32)> {
    for worker in &platform.workers {
        let (done, wait) = std::sync::mpsc::channel();
        worker.run_background(move |_| {
            let _ = done.send(());
        });
        wait.recv_timeout(Duration::from_secs(30)).unwrap();
    }
    while let Ok(task) = platform.tasks.try_recv() {
        task();
    }
    if present && std::mem::take(&mut host.adapter().log.lock().unwrap().vsync) {
        host.vsync();
        return Some(list(host));
    }
    None
}

/// The List's centre in device pixels.
fn list_centre(host: &ViewHost<Fake>) -> [f32; 2] {
    let (id, _, _) = list(host);
    let node = host
        .automation_request(
            &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
        )
        .unwrap();
    let r = |key: &str| node["rect"][key].as_f64().unwrap() as f32;
    [
        (r("left") + r("width") / 2.0) * 2.0,
        (r("top") + r("height") / 2.0) * 2.0,
    ]
}

/// The reader's precise wheel over the List; a positive `dy` scrolls up.
fn wheel(host: &ViewHost<Fake>, dy: f32) {
    let [x, y] = list_centre(host);
    host.wheel(Wheel {
        x,
        y,
        dx: 0.0,
        dy,
        precise: true,
        phase: WheelPhase::Changed,
        modifiers: Default::default(),
        touchpad_pinch: false,
    });
}

/// Turns of `TURNS`, steps arriving faster than frames present: an older frame presenting while a
/// newer one holds the list further down must not let go of the end, and nor may the end moving
/// either way between frames. Every frame shown in the first two turns is at the end. Midway
/// through the third answer the reader scrolls up: from there the list stays where they put it
/// and the button shows.
#[test]
fn a_streamed_turn_never_leaves_the_end() {
    let worker = ViewWorker::spawn("test-list-turns").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(&worker, &source(TURNS), false);
    host.set_visible(true);
    settle(&platform, &host, "open", 12);
    let mut frames = Vec::new();
    let mut read = None;
    for step in 0..=TURN_ENDS[2] {
        host.automation_request(&serde_json::json!({"op": "act", "css": "[data-testid=\"next\"]", "action": {"kind": "click"}}))
            .unwrap();
        frames.extend(pump(&platform, &host, step % 2 == 1).map(|f| (step, f)));
        if step == READER_STEP {
            wheel(&host, 200.0);
        }
        // A few more steps land before a frame shows the scroll; then where the reader put it.
        if step == READER_STEP + 3 {
            settle(&platform, &host, "the reader's scroll", 12);
            read = Some(list(&host));
        }
        if let Some(turn) = TURN_ENDS[..2].iter().position(|end| *end == step) {
            settle(&platform, &host, &format!("turn {turn}"), 12);
            let (id, offset, end) = list(&host);
            assert!(
                id == "pinned" && (offset - end).abs() < 0.5,
                "after turn {turn}: {id} at {offset} of {end}; frames {:?}",
                &frames[frames.len().saturating_sub(40)..]
            );
        }
    }
    let left: Vec<_> = frames
        .iter()
        .filter(|(step, (_, offset, end))| *step < READER_STEP && (offset - end).abs() >= 0.5)
        .collect();
    assert!(left.is_empty(), "frames away from the end: {left:?}");
    settle(&platform, &host, "turn 2", 12);
    let (id, offset, end) = list(&host);
    let (read_id, read, read_end) = read.unwrap();
    assert!(
        read_id == "loose" && read < read_end - 50.0,
        "the reader's scroll: {read_id} at {read} of {read_end}"
    );
    assert!(
        id == "loose" && (offset - read).abs() < 0.5,
        "the reader scrolled to {read}: {id} at {offset} of {end}"
    );
    let latest = host
        .automation_request(&serde_json::json!({"op": "query", "css": "[data-testid=\"latest\"]"}))
        .unwrap();
    assert_eq!(latest["exists"], true, "the button shows");
}

/// Midway through the third answer the reader scrolls up, then back down to the bottom while the
/// answer still streams, in a step whose frame has not shown: the bottom the host has predates
/// the newest end, and reaching it holds the end again.
#[test]
fn a_reader_back_at_the_bottom_mid_stream_holds_the_end_again() {
    let worker = ViewWorker::spawn("test-list-reattach").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(&worker, &source(TURNS), false);
    host.set_visible(true);
    settle(&platform, &host, "open", 12);
    for step in 0..=TURN_ENDS[2] {
        host.automation_request(&serde_json::json!({"op": "act", "css": "[data-testid=\"next\"]", "action": {"kind": "click"}}))
            .unwrap();
        pump(&platform, &host, step % 2 == 1);
        if step == READER_STEP {
            wheel(&host, 200.0);
        }
        if step == READER_STEP + 3 {
            settle(&platform, &host, "the reader's scroll", 12);
            let (id, offset, end) = list(&host);
            assert_eq!(id, "loose", "the reader left the end: at {offset} of {end}");
        }
        if step == READER_STEP + 4 {
            wheel(&host, -5000.0);
        }
        if TURN_ENDS[..2].contains(&step) {
            settle(&platform, &host, &format!("step {step}"), 12);
        }
    }
    settle(&platform, &host, "turn 2", 12);
    let (id, offset, end) = list(&host);
    assert!(
        id == "pinned" && (offset - end).abs() < 0.5,
        "back at the bottom mid-stream: {id} at {offset} of {end}"
    );
}
