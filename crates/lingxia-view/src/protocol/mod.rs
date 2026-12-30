use serde_json::Value;
use std::sync::Arc;

mod admission;
mod decode;
pub(crate) mod scales;
mod values;

#[rustfmt::skip]
mod generated;
pub use generated::{
    BORDER_EDGES, CONTENTS_REFUSED, Children, DIMENSIONS, ENVIRONMENT_KEYS, FIELD_ADMISSION,
    FIELDS, FOCUS_PAINT_FIELDS, FieldAdmission, HAPTIC_KINDS, MAX_FRAME_SAFE_INTEGER,
    PADDING_EDGES, PART_FIELDS, PARTS, RADIUS_CORNERS, SCALE_STEP_FIELDS, SCALED_FIELDS, SCALES,
    STATE_ADMISSION, STATES, TAG_ADMISSION, TAGS, TagAdmission, VIEW_ABI, VIEW_CONTRACT,
    check_environment, env, field, limits, options, state, tag,
};

pub use decode::{Wire, decode_strict, decode_wire};
pub(crate) use decode::{decode_wire_owned, shortened};
pub use values::color;
pub(crate) use values::{flex_basis, image_position, length_or_percent, part_style};

/// Strings and fields are shared, so a record a later frame reuses is carried over, not copied.
#[derive(Clone, Debug)]
pub struct Record {
    pub tag: usize,
    pub parent: Option<usize>,
    pub key: Arc<str>,
    pub test_id: Arc<str>,
    pub text: Arc<str>,
    pub fields: Fields,
    /// The placed refusals of fields left off this node, for the host to log.
    pub refused: Vec<String>,
    /// Its path from the root, which decoding assigns; empty on a hand-built record.
    pub identity: crate::scene::node::Identity,
}

/// A record's fields, kept strictly sorted by field id and shared by every frame that reuses
/// the record until one edits them; with resolved theme steps and pre-decoded state-style deltas.
#[derive(Clone, Default, PartialEq)]
pub struct Fields {
    entries: Arc<Vec<(usize, Value)>>,
    // Layout asks for many absent styles. A clear bit rules one out without visiting the
    // shared entries. IDs 64 apart share a bit, so a set bit still needs the exact lookup.
    field_mask: u64,
    steps: Option<Arc<[(usize, scales::Step)]>>,
    states: Option<Arc<[values::StateStyle]>>,
    state_mask: u32,
    decoded: Decoded,
}

/// A record's entries, theme steps and state styles, owned.
pub(crate) type DecodedParts = (
    Vec<(usize, Value)>,
    Vec<(usize, scales::Step)>,
    Vec<values::StateStyle>,
);

type Transition = Result<Option<crate::animation::transition::TransitionDef>, String>;

/// Field values decoded once, shared by every frame that reuses these fields; any edit to the
/// fields starts anew. Never part of equality.
#[derive(Clone, Default)]
struct Decoded(Arc<DecodedValues>);

#[derive(Default)]
struct DecodedValues {
    transition: std::sync::OnceLock<Transition>,
    /// The `animation` definition checked: its encoded length and any decode error.
    animation: std::sync::OnceLock<Result<(usize, Option<String>), String>>,
    /// The `vectorSource` parsed, before a palette resolves its gradient roles.
    vector: std::sync::OnceLock<Result<Arc<crate::scene::vector::Vector>, String>>,
}

impl PartialEq for Decoded {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

fn field_bit(id: usize) -> u64 {
    1 << (id & 63)
}

fn field_mask(fields: &[(usize, Value)]) -> u64 {
    fields.iter().fold(0, |mask, (id, _)| mask | field_bit(*id))
}

impl Fields {
    pub(crate) fn with_decoded(
        mut fields: Vec<(usize, Value)>,
        steps: Vec<(usize, scales::Step)>,
        mut states: Vec<(usize, Vec<(usize, Value)>)>,
    ) -> Self {
        fields.sort_unstable_by_key(|(id, _)| *id);
        states.sort_unstable_by_key(|(id, _)| *id);
        let mut mask = 0u32;
        for (id, _) in &states {
            if *id < 32 {
                mask |= 1u32 << *id;
            }
        }
        Self {
            field_mask: field_mask(&fields),
            entries: Arc::new(fields),
            steps: (!steps.is_empty()).then(|| steps.into()),
            states: (!states.is_empty()).then(|| states.into()),
            state_mask: mask,
            decoded: Decoded::default(),
        }
    }

    /// The theme steps resolved into these fields, by field id.
    pub(crate) fn steps(&self) -> &[(usize, scales::Step)] {
        self.steps.as_deref().unwrap_or_default()
    }

    /// Same allocation: the fields were carried over, not decoded again.
    pub fn ptr_eq(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.entries, &b.entries)
            && match (&a.states, &b.states) {
                (Some(x), Some(y)) => Arc::ptr_eq(x, y),
                (None, None) => true,
                _ => false,
            }
    }

