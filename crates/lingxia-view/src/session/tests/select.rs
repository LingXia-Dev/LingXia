//! `<select>`: picker request, choice through the input protocol and arrow keys, combobox semantics.
use crate::ViewSession;
use crate::interaction::frame::PresentedFrame;
use crate::interaction::view::{Dispatch, Effect, Key, ViewInteraction};
use crate::scene::paint::Paint;
use crate::session::lifecycle::{CommitTicket, PageTicket};
use std::sync::Arc;

const PAGE: &str = "function render(){const plan=useLocal('m');return h('view',{},h('select',{'data-testid':'s',bind:plan,'aria-label':'Plan',placeholder:'Choose',options:[{value:'m',label:'Monthly'},{value:'q',label:'Quarterly',disabled:true},{value:'y',label:'Yearly'}]}),h('text',{'data-testid':'t'},plan.value))}";

fn present(display: &crate::DisplayList) -> ViewInteraction {
    let mut interaction = ViewInteraction::default();
    interaction.presented(
        Arc::new(PresentedFrame::new(
            CommitTicket::new(1),
            1.0,
            display.nodes.clone(),
        )),
        0,
        &Default::default(),
        PageTicket::new(1),
    );
    interaction
}

fn shown(page: &mut ViewSession) -> String {
    let display = page.layout(300, 300, 1.0).unwrap();
    display
        .nodes
        .iter()
        .find(|n| n.test_id == "t")
        .unwrap()
        .text
        .clone()
}

#[test]
fn a_select_opens_its_picker_and_takes_choices_from_the_picker_and_arrows() {
    let mut page = ViewSession::new(&super::source(PAGE)).unwrap();
    let display = page.layout(300, 300, 1.0).unwrap();
    let index = display.nodes.iter().position(|n| n.test_id == "s").unwrap();
    let node = &display.nodes[index];
    assert_eq!(node.text, "Monthly");
    // Activation opens the View's picker instead of dispatching a click.
    let mut interaction = present(&display);
    let id = interaction.semantics().unwrap().ids.id(index).unwrap();
    let (handled, effects) = interaction.accessibility(
        id,
        crate::interaction::view::AccessibilityAction::Click,
        PageTicket::new(1),
    );
    assert!(handled && effects.contains(&Effect::Dispatch));
    assert!(matches!(
        interaction.take_dispatch().as_slice(),
        [crate::interaction::view::Dispatch::OpenSelect { .. }]
    ));
    let projected = interaction.semantics().unwrap().node(id).unwrap();
    assert_eq!(
        (
            projected.role,
            projected.name.as_str(),
            projected.text.as_str()
        ),
        (
            crate::semantics::projection::Role::ComboBox,
            "Plan",
            "Monthly"
        )
    );
    // The View's picker opens with the options and makes the choice; a disabled one is skipped.
    let (identity, generation) = (node.identity.clone(), page.generation());
    assert!(page.open_select(generation, &identity).unwrap());
    assert!(page.picker_key("ArrowDown").unwrap());
    assert!(page.picker_key("Enter").unwrap());
    assert_eq!(shown(&mut page), "y");
    // Arrows step over the disabled option without opening the picker.
    let display = page.layout(300, 300, 1.0).unwrap();
    let mut interaction = present(&display);
    interaction.key(Key::Tab, false, false, PageTicket::new(1));
    let (_, effects) = interaction.key(Key::Up, false, false, PageTicket::new(1));
    assert!(effects.contains(&Effect::Dispatch));
    let Dispatch::Select { index, .. } = interaction.take_dispatch().remove(0) else {
        panic!("expected a select dispatch")
    };
    assert_eq!(index, 0);
}

#[test]
fn automation_chooses_an_option_by_value_or_label() {
    use crate::interaction::view::AutomationAct;
    let mut page = ViewSession::new(&super::source(PAGE)).unwrap();
    let display = page.layout(300, 300, 1.0).unwrap();
    let mut interaction = present(&display);
    let choose = |interaction: &mut ViewInteraction, choice: &str| {
        interaction.automate(
            "[data-testid=\"s\"]",
            None,
            AutomationAct::SelectOption(choice.into()),
            false,
            PageTicket::new(1),
        )
    };
    assert!(
        choose(&mut interaction, "Yearly")
            .unwrap()
            .contains(&Effect::Dispatch)
    );
    assert!(matches!(
        interaction.take_dispatch()[..],
        [Dispatch::Select { index: 2, .. }]
    ));
    assert!(
        choose(&mut interaction, "q")
            .unwrap_err()
            .ends_with("is disabled")
    );
    assert!(
        choose(&mut interaction, "weekly")
            .unwrap_err()
            .contains("has no option")
    );
}

