//! The role contract reports what a page left out, and nothing on a page that states it all.
use crate::interaction::frame::PresentedFrame;
use crate::semantics::{
    contract::{self, Rule},
    ids::SemanticIds,
    projection::Projection,
};

fn frame(render: &str) -> PresentedFrame {
    let source = crate::session::tests::source(&format!("function render(){{return {render}}}"));
    let mut page = crate::ViewSession::new(&source).unwrap();
    let display = page.layout(300, 800, 1.0).unwrap();
    PresentedFrame::new(
        crate::session::lifecycle::CommitTicket::new(1),
        1.0,
        display.nodes,
    )
}

/// Each violation's rule and the test id of the node it names.
fn violations(render: &str) -> Vec<(Rule, String)> {
    let frame = frame(render);
    let mut ids = SemanticIds::default();
    ids.update(frame.nodes.iter().map(|n| n.identity.as_ref()));
    let projection = Projection {
        frame: &frame,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    contract::check(&projection)
        .into_iter()
        .map(|v| (v.rule, v.test_id))
        .collect()
}

#[test]
fn a_tablist_with_no_selected_tab_is_advice_not_a_violation() {
    let frame = frame(
        "h('view',{role:'tablist','aria-label':'Views','data-testid':'tabs'},h('button',{role:'tab','aria-selected':false,onClick(){}},'Day'),h('button',{role:'tab','aria-selected':false,onClick(){}},'Week'))",
    );
    let mut ids = SemanticIds::default();
    ids.update(frame.nodes.iter().map(|n| n.identity.as_ref()));
    let projection = Projection {
        frame: &frame,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    assert!(contract::check(&projection).is_empty());
    let advice = contract::review(&projection);
    assert!(
        advice
            .iter()
            .any(|v| v.advisory && v.rule == Rule::Chosen && v.test_id == "tabs"),
        "{advice:?}"
    );
}

fn has(found: &[(Rule, String)], rule: Rule, test_id: &str) -> bool {
    found.iter().any(|(r, id)| *r == rule && id == test_id)
}

#[test]
fn a_page_that_states_every_role_contract_passes() {
    let found = violations(
        "h('page',{},h('view',{role:'tablist','aria-label':'Sections'},h('button',{role:'tab','aria-selected':false,onClick(){}},'Overview'),h('button',{role:'tab','aria-selected':true,onClick(){}},'Details')),h('view',{role:'tabpanel','aria-label':'Details'},h('text',{},'Body')),h('view',{role:'radiogroup','aria-label':'Size'},h('button',{role:'radio','aria-checked':false,onClick(){}},'S'),h('button',{role:'radio','aria-checked':true,onClick(){}},'M')),h('view',{role:'toolbar','aria-label':'Format'},h('button',{onClick(){}},'Bold'),h('button',{onClick(){}},'Italic')),h('view',{role:'tree','aria-label':'Files'},h('button',{role:'treeitem','aria-level':1,'aria-expanded':true,onClick(){}},'src'),h('button',{role:'treeitem','aria-level':2,onClick(){}},'a.rs')),h('popover',{id:'view-menu',mode:'auto',open:true,role:'menu','aria-label':'View'},h('button',{role:'menuitemcheckbox','aria-checked':true,onClick(){}},'Wrap'),h('button',{role:'menuitem',onClick(){}},'Zoom')))",
    );
    assert_eq!(found, vec![]);
}

#[test]
fn unnamed_controls_and_sets_are_reported() {
    let found = violations(
        "h('view',{},h('button',{'data-testid':'icon',onClick(){}}),h('view',{role:'radiogroup','data-testid':'group'},h('button',{role:'radio','aria-checked':true,onClick(){}},'Daily')))",
    );
    assert!(has(&found, Rule::Name, "icon"), "{found:?}");
    assert!(has(&found, Rule::Name, "group"), "{found:?}");
}

#[test]
fn an_item_outside_its_composite_is_reported() {
    let found = violations(
        "h('view',{},h('button',{'data-testid':'stray',role:'tab','aria-selected':true,onClick(){}},'Week'),h('view',{role:'menu','aria-label':'More'},h('button',{'data-testid':'opt',role:'option',onClick(){}},'Pear')))",
    );
    assert!(has(&found, Rule::Owner, "stray"), "{found:?}");
    assert!(has(&found, Rule::Owner, "opt"), "{found:?}");
}

#[test]
fn missing_states_and_choices_are_reported() {
    let found = violations(
        "h('view',{},h('view',{role:'tablist','data-testid':'none'},h('button',{'data-testid':'bare',role:'tab',onClick(){}},'Day'),h('button',{role:'tab','aria-selected':false,onClick(){}},'Week')),h('view',{role:'tablist','data-testid':'two'},h('button',{role:'tab','aria-selected':true,onClick(){}},'Month'),h('button',{role:'tab','aria-selected':true,onClick(){}},'Year')),h('view',{role:'radiogroup','aria-label':'Plan','data-testid':'radios'},h('button',{role:'radio','aria-checked':true,onClick(){}},'Free'),h('button',{role:'radio','aria-checked':true,onClick(){}},'Pro')))",
    );
    assert!(has(&found, Rule::State, "bare"), "{found:?}");
    assert!(
        !has(&found, Rule::Chosen, "none"),
        "none selected is advice: {found:?}"
    );
    assert!(has(&found, Rule::Chosen, "two"), "{found:?}");
    assert!(has(&found, Rule::Chosen, "radios"), "{found:?}");
}

#[test]
fn an_empty_choice_is_reported_but_an_empty_list_box_is_not() {
    let found = violations(
        "h('view',{},h('view',{role:'radiogroup','aria-label':'Plan','data-testid':'radios',style:{height:40}},h('text',{},'Loading')),h('view',{role:'listbox','aria-label':'Results','data-testid':'results',style:{height:40}},h('text',{},'No results')))",
    );
    assert!(has(&found, Rule::Items, "radios"), "{found:?}");
    assert!(!has(&found, Rule::Items, "results"), "{found:?}");
}

#[test]
fn twin_siblings_are_reported_but_repeated_rows_are_not() {
    let found = violations(
        "h('view',{},h('view',{style:{flexDirection:'row'}},h('button',{onClick(){}},'Delete'),h('button',{'data-testid':'twin',onClick(){}},'Delete')),h('view',{role:'list','aria-label':'Bills'},h('view',{role:'listitem',style:{flexDirection:'row'}},h('text',{},'Water'),h('button',{'data-testid':'row-a',onClick(){}},'Pay')),h('view',{role:'listitem',style:{flexDirection:'row'}},h('text',{},'Power'),h('button',{'data-testid':'row-b',onClick(){}},'Pay'))))",
    );
    assert!(has(&found, Rule::Distinct, "twin"), "{found:?}");
    assert!(
        found
            .iter()
            .filter(|(r, _)| *r == Rule::Distinct)
            .all(|(_, id)| id == "twin"),
        "rows each have their own Pay: {found:?}"
    );
}

#[test]
fn a_composite_with_an_extra_control_takes_two_tab_stops() {
    let found = violations(
        "h('view',{},h('view',{role:'tablist','aria-label':'Files','data-testid':'tabs'},h('button',{role:'tab','aria-selected':true,onClick(){}},'main.rs'),h('button',{onClick(){}},'Close')))",
    );
    assert!(has(&found, Rule::TabStops, "tabs"), "{found:?}");
}

#[test]
fn a_composite_nested_in_another_counts_toward_itself_alone() {
    let found = violations(
        "h('view',{},h('view',{role:'toolbar','aria-label':'Format','data-testid':'bar'},h('button',{onClick(){}},'Bold'),h('view',{role:'radiogroup','aria-label':'Align','data-testid':'align'},h('button',{role:'radio','aria-checked':true,onClick(){}},'Left'),h('button',{role:'radio','aria-checked':false,onClick(){}},'Right'))))",
    );
    assert!(!has(&found, Rule::TabStops, "bar"), "{found:?}");
    assert!(!has(&found, Rule::TabStops, "align"), "{found:?}");
}

#[test]
fn rule_codes_match_their_serialized_names() {
    for rule in [
        Rule::Name,
        Rule::Items,
        Rule::Owner,
        Rule::State,
        Rule::Chosen,
        Rule::Distinct,
        Rule::TabStops,
    ] {
        assert_eq!(serde_json::to_value(rule).unwrap(), rule.as_str());
    }
}

#[test]
fn a_grid_of_rows_without_cells_is_reported_once() {
    let found = violations(
        "h('view',{},h('view',{role:'grid','aria-label':'Orders','data-testid':'table'},h('view',{role:'row',style:{flexDirection:'row'}},h('text',{},'#1'),h('button',{onClick(){}},'Open')),h('view',{role:'row',style:{flexDirection:'row'}},h('text',{},'#2'),h('button',{onClick(){}},'Refund'))))",
    );
    assert!(has(&found, Rule::Items, "table"), "{found:?}");
    assert!(!has(&found, Rule::TabStops, "table"), "{found:?}");
}

#[test]
fn a_menu_inside_a_toolbar_keeps_its_stops_to_itself() {
    let found = violations(
        "h('view',{},h('view',{role:'toolbar','aria-label':'Edit','data-testid':'bar'},h('button',{onClick(){}},'Undo'),h('popover',{id:'more',mode:'auto',open:true,role:'menu','aria-label':'More'},h('button',{role:'menuitem',onClick(){}},'Cut'),h('button',{role:'menuitem',onClick(){}},'Paste'))))",
    );
    assert!(!has(&found, Rule::TabStops, "bar"), "{found:?}");
}

/// The lines a dev build logs for the page `source`.
fn logged(source: &str) -> Vec<String> {
    let mut page = crate::ViewSession::new(&crate::session::tests::source(source)).unwrap();
    let display = page.layout(300, 800, 1.0).unwrap();
    let frame = PresentedFrame::new(
        crate::session::lifecycle::CommitTicket::new(1),
        1.0,
        display.nodes,
    );
    let mut ids = SemanticIds::default();
    ids.update(frame.nodes.iter().map(|n| n.identity.as_ref()));
    let projection = Projection {
        frame: &frame,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    contract::review(&projection)
        .iter()
        .map(|violation| contract::line(&frame, violation))
        .collect()
}

#[test]
fn a_violation_names_the_element_and_where_it_was_written() {
    // A dev build: each element carries where it was written.
    let found = logged(
        "function Row(){return h('button',{__loc:'kit/src/row.tsx:3:5',onClick(){},style:{width:40,height:40}})}\n\
         function render(){return h('view',{__loc:'pages/home.tsx:9:1'},h(Row,{__loc:'pages/home.tsx:9:3'}),h('button',{__loc:'pages/home.tsx:10:3','data-testid':'save',onClick(){}},'Save'),h('button',{__loc:'pages/home.tsx:11:3','data-testid':'save-2',onClick(){}},'Save'))}",
    );
    assert!(
        found.contains(
            &"name: a focusable control needs an accessible name: <button> at kit/src/row.tsx:3:5 in Row (pages/home.tsx:9:3)"
                .to_owned()
        ),
        "{found:#?}"
    );
    assert!(
        found.iter().any(|line| line.starts_with("distinct")
            && line.contains(": <button> data-testid=\"save-2\" \"Save\" at pages/home.tsx:11:3")),
        "{found:#?}"
    );
    // A release build has no locations: the nearest test id and the identity say where it is.
    let found = logged(
        "function render(){return h('view',{'data-testid':'bar'},h('button',{onClick(){},style:{width:40,height:40}}),h('button',{onClick(){},style:{width:40,height:40}},h('view',{'data-testid':'switcher',style:{width:8,height:8}})))}",
    );
    let named = |near: &str| {
        found.iter().any(|line| {
            line.starts_with(&format!(
                "name: a focusable control needs an accessible name: <button> {near} at /"
            ))
        })
    };
    assert!(named("inside data-testid=\"bar\""), "{found:#?}");
    assert!(named("containing data-testid=\"switcher\""), "{found:#?}");
}

#[test]
fn a_dev_build_says_where_every_element_the_rules_judge_was_written() {
    // Every kind of element the rules can flag: controls, an image, a link, a role and the
    // handlers that make a view or a canvas a keyboard stop, in a scroll, a List and beside a
    // video.
    let source = crate::session::tests::source(
        "function render(){const at='p.tsx:1:1';return h('scroll',{__loc:at,style:{height:700}},\
         h('button',{__loc:at,onClick(){}},'Go'),h('text',{},h('link',{__loc:at,onClick(){}},'Terms')),\
         h('input',{__loc:at,'aria-label':'Name',value:''}),h('textarea',{__loc:at,'aria-label':'Note',value:''}),\
         h('checkbox',{__loc:at,'aria-label':'Keep',value:false,onChange(){}}),h('switch',{__loc:at,'aria-label':'Sync',value:false,onChange(){}}),\
         h('slider',{__loc:at,'aria-label':'Level',value:3,onChange(){}}),\
         h('select',{__loc:at,'aria-label':'Plan',value:'a',options:[{value:'a',label:'A'}],onChange(){}}),\
         h('image',{__loc:at,src:'a.png',alt:'Logo',style:{width:20,height:20}}),\
         h('view',{__loc:at,role:'group','aria-label':'Box'}),\
         h('view',{__loc:at,reorderHandle:true,'aria-label':'Reorder row',style:{width:20,height:20}}),\
         h('view',{__loc:at,onPinch(){},'aria-label':'Map',style:{width:20,height:20}}),\
         h('canvas',{__loc:at,'aria-label':'Pad',onPinch(){},style:{width:20,height:20}}),\
         h('view',{__loc:at,'aria-label':'Dial',onPointer(){},onAdjust(){},'aria-valuenow':2,style:{width:20,height:20}}),\
         h('button',{__loc:at,'aria-label':'Info',interestFor:'tip',style:{width:20,height:20}}),h('popover',{id:'tip',mode:'hint'},h('text',{},'More')),\
         h('video',{__loc:at,src:'clip.mp4',style:{width:40,height:30}}),\
         h(listTag,{__loc:at,count:2,height:()=>20,style:{height:40},row:i=>h('button',{__loc:at,onClick(){}},String(i))}))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let display = page.layout(300, 800, 1.0).unwrap();
    let judged: Vec<_> = display
        .nodes
        .iter()
        .filter(|node| crate::interaction::frame::focusable(node) || node.role.is_some())
        .collect();
    assert!(judged.len() >= 15, "{}", judged.len());
    let unplaced: Vec<_> = judged
        .iter()
        .filter(|node| node.source.is_none())
        .map(|node| format!("<{}> {:?}", node.tag, node.role))
        .collect();
    assert!(unplaced.is_empty(), "{unplaced:#?}");
}

#[test]
fn a_composed_control_line_names_the_text_inside_it() {
    let found = logged(
        "function render(){return h('view',{},h('button',{'data-testid':'a',onClick(){}},h('text',{},'Save')),h('button',{'data-testid':'b',onClick(){}},h('text',{},'Save')))}",
    );
    assert!(
        found.iter().any(|line| line.starts_with("distinct")
            && line.contains("<button> data-testid=\"b\" \"Save\"")),
        "{found:#?}"
    );
}
