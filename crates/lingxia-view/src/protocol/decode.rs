//! The record walk: header, parent links, fields and page-wide budgets.
use super::scales::{self, Scales};
use super::{
    CONTENTS_REFUSED, FIELDS, Record, SCALE_STEP_FIELDS, TAGS, admission, field, limits, tag,
    values,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Page-wide state the walk accumulates across records.
#[derive(Default)]
struct Page {
    animation_bytes: usize,
    data_bytes: usize,
    item_key_bytes: usize,
    item_keys: HashMap<usize, Vec<String>>,
    lists: HashSet<String>,
}

/// A decoded buffer the next one may reference: its serial, records, and for each wire offset of
/// a node header the record it became, with each record's depth.
/// Also the scales its steps were resolved against.
pub struct Wire {
    serial: u64,
    records: std::sync::Arc<[Record]>,
    offsets: HashMap<i64, usize>,
    depths: Vec<usize>,
    scales: std::sync::Arc<Scales>,
}

impl Default for Wire {
    fn default() -> Self {
        Self {
            serial: 0,
            records: Default::default(),
            offsets: Default::default(),
            depths: Default::default(),
            scales: Scales::builtin(),
        }
    }
}

impl Wire {
    /// The buffer's serial; 0 when nothing may reference it.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Resolve later buffers, and the records they may reuse, against `scales`.
    pub(crate) fn set_scales(&mut self, scales: std::sync::Arc<Scales>) -> Result<(), String> {
        if *self.scales == *scales {
            return Ok(());
        }
        if let Some(records) = scales::rescale(&self.records, &scales)? {
            self.records = records;
        }
        self.scales = scales;
        Ok(())
    }
}

/// A buffer's trailing serial header, and a header standing for nodes of the previous buffer.
const WIRE_SERIAL: i64 = -3;
/// Input a `display: contents` view, which has no box of its own, cannot take.
const CONTENTS_INPUT: &[usize] = &[
    field::ON_CLICK,
    field::ON_POINTER,
    field::ON_POINTER_ENTER,
    field::ON_POINTER_LEAVE,
    field::ON_DROP,
    field::ON_DROP_OVER,
    field::ON_CONTEXT_MENU,
    field::ON_WHEEL,
    field::ON_PINCH,
    field::DRAG,
    field::ON_FOCUS,
    field::ON_BLUR,
    field::ON_KEY_DOWN,
    field::TAB_INDEX,
    field::STATE_STYLES,
    field::ON_LAYOUT,
    field::ANCHOR_NAME,
    field::INTEREST_FOR,
];
const WIRE_REUSE: i64 = -2;

/// Strict: a refused field fails the whole buffer, with its placed message.
pub fn decode_strict(buffer: &[Value]) -> Result<Vec<Record>, String> {
    walk(&mut buffer.to_vec(), None, &Scales::builtin(), true).map(|(records, _)| records)
}

/// Decodes `buffer`, whose reused subtrees may stand as references into `previous`; also
/// returns what the next buffer may reference. A field whose value is refused is left off its
/// node, which keeps the message in `Record::refused`; a broken buffer still fails whole.
pub fn decode_wire(
    buffer: &[Value],
    previous: Option<&Wire>,
) -> Result<(std::sync::Arc<[Record]>, Wire), String> {
    decode_wire_owned(&mut buffer.to_vec(), previous)
}

/// [`decode_wire`] moving strings and values out of `buffer`, which it leaves spent.
pub(crate) fn decode_wire_owned(
    buffer: &mut [Value],
    previous: Option<&Wire>,
) -> Result<(std::sync::Arc<[Record]>, Wire), String> {
    let scales = previous.map_or_else(Scales::builtin, |wire| wire.scales.clone());
    let (records, mut wire) = walk(buffer, previous, &scales, false)?;
    wire.scales = scales;
    let records: std::sync::Arc<[Record]> = records.into();
    if wire.serial != 0 {
        wire.records = records.clone();
    }
    Ok((records, wire))
}

/// The records of `buffer`, and its wire without the records.
fn walk(
    buffer: &mut [Value],
    previous: Option<&Wire>,
    scales: &Scales,
    strict: bool,
) -> Result<(Vec<Record>, Wire), String> {
    let mut page = Page::default();
    let mut serial = 0;
    let mut records: Vec<Record> = Vec::new();
    let mut offsets: HashMap<i64, usize> = HashMap::new();
    let mut keys = HashSet::new();
    let mut cursor = 0;
    let mut depths = Vec::new();
    let mut rosters = None;
    if buffer.len() > limits::WIRE_VALUES {
        return Err(format!(
            "VIEW_LIMIT: the frame holds {} wire values; the limit is {}",
            buffer.len(),
            limits::WIRE_VALUES
        ));
    }
    while cursor < buffer.len() {
        if records.len() >= limits::NODES {
            return Err(format!(
                "VIEW_LIMIT: the frame holds more than {} nodes",
                limits::NODES
            ));
        }
        let start = cursor;
        let header = buffer
            .get_mut(cursor..cursor + 6)
            .ok_or("VIEW_BUFFER: truncated header")?;
        match header[0].as_i64() {
            Some(WIRE_SERIAL) => {
                serial = header[1].as_u64().ok_or("VIEW_BUFFER: invalid serial")?;
                cursor += 6;
                continue;
            }
            Some(WIRE_REUSE) => {
                reuse(
                    &*header,
                    start,
                    previous,
                    &mut page,
                    &mut records,
                    &mut offsets,
                    &mut keys,
                    &mut depths,
                )?;
                cursor += 6;
                continue;
            }
            _ => {}
        }
        let tag = header[0]
            .as_u64()
            .filter(|v| *v < TAGS.len() as u64 && !TAGS[*v as usize].starts_with("reserved-"))
            .ok_or("VIEW_TAG: unknown tag id")? as usize;
        let parent_offset = header[1]
            .as_i64()
            .ok_or("VIEW_PARENT: expected a parent offset")?;
        let parent = if records.is_empty() && parent_offset == -1 {
            None
        } else {
            let index = *offsets
                .get(&parent_offset)
                .ok_or("VIEW_PARENT: must precede child")?;
            admission::child(&records, index, tag)?;
            Some(index)
        };
        let parent_tag = parent.map(|p| records[p].tag);
        let key: Arc<str> = take_string(&mut header[2])
            .map(shared)
            .ok_or("VIEW_KEY: expected a string key")?;
        let depth = parent.map(|p| depths[p] + 1).unwrap_or(0);
        if depth > limits::DEPTH {
            return Err(format!(
                "VIEW_LIMIT: the tree is deeper than {}",
                limits::DEPTH
            ));
        }
        depths.push(depth);
        if !key.is_empty() && !keys.insert((parent, key.clone())) {
            return Err(format!(
                "VIEW_KEY: duplicate sibling key {key:?} under <{}>",
                TAGS[tag]
            ));
        }
        let test_id: Arc<str> = take_string(&mut header[3])
            .map(shared)
            .ok_or("VIEW_TEST_ID: expected a string test id")?;
        let text: Arc<str> = take_string(&mut header[4])
            .map(shared)
            .ok_or("VIEW_TEXT: expected string text")?;
        for (name, length, limit) in [
            ("text", text.len(), limits::TEXT_BYTES),
            ("data-testid", test_id.len(), limits::IDENTIFIER_BYTES),
            ("key", key.len(), limits::IDENTIFIER_BYTES),
        ] {
            if length > limit {
                // An over-long id or key would flood the placement; name the element alone.
                let (test_id, key) = (shortened(&test_id), shortened(&key));
                return Err(placed_at(
                    format!("VIEW_LIMIT: {name} is {length} bytes; the limit is {limit}"),
                    tag,
                    &test_id,
                    &key,
                    None,
                ));
            }
        }
        admission::text(tag, &text).map_err(|error| placed_at(error, tag, &test_id, &key, None))?;
        let count = header[5]
            .as_u64()
            .filter(|v| *v <= FIELDS.len() as u64)
            .ok_or("VIEW_FIELDS: field count out of range")? as usize;
        cursor += 6;
        let pairs = buffer
            .get_mut(cursor..cursor + count * 2)
            .ok_or("VIEW_BUFFER: truncated fields")?;
        let mut fields: Vec<(usize, Value)> = Vec::with_capacity(count);
        let mut steps = Vec::new();
        let mut states = Vec::new();
        let mut seen_state_styles = false;
        let mut refused = Vec::new();
        let place = |error: String, field: Option<(usize, &Value)>| {
            placed_at(error, tag, &test_id, &key, field)
        };
        for pair in pairs.chunks_exact_mut(2) {
            let id = pair[0]
                .as_u64()
                .filter(|v| *v < FIELDS.len() as u64)
                .ok_or_else(|| place("VIEW_FIELD: unknown field id".into(), None))?
                as usize;
            let mut decode_field = || -> Result<bool, String> {
                admission::field(tag, parent_tag, id)?;
                if id == field::LIST_ITEM_KEYS {
                    // `listId` goes first, so a delta finds the roster it changes.
                    let list = fields
                        .iter()
                        .find(|(id, _)| *id == field::LIST_ID)
                        .and_then(|(_, value)| value.as_str());
                    let earlier =
                        list.and_then(|list| earlier_roster(previous, &mut rosters, list));
                    resolve_item_keys(&mut pair[1], earlier)?;
                }
                let value = &pair[1];
                if id == field::STATE_STYLES {
                    if seen_state_styles {
                        return Err("VIEW_FIELD: duplicate".into());
                    }
                    seen_state_styles = true;
                    states = super::values::state_styles(tag, value)?;
                    steps.extend(scales::resolve_states(tag, &mut states, scales)?);
                    return Ok(false);
                }
                match id {
                    field::LIST_ITEM_KEYS => page.item_keys(records.len(), value)?,
                    field::ANIMATION => page.animation(crate::animation::checked_bytes(value)?)?,
                    field::DATA_ATTRIBUTES => {
                        values::check(tag, id, value)?;
                        page.data(value)?;
                    }
                    field::LIST_ID => page.list(value)?,
                    field::LIST_ROW_INDEX => {
                        let count = parent
                            .and_then(|p| records[p].number(field::LIST_COUNT))
                            .unwrap_or(0.0) as u64;
                        value
                            .as_u64()
                            .filter(|n| *n < count)
                            .ok_or("VIEW_LIST: invalid row index")?;
                    }
                    _ => values::check(tag, id, value)?,
                }
                let resolved = if SCALE_STEP_FIELDS.contains(&id) || super::PARTS.contains(&id) {
                    scales::resolve(tag, id, value, scales)?
                } else {
                    None
                };
                match resolved {
                    Some((resolved, step)) => {
                        fields.push((id, resolved));
                        steps.push((id, step));
                    }
                    None => return Ok(true),
                }
                Ok(false)
            };
            match decode_field() {
                // Taken only once checked: a refusal places the value in its message.
                Ok(true) => fields.push((id, std::mem::take(&mut pair[1]))),
                Ok(false) => {}
                Err(error) => {
                    let error = place(error, Some((id, &pair[1])));
                    // A list's structure or an animation the page counts on cannot be left off.
                    if strict || STRUCTURAL_FIELDS.contains(&id) {
                        return Err(error);
                    }
                    refused.push(error);
                }
            }
        }
        if !refused.is_empty() {
            fields.retain(|(id, _)| *id != field::RING);
            fields.push((field::RING, refused_ring()));
        }
        fields.sort_unstable_by_key(|(id, _)| *id);
        if fields.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err(place("VIEW_FIELD: duplicate".into(), None));
        }
        admission::record(tag, parent_tag, &key, &fields).map_err(|error| place(error, None))?;
        admission::link(&records, parent, tag, &fields).map_err(|error| place(error, None))?;
        page.rows(records.len(), parent, &key, &fields)
            .map_err(|error| place(error, None))?;
        offsets.insert(start as i64, records.len());
        records.push(Record {
            tag,
            parent,
            key,
            test_id,
            text,
            fields: super::Fields::with_decoded(fields, steps, states),
            refused,
            identity: Default::default(),
        });
        cursor += count * 2;
    }
    if records.is_empty() {
        return Err("VIEW_ROOT: empty buffer".into());
    }
    budgets(&records)?;
    element_ids(&records)?;
    let wire = Wire {
        serial,
        records: Default::default(),
        offsets,
        depths,
        scales: Scales::builtin(),
    };
    super::assign_identities(&mut records);
    Ok((records, wire))
}

