//! Native editor attributes: maxLength, bounds and step, date/time pickers.
use crate::ViewSession;
use crate::text::input::Edit;

fn replace(text: &str) -> Edit {
    Edit::Replace {
        text: text.into(),
        cursor: 1,
        composing: false,
    }
}

fn page(props: &str) -> (ViewSession, String, u64) {
    let module = super::source(&format!(
        "function render(){{const v=useLocal('');return h('view',{{}},h('input',{{key:'i',bind:v,autoFocus:true,{props}}}),h('text',{{}},'['+v.value+']'))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(300, 300, 1.0).unwrap();
    let id = first.nodes[1].identity.clone();
    let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    (page, id.to_string(), token)
}

fn shown(page: &mut ViewSession) -> String {
    page.layout(300, 300, 1.0).unwrap().nodes[2].text.clone()
}

#[test]
fn max_length_cuts_insertions_and_reports_the_kept_text() {
    let (mut page, id, token) =
        page("maxLength:4,autoComplete:'one-time-code',enterKeyHint:'done',spellCheck:false");
    let reply = page
        .edit_input(token, &id, &[replace("123456")], false)
        .unwrap()
        .unwrap();
    assert_eq!(reply.state.text, "1234");
    assert_eq!(shown(&mut page), "[1234]");
    let display = page.layout(300, 300, 1.0).unwrap();
    let input = display.nodes[1].input.as_ref().unwrap();
    assert_eq!(input.attributes.max_length, Some(4));
    assert_eq!(
        input.attributes.auto_complete.as_deref(),
        Some("one-time-code")
    );
    assert_eq!(input.attributes.enter_key_hint.as_deref(), Some("done"));
    assert_eq!(input.attributes.spell_check, Some(false));
    let json = serde_json::to_value(input).unwrap();
    assert_eq!(json["maxLength"], 4);
}

#[test]
fn a_numeric_keyboard_keeps_only_what_it_can_type() {
    let (mut digits, id, token) = page("type:'number',inputMode:'numeric'");
    let reply = digits
        .edit_input(token, &id, &[replace(".0")], false)
        .unwrap()
        .unwrap();
    assert_eq!(reply.state.text, "0");
    // A rejected character leaves the text and caret alone.
    let reply = digits
        .edit_input(token, &id, &[replace("-")], false)
        .unwrap()
        .unwrap();
    assert_eq!(
        (reply.state.text.as_str(), reply.state.selection),
        ("0", [1, 1])
    );
    let (mut decimal, id, token) = page("type:'number'");
    for typed in ["-", "1", ",", "5", ".", "-"] {
        decimal
            .edit_input(token, &id, &[replace(typed)], false)
            .unwrap();
    }
    assert_eq!(shown(&mut decimal), "[-1.5]");
}

#[test]
fn numbers_clamp_and_snap_when_the_editor_commits() {
    let (mut page, id, token) = page("type:'number',min:0,max:10,step:0.5");
    page.edit_input(token, &id, &[replace("12.2")], false)
        .unwrap();
    // While typing the raw text stands; blur commits the bounded value as input.
    assert_eq!(shown(&mut page), "[12.2]");
    assert!(page.blur_input(token, &id).unwrap());
    assert_eq!(shown(&mut page), "[10]");
}

#[test]
fn date_pickers_take_iso_values_within_bounds() {
    let (mut page, id, token) = page("type:'date',min:'2024-01-01',max:'2024-12-31'");
    let display = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(
        display.nodes[1]
            .input
            .as_ref()
            .unwrap()
            .attributes
            .picker
            .as_deref(),
        Some("date")
    );
    assert!(
        page.edit_input(token, &id, &[replace("31/12/2024")], false)
            .unwrap_err()
            .contains("ISO")
    );
    page.edit_input(token, &id, &[replace("2025-02-01")], true)
        .unwrap();
    assert_eq!(shown(&mut page), "[2024-12-31]");
}

#[test]
fn attribute_wire_is_bounded_and_tag_specific() {
    use crate::protocol::{decode_strict, field, tag};
    use serde_json::json;
    let one = |t: usize, id: usize, value: serde_json::Value| {
        decode_strict(json!([t, -1, "", "", "", 1, id, value]).as_array().unwrap())
    };
    assert!(one(tag::INPUT, field::MAX_LENGTH, json!(0)).is_err());
    assert!(one(tag::INPUT, field::AUTO_COMPLETE, json!("password")).is_err());
    assert!(one(tag::TEXTAREA, field::KEYBOARD, json!("date")).is_err());
    assert!(one(tag::TEXTAREA, field::INPUT_MIN, json!(1)).is_err());
    assert!(one(tag::INPUT, field::INPUT_MIN, json!("2024-13-01")).is_err());
    assert!(one(tag::INPUT, field::INPUT_STEP, json!(0)).is_err());
    assert!(one(tag::TEXTAREA, field::KEYBOARD, json!("search")).is_err());
    assert!(one(tag::INPUT, field::SPELL_CHECK, json!(1)).is_ok());
    let days = |value| one(tag::INPUT, field::DISABLED_DAYS, value);
    assert!(days(json!({"weekdays": [6, 7], "dates": ["2026-12-25"]})).is_ok());
    for bad in [
        json!({"weekdays": [0]}),
        json!({"weekdays": [8]}),
        json!({"dates": ["2026-13-01"]}),
        json!({"holidays": []}),
        json!([6]),
    ] {
        assert!(days(bad).is_err());
    }
    assert!(one(tag::TEXTAREA, field::DISABLED_DAYS, json!({})).is_err());
}

#[test]
fn a_date_picker_opens_with_the_editor_s_disabled_days() {
    let mut page = ViewSession::new(&super::source(
        "function render(){const d=useLocal('');return h('view',{},h('input',{'data-testid':'d',type:'date',bind:d,'aria-label':'Day',disabledDays:{weekdays:[6,7],dates:['2026-12-24']}}))}",
    ))
    .unwrap();
    let frame = page.layout(300, 400, 1.0).unwrap();
    let identity = frame
        .nodes
        .iter()
        .find(|n| n.test_id == "d")
        .unwrap()
        .identity
        .clone();
    page.focus_input(page.generation(), &identity)
        .unwrap()
        .unwrap();
    assert!(page.open_picker_now(&identity, Some("2026-12-21")).unwrap());
    let frame = page.layout(300, 400, 1.0).unwrap();
    let enabled = |day: &str| {
        frame
            .nodes
            .iter()
            .find(|n| n.test_id == format!("lx-picker-day-{day}"))
            .map(|n| n.on_click.is_some())
            .unwrap()
    };
    assert!(enabled("2026-12-23"));
    assert!(!enabled("2026-12-24"), "a listed date");
    assert!(!enabled("2026-12-26"), "a Saturday");
}

#[test]
fn the_frame_carries_the_keyboard_configuration_core_decided() {
    let (mut page, _, _) = page("enterKeyHint:'go',autoComplete:'current-password'");
    let display = page.layout(300, 300, 1.0).unwrap();
    let json = serde_json::to_value(display.nodes[1].input.as_ref().unwrap()).unwrap();
    assert_eq!(json["ime"]["returnKey"], "go");
    assert_eq!(json["ime"]["secure"], true);
    assert_eq!(json["ime"]["suggestions"], false);
    assert_eq!(json["ime"]["hideOnSubmit"], true);
    assert_eq!(json["ime"]["autoComplete"], "current-password");
}

#[test]
fn a_text_field_focused_after_a_numeric_one_takes_letters() {
    let module = super::source(
        "function render(){const n=useLocal('');const t=useLocal('');return h('view',{},h('input',{key:'n',bind:n,type:'number',inputMode:'numeric'}),h('input',{key:'t',bind:t}),h('text',{},'['+n.value+'|'+t.value+']'))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(300, 300, 1.0).unwrap();
    let (number, text) = (
        first.nodes[1].identity.to_string(),
        first.nodes[2].identity.to_string(),
    );
    let focused = page
        .focus_input(page.generation(), &number)
        .unwrap()
        .unwrap();
    page.edit_input(focused.token, &number, &[replace("5a")], false)
        .unwrap();
    page.layout(300, 300, 1.0).unwrap();
    let focused = page.focus_input(page.generation(), &text).unwrap().unwrap();
    let reply = page
        .edit_input(focused.token, &text, &[replace("a5")], false)
        .unwrap()
        .unwrap();
    assert_eq!(reply.state.text, "a5");
    assert_eq!(page.layout(300, 300, 1.0).unwrap().nodes[3].text, "[5|a5]");
}
