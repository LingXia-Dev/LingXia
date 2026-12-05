use crate::protocol::{Fields, decode_wire, field, tag};
use serde_json::{Value, json};

fn wire(values: Value) -> Vec<Value> {
    values.as_array().unwrap().clone()
}

/// A column holding one coloured text, numbered `serial`.
#[rustfmt::skip]
fn text(serial: u64) -> Vec<Value> {
    wire(json!([
        tag::COLUMN, -1, "", "", "", 0,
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
        tag::COLUMN, -1, "", "", "", 0,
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
        tag::COLUMN, -1, "", "", "", 0,
        tag::COLUMN, 0, "box", "", "", 0,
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
            tag::COLUMN, -1, "", "", "", 0,
            -2, 0, 1, 6, count, 0,
            -3, 2, 0, 0, 0, 0
        ]));
        let error = decode_wire(&buffer, Some(&held)).err().expect("stale");
        assert!(error.starts_with("VIEW_BUFFER:"), "{error}");
    }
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