/// Fields whose refusal fails the buffer: the rest are left off their node.
const STRUCTURAL_FIELDS: &[usize] = &[
    field::LIST_ITEM_KEYS,
    field::ANIMATION,
    field::LIST_ID,
    field::LIST_ROW_INDEX,
];

/// What marks a node that lost a field: an inset red ring, which takes no layout space.
fn refused_ring() -> Value {
    serde_json::json!({ "inner": { "width": 2, "color": "#ff3b30" } })
}

/// A refusal named after its own code by the element, the field and the value it refused:
/// `VIEW_STYLE: invalid length (at <view> data-testid="card", field width = "12qu")`.
fn placed_at(
    error: String,
    tag: usize,
    test_id: &str,
    key: &str,
    field: Option<(usize, &Value)>,
) -> String {
    let mut placed = format!("{error} (at <{}>", TAGS[tag]);
    if !test_id.is_empty() {
        placed.push_str(&format!(" data-testid={test_id:?}"));
    } else if !key.is_empty() {
        placed.push_str(&format!(" key={key:?}"));
    }
    if let Some((id, value)) = field {
        let value = value.to_string();
        let shown: String = value.chars().take(48).collect();
        let more = if shown.len() < value.len() { "…" } else { "" };
        placed.push_str(&format!(", field {} = {shown}{more}", FIELDS[id].0));
    }
    placed.push(')');
    placed
}

