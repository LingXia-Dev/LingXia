//! `checked:` and `has-checked:` are state styles the core lays over the base whenever a control
//! reads checked, bound or not; `defaultChecked`/`defaultValue` seed an unbound control once.
use crate::ViewSession;
use crate::protocol::{Record, field};

/// The classes these pages use, as the compiler emits them.
const CLASSES: &str = "configureClasses([\
{name:'checked:bg-accent-solid',when:{checked:true},style:{backgroundColor:'#2563eb'}},\
{name:'has-checked:bg-accent-solid',when:{state:'hasChecked'},style:{backgroundColor:'#2563eb'}},\
{name:'disabled:bg-surface-muted',when:{state:'disabled'},style:{backgroundColor:'#e5e7eb'}},\
{name:'disabled:checked:bg-accent-muted',when:{state:'disabled',checked:true},style:{backgroundColor:'#93c5fd'}}\
]);__lingxiaPublish(render);";

fn session(body: &str) -> ViewSession {
    let module = super::source(&format!("function render(){{{body}}}"))
        .replace("__lingxiaPublish(render);", CLASSES);
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(300, 400, 1.0).unwrap();
    page
}

/// The painted record of the `nth` element with tag `tag`.
fn painted(page: &ViewSession, tag: usize, nth: usize) -> Record {
    page.paint_records
        .as_ref()
        .unwrap()
        .iter()
        .filter(|record| record.tag == tag)
        .nth(nth)
        .unwrap()
        .clone()
}

fn background(record: &Record) -> Option<String> {
    record.string(field::BACKGROUND).map(str::to_owned)
}

fn click(page: &mut ViewSession, node: usize) {
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert!(
        page.click(page.generation(), frame.nodes[node].on_click.unwrap())
            .unwrap()
    );
    page.layout(300, 400, 1.0).unwrap();
}

const SWITCH: usize = crate::protocol::tag::SWITCH;
const CHECKBOX: usize = crate::protocol::tag::CHECKBOX;

#[test]
fn an_unbound_switch_takes_its_checked_style_when_pressed_as_a_bound_one_does() {
    let class = "'checked:bg-accent-solid'";
    let bound = |on: bool| {
        let page = session(&format!(
            "return h('view',{{}},h('switch',{{'aria-label':'Wifi',className:{class},value:{on},onChange(){{}}}}))"
        ));
        background(&painted(&page, SWITCH, 0))
    };
    let (off, on) = (bound(false), bound(true));
    assert_ne!(off, on, "checked: changes the switch's paint");
    let mut page = session(&format!(
        "return h('view',{{}},h('switch',{{'aria-label':'Wifi',className:{class}}}))"
    ));
    assert_eq!(background(&painted(&page, SWITCH, 0)), off);
    click(&mut page, 1);
    assert_eq!(background(&painted(&page, SWITCH, 0)), on);
    assert_eq!(painted(&page, SWITCH, 0).number(field::CHECKED), Some(1.0));
    click(&mut page, 1);
    assert_eq!(background(&painted(&page, SWITCH, 0)), off);
}

#[test]
fn a_mixed_checkbox_is_not_checked_for_its_own_style_but_counts_for_has_checked() {
    let page = session(
        "return h('view',{className:'has-checked:bg-accent-solid'},h('checkbox',{'aria-label':'All',className:'checked:bg-accent-solid',value:true,indeterminate:true,onChange(){}}))",
    );
    let plain = session(
        "return h('view',{className:'has-checked:bg-accent-solid'},h('checkbox',{'aria-label':'All',className:'checked:bg-accent-solid',value:false,onChange(){}}))",
    );
    assert_eq!(
        background(&painted(&page, CHECKBOX, 0)),
        background(&painted(&plain, CHECKBOX, 0)),
        "mixed is not checked:"
    );
    assert_ne!(
        background(&painted(&page, crate::protocol::tag::VIEW, 0)),
        background(&painted(&plain, crate::protocol::tag::VIEW, 0)),
        "a checked value under mixed still counts for has-checked:, as CSS :checked"
    );
}

#[test]
fn has_checked_follows_an_unbound_box() {
    let mut page = session(
        "return h('view',{},h('view',{className:'has-checked:bg-accent-solid'},h('checkbox',{'aria-label':'Opt in'})))",
    );
    let row =
        |page: &ViewSession, n: usize| background(&painted(page, crate::protocol::tag::VIEW, n));
    let plain = row(&page, 1);
    click(&mut page, 2);
    assert_ne!(row(&page, 1), plain, "the box checked on its own");
}

#[test]
fn disabled_and_checked_combine_as_before() {
    let shown = |on: bool, disabled: bool| {
        let page = session(&format!(
            "return h('view',{{}},h('switch',{{'aria-label':'Wifi',className:'checked:bg-accent-solid disabled:bg-surface-muted disabled:checked:bg-accent-muted',value:{on},disabled:{disabled},onChange(){{}}}}))"
        ));
        background(&painted(&page, SWITCH, 0))
    };
    let disabled_on = shown(true, true);
    assert_ne!(disabled_on, shown(false, true));
    assert_ne!(disabled_on, shown(true, false));
}

