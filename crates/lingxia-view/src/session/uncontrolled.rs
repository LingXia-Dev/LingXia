//! Controls the page leaves unbound (no `value`, `checked` or `bind`) own their state here, as
//! the web's uncontrolled controls do: a re-render or a dev hot-swap keeps it, unmounting drops
//! it, and the control's change callback still hears each new value. A control the page binds
//! is controlled exactly as before and keeps nothing here.
use crate::protocol::{Record, field, identities, tag};
use crate::scene::slider::SliderSnapshot;
use std::collections::HashMap;

/// A control's own value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ControlValue {
    Checked(bool),
    Number(f64),
    Text(String),
}

impl ControlValue {
    /// The value as its change callback receives it.
    fn json(&self) -> String {
        match self {
            Self::Checked(on) => on.to_string(),
            Self::Number(value) => serde_json::Value::from(*value).to_string(),
            Self::Text(text) => serde_json::Value::from(text.as_str()).to_string(),
        }
    }

    fn field(&self) -> serde_json::Value {
        match self {
            Self::Checked(on) => serde_json::Value::from(u8::from(*on)),
            Self::Number(value) => serde_json::Value::from(*value),
            Self::Text(text) => serde_json::Value::from(text.as_str()),
        }
    }
}

/// One unbound control in the current records.
#[derive(Clone, Debug)]
struct Unbound {
    /// Its change callback in these records; a change dispatches it with the new value.
    handle: Option<u64>,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    /// A checkbox or switch.
    Toggle,
    /// A slider, with the range that snaps a proposed value as the slider draws it.
    Range(SliderSnapshot),
    /// A select's options as (value, label).
    Choice(Vec<(String, String)>),
}

/// What a proposed value did to an unbound control.
pub(crate) enum Proposal {
    /// Not an unbound control's handle: the page decides, as for any bound control.
    Bound,
    /// The control already holds that value; its callback does not run.
    Unchanged,
    /// The control took the value; its callback receives this encoding of it.
    Changed(String),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Uncontrolled {
    values: HashMap<String, ControlValue>,
    unbound: HashMap<String, Unbound>,
    /// An unbound date or time field's text as the user's clock shows it, by the field's own
    /// ISO text and the language and hour cycle it was formatted for.
    field_texts: HashMap<(String, String, String), String>,
}

/// The field holding a control's value and the one naming its change callback, when the tag is
/// one with its own state.
fn fields(tag: usize) -> Option<(usize, usize)> {
    match tag {
        tag::CHECKBOX | tag::SWITCH => Some((field::CHECKED, field::ON_CHECKED_CHANGE)),
        tag::SLIDER => Some((field::SLIDER_VALUE, field::ON_SLIDER_CHANGE)),
        tag::SELECT => Some((field::INPUT_VALUE, field::ON_SELECT)),
        _ => None,
    }
}

impl Uncontrolled {
    /// Takes the unbound controls of `records`. A control that left, or that the page now
    /// binds, drops its own value.
    pub(crate) fn reconcile(&mut self, records: &[Record]) {
        // A default seeds a control the first time it is seen; a later default changes nothing.
        let seen: std::collections::HashSet<String> =
            std::mem::take(&mut self.unbound).into_keys().collect();
        let ids = identities(records);
        for (record, id) in records.iter().zip(ids) {
            let Some((value, callback)) = fields(record.tag) else {
                continue;
            };
            if record.fields.iter().any(|(field, _)| *field == value) {
                continue;
            }
            let handle = record
                .fields
                .iter()
                .find(|(field, _)| *field == callback)
                .and_then(|(_, handle)| handle.as_u64())
                .filter(|handle| *handle != 0);
            let kind = match record.tag {
                tag::SLIDER => match SliderSnapshot::from_record(record) {
                    Ok(range) => Kind::Range(range),
                    Err(_) => continue,
                },
                tag::SELECT => Kind::Choice(options(record)),
                _ => Kind::Toggle,
            };
            if !seen.contains(&*id)
                && !self.values.contains_key(&*id)
                && let Some(start) = record
                    .fields
                    .iter()
                    .find(|(field, _)| *field == field::DEFAULT_VALUE)
                    .and_then(|(_, start)| seed(&kind, start))
            {
                self.values.insert(id.to_string(), start);
            }
            self.unbound
                .insert(id.to_string(), Unbound { handle, kind });
        }
        self.values.retain(|id, _| self.unbound.contains_key(id));
    }