/// An id or key cut to what a message can show.
fn shortened(text: &str) -> String {
    let mut cut: String = text.chars().take(48).collect();
    if cut.len() < text.len() {
        cut.push('…');
    }
    cut
}

/// `error` placed at `record`, as a field's refusal is.
fn placed(error: String, record: &Record) -> String {
    placed_at(error, record.tag, &record.test_id, &record.key, None)
}

/// Element ids are one page-wide namespace, list rows included.
fn element_ids(records: &[Record]) -> Result<(), String> {
    let mut seen = HashSet::new();
    for id in records.iter().filter_map(|r| r.string(field::ELEMENT_ID)) {
        if !seen.insert(id) {
            return Err(format!("VIEW_ID: two elements have the id \"{id}\""));
        }
    }
    Ok(())
}

/// Copies the subtree a reuse header names from the previous buffer, checking what its new place
/// changes: the root's admission under its parent, sibling keys, depth and page budgets.
#[allow(clippy::too_many_arguments)]
fn reuse(
    header: &[Value],
    start: usize,
    previous: Option<&Wire>,
    page: &mut Page,
    records: &mut Vec<Record>,
    offsets: &mut HashMap<i64, usize>,
    keys: &mut HashSet<(Option<usize>, Arc<str>)>,
    depths: &mut Vec<usize>,
) -> Result<(), String> {
    let stale = || String::from("VIEW_BUFFER: reference to a buffer the host does not hold");
    let previous = previous.ok_or_else(stale)?;
    if header[2].as_u64() != Some(previous.serial) || previous.serial == 0 {
        return Err(stale());
    }
    let from = header[3]
        .as_i64()
        .and_then(|offset| previous.offsets.get(&offset))
        .copied()
        .ok_or_else(stale)?;
    let count = header[4]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or_else(stale)?;
    let nodes = from
        .checked_add(count)
        .and_then(|end| previous.records.get(from..end))
        .ok_or_else(stale)?;
    if records.len().saturating_add(count) > limits::NODES {
        return Err(format!(
            "VIEW_LIMIT: the frame holds more than {} nodes",
            limits::NODES
        ));
    }
    let parent_offset = header[1]
        .as_i64()
        .ok_or("VIEW_PARENT: expected a parent offset")?;
    let parent = *offsets
        .get(&parent_offset)
        .ok_or("VIEW_PARENT: must precede child")?;
    let root = &nodes[0];
    // Inside the subtree every record keeps its parent; only the root moves.
    if nodes[1..]
        .iter()
        .any(|r| r.parent.is_none_or(|p| p < from || p >= from + count))
    {
        return Err(stale());
    }
    let at_root = |error: String| placed(error, root);
    admission::child(records, parent, root.tag).map_err(at_root)?;
    let parent_tag = Some(records[parent].tag);
    for (id, value) in &root.fields {
        admission::field(root.tag, parent_tag, *id).map_err(|error| {
            placed_at(
                error,
                root.tag,
                &root.test_id,
                &root.key,
                Some((*id, value)),
            )
        })?;
        if *id == field::LIST_ROW_INDEX {
            let rows = records[parent].number(field::LIST_COUNT).unwrap_or(0.0) as u64;
            value
                .as_u64()
                .filter(|n| *n < rows)
                .ok_or_else(|| at_root("VIEW_LIST: invalid row index".into()))?;
        }
    }
    admission::record(root.tag, parent_tag, &root.key, &root.fields).map_err(at_root)?;
    admission::link(records, Some(parent), root.tag, &root.fields).map_err(at_root)?;
    let base = records.len();
    page.rows(base, Some(parent), &root.key, &root.fields)
        .map_err(at_root)?;
    if !root.key.is_empty() && !keys.insert((Some(parent), root.key.clone())) {
        return Err(at_root(format!(
            "VIEW_KEY: duplicate sibling key {:?} under <{}>",
            root.key, TAGS[records[parent].tag]
        )));
    }
    let shift = depths[parent] + 1;
    let first = previous.depths[from];
    for (i, record) in nodes.iter().enumerate() {
        let depth = previous.depths[from + i] - first + shift;
        if depth > limits::DEPTH {
            return Err(placed(
                format!("VIEW_LIMIT: the tree is deeper than {}", limits::DEPTH),
                record,
            ));
        }
        depths.push(depth);
        if let Some(bytes) = record.fields.animation_bytes() {
            page.animation(bytes?)
                .map_err(|error| placed(error, record))?;
        }
        for (id, value) in &record.fields {
            match *id {
                field::LIST_ID => page.list(value),
                field::LIST_ITEM_KEYS => page.item_keys(base + i, value),
                field::DATA_ATTRIBUTES => page.data(value),
                _ => Ok(()),
            }
            .map_err(|error| {
                placed_at(
                    error,
                    record.tag,
                    &record.test_id,
                    &record.key,
                    Some((*id, value)),
                )
            })?;
        }
        let mut copy = record.clone();
        copy.parent = Some(if i == 0 {
            parent
        } else {
            record.parent.unwrap() - from + base
        });
        if i > 0 && !copy.key.is_empty() {
            keys.insert((copy.parent, copy.key.clone()));
        }
        records.push(copy);
    }
    offsets.insert(start as i64, base);
    Ok(())
}

