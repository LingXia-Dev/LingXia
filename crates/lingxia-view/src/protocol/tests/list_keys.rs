use crate::protocol::*;
use serde_json::json;

fn list(source: Value, count: usize) -> Vec<Value> {
    json!([
        6,
        -1,
        "",
        "",
        "",
        5,
        11,
        "root",
        12,
        count,
        13,
        0,
        14,
        0,
        field::LIST_ITEM_KEYS,
        source
    ])
    .as_array()
    .unwrap()
    .clone()
}

#[test]
fn item_keys_validate_complete_roster_and_realized_row_identity() {
    assert_eq!(FIELDS[field::LIST_ITEM_KEYS], ("itemKeys", "list-keys"));
    let mut buffer = list(json!(["alpha", "图🙂"]), 2);
    buffer.extend(
        json!([0, 0, "key:\"图🙂\"", "", "", 1, 15, 1])
            .as_array()
            .unwrap()
            .clone(),
    );
    let records = decode_strict(&buffer).unwrap();
    assert_eq!(records[1].number(field::LIST_ROW_INDEX), Some(1.0));
    buffer[18] = json!("key:\"wrong\"");
    assert!(
        decode_strict(&buffer)
            .err()
            .unwrap()
            .contains("does not match")
    );
    for (source, count) in [
        (json!(null), 0),
        (json!("[]"), 0),
        (json!([1]), 1),
        (json!(["a", "a"]), 2),
        (json!(["a"]), 2),
        (json!(["图".repeat(100)]), 1),
    ] {
        assert!(decode_strict(&list(source, count)).is_err());
    }
    assert!(
        decode_strict(
            json!([0, -1, "", "", "", 1, field::LIST_ITEM_KEYS, []])
                .as_array()
                .unwrap()
        )
        .is_err()
    );
}

#[test]
fn item_keys_sent_as_a_change_keep_the_rest_of_the_earlier_roster() {
    let serial = |mut buffer: Vec<Value>, serial: u64| {
        buffer.extend(
            json!([-3, serial, "", "", "", 0])
                .as_array()
                .unwrap()
                .clone(),
        );
        buffer
    };
    let keys = |records: &[Record]| records[0].get(field::LIST_ITEM_KEYS).cloned().unwrap();
    let (first, held) =
        decode_wire(&serial(list(json!(["a", "b", "c", "d"]), 4), 1), None).unwrap();
    assert_eq!(keys(&first), json!(["a", "b", "c", "d"]));
    // "b" becomes "x" and "y": the first key and the last two stay.
    let (second, held) =
        decode_wire(&serial(list(json!([1, 2, "x", "y"]), 5), 2), Some(&held)).unwrap();
    assert_eq!(keys(&second), json!(["a", "x", "y", "c", "d"]));
    // Unchanged, only the counts travel.
    let (third, held) = decode_wire(&serial(list(json!([5, 0]), 5), 3), Some(&held)).unwrap();
    assert_eq!(keys(&third), keys(&second));
    for change in [json!([4, 2]), json!([1, "a"]), json!([0, 0, "a", "a"])] {
        assert!(
            decode_wire(&serial(list(change.clone(), 5), 4), Some(&held)).is_err(),
            "{change}"
        );
    }
    // A host that kept no earlier buffer has nothing to change.
    assert!(decode_wire(&serial(list(json!([5, 0]), 5), 4), None).is_err());
}

#[test]
fn item_key_page_budget_includes_all_lists_not_only_visible_rows() {
    let keys: Vec<String> = (0..1200).map(|i| format!("{i:0200}")).collect();
    let source = json!(keys);
    assert!(decode_strict(&list(source.clone(), keys.len())).is_ok());
    let mut buffer = json!([0, -1, "", "", "", 0]).as_array().unwrap().clone();
    for id in ["one", "two"] {
        buffer.extend(
            json!([
                6,
                0,
                id,
                "",
                "",
                5,
                11,
                id,
                12,
                keys.len(),
                13,
                0,
                14,
                0,
                field::LIST_ITEM_KEYS,
                source
            ])
            .as_array()
            .unwrap()
            .clone(),
        );
    }
    assert!(
        decode_strict(&buffer)
            .err()
            .unwrap()
            .contains("page budget")
    );
}