    /// Writes each unbound control's own value into `records` for layout and paint.
    pub(crate) fn apply(&self, records: &mut [Record]) {
        if self.values.is_empty() {
            return;
        }
        let ids = identities(records);
        for (record, id) in records.iter_mut().zip(ids) {
            let (Some(value), Some((field, _))) = (self.values.get(&*id), fields(record.tag))
            else {
                continue;
            };
            let Some(unbound) = self.unbound.get(&*id) else {
                continue;
            };
            record.fields.set(field, value.field());
            // A select shows its chosen option's label in place of the placeholder.
            if let (Kind::Choice(options), ControlValue::Text(chosen)) = (&unbound.kind, value)
                && let Some((_, label)) = options.iter().find(|(value, _)| value == chosen)
            {
                record.text = label.clone();
            }
        }
    }

    /// A press ran `handle`: when it is an unbound checkbox's or switch's, that control takes
    /// its next value and the encoded value its callback receives is returned.
    pub(crate) fn press(&mut self, handle: u64) -> Option<String> {
        let (id, _) = self.unbound.iter().find(|(_, unbound)| {
            unbound.handle == Some(handle) && matches!(unbound.kind, Kind::Toggle)
        })?;
        // Unchecked until pressed; a mixed box checks on its first press, as in the DOM.
        let next = match self.values.get(id) {
            Some(ControlValue::Checked(on)) => ControlValue::Checked(!on),
            _ => ControlValue::Checked(true),
        };
        let json = next.json();
        self.values.insert(id.clone(), next);
        Some(json)
    }

    /// A drag proposed `value` through `handle`: an unbound slider snaps it to its range and
    /// takes it.
    pub(crate) fn propose(&mut self, handle: u64, value: f64) -> Proposal {
        let Some((id, range)) = self
            .unbound
            .iter()
            .find_map(|(id, unbound)| match &unbound.kind {
                Kind::Range(range) if unbound.handle == Some(handle) => Some((id, range)),
                _ => None,
            })
        else {
            return Proposal::Bound;
        };
        let next = range.normalize(value);
        let current = match self.values.get(id) {
            Some(ControlValue::Number(current)) => *current,
            _ => range.value,
        };
        if next == current {
            return Proposal::Unchanged;
        }
        let next = ControlValue::Number(next);
        let json = next.json();
        self.values.insert(id.clone(), next);
        Proposal::Changed(json)
    }

    /// A choice of `value` reached `handle`: an unbound select takes it when it is one of its
    /// options.
    pub(crate) fn choose(&mut self, handle: u64, value: &str) -> Proposal {
        let Some((id, options)) =
            self.unbound
                .iter()
                .find_map(|(id, unbound)| match &unbound.kind {
                    Kind::Choice(options) if unbound.handle == Some(handle) => Some((id, options)),
                    _ => None,
                })
        else {
            return Proposal::Bound;
        };
        let current = match self.values.get(id) {
            Some(ControlValue::Text(current)) => Some(current.as_str()),
            _ => None,
        };
        if current == Some(value) || !options.iter().any(|(option, _)| option == value) {
            return Proposal::Unchanged;
        }
        let next = ControlValue::Text(value.to_owned());
        let json = next.json();
        self.values.insert(id.clone(), next);
        Proposal::Changed(json)
    }
}

/// A control's starting value from its `defaultValue`, when it fits the control.
fn seed(kind: &Kind, start: &serde_json::Value) -> Option<ControlValue> {
    match kind {
        // Flags travel as 0 or 1.
        Kind::Toggle => start
            .as_bool()
            .or_else(|| start.as_f64().map(|on| on == 1.0))
            .map(ControlValue::Checked),
        Kind::Range(range) => start
            .as_f64()
            .map(|value| ControlValue::Number(range.normalize(value))),
        Kind::Choice(options) => start
            .as_str()
            .filter(|value| options.iter().any(|(option, _)| option == value))
            .map(|value| ControlValue::Text(value.to_owned())),
    }
}

/// The `date` or `time` keyboard of an editor the page leaves unbound.
fn unbound_clock(record: &Record) -> Option<&'static str> {
    if record.tag != tag::INPUT
        || record
            .fields
            .iter()
            .any(|(id, _)| *id == field::INPUT_VALUE)
    {
        return None;
    }
    match record.string(field::KEYBOARD) {
        Some("date") => Some("date"),
        Some("time") => Some("time"),
        _ => None,
    }
}