/// The `itemKeys` that list `list` had in `previous`, the buffer the host still holds.
fn earlier_roster<'w>(
    previous: Option<&'w Wire>,
    rosters: &mut Option<HashMap<&'w str, &'w Value>>,
    list: &str,
) -> Option<&'w Value> {
    let previous = previous?;
    rosters
        .get_or_insert_with(|| {
            previous
                .records
                .iter()
                .filter_map(|record| {
                    Some((
                        record.string(field::LIST_ID)?,
                        record.get(field::LIST_ITEM_KEYS)?,
                    ))
                })
                .collect()
        })
        .get(list)
        .copied()
}

/// `[head, tail, ...keys]` is the earlier roster's first `head` and last `tail` keys around
/// `keys`, so an unchanged or edited long list sends only what changed; an array of keys is the
/// whole roster.
fn resolve_item_keys(value: &mut Value, earlier: Option<&Value>) -> Result<(), String> {
    let Some(delta) = value.as_array_mut() else {
        return Ok(());
    };
    if !delta.first().is_some_and(Value::is_number) {
        return Ok(());
    }
    let earlier = earlier
        .and_then(Value::as_array)
        .ok_or("VIEW_LIST: itemKeys change without the roster it changes")?;
    let count = |value: Option<&Value>| value?.as_u64().and_then(|n| usize::try_from(n).ok());
    let (Some(head), Some(tail)) = (count(delta.first()), count(delta.get(1))) else {
        return Err("VIEW_LIST: invalid itemKeys change".into());
    };
    let rows = (delta.len() - 2)
        .checked_add(head)
        .and_then(|n| n.checked_add(tail));
    if head.saturating_add(tail) > earlier.len()
        || rows.is_none_or(|rows| rows > crate::layout::list::MAX_ROWS)
    {
        return Err("VIEW_LIST: invalid itemKeys change".into());
    }
    let mut roster = Vec::with_capacity(rows.unwrap_or_default());
    roster.extend_from_slice(&earlier[..head]);
    roster.extend(delta.drain(2..));
    roster.extend_from_slice(&earlier[earlier.len() - tail..]);
    *value = Value::Array(roster);
    Ok(())
}