/// Automation picks on the presented frame; a re-render (a tab switch) may commit before the
/// worker runs the choice. It finds its option again by value instead of being dropped.
#[test]
fn a_view_side_choice_on_a_superseded_frame_finds_its_option_by_value() {
    let page_source = "function render(){const plan=useLocal('m'),tab=useLocal(0);return h('view',{},h('button',{'data-testid':'tab',onClick:()=>tab.set(tab.value+1)},`tab ${tab.value}`),tab.value>0?h('text',{},'shifted'):null,h('select',{'data-testid':'s',bind:plan,'aria-label':'Plan',options:[{value:'m',label:'Monthly'},{value:'y',label:'Yearly'}]}),h('text',{'data-testid':'t'},plan.value))}";
    let mut page = ViewSession::new(&super::source(page_source)).unwrap();
    let display = page.layout(300, 300, 1.0).unwrap();
    let seen = page.generation();
    let find = |display: &crate::DisplayList, id: &str| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == id)
            .unwrap()
            .clone()
    };
    let select = find(&display, "s").identity;
    assert!(
        page.click(seen, find(&display, "tab").on_click.unwrap())
            .unwrap()
    );
    page.layout(300, 300, 1.0).unwrap();
    assert!(
        !page.presented_commit(seen),
        "the tab switch relaid the View out"
    );
    // The input protocol's strict path still refuses a stale commit.
    assert!(!page.select_option(seen, &select, 1).unwrap());
    assert!(page.choose_option(seen, &select, 1, "y").unwrap());
    assert_eq!(shown(&mut page), "y");
    page.take_clicks();
    assert!(!page.choose_option(seen, &select, 1, "gone").unwrap());
    // Recorded like a refused click, so the host warns and fails the automation call.
    let refused = page.take_clicks();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].outcome, Err("its option is gone"));
}

#[test]
fn a_long_label_stays_on_one_line_with_an_ellipsis() {
    let label = "Quarterly billing with the annual discount applied";
    let source = super::source(&format!(
        "function render(){{return h('view',{{style:{{width:140}}}},h('select',{{'aria-label':'Plan',value:'q',options:[{{value:'q',label:'{label}'}}]}}))}}"
    ));
    let display = ViewSession::new(&source)
        .unwrap()
        .layout(300, 300, 1.0)
        .unwrap();
    let (mut lines, mut glyphs) = (Vec::new(), 0);
    for paint in display.commands.iter() {
        if let Paint::Text { glyphs: run, .. } = paint {
            glyphs += run.len();
            lines.extend(run.iter().map(|glyph| glyph.y.round() as i32));
        }
    }
    lines.dedup();
    assert_eq!(lines.len(), 1, "one line");
    assert!(glyphs < label.len(), "cut short: {glyphs}");
}

#[test]
fn the_picker_reads_each_group_by_name_around_its_options() {
    use crate::semantics::projection::Role;
    let mut page = ViewSession::new(&super::source(
        "function render(){return h('view',{},h('select',{'data-testid':'s','aria-label':'Region',options:[{value:'any',label:'Anywhere'},{value:'de',label:'Germany',group:'Europe'},{value:'fr',label:'France',group:'Europe'},{value:'jp',label:'Japan',group:'Asia'}]}))}",
    ))
    .unwrap();
    let display = page.layout(400, 600, 1.0).unwrap();
    let node = display.nodes.iter().find(|n| n.test_id == "s").unwrap();
    assert_eq!(
        node.select.as_ref().unwrap().options[1].group.as_deref(),
        Some("Europe")
    );
    assert!(
        page.open_select(page.generation(), &node.identity.clone())
            .unwrap()
    );
    let display = page.layout(400, 600, 1.0).unwrap();
    let mut interaction = present(&display);
    let semantics = interaction.semantics().unwrap();
    let read: Vec<_> = (0..display.nodes.len())
        .filter_map(|index| semantics.node(semantics.ids.id(index)?))
        .collect();
    let named = |role: Role| -> Vec<String> {
        read.iter()
            .filter(|n| n.role == role)
            .map(|n| n.name.clone())
            .collect()
    };
    assert_eq!(named(Role::Group), ["Europe", "Asia"]);
    assert_eq!(
        named(Role::Option),
        ["Anywhere", "Germany", "France", "Japan"],
        "the headings are not options, nor read as text"
    );
    let europe = read.iter().find(|n| n.name == "Europe").unwrap();
    let germany = read.iter().find(|n| n.name == "Germany").unwrap();
    assert_eq!(germany.parent, Some(europe.id));
    assert!(
        !read
            .iter()
            .any(|n| n.role != Role::Group && n.name == "Europe"),
        "the heading is read once, as the group's name"
    );
}