    /// Copies of the entries, theme steps and state styles, to decode a change against.
    pub(crate) fn decoded_parts(&self) -> DecodedParts {
        (
            self.entries.to_vec(),
            self.steps().to_vec(),
            self.states
                .as_deref()
                .map(<[_]>::to_vec)
                .unwrap_or_default(),
        )
    }

    pub fn into_vec(self) -> Vec<(usize, Value)> {
        Arc::try_unwrap(self.entries).unwrap_or_else(|shared| (*shared).clone())
    }

    #[inline]
    pub fn get(&self, id: usize) -> Option<&Value> {
        if self.field_mask & field_bit(id) == 0 {
            return None;
        }
        self.entries
            .binary_search_by_key(&id, |(field_id, _)| *field_id)
            .ok()
            .map(|idx| &self.entries[idx].1)
    }

    #[inline]
    pub fn has(&self, id: usize) -> bool {
        self.get(id).is_some()
    }

    /// The decoded `transition` field, if any.
    pub(crate) fn transition(&self) -> Transition {
        self.decoded
            .0
            .transition
            .get_or_init(|| {
                self.get(field::TRANSITION)
                    .map(crate::animation::transition::TransitionDef::decode)
                    .transpose()
            })
            .clone()
    }

    /// Take `from`'s decoded `transition` when these fields hold the same one: a class flip
    /// patches every node of a list, and its transitions would all decode again.
    pub(crate) fn keep_transition(&self, from: &Self) {
        if let Some(decoded) = from.decoded.0.transition.get()
            && self.get(field::TRANSITION) == from.get(field::TRANSITION)
        {
            let _ = self.decoded.0.transition.set(decoded.clone());
        }
    }

    /// The `animation` field checked, as [`crate::animation::checked_bytes`] does.
    pub(crate) fn animation_bytes(&self) -> Option<Result<(usize, Option<String>), String>> {
        let value = self.get(field::ANIMATION)?;
        Some(
            self.decoded
                .0
                .animation
                .get_or_init(|| crate::animation::checked_bytes(value))
                .clone(),
        )
    }

    /// The `vectorSource` field parsed once: decoding checks it, building paints it.
    pub(crate) fn vector(&self) -> Result<Arc<crate::scene::vector::Vector>, String> {
        self.decoded
            .0
            .vector
            .get_or_init(|| {
                let source = self
                    .get(field::VECTOR_SOURCE)
                    .ok_or("VIEW_VECTOR: missing source")?;
                crate::scene::vector::Vector::parse_cached(source)
            })
            .clone()
    }

    fn entries_mut(&mut self) -> &mut Vec<(usize, Value)> {
        self.decoded = Decoded::default();
        Arc::make_mut(&mut self.entries)
    }

    /// Insert or replace `id` while keeping `entries` sorted.
    pub fn set(&mut self, id: usize, value: Value) {
        self.field_mask |= field_bit(id);
        let entries = self.entries_mut();
        match entries.binary_search_by_key(&id, |(field_id, _)| *field_id) {
            Ok(idx) => entries[idx].1 = value,
            Err(idx) => entries.insert(idx, (id, value)),
        }
    }

    /// Merge a sorted slice of `(field_id, Value)` overrides in one CoW step.
    pub fn merge(&mut self, delta: &[(usize, Value)]) {
        if delta.is_empty() {
            return;
        }
        self.field_mask |= field_mask(delta);
        let entries = self.entries_mut();
        for (id, value) in delta {
            match entries.binary_search_by_key(id, |(field_id, _)| *field_id) {
                Ok(idx) => entries[idx].1 = value.clone(),
                Err(idx) => entries.insert(idx, (*id, value.clone())),
            }
        }
    }

    pub fn remove(&mut self, id: usize) -> Option<Value> {
        let idx = self
            .entries
            .binary_search_by_key(&id, |(field_id, _)| *field_id)
            .ok()?;
        let removed = self.entries_mut().remove(idx);
        self.field_mask = field_mask(&self.entries);
        Some(removed.1)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(usize) -> bool) {
        if self.entries.iter().all(|(id, _)| keep(*id)) {
            return;
        }
        // Vec::retain may remove entries before the predicate panics. Keep equality with a
        // freshly built set of the remaining fields even when the caller catches that panic.
        struct Reindex<'a>(&'a mut Fields);
        impl Drop for Reindex<'_> {
            fn drop(&mut self) {
                self.0.field_mask = field_mask(&self.0.entries);
            }
        }
        let guard = Reindex(self);
        guard.0.entries_mut().retain(|(id, _)| keep(*id));
    }

    pub fn has_state(&self, state_id: usize) -> bool {
        state_id < 32 && (self.state_mask & (1u32 << state_id)) != 0
    }

    pub fn has_any_state(&self, mask: u32) -> bool {
        (self.state_mask & mask) != 0
    }

    pub fn state_style(&self, state_id: usize) -> Option<&[(usize, Value)]> {
        if !self.has_state(state_id) {
            return None;
        }
        let states = self.states.as_deref()?;
        states
            .binary_search_by_key(&state_id, |(id, _)| *id)
            .ok()
            .map(|idx| states[idx].1.as_slice())
    }

    /// Replace field `id` of state style `state`, which holds it.
    pub(crate) fn set_state(&mut self, state: usize, id: usize, value: Value) {
        let Some(states) = &mut self.states else {
            return;
        };
        let mut owned = states.to_vec();
        if let Some((_, fields)) = owned.iter_mut().find(|(at, _)| *at == state)
            && let Some(entry) = fields.iter_mut().find(|(at, _)| *at == id)
        {
            entry.1 = value;
            *states = owned.into();
        }
    }

    pub fn state_styles(&self) -> &[(usize, Vec<(usize, Value)>)] {
        self.states.as_deref().unwrap_or_default()
    }

    pub fn apply_state(&mut self, state_id: usize) -> bool {
        if !self.has_state(state_id) {
            return false;
        }
        let Some(states) = self.states.clone() else {
            return false;
        };
        let Ok(idx) = states.binary_search_by_key(&state_id, |(id, _)| *id) else {
            return false;
        };
        self.merge(&states[idx].1);
        true
    }
}