impl Page {
    fn item_keys(&mut self, record: usize, value: &Value) -> Result<(), String> {
        let items = crate::layout::list::decode_item_keys(value)?;
        let approx_bytes: usize = items.iter().map(|s| s.len() + 3).sum::<usize>() + 2;
        self.item_key_bytes = self.item_key_bytes.saturating_add(approx_bytes);
        if self.item_key_bytes > limits::ITEM_KEY_BYTES {
            return Err("VIEW_LIST: itemKeys page budget exceeded".into());
        }
        self.item_keys.insert(record, items);
        Ok(())
    }

    /// Counts a checked definition against the page's budget, then refuses it if it did not
    /// decode.
    fn animation(&mut self, (encoded_len, invalid): (usize, Option<String>)) -> Result<(), String> {
        self.animation_bytes = self
            .animation_bytes
            .checked_add(encoded_len)
            .ok_or("VIEW_ANIMATION: page payload budget exceeded")?;
        if self.animation_bytes > limits::ANIMATION_BYTES {
            return Err("VIEW_ANIMATION: page payload budget exceeded".into());
        }
        invalid.map_or(Ok(()), Err)
    }

    fn data(&mut self, value: &Value) -> Result<(), String> {
        let bytes = serde_json::to_string(value).map_or(usize::MAX, |s| s.len());
        let total = self.data_bytes.saturating_add(bytes);
        if total > limits::DATA_ATTRIBUTE_BYTES {
            return Err(format!(
                "VIEW_PROP: the page's data-* props take more than {} bytes of JSON; keep their \
                 values short and put larger data in page state",
                limits::DATA_ATTRIBUTE_BYTES
            ));
        }
        self.data_bytes = total;
        Ok(())
    }