impl super::ViewSession {
    /// An unbound date or time field keeps the user's ISO text; while unfocused it shows that
    /// text in the user's clock, as a bound field does. The runtime formats it once per value.
    pub(super) fn apply_field_texts(
        &self,
        records: &[Record],
        render_records: &mut [Record],
        focused: Option<&str>,
        uncontrolled: &mut Uncontrolled,
    ) {
        if !records.iter().any(|record| unbound_clock(record).is_some()) {
            return;
        }
        let env = &self.environment;
        let language = env["language"].as_str().unwrap_or_default().to_owned();
        let cycle = env["hourCycle"].as_str().unwrap_or_default().to_owned();
        let ids = identities(render_records);
        let live: std::collections::HashSet<&str> = ids.iter().map(|id| &**id).collect();
        uncontrolled
            .field_texts
            .retain(|(id, _, _), _| live.contains(id.as_str()));
        for ((record, shown), id) in records.iter().zip(render_records.iter_mut()).zip(&ids) {
            let Some(kind) = unbound_clock(record) else {
                continue;
            };
            if focused == Some(&**id) {
                continue;
            }
            let Some(iso) = shown
                .string(field::INPUT_VALUE)
                .filter(|iso| !iso.is_empty())
            else {
                continue;
            };
            let key = (
                id.to_string(),
                iso.to_owned(),
                format!("{language}|{cycle}"),
            );
            let text = match uncontrolled.field_texts.get(&key) {
                Some(text) => text.clone(),
                None => {
                    let text = self.field_text(kind, iso, &language, &cycle);
                    // One value per field: the text of an older value is not shown again.
                    uncontrolled
                        .field_texts
                        .retain(|(other, _, _), _| **other != **id);
                    uncontrolled.field_texts.insert(key, text.clone());
                    text
                }
            };
            shown
                .fields
                .set(field::DISPLAY_VALUE, serde_json::Value::from(text));
        }
    }

