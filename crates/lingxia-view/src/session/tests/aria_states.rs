//! Header sort, row depth, current items, `aria-disabled`, read-only controls and hover-only hints,
//! from the page's props to what assistive tech, keys and fingers get.
use super::*;
use crate::semantics::projection::{Action, SemanticNode};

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

fn node(host: &ViewHost<Fake>, id: &str) -> SemanticNode {
    let failed = format!("{:?}", host.adapter().log.lock().unwrap().recovery);
    host.semantics(|projection, _| {
        let projection = projection.unwrap_or_else(|| panic!("no projection: {failed}"));
        let index = projection
            .frame
            .nodes
            .iter()
            .position(|node| node.test_id == id)
            .unwrap_or_else(|| panic!("no {id}"));
        projection.node(projection.ids.id(index).unwrap()).unwrap()
    })
}

fn text(host: &ViewHost<Fake>, id: &str) -> String {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap()["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn press(platform: &Platform, host: &ViewHost<Fake>, id: &str, key: &str) {
    host.automation_request(&serde_json::json!({"op":"act","css":format!("[data-testid=\"{id}\"]"),"action":{"kind":"press","key":key}}))
        .unwrap();
    platform.settle(&[host]);
    run_frames(platform, host, 2);
}

fn red(host: &ViewHost<Fake>) -> bool {
    let rects = host.adapter().log.lock().unwrap().rects.clone();
    rects.iter().any(|(color, _)| color[..3] == [255, 0, 0])
}

fn wait(platform: &Platform, host: &ViewHost<Fake>, ms: u64) {
    platform.advance(Duration::from_millis(ms));
    platform.settle(&[host]);
    run_frames(platform, host, 4);
}

#[test]
fn headers_rows_current_items_and_still_controls_project_their_states() {
    let worker = ViewWorker::spawn("test-aria-states").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){return h('page',{},\
         h('view',{role:'grid','aria-label':'Files'},\
           h('view',{role:'row','data-testid':'head-row'},h('text',{role:'columnheader','aria-sort':'ascending','data-testid':'name'},'Name')),\
           h('view',{role:'row','aria-level':2,'data-testid':'row'},h('text',{role:'gridcell'},'a.rs'))),\
         h('text',{'aria-current':'location','data-testid':'here'},'Invoices'),\
         h('checkbox',{'aria-label':'Synced',value:true,readOnly:true,'data-testid':'ro'}),\
         h('button',{role:'radio','aria-checked':false,readOnly:true,onClick(){},'data-testid':'radio'},'Annual'),\
         h('button',{'aria-disabled':true,'data-testid':'save'},'Save'),\
         h('input',{'aria-label':'Name',value:'Ada',readOnly:true,'data-testid':'field'}))}",
        false,
    );
    let name = node(&host, "name");
    assert_eq!(name.sort.as_deref(), Some("ascending"));
    assert_eq!(node(&host, "row").level, Some(2));
    assert_eq!(node(&host, "here").current.as_deref(), Some("location"));
    let check = node(&host, "ro");
    assert_eq!(
        (
            check.checked,
            check.read_only,
            check.enabled,
            check.focusable,
            check.clickable
        ),
        (Some(true), Some(true), true, true, false),
        "a read-only check still reads checked and stays enabled"
    );
    assert!(!check.actions.contains(&Action::Click));
    let radio = node(&host, "radio");
    assert_eq!(
        (
            radio.read_only,
            radio.enabled,
            radio.focusable,
            radio.clickable
        ),
        (Some(true), true, true, false),
        "a read-only radio reads read only, takes focus and is not chosen by a press"
    );
    assert!(!radio.actions.contains(&Action::Click));
    let save = node(&host, "save");
    assert_eq!(
        (save.enabled, save.focusable, save.clickable),
        (false, true, false)
    );
    assert!(!save.actions.contains(&Action::Click));
    let field = node(&host, "field");
    assert_eq!(field.read_only, Some(true));
    for action in [Action::SetText, Action::Paste, Action::Cut] {
        assert!(!field.actions.contains(&action), "{action:?}");
    }
    assert!(field.actions.contains(&Action::SetSelection));
}

#[test]
fn an_aria_disabled_tab_stays_on_the_arrows_path_and_neither_arrival_nor_keys_select_it() {
    let worker = ViewWorker::spawn("test-aria-disabled-tabs").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){const on=useLocal('a');const log=useLocal('');const tab=(id,extra)=>h('button',{role:'tab','aria-selected':on.value===id,'data-testid':id,onClick(){on.set(id);log.set(log.value+id+' ')},...extra},id);\
         return h('page',{},h('view',{role:'tablist','aria-label':'Views'},tab('a'),h('button',{role:'tab','aria-selected':false,'data-testid':'b','aria-disabled':true},'b'),tab('c')),h('text',{'data-testid':'log'},log.value||'-'))}",
        true,
    );
    press(&platform, &host, "a", "ArrowRight");
    assert!(
        node(&host, "b").focused,
        "the arrow lands on the disabled tab"
    );
    press(&platform, &host, "b", "Enter");
    press(&platform, &host, "b", " ");
    assert_eq!(
        text(&host, "log"),
        "-",
        "arriving, Enter and Space select nothing"
    );
    press(&platform, &host, "b", "ArrowRight");
    assert!(node(&host, "c").focused);
    assert_eq!(
        text(&host, "log"),
        "c ",
        "an enabled tab still activates on arrival"
    );
}

#[test]
fn a_hint_waits_its_own_open_and_close_delays() {
    let worker = ViewWorker::spawn("test-hint-delays").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(
        &platform,
        &worker,
        "function render(){return h('page',{},h('button',{interestFor:'tip','aria-label':'About',style:{width:100,height:40}}),h('popover',{id:'tip',mode:'hint',openDelayMs:400,closeDelayMs:300,style:{width:60,height:30,backgroundColor:'#ff0000'}}))}",
        true,
    );
    // Each wait also runs four frames, about 67 ms.
    host.hover(Some([20.0, 20.0]));
    wait(&platform, &host, 300);
    assert!(!red(&host), "not before its openDelayMs");
    wait(&platform, &host, 40);
    assert!(red(&host), "shown at its openDelayMs");
    host.hover(Some([20.0, 600.0]));
    wait(&platform, &host, 200);
    assert!(red(&host), "held for its closeDelayMs");
    wait(&platform, &host, 40);
    assert!(!red(&host), "hidden at its closeDelayMs");
}

#[test]
fn a_held_finger_shows_a_text_hint_unless_the_text_is_selectable() {
    let page = |select: &str| {
        format!(
            "function render(){{return h('page',{{}},h('text',{{interestFor:'full','aria-label':'5 December 2026',style:{{width:100,height:40{select}}}}},'2h ago'),h('popover',{{id:'full',mode:'hint',style:{{width:60,height:30,backgroundColor:'#ff0000'}}}},h('text',{{}},'5 December 2026')))}}"
        )
    };
    for (select, shows) in [("", true), (",userSelect:'text'", false)] {
        let worker = ViewWorker::spawn("test-hint-hold").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = shown(&platform, &worker, &page(select), false);
        host.pointer(Pointer {
            phase: PointerPhase::Down,
            x: 40.0,
            y: 40.0,
            slop: 8.0,
            velocity: [0.0; 2],
            min_fling: 50.0,
            ..Default::default()
        });
        platform.settle(&[&host]);
        host.long_press();
        wait(&platform, &host, 0);
        assert_eq!(red(&host), shows, "userSelect {select:?}");
    }
}
