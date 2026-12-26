//! Native error codes a malformed host or wire input reaches, each by its code.
use serde_json::{Value, json};

#[track_caller]
fn code(result: Result<impl Sized, String>) -> String {
    let error = result.err().expect("expected an error");
    error.split(':').next().unwrap().to_owned()
}

fn wire(values: Value) -> Result<Vec<crate::protocol::Record>, String> {
    crate::protocol::decode_strict(values.as_array().unwrap())
}

#[test]
fn malformed_wire_names_the_broken_part() {
    assert_eq!(code(wire(json!([0, -1, "", ""]))), "VIEW_BUFFER");
    assert_eq!(code(wire(json!([0, -1, "", "", "", 2, 0]))), "VIEW_BUFFER");
    assert_eq!(code(wire(json!([0, "x", "", "", "", 0]))), "VIEW_PARENT");
    assert_eq!(code(wire(json!([0, -1, "", 7, "", 0]))), "VIEW_TEST_ID");
    assert_eq!(
        code(wire(json!([0, -1, "", "", "", 100000]))),
        "VIEW_FIELDS"
    );
}

#[test]
fn an_over_long_string_names_its_element_part_and_limit() {
    use crate::protocol::{limits, tag};
    let long = "x".repeat(limits::TEXT_BYTES + 1);
    let error = wire(json!([tag::TEXT, -1, "", "title", long, 0])).unwrap_err();
    assert_eq!(
        error,
        format!(
            "VIEW_LIMIT: text is {} bytes; the limit is {} (at <text> data-testid=\"title\")",
            limits::TEXT_BYTES + 1,
            limits::TEXT_BYTES
        )
    );
    let key = "k".repeat(limits::IDENTIFIER_BYTES + 1);
    let error = wire(json!([tag::VIEW, -1, key, "", "", 0])).unwrap_err();
    assert!(error.starts_with("VIEW_LIMIT: key is "), "{error}");
    assert!(
        error.contains("key=\"kkkk") && error.contains("…\")"),
        "{error}"
    );
}

#[test]
fn string_fields_parsed_again_are_bounded_before_parsing() {
    use crate::protocol::field;
    let data = |source: serde_json::Value| {
        wire(json!([
            0,
            -1,
            "",
            "",
            "",
            1,
            field::DATA_ATTRIBUTES,
            source
        ]))
    };
    assert!(data(json!({"x": "1"})).is_ok());
    assert_eq!(code(data(json!({"x": "a".repeat(2048)}))), "VIEW_PROP");
    assert!(crate::protocol::image_position(&json!([0.5, 0.5])).is_some());
    assert!(crate::protocol::image_position(&json!([0.5, 0.5, 0.5])).is_none());
}

#[test]
fn host_inputs_outside_their_contract_fail_by_code() {
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('text',{},'x')}",
    ))
    .unwrap();
    assert_eq!(
        code(page.set_environment(json!("dark"))),
        "VIEW_ENVIRONMENT"
    );
    assert_eq!(
        code(page.set_environment(json!({"palette": {"revision": 1, "colors": ["red"]}}))),
        "VIEW_ENVIRONMENT"
    );
    assert_eq!(
        code(
            page.receive_logic(crate::session::logic::ToView::ChannelClose {
                id: "c".into(),
                error: None,
            })
        ),
        "VIEW_BRIDGE"
    );
    assert_eq!(
        code(
            page.write_state(crate::session::state::StateWrite::Snapshot {
                rev: 1,
                state: json!([]),
            })
        ),
        "VIEW_STATE"
    );
    assert_eq!(code(page.request_leave("sideways")), "VIEW_LEAVE");
    assert_eq!(
        code(crate::interaction::chrome::ChromeNode::parse("[")),
        "VIEW_CHROME"
    );
    assert_eq!(
        code(crate::scene::color_filter::Saturation::new(-1.0)),
        "VIEW_FILTER"
    );
}

