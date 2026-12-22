use crate::protocol::*;
use serde_json::json;

fn payload() -> Value {
    let fixtures: Value = serde_json::from_str(include_str!(
        "../../../../../packages/lingxia-view/tests/fixtures/animations.json"
    ))
    .unwrap();
    fixtures["blink"].clone()
}

#[test]
fn animation_field_is_append_only_validated_and_not_silently_rendered() {
    assert_eq!(FIELDS[field::ANIMATION], ("animation", "animation"));
    let source = payload();
    let records = decode_strict(
        json!([0, -1, "", "", "", 1, field::ANIMATION, source])
            .as_array()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(records[0].get(field::ANIMATION), Some(&source));
    assert!(
        crate::Renderer::default()
            .layout(&records, 80, 80, 1.0)
            .err()
            .unwrap()
            .contains("requires animation presentation scheduling")
    );
    for value in [
        Value::Null,
        json!(0),
        json!("null"),
        json!("{}"),
        json!({}),
        {
            let mut stepped = source.clone();
            stepped["easing"] = json!("step-start");
            stepped
        },
    ] {
        assert!(
            decode_strict(
                json!([0, -1, "", "", "", 1, field::ANIMATION, value])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
}

#[test]
fn aggregate_animation_payload_is_bounded_before_layout() {
    // A key this host does not know still counts toward the page's budget.
    let mut source = payload();
    source["padding"] = json!(" ".repeat(32000));
    let mut buffer = json!([0, -1, "", "", "", 0]).as_array().unwrap().clone();
    for index in 0..9 {
        buffer.extend(
            json!([0, 0, index.to_string(), "", "", 1, field::ANIMATION, source])
                .as_array()
                .unwrap()
                .clone(),
        );
    }
    let error = decode_strict(&buffer).err().unwrap();
    assert!(error.contains("page payload budget"), "{error}");
}

#[test]
fn a_transition_takes_a_spring_easing_by_bounce() {
    let transition = |easing: Value| {
        let source =
            json!({"properties": ["transform"], "durationMs": 300, "delayMs": 0, "easing": easing});
        decode_strict(
            json!([0, -1, "", "", "", 1, field::TRANSITION, source])
                .as_array()
                .unwrap(),
        )
    };
    assert!(transition(json!({"spring": 0.25})).is_ok());
    assert!(transition(json!({"spring": 0})).is_ok());
    for bad in [
        json!({"spring": 1.0}),
        json!({"spring": "0.2"}),
        json!({"spring": 0.2, "x": 1}),
    ] {
        assert!(transition(bad).is_err());
    }
}
