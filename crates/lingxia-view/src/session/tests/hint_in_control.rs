//! A hint written inside a pressable control: it opens under a resting pointer and never on a
//! held finger, a press on it or away from it does what it would outside the control, it paints
//! free of the control's effects and press state, and it stays out of the control's name. A
//! control's name and description read a descendant's label in place of its text.
use super::*;
use crate::interaction::view::Key;
use crate::semantics::projection::SemanticNode;

fn shown(
    platform: &Platform,
    worker: &Arc<ViewWorker>,
    render: &str,
    fine: bool,
) -> ViewHost<Fake> {
    let host = platform.host(worker, &source(render), false);
    if let Some(environment) = host.adapter().environment.lock().unwrap().as_mut() {
        environment.value.pointer = if fine {
            crate::protocol::env::Pointer::Fine
        } else {
            crate::protocol::env::Pointer::Coarse
        };
    }
    host.set_visible(true);
    platform.settle(&[&host]);
    run_frames(platform, &host, 2);
    host
}

fn failure(host: &ViewHost<Fake>) -> String {
    format!("{:?}", host.adapter().log.lock().unwrap().recovery)
}

fn semantic(host: &ViewHost<Fake>, id: &str) -> SemanticNode {
    let failed = failure(host);
    host.semantics(|projection, _| {
        let projection = projection.unwrap_or_else(|| panic!("no projection: {failed}"));
        let index = projection
            .frame
            .nodes
            .iter()
            .position(|node| node.test_id == id)
            .unwrap_or_else(|| panic!("no {id}: {failed}"));
        projection.node(projection.ids.id(index).unwrap()).unwrap()
    })
}

/// `id`'s laid-out bounds, logical.
fn bounds(host: &ViewHost<Fake>, id: &str) -> [f32; 4] {
    let failed = failure(host);
    host.semantics(|projection, _| {
        let projection = projection.unwrap_or_else(|| panic!("no projection: {failed}"));
        projection
            .frame
            .nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap_or_else(|| panic!("no {id}: {failed}"))
            .bounds
    })
}

fn query(host: &ViewHost<Fake>, id: &str) -> serde_json::Value {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap_or(serde_json::Value::Null)
}

fn is_open(host: &ViewHost<Fake>, id: &str) -> bool {
    query(host, id)["rect"].is_object()
}

/// The centre of `id`, in device pixels (the fake display is 2x).
fn centre(host: &ViewHost<Fake>, id: &str) -> [f32; 2] {
    let [x, y, w, h] = bounds(host, id);
    [(x + w / 2.0) * 2.0, (y + h / 2.0) * 2.0]
}

fn pointer(host: &ViewHost<Fake>, phase: PointerPhase, [x, y]: [f32; 2]) {
    host.pointer(Pointer {
        phase,
        x,
        y,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    });
}

fn tap(platform: &Platform, host: &ViewHost<Fake>, at: [f32; 2]) {
    pointer(host, PointerPhase::Down, at);
    pointer(host, PointerPhase::Up, at);
    platform.settle(&[host]);
    run_frames(platform, host, 4);
}

fn wait(platform: &Platform, host: &ViewHost<Fake>, ms: u64) {
    platform.advance(Duration::from_millis(ms));
    platform.settle(&[host]);
    run_frames(platform, host, 4);
}

fn red(host: &ViewHost<Fake>) -> bool {
    let rects = host.adapter().log.lock().unwrap().rects.clone();
    rects.iter().any(|(color, _)| color[..3] == [255, 0, 0])
}

/// A pressable row on the 100 x 200 pt fake display: its name, then a short time that names the
/// full one and hints it.
const ROW: &str = "function render(){const n=useLocal(0);const menu=useLocal(0);return h('page',{},\
    h('button',{'data-testid':'row','aria-label':'Session',onClick(){n.set(n.value+1)},onContextMenu(){menu.set(menu.value+1)},style:{width:100,height:140,alignItems:'start'}},\
      h('text',{style:{height:20}},'Session'),\
      h('text',{'data-testid':'when',interestFor:'full','aria-label':'5 December 2026, 09:30',style:{width:60,height:30}},'2h ago'),\
      h('popover',{id:'full',mode:'hint','data-testid':'full',style:{width:60,height:30,backgroundColor:'#ff0000'}},h('text',{},'5 December 2026, 09:30'))),\
    h('text',{'data-testid':'log'},n.value+' '+menu.value))}";