impl std::ops::Deref for Fields {
    type Target = [(usize, Value)];
    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}

impl From<Vec<(usize, Value)>> for Fields {
    fn from(mut fields: Vec<(usize, Value)>) -> Self {
        fields.sort_unstable_by_key(|(id, _)| *id);
        Self {
            field_mask: field_mask(&fields),
            entries: Arc::new(fields),
            steps: None,
            states: None,
            state_mask: 0,
            decoded: Decoded::default(),
        }
    }
}

impl std::fmt::Debug for Fields {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.entries.fmt(f)
    }
}

impl<'a> IntoIterator for &'a Fields {
    type Item = &'a (usize, Value);
    type IntoIter = std::slice::Iter<'a, (usize, Value)>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter()
    }
}

impl IntoIterator for Fields {
    type Item = (usize, Value);
    type IntoIter = std::vec::IntoIter<(usize, Value)>;
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl Record {
    pub fn get(&self, field: usize) -> Option<&Value> {
        self.fields.get(field)
    }
    pub fn has(&self, field: usize) -> bool {
        self.fields.has(field)
    }
    pub fn number(&self, field: usize) -> Option<f32> {
        self.get(field)?.as_f64().map(|v| v as f32)
    }
    pub fn f64(&self, field: usize) -> Option<f64> {
        self.get(field)?.as_f64()
    }
    pub fn u64(&self, field: usize) -> Option<u64> {
        self.get(field)?.as_u64()
    }
    pub fn i64(&self, field: usize) -> Option<i64> {
        self.get(field)?.as_i64()
    }
    pub fn handle(&self, field: usize) -> Option<u64> {
        self.u64(field).filter(|h| *h != 0)
    }
    pub fn string(&self, field: usize) -> Option<&str> {
        self.get(field)?.as_str()
    }
    pub fn has_state(&self, state_id: usize) -> bool {
        self.fields.has_state(state_id)
    }
    pub fn has_any_state(&self, mask: u32) -> bool {
        self.fields.has_any_state(mask)
    }
    pub fn state_style(&self, state_id: usize) -> Option<&[(usize, Value)]> {
        self.fields.state_style(state_id)
    }
}

/// Whether `record` carries the anchor `name`: an element that anchors several popovers
/// carries every name, a line each.
pub(crate) fn anchors(record: &Record, name: &str) -> bool {
    record
        .string(field::ANCHOR_NAME)
        .is_some_and(|names| names.split('\n').any(|own| own == name))
}

/// Each record's identity: the assigned ones, or computed for a hand-built list.
pub(crate) fn identities(records: &[Record]) -> Vec<crate::scene::node::Identity> {
    if records.iter().all(|record| !record.identity.is_empty()) {
        return records
            .iter()
            .map(|record| record.identity.clone())
            .collect();
    }
    paths(records)
}

/// Gives every record its identity, once per decoded frame.
pub(crate) fn assign_identities(records: &mut [Record]) {
    let identities = paths(records);
    for (record, identity) in records.iter_mut().zip(identities) {
        record.identity = identity;
    }
}

fn paths(records: &[Record]) -> Vec<crate::scene::node::Identity> {
    let mut identities: Vec<crate::scene::node::Identity> = Vec::with_capacity(records.len());
    let mut children = vec![0; records.len()];
    for record in records {
        let ordinal = record
            .parent
            .map(|p| {
                let n = children[p];
                children[p] += 1;
                n
            })
            .unwrap_or(0);
        let segment = if let Some(slot) = record
            .string(field::CHILD_SLOT)
            .filter(|_| record.key.is_empty())
        {
            // The authored position, holes included: a sibling appearing before it changes nothing.
            format!("i:{slot}")
        } else if record.key.is_empty() {
            format!("i:{ordinal}")
        } else {
            format!("k:{}:{}", record.key.len(), record.key)
        };
        identities.push(
            format!(
                "{}/{segment}:{}",
                record.parent.map(|p| &*identities[p]).unwrap_or(""),
                record.tag
            )
            .into(),
        );
    }
    identities
}

#[cfg(test)]
pub(crate) mod tests;