    /// `iso` as the runtime's `__lingxiaFieldText` shows it; `iso` itself when that fails.
    fn field_text(&self, kind: &str, iso: &str, language: &str, cycle: &str) -> String {
        let quote = |text: &str| serde_json::Value::from(text).to_string();
        let opts = serde_json::json!({"language": language, "hourCycle": cycle});
        let call = format!(
            "typeof __lingxiaFieldText === 'function' ? String(__lingxiaFieldText({}, {}, {opts})) : {}",
            quote(kind),
            quote(iso),
            quote(iso),
        );
        self.execute(|| {
            self.context
                .eval::<String>(rong::Source::from_bytes(call.as_bytes()))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
        .unwrap_or_else(|_| iso.to_owned())
    }
}

/// A select's options as its record lists them.
fn options(record: &Record) -> Vec<(String, String)> {
    record
        .get(field::SELECT_OPTIONS)
        .and_then(serde_json::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|option| {
            let text = |key: &str| option[key].as_str().unwrap_or("").to_owned();
            (text("value"), text("label"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn record(tag: usize, parent: Option<usize>, fields: Vec<(usize, Value)>) -> Record {
        Record {
            tag,
            parent,
            key: String::new(),
            test_id: String::new(),
            text: String::new(),
            fields: fields.into(),
            refused: Vec::new(),
            identity: Default::default(),
        }
    }

    fn checked(records: &[Record], state: &Uncontrolled) -> Vec<Option<f32>> {
        let mut painted = records.to_vec();
        state.apply(&mut painted);
        painted
            .iter()
            .map(|record| record.number(field::CHECKED))
            .collect()
    }

    fn page(boxes: Vec<Record>) -> Vec<Record> {
        let mut records = vec![record(tag::COLUMN, None, vec![])];
        records.extend(boxes);
        records
    }

    #[test]
    fn an_unbound_checkbox_toggles_and_keeps_its_value_across_renders() {
        let records = page(vec![record(
            tag::CHECKBOX,
            Some(0),
            vec![(field::ON_CHECKED_CHANGE, json!(7))],
        )]);
        let mut state = Uncontrolled::default();
        state.reconcile(&records);
        assert_eq!(checked(&records, &state)[1], None);
        assert_eq!(state.press(7).as_deref(), Some("true"));
        assert_eq!(checked(&records, &state)[1], Some(1.0));
        // The same control in a re-render, under a new callback handle.
        let rerender = page(vec![record(
            tag::CHECKBOX,
            Some(0),
            vec![(field::ON_CHECKED_CHANGE, json!(9))],
        )]);
        state.reconcile(&rerender);
        assert_eq!(checked(&rerender, &state)[1], Some(1.0));
        assert_eq!(state.press(7), None);
        assert_eq!(state.press(9).as_deref(), Some("false"));
        assert_eq!(checked(&rerender, &state)[1], Some(0.0));
    }

    #[test]
    fn a_bound_control_keeps_nothing_and_an_unmounted_one_forgets() {
        let bound = page(vec![record(
            tag::SWITCH,
            Some(0),
            vec![
                (field::CHECKED, json!(0)),
                (field::ON_CHECKED_CHANGE, json!(3)),
            ],
        )]);
        let mut state = Uncontrolled::default();
        state.reconcile(&bound);
        assert_eq!(state.press(3), None);
        assert_eq!(checked(&bound, &state)[1], Some(0.0));

        let unbound = page(vec![record(
            tag::SWITCH,
            Some(0),
            vec![(field::ON_CHECKED_CHANGE, json!(4))],
        )]);
        state.reconcile(&unbound);
        assert_eq!(state.press(4).as_deref(), Some("true"));
        state.reconcile(&page(vec![]));
        state.reconcile(&unbound);
        assert_eq!(checked(&unbound, &state)[1], None);
    }

    #[test]
    fn a_mixed_unbound_checkbox_checks_on_its_first_press() {
        let records = page(vec![record(
            tag::CHECKBOX,
            Some(0),
            vec![
                (field::MIXED, json!(1)),
                (field::ON_CHECKED_CHANGE, json!(5)),
            ],
        )]);
        let mut state = Uncontrolled::default();
        state.reconcile(&records);
        assert_eq!(state.press(5).as_deref(), Some("true"));
        assert_eq!(state.press(5).as_deref(), Some("false"));
    }

    fn slider(handle: u64, step: f64) -> Record {
        record(
            tag::SLIDER,
            Some(0),
            vec![
                (field::ACCESSIBILITY_LABEL, json!("Volume")),
                (field::SLIDER_MIN, json!(0)),
                (field::SLIDER_MAX, json!(10)),
                (field::SLIDER_STEP, json!(step)),
                (field::ON_SLIDER_CHANGE, json!(handle)),
            ],
        )
    }

    fn proposed(state: &mut Uncontrolled, handle: u64, value: f64) -> Option<String> {
        match state.propose(handle, value) {
            Proposal::Changed(json) => Some(json),
            Proposal::Unchanged => None,
            Proposal::Bound => Some("bound".into()),
        }
    }

    fn slider_value(records: &[Record], state: &Uncontrolled) -> Option<f32> {
        let mut painted = records.to_vec();
        state.apply(&mut painted);
        painted[1].number(field::SLIDER_VALUE)
    }

    #[test]
    fn an_unbound_slider_snaps_takes_and_keeps_a_dragged_value() {
        let records = page(vec![slider(7, 3.0)]);
        let mut state = Uncontrolled::default();
        state.reconcile(&records);
        assert_eq!(slider_value(&records, &state), None);
        // Snapped as drawn; the minimum it starts at is no change.
        assert_eq!(proposed(&mut state, 7, 0.4), None);
        assert_eq!(proposed(&mut state, 7, 9.6).as_deref(), Some("10.0"));
        assert_eq!(proposed(&mut state, 7, 9.9), None);
        assert_eq!(slider_value(&records, &state), Some(10.0));
        let rerender = page(vec![slider(9, 3.0)]);
        state.reconcile(&rerender);
        assert_eq!(slider_value(&rerender, &state), Some(10.0));
        assert_eq!(proposed(&mut state, 9, 4.0).as_deref(), Some("3.0"));
        // A click on a slider's handle is not a checkbox press.
        assert_eq!(state.press(9), None);
    }

    #[test]
    fn a_bound_slider_is_left_to_the_page() {
        let mut bound = slider(7, 1.0);
        bound.fields.set(field::SLIDER_VALUE, json!(4));
        let records = page(vec![bound]);
        let mut state = Uncontrolled::default();
        state.reconcile(&records);
        assert_eq!(proposed(&mut state, 7, 6.0).as_deref(), Some("bound"));
        assert_eq!(slider_value(&records, &state), Some(4.0));
    }

    #[test]
    fn an_unbound_select_shows_and_keeps_its_choice() {
        let select = |handle: u64| {
            let mut select = record(
                tag::SELECT,
                Some(0),
                vec![
                    (
                        field::SELECT_OPTIONS,
                        json!([{"value": "a", "label": "Apple"}, {"value": "b", "label": "Banana"}]),
                    ),
                    (field::ON_SELECT, json!(handle)),
                ],
            );
            select.text = "Pick one".into();
            select
        };
        let records = page(vec![select(3)]);
        let mut state = Uncontrolled::default();
        state.reconcile(&records);
        let shown = |records: &[Record], state: &Uncontrolled| {
            let mut painted = records.to_vec();
            state.apply(&mut painted);
            (
                painted[1].string(field::INPUT_VALUE).map(str::to_owned),
                painted[1].text.clone(),
            )
        };
        assert_eq!(shown(&records, &state), (None, "Pick one".into()));
        assert!(matches!(state.choose(3, "z"), Proposal::Unchanged));
        assert!(matches!(state.choose(3, "b"), Proposal::Changed(json) if json == "\"b\""));
        assert!(matches!(state.choose(3, "b"), Proposal::Unchanged));
        let rerender = page(vec![select(8)]);
        state.reconcile(&rerender);
        assert_eq!(
            shown(&rerender, &state),
            (Some("b".into()), "Banana".into())
        );
        assert!(matches!(state.choose(3, "a"), Proposal::Bound));
    }
}