#[test]
fn every_field_of_a_common_kind_decodes_without_an_arm_of_its_own() {
    use crate::protocol::generated::{FIELDS, field, tag};
    for (id, (name, kind)) in FIELDS.iter().enumerate() {
        let (good, bad) = match *kind {
            "flag" => (json!(1), json!("x")),
            "handle" => (json!(7), json!("x")),
            "element-id" => (json!("a"), json!("a b")),
            "element-ids" => (json!("a b"), json!("")),
            _ => continue,
        };
        let tag = match id {
            field::WEB_HANDLES_DRAGS | field::WEB_HEARD => tag::WEBVIEW,
            _ => tag::VIEW,
        };
        let check = |value: &Value| super::super::values::check(tag, id, value);
        assert!(check(&good).is_ok(), "{name}: {:?}", check(&good));
        assert!(check(&bad).is_err(), "{name}");
    }
}

// A free-text string field falls through to the colour grammar unless it has an arm of its own.
#[test]
fn a_page_title_is_text_not_a_colour() {
    use crate::protocol::generated::{field, tag};
    let check = |value: Value| super::super::values::check(tag::PAGE, field::PAGE_TITLE, &value);
    assert!(check(json!("Adaptive Layout")).is_ok());
    assert!(check(json!(1)).is_err());
}

fn step(name: &str, times: f64, plus: f64) -> Value {
    let slot = crate::protocol::SCALES
        .iter()
        .position(|(slot, ..)| *slot == name)
        .unwrap();
    json!([slot, times, plus])
}

fn styled(id: usize, value: Value) -> Result<Vec<crate::protocol::Record>, String> {
    wire(json!([0, -1, "", "", "", 1, id, value]))
}

#[test]
fn a_scale_step_decodes_on_the_fields_its_family_lists() {
    use crate::protocol::field;
    for (id, value) in [
        (field::PADDING_TOP, step("space", 4.0, 0.0)),
        (field::FONT_SIZE, step("text.sm", 1.0, 0.0)),
        (field::LINE_HEIGHT, step("text.sm", 1.25, 0.0)),
        (field::LINE_HEIGHT, step("leading.sm", 1.0, 0.0)),
        (field::LINE_HEIGHT, step("space", 6.0, 0.0)),
        (field::LETTER_SPACING, step("text.sm", -0.025, 0.0)),
        (field::RADIUS, step("radius.lg", 1.0, 0.0)),
        (field::RADIUS, step("radius.lg", 1.0, -2.0)),
        (field::MARGIN_TOP, step("space", -2.0, 0.0)),
        (field::INSET_LEFT, step("space", -1.0, -1.0)),
        (field::WIDTH, step("em", 1.25, 0.0)),
        (field::MAX_HEIGHT, step("space", 64.0, 0.0)),
    ] {
        let records = styled(id, value.clone()).unwrap();
        let (slot, times, plus) = (
            value[0].as_u64().unwrap() as usize,
            value[1].as_f64().unwrap(),
            value[2].as_f64().unwrap(),
        );
        if crate::protocol::SCALES[slot].0 == "em" {
            assert_eq!(records[0].fields[0], (id, value), "em waits for layout");
            continue;
        }
        let (_, resolved) = &records[0].fields[0];
        assert!(resolved.is_number(), "{resolved}");
        assert_eq!(
            records[0].fields.steps(),
            [(
                id,
                crate::protocol::scales::Step::Number { slot, times, plus }
            )]
        );
    }
    let transition = |duration: Value, easing: Value| json!({"properties": ["opacity"], "durationMs": duration, "delayMs": 0, "easing": easing});
    let ok = transition(
        step("duration.base", 1.0, 0.0),
        step("ease.enter", 1.0, 0.0),
    );
    styled(field::TRANSITION, ok).unwrap();
}