#[test]
fn a_default_seeds_an_unbound_control_once() {
    let mut page = session(
        "const d=useLocal(true);return h('view',{},h('switch',{'aria-label':'Wifi',defaultValue:d.value}),h('slider',{'aria-label':'Level',min:0,max:10,defaultValue:7}),h('select',{'aria-label':'Fruit',defaultValue:'b',options:[{value:'a',label:'Apple'},{value:'b',label:'Banana'}]}),h('button',{onClick:()=>d.set(false)},'Flip'))",
    );
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(frame.nodes[1].checked, Some(true));
    assert_eq!(frame.nodes[2].range.as_ref().unwrap().value, 7.0);
    let select = painted(&page, crate::protocol::tag::SELECT, 0);
    assert_eq!(select.string(field::INPUT_VALUE), Some("b"));
    assert_eq!(&*select.text, "Banana");
    // A later default does not reset what the control holds.
    let button = frame
        .nodes
        .iter()
        .position(|node| node.tag == "button")
        .unwrap();
    click(&mut page, button);
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(frame.nodes[1].checked, Some(true));
}

#[test]
fn track_placement_start_puts_the_track_before_the_label_text_or_children() {
    let mut page = ViewSession::new(&super::source(
        "function render(){const s=(id,at,...c)=>h('switch',{'aria-label':'Wifi','data-testid':id,trackPlacement:at,style:{width:300}},...c);return h('page',{},s('end',undefined,'Wifi'),s('start','start','Wifi'),s('composed','start',h('view',{'data-testid':'words',style:{height:20}})))}",
    ))
    .unwrap();
    let display = page.layout(400, 600, 1.0).unwrap();
    let node = |id: &str| {
        display
            .nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap()
            .bounds
    };
    // The off track: the 52 x 32 rect inside each switch's box.
    let track = |id: &str| {
        let [x, y, w, h] = node(id);
        display
            .commands
            .iter()
            .find_map(|paint| match paint {
                crate::scene::paint::Paint::Rect { bounds, .. }
                    if bounds[2] == 52.0
                        && bounds[3] == 32.0
                        && bounds[0] >= x
                        && bounds[0] + 52.0 <= x + w
                        && bounds[1] >= y
                        && bounds[1] + 32.0 <= y + h =>
                {
                    Some(bounds[0] - x)
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(
        track("end"),
        300.0 - 12.0 - 52.0,
        "by default after the label"
    );
    assert_eq!(track("start"), 12.0, "before it");
    assert_eq!(track("composed"), 12.0);
    // The label's first glyph, from the switch's left edge.
    let label = |id: &str| {
        let [x, y, _, h] = node(id);
        display
            .commands
            .iter()
            .filter_map(|paint| match paint {
                crate::scene::paint::Paint::Text { glyphs, .. } => glyphs.first(),
                _ => None,
            })
            .find(|glyph| glyph.y >= y && glyph.y <= y + h)
            .unwrap()
            .x
            - x
    };
    assert!(label("end") < 20.0, "{}", label("end"));
    assert!(
        label("start") >= 12.0 + 52.0 + 12.0,
        "the label clears the track: {}",
        label("start")
    );
    let [words, ..] = node("words");
    assert_eq!(
        words - node("composed")[0],
        12.0 + 52.0 + 12.0,
        "children lay out after the track"
    );
}

#[test]
fn a_right_to_left_page_mirrors_the_switch_track_and_the_checkbox_box() {
    let mut page = ViewSession::new(&super::source(
        "function render(){const s=(id,at,on)=>h('switch',{'aria-label':'Wifi','data-testid':id,trackPlacement:at,value:!!on,onChange(){},style:{width:300}},'Wifi');return h('page',{dir:'rtl'},s('end',undefined),s('start','start'),s('on',undefined,true),h('checkbox',{'aria-label':'Agree','data-testid':'box',style:{width:300}},'Agree'))}",
    ))
    .unwrap();
    let display = page.layout(400, 600, 1.0).unwrap();
    let node = |id: &str| {
        display
            .nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap()
            .bounds
    };
    // The first rect of the given size inside a node's box, from its left edge.
    let mark = |id: &str, size: [f32; 2]| {
        let [x, y, w, h] = node(id);
        display
            .commands
            .iter()
            .find_map(|paint| match paint {
                crate::scene::paint::Paint::Rect { bounds, .. }
                    if bounds[2] == size[0]
                        && bounds[3] == size[1]
                        && bounds[0] >= x
                        && bounds[0] + size[0] <= x + w
                        && bounds[1] >= y
                        && bounds[1] + size[1] <= y + h =>
                {
                    Some(bounds[0] - x)
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(mark("end", [52.0, 32.0]), 12.0, "the end is the left");
    assert_eq!(
        mark("start", [52.0, 32.0]),
        300.0 - 12.0 - 52.0,
        "the start is the right"
    );
    assert_eq!(
        mark("box", [24.0, 24.0]),
        300.0 - 12.0 - 24.0,
        "the box sits at the start, inside its padding"
    );
    // The thumb, 4 inside the 32-high track: off toward the start, on toward the end.
    assert_eq!(
        mark("end", [24.0, 24.0]),
        12.0 + 52.0 - 4.0 - 24.0,
        "off is the right"
    );
    assert_eq!(mark("on", [24.0, 24.0]), 12.0 + 4.0, "on is the left");
}
