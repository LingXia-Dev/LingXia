//! A popover that names its anchor element sits against it, however it was opened.
use super::*;

fn rect(host: &ViewHost<Fake>, id: &str) -> Option<[f64; 4]> {
    let found = host
        .automation_request(
            &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
        )
        .unwrap();
    let rect = found.get("rect")?;
    Some(["left", "top", "width", "height"].map(|key| rect[key].as_f64().unwrap()))
}

fn click(platform: &Platform, host: &ViewHost<Fake>, id: &str) {
    host.automation_request(&serde_json::json!({"op":"act","css":format!("[data-testid=\"{id}\"]"),"action":{"kind":"click"}}))
        .unwrap();
    platform.settle(&[host]);
    run_frames(platform, host, 4);
}

#[test]
fn a_popover_opened_from_state_sits_under_the_element_it_names_and_goes_with_it() {
    let worker = ViewWorker::spawn("test-popover-anchor").unwrap();
    let platform = Platform::new(&[&worker]);
    // A field box holding an editor, 30 pt down and 10 pt in; the list opens from state.
    let host = platform.host(
        &worker,
        &source("function render(){const q=useLocal(''),open=useLocal(false),shown=useLocal(true),picked=useLocal('-');return h('page',{},h('view',{style:{height:30}}),shown.value&&h('view',{key:'field',id:'field','data-testid':'field',style:{marginLeft:10,width:70,height:24}},h('input',{bind:q,'aria-label':'Search','data-testid':'q'})),h('button',{'data-testid':'show',onClick(){open.set(true)}},'Show'),h('popover',{id:'list',mode:'manual',anchor:'field',open:open.value,onOpenChange(next){open.set(next)},'data-testid':'list',style:{width:60,height:40}},h('button',{'data-testid':'option',onClick(){picked.set('one')}},'One'),h('button',{'data-testid':'gone',onClick(){shown.set(false)}},'Remove')),h('text',{'data-testid':'picked'},picked.value))}"),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    assert!(
        rect(&host, "list").is_none(),
        "closed until the page opens it"
    );
    click(&platform, &host, "show");
    let (field, list) = (rect(&host, "field").unwrap(), rect(&host, "list").unwrap());
    assert_eq!(
        list[0], field[0],
        "its start edge on the anchor's: {list:?} {field:?}"
    );
    assert_eq!(
        list[1],
        field[1] + field[3] + 4.0,
        "just under it: {list:?} {field:?}"
    );
    // A choice inside it clicks; nothing closes it but the page.
    click(&platform, &host, "option");
    assert!(rect(&host, "list").is_some());
    // The anchor leaves the page: the popover goes with it and the page is told.
    click(&platform, &host, "gone");
    assert!(rect(&host, "field").is_none());
    assert!(
        rect(&host, "list").is_none(),
        "an anchored popover closes with its anchor"
    );
}

#[test]
fn two_popovers_naming_one_element_both_sit_against_it() {
    let worker = ViewWorker::spawn("test-popover-anchor-two").unwrap();
    let platform = Platform::new(&[&worker]);
    // A list under the field and a hint over it, both open at once.
    let host = platform.host(
        &worker,
        &source("function render(){const open=useLocal(false);return h('page',{},h('view',{style:{height:60}}),h('view',{id:'field','data-testid':'field',style:{marginLeft:10,width:70,height:24}}),h('button',{'data-testid':'show',onClick(){open.set(true)}},'Show'),h('popover',{id:'list',mode:'manual',anchor:'field',open:open.value,'data-testid':'list',style:{width:60,height:30}}),h('popover',{id:'hint',mode:'manual',anchor:'field',open:open.value,'data-testid':'hint',style:{width:60,height:30,positionArea:'top'}}))}"),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    click(&platform, &host, "show");
    let field = rect(&host, "field").unwrap();
    let (list, hint) = (rect(&host, "list").unwrap(), rect(&host, "hint").unwrap());
    assert_eq!(
        [list[0], list[1]],
        [field[0], field[1] + field[3] + 4.0],
        "the list under it: {list:?} {field:?}"
    );
    assert_eq!(
        hint[1] + hint[3],
        field[1] - 4.0,
        "the hint over it: {hint:?} {field:?}"
    );
    assert!(hint[0] >= field[0] && hint[0] + hint[2] <= field[0] + field[2]);
}

#[test]
fn a_hint_anchored_to_a_link_run_sits_at_the_run_not_the_paragraph() {
    let worker = ViewWorker::spawn("test-popover-anchor-run").unwrap();
    let platform = Platform::new(&[&worker]);
    // A link mid-paragraph shows a hint; lines follow it below, and the hint sits under the link.
    let host = platform.host(
        &worker,
        &source("function render(){return h('page',{},h('view',{style:{height:40}}),h('text',{'data-testid':'para',style:{width:140}},'Some words run ahead of ',h('link',{interestFor:'hint','data-testid':'word'},'this'),' word and then keep going for a few more lines below it.'),h('popover',{id:'hint',mode:'hint','data-testid':'hint',style:{width:60,height:20}}))}"),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 4);
    let (para, word) = (rect(&host, "para").unwrap(), rect(&host, "word").unwrap());
    // Rest the pointer on the link (device pixels at the fake surface's scale of 2).
    host.hover(Some([
        ((word[0] + word[2] / 2.0) * 2.0) as f32,
        ((word[1] + word[3] / 2.0) * 2.0) as f32,
    ]));
    platform.advance(Duration::from_millis(500));
    platform.settle(&[&host]);
    run_frames(&platform, &host, 4);
    let hint = rect(&host, "hint").expect("the hint shows");
    assert!(
        word[1] + word[3] < para[1] + para[3] - 1.0,
        "the paragraph runs on below the link: {word:?} {para:?}"
    );
    assert_eq!(
        hint[1],
        word[1] + word[3] + 4.0,
        "under the link's own line, not the paragraph: {hint:?} {word:?} {para:?}"
    );
    assert!(
        hint[0] < word[0] + word[2] && word[0] < hint[0] + hint[2],
        "in the link's column, kept on screen: {hint:?} {word:?}"
    );
}

#[test]
fn a_popover_keeps_its_margin_from_the_anchor_and_moves_by_its_translate() {
    let worker = ViewWorker::spawn("test-popover-anchor-offset").unwrap();
    let platform = Platform::new(&[&worker]);
    // Under the field with a 12 pt top margin; over it, nudged up 10 pt; beside it, 8 pt all round.
    let host = platform.host(
        &worker,
        &source("function render(){const open=useLocal(false);return h('page',{},h('button',{'data-testid':'show',onClick(){open.set(true)}},'Show'),h('view',{style:{height:60}}),h('view',{id:'field','data-testid':'field',style:{marginLeft:10,width:30,height:24}}),h('popover',{id:'a',mode:'manual',anchor:'field',open:open.value,'data-testid':'a',style:{width:40,height:20,marginTop:12}}),h('popover',{id:'b',mode:'manual',anchor:'field',open:open.value,'data-testid':'b',style:{width:40,height:20,positionArea:'top',translate:[0,-10]}}),h('popover',{id:'c',mode:'manual',anchor:'field',open:open.value,'data-testid':'c',style:{width:40,height:20,positionArea:'inline-end',margin:8}}))}"),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    click(&platform, &host, "show");
    let field = rect(&host, "field").unwrap();
    let (a, b, c) = (
        rect(&host, "a").unwrap(),
        rect(&host, "b").unwrap(),
        rect(&host, "c").unwrap(),
    );
    assert_eq!(
        [a[0], a[1]],
        [field[0], field[1] + field[3] + 12.0],
        "the margin is the gap: {a:?} {field:?}"
    );
    assert_eq!(
        b[1] + b[3],
        field[1] - 4.0 - 10.0,
        "placed over the field, then translated: {b:?} {field:?}"
    );
    assert_eq!(
        [c[0], c[1]],
        [
            field[0] + field[2] + 8.0,
            field[1] + (field[3] - c[3]) / 2.0
        ],
        "the facing margin beside it, the others centred: {c:?} {field:?}"
    );
}

#[test]
fn a_popover_opened_on_the_first_frame_at_an_element_not_on_the_page_closes_and_the_page_is_told() {
    let worker = ViewWorker::spawn("test-popover-missing").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(
        &worker,
        &source("function render(){const open=useLocal(true),seen=useLocal('-');return h('page',{},h('popover',{id:'tip',mode:'manual',anchor:'nowhere',open:open.value,onOpenChange(next){open.set(next);seen.set(String(next))},'data-testid':'tip',style:{width:60,height:40}},h('text',{},'Tip')),h('text',{'data-testid':'seen'},seen.value))}"),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 4);
    assert!(
        rect(&host, "tip").is_none(),
        "not drawn at the page's corner"
    );
    let seen = host
        .automation_request(&serde_json::json!({"op":"query","css":"[data-testid=\"seen\"]"}))
        .unwrap();
    assert_eq!(seen["text"], "false");
}