#[test]
fn a_scale_step_outside_its_family_fails_with_the_slot_name() {
    use crate::protocol::field;
    // The element and field the refusal names follow its own text.
    let radius = step("radius.lg", 1.0, 0.0);
    assert_eq!(
        styled(field::PADDING_TOP, radius.clone()).unwrap_err(),
        format!(
            "VIEW_SCALE: paddingTop does not take radius.lg (at <view>, field paddingTop = {radius})"
        )
    );
    // The test id names the element; a long value is cut short.
    let long = "x".repeat(80);
    let error = wire(json!([0, -1, "", "card", "", 1, field::COLOR, long])).unwrap_err();
    assert!(
        error.ends_with(&format!(
            "(at <view> data-testid=\"card\", field color = \"{}…)",
            "x".repeat(47)
        )),
        "{error}"
    );
    let error = |id, value| {
        let error = styled(id, value).unwrap_err();
        error.split(" (at <").next().unwrap().to_owned()
    };
    assert_eq!(
        error(field::PADDING_TOP, step("radius.lg", 1.0, 0.0)),
        "VIEW_SCALE: paddingTop does not take radius.lg"
    );
    assert_eq!(
        error(field::RADIUS, step("em", 1.0, 0.0)),
        "VIEW_SCALE: radius does not take em"
    );
    // A field no family lists reads an array by its own grammar.
    assert_eq!(
        error(field::COLOR, step("space", 1.0, 0.0)),
        "VIEW_STYLE: expected color"
    );
    let slots = crate::protocol::SCALES.len();
    for bad in [
        json!([1.5, 1, 0]),
        json!([slots, 1, 0]),
        json!([-1, 1, 0]),
        json!([0, 1]),
        json!([0, 1, 0, 0]),
        json!([0, "1", 0]),
    ] {
        assert_eq!(code(styled(field::PADDING_TOP, bad)), "VIEW_SCALE");
    }
    assert_eq!(
        error(field::PADDING_TOP, step("space", -1.0, 0.0)),
        "VIEW_STYLE: paddingTop resolves below 0"
    );
    assert_eq!(
        code(styled(field::FONT_SIZE, step("text.sm", -1.0, -1.0))),
        "VIEW_STYLE"
    );
    let transition = |duration: Value, easing: Value| {
        json!(json!({"properties": ["opacity"], "durationMs": duration, "delayMs": 0, "easing": easing})
            .to_string())
    };
    for (duration, easing) in [
        (step("duration.base", 2.0, 0.0), json!("linear")),
        (step("duration.base", 1.0, 10.0), json!("linear")),
        (step("ease.enter", 1.0, 0.0), json!("linear")),
        (json!(120), step("duration.fast", 1.0, 0.0)),
        (json!(120), step("ease.exit", 1.0, 1.0)),
    ] {
        assert_eq!(
            code(styled(field::TRANSITION, transition(duration, easing))),
            "VIEW_TRANSITION"
        );
    }
}

#[test]
fn a_state_style_holds_paint_only_so_no_scale_step() {
    use crate::protocol::{field, state};
    let pairs = json!([state::PRESSED, [field::OPACITY, step("space", 1.0, 0.0)]]);
    assert_eq!(
        code(wire(json!([
            3,
            -1,
            "",
            "",
            "",
            1,
            field::STATE_STYLES,
            pairs
        ]))),
        "VIEW_STYLE"
    );
}

#[test]
fn an_array_on_a_field_no_scale_lists_reaches_the_session_unchanged() {
    use crate::protocol::{SCALE_STEP_FIELDS, field, tag};
    assert!(!SCALE_STEP_FIELDS.contains(&field::SELECTION_REQUEST));
    let request = json!([1, 0, 5]);
    let records = wire(json!([
        tag::INPUT,
        -1,
        "",
        "",
        "",
        1,
        field::SELECTION_REQUEST,
        request.clone()
    ]))
    .unwrap();
    assert_eq!(
        &records[0].fields[..],
        &[(field::SELECTION_REQUEST, request)]
    );
    assert!(records[0].fields.steps().is_empty());
}