#[test]
fn a_hint_inside_a_pressable_row_opens_under_a_resting_pointer_and_a_press_on_it_leaves_the_row_alone()
 {
    let worker = ViewWorker::spawn("test-hint-in-row").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(&platform, &worker, ROW, true);
    host.hover(Some(centre(&host, "when")));
    wait(&platform, &host, 300);
    assert!(!red(&host), "not before its delay");
    wait(&platform, &host, 300);
    assert!(
        red(&host),
        "a resting pointer on the time shows the hint: {}",
        failure(&host)
    );
    tap(&platform, &host, centre(&host, "full"));
    assert_eq!(
        query(&host, "log")["text"],
        "0 0",
        "a press on the hint presses nothing"
    );
    assert!(is_open(&host, "full"), "and keeps it open");
    // Device pixels: the bottom of the row, clear of the time and its hint.
    host.hover(Some([100.0, 260.0]));
    tap(&platform, &host, [100.0, 260.0]);
    assert_eq!(
        query(&host, "log")["text"],
        "1 0",
        "a press on the row away from the time presses it once"
    );
    wait(&platform, &host, 300);
    assert!(!is_open(&host, "full"), "and closes the hint");
}

#[test]
fn a_held_finger_on_a_hint_trigger_inside_a_pressable_row_asks_for_the_rows_menu_and_shows_no_hint()
{
    let worker = ViewWorker::spawn("test-hint-in-row-touch").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(&platform, &worker, ROW, false);
    let at = centre(&host, "when");
    pointer(&host, PointerPhase::Down, at);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    host.long_press();
    wait(&platform, &host, 0);
    pointer(&host, PointerPhase::Up, at);
    wait(&platform, &host, 600);
    assert_eq!(
        query(&host, "log")["text"],
        "0 1",
        "the row's menu, once: {}",
        failure(&host)
    );
    assert!(!red(&host), "the finger asked for the menu, not the hint");
}

#[test]
fn a_held_finger_on_a_hint_trigger_in_a_row_without_a_menu_shows_no_hint_and_presses_the_row_once()
{
    let worker = ViewWorker::spawn("test-hint-in-row-no-menu").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        &ROW.replace("onContextMenu(){menu.set(menu.value+1)},", ""),
        false,
    );
    let at = centre(&host, "when");
    pointer(&host, PointerPhase::Down, at);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    host.long_press();
    wait(&platform, &host, 600);
    assert!(
        !red(&host),
        "a held finger in a control is the control's, not the hint's"
    );
    pointer(&host, PointerPhase::Up, at);
    wait(&platform, &host, 600);
    assert_eq!(
        query(&host, "log")["text"],
        "1 0",
        "the row presses once on release: {}",
        failure(&host)
    );
    assert!(!red(&host), "and the hint stays closed");
}

#[test]
fn keyboard_focus_on_a_control_nested_in_a_row_opens_its_hint() {
    let worker = ViewWorker::spawn("test-nested-hint-focus").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){return h('page',{},\
          h('button',{'data-testid':'row','aria-label':'Session',onClick(){},style:{width:100,height:60}},h('text',{},'Session'),\
            h('button',{'data-testid':'delete','aria-label':'Delete',interestFor:'why',onClick(){},style:{width:40,height:20}},'x'),\
            h('popover',{id:'why',mode:'hint','data-testid':'why',style:{width:60,height:30,backgroundColor:'#ff0000'}},h('text',{},'Delete this conversation'))))}",
        true,
    );
    assert!(!is_open(&host, "why"));
    host.key(Key::Tab, false, false);
    wait(&platform, &host, 0);
    host.key(Key::Tab, false, false);
    wait(&platform, &host, 1000);
    assert!(
        is_open(&host, "why") && red(&host),
        "focus on the nested control shows its hint: {}",
        failure(&host)
    );
}

