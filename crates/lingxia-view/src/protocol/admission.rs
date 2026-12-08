//! Which records may nest, carry inline text, or carry a field on a tag; the
//! tables are generated from the contract schema.
use super::{Children, FIELD_ADMISSION, FIELDS, Record, TAG_ADMISSION, TAGS, field, tag};
use serde_json::Value;

/// A child of `parent` with `child` tag may be appended.
pub(super) fn child(records: &[Record], parent: usize, child: usize) -> Result<(), String> {
    let owner = TAG_ADMISSION[records[parent].tag];
    match owner.children {
        Children::None | Children::Text => return Err("VIEW_CHILD: leaf node".into()),
        Children::Content if !records[parent].text.is_empty() => {
            return Err("VIEW_BUTTON: a control with children carries no inline text".into());
        }
        Children::Runs if !records[parent].text.is_empty() => {
            return Err("VIEW_TEXT: a text with runs carries no inline text".into());
        }
        Children::Runs if !TAG_ADMISSION[child].parents.contains(&records[parent].tag) => {
            return Err(format!(
                "VIEW_TEXT: <{}> accepts only text runs",
                TAGS[records[parent].tag]
            ));
        }
        _ => {}
    }
    // A pressable container may hold controls (they take presses inside their own bounds),
    // but not a scroll or list: a drag in it would both scroll and press.
    if matches!(child, tag::SCROLL | tag::LIST) {
        let mut ancestor = Some(parent);
        while let Some(owner) = ancestor {
            if TAG_ADMISSION[records[owner].tag].children == Children::Content {
                return Err(
                    "VIEW_BUTTON: a scroll or list cannot sit inside a pressable control".into(),
                );
            }
            ancestor = records[owner].parent;
        }
    }
    Ok(())
}

/// A link button (`<button to>`) never sits inside another: one press would follow two links.
pub(super) fn link(
    records: &[Record],
    parent: Option<usize>,
    tag: usize,
    fields: &[(usize, Value)],
) -> Result<(), String> {
    let linked = fields
        .iter()
        .any(|(id, value)| *id == field::LINK && value.as_f64() == Some(1.0));
    if tag != tag::BUTTON || !linked {
        return Ok(());
    }
    let mut ancestor = parent;
    while let Some(owner) = ancestor {
        if records[owner].tag == tag::BUTTON && records[owner].number(field::LINK) == Some(1.0) {
            return Err("VIEW_LINK: a link button cannot sit inside another".into());
        }
        ancestor = records[owner].parent;
    }
    Ok(())
}

pub(super) fn text(tag: usize, text: &str) -> Result<(), String> {
    if !text.is_empty()
        && !matches!(
            TAG_ADMISSION[tag].children,
            Children::Text | Children::Content | Children::Runs
        )
    {
        return Err("VIEW_TEXT: container".into());
    }
    Ok(())
}

/// Field `id` applies to a record of `tag` under a parent of `parent` tag.
pub(super) fn field(tag: usize, parent: Option<usize>, id: usize) -> Result<(), String> {
    if FIELDS[id].1 == "reserved" {
        return Err(format!("VIEW_FIELD: {} is not accepted", FIELDS[id].0));
    }
    let admission = FIELD_ADMISSION[id];
    if admission.tags.is_some_and(|tags| !tags.contains(&tag))
        || (!admission.parents.is_empty()
            && !parent.is_some_and(|p| admission.parents.contains(&p)))
    {
        return Err(format!(
            "VIEW_FIELD: {} is not accepted on <{}>",
            FIELDS[id].0, TAGS[tag]
        ));
    }
    Ok(())
}

fn has(fields: &[(usize, Value)], id: usize) -> bool {
    fields.iter().any(|(field, _)| *field == id)
}

/// Field combinations and placement a complete record must satisfy.
pub(super) fn record(
    tag: usize,
    parent: Option<usize>,
    key: &str,
    fields: &[(usize, Value)],
) -> Result<(), String> {
    for (absolute, percent) in super::DIMENSIONS {
        if has(fields, absolute) && has(fields, percent) {
            return Err("VIEW_STYLE: conflicting absolute and percentage dimensions".into());
        }
    }
    if has(fields, field::HEIGHT_AUTO)
        && (has(fields, field::HEIGHT) || has(fields, field::HEIGHT_PERCENT))
    {
        return Err("VIEW_STYLE: conflicting automatic height".into());
    }
    let role = fields
        .iter()
        .find(|(id, _)| *id == field::ROLE)
        .and_then(|(_, value)| value.as_str());
    if has(fields, field::HEADING_LEVEL) && role != Some("heading") {
        return Err("VIEW_PROP: headingLevel requires role heading".into());
    }
    if has(fields, field::ARIA_LEVEL) && !matches!(role, Some("treeitem" | "row")) {
        return Err("VIEW_PROP: aria-level requires role treeitem or row".into());
    }
    if has(fields, field::ARIA_SORT) && !matches!(role, Some("columnheader" | "rowheader")) {
        return Err("VIEW_PROP: aria-sort requires role columnheader or rowheader".into());
    }
    let admission = TAG_ADMISSION[tag];
    if admission.root && parent.is_some() {
        return Err(format!("VIEW_CHILD: <{}> must be the root", TAGS[tag]));
    }
    if !admission.parents.is_empty() && !parent.is_some_and(|p| admission.parents.contains(&p)) {
        return Err(format!(
            "VIEW_CHILD: <{}> requires a <{}> parent",
            TAGS[tag], TAGS[admission.parents[0]]
        ));
    }
    if admission.keyed && key.is_empty() {
        return Err(format!("VIEW_KEY: <{}> requires a key", TAGS[tag]));
    }
    if let Some(missing) = admission.requires.iter().find(|id| !has(fields, **id)) {
        return Err(format!(
            "VIEW_FIELD: <{}> requires {}",
            TAGS[tag], FIELDS[*missing].0
        ));
    }
    if parent.is_some_and(|p| TAG_ADMISSION[p].children == Children::Rows)
        && !has(fields, field::LIST_ROW_INDEX)
    {
        return Err("VIEW_LIST: expected row wrapper".into());
    }
    Ok(())
}