#[test]
fn size_keywords_decimal_keyboards_and_the_scale_flag_decode() {
    use crate::protocol::{field, tag};
    for id in [
        field::MIN_WIDTH_KEYWORD,
        field::MIN_HEIGHT_KEYWORD,
        field::MAX_WIDTH_KEYWORD,
        field::MAX_HEIGHT_KEYWORD,
    ] {
        styled(id, json!("min-content")).unwrap();
        assert_eq!(code(styled(id, json!("auto"))), "VIEW_STYLE");
    }
    wire(json!([8, -1, "", "", "", 1, field::KEYBOARD, "decimal"])).unwrap();
    wire(json!([tag::PAGE, -1, "", "", "", 1, field::SCALE_REFS, 1])).unwrap();
}

#[test]
fn radius_steps_in_a_slider_part_resolve_and_follow_new_scales() {
    use crate::protocol::{field, scales, tag};
    let thumb = json!([field::RADIUS, step("radius.md", 1.0, 0.0), field::WIDTH, 20]);
    let records = wire(json!([
        tag::SLIDER,
        -1,
        "",
        "",
        "",
        2,
        field::ARIA_LABEL,
        "Volume",
        field::THUMB_STYLE,
        thumb
    ]))
    .unwrap();
    let radius = |records: &[crate::protocol::Record]| {
        let (_, value) = records[0]
            .fields
            .iter()
            .find(|(id, _)| *id == field::THUMB_STYLE)
            .unwrap();
        let part = crate::protocol::part_style(value).unwrap();
        part.iter()
            .find(|(id, _)| *id == field::RADIUS)
            .unwrap()
            .1
            .as_f64()
            .unwrap()
    };
    let builtin = scales::Scales::builtin().named("radius.md").unwrap();
    assert_eq!(radius(&records), builtin);

    let mut pushed = scales::Scales::builtin().push();
    let md = crate::protocol::SCALES
        .iter()
        .position(|(slot, _, _)| *slot == "radius.md")
        .unwrap();
    pushed["values"][md] = json!(builtin + 5.0);
    let rescaled = scales::rescale(&records, &scales::Scales::decode(&pushed).unwrap())
        .unwrap()
        .expect("the part holds a step");
    assert_eq!(radius(&rescaled), builtin + 5.0);
}

#[test]
fn radius_steps_in_a_state_styled_slider_part_resolve_and_follow_new_scales() {
    use crate::protocol::{field, scales, state, tag};
    let pressed = json!([field::RADIUS, step("radius.md", 1.0, 0.0)]);
    let records = wire(json!([
        tag::SLIDER,
        -1,
        "",
        "",
        "",
        2,
        field::ARIA_LABEL,
        "Volume",
        field::STATE_STYLES,
        [state::PRESSED, [field::THUMB_STYLE, pressed]]
    ]))
    .unwrap();
    let radius = |records: &[crate::protocol::Record]| {
        let delta = records[0].state_style(state::PRESSED).unwrap();
        let (_, value) = delta
            .iter()
            .find(|(id, _)| *id == field::THUMB_STYLE)
            .unwrap();
        crate::protocol::part_style(value).unwrap()[0].1.as_f64()
    };
    let builtin = scales::Scales::builtin().named("radius.md").unwrap();
    assert_eq!(radius(&records), Some(builtin));
    let mut pushed = scales::Scales::builtin().push();
    let md = crate::protocol::SCALES
        .iter()
        .position(|(slot, _, _)| *slot == "radius.md")
        .unwrap();
    pushed["values"][md] = json!(builtin + 5.0);
    let rescaled = scales::rescale(&records, &scales::Scales::decode(&pushed).unwrap())
        .unwrap()
        .expect("the state's part holds a step");
    assert_eq!(radius(&rescaled), Some(builtin + 5.0));
}

