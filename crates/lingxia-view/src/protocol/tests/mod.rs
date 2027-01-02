mod animation;
mod environment;
mod errors;
mod fields;
pub(crate) mod frame_contract;
mod list_keys;

use super::values::state_styles;
use super::*;
use serde_json::json;
#[test]
fn letter_spacing_accepts_signed_lengths_and_rejects_invalid_wire_values() {
    for value in [json!(-1024), json!(0), json!(1.5), json!(1024)] {
        assert!(
            decode_strict(
                json!([2, -1, "", "", "Title", 1, field::LETTER_SPACING, value])
                    .as_array()
                    .unwrap()
            )
            .is_ok()
        );
    }
    for value in [json!(-1025), json!(1025), json!("1px"), json!(null)] {
        assert!(
            decode_strict(
                json!([2, -1, "", "", "Title", 1, field::LETTER_SPACING, value])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
}
#[test]
fn flex_basis_wire_is_bounded_and_typed() {
    for value in [
        json!("auto"),
        json!(0),
        json!(16384),
        json!(".5%"),
        json!("100%"),
    ] {
        assert!(
            decode_strict(
                json!([0, -1, "", "", "", 1, field::FLEX_BASIS, value])
                    .as_array()
                    .unwrap()
            )
            .is_ok()
        );
    }
    for value in [
        json!(-1),
        json!(16385),
        json!("-1%"),
        json!("1e2%"),
        json!(".%."),
        json!("auto "),
        json!("10px"),
        json!(null),
    ] {
        assert!(
            decode_strict(
                json!([0, -1, "", "", "", 1, field::FLEX_BASIS, value])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
}

#[test]
fn rejects_malformed_candidates() {
    for input in [
        json!([]),
        json!([0]),
        json!([99, -1, "", "", "", 0]),
        json!([0, 0, "", "", "", 0]),
        json!([0, -1, "", "", "", 1, FIELDS.len(), 0]),
        json!([0, -1, "", "", "", 1, 0, -1]),
    ] {
        assert!(decode_strict(input.as_array().unwrap()).is_err());
    }
}
#[test]
fn parent_offsets_and_keys_are_validated() {
    let valid = json!([0, -1, "", "", "", 0, 2, 0, "a", "greeting", "Hello", 0]);
    let records = decode_strict(valid.as_array().unwrap()).unwrap();
    assert_eq!(records[1].parent, Some(0));
    let duplicate = json!([
        0, -1, "", "", "", 0, 2, 0, "a", "", "one", 0, 2, 0, "a", "", "two", 0
    ]);
    assert!(decode_strict(duplicate.as_array().unwrap()).is_err());
}
#[test]
fn overflow_wrap_options_are_validated_on_the_wire() {
    for value in [json!("normal"), json!("break-word"), json!("anywhere")] {
        let buffer = json!([2, -1, "", "", "address", 1, 64, value]);
        assert!(decode_strict(buffer.as_array().unwrap()).is_ok());
    }
    for value in [json!("break-all"), json!(0), json!(null)] {
        let buffer = json!([2, -1, "", "", "address", 1, 64, value]);
        assert!(decode_strict(buffer.as_array().unwrap()).is_err());
    }
}

#[test]
fn flex_wrap_options_are_validated_on_the_wire() {
    for value in [json!("nowrap"), json!("wrap"), json!("wrap-reverse")] {
        assert!(
            decode_strict(json!([0, -1, "", "", "", 1, 87, value]).as_array().unwrap()).is_ok()
        );
    }
    for value in [json!("normal"), json!(0), json!(null)] {
        assert!(
            decode_strict(json!([0, -1, "", "", "", 1, 87, value]).as_array().unwrap()).is_err()
        );
    }
}

#[test]
fn word_break_options_are_validated_on_the_wire() {
    for value in [json!("normal"), json!("break-all"), json!("keep-all")] {
        let buffer = json!([2, -1, "", "", "address", 1, 63, value]);
        assert!(decode_strict(buffer.as_array().unwrap()).is_ok());
    }
    for value in [
        json!("break-word"),
        json!("anywhere"),
        json!(0),
        json!(null),
    ] {
        let buffer = json!([2, -1, "", "", "address", 1, 63, value]);
        assert!(decode_strict(buffer.as_array().unwrap()).is_err());
    }
}

#[test]
fn composed_buttons_validate_names_and_descendants_on_the_wire() {
    let valid = json!([
        3,
        -1,
        "",
        "button",
        "",
        2,
        41,
        "Open inbox",
        8,
        1,
        0,
        0,
        "",
        "",
        "",
        0,
        2,
        10,
        "",
        "title",
        "Inbox",
        0
    ]);
    assert_eq!(decode_strict(valid.as_array().unwrap()).unwrap().len(), 3);
    let unlabeled = json!([
        3, -1, "", "button", "", 1, 8, 1, 0, 0, "", "", "", 0, 2, 8, "", "", "Inbox", 0
    ]);
    assert_eq!(
        decode_strict(unlabeled.as_array().unwrap()).unwrap().len(),
        3
    );
    // Controls may nest (each keeps its own target); a scroll or list may not.
    for tag in [5, 6] {
        let mut invalid = valid.clone();
        invalid[16] = json!(tag);
        assert!(
            decode_strict(invalid.as_array().unwrap()).is_err(),
            "nested tag {tag}"
        );
    }
    for label in [json!(""), json!(" "), json!(null)] {
        let mut invalid = valid.clone();
        invalid[7] = label;
        assert!(decode_strict(invalid.as_array().unwrap()).is_err());
    }
    let mut mixed = valid;
    mixed[4] = json!("also text");
    assert!(decode_strict(mixed.as_array().unwrap()).is_err());
}

#[test]
fn a_link_button_holds_controls_but_never_another_link_button() {
    let card = |inner_link: u64| {
        json!([
            3,
            -1,
            "",
            "card",
            "",
            2,
            field::LINK,
            1,
            8,
            1,
            3,
            0,
            "",
            "inner",
            "Like",
            2,
            field::LINK,
            inner_link,
            8,
            2
        ])
    };
    assert_eq!(decode_strict(card(0).as_array().unwrap()).unwrap().len(), 2);
    let nested = card(1);
    let error = decode_strict(nested.as_array().unwrap()).unwrap_err();
    assert!(error.contains("VIEW_LINK"), "{error}");
}

#[test]
fn composed_checkboxes_validate_names_and_descendants_on_the_wire() {
    let valid = json!([
        10,
        -1,
        "",
        "button",
        "",
        2,
        41,
        "Open inbox",
        40,
        1,
        0,
        0,
        "",
        "",
        "",
        0,
        2,
        10,
        "",
        "title",
        "Inbox",
        0
    ]);
    assert_eq!(decode_strict(valid.as_array().unwrap()).unwrap().len(), 3);
    // Controls may nest (each keeps its own target); a scroll or list may not.
    for tag in [5, 6] {
        let mut invalid = valid.clone();
        invalid[16] = json!(tag);
        assert!(
            decode_strict(invalid.as_array().unwrap()).is_err(),
            "nested tag {tag}"
        );
    }
    for label in [json!(""), json!(" "), json!(null)] {
        let mut invalid = valid.clone();
        invalid[7] = label;
        assert!(decode_strict(invalid.as_array().unwrap()).is_err());
    }
    let mut mixed = valid;
    mixed[4] = json!("also text");
    assert!(decode_strict(mixed.as_array().unwrap()).is_err());
}

#[test]
fn scroll_axis_is_single_axis_and_requires_a_nonvirtual_scroll() {
    for axis in ["horizontal", "vertical"] {
        assert!(
            decode_strict(
                json!([5, -1, "", "", "", 1, field::SCROLL_AXIS, axis])
                    .as_array()
                    .unwrap()
            )
            .is_ok()
        );
    }
    for tag in [0, 1, 6, 8] {
        assert!(
            decode_strict(
                json!([tag, -1, "", "", "", 1, field::SCROLL_AXIS, "horizontal"])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
    for axis in [json!("both"), json!(0), json!(null)] {
        assert!(
            decode_strict(
                json!([5, -1, "", "", "", 1, field::SCROLL_AXIS, axis])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
}

#[test]
fn scroll_accepts_children_but_spacer_remains_a_leaf() {
    let mut buffer = json!([5, -1, "", "", "", 0, 3, 0, "button", "", "Hello", 0]);
    assert_eq!(
        decode_strict(buffer.as_array().unwrap()).unwrap()[1].parent,
        Some(0)
    );
    buffer[0] = json!(4);
    assert!(decode_strict(buffer.as_array().unwrap()).is_err());
}
#[test]
fn layout_style_values_are_validated_on_the_wire() {
    for id in 28..=32 {
        for value in [json!(-1), json!(16385), json!("100"), json!(null)] {
            assert!(
                decode_strict(json!([0, -1, "", "", "", 1, id, value]).as_array().unwrap())
                    .is_err()
            );
        }
        assert!(decode_strict(json!([0, -1, "", "", "", 1, id, 0]).as_array().unwrap()).is_ok());
    }
    for (id, valid, invalid) in [
        (33, "stretch", "between"),
        (34, "between", "stretch"),
        (35, "end", "auto"),
    ] {
        assert!(
            decode_strict(json!([0, -1, "", "", "", 1, id, valid]).as_array().unwrap()).is_ok()
        );
        assert!(
            decode_strict(
                json!([0, -1, "", "", "", 1, id, invalid])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
        assert!(decode_strict(json!([0, -1, "", "", "", 1, id, 1]).as_array().unwrap()).is_err());
    }
    for (id, value) in [(33, "center"), (34, "between")] {
        assert!(
            decode_strict(json!([6, -1, "", "", "", 1, id, value]).as_array().unwrap())
                .unwrap_err()
                .contains("VIEW_LIST: rows require")
        );
    }
}

#[test]
fn typography_rejects_unbounded_numbers_and_unrecognized_families() {
    for (id, value) in [
        (36, json!(0)),
        (36, json!(1001)),
        (36, json!("bold")),
        (37, json!(-1)),
        (37, json!(16385)),
        (38, json!("Arial")),
        (38, json!(1)),
    ] {
        assert!(
            decode_strict(
                json!([2, -1, "", "", "Hello", 1, id, value])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
    for (id, value) in [
        (36, json!(1)),
        (36, json!(1000)),
        (37, json!(32)),
        (38, json!("sans")),
        (38, json!("mono")),
    ] {
        assert!(
            decode_strict(
                json!([2, -1, "", "", "Hello", 1, id, value])
                    .as_array()
                    .unwrap()
            )
            .is_ok()
        );
    }
}

#[test]
fn backdrop_rejects_out_of_range_and_non_numeric_wire_values() {
    for (id, max) in [(field::BACKDROP_BLUR, 64), (field::BACKDROP_SATURATION, 16)] {
        for value in [json!(0), json!(1.5), json!(max)] {
            assert!(
                decode_strict(json!([0, -1, "", "", "", 1, id, value]).as_array().unwrap()).is_ok()
            );
        }
        for value in [
            json!(-1),
            json!(max + 1),
            json!("4"),
            json!(true),
            Value::Null,
        ] {
            assert!(
                decode_strict(json!([0, -1, "", "", "", 1, id, value]).as_array().unwrap())
                    .is_err()
            );
        }
    }
}

#[test]
fn state_styles_rejects_recursive_geometry_and_invalid_paints() {
    assert!(
        state_styles(
            tag::INPUT,
            &json!([
                state::FOCUS,
                [field::BACKGROUND, "#ffffff", field::OPACITY, 0.5]
            ])
        )
        .is_ok()
    );
    for value in [
        json!([state::FOCUS, [field::STATE_STYLES, []]]),
        json!([state::FOCUS, [field::WIDTH, 20]]),
        json!([state::FOCUS, [field::OPACITY, 2]]),
        json!([state::FOCUS, [field::BACKGROUND, "bad"]]),
        json!([
            state::FOCUS,
            [field::BACKGROUND, "#fff", field::BACKGROUND, "#000"]
        ]),
        json!([state::FOCUS, [field::BACKGROUND]]),
        json!([]),
    ] {
        assert!(state_styles(tag::INPUT, &value).is_err(), "{value}");
    }
    assert!(
        decode_strict(
            json!([
                tag::BUTTON,
                -1,
                "",
                "",
                "",
                1,
                field::STATE_STYLES,
                [state::FOCUS, [field::BACKGROUND, "#ffffff"]]
            ])
            .as_array()
            .unwrap()
        )
        .is_err()
    );
}

#[test]
fn placeholder_color_validates_wire_colors() {
    for value in [json!("#12345680"), json!("text-muted/60")] {
        assert!(
            decode_strict(
                json!([
                    8,
                    -1,
                    "",
                    "",
                    "",
                    2,
                    field::PLACEHOLDER_COLOR,
                    value,
                    21,
                    ""
                ])
                .as_array()
                .unwrap()
            )
            .is_ok()
        );
    }
    for value in [json!(4), json!("invalid-color"), json!(true), Value::Null] {
        assert!(
            decode_strict(
                json!([
                    8,
                    -1,
                    "",
                    "",
                    "",
                    2,
                    field::PLACEHOLDER_COLOR,
                    value,
                    21,
                    ""
                ])
                .as_array()
                .unwrap()
            )
            .is_err()
        );
    }
}

#[test]
fn opacity_rejects_out_of_range_and_non_numeric_wire_values() {
    for value in [json!(0), json!(0.5), json!(1)] {
        assert!(
            decode_strict(json!([0, -1, "", "", "", 1, 58, value]).as_array().unwrap()).is_ok()
        );
    }
    for value in [
        json!(-0.01),
        json!(1.01),
        json!("0.5"),
        json!(true),
        Value::Null,
    ] {
        assert!(
            decode_strict(json!([0, -1, "", "", "", 1, 58, value]).as_array().unwrap()).is_err()
        );
    }
}

#[test]
fn padding_and_border_edges_are_bounded_nonnegative_lengths() {
    for field in [59, 60, 61, 62, 65, 67, 68, 69, 70] {
        for value in [json!(0), json!(0.5), json!(16384)] {
            assert!(
                decode_strict(
                    json!([0, -1, "", "", "", 1, field, value])
                        .as_array()
                        .unwrap()
                )
                .is_ok()
            );
        }
        for value in [
            json!(-1),
            json!(16385),
            json!("12"),
            json!(true),
            Value::Null,
        ] {
            assert!(
                decode_strict(
                    json!([0, -1, "", "", "", 1, field, value])
                        .as_array()
                        .unwrap()
                )
                .is_err()
            );
        }
    }
}

#[test]
fn every_colour_field_takes_the_css_colour_grammar() {
    // A placeholder in currentColor draws in the editor's own colour.
    for value in [
        "currentColor",
        "#123456",
        "#f00",
        "oklch(0.6 0.2 250)",
        "red",
    ] {
        assert!(
            decode_strict(
                json!([9, -1, "", "", "", 1, field::PLACEHOLDER_COLOR, value])
                    .as_array()
                    .unwrap()
            )
            .is_ok(),
            "{value}"
        );
    }
    for value in ["#12345", "redd", "rgb(from red r g b)"] {
        assert!(
            decode_strict(
                json!([9, -1, "", "", "", 1, field::PLACEHOLDER_COLOR, value])
                    .as_array()
                    .unwrap()
            )
            .is_err(),
            "{value}"
        );
    }
    for field in [5, 6, 66] {
        for value in ["currentColor", "#123456", "#12345680"] {
            assert!(
                decode_strict(
                    json!([0, -1, "", "", "", 1, field, value])
                        .as_array()
                        .unwrap()
                )
                .is_ok()
            );
        }
    }
    for value in [json!("invalid"), json!(12), Value::Null] {
        assert!(
            decode_strict(json!([0, -1, "", "", "", 1, 66, value]).as_array().unwrap()).is_err()
        );
    }
}

#[test]
fn submit_on_enter_requires_a_textarea_boolean() {
    for value in [0, 1] {
        assert!(
            decode_strict(json!([9, -1, "", "", "", 1, 83, value]).as_array().unwrap()).is_ok()
        );
    }
    for tag in [0, 8, 14] {
        assert!(decode_strict(json!([tag, -1, "", "", "", 1, 83, 1]).as_array().unwrap()).is_err());
    }
    for value in [json!(2), json!(true), json!("true"), Value::Null] {
        assert!(
            decode_strict(json!([9, -1, "", "", "", 1, 83, value]).as_array().unwrap()).is_err()
        );
    }
}

#[test]
fn automatic_height_rejects_conflicting_dimensions() {
    assert!(decode_strict(json!([9, -1, "", "", "", 1, 82, 1]).as_array().unwrap()).is_ok());
    for value in [json!(0), json!(2), json!(true), json!("auto"), Value::Null] {
        assert!(
            decode_strict(json!([9, -1, "", "", "", 1, 82, value]).as_array().unwrap()).is_err()
        );
    }
    for field in [1, 75] {
        for fields in [
            vec![json!(82), json!(1), json!(field), json!(100)],
            vec![json!(field), json!(100), json!(82), json!(1)],
        ] {
            let mut record = json!([9, -1, "", "", "", 2]).as_array().unwrap().clone();
            record.extend(fields);
            assert!(decode_strict(&record).unwrap_err().contains("conflicting"));
        }
    }
}

#[test]
fn percentage_dimensions_reject_conflicts_and_invalid_wire_values() {
    for (index, absolute) in [0, 1, 28, 29, 30, 31].into_iter().enumerate() {
        let field = 74 + index;
        assert!(
            decode_strict(json!([0, -1, "", "", "", 1, field, 72]).as_array().unwrap()).is_ok()
        );
        for value in [json!(-1), json!(16385), json!("72%"), Value::Null] {
            assert!(
                decode_strict(
                    json!([0, -1, "", "", "", 1, field, value])
                        .as_array()
                        .unwrap()
                )
                .is_err()
            );
        }
        for fields in [
            vec![json!(absolute), json!(100), json!(field), json!(72)],
            vec![json!(field), json!(72), json!(absolute), json!(100)],
        ] {
            let mut record = json!([0, -1, "", "", "", 2]).as_array().unwrap().clone();
            record.extend(fields);
            assert!(decode_strict(&record).unwrap_err().contains("conflicting"));
        }
    }
}

#[test]
fn vector_wire_requires_source_and_enforces_frame_geometry_budget() {
    let source = serde_json::json!({"viewBox":[0,0,24,24],"paths":[{"d":"M0 0h24v24H0z"}]});
    assert!(
        decode_strict(
            json!([tag::VECTOR, -1, "", "", "", 1, 80, source])
                .as_array()
                .unwrap()
        )
        .is_ok()
    );
    assert!(
        decode_strict(
            json!([0, -1, "", "", "", 1, 80, source])
                .as_array()
                .unwrap()
        )
        .is_err()
    );
    assert!(decode_strict(json!([tag::VECTOR, -1, "", "", "", 0]).as_array().unwrap()).is_err());
    assert!(
        decode_strict(
            json!([
                tag::VECTOR,
                -1,
                "",
                "",
                "",
                1,
                80,
                source,
                2,
                0,
                "",
                "",
                "child",
                0
            ])
            .as_array()
            .unwrap()
        )
        .is_err()
    );
    let path = format!("M0 0{}", "l1 0".repeat(4000));
    let source = serde_json::json!({"viewBox":[0,0,24,24],"paths":[{"d":path}]});
    let mut records = json!([0, -1, "", "", "", 0]).as_array().unwrap().clone();
    for _ in 0..33 {
        records.extend(
            json!([tag::VECTOR, 0, "", "", "", 1, 80, source])
                .as_array()
                .unwrap()
                .iter()
                .cloned(),
        );
    }
    assert!(
        decode_strict(&records)
            .unwrap_err()
            .contains("geometry budget")
    );
}

#[test]
fn text_alignment_wire_values_are_validated() {
    for value in [
        "start",
        "end",
        "left",
        "center",
        "right",
        "justify",
        "match-parent",
    ] {
        assert!(
            decode_strict(
                json!([2, -1, "", "", "Text", 1, 71, value])
                    .as_array()
                    .unwrap()
            )
            .is_ok()
        );
    }
    for value in [json!("stretch"), json!(0), Value::Null] {
        assert!(
            decode_strict(
                json!([2, -1, "", "", "Text", 1, 71, value])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
}

#[test]
fn compiled_wire_table_matches_the_contract_schema() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../contracts/view/schema.json"
    );
    // Published crates ship without the package tree; the repository gate runs this.
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let schema: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(contract_drift(&schema), Vec::<String>::new());
}

#[test]
fn contract_drift_reports_fields_missing_on_either_side() {
    let current = json!({
        "viewAbi": VIEW_ABI,
        "tags": TAGS,
        "options": {},
        "fields": FIELDS.iter().enumerate().map(|(id, (wire, kind))| json!({"id": id, "wire": wire, "kind": kind})).collect::<Vec<_>>(),
    });
    let mut extra = current.clone();
    extra["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": FIELDS.len(), "wire": "added", "kind": "number"}));
    assert!(contract_drift(&extra).iter().any(|e| e.contains("added")));
    let mut missing = current.clone();
    missing["fields"].as_array_mut().unwrap().pop();
    assert!(!contract_drift(&missing).is_empty());
    let mut renamed = current;
    renamed["tags"][0] = json!("box");
    assert!(contract_drift(&renamed).iter().any(|e| e.contains("box")));
}

#[test]
fn contract_drift_reports_admission_and_limit_changes() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../contracts/view/schema.json"
    );
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let schema: Value = serde_json::from_str(&text).unwrap();
    let mut limit = schema.clone();
    limit["limits"]["nodes"] = json!(limits::NODES + 1);
    assert!(
        contract_drift(&limit)
            .iter()
            .any(|e| e.contains("limit nodes"))
    );
    let mut leaf = schema.clone();
    leaf["admission"]["text"]["children"] = json!("any");
    assert!(
        contract_drift(&leaf)
            .iter()
            .any(|e| e.contains("admission text"))
    );
    let mut widened = schema.clone();
    widened["fields"][field::ON_CLICK]["tags"] = json!(["button", "scroll"]);
    assert!(
        contract_drift(&widened)
            .iter()
            .any(|e| e.contains(&format!("field admission {}", field::ON_CLICK)))
    );
    let mut opened = schema;
    opened["fields"][field::LIST_ROW_INDEX]
        .as_object_mut()
        .unwrap()
        .remove("parent");
    assert!(!contract_drift(&opened).is_empty());
}

fn contract_drift(schema: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    if schema["viewAbi"] != VIEW_ABI {
        errors.push(format!("viewAbi {} != {VIEW_ABI}", schema["viewAbi"]));
    }
    let tags: Vec<&str> = schema["tags"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if tags != TAGS {
        errors.push(format!("tags {tags:?} != {TAGS:?}"));
    }
    let fields = schema["fields"].as_array().unwrap();
    for index in 0..fields.len().max(FIELDS.len()) {
        let schema_field = fields.get(index).map(|f| {
            (
                f["wire"].as_str().unwrap_or(""),
                f["kind"].as_str().unwrap_or(""),
            )
        });
        if schema_field != FIELDS.get(index).copied() {
            errors.push(format!(
                "field {index}: schema {schema_field:?}, native {:?}",
                FIELDS.get(index)
            ));
        }
    }
    if let Some(kinds) = schema["options"].as_object() {
        for (kind, values) in kinds {
            let values: Vec<&str> = values
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            if options(kind) != Some(values.as_slice()) {
                errors.push(format!("options {kind}"));
            }
        }
    }
    if let Some(table) = schema["limits"].as_object() {
        let native = [
            ("nodes", limits::NODES),
            ("depth", limits::DEPTH),
            ("animationBytes", limits::ANIMATION_BYTES),
            ("itemKeyBytes", limits::ITEM_KEY_BYTES),
            ("imageBytes", limits::IMAGE_BYTES),
            ("sourceBytes", limits::SOURCE_BYTES),
            ("visibleImageBytes", limits::VISIBLE_IMAGE_BYTES),
            ("decodedImageBytes", limits::DECODED_IMAGE_BYTES),
            ("transitionMs", limits::TRANSITION_MS),
            ("evalBudgetMs", limits::EVAL_BUDGET_MS),
            (
                "evalBudgetDebugMultiplier",
                limits::EVAL_BUDGET_DEBUG_MULTIPLIER,
            ),
            ("evalWarmupMultiplier", limits::EVAL_WARMUP_MULTIPLIER),
            ("evalLimitMs", limits::EVAL_LIMIT_MS),
            ("editorTextBytes", limits::EDITOR_TEXT_BYTES),
            ("inputRequestBytes", limits::INPUT_REQUEST_BYTES),
            ("inputBatchEdits", limits::INPUT_BATCH_EDITS),
            ("clipboardBytes", limits::CLIPBOARD_BYTES),
            ("pasteRequestBytes", limits::PASTE_REQUEST_BYTES),
            ("clipboardItems", limits::CLIPBOARD_ITEMS),
            ("transferFiles", limits::TRANSFER_FILES),
            ("wireValues", limits::WIRE_VALUES),
            ("textBytes", limits::TEXT_BYTES),
            ("identifierBytes", limits::IDENTIFIER_BYTES),
            ("listRows", limits::LIST_ROWS),
            ("gridTracks", limits::GRID_TRACKS),
            ("selectOptions", limits::SELECT_OPTIONS),
            ("vectorSourceBytes", limits::VECTOR_SOURCE_BYTES),
            ("vectorPathBytes", limits::VECTOR_PATH_BYTES),
            ("vectorPathSegments", limits::VECTOR_PATH_SEGMENTS),
            ("vectorPathWork", limits::VECTOR_PATH_WORK),
            ("vectorWork", limits::VECTOR_WORK),
            ("canvasOps", limits::CANVAS_OPS),
            ("canvasValues", limits::CANVAS_VALUES),
            ("canvasMarks", limits::CANVAS_MARKS),
            ("canvasStyleBytes", limits::CANVAS_STYLE_BYTES),
            ("canvasWork", limits::CANVAS_WORK),
            ("canvasSegments", limits::CANVAS_SEGMENTS),
            ("canvasTextBytes", limits::CANVAS_TEXT_BYTES),
            ("canvasPixelBytes", limits::CANVAS_PIXEL_BYTES),
            ("shadowMaskBytes", limits::SHADOW_MASK_BYTES),
            ("compositeFrames", limits::COMPOSITE_FRAMES),
            ("leaseFrames", limits::LEASE_FRAMES),
            ("compositeBytes", limits::COMPOSITE_BYTES),
            ("outlineGlyphs", limits::OUTLINE_GLYPHS),
            ("ghosts", limits::GHOSTS),
            ("layoutMotions", limits::LAYOUT_MOTIONS),
            ("dataAttributeBytes", limits::DATA_ATTRIBUTE_BYTES),
            ("blurLayers", limits::BLUR_LAYERS),
            ("topLayer", limits::TOP_LAYER),
            ("dragSnapPoints", limits::DRAG_SNAP_POINTS),
            ("webMessageBytes", limits::WEB_MESSAGE_BYTES),
            ("webMessageQueue", limits::WEB_MESSAGE_QUEUE),
            ("styleNumber", limits::STYLE_NUMBER),
            ("lineHeightMultiplier", limits::LINE_HEIGHT_MULTIPLIER),
            ("timerMs", limits::TIMER_MS),
            ("everyMs", limits::EVERY_MS),
            ("timers", limits::TIMERS),
            ("timerRuns", limits::TIMER_RUNS),
        ];
        let names: Vec<&str> = native.iter().map(|(name, _)| *name).collect();
        for (name, value) in table {
            match native.iter().find(|(native, _)| native == name) {
                Some((_, native)) if Some(*native as u64) == value.as_u64() => {}
                _ => errors.push(format!("limit {name}: schema {value}, native {names:?}")),
            }
        }
        if table.len() != native.len() {
            errors.push(format!("limits: schema {table:?}, native {names:?}"));
        }
    }
    let tag_id = |name: &Value| TAGS.iter().position(|tag| Some(*tag) == name.as_str());
    let field_id = |name: &Value| {
        fields
            .iter()
            .position(|field| field["key"] == *name)
            .unwrap_or(usize::MAX)
    };
    if let Some(table) = schema["admission"].as_object() {
        for (index, name) in TAGS.iter().enumerate() {
            let Some(entry) = table.get(*name) else {
                errors.push(format!("admission {name}: missing in schema"));
                continue;
            };
            let native = TAG_ADMISSION[index];
            let children = format!("{:?}", native.children).to_lowercase();
            let parents: Vec<usize> = match entry.get("parent") {
                Some(Value::Array(list)) => list.iter().filter_map(tag_id).collect(),
                Some(one) => tag_id(one).into_iter().collect(),
                None => Vec::new(),
            };
            let requires: Vec<usize> = entry["requires"]
                .as_array()
                .map(|r| r.iter().map(field_id).collect())
                .unwrap_or_default();
            if entry["children"].as_str() != Some(children.as_str())
                || entry["content"].as_bool().unwrap_or(false) != native.content
                || entry["root"].as_bool().unwrap_or(false) != native.root
                || entry["keyed"].as_bool().unwrap_or(false) != native.keyed
                || parents != native.parents
                || requires != native.requires
            {
                errors.push(format!(
                    "admission {name}: schema {entry}, native {native:?}"
                ));
            }
        }
        if table.len() != TAGS.len() || TAG_ADMISSION.len() != TAGS.len() {
            errors.push("admission: tag count differs".into());
        }
    }
    // Field admission is part of the admission section; table-only schemas omit both.
    let admitted_fields = if schema["admission"].is_object() {
        fields.as_slice()
    } else {
        &[]
    };
    for (index, entry) in admitted_fields.iter().enumerate() {
        let Some(native) = FIELD_ADMISSION.get(index) else {
            errors.push(format!("field admission {index}: missing natively"));
            continue;
        };
        let tags: Option<Vec<usize>> = entry["tags"]
            .as_array()
            .map(|tags| tags.iter().filter_map(tag_id).collect());
        let parents: Vec<usize> = match entry.get("parent") {
            Some(Value::Array(list)) => list.iter().filter_map(tag_id).collect(),
            Some(one) => tag_id(one).into_iter().collect(),
            None => Vec::new(),
        };
        if tags.as_deref() != native.tags || parents != native.parents {
            errors.push(format!(
                "field admission {index}: schema {entry}, native {native:?}"
            ));
        }
    }
    errors
}
#[test]
fn every_truncation_and_unknown_token_is_safe() {
    let valid = json!([0, -1, "", "", "", 1, 2, 12, 2, 0, "", "", "hello", 1, 4, 24]);
    let tokens = valid.as_array().unwrap();
    for n in 0..tokens.len() {
        let _ = decode_strict(&tokens[..n]);
    }
    for index in 0..tokens.len() {
        for replacement in [
            Value::Null,
            json!({}),
            json!([]),
            json!(-999),
            json!("invalid"),
        ] {
            let mut changed = tokens.clone();
            changed[index] = replacement;
            let _ = decode_strict(&changed);
        }
    }
}

#[test]
fn an_em_step_is_held_to_the_style_number_bound() {
    let em = crate::protocol::SCALES
        .iter()
        .position(|(name, ..)| *name == "em")
        .unwrap();
    let text = |step: serde_json::Value| {
        decode_strict(
            json!([tag::TEXT, -1, "", "", "Title", 1, field::WIDTH, step])
                .as_array()
                .unwrap(),
        )
    };
    assert!(text(json!([em, 12, 0])).is_ok());
    for step in [
        json!([em, 1e300, 0]),
        json!([em, 0, -1e300]),
        json!([em, 16385, 0]),
    ] {
        let error = text(step.clone()).unwrap_err();
        assert!(
            error.contains("VIEW_STYLE_VALUE") && error.contains("16384"),
            "{step}: {error}"
        );
    }
}

#[test]
fn ids_past_32_bits_are_refused_rather_than_wrapped() {
    let wrapped = (1u64 << 32) + state::FOCUS as u64;
    assert!(
        state_styles(
            tag::INPUT,
            &json!([wrapped, [field::BACKGROUND, "#ffffff"]])
        )
        .is_err()
    );
    let slot = (1u64 << 32) + 23;
    assert!(
        decode_strict(
            json!([tag::VIEW, -1, "", "", "", 1, field::GAP, [slot, 1, 0]])
                .as_array()
                .unwrap()
        )
        .is_err()
    );
}

#[test]
fn data_attributes_are_held_to_the_page_budget_across_nodes() {
    // Each node's data-* is within its own caps; together they pass the page's bytes.
    let value = "x".repeat(1000);
    let data = json!({ "a": value, "b": value, "c": value, "d": value });
    let per_node = serde_json::to_string(&data).unwrap().len();
    let nodes = limits::DATA_ATTRIBUTE_BYTES / per_node + 1;
    let mut wire = vec![
        json!(tag::VIEW),
        json!(-1),
        json!(""),
        json!(""),
        json!(""),
        json!(0),
    ];
    for _ in 0..nodes {
        wire.extend([
            json!(tag::VIEW),
            json!(0),
            json!(""),
            json!(""),
            json!(""),
            json!(1),
        ]);
        wire.extend([json!(field::DATA_ATTRIBUTES), data.clone()]);
    }
    let error = decode_strict(&wire).unwrap_err();
    assert!(
        error.contains("VIEW_PROP") && error.contains("65536"),
        "{error}"
    );
    wire.truncate(wire.len() - 8);
    assert!(decode_strict(&wire).is_ok());
}

#[test]
fn a_vector_source_past_its_bytes_is_refused() {
    let path = "M0 0L1 1".repeat(limits::VECTOR_SOURCE_BYTES / 8 + 1);
    let source = json!({ "viewBox": [0, 0, 24, 24], "paths": [{ "d": path, "fill": "#000000" }] });
    let error = decode_strict(
        json!([tag::VECTOR, -1, "", "", "", 1, field::VECTOR_SOURCE, source])
            .as_array()
            .unwrap(),
    )
    .unwrap_err();
    assert!(
        error.contains("VIEW_VECTOR") && error.contains("262144"),
        "{error}"
    );
}

#[test]
fn a_transition_decodes_once_per_fields_and_again_after_an_edit() {
    let wire = |ms: f64| json!({"properties":["opacity"],"durationMs":ms,"delayMs":0,"easing":[0.4,0,0.2,1]});
    let mut fields = crate::protocol::Fields::from(vec![(field::TRANSITION, wire(200.0))]);
    let first = fields.transition().unwrap().unwrap();
    let shared = fields.clone();
    fields.set(field::TRANSITION, wire(300.0));
    let edited = fields.transition().unwrap().unwrap();
    assert_ne!(first, edited);
    assert_eq!(shared.transition().unwrap(), Some(first));
    fields.remove(field::TRANSITION);
    assert_eq!(fields.transition().unwrap(), None);
    fields.set(field::TRANSITION, json!({"properties":[]}));
    assert!(fields.transition().unwrap_err().contains("VIEW_TRANSITION"));
}
