//! Moving editor focus: `enterKeyHint` next/previous and an editor handle's `focus()`.
use crate::ViewSession;

const FORM: &str = "function render(){const a=useLocal(''),b=useLocal(''),c=useLocal(''),sent=useLocal(''),first=useEditor();return h('view',{},h('input',{key:'a',bind:a,ref:first,autoFocus:true,enterKeyHint:'next',onSubmit:()=>sent.set('a')}),h('input',{key:'off',value:'',disabled:true}),h('input',{key:'b',bind:b,enterKeyHint:'previous'}),h('input',{key:'c',bind:c,enterKeyHint:'next',onSubmit:()=>{sent.set('c');first.focus()}}),h('text',{},'['+sent.value+']'))}";

fn focused(frame: &crate::DisplayList) -> Vec<usize> {
    frame
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.input.as_ref().is_some_and(|i| i.edit_token.is_some()))
        .map(|(index, _)| index)
        .collect()
}

#[test]
fn next_and_previous_walk_enabled_editors_in_reading_order_and_the_last_submits() {
    let mut page = ViewSession::new(&super::source(FORM)).unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let id = |i: usize| frame.nodes[i].identity.clone();
    let (a, b, c) = (id(1), id(3), id(4));
    let token = frame.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    // `next` skips the disabled editor and does not submit.
    let reply = page.edit_input(token, &a, &[], true).unwrap().unwrap();
    assert_eq!(reply.moved_to.as_deref(), Some(&*b));
    let frame = page.prepare_native(300, 400, 1.0, false, None, Ok).unwrap();
    assert_eq!(focused(&frame), [3]);
    assert_eq!(frame.nodes[5].text, "[]");
    assert!(page.input_state(reply.token, &b).is_some());
    // `previous` goes back.
    let reply = page
        .edit_input(reply.token, &b, &[], true)
        .unwrap()
        .unwrap();
    assert_eq!(reply.moved_to.as_deref(), Some(&*a));
    // The last editor in its direction submits, and that callback may focus by binding.
    let token = page
        .focus_input(page.generation(), &c)
        .unwrap()
        .unwrap()
        .token;
    let reply = page.edit_input(token, &c, &[], true).unwrap().unwrap();
    assert!(reply.moved_to.is_none() && reply.needs_view_render);
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(frame.nodes[5].text, "[c]");
    assert_eq!(focused(&frame), [1]);
    let json: serde_json::Value = serde_json::to_value(&reply).unwrap();
    assert!(json.get("moved_to").is_none());
}

#[test]
fn submitting_an_unfocused_editor_runs_its_input_method_action() {
    let mut page = ViewSession::new(&super::source(FORM)).unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let c = frame.nodes[4].identity.clone();
    assert!(page.submit_editor(page.generation(), &c).unwrap());
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(frame.nodes[5].text, "[c]");
}

#[test]
fn after_the_user_ends_editing_a_focus_the_page_makes_raises_no_keyboard() {
    let mut page = ViewSession::new(&super::source(
        "function render(){const a=useLocal(''),editor=useEditor();return h('view',{},h('input',{key:'a',bind:a,ref:editor,autoFocus:true}),h('button',{onClick:()=>editor.focus()},'again'))}",
    ))
    .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let input = frame.nodes[1].input.as_ref().unwrap();
    assert!(
        input.raise_keyboard,
        "autoFocus on open raises the keyboard"
    );
    let (a, token) = (frame.nodes[1].identity.clone(), input.edit_token.unwrap());
    assert!(page.blur_input(token, &a).unwrap());
    let frame = page.prepare_native(300, 400, 1.0, false, None, Ok).unwrap();
    let click = frame.nodes[2].on_click.unwrap();
    assert!(page.click(page.generation(), click).unwrap());
    let frame = page.layout(300, 400, 1.0).unwrap();
    let input = frame.nodes[1].input.as_ref().unwrap();
    assert!(input.edit_token.is_some(), "the page focused its editor");
    assert!(!input.raise_keyboard, "but the user had ended editing");
    let focused = page.focus_input(page.generation(), &a).unwrap().unwrap();
    let frame = page.prepare_native(300, 400, 1.0, false, None, Ok).unwrap();
    let input = frame.nodes[1].input.as_ref().unwrap();
    assert_eq!(input.edit_token, Some(focused.token));
    assert!(
        input.raise_keyboard,
        "a focus the user asks for raises it again"
    );
}