#[test]
fn motion_steps_in_a_transition_resolve_and_follow_new_scales() {
    use crate::protocol::{field, scales};
    let source = json!({"properties": ["opacity"], "durationMs": step("duration.base", 1.0, 0.0), "delayMs": 0, "easing": step("ease.exit", 1.0, 0.0)});
    let records = styled(field::TRANSITION, source).unwrap();
    let resolved = &records[0].fields[0].1;
    assert_eq!(resolved["durationMs"], json!(200.0));
    assert_eq!(resolved["easing"], json!([0.4, 0.0, 1.0, 1.0]));

    let mut pushed = scales::Scales::builtin().push();
    let base = crate::protocol::SCALES
        .iter()
        .position(|(slot, _, _)| *slot == "duration.base")
        .unwrap();
    pushed["values"][base] = json!(400);
    let rescaled = scales::rescale(&records, &scales::Scales::decode(&pushed).unwrap())
        .unwrap()
        .unwrap();
    let resolved = &rescaled[0].fields[0].1;
    assert_eq!(resolved["durationMs"], json!(400.0));
    // A plain transition is not a step and is kept as written.
    let plain =
        json!({"properties": ["opacity"], "durationMs": 120, "delayMs": 0, "easing": "linear"});
    let records = styled(field::TRANSITION, plain.clone()).unwrap();
    assert_eq!(records[0].fields[0].1, plain);
    assert!(records[0].fields.steps().is_empty());
}

#[test]
fn a_refused_value_fails_a_strict_decode_and_is_left_off_by_the_wire() {
    use crate::protocol::field;
    let buffer = json!([
        0,
        -1,
        "",
        "card",
        "",
        2,
        field::WIDTH,
        "12qu",
        field::HEIGHT,
        20
    ]);
    let strict = wire(buffer.clone()).expect_err("strict decode refuses");
    assert!(
        strict.contains("data-testid=\"card\"") && strict.contains("field width"),
        "{strict}"
    );
    let (records, _) = crate::protocol::decode_wire(buffer.as_array().unwrap(), None).unwrap();
    assert_eq!(records[0].refused, [strict]);
    assert!(records[0].get(field::WIDTH).is_none() && records[0].get(field::HEIGHT).is_some());
    assert!(records[0].get(field::RING).is_some());
}

#[test]
fn a_refused_list_field_still_fails_the_wire() {
    use crate::protocol::field;
    let buffer = json!([0, -1, "", "", "", 1, field::LIST_ID, 7]);
    assert!(crate::protocol::decode_wire(buffer.as_array().unwrap(), None).is_err());
}

#[test]
fn a_canvas_names_its_drawing_by_id_and_a_bad_id_is_placed_and_left_off() {
    use crate::protocol::{field, tag};
    let canvas = |id: Value| {
        json!([
            0,
            -1,
            "",
            "",
            "",
            0,
            tag::CANVAS,
            0,
            "",
            "pad",
            "",
            2,
            field::ARIA_LABEL,
            "Pad",
            field::CANVAS_DRAWING,
            id
        ])
    };
    let bad = canvas(json!({"ops": [23, 0, 0, 4, 4], "styles": []}));
    let strict = wire(bad.clone()).expect_err("strict decode refuses");
    assert!(
        strict.starts_with("VIEW_CANVAS") && strict.contains("data-testid=\"pad\""),
        "{strict}"
    );
    let (records, _) = crate::protocol::decode_wire(bad.as_array().unwrap(), None).unwrap();
    assert!(records[1].get(field::CANVAS_DRAWING).is_none());
    assert!(wire(canvas(json!(0))).is_err());
    let (records, _) =
        crate::protocol::decode_wire(canvas(json!(7)).as_array().unwrap(), None).unwrap();
    assert_eq!(crate::scene::canvas::id_of(&records[1]), Some(7));
}

#[test]
fn a_hint_delay_is_open_and_close_ms_within_ten_seconds() {
    use crate::protocol::{field, tag};
    let delay = |value: Value| {
        wire(json!([
            tag::BUTTON,
            -1,
            "",
            "",
            "",
            1,
            field::INTEREST_DELAY,
            value
        ]))
    };
    assert!(delay(json!({"open": 0, "close": 10000})).is_ok());
    assert!(delay(json!({"close": 600})).is_ok());
    for bad in [
        json!({}),
        json!({"open": 10001}),
        json!({"open": -1}),
        json!({"open": 1.5}),
        json!({"show": 100}),
        json!([100, 200]),
    ] {
        assert_eq!(code(delay(bad.clone())), "VIEW_PROP", "{bad}");
    }
}