    fn list(&mut self, value: &Value) -> Result<(), String> {
        let value = value
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 8192)
            .ok_or("VIEW_LIST: invalid identity")?;
        if !self.lists.insert(value.to_owned()) {
            return Err("VIEW_LIST: duplicate identity".into());
        }
        Ok(())
    }

    /// A list's `itemKeys` roster names its count and every realized row key.
    fn rows(
        &self,
        record: usize,
        parent: Option<usize>,
        key: &str,
        fields: &[(usize, Value)],
    ) -> Result<(), String> {
        if let Some(roster) = self.item_keys.get(&record) {
            let count = fields
                .iter()
                .find(|(id, _)| *id == field::LIST_COUNT)
                .and_then(|(_, v)| v.as_u64());
            if count != Some(roster.len() as u64) {
                return Err("VIEW_LIST: itemKeys must match count".into());
            }
        }
        if let Some(roster) = parent.and_then(|p| self.item_keys.get(&p)) {
            let row = fields
                .iter()
                .find(|(id, _)| *id == field::LIST_ROW_INDEX)
                .and_then(|(_, v)| v.as_u64())
                .ok_or("VIEW_LIST: missing row index")? as usize;
            if roster
                .get(row)
                .is_none_or(|item| crate::layout::list::item_key(item) != key)
            {
                return Err("VIEW_LIST: row key does not match itemKeys".into());
            }
        }
        Ok(())
    }
}

