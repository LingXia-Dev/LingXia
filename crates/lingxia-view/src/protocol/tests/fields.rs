use crate::protocol::{Fields, decode_wire, field, tag};
use serde_json::{Value, json};

fn wire(values: Value) -> Vec<Value> {
    values.as_array().unwrap().clone()
}

/// A column holding one coloured text, numbered `serial`.
#[rustfmt::skip]
fn text(serial: u64) -> Vec<Value> {
    wire(json!([
        tag::VIEW, -1, "", "", "", 0,
        tag::TEXT, 0, "", "", "hi", 1, field::COLOR, "#123456",
        -3, serial, 0, 0, 0, 0
    ]))
}

#[test]
fn reused_subtrees_share_fields_with_the_buffer_they_reference() {
    let (first, held) = decode_wire(&text(1), None).unwrap();
    // The text goes as a reference to its nodes in buffer 1.
    #[rustfmt::skip]
    let buffer = wire(json!([
        tag::VIEW, -1, "", "", "", 0,
        -2, 0, 1, 6, 1, 0,
        -3, 2, 0, 0, 0, 0
    ]));
    let (second, _) = decode_wire(&buffer, Some(&held)).unwrap();
    assert_eq!(second.len(), 2);
    assert_eq!(second[1].parent, Some(0));
    assert!(Fields::ptr_eq(&first[1].fields, &second[1].fields));
    assert!(!Fields::ptr_eq(&first[0].fields, &second[0].fields));
}

#[test]
fn a_reused_subtree_takes_the_identity_of_where_it_now_stands() {
    let (first, held) = decode_wire(&text(1), None).unwrap();
    // The same text, now inside a keyed column.
    #[rustfmt::skip]
    let buffer = wire(json!([
        tag::VIEW, -1, "", "", "", 0,
        tag::VIEW, 0, "box", "", "", 0,
        -2, 6, 1, 6, 1, 0,
        -3, 2, 0, 0, 0, 0
    ]));
    let (second, _) = decode_wire(&buffer, Some(&held)).unwrap();
    let mut built = second.to_vec();
    for record in &mut built {
        record.identity = Default::default();
    }
    let computed = crate::protocol::identities(&built);
    let assigned: Vec<_> = second
        .iter()
        .map(|record| record.identity.clone())
        .collect();
    assert_eq!(assigned, computed);
    assert!(second[2].identity.starts_with(&*second[1].identity));
    assert_ne!(second[2].identity, first[1].identity);
}

#[test]
fn a_reuse_count_past_the_held_buffer_is_stale_not_a_panic() {
    let (_, held) = decode_wire(&text(1), None).unwrap();
    for count in [json!(2), json!(1u64 << 32), json!(u64::MAX)] {
        #[rustfmt::skip]
        let buffer = wire(json!([
            tag::VIEW, -1, "", "", "", 0,
            -2, 0, 1, 6, count, 0,
            -3, 2, 0, 0, 0, 0
        ]));
        let error = decode_wire(&buffer, Some(&held)).err().expect("stale");
        assert!(error.starts_with("VIEW_BUFFER:"), "{error}");
    }
}

/// Buffer 2: the column again, its text as a patch of the text in buffer 1.
fn patched(changed: &[(usize, Value)], removed: &[usize]) -> Vec<Value> {
    let mut buffer = vec![
        json!(tag::VIEW),
        json!(-1),
        json!(""),
        json!(""),
        json!(""),
        json!(0),
    ];
    buffer.extend([json!(-4), json!(0), json!(1), json!(6)]);
    buffer.extend([json!(changed.len()), json!(removed.len())]);
    for (id, value) in changed {
        buffer.extend([json!(id), value.clone()]);
    }
    buffer.extend(removed.iter().map(|id| json!(id)));
    buffer.extend(wire(json!([-3, 2, 0, 0, 0, 0])));
    buffer
}

#[test]
fn an_unchanged_patch_shares_the_records_fields() {
    let (first, held) = decode_wire(&text(1), None).unwrap();
    let (second, _) = decode_wire(&patched(&[], &[]), Some(&held)).unwrap();
    assert_eq!((second[1].tag, &*second[1].text), (tag::TEXT, "hi"));
    assert_eq!(second[1].parent, Some(0));
    assert!(Fields::ptr_eq(&first[1].fields, &second[1].fields));
}

