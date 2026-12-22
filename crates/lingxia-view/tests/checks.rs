use lingxia_view::protocol::{decode_strict, field, tag};
use serde_json::json;

#[test]
fn boolean_control_wire_rejects_invalid_values_callbacks_and_children() {
    use field::{CHECKED, ENABLED, ON_CHECKED_CHANGE, ON_CLICK, ON_INPUT};
    use tag::{CHECKBOX, SWITCH, TEXT, VIEW};
    let text_child = |t: usize| json!([t, -1, "", "", "", 0, TEXT, 0, "", "", "Child", 0]);
    for t in [CHECKBOX, SWITCH] {
        let valid = json!([
            t,
            -1,
            "",
            "preference",
            "A label",
            3,
            CHECKED,
            1,
            ON_CHECKED_CHANGE,
            42,
            ENABLED,
            1
        ]);
        assert_eq!(decode_strict(valid.as_array().unwrap()).unwrap()[0].tag, t);
        for invalid in [
            json!([t, -1, "", "", "", 1, CHECKED, true]),
            json!([t, -1, "", "", "", 1, CHECKED, 2]),
            json!([t, -1, "", "", "", 1, CHECKED, -1]),
            json!([t, -1, "", "", "", 1, ON_CHECKED_CHANGE, 0]),
            json!([t, -1, "", "", "", 1, ON_CHECKED_CHANGE, 9007199254740992u64]),
            json!([t, -1, "", "", "", 1, ON_CLICK, 42]),
            json!([t, -1, "", "", "", 1, ON_INPUT, 42]),
        ] {
            assert!(
                decode_strict(invalid.as_array().unwrap()).is_err(),
                "{invalid}"
            );
        }
    }
    // A checkbox and a switch compose content; containers carry no inline text.
    assert!(decode_strict(text_child(CHECKBOX).as_array().unwrap()).is_ok());
    assert!(decode_strict(text_child(SWITCH).as_array().unwrap()).is_ok());
    let labeled_column = json!([CHECKBOX, -1, "", "", "", 0, VIEW, 0, "", "", "Child", 0]);
    assert!(decode_strict(labeled_column.as_array().unwrap()).is_err());
    for t in 0..CHECKBOX {
        for f in [CHECKED, ON_CHECKED_CHANGE] {
            let invalid = json!([t, -1, "", "", "", 1, f, 1]);
            assert!(
                decode_strict(invalid.as_array().unwrap()).is_err(),
                "{invalid}"
            );
        }
    }
}
