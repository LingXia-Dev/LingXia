//! `reveal(id)`: page code scrolls an element of a `<scroll>` into view.
use super::*;

fn in_viewport(host: &ViewHost<Fake>, id: &str) -> bool {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap()["inViewport"]
        .as_bool()
        .unwrap_or(false)
}

fn click(platform: &Platform, host: &ViewHost<Fake>, id: &str) {
    host.automation_request(&serde_json::json!({"op":"act","css":format!("[data-testid=\"{id}\"]"),"action":{"kind":"click"}}))
        .unwrap();
    platform.settle(&[host]);
    run_frames(platform, host, 4);
}

#[test]
fn a_handler_reveals_an_element_by_id_including_one_its_own_render_mounts() {
    let worker = ViewWorker::spawn("test-reveal").unwrap();
    let platform = Platform::new(&[&worker]);
    // Thirty 20 pt rows in an 80 pt scroll; `add` appends a row and reveals it in one handler.
    let host = platform.host(
        &worker,
        &source("function render(){const n=useLocal(30);return h('page',{},h('button',{'data-testid':'far',onClick(){reveal('row-25')}},'Far'),h('button',{'data-testid':'back',onClick(){reveal('row-0')}},'Back'),h('button',{'data-testid':'add',onClick(){const next=n.value;n.set(next+1);reveal('row-'+next)}},'Add'),h('button',{'data-testid':'none',onClick(){reveal('nowhere')}},'None'),h('scroll',{style:{height:80}},...Array.from({length:n.value},(_,i)=>h('text',{key:'r'+i,id:'row-'+i,'data-testid':'row-'+i,style:{height:20}},'Row '+i))))}"),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    assert!(in_viewport(&host, "row-0") && !in_viewport(&host, "row-25"));
    click(&platform, &host, "far");
    assert!(in_viewport(&host, "row-25"), "scrolled to it");
    assert!(!in_viewport(&host, "row-0"));
    click(&platform, &host, "none");
    assert!(
        in_viewport(&host, "row-25"),
        "an id nothing has moves nothing"
    );
    click(&platform, &host, "add");
    assert!(
        in_viewport(&host, "row-30"),
        "the row the same handler mounted"
    );
    click(&platform, &host, "back");
    assert!(in_viewport(&host, "row-0"));
}

/// In an end-anchored `<List>` resting at its end, the page's `reveal(id)` of an early row and a
/// `focus()` of a field in one both move the list off its end: it stays there as rows arrive.
#[test]
fn a_reveal_in_a_list_at_its_end_stays_as_rows_arrive() {
    let worker = ViewWorker::spawn("test-reveal-list").unwrap();
    let platform = Platform::new(&[&worker]);
    // Twelve 30 pt rows in a 100 pt List; row 6, above the fold but built, holds a field.
    let host = platform.host(
        &worker,
        &source("function render(){const n=useLocal(12),list=useList(),field=useEditor(),text=useLocal('');const items=Array.from({length:n.value},(_,i)=>i);return h('page',{},h(List,{items,getKey:i=>'r'+i,anchor:'end',ref:list,style:{height:100},renderItem:i=>h('view',{id:'row-'+i,'data-testid':'row-'+i,style:{height:30}},i===6?h('input',{'data-testid':'field',ref:field,bind:text,style:{height:30}}):null)}),h('view',{style:{flexDirection:'row'}},h('button',{'data-testid':'reveal',onClick(){reveal('row-6')}},'R'),h('button',{'data-testid':'focus',onClick(){field.focus()}},'F'),h('button',{'data-testid':'add',onClick(){n.set(n.value+1)}},'A'),h('button',{'data-testid':'end',onClick(){list.scrollToEnd()}},'E')))}"),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    assert!(in_viewport(&host, "row-11") && !in_viewport(&host, "row-6"));
    click(&platform, &host, "reveal");
    assert!(in_viewport(&host, "row-6"), "revealed");
    click(&platform, &host, "add");
    assert!(
        in_viewport(&host, "row-6"),
        "the reveal stays as a row arrives"
    );
    click(&platform, &host, "end");
    assert!(in_viewport(&host, "row-12") && !in_viewport(&host, "row-6"));
    click(&platform, &host, "focus");
    assert!(in_viewport(&host, "field"), "the focused field is revealed");
    click(&platform, &host, "add");
    assert!(
        in_viewport(&host, "field"),
        "the field stays revealed as a row arrives"
    );
}

fn top(host: &ViewHost<Fake>, id: &str) -> f64 {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap()["rect"]["top"]
        .as_f64()
        .unwrap()
}

/// A 160 pt scroll: a title, a header that sticks, then rows; a section of its own around the
/// header when `held`. The buttons are in a row above it.
fn under_a_header(platform: &Platform, worker: &Arc<ViewWorker>, held: bool) -> ViewHost<Fake> {
    let (open, close) = if held {
        ("h('view',{},", ",h('text',{style:{height:20}},'End'))")
    } else {
        ("", "")
    };
    let host = platform.host(
        worker,
        &source(&format!("function render(){{return h('page',{{}},h('view',{{style:{{flexDirection:'row',height:20}}}},h('button',{{'data-testid':'start',onClick(){{reveal('row-8',{{block:'start'}})}}}},'S'),h('button',{{'data-testid':'near',onClick(){{reveal('row-8')}}}},'N'),h('button',{{'data-testid':'shown',onClick(){{reveal('row-1')}}}},'V')),h('scroll',{{'data-testid':'s',style:{{height:160}}}},h('view',{{}},h('text',{{style:{{height:40}}}},'Title'),{open}h('text',{{'data-testid':'head',style:{{position:'sticky',top:8,height:30}}}},'Head'){close},...Array.from({{length:30}},(_,i)=>h('text',{{key:'r'+i,id:'row-'+i,'data-testid':'row-'+i,style:{{height:40}}}},'Row '+i)))))}}")),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    host
}

#[test]
fn a_reveal_stops_clear_of_a_header_its_own_scroll_makes_stick() {
    let worker = ViewWorker::spawn("test-reveal-sticky").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = under_a_header(&platform, &worker, false);
    let scroll = top(&host, "s");
    assert_eq!(top(&host, "head"), scroll + 40.0, "in its place");
    click(&platform, &host, "shown");
    assert_eq!(top(&host, "head"), scroll + 40.0, "a row in view stays");
    click(&platform, &host, "start");
    assert_eq!(top(&host, "head"), scroll + 8.0, "stuck at its inset");
    assert_eq!(top(&host, "row-8"), scroll + 38.0, "right below it");
    click(&platform, &host, "start");
    assert_eq!(top(&host, "row-8"), scroll + 38.0, "again, already stuck");
}

#[test]
fn a_plain_reveal_past_a_header_ends_at_the_far_edge() {
    let worker = ViewWorker::spawn("test-reveal-sticky-near").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = under_a_header(&platform, &worker, false);
    click(&platform, &host, "near");
    assert_eq!(top(&host, "row-8"), top(&host, "s") + 120.0);
}

#[test]
fn a_header_that_leaves_with_its_section_takes_no_room() {
    let worker = ViewWorker::spawn("test-reveal-sticky-section").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = under_a_header(&platform, &worker, true);
    click(&platform, &host, "start");
    assert_eq!(top(&host, "row-8"), top(&host, "s"));
}