/// Checks that need the whole tree: control geometry and frame budgets.
fn budgets(records: &[Record]) -> Result<(), String> {
    for record in records.iter().filter(|r| r.tag == tag::SLIDER) {
        crate::SliderSnapshot::from_record(record).map_err(|error| placed(error, record))?;
    }
    let mut vector_work = 0;
    for record in records.iter().filter(|r| r.tag == tag::VECTOR) {
        vector_work += record
            .fields
            .vector()
            .map_err(|error| placed(error, record))?
            .work;
        if vector_work > limits::VECTOR_WORK {
            return Err(placed(
                format!(
                    "VIEW_LIMIT: the page's vector geometry budget ({} units) runs out here; draw fewer or simpler paths",
                    limits::VECTOR_WORK
                ),
                record,
            ));
        }
    }
    for record in records
        .iter()
        .filter(|r| r.string(field::POSITION) == Some("sticky"))
    {
        let percent = [
            field::INSET_TOP,
            field::INSET_RIGHT,
            field::INSET_BOTTOM,
            field::INSET_LEFT,
            field::INSET_INLINE_START,
            field::INSET_INLINE_END,
        ]
        .iter()
        .any(|id| record.string(*id).is_some_and(|v| v.ends_with('%')));
        if percent || record.fields.iter().any(|(id, _)| *id == field::TRANSFORM) {
            return Err(placed(
                "VIEW_STYLE: sticky takes pixel insets and no transform".into(),
                record,
            ));
        }
    }
    for record in records
        .iter()
        .filter(|r| r.string(field::DISPLAY) == Some("contents"))
    {
        if record.tag != tag::VIEW {
            return Err(placed(
                "VIEW_STYLE: display: contents applies only to <view>".into(),
                record,
            ));
        }
        if record.number(field::LIST_ROW_INDEX).is_some() {
            return Err(placed(
                "VIEW_STYLE: a List row needs a box; display: contents cannot be its root".into(),
                record,
            ));
        }
        if let Some((id, _)) = record
            .fields
            .iter()
            .find(|(id, _)| CONTENTS_REFUSED.contains(id))
        {
            return Err(placed(
                format!(
                    "VIEW_STYLE: display: contents draws no box and takes only text styles; {} goes on its children, or on the parent that lays them out",
                    FIELDS[*id].0
                ),
                record,
            ));
        }
        if record
            .fields
            .iter()
            .any(|(id, _)| CONTENTS_INPUT.contains(id))
        {
            return Err(placed(
                "VIEW_STYLE: display: contents draws no box to press, focus, hover, measure or anchor; put handlers, tabIndex, state styles, onLayout and anchorName on its children".into(),
                record,
            ));
        }
    }
    let mut units: HashMap<usize, usize> = HashMap::new();
    for record in records.iter().filter(|r| r.has(field::SHORTHAND)) {
        let parent = record.parent.unwrap();
        let length = *units.entry(parent).or_insert_with(|| {
            let value = records[parent].string(field::INPUT_VALUE).unwrap_or("");
            value.encode_utf16().count()
        });
        let end = record
            .fields
            .get(field::SHORTHAND)
            .and_then(|v| v[1].as_u64());
        if end.is_none_or(|end| end as usize > length) {
            return Err(placed(
                "VIEW_FIELD: shorthand group outside the value".into(),
                record,
            ));
        }
    }
    // Runs shape as one paragraph, so their text counts against one node's bound together.
    let mut paragraphs: HashMap<usize, usize> = HashMap::new();
    for record in records
        .iter()
        .filter(|r| matches!(r.tag, tag::SPAN | tag::LINK))
    {
        let bytes = paragraphs.entry(record.parent.unwrap()).or_default();
        *bytes += record.text.len();
        if *bytes > limits::TEXT_BYTES {
            return Err(placed(
                format!(
                    "VIEW_TEXT: the runs of one text hold more than {} bytes",
                    limits::TEXT_BYTES
                ),
                &records[record.parent.unwrap()],
            ));
        }
    }
    Ok(())
}

/// Most keys, test ids and texts are empty: those share one allocation.
fn shared(text: String) -> Arc<str> {
    static EMPTY: std::sync::LazyLock<Arc<str>> = std::sync::LazyLock::new(|| "".into());
    if text.is_empty() {
        EMPTY.clone()
    } else {
        text.into()
    }
}

/// Moves a string out of the buffer.
fn take_string(value: &mut Value) -> Option<String> {
    match std::mem::take(value) {
        Value::String(text) => Some(text),
        other => {
            *value = other;
            None
        }
    }
}
