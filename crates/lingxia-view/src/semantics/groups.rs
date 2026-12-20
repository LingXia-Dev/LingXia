//! Composed controls: descendants of a button, checkbox or switch form one semantic node, except the
//! controls nested in it, which stay their own, and the top-layer boxes written in it, which sit
//! outside it.
use crate::protocol::{Record, tag};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hash;

pub(crate) struct ControlGroups {
    /// The composed control that owns each record, if any.
    pub(crate) owners: Vec<Option<usize>>,
    /// A digest of each owner's content; gestures cannot survive a changed label.
    pub(crate) content: HashMap<usize, DefaultHasher>,
    /// What its descendants say, in order ([`said`]): the name of an unlabeled control.
    pub(crate) names: HashMap<usize, String>,
}

/// Tags that take input of their own.
pub(crate) fn interactive(tag: usize) -> bool {
    matches!(
        tag,
        tag::BUTTON
            | tag::LINK
            | tag::CHECKBOX
            | tag::SWITCH
            | tag::INPUT
            | tag::TEXTAREA
            | tag::SELECT
            | tag::SLIDER
    )
}

/// What a node says inside another's name or description: its label (or image alternative) in
/// place of its whole subtree, else its own text, which holds its runs; `None` when its children
/// speak for it. Hidden and top-layer subtrees are the caller's to leave out.
pub(crate) fn said<'a>(label: Option<&'a str>, text: &'a str) -> Option<&'a str> {
    [label.unwrap_or(""), text]
        .into_iter()
        .map(str::trim)
        .find(|part| !part.is_empty())
}

/// Whether `record` starts a subtree never read into another node's name or description:
/// `aria-hidden` on it, not displayed, or inert. Not displayed is layout's own test, so a
/// name and a description (which also reads layout's `hidden`) leave out the same nodes. A
/// leaving node is unspoken too, set where it is retained.
pub(crate) fn unspoken(record: &Record) -> bool {
    use crate::protocol::field;
    record.number(field::ARIA_HIDDEN) == Some(1.0)
        || crate::layout::style::undisplayed(record)
        || record.number(field::INERT) == Some(1.0)
}

pub(crate) fn control_groups(records: &[Record]) -> Result<ControlGroups, String> {
    let mut button_owners: Vec<Option<usize>> = Vec::with_capacity(records.len());
    let mut button_hashes: HashMap<usize, DefaultHasher> = HashMap::new();
    let mut names: HashMap<usize, String> = HashMap::new();
    // Unspoken, by itself or by an ancestor: what names nothing.
    let mut hidden: Vec<bool> = Vec::with_capacity(records.len());
    // An owned node that said its part, or sits under one: its label or text speaks for the subtree.
    let mut spoken_for: Vec<bool> = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        hidden.push(unspoken(record) || record.parent.is_some_and(|parent| hidden[parent]));
        // A control nested in a composed one is its own target and semantic node, and a
        // top-layer box written in one (a hint) sits outside it: the outer control's name,
        // content digest and press leave both out.
        let owner = record
            .parent
            .and_then(|parent| {
                if matches!(
                    records[parent].tag,
                    tag::BUTTON | tag::CHECKBOX | tag::SWITCH
                ) {
                    Some(parent)
                } else {
                    button_owners[parent]
                }
            })
            .filter(|_| {
                !interactive(record.tag)
                    && record.number(crate::protocol::field::TOP_LAYER).is_none()
            });
        button_owners.push(owner);
        let covered = owner.is_some() && record.parent.is_some_and(|parent| spoken_for[parent]);
        let part = (owner.is_some() && !covered)
            .then(|| {
                let label = record
                    .string(crate::protocol::field::ARIA_LABEL)
                    .or_else(|| record.string(crate::protocol::field::IMAGE_ALT));
                said(label, &record.text)
            })
            .flatten();
        spoken_for.push(covered || part.is_some());
        if let Some(owner) = owner {
            if let Some(part) = part.filter(|_| !hidden[index]) {
                let name = names.entry(owner).or_default();
                if !name.is_empty() {
                    name.push(' ');
                }
                name.push_str(part);
            }
            // A gesture cannot survive a changed child label or image merely
            // because the outer button's identity and bounds stayed the same.
            let hash = button_hashes.entry(owner).or_default();
            record.tag.hash(hash);
            record.key.hash(hash);
            record.text.hash(hash);
            record.parent.hash(hash);
            serde_json::to_string(&*record.fields)
                .map_err(|error| error.to_string())?
                .hash(hash);
        }
    }
    Ok(ControlGroups {
        owners: button_owners,
        content: button_hashes,
        names,
    })
}