#[test]
fn a_patch_changes_adds_and_removes_fields_of_the_record_it_names() {
    let (_, held) = decode_wire(&text(1), None).unwrap();
    let (second, next) = decode_wire(
        &patched(&[(field::BACKGROUND, json!("#ffffff"))], &[field::COLOR]),
        Some(&held),
    )
    .unwrap();
    assert_eq!(second[1].string(field::BACKGROUND), Some("#ffffff"));
    assert_eq!(second[1].get(field::COLOR), None);
    // The patched record is what the next buffer patches against.
    #[rustfmt::skip]
    let third = wire(json!([
        tag::VIEW, -1, "", "", "", 0,
        -4, 0, 2, 6, 1, 0, field::COLOR, "#00ff00",
        -3, 3, 0, 0, 0, 0
    ]));
    let (third, _) = decode_wire(&third, Some(&next)).unwrap();
    assert_eq!(third[1].string(field::BACKGROUND), Some("#ffffff"));
    assert_eq!(third[1].string(field::COLOR), Some("#00ff00"));
}

#[test]
fn a_patch_checks_its_values_and_leaves_a_refused_one_off() {
    let (_, held) = decode_wire(&text(1), None).unwrap();
    let (second, next) = decode_wire(
        &patched(&[(field::COLOR, json!("plaid"))], &[]),
        Some(&held),
    )
    .unwrap();
    assert_eq!(second[1].get(field::COLOR), None);
    assert_eq!(second[1].refused.len(), 1);
    assert!(second[1].get(field::RING).is_some());
    // The refusal stands while the field does; a patch replacing it clears the ring.
    #[rustfmt::skip]
    let again = wire(json!([
        tag::VIEW, -1, "", "", "", 0,
        -4, 0, 2, 6, 1, 0, field::BACKGROUND, "#ffffff",
        -3, 3, 0, 0, 0, 0
    ]));
    let (again, after) = decode_wire(&again, Some(&next)).unwrap();
    assert_eq!(again[1].refused.len(), 1);
    assert!(again[1].get(field::RING).is_some());
    assert_eq!(again[1].string(field::BACKGROUND), Some("#ffffff"));
    #[rustfmt::skip]
    let fixed = wire(json!([
        tag::VIEW, -1, "", "", "", 0,
        -4, 0, 3, 6, 1, 0, field::COLOR, "#00ff00",
        -3, 4, 0, 0, 0, 0
    ]));
    let (fixed, _) = decode_wire(&fixed, Some(&after)).unwrap();
    assert!(fixed[1].refused.is_empty());
    assert_eq!(fixed[1].get(field::RING), None);
    assert_eq!(fixed[1].string(field::COLOR), Some("#00ff00"));
}

#[test]
fn a_patch_of_a_buffer_or_record_the_host_does_not_hold_is_stale() {
    let (_, held) = decode_wire(&text(1), None).unwrap();
    for (serial, offset) in [(7, 6), (1, 3), (1, 99)] {
        #[rustfmt::skip]
        let buffer = wire(json!([
            tag::VIEW, -1, "", "", "", 0,
            -4, 0, serial, offset, 0, 0,
            -3, 2, 0, 0, 0, 0
        ]));
        let error = decode_wire(&buffer, Some(&held)).err().expect("stale");
        assert!(error.starts_with("VIEW_BUFFER:"), "{error}");
    }
    assert!(decode_wire(&patched(&[], &[]), None).is_err());
    let error = decode_wire(&patched(&[], &[9999]), Some(&held))
        .err()
        .expect("unknown field");
    assert!(error.contains("VIEW_FIELD"), "{error}");
}

#[test]
fn editing_shared_fields_copies_only_the_edited_record() {
    let (decoded, _) = decode_wire(&text(1), None).unwrap();
    let mut edited = decoded.to_vec();
    edited[1].fields.set(field::BACKGROUND, json!("#ffffff"));
    assert_eq!(decoded[1].fields.len(), 1);
    assert_eq!(edited[1].fields.len(), 2);
    assert!(!Fields::ptr_eq(&decoded[1].fields, &edited[1].fields));
    assert!(Fields::ptr_eq(&decoded[0].fields, &edited[0].fields));
    edited[1].fields.set(field::COLOR, json!(null));
    assert_eq!(decoded[1].fields[0].1, json!("#123456"));
}

#[test]
fn fields_print_and_convert_like_the_sorted_vec_they_hold() {
    let fields = Fields::from(vec![
        (field::COLOR, json!("#123456")),
        (field::WIDTH, json!(4)),
    ]);
    let pairs = vec![(field::WIDTH, json!(4)), (field::COLOR, json!("#123456"))];
    assert_eq!(format!("{fields:?}"), format!("{pairs:?}"));
    assert_eq!(*fields, pairs);
    let shared = fields.clone();
    assert_eq!(shared.into_vec(), pairs);
    assert_eq!(fields.into_iter().collect::<Vec<_>>(), pairs);
}