#[test]
fn focus_within_styles_the_ancestors_of_the_focused_editor() {
    let module = super::source(
        "function render(){const a=useLocal(''),b=useLocal('');return h('view',{style:{backgroundColor:'#ffffff'}},h('view',{className:'ring',style:{padding:10,height:60}},h('input',{key:'a',bind:a})),h('input',{key:'b',bind:b}))}",
    )
    .replace(
        "__lingxiaPublish(render);",
        "configureClasses([{name:'ring',when:{state:'focusWithin'},style:{backgroundColor:'#ff0000'}}]);__lingxiaPublish(render);",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let red = |frame: crate::DisplayList| {
        let raster = frame.rasterize().unwrap();
        let width = raster.pixels.width() as usize;
        let at = (2 * width + 2) * 4;
        raster.pixels.data_as_u8_slice()[at..at + 3] == [255, 0, 0]
    };
    let frame = page.layout(300, 400, 1.0).unwrap();
    let id = |name: &str| {
        frame
            .nodes
            .iter()
            .find(|n| n.input.is_some() && n.identity.contains(name))
            .unwrap()
            .identity
            .clone()
    };
    let (a, b) = (id("k:1:a"), id("k:1:b"));
    assert!(!red(frame));
    page.focus_input(page.generation(), &a).unwrap().unwrap();
    assert!(
        red(page.layout(300, 400, 1.0).unwrap()),
        "an editor inside it has focus"
    );
    page.focus_input(page.generation(), &b).unwrap().unwrap();
    assert!(
        !red(page.layout(300, 400, 1.0).unwrap()),
        "focus moved outside it"
    );
}

#[test]
fn an_editor_scrolled_out_of_view_keeps_focus() {
    let mut page = ViewSession::new(&super::source(
        "function render(){const a=useLocal('');return h('scroll',{style:{height:200}},h('input',{key:'a',bind:a,autoFocus:true}),h('view',{style:{height:2000}}))}",
    ))
    .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(focused(&frame), [1]);
    let region = frame.nodes[0].identity.to_string();
    let frame = page
        .prepare_native(
            300,
            400,
            1.0,
            false,
            Some(&std::collections::HashMap::from([(region, 1500.0)])),
            Ok,
        )
        .unwrap();
    let input = frame.nodes[1].visible_bounds;
    assert!(
        input[3] <= 0.0 || input[2] <= 0.0,
        "the editor is off screen: {input:?}"
    );
    assert_eq!(focused(&frame), [1], "and still focused");
}

#[test]
fn focus_from_a_submit_moves_to_an_editor_scrolled_out_of_view_and_reveals_it() {
    let mut page = ViewSession::new(&super::source(
        "function render(){const a=useLocal(''),b=useLocal(''),second=useEditor();return h('scroll',{style:{height:200}},h('input',{key:'a',bind:a,autoFocus:true,enterKeyHint:'next',onSubmit:()=>second.focus()}),h('view',{style:{height:600}}),h('input',{key:'b',bind:b,ref:second}))}",
    ))
    .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let a = frame.nodes[1].identity.clone();
    assert_eq!(focused(&frame), [1]);
    let below = frame.nodes[3].visible_bounds;
    assert!(
        below[2] <= 0.0 || below[3] <= 0.0,
        "b starts out of view: {below:?}"
    );
    let token = frame.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    page.edit_input(token, &a, &[], true).unwrap().unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(focused(&frame), [3], "b takes the focus");
    let frame = page.layout(300, 400, 1.0).unwrap();
    let shown = frame.nodes[3].visible_bounds;
    assert!(
        shown[2] > 0.0 && shown[3] > 0.0,
        "and is scrolled into view: {shown:?}"
    );
}

#[test]
fn a_credential_field_emptied_by_its_native_input_reports_an_empty_value() {
    use crate::interaction::ime::{Credential, credential_fields};
    use crate::text::input::Edit;
    let mut page = ViewSession::new(&super::source(
        "function render(){const u=useLocal('');return h('view',{},h('input',{key:'u',bind:u,autoFocus:true,autoComplete:'username'}),h('text',{},'['+u.value+']'))}",
    ))
    .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let user = frame.nodes[1].identity.clone();
    let token = frame.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    // What a platform sends for its native input's whole value: select all, then replace.
    let whole = |text: &str| {
        [
            Edit::FinishComposition,
            Edit::SelectAll,
            Edit::Replace {
                text: text.into(),
                cursor: 1,
                composing: false,
            },
        ]
    };
    page.edit_input(token, &user, &whole("A"), false)
        .unwrap()
        .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let fields = credential_fields(&frame.nodes);
    assert_eq!(fields.len(), 1);
    assert_eq!(
        (fields[0].kind, fields[0].value.as_str()),
        (Credential::Username, "A")
    );
    page.edit_input(token, &user, &whole(""), false)
        .unwrap()
        .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(credential_fields(&frame.nodes)[0].value, "");
    assert_eq!(
        frame.nodes[2].text, "[]",
        "and the page's own value is empty too"
    );
}

#[test]
fn a_submit_that_clears_a_focused_textarea_repaints_it_empty() {
    use crate::text::input::Edit;
    let mut page = ViewSession::new(&super::source(
        "function render(){const draft=useLocal('');const sent=useLocal('');return h('view',{},h('textarea',{key:'reply',bind:draft,autoFocus:true,onSubmit:()=>{sent.set(draft.value);draft.set('')}}),h('text',{},'['+sent.value+']'))}",
    ))
    .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let reply = frame.nodes[1].identity.clone();
    let token = frame.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    let typed = [Edit::Replace {
        text: "Thanks".into(),
        cursor: 1,
        composing: false,
    }];
    page.edit_input(token, &reply, &typed, false).unwrap();
    page.layout(300, 400, 1.0).unwrap();
    page.edit_input(token, &reply, &[], true).unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(frame.nodes[2].text, "[Thanks]");
    let input = frame.nodes[1].input.as_ref().unwrap();
    assert!(input.edit_token.is_some(), "still focused");
    let shown = input
        .edit
        .as_ref()
        .map_or(input.value.as_str(), |edit| edit.text.as_str());
    assert_eq!(shown, "");
}

#[test]
fn a_fill_reaches_every_field_and_no_focus_moves() {
    let mut page = ViewSession::new(&super::source(
        "function render(){const a=useLocal(''),b=useLocal(''),c=useLocal('kept'),log=useLocal('');const say=s=>()=>log.set(log.value+s);return h('view',{},h('input',{key:'a',bind:a,onFocus:say('a+'),onBlur:say('a-')}),h('input',{key:'b',bind:b,onFocus:say('b+'),onBlur:say('b-')}),h('input',{key:'c',bind:c,readOnly:true}),h('text',{},[a.value,b.value,c.value,log.value].join('|')))}",
    ))
    .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let ids: Vec<String> = (1..4)
        .map(|i| frame.nodes[i].identity.to_string())
        .collect();
    let generation = page.generation();
    let token = page
        .focus_input(generation, &ids[1])
        .unwrap()
        .unwrap()
        .token;
    page.layout(300, 400, 1.0).unwrap();
    // The focused field in the middle: neither order may lose a value.
    let fields = [(0, "ada"), (1, "secret"), (2, "changed")];
    let fields = fields.map(|(i, text)| (ids[i].clone(), text.to_owned()));
    assert!(page.fill_editors(fields.to_vec()).unwrap());
    let frame = page.layout(300, 400, 1.0).unwrap();
    assert_eq!(frame.nodes[4].text, "ada|secret|kept|b+");
    assert_eq!(
        frame.nodes[2].input.as_ref().unwrap().edit_token,
        Some(token)
    );
}

#[test]
fn a_disabled_field_is_still_a_credential_and_still_autofillable() {
    use crate::interaction::ime::{autofillable, credential_fields};
    let shown = |attributes: &str| {
        let source = format!("function render(){{return h('input',{{value:'x',{attributes}}})}}");
        let mut page = ViewSession::new(&super::source(&source)).unwrap();
        let nodes = page.layout(300, 400, 1.0).unwrap().nodes.clone();
        (credential_fields(&nodes).len(), autofillable(&nodes))
    };
    assert_eq!(shown("disabled:true,autoComplete:'username'"), (1, true));
    assert_eq!(shown("autoComplete:'email'"), (0, true));
    assert_eq!(shown("autoComplete:'off'"), (0, false));
    assert_eq!(shown("'aria-label':'Plain'"), (0, false));
}