#[test]
fn a_controls_name_leaves_out_what_is_not_displayed_or_inert() {
    let worker = ViewWorker::spawn("test-control-name-unspoken").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){return h('page',{},\
          h('button',{'data-testid':'row',onClick(){}},h('text',{},'Inbox'),\
            h('text',{style:{display:'none'}},'Gone'),h('view',{inert:true},h('text',{},'Asleep')),\
            h('view',{'aria-hidden':true},h('text',{},'Decor'))))}",
        true,
    );
    assert_eq!(semantic(&host, "row").name, "Inbox", "{}", failure(&host));
}

#[test]
fn an_open_hint_inside_a_row_paints_whole_whatever_the_row_does() {
    let module = source(
        "function render(){return h('page',{},\
          h('button',{'data-testid':'off',disabled:true,'aria-label':'Off',style:{width:300,height:60,opacity:0.5}},h('text',{},'Off'),\
            h('popover',{id:'a',mode:'hint',open:true,'data-testid':'a',style:{width:60,height:30}})),\
          h('button',{'data-testid':'press','aria-label':'Press',onClick(){},className:'active:press',style:{width:300,height:60}},h('text',{},'Press'),\
            h('popover',{id:'b',mode:'hint',open:true,'data-testid':'b',style:{width:60,height:30}},h('text',{'data-testid':'b-text',className:'group-active:fade'},'Hint'))))}",
    )
    .replace(
        "__lingxiaPublish(render);",
        "configureClasses([{name:'active:press',when:{state:'active'},style:{opacity:0.5,scale:[0.5,0.5]}},{name:'group-active:fade',when:{state:'groupActive'},style:{opacity:0.25}}]);__lingxiaPublish(render);",
    );
    let seen = |nodes: &[crate::scene::node::NodeSnapshot], id: &str| {
        let node = nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap_or_else(|| panic!("no {id}"));
        (node.opacity, node.bounds)
    };
    let mut page = crate::ViewSession::new(&module).unwrap();
    let rest = page.layout(400, 400, 1.0).unwrap();
    assert_eq!(seen(&rest.nodes, "off").0, 0.5);
    assert_eq!(
        seen(&rest.nodes, "a").0,
        1.0,
        "a disabled row's opacity stays on the row"
    );
    let row = rest.nodes.iter().find(|n| n.test_id == "press").unwrap();
    let identity = row.identity.clone();
    page.set_pointer_state(Some(&identity), None);
    let pressed = page.layout(400, 400, 1.0).unwrap();
    assert_eq!(
        seen(&pressed.nodes, "press").0,
        0.5,
        "the row shows its press"
    );
    assert_ne!(
        seen(&pressed.nodes, "press").1,
        seen(&rest.nodes, "press").1,
        "and its scale"
    );
    assert_eq!(
        seen(&pressed.nodes, "b"),
        seen(&rest.nodes, "b"),
        "its hint takes neither its opacity nor its scale"
    );
    assert_eq!(seen(&rest.nodes, "b").0, 1.0);
    assert_eq!(
        seen(&pressed.nodes, "b-text").0,
        1.0,
        "nor its group-active: paint"
    );
}

#[test]
fn a_hint_written_inside_its_own_invoker_closes_on_a_press_elsewhere() {
    let worker = ViewWorker::spawn("test-hint-in-invoker").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){const n=useLocal(0);return h('page',{},\
          h('button',{popoverTarget:'tip','data-testid':'open',style:{width:100,height:40}},h('text',{},'Open'),\
            h('popover',{id:'tip',mode:'hint','data-testid':'tip',style:{width:60,height:30,backgroundColor:'#ff0000'}})),\
          h('button',{'data-testid':'other',onClick(){n.set(n.value+1)},style:{width:100,height:40,marginTop:100}},String(n.value)))}",
        false,
    );
    tap(&platform, &host, centre(&host, "open"));
    assert!(
        is_open(&host, "tip"),
        "its invoker opens it: {}",
        failure(&host)
    );
    tap(&platform, &host, centre(&host, "other"));
    assert!(!is_open(&host, "tip"), "a press elsewhere closes it");
    assert_eq!(
        query(&host, "other")["text"],
        "1",
        "and reaches what it landed on"
    );
}

#[test]
fn a_description_reads_a_descendants_label_in_place_of_its_text_inside_a_control_or_not() {
    let worker = ViewWorker::spawn("test-description-labels").unwrap();
    let platform = Platform::new(&[&worker]);
    let end = |id: &str| {
        format!(
            "h('view',{{id:'{id}','aria-hidden':true}},h('text',{{'aria-label':'5 December 2026, 09:30'}},'2h ago'))"
        )
    };
    let host = shown(
        &platform,
        &worker,
        &format!(
            "function render(){{return h('page',{{}},\
              h('button',{{'data-testid':'row','aria-label':'Session','aria-describedby':'end',onClick(){{}}}},h('text',{{}},'Session'),{}),\
              h('view',{{'data-testid':'card',role:'group','aria-label':'Session','aria-describedby':'end2'}},h('text',{{}},'Session'),{}))}}",
            end("end"),
            end("end2")
        ),
        true,
    );
    let full = Some("5 December 2026, 09:30".to_owned());
    assert_eq!(
        (
            semantic(&host, "row").description,
            semantic(&host, "card").description
        ),
        (full.clone(), full),
        "a pressable row and a group read the time in full"
    );
}

#[test]
fn an_unlabeled_control_is_named_by_its_descendants_labels_and_never_by_its_open_hint() {
    let worker = ViewWorker::spawn("test-control-name-labels").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){return h('page',{},\
          h('button',{'data-testid':'plain',onClick(){}},h('text',{'aria-label':'Full'},'2h')),\
          h('button',{'data-testid':'pair',onClick(){}},h('text',{},'Inbox'),h('text',{'aria-label':'3 unread'},'3')))}",
        true,
    );
    assert_eq!(
        (semantic(&host, "plain").name, semantic(&host, "pair").name),
        ("Full".to_owned(), "Inbox 3 unread".to_owned())
    );
    let host = shown(
        &platform,
        &worker,
        "function render(){return h('page',{},\
          h('button',{'data-testid':'hinted',onClick(){}},h('text',{interestFor:'tip','aria-label':'Full'},'2h'),\
            h('popover',{id:'tip',mode:'hint',open:true,'data-testid':'tip'},h('text',{},'5 December 2026, 09:30'))))}",
        true,
    );
    assert!(
        is_open(&host, "tip"),
        "the hint is open: {}",
        failure(&host)
    );
    assert_eq!(
        semantic(&host, "hinted").name,
        "Full",
        "an open hint is not part of its control's name"
    );
}

#[test]
fn a_control_nested_in_a_row_is_described_by_its_open_hint() {
    let worker = ViewWorker::spawn("test-nested-hint-description").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){return h('page',{},\
          h('button',{'data-testid':'row','aria-label':'Session',onClick(){}},h('text',{},'Session'),\
            h('button',{'data-testid':'delete','aria-label':'Delete',interestFor:'why',onClick(){}},'x'),\
            h('popover',{id:'why',mode:'hint',open:true},h('text',{},'Delete this conversation'))),\
          h('button',{'data-testid':'save','aria-label':'Save',interestFor:'hint',onClick(){}},'+'),\
          h('popover',{id:'hint',mode:'hint',open:true},h('text',{},'Save')))}",
        true,
    );
    assert_eq!(
        semantic(&host, "delete").description.as_deref(),
        Some("Delete this conversation"),
        "{}",
        failure(&host)
    );
    let save = semantic(&host, "save");
    assert_eq!(save.name, "Save");
    assert_eq!(save.description, None);
    assert_eq!(semantic(&host, "row").name, "Session");
}
